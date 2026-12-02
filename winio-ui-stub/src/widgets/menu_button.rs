use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Image, Result, Widget,
    menu::MenuHandle,
    registry::{MenuKind, StubSignal, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct MenuButton {
    widget: Widget,
    menu: MenuHandle,
}

#[inherit_methods(from = "self.widget")]
impl MenuButton {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let widget = Widget::new(
            WidgetKind::MenuButton,
            Some(parent_id),
            true,
            WidgetExtra::Button {
                checked: false,
                has_icon: false,
                style: winio_primitive::ButtonStyle::Standard,
                on_click: StubSignal::new(),
            },
        );
        let menu = MenuHandle::new(MenuKind::MenuButton, None);
        Ok(Self { widget, menu })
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
        let mut rec = self.widget.record.borrow_mut();
        let WidgetExtra::Button { has_icon, .. } = &mut rec.extra else {
            unreachable!();
        };
        *has_icon = icon.is_some();
        Ok(())
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

winio_handle::impl_as_widget!(MenuButton, widget);
winio_handle::impl_as_menu_container!(MenuButton, menu);
