use std::{borrow::Cow, cell::RefCell, mem::MaybeUninit, pin::Pin};
#[cfg(feature = "accessibility")]
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use compio_log::error;
use cxx::{ExternType, UniquePtr, type_id};
use image::DynamicImage;
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    BitmapRect, BrushPen, Color, CursorShape, DrawingImageOptions, Font, InterpolationMode,
    KeyEvent, LinearGradientBrush, Modifiers, MouseButton, MouseEvent, MouseMoveEvent,
    MouseWheelEvent, Point, RadialGradientBrush, Rect, RectBox, RelativePoint, RelativeToLogical,
    Size, SolidColorBrush, Transform, Vector, WheelDeltaMode,
};

use crate::{
    DrawingImage, Error, GlobalRuntime, Result,
    common::QString,
    platform::{KeyCharCallback, key_code},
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
struct QtA11yBridge {
    id: u64,
    alive: AtomicBool,
    pending: Mutex<VecDeque<accesskit::ActionRequest>>,
    snapshot: Mutex<A11yTreeSnapshot>,
}

#[cfg(feature = "accessibility")]
type QtA11yCallbackEntry = (Arc<QtA11yBridge>, Weak<Callback<accesskit::ActionRequest>>);

#[cfg(feature = "accessibility")]
thread_local! {
    static QT_A11Y_CALLBACKS: RefCell<HashMap<u64, QtA11yCallbackEntry>> =
        RefCell::new(HashMap::new());
}

#[cfg(feature = "accessibility")]
fn next_qt_a11y_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(feature = "accessibility")]
fn drain_qt_a11y_actions(id: u64) {
    let entry = QT_A11Y_CALLBACKS.with(|map| map.borrow().get(&id).cloned());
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
struct QtA11yActivationHandler {
    bridge: Arc<QtA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActivationHandler for QtA11yActivationHandler {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.bridge
            .snapshot
            .lock()
            .ok()
            .map(|snap| snap.to_full_update())
    }
}

#[cfg(feature = "accessibility")]
struct QtA11yActionHandler {
    bridge: Arc<QtA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for QtA11yActionHandler {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if !self.bridge.alive.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut queue) = self.bridge.pending.lock() {
            queue.push_back(request);
        }
        ffi::canvas_post_a11y_wake(drain_qt_a11y_actions, self.bridge.id);
    }
}

#[cfg(feature = "accessibility")]
struct QtA11yDeactivationHandler;

#[cfg(feature = "accessibility")]
impl accesskit::DeactivationHandler for QtA11yDeactivationHandler {
    fn deactivate_accessibility(&mut self) {}
}

#[cfg(feature = "accessibility")]
struct QtA11y {
    adapter: accesskit_unix::Adapter,
    bridge: Arc<QtA11yBridge>,
}

#[cfg(feature = "accessibility")]
impl std::fmt::Debug for QtA11y {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QtA11y").finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct FocusHook {
    callback: Callback<()>,
    #[cfg(feature = "accessibility")]
    a11y: Rc<RefCell<Option<QtA11y>>>,
}

#[derive(Debug)]
pub struct Canvas {
    on_move: Box<Callback<MouseMoveEvent>>,
    on_enter: Box<Callback<()>>,
    on_leave: Box<Callback<()>>,
    on_press: Box<Callback<MouseEvent>>,
    on_release: Box<Callback<MouseEvent>>,
    on_wheel: Box<Callback<MouseWheelEvent>>,
    on_key_down: Box<Callback<KeyEvent>>,
    on_key_up: Box<Callback<KeyEvent>>,
    on_key_char: Box<KeyCharCallback>,
    on_focus_in: Box<FocusHook>,
    on_focus_out: Box<FocusHook>,
    on_context_menu: Box<Callback<Point>>,
    #[cfg(feature = "accessibility")]
    on_a11y_action: Rc<Callback<accesskit::ActionRequest>>,
    #[cfg(feature = "accessibility")]
    a11y: Rc<RefCell<Option<QtA11y>>>,
    widget: Widget<ffi::QWidget>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        if self.widget.is_alive() {
            let _ = ffi::canvas_disconnect(self.widget.pin_mut());
        }
        #[cfg(feature = "accessibility")]
        if let Some(a11y) = self.a11y.borrow_mut().take() {
            a11y.bridge.alive.store(false, Ordering::Release);
            QT_A11Y_CALLBACKS.with(|map| {
                map.borrow_mut().remove(&a11y.bridge.id);
            });
        }
    }
}

