#[cfg(feature = "media")]
use std::time::Duration;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ffi::OsString,
    fmt,
    future::Future,
    pin::Pin,
    rc::{Rc, Weak},
    task::{Context, Poll, Waker},
};

use winio_primitive::{
    BitmapRect, Color, ColorTheme, CursorShape, DataEntry, Font, HAlign, InterpolationMode,
    KeyEvent, MessageBoxButton, MessageBoxResponse, MessageBoxStyle, Monitor, MouseEvent,
    MouseMoveEvent, MouseWheelEvent, Orient, Point, PopoverEdge, Rect, RelativePoint, Shortcut,
    Size, StandardMenuItem, SystemColors, TextTrimming, TickPosition, Transform, TreeDropProposal,
    TreeNodeId, clamp_split_pos,
};

use crate::{Error, Image, Result};

/// A single-threaded FIFO async event queue compatible with
/// `compio::runtime::Runtime`.
///
/// Unlike a one-slot overwrite signal, pushing multiple events before the
/// consumer polls preserves every event in FIFO order, and concurrent waiters
/// each track their own waker slot independently.
pub(crate) struct StubSignal<T = ()> {
    inner: Rc<RefCell<SignalQueue<T>>>,
}

pub(crate) struct SignalQueue<T> {
    queue: VecDeque<T>,
    next_waiter_id: usize,
    wakers: Vec<(usize, Waker)>,
}

impl<T> Clone for StubSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> Default for StubSignal<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> fmt::Debug for StubSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StubSignal")
            .field("queued", &self.inner.borrow().queue.len())
            .finish()
    }
}

impl<T> StubSignal<T> {
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(SignalQueue {
                queue: VecDeque::new(),
                next_waiter_id: 1,
                wakers: Vec::new(),
            })),
        }
    }

    pub(crate) fn push(&self, value: T) {
        let wakers = {
            let mut inner = self.inner.borrow_mut();
            inner.queue.push_back(value);
            std::mem::take(&mut inner.wakers)
        };
        for (_, waker) in wakers {
            waker.wake();
        }
    }

    pub(crate) fn wait(&self) -> StubWaitFuture<T> {
        let waiter_id = {
            let mut inner = self.inner.borrow_mut();
            let id = inner.next_waiter_id;
            inner.next_waiter_id += 1;
            id
        };
        StubWaitFuture {
            inner: self.inner.clone(),
            waiter_id,
        }
    }
}

pub(crate) struct StubWaitFuture<T> {
    inner: Rc<RefCell<SignalQueue<T>>>,
    waiter_id: usize,
}

impl<T> Future for StubWaitFuture<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut inner = self.inner.borrow_mut();
        if let Some(v) = inner.queue.pop_front() {
            inner.wakers.retain(|(id, _)| *id != self.waiter_id);
            Poll::Ready(v)
        } else {
            if let Some((_, slot)) = inner
                .wakers
                .iter_mut()
                .find(|(id, _)| *id == self.waiter_id)
            {
                slot.clone_from(cx.waker());
            } else {
                inner.wakers.push((self.waiter_id, cx.waker().clone()));
            }
            Poll::Pending
        }
    }
}

impl<T> Drop for StubWaitFuture<T> {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner.wakers.retain(|(id, _)| *id != self.waiter_id);
        }
    }
}

/// Kind of headless stub widget stored in the thread-local registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetKind {
    /// Top-level window.
    Window,
    /// Top-level dialog window.
    Dialog,
    /// Floating anchored popover surface.
    Popover,
    /// Plain child container view.
    View,
    /// Standard push button.
    Button,
    /// Stateful toggle button.
    ToggleButton,
    /// Checkbox button.
    CheckBox,
    /// Radio button.
    RadioButton,
    /// Static text label.
    Label,
    /// Clickable hyperlink label.
    LinkLabel,
    /// Single-line text entry.
    Edit,
    /// Multi-line text editor.
    TextBox,
    /// Dropdown combo box.
    ComboBox,
    /// Selectable list box.
    ListBox,
    /// Hierarchical tree view.
    TreeView,
    /// Resizable two-pane splitter.
    Splitter,
    /// One pane of a splitter container.
    SplitterPane,
    /// Scrollable viewport container.
    ScrollView,
    /// Standalone scroll bar.
    ScrollBar,
    /// Numeric range slider.
    Slider,
    /// Progress bar indicator.
    Progress,
    /// Tabbed container.
    TabView,
    /// Individual tab page inside a tab view.
    TabViewItem,
    /// Titled group box container.
    GroupBox,
    /// Static image display widget.
    Picture,
    /// Drag-and-drop target area.
    DropArea,
    /// Numeric spin box / up-down edit.
    UpDownEdit,
    /// Button that opens an attached menu.
    MenuButton,
    /// 2D drawing canvas.
    Canvas,
    /// Hardware-accelerated `wgpu` canvas.
    WgpuCanvas,
    /// Media playback widget.
    Media,
    /// Embedded web browser view.
    WebView,
}

