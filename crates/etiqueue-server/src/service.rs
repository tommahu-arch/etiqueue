//! Checks requests and connects the queue, the renderer and the print worker.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use etiqueue_app::api::{
    Design, EntryView, Item, MAX_UPLOAD, NewLabel, PictureFile, PictureUse, Plan, PrinterView,
    QueueView, Separation, Series, Service, StripView, TapeView, TemplateChange, TemplateView,
};
use etiqueue_core::{
    Bitmap, Font, Label, Layout, MAX_SERIES, MAX_STRIP_PX, Part, Separator, Tape, TapeList,
    TextStyle, build_strips, flag_gap_px, picture_type, px_to_mm, render_picture, wrap_label,
    wrap_text_height,
};

use crate::store::{Entry, New, Outcome, Store};
use crate::worker::{Job, Shared, Strip, lock, mismatch};

/// Blank tape the printer feeds before each job.
const LEAD_MM: f32 = 25.0;
const MAX_COPIES: u32 = 50;
const MAX_TEXT: usize = 500;
const MAX_NAME: usize = 40;
const MAX_TEMPLATE_NAME: usize = 60;
const MIN_HEIGHT_PX: u32 = 14;
/// Blank space between a picture and the text, as in `label-generate.sh`.
const PICTURE_GAP_PX: u32 = 20;
/// A limit on one print, so a request can't use up unlimited memory or tape.
const MAX_PRINT_PX: u32 = 4 * MAX_STRIP_PX;

pub struct Queue {
    pub tapes: TapeList,
    pub font: Mutex<Font>,
    pub store: Arc<Mutex<Store>>,
    pub shared: Arc<Mutex<Shared>>,
    pub jobs: Sender<Job>,
    /// Printing goes to files, not to a printer.
    pub test_mode: bool,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

fn check_copies(copies: u32) -> Result<(), String> {
    if (1..=MAX_COPIES).contains(&copies) {
        Ok(())
    } else {
        Err(format!("copies must be 1 to {MAX_COPIES}"))
    }
}

/// The name to record, as typed on the page.
fn person(name: &str) -> Result<&str, String> {
    match name.trim() {
        "" => Ok("anonymous"),
        name if name.chars().count() > MAX_NAME => Err("the name is too long".into()),
        name => Ok(name),
    }
}

impl Queue {
    fn tape(&self, name: &str) -> Result<&Tape, String> {
        self.tapes
            .get(name)
            .ok_or_else(|| format!("unknown tape: {name}"))
    }

    fn draw_picture(&self, picture: &PictureUse, tape: &Tape) -> Result<Part, String> {
        let data = lock(&self.store).picture(picture.id).map_err(text)?;
        render_picture(&data, &picture.edit, tape.printable_px)
            .map(Part::Picture)
            .map_err(text)
    }

    /// Checks a design and draws it.
    fn render(&self, design: &Design) -> Result<(Bitmap, &Tape), String> {
        if design.text.len() > MAX_TEXT {
            return Err("the text is too long".into());
        }
        if !(MIN_HEIGHT_PX..=128).contains(&design.height_px) {
            return Err("the text height is out of range".into());
        }
        let tape = self.tape(&design.tape)?;
        if let Some(diameter) = design.layout.diameter_mm()
            && !Layout::DIAMETERS_MM.contains(&diameter)
        {
            return Err("the cable diameter must be 2 to 30 mm".into());
        }
        let written = design.text.trim().replace("\r\n", "\n");
        let image = match design.layout {
            Layout::Wrap { diameter_mm } => {
                if design.before.is_some() || design.after.is_some() {
                    return Err("a wrap-around label takes text only".into());
                }
                let font = &mut lock(&self.font);
                wrap_label(font, &written, design.height_px, diameter_mm, tape).map_err(text)?
            }
            layout => {
                let parts = self.parts(design, written, layout, tape)?;
                Label { parts }
                    .render(tape, &mut lock(&self.font))
                    .map_err(text)?
            }
        };
        Ok((image, tape))
    }

