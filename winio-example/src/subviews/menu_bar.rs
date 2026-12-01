//! The example menu bar.

use winio::prelude::*;

use crate::{Error, Result};

pub struct ExampleMenuBar {
    menu_bar: Child<MenuBar>,
    file_item: Child<MenuBarItem>,
    open_file_item: Child<MenuItem>,
    export_item: Child<MenuItem>,
    #[allow(dead_code)]
    file_sep_item: Child<SeparatorMenuItem>,
    block_quit_item: Child<CheckMenuItem>,
    preferences_item: Child<MenuItem>,
    quit_item: Child<MenuItem>,
    widgets_item: Child<MenuBarItem>,
    combo_control_item: Child<PopupMenuItem>,
    push_item: Child<MenuItem>,
    pop_item: Child<MenuItem>,
    show_item: Child<MenuItem>,
    #[allow(dead_code)]
    sep_item: Child<SeparatorMenuItem>,
    show_password_item: Child<CheckMenuItem>,
    wgpu_item: Child<MenuBarItem>,
    wgpu_option_group: Child<RadioGroup<RadioMenuItem>>,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum ExampleMenuBarEvent {
    Push,
    Pop,
    Show,
    OpenFile,
    Export,
    Preferences,
    BlockQuit(bool),
    WgpuOption(bool),
}

#[derive(Debug)]
pub enum ExampleMenuBarMessage {
    Push,
    Pop,
    Show,
    SetShowPassword(bool),
    SetWgpuOption(Option<usize>),
    OpenFile,
    Export,
    Preferences,
    BlockQuit(bool),
    WgpuOption(Option<usize>),
}

impl Component for ExampleMenuBar {
    type Error = Error;
    type Event = ExampleMenuBarEvent;
    type Init<'a> = BorrowedWindow<'a>;
    type Message = ExampleMenuBarMessage;

    async fn init(init: Self::Init<'_>, sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            menu_bar: MenuBar = (init),
            file_item: MenuBarItem = (&*menu_bar) => {
                text: "File",
            },
            open_file_item: MenuItem = (&file_item) => {
                text: "Open file...",
                icon: Some(&crate::icons::open()?),
                shortcut: Some(Shortcut::primary(KeyCode::Char('O'))),
                enabled: cfg!(feature = "compio-compat")
            },
            export_item: MenuItem = (&file_item) => {
                text: "Export...",
                shortcut: Some(Shortcut::primary_shift(KeyCode::Char('E'))),
            },
            file_sep_item: SeparatorMenuItem = (&file_item),
            block_quit_item: CheckMenuItem = (&file_item) => {
                text: "Block Quit",
            },
            widgets_item: MenuBarItem = (&*menu_bar) => {
                text: "Widgets",
            },
            combo_control_item: PopupMenuItem = (&widgets_item) => {
                text: "Combo control",
            },
            push_item: MenuItem = (&combo_control_item) => {
                text: "Push",
            },
            pop_item: MenuItem = (&combo_control_item) => {
                text: "Pop",
            },
            show_item: MenuItem = (&combo_control_item) => {
                text: "Show",
            },
            sep_item: SeparatorMenuItem = (&widgets_item),
            show_password_item: CheckMenuItem = (&widgets_item) => {
                text: "Show password",
                shortcut: Some(Shortcut::primary_shift(KeyCode::Char('P'))),
            },
            wgpu_item: MenuBarItem = (&*menu_bar) => {
                text: "WGPU",
                enabled: cfg!(feature = "wgpu"),
            },
            wgpu_clockwise_item: RadioMenuItem = (&wgpu_item) => {
                text: "Clockwise",
            },
            wgpu_counter_clockwise_item: RadioMenuItem = (&wgpu_item) => {
                text: "Counter clockwise",
            },
            wgpu_option_group: RadioGroup<RadioMenuItem> = ([wgpu_clockwise_item, wgpu_counter_clockwise_item]) => {
                selection: 0,
            },
        }

