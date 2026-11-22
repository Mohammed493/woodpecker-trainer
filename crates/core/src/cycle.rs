//! Woodpecker cycle targets.
//!
//! The book halves the time on every cycle. In practice a fixed halving is brutal, so the factor is
//! configurable and floored at a small per-puzzle time.

/// First pass assumes twelve seconds per position.
pub const INITIAL_SECONDS_PER_PUZZLE: i64 = 12;

/// Never set a target below three seconds per position.
pub const MIN_SECONDS_PER_PUZZLE: i64 = 3;

pub fn initial_target_ms(items: usize) -> i64 {
    items as i64 * INITIAL_SECONDS_PER_PUZZLE * 1_000
}

/// Target for the next cycle: `previous × factor`, floored at 3 s per position.
pub fn next_target_ms(previous_total_ms: i64, items: usize, factor: f32) -> i64 {
    let factor = factor.clamp(0.4, 0.9) as f64;
    let scaled = (previous_total_ms as f64 * factor).round() as i64;
    scaled.max(items as i64 * MIN_SECONDS_PER_PUZZLE * 1_000)
}

/// Improvement as a percentage (positive = faster than target).
pub fn vs_target_percent(total_ms: i64, target_ms: i64) -> f64 {
    if target_ms <= 0 {
        return 0.0;
    }
    (target_ms - total_ms) as f64 / target_ms as f64 * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_target() {
        assert_eq!(initial_target_ms(222), 222 * 12_000);
    }

    #[test]
    fn halves_but_respects_floor() {
        assert_eq!(next_target_ms(1_000_000, 10, 0.5), 500_000);
        // 10 items × 3 s = 30 s floor wins.
        assert_eq!(next_target_ms(20_000, 10, 0.5), 30_000);
    }

    #[test]
    fn clamps_factor() {
        assert_eq!(next_target_ms(1_000_000, 1, 0.01), 400_000);
        assert_eq!(next_target_ms(1_000_000, 1, 2.0), 900_000);
    }
}
