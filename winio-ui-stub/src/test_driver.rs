//! Synthetic event driver and inspection helpers for the headless stub backend.
//!
//! Use these helpers in automated integration tests (`--no-default-features
//! --features stub`) to locate widgets, inspect rendered state, inject user
//! input events, and mock native dialogs without a display server.

use std::ffi::OsString;

use winio_handle::{AsContainer, AsMenuContainer, AsMenuItem, AsToolBarItem, AsWidget, AsWindow};
use winio_primitive::{
    Color, ColorTheme, CursorShape, DataEntry, KeyEvent, MessageBoxResponse, Monitor, MouseEvent,
    MouseMoveEvent, MouseWheelEvent, Orient, Point, Rect, Size, StandardMenuItem, SystemColors,
    TreeDropProposal, TreeNodeId,
};

pub use crate::registry::{
    DrawOp, FileBoxInvocation, MenuKind, MessageBoxInvocation, ToolBarKind, WidgetKind,
};
use crate::{
    Data,
    registry::{self, SplitterState, WidgetExtra},
};

/// Opaque handle identifier for a headless stub widget, window, container, or
/// menu item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StubId(pub usize);

/// Extract the [`StubId`] of any stub widget.
pub fn widget_id(w: impl AsWidget) -> StubId {
    StubId(w.as_widget().as_stub())
}

/// Extract the [`StubId`] of any stub window or dialog.
pub fn window_id(w: impl AsWindow) -> StubId {
    StubId(w.as_window().as_stub())
}

/// Extract the [`StubId`] of any stub container.
pub fn container_id(c: impl AsContainer) -> StubId {
    StubId(c.as_container().as_stub())
}

/// Extract the [`StubId`] of any stub menu item.
pub fn menu_item_id(m: impl AsMenuItem) -> StubId {
    StubId(m.as_menu_item().as_stub())
}

/// Extract the [`StubId`] of any stub menu container (`MenuBarItem`,
/// `PopupMenu`, `PopupMenuItem`, etc.).
pub fn menu_container_id(m: impl AsMenuContainer) -> StubId {
    StubId(m.as_menu_container().as_stub())
}

/// Extract the [`StubId`] of any stub toolbar item.
pub fn tool_bar_item_id(t: impl AsToolBarItem) -> StubId {
    StubId(t.as_tool_bar_item().as_stub())
}

/// Find the first live toolbar item matching `text`.
pub fn find_tool_bar_item_by_text(text: &str) -> Option<StubId> {
    registry::with_registry(|r| {
        r.toolbar_order.iter().find_map(|&id| {
            let rc = r.get_toolbar(id)?;
            (rc.borrow().text == text).then_some(StubId(id))
        })
    })
}

/// Simulate clicking a toolbar item (`ToolBarButton`, `ToolBarCheckBox`, or
/// `ToolBarRadioButton`).
pub fn click_tool_bar_item(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_toolbar(id.0)) else {
        return false;
    };
    let (sig, radio_parent) = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let mut radio_parent = None;
        match rec.kind {
            ToolBarKind::CheckBox => {
                rec.checked = !rec.checked;
            }
            ToolBarKind::RadioButton => {
                rec.checked = true;
                radio_parent = rec.parent;
            }
            ToolBarKind::Button => {}
            _ => return false,
        }
        (rec.on_click.clone(), radio_parent)
    };
    if let Some(parent_id) = radio_parent {
        registry::uncheck_adjacent_radio_toolbar_items(parent_id, id.0);
    }
    sig.push(());
    true
}

/// Reset all thread-local headless stub state (theme, scale factor, monitors,
/// clipboard, quit guard, mock dialog queues, and widget/menu/toolbar tables).
///
/// Call this at the beginning of each test for full isolation.
pub fn reset() {
    registry::with_registry_mut(|r| r.reset());
}