#[inherit_methods(from = "self.widget")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let mut widget = unsafe { ffi::new_canvas(parent.as_container().as_qt()) }?;
        widget.pin_mut().setVisible(true)?;
        let on_move = Box::new(Callback::new());
        let on_enter = Box::new(Callback::new());
        let on_leave = Box::new(Callback::new());
        let on_press = Box::new(Callback::new());
        let on_release = Box::new(Callback::new());
        let on_wheel = Box::new(Callback::new());
        let on_key_down = Box::new(Callback::new());
        let on_key_up = Box::new(Callback::new());
        let on_key_char = Box::<KeyCharCallback>::default();
        #[cfg(feature = "accessibility")]
        let a11y = Rc::new(RefCell::new(None));
        #[cfg(feature = "accessibility")]
        let on_a11y_action = Rc::new(Callback::new());
        let on_focus_in = Box::new(FocusHook {
            callback: Callback::new(),
            #[cfg(feature = "accessibility")]
            a11y: a11y.clone(),
        });
        let on_focus_out = Box::new(FocusHook {
            callback: Callback::new(),
            #[cfg(feature = "accessibility")]
            a11y: a11y.clone(),
        });
        let on_context_menu = Box::new(Callback::new());
        unsafe {
            ffi::canvas_register_move_event(
                widget.pin_mut(),
                Self::on_move,
                on_move.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_enter_event(
                widget.pin_mut(),
                Self::on_enter,
                on_enter.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_leave_event(
                widget.pin_mut(),
                Self::on_leave,
                on_leave.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_press_event(
                widget.pin_mut(),
                Self::on_press,
                on_press.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_release_event(
                widget.pin_mut(),
                Self::on_release,
                on_release.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_wheel_event(
                widget.pin_mut(),
                Self::on_wheel,
                on_wheel.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_key_down_event(
                widget.pin_mut(),
                Self::on_key_down,
                on_key_down.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_key_up_event(
                widget.pin_mut(),
                Self::on_key_up,
                on_key_up.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_key_char_event(
                widget.pin_mut(),
                Self::on_key_char,
                on_key_char.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_focus_in_event(
                widget.pin_mut(),
                Self::on_focus_in,
                on_focus_in.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_focus_out_event(
                widget.pin_mut(),
                Self::on_focus_out,
                on_focus_out.as_ref() as *const _ as _,
            )?;
            ffi::canvas_register_context_menu_event(
                widget.pin_mut(),
                Self::on_context_menu,
                on_context_menu.as_ref() as *const _ as _,
            )?;
        }
        Ok(Self {
            on_move,
            on_enter,
            on_leave,
            on_press,
            on_release,
            on_wheel,
            on_key_down,
            on_key_up,
            on_key_char,
            on_focus_in,
            on_focus_out,
            on_context_menu,
            #[cfg(feature = "accessibility")]
            on_a11y_action,
            #[cfg(feature = "accessibility")]
            a11y,
            widget: Widget::new(widget)?,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.widget.set_loc(p)?;
        #[cfg(feature = "accessibility")]
        if let Some(a11y) = self.a11y.borrow_mut().as_mut() {
            self.sync_a11y_bounds(&mut a11y.adapter);
        }
        Ok(())
    }

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.widget.set_size(s)?;
        #[cfg(feature = "accessibility")]
        if let Some(a11y) = self.a11y.borrow_mut().as_mut() {
            self.sync_a11y_bounds(&mut a11y.adapter);
        }
        Ok(())
    }

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    fn on_move(c: *const u8, x: f64, y: f64, mods: u8) {
        let c = c as *const Callback<MouseMoveEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(MouseMoveEvent::new(
                Point::new(x, y),
                Modifiers::from_bits_truncate(mods),
            ));
        }
    }

    fn on_enter(c: *const u8) {
        let c = c as *const Callback<()>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_leave(c: *const u8) {
        let c = c as *const Callback<()>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_press(c: *const u8, m: QtMouseButton, x: f64, y: f64, mods: u8, click_count: u8) {
        let c = c as *const Callback<MouseEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(MouseEvent::new(
                Point::new(x, y),
                m.into(),
                Modifiers::from_bits_truncate(mods),
                click_count,
            ));
        }
    }

    fn on_release(c: *const u8, m: QtMouseButton, x: f64, y: f64, mods: u8, click_count: u8) {
        let c = c as *const Callback<MouseEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(MouseEvent::new(
                Point::new(x, y),
                m.into(),
                Modifiers::from_bits_truncate(mods),
                click_count,
            ));
        }
    }

    fn on_wheel(c: *const u8, dx: f64, dy: f64, is_pixels: bool, x: f64, y: f64, mods: u8) {
        let c = c as *const Callback<MouseWheelEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            let mode = if is_pixels {
                WheelDeltaMode::Pixels
            } else {
                WheelDeltaMode::Lines
            };
            c.signal::<GlobalRuntime>(MouseWheelEvent::new(
                Vector::new(dx, dy),
                mode,
                Point::new(x, y),
                Modifiers::from_bits_truncate(mods),
            ));
        }
    }

    fn on_key_down(c: *const u8, key: i32, mods: u8, is_repeat: bool) {
        let c = c as *const Callback<KeyEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(KeyEvent::new(
                key_code(key),
                Modifiers::from_bits_truncate(mods),
                is_repeat,
            ));
        }
    }

    fn on_key_up(c: *const u8, key: i32, mods: u8) {
        let c = c as *const Callback<KeyEvent>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(KeyEvent::new(
                key_code(key),
                Modifiers::from_bits_truncate(mods),
                false,
            ));
        }
    }

    fn on_key_char(c: *const u8, text: &QString) {
        let c = c as *const KeyCharCallback;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal(text)
        }
    }

    fn on_focus_in(c: *const u8) {
        let c = c as *const FocusHook;
        if let Some(c) = unsafe { c.as_ref() } {
            #[cfg(feature = "accessibility")]
            if let Some(a11y) = c.a11y.borrow_mut().as_mut() {
                a11y.adapter.update_window_focus_state(true);
            }
            c.callback.signal::<GlobalRuntime>(());
        }
    }

    fn on_focus_out(c: *const u8) {
        let c = c as *const FocusHook;
        if let Some(c) = unsafe { c.as_ref() } {
            #[cfg(feature = "accessibility")]
            if let Some(a11y) = c.a11y.borrow_mut().as_mut() {
                a11y.adapter.update_window_focus_state(false);
            }
            c.callback.signal::<GlobalRuntime>(());
        }
    }

    fn on_context_menu(c: *const u8, x: f64, y: f64) {
        let c = c as *const Callback<Point>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(Point::new(x, y));
        }
    }

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        DrawingContext::new(ffi::canvas_new_painter(self.widget.pin_mut())?, self)
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.on_press.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.on_release.wait().await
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
        self.on_wheel.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.on_key_down.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.on_key_up.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.on_key_char.wait().await
    }

    pub async fn wait_focus_in(&self) {
        self.on_focus_in.callback.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.on_focus_out.callback.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.on_context_menu.wait().await
    }

    #[cfg(feature = "accessibility")]
    fn sync_a11y_bounds(&self, adapter: &mut accesskit_unix::Adapter) {
        if let Ok(rc) = ffi::canvas_global_bounds(self.widget.as_ref()) {
            let bounds = accesskit::Rect {
                x0: rc.0.origin.x,
                y0: rc.0.origin.y,
                x1: rc.0.origin.x + rc.0.size.width,
                y1: rc.0.origin.y + rc.0.size.height,
            };
            adapter.set_root_window_bounds(bounds, bounds);
        }
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        if self.a11y.borrow().is_some() {
            return self.update_accessibility(initial_tree);
        }
        let id = next_qt_a11y_id();
        let bridge = Arc::new(QtA11yBridge {
            id,
            alive: AtomicBool::new(true),
            pending: Mutex::new(VecDeque::new()),
            snapshot: Mutex::new(A11yTreeSnapshot::from_initial(&initial_tree)),
        });
        QT_A11Y_CALLBACKS.with(|map| {
            map.borrow_mut()
                .insert(id, (bridge.clone(), Rc::downgrade(&self.on_a11y_action)));
        });
        let mut adapter = accesskit_unix::Adapter::new(
            QtA11yActivationHandler {
                bridge: bridge.clone(),
            },
            QtA11yActionHandler {
                bridge: bridge.clone(),
            },
            QtA11yDeactivationHandler,
        );
        self.sync_a11y_bounds(&mut adapter);
        adapter.update_window_focus_state(self.is_focused().unwrap_or(false));
        *self.a11y.borrow_mut() = Some(QtA11y { adapter, bridge });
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

winio_handle::impl_as_widget!(Canvas, widget);

pub struct DrawingContext<'a> {
    painter: RefCell<UniquePtr<ffi::QPainter>>,
    size: Size,
    target: ContextTarget<'a>,
    interpolation_mode: InterpolationMode,
    clip_depth: usize,
    ended: bool,
}

enum ContextTarget<'a> {
    Canvas(&'a mut Canvas),
    /// Keeps the image alive while the painter is active.
    Image(#[allow(dead_code)] &'a mut DrawingImage),
}

impl<'a> DrawingContext<'a> {
    fn new(painter: UniquePtr<ffi::QPainter>, canvas: &'a mut Canvas) -> Result<Self> {
        Ok(Self {
            painter: RefCell::new(painter),
            size: canvas.size()?,
            target: ContextTarget::Canvas(canvas),
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            ended: false,
        })
    }

    pub(crate) fn new_image(
        painter: UniquePtr<ffi::QPainter>,
        image: &'a mut DrawingImage,
    ) -> Result<Self> {
        let size = image.size()?;
        Ok(Self {
            painter: RefCell::new(painter),
            size: Size::new(size.width as f64, size.height as f64),
            target: ContextTarget::Image(image),
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            ended: false,
        })
    }
}

impl Drop for DrawingContext<'_> {
    fn drop(&mut self) {
        if let Err(_e) = self.end() {
            error!("Failed to end drawing context: {_e:?}");
        }
    }
}

#[inline]
fn to_trans(rect: Rect) -> RelativeToLogical {
    RelativeToLogical::scale(rect.size.width, rect.size.height)
        .then_translate(rect.origin.to_vector())
}

fn drawing_angle(angle: f64) -> i32 {
    (-angle * 180.0 / std::f64::consts::PI * 16.0).round() as i32
}

impl DrawingContext<'_> {
    fn end(&mut self) -> Result<()> {
        if !self.ended {
            while self.clip_depth > 0 {
                ffi::painter_pop_clip(self.painter.get_mut().pin_mut())?;
                self.clip_depth -= 1;
            }
            self.painter.get_mut().pin_mut().end()?;
            if let ContextTarget::Canvas(canvas) = &mut self.target {
                canvas.widget.pin_mut().update()?;
            }
            self.ended = true;
        }
        Ok(())
    }

    pub fn close(mut self) -> Result<()> {
        self.end()
    }

    pub fn set_transform(&mut self, transform: Transform) -> Result<()> {
        let painter = self.painter.get_mut();
        if transform == Transform::identity() {
            painter.pin_mut().resetTransform()?;
        } else {
            ffi::painter_set_transform(painter.pin_mut(), &transform.into())?;
        }
        Ok(())
    }

    pub fn transform(&self) -> Result<Transform> {
        let painter = self.painter.borrow();
        let t = ffi::painter_get_transform(&painter)?;
        Ok(t.into())
    }

    pub fn clear(&mut self, color: Color) -> Result<()> {
        ffi::painter_clear(
            self.painter.get_mut().pin_mut(),
            &color.into(),
            self.size.width,
            self.size.height,
        )?;
        Ok(())
    }

    pub fn push_clip(&mut self, rect: Rect) -> Result<()> {
        let rect = Rect::new(
            rect.origin,
            Size::new(rect.size.width.max(0.0), rect.size.height.max(0.0)),
        );
        ffi::painter_push_clip(self.painter.get_mut().pin_mut(), &QRectF(rect))?;
        self.clip_depth += 1;
        Ok(())
    }

    pub fn pop_clip(&mut self) -> Result<()> {
        if self.clip_depth > 0 {
            ffi::painter_pop_clip(self.painter.get_mut().pin_mut())?;
            self.clip_depth -= 1;
        }
        Ok(())
    }

    pub fn interpolation_mode(&self) -> InterpolationMode {
        self.interpolation_mode
    }

    pub fn set_interpolation_mode(&mut self, mode: InterpolationMode) {
        self.interpolation_mode = mode;
        let smooth = mode != InterpolationMode::NearestNeighbor;
        let _ = ffi::painter_set_smooth_pixmap_transform(self.painter.get_mut().pin_mut(), smooth);
    }

    fn set_brush(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        let painter = self.painter.get_mut();
        painter.pin_mut().setBrush(&brush.create(to_trans(rect))?)?;
        painter.pin_mut().setPen_color(&QColor::transparent())?;
        Ok(())
    }

    fn set_pen(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        let painter = self.painter.get_mut();
        painter.pin_mut().setPen(&pen.create(to_trans(rect))?)?;
        painter
            .pin_mut()
            .setBrush(&ffi::new_brush(&QColor::transparent())?)?;
        Ok(())
    }

    pub fn draw_path(&mut self, pen: impl Pen, path: &DrawingPath) -> Result<()> {
        let rect = path.0.boundingRect()?;
        self.set_pen(pen, rect.0)?;
        self.painter.get_mut().pin_mut().drawPath(&path.0)?;
        Ok(())
    }

    pub fn fill_path(&mut self, brush: impl Brush, path: &DrawingPath) -> Result<()> {
        let rect = path.0.boundingRect()?;
        self.set_brush(brush, rect.0)?;
        self.painter.get_mut().pin_mut().drawPath(&path.0)?;
        Ok(())
    }

    pub fn draw_arc(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.set_pen(pen, rect)?;
        self.painter.get_mut().pin_mut().drawArc(
            &QRectF(rect),
            drawing_angle(start),
            drawing_angle(end - start),
        )?;
        Ok(())
    }

    pub fn draw_pie(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.set_pen(pen, rect)?;
        self.painter.get_mut().pin_mut().drawPie(
            &QRectF(rect),
            drawing_angle(start),
            drawing_angle(end - start),
        )?;
        Ok(())
    }

    pub fn fill_pie(&mut self, brush: impl Brush, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.set_brush(brush, rect)?;
        self.painter.get_mut().pin_mut().drawPie(
            &QRectF(rect),
            drawing_angle(start),
            drawing_angle(end - start),
        )?;
        Ok(())
    }

    pub fn draw_ellipse(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.set_pen(pen, rect)?;
        self.painter
            .get_mut()
            .pin_mut()
            .drawEllipse(&QRectF(rect))?;
        Ok(())
    }

    pub fn fill_ellipse(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.set_brush(brush, rect)?;
        self.painter
            .get_mut()
            .pin_mut()
            .drawEllipse(&QRectF(rect))?;
        Ok(())
    }

    pub fn draw_line(&mut self, pen: impl Pen, start: Point, end: Point) -> Result<()> {
        let rect = RectBox::new(
            Point::new(start.x.min(end.x), start.y.min(end.y)),
            Point::new(start.x.max(end.x), start.y.max(end.y)),
        )
        .to_rect();
        self.set_pen(pen, rect)?;
        self.painter
            .get_mut()
            .pin_mut()
            .drawLine(&QPointF(start), &QPointF(end))?;
        Ok(())
    }

    pub fn draw_rect(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.set_pen(pen, rect)?;
        self.painter.get_mut().pin_mut().drawRect(&QRectF(rect))?;
        Ok(())
    }

    pub fn fill_rect(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.set_brush(brush, rect)?;
        self.painter.get_mut().pin_mut().drawRect(&QRectF(rect))?;
        Ok(())
    }

    pub fn draw_round_rect(&mut self, pen: impl Pen, rect: Rect, round: Size) -> Result<()> {
        self.set_pen(pen, rect)?;
        self.painter.get_mut().pin_mut().drawRoundedRect(
            &QRectF(rect),
            round.width,
            round.height,
            QtSizeMode::AbsoluteSize,
        )?;
        Ok(())
    }

    pub fn fill_round_rect(&mut self, brush: impl Brush, rect: Rect, round: Size) -> Result<()> {
        self.set_brush(brush, rect)?;
        self.painter.get_mut().pin_mut().drawRoundedRect(
            &QRectF(rect),
            round.width,
            round.height,
            QtSizeMode::AbsoluteSize,
        )?;
        Ok(())
    }

    fn measure_str_impl(&self, font: &Font, text: &str) -> Result<Size> {
        let mut painter = self.painter.borrow_mut();
        ffi::painter_set_font(
            painter.pin_mut(),
            &font.family,
            font.size,
            font.italic,
            font.effective_weight().numeric(),
        )?;
        let rect = Rect::new(Point::zero(), self.size);
        Ok(ffi::painter_measure_text(painter.pin_mut(), QRectF(rect), text)?.0)
    }

    pub fn draw_str(
        &mut self,
        brush: impl Brush,
        font: Font,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<()> {
        let size = self.measure_str_impl(&font, text)?;
        let mut rect = Rect::new(pos, size);
        rect.origin.x -= rect.width() * anchor.x;
        rect.origin.y -= rect.height() * anchor.y;

        self.set_pen(BrushPen::new(brush, 1.0), rect)?;
        ffi::painter_draw_text(self.painter.get_mut().pin_mut(), QRectF(rect), text)?;
        Ok(())
    }

    pub fn measure_str(&self, font: Font, text: &str) -> Result<Size> {
        self.measure_str_impl(&font, text)
    }

    pub fn create_image(&self, image: Cow<'_, DynamicImage>) -> Result<DrawingImage> {
        self.create_image_with_options(image, DrawingImageOptions::default())
    }

    pub fn create_image_with_options(
        &self,
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        DrawingImage::from_image(image, options)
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
        let clip = match clip {
            Some(clip) => clip,
            None => BitmapRect::from(image.size()?),
        };
        let clip = Rect::new(
            Point::new(clip.origin.x as f64, clip.origin.y as f64),
            Size::new(clip.size.width as f64, clip.size.height as f64),
        );
        ffi::painter_draw_image(
            self.painter.get_mut().pin_mut(),
            &QRectF(rect),
            image.as_qimage(),
            &QRectF(clip),
        )?;
        Ok(())
    }

    pub fn create_path_builder(&self, start: Point) -> Result<DrawingPathBuilder> {
        DrawingPathBuilder::new(start)
    }
}

impl DrawingImage {
    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let painter = ffi::image_new_painter(self.image_mut()?.pin_mut())?;
        DrawingContext::new_image(painter, self)
    }
}

pub struct DrawingPath(UniquePtr<ffi::QPainterPath>);

pub struct DrawingPathBuilder(UniquePtr<ffi::QPainterPath>);

impl DrawingPathBuilder {
    fn new(start: Point) -> Result<Self> {
        let mut ptr = ffi::new_path()?;
        ptr.pin_mut().moveTo(start.x, start.y)?;
        Ok(Self(ptr))
    }

    pub fn add_line(&mut self, p: Point) -> Result<()> {
        self.0.pin_mut().lineTo(p.x, p.y)?;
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
        self.0.pin_mut().arcTo(
            center.x - radius.width,
            center.y - radius.height,
            radius.width * 2.0,
            radius.height * 2.0,
            start,
            if clockwise { start - end } else { end - start } / std::f64::consts::PI * 180.0,
        )?;
        Ok(())
    }

    pub fn add_bezier(&mut self, p1: Point, p2: Point, p3: Point) -> Result<()> {
        self.0
            .pin_mut()
            .cubicTo(p1.x, p1.y, p2.x, p2.y, p3.x, p3.y)?;
        Ok(())
    }

    pub fn build(mut self, close: bool) -> Result<DrawingPath> {
        if close {
            self.0.pin_mut().closeSubpath()?;
        }
        Ok(DrawingPath(self.0))
    }
}

/// Drawing brush.
pub trait Brush {
    #[doc(hidden)]
    fn create(&self, trans: RelativeToLogical) -> Result<QBrush>;
}

impl<B: Brush> Brush for &'_ B {
    fn create(&self, trans: RelativeToLogical) -> Result<QBrush> {
        (**self).create(trans)
    }
}

impl Brush for SolidColorBrush {
    fn create(&self, _trans: RelativeToLogical) -> Result<QBrush> {
        Ok(ffi::new_brush(&self.color.into())?)
    }
}

impl Brush for LinearGradientBrush {
    fn create(&self, trans: RelativeToLogical) -> Result<QBrush> {
        let mut g = ffi::new_gradient_linear(
            QPointF(Point::new(self.start.x, self.start.y)),
            QPointF(Point::new(self.end.x, self.end.y)),
        )?;
        for stop in &self.stops {
            g.pin_mut()
                .setColorAt(stop.pos, &QColor::from(stop.color))?;
        }
        let mut brush = ffi::new_brush_gradient(&g)?;
        brush_set_transform(Pin::new(&mut brush), trans)?;
        Ok(brush)
    }
}

impl Brush for RadialGradientBrush {
    fn create(&self, trans: RelativeToLogical) -> Result<QBrush> {
        let trans = trans.then_scale(1.0, self.radius.height / self.radius.width);
        let mut g = ffi::new_gradient_radial(
            QPointF(Point::new(self.center.x, self.center.y)),
            self.radius.width,
            QPointF(Point::new(self.origin.x, self.origin.y)),
        )?;
        for stop in &self.stops {
            g.pin_mut()
                .setColorAt(stop.pos, &QColor::from(stop.color))?;
        }
        let mut brush = ffi::new_brush_gradient(&g)?;
        brush_set_transform(Pin::new(&mut brush), trans)?;
        Ok(brush)
    }
}

fn brush_set_transform(b: Pin<&mut ffi::QBrush>, trans: RelativeToLogical) -> Result<()> {
    ffi::brush_set_transform(
        b, trans.m11, trans.m12, trans.m21, trans.m22, trans.m31, trans.m32,
    )?;
    Ok(())
}

/// Drawing pen.
pub trait Pen {
    #[doc(hidden)]
    fn create(&self, trans: RelativeToLogical) -> Result<QPen>;
}

impl<P: Pen> Pen for &'_ P {
    fn create(&self, trans: RelativeToLogical) -> Result<QPen> {
        (**self).create(trans)
    }
}

