//! Prints by running the `ptouch-print` program.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use etiqueue_core::Bitmap;

use crate::{PrintBackend, PrintError, PrinterStatus};

/// A 1 m strip takes about a minute.
const TIMEOUT: Duration = Duration::from_secs(180);

pub struct PtouchBackend {
    program: PathBuf,
    /// Folder for the image handed to the program.
    work: PathBuf,
}

impl PtouchBackend {
    pub fn new(program: impl Into<PathBuf>, work: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            work: work.into(),
        }
    }

    /// Runs the program without a shell and returns everything it wrote.
    fn run(&self, arguments: &[&std::ffi::OsStr]) -> Result<String, PrintError> {
        let mut child = Command::new(&self.program)
            .args(arguments)
            // The messages are translated, and we read them.
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let readers = [
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        ]
        .map(|pipe| {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                if let Some(mut pipe) = pipe {
                    // What was read before an error is still worth showing.
                    let _ = pipe.read_to_end(&mut bytes);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            })
        });

        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() > TIMEOUT {
                child.kill()?;
                child.wait()?;
                return Err(PrintError::Printer("ptouch-print did not finish".into()));
            }
            thread::sleep(Duration::from_millis(50));
        };
        let output: String = readers
            .into_iter()
            .map(|r| r.join().unwrap_or_default())
            .collect();
        // Some failures still exit with 0, so read the messages too.
        match output.lines().find(|line| is_failure(line)) {
            Some(line) => Err(PrintError::Printer(line.trim().into())),
            None if !status.success() => Err(PrintError::Printer(
                output
                    .lines()
                    .last()
                    .unwrap_or("ptouch-print failed")
                    .into(),
            )),
            None => Ok(output),
        }
    }
}

fn is_failure(line: &str) -> bool {
    let line = line.to_lowercase();
    if let Some(code) = line.trim().strip_prefix("error = ") {
        return code != "0x0000";
    }
    ["failed", "error", "could not", "no p-touch printer"]
        .iter()
        .any(|word| line.contains(word))
}

/// The text in the last pair of brackets, in lower case.
fn bracketed(line: &str) -> Option<String> {
    let (_, rest) = line.rsplit_once('(')?;
    Some(rest.split_once(')')?.0.to_lowercase())
}

/// Reads the output of `ptouch-print --info`.
fn parse_info(output: &str) -> Option<PrinterStatus> {
    let after = |start: &str| output.lines().find_map(|l| l.trim().strip_prefix(start));
    let number = |text: &str| text.trim().split([' ', 'p', 'm']).next()?.parse().ok();
    Some(PrinterStatus {
        width_mm: number(after("media width =")?)? as f32,
        printable_px: number(after("maximum printing width for this tape is")?)?,
        kind: after("media type =").and_then(bracketed),
        tape_color: after("tape color =").and_then(bracketed),
        text_color: after("text color =").and_then(bracketed),
    })
}

impl PrintBackend for PtouchBackend {
    fn status(&self) -> Result<PrinterStatus, PrintError> {
        let output = self.run(&["--info".as_ref()])?;
        parse_info(&output)
            .ok_or_else(|| PrintError::Printer("unexpected answer from ptouch-print".into()))
    }

    fn print(&self, strip: &Bitmap) -> Result<(), PrintError> {
        fs::create_dir_all(&self.work)?;
        let image = self.work.join("printing.png");
        fs::write(&image, strip.to_png()?)?;
        self.run(&["--image".as_ref(), image.as_os_str()])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `ptouch-print 1.9 --info` wrote for a PT-P710BT with TZe-251.
    const INFO: &str = "PT-P710BT found on USB bus 1, device 2, serial 000000000000
printer has 180 dpi, maximum printing width is 128 px
maximum printing width for this tape is 128px
media type = 0x01 (Laminated tape)
media width = 24 mm
tape color = 0x01 (White)
text color = 0x08 (Black)
error = 0x0000
";

    #[test]
    fn reads_the_status() {
        assert_eq!(
            parse_info(INFO),
            Some(PrinterStatus {
                width_mm: 24.0,
                printable_px: 128,
                kind: Some("laminated tape".into()),
                tape_color: Some("white".into()),
                text_color: Some("black".into()),
            })
        );
        assert_eq!(parse_info("nothing"), None);
        assert!(!INFO.lines().any(is_failure));
        assert!(is_failure("error = 0x0100"));
        assert!(is_failure("ptouch_finalize(0) failed"));
    }

    /// Stands in for the program. It never touches a printer.
    #[test]
    fn notices_failures() {
        let folder = std::env::temp_dir().join(format!("etiqueue-ptouch-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let script = folder.join("fake.sh");
        let fake = |body: &str| {
            fs::write(&script, body).unwrap();
            // Run through `sh`, so the script needs no execute permission.
            PtouchBackend::new("sh", &folder).run(&[script.as_os_str()])
        };
        assert!(fake("echo fine").is_ok());
        assert!(fake("echo 'ptouch_sendraster() failed' >&2; exit 0").is_err());
        assert!(fake("exit 3").is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