/// Recorded draw command from a headless `Canvas` drawing context.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawOp {
    /// Filled the surface with a solid background color.
    Clear(Color),
    /// Applied a 2D affine transform.
    SetTransform(Transform),
    /// Pushed a rectangular clip region.
    PushClip(Rect),
    /// Popped the most recent clip region.
    PopClip,
    /// Updated the image sampling interpolation mode.
    SetInterpolationMode(InterpolationMode),
    /// Stroked a custom vector path.
    DrawPath,
    /// Filled a custom vector path.
    FillPath,
    /// Stroked an elliptical arc.
    DrawArc {
        /// Bounding rectangle of the ellipse.
        rect: Rect,
        /// Start angle in radians.
        start: f64,
        /// End angle in radians.
        end: f64,
    },
    /// Stroked a pie slice.
    DrawPie {
        /// Bounding rectangle of the ellipse.
        rect: Rect,
        /// Start angle in radians.
        start: f64,
        /// End angle in radians.
        end: f64,
    },
    /// Filled a pie slice.
    FillPie {
        /// Bounding rectangle of the ellipse.
        rect: Rect,
        /// Start angle in radians.
        start: f64,
        /// End angle in radians.
        end: f64,
    },
    /// Stroked an ellipse.
    DrawEllipse(Rect),
    /// Filled an ellipse.
    FillEllipse(Rect),
    /// Stroked a straight line segment.
    DrawLine {
        /// Start point.
        start: Point,
        /// End point.
        end: Point,
    },
    /// Stroked a rectangle outline.
    DrawRect(Rect),
    /// Filled a rectangle.
    FillRect(Rect),
    /// Stroked a rounded rectangle outline.
    DrawRoundRect {
        /// Bounding rectangle.
        rect: Rect,
        /// Corner radii.
        round: Size,
    },
    /// Filled a rounded rectangle.
    FillRoundRect {
        /// Bounding rectangle.
        rect: Rect,
        /// Corner radii.
        round: Size,
    },
    /// Drew formatted text.
    DrawStr {
        /// Font used to render the text.
        font: Font,
        /// Relative anchor point within the text bounds.
        anchor: RelativePoint,
        /// Destination anchor position.
        pos: Point,
        /// Rendered string content.
        text: String,
    },
    /// Drew a bitmap image.
    DrawImage {
        /// Destination rectangle in logical coordinates.
        rect: Rect,
        /// Optional source sub-rectangle in bitmap pixels.
        clip: Option<BitmapRect>,
    },
}

/// Recorded node inside a headless `TreeView`.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct StubTreeNode {
    pub id: TreeNodeId,
    pub parent: Option<TreeNodeId>,
    pub children: Vec<TreeNodeId>,
    pub text: String,
    pub expandable: bool,
    pub expanded: bool,
    pub has_icon: bool,
}

pub(crate) type CanDragFn = Rc<dyn Fn(TreeNodeId) -> bool>;
pub(crate) type CanDropFn = Rc<dyn Fn(TreeDropProposal) -> bool>;

pub(crate) struct WindowState {
    #[cfg(windows)]
    pub backdrop: winio_ui_windows_common::Backdrop,
    #[cfg(target_os = "macos")]
    pub vibrancy: Option<winio_ui_apple_common::Vibrancy>,
    pub on_size: StubSignal<()>,
    pub on_move: StubSignal<()>,
    pub on_close: StubSignal<()>,
    pub on_theme_changed: StubSignal<()>,
    pub on_scale_factor_changed: StubSignal<()>,
}

#[allow(clippy::derivable_impls)]
impl Default for WindowState {
    fn default() -> Self {
        Self {
            #[cfg(windows)]
            backdrop: winio_ui_windows_common::Backdrop::None,
            #[cfg(target_os = "macos")]
            vibrancy: None,
            on_size: StubSignal::new(),
            on_move: StubSignal::new(),
            on_close: StubSignal::new(),
            on_theme_changed: StubSignal::new(),
            on_scale_factor_changed: StubSignal::new(),
        }
    }
}

#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct DialogState {
    pub owner: Option<usize>,
    pub modal: bool,
    pub resizable: bool,
    pub sheet: bool,
    pub default_button: Option<usize>,
    pub on_size: StubSignal<()>,
    pub on_move: StubSignal<()>,
    pub on_close: StubSignal<()>,
    pub on_accept: StubSignal<()>,
    pub on_cancel: StubSignal<()>,
    pub on_theme_changed: StubSignal<()>,
    pub on_scale_factor_changed: StubSignal<()>,
}

#[allow(dead_code)]
pub(crate) struct PopoverState {
    pub owner: usize,
    pub anchor: Option<usize>,
    pub anchor_rect: Rect,
    pub preferred_edge: PopoverEdge,
    pub content_size: Size,
    pub shown: bool,
    pub on_dismissed: StubSignal<()>,
}

impl PopoverState {
    pub fn new(owner: usize) -> Self {
        Self {
            owner,
            anchor: None,
            anchor_rect: Rect::zero(),
            preferred_edge: PopoverEdge::Bottom,
            content_size: Size::zero(),
            shown: false,
            on_dismissed: StubSignal::new(),
        }
    }
}

