use std::cell::Cell;
#[cfg(feature = "accessibility")]
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    rc::{Rc, Weak},
};

#[cfg(feature = "accessibility")]
use block2::RcBlock;
use compio_log::*;
use inherit_methods_macro::inherit_methods;
use objc2::{
    AnyThread, DeclaredClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained},
};
#[cfg(feature = "accessibility")]
use objc2::{runtime::AnyObject, sel};
use objc2_app_kit::{
    NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSGraphicsContext, NSMenu,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
#[cfg(feature = "accessibility")]
use objc2_app_kit::{NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification};
use objc2_core_graphics::CGContext;
use objc2_foundation::{MainThreadMarker, NSRect};
#[cfg(feature = "accessibility")]
use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue, NSPoint};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    CursorShape, KeyEvent, MouseButton, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
    Vector, WheelDeltaMode,
};

use crate::{
    CanvasState, ContextOwner, DrawingContext, GlobalRuntime, Result, Widget, catch, from_cgsize,
    platform::{Keyboard, modifiers_from_ns},
    transform_cgpoint,
};

#[allow(deprecated)]
fn cursor_from_shape(shape: CursorShape) -> Retained<NSCursor> {
    match shape {
        CursorShape::Default => NSCursor::arrowCursor(),
        CursorShape::Pointer => NSCursor::pointingHandCursor(),
        CursorShape::OpenHand | CursorShape::Move => NSCursor::openHandCursor(),
        CursorShape::ClosedHand => NSCursor::closedHandCursor(),
        CursorShape::Crosshair => NSCursor::crosshairCursor(),
        CursorShape::Text => NSCursor::IBeamCursor(),
        CursorShape::ResizeWE => NSCursor::resizeLeftRightCursor(),
        CursorShape::ResizeNS => NSCursor::resizeUpDownCursor(),
        CursorShape::ResizeNWSE | CursorShape::ResizeNESW => NSCursor::crosshairCursor(),
        CursorShape::NotAllowed => NSCursor::operationNotAllowedCursor(),
        _ => NSCursor::arrowCursor(),
    }
}

#[cfg(feature = "accessibility")]
struct A11yTreeSnapshot {
    nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    tree: accesskit::TreeInfo,
    tree_id: accesskit::TreeId,
    focus: accesskit::NodeId,
}

#[cfg(feature = "accessibility")]
impl A11yTreeSnapshot {
    fn from_initial(update: &accesskit::TreeUpdate) -> Self {
        let root_id = update
            .tree
            .as_ref()
            .map(|t| t.root)
            .or_else(|| update.nodes.first().map(|(id, _)| *id))
            .unwrap_or(update.focus);
        let mut snap = Self {
            nodes: HashMap::new(),
            tree: update
                .tree
                .clone()
                .unwrap_or_else(|| accesskit::TreeInfo::new(root_id)),
            tree_id: update.tree_id,
            focus: update.focus,
        };
        snap.apply(update);
        snap
    }

    fn apply(&mut self, update: &accesskit::TreeUpdate) {
        if let Some(tree) = &update.tree {
            self.tree = tree.clone();
        }
        self.tree_id = update.tree_id;
        self.focus = update.focus;
        for (id, node) in &update.nodes {
            self.nodes.insert(*id, node.clone());
        }
        let mut reachable = HashSet::new();
        let mut stack = vec![self.tree.root];
        while let Some(id) = stack.pop() {
            if reachable.insert(id)
                && let Some(node) = self.nodes.get(&id)
            {
                stack.extend(node.children().iter().copied());
            }
        }
        self.nodes.retain(|id, _| reachable.contains(id));
    }

    fn to_full_update(&self) -> accesskit::TreeUpdate {
        accesskit::TreeUpdate {
            nodes: self
                .nodes
                .iter()
                .map(|(id, node)| (*id, node.clone()))
                .collect(),
            tree: Some(self.tree.clone()),
            tree_id: self.tree_id,
            focus: self.focus,
        }
    }
}

