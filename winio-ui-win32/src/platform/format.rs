use std::{collections::HashSet, ffi::OsString, mem::size_of};

use image::{DynamicImage, RgbaImage};
use widestring::{U16CString, U16Str, U16String, u16str};
use windows_core::{Error, Result};
use windows_sys::Win32::{
    Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER},
    System::{
        DataExchange::{
            GetClipboardData, GetClipboardFormatNameW, RegisterClipboardFormatW, SetClipboardData,
        },
        Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_OEMTEXT, CF_TEXT, CF_UNICODETEXT},
    },
};
use winio_primitive::DataFormat;
use winio_ui_windows_common::build_dropfiles;

use crate::platform::data::{Codec, Data, HGlobal, invalid_data};

const HTML_FORMAT_NAME: &U16Str = u16str!("HTML Format");
const PNG_FORMAT_NAME: &U16Str = u16str!("PNG");
const UNKNOWN_FORMAT_NAME: &U16Str = u16str!("application/vnd.winio.unknown");

pub(crate) fn format_codec(format: u32) -> Codec {
    if format == CF_UNICODETEXT as u32 {
        Codec::Utf16
    } else if format == CF_TEXT as u32 {
        Codec::Ansi
    } else if format == CF_OEMTEXT as u32 {
        Codec::Oem
    } else if format == CF_HDROP as u32 {
        Codec::HDrop
    } else if format == CF_DIB as u32 || format == CF_DIBV5 as u32 {
        Codec::Dib
    } else if format_name(format).as_deref() == Some(HTML_FORMAT_NAME) {
        Codec::CfHtml
    } else {
        Codec::Raw
    }
}

pub(crate) fn format_category(format: u32) -> DataFormat {
    if format == CF_UNICODETEXT as u32 || format == CF_TEXT as u32 || format == CF_OEMTEXT as u32 {
        DataFormat::Text
    } else if format == CF_HDROP as u32 {
        DataFormat::Path
    } else if format == CF_DIB as u32 || format == CF_DIBV5 as u32 {
        DataFormat::Image
    } else {
        let name = format_name(format);
        if name.as_deref() == Some(HTML_FORMAT_NAME) {
            DataFormat::Html
        } else if name.as_deref() == Some(PNG_FORMAT_NAME) {
            DataFormat::Image
        } else if name.as_deref() == Some(UNKNOWN_FORMAT_NAME) {
            DataFormat::Unknown
        } else if name.is_some() {
            DataFormat::Custom
        } else {
            DataFormat::Unknown
        }
    }
}

pub(crate) fn copy_clipboard_hglobal(format: u32) -> Result<Option<HGlobal>> {
    let is_hglobal = format == CF_UNICODETEXT as u32
        || format == CF_TEXT as u32
        || format == CF_OEMTEXT as u32
        || format == CF_HDROP as u32
        || format == CF_DIB as u32
        || format == CF_DIBV5 as u32
        || format_name(format).is_some();
    if !is_hglobal {
        return Ok(None);
    }
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return Ok(None);
        }
        HGlobal::copy_from(handle).map(Some)
    }
}

pub(crate) fn write_clipboard(data: &Data) -> Result<()> {
    let mut written = HashSet::new();
    let mut png_for_dib = None;
    for entry in data.entries() {
        let format = entry.format();
        if !written.insert(format) {
            continue;
        }
        let (hglobal, codec) = entry.hglobal();
        if png_for_dib.is_none()
            && entry.category() == DataFormat::Image
            && codec == Codec::Raw
            && let Ok(guard) = hglobal.lock()
        {
            png_for_dib = Some(guard.to_vec());
        }
        let copy = HGlobal::copy_from(hglobal.raw())?;
        if unsafe { SetClipboardData(format, copy.raw()) }.is_null() {
            return Err(Error::from_thread());
        }
        std::mem::forget(copy);
    }
    if !written.contains(&(CF_DIB as u32))
        && !written.contains(&(CF_DIBV5 as u32))
        && let Some(png_bytes) = png_for_dib
        && let Ok(image) = image::load_from_memory(&png_bytes)
    {
        let dib_bytes = encode_dib(&image);
        if !dib_bytes.is_empty() {
            let copy = HGlobal::from_bytes(&dib_bytes)?;
            if unsafe { SetClipboardData(CF_DIB as u32, copy.raw()) }.is_null() {
                return Err(Error::from_thread());
            }
            std::mem::forget(copy);
        }
    }
    Ok(())
}

pub(crate) fn build_hdrop(uris: &[OsString]) -> Result<HGlobal> {
    HGlobal::from_bytes(&build_dropfiles(uris))
}

