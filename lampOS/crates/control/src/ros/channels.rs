//! The channels and services one `ros` session is told of: what its grants
//! list from the allow-list (`allow.rs`), told as Foxglove's `advertise`
//! and `advertiseServices` (`wire.rs`), and the change between two readings
//! as `advertise` and `unadvertise` (the session reads again every
//! [`REREAD_EVERY`]: a sensor topic goes out of the list while the lamp is
//! private and comes back when it is not).
//!
//! A channel's id is its place in the allow-list, never its place among those
//! listed, so a reading that adds or drops one topic changes no other
//! channel's id, and a client's subscription ids stay with their channels.
use super::allow::{Allow, Kind, Topic};
use super::wire::{self, Advertised, OfferedService};
use crate::protocol::Grant;
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;

/// How often a session reads its list again.
pub const REREAD_EVERY: Duration = Duration::from_secs(2);

/// The channels a client holding `grants` is told of, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channels {
    listed: Vec<(u32, Topic)>,
}

impl Channels {
    /// What `grants` list now, `private` being the lamp's own flag.
    pub fn read(allow: &Allow, grants: &BTreeSet<Grant>, private: bool) -> Channels {
        let listed = allow
            .topics()
            .iter()
            .enumerate()
            .filter(|(_, topic)| {
                topic.grant.is_none_or(|grant| grant.held_in(grants)) && !(private && topic.sensor)
            })
            .map(|(at, topic)| (at as u32 + 1, topic.clone()))
            .collect();
        Channels { listed }
    }

    /// A topic that is not the allow-list's (`shared.rs`) on channel `id`.
    pub fn add(&mut self, id: u32, topic: Topic) {
        self.listed.push((id, topic));
    }

    /// The topic on channel `id`, if it is listed now.
    pub fn topic(&self, id: u32) -> Option<&Topic> {
        self.listed
            .iter()
            .find(|(listed, _)| *listed == id)
            .map(|(_, topic)| topic)
    }

    /// The channel a topic is on, if it is listed now.
    pub fn id_of(&self, name: &str) -> Option<u32> {
        self.listed
            .iter()
            .find(|(_, topic)| topic.name == name)
            .map(|(id, _)| *id)
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.listed.iter().map(|(id, _)| *id)
    }

    pub fn is_empty(&self) -> bool {
        self.listed.is_empty()
    }

    /// `advertise` for these channels, or none when there are none.
    pub fn advertise(&self) -> Option<Value> {
        advertise_of(self.listed.iter())
    }

    /// What changed from `self` to `newer`: `advertise` for what came,
    /// `unadvertise` for what went, either left out when empty. A channel
    /// whose topic is the same stays untold.
    pub fn changes(&self, newer: &Channels) -> Vec<Value> {
        let came = newer
            .listed
            .iter()
            .filter(|(id, _)| !self.listed.iter().any(|(old, _)| old == id));
        let went: Vec<u32> = self
            .ids()
            .filter(|id| !newer.listed.iter().any(|(new, _)| new == id))
            .collect();
        let mut told = Vec::new();
        // Gone first, so a client never holds more than the list.
        if !went.is_empty() {
            told.push(wire::unadvertise(&went));
        }
        if let Some(came) = advertise_of(came) {
            told.push(came);
        }
        told
    }
}

fn kind_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Latest => "latest",
        Kind::Event => "event",
    }
}

fn advertise_of<'a>(listed: impl Iterator<Item = &'a (u32, Topic)>) -> Option<Value> {
    let channels: Vec<Advertised<'_>> = listed
        .map(|(id, topic)| Advertised {
            id: *id,
            topic: &topic.name,
            schema_name: &topic.type_name,
            schema: wire::ANY_OBJECT,
            kind: kind_of(topic.kind),
        })
        .collect();
    (!channels.is_empty()).then(|| wire::advertise(&channels))
}

