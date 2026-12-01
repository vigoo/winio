use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{PopoverEdge, Rect, Size};

use crate::{Result, not_impl};

#[derive(Debug)]
pub struct Popover;

impl Popover {
    pub fn new(_owner: impl AsWindow) -> Result<Self> {
        not_impl()
    }

    pub fn show_anchored(
        &mut self,
        _anchor: impl AsWidget,
        _anchor_rect: Rect,
        _preferred_edge: PopoverEdge,
        _content_size: Size,
    ) -> Result<()> {
        not_impl()
    }

    pub fn hide(&mut self) -> Result<()> {
        not_impl()
    }

    pub fn is_shown(&self) -> Result<bool> {
        not_impl()
    }

    pub fn content_size(&self) -> Result<Size> {
        not_impl()
    }

    pub async fn wait_dismissed(&self) {
        not_impl()
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        not_impl()
    }
}
