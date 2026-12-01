use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    f64::consts::{FRAC_PI_2, PI},
    io,
    mem::size_of,
    rc::Rc,
};
#[cfg(feature = "accessibility")]
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Weak,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use compio_log::error;
#[cfg(feature = "accessibility")]
use gtk4::prelude::DrawingAreaExt;
use gtk4::{
    EventControllerFocus, EventControllerMotion, EventControllerScroll, EventControllerScrollFlags,
    GestureClick,
    cairo::{
        Content, Context, Filter, Format, ImageSurface, LinearGradient, Matrix, Operator,
        RadialGradient, RecordingSurface,
    },
    gdk::{
        ScrollUnit, Texture,
        prelude::{SurfaceExt, TextureExt, TextureExtManual},
    },
    glib::{Propagation, object::Cast},
    pango::{
        Context as PangoContext, FontDescription, Layout, SCALE as PANGO_SCALE, Style, Weight,
    },
    prelude::{DrawingAreaExtManual, EventControllerExt, GestureSingleExt, NativeExt, WidgetExt},
};
use image::{DynamicImage, ImageBuffer};
use inherit_methods_macro::inherit_methods;
use pangocairo::functions::show_layout;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    BitmapRect, BitmapSize, BrushPen, Color, CursorShape, DrawingImageOptions, Font,
    InterpolationMode, KeyEvent, LinearGradientBrush, MouseButton, MouseEvent, MouseMoveEvent,
    MouseWheelEvent, Point, RadialGradientBrush, Rect, RectBox, RelativePoint, RelativeToLogical,
    Size, SolidColorBrush, Transform, Vector, WheelDeltaMode, collect_strided,
};

use crate::{
    Error, GlobalRuntime, Image, Result,
    platform::{Keyboard, modifiers_from_gdk},
    widgets::Widget,
};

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
struct GtkA11yBridge {
    id: u64,
    alive: AtomicBool,
    pending: Mutex<VecDeque<accesskit::ActionRequest>>,
    snapshot: Mutex<A11yTreeSnapshot>,
}

#[cfg(feature = "accessibility")]
type GtkA11yCallbackEntry = (Arc<GtkA11yBridge>, Weak<Callback<accesskit::ActionRequest>>);

#[cfg(feature = "accessibility")]
thread_local! {
    static GTK_A11Y_CALLBACKS: RefCell<HashMap<u64, GtkA11yCallbackEntry>> =
        RefCell::new(HashMap::new());
}

#[cfg(feature = "accessibility")]
fn next_gtk_a11y_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(feature = "accessibility")]
fn drain_gtk_a11y_actions(id: u64) {
    let entry = GTK_A11Y_CALLBACKS.with(|map| map.borrow().get(&id).cloned());
    let Some((bridge, cb_weak)) = entry else {
        return;
    };
    let Some(cb) = cb_weak.upgrade() else {
        return;
    };
    let actions: Vec<_> = bridge
        .pending
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default();
    for req in actions {
        if !bridge.alive.load(Ordering::Acquire) {
            break;
        }
        cb.signal::<GlobalRuntime>(req);
    }
}

#[cfg(feature = "accessibility")]
struct GtkA11yActivationHandler {
    bridge: Arc<GtkA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActivationHandler for GtkA11yActivationHandler {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.bridge
            .snapshot
            .lock()
            .ok()
            .map(|snap| snap.to_full_update())
    }
}

#[cfg(feature = "accessibility")]
struct GtkA11yActionHandler {
    bridge: Arc<GtkA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for GtkA11yActionHandler {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if !self.bridge.alive.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut queue) = self.bridge.pending.lock() {
            queue.push_back(request);
        }
        let id = self.bridge.id;
        gtk4::glib::MainContext::default().invoke(move || {
            drain_gtk_a11y_actions(id);
        });
    }
}

#[cfg(feature = "accessibility")]
struct GtkA11yDeactivationHandler;

#[cfg(feature = "accessibility")]
impl accesskit::DeactivationHandler for GtkA11yDeactivationHandler {
    fn deactivate_accessibility(&mut self) {}
}

#[cfg(feature = "accessibility")]
struct GtkA11y {
    adapter: accesskit_unix::Adapter,
    bridge: Arc<GtkA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl std::fmt::Debug for GtkA11y {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GtkA11y").finish_non_exhaustive()
    }
}

/// Shared implementation of the canvases.
///
/// It owns the widget that receives the input events and the handle that
/// controls the geometry, so that [`Canvas`] and [`WgpuCanvas`] do not have to
/// duplicate any of it.
#[derive(Debug)]
pub(crate) struct CanvasImpl {
    on_move: Rc<Callback<MouseMoveEvent>>,
    on_enter: Rc<Callback<()>>,
    on_leave: Rc<Callback<()>>,
    on_pressed: Rc<Callback<MouseEvent>>,
    on_released: Rc<Callback<MouseEvent>>,
    on_scroll: Rc<Callback<MouseWheelEvent>>,
    on_focus_in: Rc<Callback<()>>,
    on_focus_out: Rc<Callback<()>>,
    on_context_menu: Rc<Callback<Point>>,
    #[cfg(feature = "accessibility")]
    on_a11y_action: Rc<Callback<accesskit::ActionRequest>>,
    #[cfg(feature = "accessibility")]
    a11y: Rc<RefCell<Option<GtkA11y>>>,
    keyboard: Keyboard,
    area: gtk4::DrawingArea,
    handle: Widget,
}

#[cfg(feature = "accessibility")]
impl Drop for CanvasImpl {
    fn drop(&mut self) {
        if let Some(a11y) = self.a11y.borrow_mut().take() {
            a11y.bridge.alive.store(false, Ordering::Release);
            GTK_A11Y_CALLBACKS.with(|map| {
                map.borrow_mut().remove(&a11y.bridge.id);
            });
        }
    }
}

