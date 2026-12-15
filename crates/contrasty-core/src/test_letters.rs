//! Block letters that tests draw, so the right answer is known exactly.

/// The letters L, I, F and T with strokes 8 thick and 40 high.
pub(crate) fn lift(x: usize, y: usize) -> bool {
    let Some(y) = y.checked_sub(10).filter(|&y| y < 40) else {
        return false;
    };
    let within = |left: usize, width: usize| (left..left + width).contains(&x);
    within(10, 8)
        || (within(10, 26) && y >= 32)
        || within(46, 8)
        || within(64, 8)
        || (within(64, 26) && (y < 8 || (16..24).contains(&y)))
        || (within(100, 30) && y < 8)
        || within(111, 8)
}
