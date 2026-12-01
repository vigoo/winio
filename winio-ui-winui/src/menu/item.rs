use std::{cell::Cell, rc::Rc};

use send_wrapper::SendWrapper;
use windows_core::{HSTRING, Interface};
use winio_callback::Callback;
use winio_handle::{AsMenuContainer, AsMenuItem, BorrowedMenuItem};
use winio_pollable::GlobalRuntime;
use winio_primitive::{Shortcut, StandardMenuItem};
use winui3::Microsoft::UI::Xaml::Controls as MUXC;

use crate::{
    Image, Result,
    menu::{MenuParent, append_to_container, apply_shortcut},
};

#[derive(Debug)]
pub struct MenuItem {
    on_click: SendWrapper<Rc<Callback>>,
    is_quit: SendWrapper<Rc<Cell<bool>>>,
    shortcut: Option<Shortcut>,
    element: MUXC::MenuFlyoutItem,
    base: MUXC::MenuFlyoutItemBase,
    parent: MenuParent,
}

impl Drop for MenuItem {
    fn drop(&mut self) {
        let _ = self.parent.remove(&self.base);
    }
}

impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let element = MUXC::MenuFlyoutItem::new()?;
        let base = element.cast()?;
        let parent = append_to_container(parent.as_menu_container(), &base)?;
        let on_click = SendWrapper::new(Rc::new(Callback::new()));
        let is_quit = SendWrapper::new(Rc::new(Cell::new(false)));
        {
            let on_click = on_click.clone();
            let is_quit = is_quit.clone();
            element
                .Click(move |_, _| {
                    if is_quit.get() {
                        crate::request_quit();
                    }
                    on_click.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        Ok(Self {
            on_click,
            is_quit,
            shortcut: None,
            element,
            base,
            parent,
        })
    }

    pub fn is_enabled(&self) -> Result<bool> {
        self.element.IsEnabled()
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        self.element.SetIsEnabled(enabled)?;
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.element.Text()?.to_string_lossy())
    }

    pub fn set_text(&mut self, text: impl AsRef<str>) -> Result<()> {
        self.element.SetText(&HSTRING::from(text.as_ref()))?;
        Ok(())
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        let icon = match icon {
            Some(icon) => {
                let image_icon = MUXC::ImageIcon::new()?;
                image_icon.SetSource(icon.as_ref())?;
                Some(image_icon.cast::<MUXC::IconElement>()?)
            }
            None => None,
        };
        self.element.SetIcon(icon.as_ref())?;
        Ok(())
    }

    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        Ok(self.shortcut)
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        apply_shortcut(&self.base, shortcut)?;
        self.shortcut = shortcut;
        Ok(())
    }

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        self.is_quit.set(role == StandardMenuItem::Quit);
        Ok(())
    }

    pub async fn wait_click(&self) {
        self.on_click.wait().await
    }
}

impl AsMenuItem for MenuItem {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        BorrowedMenuItem::winui(&self.base)
    }
}
