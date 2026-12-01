use std::ptr::NonNull;

use inherit_methods_macro::inherit_methods;
use objc2::rc::Retained;
use wgpu::{
    Adapter, Instance, Queue, Texture, TextureFormat, TextureView,
    rwh::{AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle, RawWindowHandle},
};
use winio_handle::{AsContainer, AsWidget};
use winio_primitive::{
    CursorShape, KeyEvent, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
};
use winio_wgpu::SurfaceCanvas;

use crate::{CanvasImpl, Result};

#[derive(Debug)]
pub struct WgpuCanvas {
    surface: SurfaceCanvas,
    handle: CanvasImpl,
}

#[inherit_methods(from = "self.handle")]
impl WgpuCanvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = CanvasImpl::new(parent)?;
        Ok(Self {
            surface: SurfaceCanvas::new(),
            handle,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.handle.wait_mouse_down().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.handle.wait_mouse_up().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.handle.wait_mouse_move().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.handle.wait_mouse_enter().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.handle.wait_mouse_leave().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.handle.wait_mouse_wheel().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.handle.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.handle.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.handle.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.handle.wait_focus_in().await
    }

    pub async fn wait_focus_out(&self) {
        self.handle.wait_focus_out().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.handle.wait_context_menu().await
    }

    pub fn acquire(
        &mut self,
        device: &wgpu::Device,
    ) -> Option<(Texture, TextureView, TextureFormat)> {
        let size = self.handle.size().ok()?;
        let scale = self.handle.scale_factor();
        let width = (size.width * scale).max(1.0) as u32;
        let height = (size.height * scale).max(1.0) as u32;
        let window = RawWindowHandle::AppKit(AppKitWindowHandle::new(NonNull::new(
            Retained::as_ptr(self.handle.as_widget().as_app_kit())
                .cast_mut()
                .cast(),
        )?));
        let display = RawDisplayHandle::AppKit(AppKitDisplayHandle::new());
        // SAFETY: `surface` is declared before `handle`, so it is dropped
        // before the view that the native handle belongs to.
        unsafe {
            self.surface
                .acquire(device, window, display, (width, height))
        }
    }

    pub fn bind(&mut self, instance: &Instance, adapter: &Adapter) {
        self.surface.bind(instance, adapter);
    }

    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        Some(self.surface.present_mode())
    }

    pub fn set_present_mode(&mut self, mode: wgpu::PresentMode) {
        self.surface.set_present_mode(mode);
    }

    pub fn present(&mut self, queue: &Queue) -> Result<()> {
        self.surface.present(queue);
        Ok(())
    }
}

winio_handle::impl_as_widget!(WgpuCanvas, handle);
