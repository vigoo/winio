use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, available, define_class, msg_send,
    rc::{Allocated, Retained, Weak},
    runtime::ProtocolObject,
    sel,
};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSMenu,
    NSMenuDelegate, NSMenuItem, NSMenuItemValidation, NSView,
};
use objc2_foundation::{NSInteger, NSObject, NSObjectProtocol, NSString};
use winio_callback::Callback;
use winio_handle::{
    AsMenuContainer, AsMenuItem, AsWidget, AsWindow, BorrowedMenuContainer, BorrowedMenuItem,
};
use winio_pollable::GlobalRuntime;
use winio_primitive::{KeyCode, Modifiers, Point, Shortcut, StandardMenuItem};

use crate::{Error, Image, Result, catch, from_cgsize, from_nsstring, to_cgpoint, transform_point};

fn shortcut_to_appkit(shortcut: Shortcut) -> Option<(String, NSEventModifierFlags)> {
    let key = match shortcut.key {
        KeyCode::Char(c) => c.to_lowercase().to_string(),
        KeyCode::Enter => "\r".to_string(),
        KeyCode::Esc => "\u{001B}".to_string(),
        KeyCode::Backspace => "\u{007F}".to_string(),
        KeyCode::Tab => "\t".to_string(),
        KeyCode::Up => "\u{F700}".to_string(),
        KeyCode::Down => "\u{F701}".to_string(),
        KeyCode::Left => "\u{F702}".to_string(),
        KeyCode::Right => "\u{F703}".to_string(),
        KeyCode::F(n @ 1..=35) => char::from_u32(0xF704 + u32::from(n - 1))?.to_string(),
        KeyCode::Insert => "\u{F727}".to_string(),
        KeyCode::Delete => "\u{F728}".to_string(),
        KeyCode::Home => "\u{F729}".to_string(),
        KeyCode::End => "\u{F72B}".to_string(),
        KeyCode::PageUp => "\u{F72C}".to_string(),
        KeyCode::PageDown => "\u{F72D}".to_string(),
        KeyCode::PrintScreen => "\u{F72E}".to_string(),
        KeyCode::Pause => "\u{F730}".to_string(),
        KeyCode::Clear => "\u{F739}".to_string(),
        _ => return None,
    };
    let mut flags = NSEventModifierFlags::empty();
    if shortcut.modifiers.contains(Modifiers::CONTROL) {
        flags |= NSEventModifierFlags::Control;
    }
    if shortcut.modifiers.contains(Modifiers::ALT) {
        flags |= NSEventModifierFlags::Option;
    }
    if shortcut.modifiers.contains(Modifiers::SHIFT) {
        flags |= NSEventModifierFlags::Shift;
    }
    if shortcut.modifiers.contains(Modifiers::META) {
        flags |= NSEventModifierFlags::Command;
    }
    Some((key, flags))
}

#[derive(Debug)]
pub(crate) struct MenuBase {
    inner: Retained<NSMenu>,
}

impl MenuBase {
    pub fn new() -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or_else(|| Error::NotMainThread)?;
        catch(|| {
            let inner = NSMenu::new(mtm);
            Self { inner }
        })
    }
}

impl AsMenuContainer for MenuBase {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        BorrowedMenuContainer::app_kit(&self.inner)
    }
}

#[derive(Debug)]
pub struct MenuBar {
    inner: MenuBase,
    #[allow(dead_code)]
    app_menu_item: Retained<NSMenuItem>,
    app_menu: MenuBase,
}