impl<B: Brush> Pen for BrushPen<B> {
    fn create(&self, trans: RelativeToLogical) -> Result<QPen> {
        let brush = self.brush.create(trans)?;
        Ok(ffi::new_pen(&brush, self.width)?)
    }
}

/// Get the accent color.
pub fn accent_color() -> Result<Color> {
    Ok(QColor::accent()?.into())
}

#[repr(i32)]
#[non_exhaustive]
#[allow(dead_code, clippy::enum_variant_names)]
pub(crate) enum QtMouseButton {
    NoButton     = 0x00000000,
    LeftButton   = 0x00000001,
    RightButton  = 0x00000002,
    MiddleButton = 0x00000004,
}

impl From<QtMouseButton> for MouseButton {
    fn from(value: QtMouseButton) -> Self {
        match value {
            QtMouseButton::LeftButton => MouseButton::Left,
            QtMouseButton::MiddleButton => MouseButton::Middle,
            QtMouseButton::RightButton => MouseButton::Right,
            _ => MouseButton::Other,
        }
    }
}

unsafe impl ExternType for QtMouseButton {
    type Id = type_id!("QtMouseButton");
    type Kind = cxx::kind::Trivial;
}

#[repr(i32)]
#[allow(dead_code)]
pub(crate) enum QtSizeMode {
    AbsoluteSize,
    RelativeSize,
}

