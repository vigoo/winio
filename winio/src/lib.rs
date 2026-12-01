//! A single-threaded asynchronous GUI runtime, based on [`compio`] and ELM
//! design.

#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

#[cfg(feature = "accessibility")]
#[doc(inline)]
pub use accesskit;
#[doc(inline)]
pub use winio_elm as elm;
#[doc(inline)]
pub use winio_handle as handle;
#[doc(inline)]
pub use winio_layout as layout;
#[doc(inline)]
pub use winio_primitive as primitive;
#[cfg(not(target_os = "android"))]
use winio_ui_stub as _;

cfg_if::cfg_if! {
    if #[cfg(windows)] {
        #[cfg(all(feature = "win32", feature = "winui"))]
        compile_error!("You must choose only one of these features: [\"win32\", \"winui\"]");
        #[cfg(all(feature = "stub", any(feature = "win32", feature = "winui")))]
        compile_error!("Cannot enable `stub` alongside `win32` or `winui`; use `--no-default-features --features stub`.");

        cfg_if::cfg_if! {
            if #[cfg(feature = "winui")] {
                use winio_ui_winui as sys;
            } else if #[cfg(feature = "win32")] {
                use winio_ui_win32 as sys;
            } else {
                use winio_ui_stub as sys;
            }
        }
    } else if #[cfg(target_os = "macos")] {
        #[cfg(all(feature = "stub", feature = "app-kit"))]
        compile_error!("Cannot enable `stub` alongside `app-kit`; use `--no-default-features --features stub`.");

        cfg_if::cfg_if! {
            if #[cfg(feature = "app-kit")] {
                use winio_ui_app_kit as sys;
            } else {
                use winio_ui_stub as sys;
            }
        }
    } else if #[cfg(target_os = "android")] {
        #[cfg(feature = "stub")]
        compile_error!("Cannot enable `stub` on Android; Android always uses `winio-ui-android`.");

        use winio_ui_android as sys;
    } else if #[cfg(target_os = "ios")] {
        #[cfg(all(feature = "stub", feature = "ui-kit"))]
        compile_error!("Cannot enable `stub` alongside `ui-kit`; use `--no-default-features --features stub`.");

        cfg_if::cfg_if! {
            if #[cfg(feature = "ui-kit")] {
                use winio_ui_ui_kit as sys;
            } else {
                use winio_ui_stub as sys;
            }
        }
    } else if #[cfg(target_vendor = "apple")] {
        compile_error!("Other Apple platforms (like watchOS and tvOS) are not supported yet.");
    } else {
        #[cfg(all(feature = "gtk", feature = "qt"))]
        compile_error!("You must choose only one of these features: [\"gtk\", \"qt\"]");
        #[cfg(all(feature = "stub", any(feature = "gtk", feature = "qt")))]
        compile_error!("Cannot enable `stub` alongside `gtk` or `qt`; use `--no-default-features --features stub`.");

        cfg_if::cfg_if! {
            if #[cfg(feature = "qt")] {
                use winio_ui_qt as sys;
            } else if #[cfg(feature = "gtk")] {
                use winio_ui_gtk as sys;
            } else {
                use winio_ui_stub as sys;
            }
        }
    }
}

pub mod ui;

pub mod widgets;

pub mod menu;

pub mod tool_bar;

/// For blanket imports.
pub mod prelude {
    pub use crate::{
        Error, Result, elm::*, handle::*, layout::*, menu::*, primitive::*, tool_bar::*, ui::*,
        widgets::*,
    };
}

pub use sys::{Error, Result};
/// Headless test driver for inspecting stub widgets and injecting synthetic
/// events when running on the `stub` backend (`--no-default-features --features
/// stub`).
#[cfg(all(
    not(target_os = "android"),
    any(
        feature = "stub",
        all(windows, not(any(feature = "win32", feature = "winui"))),
        all(target_os = "macos", not(feature = "app-kit")),
        all(target_os = "ios", not(feature = "ui-kit")),
        all(
            not(any(windows, target_vendor = "apple", target_os = "android")),
            not(any(feature = "qt", feature = "gtk")),
        ),
    )
))]
#[doc(inline)]
pub use winio_ui_stub::test_driver;
