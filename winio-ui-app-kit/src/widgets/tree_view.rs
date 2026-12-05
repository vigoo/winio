use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSControlTextEditingDelegate, NSDragOperation, NSDraggingInfo,
    NSEvent, NSFont, NSImage, NSImageView, NSMenu, NSOutlineView, NSOutlineViewDataSource,
    NSOutlineViewDelegate, NSOutlineViewDropOnItemIndex, NSPasteboardItem, NSPasteboardWriting,
    NSScrollView, NSTableCellView, NSTableColumn, NSTableViewColumnAutoresizingStyle, NSTextField,
    NSView,
};
use objc2_foundation::{
    NSArray, NSIndexSet, NSInteger, NSNotification, NSNumber, NSObject, NSObjectProtocol, NSRect,
    NSString, ns_string,
};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    DropPosition, KeyCode, KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId,
};

use crate::{
    Error, GlobalRuntime, Image, Result, Widget, catch, from_cgpoint, from_cgsize, from_nsstring,
    platform::{key_code, modifiers_from_ns},
    to_cgpoint, transform_cgpoint, transform_point,
};

type CanDragFn = Box<dyn Fn(TreeNodeId) -> bool>;
type CanDropFn = Box<dyn Fn(TreeDropProposal) -> bool>;

fn tree_node_uti() -> &'static NSString {
    ns_string!("rs.compio.winio.tree-node")
}

struct TreeNode {
    token: Retained<NSNumber>,
    parent: Option<TreeNodeId>,
    children: Vec<TreeNodeId>,
    text: String,
    icon: Option<Retained<NSImage>>,
    expandable: bool,
}

struct TreeModel {
    next_id: usize,
    nodes: HashMap<TreeNodeId, TreeNode>,
    roots: Vec<TreeNodeId>,
}

impl TreeModel {
    fn new() -> Self {
        Self {
            next_id: 1,
            nodes: HashMap::new(),
            roots: Vec::new(),
        }
    }

    fn remove_subtree(&mut self, id: TreeNodeId) -> bool {
        let Some(node) = self.nodes.remove(&id) else {
            return false;
        };
        if let Some(pid) = node.parent {
            if let Some(parent) = self.nodes.get_mut(&pid) {
                parent.children.retain(|&c| c != id);
            }
        } else {
            self.roots.retain(|&r| r != id);
        }
        let mut stack = node.children;
        while let Some(child_id) = stack.pop() {
            if let Some(child) = self.nodes.remove(&child_id) {
                stack.extend(child.children);
            }
        }
        true
    }

    fn proposal_for_drop(
        &self,
        source: TreeNodeId,
        parent: Option<TreeNodeId>,
        child_index: NSInteger,
    ) -> TreeDropProposal {
        if child_index == NSOutlineViewDropOnItemIndex as NSInteger || child_index < 0 {
            return TreeDropProposal::new(source, parent, DropPosition::Into);
        }
        let siblings: &[TreeNodeId] = match parent {
            Some(pid) => self
                .nodes
                .get(&pid)
                .map(|n| n.children.as_slice())
                .unwrap_or(&[]),
            None => &self.roots,
        };
        let idx = child_index as usize;
        if idx < siblings.len() {
            TreeDropProposal::new(source, Some(siblings[idx]), DropPosition::Before)
        } else if let Some(&last) = siblings.last() {
            TreeDropProposal::new(source, Some(last), DropPosition::After)
        } else {
            TreeDropProposal::new(source, parent, DropPosition::Into)
        }
    }
}

struct TreeViewShared {
    alive: Cell<bool>,
    programmatic: Cell<bool>,
    drag_enabled: Cell<bool>,
    model: RefCell<TreeModel>,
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

impl fmt::Debug for TreeViewShared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TreeViewShared").finish_non_exhaustive()
    }
}

fn node_id_from_item(item: &AnyObject) -> Option<TreeNodeId> {
    let num = item.downcast_ref::<NSNumber>()?;
    let raw = num.unsignedLongLongValue() as usize;
    if raw == 0 {
        None
    } else {
        Some(TreeNodeId(raw))
    }
}

