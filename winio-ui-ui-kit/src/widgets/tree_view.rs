use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_foundation::{NSIndexPath, NSInteger, NSObject, NSObjectProtocol, NSString, ns_string};
use objc2_ui_kit::{
    NSIndexPathUIKitAdditions, UIFont, UIImage, UIScrollViewDelegate, UITableView, UITableViewCell,
    UITableViewCellStyle, UITableViewDataSource, UITableViewDelegate, UITableViewScrollPosition,
    UITableViewStyle,
};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId};

use crate::{Error, GlobalRuntime, Image, Result, catch, widgets::Widget};

struct TreeNode {
    parent: Option<TreeNodeId>,
    children: Vec<TreeNodeId>,
    text: String,
    icon: Option<Retained<UIImage>>,
    expandable: bool,
    expanded: bool,
}

struct TreeModel {
    next_id: usize,
    nodes: HashMap<TreeNodeId, TreeNode>,
    roots: Vec<TreeNodeId>,
    visible_rows: Vec<(TreeNodeId, usize)>,
    selected: Option<TreeNodeId>,
}

impl TreeModel {
    fn new() -> Self {
        Self {
            next_id: 1,
            nodes: HashMap::new(),
            roots: Vec::new(),
            visible_rows: Vec::new(),
            selected: None,
        }
    }

    fn rebuild_visible(&mut self) {
        self.visible_rows.clear();
        let roots = self.roots.clone();
        for id in roots {
            self.push_visible(id, 0);
        }
    }

    fn push_visible(&mut self, id: TreeNodeId, depth: usize) {
        self.visible_rows.push((id, depth));
        let (expanded, children) = match self.nodes.get(&id) {
            Some(n) => (n.expanded, n.children.clone()),
            None => return,
        };
        if expanded {
            for child in children {
                self.push_visible(child, depth + 1);
            }
        }
    }

    fn is_strict_descendant(&self, ancestor: TreeNodeId, mut node: TreeNodeId) -> bool {
        while let Some(parent) = self.nodes.get(&node).and_then(|n| n.parent) {
            if parent == ancestor {
                return true;
            }
            node = parent;
        }
        false
    }

    fn clear_selection_if_descendant(&mut self, ancestor: TreeNodeId) -> bool {
        if let Some(sel) = self.selected
            && self.is_strict_descendant(ancestor, sel)
        {
            self.selected = None;
            return true;
        }
        false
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
        if self.selected == Some(id) {
            self.selected = None;
        }
        let mut stack = node.children;
        while let Some(child_id) = stack.pop() {
            if self.selected == Some(child_id) {
                self.selected = None;
            }
            if let Some(child) = self.nodes.remove(&child_id) {
                stack.extend(child.children);
            }
        }
        true
    }
}

struct TreeViewShared {
    alive: Cell<bool>,
    programmatic: Cell<bool>,
    drag_enabled: Cell<bool>,
    model: RefCell<TreeModel>,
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

#[derive(Debug)]
pub struct TreeView {
    handle: Widget,
    table: Retained<UITableView>,
    #[allow(unused)]
    delegate: Retained<TreeViewDelegate>,
    shared: Rc<TreeViewShared>,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_ui_kit().mtm();

