use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use inherit_methods_macro::inherit_methods;
use jni::{
    Env,
    objects::{JList, JObject},
    refs::{Global, LoaderContext, Reference},
};
use jni_min_helper::{DynamicProxy, JInteger};
use winio_callback::SyncCallback;
use winio_handle::{AsContainer, impl_as_widget};
use winio_primitive::{KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId};

use crate::{
    BaseWidget, Error, Image, Result, current_activity,
    java::{
        android::{
            r::Layout,
            widget::{
                AdapterViewOnItemClickListener, ArrayAdapter, ListView as AListView,
                abs_list_view::CHOICE_MODE_SINGLE,
            },
        },
        util::ArrayList,
    },
    runtime::AndroidRuntime,
    vm_exec,
};

#[derive(Debug)]
struct TreeNode {
    parent: Option<TreeNodeId>,
    children: Vec<TreeNodeId>,
    text: String,
    expandable: bool,
    expanded: bool,
}

#[derive(Debug)]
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

    fn selected_row_index(&self) -> Option<usize> {
        let sel = self.selected?;
        self.visible_rows.iter().position(|&(rid, _)| rid == sel)
    }

    fn formatted_rows(&self) -> Vec<String> {
        self.visible_rows
            .iter()
            .filter_map(|&(id, depth)| {
                let node = self.nodes.get(&id)?;
                let indent = "  ".repeat(depth);
                let marker = if node.expandable || !node.children.is_empty() {
                    if node.expanded { "▾ " } else { "▸ " }
                } else {
                    "  "
                };
                Some(format!("{indent}{marker}{}", node.text))
            })
            .collect()
    }
}

#[derive(Debug)]
pub struct TreeView {
    inner: BaseWidget<AListView<'static>>,
    list: Arc<Global<JList<'static>>>,
    adapter: Arc<Global<ArrayAdapter<'static>>>,
    model: Arc<Mutex<TreeModel>>,
    drag_enabled: AtomicBool,
    on_select: Arc<SyncCallback<Option<TreeNodeId>>>,
    on_expand: Arc<SyncCallback<TreeNodeId>>,
    on_collapse: Arc<SyncCallback<TreeNodeId>>,
    on_activate: Arc<SyncCallback<TreeNodeId>>,
    on_context_menu: Arc<SyncCallback<(Option<TreeNodeId>, Point)>>,
    on_drop: Arc<SyncCallback<TreeDropProposal>>,
    on_key_down: Arc<SyncCallback<KeyEvent>>,
    #[allow(dead_code)]
    click_proxy: DynamicProxy,
}

fn sync_android_checked(
    env: &mut Env<'_>,
    list_view: &AListView<'_>,
    selected_row: Option<usize>,
) -> Result<()> {
    let sel = list_view.get_checked_item_positions(env)?;
    for i in 0..sel.size(env)? {
        if sel.value_at(env, i)? {
            let key = sel.key_at(env, i)?;
            list_view.set_item_checked(env, key, false)?;
        }
    }
    if let Some(row) = selected_row {
        list_view.set_item_checked(env, row as i32, true)?;
    }
    Ok(())
}

fn sync_android_list(
    env: &mut Env<'_>,
    list_view: &AListView<'_>,
    list: &JList<'_>,
    adapter: &ArrayAdapter<'_>,
    rows: &[String],
    selected_row: Option<usize>,
) -> Result<()> {
    list.clear(env)?;
    for (i, text) in rows.iter().enumerate() {
        let s = env.new_string(text)?;
        list.insert(env, i as i32, s)?;
    }
    adapter.notify_data_set_changed(env)?;
    sync_android_checked(env, list_view, selected_row)?;
    Ok(())
}

