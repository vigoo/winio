use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Image, Result, Widget,
    registry::{WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Picture {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Picture {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Picture,
            Some(parent_id),
            true,
            WidgetExtra::Picture { image: None },
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_image(&mut self, image: Option<&Image>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Picture { image: slot } = &mut rec.extra else {
            unreachable!();
        };
        *slot = image.cloned();
        Ok(())
    }
}

winio_handle::impl_as_widget!(Picture, handle);
