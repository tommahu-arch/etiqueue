//! Local accounts: passwords, sessions, invitations and limits.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use etiqueue_app::api::{Access, Accounts, Caller, CurrentUser, UserView};
use sha2::{Digest, Sha256};

use crate::store::Store;
use crate::worker::lock;

pub const COOKIE: &str = "etiqueue_session";
const MIN_PASSWORD: usize = 10;
const MAX_PASSWORD: usize = 128;
const MAX_NAME: usize = 40;
/// Failed tries allowed within `WINDOW`.
const PER_ACCOUNT: u32 = 10;
const PER_ADDRESS: u32 = 30;
const WINDOW: Duration = Duration::from_secs(15 * 60);
/// What Argon2id's defaults write, as OWASP recommends. Other hashes are
/// replaced at the next sign-in.
const PARAMETERS: &str = "$argon2id$v=19$m=19456,t=2,p=1$";
/// Said for a wrong name and a wrong password alike.
const WRONG: &str = "wrong name or password";

/// Counts tries by name and by address.
#[derive(Default)]
struct Limits(HashMap<String, (u32, Instant)>);

impl Limits {
    /// Counts one try, or refuses it.
    fn count(&mut self, key: String, limit: u32) -> Result<(), String> {
        if self.0.len() > 10_000 {
            self.0.retain(|_, (_, since)| since.elapsed() < WINDOW);
        }
        let entry = self.0.entry(key).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= WINDOW {
            *entry = (0, Instant::now());
        }
        if entry.0 >= limit {
            return Err("too many tries: wait 15 minutes".into());
        }
        entry.0 += 1;
        Ok(())
    }
}

pub struct Local {
    store: Arc<Mutex<Store>>,
    limits: Mutex<Limits>,
    /// Hashing one password at a time bounds the memory it takes.
    hashing: Mutex<()>,
    /// Checked for unknown names, so that they take as long as known ones.
    decoy: String,
    /// Needed to create the first account.
    setup_code: Option<String>,
    /// Send the cookie over HTTPS only.
    secure: bool,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(text)?;
    Ok(bytes)
}

/// A secret for a cookie or a link, and what is stored of it.
fn new_token() -> Result<(String, Vec<u8>), String> {
    let token = URL_SAFE_NO_PAD.encode(random::<32>()?);
    let stored = digest(&token);
    Ok((token, stored))
}

pub fn digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn check_password(password: &str) -> Result<(), String> {
    let length = password.chars().count();
    if (MIN_PASSWORD..=MAX_PASSWORD).contains(&length) {
        Ok(())
    } else {
        Err(format!(
            "a password has {MIN_PASSWORD} to {MAX_PASSWORD} characters"
        ))
    }
}

fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(format!("a name has 1 to {MAX_NAME} characters"));
    }
    Ok(name)
}

fn admin(caller: &Caller) -> Result<&CurrentUser, String> {
    caller
        .user
        .as_ref()
        .filter(|u| u.admin)
        .ok_or_else(|| "only the administrator can do that".into())
}

/// Makes a link for a forgotten password, from the command line.
pub fn reset_token(store: &mut Store, name: &str) -> Result<String, String> {
    let account = store
        .account(name)
        .map_err(text)?
        .ok_or("there is no user with that name")?;
    let (token, stored) = new_token()?;
    store.reset(account.id, &stored).map_err(text)?;
    Ok(token)
}

impl Local {
    pub fn new(store: Arc<Mutex<Store>>, secure: bool) -> Result<Self, String> {
        let empty = lock(&store).accounts().map_err(text)?.is_empty();
        let setup_code = if empty {
            Some(URL_SAFE_NO_PAD.encode(random::<12>()?))
        } else {
            None
        };
        let decoy = Argon2::default()
            .hash_password(&random::<16>()?)
            .map_err(text)?
            .to_string();
        Ok(Self {
            store,
            limits: Mutex::default(),
            hashing: Mutex::default(),
            decoy,
            setup_code,
            secure,
        })
    }

    /// The code to show in the log, while there is no account.
    pub fn setup_code(&self) -> Option<&str> {
        self.setup_code.as_deref()
    }

    /// Who a session token belongs to.
    pub fn user(&self, token: &str) -> Result<Option<CurrentUser>, String> {
        let stored = digest(token);
        let account = lock(&self.store).session(&stored).map_err(text)?;
        Ok(account.map(|a| CurrentUser {
            id: a.id,
            name: a.name,
            admin: a.admin,
            session: stored,
        }))
    }

    fn hash(&self, password: &str) -> Result<String, String> {
        check_password(password)?;
        let _one = lock(&self.hashing);
        Ok(Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(text)?
            .to_string())
    }

