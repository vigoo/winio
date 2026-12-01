use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ptr::{null, null_mut},
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use widestring::U16CString;
use windows_core::WIN32_ERROR;
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, HWND, POINT},
    Graphics::Gdi::{ClientToScreen, HBITMAP},
    UI::{
        HiDpi::GetSystemMetricsForDpi,
        Input::KeyboardAndMouse::{
            VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT,
            VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7,
            VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT,
            VK_SPACE, VK_TAB, VK_UP,
        },
        WindowsAndMessaging::{
            ACCEL, ACCEL_VIRT_FLAGS, CheckMenuItem, CreateAcceleratorTableW, CreateMenu,
            CreatePopupMenu, DeleteMenu, DestroyAcceleratorTable, DestroyMenu, DrawMenuBar,
            EnableMenuItem, FALT, FCONTROL, FSHIFT, FVIRTKEY, GA_ROOT, GetAncestor, GetMenu,
            GetMenuItemInfoW, GetMenuState, HACCEL, HMENU, InsertMenuItemW, MENUITEMINFOW,
            MF_BYCOMMAND, MF_CHECKED, MF_DISABLED, MF_ENABLED, MF_GRAYED, MF_SEPARATOR,
            MF_UNCHECKED, MFT_RADIOCHECK, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STRING,
            MIIM_SUBMENU, PostMessageW, SM_CXMENUCHECK, SM_CYMENUCHECK, SetForegroundWindow,
            SetMenu, SetMenuItemInfoW, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN,
            TrackPopupMenuEx, WM_NULL,
        },
    },
};
use winio_callback::Callback;
use winio_handle::{
    AsMenuContainer, AsMenuItem, AsWidget, AsWindow, BorrowedMenuContainer, BorrowedMenuItem,
};
use winio_pollable::GlobalRuntime;
use winio_primitive::{KeyCode, Modifiers, Point, Shortcut, StandardMenuItem};
use winio_ui_windows_common::syscall;

use crate::{
    Error, Result, get_u16c,
    platform::{
        dpi::{DpiAware, get_dpi_for_window},
        image::{Image, WinBitmap},
    },
    with_u16c,
};

#[derive(Debug)]
pub(crate) struct OwnedMenu(pub HMENU);

impl OwnedMenu {
    pub fn new() -> Result<Self> {
        let hmenu = unsafe { CreateMenu() };
        if hmenu.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self(hmenu))
    }

    pub fn new_popup() -> Result<Self> {
        let hmenu = unsafe { CreatePopupMenu() };
        if hmenu.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self(hmenu))
    }
}

impl Drop for OwnedMenu {
    fn drop(&mut self) {
        unsafe { DestroyMenu(self.0) };
    }
}

impl AsMenuContainer for OwnedMenu {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        unsafe { BorrowedMenuContainer::win32(self.0) }
    }
}

struct MenuCommandEntry {
    parent: HMENU,
    callback: Rc<Callback<()>>,
    is_quit: Cell<bool>,
}

struct WindowAccelTable {
    entries: HashMap<u16, ACCEL>,
    haccel: HACCEL,
    dirty: bool,
}

impl WindowAccelTable {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            haccel: null_mut(),
            dirty: false,
        }
    }

    fn rebuild_if_needed(&mut self) -> Option<HACCEL> {
        if self.dirty {
            if !self.haccel.is_null() {
                unsafe { DestroyAcceleratorTable(self.haccel) };
                self.haccel = null_mut();
            }
            if !self.entries.is_empty() {
                let accels: Vec<ACCEL> = self.entries.values().copied().collect();
                self.haccel =
                    unsafe { CreateAcceleratorTableW(accels.as_ptr(), accels.len() as _) };
            }
            self.dirty = false;
        }
        (!self.haccel.is_null()).then_some(self.haccel)
    }
}

impl Drop for WindowAccelTable {
    fn drop(&mut self) {
        if !self.haccel.is_null() {
            unsafe { DestroyAcceleratorTable(self.haccel) };
        }
    }
}

