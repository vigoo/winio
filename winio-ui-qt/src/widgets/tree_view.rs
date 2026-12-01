use std::{cell::RefCell, fmt, rc::Rc};

use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    DropPosition, KeyEvent, Measurement, Modifiers, Point, Size, TreeDropProposal, TreeNodeId,
};

use crate::{
    Error, GlobalRuntime, Image, Result,
    common::QString,
    platform::key_code,
    widgets::{Widget, impl_static_cast},
};

type CanDragFn = Box<dyn Fn(TreeNodeId) -> bool>;
type CanDropFn = Box<dyn Fn(TreeDropProposal) -> bool>;

struct TreeViewShared {
    on_select: Callback<Option<TreeNodeId>>,
    on_expand: Callback<TreeNodeId>,
    on_collapse: Callback<TreeNodeId>,
    on_activate: Callback<TreeNodeId>,
    on_context_menu: Callback<(Option<TreeNodeId>, Point)>,
    on_drop: Callback<TreeDropProposal>,
    on_key_down: Callback<KeyEvent>,
    can_drag: RefCell<CanDragFn>,
    can_drop: RefCell<CanDropFn>,
}

impl fmt::Debug for TreeViewShared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TreeViewShared").finish_non_exhaustive()
    }
}

fn decode_drop_position(code: u8) -> DropPosition {
    match code {
        1 => DropPosition::Before,
        2 => DropPosition::After,
        _ => DropPosition::Into,
    }
}

fn decode_modifiers(bits: u8) -> Modifiers {
    let mut m = Modifiers::empty();
    if bits & 1 != 0 {
        m |= Modifiers::SHIFT;
    }
    if bits & 2 != 0 {
        m |= Modifiers::CONTROL;
    }
    if bits & 4 != 0 {
        m |= Modifiers::ALT;
    }
    if bits & 8 != 0 {
        m |= Modifiers::META;
    }
    m
}

#[derive(Debug)]
pub struct TreeView {
    shared: Rc<TreeViewShared>,
    next_id: usize,
    widget: Widget<ffi::WinioTreeView>,
}

