use winio_handle::AsMenuContainer;

use crate::{Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct SeparatorMenuItem {
    handle: MenuHandle,
}

impl SeparatorMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent_id = parent.as_menu_container().as_stub();
        Ok(Self {
            handle: MenuHandle::new(MenuKind::SeparatorMenuItem, Some(parent_id)),
        })
    }
}

winio_handle::impl_as_menu_item!(SeparatorMenuItem, handle);
