#[cfg(any(feature = "compio-compat", feature = "media"))]
use std::ffi::OsString;
use std::{future::Future, pin::Pin};

pub use anyhow::{Error, Result};
use winio::prelude::*;

#[cfg(target_os = "android")]
mod android;

mod subviews;
use subviews::*;

mod icons;

pub struct MainModel {
    window: Child<Window>,
    menu_bar: Child<ExampleMenuBar>,
    tool_bar: Child<ExampleToolBar>,
    tabview: Child<TabView>,
    misc: Child<MiscPage>,
    canvas_input: Child<CanvasInputPage>,
    canvas_perf: Child<CanvasPerfPage>,
    dialogs_popovers: Child<DialogsPopoversPage>,
    splitter: Child<SplitterPage>,
    control_polish: Child<ControlPolishPage>,
    tree_view: Child<TreeViewPage>,
    canvas_a11y: Child<CanvasA11yPage>,
    fs: Child<FsPage>,
    net: Child<NetPage>,
    gallery: Child<GalleryPage>,
    scroll: Child<ScrollViewPage>,
    plotters: Child<PlottersPage>,
    wgpu: Child<WgpuPage>,
    media: Child<MediaPage>,
    webview: Child<WebViewPage>,
    markdown: Child<MarkdownPage>,
    clipboard: Child<ClipboardPage>,
    block_quit: bool,
}

#[derive(Debug)]
pub enum MainMessage {
    Close,
    QuitRequested,
    SetBlockQuit(bool),
    Export,
    Preferences,
    Redraw,
    ThemeChanged,
    ScaleFactorChanged(f64),
    #[cfg(feature = "compio-compat")]
    ChooseFile,
    #[cfg(feature = "compio-compat")]
    ChooseSaveFile,
    #[cfg(feature = "compio-compat")]
    OpenFile(OsString),
    #[cfg(feature = "compio-compat")]
    SaveFile(OsString),
    #[cfg(feature = "compio-compat")]
    ChooseFolder,
    #[cfg(feature = "compio-compat")]
    OpenFolder(OsString),
    ShowMessage(MessageBox),
    #[cfg(feature = "media")]
    ChooseMedia,
    #[cfg(feature = "media")]
    OpenMedia(OsString),
    #[cfg(all(feature = "webview", feature = "compio-compat"))]
    ChooseMarkdown,
    #[cfg(all(feature = "webview", feature = "compio-compat"))]
    OpenMarkdown(OsString),
    #[cfg(windows)]
    ChooseBackdrop(Backdrop),
    #[cfg(target_os = "macos")]
    ChooseVibrancy(Option<Vibrancy>),
    PushToCombo,
    PopFromCombo,
    ShowComboSelection,
    OpenSettingsDialog {
        resizable: bool,
        sheet: bool,
    },
    #[cfg(feature = "wgpu")]
    WgpuOption(bool),
}

impl Component for MainModel {
    type Error = Error;
    type Event = ();
    type Init<'a> = ();
    type Message = MainMessage;

