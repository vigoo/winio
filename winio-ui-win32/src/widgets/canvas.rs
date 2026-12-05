use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
    sync::Once,
};
#[cfg(feature = "accessibility")]
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
};

use inherit_methods_macro::inherit_methods;
use widestring::u16cstr;
use windows::Win32::{
    Foundation::D2DERR_RECREATE_TARGET,
    Graphics::{
        Direct2D::{
            Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
            D2D1_DC_INITIALIZE_MODE, D2D1_DC_INITIALIZE_MODE_COPY, D2D1_FEATURE_LEVEL_DEFAULT,
            D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_HARDWARE,
            D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_RENDER_TARGET_USAGE_NONE,
            ID2D1GdiInteropRenderTarget, ID2D1GdiInteropRenderTarget_Vtbl, ID2D1HwndRenderTarget,
            ID2D1RenderTarget,
        },
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_core::Interface as _;
#[cfg(feature = "accessibility")]
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP, WM_GETOBJECT};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, HBITMAP, HDC,
        HGDIOBJ, SRCCOPY, ScreenToClient, SelectObject,
    },
    UI::{
        Controls::WM_MOUSELEAVE,
        Input::KeyboardAndMouse::{
            GetCapture, GetDoubleClickTime, GetFocus, ReleaseCapture, SetCapture, SetFocus,
            TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_APPS,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, DLGC_WANTALLKEYS, DLGC_WANTARROWS, DLGC_WANTCHARS,
            DLGC_WANTTAB, DefWindowProcW, GA_ROOT, GetAncestor, GetClientRect, GetCursorPos,
            GetMessageTime, GetSystemMetrics, HCURSOR, HTCLIENT, IDC_ARROW, IDC_CROSS, IDC_HAND,
            IDC_IBEAM, IDC_NO, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE,
            IsWindow, LoadCursorW, RegisterClassExW, SM_CXDOUBLECLK, SM_CYDOUBLECLK,
            SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES, SetCursor, SystemParametersInfoW,
            WHEEL_DELTA, WM_CAPTURECHANGED, WM_CHAR, WM_CONTEXTMENU, WM_ERASEBKGND, WM_GETDLGCODE,
            WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
            WM_MOUSEWHEEL, WM_PRINTCLIENT, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
            WM_SETCURSOR, WM_SETFOCUS, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDBLCLK,
            WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSEXW, WS_CHILD, WS_TABSTOP, WS_VISIBLE,
            WindowFromPoint,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget};
use winio_pollable::GlobalRuntime;
use winio_primitive::{
    CursorShape, KeyEvent, MouseButton, MouseEvent, MouseMoveEvent, MouseWheelEvent, Point, Size,
    Vector, WheelDeltaMode,
};
use winio_ui_windows_common::{
    Backdrop, ContextOwner, KeyCharCallback, d2d1_factory, dwrite_factory,
    get_current_module_handle, is_dark_mode_allowed_for_app, syscall,
};
pub use winio_ui_windows_common::{
    Brush, DrawingContext, DrawingImage, DrawingPath, DrawingPathBuilder, Pen,
};

use crate::{
    Result, get_backdrop,
    platform::{
        dpi::{DpiAware, get_dpi_for_window},
        keyboard::{current_modifiers, key_event_from_msg},
    },
    widgets::Widget,
};

fn register_canvas_class() -> *const u16 {
    static REGISTER: Once = Once::new();
    let class_name = u16cstr!("WinioCanvasClass").as_ptr();
    REGISTER.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(DefWindowProcW),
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

fn load_cursor(shape: CursorShape) -> HCURSOR {
    let id = match shape {
        CursorShape::Default => IDC_ARROW,
        CursorShape::Pointer | CursorShape::OpenHand => IDC_HAND,
        CursorShape::ClosedHand | CursorShape::Move => IDC_SIZEALL,
        CursorShape::Crosshair => IDC_CROSS,
        CursorShape::Text => IDC_IBEAM,
        CursorShape::ResizeWE => IDC_SIZEWE,
        CursorShape::ResizeNS => IDC_SIZENS,
        CursorShape::ResizeNWSE => IDC_SIZENWSE,
        CursorShape::ResizeNESW => IDC_SIZENESW,
        CursorShape::NotAllowed => IDC_NO,
        _ => IDC_ARROW,
    };
    unsafe { LoadCursorW(null_mut(), id) }
}

fn wheel_scroll_lines() -> f64 {
    let mut lines: u32 = 3;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            std::ptr::addr_of_mut!(lines).cast(),
            0,
        );
    }
    if lines == u32::MAX { 3.0 } else { lines as f64 }
}

