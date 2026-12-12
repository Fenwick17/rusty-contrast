//! Dominant-colour palette for flat-graphic detection.
//!
//! This module is pure and WASM-safe: it reads a [`Frame`] and returns a
//! [`Palette`]. It is the first building block for automatic text detection on
//! flat graphics (Slice 5c.1), so it is deterministic and free of IO.
//!
//! # Algorithm
//!
//! 1. Alpha is ignored: every pixel is treated as opaque RGB. The image is
//!    assumed to be a flattened graphic, where transparency has already been
//!    composited by the producer.
//! 2. Each pixel is quantised to four bits per channel, giving
//!    [`BUCKET_COUNT`] (4096) buckets. The representative colour of a bucket is
//!    the most common exact colour inside it; ties keep the lowest colour value.
//! 3. Buckets that are neighbours (Chebyshev distance 1 in bucket space) are
//!    merged into the heavier bucket, greedily in descending count order. This
//!    counts a colour split by JPEG noise across adjacent buckets once.
//! 4. The merged colours are sorted by pixel count descending, with ties broken
//!    by colour value ascending, so the output is fully deterministic.
//! 5. Up to `max_colours` colours are returned, each covering at least the
//!    requested minimum share. [`dominant_colours`] uses [`MIN_SHARE`] (0.1
//!    percent); [`dominant_colours_with_min_share`] lets a caller such as text
//!    detection ask for smaller colours.
//!
//! [`Palette::flat_graphic`] is true when the top [`FLAT_TOP_COLOURS`] merged
//! colours cover at least [`FLAT_COVERAGE_THRESHOLD`] of the pixels. The
//! threshold is chosen from generated fixtures; see `docs/DECISIONS.md`.

use crate::color::Rgb8;
use crate::frame::Frame;

/// Bits kept per channel when quantising a pixel into a colour bucket.
pub const BUCKET_BITS: u32 = 4;

/// Number of buckets along one channel (`2^BUCKET_BITS`).
pub const BUCKETS_PER_CHANNEL: usize = 1 << BUCKET_BITS;

/// Total number of colour buckets (`16^3 = 4096`).
pub const BUCKET_COUNT: usize = BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL;

/// The smallest share a colour returned by [`dominant_colours`] may have:
/// 0.1 percent. [`dominant_colours_with_min_share`] can use a smaller value.
pub const MIN_SHARE: f64 = 0.001;

/// How many merged colours the flat-graphic check considers.
pub const FLAT_TOP_COLOURS: usize = 16;

/// The share of pixels the top [`FLAT_TOP_COLOURS`] colours must cover for an
/// image to count as a flat graphic.
///
/// Chosen from the fixture table in `docs/DECISIONS.md`: flat graphics saved as
/// PNG or JPEG cover at least 99 percent, while the gradient and photo-like
/// fixtures cover well under 70 percent.
pub const FLAT_COVERAGE_THRESHOLD: f64 = 0.70;

/// One colour in a [`Palette`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DominantColour {
    /// The representative exact colour of the merged bucket.
    pub colour: Rgb8,
    /// Number of pixels in the merged bucket.
    pub pixel_count: u64,
    /// `pixel_count` divided by the total number of pixels in the frame.
    pub share: f64,
}

/// The dominant colours of one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Returned colours, sorted by `pixel_count` descending, then colour value
    /// ascending. Each has a share of at least the requested minimum share.
    pub colours: Vec<DominantColour>,
    /// Combined share of the returned colours.
    pub top_share: f64,
    /// Whether the image looks like a flat graphic rather than a photograph.
    pub flat_graphic: bool,
}

