use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender, Prop, PropSource, Radio, RadioEvent};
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

/// A push-style button that toggles between checked (pressed) and unchecked
/// states.
///
/// Implements [`Radio`] so multiple toggle buttons can be combined in a
/// [`RadioGroup`](winio_elm::RadioGroup) to build segmented view switchers.
#[derive(Debug)]
pub struct ToggleButton {
    widget: sys::ToggleButton,
    checked_prop: PropSource<bool>,
}

impl Failable for ToggleButton {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for ToggleButton {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl TextWidget for ToggleButton {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl ToggleButton {
    /// Set the icon of the toggle button, or pass `None` to clear it.
    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        self.widget.set_icon(icon.map(|icon| &icon.0))
    }

    /// Set the visual presentation style of the toggle button.
    ///
    /// See [`Button::set_style`](crate::widgets::Button::set_style) for
    /// platform-specific rendering details.
    pub fn set_style(&mut self, style: ButtonStyle) -> Result<()> {
        self.widget.set_style(style)
    }

    /// Whether the toggle button is currently checked (pressed).
    pub fn is_checked(&self) -> Result<bool>;

    /// Set the checked state of the toggle button.
    pub fn set_checked(&mut self, v: bool) -> Result<()> {
        if v != self.is_checked()? {
            self.widget.set_checked(v)?;
            self.checked_prop.notify(v);
        }
        Ok(())
    }

    /// Property for [`ToggleButton::is_checked`].
    pub fn checked_prop(&mut self) -> Result<Prop<'_, bool>> {
        Ok(self.checked_prop.as_prop(self.is_checked()?))
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for ToggleButton {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Enable for ToggleButton {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for ToggleButton {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events of [`ToggleButton`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ToggleButtonEvent {
    /// The toggle button has been clicked by the user.
    Click,
}

/// Messages of [`ToggleButton`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ToggleButtonMessage {
    /// The checked state has been changed by user click.
    #[doc(hidden)]
    ChangeInputChecked,
    /// Set the checked state.
    SetChecked(bool),
    /// Set the rect.
    SetRect(Rect),
    /// Set the text.
    SetText(String),
    /// Set the enabled state.
    SetEnabled(bool),
    /// Set the visible state.
    SetVisible(bool),
    /// Set the tooltip.
    SetTooltip(String),
    /// Set the visual presentation style.
    SetStyle(ButtonStyle),
}

impl Component for ToggleButton {
    type Error = Error;
    type Event = ToggleButtonEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = ToggleButtonMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::ToggleButton::new(init)?;
        let checked_prop = PropSource::new();
        Ok(Self {
            widget,
            checked_prop,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.widget.wait_click().await;
            sender.post(ToggleButtonMessage::ChangeInputChecked);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ToggleButtonMessage::ChangeInputChecked => {
                let checked = self.widget.is_checked()?;
                self.checked_prop.notify(checked);
                sender.output(ToggleButtonEvent::Click);
                Ok(false)
            }
            ToggleButtonMessage::SetChecked(v) => {
                self.set_checked(v)?;
                Ok(true)
            }
            ToggleButtonMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            ToggleButtonMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            ToggleButtonMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            ToggleButtonMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            ToggleButtonMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            ToggleButtonMessage::SetStyle(style) => {
                self.set_style(style)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_widget!(ToggleButton, widget);

impl Radio for ToggleButton {
    fn is_checked(&self) -> Result<bool> {
        ToggleButton::is_checked(self)
    }

    fn set_checked(&mut self, v: bool) -> Result<()> {
        ToggleButton::set_checked(self, v)
    }
}

impl RadioEvent for ToggleButtonEvent {
    fn is_click(&self) -> bool {
        matches!(self, Self::Click)
    }
}
