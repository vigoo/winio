use std::{cell::Cell, rc::Rc};

use gtk4::{glib::object::Cast, prelude::*};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{GlobalRuntime, Result, Widget};

#[derive(Debug)]
pub struct ScrollView {
    swindow: gtk4::ScrolledWindow,
    fixed: gtk4::Fixed,
    handle: Widget,
    on_scroll: Rc<Callback<()>>,
    programmatic: Rc<Cell<bool>>,
}

#[inherit_methods(from = "self.handle")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let fixed = gtk4::Fixed::new();
        let swindow = gtk4::ScrolledWindow::new();
        let handle = Widget::new(parent, unsafe { swindow.clone().unsafe_cast() })?;
        swindow.set_child(Some(&fixed));
        swindow.set_hscrollbar_policy(gtk4::PolicyType::Automatic);
        swindow.set_vscrollbar_policy(gtk4::PolicyType::Automatic);

        let on_scroll = Rc::new(Callback::new());
        let programmatic = Rc::new(Cell::new(false));
        swindow.hadjustment().connect_value_changed({
            let on_scroll = on_scroll.clone();
            let programmatic = programmatic.clone();
            move |_| {
                if !programmatic.get() {
                    on_scroll.signal::<GlobalRuntime>(());
                }
            }
        });
        swindow.vadjustment().connect_value_changed({
            let on_scroll = on_scroll.clone();
            let programmatic = programmatic.clone();
            move |_| {
                if !programmatic.get() {
                    on_scroll.signal::<GlobalRuntime>(());
                }
            }
        });

        Ok(Self {
            swindow,
            fixed,
            handle,
            on_scroll,
            programmatic,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        let prev = self.programmatic.replace(true);
        let res = (|| {
            self.handle.set_size(s)?;
            self.swindow.set_max_content_height(s.height as _);
            self.swindow.set_max_content_width(s.width as _);
            Ok(())
        })();
        self.programmatic.set(prev);
        res
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        Ok(Measurement::default())
    }

    pub fn hscroll(&self) -> Result<bool> {
        Ok(self.swindow.hscrollbar_policy() == gtk4::PolicyType::Automatic)
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        self.swindow.set_hscrollbar_policy(if v {
            gtk4::PolicyType::Automatic
        } else {
            gtk4::PolicyType::External
        });
        Ok(())
    }

    pub fn vscroll(&self) -> Result<bool> {
        Ok(self.swindow.vscrollbar_policy() == gtk4::PolicyType::Automatic)
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        self.swindow.set_vscrollbar_policy(if v {
            gtk4::PolicyType::Automatic
        } else {
            gtk4::PolicyType::External
        });
        Ok(())
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        Ok(Point::new(
            self.swindow.hadjustment().value(),
            self.swindow.vadjustment().value(),
        ))
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        let hadj = self.swindow.hadjustment();
        let vadj = self.swindow.vadjustment();
        let max_x = (hadj.upper() - hadj.page_size()).max(hadj.lower());
        let max_y = (vadj.upper() - vadj.page_size()).max(vadj.lower());
        let x = if pos.x.is_finite() {
            pos.x.clamp(hadj.lower(), max_x)
        } else {
            hadj.lower()
        };
        let y = if pos.y.is_finite() {
            pos.y.clamp(vadj.lower(), max_y)
        } else {
            vadj.lower()
        };
        self.programmatic.set(true);
        hadj.set_value(x);
        vadj.set_value(y);
        self.programmatic.set(false);
        Ok(())
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let hadj = self.swindow.hadjustment();
        let vadj = self.swindow.vadjustment();
        let mut vw = hadj.page_size();
        let mut vh = vadj.page_size();
        if vw <= 0.0 || vh <= 0.0 {
            let s = self.size()?;
            if vw <= 0.0 {
                vw = s.width;
            }
            if vh <= 0.0 {
                vh = s.height;
            }
        }
        let target = compute_scroll_to_rect(self.scroll_pos()?, Size::new(vw, vh), rect);
        self.set_scroll_pos(target)
    }

    pub async fn wait_scroll(&self) {
        self.on_scroll.wait().await
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

winio_handle::impl_as_widget!(ScrollView, handle);

impl AsContainer for ScrollView {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.fixed)
    }
}
