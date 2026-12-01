use std::rc::Rc;

use cxx::UniquePtr;
use winio_callback::Callback;
use winio_handle::{AsMenuContainer, AsWidget, AsWindow, BorrowedMenuContainer};
use winio_primitive::Point;

use crate::{
    GlobalRuntime, Result,
    menu::{
        RawPtr,
        ffi::{
            MenuConnection, QMenu, destroy_popup_menu, menu_connect_about_to_hide,
            menu_popup_at_widget, menu_popup_at_window, new_popup_menu,
        },
    },
    widgets::QWidget,
};

pub struct PopupMenu {
    // `_conn` is dropped before `on_dismiss` so the signal is disconnected and
    // any queued `singleShot` is neutralized before `on_dismiss` is freed.
    _conn: UniquePtr<MenuConnection>,
    on_dismiss: Rc<Callback<()>>,
    menu: RawPtr<QMenu>,
}

impl std::fmt::Debug for PopupMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupMenu").finish_non_exhaustive()
    }
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        let mut menu = RawPtr(new_popup_menu()?);
        let on_dismiss = Rc::new(Callback::new());
        let conn = unsafe {
            menu_connect_about_to_hide(
                menu.pin_mut(),
                Self::on_dismiss,
                Rc::as_ptr(&on_dismiss).cast(),
            )?
        };
        Ok(Self {
            _conn: conn,
            on_dismiss,
            menu,
        })
    }

    fn on_dismiss(c: *const u8) {
        if c.is_null() {
            return;
        }
        let ptr = c.cast::<Callback<()>>();
        // Retain an owned `Rc` before signaling so dropping `PopupMenu` inside
        // the `Dismissed` handler cannot free `Callback` while it is live.
        let cb = unsafe {
            Rc::increment_strong_count(ptr);
            Rc::from_raw(ptr)
        };
        cb.signal::<GlobalRuntime>(());
    }

    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        let widget = window.as_window().as_qt::<QWidget>();
        unsafe {
            menu_popup_at_window(self.menu.0, widget, pos.x, pos.y)?;
        }
        Ok(())
    }

    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        let widget = widget.as_widget().as_qt::<QWidget>();
        unsafe {
            menu_popup_at_widget(self.menu.0, widget, pos.x, pos.y)?;
        }
        Ok(())
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        unsafe {
            destroy_popup_menu(self.menu.0);
        }
    }
}

impl AsMenuContainer for PopupMenu {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        unsafe { BorrowedMenuContainer::qt(self.menu.0) }
    }
}
