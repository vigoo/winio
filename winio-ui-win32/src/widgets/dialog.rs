use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    mem::MaybeUninit,
    ptr::null_mut,
    rc::Rc,
};

use futures_util::FutureExt;
use inherit_methods_macro::inherit_methods;
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
#[cfg(not(target_pointer_width = "64"))]
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW as GetWindowLongPtrW;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
    UI::{
        Input::KeyboardAndMouse::{
            EnableWindow, GetActiveWindow, GetFocus, IsWindowEnabled, SetActiveWindow,
        },
        WindowsAndMessaging::{
            BM_SETSTYLE, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, ES_MULTILINE, GWL_STYLE, GetClassNameW,
            GetClientRect, GetWindowRect, IDCANCEL, IDOK, IsWindow, IsWindowVisible, SW_HIDE,
            SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
            SetForegroundWindow, SetWindowPos, ShowWindow, WM_CLOSE, WM_DPICHANGED, WM_MOVE,
            WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WM_WINDOWPOSCHANGED, WS_CAPTION,
            WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU,
            WS_THICKFRAME,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{
    AsContainer, AsWidget, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow,
};
use winio_pollable::GlobalRuntime;
use winio_primitive::{Point, Size};
use winio_ui_windows_common::{syscall, window_use_dark_mode};

use crate::{
    Result,
    platform::dpi::DpiAware,
    refresh_background,
    widgets::{View, Widget, window_class_name},
};

struct DialogCallbacks {
    on_accept: Rc<Callback<()>>,
    on_cancel: Rc<Callback<()>>,
    default_button: Cell<Option<HWND>>,
}

thread_local! {
    static DIALOG_CALLBACKS: RefCell<HashMap<HWND, DialogCallbacks>> = RefCell::new(HashMap::new());
    static MODAL_OWNER_COUNTS: RefCell<HashMap<HWND, usize>> = RefCell::new(HashMap::new());
}

fn acquire_modal_owner(owner: HWND) {
    let should_disable = MODAL_OWNER_COUNTS.with_borrow_mut(|map| {
        let count = map.entry(owner).or_insert(0);
        *count += 1;
        *count == 1
    });
    if should_disable && unsafe { IsWindow(owner) } != 0 {
        unsafe { EnableWindow(owner, 0) };
    }
}

fn release_modal_owner(owner: HWND) {
    let should_enable = MODAL_OWNER_COUNTS.with_borrow_mut(|map| {
        if let Some(count) = map.get_mut(&owner) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                map.remove(&owner);
                return true;
            }
        }
        false
    });
    if should_enable && unsafe { IsWindow(owner) } != 0 {
        unsafe {
            EnableWindow(owner, 1);
            SetActiveWindow(owner);
            SetForegroundWindow(owner);
        }
    }
}

