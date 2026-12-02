use std::{fmt::Debug, mem::ManuallyDrop, pin::Pin, ptr::null_mut, rc::Rc};

use cxx::UniquePtr;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{
    GlobalRuntime, Result, StaticCastTo,
    widgets::{QWidgetPointer, impl_static_cast, widget_weak},
};

pub struct Dialog {
    // Owned via Qt `deleteLater()` in `Drop` (never synchronous `delete`) and
    // guarded by `weak_ref` so dropping inside a Qt event handler or after the
    // owner window cannot UAF or double-free.
    widget: ManuallyDrop<UniquePtr<ffi::QDialog>>,
    weak_ref: QWidgetPointer,
    on_resize: Rc<Callback<Size>>,
    on_move: Rc<Callback<Point>>,
    on_close: Rc<Callback<()>>,
    on_accept: Rc<Callback<()>>,
    on_cancel: Rc<Callback<()>>,
    on_theme: Rc<Callback<()>>,
    on_dpi: Rc<Callback<()>>,
}

impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        let owner_ptr = owner
            .map(|w| w.as_qt::<ffi::QWidget>())
            .unwrap_or(null_mut());
        let mut widget = unsafe { ffi::new_dialog(owner_ptr, modal, resizable)? };
        let weak_ref = unsafe {
            let w: std::pin::Pin<&mut ffi::QWidget> = widget.pin_mut().static_cast_mut();
            widget_weak(w.get_unchecked_mut())?
        };
        let on_resize = Rc::new(Callback::new());
        let on_move = Rc::new(Callback::new());
        let on_close = Rc::new(Callback::new());
        let on_accept = Rc::new(Callback::new());
        let on_cancel = Rc::new(Callback::new());
        let on_theme = Rc::new(Callback::new());
        let on_dpi = Rc::new(Callback::new());
        unsafe {
            ffi::dialog_register_resize_event(
                widget.pin_mut(),
                Self::on_resize,
                Rc::as_ptr(&on_resize).cast(),
            )?;
            ffi::dialog_register_move_event(
                widget.pin_mut(),
                Self::on_move,
                Rc::as_ptr(&on_move).cast(),
            )?;
            ffi::dialog_register_close_event(
                widget.pin_mut(),
                Self::on_close,
                Rc::as_ptr(&on_close).cast(),
            )?;
            ffi::dialog_register_accept_event(
                widget.pin_mut(),
                Self::on_accept,
                Rc::as_ptr(&on_accept).cast(),
            )?;
            ffi::dialog_register_cancel_event(
                widget.pin_mut(),
                Self::on_cancel,
                Rc::as_ptr(&on_cancel).cast(),
            )?;
            ffi::dialog_register_theme_event(
                widget.pin_mut(),
                Self::on_theme,
                Rc::as_ptr(&on_theme).cast(),
            )?;
            ffi::dialog_register_dpi_event(
                widget.pin_mut(),
                Self::on_dpi,
                Rc::as_ptr(&on_dpi).cast(),
            )?;
        }
        Ok(Self {
            widget: ManuallyDrop::new(widget),
            weak_ref,
            on_resize,
            on_move,
            on_close,
            on_accept,
            on_cancel,
            on_theme,
            on_dpi,
        })
    }

    #[inline]
    fn check_ref(&self) {
        assert!(
            !self.weak_ref.isNull(),
            "the dialog has been deleted by its parent"
        );
    }

    fn as_ref_qwidget(&self) -> &ffi::QWidget {
        self.check_ref();
        (*self.widget)
            .as_ref()
            .expect("dialog widget")
            .static_cast()
    }

    fn pin_mut_qwidget(&mut self) -> Pin<&mut ffi::QWidget> {
        self.check_ref();
        self.widget.pin_mut().static_cast_mut()
    }

    pub fn is_visible(&self) -> Result<bool> {
        if self.weak_ref.isNull() {
            return Ok(false);
        }
        Ok(self.as_ref_qwidget().isVisible()?)
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.check_ref();
        ffi::dialog_set_visible(self.widget.pin_mut(), v)?;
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
        self.check_ref();
        ffi::dialog_set_size(
            self.widget.pin_mut(),
            s.width.round() as _,
            s.height.round() as _,
        )?;
        Ok(())
    }

    pub fn client_size(&self) -> Result<Size> {
        self.size()
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let s = self.as_ref_qwidget().devicePixelRatioF()?;
        Ok(if s.is_finite() && s > 0.0 { s } else { 1.0 })
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.as_ref_qwidget().windowTitle()?.try_into()?)
    }

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        if self.weak_ref.isNull() {
            return Ok(false);
        }
        crate::widgets::widget_grab_png(self.pin_mut_qwidget(), path)
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.pin_mut_qwidget()
            .setWindowTitle(&s.as_ref().try_into()?)?;
        Ok(())
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        self.check_ref();
        let ptr = button
            .map(|b| b.as_qt::<ffi::QWidget>())
            .unwrap_or(null_mut());
        unsafe {
            ffi::dialog_set_default_button(self.widget.pin_mut(), ptr)?;
        }
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        self.check_ref();
        ffi::dialog_center_on_owner(self.widget.pin_mut())?;
        Ok(())
    }

    fn signal_rc<T>(c: *const u8, value: T) {
        if c.is_null() {
            return;
        }
        let ptr = c.cast::<Callback<T>>();
        let cb = unsafe {
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        cb.signal::<GlobalRuntime>(value);
    }

    fn on_resize(c: *const u8, width: i32, height: i32) {
        Self::signal_rc(c, Size::new(width as _, height as _));
    }

    fn on_move(c: *const u8, x: i32, y: i32) {
        Self::signal_rc(c, Point::new(x as _, y as _));
    }

    fn on_close(c: *const u8) -> bool {
        Self::signal_rc(c, ());
        true
    }

    fn on_accept(c: *const u8) {
        Self::signal_rc(c, ());
    }

    fn on_cancel(c: *const u8) {
        Self::signal_rc(c, ());
    }

    fn on_theme(c: *const u8) {
        Self::signal_rc(c, ());
    }

    fn on_dpi(c: *const u8) {
        Self::signal_rc(c, ());
    }

    pub async fn wait_size(&self) {
        self.on_resize.wait().await;
    }

    pub async fn wait_move(&self) {
        self.on_move.wait().await;
    }

    pub async fn wait_close(&self) {
        self.on_close.wait().await;
    }

    pub async fn wait_accept(&self) {
        self.on_accept.wait().await;
    }

    pub async fn wait_cancel(&self) {
        self.on_cancel.wait().await;
    }

    pub async fn wait_theme_changed(&self) {
        self.on_theme.wait().await;
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.on_dpi.wait().await;
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        if !self.weak_ref.isNull() {
            let _ = ffi::dialog_destroy(self.widget.pin_mut());
        }
    }
}

