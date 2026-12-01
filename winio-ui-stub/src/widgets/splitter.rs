use winio_handle::{AsContainer, AsWidget, BorrowedContainer, BorrowedWidget};
use winio_primitive::{Measurement, Orient, Point, Size};

use crate::{Result, not_impl};

#[derive(Debug)]
pub struct Splitter;

impl Splitter {
    pub fn new(_parent: impl AsContainer, _orient: Orient) -> Result<Self> {
        not_impl()
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        not_impl()
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        not_impl()
    }

    pub fn orient(&self) -> Result<Orient> {
        not_impl()
    }

    pub fn first_size(&self) -> Result<Size> {
        not_impl()
    }

    pub fn second_size(&self) -> Result<Size> {
        not_impl()
    }

    pub fn split_pos(&self) -> Result<f64> {
        not_impl()
    }

    pub fn set_split_pos(&mut self, _pos: f64) -> Result<()> {
        not_impl()
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        not_impl()
    }

    pub fn set_min_sizes(&mut self, _min_first: f64, _min_second: f64) -> Result<()> {
        not_impl()
    }

    pub fn is_visible(&self) -> Result<bool> {
        not_impl()
    }

    pub fn set_visible(&mut self, _v: bool) -> Result<()> {
        not_impl()
    }

    pub fn is_enabled(&self) -> Result<bool> {
        not_impl()
    }

    pub fn set_enabled(&mut self, _v: bool) -> Result<()> {
        not_impl()
    }

    pub fn loc(&self) -> Result<Point> {
        not_impl()
    }

    pub fn set_loc(&mut self, _p: Point) -> Result<()> {
        not_impl()
    }

    pub fn size(&self) -> Result<Size> {
        not_impl()
    }

    pub fn set_size(&mut self, _s: Size) -> Result<()> {
        not_impl()
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        not_impl()
    }

    pub async fn wait_moved(&self) {
        not_impl()
    }
}

impl AsWidget for Splitter {
    fn as_widget(&self) -> BorrowedWidget<'_> {
        not_impl()
    }
}
