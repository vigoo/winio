use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    mem::MaybeUninit,
    ptr::{null, null_mut},
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use widestring::U16CStr;
use windows_core::WIN32_ERROR;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{MapWindowPoints, ScreenToClient},
        UI::{
            Controls::{
                HIMAGELIST, HTREEITEM, I_IMAGENONE, ILC_COLOR32, ImageList_Add, ImageList_Create,
                ImageList_Destroy, NM_DBLCLK, NM_RCLICK, NMHDR, NMTREEVIEWW, SetWindowTheme,
                TVE_COLLAPSE, TVE_EXPAND, TVGN_CARET, TVGN_DROPHILITE, TVHITTESTINFO, TVI_FIRST,
                TVIF_CHILDREN, TVIF_IMAGE, TVIF_PARAM, TVIF_SELECTEDIMAGE, TVIF_STATE, TVIF_TEXT,
                TVINSERTSTRUCTW, TVINSERTSTRUCTW_0, TVIS_EXPANDED, TVIS_EXPANDEDONCE, TVITEMW,
                TVM_DELETEITEM, TVM_ENSUREVISIBLE, TVM_EXPAND, TVM_GETITEMRECT, TVM_GETITEMW,
                TVM_HITTEST, TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETBKCOLOR, TVM_SETIMAGELIST,
                TVM_SETINSERTMARK, TVM_SETITEMW, TVM_SETLINECOLOR, TVM_SETTEXTCOLOR,
                TVN_BEGINDRAGW, TVN_ITEMEXPANDEDW, TVN_ITEMEXPANDINGW, TVN_SELCHANGEDW,
                TVS_FULLROWSELECT, TVS_HASBUTTONS, TVS_HASLINES, TVS_LINESATROOT,
                TVS_SHOWSELALWAYS, TVSIL_NORMAL, WC_TREEVIEWW,
            },
            HiDpi::GetSystemMetricsForDpi,
            Input::KeyboardAndMouse::{
                GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                DLGC_WANTMESSAGE, GetClientRect, GetCursorPos, IDC_ARROW, IDC_NO, KillTimer,
                LoadCursorW, SB_LINEDOWN, SB_LINEUP, SM_CXSMICON, SM_CYSMICON, SWP_NOACTIVATE,
                SWP_NOZORDER, SendMessageW, SetCursor, SetTimer, SetWindowPos, WM_CAPTURECHANGED,
                WM_CONTEXTMENU, WM_DPICHANGED_AFTERPARENT, WM_GETDLGCODE, WM_KEYDOWN,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NOTIFY, WM_RBUTTONDOWN,
                WM_SETCURSOR, WM_SETFONT, WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WM_TIMER,
                WM_VSCROLL, WS_CHILD, WS_CHILDWINDOW, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE,
                WS_EX_CONTROLPARENT, WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
    w,
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget};
use winio_pollable::GlobalRuntime;
use winio_primitive::{
    Color, DropPosition, KeyEvent, Measurement, Point, Size, TREE_AUTOSCROLL_INTERVAL_MS,
    TREE_AUTOSCROLL_MARGIN, TREE_DRAG_THRESHOLD, TREE_SPRING_LOAD_DELAY_MS, TreeDropProposal,
    TreeNodeId, classify_drop_position, edge_autoscroll_direction, exceeded_drag_threshold,
};
use winio_ui_windows_common::{is_dark_mode_allowed_for_app, syscall};

use crate::{
    Error, Image, Result,
    platform::{
        dpi::{DpiAware, get_dpi_for_window},
        keyboard::key_event_from_msg,
    },
    widgets::{Widget, system_colors, with_u16c},
    window_class_name,
};

const SUBCLASS_ID: usize = 0x5749_4E54;
const TIMER_SPRING_LOAD: usize = 1;
const TIMER_AUTOSCROLL: usize = 2;

type CanDragFn = Box<dyn Fn(TreeNodeId) -> bool>;
type CanDropFn = Box<dyn Fn(TreeDropProposal) -> bool>;

fn invalid_param() -> Error {
    Error::new(
        WIN32_ERROR(ERROR_INVALID_PARAMETER).to_hresult(),
        "invalid tree node id",
    )
}

fn colorref(c: Color) -> u32 {
    (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16)
}

struct WinImageList(HIMAGELIST);

impl Drop for WinImageList {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { ImageList_Destroy(self.0) };
        }
    }
}

impl fmt::Debug for WinImageList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WinImageList").field(&self.0).finish()
    }
}

#[derive(Debug, Default)]
struct DragSession {
    capturing: bool,
    active: bool,
    source: Option<TreeNodeId>,
    origin: Point,
    press_pos: Option<Point>,
    proposal: Option<TreeDropProposal>,
    accepted: bool,
    spring_target: Option<TreeNodeId>,
    spring_timer_running: bool,
    autoscroll_dir: i32,
    autoscroll_timer_running: bool,
}

struct TreeModel {
    next_id: usize,
    items: HashMap<TreeNodeId, HTREEITEM>,
    parents: HashMap<TreeNodeId, Option<TreeNodeId>>,
    children: HashMap<Option<TreeNodeId>, Vec<TreeNodeId>>,
    expandable: HashMap<TreeNodeId, bool>,
    icons: HashMap<TreeNodeId, Image>,
    image_list: Option<WinImageList>,
    image_list_size: (i32, i32),
    /// Deduplicated `HIMAGELIST` indices keyed by `Image`'s `Rc<DynamicImage>`
    /// pointer; the stored `Image` keeps the `Rc` alive so addresses are never
    /// reused while cached.
    icon_cache: HashMap<usize, (Image, i32)>,
}

impl TreeModel {
    fn new() -> Self {
        Self {
            next_id: 1,
            items: HashMap::new(),
            parents: HashMap::new(),
            children: HashMap::new(),
            expandable: HashMap::new(),
            icons: HashMap::new(),
            image_list: None,
            image_list_size: (0, 0),
            icon_cache: HashMap::new(),
        }
    }

    fn remove_subtree_metadata(&mut self, id: TreeNodeId) -> Option<HTREEITEM> {
        let hitem = self.items.remove(&id)?;
        let parent = self.parents.remove(&id).flatten();
        if let Some(siblings) = self.children.get_mut(&parent) {
            siblings.retain(|&c| c != id);
        }
        self.expandable.remove(&id);
        self.icons.remove(&id);

        let mut stack = self.children.remove(&Some(id)).unwrap_or_default();
        while let Some(child_id) = stack.pop() {
            self.items.remove(&child_id);
            self.parents.remove(&child_id);
            self.expandable.remove(&child_id);
            self.icons.remove(&child_id);
            if let Some(grandchildren) = self.children.remove(&Some(child_id)) {
                stack.extend(grandchildren);
            }
        }
        Some(hitem)
    }
}

