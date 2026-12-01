use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    CursorShape, Enable, Failable, Focusable, KeyEvent, Layoutable, MouseEvent, MouseMoveEvent,
    MouseWheelEvent, Point, Rect, Size, ToolTip, Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
    ui::DrawingContext,
};

/// A drawing surface for custom graphics, which also receives pointer and
/// keyboard input from the user.
///
/// It doesn't ensure hardware acceleration, so it might be slow on some
/// platforms. [`WgpuCanvas`](crate::widgets::WgpuCanvas) is a better choice if
/// you need hardware acceleration.
#[derive(Debug)]
pub struct Canvas {
    widget: sys::Canvas,
}

impl Canvas {
    /// Create the [`DrawingContext`] of the current canvas.
    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        Ok(DrawingContext::new(self.widget.context()?))
    }

    /// The display scale factor of this canvas (`1.0` for standard DPI, `2.0`
    /// for 200%/Retina, etc.).
    pub fn scale_factor(&self) -> Result<f64> {
        self.widget.scale_factor()
    }

    /// Set the cursor shape displayed when the pointer hovers over this canvas.
    ///
    /// ## Platform specific
    /// * UIKit & Android: Touch platforms do not have a desktop pointer cursor
    ///   (no-op).
    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        self.widget.set_cursor(cursor)
    }

    /// Capture or release pointer events so mouse movement and button releases
    /// continue to be delivered to this canvas even while the pointer moves
    /// outside its bounds.
    ///
    /// ## Platform specific
    /// * AppKit: macOS automatically delivers drag and release events to the
    ///   pressed view between `mouseDown:` and `mouseUp:`.
    /// * GTK 4: Pointer grabs during active drags are managed implicitly by the
    ///   gesture/event controller.
    /// * UIKit & Android: Touch gestures are captured automatically by the
    ///   originating view.
    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        self.widget.set_mouse_capture(capture)
    }

    /// Enable screen-reader / UI automation accessibility on this canvas using
    /// an initial [`accesskit::TreeUpdate`].
    ///
    /// Node bounding rectangles in `initial_tree` and subsequent updates should
    /// be expressed in canvas-local **physical pixels** (`logical *
    /// scale_factor()`). The root node should have [`accesskit::Role::Window`]
    /// (required by Linux AT-SPI for window activation events and expected by
    /// AppKit / UIA).
    ///
    /// Subsequent tree changes (incremental or full) should be pushed via
    /// [`Canvas::update_accessibility`], and assistive-technology action
    /// requests are emitted as [`CanvasEvent::AccessibilityAction`].
    ///
    /// ## Platform specific
    /// * Win32: Attaches an `accesskit_windows::Adapter` to the canvas `HWND`
    ///   and handles `WM_GETOBJECT` plus focus updates.
    /// * AppKit: Integrates `accesskit_macos::Adapter` directly into the canvas
    ///   `NSView` for VoiceOver / Accessibility Inspector.
    /// * Qt / GTK (Linux): Exposes the tree over AT-SPI via
    ///   `accesskit_unix::Adapter`.
    /// * WinUI / UIKit / Android: Accessibility tree bridging is not yet
    ///   supported and returns `Ok(())` as a no-op.
    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        self.widget.enable_accessibility(initial_tree)
    }

    /// Push an incremental (or full) [`accesskit::TreeUpdate`] to the canvas
    /// accessibility adapter.
    ///
    /// Does nothing if [`Canvas::enable_accessibility`] has not been called yet
    /// or no assistive technology is currently observing the tree.
    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        self.widget.update_accessibility(update)
    }
}

impl Failable for Canvas {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl Focusable for Canvas {
    fn focus(&mut self) -> Result<()>;

