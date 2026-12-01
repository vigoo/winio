use std::rc::Rc;

use send_wrapper::SendWrapper;
use windows::System::VirtualKeyModifiers;
use windows_core::Interface;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use winio_callback::Callback;
use winio_primitive::{KeyCode, KeyEvent, Modifiers};
use winio_ui_windows_common::{KeyCharCallback, key_code};
use winui3::Microsoft::UI::Xaml::{FocusState, UIElement};

use crate::{GlobalRuntime, Result};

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

#[inline]
pub(crate) fn modifiers_from_winrt(m: VirtualKeyModifiers) -> Modifiers {
    let mut mods = Modifiers::empty();
    if m.contains(VirtualKeyModifiers::Shift) {
        mods |= Modifiers::SHIFT;
    }
    if m.contains(VirtualKeyModifiers::Control) {
        mods |= Modifiers::CONTROL;
    }
    if m.contains(VirtualKeyModifiers::Menu) {
        mods |= Modifiers::ALT;
    }
    if m.contains(VirtualKeyModifiers::Windows) {
        mods |= Modifiers::META;
    }
    mods
}

#[derive(Debug)]
pub(crate) struct Keyboard {
    key_down: SendWrapper<Rc<Callback<KeyEvent>>>,
    key_up: SendWrapper<Rc<Callback<KeyEvent>>>,
    key_char: SendWrapper<Rc<KeyCharCallback>>,
}

impl Keyboard {
    pub fn new(element: &UIElement) -> Result<Self> {
        element.SetIsTabStop(true)?;
        let key_down = SendWrapper::new(Rc::new(Callback::new()));
        let key_up = SendWrapper::new(Rc::new(Callback::new()));
        let key_char = SendWrapper::new(Rc::new(KeyCharCallback::default()));

        element
            .PointerPressed(|sender, args| {
                let sender = sender.ok()?.cast::<UIElement>()?;
                sender.Focus(FocusState::Programmatic)?;
                let args = args.ok()?;
                args.SetHandled(true)?;
                Ok(())
            })?
            .forget();

        element
            .KeyDown({
                let key_down = key_down.clone();
                let key_char = key_char.clone();
                move |_, args| {
                    let args = args.ok()?;
                    let code = u16::try_from(args.Key()?.0).map_or(KeyCode::Unidentified, key_code);
                    let is_repeat = args.KeyStatus().map(|s| s.WasKeyDown).unwrap_or(false);
                    key_down.signal::<GlobalRuntime>(KeyEvent::new(
                        code,
                        current_modifiers(),
                        is_repeat,
                    ));
                    if code == KeyCode::Tab {
                        args.SetHandled(true)?;
                        key_char.signal_utf16(b'\t' as u16, 1);
                    }
                    Ok(())
                }
            })?
            .forget();
        element
            .KeyUp({
                let key_up = key_up.clone();
                move |_, args| {
                    let args = args.ok()?;
                    let code = u16::try_from(args.Key()?.0).map_or(KeyCode::Unidentified, key_code);
                    key_up.signal::<GlobalRuntime>(KeyEvent::new(code, current_modifiers(), false));
                    Ok(())
                }
            })?
            .forget();
        element
            .CharacterReceived({
                let key_char = key_char.clone();
                move |_, args| {
                    let args = args.ok()?;
                    let unit = args.Character()?;
                    let repeat = args.KeyStatus()?.RepeatCount as usize;
                    args.SetHandled(true)?;
                    key_char.signal_utf16(unit, repeat);
                    Ok(())
                }
            })?
            .forget();

        Ok(Self {
            key_down,
            key_up,
            key_char,
        })
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.key_down.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.key_up.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.key_char.wait().await
    }
}
