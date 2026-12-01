use inherit_methods_macro::inherit_methods;
use winio_handle::AsMenuContainer;
use winio_primitive::{Shortcut, StandardMenuItem};

use crate::{
    Image, Result,
    menu::{
        ActionClick, ActionHandle,
        ffi::{QMenu, menu_add_action},
    },
};

#[derive(Debug)]
pub struct MenuItem {
    action: ActionHandle,
    click: ActionClick,
}

#[inherit_methods(from = "self.action")]
impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let menu = parent.as_menu_container().as_qt::<QMenu>();
        let action = unsafe { menu_add_action(menu)? };
        Ok(Self {
            action: ActionHandle::new(action),
            click: ActionClick::new(action)?,
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        self.click.set_standard_role(role);
        Ok(())
    }

    pub async fn wait_click(&self) {
        self.click.wait_click().await
    }
}

winio_handle::impl_as_menu_item!(MenuItem, action);
