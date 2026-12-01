use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Point, Size};

use crate::{
    Data, Result, Widget,
    registry::{DropAreaState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct DropArea {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl DropArea {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::DropArea,
            Some(parent_id),
            true,
            WidgetExtra::DropArea(DropAreaState::default()),
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub async fn wait_drop(&self) -> Data {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::DropArea(d) = &rec.extra else {
                unreachable!();
            };
            d.on_drop.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(DropArea, handle);
winio_handle::impl_as_container!(DropArea, handle);
