use inherit_methods_macro::inherit_methods;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{Result, Widget, not_impl};

#[derive(Debug)]
pub struct Dialog {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Dialog {
    pub fn new(
        _owner: Option<BorrowedWindow<'_>>,
        _modal: bool,
        _resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        not_impl()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn client_size(&self) -> Result<Size> {
        not_impl()
    }

    pub fn scale_factor(&self) -> Result<f64> {
        not_impl()
    }

    pub fn text(&self) -> Result<String>;

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_default_button(&mut self, _button: Option<BorrowedWidget<'_>>) -> Result<()> {
        not_impl()
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        not_impl()
    }

    pub async fn wait_size(&self) {
        not_impl()
    }

    pub async fn wait_move(&self) {
        not_impl()
    }

    pub async fn wait_close(&self) {
        not_impl()
    }

    pub async fn wait_accept(&self) {
        not_impl()
    }

    pub async fn wait_cancel(&self) {
        not_impl()
    }

    pub async fn wait_theme_changed(&self) {
        not_impl()
    }

    pub async fn wait_scale_factor_changed(&self) {
        not_impl()
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        not_impl()
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        not_impl()
    }
}