    fn matches(&self, password: &str, hash: &str) -> bool {
        let _one = lock(&self.hashing);
        PasswordHash::new(hash).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    }

    fn cookie(&self, value: &str, seconds: u32) -> String {
        let secure = if self.secure { "; Secure" } else { "" };
        format!("{COOKIE}={value}; Path=/; Max-Age={seconds}; HttpOnly; SameSite=Strict{secure}")
    }

    /// Starts a session and returns the cookie for it.
    fn start(&self, user: i64) -> Result<String, String> {
        let (token, stored) = new_token()?;
        lock(&self.store).add_session(&stored, user).map_err(text)?;
        Ok(self.cookie(&token, 30 * 86400))
    }

    fn try_from(&self, address: IpAddr) -> Result<(), String> {
        lock(&self.limits).count(format!("address {address}"), PER_ADDRESS)
    }
}

impl Accounts for Local {
    fn access(&self, caller: &Caller) -> Result<Access, String> {
        Ok(match &caller.user {
            Some(user) => Access::SignedIn {
                name: user.name.clone(),
                admin: user.admin,
            },
            None => Access::SignedOut {
                setup: lock(&self.store).accounts().map_err(text)?.is_empty(),
            },
        })
    }

    fn sign_in(&self, caller: &Caller, name: &str, password: &str) -> Result<String, String> {
        self.try_from(caller.address)?;
        let name = name.trim();
        if name.chars().count() > MAX_NAME || password.chars().count() > MAX_PASSWORD {
            return Err(WRONG.into());
        }
        let key = format!("name {}", name.to_lowercase());
        lock(&self.limits).count(key.clone(), PER_ACCOUNT)?;
        let account = lock(&self.store).account(name).map_err(text)?;
        // A reset account has no hash until the new password is chosen.
        let account = account.filter(|a| !a.password.is_empty());
        let hash = account.as_ref().map_or(&self.decoy, |a| &a.password);
        let right = self.matches(password, hash);
        let Some(account) = account.filter(|_| right) else {
            return Err(WRONG.into());
        };
        lock(&self.limits).0.remove(&key);
        if !account.password.starts_with(PARAMETERS) {
            let hash = self.hash(password)?;
            lock(&self.store)
                .set_password(account.id, &hash)
                .map_err(text)?;
        }
        self.start(account.id)
    }

    fn set_up(
        &self,
        caller: &Caller,
        code: &str,
        name: &str,
        password: &str,
    ) -> Result<String, String> {
        self.try_from(caller.address)?;
        if self.setup_code.as_deref() != Some(code.trim()) {
            return Err("wrong setup code: it is in the server's log".into());
        }
        let name = check_name(name)?;
        let hash = self.hash(password)?;
        let id = lock(&self.store).first_account(name, &hash).map_err(text)?;
        self.start(id)
    }

    fn link_name(&self, caller: &Caller, token: &str) -> Result<Option<String>, String> {
        self.try_from(caller.address)?;
        lock(&self.store).link(&digest(token)).map_err(text)
    }

    fn use_link(
        &self,
        caller: &Caller,
        token: &str,
        name: &str,
        password: &str,
    ) -> Result<String, String> {
        self.try_from(caller.address)?;
        let token = digest(token);
        // Refuse a dead link before spending time on the hash.
        let reset = lock(&self.store).link(&token).map_err(text)?;
        let name = match &reset {
            Some(name) => name.as_str(),
            None => check_name(name)?,
        };
        let hash = self.hash(password)?;
        let id = lock(&self.store)
            .use_link(&token, name, &hash)
            .map_err(text)?;
        self.start(id)
    }

    fn sign_out(&self, caller: &Caller) -> Result<String, String> {
        if let Some(user) = &caller.user {
            lock(&self.store).end_session(&user.session).map_err(text)?;
        }
        Ok(self.cookie("", 0))
    }

    fn users(&self, caller: &Caller) -> Result<Vec<UserView>, String> {
        let me = admin(caller)?.id;
        Ok(lock(&self.store)
            .accounts()
            .map_err(text)?
            .into_iter()
            .map(|a| UserView {
                id: a.id,
                name: a.name,
                admin: a.admin,
                me: a.id == me,
            })
            .collect())
    }

    fn invite(&self, caller: &Caller) -> Result<String, String> {
        admin(caller)?;
        let (token, stored) = new_token()?;
        lock(&self.store).add_invitation(&stored).map_err(text)?;
        Ok(token)
    }