    /// The pieces of a plain or flag label, along the tape.
    fn parts(
        &self,
        design: &Design,
        written: String,
        layout: Layout,
        tape: &Tape,
    ) -> Result<Vec<Part>, String> {
        let mut parts = Vec::new();
        if !written.is_empty() {
            let part = Part::Text {
                text: written,
                style: TextStyle {
                    height_px: design.height_px,
                    ..TextStyle::default()
                },
            };
            parts.push(part.clone());
            if let Layout::Flag { diameter_mm } = layout {
                // Pictures aren't repeated.
                let gap = Part::Space {
                    px: flag_gap_px(diameter_mm),
                };
                parts.extend([gap, part]);
            }
        }
        let gap = Part::Space { px: PICTURE_GAP_PX };
        if let Some(picture) = &design.before {
            let mut start = vec![self.draw_picture(picture, tape)?];
            if !parts.is_empty() {
                start.push(gap.clone());
            }
            parts.splice(0..0, start);
        }
        if let Some(picture) = &design.after {
            if !parts.is_empty() {
                parts.push(gap);
            }
            parts.push(self.draw_picture(picture, tape)?);
        }
        Ok(parts)
    }

    /// Draws every design first, so that either all are queued or none.
    fn queue_labels(&self, label: &NewLabel, designs: &[Design]) -> Result<(), String> {
        check_copies(label.copies)?;
        if label.key.is_empty() || label.key.len() > 100 {
            return Err("invalid request key".into());
        }
        let added_by = person(&label.added_by)?;
        let keys: Vec<String> = (0..designs.len())
            .map(|i| format!("{}/{i}", label.key))
            .collect();
        let Some(first) = keys.first() else {
            return Ok(());
        };
        // All were added together, so the first tells.
        if lock(&self.store).has_key(first).map_err(text)? {
            return Ok(());
        }
        let mut drawn = Vec::with_capacity(designs.len());
        for design in designs {
            if let Some(field) = etiqueue_core::fields(&design.text).first() {
                return Err(format!("fill in {{{field}}} first"));
            }
            let (image, tape) = self.render(design)?;
            drawn.push((design, &tape.name, image.to_png().map_err(text)?));
        }
        let new: Vec<New> = drawn
            .iter()
            .zip(&keys)
            .map(|((design, tape, png), key)| New {
                key,
                tape,
                // Shown in lists, so a label of only pictures needs a name.
                text: match design.text.trim() {
                    "" => "(picture)",
                    written => written,
                },
                cable: design.layout != Layout::Plain,
                added_by,
                copies: label.copies,
                png,
            })
            .collect();
        lock(&self.store).add(&new).map_err(text)
    }

    /// Joins the entries' images, and notes which entries are on which strip.
    fn strips(entries: &[Entry], separation: Separation) -> Result<Vec<Strip>, String> {
        let mut labels = Vec::new();
        let mut owners = Vec::new();
        let mut total = 0u32;
        for entry in entries {
            let image = Bitmap::from_png(&entry.png).map_err(text)?;
            for _ in 0..entry.copies {
                total = total.saturating_add(image.width());
                if total > MAX_PRINT_PX {
                    return Err("that is more than 4 m of labels: print fewer at once".into());
                }
                labels.push(image.clone());
                owners.push(entry.id);
            }
        }
        let separator = match separation {
            Separation::CutLine => Separator::CutLine { margin: 10 },
            Separation::Gap => Separator::Gap(28),
        };
        let between = match separator {
            Separator::Gap(px) => px,
            Separator::CutLine { margin } => 2 * margin + 1,
        };
        let images = build_strips(&labels, separator).map_err(text)?;

        // Strips hold whole labels in order, so their widths say which.
        let mut next = 0;
        Ok(images
            .into_iter()
            .map(|image| {
                let mut used = 0;
                let mut ids = Vec::new();
                while next < labels.len() {
                    let extra = labels[next].width() + if used > 0 { between } else { 0 };
                    if used + extra > image.width() {
                        break;
                    }
                    used += extra;
                    ids.push(owners[next]);
                    next += 1;
                }
                ids.dedup();
                Strip {
                    image,
                    entries: ids,
                }
            })
            .collect())
    }