unsafe impl ExternType for QtSizeMode {
    type Id = type_id!("QtSizeMode");
    type Kind = cxx::kind::Trivial;
}

#[derive(PartialEq, Eq, Clone, Copy)]
#[repr(i32)]
#[allow(dead_code)]
pub(crate) enum Spec {
    Invalid,
    Rgb,
    Hsv,
    Cmyk,
    Hsl,
    ExtendedRgb,
}

#[repr(C)]
pub(crate) struct QColor {
    cspec: Spec,
    ct: [u16; 5],
}

unsafe impl ExternType for QColor {
    type Id = type_id!("QColor");
    type Kind = cxx::kind::Trivial;
}

const fn is_rgba_value(r: i32, g: i32, b: i32, a: i32) -> bool {
    ((r as u32) <= 255) && ((g as u32) <= 255) && ((b as u32) <= 255) && ((a as u32) <= 255)
}

impl QColor {
    pub const fn new(r: i32, g: i32, b: i32, a: i32) -> Self {
        let cspec = if is_rgba_value(r, g, b, a) {
            Spec::Rgb
        } else {
            Spec::Invalid
        };
        if let Spec::Rgb = cspec {
            Self {
                cspec,
                ct: [
                    (a * 0x0101) as u16,
                    (r * 0x0101) as u16,
                    (g * 0x0101) as u16,
                    (b * 0x0101) as u16,
                    0,
                ],
            }
        } else {
            Self { cspec, ct: [0; 5] }
        }
    }

