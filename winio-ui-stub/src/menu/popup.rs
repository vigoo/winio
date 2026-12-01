use inherit_methods_macro::inherit_methods;
use winio_handle::AsMenuContainer;

use crate::{Image, Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct PopupMenuItem {
    handle: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl PopupMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent_id = parent.as_menu_container().as_stub();
        Ok(Self {
            handle: MenuHandle::new(MenuKind::PopupMenuItem, Some(parent_id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;
}

winio_handle::impl_as_menu_container!(PopupMenuItem, handle);
winio_handle::impl_as_menu_item!(PopupMenuItem, handle);
