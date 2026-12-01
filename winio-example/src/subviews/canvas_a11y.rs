use winio::{
    accesskit::{
        Action, ActionRequest, Node, NodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate,
    },
    prelude::*,
};

use crate::{Error, Result};

const WINDOW_ROOT_ID: NodeId = NodeId(0);
const GRID_ID: NodeId = NodeId(1);
const COLS: usize = 4;
const ROWS: usize = 3;
const CELL_COUNT: usize = COLS * ROWS;

fn cell_node_id(idx: usize) -> NodeId {
    NodeId((idx + 2) as u64)
}

fn cell_index_from_id(id: NodeId) -> Option<usize> {
    let raw = id.0.checked_sub(2)? as usize;
    (raw < CELL_COUNT).then_some(raw)
}

pub struct CanvasA11yPage {
    window: Child<TabViewItem>,
    status_label: Child<Label>,
    canvas: Child<Canvas>,
    selected: usize,
    activations: usize,
    last_canvas_size: Size,
    last_scale_factor: f64,
    a11y_enabled: bool,
}

#[derive(Debug)]
pub enum CanvasA11yPageMessage {
    Redraw,
    MouseDown(MouseEvent),
    KeyDown(KeyEvent),
    A11yAction(ActionRequest),
}

impl Component for CanvasA11yPage {
    type Error = Error;
    type Event = ();
    type Init<'a> = &'a TabView;
    type Message = CanvasA11yPageMessage;

    async fn init(tabview: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (tabview) => {
                text: "Accessibility",
            },
            status_label: Label = (&window) => {
                text: "Accessible 4x3 Canvas Grid — inspect with Inspect.exe / Accessibility Inspector / Accerciser. Click or use Arrow keys / Enter.",
            },
            canvas: Canvas = (&window),
        }

        let mut page = Self {
            window,
            status_label,
            canvas,
            selected: 0,
            activations: 0,
            last_canvas_size: Size::new(640.0, 420.0),
            last_scale_factor: 1.0,
            a11y_enabled: false,
        };
        page.last_scale_factor = page.canvas.scale_factor().unwrap_or(1.0);
        let initial = page.build_tree_update(page.last_canvas_size);
        if page.canvas.enable_accessibility(initial).is_ok() {
            page.a11y_enabled = true;
        }
        Ok(page)
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.status_label => {},
            self.canvas => {
                CanvasEvent::MouseDown(ev) => CanvasA11yPageMessage::MouseDown(ev),
                CanvasEvent::KeyDown(ev) => CanvasA11yPageMessage::KeyDown(ev),
                CanvasEvent::AccessibilityAction(req) => CanvasA11yPageMessage::A11yAction(req),
            },
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.window, self.status_label, self.canvas)
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            CanvasA11yPageMessage::Redraw => Ok(true),
            CanvasA11yPageMessage::MouseDown(ev) => {
                if ev.button == MouseButton::Left
                    && let Some(idx) = self.cell_at(ev.pos)
                {
                    self.selected = idx;
                    if ev.click_count >= 2 {
                        self.activations += 1;
                    }
                    self.push_a11y_update();
                    self.status_label.set_text(format!(
                        "Selected Photo #{} (activations: {})",
                        self.selected + 1,
                        self.activations
                    ))?;
                    return Ok(true);
                }
                Ok(false)
            }
            CanvasA11yPageMessage::KeyDown(ev) => {
                let row = self.selected / COLS;
                let col = self.selected % COLS;
                let mut changed = false;
                match ev.code {
                    KeyCode::Left if col > 0 => {
                        self.selected -= 1;
                        changed = true;
                    }
                    KeyCode::Right if col + 1 < COLS => {
                        self.selected += 1;
                        changed = true;
                    }
                    KeyCode::Up if row > 0 => {
                        self.selected -= COLS;
                        changed = true;
                    }
                    KeyCode::Down if row + 1 < ROWS => {
                        self.selected += COLS;
                        changed = true;
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        self.activations += 1;
                        changed = true;
                    }
                    _ => {}
                }
                if changed {
                    self.push_a11y_update();
                    self.status_label.set_text(format!(
                        "Selected Photo #{} via keyboard (activations: {})",
                        self.selected + 1,
                        self.activations
                    ))?;
                    return Ok(true);
                }
                Ok(false)
            }
            CanvasA11yPageMessage::A11yAction(req) => {
                if let Some(idx) = cell_index_from_id(req.target_node) {
                    match req.action {
                        Action::Focus => {
                            self.selected = idx;
                            let _ = self.canvas.focus();
                        }
                        Action::Click => {
                            self.selected = idx;
                            self.activations += 1;
                        }
                        _ => {}
                    }
                    self.push_a11y_update();
                    self.status_label.set_text(format!(
                        "A11y {:?} on Photo #{} (activations: {})",
                        req.action,
                        self.selected + 1,
                        self.activations
                    ))?;
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        {
            let mut root = layout! {
                Grid::from_str("1*", "auto,1*").unwrap(),
                self.status_label => { column: 0, row: 0, margin: Margin::new(8.0, 4.0, 8.0, 4.0) },
                self.canvas => { column: 0, row: 1, margin: Margin::new_all_same(8.0) },
            };
            root.set_size(csize)?;
        }

        let size = self.canvas.size()?;
        if size.width <= 0.0 || size.height <= 0.0 {
            return Ok(());
        }
        let scale = self.canvas.scale_factor().unwrap_or(1.0);
        if size != self.last_canvas_size || (scale - self.last_scale_factor).abs() > f64::EPSILON {
            self.last_canvas_size = size;
            self.last_scale_factor = scale;
            self.push_a11y_update();
        }

        let colors = SystemColors::current()
            .unwrap_or_else(|_| SystemColors::light_default(Color::new(0x00, 0x78, 0xD4, 0xFF)));
        let mut ctx = self.canvas.context()?;
        ctx.fill_rect(
            SolidColorBrush::new(colors.window_background),
            Rect::new(Point::zero(), size),
        )?;

        let font = FontBuilder::new().family("Arial").size(13.0).build();
        let text_brush = SolidColorBrush::new(colors.text);
        let sel_text_brush = SolidColorBrush::new(colors.selection_text);
        let border_pen = BrushPen::new(SolidColorBrush::new(colors.border), 1.0);
        let accent_pen = BrushPen::new(SolidColorBrush::new(colors.accent), 2.5);

        for idx in 0..CELL_COUNT {
            let rect = Self::cell_rect(size, idx);
            let is_sel = idx == self.selected;
            let fill = if is_sel {
                colors.accent
            } else {
                colors.control_background
            };
            ctx.fill_rect(SolidColorBrush::new(fill), rect)?;
            ctx.draw_rect(if is_sel { &accent_pen } else { &border_pen }, rect)?;
            let label = format!("Photo #{}", idx + 1);
            let center = Point::new(
                rect.origin.x + rect.size.width / 2.0,
                rect.origin.y + rect.size.height / 2.0,
            );
            ctx.draw_str(
                if is_sel { &sel_text_brush } else { &text_brush },
                font.clone(),
                RelativePoint::new(0.5, 0.5),
                center,
                &label,
            )?;
        }
        Ok(())
    }
}

