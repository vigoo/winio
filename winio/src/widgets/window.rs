use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_layout::Layoutable;
use winio_primitive::{Failable, Point, Rect, Size, TextWidget, Visible};

#[cfg(windows)]
pub use crate::sys::Backdrop;
#[cfg(target_os = "macos")]
pub use crate::sys::Vibrancy;
use crate::{
    sys,
    sys::{Error, Result},
};

/// The top-level container of the application, with its own title bar and
/// border.
#[derive(Debug)]
pub struct Window {
    widget: sys::Window,
    last_scale: Cell<Option<f64>>,
}

impl Failable for Window {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl TextWidget for Window {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Window {
    /// The inner client size.
    pub fn client_size(&self) -> Result<Size>;

    /// The display scale factor of this window (`1.0` for standard 96/72 DPI,
    /// `2.0` for 200%/Retina, etc.).
    pub fn scale_factor(&self) -> Result<f64>;

    /// Set window icon by resource ID.
    #[cfg(windows)]
    pub fn set_icon_by_id(&mut self, id: u16) -> Result<()>;

    /// Get window style.
    #[cfg(win32)]
    pub fn style(&self) -> Result<u32>;

    /// Set window style.
    #[cfg(win32)]
    pub fn set_style(&mut self, s: u32) -> Result<()>;

    /// Get window extended style.
    #[cfg(win32)]
    pub fn ex_style(&self) -> Result<u32>;

    /// Set window extended style.
    #[cfg(win32)]
    pub fn set_ex_style(&mut self, s: u32) -> Result<()>;

    /// Get the backdrop effect of the window.
    ///
    /// Returns an error if the platform does not support it.
    ///
    /// ## Platform specific
    /// * Win32: Supported on Windows 11 22H2 and later; some controls might
    ///   look weird.
    /// * WinUI: Supported on 1.3 and later; the color of the title bar might be
    ///   different from the client area.
    #[cfg(windows)]
    pub fn backdrop(&self) -> Result<Backdrop>;

    /// Set the backdrop effect of the window.
    ///
    /// ## Platform specific
    /// * Win32: backdrop effects may cause rendering artifacts.
    #[cfg(windows)]
    pub fn set_backdrop(&mut self, backdrop: Backdrop) -> Result<()>;

    /// Get the visual effect of the window.
    #[cfg(target_os = "macos")]
    pub fn vibrancy(&self) -> Result<Option<Vibrancy>>;

    /// Set the visual effect of the window.
    ///
    /// ## Platform specific
    /// * macOS: Supported on macOS 10.10 and later.
    #[cfg(target_os = "macos")]
    pub fn set_vibrancy(&mut self, v: Option<Vibrancy>) -> Result<()>;

    /// Render the window's contents directly to a PNG file.
    ///
    /// Returns `Ok(true)` if the capture succeeded and was written to `path`,
    /// or `Ok(false)` when the window is not capturable (e.g. hidden,
    /// zero-sized, or running on the headless stub backend).
    ///
    /// ## Platform specific
    ///
    /// * Qt: Renders the `QWidget` via `QWidget::grab()`.
    /// * GTK: Snapshots the `GtkWindow` via `GtkWidgetPaintable` and its active
    ///   GSK renderer.
    /// * Win32 / WinUI: Captures the native `HWND` via `PrintWindow`
    ///   (`PW_RENDERFULLCONTENT`) and encodes PNG.
    /// * AppKit: Captures the window's content view via
    ///   `bitmapImageRepForCachingDisplayInRect`.
    /// * UIKit: Renders the `UIWindow` hierarchy into a PNG image.
    /// * Android: Draws the root view into an `ARGB_8888` `Bitmap` and
    ///   compresses as PNG.
    /// * Stub: Returns `Ok(false)`.
    pub fn grab_png(&mut self, path: impl AsRef<std::path::Path>) -> Result<bool> {
        self.widget.grab_png(path.as_ref())
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for Window {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Window {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;
}

/// Events of [`Window`].
#[derive(Debug)]
#[non_exhaustive]
pub enum WindowEvent {
    /// The window is about to close. If it is ignored, the window WILL NOT
    /// close.
    Close,
    /// The window has been moved.
    Move,
    /// The window has been resized.
    Resize,
    /// The window theme has been changed.
    ThemeChanged,
    /// The window display scale factor has changed (e.g. moved to a monitor
    /// with a different DPI).
    ScaleFactorChanged(f64),
}

/// Messages of [`Window`].
#[derive(Debug)]
#[non_exhaustive]
pub enum WindowMessage {
    /// Set the rect.
    SetRect(Rect),
    /// Set the text.
    SetText(String),
    /// Set the visible state.
    SetVisible(bool),
    #[cfg(win32)]
    /// Set the style.
    SetStyle(u32),
    #[cfg(win32)]
    /// Set the ex style.
    SetExStyle(u32),
    #[cfg(windows)]
    /// Set the backdrop.
    SetBackdrop(Backdrop),
    #[cfg(target_os = "macos")]
    /// Set the vibrancy.
    SetVibrancy(Option<Vibrancy>),
}

impl Component for Window {
    type Error = Error;
    type Event = WindowEvent;
    type Init<'a> = ();
    type Message = WindowMessage;

    async fn init(_init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Window::new()?;
        let initial_scale = widget
            .scale_factor()
            .ok()
            .filter(|s| s.is_finite() && *s > 0.0);
        Ok(Self {
            widget,
            last_scale: Cell::new(initial_scale),
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let fut_close = async {
            loop {
                self.widget.wait_close().await;
                sender.output(WindowEvent::Close);
            }
        };
        let fut_move = async {
            loop {
                self.widget.wait_move().await;
                sender.output(WindowEvent::Move);
            }
        };
        let fut_resize = async {
            loop {
                self.widget.wait_size().await;
                sender.output(WindowEvent::Resize);
            }
        };
        let fut_theme = async {
            loop {
                self.widget.wait_theme_changed().await;
                sender.output(WindowEvent::ThemeChanged);
            }
        };
        let fut_scale = async {
            loop {
                self.widget.wait_scale_factor_changed().await;
                if let Ok(scale) = self.widget.scale_factor()
                    && scale.is_finite()
                    && scale > 0.0
                    && self.last_scale.get() != Some(scale)
                {
                    self.last_scale.set(Some(scale));
                    sender.output(WindowEvent::ScaleFactorChanged(scale));
                }
            }
        };

        futures_util::join!(fut_close, fut_move, fut_resize, fut_theme, fut_scale).0
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            WindowMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            WindowMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            WindowMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            #[cfg(win32)]
            WindowMessage::SetStyle(style) => {
                self.set_style(style)?;
                Ok(true)
            }
            #[cfg(win32)]
            WindowMessage::SetExStyle(ex_style) => {
                self.set_ex_style(ex_style)?;
                Ok(true)
            }
            #[cfg(windows)]
            WindowMessage::SetBackdrop(backdrop) => {
                self.set_backdrop(backdrop)?;
                Ok(true)
            }
            #[cfg(target_os = "macos")]
            WindowMessage::SetVibrancy(vibrancy) => {
                self.set_vibrancy(vibrancy)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_window!(Window, widget);
winio_handle::impl_as_container!(Window, widget);