fn source_from_dragging_info(info: &ProtocolObject<dyn NSDraggingInfo>) -> Option<TreeNodeId> {
    let pb = info.draggingPasteboard();
    let s = pb.stringForType(tree_node_uti())?;
    let raw: usize = from_nsstring(&s).parse().ok()?;
    if raw == 0 {
        None
    } else {
        Some(TreeNodeId(raw))
    }
}

#[derive(Debug)]
pub struct TreeView {
    handle: Widget,
    view: Retained<NSScrollView>,
    outline: Retained<WinioOutlineView>,
    #[allow(unused)]
    column: Retained<NSTableColumn>,
    delegate: Retained<TreeViewDelegate>,
    shared: Rc<TreeViewShared>,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_app_kit().mtm();

        catch(|| unsafe {
            let shared = Rc::new(TreeViewShared {
                alive: Cell::new(true),
                programmatic: Cell::new(false),
                drag_enabled: Cell::new(false),
                model: RefCell::new(TreeModel::new()),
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

            let view = NSScrollView::new(mtm);
            view.setHasVerticalScroller(true);
            view.setHasHorizontalScroller(true);

            let outline = WinioOutlineView::new(mtm, shared.clone());
            let column = NSTableColumn::new(mtm);
            column.setEditable(false);
            outline.addTableColumn(&column);
            outline.setOutlineTableColumn(Some(&column));
            outline.setHeaderView(None);
            outline.setAllowsMultipleSelection(false);
            outline.setAutosaveExpandedItems(false);
            outline.setColumnAutoresizingStyle(
                NSTableViewColumnAutoresizingStyle::UniformColumnAutoresizingStyle,
            );
            outline.setDraggingSourceOperationMask_forLocal(NSDragOperation::Move, true);

            view.setDocumentView(Some(&outline));
            let handle = Widget::from_nsview(parent, Retained::cast_unchecked(view.clone()))?;

            let delegate = TreeViewDelegate::new(mtm, shared.clone(), outline.clone());
            let del_obj = ProtocolObject::from_ref(&*delegate);
            outline.setDelegate(Some(del_obj));
            let ds_obj = ProtocolObject::from_ref(&*delegate);
            outline.setDataSource(Some(ds_obj));
            outline.setTarget(Some(delegate.as_ref()));
            outline.setDoubleAction(Some(sel!(onDoubleAction)));

            Ok(Self {
                handle,
                view,
                outline,
                column,
                delegate,
                shared,
            })
        })
        .flatten()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool> {
        catch(|| self.outline.isEnabled())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        catch(|| self.outline.setEnabled(v))
    }

    pub fn measure(&self) -> Result<Measurement> {
        Ok(Measurement::new(Size::new(160.0, 120.0), Size::zero()))
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn focus(&mut self) -> Result<()> {
        catch(|| {
            if let Some(window) = self.outline.window() {
                window.makeFirstResponder(Some(&self.outline));
            }
        })
    }

    pub fn is_focused(&self) -> Result<bool> {
        catch(|| {
            self.outline
                .window()
                .and_then(|w| w.firstResponder())
                .is_some_and(|r| {
                    std::ptr::eq(
                        &*r as *const _ as *const AnyObject,
                        &*self.outline as *const _ as *const AnyObject,
                    )
                })
        })
    }

    pub fn insert_node(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        text: impl AsRef<str>,
        expandable: bool,
    ) -> Result<TreeNodeId> {
        let id = {
            let mut model = self.shared.model.borrow_mut();
            if let Some(pid) = parent
                && !model.nodes.contains_key(&pid)
            {
                return Err(Error::NotSupported);
            }
            let id = TreeNodeId(model.next_id);
            model.next_id = model.next_id.checked_add(1).ok_or(Error::NotSupported)?;
            let token = NSNumber::numberWithUnsignedLongLong(id.0 as u64);
            model.nodes.insert(
                id,
                TreeNode {
                    token,
                    parent,
                    children: Vec::new(),
                    text: text.as_ref().to_string(),
                    icon: None,
                    expandable,
                },
            );
            if let Some(pid) = parent {
                let p = model.nodes.get_mut(&pid).unwrap();
                let clamped = index.min(p.children.len());
                p.children.insert(clamped, id);
            } else {
                let clamped = index.min(model.roots.len());
                model.roots.insert(clamped, id);
            }
            id
        };
        self.reload_preserving_selection()?;
        Ok(id)
    }

    fn reload_preserving_selection(&self) -> Result<()> {
        let prev_selected = self.selected().ok().flatten();
        let prev_token = prev_selected.and_then(|sid| {
            self.shared
                .model
                .borrow()
                .nodes
                .get(&sid)
                .map(|n| n.token.clone())
        });
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe {
            self.outline.reloadData();
            if let Some(tok) = prev_token {
                let row = self.outline.rowForItem(Some(tok.as_ref()));
                if row >= 0 {
                    self.outline.selectRowIndexes_byExtendingSelection(
                        &NSIndexSet::indexSetWithIndex(row as usize),
                        false,
                    );
                } else {
                    self.outline.deselectAll(None);
                }
            } else {
                self.outline.deselectAll(None);
            }
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        if !self.shared.model.borrow_mut().remove_subtree(id) {
            return Err(Error::NotSupported);
        }
        self.reload_preserving_selection()
    }

    pub fn clear(&mut self) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            model.nodes.clear();
            model.roots.clear();
        }
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe {
            self.outline.reloadData();
            self.outline.deselectAll(None);
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        self.shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.text.clone())
            .ok_or(Error::NotSupported)
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        let token = {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.text = text.as_ref().to_string();
            node.token.clone()
        };
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe { self.outline.reloadItem(Some(token.as_ref())) });
        self.shared.programmatic.set(false);
        res
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let ns_icon = match icon {
            Some(img) => Some(img.nsimage(Some(NSFont::systemFontSize()))?),
            None => None,
        };
        let token = {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.icon = ns_icon;
            node.token.clone()
        };
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe { self.outline.reloadItem(Some(token.as_ref())) });
        self.shared.programmatic.set(false);
        res
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        let token = self
            .shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.token.clone())
            .ok_or(Error::NotSupported)?;
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe {
            self.outline.expandItem(Some(token.as_ref()));
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        let token = self
            .shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.token.clone())
            .ok_or(Error::NotSupported)?;
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe {
            self.outline.collapseItem(Some(token.as_ref()));
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        let token = self
            .shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.token.clone())
            .ok_or(Error::NotSupported)?;
        catch(|| unsafe { self.outline.isItemExpanded(Some(token.as_ref())) })
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        catch(|| {
            let row = self.outline.selectedRow();
            if row < 0 {
                return None;
            }
            self.outline
                .itemAtRow(row)
                .and_then(|item| node_id_from_item(&item))
        })
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        let target = match id {
            None => None,
            Some(target) => {
                let model = self.shared.model.borrow();
                let token = model
                    .nodes
                    .get(&target)
                    .map(|n| n.token.clone())
                    .ok_or(Error::NotSupported)?;
                let mut ancestors = Vec::new();
                let mut cur = model.nodes.get(&target).and_then(|n| n.parent);
                while let Some(pid) = cur {
                    if let Some(pnode) = model.nodes.get(&pid) {
                        ancestors.push(pnode.token.clone());
                        cur = pnode.parent;
                    } else {
                        break;
                    }
                }
                ancestors.reverse();
                Some((ancestors, token))
            }
        };
        self.shared.programmatic.set(true);
        let res = match target {
            None => catch(|| unsafe {
                self.outline.deselectAll(None);
            }),
            Some((ancestors, token)) => catch(|| unsafe {
                for anc in &ancestors {
                    self.outline.expandItem(Some(anc.as_ref()));
                }
                let row = self.outline.rowForItem(Some(token.as_ref()));
                if row >= 0 {
                    self.outline.selectRowIndexes_byExtendingSelection(
                        &NSIndexSet::indexSetWithIndex(row as usize),
                        false,
                    );
                } else {
                    self.outline.deselectAll(None);
                }
            }),
        };
        self.shared.programmatic.set(false);
        res
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        // Expand ancestor chain so target has a valid row.
        let ancestors = {
            let model = self.shared.model.borrow();
            if !model.nodes.contains_key(&id) {
                return Err(Error::NotSupported);
            }
            let mut chain = Vec::new();
            let mut cur = model.nodes.get(&id).and_then(|n| n.parent);
            while let Some(pid) = cur {
                if let Some(pnode) = model.nodes.get(&pid) {
                    chain.push(pnode.token.clone());
                    cur = pnode.parent;
                } else {
                    break;
                }
            }
            chain.reverse();
            chain
        };
        let token = self
            .shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.token.clone())
            .ok_or(Error::NotSupported)?;
        self.shared.programmatic.set(true);
        let res = catch(|| unsafe {
            for anc in &ancestors {
                self.outline.expandItem(Some(anc.as_ref()));
            }
            let row = self.outline.rowForItem(Some(token.as_ref()));
            if row >= 0 {
                self.outline.scrollRowToVisible(row);
            }
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return Ok(None);
        }
        catch(|| {
            let bounds = self.view.bounds();
            let scroll_size = from_cgsize(bounds.size);
            if pos.x < 0.0
                || pos.y < 0.0
                || pos.x >= scroll_size.width
                || pos.y >= scroll_size.height
            {
                return None;
            }
            let scroll_pt = if self.view.isFlipped() {
                to_cgpoint(pos)
            } else {
                transform_point(scroll_size, pos)
            };
            let outline_pt = self
                .outline
                .convertPoint_fromView(scroll_pt, Some(&self.view));
            let row = self.outline.rowAtPoint(outline_pt);
            if row < 0 {
                return None;
            }
            self.outline
                .itemAtRow(row)
                .and_then(|item| node_id_from_item(&item))
        })
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(self.shared.drag_enabled.get())
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        self.shared.drag_enabled.set(enabled);
        catch(|| {
            if enabled {
                let types = NSArray::from_slice(&[tree_node_uti()]);
                self.outline.registerForDraggedTypes(&types);
            } else {
                self.outline.unregisterDraggedTypes();
            }
        })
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
        self.shared.alive.set(false);
        unsafe {
            self.outline.setDelegate(None);
            self.outline.setDataSource(None);
            self.outline.setTarget(None);
        }
    }
}