#[cfg(feature = "accessibility")]
struct AppKitA11yActivationHandler {
    snapshot: A11yTreeSnapshot,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActivationHandler for AppKitA11yActivationHandler {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        Some(self.snapshot.to_full_update())
    }
}

#[cfg(feature = "accessibility")]
struct AppKitA11yActionHandler {
    alive: Rc<Cell<bool>>,
    pending: Rc<RefCell<VecDeque<accesskit::ActionRequest>>>,
    callback: Weak<Callback<accesskit::ActionRequest>>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for AppKitA11yActionHandler {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if !self.alive.get() {
            return;
        }
        // Defer signaling to the next main-queue turn so we never re-enter
        // accesskit_macos::Adapter while PlatformNode holds `context.tree.borrow()`.
        let should_schedule = {
            let mut q = self.pending.borrow_mut();
            let was_empty = q.is_empty();
            q.push_back(request);
            was_empty
        };
        if should_schedule {
            let alive = self.alive.clone();
            let pending = self.pending.clone();
            let callback = self.callback.clone();
            let block = RcBlock::new(move || {
                let Some(cb) = callback.upgrade() else {
                    return;
                };
                loop {
                    if !alive.get() {
                        pending.borrow_mut().clear();
                        break;
                    }
                    let next = pending.borrow_mut().pop_front();
                    let Some(req) = next else {
                        break;
                    };
                    cb.signal::<GlobalRuntime>(req);
                }
            });
            unsafe {
                NSOperationQueue::mainQueue().addOperationWithBlock(&block);
            }
        }
    }
}

#[cfg(feature = "accessibility")]
struct AppKitA11y {
    adapter: accesskit_macos::Adapter,
    activation: AppKitA11yActivationHandler,
    alive: Rc<Cell<bool>>,
}

#[cfg(feature = "accessibility")]
impl std::fmt::Debug for AppKitA11y {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppKitA11y").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(crate) struct CanvasImpl {
    view: Retained<CanvasView>,
    handle: Widget,
    #[cfg(feature = "accessibility")]
    a11y: Rc<RefCell<Option<AppKitA11y>>>,
}

