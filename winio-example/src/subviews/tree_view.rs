use std::{cell::RefCell, collections::HashMap, rc::Rc};

use winio::prelude::*;

use crate::{Error, Result, icons};

#[derive(Debug, Clone)]
struct NodeData {
    parent: Option<TreeNodeId>,
    children: Vec<TreeNodeId>,
    name: String,
    is_folder: bool,
}

#[derive(Debug, Default)]
struct TreeModel {
    roots: Vec<TreeNodeId>,
    nodes: HashMap<TreeNodeId, NodeData>,
}

impl TreeModel {
    fn is_ancestor(&self, ancestor: TreeNodeId, mut node: TreeNodeId) -> bool {
        if ancestor == node {
            return true;
        }
        while let Some(parent) = self.nodes.get(&node).and_then(|n| n.parent) {
            if parent == ancestor {
                return true;
            }
            node = parent;
        }
        false
    }

    fn remove_subtree(&mut self, id: TreeNodeId) {
        if let Some(data) = self.nodes.remove(&id) {
            if let Some(parent_id) = data.parent {
                if let Some(parent) = self.nodes.get_mut(&parent_id) {
                    parent.children.retain(|&c| c != id);
                }
            } else {
                self.roots.retain(|&r| r != id);
            }
            for child in data.children {
                self.remove_subtree_detached(child);
            }
        }
    }

    fn remove_subtree_detached(&mut self, id: TreeNodeId) {
        if let Some(data) = self.nodes.remove(&id) {
            for child in data.children {
                self.remove_subtree_detached(child);
            }
        }
    }

    fn insert(
        &mut self,
        id: TreeNodeId,
        parent: Option<TreeNodeId>,
        index: usize,
        name: String,
        is_folder: bool,
    ) {
        self.nodes.insert(
            id,
            NodeData {
                parent,
                children: Vec::new(),
                name,
                is_folder,
            },
        );
        if let Some(parent_id) = parent {
            if let Some(p) = self.nodes.get_mut(&parent_id) {
                let idx = index.min(p.children.len());
                p.children.insert(idx, id);
            }
        } else {
            let idx = index.min(self.roots.len());
            self.roots.insert(idx, id);
        }
    }

    fn total_count(&self) -> usize {
        self.nodes.len()
    }
}

#[derive(Debug, Clone)]
struct SubtreeSnapshot {
    name: String,
    is_folder: bool,
    expanded: bool,
    children: Vec<SubtreeSnapshot>,
}

pub struct TreeViewPage {
    window: Child<TabViewItem>,
    add_btn: Child<Button>,
    rename_btn: Child<Button>,
    delete_btn: Child<Button>,
    scroll_btn: Child<Button>,
    dnd_check: Child<CheckBox>,
    status_label: Child<Label>,
    tree: Child<TreeView>,
    ctx_menu: Child<PopupMenu>,
    ctx_add: Child<MenuItem>,
    ctx_rename: Child<MenuItem>,
    ctx_toggle: Child<MenuItem>,
    ctx_sep: Child<SeparatorMenuItem>,
    ctx_delete: Child<MenuItem>,
    model: Rc<RefCell<TreeModel>>,
    folder_icon: Option<Image>,
    leaf_icon: Option<Image>,
    deep_node: Option<TreeNodeId>,
    context_target: Option<TreeNodeId>,
    next_new_id: usize,
    rename_seq: usize,
    supported: bool,
}

#[derive(Debug)]
pub enum TreeViewPageMessage {
    AddChild,
    RenameSelected,
    DeleteSelected,
    ScrollDeep,
    ToggleDnd,
    TreeSelect(Option<TreeNodeId>),
    TreeExpand(TreeNodeId),
    TreeCollapse(TreeNodeId),
    TreeActivate(TreeNodeId),
    TreeContextMenu(Option<TreeNodeId>, Point),
    TreeDrop(TreeDropProposal),
    TreeKeyDown(KeyEvent),
    CtxAdd,
    CtxRename,
    CtxToggle,
    CtxDelete,
}

