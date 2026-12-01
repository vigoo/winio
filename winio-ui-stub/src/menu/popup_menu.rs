use winio_handle::{AsWidget, AsWindow};
use winio_primitive::Point;

use crate::{Result, menu::MenuHandle, registry::MenuKind};

#[derive(Debug)]
pub struct PopupMenu {
    handle: MenuHandle,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            handle: MenuHandle::new(MenuKind::PopupMenu, None),
        })
    }

    pub fn popup_on_window(&self, _window: impl AsWindow, pos: Point) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        rec.is_shown = true;
        rec.popup_pos = Some(pos);
        Ok(())
    }

    pub fn popup_on_widget(&self, _widget: impl AsWidget, pos: Point) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        rec.is_shown = true;
        rec.popup_pos = Some(pos);
        Ok(())
    }

    pub async fn wait_dismissed(&self) {
        self.handle.dismissed_signal().wait().await
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, handle);