#[inherit_methods(from = "self.handle")]
impl CanvasImpl {
    /// Create the input sink inside `parent`.
    ///
    /// `area` receives the input events, while `outer` is the widget that
    /// occupies space in the layout. Both are the same widget for [`Canvas`],
    /// whereas [`WgpuCanvas`] wraps the area into an overlay.
    pub fn new(
        parent: impl AsContainer,
        area: gtk4::DrawingArea,
        outer: gtk4::Widget,
    ) -> Result<Self> {
        let handle = Widget::new(parent, outer)?;
        let keyboard = Keyboard::new(&area);

        let on_move = Rc::new(Callback::new());
        let on_enter = Rc::new(Callback::new());
        let on_leave = Rc::new(Callback::new());
        let on_pressed = Rc::new(Callback::new());
        let on_released = Rc::new(Callback::new());
        let on_scroll = Rc::new(Callback::new());
        let on_focus_in = Rc::new(Callback::new());
        let on_focus_out = Rc::new(Callback::new());
        let on_context_menu = Rc::new(Callback::new());
        let last_pos = Rc::new(Cell::new(Point::zero()));

        let controller = EventControllerMotion::new();
        controller.connect_enter({
            let on_enter = on_enter.clone();
            let last_pos = last_pos.clone();
            move |_, x, y| {
                last_pos.set(Point::new(x, y));
                on_enter.signal::<GlobalRuntime>(());
            }
        });
        controller.connect_leave({
            let on_leave = on_leave.clone();
            move |_| {
                on_leave.signal::<GlobalRuntime>(());
            }
        });
        controller.connect_motion({
            let on_move = on_move.clone();
            let last_pos = last_pos.clone();
            move |controller, x, y| {
                let pos = Point::new(x, y);
                last_pos.set(pos);
                let mods = modifiers_from_gdk(controller.current_event_state());
                on_move.signal::<GlobalRuntime>(MouseMoveEvent::new(pos, mods));
            }
        });
        area.add_controller(controller);

        const fn gtk_current_button(b: u32) -> MouseButton {
            match b {
                1 => MouseButton::Left,
                2 => MouseButton::Middle,
                3 => MouseButton::Right,
                _ => MouseButton::Other,
            }
        }

        let controller = GestureClick::new();
        controller.set_button(0);
        controller.connect_pressed({
            let on_pressed = on_pressed.clone();
            let on_context_menu = on_context_menu.clone();
            let last_pos = last_pos.clone();
            move |controller, n_press, x, y| {
                if let Some(widget) = controller.widget() {
                    widget.grab_focus();
                }
                let pos = Point::new(x, y);
                last_pos.set(pos);
                let button = gtk_current_button(controller.current_button());
                let mods = modifiers_from_gdk(controller.current_event_state());
                let click_count = n_press.clamp(1, u8::MAX as i32) as u8;
                on_pressed.signal::<GlobalRuntime>(MouseEvent::new(pos, button, mods, click_count));
                if button == MouseButton::Right {
                    on_context_menu.signal::<GlobalRuntime>(pos);
                }
            }
        });
        controller.connect_released({
            let on_released = on_released.clone();
            let last_pos = last_pos.clone();
            move |controller, n_press, x, y| {
                let pos = Point::new(x, y);
                last_pos.set(pos);
                let button = gtk_current_button(controller.current_button());
                let mods = modifiers_from_gdk(controller.current_event_state());
                let click_count = n_press.clamp(1, u8::MAX as i32) as u8;
                on_released.signal::<GlobalRuntime>(MouseEvent::new(
                    pos,
                    button,
                    mods,
                    click_count,
                ));
            }
        });
        area.add_controller(controller);

        let controller = EventControllerScroll::new(EventControllerScrollFlags::BOTH_AXES);
        controller.connect_scroll({
            let on_scroll = on_scroll.clone();
            let last_pos = last_pos.clone();
            move |controller, dx, dy| {
                let (mode, delta) = match controller.unit() {
                    ScrollUnit::Surface => (WheelDeltaMode::Pixels, Vector::new(dx, -dy)),
                    _ => (WheelDeltaMode::Lines, Vector::new(dx * 3.0, -dy * 3.0)),
                };
                let mods = modifiers_from_gdk(controller.current_event_state());
                on_scroll.signal::<GlobalRuntime>(MouseWheelEvent::new(
                    delta,
                    mode,
                    last_pos.get(),
                    mods,
                ));
                Propagation::Stop
            }
        });
        area.add_controller(controller);

        #[cfg(feature = "accessibility")]
        let on_a11y_action = Rc::new(Callback::new());
        #[cfg(feature = "accessibility")]
        let a11y: Rc<RefCell<Option<GtkA11y>>> = Rc::new(RefCell::new(None));

        let controller = EventControllerFocus::new();
        controller.connect_enter({
            let on_focus_in = on_focus_in.clone();
            #[cfg(feature = "accessibility")]
            let a11y = a11y.clone();
            move |_| {
                #[cfg(feature = "accessibility")]
                if let Some(a) = a11y.borrow_mut().as_mut() {
                    a.adapter.update_window_focus_state(true);
                }
                on_focus_in.signal::<GlobalRuntime>(());
            }
        });
        controller.connect_leave({
            let on_focus_out = on_focus_out.clone();
            let pressed_keys = keyboard.pressed_keys();
            #[cfg(feature = "accessibility")]
            let a11y = a11y.clone();
            move |_| {
                pressed_keys.borrow_mut().clear();
                #[cfg(feature = "accessibility")]
                if let Some(a) = a11y.borrow_mut().as_mut() {
                    a.adapter.update_window_focus_state(false);
                }
                on_focus_out.signal::<GlobalRuntime>(());
            }
        });
        area.add_controller(controller);

        #[cfg(feature = "accessibility")]
        area.connect_resize({
            let a11y = a11y.clone();
            move |area, width, height| {
                if let Some(a) = a11y.borrow_mut().as_mut() {
                    let scale = area
                        .native()
                        .and_then(|n| n.surface())
                        .map(|s| s.scale())
                        .filter(|s| s.is_finite() && *s > 0.0)
                        .unwrap_or_else(|| area.scale_factor().max(1) as f64);
                    let bounds = accesskit::Rect {
                        x0: 0.0,
                        y0: 0.0,
                        x1: (width.max(0) as f64) * scale,
                        y1: (height.max(0) as f64) * scale,
                    };
                    a.adapter.set_root_window_bounds(bounds, bounds);
                }
            }
        });

        Ok(Self {
            on_move,
            on_enter,
            on_leave,
            on_pressed,
            on_released,
            on_scroll,
            on_focus_in,
            on_focus_out,
            on_context_menu,
            #[cfg(feature = "accessibility")]
            on_a11y_action,
            #[cfg(feature = "accessibility")]
            a11y,
            keyboard,
            area,
            handle,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.handle.set_loc(p)?;
        #[cfg(feature = "accessibility")]
        if let Some(a11y) = self.a11y.borrow_mut().as_mut() {
            self.sync_a11y_bounds(&mut a11y.adapter);
        }
        Ok(())
    }

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.handle.set_size(s)?;
        #[cfg(feature = "accessibility")]
        if let Some(a11y) = self.a11y.borrow_mut().as_mut() {
            self.sync_a11y_bounds(&mut a11y.adapter);
        }
        Ok(())
    }

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    /// The widget that receives the input events.
    pub fn area(&self) -> &gtk4::DrawingArea {
        &self.area
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let scale = self
            .area
            .native()
            .and_then(|n| n.surface())
            .map(|s| s.scale())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or_else(|| self.area.scale_factor().max(1) as f64);
        Ok(scale)
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        let name = match cursor {
            CursorShape::Default => "default",
            CursorShape::Pointer => "pointer",
            CursorShape::OpenHand => "grab",
            CursorShape::ClosedHand => "grabbing",
            CursorShape::Crosshair => "crosshair",
            CursorShape::Text => "text",
            CursorShape::ResizeWE => "ew-resize",
            CursorShape::ResizeNS => "ns-resize",
            CursorShape::ResizeNWSE => "nwse-resize",
            CursorShape::ResizeNESW => "nesw-resize",
            CursorShape::Move => "move",
            CursorShape::NotAllowed => "not-allowed",
            _ => "default",
        };
        self.area.set_cursor_from_name(Some(name));
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, _capture: bool) -> Result<()> {
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        self.area.grab_focus();
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.area.has_focus())
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.on_pressed.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.on_released.wait().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.on_move.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.on_enter.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.on_leave.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.on_scroll.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.keyboard.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.keyboard.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.keyboard.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.on_focus_in.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.on_focus_out.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.on_context_menu.wait().await
    }