    async fn init(_init: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: Window = (()) => {
                text: "Widgets example",
                size: Size::new(800.0, 700.0),
                loc: {
                    let monitors = Monitor::all()?;
                    if let Some(monitor) = monitors.first() {
                        let region = monitor.client_scaled();
                        region.origin + region.size / 2.0 - window.size()? / 2.0
                    } else {
                        Point::zero()
                    }
                },
            },
            tabview: TabView = (&window),
            menu_bar: ExampleMenuBar = (&window),
            tool_bar: ExampleToolBar = (&window),
            misc: MiscPage = (&*tabview),
            canvas_input: CanvasInputPage = (&*tabview),
            canvas_perf: CanvasPerfPage = (&*tabview),
            dialogs_popovers: DialogsPopoversPage = ((&*tabview, window.as_window())),
            splitter: SplitterPage = (&*tabview),
            control_polish: ControlPolishPage = (&*tabview),
            tree_view: TreeViewPage = (&*tabview),
            #[cfg(feature = "accessibility")]
            canvas_a11y: CanvasA11yPage = (&*tabview),
            #[cfg(not(feature = "accessibility"))]
            canvas_a11y: DummyPage = ((&*tabview, "Accessibility", "accessibility")),
            #[cfg(feature = "compio-compat")]
            fs: FsPage = (&*tabview),
            #[cfg(not(feature = "compio-compat"))]
            fs: DummyPage = ((&*tabview, "File IO", "compio-compat")),
            #[cfg(feature = "compio-compat")]
            net: NetPage = (&*tabview),
            #[cfg(not(feature = "compio-compat"))]
            net: DummyPage = ((&*tabview, "Networking", "compio-compat")),
            #[cfg(feature = "compio-compat")]
            gallery: GalleryPage = (&*tabview),
            #[cfg(not(feature = "compio-compat"))]
            gallery: DummyPage = ((&*tabview, "Images", "compio-compat")),
            scroll: ScrollViewPage = (&*tabview),
            #[cfg(feature = "plotters")]
            plotters: PlottersPage = (&*tabview),
            #[cfg(not(feature = "plotters"))]
            plotters: DummyPage = ((&*tabview, "Plotters", "plotters")),
            #[cfg(feature = "wgpu")]
            wgpu: WgpuPage = (&*tabview),
            #[cfg(not(feature = "wgpu"))]
            wgpu: DummyPage = ((&*tabview, "WGPU", "wgpu")),
            #[cfg(feature = "media")]
            media: MediaPage = (&*tabview),
            #[cfg(not(feature = "media"))]
            media: DummyPage = ((&*tabview, "Media", "media")),
            #[cfg(feature = "webview")]
            webview: WebViewPage = (&*tabview),
            #[cfg(not(feature = "webview"))]
            webview: DummyPage = ((&*tabview, "WebView", "webview")),
            #[cfg(all(feature = "webview", feature = "compio-compat"))]
            markdown: MarkdownPage = (&*tabview),
            #[cfg(not(all(feature = "webview", feature = "compio-compat")))]
            markdown: DummyPage = ((&*tabview, "Markdown", "webview,compio-compat")),
            clipboard: ClipboardPage = (&*tabview),
        }

        misc.show_password_prop()?
            .bind(menu_bar.sender(), ExampleMenuBarMessage::SetShowPassword);
        misc.show_password_prop()?
            .bind(tool_bar.sender(), ExampleToolBarMessage::SetShowPassword);
        menu_bar
            .show_password_prop()?
            .bind(misc.sender(), MiscPageMessage::SetPassword);
        tool_bar
            .show_password_prop()?
            .bind(misc.sender(), MiscPageMessage::SetPassword);
        menu_bar
            .wgpu_option_prop()?
            .bind(tool_bar.sender(), ExampleToolBarMessage::SetWgpuOption);
        tool_bar
            .wgpu_option_prop()?
            .bind(menu_bar.sender(), ExampleMenuBarMessage::SetWgpuOption);

        tabview
            .selection_prop()?
            .bind(sender, |_| MainMessage::Redraw);

        #[cfg(target_os = "android")]
        android::init_rustls(&window)?;

        window.show()?;

