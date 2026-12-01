use winio::prelude::*;

use crate::{Error, Result};

const CURSORS: [(&str, CursorShape); 12] = [
    ("Default", CursorShape::Default),
    ("Pointer", CursorShape::Pointer),
    ("OpenHand", CursorShape::OpenHand),
    ("ClosedHand", CursorShape::ClosedHand),
    ("Crosshair", CursorShape::Crosshair),
    ("Text", CursorShape::Text),
    ("ResizeWE", CursorShape::ResizeWE),
    ("ResizeNS", CursorShape::ResizeNS),
    ("ResizeNWSE", CursorShape::ResizeNWSE),
    ("ResizeNESW", CursorShape::ResizeNESW),
    ("Move", CursorShape::Move),
    ("NotAllowed", CursorShape::NotAllowed),
];

pub struct CanvasInputPage {
    window: Child<TabViewItem>,
    cursor_combo: Child<ComboBox>,
    focus_button: Child<Button>,
    status_label: Child<Label>,
    canvas: Child<Canvas>,
    context_menu: Child<PopupMenu>,
    cm_reset_item: Child<MenuItem>,
    cm_zoom_submenu: Child<PopupMenuItem>,
    cm_zoom_group: Child<RadioGroup<RadioMenuItem>>,
    #[allow(dead_code)]
    cm_sep_item: Child<SeparatorMenuItem>,
    cm_crosshair_item: Child<CheckMenuItem>,
    #[allow(dead_code)]
    cm_disabled_item: Child<MenuItem>,
    selected_cursor: CursorShape,
    focused: bool,
    hovered: bool,
    dragging: bool,
    drag_origin: Point,
    pan_start: Vector,
    pan: Vector,
    zoom: f64,
    show_crosshair: bool,
    pointer_pos: Option<Point>,
    last_context_menu: Option<Point>,
    context_menu_dismiss_count: usize,
    last_event: String,
    last_key: String,
}

#[derive(Debug)]
pub enum CanvasInputPageMessage {
    Redraw,
    SelectCursor,
    RequestFocus,
    MouseMove(MouseMoveEvent),
    MouseEnter,
    MouseLeave,
    MouseDown(MouseEvent),
    MouseUp(MouseEvent),
    MouseWheel(MouseWheelEvent),
    KeyDown(KeyEvent),
    KeyUp(KeyEvent),
    KeyChar(char),
    FocusIn,
    FocusOut,
    ContextMenu(Point),
    ContextMenuResetView,
    ContextMenuZoom(Option<usize>),
    ContextMenuCrosshair(bool),
    ContextMenuDismissed,
}

impl Component for CanvasInputPage {
    type Error = Error;
    type Event = ();
    type Init<'a> = &'a TabView;
    type Message = CanvasInputPageMessage;

    async fn init(init: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (init) => {
                text: "Canvas Input",
            },
            cursor_combo: ComboBox = (&window),
            focus_button: Button = (&window) => {
                text: "Focus Canvas",
            },
            status_label: Label = (&window) => {
                text: "Hover, click, drag outside bounds, scroll, right-click for popup menu, or type in the canvas.",
            },
            canvas: Canvas = (&window),
            context_menu: PopupMenu = (()),
            cm_reset_item: MenuItem = (&context_menu) => {
                text: "Reset View",
            },
            cm_zoom_submenu: PopupMenuItem = (&context_menu) => {
                text: "Zoom Preset",
            },
            cm_zoom_50: RadioMenuItem = (&cm_zoom_submenu) => {
                text: "50%",
            },
            cm_zoom_100: RadioMenuItem = (&cm_zoom_submenu) => {
                text: "100%",
            },
            cm_zoom_200: RadioMenuItem = (&cm_zoom_submenu) => {
                text: "200%",
            },
            cm_zoom_group: RadioGroup<RadioMenuItem> = ([cm_zoom_50, cm_zoom_100, cm_zoom_200]) => {
                selection: 1,
            },
            cm_sep_item: SeparatorMenuItem = (&context_menu),
            cm_crosshair_item: CheckMenuItem = (&context_menu) => {
                text: "Show Crosshair",
                checked: true,
            },
            cm_disabled_item: MenuItem = (&context_menu) => {
                text: "Disabled Action",
                enabled: false,
            },
        }
        cm_zoom_group
            .selection_prop()?
            .bind(sender, CanvasInputPageMessage::ContextMenuZoom);
        cm_crosshair_item
            .checked_prop()?
            .bind(sender, CanvasInputPageMessage::ContextMenuCrosshair);

