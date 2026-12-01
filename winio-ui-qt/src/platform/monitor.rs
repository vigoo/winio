use winio_primitive::{Monitor, Point, Rect, Size};

use crate::{Result, widgets::QRect};

pub fn monitor_get_all() -> Result<Vec<Monitor>> {
    Ok(ffi::screen_all()?
        .into_iter()
        .map(|m| {
            let dpi = Size::new(m.dpix / 96.0, m.dpiy / 96.0);
            Monitor::new(rect_from(m.geo, dpi), rect_from(m.avail_geo, dpi), dpi)
        })
        .collect())
}

#[inline]
fn rect_from(r: QRect, dpi: Size) -> Rect {
    Rect::new(
        Point::new(r.x1 as f64 * dpi.width, r.y1 as f64 * dpi.height),
        Size::new(
            (r.x2 - r.x1 + 1) as f64 * dpi.width,
            (r.y2 - r.y1 + 1) as f64 * dpi.height,
        ),
    )
}

#[cxx::bridge]
mod ffi {
    struct Monitor {
        geo: QRect,
        avail_geo: QRect,
        dpix: f64,
        dpiy: f64,
    }

    unsafe extern "C++-unwind" {
        include!("winio-ui-qt/src/platform/monitor.hpp");

        type QRect = super::QRect;

        fn screen_all() -> Result<Vec<Monitor>>;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_from_computes_inclusive_qrect_dimensions() {
        let qrect = QRect {
            x1: 0,
            y1: 0,
            x2: 1919,
            y2: 1079,
        };
        let dpi = Size::new(1.5, 1.5);
        let region = rect_from(qrect, dpi);
        assert_eq!(region.origin, Point::new(0.0, 0.0));
        assert_eq!(region.size, Size::new(2880.0, 1620.0));

        let monitor = Monitor::new(region, region, dpi);
        assert_eq!(
            monitor.region_scaled(),
            Rect::new(Point::new(0.0, 0.0), Size::new(1920.0, 1080.0))
        );
    }

    #[test]
    fn rect_from_handles_secondary_and_empty_qrects() {
        let secondary = QRect {
            x1: -1920,
            y1: 0,
            x2: -1,
            y2: 1079,
        };
        assert_eq!(
            rect_from(secondary, Size::new(1.0, 1.0)),
            Rect::new(Point::new(-1920.0, 0.0), Size::new(1920.0, 1080.0))
        );

        let empty = QRect {
            x1: 0,
            y1: 0,
            x2: -1,
            y2: -1,
        };
        assert_eq!(
            rect_from(empty, Size::new(2.0, 2.0)),
            Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0))
        );
    }
}
