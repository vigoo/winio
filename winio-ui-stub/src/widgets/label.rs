use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{Result, Widget, not_impl};

#[derive(Debug)]
pub struct Label {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(_parent: impl AsContainer) -> Result<Self> {
        not_impl()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn halign(&self) -> Result<HAlign> {
        not_impl()
    }

    pub fn set_halign(&mut self, _align: HAlign) -> Result<()> {
        not_impl()
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        not_impl()
    }

    pub fn set_trimming(&mut self, _trimming: TextTrimming) -> Result<()> {
        not_impl()
    }

    pub fn word_wrap(&self) -> Result<bool> {
        not_impl()
    }

    pub fn set_word_wrap(&mut self, _wrap: bool) -> Result<()> {
        not_impl()
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        not_impl()
    }

    pub fn set_text_color(&mut self, _color: Option<Color>) -> Result<()> {
        not_impl()
    }

    pub fn font(&self) -> Result<Font> {
        not_impl()
    }

    pub fn set_font(&mut self, _font: Font) -> Result<()> {
        not_impl()
    }
}

winio_handle::impl_as_widget!(Label, handle);
