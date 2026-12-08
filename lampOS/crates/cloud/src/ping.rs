//! The backend's HTTP ping, every 15 s beside MQTT, as V1's
//! `beclient`/`status_reporter` (Nine's contract on #1396, §4): `POST
//! {base}/ping` with the voice's key as the bearer. Its reply may hand out
//! or rotate the broker's login.
use crate::account::{Account, PingMqtt};
use crate::wire::Identity;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// V1's `StatusReportInterval`.
pub const EVERY: Duration = Duration::from_secs(15);

/// Where the ping goes: the backend's base with a trailing `/v1` cut off
/// (the ping lives one level above the OpenAI-compatible base), and
/// `?mqtt=true` while no broker is kept, so the reply carries one. `None`
/// without a base.
pub fn url(account: &Account) -> Option<String> {
    let base = account.llm_base_url.trim().trim_end_matches('/');
    let base = base.strip_suffix("/v1").unwrap_or(base);
    if base.is_empty() {
        return None;
    }
    let mut url = format!("{base}/ping");
    if account.mqtt_endpoint.trim().is_empty() {
        url.push_str("?mqtt=true");
    }
    Some(url)
}

/// V1's `PingPayload`, with the fields V2 has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Payload {
    pub status: &'static str,
    pub setup_completed: bool,
    pub mac: String,
    pub version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub local_ip: String,
    pub device: String,
    pub device_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timezone: String,
    /// V1 always sends these two.
    pub wakeword_enabled: bool,
    pub voice_input_mode: &'static str,
    /// `true` when lamp-cloud runs with `LAMP_CLOUD_TLS=on`, so the backend
    /// can hand this lamp its TLS broker (#6031); left out otherwise, so a
    /// lamp without the switch sends what it sent before.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mqtt_tls: bool,
    /// OpenClaw's and Hermes's install states, from lamp-update's fresh
    /// `update/status` (#8881, #9210), and the default's gateway: only with
    /// `LAMP_BEAT_ENGINES=on`, else left out, so the body is what it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engines: Option<Engines>,
    /// Harness's version and whether it is installed, as `engines` (#8881).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<Part>,
}

/// The heartbeat's switch (#8881), in lamp-cloud's unit: `on` exactly.
pub const ENGINES_ENVIRONMENT: &str = "LAMP_BEAT_ENGINES";

/// Whether this lamp-cloud runs with `LAMP_BEAT_ENGINES=on` (#8881).
pub fn engines_on() -> bool {
    engines_from(std::env::var(ENGINES_ENVIRONMENT).ok().as_deref())
}

/// [`engines_on`] for a given value: `on` exactly.
pub fn engines_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// One part of the lamp in the heartbeat (#8881): its version, left out
/// unless known, and whether it is installed. Never a path or any other
/// field lamp-update says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub installed: bool,
}

/// One agent in the heartbeat (#9210): its whole install state as
/// `update.status` gives it (`state`, `version`, `reason`, `at_unix_ms`,
/// `lamp_msgs::EngineInstall`), and `installed` beside it, kept for the
/// readers of #8881's boolean. Never a path or any other field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Agent {
    pub installed: bool,
    #[serde(flatten)]
    pub install: lamp_msgs::EngineInstall,
}

/// The heartbeat's `engines` (#8881): OpenClaw and Hermes only, each left
/// out unless lamp-update says it; the default's gateway as
/// `update.status` gives it (#9210, `crate::engine_default::gateway_of`:
/// `gateway`, `gateway_reason`, `gateway_at_unix_ms`), left out when
/// lamp-tasks can't be reached; and `stale: true` while lamp-update's
/// status is stale or gone, the agents then the last fresh ones sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Engines {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub openclaw: Option<Agent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hermes: Option<Agent>,
    #[serde(flatten)]
    pub gateway: serde_json::Map<String, serde_json::Value>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
}

impl Payload {
    pub fn of(identity: &Identity) -> Self {
        Self {
            status: "working",
            setup_completed: true,
            mac: identity.mac.clone(),
            version: identity.version.clone(),
            local_ip: identity.local_ip.clone(),
            device: identity.device.clone(),
            device_id: identity.id.clone(),
            timezone: identity.timezone.clone(),
            wakeword_enabled: false,
            voice_input_mode: "automatic",
            mqtt_tls: false,
            engines: None,
            harness: None,
        }
    }

