use winio_primitive::{Color, ColorTheme, Monitor, SystemColors};

use crate::sys::Result;

/// Extension trait for [`Monitor`].
pub trait MonitorExt: Sized {
    /// Retrieve all monitors information.
    fn all() -> Result<Vec<Self>>;
}

impl MonitorExt for Monitor {
    fn all() -> Result<Vec<Self>> {
        crate::sys::monitor_get_all()
    }
}

/// Extension trait for [`ColorTheme`].
pub trait ColorThemeExt: Sized {
    /// Get current color theme.
    fn current() -> Result<Self>;
}

impl ColorThemeExt for ColorTheme {
    fn current() -> Result<Self> {
        crate::sys::color_theme()
    }
}

/// Extension trait for [`Color`].
pub trait ColorExt: Sized {
    /// Get accent color.
    ///
    /// ## Platform specific
    /// * GTK: Not supported.
    /// * Qt: Returns an error if the system does not provide an accent color.
    fn accent() -> Result<Self>;
}

impl ColorExt for Color {
    fn accent() -> Result<Self> {
        crate::sys::accent_color()
    }
}

/// Extension trait for [`SystemColors`].
pub trait SystemColorsExt: Sized {
    /// Get the current semantic system palette colors.
    ///
    /// ## Platform specific
    /// * Win32: Uses `GetSysColor` and `UISettings` in light mode, and the
    ///   Windows dark-mode palette with the system accent color in dark mode.
    /// * WinUI: Uses `UISettings` and `GetSysColor` combined with the active
    ///   light/dark theme.
    /// * AppKit: Resolves semantic `NSColor` values against the application's
    ///   effective appearance in sRGB color space.
    /// * UIKit: Resolves semantic `UIColor` values against the active window
    ///   scene's trait collection.
    /// * Qt: Reads the current `QApplication::palette()` colors.
    /// * GTK: Resolves named theme CSS colors from the active GTK window,
    ///   falling back to light/dark defaults for missing entries.
    /// * Android: Combines the active night mode with the system accent color.
    fn current() -> Result<Self>;
}

impl SystemColorsExt for SystemColors {
    fn current() -> Result<Self> {
        crate::sys::system_colors()
    }
}

/// Extension trait for [`crate::Error`].
pub trait ErrorExt {
    /// Returns `true` if the error indicates that the underlying graphics
    /// render target or device was lost (e.g. Direct2D
    /// `D2DERR_RECREATE_TARGET` or DXGI device removal/reset).
    ///
    /// When `true`, display-only [`DrawingImage`](crate::ui::DrawingImage)
    /// instances created with
    /// [`DrawingImageOptions::retain_cpu_copy`](winio_primitive::DrawingImageOptions::retain_cpu_copy)
    /// set to `false` must be re-uploaded on the new render target.
    ///
    /// ## Platform specific
    /// * Win32 / WinUI: Returns `true` for `D2DERR_RECREATE_TARGET`,
    ///   `DXGI_ERROR_DEVICE_REMOVED`, and `DXGI_ERROR_DEVICE_RESET`.
    /// * Other backends: Always returns `false`.
    fn is_device_lost(&self) -> bool;
}

impl ErrorExt for crate::Error {
    fn is_device_lost(&self) -> bool {
        crate::sys::is_device_lost(self)
    }
}