thread_local! {
    static HMENU_HWND_MAP: RefCell<HashMap<HMENU, HWND>> = RefCell::new(HashMap::new());
    static MENUBAR_HWND_MAP: RefCell<HashMap<HMENU, HWND>> = RefCell::new(HashMap::new());
    static HMENU_PARENT_MAP: RefCell<HashMap<HMENU, HMENU>> = RefCell::new(HashMap::new());
    static MENU_COMMANDS: RefCell<HashMap<u32, MenuCommandEntry>> = RefCell::new(HashMap::new());
    static WINDOW_ACCELS: RefCell<HashMap<HWND, WindowAccelTable>> = RefCell::new(HashMap::new());
}

pub(crate) fn dispatch_menu_command(id: u32) -> bool {
    let entry = MENU_COMMANDS.with_borrow(|map| {
        map.get(&id)
            .map(|e| (e.parent, e.callback.clone(), e.is_quit.get()))
    });
    if let Some((parent, callback, is_quit)) = entry {
        let state = unsafe { GetMenuState(parent, id, MF_BYCOMMAND) };
        if (state & (MF_DISABLED | MF_GRAYED)) != 0 {
            return false;
        }
        if is_quit {
            crate::request_quit();
        }
        callback.signal::<GlobalRuntime>(());
        true
    } else {
        false
    }
}

pub(crate) fn get_accel_table(hwnd: HWND) -> Option<HACCEL> {
    // Suppress accelerators when the window's menu bar is hidden or removed.
    if unsafe { GetMenu(hwnd) }.is_null() {
        return None;
    }
    WINDOW_ACCELS.with_borrow_mut(|map| map.get_mut(&hwnd)?.rebuild_if_needed())
}

fn key_to_vk(key: KeyCode) -> Option<u16> {
    match key {
        KeyCode::Char(c) => match c.to_ascii_uppercase() {
            c @ ('A'..='Z' | '0'..='9') => Some(c as u16),
            ' ' => Some(VK_SPACE),
            ',' => Some(VK_OEM_COMMA),
            '.' => Some(VK_OEM_PERIOD),
            '-' => Some(VK_OEM_MINUS),
            '=' | '+' => Some(VK_OEM_PLUS),
            '/' => Some(VK_OEM_2),
            ';' => Some(VK_OEM_1),
            '[' => Some(VK_OEM_4),
            '\\' => Some(VK_OEM_5),
            ']' => Some(VK_OEM_6),
            '\'' => Some(VK_OEM_7),
            '`' => Some(VK_OEM_3),
            _ => None,
        },
        KeyCode::F(n @ 1..=24) => Some(VK_F1 + (n as u16 - 1)),
        KeyCode::Enter => Some(VK_RETURN),
        KeyCode::Backspace => Some(VK_BACK),
        KeyCode::Delete => Some(VK_DELETE),
        KeyCode::Insert => Some(VK_INSERT),
        KeyCode::Tab => Some(VK_TAB),
        KeyCode::Esc => Some(VK_ESCAPE),
        KeyCode::Home => Some(VK_HOME),
        KeyCode::End => Some(VK_END),
        KeyCode::PageUp => Some(VK_PRIOR),
        KeyCode::PageDown => Some(VK_NEXT),
        KeyCode::Left => Some(VK_LEFT),
        KeyCode::Right => Some(VK_RIGHT),
        KeyCode::Up => Some(VK_UP),
        KeyCode::Down => Some(VK_DOWN),
        _ => None,
    }
}

fn shortcut_to_accel(cmd: u16, shortcut: Shortcut) -> Option<ACCEL> {
    if shortcut.modifiers.contains(Modifiers::META) {
        return None;
    }
    let key = key_to_vk(shortcut.key)?;
    let mut f_virt: ACCEL_VIRT_FLAGS = FVIRTKEY;
    if shortcut.modifiers.contains(Modifiers::CONTROL) {
        f_virt |= FCONTROL;
    }
    if shortcut.modifiers.contains(Modifiers::SHIFT) {
        f_virt |= FSHIFT;
    }
    if shortcut.modifiers.contains(Modifiers::ALT) {
        f_virt |= FALT;
    }
    Some(ACCEL {
        fVirt: f_virt,
        key,
        cmd,
    })
}

