//! What the browser can ask the server to do.
//!
//! Server functions are public web addresses, so the service behind them
//! checks every input.

use etiqueue_core::{Layout, PictureEdit};
use leptos::prelude::*;
use leptos::server_fn::codec::{Json, MultipartData, MultipartFormData};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueueView {
    pub printer: PrinterView,
    /// Printing goes to files, not to a printer.
    pub test_mode: bool,
    /// The tape list. The first is the default.
    pub tapes: Vec<TapeView>,
    /// Waiting, printing and interrupted labels, in queue order.
    pub entries: Vec<EntryView>,
    /// How the last print went.
    pub notice: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapeView {
    pub name: String,
    pub printable_px: u32,
}

/// What a label looks like, as edited and as saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub tape: String,
    pub text: String,
    pub layout: Layout,
    /// Height of the inked text in printer pixels.
    pub height_px: u32,
    /// Pictures at the two ends of the label.
    pub before: Option<PictureUse>,
    pub after: Option<PictureUse>,
}

/// The largest picture file that can be uploaded.
pub const MAX_UPLOAD: usize = 10 * 1024 * 1024;

/// A stored picture and how to print it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureUse {
    pub id: i64,
    /// The first import this is an edited copy of, or `id` itself.
    pub original: i64,
    pub edit: PictureEdit,
}

/// A stored file, as it was uploaded.
pub struct PictureFile {
    pub media_type: &'static str,
    pub file_name: String,
    pub data: Vec<u8>,
}

/// Many labels from one design. The key is used as for a single label.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    pub label: NewLabel,
    pub field: String,
    pub values: Vec<String>,
}

