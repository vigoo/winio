use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::{AsWidget, MaybeBorrowedWindow};
use winio_layout::Layoutable;
use winio_primitive::{Failable, Point, Rect, Size, TextWidget, Visible};

use crate::{
    sys,
    sys::{Error, Result},
    widgets::Button,
};

/// Initialization options for [`Dialog`].
pub struct DialogInit<'a> {
    /// Optional owner window. When provided and `modal` is `true`, input to
    /// the owner window is blocked while the dialog is visible.
    pub owner: MaybeBorrowedWindow<'a>,
    /// Whether the dialog is modal. Defaults to `true`.
    pub modal: bool,
    /// Whether the user can resize the dialog. Defaults to `false`.
    pub resizable: bool,
    /// Hint to present the dialog as an attached sheet on platforms that
    /// support window sheets (macOS). Ignored on other platforms. Defaults to
    /// `false`.
    pub sheet: bool,
}

impl<'a> DialogInit<'a> {
    /// Create initialization options for a modal, non-resizable dialog owned by
    /// `owner` (pass `()` for an unowned dialog).
    pub fn new(owner: impl Into<MaybeBorrowedWindow<'a>>) -> Self {
        Self {
            owner: owner.into(),
            modal: true,
            resizable: false,
            sheet: false,
        }
    }

    /// Set whether the dialog is modal.
    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    /// Set whether the dialog can be resized by the user.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Hint whether the dialog should be presented as a window sheet on macOS.
    pub fn sheet(mut self, sheet: bool) -> Self {
        self.sheet = sheet;
        self
    }
}

impl<'a, T: Into<MaybeBorrowedWindow<'a>>> From<T> for DialogInit<'a> {
    fn from(owner: T) -> Self {
        Self::new(owner)
    }
}

/// A native top-level dialog window supporting non-blocking modal presentation,
/// owner blocking, default-button Enter activation, and Escape cancellation.
///
/// ## Platform specific
/// * Win32: Owned popup dialog (`WS_POPUP | WS_CAPTION | WS_SYSMENU`) with
///   refcounted owner disabling while modal.
/// * WinUI: `Window` with `OverlappedPresenter::CreateForDialog()` and native
///   modal presentation when supported.
/// * AppKit: `NSWindow` with non-blocking `NSModalSession` (or attached sheet
///   via `beginSheet:completionHandler:` when `sheet: true`).
/// * Qt: `QDialog` with `Qt::WindowModal` / `Qt::ApplicationModal`.
/// * GTK: Transient modal `GtkWindow`.
/// * UIKit / Android: Not supported; initialization returns
///   `Error::NotSupported`.
#[derive(Debug)]
pub struct Dialog {
    widget: sys::Dialog,
    last_scale: Cell<Option<f64>>,
}

impl Failable for Dialog {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl TextWidget for Dialog {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Dialog {
    /// The inner client size of the dialog.
    pub fn client_size(&self) -> Result<Size>;

    /// The display scale factor of this dialog (`1.0` for standard DPI, `2.0`
    /// for 200%/Retina, etc.).
    pub fn scale_factor(&self) -> Result<f64>;

    /// Designate a [`Button`] as the dialog's default button (activated by
    /// Enter), or pass `None` to clear it.
    ///
    /// ## Platform specific
    /// * Win32: Sets `BS_DEFPUSHBUTTON` on the button and suppresses Enter
    ///   activation when the default button is disabled.
    /// * WinUI: Tracks the default button so Enter activation is suppressed
    ///   when the button is disabled or another button has focus.
    /// * AppKit: Sets `keyEquivalent = "\r"` on the button and suppresses Enter
    ///   activation when disabled or another button has focus.
    /// * Qt: Marks the `QPushButton` as default (`setDefault(true)`).
    /// * GTK: Sets `GtkWindow::default-widget` and applies the
    ///   `suggested-action` style class.
    /// * UIKit / Android: Not supported; returns `Error::NotSupported`.
    pub fn set_default_button(&mut self, button: Option<&Button>) -> Result<()> {
        self.widget
            .set_default_button(button.map(|b| b.as_widget()))
    }

