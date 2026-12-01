use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
    time::Duration,
};

use gtk4::{
    gdk, glib,
    glib::object::Cast,
    graphene,
    prelude::{AdjustmentExt, BoxExt, ButtonExt, ListBoxRowExt, StaticType, ToValue, WidgetExt},
};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    DropPosition, KeyCode, KeyEvent, Measurement, Point, Size, TREE_AUTOSCROLL_INTERVAL_MS,
    TREE_AUTOSCROLL_MARGIN, TREE_SPRING_LOAD_DELAY_MS, TreeDropProposal, TreeNodeId,
    classify_drop_position, edge_autoscroll_direction,
};

use crate::{
    Error, GlobalRuntime, Image, Result,
    platform::{key_code, modifiers_from_gdk},
    widgets::Widget,
};

type CanDragFn = Box<dyn Fn(TreeNodeId) -> bool>;
type CanDropFn = Box<dyn Fn(TreeDropProposal) -> bool>;

#[derive(Debug, Clone)]
struct NodeData {
    parent: Option<TreeNodeId>,
    children: Vec<TreeNodeId>,
    text: String,
    icon: Option<gdk::Texture>,
    expandable: bool,
    expanded: bool,
}

struct TreeModel {
    next_id: usize,
    nodes: HashMap<TreeNodeId, NodeData>,
    roots: Vec<TreeNodeId>,
    visible_rows: Vec<(TreeNodeId, usize)>,
    row_widgets: HashMap<TreeNodeId, (gtk4::Label, gtk4::Image)>,
    selected: Option<TreeNodeId>,
}

