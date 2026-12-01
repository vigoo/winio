/// Clamp a splitter divider position into the valid range for a container of
/// size `total`, divider thickness `sash`, and pane minimums `min_first` /
/// `min_second`.
///
/// When `min_first + min_second` fits within `(total - sash).max(0.0)`, the
/// returned position satisfies `min_first <= pos <= available - min_second`.
/// When the container is smaller than `min_first + min_second + sash`, both
/// panes are scaled proportionally so neither becomes negative and the function
/// never panics.
pub fn clamp_split_pos(pos: f64, total: f64, sash: f64, min_first: f64, min_second: f64) -> f64 {
    let total = if total.is_finite() {
        total.max(0.0)
    } else {
        0.0
    };
    let sash = if sash.is_finite() { sash.max(0.0) } else { 0.0 };
    let available = (total - sash).max(0.0);
    if available == 0.0 {
        return 0.0;
    }

    let min_first = if min_first.is_finite() {
        min_first.max(0.0)
    } else {
        0.0
    };
    let min_second = if min_second.is_finite() {
        min_second.max(0.0)
    } else {
        0.0
    };
    let min_sum = min_first + min_second;
    if min_sum >= available {
        if min_sum > 0.0 {
            return (available * (min_first / min_sum)).clamp(0.0, available);
        }
        return 0.0;
    }

    let max_first = available - min_second;
    let pos = if pos.is_finite() { pos } else { min_first };
    pos.clamp(min_first, max_first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_split_pos_enforces_bounds_and_handles_tight_containers() {
        // Normal range: available = 800 - 6 = 794, valid [150, 594].
        assert_eq!(clamp_split_pos(250.0, 800.0, 6.0, 150.0, 200.0), 250.0);
        assert_eq!(clamp_split_pos(50.0, 800.0, 6.0, 150.0, 200.0), 150.0);
        assert_eq!(clamp_split_pos(700.0, 800.0, 6.0, 150.0, 200.0), 594.0);

        // Tight container: available = 100 - 6 = 94, min_sum = 300 -> 100/300 * 94.
        let tight = clamp_split_pos(500.0, 100.0, 6.0, 100.0, 200.0);
        assert!((tight - (94.0 / 3.0)).abs() < 1e-6);

        // Zero / non-finite edge cases never panic.
        assert_eq!(clamp_split_pos(100.0, 0.0, 6.0, 50.0, 50.0), 0.0);
        assert_eq!(clamp_split_pos(f64::NAN, 400.0, 4.0, 80.0, 80.0), 80.0);
        assert_eq!(clamp_split_pos(100.0, f64::NAN, 4.0, 50.0, 50.0), 0.0);
    }
}
