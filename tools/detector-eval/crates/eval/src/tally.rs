//! The words of the registered thin text experiment ("Fixes for thin text" in
//! `docs/DETECTOR-EVAL.md`): which verdicts and estimated colours are right or
//! wrong, and how many there are of each.

use std::collections::BTreeMap;

use anyhow::Result;
use contrasty_core::report::AreaBox;
use contrasty_core::{
    AreaMemory, FlatArea, FlatConfig, Frame, Rgb8, TextColourConfidence, check_flat_again,
    estimate_area_colour, hex_colour,
};
use serde::Serialize;

/// The true verdict is FAIL when more of the true background than this fails.
const MAX_FAILING_PCT: f64 = 5.0;
/// A colour is right when every channel is at most this far off.
const RIGHT_COLOUR: u8 = 16;

pub(crate) const RIGHT_PASS: &str = "right PASS";
pub(crate) const RIGHT_FAIL: &str = "right FAIL";
pub(crate) const WRONG_PASS: &str = "wrong PASS";
pub(crate) const WRONG_FAIL: &str = "wrong FAIL";
const CANNOT_CONFIRM: &str = "can't confirm";
/// A FAIL on hidden letters that is over the limit only through the visible ones.
const WRONG_REASON: &str = "right, wrong why";
const CAUTIOUS: &str = "cautious";
pub(crate) const RIGHT_HIGH: &str = "right High";
pub(crate) const WRONG_HIGH: &str = "wrong High";
const HIGH_NOT_JUDGED: &str = "High, not judged";
pub(crate) const LOW: &str = "Low";
pub(crate) const NO_COLOUR: &str = "none";

const VERDICTS: [&str; 7] = [
    RIGHT_PASS,
    RIGHT_FAIL,
    WRONG_PASS,
    WRONG_FAIL,
    CANNOT_CONFIRM,
    WRONG_REASON,
    CAUTIOUS,
];
const COLOURS: [&str; 5] = [RIGHT_HIGH, WRONG_HIGH, HIGH_NOT_JUDGED, LOW, NO_COLOUR];

/// A verdict of the app next to the share of the true background that fails.
pub(crate) fn outcome(status: &str, truly_failing_pct: f64) -> &'static str {
    match (status, truly_failing_pct > MAX_FAILING_PCT) {
        ("pass", false) => RIGHT_PASS,
        ("pass", true) => WRONG_PASS,
        ("fail", true) => RIGHT_FAIL,
        ("fail", false) => WRONG_FAIL,
        _ => CANNOT_CONFIRM,
    }
}

/// A verdict on a box where a patch hides letters, so that FAIL is the truth ("Hidden
/// letters" in `docs/DETECTOR-EVAL.md`). `without_joined` is the failing share when the
/// visible letters joined to the patch are not counted. `cautious` is a typed colour with the
/// reason that letters may be hidden.
pub(crate) fn hidden_letters_outcome(
    status: &str,
    without_joined: f64,
    cautious: bool,
) -> &'static str {
    match status {
        "pass" => WRONG_PASS,
        "fail" if without_joined > MAX_FAILING_PCT => RIGHT_FAIL,
        "fail" => WRONG_REASON,
        _ if cautious => CAUTIOUS,
        _ => CANNOT_CONFIRM,
    }
}

/// An estimated colour next to the colour of the text. Only High is filled in by the page.
pub(crate) fn answer(
    confidence: TextColourConfidence,
    colour: Option<Rgb8>,
    truth: Rgb8,
) -> &'static str {
    match (confidence, colour) {
        (TextColourConfidence::High, Some(colour)) if off(colour, truth) <= RIGHT_COLOUR => {
            RIGHT_HIGH
        }
        (TextColourConfidence::High, _) => WRONG_HIGH,
        (TextColourConfidence::Low, _) => LOW,
        _ => NO_COLOUR,
    }
}

