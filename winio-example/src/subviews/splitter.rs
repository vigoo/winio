use winio::prelude::*;

use crate::{Error, Result};

struct SplitterPanes {
    outer: Child<Splitter>,
    inner: Child<Splitter>,
    sidebar_title: Child<Label>,
    sidebar_list: Child<ListBox>,
    sidebar_add_btn: Child<Button>,
    workspace_canvas: Child<Canvas>,
    inspector_title: Child<Label>,
    inspector_note: Child<Edit>,
    inspector_slider: Child<Slider>,
}

pub struct SplitterPage {
    window: Child<TabViewItem>,
    reset_btn: Child<Button>,
    lock_check: Child<CheckBox>,
    status_label: Child<Label>,
    panes: Option<SplitterPanes>,
    album_counter: usize,
    move_events: usize,
}

#[derive(Debug)]
pub enum SplitterPageEvent {}

#[derive(Debug)]
pub enum SplitterPageMessage {
    Redraw,
    ResetSplits,
    ToggleLock,
    OuterMoved,
    InnerMoved,
    AddAlbum,
}

impl Component for SplitterPage {
    type Error = Error;
    type Event = SplitterPageEvent;
    type Init<'a> = &'a TabView;
    type Message = SplitterPageMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (init) => {
                text: "Splitter",
            },
            reset_btn: Button = (&window) => {
                text: "Reset Splits",
            },
            lock_check: CheckBox = (&window) => {
                text: "Lock Dividers",
                checked: false,
            },
            status_label: Label = (&window) => {
                text: "Drag the horizontal or vertical divider to resize panes.",
            },
        }

        let panes = match Child::<Splitter>::init((&window, Orient::Horizontal)).await {
            Ok(mut outer) => {
                outer.set_min_sizes(140.0, 240.0)?;
                outer.set_split_pos(210.0)?;

                let mut inner = Child::<Splitter>::init((outer.second(), Orient::Vertical)).await?;
                inner.set_min_sizes(120.0, 96.0)?;
                inner.set_split_pos(250.0)?;

                init! {
                    sidebar_title: Label = (outer.first()) => {
                        text: "Sidebar (min 140px)",
                    },
                    sidebar_list: ListBox = (outer.first()),
                    sidebar_add_btn: Button = (outer.first()) => {
                        text: "Add Album",
                    },
                    workspace_canvas: Canvas = (inner.first()),
                    inspector_title: Label = (inner.second()) => {
                        text: "Inspector (min 96px)",
                    },
                    inspector_note: Edit = (inner.second()) => {
                        text: "Drag either divider; controls re-layout live.",
                    },
                    inspector_slider: Slider = (inner.second()) => {
                        minimum: 0,
                        maximum: 100,
                        pos: 50,
                    },
                }

                for item in [
                    "Favorites",
                    "2026 Trips",
                    "Portraits",
                    "RAW Archive",
                    "Exports",
                ] {
                    sidebar_list.push(item)?;
                }

                Some(SplitterPanes {
                    outer,
                    inner,
                    sidebar_title,
                    sidebar_list,
                    sidebar_add_btn,
                    workspace_canvas,
                    inspector_title,
                    inspector_note,
                    inspector_slider,
                })
            }
            Err(_) => {
                status_label.set_text("Splitter is not supported on this platform.")?;
                None
            }
        };

        Ok(Self {
            window,
            reset_btn,
            lock_check,
            status_label,
            panes,
            album_counter: 1,
            move_events: 0,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let top_fut = async {
            start! {
                sender,
                self.window => {},
                self.reset_btn => {
                    ButtonEvent::Click => SplitterPageMessage::ResetSplits,
                },
                self.lock_check => {
                    CheckBoxEvent::Click => SplitterPageMessage::ToggleLock,
                },
                self.status_label => {},
            }
        };
        let panes_fut = async {
            if let Some(panes) = &mut self.panes {
                start! {
                    sender,
                    panes.outer => {
                        SplitterEvent::Moved(_) => SplitterPageMessage::OuterMoved,
                    },
                    panes.inner => {
                        SplitterEvent::Moved(_) => SplitterPageMessage::InnerMoved,
                    },
                    panes.sidebar_title => {},
                    panes.sidebar_list => {},
                    panes.sidebar_add_btn => {
                        ButtonEvent::Click => SplitterPageMessage::AddAlbum,
                    },
                    panes.workspace_canvas => {},
                    panes.inspector_title => {},
                    panes.inspector_note => {},
                    panes.inspector_slider => {},
                }
            } else {
                std::future::pending().await
            }
        };
        let (never, _) = futures_util::future::join(top_fut, panes_fut).await;
        never
    }

    async fn update_children(&mut self) -> Result<bool> {
        let panes_fut = async {
            if let Some(panes) = &mut self.panes {
                try_join_update!(
                    panes.outer.update(),
                    panes.inner.update(),
                    panes.sidebar_title.update(),
                    panes.sidebar_list.update(),
                    panes.sidebar_add_btn.update(),
                    panes.workspace_canvas.update(),
                    panes.inspector_title.update(),
                    panes.inspector_note.update(),
                    panes.inspector_slider.update(),
                )
            } else {
                Ok::<bool, Error>(false)
            }
        };
        try_join_update!(
            self.window.update(),
            self.reset_btn.update(),
            self.lock_check.update(),
            self.status_label.update(),
            panes_fut,
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            SplitterPageMessage::Redraw => Ok(true),
            SplitterPageMessage::ResetSplits => {
                if let Some(panes) = &mut self.panes {
                    panes.outer.set_split_pos(210.0)?;
                    panes.inner.set_split_pos(250.0)?;
                    self.update_status()?;
                }
                Ok(true)
            }
            SplitterPageMessage::ToggleLock => {
                let locked = self.lock_check.is_checked()?;
                if let Some(panes) = &mut self.panes {
                    panes.outer.set_enabled(!locked)?;
                    panes.inner.set_enabled(!locked)?;
                    self.update_status()?;
                }
                Ok(true)
            }
            SplitterPageMessage::OuterMoved | SplitterPageMessage::InnerMoved => {
                self.move_events += 1;
                self.update_status()?;
                Ok(true)
            }
            SplitterPageMessage::AddAlbum => {
                if let Some(panes) = &mut self.panes {
                    panes
                        .sidebar_list
                        .push(format!("Album #{}", self.album_counter))?;
                    self.album_counter += 1;
                }
                Ok(true)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        let mut toolbar = layout! {
            Grid::from_str("auto,auto,1*", "auto").unwrap(),
            self.reset_btn => { column: 0, row: 0, margin: Margin::new_all_same(4.0) },
            self.lock_check => { column: 1, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
            self.status_label => { column: 2, row: 0, valign: VAlign::Center, margin: Margin::new_all_same(4.0) },
        };

        if let Some(panes) = &mut self.panes {
            let mut root = layout! {
                Grid::from_str("1*", "auto,1*").unwrap(),
                toolbar => { column: 0, row: 0 },
                panes.outer => { column: 0, row: 1, margin: Margin::new_all_same(6.0) },
            };
            root.set_size(csize)?;

            let left_size = panes.outer.first_size()?;
            let mut left_layout = layout! {
                Grid::from_str("1*", "auto,1*,auto").unwrap(),
                panes.sidebar_title => { column: 0, row: 0, margin: Margin::new_all_same(6.0) },
                panes.sidebar_list => { column: 0, row: 1, margin: Margin::new(0.0, 6.0, 0.0, 6.0) },
                panes.sidebar_add_btn => { column: 0, row: 2, margin: Margin::new_all_same(6.0) },
            };
            left_layout.set_size(left_size)?;

            let right_size = panes.outer.second_size()?;
            panes.inner.set_loc(Point::zero())?;
            panes.inner.set_size(right_size)?;

            let top_size = panes.inner.first_size()?;
            panes.workspace_canvas.set_loc(Point::zero())?;
            panes.workspace_canvas.set_size(top_size)?;

            let bottom_size = panes.inner.second_size()?;
            let mut bottom_layout = layout! {
                Grid::from_str("1*", "auto,auto,auto").unwrap(),
                panes.inspector_title => { column: 0, row: 0, margin: Margin::new_all_same(6.0) },
                panes.inspector_note => { column: 0, row: 1, halign: HAlign::Stretch, margin: Margin::new(0.0, 6.0, 6.0, 6.0) },
                panes.inspector_slider => { column: 0, row: 2, halign: HAlign::Stretch, margin: Margin::new(0.0, 6.0, 6.0, 6.0) },
            };
            bottom_layout.set_size(bottom_size)?;

            Self::paint_workspace(
                &mut panes.workspace_canvas,
                left_size,
                top_size,
                bottom_size,
            )?;
        } else {
            let mut root = layout! {
                Grid::from_str("1*", "auto,1*").unwrap(),
                toolbar => { column: 0, row: 0 },
            };
            root.set_size(csize)?;
        }
        Ok(())
    }
}

impl SplitterPage {
    fn update_status(&mut self) -> Result<()> {
        if let Some(panes) = &self.panes {
            let outer_pos = panes.outer.split_pos()?;
            let inner_pos = panes.inner.split_pos()?;
            let locked = if panes.outer.is_enabled()? {
                "unlocked"
            } else {
                "locked"
            };
            self.status_label.set_text(format!(
                "Outer X={outer_pos:.0}px | Inner Y={inner_pos:.0}px | moves={} ({locked})",
                self.move_events
            ))?;
        }
        Ok(())
    }

    fn paint_workspace(
        canvas: &mut Child<Canvas>,
        left_size: Size,
        top_size: Size,
        bottom_size: Size,
    ) -> Result<()> {
        let size = canvas.size()?;
        if size.width <= 1.0 || size.height <= 1.0 {
            return Ok(());
        }
        let colors = SystemColors::current()
            .unwrap_or_else(|_| SystemColors::light_default(Color::new(0x00, 0x78, 0xD4, 0xFF)));
        let mut ctx = canvas.context()?;
        ctx.fill_rect(
            SolidColorBrush::new(colors.control_background),
            Rect::new(Point::zero(), size),
        )?;

        let border_pen = BrushPen::new(SolidColorBrush::new(colors.border), 1.0);
        ctx.draw_rect(
            &border_pen,
            Rect::new(
                Point::new(0.5, 0.5),
                Size::new((size.width - 1.0).max(0.0), (size.height - 1.0).max(0.0)),
            ),
        )?;

        let accent_pen = BrushPen::new(SolidColorBrush::new(colors.accent), 1.0);
        ctx.draw_line(
            &accent_pen,
            Point::new(0.0, size.height * 0.5),
            Point::new(size.width, size.height * 0.5),
        )?;
        ctx.draw_line(
            &accent_pen,
            Point::new(size.width * 0.5, 0.0),
            Point::new(size.width * 0.5, size.height),
        )?;

        let font = FontBuilder::new().family("Arial").size(12.0).build();
        let text_brush = SolidColorBrush::new(colors.text);
        let summary = format!(
            "Workspace Canvas ({:.0}x{:.0})\nSidebar: {:.0}x{:.0} | Inspector: {:.0}x{:.0}",
            top_size.width,
            top_size.height,
            left_size.width,
            left_size.height,
            bottom_size.width,
            bottom_size.height
        );
        ctx.draw_str(
            &text_brush,
            font,
            RelativePoint::new(0.0, 0.0),
            Point::new(12.0, 12.0),
            &summary,
        )?;
        Ok(())
    }
}
