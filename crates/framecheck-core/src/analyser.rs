//! The shared analyser abstraction.
//!
//! Analysers are stateful: flash detection needs a sliding window, and contrast
//! accumulates per-frame findings. The pipeline drives them frame by frame and
//! then calls [`Analyser::finish`].

use crate::contrast::ContrastFinding;
use crate::frame::Frame;

/// A single result produced by an analyser.
///
/// Kept as an enum so different analysers can share one timeline. Flash
/// findings arrive in a later slice.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Finding {
    Contrast(ContrastFinding),
}

/// A stateful per-frame analyser.
///
/// `process` is called once per frame and may produce a finding; `finish` is
/// called once at the end and returns everything accumulated.
pub trait Analyser {
    fn process(&mut self, frame: &Frame) -> Option<Finding>;
    fn finish(&mut self) -> Vec<Finding>;
}