    /// The payload saying whether the broker is reached over TLS
    /// ([`crate::online::tls_on`], #6031).
    pub fn with_tls(mut self, tls: bool) -> Self {
        self.mqtt_tls = tls;
        self
    }

    /// The body's `engines` and `harness` alone, as JSON, each left out as
    /// in the body (#8881): what the journal says of the heartbeat, never
    /// the identity or anything else the body carries.
    pub fn engines_part(&self) -> String {
        #[derive(Serialize)]
        struct Parts<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            engines: Option<&'a Engines>,
            #[serde(skip_serializing_if = "Option::is_none")]
            harness: Option<&'a Part>,
        }
        serde_json::to_string(&Parts {
            engines: self.engines.as_ref(),
            harness: self.harness.as_ref(),
        })
        .unwrap_or_default()
    }

    /// The payload with OpenClaw's and Hermes's install states and
    /// Harness's version (#8881, #9210), with the switch `on` and `kept`,
    /// lamp-update's kept `update/status`, fresh and readable as
    /// [`crate::update_events::read`] has it; the agents said are kept in
    /// `last`. With no such status, the agents are `last`'s with `stale`
    /// (never left out once said: an app reading none as "not installed"
    /// would flip at each lamp-update restart or round), and Harness is
    /// left out. Off, the payload is left as it was.
    pub fn with_engines(
        mut self,
        on: bool,
        kept: Option<lamp_bus::Message>,
        last: &mut Option<Engines>,
    ) -> Self {
        if !on {
            return self;
        }
        let Some(status) = crate::update_events::read(kept) else {
            self.engines = last.clone().map(|engines| Engines {
                stale: true,
                ..engines
            });
            return self;
        };
        let engine = |name: &str| {
            let said = status.engines.as_ref()?.get(name)?;
            said.check().then(|| Agent {
                installed: said.state == "installed",
                install: said.clone(),
            })
        };
        let engines = Engines {
            openclaw: engine("openclaw"),
            hermes: engine("hermes"),
            ..Engines::default()
        };
        self.engines = (engines != Engines::default()).then_some(engines);
        last.clone_from(&self.engines);
        self.harness = status
            .harness
            .filter(lamp_msgs::HarnessInstall::check)
            .map(|harness| Part {
                installed: harness.install == "installed",
                version: harness.version,
            });
        self
    }

    /// The payload with the default's gateway in its `engines` (#9210,
    /// [`Engines::gateway`]), when it has `engines`.
    pub fn with_gateway(mut self, gateway: serde_json::Map<String, serde_json::Value>) -> Self {
        if let Some(engines) = self.engines.as_mut() {
            engines.gateway = gateway;
        }
        self
    }
}

/// V1's `PingResponse`. A reply that does not read as one is no reply, as
/// V1 takes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Reply {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub mqtt: Option<PingMqtt>,
    /// Where the backend places the lamp: `""` or `"CN"` (#6414). Anything
    /// that is not a short code of letters reads as `""`, so a strange value
    /// never loses the rest of the reply.
    #[serde(default, deserialize_with = "region_code")]
    pub region: String,
    /// Where the broker takes MQTT over WSS (#6256, B11), for when its TCP
    /// port keeps failing (`crate::wss`). Anything not a string reads as
    /// `""`. Kept in memory only: the first ping goes out at start, before
    /// TCP has failed [`crate::wss::FAILURES`] times.
    #[serde(default, deserialize_with = "text")]
    pub mqtt_ws_url: String,
    /// The burst period the cloud asks of lamp-seen (#7401), kept whole as
    /// [`SEEN_CLIP_FILE`] for lamp-seen to read, as `region` is. Anything not
    /// whole seconds of exactly `every_s` and `until_unix_s` reads as none,
    /// so a strange value never loses the rest of the reply. lamp-seen holds
    /// it to its own range and the switch (`lamp_seen::clip`).
    #[serde(default, deserialize_with = "seen_clip")]
    pub seen_clip: Option<SeenClip>,
}

