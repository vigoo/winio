use gtk4::{gio, glib, prelude::*};
use winio_handle::{AsWindow, BorrowedMenuContainer};

use crate::{
    Error, Result,
    menu::{register_actions, register_menu_bar, set_menu_shortcut_controller},
};

#[derive(Debug)]
pub struct MenuBar {
    window: glib::WeakRef<gtk4::Window>,
    widget: gtk4::PopoverMenuBar,
    menu: gio::Menu,
    shortcut_controller: gtk4::ShortcutController,
    controller_attached: bool,
}

impl MenuBar {
    pub fn new(parent: impl AsWindow) -> Result<Self> {
        let window = parent.as_window().to_gtk();
        let content = window
            .child()
            .and_then(|child| child.downcast::<gtk4::Box>().ok())
            .ok_or(Error::CastFailed)?;

        let mut child = content.first_child();
        while let Some(c) = child {
            if c.is::<gtk4::PopoverMenuBar>() {
                return Err(Error::MenuBarExists);
            }
            child = c.next_sibling();
        }

        let menu = gio::Menu::new();
        register_actions(window);

        let shortcut_controller = gtk4::ShortcutController::new();
        shortcut_controller.set_scope(gtk4::ShortcutScope::Managed);
        window.add_controller(shortcut_controller.clone());
        set_menu_shortcut_controller(&menu, &shortcut_controller);

        let widget = gtk4::PopoverMenuBar::from_model(Some(&menu));
        register_menu_bar(&widget);
        content.prepend(&widget);

        let window_weak = glib::WeakRef::new();
        window_weak.set(Some(window));
        Ok(Self {
            window: window_weak,
            widget,
            menu,
            shortcut_controller,
            controller_attached: true,
        })
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.widget.get_visible())
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        self.widget.set_visible(visible);
        if let Some(window) = self.window.upgrade() {
            if visible && !self.controller_attached {
                window.add_controller(self.shortcut_controller.clone());
                self.controller_attached = true;
            } else if !visible && self.controller_attached {
                window.remove_controller(&self.shortcut_controller);
                self.controller_attached = false;
            }
        }
        Ok(())
    }

    pub(crate) fn menu(&self) -> &gio::Menu {
        &self.menu
    }

    pub fn app_menu(&self) -> Option<BorrowedMenuContainer<'_>> {
        None
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        if self.controller_attached
            && let Some(window) = self.window.upgrade()
        {
            window.remove_controller(&self.shortcut_controller);
        }
        self.widget.unparent();
    }
}