fn update_window_accel(hwnd: HWND, id: u32, shortcut: Option<Shortcut>) {
    let Ok(cmd) = u16::try_from(id) else {
        return;
    };
    WINDOW_ACCELS.with_borrow_mut(|map| {
        let accel = shortcut.and_then(|s| shortcut_to_accel(cmd, s));
        match accel {
            Some(accel) => {
                let table = map.entry(hwnd).or_insert_with(WindowAccelTable::new);
                table.entries.insert(cmd, accel);
                table.dirty = true;
            }
            None => {
                if let Some(table) = map.get_mut(&hwnd)
                    && table.entries.remove(&cmd).is_some()
                {
                    table.dirty = true;
                }
            }
        }
    });
}

fn formatted_shortcut_label(shortcut: Option<Shortcut>) -> Option<String> {
    let shortcut = shortcut?;
    shortcut_to_accel(0, shortcut)?;
    let label = shortcut.display_label();
    (!label.is_empty()).then_some(label)
}

pub(crate) fn set_menu_owner(menu: &OwnedMenu, owner: HWND) {
    HMENU_HWND_MAP.with_borrow_mut(|map| {
        map.insert(menu.0, owner);
    });
}

fn root_menu(mut m: HMENU) -> HMENU {
    HMENU_PARENT_MAP.with_borrow(|map| {
        while let Some(parent) = map.get(&m) {
            m = *parent;
        }
    });
    m
}

fn parent_window(m: HMENU) -> Option<HWND> {
    let root = root_menu(m);
    HMENU_HWND_MAP.with_borrow(|map| map.get(&root).copied())
}

fn parent_menubar_window(m: HMENU) -> Option<HWND> {
    let root = root_menu(m);
    MENUBAR_HWND_MAP.with_borrow(|map| map.get(&root).copied())
}

struct MenuIcon {
    _bitmap: WinBitmap,
    image: Image,
    size: (i32, i32),
}

thread_local! {
    static HMENU_ICONS: RefCell<HashMap<(HMENU, u32), MenuIcon>> = RefCell::new(HashMap::new());
}

fn menu_icon_size(parent: HMENU) -> (i32, i32) {
    let dpi = get_dpi_for_window(parent_window(parent).unwrap_or_default());
    unsafe {
        (
            GetSystemMetricsForDpi(SM_CXMENUCHECK, dpi),
            GetSystemMetricsForDpi(SM_CYMENUCHECK, dpi),
        )
    }
}

fn set_item_bitmap(parent: HMENU, id: u32, bitmap: HBITMAP) -> Result<()> {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as _;
    info.fMask = MIIM_BITMAP;
    info.hbmpItem = bitmap;
    syscall!(BOOL, SetMenuItemInfoW(parent, id, 0, &info))?;
    Ok(())
}

fn refresh_menu_icons_for_keys(keys: Vec<(HMENU, u32)>) -> Result<()> {
    for key in keys {
        let Some((image, old_size)) = HMENU_ICONS
            .with_borrow(|icons| icons.get(&key).map(|icon| (icon.image.clone(), icon.size)))
        else {
            continue;
        };

        let size = menu_icon_size(key.0);
        if size == old_size {
            continue;
        }

        let bitmap = image.to_hbitmap(size)?;
        set_item_bitmap(key.0, key.1, bitmap.0)?;
        HMENU_ICONS.with_borrow_mut(|icons| {
            icons.insert(
                key,
                MenuIcon {
                    _bitmap: bitmap,
                    image,
                    size,
                },
            )
        });
    }
    Ok(())
}

pub(crate) fn refresh_menu_icons(hwnd: HWND) -> Result<()> {
    let keys = HMENU_ICONS.with_borrow(|icons| {
        icons
            .keys()
            .copied()
            .filter(|&(parent, _)| parent_window(parent) == Some(hwnd))
            .collect::<Vec<_>>()
    });

    refresh_menu_icons_for_keys(keys)?;
    syscall!(BOOL, DrawMenuBar(hwnd))?;
    Ok(())
}