/// Return all live widgets of the specified [`WidgetKind`] in creation order.
pub fn find_widgets_by_kind(kind: WidgetKind) -> Vec<StubId> {
    registry::with_registry(|r| {
        r.widget_order
            .iter()
            .filter_map(|&id| {
                let rc = r.get_widget(id)?;
                (rc.borrow().kind == kind).then_some(StubId(id))
            })
            .collect()
    })
}

/// Find the first live widget whose text equals `text`.
pub fn find_widget_by_text(text: &str) -> Option<StubId> {
    registry::with_registry(|r| {
        r.widget_order.iter().find_map(|&id| {
            let rc = r.get_widget(id)?;
            (rc.borrow().text == text).then_some(StubId(id))
        })
    })
}

/// Find the first live widget matching both `kind` and `text`.
pub fn find_widget(kind: WidgetKind, text: &str) -> Option<StubId> {
    registry::with_registry(|r| {
        r.widget_order.iter().find_map(|&id| {
            let rc = r.get_widget(id)?;
            let rec = rc.borrow();
            (rec.kind == kind && rec.text == text).then_some(StubId(id))
        })
    })
}

/// Find the first live menu item matching `text`.
pub fn find_menu_item_by_text(text: &str) -> Option<StubId> {
    registry::with_registry(|r| {
        r.menu_order.iter().find_map(|&id| {
            let rc = r.get_menu(id)?;
            (rc.borrow().text == text).then_some(StubId(id))
        })
    })
}

/// Query the text of a live widget.
pub fn widget_text(id: StubId) -> Option<String> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    Some(rc.borrow().text.clone())
}

/// Query whether a live widget is visible.
pub fn widget_visible(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    Some(rc.borrow().visible)
}

/// Query whether a live widget is enabled.
pub fn widget_enabled(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    Some(rc.borrow().enabled)
}

/// Query the logical bounding rectangle of a live widget.
pub fn widget_rect(id: StubId) -> Option<Rect> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    Some(Rect::new(rec.loc, rec.size))
}

/// Query the [`winio_primitive::ButtonStyle`] of a `Button` or `ToggleButton`.
pub fn button_style(id: StubId) -> Option<winio_primitive::ButtonStyle> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Button { style, .. } => Some(*style),
        _ => None,
    }
}

/// Query whether a `ToggleButton`, `CheckBox`, or `RadioButton` is checked.
pub fn widget_checked(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Button { checked, .. } => Some(*checked),
        _ => None,
    }
}

/// Query whether a live widget currently holds keyboard focus.
pub fn widget_focused(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    Some(rc.borrow().focused)
}

/// Query the current [`CursorShape`] set on a `Canvas` or `WgpuCanvas`.
pub fn canvas_cursor(id: StubId) -> Option<CursorShape> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => Some(c.cursor),
        #[cfg(feature = "wgpu")]
        WidgetExtra::WgpuCanvas(c, _) => Some(c.cursor),
        _ => None,
    }
}

/// Query whether mouse capture is active on a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_captured(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => Some(c.mouse_captured),
        #[cfg(feature = "wgpu")]
        WidgetExtra::WgpuCanvas(c, _) => Some(c.mouse_captured),
        _ => None,
    }
}

/// Return a snapshot of the recorded [`DrawOp`] list from the latest paint
/// frame on a `Canvas`.
pub fn canvas_draw_ops(id: StubId) -> Vec<DrawOp> {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return Vec::new();
    };
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => c.draw_ops.clone(),
        _ => Vec::new(),
    }
}

/// Return the merged accessibility nodes currently published on a `Canvas`.
#[cfg(feature = "accessibility")]
pub fn canvas_a11y_nodes(id: StubId) -> Vec<(accesskit::NodeId, accesskit::Node)> {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return Vec::new();
    };
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => c
            .a11y_nodes
            .iter()
            .map(|(nid, node)| (*nid, node.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Return the currently focused accessibility node ID on a `Canvas`, if any.
#[cfg(feature = "accessibility")]
pub fn canvas_a11y_focus(id: StubId) -> Option<accesskit::NodeId> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => c.a11y_focus,
        _ => None,
    }
}

