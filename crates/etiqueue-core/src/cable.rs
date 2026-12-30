//! Labels for cables, sized from the cable's diameter.

use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::{Bitmap, DPI, Error, Font, Tape, TextStyle};

/// Extra tape so that a wrapped label overlaps itself.
const OVERLAP_MM: f32 = 5.0;
/// Smaller text than this can hardly be read.
const MIN_TEXT_PX: u32 = 14;

/// How a label is arranged along the tape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Plain,
    /// For thin cables: text reading along the cable, repeated around it.
    Wrap { diameter_mm: f32 },
    /// For thick cables: the text, a gap around the cable, the text again.
    Flag { diameter_mm: f32 },
}

impl Layout {
    pub const DIAMETERS_MM: std::ops::RangeInclusive<f32> = 2.0..=30.0;

    pub fn diameter_mm(self) -> Option<f32> {
        match self {
            Self::Plain => None,
            Self::Wrap { diameter_mm } | Self::Flag { diameter_mm } => Some(diameter_mm),
        }
    }
}

fn mm_to_px(mm: f32) -> u32 {
    (mm * DPI / 25.4).round() as u32
}

/// The blank part of a flag, which goes around the cable.
pub fn flag_gap_px(diameter_mm: f32) -> u32 {
    mm_to_px(PI * diameter_mm)
}

/// The length of tape that goes once around the cable, and overlaps.
pub fn wrap_length_px(diameter_mm: f32) -> u32 {
    mm_to_px(PI * diameter_mm + OVERLAP_MM)
}

/// Turns a quarter clockwise, so that text runs across the tape.
fn turn(bitmap: &Bitmap) -> Bitmap {
    let mut turned = Bitmap::new(bitmap.height(), bitmap.width());
    for y in 0..bitmap.height() {
        for x in 0..bitmap.width() {
            turned.set(bitmap.height() - 1 - y, x, bitmap.get(x, y));
        }
    }
    turned
}

/// The text of a wrap-around label, before it is turned, and the height it
/// came out at. Its longest line must fit across the tape.
fn fitted(
    font: &mut Font,
    text: &str,
    height_px: u32,
    tape: &Tape,
) -> Result<(u32, Bitmap), Error> {
    let across = tape.printable_px;
    let mut height = height_px.min(across);
    loop {
        let style = TextStyle {
            height_px: height,
            // Only typed line breaks: wrapped lines would become tiny.
            wrap_px: 100_000.0,
            ..TextStyle::default()
        };
        let ink = font.render(text, &style)?;
        if ink.width() <= across {
            return Ok((height, ink));
        }
        let smaller = (u64::from(height) * u64::from(across) / u64::from(ink.width())) as u32;
        height = smaller.min(height - 1);
        if height < MIN_TEXT_PX {
            return Err(Error::TooLongToWrap);
        }
    }
}

/// The text height a wrap-around label would use: `height_px`, or less if
/// the text has to shrink. A series uses the smallest, so its labels match.
pub fn wrap_text_height(
    font: &mut Font,
    text: &str,
    height_px: u32,
    tape: &Tape,
) -> Result<u32, Error> {
    Ok(fitted(font, text, height_px, tape)?.0)
}

/// A wrap-around label. The text runs across the tape, and larger text than
/// fits is scaled down.
pub fn wrap_label(
    font: &mut Font,
    text: &str,
    height_px: u32,
    diameter_mm: f32,
    tape: &Tape,
) -> Result<Bitmap, Error> {
    let across = tape.printable_px;
    let (_, ink) = fitted(font, text, height_px, tape)?;
    let line = turn(&ink);

    let length = wrap_length_px(diameter_mm).max(line.width());
    let gap = (line.width() / 2).max(8);
    let count = (length + gap) / (line.width() + gap);
    let mut label = Bitmap::new(length, across);
    let top = across.saturating_sub(line.height()) / 2;
    for i in 0..count.max(1) {
        let left = if count < 2 {
            (length - line.width()) / 2
        } else {
            i * (length - line.width()) / (count - 1)
        };
        label.paste(&line, left, top);
    }
    Ok(label)
}