struct TreeViewShared {
    host_hwnd: HWND,
    tree_hwnd: HWND,
    alive: Cell<bool>,
    programmatic: Cell<bool>,
    applying_theme: Cell<bool>,
    drag_enabled: Cell<bool>,
    lazy_expanded: Cell<Option<TreeNodeId>>,
    model: RefCell<TreeModel>,
    drag: RefCell<DragSession>,
    can_drag: RefCell<CanDragFn>,
    can_drop: RefCell<CanDropFn>,
    on_select: Callback<Option<TreeNodeId>>,
    on_expand: Callback<TreeNodeId>,
    on_collapse: Callback<TreeNodeId>,
    on_activate: Callback<TreeNodeId>,
    on_context_menu: Callback<(Option<TreeNodeId>, Point)>,
    on_drop: Callback<TreeDropProposal>,
    on_key_down: Callback<KeyEvent>,
}

/// Temporarily retain an `Rc<TreeViewShared>` from `dwRefData` so
/// `TreeViewShared` stays valid across synchronous `Callback::signal` calls
/// even if a handler drops `TreeView`.
unsafe fn retain_shared(data: usize) -> Option<Rc<TreeViewShared>> {
    if data == 0 {
        return None;
    }
    let ptr = data as *const TreeViewShared;
    unsafe {
        Rc::increment_strong_count(ptr);
        Some(Rc::from_raw(ptr))
    }
}

impl fmt::Debug for TreeViewShared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TreeViewShared").finish_non_exhaustive()
    }
}

fn apply_tree_color_messages(tree_hwnd: HWND) {
    unsafe {
        if let Ok(colors) = system_colors() {
            SendMessageW(
                tree_hwnd,
                TVM_SETBKCOLOR,
                0,
                colorref(colors.control_background) as LPARAM,
            );
            SendMessageW(
                tree_hwnd,
                TVM_SETTEXTCOLOR,
                0,
                colorref(colors.text) as LPARAM,
            );
            SendMessageW(
                tree_hwnd,
                TVM_SETLINECOLOR,
                0,
                colorref(colors.border) as LPARAM,
            );
        }
    }
}

fn apply_initial_tree_theme(tree_hwnd: HWND) {
    let dark = is_dark_mode_allowed_for_app();
    unsafe {
        if dark {
            SetWindowTheme(tree_hwnd, w!("DarkMode_Explorer"), null());
        } else {
            SetWindowTheme(tree_hwnd, w!("Explorer"), null());
        }
    }
    apply_tree_color_messages(tree_hwnd);
}

/// Re-applies the Explorer/DarkMode_Explorer theme and `TVM_SET*COLOR`
/// messages, guarded against re-entrancy because `SetWindowTheme` synchronously
/// sends `WM_THEMECHANGED` back to `tree_hwnd`. Always re-applying the theme
/// ensures `children_refresh_dark_mode` (which resets light-mode controls to
/// `null()`) never strips `"Explorer"` styling from the tree.
fn refresh_tree_theme(shared: &TreeViewShared) {
    if shared.applying_theme.get() {
        return;
    }
    struct ResetGuard<'a>(&'a Cell<bool>);
    impl Drop for ResetGuard<'_> {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }
    shared.applying_theme.set(true);
    let _guard = ResetGuard(&shared.applying_theme);

    let dark = is_dark_mode_allowed_for_app();
    unsafe {
        if dark {
            SetWindowTheme(shared.tree_hwnd, w!("DarkMode_Explorer"), null());
        } else {
            SetWindowTheme(shared.tree_hwnd, w!("Explorer"), null());
        }
    }
    apply_tree_color_messages(shared.tree_hwnd);
}

unsafe fn hitem_to_node_id(tree_hwnd: HWND, hitem: HTREEITEM) -> Option<TreeNodeId> {
    if hitem == 0 {
        return None;
    }
    let mut item: TVITEMW = unsafe { std::mem::zeroed() };
    item.mask = TVIF_PARAM;
    item.hItem = hitem;
    if unsafe { SendMessageW(tree_hwnd, TVM_GETITEMW, 0, &raw mut item as LPARAM) } != 0
        && item.lParam != 0
    {
        Some(TreeNodeId(item.lParam as usize))
    } else {
        None
    }
}

unsafe fn hit_test_hitem(tree_hwnd: HWND, x: i32, y: i32) -> HTREEITEM {
    let mut hti = TVHITTESTINFO {
        pt: POINT { x, y },
        flags: 0,
        hItem: 0,
    };
    unsafe { SendMessageW(tree_hwnd, TVM_HITTEST, 0, &raw mut hti as LPARAM) };
    hti.hItem
}

unsafe fn item_rect(tree_hwnd: HWND, hitem: HTREEITEM) -> Option<RECT> {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        // TVM_GETITEMRECT expects the HTREEITEM written at the start of the RECT
        // buffer.
        std::ptr::write_unaligned((&raw mut rect).cast::<HTREEITEM>(), hitem);
        if SendMessageW(tree_hwnd, TVM_GETITEMRECT, 0, &raw mut rect as LPARAM) != 0 {
            Some(rect)
        } else {
            None
        }
    }
}

fn clear_drag_visuals_and_timers(tree_hwnd: HWND, drag: &mut DragSession) {
    unsafe {
        if drag.spring_timer_running {
            KillTimer(tree_hwnd, TIMER_SPRING_LOAD);
            drag.spring_timer_running = false;
        }
        if drag.autoscroll_timer_running {
            KillTimer(tree_hwnd, TIMER_AUTOSCROLL);
            drag.autoscroll_timer_running = false;
        }
        SendMessageW(tree_hwnd, TVM_SETINSERTMARK, 0, 0);
        SendMessageW(tree_hwnd, TVM_SELECTITEM, TVGN_DROPHILITE as WPARAM, 0);
    }
    drag.spring_target = None;
    drag.autoscroll_dir = 0;
    drag.proposal = None;
    drag.accepted = false;
}

fn cancel_drag(shared: &TreeViewShared, release_capture: bool) {
    let was_capturing = {
        let mut drag = shared.drag.borrow_mut();
        clear_drag_visuals_and_timers(shared.tree_hwnd, &mut drag);
        let cap = drag.capturing;
        drag.capturing = false;
        drag.active = false;
        drag.source = None;
        cap
    };
    if release_capture && was_capturing {
        unsafe { ReleaseCapture() };
    }
}

fn icon_cache_key(img: &Image) -> usize {
    std::ptr::from_ref(img.as_dynamic_image()) as usize
}

