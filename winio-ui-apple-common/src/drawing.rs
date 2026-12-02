use std::{
    borrow::Cow,
    ffi::c_void,
    fmt::{self, Debug},
    io, mem,
    ptr::{NonNull, null, null_mut},
    rc::Rc,
};

use compio_log::error;
use image::{DynamicImage, RgbaImage};
use objc2_core_foundation::{
    CFDictionary, CFMutableArray, CFMutableAttributedString, CFNumber, CFRange, CFRetained,
    CGAffineTransform, kCFAllocatorDefault,
};
use objc2_core_graphics::{
    CGAffineTransformIsIdentity, CGAffineTransformMake, CGBitmapContextCreate,
    CGBitmapContextCreateImage, CGBitmapInfo, CGBlendMode, CGColor, CGColorRenderingIntent,
    CGColorSpace, CGContext, CGDataProvider, CGGradient, CGGradientDrawingOptions, CGImage,
    CGImageAlphaInfo, CGInterpolationQuality, CGMutablePath, CGPath, kCGColorWhite,
};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontSymbolicTraits, CTFramesetter, kCTFontAttributeName,
    kCTFontTraitsAttribute, kCTFontWeightTrait, kCTForegroundColorAttributeName,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use winio_primitive::{
    BitmapRect, BitmapSize, BrushPen, Color, DrawingImageOptions, Font, FontWeight, GradientStop,
    InterpolationMode, LinearGradientBrush, Point, RadialGradientBrush, Rect, RelativePoint, Size,
    SolidColorBrush, Transform,
};

use crate::{CanvasState, Error, Result, TollFreeBridge};

#[inline]
pub fn from_cgsize(size: NSSize) -> Size {
    Size::new(size.width, size.height)
}

#[inline]
pub fn to_cgsize(size: Size) -> NSSize {
    NSSize::new(size.width, size.height)
}

#[inline]
pub fn to_cgrect(rect: Rect) -> NSRect {
    NSRect::new(to_cgpoint(rect.origin), to_cgsize(rect.size))
}

#[inline]
pub fn from_cgrect(rect: NSRect) -> Rect {
    Rect::new(from_cgpoint(rect.origin), from_cgsize(rect.size))
}

#[inline]
pub fn to_cgpoint(p: Point) -> NSPoint {
    NSPoint::new(p.x, p.y)
}

#[inline]
pub fn from_cgpoint(p: NSPoint) -> Point {
    Point::new(p.x, p.y)
}

#[inline]
pub fn transform_rect(s: Size, rect: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(rect.origin.x, s.height - rect.size.height - rect.origin.y),
        to_cgsize(rect.size),
    )
}

#[inline]
pub fn transform_cgrect(s: Size, rect: NSRect) -> Rect {
    Rect::new(
        Point::new(rect.origin.x, s.height - rect.size.height - rect.origin.y),
        from_cgsize(rect.size),
    )
}

#[inline]
pub fn transform_point(s: Size, p: Point) -> NSPoint {
    NSPoint::new(p.x, s.height - p.y)
}

#[inline]
pub fn transform_cgpoint(s: Size, p: NSPoint) -> Point {
    Point::new(p.x, s.height - p.y)
}

#[doc(hidden)]
pub struct DrawActionContext<'a> {
    pub context: &'a CGContext,
    pub transform: Option<CGAffineTransform>,
    pub clips: Vec<(NSRect, Option<CGAffineTransform>)>,
    pub interpolation: InterpolationMode,
    pub factor: f64,
}

#[doc(hidden)]
pub trait DrawAction: Debug {
    fn set_width(&mut self, width: f64) {
        let _ = width;
    }

    fn ignores_transform(&self) -> bool {
        false
    }

    fn draw(&self, ctx: &mut DrawActionContext);
}

pub(crate) fn draw_rect(actions: &[Box<dyn DrawAction>], context: &CGContext, factor: f64) {
    let mut ctx = DrawActionContext {
        context,
        transform: None,
        clips: Vec::new(),
        interpolation: InterpolationMode::Linear,
        factor,
    };
    for action in actions {
        CGContext::save_g_state(Some(ctx.context));
        for (clip_rect, clip_transform) in &ctx.clips {
            if clip_rect.size.width <= 0.0 || clip_rect.size.height <= 0.0 {
                CGContext::clip_to_rect(Some(ctx.context), NSRect::ZERO);
            } else if let Some(t) = clip_transform {
                let path = unsafe { CGPath::with_rect(*clip_rect, t) };
                CGContext::add_path(Some(ctx.context), Some(&path));
                CGContext::clip(Some(ctx.context));
            } else {
                CGContext::clip_to_rect(Some(ctx.context), *clip_rect);
            }
        }
        let quality = match ctx.interpolation {
            InterpolationMode::NearestNeighbor => CGInterpolationQuality::None,
            InterpolationMode::Linear => CGInterpolationQuality::Default,
            InterpolationMode::HighQuality => CGInterpolationQuality::High,
        };
        CGContext::set_interpolation_quality(Some(ctx.context), quality);
        if !action.ignores_transform()
            && let Some(transform) = &ctx.transform
        {
            CGContext::concat_ctm(Some(ctx.context), *transform);
        }
        action.draw(&mut ctx);
        CGContext::restore_g_state(Some(ctx.context));
    }
}

#[derive(Debug)]
struct DrawActionPath {
    path: CFRetained<CGPath>,
    color: CFRetained<CGColor>,
    width: Option<f64>,
}

impl DrawActionPath {
    fn new(path: CFRetained<CGPath>, color: CFRetained<CGColor>, width: Option<f64>) -> Self {
        Self { path, color, width }
    }
}

impl DrawAction for DrawActionPath {
    fn set_width(&mut self, width: f64) {
        self.width = Some(width);
    }

    fn draw(&self, ctx: &mut DrawActionContext) {
        CGContext::add_path(Some(ctx.context), Some(&self.path));
        if let Some(width) = self.width {
            CGContext::set_stroke_color_with_color(Some(ctx.context), Some(&self.color));
            CGContext::set_line_width(Some(ctx.context), width);
            CGContext::stroke_path(Some(ctx.context));
        } else {
            CGContext::set_fill_color_with_color(Some(ctx.context), Some(&self.color));
            CGContext::fill_path(Some(ctx.context));
        }
    }
}

#[derive(Debug)]
struct DrawActionGradient<G: Gradient> {
    path: CFRetained<CGPath>,
    inner: G,
    width: Option<f64>,
}

impl<G: Gradient> DrawActionGradient<G> {
    fn new(path: CFRetained<CGPath>, inner: G, width: Option<f64>) -> Self {
        Self { path, inner, width }
    }
}

impl<G: Gradient> DrawAction for DrawActionGradient<G> {
    fn set_width(&mut self, width: f64) {
        self.width = Some(width);
    }

