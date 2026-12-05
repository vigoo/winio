use std::{
    mem::{MaybeUninit, size_of},
    path::Path,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CombineRgn, CreateCompatibleDC,
            CreateDIBSection, CreateRectRgn, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
            HBITMAP, HDC, HGDIOBJ, HRGN, MapWindowPoints, NULLREGION, RGN_AND, RGN_DIFF, RGN_OR,
            ReleaseDC, RestoreDC, SRCCOPY, SaveDC, SelectClipRgn, SelectObject, SetViewportOrgEx,
        },
        Storage::Xps::PrintWindow,
        UI::WindowsAndMessaging::{
            GW_CHILD, GW_HWNDNEXT, GWL_EXSTYLE, GetClientRect, GetWindow, GetWindowLongPtrW,
            GetWindowRect, HWND_TOP, IsWindow, IsWindowVisible, PW_RENDERFULLCONTENT,
            RegisterWindowMessageW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
            SetWindowPos, WS_EX_TRANSPARENT,
        },
    },
    w,
};

use crate::{Error, Result};

static CANVAS_CAPTURE_ENABLED: AtomicBool = AtomicBool::new(false);
static CANVAS_CAPTURE_MSG: OnceLock<u32> = OnceLock::new();

/// Returns `true` when Direct2D canvases should retain a GDI-compatible
/// snapshot of their last presented frame so `grab_hwnd_png` can capture
/// hardware-accelerated canvases even when covered or headless.
pub fn canvas_capture_enabled() -> bool {
    if CANVAS_CAPTURE_ENABLED.load(Ordering::Relaxed) {
        return true;
    }
    if std::env::var_os("WINIO_CAPTURE_CANVAS").is_some_and(|v| !v.is_empty()) {
        CANVAS_CAPTURE_ENABLED.store(true, Ordering::Relaxed);
        return true;
    }
    false
}

/// Enables per-frame GDI capture snapshots on Direct2D canvases.
pub fn enable_canvas_capture() {
    CANVAS_CAPTURE_ENABLED.store(true, Ordering::Relaxed);
}

/// Returns the private registered window message sent by `grab_hwnd_png` to
/// composite opted-in Direct2D `Canvas` GDI snapshots on top of
/// `PrintWindow(PW_RENDERFULLCONTENT)` without disturbing other child controls.
pub fn canvas_capture_message() -> u32 {
    *CANVAS_CAPTURE_MSG
        .get_or_init(|| unsafe { RegisterWindowMessageW(w!("WinioCanvasCapturePrintClient")) })
}

/// Raises a Win32 child window to the top of its parent's sibling Z-order
/// without activating, moving, or resizing it.
///
/// # Safety
/// `hwnd` must be null or a valid window handle.
pub unsafe fn raise_hwnd(hwnd: HWND) {
    if !hwnd.is_null() {
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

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

struct OwnedRgn(HRGN);

impl OwnedRgn {
    unsafe fn rect(r: RECT) -> Option<Self> {
        let h = unsafe { CreateRectRgn(r.left, r.top, r.right, r.bottom) };
        if h.is_null() { None } else { Some(Self(h)) }
    }

    unsafe fn empty() -> Option<Self> {
        unsafe {
            Self::rect(RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            })
        }
    }
}

impl Drop for OwnedRgn {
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
    // 1. Capture the DWM-rendered window (non-client frame, native controls,
    //    backdrop, WgpuCanvas, WebView, WinUI islands) via
    //    `PrintWindow(PW_RENDERFULLCONTENT)`.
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
    // 2. When opted-in Direct2D canvas capture is active, composite only
    //    canvas snapshots via the private `canvas_capture_message()`, clipped
    //    to each parent's client area and excluding higher-Z siblings so
    //    native controls, backdrops, scrollbars, and overlays stay intact.
    if captured && canvas_capture_enabled() {
        let capture_msg = canvas_capture_message();
        if capture_msg != 0
            && let Some(root_rgn) = unsafe {
                OwnedRgn::rect(RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                })
            }
        {
            unsafe {
                paint_canvas_descendants(hwnd, rect, root_rgn.0, capture_msg, mem_dc.0);
            }
        }
    }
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
    for (src, dst) in bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }

    let Some(img) = image::RgbaImage::from_raw(width as u32, height as u32, rgba) else {
        return Ok(false);
    };
    match img.save_with_format(path, image::ImageFormat::Png) {
        Ok(()) => Ok(true),
        Err(e) => Err(Error::from(std::io::Error::other(e))),
    }
}

