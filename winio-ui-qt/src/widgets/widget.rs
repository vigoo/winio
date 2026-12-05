use std::{
    fmt::Debug,
    mem::{ManuallyDrop, MaybeUninit},
    pin::Pin,
};

use compio_log::error;
use cxx::{ExternType, UniquePtr, memory::UniquePtrTarget, type_id};
pub(crate) use ffi::widget_weak;
pub use ffi::{QWidget, is_dark, qt_system_palette};

pub(crate) fn widget_grab_png(w: Pin<&mut QWidget>, path: &std::path::Path) -> Result<bool> {
    let Some(path) = path.to_str() else {
        return Ok(false);
    };
    Ok(ffi::widget_grab_png(w, path)?)
}

pub fn app_grab_active_dialog_png(path: &std::path::Path) -> Result<bool> {
    let Some(path) = path.to_str() else {
        return Ok(false);
    };
    Ok(ffi::app_grab_active_dialog_png(path)?)
}
use inherit_methods_macro::inherit_methods;
use winio_handle::{AsContainer, AsWidget, BorrowedContainer, BorrowedWidget};
use winio_primitive::{Color, CursorShape, Measurement, Point, Size, SystemColors};

use crate::{Result, widgets::StaticCastTo};

pub(crate) struct Widget<T: UniquePtrTarget + StaticCastTo<ffi::QWidget>> {
    widget: ManuallyDrop<UniquePtr<T>>,
    weak_ref: QWidgetPointer,
}

impl<T> Widget<T>
where
    T: UniquePtrTarget + StaticCastTo<ffi::QWidget>,
{
    pub fn new(mut widget: UniquePtr<T>) -> Result<Self> {
        let weak_ref =
            unsafe { ffi::widget_weak(widget.pin_mut().static_cast_mut().get_unchecked_mut())? };
        Ok(Self {
            widget: ManuallyDrop::new(widget),
            weak_ref,
        })
    }

    #[inline]
    pub(crate) fn is_alive(&self) -> bool {
        !self.weak_ref.isNull()
    }

    #[inline]
    fn check_ref(&self) {
        #[cold]
        fn panic_null() {
            unreachable!("the widget has been deleted by its parent")
        }
        if self.weak_ref.isNull() {
            panic_null();
        }
    }

    pub(crate) fn as_ref(&self) -> &T {
        self.check_ref();
        &self.widget
    }

    pub(crate) fn pin_mut(&mut self) -> Pin<&mut T> {
        self.check_ref();
        self.widget.pin_mut()
    }

    pub(crate) fn weak(&self) -> Result<QWidgetPointer> {
        Ok(unsafe { ffi::widget_weak(self.as_ref_qwidget() as *const _ as *mut _) }?)
    }

    fn as_ref_qwidget(&self) -> &ffi::QWidget {
        self.as_ref().static_cast()
    }

    fn pin_mut_qwidget(&mut self) -> Pin<&mut ffi::QWidget> {
        self.pin_mut().static_cast_mut()
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.as_ref_qwidget().isVisible()?)
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.pin_mut_qwidget().setVisible(v)?;
        Ok(())
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.as_ref_qwidget().isEnabled()?)
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.pin_mut_qwidget().setEnabled(v)?;
        Ok(())
    }

    pub fn measure(&self) -> Result<Measurement> {
        let s = self.as_ref_qwidget().sizeHint()?;
        let preferred = Size::new(s.width as _, s.height as _);
        let s = self.as_ref_qwidget().minimumSizeHint()?;
        let minimum = Size::new(s.width.max(0) as _, s.height.max(0) as _);
        Ok(Measurement::new(preferred, minimum))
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

    pub fn tooltip(&self) -> Result<String> {
        Ok(self.as_ref_qwidget().toolTip()?.try_into()?)
    }

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.pin_mut_qwidget().setToolTip(&s.as_ref().try_into()?)?;
        Ok(())
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let s = self.as_ref_qwidget().devicePixelRatioF()?;
        Ok(if s.is_finite() && s > 0.0 { s } else { 1.0 })
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        let shape = match cursor {
            CursorShape::Default => 0,
            CursorShape::Pointer => 1,
            CursorShape::OpenHand => 2,
            CursorShape::ClosedHand => 3,
            CursorShape::Crosshair => 4,
            CursorShape::Text => 5,
            CursorShape::ResizeWE => 6,
            CursorShape::ResizeNS => 7,
            CursorShape::ResizeNWSE => 8,
            CursorShape::ResizeNESW => 9,
            CursorShape::Move => 10,
            CursorShape::NotAllowed => 11,
            _ => 0,
        };
        ffi::widget_set_cursor(self.pin_mut_qwidget(), shape)?;
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        ffi::widget_set_mouse_capture(self.pin_mut_qwidget(), capture)?;
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        ffi::widget_set_focus(self.pin_mut_qwidget())?;
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.as_ref_qwidget().hasFocus()?)
    }
}

