use inherit_methods_macro::inherit_methods;
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSColor, NSFont, NSLineBreakMode, NSTextAlignment, NSTextField};
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    Result, catch,
    widgets::{Widget, font_to_nsfont, nsfont_to_font},
};

#[derive(Debug)]
pub struct Label {
    handle: Widget,
    view: Retained<NSTextField>,
    trimming: TextTrimming,
    word_wrap: bool,
    text_color: Option<Color>,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();

        catch(|| unsafe {
            let view = NSTextField::new(parent.as_app_kit().mtm());
            view.setBezeled(false);
            view.setDrawsBackground(false);
            view.setEditable(false);
            view.setSelectable(false);
            view.setUsesSingleLineMode(true);
            view.setMaximumNumberOfLines(1);
            view.setLineBreakMode(NSLineBreakMode::ByClipping);
            if let Some(cell) = view.cell() {
                cell.setWraps(false);
                cell.setTruncatesLastVisibleLine(false);
            }
            let handle = Widget::from_nsview(parent, Retained::cast_unchecked(view.clone()))?;

            Ok(Self {
                handle,
                view,
                trimming: TextTrimming::None,
                word_wrap: false,
                text_color: None,
            })
        })
        .flatten()
    }

    fn apply_text_layout(&self) -> Result<()> {
        catch(|| {
            if self.word_wrap {
                self.view.setUsesSingleLineMode(false);
                self.view.setMaximumNumberOfLines(0);
                self.view.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
                if let Some(cell) = self.view.cell() {
                    cell.setWraps(true);
                    cell.setTruncatesLastVisibleLine(self.trimming == TextTrimming::EndEllipsis);
                }
            } else {
                self.view.setUsesSingleLineMode(true);
                self.view.setMaximumNumberOfLines(1);
                let mode = match self.trimming {
                    TextTrimming::None => NSLineBreakMode::ByClipping,
                    TextTrimming::EndEllipsis => NSLineBreakMode::ByTruncatingTail,
                };
                self.view.setLineBreakMode(mode);
                if let Some(cell) = self.view.cell() {
                    cell.setWraps(false);
                    cell.setTruncatesLastVisibleLine(self.trimming == TextTrimming::EndEllipsis);
                }
            }
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement> {
        let measurement = self.handle.measure()?;
        let mut preferred = measurement.preferred;
        preferred.width += 8.0;
        let mut minimum = measurement.minimum;
        if self.trimming == TextTrimming::EndEllipsis || self.word_wrap {
            minimum.width = 0.0;
        }
        Ok(Measurement::new(preferred, minimum))
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn halign(&self) -> Result<HAlign> {
        let align = catch(|| self.view.alignment())?;
        let align = match align {
            NSTextAlignment::Right => HAlign::Right,
            NSTextAlignment::Center => HAlign::Center,
            NSTextAlignment::Justified => HAlign::Stretch,
            _ => HAlign::Left,
        };
        Ok(align)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let align = match align {
            HAlign::Left => NSTextAlignment::Left,
            HAlign::Center => NSTextAlignment::Center,
            HAlign::Right => NSTextAlignment::Right,
            HAlign::Stretch => NSTextAlignment::Justified,
        };
        catch(|| self.view.setAlignment(align))
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        Ok(self.trimming)
    }

    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        self.trimming = trimming;
        self.apply_text_layout()
    }

    pub fn word_wrap(&self) -> Result<bool> {
        Ok(self.word_wrap)
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        self.word_wrap = wrap;
        self.apply_text_layout()
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        Ok(self.text_color)
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        self.text_color = color;
        catch(|| match color {
            Some(c) => {
                let ns_color = NSColor::colorWithSRGBRed_green_blue_alpha(
                    c.r as f64 / 255.0,
                    c.g as f64 / 255.0,
                    c.b as f64 / 255.0,
                    c.a as f64 / 255.0,
                );
                self.view.setTextColor(Some(&ns_color));
            }
            None => {
                self.view.setTextColor(Some(&NSColor::labelColor()));
            }
        })
    }

    pub fn font(&self) -> Result<Font> {
        catch(|| {
            let font = self
                .view
                .font()
                .unwrap_or_else(|| NSFont::systemFontOfSize(NSFont::systemFontSize()));
            nsfont_to_font(&font)
        })
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        catch(|| {
            let font = font_to_nsfont(&font);
            self.view.setFont(Some(&*font));
        })
    }
}

winio_handle::impl_as_widget!(Label, handle);
