//! Users, sessions and one-time links.

use rusqlite::{OptionalExtension, Transaction, params};

use super::{Store, StoreError};

const SESSION_SECONDS: i64 = 30 * 86400;
const LINK_SECONDS: i64 = 48 * 3600;

pub struct Account {
    pub id: i64,
    pub name: String,
    pub password: String,
    pub admin: bool,
}

fn account(row: &rusqlite::Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: row.get(0)?,
        name: row.get(1)?,
        password: row.get(2)?,
        admin: row.get(3)?,
    })
}

fn insert(tx: &Transaction, name: &str, password: &str, admin: bool) -> Result<i64, StoreError> {
    let added = tx.execute(
        "INSERT OR IGNORE INTO user (name, password, admin) VALUES (?1, ?2, ?3)",
        params![name, password, admin],
    )?;
    if added == 1 {
        Ok(tx.last_insert_rowid())
    } else {
        Err(StoreError::NameTaken)
    }
}

impl Store {
    pub fn accounts(&self) -> Result<Vec<Account>, StoreError> {
        let mut query = self
            .0
            .prepare("SELECT id, name, password, admin FROM user ORDER BY name COLLATE NOCASE")?;
        let rows = query.query_map([], account)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn account(&self, name: &str) -> Result<Option<Account>, StoreError> {
        Ok(self
            .0
            .query_row(
                "SELECT id, name, password, admin FROM user WHERE name = ?1",
                [name],
                account,
            )
            .optional()?)
    }

    /// Creates the administrator, only while there is no user at all.
    pub fn first_account(&mut self, name: &str, password: &str) -> Result<i64, StoreError> {
        let tx = self.0.transaction()?;
        let users: u32 = tx.query_row("SELECT count(*) FROM user", [], |r| r.get(0))?;
        if users > 0 {
            return Err(StoreError::Changed);
        }
        let id = insert(&tx, name, password, true)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn set_password(&self, user: i64, password: &str) -> Result<(), StoreError> {
        self.0.execute(
            "UPDATE user SET password = ?2 WHERE id = ?1",
            params![user, password],
        )?;
        Ok(())
    }

    pub fn add_session(&self, token: &[u8], user: i64) -> Result<(), StoreError> {
        self.0
            .execute("DELETE FROM session WHERE expires <= unixepoch()", [])?;
        self.0.execute(
            "INSERT INTO session (token, user, expires) VALUES (?1, ?2, unixepoch() + ?3)",
            params![token, user, SESSION_SECONDS],
        )?;
        Ok(())
    }

    pub fn session(&self, token: &[u8]) -> Result<Option<Account>, StoreError> {
        Ok(self
            .0
            .query_row(
                "SELECT user.id, name, password, admin FROM session
                 JOIN user ON user.id = session.user
                 WHERE token = ?1 AND expires > unixepoch()",
                [token],
                account,
            )
            .optional()?)
    }

    pub fn end_session(&self, token: &[u8]) -> Result<(), StoreError> {
        self.0
            .execute("DELETE FROM session WHERE token = ?1", [token])?;
        Ok(())
    }

    pub fn add_invitation(&self, token: &[u8]) -> Result<(), StoreError> {
        self.0.execute(
            "INSERT INTO link (token, user, expires) VALUES (?1, NULL, unixepoch() + ?2)",
            params![token, LINK_SECONDS],
        )?;
        Ok(())
    }

    /// Makes the old password useless, ends the user's sessions and stores a
    /// link to choose a new password.
    pub fn reset(&mut self, user: i64, token: &[u8]) -> Result<(), StoreError> {
        let tx = self.0.transaction()?;
        if tx.execute("UPDATE user SET password = '' WHERE id = ?1", [user])? != 1 {
            return Err(StoreError::Changed);
        }
        tx.execute("DELETE FROM session WHERE user = ?1", [user])?;
        tx.execute("DELETE FROM link WHERE user = ?1", [user])?;
        tx.execute(
            "INSERT INTO link (token, user, expires) VALUES (?1, ?2, unixepoch() + ?3)",
            params![token, user, LINK_SECONDS],
        )?;
        Ok(tx.commit()?)
    }

    pub fn remove_user(&mut self, user: i64) -> Result<(), StoreError> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM session WHERE user = ?1", [user])?;
        tx.execute("DELETE FROM link WHERE user = ?1", [user])?;
        if tx.execute("DELETE FROM user WHERE id = ?1", [user])? != 1 {
            return Err(StoreError::Changed);
        }
        Ok(tx.commit()?)
    }

    /// For a valid link, the name it resets, or `None` for an invitation.
    pub fn link(&self, token: &[u8]) -> Result<Option<String>, StoreError> {
        self.0
            .query_row(
                "SELECT user.name FROM link LEFT JOIN user ON user.id = link.user
                 WHERE token = ?1 AND expires > unixepoch()",
                [token],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(StoreError::BadLink)
    }

    /// Spends a link: creates the invited user under `name`, or sets the new
    /// password. The link stays if this fails.
    pub fn use_link(
        &mut self,
        token: &[u8],
        name: &str,
        password: &str,
    ) -> Result<i64, StoreError> {
        let tx = self.0.transaction()?;
        let user: Option<i64> = tx
            .query_row(
                "DELETE FROM link WHERE token = ?1 AND expires > unixepoch() RETURNING user",
                [token],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(StoreError::BadLink)?;
        let id = match user {
            Some(id) => {
                tx.execute(
                    "UPDATE user SET password = ?2 WHERE id = ?1",
                    params![id, password],
                )?;
                id
            }
            None => insert(&tx, name, password, false)?,
        };
        tx.commit()?;
        Ok(id)
    }
}