    pub fn transparent() -> Self {
        let mut c = Self {
            cspec: Spec::Invalid,
            ct: [0; 5],
        };
        ffi::color_transparent(Pin::new(&mut c));
        c
    }

    pub fn accent() -> Result<Self> {
        let mut c = Self {
            cspec: Spec::Invalid,
            ct: [0; 5],
        };
        if ffi::color_accent(Pin::new(&mut c))? {
            Ok(c)
        } else {
            Err(Error::NotSupported)
        }
    }
}

impl From<Color> for QColor {
    fn from(value: Color) -> Self {
        Self::new(value.r as _, value.g as _, value.b as _, value.a as _)
    }
}

impl From<QColor> for Color {
    fn from(value: QColor) -> Self {
        Self::new(
            value.red() as _,
            value.green() as _,
            value.blue() as _,
            value.alpha() as _,
        )
    }
}

#[repr(transparent)]
pub(crate) struct QRectF(Rect);

unsafe impl ExternType for QRectF {
    type Id = type_id!("QRectF");
    type Kind = cxx::kind::Trivial;
}

#[repr(transparent)]
pub(crate) struct QPointF(Point);

unsafe impl ExternType for QPointF {
    type Id = type_id!("QPointF");
    type Kind = cxx::kind::Trivial;
}

