use objc2::rc::Retained;
use objc2_core_foundation::CGFloat;
use objc2_ui_kit::{UIColor, UITraitCollection};
use winio_primitive::{Color, SystemColors};

use crate::{Result, catch, first_ui_window_scene};

fn uicolor_to_color(color: &UIColor, traits: Option<&UITraitCollection>) -> Option<Color> {
    let resolved: Retained<UIColor>;
    let color = if let Some(traits) = traits {
        resolved = color.resolvedColorWithTraitCollection(traits);
        &resolved
    } else {
        color
    };
    let mut r: CGFloat = 0.0;
    let mut g: CGFloat = 0.0;
    let mut b: CGFloat = 0.0;
    let mut a: CGFloat = 0.0;
    if unsafe { color.getRed_green_blue_alpha(&mut r, &mut g, &mut b, &mut a) } {
        return Some(Color::new(
            (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ));
    }
    let mut w: CGFloat = 0.0;
    if unsafe { color.getWhite_alpha(&mut w, &mut a) } {
        let v = (w.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        return Some(Color::new(v, v, v, a));
    }
    None
}

/// Get the accent color.
pub fn accent_color() -> Result<Color> {
    let traits = first_ui_window_scene()?.map(|scene| scene.traitCollection());
    catch(|| {
        uicolor_to_color(&UIColor::tintColor(), traits.as_deref())
            .unwrap_or(Color::new(0x00, 0x7A, 0xFF, 0xFF))
    })
}

/// Get semantic system palette colors resolved against the active window
/// scene's trait collection.
pub fn system_colors() -> Result<SystemColors> {
    let traits = first_ui_window_scene()?.map(|scene| scene.traitCollection());
    let is_dark = matches!(crate::color_theme()?, winio_primitive::ColorTheme::Dark);
    catch(|| {
        let tc = traits.as_deref();
        let accent = uicolor_to_color(&UIColor::tintColor(), tc)
            .unwrap_or(Color::new(0x00, 0x7A, 0xFF, 0xFF));
        let mut defaults = if is_dark {
            SystemColors::dark_default(accent)
        } else {
            SystemColors::light_default(accent)
        };
        if let Some(c) = uicolor_to_color(&UIColor::systemBackgroundColor(), tc) {
            defaults.window_background = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::secondarySystemBackgroundColor(), tc) {
            defaults.control_background = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::labelColor(), tc) {
            defaults.text = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::secondaryLabelColor(), tc) {
            defaults.secondary_text = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::tertiaryLabelColor(), tc) {
            defaults.disabled_text = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::separatorColor(), tc) {
            defaults.separator = c;
        }
        if let Some(c) = uicolor_to_color(&UIColor::opaqueSeparatorColor(), tc) {
            defaults.border = c;
        }
        defaults
    })
}
