use windows::System::{VirtualKey, VirtualKeyModifiers};
use windows_core::{Interface, Weak};
use winio_handle::BorrowedMenuContainer;
use winio_primitive::{KeyCode, Modifiers, Shortcut};
use winui3::Microsoft::UI::Xaml::{
    Controls::{self as MUXC, MenuFlyoutItemBase},
    Input::KeyboardAccelerator,
    UIElement,
};

mod bar;
pub use bar::*;

mod bar_item;
pub use bar_item::*;

mod item;
pub use item::*;

mod popup;
pub use popup::*;

mod popup_menu;
pub use popup_menu::*;

mod check;
pub use check::*;

mod radio;
pub use radio::*;

mod separator;
pub use separator::*;

fn key_to_virtual_key(key: KeyCode) -> Option<VirtualKey> {
    let code: i32 = match key {
        KeyCode::Char(c) => match c.to_ascii_uppercase() {
            c @ ('A'..='Z' | '0'..='9') => c as i32,
            ' ' => 0x20,
            ',' => 0xBC,
            '.' => 0xBE,
            '-' => 0xBD,
            '=' | '+' => 0xBB,
            '/' => 0xBF,
            ';' => 0xBA,
            '[' => 0xDB,
            '\\' => 0xDC,
            ']' => 0xDD,
            '\'' => 0xDE,
            '`' => 0xC0,
            _ => return None,
        },
        KeyCode::F(n @ 1..=24) => 0x70 + (n as i32 - 1),
        KeyCode::Enter => 0x0D,
        KeyCode::Backspace => 0x08,
        KeyCode::Delete => 0x2E,
        KeyCode::Insert => 0x2D,
        KeyCode::Tab => 0x09,
        KeyCode::Esc => 0x1B,
        KeyCode::Home => 0x24,
        KeyCode::End => 0x23,
        KeyCode::PageUp => 0x21,
        KeyCode::PageDown => 0x22,
        KeyCode::Left => 0x25,
        KeyCode::Up => 0x26,
        KeyCode::Right => 0x27,
        KeyCode::Down => 0x28,
        _ => return None,
    };
    Some(VirtualKey(code))
}

fn modifiers_to_winrt(mods: Modifiers) -> VirtualKeyModifiers {
    let mut out = VirtualKeyModifiers::None;
    if mods.contains(Modifiers::CONTROL) {
        out |= VirtualKeyModifiers::Control;
    }
    if mods.contains(Modifiers::SHIFT) {
        out |= VirtualKeyModifiers::Shift;
    }
    if mods.contains(Modifiers::ALT) {
        out |= VirtualKeyModifiers::Menu;
    }
    if mods.contains(Modifiers::META) {
        out |= VirtualKeyModifiers::Windows;
    }
    out
}

pub(crate) fn apply_shortcut(
    base: &MenuFlyoutItemBase,
    shortcut: Option<Shortcut>,
) -> crate::Result<()> {
    let element: UIElement = base.cast()?;
    let accels = element.KeyboardAccelerators()?;
    accels.Clear()?;
    if let Some(shortcut) = shortcut
        && let Some(vk) = key_to_virtual_key(shortcut.key)
    {
        let accel = KeyboardAccelerator::new()?;
        accel.SetKey(vk)?;
        accel.SetModifiers(modifiers_to_winrt(shortcut.modifiers))?;
        accels.Append(&accel)?;
    }
    Ok(())
}

pub(crate) enum MenuParent {
    Flyout(Weak<MUXC::MenuFlyout>),
    SubItem(Weak<MUXC::MenuFlyoutSubItem>),
    BarItem(Weak<MUXC::MenuBarItem>),
}

impl std::fmt::Debug for MenuParent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuParent").finish_non_exhaustive()
    }
}

impl MenuParent {
    pub(crate) fn remove(&self, element: &MenuFlyoutItemBase) -> crate::Result<()> {
        let items = match self {
            Self::Flyout(flyout) => match flyout.upgrade() {
                Some(flyout) => flyout.Items()?,
                None => return Ok(()),
            },
            Self::SubItem(item) => match item.upgrade() {
                Some(item) => item.Items()?,
                None => return Ok(()),
            },
            Self::BarItem(item) => match item.upgrade() {
                Some(item) => item.Items()?,
                None => return Ok(()),
            },
        };
        let mut index = 0;
        if items.IndexOf(element, &mut index)? {
            items.RemoveAt(index)?;
        }
        Ok(())
    }
}

fn append_to_container(
    container: BorrowedMenuContainer,
    element: &MenuFlyoutItemBase,
) -> crate::Result<MenuParent> {
    if let Some(item) = container.as_winui_menu_item() {
        item.Items()?.Append(element)?;
        Ok(MenuParent::SubItem(item.downgrade()?))
    } else if let Some(item) = container.as_winui_menu_bar() {
        item.Items()?.Append(element)?;
        Ok(MenuParent::BarItem(item.downgrade()?))
    } else if let Some(flyout) = container.as_winui_menu_flyout() {
        flyout.Items()?.Append(element)?;
        Ok(MenuParent::Flyout(flyout.downgrade()?))
    } else {
        unreachable!("unsupported menu container type");
    }
}
