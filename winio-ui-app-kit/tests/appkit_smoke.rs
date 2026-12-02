#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}

#[cfg(target_os = "macos")]
mod macos {
    use futures_util::StreamExt;
    #[cfg(feature = "accessibility")]
    use objc2::{msg_send, runtime::AnyObject};
    #[cfg(feature = "accessibility")]
    use objc2_foundation::NSPoint;
    use winio_handle::{AsWidget, AsWindow};
    use winio_primitive::{
        Color, CursorShape, DataEntry, DataFormat, DrawingImageOptions, Font, FontWeight,
        InterpolationMode, KeyCode, Modifiers, Orient, Point, Rect, Shortcut, Size,
        SolidColorBrush, StandardMenuItem, TextTrimming,
    };
    use winio_ui_app_kit::*;

    pub fn run() {
        let app = App::new().expect("App::new on main thread");

        // M0 / M1: Platform queries
        let _theme = color_theme().expect("color_theme");
        let _accent = accent_color().expect("accent_color");
        let _sys_colors = system_colors().expect("system_colors");
        let _monitors = monitor_get_all().expect("monitor_get_all");

        // M0 / M1: Window lifecycle, geometry, loc round-trip, scale factor, vibrancy
        let mut window = Window::new().expect("Window::new");
        window.set_text("AppKit Smoke Test").expect("set_text");
        assert_eq!(window.text().unwrap(), "AppKit Smoke Test");
        window.set_size(Size::new(640.0, 480.0)).expect("set_size");
        assert_eq!(window.size().unwrap(), Size::new(640.0, 480.0));
        window.set_loc(Point::new(100.0, 120.0)).expect("set_loc");
        let loc = window.loc().expect("loc");
        assert!(
            (loc.x - 100.0).abs() < 2.0 && (loc.y - 120.0).abs() < 2.0,
            "window loc={loc:?}"
        );
        let scale = window.scale_factor().expect("scale_factor");
        assert!(scale.is_finite() && scale > 0.0);
        assert!(window.client_size().unwrap().width > 0.0);
        window
            .set_vibrancy(Some(Vibrancy::Sidebar))
            .expect("set_vibrancy");
        assert_eq!(window.vibrancy().unwrap(), Some(Vibrancy::Sidebar));
        window.set_vibrancy(None).expect("clear vibrancy");

        // M4: MenuBar, app_menu, shortcuts, standard roles, check/radio/separator,
        // PopupMenu
        {
            let menu_bar = MenuBar::new(&window).expect("MenuBar::new");
            let app_menu = menu_bar.app_menu().expect("app_menu should exist on macOS");
            let mut prefs = MenuItem::new(app_menu).expect("prefs MenuItem");
            prefs.set_text("Preferences...").expect("prefs text");
            prefs
                .set_shortcut(Some(Shortcut::primary(KeyCode::Char(','))))
                .expect("prefs shortcut");
            prefs
                .set_standard_role(StandardMenuItem::Preferences)
                .expect("prefs role");
            let mut quit = MenuItem::new(app_menu).expect("quit MenuItem");
            quit.set_text("Quit").expect("quit text");
            quit.set_standard_role(StandardMenuItem::Quit)
                .expect("quit role");

            let mut file_bar_item = MenuBarItem::new(&menu_bar).expect("MenuBarItem");
            file_bar_item.set_text("File").expect("MenuBarItem text");
            assert_eq!(file_bar_item.text().unwrap(), "File");

            let mut open_item = MenuItem::new(&file_bar_item).expect("open item");
            open_item.set_text("Open").expect("open text");
            let sc = Shortcut::primary(KeyCode::Char('o'));
            open_item.set_shortcut(Some(sc)).expect("open shortcut");
            assert_eq!(open_item.shortcut().unwrap(), Some(sc));
            open_item.set_enabled(false).expect("disable open item");
            assert!(!open_item.is_enabled().unwrap());

            let _sep = SeparatorMenuItem::new(&file_bar_item).expect("SeparatorMenuItem");

            let mut chk = CheckMenuItem::new(&file_bar_item).expect("CheckMenuItem");
            chk.set_text("Wrap").expect("chk text");
            chk.set_checked(true).expect("chk checked");
            assert!(chk.is_checked().unwrap());
            chk.set_shortcut(Some(Shortcut::new(Modifiers::ALT, KeyCode::Char('z'))))
                .expect("chk shortcut");

            let mut rad = RadioMenuItem::new(&file_bar_item).expect("RadioMenuItem");
            rad.set_text("Option A").expect("rad text");
            rad.set_checked(true).expect("rad checked");
            assert!(rad.is_checked().unwrap());

            let popup = PopupMenu::new().expect("PopupMenu::new");
            let mut pop_item = MenuItem::new(&popup).expect("popup item");
            pop_item.set_text("Action").expect("popup item text");
        }

        // M5: Dialog (non-modal, modal, sheet) & Popover
        {
            let mut dlg = Dialog::new(Some(window.as_window()), false, true, false)
                .expect("Dialog::new non-modal");
            dlg.set_text("Test Dialog").expect("dlg text");
            assert_eq!(dlg.text().unwrap(), "Test Dialog");
            dlg.set_size(Size::new(320.0, 200.0)).expect("dlg size");
            dlg.set_loc(Point::new(150.0, 160.0)).expect("dlg set_loc");
            let dloc = dlg.loc().expect("dlg loc");
            assert!(
                (dloc.x - 150.0).abs() < 2.0 && (dloc.y - 160.0).abs() < 2.0,
                "dlg loc={dloc:?}"
            );
            dlg.center_on_owner().expect("dlg center_on_owner");
            let mut ok_btn = Button::new(&dlg).expect("dlg button");
            ok_btn.set_text("OK").expect("ok text");
            dlg.set_default_button(Some(ok_btn.as_widget()))
                .expect("set_default_button");
            dlg.set_default_button(None).expect("clear default button");

            let mut modal_dlg = Dialog::new(Some(window.as_window()), true, false, false)
                .expect("Dialog::new modal");
            modal_dlg
                .set_visible(true)
                .expect("modal set_visible(true)");
            modal_dlg
                .set_visible(false)
                .expect("modal set_visible(false)");

            let _sheet_dlg = Dialog::new(Some(window.as_window()), true, false, true)
                .expect("Dialog::new sheet");

            let mut pop = Popover::new(&window).expect("Popover::new");
            assert!(!pop.is_shown().unwrap());
            pop.hide().expect("Popover::hide when hidden");
        }

        // M6: Splitter (horizontal & vertical)
        {
            let mut hsplit = Splitter::new(&window, Orient::Horizontal).expect("Splitter H");
            assert_eq!(hsplit.orient().unwrap(), Orient::Horizontal);
            hsplit.set_min_sizes(60.0, 80.0).expect("set_min_sizes");
            assert_eq!(hsplit.min_sizes().unwrap(), (60.0, 80.0));
            hsplit
                .set_split_pos(120.0)
                .expect("set_split_pos before layout");
            hsplit
                .set_size(Size::new(400.0, 300.0))
                .expect("hsplit set_size");
            assert_eq!(hsplit.split_pos().unwrap(), 120.0);
            assert!(hsplit.first_size().unwrap().width > 100.0);
            assert!(hsplit.second_size().unwrap().width > 200.0);
            hsplit.set_split_pos(20.0).expect("clamped split_pos");
            assert_eq!(hsplit.split_pos().unwrap(), 60.0);
            hsplit.set_enabled(false).expect("disable splitter");
            assert!(!hsplit.is_enabled().unwrap());

            let _child_in_first = Label::new(hsplit.first()).expect("child in first pane");
            let _child_in_second = Label::new(hsplit.second()).expect("child in second pane");

            let mut vsplit = Splitter::new(&window, Orient::Vertical).expect("Splitter V");
            vsplit
                .set_size(Size::new(300.0, 300.0))
                .expect("vsplit set_size");
            assert_eq!(vsplit.orient().unwrap(), Orient::Vertical);
            assert!(vsplit.first_size().unwrap().height > 100.0);
            assert!(vsplit.second_size().unwrap().height > 100.0);
        }

        // M7: Label (trimming, word_wrap, text_color, font + weight), ToggleButton,
        // ScrollView
        {
            let mut label = Label::new(&window).expect("Label::new");
            label.set_text("Hello macOS").expect("label text");
            label
                .set_trimming(TextTrimming::EndEllipsis)
                .expect("set_trimming");
            assert_eq!(label.trimming().unwrap(), TextTrimming::EndEllipsis);
            label.set_word_wrap(true).expect("set_word_wrap");
            assert!(label.word_wrap().unwrap());
            let m = label.measure().expect("label measure");
            assert_eq!(m.minimum.width, 0.0);
            label
                .set_text_color(Some(Color::new(255, 128, 0, 255)))
                .expect("set_text_color");
            assert_eq!(
                label.text_color().unwrap(),
                Some(Color::new(255, 128, 0, 255))
            );
            label.set_text_color(None).expect("reset text_color");

            // Test system font weights round-trip
            for weight in [
                FontWeight::Light,
                FontWeight::Normal,
                FontWeight::Medium,
                FontWeight::SemiBold,
                FontWeight::Bold,
            ] {
                let font = Font {
                    family: String::new(),
                    size: 16.0,
                    bold: weight.is_bold(),
                    italic: false,
                    weight: Some(weight),
                };
                label.set_font(font).expect("set_font system weight");
                let read_back = label.font().expect("font");
                assert!(
                    (read_back.size - 16.0).abs() < 0.1,
                    "size={}",
                    read_back.size
                );
                assert_eq!(
                    read_back.weight,
                    Some(weight),
                    "system font weight mismatch: expected {weight:?}, got {:?}",
                    read_back.weight
                );
            }

            // Test named font + bold + italic
            let named_font = Font {
                family: "Helvetica Neue".to_string(),
                size: 15.0,
                bold: true,
                italic: true,
                weight: Some(FontWeight::Bold),
            };
            label.set_font(named_font).expect("set_font named");
            let read_back = label.font().expect("font named");
            assert!((read_back.size - 15.0).abs() < 0.1);
            assert!(read_back.italic, "expected italic=true, got {read_back:?}");

            let mut toggle = ToggleButton::new(&window).expect("ToggleButton::new");
            toggle.set_text("Toggle").expect("toggle text");
            assert!(!toggle.is_checked().unwrap());
            toggle.set_checked(true).expect("toggle set_checked");
            assert!(toggle.is_checked().unwrap());

            let mut sv = ScrollView::new(&window).expect("ScrollView::new");
            sv.set_size(Size::new(200.0, 150.0)).expect("sv size");
            let mut inner_btn = Button::new(&sv).expect("inner btn");
            inner_btn
                .set_loc(Point::new(0.0, 400.0))
                .expect("inner loc");
            inner_btn
                .set_size(Size::new(100.0, 40.0))
                .expect("inner size");
            sv.measure().expect("sv measure");
            // Starts scrolled to top (0, 0).
            assert_eq!(sv.scroll_pos().unwrap(), Point::zero());
            sv.set_scroll_pos(Point::new(0.0, 100.0))
                .expect("set_scroll_pos");
            let pos = sv.scroll_pos().expect("scroll_pos");
            assert!((pos.y - 100.0).abs() < 2.0, "scroll_pos={pos:?}");
            // Preserves scroll_pos across re-measure / resize.
            sv.measure().expect("sv re-measure");
            let pos_after_measure = sv.scroll_pos().expect("scroll_pos after measure");
            assert!(
                (pos_after_measure.y - 100.0).abs() < 2.0,
                "scroll_pos after measure={pos_after_measure:?}"
            );
            sv.scroll_to_rect(Rect::new(Point::new(0.0, 380.0), Size::new(50.0, 40.0)))
                .expect("scroll_to_rect");
            let pos2 = sv.scroll_pos().expect("scroll_pos after scroll_to_rect");
            assert!(pos2.y > pos.y, "expected scroll down: {pos:?} -> {pos2:?}");
        }

        // M8: TreeView hierarchy, cell instantiation, icon, expand/collapse, select,
        // hit_test, drag, remove, clear
        {
            let mut tree = TreeView::new(&window).expect("TreeView::new");
            tree.set_size(Size::new(240.0, 200.0)).expect("tree size");
            let root = tree
                .insert_node(None, 0, "Root", true)
                .expect("insert root");
            let child1 = tree
                .insert_node(Some(root), 0, "Child 1", false)
                .expect("insert child1");
            let child2 = tree
                .insert_node(Some(root), 1, "Child 2", false)
                .expect("insert child2");
            assert_eq!(tree.node_text(root).unwrap(), "Root");
            tree.set_node_text(child1, "Child One")
                .expect("set_node_text");
            assert_eq!(tree.node_text(child1).unwrap(), "Child One");

            let icon_img =
                Image::try_from(image::DynamicImage::new_rgba8(16, 16)).expect("Image::try_from");
            tree.set_node_icon(root, Some(&icon_img))
                .expect("set_node_icon");
            tree.set_node_icon(root, None).expect("clear node icon");

            assert!(!tree.is_expanded(root).unwrap());
            tree.expand(root).expect("expand root");
            assert!(tree.is_expanded(root).unwrap());

            // Inserting a new sibling under an expanded parent must preserve expansion!
            let _child3 = tree
                .insert_node(Some(root), 2, "Child 3", false)
                .expect("insert child3");
            assert!(
                tree.is_expanded(root).unwrap(),
                "root should remain expanded after insert_node"
            );

            // Force layout so outline view instantiates cells via
            // outlineView:viewForTableColumn:item:
            tree.as_widget().as_app_kit().layoutSubtreeIfNeeded();
            assert_eq!(
                tree.hit_test(Point::new(30.0, 20.0))
                    .expect("hit_test root"),
                Some(root),
                "hit_test first row should be root"
            );
            assert_eq!(
                tree.hit_test(Point::new(30.0, 40.0))
                    .expect("hit_test child1"),
                Some(child1),
                "hit_test second row should be child1"
            );

            tree.select(Some(child2)).expect("select child2");
            assert_eq!(tree.selected().unwrap(), Some(child2));
            tree.scroll_to(child1).expect("scroll_to child1");

            tree.collapse(root).expect("collapse root");
            assert!(!tree.is_expanded(root).unwrap());

            assert_eq!(tree.hit_test(Point::new(-5.0, 10.0)).unwrap(), None);
            assert_eq!(tree.hit_test(Point::new(f64::NAN, 10.0)).unwrap(), None);

            tree.set_drag_enabled(true).expect("enable drag");
            assert!(tree.is_drag_enabled().unwrap());
            tree.set_can_drag(|_| true);
            tree.set_can_drop(|p| p.target != Some(p.source));
            tree.set_drag_enabled(false).expect("disable drag");

            tree.remove_node(child1).expect("remove_node");
            assert!(tree.node_text(child1).is_err());
            tree.clear().expect("tree clear");
            assert!(tree.node_text(root).is_err());
        }

        // M2 / M3 / M9: Canvas drawing (including real drawRect:), cursor, focus, live
        // accessibility
        {
            let mut canvas = Canvas::new(&window).expect("Canvas::new");
            canvas
                .set_size(Size::new(200.0, 150.0))
                .expect("canvas size");
            let cscale = canvas.scale_factor().expect("canvas scale_factor");
            assert!(cscale.is_finite() && cscale > 0.0);
            for shape in [
                CursorShape::Default,
                CursorShape::Pointer,
                CursorShape::OpenHand,
                CursorShape::ClosedHand,
                CursorShape::Move,
                CursorShape::Crosshair,
                CursorShape::Text,
                CursorShape::ResizeWE,
                CursorShape::ResizeNS,
                CursorShape::ResizeNWSE,
                CursorShape::ResizeNESW,
                CursorShape::NotAllowed,
            ] {
                canvas.set_cursor(shape).expect("set_cursor");
            }
            {
                let mut ctx = canvas.context().expect("canvas context");
                ctx.clear(Color::new(20, 30, 40, 255)).expect("clear");
                ctx.push_clip(Rect::new(Point::new(10.0, 10.0), Size::new(50.0, 50.0)))
                    .expect("push_clip");
                ctx.fill_rect(
                    SolidColorBrush::new(Color::new(255, 0, 0, 255)),
                    Rect::new(Point::new(0.0, 0.0), Size::new(100.0, 100.0)),
                )
                .expect("fill_rect");
                ctx.pop_clip().expect("pop_clip");
                ctx.set_interpolation_mode(InterpolationMode::HighQuality);
                let img = ctx
                    .create_image_from_rgba_bytes(2, 2, &[255; 16], DrawingImageOptions::default())
                    .expect("create_image_from_rgba_bytes");
                ctx.draw_image(&img, Rect::new(Point::zero(), Size::new(10.0, 10.0)), None)
                    .expect("draw_image");
            }
            // Trigger real drawRect: via NSView bitmap caching
            let ns_view = canvas.as_widget().as_app_kit();
            let bounds = ns_view.bounds();
            if let Some(rep) = ns_view.bitmapImageRepForCachingDisplayInRect(bounds) {
                ns_view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
            }

            #[cfg(feature = "accessibility")]
            {
                let root_id = accesskit::NodeId(1);
                let child_id = accesskit::NodeId(2);
                let mut root = accesskit::Node::new(accesskit::Role::Canvas);
                root.set_label("Smoke Canvas");
                root.set_children(vec![child_id]);
                let mut child = accesskit::Node::new(accesskit::Role::Button);
                child.set_label("Item 1");
                child.set_bounds(accesskit::Rect::new(10.0, 10.0, 80.0, 40.0));
                let update = accesskit::TreeUpdate {
                    nodes: vec![(root_id, root), (child_id, child)],
                    tree: Some(accesskit::TreeInfo::new(root_id)),
                    tree_id: accesskit::TreeId::ROOT,
                    focus: child_id,
                };
                canvas
                    .enable_accessibility(update)
                    .expect("enable_accessibility");

                // Actually invoke NSAccessibility selectors to activate
                // accesskit_macos::Adapter!
                let ns_view = canvas.as_widget().as_app_kit();
                unsafe {
                    let children: *mut AnyObject = msg_send![ns_view, accessibilityChildren];
                    assert!(
                        !children.is_null(),
                        "accessibilityChildren should be non-null"
                    );
                    let _focused: *mut AnyObject =
                        msg_send![ns_view, accessibilityFocusedUIElement];
                    let hit: *mut AnyObject =
                        msg_send![ns_view, accessibilityHitTest: NSPoint::new(20.0, 20.0)];
                    assert!(!hit.is_null(), "accessibilityHitTest should return a node");
                }

                // Now push an incremental update while the adapter is ACTIVE!
                let mut child_updated = accesskit::Node::new(accesskit::Role::Button);
                child_updated.set_label("Item 1 Updated");
                child_updated.set_bounds(accesskit::Rect::new(10.0, 10.0, 80.0, 40.0));
                canvas
                    .update_accessibility(accesskit::TreeUpdate {
                        nodes: vec![(child_id, child_updated)],
                        tree: None,
                        tree_id: accesskit::TreeId::ROOT,
                        focus: child_id,
                    })
                    .expect("active update_accessibility");
            }
        }

        // WgpuCanvas construction
        #[cfg(feature = "wgpu")]
        {
            let mut wgpu_canvas = WgpuCanvas::new(&window).expect("WgpuCanvas::new");
            wgpu_canvas
                .set_size(Size::new(128.0, 128.0))
                .expect("WgpuCanvas set_size");
            wgpu_canvas
                .set_cursor(CursorShape::Pointer)
                .expect("WgpuCanvas set_cursor");
        }

        // M7: Data custom MIME round-trip via into_stream & App::block_on async
        // execution
        app.block_on(async {
            let mut data = Data::new().expect("Data::new");
            data.insert(DataEntry::Text("hello".to_string()))
                .await
                .expect("insert text");
            data.insert(DataEntry::Custom {
                mime: "com.winio.test.custom".to_string(),
                bytes: vec![1, 2, 3, 4],
            })
            .await
            .expect("insert custom");
            let formats: Vec<DataFormat> = data.formats().expect("formats").collect();
            assert!(formats.contains(&DataFormat::Text), "formats={formats:?}");
            assert!(formats.contains(&DataFormat::Custom), "formats={formats:?}");

            let mut entries = data.into_stream();
            let mut saw_text = false;
            let mut saw_custom = false;
            while let Some(entry) = entries.next().await {
                match entry.expect("stream entry") {
                    DataEntry::Text(s) => {
                        assert_eq!(s, "hello");
                        saw_text = true;
                    }
                    DataEntry::Custom { mime, bytes } => {
                        assert_eq!(mime, "com.winio.test.custom");
                        assert_eq!(bytes, vec![1, 2, 3, 4]);
                        saw_custom = true;
                    }
                    _ => {}
                }
            }
            assert!(
                saw_text && saw_custom,
                "text={saw_text}, custom={saw_custom}"
            );
        });

        drop(window);
        drop(app);
        println!("AppKit smoke test passed!");
    }
}
