use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Stretch, Style, SwashCache,
    Weight, fontdb,
};

use crate::{Bitmap, Error};

/// One font, loaded from memory. System fonts are never used.
pub struct Font {
    system: FontSystem,
    cache: SwashCache,
    family: String,
    style: Style,
    weight: Weight,
    stretch: Stretch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Width in pixels at which lines wrap, measured at `size`.
    pub wrap_px: f32,
    /// Font size used to decide the line breaks.
    pub size: f32,
    /// Height the inked text is scaled to.
    pub height_px: u32,
}

impl Default for TextStyle {
    /// The values of `label-generate.sh`.
    fn default() -> Self {
        Self {
            wrap_px: 600.0,
            size: 80.0,
            height_px: 120,
        }
    }
}

/// How much of a pixel a glyph must cover to print it.
const THRESHOLD: u8 = 128;

impl Font {
    pub fn from_data(data: Vec<u8>) -> Result<Self, Error> {
        let mut db = fontdb::Database::new();
        db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
        let face = db.faces().next().ok_or(Error::BadFont)?;
        let family = face.families.first().ok_or(Error::BadFont)?.0.clone();
        let (style, weight, stretch) = (face.style, face.weight, face.stretch);
        Ok(Self {
            system: FontSystem::new_with_locale_and_db("en-US".into(), db),
            cache: SwashCache::new(),
            family,
            style,
            weight,
            stretch,
        })
    }

    /// Draws `text` trimmed to its ink and scaled to `style.height_px`.
    /// The glyphs are drawn again at the final size, never resampled.
    pub(crate) fn render(&mut self, text: &str, style: &TextStyle) -> Result<Bitmap, Error> {
        let target = style.height_px.max(1);
        let mut ink = self.draw(text, style.size, style.wrap_px)?;
        let mut scale = 1.0;
        // Rounding to whole pixels can miss the target by one, so correct it.
        for attempt in 0..6 {
            if ink.height() == target || (attempt >= 3 && ink.height() < target) {
                break;
            }
            scale *= target as f32 / ink.height() as f32;
            ink = self.draw(text, style.size * scale, style.wrap_px * scale)?;
        }
        Ok(ink)
    }

    /// Lays out and rasterizes the text, cropped to the black pixels.
    fn draw(&mut self, text: &str, size: f32, wrap: f32) -> Result<Bitmap, Error> {
        let attrs = Attrs::new()
            .family(Family::Name(&self.family))
            .style(self.style)
            .weight(self.weight)
            .stretch(self.stretch);
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, size * 1.2));
        buffer.set_size(Some(wrap), None);
        buffer.set_text(text, &attrs, Shaping::Advanced, Some(Align::Left));
        buffer.shape_until_scroll(&mut self.system, false);

        for run in buffer.layout_runs() {
            if let Some(glyph) = run.glyphs.iter().find(|g| g.glyph_id == 0) {
                let missing = run.text[glyph.start..glyph.end].to_string();
                if !missing.trim().is_empty() {
                    return Err(Error::MissingGlyph(missing));
                }
            }
        }

        let mut pixels = Vec::new();
        buffer.draw(
            &mut self.system,
            &mut self.cache,
            Color::rgb(0, 0, 0),
            |x, y, w, h, color| {
                if color.a() >= THRESHOLD {
                    for dy in 0..h as i32 {
                        for dx in 0..w as i32 {
                            pixels.push((x + dx, y + dy));
                        }
                    }
                }
            },
        );

        let left = pixels.iter().map(|p| p.0).min().ok_or(Error::Empty)?;
        let right = pixels.iter().map(|p| p.0).max().ok_or(Error::Empty)?;
        let top = pixels.iter().map(|p| p.1).min().ok_or(Error::Empty)?;
        let bottom = pixels.iter().map(|p| p.1).max().ok_or(Error::Empty)?;
        let mut bitmap = Bitmap::new((right - left + 1) as u32, (bottom - top + 1) as u32);
        for (x, y) in pixels {
            bitmap.set((x - left) as u32, (y - top) as u32, true);
        }
        Ok(bitmap)
    }
}
