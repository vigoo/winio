use winio_handle::{AsContainer, AsWidget, BorrowedContainer, BorrowedWidget};
use winio_primitive::{Measurement, Orient, Point, Size};

use crate::{Error, Result};

#[derive(Debug)]
pub struct Splitter(());

impl Splitter {
    pub fn new(_parent: impl AsContainer, _orient: Orient) -> Result<Self> {
        Err(Error::NotSupported)
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        unreachable!("Splitter cannot be constructed on Android")
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        unreachable!("Splitter cannot be constructed on Android")
    }

    pub fn orient(&self) -> Result<Orient> {
        Err(Error::NotSupported)
    }

    pub fn first_size(&self) -> Result<Size> {
        Err(Error::NotSupported)
    }

    pub fn second_size(&self) -> Result<Size> {
        Err(Error::NotSupported)
    }

    pub fn split_pos(&self) -> Result<f64> {
        Err(Error::NotSupported)
    }

    pub fn set_split_pos(&mut self, _pos: f64) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        Err(Error::NotSupported)
    }

    pub fn set_min_sizes(&mut self, _min_first: f64, _min_second: f64) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn is_visible(&self) -> Result<bool> {
        Err(Error::NotSupported)
    }

    pub fn set_visible(&mut self, _v: bool) -> Result<()> {
        Err(Error::NotSupported)
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Err(Error::NotSupported)
    }

    pub fn set_enabled(&mut self, _v: bool) -> Result<()> {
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

    pub fn measure(&mut self) -> Result<Measurement> {
        Err(Error::NotSupported)
    }

    pub async fn wait_moved(&self) {
        std::future::pending().await
    }
}

impl AsWidget for Splitter {
    fn as_widget(&self) -> BorrowedWidget<'_> {
        unreachable!("Splitter cannot be constructed on Android")
    }
}