fn ensure_icon_index(tree_hwnd: HWND, model: &mut TreeModel, img: &Image) -> Result<i32> {
    let dpi = get_dpi_for_window(tree_hwnd);
    let cx = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16);
    let cy = unsafe { GetSystemMetricsForDpi(SM_CYSMICON, dpi) }.max(16);

    if model.image_list.is_none() || model.image_list_size != (cx, cy) {
        let himl = unsafe { ImageList_Create(cx, cy, ILC_COLOR32, 8, 8) };
        if himl == 0 {
            return Err(Error::from_thread());
        }
        let list = WinImageList(himl);
        unsafe {
            SendMessageW(
                tree_hwnd,
                TVM_SETIMAGELIST,
                TVSIL_NORMAL as WPARAM,
                list.0 as LPARAM,
            );
        }
        model.image_list = Some(list);
        model.image_list_size = (cx, cy);
        model.icon_cache.clear();
    }

    let key = icon_cache_key(img);
    if let Some(&(_, idx)) = model.icon_cache.get(&key) {
        return Ok(idx);
    }
    let himl = model.image_list.as_ref().map(|l| l.0).unwrap_or(0);
    let bmp = img.to_hbitmap((cx, cy))?;
    let idx = unsafe { ImageList_Add(himl, bmp.0, null_mut()) };
    if idx < 0 {
        return Err(Error::from_thread());
    }
    model.icon_cache.insert(key, (img.clone(), idx));
    Ok(idx)
}

fn set_hitem_icon(tree_hwnd: HWND, hitem: HTREEITEM, idx: i32) {
    let mut item: TVITEMW = unsafe { std::mem::zeroed() };
    item.mask = TVIF_IMAGE | TVIF_SELECTEDIMAGE;
    item.hItem = hitem;
    item.iImage = idx;
    item.iSelectedImage = idx;
    unsafe {
        SendMessageW(tree_hwnd, TVM_SETITEMW, 0, &raw mut item as LPARAM);
    }
}

