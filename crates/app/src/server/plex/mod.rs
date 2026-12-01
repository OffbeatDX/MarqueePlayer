//! Plex Media Server catalog, playback and optional reporting. A rating key identifies a
//! library item, while a Part key identifies a particular version of its file.

mod catalog;
pub(crate) mod cloud;
mod report;
mod routes;
mod stream;

pub(super) use stream::Transcode;

use std::sync::{Arc, Mutex};

use http_client::{BinaryResponse, Request};
use serde_json::Value;
use subsonic::Error;

#[derive(Clone)]
pub struct Client {
    routes: Arc<Mutex<Arc<routes::Routes>>>,
    token: String,
    client_id: String,
    machine_id: String,
    library_key: Option<String>,
    pub stream_timeout_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MusicLibrary {
    pub key: String,
    pub title: String,
}

pub struct ServerInfo {
    pub machine_id: String,
    pub version: String,
}

/// A manual connection (an address and a token). `client_id` is this installation's, the one
/// the browser sign-in uses too: Plex lists a device per identifier, so one made here each time
/// would leave a new device in the account at every connection.
pub fn sign_in(url: &str, token: &str, client_id: &str) -> Result<(Client, ServerInfo), Error> {
    let mut client = Client::connection(url, token, client_id)?;
    let info = client.identity_at(&client.base_url(), subsonic::TIMEOUT_MS, Some(client.token()))?;
    client.routes().connected();
    client.machine_id.clone_from(&info.machine_id);
    // /identity is public. Test the token against a protected resource before saving it.
    client.check_music_access(subsonic::TIMEOUT_MS)?;
    Ok((client, info))
}

impl Client {
    fn connection(url: &str, token: &str, client_id: &str) -> Result<Self, Error> {
        let token = token.trim();
        if !valid_token(token) {
            return Err(status_error(401));
        }
        if !is_id(client_id) {
            return Err(bad("invalid Plex client identifier"));
        }
        let base = http_client::normalize_base_url(url, &["/web/index.html", "/web"]).ok_or(Error::BadUrl)?;
        Ok(Self {
            routes: Arc::new(Mutex::new(Arc::new(routes::Routes::manual(base)))),
            token: token.into(),
            client_id: client_id.into(),
            machine_id: String::new(),
            library_key: None,
            stream_timeout_ms: subsonic::STREAM_TIMEOUT_MS,
        })
    }

    pub fn new(url: &str, token: &str, machine_id: &str, client_id: &str) -> Result<Self, Error> {
        let mut client = Self::connection(url, token, client_id)?;
        if !is_id(machine_id) {
            return Err(bad("invalid Plex machine identifier"));
        }
        client.machine_id = machine_id.into();
        Ok(client)
    }

    // A request holds its own snapshot. Refresh can switch all workers to a new set
    // without redirecting an in-flight stream or its stop request to another origin.
    fn routes(&self) -> Arc<routes::Routes> {
        self.routes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn base_url(&self) -> String {
        self.routes().primary().to_owned()
    }

    pub fn alternate_urls(&self) -> Option<Vec<String>> {
        self.routes().alternatives().map(<[_]>::to_vec)
    }

    pub fn restore_routes(&mut self, urls: &[String]) -> Result<(), Error> {
        let routes = routes::Routes::discovered(&self.base_url(), urls)?;
        *self.routes.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(routes);
        Ok(())
    }

    pub(super) fn set_discovered_routes(&mut self, urls: &[String], active_index: usize) -> Result<(), Error> {
        let routes = routes::Routes::discovered_at(urls, active_index)?;
        *self.routes.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(routes);
        Ok(())
    }

    pub(super) fn refresh_routes_from(&self, verified: &Self) -> Result<(), Error> {
        if !self.same_credentials(verified) {
            return Err(bad("Plex sign-in changed during address refresh"));
        }
        let routes = verified.routes();
        *self.routes.lock().unwrap_or_else(|e| e.into_inner()) = routes;
        Ok(())
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn select_library(&mut self, key: Option<&str>) -> Result<(), Error> {
        if key.is_some_and(|k| !is_id(k)) {
            return Err(bad("invalid Plex music library identifier"));
        }
        self.library_key = key.map(str::to_owned);
        Ok(())
    }

    pub fn same_credentials(&self, other: &Self) -> bool {
        self.token == other.token && self.machine_id == other.machine_id && self.client_id == other.client_id
    }

    fn identity_at(&self, base: &str, timeout_ms: u32, token: Option<&str>) -> Result<ServerInfo, Error> {
        let reply = self.get_at(base, "/identity", "Accept: application/json", timeout_ms, token)?;
        server_info(&media_container(&reply.body)?)
    }

    fn request_at<T>(&self, base: &str, path: &str, accept: &str, timeout_ms: u32, token: Option<&str>, send: impl FnOnce(&Request) -> T) -> T {
        self.request_at_headers(base, path, &[accept], timeout_ms, token, send)
    }

    fn request_at_headers<T>(&self, base: &str, path: &str, extra: &[&str], timeout_ms: u32, token: Option<&str>, send: impl FnOnce(&Request) -> T) -> T {
        let url = format!("{base}{path}");
        with_headers(extra, &self.client_id, token, |headers| {
            send(&Request { method: "GET", url: &url, headers, body: &[], user_agent: subsonic::CLIENT_NAME, timeout_ms })
        })
    }

    /// A write may have reached PMS even if the reply was lost. Select a verified origin
    /// first and send only once. Other operations can rediscover a failed route afterwards.
    pub(in crate::server) fn verified_request<T>(&self, method: &str, path: &str, extra: &[&str], send: impl FnOnce(&Request) -> Result<T, Error>) -> Result<T, Error> {
        let base = self.verified_route()?;
        let result = self.request_at_headers(&base, path, extra, subsonic::TIMEOUT_MS, Some(&self.token), |r| send(&Request { method, ..*r }));
        if result.as_ref().is_err_and(routes::lost_route) {
            self.route_failed(&base);
        }
        result
    }

    fn get_at(&self, base: &str, path: &str, accept: &str, timeout_ms: u32, token: Option<&str>) -> Result<BinaryResponse, Error> {
        let reply = self.request_at(base, path, accept, timeout_ms, token, http_client::request_bytes_same_server).map_err(|e| Error::Network(e.to_string()))?;
        if reply.status != 200 {
            return Err(status_error(reply.status));
        }
        Ok(reply)
    }

    fn get(&self, path: &str, accept: &str, timeout_ms: u32, token: Option<&str>) -> Result<BinaryResponse, Error> {
        self.read_with_failover(|base| self.get_at(base, path, accept, timeout_ms, token))
    }

    fn json(&self, path: &str) -> Result<Value, Error> {
        self.json_with_timeout(path, subsonic::TIMEOUT_MS, Some(&self.token))
    }

    fn json_with_timeout(&self, path: &str, timeout_ms: u32, token: Option<&str>) -> Result<Value, Error> {
        let reply = self.get(path, "Accept: application/json", timeout_ms, token)?;
        media_container(&reply.body)
    }

    // The database and stream cache keep these keys across sign-outs and address changes.
    fn scoped(&self, key: &str) -> String {
        format!("plex:{}:{key}", self.machine_id)
    }

    fn key<'a>(&self, id: &'a str) -> Result<&'a str, Error> {
        let pair = id.strip_prefix("plex:").and_then(|s| s.split_once(':'));
        match pair {
            Some((machine, key)) if machine == self.machine_id => Ok(key),
            _ => Err(Error::NotFound(tr!("item belongs to a different Plex server"))),
        }
    }