        let app_container = menu_bar
            .app_menu()
            .unwrap_or_else(|| file_item.as_menu_container());
        let mut preferences_item = Child::<MenuItem>::init(app_container).await?;
        preferences_item.set_standard_role(StandardMenuItem::Preferences)?;
        let mut quit_item = Child::<MenuItem>::init(app_container).await?;
        quit_item.set_standard_role(StandardMenuItem::Quit)?;

        block_quit_item
            .checked_prop()?
            .bind(sender, ExampleMenuBarMessage::BlockQuit);

        wgpu_option_group
            .selection_prop()?
            .bind(sender, ExampleMenuBarMessage::WgpuOption);

        Ok(Self {
            menu_bar,
            file_item,
            open_file_item,
            export_item,
            file_sep_item,
            block_quit_item,
            preferences_item,
            quit_item,
            widgets_item,
            combo_control_item,
            push_item,
            pop_item,
            show_item,
            sep_item,
            show_password_item,
            wgpu_item,
            wgpu_option_group,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.menu_bar => {},
            self.widgets_item => {},
            self.combo_control_item => {},
            self.push_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::Push,
            },
            self.pop_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::Pop,
            },
            self.show_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::Show,
            },
            self.show_password_item => {},
            self.file_item => {},
            self.open_file_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::OpenFile,
            },
            self.export_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::Export,
            },
            self.block_quit_item => {},
            self.preferences_item => {
                MenuItemEvent::Click => ExampleMenuBarMessage::Preferences,
            },
            self.quit_item => {},
            self.wgpu_item => {},
            self.wgpu_option_group => {},
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.menu_bar,
            self.widgets_item,
            self.combo_control_item,
            self.push_item,
            self.pop_item,
            self.show_item,
            self.show_password_item,
            self.file_item,
            self.open_file_item,
            self.export_item,
            self.block_quit_item,
            self.preferences_item,
            self.quit_item,
            self.wgpu_item,
            self.wgpu_option_group
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ExampleMenuBarMessage::Push => {
                sender.output(ExampleMenuBarEvent::Push);
                Ok(false)
            }
            ExampleMenuBarMessage::Pop => {
                sender.output(ExampleMenuBarEvent::Pop);
                Ok(false)
            }
            ExampleMenuBarMessage::Show => {
                sender.output(ExampleMenuBarEvent::Show);
                Ok(false)
            }
            ExampleMenuBarMessage::SetShowPassword(v) => {
                self.show_password_item.set_checked(v)?;
                Ok(false)
            }
            ExampleMenuBarMessage::SetWgpuOption(selection) => {
                if let Some(index) = selection {
                    self.wgpu_option_group.set_selection(index)?;
                }
                Ok(false)
            }
            ExampleMenuBarMessage::OpenFile => {
                sender.output(ExampleMenuBarEvent::OpenFile);
                Ok(false)
            }
            ExampleMenuBarMessage::Export => {
                sender.output(ExampleMenuBarEvent::Export);
                Ok(false)
            }
            ExampleMenuBarMessage::Preferences => {
                sender.output(ExampleMenuBarEvent::Preferences);
                Ok(false)
            }
            ExampleMenuBarMessage::BlockQuit(v) => {
                sender.output(ExampleMenuBarEvent::BlockQuit(v));
                Ok(false)
            }
            ExampleMenuBarMessage::WgpuOption(v) => {
                sender.output(ExampleMenuBarEvent::WgpuOption(v == Some(0)));
                Ok(false)
            }
        }
    }
}

impl ExampleMenuBar {
    pub fn show_password_prop(&mut self) -> Result<Prop<'_, bool>> {
        Ok(self.show_password_item.checked_prop()?)
    }

    pub fn wgpu_option_prop(&mut self) -> Result<Prop<'_, Option<usize>>> {
        Ok(self.wgpu_option_group.selection_prop()?)
    }
}
