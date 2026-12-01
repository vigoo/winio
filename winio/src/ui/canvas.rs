use std::borrow::Cow;

use image::DynamicImage;
use winio_primitive::{
    BitmapRect, BitmapSize, Color, DrawingImageOptions, Font, InterpolationMode, Point, Rect,
    RelativePoint, Size, Transform,
};

use crate::{sys, sys::Result};

/// Fills the interior of the drawing shapes.
pub trait Brush: sys::Brush {}

impl<B: sys::Brush> Brush for B {}

/// Draws the outlines of the drawing shapes.
pub trait Pen: sys::Pen {}

impl<P: sys::Pen> Pen for P {}

/// An image that can be drawn on a [`DrawingContext`].
pub struct DrawingImage(pub(crate) sys::DrawingImage);

impl DrawingImage {
    /// Create an empty [`DrawingImage`] with the specified size, in pixels.
    pub fn new(size: BitmapSize) -> Result<Self> {
        let (width, height) = (size.width.max(1), size.height.max(1));
        Ok(DrawingImage(sys::DrawingImage::new(BitmapSize::new(
            width, height,
        ))?))
    }

    /// Size of the image, in pixels.
    pub fn size(&self) -> Result<BitmapSize> {
        self.0.size()
    }

    /// Get the drawing context for the image.
    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        Ok(DrawingContext::new(self.0.context()?))
    }
}

impl TryFrom<&DrawingImage> for DynamicImage {
    type Error = crate::Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        let image = DynamicImage::try_from(&value.0)?;
        Ok(image)
    }
}

impl TryFrom<DrawingImage> for DynamicImage {
    type Error = crate::Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        let image = DynamicImage::try_from(value.0)?;
        Ok(image)
    }
}

/// Provides the drawing operations of a [`Canvas`](crate::widgets::Canvas).
pub struct DrawingContext<'a>(pub(crate) sys::DrawingContext<'a>);

#[inline]
fn fix_rect(mut rect: Rect) -> Rect {
    rect.size = fix_size(rect.size);
    rect
}

#[inline]
fn fix_size(mut size: Size) -> Size {
    size.width = size.width.max(0.1);
    size.height = size.height.max(0.1);
    size
}

#[inline]
fn fix_font(mut font: Font) -> Font {
    font.size = font.size.max(0.1);
    if font.family.is_empty() {
        font.family = "Arial".to_string();
    }
    font
}

impl<'a> DrawingContext<'a> {
    pub(crate) fn new(ctx: sys::DrawingContext<'a>) -> Self {
        Self(ctx)
    }

    /// Close the context manually.
    pub fn close(self) -> Result<()> {
        self.0.close()
    }

    /// Set the transform matrix.
    pub fn set_transform(&mut self, transform: Transform) -> Result<()> {
        self.0.set_transform(transform)
    }

    /// Get the transform matrix.
    pub fn transform(&self) -> Result<Transform> {
        self.0.transform()
    }

    /// Clear the drawing surface to `color`, replacing existing pixels
    /// (including alpha) within the active clip region.
    pub fn clear(&mut self, color: Color) -> Result<()> {
        self.0.clear(color)
    }

    /// Push an axis-aligned clip rectangle onto the clip stack.
    ///
    /// Subsequent drawing operations are clipped to the intersection of the
    /// current clip region and `rect` (in current logical coordinates) until
    /// the matching [`pop_clip`](Self::pop_clip) call.
    pub fn push_clip(&mut self, rect: Rect) -> Result<()> {
        let rect = Rect::new(
            rect.origin,
            Size::new(rect.size.width.max(0.0), rect.size.height.max(0.0)),
        );
        self.0.push_clip(rect)
    }

    /// Pop the most recently pushed clip rectangle from the clip stack.
    ///
    /// Calling `pop_clip` when the clip stack is empty is a no-op.
    pub fn pop_clip(&mut self) -> Result<()> {
        self.0.pop_clip()
    }

    /// Get the current image resampling filter used by
    /// [`draw_image`](Self::draw_image).
    pub fn interpolation_mode(&self) -> InterpolationMode {
        self.0.interpolation_mode()
    }