winio_handle::impl_as_widget!(TreeView, handle);

#[derive(Debug)]
struct WinioOutlineViewIvars {
    shared: Rc<TreeViewShared>,
}

define_class! {
    #[unsafe(super(NSOutlineView))]
    #[name = "WinioOutlineView"]
    #[ivars = WinioOutlineViewIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct WinioOutlineView;

    #[allow(non_snake_case)]
    impl WinioOutlineView {
        #[unsafe(method_id(menuForEvent:))]
        unsafe fn menuForEvent(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            (|| -> Option<Retained<NSMenu>> {
                if !self.ivars().shared.alive.get() {
                    return None;
                }
                let win_pt = event.locationInWindow();
                let outline_pt = self.convertPoint_fromView(win_pt, None);
                let row = self.rowAtPoint(outline_pt);
                let hit = if row >= 0 {
                    self.itemAtRow(row).and_then(|item| node_id_from_item(&item))
                } else {
                    None
                };
                let pos = if let Some(scroll) = self.enclosingScrollView() {
                    let scroll_pt = scroll.convertPoint_fromView(win_pt, None);
                    if scroll.isFlipped() {
                        from_cgpoint(scroll_pt)
                    } else {
                        transform_cgpoint(from_cgsize(scroll.bounds().size), scroll_pt)
                    }
                } else {
                    Point::new(outline_pt.x, outline_pt.y)
                };
                let _keep_alive = self.retain();
                let shared = self.ivars().shared.clone();
                shared.on_context_menu.signal::<GlobalRuntime>((hit, pos));
                None
            })()
        }

        #[unsafe(method(keyDown:))]
        unsafe fn keyDown(&self, event: &NSEvent) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() {
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
                return;
            }
            let code = key_code(event);
            let mods = modifiers_from_ns(event.modifierFlags());
            let is_repeat = event.isARepeat();
            shared
                .on_key_down
                .signal::<GlobalRuntime>(KeyEvent::new(code, mods, is_repeat));
            if !shared.alive.get() {
                return;
            }
            if code == KeyCode::Enter && !is_repeat {
                let row = self.selectedRow();
                if row >= 0
                    && let Some(item) = self.itemAtRow(row)
                    && let Some(id) = node_id_from_item(&item)
                {
                    shared.on_activate.signal::<GlobalRuntime>(id);
                    if !shared.alive.get() {
                        return;
                    }
                }
            }
            let _: () = unsafe { msg_send![super(self), keyDown: event] };
        }
    }
}

