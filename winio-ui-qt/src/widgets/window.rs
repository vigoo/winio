use std::{fmt::Debug, mem::ManuallyDrop, pin::Pin, rc::Rc};

use cxx::UniquePtr;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{
    GlobalRuntime, Result, StaticCastTo,
    widgets::{QWidgetPointer, impl_static_cast, widget_weak},
};

pub struct Window {
    // Owned via Qt `deleteLater()` in `Drop` (never synchronous `delete`) and
    // guarded by `weak_ref` so dropping inside a Qt event handler or singleShot
    // timer cannot UAF or double-free.
    widget: ManuallyDrop<UniquePtr<ffi::QMainWindow>>,
    content: ManuallyDrop<UniquePtr<ffi::QWidget>>,
    weak_ref: QWidgetPointer,
    on_resize: Rc<Callback<Size>>,
    on_move: Rc<Callback<Point>>,
    on_close: Rc<Callback<()>>,
    on_theme: Rc<Callback<()>>,
    on_dpi: Rc<Callback<()>>,
}

impl Window {
    pub fn new() -> Result<Self> {
        let mut widget = ffi::new_main_window()?;
        let mut content = ffi::new_central_widget(widget.pin_mut())?;
        let weak_ref = unsafe {
            let w: Pin<&mut ffi::QWidget> = widget.pin_mut().static_cast_mut();
            widget_weak(w.get_unchecked_mut())?
        };
        let on_resize = Rc::new(Callback::new());
        let on_move = Rc::new(Callback::new());
        let on_close = Rc::new(Callback::new());
        let on_theme = Rc::new(Callback::new());
        let on_dpi = Rc::new(Callback::new());
        unsafe {
            ffi::central_widget_register_resize_event(
                content.pin_mut(),
                Self::on_resize,
                Rc::as_ptr(&on_resize).cast(),
            )?;
            ffi::main_window_register_move_event(
                widget.pin_mut(),
                Self::on_move,
                Rc::as_ptr(&on_move).cast(),
            )?;
            ffi::main_window_register_close_event(
                widget.pin_mut(),
                Self::on_close,
                Rc::as_ptr(&on_close).cast(),
            )?;
            ffi::main_window_register_theme_event(
                widget.pin_mut(),
                Self::on_theme,
                Rc::as_ptr(&on_theme).cast(),
            )?;
            ffi::main_window_register_dpi_event(
                widget.pin_mut(),
                Self::on_dpi,
                Rc::as_ptr(&on_dpi).cast(),
            )?;
        }
        Ok(Self {
            widget: ManuallyDrop::new(widget),
            content: ManuallyDrop::new(content),
            weak_ref,
            on_resize,
            on_move,
            on_close,
            on_theme,
            on_dpi,
        })
    }

    fn as_ref_qwidget(&self) -> &ffi::QWidget {
        (**self.widget).static_cast()
    }

    fn pin_mut_qwidget(&mut self) -> Pin<&mut ffi::QWidget> {
        self.widget.pin_mut().static_cast_mut()
    }

    fn as_ref_content(&self) -> &ffi::QWidget {
        &self.content
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.as_ref_qwidget().isVisible()?)
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.pin_mut_qwidget().setVisible(v)?;
        Ok(())
    }

    pub fn loc(&self) -> Result<Point> {
        let w = self.as_ref_qwidget();
        Ok(Point::new(w.x()? as _, w.y()? as _))
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.pin_mut_qwidget().move_(p.x as _, p.y as _)?;
        Ok(())
    }

    pub fn size(&self) -> Result<Size> {
        let w = self.as_ref_qwidget();
        Ok(Size::new(w.width()? as _, w.height()? as _))
    }

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.pin_mut_qwidget().resize(s.width as _, s.height as _)?;
        Ok(())
    }

    pub fn client_size(&self) -> Result<Size> {
        let c = self.as_ref_content();
        Ok(Size::new(c.width()? as _, c.height()? as _))
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let s = self.as_ref_qwidget().devicePixelRatioF()?;
        Ok(if s.is_finite() && s > 0.0 { s } else { 1.0 })
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.as_ref_qwidget().windowTitle()?.try_into()?)
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.pin_mut_qwidget()
            .setWindowTitle(&s.as_ref().try_into()?)?;
        Ok(())
    }

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        crate::widgets::widget_grab_png(self.pin_mut_qwidget(), path)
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

    fn on_resize(c: *const u8, width: i32, height: i32) {
        if let Some(c) = Self::retain_rc::<Callback<Size>>(c) {
            c.signal::<GlobalRuntime>(Size::new(width as _, height as _));
        }
    }

    fn on_move(c: *const u8, x: i32, y: i32) {
        if let Some(c) = Self::retain_rc::<Callback<Point>>(c) {
            c.signal::<GlobalRuntime>(Point::new(x as _, y as _));
        }
    }

    fn on_close(c: *const u8) -> bool {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
        true
    }

    fn on_theme(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    fn on_dpi(c: *const u8) {
        if let Some(c) = Self::retain_rc::<Callback<()>>(c) {
            c.signal::<GlobalRuntime>(());
        }
    }

    pub async fn wait_size(&self) {
        self.on_resize.wait().await;
    }

    pub async fn wait_move(&self) {
        self.on_move.wait().await;
    }

    pub async fn wait_close(&self) {
        self.on_close.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        self.on_theme.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.on_dpi.wait().await
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if !self.weak_ref.isNull() {
            let _ = ffi::main_window_destroy(self.widget.pin_mut());
        }
    }
}

impl AsWindow for Window {
    fn as_window(&self) -> BorrowedWindow<'_> {
        unsafe { BorrowedWindow::qt((self.as_ref_qwidget() as *const ffi::QWidget).cast_mut()) }
    }
}

impl AsContainer for Window {
    fn as_container(&self) -> BorrowedContainer<'_> {
        unsafe { BorrowedContainer::qt((self.as_ref_content() as *const ffi::QWidget).cast_mut()) }
    }
}

impl_static_cast!(ffi::QMainWindow, ffi::QWidget);

impl Debug for Window {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Window").finish_non_exhaustive()
    }
}

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/window.hpp");

        type QWidget = crate::widgets::QWidget;
        type QMainWindow;

        fn new_main_window() -> Result<UniquePtr<QMainWindow>>;

        fn new_central_widget(window: Pin<&mut QMainWindow>) -> Result<UniquePtr<QWidget>>;

        unsafe fn central_widget_register_resize_event(
            w: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8, i32, i32),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn main_window_register_move_event(
            w: Pin<&mut QMainWindow>,
            callback: unsafe fn(*const u8, i32, i32),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn main_window_register_close_event(
            w: Pin<&mut QMainWindow>,
            callback: unsafe fn(*const u8) -> bool,
            data: *const u8,
        ) -> Result<()>;
        unsafe fn main_window_register_theme_event(
            w: Pin<&mut QMainWindow>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn main_window_register_dpi_event(
            w: Pin<&mut QMainWindow>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        fn main_window_destroy(w: Pin<&mut QMainWindow>) -> Result<()>;
    }
}