fn format_name(format: u32) -> Option<U16String> {
    let mut buf = Vec::with_capacity(256);
    let len = unsafe { GetClipboardFormatNameW(format, buf.as_mut_ptr(), buf.capacity() as i32) };
    if len <= 0 {
        None
    } else {
        unsafe { buf.set_len(len as usize) };
        Some(U16String::from_vec(buf))
    }
}

pub(crate) fn format_name_string(format: u32) -> Option<String> {
    format_name(format).map(|s| s.to_string_lossy())
}

pub(crate) fn register_format(name: &str) -> Result<u32> {
    let name = U16CString::from_str(name).map_err(|_| invalid_data())?;
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    if format == 0 {
        Err(Error::from_thread())
    } else {
        Ok(format)
    }
}

const fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = (mask >> shift) as u64;
    ((((value & mask) >> shift) as u64 * 255) / max) as u8
}

pub(crate) fn decode_dib(bytes: &[u8]) -> Option<DynamicImage> {
    const BI_BITFIELDS: u32 = 3;
    const BI_ALPHABITFIELDS: u32 = 6;

    if bytes.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let header = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<BITMAPINFOHEADER>()) };
    if header.biSize < size_of::<BITMAPINFOHEADER>() as u32
        || (header.biBitCount != 24 && header.biBitCount != 32)
        || header.biWidth <= 0
        || header.biHeight == 0
    {
        return None;
    }

    let width = header.biWidth as u32;
    let height = header.biHeight.unsigned_abs();
    let top_down = header.biHeight < 0;
    let bpp = (header.biBitCount / 8) as usize;
    let stride = (width as usize).checked_mul(bpp)?.checked_add(3)? & !3;

    let (offset, red_mask, green_mask, blue_mask, alpha_mask) = match (bpp, header.biCompression) {
        (3, BI_RGB) => (header.biSize as usize, 0, 0, 0, 0),
        (4, BI_RGB) => (
            header.biSize as usize,
            0x00ff0000,
            0x0000ff00,
            0x000000ff,
            0xff000000,
        ),
        (4, BI_BITFIELDS) | (4, BI_ALPHABITFIELDS) => {
            let mask_count = if header.biCompression == BI_ALPHABITFIELDS {
                4
            } else {
                3
            };
            let offset = size_of::<BITMAPINFOHEADER>();
            if bytes.len() < offset + mask_count * size_of::<u32>() {
                return None;
            }
            let red_mask = u32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let green_mask = u32::from_ne_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            let blue_mask = u32::from_ne_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
            let alpha_mask = if mask_count == 4 {
                u32::from_ne_bytes(bytes[offset + 12..offset + 16].try_into().unwrap())
            } else {
                0
            };
            (
                offset + mask_count * 4,
                red_mask,
                green_mask,
                blue_mask,
                alpha_mask,
            )
        }
        _ => return None,
    };

    let required = stride.checked_mul(height as usize)?.checked_add(offset)?;
    if bytes.len() < required {
        return None;
    }

    let mut image = RgbaImage::new(width, height);
    for y in 0..height {
        let row = if top_down { y } else { height - 1 - y };
        let row_start = offset + row as usize * stride;
        for x in 0..width {
            let p = row_start + x as usize * bpp;
            let (r, g, b, a) = if bpp == 4 {
                let value = u32::from_ne_bytes(bytes[p..p + 4].try_into().unwrap());
                let a = if alpha_mask == 0 {
                    255
                } else {
                    channel(value, alpha_mask)
                };
                (
                    channel(value, red_mask),
                    channel(value, green_mask),
                    channel(value, blue_mask),
                    a,
                )
            } else {
                (bytes[p + 2], bytes[p + 1], bytes[p], 255)
            };
            image.put_pixel(x, y, image::Rgba([r, g, b, a]));
        }
    }
    Some(DynamicImage::ImageRgba8(image))
}

pub(crate) fn encode_dib(image: &DynamicImage) -> Vec<u8> {
    let rgba = image.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Vec::new();
    }
    let Some(pixel_bytes) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return Vec::new();
    };
    let Ok(size_image) = u32::try_from(pixel_bytes) else {
        return Vec::new();
    };

    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: size_image,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    let mut out = Vec::with_capacity(size_of::<BITMAPINFOHEADER>() + pixel_bytes);
    let header_bytes = unsafe {
        std::slice::from_raw_parts(
            (&raw const header).cast::<u8>(),
            size_of::<BITMAPINFOHEADER>(),
        )
    };
    out.extend_from_slice(header_bytes);
    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    out
}
