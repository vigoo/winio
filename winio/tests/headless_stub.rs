#![cfg(all(feature = "stub", not(target_os = "android")))]

use std::{ffi::OsString, pin::pin, time::Duration};

use futures_util::StreamExt;
use winio::{
    prelude::*,
    test_driver::{self, DrawOp, StubId, WidgetKind},
};

/// Run an async test closure inside a fresh headless `App` after resetting all
/// thread-local stub state.
fn run_headless<F: std::future::Future<Output = Result<()>>>(f: impl FnOnce() -> F) {
    test_driver::reset();
    let app = App::builder()
        .name("winio-headless-test")
        .build()
        .expect("build headless app");
    app.block_on(f()).expect("headless test failed");
}

async fn next_event<T: Component>(
    stream: &mut std::pin::Pin<&mut impl futures_util::Stream<Item = RunEvent<T::Event, T::Error>>>,
) -> T::Event {
    loop {
        match stream.next().await.expect("component stream ended") {
            RunEvent::Event(e) => return e,
            RunEvent::UpdateErr(e) => panic!("unexpected component update error: {e:?}"),
            RunEvent::RenderErr(e) => panic!("unexpected component render error: {e:?}"),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Window lifecycle, theme, scale factor, monitors, and quit guard
// ---------------------------------------------------------------------------

struct WindowHarness {
    window: Child<Window>,
    events: Vec<String>,
}

enum WindowMsg {
    Resize,
    Move,
    Theme,
    Scale(f64),
    Close,
    QuitRequested,
}

#[derive(Debug, PartialEq, Eq)]
enum WindowEvt {
    Recorded(String),
}

impl Component for WindowHarness {
    type Error = Error;
    type Event = WindowEvt;
    type Init<'a> = ();
    type Message = WindowMsg;

    async fn init(_: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        let mut window = Child::<Window>::init(()).await?;
        window.set_text("Main Test Window")?;
        window.set_size(Size::new(800.0, 600.0))?;
        window.set_visible(true)?;
        sender.post(WindowMsg::Resize);
        Ok(Self {
            window,
            events: Vec::new(),
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let win_fut = self.window.start(sender, |e| match e {
            WindowEvent::Resize => Some(WindowMsg::Resize),
            WindowEvent::Move => Some(WindowMsg::Move),
            WindowEvent::ThemeChanged => Some(WindowMsg::Theme),
            WindowEvent::ScaleFactorChanged(sf) => Some(WindowMsg::Scale(sf)),
            WindowEvent::Close => Some(WindowMsg::Close),
            _ => None,
        });
        let quit_fut = async {
            loop {
                App::wait_quit_requested().await;
                sender.post(WindowMsg::QuitRequested);
            }
        };
        futures_util::future::join(win_fut, quit_fut).await;
        unreachable!()
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        let tag = match message {
            WindowMsg::Resize => format!("resize:{:?}", self.window.size()?),
            WindowMsg::Move => format!("move:{:?}", self.window.loc()?),
            WindowMsg::Theme => format!("theme:{:?}", ColorTheme::current()?),
            WindowMsg::Scale(sf) => format!("scale:{sf:.2}:{:.2}", self.window.scale_factor()?),
            WindowMsg::Close => "close".to_string(),
            WindowMsg::QuitRequested => {
                let veto = !self.events.iter().any(|e| e == "quit");
                App::reply_quit(!veto);
                "quit".to_string()
            }
        };
        self.events.push(tag.clone());
        sender.output(WindowEvt::Recorded(tag));
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.window)
    }
}

#[test]
fn window_lifecycle_theme_scale_and_quit_guard() {
    run_headless(|| async {
        let monitors = Monitor::all()?;
        assert_eq!(monitors.len(), 1);
        assert_eq!(ColorTheme::current()?, ColorTheme::Light);

        let mut root = Root::<WindowHarness>::init(()).await?;
        let win_id = test_driver::find_widget(WidgetKind::Window, "Main Test Window")
            .expect("window registered");
        assert_eq!(test_driver::widget_visible(win_id), Some(true));

        let mut stream = pin!(root.run());
        let first = next_event::<WindowHarness>(&mut stream).await;
        assert_eq!(first, WindowEvt::Recorded("resize:800.0x600.0".into()));

        assert!(test_driver::resize_window(win_id, Size::new(1024.0, 768.0)));
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("resize:1024.0x768.0".into())
        );

        assert!(test_driver::move_window(win_id, Point::new(50.0, 60.0)));
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("move:(50.0, 60.0)".into())
        );

        test_driver::set_theme(ColorTheme::Dark);
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("theme:Dark".into())
        );
        let dark_colors = SystemColors::current()?;
        assert_eq!(
            dark_colors.window_background,
            Color::new(0x20, 0x20, 0x20, 0xFF)
        );

        test_driver::set_scale_factor(2.0);
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("scale:2.00:2.00".into())
        );

        test_driver::request_quit();
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("quit".into())
        );
        test_driver::request_quit();
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("quit".into())
        );
        assert_eq!(test_driver::take_quit_replies(), vec![false, true]);

        assert!(test_driver::close_window(win_id));
        assert_eq!(
            next_event::<WindowHarness>(&mut stream).await,
            WindowEvt::Recorded("close".into())
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 2. Core controls: Button, ToggleButton, CheckBox, Label, Edit, ComboBox,
//    ListBox, Slider, Progress, TabView
// ---------------------------------------------------------------------------

struct ControlsHarness {
    window: Child<Window>,
    button: Child<Button>,
    toggle: Child<ToggleButton>,
    checkbox: Child<CheckBox>,
    label: Child<Label>,
    edit: Child<Edit>,
    combo: Child<ComboBox>,
    listbox: Child<ListBox>,
    slider: Child<Slider>,
    progress: Child<Progress>,
    tabs: Child<TabView>,
    _tab1: Child<TabViewItem>,
    _tab2: Child<TabViewItem>,
}

enum ControlsMsg {
    Click,
    Toggle,
    Check,
    EditChange,
    ComboSelect,
    ListSelect,
    SliderChange,
    TabSelect,
}

#[derive(Debug, PartialEq, Eq)]
enum ControlsEvt {
    ButtonClicked,
    Toggled(bool),
    Checked(bool),
    Edited(String),
    ComboSelected(Option<usize>, String),
    ListSelected(bool, bool),
    SliderMoved(usize, usize),
    TabSelected(Option<usize>),
}

impl Component for ControlsHarness {
    type Error = Error;
    type Event = ControlsEvt;
    type Init<'a> = ();
    type Message = ControlsMsg;

    async fn init(_: Self::Init<'_>, _: &ComponentSender<Self>) -> Result<Self> {
        let mut window = Child::<Window>::init(()).await?;
        window.set_size(Size::new(640.0, 480.0))?;

        let mut button = Child::<Button>::init(&window).await?;
        button.set_text("Apply")?;

        let mut toggle = Child::<ToggleButton>::init(&window).await?;
        toggle.set_text("Grid")?;

        let mut checkbox = Child::<CheckBox>::init(&window).await?;
        checkbox.set_text("Show Hidden")?;

        let mut label = Child::<Label>::init(&window).await?;
        label.set_text("Status")?;
        label.set_trimming(TextTrimming::EndEllipsis)?;
        label.set_word_wrap(true)?;
        label.set_text_color(Some(Color::new(10, 20, 30, 255)))?;
        let font = Font::builder()
            .family("Inter")
            .size(16.0)
            .weight(FontWeight::SemiBold)
            .build();
        label.set_font(font)?;
        assert_eq!(label.trimming()?, TextTrimming::EndEllipsis);
        assert!(label.word_wrap()?);
        assert_eq!(label.text_color()?, Some(Color::new(10, 20, 30, 255)));
        assert_eq!(label.font()?.effective_weight(), FontWeight::SemiBold);

        let mut edit = Child::<Edit>::init(&window).await?;
        edit.set_hint("Search...")?;

        let mut combo = Child::<ComboBox>::init(&window).await?;
        combo.set_items(["Alpha", "Beta", "Gamma"])?;

        let mut listbox = Child::<ListBox>::init(&window).await?;
        listbox.set_multiple(true)?;
        listbox.set_items(["One", "Two", "Three"])?;

        let mut slider = Child::<Slider>::init(&window).await?;
        slider.set_minimum(0)?;
        slider.set_maximum(100)?;

        let mut progress = Child::<Progress>::init(&window).await?;
        progress.set_maximum(100)?;

        let mut tabs = Child::<TabView>::init(&window).await?;
        let mut tab1 = Child::<TabViewItem>::init(&*tabs).await?;
        tab1.set_text("Tab A")?;
        let mut tab2 = Child::<TabViewItem>::init(&*tabs).await?;
        tab2.set_text("Tab B")?;
        tabs.set_size(Size::new(400.0, 200.0))?;

        Ok(Self {
            window,
            button,
            toggle,
            checkbox,
            label,
            edit,
            combo,
            listbox,
            slider,
            progress,
            tabs,
            _tab1: tab1,
            _tab2: tab2,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.button => { ButtonEvent::Click => ControlsMsg::Click },
            self.toggle => { ToggleButtonEvent::Click => ControlsMsg::Toggle },
            self.checkbox => { CheckBoxEvent::Click => ControlsMsg::Check },
            self.edit => { EditEvent::Change => ControlsMsg::EditChange },
            self.combo => { ComboBoxEvent::Select => ControlsMsg::ComboSelect },
            self.listbox => { ListBoxEvent::Select => ControlsMsg::ListSelect },
            self.slider => { SliderEvent::Change => ControlsMsg::SliderChange },
            self.tabs => { TabViewEvent::Select => ControlsMsg::TabSelect },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ControlsMsg::Click => sender.output(ControlsEvt::ButtonClicked),
            ControlsMsg::Toggle => {
                let checked = self.toggle.is_checked()?;
                sender.output(ControlsEvt::Toggled(checked));
            }
            ControlsMsg::Check => {
                let checked = self.checkbox.is_checked()?;
                sender.output(ControlsEvt::Checked(checked));
            }
            ControlsMsg::EditChange => {
                let text = self.edit.text()?;
                self.label.set_text(&text)?;
                sender.output(ControlsEvt::Edited(text));
            }
            ControlsMsg::ComboSelect => {
                let sel = self.combo.selection()?;
                let text = self.combo.text()?;
                sender.output(ControlsEvt::ComboSelected(sel, text));
            }
            ControlsMsg::ListSelect => {
                let s0 = self.listbox.is_selected(0)?;
                let s2 = self.listbox.is_selected(2)?;
                sender.output(ControlsEvt::ListSelected(s0, s2));
            }
            ControlsMsg::SliderChange => {
                let pos = self.slider.pos()?;
                self.progress.set_pos(pos)?;
                sender.output(ControlsEvt::SliderMoved(pos, self.progress.pos()?));
            }
            ControlsMsg::TabSelect => {
                let sel = self.tabs.selection()?;
                sender.output(ControlsEvt::TabSelected(sel));
            }
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.button,
            self.toggle,
            self.checkbox,
            self.label,
            self.edit,
            self.combo,
            self.listbox,
            self.slider,
            self.progress,
            self.tabs,
        )
    }
}

#[test]
fn core_controls_interactions_and_properties() {
    run_headless(|| async {
        let mut root = Root::<ControlsHarness>::init(()).await?;

        let btn_id = test_driver::find_widget(WidgetKind::Button, "Apply").unwrap();
        let toggle_id = test_driver::find_widget(WidgetKind::ToggleButton, "Grid").unwrap();
        let check_id = test_driver::find_widget(WidgetKind::CheckBox, "Show Hidden").unwrap();
        let edit_id = test_driver::find_widgets_by_kind(WidgetKind::Edit)[0];
        let combo_id = test_driver::find_widgets_by_kind(WidgetKind::ComboBox)[0];
        let list_id = test_driver::find_widgets_by_kind(WidgetKind::ListBox)[0];
        let slider_id = test_driver::find_widgets_by_kind(WidgetKind::Slider)[0];
        let tab_id = test_driver::find_widgets_by_kind(WidgetKind::TabView)[0];

        let mut stream = pin!(root.run());

        assert!(test_driver::click_button(btn_id));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::ButtonClicked
        );

        assert!(test_driver::click_button(toggle_id));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::Toggled(true)
        );
        assert!(test_driver::click_button(toggle_id));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::Toggled(false)
        );

        assert!(test_driver::click_button(check_id));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::Checked(true)
        );

        assert!(test_driver::set_edit_text(edit_id, "vacation"));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::Edited("vacation".into())
        );

        assert!(test_driver::select_combo_item(combo_id, 2));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::ComboSelected(Some(2), "Gamma".into())
        );

        assert!(test_driver::select_list_item(list_id, 0, true));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::ListSelected(true, false)
        );
        assert!(test_driver::select_list_item(list_id, 2, true));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::ListSelected(true, true)
        );

        assert!(test_driver::set_range_pos(slider_id, 75));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::SliderMoved(75, 75)
        );

        assert!(test_driver::select_tab(tab_id, 1));
        assert_eq!(
            next_event::<ControlsHarness>(&mut stream).await,
            ControlsEvt::TabSelected(Some(1))
        );

        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 3. Canvas input, capture, cursors, focus, context menu, drawing ops & a11y
