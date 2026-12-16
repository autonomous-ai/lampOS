//! What a client may subscribe to: one channel for each topic under the bus
//! root, read again every 2 s since topics come and go, and the bridge's
//! own: `camera/jpeg`, the eyes' newest frame, and `think/slow/events`. And
//! how a bus message is put into JSON for a client: as the bus has it, never
//! rewritten, but for sound, which is not JSON on the bus.
use base64::Engine as _;
use pai_bus::{Bus, Header};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};

/// The camera's channel: the bridge's own, never a bus topic.
pub const CAMERA_TOPIC: &str = "camera/jpeg";
pub const CAMERA_SCHEMA_NAME: &str = "foxglove.CompressedImage";
/// Foxglove's own JSON schema of `foxglove.CompressedImage`: `data` is
/// base64 (`contentEncoding`), which is how a JSON client knows to decode it.
pub const CAMERA_SCHEMA: &str = r#"{"title":"foxglove.CompressedImage","description":"A compressed image","type":"object","properties":{"timestamp":{"type":"object","title":"time","properties":{"sec":{"type":"integer","minimum":0},"nsec":{"type":"integer","minimum":0,"maximum":999999999}},"description":"Timestamp of image"},"frame_id":{"type":"string","description":"Frame of reference for the image. The origin of the frame is the optical center of the camera. +x points to the right in the image, +y points down, and +z points into the plane of the image."},"data":{"type":"string","contentEncoding":"base64","description":"Compressed image data"},"format":{"type":"string","description":"Image format\n\nSupported values: image media types supported by Chrome, such as `webp`, `jpeg`, `png`"}}}"#;
/// The schema name of a topic nobody declared.
pub const UNDECLARED: &str = "json";
/// A channel's `lamp_kind`: what the bus declaration says the topic is.
pub const LATEST: &str = "latest";
pub const EVENT: &str = "event";
/// No declaration: a client cannot know whether the topic keeps a value.
pub const UNKNOWN: &str = "unknown";
/// The type a topic clients made is declared as, when a client asks for its
/// kind: a program's JSON.
pub const CLIENT_TYPE: &str = "kit/Json";

/// Any JSON object: a bus topic's schema, since the bus compares type names
/// only (Foxglove requires `"type": "object"` at a JSON schema's root; a
/// payload that is not an object is sent as it is all the same).
pub const PERMISSIVE: &str = crate::wire::ANY_OBJECT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Bus,
    Camera,
    Made(crate::feeds::Made),
    /// A deployed app's lines, `apps/<name>/log`.
    AppLog,
}

/// The channels the bridge makes, whose names a bus topic cannot have here.
pub const MADE_TOPICS: [&str; 2] = [CAMERA_TOPIC, crate::slow::EVENTS_TOPIC];

#[derive(Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: u32,
    pub topic: String,
    pub schema_name: String,
    pub schema: &'static str,
    pub source: Source,
    /// [`LATEST`], [`EVENT`] or [`UNKNOWN`], told as `lamp_kind`: a client
    /// replays a kept value, never an old event, to a new listener.
    pub kind: &'static str,
}

/// A bus topic as a read of the bus finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub topic: String,
    pub schema_name: String,
    pub kind: &'static str,
}

impl Found {
    pub fn new(topic: &str, schema_name: &str, kind: &'static str) -> Self {
        Self {
            topic: topic.to_owned(),
            schema_name: schema_name.to_owned(),
            kind,
        }
    }
}

/// Every channel, by id. An id names one topic with one type for as long as
/// the bridge runs: a topic whose declared type changes is a new channel.
pub struct Table {
    next: u32,
    by_id: BTreeMap<u32, Arc<Channel>>,
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

impl Table {
    /// The bridge's own channels alone, until the bus is read.
    pub fn new() -> Self {
        let mut table = Self {
            next: 1,
            by_id: BTreeMap::new(),
        };
        // Neither keeps a value: a frame or an event is sent as it comes.
        table.add(
            &Found::new(CAMERA_TOPIC, CAMERA_SCHEMA_NAME, EVENT),
            CAMERA_SCHEMA,
            Source::Camera,
        );
        table.add(
            &Found::new(crate::slow::EVENTS_TOPIC, UNDECLARED, EVENT),
            PERMISSIVE,
            Source::Made(crate::feeds::Made::ThinkSlowEvents),
        );
        table
    }

