use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{
    CursorShape, KeyEvent, Measurement, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
};

use crate::{
    Result, Widget,
    registry::{self, WgpuState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct WgpuCanvas {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl WgpuCanvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::WgpuCanvas,
            Some(parent_id),
            true,
            WidgetExtra::WgpuCanvas(Box::default(), WgpuState::default()),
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

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WgpuCanvas(c, _) = &mut rec.extra else {
            unreachable!();
        };
        c.cursor = cursor;
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WgpuCanvas(c, _) = &mut rec.extra else {
            unreachable!();
        };
        c.mouse_captured = capture;
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        registry::set_focus(Some(self.handle.id));
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.handle.record.borrow().focused)
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_move.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_enter.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_leave.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_down.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_up.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_wheel.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_key_down.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_key_up.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_key_char.clone()
        };
        sig.wait().await
    }

    pub async fn wait_focus_in(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_focus_in.clone()
        };
        sig.wait().await
    }

    pub async fn wait_focus_out(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_focus_out.clone()
        };
        sig.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WgpuCanvas(c, _) = &rec.extra else {
                unreachable!();
            };
            c.on_context_menu.clone()
        };
        sig.wait().await
    }

    pub fn bind(&self, _instance: &wgpu::Instance, _adapter: &wgpu::Adapter) {
        let _ = (_instance, _adapter);
    }

    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WgpuCanvas(_, w) = &rec.extra else {
            unreachable!();
        };
        w.present_mode
    }

    pub fn set_present_mode(&mut self, mode: wgpu::PresentMode) {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WgpuCanvas(_, w) = &mut rec.extra else {
            unreachable!();
        };
        w.present_mode = Some(mode);
    }

    pub fn acquire(
        &self,
        _device: &wgpu::Device,
    ) -> Option<(wgpu::Texture, wgpu::TextureView, wgpu::TextureFormat)> {
        None
    }

    pub fn present(&self, _queue: &wgpu::Queue) -> Result<()> {
        Ok(())
    }
}

winio_handle::impl_as_widget!(WgpuCanvas, handle);