/// A saved label.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateView {
    pub id: i64,
    /// Goes up with every change, so an outdated save is refused.
    pub version: u32,
    pub name: String,
    pub design: Design,
    pub saved_by: String,
    pub deleted: bool,
    pub image: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TemplateChange {
    /// The id and version being changed, or `None` for a new one.
    pub replaces: Option<(i64, u32)>,
    pub name: String,
    pub design: Design,
    pub saved_by: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrinterView {
    pub ready: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryState {
    Waiting,
    Printing,
    Interrupted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntryView {
    pub id: i64,
    pub tape: String,
    pub text: String,
    pub added_by: String,
    pub copies: u32,
    pub length_mm: f32,
    pub state: EntryState,
    /// The label as it will be printed, as a `data:` address.
    pub image: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewLabel {
    /// The same key adds a label only once.
    pub key: String,
    pub design: Design,
    pub added_by: String,
    pub copies: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Separation {
    CutLine,
    Gap,
}

/// One label in a plan, with the number of copies shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub copies: u32,
}

/// What the user confirms before printing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub tape: String,
    pub separation: Separation,
    pub items: Vec<Item>,
    /// One line for each item: copies, text and who added it.
    pub rows: Vec<String>,
    pub strips: Vec<StripView>,
    pub total_mm: f32,
    /// Blank tape at the start of the print jobs, included in the total.
    pub lead_mm: f32,
    pub warnings: Vec<String>,
    /// Why this can't be printed now.
    pub blocked: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StripView {
    pub image: String,
    pub length_mm: f32,
}

/// Who is looking at the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Access {
    /// Sign-in is turned off, for one person on the server's own machine.
    Open,
    SignedIn {
        name: String,
        admin: bool,
    },
    /// `setup` while there is no account yet.
    SignedOut {
        setup: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserView {
    pub id: i64,
    pub name: String,
    pub admin: bool,
    pub me: bool,
}

#[cfg(feature = "ssr")]
#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: i64,
    pub name: String,
    pub admin: bool,
    /// The stored form of this session's token.
    pub session: Vec<u8>,
}

/// Who sent a request. The server attaches it to every request.
#[cfg(feature = "ssr")]
#[derive(Clone, Debug)]
pub struct Caller {
    /// Sign-in is turned off.
    pub open: bool,
    pub user: Option<CurrentUser>,
    pub address: std::net::IpAddr,
}

/// Sign-in, implemented by the server. These calls block. Those that start or
/// end a session return the cookie to set, and those that make a link return
/// its token.
#[cfg(feature = "ssr")]
pub trait Accounts: Send + Sync {
    fn access(&self, caller: &Caller) -> Result<Access, String>;
    fn sign_in(&self, caller: &Caller, name: &str, password: &str) -> Result<String, String>;
    fn set_up(
        &self,
        caller: &Caller,
        code: &str,
        name: &str,
        password: &str,
    ) -> Result<String, String>;
    /// The user a link resets, or `None` for an invitation.
    fn link_name(&self, caller: &Caller, token: &str) -> Result<Option<String>, String>;
    fn use_link(
        &self,
        caller: &Caller,
        token: &str,
        name: &str,
        password: &str,
    ) -> Result<String, String>;
    fn sign_out(&self, caller: &Caller) -> Result<String, String>;
    fn users(&self, caller: &Caller) -> Result<Vec<UserView>, String>;
    fn invite(&self, caller: &Caller) -> Result<String, String>;
    fn reset(&self, caller: &Caller, user: i64) -> Result<String, String>;
    fn remove_user(&self, caller: &Caller, user: i64) -> Result<(), String>;
}

/// Implemented by the server. Errors are messages for the user.
/// These calls block, so run them off the async threads.
#[cfg(feature = "ssr")]
pub trait Service: Send + Sync {
    fn queue(&self) -> Result<QueueView, String>;
    fn add(&self, label: NewLabel) -> Result<(), String>;
    /// Adds one label for each value put into `field`, or none of them.
    fn add_series(&self, series: Series) -> Result<(), String>;
    /// The label as it would be printed.
    fn preview(&self, design: Design) -> Result<StripView, String>;
    /// Stores an upload and returns its id and original's id.
    fn add_picture(&self, original: Option<i64>, data: Vec<u8>) -> Result<(i64, i64), String>;
    fn picture(&self, id: i64) -> Result<PictureFile, String>;
    fn library(&self) -> Result<Vec<TemplateView>, String>;
    /// Returns the id and new version.
    fn save_template(&self, template: TemplateChange) -> Result<(i64, u32), String>;
    fn delete_template(&self, id: i64, version: u32, deleted: bool) -> Result<(), String>;
    fn remove(&self, id: i64) -> Result<(), String>;
    fn set_copies(&self, id: i64, copies: u32) -> Result<(), String>;
    /// Moves a waiting label one place among those for the same tape.
    fn shift(&self, id: i64, up: bool) -> Result<(), String>;
    fn requeue(&self, id: i64) -> Result<(), String>;
    fn plan(&self, tape: String, separation: Separation) -> Result<Plan, String>;
    /// Prints exactly these labels, or nothing if any of them changed.
    fn print(&self, tape: String, separation: Separation, items: Vec<Item>) -> Result<(), String>;
}

#[cfg(feature = "ssr")]
fn caller() -> Result<Caller, ServerFnError> {
    use_context::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<Caller>().cloned())
        .ok_or_else(|| ServerFnError::new("the request has no caller"))
}

/// The name to record: the signed-in user's, whatever the browser sent.
#[cfg(feature = "ssr")]
fn signed(typed: String) -> Result<String, ServerFnError> {
    Ok(caller()?.user.map_or(typed, |user| user.name))
}

#[cfg(feature = "ssr")]
async fn account<T: Send + 'static>(
    job: impl FnOnce(&dyn Accounts, &Caller) -> Result<T, String> + Send + 'static,
) -> Result<T, ServerFnError> {
    let caller = caller()?;
    let accounts = expect_context::<std::sync::Arc<dyn Accounts>>();
    // Password hashing is slow on purpose.
    tokio::task::spawn_blocking(move || job(accounts.as_ref(), &caller))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .map_err(ServerFnError::new)
}

#[cfg(feature = "ssr")]
fn set_cookie(cookie: String) -> Result<(), ServerFnError> {
    let value =
        http::HeaderValue::from_str(&cookie).map_err(|e| ServerFnError::new(e.to_string()))?;
    expect_context::<leptos_axum::ResponseOptions>().append_header(http::header::SET_COOKIE, value);
    Ok(())
}

#[cfg(feature = "ssr")]
async fn call<T: Send + 'static>(
    job: impl FnOnce(&dyn Service) -> Result<T, String> + Send + 'static,
) -> Result<T, ServerFnError> {
    let caller = caller()?;
    // Server functions are public addresses: each one checks.
    if !caller.open && caller.user.is_none() {
        return Err(ServerFnError::new("sign in first: reload the page"));
    }
    let service = expect_context::<std::sync::Arc<dyn Service>>();
    tokio::task::spawn_blocking(move || job(service.as_ref()))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .map_err(ServerFnError::new)
}

#[server]
pub async fn get_queue() -> Result<QueueView, ServerFnError> {
    call(|s| s.queue()).await
}

#[server(input = Json)]
pub async fn add_label(label: NewLabel) -> Result<(), ServerFnError> {
    let mut label = label;
    label.added_by = signed(label.added_by)?;
    call(move |s| s.add(label)).await
}

#[server]
pub async fn remove_label(id: i64) -> Result<(), ServerFnError> {
    call(move |s| s.remove(id)).await
}

#[server]
pub async fn set_copies(id: i64, copies: u32) -> Result<(), ServerFnError> {
    call(move |s| s.set_copies(id, copies)).await
}

#[server]
pub async fn shift_label(id: i64, up: bool) -> Result<(), ServerFnError> {
    call(move |s| s.shift(id, up)).await
}

#[server]
pub async fn requeue_label(id: i64) -> Result<(), ServerFnError> {
    call(move |s| s.requeue(id)).await
}

#[server]
pub async fn plan_print(tape: String, separation: Separation) -> Result<Plan, ServerFnError> {
    call(move |s| s.plan(tape, separation)).await
}

#[server]
pub async fn print_queue(
    tape: String,
    separation: Separation,
    items: Vec<Item>,
) -> Result<(), ServerFnError> {
    call(move |s| s.print(tape, separation, items)).await
}

#[server(input = Json)]
pub async fn preview_label(design: Design) -> Result<StripView, ServerFnError> {
    call(move |s| s.preview(design)).await
}

#[server]
pub async fn get_library() -> Result<Vec<TemplateView>, ServerFnError> {
    call(|s| s.library()).await
}

#[server(input = Json)]
pub async fn save_template(template: TemplateChange) -> Result<(i64, u32), ServerFnError> {
    let mut template = template;
    template.saved_by = signed(template.saved_by)?;
    call(move |s| s.save_template(template)).await
}

#[server]
pub async fn delete_template(id: i64, version: u32, deleted: bool) -> Result<(), ServerFnError> {
    call(move |s| s.delete_template(id, version, deleted)).await
}

/// The form holds `file` and, for an edited copy, `original` before it.
#[server(input = MultipartFormData)]
pub async fn upload_picture(data: MultipartData) -> Result<(i64, i64), ServerFnError> {
    let broken = |e: String| ServerFnError::new(format!("the upload failed: {e}"));
    let who = caller()?;
    if !who.open && who.user.is_none() {
        return Err(ServerFnError::new("sign in first: reload the page"));
    }
    let mut form = data.into_inner().ok_or_else(|| broken("no form".into()))?;
    let mut original = None;
    let mut file = Vec::new();
    while let Some(mut field) = form.next_field().await.map_err(|e| broken(e.to_string()))? {
        let is_file = field.name() == Some("file");
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(|e| broken(e.to_string()))? {
            // Stop early, before a huge upload fills the memory.
            if bytes.len() + chunk.len() > MAX_UPLOAD {
                return Err(ServerFnError::new("the file is larger than 10 MB"));
            }
            bytes.extend_from_slice(&chunk);
        }
        if is_file {
            file = bytes;
        } else {
            original = String::from_utf8_lossy(&bytes).parse().ok();
        }
    }
    call(move |s| s.add_picture(original, file)).await
}

#[server(input = Json)]
pub async fn add_label_series(series: Series) -> Result<(), ServerFnError> {
    let mut series = series;
    series.label.added_by = signed(series.label.added_by)?;
    call(move |s| s.add_series(series)).await
}

#[server]
pub async fn get_access() -> Result<Access, ServerFnError> {
    if caller()?.open {
        return Ok(Access::Open);
    }
    account(|a, c| a.access(c)).await
}

#[server]
pub async fn sign_in(name: String, password: String) -> Result<(), ServerFnError> {
    set_cookie(account(move |a, c| a.sign_in(c, &name, &password)).await?)
}

#[server]
pub async fn set_up(code: String, name: String, password: String) -> Result<(), ServerFnError> {
    set_cookie(account(move |a, c| a.set_up(c, &code, &name, &password)).await?)
}

#[server]
pub async fn link_name(token: String) -> Result<Option<String>, ServerFnError> {
    account(move |a, c| a.link_name(c, &token)).await
}

#[server]
pub async fn use_link(token: String, name: String, password: String) -> Result<(), ServerFnError> {
    set_cookie(account(move |a, c| a.use_link(c, &token, &name, &password)).await?)
}

#[server]
pub async fn sign_out() -> Result<(), ServerFnError> {
    set_cookie(account(|a, c| a.sign_out(c)).await?)
}

#[server]
pub async fn get_users() -> Result<Vec<UserView>, ServerFnError> {
    account(|a, c| a.users(c)).await
}

#[server]
pub async fn invite_user() -> Result<String, ServerFnError> {
    account(|a, c| a.invite(c)).await
}

#[server]
pub async fn reset_user(user: i64) -> Result<String, ServerFnError> {
    account(move |a, c| a.reset(c, user)).await
}

#[server]
pub async fn remove_user(user: i64) -> Result<(), ServerFnError> {
    account(move |a, c| a.remove_user(c, user)).await
}