/// The ping reply's `seen_clip`: `{"every_s": N, "until_unix_s": T}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeenClip {
    pub every_s: u64,
    pub until_unix_s: u64,
}

/// Where `seen_clip` is kept: lamp-cloud's state folder's `seen-clip.json`,
/// `/var/lib/lampos-cloud/seen-clip.json` on the product.
pub const SEEN_CLIP_FILE: &str = "seen-clip.json";

fn seen_clip<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<SeenClip>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(value
        .is_object()
        .then(|| serde_json::from_value(value).ok())
        .flatten())
}

fn text<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(from)? {
        serde_json::Value::String(text) => text.trim().to_owned(),
        _ => String::new(),
    })
}

fn region_code<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(from)? {
        serde_json::Value::String(code)
            if code.len() <= 8 && code.chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            code.to_ascii_uppercase()
        }
        _ => String::new(),
    })
}

/// The region a ping's reply last said, kept in `region` in lamp-cloud's
/// state folder for the voice to read (#6414): 0644, written whole (a new
/// file renamed over it), and only when it changes. Kept across boots, so
/// a start compares with what the last run wrote.
pub struct Region {
    path: PathBuf,
    kept: String,
}

impl Region {
    pub fn at(path: PathBuf) -> Self {
        let kept = std::fs::read_to_string(&path)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        Self { path, kept }
    }

    /// Takes a reply's region: `None` when it is the one kept, else what
    /// writing it came to. A failed write is not tried again until the
    /// region changes once more, so the journal says it once.
    pub fn take(&mut self, region: &str) -> Option<std::io::Result<()>> {
        if region == self.kept {
            return None;
        }
        self.kept = region.to_owned();
        Some(write_region(&self.path, region))
    }
}

/// The `seen_clip` a ping's reply last said, kept whole in
/// [`SEEN_CLIP_FILE`] (0644, a new file renamed over it, only on a change)
/// and removed when a reply leaves it out, so lamp-seen goes back to a
/// minute. Kept across boots, as [`Region`]. The journal says only a new
/// `every_s` or its end (`main.rs`), not each new `until_unix_s`.
pub struct SeenClipKept {
    path: PathBuf,
    kept: Option<SeenClip>,
}

impl SeenClipKept {
    pub fn at(path: PathBuf) -> Self {
        let kept = std::fs::read(&path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok());
        Self { path, kept }
    }

    /// The `seen_clip` kept now.
    pub fn kept(&self) -> Option<SeenClip> {
        self.kept
    }

    /// Takes a reply's `seen_clip`: `None` when it is the one kept, else
    /// what writing or removing it came to. The cloud moves `until_unix_s`
    /// on, so a clip in force is written again on most pings while the
    /// cloud sends it.
    pub fn take(&mut self, clip: Option<SeenClip>) -> Option<std::io::Result<()>> {
        if clip == self.kept && (clip.is_some() || !self.path.exists()) {
            return None;
        }
        self.kept = clip;
        Some(match clip {
            Some(clip) => write_whole(&self.path, &format!("{}\n", json_of(&clip))),
            None => match std::fs::remove_file(&self.path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                done => done,
            },
        })
    }
}

fn json_of(clip: &SeenClip) -> String {
    serde_json::to_string(clip).unwrap_or_default()
}

fn write_region(path: &Path, region: &str) -> std::io::Result<()> {
    write_whole(path, &format!("{region}\n"))
}

fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let beside = path.with_extension("new");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&beside)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&beside, path)
}

pub fn reply(body: &[u8]) -> Option<Reply> {
    serde_json::from_slice(body).ok()
}

/// The account after a reply: a new broker or device id taken, `None` when
/// nothing changed.
pub fn after(account: &Account, reply: &Reply) -> Option<Account> {
    let mut next = reply
        .mqtt
        .as_ref()
        .and_then(|mqtt| account.rotated(mqtt))
        .unwrap_or_else(|| account.clone());
    if !reply.device_id.trim().is_empty() {
        next.device_id = reply.device_id.trim().to_owned();
    }
    (next != *account).then_some(next)
}

/// A wait that doubles from 1 s to 60 s, and starts again from 1 s once a
/// connection holds.
#[derive(Clone, Debug)]
pub struct Backoff {
    next: Duration,
}