impl CanvasA11yPage {
    fn cell_rect(size: Size, idx: usize) -> Rect {
        let pad = 12.0;
        let cell_w = ((size.width - pad * (COLS as f64 + 1.0)) / COLS as f64).max(16.0);
        let cell_h = ((size.height - pad * (ROWS as f64 + 1.0)) / ROWS as f64).max(16.0);
        let row = idx / COLS;
        let col = idx % COLS;
        Rect::new(
            Point::new(
                pad + col as f64 * (cell_w + pad),
                pad + row as f64 * (cell_h + pad),
            ),
            Size::new(cell_w, cell_h),
        )
    }

    fn cell_at(&self, pos: Point) -> Option<usize> {
        for idx in 0..CELL_COUNT {
            let r = Self::cell_rect(self.last_canvas_size, idx);
            if pos.x >= r.origin.x
                && pos.x <= r.origin.x + r.size.width
                && pos.y >= r.origin.y
                && pos.y <= r.origin.y + r.size.height
            {
                return Some(idx);
            }
        }
        None
    }

    fn build_tree_update(&self, size: Size) -> TreeUpdate {
        let scale = self.canvas.scale_factor().unwrap_or(1.0);
        let full_bounds = AkRect {
            x0: 0.0,
            y0: 0.0,
            x1: size.width * scale,
            y1: size.height * scale,
        };
        let mut window_root = Node::new(Role::Window);
        window_root.set_label("Accessible Photo Grid");
        window_root.set_bounds(full_bounds);
        window_root.set_children(vec![GRID_ID]);

        let mut grid = Node::new(Role::Grid);
        grid.set_label("Photo Grid");
        grid.set_bounds(full_bounds);
        grid.set_row_count(ROWS);
        grid.set_column_count(COLS);
        let children: Vec<NodeId> = (0..CELL_COUNT).map(cell_node_id).collect();
        grid.set_children(children);

        let mut nodes = Vec::with_capacity(CELL_COUNT + 2);
        nodes.push((WINDOW_ROOT_ID, window_root));
        nodes.push((GRID_ID, grid));
        for idx in 0..CELL_COUNT {
            let r = Self::cell_rect(size, idx);
            let mut cell = Node::new(Role::ListItem);
            cell.set_label(format!("Photo #{}", idx + 1));
            cell.set_bounds(AkRect {
                x0: r.origin.x * scale,
                y0: r.origin.y * scale,
                x1: (r.origin.x + r.size.width) * scale,
                y1: (r.origin.y + r.size.height) * scale,
            });
            cell.set_selected(idx == self.selected);
            cell.add_action(Action::Focus);
            cell.add_action(Action::Click);
            nodes.push((cell_node_id(idx), cell));
        }

        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(WINDOW_ROOT_ID)),
            tree_id: TreeId::ROOT,
            focus: cell_node_id(self.selected),
        }
    }

    fn push_a11y_update(&mut self) {
        if self.a11y_enabled {
            let update = self.build_tree_update(self.last_canvas_size);
            let _ = self.canvas.update_accessibility(update);
        }
    }
}
