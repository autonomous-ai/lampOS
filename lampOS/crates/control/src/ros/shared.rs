//! The client namespaces as they are read (docs/ros-door.md, "What is
//! listed"): `demo/...` by every `ros` connection, `app/<id>/...` by the
//! pairing `<id>` alone. What a pairing may read is what it may write
//! (`Allow::may_publish`), and nothing else decides it.
//!
//! A topic is listed while some connection advertises it, or while the bus
//! keeps an unexpired value of it (a `latest` topic's).
use super::allow::{Allow, Kind, Topic};
use super::feeds::{RuleKind, TopicRule};
use super::publish::{CLIENT_TYPE, Publish};
use lamp_bus::Bus;
use std::collections::BTreeMap;
use std::path::Path;

/// The first channel id of a client-namespace topic, clear of the
/// allow-list's places.
pub const FIRST_ID: u32 = 1000;

fn kind_of(kind: lamp_bus::Kind) -> Kind {
    match kind {
        lamp_bus::Kind::Latest => Kind::Latest,
        _ => Kind::Event,
    }
}

/// A listed topic: as the bus declares it, else as it was advertised.
fn topic(bus: &Bus, name: &str, advertised: Kind) -> Topic {
    let declared = bus.declaration(name).ok().flatten();
    let (type_name, kind) = declared.map_or_else(
        || (CLIENT_TYPE.to_owned(), advertised),
        |declared| (declared.type_name, kind_of(declared.kind)),
    );
    Topic {
        name: name.to_owned(),
        type_name,
        kind,
        grant: None,
        max_hz: 0,
        sensor: false,
        repeat: None,
    }
}

/// The names under `directory` that keep a value, each as `name`/...
fn kept(directory: &Path, name: &str, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(part) = entry.file_name().into_string() else {
            continue;
        };
        // The bus's own folders hold no topic.
        if matches!(part.as_str(), "subs" | "pubs") || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let name = format!("{name}/{part}");
        if entry.path().join("latest").is_file() {
            found.push(name.clone());
        }
        // A topic's name is 96 bytes at most, so the folders end.
        if name.len() < lamp_bus::MOST_TOPIC_BYTES {
            kept(&entry.path(), &name, found);
        }
    }
}

/// The client-namespace topics the pairing `client` may read now, by name.
pub fn read(allow: &Allow, bus: &Bus, publish: &Publish, client: &str) -> Vec<Topic> {
    let mut listed = BTreeMap::new();
    for (name, kind) in publish.held() {
        if allow.may_publish(client, &name) {
            listed.insert(name.clone(), topic(bus, &name, kind_of(kind)));
        }
    }
    let mut names = Vec::new();
    for space in ["demo".to_owned(), format!("app/{client}")] {
        kept(&bus.root().join(&space), &space, &mut names);
    }
    for name in names {
        let value = allow.may_publish(client, &name)
            && !listed.contains_key(&name)
            && matches!(bus.latest(&name), Ok(Some(value)) if !value.expired);
        if value {
            listed.insert(name.clone(), topic(bus, &name, Kind::Latest));
        }
    }
    listed.into_values().collect()
}

/// A listed client-namespace topic as its feed reads it: no rate of its own
/// (its writers have theirs) and no sensor.
pub fn rule(topic: &Topic) -> TopicRule {
    TopicRule {
        name: topic.name.clone(),
        type_: topic.type_name.clone(),
        kind: match topic.kind {
            Kind::Latest => RuleKind::Latest,
            Kind::Event => RuleKind::Event,
        },
        grant: String::new(),
        max_hz: 0.0,
        sensor: false,
        repeat_s: None,
    }
}