impl MenuBar {
    pub fn new(_parent: impl AsWindow) -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let app = NSApplication::sharedApplication(mtm);
        if catch(|| app.mainMenu().is_some())? {
            return Err(Error::MenuBarExists);
        }
        let inner = MenuBase::new()?;
        let app_menu = MenuBase::new()?;
        let app_menu_item = catch(|| {
            let item = NSMenuItem::new(mtm);
            item.setSubmenu(Some(&app_menu.inner));
            inner.inner.addItem(&item);
            app.setMainMenu(Some(&inner.inner));
            item
        })?;
        Ok(Self {
            inner,
            app_menu_item,
            app_menu,
        })
    }

    pub fn app_menu(&self) -> Option<BorrowedMenuContainer<'_>> {
        Some(self.app_menu.as_menu_container())
    }

    pub fn is_visible(&self) -> Result<bool> {
        catch(|| {
            let app = NSApplication::sharedApplication(self.inner.inner.mtm());
            if let Some(menu) = app.mainMenu() {
                menu == self.inner.inner
            } else {
                false
            }
        })
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        catch(|| {
            let app = NSApplication::sharedApplication(self.inner.inner.mtm());
            if visible {
                app.setMainMenu(Some(&self.inner.inner));
            } else {
                app.setMainMenu(None);
            }
        })
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        let _ = catch(|| {
            let app = NSApplication::sharedApplication(self.inner.inner.mtm());
            if let Some(menu) = app.mainMenu()
                && menu == self.inner.inner
            {
                app.setMainMenu(None);
            }
        });
    }
}

#[derive(Debug, Default)]
struct PopupMenuDelegateIvars {
    dismiss: Callback,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioPopupMenuDelegate"]
    #[ivars = PopupMenuDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct PopupMenuDelegate;

    #[allow(non_snake_case)]
    impl PopupMenuDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(PopupMenuDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for PopupMenuDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSMenuDelegate for PopupMenuDelegate {
        #[unsafe(method(menuDidClose:))]
        fn menuDidClose(&self, _menu: &NSMenu) {
            let _keep_alive = self.retain();
            self.ivars().dismiss.signal::<GlobalRuntime>(());
        }
    }
}

impl PopupMenuDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

#[derive(Debug)]
pub struct PopupMenu {
    inner: MenuBase,
    delegate: Retained<PopupMenuDelegate>,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let inner = MenuBase::new()?;
        let delegate = catch(|| {
            let delegate = PopupMenuDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            inner.inner.setDelegate(Some(del_obj));
            delegate
        })?;
        Ok(Self { inner, delegate })
    }

    fn popup_in_view(&self, view: &NSView, pos: Point) -> Result<()> {
        catch(|| {
            let pt = if view.isFlipped() {
                to_cgpoint(pos)
            } else {
                transform_point(from_cgsize(view.bounds().size), pos)
            };
            let _ =
                self.inner
                    .inner
                    .popUpMenuPositioningItem_atLocation_inView(None, pt, Some(view));
        })
    }

    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        let view =
            catch(|| window.as_window().as_app_kit().contentView())?.ok_or(Error::NullPointer)?;
        self.popup_in_view(&view, pos)
    }

    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        let view = widget.as_widget().as_app_kit();
        self.popup_in_view(view, pos)
    }

    pub async fn wait_dismissed(&self) {
        self.delegate.ivars().dismiss.wait().await;
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        let _ = catch(|| {
            self.inner.inner.setDelegate(None);
        });
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, inner);

#[derive(Debug)]
struct MenuItemBase {
    parent: Weak<NSMenu>,
    inner: Retained<NSMenuItem>,
    delegate: Retained<MenuItemDelegate>,
    shortcut: Option<Shortcut>,
}

