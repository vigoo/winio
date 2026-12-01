use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{PopoverEdge, Rect, Size};

use crate::{Error, Result};

#[derive(Debug)]
pub struct Popover(());

impl Popover {
    pub fn new(_owner: impl AsWindow) -> Result<Self> {
        Err(Error::NotSupported)
    }

    pub fn show_anchored(
        &mut self,
        _anchor: impl AsWidget,
        _anchor_rect: Rect,
        _preferred_edge: PopoverEdge,
        _content_size: Size,
    ) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn hide(&mut self) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn is_shown(&self) -> Result<bool> {
        Err(Error::NotSupported)
    }

    pub fn content_size(&self) -> Result<Size> {
        Err(Error::NotSupported)
    }

    pub async fn wait_dismissed(&self) {
        std::future::pending().await
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        unreachable!("Popover cannot be constructed on Android")
    }
}
