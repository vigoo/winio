use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::BorrowedMenuContainer;
use winio_primitive::{Enable, Failable, Shortcut, StandardMenuItem, TextWidget};

use crate::{
    sys,
    sys::{Error, Result},
    ui::Image,
};

/// A plain item of a menu, which triggers an event when the user selects it.
#[derive(Debug)]
pub struct MenuItem {
    inner: sys::MenuItem,
}

impl Failable for MenuItem {
    type Error = Error;
}

#[inherit_methods(from = "self.inner")]
impl Enable for MenuItem {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, enabled: bool) -> Result<()>;
}

#[inherit_methods(from = "self.inner")]
impl TextWidget for MenuItem {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

impl MenuItem {
    /// Set the icon of the menu item.
    ///
    /// If `icon` is `None`, the icon is removed.
    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        self.inner.set_icon(icon.map(|icon| &icon.0))
    }

    /// Get the keyboard shortcut bound to this menu item, if any.
    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        self.inner.shortcut()
    }

    /// Set or clear the keyboard shortcut bound to this menu item.
    ///
    /// ## Platform specific
    /// * Win32: Formats the shortcut label onto the menu item text and
    ///   registers a window `HACCEL` accelerator (Win32 `HACCEL` does not
    ///   support `Modifiers::META`).
    /// * WinUI: Registers a `KeyboardAccelerator` on the `MenuFlyoutItem`.
    /// * AppKit: Sets `NSMenuItem` key equivalent and modifier mask.
    /// * Qt: Sets `QAction::setShortcut` with `Qt::WindowShortcut` context.
    /// * GTK: Sets the `"accel"` menu attribute and registers a window
    ///   `ShortcutController` entry.
    /// * UIKit / Android: Stores the shortcut; hardware key dispatch varies by
    ///   platform.
    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        self.inner.set_shortcut(shortcut)
    }

    /// Configure this item as a standard platform menu action (such as Cut,
    /// Copy, Paste, Preferences, or Quit).
    ///
    /// Sets the default label if the item text is currently empty and sets the
    /// default shortcut if none is configured.
    ///
    /// ## Platform specific
    /// * AppKit: Connects standard responder items (`Cut`, `Copy`, `Paste`,
    ///   `SelectAll`, `Undo`, `Redo`, `Hide`, `HideOthers`, `ShowAll`,
    ///   `Minimize`, `Zoom`, `Quit`) to nil-targeted AppKit responder selectors
    ///   (`terminate:` invokes the app quit guard). `Preferences` remains wired
    ///   to [`MenuItemEvent::Click`].
    /// * Other backends: Applies default label and shortcut; `Quit` invokes
    ///   [`App::request_quit`](crate::ui::App::request_quit) when clicked in
    ///   addition to emitting [`MenuItemEvent::Click`].
    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        if self.text()?.is_empty() {
            self.set_text(role.default_label())?;
        }
        if self.shortcut()?.is_none()
            && let Some(shortcut) = role.default_shortcut()
        {
            self.set_shortcut(Some(shortcut))?;
        }
        self.inner.set_standard_role(role)
    }
}

/// Events of [`MenuItem`].
#[derive(Debug)]
#[non_exhaustive]
pub enum MenuItemEvent {
    /// The menu item has been clicked.
    Click,
}

/// Messages of [`MenuItem`].
#[derive(Debug)]
#[non_exhaustive]
pub enum MenuItemMessage {
    /// The text has been changed.
    SetText(String),
    /// Enable or disable the menu item.
    SetEnabled(bool),
    /// Set or clear the keyboard shortcut.
    SetShortcut(Option<Shortcut>),
}

impl Component for MenuItem {
    type Error = Error;
    type Event = MenuItemEvent;
    type Init<'a> = BorrowedMenuContainer<'a>;
    type Message = MenuItemMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let inner = sys::MenuItem::new(init)?;
        Ok(Self { inner })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.inner.wait_click().await;
            sender.output(MenuItemEvent::Click);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            MenuItemMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            MenuItemMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(true)
            }
            MenuItemMessage::SetShortcut(shortcut) => {
                self.set_shortcut(shortcut)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_menu_item!(MenuItem, inner);
