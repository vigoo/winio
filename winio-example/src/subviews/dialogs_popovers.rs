use std::time::Duration;

use winio::prelude::*;

use crate::{Error, Result};

const EDGES: [(&str, PopoverEdge); 4] = [
    ("Bottom", PopoverEdge::Bottom),
    ("Top", PopoverEdge::Top),
    ("Left", PopoverEdge::Left),
    ("Right", PopoverEdge::Right),
];

const PRESETS: [&str; 3] = ["Low", "Medium", "High"];

#[derive(Debug, Clone)]
pub enum SettingsDialogResult {
    Accepted {
        name: String,
        preset: String,
        opacity: usize,
        ticks: usize,
    },
    Cancelled,
    Closed,
}

pub struct SettingsDialog {
    dialog: Child<Dialog>,
    name_label: Child<Label>,
    name_edit: Child<Edit>,
    preset_label: Child<Label>,
    preset_combo: Child<ComboBox>,
    opacity_label: Child<Label>,
    opacity_slider: Child<Slider>,
    timer_label: Child<Label>,
    timer: Child<Timer>,
    ok_button: Child<Button>,
    cancel_button: Child<Button>,
    ticks: usize,
}

#[derive(Debug)]
pub enum SettingsDialogMessage {
    Redraw,
    Tick,
    OpacityChanged(usize),
    Accept,
    Cancel,
    Close,
}

impl Component for SettingsDialog {
    type Error = Error;
    type Event = SettingsDialogResult;
    type Init<'a> = DialogInit<'a>;
    type Message = SettingsDialogMessage;

    async fn init(init: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            dialog: Dialog = (init) => {
                text: "Export Settings (Modal Dialog)",
                size: Size::new(400.0, 260.0),
            },
            name_label: Label = (&dialog) => {
                text: "Name:",
            },
            name_edit: Edit = (&dialog) => {
                text: "vacation-2026.jpg",
            },
            preset_label: Label = (&dialog) => {
                text: "Quality:",
            },
            preset_combo: ComboBox = (&dialog),
            opacity_label: Label = (&dialog) => {
                text: "Opacity: 85%",
            },
            opacity_slider: Slider = (&dialog) => {
                minimum: 0,
                maximum: 100,
                pos: 85,
            },
            timer_label: Label = (&dialog) => {
                text: "Async timer ticks while modal: 0",
            },
            timer: Timer = (Duration::from_millis(200)),
            ok_button: Button = (&dialog) => {
                text: "OK",
            },
            cancel_button: Button = (&dialog) => {
                text: "Cancel",
            },
        }

        for preset in PRESETS {
            preset_combo.push(preset)?;
        }
        preset_combo.set_selection(2)?;
        opacity_slider
            .pos_prop()?
            .bind(sender, SettingsDialogMessage::OpacityChanged);

        dialog.set_default_button(Some(&ok_button))?;
        dialog.center_on_owner()?;
        dialog.show()?;