#[inherit_methods(from = "self.widget")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let mut widget = unsafe { ffi::new_tree_view(parent.as_container().as_qt()) }?;
        let shared = Rc::new(TreeViewShared {
            on_select: Callback::new(),
            on_expand: Callback::new(),
            on_collapse: Callback::new(),
            on_activate: Callback::new(),
            on_context_menu: Callback::new(),
            on_drop: Callback::new(),
            on_key_down: Callback::new(),
            can_drag: RefCell::new(Box::new(|_| true)),
            can_drop: RefCell::new(Box::new(|p| p.target != Some(p.source))),
        });
        unsafe {
            ffi::tree_view_set_callbacks(
                widget.pin_mut(),
                Rc::as_ptr(&shared).cast(),
                Self::on_select,
                Self::on_expand,
                Self::on_collapse,
                Self::on_activate,
                Self::on_context_menu,
                Self::on_drop,
                Self::on_key_down,
                Self::can_drag_cb,
                Self::can_drop_cb,
            )?;
        }
        let mut widget = Widget::new(widget)?;
        widget.set_visible(true)?;
        Ok(Self {
            shared,
            next_id: 1,
            widget,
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

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn insert_node(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        text: impl AsRef<str>,
        expandable: bool,
    ) -> Result<TreeNodeId> {
        let id = self.next_id;
        let qtext: QString = text.as_ref().try_into()?;
        let index_i32 = index.min(i32::MAX as usize) as i32;
        let ok = ffi::tree_view_insert_node(
            self.widget.pin_mut(),
            parent.is_some(),
            parent.map_or(0, |p| p.0 as u64),
            index_i32,
            id as u64,
            &qtext,
            expandable,
        )?;
        if !ok {
            return Err(Error::Index(parent.map_or(0, |p| p.0)));
        }
        self.next_id = self.next_id.checked_add(1).ok_or(Error::Index(id))?;
        Ok(TreeNodeId(id))
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        if !ffi::tree_view_remove_node(self.widget.pin_mut(), id.0 as u64)? {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        ffi::tree_view_clear(self.widget.pin_mut())?;
        Ok(())
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        let mut out: QString = "".try_into()?;
        if !ffi::tree_view_node_text(self.widget.as_ref(), id.0 as u64, &mut out)? {
            return Err(Error::Index(id.0));
        }
        Ok(out.try_into()?)
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        let qtext: QString = text.as_ref().try_into()?;
        if !ffi::tree_view_set_node_text(self.widget.pin_mut(), id.0 as u64, &qtext)? {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let ok = match icon {
            Some(img) => {
                ffi::tree_view_set_node_icon(self.widget.pin_mut(), id.0 as u64, img.as_qimage())?
            }
            None => ffi::tree_view_clear_node_icon(self.widget.pin_mut(), id.0 as u64)?,
        };
        if !ok {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        if !ffi::tree_view_set_expanded(self.widget.pin_mut(), id.0 as u64, true)? {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        if !ffi::tree_view_set_expanded(self.widget.pin_mut(), id.0 as u64, false)? {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        let mut expanded = false;
        if !ffi::tree_view_is_expanded(self.widget.as_ref(), id.0 as u64, &mut expanded)? {
            return Err(Error::Index(id.0));
        }
        Ok(expanded)
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        let mut id = 0u64;
        if ffi::tree_view_selected(self.widget.as_ref(), &mut id)? {
            Ok(Some(TreeNodeId(id as usize)))
        } else {
            Ok(None)
        }
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        let ok = ffi::tree_view_select(
            self.widget.pin_mut(),
            id.is_some(),
            id.map_or(0, |n| n.0 as u64),
        )?;
        if !ok {
            return Err(Error::Index(id.map_or(0, |n| n.0)));
        }
        Ok(())
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        if !ffi::tree_view_scroll_to(self.widget.pin_mut(), id.0 as u64)? {
            return Err(Error::Index(id.0));
        }
        Ok(())
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return Ok(None);
        }
        let mut id = 0u64;
        if ffi::tree_view_hit_test(
            self.widget.as_ref(),
            pos.x.round() as i32,
            pos.y.round() as i32,
            &mut id,
        )? {
            Ok(Some(TreeNodeId(id as usize)))
        } else {
            Ok(None)
        }
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(ffi::tree_view_is_drag_enabled(self.widget.as_ref())?)
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        ffi::tree_view_set_drag_enabled(self.widget.pin_mut(), enabled)?;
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

    /// Temporarily retain an `Rc<TreeViewShared>` from the raw callback pointer
    /// so `TreeViewShared` remains valid across synchronous runtime polls even
    /// if a handler drops `TreeView`.
    unsafe fn retain_shared(data: *const u8) -> Option<Rc<TreeViewShared>> {
        if data.is_null() {
            return None;
        }
        let ptr = data.cast::<TreeViewShared>();
        unsafe {
            Rc::increment_strong_count(ptr);
            Some(Rc::from_raw(ptr))
        }
    }

    fn on_select(data: *const u8, has_id: bool, id: u64) {
        if let Some(shared) = unsafe { Self::retain_shared(data) } {
            let sel = if has_id && id != 0 {
                Some(TreeNodeId(id as usize))
            } else {
                None
            };
            shared.on_select.signal::<GlobalRuntime>(sel);
        }
    }

    fn on_expand(data: *const u8, id: u64) {
        if let Some(shared) = unsafe { Self::retain_shared(data) }
            && id != 0
        {
            shared
                .on_expand
                .signal::<GlobalRuntime>(TreeNodeId(id as usize));
        }
    }

    fn on_collapse(data: *const u8, id: u64) {
        if let Some(shared) = unsafe { Self::retain_shared(data) }
            && id != 0
        {
            shared
                .on_collapse
                .signal::<GlobalRuntime>(TreeNodeId(id as usize));
        }
    }

    fn on_activate(data: *const u8, id: u64) {
        if let Some(shared) = unsafe { Self::retain_shared(data) }
            && id != 0
        {
            shared
                .on_activate
                .signal::<GlobalRuntime>(TreeNodeId(id as usize));
        }
    }

    fn on_context_menu(data: *const u8, has_id: bool, id: u64, x: f64, y: f64) {
        if let Some(shared) = unsafe { Self::retain_shared(data) } {
            let node = if has_id && id != 0 {
                Some(TreeNodeId(id as usize))
            } else {
                None
            };
            shared
                .on_context_menu
                .signal::<GlobalRuntime>((node, Point::new(x, y)));
        }
    }

    fn on_drop(data: *const u8, source: u64, has_target: bool, target: u64, position: u8) {
        if let Some(shared) = unsafe { Self::retain_shared(data) }
            && source != 0
        {
            let proposal = TreeDropProposal::new(
                TreeNodeId(source as usize),
                if has_target && target != 0 {
                    Some(TreeNodeId(target as usize))
                } else {
                    None
                },
                decode_drop_position(position),
            );
            shared.on_drop.signal::<GlobalRuntime>(proposal);
        }
    }

    fn on_key_down(data: *const u8, key: i32, mods: u8, is_repeat: bool) {
        if let Some(shared) = unsafe { Self::retain_shared(data) } {
            let ev = KeyEvent::new(key_code(key), decode_modifiers(mods), is_repeat);
            shared.on_key_down.signal::<GlobalRuntime>(ev);
        }
    }

    fn can_drag_cb(data: *const u8, source: u64) -> bool {
        let Some(shared) = (unsafe { Self::retain_shared(data) }) else {
            return false;
        };
        if source == 0 {
            return false;
        }
        (shared.can_drag.borrow())(TreeNodeId(source as usize))
    }

    fn can_drop_cb(
        data: *const u8,
        source: u64,
        has_target: bool,
        target: u64,
        position: u8,
    ) -> bool {
        let Some(shared) = (unsafe { Self::retain_shared(data) }) else {
            return false;
        };
        if source == 0 {
            return false;
        }
        let proposal = TreeDropProposal::new(
            TreeNodeId(source as usize),
            if has_target && target != 0 {
                Some(TreeNodeId(target as usize))
            } else {
                None
            },
            decode_drop_position(position),
        );
        (shared.can_drop.borrow())(proposal)
    }
}

impl Drop for TreeView {
    fn drop(&mut self) {
        if self.widget.is_alive() {
            let _ = ffi::tree_view_disconnect(self.widget.pin_mut());
        }
    }
}

winio_handle::impl_as_widget!(TreeView, widget);

impl_static_cast!(ffi::WinioTreeView, ffi::QWidget);

#[cxx::bridge]
mod ffi {
    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/widgets/tree_view.hpp");

        type QWidget = crate::widgets::QWidget;
        type QImage = crate::platform::QImage;
        type QString = crate::common::QString;
        type WinioTreeView;

        unsafe fn new_tree_view(parent: *mut QWidget) -> Result<UniquePtr<WinioTreeView>>;

        #[allow(clippy::too_many_arguments)]
        unsafe fn tree_view_set_callbacks(
            tree: Pin<&mut WinioTreeView>,
            data: *const u8,
            on_select: unsafe fn(*const u8, bool, u64),
            on_expand: unsafe fn(*const u8, u64),
            on_collapse: unsafe fn(*const u8, u64),
            on_activate: unsafe fn(*const u8, u64),
            on_context_menu: unsafe fn(*const u8, bool, u64, f64, f64),
            on_drop: unsafe fn(*const u8, u64, bool, u64, u8),
            on_key_down: unsafe fn(*const u8, i32, u8, bool),
            can_drag: unsafe fn(*const u8, u64) -> bool,
            can_drop: unsafe fn(*const u8, u64, bool, u64, u8) -> bool,
        ) -> Result<()>;

        fn tree_view_disconnect(tree: Pin<&mut WinioTreeView>) -> Result<()>;

        fn tree_view_insert_node(
            tree: Pin<&mut WinioTreeView>,
            has_parent: bool,
            parent_id: u64,
            index: i32,
            id: u64,
            text: &QString,
            expandable: bool,
        ) -> Result<bool>;
        fn tree_view_remove_node(tree: Pin<&mut WinioTreeView>, id: u64) -> Result<bool>;
        fn tree_view_clear(tree: Pin<&mut WinioTreeView>) -> Result<()>;
        fn tree_view_node_text(tree: &WinioTreeView, id: u64, out: &mut QString) -> Result<bool>;
        fn tree_view_set_node_text(
            tree: Pin<&mut WinioTreeView>,
            id: u64,
            text: &QString,
        ) -> Result<bool>;
        fn tree_view_set_node_icon(
            tree: Pin<&mut WinioTreeView>,
            id: u64,
            image: &QImage,
        ) -> Result<bool>;
        fn tree_view_clear_node_icon(tree: Pin<&mut WinioTreeView>, id: u64) -> Result<bool>;
        fn tree_view_set_expanded(
            tree: Pin<&mut WinioTreeView>,
            id: u64,
            expanded: bool,
        ) -> Result<bool>;
        fn tree_view_is_expanded(tree: &WinioTreeView, id: u64, out: &mut bool) -> Result<bool>;
        fn tree_view_selected(tree: &WinioTreeView, out: &mut u64) -> Result<bool>;
        fn tree_view_select(tree: Pin<&mut WinioTreeView>, has_id: bool, id: u64) -> Result<bool>;
        fn tree_view_scroll_to(tree: Pin<&mut WinioTreeView>, id: u64) -> Result<bool>;
        fn tree_view_hit_test(tree: &WinioTreeView, x: i32, y: i32, out: &mut u64) -> Result<bool>;
        fn tree_view_is_drag_enabled(tree: &WinioTreeView) -> Result<bool>;
        fn tree_view_set_drag_enabled(tree: Pin<&mut WinioTreeView>, enabled: bool) -> Result<()>;
    }
}