        catch(|| unsafe {
            let shared = Rc::new(TreeViewShared {
                alive: Cell::new(true),
                programmatic: Cell::new(false),
                drag_enabled: Cell::new(false),
                model: RefCell::new(TreeModel::new()),
                on_select: Callback::new(),
                on_expand: Callback::new(),
                on_collapse: Callback::new(),
                on_activate: Callback::new(),
                on_context_menu: Callback::new(),
                on_drop: Callback::new(),
                on_key_down: Callback::new(),
            });

            let table = UITableView::initWithFrame_style(
                UITableView::alloc(mtm),
                CGRect::ZERO,
                UITableViewStyle::Plain,
            );
            table.setAllowsMultipleSelection(false);

            let delegate = TreeViewDelegate::new(mtm, shared.clone());
            let del_obj = ProtocolObject::from_ref(&*delegate);
            table.setDelegate(Some(del_obj));
            let ds_obj = ProtocolObject::from_ref(&*delegate);
            table.setDataSource(Some(ds_obj));

            let handle = Widget::from_uiview(parent, Retained::cast_unchecked(table.clone()))?;

            Ok(Self {
                handle,
                table,
                delegate,
                shared,
            })
        })
        .flatten()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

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
            let _ = self.table.becomeFirstResponder();
        })
    }

    pub fn is_focused(&self) -> Result<bool> {
        catch(|| self.table.isFirstResponder())
    }

    fn reload(&self) -> Result<()> {
        let selected_row = {
            let mut model = self.shared.model.borrow_mut();
            model.rebuild_visible();
            model
                .selected
                .and_then(|sel| model.visible_rows.iter().position(|&(rid, _)| rid == sel))
        };
        self.shared.programmatic.set(true);
        let res = catch(|| {
            self.table.reloadData();
            if let Some(row) = selected_row {
                let ip = NSIndexPath::indexPathForRow_inSection(row as NSInteger, 0);
                self.table.selectRowAtIndexPath_animated_scrollPosition(
                    Some(&ip),
                    false,
                    UITableViewScrollPosition::None,
                );
            }
        });
        self.shared.programmatic.set(false);
        res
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
            model.nodes.insert(
                id,
                TreeNode {
                    parent,
                    children: Vec::new(),
                    text: text.as_ref().to_string(),
                    icon: None,
                    expandable,
                    expanded: false,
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
        self.reload()?;
        Ok(id)
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        if !self.shared.model.borrow_mut().remove_subtree(id) {
            return Err(Error::NotSupported);
        }
        self.reload()
    }

    pub fn clear(&mut self) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            model.nodes.clear();
            model.roots.clear();
            model.visible_rows.clear();
            model.selected = None;
        }
        self.reload()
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
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.text = text.as_ref().to_string();
        }
        self.reload()
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let ui_icon = match icon {
            Some(img) => Some(img.uiimage(Some(UIFont::systemFontSize()))?),
            None => None,
        };
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.icon = ui_icon;
        }
        self.reload()
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.expanded = true;
        }
        self.reload()
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.expanded = false;
            model.clear_selection_if_descendant(id);
        }
        self.reload()
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        self.shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.expanded)
            .ok_or(Error::NotSupported)
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        Ok(self.shared.model.borrow().selected)
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        if let Some(target) = id
            && !self.shared.model.borrow().nodes.contains_key(&target)
        {
            return Err(Error::NotSupported);
        }
        self.shared.model.borrow_mut().selected = id;
        self.shared.programmatic.set(true);
        let res = catch(|| {
            if let Some(target) = id {
                let row = self
                    .shared
                    .model
                    .borrow()
                    .visible_rows
                    .iter()
                    .position(|&(rid, _)| rid == target);
                if let Some(row) = row {
                    let ip = NSIndexPath::indexPathForRow_inSection(row as NSInteger, 0);
                    self.table.selectRowAtIndexPath_animated_scrollPosition(
                        Some(&ip),
                        false,
                        UITableViewScrollPosition::None,
                    );
                } else if let Some(ips) = self.table.indexPathsForSelectedRows() {
                    for ip in ips.iter() {
                        self.table.deselectRowAtIndexPath_animated(&ip, false);
                    }
                }
            } else if let Some(ips) = self.table.indexPathsForSelectedRows() {
                for ip in ips.iter() {
                    self.table.deselectRowAtIndexPath_animated(&ip, false);
                }
            }
        });
        self.shared.programmatic.set(false);
        res
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        let mut expanded_any = false;
        {
            let mut model = self.shared.model.borrow_mut();
            if !model.nodes.contains_key(&id) {
                return Err(Error::NotSupported);
            }
            let mut cur = model.nodes.get(&id).and_then(|n| n.parent);
            while let Some(pid) = cur {
                if let Some(pnode) = model.nodes.get_mut(&pid) {
                    if !pnode.expanded {
                        pnode.expanded = true;
                        expanded_any = true;
                    }
                    cur = pnode.parent;
                } else {
                    break;
                }
            }
        }
        if expanded_any {
            self.reload()?;
        }
        let row = self
            .shared
            .model
            .borrow()
            .visible_rows
            .iter()
            .position(|&(rid, _)| rid == id);
        if let Some(row) = row {
            catch(|| {
                let ip = NSIndexPath::indexPathForRow_inSection(row as NSInteger, 0);
                self.table.scrollToRowAtIndexPath_atScrollPosition_animated(
                    &ip,
                    UITableViewScrollPosition::Middle,
                    false,
                );
            })?;
        }
        Ok(())
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return Ok(None);
        }
        catch(|| {
            let bounds = self.table.bounds();
            if pos.x < 0.0
                || pos.y < 0.0
                || pos.x >= bounds.size.width
                || pos.y >= bounds.size.height
            {
                return None;
            }
            let offset = self.table.contentOffset();
            let pt = CGPoint::new(pos.x + offset.x, pos.y + offset.y);
            let ip = self.table.indexPathForRowAtPoint(pt)?;
            let row = ip.row();
            if row < 0 {
                return None;
            }
            self.shared
                .model
                .borrow()
                .visible_rows
                .get(row as usize)
                .map(|r| r.0)
        })
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(self.shared.drag_enabled.get())
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        self.shared.drag_enabled.set(enabled);
        Ok(())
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

