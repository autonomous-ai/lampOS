//! One-release naming boundary. Only mapped identifiers can alias, never payloads.
use std::borrow::Cow;

include!("bridge_names.inc");

/// The integration replay changes this reference alongside the product topics.
pub fn native_robot() -> bool {
    "robot/health".starts_with("robot/")
}

/// The bridge table's pairs, each old name then its new one: the topics,
/// then the types. What the tests walk, so a pair added to the table is
/// checked without a test changing (Names goal 5, #9961).
pub fn pairs() -> (Pairs, Pairs) {
    (TOPICS, TYPES)
}

/// One column of the bridge table: each old name, then its new one.
pub type Pairs = &'static [(&'static str, &'static str)];

/// One physical topic, even if a caller speaks the other generation.
pub fn native(topic: &str) -> &str {
    topic_for(topic, native_robot())
}

pub fn topic_for(topic: &str, robot: bool) -> &str {
    for &(old, new) in TOPICS {
        if topic == old || topic == new {
            return if robot { new } else { old };
        }
    }
    topic
}

/// The messages package moves together. Other packages only move exact types.
pub fn schema_for(name: &str, robot: bool) -> Cow<'_, str> {
    for &(old, new) in TYPES {
        let (from, to) = if robot { (old, new) } else { (new, old) };
        if from.contains('/') {
            if name == from {
                return Cow::Borrowed(to);
            }
        } else if let Some((package, message)) = name.split_once('/')
            && package == from
            && !message.is_empty()
            && !message.contains('/')
        {
            return Cow::Owned(format!("{to}/{message}"));
        }
    }
    Cow::Borrowed(name)
}

pub(crate) fn normalize(name: &mut String) {
    match schema_for(name, native_robot()) {
        Cow::Owned(value) => *name = value,
        Cow::Borrowed(value) if value != name => *name = value.to_owned(),
        _ => {}
    }
}