    #[cfg(feature = "accessibility")]
    fn sync_a11y_bounds(&self, adapter: &mut accesskit_unix::Adapter) {
        let scale = self.scale_factor().unwrap_or(1.0);
        let bounds = accesskit::Rect {
            x0: 0.0,
            y0: 0.0,
            x1: (self.area.width().max(0) as f64) * scale,
            y1: (self.area.height().max(0) as f64) * scale,
        };
        adapter.set_root_window_bounds(bounds, bounds);
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        if self.a11y.borrow().is_some() {
            return self.update_accessibility(initial_tree);
        }
        let id = next_gtk_a11y_id();
        let bridge = Arc::new(GtkA11yBridge {
            id,
            alive: AtomicBool::new(true),
            pending: Mutex::new(VecDeque::new()),
            snapshot: Mutex::new(A11yTreeSnapshot::from_initial(&initial_tree)),
        });
        GTK_A11Y_CALLBACKS.with(|map| {
            map.borrow_mut()
                .insert(id, (bridge.clone(), Rc::downgrade(&self.on_a11y_action)));
        });
        let mut adapter = accesskit_unix::Adapter::new(
            GtkA11yActivationHandler {
                bridge: bridge.clone(),
            },
            GtkA11yActionHandler {
                bridge: bridge.clone(),
            },
            GtkA11yDeactivationHandler,
        );
        self.sync_a11y_bounds(&mut adapter);
        adapter.update_window_focus_state(self.area.has_focus());
        *self.a11y.borrow_mut() = Some(GtkA11y { adapter, bridge });
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        if let Some(a11y) = self.a11y.borrow_mut().as_mut() {
            if let Ok(mut snap) = a11y.bridge.snapshot.lock() {
                snap.apply(&update);
            }
            self.sync_a11y_bounds(&mut a11y.adapter);
            a11y.adapter.update_if_active(|| update);
        }
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        self.on_a11y_action.wait().await
    }
}

winio_handle::impl_as_widget!(CanvasImpl, handle);

#[derive(Debug)]
pub struct Canvas {
    handle: CanvasImpl,
    surface: Rc<RefCell<RecordingSurface>>,
}

#[inherit_methods(from = "self.handle")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let area = gtk4::DrawingArea::new();
        let handle = CanvasImpl::new(parent, area.clone(), area.clone().upcast())?;

        let surface = Rc::new(RefCell::new(RecordingSurface::create(
            Content::ColorAlpha,
            None,
        )?));

        area.set_draw_func({
            let surface = surface.clone();
            move |_, ctx, _, _| {
                if let Err(_e) = (|| {
                    ctx.set_source_surface(&*surface.borrow(), 0.0, 0.0)?;
                    ctx.paint()
                })() {
                    error!("Canvas draw error: {_e:?}");
                }
            }
        });

        Ok(Self { handle, surface })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let surface = RecordingSurface::create(Content::ColorAlpha, None)?;
        let ctx = Context::new(&surface)?;
        let pango = self.handle.area().pango_context();
        Ok(DrawingContext {
            surface: Some(surface),
            ctx,
            pango,
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            target: ContextTarget::Canvas(self),
        })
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

pub struct DrawingContext<'a> {
    surface: Option<RecordingSurface>,
    ctx: Context,
    pango: PangoContext,
    interpolation_mode: InterpolationMode,
    clip_depth: usize,
    target: ContextTarget<'a>,
}

enum ContextTarget<'a> {
    Canvas(&'a mut Canvas),
    /// Keeps the image alive while the context is active.
    Image(#[allow(dead_code)] &'a mut DrawingImage),
}

impl ContextTarget<'_> {
    fn width(&self) -> i32 {
        match self {
            ContextTarget::Canvas(canvas) => canvas.handle.area().width(),
            ContextTarget::Image(image) => image.0.width(),
        }
    }
}

#[inline]
fn to_trans(mut rect: Rect) -> RelativeToLogical {
    if rect.size.width == 0.0 {
        rect.size.width = 0.1;
    }
    if rect.size.height == 0.0 {
        rect.size.height = 0.1;
    }
    RelativeToLogical::scale(rect.size.width, rect.size.height)
        .then_translate(rect.origin.to_vector())
}

