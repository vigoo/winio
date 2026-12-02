use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Image, Result, Widget,
    registry::{StubSignal, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct ToggleButton {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ToggleButton {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::ToggleButton,
            Some(parent_id),
            true,
            WidgetExtra::Button {
                checked: false,
                has_icon: false,
                style: winio_primitive::ButtonStyle::Standard,
                on_click: StubSignal::new(),
            },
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

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Button { has_icon, .. } = &mut rec.extra else {
            unreachable!();
        };
        *has_icon = icon.is_some();
        Ok(())
    }

    pub fn set_style(&mut self, style: winio_primitive::ButtonStyle) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Button { style: s, .. } = &mut rec.extra else {
            unreachable!();
        };
        *s = style;
        Ok(())
    }

    pub fn is_checked(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Button { checked, .. } = &rec.extra else {
            unreachable!();
        };
        Ok(*checked)
    }

    pub fn set_checked(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Button { checked, .. } = &mut rec.extra else {
            unreachable!();
        };
        *checked = v;
        Ok(())
    }

    pub async fn wait_click(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Button { on_click, .. } = &rec.extra else {
                unreachable!();
            };
            on_click.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(ToggleButton, handle);
