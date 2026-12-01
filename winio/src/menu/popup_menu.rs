use winio_elm::{Component, ComponentSender};
use winio_handle::{AsWidget, AsWindow};
use winio_primitive::{Failable, Point};

use crate::{
    sys,
    sys::{Error, Result},
};

/// A standalone context / popup menu that can be displayed at an arbitrary
/// position relative to a window or widget.
///
/// Unlike [`PopupMenuItem`](crate::menu::PopupMenuItem) (which is a submenu
/// attached to another menu), `PopupMenu` is a top-level menu container that
/// accepts [`MenuItem`](crate::menu::MenuItem),
/// [`CheckMenuItem`](crate::menu::CheckMenuItem),
/// [`RadioMenuItem`](crate::menu::RadioMenuItem),
/// [`PopupMenuItem`](crate::menu::PopupMenuItem), and
/// [`SeparatorMenuItem`](crate::menu::SeparatorMenuItem) children.
#[derive(Debug)]
pub struct PopupMenu {
    inner: sys::PopupMenu,
}

impl Failable for PopupMenu {
    type Error = Error;
}

impl PopupMenu {
    /// Create a new standalone [`PopupMenu`].
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: sys::PopupMenu::new()?,
        })
    }

    /// Show the popup menu anchored at `pos` in logical client coordinates of
    /// `window`.
    ///
    /// ## Platform specific
    /// * UIKit: Not supported programmatically; returns `Error::NotSupported`.
    /// * Android: Anchors to the activity's content view; `pos` is ignored by
    ///   `android.widget.PopupMenu`.
    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        self.inner.popup_on_window(window, pos)
    }

    /// Show the popup menu anchored at `pos` in logical widget-local
    /// coordinates of `widget`.
    ///
    /// ## Platform specific
    /// * UIKit: Not supported programmatically; returns `Error::NotSupported`.
    /// * Android: Anchors to the activity's content view; `pos` is ignored by
    ///   `android.widget.PopupMenu`.
    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        self.inner.popup_on_widget(widget, pos)
    }
}

/// Events of [`PopupMenu`].
#[derive(Debug)]
#[non_exhaustive]
pub enum PopupMenuEvent {
    /// The popup menu was dismissed (either after selecting an item or clicking
    /// outside / pressing Escape).
    Dismissed,
}

/// Messages of [`PopupMenu`].
#[derive(Debug)]
#[non_exhaustive]
pub enum PopupMenuMessage {}

impl Component for PopupMenu {
    type Error = Error;
    type Event = PopupMenuEvent;
    type Init<'a> = ();
    type Message = PopupMenuMessage;

    async fn init(_init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        Self::new()
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.inner.wait_dismissed().await;
            sender.output(PopupMenuEvent::Dismissed);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {}
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, inner);
