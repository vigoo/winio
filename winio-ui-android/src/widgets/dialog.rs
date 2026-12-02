use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{Error, Result};

#[derive(Debug)]
pub struct Dialog(());

impl Dialog {
    pub fn new(
        _owner: Option<BorrowedWindow<'_>>,
        _modal: bool,
        _resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        Err(Error::NotSupported)
    }

    pub fn is_visible(&self) -> Result<bool> {
        Err(Error::NotSupported)
    }

    pub fn set_visible(&mut self, _v: bool) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn loc(&self) -> Result<Point> {
        Err(Error::NotSupported)
    }

    pub fn set_loc(&mut self, _p: Point) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn size(&self) -> Result<Size> {
        Err(Error::NotSupported)
    }

    pub fn set_size(&mut self, _s: Size) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn client_size(&self) -> Result<Size> {
        Err(Error::NotSupported)
    }

    pub fn scale_factor(&self) -> Result<f64> {
        Err(Error::NotSupported)
    }

    pub fn text(&self) -> Result<String> {
        Err(Error::NotSupported)
    }

    pub fn set_text(&mut self, _s: impl AsRef<str>) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn grab_png(&mut self, _path: &std::path::Path) -> Result<bool> {
        Err(Error::NotSupported)
    }

    pub fn set_default_button(&mut self, _button: Option<BorrowedWidget<'_>>) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub async fn wait_size(&self) {
        std::future::pending().await
    }

    pub async fn wait_move(&self) {
        std::future::pending().await
    }

    pub async fn wait_close(&self) {
        std::future::pending().await
    }

    pub async fn wait_accept(&self) {
        std::future::pending().await
    }

    pub async fn wait_cancel(&self) {
        std::future::pending().await
    }

    pub async fn wait_theme_changed(&self) {
        std::future::pending().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        std::future::pending().await
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        unreachable!("Dialog cannot be constructed on Android")
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        unreachable!("Dialog cannot be constructed on Android")
    }
}

pub fn app_grab_active_dialog_png(_path: &std::path::Path) -> Result<bool> {
    Ok(false)
}
