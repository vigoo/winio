use gtk4::{
    glib::object::Cast,
    pango::{AttrColor, AttrFontDesc, AttrInt, AttrList, EllipsizeMode, FontDescription, WrapMode},
    prelude::WidgetExt,
};
use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    Result,
    widgets::{Widget, desc_to_font, font_desc_from_attrs, font_to_desc},
};

#[derive(Debug)]
pub struct Label {
    widget: gtk4::Label,
    handle: Widget,
    custom_font: Option<FontDescription>,
    text_color: Option<Color>,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = gtk4::Label::new(None);
        let handle = Widget::new(parent, unsafe { widget.clone().unsafe_cast() })?;
        Ok(Self {
            widget,
            handle,
            custom_font: None,
            text_color: None,
        })
    }

    fn rebuild_attrs(&self) {
        let attr_list = AttrList::new();
        if let Some(desc) = &self.custom_font {
            attr_list.insert(AttrFontDesc::new(desc));
        }
        if let Some(color) = self.text_color {
            attr_list.insert(AttrColor::new_foreground(
                u16::from(color.r) * 257,
                u16::from(color.g) * 257,
                u16::from(color.b) * 257,
            ));
            if color.a < 255 {
                // Pango treats alpha == 0 as unset (fully opaque); clamp to 1..=65535.
                attr_list.insert(AttrInt::new_foreground_alpha(
                    (u16::from(color.a) * 257).max(1),
                ));
            }
        }
        self.widget.set_attributes(Some(&attr_list));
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

    pub fn text(&self) -> Result<String> {
        Ok(self.widget.text().to_string())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.widget.set_text(s.as_ref());
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn halign(&self) -> Result<HAlign> {
        let align = self.widget.xalign();
        let align = if align == 0.0 {
            HAlign::Left
        } else if align == 1.0 {
            HAlign::Right
        } else {
            HAlign::Center
        };
        Ok(align)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let align = match align {
            HAlign::Left => 0.0,
            HAlign::Right => 1.0,
            _ => 0.5,
        };
        self.widget.set_xalign(align);
        Ok(())
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        Ok(match self.widget.ellipsize() {
            EllipsizeMode::End => TextTrimming::EndEllipsis,
            _ => TextTrimming::None,
        })
    }

    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        self.widget.set_ellipsize(match trimming {
            TextTrimming::None => EllipsizeMode::None,
            TextTrimming::EndEllipsis => EllipsizeMode::End,
        });
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn word_wrap(&self) -> Result<bool> {
        Ok(self.widget.wraps())
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        self.widget.set_wrap(wrap);
        self.widget.set_wrap_mode(WrapMode::WordChar);
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        Ok(self.text_color)
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        self.text_color = color;
        self.rebuild_attrs();
        Ok(())
    }

    pub fn font(&self) -> Result<Font> {
        let desc = font_desc_from_attrs(self.widget.attributes().as_ref())
            .or_else(|| self.widget.pango_context().font_description())
            .unwrap_or_default();
        Ok(desc_to_font(&desc))
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        self.custom_font = Some(font_to_desc(&font));
        self.rebuild_attrs();
        self.handle.reset_measurement();
        Ok(())
    }
}

winio_handle::impl_as_widget!(Label, handle);
