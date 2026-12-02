//! What a client may subscribe to: one channel for each topic under the bus
//! root, read again every 2 s since topics come and go, and the bridge's
//! own: `camera/jpeg`, the eyes' newest frame, and `think/slow/events`. And
//! how a bus message is put into JSON for a client: as the bus has it, never
//! rewritten, but for sound, which is not JSON on the bus.
use base64::Engine as _;
use lamp_bus::{Bus, Header};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// The camera's channel: the bridge's own, never a bus topic.
pub const CAMERA_TOPIC: &str = "camera/jpeg";
pub const CAMERA_SCHEMA_NAME: &str = "foxglove.CompressedImage";
/// Foxglove's own JSON schema of `foxglove.CompressedImage`: `data` is
/// base64 (`contentEncoding`), which is how a JSON client knows to decode it.
pub const CAMERA_SCHEMA: &str = r#"{"title":"foxglove.CompressedImage","description":"A compressed image","type":"object","properties":{"timestamp":{"type":"object","title":"time","properties":{"sec":{"type":"integer","minimum":0},"nsec":{"type":"integer","minimum":0,"maximum":999999999}},"description":"Timestamp of image"},"frame_id":{"type":"string","description":"Frame of reference for the image. The origin of the frame is the optical center of the camera. +x points to the right in the image, +y points down, and +z points into the plane of the image."},"data":{"type":"string","contentEncoding":"base64","description":"Compressed image data"},"format":{"type":"string","description":"Image format\n\nSupported values: image media types supported by Chrome, such as `webp`, `jpeg`, `png`"}}}"#;
/// The schema name of a topic nobody declared.
pub const UNDECLARED: &str = "json";
/// Any JSON object: a bus topic's schema, since the bus compares type names
/// only (Foxglove requires `"type": "object"` at a JSON schema's root; a
/// payload that is not an object is sent as it is all the same).
pub const PERMISSIVE: &str = crate::wire::ANY_OBJECT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Bus,
    Camera,
    Made(crate::feeds::Made),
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
        table.add(
            CAMERA_TOPIC,
            CAMERA_SCHEMA_NAME,
            CAMERA_SCHEMA,
            Source::Camera,
        );
        table.add(
            crate::slow::EVENTS_TOPIC,
            UNDECLARED,
            PERMISSIVE,
            Source::Made(crate::feeds::Made::ThinkSlowEvents),
        );
        table
    }

    fn add(&mut self, topic: &str, schema_name: &str, schema: &'static str, source: Source) {
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.by_id.insert(
            id,
            Arc::new(Channel {
                id,
                topic: topic.to_owned(),
                schema_name: schema_name.to_owned(),
                schema,
                source,
            }),
        );
    }

    /// Bring the bus's channels to `found`, each topic with its schema name.
    /// Whether anything changed.
    pub fn update(&mut self, found: &[(String, String)]) -> bool {
        let wanted: BTreeMap<&str, &str> = found
            .iter()
            .map(|(topic, schema)| (topic.as_str(), schema.as_str()))
            .collect();
        let before = self.by_id.len();
        self.by_id.retain(|_, channel| {
            channel.source != Source::Bus
                || wanted.get(channel.topic.as_str()) == Some(&channel.schema_name.as_str())
        });
        let mut changed = self.by_id.len() != before;
        let present: BTreeSet<String> = self
            .by_id
            .values()
            .filter(|channel| channel.source == Source::Bus)
            .map(|channel| channel.topic.clone())
            .collect();
        for (topic, schema_name) in found {
            if !present.contains(topic) {
                self.add(topic, schema_name, PERMISSIVE, Source::Bus);
                changed = true;
            }
        }
        changed
    }

    pub fn all(&self) -> Vec<Arc<Channel>> {
        self.by_id.values().cloned().collect()
    }

    pub fn get(&self, id: u32) -> Option<Arc<Channel>> {
        self.by_id.get(&id).cloned()
    }
}

/// Every topic under the bus root with its declared type, or [`UNDECLARED`];
/// `None` when the root could not be read, so a passing fault does not take
/// every channel away. A bus topic named as one of the bridge's own
/// channels ([`MADE_TOPICS`]) is left out: the name is the bridge's.
pub fn scan(bus: &Bus) -> Option<Vec<(String, String)>> {
    let topics = bus.topics().ok()?;
    Some(
        topics
            .into_iter()
            .filter(|topic| !MADE_TOPICS.contains(&topic.name.as_str()))
            .map(|topic| {
                let schema = bus
                    .declaration(&topic.name)
                    .ok()
                    .flatten()
                    .map_or_else(|| UNDECLARED.to_owned(), |declared| declared.type_name);
                (topic.name, schema)
            })
            .collect(),
    )
}

/// A bus message's payload as the JSON a client is sent: `json` as it is;
/// `json+pcm` sound as `{"audio": <its header>, "pcm_b64": <the samples>}`;
/// `none` as `{}`; anything else as `{"enc", "data_b64"}`.
pub fn payload(header: &Header, payload: &[u8]) -> Vec<u8> {
    match header.enc.as_str() {
        lamp_bus::JSON => payload.to_vec(),
        lamp_bus::NONE => b"{}".to_vec(),
        enc if enc == lamp_msgs::Audio::ENCODING => audio(payload)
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
    use lamp_bus::Kind;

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
        let block = lamp_msgs::Audio {
            sample_rate: 16_000,
            channels: 1,
            sample_format: lamp_msgs::Audio::S16LE.into(),
            sequence: 7,
        }
        .block(&[1, 0, 255, 127])
        .unwrap();
        let sent: Value =
            serde_json::from_slice(&payload(&header(lamp_msgs::Audio::ENCODING), &block)).unwrap();
        assert_eq!(
            sent,
            json!({
                "audio": {"sample_rate": 16000, "channels": 1, "sample_format": "S16LE", "sequence": 7},
                "pcm_b64": "AQD/fw==",
            })
        );
        // No header line: the bytes still go, labelled.
        let sent: Value =
            serde_json::from_slice(&payload(&header(lamp_msgs::Audio::ENCODING), b"\x01\x02"))
                .unwrap();
        assert_eq!(sent, json!({"enc": "json+pcm", "data_b64": "AQI="}));
        assert_eq!(payload(&header("json"), br#"{"a":1}"#), br#"{"a":1}"#);
        assert_eq!(payload(&header("none"), b""), b"{}");
    }

    #[test]
    fn every_channel_schema_is_an_object_at_its_root_as_foxglove_requires() {
        let mut table = Table::new();
        table.update(&[("a/b".to_owned(), "json".to_owned())]);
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
            ("a/b".to_owned(), "json".to_owned()),
            ("c".to_owned(), "lamp_msgs/X".to_owned()),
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
            ("a/b".to_owned(), "json".to_owned()),
            ("c".to_owned(), "lamp_msgs/Y".to_owned()),
        ]));
        assert_eq!(id(&table, "a/b"), Some(before));
        assert_eq!(
            table.get(id(&table, "c").unwrap()).unwrap().schema_name,
            "lamp_msgs/Y"
        );
        assert!(table.update(&[]));
        assert_eq!(
            table.all().len(),
            MADE_TOPICS.len(),
            "the bridge's own stay"
        );
    }
}