        Ok(Self {
            dialog,
            name_label,
            name_edit,
            preset_label,
            preset_combo,
            opacity_label,
            opacity_slider,
            timer_label,
            timer,
            ok_button,
            cancel_button,
            ticks: 0,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.dialog => {
                DialogEvent::Resize => SettingsDialogMessage::Redraw,
                DialogEvent::Accept => SettingsDialogMessage::Accept,
                DialogEvent::Cancel => SettingsDialogMessage::Cancel,
                DialogEvent::Close => SettingsDialogMessage::Close,
            },
            self.name_label => {},
            self.name_edit => {},
            self.preset_label => {},
            self.preset_combo => {},
            self.opacity_label => {},
            self.opacity_slider => {},
            self.timer_label => {},
            self.timer => {
                TimerEvent::Tick => SettingsDialogMessage::Tick,
            },
            self.ok_button => {
                ButtonEvent::Click => SettingsDialogMessage::Accept,
            },
            self.cancel_button => {
                ButtonEvent::Click => SettingsDialogMessage::Cancel,
            },
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.dialog,
            self.name_label,
            self.name_edit,
            self.preset_label,
            self.preset_combo,
            self.opacity_label,
            self.opacity_slider,
            self.timer_label,
            self.timer,
            self.ok_button,
            self.cancel_button
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            SettingsDialogMessage::Redraw => Ok(true),
            SettingsDialogMessage::Tick => {
                self.ticks += 1;
                self.timer_label
                    .set_text(format!("Async timer ticks while modal: {}", self.ticks))?;
                Ok(true)
            }
            SettingsDialogMessage::OpacityChanged(pos) => {
                self.opacity_label.set_text(format!("Opacity: {pos}%"))?;
                Ok(true)
            }
            SettingsDialogMessage::Accept => {
                let name = self.name_edit.text()?;
                let preset = self
                    .preset_combo
                    .selection()?
                    .and_then(|i| PRESETS.get(i))
                    .copied()
                    .unwrap_or("Medium")
                    .to_string();
                let opacity = self.opacity_slider.pos()?;
                self.dialog.hide()?;
                sender.output(SettingsDialogResult::Accepted {
                    name,
                    preset,
                    opacity,
                    ticks: self.ticks,
                });
                Ok(false)
            }
            SettingsDialogMessage::Cancel => {
                self.dialog.hide()?;
                sender.output(SettingsDialogResult::Cancelled);
                Ok(false)
            }
            SettingsDialogMessage::Close => {
                self.dialog.hide()?;
                sender.output(SettingsDialogResult::Closed);
                Ok(false)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.dialog.client_size()?;
        let mut buttons = layout! {
            Grid::from_str("1*,auto,auto", "auto").unwrap(),
            self.ok_button => { column: 1, row: 0, width: 84.0, margin: Margin::new_all_same(4.0) },
            self.cancel_button => { column: 2, row: 0, width: 84.0, margin: Margin::new_all_same(4.0) },
        };
        let mut root = layout! {
            Grid::from_str("auto,1*", "auto,auto,auto,1*,auto").unwrap(),
            self.name_label => { column: 0, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(8.0) },
            self.name_edit => { column: 1, row: 0, halign: HAlign::Stretch, margin: Margin::new_all_same(8.0) },
            self.preset_label => { column: 0, row: 1, valign: VAlign::Center, margin: Margin::new_all_same(8.0) },
            self.preset_combo => { column: 1, row: 1, halign: HAlign::Stretch, margin: Margin::new_all_same(8.0) },
            self.opacity_label => { column: 0, row: 2, valign: VAlign::Center, margin: Margin::new_all_same(8.0) },
            self.opacity_slider => { column: 1, row: 2, halign: HAlign::Stretch, margin: Margin::new_all_same(8.0) },
            self.timer_label => { column: 0, row: 3, column_span: 2, valign: VAlign::Center, margin: Margin::new_all_same(8.0) },
            buttons => { column: 0, row: 4, column_span: 2, margin: Margin::new_all_same(6.0) },
        };
        root.set_size(csize)?;
        Ok(())
    }
}

pub struct DialogsPopoversPage {
    window: Child<TabViewItem>,
    open_dialog_btn: Child<Button>,
    resizable_check: Child<CheckBox>,
    sheet_check: Child<CheckBox>,
    dialog_result_label: Child<Label>,
    edge_combo: Child<ComboBox>,
    show_popover_btn: Child<Button>,
    popover_status_label: Child<Label>,
    pin_canvas: Child<Canvas>,
    popover: Option<Child<Popover>>,
    popover_label: Option<Child<Label>>,
    popover_ping_btn: Option<Child<Button>>,
    popover_close_btn: Option<Child<Button>>,
    selected_edge: PopoverEdge,
    last_pin: Option<Point>,
    popover_pings: usize,
    popover_dismissals: usize,
}

#[derive(Debug)]
pub enum DialogsPopoversPageEvent {
    OpenDialog { resizable: bool, sheet: bool },
}

#[derive(Debug)]
pub enum DialogsPopoversPageMessage {
    Redraw,
    OpenDialog,
    DialogFinished(SettingsDialogResult),
    SelectEdge,
    ShowButtonPopover,
    CanvasClick(MouseEvent),
    PopoverPing,
    PopoverClose,
    PopoverDismissed,
}

impl Component for DialogsPopoversPage {
    type Error = Error;
    type Event = DialogsPopoversPageEvent;
    type Init<'a> = (&'a TabView, BorrowedWindow<'a>);
    type Message = DialogsPopoversPageMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let (tabview, owner_window) = init;
        init! {
            window: TabViewItem = (tabview) => {
                text: "Dialogs & Popovers",
            },
            open_dialog_btn: Button = (&window) => {
                text: "Open Modal Dialog",
            },
            resizable_check: CheckBox = (&window) => {
                text: "Resizable",
                checked: true,
            },
            sheet_check: CheckBox = (&window) => {
                text: "Sheet (macOS)",
                checked: false,
            },
            dialog_result_label: Label = (&window) => {
                text: "Dialog result: (not opened yet)",
            },
            edge_combo: ComboBox = (&window),
            show_popover_btn: Button = (&window) => {
                text: "Show Button Popover",
            },
            popover_status_label: Label = (&window) => {
                text: "Click 'Show Button Popover' or click anywhere in the pin canvas below.",
            },
            pin_canvas: Canvas = (&window),
        }

        for (name, _) in EDGES {
            edge_combo.push(name)?;
        }
        edge_combo.set_selection(0)?;

        let (popover, popover_label, popover_ping_btn, popover_close_btn) =
            match Child::<Popover>::init(owner_window).await {
                Ok(popover) => {
                    let mut lbl = Child::<Label>::init(popover.as_container()).await?;
                    lbl.set_text("Popover card! Click outside or press Esc.")?;
                    let mut ping = Child::<Button>::init(popover.as_container()).await?;
                    ping.set_text("Ping (0)")?;
                    let mut close = Child::<Button>::init(popover.as_container()).await?;
                    close.set_text("Close")?;
                    (Some(popover), Some(lbl), Some(ping), Some(close))
                }
                Err(_) => (None, None, None, None),
            };

        Ok(Self {
            window,
            open_dialog_btn,
            resizable_check,
            sheet_check,
            dialog_result_label,
            edge_combo,
            show_popover_btn,
            popover_status_label,
            pin_canvas,
            popover,
            popover_label,
            popover_ping_btn,
            popover_close_btn,
            selected_edge: PopoverEdge::Bottom,
            last_pin: None,
            popover_pings: 0,
            popover_dismissals: 0,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let base_fut = async {
            start! {
                sender,
                self.window => {},
                self.open_dialog_btn => {
                    ButtonEvent::Click => DialogsPopoversPageMessage::OpenDialog,
                },
                self.resizable_check => {},
                self.sheet_check => {},
                self.dialog_result_label => {},
                self.edge_combo => {
                    ComboBoxEvent::Select => DialogsPopoversPageMessage::SelectEdge,
                },
                self.show_popover_btn => {
                    ButtonEvent::Click => DialogsPopoversPageMessage::ShowButtonPopover,
                },
                self.popover_status_label => {},
                self.pin_canvas => {
                    CanvasEvent::MouseDown(ev) => DialogsPopoversPageMessage::CanvasClick(ev),
                },
            }
        };
        let pop_fut = async {
            if let Some(popover) = &mut self.popover {
                popover
                    .start(sender, |e| match e {
                        PopoverEvent::Dismissed => {
                            Some(DialogsPopoversPageMessage::PopoverDismissed)
                        }
                        _ => None,
                    })
                    .await
            } else {
                std::future::pending().await
            }
        };
        let ping_fut = async {
            if let Some(btn) = &mut self.popover_ping_btn {
                btn.start(sender, |e| match e {
                    ButtonEvent::Click => Some(DialogsPopoversPageMessage::PopoverPing),
                    _ => None,
                })
                .await
            } else {
                std::future::pending().await
            }
        };
        let close_fut = async {
            if let Some(btn) = &mut self.popover_close_btn {
                btn.start(sender, |e| match e {
                    ButtonEvent::Click => Some(DialogsPopoversPageMessage::PopoverClose),
                    _ => None,
                })
                .await
            } else {
                std::future::pending().await
            }
        };
        futures_util::join!(base_fut, pop_fut, ping_fut, close_fut).0
    }

    async fn update_children(&mut self) -> Result<bool> {
        let f_pop = async {
            if let Some(p) = &mut self.popover {
                p.update().await
            } else {
                Ok(false)
            }
        };
        let f_lbl = async {
            if let Some(l) = &mut self.popover_label {
                l.update().await
            } else {
                Ok(false)
            }
        };
        let f_ping = async {
            if let Some(b) = &mut self.popover_ping_btn {
                b.update().await
            } else {
                Ok(false)
            }
        };
        let f_close = async {
            if let Some(b) = &mut self.popover_close_btn {
                b.update().await
            } else {
                Ok(false)
            }
        };
        try_join_update!(
            self.window.update(),
            self.open_dialog_btn.update(),
            self.resizable_check.update(),
            self.sheet_check.update(),
            self.dialog_result_label.update(),
            self.edge_combo.update(),
            self.show_popover_btn.update(),
            self.popover_status_label.update(),
            self.pin_canvas.update(),
            f_pop,
            f_lbl,
            f_ping,
            f_close,
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            DialogsPopoversPageMessage::Redraw => Ok(true),
            DialogsPopoversPageMessage::OpenDialog => {
                let resizable = self.resizable_check.is_checked()?;
                let sheet = self.sheet_check.is_checked()?;
                sender.output(DialogsPopoversPageEvent::OpenDialog { resizable, sheet });
                Ok(false)
            }
            DialogsPopoversPageMessage::DialogFinished(res) => {
                let text = match res {
                    SettingsDialogResult::Accepted {
                        name,
                        preset,
                        opacity,
                        ticks,
                    } => format!(
                        "Dialog Accepted: name={name:?}, preset={preset}, opacity={opacity}%, \
                         modal_ticks={ticks}"
                    ),
                    SettingsDialogResult::Cancelled => "Dialog Cancelled (Escape / Cancel)".into(),
                    SettingsDialogResult::Closed => "Dialog Closed (titlebar X)".into(),
                };
                self.dialog_result_label.set_text(text)?;
                Ok(true)
            }
            DialogsPopoversPageMessage::SelectEdge => {
                if let Some(idx) = self.edge_combo.selection()?
                    && let Some((_, edge)) = EDGES.get(idx)
                {
                    self.selected_edge = *edge;
                }
                Ok(false)
            }
            DialogsPopoversPageMessage::ShowButtonPopover => {
                let size = self.show_popover_btn.size()?;
                Self::show_popover_at(
                    &mut self.popover,
                    &mut self.popover_label,
                    &mut self.popover_ping_btn,
                    &mut self.popover_close_btn,
                    &mut self.popover_status_label,
                    self.selected_edge,
                    self.show_popover_btn.as_widget(),
                    Rect::new(Point::zero(), size),
                    "Anchored to button",
                )?;
                Ok(true)
            }
            DialogsPopoversPageMessage::CanvasClick(ev) => {
                if ev.button == MouseButton::Left {
                    self.last_pin = Some(ev.pos);
                    let anchor_rect = Rect::new(
                        Point::new(ev.pos.x - 8.0, ev.pos.y - 8.0),
                        Size::new(16.0, 16.0),
                    );
                    let desc = format!("Pin at ({:.0}, {:.0})", ev.pos.x, ev.pos.y);
                    Self::show_popover_at(
                        &mut self.popover,
                        &mut self.popover_label,
                        &mut self.popover_ping_btn,
                        &mut self.popover_close_btn,
                        &mut self.popover_status_label,
                        self.selected_edge,
                        self.pin_canvas.as_widget(),
                        anchor_rect,
                        &desc,
                    )?;
                    return Ok(true);
                }
                Ok(false)
            }
            DialogsPopoversPageMessage::PopoverPing => {
                self.popover_pings += 1;
                if let Some(btn) = &mut self.popover_ping_btn {
                    btn.set_text(format!("Ping ({})", self.popover_pings))?;
                }
                self.popover_status_label.set_text(format!(
                    "Popover pings: {} | dismissals: {}",
                    self.popover_pings, self.popover_dismissals
                ))?;
                Ok(true)
            }
            DialogsPopoversPageMessage::PopoverClose => {
                if let Some(popover) = &mut self.popover {
                    popover.hide()?;
                }
                Ok(false)
            }
            DialogsPopoversPageMessage::PopoverDismissed => {
                self.popover_dismissals += 1;
                self.popover_status_label.set_text(format!(
                    "Popover dismissed! pings: {} | dismissals: {}",
                    self.popover_pings, self.popover_dismissals
                ))?;
                Ok(true)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        {
            let mut dlg_row = layout! {
                Grid::from_str("auto,auto,auto,1*", "auto").unwrap(),
                self.open_dialog_btn => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
                self.resizable_check => { column: 1, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
                self.sheet_check => { column: 2, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
                self.dialog_result_label => { column: 3, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
            };
            let mut pop_row = layout! {
                Grid::from_str("auto,auto,1*", "auto").unwrap(),
                self.edge_combo => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
                self.show_popover_btn => { column: 1, row: 0, margin: Margin::new_all_same(4.0) },
                self.popover_status_label => { column: 2, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
            };
            let mut root = layout! {
                Grid::from_str("1*", "auto,auto,1*").unwrap(),
                dlg_row => { column: 0, row: 0 },
                pop_row => { column: 0, row: 1 },
                self.pin_canvas => { column: 0, row: 2, margin: Margin::new_all_same(8.0) },
            };
            root.set_size(csize)?;
        }

        self.layout_popover()?;

        let size = self.pin_canvas.size()?;
        if size.width <= 0.0 || size.height <= 0.0 {
            return Ok(());
        }
        let colors = SystemColors::current()
            .unwrap_or_else(|_| SystemColors::light_default(Color::new(0x00, 0x78, 0xD4, 0xFF)));
        let mut ctx = self.pin_canvas.context()?;
        ctx.fill_rect(
            SolidColorBrush::new(colors.control_background),
            Rect::new(Point::zero(), size),
        )?;

        let border = BrushPen::new(SolidColorBrush::new(colors.border), 1.0);
        ctx.draw_rect(
            &border,
            Rect::new(
                Point::new(0.5, 0.5),
                Size::new((size.width - 1.0).max(0.0), (size.height - 1.0).max(0.0)),
            ),
        )?;

        let font = FontBuilder::new().family("Arial").size(12.0).build();
        let text_brush = SolidColorBrush::new(colors.text);
        ctx.draw_str(
            &text_brush,
            font,
            RelativePoint::new(0.0, 0.0),
            Point::new(12.0, 12.0),
            "Click anywhere (including near edges/corners) to anchor a floating Popover pin card.",
        )?;

        if let Some(pin) = self.last_pin {
            let pin_rect = Rect::new(Point::new(pin.x - 7.0, pin.y - 7.0), Size::new(14.0, 14.0));
            ctx.fill_ellipse(SolidColorBrush::new(colors.accent), pin_rect)?;
        }
        Ok(())
    }
}

impl DialogsPopoversPage {
    #[allow(clippy::too_many_arguments)]
    fn show_popover_at(
        popover: &mut Option<Child<Popover>>,
        popover_label: &mut Option<Child<Label>>,
        popover_ping_btn: &mut Option<Child<Button>>,
        popover_close_btn: &mut Option<Child<Button>>,
        status_label: &mut Child<Label>,
        selected_edge: PopoverEdge,
        anchor: BorrowedWidget<'_>,
        anchor_rect: Rect,
        title: &str,
    ) -> Result<()> {
        let content_size = Size::new(240.0, 108.0);
        if let Some(lbl) = popover_label {
            lbl.set_text(format!("{title} ({selected_edge:?})"))?;
        }
        if let Some(pop) = popover {
            // Lay out children at the target content size before showing so the
            // popover never flashes unlaid-out controls on its first frame.
            Self::layout_popover_with_size(
                content_size,
                popover_label,
                popover_ping_btn,
                popover_close_btn,
            )?;
            match pop.show_anchored(anchor, anchor_rect, selected_edge, content_size) {
                Ok(()) => {
                    let actual_size = pop.content_size()?;
                    if actual_size != content_size {
                        Self::layout_popover_with_size(
                            actual_size,
                            popover_label,
                            popover_ping_btn,
                            popover_close_btn,
                        )?;
                    }
                }
                Err(e) => {
                    status_label.set_text(format!("Popover unavailable on this backend: {e}"))?;
                }
            }
        } else {
            status_label.set_text("Popover unavailable on this backend")?;
        }
        Ok(())
    }

    fn layout_popover(&mut self) -> Result<()> {
        let Some(popover) = &self.popover else {
            return Ok(());
        };
        let size = popover.content_size()?;
        Self::layout_popover_with_size(
            size,
            &mut self.popover_label,
            &mut self.popover_ping_btn,
            &mut self.popover_close_btn,
        )
    }

    fn layout_popover_with_size(
        size: Size,
        popover_label: &mut Option<Child<Label>>,
        popover_ping_btn: &mut Option<Child<Button>>,
        popover_close_btn: &mut Option<Child<Button>>,
    ) -> Result<()> {
        if size.width <= 0.0 || size.height <= 0.0 {
            return Ok(());
        }
        if let (Some(lbl), Some(ping), Some(close)) =
            (popover_label, popover_ping_btn, popover_close_btn)
        {
            let mut btn_row = layout! {
                Grid::from_str("1*,1*", "auto").unwrap(),
                *ping => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
                *close => { column: 1, row: 0, margin: Margin::new_all_same(4.0) },
            };
            let mut panel = layout! {
                Grid::from_str("1*", "1*,auto").unwrap(),
                *lbl => { column: 0, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(8.0) },
                btn_row => { column: 0, row: 1, margin: Margin::new_all_same(4.0) },
            };
            panel.set_size(size)?;
        }
        Ok(())
    }
}
