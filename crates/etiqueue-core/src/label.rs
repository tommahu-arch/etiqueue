use crate::{Bitmap, Error, Font, Tape, TextStyle};

/// One piece of a label, placed along the tape.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text {
        text: String,
        style: TextStyle,
    },
    Space {
        px: u32,
    },
    /// An already rendered picture.
    Picture(Bitmap),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    pub parts: Vec<Part>,
}

impl Label {
    /// Draws the label at the printable height of `tape`, each part centred
    /// across it. Text taller than the tape is scaled down to fit.
    pub fn render(&self, tape: &Tape, font: &mut Font) -> Result<Bitmap, Error> {
        let height = tape.printable_px;
        let mut drawn = Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            drawn.push(match part {
                Part::Text { text, style } => {
                    let style = TextStyle {
                        height_px: style.height_px.min(height),
                        ..*style
                    };
                    font.render(text, &style)?
                }
                Part::Space { px } => Bitmap::new(*px, 0),
                Part::Picture(bitmap) => bitmap.clone(),
            });
        }
        let width = drawn
            .iter()
            .fold(0u32, |sum, b| sum.saturating_add(b.width()));
        if width == 0 {
            return Err(Error::Empty);
        }
        if width > crate::MAX_STRIP_PX {
            return Err(Error::TooLong(width));
        }
        let mut label = Bitmap::new(width, height);
        let mut x = 0;
        for part in &drawn {
            label.paste(part, x, height.saturating_sub(part.height()) / 2);
            x += part.width();
        }
        Ok(label)
    }
}