// ---------------------------------------------------------------------------

struct CanvasHarness {
    window: Child<Window>,
    canvas: Child<Canvas>,
}

enum CanvasMsg {
    Event(CanvasEvent),
    Paint,
    #[cfg(feature = "accessibility")]
    EnableA11y,
}

#[derive(Debug, PartialEq)]
enum CanvasEvt {
    Got(String),
    Painted,
    #[cfg(feature = "accessibility")]
    A11yReady,
}

impl Component for CanvasHarness {
    type Error = Error;
    type Event = CanvasEvt;
    type Init<'a> = bool;
    // true => enable accessibility on init
    type Message = CanvasMsg;

    async fn init(enable_a11y: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        let mut window = Child::<Window>::init(()).await?;
        window.set_size(Size::new(400.0, 300.0))?;
        let mut canvas = Child::<Canvas>::init(&window).await?;
        canvas.set_size(Size::new(400.0, 300.0))?;
        sender.post(CanvasMsg::Paint);
        #[cfg(feature = "accessibility")]
        if enable_a11y {
            sender.post(CanvasMsg::EnableA11y);
        }
        #[cfg(not(feature = "accessibility"))]
        let _ = enable_a11y;
        Ok(Self { window, canvas })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.canvas => {
                e => CanvasMsg::Event(e),
            },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            CanvasMsg::Paint => {
                let mut ctx = self.canvas.context()?;
                ctx.clear(Color::new(240, 240, 240, 255))?;
                ctx.push_clip(Rect::new(Point::new(10.0, 10.0), Size::new(200.0, 100.0)))?;
                ctx.fill_rect(
                    SolidColorBrush::new(Color::new(0, 128, 255, 255)),
                    Rect::new(Point::new(20.0, 20.0), Size::new(50.0, 40.0)),
                )?;
                ctx.set_interpolation_mode(InterpolationMode::NearestNeighbor);
                assert_eq!(ctx.interpolation_mode(), InterpolationMode::NearestNeighbor);
                let pixels = vec![255u8; 4 * 4 * 4];
                let img = ctx.create_image_from_rgba_bytes(
                    4,
                    4,
                    &pixels,
                    DrawingImageOptions::default(),
                )?;
                assert_eq!(img.size()?, BitmapSize::new(4, 4));
                ctx.draw_image(
                    &img,
                    Rect::new(Point::new(80.0, 20.0), Size::new(32.0, 32.0)),
                    None,
                )?;
                let font = Font::builder().family("sans-serif").size(14.0).build();
                let sz = ctx.measure_str(font.clone(), "Hello")?;
                assert!(sz.width > 0.0 && sz.height > 0.0);
                ctx.draw_str(
                    SolidColorBrush::new(Color::new(0, 0, 0, 255)),
                    font,
                    RelativePoint::zero(),
                    Point::new(20.0, 70.0),
                    "Hello",
                )?;
                ctx.pop_clip()?;
                ctx.close()?;
                sender.output(CanvasEvt::Painted);
            }
            #[cfg(feature = "accessibility")]
            CanvasMsg::EnableA11y => {
                use winio::accesskit::{Action, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
                let root_id = NodeId(1);
                let cell_id = NodeId(2);
                let mut root_node = Node::new(Role::Window);
                root_node.set_children(vec![cell_id]);
                let mut cell_node = Node::new(Role::ListItem);
                cell_node.set_label("Photo 1");
                cell_node.add_action(Action::Focus);
                cell_node.add_action(Action::Click);
                self.canvas.enable_accessibility(TreeUpdate {
                    nodes: vec![(root_id, root_node), (cell_id, cell_node)],
                    tree: Some(TreeInfo::new(root_id)),
                    tree_id: TreeId::ROOT,
                    focus: root_id,
                })?;
                sender.output(CanvasEvt::A11yReady);
            }
            CanvasMsg::Event(ev) => {
                let desc = match ev {
                    CanvasEvent::MouseEnter => "enter".to_string(),
                    CanvasEvent::MouseLeave => "leave".to_string(),
                    CanvasEvent::MouseDown(m) => {
                        self.canvas.set_mouse_capture(true)?;
                        self.canvas.set_cursor(CursorShape::ClosedHand)?;
                        format!("down:{:?}:{:.0},{:.0}", m.button, m.pos.x, m.pos.y)
                    }
                    CanvasEvent::MouseMove(m) => format!("move:{:.0},{:.0}", m.pos.x, m.pos.y),
                    CanvasEvent::MouseUp(m) => {
                        self.canvas.set_mouse_capture(false)?;
                        self.canvas.set_cursor(CursorShape::Default)?;
                        format!("up:{:?}", m.button)
                    }
                    CanvasEvent::MouseWheel(w) => {
                        format!("wheel:{:.1},{:.1}", w.delta.x, w.delta.y)
                    }
                    CanvasEvent::FocusIn => "focus_in".to_string(),
                    CanvasEvent::FocusOut => "focus_out".to_string(),
                    CanvasEvent::KeyDown(k) => format!("keydown:{:?}", k.code),
                    CanvasEvent::KeyUp(k) => format!("keyup:{:?}", k.code),
                    CanvasEvent::KeyChar(c) => format!("char:{c}"),
                    CanvasEvent::ContextMenu(p) => format!("ctx:{:.0},{:.0}", p.x, p.y),
                    #[cfg(feature = "accessibility")]
                    CanvasEvent::AccessibilityAction(req) => {
                        format!("a11y:{:?}:{:?}", req.action, req.target_node)
                    }
                    _ => "other".to_string(),
                };
                sender.output(CanvasEvt::Got(desc));
            }
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.window, self.canvas)
    }
}

