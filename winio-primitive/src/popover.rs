use crate::{Point, Rect, Size};

/// Preferred edge of an anchor rectangle along which a popover is positioned.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum PopoverEdge {
    /// Position above the anchor rectangle.
    Top,
    /// Position below the anchor rectangle.
    #[default]
    Bottom,
    /// Position to the left of the anchor rectangle.
    Left,
    /// Position to the right of the anchor rectangle.
    Right,
}

impl PopoverEdge {
    /// Return the opposite edge.
    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Compute the popover bounding rectangle in the same coordinate space as
    /// `anchor` and `work_area`, flipping to [`Self::opposite`] when the
    /// preferred side overflows `work_area` and the opposite side has more
    /// room, then clamping into `work_area`.
    pub fn place_rect(self, anchor: Rect, content_size: Size, work_area: Rect, gap: f64) -> Rect {
        let gap = gap.max(0.0);
        let w = content_size.width.max(0.0);
        let h = content_size.height.max(0.0);

        let anchor_right = anchor.origin.x + anchor.size.width;
        let anchor_bottom = anchor.origin.y + anchor.size.height;
        let work_right = work_area.origin.x + work_area.size.width;
        let work_bottom = work_area.origin.y + work_area.size.height;

        let space_above = anchor.origin.y - work_area.origin.y;
        let space_below = work_bottom - anchor_bottom;
        let space_left = anchor.origin.x - work_area.origin.x;
        let space_right = work_right - anchor_right;

        let edge = match self {
            Self::Top if h + gap > space_above && space_below > space_above => Self::Bottom,
            Self::Bottom if h + gap > space_below && space_above > space_below => Self::Top,
            Self::Left if w + gap > space_left && space_right > space_left => Self::Right,
            Self::Right if w + gap > space_right && space_left > space_right => Self::Left,
            other => other,
        };

        let (mut x, mut y) = match edge {
            Self::Top => (
                anchor.origin.x + (anchor.size.width - w) * 0.5,
                anchor.origin.y - h - gap,
            ),
            Self::Bottom => (
                anchor.origin.x + (anchor.size.width - w) * 0.5,
                anchor_bottom + gap,
            ),
            Self::Left => (
                anchor.origin.x - w - gap,
                anchor.origin.y + (anchor.size.height - h) * 0.5,
            ),
            Self::Right => (
                anchor_right + gap,
                anchor.origin.y + (anchor.size.height - h) * 0.5,
            ),
        };

        if work_area.size.width > 0.0 {
            let max_x = (work_right - w).max(work_area.origin.x);
            x = x.clamp(work_area.origin.x, max_x);
        }
        if work_area.size.height > 0.0 {
            let max_y = (work_bottom - h).max(work_area.origin.y);
            y = y.clamp(work_area.origin.y, max_y);
        }

        Rect::new(Point::new(x, y), Size::new(w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_rect_respects_edge_flips_and_clamps() {
        let work = Rect::new(Point::new(0.0, 0.0), Size::new(1000.0, 800.0));
        let content = Size::new(200.0, 120.0);

        // Centered bottom placement
        let anchor = Rect::new(Point::new(400.0, 300.0), Size::new(100.0, 30.0));
        let r = PopoverEdge::Bottom.place_rect(anchor, content, work, 6.0);
        assert_eq!(r.origin, Point::new(350.0, 336.0));
        assert_eq!(r.size, content);

        // Near bottom edge: flips to Top
        let near_bottom = Rect::new(Point::new(400.0, 740.0), Size::new(100.0, 30.0));
        let r = PopoverEdge::Bottom.place_rect(near_bottom, content, work, 6.0);
        assert_eq!(r.origin, Point::new(350.0, 614.0));

        // Near right edge: clamps horizontally inside work area
        let near_right = Rect::new(Point::new(950.0, 300.0), Size::new(40.0, 30.0));
        let r = PopoverEdge::Bottom.place_rect(near_right, content, work, 6.0);
        assert_eq!(r.origin, Point::new(800.0, 336.0));

        // Near left edge with Left preference: flips to Right
        let near_left = Rect::new(Point::new(20.0, 300.0), Size::new(40.0, 30.0));
        let r = PopoverEdge::Left.place_rect(near_left, content, work, 6.0);
        assert_eq!(r.origin, Point::new(66.0, 255.0));
    }
}
