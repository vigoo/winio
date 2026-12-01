use std::{cell::RefCell, rc::Rc};

use gtk4::{gdk, gio, glib, graphene, prelude::*};
use winio_callback::Callback;
use winio_handle::{AsMenuContainer, AsWidget, AsWindow, BorrowedMenuContainer};
use winio_primitive::Point;

use crate::{
    GlobalRuntime, Result,
    menu::{register_actions, register_menu_popover},
};

#[derive(Debug)]
pub struct PopupMenu {
    menu: gio::Menu,
    popover: RefCell<Option<gtk4::PopoverMenu>>,
    on_dismiss: Rc<Callback<()>>,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            menu: gio::Menu::new(),
            popover: RefCell::new(None),
            on_dismiss: Rc::new(Callback::new()),
        })
    }

    fn show_on(&self, target: &gtk4::Widget, pos: Point) -> Result<()> {
        let window = target
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
            .or_else(|| target.downcast_ref::<gtk4::Window>().cloned());
        if let Some(window) = &window {
            register_actions(window);
        }

        if let Some(old) = self.popover.borrow_mut().take() {
            old.popdown();
            if old.parent().is_some() {
                old.unparent();
            }
        }

        // Parent the popover to the window's content container (when available)
        // and map `pos` into its coordinate space so leaf widgets like
        // `GtkDrawingArea` don't fail to allocate a child `GtkPopover`.
        let (anchor, mapped_pos) = if let Some(anchor) = window.as_ref().and_then(|w| w.child()) {
            let pt = graphene::Point::new(pos.x as f32, pos.y as f32);
            let mapped = target
                .compute_point(&anchor, &pt)
                .map(|p| Point::new(f64::from(p.x()), f64::from(p.y())))
                .unwrap_or(pos);
            (anchor, mapped)
        } else {
            (target.clone(), pos)
        };

        let popover = gtk4::PopoverMenu::from_model(Some(&self.menu));
        popover.set_parent(&anchor);
        popover.set_has_arrow(false);
        popover.set_halign(gtk4::Align::Start);
        let rect = gdk::Rectangle::new(
            mapped_pos.x.round() as i32,
            mapped_pos.y.round() as i32,
            1,
            1,
        );
        popover.set_pointing_to(Some(&rect));
        register_menu_popover(&popover);

        let on_dismiss = self.on_dismiss.clone();
        let weak = glib::WeakRef::new();
        weak.set(Some(&popover));
        popover.connect_closed(move |_| {
            let on_dismiss = on_dismiss.clone();
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(p) = weak.upgrade()
                    && p.parent().is_some()
                {
                    p.unparent();
                }
                on_dismiss.signal::<GlobalRuntime>(());
            });
        });

        popover.popup();
        *self.popover.borrow_mut() = Some(popover);
        Ok(())
    }

    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        let win = window.as_window().to_gtk();
        // Anchor to the client `ScrolledWindow` below any `MenuBar` / `ToolBar`.
        let client = win.child().map(|child| {
            let mut cur = child.first_child();
            while let Some(c) = cur {
                if c.is::<gtk4::ScrolledWindow>() {
                    return c;
                }
                cur = c.next_sibling();
            }
            child
        });
        let target: gtk4::Widget = client.unwrap_or_else(|| win.clone().upcast());
        self.show_on(&target, pos)
    }

    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        let target = widget.as_widget().to_gtk();
        self.show_on(target, pos)
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        if let Some(popover) = self.popover.borrow_mut().take() {
            popover.popdown();
            if popover.parent().is_some() {
                popover.unparent();
            }
        }
    }
}

impl AsMenuContainer for PopupMenu {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        BorrowedMenuContainer::gtk(&self.menu)
    }
}