    fn draw(&self, ctx: &mut DrawActionContext) {
        CGContext::add_path(Some(ctx.context), Some(&self.path));
        if let Some(width) = self.width {
            CGContext::set_line_width(Some(ctx.context), width);
            CGContext::replace_path_with_stroked_path(Some(ctx.context));
        }
        CGContext::clip(Some(ctx.context));
        self.inner.draw(ctx.context);
    }
}

#[derive(Debug)]
struct DrawActionText {
    framesetter: CFRetained<CTFramesetter>,
    rect: NSRect,
}

impl DrawActionText {
    fn new(framesetter: CFRetained<CTFramesetter>, rect: NSRect) -> Self {
        Self { framesetter, rect }
    }
}

impl DrawAction for DrawActionText {
    fn draw(&self, ctx: &mut DrawActionContext) {
        let text_path = unsafe { CGPath::with_rect(self.rect, null()) };
        let frame = unsafe { self.framesetter.frame(CFRange::new(0, 0), &text_path, None) };
        unsafe { frame.draw(ctx.context) };
    }
}

#[derive(Debug)]
struct DrawActionGradientText<G: Gradient> {
    framesetter: CFRetained<CTFramesetter>,
    inner: G,
    rect: NSRect,
}

impl<G: Gradient> DrawActionGradientText<G> {
    fn new(framesetter: CFRetained<CTFramesetter>, inner: G, rect: NSRect) -> Self {
        Self {
            framesetter,
            inner,
            rect,
        }
    }
}

impl<G: Gradient> DrawAction for DrawActionGradientText<G> {
    fn draw(&self, ctx: &mut DrawActionContext) {
        let colorspace = CGColorSpace::new_device_gray();
        let mask = match unsafe {
            CGBitmapContextCreate(
                null_mut(),
                (self.rect.size.width * ctx.factor) as _,
                (self.rect.size.height * ctx.factor) as _,
                8,
                (self.rect.size.width * ctx.factor) as _,
                colorspace.as_deref(),
                0,
            )
        } {
            Some(context) => context,
            None => {
                error!("Cannot create CGBitmapContext");
                return;
            }
        };

        let text_path =
            unsafe { CGPath::with_rect(NSRect::new(NSPoint::ZERO, self.rect.size), null()) };
        let frame = unsafe { self.framesetter.frame(CFRange::new(0, 0), &text_path, None) };

        CGContext::scale_ctm(Some(&mask), ctx.factor, ctx.factor);
        unsafe { frame.draw(&mask) };

        let mask_image = CGBitmapContextCreateImage(Some(&mask));
        CGContext::clip_to_mask(Some(ctx.context), self.rect, mask_image.as_deref());
        self.inner.draw(ctx.context);
    }
}

#[derive(Debug)]
struct DrawActionImage {
    image: DrawingImage,
    rect: NSRect,
    clip: Option<NSRect>,
}

impl DrawActionImage {
    fn new(image: DrawingImage, rect: NSRect, clip: Option<NSRect>) -> Self {
        Self { image, rect, clip }
    }
}

impl DrawAction for DrawActionImage {
    fn draw(&self, ctx: &mut DrawActionContext) {
        let cg_image = self.image.cgimage();
        let clip = if let Some(clip) = self.clip {
            CGContext::clip_to_rect(Some(ctx.context), self.rect);
            clip
        } else {
            to_cgrect(Rect::from_size(Size::new(
                self.image.size.width as f64,
                self.image.size.height as f64,
            )))
        };
        let scalex = self.rect.size.width / clip.size.width;
        let scaley = self.rect.size.height / clip.size.height;
        let real_rect = NSRect::new(
            NSPoint::new(
                self.rect.origin.x - clip.origin.x * scalex,
                self.rect.origin.y - clip.origin.y * scaley,
            ),
            NSSize::new(
                self.image.size.width as f64 * scalex,
                self.image.size.height as f64 * scaley,
            ),
        );
        CGContext::draw_image(Some(ctx.context), real_rect, Some(cg_image));
    }
}

#[derive(Debug)]
struct DrawActionTransform {
    transform: CGAffineTransform,
}

impl DrawActionTransform {
    fn new(transform: CGAffineTransform) -> Self {
        Self { transform }
    }
}

impl DrawAction for DrawActionTransform {
    fn draw(&self, ctx: &mut DrawActionContext) {
        if CGAffineTransformIsIdentity(self.transform) {
            ctx.transform = None;
        } else {
            ctx.transform = Some(self.transform);
        }
    }
}

#[derive(Debug)]
struct DrawActionClear {
    color: CFRetained<CGColor>,
    rect: NSRect,
}

impl DrawAction for DrawActionClear {
    fn ignores_transform(&self) -> bool {
        true
    }

    fn draw(&self, ctx: &mut DrawActionContext) {
        CGContext::set_blend_mode(Some(ctx.context), CGBlendMode::Copy);
        CGContext::set_fill_color_with_color(Some(ctx.context), Some(&self.color));
        CGContext::fill_rect(Some(ctx.context), self.rect);
    }
}

#[derive(Debug)]
struct DrawActionPushClip {
    rect: NSRect,
}

impl DrawAction for DrawActionPushClip {
    fn draw(&self, ctx: &mut DrawActionContext) {
        ctx.clips.push((self.rect, ctx.transform));
    }
}

#[derive(Debug)]
struct DrawActionPopClip;

impl DrawAction for DrawActionPopClip {
    fn draw(&self, ctx: &mut DrawActionContext) {
        ctx.clips.pop();
    }
}

#[derive(Debug)]
struct DrawActionInterpolation {
    mode: InterpolationMode,
}

impl DrawAction for DrawActionInterpolation {
    fn draw(&self, ctx: &mut DrawActionContext) {
        ctx.interpolation = self.mode;
    }
}

trait Gradient: Debug {
    fn draw(&self, context: &CGContext);
}

#[derive(Debug)]
struct LinearGradient {
    gradient: CFRetained<CGGradient>,
    start_point: NSPoint,
    end_point: NSPoint,
}

impl LinearGradient {
    fn new(b: &LinearGradientBrush, rect: NSRect) -> Result<Self> {
        let gradient = create_gradient(&b.stops)?;
        Ok(Self {
            gradient,
            start_point: real_point(b.start, rect),
            end_point: real_point(b.end, rect),
        })
    }
}

impl Gradient for LinearGradient {
    fn draw(&self, context: &CGContext) {
        CGContext::draw_linear_gradient(
            Some(context),
            Some(&self.gradient),
            self.start_point,
            self.end_point,
            CGGradientDrawingOptions::all(),
        );
    }
}

#[derive(Debug)]
struct RadialGradient {
    gradient: CFRetained<CGGradient>,
    start_center: NSPoint,
    start_radius: f64,
    end_center: NSPoint,
    end_radius: f64,
}