fn rebuild_image_list(shared: &TreeViewShared) -> Result<()> {
    let mut model = shared.model.borrow_mut();
    if model.icons.is_empty() {
        unsafe {
            SendMessageW(
                shared.tree_hwnd,
                TVM_SETIMAGELIST,
                TVSIL_NORMAL as WPARAM,
                0,
            );
        }
        model.image_list = None;
        model.image_list_size = (0, 0);
        model.icon_cache.clear();
        return Ok(());
    }
    let dpi = get_dpi_for_window(shared.tree_hwnd);
    let cx = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16);
    let cy = unsafe { GetSystemMetricsForDpi(SM_CYSMICON, dpi) }.max(16);
    let himl = unsafe { ImageList_Create(cx, cy, ILC_COLOR32, 8, 8) };
    if himl == 0 {
        return Err(Error::from_thread());
    }
    let list = WinImageList(himl);
    let mut cache: HashMap<usize, (Image, i32)> = HashMap::new();
    let mut indices = HashMap::new();
    for (&id, img) in &model.icons {
        let key = icon_cache_key(img);
        let idx = if let Some(&(_, cached)) = cache.get(&key) {
            cached
        } else {
            let bmp = img.to_hbitmap((cx, cy))?;
            let added = unsafe { ImageList_Add(list.0, bmp.0, null_mut()) };
            if added >= 0 {
                cache.insert(key, (img.clone(), added));
            }
            added
        };
        if idx >= 0 {
            indices.insert(id, idx);
        }
    }
    unsafe {
        SendMessageW(
            shared.tree_hwnd,
            TVM_SETIMAGELIST,
            TVSIL_NORMAL as WPARAM,
            list.0 as LPARAM,
        );
    }
    for (&id, &hitem) in &model.items {
        let idx = indices.get(&id).copied().unwrap_or(I_IMAGENONE);
        set_hitem_icon(shared.tree_hwnd, hitem, idx);
    }
    model.image_list = Some(list);
    model.image_list_size = (cx, cy);
    model.icon_cache = cache;
    Ok(())
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    if let Some(shared) = unsafe { retain_shared(data) } {
        if !shared.alive.get() {
            return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        }
        match msg {
            WM_SIZE => {
                let width = (lparam & 0xFFFF) as i16 as i32;
                let height = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                unsafe {
                    SetWindowPos(
                        shared.tree_hwnd,
                        null_mut(),
                        0,
                        0,
                        width.max(0),
                        height.max(0),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                if shared.alive.get() {
                    refresh_tree_theme(&shared);
                }
                return res;
            }
            WM_DPICHANGED_AFTERPARENT => {
                let _ = rebuild_image_list(&shared);
            }
            WM_NOTIFY => {
                let hdr = unsafe { &*(lparam as *const NMHDR) };
                if std::ptr::eq(hdr.hwndFrom, shared.tree_hwnd) {
                    match hdr.code {
                        TVN_SELCHANGEDW => {
                            if !shared.programmatic.get() {
                                let nmtv = unsafe { &*(lparam as *const NMTREEVIEWW) };
                                let sel = if nmtv.itemNew.hItem != 0 && nmtv.itemNew.lParam != 0 {
                                    Some(TreeNodeId(nmtv.itemNew.lParam as usize))
                                } else {
                                    None
                                };
                                shared.on_select.signal::<GlobalRuntime>(sel);
                                if !shared.alive.get() {
                                    return 0;
                                }
                            }
                        }
                        TVN_ITEMEXPANDINGW => {
                            if !shared.programmatic.get() {
                                let nmtv = unsafe { &*(lparam as *const NMTREEVIEWW) };
                                if (nmtv.action & TVE_EXPAND) != 0 && nmtv.itemNew.lParam != 0 {
                                    let id = TreeNodeId(nmtv.itemNew.lParam as usize);
                                    let lazy_empty = {
                                        let model = shared.model.borrow();
                                        model.expandable.get(&id).copied().unwrap_or(false)
                                            && model
                                                .children
                                                .get(&Some(id))
                                                .is_none_or(|c| c.is_empty())
                                    };
                                    if lazy_empty {
                                        shared.lazy_expanded.set(Some(id));
                                        shared.on_expand.signal::<GlobalRuntime>(id);
                                        if !shared.alive.get() {
                                            return 0;
                                        }
                                        // If the handler did not synchronously populate children,
                                        // SysTreeView32 aborts expansion and will not send
                                        // TVN_ITEMEXPANDEDW; clear lazy_expanded so a later
                                        // expand is not swallowed.
                                        if shared
                                            .model
                                            .borrow()
                                            .children
                                            .get(&Some(id))
                                            .is_none_or(|c| c.is_empty())
                                        {
                                            shared.lazy_expanded.set(None);
                                        }
                                    }
                                }
                            }
                        }
                        TVN_ITEMEXPANDEDW => {
                            if !shared.programmatic.get() {
                                let nmtv = unsafe { &*(lparam as *const NMTREEVIEWW) };
                                if nmtv.itemNew.lParam != 0 {
                                    let id = TreeNodeId(nmtv.itemNew.lParam as usize);
                                    if (nmtv.action & TVE_EXPAND) != 0 {
                                        if shared.lazy_expanded.get() == Some(id) {
                                            shared.lazy_expanded.set(None);
                                        } else {
                                            shared.on_expand.signal::<GlobalRuntime>(id);
                                        }
                                    } else if (nmtv.action & TVE_COLLAPSE) != 0 {
                                        shared.on_collapse.signal::<GlobalRuntime>(id);
                                    }
                                    if !shared.alive.get() {
                                        return 0;
                                    }
                                }
                            }
                        }
                        NM_DBLCLK => {
                            let mut pt = POINT { x: 0, y: 0 };
                            if unsafe { GetCursorPos(&mut pt) } != 0 {
                                unsafe { ScreenToClient(shared.tree_hwnd, &mut pt) };
                                let hitem = unsafe { hit_test_hitem(shared.tree_hwnd, pt.x, pt.y) };
                                if let Some(id) =
                                    unsafe { hitem_to_node_id(shared.tree_hwnd, hitem) }
                                {
                                    shared.on_activate.signal::<GlobalRuntime>(id);
                                    if !shared.alive.get() {
                                        return 0;
                                    }
                                }
                            }
                        }
                        NM_RCLICK => {
                            let mut screen_pt = POINT { x: 0, y: 0 };
                            if unsafe { GetCursorPos(&mut screen_pt) } != 0 {
                                let mut tree_pt = screen_pt;
                                unsafe { ScreenToClient(shared.tree_hwnd, &mut tree_pt) };
                                let hitem = unsafe {
                                    hit_test_hitem(shared.tree_hwnd, tree_pt.x, tree_pt.y)
                                };
                                let hit = unsafe { hitem_to_node_id(shared.tree_hwnd, hitem) };
                                let mut host_pt = screen_pt;
                                unsafe { ScreenToClient(shared.host_hwnd, &mut host_pt) };
                                let dpi = get_dpi_for_window(shared.host_hwnd);
                                let pos =
                                    Point::new(host_pt.x as f64, host_pt.y as f64).to_logical(dpi);
                                shared.on_context_menu.signal::<GlobalRuntime>((hit, pos));
                                return 1;
                            }
                        }
                        TVN_BEGINDRAGW if shared.drag_enabled.get() => {
                            let nmtv = unsafe { &*(lparam as *const NMTREEVIEWW) };
                            if nmtv.itemNew.lParam != 0 {
                                let source = TreeNodeId(nmtv.itemNew.lParam as usize);
                                let allowed = (shared.can_drag.borrow())(source);
                                if allowed {
                                    let dpi = get_dpi_for_window(shared.tree_hwnd);
                                    let fallback_origin =
                                        Point::new(nmtv.ptDrag.x as f64, nmtv.ptDrag.y as f64)
                                            .to_logical(dpi);
                                    {
                                        let mut drag = shared.drag.borrow_mut();
                                        drag.capturing = true;
                                        drag.active = false;
                                        drag.source = Some(source);
                                        drag.origin = drag.press_pos.unwrap_or(fallback_origin);
                                        drag.proposal = None;
                                        drag.accepted = false;
                                    }
                                    unsafe { SetCapture(shared.tree_hwnd) };
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn tree_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    if let Some(shared) = unsafe { retain_shared(data) } {
        if !shared.alive.get() {
            return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        }
        match msg {
            WM_THEMECHANGED | WM_SETTINGCHANGE => {
                let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                if shared.alive.get() {
                    refresh_tree_theme(&shared);
                }
                return res;
            }
            WM_LBUTTONDOWN => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let dpi = get_dpi_for_window(hwnd);
                shared.drag.borrow_mut().press_pos =
                    Some(Point::new(x as f64, y as f64).to_logical(dpi));
            }
            WM_MOUSEMOVE => {
                let capturing = shared.drag.borrow().capturing;
                if capturing {
                    let x = (lparam & 0xFFFF) as i16 as i32;
                    let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    let dpi = get_dpi_for_window(hwnd);
                    let pos = Point::new(x as f64, y as f64).to_logical(dpi);

                    let source = {
                        let mut drag = shared.drag.borrow_mut();
                        if !drag.active {
                            if !exceeded_drag_threshold(drag.origin, pos, TREE_DRAG_THRESHOLD) {
                                return 0;
                            }
                            drag.active = true;
                        }
                        drag.source
                    };

                    if let Some(source) = source {
                        let hitem = unsafe { hit_test_hitem(hwnd, x, y) };
                        let (proposal, target_hitem) = if hitem != 0
                            && let Some(target_id) = unsafe { hitem_to_node_id(hwnd, hitem) }
                        {
                            let drop_pos = unsafe { item_rect(hwnd, hitem) }
                                .map(|rc| {
                                    classify_drop_position(
                                        rc.top as f64,
                                        (rc.bottom - rc.top) as f64,
                                        y as f64,
                                    )
                                })
                                .unwrap_or(DropPosition::Into);
                            (
                                TreeDropProposal::new(source, Some(target_id), drop_pos),
                                Some(hitem),
                            )
                        } else {
                            (
                                TreeDropProposal::new(source, None, DropPosition::Into),
                                None,
                            )
                        };

                        let accepted = (shared.can_drop.borrow())(proposal);

                        unsafe {
                            if accepted {
                                match (target_hitem, proposal.position) {
                                    (Some(h), DropPosition::Into) => {
                                        SendMessageW(hwnd, TVM_SETINSERTMARK, 0, 0);
                                        SendMessageW(
                                            hwnd,
                                            TVM_SELECTITEM,
                                            TVGN_DROPHILITE as WPARAM,
                                            h as LPARAM,
                                        );
                                    }
                                    (Some(h), DropPosition::Before) => {
                                        SendMessageW(
                                            hwnd,
                                            TVM_SELECTITEM,
                                            TVGN_DROPHILITE as WPARAM,
                                            0,
                                        );
                                        SendMessageW(hwnd, TVM_SETINSERTMARK, 0, h as LPARAM);
                                    }
                                    (Some(h), DropPosition::After) => {
                                        SendMessageW(
                                            hwnd,
                                            TVM_SELECTITEM,
                                            TVGN_DROPHILITE as WPARAM,
                                            0,
                                        );
                                        SendMessageW(hwnd, TVM_SETINSERTMARK, 1, h as LPARAM);
                                    }
                                    (None, _) => {
                                        SendMessageW(hwnd, TVM_SETINSERTMARK, 0, 0);
                                        SendMessageW(
                                            hwnd,
                                            TVM_SELECTITEM,
                                            TVGN_DROPHILITE as WPARAM,
                                            0,
                                        );
                                    }
                                }
                                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
                            } else {
                                SendMessageW(hwnd, TVM_SETINSERTMARK, 0, 0);
                                SendMessageW(hwnd, TVM_SELECTITEM, TVGN_DROPHILITE as WPARAM, 0);
                                SetCursor(LoadCursorW(null_mut(), IDC_NO));
                            }
                        }

                        // Spring-load expand timer (800ms) + edge autoscroll timer (50ms)
                        let mut client = MaybeUninit::<RECT>::uninit();
                        let viewport_h = if unsafe { GetClientRect(hwnd, client.as_mut_ptr()) } != 0
                        {
                            let rc = unsafe { client.assume_init() };
                            ((rc.bottom - rc.top) as f64).to_logical(dpi)
                        } else {
                            0.0
                        };
                        let autoscroll_dir =
                            edge_autoscroll_direction(viewport_h, pos.y, TREE_AUTOSCROLL_MARGIN);

                        let spring_candidate = proposal.target.filter(|&tid| {
                            accepted && proposal.position == DropPosition::Into && tid != source
                        });
                        let mut drag = shared.drag.borrow_mut();
                        drag.proposal = Some(proposal);
                        drag.accepted = accepted;

                        if drag.spring_target != spring_candidate {
                            if drag.spring_timer_running {
                                unsafe { KillTimer(hwnd, TIMER_SPRING_LOAD) };
                                drag.spring_timer_running = false;
                            }
                            drag.spring_target = spring_candidate;
                            if let Some(tid) = spring_candidate
                                && let Some(&h) = shared.model.borrow().items.get(&tid)
                            {
                                let mut tv: TVITEMW = unsafe { std::mem::zeroed() };
                                tv.mask = TVIF_STATE;
                                tv.hItem = h;
                                tv.stateMask = TVIS_EXPANDED;
                                let is_expanded = unsafe {
                                    SendMessageW(hwnd, TVM_GETITEMW, 0, &raw mut tv as LPARAM)
                                } != 0
                                    && (tv.state & TVIS_EXPANDED) != 0;
                                let model = shared.model.borrow();
                                let can_expand =
                                    model.expandable.get(&tid).copied().unwrap_or(false)
                                        || model
                                            .children
                                            .get(&Some(tid))
                                            .is_some_and(|c| !c.is_empty());
                                drop(model);
                                if !is_expanded && can_expand {
                                    unsafe {
                                        SetTimer(
                                            hwnd,
                                            TIMER_SPRING_LOAD,
                                            TREE_SPRING_LOAD_DELAY_MS,
                                            None,
                                        );
                                    }
                                    drag.spring_timer_running = true;
                                }
                            }
                        }

                        drag.autoscroll_dir = autoscroll_dir;
                        if autoscroll_dir == 0 {
                            if drag.autoscroll_timer_running {
                                unsafe { KillTimer(hwnd, TIMER_AUTOSCROLL) };
                                drag.autoscroll_timer_running = false;
                            }
                        } else if !drag.autoscroll_timer_running {
                            unsafe {
                                SetTimer(hwnd, TIMER_AUTOSCROLL, TREE_AUTOSCROLL_INTERVAL_MS, None);
                            }
                            drag.autoscroll_timer_running = true;
                        }
                    }
                    return 0;
                }
            }
            WM_TIMER => {
                if wparam == TIMER_SPRING_LOAD {
                    let target = {
                        let mut drag = shared.drag.borrow_mut();
                        if drag.spring_timer_running {
                            unsafe { KillTimer(hwnd, TIMER_SPRING_LOAD) };
                            drag.spring_timer_running = false;
                        }
                        drag.spring_target.and_then(|tid| {
                            shared
                                .model
                                .borrow()
                                .items
                                .get(&tid)
                                .copied()
                                .map(|h| (tid, h))
                        })
                    };
                    if let Some((tid, h)) = target {
                        // TVM_EXPAND does not send TVN_ITEMEXPANDINGW/TVN_ITEMEXPANDEDW
                        // once TVIS_EXPANDEDONCE is set; check before expanding so we
                        // still emit TreeViewEvent::Expand on repeat spring-loads.
                        let mut tv: TVITEMW = unsafe { std::mem::zeroed() };
                        tv.mask = TVIF_STATE;
                        tv.hItem = h;
                        tv.stateMask = TVIS_EXPANDED | TVIS_EXPANDEDONCE;
                        let (was_expanded, had_expanded_once) = if unsafe {
                            SendMessageW(hwnd, TVM_GETITEMW, 0, &raw mut tv as LPARAM)
                        } != 0
                        {
                            (
                                (tv.state & TVIS_EXPANDED) != 0,
                                (tv.state & TVIS_EXPANDEDONCE) != 0,
                            )
                        } else {
                            (false, false)
                        };
                        let res = unsafe {
                            SendMessageW(hwnd, TVM_EXPAND, TVE_EXPAND as WPARAM, h as LPARAM)
                        };
                        if !shared.alive.get() {
                            return 0;
                        }
                        if !was_expanded && had_expanded_once && res != 0 {
                            shared.on_expand.signal::<GlobalRuntime>(tid);
                        }
                    }
                    return 0;
                } else if wparam == TIMER_AUTOSCROLL {
                    let dir = shared.drag.borrow().autoscroll_dir;
                    if dir < 0 {
                        unsafe { SendMessageW(hwnd, WM_VSCROLL, SB_LINEUP as WPARAM, 0) };
                    } else if dir > 0 {
                        unsafe { SendMessageW(hwnd, WM_VSCROLL, SB_LINEDOWN as WPARAM, 0) };
                    }
                    return 0;
                }
            }
            WM_SETCURSOR => {
                let (capturing, active, accepted) = {
                    let drag = shared.drag.borrow();
                    (drag.capturing, drag.active, drag.accepted)
                };
                if capturing && active {
                    unsafe {
                        SetCursor(LoadCursorW(
                            null_mut(),
                            if accepted { IDC_ARROW } else { IDC_NO },
                        ));
                    }
                    return 1;
                }
            }
            WM_LBUTTONUP => {
                let finished = {
                    let mut drag = shared.drag.borrow_mut();
                    if drag.capturing {
                        let res = if drag.active && drag.accepted {
                            drag.proposal
                        } else {
                            None
                        };
                        clear_drag_visuals_and_timers(hwnd, &mut drag);
                        drag.capturing = false;
                        drag.active = false;
                        drag.source = None;
                        drag.press_pos = None;
                        Some(res)
                    } else {
                        drag.press_pos = None;
                        None
                    }
                };
                if let Some(proposal) = finished {
                    unsafe { ReleaseCapture() };
                    if let Some(proposal) = proposal {
                        shared.on_drop.signal::<GlobalRuntime>(proposal);
                    }
                    return 0;
                }
            }
            WM_RBUTTONDOWN => {
                if shared.drag.borrow().capturing {
                    cancel_drag(&shared, true);
                    return 0;
                }
            }
            WM_CAPTURECHANGED => {
                if shared.drag.borrow().capturing {
                    cancel_drag(&shared, false);
                }
            }
            WM_GETDLGCODE => {
                // Keep Enter (activate) and Escape (drag cancel) from being
                // intercepted by IsDialogMessageW in the runtime message loop.
                let vk = wparam as u16;
                if vk == VK_RETURN || (vk == VK_ESCAPE && shared.drag.borrow().capturing) {
                    return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
                        | DLGC_WANTMESSAGE as LRESULT;
                }
            }
            WM_SETFONT => {
                // refresh_font sends WM_SETFONT to children on WM_DPICHANGED
                // (covering Per-Monitor V1 where WM_DPICHANGED_AFTERPARENT is not sent).
                let dpi = get_dpi_for_window(hwnd);
                let cx = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16);
                let cy = unsafe { GetSystemMetricsForDpi(SM_CYSMICON, dpi) }.max(16);
                let needs_rebuild = {
                    let model = shared.model.borrow();
                    !model.icons.is_empty() && model.image_list_size != (cx, cy)
                };
                if needs_rebuild {
                    let _ = rebuild_image_list(&shared);
                }
            }
            WM_KEYDOWN => {
                if wparam as u16 == VK_ESCAPE && shared.drag.borrow().capturing {
                    cancel_drag(&shared, true);
                    return 0;
                }
                let ev = key_event_from_msg(wparam, lparam, true);
                shared.on_key_down.signal::<GlobalRuntime>(ev);
                if !shared.alive.get() {
                    return 0;
                }
                if wparam as u16 == VK_RETURN && !ev.is_repeat {
                    let hitem = unsafe {
                        SendMessageW(hwnd, TVM_GETNEXTITEM_CARET, TVGN_CARET as WPARAM, 0)
                            as HTREEITEM
                    };
                    if let Some(id) = unsafe { hitem_to_node_id(hwnd, hitem) } {
                        shared.on_activate.signal::<GlobalRuntime>(id);
                        if !shared.alive.get() {
                            return 0;
                        }
                    }
                }
            }
            WM_CONTEXTMENU => {
                // Handle keyboard-triggered context menu (lparam == -1).
                if lparam == -1 {
                    let hitem = unsafe {
                        SendMessageW(hwnd, TVM_GETNEXTITEM_CARET, TVGN_CARET as WPARAM, 0)
                            as HTREEITEM
                    };
                    let hit = unsafe { hitem_to_node_id(hwnd, hitem) };
                    let dpi = get_dpi_for_window(shared.host_hwnd);
                    let pos = if hitem != 0
                        && let Some(rc) = unsafe { item_rect(hwnd, hitem) }
                    {
                        let mut pt = POINT {
                            x: rc.left,
                            y: rc.bottom,
                        };
                        unsafe {
                            MapWindowPoints(hwnd, shared.host_hwnd, &mut pt, 1);
                        }
                        Point::new(pt.x as f64, pt.y as f64).to_logical(dpi)
                    } else {
                        Point::zero()
                    };
                    shared.on_context_menu.signal::<GlobalRuntime>((hit, pos));
                    return 0;
                }
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

const TVM_GETNEXTITEM_CARET: u32 = windows_sys::Win32::UI::Controls::TVM_GETNEXTITEM;

#[derive(Debug)]
pub struct TreeView {
    host: Widget,
    tree: Widget,
    shared: Rc<TreeViewShared>,
}

#[inherit_methods(from = "self.host")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let host = Widget::new(
            window_class_name(),
            WS_CHILDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
            WS_EX_CONTROLPARENT,
            parent.as_container().as_win32(),
        )?;
        let tree = Widget::new(
            WC_TREEVIEWW,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | TVS_HASBUTTONS
                | TVS_HASLINES
                | TVS_LINESATROOT
                | TVS_SHOWSELALWAYS
                | TVS_FULLROWSELECT,
            WS_EX_CLIENTEDGE,
            host.as_widget().as_win32(),
        )?;
        let tree_hwnd = tree.as_widget().as_win32();
        let host_hwnd = host.as_widget().as_win32();
        apply_initial_tree_theme(tree_hwnd);

        let shared = Rc::new(TreeViewShared {
            host_hwnd,
            tree_hwnd,
            alive: Cell::new(true),
            programmatic: Cell::new(false),
            applying_theme: Cell::new(false),
            drag_enabled: Cell::new(false),
            lazy_expanded: Cell::new(None),
            model: RefCell::new(TreeModel::new()),
            drag: RefCell::new(DragSession::default()),
            can_drag: RefCell::new(Box::new(|_| true)),
            can_drop: RefCell::new(Box::new(|p| p.target != Some(p.source))),
            on_select: Callback::new(),
            on_expand: Callback::new(),
            on_collapse: Callback::new(),
            on_activate: Callback::new(),
            on_context_menu: Callback::new(),
            on_drop: Callback::new(),
            on_key_down: Callback::new(),
        });

        let ptr = Rc::as_ptr(&shared) as usize;
        syscall!(
            BOOL,
            SetWindowSubclass(host_hwnd, Some(host_wnd_proc), SUBCLASS_ID, ptr)
        )?;
        if let Err(err) = syscall!(
            BOOL,
            SetWindowSubclass(tree_hwnd, Some(tree_wnd_proc), SUBCLASS_ID, ptr)
        ) {
            unsafe {
                RemoveWindowSubclass(host_hwnd, Some(host_wnd_proc), SUBCLASS_ID);
            }
            return Err(err);
        }

        Ok(Self { host, tree, shared })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool> {
        self.tree.is_enabled()
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.host.set_enabled(v)?;
        self.tree.set_enabled(v)
    }

    pub fn measure(&self) -> Result<Measurement> {
        Ok(Measurement::new(Size::new(160.0, 120.0), Size::zero()))
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.host.set_size(v)?;
        self.tree.set_size(v)
    }

    pub fn tooltip(&self) -> Result<String> {
        self.tree.tooltip()
    }

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.tree.set_tooltip(s)
    }

    pub fn focus(&mut self) -> Result<()> {
        unsafe { SetFocus(self.shared.tree_hwnd) };
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(std::ptr::eq(unsafe { GetFocus() }, self.shared.tree_hwnd))
    }

    pub fn insert_node(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        text: impl AsRef<str>,
        expandable: bool,
    ) -> Result<TreeNodeId> {
        let (id, h_parent, h_insert_after, clamped_idx) = {
            let mut model = self.shared.model.borrow_mut();
            let h_parent = match parent {
                Some(pid) => *model.items.get(&pid).ok_or_else(invalid_param)?,
                None => windows_sys::Win32::UI::Controls::TVI_ROOT,
            };
            let siblings = model.children.entry(parent).or_default();
            let clamped_idx = index.min(siblings.len());
            let h_insert_after = if clamped_idx == 0 {
                TVI_FIRST
            } else {
                let prev_id = siblings[clamped_idx - 1];
                *model.items.get(&prev_id).ok_or_else(invalid_param)?
            };
            let id = TreeNodeId(model.next_id);
            model.next_id = model.next_id.checked_add(1).ok_or_else(invalid_param)?;
            (id, h_parent, h_insert_after, clamped_idx)
        };

        let hitem = with_u16c(text.as_ref(), |u16s| {
            let mut item: TVITEMW = unsafe { std::mem::zeroed() };
            // Always set I_IMAGENONE so attaching an HIMAGELIST later never causes
            // existing iconless nodes to inherit icon index 0.
            item.mask = TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN | TVIF_IMAGE | TVIF_SELECTEDIMAGE;
            item.iImage = I_IMAGENONE;
            item.iSelectedImage = I_IMAGENONE;
            item.pszText = u16s.as_ptr().cast_mut();
            item.cChildren = if expandable { 1 } else { 0 };
            item.lParam = id.0 as LPARAM;

            let insert = TVINSERTSTRUCTW {
                hParent: h_parent,
                hInsertAfter: h_insert_after,
                Anonymous: TVINSERTSTRUCTW_0 { item },
            };
            self.shared.programmatic.set(true);
            let hitem = unsafe {
                SendMessageW(
                    self.shared.tree_hwnd,
                    TVM_INSERTITEMW,
                    0,
                    &raw const insert as LPARAM,
                ) as HTREEITEM
            };
            self.shared.programmatic.set(false);
            if hitem == 0 {
                Err(Error::from_thread())
            } else {
                Ok(hitem)
            }
        })?;

        {
            let mut model = self.shared.model.borrow_mut();
            model.items.insert(id, hitem);
            model.parents.insert(id, parent);
            model.expandable.insert(id, expandable);
            model
                .children
                .entry(parent)
                .or_default()
                .insert(clamped_idx, id);
            // Ensure parent shows expand button now that it has a child.
            if let Some(pid) = parent
                && let Some(&parent_hitem) = model.items.get(&pid)
            {
                let mut tv: TVITEMW = unsafe { std::mem::zeroed() };
                tv.mask = TVIF_CHILDREN;
                tv.hItem = parent_hitem;
                tv.cChildren = 1;
                unsafe {
                    SendMessageW(
                        self.shared.tree_hwnd,
                        TVM_SETITEMW,
                        0,
                        &raw mut tv as LPARAM,
                    );
                }
            }
        }
        Ok(id)
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        let (hitem, parent_info, should_cancel_drag) = {
            let mut model = self.shared.model.borrow_mut();
            let parent = model.parents.get(&id).copied().flatten();
            let hitem = model
                .remove_subtree_metadata(id)
                .ok_or_else(invalid_param)?;
            let parent_info = parent.and_then(|pid| {
                let ph = *model.items.get(&pid)?;
                let has_children = model
                    .children
                    .get(&Some(pid))
                    .is_some_and(|c| !c.is_empty());
                let exp = model.expandable.get(&pid).copied().unwrap_or(false);
                Some((ph, has_children || exp))
            });
            let drag = self.shared.drag.borrow();
            let cancel = drag.capturing
                && (drag.source.is_some_and(|s| !model.items.contains_key(&s))
                    || drag
                        .spring_target
                        .is_some_and(|t| !model.items.contains_key(&t))
                    || drag
                        .proposal
                        .and_then(|p| p.target)
                        .is_some_and(|t| !model.items.contains_key(&t)));
            (hitem, parent_info, cancel)
        };
        if let Some(lazy_id) = self.shared.lazy_expanded.get()
            && !self.shared.model.borrow().items.contains_key(&lazy_id)
        {
            self.shared.lazy_expanded.set(None);
        }
        if should_cancel_drag {
            cancel_drag(&self.shared, true);
        }
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(self.shared.tree_hwnd, TVM_DELETEITEM, 0, hitem as LPARAM);
        }
        if let Some((parent_hitem, show_btn)) = parent_info {
            let mut tv: TVITEMW = unsafe { std::mem::zeroed() };
            tv.mask = TVIF_CHILDREN;
            tv.hItem = parent_hitem;
            tv.cChildren = if show_btn { 1 } else { 0 };
            unsafe {
                SendMessageW(
                    self.shared.tree_hwnd,
                    TVM_SETITEMW,
                    0,
                    &raw mut tv as LPARAM,
                );
            }
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        self.shared.lazy_expanded.set(None);
        cancel_drag(&self.shared, true);
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_DELETEITEM,
                0,
                windows_sys::Win32::UI::Controls::TVI_ROOT as LPARAM,
            );
        }
        self.shared.programmatic.set(false);
        let mut model = self.shared.model.borrow_mut();
        model.items.clear();
        model.parents.clear();
        model.children.clear();
        model.expandable.clear();
        model.icons.clear();
        model.icon_cache.clear();
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_SETIMAGELIST,
                TVSIL_NORMAL as WPARAM,
                0,
            );
        }
        model.image_list = None;
        model.image_list_size = (0, 0);
        Ok(())
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        let mut buf = vec![0u16; 256];
        loop {
            let mut item: TVITEMW = unsafe { std::mem::zeroed() };
            item.mask = TVIF_TEXT;
            item.hItem = hitem;
            item.pszText = buf.as_mut_ptr();
            item.cchTextMax = buf.len() as i32;
            if unsafe {
                SendMessageW(
                    self.shared.tree_hwnd,
                    TVM_GETITEMW,
                    0,
                    &raw mut item as LPARAM,
                )
            } == 0
            {
                return Err(Error::from_thread());
            }
            let s = unsafe { U16CStr::from_ptr_str(buf.as_ptr()) };
            if s.len() + 1 < buf.len() || buf.len() >= 65536 {
                return Ok(s.to_string_lossy());
            }
            buf.resize(buf.len() * 2, 0);
        }
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        with_u16c(text.as_ref(), |u16s| {
            let mut item: TVITEMW = unsafe { std::mem::zeroed() };
            item.mask = TVIF_TEXT;
            item.hItem = hitem;
            item.pszText = u16s.as_ptr().cast_mut();
            if unsafe {
                SendMessageW(
                    self.shared.tree_hwnd,
                    TVM_SETITEMW,
                    0,
                    &raw mut item as LPARAM,
                )
            } == 0
            {
                Err(Error::from_thread())
            } else {
                Ok(())
            }
        })
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let dpi = get_dpi_for_window(self.shared.tree_hwnd);
        let cx = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16);
        let cy = unsafe { GetSystemMetricsForDpi(SM_CYSMICON, dpi) }.max(16);
        let needs_full_rebuild = {
            let mut model = self.shared.model.borrow_mut();
            let hitem = *model.items.get(&id).ok_or_else(invalid_param)?;
            match icon {
                Some(img) => {
                    if model.image_list.is_some() && model.image_list_size != (cx, cy) {
                        model.icons.insert(id, img.clone());
                        true
                    } else {
                        let idx = ensure_icon_index(self.shared.tree_hwnd, &mut model, img)?;
                        model.icons.insert(id, img.clone());
                        set_hitem_icon(self.shared.tree_hwnd, hitem, idx);
                        false
                    }
                }
                None => {
                    model.icons.remove(&id);
                    set_hitem_icon(self.shared.tree_hwnd, hitem, I_IMAGENONE);
                    if model.icons.is_empty() {
                        unsafe {
                            SendMessageW(
                                self.shared.tree_hwnd,
                                TVM_SETIMAGELIST,
                                TVSIL_NORMAL as WPARAM,
                                0,
                            );
                        }
                        model.image_list = None;
                        model.image_list_size = (0, 0);
                        model.icon_cache.clear();
                    }
                    false
                }
            }
        };
        if needs_full_rebuild {
            rebuild_image_list(&self.shared)?;
        }
        Ok(())
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        if self.shared.lazy_expanded.get() == Some(id) {
            self.shared.lazy_expanded.set(None);
        }
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_EXPAND,
                TVE_EXPAND as WPARAM,
                hitem as LPARAM,
            );
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        if self.shared.lazy_expanded.get() == Some(id) {
            self.shared.lazy_expanded.set(None);
        }
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_EXPAND,
                TVE_COLLAPSE as WPARAM,
                hitem as LPARAM,
            );
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        let mut item: TVITEMW = unsafe { std::mem::zeroed() };
        item.mask = TVIF_STATE;
        item.hItem = hitem;
        item.stateMask = TVIS_EXPANDED;
        if unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_GETITEMW,
                0,
                &raw mut item as LPARAM,
            )
        } == 0
        {
            return Err(Error::from_thread());
        }
        Ok((item.state & TVIS_EXPANDED) != 0)
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        let hitem = unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_GETNEXTITEM_CARET,
                TVGN_CARET as WPARAM,
                0,
            ) as HTREEITEM
        };
        Ok(unsafe { hitem_to_node_id(self.shared.tree_hwnd, hitem) })
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        let hitem = match id {
            Some(nid) => *self
                .shared
                .model
                .borrow()
                .items
                .get(&nid)
                .ok_or_else(invalid_param)?,
            None => 0,
        };
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_SELECTITEM,
                TVGN_CARET as WPARAM,
                hitem as LPARAM,
            );
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        let hitem = *self
            .shared
            .model
            .borrow()
            .items
            .get(&id)
            .ok_or_else(invalid_param)?;
        self.shared.programmatic.set(true);
        unsafe {
            SendMessageW(self.shared.tree_hwnd, TVM_ENSUREVISIBLE, 0, hitem as LPARAM);
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return Ok(None);
        }
        let (x, y) = self.host.point_l2d(pos);
        let mut pt = POINT { x, y };
        unsafe {
            MapWindowPoints(self.shared.host_hwnd, self.shared.tree_hwnd, &mut pt, 1);
        }
        let hitem = unsafe { hit_test_hitem(self.shared.tree_hwnd, pt.x, pt.y) };
        Ok(unsafe { hitem_to_node_id(self.shared.tree_hwnd, hitem) })
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(self.shared.drag_enabled.get())
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        self.shared.drag_enabled.set(enabled);
        if !enabled {
            cancel_drag(&self.shared, true);
        }
        Ok(())
    }

    pub fn set_can_drag(&mut self, f: impl Fn(TreeNodeId) -> bool + 'static) {
        *self.shared.can_drag.borrow_mut() = Box::new(f);
    }

    pub fn set_can_drop(&mut self, f: impl Fn(TreeDropProposal) -> bool + 'static) {
        *self.shared.can_drop.borrow_mut() = Box::new(f);
    }

    pub async fn wait_select(&self) -> Option<TreeNodeId> {
        self.shared.on_select.wait().await
    }

    pub async fn wait_expand(&self) -> TreeNodeId {
        self.shared.on_expand.wait().await
    }

    pub async fn wait_collapse(&self) -> TreeNodeId {
        self.shared.on_collapse.wait().await
    }

    pub async fn wait_activate(&self) -> TreeNodeId {
        self.shared.on_activate.wait().await
    }

    pub async fn wait_context_menu(&self) -> (Option<TreeNodeId>, Point) {
        self.shared.on_context_menu.wait().await
    }

    pub async fn wait_drop(&self) -> TreeDropProposal {
        self.shared.on_drop.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.shared.on_key_down.wait().await
    }
}