    fn add(&mut self, found: &Found, schema: &'static str, source: Source) {
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.by_id.insert(
            id,
            Arc::new(Channel {
                id,
                topic: found.topic.clone(),
                schema_name: found.schema_name.clone(),
                schema,
                source,
                kind: found.kind,
            }),
        );
    }

    /// Bring the bus's channels to `found`, each topic with its schema name
    /// and kind; a topic whose type or kind changed is a new channel.
    /// Whether anything changed.
    pub fn update(&mut self, found: &[Found]) -> bool {
        let wanted: BTreeMap<&str, &Found> = found
            .iter()
            .map(|found| (found.topic.as_str(), found))
            .collect();
        let before = self.by_id.len();
        self.by_id.retain(|_, channel| {
            channel.source != Source::Bus
                || wanted.get(channel.topic.as_str()).is_some_and(|found| {
                    found.schema_name == channel.schema_name && found.kind == channel.kind
                })
        });
        let mut changed = self.by_id.len() != before;
        let present: BTreeSet<String> = self
            .by_id
            .values()
            .filter(|channel| channel.source == Source::Bus)
            .map(|channel| channel.topic.clone())
            .collect();
        // A bus topic named as one of the bridge's own channels is left out.
        let made: BTreeSet<String> = self
            .by_id
            .values()
            .filter(|channel| channel.source != Source::Bus)
            .map(|channel| channel.topic.clone())
            .collect();
        for found in found {
            if !present.contains(&found.topic) && !made.contains(&found.topic) {
                self.add(found, PERMISSIVE, Source::Bus);
                changed = true;
            }
        }
        changed
    }

    /// A channel of the bridge's own, an `event` one, unless one has the
    /// topic already: whether it was added.
    pub fn add_made(&mut self, topic: &str, source: Source) -> bool {
        if self.by_id.values().any(|channel| channel.topic == topic) {
            return false;
        }
        self.add(&Found::new(topic, UNDECLARED, EVENT), PERMISSIVE, source);
        true
    }

    /// A channel of the bridge's own taken away: whether there was one.
    pub fn remove_made(&mut self, topic: &str) -> bool {
        let before = self.by_id.len();
        self.by_id
            .retain(|_, channel| channel.source == Source::Bus || channel.topic != topic);
        self.by_id.len() != before
    }

    /// Whether a channel has `topic`.
    pub fn has(&self, topic: &str) -> bool {
        self.by_id.values().any(|channel| channel.topic == topic)
    }

    pub fn all(&self) -> Vec<Arc<Channel>> {
        self.by_id.values().cloned().collect()
    }

    pub fn get(&self, id: u32) -> Option<Arc<Channel>> {
        self.by_id.get(&id).cloned()
    }
}

/// The most topics clients brought onto the bus that are remembered: past
/// it, the one nobody has published for longest is forgotten, and it is a
/// channel again as long as the bus lists it.
const MOST_MADE: usize = 1024;

/// The topics clients publish on through the bridge, and those a client
/// brought onto the bus (no such topic there before its advertise). A topic
/// a client made is a channel while a client publishes on it, and for a
/// while after the last one stops ([`crate::Config::unpublished_for`], an
/// app's restart, say); then it is left out though the bus still lists it,
/// until a client advertises it again. One that was on the bus before, or
/// that something besides the bridge publishes, is never left out.
#[derive(Default)]
pub struct ClientTopics {
    /// By topic, how many of its clients' channels publish on it now.
    held: HashMap<String, usize>,
    /// The topics a client made, and since when nobody publishes each.
    made: HashMap<String, Option<Instant>>,
}

impl ClientTopics {
    /// A client advertised `topic`, which the bus had no such topic before
    /// when `new`.
    pub fn advertised(&mut self, topic: &str, new: bool) {
        *self.held.entry(topic.to_owned()).or_default() += 1;
        if new || self.made.contains_key(topic) {
            if !self.made.contains_key(topic) && self.made.len() >= MOST_MADE {
                let oldest = self
                    .made
                    .iter()
                    .filter_map(|(topic, since)| since.map(|since| (since, topic.clone())))
                    .min();
                if let Some((_, topic)) = oldest {
                    self.made.remove(&topic);
                }
            }
            self.made.insert(topic.to_owned(), None);
        }
    }

