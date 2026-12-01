use windows_sys::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
};
use winio_primitive::{KeyCode, KeyEvent, Modifiers};
use winio_ui_windows_common::key_code;

/// Query the current keyboard modifier state from Win32.
#[inline]
pub(crate) fn current_modifiers() -> Modifiers {
    unsafe {
        let mut mods = Modifiers::empty();
        if (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 {
            mods |= Modifiers::SHIFT;
        }
        if (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 {
            mods |= Modifiers::CONTROL;
        }
        if (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0 {
            mods |= Modifiers::ALT;
        }
        if ((GetKeyState(VK_LWIN as i32) | GetKeyState(VK_RWIN as i32)) as u16 & 0x8000) != 0 {
            mods |= Modifiers::META;
        }
        mods
    }
}

/// Build a [`KeyEvent`] from Win32 `WM_KEY*` / `WM_SYSKEY*` parameters.
#[inline]
pub(crate) fn key_event_from_msg(wparam: WPARAM, lparam: LPARAM, is_down: bool) -> KeyEvent {
    let code = u16::try_from(wparam).map_or(KeyCode::Unidentified, key_code);
    let is_repeat = is_down && ((lparam as usize) & (1 << 30)) != 0;
    KeyEvent::new(code, current_modifiers(), is_repeat)
}
