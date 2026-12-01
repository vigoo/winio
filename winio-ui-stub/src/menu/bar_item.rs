use inherit_methods_macro::inherit_methods;

use crate::{
    Result,
    menu::{MenuBar, MenuHandle},
    registry::MenuKind,
};

#[derive(Debug)]
pub struct MenuBarItem {
    handle: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl MenuBarItem {
    pub fn new(parent: &MenuBar) -> Result<Self> {
        Ok(Self {
            handle: MenuHandle::new(MenuKind::MenuBarItem, Some(parent.handle.id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

winio_handle::impl_as_menu_container!(MenuBarItem, handle);
