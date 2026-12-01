use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    Enable, Failable, Focusable, KeyEvent, Layoutable, Measurement, Point, Rect, Size, ToolTip,
    TreeDropProposal, TreeNodeId, Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
    ui::Image,
};

/// A native hierarchical tree widget supporting expand/collapse, single
/// selection, node icons, context menus, keyboard navigation, and synchronous
/// drag-and-drop validation.
#[derive(Debug)]
pub struct TreeView {
    widget: sys::TreeView,
}

impl Failable for TreeView {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for TreeView {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Focusable for TreeView {
    fn focus(&mut self) -> Result<()>;

    fn is_focused(&self) -> Result<bool>;
}

#[inherit_methods(from = "self.widget")]
impl TreeView {
    /// Insert a new node under `parent` (or at root level when `parent` is
    /// `None`) at child `index`, returning its [`TreeNodeId`].
    ///
    /// If `index` exceeds the current number of children under `parent`, the
    /// node is appended at the end. When `expandable` is `true`, the platform
    /// may show a disclosure indicator even before child nodes are inserted so
    /// the caller can populate children lazily on [`TreeViewEvent::Expand`].
    ///
    /// ## Platform specific
    /// * WinUI: Returns `E_NOTIMPL` until `winio-winui3` binds
    ///   `Microsoft.UI.Xaml.Controls.TreeView`.
    pub fn insert_node(
        &mut self,
        parent: Option<TreeNodeId>,
        index: usize,
        text: impl AsRef<str>,
        expandable: bool,
    ) -> Result<TreeNodeId>;

    /// Remove the node `id` and its entire descendant subtree.
    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()>;

    /// Remove all nodes from the tree.
    pub fn clear(&mut self) -> Result<()>;

    /// Get the display text of node `id`.
    pub fn node_text(&self, id: TreeNodeId) -> Result<String>;

    /// Set the display text of node `id`.
    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()>;

    /// Set or clear the optional icon displayed beside node `id`.
    ///
    /// ## Platform specific
    /// * Win32: Uses a per-tree `HIMAGELIST` scaled to the window DPI.
    /// * Qt: Converts the [`Image`] into a `QIcon` on the `QTreeWidgetItem`.
    /// * GTK: Updates the row's `gtk4::Image` icon widget.
    /// * AppKit: Displays the [`Image`] inside the outline row's cell view.
    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        self.widget.set_node_icon(id, icon.map(|img| &img.0))
    }

    /// Programmatically expand node `id`.
    ///
    /// Does not emit [`TreeViewEvent::Expand`].
    pub fn expand(&mut self, id: TreeNodeId) -> Result<()>;

    /// Programmatically collapse node `id`.
    ///
    /// Does not emit [`TreeViewEvent::Collapse`].
    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()>;

    /// Returns whether node `id` is currently expanded.
    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool>;

    /// Returns the currently selected node, or `None` if no node is selected.
    pub fn selected(&self) -> Result<Option<TreeNodeId>>;

    /// Programmatically select node `id`, or clear selection when `None`.
    ///
    /// Does not emit [`TreeViewEvent::Select`].
    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()>;

    /// Scroll the tree so that node `id` is visible in the viewport.
    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()>;

    /// Hit-test a widget-local logical position and return the node under it,
    /// if any.
    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>>;

    /// Returns whether internal drag-and-drop is enabled on this tree.
    pub fn is_drag_enabled(&self) -> Result<bool>;

    /// Enable or disable internal drag-and-drop on this tree.
    ///
    /// ## Platform specific
    /// * Win32: Handles `TVN_BEGINDRAGW` with an 8px drag threshold, 800ms
    ///   spring-load expand timer, 50ms edge-autoscroll timer, and live
    ///   `TVM_SETINSERTMARK` / drop-target feedback.
    /// * Qt: Enables `QAbstractItemView::DragDrop` with
    ///   `setAutoExpandDelay(800)` and `setAutoScroll(true)`, delegating final
    ///   moves to Rust via [`TreeViewEvent::Drop`].
    /// * AppKit: Uses native `NSOutlineView` drag-and-drop (`validateDrop` /
    ///   `acceptDrop`) with native spring-load expand and autoscroll.
    /// * GTK: Uses `gtk4::DragSource` / `gtk4::DropTarget` with 800ms
    ///   spring-load timeout and edge autoscroll.
    /// * UIKit / Android: Drag-and-drop is a no-op on touch-first mobile
    ///   backends.
    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()>;