impl MenuItemBase {
    pub fn new(parent: &NSMenu) -> Result<Self> {
        catch(|| {
            let inner = NSMenuItem::new(parent.mtm());

            let delegate = MenuItemDelegate::new(parent.mtm());
            unsafe {
                inner.setTarget(Some(&delegate));
                inner.setAction(Some(sel!(onAction)));
            }

            parent.addItem(&inner);
            Self {
                parent: Weak::new(parent),
                inner,
                delegate,
                shortcut: None,
            }
        })
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.delegate.ivars().enabled.get())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        self.delegate.ivars().enabled.set(enabled);
        catch(|| self.inner.setEnabled(enabled))
    }

    pub fn text(&self) -> Result<String> {
        catch(|| from_nsstring(&self.inner.title()))
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        catch(|| {
            self.inner.setTitle(&NSString::from_str(s.as_ref()));
        })
    }

    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        Ok(self.shortcut)
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        self.shortcut = shortcut;
        catch(|| match shortcut.and_then(shortcut_to_appkit) {
            Some((key, mask)) => {
                self.inner.setKeyEquivalent(&NSString::from_str(&key));
                self.inner.setKeyEquivalentModifierMask(mask);
            }
            None => {
                self.inner.setKeyEquivalent(&NSString::from_str(""));
                self.inner
                    .setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
            }
        })
    }

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        catch(|| unsafe {
            let selector = match role {
                StandardMenuItem::Quit => Some(sel!(terminate:)),
                StandardMenuItem::Hide => Some(sel!(hide:)),
                StandardMenuItem::HideOthers => Some(sel!(hideOtherApplications:)),
                StandardMenuItem::ShowAll => Some(sel!(unhideAllApplications:)),
                StandardMenuItem::Cut => Some(sel!(cut:)),
                StandardMenuItem::Copy => Some(sel!(copy:)),
                StandardMenuItem::Paste => Some(sel!(paste:)),
                StandardMenuItem::SelectAll => Some(sel!(selectAll:)),
                StandardMenuItem::Undo => Some(sel!(undo:)),
                StandardMenuItem::Redo => Some(sel!(redo:)),
                StandardMenuItem::Minimize => Some(sel!(performMiniaturize:)),
                StandardMenuItem::Zoom => Some(sel!(performZoom:)),
                StandardMenuItem::Preferences | _ => None,
            };
            if let Some(selector) = selector {
                self.inner.setTarget(None);
                self.inner.setAction(Some(selector));
            } else {
                self.inner.setTarget(Some(&self.delegate));
                self.inner.setAction(Some(sel!(onAction)));
            }
        })
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        catch(|| {
            if let Some(icon) = icon {
                let image = icon.nsimage(Some(16.0))?;
                self.inner.setImage(Some(&image));

                #[allow(non_upper_case_globals)]
                const NSMenuItemImageVisibilityVisible: NSInteger = 1;

                if available!(macos = 27.0) {
                    unsafe {
                        let () = msg_send![&self.inner, setPreferredImageVisibility: NSMenuItemImageVisibilityVisible];
                    }
                }
            } else {
                self.inner.setImage(None);
            }
            Ok(())
        })
        .flatten()
    }

    pub fn is_checked(&self) -> Result<bool> {
        catch(|| self.inner.state() == NSControlStateValueOn)
    }

    pub fn set_checked(&self, checked: bool) -> Result<()> {
        catch(|| {
            let state = if checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            };
            self.inner.setState(state);
        })
    }

    pub async fn wait_click(&self) {
        self.delegate.ivars().action.wait().await;
    }
}

impl Drop for MenuItemBase {
    fn drop(&mut self) {
        if let Some(parent) = self.parent.load() {
            let _ = catch(|| parent.removeItem(&self.inner));
        }
    }
}

impl AsMenuItem for MenuItemBase {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        BorrowedMenuItem::app_kit(&self.inner)
    }
}

#[derive(Debug)]
struct MenuItemDelegateIvars {
    action: Callback,
    enabled: Cell<bool>,
}

impl Default for MenuItemDelegateIvars {
    fn default() -> Self {
        Self {
            action: Callback::default(),
            enabled: Cell::new(true),
        }
    }
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioMenuItemDelegate"]
    #[ivars = MenuItemDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct MenuItemDelegate;

    #[allow(non_snake_case)]
    impl MenuItemDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(MenuItemDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(onAction))]
        unsafe fn onAction(&self) {
            self.ivars().action.signal::<GlobalRuntime>(());
        }
    }

    unsafe impl NSObjectProtocol for MenuItemDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSMenuItemValidation for MenuItemDelegate {
        #[unsafe(method(validateMenuItem:))]
        fn validateMenuItem(&self, _menu_item: &NSMenuItem) -> bool {
            self.ivars().enabled.get()
        }
    }
}

