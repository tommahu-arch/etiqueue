//! The one thread that talks to the printer.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use etiqueue_core::{Bitmap, Tape};
use etiqueue_print::{PrintBackend, PrinterStatus};

use crate::store::{Outcome, Store};

/// How often the status is read while nothing prints.
const POLL: Duration = Duration::from_secs(10);

/// A shared value that stays usable if a thread panicked while holding it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the web side knows about the printer.
#[derive(Default)]
pub struct Shared {
    /// `None` until first read.
    pub status: Option<Result<PrinterStatus, String>>,
    pub notice: Option<String>,
}

pub struct Job {
    pub tape: Tape,
    pub strips: Vec<Strip>,
}

pub struct Strip {
    pub image: Bitmap,
    /// The queue entries that have at least one copy on this strip.
    pub entries: Vec<i64>,
}

/// Why this cassette can't print these strips.
pub fn mismatch(status: &PrinterStatus, tape: &Tape, height: u32) -> Option<String> {
    // The printer reports whole millimetres, 4 for the 3.5 mm tape.
    if (status.width_mm - tape.width_mm).abs() > 0.6 {
        return Some(format!(
            "the printer holds {} mm tape, but {} is {} mm",
            status.width_mm, tape.name, tape.width_mm
        ));
    }
    (height > status.printable_px).then(|| {
        format!(
            "the strip is {height} px high, but the printer takes {} px",
            status.printable_px
        )
    })
}

/// What became of each entry, given how many strips printed and whether one
/// was cut short.
fn outcomes(strips: &[Strip], printed: usize, failed: bool) -> Vec<(i64, Outcome)> {
    let mut ids: Vec<i64> = strips.iter().flat_map(|s| s.entries.clone()).collect();
    ids.dedup();
    let on = |range: &[Strip], id| range.iter().any(|s| s.entries.contains(&id));
    let started = printed + usize::from(failed);
    ids.into_iter()
        .map(|id| {
            let outcome = if !on(&strips[..started], id) {
                Outcome::NotStarted
            } else if on(&strips[printed..], id) {
                Outcome::Interrupted
            } else {
                Outcome::Printed
            };
            (id, outcome)
        })
        .collect()
}

fn run_job(backend: &dyn PrintBackend, job: &Job) -> (usize, bool, String) {
    let height = job
        .strips
        .iter()
        .map(|s| s.image.height())
        .max()
        .unwrap_or(0);
    // Read again just before printing: the cassette may have been changed.
    let problem = match backend.status() {
        Ok(status) => mismatch(&status, &job.tape, height),
        Err(e) => Some(e.to_string()),
    };
    if let Some(problem) = problem {
        return (0, false, format!("Nothing was printed: {problem}."));
    }
    for (done, strip) in job.strips.iter().enumerate() {
        if let Err(e) = backend.print(&strip.image) {
            let text = format!("Printing was interrupted: {e}. It is not retried.");
            return (done, true, text);
        }
    }
    (job.strips.len(), false, "Printed.".into())
}

pub fn start(
    backend: Box<dyn PrintBackend>,
    store: Arc<Mutex<Store>>,
    shared: Arc<Mutex<Shared>>,
) -> Sender<Job> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || work(backend.as_ref(), &receiver, &store, &shared));
    sender
}

fn work(
    backend: &dyn PrintBackend,
    jobs: &Receiver<Job>,
    store: &Mutex<Store>,
    shared: &Mutex<Shared>,
) {
    let mut read_at: Option<Instant> = None;
    loop {
        if read_at.is_none_or(|t| t.elapsed() >= POLL) {
            let status = backend.status().map_err(|e| e.to_string());
            lock(shared).status = Some(status);
            read_at = Some(Instant::now());
        }
        match jobs.recv_timeout(POLL) {
            Ok(job) => {
                let (printed, failed, notice) = run_job(backend, &job);
                let store = lock(store);
                for (id, outcome) in outcomes(&job.strips, printed, failed) {
                    if let Err(e) = store.finish(id, outcome) {
                        eprintln!("could not record entry {id} as {outcome:?}: {e}");
                    }
                }
                lock(shared).notice = Some(notice);
                read_at = None;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_leaves_unstarted_labels_waiting() {
        let strip = |entries: &[i64]| Strip {
            image: Bitmap::new(1, 128),
            entries: entries.to_vec(),
        };
        let strips = [strip(&[1, 2]), strip(&[2, 3]), strip(&[4])];
        use Outcome::{Interrupted, NotStarted, Printed};
        assert_eq!(
            outcomes(&strips, 1, true),
            [
                (1, Printed),
                (2, Interrupted),
                (3, Interrupted),
                (4, NotStarted)
            ]
        );
        assert!(
            outcomes(&strips, 0, false)
                .iter()
                .all(|o| o.1 == NotStarted)
        );
        assert!(outcomes(&strips, 3, false).iter().all(|o| o.1 == Printed));
    }
}
