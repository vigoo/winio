use cxx::{ExternType, type_id};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{ListBoxItem, Measurement, Point, Size};

use crate::{
    Error, GlobalRuntime, Result,
    widgets::{Widget, impl_static_cast},
};

#[derive(Debug)]
pub struct ListBox {
    on_select: Box<Callback>,
    widget: Widget<ffi::QListWidget>,
}

#[inherit_methods(from = "self.widget")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let mut widget = unsafe { ffi::new_list_widget(parent.as_container().as_qt()) }?;
        let on_select = Box::new(Callback::new());
        unsafe {
            ffi::list_widget_connect_select(
                widget.pin_mut(),
                Self::on_select,
                on_select.as_ref() as *const _ as _,
            )?;
        }
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        Ok(Self { on_select, widget })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_multiple(&self) -> Result<bool> {
        Ok(!matches!(
            self.widget.as_ref().selectionMode()?,
            ffi::QAbstractItemViewSelectionMode::SingleSelection
        ))
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        self.widget.pin_mut().setSelectionMode(if v {
            ffi::QAbstractItemViewSelectionMode::MultiSelection
        } else {
            ffi::QAbstractItemViewSelectionMode::SingleSelection
        })?;
        Ok(())
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        if let Some(item) = unsafe { self.widget.as_ref().item(i as _)?.as_ref() } {
            Ok(item.isSelected()?)
        } else {
            Err(Error::Index(i))
        }
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        if ffi::list_widget_set_selected(self.widget.pin_mut(), i as _, v)? {
            Ok(())
        } else {
            Err(Error::Index(i))
        }
    }

    fn on_select(c: *const u8) {
        let c = c as *const Callback<()>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(());
        }
    }

    pub async fn wait_select(&self) {
        self.on_select.wait().await
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        self.widget
            .pin_mut()
            .insertItem(i as _, &s.as_ref().try_into()?)?;
        Ok(())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        unsafe {
            let item = self.widget.as_ref().item(i as _)?;
            if item.is_null() {
                return Err(Error::Index(i));
            }
            self.widget.pin_mut().removeItemWidget(item)?;
        }
        Ok(())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        if let Some(item) = unsafe { self.widget.as_ref().item(i as _)?.as_ref() } {
            Ok(item.text()?.try_into()?)
        } else {
            Err(Error::Index(i))
        }
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        if i >= self.len()? {
            return Err(Error::Index(i));
        }
        let text = s.as_ref().try_into()?;
        ffi::list_widget_set_plain_item(self.widget.pin_mut(), i as _, &text)?;
        Ok(())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let idx = i.min(self.len()?);
        self.apply_rich_item(idx, true, item)
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        if i >= self.len()? {
            return Err(Error::Index(i));
        }
        self.apply_rich_item(i, false, item)
    }

    fn apply_rich_item(&mut self, i: usize, insert_new: bool, item: &ListBoxItem) -> Result<()> {
        let text = item.text.as_str().try_into()?;
        let (has_subtitle, subtitle) = match &item.subtitle {
            Some(s) => (true, s.as_str().try_into()?),
            None => (false, "".try_into()?),
        };
        let (has_badge, badge) = match &item.badge {
            Some(b) => (true, b.as_str().try_into()?),
            None => (false, "".try_into()?),
        };
        let (has_bc, bc) = match item.badge_color {
            Some(c) => (true, c),
            None => (false, winio_primitive::Color::new(0, 0, 0, 0)),
        };
        let (has_tc, tc) = match item.text_color {
            Some(c) => (true, c),
            None => (false, winio_primitive::Color::new(0, 0, 0, 0)),
        };
        let (has_meter, meter_frac, mc) = match item.clamped_meter() {
            Some((f, c)) => (true, f, c),
            None => (false, 0.0, winio_primitive::Color::new(0, 0, 0, 0)),
        };
        ffi::list_widget_set_rich_item(
            self.widget.pin_mut(),
            i as i32,
            insert_new,
            &text,
            has_subtitle,
            &subtitle,
            has_badge,
            &badge,
            has_bc,
            bc.r,
            bc.g,
            bc.b,
            bc.a,
            has_tc,
            tc.r,
            tc.g,
            tc.b,
            tc.a,
            has_meter,
            meter_frac,
            mc.r,
            mc.g,
            mc.b,
            mc.a,
            item.is_section_header,
            item.is_selectable(),
            item.effective_height().unwrap_or(0.0),
        )?;
        Ok(())
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.widget.as_ref().count()? as _)
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.widget.pin_mut().clear()?;
        Ok(())
    }
}

winio_handle::impl_as_widget!(ListBox, widget);

impl_static_cast!(ffi::QListWidget, ffi::QWidget);

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
#[non_exhaustive]
pub enum QAbstractItemViewSelectionMode {
    NoSelection,
    SingleSelection,
    MultiSelection,
    ExtendedSelection,
    ContiguousSelection,
}

unsafe impl ExternType for QAbstractItemViewSelectionMode {
    type Id = type_id!("QAbstractItemViewSelectionMode");
    type Kind = cxx::kind::Trivial;
}

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/list_box.hpp");

        type QWidget = crate::widgets::QWidget;
        type QListWidget;
        type QListWidgetItem;
        type QString = crate::common::QString;
        type QAbstractItemViewSelectionMode = super::QAbstractItemViewSelectionMode;

        unsafe fn new_list_widget(parent: *mut QWidget) -> Result<UniquePtr<QListWidget>>;
        unsafe fn list_widget_connect_select(
            w: Pin<&mut QListWidget>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;

        fn item(self: &QListWidget, i: i32) -> Result<*mut QListWidgetItem>;

        fn selectionMode(self: &QListWidget) -> Result<QAbstractItemViewSelectionMode>;
        fn setSelectionMode(
            self: Pin<&mut QListWidget>,
            mode: QAbstractItemViewSelectionMode,
        ) -> Result<()>;
        fn isSelected(self: &QListWidgetItem) -> Result<bool>;
        fn text(self: &QListWidgetItem) -> Result<QString>;

        fn insertItem(self: Pin<&mut QListWidget>, i: i32, s: &QString) -> Result<()>;
        unsafe fn removeItemWidget(
            self: Pin<&mut QListWidget>,
            item: *mut QListWidgetItem,
        ) -> Result<()>;
        fn clear(self: Pin<&mut QListWidget>) -> Result<()>;
        fn count(self: &QListWidget) -> Result<i32>;

        fn list_widget_set_plain_item(
            w: Pin<&mut QListWidget>,
            i: i32,
            text: &QString,
        ) -> Result<()>;
        fn list_widget_set_selected(
            w: Pin<&mut QListWidget>,
            i: i32,
            selected: bool,
        ) -> Result<bool>;

        #[allow(clippy::too_many_arguments)]
        fn list_widget_set_rich_item(
            w: Pin<&mut QListWidget>,
            i: i32,
            insert_new: bool,
            text: &QString,
            has_subtitle: bool,
            subtitle: &QString,
            has_badge: bool,
            badge: &QString,
            has_badge_color: bool,
            badge_r: u8,
            badge_g: u8,
            badge_b: u8,
            badge_a: u8,
            has_text_color: bool,
            text_r: u8,
            text_g: u8,
            text_b: u8,
            text_a: u8,
            has_meter: bool,
            meter_fraction: f64,
            meter_r: u8,
            meter_g: u8,
            meter_b: u8,
            meter_a: u8,
            is_section_header: bool,
            selectable: bool,
            custom_height: f64,
        ) -> Result<()>;
    }
}