fn wheel_scroll_chars() -> f64 {
    let mut chars: u32 = 3;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLCHARS,
            0,
            std::ptr::addr_of_mut!(chars).cast(),
            0,
        );
    }
    if chars == u32::MAX { 3.0 } else { chars as f64 }
}

#[cfg(feature = "accessibility")]
const WM_APP_A11Y_ACTION: u32 = WM_APP + 0x41;

#[cfg(feature = "accessibility")]
struct A11yTreeSnapshot {
    nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    tree: accesskit::TreeInfo,
    tree_id: accesskit::TreeId,
    focus: accesskit::NodeId,
}

#[cfg(feature = "accessibility")]
impl A11yTreeSnapshot {
    fn from_initial(update: &accesskit::TreeUpdate) -> Self {
        let root_id = update
            .tree
            .as_ref()
            .map(|t| t.root)
            .or_else(|| update.nodes.first().map(|(id, _)| *id))
            .unwrap_or(update.focus);
        let mut snap = Self {
            nodes: HashMap::new(),
            tree: update
                .tree
                .clone()
                .unwrap_or_else(|| accesskit::TreeInfo::new(root_id)),
            tree_id: update.tree_id,
            focus: update.focus,
        };
        snap.apply(update);
        snap
    }

    fn apply(&mut self, update: &accesskit::TreeUpdate) {
        if let Some(tree) = &update.tree {
            self.tree = tree.clone();
        }
        self.tree_id = update.tree_id;
        self.focus = update.focus;
        for (id, node) in &update.nodes {
            self.nodes.insert(*id, node.clone());
        }
        let mut reachable = HashSet::new();
        let mut stack = vec![self.tree.root];
        while let Some(id) = stack.pop() {
            if reachable.insert(id)
                && let Some(node) = self.nodes.get(&id)
            {
                stack.extend(node.children().iter().copied());
            }
        }
        self.nodes.retain(|id, _| reachable.contains(id));
    }

    fn to_full_update(&self) -> accesskit::TreeUpdate {
        accesskit::TreeUpdate {
            nodes: self
                .nodes
                .iter()
                .map(|(id, node)| (*id, node.clone()))
                .collect(),
            tree: Some(self.tree.clone()),
            tree_id: self.tree_id,
            focus: self.focus,
        }
    }
}

#[cfg(feature = "accessibility")]
struct Win32A11yShared {
    hwnd: Option<usize>,
    pending: VecDeque<accesskit::ActionRequest>,
}

#[cfg(feature = "accessibility")]
struct Win32A11yActionHandler {
    shared: Arc<Mutex<Win32A11yShared>>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for Win32A11yActionHandler {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if let Ok(mut shared) = self.shared.lock()
            && let Some(hwnd_raw) = shared.hwnd
        {
            shared.pending.push_back(request);
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_APP_A11Y_ACTION, 0, 0);
            }
        }
    }
}

#[cfg(feature = "accessibility")]
struct Win32A11yActivationHandler {
    snapshot: A11yTreeSnapshot,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActivationHandler for Win32A11yActivationHandler {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        Some(self.snapshot.to_full_update())
    }
}

#[cfg(feature = "accessibility")]
struct Win32A11y {
    adapter: accesskit_windows::Adapter,
    activation: Win32A11yActivationHandler,
    shared: Arc<Mutex<Win32A11yShared>>,
}

#[cfg(feature = "accessibility")]
impl std::fmt::Debug for Win32A11y {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Win32A11y").finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct CanvasState {
    mouse_move: Callback<MouseMoveEvent>,
    mouse_enter: Callback<()>,
    mouse_leave: Callback<()>,
    mouse_down: Callback<MouseEvent>,
    mouse_up: Callback<MouseEvent>,
    mouse_wheel: Callback<MouseWheelEvent>,
    key_down: Callback<KeyEvent>,
    key_up: Callback<KeyEvent>,
    key_char: KeyCharCallback,
    focus_in: Callback<()>,
    focus_out: Callback<()>,
    context_menu: Callback<Point>,
    #[cfg(feature = "accessibility")]
    accessibility_action: Callback<accesskit::ActionRequest>,
    #[cfg(feature = "accessibility")]
    a11y: RefCell<Option<Win32A11y>>,
    cursor: Cell<CursorShape>,
    tracking_leave: Cell<bool>,
    captured: Cell<bool>,
    last_click_time: Cell<u32>,
    last_click_button: Cell<Option<MouseButton>>,
    last_click_pos: Cell<(i32, i32)>,
    click_count: Cell<u8>,
    capture_bitmap: Cell<HBITMAP>,
    capture_size: Cell<(i32, i32)>,
}