#[repr(transparent)]
pub(crate) struct QSizeF(Size);

unsafe impl ExternType for QSizeF {
    type Id = type_id!("QSizeF");
    type Kind = cxx::kind::Trivial;
}

#[repr(C)]
#[doc(hidden)]
pub struct QPen {
    _data: MaybeUninit<usize>,
}

unsafe impl ExternType for QPen {
    type Id = type_id!("QPen");
    type Kind = cxx::kind::Trivial;
}

impl Drop for QPen {
    fn drop(&mut self) {
        ffi::pen_drop(Pin::new(self));
    }
}

#[repr(C)]
#[doc(hidden)]
pub struct QBrush {
    _data: MaybeUninit<usize>,
}

unsafe impl ExternType for QBrush {
    type Id = type_id!("QBrush");
    type Kind = cxx::kind::Trivial;
}

impl Drop for QBrush {
    fn drop(&mut self) {
        ffi::brush_drop(Pin::new(self));
    }
}

impl From<Transform> for ffi::WTransform {
    fn from(t: Transform) -> Self {
        Self {
            m11: t.m11,
            m12: t.m12,
            m21: t.m21,
            m22: t.m22,
            m31: t.m31,
            m32: t.m32,
        }
    }
}

impl From<ffi::WTransform> for Transform {
    fn from(t: ffi::WTransform) -> Self {
        Self::new(t.m11, t.m12, t.m21, t.m22, t.m31, t.m32)
    }
}