    fn reset(&self, caller: &Caller, user: i64) -> Result<String, String> {
        if admin(caller)?.id == user {
            return Err("reset your own password from the command line".into());
        }
        let (token, stored) = new_token()?;
        lock(&self.store).reset(user, &stored).map_err(text)?;
        Ok(token)
    }

    fn remove_user(&self, caller: &Caller, user: i64) -> Result<(), String> {
        if admin(caller)?.id == user {
            return Err("you can't remove yourself".into());
        }
        lock(&self.store).remove_user(user).map_err(text)
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    const PASSWORD: &str = "correct horse battery";

    fn local() -> Local {
        Local::new(Arc::new(Mutex::new(crate::store::tests::memory())), true).unwrap()
    }

    fn caller(accounts: &Local, cookie: Option<&str>) -> Caller {
        let token = cookie.and_then(|c| c.split_once('=')?.1.split_once(';').map(|p| p.0));
        Caller {
            open: false,
            user: token.and_then(|t| accounts.user(t).unwrap()),
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn set_up(accounts: &Local) -> Caller {
        let code = accounts.setup_code().unwrap().to_string();
        let cookie = accounts
            .set_up(&caller(accounts, None), &code, "Admin", PASSWORD)
            .unwrap();
        assert!(cookie.ends_with("HttpOnly; SameSite=Strict; Secure"));
        caller(accounts, Some(&cookie))
    }

    #[test]
    fn the_first_account_needs_the_code_and_is_the_administrator() {
        let accounts = local();
        let stranger = caller(&accounts, None);
        assert!(
            accounts
                .set_up(&stranger, "guess", "Eve", PASSWORD)
                .is_err()
        );
        let admin = set_up(&accounts);
        assert!(admin.user.as_ref().unwrap().admin);
        let code = accounts.setup_code().unwrap();
        assert!(accounts.set_up(&stranger, code, "Eve", PASSWORD).is_err());
    }

    #[test]
    fn invitations_work_once_and_removal_ends_sessions() {
        let accounts = local();
        let admin = set_up(&accounts);
        let stranger = caller(&accounts, None);
        assert!(accounts.invite(&stranger).is_err());
        let link = accounts.invite(&admin).unwrap();
        // A taken name or weak password leaves the link usable.
        assert!(
            accounts
                .use_link(&stranger, &link, "admin", PASSWORD)
                .is_err()
        );
        assert!(accounts.use_link(&stranger, &link, "Bea", "short").is_err());
        let cookie = accounts
            .use_link(&stranger, &link, "Bea", PASSWORD)
            .unwrap();
        assert!(accounts.use_link(&stranger, &link, "Cy", PASSWORD).is_err());
        let bea = caller(&accounts, Some(&cookie));
        assert!(accounts.users(&bea).is_err());
        let id = bea.user.unwrap().id;
        accounts.remove_user(&admin, id).unwrap();
        assert!(caller(&accounts, Some(&cookie)).user.is_none());
        assert!(accounts.sign_in(&stranger, "Bea", PASSWORD).is_err());
    }

    #[test]
    fn a_reset_ends_sessions_and_the_old_password() {
        let accounts = local();
        let admin = set_up(&accounts);
        let stranger = caller(&accounts, None);
        let link = accounts.invite(&admin).unwrap();
        let cookie = accounts
            .use_link(&stranger, &link, "Bea", PASSWORD)
            .unwrap();
        let id = caller(&accounts, Some(&cookie)).user.unwrap().id;
        let reset = accounts.reset(&admin, id).unwrap();
        assert!(caller(&accounts, Some(&cookie)).user.is_none());
        assert!(accounts.sign_in(&stranger, "Bea", PASSWORD).is_err());
        assert_eq!(
            accounts.link_name(&stranger, &reset).unwrap().as_deref(),
            Some("Bea")
        );
        accounts
            .use_link(&stranger, &reset, "ignored", "another long one")
            .unwrap();
        let cookie = accounts
            .sign_in(&stranger, "bea", "another long one")
            .unwrap();
        let bea = caller(&accounts, Some(&cookie));
        accounts.sign_out(&bea).unwrap();
        assert!(caller(&accounts, Some(&cookie)).user.is_none());
    }

    #[test]
    fn guessing_is_limited() {
        let accounts = local();
        set_up(&accounts);
        let stranger = caller(&accounts, None);
        for _ in 0..PER_ACCOUNT {
            assert_eq!(
                accounts.sign_in(&stranger, "nobody", "wrong password"),
                Err(WRONG.into())
            );
        }
        let refused = accounts.sign_in(&stranger, "nobody", "wrong password");
        assert!(refused.unwrap_err().contains("too many"));
    }
}