#[allow(dead_code)]
pub(crate) struct CanvasState {
    pub cursor: CursorShape,
    pub mouse_captured: bool,
    pub transform: Transform,
    pub interpolation_mode: InterpolationMode,
    pub clip_stack: Vec<Rect>,
    pub draw_ops: Vec<DrawOp>,
    pub on_mouse_move: StubSignal<MouseMoveEvent>,
    pub on_mouse_enter: StubSignal<()>,
    pub on_mouse_leave: StubSignal<()>,
    pub on_mouse_down: StubSignal<MouseEvent>,
    pub on_mouse_up: StubSignal<MouseEvent>,
    pub on_mouse_wheel: StubSignal<MouseWheelEvent>,
    pub on_key_down: StubSignal<KeyEvent>,
    pub on_key_up: StubSignal<KeyEvent>,
    pub on_key_char: StubSignal<char>,
    pub on_focus_in: StubSignal<()>,
    pub on_focus_out: StubSignal<()>,
    pub on_context_menu: StubSignal<Point>,
    #[cfg(feature = "accessibility")]
    pub a11y_enabled: bool,
    #[cfg(feature = "accessibility")]
    pub a11y_root: Option<accesskit::NodeId>,
    #[cfg(feature = "accessibility")]
    pub a11y_focus: Option<accesskit::NodeId>,
    #[cfg(feature = "accessibility")]
    pub a11y_nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    #[cfg(feature = "accessibility")]
    pub a11y_updates: Vec<accesskit::TreeUpdate>,
    #[cfg(feature = "accessibility")]
    pub on_a11y_action: StubSignal<accesskit::ActionRequest>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            cursor: CursorShape::Default,
            mouse_captured: false,
            transform: Transform::identity(),
            interpolation_mode: InterpolationMode::Linear,
            clip_stack: Vec::new(),
            draw_ops: Vec::new(),
            on_mouse_move: StubSignal::new(),
            on_mouse_enter: StubSignal::new(),
            on_mouse_leave: StubSignal::new(),
            on_mouse_down: StubSignal::new(),
            on_mouse_up: StubSignal::new(),
            on_mouse_wheel: StubSignal::new(),
            on_key_down: StubSignal::new(),
            on_key_up: StubSignal::new(),
            on_key_char: StubSignal::new(),
            on_focus_in: StubSignal::new(),
            on_focus_out: StubSignal::new(),
            on_context_menu: StubSignal::new(),
            #[cfg(feature = "accessibility")]
            a11y_enabled: false,
            #[cfg(feature = "accessibility")]
            a11y_root: None,
            #[cfg(feature = "accessibility")]
            a11y_focus: None,
            #[cfg(feature = "accessibility")]
            a11y_nodes: HashMap::new(),
            #[cfg(feature = "accessibility")]
            a11y_updates: Vec::new(),
            #[cfg(feature = "accessibility")]
            on_a11y_action: StubSignal::new(),
        }
    }
}

pub(crate) struct SplitterState {
    pub orient: Orient,
    pub first_id: usize,
    pub second_id: usize,
    pub split_pos: f64,
    pub min_first: f64,
    pub min_second: f64,
    pub on_moved: StubSignal<()>,
}

impl SplitterState {
    pub const DIVIDER_THICKNESS: f64 = 6.0;

    pub fn new(orient: Orient, first_id: usize, second_id: usize) -> Self {
        Self {
            orient,
            first_id,
            second_id,
            split_pos: 100.0,
            min_first: 0.0,
            min_second: 0.0,
            on_moved: StubSignal::new(),
        }
    }

    pub fn clamp_pos(&self, total: f64, requested: f64) -> f64 {
        if !total.is_finite() || total <= 0.0 {
            return if requested.is_finite() {
                requested.max(self.min_first).max(0.0)
            } else {
                self.min_first.max(0.0)
            };
        }
        clamp_split_pos(
            requested,
            total,
            Self::DIVIDER_THICKNESS,
            self.min_first,
            self.min_second,
        )
    }

    pub fn pane_sizes(&self, total: Size) -> (Size, Size) {
        match self.orient {
            Orient::Horizontal => {
                if !total.width.is_finite() || total.width <= 0.0 {
                    return (Size::zero(), Size::zero());
                }
                let first_w = self.clamp_pos(total.width, self.split_pos);
                let second_w = (total.width - first_w - Self::DIVIDER_THICKNESS).max(0.0);
                (
                    Size::new(first_w, total.height.max(0.0)),
                    Size::new(second_w, total.height.max(0.0)),
                )
            }
            Orient::Vertical => {
                if !total.height.is_finite() || total.height <= 0.0 {
                    return (Size::zero(), Size::zero());
                }
                let first_h = self.clamp_pos(total.height, self.split_pos);
                let second_h = (total.height - first_h - Self::DIVIDER_THICKNESS).max(0.0);
                (
                    Size::new(total.width.max(0.0), first_h),
                    Size::new(total.width.max(0.0), second_h),
                )
            }
        }
    }
}

pub(crate) struct ScrollViewState {
    pub hscroll: bool,
    pub vscroll: bool,
    pub scroll_pos: Point,
    pub on_scroll: StubSignal<()>,
}

impl Default for ScrollViewState {
    fn default() -> Self {
        Self {
            hscroll: true,
            vscroll: true,
            scroll_pos: Point::zero(),
            on_scroll: StubSignal::new(),
        }
    }
}

pub(crate) struct TreeViewState {
    pub next_node_id: usize,
    pub roots: Vec<TreeNodeId>,
    pub nodes: HashMap<TreeNodeId, StubTreeNode>,
    pub selected: Option<TreeNodeId>,
    pub drag_enabled: bool,
    pub last_scrolled_to: Option<TreeNodeId>,
    pub can_drag: Option<CanDragFn>,
    pub can_drop: Option<CanDropFn>,
    pub on_select: StubSignal<Option<TreeNodeId>>,
    pub on_expand: StubSignal<TreeNodeId>,
    pub on_collapse: StubSignal<TreeNodeId>,
    pub on_activate: StubSignal<TreeNodeId>,
    pub on_context_menu: StubSignal<(Option<TreeNodeId>, Point)>,
    pub on_drop: StubSignal<TreeDropProposal>,
    pub on_key_down: StubSignal<KeyEvent>,
}

