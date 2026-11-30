//! Candidate addresses for one Plex machine. Browser sign-in learns these from the chosen
//! resource. A manual sign-in and older account files stay pinned to the supplied address.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use subsonic::Error;

use super::{Client, bad};

pub(super) struct Routes {
    urls: Vec<String>,
    discovered: bool,
    selection: Mutex<Selection>,
}

#[derive(Default)]
struct Selection {
    index: usize,
    verified: bool,
}

impl Routes {
    pub(super) fn manual(url: String) -> Self {
        Self { urls: vec![url], discovered: false, selection: Mutex::default() }
    }

    pub(super) fn discovered(primary: &str, alternatives: &[String]) -> Result<Self, Error> {
        let eligible = |url: &str| {
            !url.contains(['?', '#', '\\'])
                && http_client::normalize_base_url(url, &[]).as_deref() == Some(url)
                && (url.starts_with("https://") || super::cloud::lan_address(url))
        };
        if !eligible(primary) {
            return Err(Error::BadUrl);
        }
        let mut urls = vec![primary.to_owned()];
        for url in alternatives {
            if eligible(url) && !urls.contains(url) {
                urls.push(url.clone());
            }
        }
        Ok(Self { urls, discovered: true, selection: Mutex::default() })
    }

    pub(super) fn primary(&self) -> &str {
        &self.urls[0]
    }

    pub(super) fn alternatives(&self) -> Option<&[String]> {
        self.discovered.then_some(&self.urls[1..])
    }

    pub(super) fn connected(&self) {
        self.selection.lock().unwrap_or_else(|e| e.into_inner()).verified = true;
    }

    // On a different Wi-Fi network the same private address can belong to another machine.
    fn recheck_on_reuse(&self, url: &str) -> bool {
        self.discovered && url.starts_with("http://")
    }

    pub(super) fn failed(&self, url: &str) {
        let mut selected = self.selection.lock().unwrap_or_else(|e| e.into_inner());
        if self.urls[selected.index] == url {
            selected.verified = false;
            selected.index = (selected.index + 1) % self.urls.len();
        }
    }