/// Return the root accessibility node ID published on a `Canvas`, if any.
#[cfg(feature = "accessibility")]
pub fn canvas_a11y_root(id: StubId) -> Option<accesskit::NodeId> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Canvas(c) => c.a11y_root,
        _ => None,
    }
}

/// Snapshot of a node currently present in a stub `TreeView`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNodeSnapshot {
    /// Node identifier.
    pub id: TreeNodeId,
    /// Parent node identifier, or `None` for top-level nodes.
    pub parent: Option<TreeNodeId>,
    /// Display text of the node.
    pub text: String,
    /// Whether the node is currently expanded.
    pub expanded: bool,
}

/// Return snapshots of all nodes currently in a stub `TreeView` in
/// deterministic pre-order hierarchical traversal order.
pub fn tree_nodes(id: StubId) -> Vec<TreeNodeSnapshot> {
    fn collect_subtree(
        tv: &crate::registry::TreeViewState,
        nid: TreeNodeId,
        out: &mut Vec<TreeNodeSnapshot>,
    ) {
        if let Some(n) = tv.nodes.get(&nid) {
            out.push(TreeNodeSnapshot {
                id: n.id,
                parent: n.parent,
                text: n.text.clone(),
                expanded: n.expanded,
            });
            for &child in &n.children {
                collect_subtree(tv, child, out);
            }
        }
    }

    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return Vec::new();
    };
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::TreeView(tv) => {
            let mut out = Vec::with_capacity(tv.nodes.len());
            for &root in &tv.roots {
                collect_subtree(tv, root, &mut out);
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Query the currently selected node in a stub `TreeView`.
pub fn tree_selected(id: StubId) -> Option<TreeNodeId> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::TreeView(tv) => tv.selected,
        _ => None,
    }
}

/// Query the last node passed to `TreeView::scroll_to`.
pub fn tree_last_scrolled_to(id: StubId) -> Option<TreeNodeId> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::TreeView(tv) => tv.last_scrolled_to,
        _ => None,
    }
}

/// Query whether a `Popover` is currently shown.
pub fn popover_is_shown(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::Popover(p) => Some(p.shown),
        _ => None,
    }
}

/// Query whether a `PopupMenu` is currently shown.
pub fn popup_menu_is_shown(id: StubId) -> Option<bool> {
    let rc = registry::with_registry(|r| r.get_menu(id.0))?;
    Some(rc.borrow().is_shown)
}

/// Query the anchor position where a `PopupMenu` was last opened.
pub fn popup_menu_pos(id: StubId) -> Option<Point> {
    let rc = registry::with_registry(|r| r.get_menu(id.0))?;
    rc.borrow().popup_pos
}

/// Simulate clicking a `Button`, `ToggleButton`, `CheckBox`, `RadioButton`, or
/// `LinkLabel`.
///
/// For `ToggleButton` and `CheckBox`, flips `checked`; for `RadioButton`, sets
/// `checked = true`. Disabled widgets ignore the click and return `false`.
pub fn click_button(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let kind = rec.kind;
        match &mut rec.extra {
            WidgetExtra::Button {
                checked, on_click, ..
            } => {
                match kind {
                    WidgetKind::ToggleButton | WidgetKind::CheckBox => {
                        *checked = !*checked;
                    }
                    WidgetKind::RadioButton => {
                        *checked = true;
                    }
                    _ => {}
                }
                on_click.clone()
            }
            WidgetExtra::LinkLabel(l) => l.on_click.clone(),
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate typing new text into an `Edit` or `TextBox` and firing its change
/// event.
pub fn set_edit_text(id: StubId, text: impl AsRef<str>) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let sig = match &rec.extra {
            WidgetExtra::Edit(e) => {
                if e.readonly {
                    return false;
                }
                e.on_change.clone()
            }
            _ => return false,
        };
        rec.text = text.as_ref().to_string();
        sig
    };
    sig.push(());
    true
}

