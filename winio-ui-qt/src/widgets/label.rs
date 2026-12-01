use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, FontWeight, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    GlobalRuntime, Image, Result,
    widgets::{QtAlignmentFlag, Widget, impl_static_cast},
};

#[derive(Debug)]
pub struct Label {
    widget: Widget<ffi::QLabel>,
    text_color: Cell<Option<Color>>,
}

#[inherit_methods(from = "self.widget")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = unsafe { ffi::new_label(parent.as_container().as_qt()) }?;
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        Ok(Self {
            widget,
            text_color: Cell::new(None),
        })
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

    pub fn text(&self) -> Result<String> {
        Ok(self.widget.as_ref().text()?.try_into()?)
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.widget.pin_mut().setText(&s.as_ref().try_into()?)?;
        Ok(())
    }

    pub fn halign(&self) -> Result<HAlign> {
        let flag = self.widget.as_ref().alignment()?;
        let align = if flag.contains(QtAlignmentFlag::AlignRight) {
            HAlign::Right
        } else if flag.contains(QtAlignmentFlag::AlignHCenter) {
            HAlign::Center
        } else if flag.contains(QtAlignmentFlag::AlignJustify) {
            HAlign::Stretch
        } else {
            HAlign::Left
        };
        Ok(align)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let mut flag = self.widget.as_ref().alignment()?;
        flag &= QtAlignmentFlag::from_bits_retain(0xFFF0);
        match align {
            HAlign::Left => flag |= QtAlignmentFlag::AlignLeft,
            HAlign::Center => flag |= QtAlignmentFlag::AlignHCenter,
            HAlign::Right => flag |= QtAlignmentFlag::AlignRight,
            HAlign::Stretch => flag |= QtAlignmentFlag::AlignJustify,
        }
        self.widget.pin_mut().setAlignment(flag)?;
        Ok(())
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        Ok(if ffi::label_elide_end(self.widget.as_ref())? {
            TextTrimming::EndEllipsis
        } else {
            TextTrimming::None
        })
    }

    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        ffi::label_set_elide_end(self.widget.pin_mut(), trimming == TextTrimming::EndEllipsis)?;
        Ok(())
    }

    pub fn word_wrap(&self) -> Result<bool> {
        Ok(ffi::label_word_wrap(self.widget.as_ref())?)
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        ffi::label_set_word_wrap(self.widget.pin_mut(), wrap)?;
        Ok(())
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        Ok(self.text_color.get())
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        self.text_color.set(color);
        match color {
            Some(c) => ffi::label_set_text_color(self.widget.pin_mut(), true, c.r, c.g, c.b, c.a)?,
            None => ffi::label_set_text_color(self.widget.pin_mut(), false, 0, 0, 0, 0)?,
        }
        Ok(())
    }

    pub fn font(&self) -> Result<Font> {
        let font = self.widget.as_ref().font()?;
        let weight = FontWeight::from_numeric(ffi::font_weight_numeric(font)?);
        Ok(Font {
            family: font.family()?.try_into()?,
            size: font.pointSizeF()?,
            bold: weight.is_bold(),
            italic: font.italic()?,
            weight: Some(weight),
        })
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        let weight = font.effective_weight().numeric();
        ffi::label_set_font(
            self.widget.pin_mut(),
            font.family.as_str(),
            font.size,
            weight,
            font.italic,
        )?;
        Ok(())
    }
}

winio_handle::impl_as_widget!(Label, widget);

#[derive(Debug)]
pub struct Picture {
    widget: Widget<ffi::QLabel>,
}

#[inherit_methods(from = "self.widget")]
impl Picture {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = unsafe { ffi::new_label(parent.as_container().as_qt()) }?;
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        Ok(Self { widget })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_image(&mut self, image: Option<&Image>) -> Result<()> {
        match image {
            Some(image) => ffi::label_set_image(self.widget.pin_mut(), image.as_qimage())?,
            None => ffi::label_clear_image(self.widget.pin_mut())?,
        }
        Ok(())
    }
}

winio_handle::impl_as_widget!(Picture, widget);

impl_static_cast!(ffi::QLabel, ffi::QWidget);