impl TreeModel {
    fn new() -> Self {
        Self {
            next_id: 1,
            nodes: HashMap::new(),
            roots: Vec::new(),
            visible_rows: Vec::new(),
            row_widgets: HashMap::new(),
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
        if let Some(parent_id) = node.parent {
            if let Some(parent) = self.nodes.get_mut(&parent_id) {
                parent.children.retain(|&c| c != id);
            }
        } else {
            self.roots.retain(|&r| r != id);
        }
        let mut stack = node.children;
        if self.selected == Some(id) {
            self.selected = None;
        }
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

struct DragState {
    drag_enabled: bool,
    active_source: Option<TreeNodeId>,
    hover_node: Option<TreeNodeId>,
    hover_row: Option<gtk4::ListBoxRow>,
    spring_timer: Option<glib::SourceId>,
    autoscroll_timer: Option<glib::SourceId>,
    autoscroll_dir: i32,
}

impl DragState {
    fn new() -> Self {
        Self {
            drag_enabled: false,
            active_source: None,
            hover_node: None,
            hover_row: None,
            spring_timer: None,
            autoscroll_timer: None,
            autoscroll_dir: 0,
        }
    }

    fn clear_highlight(&mut self) {
        if let Some(row) = self.hover_row.take() {
            row.remove_css_class("winio-tree-drop-into");
            row.remove_css_class("winio-tree-drop-before");
            row.remove_css_class("winio-tree-drop-after");
        }
    }

    fn clear_timers_and_highlight(&mut self) {
        if let Some(id) = self.spring_timer.take() {
            id.remove();
        }
        if let Some(id) = self.autoscroll_timer.take() {
            id.remove();
        }
        self.autoscroll_dir = 0;
        self.hover_node = None;
        self.clear_highlight();
    }
}

struct TreeViewShared {
    alive: Cell<bool>,
    programmatic: Cell<bool>,
    scroll_gen: Cell<u64>,
    model: RefCell<TreeModel>,
    drag: RefCell<DragState>,
    can_drag: RefCell<CanDragFn>,
    can_drop: RefCell<CanDropFn>,
    on_select: Callback<Option<TreeNodeId>>,
    on_expand: Callback<TreeNodeId>,
    on_collapse: Callback<TreeNodeId>,
    on_activate: Callback<TreeNodeId>,
    on_context_menu: Callback<(Option<TreeNodeId>, Point)>,
    on_drop: Callback<TreeDropProposal>,
    on_key_down: Callback<KeyEvent>,
    swindow: gtk4::ScrolledWindow,
    list_box: gtk4::ListBox,
}

impl fmt::Debug for TreeViewShared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TreeViewShared").finish_non_exhaustive()
    }
}

fn ensure_tree_css() {
    thread_local! {
        static INSTALLED: Cell<bool> = const { Cell::new(false) };
    }
    INSTALLED.with(|installed| {
        if installed.get() {
            return;
        }
        if let Some(display) = gdk::Display::default() {
            let provider = gtk4::CssProvider::new();
            provider.load_from_string(
                ".winio-tree-drop-into { outline: 2px solid @theme_selected_bg_color; \
                 outline-offset: -2px; }
                 .winio-tree-drop-before { box-shadow: inset 0 2px 0 0 @theme_selected_bg_color; }
                 .winio-tree-drop-after { box-shadow: inset 0 -2px 0 0 @theme_selected_bg_color; }
                 button.winio-tree-expander { min-width: 18px; min-height: 18px; padding: 0; \
                 border: none; background: transparent; }",
            );
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            installed.set(true);
        }
    });
}

fn rebuild_list_box(shared: &Rc<TreeViewShared>) {
    shared.programmatic.set(true);
    let had_focus = shared.list_box.focus_child().is_some() || shared.list_box.has_focus();
    let saved_scroll = shared.swindow.vadjustment().value();
    let scroll_gen = shared.scroll_gen.get().wrapping_add(1);
    shared.scroll_gen.set(scroll_gen);
    {
        let mut drag = shared.drag.borrow_mut();
        drag.clear_highlight();
    }
    {
        let mut model = shared.model.borrow_mut();
        model.rebuild_visible();
        model.row_widgets.clear();
    }
    while let Some(child) = shared.list_box.first_child() {
        shared.list_box.remove(&child);
    }

    let (rows_snapshot, selected) = {
        let model = shared.model.borrow();
        let rows: Vec<_> = model
            .visible_rows
            .iter()
            .filter_map(|&(id, depth)| {
                let node = model.nodes.get(&id)?;
                Some((
                    id,
                    depth,
                    node.text.clone(),
                    node.icon.clone(),
                    node.expandable || !node.children.is_empty(),
                    node.expanded,
                ))
            })
            .collect();
        (rows, model.selected)
    };

    let mut selected_row = None;
    let mut new_widgets = HashMap::with_capacity(rows_snapshot.len());
    for (id, depth, text, icon, has_expander, expanded) in rows_snapshot {
        let row = gtk4::ListBoxRow::new();
        let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        hbox.set_margin_start((depth as i32) * 16 + 4);
        hbox.set_margin_end(4);
        hbox.set_margin_top(2);
        hbox.set_margin_bottom(2);

        if has_expander {
            let btn = gtk4::Button::with_label(if expanded { "▾" } else { "▸" });
            btn.add_css_class("winio-tree-expander");
            btn.set_focusable(false);
            let shared_weak = Rc::downgrade(shared);
            btn.connect_clicked(move |_| {
                let Some(shared) = shared_weak.upgrade() else {
                    return;
                };
                if !shared.alive.get() {
                    return;
                }
                let (new_expanded, cleared_selection) = {
                    let mut model = shared.model.borrow_mut();
                    let Some(node) = model.nodes.get_mut(&id) else {
                        return;
                    };
                    node.expanded = !node.expanded;
                    let expanded = node.expanded;
                    let cleared = !expanded && model.clear_selection_if_descendant(id);
                    (expanded, cleared)
                };
                rebuild_list_box(&shared);
                if new_expanded {
                    shared.on_expand.signal::<GlobalRuntime>(id);
                } else {
                    shared.on_collapse.signal::<GlobalRuntime>(id);
                    if cleared_selection && shared.alive.get() {
                        shared.on_select.signal::<GlobalRuntime>(None);
                    }
                }
            });
            hbox.append(&btn);
        } else {
            let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            spacer.set_size_request(18, 1);
            hbox.append(&spacer);
        }

        let img = gtk4::Image::new();
        img.set_pixel_size(16);
        if let Some(tex) = icon {
            img.set_paintable(Some(&tex));
            img.set_visible(true);
        } else {
            img.set_visible(false);
        }
        hbox.append(&img);

        let label = gtk4::Label::new(Some(&text));
        label.set_halign(gtk4::Align::Start);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_hexpand(true);
        hbox.append(&label);

        new_widgets.insert(id, (label, img));

        row.set_child(Some(&hbox));
        shared.list_box.append(&row);
        if selected == Some(id) {
            selected_row = Some(row);
        }
    }
    shared.model.borrow_mut().row_widgets = new_widgets;

    if let Some(row) = selected_row {
        shared.list_box.select_row(Some(&row));
        if had_focus {
            row.grab_focus();
        }
    } else {
        shared.list_box.unselect_all();
        if had_focus {
            shared.list_box.grab_focus();
        }
    }
    if saved_scroll > 0.0 {
        let sw = Rc::downgrade(shared);
        glib::idle_add_local_once(move || {
            if let Some(shared) = sw.upgrade()
                && shared.alive.get()
                && shared.scroll_gen.get() == scroll_gen
            {
                let adj = shared.swindow.vadjustment();
                let max_val = (adj.upper() - adj.page_size()).max(adj.lower());
                adj.set_value(saved_scroll.clamp(adj.lower(), max_val));
            }
        });
    }
    shared.programmatic.set(false);
}

fn scroll_row_into_view(shared: &TreeViewShared, id: TreeNodeId) -> bool {
    let row_idx = shared
        .model
        .borrow()
        .visible_rows
        .iter()
        .position(|&(rid, _)| rid == id);
    let Some(idx) = row_idx else {
        return false;
    };
    let Some(row) = shared.list_box.row_at_index(idx as i32) else {
        return false;
    };
    let Some(bounds) = row.compute_bounds(&shared.list_box) else {
        return false;
    };
    if bounds.height() <= 0.0 {
        return false;
    }
    let adj = shared.swindow.vadjustment();
    let top = bounds.y() as f64;
    let bottom = top + bounds.height() as f64;
    let cur_top = adj.value();
    let cur_bottom = cur_top + adj.page_size();
    let max_val = (adj.upper() - adj.page_size()).max(adj.lower());
    if top < cur_top {
        adj.set_value(top.clamp(adj.lower(), max_val));
    } else if bottom > cur_bottom {
        adj.set_value((bottom - adj.page_size()).clamp(adj.lower(), max_val));
    }
    true
}

fn node_at_list_y(shared: &TreeViewShared, y: f64) -> Option<(TreeNodeId, gtk4::ListBoxRow)> {
    let row = shared.list_box.row_at_y(y.round() as i32)?;
    let idx = row.index();
    if idx < 0 {
        return None;
    }
    let id = shared.model.borrow().visible_rows.get(idx as usize)?.0;
    Some((id, row))
}

fn proposal_at_list_y(
    shared: &TreeViewShared,
    source: TreeNodeId,
    y: f64,
) -> (TreeDropProposal, Option<gtk4::ListBoxRow>) {
    if let Some((target_id, row)) = node_at_list_y(shared, y) {
        let pos = row
            .compute_bounds(&shared.list_box)
            .map(|b| classify_drop_position(b.y() as f64, b.height() as f64, y))
            .unwrap_or(DropPosition::Into);
        (
            TreeDropProposal::new(source, Some(target_id), pos),
            Some(row),
        )
    } else {
        (
            TreeDropProposal::new(source, None, DropPosition::Into),
            None,
        )
    }
}

#[derive(Debug)]
pub struct TreeView {
    shared: Rc<TreeViewShared>,
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl TreeView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        ensure_tree_css();

