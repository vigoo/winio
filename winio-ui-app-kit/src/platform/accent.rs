use std::cell::RefCell;

use block2::StackBlock;
use objc2_app_kit::{NSAppearanceCustomization, NSApplication, NSColor, NSColorSpace};
use objc2_core_foundation::CGFloat;
use objc2_foundation::MainThreadMarker;
use winio_primitive::{Color, SystemColors};

use crate::{Error, Result, catch};

fn nscolor_to_color(color: &NSColor) -> Result<Color> {
    let color = color
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
        .or_else(|| color.colorUsingColorSpace(&NSColorSpace::genericRGBColorSpace()))
        .ok_or(Error::NullPointer)?;
    let mut r: CGFloat = 0.0;
    let mut g: CGFloat = 0.0;
    let mut b: CGFloat = 0.0;
    let mut a: CGFloat = 0.0;
    unsafe {
        color.getRed_green_blue_alpha(&mut r, &mut g, &mut b, &mut a);
    }
    Ok(Color::new(
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ))
}

fn with_effective_appearance<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    catch(|| {
        let appearance = NSApplication::sharedApplication(mtm).effectiveAppearance();
        let f = RefCell::new(Some(f));
        let result: RefCell<Option<Result<T>>> = RefCell::new(None);
        let block = StackBlock::new(|| {
            if let Some(f) = f.borrow_mut().take() {
                *result.borrow_mut() = Some(f());
            }
        });
        appearance.performAsCurrentDrawingAppearance(&block);
        result.into_inner().ok_or(Error::NullPointer)?
    })
    .flatten()
}

/// Get the accent color.
pub fn accent_color() -> Result<Color> {
    with_effective_appearance(|| nscolor_to_color(&NSColor::controlAccentColor()))
}

/// Get semantic system palette colors resolved against the application's
/// effective appearance.
pub fn system_colors() -> Result<SystemColors> {
    with_effective_appearance(|| {
        let separator = nscolor_to_color(&NSColor::separatorColor())?;
        let border = nscolor_to_color(&NSColor::gridColor()).unwrap_or(separator);
        Ok(SystemColors {
            window_background: nscolor_to_color(&NSColor::windowBackgroundColor())?,
            control_background: nscolor_to_color(&NSColor::controlBackgroundColor())?,
            text: nscolor_to_color(&NSColor::labelColor())?,
            secondary_text: nscolor_to_color(&NSColor::secondaryLabelColor())?,
            disabled_text: nscolor_to_color(&NSColor::tertiaryLabelColor())?,
            accent: nscolor_to_color(&NSColor::controlAccentColor())?,
            selection_background: nscolor_to_color(&NSColor::selectedContentBackgroundColor())?,
            selection_text: nscolor_to_color(&NSColor::alternateSelectedControlTextColor())?,
            separator,
            border,
        })
    })
}
