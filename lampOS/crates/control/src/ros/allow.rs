//! The ROS-style door's allow-list (`ros-allow.toml`, docs/ros-door.md): the
//! only bus topics, own namespaces and services a `ros` connection can name.
//! What is not here does not exist for it. The file is built in; a build
//! whose file breaks a rule here does not load it, and a test says so.
//!
//! Rules checked on load (so a later edit cannot widen the door by mistake):
//! topic names follow the bus's rule; no name is a body sound or what the
//! lamp did (`lamp_msgs::STAYS_ON_THE_LAMP`) or lies under a prefix that
//! carries what a person said, a face or a memory; every grant is one the
//! door knows; a client's own namespace is `app/{id}/` or `demo/` and
//! nothing else.
use crate::protocol::Grant;
use serde::Deserialize;
use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

/// The file as built in.
const BUILT_IN: &str = include_str!("../../ros-allow.toml");

/// Prefixes and names no listed topic may be, whatever the file says: what a
/// person said, who is there, what the lamp remembers, and raw camera and
/// microphone streams other than the layer's own `camera/jpeg`.
const NEVER: &[&str] = &[
    "voice/",
    "humans/",
    "memory/",
    "camera/image",
    "camera/raw",
    "mic",
    "ears/audio",
    "ears/pcm",
];

/// A topic's kind on the bus: it keeps its newest value, or it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Latest,
    Event,
}

/// A topic a connection may read.
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub name: String,
    /// The type's name (`lamp_msgs/...`, `json`, `foxglove...`).
    pub type_name: String,
    pub kind: Kind,
    /// The grant that lists it; none: any `bus` holder.
    pub grant: Option<Grant>,
    /// At most this many messages a second reach a client.
    pub max_hz: u32,
    /// Unlisted and silent while the lamp is private.
    pub sensor: bool,
    /// The newest value sent again this often (a `latest` topic).
    pub repeat: Option<Duration>,
}

/// Where a client may advertise and publish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Namespace {
    /// `app/{id}/` or `demo/`: `{id}` is the client's id.
    pub prefix: String,
}

/// A service by its kit name and the door ops it maps to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    /// One op, or several (`gesture|move`) the call's body picks from.
    pub ops: Vec<String>,
    pub grant: Grant,
}

/// A topic a client publishes on that the bus never gets: its message is
/// turned into a call of a service (the kit's `light/request` claim into the
/// light). Never listed, never subscribed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    /// The service the message is the call of.
    pub service: String,
    pub grant: Grant,
}