impl Drop for CanvasState {
    fn drop(&mut self) {
        let bmp = self.capture_bitmap.replace(null_mut());
        if !bmp.is_null() {
            unsafe {
                DeleteObject(bmp as HGDIOBJ);
            }
        }
    }
}

impl CanvasState {
    fn clear_capture_snapshot(&self) {
        let bmp = self.capture_bitmap.replace(null_mut());
        if !bmp.is_null() {
            unsafe {
                DeleteObject(bmp as HGDIOBJ);
            }
        }
        self.capture_size.set((0, 0));
    }

    fn update_capture_snapshot(&self, target: &ID2D1RenderTarget) {
        if !winio_ui_windows_common::canvas_capture_enabled() {
            return;
        }
        let Ok(interop) = target.cast::<ID2D1GdiInteropRenderTarget>() else {
            return;
        };
        let pixel_size = unsafe { target.GetPixelSize() };
        let w = pixel_size.width as i32;
        let h = pixel_size.height as i32;
        if w <= 0 || h <= 0 {
            self.clear_capture_snapshot();
            return;
        }
        // `winio-windows-subset` exposes `GetDC` as raw vtable slot 3 on
        // `ID2D1GdiInteropRenderTarget` (`IUnknown` = 3 slots, `GetDC`, `ReleaseDC`).
        const {
            assert!(size_of::<ID2D1GdiInteropRenderTarget_Vtbl>() == 5 * size_of::<usize>());
        }
        type GetDcFn = unsafe extern "system" fn(
            *mut core::ffi::c_void,
            D2D1_DC_INITIALIZE_MODE,
            *mut HDC,
        ) -> windows_core::HRESULT;
        let mut d2d_dc: HDC = null_mut();
        let hr = unsafe {
            let vtable = windows_core::Interface::vtable(&interop);
            let fn_addr = *((vtable as *const _ as *const usize).add(3));
            if fn_addr == 0 {
                return;
            }
            let get_dc: GetDcFn = std::mem::transmute::<usize, GetDcFn>(fn_addr);
            get_dc(
                windows_core::Interface::as_raw(&interop),
                D2D1_DC_INITIALIZE_MODE_COPY,
                &mut d2d_dc,
            )
        };
        if hr.is_err() || d2d_dc.is_null() {
            return;
        }
        unsafe {
            let mem_dc = CreateCompatibleDC(d2d_dc);
            if !mem_dc.is_null() {
                let mut bmp = self.capture_bitmap.get();
                if bmp.is_null() || self.capture_size.get() != (w, h) {
                    if !bmp.is_null() {
                        DeleteObject(bmp as HGDIOBJ);
                    }
                    bmp = CreateCompatibleBitmap(d2d_dc, w, h);
                    self.capture_bitmap.set(bmp);
                    self.capture_size.set((w, h));
                }
                if !bmp.is_null() {
                    let old = SelectObject(mem_dc, bmp as HGDIOBJ);
                    BitBlt(mem_dc, 0, 0, w, h, d2d_dc, 0, 0, SRCCOPY);
                    if !old.is_null() {
                        SelectObject(mem_dc, old);
                    }
                }
                DeleteDC(mem_dc);
            }
            let empty_update = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let _ = interop.ReleaseDC(Some(&empty_update));
        }
    }

