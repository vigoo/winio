use inherit_methods_macro::inherit_methods;
use jni::objects::Global;
use winio_handle::{AsContainer, impl_as_widget};
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};

use crate::{
    BaseWidget, JCharSequenceExt, Result, current_activity,
    java::android::{
        content::res::ColorStateList, text::TextUtilsTruncateAt, view::gravity,
        widget::TextView as ATextView,
    },
    vm_exec,
    widgets::{font_to_text_view, text_view_to_font},
};

#[derive(Debug)]
pub struct Label {
    inner: BaseWidget<ATextView<'static>>,
    trimming: TextTrimming,
    word_wrap: bool,
    text_color: Option<Color>,
    default_colors: Global<ColorStateList<'static>>,
}

#[inherit_methods(from = "self.inner")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        vm_exec(|env| {
            let act = current_activity(env)?;
            let widget = ATextView::new(env, act)?;
            let inner = BaseWidget::new_with_env(env, parent.as_container(), widget)?;
            inner.set_gravity(env, gravity::CENTER_VERTICAL | gravity::LEFT)?;
            inner.set_single_line(env, true)?;
            let text_colors = inner.get_text_colors(env)?;
            let default_colors = env.new_global_ref(text_colors)?;
            Ok(Self {
                inner,
                trimming: TextTrimming::None,
                word_wrap: false,
                text_color: None,
                default_colors,
            })
        })
    }

    fn apply_text_layout(&self) -> Result<()> {
        vm_exec(|env| {
            self.inner.set_single_line(env, !self.word_wrap)?;
            self.inner
                .set_max_lines(env, if self.word_wrap { i32::MAX } else { 1 })?;
            match self.trimming {
                TextTrimming::None => {
                    self.inner
                        .set_ellipsize(env, &TextUtilsTruncateAt::null())?;
                }
                TextTrimming::EndEllipsis => {
                    let end = env.new_string("END")?;
                    let truncate = TextUtilsTruncateAt::value_of(env, &end)?;
                    self.inner.set_ellipsize(env, &truncate)?;
                }
            }
            Ok(())
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, visible: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String> {
        vm_exec(move |env| Ok(self.inner.get_text(env)?.try_to_string(env)?))
    }

    pub fn set_text(&mut self, text: impl AsRef<str>) -> Result<()> {
        vm_exec(move |env| {
            let text = env.new_string(&text)?;
            self.inner.set_text(env, text)?;
            Ok(())
        })
    }

    pub fn halign(&self) -> Result<HAlign> {
        let gravity = vm_exec(|env| self.inner.get_gravity(env))?;
        if gravity & gravity::CENTER_HORIZONTAL != 0 {
            Ok(HAlign::Center)
        } else if gravity & gravity::FILL_HORIZONTAL == gravity::FILL_HORIZONTAL {
            Ok(HAlign::Stretch)
        } else if gravity & gravity::RIGHT != 0 {
            Ok(HAlign::Right)
        } else {
            Ok(HAlign::Left)
        }
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        let gravity = match align {
            HAlign::Left => gravity::LEFT,
            HAlign::Center => gravity::CENTER_HORIZONTAL,
            HAlign::Right => gravity::RIGHT,
            HAlign::Stretch => gravity::FILL_HORIZONTAL,
        } | gravity::CENTER_VERTICAL;
        vm_exec(|env| {
            self.inner.set_gravity(env, gravity)?;
            Ok(())
        })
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
        vm_exec(|env| {
            match color {
                Some(c) => {
                    let argb = ((c.a as u32) << 24)
                        | ((c.r as u32) << 16)
                        | ((c.g as u32) << 8)
                        | (c.b as u32);
                    self.inner.set_text_color(env, argb as i32)?;
                }
                None => {
                    self.inner.set_text_color_list(env, &self.default_colors)?;
                }
            }
            Ok(())
        })
    }

    pub fn font(&self) -> Result<Font> {
        vm_exec(|env| text_view_to_font(env, &self.inner))
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        vm_exec(|env| font_to_text_view(env, &self.inner, &font))
    }
}

impl_as_widget!(Label, inner);
