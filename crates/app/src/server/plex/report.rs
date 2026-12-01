//! The current Plex user's track ratings, played state and playback timeline.

use super::{Client, Error, bad, catalog, is_id, status_error};

const LIBRARY: &str = "com.plexapp.plugins.library";

impl Client {
    pub(in crate::server) fn catalog_identity(&self) -> String {
        format!("plex:{}", self.machine_id)
    }

    /// An opaque local credential comparison. Never persist or log the API token.
    pub(in crate::server) fn write_scope(&self) -> String {
        subsonic::token(self.token(), &self.machine_id)
    }

    fn track_key<'a>(&self, id: &'a str) -> Result<&'a str, Error> {
        let key = self.key(id)?;
        is_id(key).then_some(key).ok_or_else(|| bad("invalid Plex track identifier"))
    }

    fn report(&self, method: &str, path: &str, live: &dyn Fn() -> bool) -> Result<(), Error> {
        self.report_with(method, path, &["Accept: application/json"], live)
    }

    fn report_with(&self, method: &str, path: &str, headers: &[&str], live: &dyn Fn() -> bool) -> Result<(), Error> {
        self.verified_request(method, path, headers, |req| {
            // Rediscovering a route can take time. Check the account and switch after that
            // work, immediately before handing a write to the transport.
            if !live() { return Err(Error::ReadOnly("reporting disabled")); }
            let reply = http_client::request_bytes_same_server(req).map_err(|_| Error::Network("Plex reporting request failed".into()))?;
            if (200..300).contains(&reply.status) { Ok(()) } else { Err(status_error(reply.status)) }
        })
    }

    pub(in crate::server) fn favourite(&self, id: &str, on: bool, live: &dyn Fn() -> bool) -> Result<(), Error> {
        let key = self.track_key(id)?;
        if !on {
            // Plex has half-star ratings. A four-star rating set in another app must survive
            // an old queued unheart. Only clear the five-star rating represented by a heart.
            let container = self.json(&format!("/library/metadata/{key}"))?;
            let [track] = catalog::items(&container, "Metadata")? else { return Err(bad("expected one Plex track")); };
            if catalog::rating_key(track, "track")? != key {
                return Err(bad("Plex returned a different track"));
            }
            if catalog::starred(track).is_none() {
                return Ok(());
            }
        }
        // PMS uses -1 to remove a personal rating. Zero is a rating of its own.
        let rating = if on { 10 } else { -1 };
        self.report("PUT", &format!("/:/rate?identifier={LIBRARY}&key={key}&rating={rating}"), live)
    }

    pub(in crate::server) fn mark_played(&self, id: &str, live: &dyn Fn() -> bool) -> Result<(), Error> {
        let key = self.track_key(id)?;
        self.report("PUT", &format!("/:/scrobble?identifier={LIBRARY}&key={key}"), live)
    }

    pub(in crate::server) fn timeline(&self, event: &crate::server::timeline::Event, live: &dyn Fn() -> bool) -> Result<(), Error> {
        let key = self.track_key(&event.song_id)?;
        let state = event.state;
        let path = http_client::encode(&format!("/library/metadata/{key}"));
        let session = format!("X-Plex-Session-Identifier: {}-{}", self.client_id(), event.token);
        self.report_with(
            "POST",
            &format!("/:/timeline?identifier={LIBRARY}&ratingKey={key}&key={path}&state={state}&time={}&duration={}", event.time_ms, event.duration_ms),
            &["Accept: application/json", session.as_str()],
            live,
        )
    }
}