impl RadialGradient {
    fn new(b: &RadialGradientBrush, rect: NSRect) -> Result<Self> {
        let gradient = create_gradient(&b.stops)?;
        Ok(Self {
            gradient,
            start_center: real_point(b.origin, rect),
            start_radius: 0.0,
            end_center: real_point(b.center, rect),
            end_radius: (b.radius.width * rect.size.width).max(b.radius.height * rect.size.height),
        })
    }
}

impl Gradient for RadialGradient {
    fn draw(&self, context: &CGContext) {
        CGContext::draw_radial_gradient(
            Some(context),
            Some(&self.gradient),
            self.start_center,
            self.start_radius,
            self.end_center,
            self.end_radius,
            CGGradientDrawingOptions::all(),
        );
    }
}

pub fn create_attr_str(
    font: &Font,
    color: &CGColor,
    text: &str,
) -> Result<CFRetained<CFMutableAttributedString>> {
    unsafe {
        let mut fontdes = CTFontDescriptor::with_name_and_size(
            NSString::from_str(&font.family).bridge(),
            font.size,
        );

        let weight = font.effective_weight();
        if font.weight.is_some() {
            let ct_weight = match weight {
                FontWeight::Light => -0.4,
                FontWeight::Normal => 0.0,
                FontWeight::Medium => 0.23,
                FontWeight::SemiBold => 0.3,
                FontWeight::Bold => 0.4,
            };
            let weight_num = CFNumber::new_cgfloat(ct_weight);
            let traits_dict = CFDictionary::from_slices(&[kCTFontWeightTrait], &[&*weight_num]);
            let attrs_dict = CFDictionary::from_slices(&[kCTFontTraitsAttribute], &[&*traits_dict]);
            fontdes = fontdes.copy_with_attributes(attrs_dict.bridge());
        }
        let mut traits = CTFontSymbolicTraits::empty();
        if font.italic {
            traits |= CTFontSymbolicTraits::TraitItalic;
        }
        if font.weight.is_none() && weight.is_bold() {
            traits |= CTFontSymbolicTraits::TraitBold;
        }
        if !traits.is_empty() {
            fontdes = fontdes
                .copy_with_symbolic_traits(traits, traits)
                .unwrap_or(fontdes);
        }

        let nfont = CTFont::with_font_descriptor(&fontdes, font.size, null());

        let astr =
            CFMutableAttributedString::new(kCFAllocatorDefault, 0).ok_or(Error::NullPointer)?;
        let text = NSString::from_str(text);
        CFMutableAttributedString::replace_string(
            Some(&astr),
            CFRange::new(0, 0),
            Some(text.bridge()),
        );
        CFMutableAttributedString::set_attribute(
            Some(&astr),
            CFRange::new(0, text.length() as _),
            Some(kCTFontAttributeName),
            Some(&nfont),
        );
        CFMutableAttributedString::set_attribute(
            Some(&astr),
            CFRange::new(0, text.length() as _),
            Some(kCTForegroundColorAttributeName),
            Some(color),
        );
        Ok(astr)
    }
}

fn to_cgcolor(c: Color) -> CFRetained<CGColor> {
    CGColor::new_generic_rgb(
        c.r as f64 / 255.0,
        c.g as f64 / 255.0,
        c.b as f64 / 255.0,
        c.a as f64 / 255.0,
    )
}

fn real_point(p: RelativePoint, rect: NSRect) -> NSPoint {
    let p = NSPoint::new(p.x, 1.0 - p.y);
    NSPoint::new(
        rect.origin.x + rect.size.width * p.x,
        rect.origin.y + rect.size.height * p.y,
    )
}

/// Drawing brush.
pub trait Brush {
    #[doc(hidden)]
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>>;

    #[doc(hidden)]
    fn text_color(&self) -> Result<CFRetained<CGColor>>;

    #[doc(hidden)]
    fn create_text_action(
        &self,
        framesetter: CFRetained<CTFramesetter>,
        rect: NSRect,
    ) -> Result<Box<dyn DrawAction>>;
}

impl<B: Brush> Brush for &'_ B {
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>> {
        (**self).create_action(path)
    }

    fn text_color(&self) -> Result<CFRetained<CGColor>> {
        (**self).text_color()
    }

    fn create_text_action(
        &self,
        framesetter: CFRetained<CTFramesetter>,
        rect: NSRect,
    ) -> Result<Box<dyn DrawAction>> {
        (**self).create_text_action(framesetter, rect)
    }
}

impl Brush for SolidColorBrush {
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>> {
        Ok(Box::new(DrawActionPath::new(
            path,
            to_cgcolor(self.color),
            None,
        )))
    }

    fn text_color(&self) -> Result<CFRetained<CGColor>> {
        Ok(to_cgcolor(self.color))
    }

    fn create_text_action(
        &self,
        framesetter: CFRetained<CTFramesetter>,
        rect: NSRect,
    ) -> Result<Box<dyn DrawAction>> {
        Ok(Box::new(DrawActionText::new(framesetter, rect)))
    }
}

fn create_gradient(stops: &[GradientStop]) -> Result<CFRetained<CGGradient>> {
    let colors = CFMutableArray::<CGColor>::with_capacity(stops.len());
    let mut locs = Vec::with_capacity(stops.len());
    for stop in stops {
        let cgcolor = to_cgcolor(stop.color);
        colors.append(cgcolor.as_ref());
        locs.push(stop.pos)
    }
    unsafe {
        CGGradient::with_colors(None, Some(colors.bridge()), locs.as_ptr())
            .ok_or(Error::NullPointer)
    }
}

impl Brush for LinearGradientBrush {
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>> {
        let rect = CGPath::bounding_box(Some(&path));
        Ok(Box::new(DrawActionGradient::new(
            path,
            LinearGradient::new(self, rect)?,
            None,
        )))
    }

    fn text_color(&self) -> Result<CFRetained<CGColor>> {
        unsafe { CGColor::constant_color(Some(kCGColorWhite)).ok_or(Error::NullPointer) }
    }

    fn create_text_action(
        &self,
        framesetter: CFRetained<CTFramesetter>,
        rect: NSRect,
    ) -> Result<Box<dyn DrawAction>> {
        Ok(Box::new(DrawActionGradientText::new(
            framesetter,
            LinearGradient::new(self, rect)?,
            rect,
        )))
    }
}

impl Brush for RadialGradientBrush {
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>> {
        let rect = CGPath::bounding_box(Some(&path));
        Ok(Box::new(DrawActionGradient::new(
            path,
            RadialGradient::new(self, rect)?,
            None,
        )))
    }

    fn text_color(&self) -> Result<CFRetained<CGColor>> {
        unsafe { CGColor::constant_color(Some(kCGColorWhite)).ok_or(Error::NullPointer) }
    }