/// Simulate selecting item `index` in a `ComboBox`.
pub fn select_combo_item(id: StubId, index: usize) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let (selected_text, sig) = match &mut rec.extra {
            WidgetExtra::ComboBox(cb) => {
                if index >= cb.items.len() {
                    return false;
                }
                cb.selection = Some(index);
                (cb.items[index].clone(), cb.on_select.clone())
            }
            _ => return false,
        };
        rec.text = selected_text;
        sig
    };
    sig.push(());
    true
}

/// Simulate editing the text field of an editable `ComboBox`.
pub fn set_combo_text(id: StubId, text: impl AsRef<str>) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let sig = match &rec.extra {
            WidgetExtra::ComboBox(cb) => {
                if !cb.editable {
                    return false;
                }
                cb.on_change.clone()
            }
            _ => return false,
        };
        rec.text = text.as_ref().to_string();
        sig
    };
    sig.push(());
    true
}

/// Query the rich [`winio_primitive::ListBoxItem`] descriptor at `index` in a
/// `ListBox`, if row `index` was inserted or replaced as a rich item.
pub fn list_box_rich_item(id: StubId, index: usize) -> Option<winio_primitive::ListBoxItem> {
    let rc = registry::with_registry(|r| r.get_widget(id.0))?;
    let rec = rc.borrow();
    match &rec.extra {
        WidgetExtra::ListBox(lb) => lb.rich.get(index).and_then(|r| r.clone()),
        _ => None,
    }
}

/// Simulate selecting or deselecting item `index` in a `ListBox`.
pub fn select_list_item(id: StubId, index: usize, selected: bool) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::ListBox(lb) => {
                if index >= lb.selected.len() {
                    return false;
                }
                if selected
                    && lb
                        .rich
                        .get(index)
                        .and_then(|r| r.as_ref())
                        .is_some_and(|r| !r.is_selectable())
                {
                    return false;
                }
                if selected && !lb.multiple {
                    lb.selected.fill(false);
                }
                lb.selected[index] = selected;
                lb.on_select.clone()
            }
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate changing the value of a `Slider`, `ScrollBar`, or `UpDownEdit`.
pub fn set_range_pos(id: StubId, pos: usize) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::Range(r) => {
                r.pos = pos.clamp(r.minimum, r.maximum);
                r.on_change.clone()
            }
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate selecting tab `index` in a `TabView`.
pub fn select_tab(id: StubId, index: usize) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled || index >= rec.children.len() {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::TabView(tv) => {
                tv.selection = Some(index);
                tv.on_select.clone()
            }
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Inject a mouse-move event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_move(id: StubId, event: MouseMoveEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_move.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_move.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a mouse-enter event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_enter(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_enter.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_enter.clone(),
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Inject a mouse-leave event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_leave(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_leave.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_leave.clone(),
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Inject a mouse-down event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_down(id: StubId, event: MouseEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_down.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_down.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a mouse-up event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_up(id: StubId, event: MouseEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_up.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_up.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a mouse-wheel event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_mouse_wheel(id: StubId, event: MouseWheelEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_mouse_wheel.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_mouse_wheel.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a key-down event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_key_down(id: StubId, event: KeyEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_key_down.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_key_down.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a key-up event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_key_up(id: StubId, event: KeyEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_key_up.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_key_up.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Inject a text character event into a `Canvas` or `WgpuCanvas`.
pub fn canvas_key_char(id: StubId, ch: char) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_key_char.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_key_char.clone(),
            _ => return false,
        }
    };
    sig.push(ch);
    true
}

/// Move keyboard focus to `id`, firing `FocusOut` on the previously focused
/// widget and `FocusIn` on `id`.
pub fn focus_widget(id: StubId) -> bool {
    if registry::with_registry(|r| r.get_widget(id.0)).is_none() {
        return false;
    }
    registry::set_focus(Some(id.0));
    true
}

/// Clear keyboard focus from whichever widget currently holds it, firing
/// `FocusOut`.
pub fn clear_focus() {
    registry::set_focus(None);
}

/// Inject a context-menu request at `pos` into a `Canvas` or `WgpuCanvas`.
pub fn canvas_context_menu(id: StubId, pos: Point) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) => c.on_context_menu.clone(),
            #[cfg(feature = "wgpu")]
            WidgetExtra::WgpuCanvas(c, _) => c.on_context_menu.clone(),
            _ => return false,
        }
    };
    sig.push(pos);
    true
}

/// Inject an `accesskit::ActionRequest` into a `Canvas` whose accessibility
/// bridge has been enabled.
#[cfg(feature = "accessibility")]
pub fn canvas_a11y_action(id: StubId, request: accesskit::ActionRequest) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Canvas(c) if c.a11y_enabled => c.on_a11y_action.clone(),
            _ => return false,
        }
    };
    sig.push(request);
    true
}