impl<T> Drop for Widget<T>
where
    T: UniquePtrTarget + StaticCastTo<ffi::QWidget>,
{
    fn drop(&mut self) {
        if !self.weak_ref.isNull() {
            if let Err(_e) = self.pin_mut_qwidget().setVisible(false) {
                error!("Failed to hide widget before deletion: {_e:?}");
            }
            if let Err(_e) = self.pin_mut_qwidget().deleteLater() {
                error!("Failed to delete widget later: {_e:?}");
            }
        }
    }
}

impl<T> AsWidget for Widget<T>
where
    T: UniquePtrTarget + StaticCastTo<ffi::QWidget>,
{
    fn as_widget(&self) -> BorrowedWidget<'_> {
        unsafe { BorrowedWidget::qt((self.as_ref_qwidget() as *const ffi::QWidget).cast_mut()) }
    }
}

impl<T> AsContainer for Widget<T>
where
    T: UniquePtrTarget + StaticCastTo<ffi::QWidget>,
{
    fn as_container(&self) -> BorrowedContainer<'_> {
        unsafe { BorrowedContainer::qt((self.as_ref_qwidget() as *const ffi::QWidget).cast_mut()) }
    }
}

impl<T> Debug for Widget<T>
where
    T: UniquePtrTarget + StaticCastTo<ffi::QWidget>,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Widget").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct View {
    pub(crate) widget: Widget<ffi::QWidget>,
}

#[inherit_methods(from = "self.widget")]
impl View {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        Self::new_impl(parent.as_container().as_qt())
    }

    pub(crate) fn new_standalone() -> Result<Self> {
        Self::new_impl(std::ptr::null_mut())
    }

    fn new_impl(parent: *mut ffi::QWidget) -> Result<Self> {
        let widget = unsafe { ffi::new_widget(parent) }?;
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        Ok(Self { widget })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;
}

winio_handle::impl_as_widget!(View, widget);
winio_handle::impl_as_container!(View, widget);

#[repr(C)]
pub struct QSize {
    pub width: i32,
    pub height: i32,
}

unsafe impl ExternType for QSize {
    type Id = type_id!("QSize");
    type Kind = cxx::kind::Trivial;
}

#[repr(C)]
pub struct QRect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

unsafe impl ExternType for QRect {
    type Id = type_id!("QRect");
    type Kind = cxx::kind::Trivial;
}

#[repr(C)]
pub struct QWidgetPointer {
    _data: MaybeUninit<[usize; 2]>,
}

unsafe impl ExternType for QWidgetPointer {
    type Id = type_id!("QWidgetPointer");
    type Kind = cxx::kind::Trivial;
}

#[repr(C)]
pub struct QtSystemPalette {
    pub window_background: u32,
    pub control_background: u32,
    pub text: u32,
    pub secondary_text: u32,
    pub disabled_text: u32,
    pub accent: u32,
    pub selection_background: u32,
    pub selection_text: u32,
    pub separator: u32,
    pub border: u32,
}

impl QtSystemPalette {
    pub(crate) fn into_system_colors(self) -> SystemColors {
        #[inline]
        fn unpack(rgba: u32) -> Color {
            Color::new(
                ((rgba >> 24) & 0xFF) as u8,
                ((rgba >> 16) & 0xFF) as u8,
                ((rgba >> 8) & 0xFF) as u8,
                (rgba & 0xFF) as u8,
            )
        }
        SystemColors {
            window_background: unpack(self.window_background),
            control_background: unpack(self.control_background),
            text: unpack(self.text),
            secondary_text: unpack(self.secondary_text),
            disabled_text: unpack(self.disabled_text),
            accent: unpack(self.accent),
            selection_background: unpack(self.selection_background),
            selection_text: unpack(self.selection_text),
            separator: unpack(self.separator),
            border: unpack(self.border),
        }
    }
}

