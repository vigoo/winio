use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    mem::size_of,
    ptr::null_mut,
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use widestring::U16CString;
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
#[cfg(not(target_pointer_width = "64"))]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongW as SetWindowLongPtrW;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM},
    Graphics::Gdi::{
        COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontIndirectW,
        CreatePen, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
        DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawFocusRect, DrawTextW, FillRect, GetObjectW,
        GetStockObject, GetSysColor, GetTextExtentPoint32W, GetTextMetricsW, HFONT, HGDIOBJ,
        InvalidateRect, LOGFONTW, LineTo, MoveToEx, NULL_PEN, PS_SOLID, RoundRect, SelectObject,
        SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, ODT_LISTBOX, WC_LISTBOXW,
        },
        Input::KeyboardAndMouse::{VK_DOWN, VK_END, VK_HOME, VK_SPACE, VK_UP},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GWLP_ID, GetDlgItem, GetParent, LB_DELETESTRING, LB_GETCARETINDEX, LB_GETCOUNT,
            LB_GETCURSEL, LB_GETITEMHEIGHT, LB_GETSEL, LB_GETTEXT, LB_GETTEXTLEN, LB_INSERTSTRING,
            LB_ITEMFROMPOINT, LB_RESETCONTENT, LB_SETCARETINDEX, LB_SETCURSEL, LB_SETITEMHEIGHT,
            LB_SETSEL, LBN_SELCANCEL, LBN_SELCHANGE, LBS_DISABLENOSCROLL, LBS_HASSTRINGS,
            LBS_MULTIPLESEL, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWVARIABLE,
            LBS_USETABSTOPS, SendMessageW, WM_COMMAND, WM_GETFONT, WM_KEYDOWN, WM_LBUTTONDBLCLK,
            WM_LBUTTONDOWN, WS_CHILD, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};
use winio_handle::{AsContainer, AsWidget, BorrowedContainer};
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};
use winio_ui_windows_common::{is_dark_mode_allowed_for_app, syscall};

use crate::{
    Result,
    platform::dpi::{DpiAware, get_dpi_for_window},
    runtime::WindowMessageCommand,
    widgets::{Widget, get_u16c, scroll_bar_width, with_u16c},
};

const LIST_BOX_SUBCLASS_ID: usize = 0x5749_4C42;

#[derive(Debug, Default)]
struct ListBoxRichState {
    items: Vec<Option<ListBoxItem>>,
    multiple: bool,
}

impl ListBoxRichState {
    fn is_selectable(&self, idx: usize) -> bool {
        self.items
            .get(idx)
            .and_then(|r| r.as_ref())
            .is_none_or(ListBoxItem::is_selectable)
    }

    fn next_selectable(&self, start: isize, step: isize) -> Option<usize> {
        let len = self.items.len() as isize;
        let mut idx = start;
        while idx >= 0 && idx < len {
            if self.is_selectable(idx as usize) {
                return Some(idx as usize);
            }
            idx += step;
        }
        None
    }
}

thread_local! {
    static NEXT_LIST_BOX_ID: Cell<isize> = const { Cell::new(0x4100) };
    static LIST_BOX_STATES: RefCell<HashMap<HWND, Rc<RefCell<ListBoxRichState>>>> =
        RefCell::new(HashMap::new());
}