    fn is_focused(&self) -> Result<bool>;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for Canvas {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Visible for Canvas {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Enable for Canvas {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Canvas {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;
}

/// Events of [`Canvas`].
#[derive(Debug)]
#[non_exhaustive]
pub enum CanvasEvent {
    /// The mouse moved over the canvas (or outside its bounds while captured).
    MouseMove(MouseMoveEvent),
    /// The mouse pointer entered the canvas bounds.
    MouseEnter,
    /// The mouse pointer left the canvas bounds.
    MouseLeave,
    /// A mouse button was pressed down.
    MouseDown(MouseEvent),
    /// A mouse button was released.
    MouseUp(MouseEvent),
    /// The mouse wheel or trackpad scrolled.
    MouseWheel(MouseWheelEvent),
    /// A keyboard key was pressed down.
    KeyDown(KeyEvent),
    /// A keyboard key was released.
    KeyUp(KeyEvent),
    /// A Unicode character was produced directly by a key press. Text
    /// containing multiple characters produces one event per character.
    KeyChar(char),
    /// The canvas gained keyboard focus.
    FocusIn,
    /// The canvas lost keyboard focus.
    FocusOut,
    /// A context menu was requested at the given canvas-local logical point.
    ContextMenu(Point),
    /// An assistive technology requested an action on a node in this canvas's
    /// accessibility tree.
    #[cfg(feature = "accessibility")]
    AccessibilityAction(accesskit::ActionRequest),
}

/// Messages of [`Canvas`].
#[derive(Debug)]
#[non_exhaustive]
pub enum CanvasMessage {
    /// Set the visible state.
    SetVisible(bool),
    /// Set the enabled state.
    SetEnabled(bool),
    /// Set the tooltip.
    SetTooltip(String),
    /// Set the rect.
    SetRect(Rect),
    /// Set the hover cursor shape.
    SetCursor(CursorShape),
    /// Enable or disable pointer capture.
    SetMouseCapture(bool),
    /// Request keyboard focus.
    Focus,
}

impl Component for Canvas {
    type Error = Error;
    type Event = CanvasEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = CanvasMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Canvas::new(init)?;
        Ok(Self { widget })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let fut_move = async {
            loop {
                let ev = self.widget.wait_mouse_move().await;
                sender.output(CanvasEvent::MouseMove(ev));
            }
        };
        let fut_enter = async {
            loop {
                self.widget.wait_mouse_enter().await;
                sender.output(CanvasEvent::MouseEnter);
            }
        };
        let fut_leave = async {
            loop {
                self.widget.wait_mouse_leave().await;
                sender.output(CanvasEvent::MouseLeave);
            }
        };
        let fut_down = async {
            loop {
                let ev = self.widget.wait_mouse_down().await;
                sender.output(CanvasEvent::MouseDown(ev));
            }
        };
        let fut_up = async {
            loop {
                let ev = self.widget.wait_mouse_up().await;
                sender.output(CanvasEvent::MouseUp(ev));
            }
        };
        let fut_wheel = async {
            loop {
                let ev = self.widget.wait_mouse_wheel().await;
                sender.output(CanvasEvent::MouseWheel(ev));
            }
        };
        let fut_key_down = async {
            loop {
                let ev = self.widget.wait_key_down().await;
                sender.output(CanvasEvent::KeyDown(ev));
            }
        };
        let fut_key_up = async {
            loop {
                let ev = self.widget.wait_key_up().await;
                sender.output(CanvasEvent::KeyUp(ev));
            }
        };
        let fut_key_char = async {
            loop {
                let c = self.widget.wait_key_char().await;
                sender.output(CanvasEvent::KeyChar(c));
            }
        };
        let fut_focus_in = async {
            loop {
                self.widget.wait_focus_in().await;
                sender.output(CanvasEvent::FocusIn);
            }
        };
        let fut_focus_out = async {
            loop {
                self.widget.wait_focus_out().await;
                sender.output(CanvasEvent::FocusOut);
            }
        };
        let fut_context_menu = async {
            loop {
                let p = self.widget.wait_context_menu().await;
                sender.output(CanvasEvent::ContextMenu(p));
            }
        };
        #[cfg(feature = "accessibility")]
        let fut_a11y = async {
            loop {
                let req = self.widget.wait_accessibility_action().await;
                sender.output(CanvasEvent::AccessibilityAction(req));
            }
        };
        #[cfg(not(feature = "accessibility"))]
        let fut_a11y = std::future::pending::<()>();
        futures_util::join!(
            fut_move,
            fut_enter,
            fut_leave,
            fut_down,
            fut_up,
            fut_wheel,
            fut_key_down,
            fut_key_up,
            fut_key_char,
            fut_focus_in,
            fut_focus_out,
            fut_context_menu,
            fut_a11y
        )
        .0
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            CanvasMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            CanvasMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            CanvasMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            CanvasMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            CanvasMessage::SetCursor(cursor) => {
                self.set_cursor(cursor)?;
                Ok(false)
            }
            CanvasMessage::SetMouseCapture(capture) => {
                self.set_mouse_capture(capture)?;
                Ok(false)
            }
            CanvasMessage::Focus => {
                self.focus()?;
                Ok(false)
            }
        }
    }
}

winio_handle::impl_as_widget!(Canvas, widget);