unsafe impl ExternType for QtSystemPalette {
    type Id = type_id!("QtSystemPalette");
    type Kind = cxx::kind::Trivial;
}

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/widget.hpp");

        fn is_dark() -> Result<bool>;
        fn qt_system_palette() -> Result<QtSystemPalette>;

        type QWidget;
        type QSize = super::QSize;
        type QRect = super::QRect;
        type QString = crate::common::QString;
        type QWidgetPointer = super::QWidgetPointer;
        type QtSystemPalette = super::QtSystemPalette;

        unsafe fn new_widget(parent: *mut QWidget) -> Result<UniquePtr<QWidget>>;
        unsafe fn widget_weak(w: *mut QWidget) -> Result<QWidgetPointer>;
        fn widget_set_cursor(w: Pin<&mut QWidget>, shape: i32) -> Result<()>;
        fn widget_set_mouse_capture(w: Pin<&mut QWidget>, capture: bool) -> Result<()>;
        fn widget_set_focus(w: Pin<&mut QWidget>) -> Result<()>;
        fn widget_grab_png(w: Pin<&mut QWidget>, path: &str) -> Result<bool>;
        fn app_grab_active_dialog_png(path: &str) -> Result<bool>;

        fn isNull(self: &QWidgetPointer) -> bool;

        fn parentWidget(self: &QWidget) -> Result<*mut QWidget>;
        fn hasFocus(self: &QWidget) -> Result<bool>;
        fn x(self: &QWidget) -> Result<i32>;
        fn y(self: &QWidget) -> Result<i32>;
        fn width(self: &QWidget) -> Result<i32>;
        fn height(self: &QWidget) -> Result<i32>;
        fn devicePixelRatioF(self: &QWidget) -> Result<f64>;
        #[cxx_name = "move"]
        fn move_(self: Pin<&mut QWidget>, x: i32, y: i32) -> Result<()>;
        fn resize(self: Pin<&mut QWidget>, w: i32, h: i32) -> Result<()>;
        fn sizeHint(self: &QWidget) -> Result<QSize>;
        fn minimumSizeHint(self: &QWidget) -> Result<QSize>;
        fn update(self: Pin<&mut QWidget>) -> Result<()>;
        fn isVisible(self: &QWidget) -> Result<bool>;
        fn setVisible(self: Pin<&mut QWidget>, v: bool) -> Result<()>;
        fn isEnabled(self: &QWidget) -> Result<bool>;
        fn setEnabled(self: Pin<&mut QWidget>, v: bool) -> Result<()>;
        fn windowTitle(self: &QWidget) -> Result<QString>;
        fn setWindowTitle(self: Pin<&mut QWidget>, s: &QString) -> Result<()>;
        fn toolTip(self: &QWidget) -> Result<QString>;
        fn setToolTip(self: Pin<&mut QWidget>, s: &QString) -> Result<()>;
        fn childrenRect(self: &QWidget) -> Result<QRect>;
        fn deleteLater(self: Pin<&mut QWidget>) -> Result<()>;
        unsafe fn setParent(self: Pin<&mut QWidget>, parent: *mut QWidget) -> Result<()>;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_system_palette_unpacks_rgba_channels() {
        let palette = QtSystemPalette {
            window_background: 0x112233FF,
            control_background: 0x445566FF,
            text: 0xFFFFFFFE,
            secondary_text: 0xAABBCC80,
            disabled_text: 0x778899FF,
            accent: 0x0078D4FF,
            selection_background: 0x123456FF,
            selection_text: 0xFEDCBAFF,
            separator: 0x222222FF,
            border: 0x333333FF,
        };
        let colors = palette.into_system_colors();
        assert_eq!(colors.window_background, Color::new(0x11, 0x22, 0x33, 0xFF));
        assert_eq!(colors.secondary_text, Color::new(0xAA, 0xBB, 0xCC, 0x80));
        assert_eq!(colors.accent, Color::new(0x00, 0x78, 0xD4, 0xFF));
        assert_eq!(colors.border, Color::new(0x33, 0x33, 0x33, 0xFF));
    }
}