fn alloc_list_box_id() -> isize {
    NEXT_LIST_BOX_ID.with(|c| {
        let id = c.get();
        c.set(if id >= 0x7EFF { 0x4100 } else { id + 1 });
        id
    })
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[inline]
fn color_to_colorref(c: Color) -> u32 {
    rgb(c.r, c.g, c.b)
}

#[inline]
fn blend_colorref(fg: u32, bg: u32, alpha: u8) -> u32 {
    let a = alpha as u32;
    let inv = 255 - a;
    let r = (((fg & 0xFF) * a + (bg & 0xFF) * inv) / 255) as u8;
    let g = ((((fg >> 8) & 0xFF) * a + ((bg >> 8) & 0xFF) * inv) / 255) as u8;
    let b = ((((fg >> 16) & 0xFF) * a + ((bg >> 16) & 0xFF) * inv) / 255) as u8;
    rgb(r, g, b)
}

fn item_device_height(hwnd: HWND, item: Option<&ListBoxItem>, index: usize) -> i32 {
    let dpi = get_dpi_for_window(hwnd);
    let logical = match item {
        Some(rich) => rich.default_row_height(index),
        None => 22.0,
    };
    (logical.to_device(dpi).round() as i32).max(1)
}

fn read_listbox_text(hwnd: HWND, index: usize) -> Vec<u16> {
    let len = unsafe { SendMessageW(hwnd, LB_GETTEXTLEN, index as _, 0) };
    if len <= 0 {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let copied = unsafe { SendMessageW(hwnd, LB_GETTEXT, index as _, buf.as_mut_ptr() as _) };
    if copied <= 0 {
        return Vec::new();
    }
    buf.truncate(copied as usize);
    buf
}

fn make_scaled_font(
    base_font: HFONT,
    scale_num: i32,
    scale_den: i32,
    weight: Option<i32>,
) -> HFONT {
    if base_font.is_null() {
        return null_mut();
    }
    let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            base_font as _,
            size_of::<LOGFONTW>() as i32,
            &mut lf as *mut _ as _,
        )
    };
    if got == 0 {
        return null_mut();
    }
    if scale_num != scale_den && lf.lfHeight != 0 {
        let sign = if lf.lfHeight < 0 { -1 } else { 1 };
        let mag = (lf.lfHeight.abs() * scale_num / scale_den).max(8);
        lf.lfHeight = sign * mag;
    }
    if let Some(w) = weight {
        lf.lfWeight = w;
    }
    unsafe { CreateFontIndirectW(&lf) }
}

pub(crate) fn refresh_list_box_heights(hwnd: HWND) {
    let state = LIST_BOX_STATES.with_borrow(|map| map.get(&hwnd).cloned());
    let Some(state) = state else {
        return;
    };
    let state = state.borrow();
    for (i, item) in state.items.iter().enumerate() {
        let h = item_device_height(hwnd, item.as_ref(), i);
        unsafe {
            SendMessageW(hwnd, LB_SETITEMHEIGHT, i as _, h as _);
        }
    }
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }
}

pub(crate) unsafe fn list_box_measure_item(parent: HWND, lparam: LPARAM) -> bool {
    let mis = unsafe { &mut *(lparam as *mut MEASUREITEMSTRUCT) };
    if mis.CtlType != ODT_LISTBOX {
        return false;
    }
    let hwnd = unsafe { GetDlgItem(parent, mis.CtlID as i32) };
    if hwnd.is_null() {
        return false;
    }
    let state = LIST_BOX_STATES.with_borrow(|map| map.get(&hwnd).cloned());
    let Some(state) = state else {
        return false;
    };
    let idx = mis.itemID as usize;
    let state = state.borrow();
    let item = state.items.get(idx).and_then(|r| r.as_ref());
    mis.itemHeight = item_device_height(hwnd, item, idx) as u32;
    true
}