#[derive(Debug)]
pub struct Allow {
    topics: Vec<Topic>,
    namespaces: Vec<Namespace>,
    services: Vec<Service>,
    commands: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    topic: Vec<RawTopic>,
    #[serde(default)]
    namespace: Vec<RawNamespace>,
    #[serde(default)]
    service: Vec<RawService>,
    #[serde(default)]
    command: Vec<RawCommand>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCommand {
    name: String,
    service: String,
    grant: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTopic {
    name: String,
    #[serde(rename = "type")]
    type_name: String,
    kind: String,
    #[serde(default)]
    grant: String,
    max_hz: u32,
    #[serde(default)]
    sensor: bool,
    #[serde(default)]
    repeat_s: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNamespace {
    prefix: String,
    direction: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawService {
    name: String,
    op: String,
    grant: String,
}

/// A topic of the bus: tokens of `[a-z][a-z0-9_]{0,31}` joined by `/`, 96
/// bytes at most (`lamp_bus`'s rule), here without its reserved folder names
/// so a name is never one of the bus's own files.
fn topic_shape(name: &str) -> bool {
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

fn grant_of(wire: &str, what: &str) -> Result<Grant, String> {
    Grant::from_wire(wire)
        .filter(|grant| !grant.is_service())
        .ok_or_else(|| format!("{what}: {wire:?} is not a grant the door knows"))
}

impl Allow {
    /// The list built in, parsed once. A bad one is a build's own fault: it
    /// is a test that stops it, and a lamp that somehow has one lists nothing.
    pub fn built_in() -> &'static Allow {
        static LIST: OnceLock<Allow> = OnceLock::new();
        LIST.get_or_init(|| {
            Allow::parse(BUILT_IN).unwrap_or(Allow {
                topics: Vec::new(),
                namespaces: Vec::new(),
                services: Vec::new(),
                commands: Vec::new(),
            })
        })
    }

    pub fn parse(text: &str) -> Result<Allow, String> {
        let file: File =
            toml::from_str(text).map_err(|error| format!("ros-allow.toml: {error}"))?;
        let mut names = HashSet::new();
        let mut topics = Vec::new();
        for raw in file.topic {
            let name = raw.name;
            if !topic_shape(&name) {
                return Err(format!("topic {name:?} breaks the bus's name rule"));
            }
            if !names.insert(name.clone()) {
                return Err(format!("topic {name:?} is listed twice"));
            }
            if lamp_msgs::STAYS_ON_THE_LAMP.contains(&name.as_str()) {
                return Err(format!("topic {name:?} stays on the lamp"));
            }
            if NEVER
                .iter()
                .any(|never| name == *never || name.starts_with(never))
            {
                return Err(format!("topic {name:?} is never listed"));
            }
            let kind = match raw.kind.as_str() {
                "latest" => Kind::Latest,
                "event" => Kind::Event,
                other => return Err(format!("topic {name}: kind {other:?} is latest or event")),
            };
            let grant = if raw.grant.is_empty() {
                None
            } else {
                Some(grant_of(&raw.grant, &format!("topic {name}"))?)
            };
            if !(1..=100).contains(&raw.max_hz) {
                return Err(format!("topic {name}: max_hz is 1 to 100"));
            }
            let repeat = match raw.repeat_s {
                None => None,
                Some(seconds) if kind == Kind::Latest && (1..=60).contains(&seconds) => {
                    Some(Duration::from_secs(u64::from(seconds)))
                }
                Some(_) => {
                    return Err(format!(
                        "topic {name}: repeat_s is 1 to 60, and only for a latest topic"
                    ));
                }
            };
            topics.push(Topic {
                name,
                type_name: raw.type_name,
                kind,
                grant,
                max_hz: raw.max_hz,
                sensor: raw.sensor,
                repeat,
            });
        }
        let mut namespaces = Vec::new();
        for raw in file.namespace {
            if raw.direction != "write" {
                return Err(format!("namespace {}: direction is write", raw.prefix));
            }
            let own = raw.prefix == "demo/" || raw.prefix == "app/{id}/";
            if !own {
                return Err(format!(
                    "namespace {:?}: app/{{id}}/ or demo/ only",
                    raw.prefix
                ));
            }
            namespaces.push(Namespace { prefix: raw.prefix });
        }
        let mut services = Vec::new();
        let mut service_names = HashSet::new();
        for raw in file.service {
            if !service_names.insert(raw.name.clone()) {
                return Err(format!("service {:?} is listed twice", raw.name));
            }
            if !topic_shape(&raw.name) {
                return Err(format!("service {:?} breaks the name rule", raw.name));
            }
            let ops: Vec<String> = raw.op.split('|').map(str::to_owned).collect();
            if ops.iter().any(|op| op.is_empty()) {
                return Err(format!("service {}: an empty op", raw.name));
            }
            let grant = grant_of(&raw.grant, &format!("service {}", raw.name))?;
            services.push(Service {
                name: raw.name,
                ops,
                grant,
            });
        }
        let mut commands = Vec::new();
        for raw in file.command {
            if !topic_shape(&raw.name) {
                return Err(format!("command {:?} breaks the name rule", raw.name));
            }
            if names.contains(&raw.name) || commands.iter().any(|c: &Command| c.name == raw.name) {
                return Err(format!(
                    "command {:?} is also a topic or listed twice",
                    raw.name
                ));
            }
            if NEVER.iter().any(|never| raw.name.starts_with(never))
                || lamp_msgs::STAYS_ON_THE_LAMP.contains(&raw.name.as_str())
            {
                return Err(format!("command {:?} is never allowed", raw.name));
            }
            if !services.iter().any(|service| service.name == raw.service) {
                return Err(format!(
                    "command {}: {:?} is not a service on the list",
                    raw.name, raw.service
                ));
            }
            let grant = grant_of(&raw.grant, &format!("command {}", raw.name))?;
            commands.push(Command {
                name: raw.name,
                service: raw.service,
                grant,
            });
        }
        Ok(Allow {
            topics,
            namespaces,
            services,
            commands,
        })
    }

    pub fn topic(&self, name: &str) -> Option<&Topic> {
        self.topics.iter().find(|topic| topic.name == name)
    }

    /// The command a publish on `name` is, if it is one.
    pub fn command(&self, name: &str) -> Option<&Command> {
        self.commands.iter().find(|command| command.name == name)
    }

    pub fn service(&self, name: &str) -> Option<&Service> {
        self.services.iter().find(|service| service.name == name)
    }

    /// The topics a client holding `grants` is told of: a sensor topic only
    /// while the lamp is not `private`. `bus` itself is the door's to check.
    pub fn listed<'a>(
        &'a self,
        grants: &'a BTreeSet<Grant>,
        private: bool,
    ) -> impl Iterator<Item = &'a Topic> {
        self.topics.iter().filter(move |topic| {
            topic.grant.is_none_or(|grant| grant.held_in(grants)) && !(private && topic.sensor)
        })
    }

    /// Whether `client` (its id) may advertise and publish `name`: under
    /// `app/<client>/` or `demo/`, and a name of the bus's rule. A name that
    /// is also a listed topic is never a client's.
    pub fn may_publish(&self, client: &str, name: &str) -> bool {
        if !topic_shape(name) || self.topic(name).is_some() {
            return false;
        }
        // The client's id is a plain token: one that is not cannot name
        // another's folder by a slash or a dot.
        let own = |id: &str| topic_shape(id) && !id.contains('/');
        self.namespaces.iter().any(|space| {
            let prefix = space.prefix.replace("{id}", client);
            (!space.prefix.contains("{id}") || own(client))
                && name.starts_with(&prefix)
                && name.len() > prefix.len()
        })
    }

    pub fn topics(&self) -> &[Topic] {
        &self.topics
    }

    pub fn services(&self) -> &[Service] {
        &self.services
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grants(names: &[&str]) -> BTreeSet<Grant> {
        names
            .iter()
            .map(|name| Grant::from_wire(name).unwrap())
            .collect()
    }

    #[test]
    fn the_built_in_list_loads_and_is_not_empty() {
        let list = Allow::parse(BUILT_IN).unwrap();
        assert!(list.topics().len() >= 12, "{}", list.topics().len());
        assert!(list.services().len() >= 6);
        assert!(!Allow::built_in().topics().is_empty());
    }

    #[test]
    fn every_listed_topic_is_on_the_buss_rule_and_never_one_that_stays_home() {
        for topic in Allow::built_in().topics() {
            assert!(topic_shape(&topic.name), "{}", topic.name);
            assert!(
                !lamp_msgs::STAYS_ON_THE_LAMP.contains(&topic.name.as_str()),
                "{}",
                topic.name
            );
            assert!(
                !NEVER.iter().any(|never| topic.name.starts_with(never)),
                "{}",
                topic.name
            );
        }
    }

    fn one(name: &str) -> String {
        format!("[[topic]]\nname = \"{name}\"\ntype = \"json\"\nkind = \"event\"\nmax_hz = 1\n")
    }

    #[test]
    fn a_topic_that_must_never_be_listed_is_refused_on_load() {
        let mut never = vec![
            "voice/heard",
            "voice/transcript",
            "humans/faces/seen",
            "memory/facts",
            "camera/image",
            "mic0/audio",
        ];
        never.extend(lamp_msgs::STAYS_ON_THE_LAMP.iter().copied());
        for name in never {
            let refused = Allow::parse(&one(name)).unwrap_err();
            assert!(
                refused.contains("never listed") || refused.contains("stays on the lamp"),
                "{name}: {refused}"
            );
        }
        // The same name in a good shape is taken, so the refusals above are the rules'.
        assert!(Allow::parse(&one("light/extra")).is_ok());
    }

    #[test]
    fn a_bad_file_is_refused_not_half_loaded() {
        let doubled = format!("{}{}", one("light/a"), one("light/a"));
        for (text, says) in [
            (one("Light/a"), "name rule"),
            (one("light/../a"), "name rule"),
            (one("light//a"), "name rule"),
            (one("light/subs"), "name rule"),
            (doubled, "twice"),
            (one("light/a").replace("event", "stream"), "latest or event"),
            (one("light/a").replace("max_hz = 1", "max_hz = 0"), "max_hz"),
            (
                format!("{}grant = \"nosuch\"\n", one("light/a")),
                "not a grant",
            ),
            (
                format!("{}repeat_s = 1\n", one("light/a")),
                "only for a latest",
            ),
            (format!("{}colour = 1\n", one("light/a")), "unknown field"),
            (
                "[[namespace]]\nprefix = \"body/\"\ndirection = \"write\"\n".into(),
                "app/{id}/ or demo/ only",
            ),
        ] {
            let refused = Allow::parse(&text).unwrap_err();
            assert!(refused.contains(says), "{text}: {refused}");
        }
    }

    #[test]
    fn a_client_hears_only_what_its_grants_list_and_a_private_lamp_lists_no_sensor() {
        let list = Allow::built_in();
        let none = grants(&[]);
        let names = |grants: &BTreeSet<Grant>, private| -> Vec<String> {
            list.listed(grants, private)
                .map(|t| t.name.clone())
                .collect()
        };
        let free = names(&none, false);
        assert!(free.contains(&"light/state".to_owned()), "{free:?}");
        assert!(!free.contains(&"room/presence".to_owned()), "{free:?}");
        assert!(!free.contains(&"camera/jpeg".to_owned()), "{free:?}");
        let look = grants(&["look", "camera"]);
        assert!(names(&look, false).contains(&"room/presence".to_owned()));
        assert!(names(&look, false).contains(&"camera/jpeg".to_owned()));
        let private = names(&look, true);
        assert!(
            !private.contains(&"room/presence".to_owned()),
            "{private:?}"
        );
        assert!(!private.contains(&"camera/jpeg".to_owned()), "{private:?}");
        assert!(private.contains(&"light/state".to_owned()));
    }

    #[test]
    fn the_rooms_sound_is_numbers_and_labels_under_sound_capped_and_gone_while_private() {
        let list = Allow::built_in();
        let names = |grants: &BTreeSet<Grant>, private| -> Vec<String> {
            list.listed(grants, private)
                .map(|t| t.name.clone())
                .collect()
        };
        let ears = ["ears/level", "ears/classes", "ears/sudden"];
        for name in ears {
            let topic = list.topic(name).expect(name);
            assert_eq!(topic.grant, Some(Grant::Sound), "{name}");
            assert!(topic.sensor, "{name}");
        }
        // Published 10 and 2 times a second: a program is sent no more than that.
        assert_eq!(list.topic("ears/level").unwrap().max_hz, 10);
        assert_eq!(list.topic("ears/classes").unwrap().max_hz, 2);
        assert_eq!(list.topic("ears/level").unwrap().kind, Kind::Latest);
        assert_eq!(
            list.topic("ears/level").unwrap().type_name,
            lamp_msgs::RoomSound::TYPE
        );
        assert_eq!(
            list.topic("ears/classes").unwrap().type_name,
            lamp_msgs::SoundClasses::TYPE
        );
        // No grant, or every grant but sound: none of them.
        let all_but_sound = grants(&["light", "body", "look", "speak", "agent", "camera", "air"]);
        for held in [grants(&[]), all_but_sound] {
            let heard = names(&held, false);
            for name in ears {
                assert!(!heard.contains(&name.to_owned()), "{name}: {heard:?}");
            }
        }
        let sound = grants(&["sound"]);
        let open = names(&sound, false);
        for name in ears {
            assert!(open.contains(&name.to_owned()), "{name}: {open:?}");
        }
        // Private: unlisted with the grant held.
        let private = names(&sound, true);
        for name in ears {
            assert!(!private.contains(&name.to_owned()), "{name}: {private:?}");
        }
        // Never the microphone itself, whatever the grants.
        let every = grants(&[
            "light", "body", "look", "speak", "agent", "camera", "air", "sound",
        ]);
        for heard in names(&every, false) {
            assert!(
                !heard.starts_with("mic") && heard != "ears/audio" && heard != "ears/pcm",
                "{heard}"
            );
        }
    }

    #[test]
    fn a_client_publishes_only_in_its_own_namespace() {
        let list = Allow::built_in();
        assert!(list.may_publish("clap", "app/clap/state"));
        assert!(list.may_publish("clap", "demo/x"));
        for refused in [
            "body/mood",
            "light/state",
            "voice/say",
            "expression/state",
            "app/other/state",
            "app/clap",
            "app/clap/",
            "demo/",
            "demo/../body/x",
            "app/clap/Upper",
            "app//x",
        ] {
            assert!(!list.may_publish("clap", refused), "{refused}");
        }
        // A client id that is no plain token names no folder at all.
        for id in ["", "a/b", "..", "A", "x y"] {
            assert!(!list.may_publish(id, &format!("app/{id}/x")), "{id:?}");
        }
    }

    #[test]
    fn every_service_has_a_door_op_and_a_grant_the_door_knows() {
        for service in Allow::built_in().services() {
            assert!(!service.ops.is_empty(), "{}", service.name);
        }
        for name in [
            "voice/say",
            "body/mood",
            "body/gaze",
            "light/request",
            "think/slow",
            "think/fast",
        ] {
            assert!(Allow::built_in().service(name).is_some(), "{name}");
        }
        for never in ["lamp/socket", "memory/call", "actions/call", "apps/deploy"] {
            assert!(Allow::built_in().service(never).is_none(), "{never}");
        }
    }

    #[test]
    fn light_request_is_a_command_never_listed_and_a_bad_command_is_refused() {
        let allow = Allow::built_in();
        let command = allow
            .command("light/request")
            .expect("the kit's light claim");
        assert_eq!(command.service, "light/request");
        assert_eq!(command.grant, Grant::Light);
        assert!(allow.topic("light/request").is_none());
        let every = grants(&[
            "light", "body", "look", "speak", "agent", "camera", "air", "sound",
        ]);
        for topic in allow.listed(&every, false) {
            assert_ne!(topic.name, "light/request");
        }
        assert!(!allow.may_publish("clap", "light/request"));
        assert!(allow.command("body/mood").is_none());
        let with = |text: &str| {
            format!(
                "[[service]]\nname = \"light/request\"\nop = \"light\"\ngrant = \"light\"\n{text}"
            )
        };
        for (text, says) in [
            (
                "[[command]]\nname = \"light/command\"\nservice = \"nosuch\"\ngrant = \"light\"\n",
                "not a service",
            ),
            (
                "[[command]]\nname = \"voice/heard\"\nservice = \"light/request\"\ngrant = \"light\"\n",
                "never allowed",
            ),
            (
                "[[command]]\nname = \"Light/x\"\nservice = \"light/request\"\ngrant = \"light\"\n",
                "name rule",
            ),
            (
                "[[command]]\nname = \"light/x\"\nservice = \"light/request\"\ngrant = \"zzz\"\n",
                "not a grant",
            ),
        ] {
            let refused = Allow::parse(&with(text)).unwrap_err();
            assert!(refused.contains(says), "{text}: {refused}");
        }
    }
}