        let swindow = gtk4::ScrolledWindow::new();
        swindow.set_hscrollbar_policy(gtk4::PolicyType::Automatic);
        swindow.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        let list_box = gtk4::ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.set_activate_on_single_click(false);
        list_box.set_focusable(true);
        swindow.set_child(Some(&list_box));

        let handle = Widget::new(parent, unsafe { swindow.clone().unsafe_cast() })?;

        let shared = Rc::new(TreeViewShared {
            alive: Cell::new(true),
            programmatic: Cell::new(false),
            scroll_gen: Cell::new(0),
            model: RefCell::new(TreeModel::new()),
            drag: RefCell::new(DragState::new()),
            can_drag: RefCell::new(Box::new(|_| true)),
            can_drop: RefCell::new(Box::new(|p| p.target != Some(p.source))),
            on_select: Callback::new(),
            on_expand: Callback::new(),
            on_collapse: Callback::new(),
            on_activate: Callback::new(),
            on_context_menu: Callback::new(),
            on_drop: Callback::new(),
            on_key_down: Callback::new(),
            swindow: swindow.clone(),
            list_box: list_box.clone(),
        });

        // Selection changed
        {
            let shared_weak = Rc::downgrade(&shared);
            list_box.connect_selected_rows_changed(move |lb| {
                let Some(shared) = shared_weak.upgrade() else {
                    return;
                };
                if !shared.alive.get() || shared.programmatic.get() {
                    return;
                }
                let sel = lb.selected_row().and_then(|row| {
                    let idx = row.index();
                    if idx < 0 {
                        return None;
                    }
                    shared
                        .model
                        .borrow()
                        .visible_rows
                        .get(idx as usize)
                        .map(|r| r.0)
                });
                shared.model.borrow_mut().selected = sel;
                shared.on_select.signal::<GlobalRuntime>(sel);
            });
        }

