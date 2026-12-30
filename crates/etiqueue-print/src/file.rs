use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use etiqueue_core::Bitmap;

use crate::{PrintBackend, PrintError, PrinterStatus};

/// "Prints" each strip to a new PNG file in a folder.
pub struct FileBackend {
    folder: PathBuf,
    status: PrinterStatus,
}

impl FileBackend {
    /// `status` is the cassette this backend pretends to have loaded.
    pub fn new(folder: impl Into<PathBuf>, status: PrinterStatus) -> Self {
        Self {
            folder: folder.into(),
            status,
        }
    }
}

impl PrintBackend for FileBackend {
    fn status(&self) -> Result<PrinterStatus, PrintError> {
        Ok(self.status.clone())
    }

    fn print(&self, strip: &Bitmap) -> Result<(), PrintError> {
        if strip.height() > self.status.printable_px {
            return Err(PrintError::WrongHeight {
                strip: strip.height(),
                tape: self.status.printable_px,
            });
        }
        let png = strip.to_png()?;
        fs::create_dir_all(&self.folder)?;
        let mut number = 1u32;
        loop {
            let path = self.folder.join(format!("strip-{number:04}.png"));
            match File::create_new(path) {
                Ok(mut file) => return Ok(file.write_all(&png)?),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => number += 1,
                Err(e) => return Err(e.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_strip_and_checks_the_height() {
        let folder = std::env::temp_dir().join(format!("etiqueue-test-{}", std::process::id()));
        let backend = FileBackend::new(
            &folder,
            PrinterStatus {
                width_mm: 24.0,
                printable_px: 128,
                kind: None,
                tape_color: None,
                text_color: None,
            },
        );
        backend.print(&Bitmap::new(10, 128)).unwrap();
        backend.print(&Bitmap::new(20, 128)).unwrap();
        let second = Bitmap::from_png(&fs::read(folder.join("strip-0002.png")).unwrap()).unwrap();
        assert_eq!(second.width(), 20);
        assert!(matches!(
            backend.print(&Bitmap::new(10, 129)),
            Err(PrintError::WrongHeight { .. })
        ));
        fs::remove_dir_all(folder).unwrap();
    }
}
