use std::{cell::Cell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Orient, Point, Size, clamp_split_pos};

use crate::{
    GlobalRuntime, Result, View,
    widgets::{Widget, impl_static_cast},
};

struct SplitterShared {
    on_moved: Callback<()>,
    desired_pos: Cell<Option<f64>>,
    initialized: Cell<bool>,
    last_pos: Cell<f64>,
}

#[derive(Debug)]
pub struct Splitter {
    widget: Widget<ffi::QSplitter>,
    first: View,
    second: View,
    orient: Orient,
    min_first: Cell<f64>,
    min_second: Cell<f64>,
    laid_out: Cell<bool>,
    enabled: Cell<bool>,
    shared: Rc<SplitterShared>,
}

impl std::fmt::Debug for SplitterShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SplitterShared")
            .field("desired_pos", &self.desired_pos.get())
            .field("last_pos", &self.last_pos.get())
            .finish_non_exhaustive()
    }
}

#[inherit_methods(from = "self.widget")]
impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let vertical = orient == Orient::Vertical;
        let widget = unsafe { ffi::new_splitter(parent.as_container().as_qt(), vertical)? };
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;

        let mut first = View::new(&widget)?;
        let mut second = View::new(&widget)?;
        first.set_visible(true)?;
        second.set_visible(true)?;

        unsafe {
            ffi::splitter_add_widget(widget.pin_mut(), first.widget.pin_mut().get_unchecked_mut())?;
            ffi::splitter_add_widget(
                widget.pin_mut(),
                second.widget.pin_mut().get_unchecked_mut(),
            )?;
        }

        let shared = Rc::new(SplitterShared {
            on_moved: Callback::new(),
            desired_pos: Cell::new(None),
            initialized: Cell::new(false),
            last_pos: Cell::new(0.0),
        });
        unsafe {
            ffi::splitter_connect_moved(
                widget.pin_mut(),
                Self::on_moved,
                Rc::as_ptr(&shared).cast(),
            )?;
        }

        Ok(Self {
            widget,
            first,
            second,
            orient,
            min_first: Cell::new(0.0),
            min_second: Cell::new(0.0),
            laid_out: Cell::new(false),
            enabled: Cell::new(true),
            shared,
        })
    }

    fn on_moved(data: *const u8) {
        let shared = unsafe {
            let ptr = data.cast::<SplitterShared>();
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        shared.desired_pos.set(None);
        shared.initialized.set(true);
        shared.on_moved.signal::<GlobalRuntime>(());
    }

    fn is_vertical(&self) -> bool {
        self.orient == Orient::Vertical
    }

    fn total_extent(&self) -> Result<f64> {
        let s = self.widget.size()?;
        Ok(if self.is_vertical() {
            s.height
        } else {
            s.width
        })
    }

    fn handle_width(&self) -> Result<f64> {
        Ok(ffi::splitter_handle_width(self.widget.as_ref())? as f64)
    }

    fn sync_pane_minimums(&mut self, total: f64, sash: f64) -> Result<()> {
        let available = (total - sash).max(0.0);
        let min_first = self.min_first.get();
        let min_second = self.min_second.get();
        // When the splitter is smaller than `min_first + min_second + sash`,
        // relax Qt's minimum-size constraints so the splitter can still shrink
        // to fit its parent container cleanly.
        let (eff_first, eff_second) = if available > 0.0 && min_first + min_second <= available {
            (min_first.round() as i32, min_second.round() as i32)
        } else {
            (0, 0)
        };
        let vertical = self.is_vertical();
        ffi::splitter_set_pane_min_size(self.first.widget.pin_mut(), vertical, eff_first)?;
        ffi::splitter_set_pane_min_size(self.second.widget.pin_mut(), vertical, eff_second)?;
        Ok(())
    }

    fn apply_sizes(&mut self, target_pos: f64) -> Result<()> {
        let total = self.total_extent()?;
        let sash = self.handle_width()?;
        self.sync_pane_minimums(total, sash)?;
        if total <= sash {
            ffi::splitter_set_sizes(self.widget.pin_mut(), 0, 0)?;
            return Ok(());
        }
        let clamped = clamp_split_pos(
            target_pos,
            total,
            sash,
            self.min_first.get(),
            self.min_second.get(),
        );
        let available = (total - sash).max(0.0);
        let total_avail_px = available.round() as i32;
        let first_px = (clamped.round() as i32).clamp(0, total_avail_px);
        let second_px = (total_avail_px - first_px).max(0);
        self.shared.last_pos.set(f64::from(first_px));
        ffi::splitter_set_sizes(self.widget.pin_mut(), first_px, second_px)?;
        Ok(())
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        self.first.as_container()
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        self.second.as_container()
    }

    pub fn orient(&self) -> Result<Orient> {
        Ok(self.orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        if !self.laid_out.get() {
            return Ok(Size::zero());
        }
        let s = self.widget.size()?;
        let extent = ffi::splitter_first_size(self.widget.as_ref())?.max(0) as f64;
        if self.is_vertical() {
            Ok(Size::new(s.width.max(0.0), extent))
        } else {
            Ok(Size::new(extent, s.height.max(0.0)))
        }
    }

    pub fn second_size(&self) -> Result<Size> {
        if !self.laid_out.get() {
            return Ok(Size::zero());
        }
        let s = self.widget.size()?;
        let extent = ffi::splitter_second_size(self.widget.as_ref())?.max(0) as f64;
        if self.is_vertical() {
            Ok(Size::new(s.width.max(0.0), extent))
        } else {
            Ok(Size::new(extent, s.height.max(0.0)))
        }
    }

    pub fn split_pos(&self) -> Result<f64> {
        if let Some(desired) = self.shared.desired_pos.get() {
            return Ok(desired);
        }
        if !self.laid_out.get() {
            return Ok(self.shared.last_pos.get());
        }
        let first_px = ffi::splitter_first_size(self.widget.as_ref())?.max(0) as f64;
        self.shared.last_pos.set(first_px);
        Ok(first_px)
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let pos = if pos.is_finite() { pos.max(0.0) } else { 0.0 };
        self.shared.initialized.set(true);
        let total = self.total_extent()?;
        let sash = self.handle_width()?;
        if self.laid_out.get() && total > sash {
            self.shared.desired_pos.set(None);
            self.apply_sizes(pos)?;
        } else {
            self.shared.desired_pos.set(Some(pos));
            self.shared.last_pos.set(pos);
        }
        Ok(())
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        Ok((self.min_first.get(), self.min_second.get()))
    }

    pub fn set_min_sizes(&mut self, min_first: f64, min_second: f64) -> Result<()> {
        let min_first = if min_first.is_finite() {
            min_first.max(0.0)
        } else {
            0.0
        };
        let min_second = if min_second.is_finite() {
            min_second.max(0.0)
        } else {
            0.0
        };
        self.min_first.set(min_first);
        self.min_second.set(min_second);
        if self.laid_out.get() {
            let current = self.split_pos()?;
            self.apply_sizes(current)?;
        }
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.enabled.get())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.enabled.set(v);
        ffi::splitter_set_handle_enabled(self.widget.pin_mut(), v)?;
        Ok(())
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.widget.set_size(s)?;
        let total = if self.is_vertical() {
            s.height
        } else {
            s.width
        };
        let sash = self.handle_width()?;
        self.sync_pane_minimums(total, sash)?;
        if total > sash {
            self.laid_out.set(true);
            if let Some(desired) = self.shared.desired_pos.take() {
                self.shared.initialized.set(true);
                self.apply_sizes(desired)?;
            } else if !self.shared.initialized.get() {
                self.shared.initialized.set(true);
                self.apply_sizes((total - sash) * 0.5)?;
            } else {
                ffi::splitter_activate_layout(self.widget.pin_mut())?;
                let first_px = ffi::splitter_first_size(self.widget.as_ref())?.max(0) as f64;
                let clamped = clamp_split_pos(
                    first_px,
                    total,
                    sash,
                    self.min_first.get(),
                    self.min_second.get(),
                );
                self.shared.last_pos.set(first_px);
                if (clamped - first_px).abs() >= 1.0 {
                    self.apply_sizes(clamped)?;
                }
            }
            ffi::splitter_set_handle_enabled(self.widget.pin_mut(), self.enabled.get())?;
        } else {
            ffi::splitter_set_sizes(self.widget.pin_mut(), 0, 0)?;
        }
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let min_first = self.min_first.get();
        let min_second = self.min_second.get();
        let sash = self.handle_width().unwrap_or(6.0);
        let min_extent = min_first + min_second + sash;
        let minimum = if self.is_vertical() {
            Size::new(0.0, min_extent)
        } else {
            Size::new(min_extent, 0.0)
        };
        Ok(Measurement::new(minimum, minimum))
    }

    pub async fn wait_moved(&self) {
        self.shared.on_moved.wait().await
    }
}