fn refresh_popup_menu_icons(root: HMENU) {
    let keys = HMENU_ICONS.with_borrow(|icons| {
        icons
            .keys()
            .copied()
            .filter(|&(parent, _)| root_menu(parent) == root)
            .collect::<Vec<_>>()
    });
    let _ = refresh_menu_icons_for_keys(keys);
}

#[derive(Debug)]
pub struct MenuBar {
    inner: OwnedMenu,
}

impl MenuBar {
    pub fn new(parent: impl AsWindow) -> Result<Self> {
        let parent = parent.as_window().as_win32();
        let old_mean = unsafe { GetMenu(parent) };
        if !old_mean.is_null() {
            return Err(WIN32_ERROR(ERROR_INVALID_PARAMETER as _)
                .to_hresult()
                .into());
        }
        let inner = OwnedMenu::new()?;
        syscall!(BOOL, SetMenu(parent, inner.0))?;
        syscall!(BOOL, DrawMenuBar(parent))?;
        set_menu_owner(&inner, parent);
        MENUBAR_HWND_MAP.with_borrow_mut(|map| {
            map.insert(inner.0, parent);
        });
        Ok(Self { inner })
    }

    pub fn is_visible(&self) -> Result<bool> {
        let parent_window = parent_menubar_window(self.inner.0);
        if let Some(hwnd) = parent_window {
            let old_mean = unsafe { GetMenu(hwnd) };
            Ok(old_mean == self.inner.0)
        } else {
            Ok(false)
        }
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        let parent_window = parent_menubar_window(self.inner.0);
        if let Some(hwnd) = parent_window {
            if visible {
                syscall!(BOOL, SetMenu(hwnd, self.inner.0))?;
            } else {
                syscall!(BOOL, SetMenu(hwnd, std::ptr::null_mut()))?;
            }
            syscall!(BOOL, DrawMenuBar(hwnd))?;
        }
        Ok(())
    }

    pub fn app_menu(&self) -> Option<BorrowedMenuContainer<'_>> {
        None
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        HMENU_HWND_MAP.with_borrow_mut(|map| map.remove(&self.inner.0));
        if let Some(hwnd) = MENUBAR_HWND_MAP.with_borrow_mut(|map| map.remove(&self.inner.0)) {
            WINDOW_ACCELS.with_borrow_mut(|map| map.remove(&hwnd));
        }
    }
}

#[derive(Debug)]
pub struct PopupMenu {
    menu: OwnedMenu,
    on_dismiss: Rc<Callback<()>>,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            menu: OwnedMenu::new_popup()?,
            on_dismiss: Rc::new(Callback::new()),
        })
    }

    fn show_at(
        &self,
        anchor_hwnd: HWND,
        owner_hwnd: HWND,
        pos: Point,
        device_y_offset: i32,
    ) -> Result<()> {
        let dpi = get_dpi_for_window(anchor_hwnd);
        let dev = pos.to_device(dpi);
        let mut pt = POINT {
            x: dev.x.round() as i32,
            y: dev.y.round() as i32 + device_y_offset,
        };
        syscall!(BOOL, ClientToScreen(anchor_hwnd, &mut pt))?;
        set_menu_owner(&self.menu, owner_hwnd);
        refresh_popup_menu_icons(self.menu.0);
        let on_dismiss = self.on_dismiss.clone();
        let cmd = unsafe {
            SetForegroundWindow(owner_hwnd);
            let cmd = TrackPopupMenuEx(
                self.menu.0,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                owner_hwnd,
                null(),
            ) as u32;
            PostMessageW(owner_hwnd, WM_NULL, 0, 0);
            cmd
        };
        HMENU_HWND_MAP.with_borrow_mut(|map| map.remove(&self.menu.0));
        if cmd != 0 {
            dispatch_menu_command(cmd);
        }
        on_dismiss.signal::<GlobalRuntime>(());
        Ok(())
    }

    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        let hwnd = window.as_window().as_win32();
        let inset = crate::tool_bar::visible_toolbar_height(hwnd);
        self.show_at(hwnd, hwnd, pos, inset)
    }

    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        let widget_hwnd = widget.as_widget().as_win32();
        let root = unsafe { GetAncestor(widget_hwnd, GA_ROOT) };
        let owner = if root.is_null() { widget_hwnd } else { root };
        self.show_at(widget_hwnd, owner, pos, 0)
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        HMENU_HWND_MAP.with_borrow_mut(|map| map.remove(&self.menu.0));
    }
}

