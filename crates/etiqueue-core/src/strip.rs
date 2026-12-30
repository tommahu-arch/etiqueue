use crate::{Bitmap, Error};

/// The longest print job: 1000 mm at 180 dpi.
pub const MAX_STRIP_PX: u32 = 7086;

/// What goes between two labels on a strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separator {
    /// Blank tape.
    Gap(u32),
    /// A dashed line to cut along, with blank tape on both sides.
    CutLine { margin: u32 },
}

impl Separator {
    fn draw(self, height: u32) -> Bitmap {
        match self {
            Self::Gap(px) => Bitmap::new(px, height),
            Self::CutLine { margin } => {
                let width = margin.saturating_mul(2).saturating_add(1);
                let mut bitmap = Bitmap::new(width.min(MAX_STRIP_PX), height);
                for y in (0..height).filter(|y| y % 8 < 4) {
                    bitmap.set(margin, y, true);
                }
                bitmap
            }
        }
    }
}

/// Joins labels into as few strips as fit, in order.
/// A strip is only ever split between two labels.
pub fn build_strips(labels: &[Bitmap], separator: Separator) -> Result<Vec<Bitmap>, Error> {
    let height = labels.first().ok_or(Error::Empty)?.height();
    if labels.iter().any(|l| l.height() != height) {
        return Err(Error::HeightMismatch);
    }
    if let Some(long) = labels.iter().find(|l| l.width() > MAX_STRIP_PX) {
        return Err(Error::TooLong(long.width()));
    }
    let between = separator.draw(height);

    let mut groups: Vec<(u32, Vec<&Bitmap>)> = Vec::new();
    for label in labels {
        match groups.last_mut() {
            Some((width, group)) if *width + between.width() + label.width() <= MAX_STRIP_PX => {
                *width += between.width() + label.width();
                group.push(label);
            }
            _ => groups.push((label.width(), vec![label])),
        }
    }

    Ok(groups
        .into_iter()
        .map(|(width, group)| {
            let mut strip = Bitmap::new(width, height);
            let mut x = 0;
            for (i, label) in group.into_iter().enumerate() {
                if i > 0 {
                    strip.paste(&between, x, 0);
                    x += between.width();
                }
                strip.paste(label, x, 0);
                x += label.width();
            }
            strip
        })
        .collect())
}
