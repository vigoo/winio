use winio_handle::AsMenuContainer;
use winio_primitive::{Shortcut, StandardMenuItem};

use crate::{
    Image, Result,
    menu::{LeafItem, LeafKind},
    vm_exec,
};

#[derive(Debug)]
pub struct MenuItem {
    inner: LeafItem,
}

impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        vm_exec(|env| {
            Ok(Self {
                inner: LeafItem::new(env, parent.as_menu_container(), LeafKind::Plain)?,
            })
        })
    }

    pub fn is_enabled(&self) -> Result<bool> {
        vm_exec(|env| self.inner.is_enabled(env))
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        vm_exec(|env| self.inner.set_enabled(env, enabled))
    }

    pub fn text(&self) -> Result<String> {
        vm_exec(|env| self.inner.text(env))
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        vm_exec(|env| self.inner.set_text(env, s))
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        vm_exec(|env| self.inner.set_icon(env, icon))
    }

    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        self.inner.shortcut()
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        self.inner.set_shortcut(shortcut)
    }

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        self.inner.set_standard_role(role)
    }

    pub async fn wait_click(&self) {
        self.inner.wait_click().await;
    }
}

winio_handle::impl_as_menu_item!(MenuItem, inner);