impl Component for TreeViewPage {
    type Error = Error;
    type Event = ();
    type Init<'a> = &'a TabView;
    type Message = TreeViewPageMessage;

    async fn init(tabview: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (tabview) => {
                text: "TreeView",
            },
            add_btn: Button = (&window) => {
                text: "Add Child",
            },
            rename_btn: Button = (&window) => {
                text: "Rename (F2)",
            },
            delete_btn: Button = (&window) => {
                text: "Delete (Del)",
            },
            scroll_btn: Button = (&window) => {
                text: "Scroll to #450",
            },
            dnd_check: CheckBox = (&window) => {
                text: "Drag & Drop",
                checked: true,
            },
            status_label: Label = (&window) => {
                text: "Drag folders/items to reparent or reorder. Hover 800ms over a collapsed folder to spring-load.",
            },
            tree: TreeView = (&window),
            ctx_menu: PopupMenu = (()),
            ctx_add: MenuItem = (&ctx_menu) => {
                text: "Add Child Folder",
            },
            ctx_rename: MenuItem = (&ctx_menu) => {
                text: "Rename",
            },
            ctx_toggle: MenuItem = (&ctx_menu) => {
                text: "Expand / Collapse",
            },
            ctx_sep: SeparatorMenuItem = (&ctx_menu),
            ctx_delete: MenuItem = (&ctx_menu) => {
                text: "Delete",
            },
        }

        let folder_icon = icons::open().ok();
        let leaf_icon = icons::github().ok();
        let model = Rc::new(RefCell::new(TreeModel::default()));
        let mut deep_node = None;
        let mut supported = true;

        // Build a 560-node nested hierarchy (10 Categories x 5 Collections x 10 Items).
        let mut counter = 0usize;
        'populate: for cat in 1..=10 {
            let cat_name = format!("Category {cat:02}");
            let cat_id = match tree.insert_node(None, usize::MAX, &cat_name, true) {
                Ok(id) => id,
                Err(err) => {
                    supported = false;
                    status_label
                        .set_text(format!("TreeView not supported on this backend: {err}"))?;
                    break 'populate;
                }
            };
            if let Some(icon) = &folder_icon {
                let _ = tree.set_node_icon(cat_id, Some(icon));
            }
            model
                .borrow_mut()
                .insert(cat_id, None, usize::MAX, cat_name, true);
            counter += 1;

