//! Progressive Plex audio using the selected route and catalog media part.

use std::sync::{Arc, Mutex};

use http_client::audio::{self, StreamError, StreamSink, Streamed};
use library::remote::StreamInfo;
use subsonic::Error;

use crate::server::provider::PlaybackSink;

use super::{Client, bad, catalog, is_id, media_path, routes, status_error};

/// A server encoder stays attached to the address that accepted its start request.
pub(in crate::server) struct Transcode {
    client: Client,
    base: String,
    recheck_identity: bool,
    id: String,
    stop: Mutex<Cleanup>,
}

#[derive(Default)]
enum Cleanup {
    #[default]
    Active,
    TriedWhileStreaming,
    Done,
}

impl Transcode {
    pub(in crate::server) fn stopped(&self) -> bool {
        self.stop.try_lock().is_ok_and(|state| matches!(*state, Cleanup::Done))
    }

    pub(in crate::server) fn stop(&self, stream_ended: bool) {
        let mut state = self.stop.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*state, Cleanup::Done) || (!stream_ended && matches!(*state, Cleanup::TriedWhileStreaming)) {
            return;
        }
        // A cancellation may reach PMS before the start request (404), or lose its response.
        // After the start request returns, give that encoder a final stop on its own origin.
        // A different LAN may reuse a discovered plain HTTP address while the song plays.
        let verified = !self.recheck_identity || self.client.check_identity_at(&self.base, 1500, None).is_ok();
        *state = if (verified && self.client.stop_transcode(&self.base, &self.id)) || stream_ended {
            Cleanup::Done
        } else {
            Cleanup::TriedWhileStreaming
        };
    }
}

impl Client {
    pub(in crate::server) fn stream_quality(&self, track: &mut StreamInfo, bitrate: Option<u32>, from: u64, validator: Option<&str>, sink: &mut dyn PlaybackSink) -> Result<Streamed, Error> {
        let key = self.key(&track.song_id)?;
        if !is_id(key) {
            return Err(bad("invalid Plex track identifier"));
        }
        if let Some(kbps) = bitrate {
            let (base, recheck_identity) = self.verified_origin()?;
            let session = Arc::new(Transcode { client: self.clone(), base, recheck_identity, id: subsonic::new_salt(), stop: Mutex::default() });
            if !sink.begin_transcode(&session) {
                return Err(bad("Plex stream cancelled"));
            }
            // A progressive encode always starts at zero, including on a retry.
            let result = self.download_at(&session.base, &mp3_path(key, kbps, &session.id), 0, None, sink);
            session.stop(true);
            return result;
        }

        // Older catalogs lack a Part. A cached one may have gone away since the last sync.
        // Only a missing Part can be retried here: no bytes have been handed to the sink.
        let cached = track.part_key.as_deref().filter(|p| media_path(p, "/library/parts/"));
        if let Some(path) = cached {
            match self.download_at(&self.verified_route()?, path, from, validator, sink) {
                Err(Error::NotFound(_)) => {}
                result => return result,
            }
        }
        let path = self.part_path(key)?;
        if cached == Some(path.as_str()) {
            return Err(Error::NotFound("Plex media part unavailable".into()));
        }
        if cached.is_some() && !sink.replace_part() {
            return Err(bad("Plex media changed during download"));
        }
        track.part_key = Some(path.clone());
        self.download_at(&self.verified_route()?, &path, from, validator, sink)
    }

    fn download_at(&self, base: &str, path: &str, from: u64, validator: Option<&str>, sink: &mut dyn StreamSink) -> Result<Streamed, Error> {
        let result = self.request_at(base, path, "Accept: */*", self.stream_timeout_ms, Some(&self.token), |req| audio::download(req, from, validator, sink));
        let result = result.map_err(|e| match e {
            StreamError::Response { status, .. } if (200..300).contains(&status) => bad("expected audio from Plex"),
            StreamError::Response { status, .. } => status_error(status),
            StreamError::BadRange => bad("invalid Content-Range"),
            StreamError::Network(e) => Error::Network(e.to_string()),
        });
        if result.as_ref().is_err_and(routes::lost_route) {
            self.route_failed(base);
        }
        result
    }

    fn stop_transcode(&self, base: &str, session: &str) -> bool {
        // Plex clients use the universal video stop endpoint for music sessions as well.
        // Cleanup belongs to the route that started the encoder, even after disconnection.
        let path = format!("/video/:/transcode/universal/stop?session={session}");
        match self.request_at(base, &path, "Accept: */*", 2_000, Some(&self.token), http_client::request_bytes_same_server) {
            Ok(reply) if (200..300).contains(&reply.status) => true,
            Ok(reply) => {
                if reply.status != 404 {
                    log::debug!("Plex transcode stop returned HTTP {}", reply.status);
                }
                false
            }
            Err(_) => {
                log::debug!("Plex transcode stop did not reach the server");
                false
            }
        }
    }

    fn part_path(&self, key: &str) -> Result<String, Error> {
        let container = self.json(&format!("/library/metadata/{key}"))?;
        let tracks = catalog::items(&container, "Metadata")?;
        let [track] = tracks else { return Err(bad("expected one Plex track")); };
        if catalog::rating_key(track, "track")? != key {
            return Err(bad("Plex returned a different track"));
        }
        let (_, part) = catalog::media_part(track).ok_or_else(|| Error::NotFound("no playable Plex media part".into()))?;
        part["key"].as_str().map(str::to_owned).ok_or_else(|| bad("missing Plex media part path"))
    }
}

fn mp3_path(key: &str, kbps: u32, session: &str) -> String {
    // PMS profile names are case-sensitive. Override the Generic profile's streaming
    // target so every desktop OS receives MP3 bytes over HTTP.
    let profile = http_client::encode("add-transcode-target(type=musicProfile&context=streaming&protocol=http&container=mp3&audioCodec=mp3&replace=true)");
    let track = http_client::encode(&format!("/library/metadata/{key}"));
    format!("/music/:/transcode/universal/start.mp3?path={track}&protocol=http&musicBitrate={kbps}&directPlay=0&directStream=0&directStreamAudio=0&X-Plex-Client-Profile-Name=Generic&X-Plex-Client-Profile-Extra={profile}&session={session}")
}
