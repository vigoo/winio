use std::{cell::Cell, fmt::Debug, mem::ManuallyDrop, rc::Rc};

use cxx::UniquePtr;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{Point, PopoverEdge, Rect, Size};

use crate::{
    GlobalRuntime, Result,
    widgets::{QWidgetPointer, widget_weak},
};

pub struct Popover {
    // Owned via Qt `deleteLater()` in `Drop` and guarded by `weak_ref` so
    // dropping after the owner `QMainWindow` cannot double-free or UAF.
    widget: ManuallyDrop<UniquePtr<ffi::QWidget>>,
    weak_ref: QWidgetPointer,
    on_dismiss: Rc<Callback<()>>,
    content_size: Cell<Size>,
}

impl Popover {
    pub fn new(owner: impl AsWindow) -> Result<Self> {
        let owner_ptr = owner.as_window().as_qt::<ffi::QWidget>();
        let mut widget = unsafe { ffi::new_popover(owner_ptr)? };
        let weak_ref = unsafe { widget_weak(widget.pin_mut().get_unchecked_mut())? };
        let on_dismiss = Rc::new(Callback::new());
        unsafe {
            ffi::popover_register_dismiss_event(
                widget.pin_mut(),
                Self::on_dismiss,
                Rc::as_ptr(&on_dismiss).cast(),
            )?;
        }
        Ok(Self {
            widget: ManuallyDrop::new(widget),
            weak_ref,
            on_dismiss,
            content_size: Cell::new(Size::zero()),
        })
    }

    #[inline]
    fn check_ref(&self) {
        assert!(
            !self.weak_ref.isNull(),
            "the popover has been deleted by its parent"
        );
    }

    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        self.check_ref();
        let anchor_ptr = anchor.as_widget().as_qt::<ffi::QWidget>();
        let metrics = unsafe {
            ffi::popover_anchor_metrics(
                anchor_ptr,
                anchor_rect.origin.x,
                anchor_rect.origin.y,
                anchor_rect.size.width,
                anchor_rect.size.height,
            )?
        };
        let global_anchor = Rect::new(
            Point::new(metrics.anchor_x, metrics.anchor_y),
            anchor_rect.size,
        );
        let work_area = Rect::new(
            Point::new(metrics.work_x, metrics.work_y),
            Size::new(metrics.work_w, metrics.work_h),
        );
        let placed = preferred_edge.place_rect(global_anchor, content_size, work_area, 6.0);
        self.content_size.set(content_size);
        unsafe {
            ffi::popover_show_at(
                self.widget.pin_mut(),
                anchor_ptr,
                placed.origin.x.round() as _,
                placed.origin.y.round() as _,
                placed.size.width.round() as _,
                placed.size.height.round() as _,
            )?;
        }
        Ok(())
    }

    pub fn hide(&mut self) -> Result<()> {
        if !self.weak_ref.isNull() {
            ffi::popover_hide(self.widget.pin_mut())?;
        }
        Ok(())
    }

    pub fn is_shown(&self) -> Result<bool> {
        if self.weak_ref.isNull() {
            return Ok(false);
        }
        Ok(ffi::popover_is_shown(
            (*self.widget).as_ref().expect("popover widget"),
        )?)
    }

    pub fn content_size(&self) -> Result<Size> {
        Ok(self.content_size.get())
    }

    fn on_dismiss(c: *const u8) {
        if c.is_null() {
            return;
        }
        let ptr = c.cast::<Callback<()>>();
        let cb = unsafe {
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        cb.signal::<GlobalRuntime>(());
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await;
    }
}

impl Drop for Popover {
    fn drop(&mut self) {
        if !self.weak_ref.isNull() {
            let _ = ffi::popover_destroy(self.widget.pin_mut());
        }
    }
}

impl Debug for Popover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Popover").finish_non_exhaustive()
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        self.check_ref();
        unsafe {
            BorrowedContainer::qt((*self.widget).as_ref().expect("popover widget")
                as *const ffi::QWidget as *mut ffi::QWidget)
        }
    }
}

#[cxx::bridge]
mod ffi {
    struct PopoverMetrics {
        anchor_x: f64,
        anchor_y: f64,
        work_x: f64,
        work_y: f64,
        work_w: f64,
        work_h: f64,
    }

    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/popover.hpp");

        type QWidget = crate::widgets::QWidget;

        unsafe fn new_popover(owner: *mut QWidget) -> Result<UniquePtr<QWidget>>;
        unsafe fn popover_register_dismiss_event(
            p: Pin<&mut QWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        fn popover_destroy(p: Pin<&mut QWidget>) -> Result<()>;
        unsafe fn popover_anchor_metrics(
            anchor: *mut QWidget,
            x: f64,
            y: f64,
            w: f64,
            h: f64,
        ) -> Result<PopoverMetrics>;
        unsafe fn popover_show_at(
            p: Pin<&mut QWidget>,
            anchor: *mut QWidget,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
        ) -> Result<()>;
        fn popover_hide(p: Pin<&mut QWidget>) -> Result<()>;
        fn popover_is_shown(p: &QWidget) -> Result<bool>;
    }
}
