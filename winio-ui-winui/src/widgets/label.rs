use inherit_methods_macro::inherit_methods;
use windows::Win32::Foundation::E_NOTIMPL;
use windows_core::{HSTRING, Interface};
use winio_handle::AsContainer;
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};
use winui3::Microsoft::UI::Xaml::{Controls as MUXC, Media as MUXM, TextWrapping};

use crate::{
    Result, Widget,
    widgets::{Convertible, font_to_text_block, text_block_to_font},
};

#[derive(Debug)]
pub struct Label {
    handle: Widget,
    label: MUXC::TextBlock,
    text_color: Option<Color>,
    default_foreground: Option<MUXM::Brush>,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let label = MUXC::TextBlock::new()?;
        label.SetTextWrapping(TextWrapping::NoWrap)?;
        Ok(Self {
            handle: Widget::new(parent, label.cast()?)?,
            label,
            text_color: None,
            default_foreground: None,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement> {
        let mut measurement = self.handle.measure()?;
        measurement.preferred.width += 1.0;
        measurement.preferred.height += 1.0;
        Ok(measurement)
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String> {
        Ok(self.label.Text()?.to_string_lossy())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.label.SetText(&HSTRING::from(s.as_ref()))?;
        Ok(())
    }

    pub fn halign(&self) -> Result<HAlign> {
        Ok(HAlign::from_native(self.label.TextAlignment()?))
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        self.label.SetTextAlignment(align.to_native())?;
        Ok(())
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        Ok(TextTrimming::None)
    }

    /// `winio-winui3` 0.7.0-alpha.8 does not currently bind
    /// `Microsoft.UI.Xaml.TextTrimming` or `TextBlock::SetTextTrimming`.
    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        match trimming {
            TextTrimming::None => Ok(()),
            TextTrimming::EndEllipsis => Err(E_NOTIMPL.into()),
        }
    }

    pub fn word_wrap(&self) -> Result<bool> {
        Ok(self.label.TextWrapping()? != TextWrapping::NoWrap)
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        self.label.SetTextWrapping(if wrap {
            TextWrapping::Wrap
        } else {
            TextWrapping::NoWrap
        })?;
        Ok(())
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        Ok(self.text_color)
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        match color {
            Some(c) => {
                if self.default_foreground.is_none() {
                    self.default_foreground = self.label.Foreground().ok();
                }
                let brush = MUXM::SolidColorBrush::CreateInstanceWithColor(windows::UI::Color {
                    A: c.a,
                    R: c.r,
                    G: c.g,
                    B: c.b,
                })?;
                self.label.SetForeground(&brush)?;
            }
            None => {
                if let Some(brush) = self.default_foreground.take() {
                    self.label.SetForeground(&brush)?;
                }
            }
        }
        self.text_color = color;
        Ok(())
    }

    pub fn font(&self) -> Result<Font> {
        text_block_to_font(&self.label)
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        font_to_text_block(&self.label, &font)
    }
}

winio_handle::impl_as_widget!(Label, handle);
