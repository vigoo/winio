use std::{cell::RefCell, rc::Rc};

use winio_handle::{AsMenuContainer, AsMenuItem, BorrowedMenuContainer, BorrowedMenuItem};
use winio_primitive::{Shortcut, StandardMenuItem};

use crate::{
    Image, Result,
    registry::{self, MenuKind, MenuRecord, StubSignal},
};

mod bar;
pub use bar::*;

mod bar_item;
pub use bar_item::*;

mod item;
pub use item::*;

mod popup;
pub use popup::*;

mod popup_menu;
pub use popup_menu::*;

mod check;
pub use check::*;

mod radio;
pub use radio::*;

mod separator;
pub use separator::*;

#[derive(Debug)]
pub(crate) struct MenuHandle {
    pub(crate) id: usize,
    pub(crate) record: Rc<RefCell<MenuRecord>>,
}

impl MenuHandle {
    pub fn new(kind: MenuKind, parent: Option<usize>) -> Self {
        Self::new_with_owner(kind, parent, None)
    }

    pub fn new_with_owner(
        kind: MenuKind,
        parent: Option<usize>,
        owner_window: Option<usize>,
    ) -> Self {
        let record = registry::with_registry_mut(|r| r.register_menu(kind, parent, owner_window));
        let id = record.borrow().id;
        Self { id, record }
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.record.borrow().visible)
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.record.borrow_mut().visible = v;
        Ok(())
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.record.borrow().enabled)
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.record.borrow_mut().enabled = v;
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.record.borrow().text.clone())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.record.borrow_mut().text = s.as_ref().to_string();
        Ok(())
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        self.record.borrow_mut().has_icon = icon.is_some();
        Ok(())
    }

    pub fn is_checked(&self) -> Result<bool> {
        Ok(self.record.borrow().checked)
    }

    pub fn set_checked(&mut self, v: bool) -> Result<()> {
        let (kind, parent) = {
            let mut rec = self.record.borrow_mut();
            rec.checked = v;
            (rec.kind, rec.parent)
        };
        if v && kind == MenuKind::RadioMenuItem
            && let Some(parent_id) = parent
        {
            registry::uncheck_adjacent_radio_menu_items(parent_id, self.id);
        }
        Ok(())
    }

    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        Ok(self.record.borrow().shortcut)
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        self.record.borrow_mut().shortcut = shortcut;
        Ok(())
    }

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        self.record.borrow_mut().standard_role = Some(role);
        Ok(())
    }

    pub fn click_signal(&self) -> StubSignal<()> {
        self.record.borrow().on_click.clone()
    }

    pub fn dismissed_signal(&self) -> StubSignal<()> {
        self.record.borrow().on_dismissed.clone()
    }
}

impl Drop for MenuHandle {
    fn drop(&mut self) {
        let parent = self.record.try_borrow().ok().and_then(|r| r.parent);
        let weak = Rc::downgrade(&self.record);
        let id = self.id;
        registry::try_with_registry_mut(|r| r.unregister_menu(id, parent, &weak));
    }
}

impl AsMenuContainer for MenuHandle {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        BorrowedMenuContainer::stub(self.id)
    }
}

impl AsMenuItem for MenuHandle {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        BorrowedMenuItem::stub(self.id)
    }
}