        // Row activated (double-click / Enter)
        {
            let shared_weak = Rc::downgrade(&shared);
            list_box.connect_row_activated(move |_, row| {
                let Some(shared) = shared_weak.upgrade() else {
                    return;
                };
                if !shared.alive.get() {
                    return;
                }
                let idx = row.index();
                if idx < 0 {
                    return;
                }
                let id = shared
                    .model
                    .borrow()
                    .visible_rows
                    .get(idx as usize)
                    .map(|r| r.0);
                if let Some(id) = id {
                    shared.on_activate.signal::<GlobalRuntime>(id);
                }
            });
        }

        // Right-click context menu
        {
            let click = gtk4::GestureClick::builder().button(3).build();
            let shared_weak = Rc::downgrade(&shared);
            click.connect_pressed(move |_, _, x, y| {
                let Some(shared) = shared_weak.upgrade() else {
                    return;
                };
                if !shared.alive.get() {
                    return;
                }
                let hit = node_at_list_y(&shared, y).map(|(id, _)| id);
                let pos = shared
                    .list_box
                    .compute_point(&shared.swindow, &graphene::Point::new(x as f32, y as f32))
                    .map(|p| Point::new(p.x() as f64, p.y() as f64))
                    .unwrap_or_else(|| Point::new(x, y));
                shared.on_context_menu.signal::<GlobalRuntime>((hit, pos));
            });
            list_box.add_controller(click);
        }

        // Keyboard events + Left/Right expand/collapse
        {
            let key_ctrl = gtk4::EventControllerKey::new();
            let shared_weak = Rc::downgrade(&shared);
            key_ctrl.connect_key_pressed(move |_, keyval, _, state| {
                let Some(shared) = shared_weak.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if !shared.alive.get() {
                    return glib::Propagation::Proceed;
                }
                let code = key_code(keyval);
                let mods = modifiers_from_gdk(state);
                shared
                    .on_key_down
                    .signal::<GlobalRuntime>(KeyEvent::new(code, mods, false));
                if !shared.alive.get() {
                    return glib::Propagation::Proceed;
                }

                match code {
                    KeyCode::Right => {
                        let expand_id = {
                            let mut model = shared.model.borrow_mut();
                            if let Some(sel) = model.selected
                                && let Some(node) = model.nodes.get_mut(&sel)
                                && (node.expandable || !node.children.is_empty())
                                && !node.expanded
                            {
                                node.expanded = true;
                                Some(sel)
                            } else {
                                None
                            }
                        };
                        if let Some(id) = expand_id {
                            rebuild_list_box(&shared);
                            shared.on_expand.signal::<GlobalRuntime>(id);
                            return glib::Propagation::Stop;
                        }
                    }
                    KeyCode::Left => {
                        let collapse_id = {
                            let mut model = shared.model.borrow_mut();
                            if let Some(sel) = model.selected
                                && let Some(node) = model.nodes.get_mut(&sel)
                                && node.expanded
                            {
                                node.expanded = false;
                                Some(sel)
                            } else {
                                None
                            }
                        };
                        if let Some(id) = collapse_id {
                            rebuild_list_box(&shared);
                            shared.on_collapse.signal::<GlobalRuntime>(id);
                            return glib::Propagation::Stop;
                        }
                    }
                    _ => {}
                }
                glib::Propagation::Proceed
            });
            list_box.add_controller(key_ctrl);
        }

