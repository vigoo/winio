use std::{cell::RefCell, collections::BTreeMap};

use compio_log::{error, info};
use inherit_methods_macro::inherit_methods;
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::HFONT,
        System::SystemServices::{
            SS_CENTER, SS_ENDELLIPSIS, SS_LEFT, SS_LEFTNOWORDWRAP, SS_NOTIFY, SS_RIGHT, SS_TYPEMASK,
        },
        UI::{
            Controls::WC_STATICW,
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW},
            WindowsAndMessaging::{
                IDC_HAND, LoadCursorW, STN_CLICKED, SW_SHOW, SendMessageW, SetCursor, WM_COMMAND,
                WM_GETFONT, WM_SETCURSOR, WM_SETFONT, WS_CHILD, WS_EX_TRANSPARENT, WS_VISIBLE,
            },
        },
    },
    w,
};
use winio_handle::{AsContainer, AsWidget};
use winio_primitive::{Color, Font, HAlign, Measurement, Point, Size, TextTrimming};
use winio_ui_windows_common::{CoInit, syscall};

use crate::{
    Error, Result, WindowMessageCommand,
    platform::font::{
        default_underline_font, hfont_to_font, refresh_hwnd_font, remove_hwnd_font, set_hwnd_font,
    },
    widgets::{Widget, with_u16c},
};

thread_local! {
    static LABEL_TEXT_COLORS: RefCell<BTreeMap<HWND, u32>> = const { RefCell::new(BTreeMap::new()) };
}

pub(crate) fn label_text_color(hwnd: HWND) -> Option<u32> {
    LABEL_TEXT_COLORS.with(|map| map.borrow().get(&hwnd).copied())
}

#[derive(Debug)]
pub struct Label {
    handle: Widget,
    halign: HAlign,
    trimming: TextTrimming,
    word_wrap: bool,
    text_color: Option<Color>,
}

#[inherit_methods(from = "self.handle")]
impl Label {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = Widget::new(
            WC_STATICW,
            // Without SS_NOTIFY ToolTip won't work
            WS_CHILD | WS_VISIBLE | SS_LEFTNOWORDWRAP | SS_NOTIFY,
            0,
            parent.as_container().as_win32(),
        )?;
        Ok(Self {
            handle,
            halign: HAlign::Left,
            trimming: TextTrimming::None,
            word_wrap: false,
            text_color: None,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement> {
        let mut preferred = self.handle.measure_text()?;
        preferred.width += 1.0;
        preferred.height += 1.0;
        Ok(Measurement::new(preferred, Size::zero()))
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.handle.set_size(v)?;
        self.handle.invalidate(true)
    }

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    fn apply_text_style(&self) -> Result<()> {
        let mut style = self.handle.style()?;
        style &= !(SS_TYPEMASK | SS_ENDELLIPSIS);
        match self.halign {
            HAlign::Center => style |= SS_CENTER,
            HAlign::Right => style |= SS_RIGHT,
            _ => {
                if !self.word_wrap && self.trimming == TextTrimming::None {
                    style |= SS_LEFTNOWORDWRAP;
                } else {
                    style |= SS_LEFT;
                }
            }
        }
        if !self.word_wrap && self.trimming == TextTrimming::EndEllipsis {
            style |= SS_ENDELLIPSIS;
        }
        self.handle.set_style(style)?;
        self.handle.invalidate(true)
    }

    pub fn halign(&self) -> Result<HAlign> {
        Ok(self.halign)
    }

    pub fn set_halign(&mut self, align: HAlign) -> Result<()> {
        self.halign = align;
        self.apply_text_style()
    }

    pub fn trimming(&self) -> Result<TextTrimming> {
        Ok(self.trimming)
    }

    pub fn set_trimming(&mut self, trimming: TextTrimming) -> Result<()> {
        self.trimming = trimming;
        self.apply_text_style()
    }

    pub fn word_wrap(&self) -> Result<bool> {
        Ok(self.word_wrap)
    }

    pub fn set_word_wrap(&mut self, wrap: bool) -> Result<()> {
        self.word_wrap = wrap;
        self.apply_text_style()
    }

    pub fn text_color(&self) -> Result<Option<Color>> {
        Ok(self.text_color)
    }

    pub fn set_text_color(&mut self, color: Option<Color>) -> Result<()> {
        self.text_color = color;
        let hwnd = self.handle.as_widget().as_win32();
        LABEL_TEXT_COLORS.with(|map| {
            let mut map = map.borrow_mut();
            match color {
                Some(c) => {
                    let cr = (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16);
                    map.insert(hwnd, cr);
                }
                None => {
                    map.remove(&hwnd);
                }
            }
        });
        self.handle.invalidate(true)
    }

    pub fn font(&self) -> Result<Font> {
        let hwnd = self.handle.as_widget().as_win32();
        let hfont = unsafe { SendMessageW(hwnd, WM_GETFONT, 0, 0) } as HFONT;
        hfont_to_font(hwnd, hfont)
    }

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        let hwnd = self.handle.as_widget().as_win32();
        let hfont = set_hwnd_font(hwnd, font, false)?;
        self.handle.send_message(WM_SETFONT, hfont as _, 1);
        Ok(())
    }

    pub fn is_transparent(&self) -> Result<bool> {
        Ok((self.handle.ex_style()? & WS_EX_TRANSPARENT) != 0)
    }

    pub fn set_transparent(&mut self, v: bool) -> Result<()> {
        let style = if v { WS_EX_TRANSPARENT } else { 0 };
        self.handle.set_ex_style(style)
    }
}

winio_handle::impl_as_widget!(Label, handle);

impl Drop for Label {
    fn drop(&mut self) {
        let hwnd = self.handle.as_widget().as_win32();
        remove_hwnd_font(hwnd);
        LABEL_TEXT_COLORS.with(|map| {
            map.borrow_mut().remove(&hwnd);
        });
    }
}

#[derive(Debug)]
pub struct LinkLabel {
    handle: Label,
    uri: String,
    _init: CoInit,
}

#[inherit_methods(from = "self.handle")]
impl LinkLabel {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let mut handle = Label::new(parent)?;
        handle.set_halign(HAlign::Center)?;
        syscall!(
            BOOL,
            SetWindowSubclass(
                handle.handle.as_widget().as_win32(),
                Some(link_label_wnd_proc),
                0,
                0
            )
        )?;
        handle.handle.send_message(WM_SETFONT, 0, 1);
        Ok(Self {
            handle,
            uri: String::new(),
            _init: CoInit::new()?,
        })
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

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_font(&mut self, font: Font) -> Result<()> {
        let hwnd = self.handle.as_widget().as_win32();
        let hfont = set_hwnd_font(hwnd, font, true)?;
        self.handle.handle.send_message(WM_SETFONT, hfont as _, 1);
        Ok(())
    }

