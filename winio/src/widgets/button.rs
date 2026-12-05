use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    ButtonStyle, Enable, Failable, Layoutable, Measurement, Point, Rect, Size, TextWidget, ToolTip,
    Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
    ui::Image,
};

/// A button that triggers an event when pressed by the user.
#[derive(Debug)]
pub struct Button {
    widget: sys::Button,
}

impl Failable for Button {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for Button {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl TextWidget for Button {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

impl Button {
    /// Set the icon of the button.
    ///
    /// If `icon` is `None`, the icon is removed.
    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        self.widget.set_icon(icon.map(|icon| &icon.0))
    }

    /// Set the visual presentation style of the button (standard dialog button,
    /// flat toolbar button, compact pill, or connected segmented control item).
    ///
    /// ## Platform specific
    ///
    /// * Qt: Renders `Tool` with native `QStyle::CC_ToolButton` auto-raise and
    ///   `Compact`/`Segment*` with palette-aware pills and connected segments.
    /// * GTK: Applies `.flat` for `Tool` and compact/segmented CSS classes for
    ///   `Compact` and `Segment*`.
    /// * Win32: Custom-draws `Tool`, `Compact`, and `Segment*` with theme and
    ///   dark-mode colors.
    /// * WinUI: Adjusts border thickness, background, and padding for `Tool`,
    ///   `Compact`, and `Segment*`.
    /// * AppKit: Configures `NSBezelStyle` and hover-only borders.
    /// * UIKit / Android: Applies compact background styling for `Tool`,
    ///   `Compact`, and `Segment*`.
    pub fn set_style(&mut self, style: ButtonStyle) -> Result<()> {
        self.widget.set_style(style)
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for Button {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Enable for Button {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Button {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events of [`Button`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ButtonEvent {
    /// The button has been clicked.
    Click,
}

/// Messages of [`Button`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ButtonMessage {
    /// Set the rect.
    SetRect(Rect),
    /// Set the enabled state.
    SetEnabled(bool),
    /// Set the visible state.
    SetVisible(bool),
    /// Set the tooltip.
    SetTooltip(String),
    /// Set the text.
    SetText(String),
    /// Set the visual presentation style.
    SetStyle(ButtonStyle),
}

impl Component for Button {
    type Error = Error;
    type Event = ButtonEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = ButtonMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Button::new(init)?;
        Ok(Self { widget })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.widget.wait_click().await;
            sender.output(ButtonEvent::Click);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ButtonMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            ButtonMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            ButtonMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            ButtonMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            ButtonMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            ButtonMessage::SetStyle(style) => {
                self.set_style(style)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_widget!(Button, widget);
