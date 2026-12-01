use std::ops::Deref;

use winio::prelude::*;

use crate::{Error, Result};

const SECTION_COUNT: usize = 12;
const SECTION_HEIGHT: f64 = 48.0;

pub struct ControlPolishPage {
    window: Child<TabViewItem>,
    breadcrumb_label: Child<Label>,
    wrapped_label: Child<Label>,
    color_btn: Child<Button>,
    weight_btn: Child<Button>,
    switcher: Child<RadioGroup<ToggleButton>>,
    switcher_status: Child<Label>,
    scroll: Child<ScrollView>,
    sections: Vec<Child<Label>>,
    scroll_top_btn: Child<Button>,
    scroll_mid_btn: Child<Button>,
    scroll_pos_label: Child<Label>,
    clip_roundtrip_btn: Child<Button>,
    clip_status: Child<Label>,
    accent_active: bool,
    weight_idx: usize,
}

#[derive(Debug)]
pub enum ControlPolishPageEvent {}

#[derive(Debug)]
pub enum ControlPolishPageMessage {
    ToggleColor,
    CycleWeight,
    SwitcherChanged(Option<usize>),
    ScrollChanged(Point),
    JumpTop,
    JumpSection8,
    ClipboardRoundtrip,
}

const WEIGHTS: [(FontWeight, &str); 5] = [
    (FontWeight::Light, "Light (300)"),
    (FontWeight::Normal, "Normal (400)"),
    (FontWeight::Medium, "Medium (500)"),
    (FontWeight::SemiBold, "SemiBold (600)"),
    (FontWeight::Bold, "Bold (700)"),
];

impl Component for ControlPolishPage {
    type Error = Error;
    type Event = ControlPolishPageEvent;
    type Init<'a> = &'a TabView;
    type Message = ControlPolishPageMessage;

    async fn init(init: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (init) => {
                text: "Control Polish",
            },
            breadcrumb_label: Label = (&window) => {
                text: "Workspace / Packages / winio-ui / Widgets / ControlPolish / VeryLongBreadcrumbSegmentThatElidesGracefully.rs",
            },
            wrapped_label: Label = (&window) => {
                text: "Word-wrapped label: resize the window narrower to see this paragraph wrap across multiple lines and click Cycle Weight to test FontWeight values.",
                word_wrap: true,
            },
            color_btn: Button = (&window) => {
                text: "Toggle Text Color",
            },
            weight_btn: Button = (&window) => {
                text: "Weight: Normal (400)",
            },
            mode_overview: ToggleButton = (&window) => {
                text: "Overview",
                checked: true,
            },
            mode_details: ToggleButton = (&window) => {
                text: "Details",
                checked: false,
            },
            mode_metrics: ToggleButton = (&window) => {
                text: "Metrics",
                checked: false,
            },
            switcher: RadioGroup<ToggleButton> = ([mode_overview, mode_details, mode_metrics]),
            switcher_status: Label = (&window) => {
                text: "Active mode: Overview",
            },
            scroll: ScrollView = (&window) => {
                vscroll: true,
                hscroll: false,
            },
            scroll_top_btn: Button = (&window) => {
                text: "Scroll to Top",
            },
            scroll_mid_btn: Button = (&window) => {
                text: "Scroll to Section 8",
            },
            scroll_pos_label: Label = (&window) => {
                text: "Scroll pos: (0, 0)",
            },
            clip_roundtrip_btn: Button = (&window) => {
                text: "Clipboard set_text / get_text",
            },
            clip_status: Label = (&window) => {
                text: "Clipboard status: idle",
            },
        }

        // WinUI 3 returns E_NOTIMPL for TextTrimming::EndEllipsis until winio-winui3
        // binds it.
        let _ = breadcrumb_label.set_trimming(TextTrimming::EndEllipsis);
        let _ = clip_status.set_trimming(TextTrimming::EndEllipsis);

        switcher
            .selection_prop()?
            .bind(sender, ControlPolishPageMessage::SwitcherChanged);

