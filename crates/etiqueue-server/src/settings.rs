//! Settings come from environment variables; see `docs/architecture.md`.

use std::env;
use std::error::Error;
use std::fs::{self, DirBuilder, File};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use etiqueue_core::{Font, TapeList};
use etiqueue_print::{FileBackend, PrintBackend, PrinterStatus, PtouchBackend};

use crate::accounts::{self, Local};
use crate::service::Queue;
use crate::store::Store;
use crate::worker;

fn var(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn data_folder() -> Result<PathBuf, Box<dyn Error>> {
    var("ETIQUEUE_DATA")
        .or_else(|| var("XDG_DATA_HOME").map(|p| p.join("etiqueue")))
        .or_else(|| var("HOME").map(|p| p.join(".local/share/etiqueue")))
        .ok_or_else(|| "set ETIQUEUE_DATA to a folder for the queue".into())
}

/// The address people use, when it isn't the server's own.
pub struct PublicUrl {
    /// `https://name`, with a port if it has one.
    pub origin: String,
    /// The same without the scheme, as in the `Host` header.
    pub host: String,
}

impl PublicUrl {
    pub fn parse(url: &str) -> Result<Self, String> {
        let origin = url.strip_suffix('/').unwrap_or(url);
        match origin.strip_prefix("https://") {
            Some(host) if !host.is_empty() && !host.contains(['/', '?', '#', '@', ' ']) => {
                Ok(Self {
                    origin: origin.to_string(),
                    host: host.to_string(),
                })
            }
            _ => Err(format!(
                "ETIQUEUE_PUBLIC_URL must look like https://labels.example.org, not {url}"
            )),
        }
    }
}

/// How the server may be reached.
pub struct Network {
    pub sign_in: bool,
    pub public_url: Option<PublicUrl>,
    pub trusted_proxies: Vec<IpAddr>,
}

impl Network {
    pub fn read(address: SocketAddr) -> Result<Self, Box<dyn Error>> {
        let text = |name: &str| env::var(name).unwrap_or_default();
        Self::check(
            address,
            &text("ETIQUEUE_AUTH"),
            &text("ETIQUEUE_PUBLIC_URL"),
            &text("ETIQUEUE_TRUSTED_PROXIES"),
        )
        .map_err(Into::into)
    }

    fn check(address: SocketAddr, auth: &str, url: &str, proxies: &str) -> Result<Self, String> {
        let sign_in = match auth {
            "" | "local" => true,
            "none" => false,
            other => return Err(format!("unknown ETIQUEUE_AUTH: {other}")),
        };
        let public_url = (!url.is_empty())
            .then(|| PublicUrl::parse(url))
            .transpose()?;
        let trusted_proxies = proxies
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                p.parse()
                    .map_err(|_| format!("ETIQUEUE_TRUSTED_PROXIES: not an address: {p}"))
            })
            .collect::<Result<Vec<IpAddr>, _>>()?;
        let local = address.ip().is_loopback();
        if !sign_in && (!local || public_url.is_some() || !trusted_proxies.is_empty()) {
            return Err("without sign-in, Etiqueue only serves this machine: \
                 no network address, public URL or proxy"
                .into());
        }
        if !local && public_url.is_none() {
            return Err(
                "to listen on the network, set ETIQUEUE_PUBLIC_URL to the HTTPS address \
                 of your reverse proxy"
                    .into(),
            );
        }
        Ok(Self {
            sign_in,
            public_url,
            trusted_proxies,
        })
    }
}

/// Sets up sign-in, unless it is turned off.
pub fn open_accounts(
    network: &Network,
    store: Arc<Mutex<Store>>,
) -> Result<Option<Arc<Local>>, Box<dyn Error>> {
    if !network.sign_in {
        println!("Sign-in is off: anyone using this machine can print");
        return Ok(None);
    }
    let accounts = Local::new(store, network.public_url.is_some())?;
    if let Some(code) = accounts.setup_code() {
        println!("No account yet. Open the page and create one with the setup code: {code}");
    }
    Ok(Some(Arc::new(accounts)))
}