    fn create_text_action(
        &self,
        framesetter: CFRetained<CTFramesetter>,
        rect: NSRect,
    ) -> Result<Box<dyn DrawAction>> {
        Ok(Box::new(DrawActionGradientText::new(
            framesetter,
            RadialGradient::new(self, rect)?,
            rect,
        )))
    }
}

/// Drawing pen.
pub trait Pen {
    #[doc(hidden)]
    fn brush(&self) -> &dyn Brush;
    #[doc(hidden)]
    fn width(&self) -> f64;

    #[doc(hidden)]
    fn create_action(&self, path: CFRetained<CGPath>) -> Result<Box<dyn DrawAction>> {
        let mut action = self.brush().create_action(path)?;
        action.set_width(self.width());
        Ok(action)
    }
}

impl<P: Pen> Pen for &'_ P {
    fn brush(&self) -> &dyn Brush {
        (**self).brush()
    }

    fn width(&self) -> f64 {
        (**self).width()
    }
}

impl<B: Brush> Pen for BrushPen<B> {
    fn brush(&self) -> &dyn Brush {
        &self.brush
    }

    fn width(&self) -> f64 {
        self.width
    }
}

#[derive(Clone)]
pub struct DrawingImage {
    image: CFRetained<CGImage>,
    size: BitmapSize,
    data: Option<Rc<Vec<u8>>>,
}

impl fmt::Debug for DrawingImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DrawingImage")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

unsafe extern "C-unwind" fn release_boxed_pixels(
    info: *mut c_void,
    _data: NonNull<c_void>,
    size: usize,
) {
    if !info.is_null() {
        let _ =
            unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(info.cast::<u8>(), size)) };
    }
}

/// Build a `CGImage` directly from owned premultiplied RGBA8 pixels without
/// retaining a separate Rust copy.
fn cgimage_from_owned_premultiplied_rgba8(
    data: Vec<u8>,
    width: usize,
    height: usize,
) -> Result<CFRetained<CGImage>> {
    let bytes_per_row = width.checked_mul(4).ok_or(Error::NullPointer)?;
    let boxed: Box<[u8]> = data.into_boxed_slice();
    let len = boxed.len();
    let ptr = Box::into_raw(boxed) as *mut u8;
    let Some(provider) = (unsafe {
        CGDataProvider::with_data(ptr.cast(), ptr.cast(), len, Some(release_boxed_pixels))
    }) else {
        let _ = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
        return Err(Error::NullPointer);
    };
    let space = CGColorSpace::new_device_rgb().ok_or(Error::NullPointer)?;
    let bitmap_info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            bytes_per_row,
            Some(&space),
            bitmap_info,
            Some(&provider),
            null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
        .ok_or(Error::NullPointer)
    }
}

/// Premultiply the alpha channel of RGBA pixels.
fn premultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = pixel[3] as u16;
        if a == 0 {
            pixel[0] = 0;
            pixel[1] = 0;
            pixel[2] = 0;
        } else if a != 255 {
            pixel[0] = ((pixel[0] as u16 * a + 127) / 255) as u8;
            pixel[1] = ((pixel[1] as u16 * a + 127) / 255) as u8;
            pixel[2] = ((pixel[2] as u16 * a + 127) / 255) as u8;
        }
    }
}

/// Unpremultiply the alpha channel of RGBA pixels.
fn unpremultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = pixel[3] as u16;
        if a != 0 && a != 255 {
            pixel[0] = ((pixel[0] as u16 * 255 + a / 2) / a).min(255) as u8;
            pixel[1] = ((pixel[1] as u16 * 255 + a / 2) / a).min(255) as u8;
            pixel[2] = ((pixel[2] as u16 * 255 + a / 2) / a).min(255) as u8;
        }
    }
}

/// Create a premultiplied RGBA bitmap context over `data`.
///
/// `data` must stay alive while the context is used.
fn create_context(data: &mut [u8], width: usize, height: usize) -> Result<CFRetained<CGContext>> {
    let space = CGColorSpace::new_device_rgb();
    let context = unsafe {
        CGBitmapContextCreate(
            data.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            space.as_deref(),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    };
    context.ok_or(Error::NullPointer)
}

impl DrawingImage {
    /// Create an empty image filled with transparent pixels.
    pub fn new(size: BitmapSize) -> Result<Self> {
        let mut data = vec![0; size.width * size.height * 4];
        let context = create_context(&mut data, size.width, size.height)?;
        let image = CGBitmapContextCreateImage(Some(&context)).ok_or(Error::NullPointer)?;
        Ok(Self {
            image,
            size,
            data: Some(Rc::new(data)),
        })
    }

    pub fn from_image(image: Cow<'_, DynamicImage>) -> Result<Self> {
        Self::from_image_with_options(image, DrawingImageOptions::default())
    }

    pub fn from_image_with_options(
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<Self> {
        let width = image.width();
        let height = image.height();
        if width == 0 || height == 0 {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions must be non-zero",
            )));
        }
        let size = BitmapSize::new(width as usize, height as usize);
        let mut data = match image {
            Cow::Owned(DynamicImage::ImageRgba8(image)) => image.into_raw(),
            Cow::Borrowed(DynamicImage::ImageRgba8(image)) => image.as_raw().clone(),
            Cow::Owned(image) => image.into_rgba8().into_raw(),
            Cow::Borrowed(image) => image.to_rgba8().into_raw(),
        };
        premultiply_rgba8(&mut data);
        if options.retain_cpu_copy {
            let context = create_context(&mut data, width as _, height as _)?;
            let image = CGBitmapContextCreateImage(Some(&context)).ok_or(Error::NullPointer)?;
            Ok(Self {
                image,
                size,
                data: Some(Rc::new(data)),
            })
        } else {
            let image = cgimage_from_owned_premultiplied_rgba8(data, width as _, height as _)?;
            Ok(Self {
                image,
                size,
                data: None,
            })
        }
    }

    pub fn from_rgba_bytes(
        width: u32,
        height: u32,
        pixels: &[u8],
        options: DrawingImageOptions,
    ) -> Result<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| {
                Error::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "image dimensions overflow",
                ))
            })?;
        if width == 0 || height == 0 || pixels.len() < expected {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid RGBA image dimensions or buffer length",
            )));
        }
        let size = BitmapSize::new(width as usize, height as usize);
        let mut data = pixels[..expected].to_vec();
        premultiply_rgba8(&mut data);
        if options.retain_cpu_copy {
            let context = create_context(&mut data, width as _, height as _)?;
            let image = CGBitmapContextCreateImage(Some(&context)).ok_or(Error::NullPointer)?;
            Ok(Self {
                image,
                size,
                data: Some(Rc::new(data)),
            })
        } else {
            let image = cgimage_from_owned_premultiplied_rgba8(data, width as _, height as _)?;
            Ok(Self {
                image,
                size,
                data: None,
            })
        }
    }

    /// Get the drawing context, which draws into a private copy of the image.
    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let Some(ref stored) = self.data else {
            return Err(Error::NotSupported);
        };
        let width = self.size.width;
        let height = self.size.height;
        let mut data = stored.as_ref().clone();
        let context = create_context(&mut data, width, height)?;
        Ok(DrawingContext::new_image(
            Size::new(width as f64, height as f64),
            self,
            data,
            context,
        ))
    }

    pub fn size(&self) -> Result<BitmapSize> {
        Ok(self.size)
    }

    pub fn cgimage(&self) -> &CGImage {
        &self.image
    }

    fn to_dynamic_image(&self) -> Result<DynamicImage> {
        let Some(ref stored) = self.data else {
            return Err(Error::NotSupported);
        };
        let width = self.size.width;
        let height = self.size.height;
        let mut data = stored.as_ref().clone();
        unpremultiply_rgba8(&mut data);
        Ok(DynamicImage::ImageRgba8(
            RgbaImage::from_raw(width as u32, height as u32, data).expect("invalid image buffer"),
        ))
    }
}

