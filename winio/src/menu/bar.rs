use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::{BorrowedMenuContainer, BorrowedWindow};
use winio_primitive::{Failable, Visible};

use crate::{
    sys,
    sys::{Error, Result},
};

/// The menu bar attached to the top of a window.
///
/// It is the root of a menu tree: the items of the menu bar are
/// [`MenuBarItem`](crate::menu::MenuBarItem)s, and each of them pops up a
/// menu of its own.
#[derive(Debug)]
pub struct MenuBar {
    inner: sys::MenuBar,
}

impl Failable for MenuBar {
    type Error = Error;
}

#[inherit_methods(from = "self.inner")]
impl Visible for MenuBar {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, visible: bool) -> Result<()>;
}

impl MenuBar {
    pub(crate) fn as_sys(&self) -> &sys::MenuBar {
        &self.inner
    }

    /// Returns the platform Application menu container when the OS provides a
    /// dedicated top-level application menu (macOS index 0).
    ///
    /// ## Platform specific
    /// * AppKit: Always returns `Some(...)` pointing to the automatically
    ///   reserved Application menu at index 0, so the first
    ///   [`MenuBarItem`](crate::menu::MenuBarItem) (such as `"File"`) is never
    ///   swallowed as the application menu.
    /// * All other backends: Returns `None`.
    pub fn app_menu(&self) -> Option<BorrowedMenuContainer<'_>> {
        self.inner.app_menu()
    }
}

/// Events of [`MenuBar`].
#[derive(Debug)]
#[non_exhaustive]
pub enum MenuBarEvent {}

/// Messages of [`MenuBar`].
#[derive(Debug)]
#[non_exhaustive]
pub enum MenuBarMessage {}

impl Component for MenuBar {
    type Error = Error;
    type Event = MenuBarEvent;
    type Init<'a> = BorrowedWindow<'a>;
    type Message = MenuBarMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let inner = sys::MenuBar::new(init)?;
        Ok(Self { inner })
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {}
    }
}
