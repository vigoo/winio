use std::{cell::RefCell, collections::HashMap, ptr::null_mut, sync::OnceLock};

use inherit_methods_macro::inherit_methods;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, CreatePen,
        CreateSolidBrush, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject,
        DrawTextW, FillRect, GetSysColor, HFONT, HGDIOBJ, LineTo, MoveToEx, PS_SOLID, RoundRect,
        SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::{
            BCM_GETIDEALSIZE, BP_PUSHBUTTON, BS_SPLITBUTTON, BST_CHECKED, CDDS_PREPAINT,
            CDIS_DISABLED, CDIS_HOT, CDIS_SELECTED, CDRF_SKIPDEFAULT, NM_CUSTOMDRAW, NMCUSTOMDRAW,
            PBS_NORMAL, TMT_CONTENTMARGINS, VSCLASS_BUTTON, WC_BUTTONW,
        },
        WindowsAndMessaging::{
            BM_GETCHECK, BM_GETIMAGE, BM_SETIMAGE, BN_CLICKED, BS_ICON, BS_PUSHBUTTON, DI_NORMAL,
            DrawIconEx, GetParent, GetWindowTextLengthW, GetWindowTextW, HICON, IMAGE_ICON,
            SendMessageW, WM_COMMAND, WM_GETFONT, WS_CHILD, WS_TABSTOP, WS_VISIBLE,
        },
    },
};
use winio_handle::{AsContainer, AsWidget};
use winio_primitive::{ButtonStyle, Margin, Measurement, Point, Size};
use winio_ui_windows_common::is_dark_mode_allowed_for_app;

use crate::{
    Image, Result,
    platform::{
        dpi::{DpiAware, get_dpi_for_window},
        image::{IconSize, clear_hwnd_icon, hwnd_icon_image, hwnd_icon_size, set_hwnd_icon},
        theme::Theme,
    },
    runtime::{WindowMessage, WindowMessageCommand},
    widgets::{Widget, edge},
};

thread_local! {
    static BUTTON_STYLES: RefCell<HashMap<HWND, ButtonStyle>> = RefCell::new(HashMap::new());
}

pub(crate) fn set_hwnd_button_style(hwnd: HWND, style: ButtonStyle) {
    BUTTON_STYLES.with_borrow_mut(|map| {
        if style == ButtonStyle::Standard {
            map.remove(&hwnd);
        } else {
            map.insert(hwnd, style);
        }
    });
}

pub(crate) fn clear_hwnd_button_style(hwnd: HWND) {
    BUTTON_STYLES.with_borrow_mut(|map| {
        map.remove(&hwnd);
    });
}