    /// Why the loaded cassette can't print on this tape, and what to warn about.
    fn check_printer(&self, tape: &Tape, height: u32) -> (Option<String>, Vec<String>) {
        let status = match &lock(&self.shared).status {
            None => return (Some("still reading the printer".into()), Vec::new()),
            Some(Err(e)) => return (Some(e.clone()), Vec::new()),
            Some(Ok(status)) => status.clone(),
        };
        let mut warnings = Vec::new();
        for (what, loaded, wanted) in [
            ("tape colour", &status.tape_color, &tape.tape_color),
            ("text colour", &status.text_color, &tape.text_color),
            ("kind of tape", &status.kind, &tape.kind),
        ] {
            if let Some(loaded) = loaded
                && !loaded.contains(&wanted.to_lowercase())
            {
                warnings.push(format!(
                    "The printer reports {what} \"{loaded}\", but {} has \"{wanted}\".",
                    tape.name
                ));
            }
        }
        (mismatch(&status, tape, height), warnings)
    }
}

impl Service for Queue {
    fn queue(&self) -> Result<QueueView, String> {
        let entries = lock(&self.store).entries().map_err(text)?;
        let entries = entries
            .into_iter()
            .map(|e| {
                let width = Bitmap::from_png(&e.png).map_err(text)?.width();
                Ok(EntryView {
                    id: e.id,
                    tape: e.tape,
                    text: e.text,
                    added_by: e.added_by,
                    copies: e.copies,
                    length_mm: px_to_mm(width),
                    state: e.state,
                    image: data_url(&e.png),
                })
            })
            .collect::<Result<_, String>>()?;
        let shared = lock(&self.shared);
        let printer = match &shared.status {
            None => PrinterView {
                ready: false,
                message: "Reading the printer…".into(),
            },
            Some(Err(e)) => PrinterView {
                ready: false,
                message: format!("No printer: {e}"),
            },
            Some(Ok(s)) => PrinterView {
                ready: true,
                message: format!("Loaded: {} mm tape", s.width_mm),
            },
        };
        Ok(QueueView {
            printer,
            test_mode: self.test_mode,
            tapes: self
                .tapes
                .tapes
                .iter()
                .map(|t| TapeView {
                    name: t.name.clone(),
                    printable_px: t.printable_px,
                })
                .collect(),
            entries,
            notice: shared.notice.clone(),
        })
    }

    fn add(&self, label: NewLabel) -> Result<(), String> {
        self.queue_labels(&label, std::slice::from_ref(&label.design))
    }

    fn add_series(&self, series: Series) -> Result<(), String> {
        let Series {
            label,
            field,
            values,
        } = series;
        if !(1..=MAX_SERIES).contains(&values.len()) {
            return Err(format!("a series has 1 to {MAX_SERIES} labels"));
        }
        if !etiqueue_core::fields(&label.design.text).contains(&field) {
            return Err(format!("the text has no field {{{field}}}"));
        }
        let mut designs: Vec<Design> = values
            .iter()
            .map(|value| Design {
                text: etiqueue_core::fill(&label.design.text, |name| {
                    (name == field).then_some(value.as_str())
                }),
                ..label.design.clone()
            })
            .collect();
        if let Layout::Wrap { .. } = label.design.layout {
            let tape = self.tape(&label.design.tape)?;
            let mut height = label.design.height_px;
            for design in &designs {
                let font = &mut lock(&self.font);
                height = wrap_text_height(font, design.text.trim(), height, tape).map_err(text)?;
            }
            for design in &mut designs {
                design.height_px = height.max(MIN_HEIGHT_PX);
            }
        }
        self.queue_labels(&label, &designs)
    }

    fn preview(&self, design: Design) -> Result<StripView, String> {
        let (image, _) = self.render(&design)?;
        Ok(StripView {
            image: data_url(&image.to_png().map_err(text)?),
            length_mm: px_to_mm(image.width()),
        })
    }

    fn add_picture(&self, original: Option<i64>, data: Vec<u8>) -> Result<(i64, i64), String> {
        if data.len() > MAX_UPLOAD {
            return Err("the file is larger than 10 MB".into());
        }
        // Decode it once, so that a broken file is refused now.
        render_picture(&data, &Default::default(), MIN_HEIGHT_PX).map_err(text)?;
        lock(&self.store).add_picture(original, &data).map_err(text)
    }

    fn picture(&self, id: i64) -> Result<PictureFile, String> {
        let data = lock(&self.store).picture(id).map_err(text)?;
        let (media_type, extension) = picture_type(&data).ok_or("unknown file type")?;
        Ok(PictureFile {
            media_type,
            file_name: format!("picture-{id}.{extension}"),
            data,
        })
    }

    fn library(&self) -> Result<Vec<TemplateView>, String> {
        let templates = lock(&self.store).templates().map_err(text)?;
        Ok(templates
            .into_iter()
            .map(|t| TemplateView {
                id: t.id,
                version: t.version,
                name: t.name,
                design: t.design,
                saved_by: t.saved_by,
                deleted: t.deleted,
                image: data_url(&t.png),
            })
            .collect())
    }

