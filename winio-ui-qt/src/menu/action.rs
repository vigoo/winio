use std::{cell::Cell, rc::Rc};

use cxx::UniquePtr;
use winio_callback::Callback;
use winio_handle::{AsMenuItem, BorrowedMenuItem};
use winio_primitive::{KeyCode, Modifiers, Shortcut, StandardMenuItem};

use crate::{
    GlobalRuntime, Image, Result,
    menu::{
        RawPtr,
        ffi::{
            MenuConnection, QAction, QActionPointer, action_clear_icon, action_clear_shortcut,
            action_connect_triggered, action_remove_from_parent, action_set_icon,
            action_set_shortcut, action_weak,
        },
    },
};

pub(crate) fn shortcut_to_qt_portable(shortcut: Shortcut) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(5);
    if shortcut.modifiers.contains(Modifiers::CONTROL) {
        parts.push("Ctrl".to_string());
    }
    if shortcut.modifiers.contains(Modifiers::ALT) {
        parts.push("Alt".to_string());
    }
    if shortcut.modifiers.contains(Modifiers::SHIFT) {
        parts.push("Shift".to_string());
    }
    if shortcut.modifiers.contains(Modifiers::META) {
        parts.push("Meta".to_string());
    }
    let key = match shortcut.key {
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(c) => c.to_uppercase().to_string(),
        KeyCode::F(n @ 1..=24) => format!("F{n}"),
        KeyCode::Enter => "Return".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Delete => "Del".to_string(),
        KeyCode::Insert => "Ins".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Home => "Home".to_string(),
        KeyCode::End => "End".to_string(),
        KeyCode::PageUp => "PgUp".to_string(),
        KeyCode::PageDown => "PgDown".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        _ => return None,
    };
    parts.push(key);
    Some(parts.join("+"))
}

#[derive(Debug)]
pub(crate) struct ActionHandle {
    action: RawPtr<QAction>,
    weak: QActionPointer,
    shortcut: Option<Shortcut>,
}

impl ActionHandle {
    pub(crate) fn new(action: *mut QAction) -> Self {
        let weak = unsafe { action_weak(action) };
        Self {
            action: RawPtr(action),
            weak,
            shortcut: None,
        }
    }

    pub(crate) fn action_ptr(&self) -> *mut QAction {
        self.action.0
    }

    pub(crate) fn set_checkable(&mut self, checkable: bool) -> Result<()> {
        unsafe { self.action.pin_mut() }.setCheckable(checkable)?;
        Ok(())
    }

    pub(crate) fn is_enabled(&self) -> Result<bool> {
        Ok(unsafe { self.action.as_ref() }.isEnabled()?)
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        unsafe { self.action.pin_mut() }.setEnabled(enabled)?;
        Ok(())
    }

    pub(crate) fn text(&self) -> Result<String> {
        Ok(unsafe { self.action.as_ref() }.text()?.try_into()?)
    }

    pub(crate) fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        unsafe { self.action.pin_mut() }.setText(&s.as_ref().try_into()?)?;
        Ok(())
    }

    pub(crate) fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        unsafe {
            let action = self.action.pin_mut();
            match icon {
                Some(icon) => action_set_icon(action, icon.as_qimage())?,
                None => action_clear_icon(action)?,
            }
        }
        Ok(())
    }

    pub(crate) fn is_checked(&self) -> Result<bool> {
        Ok(unsafe { self.action.as_ref() }.isChecked()?)
    }

    pub(crate) fn set_checked(&mut self, checked: bool) -> Result<()> {
        unsafe { self.action.pin_mut() }.setChecked(checked)?;
        Ok(())
    }

    pub(crate) fn shortcut(&self) -> Result<Option<Shortcut>> {
        Ok(self.shortcut)
    }

    pub(crate) fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        unsafe {
            let action = self.action.pin_mut();
            match shortcut.and_then(shortcut_to_qt_portable) {
                Some(seq) => action_set_shortcut(action, &seq)?,
                None => action_clear_shortcut(action)?,
            }
        }
        self.shortcut = shortcut;
        Ok(())
    }
}

impl Drop for ActionHandle {
    fn drop(&mut self) {
        if !self.weak.isNull() {
            unsafe { action_remove_from_parent(self.action.0) };
        }
    }
}

impl AsMenuItem for ActionHandle {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        unsafe { BorrowedMenuItem::qt(self.action.0) }
    }
}

#[derive(Debug)]
struct ActionClickState {
    on_click: Rc<Callback>,
    is_quit: Cell<bool>,
}

pub(crate) struct ActionClick {
    // Dropped before `state` so the Qt signal is disconnected first.
    _conn: UniquePtr<MenuConnection>,
    state: Box<ActionClickState>,
}

impl std::fmt::Debug for ActionClick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionClick")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl ActionClick {
    pub(crate) fn new(action: *mut QAction) -> Result<Self> {
        let state = Box::new(ActionClickState {
            on_click: Rc::new(Callback::new()),
            is_quit: Cell::new(false),
        });
        let mut action = RawPtr(action);
        let conn = unsafe {
            action_connect_triggered(
                action.pin_mut(),
                Self::on_click,
                state.as_ref() as *const _ as _,
            )?
        };
        Ok(Self { _conn: conn, state })
    }

    pub(crate) fn set_standard_role(&mut self, role: StandardMenuItem) {
        self.state.is_quit.set(role == StandardMenuItem::Quit);
    }

    fn on_click(c: *const u8) {
        let c = c as *const ActionClickState;
        // Copy out owned handles before signaling, because `request_quit()` or
        // `on_click.signal()` may synchronously exit the component tree and
        // drop `self` (freeing `Box<ActionClickState>`).
        let Some((on_click, is_quit)) =
            (unsafe { c.as_ref() }).map(|state| (state.on_click.clone(), state.is_quit.get()))
        else {
            return;
        };
        if is_quit {
            crate::request_quit();
        }
        on_click.signal::<GlobalRuntime>(());
    }

    pub(crate) async fn wait_click(&self) {
        self.state.on_click.wait().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_portable_shortcut_formatting() {
        assert_eq!(
            shortcut_to_qt_portable(Shortcut::new(
                Modifiers::CONTROL | Modifiers::SHIFT,
                KeyCode::Char('e')
            )),
            Some("Ctrl+Shift+E".to_string())
        );
        assert_eq!(
            shortcut_to_qt_portable(Shortcut::new(Modifiers::CONTROL, KeyCode::Char(','))),
            Some("Ctrl+,".to_string())
        );
        assert_eq!(
            shortcut_to_qt_portable(Shortcut::new(Modifiers::ALT, KeyCode::F(4))),
            Some("Alt+F4".to_string())
        );
        assert_eq!(
            shortcut_to_qt_portable(Shortcut::new(Modifiers::META, KeyCode::Enter)),
            Some("Meta+Return".to_string())
        );
    }
}