/// Simulate selecting a node (or clearing selection) in a `TreeView`.
pub fn tree_select(id: StubId, node: Option<TreeNodeId>) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::TreeView(tv) => {
                if let Some(nid) = node
                    && !tv.nodes.contains_key(&nid)
                {
                    return false;
                }
                tv.selected = node;
                tv.on_select.clone()
            }
            _ => return false,
        }
    };
    sig.push(node);
    true
}

/// Simulate expanding `node` in a `TreeView`.
pub fn tree_expand(id: StubId, node: TreeNodeId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::TreeView(tv) => {
                let Some(n) = tv.nodes.get_mut(&node) else {
                    return false;
                };
                if (!n.expandable && n.children.is_empty()) || n.expanded {
                    return false;
                }
                n.expanded = true;
                tv.on_expand.clone()
            }
            _ => return false,
        }
    };
    sig.push(node);
    true
}

/// Simulate collapsing `node` in a `TreeView`.
pub fn tree_collapse(id: StubId, node: TreeNodeId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        match &mut rec.extra {
            WidgetExtra::TreeView(tv) => {
                let Some(n) = tv.nodes.get_mut(&node) else {
                    return false;
                };
                if !n.expanded {
                    return false;
                }
                n.expanded = false;
                tv.on_collapse.clone()
            }
            _ => return false,
        }
    };
    sig.push(node);
    true
}

/// Simulate activating (double-clicking / pressing Enter on) `node` in a
/// `TreeView`.
pub fn tree_activate(id: StubId, node: TreeNodeId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        if !rec.enabled {
            return false;
        }
        match &rec.extra {
            WidgetExtra::TreeView(tv) => {
                if !tv.nodes.contains_key(&node) {
                    return false;
                }
                tv.on_activate.clone()
            }
            _ => return false,
        }
    };
    sig.push(node);
    true
}

/// Simulate a context-menu request on a `TreeView`.
pub fn tree_context_menu(id: StubId, node: Option<TreeNodeId>, pos: Point) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        if !rec.enabled {
            return false;
        }
        match &rec.extra {
            WidgetExtra::TreeView(tv) => tv.on_context_menu.clone(),
            _ => return false,
        }
    };
    sig.push((node, pos));
    true
}

