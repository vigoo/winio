use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Point, Size};

use crate::{
    Result, Widget,
    registry::{self, TabViewState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct TabView {
    pub(crate) handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TabView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::TabView,
            Some(parent_id),
            true,
            WidgetExtra::TabView(TabViewState::default()),
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.handle.set_size(v)?;
        let child_ids = self.handle.record.borrow().children.clone();
        for cid in child_ids {
            if let Some(child_rc) = registry::with_registry(|r| r.get_widget(cid))
                && let Ok(mut child) = child_rc.try_borrow_mut()
            {
                child.size = v;
            }
        }
        Ok(())
    }

    pub fn selection(&self) -> Result<Option<usize>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::TabView(tv) = &rec.extra else {
            unreachable!();
        };
        Ok(tv.selection)
    }

    pub fn set_selection(&mut self, i: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let len = rec.children.len();
        let WidgetExtra::TabView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.selection = if i < len { Some(i) } else { None };
        Ok(())
    }

    pub async fn wait_select(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TabView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_select.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(TabView, handle);

#[derive(Debug)]
pub struct TabViewItem {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TabViewItem {
    pub fn new(parent: &TabView) -> Result<Self> {
        let parent_size = parent.size()?;
        let handle = Widget::new(
            WidgetKind::TabViewItem,
            Some(parent.handle.id),
            true,
            WidgetExtra::None,
        );
        handle.record.borrow_mut().size = parent_size;
        {
            let mut p = parent.handle.record.borrow_mut();
            let WidgetExtra::TabView(tv) = &mut p.extra else {
                unreachable!();
            };
            if tv.selection.is_none() {
                tv.selection = Some(0);
            }
        }
        Ok(Self { handle })
    }

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn size(&self) -> Result<Size>;
}

winio_handle::impl_as_container!(TabViewItem, handle);
