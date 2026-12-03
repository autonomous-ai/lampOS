//! What a ROS-style client may put on the bus (docs/ros-door.md, "Writing"):
//! it advertises, unadvertises and publishes **in its own namespace only**,
//! `app/<its id>/...` or `demo/...`, by the bus's name rule; never `body/*`,
//! `light/*`, `voice/*`, `expression/*` or any topic on the allow-list
//! (`Allow::may_publish` decides that, and nothing else does).
//!
//! Frame-free as the feeds are: the channel code reads the Foxglove frame and
//! calls [`Client::advertise`], [`Client::publish`] or [`Client::unadvertise`];
//! a refusal comes back as a [`Refused`] naming its rule, which the channel
//! code tells the client as an error `status` frame, and the connection goes
//! on.
//!
//! Adapted from the kit's `bridge/src/client.rs` (`advertise`, `publish`): one
//! kind to each topic (`latest` keeps a value, `event` does not; none asked is
//! an event), JSON only, published as the bus source [`SOURCE`]. What the kit
//! lacks, from the door's limits:
//!
//! * [`MOST_PER_SECOND`] messages a second for a whole pairing, all its
//!   connections and topics together;
//! * [`MOST_TOPICS`] topics at once for a pairing, [`MOST_CHANNELS`] channels
//!   for a connection;
//! * [`MOST_MESSAGE_BYTES`] a message;
//! * a name is checked before the bus is asked anything: the bus makes a
//!   folder for a topic, so a name that is not the rule's never reaches it.
use super::allow::Allow;
use lamp_bus::{Bus, Declaration, Kind, Publisher};
use serde_json::Value;
use std::{
    collections::HashMap,
    fmt,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

/// The bus source a client's messages are published as.
pub const SOURCE: &str = "ros";
/// The type a client's topic is declared as.
pub const CLIENT_TYPE: &str = "ros/Json";
/// Messages a second for one pairing, in all.
pub const MOST_PER_SECOND: u32 = 20;
/// Topics one pairing may hold advertised at once.
pub const MOST_TOPICS: usize = 16;
/// Channels one connection may hold advertised at once.
pub const MOST_CHANNELS: usize = 16;
/// The most different topics one pairing may name in all, however many it
/// holds at once: each makes a folder on the bus (in memory, under /run) that
/// outlives the connection, so a client naming a new one a second would fill
/// the lamp's memory.
pub const MOST_EVER: usize = 64;
/// The largest message, in bytes of JSON.
pub const MOST_MESSAGE_BYTES: usize = 16 * 1024;

/// What a client asked of a topic's kind (`lamp_kind` on the channel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Keeps its newest value for whoever subscribes later.
    Latest,
    /// Something that happened: kept for nobody.
    Event,
}

impl Wanted {
    fn kind(self) -> Kind {
        match self {
            Self::Latest => Kind::Latest,
            Self::Event => Kind::Event,
        }
    }
}