/// Simulate a drag-and-drop operation on a `TreeView`.
///
/// Evaluates `is_drag_enabled`, `can_drag`, and `can_drop` synchronously
/// (without holding any internal borrows) and emits `TreeViewEvent::Drop` only
/// when allowed. Returns `true` if the drop was accepted and queued.
pub fn tree_drop(id: StubId, proposal: TreeDropProposal) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let (can_drag, can_drop, sig) = {
        let rec = rc.borrow();
        if !rec.enabled {
            return false;
        }
        match &rec.extra {
            WidgetExtra::TreeView(tv) => {
                if !tv.drag_enabled || !tv.nodes.contains_key(&proposal.source) {
                    return false;
                }
                if let Some(target) = proposal.target
                    && !tv.nodes.contains_key(&target)
                {
                    return false;
                }
                (tv.can_drag.clone(), tv.can_drop.clone(), tv.on_drop.clone())
            }
            _ => return false,
        }
    };
    if let Some(cb) = can_drag
        && !cb(proposal.source)
    {
        return false;
    }
    let allowed = match can_drop {
        Some(cb) => cb(proposal),
        None => proposal.target != Some(proposal.source),
    };
    if !allowed {
        return false;
    }
    sig.push(proposal);
    true
}

/// Inject a key-down event into a `TreeView`.
pub fn tree_key_down(id: StubId, event: KeyEvent) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        if !rec.enabled {
            return false;
        }
        match &rec.extra {
            WidgetExtra::TreeView(tv) => tv.on_key_down.clone(),
            _ => return false,
        }
    };
    sig.push(event);
    true
}

/// Simulate dragging a `Splitter` divider to `pos`, clamping to `min_sizes` and
/// firing `SplitterEvent::Moved`.
pub fn splitter_move(id: StubId, pos: f64) -> bool {
    if !pos.is_finite() {
        return false;
    }
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let (first_id, second_id, orient, first_sz, second_sz, sig) = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let total = rec.size;
        let WidgetExtra::Splitter(s) = &mut rec.extra else {
            return false;
        };
        let axis = match s.orient {
            Orient::Horizontal => total.width,
            Orient::Vertical => total.height,
        };
        s.split_pos = s.clamp_pos(axis, pos);
        let (first_sz, second_sz) = s.pane_sizes(total);
        (
            s.first_id,
            s.second_id,
            s.orient,
            first_sz,
            second_sz,
            s.on_moved.clone(),
        )
    };
    if let Some(f) = registry::with_registry(|r| r.get_widget(first_id)) {
        let mut rec = f.borrow_mut();
        rec.loc = Point::zero();
        rec.size = first_sz;
    }
    if let Some(sec) = registry::with_registry(|r| r.get_widget(second_id)) {
        let mut rec = sec.borrow_mut();
        rec.loc = match orient {
            Orient::Horizontal => {
                Point::new(first_sz.width + SplitterState::DIVIDER_THICKNESS, 0.0)
            }
            Orient::Vertical => Point::new(0.0, first_sz.height + SplitterState::DIVIDER_THICKNESS),
        };
        rec.size = second_sz;
    }
    sig.push(());
    true
}

/// Simulate scrolling a `ScrollView` to `pos` (clamped to content bounds) and
/// firing `ScrollViewEvent::Scroll`.
pub fn scroll_view_scroll(id: StubId, pos: Point) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    if !rc.borrow().enabled {
        return false;
    }
    if !matches!(rc.borrow().extra, WidgetExtra::ScrollView(_)) {
        return false;
    }
    let clamped = registry::clamp_scroll_pos(&rc, pos);
    let sig = {
        let mut rec = rc.borrow_mut();
        match &mut rec.extra {
            WidgetExtra::ScrollView(sv) => {
                sv.scroll_pos = clamped;
                sv.on_scroll.clone()
            }
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate dropping `data` onto a `DropArea`.
pub fn drop_area_drop(id: StubId, data: Data) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::DropArea(d) => d.on_drop.clone(),
            _ => return false,
        }
    };
    sig.push(data);
    true
}