winio_handle::impl_as_menu_container!(PopupMenu, menu);

fn menu_id() -> u32 {
    const MIN_ID: u32 = 1000;
    const MAX_ID: u32 = u16::MAX as u32;
    thread_local! {
        static MENU_ID: Cell<u32> = const { Cell::new(MIN_ID) };
    }
    MENU_ID.with(|id| {
        MENU_COMMANDS.with_borrow(|used| {
            let mut candidate = id.get();
            for _ in MIN_ID..=MAX_ID {
                let next = if candidate >= MAX_ID {
                    MIN_ID
                } else {
                    candidate + 1
                };
                if !used.contains_key(&candidate) {
                    id.set(next);
                    return candidate;
                }
                candidate = next;
            }
            id.set(MIN_ID);
            candidate
        })
    })
}

#[derive(Debug)]
struct MenuItemImpl {
    parent: HMENU,
    id: u32,
    base_text: String,
    shortcut: Option<Shortcut>,
    on_click: Rc<Callback<()>>,
}

impl MenuItemImpl {
    pub fn new(parent: HMENU, flags: u32) -> Result<Self> {
        let id = menu_id();
        let mut text = [0u16];
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as _;
        info.fMask = MIIM_ID | MIIM_FTYPE | MIIM_STRING;
        info.fType = flags;
        info.wID = id;
        info.dwTypeData = text.as_mut_ptr();
        info.cch = 0;
        syscall!(BOOL, InsertMenuItemW(parent, id, 0, &info))?;
        if let Some(w) = parent_menubar_window(parent) {
            syscall!(BOOL, DrawMenuBar(w))?;
        }
        let on_click = Rc::new(Callback::new());
        MENU_COMMANDS.with_borrow_mut(|map| {
            map.insert(
                id,
                MenuCommandEntry {
                    parent,
                    callback: on_click.clone(),
                    is_quit: Cell::new(false),
                },
            );
        });
        Ok(Self {
            parent,
            id,
            base_text: String::new(),
            shortcut: None,
            on_click,
        })
    }

    pub fn new_with(parent: HMENU, item: HMENU) -> Result<Self> {
        let id = menu_id();
        let mut text = [0u16];
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as _;
        info.fMask = MIIM_ID | MIIM_SUBMENU | MIIM_STRING;
        info.wID = id;
        info.hSubMenu = item;
        info.dwTypeData = text.as_mut_ptr();
        info.cch = 0;
        syscall!(BOOL, InsertMenuItemW(parent, id, 0, &info))?;
        if let Some(w) = parent_menubar_window(parent) {
            syscall!(BOOL, DrawMenuBar(w))?;
        }
        let on_click = Rc::new(Callback::new());
        Ok(Self {
            parent,
            id,
            base_text: String::new(),
            shortcut: None,
            on_click,
        })
    }

    pub fn is_enabled(&self) -> Result<bool> {
        let state = unsafe { GetMenuState(self.parent, self.id, MF_BYCOMMAND) };
        Ok((state & (MF_DISABLED | MF_GRAYED)) == 0)
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        unsafe {
            EnableMenuItem(
                self.parent,
                self.id,
                MF_BYCOMMAND
                    | if enabled {
                        MF_ENABLED
                    } else {
                        MF_DISABLED | MF_GRAYED
                    },
            )
        };
        if let Some(hwnd) = parent_menubar_window(self.parent) {
            let _ = syscall!(BOOL, DrawMenuBar(hwnd));
        }
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        let full = self.text_u16()?.to_string_lossy();
        if formatted_shortcut_label(self.shortcut).is_some()
            && let Some((label, _)) = full.rsplit_once('\t')
        {
            return Ok(label.to_string());
        }
        Ok(full)
    }