impl DrawingContext<'_> {
    pub fn set_transform(&mut self, transform: Transform) -> Result<()> {
        self.ctx.set_matrix(Matrix::new(
            transform.m11,
            transform.m12,
            transform.m21,
            transform.m22,
            transform.m31,
            transform.m32,
        ));
        Ok(())
    }

    pub fn transform(&self) -> Result<Transform> {
        let m = self.ctx.matrix();
        Ok(Transform::new(
            m.xx(),
            m.yx(),
            m.xy(),
            m.yy(),
            m.x0(),
            m.y0(),
        ))
    }

    pub fn clear(&mut self, color: Color) -> Result<()> {
        self.ctx.save()?;
        self.ctx.identity_matrix();
        self.ctx.set_operator(Operator::Source);
        self.ctx.set_source_rgba(
            color.r as f64 / 255.0,
            color.g as f64 / 255.0,
            color.b as f64 / 255.0,
            color.a as f64 / 255.0,
        );
        self.ctx.paint()?;
        self.ctx.restore()?;
        Ok(())
    }

    pub fn push_clip(&mut self, rect: Rect) -> Result<()> {
        let w = rect.size.width.max(0.0);
        let h = rect.size.height.max(0.0);
        self.ctx.save()?;
        self.ctx.new_path();
        self.ctx.rectangle(rect.origin.x, rect.origin.y, w, h);
        self.ctx.clip();
        self.clip_depth += 1;
        Ok(())
    }

    pub fn pop_clip(&mut self) -> Result<()> {
        if self.clip_depth > 0 {
            let matrix = self.ctx.matrix();
            self.ctx.restore()?;
            self.ctx.set_matrix(matrix);
            self.clip_depth -= 1;
        }
        Ok(())
    }

    pub fn interpolation_mode(&self) -> InterpolationMode {
        self.interpolation_mode
    }

    pub fn set_interpolation_mode(&mut self, mode: InterpolationMode) {
        self.interpolation_mode = mode;
    }

    #[inline]
    fn set_brush(&self, brush: impl Brush, rect: Rect) -> Result<()> {
        brush.set(&self.ctx, to_trans(rect))
    }

    #[inline]
    fn set_pen(&self, pen: impl Pen, rect: Rect) -> Result<()> {
        pen.set(&self.ctx, to_trans(rect))
    }

    fn path_arc(&self, rect: Rect, start: f64, end: f64, pie: bool) {
        let save_matrix = self.ctx.matrix();
        let rate = rect.size.height / rect.size.width;
        self.ctx.scale(1.0, rate);
        self.ctx.new_path();
        let center = rect.center();
        if pie {
            self.ctx.move_to(center.x, center.y / rate);
        }
        self.ctx
            .arc(center.x, center.y / rate, rect.size.width / 2.0, start, end);
        if pie {
            self.ctx.close_path();
        }
        self.ctx.set_matrix(save_matrix);
    }

    fn path_rect(&self, rect: Rect) {
        self.ctx.new_path();
        self.ctx.rectangle(
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        );
    }

    fn path_round_rect(&self, rect: Rect, round: Size) {
        let save_matrix = self.ctx.matrix();
        self.ctx.scale(1.0, round.height / round.width);
        self.ctx.new_sub_path();
        self.ctx.arc(
            rect.origin.x + rect.size.width - round.width,
            rect.origin.y + round.height,
            round.width,
            -FRAC_PI_2,
            0.0,
        );
        self.ctx.arc(
            rect.origin.x + rect.size.width - round.width,
            rect.origin.y + rect.size.height - round.height,
            round.width,
            0.0,
            FRAC_PI_2,
        );
        self.ctx.arc(
            rect.origin.x + round.width,
            rect.origin.y + rect.size.height - round.height,
            round.width,
            FRAC_PI_2,
            PI,
        );
        self.ctx.arc(
            rect.origin.x + round.width,
            rect.origin.y + round.height,
            round.width,
            PI,
            FRAC_PI_2 * 3.0,
        );
        self.ctx.close_path();
        self.ctx.set_matrix(save_matrix);
    }

    pub fn draw_path(&mut self, pen: impl Pen, path: &DrawingPath) -> Result<()> {
        let (x, y, width, height) = path.surface.ink_extents();
        let rect = Rect::new(Point::new(x, y), Size::new(width, height));
        pen.set(&path.ctx, to_trans(rect))?;
        path.ctx.stroke()?;
        self.ctx.set_source_surface(&path.surface, 0.0, 0.0)?;
        self.ctx.paint()?;
        Ok(())
    }

    pub fn fill_path(&mut self, brush: impl Brush, path: &DrawingPath) -> Result<()> {
        let (x, y, width, height) = path.surface.ink_extents();
        let rect = Rect::new(Point::new(x, y), Size::new(width, height));
        brush.set(&path.ctx, to_trans(rect))?;
        path.ctx.stroke()?;
        self.ctx.set_source_surface(&path.surface, 0.0, 0.0)?;
        self.ctx.paint()?;
        Ok(())
    }

    pub fn draw_arc(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.path_arc(rect, start, end, false);
        self.set_pen(pen, rect)?;
        self.ctx.stroke()?;
        Ok(())
    }

    pub fn draw_pie(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.path_arc(rect, start, end, true);
        self.set_pen(pen, rect)?;
        self.ctx.stroke()?;
        Ok(())
    }

    pub fn fill_pie(&mut self, brush: impl Brush, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.path_arc(rect, start, end, true);
        self.set_brush(brush, rect)?;
        self.ctx.fill()?;
        Ok(())
    }

    pub fn draw_ellipse(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.draw_arc(pen, rect, 0.0, PI * 2.0)
    }

    pub fn fill_ellipse(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.fill_pie(brush, rect, 0.0, PI * 2.0)
    }

    pub fn draw_line(&mut self, pen: impl Pen, start: Point, end: Point) -> Result<()> {
        let rect = RectBox::new(
            Point::new(start.x.min(end.x), start.y.min(end.y)),
            Point::new(start.x.max(end.x), start.y.max(end.y)),
        )
        .to_rect();
        self.ctx.new_path();
        self.ctx.move_to(start.x, start.y);
        self.ctx.line_to(end.x, end.y);
        self.set_pen(pen, rect)?;
        self.ctx.stroke()?;
        Ok(())
    }

    pub fn draw_rect(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.path_rect(rect);
        self.set_pen(pen, rect)?;
        self.ctx.stroke()?;
        Ok(())
    }

    pub fn fill_rect(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.path_rect(rect);
        self.set_brush(brush, rect)?;
        self.ctx.fill()?;
        Ok(())
    }

    pub fn draw_round_rect(&mut self, pen: impl Pen, rect: Rect, round: Size) -> Result<()> {
        self.path_round_rect(rect, round);
        self.set_pen(pen, rect)?;
        self.ctx.stroke()?;
        Ok(())
    }

    pub fn fill_round_rect(&mut self, brush: impl Brush, rect: Rect, round: Size) -> Result<()> {
        self.path_round_rect(rect, round);
        self.set_brush(brush, rect)?;
        self.ctx.fill()?;
        Ok(())
    }

    fn measure_str_impl(&self, font: &Font, text: &str) -> (Size, Layout) {
        let layout = Layout::new(&self.pango);
        layout.set_text(text);
        let mut desp = FontDescription::from_string(&font.family);
        desp.set_size((font.size / 1.33) as i32 * PANGO_SCALE);
        if font.italic {
            desp.set_style(Style::Italic);
        }
        desp.set_weight(match font.effective_weight() {
            winio_primitive::FontWeight::Light => Weight::Light,
            winio_primitive::FontWeight::Normal => Weight::Normal,
            winio_primitive::FontWeight::Medium => Weight::Medium,
            winio_primitive::FontWeight::SemiBold => Weight::Semibold,
            winio_primitive::FontWeight::Bold => Weight::Bold,
        });
        layout.set_font_description(Some(&desp));
        layout.set_width(self.target.width() * PANGO_SCALE);

        let (width, height) = layout.pixel_size();
        (Size::new(width as f64, height as f64), layout)
    }

    pub fn draw_str(
        &mut self,
        brush: impl Brush,
        font: Font,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<()> {
        let (size, layout) = self.measure_str_impl(&font, text);
        let (width, height) = (size.width, size.height);

        let x = pos.x - width * anchor.x;
        let y = pos.y - height * anchor.y;
        let rect = Rect::new(Point::new(x, y), Size::new(width, height));

        self.ctx.move_to(rect.origin.x, rect.origin.y);
        self.set_brush(brush, rect)?;
        show_layout(&self.ctx, &layout);
        Ok(())
    }

    pub fn measure_str(&self, font: Font, text: &str) -> Result<Size> {
        Ok(self.measure_str_impl(&font, text).0)
    }

    pub fn create_image(&self, image: Cow<'_, DynamicImage>) -> Result<DrawingImage> {
        self.create_image_with_options(image, DrawingImageOptions::default())
    }

    pub fn create_image_with_options(
        &self,
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        DrawingImage::from_image_with_options(image, options)
    }

    pub fn create_image_from_rgba_bytes(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        DrawingImage::from_rgba_bytes(width, height, pixels, options)
    }

    pub fn draw_image(
        &mut self,
        image: &DrawingImage,
        rect: Rect,
        clip: Option<BitmapRect>,
    ) -> Result<()> {
        self.ctx.save()?;

        let clip = if let Some(clip) = clip {
            self.ctx.rectangle(
                rect.origin.x,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
            );
            self.ctx.clip();
            clip
        } else {
            BitmapRect::from(image.size()?)
        };

        self.ctx.new_path();
        let scalex = rect.width() / clip.width() as f64;
        let scaley = rect.height() / clip.height() as f64;
        self.ctx.translate(rect.origin.x, rect.origin.y);
        self.ctx.scale(scalex, scaley);
        self.ctx
            .set_source_surface(&image.0, -(clip.origin.x as f64), -(clip.origin.y as f64))?;
        let filter = match self.interpolation_mode {
            InterpolationMode::NearestNeighbor => Filter::Nearest,
            InterpolationMode::Linear => Filter::Bilinear,
            InterpolationMode::HighQuality => Filter::Best,
        };
        self.ctx.source().set_filter(filter);
        self.ctx.paint()?;
        self.ctx.restore()?;
        Ok(())
    }

    pub fn create_path_builder(&self, start: Point) -> Result<DrawingPathBuilder> {
        DrawingPathBuilder::new(start)
    }

    pub fn close(self) -> Result<()> {
        Ok(())
    }
}

