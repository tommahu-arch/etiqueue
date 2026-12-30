//! Label model, tapes and rendering.
//!
//! Nothing here touches the web, a database, a printer or the file system:
//! fonts and pictures come in as bytes, so the same code runs in the browser.

mod bitmap;
mod cable;
mod fields;
mod label;
mod picture;
mod series;
mod strip;
mod tape;
mod text;

pub use bitmap::Bitmap;
pub use cable::{Layout, flag_gap_px, wrap_label, wrap_length_px, wrap_text_height};
pub use fields::{fields, fill};
pub use label::{Label, Part};
pub use picture::{PictureEdit, picture_type, render_picture};
pub use series::{MAX_SERIES, series_values};
pub use strip::{MAX_STRIP_PX, Separator, build_strips};
pub use tape::{Tape, TapeList};
pub use text::{Font, TextStyle};

/// Resolution along and across the tape.
pub const DPI: f32 = 180.0;

/// Length in millimetres of `px` printer pixels.
pub fn px_to_mm(px: u32) -> f32 {
    px as f32 * 25.4 / DPI
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the font data holds no usable font")]
    BadFont,
    #[error("the font has no glyph for {0:?}")]
    MissingGlyph(String),
    #[error("pictures must be PNG, JPEG, WebP, GIF or BMP")]
    PictureType,
    #[error("the text is too long to wrap around a cable: shorten it or split the line")]
    TooLongToWrap,
    #[error("there is nothing to print")]
    Empty,
    #[error("a label is {0} px long, more than one print job can hold")]
    TooLong(u32),
    #[error("labels of different heights can't share a strip")]
    HeightMismatch,
    #[error("the tape list is invalid: {0}")]
    TapeList(String),
    #[error("could not encode or decode a PNG: {0}")]
    Png(#[from] image::ImageError),
}