    /// Whether clients made `topic` (the bus had no such topic before one
    /// advertised it), while it is remembered.
    pub fn is_made(&self, topic: &str) -> bool {
        self.made.contains_key(topic)
    }

    /// A client's channel on `topic` stopped publishing: unadvertised, or
    /// the client went.
    pub fn released(&mut self, topic: &str, now: Instant) {
        let Some(count) = self.held.get_mut(topic) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            self.held.remove(topic);
            if let Some(since) = self.made.get_mut(topic) {
                *since = Some(now);
            }
        }
    }

    /// The topics a client made that nobody has published on for `grace`.
    pub fn unpublished(&self, now: Instant, grace: Duration) -> Vec<String> {
        self.made
            .iter()
            .filter(|(_, since)| since.is_some_and(|since| now.duration_since(since) >= grace))
            .map(|(topic, _)| topic.clone())
            .collect()
    }
}

/// Every topic under the bus root with its declared type, or [`UNDECLARED`];
/// `None` when the root could not be read, so a passing fault does not take
/// every channel away. A bus topic named as one of the bridge's own
/// channels ([`MADE_TOPICS`]) is left out: the name is the bridge's. So is
/// each that stays on the lamp (`pai_msgs::STAYS_ON_THE_LAMP`).
pub fn scan(bus: &Bus) -> Option<Vec<Found>> {
    let topics = bus.topics().ok()?;
    Some(
        topics
            .into_iter()
            // Ignore a stale alias directory, including any private topic in it.
            .filter(|topic| pai_bus::compat::native(&topic.name) == topic.name)
            .filter(|topic| !MADE_TOPICS.contains(&topic.name.as_str()))
            // What stays on the lamp is never a channel, so no client reads
            // it, switched on or not (#7685, #7757).
            .filter(|topic| !pai_msgs::STAYS_ON_THE_LAMP.contains(&topic.name.as_str()))
            .map(|topic| match bus.declaration(&topic.name).ok().flatten() {
                Some(declared) => Found {
                    kind: match declared.kind {
                        pai_bus::Kind::Latest => LATEST,
                        pai_bus::Kind::Event => EVENT,
                    },
                    schema_name: declared.type_name,
                    topic: topic.name,
                },
                None => Found {
                    kind: UNKNOWN,
                    schema_name: UNDECLARED.to_owned(),
                    topic: topic.name,
                },
            })
            .collect(),
    )
}

/// A bus message's payload as the JSON a client is sent: `json` as it is,
/// but for the fields that stay on the lamp (`pai_msgs::leaving_the_lamp`:
/// what Mood felt); `json+pcm` sound as `{"audio": <its header>, "pcm_b64":
/// <the samples>}`; `none` as `{}`; anything else as `{"enc", "data_b64"}`.
pub fn payload(header: &Header, payload: &[u8]) -> Vec<u8> {
    match header.enc.as_str() {
        pai_bus::JSON => pai_msgs::leaving_the_lamp(&header.topic, payload).into_owned(),
        pai_bus::NONE => b"{}".to_vec(),
        enc if enc == pai_msgs::Audio::ENCODING => audio(payload)
            .unwrap_or_else(|| other(enc, payload))
            .to_string()
            .into_bytes(),
        enc => other(enc, payload).to_string().into_bytes(),
    }
}

