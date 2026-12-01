use std::{cell::RefCell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use winio_handle::{
    AsMenuContainer, AsToolBarItem, AsWindow, BorrowedMenuContainer, BorrowedToolBarItem,
};

use crate::{
    Image, Result,
    menu::MenuHandle,
    registry::{self, MenuKind, StubSignal, ToolBarKind, ToolBarRecord},
};

#[derive(Debug)]
pub(crate) struct ToolBarHandle {
    pub(crate) id: usize,
    pub(crate) record: Rc<RefCell<ToolBarRecord>>,
}

impl ToolBarHandle {
    pub fn new(kind: ToolBarKind, parent: Option<usize>) -> Self {
        Self::new_with_owner(kind, parent, None)
    }

    pub fn new_with_owner(
        kind: ToolBarKind,
        parent: Option<usize>,
        owner_window: Option<usize>,
    ) -> Self {
        let record =
            registry::with_registry_mut(|r| r.register_toolbar(kind, parent, owner_window));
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
        if v && kind == ToolBarKind::RadioButton
            && let Some(parent_id) = parent
        {
            registry::uncheck_adjacent_radio_toolbar_items(parent_id, self.id);
        }
        Ok(())
    }

    pub fn click_signal(&self) -> StubSignal<()> {
        self.record.borrow().on_click.clone()
    }
}

impl Drop for ToolBarHandle {
    fn drop(&mut self) {
        let parent = self.record.try_borrow().ok().and_then(|r| r.parent);
        let weak = Rc::downgrade(&self.record);
        let id = self.id;
        registry::try_with_registry_mut(|r| r.unregister_toolbar(id, parent, &weak));
    }
}

impl AsToolBarItem for ToolBarHandle {
    fn as_tool_bar_item(&self) -> BorrowedToolBarItem<'_> {
        BorrowedToolBarItem::stub(self.id)
    }
}

#[derive(Debug)]
pub struct ToolBar {
    handle: ToolBarHandle,
}

#[inherit_methods(from = "self.handle")]
impl ToolBar {
    pub fn new(parent: impl AsWindow) -> Result<Self> {
        let owner_id = parent.as_window().as_stub();
        Ok(Self {
            handle: ToolBarHandle::new_with_owner(ToolBarKind::ToolBar, None, Some(owner_id)),
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[derive(Debug)]
pub struct ToolBarButton {
    handle: ToolBarHandle,
}

#[inherit_methods(from = "self.handle")]
impl ToolBarButton {
    pub fn new(parent: &ToolBar) -> Result<Self> {
        Ok(Self {
            handle: ToolBarHandle::new(ToolBarKind::Button, Some(parent.handle.id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.handle.click_signal().wait().await
    }
}

winio_handle::impl_as_tool_bar_item!(ToolBarButton, handle);

#[derive(Debug)]
pub struct ToolBarCheckBox {
    handle: ToolBarHandle,
}

#[inherit_methods(from = "self.handle")]
impl ToolBarCheckBox {
    pub fn new(parent: &ToolBar) -> Result<Self> {
        Ok(Self {
            handle: ToolBarHandle::new(ToolBarKind::CheckBox, Some(parent.handle.id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_checked(&self) -> Result<bool>;

    pub fn set_checked(&mut self, v: bool) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.handle.click_signal().wait().await
    }
}

winio_handle::impl_as_tool_bar_item!(ToolBarCheckBox, handle);

#[derive(Debug)]
pub struct ToolBarRadioButton {
    handle: ToolBarHandle,
}

#[inherit_methods(from = "self.handle")]
impl ToolBarRadioButton {
    pub fn new(parent: &ToolBar) -> Result<Self> {
        Ok(Self {
            handle: ToolBarHandle::new(ToolBarKind::RadioButton, Some(parent.handle.id)),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_checked(&self) -> Result<bool>;

    pub fn set_checked(&mut self, v: bool) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.handle.click_signal().wait().await
    }
}

winio_handle::impl_as_tool_bar_item!(ToolBarRadioButton, handle);

#[derive(Debug)]
pub struct ToolBarSeparator {
    handle: ToolBarHandle,
}

impl ToolBarSeparator {
    pub fn new(parent: &ToolBar) -> Result<Self> {
        Ok(Self {
            handle: ToolBarHandle::new(ToolBarKind::Separator, Some(parent.handle.id)),
        })
    }
}

winio_handle::impl_as_tool_bar_item!(ToolBarSeparator, handle);

#[derive(Debug)]
pub struct ToolBarMenuButton {
    handle: ToolBarHandle,
    menu: MenuHandle,
}

#[inherit_methods(from = "self.handle")]
impl ToolBarMenuButton {
    pub fn new(parent: &ToolBar) -> Result<Self> {
        Ok(Self {
            handle: ToolBarHandle::new(ToolBarKind::MenuButton, Some(parent.handle.id)),
            menu: MenuHandle::new(MenuKind::ToolBarMenuButton, None),
        })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

impl AsMenuContainer for ToolBarMenuButton {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        self.menu.as_menu_container()
    }
}

winio_handle::impl_as_tool_bar_item!(ToolBarMenuButton, handle);