#[test]
fn canvas_input_drawing_capture_cursor_and_focus() {
    run_headless(|| async {
        let mut root = Root::<CanvasHarness>::init(false).await?;
        let canvas_id = test_driver::find_widgets_by_kind(WidgetKind::Canvas)[0];
        let mut stream = pin!(root.run());

        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Painted
        );
        let ops = test_driver::canvas_draw_ops(canvas_id);
        assert!(matches!(ops[0], DrawOp::Clear(_)));
        assert!(ops.iter().any(|op| matches!(op, DrawOp::PushClip(_))));
        assert!(ops.iter().any(|op| matches!(op, DrawOp::FillRect(_))));
        assert!(ops.iter().any(|op| matches!(
            op,
            DrawOp::SetInterpolationMode(InterpolationMode::NearestNeighbor)
        )));
        assert!(ops.iter().any(|op| matches!(op, DrawOp::DrawImage { .. })));
        assert!(
            ops.iter()
                .any(|op| matches!(op, DrawOp::DrawStr { text, .. } if text == "Hello"))
        );
        assert!(ops.iter().any(|op| matches!(op, DrawOp::PopClip)));

        test_driver::canvas_mouse_enter(canvas_id);
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("enter".into())
        );

        test_driver::canvas_mouse_down(
            canvas_id,
            MouseEvent::new(
                Point::new(15.0, 25.0),
                MouseButton::Left,
                Modifiers::empty(),
                1,
            ),
        );
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("down:Left:15,25".into())
        );
        assert_eq!(test_driver::canvas_mouse_captured(canvas_id), Some(true));
        assert_eq!(
            test_driver::canvas_cursor(canvas_id),
            Some(CursorShape::ClosedHand)
        );

        test_driver::canvas_mouse_move(
            canvas_id,
            MouseMoveEvent::new(Point::new(40.0, 50.0), Modifiers::empty()),
        );
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("move:40,50".into())
        );

        test_driver::canvas_mouse_up(
            canvas_id,
            MouseEvent::new(
                Point::new(40.0, 50.0),
                MouseButton::Left,
                Modifiers::empty(),
                1,
            ),
        );
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("up:Left".into())
        );
        assert_eq!(test_driver::canvas_mouse_captured(canvas_id), Some(false));
        assert_eq!(
            test_driver::canvas_cursor(canvas_id),
            Some(CursorShape::Default)
        );

        test_driver::canvas_mouse_wheel(
            canvas_id,
            MouseWheelEvent::new(
                Vector::new(0.0, 120.0),
                WheelDeltaMode::Lines,
                Point::new(40.0, 50.0),
                Modifiers::CONTROL,
            ),
        );
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("wheel:0.0,120.0".into())
        );

        assert!(test_driver::focus_widget(canvas_id));
        assert_eq!(test_driver::widget_focused(canvas_id), Some(true));
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("focus_in".into())
        );

        let key_ev = KeyEvent::new(KeyCode::Char('a'), Modifiers::empty(), false);
        test_driver::canvas_key_down(canvas_id, key_ev);
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("keydown:Char('a')".into())
        );
        test_driver::canvas_key_char(canvas_id, 'a');
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("char:a".into())
        );
        test_driver::canvas_key_up(canvas_id, key_ev);
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("keyup:Char('a')".into())
        );

        test_driver::canvas_context_menu(canvas_id, Point::new(100.0, 120.0));
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("ctx:100,120".into())
        );

        test_driver::clear_focus();
        assert_eq!(test_driver::widget_focused(canvas_id), Some(false));
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("focus_out".into())
        );

        test_driver::canvas_mouse_leave(canvas_id);
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("leave".into())
        );
        Ok(())
    });
}

