//! Face photos from four angles at setup, chosen in the owner's app
//! (`PAI_FACE_ANGLES`, cloud.md, "Face photos chosen in the app").
//!
//! **Control over MQTT, the picture over the local network.** The voice says
//! on its `onboarding/pending` heartbeat which capture awaits the owner's
//! choice (`face_capture`); pai-cloud pushes `face.capture.start`,
//! `face.capture.ready`, `face.capture.ended` and `face.capture.done` on
//! `fd_channel`, and takes `face.capture.get`, `face.capture.choose` and
//! `face.capture.reach` on `fa_channel`, handing the app's choice and reach
//! to the voice on its own socket beside the say service's ([`tell_voice`]),
//! which takes a line from pai-cloud's process alone, by its peer's
//! cgroup: never an open bus topic. No MQTT message carries a picture.
//!
//! The picture goes straight from the lamp to the phone: pai-cloud asks
//! the eyes for the awaiting capture's preview over their socket (only
//! pai-cloud may) and serves it over HTTPS on the lamp's Wi-Fi address
//! alone, at [`PORT`], with a self-signed certificate made once and kept in
//! pai-cloud's own state folder, pinned by the app by its SHA-256. The
//! listener is open from the face phase's start until `face.capture.done`
//! (or the walk's face phase gone from the heartbeat). Each capture has its
//! own token, good only until its decide time; the phase has one for the
//! probe. The preview is held in memory only, and let go when its capture
//! ends.
//!
//! pai-cloud serves it, not the eyes: it already holds the network, the
//! TLS library and the broker that tells the app the address and token, and
//! the camera's process stays with no listening socket.
use pai_msgs::face_angles::{Angle, Choice, FaceApp, FaceCapture, Offered, capture_id_ok};
use pai_msgs::{NameAnswer, NameApp, NameOffered, NameState};
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The app's kinds, in the order `system.info`'s `can` lists them.
pub const KINDS: [&str; 3] = [
    "face.capture.get",
    "face.capture.choose",
    "face.capture.reach",
];
pub const START_KIND: &str = "face.capture.start";
pub const READY_KIND: &str = "face.capture.ready";
pub const ENDED_KIND: &str = "face.capture.ended";
pub const DONE_KIND: &str = "face.capture.done";
/// The camera stopped the photos ([`pai_msgs::face_angles::Fault`]).
pub const ERROR_KIND: &str = "face.capture.error";
/// The photos taken before a name (`pending` on `done`), now kept under the
/// name "who you are" confirmed, or let go with none.
pub const SAVED_KIND: &str = "face.capture.saved";

/// "Who you are"'s name said back, offered to the app to confirm on the
/// phone: `{"state": "ready", "url", "token", "at"}`, then `confirmed` or
/// `asking_again` with `by` and `at`. Never the name.
pub const NAME_KIND: &str = "onboarding.name";
/// The offered name's path on the local listener: `/name/<offer_id>`.
pub const NAME_PATH: &str = "/name/";
/// The most bytes of the app's answer's body.
const MOST_NAME_BODY: usize = 1024;
/// The most offers' events remembered as told.
const MOST_NAMES_TOLD: usize = 64;

/// The local HTTPS port the photos are served on, while the face phase runs.
pub const PORT: u16 = 8443;
/// The folder in pai-cloud's state folder its certificate is kept in.
pub const CERT_FOLDER: &str = "face-photos";
/// The probe's path: 204 to the phase's token.
pub const PROBE_PATH: &str = "/face/probe";

pub const NO_PHOTO: &str = "no photo is offered now";
pub const NO_LONGER: &str = "this photo is no longer offered";
pub const TOO_LATE: &str = "too late: the lamp already moved on";
pub const NOT_SEEN: &str = "this photo was not the angle asked: the lamp takes it again";
pub const NO_WALK: &str = "no face photos are being taken now";

/// The most bytes of a request's head read before it is answered.
const MOST_HEAD: usize = 4096;
/// A connection that says nothing for this long is let go.
const IO_WAIT: Duration = Duration::from_secs(3);
/// The eyes' answer to a preview ask, at most (about 55 KB of base64).
const MOST_PREVIEW_REPLY: u64 = 512 * 1024;

/// The capture awaiting its choice, as served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub walk_id: u64,
    pub offered: Offered,
    pub token: String,
    pub jpeg: Option<Vec<u8>>,
    /// No longer offered by the voice: still served until its capture
    /// ends, never chosen.
    pub closed: bool,
}

/// Where the photos are served now: the Wi-Fi address and port, and the
/// certificate's pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub address: Ipv4Addr,
    pub port: u16,
    pub pin: String,
}

/// What the tick, the kinds and the listener share.
#[derive(Debug, Default)]
pub struct State {
    walk_id: Option<u64>,
    /// The phase's `started_at`: a redo of "who you are" keeps the walk's
    /// id and begins a new phase, told again from its start.
    started_at: Option<u64>,
    started_told: bool,
    /// What `face.capture.start` said, the ends told and `done`'s, for the
    /// catch-up `face.capture.get {}` of an app that opens mid-phase.
    start: Option<Value>,
    ended: Vec<Value>,
    done: Option<Value>,
    /// `done` told with `pending`: its `saved` is told once it settles.
    pending_told: bool,
    probe_token: Option<String>,
    offer: Option<Offer>,
    ready_told: Vec<String>,
    ended_told: Vec<(String, String)>,
    done_told: bool,
    local: Option<Local>,
    /// "Who you are"'s name offers: kept through the face phase's own
    /// resets.
    name: Names,
}

/// The name offers as pai-cloud serves them.
#[derive(Debug, Default)]
struct Names {
    walk_id: Option<u64>,
    /// The offer the app may fetch and answer now.
    live: Option<NameLive>,
    /// Each offer's events pushed, by id and state.
    told: Vec<(String, NameState)>,
    /// The listener is open for a name alone (no face phase holds it).
    opened: bool,
}

#[derive(Debug)]
struct NameLive {
    id: String,
    token: String,
    /// Answered by the app: no second answer is taken.
    answered: bool,
}

/// Opens and closes the local listener.
pub trait Door: Send {
    /// Opens it, serving from `shared`; where, or `None` when it can't
    /// (no Wi-Fi address, no certificate, the port taken).
    fn open(&mut self, shared: Arc<Mutex<State>>) -> Option<Local>;
    fn close(&mut self);
}

/// A listener that never opens: for a lamp with no network to serve on,
/// and for tests.
pub struct Closed;

impl Door for Closed {
    fn open(&mut self, _: Arc<Mutex<State>>) -> Option<Local> {
        None
    }
    fn close(&mut self) {}
}

/// The four-angle photos' side of pai-cloud.
pub struct Photos {
    shared: Arc<Mutex<State>>,
    door: Mutex<Box<dyn Door>>,
    eyes: PathBuf,
}

impl std::fmt::Debug for Photos {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Photos")
            .field("eyes", &self.eyes)
            .finish_non_exhaustive()
    }
}

/// A fresh token: 16 random bytes as 32 lower-case hex digits.
pub fn token() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 16];
    // A failing system random leaves no usable token: the all-zero one is
    // never handed out, since nothing is served without a token match and
    // the listener refuses to open below.
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        return String::new();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Equal in time that does not depend on where they differ.
pub fn same_token(given: &[u8], token: &str) -> bool {
    let token = token.as_bytes();
    if token.is_empty() || given.len() != token.len() {
        return false;
    }
    given
        .iter()
        .zip(token)
        .fold(0u8, |differ, (a, b)| differ | (a ^ b))
        == 0
}