/// Simulate triggering a menu item (`MenuItem`, `CheckMenuItem`, or
/// `RadioMenuItem`).
///
/// Updates checked state for check/radio items, triggers `request_quit()` if
/// the item has [`StandardMenuItem::Quit`], and fires the item's click event.
pub fn trigger_menu_item(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_menu(id.0)) else {
        return false;
    };
    let (sig, radio_parent, is_quit) = {
        let mut rec = rc.borrow_mut();
        if !rec.enabled {
            return false;
        }
        let mut radio_parent = None;
        match rec.kind {
            MenuKind::CheckMenuItem => {
                rec.checked = !rec.checked;
            }
            MenuKind::RadioMenuItem => {
                rec.checked = true;
                radio_parent = rec.parent;
            }
            MenuKind::MenuItem => {}
            _ => return false,
        }
        let is_quit = rec.standard_role == Some(StandardMenuItem::Quit);
        (rec.on_click.clone(), radio_parent, is_quit)
    };
    if let Some(parent_id) = radio_parent {
        registry::uncheck_adjacent_radio_menu_items(parent_id, id.0);
    }
    if is_quit {
        crate::request_quit();
    }
    sig.push(());
    true
}

/// Simulate dismissing a `PopupMenu` (e.g. clicking outside or pressing
/// Escape).
pub fn dismiss_popup_menu(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_menu(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        if rec.kind != MenuKind::PopupMenu || !rec.is_shown {
            return false;
        }
        rec.is_shown = false;
        rec.on_dismissed.clone()
    };
    sig.push(());
    true
}

/// Simulate resizing a `Window` or `Dialog` and firing its resize event.
pub fn resize_window(id: StubId, size: Size) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        let sig = match &rec.extra {
            WidgetExtra::Window(w) => w.on_size.clone(),
            WidgetExtra::Dialog(d) => d.on_size.clone(),
            _ => return false,
        };
        rec.size = size;
        sig
    };
    sig.push(());
    true
}

/// Simulate moving a `Window` or `Dialog` and firing its move event.
pub fn move_window(id: StubId, loc: Point) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        let sig = match &rec.extra {
            WidgetExtra::Window(w) => w.on_move.clone(),
            WidgetExtra::Dialog(d) => d.on_move.clone(),
            _ => return false,
        };
        rec.loc = loc;
        sig
    };
    sig.push(());
    true
}

/// Simulate clicking the close button on a `Window` or `Dialog`.
pub fn close_window(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Window(w) => w.on_close.clone(),
            WidgetExtra::Dialog(d) => d.on_close.clone(),
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate pressing Enter / accepting a `Dialog`.
///
/// Returns `false` if the dialog's configured `default_button` is currently
/// disabled.
pub fn dialog_accept(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let (default_btn, sig) = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Dialog(d) => (d.default_button, d.on_accept.clone()),
            _ => return false,
        }
    };
    if let Some(btn_id) = default_btn
        && let Some(btn_rc) = registry::with_registry(|r| r.get_widget(btn_id))
        && !btn_rc.borrow().enabled
    {
        return false;
    }
    sig.push(());
    true
}

/// Simulate pressing Escape / cancelling a `Dialog`.
pub fn dialog_cancel(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let rec = rc.borrow();
        match &rec.extra {
            WidgetExtra::Dialog(d) => d.on_cancel.clone(),
            _ => return false,
        }
    };
    sig.push(());
    true
}

/// Simulate light-dismissing a `Popover` (clicking outside or pressing Escape).
pub fn dismiss_popover(id: StubId) -> bool {
    let Some(rc) = registry::with_registry(|r| r.get_widget(id.0)) else {
        return false;
    };
    let sig = {
        let mut rec = rc.borrow_mut();
        let sig = match &mut rec.extra {
            WidgetExtra::Popover(p) if p.shown => {
                p.shown = false;
                p.on_dismissed.clone()
            }
            _ => return false,
        };
        rec.visible = false;
        sig
    };
    sig.push(());
    true
}

