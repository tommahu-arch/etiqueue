//! The queue in SQLite.

use std::path::Path;

use etiqueue_app::api::{Design, EntryState, Item, PictureUse};
use etiqueue_core::Layout;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};

/// Labels that may wait at once.
const MAX_ENTRIES: u32 = 500;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the queue changed, please look again")]
    Changed,
    #[error("a print is already running")]
    Busy,
    #[error("the queue is full")]
    Full,
    #[error("someone else changed this saved label: use it again, or save as new")]
    Outdated,
    #[error("the library is full")]
    LibraryFull,
    #[error("no more room for pictures")]
    PicturesFull,
    #[error("that picture doesn't exist")]
    NoPicture,
    #[error("that name is taken")]
    NameTaken,
    #[error("that link was already used or has expired")]
    BadLink,
    #[error("database: {0}")]
    Database(#[from] rusqlite::Error),
}

pub struct Entry {
    pub id: i64,
    pub tape: String,
    pub text: String,
    pub added_by: String,
    pub copies: u32,
    pub state: EntryState,
    pub png: Vec<u8>,
}

/// A label about to be added.
pub struct New<'a> {
    pub key: &'a str,
    pub tape: &'a str,
    pub text: &'a str,
    pub cable: bool,
    pub added_by: &'a str,
    pub copies: u32,
    pub png: &'a [u8],
}

pub struct Store(Connection);

mod accounts;

/// Each step brings the database one version further.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE entry (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        key      TEXT    NOT NULL UNIQUE,
        position INTEGER NOT NULL,
        tape     TEXT    NOT NULL,
        text     TEXT    NOT NULL,
        cable    INTEGER NOT NULL,
        added_by TEXT    NOT NULL,
        copies   INTEGER NOT NULL,
        png      BLOB    NOT NULL,
        state    TEXT    NOT NULL
                 CHECK (state IN ('waiting', 'printing', 'interrupted', 'printed', 'removed')),
        added_at INTEGER NOT NULL DEFAULT (unixepoch())
    );
",
    "
    CREATE TABLE template (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        version  INTEGER NOT NULL DEFAULT 1,
        name     TEXT    NOT NULL,
        tape     TEXT    NOT NULL,
        text     TEXT    NOT NULL,
        cable    INTEGER NOT NULL,
        height   INTEGER NOT NULL,
        saved_by TEXT    NOT NULL,
        deleted  INTEGER NOT NULL DEFAULT 0,
        png      BLOB    NOT NULL
    );
",
    "
    ALTER TABLE template ADD COLUMN before TEXT;
    ALTER TABLE template ADD COLUMN after  TEXT;
    -- Rows are never changed: an edited copy is a new row.
    CREATE TABLE picture (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        original INTEGER REFERENCES picture(id),
        data     BLOB    NOT NULL
    );
",
    // `NULL` in rows saved before layouts, which only had `cable`.
    "ALTER TABLE template ADD COLUMN layout TEXT;",
    "
    CREATE TABLE user (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        name     TEXT    NOT NULL UNIQUE COLLATE NOCASE,
        -- Empty after a reset, until a new password is chosen.
        password TEXT    NOT NULL,
        admin    INTEGER NOT NULL
    );
    -- Tokens are only stored hashed.
    CREATE TABLE session (
        token   BLOB    PRIMARY KEY,
        user    INTEGER NOT NULL,
        expires INTEGER NOT NULL
    );
    -- An invitation, or with `user` set, a link to choose a new password.
    CREATE TABLE link (
        token   BLOB    PRIMARY KEY,
        user    INTEGER,
        expires INTEGER NOT NULL
    );
",
];
/// Space the stored pictures may take.
const MAX_PICTURE_BYTES: i64 = 500 * 1024 * 1024;
/// Saved labels, deleted ones included.
const MAX_TEMPLATES: u32 = 500;

pub struct Template {
    pub id: i64,
    pub version: u32,
    pub name: String,
    pub design: Design,
    pub saved_by: String,
    pub deleted: bool,
    pub png: Vec<u8>,
}

const COLUMNS: &str = "id, tape, text, added_by, copies, state, png";

fn to_json(picture: &Option<PictureUse>) -> Option<String> {
    picture.as_ref().and_then(|p| serde_json::to_string(p).ok())
}

/// A picture that can't be read is left out rather than losing the library.
fn from_json(json: Option<String>) -> Option<PictureUse> {
    json.and_then(|j| serde_json::from_str(&j).ok())
}