/// Find the dominant colours of a frame.
///
/// This is [`dominant_colours_with_min_share`] with [`MIN_SHARE`] (0.1 percent).
///
/// Alpha is ignored and every pixel is treated as opaque RGB. The result is
/// deterministic: the same frame and `max_colours` always produce the same
/// palette.
///
/// `max_colours` limits the number of returned colours; `0` returns an empty
/// `colours` list but still computes [`Palette::flat_graphic`].
#[must_use]
pub fn dominant_colours(frame: &Frame, max_colours: usize) -> Palette {
    dominant_colours_with_min_share(frame, max_colours, MIN_SHARE)
}

/// Find the dominant colours of a frame, keeping colours that cover at least
/// `min_share` of the pixels.
///
/// [`dominant_colours`] is this function with [`MIN_SHARE`] (0.1 percent).
/// Automatic text detection calls it with a much smaller minimum so that small
/// text is not dropped before it can be considered. The flat-graphic check is
/// computed the same way regardless of `min_share`.
///
/// Alpha is ignored and every pixel is treated as opaque RGB. The result is
/// deterministic: the same frame, `max_colours` and `min_share` always produce
/// the same palette.
///
/// `max_colours` limits the number of returned colours; `0` returns an empty
/// `colours` list but still computes [`Palette::flat_graphic`].
#[must_use]
pub fn dominant_colours_with_min_share(
    frame: &Frame,
    max_colours: usize,
    min_share: f64,
) -> Palette {
    let total = u64::from(frame.width()) * u64::from(frame.height());

    // Count exact colours first. The counts are ordered by packed RGB, which
    // makes the representative tie-break deterministic.
    let (pixels, remainder) = frame.rgba().as_chunks::<4>();
    debug_assert!(remainder.is_empty());
    let mut packed: Vec<u32> = pixels
        .iter()
        .map(|pixel| pack(pixel[0], pixel[1], pixel[2]))
        .collect();
    let exact = count_colours(&mut packed);

    // Aggregate exact colours into buckets and pick each bucket's
    // representative. Iterating in ascending packed order means a tie keeps the
    // lowest colour value.
    let mut bucket_counts = [0u64; BUCKET_COUNT];
    let mut bucket_rep = [0u32; BUCKET_COUNT];
    let mut bucket_rep_count = [0u64; BUCKET_COUNT];
    for (packed, count) in exact {
        let bucket = bucket_index(packed);
        bucket_counts[bucket] += count;
        if count > bucket_rep_count[bucket] {
            bucket_rep_count[bucket] = count;
            bucket_rep[bucket] = packed;
        }
    }

    // Merge neighbouring buckets into the heavier bucket, greedily in
    // descending count order. Ties are broken by bucket index so the result is
    // deterministic.
    let mut order: Vec<usize> = (0..BUCKET_COUNT)
        .filter(|&bucket| bucket_counts[bucket] != 0)
        .collect();
    order.sort_by(|&a, &b| bucket_counts[b].cmp(&bucket_counts[a]).then(a.cmp(&b)));

    let mut absorbed = [false; BUCKET_COUNT];
    for &head in &order {
        if absorbed[head] {
            continue;
        }
        let (r, g, b) = bucket_coords(head);
        for dr in -1i32..=1 {
            for dg in -1i32..=1 {
                for db in -1i32..=1 {
                    if dr == 0 && dg == 0 && db == 0 {
                        continue;
                    }
                    let nr = r as i32 + dr;
                    let ng = g as i32 + dg;
                    let nb = b as i32 + db;
                    if !(0..BUCKETS_PER_CHANNEL as i32).contains(&nr)
                        || !(0..BUCKETS_PER_CHANNEL as i32).contains(&ng)
                        || !(0..BUCKETS_PER_CHANNEL as i32).contains(&nb)
                    {
                        continue;
                    }
                    let neighbour = (nr as usize) * BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL
                        + (ng as usize) * BUCKETS_PER_CHANNEL
                        + nb as usize;
                    if !absorbed[neighbour] {
                        bucket_counts[head] += bucket_counts[neighbour];
                        absorbed[neighbour] = true;
                    }
                }
            }
        }
    }

    // Collect the surviving merged groups, sorted by count descending and then
    // by colour value ascending.
    let mut groups: Vec<(u32, u64)> = (0..BUCKET_COUNT)
        .filter(|&bucket| bucket_counts[bucket] != 0 && !absorbed[bucket])
        .map(|bucket| (bucket_rep[bucket], bucket_counts[bucket]))
        .collect();
    groups.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let flat_coverage: u64 = groups
        .iter()
        .take(FLAT_TOP_COLOURS)
        .map(|&(_, count)| count)
        .sum();
    let flat_graphic = (flat_coverage as f64 / total as f64) >= FLAT_COVERAGE_THRESHOLD;

    let colours: Vec<DominantColour> = groups
        .iter()
        .filter(|&&(_, count)| (count as f64 / total as f64) >= min_share)
        .take(max_colours)
        .map(|&(packed, count)| DominantColour {
            colour: unpack(packed),
            pixel_count: count,
            share: count as f64 / total as f64,
        })
        .collect();
    let top_share = colours.iter().map(|colour| colour.share).sum();

    Palette {
        colours,
        top_share,
        flat_graphic,
    }
}

