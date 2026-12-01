use std::future::Future;

use super::{Result, not_impl};

pub struct App;

impl App {
    pub fn new() -> Result<Self> {
        not_impl()
    }

    #[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))]
    pub fn set_app_id(&mut self, _app_id: &str) -> Result<()> {
        not_impl()
    }

    pub fn block_on<F: Future>(&self, _future: F) -> F::Output {
        not_impl()
    }
}

pub async fn wait_quit_requested() {
    not_impl()
}

pub fn reply_quit(_allow: bool) {
    not_impl()
}

pub fn request_quit() {
    not_impl()
}
