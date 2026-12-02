use std::rc::Rc;

use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId};

use crate::{
    Error, Image, Result, Widget,
    registry::{self, StubTreeNode, TreeViewState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct TreeView {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::TreeView,
            Some(parent_id),
            true,
            WidgetExtra::TreeView(TreeViewState::default()),
        );
        Ok(Self { handle })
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
        registry::set_focus(Some(self.handle.id));
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.handle.record.borrow().focused)
    }

    pub fn insert_node(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        text: impl AsRef<str>,
        expandable: bool,
    ) -> Result<TreeNodeId> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        if let Some(pid) = parent
            && !tv.nodes.contains_key(&pid)
        {
            return Err(Error::InvalidHandle);
        }
        let id = TreeNodeId(tv.next_node_id);
        tv.next_node_id += 1;
        tv.nodes.insert(
            id,
            StubTreeNode {
                id,
                parent,
                children: Vec::new(),
                text: text.as_ref().to_string(),
                expandable,
                expanded: false,
                has_icon: false,
            },
        );
        if let Some(pid) = parent {
            let pnode = tv.nodes.get_mut(&pid).expect("parent verified");
            pnode.expandable = true;
            let idx = index.min(pnode.children.len());
            pnode.children.insert(idx, id);
        } else {
            let idx = index.min(tv.roots.len());
            tv.roots.insert(idx, id);
        }
        Ok(id)
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.remove_subtree(id)
    }

    pub fn clear(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.roots.clear();
        tv.nodes.clear();
        tv.selected = None;
        Ok(())
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::TreeView(tv) = &rec.extra else {
            unreachable!();
        };
        tv.nodes
            .get(&id)
            .map(|n| n.text.clone())
            .ok_or(Error::InvalidHandle)
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        let node = tv.nodes.get_mut(&id).ok_or(Error::InvalidHandle)?;
        node.text = text.as_ref().to_string();
        Ok(())
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        let node = tv.nodes.get_mut(&id).ok_or(Error::InvalidHandle)?;
        node.has_icon = icon.is_some();
        Ok(())
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        let node = tv.nodes.get_mut(&id).ok_or(Error::InvalidHandle)?;
        if node.expandable || !node.children.is_empty() {
            node.expanded = true;
        }
        Ok(())
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        let node = tv.nodes.get_mut(&id).ok_or(Error::InvalidHandle)?;
        node.expanded = false;
        Ok(())
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::TreeView(tv) = &rec.extra else {
            unreachable!();
        };
        tv.nodes
            .get(&id)
            .map(|n| n.expanded)
            .ok_or(Error::InvalidHandle)
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::TreeView(tv) = &rec.extra else {
            unreachable!();
        };
        Ok(tv.selected)
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        if let Some(nid) = id
            && !tv.nodes.contains_key(&nid)
        {
            return Err(Error::InvalidHandle);
        }
        tv.selected = id;
        Ok(())
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        if !tv.nodes.contains_key(&id) {
            return Err(Error::InvalidHandle);
        }
        let mut cur = tv.nodes.get(&id).and_then(|n| n.parent);
        while let Some(pid) = cur {
            if let Some(parent) = tv.nodes.get_mut(&pid) {
                parent.expanded = true;
                cur = parent.parent;
            } else {
                break;
            }
        }
        tv.last_scrolled_to = Some(id);
        Ok(())
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        if !pos.x.is_finite() || !pos.y.is_finite() || pos.x < 0.0 || pos.y < 0.0 {
            return Ok(None);
        }
        let rec = self.handle.record.borrow();
        let WidgetExtra::TreeView(tv) = &rec.extra else {
            unreachable!();
        };
        let row = (pos.y / TreeViewState::ROW_HEIGHT).floor() as usize;
        Ok(tv.visible_rows().get(row).copied())
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::TreeView(tv) = &rec.extra else {
            unreachable!();
        };
        Ok(tv.drag_enabled)
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.drag_enabled = enabled;
        Ok(())
    }

    pub async fn wait_select(&self) -> Option<TreeNodeId> {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_select.clone()
        };
        sig.wait().await
    }

    pub async fn wait_expand(&self) -> TreeNodeId {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_expand.clone()
        };
        sig.wait().await
    }

    pub async fn wait_collapse(&self) -> TreeNodeId {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_collapse.clone()
        };
        sig.wait().await
    }

    pub async fn wait_activate(&self) -> TreeNodeId {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_activate.clone()
        };
        sig.wait().await
    }

    pub async fn wait_context_menu(&self) -> (Option<TreeNodeId>, Point) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_context_menu.clone()
        };
        sig.wait().await
    }

    pub async fn wait_drop(&self) -> TreeDropProposal {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_drop.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::TreeView(tv) = &rec.extra else {
                unreachable!();
            };
            tv.on_key_down.clone()
        };
        sig.wait().await
    }
}

impl TreeView {
    pub fn set_can_drag(&mut self, f: impl Fn(TreeNodeId) -> bool + 'static) {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.can_drag = Some(Rc::new(f));
    }

    pub fn set_can_drop(&mut self, f: impl Fn(TreeDropProposal) -> bool + 'static) {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::TreeView(tv) = &mut rec.extra else {
            unreachable!();
        };
        tv.can_drop = Some(Rc::new(f));
    }
}

winio_handle::impl_as_widget!(TreeView, handle);