        Ok(Self {
            window,
            menu_bar,
            tool_bar,
            tabview,
            misc,
            canvas_input,
            canvas_perf,
            dialogs_popovers,
            splitter,
            control_polish,
            tree_view,
            canvas_a11y,
            fs,
            net,
            gallery,
            scroll,
            plotters,
            wgpu,
            media,
            webview,
            markdown,
            clipboard,
            block_quit: false,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        let quit_fut = async {
            loop {
                App::wait_quit_requested().await;
                sender.post(MainMessage::QuitRequested);
            }
        };
        let children_fut = async {
            start! {
                sender,
                self.window => {
                    WindowEvent::Close => MainMessage::Close,
                    WindowEvent::Resize => MainMessage::Redraw,
                    WindowEvent::ThemeChanged => MainMessage::ThemeChanged,
                    WindowEvent::ScaleFactorChanged(scale) => MainMessage::ScaleFactorChanged(scale),
                },
                self.tabview => {},
                self.misc => {
                    MiscPageEvent::ShowMessage(mb) => MainMessage::ShowMessage(mb),
                    #[cfg(windows)]
                    MiscPageEvent::ChooseBackdrop(b) => MainMessage::ChooseBackdrop(b),
                    #[cfg(target_os = "macos")]
                    MiscPageEvent::ChooseVibrancy(v) => MainMessage::ChooseVibrancy(v),
                },
                self.canvas_input => {},
                self.canvas_perf => {},
                self.dialogs_popovers => {
                    DialogsPopoversPageEvent::OpenDialog { resizable, sheet } => {
                        MainMessage::OpenSettingsDialog { resizable, sheet }
                    }
                },
                self.splitter => {},
                self.control_polish => {},
                self.tree_view => {},
                self.canvas_a11y => {},
                self.fs => {
                    #[cfg(feature = "compio-compat")]
                    FsPageEvent::ChooseFile => MainMessage::ChooseFile,
                    #[cfg(feature = "compio-compat")]
                    FsPageEvent::SaveFile => MainMessage::ChooseSaveFile,
                },
                self.net => {},
                self.gallery => {
                    #[cfg(feature = "compio-compat")]
                    GalleryPageEvent::ChooseFolder => MainMessage::ChooseFolder,
                },
                self.scroll => {
                    ScrollViewPageEvent::ShowMessage(mb) => MainMessage::ShowMessage(mb),
                },
                self.plotters => {},
                self.wgpu => {},
                self.media => {
                    #[cfg(feature = "media")]
                    MediaPageEvent::ChooseFile => MainMessage::ChooseMedia,
                    #[cfg(feature = "media")]
                    MediaPageEvent::ShowMessage(mb) => MainMessage::ShowMessage(mb),
                },
                self.webview => {},
                self.markdown => {
                    #[cfg(all(feature = "webview", feature = "compio-compat"))]
                    MarkdownPageEvent::ChooseFile => MainMessage::ChooseMarkdown,
                },
                self.clipboard => {},
                self.menu_bar => {
                    ExampleMenuBarEvent::Push => MainMessage::PushToCombo,
                    ExampleMenuBarEvent::Pop => MainMessage::PopFromCombo,
                    ExampleMenuBarEvent::Show => MainMessage::ShowComboSelection,
                    #[cfg(feature = "compio-compat")]
                    ExampleMenuBarEvent::OpenFile => MainMessage::ChooseFile,
                    ExampleMenuBarEvent::Export => MainMessage::Export,
                    ExampleMenuBarEvent::Preferences => MainMessage::Preferences,
                    ExampleMenuBarEvent::BlockQuit(v) => MainMessage::SetBlockQuit(v),
                    #[cfg(feature = "wgpu")]
                    ExampleMenuBarEvent::WgpuOption(v) => MainMessage::WgpuOption(v),
                },
                self.tool_bar => {
                    ExampleToolBarEvent::Push => MainMessage::PushToCombo,
                    ExampleToolBarEvent::Pop => MainMessage::PopFromCombo,
                    ExampleToolBarEvent::Show => MainMessage::ShowComboSelection,
                    #[cfg(feature = "compio-compat")]
                    ExampleToolBarEvent::OpenFile => MainMessage::ChooseFile,
                    #[cfg(feature = "wgpu")]
                    ExampleToolBarEvent::WgpuOption(v) => MainMessage::WgpuOption(v),
                }
            }
        };
        let ((), never) = futures_util::future::join(quit_fut, children_fut).await;
        never
    }

    async fn update_children(&mut self) -> Result<bool> {
        let mut subviews: Vec<Pin<Box<dyn Future<Output = Result<bool>>>>> = vec![
            Box::pin(self.misc.update()),
            Box::pin(self.canvas_input.update()),
            Box::pin(self.canvas_perf.update()),
            Box::pin(self.dialogs_popovers.update()),
            Box::pin(self.splitter.update()),
            Box::pin(self.control_polish.update()),
            Box::pin(self.tree_view.update()),
            Box::pin(self.canvas_a11y.update()),
            Box::pin(self.fs.update()),
            Box::pin(self.net.update()),
            Box::pin(self.gallery.update()),
            Box::pin(self.scroll.update()),
            Box::pin(self.plotters.update()),
            Box::pin(self.wgpu.update()),
            Box::pin(self.media.update()),
            Box::pin(self.webview.update()),
            Box::pin(self.markdown.update()),
            Box::pin(self.clipboard.update()),
        ];

        if let Some(index) = self.tabview.selection()? {
            let visible_subview = subviews.remove(index);
            try_join_update!(
                self.window.update(),
                self.menu_bar.update(),
                self.tool_bar.update(),
                self.tabview.update(),
                visible_subview,
                futures_util::future::try_join_all(subviews.into_iter()).map_ok(|_| false),
            )
        } else {
            try_join_update!(
                self.window.update(),
                self.menu_bar.update(),
                self.tool_bar.update(),
                self.tabview.update(),
                futures_util::future::try_join_all(subviews.into_iter()).map_ok(|_| false)
            )
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            MainMessage::Close => {
                if cfg!(any(target_os = "ios", target_os = "android")) {
                    sender.output(());
                } else {
                    match MessageBox::new()
                        .title("Example")
                        .message("Close window?")
                        .instruction("The window is about to close.")
                        .style(MessageBoxStyle::Info)
                        .buttons(MessageBoxButton::Yes | MessageBoxButton::No)
                        .custom_button(CustomButton::new(114, "114"))
                        .show(&self.window)?
                        .await?
                    {
                        MessageBoxResponse::Yes | MessageBoxResponse::Custom(114) => {
                            sender.output(());
                        }
                        _ => {}
                    }
                }
                Ok(false)
            }
            MainMessage::QuitRequested => {
                if self.block_quit {
                    App::reply_quit(false);
                    MessageBox::new()
                        .title("Quit Blocked")
                        .message("Quit was blocked because 'Block Quit' is checked.")
                        .style(MessageBoxStyle::Info)
                        .buttons(MessageBoxButton::Ok)
                        .show(&self.window)?
                        .await?;
                } else {
                    App::reply_quit(true);
                    sender.output(());
                }
                Ok(false)
            }
            MainMessage::SetBlockQuit(v) => {
                self.block_quit = v;
                Ok(false)
            }
            MainMessage::Export => {
                MessageBox::new()
                    .title("Export")
                    .message("Export menu action triggered!")
                    .style(MessageBoxStyle::Info)
                    .buttons(MessageBoxButton::Ok)
                    .show(&self.window)?
                    .await?;
                Ok(false)
            }
            MainMessage::Preferences => {
                MessageBox::new()
                    .title("Preferences")
                    .message("Preferences menu action triggered!")
                    .style(MessageBoxStyle::Info)
                    .buttons(MessageBoxButton::Ok)
                    .show(&self.window)?
                    .await?;
                Ok(false)
            }
            MainMessage::Redraw => Ok(true),
            MainMessage::ThemeChanged => {
                let misc = self.misc.emit(MiscPageMessage::Redraw).await?;
                let canvas_input = self
                    .canvas_input
                    .emit(CanvasInputPageMessage::Redraw)
                    .await?;
                let dialogs_popovers = self
                    .dialogs_popovers
                    .emit(DialogsPopoversPageMessage::Redraw)
                    .await?;
                let splitter = self.splitter.emit(SplitterPageMessage::Redraw).await?;
                #[cfg(feature = "accessibility")]
                let canvas_a11y = self.canvas_a11y.emit(CanvasA11yPageMessage::Redraw).await?;
                #[cfg(not(feature = "accessibility"))]
                let canvas_a11y = false;
                let tool_bar = self.tool_bar.emit(ExampleToolBarMessage::Redraw).await?;
                Ok(misc || canvas_input || dialogs_popovers || splitter || canvas_a11y || tool_bar)
            }
            MainMessage::ScaleFactorChanged(scale) => {
                let title = format!("Widgets example ({scale:.2}x)");
                self.window.set_text(title)?;
                let misc = self.misc.emit(MiscPageMessage::Redraw).await?;
                let canvas_input = self
                    .canvas_input
                    .emit(CanvasInputPageMessage::Redraw)
                    .await?;
                let dialogs_popovers = self
                    .dialogs_popovers
                    .emit(DialogsPopoversPageMessage::Redraw)
                    .await?;
                let splitter = self.splitter.emit(SplitterPageMessage::Redraw).await?;
                #[cfg(feature = "accessibility")]
                let canvas_a11y = self.canvas_a11y.emit(CanvasA11yPageMessage::Redraw).await?;
                #[cfg(not(feature = "accessibility"))]
                let canvas_a11y = false;
                Ok(misc || canvas_input || dialogs_popovers || splitter || canvas_a11y)
            }
            #[cfg(feature = "compio-compat")]
            MainMessage::ChooseFile => {
                if let Some(p) = FileBox::new()
                    .title("Open file")
                    .add_filter(("All files", "*.*"))
                    .open(&self.window)?
                    .await?
                {
                    sender.post(MainMessage::OpenFile(p));
                }
                Ok(false)
            }
            #[cfg(feature = "compio-compat")]
            MainMessage::ChooseSaveFile => {
                if let Some(p) = FileBox::new()
                    .title("Save file")
                    .add_filter(("All files", "*.*"))
                    .save(&self.window)?
                    .await?
                {
                    sender.post(MainMessage::SaveFile(p));
                }
                Ok(false)
            }
            #[cfg(feature = "compio-compat")]
            MainMessage::OpenFile(p) => self.fs.emit(FsPageMessage::OpenFile(p)).await,
            #[cfg(feature = "compio-compat")]
            MainMessage::SaveFile(p) => self.fs.emit(FsPageMessage::SaveFile(p)).await,
            #[cfg(feature = "compio-compat")]
            MainMessage::ChooseFolder => {
                if let Some(p) = FileBox::new()
                    .title("Open folder")
                    .open_folder(&self.window)?
                    .await?
                {
                    sender.post(MainMessage::OpenFolder(p));
                }
                Ok(false)
            }
            #[cfg(feature = "compio-compat")]
            MainMessage::OpenFolder(p) => {
                self.gallery.emit(GalleryPageMessage::OpenFolder(p)).await
            }
            MainMessage::ShowMessage(mb) => {
                mb.show(&self.window)?.await?;
                Ok(false)
            }
            #[cfg(feature = "media")]
            MainMessage::ChooseMedia => {
                if let Some(p) = FileBox::new()
                    .title("Open media file")
                    .add_filter(("MP4 video", "*.mp4"))
                    .add_filter(("All files", "*.*"))
                    .open(&self.window)?
                    .await?
                {
                    sender.post(MainMessage::OpenMedia(p));
                }
                Ok(false)
            }
            #[cfg(feature = "media")]
            MainMessage::OpenMedia(p) => self.media.emit(MediaPageMessage::OpenFile(p)).await,
            #[cfg(all(feature = "webview", feature = "compio-compat"))]
            MainMessage::ChooseMarkdown => {
                if let Some(p) = FileBox::new()
                    .title("Open markdown file")
                    .add_filter(("Markdown files", "*.md"))
                    .add_filter(("All files", "*.*"))
                    .open(&self.window)?
                    .await?
                {
                    sender.post(MainMessage::OpenMarkdown(p));
                }
                Ok(false)
            }
            #[cfg(all(feature = "webview", feature = "compio-compat"))]
            MainMessage::OpenMarkdown(p) => {
                self.markdown.emit(MarkdownPageMessage::OpenFile(p)).await
            }
            #[cfg(windows)]
            MainMessage::ChooseBackdrop(backdrop) => {
                self.window.set_backdrop(backdrop)?;
                Ok(true)
            }
            #[cfg(target_os = "macos")]
            MainMessage::ChooseVibrancy(vibrancy) => {
                self.window.set_vibrancy(vibrancy)?;
                Ok(true)
            }
            MainMessage::PushToCombo => self.misc.emit(MiscPageMessage::Push).await,
            MainMessage::PopFromCombo => self.misc.emit(MiscPageMessage::Pop).await,
            MainMessage::ShowComboSelection => self.misc.emit(MiscPageMessage::Show).await,
            MainMessage::OpenSettingsDialog { resizable, sheet } => {
                let init = DialogInit::new(&self.window)
                    .resizable(resizable)
                    .sheet(sheet);
                let res = SettingsDialog::run_until_event(init).await?;
                self.dialogs_popovers
                    .emit(DialogsPopoversPageMessage::DialogFinished(res))
                    .await
            }
            #[cfg(feature = "wgpu")]
            MainMessage::WgpuOption(v) => self.wgpu.emit(WgpuPageMessage::Clockwise(v)).await,
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.client_size()?;
        {
            let mut root_panel = layout! {
                Grid::from_str("1*", "1*").unwrap(),
                self.tabview => {
                    margin: Margin::new(0.0, 4.0, 4.0, 4.0),
                    halign: HAlign::Stretch,
                    valign: VAlign::Stretch
                }
            };
            root_panel.set_size(csize)?;
        }
        Ok(())
    }

    fn render_children(&mut self) -> Result<()> {
        if let Some(index) = self.tabview.selection()? {
            match index {
                0 => self.misc.render()?,
                1 => self.canvas_input.render()?,
                2 => self.canvas_perf.render()?,
                3 => self.dialogs_popovers.render()?,
                4 => self.splitter.render()?,
                5 => self.control_polish.render()?,
                6 => self.tree_view.render()?,
                7 => self.canvas_a11y.render()?,
                8 => self.fs.render()?,
                9 => self.net.render()?,
                10 => self.gallery.render()?,
                11 => self.scroll.render()?,
                12 => self.plotters.render()?,
                13 => self.wgpu.render()?,
                14 => self.media.render()?,
                15 => self.webview.render()?,
                16 => self.markdown.render()?,
                17 => self.clipboard.render()?,
                _ => {}
            }
        }
        Ok(())
    }
}
