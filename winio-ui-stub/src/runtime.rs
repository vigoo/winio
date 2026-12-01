use std::future::Future;

use compio::runtime::Runtime;

use crate::{Result, registry};

/// Headless application backed by a real `compio` single-threaded runtime.
pub struct App {
    runtime: Runtime,
    app_id: String,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("app_id", &self.app_id)
            .finish_non_exhaustive()
    }
}

impl App {
    /// Create a new headless application runtime.
    pub fn new() -> Result<Self> {
        let runtime = Runtime::new()?;
        Ok(Self {
            runtime,
            app_id: String::new(),
        })
    }

    #[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))]
    pub fn set_app_id(&mut self, app_id: &str) -> Result<()> {
        self.app_id = app_id.to_string();
        Ok(())
    }

    /// Block on `future` using the underlying `compio` runtime.
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }
}

/// Wait for an application-level quit request.
pub async fn wait_quit_requested() {
    let sig = registry::with_registry(|r| r.quit_requested.clone());
    sig.wait().await
}

/// Record the application's reply (`true` = allow quit, `false` = veto quit).
pub fn reply_quit(allow: bool) {
    registry::with_registry_mut(|r| {
        r.quit_replies.push(allow);
    });
}

/// Trigger an application-level quit request.
pub fn request_quit() {
    let sig = registry::with_registry(|r| r.quit_requested.clone());
    sig.push(());
}
