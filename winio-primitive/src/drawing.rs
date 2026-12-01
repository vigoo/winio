use euclid::*;
use rgb::RGBA8;

use crate::Modifiers;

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

/// Controls how single-line text is trimmed when it overflows its bounds.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum TextTrimming {
    /// Do not trim overflowing text.
    #[default]
    None,
    /// Trim overflowing text at the end with an ellipsis (`...`).
    EndEllipsis,
}

/// Numeric font weight levels corresponding to CSS / OpenType weights.
#[derive(Debug, Default, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Hash)]
#[repr(u16)]
pub enum FontWeight {
    /// Light (`300`).
    Light    = 300,
    /// Normal / regular (`400`).
    #[default]
    Normal   = 400,
    /// Medium (`500`).
    Medium   = 500,
    /// Semi-bold (`600`).
    SemiBold = 600,
    /// Bold (`700`).
    Bold     = 700,
}

impl FontWeight {
    /// Numeric CSS/OpenType weight (`300`, `400`, `500`, `600`, or `700`).
    pub const fn numeric(self) -> u16 {
        self as u16
    }

    /// Map an arbitrary numeric OpenType weight (`100`..=`900`) to the nearest
    /// [`FontWeight`] bucket.
    pub const fn from_numeric(weight: u16) -> Self {
        if weight < 350 {
            Self::Light
        } else if weight < 450 {
            Self::Normal
        } else if weight < 550 {
            Self::Medium
        } else if weight < 650 {
            Self::SemiBold
        } else {
            Self::Bold
        }
    }

    /// Whether this weight is considered bold (`SemiBold` or `Bold`).
    pub const fn is_bold(self) -> bool {
        matches!(self, Self::SemiBold | Self::Bold)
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
    /// Optional fine-grained font weight. When `None`, falls back to
    /// [`FontWeight::Bold`] if `bold` is `true` and [`FontWeight::Normal`]
    /// otherwise.
    pub weight: Option<FontWeight>,
}

impl Font {
    /// Create a builder.
    pub fn builder() -> FontBuilder {
        FontBuilder::new()
    }

    /// Resolve the effective [`FontWeight`] taking both [`Font::weight`] and
    /// [`Font::bold`] into account.
    pub const fn effective_weight(&self) -> FontWeight {
        match self.weight {
            Some(w) => w,
            None if self.bold => FontWeight::Bold,
            None => FontWeight::Normal,
        }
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
                weight: None,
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
        self.value.weight = None;
        self
    }

    /// Fine-grained [`FontWeight`]. Also updates [`Font::bold`] to match
    /// [`FontWeight::is_bold`].
    pub fn weight(mut self, w: FontWeight) -> Self {
        self.value.weight = Some(w);
        self.value.bold = w.is_bold();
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

/// Standard cursor shapes that can be displayed over a widget.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
#[non_exhaustive]
pub enum CursorShape {
    /// Platform default arrow cursor.
    #[default]
    Default,
    /// Pointing hand (e.g. clickable links/controls).
    Pointer,
    /// Open hand (grabbable/pannable surface).
    OpenHand,
    /// Closed/grabbing hand (active pan/drag).
    ClosedHand,
    /// Precision crosshair.
    Crosshair,
    /// Text I-beam cursor.
    Text,
    /// Horizontal resize (west-east).
    ResizeWE,
    /// Vertical resize (north-south).
    ResizeNS,
    /// Diagonal resize (north-west to south-east).
    ResizeNWSE,
    /// Diagonal resize (north-east to south-west).
    ResizeNESW,
    /// Four-way move cursor.
    Move,
    /// Action forbidden / not allowed.
    NotAllowed,
}

/// A mouse button press or release event in widget-local logical coordinates.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct MouseEvent {
    /// Cursor position in widget-local logical coordinates.
    pub pos: Point,
    /// The mouse button that was pressed or released.
    pub button: MouseButton,
    /// Keyboard modifiers held when the event occurred.
    pub modifiers: Modifiers,
    /// Click count (`1` for single click, `2` for double click, `3` for triple
    /// click, etc.).
    pub click_count: u8,
}

impl MouseEvent {
    /// Create a new [`MouseEvent`].
    #[inline]
    pub const fn new(
        pos: Point,
        button: MouseButton,
        modifiers: Modifiers,
        click_count: u8,
    ) -> Self {
        Self {
            pos,
            button,
            modifiers,
            click_count,
        }
    }
}

/// A mouse movement event in widget-local logical coordinates.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct MouseMoveEvent {
    /// Cursor position in widget-local logical coordinates. May fall outside
    /// `[0, size]` while mouse capture is active.
    pub pos: Point,
    /// Keyboard modifiers held when the event occurred.
    pub modifiers: Modifiers,
}

impl MouseMoveEvent {
    /// Create a new [`MouseMoveEvent`].
    #[inline]
    pub const fn new(pos: Point, modifiers: Modifiers) -> Self {
        Self { pos, modifiers }
    }
}

/// Units of a [`MouseWheelEvent::delta`].
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum WheelDeltaMode {
    /// Discrete scroll lines/notches (typical mouse wheel).
    #[default]
    Lines,
    /// Continuous logical pixels (typical high-precision trackpad / touch
    /// scroll).
    Pixels,
}

/// A mouse wheel or trackpad scroll event in widget-local logical coordinates.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct MouseWheelEvent {
    /// Scroll delta (`x > 0` is right, `y > 0` is up/forward).
    pub delta: Vector,
    /// Whether `delta` is measured in lines or logical pixels.
    pub mode: WheelDeltaMode,
    /// Cursor position in widget-local logical coordinates.
    pub pos: Point,
    /// Keyboard modifiers held when the event occurred.
    pub modifiers: Modifiers,
}