#[cfg(feature = "accessibility")]
impl Drop for CanvasImpl {
    fn drop(&mut self) {
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(&self.view);
        }
        if let Some(a11y) = self.a11y.borrow_mut().take() {
            a11y.alive.set(false);
        }
    }
}
#[inherit_methods(from = "self.handle")]
impl CanvasImpl {
    pub(crate) fn scale_factor(&self) -> f64 {
        self.view
            .window()
            .map(|w| w.backingScaleFactor())
            .unwrap_or(1.0)
    }

    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let view = catch(|| CanvasView::new(parent.as_app_kit().mtm()))?;
        let handle = Widget::from_nsview(parent, view.clone().into_super())?;
        #[cfg(feature = "accessibility")]
        let a11y = {
            let slot = Rc::new(RefCell::new(None));
            *view.ivars().a11y.borrow_mut() = Rc::downgrade(&slot);
            slot
        };
        Ok(Self {
            view,
            handle,
            #[cfg(feature = "accessibility")]
            a11y,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        catch(|| {
            self.view.ivars().cursor.set(cursor);
            if let Some(window) = self.view.window() {
                window.invalidateCursorRectsForView(&self.view);
            }
            if self.view.ivars().hovered.get() {
                cursor_from_shape(cursor).set();
            }
        })
    }

    pub fn set_mouse_capture(&mut self, _capture: bool) -> Result<()> {
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        catch(|| {
            if let Some(window) = self.view.window() {
                window.makeFirstResponder(Some(&self.view));
            }
        })
    }

    pub fn is_focused(&self) -> Result<bool> {
        catch(|| {
            self.view
                .window()
                .and_then(|w| w.firstResponder())
                .is_some_and(|r| {
                    std::ptr::eq(
                        Retained::as_ptr(&r).cast::<std::ffi::c_void>(),
                        Retained::as_ptr(&self.view).cast::<std::ffi::c_void>(),
                    )
                })
        })
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.view.ivars().mouse_down.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.view.ivars().mouse_up.wait().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.view.ivars().mouse_move.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.view.ivars().mouse_enter.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.view.ivars().mouse_leave.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.view.ivars().mouse_scroll.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.view.ivars().keyboard.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.view.ivars().keyboard.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.view.ivars().keyboard.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.view.ivars().focus_in.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.view.ivars().focus_out.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.view.ivars().context_menu.wait().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        if self.a11y.borrow().is_some() {
            return self.update_accessibility(initial_tree);
        }
        let is_focused = self.view.is_effectively_focused();
        catch(|| {
            let alive = Rc::new(Cell::new(true));
            let action_handler = AppKitA11yActionHandler {
                alive: alive.clone(),
                pending: Rc::new(RefCell::new(VecDeque::new())),
                callback: Rc::downgrade(&self.view.ivars().accessibility_action),
            };
            let adapter = unsafe {
                accesskit_macos::Adapter::new(
                    Retained::as_ptr(&self.view)
                        .cast::<std::ffi::c_void>()
                        .cast_mut(),
                    is_focused,
                    action_handler,
                )
            };
            let activation = AppKitA11yActivationHandler {
                snapshot: A11yTreeSnapshot::from_initial(&initial_tree),
            };
            *self.a11y.borrow_mut() = Some(AppKitA11y {
                adapter,
                activation,
                alive,
            });
            unsafe {
                let nc = NSNotificationCenter::defaultCenter();
                nc.addObserver_selector_name_object(
                    &self.view,
                    sel!(winioWindowKeyChanged:),
                    Some(NSWindowDidBecomeKeyNotification),
                    None,
                );
                nc.addObserver_selector_name_object(
                    &self.view,
                    sel!(winioWindowKeyChanged:),
                    Some(NSWindowDidResignKeyNotification),
                    None,
                );
            }
        })
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        let events = {
            let mut slot = self.a11y.borrow_mut();
            if let Some(a) = slot.as_mut() {
                a.activation.snapshot.apply(&update);
                a.adapter.update_if_active(|| update)
            } else {
                None
            }
        };
        if let Some(events) = events {
            events.raise();
        }
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        self.view.ivars().accessibility_action.wait().await
    }
}

winio_handle::impl_as_widget!(CanvasImpl, handle);

#[derive(Debug)]
pub struct Canvas {
    handle: CanvasImpl,
}

#[inherit_methods(from = "self.handle")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = CanvasImpl::new(parent)?;
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn scale_factor(&self) -> Result<f64> {
        catch(|| {
            let s = self.handle.scale_factor();
            if s.is_finite() && s > 0.0 { s } else { 1.0 }
        })
    }

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let size = self.size()?;
        Ok(DrawingContext::new(size, self))
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.handle.wait_mouse_down().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.handle.wait_mouse_up().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.handle.wait_mouse_move().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.handle.wait_mouse_enter().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.handle.wait_mouse_leave().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.handle.wait_mouse_wheel().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.handle.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.handle.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.handle.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.handle.wait_focus_in().await
    }

    pub async fn wait_focus_out(&self) {
        self.handle.wait_focus_out().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.handle.wait_context_menu().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        self.handle.enable_accessibility(initial_tree)
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        self.handle.update_accessibility(update)
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        self.handle.wait_accessibility_action().await
    }
}

winio_handle::impl_as_widget!(Canvas, handle);

#[derive(Debug, Default)]
struct CanvasViewIvars {
    mouse_down: Callback<MouseEvent>,
    mouse_up: Callback<MouseEvent>,
    mouse_move: Callback<MouseMoveEvent>,
    mouse_enter: Callback<()>,
    mouse_leave: Callback<()>,
    mouse_scroll: Callback<MouseWheelEvent>,
    focus_in: Callback<()>,
    focus_out: Callback<()>,
    context_menu: Callback<Point>,
    #[cfg(feature = "accessibility")]
    accessibility_action: Rc<Callback<accesskit::ActionRequest>>,
    #[cfg(feature = "accessibility")]
    a11y: RefCell<Weak<RefCell<Option<AppKitA11y>>>>,
    cursor: Cell<CursorShape>,
    hovered: Cell<bool>,
    keyboard: Keyboard,
    canvas: CanvasState,
}