impl Drop for DrawingContext<'_> {
    fn drop(&mut self) {
        while self.clip_depth > 0 {
            let _ = self.ctx.restore();
            self.clip_depth -= 1;
        }
        if let ContextTarget::Canvas(canvas) = &mut self.target {
            *canvas.surface.borrow_mut() =
                self.surface.take().expect("DrawingContext dropped twice");
            canvas.handle.area().queue_draw();
        }
    }
}

pub type DrawingPath = DrawingPathBuilder;

pub struct DrawingPathBuilder {
    surface: RecordingSurface,
    ctx: Context,
}

impl DrawingPathBuilder {
    fn new(start: Point) -> Result<Self> {
        let surface = RecordingSurface::create(Content::ColorAlpha, None)?;
        let ctx = Context::new(&surface)?;
        ctx.new_path();
        ctx.move_to(start.x, start.y);
        Ok(Self { surface, ctx })
    }

    pub fn add_line(&mut self, p: Point) -> Result<()> {
        self.ctx.line_to(p.x, p.y);
        Ok(())
    }

    pub fn add_arc(
        &mut self,
        center: Point,
        radius: Size,
        start: f64,
        end: f64,
        clockwise: bool,
    ) -> Result<()> {
        let save_matrix = self.ctx.matrix();
        let rate = radius.height / radius.width;
        self.ctx.scale(1.0, rate);
        if clockwise {
            self.ctx
                .arc(center.x, center.y / rate, radius.width, start, end);
        } else {
            self.ctx
                .arc_negative(center.x, center.y / rate, radius.width, start, end);
        }
        self.ctx.set_matrix(save_matrix);
        Ok(())
    }

    pub fn add_bezier(&mut self, p1: Point, p2: Point, p3: Point) -> Result<()> {
        self.ctx.curve_to(p1.x, p1.y, p2.x, p2.y, p3.x, p3.y);
        Ok(())
    }

