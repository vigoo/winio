use std::{cell::Cell, rc::Rc};

use cxx::{ExternType, type_id};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{
    GlobalRuntime, Result, View,
    widgets::{Widget, impl_static_cast},
};

struct ScrollViewShared {
    on_scroll: Callback<()>,
    programmatic: Cell<bool>,
}

impl std::fmt::Debug for ScrollViewShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScrollViewShared").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct ScrollView {
    widget: Widget<ffi::QScrollArea>,
    view: View,
    shared: Rc<ScrollViewShared>,
}

#[inherit_methods(from = "self.widget")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = unsafe { ffi::new_scroll_area(parent.as_container().as_qt()) }?;
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        let shared = Rc::new(ScrollViewShared {
            on_scroll: Callback::new(),
            programmatic: Cell::new(false),
        });
        unsafe {
            let mut view = View::new(&widget)?;
            widget
                .pin_mut()
                .setWidget(view.widget.pin_mut().get_unchecked_mut())?;
            ffi::scroll_area_connect_scroll(
                widget.pin_mut(),
                Self::on_scroll,
                Rc::as_ptr(&shared).cast(),
            )?;
            Ok(Self {
                widget,
                view,
                shared,
            })
        }
    }

    fn on_scroll(data: *const u8) {
        let shared = unsafe {
            let ptr = data.cast::<ScrollViewShared>();
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        if !shared.programmatic.get() {
            shared.on_scroll.signal::<GlobalRuntime>(());
        }
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        let prev = self.shared.programmatic.replace(true);
        let res = self
            .widget
            .set_size(s)
            .and_then(|()| self.measure().map(|_| ()));
        self.shared.programmatic.set(prev);
        res
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let prev = self.shared.programmatic.replace(true);
        let res = (|| {
            let rect = self.view.widget.as_ref().childrenRect()?;
            let mut vp_w = 0;
            let mut vp_h = 0;
            let _ = ffi::scroll_area_viewport_size(self.widget.as_ref(), &mut vp_w, &mut vp_h);
            let outer = self.widget.size().unwrap_or_default();
            let min_w = if vp_w > 0 {
                f64::from(vp_w)
            } else {
                (outer.width - 2.0).max(1.0)
            };
            let min_h = if vp_h > 0 {
                f64::from(vp_h)
            } else {
                (outer.height - 2.0).max(1.0)
            };
            let content_w = ((rect.x2 + 1).max(0) as f64).max(min_w);
            let content_h = ((rect.y2 + 1).max(0) as f64).max(min_h);
            self.view.set_size(Size::new(content_w, content_h))?;
            Ok(Measurement::default())
        })();
        self.shared.programmatic.set(prev);
        res
    }

    pub fn hscroll(&self) -> Result<bool> {
        Ok(self.widget.as_ref().horizontalScrollBarPolicy()?
            != QtScrollBarPolicy::ScrollBarAlwaysOff)
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        let policy = if v {
            QtScrollBarPolicy::ScrollBarAsNeeded
        } else {
            QtScrollBarPolicy::ScrollBarAlwaysOff
        };
        self.widget.pin_mut().setHorizontalScrollBarPolicy(policy)?;
        Ok(())
    }

    pub fn vscroll(&self) -> Result<bool> {
        Ok(
            self.widget.as_ref().verticalScrollBarPolicy()?
                != QtScrollBarPolicy::ScrollBarAlwaysOff,
        )
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        let policy = if v {
            QtScrollBarPolicy::ScrollBarAsNeeded
        } else {
            QtScrollBarPolicy::ScrollBarAlwaysOff
        };
        self.widget.pin_mut().setVerticalScrollBarPolicy(policy)?;
        Ok(())
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        let mut x = 0;
        let mut y = 0;
        ffi::scroll_area_pos(self.widget.as_ref(), &mut x, &mut y)?;
        Ok(Point::new(f64::from(x), f64::from(y)))
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        let x = if pos.x.is_finite() {
            pos.x.max(0.0).round() as i32
        } else {
            0
        };
        let y = if pos.y.is_finite() {
            pos.y.max(0.0).round() as i32
        } else {
            0
        };
        self.shared.programmatic.set(true);
        let res = ffi::scroll_area_set_pos(self.widget.pin_mut(), x, y);
        self.shared.programmatic.set(false);
        res?;
        Ok(())
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let mut w = 0;
        let mut h = 0;
        ffi::scroll_area_viewport_size(self.widget.as_ref(), &mut w, &mut h)?;
        let current = self.scroll_pos()?;
        let target = compute_scroll_to_rect(current, Size::new(f64::from(w), f64::from(h)), rect);
        self.set_scroll_pos(target)
    }

    pub async fn wait_scroll(&self) {
        self.shared.on_scroll.wait().await
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

impl Drop for ScrollView {
    fn drop(&mut self) {
        if self.widget.is_alive() {
            let _ = ffi::scroll_area_disconnect_scroll(self.widget.pin_mut());
        }
    }
}

winio_handle::impl_as_widget!(ScrollView, widget);
winio_handle::impl_as_container!(ScrollView, view);

impl_static_cast!(ffi::QScrollArea, ffi::QWidget);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
#[non_exhaustive]
#[allow(dead_code, clippy::enum_variant_names)]
pub(crate) enum QtScrollBarPolicy {
    ScrollBarAsNeeded,
    ScrollBarAlwaysOff,
    ScrollBarAlwaysOn,
}

unsafe impl ExternType for QtScrollBarPolicy {
    type Id = type_id!("QtScrollBarPolicy");
    type Kind = cxx::kind::Trivial;
}

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/scroll_view.hpp");

        type QWidget = crate::widgets::QWidget;
        type QScrollArea;
        type QtScrollBarPolicy = super::QtScrollBarPolicy;

        unsafe fn new_scroll_area(parent: *mut QWidget) -> Result<UniquePtr<QScrollArea>>;
        unsafe fn setWidget(self: Pin<&mut QScrollArea>, w: *mut QWidget) -> Result<()>;

        fn horizontalScrollBarPolicy(self: &QScrollArea) -> Result<QtScrollBarPolicy>;
        fn setHorizontalScrollBarPolicy(
            self: Pin<&mut QScrollArea>,
            p: QtScrollBarPolicy,
        ) -> Result<()>;
        fn verticalScrollBarPolicy(self: &QScrollArea) -> Result<QtScrollBarPolicy>;
        fn setVerticalScrollBarPolicy(
            self: Pin<&mut QScrollArea>,
            p: QtScrollBarPolicy,
        ) -> Result<()>;

        fn scroll_area_pos(w: &QScrollArea, x: &mut i32, y: &mut i32) -> Result<()>;
        fn scroll_area_set_pos(w: Pin<&mut QScrollArea>, x: i32, y: i32) -> Result<()>;
        fn scroll_area_viewport_size(
            w: &QScrollArea,
            width: &mut i32,
            height: &mut i32,
        ) -> Result<()>;
        unsafe fn scroll_area_connect_scroll(
            w: Pin<&mut QScrollArea>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;
        fn scroll_area_disconnect_scroll(w: Pin<&mut QScrollArea>) -> Result<()>;
    }
}