#[inherit_methods(from = "self.inner")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        vm_exec(|env| {
            let act = current_activity(env)?;
            let widget = AListView::new(env, &act)?;
            widget.set_choice_mode(env, CHOICE_MODE_SINGLE)?;

            let array_list = ArrayList::new(env)?;
            let list = Arc::new(env.new_global_ref(JList::from(array_list))?);
            let adapter = ArrayAdapter::new(
                env,
                &act,
                Layout::simple_list_item_activated_1(env)?,
                list.as_ref(),
            )?;
            widget.set_adapter(env, &adapter)?;
            let adapter = Arc::new(env.new_global_ref(adapter)?);
            let list_view = Arc::new(env.new_global_ref(&widget)?);

            let model = Arc::new(Mutex::new(TreeModel::new()));
            let on_select = Arc::new(SyncCallback::new());
            let on_expand = Arc::new(SyncCallback::new());
            let on_collapse = Arc::new(SyncCallback::new());
            let on_activate = Arc::new(SyncCallback::new());
            let on_context_menu = Arc::new(SyncCallback::new());
            let on_drop = Arc::new(SyncCallback::new());
            let on_key_down = Arc::new(SyncCallback::new());

            let click_proxy = DynamicProxy::build(
                env,
                &LoaderContext::None,
                [AdapterViewOnItemClickListener::class_name()],
                {
                    let model = model.clone();
                    let list_view = list_view.clone();
                    let list = list.clone();
                    let adapter = adapter.clone();
                    let on_select = on_select.clone();
                    let on_expand = on_expand.clone();
                    let on_collapse = on_collapse.clone();
                    move |env, method, args| {
                        // onItemClick(AdapterView parent, View view, int position, long id)
                        let name = method.get_name(env)?;
                        if name.try_to_string(env)? != "onItemClick" {
                            return Ok(JObject::null());
                        }
                        let pos_obj = args.get_element(env, 2)?;
                        let pos =
                            unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }.value(env)?;
                        if pos >= 0 {
                            let (id, toggled, rows_and_sel) = {
                                let mut m = model.lock().unwrap();
                                let Some(&(id, _)) = m.visible_rows.get(pos as usize) else {
                                    return Ok(JObject::null());
                                };
                                m.selected = Some(id);
                                let toggled = if let Some(node) = m.nodes.get_mut(&id)
                                    && (node.expandable || !node.children.is_empty())
                                {
                                    node.expanded = !node.expanded;
                                    Some(node.expanded)
                                } else {
                                    None
                                };
                                let rows_and_sel = if toggled.is_some() {
                                    m.rebuild_visible();
                                    Some((m.formatted_rows(), m.selected_row_index()))
                                } else {
                                    None
                                };
                                (id, toggled, rows_and_sel)
                            };
                            if let Some((rows, sel_row)) = rows_and_sel {
                                let _ = sync_android_list(
                                    env,
                                    list_view.as_ref(),
                                    list.as_ref(),
                                    adapter.as_ref(),
                                    &rows,
                                    sel_row,
                                );
                            }
                            if let Some(expanded) = toggled {
                                if expanded {
                                    on_expand.signal::<AndroidRuntime>(id);
                                } else {
                                    on_collapse.signal::<AndroidRuntime>(id);
                                }
                            }
                            on_select.signal::<AndroidRuntime>(Some(id));
                        }
                        Ok(JObject::null())
                    }
                },
            )?;
            widget.set_on_item_click_listener(env, &click_proxy)?;
            let inner = BaseWidget::new_with_env(env, parent.as_container(), widget)?;

            Ok(Self {
                inner,
                list,
                adapter,
                model,
                drag_enabled: AtomicBool::new(false),
                on_select,
                on_expand,
                on_collapse,
                on_activate,
                on_context_menu,
                on_drop,
                on_key_down,
                click_proxy,
            })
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

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn focus(&mut self) -> Result<()> {
        vm_exec(|env| {
            let _ = self.inner.as_view().request_focus(env)?;
            Ok(())
        })
    }

    pub fn is_focused(&self) -> Result<bool> {
        vm_exec(|env| Ok(self.inner.as_view().is_focused(env)?))
    }

    fn reload(&self) -> Result<()> {
        let (rows, sel_row) = {
            let mut m = self.model.lock().unwrap();
            m.rebuild_visible();
            (m.formatted_rows(), m.selected_row_index())
        };
        vm_exec(|env| {
            sync_android_list(
                env,
                &self.inner,
                self.list.as_ref(),
                self.adapter.as_ref(),
                &rows,
                sel_row,
            )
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
            let mut m = self.model.lock().unwrap();
            if let Some(pid) = parent
                && !m.nodes.contains_key(&pid)
            {
                return Err(Error::NotSupported);
            }
            let id = TreeNodeId(m.next_id);
            m.next_id = m.next_id.checked_add(1).ok_or(Error::NotSupported)?;
            m.nodes.insert(
                id,
                TreeNode {
                    parent,
                    children: Vec::new(),
                    text: text.as_ref().to_string(),
                    expandable,
                    expanded: false,
                },
            );
            if let Some(pid) = parent {
                let p = m.nodes.get_mut(&pid).unwrap();
                let clamped = index.min(p.children.len());
                p.children.insert(clamped, id);
            } else {
                let clamped = index.min(m.roots.len());
                m.roots.insert(clamped, id);
            }
            id
        };
        self.reload()?;
        Ok(id)
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        if !self.model.lock().unwrap().remove_subtree(id) {
            return Err(Error::NotSupported);
        }
        self.reload()
    }

    pub fn clear(&mut self) -> Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            m.nodes.clear();
            m.roots.clear();
            m.visible_rows.clear();
            m.selected = None;
        }
        self.reload()
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        self.model
            .lock()
            .unwrap()
            .nodes
            .get(&id)
            .map(|n| n.text.clone())
            .ok_or(Error::NotSupported)
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            let node = m.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.text = text.as_ref().to_string();
        }
        self.reload()
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, _icon: Option<&Image>) -> Result<()> {
        if !self.model.lock().unwrap().nodes.contains_key(&id) {
            return Err(Error::NotSupported);
        }
        Ok(())
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            let node = m.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.expanded = true;
        }
        self.reload()
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut m = self.model.lock().unwrap();
            let node = m.nodes.get_mut(&id).ok_or(Error::NotSupported)?;
            node.expanded = false;
            m.clear_selection_if_descendant(id);
        }
        self.reload()
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        self.model
            .lock()
            .unwrap()
            .nodes
            .get(&id)
            .map(|n| n.expanded)
            .ok_or(Error::NotSupported)
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        Ok(self.model.lock().unwrap().selected)
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        let row = {
            let mut m = self.model.lock().unwrap();
            if let Some(target) = id
                && !m.nodes.contains_key(&target)
            {
                return Err(Error::NotSupported);
            }
            m.selected = id;
            id.and_then(|target| m.visible_rows.iter().position(|&(rid, _)| rid == target))
        };
        vm_exec(|env| sync_android_checked(env, &self.inner, row))?;
        Ok(())
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        let mut expanded_any = false;
        {
            let mut m = self.model.lock().unwrap();
            if !m.nodes.contains_key(&id) {
                return Err(Error::NotSupported);
            }
            let mut cur = m.nodes.get(&id).and_then(|n| n.parent);
            while let Some(pid) = cur {
                if let Some(pnode) = m.nodes.get_mut(&pid) {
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
        Ok(())
    }

    pub fn hit_test(&self, _pos: Point) -> Result<Option<TreeNodeId>> {
        Ok(None)
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(self.drag_enabled.load(Ordering::Relaxed))
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        self.drag_enabled.store(enabled, Ordering::Relaxed);
        Ok(())
    }

    pub async fn wait_select(&self) -> Option<TreeNodeId> {
        self.on_select.wait().await
    }

    pub async fn wait_expand(&self) -> TreeNodeId {
        self.on_expand.wait().await
    }

    pub async fn wait_collapse(&self) -> TreeNodeId {
        self.on_collapse.wait().await
    }

    pub async fn wait_activate(&self) -> TreeNodeId {
        self.on_activate.wait().await
    }

    pub async fn wait_context_menu(&self) -> (Option<TreeNodeId>, Point) {
        self.on_context_menu.wait().await
    }

    pub async fn wait_drop(&self) -> TreeDropProposal {
        self.on_drop.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.on_key_down.wait().await
    }
}

impl TreeView {
    pub fn set_can_drag(&mut self, _f: impl Fn(TreeNodeId) -> bool + 'static) {}

    pub fn set_can_drop(&mut self, _f: impl Fn(TreeDropProposal) -> bool + 'static) {}
}

impl_as_widget!(TreeView, inner);
