use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{
    Result, Widget,
    registry::{self, ScrollViewState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct ScrollView {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::ScrollView,
            Some(parent_id),
            true,
            WidgetExtra::ScrollView(ScrollViewState::default()),
        );
        Ok(Self { handle })
    }

    fn reclamp_current(&mut self) {
        let current = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::ScrollView(s) = &rec.extra else {
                unreachable!();
            };
            s.scroll_pos
        };
        let clamped = registry::clamp_scroll_pos(&self.handle.record, current);
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ScrollView(s) = &mut rec.extra else {
            unreachable!();
        };
        s.scroll_pos = clamped;
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.handle.set_size(v)?;
        self.reclamp_current();
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        self.handle.measure()
    }

    pub fn hscroll(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ScrollView(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.hscroll)
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        {
            let mut rec = self.handle.record.borrow_mut();
            let WidgetExtra::ScrollView(s) = &mut rec.extra else {
                unreachable!();
            };
            s.hscroll = v;
        }
        self.reclamp_current();
        Ok(())
    }

    pub fn vscroll(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ScrollView(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.vscroll)
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        {
            let mut rec = self.handle.record.borrow_mut();
            let WidgetExtra::ScrollView(s) = &mut rec.extra else {
                unreachable!();
            };
            s.vscroll = v;
        }
        self.reclamp_current();
        Ok(())
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::ScrollView(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.scroll_pos)
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        let clamped = registry::clamp_scroll_pos(&self.handle.record, pos);
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::ScrollView(s) = &mut rec.extra else {
            unreachable!();
        };
        s.scroll_pos = clamped;
        Ok(())
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let viewport = self.handle.record.borrow().size;
        let current = self.scroll_pos()?;
        let next = compute_scroll_to_rect(current, viewport, rect);
        self.set_scroll_pos(next)
    }

    pub async fn wait_scroll(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::ScrollView(s) = &rec.extra else {
                unreachable!();
            };
            s.on_scroll.clone()
        };
        sig.wait().await
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

winio_handle::impl_as_widget!(ScrollView, handle);
winio_handle::impl_as_container!(ScrollView, handle);