impl Default for TreeViewState {
    fn default() -> Self {
        Self {
            next_node_id: 1,
            roots: Vec::new(),
            nodes: HashMap::new(),
            selected: None,
            drag_enabled: false,
            last_scrolled_to: None,
            can_drag: None,
            can_drop: None,
            on_select: StubSignal::new(),
            on_expand: StubSignal::new(),
            on_collapse: StubSignal::new(),
            on_activate: StubSignal::new(),
            on_context_menu: StubSignal::new(),
            on_drop: StubSignal::new(),
            on_key_down: StubSignal::new(),
        }
    }
}

impl TreeViewState {
    pub const ROW_HEIGHT: f64 = 24.0;

    pub fn visible_rows(&self) -> Vec<TreeNodeId> {
        let mut out = Vec::new();
        fn visit(
            nodes: &HashMap<TreeNodeId, StubTreeNode>,
            ids: &[TreeNodeId],
            out: &mut Vec<TreeNodeId>,
        ) {
            for &id in ids {
                if let Some(node) = nodes.get(&id) {
                    out.push(id);
                    if node.expanded {
                        visit(nodes, &node.children, out);
                    }
                }
            }
        }
        visit(&self.nodes, &self.roots, &mut out);
        out
    }

    pub fn remove_subtree(&mut self, id: TreeNodeId) -> Result<()> {
        let Some(node) = self.nodes.remove(&id) else {
            return Err(Error::InvalidHandle);
        };
        if let Some(parent_id) = node.parent {
            if let Some(parent) = self.nodes.get_mut(&parent_id) {
                parent.children.retain(|&c| c != id);
            }
        } else {
            self.roots.retain(|&c| c != id);
        }
        let mut stack = node.children;
        let mut removed = vec![id];
        while let Some(child_id) = stack.pop() {
            removed.push(child_id);
            if let Some(child) = self.nodes.remove(&child_id) {
                stack.extend(child.children);
            }
        }
        if let Some(sel) = self.selected
            && removed.contains(&sel)
        {
            self.selected = None;
        }
        Ok(())
    }
}

pub(crate) struct LabelState {
    pub halign: HAlign,
    pub trimming: TextTrimming,
    pub word_wrap: bool,
    pub text_color: Option<Color>,
    pub font: Font,
}

impl Default for LabelState {
    fn default() -> Self {
        Self {
            halign: HAlign::Left,
            trimming: TextTrimming::None,
            word_wrap: false,
            text_color: None,
            font: Font::builder().family("sans-serif").size(14.0).build(),
        }
    }
}

pub(crate) struct LinkLabelState {
    pub uri: String,
    pub font: Font,
    pub on_click: StubSignal<()>,
}

impl Default for LinkLabelState {
    fn default() -> Self {
        Self {
            uri: String::new(),
            font: Font::builder().family("sans-serif").size(14.0).build(),
            on_click: StubSignal::new(),
        }
    }
}

pub(crate) struct EditState {
    pub hint: String,
    pub password: bool,
    pub halign: HAlign,
    pub readonly: bool,
    pub on_change: StubSignal<()>,
}

