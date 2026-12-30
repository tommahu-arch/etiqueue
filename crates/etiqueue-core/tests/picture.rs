use std::io::Cursor;

use etiqueue_core::{Bitmap, Error, PictureEdit, render_picture};
use image::{ImageFormat, Rgba, RgbaImage};

/// Left half black, right half transparent, twice as wide as high.
fn half() -> Vec<u8> {
    let image = RgbaImage::from_fn(40, 20, |x, _| Rgba([0, 0, 0, if x < 20 { 255 } else { 0 }]));
    png(&image)
}

fn png(image: &RgbaImage) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, ImageFormat::Png).unwrap();
    data.into_inner()
}

fn black(bitmap: &Bitmap) -> usize {
    (0..bitmap.height())
        .flat_map(|y| (0..bitmap.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| bitmap.get(x, y))
        .count()
}

#[test]
fn scales_to_the_tape_and_treats_transparency_as_white() {
    let bitmap = render_picture(&half(), &PictureEdit::default(), 128).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (256, 128));
    assert!(bitmap.get(10, 64) && !bitmap.get(245, 64));
}

#[test]
fn trims_turns_and_inverts() {
    let edit = PictureEdit {
        trim_right: 50,
        ..PictureEdit::default()
    };
    let left = render_picture(&half(), &edit, 128).unwrap();
    assert_eq!((left.width(), black(&left)), (128, 128 * 128));

    let edit = PictureEdit {
        turns: 1,
        invert: true,
        ..PictureEdit::default()
    };
    let turned = render_picture(&half(), &edit, 128).unwrap();
    assert_eq!(turned.width(), 64);
    // The black half went to the top, and inverting made it white.
    assert!(!turned.get(32, 5) && turned.get(32, 120));
}

#[test]
fn dithering_keeps_mid_grey_about_half_black() {
    let grey = png(&RgbaImage::from_pixel(64, 64, Rgba([128, 128, 128, 255])));
    let edit = PictureEdit {
        dither: true,
        ..PictureEdit::default()
    };
    let part = black(&render_picture(&grey, &edit, 64).unwrap()) as f32 / (64.0 * 64.0);
    assert!((0.45..0.55).contains(&part), "{part}");
}

#[test]
fn refuses_what_it_cannot_print() {
    let edit = PictureEdit::default();
    assert!(matches!(
        render_picture(b"<svg/>", &edit, 128),
        Err(Error::PictureType)
    ));
    let gone = PictureEdit {
        trim_left: 60,
        trim_right: 60,
        ..edit
    };
    assert!(matches!(
        render_picture(&half(), &gone, 128),
        Err(Error::Empty)
    ));
    let wide = png(&RgbaImage::new(2000, 2));
    assert!(matches!(
        render_picture(&wide, &edit, 128),
        Err(Error::TooLong(_))
    ));
}