    fn paint_capture_snapshot(&self, dst_dc: HDC) -> bool {
        let bmp = self.capture_bitmap.get();
        let (w, h) = self.capture_size.get();
        if bmp.is_null() || dst_dc.is_null() || w <= 0 || h <= 0 {
            return false;
        }
        unsafe {
            let mem_dc = CreateCompatibleDC(dst_dc);
            if mem_dc.is_null() {
                return false;
            }
            let old = SelectObject(mem_dc, bmp as HGDIOBJ);
            let ok = BitBlt(dst_dc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY) != 0;
            if !old.is_null() {
                SelectObject(mem_dc, old);
            }
            DeleteDC(mem_dc);
            ok
        }
    }
    fn next_click_count(&self, button: MouseButton, pos: (i32, i32), is_dblclk: bool) -> u8 {
        let now = unsafe { GetMessageTime() as u32 };
        let dbl_time = unsafe { GetDoubleClickTime() };
        let max_dx = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(2) };
        let max_dy = unsafe { (GetSystemMetrics(SM_CYDOUBLECLK) / 2).max(2) };
        let elapsed = now.wrapping_sub(self.last_click_time.get());
        let (lx, ly) = self.last_click_pos.get();
        let same_spot = self.last_click_button.get() == Some(button)
            && elapsed <= dbl_time
            && (pos.0 - lx).abs() <= max_dx
            && (pos.1 - ly).abs() <= max_dy;
        let count = if same_spot {
            self.click_count
                .get()
                .saturating_add(1)
                .max(if is_dblclk { 2 } else { 1 })
        } else if is_dblclk {
            2
        } else {
            1
        };
        self.last_click_time.set(now);
        self.last_click_button.set(Some(button));
        self.last_click_pos.set(pos);
        self.click_count.set(count);
        count
    }
}

#[inline]
fn client_point_d2l(hwnd: HWND, pos: (i32, i32)) -> Point {
    let dpi = get_dpi_for_window(hwnd);
    Point::new(pos.0 as f64, pos.1 as f64).to_logical(dpi)
}