/// Change the simulated OS color theme and notify all live `Window` and
/// `Dialog` instances (`ThemeChanged`).
pub fn set_theme(theme: ColorTheme) {
    let signals = registry::with_registry_mut(|r| {
        r.color_theme = theme;
        r.widget_order
            .iter()
            .filter_map(|&id| {
                let rc = r.get_widget(id)?;
                let rec = rc.borrow();
                match &rec.extra {
                    WidgetExtra::Window(w) => Some(w.on_theme_changed.clone()),
                    WidgetExtra::Dialog(d) => Some(d.on_theme_changed.clone()),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
    });
    for sig in signals {
        sig.push(());
    }
}

/// Change the simulated OS accent color.
pub fn set_accent_color(color: Color) {
    registry::with_registry_mut(|r| r.accent_color = color);
}

/// Override the simulated [`SystemColors`] palette (pass `None` to derive from
/// theme + accent color).
pub fn set_system_colors(colors: Option<SystemColors>) {
    registry::with_registry_mut(|r| r.system_colors_override = colors);
}

/// Change the simulated display scale factor and notify all live `Window` and
/// `Dialog` instances (`ScaleFactorChanged`).
pub fn set_scale_factor(scale: f64) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let signals = registry::with_registry_mut(|r| {
        r.scale_factor = scale;
        r.widget_order
            .iter()
            .filter_map(|&id| {
                let rc = r.get_widget(id)?;
                let rec = rc.borrow();
                match &rec.extra {
                    WidgetExtra::Window(w) => Some(w.on_scale_factor_changed.clone()),
                    WidgetExtra::Dialog(d) => Some(d.on_scale_factor_changed.clone()),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
    });
    for sig in signals {
        sig.push(());
    }
}

/// Replace the list of simulated monitors returned by `Monitor::all()`.
pub fn set_monitors(monitors: Vec<Monitor>) {
    registry::with_registry_mut(|r| r.monitors = monitors);
}

/// Simulate an external application putting text on the OS clipboard, waking
/// all live `Clipboard::wait_change` listeners.
pub fn set_clipboard_text(text: impl AsRef<str>) {
    let text = text.as_ref().to_string();
    let signals = registry::with_registry_mut(|r| {
        r.clipboard_entries = Some(vec![DataEntry::Text(text)]);
        r.take_clipboard_signals()
    });
    for sig in signals {
        sig.push(());
    }
}

/// Trigger an application-level quit request (same path as OS Cmd+Q / session
/// shutdown).
pub fn request_quit() {
    crate::request_quit();
}

/// Drain and return all `reply_quit(allow)` answers recorded since the last
/// call.
pub fn take_quit_replies() -> Vec<bool> {
    registry::with_registry_mut(|r| std::mem::take(&mut r.quit_replies))
}

/// Enqueue the next mock result for `FileBox::open`.
pub fn mock_file_open_result(path: Option<OsString>) {
    registry::with_registry_mut(|r| r.mock_file_open.push_back(path));
}

/// Enqueue the next mock result for `FileBox::open_multiple`.
pub fn mock_file_open_multiple_result(paths: Vec<OsString>) {
    registry::with_registry_mut(|r| r.mock_file_open_multiple.push_back(paths));
}

/// Enqueue the next mock result for `FileBox::open_folder`.
pub fn mock_file_open_folder_result(path: Option<OsString>) {
    registry::with_registry_mut(|r| r.mock_file_open_folder.push_back(path));
}

/// Enqueue the next mock result for `FileBox::save`.
pub fn mock_file_save_result(path: Option<OsString>) {
    registry::with_registry_mut(|r| r.mock_file_save.push_back(path));
}

/// Enqueue the next mock result for `MessageBox::show`.
pub fn mock_message_box_result(response: MessageBoxResponse) {
    registry::with_registry_mut(|r| r.mock_message_box.push_back(response));
}

/// Inspect the most recent `MessageBox::show` invocation.
pub fn last_message_box() -> Option<MessageBoxInvocation> {
    registry::with_registry(|r| r.last_message_box.clone())
}

/// Inspect the most recent `FileBox` invocation.
pub fn last_file_box() -> Option<FileBoxInvocation> {
    registry::with_registry(|r| r.last_file_box.clone())
}