impl Photos {
    /// From the environment: `None` unless `PAI_FACE_ANGLES=on`, with the
    /// eyes' socket (`PAI_EYES_WHO_SOCKET`, absolute) and a state folder
    /// for the certificate.
    pub fn from_environment() -> Option<Arc<Self>> {
        if !pai_msgs::face_angles::on() {
            return None;
        }
        let eyes = std::env::var_os("PAI_EYES_WHO_SOCKET")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())?;
        let state = std::env::var_os("STATE_DIRECTORY").map(PathBuf::from)?;
        let state = state
            .to_string_lossy()
            .split(':')
            .next()
            .map(PathBuf::from)?;
        Some(Arc::new(Self::new(
            eyes,
            Box::new(TlsDoor::new(state.join(CERT_FOLDER))),
        )))
    }

    pub fn new(eyes: PathBuf, door: Box<dyn Door>) -> Self {
        Self {
            shared: Arc::new(Mutex::new(State::default())),
            door: Mutex::new(door),
            eyes,
        }
    }

    pub fn eyes(&self) -> &Path {
        &self.eyes
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One look at the voice's heartbeat at `now_ms`: what to push, in
    /// order. A new walk's face phase opens the listener and pushes
    /// `start`; each capture's end pushes `ended`; a new capture awaiting
    /// its choice gets a token and its preview (`preview`, asked of the
    /// eyes) and pushes `ready`; `done`, or the phase gone, closes the
    /// listener and lets every preview go.
    pub fn look(
        &self,
        heartbeat: Option<&FaceCapture>,
        now_ms: u64,
        preview: impl FnOnce(&str) -> Option<Vec<u8>>,
    ) -> Vec<(&'static str, Value)> {
        let mut pushes = Vec::new();
        let mut state = self.state();
        let Some(capture) = heartbeat else {
            if state.walk_id.is_some() {
                let name = std::mem::take(&mut state.name);
                let local = state.local.take();
                *state = State::default();
                state.name = name;
                // A name offered still holds the listener.
                if state.name.live.is_some() && local.is_some() {
                    state.local = local;
                    state.name.opened = true;
                } else {
                    drop(state);
                    self.close();
                }
            }
            return pushes;
        };
        if state.walk_id != Some(capture.walk_id) || state.started_at != Some(capture.started_at) {
            let open_before = state.local.is_some();
            let name = std::mem::take(&mut state.name);
            *state = State {
                walk_id: Some(capture.walk_id),
                started_at: Some(capture.started_at),
                name,
                ..State::default()
            };
            if open_before {
                drop(state);
                self.close();
                state = self.state();
            }
        }
        if state.done_told {
            // The photos pending a name settled: told once, and `get`'s
            // catch-up says it.
            if state.pending_told && capture.pending == Some(false) {
                state.pending_told = false;
                let saved = capture.saved.unwrap_or(false);
                if let Some(done) = state.done.as_mut() {
                    done["saved"] = json!(saved);
                    done["pending"] = json!(false);
                }
                pushes.push((
                    SAVED_KIND,
                    json!({"walk_id": capture.walk_id, "saved": saved}),
                ));
            }
            return pushes;
        }
        if !state.started_told {
            state.started_told = true;
            if capture.done.is_none() {
                let probe = token();
                state.probe_token = Some(probe.clone()).filter(|token| !token.is_empty());
                drop(state);
                let local = self.door().open(self.shared.clone());
                state = self.state();
                state.local = local.clone();
                state.name.opened = false;
                let mut start = json!({"walk_id": capture.walk_id,
                    "started_at": capture.started_at, "angles_total": Angle::ALL.len()});
                if let (Some(local), Some(probe)) = (&local, &state.probe_token) {
                    start["local"] = json!({
                        "probe_url": format!("https://{}:{}{PROBE_PATH}", local.address, local.port),
                        "token": probe,
                        "cert_sha256": local.pin,
                    });
                }
                state.start = Some(start.clone());
                pushes.push((START_KIND, start));
            }
        }
        for ended in &capture.ended {
            let key = (ended.capture_id.clone(), ended.outcome.name().to_owned());
            if !state.ended_told.contains(&key) {
                state.ended_told.push(key);
                let mut told = json!({
                    "walk_id": capture.walk_id,
                    "capture_id": ended.capture_id,
                    "angle": ended.angle,
                    "outcome": ended.outcome,
                });
                if let Some(why) = &ended.why {
                    told["why"] = json!(why);
                }
                state.ended.push(told.clone());
                pushes.push((ENDED_KIND, told));
            }
        }
        match &capture.offered {
            // A frame not seen is shown though its capture ended (retaken).
            // Served until the capture ends, not only until its decide
            // time: a slow app still loads it (lamp-e82d, 10 Dec).
            Some(offered)
                if (offered.seen == Some(false)
                    || !capture
                        .ended
                        .iter()
                        .any(|ended| ended.capture_id == offered.capture_id)) =>
            {
                let new = state
                    .offer
                    .as_ref()
                    .is_none_or(|offer| offer.offered.capture_id != offered.capture_id);
                if new {
                    state.offer = Some(Offer {
                        walk_id: capture.walk_id,
                        offered: offered.clone(),
                        token: token(),
                        jpeg: preview(&offered.capture_id),
                        closed: false,
                    });
                } else if let Some(offer) = state.offer.as_mut() {
                    // A later decide time (the line played longer).
                    offer.offered.decide_by = offered.decide_by;
                }
                if !state.ready_told.contains(&offered.capture_id) {
                    state.ready_told.push(offered.capture_id.clone());
                    if let Some(ready) = fields(&state, now_ms) {
                        eprintln!(
                            "pai-cloud: face photos: offered to the app: {} {}",
                            offered.capture_id,
                            ready["local"]["url"]
                                .as_str()
                                .unwrap_or("(no local url: no Wi-Fi address or no preview)")
                        );
                        pushes.push((READY_KIND, ready));
                    }
                }
            }
            // Ended, or another, or none: its preview goes once its capture
            // ended (a frame not seen stays until the next offer).
            _ => {
                let keep = state.offer.as_ref().is_some_and(|offer| {
                    offer.walk_id == capture.walk_id
                        && (offer.offered.seen == Some(false)
                            || !capture
                                .ended
                                .iter()
                                .any(|ended| ended.capture_id == offer.offered.capture_id))
                        && capture.done.is_none()
                });
                match state.offer.as_mut() {
                    Some(offer) if keep => offer.closed = true,
                    _ => state.offer = None,
                }
            }
        }
        if let Some(fault) = &capture.fault {
            let mut told = json!({"walk_id": capture.walk_id, "why": fault.why});
            if let Some(angle) = fault.angle {
                told["angle"] = json!(angle);
            }
            eprintln!(
                "pai-cloud: face photos: the camera stopped them: {}",
                fault.why
            );
            pushes.push((ERROR_KIND, told));
        }
        if let Some(done) = &capture.done {
            state.done_told = true;
            state.offer = None;
            state.probe_token = None;
            // A name offered still holds the listener.
            let name_holds = state.name.live.is_some() && state.local.is_some();
            if name_holds {
                state.name.opened = true;
            } else {
                state.local = None;
            }
            let mut told = json!({"walk_id": capture.walk_id, "angles": done});
            if let Some(saved) = capture.saved {
                told["saved"] = json!(saved);
            }
            if capture.pending == Some(true) {
                told["pending"] = json!(true);
                state.pending_told = true;
            }
            state.done = Some(told.clone());
            pushes.push((DONE_KIND, told));
            drop(state);
            if !name_holds {
                self.close();
            }
        }
        pushes
    }

    /// One look at the voice's name offers (`name_offers` on its heartbeat,
    /// of walk `walk_id`): what to push, in order. A new offer
    /// opens the listener if no face phase holds it, gets a token of its
    /// own and pushes `ready` with its local URL; each settled one pushes
    /// `confirmed` or `asking_again` and lets its token go, as does an
    /// offer gone from the heartbeat (voided). No push carries the name.
    pub fn look_name(
        &self,
        walk_id: Option<u64>,
        offers: &[NameOffered],
    ) -> Vec<(&'static str, Value)> {
        let mut pushes = Vec::new();
        let mut state = self.state();
        if state.name.walk_id != walk_id {
            state.name.walk_id = walk_id;
            state.name.told.clear();
            state.name.live = None;
        }
        for offered in offers {
            let key = (offered.offer_id.clone(), offered.state);
            if state.name.told.contains(&key) || !capture_id_ok(&offered.offer_id) {
                continue;
            }
            if state.name.told.len() >= MOST_NAMES_TOLD {
                state.name.told.remove(0);
            }
            state.name.told.push(key);
            match offered.state {
                NameState::Ready => {
                    // Settled already (pai-cloud restarted): nothing to offer.
                    if offers.iter().any(|other| {
                        other.offer_id == offered.offer_id && other.state != NameState::Ready
                    }) {
                        continue;
                    }
                    if state.local.is_none() {
                        drop(state);
                        let local = self.door().open(self.shared.clone());
                        state = self.state();
                        state.name.opened = local.is_some();
                        state.local = local;
                    }
                    let token = token();
                    let Some(local) = state.local.clone().filter(|_| !token.is_empty()) else {
                        eprintln!(
                            "pai-cloud: name offered: no local link, so the app is not offered it"
                        );
                        continue;
                    };
                    state.name.live = Some(NameLive {
                        id: offered.offer_id.clone(),
                        token: token.clone(),
                        answered: false,
                    });
                    eprintln!("pai-cloud: name offered to the app: {}", offered.offer_id);
                    pushes.push((
                        NAME_KIND,
                        json!({
                            "state": "ready",
                            "url": format!("https://{}:{}{NAME_PATH}{}", local.address, local.port, offered.offer_id),
                            "token": token,
                            "at": offered.at,
                            // The lamp takes `editing` (Mobile on #9839, 14 Dec).
                            "hold": true,
                        }),
                    ));
                }
                NameState::Confirmed | NameState::AskingAgain => {
                    if state
                        .name
                        .live
                        .as_ref()
                        .is_some_and(|live| live.id == offered.offer_id)
                    {
                        state.name.live = None;
                    }
                    let mut told = json!({"state": offered.state, "at": offered.at});
                    if let Some(by) = &offered.by {
                        told["by"] = json!(by);
                    }
                    pushes.push((NAME_KIND, told));
                }
            }
        }
        // Voided: gone from the heartbeat.
        if state
            .name
            .live
            .as_ref()
            .is_some_and(|live| !offers.iter().any(|offered| offered.offer_id == live.id))
        {
            state.name.live = None;
        }
        // The listener opened for a name alone closes with its last offer.
        if state.name.live.is_none() && state.name.opened {
            state.name.opened = false;
            state.local = None;
            drop(state);
            self.close();
        }
        pushes
    }

    fn door(&self) -> std::sync::MutexGuard<'_, Box<dyn Door>> {
        self.door
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn close(&self) {
        self.door().close();
    }

    /// Whether the listener is open now.
    pub fn serving(&self) -> bool {
        self.state().local.is_some()
    }

    /// `face.capture.get`: `{}` or `{"capture_id"}`, the awaiting capture's
    /// `ready` fields, `local` among them, never the picture. `{}` with
    /// none awaiting, while a phase is known: what the app missed, so one
    /// that opens mid-phase can still probe and answer `reach` — the start's
    /// fields (the probe's `local` while the listener is open) with the
    /// ends so far as `ended`, or once it is over `done`'s fields.
    pub fn get(&self, data: &Value, now_ms: u64) -> Result<Value, String> {
        let asked = match data.get("capture_id") {
            None | Some(Value::Null) => None,
            Some(Value::String(id)) if capture_id_ok(id) => Some(id.as_str()),
            Some(_) => return Err("capture_id must be 16 lower-case hex digits".into()),
        };
        let state = self.state();
        let current = state
            .offer
            .as_ref()
            .filter(|offer| !offer.closed && now_ms < offer.offered.decide_by);
        match (asked, current) {
            (None, None) => match (&state.done, &state.start) {
                (Some(done), _) => Ok(done.clone()),
                (None, Some(start)) => {
                    let mut phase = start.clone();
                    if state.local.is_none()
                        && let Some(fields) = phase.as_object_mut()
                    {
                        fields.remove("local");
                    }
                    phase["ended"] = json!(state.ended);
                    Ok(phase)
                }
                (None, None) => Err(NO_PHOTO.into()),
            },
            (Some(_), None) => Err(NO_LONGER.into()),
            (Some(id), Some(offer)) if offer.offered.capture_id != id => Err(NO_LONGER.into()),
            _ => fields(&state, now_ms).ok_or_else(|| NO_PHOTO.into()),
        }
    }

    /// `face.capture.choose`: the choice for the voice, or why not.
    pub fn choose(&self, data: &Value, now_ms: u64) -> Result<FaceApp, String> {
        let id = data
            .get("capture_id")
            .and_then(Value::as_str)
            .filter(|id| capture_id_ok(id))
            .ok_or("capture_id must be 16 lower-case hex digits")?;
        let choice: Choice = data
            .get("choice")
            .cloned()
            .and_then(|choice| serde_json::from_value(choice).ok())
            .ok_or("choice must be keep or retake")?;
        let state = self.state();
        match state.offer.as_ref() {
            // A frame not seen is only shown: nothing to choose.
            Some(offer) if offer.offered.capture_id == id && offer.offered.seen == Some(false) => {
                Err(NOT_SEEN.into())
            }
            Some(offer) if offer.offered.capture_id == id => {
                if offer.closed || now_ms >= offer.offered.decide_by {
                    Err(TOO_LATE.into())
                } else {
                    Ok(FaceApp::Choose {
                        capture_id: id.to_owned(),
                        choice,
                    })
                }
            }
            _ if state.ready_told.iter().any(|told| told == id) => Err(TOO_LATE.into()),
            _ => Err(NO_LONGER.into()),
        }
    }

    /// `face.capture.reach`: whether the app can see the photos, for the
    /// voice, for this walk's face phase.
    pub fn reach(&self, data: &Value) -> Result<FaceApp, String> {
        let walk_id = data
            .get("walk_id")
            .and_then(Value::as_u64)
            .ok_or("walk_id must be the walk's id")?;
        let reachable = data
            .get("reachable")
            .and_then(Value::as_bool)
            .ok_or("reachable must be true or false")?;
        if let Some(why) = data.get("why")
            && !matches!(
                why.as_str(),
                Some("no_permission" | "not_same_network" | "other")
            )
        {
            return Err("why must be no_permission, not_same_network or other".into());
        }
        let state = self.state();
        if state.walk_id != Some(walk_id) || state.done_told {
            return Err(NO_WALK.into());
        }
        Ok(FaceApp::Reach { walk_id, reachable })
    }

    /// The preview of `capture_id`, asked of the eyes over their socket
    /// (only pai-cloud may): the JPEG's bytes, or `None`.
    pub fn ask_preview(&self, capture_id: &str) -> Option<Vec<u8>> {
        use base64::Engine as _;
        let line = json!({"angle_preview": capture_id});
        let mut stream = std::os::unix::net::UnixStream::connect(&self.eyes).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .ok()?;
        stream.write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut reply = String::new();
        io::BufRead::read_line(
            &mut io::BufReader::new(stream.take(MOST_PREVIEW_REPLY)),
            &mut reply,
        )
        .ok()?;
        let reply: Value = serde_json::from_str(reply.trim()).ok()?;
        (reply.get("capture_id").and_then(Value::as_str) == Some(capture_id))
            .then(|| reply.get("image").and_then(Value::as_str))
            .flatten()
            .and_then(|image| base64::engine::general_purpose::STANDARD.decode(image).ok())
            .filter(|jpeg| jpeg.starts_with(&[0xff, 0xd8]))
    }
}