impl MouseWheelEvent {
    /// Create a new [`MouseWheelEvent`].
    #[inline]
    pub const fn new(
        delta: Vector,
        mode: WheelDeltaMode,
        pos: Point,
        modifiers: Modifiers,
    ) -> Self {
        Self {
            delta,
            mode,
            pos,
            modifiers,
        }
    }
}

/// Image resampling filter used when drawing scaled images.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum InterpolationMode {
    /// Point sampling (sharp pixel edges, fastest).
    NearestNeighbor,
    /// Bilinear filtering (smooth, fast default).
    #[default]
    Linear,
    /// High-quality resampling (cubic or best available platform filter).
    HighQuality,
}

/// Options controlling how a drawing image is allocated and stored.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct DrawingImageOptions {
    /// Whether to retain a CPU-side copy of the image pixels.
    ///
    /// Defaults to `true` for backwards compatibility (allowing pixel readback,
    /// drawing into the image via a context, and automatic re-upload across
    /// Direct2D device/target recreation).
    ///
    /// Set to `false` for large display-only textures (such as 24 MP photo
    /// previews) to avoid holding duplicate CPU and GPU/display copies.
    pub retain_cpu_copy: bool,
}

impl Default for DrawingImageOptions {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl DrawingImageOptions {
    /// Create default options (`retain_cpu_copy: true`).
    #[inline]
    pub const fn new() -> Self {
        Self {
            retain_cpu_copy: true,
        }
    }

    /// Configure whether a CPU-side pixel copy is retained.
    #[inline]
    pub const fn with_retain_cpu_copy(mut self, retain_cpu_copy: bool) -> Self {
        self.retain_cpu_copy = retain_cpu_copy;
        self
    }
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

    #[test]
    fn mouse_and_cursor_event_defaults_and_constructors() {
        assert_eq!(CursorShape::default(), CursorShape::Default);
        assert_eq!(WheelDeltaMode::default(), WheelDeltaMode::Lines);

        let mods = Modifiers::SHIFT | Modifiers::CONTROL;
        let down = MouseEvent::new(Point::new(-12.5, 42.0), MouseButton::Right, mods, 2);
        assert_eq!(down.pos, Point::new(-12.5, 42.0));
        assert_eq!(down.button, MouseButton::Right);
        assert_eq!(down.modifiers, mods);
        assert_eq!(down.click_count, 2);

        let mv = MouseMoveEvent::new(Point::new(-5.0, -10.0), Modifiers::ALT);
        assert_eq!(mv.pos.x, -5.0);
        assert_eq!(mv.modifiers, Modifiers::ALT);

        let wheel = MouseWheelEvent::new(
            Vector::new(1.5, -3.0),
            WheelDeltaMode::Pixels,
            Point::new(10.0, 20.0),
            Modifiers::META,
        );
        assert_eq!(wheel.mode, WheelDeltaMode::Pixels);
        assert_eq!(wheel.delta, Vector::new(1.5, -3.0));
        assert_eq!(wheel.pos, Point::new(10.0, 20.0));
        assert_eq!(wheel.modifiers, Modifiers::META);
    }

    #[test]
    fn interpolation_mode_and_image_options_defaults() {
        assert_eq!(InterpolationMode::default(), InterpolationMode::Linear);
        let opts = DrawingImageOptions::default();
        assert!(opts.retain_cpu_copy);
        assert_eq!(opts, DrawingImageOptions::new());
        let gpu_only = DrawingImageOptions::new().with_retain_cpu_copy(false);
        assert!(!gpu_only.retain_cpu_copy);
    }

    #[test]
    fn font_weight_and_text_trimming_defaults() {
        assert_eq!(TextTrimming::default(), TextTrimming::None);
        assert_eq!(FontWeight::default(), FontWeight::Normal);
        assert_eq!(FontWeight::from_numeric(300), FontWeight::Light);
        assert_eq!(FontWeight::from_numeric(400), FontWeight::Normal);
        assert_eq!(FontWeight::from_numeric(500), FontWeight::Medium);
        assert_eq!(FontWeight::from_numeric(600), FontWeight::SemiBold);
        assert_eq!(FontWeight::from_numeric(700), FontWeight::Bold);
        assert!(!FontWeight::Medium.is_bold());
        assert!(FontWeight::SemiBold.is_bold());
        assert!(FontWeight::Bold.is_bold());

        let legacy_bold = FontBuilder::new()
            .family("Inter")
            .size(14.0)
            .bold(true)
            .build();
        assert_eq!(legacy_bold.effective_weight(), FontWeight::Bold);
        assert!(legacy_bold.bold);

        let semibold = FontBuilder::new()
            .family("Inter")
            .size(14.0)
            .weight(FontWeight::SemiBold)
            .build();
        assert_eq!(semibold.effective_weight(), FontWeight::SemiBold);
        assert!(semibold.bold);

        struct DummyFontable(Font);
        impl crate::Failable for DummyFontable {
            type Error = std::convert::Infallible;
        }
        impl crate::Fontable for DummyFontable {
            fn font(&self) -> Result<Font, Self::Error> {
                Ok(self.0.clone())
            }

            fn set_font(&mut self, font: Font) -> Result<(), Self::Error> {
                self.0 = font;
                Ok(())
            }
        }
        let mut dummy = DummyFontable(semibold);
        crate::Fontable::set_font_bold(&mut dummy, false).unwrap();
        assert_eq!(dummy.0.effective_weight(), FontWeight::Normal);
        assert!(!dummy.0.bold);
        crate::Fontable::set_font_bold(&mut dummy, true).unwrap();
        assert_eq!(dummy.0.effective_weight(), FontWeight::Bold);
        assert!(dummy.0.bold);
    }
}