unsafe extern "system" fn canvas_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // Keep the state alive across callbacks that may drop the canvas.
    let state = data as *const CanvasState;
    unsafe { Rc::increment_strong_count(state) };
    let state = unsafe { Rc::from_raw(state) };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PRINTCLIENT => {
            if state.paint_capture_snapshot(wparam as HDC) {
                0
            } else {
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            }
        }
        m if m == winio_ui_windows_common::canvas_capture_message() && m != 0 => {
            if state.paint_capture_snapshot(wparam as HDC) {
                1
            } else {
                0
            }
        }
        WM_GETDLGCODE => {
            (DLGC_WANTALLKEYS | DLGC_WANTARROWS | DLGC_WANTCHARS | DLGC_WANTTAB) as LRESULT
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_LBUTTONDBLCLK
        | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_XBUTTONDBLCLK => {
            let (button, is_dblclk, is_xbtn) = match msg {
                WM_LBUTTONDOWN => (MouseButton::Left, false, false),
                WM_LBUTTONDBLCLK => (MouseButton::Left, true, false),
                WM_RBUTTONDOWN => (MouseButton::Right, false, false),
                WM_RBUTTONDBLCLK => (MouseButton::Right, true, false),
                WM_MBUTTONDOWN => (MouseButton::Middle, false, false),
                WM_MBUTTONDBLCLK => (MouseButton::Middle, true, false),
                WM_XBUTTONDOWN => (MouseButton::Other, false, true),
                WM_XBUTTONDBLCLK => (MouseButton::Other, true, true),
                _ => unreachable!(),
            };
            if matches!(
                button,
                MouseButton::Left | MouseButton::Right | MouseButton::Middle
            ) {
                unsafe { SetFocus(hwnd) };
            }
            let raw = unpack_lparam_point(lparam);
            let pos = client_point_d2l(hwnd, raw);
            let click_count = state.next_click_count(button, raw, is_dblclk);
            state.mouse_down.signal::<GlobalRuntime>(MouseEvent::new(
                pos,
                button,
                current_modifiers(),
                click_count,
            ));
            if is_xbtn { 1 } else { 0 }
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
            let (button, is_xbtn) = match msg {
                WM_LBUTTONUP => (MouseButton::Left, false),
                WM_RBUTTONUP => (MouseButton::Right, false),
                WM_MBUTTONUP => (MouseButton::Middle, false),
                WM_XBUTTONUP => (MouseButton::Other, true),
                _ => unreachable!(),
            };
            let pos = client_point_d2l(hwnd, unpack_lparam_point(lparam));
            let click_count = state.click_count.get().max(1);
            state.mouse_up.signal::<GlobalRuntime>(MouseEvent::new(
                pos,
                button,
                current_modifiers(),
                click_count,
            ));
            if msg == WM_RBUTTONUP {
                // Allow DefWindowProcW to synthesize WM_CONTEXTMENU on right-click,
                // guarding against the callback having destroyed the window.
                if unsafe { IsWindow(hwnd) != 0 } {
                    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
                } else {
                    0
                }
            } else if is_xbtn {
                1
            } else {
                0
            }
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave.replace(true) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                state.mouse_enter.signal::<GlobalRuntime>(());
            }
            let pos = client_point_d2l(hwnd, unpack_lparam_point(lparam));
            state
                .mouse_move
                .signal::<GlobalRuntime>(MouseMoveEvent::new(pos, current_modifiers()));
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave.set(false);
            state.mouse_leave.signal::<GlobalRuntime>(());
            0
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let (sx, sy) = unpack_lparam_point(lparam);
            let mut pt = POINT { x: sx, y: sy };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            let pos = client_point_d2l(hwnd, (pt.x, pt.y));
            let notches = ((wparam >> 16) & 0xFFFF) as i16 as f64 / WHEEL_DELTA as f64;
            let delta = if msg == WM_MOUSEWHEEL {
                Vector::new(0.0, notches * wheel_scroll_lines())
            } else {
                Vector::new(notches * wheel_scroll_chars(), 0.0)
            };
            state
                .mouse_wheel
                .signal::<GlobalRuntime>(MouseWheelEvent::new(
                    delta,
                    WheelDeltaMode::Lines,
                    pos,
                    current_modifiers(),
                ));
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                unsafe { SetCursor(load_cursor(state.cursor.get())) };
                1
            } else {
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            }
        }
        WM_SETFOCUS => {
            #[cfg(feature = "accessibility")]
            {
                let events = state
                    .a11y
                    .borrow_mut()
                    .as_mut()
                    .and_then(|a| a.adapter.update_window_focus_state(true));
                if let Some(events) = events {
                    events.raise();
                }
            }
            state.focus_in.signal::<GlobalRuntime>(());
            0
        }
        WM_KILLFOCUS => {
            #[cfg(feature = "accessibility")]
            {
                let events = state
                    .a11y
                    .borrow_mut()
                    .as_mut()
                    .and_then(|a| a.adapter.update_window_focus_state(false));
                if let Some(events) = events {
                    events.raise();
                }
            }
            state.focus_out.signal::<GlobalRuntime>(());
            0
        }
        #[cfg(feature = "accessibility")]
        WM_GETOBJECT => {
            let result = {
                let mut a11y = state.a11y.borrow_mut();
                a11y.as_mut().and_then(|a| {
                    a.adapter.handle_wm_getobject(
                        accesskit_windows::WPARAM(wparam),
                        accesskit_windows::LPARAM(lparam),
                        &mut a.activation,
                    )
                })
            };
            if let Some(result) = result {
                let lres: accesskit_windows::LRESULT = result.into();
                lres.0
            } else {
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            }
        }
        #[cfg(feature = "accessibility")]
        WM_APP_A11Y_ACTION => {
            let (shared, actions) = {
                let a11y = state.a11y.borrow();
                match a11y.as_ref() {
                    Some(a) => {
                        let drained: Vec<_> = a
                            .shared
                            .lock()
                            .map(|mut s| s.pending.drain(..).collect())
                            .unwrap_or_default();
                        (Some(a.shared.clone()), drained)
                    }
                    None => (None, Vec::new()),
                }
            };
            if let Some(shared) = shared {
                for req in actions {
                    let is_alive = shared.lock().map(|s| s.hwnd.is_some()).unwrap_or(false);
                    if !is_alive {
                        break;
                    }
                    state.accessibility_action.signal::<GlobalRuntime>(req);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            state.captured.set(false);
            0
        }
        WM_CONTEXTMENU => {
            let pos = if lparam == -1 {
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                unsafe { GetClientRect(hwnd, &mut rect) };
                client_point_d2l(
                    hwnd,
                    ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2),
                )
            } else {
                let (sx, sy) = unpack_lparam_point(lparam);
                let mut pt = POINT { x: sx, y: sy };
                unsafe { ScreenToClient(hwnd, &mut pt) };
                client_point_d2l(hwnd, (pt.x, pt.y))
            };
            state.context_menu.signal::<GlobalRuntime>(pos);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let is_down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
            let event = key_event_from_msg(wparam, lparam, is_down);
            // Preserve native system shortcuts (Alt+F4) and Menu-key WM_CONTEXTMENU.
            let result = if matches!(msg, WM_SYSKEYDOWN | WM_SYSKEYUP)
                || (msg == WM_KEYUP && wparam == VK_APPS as usize)
            {
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            } else {
                0
            };
            if is_down {
                state.key_down.signal::<GlobalRuntime>(event);
            } else {
                state.key_up.signal::<GlobalRuntime>(event);
            }
            result
        }
        WM_CHAR | WM_SYSCHAR => {
            let result = if msg == WM_SYSCHAR {
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            } else {
                0
            };
            let repeat = (lparam as usize) & 0xffff;
            state.key_char.signal_utf16(wparam as u16, repeat);
            result
        }
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

#[derive(Debug)]
pub(crate) struct CanvasImpl {
    state: Rc<CanvasState>,
    handle: Widget,
}

impl Drop for CanvasImpl {
    fn drop(&mut self) {
        #[cfg(feature = "accessibility")]
        {
            if let Some(a11y) = self.state.a11y.borrow_mut().take()
                && let Ok(mut shared) = a11y.shared.lock()
            {
                shared.hwnd = None;
                shared.pending.clear();
            }
        }
        let hwnd = self.handle.as_widget().as_win32();
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            RemoveWindowSubclass(hwnd, Some(canvas_wnd_proc), 0);
        }
    }
}