impl Default for EditState {
    fn default() -> Self {
        Self {
            hint: String::new(),
            password: false,
            halign: HAlign::Left,
            readonly: false,
            on_change: StubSignal::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct ComboBoxState {
    pub items: Vec<String>,
    pub selection: Option<usize>,
    pub editable: bool,
    pub on_change: StubSignal<()>,
    pub on_select: StubSignal<()>,
}

#[derive(Default)]
pub(crate) struct ListBoxState {
    pub items: Vec<String>,
    pub rich: Vec<Option<winio_primitive::ListBoxItem>>,
    pub selected: Vec<bool>,
    pub multiple: bool,
    pub on_select: StubSignal<()>,
}

pub(crate) struct RangeState {
    pub orient: Orient,
    pub tick_pos: TickPosition,
    pub minimum: usize,
    pub maximum: usize,
    pub page: usize,
    pub freq: usize,
    pub step: usize,
    pub pos: usize,
    pub indeterminate: bool,
    pub on_change: StubSignal<()>,
}

impl Default for RangeState {
    fn default() -> Self {
        Self {
            orient: Orient::Horizontal,
            tick_pos: TickPosition::None,
            minimum: 0,
            maximum: 100,
            page: 10,
            freq: 1,
            step: 1,
            pos: 0,
            indeterminate: false,
            on_change: StubSignal::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct TabViewState {
    pub selection: Option<usize>,
    pub on_select: StubSignal<()>,
}

#[derive(Default)]
pub(crate) struct DropAreaState {
    pub on_drop: StubSignal<crate::Data>,
}

#[cfg(feature = "media")]
#[allow(dead_code)]
pub(crate) struct MediaState {
    pub url: String,
    pub playing: bool,
    pub full_time: Option<Duration>,
    pub current_time: Duration,
    pub volume: f64,
    pub muted: bool,
    pub looped: bool,
    pub playback_rate: f64,
}

#[cfg(feature = "media")]
impl Default for MediaState {
    fn default() -> Self {
        Self {
            url: String::new(),
            playing: false,
            full_time: None,
            current_time: Duration::ZERO,
            volume: 1.0,
            muted: false,
            looped: false,
            playback_rate: 1.0,
        }
    }
}

#[cfg(feature = "webview")]
#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct WebViewState {
    pub source: String,
    pub html: String,
    pub user_agent: String,
    pub history: Vec<String>,
    pub history_index: usize,
    pub cookies: Vec<cookie::Cookie<'static>>,
    pub on_navigating: StubSignal<()>,
    pub on_navigated: StubSignal<()>,
}

#[cfg(feature = "wgpu")]
pub(crate) struct WgpuState {
    pub present_mode: Option<wgpu::PresentMode>,
}

#[cfg(feature = "wgpu")]
impl Default for WgpuState {
    fn default() -> Self {
        Self {
            present_mode: Some(wgpu::PresentMode::Fifo),
        }
    }
}

#[allow(dead_code)]
pub(crate) enum WidgetExtra {
    None,
    Window(WindowState),
    Dialog(DialogState),
    Popover(PopoverState),
    Button {
        checked: bool,
        has_icon: bool,
        style: winio_primitive::ButtonStyle,
        on_click: StubSignal<()>,
    },
    Label(LabelState),
    LinkLabel(LinkLabelState),
    Edit(EditState),
    ComboBox(ComboBoxState),
    ListBox(ListBoxState),
    TreeView(TreeViewState),
    Splitter(SplitterState),
    ScrollView(ScrollViewState),
    Range(RangeState),
    TabView(TabViewState),
    Picture {
        image: Option<Image>,
    },
    DropArea(DropAreaState),
    Canvas(Box<CanvasState>),
    #[cfg(feature = "media")]
    Media(MediaState),
    #[cfg(feature = "webview")]
    WebView(WebViewState),
    #[cfg(feature = "wgpu")]
    WgpuCanvas(Box<CanvasState>, WgpuState),
}

pub(crate) struct WidgetRecord {
    pub id: usize,
    pub kind: WidgetKind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub visible: bool,
    pub enabled: bool,
    pub loc: Point,
    pub size: Size,
    pub text: String,
    pub tooltip: String,
    pub focused: bool,
    pub scale_factor_override: Option<f64>,
    pub extra: WidgetExtra,
}

impl fmt::Debug for WidgetRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetRecord")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("parent", &self.parent)
            .field("visible", &self.visible)
            .field("enabled", &self.enabled)
            .field("loc", &self.loc)
            .field("size", &self.size)
            .field("text", &self.text)
            .finish()
    }
}

/// Kind of headless stub menu node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuKind {
    /// Window menu bar.
    MenuBar,
    /// Platform application menu attached to a menu bar.
    AppMenu,
    /// Top-level menu inside a menu bar.
    MenuBarItem,
    /// Standalone context / popup menu.
    PopupMenu,
    /// Submenu item inside a menu container.
    PopupMenuItem,
    /// Standard clickable menu item.
    MenuItem,
    /// Toggleable check menu item.
    CheckMenuItem,
    /// Mutually-exclusive radio menu item.
    RadioMenuItem,
    /// Visual separator between menu groups.
    SeparatorMenuItem,
    /// Menu attached to a `MenuButton`.
    MenuButton,
    /// Menu attached to a `ToolBarMenuButton`.
    ToolBarMenuButton,
}

#[allow(dead_code)]
pub(crate) struct MenuRecord {
    pub id: usize,
    pub kind: MenuKind,
    pub parent: Option<usize>,
    pub owner_window: Option<usize>,
    pub children: Vec<usize>,
    pub visible: bool,
    pub enabled: bool,
    pub text: String,
    pub checked: bool,
    pub has_icon: bool,
    pub shortcut: Option<Shortcut>,
    pub standard_role: Option<StandardMenuItem>,
    pub is_shown: bool,
    pub popup_pos: Option<Point>,
    pub on_click: StubSignal<()>,
    pub on_dismissed: StubSignal<()>,
}

impl fmt::Debug for MenuRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MenuRecord")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("text", &self.text)
            .field("enabled", &self.enabled)
            .field("checked", &self.checked)
            .finish()
    }
}

/// Kind of headless stub toolbar node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolBarKind {
    /// Window toolbar container.
    ToolBar,
    /// Standard toolbar push button.
    Button,
    /// Toggleable toolbar checkbox button.
    CheckBox,
    /// Mutually-exclusive toolbar radio button.
    RadioButton,
    /// Visual separator between toolbar items.
    Separator,
    /// Toolbar button opening a dropdown menu.
    MenuButton,
}

#[allow(dead_code)]
pub(crate) struct ToolBarRecord {
    pub id: usize,
    pub kind: ToolBarKind,
    pub parent: Option<usize>,
    pub owner_window: Option<usize>,
    pub children: Vec<usize>,
    pub visible: bool,
    pub enabled: bool,
    pub text: String,
    pub checked: bool,
    pub has_icon: bool,
    pub on_click: StubSignal<()>,
}

impl fmt::Debug for ToolBarRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolBarRecord")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("text", &self.text)
            .finish()
    }
}

/// Snapshot of the most recent message box invocation for test assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageBoxInvocation {
    /// Dialog title text.
    pub title: String,
    /// Main message body text.
    pub message: String,
    /// Optional instruction heading text.
    pub instruction: String,
    /// Icon / severity style.
    pub style: MessageBoxStyle,
    /// Standard button flags requested.
    pub buttons: MessageBoxButton,
    /// Custom `(result_id, label)` buttons added to the message box.
    pub custom_buttons: Vec<(u16, String)>,
}

/// Snapshot of the most recent file dialog invocation for test assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBoxInvocation {
    /// Dialog title text.
    pub title: String,
    /// Initial filename suggestion.
    pub filename: String,
    /// Configured `(name, pattern)` file filters.
    pub filters: Vec<(String, String)>,
}