fn is_focused_multiline_edit() -> bool {
    let focus = unsafe { GetFocus() };
    if focus.is_null() {
        return false;
    }
    let mut class_buf = [0u16; 32];
    let len = unsafe { GetClassNameW(focus, class_buf.as_mut_ptr(), class_buf.len() as _) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    if !class_name.eq_ignore_ascii_case("EDIT") {
        return false;
    }
    let style = unsafe { GetWindowLongPtrW(focus, GWL_STYLE) } as u32;
    (style & ES_MULTILINE as u32) != 0
}

pub(crate) fn dispatch_dialog_command(hwnd: HWND, id: u32) -> bool {
    let info = DIALOG_CALLBACKS.with_borrow(|map| {
        let entry = map.get(&hwnd)?;
        if id == IDOK as u32 {
            Some((entry.on_accept.clone(), entry.default_button.get(), true))
        } else if id == IDCANCEL as u32 {
            Some((entry.on_cancel.clone(), None, false))
        } else {
            None
        }
    });
    if let Some((cb, default_button, is_ok)) = info {
        if is_ok {
            if is_focused_multiline_edit() {
                return false;
            }
            if let Some(btn) = default_button
                && unsafe { IsWindow(btn) } != 0
                && unsafe { IsWindowEnabled(btn) } == 0
            {
                return false;
            }
        }
        cb.signal::<GlobalRuntime>(());
        true
    } else {
        false
    }
}

#[derive(Debug)]
pub struct Dialog {
    handle: Widget,
    view: View,
    owner: Option<HWND>,
    modal: bool,
    owner_disabled: Cell<bool>,
    default_button: Option<HWND>,
    on_accept: Rc<Callback<()>>,
    on_cancel: Rc<Callback<()>>,
}

#[inherit_methods(from = "self.handle")]
impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        let owner_hwnd = owner.map(|w| w.as_win32());
        let mut style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        if resizable {
            style |= WS_THICKFRAME;
        }
        let ex_style = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT;
        let handle = Widget::new(
            window_class_name(),
            style,
            ex_style,
            owner_hwnd.unwrap_or(null_mut()),
        )?;
        handle.set_size(Size::new(360.0, 240.0))?;
        let hwnd = handle.as_window().as_win32();
        unsafe {
            window_use_dark_mode(hwnd)?;
            refresh_background(hwnd)?;
        }
        let view = View::new(&handle)?;
        let on_accept = Rc::new(Callback::new());
        let on_cancel = Rc::new(Callback::new());
        DIALOG_CALLBACKS.with_borrow_mut(|map| {
            map.insert(
                hwnd,
                DialogCallbacks {
                    on_accept: on_accept.clone(),
                    on_cancel: on_cancel.clone(),
                    default_button: Cell::new(None),
                },
            );
        });
        let this = Self {
            handle,
            view,
            owner: owner_hwnd,
            modal,
            owner_disabled: Cell::new(false),
            default_button: None,
            on_accept,
            on_cancel,
        };
        this.update_view()?;
        Ok(this)
    }

    fn restore_owner(&self) {
        if self.owner_disabled.replace(false)
            && let Some(owner) = self.owner
        {
            release_modal_owner(owner);
        }
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        let hwnd = self.handle.as_window().as_win32();
        if v {
            if self.modal
                && !self.owner_disabled.get()
                && let Some(owner) = self.owner
            {
                acquire_modal_owner(owner);
                self.owner_disabled.set(true);
            }
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            self.update_view()?;
        } else {
            self.restore_owner();
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        Ok(())
    }

    pub fn loc(&self) -> Result<Point> {
        let hwnd = self.handle.as_window().as_win32();
        let mut rect = MaybeUninit::uninit();
        syscall!(BOOL, unsafe { GetWindowRect(hwnd, rect.as_mut_ptr()) })?;
        let rect = unsafe { rect.assume_init() };
        Ok(self.handle.point_d2l((rect.left, rect.top)))
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        let hwnd = self.handle.as_window().as_win32();
        let (x, y) = self.handle.point_l2d(p);
        syscall!(
            BOOL,
            SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER)
        )?;
        Ok(())
    }

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.handle.set_size(v)?;
        self.update_view()
    }

    pub fn client_size(&self) -> Result<Size> {
        self.update_view()?;
        self.view.size()
    }

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        unsafe { winio_ui_windows_common::grab_hwnd_png(self.as_window().as_win32(), path) }
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        if let Some(old) = self.default_button.take()
            && unsafe { IsWindow(old) } != 0
        {
            unsafe {
                SendMessageW(old, BM_SETSTYLE, BS_PUSHBUTTON as _, 1);
            }
        }
        if let Some(btn) = button {
            let hwnd = btn.as_win32();
            unsafe {
                SendMessageW(hwnd, BM_SETSTYLE, BS_DEFPUSHBUTTON as _, 1);
            }
            self.default_button = Some(hwnd);
        }
        let dlg_hwnd = self.handle.as_window().as_win32();
        DIALOG_CALLBACKS.with_borrow(|map| {
            if let Some(entry) = map.get(&dlg_hwnd) {
                entry.default_button.set(self.default_button);
            }
        });
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        let hwnd = self.handle.as_window().as_win32();
        let mut dlg_rect = MaybeUninit::<RECT>::uninit();
        syscall!(BOOL, unsafe { GetWindowRect(hwnd, dlg_rect.as_mut_ptr()) })?;
        let dlg_rect = unsafe { dlg_rect.assume_init() };
        let dlg_w = dlg_rect.right - dlg_rect.left;
        let dlg_h = dlg_rect.bottom - dlg_rect.top;

        let ref_hwnd = self.owner.unwrap_or(hwnd);
        let monitor = unsafe { MonitorFromWindow(ref_hwnd, MONITOR_DEFAULTTOPRIMARY) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            rcMonitor: unsafe { std::mem::zeroed() },
            rcWork: unsafe { std::mem::zeroed() },
            dwFlags: 0,
        };
        let work = if !monitor.is_null() && unsafe { GetMonitorInfoW(monitor, &mut mi) } != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            }
        };

        let target = if let Some(owner) = self.owner {
            let mut owner_rect = MaybeUninit::<RECT>::uninit();
            if unsafe { GetWindowRect(owner, owner_rect.as_mut_ptr()) } != 0 {
                unsafe { owner_rect.assume_init() }
            } else {
                work
            }
        } else {
            work
        };

        let mut x = target.left + (target.right - target.left - dlg_w) / 2;
        let mut y = target.top + (target.bottom - target.top - dlg_h) / 2;
        let max_x = (work.right - dlg_w).max(work.left);
        let max_y = (work.bottom - dlg_h).max(work.top);
        x = x.clamp(work.left, max_x);
        y = y.clamp(work.top, max_y);

        syscall!(
            BOOL,
            SetWindowPos(
                hwnd,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        )?;
        Ok(())
    }

    fn update_view(&self) -> Result<()> {
        let handle = self.handle.as_window().as_win32();
        let mut rect = MaybeUninit::uninit();
        syscall!(BOOL, unsafe { GetClientRect(handle, rect.as_mut_ptr()) })?;
        let rect = unsafe { rect.assume_init() };
        let width = (rect.right - rect.left).max(0);
        let height = (rect.bottom - rect.top).max(0);
        let view_hwnd = self.view.as_widget().as_win32();
        let dpi = self.handle.dpi();
        let cur_size = self.view.size()?.to_device(dpi);
        if (
            cur_size.width.round() as i32,
            cur_size.height.round() as i32,
        ) != (width, height)
        {
            syscall!(
                BOOL,
                SetWindowPos(
                    view_hwnd,
                    null_mut(),
                    0,
                    0,
                    width,
                    height,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            )?;
        }
        Ok(())
    }

    pub async fn wait_size(&self) {
        let f1 = self.handle.wait(WM_SIZE).map(|_| ());
        let f2 = self.handle.wait(WM_WINDOWPOSCHANGED).map(|_| ());
        futures_util::future::select(std::pin::pin!(f1), std::pin::pin!(f2)).await;
        let _ = self.update_view();
    }

    pub async fn wait_move(&self) {
        let f1 = self.handle.wait(WM_MOVE).map(|_| ());
        let f2 = self.handle.wait(WM_WINDOWPOSCHANGED).map(|_| ());
        futures_util::future::select(std::pin::pin!(f1), std::pin::pin!(f2)).await;
    }

    pub async fn wait_close(&self) {
        self.handle.wait(WM_CLOSE).await;
    }

    pub async fn wait_accept(&self) {
        self.on_accept.wait().await;
    }

    pub async fn wait_cancel(&self) {
        self.on_cancel.wait().await;
    }

    pub async fn wait_theme_changed(&self) {
        let f1 = self.handle.wait(WM_THEMECHANGED).map(|_| ());
        let f2 = self.handle.wait(WM_SETTINGCHANGE).map(|_| ());
        futures_util::future::select(std::pin::pin!(f1), std::pin::pin!(f2)).await;
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.handle.wait(WM_DPICHANGED).await;
        let _ = self.update_view();
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        let hwnd = self.handle.as_window().as_win32();
        DIALOG_CALLBACKS.with_borrow_mut(|map| {
            map.remove(&hwnd);
        });
        // CRITICAL: Re-enable and reactivate the owner window *before*
        // `DestroyWindow` runs in `OwnedWindow::drop`, so Windows never sends
        // the owner window behind other applications.
        self.restore_owner();
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        self.handle.as_window()
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        self.view.as_container()
    }
}

pub fn app_grab_active_dialog_png(path: &std::path::Path) -> Result<bool> {
    let active = unsafe { GetActiveWindow() };
    let target = DIALOG_CALLBACKS.with_borrow(|map| {
        if !active.is_null()
            && map.contains_key(&active)
            && unsafe { IsWindow(active) != 0 && IsWindowVisible(active) != 0 }
        {
            return Some(active);
        }
        map.keys()
            .copied()
            .find(|&hwnd| unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 })
    });
    match target {
        Some(hwnd) => unsafe { winio_ui_windows_common::grab_hwnd_png(hwnd, path) },
        None => Ok(false),
    }
}
