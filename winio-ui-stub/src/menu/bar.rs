use inherit_methods_macro::inherit_methods;
use winio_handle::{AsMenuContainer, AsWindow, BorrowedMenuContainer};

use crate::{Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct MenuBar {
    pub(crate) handle: MenuHandle,
    app_menu: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl MenuBar {
    pub fn new(parent: impl AsWindow) -> Result<Self> {
        let owner_id = parent.as_window().as_stub();
        let handle = MenuHandle::new_with_owner(MenuKind::MenuBar, None, Some(owner_id));
        let app_menu =
            MenuHandle::new_with_owner(MenuKind::AppMenu, Some(handle.id), Some(owner_id));
        Ok(Self { handle, app_menu })
    }

    pub fn app_menu(&self) -> Option<BorrowedMenuContainer<'_>> {
        Some(self.app_menu.as_menu_container())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;
}
