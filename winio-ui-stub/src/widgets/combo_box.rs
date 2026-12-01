use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Error, Result, Widget,
    registry::{ComboBoxState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct ComboBox {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ComboBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::ComboBox,
            Some(parent_id),
            true,
            WidgetExtra::ComboBox(ComboBoxState::default()),
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn selection(&self) -> Result<Option<usize>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ComboBox(cb) = &rec.extra else {
            unreachable!();
        };
        Ok(cb.selection)
    }

    pub fn set_selection(&mut self, i: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let selected_text = {
            let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
                unreachable!();
            };
            if i < cb.items.len() {
                cb.selection = Some(i);
                Some(cb.items[i].clone())
            } else {
                cb.selection = None;
                None
            }
        };
        if let Some(t) = selected_text {
            rec.text = t;
        }
        Ok(())
    }

    pub fn is_editable(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ComboBox(cb) = &rec.extra else {
            unreachable!();
        };
        Ok(cb.editable)
    }

    pub fn set_editable(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
            unreachable!();
        };
        cb.editable = v;
        Ok(())
    }

    pub fn len(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ComboBox(cb) = &rec.extra else {
            unreachable!();
        };
        Ok(cb.items.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
            unreachable!();
        };
        cb.items.clear();
        cb.selection = None;
        Ok(())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ComboBox(cb) = &rec.extra else {
            unreachable!();
        };
        cb.items.get(i).cloned().ok_or(Error::InvalidHandle)
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
            unreachable!();
        };
        let slot = cb.items.get_mut(i).ok_or(Error::InvalidHandle)?;
        *slot = s.as_ref().to_string();
        if cb.selection == Some(i) {
            let t = slot.clone();
            rec.text = t;
        }
        Ok(())
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
            unreachable!();
        };
        let idx = i.min(cb.items.len());
        cb.items.insert(idx, s.as_ref().to_string());
        if let Some(sel) = cb.selection
            && idx <= sel
        {
            cb.selection = Some(sel + 1);
        }
        Ok(())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ComboBox(cb) = &mut rec.extra else {
            unreachable!();
        };
        if i >= cb.items.len() {
            return Err(Error::InvalidHandle);
        }
        cb.items.remove(i);
        if let Some(sel) = cb.selection {
            if sel == i {
                cb.selection = None;
            } else if i < sel {
                cb.selection = Some(sel - 1);
            }
        }
        Ok(())
    }

    pub async fn wait_change(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::ComboBox(cb) = &rec.extra else {
                unreachable!();
            };
            cb.on_change.clone()
        };
        sig.wait().await
    }

    pub async fn wait_select(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::ComboBox(cb) = &rec.extra else {
                unreachable!();
            };
            cb.on_select.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(ComboBox, handle);
