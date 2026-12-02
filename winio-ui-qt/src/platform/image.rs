use std::{borrow::Cow, fmt, io, rc::Rc};

use cxx::{ExternType, UniquePtr, type_id};
use image::{DynamicImage, ImageBuffer, Pixel, Rgb, Rgba};
use winio_primitive::{BitmapSize, DrawingImageOptions, collect_strided};

use crate::{DrawingContext, Error, Result};

/// Convert straight-alpha RGBA8 pixels in place into native-endian
/// `QImage::Format_ARGB32_Premultiplied` pixels (`0xAARRGGBB` per `u32`).
pub(crate) fn rgba8_to_argb32_premultiplied(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        let word = if a == 0 {
            0u32
        } else if a == 255 {
            (0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
        } else {
            let alpha = a as u16;
            let pr = ((r as u16 * alpha + 127) / 255) as u32;
            let pg = ((g as u16 * alpha + 127) / 255) as u32;
            let pb = ((b as u16 * alpha + 127) / 255) as u32;
            ((a as u32) << 24) | (pr << 16) | (pg << 8) | pb
        };
        pixel.copy_from_slice(&word.to_ne_bytes());
    }
}

/// Convert packed RGB8 pixels into native-endian
/// `QImage::Format_ARGB32_Premultiplied` pixels (`0xFFRRGGBB` per `u32`).
pub(crate) fn rgb8_to_argb32_premultiplied(pixels: &[u8]) -> Vec<u8> {
    let pixel_count = pixels.len() / 3;
    let mut out = vec![0u8; pixel_count * 4];
    for (src, dst) in pixels
        .as_chunks::<3>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0.iter_mut())
    {
        let [r, g, b] = *src;
        let word = (0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        dst.copy_from_slice(&word.to_ne_bytes());
    }
    out
}

#[derive(Clone)]
pub struct Image(Rc<ImageData>);

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image").finish_non_exhaustive()
    }
}

pub struct DrawingImage(Rc<ImageData>);

struct ImageData {
    // Declare `image` before `buffer` so `~QImage()` runs before its backing
    // pixel buffer is freed.
    image: UniquePtr<ffi::QImage>,
    #[allow(dead_code)]
    buffer: Vec<u8>,
}

impl ImageData {
    fn new(image: Cow<'_, DynamicImage>) -> Result<Self> {
        let width = image.width();
        let height = image.height();
        let (format, count, buffer) = match qimage_format(image.as_ref()) {
            Some((format, count)) => {
                let buffer = match image {
                    Cow::Owned(image) => image.into_bytes(),
                    Cow::Borrowed(image) => image.as_bytes().to_vec(),
                };
                (format, count, buffer)
            }
            None => {
                let image = match image {
                    Cow::Owned(image) => image.into_rgba32f(),
                    Cow::Borrowed(image) => image.to_rgba32f(),
                };
                (
                    QImageFormat::RGBA32FPx4,
                    Rgba::<f32>::CHANNEL_COUNT as usize * 4,
                    DynamicImage::ImageRgba32F(image).into_bytes(),
                )
            }
        };
        let image = unsafe {
            ffi::new_image(
                width as _,
                height as _,
                (width * count as u32) as _,
                buffer.as_ptr(),
                format,
            )?
        };
        Ok(Self { buffer, image })
    }

