use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::{AsWidget, BorrowedWindow};
use winio_primitive::{Failable, PopoverEdge, Rect, Size};

use crate::{
    sys,
    sys::{Error, Result},
};

/// A lightweight floating surface anchored to a rectangle within a widget,
/// automatically dismissed when the user clicks outside or presses Escape.
///
/// `Popover` implements [`AsContainer`](winio_handle::AsContainer), so any
/// standard winio widgets and layouts can be placed inside it.
#[derive(Debug)]
pub struct Popover {
    widget: sys::Popover,
}

impl Failable for Popover {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl Popover {
    /// Show the popover anchored to `anchor_rect` (in logical widget-local
    /// coordinates of `anchor`), preferring `preferred_edge` and sized to
    /// `content_size`.
    ///
    /// ## Platform specific
    /// * WinUI: Currently returns `E_NOTIMPL` because `winio-winui3` does not
    ///   yet bind `Microsoft.UI.Xaml.Controls.Flyout` / `FlyoutShowOptions`.
    /// * UIKit / Android: Not supported; returns `Error::NotSupported`.
    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        self.widget
            .show_anchored(anchor, anchor_rect, preferred_edge, content_size)
    }

    /// Hide the popover if it is currently shown.
    pub fn hide(&mut self) -> Result<()>;

    /// Return whether the popover is currently shown.
    pub fn is_shown(&self) -> Result<bool>;

    /// Return the current logical content size of the popover.
    pub fn content_size(&self) -> Result<Size>;
}

/// Events of [`Popover`].
#[derive(Debug)]
#[non_exhaustive]
pub enum PopoverEvent {
    /// The popover was dismissed (either by clicking outside, pressing Escape,
    /// or calling [`Popover::hide`]).
    Dismissed,
}

/// Messages of [`Popover`].
#[derive(Debug)]
#[non_exhaustive]
pub enum PopoverMessage {
    /// Hide the popover.
    Hide,
}

impl Component for Popover {
    type Error = Error;
    type Event = PopoverEvent;
    type Init<'a> = BorrowedWindow<'a>;
    type Message = PopoverMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Popover::new(init)?;
        Ok(Self { widget })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.widget.wait_dismissed().await;
            sender.output(PopoverEvent::Dismissed);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            PopoverMessage::Hide => {
                self.hide()?;
                Ok(false)
            }
        }
    }
}

winio_handle::impl_as_container!(Popover, widget);
