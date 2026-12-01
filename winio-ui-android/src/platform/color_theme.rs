use winio_primitive::{Color, ColorTheme, SystemColors};

use crate::{
    Result, current_activity,
    java::android::{
        content::res::configuration::{UI_MODE_NIGHT_MASK, UI_MODE_NIGHT_YES},
        r::RColor,
    },
    vm_exec,
};

pub fn color_theme() -> Result<ColorTheme> {
    vm_exec(|env| {
        let act = current_activity(env)?;
        let resources = act.as_context().get_resources(env)?;
        let config = resources.get_configuration(env)?;
        let ui_mode = config.ui_mode(env)?;
        Ok(if ui_mode & UI_MODE_NIGHT_MASK == UI_MODE_NIGHT_YES {
            ColorTheme::Dark
        } else {
            ColorTheme::Light
        })
    })
}

pub fn accent_color() -> Result<Color> {
    vm_exec(|env| {
        let act = current_activity(env)?;
        let resources = act.as_context().get_resources(env)?;
        let theme = act.as_context().get_theme(env)?;
        let color_id = RColor::system_accent1_500(env)?;
        let color_int = resources.get_color(env, color_id, theme)?;
        let a = ((color_int >> 24) & 0xFF) as u8;
        let r = ((color_int >> 16) & 0xFF) as u8;
        let g = ((color_int >> 8) & 0xFF) as u8;
        let b = (color_int & 0xFF) as u8;
        Ok(Color::new(r, g, b, a))
    })
}

pub fn system_colors() -> Result<SystemColors> {
    let theme = color_theme()?;
    let accent = accent_color().unwrap_or(Color::new(0x1A, 0x73, 0xE8, 0xFF));
    Ok(match theme {
        ColorTheme::Dark => SystemColors::dark_default(accent),
        _ => SystemColors::light_default(accent),
    })
}
