use std::{
    mem::{MaybeUninit, size_of},
    path::Path,
    ptr::null_mut,
};

use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
        SelectObject,
    },
    Storage::Xps::PrintWindow,
    UI::WindowsAndMessaging::{GetWindowRect, IsWindow, IsWindowVisible, PW_RENDERFULLCONTENT},
};

use crate::{Error, Result};

struct WindowDc {
    hwnd: HWND,
    hdc: HDC,
}

impl Drop for WindowDc {
    fn drop(&mut self) {
        if !self.hdc.is_null() {
            unsafe {
                ReleaseDC(self.hwnd, self.hdc);
            }
        }
    }
}

struct MemDc(HDC);

impl Drop for MemDc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteDC(self.0);
            }
        }
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0 as HGDIOBJ);
            }
        }
    }
}

/// Capture the contents of a visible Win32 `HWND` and write them as a PNG file.
///
/// # Safety
/// `hwnd` must be null or a valid window handle on the current thread/process.
pub unsafe fn grab_hwnd_png(hwnd: HWND, path: &Path) -> Result<bool> {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 } {
        return Ok(false);
    }

    let mut rect = MaybeUninit::<RECT>::uninit();
    if unsafe { GetWindowRect(hwnd, rect.as_mut_ptr()) } == 0 {
        return Ok(false);
    }
    let rect = unsafe { rect.assume_init() };
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Ok(false);
    }

    let screen_dc = WindowDc {
        hwnd: null_mut(),
        hdc: unsafe { GetDC(null_mut()) },
    };
    if screen_dc.hdc.is_null() {
        return Err(Error::from_thread());
    }

    let mem_dc = MemDc(unsafe { CreateCompatibleDC(screen_dc.hdc) });
    if mem_dc.0.is_null() {
        return Err(Error::from_thread());
    }

    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width;
    bmi.bmiHeader.biHeight = -height; // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits_ptr = null_mut();
    let bitmap = OwnedBitmap(unsafe {
        CreateDIBSection(mem_dc.0, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0)
    });
    if bitmap.0.is_null() || bits_ptr.is_null() {
        return Err(Error::from_thread());
    }

    let old_obj = unsafe { SelectObject(mem_dc.0, bitmap.0 as HGDIOBJ) };
    let captured = unsafe {
        PrintWindow(hwnd, mem_dc.0, PW_RENDERFULLCONTENT) != 0
            || PrintWindow(hwnd, mem_dc.0, 0) != 0
            || {
                let wnd_dc = WindowDc {
                    hwnd,
                    hdc: GetDC(hwnd),
                };
                !wnd_dc.hdc.is_null()
                    && BitBlt(mem_dc.0, 0, 0, width, height, wnd_dc.hdc, 0, 0, SRCCOPY) != 0
            }
    };
    if !old_obj.is_null() {
        unsafe { SelectObject(mem_dc.0, old_obj) };
    }
    if !captured {
        return Ok(false);
    }

    let pixel_count = (width as usize).saturating_mul(height as usize);
    let byte_len = pixel_count.saturating_mul(4);
    let bgra = unsafe { std::slice::from_raw_parts(bits_ptr as *const u8, byte_len) };

    let mut rgba = vec![0u8; byte_len];
    let mut any_nonzero_alpha = false;
    for (src, dst) in bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
        if src[3] != 0 {
            any_nonzero_alpha = true;
        }
    }
    if !any_nonzero_alpha {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    let Some(img) = image::RgbaImage::from_raw(width as u32, height as u32, rgba) else {
        return Ok(false);
    };
    match img.save_with_format(path, image::ImageFormat::Png) {
        Ok(()) => Ok(true),
        Err(e) => Err(Error::from(std::io::Error::other(e))),
    }
}