    /// Create a drawing-optimized `Format_ARGB32_Premultiplied` image matching
    /// `WinioCanvas::m_buffer` so `QPainter::drawImage` avoids per-frame pixel
    /// format conversion.
    fn new_for_drawing(
        image: Cow<'_, DynamicImage>,
        _options: DrawingImageOptions,
    ) -> Result<Self> {
        let width = image.width();
        let height = image.height();
        if width == 0 || height == 0 {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions must be non-zero",
            )));
        }
        let height_i32 = i32::try_from(height).map_err(|_| {
            Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions overflow",
            ))
        })?;
        let stride = width
            .checked_mul(4)
            .and_then(|s| i32::try_from(s).ok())
            .ok_or_else(|| {
                Error::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "image dimensions overflow",
                ))
            })?;
        let buffer = match image {
            Cow::Owned(DynamicImage::ImageRgba8(img)) => {
                let mut raw = img.into_raw();
                rgba8_to_argb32_premultiplied(&mut raw);
                raw
            }
            Cow::Borrowed(DynamicImage::ImageRgba8(img)) => {
                let mut raw = img.as_raw().clone();
                rgba8_to_argb32_premultiplied(&mut raw);
                raw
            }
            Cow::Owned(DynamicImage::ImageRgb8(img)) => rgb8_to_argb32_premultiplied(img.as_raw()),
            Cow::Borrowed(DynamicImage::ImageRgb8(img)) => {
                rgb8_to_argb32_premultiplied(img.as_raw())
            }
            Cow::Owned(img) => {
                let mut raw = img.into_rgba8().into_raw();
                rgba8_to_argb32_premultiplied(&mut raw);
                raw
            }
            Cow::Borrowed(img) => {
                let mut raw = img.to_rgba8().into_raw();
                rgba8_to_argb32_premultiplied(&mut raw);
                raw
            }
        };
        let image = unsafe {
            ffi::new_image_argb32_premultiplied(width as _, height_i32, stride, buffer.as_ptr())?
        };
        Ok(Self { buffer, image })
    }

    fn from_rgba_bytes(
        width: u32,
        height: u32,
        pixels: &[u8],
        _options: DrawingImageOptions,
    ) -> Result<Self> {
        let height_i32 = i32::try_from(height).map_err(|_| {
            Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions overflow",
            ))
        })?;
        let stride = width
            .checked_mul(4)
            .and_then(|s| i32::try_from(s).ok())
            .ok_or_else(|| {
                Error::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "image dimensions overflow",
                ))
            })?;
        let expected = (stride as usize)
            .checked_mul(height as usize)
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
        let mut buffer = pixels[..expected].to_vec();
        rgba8_to_argb32_premultiplied(&mut buffer);
        let image = unsafe {
            ffi::new_image_argb32_premultiplied(width as _, height_i32, stride, buffer.as_ptr())?
        };
        Ok(Self { buffer, image })
    }

    /// Create an image filled with transparent pixels.
    fn new_empty(size: BitmapSize) -> Result<Self> {
        let width = i32::try_from(size.width).map_err(|_| {
            Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions overflow",
            ))
        })?;
        let height = i32::try_from(size.height).map_err(|_| {
            Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image dimensions overflow",
            ))
        })?;
        Ok(Self {
            buffer: Vec::new(),
            image: ffi::new_image_empty_argb32_premultiplied(width, height)?,
        })
    }

    /// Deep copy the image data.
    fn duplicate(&self) -> Result<Self> {
        Ok(Self {
            buffer: Vec::new(),
            image: ffi::image_copy(&self.image)?,
        })
    }

    fn to_dynamic_image(&self) -> Result<DynamicImage> {
        let image = self.as_qimage();
        let size = image.size()?;
        let width = size.width.max(0) as u32;
        let height = size.height.max(0) as u32;
        if width == 0 || height == 0 {
            return Ok(DynamicImage::new_rgba8(0, 0));
        }
        let stride = ffi::image_bytes_per_line(image);
        let bytes = ffi::image_bytes(image);
        let (w, h) = (width as usize, height as usize);
        Ok(match image.format() {
            QImageFormat::RGB888 => DynamicImage::ImageRgb8(
                ImageBuffer::from_raw(width, height, collect_strided(bytes, stride, w * 3, h))
                    .expect("invalid image buffer"),
            ),
            QImageFormat::RGBA8888 => DynamicImage::ImageRgba8(
                ImageBuffer::from_raw(width, height, collect_strided(bytes, stride, w * 4, h))
                    .expect("invalid image buffer"),
            ),
            QImageFormat::RGBA64 => DynamicImage::ImageRgba16(
                ImageBuffer::from_raw(width, height, collect_strided(bytes, stride, w * 8, h))
                    .expect("invalid image buffer"),
            ),
            QImageFormat::RGBA32FPx4 => DynamicImage::ImageRgba32F(
                ImageBuffer::from_raw(width, height, collect_strided(bytes, stride, w * 16, h))
                    .expect("invalid image buffer"),
            ),
            _ => {
                let image = ffi::image_to_rgba8(image)?;
                let size = image.size()?;
                let width = size.width.max(0) as u32;
                let height = size.height.max(0) as u32;
                let stride = ffi::image_bytes_per_line(&image);
                DynamicImage::ImageRgba8(
                    ImageBuffer::from_raw(
                        width,
                        height,
                        collect_strided(
                            ffi::image_bytes(&image),
                            stride,
                            width as usize * 4,
                            height as usize,
                        ),
                    )
                    .expect("invalid image buffer"),
                )
            }
        })
    }

    fn size(&self) -> Result<BitmapSize> {
        let size = self.image.size()?;
        Ok(BitmapSize::new(size.width as usize, size.height as usize))
    }

    fn as_qimage(&self) -> &ffi::QImage {
        &self.image
    }
}

impl Image {
    pub(crate) fn new(image: Cow<'_, DynamicImage>) -> Result<Self> {
        Ok(Self(Rc::new(ImageData::new(image)?)))
    }

    pub(crate) fn from_qimage(image: UniquePtr<ffi::QImage>) -> Self {
        Self(Rc::new(ImageData {
            buffer: Vec::new(),
            image,
        }))
    }

    pub fn size(&self) -> Result<BitmapSize> {
        self.0.size()
    }

