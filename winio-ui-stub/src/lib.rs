//! Interactive headless stub backend for `winio`.
//!
//! Provides a real `compio` async runtime, stateful in-memory
//! widget/menu/dialog records, and [`test_driver`] helpers for deterministic,
//! zero-display-server UI integration testing.

use std::fmt;

/// Error type for the headless stub backend.
#[derive(Debug)]
pub enum Error {
    /// An I/O error returned by the underlying `compio` runtime.
    Io(std::io::Error),
    /// An invalid or stale stub widget/node handle was accessed.
    InvalidHandle,
    /// The requested operation is not supported by the headless stub backend.
    NotSupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "stub I/O error: {e}"),
            Self::InvalidHandle => f.write_str("invalid or stale stub handle"),
            Self::NotSupported => f.write_str("operation not supported by stub backend"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// Result type for the headless stub backend.
pub type Result<T> = std::result::Result<T, Error>;

/// Returns `true` if `err` indicates a lost graphics render target.
#[inline]
pub fn is_device_lost(_err: &Error) -> bool {
    false
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

pub(crate) mod registry;

pub mod test_driver;

mod runtime;
pub use runtime::*;

mod widgets;
pub use widgets::*;

pub fn app_grab_active_dialog_png(_path: &std::path::Path) -> Result<bool> {
    Ok(false)
}

mod dialogs;
pub use dialogs::*;

mod platform;
pub use platform::*;

mod menu;
pub use menu::*;

mod tool_bar;
pub use tool_bar::*;

#[cfg(feature = "compio-compat")]
mod compat;
#[cfg(feature = "compio-compat")]
pub use compat::*;