        for (name, _) in CURSORS {
            cursor_combo.push(name)?;
        }
        cursor_combo.set_selection(2)?; // OpenHand
        canvas.set_cursor(CursorShape::OpenHand)?;

        Ok(Self {
            window,
            cursor_combo,
            focus_button,
            status_label,
            canvas,
            context_menu,
            cm_reset_item,
            cm_zoom_submenu,
            cm_zoom_group,
            cm_sep_item,
            cm_crosshair_item,
            cm_disabled_item,
            selected_cursor: CursorShape::OpenHand,
            focused: false,
            hovered: false,
            dragging: false,
            drag_origin: Point::zero(),
            pan_start: Vector::zero(),
            pan: Vector::zero(),
            zoom: 1.0,
            show_crosshair: true,
            pointer_pos: None,
            last_context_menu: None,
            context_menu_dismiss_count: 0,
            last_event: "Ready".to_string(),
            last_key: "None".to_string(),
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.cursor_combo => {
                ComboBoxEvent::Select => CanvasInputPageMessage::SelectCursor,
            },
            self.focus_button => {
                ButtonEvent::Click => CanvasInputPageMessage::RequestFocus,
            },
            self.status_label => {},
            self.context_menu => {
                PopupMenuEvent::Dismissed => CanvasInputPageMessage::ContextMenuDismissed,
            },
            self.cm_reset_item => {
                MenuItemEvent::Click => CanvasInputPageMessage::ContextMenuResetView,
            },
            self.cm_zoom_submenu => {},
            self.cm_zoom_group => {},
            self.cm_crosshair_item => {},
            self.canvas => {
                CanvasEvent::MouseMove(ev) => CanvasInputPageMessage::MouseMove(ev),
                CanvasEvent::MouseEnter => CanvasInputPageMessage::MouseEnter,
                CanvasEvent::MouseLeave => CanvasInputPageMessage::MouseLeave,
                CanvasEvent::MouseDown(ev) => CanvasInputPageMessage::MouseDown(ev),
                CanvasEvent::MouseUp(ev) => CanvasInputPageMessage::MouseUp(ev),
                CanvasEvent::MouseWheel(ev) => CanvasInputPageMessage::MouseWheel(ev),
                CanvasEvent::KeyDown(ev) => CanvasInputPageMessage::KeyDown(ev),
                CanvasEvent::KeyUp(ev) => CanvasInputPageMessage::KeyUp(ev),
                CanvasEvent::KeyChar(c) => CanvasInputPageMessage::KeyChar(c),
                CanvasEvent::FocusIn => CanvasInputPageMessage::FocusIn,
                CanvasEvent::FocusOut => CanvasInputPageMessage::FocusOut,
                CanvasEvent::ContextMenu(p) => CanvasInputPageMessage::ContextMenu(p),
            },
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.cursor_combo,
            self.focus_button,
            self.status_label,
            self.context_menu,
            self.cm_reset_item,
            self.cm_zoom_submenu,
            self.cm_zoom_group,
            self.cm_crosshair_item,
            self.canvas
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            CanvasInputPageMessage::Redraw => Ok(true),
            CanvasInputPageMessage::SelectCursor => {
                if let Some(idx) = self.cursor_combo.selection()?
                    && let Some((_, shape)) = CURSORS.get(idx)
                {
                    self.selected_cursor = *shape;
                    if !self.dragging {
                        self.canvas.set_cursor(*shape)?;
                    }
                }
                Ok(true)
            }
            CanvasInputPageMessage::RequestFocus => {
                self.canvas.focus()?;
                self.focused = self.canvas.is_focused()?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseMove(ev) => {
                self.pointer_pos = Some(ev.pos);
                if self.dragging {
                    self.pan = self.pan_start + (ev.pos - self.drag_origin);
                }
                self.last_event = format!(
                    "Move ({:.1}, {:.1}) mods={:?}{}",
                    ev.pos.x,
                    ev.pos.y,
                    ev.modifiers,
                    if self.dragging { " [CAPTURED]" } else { "" }
                );
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseEnter => {
                self.hovered = true;
                self.last_event = "MouseEnter".to_string();
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseLeave => {
                self.hovered = false;
                self.last_event = "MouseLeave".to_string();
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseDown(ev) => {
                self.pointer_pos = Some(ev.pos);
                if ev.button == MouseButton::Left {
                    self.dragging = true;
                    self.drag_origin = ev.pos;
                    self.pan_start = self.pan;
                    self.canvas.set_mouse_capture(true)?;
                    self.canvas.set_cursor(CursorShape::ClosedHand)?;
                    if ev.click_count >= 2 {
                        self.pan = Vector::zero();
                        self.zoom = 1.0;
                    }
                }
                self.last_event = format!(
                    "Down {:?} {}x at ({:.1}, {:.1}) mods={:?}",
                    ev.button, ev.click_count, ev.pos.x, ev.pos.y, ev.modifiers
                );
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseUp(ev) => {
                self.pointer_pos = Some(ev.pos);
                if ev.button == MouseButton::Left && self.dragging {
                    self.dragging = false;
                    self.canvas.set_mouse_capture(false)?;
                    self.canvas.set_cursor(self.selected_cursor)?;
                }
                self.last_event = format!(
                    "Up {:?} {}x at ({:.1}, {:.1}) mods={:?}",
                    ev.button, ev.click_count, ev.pos.x, ev.pos.y, ev.modifiers
                );
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::MouseWheel(ev) => {
                let factor = match ev.mode {
                    WheelDeltaMode::Lines => 1.0 + ev.delta.y * 0.05,
                    WheelDeltaMode::Pixels => 1.0 + ev.delta.y * 0.004,
                };
                self.zoom = (self.zoom * factor.clamp(0.5, 2.0)).clamp(0.25, 4.0);
                self.last_event = format!(
                    "Wheel {:?} ({:.2}, {:.2}) at ({:.1}, {:.1}) mods={:?}",
                    ev.mode, ev.delta.x, ev.delta.y, ev.pos.x, ev.pos.y, ev.modifiers
                );
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::KeyDown(ev) => {
                self.last_key = format!(
                    "KeyDown {:?} mods={:?} repeat={}",
                    ev.code, ev.modifiers, ev.is_repeat
                );
                Ok(true)
            }
            CanvasInputPageMessage::KeyUp(ev) => {
                self.last_key = format!("KeyUp {:?} mods={:?}", ev.code, ev.modifiers);
                Ok(true)
            }
            CanvasInputPageMessage::KeyChar(c) => {
                self.last_key = format!("KeyChar {c:?}");
                Ok(true)
            }
            CanvasInputPageMessage::FocusIn => {
                self.focused = true;
                Ok(true)
            }
            CanvasInputPageMessage::FocusOut => {
                self.focused = false;
                Ok(true)
            }
            CanvasInputPageMessage::ContextMenu(p) => {
                self.last_context_menu = Some(p);
                self.last_event = format!("ContextMenu at ({:.1}, {:.1})", p.x, p.y);
                self.status_label.set_text(&self.last_event)?;
                self.context_menu.popup_on_widget(&self.canvas, p)?;
                Ok(true)
            }
            CanvasInputPageMessage::ContextMenuResetView => {
                self.pan = Vector::zero();
                self.zoom = 1.0;
                self.cm_zoom_group.set_selection(1)?;
                self.last_event = "PopupMenu: Reset View".to_string();
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::ContextMenuZoom(idx) => {
                self.zoom = match idx {
                    Some(0) => 0.5,
                    Some(2) => 2.0,
                    _ => 1.0,
                };
                self.last_event = format!("PopupMenu: Zoom {:.0}%", self.zoom * 100.0);
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::ContextMenuCrosshair(show) => {
                self.show_crosshair = show;
                self.last_event = format!("PopupMenu: Show Crosshair = {show}");
                self.status_label.set_text(&self.last_event)?;
                Ok(true)
            }
            CanvasInputPageMessage::ContextMenuDismissed => {
                self.context_menu_dismiss_count += 1;
                Ok(true)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        {
            let mut top_bar = layout! {
                Grid::from_str("auto,auto,1*", "auto").unwrap(),
                self.cursor_combo => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
                self.focus_button => { column: 1, row: 0, margin: Margin::new_all_same(4.0) },
                self.status_label => { column: 2, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
            };
            let mut root = layout! {
                Grid::from_str("1*", "auto,1*").unwrap(),
                top_bar => { column: 0, row: 0 },
                self.canvas => { column: 0, row: 1, margin: Margin::new_all_same(8.0) },
            };
            root.set_size(csize)?;
        }

        let size = self.canvas.size()?;
        if size.width <= 0.0 || size.height <= 0.0 {
            return Ok(());
        }
        let colors = SystemColors::current()
            .unwrap_or_else(|_| SystemColors::light_default(Color::new(0x00, 0x78, 0xD4, 0xFF)));

        let mut ctx = self.canvas.context()?;
        ctx.fill_rect(
            SolidColorBrush::new(colors.control_background),
            Rect::new(Point::zero(), size),
        )?;

        // Draw pannable/zoomable target card
        let card_size = Size::new(160.0 * self.zoom, 100.0 * self.zoom);
        let card_origin = Point::new(
            (size.width - card_size.width) / 2.0 + self.pan.x,
            (size.height - card_size.height) / 2.0 + self.pan.y,
        );
        let card_rect = Rect::new(card_origin, card_size);
        ctx.fill_round_rect(
            SolidColorBrush::new(colors.window_background),
            card_rect,
            Size::new(8.0, 8.0),
        )?;
        let card_pen = BrushPen::new(
            SolidColorBrush::new(if self.dragging {
                colors.accent
            } else {
                colors.border
            }),
            if self.dragging { 2.5 } else { 1.5 },
        );
        ctx.draw_round_rect(&card_pen, card_rect, Size::new(8.0, 8.0))?;

        let font = FontBuilder::new().family("Arial").size(12.0).build();
        let text_brush = SolidColorBrush::new(colors.text);
        ctx.draw_str(
            &text_brush,
            font.clone(),
            RelativePoint::new(0.5, 0.5),
            Point::new(
                card_origin.x + card_size.width / 2.0,
                card_origin.y + card_size.height / 2.0,
            ),
            format!("Drag me! ({:.0}%)", self.zoom * 100.0),
        )?;

        // Draw crosshair at current pointer location
        if self.show_crosshair
            && let Some(pos) = self.pointer_pos
        {
            let guide_pen = BrushPen::new(SolidColorBrush::new(colors.separator), 1.0);
            ctx.draw_line(
                &guide_pen,
                Point::new(pos.x, 0.0),
                Point::new(pos.x, size.height),
            )?;
            ctx.draw_line(
                &guide_pen,
                Point::new(0.0, pos.y),
                Point::new(size.width, pos.y),
            )?;
        }

        // Draw context menu marker
        if let Some(cm) = self.last_context_menu {
            let cm_rect = Rect::new(Point::new(cm.x - 5.0, cm.y - 5.0), Size::new(10.0, 10.0));
            ctx.fill_ellipse(SolidColorBrush::new(colors.accent), cm_rect)?;
        }

        // Draw status overlay
        let info = format!(
            "Focused: {} | Hovered: {} | Dragging: {} | Pan: ({:.0}, {:.0}) | Menu closes: \
             {}\nKey: {}",
            self.focused,
            self.hovered,
            self.dragging,
            self.pan.x,
            self.pan.y,
            self.context_menu_dismiss_count,
            self.last_key
        );
        ctx.draw_str(
            &text_brush,
            font,
            RelativePoint::new(0.0, 0.0),
            Point::new(10.0, 10.0),
            info,
        )?;

        // Draw border / focus ring
        let border_pen = BrushPen::new(
            SolidColorBrush::new(if self.focused {
                colors.accent
            } else {
                colors.border
            }),
            if self.focused { 3.0 } else { 1.0 },
        );
        ctx.draw_rect(
            &border_pen,
            Rect::new(
                Point::new(1.5, 1.5),
                Size::new((size.width - 3.0).max(0.0), (size.height - 3.0).max(0.0)),
            ),
        )?;

        Ok(())
    }
}