impl Debug for Dialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dialog").finish_non_exhaustive()
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        unsafe {
            BorrowedWindow::qt(self.as_ref_qwidget() as *const ffi::QWidget as *mut ffi::QWidget)
        }
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        unsafe {
            BorrowedContainer::qt(self.as_ref_qwidget() as *const ffi::QWidget as *mut ffi::QWidget)
        }
    }
}

impl_static_cast!(ffi::QDialog, ffi::QWidget);

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/dialog.hpp");

        type QWidget = crate::widgets::QWidget;
        type QString = crate::common::QString;
        type QDialog;

        unsafe fn new_dialog(
            owner: *mut QWidget,
            modal: bool,
            resizable: bool,
        ) -> Result<UniquePtr<QDialog>>;

        fn dialog_set_visible(d: Pin<&mut QDialog>, visible: bool) -> Result<()>;
        fn dialog_set_size(d: Pin<&mut QDialog>, width: i32, height: i32) -> Result<()>;
        unsafe fn dialog_set_default_button(
            d: Pin<&mut QDialog>,
            button: *mut QWidget,
        ) -> Result<()>;
        fn dialog_center_on_owner(d: Pin<&mut QDialog>) -> Result<()>;
        fn dialog_destroy(d: Pin<&mut QDialog>) -> Result<()>;

        unsafe fn dialog_register_resize_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8, i32, i32),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_move_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8, i32, i32),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_close_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8) -> bool,
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_accept_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_cancel_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_theme_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        unsafe fn dialog_register_dpi_event(
            d: Pin<&mut QDialog>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
    }
}