    /// Register a synchronous predicate invoked when the user begins dragging
    /// a node. Returning `false` prevents the drag from starting.
    pub fn set_can_drag(&mut self, f: impl Fn(TreeNodeId) -> bool + 'static);

    /// Register a synchronous predicate invoked during drag-over to accept or
    /// reject a proposed drop target (e.g., to reject dropping a folder into
    /// its own descendant).
    pub fn set_can_drop(&mut self, f: impl Fn(TreeDropProposal) -> bool + 'static);
}

#[inherit_methods(from = "self.widget")]
impl Visible for TreeView {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Enable for TreeView {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for TreeView {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events emitted by [`TreeView`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum TreeViewEvent {
    /// The selected node changed.
    Select(Option<TreeNodeId>),
    /// A node was expanded by the user.
    Expand(TreeNodeId),
    /// A node was collapsed by the user.
    Collapse(TreeNodeId),
    /// A node was activated (double-click or Enter).
    Activate(TreeNodeId),
    /// The user requested a context menu over an optional node at a
    /// widget-local logical position.
    ContextMenu(Option<TreeNodeId>, Point),
    /// The user completed a validated drag-and-drop operation.
    ///
    /// The tree does not automatically mutate its hierarchy on drop so that
    /// the owning component remains the single source of truth.
    Drop(TreeDropProposal),
    /// A key was pressed while the tree view had keyboard focus.
    KeyDown(KeyEvent),
}

/// Messages handled by [`TreeView`].
#[derive(Debug)]
#[non_exhaustive]
pub enum TreeViewMessage {
    /// Set the bounding rectangle.
    SetRect(Rect),
    /// Set visibility.
    SetVisible(bool),
    /// Set enabled state.
    SetEnabled(bool),
    /// Set tooltip text.
    SetTooltip(String),
    /// Request keyboard focus.
    Focus,
    /// Remove all nodes.
    Clear,
    /// Remove a node and its descendants.
    RemoveNode(TreeNodeId),
    /// Update a node's display text.
    SetNodeText {
        /// Node identifier.
        id: TreeNodeId,
        /// New display text.
        text: String,
    },
    /// Programmatically expand a node.
    Expand(TreeNodeId),
    /// Programmatically collapse a node.
    Collapse(TreeNodeId),
    /// Programmatically set the selected node.
    Select(Option<TreeNodeId>),
    /// Scroll a node into view.
    ScrollTo(TreeNodeId),
    /// Enable or disable internal drag-and-drop.
    SetDragEnabled(bool),
}

impl Component for TreeView {
    type Error = Error;
    type Event = TreeViewEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = TreeViewMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::TreeView::new(init)?;
        Ok(Self { widget })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let fut_select = async {
            loop {
                let id = self.widget.wait_select().await;
                sender.output(TreeViewEvent::Select(id));
            }
        };
        let fut_expand = async {
            loop {
                let id = self.widget.wait_expand().await;
                sender.output(TreeViewEvent::Expand(id));
            }
        };
        let fut_collapse = async {
            loop {
                let id = self.widget.wait_collapse().await;
                sender.output(TreeViewEvent::Collapse(id));
            }
        };
        let fut_activate = async {
            loop {
                let id = self.widget.wait_activate().await;
                sender.output(TreeViewEvent::Activate(id));
            }
        };
        let fut_context_menu = async {
            loop {
                let (id, pos) = self.widget.wait_context_menu().await;
                sender.output(TreeViewEvent::ContextMenu(id, pos));
            }
        };
        let fut_drop = async {
            loop {
                let proposal = self.widget.wait_drop().await;
                sender.output(TreeViewEvent::Drop(proposal));
            }
        };
        let fut_key_down = async {
            loop {
                let ev = self.widget.wait_key_down().await;
                sender.output(TreeViewEvent::KeyDown(ev));
            }
        };
        futures_util::join!(
            fut_select,
            fut_expand,
            fut_collapse,
            fut_activate,
            fut_context_menu,
            fut_drop,
            fut_key_down,
        )
        .0
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            TreeViewMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            TreeViewMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            TreeViewMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            TreeViewMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            TreeViewMessage::Focus => {
                self.focus()?;
                Ok(false)
            }
            TreeViewMessage::Clear => {
                self.clear()?;
                Ok(true)
            }
            TreeViewMessage::RemoveNode(id) => {
                self.remove_node(id)?;
                Ok(true)
            }
            TreeViewMessage::SetNodeText { id, text } => {
                self.set_node_text(id, text)?;
                Ok(true)
            }
            TreeViewMessage::Expand(id) => {
                self.expand(id)?;
                Ok(false)
            }
            TreeViewMessage::Collapse(id) => {
                self.collapse(id)?;
                Ok(false)
            }
            TreeViewMessage::Select(id) => {
                self.select(id)?;
                Ok(false)
            }
            TreeViewMessage::ScrollTo(id) => {
                self.scroll_to(id)?;
                Ok(false)
            }
            TreeViewMessage::SetDragEnabled(enabled) => {
                self.set_drag_enabled(enabled)?;
                Ok(false)
            }
        }
    }
}

winio_handle::impl_as_widget!(TreeView, widget);