/// Why a request was refused: each names the rule.
#[derive(Debug)]
pub enum Refused {
    /// Not under `app/<its id>/` or `demo/`, or a topic the lamp has.
    NotOwnNamespace(String),
    /// Not a name of the bus's rule.
    BadName(String),
    /// The pairing's [`MOST_PER_SECOND`] are spent; try again in `retry_ms`.
    Rate { retry_ms: u64 },
    /// [`MOST_TOPICS`] topics for the pairing, or [`MOST_CHANNELS`] for the
    /// connection, are advertised already.
    TooMany,
    /// [`MOST_EVER`] different topics named by this pairing already.
    TooManyEver,
    /// A channel the client never advertised.
    Unknown(u32),
    /// A channel id advertised already.
    Duplicate(u32),
    /// The topic has the other kind already.
    KindConflict(String),
    /// Over [`MOST_MESSAGE_BYTES`].
    TooBig(usize),
    /// Not JSON.
    NotJson,
    /// The bus would not take it.
    Bus(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOwnNamespace(topic) => write!(
                f,
                "{topic}: a client advertises and publishes only under app/<its id>/ or demo/, and never a topic the lamp has"
            ),
            Self::BadName(topic) => write!(
                f,
                "{topic:?} is not a topic name: tokens of [a-z][a-z0-9_]{{0,31}} joined by /, {} bytes at most",
                lamp_bus::MOST_TOPIC_BYTES
            ),
            Self::Rate { retry_ms } => write!(
                f,
                "{MOST_PER_SECOND} messages a second for a pairing, in all: again in {retry_ms} ms"
            ),
            Self::TooMany => write!(
                f,
                "{MOST_TOPICS} topics for a pairing and {MOST_CHANNELS} channels for a connection, the most at once"
            ),
            Self::TooManyEver => write!(
                f,
                "{MOST_EVER} different topics for a pairing, in all, until the lamp restarts: use one you have"
            ),
            Self::Unknown(channel) => write!(f, "channel {channel} was not advertised"),
            Self::Duplicate(channel) => write!(f, "channel {channel} is advertised already"),
            Self::KindConflict(topic) => write!(
                f,
                "{topic} has the other kind (latest keeps a value, event keeps none): one kind to a topic"
            ),
            Self::TooBig(bytes) => write!(
                f,
                "a message of {bytes} bytes: {MOST_MESSAGE_BYTES} at most"
            ),
            Self::NotJson => write!(f, "a message is JSON"),
            Self::Bus(why) => write!(f, "the bus: {why}"),
        }
    }
}

/// The bus's name rule, without its reserved folder names (the same as the
/// allow-list's own check): a name that is anything else never reaches it.
fn well_formed(name: &str) -> bool {
    const KEPT: [&str; 4] = ["subs", "latest", "pubs", "declaration"];
    name.len() <= lamp_bus::MOST_TOPIC_BYTES
        && name.split('/').all(|part| {
            let bytes = part.as_bytes();
            (1..=32).contains(&bytes.len())
                && bytes[0].is_ascii_lowercase()
                && bytes
                    .iter()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
                && !KEPT.contains(&part)
        })
}

/// One pairing's share of the limits.
struct Pairing {
    /// Each topic held advertised, its kind and how many channels hold it.
    topics: HashMap<String, (Kind, usize)>,
    /// Every topic this pairing has named since the lamp started.
    ever: std::collections::HashSet<String>,
    /// Messages left, refilled [`Publish::per_second`] a second.
    tokens: f64,
    at: Instant,
}

/// What every connection of the door shares.
pub struct Publish {
    allow: &'static Allow,
    /// None: the bus is not open, and a message is refused for it.
    bus: Option<Bus>,
    per_second: u32,
    most_topics: usize,
    pairings: Mutex<HashMap<String, Pairing>>,
}

impl Publish {
    pub fn new(allow: &'static Allow, bus: Option<Bus>) -> Arc<Self> {
        Self::with_limits(allow, bus, MOST_PER_SECOND, MOST_TOPICS)
    }

    /// The one every connection of this process shares for `bus` (a
    /// pairing's rate and topics are held across its connections), made at
    /// the first.
    pub fn shared(bus: Option<Bus>) -> Arc<Self> {
        static DOORS: OnceLock<Mutex<HashMap<Option<PathBuf>, Arc<Publish>>>> = OnceLock::new();
        let key = bus.as_ref().map(|bus| bus.root().to_path_buf());
        let mut doors = DOORS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        doors
            .entry(key)
            .or_insert_with(|| Self::new(Allow::built_in(), bus))
            .clone()
    }

    /// With `per_second` messages a second and `most_topics` topics for a
    /// pairing.
    pub fn with_limits(
        allow: &'static Allow,
        bus: Option<Bus>,
        per_second: u32,
        most_topics: usize,
    ) -> Arc<Self> {
        Arc::new(Self {
            allow,
            // Each message reads the topic's subscribers again before it
            // goes, as the kit's bridge does: a reader bound a moment before
            // hears it.
            bus: bus.map(|bus| bus.rescan_every(Duration::ZERO)),
            per_second,
            most_topics,
            pairings: Mutex::new(HashMap::new()),
        })
    }

    /// One connection of `pairing` whose client is `client` (its id).
    pub fn client(self: &Arc<Self>, pairing: &str, client: &str) -> Client {
        Client {
            shared: self.clone(),
            pairing: pairing.to_owned(),
            client: client.to_owned(),
            channels: HashMap::new(),
        }
    }

