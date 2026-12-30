//! Refuses requests that another website could make a browser send, and finds
//! out who sent the others.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use etiqueue_app::api::Caller;

use crate::accounts::{COOKIE, Local};
use crate::settings::PublicUrl;

/// The names a request may use for this server.
pub struct Names {
    hosts: Vec<String>,
    origins: Vec<String>,
}

impl Names {
    pub fn new(port: u16, public: Option<&PublicUrl>) -> Self {
        let mut hosts: Vec<String> = ["localhost", "127.0.0.1", "[::1]"]
            .map(|host| format!("{host}:{port}"))
            .into();
        let mut origins: Vec<String> = hosts.iter().map(|h| format!("http://{h}")).collect();
        if let Some(public) = public {
            hosts.push(public.host.clone());
            origins.push(public.origin.clone());
        }
        Self { hosts, origins }
    }

    fn allowed(&self, headers: &HeaderMap) -> bool {
        let among = |value: &header::HeaderValue, list: &[String]| {
            value
                .to_str()
                .is_ok_and(|v| list.iter().any(|known| known.eq_ignore_ascii_case(v)))
        };
        headers
            .get(header::HOST)
            .is_some_and(|v| among(v, &self.hosts))
            // Browsers leave out Origin on plain page loads, so only check it
            // if sent.
            && headers
                .get(header::ORIGIN)
                .is_none_or(|v| among(v, &self.origins))
    }
}

pub struct Gate {
    pub names: Names,
    /// `None` when sign-in is turned off.
    pub accounts: Option<Arc<Local>>,
    pub trusted_proxies: Vec<IpAddr>,
}

impl Gate {
    /// The address of the browser. A trusted proxy says it in the last entry
    /// of `X-Forwarded-For`; anyone else's header is ignored.
    fn address(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        if !self.trusted_proxies.contains(&peer) {
            return peer;
        }
        headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(peer)
    }
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_string())
}

pub async fn check(
    State(gate): State<Arc<Gate>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut request: Request,
    next: Next,
) -> Response {
    if !gate.names.allowed(request.headers()) {
        return (StatusCode::FORBIDDEN, "Unexpected Host or Origin").into_response();
    }
    let address = gate.address(peer.ip(), request.headers());
    let mut user = None;
    if let (Some(accounts), Some(token)) = (&gate.accounts, session_token(request.headers())) {
        let accounts = accounts.clone();
        user = match tokio::task::spawn_blocking(move || accounts.user(&token)).await {
            Ok(Ok(user)) => user,
            _ => return (StatusCode::INTERNAL_SERVER_ERROR, "Sign-in failed").into_response(),
        };
    }
    request.extensions_mut().insert(Caller {
        open: gate.accounts.is_none(),
        user,
        address,
    });
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, host.parse().unwrap());
        if let Some(origin) = origin {
            headers.insert(header::ORIGIN, origin.parse().unwrap());
        }
        headers
    }

    #[test]
    fn only_local_names_and_the_public_one_pass() {
        let public = PublicUrl::parse("https://labels.example.org/").unwrap();
        let names = Names::new(3000, Some(&public));
        let ok = |host, origin| names.allowed(&headers(host, origin));
        assert!(ok("localhost:3000", None));
        assert!(ok("127.0.0.1:3000", Some("http://localhost:3000")));
        assert!(ok("labels.example.org", Some("https://labels.example.org")));
        assert!(!ok("attacker.example:3000", None));
        assert!(!ok("localhost:3000", Some("http://attacker.example")));
        assert!(!ok("labels.example.org", Some("http://labels.example.org")));
        assert!(!ok("localhost:3000", Some("null")));
        assert!(!names.allowed(&HeaderMap::new()));
    }

    #[test]
    fn forwarded_addresses_count_only_from_trusted_proxies() {
        let proxy: IpAddr = "127.0.0.1".parse().unwrap();
        let other: IpAddr = "192.0.2.9".parse().unwrap();
        let gate = Gate {
            names: Names::new(3000, None),
            accounts: None,
            trusted_proxies: vec![proxy],
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            "198.51.100.1, 198.51.100.2".parse().unwrap(),
        );
        assert_eq!(
            gate.address(proxy, &headers),
            "198.51.100.2".parse::<IpAddr>().unwrap()
        );
        assert_eq!(gate.address(other, &headers), other);
    }
}
