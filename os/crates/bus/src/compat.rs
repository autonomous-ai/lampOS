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

/// Whether declarations under `root` are written with the old names, as on
/// the installed products' shared bus, which a published release may read.
pub(crate) fn shared_with_releases(root: &std::path::Path) -> bool {
    use std::path::Path;
    if root == Path::new(crate::DEFAULT_ROOT) || root == Path::new("/run/lampos-bus") {
        return true;
    }
    #[cfg(any(test, feature = "test-seam"))]
    if shared_for_test(root) {
        return true;
    }
    false
}

/// The type a message's header names on `root`: the current name, but the
/// old one on a root a test shares with a published release, whose reader
/// drops a message that names another type than it expects. On a lamp every
/// program on one bus comes from one release, so no product root needs it.
pub(crate) fn header_type(root: &std::path::Path, name: &str) -> String {
    #[cfg(any(test, feature = "test-seam"))]
    if shared_for_test(root) {
        return schema_for(name, false).into_owned();
    }
    let _ = root;
    name.to_owned()
}

#[cfg(any(test, feature = "test-seam"))]
fn shared_for_test(root: &std::path::Path) -> bool {
    SHARED_FOR_TEST
        .lock()
        .is_ok_and(|roots| roots.iter().any(|shared| shared == root))
}

/// Bus roots a test runs a published release on, written as the installed
/// shared bus is ([`share_with_releases_for_test`]).
#[cfg(any(test, feature = "test-seam"))]
static SHARED_FOR_TEST: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

/// A test that runs a published release on its own bus root has this
/// process speak to it as that release does: its declarations written as on
/// the installed shared bus, and its messages' headers naming the old types. Only with the `test-seam`
/// feature, which only tests turn on: no part's build has it.
#[cfg(any(test, feature = "test-seam"))]
pub fn share_with_releases_for_test(root: &std::path::Path) {
    if let Ok(mut roots) = SHARED_FOR_TEST.lock() {
        roots.push(root.to_path_buf());
    }
}

pub(crate) fn normalize(name: &mut String) {
    match schema_for(name, native_robot()) {
        Cow::Owned(value) => *name = value,
        Cow::Borrowed(value) if value != name => *name = value.to_owned(),
        _ => {}
    }
}