    /// Set the image resampling filter used by subsequent
    /// [`draw_image`](Self::draw_image) calls.
    ///
    /// Defaults to [`InterpolationMode::Linear`].
    ///
    /// ## Platform specific
    /// * Win32 / WinUI: `NearestNeighbor` uses nearest-neighbor, `Linear` uses
    ///   bilinear, and `HighQuality` uses Direct2D 1.1 high-quality cubic when
    ///   supported by the render target (falling back to linear otherwise).
    /// * AppKit / UIKit: Maps to `CGInterpolationQuality` (`None`, `Default`,
    ///   `High`).
    /// * Qt: Toggles `QPainter::SmoothPixmapTransform` (`false` for
    ///   `NearestNeighbor`, `true` for `Linear` and `HighQuality`).
    /// * GTK: Maps to Cairo `Filter::Nearest`, `Filter::Bilinear`, and
    ///   `Filter::Best`.
    /// * Android: Toggles `Paint::setFilterBitmap`.
    pub fn set_interpolation_mode(&mut self, mode: InterpolationMode) {
        self.0.set_interpolation_mode(mode);
    }

    /// Draw a path.
    pub fn draw_path(&mut self, pen: impl Pen, path: &DrawingPath) -> Result<()> {
        self.0.draw_path(pen, &path.0)
    }

    /// Fill a path.
    pub fn fill_path(&mut self, brush: impl Brush, path: &DrawingPath) -> Result<()> {
        self.0.fill_path(brush, &path.0)
    }

    /// Draw an arc.
    pub fn draw_arc(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.0.draw_arc(pen, fix_rect(rect), start, end)
    }

    /// Draw an arc.
    pub fn draw_pie(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.0.draw_pie(pen, fix_rect(rect), start, end)
    }

    /// Fill a pie.
    pub fn fill_pie(&mut self, brush: impl Brush, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.0.fill_pie(brush, fix_rect(rect), start, end)
    }

    /// Draw an ellipse.
    pub fn draw_ellipse(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.0.draw_ellipse(pen, fix_rect(rect))
    }

    /// Fill an ellipse.
    pub fn fill_ellipse(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.0.fill_ellipse(brush, fix_rect(rect))
    }

    /// Draw a line.
    pub fn draw_line(&mut self, pen: impl Pen, start: Point, end: Point) -> Result<()> {
        self.0.draw_line(pen, start, end)
    }

    /// Draw a rectangle.
    pub fn draw_rect(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        self.0.draw_rect(pen, fix_rect(rect))
    }

    /// Fill a rectangle.
    pub fn fill_rect(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        self.0.fill_rect(brush, fix_rect(rect))
    }

    /// Draw a rounded rectangle.
    pub fn draw_round_rect(&mut self, pen: impl Pen, rect: Rect, round: Size) -> Result<()> {
        self.0.draw_round_rect(pen, fix_rect(rect), round)
    }

    /// Fill a rounded rectangle.
    pub fn fill_round_rect(&mut self, brush: impl Brush, rect: Rect, round: Size) -> Result<()> {
        self.0.fill_round_rect(brush, fix_rect(rect), round)
    }

    /// Draw a string.
    pub fn draw_str(
        &mut self,
        brush: impl Brush,
        font: Font,
        anchor: RelativePoint,
        pos: Point,
        text: impl AsRef<str>,
    ) -> Result<()> {
        self.0
            .draw_str(brush, fix_font(font), anchor, pos, text.as_ref())
    }

    /// Measure string size.
    pub fn measure_str(&self, font: Font, text: &str) -> Result<Size> {
        self.0.measure_str(fix_font(font), text)
    }

    /// Create a [`DrawingContext`]-compatible image from [`DynamicImage`].
    pub fn create_image(&self, image: DynamicImage) -> Result<DrawingImage> {
        self.create_image_with_options(image, DrawingImageOptions::default())
    }

    /// Create a [`DrawingContext`]-compatible image from [`DynamicImage`].
    pub fn create_image_from_ref(&self, image: &DynamicImage) -> Result<DrawingImage> {
        self.create_image_from_ref_with_options(image, DrawingImageOptions::default())
    }

