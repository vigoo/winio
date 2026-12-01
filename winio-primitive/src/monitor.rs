use crate::{Point, Rect, Size};

/// Represents the geometry of a monitor.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    region: Rect,
    client: Rect,
    dpi: Size,
}

impl Monitor {
    /// Create a monitor geometry.
    pub fn new(region: Rect, client: Rect, dpi: Size) -> Self {
        Self {
            region,
            client,
            dpi,
        }
    }

    /// The physical region.
    pub fn region(&self) -> Rect {
        self.region
    }

    /// The client region.
    pub fn client(&self) -> Rect {
        self.client
    }

    /// Dpi of the monitor, 1.0 if no scale. You should take it into
    /// consideration when setting the location of windows.
    /// See [`Monitor::region_scaled`] & [`Monitor::client_scaled`].
    pub fn dpi(&self) -> Size {
        self.dpi
    }

    /// Scaled physical region.
    pub fn region_scaled(&self) -> Rect {
        div_rect(self.region, self.dpi)
    }

    /// Scaled client region.
    pub fn client_scaled(&self) -> Rect {
        div_rect(self.client, self.dpi)
    }
}

#[inline]
fn div_rect(r: Rect, s: Size) -> Rect {
    Rect::new(div_point(r.origin, s), div_size(r.size, s))
}

#[inline]
fn div_point(p: Point, s: Size) -> Point {
    Point::new(p.x / s.width, p.y / s.height)
}

#[inline]
fn div_size(s1: Size, s2: Size) -> Size {
    Size::new(s1.width / s2.width, s1.height / s2.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_scaled_round_trips_physical_regions() {
        let dpi = Size::new(2.0, 2.0);
        let region = Rect::new(Point::new(-2880.0, 0.0), Size::new(2880.0, 1800.0));
        let client = Rect::new(Point::new(-2880.0, 50.0), Size::new(2880.0, 1610.0));
        let monitor = Monitor::new(region, client, dpi);

        assert_eq!(monitor.dpi(), dpi);
        assert_eq!(
            monitor.region_scaled(),
            Rect::new(Point::new(-1440.0, 0.0), Size::new(1440.0, 900.0))
        );
        assert_eq!(
            monitor.client_scaled(),
            Rect::new(Point::new(-1440.0, 25.0), Size::new(1440.0, 805.0))
        );
    }
}
