use std::io::Cursor;

use image::{GrayImage, ImageFormat, Luma};

use crate::Error;

/// A monochrome image, exactly as it is printed.
/// `x` runs along the tape and `y` across it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: u32,
    height: u32,
    black: Vec<bool>,
}

impl Bitmap {
    /// A white bitmap.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            black: vec![false; width as usize * height as usize],
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Whether a pixel is black. Outside the bitmap everything is white.
    pub fn get(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height && self.black[self.index(x, y)]
    }

    /// Sets a pixel. Positions outside the bitmap are ignored.
    pub fn set(&mut self, x: u32, y: u32, black: bool) {
        if x < self.width && y < self.height {
            let i = self.index(x, y);
            self.black[i] = black;
        }
    }

    fn index(&self, x: u32, y: u32) -> usize {
        y as usize * self.width as usize + x as usize
    }

    /// Copies `other` with its top left corner at (`left`, `top`).
    pub fn paste(&mut self, other: &Bitmap, left: u32, top: u32) {
        for y in 0..other.height {
            for x in 0..other.width {
                self.set(left + x, top + y, other.get(x, y));
            }
        }
    }

    pub fn to_png(&self) -> Result<Vec<u8>, Error> {
        let image = GrayImage::from_fn(self.width, self.height, |x, y| {
            Luma([if self.get(x, y) { 0 } else { 255 }])
        });
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, ImageFormat::Png)?;
        Ok(png.into_inner())
    }

    /// Reads a PNG that is already black and white.
    pub fn from_png(png: &[u8]) -> Result<Self, Error> {
        let image = image::load_from_memory_with_format(png, ImageFormat::Png)?.to_luma8();
        let mut bitmap = Self::new(image.width(), image.height());
        for (x, y, pixel) in image.enumerate_pixels() {
            bitmap.set(x, y, pixel.0[0] < 128);
        }
        Ok(bitmap)
    }
}