    fn save_template(&self, template: TemplateChange) -> Result<(i64, u32), String> {
        let name = template.name.trim();
        if name.is_empty() || name.chars().count() > MAX_TEMPLATE_NAME {
            return Err(format!(
                "give it a name of up to {MAX_TEMPLATE_NAME} characters"
            ));
        }
        let saved_by = person(&template.saved_by)?;
        // The preview shows fields as written.
        let (image, _) = self.render(&template.design)?;
        let png = image.to_png().map_err(text)?;
        lock(&self.store)
            .save_template(template.replaces, name, &template.design, saved_by, &png)
            .map_err(text)
    }

    fn delete_template(&self, id: i64, version: u32, deleted: bool) -> Result<(), String> {
        lock(&self.store)
            .delete_template(id, version, deleted)
            .map_err(text)
    }

    fn remove(&self, id: i64) -> Result<(), String> {
        lock(&self.store).remove(id).map_err(text)
    }

    fn set_copies(&self, id: i64, copies: u32) -> Result<(), String> {
        check_copies(copies)?;
        lock(&self.store).set_copies(id, copies).map_err(text)
    }

    fn shift(&self, id: i64, up: bool) -> Result<(), String> {
        lock(&self.store).shift(id, up).map_err(text)
    }

    fn requeue(&self, id: i64) -> Result<(), String> {
        lock(&self.store).requeue(id).map_err(text)
    }

    fn plan(&self, tape: String, separation: Separation) -> Result<Plan, String> {
        let tape = self.tape(&tape)?;
        let entries: Vec<Entry> = lock(&self.store)
            .entries()
            .map_err(text)?
            .into_iter()
            .filter(|e| e.tape == tape.name && e.state == etiqueue_app::api::EntryState::Waiting)
            .collect();
        if entries.is_empty() {
            return Err("nothing is waiting for this tape".into());
        }
        let strips = Self::strips(&entries, separation)?;
        let height = strips.iter().map(|s| s.image.height()).max().unwrap_or(0);
        let (blocked, warnings) = self.check_printer(tape, height);
        let lead_mm = LEAD_MM * strips.len() as f32;
        let total_mm = lead_mm
            + strips
                .iter()
                .map(|s| px_to_mm(s.image.width()))
                .sum::<f32>();
        Ok(Plan {
            tape: tape.name.clone(),
            separation,
            items: entries
                .iter()
                .map(|e| Item {
                    id: e.id,
                    copies: e.copies,
                })
                .collect(),
            rows: entries
                .iter()
                .map(|e| format!("{} × {} (added by {})", e.copies, e.text, e.added_by))
                .collect(),
            strips: strips
                .iter()
                .map(|s| {
                    Ok(StripView {
                        image: data_url(&s.image.to_png().map_err(text)?),
                        length_mm: px_to_mm(s.image.width()),
                    })
                })
                .collect::<Result<_, String>>()?,
            total_mm,
            lead_mm,
            warnings,
            blocked,
        })
    }

