use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Font, Measurement, Point, Size};

use crate::{
    Result, Widget,
    registry::{LinkLabelState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct LinkLabel {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl LinkLabel {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::LinkLabel,
            Some(parent_id),
            true,
            WidgetExtra::LinkLabel(LinkLabelState::default()),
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

    pub fn uri(&self) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::LinkLabel(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.uri.clone())
    }

    pub fn set_uri(&mut self, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::LinkLabel(l) = &mut rec.extra else {
            unreachable!();
        };
        l.uri = s.as_ref().to_string();
        Ok(())
    }

    pub fn font(&self) -> Result<Font> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::LinkLabel(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.font.clone())
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::LinkLabel(l) = &mut rec.extra else {
            unreachable!();
        };
        l.font = font;
        Ok(())
    }

    pub async fn wait_click(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::LinkLabel(l) = &rec.extra else {
                unreachable!();
            };
            l.on_click.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(LinkLabel, handle);