pub(crate) unsafe fn list_box_draw_item(lparam: LPARAM) -> bool {
    let dis = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
    if dis.CtlType != ODT_LISTBOX || dis.hwndItem.is_null() || dis.hDC.is_null() {
        return false;
    }
    let state = LIST_BOX_STATES.with_borrow(|map| map.get(&dis.hwndItem).cloned());
    let Some(state) = state else {
        return false;
    };
    if dis.itemID == u32::MAX {
        return true;
    }
    let idx = dis.itemID as usize;
    let rich_item = state.borrow().items.get(idx).and_then(|r| r.clone());
    let hdc = dis.hDC;
    let r = dis.rcItem;
    let dpi = get_dpi_for_window(dis.hwndItem);
    let dark = is_dark_mode_allowed_for_app();

    let bg_normal = if dark {
        rgb(32, 32, 32)
    } else {
        unsafe { GetSysColor(COLOR_WINDOW) }
    };
    let fg_normal = if dark {
        rgb(240, 240, 240)
    } else {
        unsafe { GetSysColor(COLOR_WINDOWTEXT) }
    };
    let bg_sel = unsafe { GetSysColor(COLOR_HIGHLIGHT) };
    let fg_sel = unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) };

    let base_font = unsafe { SendMessageW(dis.hwndItem, WM_GETFONT, 0, 0) as HFONT };
    let prev_bk = unsafe { SetBkMode(hdc, TRANSPARENT as i32) };

    let selectable = rich_item.as_ref().is_none_or(ListBoxItem::is_selectable);
    let selected = selectable && (dis.itemState & ODS_SELECTED) != 0;
    let bg_color = if selected { bg_sel } else { bg_normal };

    let bg_brush = unsafe { CreateSolidBrush(bg_color) };
    if !bg_brush.is_null() {
        unsafe {
            FillRect(hdc, &r, bg_brush);
            DeleteObject(bg_brush as HGDIOBJ);
        }
    }

    let pad_x = 10.0_f64.to_device(dpi).round() as i32;

    match rich_item {
        None => {
            let text = read_listbox_text(dis.hwndItem, idx);
            let old_font = if !base_font.is_null() {
                unsafe { SelectObject(hdc, base_font as HGDIOBJ) }
            } else {
                null_mut()
            };
            unsafe {
                SetTextColor(hdc, if selected { fg_sel } else { fg_normal });
                let mut tr = RECT {
                    left: r.left + pad_x / 2,
                    top: r.top,
                    right: (r.right - pad_x / 2).max(r.left + pad_x / 2),
                    bottom: r.bottom,
                };
                DrawTextW(
                    hdc,
                    text.as_ptr(),
                    text.len() as i32,
                    &mut tr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                if !old_font.is_null() {
                    SelectObject(hdc, old_font);
                }
            }
        }
        Some(item) if item.is_section_header => {
            if idx > 0 {
                let sep_color = blend_colorref(fg_normal, bg_normal, 36);
                let pen = unsafe { CreatePen(PS_SOLID, 1, sep_color) };
                if !pen.is_null() {
                    let old_pen = unsafe { SelectObject(hdc, pen as HGDIOBJ) };
                    let y = r.top + 5.0_f64.to_device(dpi).round() as i32;
                    let inset = 8.0_f64.to_device(dpi).round() as i32;
                    unsafe {
                        MoveToEx(hdc, r.left + inset, y, null_mut());
                        LineTo(hdc, (r.right - inset).max(r.left + inset), y);
                        SelectObject(hdc, old_pen);
                        DeleteObject(pen as HGDIOBJ);
                    }
                }
            }
            let header_font = make_scaled_font(base_font, 85, 100, Some(600));
            let old_font = if !header_font.is_null() {
                unsafe { SelectObject(hdc, header_font as HGDIOBJ) }
            } else if !base_font.is_null() {
                unsafe { SelectObject(hdc, base_font as HGDIOBJ) }
            } else {
                null_mut()
            };
            let hc = blend_colorref(fg_normal, bg_normal, 145);
            let upper: Vec<u16> = item.text.to_uppercase().encode_utf16().collect();
            let top_off = if idx == 0 { 4.0 } else { 11.0 }.to_device(dpi).round() as i32;
            let mut hr = RECT {
                left: r.left + pad_x,
                top: r.top + top_off,
                right: (r.right - pad_x).max(r.left + pad_x),
                bottom: r.bottom,
            };
            unsafe {
                SetTextColor(hdc, hc);
                DrawTextW(
                    hdc,
                    upper.as_ptr(),
                    upper.len() as i32,
                    &mut hr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                if !old_font.is_null() {
                    SelectObject(hdc, old_font);
                }
                if !header_font.is_null() {
                    DeleteObject(header_font as HGDIOBJ);
                }
            }
        }
        Some(item) => {
            let fg = if selected {
                fg_sel
            } else if let Some(tc) = item.text_color {
                color_to_colorref(tc)
            } else {
                fg_normal
            };
            let muted = blend_colorref(fg, bg_color, if selected { 210 } else { 155 });

            let title_font = make_scaled_font(base_font, 100, 100, Some(500));
            let active_title_font = if !title_font.is_null() {
                title_font
            } else {
                base_font
            };
            let old_font = if !active_title_font.is_null() {
                unsafe { SelectObject(hdc, active_title_font as HGDIOBJ) }
            } else {
                null_mut()
            };
            let mut tm: TEXTMETRICW = unsafe { std::mem::zeroed() };
            unsafe { GetTextMetricsW(hdc, &mut tm) };
            let line1_h = tm.tmHeight.max(12);

            let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
            let meter = item.clamped_meter();
            let two_line = subtitle.is_some() || meter.is_some();
            let top_pad = 7.0_f64.to_device(dpi).round() as i32;
            let line1_y = if two_line {
                r.top + top_pad
            } else {
                r.top + ((r.bottom - r.top) - line1_h) / 2
            };

            let mut x = r.left + pad_x;
            let right_limit = (r.right - pad_x).max(x);

            if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
                let badge_u16: Vec<u16> = badge.encode_utf16().collect();
                if !base_font.is_null() {
                    unsafe { SelectObject(hdc, base_font as HGDIOBJ) };
                }
                let mut sz = SIZE { cx: 0, cy: 0 };
                unsafe {
                    GetTextExtentPoint32W(hdc, badge_u16.as_ptr(), badge_u16.len() as i32, &mut sz);
                }
                let min_bw = 20.0_f64.to_device(dpi).round() as i32;
                let badge_w = (sz.cx + 4.0_f64.to_device(dpi).round() as i32)
                    .max(min_bw)
                    .min((right_limit - x).max(0));
                let bc = if selected {
                    fg_sel
                } else if let Some(c) = item.badge_color {
                    color_to_colorref(c)
                } else {
                    fg
                };
                let mut br = RECT {
                    left: x,
                    top: line1_y,
                    right: x + badge_w,
                    bottom: line1_y + line1_h,
                };
                unsafe {
                    SetTextColor(hdc, bc);
                    DrawTextW(
                        hdc,
                        badge_u16.as_ptr(),
                        badge_u16.len() as i32,
                        &mut br,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                x += badge_w + 4.0_f64.to_device(dpi).round() as i32;
                if !active_title_font.is_null() {
                    unsafe { SelectObject(hdc, active_title_font as HGDIOBJ) };
                }
            }

            let title_u16: Vec<u16> = item.text.encode_utf16().collect();
            let mut tr = RECT {
                left: x,
                top: line1_y,
                right: right_limit.max(x),
                bottom: line1_y + line1_h,
            };
            unsafe {
                SetTextColor(hdc, fg);
                DrawTextW(
                    hdc,
                    title_u16.as_ptr(),
                    title_u16.len() as i32,
                    &mut tr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }

            if two_line {
                let sub_font = make_scaled_font(base_font, 85, 100, None);
                if !sub_font.is_null() {
                    unsafe { SelectObject(hdc, sub_font as HGDIOBJ) };
                }
                let mut stm: TEXTMETRICW = unsafe { std::mem::zeroed() };
                unsafe { GetTextMetricsW(hdc, &mut stm) };
                let line2_h = stm.tmHeight.max(14.0_f64.to_device(dpi).round() as i32);
                let line2_y = line1_y + line1_h + 4.0_f64.to_device(dpi).round() as i32;
                let mut sx = r.left + pad_x;

                if let Some((frac, mcolor)) = meter {
                    let bar_w =
                        (48.0_f64.to_device(dpi).round() as i32).min((right_limit - sx).max(0));
                    let bar_h = 4.0_f64.to_device(dpi).round().max(2.0) as i32;
                    let bar_y = line2_y + (line2_h - bar_h) / 2;
                    if bar_w > 0 {
                        let track_color = blend_colorref(fg, bg_color, 55);
                        let track_brush = unsafe { CreateSolidBrush(track_color) };
                        let fill_brush = unsafe { CreateSolidBrush(color_to_colorref(mcolor)) };
                        let old_pen = unsafe { SelectObject(hdc, GetStockObject(NULL_PEN)) };
                        let rad = bar_h;
                        if !track_brush.is_null() {
                            let old_brush = unsafe { SelectObject(hdc, track_brush as HGDIOBJ) };
                            unsafe {
                                RoundRect(hdc, sx, bar_y, sx + bar_w, bar_y + bar_h, rad, rad);
                                SelectObject(hdc, old_brush);
                                DeleteObject(track_brush as HGDIOBJ);
                            }
                        }
                        let fw = if frac > 0.0 {
                            ((bar_w as f64 * frac).round() as i32)
                                .max(3.0_f64.to_device(dpi).round() as i32)
                                .min(bar_w)
                        } else {
                            0
                        };
                        if fw > 0 && !fill_brush.is_null() {
                            let old_brush = unsafe { SelectObject(hdc, fill_brush as HGDIOBJ) };
                            unsafe {
                                RoundRect(hdc, sx, bar_y, sx + fw, bar_y + bar_h, rad, rad);
                                SelectObject(hdc, old_brush);
                            }
                        }
                        if !fill_brush.is_null() {
                            unsafe { DeleteObject(fill_brush as HGDIOBJ) };
                        }
                        unsafe { SelectObject(hdc, old_pen) };
                        sx += bar_w + 8.0_f64.to_device(dpi).round() as i32;
                    }
                }

                if let Some(sub) = subtitle {
                    let sub_u16: Vec<u16> = sub.encode_utf16().collect();
                    let mut sr = RECT {
                        left: sx,
                        top: line2_y,
                        right: right_limit.max(sx),
                        bottom: line2_y + line2_h,
                    };
                    unsafe {
                        SetTextColor(hdc, muted);
                        DrawTextW(
                            hdc,
                            sub_u16.as_ptr(),
                            sub_u16.len() as i32,
                            &mut sr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                        );
                    }
                }

                if !sub_font.is_null() {
                    if !old_font.is_null() {
                        unsafe { SelectObject(hdc, old_font) };
                    }
                    unsafe { DeleteObject(sub_font as HGDIOBJ) };
                }
            }

            if !old_font.is_null() {
                unsafe { SelectObject(hdc, old_font) };
            }
            if !title_font.is_null() {
                unsafe { DeleteObject(title_font as HGDIOBJ) };
            }
        }
    }

    if selectable && (dis.itemState & ODS_FOCUS) != 0 {
        unsafe { DrawFocusRect(hdc, &r) };
    }
    if prev_bk != 0 {
        unsafe { SetBkMode(hdc, prev_bk) };
    }
    true
}

unsafe extern "system" fn list_box_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let res = unsafe { SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, lparam) } as u32;
            let outside = (res >> 16) != 0;
            let idx = (res & 0xFFFF) as usize;
            if !outside {
                let selectable = LIST_BOX_STATES.with_borrow(|map| {
                    map.get(&hwnd)
                        .is_none_or(|st| st.borrow().is_selectable(idx))
                });
                if !selectable {
                    return 0;
                }
            }
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let state = LIST_BOX_STATES.with_borrow(|map| map.get(&hwnd).cloned());
            if let Some(state) = state {
                let st = state.borrow();
                let count = st.items.len();
                if count > 0 {
                    let cur = if st.multiple {
                        unsafe { SendMessageW(hwnd, LB_GETCARETINDEX, 0, 0) }
                    } else {
                        unsafe { SendMessageW(hwnd, LB_GETCURSEL, 0, 0) }
                    };
                    if vk == VK_SPACE && cur >= 0 && !st.is_selectable(cur as usize) {
                        return 0;
                    }
                    let target = match vk {
                        x if x == VK_DOWN => st.next_selectable(cur + 1, 1),
                        x if x == VK_UP => st.next_selectable(cur - 1, -1),
                        x if x == VK_HOME => st.next_selectable(0, 1),
                        x if x == VK_END => st.next_selectable(count as isize - 1, -1),
                        _ => None,
                    };
                    if matches!(vk, x if x == VK_DOWN || x == VK_UP || x == VK_HOME || x == VK_END)
                    {
                        if let Some(next_idx) = target {
                            let is_multiple = st.multiple;
                            drop(st);
                            if is_multiple {
                                unsafe {
                                    SendMessageW(hwnd, LB_SETCARETINDEX, next_idx as _, 0);
                                }
                            } else {
                                unsafe {
                                    SendMessageW(hwnd, LB_SETCURSEL, next_idx as _, 0);
                                    let parent = GetParent(hwnd);
                                    if !parent.is_null() {
                                        let id = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(hwnd) as usize;
                                        SendMessageW(
                                            parent,
                                            WM_COMMAND,
                                            ((LBN_SELCHANGE as usize) << 16) | (id & 0xFFFF),
                                            hwnd as LPARAM,
                                        );
                                    }
                                }
                            }
                            return 0;
                        } else {
                            return 0;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[derive(Debug)]
struct ListBoxImpl {
    handle: Widget,
    state: Rc<RefCell<ListBoxRichState>>,
}

#[inherit_methods(from = "self.handle")]
impl ListBoxImpl {
    pub fn new(parent: impl AsContainer, multiple: bool) -> Result<Self> {
        let mut style = WS_TABSTOP
            | WS_VISIBLE
            | WS_CHILD
            | WS_VSCROLL
            | LBS_NOTIFY as u32
            | LBS_HASSTRINGS as u32
            | LBS_OWNERDRAWVARIABLE as u32
            | LBS_USETABSTOPS as u32
            | LBS_DISABLENOSCROLL as u32
            | LBS_NOINTEGRALHEIGHT as u32;
        if multiple {
            style |= LBS_MULTIPLESEL as u32;
        }
        let handle = Widget::new(WC_LISTBOXW, style, 0, parent.as_container().as_win32())?;
        let hwnd = handle.as_widget().as_win32();
        let ctl_id = alloc_list_box_id();
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_ID, ctl_id as _);
        }
        let state = Rc::new(RefCell::new(ListBoxRichState {
            items: Vec::new(),
            multiple,
        }));
        LIST_BOX_STATES.with_borrow_mut(|map| {
            map.insert(hwnd, state.clone());
        });
        syscall!(BOOL, unsafe {
            SetWindowSubclass(hwnd, Some(list_box_wnd_proc), LIST_BOX_SUBCLASS_ID, 0)
        })?;
        Ok(Self { handle, state })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement> {
        let count = self.len()?;
        let mut width = 0.0f64;
        let mut total_height = 0.0f64;
        for i in 0..count {
            let data = self.get_u16(i)?;
            let s = self.handle.measure(data.as_ustr())?;
            width = width.max(s.width + 20.0);
            total_height += self.item_height_at(i)?;
        }
        let preferred = Size::new(width + scroll_bar_width(), total_height);
        Ok(Measurement::new(preferred, Size::zero()))
    }

    fn item_height_at(&self, i: usize) -> Result<f64> {
        let height = self.handle.send_message(LB_GETITEMHEIGHT, i as _, 0);
        Ok(self.handle.size_d2l((0, height.max(0) as _)).height)
    }

    fn sync_item_height(&self, i: usize) {
        let hwnd = self.handle.as_widget().as_win32();
        let h = {
            let st = self.state.borrow();
            item_device_height(hwnd, st.items.get(i).and_then(|r| r.as_ref()), i)
        };
        self.handle.send_message(LB_SETITEMHEIGHT, i as _, h as _);
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        Ok(self.handle.send_message(LB_GETSEL, i as _, 0) > 0)
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        if v && !self.state.borrow().is_selectable(i) {
            return Ok(());
        }
        if self.state.borrow().multiple {
            self.handle
                .send_message(LB_SETSEL, if v { 1 } else { 0 }, i as _);
        } else if v {
            self.handle.send_message(LB_SETCURSEL, i as _, 0);
        } else if self.is_selected(i)? {
            self.handle.send_message(LB_SETCURSEL, usize::MAX, 0);
        }
        Ok(())
    }

    pub async fn wait_select(&self) {
        loop {
            let WindowMessageCommand {
                message, handle, ..
            } = self.handle.wait_parent(WM_COMMAND).await.command();
            if std::ptr::eq(handle, self.handle.as_widget().as_win32())
                && (message == LBN_SELCHANGE || message == LBN_SELCANCEL)
            {
                break;
            }
        }
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let idx = i.min(self.state.borrow().items.len());
        self.state.borrow_mut().items.insert(idx, None);
        with_u16c(s.as_ref(), |s| {
            self.handle
                .send_message(LB_INSERTSTRING, idx as _, s.as_ptr() as _);
            Ok(())
        })?;
        self.sync_item_height(idx);
        if idx == 0 && self.state.borrow().items.len() > 1 {
            self.sync_item_height(1);
        }
        Ok(())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let idx = i.min(self.state.borrow().items.len());
        self.state
            .borrow_mut()
            .items
            .insert(idx, Some(item.clone()));
        with_u16c(&item.text, |s| {
            self.handle
                .send_message(LB_INSERTSTRING, idx as _, s.as_ptr() as _);
            Ok(())
        })?;
        self.sync_item_height(idx);
        if idx == 0 && self.state.borrow().items.len() > 1 {
            self.sync_item_height(1);
        }
        Ok(())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        if i < self.state.borrow().items.len() {
            self.state.borrow_mut().items.remove(i);
        }
        self.handle.send_message(LB_DELETESTRING, i as _, 0);
        if i == 0 && !self.state.borrow().items.is_empty() {
            self.sync_item_height(0);
        }
        Ok(())
    }

    fn get_u16(&self, i: usize) -> Result<U16CString> {
        let len = self.handle.send_message(LB_GETTEXTLEN, i as _, 0);
        unsafe {
            get_u16c(len.max(0) as usize, |buf| {
                Ok(self
                    .handle
                    .send_message(LB_GETTEXT, i as _, buf.as_mut_ptr() as _)
                    .max(0) as _)
            })
        }
    }

    pub fn get(&self, i: usize) -> Result<String> {
        Ok(self.get_u16(i)?.to_string_lossy())
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        if i >= self.len()? {
            return Err(crate::Error::from_hresult(windows_core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        let was_selected = self.is_selected(i)?;
        self.remove(i)?;
        self.insert(i, s)?;
        if was_selected {
            self.set_selected(i, true)?;
        }
        Ok(())
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        if i >= self.len()? {
            return Err(crate::Error::from_hresult(windows_core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        let was_selected = self.is_selected(i)?;
        self.remove(i)?;
        self.insert_rich(i, item)?;
        if was_selected && item.is_selectable() {
            self.set_selected(i, true)?;
        }
        Ok(())
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.handle.send_message(LB_GETCOUNT, 0, 0).max(0) as _)
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.state.borrow_mut().items.clear();
        self.handle.send_message(LB_RESETCONTENT, 0, 0);
        Ok(())
    }

    fn rich_item(&self, i: usize) -> Option<ListBoxItem> {
        self.state.borrow().items.get(i).and_then(|r| r.clone())
    }
}

impl Drop for ListBoxImpl {
    fn drop(&mut self) {
        let hwnd = self.handle.as_widget().as_win32();
        LIST_BOX_STATES.with_borrow_mut(|map| {
            map.remove(&hwnd);
        });
        unsafe {
            RemoveWindowSubclass(hwnd, Some(list_box_wnd_proc), LIST_BOX_SUBCLASS_ID);
        }
    }
}

winio_handle::impl_as_widget!(ListBoxImpl, handle);

#[derive(Debug)]
pub struct ListBox {
    handle: ListBoxImpl,
    multiple: bool,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = ListBoxImpl::new(&parent, false)?;
        Ok(Self {
            handle,
            multiple: false,
        })
    }

    fn recreate(&mut self, multiple: bool) -> Result<()> {
        let parent = unsafe { GetParent(self.handle.as_widget().as_win32()) };
        let mut new_handle =
            ListBoxImpl::new(unsafe { BorrowedContainer::win32(parent) }, multiple)?;
        new_handle.set_visible(self.handle.is_visible()?)?;
        new_handle.set_enabled(self.handle.is_enabled()?)?;
        new_handle.set_loc(self.handle.loc()?)?;
        new_handle.set_size(self.handle.size()?)?;
        new_handle.set_tooltip(self.handle.tooltip()?)?;
        for i in 0..self.handle.len()? {
            if let Some(rich) = self.handle.rich_item(i) {
                new_handle.insert_rich(i, &rich)?;
            } else {
                new_handle.insert(i, self.handle.get(i)?)?;
            }
        }
        for i in 0..self.handle.len()? {
            if self.handle.is_selected(i)? {
                new_handle.set_selected(i, true)?;
            }
        }
        self.handle = new_handle;
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_multiple(&self) -> Result<bool> {
        Ok(self.multiple)
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        if self.multiple != v {
            self.recreate(v)?;
            self.multiple = v;
        }
        Ok(())
    }

    pub fn is_selected(&self, i: usize) -> Result<bool>;

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()>;

    pub async fn wait_select(&self) {
        self.handle.wait_select().await;
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()>;

    pub fn remove(&mut self, i: usize) -> Result<()>;

    pub fn get(&self, i: usize) -> Result<String>;

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()>;

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()>;

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()>;

    pub fn len(&self) -> Result<usize>;

    pub fn is_empty(&self) -> Result<bool>;

    pub fn clear(&mut self) -> Result<()>;
}

winio_handle::impl_as_widget!(ListBox, handle);
