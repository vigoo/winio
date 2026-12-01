use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{
    CursorShape, KeyEvent, Measurement, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
};

use crate::{Result, Widget, not_impl};

#[derive(Debug)]
pub struct WgpuCanvas {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl WgpuCanvas {
    pub fn new(_parent: impl AsContainer) -> Result<Self> {
        not_impl()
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

    pub fn set_cursor(&mut self, _cursor: CursorShape) -> Result<()> {
        not_impl()
    }

    pub fn set_mouse_capture(&mut self, _capture: bool) -> Result<()> {
        not_impl()
    }

    pub fn focus(&mut self) -> Result<()> {
        not_impl()
    }

    pub fn is_focused(&self) -> Result<bool> {
        not_impl()
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        not_impl()
    }

    pub async fn wait_mouse_enter(&self) {
        not_impl()
    }

    pub async fn wait_mouse_leave(&self) {
        not_impl()
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        not_impl()
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        not_impl()
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        not_impl()
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        not_impl()
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        not_impl()
    }

    pub async fn wait_key_char(&self) -> char {
        not_impl()
    }

    pub async fn wait_focus_in(&self) {
        not_impl()
    }

    pub async fn wait_focus_out(&self) {
        not_impl()
    }

    pub async fn wait_context_menu(&self) -> Point {
        not_impl()
    }

    pub fn bind(&self, _instance: &wgpu::Instance, _adapter: &wgpu::Adapter) {
        not_impl()
    }

    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        not_impl()
    }

    pub fn set_present_mode(&mut self, _mode: wgpu::PresentMode) {
        not_impl()
    }

    pub fn acquire(
        &self,
        _device: &wgpu::Device,
    ) -> Option<(wgpu::Texture, wgpu::TextureView, wgpu::TextureFormat)> {
        not_impl()
    }

    pub fn present(&self, _queue: &wgpu::Queue) -> Result<()> {
        not_impl()
    }
}

winio_handle::impl_as_widget!(WgpuCanvas, handle);