#[cfg(feature = "accessibility")]
#[test]
fn canvas_accessibility_tree_and_actions() {
    use winio::accesskit::{Action, ActionRequest, NodeId, TreeId};

    run_headless(|| async {
        let mut root = Root::<CanvasHarness>::init(true).await?;
        let canvas_id = test_driver::find_widgets_by_kind(WidgetKind::Canvas)[0];
        let mut stream = pin!(root.run());

        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Painted
        );
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::A11yReady
        );
        assert_eq!(test_driver::canvas_a11y_nodes(canvas_id).len(), 2);
        assert_eq!(test_driver::canvas_a11y_focus(canvas_id), Some(NodeId(1)));

        assert!(test_driver::canvas_a11y_action(
            canvas_id,
            ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: NodeId(2),
                data: None,
            }
        ));
        assert_eq!(
            next_event::<CanvasHarness>(&mut stream).await,
            CanvasEvt::Got("a11y:Click:#2".into())
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 4. Menus: MenuBar, MenuItem (shortcut + Quit role), Check, Radio, PopupMenu
// ---------------------------------------------------------------------------

struct MenuHarness {
    window: Child<Window>,
    _bar: Child<MenuBar>,
    _file: Child<MenuBarItem>,
    quit_item: Child<MenuItem>,
    check_item: Child<CheckMenuItem>,
    radio_a: Child<RadioMenuItem>,
    radio_b: Child<RadioMenuItem>,
    popup: Child<PopupMenu>,
    popup_action: Child<MenuItem>,
}

enum MenuMsg {
    OpenPopup,
    QuitClick,
    CheckClick,
    RadioAClick,
    RadioBClick,
    PopupActionClick,
    PopupDismissed,
    AppQuit,
}

#[derive(Debug, PartialEq, Eq)]
enum MenuEvt {
    PopupOpened(StubId),
    QuitClicked,
    CheckState(bool),
    RadioStates(bool, bool),
    PopupActionClicked,
    PopupDismissed,
    AppQuitRequested,
}

impl Component for MenuHarness {
    type Error = Error;
    type Event = MenuEvt;
    type Init<'a> = ();
    type Message = MenuMsg;

    async fn init(_: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        let window = Child::<Window>::init(()).await?;
        let bar = Child::<MenuBar>::init(&window).await?;
        assert!(bar.app_menu().is_some());
        let mut file = Child::<MenuBarItem>::init(&*bar).await?;
        file.set_text("File")?;

        let mut quit_item = Child::<MenuItem>::init(&file).await?;
        quit_item.set_text("Quit")?;
        quit_item.set_shortcut(Some(Shortcut::new(Modifiers::CONTROL, KeyCode::Char('q'))))?;
        quit_item.set_standard_role(StandardMenuItem::Quit)?;

        let mut check_item = Child::<CheckMenuItem>::init(&file).await?;
        check_item.set_text("Auto Save")?;

        let mut radio_a = Child::<RadioMenuItem>::init(&file).await?;
        radio_a.set_text("Grid View")?;
        radio_a.set_checked(true)?;

        let mut radio_b = Child::<RadioMenuItem>::init(&file).await?;
        radio_b.set_text("List View")?;

        let popup = Child::<PopupMenu>::init(()).await?;
        let mut popup_action = Child::<MenuItem>::init(&popup).await?;
        popup_action.set_text("Delete")?;

        sender.post(MenuMsg::OpenPopup);

        Ok(Self {
            window,
            _bar: bar,
            _file: file,
            quit_item,
            check_item,
            radio_a,
            radio_b,
            popup,
            popup_action,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let menu_fut = async {
            start! {
                sender,
                self.quit_item => { MenuItemEvent::Click => MenuMsg::QuitClick },
                self.check_item => { CheckMenuItemEvent::Click => MenuMsg::CheckClick },
                self.radio_a => { RadioMenuItemEvent::Click => MenuMsg::RadioAClick },
                self.radio_b => { RadioMenuItemEvent::Click => MenuMsg::RadioBClick },
                self.popup_action => { MenuItemEvent::Click => MenuMsg::PopupActionClick },
                self.popup => { PopupMenuEvent::Dismissed => MenuMsg::PopupDismissed },
            }
        };
        let quit_fut = async {
            loop {
                App::wait_quit_requested().await;
                sender.post(MenuMsg::AppQuit);
            }
        };
        futures_util::future::join(menu_fut, quit_fut).await;
        unreachable!()
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            MenuMsg::OpenPopup => {
                self.popup
                    .popup_on_window(&self.window, Point::new(42.0, 84.0))?;
                let popup_id = test_driver::menu_container_id(&*self.popup);
                sender.output(MenuEvt::PopupOpened(popup_id));
            }
            MenuMsg::QuitClick => sender.output(MenuEvt::QuitClicked),
            MenuMsg::CheckClick => {
                sender.output(MenuEvt::CheckState(self.check_item.is_checked()?));
            }
            MenuMsg::RadioAClick | MenuMsg::RadioBClick => {
                sender.output(MenuEvt::RadioStates(
                    self.radio_a.is_checked()?,
                    self.radio_b.is_checked()?,
                ));
            }
            MenuMsg::PopupActionClick => sender.output(MenuEvt::PopupActionClicked),
            MenuMsg::PopupDismissed => sender.output(MenuEvt::PopupDismissed),
            MenuMsg::AppQuit => sender.output(MenuEvt::AppQuitRequested),
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.quit_item,
            self.check_item,
            self.radio_a,
            self.radio_b,
            self.popup,
            self.popup_action,
        )
    }
}

#[test]
fn menus_shortcuts_radio_exclusion_and_popup_menu() {
    run_headless(|| async {
        let mut root = Root::<MenuHarness>::init(()).await?;
        let check_id = test_driver::find_menu_item_by_text("Auto Save").unwrap();
        let radio_b_id = test_driver::find_menu_item_by_text("List View").unwrap();
        let quit_id = test_driver::find_menu_item_by_text("Quit").unwrap();
        let delete_id = test_driver::find_menu_item_by_text("Delete").unwrap();

        let mut stream = pin!(root.run());
        let MenuEvt::PopupOpened(popup_id) = next_event::<MenuHarness>(&mut stream).await else {
            panic!("expected PopupOpened");
        };
        assert_eq!(test_driver::popup_menu_is_shown(popup_id), Some(true));
        assert_eq!(
            test_driver::popup_menu_pos(popup_id),
            Some(Point::new(42.0, 84.0))
        );

        assert!(test_driver::trigger_menu_item(check_id));
        assert_eq!(
            next_event::<MenuHarness>(&mut stream).await,
            MenuEvt::CheckState(true)
        );

        assert!(test_driver::trigger_menu_item(radio_b_id));
        assert_eq!(
            next_event::<MenuHarness>(&mut stream).await,
            MenuEvt::RadioStates(false, true)
        );

        assert!(test_driver::trigger_menu_item(delete_id));
        assert_eq!(
            next_event::<MenuHarness>(&mut stream).await,
            MenuEvt::PopupActionClicked
        );

        assert!(test_driver::dismiss_popup_menu(popup_id));
        assert_eq!(test_driver::popup_menu_is_shown(popup_id), Some(false));
        assert_eq!(
            next_event::<MenuHarness>(&mut stream).await,
            MenuEvt::PopupDismissed
        );

        assert!(test_driver::trigger_menu_item(quit_id));
        let e1 = next_event::<MenuHarness>(&mut stream).await;
        let e2 = next_event::<MenuHarness>(&mut stream).await;
        assert!(
            (e1 == MenuEvt::QuitClicked && e2 == MenuEvt::AppQuitRequested)
                || (e1 == MenuEvt::AppQuitRequested && e2 == MenuEvt::QuitClicked)
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 5. Dialog & Popover
// ---------------------------------------------------------------------------

struct DialogPopoverHarness {
    window: Child<Window>,
    anchor_btn: Child<Button>,
    dialog: Child<Dialog>,
    popover: Child<Popover>,
}

enum DpMsg {
    Accept,
    Cancel,
    Close,
    PopoverDismissed,
}

#[derive(Debug, PartialEq, Eq)]
enum DpEvt {
    Accepted,
    Cancelled,
    Closed,
    PopoverDismissed,
}

impl Component for DialogPopoverHarness {
    type Error = Error;
    type Event = DpEvt;
    type Init<'a> = ();
    type Message = DpMsg;

    async fn init(_: Self::Init<'_>, _: &ComponentSender<Self>) -> Result<Self> {
        let mut window = Child::<Window>::init(()).await?;
        window.set_loc(Point::new(100.0, 100.0))?;
        window.set_size(Size::new(800.0, 600.0))?;

        let mut anchor_btn = Child::<Button>::init(&window).await?;
        anchor_btn.set_text("Info")?;

        let mut dialog = Child::<Dialog>::init(DialogInit::new(&window).modal(true)).await?;
        dialog.set_text("Confirm Export")?;
        dialog.set_size(Size::new(300.0, 200.0))?;
        dialog.center_on_owner()?;
        assert_eq!(dialog.loc()?, Point::new(350.0, 300.0));
        dialog.set_visible(true)?;

        let mut popover = Child::<Popover>::init(&window).await?;
        popover.show_anchored(
            &anchor_btn,
            Rect::new(Point::zero(), Size::new(80.0, 28.0)),
            PopoverEdge::Bottom,
            Size::new(240.0, 160.0),
        )?;
        assert!(popover.is_shown()?);
        assert_eq!(popover.content_size()?, Size::new(240.0, 160.0));

        Ok(Self {
            window,
            anchor_btn,
            dialog,
            popover,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.anchor_btn => {},
            self.dialog => {
                DialogEvent::Accept => DpMsg::Accept,
                DialogEvent::Cancel => DpMsg::Cancel,
                DialogEvent::Close => DpMsg::Close,
            },
            self.popover => {
                PopoverEvent::Dismissed => DpMsg::PopoverDismissed,
            },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            DpMsg::Accept => sender.output(DpEvt::Accepted),
            DpMsg::Cancel => sender.output(DpEvt::Cancelled),
            DpMsg::Close => sender.output(DpEvt::Closed),
            DpMsg::PopoverDismissed => sender.output(DpEvt::PopoverDismissed),
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.window, self.anchor_btn, self.dialog, self.popover)
    }
}

#[test]
fn dialog_and_popover_lifecycle() {
    run_headless(|| async {
        let mut root = Root::<DialogPopoverHarness>::init(()).await?;
        let dialog_id = test_driver::find_widget(WidgetKind::Dialog, "Confirm Export").unwrap();
        let popover_id = test_driver::find_widgets_by_kind(WidgetKind::Popover)[0];

        let mut stream = pin!(root.run());

        assert!(test_driver::dialog_accept(dialog_id));
        assert_eq!(
            next_event::<DialogPopoverHarness>(&mut stream).await,
            DpEvt::Accepted
        );
        assert!(test_driver::dialog_cancel(dialog_id));
        assert_eq!(
            next_event::<DialogPopoverHarness>(&mut stream).await,
            DpEvt::Cancelled
        );
        assert!(test_driver::close_window(dialog_id));
        assert_eq!(
            next_event::<DialogPopoverHarness>(&mut stream).await,
            DpEvt::Closed
        );

        assert!(test_driver::dismiss_popover(popover_id));
        assert_eq!(test_driver::popover_is_shown(popover_id), Some(false));
        assert_eq!(
            next_event::<DialogPopoverHarness>(&mut stream).await,
            DpEvt::PopoverDismissed
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 6. Splitter & ScrollView
// ---------------------------------------------------------------------------

struct LayoutContainersHarness {
    _window: Child<Window>,
    splitter: Child<Splitter>,
    scroll: Child<ScrollView>,
    _tall_child: Child<View>,
}

enum LcMsg {
    SplitterMoved(f64),
    Scrolled(Point),
}

#[derive(Debug, PartialEq)]
enum LcEvt {
    Split(f64, Size, Size),
    Scroll(Point),
}

impl Component for LayoutContainersHarness {
    type Error = Error;
    type Event = LcEvt;
    type Init<'a> = ();
    type Message = LcMsg;

    async fn init(_: Self::Init<'_>, _: &ComponentSender<Self>) -> Result<Self> {
        let mut window = Child::<Window>::init(()).await?;
        window.set_size(Size::new(600.0, 400.0))?;

        let mut splitter = Child::<Splitter>::init((&window, Orient::Horizontal)).await?;
        splitter.set_size(Size::new(600.0, 400.0))?;
        splitter.set_min_sizes(120.0, 150.0)?;
        splitter.set_split_pos(50.0)?;
        assert_eq!(splitter.split_pos()?, 120.0);
        assert_eq!(splitter.first_size()?, Size::new(120.0, 400.0));
        assert_eq!(splitter.second_size()?, Size::new(474.0, 400.0));

        let mut scroll = Child::<ScrollView>::init(splitter.second()).await?;
        scroll.set_size(Size::new(200.0, 100.0))?;
        let mut tall_child = Child::<View>::init(&scroll).await?;
        tall_child.set_size(Size::new(400.0, 500.0))?;

        scroll.set_scroll_pos(Point::new(50.0, 999.0))?;
        assert_eq!(scroll.scroll_pos()?, Point::new(50.0, 400.0));
        scroll.scroll_to_rect(Rect::new(Point::new(10.0, 20.0), Size::new(20.0, 20.0)))?;
        assert_eq!(scroll.scroll_pos()?, Point::new(10.0, 20.0));

        Ok(Self {
            _window: window,
            splitter,
            scroll,
            _tall_child: tall_child,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.splitter => { SplitterEvent::Moved(pos) => LcMsg::SplitterMoved(pos) },
            self.scroll => { ScrollViewEvent::Scroll(p) => LcMsg::Scrolled(p) },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            LcMsg::SplitterMoved(pos) => {
                assert_eq!(pos, self.splitter.split_pos()?);
                sender.output(LcEvt::Split(
                    pos,
                    self.splitter.first_size()?,
                    self.splitter.second_size()?,
                ));
            }
            LcMsg::Scrolled(p) => sender.output(LcEvt::Scroll(p)),
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.splitter, self.scroll)
    }
}

#[test]
fn splitter_and_scroll_view_behavior() {
    run_headless(|| async {
        let mut root = Root::<LayoutContainersHarness>::init(()).await?;
        let splitter_id = test_driver::find_widgets_by_kind(WidgetKind::Splitter)[0];
        let scroll_id = test_driver::find_widgets_by_kind(WidgetKind::ScrollView)[0];
        let mut stream = pin!(root.run());

        // Move splitter past max_first (600 - 6 - 150 = 444).
        assert!(test_driver::splitter_move(splitter_id, 550.0));
        assert_eq!(
            next_event::<LayoutContainersHarness>(&mut stream).await,
            LcEvt::Split(444.0, Size::new(444.0, 400.0), Size::new(150.0, 400.0))
        );

        assert!(test_driver::scroll_view_scroll(
            scroll_id,
            Point::new(30.0, 120.0)
        ));
        assert_eq!(
            next_event::<LayoutContainersHarness>(&mut stream).await,
            LcEvt::Scroll(Point::new(30.0, 120.0))
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 7. TreeView hierarchy, hit_test, synchronous DnD predicates, and events
// ---------------------------------------------------------------------------

struct TreeHarness {
    _window: Child<Window>,
    tree: Child<TreeView>,
}

enum TreeMsg {
    Event(TreeViewEvent),
}

#[derive(Debug, PartialEq)]
enum TreeEvt {
    Ready(TreeNodeId, TreeNodeId, TreeNodeId),
    Selected(Option<TreeNodeId>),
    Expanded(TreeNodeId),
    Collapsed(TreeNodeId),
    Activated(TreeNodeId),
    ContextMenu(Option<TreeNodeId>, Point),
    Dropped(TreeDropProposal),
    KeyDown(KeyCode),
}

impl Component for TreeHarness {
    type Error = Error;
    type Event = TreeEvt;
    type Init<'a> = ();
    type Message = TreeMsg;

    async fn init(_: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        let window = Child::<Window>::init(()).await?;
        let mut tree = Child::<TreeView>::init(&window).await?;
        let root_a = tree.insert_node(None, 0, "Albums", true)?;
        let child_a1 = tree.insert_node(Some(root_a), 0, "2025", false)?;
        let root_b = tree.insert_node(None, 1, "Favorites", false)?;

        // Collapsed: row 0 = root_a, row 1 = root_b.
        assert_eq!(tree.hit_test(Point::new(10.0, 5.0))?, Some(root_a));
        assert_eq!(tree.hit_test(Point::new(10.0, 30.0))?, Some(root_b));

        tree.set_drag_enabled(true)?;
        tree.set_can_drag(move |id| id != root_b);
        tree.set_can_drop(move |p| !(p.source == root_a && p.target == Some(child_a1)));
        sender.output(TreeEvt::Ready(root_a, child_a1, root_b));

        Ok(Self {
            _window: window,
            tree,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.tree => {
                e => TreeMsg::Event(e),
            },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        let TreeMsg::Event(ev) = message;
        let out = match ev {
            TreeViewEvent::Select(n) => TreeEvt::Selected(n),
            TreeViewEvent::Expand(n) => TreeEvt::Expanded(n),
            TreeViewEvent::Collapse(n) => TreeEvt::Collapsed(n),
            TreeViewEvent::Activate(n) => TreeEvt::Activated(n),
            TreeViewEvent::ContextMenu(n, p) => TreeEvt::ContextMenu(n, p),
            TreeViewEvent::Drop(p) => TreeEvt::Dropped(p),
            TreeViewEvent::KeyDown(k) => TreeEvt::KeyDown(k.code),
            _ => return Ok(false),
        };
        sender.output(out);
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.tree)
    }
}

#[test]
fn tree_view_hierarchy_hit_test_and_dnd() {
    run_headless(|| async {
        let mut root = Root::<TreeHarness>::init(()).await?;
        let tree_id = test_driver::find_widgets_by_kind(WidgetKind::TreeView)[0];
        let mut stream = pin!(root.run());

        let TreeEvt::Ready(root_a, child_a1, root_b) = next_event::<TreeHarness>(&mut stream).await
        else {
            panic!("expected Ready");
        };

        // Cycle drop rejected synchronously by can_drop; non-draggable node rejected by
        // can_drag.
        assert!(!test_driver::tree_drop(
            tree_id,
            TreeDropProposal::new(root_a, Some(child_a1), DropPosition::Into)
        ));
        assert!(!test_driver::tree_drop(
            tree_id,
            TreeDropProposal::new(root_b, Some(root_a), DropPosition::Into)
        ));

        assert!(test_driver::tree_expand(tree_id, root_a));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::Expanded(root_a)
        );

        assert!(test_driver::tree_select(tree_id, Some(child_a1)));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::Selected(Some(child_a1))
        );

        let proposal = TreeDropProposal::new(child_a1, Some(root_b), DropPosition::Into);
        assert!(test_driver::tree_drop(tree_id, proposal));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::Dropped(proposal)
        );

        assert!(test_driver::tree_activate(tree_id, root_a));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::Activated(root_a)
        );

        assert!(test_driver::tree_context_menu(
            tree_id,
            Some(root_b),
            Point::new(12.0, 34.0)
        ));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::ContextMenu(Some(root_b), Point::new(12.0, 34.0))
        );

        assert!(test_driver::tree_key_down(
            tree_id,
            KeyEvent::new(KeyCode::Delete, Modifiers::empty(), false)
        ));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::KeyDown(KeyCode::Delete)
        );

        assert!(test_driver::tree_collapse(tree_id, root_a));
        assert_eq!(
            next_event::<TreeHarness>(&mut stream).await,
            TreeEvt::Collapsed(root_a)
        );
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// 8. Clipboard, MessageBox/FileBox mocks, and Timer on real compio runtime
// ---------------------------------------------------------------------------

struct PlatformHarness {
    clip: Child<Clipboard>,
    timer: Child<Timer>,
}

enum PlatformMsg {
    WriteCustom,
    ClipChanged,
    TimerTick,
}

#[derive(Debug, PartialEq, Eq)]
enum PlatformEvt {
    CustomVerified,
    ClipChanged(Option<String>),
    Ticked,
}

impl Component for PlatformHarness {
    type Error = Error;
    type Event = PlatformEvt;
    type Init<'a> = ();
    type Message = PlatformMsg;

    async fn init(_: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        let clip = Child::<Clipboard>::init(()).await?;
        let mut timer = Child::<Timer>::init(Duration::from_millis(5)).await?;
        Timer::start(&mut timer)?;
        assert!(timer.is_enabled()?);
        sender.post(PlatformMsg::WriteCustom);
        Ok(Self { clip, timer })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.clip => { ClipboardEvent::Changed => PlatformMsg::ClipChanged },
            self.timer => { TimerEvent::Tick => PlatformMsg::TimerTick },
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            PlatformMsg::WriteCustom => {
                let custom_data = Data::new(DataEntry::Custom {
                    mime: "application/x-rekesz-test".into(),
                    bytes: vec![1, 2, 3, 4],
                })
                .await?;
                self.clip.write(&custom_data).await?;
                let read_back = self.clip.read().await?.expect("clipboard populated");
                let entries: Vec<_> = read_back.into_stream().collect().await;
                assert_eq!(entries.len(), 1);
                match entries[0].as_ref().unwrap() {
                    DataEntry::Custom { mime, bytes } => {
                        assert_eq!(mime, "application/x-rekesz-test");
                        assert_eq!(bytes, &[1, 2, 3, 4]);
                    }
                    other => panic!("unexpected entry: {other:?}"),
                }
                sender.output(PlatformEvt::CustomVerified);
            }
            PlatformMsg::ClipChanged => {
                let text = Clipboard::get_text().await?;
                sender.output(PlatformEvt::ClipChanged(text));
            }
            PlatformMsg::TimerTick => {
                self.timer.stop()?;
                assert!(!self.timer.is_enabled()?);
                sender.output(PlatformEvt::Ticked);
            }
        }
        Ok(false)
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(self.clip, self.timer)
    }
}

#[test]
fn clipboard_dialogs_and_timer() {
    run_headless(|| async {
        // Static text clipboard helpers.
        Clipboard::set_text("hello stub").await?;
        assert_eq!(Clipboard::get_text().await?, Some("hello stub".into()));

        // MessageBox mock + invocation capture.
        test_driver::mock_message_box_result(MessageBoxResponse::Yes);
        let resp = MessageBox::new()
            .title("Delete Photo")
            .message("Are you sure?")
            .buttons(MessageBoxButton::Yes | MessageBoxButton::No)
            .show(())?
            .await?;
        assert_eq!(resp, MessageBoxResponse::Yes);
        let last_mb = test_driver::last_message_box().expect("recorded msgbox");
        assert_eq!(last_mb.title, "Delete Photo");
        assert_eq!(last_mb.message, "Are you sure?");

        // FileBox mocks + invocation capture.
        test_driver::mock_file_open_result(Some(OsString::from("/tmp/sample.jpg")));
        let opened = FileBox::new()
            .title("Import Photo")
            .add_filter(FileFilter::new("JPEG", "*.jpg"))
            .open(())?
            .await?;
        assert_eq!(opened, Some(OsString::from("/tmp/sample.jpg")));
        let last_fb = test_driver::last_file_box().expect("recorded filebox");
        assert_eq!(last_fb.title, "Import Photo");
        assert_eq!(last_fb.filters, vec![("JPEG".into(), "*.jpg".into())]);

        test_driver::mock_file_save_result(Some(OsString::from("/tmp/out.png")));
        let saved = FileBox::new().filename("out.png").save(())?.await?;
        assert_eq!(saved, Some(OsString::from("/tmp/out.png")));

        // Full Clipboard + Timer component test on real compio runtime.
        let mut root = Root::<PlatformHarness>::init(()).await?;
        let mut stream = pin!(root.run());

        let mut saw_custom = false;
        let mut saw_external_clip = false;
        let mut saw_tick = false;
        while !(saw_custom && saw_external_clip && saw_tick) {
            match next_event::<PlatformHarness>(&mut stream).await {
                PlatformEvt::CustomVerified => {
                    saw_custom = true;
                    test_driver::set_clipboard_text("from outside");
                }
                PlatformEvt::ClipChanged(Some(t)) if t == "from outside" => {
                    saw_external_clip = true;
                }
                PlatformEvt::ClipChanged(_) => {}
                PlatformEvt::Ticked => {
                    saw_tick = true;
                }
            }
        }
        Ok(())
    });
}

#[test]
fn reset_isolation_toolbar_and_separated_radio_groups() {
    run_headless(|| async {
        // 1. Stale widget dropped after `reset()` must never remove newly created
        //    widgets.
        let old_win = Child::<Window>::init(()).await?;
        test_driver::reset();
        let new_win = Child::<Window>::init(()).await?;
        let new_win_id = test_driver::window_id(&*new_win);
        drop(old_win);
        assert_eq!(test_driver::widget_visible(new_win_id), Some(false));

        // 2. Two RadioMenuItem groups separated by a SeparatorMenuItem stay
        //    independent.
        let bar = Child::<MenuBar>::init(&new_win).await?;
        let view_menu = Child::<MenuBarItem>::init(&*bar).await?;
        let mut g1_a = Child::<RadioMenuItem>::init(&view_menu).await?;
        g1_a.set_text("Name")?;
        g1_a.set_checked(true)?;
        let mut g1_b = Child::<RadioMenuItem>::init(&view_menu).await?;
        g1_b.set_text("Date")?;
        let _sep = Child::<SeparatorMenuItem>::init(&view_menu).await?;
        let mut g2_a = Child::<RadioMenuItem>::init(&view_menu).await?;
        g2_a.set_text("Asc")?;
        g2_a.set_checked(true)?;
        let mut g2_b = Child::<RadioMenuItem>::init(&view_menu).await?;
        g2_b.set_text("Desc")?;

        let g2_b_id = test_driver::menu_item_id(&*g2_b);
        assert!(test_driver::trigger_menu_item(g2_b_id));
        assert!(
            g1_a.is_checked()?,
            "group 1 must not be affected across separator"
        );
        assert!(!g2_a.is_checked()?);
        assert!(g2_b.is_checked()?);

        // 3. ToolBar item click & checked toggle via test_driver.
        let tb = Child::<ToolBar>::init(&new_win).await?;
        let mut tb_check = Child::<ToolBarCheckBox>::init(&*tb).await?;
        tb_check.set_text("Pin")?;
        let tb_check_id = test_driver::find_tool_bar_item_by_text("Pin").unwrap();
        assert!(test_driver::click_tool_bar_item(tb_check_id));
        assert!(tb_check.is_checked()?);

        Ok(())
    });
}

#[test]
fn rich_list_box_and_capture_api() {
    run_headless(|| async {
        let mut win = Child::<Window>::init(()).await?;
        win.set_size(Size::new(640.0, 480.0))?;
        win.set_visible(true)?;

        // Capture APIs return Ok(false) on headless stub without erroring.
        let tmp = std::env::temp_dir().join("winio-stub-grab-test.png");
        assert!(!win.grab_png(&tmp)?);
        let mut dlg = Child::<Dialog>::init(DialogInit {
            owner: MaybeBorrowedWindow(Some(win.as_window())),
            modal: true,
            resizable: false,
            sheet: false,
        })
        .await?;
        assert!(!dlg.grab_png(&tmp)?);
        assert!(!App::grab_active_dialog_png(&tmp)?);

        // Rich ListBoxItem contract checks.
        let mut lb = Child::<ListBox>::init(&win).await?;
        let lb_id = test_driver::widget_id(&*lb);

        let header = ListBoxItem::section_header("Drives");
        assert!(!header.is_selectable());
        assert_eq!(header.default_row_height(0), 24.0);
        assert_eq!(header.default_row_height(2), 32.0);

        let mut bad_header = ListBoxItem::section_header("Forced").with_selectable(true);
        assert!(!bad_header.is_selectable());
        bad_header = bad_header.with_meter(f64::NAN, Color::new(255, 0, 0, 255));
        assert_eq!(
            bad_header.clamped_meter(),
            Some((0.0, Color::new(255, 0, 0, 255)))
        );
        let bad_h = ListBoxItem::new("BadH").with_height(f64::NAN);
        assert_eq!(bad_h.effective_height(), None);

        let disk = ListBoxItem::new("System SSD")
            .with_subtitle("120 GB / 512 GB")
            .with_badge("HD", Some(Color::new(0x35, 0x84, 0xE4, 0xFF)))
            .with_text_color(Color::new(0x10, 0x20, 0x30, 0xFF))
            .with_meter(0.25, Color::new(0x2E, 0xCC, 0x71, 0xFF))
            .with_height(56.0);
        assert!(disk.is_selectable());
        assert_eq!(disk.effective_height(), Some(56.0));

        lb.push_rich(&header)?;
        lb.push_rich(&disk)?;
        lb.push("Plain Row")?;

        assert_eq!(lb.len()?, 3);
        // Primary text contract: get(i) returns item.text (not subtitle).
        assert_eq!(lb.get(0)?, "Drives");
        assert_eq!(lb.get(1)?, "System SSD");
        assert_eq!(lb.get(2)?, "Plain Row");
        assert_eq!(test_driver::list_box_rich_item(lb_id, 0), Some(header));
        assert_eq!(
            test_driver::list_box_rich_item(lb_id, 1),
            Some(disk.clone())
        );
        assert_eq!(test_driver::list_box_rich_item(lb_id, 2), None);

        // Non-selectable header cannot be selected programmatically or via test_driver.
        lb.set_selected(0, true)?;
        assert!(!lb.is_selected(0)?);
        assert!(!test_driver::select_list_item(lb_id, 0, true));
        assert!(!lb.is_selected(0)?);

        // Selectable rich item CAN be selected.
        assert!(test_driver::select_list_item(lb_id, 1, true));
        assert!(lb.is_selected(1)?);

        // Replacing a selected item with a non-selectable rich item clears selection.
        let non_sel = ListBoxItem::new("Disabled Row").with_selectable(false);
        lb.set_rich(1, &non_sel)?;
        assert!(!lb.is_selected(1)?);
        assert_eq!(lb.get(1)?, "Disabled Row");

        // Replacing a rich item with a plain item clears rich metadata & restores
        // selectability.
        lb.set(1, "Now Plain")?;
        assert_eq!(test_driver::list_box_rich_item(lb_id, 1), None);
        lb.set_selected(1, true)?;
        assert!(lb.is_selected(1)?);

        // set_rich_items replaces all items cleanly.
        lb.set_rich_items([ListBoxItem::section_header("Sec"), disk])?;
        assert_eq!(lb.len()?, 2);
        assert_eq!(lb.get(0)?, "Sec");
        assert_eq!(lb.get(1)?, "System SSD");

        // ButtonStyle tracking on Button and ToggleButton.
        let mut btn = Child::<Button>::init(&win).await?;
        let btn_id = test_driver::widget_id(&*btn);
        assert_eq!(
            test_driver::button_style(btn_id),
            Some(ButtonStyle::Standard)
        );
        btn.set_style(ButtonStyle::Tool)?;
        assert_eq!(test_driver::button_style(btn_id), Some(ButtonStyle::Tool));

        let mut tbtn = Child::<ToggleButton>::init(&win).await?;
        let tbtn_id = test_driver::widget_id(&*tbtn);
        tbtn.set_style(ButtonStyle::SegmentLeft)?;
        assert_eq!(
            test_driver::button_style(tbtn_id),
            Some(ButtonStyle::SegmentLeft)
        );

        Ok(())
    });
}
