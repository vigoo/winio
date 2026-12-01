use crate::{Point, Rect, Size};

/// Compute the minimal scroll offset that makes `target` visible inside a
/// viewport of size `viewport` currently scrolled to `current`.
///
/// * If `target` is already completely visible along an axis, that axis is left
///   unchanged.
/// * If `target` lies before the viewport start (or is larger than the
///   viewport), aligns the viewport start with `target.origin`.
/// * If `target` extends past the viewport end, scrolls minimally so the end of
///   `target` aligns with the viewport end.
pub fn compute_scroll_to_rect(current: Point, viewport: Size, target: Rect) -> Point {
    fn axis(cur: f64, view: f64, start: f64, len: f64) -> f64 {
        let cur = if cur.is_finite() { cur.max(0.0) } else { 0.0 };
        let view = if view.is_finite() { view.max(0.0) } else { 0.0 };
        let start = if start.is_finite() {
            start.max(0.0)
        } else {
            0.0
        };
        let len = if len.is_finite() { len.max(0.0) } else { 0.0 };
        let end = start + len;

        if view == 0.0 || start < cur || len > view {
            start
        } else if end > cur + view {
            (end - view).max(0.0)
        } else {
            cur
        }
    }

    Point::new(
        axis(
            current.x,
            viewport.width,
            target.origin.x,
            target.size.width,
        ),
        axis(
            current.y,
            viewport.height,
            target.origin.y,
            target.size.height,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_scroll_to_rect_scrolls_minimally() {
        let viewport = Size::new(300.0, 200.0);
        // Already visible: unchanged.
        assert_eq!(
            compute_scroll_to_rect(
                Point::new(50.0, 100.0),
                viewport,
                Rect::new(Point::new(80.0, 120.0), Size::new(100.0, 50.0)),
            ),
            Point::new(50.0, 100.0),
        );
        // Below viewport: scroll down minimally so bottom aligns.
        assert_eq!(
            compute_scroll_to_rect(
                Point::new(0.0, 0.0),
                viewport,
                Rect::new(Point::new(20.0, 320.0), Size::new(100.0, 40.0)),
            ),
            Point::new(0.0, 160.0),
        );
        // Above viewport: scroll up to target origin.
        assert_eq!(
            compute_scroll_to_rect(
                Point::new(100.0, 400.0),
                viewport,
                Rect::new(Point::new(40.0, 150.0), Size::new(50.0, 30.0)),
            ),
            Point::new(40.0, 150.0),
        );
        // Larger than viewport: align start.
        assert_eq!(
            compute_scroll_to_rect(
                Point::new(0.0, 0.0),
                viewport,
                Rect::new(Point::new(10.0, 50.0), Size::new(500.0, 400.0)),
            ),
            Point::new(10.0, 50.0),
        );
    }
}
