use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{HAlign, Measurement, Point, Size};

use crate::{
    Result, Widget,
    registry::{EditState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Edit {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Edit {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Edit,
            Some(parent_id),
            true,
            WidgetExtra::Edit(EditState::default()),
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

    pub fn hint(&self) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Edit(e) = &rec.extra else {
            unreachable!();
        };
        Ok(e.hint.clone())
    }

    pub fn set_hint(&mut self, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Edit(e) = &mut rec.extra else {
            unreachable!();
        };
        e.hint = s.as_ref().to_string();
        Ok(())
    }

    pub fn is_password(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Edit(e) = &rec.extra else {
            unreachable!();
        };
        Ok(e.password)
    }

    pub fn set_password(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Edit(e) = &mut rec.extra else {
            unreachable!();
        };
        e.password = v;
        if v {
            e.readonly = false;
        }
        Ok(())
    }

    pub fn halign(&self) -> Result<HAlign> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Edit(e) = &rec.extra else {
            unreachable!();
        };
        Ok(e.halign)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Edit(e) = &mut rec.extra else {
            unreachable!();
        };
        e.halign = align;
        Ok(())
    }

    pub fn is_readonly(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Edit(e) = &rec.extra else {
            unreachable!();
        };
        Ok(e.readonly)
    }

    pub fn set_readonly(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Edit(e) = &mut rec.extra else {
            unreachable!();
        };
        if !e.password {
            e.readonly = v;
        }
        Ok(())
    }

    pub async fn wait_change(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Edit(e) = &rec.extra else {
                unreachable!();
            };
            e.on_change.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(Edit, handle);