pub const FIRST: Duration = Duration::from_secs(1);
pub const MOST: Duration = Duration::from_secs(60);

impl Default for Backoff {
    fn default() -> Self {
        Self { next: FIRST }
    }
}

impl Backoff {
    /// How long to wait before the next try.
    pub fn wait(&mut self) -> Duration {
        let wait = self.next;
        self.next = (self.next * 2).min(MOST);
        wait
    }
    pub fn reset(&mut self) {
        self.next = FIRST;
    }
}

/// lamp-update's `update/status` as it says it with its engines and
/// Harness switches on, kept on a bus in a temporary folder: OpenClaw
/// and Hermes installed, a third engine, and Harness installed.
#[cfg(test)]
pub(crate) fn said_status(
    with_parts: bool,
) -> (tempfile::TempDir, lamp_bus::Bus, lamp_bus::Message) {
    use lamp_msgs::{EngineInstall, HarnessInstall, UpdateStatus};
    let root = tempfile::tempdir().unwrap();
    let bus = lamp_bus::Bus::new(root.path()).unwrap();
    let mut says = bus
        .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
        .unwrap();
    let installed = |version: &str| EngineInstall {
        state: "installed".into(),
        version: Some(version.into()),
        reason: None,
        at_unix_ms: Some(5),
    };
    let status = UpdateStatus {
        running: None,
        now: "idle".into(),
        last: None,
        harness: with_parts.then(|| HarnessInstall {
            version: Some("1.4.0".into()),
            pinned: Some(true),
            ..HarnessInstall::new("installed", None, 5)
        }),
        round: None,
        refused: None,
        engines: with_parts.then(|| {
            std::collections::BTreeMap::from([
                ("openclaw".into(), installed("2026.11.2")),
                ("hermes".into(), installed("0.9.1")),
                ("codex".into(), installed("1.0")),
            ])
        }),
    };
    says.publish_json(0, &status).unwrap();
    let kept = bus.latest(UpdateStatus::TOPIC).unwrap().unwrap();
    assert!(!kept.expired);
    (root, bus, kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn account(base: &str, endpoint: &str) -> Account {
        Account {
            device_id: "d-42".into(),
            mqtt_endpoint: endpoint.into(),
            mqtt_port: 1883,
            mqtt_username: "lamp".into(),
            mqtt_password: "pw".into(),
            fa_channel: "fa/d-42".into(),
            fd_channel: "fd/d-42".into(),
            llm_base_url: base.into(),
        }
    }

    #[test]
    fn the_ping_goes_above_the_v1_base_and_asks_for_a_broker_while_none_is_kept() {
        assert_eq!(
            url(&account("https://api.test/v1", "broker.test")).as_deref(),
            Some("https://api.test/ping")
        );
        assert_eq!(
            url(&account("https://api.test/v1/", "")).as_deref(),
            Some("https://api.test/ping?mqtt=true")
        );
        assert_eq!(
            url(&account("https://api.test", "b")).as_deref(),
            Some("https://api.test/ping")
        );
        assert_eq!(url(&account(" ", "b")), None);
    }

    #[test]
    fn the_payload_is_v1s_and_a_reply_may_move_the_broker_or_the_id() {
        let identity = Identity {
            device: "lamp".into(),
            version: "0.1.0+abc".into(),
            id: "d-42".into(),
            mac: "lamp-7f72".into(),
            timezone: String::new(),
            local_ip: "192.168.1.42".into(),
        };
        assert_eq!(
            serde_json::to_value(Payload::of(&identity)).unwrap(),
            json!({"status":"working","setup_completed":true,"mac":"lamp-7f72",
                "version":"0.1.0+abc","local_ip":"192.168.1.42","device":"lamp",
                "device_id":"d-42","wakeword_enabled":false,"voice_input_mode":"automatic"})
        );
        let kept = account("https://api.test/v1", "broker.test");
        let plain = reply(br#"{"status":"ok"}"#).unwrap();
        assert_eq!(after(&kept, &plain), None);
        let moved = reply(
            br#"{"status":"ok","mqtt":{"mqtt_server":"b2.test","mqtt_port":"1884","mqtt_usr":"u2","mqtt_pwd":"p2"}}"#,
        )
        .unwrap();
        let next = after(&kept, &moved).unwrap();
        assert_eq!(
            (next.mqtt_endpoint.as_str(), next.mqtt_port),
            ("b2.test", 1884)
        );
        let renamed = reply(br#"{"device_id":"d-43"}"#).unwrap();
        assert_eq!(after(&kept, &renamed).unwrap().device_id, "d-43");
        // Not a reply: nothing, as V1.
        assert_eq!(reply(b"<html>"), None);
    }

    /// #6031: with `LAMP_CLOUD_TLS=on` the ping says `"mqtt_tls": true`;
    /// off, unset or any other value, the key is not there at all, so the
    /// body is byte for byte what it was.
    #[test]
    fn the_ping_says_mqtt_tls_only_with_its_switch_on() {
        let identity = Identity {
            device: "lamp".into(),
            version: "0.1.0+abc".into(),
            id: "d-42".into(),
            mac: "lamp-7f72".into(),
            timezone: String::new(),
            local_ip: String::new(),
        };
        let before = serde_json::to_vec(&Payload::of(&identity)).unwrap();
        for value in [None, Some("off"), Some("ON"), Some("1"), Some("on ")] {
            let body = Payload::of(&identity).with_tls(crate::online::tls_from(value));
            let bytes = serde_json::to_vec(&body).unwrap();
            assert_eq!(bytes, before, "{value:?}");
            assert!(
                serde_json::to_value(&body)
                    .unwrap()
                    .get("mqtt_tls")
                    .is_none()
            );
        }
        let on = Payload::of(&identity).with_tls(crate::online::tls_from(Some("on")));
        let value = serde_json::to_value(&on).unwrap();
        assert_eq!(value["mqtt_tls"], json!(true));
        let mut without = value.as_object().unwrap().clone();
        without.remove("mqtt_tls");
        assert_eq!(
            serde_json::Value::Object(without),
            serde_json::to_value(Payload::of(&identity)).unwrap(),
            "nothing else changes"
        );
    }

    fn beat_identity() -> Identity {
        Identity {
            device: "lamp".into(),
            version: "0.1.0+abc".into(),
            id: "d-42".into(),
            mac: "lamp-7f72".into(),
            timezone: String::new(),
            local_ip: "192.168.1.42".into(),
        }
    }

    /// #8881 (a): with `LAMP_BEAT_ENGINES` off, unset or any value but `on`,
    /// or with no status, the body is byte for byte what `Payload::of` sends.
    #[test]
    fn the_beat_is_byte_identical_with_its_switch_off_or_no_status() {
        let identity = beat_identity();
        let before = serde_json::to_vec(&Payload::of(&identity)).unwrap();
        let (_root, _bus, kept) = said_status(true);
        for value in [None, Some("off"), Some("ON"), Some("1"), Some("on ")] {
            let body = Payload::of(&identity).with_engines(
                engines_from(value),
                Some(kept.clone()),
                &mut None,
            );
            assert_eq!(serde_json::to_vec(&body).unwrap(), before, "{value:?}");
        }
        let none = Payload::of(&identity).with_engines(engines_from(Some("on")), None, &mut None);
        assert_eq!(serde_json::to_vec(&none).unwrap(), before, "no status");
    }

    /// #8881 (b): with the switch on and a fresh status, the body says
    /// OpenClaw's, Hermes's and Harness's versions and that each is
    /// installed, and nothing else of the status: no third engine, no
    /// state, message or pin.
    #[test]
    fn the_beat_says_the_three_versions_with_a_status() {
        let identity = beat_identity();
        let (_root, _bus, kept) = said_status(true);
        let body =
            Payload::of(&identity).with_engines(engines_from(Some("on")), Some(kept), &mut None);
        let value = serde_json::to_value(&body).unwrap();
        assert_eq!(
            value["engines"],
            json!({"openclaw": {"version": "2026.11.2", "installed": true, "state": "installed", "at_unix_ms": 5},
                "hermes": {"version": "0.9.1", "installed": true, "state": "installed", "at_unix_ms": 5}}),
            "{value}"
        );
        assert_eq!(
            value["harness"],
            json!({"version": "1.4.0", "installed": true}),
            "{value}"
        );
        let mut without = value.as_object().unwrap().clone();
        without.remove("engines");
        without.remove("harness");
        assert_eq!(
            serde_json::Value::Object(without),
            serde_json::to_value(Payload::of(&identity)).unwrap(),
            "nothing else changes"
        );
    }

    /// #8881: each engine is dropped on its own. Hermes with a version
    /// lamp-update could not have said, or missing, leaves OpenClaw and
    /// Harness in the body.
    #[test]
    fn one_engine_dropped_leaves_the_other_and_harness() {
        use lamp_msgs::UpdateStatus;
        let identity = beat_identity();
        let (_root, bus, kept) = said_status(true);
        let mut says = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        let said: UpdateStatus = kept.parse().unwrap();
        let strange = {
            let mut status = said.clone();
            let engines = status.engines.as_mut().unwrap();
            engines.get_mut("hermes").unwrap().version = Some("0.9/x".into());
            status
        };
        let missing = {
            let mut status = said;
            status.engines.as_mut().unwrap().remove("hermes");
            status
        };
        for status in [strange, missing] {
            says.publish_json(0, &status).unwrap();
            let kept = bus.latest(UpdateStatus::TOPIC).unwrap().unwrap();
            let body = Payload::of(&identity).with_engines(true, Some(kept), &mut None);
            let value = serde_json::to_value(&body).unwrap();
            assert_eq!(
                value["engines"],
                json!({"openclaw": {"version": "2026.11.2", "installed": true, "state": "installed", "at_unix_ms": 5}}),
                "{value}"
            );
            assert_eq!(
                value["harness"],
                json!({"version": "1.4.0", "installed": true}),
                "{value}"
            );
        }
    }

    /// #8881: the body with the switch off, or on with no status, pinned as
    /// the bytes the wire carried before the switch, so any field added to
    /// it fails here and not only against the new code's own `Payload::of`.
    #[test]
    fn the_off_body_is_the_wire_s_bytes_from_before() {
        const BEFORE: &str = r#"{"status":"working","setup_completed":true,"mac":"lamp-7f72","version":"0.1.0+abc","local_ip":"192.168.1.42","device":"lamp","device_id":"d-42","wakeword_enabled":false,"voice_input_mode":"automatic"}"#;
        let identity = beat_identity();
        let (_root, _bus, kept) = said_status(true);
        let off = Payload::of(&identity).with_engines(engines_from(None), Some(kept), &mut None);
        assert_eq!(serde_json::to_string(&off).unwrap(), BEFORE);
        let none = Payload::of(&identity).with_engines(engines_from(Some("on")), None, &mut None);
        assert_eq!(serde_json::to_string(&none).unwrap(), BEFORE);
        let plain = Payload::of(&identity).with_tls(false);
        assert_eq!(serde_json::to_string(&plain).unwrap(), BEFORE);
    }

    /// #8881 (c): a stale status, or one that says no engines and no
    /// Harness, sends no engine or harness field rather than an old one.
    #[test]
    fn a_stale_or_missing_status_sends_no_engine_or_harness() {
        let identity = beat_identity();
        let before = serde_json::to_vec(&Payload::of(&identity)).unwrap();
        let (_root, _bus, mut stale) = said_status(true);
        stale.expired = true;
        let body = Payload::of(&identity).with_engines(true, Some(stale), &mut None);
        assert_eq!(serde_json::to_vec(&body).unwrap(), before, "stale");
        let (_root, _bus, bare) = said_status(false);
        let body = Payload::of(&identity).with_engines(true, Some(bare), &mut None);
        assert_eq!(serde_json::to_vec(&body).unwrap(), before, "no parts said");
        let body = Payload::of(&identity).with_engines(true, None, &mut None);
        assert_eq!(serde_json::to_vec(&body).unwrap(), before, "missing");
    }

    /// #9210: each agent carries its whole install state beside the old
    /// boolean: `installing`, and `failed` with its reason, not only
    /// `installed: false`.
    #[test]
    fn the_beat_says_each_agents_whole_install_state() {
        use lamp_msgs::{EngineInstall, UpdateStatus};
        let identity = beat_identity();
        let (_root, bus, kept) = said_status(true);
        let mut says = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        let mut status: UpdateStatus = kept.parse().unwrap();
        let engines = status.engines.as_mut().unwrap();
        engines.insert(
            "openclaw".into(),
            EngineInstall {
                state: "installing".into(),
                version: None,
                reason: None,
                at_unix_ms: Some(7),
            },
        );
        engines.insert(
            "hermes".into(),
            EngineInstall {
                state: "failed".into(),
                version: None,
                reason: Some("no_space".into()),
                at_unix_ms: Some(8),
            },
        );
        says.publish_json(0, &status).unwrap();
        let kept = bus.latest(UpdateStatus::TOPIC).unwrap().unwrap();
        let body = Payload::of(&identity).with_engines(true, Some(kept), &mut None);
        assert_eq!(
            serde_json::to_value(&body).unwrap()["engines"],
            json!({"openclaw": {"installed": false, "state": "installing", "at_unix_ms": 7},
                "hermes": {"installed": false, "state": "failed", "reason": "no_space", "at_unix_ms": 8}})
        );
    }

    /// #9210: once said, `engines` is never left out: with lamp-update's
    /// status stale or gone, the last agents said go with `stale: true`
    /// (Harness is still left out); a fresh status after says its own,
    /// with no `stale`. With none said yet, nothing is (the stale test
    /// above).
    #[test]
    fn a_stale_status_sends_the_last_agents_said_marked_stale() {
        let identity = beat_identity();
        let (_root, _bus, fresh) = said_status(true);
        let mut last = None;
        let first = Payload::of(&identity).with_engines(true, Some(fresh.clone()), &mut last);
        let first = serde_json::to_value(&first).unwrap();
        let mut stale = fresh.clone();
        stale.expired = true;
        for (what, kept) in [("stale", Some(stale)), ("gone", None)] {
            let body = Payload::of(&identity).with_engines(true, kept, &mut last);
            let value = serde_json::to_value(&body).unwrap();
            let mut expected = first["engines"].clone();
            expected["stale"] = true.into();
            assert_eq!(value["engines"], expected, "{what}");
            assert!(value.get("harness").is_none(), "{value}");
        }
        let again = Payload::of(&identity).with_engines(true, Some(fresh), &mut last);
        assert_eq!(serde_json::to_value(&again).unwrap(), first);
    }

    /// #9210: the default's gateway joins the heartbeat's `engines` as
    /// `update.status` says it; with no `engines`, nothing is added.
    #[test]
    fn the_gateway_joins_the_beats_engines_only() {
        let identity = beat_identity();
        let (_root, _bus, kept) = said_status(true);
        let gateway = crate::engine_default::gateway_of(
            &json!({"default": "hermes", "gateway": "switching", "gateway_at_unix_ms": 9}),
            &json!({"hermes": {"state": "installed"}}),
            &|_: &str| false,
        );
        let body = Payload::of(&identity)
            .with_engines(true, Some(kept), &mut None)
            .with_gateway(gateway.clone());
        let value = serde_json::to_value(&body).unwrap();
        assert_eq!(value["engines"]["gateway"], "switching");
        assert_eq!(value["engines"]["gateway_at_unix_ms"], 9);
        let bare = Payload::of(&identity).with_gateway(gateway);
        assert_eq!(bare, Payload::of(&identity));
    }

    /// #6414: a reply's region, missing or strange, never loses the reply.
    #[test]
    fn a_reply_reads_with_its_region_without_one_or_with_a_strange_one() {
        let with = reply(br#"{"status":"ok","region":"CN"}"#).unwrap();
        assert_eq!(with.region, "CN");
        assert_eq!(reply(br#"{"status":"ok"}"#).unwrap().region, "");
        for strange in ["5", "null", r#"["CN"]"#, r#""C N""#, r#""../x""#] {
            let body = format!(r#"{{"status":"ok","device_id":"d-43","region":{strange}}}"#);
            let read = reply(body.as_bytes()).unwrap();
            assert_eq!(
                (read.region.as_str(), read.device_id.as_str()),
                ("", "d-43")
            );
        }
    }

    /// #6256 F9: the WSS address, missing or strange, never loses the reply.
    #[test]
    fn a_reply_reads_with_its_wss_address_without_one_or_with_a_strange_one() {
        let with = reply(br#"{"status":"ok","mqtt_ws_url":"wss://b.test/mqtt"}"#).unwrap();
        assert_eq!(with.mqtt_ws_url, "wss://b.test/mqtt");
        assert_eq!(reply(br#"{"status":"ok"}"#).unwrap().mqtt_ws_url, "");
        for strange in ["null", "443", "[\"wss://x\"]", "{}"] {
            let body = format!(r#"{{"status":"ok","device_id":"d-9","mqtt_ws_url":{strange}}}"#);
            let read = reply(body.as_bytes()).unwrap();
            assert_eq!(
                (read.mqtt_ws_url.as_str(), read.device_id.as_str()),
                ("", "d-9")
            );
        }
    }

    #[test]
    fn the_region_is_written_only_when_it_changes_and_read_back_at_start() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("lamp-cloud-region-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("region");
        let mut region = Region::at(path.clone());
        assert!(region.take("").is_none(), "nothing kept is no region");
        assert!(!path.exists());
        assert!(region.take("CN").unwrap().is_ok());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "CN\n");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o044, 0o044, "readable by others: {mode:o}");
        assert!(region.take("CN").is_none(), "unchanged: not written");
        // A new start reads what was kept.
        let mut again = Region::at(path.clone());
        assert!(again.take("CN").is_none());
        assert!(again.take("").unwrap().is_ok());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #7401: a reply's `seen_clip`, missing or strange, never loses the
    /// reply.
    #[test]
    fn a_reply_reads_with_its_seen_clip_without_one_or_with_a_strange_one() {
        let with =
            reply(br#"{"status":"ok","seen_clip":{"every_s":30,"until_unix_s":1800000300}}"#)
                .unwrap();
        assert_eq!(
            with.seen_clip,
            Some(SeenClip {
                every_s: 30,
                until_unix_s: 1_800_000_300
            })
        );
        assert_eq!(reply(br#"{"status":"ok"}"#).unwrap().seen_clip, None);
        for strange in [
            "null",
            "30",
            r#"{"every_s":30}"#,
            r#"{"every_s":30.5,"until_unix_s":1}"#,
            r#"{"every_s":-1,"until_unix_s":1}"#,
            r#"{"every_s":"30","until_unix_s":1}"#,
            r#"{"every_s":30,"until_unix_s":1,"x":1}"#,
            "[30,1]",
        ] {
            let body = format!(r#"{{"status":"ok","device_id":"d-9","seen_clip":{strange}}}"#);
            let read = reply(body.as_bytes()).unwrap();
            assert_eq!(
                (read.seen_clip, read.device_id.as_str()),
                (None, "d-9"),
                "{strange}"
            );
        }
    }

    /// #7401: kept whole on a change, removed when left out, read back at
    /// start.
    #[test]
    fn the_seen_clip_is_kept_on_a_change_and_removed_when_left_out() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("lamp-cloud-seen-clip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(SEEN_CLIP_FILE);
        let clip = SeenClip {
            every_s: 30,
            until_unix_s: 1_800_000_300,
        };
        let mut kept = SeenClipKept::at(path.clone());
        assert!(kept.take(None).is_none(), "none kept, none said");
        assert!(kept.take(Some(clip)).unwrap().is_ok());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"every_s\":30,\"until_unix_s\":1800000300}\n"
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o044, 0o044, "readable by others: {mode:o}");
        assert!(kept.take(Some(clip)).is_none(), "unchanged: not written");
        let mut again = SeenClipKept::at(path.clone());
        assert!(again.take(Some(clip)).is_none(), "read back at start");
        let later = SeenClip {
            until_unix_s: 1_800_000_315,
            ..clip
        };
        assert!(again.take(Some(later)).unwrap().is_ok());
        assert!(again.take(None).unwrap().is_ok());
        assert!(!path.exists(), "left out: removed");
        assert!(again.take(None).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wait_doubles_to_a_minute_and_starts_again_once_connected() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..8).map(|_| backoff.wait().as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
        backoff.reset();
        assert_eq!(backoff.wait(), FIRST);
    }
}
