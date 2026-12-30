//! Print backends. The file backend uses no tape.

mod file;
mod ptouch;

pub use file::FileBackend;
pub use ptouch::PtouchBackend;

use etiqueue_core::Bitmap;

/// What the printer reports about the loaded cassette.
#[derive(Clone, Debug, PartialEq)]
pub struct PrinterStatus {
    pub width_mm: f32,
    pub printable_px: u32,
    /// Kind of tape and colours, in lower case, where the printer says.
    pub kind: Option<String>,
    pub tape_color: Option<String>,
    pub text_color: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PrintError {
    #[error("the strip is {strip} px high but the tape takes {tape} px")]
    WrongHeight { strip: u32, tape: u32 },
    #[error("the printer: {0}")]
    Printer(String),
    #[error(transparent)]
    Render(#[from] etiqueue_core::Error),
    #[error("could not write the output: {0}")]
    Io(#[from] std::io::Error),
}

pub trait PrintBackend: Send {
    fn status(&self) -> Result<PrinterStatus, PrintError>;

    /// Prints one strip as one job.
    fn print(&self, strip: &Bitmap) -> Result<(), PrintError>;
}