        // DragSource
        {
            let drag_source = gtk4::DragSource::new();
            drag_source.set_actions(gdk::DragAction::MOVE);
            let shared_weak = Rc::downgrade(&shared);
            drag_source.connect_prepare(move |_, _, y| {
                let shared = shared_weak.upgrade()?;
                if !shared.alive.get() || !shared.drag.borrow().drag_enabled {
                    return None;
                }
                let (source_id, _) = node_at_list_y(&shared, y)?;
                let allowed = (shared.can_drag.borrow())(source_id);
                if !allowed {
                    return None;
                }
                shared.drag.borrow_mut().active_source = Some(source_id);
                Some(gdk::ContentProvider::for_value(
                    &(source_id.0 as u64).to_value(),
                ))
            });
            let shared_weak_end = Rc::downgrade(&shared);
            drag_source.connect_drag_end(move |_, _, _| {
                if let Some(shared) = shared_weak_end.upgrade() {
                    let mut drag = shared.drag.borrow_mut();
                    drag.active_source = None;
                    drag.clear_timers_and_highlight();
                }
            });
            let shared_weak_cancel = Rc::downgrade(&shared);
            drag_source.connect_drag_cancel(move |_, _, _| {
                if let Some(shared) = shared_weak_cancel.upgrade() {
                    let mut drag = shared.drag.borrow_mut();
                    drag.active_source = None;
                    drag.clear_timers_and_highlight();
                }
                false
            });
            list_box.add_controller(drag_source);
        }

