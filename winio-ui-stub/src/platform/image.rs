use image::DynamicImage;
use winio_primitive::BitmapSize;

use crate::{DrawingContext, DrawingImage, Error, Result};

#[derive(Debug, Clone)]
pub struct Image {
    pub(crate) inner: DynamicImage,
}

impl Image {
    pub fn size(&self) -> Result<BitmapSize> {
        Ok(BitmapSize::new(
            self.inner.width() as usize,
            self.inner.height() as usize,
        ))
    }

    pub fn try_to_drawing(&self, _context: &DrawingContext) -> Result<DrawingImage> {
        Ok(DrawingImage {
            inner: self.inner.clone(),
        })
    }
}

impl TryFrom<DynamicImage> for Image {
    type Error = Error;

    fn try_from(value: DynamicImage) -> Result<Self> {
        Ok(Self { inner: value })
    }
}

impl TryFrom<&DynamicImage> for Image {
    type Error = Error;

    fn try_from(value: &DynamicImage) -> Result<Self> {
        Ok(Self {
            inner: value.clone(),
        })
    }
}

impl TryFrom<&DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        Ok(Self {
            inner: value.inner.clone(),
        })
    }
}

impl TryFrom<DrawingImage> for Image {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        Ok(Self { inner: value.inner })
    }
}

impl TryFrom<&DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: &DrawingImage) -> Result<Self> {
        Ok(value.inner.clone())
    }
}

impl TryFrom<DrawingImage> for DynamicImage {
    type Error = Error;

    fn try_from(value: DrawingImage) -> Result<Self> {
        Ok(value.inner)
    }
}
