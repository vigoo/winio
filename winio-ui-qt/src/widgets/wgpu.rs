use std::{os::fd::AsRawFd, pin::Pin, rc::Rc, sync::atomic::AtomicBool};

use compio_log::{error, warn};
use inherit_methods_macro::inherit_methods;
use wgpu::{Texture, TextureFormat, TextureView};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    CursorShape, KeyEvent, Modifiers, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
    Vector, WheelDeltaMode,
};
use winio_wgpu::{DmabufImage, FrameSink, FrameView, MemoryCanvas};

use crate::{
    GlobalRuntime, QtMouseButton, Result, Widget,
    common::QString,
    platform::{KeyCharCallback, key_code},
};

#[derive(Debug)]
pub struct WgpuCanvas {
    on_move: Rc<Callback<MouseMoveEvent>>,
    on_enter: Rc<Callback<()>>,
    on_leave: Rc<Callback<()>>,
    on_press: Rc<Callback<MouseEvent>>,
    on_release: Rc<Callback<MouseEvent>>,
    on_wheel: Rc<Callback<MouseWheelEvent>>,
    on_key_down: Rc<Callback<KeyEvent>>,
    on_key_up: Rc<Callback<KeyEvent>>,
    on_key_char: Rc<KeyCharCallback>,
    on_focus_in: Rc<Callback<()>>,
    on_focus_out: Rc<Callback<()>>,
    on_context_menu: Rc<Callback<Point>>,
    target: Target,
    dmabuf: bool,
    widget: Widget<ffi::QWidget>,
}