impl TryFrom<&DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        value.to_dynamic_image()
    }
}

impl TryFrom<DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        value.to_dynamic_image()
    }
}

/// The owner of a [`DrawingContext`], which supplies the geometry of the
/// drawing surface and renders the recorded actions.
///
/// The geometry methods default to the AppKit convention of flipping the
/// logical coordinates into a y-up space. Backends with a different convention
/// override the methods that differ.
pub trait ContextOwner {
    /// Create a path for an arc (or a pie, if `pie` is `true`).
    fn path_arc(
        &self,
        size: Size,
        rect: Rect,
        start: f64,
        end: f64,
        pie: bool,
    ) -> CFRetained<CGMutablePath> {
        common_path_arc(size, rect, start, end, pie)
    }

    /// Create a path for an ellipse.
    fn path_ellipse(&self, size: Size, rect: Rect) -> CFRetained<CGPath> {
        common_path_ellipse(size, rect)
    }

    /// Create a path for a line.
    fn path_line(&self, size: Size, start: Point, end: Point) -> CFRetained<CGMutablePath> {
        common_path_line(size, start, end)
    }

    /// Create a path for a rectangle.
    fn path_rect(&self, size: Size, rect: Rect) -> CFRetained<CGPath> {
        common_path_rect(size, rect)
    }

    /// Create a path for a rounded rectangle.
    fn path_round_rect(&self, size: Size, rect: Rect, round: Size) -> CFRetained<CGPath> {
        common_path_round_rect(size, rect, round)
    }

    /// Lay out `text` and return the framesetter with its rect in the drawing
    /// space.
    fn text_frame(
        &self,
        size: Size,
        font: Font,
        color: &CGColor,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<(CFRetained<CTFramesetter>, NSRect)> {
        common_text_frame(size, font, color, anchor, pos, text)
    }

    /// The source rectangle of `clip` in the drawing space.
    fn image_clip(&self, image_size: Size, clip: BitmapRect) -> NSRect {
        common_image_clip(image_size, clip)
    }

    /// The drawing state that buffers the recorded actions.
    fn canvas_state(&self) -> &CanvasState;

    /// The scale factor the recorded actions should be drawn with.
    fn draw_factor(&self) -> f64;

    /// Requests a redraw of the canvas.
    fn refresh(&mut self) -> Result<()>;
}

enum Target<'a> {
    Canvas(&'a mut dyn ContextOwner),
    Image {
        image: &'a mut DrawingImage,
        // Drop `context` before `data` so `CGContext` never holds a dangling
        // pointer into freed bitmap memory on error or unwind.
        context: CFRetained<CGContext>,
        data: Vec<u8>,
    },
}

/// Provides the drawing operations of a `Canvas`.
///
/// All recorded geometry is transformed into a y-up space (the
/// `transform_rect`/`transform_point` helpers flip the logical coordinates).
/// AppKit views are not flipped, so their contexts render the actions
/// directly; UIKit views are flipped by `setTransform(scale(1, -1))` while
/// their contexts are y-down, which renders the same y-up actions upright.
/// Image contexts draw the actions on a raw, y-up bitmap context.
pub struct DrawingContext<'a> {
    size: Size,
    actions: Vec<Box<dyn DrawAction>>,
    transform: Transform,
    interpolation_mode: InterpolationMode,
    clip_depth: usize,
    ended: bool,
    target: Target<'a>,
}

impl Drop for DrawingContext<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.end() {
            error!("Error dropping DrawingContext: {e:?}");
        }
    }
}

impl<'a> DrawingContext<'a> {
    pub fn new(size: Size, owner: &'a mut dyn ContextOwner) -> Self {
        let actions = owner.canvas_state().take_buffer();
        Self {
            size,
            actions,
            transform: Transform::identity(),
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            ended: false,
            target: Target::Canvas(owner),
        }
    }

    fn new_image(
        size: Size,
        image: &'a mut DrawingImage,
        data: Vec<u8>,
        context: CFRetained<CGContext>,
    ) -> Self {
        Self {
            size,
            actions: Vec::new(),
            transform: Transform::identity(),
            interpolation_mode: InterpolationMode::Linear,
            clip_depth: 0,
            ended: false,
            target: Target::Image {
                image,
                data,
                context,
            },
        }
    }

    fn end(&mut self) -> Result<()> {
        if self.ended {
            return Ok(());
        }
        self.ended = true;
        match &mut self.target {
            Target::Canvas(owner) => {
                owner
                    .canvas_state()
                    .end_draw(mem::take(&mut self.actions), owner.draw_factor());
                owner.refresh()
            }
            Target::Image {
                image,
                data,
                context,
            } => {
                draw_rect(&self.actions, context, 1.0);
                image.image =
                    CGBitmapContextCreateImage(Some(&*context)).ok_or(Error::NullPointer)?;
                // The image may share the bitmap data with the context, so keep
                // it alive in the image.
                image.data = Some(Rc::new(mem::take(data)));
                Ok(())
            }
        }
    }

    pub fn close(mut self) -> Result<()> {
        self.end()
    }

    pub fn set_transform(&mut self, transform: Transform) -> Result<()> {
        self.transform = transform;
        // All recorded geometry and clip rects are pre-flipped from winio's
        // top-left Y-down logical space into CoreGraphics bottom-left Y-up
        // space via F(x, y) = (x, H - y). Conjugate `transform` by F so
        // T_cg = F * T * F transforms Y-up coordinates identically to T in
        // Y-down space.
        let h = self.size.height;
        self.actions
            .push(Box::new(DrawActionTransform::new(CGAffineTransform {
                a: transform.m11,
                b: -transform.m12,
                c: -transform.m21,
                d: transform.m22,
                tx: transform.m31 + transform.m21 * h,
                ty: h * (1.0 - transform.m22) - transform.m32,
            })));
        Ok(())
    }

