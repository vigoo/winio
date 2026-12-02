use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Point, Size};
#[cfg(target_os = "macos")]
pub use winio_ui_apple_common::Vibrancy;
#[cfg(windows)]
pub use winio_ui_windows_common::Backdrop;

use crate::{
    Result, Widget,
    registry::{self, WidgetExtra, WidgetKind, WindowState},
};

#[derive(Debug)]
pub struct Window {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Window {
    pub fn new() -> Result<Self> {
        let handle = Widget::new(
            WidgetKind::Window,
            None,
            false,
            WidgetExtra::Window(WindowState::default()),
        );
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

    #[cfg(windows)]
    pub fn set_icon_by_id(&mut self, _id: u16) -> Result<()> {
        Ok(())
    }

    #[cfg(windows)]
    pub fn backdrop(&self) -> Result<Backdrop> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Window(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.backdrop)
    }

    #[cfg(windows)]
    pub fn set_backdrop(&mut self, backdrop: Backdrop) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Window(w) = &mut rec.extra else {
            unreachable!();
        };
        w.backdrop = backdrop;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn vibrancy(&self) -> Result<Option<Vibrancy>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Window(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.vibrancy)
    }

    #[cfg(target_os = "macos")]
    pub fn set_vibrancy(&mut self, v: Option<Vibrancy>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Window(w) = &mut rec.extra else {
            unreachable!();
        };
        w.vibrancy = v;
        Ok(())
    }

    pub async fn wait_size(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Window(w) = &rec.extra else {
                unreachable!();
            };
            w.on_size.clone()
        };
        sig.wait().await
    }

    pub async fn wait_move(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Window(w) = &rec.extra else {
                unreachable!();
            };
            w.on_move.clone()
        };
        sig.wait().await
    }

    pub async fn wait_close(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Window(w) = &rec.extra else {
                unreachable!();
            };
            w.on_close.clone()
        };
        sig.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Window(w) = &rec.extra else {
                unreachable!();
            };
            w.on_theme_changed.clone()
        };
        sig.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Window(w) = &rec.extra else {
                unreachable!();
            };
            w.on_scale_factor_changed.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_window!(Window, handle);
winio_handle::impl_as_container!(Window, handle);

#[derive(Debug)]
pub struct View {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl View {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(WidgetKind::View, Some(parent_id), true, WidgetExtra::None);
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;
}

winio_handle::impl_as_container!(View, handle);
winio_handle::impl_as_widget!(View, handle);