impl Drop for WgpuCanvas {
    fn drop(&mut self) {
        if self.widget.is_alive() {
            let _ = ffi::wgpu_canvas_disconnect(self.widget.pin_mut());
        }
    }
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
enum Target {
    Dmabuf(DmabufImage),
    Memory(MemoryCanvas),
}

static DMABUF_UNAVAILABLE: AtomicBool = AtomicBool::new(false);

#[inherit_methods(from = "self.widget")]
impl WgpuCanvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let dmabuf = !DMABUF_UNAVAILABLE.load(std::sync::atomic::Ordering::Relaxed);
        let mut widget = unsafe { ffi::new_wgpu_canvas(parent.as_container().as_qt()) }?;
        widget.pin_mut().setVisible(true)?;
        let on_move = Rc::new(Callback::new());
        let on_enter = Rc::new(Callback::new());
        let on_leave = Rc::new(Callback::new());
        let on_press = Rc::new(Callback::new());
        let on_release = Rc::new(Callback::new());
        let on_wheel = Rc::new(Callback::new());
        let on_key_down = Rc::new(Callback::new());
        let on_key_up = Rc::new(Callback::new());
        let on_key_char = Rc::new(KeyCharCallback::default());
        let on_focus_in = Rc::new(Callback::new());
        let on_focus_out = Rc::new(Callback::new());
        let on_context_menu = Rc::new(Callback::new());
        unsafe {
            ffi::wgpu_canvas_register_move_event(
                widget.pin_mut(),
                Self::on_move,
                Rc::as_ptr(&on_move).cast(),
            )?;
            ffi::wgpu_canvas_register_enter_event(
                widget.pin_mut(),
                Self::on_enter,
                Rc::as_ptr(&on_enter).cast(),
            )?;
            ffi::wgpu_canvas_register_leave_event(
                widget.pin_mut(),
                Self::on_leave,
                Rc::as_ptr(&on_leave).cast(),
            )?;
            ffi::wgpu_canvas_register_press_event(
                widget.pin_mut(),
                Self::on_press,
                Rc::as_ptr(&on_press).cast(),
            )?;
            ffi::wgpu_canvas_register_release_event(
                widget.pin_mut(),
                Self::on_release,
                Rc::as_ptr(&on_release).cast(),
            )?;
            ffi::wgpu_canvas_register_wheel_event(
                widget.pin_mut(),
                Self::on_wheel,
                Rc::as_ptr(&on_wheel).cast(),
            )?;
            ffi::wgpu_canvas_register_key_down_event(
                widget.pin_mut(),
                Self::on_key_down,
                Rc::as_ptr(&on_key_down).cast(),
            )?;
            ffi::wgpu_canvas_register_key_up_event(
                widget.pin_mut(),
                Self::on_key_up,
                Rc::as_ptr(&on_key_up).cast(),
            )?;
            ffi::wgpu_canvas_register_key_char_event(
                widget.pin_mut(),
                Self::on_key_char,
                Rc::as_ptr(&on_key_char).cast(),
            )?;
            ffi::wgpu_canvas_register_focus_in_event(
                widget.pin_mut(),
                Self::on_focus_in,
                Rc::as_ptr(&on_focus_in).cast(),
            )?;
            ffi::wgpu_canvas_register_focus_out_event(
                widget.pin_mut(),
                Self::on_focus_out,
                Rc::as_ptr(&on_focus_out).cast(),
            )?;
            ffi::wgpu_canvas_register_context_menu_event(
                widget.pin_mut(),
                Self::on_context_menu,
                Rc::as_ptr(&on_context_menu).cast(),
            )?;
        }
        Ok(Self {
            on_move,
            on_enter,
            on_leave,
            on_press,
            on_release,
            on_wheel,
            on_key_down,
            on_key_up,
            on_key_char,
            on_focus_in,
            on_focus_out,
            on_context_menu,
            target: Target::Memory(MemoryCanvas::new()),
            dmabuf,
            widget: Widget::new(widget)?,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn acquire(
        &mut self,
        device: &wgpu::Device,
    ) -> Option<(Texture, TextureView, TextureFormat)> {
        let size = self.widget.size().ok()?;
        let ratio = ffi::wgpu_canvas_pixel_ratio(self.widget.as_ref());
        let width = ((size.width * ratio).round() as u32).max(1);
        let height = ((size.height * ratio).round() as u32).max(1);
        let wanted = (width, height);

        if self.dmabuf {
            let recreate = match &self.target {
                Target::Dmabuf(image) => image.size() != wanted,
                Target::Memory(_) => true,
            };
            if recreate {
                // The previous frame may still be on screen; it refers to a
                // texture that is about to be dropped.
                ffi::wgpu_canvas_clear_dmabuf(self.widget.pin_mut());
                match DmabufImage::new(device, wanted) {
                    Ok(image) => self.target = Target::Dmabuf(image),
                    Err(e) => {
                        error!("WGPU canvas: cannot export a DMA-BUF ({e}), falling back");
                        DMABUF_UNAVAILABLE.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.dmabuf = false;
                        self.target = Target::Memory(MemoryCanvas::new());
                    }
                }
            }
        }

        match &mut self.target {
            Target::Dmabuf(image) => Some((
                image.texture().clone(),
                image.view().clone(),
                image.format(),
            )),
            Target::Memory(frame) => frame.acquire(device, wanted),
        }
    }

    pub fn present(&mut self, queue: &wgpu::Queue) -> Result<()> {
        match &mut self.target {
            Target::Dmabuf(image) => {
                // The OpenGL context is created when the widget is first
                // shown, so the frames presented before that cannot be
                // imported yet.
                if !ffi::wgpu_canvas_gl_ready(self.widget.as_ref()) {
                    return Ok(());
                }
                // The widget reads the memory directly, so the rendering must
                // be done before the DMA-BUF is imported.
                image.wait();
                let fd = image.fd();
                let imported = unsafe {
                    ffi::wgpu_canvas_set_dmabuf(
                        self.widget.pin_mut(),
                        fd.as_raw_fd(),
                        image.size().0,
                        image.size().1,
                        image.stride(),
                        image.fourcc(),
                    )
                };
                if !imported {
                    error!("WGPU canvas: cannot import the DMA-BUF, falling back");
                    DMABUF_UNAVAILABLE.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.dmabuf = false;
                    self.target = Target::Memory(MemoryCanvas::new());
                }
            }
            Target::Memory(frame) => {
                frame.present(
                    queue,
                    &mut QtSink {
                        widget: self.widget.pin_mut(),
                    },
                );
            }
        }
        Ok(())
    }

    fn retain_rc<T>(ptr: *const u8) -> Option<Rc<T>> {
        if ptr.is_null() {
            return None;
        }
        let ptr = ptr as *const T;
        unsafe {
            Rc::increment_strong_count(ptr);
            Some(Rc::from_raw(ptr))
        }
    }

    fn on_move(c: *const u8, x: f64, y: f64, mods: u8) {
        if let Some(c) = Self::retain_rc::<Callback<MouseMoveEvent>>(c) {
            c.signal::<GlobalRuntime>(MouseMoveEvent::new(
                Point::new(x, y),
                Modifiers::from_bits_truncate(mods),
            ));
        }
    }

    fn on_enter(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_leave(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_press(c: *const u8, m: QtMouseButton, x: f64, y: f64, mods: u8, click_count: u8) {
        if let Some(c) = Self::retain_rc::<Callback<MouseEvent>>(c) {
            c.signal::<GlobalRuntime>(MouseEvent::new(
                Point::new(x, y),
                m.into(),
                Modifiers::from_bits_truncate(mods),
                click_count,
            ));
        }
    }

    fn on_release(c: *const u8, m: QtMouseButton, x: f64, y: f64, mods: u8, click_count: u8) {
        if let Some(c) = Self::retain_rc::<Callback<MouseEvent>>(c) {
            c.signal::<GlobalRuntime>(MouseEvent::new(
                Point::new(x, y),
                m.into(),
                Modifiers::from_bits_truncate(mods),
                click_count,
            ));
        }
    }

    fn on_wheel(c: *const u8, dx: f64, dy: f64, is_pixels: bool, x: f64, y: f64, mods: u8) {
        if let Some(c) = Self::retain_rc::<Callback<MouseWheelEvent>>(c) {
            let mode = if is_pixels {
                WheelDeltaMode::Pixels
            } else {
                WheelDeltaMode::Lines
            };
            c.signal::<GlobalRuntime>(MouseWheelEvent::new(
                Vector::new(dx, dy),
                mode,
                Point::new(x, y),
                Modifiers::from_bits_truncate(mods),
            ));
        }
    }

    fn on_key_down(c: *const u8, key: i32, mods: u8, is_repeat: bool) {
        if let Some(c) = Self::retain_rc::<Callback<KeyEvent>>(c) {
            c.signal::<GlobalRuntime>(KeyEvent::new(
                key_code(key),
                Modifiers::from_bits_truncate(mods),
                is_repeat,
            ));
        }
    }

    fn on_key_up(c: *const u8, key: i32, mods: u8) {
        if let Some(c) = Self::retain_rc::<Callback<KeyEvent>>(c) {
            c.signal::<GlobalRuntime>(KeyEvent::new(
                key_code(key),
                Modifiers::from_bits_truncate(mods),
                false,
            ));
        }
    }

    fn on_key_char(c: *const u8, text: &QString) {
        if let Some(c) = Self::retain_rc::<KeyCharCallback>(c) {
            c.signal(text)
        }
    }

    fn on_focus_in(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_focus_out(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_context_menu(c: *const u8, x: f64, y: f64) {
        if let Some(c) = Self::retain_rc::<Callback<Point>>(c) {
            c.signal::<GlobalRuntime>(Point::new(x, y));
        }
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.on_press.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.on_release.wait().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.on_move.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.on_enter.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.on_leave.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.on_wheel.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.on_key_down.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.on_key_up.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.on_key_char.wait().await
    }

    pub async fn wait_focus_in(&self) {
        self.on_focus_in.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.on_focus_out.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.on_context_menu.wait().await
    }
}

/// Hands the frames to the widget, which paints them without copying.
struct QtSink<'a> {
    widget: Pin<&'a mut ffi::QWidget>,
}

impl FrameSink for QtSink<'_> {
    fn release(&mut self) {
        ffi::wgpu_canvas_clear_image(self.widget.as_mut());
    }

    fn set(&mut self, view: FrameView<'_>) {
        unsafe {
            ffi::wgpu_canvas_set_image(
                self.widget.as_mut(),
                view.pixels.as_ptr(),
                view.size.0,
                view.size.1,
                view.stride,
            );
        }
    }
}

impl WgpuCanvas {
    pub fn bind(&mut self, _instance: &wgpu::Instance, _adapter: &wgpu::Adapter) {}

    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        None
    }

    pub fn set_present_mode(&mut self, mode: wgpu::PresentMode) {
        if mode != wgpu::PresentMode::AutoVsync {
            warn!("WGPU canvas: present mode is controlled by the toolkit, ignoring {mode:?}");
        }
    }
}

winio_handle::impl_as_widget!(WgpuCanvas, widget);

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/wgpu.hpp");

        type QWidget = crate::QWidget;
        type QtMouseButton = crate::QtMouseButton;
        type QString = crate::common::QString;

        unsafe fn new_wgpu_canvas(parent: *mut QWidget) -> Result<UniquePtr<QWidget>>;
        fn wgpu_canvas_pixel_ratio(w: &QWidget) -> f64;
        unsafe fn wgpu_canvas_set_image(
            w: Pin<&mut QWidget>,
            data: *const u8,
            width: u32,
            height: u32,
            stride: u32,
        );
        fn wgpu_canvas_clear_image(w: Pin<&mut QWidget>);
        fn wgpu_canvas_clear_dmabuf(w: Pin<&mut QWidget>);
        fn wgpu_canvas_gl_ready(w: &QWidget) -> bool;
        unsafe fn wgpu_canvas_set_dmabuf(
            w: Pin<&mut QWidget>,
            fd: i32,
            width: u32,
            height: u32,
            stride: u32,
            fourcc: u32,
        ) -> bool;

        unsafe fn wgpu_canvas_register_move_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_enter_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_leave_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_press_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, QtMouseButton, f64, f64, u8, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_release_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, QtMouseButton, f64, f64, u8, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_wheel_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64, bool, f64, f64, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_key_down_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, i32, u8, bool),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_key_up_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, i32, u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_key_char_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, &QString),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_focus_in_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_focus_out_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn wgpu_canvas_register_context_menu_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, f64, f64),
            data: *const u8,
        ) -> Result<()>;
        fn wgpu_canvas_disconnect(w: Pin<&mut QWidget>) -> Result<()>;
    }
}