    pub fn transform(&self) -> Result<Transform> {
        Ok(self.transform)
    }

    pub fn clear(&mut self, color: Color) -> Result<()> {
        let rect = to_cgrect(Rect::from_size(self.size));
        self.actions.push(Box::new(DrawActionClear {
            color: to_cgcolor(color),
            rect,
        }));
        Ok(())
    }

    pub fn push_clip(&mut self, rect: Rect) -> Result<()> {
        let rect = Rect::new(
            rect.origin,
            Size::new(rect.size.width.max(0.0), rect.size.height.max(0.0)),
        );
        self.actions.push(Box::new(DrawActionPushClip {
            rect: transform_rect(self.size, rect),
        }));
        self.clip_depth += 1;
        Ok(())
    }

    pub fn pop_clip(&mut self) -> Result<()> {
        if self.clip_depth > 0 {
            self.actions.push(Box::new(DrawActionPopClip));
            self.clip_depth -= 1;
        }
        Ok(())
    }

    pub fn interpolation_mode(&self) -> InterpolationMode {
        self.interpolation_mode
    }

    pub fn set_interpolation_mode(&mut self, mode: InterpolationMode) {
        self.interpolation_mode = mode;
        self.actions
            .push(Box::new(DrawActionInterpolation { mode }));
    }

    fn draw(&mut self, pen: impl Pen, path: CFRetained<CGPath>) -> Result<()> {
        self.actions.push(pen.create_action(path)?);
        Ok(())
    }

    fn fill(&mut self, brush: impl Brush, path: CFRetained<CGPath>) -> Result<()> {
        self.actions.push(brush.create_action(path)?);
        Ok(())
    }

    pub fn draw_path(&mut self, pen: impl Pen, path: &DrawingPath) -> Result<()> {
        self.draw(pen, path.0.clone())
    }

    pub fn fill_path(&mut self, brush: impl Brush, path: &DrawingPath) -> Result<()> {
        self.fill(brush, path.0.clone())
    }

    pub fn draw_arc(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        let path = self.path_arc(rect, start, end, false);
        self.draw(pen, unsafe { CFRetained::cast_unchecked(path) })
    }

    pub fn draw_pie(&mut self, pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        let path = self.path_arc(rect, start, end, true);
        self.draw(pen, unsafe { CFRetained::cast_unchecked(path) })
    }

    pub fn fill_pie(&mut self, brush: impl Brush, rect: Rect, start: f64, end: f64) -> Result<()> {
        let path = self.path_arc(rect, start, end, true);
        self.fill(brush, unsafe { CFRetained::cast_unchecked(path) })
    }

    pub fn draw_ellipse(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        let path = self.path_ellipse(rect);
        self.draw(pen, path)
    }

    pub fn fill_ellipse(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        let path = self.path_ellipse(rect);
        self.fill(brush, path)
    }

    pub fn draw_line(&mut self, pen: impl Pen, start: Point, end: Point) -> Result<()> {
        let path = self.path_line(start, end);
        self.draw(pen, unsafe { CFRetained::cast_unchecked(path) })
    }

    pub fn draw_rect(&mut self, pen: impl Pen, rect: Rect) -> Result<()> {
        let path = self.path_rect(rect);
        self.draw(pen, path)
    }

    pub fn fill_rect(&mut self, brush: impl Brush, rect: Rect) -> Result<()> {
        let path = self.path_rect(rect);
        self.fill(brush, path)
    }

    pub fn draw_round_rect(&mut self, pen: impl Pen, rect: Rect, round: Size) -> Result<()> {
        let path = self.path_round_rect(rect, round);
        self.draw(pen, path)
    }

    pub fn fill_round_rect(&mut self, brush: impl Brush, rect: Rect, round: Size) -> Result<()> {
        let path = self.path_round_rect(rect, round);
        self.fill(brush, path)
    }