    pub fn build(self, close: bool) -> Result<DrawingPath> {
        if close {
            self.ctx.close_path();
        }
        Ok(self)
    }
}

/// Drawing brush.
pub trait Brush {
    #[doc(hidden)]
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()>;
}

impl<B: Brush> Brush for &'_ B {
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()> {
        (**self).set(ctx, trans)
    }
}

impl Brush for SolidColorBrush {
    fn set(&self, ctx: &Context, _trans: RelativeToLogical) -> Result<()> {
        ctx.set_source_rgba(
            self.color.r as f64 / 255.0,
            self.color.g as f64 / 255.0,
            self.color.b as f64 / 255.0,
            self.color.a as f64 / 255.0,
        );
        Ok(())
    }
}

impl Brush for LinearGradientBrush {
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()> {
        let start = trans.transform_point(self.start);
        let end = trans.transform_point(self.end);
        let p = LinearGradient::new(start.x, start.y, end.x, end.y);
        for stop in &self.stops {
            p.add_color_stop_rgba(
                stop.pos,
                stop.color.r as f64 / 255.0,
                stop.color.g as f64 / 255.0,
                stop.color.b as f64 / 255.0,
                stop.color.a as f64 / 255.0,
            );
        }
        ctx.set_source(&p)?;
        Ok(())
    }
}

impl Brush for RadialGradientBrush {
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()> {
        let trans = trans.then_scale(1.0, self.radius.height / self.radius.width);
        let p = RadialGradient::new(
            self.origin.x,
            self.origin.y,
            0.0,
            self.center.x,
            self.center.y,
            self.radius.width,
        );
        p.set_matrix(Matrix::new(
            trans.m11, trans.m12, trans.m21, trans.m22, trans.m31, trans.m32,
        ));
        for stop in &self.stops {
            p.add_color_stop_rgba(
                stop.pos,
                stop.color.r as f64 / 255.0,
                stop.color.g as f64 / 255.0,
                stop.color.b as f64 / 255.0,
                stop.color.a as f64 / 255.0,
            );
        }
        ctx.set_source(&p)?;
        Ok(())
    }
}

/// Drawing pen.
pub trait Pen {
    #[doc(hidden)]
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()>;
}

impl<P: Pen> Pen for &'_ P {
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()> {
        (**self).set(ctx, trans)
    }
}

impl<B: Brush> Pen for BrushPen<B> {
    fn set(&self, ctx: &Context, trans: RelativeToLogical) -> Result<()> {
        self.brush.set(ctx, trans)?;
        ctx.set_line_width(self.width);
        Ok(())
    }
}

const CAIRO_FORMAT_RGB96F: Format = Format::__Unknown(6);
const CAIRO_FORMAT_RGBA128F: Format = Format::__Unknown(7);

pub struct DrawingImage(ImageSurface);

impl DrawingImage {
    /// Create an empty image filled with transparent pixels.
    pub fn new(size: BitmapSize) -> Result<Self> {
        let width = size.width as i32;
        let height = size.height as i32;
        let stride = CAIRO_FORMAT_RGBA128F.stride_for_width(width as _)?;
        let buffer = F32Buffer::zeroed(stride as usize * height as usize);
        let surface =
            ImageSurface::create_for_data(buffer, CAIRO_FORMAT_RGBA128F, width, height, stride)?;
        Ok(Self(surface))
    }

