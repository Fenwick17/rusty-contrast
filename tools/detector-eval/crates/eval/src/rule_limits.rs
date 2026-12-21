//! The limits of the registered rules for typed gradients on large letters
//! (`docs/GRADIENT-TYPED-LARGE-DESIGN.md`), written and tested before the
//! method is built, so that they cannot move after a run.
//!
//! A number exactly on a limit is within it. Differences of floating point
//! numbers are a little off (`4.2 - 4.0` is just over `0.2`), so the
//! comparisons allow [`ROUNDING`]. Shares of counts are worked out in whole
//! numbers, so they need no allowance.
//!
//! Only the tests use this until the typed route of the evaluation is built.

/// How far a difference of floating point numbers may be off.
pub const ROUNDING: f64 = 1e-9;

/// The failing share may be this many points from the truth.
pub const FAILING_POINTS: f64 = 2.0;
/// The typical ratio may be this share of the truth from it, or [`RATIO_FLOOR`]
/// if that is more.
pub const TYPICAL_SHARE: f64 = 0.05;
/// The least room for a ratio, and the room for the worst ratio.
pub const RATIO_FLOOR: f64 = 0.05;

/// The scope rule: a typed gradient is measured only when the tallest letter is
/// at least this many pixels high (H).
pub const TALLEST_LETTER_PX: u32 = 64;
/// Pictures whose true tallest letter is this close to H are "near": the app
/// may measure them on either side of H.
pub const NEAR_PX: u32 = 4;

/// Whether `found` is within `limit` of `truth`, a number on the limit included.
pub fn within(found: f64, truth: f64, limit: f64) -> bool {
    (found - truth).abs() - ROUNDING <= limit
}

/// What rule 3 does not allow, with the failing share, typical and worst ratio.
pub fn missed(right_verdict: bool, found: [f64; 3], truth: [f64; 3]) -> Vec<&'static str> {
    let typical = (TYPICAL_SHARE * truth[1]).max(RATIO_FLOOR);
    [
        (!right_verdict, "verdict"),
        (!within(found[0], truth[0], FAILING_POINTS), "failing share"),
        (!within(found[1], truth[1], typical), "typical"),
        (!within(found[2], truth[2], RATIO_FLOOR), "worst"),
    ]
    .into_iter()
    .filter_map(|(is_missed, what)| is_missed.then_some(what))
    .collect()
}

/// Whether `count` of `total` is at least `percent`%. An empty set proves
/// nothing, so it is never enough.
pub fn at_least(count: usize, total: usize, percent: usize) -> bool {
    total > 0 && count * 100 >= percent * total
}

/// Whether `count` of `total` is at most `percent`%. An empty set proves
/// nothing, so it is never within.
pub fn at_most(count: usize, total: usize, percent: usize) -> bool {
    total > 0 && count * 100 <= percent * total
}

/// Where a picture's true tallest letter is against H.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeClass {
    /// More than [`NEAR_PX`] under H: never a PASS or a FAIL.
    Small,
    /// Within [`NEAR_PX`] of H, on either side.
    Near,
    /// More than [`NEAR_PX`] over H.
    Large,
}

/// The size class of a true tallest letter, in whole pixels.
pub fn size_class(tallest_px: u32) -> SizeClass {
    if tallest_px + NEAR_PX < TALLEST_LETTER_PX {
        SizeClass::Small
    } else if tallest_px < TALLEST_LETTER_PX + NEAR_PX {
        SizeClass::Near
    } else {
        SizeClass::Large
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_on_a_limit_of_rule_3_is_within_it() {
        // 22.0 - 20.0 is 2.0 points. 4.2 - 4.0 and 1.05 - 1.0 are a little over
        // 0.2 and 0.05 in floating point, and 5% of 4.0 is 0.2.
        assert!(missed(true, [22.0, 4.2, 1.05], [20.0, 4.0, 1.0]).is_empty());
        assert!(missed(true, [18.0, 3.8, 0.95], [20.0, 4.0, 1.0]).is_empty());
    }

    #[test]
    fn past_a_limit_of_rule_3_is_missed() {
        assert_eq!(
            missed(false, [22.01, 4.21, 1.06], [20.0, 4.0, 1.0]),
            ["verdict", "failing share", "typical", "worst"]
        );
        // The allowance is for rounding only: a millionth over is over.
        assert_eq!(
            missed(true, [22.000_001, 4.0, 1.0], [20.0, 4.0, 1.0]),
            ["failing share"]
        );
    }

    #[test]
    fn a_typical_ratio_has_at_least_a_twentieth_of_room() {
        // 5% of 0.9 is 0.045, less than 0.05.
        assert!(missed(true, [20.0, 0.95, 1.0], [20.0, 0.9, 1.0]).is_empty());
        assert_eq!(
            missed(true, [20.0, 0.96, 1.0], [20.0, 0.9, 1.0]),
            ["typical"]
        );
        // 5% of 10.0 is 0.5.
        assert!(missed(true, [20.0, 10.5, 1.0], [20.0, 10.0, 1.0]).is_empty());
        assert_eq!(
            missed(true, [20.0, 10.51, 1.0], [20.0, 10.0, 1.0]),
            ["typical"]
        );
    }

    #[test]
    fn shares_of_counts_include_their_limit() {
        // 90% of 240 is 216.
        assert!(at_least(216, 240, 90));
        assert!(!at_least(215, 240, 90));
        // 2% of 250 is 5, and 2% of 720 is 14.4.
        assert!(at_most(5, 250, 2));
        assert!(!at_most(6, 250, 2));
        assert!(at_most(14, 720, 2));
        assert!(!at_most(15, 720, 2));
    }

    #[test]
    fn an_empty_set_never_meets_a_rule() {
        assert!(!at_least(0, 0, 90));
        assert!(!at_most(0, 0, 2));
    }

    #[test]
    fn the_size_classes_are_4_px_either_side_of_64() {
        assert_eq!(size_class(20), SizeClass::Small);
        assert_eq!(size_class(59), SizeClass::Small);
        assert_eq!(size_class(60), SizeClass::Near);
        assert_eq!(size_class(64), SizeClass::Near);
        assert_eq!(size_class(67), SizeClass::Near);
        assert_eq!(size_class(68), SizeClass::Large);
        assert_eq!(size_class(230), SizeClass::Large);
    }
}
