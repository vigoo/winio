use euclid::*;
use rgb::RGBA8;

/// The logical space.
pub struct LogicalSpace;

/// Logical point.
pub type Point = Point2D<f64, LogicalSpace>;
/// Logical vector.
pub type Vector = Vector2D<f64, LogicalSpace>;
/// Logical size.
pub type Size = Size2D<f64, LogicalSpace>;
/// Logical rectangle.
pub type Rect = euclid::Rect<f64, LogicalSpace>;
/// Logical rectangle box.
pub type RectBox = Box2D<f64, LogicalSpace>;
/// Logical margin.
pub type Margin = SideOffsets2D<f64, LogicalSpace>;
/// Logical rotation.
pub type Rotation = Rotation2D<f64, LogicalSpace, LogicalSpace>;
/// Logical transform.
pub type Transform = Transform2D<f64, LogicalSpace, LogicalSpace>;
/// Angle of vector.
pub type Angle = euclid::Angle<f64>;

/// The relative space, which maps [0.0, 1.0] to the logical space.
pub struct RelativeSpace;

/// Relative point.
pub type RelativePoint = Point2D<f64, RelativeSpace>;
/// Relative vector.
pub type RelativeVector = Vector2D<f64, RelativeSpace>;
/// Relative size.
pub type RelativeSize = Size2D<f64, RelativeSpace>;

/// Transform from the relative space to the logical space.
pub type RelativeToLogical = Transform2D<f64, RelativeSpace, LogicalSpace>;

/// The bitmap space.
pub struct BitmapSpace;

/// Bitmap point.
pub type BitmapPoint = Point2D<usize, BitmapSpace>;
/// Bitmap size.
pub type BitmapSize = Size2D<usize, BitmapSpace>;
/// Bitmap rectangle.
pub type BitmapRect = euclid::Rect<usize, BitmapSpace>;

/// Color theme of application.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[non_exhaustive]
pub enum ColorTheme {
    /// Default light theme.
    Light,
    /// Dark theme.
    Dark,
}

/// Orientation.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Orient {
    /// Horizontal orientation.
    Horizontal,
    /// Vertical orientation.
    Vertical,
}

/// Horizontal alignment.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum HAlign {
    /// Left aligned.
    Left,
    /// Horizontal centered.
    Center,
    /// Right aligned.
    Right,
    /// Fill the horizontal space.
    Stretch,
}

/// Vertical alignment.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum VAlign {
    /// Top aligned.
    Top,
    /// Vertical centered.
    Center,
    /// Bottom aligned.
    Bottom,
    /// Fill the vertical space.
    Stretch,
}

/// Color type.
pub type Color = RGBA8;

/// Semantic system palette colors matching the current OS theme.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct SystemColors {
    /// Primary window background color.
    pub window_background: Color,
    /// Surface/control background color (e.g. input fields, cards, lists).
    pub control_background: Color,
    /// Primary foreground text color.
    pub text: Color,
    /// Secondary / muted text color.
    pub secondary_text: Color,
    /// Disabled text color.
    pub disabled_text: Color,
    /// System accent color.
    pub accent: Color,
    /// Highlight / selection background color.
    pub selection_background: Color,
    /// Foreground text color drawn on top of
    /// [`SystemColors::selection_background`].
    pub selection_text: Color,
    /// Subtle divider / separator color.
    pub separator: Color,
    /// Control border / outline color.
    pub border: Color,
}

impl SystemColors {
    /// Construct a standard light-mode palette using the given accent color.
    pub const fn light_default(accent: Color) -> Self {
        Self {
            window_background: Color::new(0xF3, 0xF3, 0xF3, 0xFF),
            control_background: Color::new(0xFF, 0xFF, 0xFF, 0xFF),
            text: Color::new(0x1A, 0x1A, 0x1A, 0xFF),
            secondary_text: Color::new(0x5F, 0x5F, 0x5F, 0xFF),
            disabled_text: Color::new(0x9A, 0x9A, 0x9A, 0xFF),
            accent,
            selection_background: accent,
            selection_text: contrast_text(accent),
            separator: Color::new(0xE0, 0xE0, 0xE0, 0xFF),
            border: Color::new(0xC8, 0xC8, 0xC8, 0xFF),
        }
    }