define_class! {
    #[unsafe(super(NSView))]
    #[name = "WinioCanvasView"]
    #[ivars = CanvasViewIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct CanvasView;

    #[allow(non_snake_case)]
    impl CanvasView {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(CanvasViewIvars::default());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(acceptsFirstResponder))]
        unsafe fn acceptsFirstResponder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        unsafe fn becomeFirstResponder(&self) -> bool {
            let _keep_alive = self.retain();
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted {
                self.ivars().keyboard.sync_modifiers(NSEvent::modifierFlags_class());
                #[cfg(feature = "accessibility")]
                self.sync_a11y_focus();
                self.ivars().focus_in.signal::<GlobalRuntime>(());
            }
            accepted
        }

        #[unsafe(method(resignFirstResponder))]
        unsafe fn resignFirstResponder(&self) -> bool {
            let _keep_alive = self.retain();
            let accepted: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if accepted {
                #[cfg(feature = "accessibility")]
                self.set_a11y_focus(false);
                self.ivars().focus_out.signal::<GlobalRuntime>(());
            }
            accepted
        }

        #[cfg(feature = "accessibility")]
        #[unsafe(method(winioWindowKeyChanged:))]
        unsafe fn winioWindowKeyChanged(&self, notification: &NSNotification) {
            let matches_window = self.window().is_some_and(|w| {
                notification.object().is_some_and(|obj| {
                    std::ptr::eq(
                        Retained::as_ptr(&obj).cast::<std::ffi::c_void>(),
                        Retained::as_ptr(&w).cast::<std::ffi::c_void>(),
                    )
                })
            });
            if matches_window {
                self.sync_a11y_focus();
            }
        }

        #[cfg(feature = "accessibility")]
        #[unsafe(method(accessibilityChildren))]
        unsafe fn accessibilityChildren(&self) -> *mut AnyObject {
            if let Some(slot) = self.ivars().a11y.borrow().upgrade()
                && let Some(a11y) = slot.borrow_mut().as_mut()
            {
                return a11y
                    .adapter
                    .view_children(&mut a11y.activation)
                    .cast::<AnyObject>();
            }
            unsafe { msg_send![super(self), accessibilityChildren] }
        }

        #[cfg(feature = "accessibility")]
        #[unsafe(method(accessibilityFocusedUIElement))]
        unsafe fn accessibilityFocusedUIElement(&self) -> *mut AnyObject {
            if let Some(slot) = self.ivars().a11y.borrow().upgrade()
                && let Some(a11y) = slot.borrow_mut().as_mut()
            {
                return a11y
                    .adapter
                    .focus(&mut a11y.activation)
                    .cast::<AnyObject>();
            }
            unsafe { msg_send![super(self), accessibilityFocusedUIElement] }
        }

        #[cfg(feature = "accessibility")]
        #[unsafe(method(accessibilityHitTest:))]
        unsafe fn accessibilityHitTest(&self, point: NSPoint) -> *mut AnyObject {
            if let Some(slot) = self.ivars().a11y.borrow().upgrade()
                && let Some(a11y) = slot.borrow_mut().as_mut()
            {
                let ak_pt = accesskit_macos::NSPoint::new(point.x, point.y);
                return a11y
                    .adapter
                    .hit_test(ak_pt, &mut a11y.activation)
                    .cast::<AnyObject>();
            }
            unsafe { msg_send![super(self), accessibilityHitTest: point] }
        }

        #[unsafe(method(updateTrackingAreas))]
        unsafe fn updateTrackingAreas(&self) {
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::CursorUpdate
                | NSTrackingAreaOptions::ActiveInKeyWindow
                | NSTrackingAreaOptions::InVisibleRect
                | NSTrackingAreaOptions::EnabledDuringMouseDrag;
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
        }

        #[unsafe(method(resetCursorRects))]
        unsafe fn resetCursorRects(&self) {
            let cursor = cursor_from_shape(self.ivars().cursor.get());
            self.addCursorRect_cursor(self.bounds(), &cursor);
        }

        #[unsafe(method(cursorUpdate:))]
        unsafe fn cursorUpdate(&self, _event: &NSEvent) {
            cursor_from_shape(self.ivars().cursor.get()).set();
        }

        #[unsafe(method(keyDown:))]
        unsafe fn keyDown(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.ivars().keyboard.key_down(event);
            if self.window().is_some() {
                self.ivars().keyboard.key_char(event);
            }
        }

        #[unsafe(method(keyUp:))]
        unsafe fn keyUp(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.ivars().keyboard.key_up(event);
        }

        #[unsafe(method(flagsChanged:))]
        unsafe fn flagsChanged(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.ivars().keyboard.flags_changed(event.modifierFlags());
        }

        #[unsafe(method(drawRect:))]
        unsafe fn drawRect(&self, _rect: NSRect) {
            let Some(ns_context) = NSGraphicsContext::currentContext() else {
                error!("Cannot get current NSGraphicsContext");
                return;
            };
            let context = ns_context.CGContext();
            CGContext::clip_to_rect(Some(&context), self.bounds());
            self.ivars().canvas.draw_rect(&context);
        }

        #[unsafe(method(mouseDown:))]
        unsafe fn mouseDown(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            let ctrl_click = event
                .modifierFlags()
                .contains(NSEventModifierFlags::Control);
            let pos = self.event_point(event);
            self.handle_mouse_down(event);
            if ctrl_click && self.window().is_some() {
                self.ivars().context_menu.signal::<GlobalRuntime>(pos);
            }
        }

        #[unsafe(method(rightMouseDown:))]
        unsafe fn rightMouseDown(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            let pos = self.event_point(event);
            self.handle_mouse_down(event);
            if self.window().is_some() {
                self.ivars().context_menu.signal::<GlobalRuntime>(pos);
            }
        }

        #[unsafe(method(otherMouseDown:))]
        unsafe fn otherMouseDown(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.handle_mouse_down(event);
        }

        #[unsafe(method(mouseUp:))]
        unsafe fn mouseUp(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.handle_mouse_up(event);
        }

        #[unsafe(method(rightMouseUp:))]
        unsafe fn rightMouseUp(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.handle_mouse_up(event);
        }

        #[unsafe(method(otherMouseUp:))]
        unsafe fn otherMouseUp(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            self.handle_mouse_up(event);
        }

        #[unsafe(method(mouseDragged:))]
        unsafe fn mouseDragged(&self, event: &NSEvent) {
            self.handle_mouse_move(event);
        }

        #[unsafe(method(rightMouseDragged:))]
        unsafe fn rightMouseDragged(&self, event: &NSEvent) {
            self.handle_mouse_move(event);
        }

        #[unsafe(method(otherMouseDragged:))]
        unsafe fn otherMouseDragged(&self, event: &NSEvent) {
            self.handle_mouse_move(event);
        }

        #[unsafe(method(mouseMoved:))]
        unsafe fn mouseMoved(&self, event: &NSEvent) {
            self.handle_mouse_move(event);
        }

        #[unsafe(method(mouseEntered:))]
        unsafe fn mouseEntered(&self, _event: &NSEvent) {
            self.ivars().hovered.set(true);
            self.ivars().mouse_enter.signal::<GlobalRuntime>(());
        }

        #[unsafe(method(mouseExited:))]
        unsafe fn mouseExited(&self, _event: &NSEvent) {
            self.ivars().hovered.set(false);
            self.ivars().mouse_leave.signal::<GlobalRuntime>(());
        }

        #[unsafe(method(scrollWheel:))]
        unsafe fn scrollWheel(&self, event: &NSEvent) {
            if event.r#type() == NSEventType::ScrollWheel {
                let pos = self.event_point(event);
                let mods = modifiers_from_ns(event.modifierFlags());
                let mode = if event.hasPreciseScrollingDeltas() {
                    WheelDeltaMode::Pixels
                } else {
                    WheelDeltaMode::Lines
                };
                self.ivars().mouse_scroll.signal::<GlobalRuntime>(
                    MouseWheelEvent::new(
                        Vector::new(event.scrollingDeltaX(), event.scrollingDeltaY()),
                        mode,
                        pos,
                        mods,
                    ),
                );
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        unsafe fn menuForEvent(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            let pos = self.event_point(event);
            self.ivars().context_menu.signal::<GlobalRuntime>(pos);
            None
        }
    }
}