pub(crate) struct StubRegistry {
    pub next_widget_id: usize,
    pub next_menu_id: usize,
    pub next_toolbar_id: usize,
    pub widgets: HashMap<usize, Weak<RefCell<WidgetRecord>>>,
    pub widget_order: Vec<usize>,
    pub menus: HashMap<usize, Weak<RefCell<MenuRecord>>>,
    pub menu_order: Vec<usize>,
    pub toolbars: HashMap<usize, Weak<RefCell<ToolBarRecord>>>,
    pub toolbar_order: Vec<usize>,
    pub focused_widget: Option<usize>,
    pub color_theme: ColorTheme,
    pub accent_color: Color,
    pub system_colors_override: Option<SystemColors>,
    pub scale_factor: f64,
    pub monitors: Vec<Monitor>,
    pub clipboard_entries: Option<Vec<DataEntry<Image>>>,
    pub clipboard_listeners: Vec<Weak<RefCell<SignalQueue<()>>>>,
    pub quit_requested: StubSignal<()>,
    pub quit_replies: Vec<bool>,
    pub mock_file_open: VecDeque<Option<OsString>>,
    pub mock_file_open_multiple: VecDeque<Vec<OsString>>,
    pub mock_file_open_folder: VecDeque<Option<OsString>>,
    pub mock_file_save: VecDeque<Option<OsString>>,
    pub mock_message_box: VecDeque<MessageBoxResponse>,
    pub last_message_box: Option<MessageBoxInvocation>,
    pub last_file_box: Option<FileBoxInvocation>,
}

impl Default for StubRegistry {
    fn default() -> Self {
        let scale_factor = 1.0;
        let rect = Rect::new(Point::zero(), Size::new(1920.0, 1080.0));
        let client = Rect::new(Point::zero(), Size::new(1920.0, 1040.0));
        Self {
            next_widget_id: 1,
            next_menu_id: 1,
            next_toolbar_id: 1,
            widgets: HashMap::new(),
            widget_order: Vec::new(),
            menus: HashMap::new(),
            menu_order: Vec::new(),
            toolbars: HashMap::new(),
            toolbar_order: Vec::new(),
            focused_widget: None,
            color_theme: ColorTheme::Light,
            accent_color: Color::new(0, 120, 215, 255),
            system_colors_override: None,
            scale_factor,
            monitors: vec![Monitor::new(
                rect,
                client,
                Size::new(scale_factor, scale_factor),
            )],
            clipboard_entries: None,
            clipboard_listeners: Vec::new(),
            quit_requested: StubSignal::new(),
            quit_replies: Vec::new(),
            mock_file_open: VecDeque::new(),
            mock_file_open_multiple: VecDeque::new(),
            mock_file_open_folder: VecDeque::new(),
            mock_file_save: VecDeque::new(),
            mock_message_box: VecDeque::new(),
            last_message_box: None,
            last_file_box: None,
        }
    }
}

impl StubRegistry {
    pub fn reset(&mut self) {
        // Keep ID counters monotonic across resets so stale handles dropped
        // after `reset()` can never collide with or unregister newly created
        // widgets/menus/toolbars.
        let next_widget_id = self.next_widget_id;
        let next_menu_id = self.next_menu_id;
        let next_toolbar_id = self.next_toolbar_id;
        *self = Self {
            next_widget_id,
            next_menu_id,
            next_toolbar_id,
            ..Self::default()
        };
    }

    pub fn system_colors(&self) -> SystemColors {
        if let Some(c) = self.system_colors_override {
            c
        } else {
            match self.color_theme {
                ColorTheme::Dark => SystemColors::dark_default(self.accent_color),
                _ => SystemColors::light_default(self.accent_color),
            }
        }
    }

    pub fn register_widget(
        &mut self,
        kind: WidgetKind,
        parent: Option<usize>,
        visible: bool,
        extra: WidgetExtra,
    ) -> Rc<RefCell<WidgetRecord>> {
        let id = self.next_widget_id;
        self.next_widget_id += 1;
        let record = Rc::new(RefCell::new(WidgetRecord {
            id,
            kind,
            parent,
            children: Vec::new(),
            visible,
            enabled: true,
            loc: Point::zero(),
            size: Size::zero(),
            text: String::new(),
            tooltip: String::new(),
            focused: false,
            scale_factor_override: None,
            extra,
        }));
        self.widgets.insert(id, Rc::downgrade(&record));
        self.widget_order.push(id);
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.widgets.get(&parent_id).and_then(Weak::upgrade)
        {
            parent_rc.borrow_mut().children.push(id);
        }
        record
    }

    pub fn unregister_widget(
        &mut self,
        id: usize,
        parent: Option<usize>,
        expected: &Weak<RefCell<WidgetRecord>>,
    ) {
        let matches = self
            .widgets
            .get(&id)
            .is_some_and(|stored| Weak::ptr_eq(stored, expected));
        if !matches {
            return;
        }
        self.widgets.remove(&id);
        self.widget_order.retain(|&x| x != id);
        if self.focused_widget == Some(id) {
            self.focused_widget = None;
        }
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.widgets.get(&parent_id).and_then(Weak::upgrade)
            && let Ok(mut p) = parent_rc.try_borrow_mut()
        {
            let removed_idx = p.children.iter().position(|&x| x == id);
            if let Some(idx) = removed_idx {
                p.children.remove(idx);
                let new_len = p.children.len();
                if let WidgetExtra::TabView(tv) = &mut p.extra
                    && let Some(sel) = tv.selection
                {
                    if new_len == 0 {
                        tv.selection = None;
                    } else if idx < sel {
                        tv.selection = Some(sel - 1);
                    } else if sel >= new_len {
                        tv.selection = Some(new_len - 1);
                    }
                }
            }
        }
    }

