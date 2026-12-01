use winio_primitive::{Color, ColorTheme, Monitor, SystemColors};

use crate::{Result, registry};

pub fn monitor_get_all() -> Result<Vec<Monitor>> {
    Ok(registry::with_registry(|r| r.monitors.clone()))
}

pub fn color_theme() -> Result<ColorTheme> {
    Ok(registry::with_registry(|r| r.color_theme))
}

pub fn accent_color() -> Result<Color> {
    Ok(registry::with_registry(|r| r.accent_color))
}

pub fn system_colors() -> Result<SystemColors> {
    Ok(registry::with_registry(|r| r.system_colors()))
}