impl CanvasView {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }

    #[cfg(feature = "accessibility")]
    fn is_effectively_focused(&self) -> bool {
        self.window().is_some_and(|w| {
            w.isKeyWindow()
                && w.firstResponder().is_some_and(|r| {
                    std::ptr::eq(
                        Retained::as_ptr(&r).cast::<std::ffi::c_void>(),
                        std::ptr::from_ref(self).cast::<std::ffi::c_void>(),
                    )
                })
        })
    }

    #[cfg(feature = "accessibility")]
    fn set_a11y_focus(&self, is_focused: bool) {
        let events = self.ivars().a11y.borrow().upgrade().and_then(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|a| a.adapter.update_view_focus_state(is_focused))
        });
        if let Some(events) = events {
            events.raise();
        }
    }

    #[cfg(feature = "accessibility")]
    fn sync_a11y_focus(&self) {
        self.set_a11y_focus(self.is_effectively_focused());
    }

    fn event_point(&self, event: &NSEvent) -> Point {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        transform_cgpoint(from_cgsize(self.bounds().size), p)
    }

    fn handle_mouse_down(&self, event: &NSEvent) {
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self));
        }
        let pos = self.event_point(event);
        let button = mouse_button(event);
        let mods = modifiers_from_ns(event.modifierFlags());
        let click_count = event.clickCount().clamp(1, u8::MAX as _) as u8;
        self.ivars()
            .mouse_down
            .signal::<GlobalRuntime>(MouseEvent::new(pos, button, mods, click_count));
    }

    fn handle_mouse_up(&self, event: &NSEvent) {
        let pos = self.event_point(event);
        let button = mouse_button(event);
        let mods = modifiers_from_ns(event.modifierFlags());
        let click_count = event.clickCount().clamp(1, u8::MAX as _) as u8;
        self.ivars()
            .mouse_up
            .signal::<GlobalRuntime>(MouseEvent::new(pos, button, mods, click_count));
    }

    fn handle_mouse_move(&self, event: &NSEvent) {
        let pos = self.event_point(event);
        let mods = modifiers_from_ns(event.modifierFlags());
        self.ivars()
            .mouse_move
            .signal::<GlobalRuntime>(MouseMoveEvent::new(pos, mods));
    }
}

fn mouse_button(event: &NSEvent) -> MouseButton {
    match event.r#type() {
        NSEventType::LeftMouseDown | NSEventType::LeftMouseUp | NSEventType::LeftMouseDragged => {
            MouseButton::Left
        }
        NSEventType::RightMouseDown
        | NSEventType::RightMouseUp
        | NSEventType::RightMouseDragged => MouseButton::Right,
        NSEventType::OtherMouseDown
        | NSEventType::OtherMouseUp
        | NSEventType::OtherMouseDragged => {
            if event.buttonNumber() == 2 {
                MouseButton::Middle
            } else {
                MouseButton::Other
            }
        }
        _ => MouseButton::Other,
    }
}

impl ContextOwner for Canvas {
    fn canvas_state(&self) -> &CanvasState {
        &self.handle.view.ivars().canvas
    }

    fn draw_factor(&self) -> f64 {
        self.handle
            .view
            .window()
            .map(|w| w.backingScaleFactor())
            .unwrap_or(1.0)
    }

    fn refresh(&mut self) -> Result<()> {
        catch(|| self.handle.view.setNeedsDisplay(true))
    }
}