    fn pairings(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pairing>> {
        self.pairings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every topic some connection holds advertised now, with its kind.
    pub fn held(&self) -> Vec<(String, Kind)> {
        self.pairings()
            .values()
            .flat_map(|pairing| &pairing.topics)
            .map(|(topic, (kind, _))| (topic.clone(), *kind))
            .collect()
    }

    /// A place for `topic` of `kind` in `pairing`'s topics.
    fn hold(&self, pairing: &str, topic: &str, kind: Kind) -> Result<(), Refused> {
        let mut pairings = self.pairings();
        let state = pairings
            .entry(pairing.to_owned())
            .or_insert_with(|| Pairing {
                topics: HashMap::new(),
                ever: std::collections::HashSet::new(),
                tokens: f64::from(self.per_second),
                at: Instant::now(),
            });
        if let Some((held, count)) = state.topics.get_mut(topic) {
            if *held != kind {
                return Err(Refused::KindConflict(topic.to_owned()));
            }
            *count += 1;
            return Ok(());
        }
        if state.topics.len() >= self.most_topics {
            return Err(Refused::TooMany);
        }
        if !state.ever.contains(topic) {
            if state.ever.len() >= MOST_EVER {
                return Err(Refused::TooManyEver);
            }
            state.ever.insert(topic.to_owned());
        }
        state.topics.insert(topic.to_owned(), (kind, 1));
        Ok(())
    }

    fn release(&self, pairing: &str, topic: &str) {
        let mut pairings = self.pairings();
        if let Some(state) = pairings.get_mut(pairing)
            && let Some((_, count)) = state.topics.get_mut(topic)
        {
            *count -= 1;
            if *count == 0 {
                state.topics.remove(topic);
            }
        }
    }

    /// One message's place in `pairing`'s rate.
    fn spend(&self, pairing: &str) -> Result<(), Refused> {
        let rate = f64::from(self.per_second);
        let mut pairings = self.pairings();
        let state = pairings
            .entry(pairing.to_owned())
            .or_insert_with(|| Pairing {
                topics: HashMap::new(),
                ever: std::collections::HashSet::new(),
                tokens: rate,
                at: Instant::now(),
            });
        let now = Instant::now();
        state.tokens = (state.tokens + now.duration_since(state.at).as_secs_f64() * rate).min(rate);
        state.at = now;
        if state.tokens < 1.0 {
            let wait = (1.0 - state.tokens) / rate;
            return Err(Refused::Rate {
                retry_ms: (wait * 1000.0).ceil() as u64,
            });
        }
        state.tokens -= 1.0;
        Ok(())
    }
}

struct Channel {
    topic: String,
    kind: Kind,
    /// Made at the first message: the bus hears of the topic then.
    publisher: Option<Publisher>,
}

/// One connection's advertised channels.
pub struct Client {
    shared: Arc<Publish>,
    pairing: String,
    client: String,
    channels: HashMap<u32, Channel>,
}

impl Client {
    /// `topic` advertised on `channel`, of the kind asked (an event unless
    /// `latest` is asked).
    pub fn advertise(
        &mut self,
        channel: u32,
        topic: &str,
        wanted: Option<Wanted>,
    ) -> Result<(), Refused> {
        if self.channels.contains_key(&channel) {
            return Err(Refused::Duplicate(channel));
        }
        if self.channels.len() >= MOST_CHANNELS {
            return Err(Refused::TooMany);
        }
        // Before the bus hears of it, which would make a folder for it.
        if !well_formed(topic) {
            return Err(Refused::BadName(topic.to_owned()));
        }
        if !self.shared.allow.may_publish(&self.client, topic) {
            return Err(Refused::NotOwnNamespace(topic.to_owned()));
        }
        let kind = wanted.unwrap_or(Wanted::Event).kind();
        self.shared.hold(&self.pairing, topic, kind)?;
        self.channels.insert(
            channel,
            Channel {
                topic: topic.to_owned(),
                kind,
                publisher: None,
            },
        );
        Ok(())
    }

    fn make(bus: &Bus, topic: &str, kind: Kind) -> Result<Publisher, Refused> {
        let declared = bus
            .declaration(topic)
            .map_err(|error| Refused::Bus(error.to_string()))?;
        let made = match declared {
            Some(declared) if declared.kind != kind => {
                return Err(Refused::KindConflict(topic.to_owned()));
            }
            Some(_) => bus.publisher(topic, kind, SOURCE),
            None => bus.publisher_declared(topic, &Declaration::new(CLIENT_TYPE, 1, kind), SOURCE),
        };
        let mut publisher = made.map_err(|error| Refused::Bus(error.to_string()))?;
        publisher.stamp_monotonic_clock();
        Ok(publisher)
    }

    /// `channel` let go.
    pub fn unadvertise(&mut self, channel: u32) -> Result<(), Refused> {
        let gone = self
            .channels
            .remove(&channel)
            .ok_or(Refused::Unknown(channel))?;
        self.shared.release(&self.pairing, &gone.topic);
        Ok(())
    }

    /// One message, JSON, on an advertised channel.
    pub fn publish(&mut self, channel: u32, payload: &[u8]) -> Result<(), Refused> {
        let known = self
            .channels
            .get_mut(&channel)
            .ok_or(Refused::Unknown(channel))?;
        self.shared.spend(&self.pairing)?;
        if payload.len() > MOST_MESSAGE_BYTES {
            return Err(Refused::TooBig(payload.len()));
        }
        let value: Value = serde_json::from_slice(payload).map_err(|_| Refused::NotJson)?;
        if known.publisher.is_none() {
            let bus = self
                .shared
                .bus
                .as_ref()
                .ok_or_else(|| Refused::Bus(format!("{}: the bus is not open", known.topic)))?;
            known.publisher = Some(Self::make(bus, &known.topic, known.kind)?);
        }
        known
            .publisher
            .as_mut()
            .map_or(Ok(()), |publisher| {
                publisher
                    .publish_json(lamp_bus::monotonic_us(), &value)
                    .map(|_| ())
            })
            .map_err(|error| Refused::Bus(format!("{}: {error}", known.topic)))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        for channel in self.channels.values() {
            self.shared.release(&self.pairing, &channel.topic);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, path::PathBuf, thread};

    /// A scratch bus root of a test's own.
    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let root = PathBuf::from(format!("/tmp/lbr-pub-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("bus")).unwrap();
            Self(root)
        }

        fn bus(&self) -> Bus {
            Bus::new(self.0.join("bus"))
                .unwrap()
                .rescan_every(Duration::from_millis(10))
        }

        /// Every path under the bus root, to see whether anything was made.
        fn tree(&self) -> Vec<String> {
            fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        out.push(entry.path().display().to_string());
                        walk(&entry.path(), out);
                    }
                }
            }
            let mut out = Vec::new();
            walk(&self.0, &mut out);
            out.sort();
            out
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn door(root: &Root) -> Arc<Publish> {
        Publish::new(Allow::built_in(), Some(root.bus()))
    }

    /// One pairing naming a new topic, publishing and letting it go, again and
    /// again, makes a folder on the bus each time that stays: its different
    /// topics in all are held to [`MOST_EVER`], the same name again costing
    /// nothing.
    #[test]
    fn a_pairing_naming_new_topics_one_after_another_is_stopped_at_the_most_ever() {
        let root = Root::new("churn");
        let door = Publish::with_limits(Allow::built_in(), Some(root.bus()), 10_000, MOST_TOPICS);
        let mut refused_at = None;
        for n in 0..(MOST_EVER + 8) {
            let mut client = door.client("p1", "c_ab12");
            let topic = format!("app/c_ab12/t{n}");
            match client.advertise(1, &topic, Some(Wanted::Event)) {
                Ok(()) => {
                    client.publish(1, br#"{"n": 1}"#).unwrap();
                    client.unadvertise(1).unwrap();
                }
                Err(Refused::TooManyEver) => {
                    refused_at = Some(n);
                    break;
                }
                Err(other) => panic!("{topic}: {other}"),
            }
        }
        assert_eq!(refused_at, Some(MOST_EVER));
        // A name it has used is still its own, and another pairing has its own count.
        let mut again = door.client("p1", "c_ab12");
        again
            .advertise(1, "app/c_ab12/t0", Some(Wanted::Event))
            .unwrap();
        let mut other = door.client("p2", "c_cd34");
        other
            .advertise(1, "app/c_cd34/t0", Some(Wanted::Event))
            .unwrap();
        let made = root
            .tree()
            .iter()
            .filter(|path| path.ends_with("/declaration"))
            .count();
        assert_eq!(made, MOST_EVER, "folders made on the bus");
    }

    #[test]
    fn a_topic_of_the_lamp_is_never_advertised_and_nothing_is_made_for_it() {
        let root = Root::new("lamp");
        let before = root.tree();
        let door = door(&root);
        let mut client = door.client("p1", "c_ab12");
        for topic in [
            "body/mood",
            "body/gesture",
            "light/request",
            "light/command",
            "voice/say",
            "voice/heard",
            "expression/state",
            "room/presence",
            "humans/faces/tracked",
            "memory/x",
            "camera/image",
        ] {
            assert!(
                matches!(
                    client.advertise(1, topic, Some(Wanted::Event)),
                    Err(Refused::NotOwnNamespace(_))
                ),
                "{topic}"
            );
        }
        assert_eq!(root.tree(), before, "the bus made nothing");
    }

    #[test]
    fn a_client_publishes_under_demo_and_its_own_app_folder_as_latest_or_event() {
        let root = Root::new("own");
        let bus = root.bus();
        let door = door(&root);
        let mut client = door.client("p1", "c_ab12");
        client.advertise(1, "demo/x", Some(Wanted::Latest)).unwrap();
        client
            .advertise(2, "app/c_ab12/y", Some(Wanted::Event))
            .unwrap();
        client.advertise(3, "app/c_ab12/z", None).unwrap();
        let mut listening = bus.subscribe("app/c_ab12/y", "test").unwrap();
        client.publish(1, br#"{"n":1}"#).unwrap();
        client.publish(1, br#"{"n":2}"#).unwrap();
        client.publish(2, br#"{"e":1}"#).unwrap();
        // Latest keeps its newest; an event keeps nothing.
        let kept = bus.latest("demo/x").unwrap().expect("a kept value");
        assert_eq!(kept.json().unwrap(), json!({"n": 2}));
        assert_eq!(kept.header.source, SOURCE);
        assert_eq!(kept.header.kind, Kind::Latest);
        let heard = listening
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("heard");
        assert_eq!(heard.json().unwrap(), json!({"e": 1}));
        assert_eq!(heard.header.kind, Kind::Event);
        assert!(bus.latest("app/c_ab12/y").unwrap().is_none());
        // The bus hears of a topic at its first message.
        assert!(bus.declaration("app/c_ab12/z").unwrap().is_none());
        client.publish(3, b"true").unwrap();
        assert_eq!(
            bus.declaration("app/c_ab12/z").unwrap().unwrap().kind,
            Kind::Event,
            "none asked is an event"
        );
        // Not another client's folder.
        assert!(matches!(
            client.advertise(4, "app/c_other/y", None),
            Err(Refused::NotOwnNamespace(_))
        ));
        assert!(matches!(
            client.advertise(5, "app/c_ab12", None),
            Err(Refused::NotOwnNamespace(_))
        ));
    }

    #[test]
    fn a_name_that_is_not_the_buss_rule_is_refused_before_the_bus_hears_of_it() {
        let root = Root::new("names");
        let before = root.tree();
        let door = door(&root);
        let mut client = door.client("p1", "c_ab12");
        let long = format!("demo/{}", "a".repeat(120));
        let token33 = format!("demo/{}", "a".repeat(33));
        let mut bad: Vec<String> = [
            "",
            "/",
            "demo/",
            "demo//x",
            "/demo/x",
            "demo/x/",
            "demo/../body/mood",
            "demo/..",
            "demo/./x",
            "app/c_ab12/../../body/mood",
            "demo/X",
            "demo/1x",
            "demo/_x",
            "demo/a-b",
            "demo/a b",
            "demo/a.b",
            "demo/%2e%2e/x",
            "demo/é",
            "demo/x\0y",
            "demo/x\ny",
            "demo/subs",
            "demo/latest",
            "demo/x/pubs",
            "demo/declaration",
            "\\demo\\x",
        ]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
        bad.push(long);
        bad.push(token33);
        for name in &bad {
            let refused = client.advertise(1, name, Some(Wanted::Event));
            assert!(
                matches!(
                    refused,
                    Err(Refused::BadName(_)) | Err(Refused::NotOwnNamespace(_))
                ),
                "{name:?}: {refused:?}"
            );
        }
        // 96 bytes exactly is the rule's limit; a token is 32 at most.
        let edge = format!(
            "demo/{}/{}/{}",
            "a".repeat(32),
            "b".repeat(32),
            "c".repeat(25)
        );
        assert_eq!(edge.len(), 96);
        assert!(client.advertise(2, &edge, None).is_ok());
        assert!(matches!(
            client.advertise(3, &format!("{edge}d"), None),
            Err(Refused::BadName(_))
        ));
        // Nothing the bus made for any refused name.
        let after = root.tree();
        let made: Vec<_> = after.iter().filter(|path| !before.contains(path)).collect();
        assert!(
            made.iter().all(|path| path.contains("/bus/demo")),
            "only the one accepted topic made folders: {made:?}"
        );
    }

    #[test]
    fn a_fuzz_of_names_never_reaches_the_filesystem() {
        let root = Root::new("fuzz");
        let before = root.tree();
        let door = door(&root);
        let mut client = door.client("p1", "c_ab12");
        let alphabet: Vec<char> = "ab_/.-\\\0%é1AZ ".chars().collect();
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut accepted = 0;
        for n in 0..4000_u32 {
            let len = (next() % 24) as usize + 1;
            let body: String = (0..len)
                .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
                .collect();
            let prefix = match next() % 3 {
                0 => "demo/",
                1 => "app/c_ab12/",
                _ => "",
            };
            let name = format!("{prefix}{body}");
            let rule_ok = well_formed(&name)
                && (name.starts_with("demo/") || name.starts_with("app/c_ab12/"))
                && name.len() > prefix.len();
            match client.advertise(n, &name, Some(Wanted::Event)) {
                Ok(()) => {
                    assert!(rule_ok, "{name:?} was accepted");
                    accepted += 1;
                    let _ = client.unadvertise(n);
                }
                Err(Refused::TooMany) => panic!("{name:?}: too many, though each is let go"),
                Err(_) => assert!(!rule_ok || name.is_empty(), "{name:?} was refused"),
            }
        }
        assert!(accepted > 0, "the fuzz found no name of the rule at all");
        // Everything under the root is a folder of an accepted name: a path
        // that climbed out, or went anywhere else, is not.
        for path in root.tree().iter().filter(|path| !before.contains(path)) {
            let inside = path.strip_prefix(&format!("{}/bus/", root.0.display()));
            assert!(
                inside.is_some_and(|rest| rest.starts_with("demo") || rest.starts_with("app")),
                "{path}"
            );
            assert!(!path.contains(".."), "{path}");
        }
        let outside = fs::read_dir(root.0.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("lbr-pub-{}-fuzz", std::process::id()))
                    && entry.path() != root.0
            })
            .count();
        assert_eq!(outside, 0, "nothing beside the bus root");
    }

    #[test]
    fn a_pairing_holds_sixteen_topics_across_its_connections_and_lets_them_go() {
        let root = Root::new("many");
        let door = door(&root);
        let mut first = door.client("p1", "c_ab12");
        let mut second = door.client("p1", "c_cd34");
        for n in 0..MOST_TOPICS {
            let who = if n % 2 == 0 { &mut first } else { &mut second };
            let topic = if n % 2 == 0 {
                format!("app/c_ab12/t{n}")
            } else {
                format!("app/c_cd34/t{n}")
            };
            who.advertise(n as u32, &topic, None).unwrap();
        }
        assert!(matches!(
            first.advertise(99, "demo/seventeen", None),
            Err(Refused::TooMany)
        ));
        // Another pairing is not held back by it.
        let mut other = door.client("p2", "c_ef56");
        assert!(other.advertise(1, "demo/free", None).is_ok());
        // The same topic again on another channel is not another topic.
        assert!(first.advertise(98, "app/c_ab12/t0", None).is_ok());
        // One let go, one place free; a whole connection dropped, its places.
        first.unadvertise(0).unwrap();
        first.unadvertise(98).unwrap();
        assert!(first.advertise(100, "demo/now", None).is_ok());
        drop(second);
        for n in 0..8 {
            first
                .advertise(200 + n, &format!("demo/more{n}"), None)
                .unwrap_or_else(|why| panic!("{n}: {why}"));
        }
        assert!(matches!(first.unadvertise(777), Err(Refused::Unknown(777))));
        assert!(matches!(
            first.advertise(2, "demo/dup", None),
            Err(Refused::Duplicate(2))
        ));
    }

    #[test]
    fn a_topic_has_one_kind_and_a_message_is_checked() {
        let root = Root::new("kind");
        let door = door(&root);
        let mut first = door.client("p1", "c_ab12");
        let mut second = door.client("p2", "c_cd34");
        first
            .advertise(1, "demo/shared", Some(Wanted::Latest))
            .unwrap();
        // Within a pairing a topic has one kind at once, at advertise; across
        // pairings the bus's declaration says so, at the first message.
        first.advertise(9, "demo/own", Some(Wanted::Event)).unwrap();
        assert!(matches!(
            first.advertise(10, "demo/own", Some(Wanted::Latest)),
            Err(Refused::KindConflict(_))
        ));
        first.publish(1, b"1").unwrap();
        second
            .advertise(1, "demo/shared", Some(Wanted::Event))
            .unwrap();
        assert!(matches!(
            second.publish(1, b"1"),
            Err(Refused::KindConflict(_))
        ));
        assert!(
            second
                .advertise(2, "demo/other", Some(Wanted::Latest))
                .is_ok()
        );
        assert!(matches!(
            first.publish(1, b"not json"),
            Err(Refused::NotJson)
        ));
        let big = format!("\"{}\"", "x".repeat(MOST_MESSAGE_BYTES));
        assert!(matches!(
            first.publish(1, big.as_bytes()),
            Err(Refused::TooBig(_))
        ));
        assert!(matches!(first.publish(5, b"1"), Err(Refused::Unknown(5))));
        assert!(first.publish(1, b"{\"ok\":true}").is_ok());
        for refused in [
            Refused::NotOwnNamespace("body/mood".into()),
            Refused::BadName("x".into()),
            Refused::Rate { retry_ms: 5 },
            Refused::TooMany,
            Refused::NotJson,
        ] {
            assert!(!refused.to_string().is_empty());
        }
    }

    #[test]
    fn a_pairing_publishes_twenty_a_second_in_all_and_the_rate_comes_back() {
        let root = Root::new("rate");
        let door = door(&root);
        let mut first = door.client("p1", "c_ab12");
        let mut second = door.client("p1", "c_cd34");
        first.advertise(1, "demo/a", None).unwrap();
        second.advertise(1, "demo/b", None).unwrap();
        // 20 across two connections of one pairing, then the 21st is refused.
        let mut sent = 0;
        let begun = Instant::now();
        let mut refused = None;
        for n in 0..40 {
            let who = if n % 2 == 0 { &mut first } else { &mut second };
            match who.publish(1, b"1") {
                Ok(()) => sent += 1,
                Err(error) => {
                    refused = Some(error);
                    break;
                }
            }
        }
        let took = begun.elapsed();
        assert!(
            (20..=22).contains(&sent) || took > Duration::from_millis(100),
            "{sent} in {took:?}"
        );
        let Some(Refused::Rate { retry_ms }) = refused else {
            panic!("no refusal after {sent}: {refused:?}");
        };
        assert!(retry_ms > 0 && retry_ms <= 100, "{retry_ms}");
        // Another pairing has its own twenty.
        let mut other = door.client("p2", "c_ef56");
        other.advertise(1, "demo/c", None).unwrap();
        assert!(other.publish(1, b"1").is_ok());
        // And it comes back at 20 a second.
        thread::sleep(Duration::from_millis(120));
        assert!(first.publish(1, b"1").is_ok());
    }
}