    pub fn cover(&self, id: &str, size: u32) -> Result<Vec<u8>, Error> {
        let path = self.key(id)?;
        if !media_path(path, "/library/metadata/") {
            return Err(bad("invalid Plex thumbnail path"));
        }
        let url = format!("/photo/:/transcode?width={size}&height={size}&url={}", http_client::encode(path));
        let reply = self.get(&url, "Accept: image/*", subsonic::TIMEOUT_MS, Some(&self.token))?;
        if reply.body.is_empty() || reply.content_type.as_deref().is_some_and(|t| t.starts_with("text/") || t.contains("json") || t.contains("xml")) {
            return Err(bad("expected a Plex cover image"));
        }
        Ok(reply.body)
    }

}

fn media_container(bytes: &[u8]) -> Result<Value, Error> {
    let mut value: Value = serde_json::from_slice(bytes).map_err(|_| bad("expected JSON from Plex Media Server"))?;
    value.get_mut("MediaContainer").filter(|c| c.is_object()).map(Value::take).ok_or_else(|| bad("missing Plex media container"))
}

fn server_info(info: &Value) -> Result<ServerInfo, Error> {
    let id = info["machineIdentifier"].as_str().filter(|s| is_id(s)).ok_or_else(|| bad("missing Plex machine identifier"))?;
    Ok(ServerInfo { machine_id: id.into(), version: info["version"].as_str().unwrap_or_default().into() })
}

fn status_error(status: u16) -> Error {
    match status {
        401 => Error::WrongCredentials { code: 401, message: tr!("Plex refused the access token") },
        403 => Error::NotPermitted(tr!("Plex denied access")),
        404 | 410 => Error::NotFound(tr!("Plex item unavailable")),
        _ => Error::Server { code: None, http_status: Some(status), message: String::new() },
    }
}

fn bad(message: &'static str) -> Error {
    Error::BadResponse(message.into())
}

/// The same device identity appears in account authorization, discovery and PMS requests.
fn with_headers<T>(extra: &[&str], client_id: &str, token: Option<&str>, send: impl FnOnce(&[&str]) -> T) -> T {
    let id = format!("X-Plex-Client-Identifier: {}", client_id);
    let platform = format!("X-Plex-Platform: {}", std::env::consts::OS);
    let token = token.map(|t| format!("X-Plex-Token: {}", t));
    let mut headers = Vec::with_capacity(extra.len() + 5);
    headers.extend_from_slice(extra);
    headers.extend(["X-Plex-Product: Marquee Player", concat!("X-Plex-Version: ", env!("APP_VERSION")), &platform, &id]);
    headers.extend(token.as_deref());
    send(&headers)
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic())
}

fn is_id(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

// Only server-local library resources can receive the session headers. Never retain
// queries with credentials in the catalog, or pass a URL supplied by metadata to Plex.
fn media_path(path: &str, prefix: &str) -> bool {
    if !path.starts_with(prefix) || path.contains(['?', '#', '\\']) || path.bytes().any(|b| b.is_ascii_control()) {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    !lower.contains("%2f") && !lower.contains("%5c") && !lower.split('/').any(|s| matches!(s.replace("%2e", ".").as_str(), "." | ".."))
}

#[cfg(test)]
pub(super) mod tests;
