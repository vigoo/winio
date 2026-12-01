use winio_handle::{AsWidget, AsWindow};
use winio_primitive::Point;

use crate::{Result, menu::MenuHandle, not_impl};

#[derive(Debug)]
pub struct PopupMenu {
    handle: MenuHandle,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        not_impl()
    }

    pub fn popup_on_window(&self, _window: impl AsWindow, _pos: Point) -> Result<()> {
        not_impl()
    }

    pub fn popup_on_widget(&self, _widget: impl AsWidget, _pos: Point) -> Result<()> {
        not_impl()
    }

    pub async fn wait_dismissed(&self) {
        not_impl()
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, handle);