#[cxx::bridge]
mod ffi {
    struct WTransform {
        m11: f64,
        m12: f64,
        m21: f64,
        m22: f64,
        m31: f64,
        m32: f64,
    }

    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/canvas.hpp");

        type QWidget = crate::widgets::QWidget;
        type QtMouseButton = super::QtMouseButton;
        type QString = crate::common::QString;

        unsafe fn new_canvas(parent: *mut QWidget) -> Result<UniquePtr<QWidget>>;
        unsafe fn canvas_register_move_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_enter_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_leave_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_press_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, QtMouseButton, f64, f64, u8, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_release_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, QtMouseButton, f64, f64, u8, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_wheel_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64, bool, f64, f64, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_key_down_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, i32, u8, bool),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_key_up_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, i32, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_key_char_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, &QString),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_focus_in_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_focus_out_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn canvas_register_context_menu_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64),
            data: *const u8,
        ) -> Result<()>;
        fn canvas_disconnect(w: Pin<&mut QWidget>) -> Result<()>;
        #[allow(dead_code)]
        fn canvas_global_bounds(w: &QWidget) -> Result<QRectF>;
        #[allow(dead_code)]
        fn canvas_post_a11y_wake(callback: fn(u64), id: u64);

        type QPainter;
        type QColor = super::QColor;
        type QRectF = super::QRectF;
        type QPointF = super::QPointF;
        type QSizeF = super::QSizeF;
        type QtSizeMode = super::QtSizeMode;
        type QSize = crate::widgets::QSize;

        fn alpha(self: &QColor) -> i32;
        fn red(self: &QColor) -> i32;
        fn green(self: &QColor) -> i32;
        fn blue(self: &QColor) -> i32;

        fn drawArc(
            self: Pin<&mut QPainter>,
            rectangle: &QRectF,
            start: i32,
            span: i32,
        ) -> Result<()>;
        fn drawPie(
            self: Pin<&mut QPainter>,
            rectangle: &QRectF,
            start: i32,
            span: i32,
        ) -> Result<()>;
        fn drawEllipse(self: Pin<&mut QPainter>, rectangle: &QRectF) -> Result<()>;
        fn drawLine(self: Pin<&mut QPainter>, p1: &QPointF, p2: &QPointF) -> Result<()>;
        fn drawRect(self: Pin<&mut QPainter>, rectangle: &QRectF) -> Result<()>;
        fn drawRoundedRect(
            self: Pin<&mut QPainter>,
            rectangle: &QRectF,
            xr: f64,
            yr: f64,
            mode: QtSizeMode,
        ) -> Result<()>;
        fn drawPath(self: Pin<&mut QPainter>, path: &QPainterPath) -> Result<()>;

        fn end(self: Pin<&mut QPainter>) -> Result<bool>;

        fn canvas_new_painter(w: Pin<&mut QWidget>) -> Result<UniquePtr<QPainter>>;
        fn image_new_painter(image: Pin<&mut QImage>) -> Result<UniquePtr<QPainter>>;
        fn painter_set_font(
            p: Pin<&mut QPainter>,
            family: &str,
            size: f64,
            italic: bool,
            weight: u16,
        ) -> Result<()>;
        fn painter_measure_text(p: Pin<&mut QPainter>, rect: QRectF, text: &str) -> Result<QSizeF>;
        fn painter_draw_text(p: Pin<&mut QPainter>, rect: QRectF, text: &str) -> Result<()>;
        fn painter_set_transform(p: Pin<&mut QPainter>, t: &WTransform) -> Result<()>;
        fn painter_get_transform(p: &QPainter) -> Result<WTransform>;
        fn painter_clear(
            p: Pin<&mut QPainter>,
            color: &QColor,
            width: f64,
            height: f64,
        ) -> Result<()>;
        fn painter_push_clip(p: Pin<&mut QPainter>, rect: &QRectF) -> Result<()>;
        fn painter_pop_clip(p: Pin<&mut QPainter>) -> Result<()>;
        fn painter_set_smooth_pixmap_transform(p: Pin<&mut QPainter>, enabled: bool) -> Result<()>;
        fn resetTransform(self: Pin<&mut QPainter>) -> Result<()>;

        type QBrush = super::QBrush;
        type QPen = super::QPen;

        fn setBrush(self: Pin<&mut QPainter>, brush: &QBrush) -> Result<()>;
        fn setPen(self: Pin<&mut QPainter>, pen: &QPen) -> Result<()>;
        #[rust_name = "setPen_color"]
        fn setPen(self: Pin<&mut QPainter>, color: &QColor) -> Result<()>;

        fn color_transparent(c: Pin<&mut QColor>);
        fn color_accent(c: Pin<&mut QColor>) -> Result<bool>;
        fn new_brush(c: &QColor) -> Result<QBrush>;
        fn new_pen(b: &QBrush, width: f64) -> Result<QPen>;

        fn brush_drop(b: Pin<&mut QBrush>);
        fn pen_drop(p: Pin<&mut QPen>);

        type QGradient;

        fn new_gradient_linear(start: QPointF, end: QPointF) -> Result<UniquePtr<QGradient>>;
        fn new_gradient_radial(
            center: QPointF,
            radius: f64,
            origin: QPointF,
        ) -> Result<UniquePtr<QGradient>>;
        fn setColorAt(self: Pin<&mut QGradient>, pos: f64, c: &QColor) -> Result<()>;

        fn new_brush_gradient(g: &QGradient) -> Result<QBrush>;
        fn brush_set_transform(
            b: Pin<&mut QBrush>,
            m11: f64,
            m12: f64,
            m21: f64,
            m22: f64,
            m31: f64,
            m32: f64,
        ) -> Result<()>;

        type QImage = crate::platform::QImage;

        fn painter_draw_image(
            p: Pin<&mut QPainter>,
            target: &QRectF,
            image: &QImage,
            source: &QRectF,
        ) -> Result<()>;

        type QPainterPath;

        fn new_path() -> Result<UniquePtr<QPainterPath>>;

        fn moveTo(self: Pin<&mut QPainterPath>, x: f64, y: f64) -> Result<()>;
        fn lineTo(self: Pin<&mut QPainterPath>, x: f64, y: f64) -> Result<()>;
        fn arcTo(
            self: Pin<&mut QPainterPath>,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            start: f64,
            sweep: f64,
        ) -> Result<()>;
        fn cubicTo(
            self: Pin<&mut QPainterPath>,
            x1: f64,
            y1: f64,
            x2: f64,
            y2: f64,
            x3: f64,
            y3: f64,
        ) -> Result<()>;
        fn closeSubpath(self: Pin<&mut QPainterPath>) -> Result<()>;
        fn boundingRect(self: &QPainterPath) -> Result<QRectF>;
    }
}
