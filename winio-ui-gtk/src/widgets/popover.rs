use std::{cell::Cell, rc::Rc};

use gtk4::{gdk, glib, graphene, prelude::*};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{Point, PopoverEdge, Rect, Size};

use crate::{GlobalRuntime, Result};

#[derive(Debug)]
pub struct Popover {
    popover: gtk4::Popover,
    fixed: gtk4::Fixed,
    on_dismiss: Rc<Callback<()>>,
    shown: Rc<Cell<bool>>,
    show_gen: Rc<Cell<u64>>,
    content_size: Cell<Size>,
}

impl Popover {
    pub fn new(_owner: impl AsWindow) -> Result<Self> {
        let popover = gtk4::Popover::new();
        popover.set_autohide(true);
        popover.set_has_arrow(true);

        let fixed = gtk4::Fixed::new();
        popover.set_child(Some(&fixed));

        let on_dismiss = Rc::new(Callback::new());
        let shown = Rc::new(Cell::new(false));
        let show_gen = Rc::new(Cell::new(0u64));
        popover.connect_closed({
            let on_dismiss = on_dismiss.clone();
            let shown = shown.clone();
            let show_gen = show_gen.clone();
            move |_| {
                if shown.replace(false) {
                    let generation = show_gen.get();
                    let on_dismiss = on_dismiss.clone();
                    let shown = shown.clone();
                    let show_gen = show_gen.clone();
                    glib::idle_add_local_once(move || {
                        if show_gen.get() == generation && !shown.get() {
                            on_dismiss.signal::<GlobalRuntime>(());
                        }
                    });
                }
            }
        });

        Ok(Self {
            popover,
            fixed,
            on_dismiss,
            shown,
            show_gen,
            content_size: Cell::new(Size::zero()),
        })
    }

    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        let target = anchor.as_widget().to_gtk();
        let window = target
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
            .or_else(|| target.downcast_ref::<gtk4::Window>().cloned());

        // Parent to the window's content container and map `anchor_rect` via
        // `compute_point` so leaf widgets like `GtkDrawingArea` allocate the
        // popover reliably.
        let (parent, mapped_origin) = if let Some(parent) = window.as_ref().and_then(|w| w.child())
        {
            let pt = graphene::Point::new(anchor_rect.origin.x as f32, anchor_rect.origin.y as f32);
            let mapped = target
                .compute_point(&parent, &pt)
                .map(|p| Point::new(f64::from(p.x()), f64::from(p.y())))
                .unwrap_or(anchor_rect.origin);
            (parent, mapped)
        } else {
            (target.clone(), anchor_rect.origin)
        };

        self.show_gen.set(self.show_gen.get().wrapping_add(1));

        if self.popover.parent().as_ref() != Some(&parent) {
            if self.popover.parent().is_some() {
                self.shown.set(false);
                self.popover.popdown();
                self.popover.unparent();
            }
            self.popover.set_parent(&parent);
        }

        let pos = match preferred_edge {
            PopoverEdge::Top => gtk4::PositionType::Top,
            PopoverEdge::Bottom => gtk4::PositionType::Bottom,
            PopoverEdge::Left => gtk4::PositionType::Left,
            PopoverEdge::Right => gtk4::PositionType::Right,
        };
        self.popover.set_position(pos);

        let w = content_size.width.round().max(1.0) as i32;
        let h = content_size.height.round().max(1.0) as i32;
        self.fixed.set_size_request(w, h);
        self.content_size.set(content_size);

        let rect = gdk::Rectangle::new(
            mapped_origin.x.round() as i32,
            mapped_origin.y.round() as i32,
            anchor_rect.size.width.round().max(1.0) as i32,
            anchor_rect.size.height.round().max(1.0) as i32,
        );
        self.popover.set_pointing_to(Some(&rect));
        self.shown.set(true);
        self.popover.popup();
        Ok(())
    }

    pub fn hide(&mut self) -> Result<()> {
        if self.shown.get() {
            self.popover.popdown();
        }
        Ok(())
    }

    pub fn is_shown(&self) -> Result<bool> {
        Ok(self.shown.get() && self.popover.is_visible())
    }

    pub fn content_size(&self) -> Result<Size> {
        Ok(self.content_size.get())
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await
    }
}

impl Drop for Popover {
    fn drop(&mut self) {
        self.show_gen.set(self.show_gen.get().wrapping_add(1));
        self.shown.set(false);
        self.popover.popdown();
        if self.popover.parent().is_some() {
            self.popover.unparent();
        }
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.fixed)
    }
}
