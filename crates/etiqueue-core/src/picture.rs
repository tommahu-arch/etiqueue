//! Turns an imported picture into black and white at the tape's height.

use std::io::Cursor;

use image::{
    DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits, Luma, imageops,
};
use serde::{Deserialize, Serialize};

use crate::{Bitmap, Error, MAX_STRIP_PX};

/// The longest side an imported picture may have.
const MAX_SIDE: u32 = 12_000;

/// Changes made to a picture. The imported file itself is never altered.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureEdit {
    /// Percent cut off each side, before turning.
    pub trim_left: u8,
    pub trim_top: u8,
    pub trim_right: u8,
    pub trim_bottom: u8,
    /// Quarter turns clockwise.
    pub turns: u8,
    pub invert: bool,
    /// -100 to 100.
    pub contrast: i8,
    /// Dither, for photos. Otherwise a hard threshold, for logos and line art.
    pub dither: bool,
    /// Grey levels below this print black, when not dithering.
    pub threshold: u8,
}

impl Default for PictureEdit {
    fn default() -> Self {
        Self {
            trim_left: 0,
            trim_top: 0,
            trim_right: 0,
            trim_bottom: 0,
            turns: 0,
            invert: false,
            contrast: 0,
            dither: false,
            threshold: 128,
        }
    }
}

/// The media type and file extension, for the formats that can be imported.
pub fn picture_type(data: &[u8]) -> Option<(&'static str, &'static str)> {
    match image::guess_format(data).ok()? {
        ImageFormat::Png => Some(("image/png", "png")),
        ImageFormat::Jpeg => Some(("image/jpeg", "jpg")),
        ImageFormat::WebP => Some(("image/webp", "webp")),
        ImageFormat::Gif => Some(("image/gif", "gif")),
        ImageFormat::Bmp => Some(("image/bmp", "bmp")),
        _ => None,
    }
}

/// Decodes a picture, upright, with transparent areas white.
fn grey(data: &[u8]) -> Result<GrayImage, Error> {
    picture_type(data).ok_or(Error::PictureType)?;
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    // Phones store photos sideways and say so in the file.
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);

    let image = image.into_rgba8();
    Ok(GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0.map(u32::from);
        let luma = (r * 299 + g * 587 + b * 114) / 1000;
        Luma([((luma * a + 255 * (255 - a)) / 255) as u8])
    }))
}

/// Draws the picture `height` pixels high. It is scaled while still grey and
/// only then made black and white.
pub fn render_picture(data: &[u8], edit: &PictureEdit, height: u32) -> Result<Bitmap, Error> {
    let image = grey(data)?;

    let part = |side: u32, percent: u8| side * u32::from(percent.min(100)) / 100;
    let (w, h) = image.dimensions();
    let (left, top) = (part(w, edit.trim_left), part(h, edit.trim_top));
    let width = w.saturating_sub(left + part(w, edit.trim_right));
    let tall = h.saturating_sub(top + part(h, edit.trim_bottom));
    if width == 0 || tall == 0 {
        return Err(Error::Empty);
    }
    let image = imageops::crop_imm(&image, left, top, width, tall).to_image();
    let mut image = match edit.turns % 4 {
        1 => imageops::rotate90(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate270(&image),
        _ => image,
    };
    if edit.contrast != 0 {
        image = imageops::contrast(&image, f32::from(edit.contrast));
    }
    if edit.invert {
        imageops::invert(&mut image);
    }

    let scaled = u64::from(image.width()) * u64::from(height) / u64::from(image.height());
    let scaled = u32::try_from(scaled).unwrap_or(u32::MAX).max(1);
    if scaled > MAX_STRIP_PX {
        return Err(Error::TooLong(scaled));
    }
    let image = imageops::resize(&image, scaled, height, imageops::FilterType::Triangle);
    Ok(if edit.dither {
        dither(&image)
    } else {
        let mut bitmap = Bitmap::new(scaled, height);
        for (x, y, pixel) in image.enumerate_pixels() {
            bitmap.set(x, y, pixel.0[0] < edit.threshold);
        }
        bitmap
    })
}

/// Floyd-Steinberg.
fn dither(image: &GrayImage) -> Bitmap {
    let (width, height) = image.dimensions();
    let mut bitmap = Bitmap::new(width, height);
    // Error carried into this row and the next, with a spare cell at each end.
    let mut here = vec![0i32; width as usize + 2];
    let mut below = here.clone();
    for y in 0..height {
        for x in 0..width {
            let i = x as usize + 1;
            let value = i32::from(image.get_pixel(x, y).0[0]) + here[i] / 16;
            let black = value < 128;
            bitmap.set(x, y, black);
            let error = value - if black { 0 } else { 255 };
            here[i + 1] += error * 7;
            below[i - 1] += error * 3;
            below[i] += error * 5;
            below[i + 1] += error;
        }
        std::mem::swap(&mut here, &mut below);
        below.fill(0);
    }
    bitmap
}