        // DropTarget
        {
            let drop_target = gtk4::DropTarget::new(u64::static_type(), gdk::DragAction::MOVE);
            let shared_weak = Rc::downgrade(&shared);
            drop_target.connect_motion(move |_, x, y| {
                let Some(shared) = shared_weak.upgrade() else {
                    return gdk::DragAction::empty();
                };
                if !shared.alive.get() {
                    return gdk::DragAction::empty();
                }
                let (enabled, source) = {
                    let drag = shared.drag.borrow();
                    (drag.drag_enabled, drag.active_source)
                };
                let Some(source) = source.filter(|_| enabled) else {
                    return gdk::DragAction::empty();
                };

                let (proposal, row_opt) = proposal_at_list_y(&shared, source, y);
                let accepted = (shared.can_drop.borrow())(proposal);

                // Update highlight + spring-load expand + edge autoscroll
                {
                    let mut drag = shared.drag.borrow_mut();
                    if let Some(old_row) = drag.hover_row.take() {
                        old_row.remove_css_class("winio-tree-drop-into");
                        old_row.remove_css_class("winio-tree-drop-before");
                        old_row.remove_css_class("winio-tree-drop-after");
                    }
                    if accepted && let Some(row) = row_opt {
                        let cls = match proposal.position {
                            DropPosition::Into => "winio-tree-drop-into",
                            DropPosition::Before => "winio-tree-drop-before",
                            DropPosition::After => "winio-tree-drop-after",
                        };
                        row.add_css_class(cls);
                        drag.hover_row = Some(row);
                    }

                    // 800ms spring-load expand on collapsed node
                    let target_for_spring = proposal.target.filter(|&tid| {
                        accepted && proposal.position == DropPosition::Into && tid != source
                    });
                    if drag.hover_node != target_for_spring {
                        if let Some(id) = drag.spring_timer.take() {
                            id.remove();
                        }
                        drag.hover_node = target_for_spring;
                        if let Some(target_id) = target_for_spring {
                            let can_spring = shared
                                .model
                                .borrow()
                                .nodes
                                .get(&target_id)
                                .is_some_and(|n| {
                                    (n.expandable || !n.children.is_empty()) && !n.expanded
                                });
                            if can_spring {
                                let sw = Rc::downgrade(&shared);
                                drag.spring_timer = Some(glib::timeout_add_local_once(
                                    Duration::from_millis(TREE_SPRING_LOAD_DELAY_MS as u64),
                                    move || {
                                        let Some(shared) = sw.upgrade() else {
                                            return;
                                        };
                                        shared.drag.borrow_mut().spring_timer = None;
                                        if !shared.alive.get() {
                                            return;
                                        }
                                        let expanded = {
                                            let mut model = shared.model.borrow_mut();
                                            if let Some(node) = model.nodes.get_mut(&target_id)
                                                && !node.expanded
                                            {
                                                node.expanded = true;
                                                true
                                            } else {
                                                false
                                            }
                                        };
                                        if expanded {
                                            rebuild_list_box(&shared);
                                            shared.on_expand.signal::<GlobalRuntime>(target_id);
                                        }
                                    },
                                ));
                            }
                        }
                    }

                    // Edge autoscroll
                    let sy = shared
                        .list_box
                        .compute_point(&shared.swindow, &graphene::Point::new(x as f32, y as f32))
                        .map(|p| p.y() as f64)
                        .unwrap_or(-1.0);
                    let dir = edge_autoscroll_direction(
                        shared.swindow.height() as f64,
                        sy,
                        TREE_AUTOSCROLL_MARGIN,
                    );
                    drag.autoscroll_dir = dir;
                    if dir == 0 {
                        if let Some(id) = drag.autoscroll_timer.take() {
                            id.remove();
                        }
                    } else if drag.autoscroll_timer.is_none() {
                        let sw = Rc::downgrade(&shared);
                        drag.autoscroll_timer = Some(glib::timeout_add_local(
                            Duration::from_millis(TREE_AUTOSCROLL_INTERVAL_MS as u64),
                            move || {
                                let Some(shared) = sw.upgrade() else {
                                    return glib::ControlFlow::Break;
                                };
                                if !shared.alive.get() {
                                    return glib::ControlFlow::Break;
                                }
                                let dir = shared.drag.borrow().autoscroll_dir;
                                if dir == 0 {
                                    shared.drag.borrow_mut().autoscroll_timer = None;
                                    return glib::ControlFlow::Break;
                                }
                                let adj = shared.swindow.vadjustment();
                                let max_val = (adj.upper() - adj.page_size()).max(adj.lower());
                                let next =
                                    (adj.value() + (dir as f64) * 16.0).clamp(adj.lower(), max_val);
                                adj.set_value(next);
                                glib::ControlFlow::Continue
                            },
                        ));
                    }
                }

                if accepted {
                    gdk::DragAction::MOVE
                } else {
                    gdk::DragAction::empty()
                }
            });

            let shared_weak_leave = Rc::downgrade(&shared);
            drop_target.connect_leave(move |_| {
                if let Some(shared) = shared_weak_leave.upgrade() {
                    shared.drag.borrow_mut().clear_timers_and_highlight();
                }
            });

            let shared_weak_drop = Rc::downgrade(&shared);
            drop_target.connect_drop(move |_, value, _, y| {
                let Some(shared) = shared_weak_drop.upgrade() else {
                    return false;
                };
                shared.drag.borrow_mut().clear_timers_and_highlight();
                if !shared.alive.get() || !shared.drag.borrow().drag_enabled {
                    return false;
                }
                let Ok(raw_id) = value.get::<u64>() else {
                    return false;
                };
                let source = TreeNodeId(raw_id as usize);
                if shared.drag.borrow().active_source != Some(source) {
                    return false;
                }
                let (proposal, _) = proposal_at_list_y(&shared, source, y);
                let accepted = (shared.can_drop.borrow())(proposal);
                if accepted {
                    shared.on_drop.signal::<GlobalRuntime>(proposal);
                    true
                } else {
                    false
                }
            });

            list_box.add_controller(drop_target);
        }