            for col in 1..=5 {
                let col_name = format!("Collection {cat:02}.{col:02}");
                let col_id = tree.insert_node(Some(cat_id), usize::MAX, &col_name, true)?;
                if let Some(icon) = &folder_icon {
                    let _ = tree.set_node_icon(col_id, Some(icon));
                }
                model
                    .borrow_mut()
                    .insert(col_id, Some(cat_id), usize::MAX, col_name, true);
                counter += 1;

                for item in 1..=10 {
                    counter += 1;
                    let item_name = format!("Photo #{counter:03} ({cat:02}-{col:02}-{item:02})");
                    let item_id = tree.insert_node(Some(col_id), usize::MAX, &item_name, false)?;
                    if let Some(icon) = &leaf_icon {
                        let _ = tree.set_node_icon(item_id, Some(icon));
                    }
                    model
                        .borrow_mut()
                        .insert(item_id, Some(col_id), usize::MAX, item_name, false);
                    if counter == 450 {
                        deep_node = Some(item_id);
                    }
                }
            }
            if cat <= 2 {
                let _ = tree.expand(cat_id);
            }
        }

        if supported {
            let _ = tree.set_drag_enabled(true);
            tree.set_can_drag(|_id| true);
            let model_for_drop = model.clone();
            tree.set_can_drop(move |proposal: TreeDropProposal| {
                let m = model_for_drop.borrow();
                if let Some(target) = proposal.target {
                    if m.is_ancestor(proposal.source, target) {
                        return false;
                    }
                    if proposal.position == DropPosition::Into {
                        return m.nodes.get(&target).is_some_and(|node| node.is_folder);
                    }
                    true
                } else {
                    // Dropping onto empty space moves to root level.
                    proposal.position == DropPosition::Into
                }
            });
            status_label.set_text(format!(
                "Loaded {} nodes. Drag items to reorder/reparent (cycles & leaf-into rejected); \
                 right-click for menu.",
                model.borrow().total_count()
            ))?;
        }

        Ok(Self {
            window,
            add_btn,
            rename_btn,
            delete_btn,
            scroll_btn,
            dnd_check,
            status_label,
            tree,
            ctx_menu,
            ctx_add,
            ctx_rename,
            ctx_toggle,
            ctx_sep,
            ctx_delete,
            model,
            folder_icon,
            leaf_icon,
            deep_node,
            context_target: None,
            next_new_id: 1,
            rename_seq: 1,
            supported,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.add_btn => {
                ButtonEvent::Click => TreeViewPageMessage::AddChild,
            },
            self.rename_btn => {
                ButtonEvent::Click => TreeViewPageMessage::RenameSelected,
            },
            self.delete_btn => {
                ButtonEvent::Click => TreeViewPageMessage::DeleteSelected,
            },
            self.scroll_btn => {
                ButtonEvent::Click => TreeViewPageMessage::ScrollDeep,
            },
            self.dnd_check => {
                CheckBoxEvent::Click => TreeViewPageMessage::ToggleDnd,
            },
            self.status_label => {},
            self.tree => {
                TreeViewEvent::Select(id) => TreeViewPageMessage::TreeSelect(id),
                TreeViewEvent::Expand(id) => TreeViewPageMessage::TreeExpand(id),
                TreeViewEvent::Collapse(id) => TreeViewPageMessage::TreeCollapse(id),
                TreeViewEvent::Activate(id) => TreeViewPageMessage::TreeActivate(id),
                TreeViewEvent::ContextMenu(id, pos) => TreeViewPageMessage::TreeContextMenu(id, pos),
                TreeViewEvent::Drop(proposal) => TreeViewPageMessage::TreeDrop(proposal),
                TreeViewEvent::KeyDown(ev) => TreeViewPageMessage::TreeKeyDown(ev),
            },
            self.ctx_menu => {},
            self.ctx_add => {
                MenuItemEvent::Click => TreeViewPageMessage::CtxAdd,
            },
            self.ctx_rename => {
                MenuItemEvent::Click => TreeViewPageMessage::CtxRename,
            },
            self.ctx_toggle => {
                MenuItemEvent::Click => TreeViewPageMessage::CtxToggle,
            },
            self.ctx_sep => {},
            self.ctx_delete => {
                MenuItemEvent::Click => TreeViewPageMessage::CtxDelete,
            },
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.add_btn,
            self.rename_btn,
            self.delete_btn,
            self.scroll_btn,
            self.dnd_check,
            self.status_label,
            self.tree,
            self.ctx_menu,
            self.ctx_add,
            self.ctx_rename,
            self.ctx_toggle,
            self.ctx_sep,
            self.ctx_delete,
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        if !self.supported {
            return Ok(false);
        }
        match message {
            TreeViewPageMessage::AddChild => {
                let target = self.tree.selected()?;
                self.add_child_folder(target)?;
                Ok(true)
            }
            TreeViewPageMessage::RenameSelected => {
                if let Some(id) = self.tree.selected()? {
                    self.rename_node(id)?;
                    return Ok(true);
                }
                Ok(false)
            }
            TreeViewPageMessage::DeleteSelected => {
                if let Some(id) = self.tree.selected()? {
                    self.delete_node(id)?;
                    return Ok(true);
                }
                Ok(false)
            }
            TreeViewPageMessage::ScrollDeep => {
                if let Some(id) = self.deep_node
                    && self.model.borrow().nodes.contains_key(&id)
                {
                    // Expand ancestors first so the target node is visible.
                    let mut ancestors = Vec::new();
                    let mut cur = id;
                    while let Some(p) = self.model.borrow().nodes.get(&cur).and_then(|n| n.parent) {
                        ancestors.push(p);
                        cur = p;
                    }
                    for anc in ancestors.into_iter().rev() {
                        self.tree.expand(anc)?;
                    }
                    self.tree.select(Some(id))?;
                    self.tree.scroll_to(id)?;
                    let name = self.node_label(id);
                    self.status_label
                        .set_text(format!("Scrolled to '{name}' ({id:?})"))?;
                    return Ok(true);
                }
                self.status_label
                    .set_text("Node #450 was deleted or moved.")?;
                Ok(true)
            }
            TreeViewPageMessage::ToggleDnd => {
                let enabled = self.dnd_check.is_checked()?;
                self.tree.set_drag_enabled(enabled)?;
                self.status_label.set_text(format!(
                    "Drag & Drop {}",
                    if enabled { "enabled" } else { "disabled" }
                ))?;
                Ok(true)
            }
            TreeViewPageMessage::TreeSelect(id) => {
                let msg = match id {
                    Some(id) => format!("Selected '{}' ({id:?})", self.node_label(id)),
                    None => "Selection cleared".to_string(),
                };
                self.status_label.set_text(msg)?;
                Ok(true)
            }
            TreeViewPageMessage::TreeExpand(id) => {
                let label = self.node_label(id);
                self.status_label.set_text(format!("Expanded '{label}'"))?;
                Ok(true)
            }
            TreeViewPageMessage::TreeCollapse(id) => {
                let label = self.node_label(id);
                self.status_label.set_text(format!("Collapsed '{label}'"))?;
                Ok(true)
            }
            TreeViewPageMessage::TreeActivate(id) => {
                let label = self.node_label(id);
                self.status_label.set_text(format!("Activated '{label}'"))?;
                Ok(true)
            }
            TreeViewPageMessage::TreeContextMenu(node_opt, pos) => {
                self.context_target = node_opt;
                let has_target = node_opt.is_some();
                self.ctx_rename.set_enabled(has_target)?;
                self.ctx_toggle.set_enabled(has_target)?;
                self.ctx_delete.set_enabled(has_target)?;
                let target_desc = node_opt
                    .map(|id| self.node_label(id))
                    .unwrap_or_else(|| "<root>".to_string());
                self.status_label.set_text(format!(
                    "Context menu on '{target_desc}' at ({:.0}, {:.0})",
                    pos.x, pos.y
                ))?;
                let _ = self.ctx_menu.popup_on_widget(&*self.tree, pos);
                Ok(true)
            }
            TreeViewPageMessage::TreeDrop(proposal) => {
                self.apply_drop(proposal)?;
                Ok(true)
            }
            TreeViewPageMessage::TreeKeyDown(ev) => {
                match ev.code {
                    KeyCode::F(2) => {
                        if let Some(id) = self.tree.selected()? {
                            self.rename_node(id)?;
                            return Ok(true);
                        }
                    }
                    KeyCode::Delete => {
                        if let Some(id) = self.tree.selected()? {
                            self.delete_node(id)?;
                            return Ok(true);
                        }
                    }
                    _ => {
                        self.status_label
                            .set_text(format!("KeyDown: {:?} ({:?})", ev.code, ev.modifiers))?;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            TreeViewPageMessage::CtxAdd => {
                self.add_child_folder(self.context_target)?;
                Ok(true)
            }
            TreeViewPageMessage::CtxRename => {
                if let Some(id) = self.context_target {
                    self.rename_node(id)?;
                    return Ok(true);
                }
                Ok(false)
            }
            TreeViewPageMessage::CtxToggle => {
                if let Some(id) = self.context_target
                    && self.model.borrow().nodes.contains_key(&id)
                {
                    if self.tree.is_expanded(id)? {
                        self.tree.collapse(id)?;
                    } else {
                        self.tree.expand(id)?;
                    }
                    return Ok(true);
                }
                Ok(false)
            }
            TreeViewPageMessage::CtxDelete => {
                if let Some(id) = self.context_target {
                    self.delete_node(id)?;
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        let mut toolbar = layout! {
            Grid::from_str("auto,auto,auto,auto,auto,1*", "auto").unwrap(),
            self.add_btn => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
            self.rename_btn => { column: 1, row: 0, margin: Margin::new_all_same(4.0) },
            self.delete_btn => { column: 2, row: 0, margin: Margin::new_all_same(4.0) },
            self.scroll_btn => { column: 3, row: 0, margin: Margin::new_all_same(4.0) },
            self.dnd_check => { column: 4, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
        };
        let mut root = layout! {
            Grid::from_str("1*", "auto,auto,1*").unwrap(),
            toolbar => { column: 0, row: 0 },
            self.status_label => { column: 0, row: 1, margin: Margin::new(6.0, 2.0, 6.0, 4.0) },
            self.tree => { column: 0, row: 2, margin: Margin::new_all_same(6.0) },
        };
        root.set_size(csize)?;
        Ok(())
    }
}

impl TreeViewPage {
    fn node_label(&self, id: TreeNodeId) -> String {
        self.model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.name.clone())
            .unwrap_or_else(|| format!("{id:?}"))
    }

    fn add_child_folder(&mut self, target: Option<TreeNodeId>) -> Result<()> {
        // If target is a leaf, insert as a sibling under its parent instead.
        let parent = target.and_then(|id| {
            let m = self.model.borrow();
            let node = m.nodes.get(&id)?;
            if node.is_folder {
                Some(id)
            } else {
                node.parent
            }
        });
        let name = format!("New Folder {}", self.next_new_id);
        self.next_new_id += 1;
        let id = self.tree.insert_node(parent, usize::MAX, &name, true)?;
        if let Some(icon) = &self.folder_icon {
            let _ = self.tree.set_node_icon(id, Some(icon));
        }
        self.model
            .borrow_mut()
            .insert(id, parent, usize::MAX, name.clone(), true);
        if let Some(p) = parent {
            self.tree.expand(p)?;
        }
        self.tree.select(Some(id))?;
        self.tree.scroll_to(id)?;
        self.status_label.set_text(format!(
            "Added '{name}' (total: {} nodes)",
            self.model.borrow().total_count()
        ))?;
        Ok(())
    }

    fn rename_node(&mut self, id: TreeNodeId) -> Result<()> {
        let base = self
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.name.split(" [").next().unwrap_or(&n.name).to_string());
        let Some(base) = base else {
            return Ok(());
        };
        let new_name = format!("{base} [r{}]", self.rename_seq);
        self.rename_seq += 1;
        self.tree.set_node_text(id, &new_name)?;
        if let Some(node) = self.model.borrow_mut().nodes.get_mut(&id) {
            node.name = new_name.clone();
        }
        self.status_label
            .set_text(format!("Renamed node to '{new_name}'"))?;
        Ok(())
    }

    fn delete_node(&mut self, id: TreeNodeId) -> Result<()> {
        let name = self.node_label(id);
        if !self.model.borrow().nodes.contains_key(&id) {
            return Ok(());
        }
        self.tree.remove_node(id)?;
        self.model.borrow_mut().remove_subtree(id);
        if let Some(ct) = self.context_target
            && !self.model.borrow().nodes.contains_key(&ct)
        {
            self.context_target = None;
        }
        self.status_label.set_text(format!(
            "Deleted '{name}' (total: {} nodes)",
            self.model.borrow().total_count()
        ))?;
        Ok(())
    }

    fn snapshot_subtree(&self, id: TreeNodeId) -> Option<SubtreeSnapshot> {
        let (name, is_folder, children_ids) = {
            let m = self.model.borrow();
            let node = m.nodes.get(&id)?;
            (node.name.clone(), node.is_folder, node.children.clone())
        };
        let expanded = self.tree.is_expanded(id).unwrap_or(false);
        let children = children_ids
            .into_iter()
            .filter_map(|c| self.snapshot_subtree(c))
            .collect();
        Some(SubtreeSnapshot {
            name,
            is_folder,
            expanded,
            children,
        })
    }

    fn insert_subtree_nodes(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        snap: &SubtreeSnapshot,
        to_expand: &mut Vec<TreeNodeId>,
    ) -> Result<TreeNodeId> {
        let id = self
            .tree
            .insert_node(parent, index, &snap.name, snap.is_folder)?;
        if snap.is_folder {
            if let Some(icon) = &self.folder_icon {
                let _ = self.tree.set_node_icon(id, Some(icon));
            }
        } else if let Some(icon) = &self.leaf_icon {
            let _ = self.tree.set_node_icon(id, Some(icon));
        }
        self.model
            .borrow_mut()
            .insert(id, parent, index, snap.name.clone(), snap.is_folder);
        if snap.expanded {
            to_expand.push(id);
        }
        for child in &snap.children {
            self.insert_subtree_nodes(Some(id), usize::MAX, child, to_expand)?;
        }
        Ok(id)
    }

    fn apply_drop(&mut self, proposal: TreeDropProposal) -> Result<()> {
        {
            let m = self.model.borrow();
            if !m.nodes.contains_key(&proposal.source) {
                return Ok(());
            }
            if let Some(target) = proposal.target {
                if !m.nodes.contains_key(&target) || m.is_ancestor(proposal.source, target) {
                    return Ok(());
                }
                if proposal.position == DropPosition::Into
                    && !m.nodes.get(&target).is_some_and(|n| n.is_folder)
                {
                    return Ok(());
                }
            }
        }

        let target_name = proposal
            .target
            .map(|t| self.node_label(t))
            .unwrap_or_else(|| "<root>".to_string());
        let Some(snapshot) = self.snapshot_subtree(proposal.source) else {
            return Ok(());
        };

        // Remove source first so sibling index computation matches the post-removal
        // list.
        self.tree.remove_node(proposal.source)?;
        self.model.borrow_mut().remove_subtree(proposal.source);
        if let Some(ct) = self.context_target
            && !self.model.borrow().nodes.contains_key(&ct)
        {
            self.context_target = None;
        }

        let (new_parent, new_index) = {
            let m = self.model.borrow();
            match proposal.target {
                None => (None, m.roots.len()),
                Some(target) => match proposal.position {
                    DropPosition::Into => {
                        let count = m.nodes.get(&target).map(|n| n.children.len()).unwrap_or(0);
                        (Some(target), count)
                    }
                    DropPosition::Before | DropPosition::After => {
                        let parent = m.nodes.get(&target).and_then(|n| n.parent);
                        let siblings = match parent {
                            Some(p) => m
                                .nodes
                                .get(&p)
                                .map(|n| n.children.as_slice())
                                .unwrap_or(&[]),
                            None => m.roots.as_slice(),
                        };
                        let target_idx = siblings
                            .iter()
                            .position(|&c| c == target)
                            .unwrap_or(siblings.len());
                        let idx = if proposal.position == DropPosition::Before {
                            target_idx
                        } else {
                            target_idx + 1
                        };
                        (parent, idx)
                    }
                },
            }
        };

        let mut to_expand = Vec::new();
        let new_id = self.insert_subtree_nodes(new_parent, new_index, &snapshot, &mut to_expand)?;
        // Expand target parent BEFORE expanding descendants so AppKit
        // NSOutlineView preserves nested expanded state.
        if proposal.position == DropPosition::Into
            && let Some(target) = proposal.target
        {
            let _ = self.tree.expand(target);
        }
        for id in to_expand {
            let _ = self.tree.expand(id);
        }
        let _ = self.tree.select(Some(new_id));
        let _ = self.tree.scroll_to(new_id);
        self.status_label.set_text(format!(
            "Dropped '{}' ({:?} '{}')",
            snapshot.name, proposal.position, target_name
        ))?;
        Ok(())
    }
}