    pub fn try_to_drawing(&self, _context: &DrawingContext) -> Result<DrawingImage> {
        Ok(DrawingImage(self.0.clone()))
    }

    pub(crate) fn as_qimage(&self) -> &ffi::QImage {
        self.0.as_qimage()
    }
}

impl DrawingImage {
    pub fn new(size: BitmapSize) -> Result<Self> {
        Ok(Self(Rc::new(ImageData::new_empty(size)?)))
    }

    pub(crate) fn from_image(
        image: Cow<'_, DynamicImage>,
        options: DrawingImageOptions,
    ) -> Result<Self> {
        Ok(Self(Rc::new(ImageData::new_for_drawing(image, options)?)))
    }

    pub(crate) fn from_rgba_bytes(
        width: u32,
        height: u32,
        pixels: &[u8],
        options: DrawingImageOptions,
    ) -> Result<Self> {
        Ok(Self(Rc::new(ImageData::from_rgba_bytes(
            width, height, pixels, options,
        )?)))
    }

    pub(crate) fn to_dynamic_image(&self) -> Result<DynamicImage> {
        self.0.to_dynamic_image()
    }

    pub fn size(&self) -> Result<BitmapSize> {
        self.0.size()
    }

    pub(crate) fn as_qimage(&self) -> &ffi::QImage {
        self.0.as_qimage()
    }

    /// Make the image data unique (copy-on-write) and return it mutably.
    pub(crate) fn image_mut(&mut self) -> Result<&mut UniquePtr<ffi::QImage>> {
        if Rc::strong_count(&self.0) > 1 {
            self.0 = Rc::new(self.0.duplicate()?);
        }
        Ok(&mut Rc::get_mut(&mut self.0)
            .expect("image data is not shared")
            .image)
    }
}

impl TryFrom<DynamicImage> for Image {
    type Error = Error;

    fn try_from(value: DynamicImage) -> Result<Self> {
        Self::new(Cow::Owned(value))
    }
}

impl TryFrom<&DynamicImage> for Image {
    type Error = Error;

    fn try_from(value: &DynamicImage) -> Result<Self> {
        Self::new(Cow::Borrowed(value))
    }
}

impl TryFrom<&DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        Ok(Self(value.0.clone()))
    }
}

impl TryFrom<DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        Ok(Self(value.0))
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

/// Get the [`QImage`] format of a [`DynamicImage`], if its memory layout can be
/// used directly.
fn qimage_format(image: &DynamicImage) -> Option<(QImageFormat, usize)> {
    match image {
        DynamicImage::ImageRgb8(_) => {
            Some((QImageFormat::RGB888, Rgb::<u8>::CHANNEL_COUNT as usize))
        }
        DynamicImage::ImageRgba8(_) => {
            Some((QImageFormat::RGBA8888, Rgba::<u8>::CHANNEL_COUNT as usize))
        }
        DynamicImage::ImageRgba16(_) => Some((
            QImageFormat::RGBA64,
            Rgba::<u16>::CHANNEL_COUNT as usize * 2,
        )),
        DynamicImage::ImageRgba32F(_) => Some((
            QImageFormat::RGBA32FPx4,
            Rgba::<f32>::CHANNEL_COUNT as usize * 4,
        )),
        _ => None,
    }
}

pub(crate) use ffi::QImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct QImageFormat(pub i32);

#[allow(non_upper_case_globals)]
impl QImageFormat {
    pub const RGB888: Self = Self(13);
    pub const RGBA32FPx4: Self = Self(34);
    pub const RGBA64: Self = Self(26);
    pub const RGBA8888: Self = Self(17);
}

