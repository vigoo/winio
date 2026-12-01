use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    mem::MaybeUninit,
    ptr::{null, null_mut},
    rc::Rc,
    sync::Once,
};

use inherit_methods_macro::inherit_methods;
use widestring::u16cstr;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
    },
    UI::{
        Controls::WM_MOUSELEAVE,
        Input::KeyboardAndMouse::{
            GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
        },
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, DefWindowProcW, GetClientRect, GetCursorPos, HTCLIENT,
            IDC_SIZENS, IDC_SIZEWE, LoadCursorW, RegisterClassExW, SWP_NOACTIVATE, SWP_NOZORDER,
            SetCursor, SetWindowPos, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SETTINGCHANGE,
            WM_THEMECHANGED, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, BorrowedContainer};
use winio_pollable::GlobalRuntime;
use winio_primitive::{Color, Measurement, Orient, Point, Size, clamp_split_pos};
use winio_ui_windows_common::get_current_module_handle;

use crate::{
    Result, View,
    platform::dpi::{DpiAware, get_dpi_for_window},
    widgets::{Widget, system_colors},
};

const SASH_THICKNESS_LOGICAL: f64 = 5.0;

fn register_sash_class() -> *const u16 {
    static REGISTER: Once = Once::new();
    let class_name = u16cstr!("WinioSplitterSashClass").as_ptr();
    REGISTER.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(sash_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: get_current_module_handle(),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name,
            hIconSm: null_mut(),
        };
        unsafe { RegisterClassExW(&wc) };
    });
    class_name
}

struct SplitterState {
    container_hwnd: HWND,
    first_hwnd: HWND,
    second_hwnd: HWND,
    sash_hwnd: HWND,
    orient: Orient,
    min_first: Cell<f64>,
    min_second: Cell<f64>,
    split_pos: Cell<f64>,
    desired_pos: Cell<Option<f64>>,
    laid_out: Cell<bool>,
    initialized: Cell<bool>,
    enabled: Cell<bool>,
    dragging: Cell<bool>,
    hovered: Cell<bool>,
    drag_start_screen: Cell<i32>,
    drag_start_pos: Cell<f64>,
    on_moved: Rc<Callback<()>>,
}

impl std::fmt::Debug for SplitterState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SplitterState")
            .field("orient", &self.orient)
            .field("split_pos", &self.split_pos.get())
            .finish_non_exhaustive()
    }
}

thread_local! {
    static SPLITTER_STATES: RefCell<HashMap<HWND, Rc<SplitterState>>> = RefCell::new(HashMap::new());
}

fn colorref(c: Color) -> u32 {
    u32::from(c.r) | (u32::from(c.g) << 8) | (u32::from(c.b) << 16)
}

impl SplitterState {
    fn is_vertical(&self) -> bool {
        self.orient == Orient::Vertical
    }

    fn cancel_interaction(&self) {
        let was_dragging = self.dragging.replace(false);
        let was_hovered = self.hovered.replace(false);
        unsafe {
            if was_dragging && GetCapture() == self.sash_hwnd {
                ReleaseCapture();
            }
            if was_dragging || was_hovered {
                InvalidateRect(self.sash_hwnd, null(), 0);
            }
        }
    }

