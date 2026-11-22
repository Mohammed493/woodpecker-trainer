//! A small, transparent spaced-repetition ladder.
//!
//! Deliberately simpler than SM-2/FSRS: the Woodpecker method is the primary schedule, and this
//! ladder only decides when a *missed* puzzle is worth another look.

use serde::{Deserialize, Serialize};

/// Days until the next review for repetitions 1..=6.
pub const LADDER_DAYS: [u32; 6] = [1, 3, 7, 16, 35, 75];

pub const MIN_EASE: f32 = 1.3;
pub const MAX_EASE: f32 = 2.8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewState {
    /// Current interval in days (0 = never reviewed).
    pub interval_days: u32,
    /// Ease factor, kept for future tuning and analytics.
    pub ease: f32,
    /// Consecutive correct reviews.
    pub reps: u32,
    /// Total failures.
    pub lapses: u32,
}

impl Default for ReviewState {
    fn default() -> Self {
        Self {
            interval_days: 0,
            ease: 2.5,
            reps: 0,
            lapses: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewOutcome {
    pub state: ReviewState,
    pub due_in_days: u32,
}

/// Advance a review state after an attempt.
pub fn review(previous: Option<&ReviewState>, correct: bool) -> ReviewOutcome {
    let base = previous.cloned().unwrap_or_default();

    if correct {
        let reps = (base.reps + 1).min(LADDER_DAYS.len() as u32);
        let interval = LADDER_DAYS[(reps - 1) as usize];
        ReviewOutcome {
            state: ReviewState {
                interval_days: interval,
                ease: (base.ease + 0.05).min(MAX_EASE),
                reps,
                lapses: base.lapses,
            },
            due_in_days: interval,
        }
    } else {
        let interval = 1;
        ReviewOutcome {
            state: ReviewState {
                interval_days: interval,
                ease: (base.ease - 0.2).max(MIN_EASE),
                reps: 0,
                lapses: base.lapses + 1,
            },
            due_in_days: interval,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climbs_the_ladder() {
        let mut state = None;
        let mut seen = Vec::new();
        for _ in 0..7 {
            let out = review(state.as_ref(), true);
            seen.push(out.due_in_days);
            state = Some(out.state);
        }
        assert_eq!(seen, vec![1, 3, 7, 16, 35, 75, 75]);
    }

    #[test]
    fn a_miss_resets_and_lowers_ease() {
        let out = review(None, true);
        let miss = review(Some(&out.state), false);
        assert_eq!(miss.due_in_days, 1);
        assert_eq!(miss.state.reps, 0);
        assert_eq!(miss.state.lapses, 1);
        assert!(miss.state.ease < out.state.ease);
    }
}
