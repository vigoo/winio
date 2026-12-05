use inherit_methods_macro::inherit_methods;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{
    Result, Widget,
    registry::{self, DialogState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Dialog {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        sheet: bool,
    ) -> Result<Self> {
        let state = DialogState {
            owner: owner.map(|w| w.as_stub()),
            modal,
            resizable,
            sheet,
            ..Default::default()
        };
        let handle = Widget::new(WidgetKind::Dialog, None, false, WidgetExtra::Dialog(state));
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn client_size(&self) -> Result<Size> {
        self.handle.size()
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let override_sf = self.handle.record.borrow().scale_factor_override;
        Ok(override_sf.unwrap_or_else(|| registry::with_registry(|r| r.scale_factor)))
    }

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn grab_png(&mut self, _path: &std::path::Path) -> Result<bool> {
        Ok(false)
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Dialog(d) = &mut rec.extra else {
            unreachable!();
        };
        d.default_button = button.map(|b| b.as_stub());
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        let (owner_id, my_size) = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            (d.owner, rec.size)
        };
        let target_rect = if let Some(owner_id) = owner_id
            && let Some(owner_rc) = registry::with_registry(|r| r.get_widget(owner_id))
        {
            let owner = owner_rc.borrow();
            Some(winio_primitive::Rect::new(owner.loc, owner.size))
        } else {
            registry::with_registry(|r| r.monitors.first().map(|m| m.client_scaled()))
        };
        if let Some(rect) = target_rect {
            let x = rect.origin.x + (rect.size.width - my_size.width) * 0.5;
            let y = rect.origin.y + (rect.size.height - my_size.height) * 0.5;
            self.handle.set_loc(Point::new(x, y))?;
        }
        Ok(())
    }

    pub async fn wait_size(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_size.clone()
        };
        sig.wait().await
    }

    pub async fn wait_move(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_move.clone()
        };
        sig.wait().await
    }

    pub async fn wait_close(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_close.clone()
        };
        sig.wait().await
    }

    pub async fn wait_accept(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_accept.clone()
        };
        sig.wait().await
    }

    pub async fn wait_cancel(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_cancel.clone()
        };
        sig.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_theme_changed.clone()
        };
        sig.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Dialog(d) = &rec.extra else {
                unreachable!();
            };
            d.on_scale_factor_changed.clone()
        };
        sig.wait().await
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        self.handle.as_window()
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        self.handle.as_container()
    }
}