/// A block of sound: its header line kept whole, as JSON, so a field added
/// to `Audio` later reaches a client too; the samples in base64.
fn audio(payload: &[u8]) -> Option<Value> {
    let end = payload.iter().position(|&byte| byte == b'\n')?;
    let header: Value = serde_json::from_slice(&payload[..end]).ok()?;
    header.is_object().then(|| {
        json!({
            "audio": header,
            "pcm_b64": base64::engine::general_purpose::STANDARD.encode(&payload[end + 1..]),
        })
    })
}

fn other(enc: &str, payload: &[u8]) -> Value {
    json!({"enc": enc, "data_b64": base64::engine::general_purpose::STANDARD.encode(payload)})
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::Kind;

    fn header(enc: &str) -> Header {
        Header {
            topic: "mic2/audio".into(),
            kind: Kind::Event,
            enc: enc.into(),
            type_name: None,
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 1,
            at_unix_ms: 1,
            expires_ms: None,
            clock: None,
        }
    }

    #[test]
    fn sound_goes_as_its_header_and_its_samples_in_base64() {
        let block = pai_msgs::Audio {
            sample_rate: 16_000,
            channels: 1,
            sample_format: pai_msgs::Audio::S16LE.into(),
            sequence: 7,
        }
        .block(&[1, 0, 255, 127])
        .unwrap();
        let sent: Value =
            serde_json::from_slice(&payload(&header(pai_msgs::Audio::ENCODING), &block)).unwrap();
        assert_eq!(
            sent,
            json!({
                "audio": {"sample_rate": 16000, "channels": 1, "sample_format": "S16LE", "sequence": 7},
                "pcm_b64": "AQD/fw==",
            })
        );
        // No header line: the bytes still go, labelled.
        let sent: Value =
            serde_json::from_slice(&payload(&header(pai_msgs::Audio::ENCODING), b"\x01\x02"))
                .unwrap();
        assert_eq!(sent, json!({"enc": "json+pcm", "data_b64": "AQI="}));
        assert_eq!(payload(&header("json"), br#"{"a":1}"#), br#"{"a":1}"#);
        assert_eq!(payload(&header("none"), b""), b"{}");
    }

    #[test]
    fn every_channel_schema_is_an_object_at_its_root_as_foxglove_requires() {
        let mut table = Table::new();
        table.update(&[Found::new("a/b", "json", UNKNOWN)]);
        for channel in table.all() {
            let read: Value = serde_json::from_str(channel.schema).unwrap();
            assert_eq!(read["type"], "object", "{}", channel.topic);
        }
    }

    #[test]
    fn a_topic_keeps_its_id_and_a_new_type_is_a_new_channel() {
        let mut table = Table::new();
        let made: Vec<String> = table
            .all()
            .iter()
            .map(|channel| channel.topic.clone())
            .collect();
        assert_eq!(made, MADE_TOPICS);
        let found = vec![
            Found::new("a/b", "json", UNKNOWN),
            Found::new("c", "pai_msgs/X", LATEST),
        ];
        assert!(table.update(&found));
        assert!(!table.update(&found), "nothing new");
        let id = |table: &Table, topic: &str| {
            table
                .all()
                .iter()
                .find(|channel| channel.topic == topic)
                .map(|channel| channel.id)
        };
        let before = id(&table, "a/b").unwrap();
        assert!(table.update(&[
            Found::new("a/b", "json", UNKNOWN),
            Found::new("c", "pai_msgs/Y", LATEST),
        ]));
        assert_eq!(id(&table, "a/b"), Some(before));
        assert_eq!(
            table.get(id(&table, "c").unwrap()).unwrap().schema_name,
            "pai_msgs/Y"
        );
        assert!(table.update(&[]));
        assert_eq!(
            table.all().len(),
            MADE_TOPICS.len(),
            "the bridge's own stay"
        );
    }
}