impl Drop for TreeView {
    fn drop(&mut self) {
        cancel_drag(&self.shared, true);
        unsafe {
            SendMessageW(
                self.shared.tree_hwnd,
                TVM_SETIMAGELIST,
                TVSIL_NORMAL as WPARAM,
                0,
            );
            RemoveWindowSubclass(self.shared.tree_hwnd, Some(tree_wnd_proc), SUBCLASS_ID);
            RemoveWindowSubclass(
                self.host.as_widget().as_win32(),
                Some(host_wnd_proc),
                SUBCLASS_ID,
            );
        }
        self.shared.alive.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, Window};

    #[test]
    fn theme_and_setting_change_do_not_recurse() {
        let app = App::new().expect("win32 app");
        app.block_on(async {
            let window = Window::new().expect("window");
            let tree = TreeView::new(&window).expect("tree view");

            unsafe {
                SendMessageW(tree.shared.tree_hwnd, WM_THEMECHANGED, 0, 0);
                SendMessageW(tree.shared.tree_hwnd, WM_SETTINGCHANGE, 0, 0);
                SendMessageW(tree.shared.host_hwnd, WM_THEMECHANGED, 0, 0);
                SendMessageW(tree.shared.host_hwnd, WM_SETTINGCHANGE, 0, 0);
                winio_ui_windows_common::children_refresh_dark_mode(
                    window.as_container().as_win32(),
                    0,
                );
            }
            assert!(!tree.shared.applying_theme.get());
        });
    }
}

winio_handle::impl_as_widget!(TreeView, host);