impl TreeView {
    pub fn set_can_drag(&mut self, _f: impl Fn(TreeNodeId) -> bool + 'static) {}

    pub fn set_can_drop(&mut self, _f: impl Fn(TreeDropProposal) -> bool + 'static) {}
}

impl Drop for TreeView {
    fn drop(&mut self) {
        self.shared.alive.set(false);
        unsafe {
            self.table.setDelegate(None);
            self.table.setDataSource(None);
        }
    }
}

winio_handle::impl_as_widget!(TreeView, handle);

#[derive(Debug)]
struct TreeViewDelegateIvars {
    shared: Rc<TreeViewShared>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioTreeViewDelegateUIKit"]
    #[ivars = TreeViewDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct TreeViewDelegate;

    unsafe impl NSObjectProtocol for TreeViewDelegate {}

    unsafe impl UIScrollViewDelegate for TreeViewDelegate {}

    #[allow(non_snake_case)]
    unsafe impl UITableViewDelegate for TreeViewDelegate {
        #[unsafe(method(tableView:didSelectRowAtIndexPath:))]
        unsafe fn tableView_didSelectRowAtIndexPath(
            &self,
            table_view: &UITableView,
            index_path: &NSIndexPath,
        ) {
            if self.ivars().shared.programmatic.get() {
                return;
            }
            let row = index_path.row();
            if row < 0 {
                return;
            }
            let (id, toggled) = {
                let mut model = self.ivars().shared.model.borrow_mut();
                let Some(&(id, _)) = model.visible_rows.get(row as usize) else {
                    return;
                };
                model.selected = Some(id);
                let toggled = if let Some(node) = model.nodes.get_mut(&id)
                    && (node.expandable || !node.children.is_empty())
                {
                    node.expanded = !node.expanded;
                    Some(node.expanded)
                } else {
                    None
                };
                if toggled.is_some() {
                    model.rebuild_visible();
                }
                (id, toggled)
            };
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if let Some(expanded) = toggled {
                let selected_row = shared
                    .model
                    .borrow()
                    .visible_rows
                    .iter()
                    .position(|&(rid, _)| rid == id);
                shared.programmatic.set(true);
                table_view.reloadData();
                if let Some(row) = selected_row {
                    let ip = NSIndexPath::indexPathForRow_inSection(row as NSInteger, 0);
                    table_view.selectRowAtIndexPath_animated_scrollPosition(
                        Some(&ip),
                        false,
                        UITableViewScrollPosition::None,
                    );
                }
                shared.programmatic.set(false);
                if expanded {
                    shared.on_expand.signal::<GlobalRuntime>(id);
                } else {
                    shared.on_collapse.signal::<GlobalRuntime>(id);
                }
            }
            if shared.alive.get() {
                shared.on_select.signal::<GlobalRuntime>(Some(id));
            }
        }

        #[unsafe(method(tableView:didDeselectRowAtIndexPath:))]
        fn tableView_didDeselectRowAtIndexPath(
            &self,
            _table_view: &UITableView,
            _index_path: &NSIndexPath,
        ) {
            let _keep_alive = self.retain();
            let shared = self.ivars().shared.clone();
            if !shared.alive.get() || shared.programmatic.get() {
                return;
            }
            shared.model.borrow_mut().selected = None;
            shared.on_select.signal::<GlobalRuntime>(None);
        }
    }

    #[allow(non_snake_case)]
    unsafe impl UITableViewDataSource for TreeViewDelegate {
        #[unsafe(method(tableView:numberOfRowsInSection:))]
        fn tableView_numberOfRowsInSection(
            &self,
            _table_view: &UITableView,
            _section: NSInteger,
        ) -> NSInteger {
            self.ivars().shared.model.borrow().visible_rows.len() as NSInteger
        }

        #[unsafe(method_id(tableView:cellForRowAtIndexPath:))]
        fn tableView_cellForRowAtIndexPath(
            &self,
            table_view: &UITableView,
            index_path: &NSIndexPath,
        ) -> Option<Retained<UITableViewCell>> {
            let cell_id = ns_string!("WinioTreeCell");
            let cell = table_view
                .dequeueReusableCellWithIdentifier(cell_id)
                .unwrap_or_else(|| {
                    let mtm = table_view.mtm();
                    UITableViewCell::initWithStyle_reuseIdentifier(
                        UITableViewCell::alloc(mtm),
                        UITableViewCellStyle::Default,
                        Some(cell_id),
                    )
                });
            let model = self.ivars().shared.model.borrow();
            if let Some(&(id, depth)) = model.visible_rows.get(index_path.row() as usize)
                && let Some(node) = model.nodes.get(&id)
            {
                let indent = "  ".repeat(depth);
                let marker = if node.expandable || !node.children.is_empty() {
                    if node.expanded { "▾ " } else { "▸ " }
                } else {
                    "  "
                };
                let label = format!("{indent}{marker}{}", node.text);
                let config = cell.defaultContentConfiguration();
                config.setText(Some(&NSString::from_str(&label)));
                config.setImage(node.icon.as_deref());
                let config = ProtocolObject::from_ref(&*config);
                cell.setContentConfiguration(Some(config));
            }
            Some(cell)
        }
    }
}

impl TreeViewDelegate {
    fn new(mtm: MainThreadMarker, shared: Rc<TreeViewShared>) -> Retained<Self> {
        let this = mtm
            .alloc::<Self>()
            .set_ivars(TreeViewDelegateIvars { shared });
        unsafe { msg_send![super(this), init] }
    }
}