/// Count each packed colour, ordered by ascending packed value.
///
/// Sorts `packed` in place: a sort and a scan are much faster than a map
/// lookup for every pixel of a large image.
pub(crate) fn count_colours(packed: &mut [u32]) -> Vec<(u32, u64)> {
    packed.sort_unstable();
    packed
        .chunk_by(|a, b| a == b)
        .map(|run| (run[0], run.len() as u64))
        .collect()
}

/// Pack an RGB triple into `0x00rrggbb`.
pub(crate) const fn pack(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) + ((g as u32) << 8) + b as u32
}

/// Unpack `0x00rrggbb` into an [`Rgb8`].
pub(crate) const fn unpack(packed: u32) -> Rgb8 {
    Rgb8::new((packed >> 16) as u8, (packed >> 8) as u8, packed as u8)
}

/// The bucket index of a packed colour: four bits per channel.
const fn bucket_index(packed: u32) -> usize {
    let r = (packed >> 16) & 0xff;
    let g = (packed >> 8) & 0xff;
    let b = packed & 0xff;
    ((r >> BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL
        + ((g >> BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL
        + (b >> BUCKET_BITS) as usize
}

/// The `(r, g, b)` bucket coordinates of a bucket index.
const fn bucket_coords(index: usize) -> (usize, usize, usize) {
    (
        index / (BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL),
        (index / BUCKETS_PER_CHANNEL) % BUCKETS_PER_CHANNEL,
        index % BUCKETS_PER_CHANNEL,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_colours_counts_each_colour_in_ascending_order() {
        let mut packed = [0x0000ff, 0xff0000, 0x000001, 0xff0000, 0x0000ff, 0xff0000];
        assert_eq!(
            count_colours(&mut packed),
            [(0x000001, 1), (0x0000ff, 2), (0xff0000, 3)]
        );
        assert_eq!(count_colours(&mut []), []);
    }
    use proptest::prelude::*;

    /// Build a frame from a list of opaque RGB colours, row-major.
    fn frame_from_colours(width: u32, height: u32, colours: &[Rgb8]) -> Vec<u8> {
        assert_eq!(colours.len(), (width * height) as usize);
        colours
            .iter()
            .flat_map(|colour| [colour.r, colour.g, colour.b, 255])
            .collect()
    }

    fn palette_of(width: u32, height: u32, colours: &[Rgb8], max: usize) -> Palette {
        let buffer = frame_from_colours(width, height, colours);
        let frame = Frame::new(width, height, &buffer, 0.0).expect("valid frame");
        dominant_colours(&frame, max)
    }

    #[test]
    fn two_blocks_have_hand_computed_shares() {
        // 10x10: a 7x10 black block and a 3x10 white block.
        let mut colours = vec![Rgb8::BLACK; 70];
        colours.extend(std::iter::repeat_n(Rgb8::WHITE, 30));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 2);
        assert_eq!(palette.colours[0].colour, Rgb8::BLACK);
        assert_eq!(palette.colours[0].pixel_count, 70);
        assert!((palette.colours[0].share - 0.7).abs() < 1e-12);
        assert_eq!(palette.colours[1].colour, Rgb8::WHITE);
        assert_eq!(palette.colours[1].pixel_count, 30);
        assert!((palette.colours[1].share - 0.3).abs() < 1e-12);
        assert!((palette.top_share - 1.0).abs() < 1e-12);
        assert!(palette.flat_graphic);
    }

    #[test]
    fn equal_counts_are_ordered_by_colour_value() {
        // 10x10: 50 white pixels then 50 black pixels. The counts tie, so the
        // lower colour value (black) comes first.
        let mut colours = vec![Rgb8::WHITE; 50];
        colours.extend(std::iter::repeat_n(Rgb8::BLACK, 50));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 2);
        assert_eq!(palette.colours[0].colour, Rgb8::BLACK);
        assert_eq!(palette.colours[1].colour, Rgb8::WHITE);
        assert!((palette.colours[0].share - 0.5).abs() < 1e-12);
        assert!((palette.colours[1].share - 0.5).abs() < 1e-12);
    }

    #[test]
    fn colours_below_one_tenth_of_a_percent_are_dropped() {
        // 100x100 = 10,000 pixels, so 0.1 percent is exactly 10 pixels.
        let mut ten = vec![Rgb8::BLACK; 9_990];
        ten.extend(std::iter::repeat_n(Rgb8::WHITE, 10));
        let kept = palette_of(100, 100, &ten, 8);
        assert_eq!(kept.colours.len(), 2);
        assert_eq!(kept.colours[1].colour, Rgb8::WHITE);
        assert_eq!(kept.colours[1].pixel_count, 10);
        assert!((kept.colours[1].share - 0.001).abs() < 1e-12);

        let mut nine = vec![Rgb8::BLACK; 9_991];
        nine.extend(std::iter::repeat_n(Rgb8::WHITE, 9));
        let dropped = palette_of(100, 100, &nine, 8);
        assert_eq!(dropped.colours.len(), 1);
        assert_eq!(dropped.colours[0].colour, Rgb8::BLACK);
    }

    #[test]
    fn a_lower_min_share_keeps_smaller_colours() {
        // 100x100 = 10,000 pixels. Nine white pixels are 0.09 percent, below
        // the default 0.1 percent cut-off but above a 0.01 percent minimum.
        let mut colours = vec![Rgb8::BLACK; 9_991];
        colours.extend(std::iter::repeat_n(Rgb8::WHITE, 9));
        let buffer = frame_from_colours(100, 100, &colours);
        let frame = Frame::new(100, 100, &buffer, 0.0).expect("valid frame");

        let default = dominant_colours(&frame, 8);
        assert_eq!(default.colours.len(), 1);

        let lowered = dominant_colours_with_min_share(&frame, 8, 0.0001);
        assert_eq!(lowered.colours.len(), 2);
        assert_eq!(lowered.colours[1].colour, Rgb8::WHITE);
        assert_eq!(lowered.colours[1].pixel_count, 9);
        assert!((lowered.colours[1].share - 0.0009).abs() < 1e-12);
        // The flat-graphic check does not depend on the minimum share.
        assert_eq!(default.flat_graphic, lowered.flat_graphic);
    }

    #[test]
    fn adjacent_buckets_merge_into_the_heavier_bucket() {
        // (0x10, 0x20, 0x30) is bucket (1, 2, 3) and (0x20, 0x30, 0x40) is
        // bucket (2, 3, 4); they are Chebyshev neighbours. The first is heavier,
        // so it absorbs the second and keeps its own representative colour.
        let first = Rgb8::new(0x10, 0x20, 0x30);
        let second = Rgb8::new(0x20, 0x30, 0x40);
        let mut colours = vec![first; 60];
        colours.extend(std::iter::repeat_n(second, 40));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, first);
        assert_eq!(palette.colours[0].pixel_count, 100);
        assert!((palette.colours[0].share - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_bucket_representative_breaks_ties_by_colour_value() {
        // Both colours are in bucket (1, 2, 3) and have equal counts, so the
        // lower exact colour is the representative.
        let lower = Rgb8::new(0x10, 0x20, 0x30);
        let higher = Rgb8::new(0x11, 0x21, 0x31);
        let mut colours = vec![lower; 50];
        colours.extend(std::iter::repeat_n(higher, 50));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, lower);
        assert_eq!(palette.colours[0].pixel_count, 100);
    }

    #[test]
    fn equal_count_neighbours_merge_into_the_lower_bucket() {
        // (0x10, 0x20, 0x30) is bucket (1, 2, 3) and (0x20, 0x30, 0x40) is
        // bucket (2, 3, 4). With equal counts the lower bucket index is
        // processed first, so its representative wins.
        let lower = Rgb8::new(0x10, 0x20, 0x30);
        let higher = Rgb8::new(0x20, 0x30, 0x40);
        let mut colours = vec![lower; 50];
        colours.extend(std::iter::repeat_n(higher, 50));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, lower);
        assert_eq!(palette.colours[0].pixel_count, 100);
    }

    #[test]
    fn a_heavier_bucket_absorbs_a_lower_neighbour() {
        // The heavier bucket (2, 3, 4) must look in the negative direction to
        // find the lighter bucket (1, 2, 3).
        let heavier = Rgb8::new(0x20, 0x30, 0x40);
        let lighter = Rgb8::new(0x10, 0x20, 0x30);
        let mut colours = vec![heavier; 60];
        colours.extend(std::iter::repeat_n(lighter, 40));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, heavier);
        assert_eq!(palette.colours[0].pixel_count, 100);
    }

    #[test]
    fn an_axis_aligned_neighbour_merges() {
        // (0x10, 0x20, 0x30) is bucket (1, 2, 3) and (0x20, 0x20, 0x30) is
        // bucket (2, 2, 3): they differ on one axis only.
        let heavier = Rgb8::new(0x10, 0x20, 0x30);
        let lighter = Rgb8::new(0x20, 0x20, 0x30);
        let mut colours = vec![heavier; 60];
        colours.extend(std::iter::repeat_n(lighter, 40));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, heavier);
        assert_eq!(palette.colours[0].pixel_count, 100);
    }

    #[test]
    fn the_green_channel_selects_a_different_bucket() {
        // The two colours differ only in green, so they must land in different
        // buckets and stay separate.
        let dark = Rgb8::new(0, 0x00, 0);
        let bright = Rgb8::new(0, 0xf0, 0);
        let mut colours = vec![dark; 50];
        colours.extend(std::iter::repeat_n(bright, 50));
        let palette = palette_of(10, 10, &colours, 8);

        assert_eq!(palette.colours.len(), 2);
    }

    #[test]
    fn distant_buckets_do_not_merge() {
        // Black and white are in opposite corners of the bucket cube.
        let mut colours = vec![Rgb8::BLACK; 60];
        colours.extend(std::iter::repeat_n(Rgb8::WHITE, 40));
        let palette = palette_of(10, 10, &colours, 8);
        assert_eq!(palette.colours.len(), 2);
    }

    #[test]
    fn max_colours_limits_the_result() {
        let colours = [Rgb8::BLACK, Rgb8::WHITE, Rgb8::new(255, 0, 0)];
        let mut pixels = vec![colours[0]; 40];
        pixels.extend(std::iter::repeat_n(colours[1], 35));
        pixels.extend(std::iter::repeat_n(colours[2], 25));
        let palette = palette_of(10, 10, &pixels, 2);

        assert_eq!(palette.colours.len(), 2);
        assert_eq!(palette.colours[0].colour, Rgb8::BLACK);
        assert_eq!(palette.colours[1].colour, Rgb8::WHITE);
        assert!((palette.top_share - 0.75).abs() < 1e-12);
    }

    #[test]
    fn a_single_colour_covers_the_whole_image() {
        let palette = palette_of(5, 5, &[Rgb8::new(12, 34, 56); 25], 8);
        assert_eq!(palette.colours.len(), 1);
        assert_eq!(palette.colours[0].colour, Rgb8::new(12, 34, 56));
        assert_eq!(palette.colours[0].pixel_count, 25);
        assert!((palette.colours[0].share - 1.0).abs() < 1e-12);
        assert!((palette.top_share - 1.0).abs() < 1e-12);
        assert!(palette.flat_graphic);
    }

    #[test]
    fn the_same_input_gives_the_same_output() {
        let colours = [
            Rgb8::new(0x10, 0x20, 0x30),
            Rgb8::new(0x20, 0x30, 0x40),
            Rgb8::new(0xf0, 0x10, 0x80),
            Rgb8::new(0x00, 0x00, 0x00),
        ];
        let mut pixels = Vec::new();
        for index in 0..400 {
            pixels.push(colours[index % colours.len()]);
        }
        let first = palette_of(20, 20, &pixels, 8);
        let second = palette_of(20, 20, &pixels, 8);
        assert_eq!(first, second);
    }

    #[test]
    fn a_spread_of_buckets_is_not_a_flat_graphic() {
        // One pixel in every bucket: 16x16x16 = 4096 pixels in a 64x64 frame.
        let mut colours = Vec::with_capacity(BUCKET_COUNT);
        for index in 0..BUCKET_COUNT {
            let (r, g, b) = bucket_coords(index);
            colours.push(Rgb8::new(
                (r * BUCKETS_PER_CHANNEL) as u8,
                (g * BUCKETS_PER_CHANNEL) as u8,
                (b * BUCKETS_PER_CHANNEL) as u8,
            ));
        }
        let palette = palette_of(64, 64, &colours, 8);
        assert!(!palette.flat_graphic);
    }

    #[test]
    fn zero_max_colours_returns_no_colours_but_still_classifies() {
        let palette = palette_of(10, 10, &[Rgb8::BLACK; 100], 0);
        assert!(palette.colours.is_empty());
        assert!((palette.top_share - 0.0).abs() < 1e-12);
        assert!(palette.flat_graphic);
    }

    proptest! {
        #[test]
        fn palette_invariants(
            width in 1u32..20,
            height in 1u32..20,
            pixels in prop::collection::vec(any::<[u8; 4]>(), 1..400),
        ) {
            let count = (width * height) as usize;
            let mut rgba = Vec::with_capacity(count * 4);
            for pixel in pixels.iter().cycle().take(count) {
                rgba.extend_from_slice(pixel);
            }
            let frame = Frame::new(width, height, &rgba, 0.0).expect("valid frame");
            let max_colours = 5;
            let palette = dominant_colours(&frame, max_colours);

            prop_assert!(palette.colours.len() <= max_colours);
            let mut sum = 0.0;
            let mut previous = u64::MAX;
            for colour in &palette.colours {
                prop_assert!((0.0..=1.0).contains(&colour.share));
                prop_assert!(colour.pixel_count <= previous, "order must be non-increasing");
                previous = colour.pixel_count;
                sum += colour.share;
            }
            prop_assert!(sum <= 1.0 + 1e-9, "shares sum to {sum}");
            let counted: u64 = palette.colours.iter().map(|colour| colour.pixel_count).sum();
            prop_assert!(counted <= u64::from(width) * u64::from(height));
            prop_assert!((palette.top_share - sum).abs() <= 1e-9);
        }
    }
}