    /// Center the dialog over its owner window (or the primary screen work area
    /// if unowned).
    ///
    /// ## Platform specific
    /// * GTK: Wayland/GTK automatically positions transient modal dialogs over
    ///   their parent; this method is a no-op.
    /// * UIKit / Android: Not supported; returns `Error::NotSupported`.
    pub fn center_on_owner(&mut self) -> Result<()>;

    /// Render the dialog's contents directly to a PNG file.
    ///
    /// Returns `Ok(true)` if the capture succeeded and was written to `path`,
    /// or `Ok(false)` when the dialog is not capturable (e.g. hidden,
    /// zero-sized, or running on the headless stub backend).
    ///
    /// ## Platform specific
    ///
    /// * Qt / GTK / Win32 / WinUI / AppKit: Captures the dialog window to PNG.
    /// * UIKit / Android: Not supported; returns `Error::NotSupported`.
    /// * Stub: Returns `Ok(false)`.
    pub fn grab_png(&mut self, path: impl AsRef<std::path::Path>) -> Result<bool> {
        self.widget.grab_png(path.as_ref())
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for Dialog {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Dialog {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;
}

/// Events of [`Dialog`].
#[derive(Debug)]
#[non_exhaustive]
pub enum DialogEvent {
    /// The user clicked the dialog's close button. If ignored, the dialog stays
    /// open.
    Close,
    /// The user pressed Enter (or activated the dialog's accept action).
    Accept,
    /// The user pressed Escape (or rejected the dialog).
    Cancel,
    /// The dialog has been moved.
    Move,
    /// The dialog has been resized.
    Resize,
    /// The system theme has changed.
    ThemeChanged,
    /// The display scale factor of the dialog has changed.
    ScaleFactorChanged(f64),
}

/// Messages of [`Dialog`].
#[derive(Debug)]
#[non_exhaustive]
pub enum DialogMessage {
    /// Set the outer bounding rectangle of the dialog.
    SetRect(Rect),
    /// Set the dialog title text.
    SetText(String),
    /// Show or hide the dialog.
    SetVisible(bool),
    /// Center the dialog over its owner window.
    CenterOnOwner,
}

impl Component for Dialog {
    type Error = Error;
    type Event = DialogEvent;
    type Init<'a> = DialogInit<'a>;
    type Message = DialogMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Dialog::new(init.owner.0, init.modal, init.resizable, init.sheet)?;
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
                sender.output(DialogEvent::Close);
            }
        };
        let fut_accept = async {
            loop {
                self.widget.wait_accept().await;
                sender.output(DialogEvent::Accept);
            }
        };
        let fut_cancel = async {
            loop {
                self.widget.wait_cancel().await;
                sender.output(DialogEvent::Cancel);
            }
        };
        let fut_move = async {
            loop {
                self.widget.wait_move().await;
                sender.output(DialogEvent::Move);
            }
        };
        let fut_resize = async {
            loop {
                self.widget.wait_size().await;
                sender.output(DialogEvent::Resize);
            }
        };
        let fut_theme = async {
            loop {
                self.widget.wait_theme_changed().await;
                sender.output(DialogEvent::ThemeChanged);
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
                    sender.output(DialogEvent::ScaleFactorChanged(scale));
                }
            }
        };

        futures_util::join!(
            fut_close, fut_accept, fut_cancel, fut_move, fut_resize, fut_theme, fut_scale
        )
        .0
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            DialogMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            DialogMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            DialogMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            DialogMessage::CenterOnOwner => {
                self.center_on_owner()?;
                Ok(false)
            }
        }
    }
}

winio_handle::impl_as_window!(Dialog, widget);
winio_handle::impl_as_container!(Dialog, widget);