    pub fn text_u16(&self) -> Result<U16CString> {
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as _;
        info.fMask = MIIM_STRING;
        syscall!(BOOL, GetMenuItemInfoW(self.parent, self.id, 0, &mut info))?;
        unsafe {
            get_u16c(info.cch as _, |buf| {
                info.dwTypeData = buf.as_mut_ptr().cast();
                info.cch = buf.len() as _;
                syscall!(BOOL, GetMenuItemInfoW(self.parent, self.id, 0, &mut info))?;
                Ok(info.cch as _)
            })
        }
    }

    fn apply_formatted_text(&self) -> Result<()> {
        let display = match formatted_shortcut_label(self.shortcut) {
            Some(label) => format!("{}\t{label}", self.base_text),
            None => self.base_text.clone(),
        };
        with_u16c(&display, |s| {
            let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
            info.cbSize = size_of::<MENUITEMINFOW>() as _;
            info.fMask = MIIM_STRING;
            info.dwTypeData = s.as_ptr() as _;
            info.cch = s.len() as _;
            syscall!(BOOL, SetMenuItemInfoW(self.parent, self.id, 0, &info))?;
            Ok(())
        })?;
        if let Some(hwnd) = parent_menubar_window(self.parent) {
            let _ = syscall!(BOOL, DrawMenuBar(hwnd));
        }
        Ok(())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.base_text = s.as_ref().to_string();
        self.apply_formatted_text()
    }

    pub fn shortcut(&self) -> Result<Option<Shortcut>> {
        Ok(self.shortcut)
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Shortcut>) -> Result<()> {
        self.shortcut = shortcut;
        self.apply_formatted_text()?;
        if let Some(hwnd) = parent_menubar_window(self.parent) {
            update_window_accel(hwnd, self.id, shortcut);
        }
        Ok(())
    }

    pub fn set_standard_role(&mut self, role: StandardMenuItem) -> Result<()> {
        let is_quit = role == StandardMenuItem::Quit;
        MENU_COMMANDS.with_borrow(|map| {
            if let Some(entry) = map.get(&self.id) {
                entry.is_quit.set(is_quit);
            }
        });
        Ok(())
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        let key = (self.parent, self.id);

        let icon = match icon {
            Some(image) => {
                let size = menu_icon_size(self.parent);
                let bitmap = image.to_hbitmap(size)?;
                set_item_bitmap(self.parent, self.id, bitmap.0)?;
                Some(MenuIcon {
                    _bitmap: bitmap,
                    image: image.clone(),
                    size,
                })
            }
            None => {
                set_item_bitmap(self.parent, self.id, null_mut())?;
                None
            }
        };

        HMENU_ICONS.with_borrow_mut(|icons| match icon {
            Some(icon) => icons.insert(key, icon),
            None => icons.remove(&key),
        });

        if let Some(hwnd) = parent_menubar_window(self.parent) {
            syscall!(BOOL, DrawMenuBar(hwnd))?;
        }
        Ok(())
    }

    pub fn is_checked_impl(&self) -> bool {
        let state = unsafe { GetMenuState(self.parent, self.id, MF_BYCOMMAND) };
        (state & MF_CHECKED) != 0
    }

    pub fn is_checked(&self) -> Result<bool> {
        Ok(self.is_checked_impl())
    }

    pub fn set_checked_impl(&self, checked: bool) {
        unsafe {
            CheckMenuItem(
                self.parent,
                self.id,
                MF_BYCOMMAND | if checked { MF_CHECKED } else { MF_UNCHECKED },
            )
        };
    }

    pub fn set_checked(&mut self, checked: bool) -> Result<()> {
        self.set_checked_impl(checked);
        Ok(())
    }

    pub async fn wait_click(&self) {
        self.on_click.wait().await;
    }
}

impl AsMenuItem for MenuItemImpl {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        unsafe { BorrowedMenuItem::win32(self.parent, self.id) }
    }
}

