use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    mem::MaybeUninit,
    rc::Rc,
};

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
        },
    },
    UI::{
        HiDpi::AdjustWindowRectExForDpi,
        WindowsAndMessaging::{
            GetClientRect, HWND_TOP, IDCANCEL, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, WS_BORDER,
            WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_pollable::GlobalRuntime;
use winio_primitive::{Point, PopoverEdge, Rect, Size};
use winio_ui_windows_common::{syscall, window_use_dark_mode};

use crate::{
    Result,
    platform::dpi::{DpiAware, get_dpi_for_window},
    refresh_background,
    widgets::{View, Widget, window_class_name},
};

struct PopoverState {
    shown: Rc<Cell<bool>>,
    on_dismiss: Rc<Callback<()>>,
}

thread_local! {
    static POPOVER_STATES: RefCell<HashMap<HWND, PopoverState>> = RefCell::new(HashMap::new());
}

fn dismiss_popover_hwnd(hwnd: HWND) -> bool {
    let entry = POPOVER_STATES.with_borrow(|map| {
        map.get(&hwnd)
            .map(|s| (s.shown.clone(), s.on_dismiss.clone()))
    });
    if let Some((shown, on_dismiss)) = entry {
        if shown.replace(false) {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            on_dismiss.signal::<GlobalRuntime>(());
        }
        true
    } else {
        false
    }
}

pub(crate) fn is_popover(hwnd: HWND) -> bool {
    POPOVER_STATES.with_borrow(|map| map.contains_key(&hwnd))
}

pub(crate) fn dispatch_popover_deactivate(hwnd: HWND) -> bool {
    dismiss_popover_hwnd(hwnd)
}

pub(crate) fn dispatch_popover_command(hwnd: HWND, id: u32) -> bool {
    if id == IDCANCEL as u32 {
        dismiss_popover_hwnd(hwnd)
    } else {
        false
    }
}

#[derive(Debug)]
pub struct Popover {
    handle: Widget,
    view: View,
    shown: Rc<Cell<bool>>,
    on_dismiss: Rc<Callback<()>>,
    content_size: Cell<Size>,
}

impl Popover {
    pub fn new(owner: impl AsWindow) -> Result<Self> {
        let owner_hwnd = owner.as_window().as_win32();
        let style = WS_POPUP | WS_BORDER | WS_CLIPCHILDREN;
        let ex_style = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
        let handle = Widget::new(window_class_name(), style, ex_style, owner_hwnd)?;
        let hwnd = handle.as_window().as_win32();
        unsafe {
            window_use_dark_mode(hwnd)?;
            refresh_background(hwnd)?;
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                &pref as *const _ as _,
                size_of_val(&pref) as _,
            );
        }
        let view = View::new(&handle)?;
        let shown = Rc::new(Cell::new(false));
        let on_dismiss = Rc::new(Callback::new());
        POPOVER_STATES.with_borrow_mut(|map| {
            map.insert(
                hwnd,
                PopoverState {
                    shown: shown.clone(),
                    on_dismiss: on_dismiss.clone(),
                },
            );
        });
        Ok(Self {
            handle,
            view,
            shown,
            on_dismiss,
            content_size: Cell::new(Size::zero()),
        })
    }

    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        let anchor_hwnd = anchor.as_widget().as_win32();
        let dpi = get_dpi_for_window(anchor_hwnd);

        let dev_origin = anchor_rect.origin.to_device(dpi);
        let dev_anchor_size = anchor_rect.size.to_device(dpi);
        let mut pt = POINT {
            x: dev_origin.x.round() as i32,
            y: dev_origin.y.round() as i32,
        };
        syscall!(BOOL, ClientToScreen(anchor_hwnd, &mut pt))?;

        let anchor_screen_rect = RECT {
            left: pt.x,
            top: pt.y,
            right: pt.x + dev_anchor_size.width.round() as i32,
            bottom: pt.y + dev_anchor_size.height.round() as i32,
        };
        let monitor = unsafe { MonitorFromRect(&anchor_screen_rect, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            rcMonitor: unsafe { std::mem::zeroed() },
            rcWork: unsafe { std::mem::zeroed() },
            dwFlags: 0,
        };
        let work_rect = if !monitor.is_null() && unsafe { GetMonitorInfoW(monitor, &mut mi) } != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            }
        };

        let dev_content = content_size.to_device(dpi);
        let style = WS_POPUP | WS_BORDER | WS_CLIPCHILDREN;
        let ex_style = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
        let mut outer = RECT {
            left: 0,
            top: 0,
            right: dev_content.width.round().max(1.0) as i32,
            bottom: dev_content.height.round().max(1.0) as i32,
        };
        let _ = unsafe { AdjustWindowRectExForDpi(&mut outer, style, 0, ex_style, dpi) };
        let outer_size = Size::new(
            (outer.right - outer.left) as f64,
            (outer.bottom - outer.top) as f64,
        );

        let placed = preferred_edge.place_rect(
            Rect::new(
                Point::new(
                    anchor_screen_rect.left as f64,
                    anchor_screen_rect.top as f64,
                ),
                Size::new(
                    (anchor_screen_rect.right - anchor_screen_rect.left) as f64,
                    (anchor_screen_rect.bottom - anchor_screen_rect.top) as f64,
                ),
            ),
            outer_size,
            Rect::new(
                Point::new(work_rect.left as f64, work_rect.top as f64),
                Size::new(
                    (work_rect.right - work_rect.left) as f64,
                    (work_rect.bottom - work_rect.top) as f64,
                ),
            ),
            6.0_f64.to_device(dpi),
        );

        let hwnd = self.handle.as_window().as_win32();
        syscall!(
            BOOL,
            SetWindowPos(
                hwnd,
                HWND_TOP,
                placed.origin.x.round() as i32,
                placed.origin.y.round() as i32,
                placed.size.width.round() as i32,
                placed.size.height.round() as i32,
                SWP_NOACTIVATE,
            )
        )?;

        let mut client = MaybeUninit::<RECT>::uninit();
        syscall!(BOOL, unsafe { GetClientRect(hwnd, client.as_mut_ptr()) })?;
        let client = unsafe { client.assume_init() };
        let cw = (client.right - client.left).max(0);
        let ch = (client.bottom - client.top).max(0);
        syscall!(
            BOOL,
            SetWindowPos(
                self.view.as_widget().as_win32(),
                std::ptr::null_mut(),
                0,
                0,
                cw,
                ch,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        )?;

        self.content_size.set(content_size);
        self.shown.set(true);
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        Ok(())
    }

    pub fn hide(&mut self) -> Result<()> {
        let hwnd = self.handle.as_window().as_win32();
        dismiss_popover_hwnd(hwnd);
        Ok(())
    }

    pub fn is_shown(&self) -> Result<bool> {
        Ok(self.shown.get())
    }

    pub fn content_size(&self) -> Result<Size> {
        Ok(self.content_size.get())
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await;
    }
}

impl Drop for Popover {
    fn drop(&mut self) {
        let hwnd = self.handle.as_window().as_win32();
        self.shown.set(false);
        POPOVER_STATES.with_borrow_mut(|map| {
            map.remove(&hwnd);
        });
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        self.view.as_container()
    }
}
