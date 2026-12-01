use std::cell::Cell;

use compio_log::*;
use inherit_methods_macro::inherit_methods;
use objc2::{
    AnyThread, DeclaredClass, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
};
use objc2_app_kit::{
    NSCursor, NSEvent, NSEventType, NSGraphicsContext, NSMenu, NSTrackingArea,
    NSTrackingAreaOptions, NSView,
};
use objc2_core_graphics::CGContext;
use objc2_foundation::{MainThreadMarker, NSRect};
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

#[derive(Debug)]
pub(crate) struct CanvasImpl {
    view: Retained<CanvasView>,
    handle: Widget,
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
        Ok(Self { view, handle })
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
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted {
                self.ivars().keyboard.sync_modifiers(NSEvent::modifierFlags_class());
                self.ivars().focus_in.signal::<GlobalRuntime>(());
            }
            accepted
        }

        #[unsafe(method(resignFirstResponder))]
        unsafe fn resignFirstResponder(&self) -> bool {
            let accepted: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if accepted {
                self.ivars().focus_out.signal::<GlobalRuntime>(());
            }
            accepted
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
            self.ivars().keyboard.key_down(event);
            self.ivars().keyboard.key_char(event);
        }

        #[unsafe(method(keyUp:))]
        unsafe fn keyUp(&self, event: &NSEvent) {
            self.ivars().keyboard.key_up(event);
        }

        #[unsafe(method(flagsChanged:))]
        unsafe fn flagsChanged(&self, event: &NSEvent) {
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
            self.handle_mouse_down(event);
        }

        #[unsafe(method(rightMouseDown:))]
        unsafe fn rightMouseDown(&self, event: &NSEvent) {
            let pos = self.event_point(event);
            self.handle_mouse_down(event);
            self.ivars().context_menu.signal::<GlobalRuntime>(pos);
        }

        #[unsafe(method(otherMouseDown:))]
        unsafe fn otherMouseDown(&self, event: &NSEvent) {
            self.handle_mouse_down(event);
        }

        #[unsafe(method(mouseUp:))]
        unsafe fn mouseUp(&self, event: &NSEvent) {
            self.handle_mouse_up(event);
        }

        #[unsafe(method(rightMouseUp:))]
        unsafe fn rightMouseUp(&self, event: &NSEvent) {
            self.handle_mouse_up(event);
        }

        #[unsafe(method(otherMouseUp:))]
        unsafe fn otherMouseUp(&self, event: &NSEvent) {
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