    /// Create a [`DrawingContext`]-compatible image from [`DynamicImage`] with
    /// explicit allocation options.
    ///
    /// ## Platform specific
    /// * Win32 / WinUI: When `options.retain_cpu_copy` is `false`, pixels are
    ///   uploaded directly to an `ID2D1Bitmap` without retaining an
    ///   `IWICBitmap` copy. Subsequent readback (`TryFrom<DrawingImage>`),
    ///   [`DrawingImage::context`], or drawing onto a different/recreated
    ///   render target returns an error (check
    ///   [`ErrorExt::is_device_lost`](crate::ui::ErrorExt::is_device_lost) for
    ///   device loss).
    /// * AppKit / UIKit: When `options.retain_cpu_copy` is `false`, pixel
    ///   memory is transferred directly to `CGDataProvider` without keeping a
    ///   second Rust copy; readback and [`DrawingImage::context`] return an
    ///   error.
    /// * Qt / GTK / Android: Uses a single compact 32-bit premultiplied buffer
    ///   for 8-bit images with no extra CPU duplicate.
    pub fn create_image_with_options(
        &self,
        image: DynamicImage,
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        Ok(DrawingImage(
            self.0
                .create_image_with_options(Cow::Owned(image), options)?,
        ))
    }

    /// Create a [`DrawingContext`]-compatible image from a borrowed
    /// [`DynamicImage`] with explicit allocation options.
    pub fn create_image_from_ref_with_options(
        &self,
        image: &DynamicImage,
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        Ok(DrawingImage(self.0.create_image_with_options(
            Cow::Borrowed(image),
            options,
        )?))
    }

    /// Create a [`DrawingContext`]-compatible image directly from packed
    /// straight-alpha RGBA8 bytes (`width * height * 4` bytes) without
    /// constructing an intermediate [`DynamicImage`].
    ///
    /// Returns an error if `width == 0`, `height == 0`, or `pixels.len()` is
    /// smaller than `width * height * 4`.
    pub fn create_image_from_rgba_bytes(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        Ok(DrawingImage(self.0.create_image_from_rgba_bytes(
            width, height, pixels, options,
        )?))
    }

    /// Draw a [`DrawingImage`].
    ///
    /// - `rect`: Destination region on the canvas where the image will be
    ///   drawn.
    /// - `clip`: If specified, only the selected portion of the image, in
    ///   pixels, is rendered.
    pub fn draw_image(
        &mut self,
        image: &DrawingImage,
        rect: Rect,
        clip: Option<BitmapRect>,
    ) -> Result<()> {
        self.0.draw_image(&image.0, fix_rect(rect), clip)
    }

    /// Create [`DrawingPathBuilder`].
    pub fn create_path_builder(&self, start: Point) -> Result<DrawingPathBuilder> {
        Ok(DrawingPathBuilder(self.0.create_path_builder(start)?))
    }
}

/// A sequence of line and curve segments, which forms a complex shape for
/// filling or stroking.
pub struct DrawingPath(sys::DrawingPath);

/// Builder for [`DrawingPath`].
pub struct DrawingPathBuilder(sys::DrawingPathBuilder);

impl DrawingPathBuilder {
    /// Line from current point to the target point.
    pub fn add_line(&mut self, p: Point) -> Result<()> {
        self.0.add_line(p)?;
        Ok(())
    }

    /// Add arc. A line will be created implicitly if the start point is not the
    /// current point.
    pub fn add_arc(
        &mut self,
        center: Point,
        radius: Size,
        start: f64,
        end: f64,
        clockwise: bool,
    ) -> Result<()> {
        self.0
            .add_arc(center, fix_size(radius), start, end, clockwise)?;
        Ok(())
    }

    /// Add a cubic Bezier curve.
    pub fn add_bezier(&mut self, p1: Point, p2: Point, p3: Point) -> Result<()> {
        self.0.add_bezier(p1, p2, p3)?;
        Ok(())
    }

    /// Build [`DrawingPath`].
    pub fn build(self, close: bool) -> Result<DrawingPath> {
        Ok(DrawingPath(self.0.build(close)?))
    }
}