/// `etiqueue reset-password NAME`, for an administrator who is locked out.
pub fn reset_password(name: &str) -> Result<(), Box<dyn Error>> {
    let database = data_folder()?.join("etiqueue.db");
    if !database.exists() {
        return Err(format!("no database at {}", database.display()).into());
    }
    let mut store = Store::open_beside(&database)?;
    let token = accounts::reset_token(&mut store, name)?;
    let origin = match env::var("ETIQUEUE_PUBLIC_URL") {
        Ok(url) if !url.is_empty() => PublicUrl::parse(&url)?.origin,
        _ => "http://127.0.0.1:3000".into(),
    };
    println!("Open this within two days to choose a new password:\n{origin}/#link={token}");
    Ok(())
}

/// The font set in `ETIQUEUE_FONT`, or the system's usual sans-serif font.
fn font() -> Result<Font, Box<dyn Error>> {
    let path = match var("ETIQUEUE_FONT") {
        Some(path) => path,
        None => {
            let found = Command::new("fc-match")
                .args(["--format=%{file}", "sans-serif"])
                .output()
                .map_err(|e| format!("set ETIQUEUE_FONT to a font file (fc-match: {e})"))?;
            PathBuf::from(String::from_utf8(found.stdout)?)
        }
    };
    let data = fs::read(&path).map_err(|e| format!("font {}: {e}", path.display()))?;
    Ok(Font::from_data(data)?)
}

/// Opens the data folder and starts the print worker.
/// The returned file holds the lock on the folder.
pub fn open_queue() -> Result<(Queue, File), Box<dyn Error>> {
    let folder = data_folder()?;
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&folder)?;

    let lock = File::create(folder.join("lock"))?;
    lock.try_lock()
        .map_err(|e| format!("is Etiqueue already running? {}: {e}", folder.display()))?;

    let tapes = match var("ETIQUEUE_TAPES") {
        Some(path) => TapeList::parse(&fs::read_to_string(path)?)?,
        None => TapeList::built_in()?,
    };
    let first = tapes.tapes.first().ok_or("the tape list is empty")?;

    let printer = env::var("ETIQUEUE_PRINTER").unwrap_or_default();
    let backend: Box<dyn PrintBackend> = match printer.as_str() {
        // The default uses no tape.
        "" | "file" => {
            let strips = folder.join("strips");
            println!("Printing to PNG files in {}", strips.display());
            Box::new(FileBackend::new(
                strips,
                PrinterStatus {
                    width_mm: first.width_mm,
                    printable_px: first.printable_px,
                    kind: None,
                    tape_color: None,
                    text_color: None,
                },
            ))
        }
        "ptouch-print" => {
            println!("Printing on the real printer with ptouch-print");
            Box::new(PtouchBackend::new("ptouch-print", &folder))
        }
        other => return Err(format!("unknown ETIQUEUE_PRINTER: {other}").into()),
    };

    let store = Arc::new(Mutex::new(Store::open(&folder.join("etiqueue.db"))?));
    let shared = Arc::default();
    let jobs = worker::start(backend, Arc::clone(&store), Arc::clone(&shared));
    let queue = Queue {
        tapes,
        font: Mutex::new(font()?),
        store,
        shared,
        jobs,
        test_mode: printer != "ptouch-print",
    };
    Ok((queue, lock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_needs_sign_in_and_https() {
        let check = |address: &str, auth, url| {
            Network::check(address.parse().unwrap(), auth, url, "").is_ok()
        };
        let https = "https://labels.example.org";
        assert!(check("127.0.0.1:3000", "", ""));
        assert!(check("127.0.0.1:3000", "none", ""));
        assert!(check("0.0.0.0:3000", "local", https));
        assert!(!check("0.0.0.0:3000", "local", ""));
        assert!(!check("0.0.0.0:3000", "none", https));
        assert!(!check("127.0.0.1:3000", "none", https));
        assert!(!check("127.0.0.1:3000", "", "http://labels.example.org"));
        assert!(!check(
            "127.0.0.1:3000",
            "",
            "https://labels.example.org/path"
        ));
        assert!(!check("127.0.0.1:3000", "off", ""));
    }
}