    fn zero_children(&self) {
        unsafe {
            SetWindowPos(
                self.first_hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            SetWindowPos(
                self.sash_hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            SetWindowPos(
                self.second_hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn client_size_device(&self) -> (i32, i32) {
        let mut rect = MaybeUninit::<RECT>::uninit();
        if unsafe { GetClientRect(self.container_hwnd, rect.as_mut_ptr()) } != 0 {
            let rect = unsafe { rect.assume_init() };
            (
                (rect.right - rect.left).max(0),
                (rect.bottom - rect.top).max(0),
            )
        } else {
            (0, 0)
        }
    }

    fn apply_layout_with_pos(&self, target_pos: f64, from_user: bool) -> bool {
        let (dev_w, dev_h) = self.client_size_device();
        let dpi = get_dpi_for_window(self.container_hwnd);
        let logical_size = Size::new(dev_w as f64, dev_h as f64).to_logical(dpi);
        let total = if self.is_vertical() {
            logical_size.height
        } else {
            logical_size.width
        };
        if total <= SASH_THICKNESS_LOGICAL {
            self.zero_children();
            return false;
        }
        let clamped = clamp_split_pos(
            target_pos,
            total,
            SASH_THICKNESS_LOGICAL,
            self.min_first.get(),
            self.min_second.get(),
        );
        let old = self.split_pos.replace(clamped);
        self.initialized.set(true);
        if from_user {
            self.desired_pos.set(None);
        }

        let sash_dev = SASH_THICKNESS_LOGICAL.to_device(dpi).round().max(1.0) as i32;
        if self.is_vertical() {
            let first_h =
                (clamped.to_device(dpi).round() as i32).clamp(0, (dev_h - sash_dev).max(0));
            let second_y = (first_h + sash_dev).min(dev_h);
            let second_h = (dev_h - second_y).max(0);
            unsafe {
                SetWindowPos(
                    self.first_hwnd,
                    null_mut(),
                    0,
                    0,
                    dev_w,
                    first_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetWindowPos(
                    self.sash_hwnd,
                    null_mut(),
                    0,
                    first_h,
                    dev_w,
                    sash_dev.min((dev_h - first_h).max(0)),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetWindowPos(
                    self.second_hwnd,
                    null_mut(),
                    0,
                    second_y,
                    dev_w,
                    second_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                InvalidateRect(self.sash_hwnd, null(), 0);
            }
        } else {
            let first_w =
                (clamped.to_device(dpi).round() as i32).clamp(0, (dev_w - sash_dev).max(0));
            let second_x = (first_w + sash_dev).min(dev_w);
            let second_w = (dev_w - second_x).max(0);
            unsafe {
                SetWindowPos(
                    self.first_hwnd,
                    null_mut(),
                    0,
                    0,
                    first_w,
                    dev_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetWindowPos(
                    self.sash_hwnd,
                    null_mut(),
                    first_w,
                    0,
                    sash_dev.min((dev_w - first_w).max(0)),
                    dev_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetWindowPos(
                    self.second_hwnd,
                    null_mut(),
                    second_x,
                    0,
                    second_w,
                    dev_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                InvalidateRect(self.sash_hwnd, null(), 0);
            }
        }

        (clamped - old).abs() > 0.01
    }
}

unsafe extern "system" fn sash_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        SPLITTER_STATES.with_borrow_mut(|map| {
            map.remove(&hwnd);
        });
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let state = SPLITTER_STATES.with_borrow(|map| map.get(&hwnd).cloned());
    let Some(state) = state else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => 1,
        WM_THEMECHANGED | WM_SETTINGCHANGE => {
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps = MaybeUninit::<PAINTSTRUCT>::uninit();
            let hdc = unsafe { BeginPaint(hwnd, ps.as_mut_ptr()) };
            if !hdc.is_null() {
                let mut rc = MaybeUninit::<RECT>::uninit();
                if unsafe { GetClientRect(hwnd, rc.as_mut_ptr()) } != 0 {
                    let rc = unsafe { rc.assume_init() };
                    let colors = system_colors().unwrap_or_else(|_| {
                        winio_primitive::SystemColors::light_default(Color::new(
                            0x00, 0x78, 0xD4, 0xFF,
                        ))
                    });
                    let bg_brush = unsafe { CreateSolidBrush(colorref(colors.window_background)) };
                    if !bg_brush.is_null() {
                        unsafe {
                            FillRect(hdc, &rc, bg_brush);
                            DeleteObject(bg_brush as _);
                        }
                    }
                    let line_color = if state.enabled.get() && state.dragging.get() {
                        colors.accent
                    } else if state.enabled.get() && state.hovered.get() {
                        colors.border
                    } else {
                        colors.separator
                    };
                    let line_brush = unsafe { CreateSolidBrush(colorref(line_color)) };
                    if !line_brush.is_null() {
                        let line_rc = if state.is_vertical() {
                            let mid = (rc.top + rc.bottom) / 2;
                            RECT {
                                left: rc.left,
                                top: mid,
                                right: rc.right,
                                bottom: (mid + 1).min(rc.bottom),
                            }
                        } else {
                            let mid = (rc.left + rc.right) / 2;
                            RECT {
                                left: mid,
                                top: rc.top,
                                right: (mid + 1).min(rc.right),
                                bottom: rc.bottom,
                            }
                        };
                        unsafe {
                            FillRect(hdc, &line_rc, line_brush);
                            DeleteObject(line_brush as _);
                        }
                    }
                }
                unsafe { EndPaint(hwnd, ps.as_ptr()) };
            }
            0
        }
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            if state.enabled.get() {
                let cursor_id = if state.is_vertical() {
                    IDC_SIZENS
                } else {
                    IDC_SIZEWE
                };
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), cursor_id));
                }
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            if state.enabled.get() {
                let mut pt = POINT { x: 0, y: 0 };
                if unsafe { GetCursorPos(&mut pt) } != 0 {
                    state
                        .drag_start_screen
                        .set(if state.is_vertical() { pt.y } else { pt.x });
                    state.drag_start_pos.set(state.split_pos.get());
                    state.dragging.set(true);
                    unsafe {
                        SetCapture(hwnd);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if !state.enabled.get() {
                return 0;
            }
            if !state.hovered.replace(true) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            if state.dragging.get() {
                let mut pt = POINT { x: 0, y: 0 };
                if unsafe { GetCursorPos(&mut pt) } != 0 {
                    let cur = if state.is_vertical() { pt.y } else { pt.x };
                    let dpi = get_dpi_for_window(state.container_hwnd).max(96);
                    let delta = (cur - state.drag_start_screen.get()) as f64 * 96.0 / dpi as f64;
                    let target = state.drag_start_pos.get() + delta;
                    if state.apply_layout_with_pos(target, true) {
                        let on_moved = state.on_moved.clone();
                        on_moved.signal::<GlobalRuntime>(());
                    }
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if state.dragging.replace(false) {
                unsafe {
                    if GetCapture() == hwnd {
                        ReleaseCapture();
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            if state.dragging.replace(false) {
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if state.hovered.replace(false) {
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[derive(Debug)]
pub struct Splitter {
    container: View,
    first: View,
    second: View,
    sash: Widget,
    state: Rc<SplitterState>,
}

#[inherit_methods(from = "self.container")]
impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let container = View::new(parent)?;
        let first = View::new(&container)?;
        let second = View::new(&container)?;

        let container_hwnd = container.as_container().as_win32();
        let sash = Widget::new(
            register_sash_class(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            container_hwnd,
        )?;
        let sash_hwnd = sash.as_widget().as_win32();
        let first_hwnd = first.as_widget().as_win32();
        let second_hwnd = second.as_widget().as_win32();

        let state = Rc::new(SplitterState {
            container_hwnd,
            first_hwnd,
            second_hwnd,
            sash_hwnd,
            orient,
            min_first: Cell::new(0.0),
            min_second: Cell::new(0.0),
            split_pos: Cell::new(0.0),
            desired_pos: Cell::new(None),
            laid_out: Cell::new(false),
            initialized: Cell::new(false),
            enabled: Cell::new(true),
            dragging: Cell::new(false),
            hovered: Cell::new(false),
            drag_start_screen: Cell::new(0),
            drag_start_pos: Cell::new(0.0),
            on_moved: Rc::new(Callback::new()),
        });
        state.zero_children();
        SPLITTER_STATES.with_borrow_mut(|map| {
            map.insert(sash_hwnd, state.clone());
        });

        Ok(Self {
            container,
            first,
            second,
            sash,
            state,
        })
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        self.first.as_container()
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        self.second.as_container()
    }

    pub fn orient(&self) -> Result<Orient> {
        Ok(self.state.orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        self.first.size()
    }

    pub fn second_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        self.second.size()
    }

    pub fn split_pos(&self) -> Result<f64> {
        if let Some(desired) = self.state.desired_pos.get() {
            Ok(desired)
        } else {
            Ok(self.state.split_pos.get())
        }
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let pos = if pos.is_finite() { pos.max(0.0) } else { 0.0 };
        self.state.initialized.set(true);
        let s = self.container.size()?;
        let total = if self.state.is_vertical() {
            s.height
        } else {
            s.width
        };
        if self.state.laid_out.get() && total > SASH_THICKNESS_LOGICAL {
            self.state.desired_pos.set(None);
            self.state.apply_layout_with_pos(pos, false);
        } else {
            self.state.desired_pos.set(Some(pos));
            self.state.split_pos.set(pos);
        }
        Ok(())
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        Ok((self.state.min_first.get(), self.state.min_second.get()))
    }

    pub fn set_min_sizes(&mut self, min_first: f64, min_second: f64) -> Result<()> {
        let min_first = if min_first.is_finite() {
            min_first.max(0.0)
        } else {
            0.0
        };
        let min_second = if min_second.is_finite() {
            min_second.max(0.0)
        } else {
            0.0
        };
        self.state.min_first.set(min_first);
        self.state.min_second.set(min_second);
        if self.state.laid_out.get() {
            let current = self.split_pos()?;
            self.state.apply_layout_with_pos(current, false);
        }
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        if !v {
            self.state.cancel_interaction();
        }
        self.container.set_visible(v)
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.state.enabled.get())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.state.enabled.set(v);
        if !v {
            self.state.cancel_interaction();
        }
        unsafe {
            InvalidateRect(self.state.sash_hwnd, null(), 0);
        }
        Ok(())
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.container.set_size(s)?;
        let total = if self.state.is_vertical() {
            s.height
        } else {
            s.width
        };
        if total > SASH_THICKNESS_LOGICAL {
            self.state.laid_out.set(true);
            let target = if let Some(desired) = self.state.desired_pos.take() {
                desired
            } else if self.state.initialized.get() {
                self.state.split_pos.get()
            } else {
                (total - SASH_THICKNESS_LOGICAL) * 0.5
            };
            self.state.initialized.set(true);
            self.state.apply_layout_with_pos(target, false);
        } else {
            self.state.zero_children();
        }
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let min_extent =
            self.state.min_first.get() + self.state.min_second.get() + SASH_THICKNESS_LOGICAL;
        let minimum = if self.state.is_vertical() {
            Size::new(0.0, min_extent)
        } else {
            Size::new(min_extent, 0.0)
        };
        Ok(Measurement::new(minimum, minimum))
    }

    pub async fn wait_moved(&self) {
        self.state.on_moved.wait().await
    }
}

impl Drop for Splitter {
    fn drop(&mut self) {
        self.state.cancel_interaction();
        let sash_hwnd = self.sash.as_widget().as_win32();
        SPLITTER_STATES.with_borrow_mut(|map| {
            if map
                .get(&sash_hwnd)
                .is_some_and(|existing| Rc::ptr_eq(existing, &self.state))
            {
                map.remove(&sash_hwnd);
            }
        });
    }
}

winio_handle::impl_as_widget!(Splitter, container);
