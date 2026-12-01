use crate::Point;

/// Default pointer movement threshold in logical pixels before a tree drag
/// gesture begins.
pub const TREE_DRAG_THRESHOLD: f64 = 8.0;

/// Default hover duration in milliseconds before a collapsed tree node
/// spring-loads open during a drag operation.
pub const TREE_SPRING_LOAD_DELAY_MS: u32 = 800;

/// Default top/bottom edge autoscroll zone height in logical pixels during a
/// tree drag operation.
pub const TREE_AUTOSCROLL_MARGIN: f64 = 24.0;

/// Default edge autoscroll tick interval in milliseconds during a tree drag
/// operation.
pub const TREE_AUTOSCROLL_INTERVAL_MS: u32 = 50;

/// An opaque identifier for a node inside a tree view.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreeNodeId(pub usize);

/// Where a dragged tree node would be inserted relative to a target node.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum DropPosition {
    /// Drop as a child of the target node (or at root level when `target` is
    /// `None`).
    Into,
    /// Drop as a sibling immediately before the target node.
    Before,
    /// Drop as a sibling immediately after the target node.
    After,
}

/// A proposed drag-and-drop operation within a tree view.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TreeDropProposal {
    /// The node being dragged.
    pub source: TreeNodeId,
    /// The target node under the pointer, or `None` for the root container.
    pub target: Option<TreeNodeId>,
    /// Where to place `source` relative to `target`.
    pub position: DropPosition,
}

impl TreeDropProposal {
    /// Create a new [`TreeDropProposal`].
    pub const fn new(
        source: TreeNodeId,
        target: Option<TreeNodeId>,
        position: DropPosition,
    ) -> Self {
        Self {
            source,
            target,
            position,
        }
    }
}

/// Returns `true` if `current` has moved at least `threshold` logical pixels
/// away from `origin`.
///
/// Non-finite coordinates always return `false`.
pub fn exceeded_drag_threshold(origin: Point, current: Point, threshold: f64) -> bool {
    if !origin.x.is_finite()
        || !origin.y.is_finite()
        || !current.x.is_finite()
        || !current.y.is_finite()
        || !threshold.is_finite()
    {
        return false;
    }
    let threshold = threshold.max(0.0);
    (current.x - origin.x).hypot(current.y - origin.y) >= threshold
}

/// Classify a pointer Y coordinate within a row (`[row_y, row_y + row_height]`)
/// into [`DropPosition::Before`] (top 25%), [`DropPosition::Into`] (middle
/// 50%), or [`DropPosition::After`] (bottom 25%).
pub fn classify_drop_position(row_y: f64, row_height: f64, pointer_y: f64) -> DropPosition {
    if !row_y.is_finite() || !row_height.is_finite() || !pointer_y.is_finite() || row_height <= 0.0
    {
        return DropPosition::Into;
    }
    let rel = (pointer_y - row_y) / row_height;
    if rel < 0.25 {
        DropPosition::Before
    } else if rel > 0.75 {
        DropPosition::After
    } else {
        DropPosition::Into
    }
}

/// Compute the vertical autoscroll direction (`-1` up, `0` none, `+1` down)
/// for a pointer at `pointer_y` inside a viewport of height `viewport_height`.
pub fn edge_autoscroll_direction(viewport_height: f64, pointer_y: f64, margin: f64) -> i32 {
    if !viewport_height.is_finite()
        || !pointer_y.is_finite()
        || !margin.is_finite()
        || viewport_height <= 0.0
        || margin <= 0.0
    {
        return 0;
    }
    let effective_margin = margin.min(viewport_height * 0.4);
    if pointer_y >= 0.0 && pointer_y < effective_margin {
        -1
    } else if pointer_y > viewport_height - effective_margin && pointer_y <= viewport_height {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_drop_proposal_and_threshold() {
        let p = TreeDropProposal::new(TreeNodeId(1), Some(TreeNodeId(2)), DropPosition::Into);
        assert_eq!(p.source, TreeNodeId(1));
        assert_eq!(p.target, Some(TreeNodeId(2)));
        assert_eq!(p.position, DropPosition::Into);

        let origin = Point::new(10.0, 20.0);
        assert!(!exceeded_drag_threshold(
            origin,
            Point::new(15.0, 25.0),
            TREE_DRAG_THRESHOLD
        ));
        assert!(exceeded_drag_threshold(
            origin,
            Point::new(18.0, 20.0),
            TREE_DRAG_THRESHOLD
        ));
        assert!(exceeded_drag_threshold(
            origin,
            Point::new(16.0, 26.0),
            TREE_DRAG_THRESHOLD
        ));
        assert!(!exceeded_drag_threshold(
            origin,
            Point::new(f64::NAN, 20.0),
            TREE_DRAG_THRESHOLD
        ));
    }

    #[test]
    fn drop_position_zones() {
        assert_eq!(
            classify_drop_position(100.0, 24.0, 100.0),
            DropPosition::Before
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 105.9),
            DropPosition::Before
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 106.0),
            DropPosition::Into
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 112.0),
            DropPosition::Into
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 118.0),
            DropPosition::Into
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 118.1),
            DropPosition::After
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, 124.0),
            DropPosition::After
        );
        assert_eq!(
            classify_drop_position(100.0, 0.0, 100.0),
            DropPosition::Into
        );
        assert_eq!(
            classify_drop_position(100.0, 24.0, f64::NAN),
            DropPosition::Into
        );
    }

    #[test]
    fn autoscroll_direction_zones() {
        assert_eq!(edge_autoscroll_direction(200.0, 5.0, 24.0), -1);
        assert_eq!(edge_autoscroll_direction(200.0, 24.0, 24.0), 0);
        assert_eq!(edge_autoscroll_direction(200.0, 100.0, 24.0), 0);
        assert_eq!(edge_autoscroll_direction(200.0, 176.0, 24.0), 0);
        assert_eq!(edge_autoscroll_direction(200.0, 190.0, 24.0), 1);
        assert_eq!(edge_autoscroll_direction(200.0, -5.0, 24.0), 0);
        assert_eq!(edge_autoscroll_direction(200.0, 205.0, 24.0), 0);
        // Tight viewport caps margin to 40% so center remains neutral.
        assert_eq!(edge_autoscroll_direction(40.0, 20.0, 24.0), 0);
        assert_eq!(edge_autoscroll_direction(40.0, 10.0, 24.0), -1);
        assert_eq!(edge_autoscroll_direction(40.0, 30.0, 24.0), 1);
    }
}