unsafe impl ExternType for QImageFormat {
    type Id = type_id!("QImageFormat");
    type Kind = cxx::kind::Trivial;
}

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/platform/image.hpp");

        type QImage;
        type QImageFormat = super::QImageFormat;
        type QSize = crate::widgets::QSize;

        unsafe fn new_image(
            width: i32,
            height: i32,
            stride: i32,
            bits: *const u8,
            format: QImageFormat,
        ) -> Result<UniquePtr<QImage>>;
        unsafe fn new_image_argb32_premultiplied(
            width: i32,
            height: i32,
            stride: i32,
            bits: *const u8,
        ) -> Result<UniquePtr<QImage>>;
        #[allow(dead_code)]
        fn new_image_empty(
            width: i32,
            height: i32,
            format: QImageFormat,
        ) -> Result<UniquePtr<QImage>>;
        fn new_image_empty_argb32_premultiplied(
            width: i32,
            height: i32,
        ) -> Result<UniquePtr<QImage>>;
        fn size(self: &QImage) -> Result<QSize>;
        fn format(self: &QImage) -> QImageFormat;

        fn image_copy(image: &QImage) -> Result<UniquePtr<QImage>>;
        fn image_to_rgba8(image: &QImage) -> Result<UniquePtr<QImage>>;
        fn image_bytes_per_line(image: &QImage) -> usize;
        fn image_bytes(image: &QImage) -> &[u8];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba8_and_rgb8_convert_to_argb32_premultiplied() {
        // Opaque red, transparent pixel, 50% semi-transparent green-blue.
        let mut rgba = vec![
            0xFF, 0x00, 0x00, 0xFF, // opaque red
            0xAA, 0xBB, 0xCC, 0x00, // fully transparent -> 0
            0x00, 0x80, 0xFF, 0x80, // ~50% alpha
        ];
        rgba8_to_argb32_premultiplied(&mut rgba);
        let w0 = u32::from_ne_bytes(rgba[0..4].try_into().unwrap());
        let w1 = u32::from_ne_bytes(rgba[4..8].try_into().unwrap());
        let w2 = u32::from_ne_bytes(rgba[8..12].try_into().unwrap());
        assert_eq!(w0, 0xFFFF_0000);
        assert_eq!(w1, 0x0000_0000);
        // alpha = 128: g = (128*128 + 127)/255 = 64, b = (255*128 + 127)/255 = 128
        assert_eq!(w2, 0x8000_4080);

        let rgb = [0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF];
        let out = rgb8_to_argb32_premultiplied(&rgb);
        assert_eq!(
            u32::from_ne_bytes(out[0..4].try_into().unwrap()),
            0xFF12_3456
        );
        assert_eq!(
            u32::from_ne_bytes(out[4..8].try_into().unwrap()),
            0xFFAB_CDEF
        );
    }

    #[test]
    fn qt_drawing_context_clip_clear_transform_and_rgba_bytes() {
        use winio_primitive::{
            Color, InterpolationMode, Point, Rect, Size, SolidColorBrush, Transform,
        };

        let mut target = DrawingImage::new(BitmapSize::new(16, 16)).unwrap();
        {
            let mut ctx = target.context().unwrap();
            assert_eq!(ctx.interpolation_mode(), InterpolationMode::Linear);

            // Reject invalid RGBA buffers cleanly.
            assert!(
                ctx.create_image_from_rgba_bytes(0, 4, &[0; 16], DrawingImageOptions::default())
                    .is_err()
            );
            assert!(
                ctx.create_image_from_rgba_bytes(2, 2, &[0; 12], DrawingImageOptions::default())
                    .is_err()
            );

            ctx.clear(Color::new(10, 20, 30, 255)).unwrap();

            // Push clip, change transform, draw inside clip, pop clip -> transform
            // preserved!
            ctx.push_clip(Rect::new(Point::new(4.0, 4.0), Size::new(8.0, 8.0)))
                .unwrap();
            let translated = Transform::translation(2.0, 0.0);
            ctx.set_transform(translated).unwrap();
            ctx.fill_rect(
                SolidColorBrush::new(Color::new(255, 0, 0, 255)),
                Rect::new(Point::new(-4.0, 0.0), Size::new(20.0, 16.0)),
            )
            .unwrap();
            ctx.pop_clip().unwrap();
            assert_eq!(ctx.transform().unwrap(), translated);
            // Extra pop_clip on empty stack is a safe no-op.
            ctx.pop_clip().unwrap();

            // Reset transform and draw a 2x1 black|white image scaled across x=0..4,
            // y=0..2.
            ctx.set_transform(Transform::identity()).unwrap();
            let src_pixels = [
                0, 0, 0, 255, // left pixel black
                255, 255, 255, 255, // right pixel white
            ];
            let src = ctx
                .create_image_from_rgba_bytes(
                    2,
                    1,
                    &src_pixels,
                    DrawingImageOptions::new().with_retain_cpu_copy(false),
                )
                .unwrap();
            ctx.set_interpolation_mode(InterpolationMode::NearestNeighbor);
            assert_eq!(ctx.interpolation_mode(), InterpolationMode::NearestNeighbor);
            ctx.draw_image(
                &src,
                Rect::new(Point::new(0.0, 0.0), Size::new(4.0, 2.0)),
                None,
            )
            .unwrap();
            ctx.close().unwrap();
        }

        let rgba = target.to_dynamic_image().unwrap().to_rgba8();
        // Outside clip (14, 14) kept clear color (10, 20, 30, 255).
        assert_eq!(rgba.get_pixel(14, 14).0, [10, 20, 30, 255]);
        // Inside clip (6, 6) received red fill.
        assert_eq!(rgba.get_pixel(6, 6).0, [255, 0, 0, 255]);
        // NearestNeighbor 2x1 -> 4x2: left half black, right half white.
        assert_eq!(rgba.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(rgba.get_pixel(3, 0).0, [255, 255, 255, 255]);
    }
}
