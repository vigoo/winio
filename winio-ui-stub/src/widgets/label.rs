use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    Result, Widget,
    registry::{LabelState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Label {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Label,
            Some(parent_id),
            true,
            WidgetExtra::Label(LabelState::default()),
        );
        Ok(Self { handle })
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
        let rec = self.handle.record.borrow();
        let WidgetExtra::Label(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.halign)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Label(l) = &mut rec.extra else {
            unreachable!();
        };
        l.halign = align;
        Ok(())
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Label(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.trimming)
    }

    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Label(l) = &mut rec.extra else {
            unreachable!();
        };
        l.trimming = trimming;
        Ok(())
    }

    pub fn word_wrap(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Label(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.word_wrap)
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Label(l) = &mut rec.extra else {
            unreachable!();
        };
        l.word_wrap = wrap;
        Ok(())
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Label(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.text_color)
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Label(l) = &mut rec.extra else {
            unreachable!();
        };
        l.text_color = color;
        Ok(())
    }

    pub fn font(&self) -> Result<Font> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Label(l) = &rec.extra else {
            unreachable!();
        };
        Ok(l.font.clone())
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Label(l) = &mut rec.extra else {
            unreachable!();
        };
        l.font = font;
        Ok(())
    }
}

winio_handle::impl_as_widget!(Label, handle);
