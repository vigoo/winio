use inherit_methods_macro::inherit_methods;
use objc2::{MainThreadOnly, rc::Retained};
use objc2_foundation::NSString;
use objc2_ui_kit::{NSLineBreakMode, NSTextAlignment, UIColor, UIFont, UILabel};
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    Result, catch,
    widgets::{Widget, font_to_uifont, uifont_to_font},
};

#[derive(Debug)]
pub struct Label {
    handle: Widget,
    view: Retained<UILabel>,
    trimming: TextTrimming,
    word_wrap: bool,
    text_color: Option<Color>,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();

        catch(|| unsafe {
            let view = UILabel::new(parent.as_ui_kit().mtm());
            view.setNumberOfLines(1);
            view.setLineBreakMode(NSLineBreakMode::ByClipping);
            let handle = Widget::from_uiview(parent, Retained::cast_unchecked(view.clone()))?;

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
                self.view.setNumberOfLines(0);
                self.view.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
            } else {
                self.view.setNumberOfLines(1);
                let mode = match self.trimming {
                    TextTrimming::None => NSLineBreakMode::ByClipping,
                    TextTrimming::EndEllipsis => NSLineBreakMode::ByTruncatingTail,
                };
                self.view.setLineBreakMode(mode);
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

    pub fn text(&self) -> Result<String> {
        catch(|| crate::from_nsstring(&self.view.text().unwrap_or_default()))
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        let ns = NSString::from_str(s.as_ref());
        catch(|| self.view.setText(Some(&ns)))
    }

    pub fn halign(&self) -> Result<HAlign> {
        let align = catch(|| self.view.textAlignment())?;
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
        catch(|| self.view.setTextAlignment(align))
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
        catch(|| unsafe {
            match color {
                Some(c) => {
                    let ui_color = UIColor::colorWithRed_green_blue_alpha(
                        c.r as f64 / 255.0,
                        c.g as f64 / 255.0,
                        c.b as f64 / 255.0,
                        c.a as f64 / 255.0,
                    );
                    self.view.setTextColor(Some(&ui_color));
                }
                None => {
                    self.view.setTextColor(Some(&UIColor::labelColor()));
                }
            }
        })
    }

    pub fn font(&self) -> Result<Font> {
        catch(|| {
            let font = self
                .view
                .font()
                .unwrap_or_else(|| UIFont::systemFontOfSize(UIFont::systemFontSize()));
            uifont_to_font(&font)
        })
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        catch(|| unsafe {
            let font = font_to_uifont(&font);
            self.view.setFont(Some(&*font));
        })
    }
}

winio_handle::impl_as_widget!(Label, handle);
