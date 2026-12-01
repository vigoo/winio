use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Orient, Point, Size, TickPosition};

use crate::{
    Result, Widget,
    registry::{RangeState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Slider {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Slider {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Slider,
            Some(parent_id),
            true,
            WidgetExtra::Range(RangeState::default()),
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn tick_pos(&self) -> Result<TickPosition> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.tick_pos)
    }

    pub fn set_tick_pos(&mut self, v: TickPosition) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.tick_pos = v;
        Ok(())
    }

    pub fn orient(&self) -> Result<Orient> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.orient)
    }

    pub fn set_orient(&mut self, v: Orient) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.orient = v;
        Ok(())
    }

    pub fn minimum(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.minimum)
    }

    pub fn set_minimum(&mut self, v: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.minimum = v;
        if r.maximum < v {
            r.maximum = v;
        }
        r.pos = r.pos.clamp(r.minimum, r.maximum);
        Ok(())
    }

    pub fn maximum(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.maximum)
    }

    pub fn set_maximum(&mut self, v: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.maximum = v;
        if r.minimum > v {
            r.minimum = v;
        }
        r.pos = r.pos.clamp(r.minimum, r.maximum);
        Ok(())
    }

    pub fn freq(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.freq)
    }

    pub fn set_freq(&mut self, v: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.freq = v;
        Ok(())
    }

    pub fn pos(&self) -> Result<usize> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Range(r) = &rec.extra else {
            unreachable!();
        };
        Ok(r.pos)
    }

    pub fn set_pos(&mut self, pos: usize) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Range(r) = &mut rec.extra else {
            unreachable!();
        };
        r.pos = pos.clamp(r.minimum, r.maximum);
        Ok(())
    }

    pub async fn wait_change(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Range(r) = &rec.extra else {
                unreachable!();
            };
            r.on_change.clone()
        };
        sig.wait().await
    }
}

winio_handle::impl_as_widget!(Slider, handle);
