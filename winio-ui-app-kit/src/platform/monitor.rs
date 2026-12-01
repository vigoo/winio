use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use winio_primitive::{Monitor, Point, Rect, Size};

use crate::{Error, Result, catch, from_cgsize, transform_cgrect};

pub fn monitor_get_all() -> Result<Vec<Monitor>> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let mut res = vec![];
    catch(|| {
        let screens = NSScreen::screens(mtm);
        let Some(primary) = screens.firstObject() else {
            return;
        };
        let primary_size = from_cgsize(primary.frame().size);
        for screen in screens {
            let frame = transform_cgrect(primary_size, screen.frame());
            let vframe = transform_cgrect(primary_size, screen.visibleFrame());

            let scale = normalize_scale(screen.backingScaleFactor());
            let dpi = Size::new(scale, scale);

            res.push(Monitor::new(
                rect_scale(frame, dpi),
                rect_scale(vframe, dpi),
                dpi,
            ));
        }
    })?;
    Ok(res)
}

#[inline]
fn normalize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[inline]
fn rect_scale(r: Rect, dpi: Size) -> Rect {
    Rect::new(
        Point::new(r.origin.x * dpi.width, r.origin.y * dpi.height),
        Size::new(r.size.width * dpi.width, r.size.height * dpi.height),
    )
}

#[cfg(test)]
mod tests {
    use super::normalize_scale;

    #[test]
    fn normalize_scale_guards_invalid_values() {
        assert_eq!(normalize_scale(2.0), 2.0);
        assert_eq!(normalize_scale(1.0), 1.0);
        assert_eq!(normalize_scale(0.0), 1.0);
        assert_eq!(normalize_scale(-2.0), 1.0);
        assert_eq!(normalize_scale(f64::NAN), 1.0);
        assert_eq!(normalize_scale(f64::INFINITY), 1.0);
    }
}
