use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    Color, Failable, Font, Fontable, HAlign, Layoutable, Measurement, Point, Rect, Size,
    TextTrimming, TextWidget, ToolTip, Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
};

/// A read-only text label supporting alignment, trimming, word wrapping, custom
/// fonts, and optional foreground text color.
#[derive(Debug)]
pub struct Label {
    widget: sys::Label,
}

impl Failable for Label {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for Label {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl TextWidget for Label {
    fn text(&self) -> Result<String>;

    fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Fontable for Label {
    fn font(&self) -> Result<Font>;

    fn set_font(&mut self, font: Font) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Label {
    /// The horizontal alignment.
    pub fn halign(&self) -> Result<HAlign>;

    /// Set the horizontal alignment.
    pub fn set_halign(&mut self, align: HAlign) -> Result<()>;

    /// Text trimming mode for single-line overflowing text.
    pub fn trimming(&self) -> Result<TextTrimming>;

    /// Set the text trimming mode for single-line overflowing text.
    ///
    /// ## Platform specific
    /// * Win32: Applies `SS_ENDELLIPSIS` when [`TextTrimming::EndEllipsis`] is
    ///   set and word wrapping is disabled.
    /// * Qt: Elides overflowing single-line text with `Qt::ElideRight`.
    /// * GTK: Sets `Pango::EllipsizeMode::End`.
    /// * AppKit: Sets `NSLineBreakMode::ByTruncatingTail`.
    /// * WinUI: Returns `E_NOTIMPL` for [`TextTrimming::EndEllipsis`] until
    ///   `winio-winui3` binds `Microsoft.UI.Xaml.TextTrimming`.
    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()>;

    /// Whether the label wraps text across multiple lines.
    pub fn word_wrap(&self) -> Result<bool>;

    /// Set whether the label wraps text across multiple lines.
    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()>;

    /// Optional explicit foreground text color, or `None` for the system
    /// default label color.
    pub fn text_color(&self) -> Result<Option<Color>>;

    /// Set an explicit foreground text color, or pass `None` to restore the
    /// system theme default.
    ///
    /// ## Platform specific
    /// * Win32: Uses `COLORREF` (`SetTextColor`), so the alpha channel is
    ///   ignored.
    /// * WinUI: Restores the foreground brush captured before the first custom
    ///   color when reset to `None` (`DependencyObject::ClearValue` is not yet
    ///   bound in `winio-winui3`).
    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()>;

    /// If the label background is transparent.
    #[cfg(win32)]
    pub fn is_transparent(&self) -> Result<bool>;

    /// Set if the label background is transparent.
    #[cfg(win32)]
    pub fn set_transparent(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Visible for Label {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Label {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events of [`Label`].
#[derive(Debug)]
#[non_exhaustive]
pub enum LabelEvent {}

/// Messages of [`Label`].
#[derive(Debug)]
#[non_exhaustive]
pub enum LabelMessage {
    /// Set the rect.
    SetRect(Rect),
    /// Set the visible state.
    SetVisible(bool),
    /// Set the tooltip.
    SetTooltip(String),
    /// Set the text.
    SetText(String),
    /// Set the halign.
    SetHAlign(HAlign),
    /// Set the text trimming mode.
    SetTrimming(TextTrimming),
    /// Set word wrapping.
    SetWordWrap(bool),
    /// Set the optional foreground text color (`None` restores theme default).
    SetTextColor(Option<Color>),
    /// Set the font.
    SetFont(Font),
    /// Set the transparent state.
    #[cfg(win32)]
    SetTransparent(bool),
}

impl Component for Label {
    type Error = Error;
    type Event = LabelEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = LabelMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Label::new(init)?;
        Ok(Self { widget })
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            LabelMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            LabelMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            LabelMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            LabelMessage::SetText(text) => {
                self.set_text(text)?;
                Ok(true)
            }
            LabelMessage::SetHAlign(halign) => {
                self.set_halign(halign)?;
                Ok(true)
            }
            LabelMessage::SetTrimming(trimming) => {
                self.set_trimming(trimming)?;
                Ok(true)
            }
            LabelMessage::SetWordWrap(wrap) => {
                self.set_word_wrap(wrap)?;
                Ok(true)
            }
            LabelMessage::SetTextColor(color) => {
                self.set_text_color(color)?;
                Ok(true)
            }
            LabelMessage::SetFont(font) => {
                self.set_font(font)?;
                Ok(true)
            }
            #[cfg(win32)]
            LabelMessage::SetTransparent(transparent) => {
                self.set_transparent(transparent)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_widget!(Label, widget);