pub(crate) fn compact_button_size(handle: &Widget, hwnd: HWND, style: ButtonStyle) -> Result<Size> {
    let mut s = handle.measure_text()?;
    if let Some(icon) = hwnd_icon_size(hwnd) {
        s.width += icon.width as f64 + if s.width > 0.0 { 4.0 } else { 0.0 };
        s.height = s.height.max(icon.height as f64);
    }
    let (pad, min_w) = match style {
        ButtonStyle::Tool => (14.0, 26.0),
        ButtonStyle::Compact => (18.0, 34.0),
        _ => (20.0, 52.0),
    };
    Ok(Size::new(
        (s.width + pad).max(min_w),
        (s.height + 6.0).max(24.0),
    ))
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[inline]
fn blend_cr(a: u32, b: u32, t_num: u32, t_den: u32) -> u32 {
    let inv = t_den - t_num;
    let r = (((a & 0xFF) * inv + (b & 0xFF) * t_num) / t_den) as u8;
    let g = ((((a >> 8) & 0xFF) * inv + ((b >> 8) & 0xFF) * t_num) / t_den) as u8;
    let bl = ((((a >> 16) & 0xFF) * inv + ((b >> 16) & 0xFF) * t_num) / t_den) as u8;
    rgb(r, g, bl)
}

pub(crate) unsafe fn button_custom_draw(lparam: LPARAM) -> Option<LRESULT> {
    let nm = unsafe { &*(lparam as *const NMCUSTOMDRAW) };
    if nm.hdr.code != NM_CUSTOMDRAW || nm.dwDrawStage != CDDS_PREPAINT {
        return None;
    }
    let hwnd = nm.hdr.hwndFrom;
    let style = BUTTON_STYLES.with_borrow(|map| map.get(&hwnd).copied())?;
    if style == ButtonStyle::Standard {
        return None;
    }

    let hdc = nm.hdc;
    let r = nm.rc;
    let dpi = get_dpi_for_window(hwnd);
    let dark = is_dark_mode_allowed_for_app();
    let checked = unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) } == BST_CHECKED as _;
    let pressed = (nm.uItemState & CDIS_SELECTED) != 0;
    let hovered = (nm.uItemState & CDIS_HOT) != 0;
    let disabled = (nm.uItemState & CDIS_DISABLED) != 0;

    let window_bg = if dark {
        rgb(32, 32, 32)
    } else {
        unsafe { GetSysColor(COLOR_WINDOW) }
    };
    let btn_bg = if dark {
        rgb(48, 48, 48)
    } else {
        unsafe { GetSysColor(COLOR_BTNFACE) }
    };
    let accent = unsafe { GetSysColor(COLOR_HIGHLIGHT) };
    let text_col = if disabled {
        unsafe { GetSysColor(COLOR_GRAYTEXT) }
    } else if dark {
        rgb(240, 240, 240)
    } else {
        unsafe { GetSysColor(COLOR_BTNTEXT) }
    };
    let seam = if dark {
        rgb(82, 82, 82)
    } else {
        rgb(185, 185, 185)
    };

    let bg_brush = unsafe { CreateSolidBrush(window_bg) };
    if !bg_brush.is_null() {
        unsafe {
            FillRect(hdc, &r, bg_brush);
            DeleteObject(bg_brush as HGDIOBJ);
        }
    }

    let rad = 8.0_f64.to_device(dpi).round() as i32;
    let (fill_opt, border_opt) = match style {
        ButtonStyle::Tool => {
            if checked {
                (
                    Some(blend_cr(window_bg, accent, 70, 255)),
                    Some(blend_cr(window_bg, accent, 180, 255)),
                )
            } else if pressed {
                (Some(btn_bg), Some(seam))
            } else if hovered {
                (Some(blend_cr(window_bg, btn_bg, 180, 255)), Some(seam))
            } else {
                (None, None)
            }
        }
        ButtonStyle::Compact
        | ButtonStyle::SegmentLeft
        | ButtonStyle::SegmentMiddle
        | ButtonStyle::SegmentRight => {
            if checked {
                (Some(blend_cr(window_bg, accent, 72, 255)), Some(accent))
            } else if pressed {
                (Some(btn_bg), Some(seam))
            } else if hovered {
                (Some(blend_cr(window_bg, btn_bg, 170, 255)), Some(seam))
            } else {
                (Some(blend_cr(window_bg, btn_bg, 90, 255)), Some(seam))
            }
        }
        ButtonStyle::Standard => (None, None),
    };

    if let Some(fill_cr) = fill_opt {
        let brush = unsafe { CreateSolidBrush(fill_cr) };
        let pen = unsafe { CreatePen(PS_SOLID, 1, border_opt.unwrap_or(fill_cr)) };
        if !brush.is_null() && !pen.is_null() {
            let old_brush = unsafe { SelectObject(hdc, brush as HGDIOBJ) };
            let old_pen = unsafe { SelectObject(hdc, pen as HGDIOBJ) };
            match style {
                ButtonStyle::Tool | ButtonStyle::Compact => unsafe {
                    RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
                },
                ButtonStyle::SegmentLeft
                | ButtonStyle::SegmentMiddle
                | ButtonStyle::SegmentRight => unsafe {
                    FillRect(hdc, &r, brush);
                    // Draw top & bottom border + outer/seam vertical borders.
                    MoveToEx(hdc, r.left, r.top, null_mut());
                    LineTo(hdc, r.right, r.top);
                    MoveToEx(hdc, r.left, r.bottom - 1, null_mut());
                    LineTo(hdc, r.right, r.bottom - 1);
                    MoveToEx(hdc, r.left, r.top, null_mut());
                    LineTo(hdc, r.left, r.bottom);
                    if style == ButtonStyle::SegmentRight || checked {
                        MoveToEx(hdc, r.right - 1, r.top, null_mut());
                        LineTo(hdc, r.right - 1, r.bottom);
                    }
                },
                ButtonStyle::Standard => {}
            }
            unsafe {
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
            }
        }
        if !brush.is_null() {
            unsafe { DeleteObject(brush as HGDIOBJ) };
        }
        if !pen.is_null() {
            unsafe { DeleteObject(pen as HGDIOBJ) };
        }
    }

    let font = unsafe { SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT };
    let old_font = if !font.is_null() {
        unsafe { SelectObject(hdc, font as HGDIOBJ) }
    } else {
        null_mut()
    };
    let prev_bk = unsafe { SetBkMode(hdc, TRANSPARENT as i32) };
    unsafe { SetTextColor(hdc, text_col) };

    let hicon = unsafe { SendMessageW(hwnd, BM_GETIMAGE, IMAGE_ICON as _, 0) as HICON };
    let text_len = unsafe { GetWindowTextLengthW(hwnd) };
    let mut text_buf = if text_len > 0 {
        let mut buf = vec![0u16; text_len as usize + 1];
        let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        buf.truncate(copied.max(0) as usize);
        buf
    } else {
        Vec::new()
    };

    if !hicon.is_null() {
        let icon_px = 16.0_f64.to_device(dpi).round() as i32;
        if text_buf.is_empty() {
            let ix = r.left + ((r.right - r.left) - icon_px) / 2;
            let iy = r.top + ((r.bottom - r.top) - icon_px) / 2;
            unsafe {
                DrawIconEx(
                    hdc,
                    ix,
                    iy,
                    hicon,
                    icon_px,
                    icon_px,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        } else {
            let gap = 4.0_f64.to_device(dpi).round() as i32;
            let pad = 6.0_f64.to_device(dpi).round() as i32;
            let ix = r.left + pad;
            let iy = r.top + ((r.bottom - r.top) - icon_px) / 2;
            unsafe {
                DrawIconEx(
                    hdc,
                    ix,
                    iy,
                    hicon,
                    icon_px,
                    icon_px,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
            let mut tr = RECT {
                left: ix + icon_px + gap,
                top: r.top,
                right: (r.right - pad).max(ix + icon_px + gap),
                bottom: r.bottom,
            };
            unsafe {
                DrawTextW(
                    hdc,
                    text_buf.as_mut_ptr(),
                    text_buf.len() as i32,
                    &mut tr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }
    } else if !text_buf.is_empty() {
        let mut tr = r;
        unsafe {
            DrawTextW(
                hdc,
                text_buf.as_mut_ptr(),
                text_buf.len() as i32,
                &mut tr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    if prev_bk != 0 {
        unsafe { SetBkMode(hdc, prev_bk) };
    }
    if !old_font.is_null() {
        unsafe { SelectObject(hdc, old_font) };
    }
    Some(CDRF_SKIPDEFAULT as LRESULT)
}

#[derive(Debug)]
pub struct Button {
    handle: Widget,
    bs_icon: bool,
    split: bool,
    style: ButtonStyle,
}

const fn button_style(icon: bool, split: bool) -> u32 {
    WS_TABSTOP
        | WS_VISIBLE
        | WS_CHILD
        | (if split {
            BS_SPLITBUTTON as u32
        } else {
            BS_PUSHBUTTON as u32
        })
        | (if icon { BS_ICON as u32 } else { 0 })
}

#[inherit_methods(from = "self.handle")]
impl Button {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        Self::new_impl(parent, false)
    }

    pub(crate) fn new_split(parent: impl AsContainer) -> Result<Self> {
        Self::new_impl(parent, true)
    }

    fn new_impl(parent: impl AsContainer, split: bool) -> Result<Self> {
        let handle = Widget::new(
            WC_BUTTONW,
            button_style(false, split),
            0,
            parent.as_container().as_win32(),
        )?;
        Ok(Self {
            handle,
            bs_icon: false,
            split,
            style: ButtonStyle::Standard,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    fn preferred_size(&self) -> Result<Size> {
        let hwnd = self.handle.as_widget().as_win32();
        if self.style != ButtonStyle::Standard {
            return compact_button_size(&self.handle, hwnd, self.style);
        }
        // The button itself knows its ideal size: it accounts for the text, the
        // icon, the drop-down arrow of a split button and the padding of the
        // current visual style.
        let mut size = SIZE { cx: 0, cy: 0 };
        if self
            .handle
            .send_message(BCM_GETIDEALSIZE, 0, &raw mut size as _)
            != 0
            && size.cx > 0
            && size.cy > 0
        {
            return Ok(self.handle.size_d2l((size.cx, size.cy)));
        }

        let mut s = self.handle.measure_text()?;
        if let Some(icon) = hwnd_icon_size(hwnd) {
            s.width += icon.width as f64;
            s.height = s.height.max(icon.height as f64);
        }
        let padding = self.content_padding();
        Ok(Size::new(
            s.width + padding.left + padding.right,
            s.height + padding.top + padding.bottom,
        ))
    }

    pub fn measure(&self) -> Result<Measurement> {
        let preferred = self.preferred_size()?;
        Ok(Measurement::new(preferred, Size::zero()))
    }

    fn content_padding(&self) -> Margin {
        static PADDING: OnceLock<Margin> = OnceLock::new();
        *PADDING.get_or_init(|| {
            let hwnd = self.handle.as_widget().as_win32();
            let edge = edge();
            Theme::open(hwnd, VSCLASS_BUTTON)
                .and_then(|theme| theme.margins(BP_PUSHBUTTON, PBS_NORMAL, TMT_CONTENTMARGINS))
                .unwrap_or_else(|| Margin::new_all_same(edge))
        })
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.handle.set_text(s)?;
        self.update_icon_style()
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        let hwnd = self.handle.as_widget().as_win32();
        match icon {
            Some(image) => set_hwnd_icon(hwnd, image, IconSize::Small, BM_SETIMAGE)?,
            None => clear_hwnd_icon(hwnd),
        }
        self.update_icon_style()?;
        self.handle.invalidate(true)
    }

    pub fn set_style(&mut self, style: ButtonStyle) -> Result<()> {
        self.style = style;
        set_hwnd_button_style(self.handle.as_widget().as_win32(), style);
        self.handle.invalidate(true)
    }

    /// Whether the button should have the `BS_ICON` style, i.e. the icon is
    /// shown on its own because there is no text.
    fn icon_style_needed(&self) -> Result<bool> {
        Ok(hwnd_icon_size(self.handle.as_widget().as_win32()).is_some()
            && self.handle.text()?.is_empty())
    }

    fn update_icon_style(&mut self) -> Result<()> {
        let icon = self.icon_style_needed()?;
        if self.bs_icon != icon {
            self.recreate(icon)?;
        }
        Ok(())
    }

    fn recreate(&mut self, icon: bool) -> Result<()> {
        let old_hwnd = self.handle.as_widget().as_win32();
        let image = hwnd_icon_image(old_hwnd);
        let parent = unsafe { GetParent(old_hwnd) };
        let new_handle = Widget::new(WC_BUTTONW, button_style(icon, self.split), 0, parent)?;
        new_handle.set_visible(self.handle.is_visible()?)?;
        new_handle.set_enabled(self.handle.is_enabled()?)?;
        new_handle.set_loc(self.handle.loc()?)?;
        new_handle.set_size(self.handle.size()?)?;
        new_handle.set_tooltip(self.handle.tooltip()?)?;
        new_handle.set_text(self.handle.text()?)?;
        if let Some(image) = image {
            set_hwnd_icon(
                new_handle.as_widget().as_win32(),
                &image,
                IconSize::Small,
                BM_SETIMAGE,
            )?;
        }
        clear_hwnd_icon(old_hwnd);
        clear_hwnd_button_style(old_hwnd);
        set_hwnd_button_style(new_handle.as_widget().as_win32(), self.style);
        self.handle = new_handle;
        self.bs_icon = icon;
        Ok(())
    }

    pub async fn wait_click(&self) {
        loop {
            let WindowMessageCommand {
                message, handle, ..
            } = self.handle.wait_parent(WM_COMMAND).await.command();
            if std::ptr::eq(handle, self.handle.as_widget().as_win32()) && (message == BN_CLICKED) {
                break;
            }
        }
    }

    pub(crate) async fn wait_parent(&self, msg: u32) -> WindowMessage {
        self.handle.wait_parent(msg).await
    }
}

winio_handle::impl_as_widget!(Button, handle);

impl Drop for Button {
    fn drop(&mut self) {
        let hwnd = self.handle.as_widget().as_win32();
        clear_hwnd_icon(hwnd);
        clear_hwnd_button_style(hwnd);
    }
}