        Ok(Self { shared, handle })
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

    pub fn focus(&mut self) -> Result<()> {
        self.shared.list_box.grab_focus();
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.shared.swindow.focus_child().is_some()
            || self.shared.list_box.has_focus()
            || self.shared.swindow.has_focus())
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
            if let Some(parent_id) = parent
                && !model.nodes.contains_key(&parent_id)
            {
                return Err(Error::Index(parent_id.0));
            }
            let id = TreeNodeId(model.next_id);
            model.next_id = model.next_id.checked_add(1).ok_or(Error::Index(id.0))?;
            model.nodes.insert(
                id,
                NodeData {
                    parent,
                    children: Vec::new(),
                    text: text.as_ref().to_string(),
                    icon: None,
                    expandable,
                    expanded: false,
                },
            );
            if let Some(parent_id) = parent {
                let p = model.nodes.get_mut(&parent_id).unwrap();
                let clamped = index.min(p.children.len());
                p.children.insert(clamped, id);
            } else {
                let clamped = index.min(model.roots.len());
                model.roots.insert(clamped, id);
            }
            id
        };
        rebuild_list_box(&self.shared);
        self.handle.reset_measurement();
        Ok(id)
    }

    pub fn remove_node(&mut self, id: TreeNodeId) -> Result<()> {
        let removed = self.shared.model.borrow_mut().remove_subtree(id);
        if !removed {
            return Err(Error::Index(id.0));
        }
        {
            let model = self.shared.model.borrow();
            let mut drag = self.shared.drag.borrow_mut();
            let stale_source = drag
                .active_source
                .is_some_and(|s| !model.nodes.contains_key(&s));
            let stale_hover = drag
                .hover_node
                .is_some_and(|h| !model.nodes.contains_key(&h));
            if stale_source || stale_hover {
                if stale_source {
                    drag.active_source = None;
                }
                drag.clear_timers_and_highlight();
            }
        }
        rebuild_list_box(&self.shared);
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        {
            let mut drag = self.shared.drag.borrow_mut();
            drag.active_source = None;
            drag.clear_timers_and_highlight();
        }
        {
            let mut model = self.shared.model.borrow_mut();
            model.nodes.clear();
            model.roots.clear();
            model.visible_rows.clear();
            model.row_widgets.clear();
            model.selected = None;
        }
        rebuild_list_box(&self.shared);
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn node_text(&self, id: TreeNodeId) -> Result<String> {
        self.shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.text.clone())
            .ok_or(Error::Index(id.0))
    }

    pub fn set_node_text(&mut self, id: TreeNodeId, text: impl AsRef<str>) -> Result<()> {
        let text = text.as_ref();
        let label = {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::Index(id.0))?;
            node.text = text.to_string();
            model.row_widgets.get(&id).map(|(lbl, _)| lbl.clone())
        };
        if let Some(label) = label {
            label.set_text(text);
        }
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_node_icon(&mut self, id: TreeNodeId, icon: Option<&Image>) -> Result<()> {
        let tex = icon.map(|img| img.texture().clone());
        let img_widget = {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::Index(id.0))?;
            node.icon = tex.clone();
            model.row_widgets.get(&id).map(|(_, img)| img.clone())
        };
        if let Some(img) = img_widget {
            if let Some(tex) = tex {
                img.set_paintable(Some(&tex));
                img.set_visible(true);
            } else {
                img.clear();
                img.set_visible(false);
            }
        }
        Ok(())
    }

    pub fn expand(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::Index(id.0))?;
            node.expanded = true;
        }
        rebuild_list_box(&self.shared);
        Ok(())
    }

    pub fn collapse(&mut self, id: TreeNodeId) -> Result<()> {
        {
            let mut model = self.shared.model.borrow_mut();
            let node = model.nodes.get_mut(&id).ok_or(Error::Index(id.0))?;
            node.expanded = false;
            model.clear_selection_if_descendant(id);
        }
        rebuild_list_box(&self.shared);
        Ok(())
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> Result<bool> {
        self.shared
            .model
            .borrow()
            .nodes
            .get(&id)
            .map(|n| n.expanded)
            .ok_or(Error::Index(id.0))
    }

    pub fn selected(&self) -> Result<Option<TreeNodeId>> {
        Ok(self.shared.model.borrow().selected)
    }

    pub fn select(&mut self, id: Option<TreeNodeId>) -> Result<()> {
        if let Some(target) = id
            && !self.shared.model.borrow().nodes.contains_key(&target)
        {
            return Err(Error::Index(target.0));
        }
        self.shared.model.borrow_mut().selected = id;
        self.shared.programmatic.set(true);
        if let Some(target) = id {
            let row_idx = self
                .shared
                .model
                .borrow()
                .visible_rows
                .iter()
                .position(|&(rid, _)| rid == target);
            if let Some(idx) = row_idx
                && let Some(row) = self.shared.list_box.row_at_index(idx as i32)
            {
                self.shared.list_box.select_row(Some(&row));
            } else {
                self.shared.list_box.unselect_all();
            }
        } else {
            self.shared.list_box.unselect_all();
        }
        self.shared.programmatic.set(false);
        Ok(())
    }

    pub fn scroll_to(&mut self, id: TreeNodeId) -> Result<()> {
        if !self.shared.model.borrow().nodes.contains_key(&id) {
            return Err(Error::Index(id.0));
        }
        // Ensure ancestors are expanded so the target row is visible.
        let mut expanded_any = false;
        {
            let mut model = self.shared.model.borrow_mut();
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
            rebuild_list_box(&self.shared);
        }
        // Bump scroll_gen so any deferred scroll restore from rebuild_list_box
        // does not overwrite scroll_to.
        let scroll_gen = self.shared.scroll_gen.get().wrapping_add(1);
        self.shared.scroll_gen.set(scroll_gen);
        if expanded_any || !scroll_row_into_view(&self.shared, id) {
            let sw = Rc::downgrade(&self.shared);
            glib::idle_add_local_once(move || {
                if let Some(shared) = sw.upgrade()
                    && shared.alive.get()
                    && shared.scroll_gen.get() == scroll_gen
                {
                    let _ = scroll_row_into_view(&shared, id);
                }
            });
        }
        Ok(())
    }

    pub fn hit_test(&self, pos: Point) -> Result<Option<TreeNodeId>> {
        let w = self.shared.swindow.width() as f64;
        let h = self.shared.swindow.height() as f64;
        if !pos.x.is_finite()
            || !pos.y.is_finite()
            || pos.x < 0.0
            || pos.y < 0.0
            || pos.x >= w
            || pos.y >= h
        {
            return Ok(None);
        }
        let list_y = self
            .shared
            .swindow
            .compute_point(
                &self.shared.list_box,
                &graphene::Point::new(pos.x as f32, pos.y as f32),
            )
            .map(|p| p.y() as f64)
            .unwrap_or(pos.y);
        Ok(node_at_list_y(&self.shared, list_y).map(|(id, _)| id))
    }

    pub fn is_drag_enabled(&self) -> Result<bool> {
        Ok(self.shared.drag.borrow().drag_enabled)
    }

    pub fn set_drag_enabled(&mut self, enabled: bool) -> Result<()> {
        let mut drag = self.shared.drag.borrow_mut();
        drag.drag_enabled = enabled;
        if !enabled {
            drag.active_source = None;
            drag.clear_timers_and_highlight();
        }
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
}

impl Drop for TreeView {
    fn drop(&mut self) {
        self.shared.alive.set(false);
        self.shared.drag.borrow_mut().clear_timers_and_highlight();
    }
}

winio_handle::impl_as_widget!(TreeView, handle);