/// The same for gradient text, which has no single colour: its High is as good as its verdict.
pub(crate) fn gradient_answer(answer: &'static str, outcome: Option<&str>) -> &'static str {
    match outcome {
        Some(RIGHT_PASS | RIGHT_FAIL) => RIGHT_HIGH,
        Some(WRONG_PASS | WRONG_FAIL) => WRONG_HIGH,
        Some(_) => HIGH_NOT_JUDGED,
        None => answer,
    }
}

/// The largest difference between two colours in any one channel.
fn off(a: Rgb8, b: Rgb8) -> u8 {
    (a.r.abs_diff(b.r))
        .max(a.g.abs_diff(b.g))
        .max(a.b.abs_diff(b.b))
}

#[derive(Debug, Serialize)]
pub(crate) struct Verdict {
    pub(crate) status: &'static str,
    pub(crate) reason: Option<String>,
    pub(crate) typical: f64,
    pub(crate) worst: f64,
    pub(crate) failing_pct: f64,
}

/// What the page does with an area that nobody gave a colour.
#[derive(Debug, Serialize)]
pub(crate) struct Estimated {
    pub(crate) colour: Option<String>,
    /// Against one colour, also for gradient text.
    pub(crate) answer: &'static str,
    pub(crate) suggestions: Vec<String>,
    /// Only a High colour is measured.
    pub(crate) verdict: Option<Verdict>,
}

/// `memory` is the one the typed colour was checked with, so that the text is found once.
pub(crate) fn estimated(
    frame: &Frame,
    area: AreaBox,
    truth: Rgb8,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Result<Estimated> {
    let found = estimate_area_colour(frame, area, memory)?;
    let verdict = match (found.confidence, found.colour) {
        (TextColourConfidence::High, Some(colour)) => {
            let mut flat = FlatArea::new(area.x, area.y, area.width, area.height, colour);
            flat.estimated = true;
            let result = check_flat_again(frame, &[flat], config, memory)?;
            let f = &result.areas[0].finding;
            Some(Verdict {
                status: f.status.label(),
                reason: f.reason.map(|r| format!("{r:?}")),
                typical: f.median_ratio,
                worst: f.worst_ratio,
                failing_pct: f.failing_pct,
            })
        }
        _ => None,
    };
    Ok(Estimated {
        colour: found.colour.map(hex_colour),
        answer: answer(found.confidence, found.colour, truth),
        suggestions: (found.candidates.iter())
            .map(|c| hex_colour(c.colour))
            .collect(),
        verdict,
    })
}

/// How many there are of each answer, per row.
#[derive(Debug, Default)]
pub(crate) struct Tally(BTreeMap<String, BTreeMap<&'static str, usize>>);

impl Tally {
    pub(crate) fn add(&mut self, row: &str, what: &'static str) {
        *(self.0.entry(row.to_string()).or_default())
            .entry(what)
            .or_default() += 1;
    }

    pub(crate) fn count(&self, row: &str, what: &str) -> usize {
        (self.0.get(row).and_then(|counts| counts.get(what)))
            .copied()
            .unwrap_or(0)
    }

    /// Print the verdicts and the colours as two tables.
    pub(crate) fn print(&self) {
        for columns in [&VERDICTS[..], &COLOURS[..]] {
            let rows: Vec<&String> = (self.0.keys())
                .filter(|row| columns.iter().any(|what| self.count(row, what) > 0))
                .collect();
            if rows.is_empty() {
                continue;
            }
            println!(
                "\n{:30} {}",
                "",
                (columns.iter())
                    .map(|c| format!("{c:>17}"))
                    .collect::<String>()
            );
            for row in rows {
                let counts: String = (columns.iter())
                    .map(|what| format!("{:>17}", self.count(row, what)))
                    .collect();
                println!("{row:30} {counts}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_is_right_by_the_true_failing_share() {
        // Exactly 5% still passes.
        assert_eq!(outcome("pass", 5.0), RIGHT_PASS);
        assert_eq!(outcome("pass", 5.01), WRONG_PASS);
        assert_eq!(outcome("fail", 5.0), WRONG_FAIL);
        assert_eq!(outcome("fail", 5.01), RIGHT_FAIL);
        assert_eq!(outcome("unverified", 5.01), CANNOT_CONFIRM);
        assert_eq!(outcome("unverified", 0.0), CANNOT_CONFIRM);
    }

    #[test]
    fn a_fail_is_right_where_letters_are_hidden() {
        assert_eq!(hidden_letters_outcome("fail", 5.01, false), RIGHT_FAIL);
        // Exactly 5% would still pass, so only the visible letters made it fail.
        assert_eq!(hidden_letters_outcome("fail", 5.0, false), WRONG_REASON);
        assert_eq!(hidden_letters_outcome("pass", 0.0, false), WRONG_PASS);
        assert_eq!(hidden_letters_outcome("unverified", 9.0, true), CAUTIOUS);
        assert_eq!(
            hidden_letters_outcome("unverified", 9.0, false),
            CANNOT_CONFIRM
        );
    }

    #[test]
    fn a_colour_is_right_within_16_in_every_channel() {
        use TextColourConfidence::{High, Low, None as Nothing};
        let truth = Rgb8::new(100, 100, 100);
        let at = |blue| Some(Rgb8::new(100, 84, blue));
        assert_eq!(answer(High, at(116), truth), RIGHT_HIGH);
        assert_eq!(answer(High, at(117), truth), WRONG_HIGH);
        assert_eq!(answer(High, at(83), truth), WRONG_HIGH);
        assert_eq!(answer(Low, at(100), truth), LOW);
        assert_eq!(answer(Nothing, None, truth), NO_COLOUR);
    }

    #[test]
    fn a_gradient_is_judged_by_its_verdict() {
        assert_eq!(gradient_answer(WRONG_HIGH, Some(RIGHT_FAIL)), RIGHT_HIGH);
        assert_eq!(gradient_answer(RIGHT_HIGH, Some(WRONG_PASS)), WRONG_HIGH);
        assert_eq!(
            gradient_answer(RIGHT_HIGH, Some(CANNOT_CONFIRM)),
            HIGH_NOT_JUDGED
        );
        assert_eq!(gradient_answer(LOW, None), LOW);
    }

    #[test]
    fn answers_are_counted_per_row() {
        let mut tally = Tally::default();
        tally.add("typed", RIGHT_PASS);
        tally.add("typed", RIGHT_PASS);
        tally.add("estimated", RIGHT_PASS);
        assert_eq!(tally.count("typed", RIGHT_PASS), 2);
        assert_eq!(tally.count("estimated", RIGHT_PASS), 1);
        assert_eq!(tally.count("typed", WRONG_PASS), 0);
    }
}
