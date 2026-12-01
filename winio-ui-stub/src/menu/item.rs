use inherit_methods_macro::inherit_methods;
use winio_handle::AsMenuContainer;
use winio_primitive::{Shortcut, StandardMenuItem};

use crate::{Image, Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct MenuItem {
    handle: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent_id = parent.as_menu_container().as_stub();
        Ok(Self {
            handle: MenuHandle::new(MenuKind::MenuItem, Some(parent_id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()>;

    pub async fn wait_click(&self) {
        self.handle.click_signal().wait().await
    }
}

winio_handle::impl_as_menu_item!(MenuItem, handle);
