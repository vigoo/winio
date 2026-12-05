use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    mem::MaybeUninit,
    rc::Rc,
};

use send_wrapper::SendWrapper;
use windows::{System::VirtualKey, Win32::Foundation::E_NOINTERFACE};
use windows_core::{EventRevoker, HSTRING, Interface, Weak};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
#[cfg(not(target_pointer_width = "64"))]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongW as SetWindowLongPtrW;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{EnableWindow, GetActiveWindow, SetActiveWindow},
        WindowsAndMessaging::{
            GWLP_HWNDPARENT, GetClientRect, GetWindowRect, IsWindow, IsWindowVisible,
            SetForegroundWindow,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_pollable::GlobalRuntime;
use winio_primitive::{Modifiers, Point, Size};
use winio_ui_windows_common::{Backdrop, set_backdrop, syscall, window_use_dark_mode};
use winui3::Microsoft::UI::{
    Dispatching::{DispatcherQueue, DispatcherQueueHandler},
    WindowId,
    Windowing::{AppWindow, AppWindowPresenter, OverlappedPresenter, TitleBarTheme},
    Xaml::{self as MUX, Controls as MUXC, IWindowNative},
};

use crate::{
    Result,
    widgets::{ColorThemeWatcher, Convertible, ROOT_WINDOWS},
};

thread_local! {
    static MODAL_OWNER_COUNTS: RefCell<HashMap<HWND, usize>> = RefCell::new(HashMap::new());
    static DIALOG_HWNDS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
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

pub struct Dialog {
    on_size: SendWrapper<Rc<Callback>>,
    on_move: SendWrapper<Rc<Callback>>,
    on_close: SendWrapper<Rc<Callback>>,
    on_accept: SendWrapper<Rc<Callback>>,
    on_cancel: SendWrapper<Rc<Callback>>,
    on_scale: SendWrapper<Rc<Callback>>,
    theme_watcher: ColorThemeWatcher,
    handle: MUX::Window,
    app_window: AppWindow,
    canvas: MUXC::Canvas,
    owner_hwnd: Option<HWND>,
    modal: bool,
    native_modal: bool,
    owner_disabled: Cell<bool>,
    default_button: SendWrapper<Rc<RefCell<Option<Weak<MUXC::Control>>>>>,
    closing_token: Option<EventRevoker>,
}

impl std::fmt::Debug for Dialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dialog")
            .field("handle", &self.handle)
            .field("app_window", &self.app_window)
            .finish_non_exhaustive()
    }
}

impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        let handle = MUX::Window::new()?;
        ROOT_WINDOWS.with_borrow_mut(|map| map.push(handle.clone()));

        let hwnd = unsafe { handle.cast::<IWindowNative>()?.WindowHandle()? };
        let owner_hwnd = match owner {
            Some(owner) => Some(owner.handle()?),
            None => None,
        };
        if let Some(owner_hwnd) = owner_hwnd {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner_hwnd as _);
            }
        }

        let app_window = AppWindow::GetFromWindowId(WindowId { Value: hwnd as _ })?;
        let mut native_modal = false;
        if let Ok(presenter) = OverlappedPresenter::CreateForDialog() {
            let _ = presenter.SetIsResizable(resizable);
            if modal && owner_hwnd.is_some() && presenter.SetIsModal(true).is_ok() {
                native_modal = true;
            }
            if let Ok(base) = presenter.cast::<AppWindowPresenter>() {
                if app_window.SetPresenter(&base).is_err() {
                    native_modal = false;
                }
            } else {
                native_modal = false;
            }
        }

        let titlebar = app_window.TitleBar()?;
        match titlebar.SetPreferredTheme(TitleBarTheme::UseDefaultAppMode) {
            Ok(()) => {}
            Err(e) if e.code() == E_NOINTERFACE => unsafe {
                window_use_dark_mode(hwnd)?;
                set_backdrop(hwnd, Backdrop::None)?;
            },
            Err(e) => return Err(e),
        }

        let canvas = MUXC::Canvas::new()?;
        canvas.SetVerticalAlignment(MUX::VerticalAlignment::Stretch)?;
        canvas.SetHorizontalAlignment(MUX::HorizontalAlignment::Stretch)?;
        handle.SetContent(&canvas)?;

        let on_close = SendWrapper::new(Rc::new(Callback::new()));
        let closing_token = {
            let on_close = on_close.clone();
            app_window.Closing(move |_, args| {
                let args = args.ok()?;
                args.SetCancel(true)?;
                // Defer signaling so dropping `Dialog` (which calls
                // `Window::Close()`) never re-enters `AppWindow::Closing`.
                if let Ok(queue) = DispatcherQueue::GetForCurrentThread() {
                    let on_close_cb = on_close.clone();
                    let handler = DispatcherQueueHandler::new(move || {
                        on_close_cb.signal::<GlobalRuntime>(());
                        Ok(())
                    });
                    if queue.TryEnqueue(&handler).is_ok() {
                        return Ok(());
                    }
                }
                on_close.signal::<GlobalRuntime>(());
                Ok(())
            })?
        };
        let on_size = SendWrapper::new(Rc::new(Callback::new()));
        let on_move = SendWrapper::new(Rc::new(Callback::new()));
        let on_scale = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_size = on_size.clone();
            let on_move = on_move.clone();
            let on_scale = on_scale.clone();
            app_window
                .Changed(move |_, args| {
                    let args = args.ok()?;
                    if args.DidPositionChange()? {
                        on_move.signal::<GlobalRuntime>(());
                        on_scale.signal::<GlobalRuntime>(());
                    }
                    if args.DidSizeChange()? {
                        on_size.signal::<GlobalRuntime>(());
                        on_scale.signal::<GlobalRuntime>(());
                    }
                    Ok(())
                })?
                .forget();
        }
        {
            let on_size = on_size.clone();
            let on_scale = on_scale.clone();
            let xaml_root_registered = SendWrapper::new(Rc::new(Cell::new(false)));
            canvas
                .Loaded(move |sender, _| {
                    on_size.signal::<GlobalRuntime>(());
                    on_scale.signal::<GlobalRuntime>(());
                    if !xaml_root_registered.get()
                        && let Ok(canvas) = sender.ok()?.cast::<MUXC::Canvas>()
                        && let Ok(root) = canvas.XamlRoot()
                    {
                        let on_scale = on_scale.clone();
                        root.Changed(move |_, _| {
                            on_scale.signal::<GlobalRuntime>(());
                            Ok(())
                        })?
                        .forget();
                        xaml_root_registered.set(true);
                    }
                    Ok(())
                })?
                .forget();
        }
        let default_button: SendWrapper<Rc<RefCell<Option<Weak<MUXC::Control>>>>> =
            SendWrapper::new(Rc::new(RefCell::new(None)));
        let on_accept = SendWrapper::new(Rc::new(Callback::new()));
        let on_cancel = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_accept = on_accept.clone();
            let on_cancel = on_cancel.clone();
            let default_button = default_button.clone();
            canvas
                .KeyDown(move |_, args| {
                    let args = args.ok()?;
                    if args.Handled().unwrap_or(false) {
                        return Ok(());
                    }
                    let key = args.Key()?;
                    if key == VirtualKey::Escape {
                        args.SetHandled(true)?;
                        on_cancel.signal::<GlobalRuntime>(());
                    } else if key == VirtualKey::Enter {
                        if crate::platform::keyboard::current_modifiers()
                            .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META)
                        {
                            return Ok(());
                        }
                        let default_ctrl =
                            default_button.borrow().as_ref().and_then(|w| w.upgrade());
                        if let Some(ctrl) = &default_ctrl
                            && !ctrl.IsEnabled().unwrap_or(true)
                        {
                            return Ok(());
                        }
                        if let Ok(source) = args.OriginalSource() {
                            if source
                                .cast::<MUXC::TextBox>()
                                .is_ok_and(|tb| tb.AcceptsReturn().unwrap_or(false))
                            {
                                return Ok(());
                            }
                            if let Ok(btn) = source.cast::<MUXC::Primitives::ButtonBase>() {
                                let is_default = default_ctrl.as_ref().is_some_and(|def| {
                                    btn.cast::<MUXC::Control>().is_ok_and(|b| &b == def)
                                });
                                if !is_default {
                                    return Ok(());
                                }
                            }
                        }
                        args.SetHandled(true)?;
                        on_accept.signal::<GlobalRuntime>(());
                    }
                    Ok(())
                })?
                .forget();
        }
        let theme_watcher = ColorThemeWatcher::new()?;
        DIALOG_HWNDS.with_borrow_mut(|v| v.push(hwnd));

        Ok(Self {
            on_size,
            on_move,
            on_close,
            on_accept,
            on_cancel,
            on_scale,
            theme_watcher,
            handle,
            app_window,
            canvas,
            owner_hwnd,
            modal,
            native_modal,
            owner_disabled: Cell::new(false),
            default_button,
            closing_token: Some(closing_token),
        })
    }

    fn restore_owner(&self) {
        if self.owner_disabled.replace(false)
            && let Some(owner) = self.owner_hwnd
        {
            release_modal_owner(owner);
        }
    }

    pub fn is_visible(&self) -> Result<bool> {
        self.app_window.IsVisible()
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        if v {
            if self.modal
                && !self.native_modal
                && !self.owner_disabled.get()
                && let Some(owner) = self.owner_hwnd
            {
                acquire_modal_owner(owner);
                self.owner_disabled.set(true);
            }
            self.app_window.Show()?;
        } else {
            self.restore_owner();
            self.app_window.Hide()?;
        }
        Ok(())
    }

    fn dpi(&self) -> u32 {
        if let Ok(id) = self.app_window.Id() {
            unsafe { GetDpiForWindow(id.Value as _) }
        } else {
            96
        }
    }

    fn scale(&self) -> f64 {
        self.dpi() as f64 / 96.0
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let scale = self
            .canvas
            .XamlRoot()
            .and_then(|root| root.RasterizationScale())
            .ok()
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or_else(|| self.scale());
        Ok(scale)
    }

    pub fn loc(&self) -> Result<Point> {
        Ok(Point::from_native(self.app_window.Position()?) / self.scale())
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.app_window.Move((p * self.scale()).to_native())?;
        Ok(())
    }

    pub fn size(&self) -> Result<Size> {
        Ok(Size::from_native(self.app_window.Size()?) / self.scale())
    }

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.app_window.Resize((s * self.scale()).to_native())?;
        Ok(())
    }

    pub fn client_size(&self) -> Result<Size> {
        let size = match self.app_window.ClientSize() {
            Ok(s) => Size::from_native(s),
            Err(e) if e.code() == E_NOINTERFACE => {
                let mut rect = MaybeUninit::uninit();
                syscall!(
                    BOOL,
                    GetClientRect(self.app_window.Id()?.Value as _, rect.as_mut_ptr())
                )?;
                let rect = unsafe { rect.assume_init() };
                Size::new((rect.right - rect.left) as _, (rect.bottom - rect.top) as _)
            }
            Err(e) => return Err(e),
        };
        Ok(size / self.scale())
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.handle.Title()?.to_string_lossy())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.handle.SetTitle(&HSTRING::from(s.as_ref()))
    }

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        let hwnd = self.app_window.Id()?.Value as usize as HWND;
        unsafe { winio_ui_windows_common::grab_hwnd_png(hwnd, path) }
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        let weak = match button {
            Some(btn) => btn
                .as_winui()
                .cast::<MUXC::Control>()
                .ok()
                .and_then(|c| c.downgrade().ok()),
            None => None,
        };
        *self.default_button.borrow_mut() = weak;
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        let hwnd = self.app_window.Id()?.Value as HWND;
        let ref_hwnd = self.owner_hwnd.unwrap_or(hwnd);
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

        let target = if let Some(owner) = self.owner_hwnd {
            let mut owner_rect = MaybeUninit::<RECT>::uninit();
            if unsafe { GetWindowRect(owner, owner_rect.as_mut_ptr()) } != 0 {
                unsafe { owner_rect.assume_init() }
            } else {
                work
            }
        } else {
            work
        };

        let size = self.app_window.Size()?;
        let max_x = (work.right - size.Width).max(work.left);
        let max_y = (work.bottom - size.Height).max(work.top);
        let x =
            (target.left + (target.right - target.left - size.Width) / 2).clamp(work.left, max_x);
        let y =
            (target.top + (target.bottom - target.top - size.Height) / 2).clamp(work.top, max_y);
        self.app_window
            .Move(windows::Graphics::PointInt32 { X: x, Y: y })?;
        Ok(())
    }

    pub async fn wait_size(&self) {
        self.on_size.wait().await
    }

    pub async fn wait_move(&self) {
        self.on_move.wait().await
    }

    pub async fn wait_close(&self) {
        self.on_close.wait().await
    }

    pub async fn wait_accept(&self) {
        self.on_accept.wait().await
    }

    pub async fn wait_cancel(&self) {
        self.on_cancel.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        self.theme_watcher.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.on_scale.wait().await
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        if let Ok(id) = self.app_window.Id() {
            let hwnd = id.Value as usize as HWND;
            DIALOG_HWNDS.with_borrow_mut(|v| v.retain(|&h| h != hwnd));
        }
        ROOT_WINDOWS.with_borrow_mut(|map| {
            map.retain(|w| w != &self.handle);
        });
        self.closing_token.take();
        self.restore_owner();
        self.handle.Close().ok();
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        BorrowedWindow::winui(&self.handle)
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::winui(&self.canvas)
    }
}

pub fn app_grab_active_dialog_png(path: &std::path::Path) -> Result<bool> {
    let active = unsafe { GetActiveWindow() };
    let target = DIALOG_HWNDS.with_borrow(|list| {
        if !active.is_null()
            && list.contains(&active)
            && unsafe { IsWindow(active) != 0 && IsWindowVisible(active) != 0 }
        {
            return Some(active);
        }
        list.iter()
            .rev()
            .copied()
            .find(|&hwnd| unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 })
    });
    match target {
        Some(hwnd) => unsafe { winio_ui_windows_common::grab_hwnd_png(hwnd, path) },
        None => Ok(false),
    }
}