    // Serialize discovery across catalog, cover, reporting and playback workers. Network
    // requests to an already verified server do not hold this lock.
    fn resolve(&self, client: &Client, force_check: bool, tried: &[&str], deadline: Instant) -> Result<&str, Error> {
        let mut selected = self.selection.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.urls[selected.index].as_str();
        if selected.verified && !force_check && !self.recheck_on_reuse(current) && !tried.contains(&current) {
            return Ok(current);
        }
        selected.verified = false;
        let mut last = Error::Network("no reachable address for this Plex server".into());
        for offset in 0..self.urls.len() {
            let index = (selected.index + offset) % self.urls.len();
            let url = self.urls[index].as_str();
            if Instant::now() >= deadline {
                // A long list of dead LAN addresses must not starve the later relay.
                selected.index = index;
                break;
            }
            if tried.contains(&url) {
                continue;
            }
            // Only a manually entered (or legacy pinned) address may require credentials
            // at /identity. A discovered address must identify itself publicly first.
            let token = (!self.discovered).then_some(client.token());
            let timeout = if self.discovered && self.urls.len() > 1 { 1500 } else { 5000 };
            match client.check_identity_at(url, timeout, token) {
                Ok(()) => {
                    selected.index = index;
                    selected.verified = true;
                    return Ok(url);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(15)
}

pub(super) fn lost_route(e: &Error) -> bool {
    matches!(e, Error::Network(_) | Error::Server { http_status: Some(502..=504), .. })
}

impl Client {
    pub(super) fn check_identity_at(&self, url: &str, timeout_ms: u32, token: Option<&str>) -> Result<(), Error> {
        match self.identity_at(url, timeout_ms, token) {
            Ok(info) if info.machine_id == self.machine_id => Ok(()),
            Ok(_) => Err(bad("a different Plex server now answers at this address")),
            // An authentication gate on a public probe says nothing about the saved token.
            Err(Error::WrongCredentials { .. }) if token.is_none() => Err(Error::Network("could not verify this Plex server address".into())),
            Err(e) => Err(e),
        }
    }

    /// Select a verified address and remember whether a later request pinned to it needs
    /// a fresh public identity check, even if the user has since refreshed the route list.
    pub(super) fn verified_origin(&self) -> Result<(String, bool), Error> {
        let routes = self.routes();
        let url = routes.resolve(self, false, &[], deadline())?;
        Ok((url.to_owned(), routes.recheck_on_reuse(url)))
    }

    pub(super) fn verified_route(&self) -> Result<String, Error> {
        self.verified_origin().map(|(url, _)| url)
    }

    pub(super) fn verify_machine(&self) -> Result<(), Error> {
        self.routes().resolve(self, true, &[], deadline()).map(|_| ())
    }

    pub(super) fn route_failed(&self, url: &str) {
        self.routes().failed(url);
    }

    pub(super) fn read_with_failover<T>(&self, mut read: impl FnMut(&str) -> Result<T, Error>) -> Result<T, Error> {
        let routes = self.routes();
        let mut until = deadline();
        let mut tried = Vec::new();
        loop {
            let url = routes.resolve(self, false, &tried, until)?;
            let result = read(url);
            if !result.as_ref().is_err_and(lost_route) {
                return result;
            }
            routes.failed(url);
            // A stalled read can exhaust its own timeout. Give route discovery its
            // budget starting at that failure so this call can still recover.
            if tried.is_empty() {
                until = deadline();
            }
            tried.push(url);
            if tried.len() == routes.urls.len() || Instant::now() >= until {
                return result;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::plex::tests::{reply, server};
    use serde_json::json;

    fn identity(machine: &str) -> crate::server::plex::tests::Response {
        reply("GET", "/identity", None, 200, json!({"MediaContainer":{"machineIdentifier":machine}}))
    }

    #[test]
    fn failed_read_tries_alternatives_and_clones_share_the_verified_route() {
        let (primary, a) = server(vec![identity("music"), reply("GET", "/item", Some("token"), 503, json!({}))]);
        let (wrong, b) = server(vec![identity("other-machine")]);
        let (protected, c) = server(vec![reply("GET", "/identity", None, 401, json!({}))]);
        let (alternate, d) = server(vec![
            identity("music"), reply("GET", "/item", Some("token"), 200, json!({"MediaContainer":{"size":0}})),
            identity("music"), reply("GET", "/next", Some("token"), 200, json!({"MediaContainer":{"size":1}})),
        ]);
        let mut client = Client::new(&primary, "token", "music", "desktop").unwrap();
        client.restore_routes(&[wrong, protected, alternate]).unwrap();
        let playback = client.clone();
        assert_eq!(client.json("/item").unwrap()["size"], 0);
        assert_eq!(playback.json("/next").unwrap()["size"], 1);
        for thread in [a, b, c, d] {
            thread.join().unwrap();
        }
    }

    #[test]
    fn a_discovered_http_address_that_changed_machines_never_receives_the_next_token() {
        let (lan, a) = server(vec![
            identity("music"), reply("GET", "/first", Some("token"), 200, json!({"MediaContainer":{"size":0}})),
            identity("different"),
        ]);
        let (other, b) = server(vec![identity("music"), reply("GET", "/next", Some("token"), 200, json!({"MediaContainer":{"size":1}}))]);
        let mut client = Client::new(&lan, "token", "music", "desktop").unwrap();
        client.restore_routes(&[other]).unwrap();
        assert_eq!(client.json("/first").unwrap()["size"], 0);
        assert_eq!(client.json("/next").unwrap()["size"], 1);
        a.join().unwrap();
        b.join().unwrap();
    }

    #[test]
    fn only_an_authenticated_refusal_can_invalidate_the_saved_token() {
        let (gated, a) = server(vec![reply("GET", "/identity", None, 401, json!({}))]);
        let mut client = Client::new(&gated, "token", "music", "desktop").unwrap();
        client.restore_routes(&[]).unwrap();
        assert!(matches!(client.verify_machine(), Err(Error::Network(_))));
        a.join().unwrap();

        let (verified, b) = server(vec![identity("music"), reply("GET", "/item", Some("token"), 401, json!({}))]);
        let mut client = Client::new(&verified, "token", "music", "desktop").unwrap();
        client.restore_routes(&[]).unwrap();
        assert!(matches!(client.json("/item"), Err(Error::WrongCredentials { .. })));
        b.join().unwrap();
    }

    #[test]
    fn failed_write_is_not_replayed_and_the_next_operation_uses_a_new_route() {
        let (primary, a) = server(vec![identity("music"), reply("POST", "/event", Some("token"), 502, json!({}))]);
        let (alternate, b) = server(vec![identity("music"), reply("GET", "/next", Some("token"), 200, json!({"MediaContainer":{"size":0}}))]);
        let mut client = Client::new(&primary, "token", "music", "desktop").unwrap();
        client.restore_routes(&[alternate]).unwrap();
        let result = client.verified_request("POST", "/event", "Accept: application/json", |req| {
            let response = http_client::request_bytes_same_server(req).map_err(|e| Error::Network(e.to_string()))?;
            Err::<(), _>(super::super::status_error(response.status))
        });
        assert!(result.as_ref().is_err_and(lost_route));
        assert_eq!(client.json("/next").unwrap()["size"], 0);
        for thread in [a, b] {
            thread.join().unwrap();
        }
    }
}
