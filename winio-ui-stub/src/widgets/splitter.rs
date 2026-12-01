use winio_handle::{AsContainer, AsWidget, BorrowedContainer, BorrowedWidget};
use winio_primitive::{Measurement, Orient, Point, Size};

use crate::{
    Result, Widget,
    registry::{SplitterState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Splitter {
    handle: Widget,
    first: Widget,
    second: Widget,
}

impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Splitter,
            Some(parent_id),
            true,
            WidgetExtra::None,
        );
        let first = Widget::new(
            WidgetKind::SplitterPane,
            Some(handle.id),
            true,
            WidgetExtra::None,
        );
        let second = Widget::new(
            WidgetKind::SplitterPane,
            Some(handle.id),
            true,
            WidgetExtra::None,
        );
        handle.record.borrow_mut().extra =
            WidgetExtra::Splitter(SplitterState::new(orient, first.id, second.id));
        Ok(Self {
            handle,
            first,
            second,
        })
    }

    fn sync_panes(&self) {
        let (orient, total, first_sz, second_sz) = {
            let mut rec = self.handle.record.borrow_mut();
            let total = rec.size;
            let WidgetExtra::Splitter(s) = &mut rec.extra else {
                unreachable!();
            };
            let axis = match s.orient {
                Orient::Horizontal => total.width,
                Orient::Vertical => total.height,
            };
            if axis > 0.0 {
                s.split_pos = s.clamp_pos(axis, s.split_pos);
            }
            let (first_sz, second_sz) = s.pane_sizes(total);
            (s.orient, total, first_sz, second_sz)
        };
        let _ = total;
        {
            let mut f = self.first.record.borrow_mut();
            f.loc = Point::zero();
            f.size = first_sz;
        }
        {
            let mut sec = self.second.record.borrow_mut();
            sec.loc = match orient {
                Orient::Horizontal => {
                    Point::new(first_sz.width + SplitterState::DIVIDER_THICKNESS, 0.0)
                }
                Orient::Vertical => {
                    Point::new(0.0, first_sz.height + SplitterState::DIVIDER_THICKNESS)
                }
            };
            sec.size = second_sz;
        }
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        self.first.as_container()
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        self.second.as_container()
    }

    pub fn orient(&self) -> Result<Orient> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Splitter(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Splitter(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.pane_sizes(rec.size).0)
    }

    pub fn second_size(&self) -> Result<Size> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Splitter(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.pane_sizes(rec.size).1)
    }

    pub fn split_pos(&self) -> Result<f64> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Splitter(s) = &rec.extra else {
            unreachable!();
        };
        Ok(s.split_pos)
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        if !pos.is_finite() {
            return Ok(());
        }
        {
            let mut rec = self.handle.record.borrow_mut();
            let total = rec.size;
            let WidgetExtra::Splitter(s) = &mut rec.extra else {
                unreachable!();
            };
            let axis = match s.orient {
                Orient::Horizontal => total.width,
                Orient::Vertical => total.height,
            };
            s.split_pos = if axis > 0.0 {
                s.clamp_pos(axis, pos)
            } else {
                pos.max(s.min_first).max(0.0)
            };
        }
        self.sync_panes();
        Ok(())
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Splitter(s) = &rec.extra else {
            unreachable!();
        };
        Ok((s.min_first, s.min_second))
    }

    pub fn set_min_sizes(&mut self, min_first: f64, min_second: f64) -> Result<()> {
        {
            let mut rec = self.handle.record.borrow_mut();
            let WidgetExtra::Splitter(s) = &mut rec.extra else {
                unreachable!();
            };
            s.min_first = if min_first.is_finite() {
                min_first.max(0.0)
            } else {
                0.0
            };
            s.min_second = if min_second.is_finite() {
                min_second.max(0.0)
            } else {
                0.0
            };
        }
        self.sync_panes();
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool> {
        self.handle.is_visible()
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.handle.set_visible(v)
    }

    pub fn is_enabled(&self) -> Result<bool> {
        self.handle.is_enabled()
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.handle.set_enabled(v)
    }

    pub fn loc(&self) -> Result<Point> {
        self.handle.loc()
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.handle.set_loc(p)
    }

    pub fn size(&self) -> Result<Size> {
        self.handle.size()
    }

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.handle.set_size(s)?;
        self.sync_panes();
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        self.handle.measure()
    }

    pub async fn wait_moved(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Splitter(s) = &rec.extra else {
                unreachable!();
            };
            s.on_moved.clone()
        };
        sig.wait().await
    }
}

impl AsWidget for Splitter {
    fn as_widget(&self) -> BorrowedWidget<'_> {
        self.handle.as_widget()
    }
}