/// The voice's socket for what the app said: beside its say socket
/// (`PAI_SAY_SOCKET`, else pai-voice's own), `face.sock`.
pub fn voice_socket() -> PathBuf {
    std::env::var_os("PAI_SAY_SOCKET")
        .map_or_else(|| PathBuf::from(crate::settings::SAY_SOCKET), PathBuf::from)
        .with_file_name(pai_msgs::face_angles::APP_SOCKET_NAME)
}

/// Hands `said` to the voice at `socket`: one line out, its answer back
/// within 2 s. `Ok` only when the voice took it.
pub fn tell_voice(socket: &Path, said: &FaceApp) -> Result<(), String> {
    const NOT_TOLD: &str = "the lamp could not be told just now";
    let line = serde_json::to_string(said).map_err(|_| NOT_TOLD.to_owned())?;
    let told = (|| -> io::Result<Value> {
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        writeln!(stream, "{line}")?;
        let mut reply = String::new();
        io::BufRead::read_line(&mut io::BufReader::new(stream.take(1_024)), &mut reply)?;
        serde_json::from_str(reply.trim()).map_err(io::Error::other)
    })()
    .map_err(|_| NOT_TOLD.to_owned())?;
    if told.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(())
    } else {
        Err(NOT_TOLD.to_owned())
    }
}

/// Asks the voice at `socket` one of the app's walk asks (`walk`, the line's
/// `{"walk": {...}}`, `PAI_ONBOARDING_APP_LEADS`): its answer within 2 s,
/// or why not.
pub fn ask_voice(socket: &Path, walk: &Value) -> Result<Value, String> {
    const NOT_TOLD: &str = "the lamp could not be told just now";
    let line = json!({ "walk": walk }).to_string();
    let told = (|| -> io::Result<Value> {
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        writeln!(stream, "{line}")?;
        let mut reply = String::new();
        io::BufRead::read_line(&mut io::BufReader::new(stream.take(4_096)), &mut reply)?;
        serde_json::from_str(reply.trim()).map_err(io::Error::other)
    })()
    .map_err(|_| NOT_TOLD.to_owned())?;
    match told.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_owned()),
        None => Ok(told),
    }
}

/// The awaiting capture's `ready` fields at `now_ms`, with `local` while
/// the listener is open.
fn fields(state: &State, now_ms: u64) -> Option<Value> {
    let offer = state.offer.as_ref()?;
    let offered = &offer.offered;
    let mut fields = json!({
        "walk_id": offer.walk_id,
        "capture_id": offered.capture_id,
        "angle": offered.angle,
        "attempt": offered.attempt,
        "angles_total": offered.angles_total,
        "angle_index": offered.angle_index,
        "decide_in_ms": offered.decide_by.saturating_sub(now_ms),
        "decide_by": offered.decide_by,
    });
    if let Some(seen) = offered.seen {
        fields["seen"] = json!(seen);
    }
    if let Some(why) = &offered.why {
        fields["why"] = json!(why);
    }
    if let Some(hint) = &offered.hint {
        fields["hint"] = json!(hint);
    }
    if let Some(local) = &state.local
        && offer.jpeg.is_some()
        && !offer.token.is_empty()
    {
        fields["local"] = json!({
            "url": format!("https://{}:{}/face/{}.jpg", local.address, local.port, offered.capture_id),
            "token": offer.token,
            "cert_sha256": local.pin,
        });
    }
    Some(fields)
}

/// One answer of the local listener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// The body is JSON (a name's), not a photo.
    pub json: bool,
}

impl Response {
    fn empty(status: u16) -> Self {
        Self {
            status,
            body: Vec::new(),
            json: false,
        }
    }

    fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            body: value.to_string().into_bytes(),
            json: true,
        }
    }

    /// The whole HTTP/1.1 response, closing the connection.
    pub fn bytes(&self) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            401 => "Unauthorized",
            409 => "Conflict",
            503 => "Service Unavailable",
            _ => "Not Found",
        };
        let mut head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
            self.status,
            self.body.len()
        );
        if self.json {
            head.push_str("Content-Type: application/json\r\n");
        } else if self.status == 200 {
            head.push_str("Content-Type: image/jpeg\r\n");
        }
        if self.status == 401 {
            head.push_str("WWW-Authenticate: Bearer\r\n");
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

/// The listener's answer to one request's head at `now_ms`: the probe, 204
/// to the phase's token; the awaiting capture's preview, 200 to its own
/// token until its decide time; 401 to a missing or wrong token; 404 to
/// anything else, a capture not awaiting or past its time among them.
/// Nothing is ever listed.
pub fn respond(state: &State, head: &[u8], _now_ms: u64) -> Response {
    let Ok(head) = std::str::from_utf8(head) else {
        return Response::empty(404);
    };
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(path), Some(version)) = (request.next(), request.next(), request.next())
    else {
        return Response::empty(404);
    };
    if !version.starts_with("HTTP/1.") || request.next().is_some() {
        return Response::empty(404);
    }
    let bearer = lines
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("authorization")
                .then(|| value.trim().strip_prefix("Bearer ").map(str::trim))
                .flatten()
        })
        .unwrap_or_default();
    if path == PROBE_PATH {
        return match &state.probe_token {
            Some(token) if state.local.is_some() && same_token(bearer.as_bytes(), token) => {
                Response::empty(204)
            }
            Some(_) if state.local.is_some() => Response::empty(401),
            _ => Response::empty(404),
        };
    }
    let Some(id) = path
        .strip_prefix("/face/")
        .and_then(|rest| rest.strip_suffix(".jpg"))
        .filter(|id| capture_id_ok(id))
    else {
        return Response::empty(404);
    };
    let Some((offer, jpeg)) = state
        .offer
        .as_ref()
        .filter(|offer| offer.offered.capture_id == id)
        .and_then(|offer| offer.jpeg.as_ref().map(|jpeg| (offer, jpeg)))
    else {
        return Response::empty(404);
    };
    if !same_token(bearer.as_bytes(), &offer.token) {
        return Response::empty(401);
    }
    Response {
        status: 200,
        body: jpeg.clone(),
        json: false,
    }
}