fn layout(json: Option<String>, cable: bool) -> Layout {
    json.and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or(if cable {
            // The fixed 192 px flag of earlier versions.
            Layout::Flag { diameter_mm: 8.62 }
        } else {
            Layout::Plain
        })
}

fn entry(row: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        tape: row.get(1)?,
        text: row.get(2)?,
        added_by: row.get(3)?,
        copies: row.get(4)?,
        state: match row.get::<_, String>(5)?.as_str() {
            "printing" => EntryState::Printing,
            "interrupted" => EntryState::Interrupted,
            _ => EntryState::Waiting,
        },
        png: row.get(6)?,
    })
}

/// Fails with `Changed` unless exactly one row was updated.
fn one(rows: usize) -> Result<(), StoreError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(StoreError::Changed)
    }
}

impl Store {
    /// For an administration command beside a running server, which must not
    /// treat that server's print as interrupted.
    pub fn open_beside(path: &Path) -> Result<Self, StoreError> {
        Ok(Self(Connection::open(path)?))
    }

    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut db: Connection) -> Result<Self, StoreError> {
        let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (number, step) in (1u32..).zip(MIGRATIONS).skip(version as usize) {
            let tx = db.transaction()?;
            tx.execute_batch(step)?;
            tx.pragma_update(None, "user_version", number)?;
            tx.commit()?;
        }
        // A print that was running when the program stopped may be half done.
        db.execute(
            "UPDATE entry SET state = 'interrupted' WHERE state = 'printing'",
            [],
        )?;
        // Finished rows are only kept so a repeated request stays harmless.
        db.execute(
            "DELETE FROM entry WHERE state IN ('printed', 'removed')
             AND added_at < unixepoch() - 30 * 86400",
            [],
        )?;
        Ok(Self(db))
    }

    /// Waiting, printing and interrupted entries, in queue order.
    pub fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        let mut query = self.0.prepare(&format!(
            "SELECT {COLUMNS} FROM entry
             WHERE state IN ('waiting', 'printing', 'interrupted') ORDER BY position, id"
        ))?;
        let rows = query.query_map([], entry)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn has_key(&self, key: &str) -> Result<bool, StoreError> {
        Ok(self
            .0
            .query_row("SELECT 1 FROM entry WHERE key = ?1", [key], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Adds a label, unless one with the same key was added before.
    /// Adds the labels in order, all or none. Those whose key was used
    /// before are skipped.
    pub fn add(&mut self, labels: &[New]) -> Result<(), StoreError> {
        let tx = self.0.transaction()?;
        for new in labels {
            let known = tx
                .query_row("SELECT 1 FROM entry WHERE key = ?1", [new.key], |_| Ok(()))
                .optional()?;
            if known.is_some() {
                continue;
            }
            let count: u32 = tx.query_row(
                "SELECT count(*) FROM entry WHERE state IN ('waiting', 'interrupted')",
                [],
                |r| r.get(0),
            )?;
            if count >= MAX_ENTRIES {
                return Err(StoreError::Full);
            }
            tx.execute(
                "INSERT INTO entry (key, position, tape, text, cable, added_by, copies, png, state)
                 VALUES (?1, (SELECT coalesce(max(position), 0) + 1 FROM entry),
                         ?2, ?3, ?4, ?5, ?6, ?7, 'waiting')",
                params![
                    new.key,
                    new.tape,
                    new.text,
                    new.cable,
                    new.added_by,
                    new.copies,
                    new.png
                ],
            )?;
        }
        Ok(tx.commit()?)
    }

    pub fn remove(&self, id: i64) -> Result<(), StoreError> {
        one(self.0.execute(
            "UPDATE entry SET state = 'removed'
             WHERE id = ?1 AND state IN ('waiting', 'interrupted')",
            [id],
        )?)
    }

    pub fn set_copies(&self, id: i64, copies: u32) -> Result<(), StoreError> {
        one(self.0.execute(
            "UPDATE entry SET copies = ?2 WHERE id = ?1 AND state = 'waiting'",
            params![id, copies],
        )?)
    }

    /// Swaps a waiting label with its neighbour for the same tape.
    pub fn shift(&mut self, id: i64, up: bool) -> Result<(), StoreError> {
        let tx = self.0.transaction()?;
        let (position, tape): (i64, String) = tx
            .query_row(
                "SELECT position, tape FROM entry WHERE id = ?1 AND state = 'waiting'",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(StoreError::Changed)?;
        let (compare, order) = if up { ("<", "DESC") } else { (">", "ASC") };
        let neighbour: Option<(i64, i64)> = tx
            .query_row(
                &format!(
                    "SELECT id, position FROM entry
                     WHERE state = 'waiting' AND tape = ?1 AND position {compare} ?2
                     ORDER BY position {order} LIMIT 1"
                ),
                params![tape, position],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((other, other_position)) = neighbour {
            let set = "UPDATE entry SET position = ?2 WHERE id = ?1";
            tx.execute(set, params![id, other_position])?;
            tx.execute(set, params![other, position])?;
        }
        Ok(tx.commit()?)
    }

    /// Puts an interrupted label at the end of the queue.
    pub fn requeue(&self, id: i64) -> Result<(), StoreError> {
        one(self.0.execute(
            "UPDATE entry SET state = 'waiting',
                    position = (SELECT max(position) + 1 FROM entry)
             WHERE id = ?1 AND state = 'interrupted'",
            [id],
        )?)
    }

    /// Moves exactly these labels from waiting to printing, or none of them.
    pub fn claim(&mut self, tape: &str, items: &[Item]) -> Result<Vec<Entry>, StoreError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let busy: u32 = tx.query_row(
            "SELECT count(*) FROM entry WHERE state = 'printing'",
            [],
            |r| r.get(0),
        )?;
        if busy > 0 {
            return Err(StoreError::Busy);
        }
        let mut claimed = Vec::with_capacity(items.len());
        for item in items {
            // A repeated id fails here, because it is no longer waiting.
            one(tx.execute(
                "UPDATE entry SET state = 'printing'
                 WHERE id = ?1 AND copies = ?2 AND tape = ?3 AND state = 'waiting'",
                params![item.id, item.copies, tape],
            )?)?;
            claimed.push(tx.query_row(
                &format!("SELECT {COLUMNS} FROM entry WHERE id = ?1"),
                [item.id],
                entry,
            )?);
        }
        tx.commit()?;
        Ok(claimed)
    }

    /// Records what became of a label that was printing.
    pub fn finish(&self, id: i64, outcome: Outcome) -> Result<(), StoreError> {
        let state = match outcome {
            Outcome::Printed => "printed",
            Outcome::Interrupted => "interrupted",
            Outcome::NotStarted => "waiting",
        };
        one(self.0.execute(
            "UPDATE entry SET state = ?2 WHERE id = ?1 AND state = 'printing'",
            params![id, state],
        )?)
    }
}

impl Store {
    pub fn templates(&self) -> Result<Vec<Template>, StoreError> {
        let mut query = self.0.prepare(
            "SELECT id, version, name, tape, text, cable, height, saved_by, deleted, png,
                    before, after, layout
             FROM template ORDER BY name COLLATE NOCASE, id",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Template {
                id: r.get(0)?,
                version: r.get(1)?,
                name: r.get(2)?,
                design: Design {
                    tape: r.get(3)?,
                    text: r.get(4)?,
                    layout: layout(r.get(12)?, r.get(5)?),
                    height_px: r.get(6)?,
                    before: from_json(r.get(10)?),
                    after: from_json(r.get(11)?),
                },
                saved_by: r.get(7)?,
                deleted: r.get(8)?,
                png: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Saves a new label, or changes one if it still has the given version.
    pub fn save_template(
        &self,
        replaces: Option<(i64, u32)>,
        name: &str,
        design: &Design,
        saved_by: &str,
        png: &[u8],
    ) -> Result<(i64, u32), StoreError> {
        let Design {
            tape,
            text,
            layout,
            height_px,
            before,
            after,
        } = design;
        let (before, after) = (to_json(before), to_json(after));
        let cable = *layout != Layout::Plain;
        let layout = serde_json::to_string(layout).ok();
        if let Some((id, version)) = replaces {
            let rows = self.0.execute(
                "UPDATE template SET version = version + 1, name = ?3, tape = ?4, text = ?5,
                        cable = ?6, height = ?7, saved_by = ?8, png = ?9, before = ?10, after = ?11,
                        layout = ?12
                 WHERE id = ?1 AND version = ?2 AND NOT deleted",
                params![
                    id, version, name, tape, text, cable, height_px, saved_by, png, before, after,
                    layout
                ],
            )?;
            return if rows == 1 {
                Ok((id, version + 1))
            } else {
                Err(StoreError::Outdated)
            };
        }
        let count: u32 = self
            .0
            .query_row("SELECT count(*) FROM template", [], |r| r.get(0))?;
        if count >= MAX_TEMPLATES {
            return Err(StoreError::LibraryFull);
        }
        self.0.execute(
            "INSERT INTO template (name, tape, text, cable, height, saved_by, png, before, after, layout)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                name, tape, text, cable, height_px, saved_by, png, before, after, layout
            ],
        )?;
        Ok((self.0.last_insert_rowid(), 1))
    }

    /// Stores a file and returns its id and the id of its original.
    pub fn add_picture(
        &self,
        original: Option<i64>,
        data: &[u8],
    ) -> Result<(i64, i64), StoreError> {
        let used: i64 = self.0.query_row(
            "SELECT coalesce(sum(length(data)), 0) FROM picture",
            [],
            |r| r.get(0),
        )?;
        if used.saturating_add(data.len() as i64) > MAX_PICTURE_BYTES {
            return Err(StoreError::PicturesFull);
        }
        // A copy of a copy still points at the first import.
        let original = match original {
            Some(id) => Some(
                self.0
                    .query_row(
                        "SELECT coalesce(original, id) FROM picture WHERE id = ?1",
                        [id],
                        |r| r.get::<_, i64>(0),
                    )
                    .optional()?
                    .ok_or(StoreError::NoPicture)?,
            ),
            None => None,
        };
        self.0.execute(
            "INSERT INTO picture (original, data) VALUES (?1, ?2)",
            params![original, data],
        )?;
        let id = self.0.last_insert_rowid();
        Ok((id, original.unwrap_or(id)))
    }

    pub fn picture(&self, id: i64) -> Result<Vec<u8>, StoreError> {
        self.0
            .query_row("SELECT data FROM picture WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or(StoreError::NoPicture)
    }

    /// Deletes or restores a saved label.
    pub fn delete_template(&self, id: i64, version: u32, deleted: bool) -> Result<(), StoreError> {
        let rows = self.0.execute(
            "UPDATE template SET version = version + 1, deleted = ?3
             WHERE id = ?1 AND version = ?2",
            params![id, version, deleted],
        )?;
        if rows == 1 {
            Ok(())
        } else {
            Err(StoreError::Outdated)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Printed,
    Interrupted,
    NotStarted,
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn memory() -> Store {
        Store::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn add(store: &mut Store, key: &str) {
        let new = New {
            key,
            tape: "TZe-251",
            text: key,
            cable: false,
            added_by: "test",
            copies: 1,
            png: &[],
        };
        store.add(&[new]).unwrap();
    }

    fn texts(store: &Store) -> Vec<String> {
        store
            .entries()
            .unwrap()
            .into_iter()
            .map(|e| e.text)
            .collect()
    }

    #[test]
    fn adds_once_and_reorders() {
        let mut store = memory();
        add(&mut store, "a");
        add(&mut store, "b");
        add(&mut store, "a");
        assert_eq!(texts(&store), ["a", "b"]);
        let b = store.entries().unwrap()[1].id;
        store.shift(b, true).unwrap();
        assert_eq!(texts(&store), ["b", "a"]);
        store.shift(b, true).unwrap();
        assert_eq!(texts(&store), ["b", "a"]);
    }

    #[test]
    fn claims_all_or_nothing_and_only_once() {
        let mut store = memory();
        add(&mut store, "a");
        add(&mut store, "b");
        let items: Vec<Item> = store
            .entries()
            .unwrap()
            .iter()
            .map(|e| Item {
                id: e.id,
                copies: 1,
            })
            .collect();

        store.set_copies(items[1].id, 2).unwrap();
        assert!(matches!(
            store.claim("TZe-251", &items),
            Err(StoreError::Changed)
        ));
        assert!(
            store
                .entries()
                .unwrap()
                .iter()
                .all(|e| e.state == EntryState::Waiting)
        );

        store.set_copies(items[1].id, 1).unwrap();
        assert_eq!(store.claim("TZe-251", &items).unwrap().len(), 2);
        assert!(matches!(
            store.claim("TZe-251", &items),
            Err(StoreError::Busy)
        ));
        assert!(matches!(
            store.remove(items[0].id),
            Err(StoreError::Changed)
        ));
    }

    #[test]
    fn a_restart_marks_printing_labels_interrupted() {
        let mut store = memory();
        add(&mut store, "a");
        let id = store.entries().unwrap()[0].id;
        store.claim("TZe-251", &[Item { id, copies: 1 }]).unwrap();
        let store = Store::prepare(store.0).unwrap();
        assert_eq!(store.entries().unwrap()[0].state, EntryState::Interrupted);
        store.requeue(id).unwrap();
        assert_eq!(store.entries().unwrap()[0].state, EntryState::Waiting);
    }
}