impl MenuItemDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

#[derive(Debug)]
pub struct MenuBarItem {
    inner: MenuItemBase,
    menu: MenuBase,
}

#[inherit_methods(from = "self.inner")]
impl MenuBarItem {
    pub fn new(parent: &MenuBar) -> Result<Self> {
        let inner = MenuItemBase::new(&parent.inner.inner)?;
        let menu = MenuBase::new()?;
        catch(|| {
            inner.inner.setSubmenu(Some(&menu.inner));
        })?;
        Ok(Self { inner, menu })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        let s = s.as_ref();
        self.inner.set_text(s)?;
        catch(|| {
            self.menu.inner.setTitle(&NSString::from_str(s));
        })
    }
}

winio_handle::impl_as_menu_container!(MenuBarItem, menu);

#[derive(Debug)]
pub struct MenuItem {
    inner: MenuItemBase,
}

#[inherit_methods(from = "self.inner")]
impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_app_kit();
        let inner = MenuItemBase::new(parent)?;
        Ok(Self { inner })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()>;

    pub async fn wait_click(&self) {
        self.inner.wait_click().await
    }
}

winio_handle::impl_as_menu_item!(MenuItem, inner);

#[derive(Debug)]
pub struct PopupMenuItem {
    inner: MenuItemBase,
    menu: MenuBase,
}

#[inherit_methods(from = "self.inner")]
impl PopupMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_app_kit();
        let inner = MenuItemBase::new(parent)?;
        let menu = MenuBase::new()?;
        catch(|| {
            inner.inner.setSubmenu(Some(&menu.inner));
        })?;
        Ok(Self { inner, menu })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        let s = s.as_ref();
        self.inner.set_text(s)?;
        catch(|| {
            self.menu.inner.setTitle(&NSString::from_str(s));
        })
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;
}

winio_handle::impl_as_menu_container!(PopupMenuItem, menu);
winio_handle::impl_as_menu_item!(PopupMenuItem, inner);

#[derive(Debug)]
pub struct CheckMenuItem {
    inner: MenuItemBase,
}

#[inherit_methods(from = "self.inner")]
impl CheckMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_app_kit();
        let inner = MenuItemBase::new(parent)?;
        Ok(Self { inner })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_checked(&self) -> Result<bool>;

    pub fn set_checked(&mut self, checked: bool) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.inner.wait_click().await;
        if let Ok(checked) = self.is_checked() {
            self.inner.set_checked(!checked).ok();
        }
    }
}

winio_handle::impl_as_menu_item!(CheckMenuItem, inner);

#[derive(Debug)]
pub struct RadioMenuItem {
    inner: MenuItemBase,
}

#[inherit_methods(from = "self.inner")]
impl RadioMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_app_kit();
        let inner = MenuItemBase::new(parent)?;
        Ok(Self { inner })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_checked(&self) -> Result<bool>;

    pub fn set_checked(&mut self, checked: bool) -> Result<()>;

    pub fn shortcut(&self) -> Result<Option<Shortcut>>;

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()>;

    pub async fn wait_click(&self) {
        self.inner.wait_click().await;
        self.inner.set_checked(true).ok();
    }
}

winio_handle::impl_as_menu_item!(RadioMenuItem, inner);

#[derive(Debug)]
pub struct SeparatorMenuItem {
    parent: Weak<NSMenu>,
    inner: Retained<NSMenuItem>,
}

impl SeparatorMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        catch(|| {
            let parent = parent.as_menu_container().as_app_kit();
            let inner = NSMenuItem::separatorItem(parent.mtm());
            parent.addItem(&inner);
            Self {
                parent: Weak::new(parent),
                inner,
            }
        })
    }
}

impl Drop for SeparatorMenuItem {
    fn drop(&mut self) {
        if let Some(parent) = self.parent.load() {
            let _ = catch(|| parent.removeItem(&self.inner));
        }
    }
}

impl AsMenuItem for SeparatorMenuItem {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        BorrowedMenuItem::app_kit(&self.inner)
    }
}