/// The request's method, path and bearer token, from its head; `None` for
/// anything that is no HTTP/1 request.
fn request_parts(head: &[u8]) -> Option<(&str, &str, &str)> {
    let head = std::str::from_utf8(head).ok()?;
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path), Some(version)) =
        (request.next(), request.next(), request.next())
    else {
        return None;
    };
    if !version.starts_with("HTTP/1.") || request.next().is_some() {
        return None;
    }
    let bearer = lines
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("authorization")
                .then(|| value.trim().strip_prefix("Bearer ").map(str::trim))
                .flatten()
        })
        .unwrap_or_default();
    Some((method, path, bearer))
}

/// Whether the request's head asks for an offered name (`/name/…`).
pub fn is_name_request(head: &[u8]) -> bool {
    request_parts(head).is_some_and(|(_, path, _)| path.starts_with(NAME_PATH))
}

/// The body's length its head says (`Content-Length`), 0 with none.
fn content_length(head: &[u8]) -> Option<usize> {
    let head = std::str::from_utf8(head).ok()?;
    let mut length = 0;
    for line in head
        .split("\r\n")
        .skip(1)
        .take_while(|line| !line.is_empty())
    {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    Some(length)
}

/// The listener's answer to a name's request (`head`, `body`): the offered
/// name to `GET /name/<id>` with the offer's own token, 200 `{"name"}`;
/// the app's answer to `POST /name/<id>`, `{"answer": "correct" | "wrong"}`
/// or `{"answer": "typed", "name"}` (1 to 64 characters, trimmed), 200
/// `{"state": "confirmed" | "asking_again"}`. 401 to a missing or wrong
/// token; 404 to an id never offered (or any other method); 409 to an
/// offer settled, voided or already answered; 400 to a body that is none of
/// those; 503 when the voice could not be asked. The name and the answer go
/// to and from the voice on its socket (`ask`), the voice deciding which
/// answer came first; nothing changes on any refusal.
pub fn respond_name(
    shared: &Mutex<State>,
    head: &[u8],
    body: &[u8],
    ask: &mut dyn FnMut(&NameApp) -> Result<Value, String>,
) -> Response {
    let Some((method, path, bearer)) = request_parts(head) else {
        return Response::empty(404);
    };
    let Some(id) = path
        .strip_prefix(NAME_PATH)
        .filter(|id| capture_id_ok(id))
        .map(str::to_owned)
    else {
        return Response::empty(404);
    };
    let lock = || {
        shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    };
    {
        let state = lock();
        match state.name.live.as_ref() {
            Some(live) if live.id == id => {
                if !same_token(bearer.as_bytes(), &live.token) {
                    return Response::empty(401);
                }
                if live.answered {
                    return Response::empty(409);
                }
            }
            _ if state.name.told.iter().any(|(told, _)| *told == id) => {
                return Response::empty(409);
            }
            _ => return Response::empty(404),
        }
    }
    match method {
        "GET" => match ask(&NameApp::NameGet { offer_id: id }) {
            Ok(answer) => match answer.get("name").and_then(Value::as_str) {
                Some(name) => Response::json(200, &json!({"name": name})),
                None => Response::empty(409),
            },
            Err(_) => Response::empty(503),
        },
        "POST" => {
            let Ok(asked) = serde_json::from_slice::<Value>(body) else {
                return Response::empty(400);
            };
            let Some(answer) = asked
                .get("answer")
                .cloned()
                .and_then(|answer| serde_json::from_value::<NameAnswer>(answer).ok())
            else {
                return Response::empty(400);
            };
            let name = match answer {
                NameAnswer::Typed => {
                    match asked
                        .get("name")
                        .and_then(Value::as_str)
                        .and_then(pai_msgs::typed_name)
                    {
                        Some(name) => Some(name),
                        None => return Response::empty(400),
                    }
                }
                _ => None,
            };
            // Editing holds the wait, settling nothing: no claim.
            let holding = matches!(answer, NameAnswer::Editing | NameAnswer::EditingCancelled);
            if holding {
                if !lock()
                    .name
                    .live
                    .as_ref()
                    .is_some_and(|live| live.id == id && !live.answered)
                {
                    return Response::empty(409);
                }
                let said = NameApp::NameAnswer {
                    offer_id: id.clone(),
                    answer,
                    name: None,
                };
                return match ask(&said) {
                    Ok(told) => match told.get("state").and_then(Value::as_str) {
                        Some(state) => Response::json(
                            200,
                            &json!({"state": state, "decide_in_ms": told.get("decide_in_ms")}),
                        ),
                        None => Response::empty(409),
                    },
                    Err(_) => Response::empty(503),
                };
            }
            // Claimed before the voice is asked: one answer per offer.
            {
                let mut state = lock();
                match state.name.live.as_mut() {
                    Some(live) if live.id == id && !live.answered => live.answered = true,
                    _ => return Response::empty(409),
                }
            }
            let said = NameApp::NameAnswer {
                offer_id: id.clone(),
                answer,
                name,
            };
            let unclaim = || {
                if let Some(live) = lock().name.live.as_mut().filter(|live| live.id == id) {
                    live.answered = false;
                }
            };
            match ask(&said) {
                Ok(told) => match told.get("state").and_then(Value::as_str) {
                    Some(state) => Response::json(200, &json!({"state": state})),
                    None if told.get("error").and_then(Value::as_str) == Some("bad_name") => {
                        unclaim();
                        Response::empty(400)
                    }
                    None => Response::empty(409),
                },
                Err(_) => {
                    unclaim();
                    Response::empty(503)
                }
            }
        }
        _ => Response::empty(404),
    }
}

/// Asks the voice at `socket` of an offered name: its answer line within
/// 2 s, or why not.
pub fn ask_name(socket: &Path, said: &NameApp) -> Result<Value, String> {
    const NOT_TOLD: &str = "the lamp could not be told just now";
    let line = serde_json::to_string(said).map_err(|_| NOT_TOLD.to_owned())?;
    (|| -> io::Result<Value> {
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        writeln!(stream, "{line}")?;
        let mut reply = String::new();
        io::BufRead::read_line(&mut io::BufReader::new(stream.take(1_024)), &mut reply)?;
        serde_json::from_str(reply.trim()).map_err(io::Error::other)
    })()
    .map_err(|_| NOT_TOLD.to_owned())
}

/// The lamp's Wi-Fi address, from `/proc/net/route`'s text: the default
/// route's interface when it is a Wi-Fi one (`wl…`), and the private
/// address the lamp reaches its gateway from. Never the hotspot's (a
/// hotspot has no default route of its own) and never all addresses.
pub fn wifi_address(route: &str) -> Option<Ipv4Addr> {
    let (interface, gateway) = crate::lamp::default_route(route)?;
    if !interface.starts_with("wl") {
        return None;
    }
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect((gateway, 9)).ok()?;
    socket
        .local_addr()
        .ok()
        .and_then(|address| match address.ip() {
            std::net::IpAddr::V4(ip) => usable(ip).then_some(ip),
            _ => None,
        })
}

/// Any IPv4 address of the Wi-Fi's own but loopback, link-local and
/// unspecified (lamp-0c89, 9 Dec: the office LAN is 172.168.20.0/23, not a
/// private range, and the app was never offered the photos).
fn usable(ip: Ipv4Addr) -> bool {
    !(ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast())
}

/// The certificate in `dir` (`cert.der`, `key.der`), made once: P-256,
/// valid to 2100, the key 0600 in a folder 0700, as pai-control keeps its
/// own. Its pin is the SHA-256 of the certificate's DER.
pub fn load_or_make(dir: &Path) -> io::Result<(Vec<u8>, Vec<u8>, String)> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let pin = |cert: &[u8]| -> String {
        ring::digest::digest(&ring::digest::SHA256, cert)
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    match std::fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() => {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?
        }
        Ok(_) => return Err(io::Error::other("the certificate's folder is no folder")),
        Err(_) => std::fs::DirBuilder::new().mode(0o700).create(dir)?,
    }
    let (cert_path, key_path) = (dir.join("cert.der"), dir.join("key.der"));
    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_path), std::fs::read(&key_path)) {
        let pin = pin(&cert);
        return Ok((cert, key, pin));
    }
    let key = rcgen::KeyPair::generate().map_err(io::Error::other)?;
    let mut params =
        rcgen::CertificateParams::new(vec!["lamp.local".to_owned()]).map_err(io::Error::other)?;
    params.not_before = rcgen::date_time_ymd(2026, 1, 1);
    params.not_after = rcgen::date_time_ymd(2100, 1, 1);
    let mut name = rcgen::DistinguishedName::new();
    name.push(rcgen::DnType::CommonName, "lamp face photos");
    params.distinguished_name = name;
    let cert = params
        .self_signed(&key)
        .map_err(io::Error::other)?
        .der()
        .to_vec();
    let key = key.serialize_der();
    for (path, bytes) in [(&key_path, &key), (&cert_path, &cert)] {
        use std::os::unix::fs::OpenOptionsExt;
        let temporary = path.with_extension("new");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
    }
    let pin = pin(&cert);
    Ok((cert, key, pin))
}

/// The real listener: HTTPS on the Wi-Fi address at [`PORT`], one
/// connection at a time on its own thread, closed by [`Door::close`].
pub struct TlsDoor {
    folder: PathBuf,
    route: PathBuf,
    running: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
}

impl TlsDoor {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            route: PathBuf::from("/proc/net/route"),
            running: None,
        }
    }
}

