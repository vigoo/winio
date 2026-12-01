use inherit_methods_macro::inherit_methods;
use winio_handle::AsMenuContainer;
use winio_primitive::Shortcut;

use crate::{Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct RadioMenuItem {
    handle: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl RadioMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent_id = parent.as_menu_container().as_stub();
        Ok(Self {
            handle: MenuHandle::new(MenuKind::RadioMenuItem, Some(parent_id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_checked(&self) -> Result<bool>;

    pub fn set_checked(&mut self, checked: bool) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.handle.click_signal().wait().await
    }
}

winio_handle::impl_as_menu_item!(RadioMenuItem, handle);