impl Drop for MenuItemImpl {
    fn drop(&mut self) {
        let _ = syscall!(BOOL, DeleteMenu(self.parent, self.id, MF_BYCOMMAND));
        HMENU_ICONS.with_borrow_mut(|icons| icons.remove(&(self.parent, self.id)));
        MENU_COMMANDS.with_borrow_mut(|map| map.remove(&self.id));
        if self.shortcut.is_some()
            && let Some(hwnd) = parent_menubar_window(self.parent)
        {
            update_window_accel(hwnd, self.id, None);
        }
    }
}

#[derive(Debug)]
pub struct MenuBarItem {
    inner: OwnedMenu,
    item: MenuItemImpl,
}

#[inherit_methods(from = "self.item")]
impl MenuBarItem {
    pub fn new(parent: &MenuBar) -> Result<Self> {
        let parent = parent.inner.0;
        let inner = OwnedMenu::new()?;
        let item = MenuItemImpl::new_with(parent, inner.0)?;
        HMENU_PARENT_MAP.with_borrow_mut(|map| map.insert(inner.0, parent));
        Ok(Self { inner, item })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;
}

impl Drop for MenuBarItem {
    fn drop(&mut self) {
        HMENU_PARENT_MAP.with_borrow_mut(|map| map.remove(&self.inner.0));
    }
}

winio_handle::impl_as_menu_container!(MenuBarItem, inner);

#[derive(Debug)]
pub struct MenuItem {
    item: MenuItemImpl,
}

#[inherit_methods(from = "self.item")]
impl MenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_win32();
        let item = MenuItemImpl::new(parent, 0)?;
        Ok(Self { item })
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
        self.item.wait_click().await;
    }
}

winio_handle::impl_as_menu_item!(MenuItem, item);

#[derive(Debug)]
pub struct PopupMenuItem {
    inner: OwnedMenu,
    item: MenuItemImpl,
}

#[inherit_methods(from = "self.item")]
impl PopupMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_win32();
        let inner = OwnedMenu::new()?;
        let item = MenuItemImpl::new_with(parent, inner.0)?;
        HMENU_PARENT_MAP.with_borrow_mut(|map| map.insert(inner.0, parent));
        Ok(Self { inner, item })
    }

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, enabled: bool) -> Result<()>;

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()>;
}

impl Drop for PopupMenuItem {
    fn drop(&mut self) {
        HMENU_PARENT_MAP.with_borrow_mut(|map| map.remove(&self.inner.0));
    }
}

winio_handle::impl_as_menu_container!(PopupMenuItem, inner);
winio_handle::impl_as_menu_item!(PopupMenuItem, item);

#[derive(Debug)]
pub struct CheckMenuItem {
    item: MenuItemImpl,
}

#[inherit_methods(from = "self.item")]
impl CheckMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_win32();
        let item = MenuItemImpl::new(parent, 0)?;
        Ok(Self { item })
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
        self.item.wait_click().await;
        self.item.set_checked_impl(!self.item.is_checked_impl());
    }
}

winio_handle::impl_as_menu_item!(CheckMenuItem, item);

#[derive(Debug)]
pub struct RadioMenuItem {
    item: MenuItemImpl,
}

#[inherit_methods(from = "self.item")]
impl RadioMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_win32();
        let item = MenuItemImpl::new(parent, MFT_RADIOCHECK)?;
        Ok(Self { item })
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
        self.item.wait_click().await;
        self.item.set_checked_impl(true);
    }
}

winio_handle::impl_as_menu_item!(RadioMenuItem, item);

#[derive(Debug)]
pub struct SeparatorMenuItem {
    item: MenuItemImpl,
}

impl SeparatorMenuItem {
    pub fn new(parent: impl AsMenuContainer) -> Result<Self> {
        let parent = parent.as_menu_container().as_win32();
        let item = MenuItemImpl::new(parent, MF_SEPARATOR)?;
        Ok(Self { item })
    }
}

winio_handle::impl_as_menu_item!(SeparatorMenuItem, item);