impl Door for TlsDoor {
    fn open(&mut self, shared: Arc<Mutex<State>>) -> Option<Local> {
        self.close();
        let address = wifi_address(&std::fs::read_to_string(&self.route).unwrap_or_default());
        let Some(address) = address else {
            eprintln!("pai-cloud: face photos: no Wi-Fi address, so the app can't see them");
            return None;
        };
        eprintln!("pai-cloud: face photos: served on {address}:{PORT}");
        let (cert, key, pin) = load_or_make(&self.folder)
            .map_err(|error| eprintln!("pai-cloud: face photos: no certificate: {error}"))
            .ok()?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .ok()?
            .with_no_client_auth()
            .with_single_cert(
                vec![rustls::pki_types::CertificateDer::from(cert)],
                rustls::pki_types::PrivateKeyDer::Pkcs8(key.into()),
            )
            .ok()?;
        let config = Arc::new(config);
        let listener = TcpListener::bind(SocketAddrV4::new(address, PORT))
            .map_err(|error| eprintln!("pai-cloud: face photos: port {PORT} not opened: {error}"))
            .ok()?;
        listener.set_nonblocking(true).ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::Builder::new()
            .name("face-photos".into())
            .spawn(move || serve(listener, config, shared, stopping))
            .ok()?;
        self.running = Some((stop, thread));
        eprintln!("pai-cloud: face photos: served on the Wi-Fi address, port {PORT}");
        Some(Local {
            address,
            port: PORT,
            pin,
        })
    }

    fn close(&mut self) {
        if let Some((stop, thread)) = self.running.take() {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
            eprintln!("pai-cloud: face photos: the local listener is closed");
        }
    }
}

impl Drop for TlsDoor {
    fn drop(&mut self) {
        self.close();
    }
}

fn serve(
    listener: TcpListener,
    config: Arc<rustls::ServerConfig>,
    shared: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let began = std::time::Instant::now();
                match answer_one(stream, &config, &shared) {
                    Ok(Some((what, status, bytes))) => eprintln!(
                        "pai-cloud: face photos: {what} from {} -> {status}, {bytes} bytes, {} ms",
                        peer.ip(),
                        began.elapsed().as_millis()
                    ),
                    Ok(None) => eprintln!(
                        "pai-cloud: face photos: a connection from {} closed before a request, {} ms",
                        peer.ip(),
                        began.elapsed().as_millis()
                    ),
                    Err(error) => eprintln!(
                        "pai-cloud: face photos: a connection from {} failed ({:?}: {}), {} ms",
                        peer.ip(),
                        error.kind(),
                        error,
                        began.elapsed().as_millis()
                    ),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn answer_one(
    stream: TcpStream,
    config: &Arc<rustls::ServerConfig>,
    shared: &Arc<Mutex<State>>,
) -> io::Result<Option<(String, u16, usize)>> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IO_WAIT))?;
    stream.set_write_timeout(Some(IO_WAIT))?;
    let connection = rustls::ServerConnection::new(config.clone()).map_err(io::Error::other)?;
    let mut tls = rustls::StreamOwned::new(connection, stream);
    let mut head = Vec::new();
    let mut buffer = [0u8; 512];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = tls.read(&mut buffer)?;
        if read == 0 || head.len() + read > MOST_HEAD {
            return Ok(None);
        }
        head.extend_from_slice(&buffer[..read]);
    }
    let response = if is_name_request(&head) {
        // The name's answer has a body: what came after the head, then the
        // rest of its length, at most [`MOST_NAME_BODY`].
        let end = head
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map_or(head.len(), |at| at + 4);
        let mut body = head.split_off(end);
        match content_length(&head) {
            Some(length) if length <= MOST_NAME_BODY => {
                while body.len() < length {
                    let read = tls.read(&mut buffer)?;
                    if read == 0 {
                        return Ok(None);
                    }
                    body.extend_from_slice(&buffer[..read]);
                }
                body.truncate(length);
                respond_name(shared, &head, &body, &mut |said| {
                    ask_name(&voice_socket(), said)
                })
            }
            _ => Response::empty(400),
        }
    } else {
        let state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        respond(&state, &head, crate::chat::now_ms())
    };
    tls.write_all(&response.bytes())?;
    tls.conn.send_close_notify();
    let _ = tls.flush();
    Ok(Some((
        request_line(&head),
        response.status,
        response.body.len(),
    )))
}

