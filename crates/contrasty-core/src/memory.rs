//! Remember work on the areas of one image.
//!
//! Finding text takes much longer than anything else in a check. A page checks
//! again after every edit, and an edit changes one area, so the others can be
//! answered from memory. The answers are the same either way.

use crate::flat::{Checked, FlatArea, FlatConfig};
use crate::report::AreaBox;

/// How many answers of each kind are kept. The oldest goes first.
const KEPT: usize = 64;

/// Some text and the colour it was followed from, if clear.
pub(crate) type Followed = Option<(Vec<bool>, [u8; 3])>;

/// What stands out in an area.
#[derive(Clone)]
pub(crate) struct StandingOut {
    /// All of it.
    pub(crate) everything: Followed,
    /// The one colour that looks like letters, when not all of it does.
    pub(crate) letters_only: Followed,
    /// The colour of the one line of letters, when it has a drop shadow.
    pub(crate) shadowed: Option<[u8; 3]>,
    /// The commonest colour, when a little was dropped and the rest is a line of
    /// letters. Not a clear answer, and `None` when one of the others is.
    pub(crate) mostly_letters: Option<[u8; 3]>,
}

/// Answers about the areas of one image.
///
/// Start with [`AreaMemory::default`] and use a new one for every image: the
/// answers do not say which image they are about.
#[derive(Default)]
pub struct AreaMemory {
    pub(crate) standing_out: Recent<(AreaBox, u8), StandingOut>,
    pub(crate) checked: Recent<(FlatArea, FlatConfig), Option<Checked>>,
}

/// The most recent answers, each with its question.
pub(crate) struct Recent<Q, A>(Vec<(Q, A)>);

impl<Q, A> Default for Recent<Q, A> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Q: PartialEq, A: Clone> Recent<Q, A> {
    pub(crate) fn get(&self, question: &Q) -> Option<A> {
        (self.0.iter())
            .find(|(asked, _)| asked == question)
            .map(|(_, answer)| answer.clone())
    }

    pub(crate) fn keep(&mut self, question: Q, answer: A) {
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        self.0.push((question, answer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_answers_are_found_and_the_oldest_is_dropped() {
        let mut recent = Recent::default();
        for question in 0..KEPT {
            recent.keep(question, question * 10);
        }
        assert_eq!(recent.get(&0), Some(0));
        assert_eq!(recent.get(&63), Some(630));
        assert_eq!(recent.get(&64), None);

        recent.keep(64, 640);
        assert_eq!(recent.get(&0), None);
        assert_eq!(recent.get(&1), Some(10));
        assert_eq!(recent.get(&64), Some(640));
    }
}
