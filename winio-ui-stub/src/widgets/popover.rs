use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{PopoverEdge, Rect, Size};

use crate::{
    Result, Widget,
    registry::{PopoverState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Popover {
    handle: Widget,
}

impl Popover {
    pub fn new(owner: impl AsWindow) -> Result<Self> {
        let owner_id = owner.as_window().as_stub();
        let handle = Widget::new(
            WidgetKind::Popover,
            None,
            false,
            WidgetExtra::Popover(PopoverState::new(owner_id)),
        );
        Ok(Self { handle })
    }

    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        let anchor_id = anchor.as_widget().as_stub();
        let mut rec = self.handle.record.borrow_mut();
        rec.visible = true;
        rec.size = content_size;
        let WidgetExtra::Popover(p) = &mut rec.extra else {
            unreachable!();
        };
        p.anchor = Some(anchor_id);
        p.anchor_rect = anchor_rect;
        p.preferred_edge = preferred_edge;
        p.content_size = content_size;
        p.shown = true;
        Ok(())
    }

    pub fn hide(&mut self) -> Result<()> {
        let sig = {
            let mut rec = self.handle.record.borrow_mut();
            rec.visible = false;
            let WidgetExtra::Popover(p) = &mut rec.extra else {
                unreachable!();
            };
            let was_shown = std::mem::replace(&mut p.shown, false);
            was_shown.then(|| p.on_dismissed.clone())
        };
        if let Some(sig) = sig {
            sig.push(());
        }
        Ok(())
    }

    pub fn is_shown(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Popover(p) = &rec.extra else {
            unreachable!();
        };
        Ok(p.shown)
    }

    pub fn content_size(&self) -> Result<Size> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Popover(p) = &rec.extra else {
            unreachable!();
        };
        Ok(p.content_size)
    }

    pub async fn wait_dismissed(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Popover(p) = &rec.extra else {
                unreachable!();
            };
            p.on_dismissed.clone()
        };
        sig.wait().await
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        self.handle.as_container()
    }
}