/// The request's method and path for the journal: a photo's capture id or
/// the probe, never a header (the token stays out).
fn request_line(head: &[u8]) -> String {
    let first = head.split(|byte| *byte == b'\r').next().unwrap_or_default();
    let first = String::from_utf8_lossy(first);
    let mut parts = first.split(' ');
    let method: String = parts.next().unwrap_or("?").chars().take(8).collect();
    let path = parts.next().unwrap_or("?");
    let path = match path
        .strip_prefix("/face/")
        .and_then(|rest| rest.strip_suffix(".jpg"))
    {
        Some(id) if capture_id_ok(id) => format!("/face/{id}.jpg"),
        _ if path == PROBE_PATH => PROBE_PATH.to_owned(),
        _ if path.strip_prefix(NAME_PATH).is_some_and(capture_id_ok) => path.to_owned(),
        _ => "(another path)".to_owned(),
    };
    format!("{method} {path}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::face_angles::{Ended, Outcome};
    use std::collections::BTreeMap;

    /// A listener that opens at a fixed address, and counts.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<(u32, u32)>>);

    impl Door for Fake {
        fn open(&mut self, _: Arc<Mutex<State>>) -> Option<Local> {
            self.0.lock().unwrap().0 += 1;
            Some(Local {
                address: Ipv4Addr::new(192, 168, 1, 23),
                port: PORT,
                pin: "ab".repeat(32),
            })
        }
        fn close(&mut self) {
            self.0.lock().unwrap().1 += 1;
        }
    }

    const ID: &str = "f3a9c2d4e5b60718";
    const WALK: u64 = 1_796_713_717_327;

    fn offered(id: &str, decide_by: u64) -> Offered {
        Offered {
            capture_id: id.into(),
            angle: Angle::Left,
            attempt: 1,
            angle_index: 2,
            angles_total: 4,
            decide_by,
            seen: None,
            why: None,
            hint: None,
        }
    }

    fn heartbeat() -> FaceCapture {
        FaceCapture {
            walk_id: WALK,
            started_at: WALK,
            saved: None,
            pending: None,
            offered: None,
            ended: Vec::new(),
            done: None,
            fault: None,
        }
    }

    /// The owner, 9 Dec: an angle the lamp retries is told as a retake
    /// with why `not_seen`; a camera fault is `face.capture.error` once,
    /// before the end.
    #[test]
    fn a_lamps_retry_and_a_camera_fault_are_told() {
        let (photos, _) = photos();
        let mut beat = heartbeat();
        photos.look(Some(&beat), WALK, |_| None);
        beat.ended = vec![Ended {
            capture_id: ID.into(),
            angle: Angle::Left,
            outcome: Outcome::Retake,
            why: Some("not_seen".into()),
        }];
        let pushes = photos.look(Some(&beat), WALK + 1, |_| None);
        assert_eq!(pushes[0].0, ENDED_KIND);
        assert_eq!(pushes[0].1["outcome"], "retake");
        assert_eq!(pushes[0].1["why"], "not_seen");
        beat.fault = Some(pai_msgs::face_angles::Fault {
            angle: Some(Angle::Right),
            why: "slide_closed".into(),
        });
        beat.done = Some(BTreeMap::new());
        beat.saved = Some(false);
        let pushes = photos.look(Some(&beat), WALK + 2, |_| None);
        let kinds: Vec<&str> = pushes.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, [ERROR_KIND, DONE_KIND]);
        assert_eq!(
            pushes[0].1,
            json!({"walk_id": WALK, "why": "slide_closed", "angle": "right"})
        );
        assert!(photos.look(Some(&beat), WALK + 3, |_| None).is_empty());
    }

    fn photos() -> (Photos, Fake) {
        let fake = Fake::default();
        (
            Photos::new("/x/who.sock".into(), Box::new(fake.clone())),
            fake,
        )
    }

    fn jpeg() -> Option<Vec<u8>> {
        Some(vec![0xff, 0xd8, 1, 2])
    }

    /// The pushes' `data` are the contract's, field for field, and no
    /// MQTT payload carries a picture.
    #[test]
    fn the_pushes_are_the_contracts_and_carry_no_picture() {
        let (photos, fake) = photos();
        let mut beat = heartbeat();
        let start = photos.look(Some(&beat), WALK, |_| None);
        assert_eq!(start.len(), 1);
        assert_eq!(start[0].0, "face.capture.start");
        let local = &start[0].1["local"];
        assert_eq!(start[0].1["walk_id"], WALK);
        assert_eq!(start[0].1["started_at"], WALK);
        assert_eq!(start[0].1["angles_total"], 4);
        assert_eq!(local["probe_url"], "https://192.168.1.23:8443/face/probe");
        assert_eq!(local["token"].as_str().unwrap().len(), 32);
        assert_eq!(local["cert_sha256"], "ab".repeat(32));
        beat.offered = Some(offered(ID, WALK + 10_000));
        let ready = photos.look(Some(&beat), WALK, |_| jpeg());
        assert_eq!(ready.len(), 1);
        let (kind, data) = &ready[0];
        assert_eq!(*kind, "face.capture.ready");
        let token = data["local"]["token"].as_str().unwrap().to_owned();
        assert_eq!(
            *data,
            json!({"walk_id": WALK, "capture_id": ID, "angle": "left", "attempt": 1,
                "angles_total": 4, "angle_index": 2, "decide_in_ms": 10000,
                "decide_by": WALK + 10_000,
                "local": {"url": format!("https://192.168.1.23:8443/face/{ID}.jpg"),
                    "token": token, "cert_sha256": "ab".repeat(32)}})
        );
        assert_ne!(token, local["token"].as_str().unwrap());
        // Told once.
        assert!(photos.look(Some(&beat), WALK + 1, |_| jpeg()).is_empty());
        beat.offered = None;
        beat.ended = vec![Ended {
            capture_id: ID.into(),
            angle: Angle::Left,
            outcome: Outcome::KeptNoAnswer,
            why: None,
        }];
        let ended = photos.look(Some(&beat), WALK + 11_000, |_| None);
        assert_eq!(
            ended,
            vec![(
                "face.capture.ended",
                json!({"walk_id": WALK, "capture_id": ID, "angle": "left", "outcome": "kept_no_answer"})
            )]
        );
        beat.done = Some(BTreeMap::from([
            (Angle::Front, Outcome::Kept),
            (Angle::Left, Outcome::KeptNoAnswer),
            (Angle::Right, Outcome::KeptNoApp),
            (Angle::Down, Outcome::NotSeen),
        ]));
        beat.saved = Some(true);
        let done = photos.look(Some(&beat), WALK + 12_000, |_| None);
        assert_eq!(
            done,
            vec![(
                "face.capture.done",
                json!({"walk_id": WALK, "angles": {"front": "kept", "left": "kept_no_answer",
                    "right": "kept_no_app", "down": "not_seen"}, "saved": true})
            )]
        );
        // The listener was opened once and is closed at done.
        assert_eq!(*fake.0.lock().unwrap(), (1, 1));
        assert!(!photos.serving());
        for (_, data) in start.iter().chain(&ready).chain(&ended).chain(&done) {
            let text = data.to_string();
            assert!(!text.contains("image") && !text.contains("jpeg"), "{text}");
        }
    }

    #[test]
    fn get_catches_up_and_never_answers_the_picture() {
        let (photos, _) = photos();
        assert_eq!(photos.get(&json!({}), WALK), Err(NO_PHOTO.into()));
        let mut beat = heartbeat();
        beat.offered = Some(offered(ID, WALK + 10_000));
        photos.look(Some(&beat), WALK, |_| jpeg());
        let caught = photos.get(&json!({}), WALK + 2_600).unwrap();
        assert_eq!(caught["capture_id"], ID);
        assert_eq!(caught["decide_in_ms"], 7_400);
        assert!(caught["local"]["url"].as_str().unwrap().ends_with(".jpg"));
        assert!(caught.get("image").is_none());
        assert_eq!(
            photos.get(&json!({"capture_id": ID}), WALK + 1).unwrap(),
            photos.get(&json!({}), WALK + 1).unwrap()
        );
        assert_eq!(
            photos.get(&json!({"capture_id": "0000000000000001"}), WALK),
            Err(NO_LONGER.into())
        );
        // Past its decide time: no longer offered.
        assert_eq!(
            photos.get(&json!({"capture_id": ID}), WALK + 10_000),
            Err(NO_LONGER.into())
        );
        // None awaiting now: the phase's catch-up, with no capture in it.
        let phase = photos.get(&json!({}), WALK + 10_000).unwrap();
        assert!(phase.get("capture_id").is_none(), "{phase}");
        assert_eq!(phase["walk_id"], WALK);
        assert!(photos.get(&json!({"capture_id": 7}), WALK).is_err());
    }

    /// An app that opens mid-phase, with no photo awaiting, still gets the
    /// probe and the ends so far from `get {}`, and once the phase is over
    /// its end; with no phase at all, as before.
    #[test]
    fn get_catches_up_mid_phase_between_photos_and_after_the_end() {
        let (photos, _) = photos();
        let mut beat = heartbeat();
        let start = photos.look(Some(&beat), WALK, |_| None).remove(0).1;
        let caught = photos.get(&json!({}), WALK + 1).unwrap();
        assert_eq!(caught["local"], start["local"]);
        assert_eq!(caught["walk_id"], WALK);
        assert_eq!(caught["angles_total"], 4);
        assert_eq!(caught["ended"], json!([]));
        assert!(caught.get("capture_id").is_none());
        beat.ended = vec![Ended {
            capture_id: ID.into(),
            angle: Angle::Front,
            outcome: Outcome::KeptNoApp,
            why: None,
        }];
        photos.look(Some(&beat), WALK + 2, |_| None);
        let caught = photos.get(&json!({}), WALK + 3).unwrap();
        assert_eq!(
            caught["ended"],
            json!([{"walk_id": WALK, "capture_id": ID, "angle": "front", "outcome": "kept_no_app"}])
        );
        // A photo awaiting: its `ready` fields, as before.
        beat.offered = Some(offered("0000000000000002", WALK + 10_000));
        photos.look(Some(&beat), WALK + 4, |_| jpeg());
        assert_eq!(
            photos.get(&json!({}), WALK + 5).unwrap()["capture_id"],
            "0000000000000002"
        );
        // Over: the end, the face not kept.
        beat.offered = None;
        beat.done = Some(BTreeMap::from([(Angle::Front, Outcome::NotSeen)]));
        beat.saved = Some(false);
        photos.look(Some(&beat), WALK + 6, |_| None);
        assert_eq!(
            photos.get(&json!({}), WALK + 7).unwrap(),
            json!({"walk_id": WALK, "angles": {"front": "not_seen"}, "saved": false})
        );
        for text in [
            photos.get(&json!({}), WALK + 7).unwrap().to_string(),
            start.to_string(),
        ] {
            assert!(!text.contains("image") && !text.contains("jpeg"), "{text}");
        }
        // The phase gone from the heartbeat: nothing to catch up.
        photos.look(None, WALK + 8, |_| None);
        assert_eq!(photos.get(&json!({}), WALK + 9), Err(NO_PHOTO.into()));
    }

    /// A redo of "who you are" keeps the walk's id and begins a new phase:
    /// it is told again from its start, its listener open again, and the
    /// app's reach and choice taken for it.
    #[test]
    fn a_redo_of_who_you_are_is_a_new_phase_told_from_its_start() {
        let (photos, fake) = photos();
        let mut beat = heartbeat();
        photos.look(Some(&beat), WALK, |_| None);
        beat.done = Some(BTreeMap::from([(Angle::Front, Outcome::NotSeen)]));
        beat.saved = Some(false);
        assert_eq!(photos.look(Some(&beat), WALK + 1, |_| None)[0].0, DONE_KIND);
        assert!(!photos.serving());
        assert_eq!(
            photos.reach(&json!({"walk_id": WALK, "reachable": true})),
            Err(NO_WALK.into())
        );
        let again = FaceCapture {
            started_at: WALK + 60_000,
            ..heartbeat()
        };
        let pushes = photos.look(Some(&again), WALK + 60_000, |_| None);
        assert_eq!(pushes.len(), 1);
        assert_eq!(pushes[0].0, START_KIND);
        assert_eq!(pushes[0].1["walk_id"], WALK);
        assert_eq!(pushes[0].1["started_at"], WALK + 60_000);
        assert!(photos.serving());
        assert!(
            photos
                .reach(&json!({"walk_id": WALK, "reachable": true}))
                .is_ok()
        );
        assert_eq!(*fake.0.lock().unwrap(), (2, 1));
    }

    /// The owner, 9 Dec: the photos are taken in "where you sit" before any
    /// name, so `done` says `saved` false and `pending` true; once "who you
    /// are" confirms the name they are kept under it and the app is told
    /// `face.capture.saved` with `saved` true, once; with no name, false.
    #[test]
    fn photos_pending_a_name_are_told_saved_once_it_comes() {
        for kept in [true, false] {
            let (photos, _) = photos();
            let mut beat = heartbeat();
            photos.look(Some(&beat), WALK, |_| None);
            beat.done = Some(BTreeMap::from([(Angle::Front, Outcome::Kept)]));
            beat.saved = Some(false);
            beat.pending = Some(true);
            assert_eq!(
                photos.look(Some(&beat), WALK + 1, |_| None),
                vec![(
                    DONE_KIND,
                    json!({"walk_id": WALK, "angles": {"front": "kept"}, "saved": false,
                        "pending": true})
                )]
            );
            assert!(photos.look(Some(&beat), WALK + 2, |_| None).is_empty());
            beat.saved = Some(kept);
            beat.pending = Some(false);
            assert_eq!(
                photos.look(Some(&beat), WALK + 3, |_| None),
                vec![(SAVED_KIND, json!({"walk_id": WALK, "saved": kept}))]
            );
            assert!(
                photos.look(Some(&beat), WALK + 4, |_| None).is_empty(),
                "once"
            );
            assert_eq!(photos.get(&json!({}), WALK + 5).unwrap()["saved"], kept);
        }
    }

    #[test]
    fn choose_is_taken_only_before_its_decide_time() {
        let (photos, _) = photos();
        let mut beat = heartbeat();
        beat.offered = Some(offered(ID, WALK + 10_000));
        photos.look(Some(&beat), WALK, |_| jpeg());
        assert_eq!(
            photos.choose(&json!({"capture_id": ID, "choice": "retake"}), WALK + 9_999),
            Ok(FaceApp::Choose {
                capture_id: ID.into(),
                choice: Choice::Retake
            })
        );
        assert_eq!(
            photos.choose(&json!({"capture_id": ID, "choice": "keep"}), WALK + 10_000),
            Err(TOO_LATE.into())
        );
        assert!(
            photos
                .choose(&json!({"capture_id": ID, "choice": "maybe"}), WALK)
                .is_err()
        );
        // Its end came: too late.
        beat.offered = None;
        photos.look(Some(&beat), WALK + 1, |_| None);
        assert_eq!(
            photos.choose(&json!({"capture_id": ID, "choice": "keep"}), WALK + 2),
            Err(TOO_LATE.into())
        );
        assert_eq!(
            photos.choose(
                &json!({"capture_id": "0000000000000001", "choice": "keep"}),
                WALK + 2
            ),
            Err(NO_LONGER.into())
        );
    }

    #[test]
    fn reach_is_taken_for_this_walk_only() {
        let (photos, _) = photos();
        assert_eq!(
            photos.reach(&json!({"walk_id": WALK, "reachable": true})),
            Err(NO_WALK.into())
        );
        photos.look(Some(&heartbeat()), WALK, |_| None);
        assert_eq!(
            photos.reach(&json!({"walk_id": WALK, "reachable": false, "why": "no_permission"})),
            Ok(FaceApp::Reach {
                walk_id: WALK,
                reachable: false
            })
        );
        assert!(
            photos
                .reach(&json!({"walk_id": WALK, "reachable": false, "why": "bored"}))
                .is_err()
        );
        assert!(
            photos
                .reach(&json!({"walk_id": WALK + 1, "reachable": true}))
                .is_err()
        );
        assert!(photos.reach(&json!({"walk_id": WALK})).is_err());
    }

    fn request(path: &str, token: Option<&str>) -> Vec<u8> {
        let mut head = format!("GET {path} HTTP/1.1\r\nHost: 192.168.1.23\r\n");
        if let Some(token) = token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        head.push_str("\r\n");
        head.into_bytes()
    }

    /// A frame not seen (the owner, 10 Dec): offered though its capture
    /// ended as a retake, with `seen` false, why and hint; no choice is
    /// taken for it.
    #[test]
    fn a_frame_not_seen_is_shown_with_its_hint_and_takes_no_choice() {
        let (photos, _) = photos();
        let mut beat = heartbeat();
        photos.look(Some(&beat), WALK, |_| None);
        beat.ended = vec![Ended {
            capture_id: ID.into(),
            angle: Angle::Left,
            outcome: Outcome::Retake,
            why: Some("not_seen".into()),
        }];
        let mut shown = offered(ID, WALK + 30_000);
        shown.seen = Some(false);
        shown.why = Some("not_seen".into());
        shown.hint = Some("turn_more".into());
        beat.offered = Some(shown);
        let pushes = photos.look(Some(&beat), WALK, |_| jpeg());
        let ready = pushes.iter().find(|(kind, _)| *kind == READY_KIND).unwrap();
        assert_eq!(ready.1["seen"], false);
        assert_eq!(ready.1["why"], "not_seen");
        assert_eq!(ready.1["hint"], "turn_more");
        assert!(ready.1["local"]["url"].as_str().is_some());
        assert_eq!(
            photos.choose(&json!({"capture_id": ID, "choice": "keep"}), WALK),
            Err(NOT_SEEN.to_owned())
        );
    }

    /// The token and its expiry: 200 to the capture's own token until its
    /// decide time, 401 to a wrong or missing one, 404 after it, for
    /// another capture or any other path; the probe 204 or 401.
    #[test]
    fn the_listener_answers_by_token_and_time() {
        let (photos, _) = photos();
        let mut beat = heartbeat();
        let start = photos.look(Some(&beat), WALK, |_| None);
        let probe = start[0].1["local"]["token"].as_str().unwrap().to_owned();
        beat.offered = Some(offered(ID, WALK + 10_000));
        let ready = photos.look(Some(&beat), WALK, |_| jpeg());
        let token = ready[0].1["local"]["token"].as_str().unwrap().to_owned();
        let path = format!("/face/{ID}.jpg");
        let state = photos.state();
        let at = |path: &str, token: Option<&str>, now: u64| {
            respond(&state, &request(path, token), now).status
        };
        assert_eq!(
            respond(&state, &request(&path, Some(&token)), WALK).body,
            jpeg().unwrap()
        );
        assert_eq!(at(&path, Some(&token), WALK + 9_999), 200);
        assert_eq!(at(&path, Some(&probe), WALK), 401);
        assert_eq!(at(&path, None, WALK), 401);
        assert_eq!(at(&path, Some(&token[1..]), WALK), 401);
        // Served past its decide time, until the capture ends.
        assert_eq!(at(&path, Some(&token), WALK + 10_000), 200);
        assert_eq!(at("/face/0000000000000001.jpg", Some(&token), WALK), 404);
        assert_eq!(at("/face/", Some(&token), WALK), 404);
        assert_eq!(at("/", Some(&token), WALK), 404);
        assert_eq!(at(PROBE_PATH, Some(&probe), WALK), 204);
        assert_eq!(at(PROBE_PATH, Some(&token), WALK), 401);
        assert_eq!(at(PROBE_PATH, None, WALK), 401);
        let post = format!("POST {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n");
        assert_eq!(respond(&state, post.as_bytes(), WALK).status, 404);
        let ok = respond(&state, &request(PROBE_PATH, Some(&probe)), WALK);
        assert!(ok.body.is_empty());
        assert!(String::from_utf8_lossy(&ok.bytes()).starts_with("HTTP/1.1 204 No Content\r\n"));
        drop(state);
        // At done the listener closes and nothing is served.
        beat.offered = None;
        beat.done = Some(BTreeMap::from([(Angle::Front, Outcome::Kept)]));
        photos.look(Some(&beat), WALK + 1, |_| None);
        let state = photos.state();
        assert_eq!(
            respond(&state, &request(PROBE_PATH, Some(&probe)), WALK + 1).status,
            404
        );
        assert_eq!(
            respond(&state, &request(&path, Some(&token)), WALK + 1).status,
            404
        );
    }

    #[test]
    fn the_phase_gone_closes_the_listener_and_a_new_walk_starts_again() {
        let (photos, fake) = photos();
        photos.look(Some(&heartbeat()), WALK, |_| None);
        assert!(photos.serving());
        assert!(photos.look(None, WALK + 1, |_| None).is_empty());
        assert!(!photos.serving());
        let mut next = heartbeat();
        next.walk_id = WALK + 5;
        assert_eq!(
            photos.look(Some(&next), WALK + 6, |_| None)[0].0,
            START_KIND
        );
        assert_eq!(*fake.0.lock().unwrap(), (2, 1));
    }

    /// What the app said goes to the voice's own socket as one line, and
    /// is told taken only on the voice's `ok`.
    #[test]
    fn the_app_said_goes_to_the_voices_socket_and_counts_only_when_taken() {
        use std::io::BufRead as _;
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("face.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for answer in [r#"{"ok":true}"#, r#"{"error":"authority"}"#] {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                writeln!(&stream, "{answer}").unwrap();
                lines.push(line);
            }
            lines
        });
        let said = FaceApp::Choose {
            capture_id: ID.into(),
            choice: Choice::Keep,
        };
        assert_eq!(tell_voice(&socket, &said), Ok(()));
        let reach = FaceApp::Reach {
            walk_id: WALK,
            reachable: true,
        };
        assert!(tell_voice(&socket, &reach).is_err());
        let lines = served.join().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&lines[0]).unwrap(),
            json!({"choose": {"capture_id": ID, "choice": "keep"}})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&lines[1]).unwrap(),
            json!({"reach": {"walk_id": WALK, "reachable": true}})
        );
        assert!(tell_voice(&dir.path().join("gone.sock"), &said).is_err());
        assert!(voice_socket().ends_with("face.sock"));
    }

    #[test]
    fn tokens_are_fresh_and_compared_whole() {
        let (a, b) = (token(), token());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(same_token(a.as_bytes(), &a));
        assert!(!same_token(b.as_bytes(), &a));
        assert!(!same_token(b"", ""));
    }

    #[test]
    fn only_a_wifi_default_route_gives_an_address() {
        let route = "Iface\tDestination\tGateway\n\
                     eth0\t00000000\t0101A8C0\n";
        assert_eq!(wifi_address(route), None);
        assert_eq!(wifi_address("Iface\tDestination\tGateway\n"), None);
    }

    /// lamp-0c89, 9 Dec: 172.168.20.191 is no private range, and is the
    /// Wi-Fi's own: usable. Loopback and link-local never are.
    #[test]
    fn any_wifi_address_but_loopback_and_link_local_is_used() {
        assert!(usable(Ipv4Addr::new(172, 168, 20, 191)));
        assert!(usable(Ipv4Addr::new(192, 168, 1, 23)));
        assert!(!usable(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!usable(Ipv4Addr::new(169, 254, 3, 4)));
        assert!(!usable(Ipv4Addr::new(0, 0, 0, 0)));
    }

    #[test]
    fn the_certificate_is_made_once_and_kept_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(CERT_FOLDER);
        let (cert, _, pin) = load_or_make(&folder).unwrap();
        assert_eq!(pin.len(), 64);
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&folder.join("key.der")), 0o600);
        let (again, _, kept) = load_or_make(&folder).unwrap();
        assert_eq!((again, kept), (cert, pin));
    }

    fn name_offered(id: &str, state: NameState, by: Option<&str>, at: u64) -> NameOffered {
        NameOffered {
            offer_id: id.into(),
            state,
            by: by.map(str::to_owned),
            at,
        }
    }

    fn name_request(method: &str, id: &str, token: Option<&str>, body: &str) -> Vec<u8> {
        let mut head = format!(
            "{method} {NAME_PATH}{id} HTTP/1.1\r\nHost: 192.168.1.23\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(token) = token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        head.push_str("\r\n");
        head.into_bytes()
    }

    /// A voice that offers "Lan" for `ID` and takes the first answer.
    fn voice(asked: &mut Vec<NameApp>) -> impl FnMut(&NameApp) -> Result<Value, String> + '_ {
        let mut answered = false;
        move |said| {
            asked.push(said.clone());
            Ok(match said {
                NameApp::NameGet { offer_id } if offer_id == ID && !answered => {
                    json!({"name": "Lan"})
                }
                NameApp::NameAnswer {
                    offer_id, answer, ..
                } if offer_id == ID && !answered => {
                    answered = true;
                    match answer {
                        NameAnswer::Wrong => json!({"state": "asking_again"}),
                        _ => json!({"state": "confirmed"}),
                    }
                }
                _ => json!({"error": "stale"}),
            })
        }
    }

    /// The offer's pushes are the contract's, field for field, with no
    /// name; with no face phase the listener opens for the name alone and
    /// closes once it settles.
    #[test]
    fn a_name_offer_is_pushed_ready_then_settled_and_carries_no_name() {
        let (photos, fake) = photos();
        let ready = photos.look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].0, "onboarding.name");
        let token = ready[0].1["token"].as_str().unwrap().to_owned();
        assert_eq!(token.len(), 32);
        assert_eq!(
            ready[0].1,
            json!({"state": "ready", "url": format!("https://192.168.1.23:8443/name/{ID}"),
                "token": token, "at": 7, "hold": true})
        );
        assert_eq!(fake.0.lock().unwrap().0, 1);
        assert!(photos.serving());
        // Told once.
        let offers = [
            name_offered(ID, NameState::Ready, None, 7),
            name_offered(ID, NameState::Confirmed, Some("app"), 9),
        ];
        let settled = photos.look_name(Some(WALK), &offers);
        assert_eq!(
            settled,
            [(
                NAME_KIND,
                json!({"state": "confirmed", "by": "app", "at": 9})
            )]
        );
        assert!(photos.look_name(Some(WALK), &offers).is_empty());
        assert!(!photos.serving());
        assert_eq!(fake.0.lock().unwrap().1, 1);
        let asking = photos.look_name(
            Some(WALK),
            &[name_offered(
                NEXT_ID,
                NameState::AskingAgain,
                Some("voice"),
                11,
            )],
        );
        assert_eq!(
            asking,
            [(
                NAME_KIND,
                json!({"state": "asking_again", "by": "voice", "at": 11})
            )]
        );
        for (_, data) in ready.iter().chain(&settled).chain(&asking) {
            assert!(!data.to_string().contains("Lan"));
        }
        // An offer already settled when first seen is not offered.
        let (photos, _) = self::photos();
        let pushes = photos.look_name(Some(WALK), &offers);
        assert_eq!(pushes.len(), 1);
        assert_eq!(pushes[0].1["state"], "confirmed");
    }

    const NEXT_ID: &str = "0123456789abcdef";

    /// `editing` and `editing_cancelled` hold the wait without claiming the
    /// offer: answered 200 with the voice's state and wait, and the
    /// owner's answer after them is still taken.
    #[test]
    fn editing_holds_the_offer_and_claims_nothing() {
        let (photos, _) = photos();
        let ready = photos.look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        let token = ready[0].1["token"].as_str().unwrap().to_owned();
        let mut asked = Vec::new();
        let mut ask = |said: &NameApp| -> Result<Value, String> {
            asked.push(said.clone());
            Ok(match said {
                NameApp::NameAnswer {
                    answer: NameAnswer::Editing,
                    ..
                } => {
                    json!({"state": "editing", "decide_in_ms": 60_000})
                }
                NameApp::NameAnswer {
                    answer: NameAnswer::EditingCancelled,
                    ..
                } => {
                    json!({"state": "ready", "decide_in_ms": 10_000})
                }
                _ => json!({"state": "confirmed"}),
            })
        };
        let shared = &photos.shared;
        let mut at = |body: &str| {
            respond_name(
                shared,
                &name_request("POST", ID, Some(&token), body),
                body.as_bytes(),
                &mut ask,
            )
        };
        let editing = at(r#"{"answer":"editing"}"#);
        assert_eq!(editing.status, 200);
        assert_eq!(editing.body, br#"{"decide_in_ms":60000,"state":"editing"}"#);
        let left = at(r#"{"answer":"editing_cancelled"}"#);
        assert_eq!(left.body, br#"{"decide_in_ms":10000,"state":"ready"}"#);
        at(r#"{"answer":"editing"}"#);
        let typed = at(r#"{"answer":"typed","name":"Lan"}"#);
        assert_eq!(typed.body, br#"{"state":"confirmed"}"#);
        assert_eq!(at(r#"{"answer":"editing"}"#).status, 409);
        assert_eq!(asked.len(), 4);
    }

    /// The name fetched and answered over the local link by the offer's
    /// token alone: 200 to its own token, 401 to another, 404 to an id
    /// never offered, 409 once answered, settled or voided, 400 to a bad
    /// body; the voice is asked only past those checks.
    #[test]
    fn the_name_is_fetched_and_answered_by_token_once() {
        let (photos, _) = photos();
        let ready = photos.look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        let token = ready[0].1["token"].as_str().unwrap().to_owned();
        let mut asked = Vec::new();
        let mut ask = voice(&mut asked);
        let shared = &photos.shared;
        let at = |method: &str,
                  id: &str,
                  token: Option<&str>,
                  body: &str,
                  ask: &mut dyn FnMut(&NameApp) -> Result<Value, String>| {
            respond_name(
                shared,
                &name_request(method, id, token, body),
                body.as_bytes(),
                ask,
            )
        };
        let got = at("GET", ID, Some(&token), "", &mut ask);
        assert_eq!((got.status, got.json), (200, true));
        assert_eq!(got.body, br#"{"name":"Lan"}"#);
        assert!(
            String::from_utf8_lossy(&got.bytes()).contains("Content-Type: application/json\r\n")
        );
        assert_eq!(at("GET", ID, Some(&token[1..]), "", &mut ask).status, 401);
        assert_eq!(at("GET", ID, None, "", &mut ask).status, 401);
        assert_eq!(at("GET", NEXT_ID, Some(&token), "", &mut ask).status, 404);
        assert_eq!(at("GET", "../etc", Some(&token), "", &mut ask).status, 404);
        assert_eq!(at("POST", ID, Some(&token), "{}", &mut ask).status, 400);
        assert_eq!(
            at("POST", ID, Some(&token), r#"{"answer":"maybe"}"#, &mut ask).status,
            400
        );
        assert_eq!(
            at(
                "POST",
                ID,
                Some(&token),
                r#"{"answer":"typed","name":"  "}"#,
                &mut ask
            )
            .status,
            400
        );
        assert_eq!(
            at(
                "POST",
                ID,
                Some(&token),
                &format!(r#"{{"answer":"typed","name":"{}"}}"#, "a".repeat(65)),
                &mut ask
            )
            .status,
            400
        );
        assert_eq!(at("DELETE", ID, Some(&token), "", &mut ask).status, 404);
        let typed = at(
            "POST",
            ID,
            Some(&token),
            r#"{"answer":"typed","name":" Lan Anh "}"#,
            &mut ask,
        );
        assert_eq!(typed.status, 200);
        assert_eq!(typed.body, br#"{"state":"confirmed"}"#);
        // Answered: refused before the voice is asked again.
        assert_eq!(
            at("POST", ID, Some(&token), r#"{"answer":"wrong"}"#, &mut ask).status,
            409
        );
        assert_eq!(at("GET", ID, Some(&token), "", &mut ask).status, 409);
        drop(ask);
        assert_eq!(asked.len(), 2);
        assert_eq!(
            asked[1],
            NameApp::NameAnswer {
                offer_id: ID.into(),
                answer: NameAnswer::Typed,
                name: Some("Lan Anh".into()),
            }
        );
        // Settled: the token is let go; still 409, never 404.
        photos.look_name(
            Some(WALK),
            &[
                name_offered(ID, NameState::Ready, None, 7),
                name_offered(ID, NameState::Confirmed, Some("app"), 9),
            ],
        );
        let mut none = |_: &NameApp| -> Result<Value, String> { panic!("the voice is not asked") };
        assert_eq!(
            at(
                "POST",
                ID,
                Some(&token),
                r#"{"answer":"correct"}"#,
                &mut none
            )
            .status,
            409
        );
    }

    /// A stale offer: the voice settled or voided it first (a spoken yes,
    /// the wait), so the app's answer is refused with 409 and nothing
    /// changes; one gone from the heartbeat (the walk stopped) is let go.
    #[test]
    fn a_stale_or_voided_offer_is_refused() {
        let (photos, _) = photos();
        let ready = photos.look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        let token = ready[0].1["token"].as_str().unwrap().to_owned();
        let mut stale = |_: &NameApp| -> Result<Value, String> { Ok(json!({"error": "stale"})) };
        let post = name_request("POST", ID, Some(&token), r#"{"answer":"correct"}"#);
        let body = br#"{"answer":"correct"}"#;
        assert_eq!(
            respond_name(&photos.shared, &post, body, &mut stale).status,
            409
        );
        // A voice not there: 503, the answer may come again.
        let mut away = |_: &NameApp| -> Result<Value, String> { Err("away".into()) };
        let fresh = self::photos();
        let ready = fresh
            .0
            .look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        let token = ready[0].1["token"].as_str().unwrap().to_owned();
        let post = name_request("POST", ID, Some(&token), r#"{"answer":"correct"}"#);
        assert_eq!(
            respond_name(&fresh.0.shared, &post, body, &mut away).status,
            503
        );
        let mut taken =
            |_: &NameApp| -> Result<Value, String> { Ok(json!({"state": "confirmed"})) };
        assert_eq!(
            respond_name(&fresh.0.shared, &post, body, &mut taken).status,
            200
        );
        // Voided: gone from the heartbeat; the listener opened for it closes.
        assert!(fresh.0.serving());
        assert!(fresh.0.look_name(Some(WALK), &[]).is_empty());
        assert!(!fresh.0.serving());
        let get = name_request("GET", ID, Some(&token), "");
        assert_eq!(
            respond_name(&fresh.0.shared, &get, b"", &mut taken).status,
            409
        );
    }

    /// The face phase's end keeps the listener open while a name is
    /// offered; the name's settle then closes it.
    #[test]
    fn a_name_offered_keeps_the_listener_through_the_faces_end() {
        let (photos, fake) = photos();
        let mut beat = heartbeat();
        photos.look(Some(&beat), WALK, |_| None);
        photos.look_name(Some(WALK), &[name_offered(ID, NameState::Ready, None, 7)]);
        assert_eq!(fake.0.lock().unwrap().0, 1);
        beat.done = Some(BTreeMap::from([(Angle::Front, Outcome::Kept)]));
        photos.look(Some(&beat), WALK + 1, |_| None);
        assert!(photos.serving());
        assert_eq!(fake.0.lock().unwrap().1, 0);
        photos.look_name(
            Some(WALK),
            &[
                name_offered(ID, NameState::Ready, None, 7),
                name_offered(ID, NameState::AskingAgain, Some("app"), 9),
            ],
        );
        assert!(!photos.serving());
        assert_eq!(fake.0.lock().unwrap().1, 1);
    }
}
