use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{ListBoxItem, Measurement, Point, Size};

use crate::{
    Error, Result, Widget,
    registry::{ListBoxState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct ListBox {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::ListBox,
            Some(parent_id),
            true,
            WidgetExtra::ListBox(ListBoxState::default()),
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

    pub fn is_multiple(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ListBox(lb) = &rec.extra else {
            unreachable!();
        };
        Ok(lb.multiple)
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        lb.multiple = v;
        if !v {
            let mut seen = false;
            for sel in &mut lb.selected {
                if *sel {
                    if seen {
                        *sel = false;
                    } else {
                        seen = true;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ListBox(lb) = &rec.extra else {
            unreachable!();
        };
        Ok(lb.selected.get(i).copied().unwrap_or(false))
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        if i >= lb.selected.len() {
            return Err(Error::InvalidHandle);
        }
        if v && lb
            .rich
            .get(i)
            .and_then(|r| r.as_ref())
            .is_some_and(|r| !r.is_selectable())
        {
            return Ok(());
        }
        if v && !lb.multiple {
            lb.selected.fill(false);
        }
        lb.selected[i] = v;
        Ok(())
    }

    pub fn len(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ListBox(lb) = &rec.extra else {
            unreachable!();
        };
        Ok(lb.items.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        lb.items.clear();
        lb.rich.clear();
        lb.selected.clear();
        Ok(())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ListBox(lb) = &rec.extra else {
            unreachable!();
        };
        lb.items.get(i).cloned().ok_or(Error::InvalidHandle)
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        let slot = lb.items.get_mut(i).ok_or(Error::InvalidHandle)?;
        *slot = s.as_ref().to_string();
        if let Some(r) = lb.rich.get_mut(i) {
            *r = None;
        }
        Ok(())
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        let idx = i.min(lb.items.len());
        lb.items.insert(idx, s.as_ref().to_string());
        lb.rich.insert(idx, None);
        lb.selected.insert(idx, false);
        Ok(())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        let idx = i.min(lb.items.len());
        lb.items.insert(idx, item.text.clone());
        lb.rich.insert(idx, Some(item.clone()));
        lb.selected.insert(idx, false);
        Ok(())
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        let slot = lb.items.get_mut(i).ok_or(Error::InvalidHandle)?;
        *slot = item.text.clone();
        if let Some(r) = lb.rich.get_mut(i) {
            *r = Some(item.clone());
        }
        if !item.is_selectable()
            && let Some(sel) = lb.selected.get_mut(i)
        {
            *sel = false;
        }
        Ok(())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ListBox(lb) = &mut rec.extra else {
            unreachable!();
        };
        if i >= lb.items.len() {
            return Err(Error::InvalidHandle);
        }
        lb.items.remove(i);
        lb.rich.remove(i);
        lb.selected.remove(i);
        Ok(())
    }

    pub async fn wait_select(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::ListBox(lb) = &rec.extra else {
                unreachable!();
            };
            lb.on_select.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(ListBox, handle);
