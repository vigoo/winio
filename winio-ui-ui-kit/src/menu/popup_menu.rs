use winio_handle::{AsWidget, AsWindow};
use winio_primitive::Point;

use crate::{Error, Result, menu::MenuNodeRef};

#[derive(Debug)]
pub struct PopupMenu {
    node: MenuNodeRef,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            node: MenuNodeRef::root(),
        })
    }

    pub fn popup_on_window(&self, _window: impl AsWindow, _pos: Point) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn popup_on_widget(&self, _widget: impl AsWidget, _pos: Point) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub async fn wait_dismissed(&self) {
        std::future::pending().await
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, node);