    fn from_image_with_options(
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<Self> {
        let width = image.width();
        let height = image.height();
        if width == 0 || height == 0 {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions must be non-zero",
            )));
        }
        // Use Cairo's native 32-bit ARgb32 fast path for 8-bit images and
        // whenever `retain_cpu_copy` is false (4x smaller than RGBA128F).
        let use_argb32 = !options.retain_cpu_copy
            || matches!(
                image.as_ref(),
                DynamicImage::ImageRgba8(_)
                    | DynamicImage::ImageRgb8(_)
                    | DynamicImage::ImageLuma8(_)
                    | DynamicImage::ImageLumaA8(_)
            );
        if use_argb32 {
            let buffer = match image {
                Cow::Owned(DynamicImage::ImageRgba8(img)) => {
                    let mut raw = img.into_raw();
                    rgba8_to_cairo_argb32(&mut raw);
                    raw
                }
                Cow::Borrowed(DynamicImage::ImageRgba8(img)) => {
                    let mut raw = img.as_raw().clone();
                    rgba8_to_cairo_argb32(&mut raw);
                    raw
                }
                Cow::Owned(DynamicImage::ImageRgb8(img)) => rgb8_to_cairo_argb32(img.as_raw()),
                Cow::Borrowed(DynamicImage::ImageRgb8(img)) => rgb8_to_cairo_argb32(img.as_raw()),
                Cow::Owned(img) => {
                    let mut raw = img.into_rgba8().into_raw();
                    rgba8_to_cairo_argb32(&mut raw);
                    raw
                }
                Cow::Borrowed(img) => {
                    let mut raw = img.to_rgba8().into_raw();
                    rgba8_to_cairo_argb32(&mut raw);
                    raw
                }
            };
            let stride = Format::ARgb32.stride_for_width(width)?;
            let buffer =
                pack_rows_for_stride(buffer, width as usize * 4, height as usize, stride as usize);
            let surface = ImageSurface::create_for_data(
                buffer,
                Format::ARgb32,
                width as _,
                height as _,
                stride as _,
            )?;
            return Ok(Self(surface));
        }

        let (format, buffer): (Format, F32Buffer) = match image {
            Cow::Owned(image) => match image {
                DynamicImage::ImageRgb32F(image) => {
                    (CAIRO_FORMAT_RGB96F, F32Buffer(image.into_raw()))
                }
                DynamicImage::ImageRgb16(_) => (
                    CAIRO_FORMAT_RGB96F,
                    F32Buffer(image.into_rgb32f().into_raw()),
                ),
                DynamicImage::ImageRgba32F(image) => {
                    (CAIRO_FORMAT_RGBA128F, premultiplied(image.into_raw()))
                }
                _ => (
                    CAIRO_FORMAT_RGBA128F,
                    premultiplied(image.into_rgba32f().into_raw()),
                ),
            },
            Cow::Borrowed(image) => match image {
                DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgb16(_) => {
                    (CAIRO_FORMAT_RGB96F, F32Buffer(image.to_rgb32f().into_raw()))
                }
                DynamicImage::ImageRgba32F(_) => (
                    CAIRO_FORMAT_RGBA128F,
                    premultiplied(image.to_rgba32f().into_raw()),
                ),
                _ => (
                    CAIRO_FORMAT_RGBA128F,
                    premultiplied(image.to_rgba32f().into_raw()),
                ),
            },
        };
        let stride = format.stride_for_width(width)?;
        let surface =
            ImageSurface::create_for_data(buffer, format, width as _, height as _, stride as _)?;
        Ok(Self(surface))
    }

    fn from_rgba_bytes(
        width: u32,
        height: u32,
        pixels: &[u8],
        _options: DrawingImageOptions,
    ) -> Result<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| {
                Error::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "image dimensions overflow",
                ))
            })?;
        if width == 0 || height == 0 || pixels.len() < expected {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid RGBA image dimensions or buffer length",
            )));
        }
        let mut buffer = pixels[..expected].to_vec();
        rgba8_to_cairo_argb32(&mut buffer);
        let stride = Format::ARgb32.stride_for_width(width)?;
        let buffer =
            pack_rows_for_stride(buffer, width as usize * 4, height as usize, stride as usize);
        let surface = ImageSurface::create_for_data(
            buffer,
            Format::ARgb32,
            width as _,
            height as _,
            stride as _,
        )?;
        Ok(Self(surface))
    }

    pub(crate) fn from_texture(texture: &Texture) -> Result<Self> {
        let mut surface = ImageSurface::create(Format::ARgb32, texture.width(), texture.height())?;
        let stride = surface.stride() as usize;
        texture.download(&mut surface.data()?, stride);
        Ok(Self(surface))
    }

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let ctx = Context::new(&self.0)?;
        Ok(DrawingContext {
            surface: None,
            ctx,
            pango: PangoContext::new(),
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            target: ContextTarget::Image(self),
        })
    }

    fn to_dynamic_image(&self) -> Result<DynamicImage> {
        let width = self.0.width() as u32;
        let height = self.0.height() as u32;
        let stride = self.0.stride() as usize;
        let fmt = self.0.format();
        with_data(&self.0, |data| match fmt {
            Format::ARgb32 => {
                let mut pixels =
                    collect_strided::<u8>(data, stride, width as usize * 4, height as usize);
                cairo_argb32_to_rgba8(&mut pixels);
                Ok(DynamicImage::ImageRgba8(
                    ImageBuffer::from_raw(width, height, pixels).expect("invalid image buffer"),
                ))
            }
            CAIRO_FORMAT_RGB96F => {
                let pixels = collect_strided(data, stride, width as usize * 12, height as usize);
                Ok(DynamicImage::ImageRgb32F(
                    ImageBuffer::from_raw(width, height, pixels).expect("invalid image buffer"),
                ))
            }
            CAIRO_FORMAT_RGBA128F => {
                let mut pixels =
                    collect_strided(data, stride, width as usize * 16, height as usize);
                unpremultiply_rgba_f32(&mut pixels);
                Ok(DynamicImage::ImageRgba32F(
                    ImageBuffer::from_raw(width, height, pixels).expect("invalid image buffer"),
                ))
            }
            _ => Err(Error::NotSupported),
        })
    }

    pub fn size(&self) -> Result<BitmapSize> {
        Ok(BitmapSize::new(
            self.0.width() as usize,
            self.0.height() as usize,
        ))
    }
}

#[inline]
fn with_data<T>(surface: &ImageSurface, f: impl FnOnce(&[u8]) -> Result<T>) -> Result<T> {
    let mut result = None;
    surface.with_data(|data| {
        result = Some(f(data));
    })?;
    result.ok_or(Error::NotSupported).flatten()
}

/// Premultiply the alpha channel of RGBA float pixels.
fn premultiply_rgba_f32(pixels: &mut [f32]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = pixel[3];
        if a == 0.0 {
            pixel[0] = 0.0;
            pixel[1] = 0.0;
            pixel[2] = 0.0;
        } else if a != 1.0 {
            pixel[0] *= a;
            pixel[1] *= a;
            pixel[2] *= a;
        }
    }
}

/// Unpremultiply the alpha channel of RGBA float pixels.
fn unpremultiply_rgba_f32(pixels: &mut [f32]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = pixel[3];
        if a != 0.0 && a != 1.0 {
            pixel[0] /= a;
            pixel[1] /= a;
            pixel[2] /= a;
        }
    }
}

/// An owned buffer of `f32` pixels that Cairo reads as bytes.
///
/// Cairo's `RGB96F`/`RGBA128F` surfaces interpret the data as `f32`, so the
/// allocation must be aligned for `f32`. Casting a `Vec<f32>` to a `Vec<u8>`
/// with `bytemuck::cast_vec` is not possible (the alignments differ), so the
/// buffer keeps the original `Vec<f32>` and exposes it as bytes.
struct F32Buffer(Vec<f32>);

impl F32Buffer {
    fn zeroed(bytes: usize) -> Self {
        Self(vec![0.0; bytes.div_ceil(size_of::<f32>())])
    }
}

impl AsMut<[u8]> for F32Buffer {
    fn as_mut(&mut self) -> &mut [u8] {
        bytemuck::cast_slice_mut(&mut self.0)
    }
}

/// Premultiply the alpha channel and keep the pixels as `f32`.
fn premultiplied(mut pixels: Vec<f32>) -> F32Buffer {
    premultiply_rgba_f32(&mut pixels);
    F32Buffer(pixels)
}

/// Repack tightly packed rows into `stride`-byte rows when Cairo's required
/// stride exceeds `row_bytes` (zero-cost no-op in the common aligned case).
fn pack_rows_for_stride(
    buffer: Vec<u8>,
    row_bytes: usize,
    height: usize,
    stride: usize,
) -> Vec<u8> {
    if stride == row_bytes {
        return buffer;
    }
    let mut padded = vec![0u8; stride * height];
    for y in 0..height {
        let src_start = y * row_bytes;
        let dst_start = y * stride;
        padded[dst_start..dst_start + row_bytes]
            .copy_from_slice(&buffer[src_start..src_start + row_bytes]);
    }
    padded
}

