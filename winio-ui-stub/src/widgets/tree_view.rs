use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId};

use crate::{Image, Result, Widget, not_impl, not_impl_fut};

#[derive(Debug)]
pub struct TreeView {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(_parent: impl AsContainer) -> Result<Self> {
        not_impl()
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
        not_impl()
    }

    pub fn is_focused(&self) -> Result<bool> {
        not_impl()
    }

    pub fn insert_node(
        &mut self,
        _parent: Option<TreeNodeId>,
        _index: usize,
        _text: impl AsRef<str>,
        _expandable: bool,
    ) -> Result<TreeNodeId> {
        not_impl()
    }

    pub fn remove_node(&mut self, _id: TreeNodeId) -> Result<()> {
        not_impl()
    }

    pub fn clear(&mut self) -> Result<()> {
        not_impl()
    }

    pub fn node_text(&self, _id: TreeNodeId) -> Result<String> {
        not_impl()
    }

    pub fn set_node_text(&mut self, _id: TreeNodeId, _text: impl AsRef<str>) -> Result<()> {
        not_impl()
    }

    pub fn set_node_icon(&mut self, _id: TreeNodeId, _icon: Option<&Image>) -> Result<()> {
        not_impl()
    }

    pub fn expand(&mut self, _id: TreeNodeId) -> Result<()> {
        not_impl()
    }

    pub fn collapse(&mut self, _id: TreeNodeId) -> Result<()> {
        not_impl()
    }

    pub fn is_expanded(&self, _id: TreeNodeId) -> Result<bool> {
        not_impl()
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        not_impl()
    }

    pub fn select(&mut self, _id: Option<TreeNodeId>) -> Result<()> {
        not_impl()
    }

    pub fn scroll_to(&mut self, _id: TreeNodeId) -> Result<()> {
        not_impl()
    }

    pub fn hit_test(&self, _pos: Point) -> Result<Option<TreeNodeId>> {
        not_impl()
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        not_impl()
    }

    pub fn set_drag_enabled(&mut self, _enabled: bool) -> Result<()> {
        not_impl()
    }

    pub async fn wait_select(&self) -> Option<TreeNodeId> {
        not_impl_fut().await
    }

    pub async fn wait_expand(&self) -> TreeNodeId {
        not_impl_fut().await
    }

    pub async fn wait_collapse(&self) -> TreeNodeId {
        not_impl_fut().await
    }

    pub async fn wait_activate(&self) -> TreeNodeId {
        not_impl_fut().await
    }

    pub async fn wait_context_menu(&self) -> (Option<TreeNodeId>, Point) {
        not_impl_fut().await
    }

    pub async fn wait_drop(&self) -> TreeDropProposal {
        not_impl_fut().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        not_impl_fut().await
    }
}

impl TreeView {
    pub fn set_can_drag(&mut self, _f: impl Fn(TreeNodeId) -> bool + 'static) {
        not_impl()
    }

    pub fn set_can_drop(&mut self, _f: impl Fn(TreeDropProposal) -> bool + 'static) {
        not_impl()
    }
}

winio_handle::impl_as_widget!(TreeView, handle);