    fn print(&self, tape: String, separation: Separation, items: Vec<Item>) -> Result<(), String> {
        let tape = self.tape(&tape)?.clone();
        if items.is_empty() {
            return Err("there is nothing to print".into());
        }
        if let (Some(blocked), _) = self.check_printer(&tape, 0) {
            return Err(blocked);
        }
        let mut store = lock(&self.store);
        let entries = store.claim(&tape.name, &items).map_err(text)?;
        let release = |store: &Store| {
            for entry in &entries {
                if let Err(e) = store.finish(entry.id, Outcome::NotStarted) {
                    eprintln!("could not release entry {}: {e}", entry.id);
                }
            }
        };
        let strips = match Self::strips(&entries, separation) {
            Ok(strips) => strips,
            Err(e) => {
                release(&store);
                return Err(e);
            }
        };
        lock(&self.shared).notice = None;
        self.jobs.send(Job { tape, strips }).map_err(|_| {
            release(&store);
            "the print worker has stopped: restart Etiqueue".into()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::thread;
    use std::time::Duration;

    use etiqueue_app::api::EntryState;
    use etiqueue_print::{FileBackend, PrinterStatus};

    use super::*;
    use crate::worker;

    fn queue(folder: PathBuf, width_mm: f32) -> Queue {
        let store = Arc::new(Mutex::new(crate::store::tests::memory()));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let backend = FileBackend::new(
            folder,
            PrinterStatus {
                width_mm,
                printable_px: 128,
                kind: Some("laminated tape".into()),
                tape_color: Some("white".into()),
                text_color: Some("black".into()),
            },
        );
        let jobs = worker::start(Box::new(backend), store.clone(), shared.clone());
        let font = include_bytes!("../../etiqueue-core/tests/fonts/LiberationSans-Regular.ttf");
        let queue = Queue {
            tapes: TapeList::built_in().unwrap(),
            font: Mutex::new(Font::from_data(font.to_vec()).unwrap()),
            store,
            shared,
            jobs,
            test_mode: true,
        };
        wait(|| lock(&queue.shared).status.is_some());
        queue
    }

    fn wait(done: impl Fn() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out");
    }

    fn design(text: &str, height_px: u32) -> Design {
        Design {
            tape: "TZe-251".into(),
            text: text.into(),
            layout: Layout::Plain,
            height_px,
            before: None,
            after: None,
        }
    }

    fn label(key: &str, copies: u32) -> NewLabel {
        NewLabel {
            key: key.into(),
            design: design("Port 1", 120),
            added_by: String::new(),
            copies,
        }
    }

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("etiqueue-{name}-{}", std::process::id()))
    }

    #[test]
    fn prints_exactly_what_was_confirmed() {
        let folder = folder("print");
        let queue = queue(folder.clone(), 24.0);
        queue.add(label("a", 2)).unwrap();
        let plan = queue.plan("TZe-251".into(), Separation::CutLine).unwrap();
        assert_eq!((plan.blocked.as_deref(), plan.warnings.len()), (None, 0));
        // Added after the confirmation was shown, so it waits.
        queue.add(label("b", 1)).unwrap();
        let print = || queue.print("TZe-251".into(), plan.separation, plan.items.clone());
        print().unwrap();
        assert!(print().is_err());
        wait(|| lock(&queue.shared).notice.is_some());

        let printed = std::fs::read(folder.join("strip-0001.png")).unwrap();
        assert_eq!(data_url(&printed), plan.strips[0].image);
        assert!(!folder.join("strip-0002.png").exists());
        let left = queue.queue().unwrap().entries;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].state, EntryState::Waiting);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn refuses_the_wrong_width_and_bad_input() {
        let queue = queue(folder("width"), 12.0);
        queue.add(label("a", 1)).unwrap();
        let plan = queue.plan("TZe-251".into(), Separation::Gap).unwrap();
        assert!(plan.blocked.is_some());
        assert!(queue.print(plan.tape, plan.separation, plan.items).is_err());
        assert_eq!(queue.queue().unwrap().entries[0].state, EntryState::Waiting);

        assert!(queue.add(label("b", 0)).is_err());
        assert!(queue.add(label("c", 51)).is_err());
        assert!(
            queue
                .add(NewLabel {
                    design: Design {
                        tape: "none".into(),
                        ..design("x", 120)
                    },
                    ..label("d", 1)
                })
                .is_err()
        );
    }

    #[test]
    fn splits_long_prints_and_tracks_entries() {
        let entry = |id, copies, width| Entry {
            id,
            tape: "TZe-251".into(),
            text: String::new(),
            added_by: String::new(),
            copies,
            state: EntryState::Waiting,
            png: Bitmap::new(width, 128).to_png().unwrap(),
        };
        let strips = Queue::strips(
            &[entry(1, 2, 3000), entry(2, 1, 1100), entry(3, 1, 3000)],
            Separation::CutLine,
        )
        .unwrap();
        let ids: Vec<_> = strips.iter().map(|s| s.entries.clone()).collect();
        assert_eq!(ids, [vec![1], vec![2, 3]]);
    }

    #[test]
    fn smaller_text_makes_a_shorter_label() {
        let queue = queue(folder("height"), 24.0);
        let length = |height| queue.preview(design("Port 1", height)).unwrap().length_mm;
        assert!(length(60) < length(120) * 0.6);
        assert!(queue.preview(design("x", 8)).is_err());
    }