/// Convert straight-alpha RGBA8 pixels in place into native-endian Cairo
/// `Format::ARgb32` (`0xAARRGGBB` premultiplied).
fn rgba8_to_cairo_argb32(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        let word = if a == 0 {
            0u32
        } else if a == 255 {
            (0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
        } else {
            let alpha = a as u16;
            let pr = ((r as u16 * alpha + 127) / 255) as u32;
            let pg = ((g as u16 * alpha + 127) / 255) as u32;
            let pb = ((b as u16 * alpha + 127) / 255) as u32;
            ((a as u32) << 24) | (pr << 16) | (pg << 8) | pb
        };
        pixel.copy_from_slice(&word.to_ne_bytes());
    }
}

/// Convert packed RGB8 pixels into native-endian Cairo `Format::ARgb32`.
fn rgb8_to_cairo_argb32(pixels: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (pixels.len() / 3) * 4];
    for (src, dst) in pixels
        .as_chunks::<3>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0.iter_mut())
    {
        let [r, g, b] = *src;
        let word = (0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        dst.copy_from_slice(&word.to_ne_bytes());
    }
    out
}

/// Convert native-endian Cairo `Format::ARgb32` pixels in place into
/// straight-alpha RGBA8.
fn cairo_argb32_to_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let word = u32::from_ne_bytes(*pixel);
        let a = ((word >> 24) & 0xFF) as u8;
        let pr = ((word >> 16) & 0xFF) as u8;
        let pg = ((word >> 8) & 0xFF) as u8;
        let pb = (word & 0xFF) as u8;
        if a == 0 {
            *pixel = [0, 0, 0, 0];
        } else if a == 255 {
            *pixel = [pr, pg, pb, 255];
        } else {
            let alpha = a as u16;
            pixel[0] = ((pr as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            pixel[1] = ((pg as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            pixel[2] = ((pb as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            pixel[3] = a;
        }
    }
}

impl TryFrom<&DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        Image::new(Cow::Owned(value.to_dynamic_image()?))
    }
}

impl TryFrom<DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        Image::try_from(&value)
    }
}

impl TryFrom<&DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        value.to_dynamic_image()
    }
}

impl TryFrom<DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        value.to_dynamic_image()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cairo_argb32_roundtrip_is_endian_safe() {
        let original = vec![
            0xFF, 0x20, 0x40, 0xFF, // opaque
            0x00, 0x00, 0x00, 0x00, // transparent
            0x80, 0x40, 0xC0, 0x80, // semi-transparent
        ];
        let mut buf = original.clone();
        rgba8_to_cairo_argb32(&mut buf);
        assert_eq!(
            u32::from_ne_bytes(buf[0..4].try_into().unwrap()),
            0xFFFF_2040
        );
        assert_eq!(
            u32::from_ne_bytes(buf[4..8].try_into().unwrap()),
            0x0000_0000
        );
        cairo_argb32_to_rgba8(&mut buf);
        assert_eq!(buf[0..4], original[0..4]);
        assert_eq!(buf[4..8], original[4..8]);
        assert_eq!(buf[11], 0x80);
        assert!((buf[8] as i16 - 0x80).abs() <= 1);
        assert!((buf[9] as i16 - 0x40).abs() <= 1);
        assert!((buf[10] as i16 - 0xC0).abs() <= 1);

        let rgb = [0x11, 0x22, 0x33];
        let argb = rgb8_to_cairo_argb32(&rgb);
        assert_eq!(
            u32::from_ne_bytes(argb[0..4].try_into().unwrap()),
            0xFF11_2233
        );
    }

    #[test]
    fn gtk_drawing_context_clip_clear_transform_and_rgba_bytes() {
        let mut target = DrawingImage::new(BitmapSize::new(16, 16)).unwrap();
        {
            let mut ctx = target.context().unwrap();
            assert_eq!(ctx.interpolation_mode(), InterpolationMode::Linear);

            // Reject invalid RGBA buffers cleanly.
            assert!(
                ctx.create_image_from_rgba_bytes(0, 4, &[0; 16], DrawingImageOptions::default())
                    .is_err()
            );
            assert!(
                ctx.create_image_from_rgba_bytes(2, 2, &[0; 12], DrawingImageOptions::default())
                    .is_err()
            );

            ctx.clear(Color::new(10, 20, 30, 255)).unwrap();

            ctx.push_clip(Rect::new(Point::new(4.0, 4.0), Size::new(8.0, 8.0)))
                .unwrap();
            let translated = Transform::translation(2.0, 0.0);
            ctx.set_transform(translated).unwrap();
            ctx.fill_rect(
                SolidColorBrush::new(Color::new(255, 0, 0, 255)),
                Rect::new(Point::new(-4.0, 0.0), Size::new(20.0, 16.0)),
            )
            .unwrap();
            ctx.pop_clip().unwrap();
            assert_eq!(ctx.transform().unwrap(), translated);
            ctx.pop_clip().unwrap();

            ctx.set_transform(Transform::identity()).unwrap();
            let src_pixels = [0, 0, 0, 255, 255, 255, 255, 255];
            let src = ctx
                .create_image_from_rgba_bytes(
                    2,
                    1,
                    &src_pixels,
                    DrawingImageOptions::new().with_retain_cpu_copy(false),
                )
                .unwrap();
            ctx.set_interpolation_mode(InterpolationMode::NearestNeighbor);
            assert_eq!(ctx.interpolation_mode(), InterpolationMode::NearestNeighbor);
            ctx.draw_image(
                &src,
                Rect::new(Point::new(0.0, 0.0), Size::new(4.0, 2.0)),
                None,
            )
            .unwrap();
            ctx.close().unwrap();
        }

        let rgba = target.to_dynamic_image().unwrap().to_rgba8();
        assert_eq!(rgba.get_pixel(14, 14).0, [10, 20, 30, 255]);
        assert_eq!(rgba.get_pixel(6, 6).0, [255, 0, 0, 255]);
        assert_eq!(rgba.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(rgba.get_pixel(3, 0).0, [255, 255, 255, 255]);
    }
}