    pub fn get_widget(&self, id: usize) -> Option<Rc<RefCell<WidgetRecord>>> {
        self.widgets.get(&id).and_then(Weak::upgrade)
    }

    pub fn register_menu(
        &mut self,
        kind: MenuKind,
        parent: Option<usize>,
        owner_window: Option<usize>,
    ) -> Rc<RefCell<MenuRecord>> {
        let id = self.next_menu_id;
        self.next_menu_id += 1;
        let record = Rc::new(RefCell::new(MenuRecord {
            id,
            kind,
            parent,
            owner_window,
            children: Vec::new(),
            visible: true,
            enabled: true,
            text: String::new(),
            checked: false,
            has_icon: false,
            shortcut: None,
            standard_role: None,
            is_shown: false,
            popup_pos: None,
            on_click: StubSignal::new(),
            on_dismissed: StubSignal::new(),
        }));
        self.menus.insert(id, Rc::downgrade(&record));
        self.menu_order.push(id);
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.menus.get(&parent_id).and_then(Weak::upgrade)
        {
            parent_rc.borrow_mut().children.push(id);
        }
        record
    }

    pub fn unregister_menu(
        &mut self,
        id: usize,
        parent: Option<usize>,
        expected: &Weak<RefCell<MenuRecord>>,
    ) {
        let matches = self
            .menus
            .get(&id)
            .is_some_and(|stored| Weak::ptr_eq(stored, expected));
        if !matches {
            return;
        }
        self.menus.remove(&id);
        self.menu_order.retain(|&x| x != id);
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.menus.get(&parent_id).and_then(Weak::upgrade)
            && let Ok(mut p) = parent_rc.try_borrow_mut()
        {
            p.children.retain(|&x| x != id);
        }
    }

    pub fn get_menu(&self, id: usize) -> Option<Rc<RefCell<MenuRecord>>> {
        self.menus.get(&id).and_then(Weak::upgrade)
    }

    pub fn register_toolbar(
        &mut self,
        kind: ToolBarKind,
        parent: Option<usize>,
        owner_window: Option<usize>,
    ) -> Rc<RefCell<ToolBarRecord>> {
        let id = self.next_toolbar_id;
        self.next_toolbar_id += 1;
        let record = Rc::new(RefCell::new(ToolBarRecord {
            id,
            kind,
            parent,
            owner_window,
            children: Vec::new(),
            visible: true,
            enabled: true,
            text: String::new(),
            checked: false,
            has_icon: false,
            on_click: StubSignal::new(),
        }));
        self.toolbars.insert(id, Rc::downgrade(&record));
        self.toolbar_order.push(id);
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.toolbars.get(&parent_id).and_then(Weak::upgrade)
        {
            parent_rc.borrow_mut().children.push(id);
        }
        record
    }

    pub fn unregister_toolbar(
        &mut self,
        id: usize,
        parent: Option<usize>,
        expected: &Weak<RefCell<ToolBarRecord>>,
    ) {
        let matches = self
            .toolbars
            .get(&id)
            .is_some_and(|stored| Weak::ptr_eq(stored, expected));
        if !matches {
            return;
        }
        self.toolbars.remove(&id);
        self.toolbar_order.retain(|&x| x != id);
        if let Some(parent_id) = parent
            && let Some(parent_rc) = self.toolbars.get(&parent_id).and_then(Weak::upgrade)
            && let Ok(mut p) = parent_rc.try_borrow_mut()
        {
            p.children.retain(|&x| x != id);
        }
    }

    pub fn get_toolbar(&self, id: usize) -> Option<Rc<RefCell<ToolBarRecord>>> {
        self.toolbars.get(&id).and_then(Weak::upgrade)
    }

    pub fn add_clipboard_listener(&mut self, signal: &StubSignal<()>) {
        self.clipboard_listeners.retain(|w| w.strong_count() > 0);
        self.clipboard_listeners.push(Rc::downgrade(&signal.inner));
    }

    pub fn take_clipboard_signals(&mut self) -> Vec<StubSignal<()>> {
        self.clipboard_listeners.retain(|w| w.strong_count() > 0);
        self.clipboard_listeners
            .iter()
            .filter_map(|w| w.upgrade().map(|inner| StubSignal { inner }))
            .collect()
    }
}

thread_local! {
    static REGISTRY: RefCell<StubRegistry> = RefCell::new(StubRegistry::default());
}

pub(crate) fn with_registry<R>(f: impl FnOnce(&StubRegistry) -> R) -> R {
    REGISTRY.with(|r| f(&r.borrow()))
}

pub(crate) fn with_registry_mut<R>(f: impl FnOnce(&mut StubRegistry) -> R) -> R {
    REGISTRY.with(|r| f(&mut r.borrow_mut()))
}

pub(crate) fn try_with_registry_mut(f: impl FnOnce(&mut StubRegistry)) {
    let _ = REGISTRY.try_with(|r| {
        if let Ok(mut guard) = r.try_borrow_mut() {
            f(&mut guard);
        }
    });
}