    pub fn uri(&self) -> Result<String> {
        Ok(self.uri.clone())
    }

    pub fn set_uri(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.uri = s.as_ref().to_string();
        Ok(())
    }

    pub fn is_transparent(&self) -> Result<bool>;

    pub fn set_transparent(&mut self, v: bool) -> Result<()>;

    pub fn font(&self) -> Result<Font>;

    pub async fn wait_click(&self) {
        loop {
            let WindowMessageCommand {
                message, handle, ..
            } = self.handle.handle.wait_parent(WM_COMMAND).await.command();
            if std::ptr::eq(handle, self.handle.as_widget().as_win32()) && message == STN_CLICKED {
                if !self.uri.is_empty() {
                    info!("Opening link: {}", self.uri);
                    unsafe {
                        if let Err(_e) = with_u16c(&self.uri, |uri| {
                            let res = ShellExecuteW(
                                std::ptr::null_mut(),
                                w!("open"),
                                uri.as_ptr(),
                                std::ptr::null(),
                                std::ptr::null(),
                                SW_SHOW,
                            );
                            if res as usize <= 32 {
                                Err(Error::from_thread())
                            } else {
                                Ok(())
                            }
                        }) {
                            error!("Failed to open link: {}", _e);
                        }
                    }
                } else {
                    break;
                }
            }
        }
    }
}

winio_handle::impl_as_widget!(LinkLabel, handle);

#[allow(clippy::single_match)]
pub(crate) unsafe extern "system" fn link_label_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
            return 1;
        },
        WM_SETFONT => unsafe {
            let hfont = match refresh_hwnd_font(hwnd, true) {
                Ok(Some(hfont)) => Some(hfont),
                Ok(None) => match default_underline_font(GetDpiForWindow(hwnd)) {
                    Ok(font) => Some(font as _),
                    Err(_e) => {
                        error!("Failed to set underline font: {}", _e);
                        None
                    }
                },
                Err(_e) => {
                    error!("Failed to refresh font: {}", _e);
                    None
                }
            };
            if let Some(hfont) = hfont {
                return DefSubclassProc(hwnd, WM_SETFONT, hfont as _, lparam);
            }
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