/// The services `grants` may call, each by its place in the allow-list, and
/// their `advertiseServices`, sent with an empty list too: a client waits for
/// it before it is ready.
pub fn services(allow: &Allow, grants: &BTreeSet<Grant>) -> (Vec<(u32, String)>, Value) {
    let held: Vec<(u32, String)> = allow
        .services()
        .iter()
        .enumerate()
        .filter(|(_, service)| service.grant.held_in(grants))
        .map(|(at, service)| (at as u32 + 1, service.name.clone()))
        .collect();
    let offered: Vec<OfferedService<'_>> = held
        .iter()
        .map(|(id, name)| OfferedService { id: *id, name })
        .collect();
    let told = wire::advertise_services(&offered);
    (held, told)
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

    fn names(told: &Value) -> Vec<String> {
        told["channels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|channel| channel["topic"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn a_client_with_no_grant_is_told_of_the_free_topics_only() {
        let allow = Allow::built_in();
        let told = Channels::read(allow, &grants(&[]), false)
            .advertise()
            .unwrap();
        let listed = names(&told);
        assert!(listed.contains(&"light/state".to_owned()), "{listed:?}");
        assert!(!listed.contains(&"room/presence".to_owned()), "{listed:?}");
        assert!(!listed.contains(&"camera/jpeg".to_owned()), "{listed:?}");
        for channel in told["channels"].as_array().unwrap() {
            assert_eq!(channel["encoding"], "json");
            assert!(["latest", "event"].contains(&channel["lamp_kind"].as_str().unwrap()));
        }
    }

    #[test]
    fn a_channels_id_is_its_place_in_the_list_and_does_not_move() {
        let allow = Allow::built_in();
        let all = grants(&["look", "body", "camera", "air", "sound", "agent"]);
        let open = Channels::read(allow, &all, false);
        let private = Channels::read(allow, &all, true);
        for (id, topic) in &private.listed {
            assert_eq!(open.id_of(&topic.name), Some(*id), "{}", topic.name);
        }
        assert_eq!(open.id_of("room/presence"), Some(1));
        assert!(private.id_of("room/presence").is_none());
    }

    #[test]
    fn going_private_unadvertises_the_sensors_and_leaving_it_advertises_them_again() {
        let allow = Allow::built_in();
        let all = grants(&["look", "camera", "sound"]);
        let open = Channels::read(allow, &all, false);
        let private = Channels::read(allow, &all, true);
        let going = open.changes(&private);
        assert_eq!(going.len(), 1, "{going:?}");
        assert_eq!(going[0]["op"], "unadvertise");
        let gone: Vec<u64> = going[0]["channelIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_u64().unwrap())
            .collect();
        for topic in [
            "room/presence",
            "camera/jpeg",
            "ears/sudden",
            "ears/level",
            "ears/classes",
        ] {
            let id = u64::from(open.id_of(topic).unwrap());
            assert!(gone.contains(&id), "{topic}");
        }
        let back = private.changes(&open);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0]["op"], "advertise");
        assert!(names(&back[0]).contains(&"camera/jpeg".to_owned()));
        // Nothing changed, nothing told.
        assert!(open.changes(&open.clone()).is_empty());
    }

    #[test]
    fn a_grant_that_goes_takes_its_channels_away_and_a_service_needs_its_grant() {
        let allow = Allow::built_in();
        let with = Channels::read(allow, &grants(&["body"]), false);
        let without = Channels::read(allow, &grants(&[]), false);
        let told = with.changes(&without);
        assert_eq!(told[0]["op"], "unadvertise");
        assert!(with.id_of("body/joint_states").is_some());
        assert!(without.id_of("body/joint_states").is_none());
        let (none, told) = services(allow, &grants(&[]));
        assert!(none.is_empty());
        assert_eq!(told, wire::advertise_services(&[]));
        let (some, told) = services(allow, &grants(&["speak", "body"]));
        let held: Vec<&str> = some.iter().map(|(_, name)| name.as_str()).collect();
        assert!(
            held.contains(&"voice/say") && held.contains(&"body/mood"),
            "{held:?}"
        );
        assert!(!held.contains(&"think/fast"), "{held:?}");
        assert_eq!(told["op"], "advertiseServices");
    }
}