#[inherit_methods(from = "self.handle")]
impl CanvasImpl {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = Widget::new(
            register_canvas_class(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            0,
            parent.as_container().as_win32(),
        )?;
        let state = Rc::new(CanvasState::default());
        syscall!(
            BOOL,
            SetWindowSubclass(
                handle.as_widget().as_win32(),
                Some(canvas_wnd_proc),
                0,
                Rc::as_ptr(&state) as usize
            )
        )?;
        Ok(Self { state, handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        self.state.cursor.set(cursor);
        let hwnd = self.handle.as_widget().as_win32();
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCapture() == hwnd || (GetCursorPos(&mut pt) != 0 && WindowFromPoint(pt) == hwnd) {
                SetCursor(load_cursor(cursor));
            }
        }
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        let hwnd = self.handle.as_widget().as_win32();
        unsafe {
            if capture {
                SetCapture(hwnd);
                self.state.captured.set(true);
            } else {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                self.state.captured.set(false);
            }
        }
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        unsafe { SetFocus(self.handle.as_widget().as_win32()) };
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(unsafe { GetFocus() } == self.handle.as_widget().as_win32())
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.state.mouse_down.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.state.mouse_up.wait().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.state.mouse_move.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.state.mouse_enter.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.state.mouse_leave.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.state.mouse_wheel.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.state.key_down.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.state.key_up.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.state.key_char.wait().await
    }

    pub async fn wait_focus_in(&self) {
        self.state.focus_in.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.state.focus_out.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.state.context_menu.wait().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        if self.state.a11y.borrow().is_some() {
            return self.update_accessibility(initial_tree);
        }
        let hwnd = self.handle.as_widget().as_win32();
        let is_focused = unsafe { GetFocus() } == hwnd;
        let shared = Arc::new(Mutex::new(Win32A11yShared {
            hwnd: Some(hwnd as usize),
            pending: VecDeque::new(),
        }));
        let action_handler = Win32A11yActionHandler {
            shared: shared.clone(),
        };
        let adapter = accesskit_windows::Adapter::new(
            accesskit_windows::HWND(hwnd),
            is_focused,
            action_handler,
        );
        *self.state.a11y.borrow_mut() = Some(Win32A11y {
            adapter,
            activation: Win32A11yActivationHandler {
                snapshot: A11yTreeSnapshot::from_initial(&initial_tree),
            },
            shared,
        });
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        let events = {
            let mut a11y = self.state.a11y.borrow_mut();
            if let Some(a) = a11y.as_mut() {
                a.activation.snapshot.apply(&update);
                a.adapter.update_if_active(|| update)
            } else {
                None
            }
        };
        if let Some(events) = events {
            events.raise();
        }
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        self.state.accessibility_action.wait().await
    }
}

#[inline]
fn unpack_lparam_point(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam & 0xFFFF) as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as i16 as i32,
    )
}