/// Returns `hwnd`'s client rectangle in `root_rect`-relative coordinates.
unsafe fn client_rect_in_root(hwnd: HWND, root_rect: RECT) -> Option<RECT> {
    let mut client = MaybeUninit::<RECT>::uninit();
    if unsafe { GetClientRect(hwnd, client.as_mut_ptr()) } == 0 {
        return None;
    }
    let client = unsafe { client.assume_init() };
    let mut pts = [
        POINT {
            x: client.left,
            y: client.top,
        },
        POINT {
            x: client.right,
            y: client.bottom,
        },
    ];
    unsafe {
        MapWindowPoints(hwnd, null_mut(), pts.as_mut_ptr(), 2);
    }
    Some(RECT {
        left: pts[0].x - root_rect.left,
        top: pts[0].y - root_rect.top,
        right: pts[1].x - root_rect.left,
        bottom: pts[1].y - root_rect.top,
    })
}

unsafe fn paint_canvas_descendants(
    parent: HWND,
    root_rect: RECT,
    allowed_rgn: HRGN,
    capture_msg: u32,
    mem_dc: HDC,
) {
    let Some(parent_client) = (unsafe { client_rect_in_root(parent, root_rect) }) else {
        return;
    };
    if parent_client.right <= parent_client.left || parent_client.bottom <= parent_client.top {
        return;
    }
    let Some(parent_allowed) = (unsafe { OwnedRgn::rect(parent_client) }) else {
        return;
    };
    if unsafe { CombineRgn(parent_allowed.0, parent_allowed.0, allowed_rgn, RGN_AND) } == NULLREGION
    {
        return;
    }
    let Some(higher_z_occluders) = (unsafe { OwnedRgn::empty() }) else {
        return;
    };

    // Walk top-to-bottom (`GW_CHILD` -> `GW_HWNDNEXT`) so each visible opaque
    // sibling is subtracted from the clip region of all lower-Z siblings and
    // their descendants.
    let mut child = unsafe { GetWindow(parent, GW_CHILD) };
    while !child.is_null() {
        let next = unsafe { GetWindow(child, GW_HWNDNEXT) };
        if unsafe { IsWindowVisible(child) } != 0 {
            let mut child_rect = MaybeUninit::<RECT>::uninit();
            if unsafe { GetWindowRect(child, child_rect.as_mut_ptr()) } != 0 {
                let child_rect = unsafe { child_rect.assume_init() };
                let rel_rect = RECT {
                    left: child_rect.left - root_rect.left,
                    top: child_rect.top - root_rect.top,
                    right: child_rect.right - root_rect.left,
                    bottom: child_rect.bottom - root_rect.top,
                };
                if rel_rect.right > rel_rect.left
                    && rel_rect.bottom > rel_rect.top
                    && let Some(child_rgn) = (unsafe { OwnedRgn::rect(rel_rect) })
                    && let Some(child_allowed) = (unsafe { OwnedRgn::empty() })
                {
                    let non_empty = unsafe {
                        CombineRgn(child_allowed.0, child_rgn.0, parent_allowed.0, RGN_AND)
                            != NULLREGION
                            && CombineRgn(
                                child_allowed.0,
                                child_allowed.0,
                                higher_z_occluders.0,
                                RGN_DIFF,
                            ) != NULLREGION
                    };
                    if non_empty {
                        if let Some(child_client) =
                            (unsafe { client_rect_in_root(child, root_rect) })
                            && let Some(client_rgn) = (unsafe { OwnedRgn::rect(child_client) })
                        {
                            let client_visible = unsafe {
                                CombineRgn(client_rgn.0, client_rgn.0, child_allowed.0, RGN_AND)
                                    != NULLREGION
                            };
                            if client_visible {
                                unsafe {
                                    let saved = SaveDC(mem_dc);
                                    SelectClipRgn(mem_dc, client_rgn.0);
                                    SetViewportOrgEx(
                                        mem_dc,
                                        child_client.left,
                                        child_client.top,
                                        null_mut(),
                                    );
                                    SendMessageW(child, capture_msg, mem_dc as WPARAM, 0);
                                    if saved != 0 {
                                        RestoreDC(mem_dc, saved);
                                    } else {
                                        SetViewportOrgEx(mem_dc, 0, 0, null_mut());
                                        SelectClipRgn(mem_dc, null_mut());
                                    }
                                }
                            }
                        }
                        unsafe {
                            paint_canvas_descendants(
                                child,
                                root_rect,
                                child_allowed.0,
                                capture_msg,
                                mem_dc,
                            );
                        }
                    }
                    let ex_style = unsafe { GetWindowLongPtrW(child, GWL_EXSTYLE) } as u32;
                    if (ex_style & WS_EX_TRANSPARENT) == 0 {
                        unsafe {
                            CombineRgn(
                                higher_z_occluders.0,
                                higher_z_occluders.0,
                                child_rgn.0,
                                RGN_OR,
                            );
                        }
                    }
                }
            }
        }
        child = next;
    }
}