impl Drop for Splitter {
    fn drop(&mut self) {
        // Disconnect before `self.shared` drops so a `splitterMoved` signal
        // emitted while `QSplitter` waits for `deleteLater()` cannot
        // dereference a freed `SplitterShared`.
        if self.widget.is_alive() {
            let _ = ffi::splitter_disconnect_moved(self.widget.pin_mut());
        }
    }
}

winio_handle::impl_as_widget!(Splitter, widget);

impl_static_cast!(ffi::QSplitter, ffi::QWidget);

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/splitter.hpp");

        type QWidget = crate::widgets::QWidget;
        type QSplitter;

        unsafe fn new_splitter(
            parent: *mut QWidget,
            vertical: bool,
        ) -> Result<UniquePtr<QSplitter>>;
        unsafe fn splitter_add_widget(
            splitter: Pin<&mut QSplitter>,
            widget: *mut QWidget,
        ) -> Result<()>;
        fn splitter_set_sizes(splitter: Pin<&mut QSplitter>, first: i32, second: i32)
        -> Result<()>;
        fn splitter_first_size(splitter: &QSplitter) -> Result<i32>;
        fn splitter_second_size(splitter: &QSplitter) -> Result<i32>;
        fn splitter_handle_width(splitter: &QSplitter) -> Result<i32>;
        fn splitter_activate_layout(splitter: Pin<&mut QSplitter>) -> Result<()>;
        fn splitter_set_pane_min_size(
            pane: Pin<&mut QWidget>,
            vertical: bool,
            min_px: i32,
        ) -> Result<()>;
        fn splitter_set_handle_enabled(splitter: Pin<&mut QSplitter>, enabled: bool) -> Result<()>;
        unsafe fn splitter_connect_moved(
            splitter: Pin<&mut QSplitter>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        fn splitter_disconnect_moved(splitter: Pin<&mut QSplitter>) -> Result<()>;
    }
}
