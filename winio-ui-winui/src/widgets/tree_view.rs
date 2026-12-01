use inherit_methods_macro::inherit_methods;
use windows::Win32::Foundation::E_NOTIMPL;
use windows_core::Interface;
use winio_handle::AsContainer;
use winio_primitive::{KeyEvent, Measurement, Point, Size, TreeDropProposal, TreeNodeId};
use winui3::Microsoft::UI::Xaml::Controls as MUXC;

use crate::{Image, Result, Widget};

/// WinUI tree view placeholder.
///
/// `winio-winui3` 0.7.0-alpha.8 does not currently bind
/// `Microsoft.UI.Xaml.Controls.TreeView`, `TreeViewNode`, `TreeViewItem`, or
/// their selection/expansion/drag-and-drop event args.
#[derive(Debug)]
pub struct TreeView {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let canvas = MUXC::Canvas::new()?;
        Ok(Self {
            handle: Widget::new(parent, canvas.cast()?)?,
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
        Err(E_NOTIMPL.into())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(false)
    }

    pub fn insert_node(
        &mut self,
        _parent: Option<TreeNodeId>,
        _index: usize,
        _text: impl AsRef<str>,
        _expandable: bool,
    ) -> Result<TreeNodeId> {
        Err(E_NOTIMPL.into())
    }

    pub fn remove_node(&mut self, _id: TreeNodeId) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn clear(&mut self) -> Result<()> {
        Ok(())
    }

    pub fn node_text(&self, _id: TreeNodeId) -> Result<String> {
        Err(E_NOTIMPL.into())
    }

    pub fn set_node_text(&mut self, _id: TreeNodeId, _text: impl AsRef<str>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn set_node_icon(&mut self, _id: TreeNodeId, _icon: Option<&Image>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn expand(&mut self, _id: TreeNodeId) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn collapse(&mut self, _id: TreeNodeId) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn is_expanded(&self, _id: TreeNodeId) -> Result<bool> {
        Err(E_NOTIMPL.into())
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        Ok(None)
    }

    pub fn select(&mut self, _id: Option<TreeNodeId>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn scroll_to(&mut self, _id: TreeNodeId) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn hit_test(&self, _pos: Point) -> Result<Option<TreeNodeId>> {
        Ok(None)
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(false)
    }

    pub fn set_drag_enabled(&mut self, _enabled: bool) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub async fn wait_select(&self) -> Option<TreeNodeId> {
        std::future::pending().await
    }

    pub async fn wait_expand(&self) -> TreeNodeId {
        std::future::pending().await
    }

    pub async fn wait_collapse(&self) -> TreeNodeId {
        std::future::pending().await
    }

    pub async fn wait_activate(&self) -> TreeNodeId {
        std::future::pending().await
    }

    pub async fn wait_context_menu(&self) -> (Option<TreeNodeId>, Point) {
        std::future::pending().await
    }

    pub async fn wait_drop(&self) -> TreeDropProposal {
        std::future::pending().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        std::future::pending().await
    }
}

impl TreeView {
    pub fn set_can_drag(&mut self, _f: impl Fn(TreeNodeId) -> bool + 'static) {}

    pub fn set_can_drop(&mut self, _f: impl Fn(TreeDropProposal) -> bool + 'static) {}
}

winio_handle::impl_as_widget!(TreeView, handle);