winio_handle::impl_as_widget!(CanvasImpl, handle);

fn create_target(handle: HWND) -> Result<ID2D1HwndRenderTarget> {
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd: handle,
        pixelSize: D2D_SIZE_U::default(),
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    let make = |usage| unsafe {
        d2d1_factory()?.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 0.0,
                dpiY: 0.0,
                usage,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            },
            &hwnd_props,
        )
    };
    make(D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE).or_else(|_| make(D2D1_RENDER_TARGET_USAGE_NONE))
}

#[derive(Debug)]
pub struct Canvas {
    handle: CanvasImpl,
    target: ID2D1HwndRenderTarget,
}

#[inherit_methods(from = "self.handle")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = CanvasImpl::new(parent)?;
        let target = create_target(handle.as_widget().as_win32())?;
        Ok(Self { handle, target })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        unsafe {
            let size = self.handle.handle.size_l2d(self.handle.size()?);
            let target_size = D2D_SIZE_U {
                width: size.0.max(0) as u32,
                height: size.1.max(0) as u32,
            };
            for attempt in 0..2 {
                match self.target.Resize(&target_size) {
                    Ok(()) => break,
                    Err(e) if attempt == 0 && e.code() == D2DERR_RECREATE_TARGET => {
                        self.handle_lost()?;
                    }
                    Err(e) => return Err(e),
                }
            }
            self.target.BeginDraw();
            let parent_backdrop =
                get_backdrop(GetAncestor(self.handle.as_widget().as_win32(), GA_ROOT))?;
            let clear_color = if !matches!(parent_backdrop, Backdrop::None) {
                None
            } else if is_dark_mode_allowed_for_app() {
                const DARK: f32 = 32.0 / 255.0;
                Some(D2D1_COLOR_F {
                    r: DARK,
                    g: DARK,
                    b: DARK,
                    a: 1.0,
                })
            } else {
                Some(D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                })
            };
            self.target
                .Clear(clear_color.as_ref().map(|c| c as *const _));
        }
        Ok(DrawingContext::new(
            d2d1_factory()?.clone().into(),
            dwrite_factory()?.clone(),
            self.target.clone().into(),
            Some(self),
        ))
    }

    fn handle_lost(&mut self) -> Result<()> {
        self.handle.state.clear_capture_snapshot();
        self.target = create_target(self.handle.as_widget().as_win32())?;
        Ok(())
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.handle.wait_mouse_down().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.handle.wait_mouse_up().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.handle.wait_mouse_move().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.handle.wait_mouse_enter().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.handle.wait_mouse_leave().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.handle.wait_mouse_wheel().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.handle.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.handle.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.handle.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.handle.wait_focus_in().await
    }

    pub async fn wait_focus_out(&self) {
        self.handle.wait_focus_out().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.handle.wait_context_menu().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        self.handle.enable_accessibility(initial_tree)
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        self.handle.update_accessibility(update)
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        self.handle.wait_accessibility_action().await
    }
}

winio_handle::impl_as_widget!(Canvas, handle);

impl ContextOwner for Canvas {
    fn end_draw(&mut self, target: &ID2D1RenderTarget) -> Result<()> {
        self.handle.state.update_capture_snapshot(target);
        unsafe {
            match target.EndDraw(None, None).ok() {
                Ok(()) => Ok(()),
                Err(e) if e.code() == D2DERR_RECREATE_TARGET => self.handle_lost(),
                Err(e) => Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_lparam(x: i16, y: i16) -> LPARAM {
        ((x as u16 as usize) | ((y as u16 as usize) << 16)) as LPARAM
    }

    #[test]
    fn unpack_lparam_point_sign_extends_negative_coords() {
        assert_eq!(unpack_lparam_point(pack_lparam(0, 0)), (0, 0));
        assert_eq!(unpack_lparam_point(pack_lparam(1920, 1080)), (1920, 1080));
        assert_eq!(unpack_lparam_point(pack_lparam(-100, -200)), (-100, -200));
        assert_eq!(unpack_lparam_point(pack_lparam(-1, -1)), (-1, -1));
        assert_eq!(
            unpack_lparam_point(pack_lparam(i16::MIN, i16::MAX)),
            (i16::MIN as i32, i16::MAX as i32)
        );
    }
}