    #[test]
    fn saves_templates_and_refuses_outdated_changes() {
        let queue = queue(folder("library"), 24.0);
        let save = |replaces, text: &str| {
            queue.save_template(TemplateChange {
                replaces,
                name: "Ports".into(),
                design: design(text, 80),
                saved_by: String::new(),
            })
        };
        let first = save(None, "Port {port}").unwrap();
        let second = save(Some(first), "Socket {port}").unwrap();
        assert_eq!(second, (first.0, 2));
        assert!(save(Some(first), "stale").is_err());

        queue.delete_template(second.0, second.1, true).unwrap();
        assert!(queue.delete_template(second.0, second.1, false).is_err());
        assert!(save(Some((second.0, 3)), "deleted").is_err());
        queue.delete_template(second.0, 3, false).unwrap();
        let saved = queue.library().unwrap();
        assert_eq!((saved.len(), saved[0].deleted), (1, false));
        assert_eq!(saved[0].design, design("Socket {port}", 80));

        let unfilled = NewLabel {
            design: saved[0].design.clone(),
            ..label("k", 1)
        };
        assert_eq!(queue.add(unfilled), Err("fill in {port} first".into()));
    }

    #[test]
    fn pictures_keep_their_original_and_print_beside_the_text() {
        let queue = queue(folder("picture"), 24.0);
        let square = Bitmap::new(50, 50).to_png().unwrap();
        assert!(queue.add_picture(None, b"not a picture".to_vec()).is_err());
        let first = queue.add_picture(None, square.clone()).unwrap();
        let second = queue.add_picture(Some(first.0), square.clone()).unwrap();
        let third = queue.add_picture(Some(second.0), square.clone()).unwrap();
        assert_eq!((second.1, third.1), (first.0, first.0));
        assert_eq!(queue.picture(first.0).unwrap().data, square);

        let picture = PictureUse {
            id: third.0,
            original: third.1,
            edit: Default::default(),
        };
        let plain = design("Jam", 120);
        let both = Design {
            before: Some(picture),
            after: Some(picture),
            ..plain.clone()
        };
        let width = |d: Design| queue.render(&d).unwrap().0.width();
        assert_eq!(width(both.clone()), width(plain) + 2 * (128 + 20));
        // A flag repeats the text only.
        let cable = Design {
            layout: Layout::Flag { diameter_mm: 8.0 },
            ..both.clone()
        };
        assert!(width(cable) < 2 * width(both.clone()));
        let alone = Design {
            text: String::new(),
            after: None,
            ..both.clone()
        };
        assert_eq!(width(alone), 128);

        queue
            .save_template(TemplateChange {
                replaces: None,
                name: "Jar".into(),
                design: both.clone(),
                saved_by: String::new(),
            })
            .unwrap();
        assert_eq!(queue.library().unwrap()[0].design, both);
    }

    #[test]
    fn a_series_is_added_once_and_whole() {
        let queue = queue(folder("series"), 24.0);
        let series = |key: &str, values: &[&str]| Series {
            label: NewLabel {
                design: design("Port {n}", 60),
                ..label(key, 1)
            },
            field: "n".into(),
            values: values.iter().map(|v| v.to_string()).collect(),
        };
        let texts = || -> Vec<String> {
            let entries = queue.queue().unwrap().entries;
            entries.into_iter().map(|e| e.text).collect()
        };
        // The font lacks the second value, so neither is added.
        assert!(queue.add_series(series("a", &["1", "\u{4e2d}"])).is_err());
        assert!(texts().is_empty());
        queue.add_series(series("b", &["1", "2"])).unwrap();
        queue.add_series(series("b", &["1", "2"])).unwrap();
        assert_eq!(texts(), ["Port 1", "Port 2"]);
        assert!(queue.add_series(series("c", &[])).is_err());
    }

    #[test]
    fn cable_layouts_check_their_input() {
        let queue = queue(folder("cable"), 24.0);
        let with = |layout| Design {
            layout,
            ..design("Router", 28)
        };
        let length = |layout| queue.preview(with(layout)).map(|p| p.length_mm);
        let wrap = length(Layout::Wrap { diameter_mm: 6.0 }).unwrap();
        assert!((wrap - 23.8).abs() < 0.2, "{wrap}");
        assert!(length(Layout::Wrap { diameter_mm: 100.0 }).is_err());
        assert!(
            length(Layout::Flag {
                diameter_mm: f32::NAN
            })
            .is_err()
        );
        let pictured = Design {
            before: Some(PictureUse {
                id: 1,
                original: 1,
                edit: Default::default(),
            }),
            ..with(Layout::Wrap { diameter_mm: 6.0 })
        };
        assert!(queue.preview(pictured).is_err());
    }
}