#[derive(Debug)]
pub struct LinkLabel {
    on_click: Box<Callback>,
    label: Label,
    text: String,
    uri: String,
}

#[inherit_methods(from = "self.label")]
impl LinkLabel {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let mut label = Label::new(parent)?;
        label.set_halign(HAlign::Center)?;
        let on_click = Box::new(Callback::new());
        unsafe {
            ffi::label_connect_link_activated(
                label.widget.pin_mut(),
                Self::on_click,
                on_click.as_ref() as *const _ as _,
            )?;
        }
        Ok(Self {
            on_click,
            label,
            text: String::new(),
            uri: String::new(),
        })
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

    fn refresh_text(&mut self) -> Result<()> {
        let mut text = "<a href=\"".to_string();
        html_escape::encode_unquoted_attribute_to_string(&self.uri, &mut text);
        text.push_str("\">");
        html_escape::encode_text_to_string(&self.text, &mut text);
        text.push_str("</a>");
        self.label.set_text(text)?;
        if self.uri.is_empty() {
            self.label.widget.pin_mut().setOpenExternalLinks(false)?;
        } else {
            self.label.widget.pin_mut().setOpenExternalLinks(true)?;
        }
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.text.clone())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.text = s.as_ref().to_string();
        self.refresh_text()
    }

    pub fn uri(&self) -> Result<String> {
        Ok(self.uri.clone())
    }

    pub fn set_uri(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.uri = s.as_ref().to_string();
        self.refresh_text()
    }

    pub fn font(&self) -> Result<Font>;

    pub fn set_font(&mut self, font: Font) -> Result<()>;

    fn on_click(c: *const u8) {
        let c = c as *const Callback<()>;
        if let Some(c) = unsafe { c.as_ref() } {
            c.signal::<GlobalRuntime>(());
        }
    }

    pub async fn wait_click(&self) {
        self.on_click.wait().await
    }
}

winio_handle::impl_as_widget!(LinkLabel, label);

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/label.hpp");

        type QWidget = crate::widgets::QWidget;
        type QLabel;
        type QString = crate::common::QString;
        type QtAlignmentFlag = crate::widgets::QtAlignmentFlag;
        type QFont;
        type QImage = crate::platform::QImage;

        unsafe fn new_label(parent: *mut QWidget) -> Result<UniquePtr<QLabel>>;

        unsafe fn label_connect_link_activated(
            w: Pin<&mut QLabel>,
            callback: unsafe fn(*const u8),
            data: *const u8,
        ) -> Result<()>;

        fn alignment(self: &QLabel) -> Result<QtAlignmentFlag>;
        fn setAlignment(self: Pin<&mut QLabel>, flag: QtAlignmentFlag) -> Result<()>;
        fn text(self: &QLabel) -> Result<QString>;
        fn setText(self: Pin<&mut QLabel>, s: &QString) -> Result<()>;
        fn label_set_image(w: Pin<&mut QLabel>, image: &QImage) -> Result<()>;
        fn label_clear_image(w: Pin<&mut QLabel>) -> Result<()>;
        fn font(self: &QLabel) -> Result<&QFont>;

        fn setOpenExternalLinks(self: Pin<&mut QLabel>, v: bool) -> Result<()>;

        fn label_set_font(
            w: Pin<&mut QLabel>,
            family: &str,
            size: f64,
            weight: u16,
            italic: bool,
        ) -> Result<()>;
        fn font_weight_numeric(font: &QFont) -> Result<u16>;

        fn label_elide_end(w: &QLabel) -> Result<bool>;
        fn label_set_elide_end(w: Pin<&mut QLabel>, elide: bool) -> Result<()>;
        fn label_word_wrap(w: &QLabel) -> Result<bool>;
        fn label_set_word_wrap(w: Pin<&mut QLabel>, wrap: bool) -> Result<()>;
        fn label_set_text_color(
            w: Pin<&mut QLabel>,
            has_color: bool,
            r: u8,
            g: u8,
            b: u8,
            a: u8,
        ) -> Result<()>;

        fn family(self: &QFont) -> Result<QString>;
        fn pointSizeF(self: &QFont) -> Result<f64>;
        fn italic(self: &QFont) -> Result<bool>;
    }
}