/// Move focus to `new_id` (or clear focus if `None`), firing `on_focus_out` on
/// the previously focused widget and `on_focus_in` on the newly focused widget.
pub(crate) fn set_focus(new_id: Option<usize>) {
    let (old_rc, new_rc) = with_registry_mut(|r| {
        if r.focused_widget == new_id {
            return (None, None);
        }
        let old = r.focused_widget.and_then(|id| r.get_widget(id));
        let new = new_id.and_then(|id| r.get_widget(id));
        r.focused_widget = new.as_ref().map(|rc| rc.borrow().id);
        (old, new)
    });

    if let Some(old_rc) = old_rc {
        let out_sig = {
            let mut rec = old_rc.borrow_mut();
            rec.focused = false;
            match &rec.extra {
                WidgetExtra::Canvas(c) => Some(c.on_focus_out.clone()),
                #[cfg(feature = "wgpu")]
                WidgetExtra::WgpuCanvas(c, _) => Some(c.on_focus_out.clone()),
                _ => None,
            }
        };
        if let Some(sig) = out_sig {
            sig.push(());
        }
    }

    if let Some(new_rc) = new_rc {
        let in_sig = {
            let mut rec = new_rc.borrow_mut();
            rec.focused = true;
            match &rec.extra {
                WidgetExtra::Canvas(c) => Some(c.on_focus_in.clone()),
                #[cfg(feature = "wgpu")]
                WidgetExtra::WgpuCanvas(c, _) => Some(c.on_focus_in.clone()),
                _ => None,
            }
        };
        if let Some(sig) = in_sig {
            sig.push(());
        }
    }
}

/// Compute clamped scroll offset for a `ScrollView` record, shared between
/// `ScrollView` methods and `test_driver::scroll_view_scroll`.
pub(crate) fn clamp_scroll_pos(scroll_rc: &Rc<RefCell<WidgetRecord>>, pos: Point) -> Point {
    let (viewport, child_ids, hscroll, vscroll) = {
        let rec = scroll_rc.borrow();
        let WidgetExtra::ScrollView(s) = &rec.extra else {
            return Point::zero();
        };
        (rec.size, rec.children.clone(), s.hscroll, s.vscroll)
    };
    let mut max_x = 0.0_f64;
    let mut max_y = 0.0_f64;
    for cid in child_ids {
        if let Some(child_rc) = with_registry(|r| r.get_widget(cid)) {
            let c = child_rc.borrow();
            max_x = max_x.max(c.loc.x + c.size.width);
            max_y = max_y.max(c.loc.y + c.size.height);
        }
    }
    let lim_x = if hscroll && max_x > 0.0 {
        (max_x - viewport.width).max(0.0)
    } else if hscroll {
        f64::INFINITY
    } else {
        0.0
    };
    let lim_y = if vscroll && max_y > 0.0 {
        (max_y - viewport.height).max(0.0)
    } else if vscroll {
        f64::INFINITY
    } else {
        0.0
    };
    let x = if pos.x.is_finite() {
        pos.x.clamp(0.0, lim_x)
    } else {
        0.0
    };
    let y = if pos.y.is_finite() {
        pos.y.clamp(0.0, lim_y)
    } else {
        0.0
    };
    Point::new(x, y)
}

/// Uncheck adjacent sibling `RadioMenuItem`s in the same contiguous radio group
/// (stopping at separators or non-radio menu items).
pub(crate) fn uncheck_adjacent_radio_menu_items(parent_id: usize, except_id: usize) {
    let children: Vec<Rc<RefCell<MenuRecord>>> = with_registry(|r| {
        r.get_menu(parent_id)
            .map(|p| {
                p.borrow()
                    .children
                    .iter()
                    .filter_map(|&cid| r.get_menu(cid))
                    .collect()
            })
            .unwrap_or_default()
    });
    let Some(idx) = children
        .iter()
        .position(|rc| rc.try_borrow().is_ok_and(|rec| rec.id == except_id))
    else {
        return;
    };
    for rc in children[..idx].iter().rev() {
        if let Ok(mut rec) = rc.try_borrow_mut() {
            if rec.kind != MenuKind::RadioMenuItem {
                break;
            }
            rec.checked = false;
        }
    }
    for rc in &children[idx + 1..] {
        if let Ok(mut rec) = rc.try_borrow_mut() {
            if rec.kind != MenuKind::RadioMenuItem {
                break;
            }
            rec.checked = false;
        }
    }
}

/// Uncheck adjacent sibling `ToolBarRadioButton`s in the same contiguous radio
/// group (stopping at separators or non-radio toolbar items).
pub(crate) fn uncheck_adjacent_radio_toolbar_items(parent_id: usize, except_id: usize) {
    let children: Vec<Rc<RefCell<ToolBarRecord>>> = with_registry(|r| {
        r.get_toolbar(parent_id)
            .map(|p| {
                p.borrow()
                    .children
                    .iter()
                    .filter_map(|&cid| r.get_toolbar(cid))
                    .collect()
            })
            .unwrap_or_default()
    });
    let Some(idx) = children
        .iter()
        .position(|rc| rc.try_borrow().is_ok_and(|rec| rec.id == except_id))
    else {
        return;
    };
    for rc in children[..idx].iter().rev() {
        if let Ok(mut rec) = rc.try_borrow_mut() {
            if rec.kind != ToolBarKind::RadioButton {
                break;
            }
            rec.checked = false;
        }
    }
    for rc in &children[idx + 1..] {
        if let Ok(mut rec) = rc.try_borrow_mut() {
            if rec.kind != ToolBarKind::RadioButton {
                break;
            }
            rec.checked = false;
        }
    }
}