    pub fn draw_str(
        &mut self,
        brush: impl Brush,
        font: Font,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<()> {
        let color = brush.text_color()?;
        let (framesetter, rect) = self.text_frame(font, &color, anchor, pos, text)?;
        self.actions
            .push(brush.create_text_action(framesetter, rect)?);
        Ok(())
    }

    pub fn measure_str(&self, font: Font, text: &str) -> Result<Size> {
        let color =
            unsafe { CGColor::constant_color(Some(kCGColorWhite)).ok_or(Error::NullPointer) }?;
        Ok(from_cgsize(
            self.text_frame(font, &color, RelativePoint::zero(), Point::zero(), text)?
                .1
                .size,
        ))
    }

    pub fn create_image(&self, image: Cow<'_, DynamicImage>) -> Result<DrawingImage> {
        self.create_image_with_options(image, DrawingImageOptions::default())
    }

    pub fn create_image_with_options(
        &self,
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        DrawingImage::from_image_with_options(image, options)
    }

    pub fn create_image_from_rgba_bytes(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        DrawingImage::from_rgba_bytes(width, height, pixels, options)
    }

    pub fn draw_image(
        &mut self,
        image: &DrawingImage,
        rect: Rect,
        clip: Option<BitmapRect>,
    ) -> Result<()> {
        let rect = transform_rect(self.size, rect);
        let clip = match clip {
            Some(clip) => {
                let image_size = image.size()?;
                let image_size = Size::new(image_size.width as f64, image_size.height as f64);
                Some(self.image_clip(image_size, clip))
            }
            None => None,
        };
        self.actions
            .push(Box::new(DrawActionImage::new(image.clone(), rect, clip)));
        Ok(())
    }

    pub fn create_path_builder(&self, start: Point) -> Result<DrawingPathBuilder> {
        Ok(DrawingPathBuilder::new(self.size, start))
    }

    fn path_arc(&self, rect: Rect, start: f64, end: f64, pie: bool) -> CFRetained<CGMutablePath> {
        match &self.target {
            Target::Canvas(owner) => owner.path_arc(self.size, rect, start, end, pie),
            Target::Image { .. } => common_path_arc(self.size, rect, start, end, pie),
        }
    }

    fn path_ellipse(&self, rect: Rect) -> CFRetained<CGPath> {
        match &self.target {
            Target::Canvas(owner) => owner.path_ellipse(self.size, rect),
            Target::Image { .. } => common_path_ellipse(self.size, rect),
        }
    }

    fn path_line(&self, start: Point, end: Point) -> CFRetained<CGMutablePath> {
        match &self.target {
            Target::Canvas(owner) => owner.path_line(self.size, start, end),
            Target::Image { .. } => common_path_line(self.size, start, end),
        }
    }

    fn path_rect(&self, rect: Rect) -> CFRetained<CGPath> {
        match &self.target {
            Target::Canvas(owner) => owner.path_rect(self.size, rect),
            Target::Image { .. } => common_path_rect(self.size, rect),
        }
    }

    fn path_round_rect(&self, rect: Rect, round: Size) -> CFRetained<CGPath> {
        match &self.target {
            Target::Canvas(owner) => owner.path_round_rect(self.size, rect, round),
            Target::Image { .. } => common_path_round_rect(self.size, rect, round),
        }
    }

    fn text_frame(
        &self,
        font: Font,
        color: &CGColor,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<(CFRetained<CTFramesetter>, NSRect)> {
        match &self.target {
            Target::Canvas(owner) => owner.text_frame(self.size, font, color, anchor, pos, text),
            Target::Image { .. } => common_text_frame(self.size, font, color, anchor, pos, text),
        }
    }

    fn image_clip(&self, image_size: Size, clip: BitmapRect) -> NSRect {
        match &self.target {
            Target::Canvas(owner) => owner.image_clip(image_size, clip),
            Target::Image { .. } => common_image_clip(image_size, clip),
        }
    }
}

pub struct DrawingPath(CFRetained<CGPath>);

pub struct DrawingPathBuilder {
    size: Size,
    path: CFRetained<CGMutablePath>,
}

impl DrawingPathBuilder {
    fn new(size: Size, start: Point) -> Self {
        unsafe {
            let path = CGMutablePath::new();
            let p = transform_point(size, start);
            CGMutablePath::move_to_point(Some(&path), null(), p.x, p.y);
            Self { size, path }
        }
    }

    pub fn add_line(&mut self, p: Point) -> Result<()> {
        let p = transform_point(self.size, p);
        unsafe {
            CGMutablePath::add_line_to_point(Some(&self.path), null(), p.x, p.y);
        }
        Ok(())
    }

    pub fn add_arc(
        &mut self,
        center: Point,
        radius: Size,
        start: f64,
        end: f64,
        clockwise: bool,
    ) -> Result<()> {
        let startp = Point::new(
            center.x + radius.width * start.cos(),
            center.y + radius.height * start.sin(),
        );

        let rate = radius.height / radius.width;
        let transform = CGAffineTransformMake(1.0, 0.0, 0.0, rate, 0.0, 0.0);

        self.add_line(startp)?;
        let center = transform_point(self.size, center);
        unsafe {
            CGMutablePath::add_arc(
                Some(&self.path),
                &transform,
                center.x,
                center.y / rate,
                radius.width,
                -start,
                -end,
                clockwise,
            );
        }
        Ok(())
    }

    pub fn add_bezier(&mut self, p1: Point, p2: Point, p3: Point) -> Result<()> {
        let p1 = transform_point(self.size, p1);
        let p2 = transform_point(self.size, p2);
        let p3 = transform_point(self.size, p3);
        unsafe {
            CGMutablePath::add_curve_to_point(
                Some(&self.path),
                null(),
                p1.x,
                p1.y,
                p2.x,
                p2.y,
                p3.x,
                p3.y,
            );
        }
        Ok(())
    }

    pub fn build(self, close: bool) -> Result<DrawingPath> {
        unsafe {
            if close {
                CGMutablePath::close_subpath(Some(&self.path));
            }
            Ok(DrawingPath(CFRetained::cast_unchecked(self.path)))
        }
    }
}

fn common_text_frame(
    size: Size,
    font: Font,
    color: &CGColor,
    anchor: RelativePoint,
    pos: Point,
    text: &str,
) -> Result<(CFRetained<CTFramesetter>, NSRect)> {
    let (framesetter, rect) = common_measure_str(font, color, anchor, pos, text, size)?;
    Ok((framesetter, transform_rect(size, rect)))
}

fn common_image_clip(image_size: Size, clip: BitmapRect) -> NSRect {
    transform_rect(
        image_size,
        Rect::new(
            Point::new(clip.origin.x as f64, clip.origin.y as f64),
            Size::new(clip.size.width as f64, clip.size.height as f64),
        ),
    )
}

fn common_path_arc(
    s: Size,
    rect: Rect,
    start: f64,
    end: f64,
    pie: bool,
) -> CFRetained<CGMutablePath> {
    let radius = rect.size / 2.0;
    let centerp = Point::new(rect.origin.x + radius.width, rect.origin.y + radius.height);
    let startp = Point::new(
        centerp.x + radius.width * start.cos(),
        centerp.y + radius.height * start.sin(),
    );

    let rate = radius.height / radius.width;
    let transform = CGAffineTransformMake(1.0, 0.0, 0.0, rate, 0.0, 0.0);

    unsafe {
        let path = CGMutablePath::new();
        let centerp = transform_point(s, centerp);
        let startp = transform_point(s, startp);
        if pie {
            CGMutablePath::move_to_point(Some(&path), null(), centerp.x, centerp.y);
            CGMutablePath::add_line_to_point(Some(&path), null(), startp.x, startp.y / rate);
        } else {
            CGMutablePath::move_to_point(Some(&path), null(), startp.x, startp.y);
        }
        CGMutablePath::add_arc(
            Some(&path),
            &transform,
            centerp.x,
            centerp.y / rate,
            radius.width,
            -start,
            -end,
            true,
        );
        if pie {
            CGMutablePath::close_subpath(Some(&path));
        }
        path
    }
}

fn common_path_ellipse(s: Size, rect: Rect) -> CFRetained<CGPath> {
    let rect = transform_rect(s, rect);
    unsafe { CGPath::with_ellipse_in_rect(rect, null()) }
}

fn common_path_line(s: Size, start: Point, end: Point) -> CFRetained<CGMutablePath> {
    unsafe {
        let path = CGMutablePath::new();
        let p = transform_point(s, start);
        CGMutablePath::move_to_point(Some(&path), null(), p.x, p.y);
        let p = transform_point(s, end);
        CGMutablePath::add_line_to_point(Some(&path), null(), p.x, p.y);
        path
    }
}

fn common_path_rect(s: Size, rect: Rect) -> CFRetained<CGPath> {
    let rect = transform_rect(s, rect);
    unsafe { CGPath::with_rect(rect, null()) }
}

fn common_path_round_rect(s: Size, rect: Rect, round: Size) -> CFRetained<CGPath> {
    let rect = transform_rect(s, rect);
    unsafe { CGPath::with_rounded_rect(rect, round.width, round.height, null()) }
}

fn common_measure_str(
    font: Font,
    color: &CGColor,
    anchor: RelativePoint,
    pos: Point,
    text: &str,
    bound: Size,
) -> Result<(CFRetained<CTFramesetter>, Rect)> {
    let astr = create_attr_str(&font, color, text)?;
    let framesetter = unsafe { CTFramesetter::with_attributed_string(&astr) };
    let size = from_cgsize(unsafe {
        framesetter.suggest_frame_size_with_constraints(
            CFRange::new(0, 0),
            None,
            NSSize::new(bound.width, bound.height + font.size),
            null_mut(),
        )
    });
    let x = pos.x - size.width * anchor.x;
    let y = pos.y - size.height * anchor.y;
    Ok((framesetter, Rect::new(Point::new(x, y), size)))
}

#[cfg(test)]
mod tests {
    use winio_primitive::{
        BitmapSize, Color, DrawingImageOptions, Font, FontWeight, InterpolationMode, Point, Rect,
        RelativePoint, Size, SolidColorBrush, Transform,
    };

    use super::*;

    fn pixel_at(img: &DynamicImage, x: u32, y: u32) -> [u8; 4] {
        img.to_rgba8().get_pixel(x, y).0
    }

    #[test]
    fn from_rgba_bytes_respects_retain_cpu_copy_and_validates_inputs() {
        let mut pixels = vec![0u8; 2 * 2 * 4];
        pixels[0..4].copy_from_slice(&[200, 100, 50, 128]);
        pixels[4..8].copy_from_slice(&[10, 20, 30, 255]);

        let retained = DrawingImage::from_rgba_bytes(
            2,
            2,
            &pixels,
            DrawingImageOptions {
                retain_cpu_copy: true,
            },
        )
        .expect("retained image creation");
        assert_eq!(retained.size().unwrap(), BitmapSize::new(2, 2));
        let dyn_img = DynamicImage::try_from(&retained).expect("round-trip DynamicImage");
        let p0 = pixel_at(&dyn_img, 0, 0);
        // Allow ±1 rounding error from premultiply/unpremultiply at alpha=128.
        assert!((p0[0] as i32 - 200).abs() <= 2);
        assert!((p0[1] as i32 - 100).abs() <= 2);
        assert!((p0[2] as i32 - 50).abs() <= 2);
        assert_eq!(p0[3], 128);
        assert_eq!(pixel_at(&dyn_img, 1, 0), [10, 20, 30, 255]);

        let unretained = DrawingImage::from_rgba_bytes(
            2,
            2,
            &pixels,
            DrawingImageOptions {
                retain_cpu_copy: false,
            },
        )
        .expect("unretained image creation");
        assert_eq!(unretained.size().unwrap(), BitmapSize::new(2, 2));
        assert!(matches!(
            DynamicImage::try_from(&unretained),
            Err(Error::NotSupported)
        ));

        assert!(
            DrawingImage::from_rgba_bytes(0, 2, &pixels, DrawingImageOptions::default()).is_err()
        );
        assert!(
            DrawingImage::from_rgba_bytes(2, 2, &pixels[..8], DrawingImageOptions::default())
                .is_err()
        );
    }

    #[test]
    fn drawing_context_clear_clip_transform_and_text_render_in_y_down_space() {
        let mut target = DrawingImage::new(BitmapSize::new(32, 32)).expect("new DrawingImage");
        {
            let mut ctx = target.context().expect("image context");
            // Apply a transform first, then verify clear() still fills the whole target.
            ctx.set_transform(Transform::translation(10.0, 10.0))
                .expect("set_transform");
            ctx.clear(Color::new(10, 20, 30, 255)).expect("clear");

            // Draw a red 4x4 square at logical (2, 4) under translation (+10, +10)
            // => lands at pixel rect (12..16, 14..18) in top-left Y-down coordinates.
            ctx.fill_rect(
                SolidColorBrush::new(Color::new(255, 0, 0, 255)),
                Rect::new(Point::new(2.0, 4.0), Size::new(4.0, 4.0)),
            )
            .expect("fill_rect with transform");

            // Reset transform and test push_clip/pop_clip in Y-down coordinates.
            ctx.set_transform(Transform::identity())
                .expect("reset transform");
            ctx.push_clip(Rect::new(Point::new(20.0, 2.0), Size::new(4.0, 4.0)))
                .expect("push_clip");
            ctx.fill_rect(
                SolidColorBrush::new(Color::new(0, 255, 0, 255)),
                Rect::new(Point::new(18.0, 0.0), Size::new(10.0, 10.0)),
            )
            .expect("clipped fill_rect");
            ctx.pop_clip().expect("pop_clip");

            // Test interpolation mode toggle & drawing a source image.
            ctx.set_interpolation_mode(InterpolationMode::NearestNeighbor);
            assert_eq!(ctx.interpolation_mode(), InterpolationMode::NearestNeighbor);
            let src = ctx
                .create_image_from_rgba_bytes(
                    1,
                    1,
                    &[0, 0, 255, 255],
                    DrawingImageOptions {
                        retain_cpu_copy: false,
                    },
                )
                .expect("create_image_from_rgba_bytes");
            ctx.draw_image(
                &src,
                Rect::new(Point::new(2.0, 24.0), Size::new(4.0, 4.0)),
                None,
            )
            .expect("draw_image");

            // Test CoreText font weight + italic rendering doesn't fail.
            let font = Font {
                family: "Helvetica".to_string(),
                size: 12.0,
                bold: true,
                italic: true,
                weight: Some(FontWeight::Bold),
            };
            ctx.draw_str(
                SolidColorBrush::new(Color::new(255, 255, 255, 255)),
                font,
                RelativePoint::zero(),
                Point::new(2.0, 2.0),
                "A",
            )
            .expect("draw_str");

            ctx.end().expect("end");
        }

        let rendered = DynamicImage::try_from(&target).expect("read back rendered image");
        // Untouched corner should be the clear color (Generic RGB -> Device RGB
        // conversion).
        let bg = pixel_at(&rendered, 0, 31);
        assert_eq!(bg[3], 255);
        assert!(bg[2] > bg[1] && bg[1] > bg[0] && bg[2] < 80, "bg={bg:?}");
        // Transformed red rect at (12..16, 14..18).
        let red = pixel_at(&rendered, 13, 15);
        assert!(
            red[0] > 200 && red[1] < 50 && red[2] < 50 && red[3] == 255,
            "red={red:?}"
        );
        assert_eq!(pixel_at(&rendered, 11, 15), bg);
        // Clipped green rect: inside (20..24, 2..6) is green, just outside is clear
        // color.
        let green = pixel_at(&rendered, 21, 3);
        assert!(
            green[1] > 200 && green[0] < 50 && green[2] < 50 && green[3] == 255,
            "green={green:?}"
        );
        assert_eq!(pixel_at(&rendered, 19, 3), bg);
        assert_eq!(pixel_at(&rendered, 21, 1), bg);
        // Drawn blue image at (2..6, 24..28) (Device RGB source -> Device RGB target:
        // exact!).
        assert_eq!(pixel_at(&rendered, 3, 25), [0, 0, 255, 255]);
    }
}
