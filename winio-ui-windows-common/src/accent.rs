use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows_sys::Win32::{
    Graphics::Gdi::{
        COLOR_3DFACE, COLOR_3DSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
        COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW},
    },
};
use winio_primitive::{Color, SystemColors};

/// Get the accent color.
pub fn accent_color() -> crate::Result<Color> {
    let settings = UISettings::new()?;
    let accent = settings.GetColorValue(UIColorType::Accent)?;
    Ok(Color::new(accent.R, accent.G, accent.B, accent.A))
}

#[inline]
fn color_from_colorref(c: u32) -> Color {
    Color::new(
        (c & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
        0xFF,
    )
}

#[inline]
fn blend_color(a: Color, b: Color, weight_a: u16, weight_b: u16) -> Color {
    let total = (weight_a + weight_b) as u32;
    Color::new(
        ((a.r as u32 * weight_a as u32 + b.r as u32 * weight_b as u32) / total) as u8,
        ((a.g as u32 * weight_a as u32 + b.g as u32 * weight_b as u32) / total) as u8,
        ((a.b as u32 * weight_a as u32 + b.b as u32 * weight_b as u32) / total) as u8,
        0xFF,
    )
}

fn is_high_contrast() -> bool {
    unsafe {
        let mut hc: HIGHCONTRASTW = std::mem::zeroed();
        hc.cbSize = size_of::<HIGHCONTRASTW>() as u32;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            std::ptr::addr_of_mut!(hc).cast(),
            0,
        ) != 0
            && (hc.dwFlags & HCF_HIGHCONTRASTON) != 0
    }
}

/// Get semantic system palette colors for the active Windows theme.
pub fn system_colors(dark: bool) -> crate::Result<SystemColors> {
    let accent = accent_color().unwrap_or(Color::new(0x00, 0x78, 0xD4, 0xFF));
    if dark && !is_high_contrast() {
        return Ok(SystemColors::dark_default(accent));
    }
    let window_background = color_from_colorref(unsafe { GetSysColor(COLOR_3DFACE) });
    let control_background = color_from_colorref(unsafe { GetSysColor(COLOR_WINDOW) });
    let text = color_from_colorref(unsafe { GetSysColor(COLOR_WINDOWTEXT) });
    let disabled_text = color_from_colorref(unsafe { GetSysColor(COLOR_GRAYTEXT) });
    let secondary_text = blend_color(text, disabled_text, 1, 1);
    let selection_background = color_from_colorref(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
    let selection_text = color_from_colorref(unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) });
    let border = color_from_colorref(unsafe { GetSysColor(COLOR_3DSHADOW) });
    let separator = blend_color(window_background, border, 2, 1);
    Ok(SystemColors {
        window_background,
        control_background,
        text,
        secondary_text,
        disabled_text,
        accent,
        selection_background,
        selection_text,
        separator,
        border,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_unpacks_bgr_order() {
        // COLORREF is 0x00BBGGRR
        assert_eq!(
            color_from_colorref(0x00D47800),
            Color::new(0x00, 0x78, 0xD4, 0xFF)
        );
    }

    #[test]
    fn blend_color_interpolates_channels() {
        assert_eq!(
            blend_color(
                Color::new(0, 0, 0, 255),
                Color::new(200, 100, 50, 255),
                1,
                1
            ),
            Color::new(100, 50, 25, 255)
        );
    }
}
