//! What the finder saw in an area, for `flat_probe.rs`. Changes nothing.

use super::*;

/// The share of a part of the text that is outside the area, from which it
/// counts as cut (branch `neighbour-text-check-draft`).
const CUT_SHARE: f64 = 0.10;

/// How much of the text may belong to another line: the check of December.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Neighbour {
    Absent,
    /// Whole letters, and cut ones of another colour. Stops a fail.
    Beside,
    /// Mostly cut letters. Stops both.
    Mostly,
}

/// A connected part of the text: its pixels in and outside the area.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Part {
    pub inside: usize,
    pub outside: usize,
    pub colour: [u8; 3],
}

impl Part {
    pub fn is_cut(&self) -> bool {
        self.outside as f64 >= CUT_SHARE * (self.inside + self.outside) as f64
    }
}

/// What the finder makes of the image alone.
pub struct Seen {
    /// The text with the margin round the area, when it was found.
    pub(crate) text: Option<Vec<bool>>,
    /// Some shape was dropped as "not a letter".
    pub(crate) rejected: bool,
    /// The rest of what stands out was dropped, one colour was kept.
    pub(crate) one_line_kept: bool,
}

/// [`TextFinder::in_image`] without an estimate, with the text of the margin.
pub(crate) fn seen(finder: &TextFinder, memory: &mut AreaMemory) -> Seen {
    let nothing = Seen {
        text: None,
        rejected: false,
        one_line_kept: false,
    };
    let standing_out = finder.what_stands_out(memory);
    let Some((text, _)) = standing_out.everything else {
        return nothing;
    };
    if finder.check_outline(&text).is_err() {
        return nothing;
    }
    let Ok(letters) = finder.letters(text) else {
        return nothing;
    };
    if !letters.rejected {
        return found(finder, letters, false);
    }
    match standing_out.letters_only.map(|(text, _)| finder.letters(text)) {
        Some(Ok(letters)) => found(finder, letters, true),
        _ => Seen {
            rejected: true,
            ..nothing
        },
    }
}

fn found(finder: &TextFinder, letters: Letters, one_line_kept: bool) -> Seen {
    // As `describe` does: in text of one colour a change inside is no gradient.
    let one_colour = finder.text_colours(&letters.text).is_none();
    Seen {
        rejected: letters.rejected || (letters.steep && one_colour),
        text: Some(letters.text),
        one_line_kept,
    }
}

/// Everything that continues one colour, with the margin.
pub(crate) fn text_of(finder: &TextFinder, colour: Rgb8) -> Vec<bool> {
    let text = finder.continue_from(bytes(colour));
    match finder.letters(text.clone()) {
        Ok(letters) => letters.text,
        Err(_) => text,
    }
}

/// The parts of the text in the area, as the check of December splits them.
pub(crate) fn parts(finder: &TextFinder, text: &[bool]) -> Vec<Part> {
    let grid = &finder.grid;
    let not_text: Vec<bool> = text.iter().map(|is_text| !is_text).collect();
    (grid.similar_groups(&not_text, JUMP).into_iter())
        .filter_map(|part| {
            let inside = (part.iter())
                .filter(|&&index| finder.area.contains(grid.position(index)))
                .count();
            if part.len() < MIN_SHAPE_PIXELS || inside == 0 {
                return None;
            }
            Some(Part {
                inside,
                outside: part.len() - inside,
                colour: grid.median(part.iter().copied())?,
            })
        })
        .collect()
}

/// The check of December with its limit of 10%.
pub(crate) fn neighbour(parts: &[Part]) -> Neighbour {
    let (cut, whole): (Vec<Part>, Vec<Part>) = parts.iter().partition(|part| part.is_cut());
    let size = |parts: &[Part]| parts.iter().map(|part| part.inside).sum::<usize>();
    if size(&cut) > size(&whole) {
        return Neighbour::Mostly;
    }
    let other: Vec<Part> = (cut.into_iter())
        .filter(|cut| (whole.iter()).all(|part| distance(cut.colour, part.colour) > STANDS_OUT))
        .collect();
    if size(&other) >= MIN_SHAPE_PIXELS {
        Neighbour::Beside
    } else {
        Neighbour::Absent
    }
}

/// The text inside the area, row by row.
pub(crate) fn in_area(finder: &TextFinder, text: &[bool]) -> Vec<bool> {
    (finder.grid.within(finder.area))
        .map(|index| text[index])
        .collect()
}

/// The height of the tallest shape, inside the area only.
pub(crate) fn tallest(finder: &TextFinder, text: &[bool]) -> usize {
    let mut inside = vec![false; text.len()];
    for index in finder.grid.within(finder.area) {
        inside[index] = text[index];
    }
    (finder.grid.shapes(&inside).iter())
        .filter_map(|shape| finder.grid.bounds(shape))
        .map(|bounds| bounds.height())
        .max()
        .unwrap_or(0)
}

/// The rows left empty above and below the text, as shares of the area's height.
pub(crate) fn empty_strips(finder: &TextFinder, text: &[bool]) -> [f64; 2] {
    let area = finder.area;
    let inside: Vec<usize> = (finder.grid.within(area))
        .filter(|&index| text[index])
        .collect();
    let Some(bounds) = finder.grid.bounds(&inside) else {
        return [1.0, 1.0];
    };
    let height = area.height() as f64;
    [
        (bounds.top - area.top) as f64 / height,
        (area.bottom - bounds.bottom) as f64 / height,
    ]
}

/// Whether the finder thinks that text of this colour is outlined.
pub(crate) fn looks_outlined(finder: &TextFinder, colour: Rgb8, memory: &mut AreaMemory) -> bool {
    finder.in_image(Some(colour), memory).err() == Some(NotFound::LooksOutlined)
}

/// For text that is two lines, whether a row between their middle rows has none of the
/// text ("Two lines in one box" in `docs/DETECTOR-EVAL.md`).
pub(crate) fn empty_band(finder: &TextFinder, memory: &mut AreaMemory) -> Option<bool> {
    let text = seen(finder, memory).text?;
    let [a, b] = finder.two_lines(&text)?;
    let between = *a.end().min(b.end()) + 1..*a.start().max(b.start());
    let area = finder.area;
    let has_text = |y: usize| {
        (area.left..=area.right).any(|x| text[y * finder.grid.width + x])
    };
    Some(between.into_iter().any(|y| !has_text(y)))
}