    /// Construct a standard dark-mode palette using the given accent color.
    pub const fn dark_default(accent: Color) -> Self {
        Self {
            window_background: Color::new(0x20, 0x20, 0x20, 0xFF),
            control_background: Color::new(0x21, 0x21, 0x21, 0xFF),
            text: Color::new(0xFF, 0xFF, 0xFF, 0xFF),
            secondary_text: Color::new(0xB8, 0xB8, 0xB8, 0xFF),
            disabled_text: Color::new(0x7A, 0x7A, 0x7A, 0xFF),
            accent,
            selection_background: accent,
            selection_text: contrast_text(accent),
            separator: Color::new(0x38, 0x38, 0x38, 0xFF),
            border: Color::new(0x4A, 0x4A, 0x4A, 0xFF),
        }
    }
}

/// Choose a readable foreground color (black or white) for the given background
/// color using BT.601 relative luma.
#[inline]
const fn contrast_text(bg: Color) -> Color {
    // Integer luma threshold: 0.299*R + 0.587*G + 0.114*B >= 140
    let luma = (bg.r as u32 * 299 + bg.g as u32 * 587 + bg.b as u32 * 114) / 1000;
    if luma >= 140 {
        Color::new(0x00, 0x00, 0x00, 0xFF)
    } else {
        Color::new(0xFF, 0xFF, 0xFF, 0xFF)
    }
}

/// Font for widgets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Font {
    /// Font name.
    pub family: String,
    /// Font size.
    pub size: f64,
    /// *Italic*.
    pub italic: bool,
    /// **Bold**.
    pub bold: bool,
}

impl Font {
    /// Create a builder.
    pub fn builder() -> FontBuilder {
        FontBuilder::new()
    }
}

/// Builder of [`Font`].
#[derive(Debug, Clone)]
pub struct FontBuilder {
    value: Font,
}

impl Default for FontBuilder {
    fn default() -> Self {
        Self {
            value: Font {
                family: String::new(),
                size: 0.1,
                italic: false,
                bold: false,
            },
        }
    }
}

impl FontBuilder {
    /// Create a builder for [`Font`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Font name.
    pub fn family(mut self, s: impl AsRef<str>) -> Self {
        self.value.family = s.as_ref().to_string();
        self
    }

    /// Font size.
    pub fn size(mut self, s: f64) -> Self {
        self.value.size = s;
        self
    }

    /// *Italic*.
    pub fn italic(mut self, v: bool) -> Self {
        self.value.italic = v;
        self
    }

    /// **Bold**.
    pub fn bold(mut self, v: bool) -> Self {
        self.value.bold = v;
        self
    }

    /// Build [`Font`].
    pub fn build(self) -> Font {
        self.value
    }
}

/// Represents the mouse button.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum MouseButton {
    /// Left button.
    Left,
    /// Right button.
    Right,
    /// Middle button.
    Middle,
    /// Other buttons.
    Other,
}

/// Tick position choices.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum TickPosition {
    /// No ticks.
    None,
    /// Ticks on the top or left.
    TopLeft,
    /// Ticks on the bottom or right.
    BottomRight,
    /// Ticks on both sides.
    Both,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_colors_light_and_dark_defaults() {
        let dark_accent = Color::new(0x00, 0x5A, 0x9E, 0xFF);
        let light = SystemColors::light_default(dark_accent);
        assert_eq!(light.accent, dark_accent);
        assert_eq!(light.selection_background, dark_accent);
        assert_eq!(light.selection_text, Color::new(0xFF, 0xFF, 0xFF, 0xFF));
        assert!(light.window_background.r > light.text.r);

        let bright_accent = Color::new(0xFF, 0xE0, 0x40, 0xFF);
        let dark = SystemColors::dark_default(bright_accent);
        assert_eq!(dark.accent, bright_accent);
        assert_eq!(dark.selection_background, bright_accent);
        assert_eq!(dark.selection_text, Color::new(0x00, 0x00, 0x00, 0xFF));
        assert!(dark.text.r > dark.window_background.r);
    }

    #[test]
    fn contrast_text_switches_at_luma_threshold() {
        assert_eq!(
            contrast_text(Color::new(0x00, 0x00, 0x00, 0xFF)),
            Color::new(0xFF, 0xFF, 0xFF, 0xFF)
        );
        assert_eq!(
            contrast_text(Color::new(0xFF, 0xFF, 0xFF, 0xFF)),
            Color::new(0x00, 0x00, 0x00, 0xFF)
        );
        assert_eq!(
            contrast_text(Color::new(139, 139, 139, 0xFF)),
            Color::new(0xFF, 0xFF, 0xFF, 0xFF)
        );
        assert_eq!(
            contrast_text(Color::new(140, 140, 140, 0xFF)),
            Color::new(0x00, 0x00, 0x00, 0xFF)
        );
    }
}
