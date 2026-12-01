use windows::Win32::Foundation::E_NOTIMPL;
use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{PopoverEdge, Rect, Size};
use winui3::Microsoft::UI::Xaml::Controls as MUXC;

use crate::Result;

/// WinUI popover placeholder.
///
/// `winio-winui3` 0.7.0-alpha.8 does not currently bind
/// `Microsoft.UI.Xaml.Controls.Flyout`, `FlyoutShowOptions`,
/// `FlyoutPlacementMode`, or `Microsoft.UI.Xaml.Controls.Primitives.Popup`.
#[derive(Debug)]
pub struct Popover {
    canvas: MUXC::Canvas,
}

impl Popover {
    pub fn new(_owner: impl AsWindow) -> Result<Self> {
        let canvas = MUXC::Canvas::new()?;
        Ok(Self { canvas })
    }

    pub fn show_anchored(
        &mut self,
        _anchor: impl AsWidget,
        _anchor_rect: Rect,
        _preferred_edge: PopoverEdge,
        _content_size: Size,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    pub fn hide(&mut self) -> Result<()> {
        Ok(())
    }

    pub fn is_shown(&self) -> Result<bool> {
        Ok(false)
    }

    pub fn content_size(&self) -> Result<Size> {
        Ok(Size::zero())
    }

    pub async fn wait_dismissed(&self) {
        std::future::pending().await
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::winui(&self.canvas)
    }
}