        let base_font = breadcrumb_label.font()?;
        breadcrumb_label.set_font(
            Font::builder()
                .family(base_font.family.clone())
                .size(base_font.size)
                .weight(FontWeight::SemiBold)
                .build(),
        )?;

        let mut sections = Vec::with_capacity(SECTION_COUNT);
        for i in 1..=SECTION_COUNT {
            init! {
                lbl: Label = (&scroll) => {
                    text: format!("Section {i:02} — Scrollable content item"),
                },
            }
            sections.push(lbl);
        }

        Ok(Self {
            window,
            breadcrumb_label,
            wrapped_label,
            color_btn,
            weight_btn,
            switcher,
            switcher_status,
            scroll,
            sections,
            scroll_top_btn,
            scroll_mid_btn,
            scroll_pos_label,
            clip_roundtrip_btn,
            clip_status,
            accent_active: false,
            weight_idx: 1,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.breadcrumb_label => {},
            self.wrapped_label => {},
            self.color_btn => {
                ButtonEvent::Click => ControlPolishPageMessage::ToggleColor,
            },
            self.weight_btn => {
                ButtonEvent::Click => ControlPolishPageMessage::CycleWeight,
            },
            self.switcher => {},
            self.switcher_status => {},
            self.scroll => {
                ScrollViewEvent::Scroll(pos) => ControlPolishPageMessage::ScrollChanged(pos),
            },
            self.scroll_top_btn => {
                ButtonEvent::Click => ControlPolishPageMessage::JumpTop,
            },
            self.scroll_mid_btn => {
                ButtonEvent::Click => ControlPolishPageMessage::JumpSection8,
            },
            self.scroll_pos_label => {},
            self.clip_roundtrip_btn => {
                ButtonEvent::Click => ControlPolishPageMessage::ClipboardRoundtrip,
            },
            self.clip_status => {},
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.breadcrumb_label,
            self.wrapped_label,
            self.color_btn,
            self.weight_btn,
            self.switcher,
            self.switcher_status,
            self.scroll,
            self.scroll_top_btn,
            self.scroll_mid_btn,
            self.scroll_pos_label,
            self.clip_roundtrip_btn,
            self.clip_status,
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ControlPolishPageMessage::ToggleColor => {
                self.accent_active = !self.accent_active;
                let color = if self.accent_active {
                    Some(Color::new(0x1E, 0x88, 0xE5, 0xFF))
                } else {
                    None
                };
                self.breadcrumb_label.set_text_color(color)?;
                Ok(true)
            }
            ControlPolishPageMessage::CycleWeight => {
                self.weight_idx = (self.weight_idx + 1) % WEIGHTS.len();
                let (weight, label) = WEIGHTS[self.weight_idx];
                let current = self.wrapped_label.font()?;
                self.wrapped_label.set_font(
                    Font::builder()
                        .family(current.family)
                        .size(current.size)
                        .italic(current.italic)
                        .weight(weight)
                        .build(),
                )?;
                self.weight_btn.set_text(format!("Weight: {label}"))?;
                Ok(true)
            }
            ControlPolishPageMessage::SwitcherChanged(selection) => {
                let name = match selection {
                    Some(i) => self.switcher.get(i).unwrap().text()?,
                    None => "None".to_string(),
                };
                self.switcher_status
                    .set_text(format!("Active mode: {name}"))?;
                Ok(true)
            }
            ControlPolishPageMessage::ScrollChanged(pos) => {
                self.scroll_pos_label
                    .set_text(format!("Scroll pos: ({:.0}, {:.0})", pos.x, pos.y))?;
                Ok(true)
            }
            ControlPolishPageMessage::JumpTop => {
                self.scroll.set_scroll_pos(Point::zero())?;
                let pos = self.scroll.scroll_pos()?;
                self.scroll_pos_label
                    .set_text(format!("Scroll pos: ({:.0}, {:.0})", pos.x, pos.y))?;
                Ok(true)
            }
            ControlPolishPageMessage::JumpSection8 => {
                let target = Rect::new(
                    Point::new(0.0, 7.0 * SECTION_HEIGHT),
                    Size::new(200.0, SECTION_HEIGHT),
                );
                self.scroll.scroll_to_rect(target)?;
                let pos = self.scroll.scroll_pos()?;
                self.scroll_pos_label
                    .set_text(format!("Scroll pos: ({:.0}, {:.0})", pos.x, pos.y))?;
                Ok(true)
            }
            ControlPolishPageMessage::ClipboardRoundtrip => {
                let payload = "winio M7 standalone clipboard roundtrip";
                Clipboard::set_text(payload).await?;
                let read = Clipboard::get_text().await?;
                let status = if read.as_deref() == Some(payload) {
                    format!("Roundtrip OK: \"{payload}\"")
                } else {
                    format!("Roundtrip mismatch: {read:?}")
                };
                self.clip_status.set_text(status)?;
                Ok(true)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let size = self.window.size()?;

        let mut label_controls = layout! {
            StackPanel::new(Orient::Horizontal),
            self.color_btn => { margin: Margin::new(0.0, 0.0, 8.0, 0.0) },
            self.weight_btn => {},
        };

        let mut switcher_bar = StackPanel::new(Orient::Horizontal);
        for btn in &mut self.switcher[..] {
            switcher_bar
                .push(btn)
                .margin(Margin::new(0.0, 0.0, 6.0, 0.0))
                .finish();
        }
        switcher_bar
            .push(&mut self.switcher_status)
            .valign(VAlign::Center)
            .finish();

        let mut scroll_bar = layout! {
            StackPanel::new(Orient::Horizontal),
            self.scroll_top_btn => { margin: Margin::new(0.0, 0.0, 8.0, 0.0) },
            self.scroll_mid_btn => { margin: Margin::new(0.0, 0.0, 8.0, 0.0) },
            self.scroll_pos_label => { valign: VAlign::Center },
        };

        let mut clip_bar = layout! {
            StackPanel::new(Orient::Horizontal),
            self.clip_roundtrip_btn => { margin: Margin::new(0.0, 0.0, 8.0, 0.0) },
            self.clip_status => { valign: VAlign::Center, grow: true },
        };

        let mut root = layout! {
            Grid::from_str("1*", "auto,auto,auto,auto,auto,1*,auto").unwrap(),
            self.breadcrumb_label => {
                column: 0,
                row: 0,
                margin: Margin::new_all_same(6.0),
                halign: HAlign::Stretch,
                min_width: 0.0,
            },
            self.wrapped_label => {
                column: 0,
                row: 1,
                margin: Margin::new_all_same(6.0),
                halign: HAlign::Stretch,
                min_width: 0.0,
            },
            label_controls => {
                column: 0,
                row: 2,
                margin: Margin::new_all_same(6.0),
            },
            switcher_bar => {
                column: 0,
                row: 3,
                margin: Margin::new_all_same(6.0),
            },
            scroll_bar => {
                column: 0,
                row: 4,
                margin: Margin::new_all_same(6.0),
            },
            self.scroll => {
                column: 0,
                row: 5,
                margin: Margin::new_all_same(6.0),
                halign: HAlign::Stretch,
                valign: VAlign::Stretch,
            },
            clip_bar => {
                column: 0,
                row: 6,
                margin: Margin::new_all_same(6.0),
                halign: HAlign::Stretch,
            },
        };
        root.set_size(size)?;

        let content_width = (self.scroll.size()?.width - 24.0).max(120.0);
        for (i, section) in self.sections.iter_mut().enumerate() {
            section.set_rect(Rect::new(
                Point::new(8.0, i as f64 * SECTION_HEIGHT),
                Size::new(content_width, SECTION_HEIGHT - 4.0),
            ))?;
        }
        let _ = self.scroll.measure()?;

        Ok(())
    }
}

impl Deref for ControlPolishPage {
    type Target = TabViewItem;

    fn deref(&self) -> &Self::Target {
        &self.window
    }
}