impl WinioOutlineView {
    fn new(mtm: MainThreadMarker, shared: Rc<TreeViewShared>) -> Retained<Self> {
        let this = mtm
            .alloc::<Self>()
            .set_ivars(WinioOutlineViewIvars { shared });
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Debug)]
struct TreeViewDelegateIvars {
    shared: Rc<TreeViewShared>,
    outline: Retained<WinioOutlineView>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioTreeViewDelegate"]
    #[ivars = TreeViewDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct TreeViewDelegate;

    #[allow(non_snake_case)]
    impl TreeViewDelegate {
        #[unsafe(method(onDoubleAction))]
        unsafe fn onDoubleAction(&self) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() {
                return;
            }
            let row = self.ivars().outline.clickedRow();
            if row >= 0
                && let Some(item) = self.ivars().outline.itemAtRow(row)
                && let Some(id) = node_id_from_item(&item)
            {
                shared.on_activate.signal::<GlobalRuntime>(id);
            }
        }
    }

    unsafe impl NSObjectProtocol for TreeViewDelegate {}

    unsafe impl NSControlTextEditingDelegate for TreeViewDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSOutlineViewDataSource for TreeViewDelegate {
        #[unsafe(method(outlineView:numberOfChildrenOfItem:))]
        unsafe fn outlineView_numberOfChildrenOfItem(
            &self,
            _outline_view: &NSOutlineView,
            item: Option<&AnyObject>,
        ) -> NSInteger {
            let model = self.ivars().shared.model.borrow();
            match item.and_then(node_id_from_item) {
                None => model.roots.len() as NSInteger,
                Some(id) => model
                    .nodes
                    .get(&id)
                    .map(|n| n.children.len() as NSInteger)
                    .unwrap_or(0),
            }
        }

        #[unsafe(method_id(outlineView:child:ofItem:))]
        unsafe fn outlineView_child_ofItem(
            &self,
            _outline_view: &NSOutlineView,
            index: NSInteger,
            item: Option<&AnyObject>,
        ) -> Retained<AnyObject> {
            let model = self.ivars().shared.model.borrow();
            let child_id = match item.and_then(node_id_from_item) {
                None => model.roots.get(index as usize).copied(),
                Some(id) => model
                    .nodes
                    .get(&id)
                    .and_then(|n| n.children.get(index as usize).copied()),
            };
            let token = child_id
                .and_then(|cid| model.nodes.get(&cid).map(|n| n.token.clone()))
                .unwrap_or_else(|| NSNumber::numberWithUnsignedLongLong(0));
            unsafe { Retained::cast_unchecked(token) }
        }

        #[unsafe(method(outlineView:isItemExpandable:))]
        unsafe fn outlineView_isItemExpandable(
            &self,
            _outline_view: &NSOutlineView,
            item: &AnyObject,
        ) -> bool {
            (|| -> bool {
                let Some(id) = node_id_from_item(item) else {
                    return false;
                };
                let model = self.ivars().shared.model.borrow();
                model
                    .nodes
                    .get(&id)
                    .is_some_and(|n| n.expandable || !n.children.is_empty())
            })()
        }

        #[unsafe(method_id(outlineView:pasteboardWriterForItem:))]
        unsafe fn outlineView_pasteboardWriterForItem(
            &self,
            _outline_view: &NSOutlineView,
            item: &AnyObject,
        ) -> Option<Retained<ProtocolObject<dyn NSPasteboardWriting>>> {
            (|| -> Option<Retained<ProtocolObject<dyn NSPasteboardWriting>>> {
                if !self.ivars().shared.drag_enabled.get() {
                    return None;
                }
                let id = node_id_from_item(item)?;
                let allowed = (self.ivars().shared.can_drag.borrow())(id);
                if !allowed {
                    return None;
                }
                let pb_item = NSPasteboardItem::new();
                pb_item.setString_forType(&NSString::from_str(&id.0.to_string()), tree_node_uti());
                Some(ProtocolObject::from_retained(pb_item))
            })()
        }

        #[unsafe(method(outlineView:validateDrop:proposedItem:proposedChildIndex:))]
        unsafe fn outlineView_validateDrop_proposedItem_proposedChildIndex(
            &self,
            outline_view: &NSOutlineView,
            info: &ProtocolObject<dyn NSDraggingInfo>,
            item: Option<&AnyObject>,
            index: NSInteger,
        ) -> NSDragOperation {
            if !self.ivars().shared.alive.get() || !self.ivars().shared.drag_enabled.get() {
                return NSDragOperation::None;
            }
            let is_same_view = info.draggingSource().is_some_and(|src| {
                std::ptr::eq(
                    Retained::as_ptr(&src).cast::<AnyObject>(),
                    (outline_view as *const NSOutlineView).cast::<AnyObject>(),
                )
            });
            if !is_same_view {
                return NSDragOperation::None;
            }
            let Some(source) = source_from_dragging_info(info) else {
                return NSDragOperation::None;
            };
            let parent = item.and_then(node_id_from_item);
            let proposal = self
                .ivars()
                .shared
                .model
                .borrow()
                .proposal_for_drop(source, parent, index);
            if (self.ivars().shared.can_drop.borrow())(proposal) {
                NSDragOperation::Move
            } else {
                NSDragOperation::None
            }
        }

        #[unsafe(method(outlineView:acceptDrop:item:childIndex:))]
        unsafe fn outlineView_acceptDrop_item_childIndex(
            &self,
            outline_view: &NSOutlineView,
            info: &ProtocolObject<dyn NSDraggingInfo>,
            item: Option<&AnyObject>,
            index: NSInteger,
        ) -> bool {
            (|| -> bool {
                if !self.ivars().shared.alive.get() || !self.ivars().shared.drag_enabled.get() {
                    return false;
                }
                let is_same_view = info.draggingSource().is_some_and(|src| {
                    std::ptr::eq(
                        Retained::as_ptr(&src).cast::<AnyObject>(),
                        (outline_view as *const NSOutlineView).cast::<AnyObject>(),
                    )
                });
                if !is_same_view {
                    return false;
                }
                let Some(source) = source_from_dragging_info(info) else {
                    return false;
                };
                let parent = item.and_then(node_id_from_item);
                let proposal = self
                    .ivars()
                    .shared
                    .model
                    .borrow()
                    .proposal_for_drop(source, parent, index);
                let _keep_alive = self.retain();
                let shared = self.ivars().shared.clone();
                if (shared.can_drop.borrow())(proposal) {
                    shared.on_drop.signal::<GlobalRuntime>(proposal);
                    true
                } else {
                    false
                }
            })()
        }
    }

    #[allow(non_snake_case)]
    unsafe impl NSOutlineViewDelegate for TreeViewDelegate {
        #[unsafe(method_id(outlineView:viewForTableColumn:item:))]
        unsafe fn outlineView_viewForTableColumn_item(
            &self,
            outline_view: &NSOutlineView,
            table_column: Option<&NSTableColumn>,
            item: &AnyObject,
        ) -> Option<Retained<NSView>> {
            (|| -> Option<Retained<NSView>> {
                let id = node_id_from_item(item)?;
                let (text, icon) = {
                    let model = self.ivars().shared.model.borrow();
                    let node = model.nodes.get(&id)?;
                    (node.text.clone(), node.icon.clone())
                };
                let mtm = MainThreadMarker::from(outline_view);
                let col_w = table_column
                    .map(|c| c.width())
                    .unwrap_or_else(|| outline_view.bounds().size.width)
                    .max(80.0);
                let cell = NSTableCellView::new(mtm);
                cell.setFrame(NSRect::new(
                    objc2_foundation::NSPoint::new(0.0, 0.0),
                    objc2_foundation::NSSize::new(col_w, 18.0),
                ));
                cell.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
                let mut text_x = 4.0;
                if let Some(icon) = icon {
                    let image_view = NSImageView::new(mtm);
                    image_view.setImage(Some(&icon));
                    image_view.setFrame(NSRect::new(
                        objc2_foundation::NSPoint::new(2.0, 1.0),
                        objc2_foundation::NSSize::new(16.0, 16.0),
                    ));
                    cell.addSubview(&image_view);
                    unsafe { cell.setImageView(Some(&image_view)) };
                    text_x = 22.0;
                }
                let tf = NSTextField::new(mtm);
                tf.setBezeled(false);
                tf.setDrawsBackground(false);
                tf.setEditable(false);
                tf.setSelectable(false);
                tf.setStringValue(&NSString::from_str(&text));
                tf.setFrame(NSRect::new(
                    objc2_foundation::NSPoint::new(text_x, 0.0),
                    objc2_foundation::NSSize::new((col_w - text_x).max(0.0), 18.0),
                ));
                tf.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
                cell.addSubview(&tf);
                unsafe { cell.setTextField(Some(&tf)) };
                Some(unsafe { Retained::cast_unchecked(cell) })
            })()
        }

        #[unsafe(method(outlineViewSelectionDidChange:))]
        fn outlineViewSelectionDidChange(&self, _notification: &NSNotification) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() || shared.programmatic.get() {
                return;
            }
            let row = self.ivars().outline.selectedRow();
            let sel = if row >= 0 {
                self.ivars()
                    .outline
                    .itemAtRow(row)
                    .and_then(|item| node_id_from_item(&item))
            } else {
                None
            };
            shared.on_select.signal::<GlobalRuntime>(sel);
        }

        #[unsafe(method(outlineViewItemDidExpand:))]
        fn outlineViewItemDidExpand(&self, notification: &NSNotification) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() || shared.programmatic.get() {
                return;
            }
            if let Some(info) = notification.userInfo()
                && let Some(item) = info.objectForKey(ns_string!("NSObject"))
                && let Some(id) = node_id_from_item(&item)
            {
                shared.on_expand.signal::<GlobalRuntime>(id);
            }
        }

        #[unsafe(method(outlineViewItemDidCollapse:))]
        fn outlineViewItemDidCollapse(&self, notification: &NSNotification) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() || shared.programmatic.get() {
                return;
            }
            if let Some(info) = notification.userInfo()
                && let Some(item) = info.objectForKey(ns_string!("NSObject"))
                && let Some(id) = node_id_from_item(&item)
            {
                shared.on_collapse.signal::<GlobalRuntime>(id);
            }
        }
    }
}

impl TreeViewDelegate {
    fn new(
        mtm: MainThreadMarker,
        shared: Rc<TreeViewShared>,
        outline: Retained<WinioOutlineView>,
    ) -> Retained<Self> {
        let this = mtm
            .alloc::<Self>()
            .set_ivars(TreeViewDelegateIvars { shared, outline });
        unsafe { msg_send![super(this), init] }
    }
}
