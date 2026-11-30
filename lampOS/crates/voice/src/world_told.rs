//! What the lamp knows of the room now, told to the voice's second route
//! (#9152 step 2, `LAMP_VOICE_WORLD_CONTEXT`), off unless the service's
//! environment says exactly `on`.
//!
//! `lamp-world` (#9154) merges the senses into one `world/state` snapshot.
//! With the switch, each second-route turn's system message carries one
//! short "What I know now" line made from it, after the other facts
//! (`worker::facts`): how many people are here and whether they are known,
//! whether someone faces the lamp or is talking (to it, or to each other),
//! when the lamp last spoke and what that was, tasks running, the slide,
//! quiet hours and a busy room. So "how many of us are here?", "did you
//! just say something?" and "are you still working on that?" are answered
//! from what the lamp senses instead of guessed.
//!
//! Read from the bus's kept latest value as the turn's message is made: one
//! small file read, never a wait. `lamp-world` declares the snapshot good
//! for 3 s and says it once a second (`WorldState::declaration`, #9161). One
//! the bus calls expired (past its lifetime, or stamped in another boot or
//! ahead of now), one kept with no lifetime by another producer and said
//! more than [`FRESH_FOR_MS`] ago, or none at all says nothing, so the
//! message is byte for byte as before. The line is bounded ([`MOST_WORDS`]) and carries counts and
//! states only: never a name (the known person's name keeps its own gated
//! line, `LAMP_SECOND_FACE_NAME`), a face id, a picture or anyone's words.
//!
//! The snapshot is read leniently ([`WorldView::from_json`]): a field
//! `lamp-world` doesn't send, or sends as another kind, is simply not told.
use serde_json::Value;

/// Where the second worker reads whether the room is told. `on` only.
pub const ENVIRONMENT: &str = "LAMP_VOICE_WORLD_CONTEXT";

/// The topic `lamp-world` keeps the snapshot on (#9154).
pub const TOPIC: &str = "world/state";

/// The most words the line may have.
pub const MOST_WORDS: usize = 120;

/// Whether the switch is on in this process's environment.
pub fn on_from_environment() -> bool {
    on(std::env::var(ENVIRONMENT).ok().as_deref())
}

fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// How long a snapshot kept with no lifetime is told after it was said: the
/// 3 s `lamp-world` declares for its own (#9161).
pub const FRESH_FOR_MS: u64 = 3_000;

/// The fields of `world/state` this line reads, each optional: counts,
/// times and states, as `lamp_msgs::WorldState` (#9154) names them.
/// Anything else in the snapshot is passed over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldView {
    pub people_in_view: Option<u32>,
    pub known_in_view: Option<u32>,
    /// Faces in view turned to the lamp, as a count.
    pub facing_lamp: Option<u32>,
    pub someone_talking: Option<bool>,
    pub talking_to: Option<String>,
    pub voices_recent: Option<u32>,
    pub lamp_last_spoke_ms_ago: Option<u64>,
    pub lamp_last_spoke_kind: Option<String>,
    pub conversation_open: Option<bool>,
    pub tasks_running: Option<u32>,
    pub privacy: Option<String>,
    pub quiet_hours: Option<bool>,
    pub room: Option<String>,
}

impl WorldView {
    /// The view of a snapshot's JSON, each field read on its own: one of
    /// another kind than this line reads is not told, and the rest still
    /// are. A count may come as a yes or no (one or none).
    pub fn from_json(snapshot: &Value) -> Self {
        let count = |key: &str| {
            snapshot
                .get(key)
                .and_then(|value| value.as_u64().or_else(|| value.as_bool().map(u64::from)))
                .and_then(|count| u32::try_from(count).ok())
        };
        let flag = |key: &str| snapshot.get(key).and_then(Value::as_bool);
        let word = |key: &str| snapshot.get(key).and_then(Value::as_str).map(str::to_owned);
        Self {
            people_in_view: count("people_in_view"),
            known_in_view: count("known_in_view"),
            facing_lamp: count("facing_lamp"),
            someone_talking: flag("someone_talking"),
            talking_to: word("talking_to"),
            voices_recent: count("voices_recent"),
            lamp_last_spoke_ms_ago: snapshot
                .get("lamp_last_spoke_ms_ago")
                .and_then(Value::as_u64),
            lamp_last_spoke_kind: word("lamp_last_spoke_kind"),
            conversation_open: flag("conversation_open"),
            tasks_running: count("tasks_running"),
            privacy: word("privacy"),
            quiet_hours: flag("quiet_hours"),
            room: word("room"),
        }
    }
}

/// "8 s ago", "3 min ago", "2 h ago": how long ago, said shortly.
fn ago(ms: u64) -> String {
    let seconds = ms / 1_000;
    if seconds < 60 {
        format!("{seconds} s ago")
    } else if seconds < 3_600 {
        format!("{} min ago", seconds / 60)
    } else {
        format!("{} h ago", seconds / 3_600)
    }
}

/// What the lamp's last words were, by a kind it knows; anything else is
/// not told.
fn spoke_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "answer" => Some("an answer"),
        "reminder" => Some("a reminder"),
        "greeting" => Some("a greeting"),
        "other" => Some("something of its own"),
        _ => None,
    }
}

/// The line for `view`, or nothing when it says nothing worth telling.
pub fn line(view: &WorldView) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(people) = view.people_in_view {
        let known = view.known_in_view.unwrap_or(0).min(people);
        let mut said = match people {
            0 => "nobody is in view".to_owned(),
            1 => "1 person is in view".to_owned(),
            n => format!("{n} people are in view"),
        };
        if people > 0 && view.known_in_view.is_some() {
            said += &match (known, people) {
                (0, _) => ", not known to you".to_owned(),
                (k, p) if k == p => {
                    if p == 1 {
                        ", known to you".to_owned()
                    } else {
                        ", all known to you".to_owned()
                    }
                }
                (k, _) => format!(", {k} known to you"),
            };
        }
        match view.facing_lamp.unwrap_or(0).min(people) {
            0 => {}
            facing if facing == people && people == 1 => said += ", facing you",
            facing if facing == people => said += ", all facing you",
            facing => said += &format!(", {facing} facing you"),
        }
        parts.push(said);
    }
    if view.someone_talking == Some(true) {
        parts.push(
            match view.talking_to.as_deref() {
                Some("lamp") => "someone is talking to you",
                Some("each_other") => "people are talking to each other, not to you",
                _ => "someone is talking",
            }
            .to_owned(),
        );
    }
    if let Some(voices) = view.voices_recent.filter(|v| *v >= 2) {
        parts.push(format!("{voices} different voices in the last minute"));
    }
    if let Some(ms) = view.lamp_last_spoke_ms_ago {
        let what = view
            .lamp_last_spoke_kind
            .as_deref()
            .and_then(spoke_kind)
            .map(|kind| format!(", {kind}"))
            .unwrap_or_default();
        parts.push(format!("you last spoke {}{what}", ago(ms)));
    }
    if let Some(tasks) = view.tasks_running.filter(|t| *t > 0) {
        parts.push(if tasks == 1 {
            "1 task of yours is running".to_owned()
        } else {
            format!("{tasks} tasks of yours are running")
        });
    }
    match view.privacy.as_deref() {
        Some("closed") => parts.push("your privacy slide is closed".to_owned()),
        Some("unknown") => parts.push("your privacy slide's state is not known".to_owned()),
        _ => {}
    }
    if view.quiet_hours == Some(true) {
        parts.push("it is quiet hours".to_owned());
    }
    if view.room.as_deref() == Some("busy") {
        parts.push("the room is busy".to_owned());
    }
    if parts.is_empty() {
        return None;
    }
    let line = format!("What you know of the room now: {}.", parts.join("; "));
    // Bounded: a line over MOST_WORDS keeps its first parts.
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() <= MOST_WORDS {
        return Some(line);
    }
    let mut kept = words[..MOST_WORDS].join(" ");
    kept.push('.');
    Some(kept)
}

/// The line for the snapshot `world/state` keeps on `bus` now; nothing
/// when there is none, the bus calls it expired (whether or not it was
/// kept with a lifetime), or it was kept with none and said more than
/// [`FRESH_FOR_MS`] ago by the wall clock.
pub fn now(bus: &lamp_bus::Bus) -> Option<String> {
    let message = bus.latest(TOPIC).ok().flatten()?;
    if message.expired {
        return None;
    }
    if message.header.expires_ms.is_none() && !fresh_at(message.header.at_unix_ms, unix_ms_now()) {
        return None;
    }
    line(&WorldView::from_json(&message.parse::<Value>().ok()?))
}

/// Whether a snapshot said at `said_unix_ms` is still to be told at
/// `now_unix_ms`: at most [`FRESH_FOR_MS`] old, and not from more than a
/// second ahead.
fn fresh_at(said_unix_ms: u64, now_unix_ms: u64) -> bool {
    now_unix_ms.saturating_sub(said_unix_ms) <= FRESH_FOR_MS
        && said_unix_ms <= now_unix_ms.saturating_add(1_000)
}

fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// [`now`] as the second route's system message carries it, after the
/// other facts: empty with the switch off (no bus given) or nothing to
/// tell, so the message is byte for byte as before.
pub fn fact(bus: Option<&lamp_bus::Bus>) -> String {
    bus.and_then(now)
        .map_or(String::new(), |line| format!("\n\n{line}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_on_turns_it_on() {
        assert!(on(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON")] {
            assert!(!on(value), "{value:?}");
        }
    }

    fn one_known_at_the_desk() -> WorldView {
        WorldView {
            people_in_view: Some(1),
            known_in_view: Some(1),
            facing_lamp: Some(1),
            someone_talking: Some(false),
            lamp_last_spoke_ms_ago: Some(8_000),
            lamp_last_spoke_kind: Some("answer".into()),
            tasks_running: Some(1),
            privacy: Some("open".into()),
            quiet_hours: Some(false),
            room: Some("quiet".into()),
            ..WorldView::default()
        }
    }

    #[test]
    fn one_known_person_at_the_desk_is_told_shortly() {
        assert_eq!(
            line(&one_known_at_the_desk()).unwrap(),
            "What you know of the room now: 1 person is in view, known to you, facing you; you last spoke 8 s ago, an answer; 1 task of yours is running."
        );
    }

    #[test]
    fn two_people_talking_to_each_other_after_a_reminder() {
        let view = WorldView {
            people_in_view: Some(2),
            known_in_view: Some(1),
            someone_talking: Some(true),
            talking_to: Some("each_other".into()),
            voices_recent: Some(2),
            lamp_last_spoke_ms_ago: Some(200_000),
            lamp_last_spoke_kind: Some("reminder".into()),
            room: Some("busy".into()),
            ..WorldView::default()
        };
        assert_eq!(
            line(&view).unwrap(),
            "What you know of the room now: 2 people are in view, 1 known to you; people are talking to each other, not to you; 2 different voices in the last minute; you last spoke 3 min ago, a reminder; the room is busy."
        );
    }

    #[test]
    fn a_closed_or_unknown_slide_is_told_never_guessed_open() {
        let closed = WorldView {
            privacy: Some("closed".into()),
            ..WorldView::default()
        };
        assert!(line(&closed).unwrap().contains("privacy slide is closed"));
        let unknown = WorldView {
            privacy: Some("unknown".into()),
            ..WorldView::default()
        };
        assert!(line(&unknown).unwrap().contains("not known"));
        let open = WorldView {
            privacy: Some("open".into()),
            ..WorldView::default()
        };
        assert_eq!(line(&open), None);
    }

    /// Nothing worth telling says nothing: the message stays as before.
    #[test]
    fn an_empty_snapshot_says_nothing() {
        assert_eq!(line(&WorldView::default()), None);
        assert_eq!(fact(None), "");
    }

    /// The line never carries a string the snapshot sent, other than the
    /// few states it maps to its own words: a name, a face id or anyone's
    /// words put in any field never reach the model.
    #[test]
    fn no_string_from_the_snapshot_reaches_the_line() {
        let canary = "Pippa said meet me at noon f-0042";
        let view = WorldView::from_json(&serde_json::json!({
            "people_in_view": 1,
            "known_in_view": 1,
            "known_name": canary,
            "face_ids": [canary],
            "heard": canary,
            "talking_to": canary,
            "someone_talking": true,
            "lamp_last_spoke_ms_ago": 5000,
            "lamp_last_spoke_kind": canary,
            "privacy": canary,
            "room": canary,
            "facing_lamp": canary,
            "tasks_running": canary,
        }));
        let told = line(&view).unwrap();
        for word in ["Pippa", "noon", "f-0042", "meet"] {
            assert!(!told.contains(word), "{told}");
        }
        assert!(told.contains("someone is talking"));
    }

    #[test]
    fn the_line_is_bounded() {
        let view = WorldView {
            people_in_view: Some(9),
            known_in_view: Some(3),
            facing_lamp: Some(4),
            someone_talking: Some(true),
            talking_to: Some("each_other".into()),
            voices_recent: Some(7),
            lamp_last_spoke_ms_ago: Some(30_000),
            lamp_last_spoke_kind: Some("greeting".into()),
            conversation_open: Some(true),
            tasks_running: Some(3),
            privacy: Some("unknown".into()),
            quiet_hours: Some(true),
            room: Some("busy".into()),
        };
        let told = line(&view).unwrap();
        assert!(told.split_whitespace().count() <= MOST_WORDS, "{told}");
    }

    struct Root(std::path::PathBuf);
    impl Root {
        fn new(name: &str) -> Self {
            let root = std::path::PathBuf::from(format!("/tmp/wt-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `lamp-world`'s own snapshot, every field as `lamp_msgs::WorldState`
    /// (#9154) sends it: told as the one person at the desk.
    #[test]
    fn lamp_worlds_snapshot_is_read_as_it_sends_it() {
        let snapshot = serde_json::json!({
            "people_in_view": 1, "known_in_view": 1, "facing_lamp": 1,
            "someone_talking": false, "talking_to": "unknown", "voices_recent": 1,
            "lamp_last_spoke_ms_ago": 8000, "lamp_last_spoke_kind": "answer",
            "conversation_open": true, "window_left_ms": 12000, "tasks_running": 1,
            "privacy": "open", "muted": false, "quiet_hours": false, "room": "quiet",
            "at_ms": 123456, "seq": 9,
        });
        assert_eq!(
            line(&WorldView::from_json(&snapshot)).unwrap(),
            "What you know of the room now: 1 person is in view, known to you, facing you; you last spoke 8 s ago, an answer; 1 task of yours is running."
        );
        let two = serde_json::json!({"people_in_view": 3, "facing_lamp": 2});
        assert_eq!(
            line(&WorldView::from_json(&two)).unwrap(),
            "What you know of the room now: 3 people are in view, 2 facing you."
        );
    }

    /// A snapshot with no lifetime is told for 3 s after it was said, and
    /// never one from more than a second ahead.
    #[test]
    fn a_snapshot_with_no_lifetime_is_told_while_fresh() {
        assert!(fresh_at(1_000, 1_000));
        assert!(fresh_at(1_000, 4_000));
        assert!(!fresh_at(1_000, 4_001));
        assert!(fresh_at(5_000, 4_000));
        assert!(!fresh_at(5_001, 4_000));
    }

    /// A snapshot the bus calls expired is never told, however fresh the
    /// wall clock says it is: here one kept with no lifetime but stamped in
    /// another boot (Reviewer-four's P3 on #9164). Read in its own boot,
    /// the same snapshot is told.
    #[test]
    fn an_expired_snapshot_is_never_told() {
        let root = Root::new("expired");
        let boot_a = lamp_bus::Bus::new(&root.0).unwrap().boot_id(Some("boot-a"));
        let mut world = boot_a
            .publisher(TOPIC, lamp_bus::Kind::Latest, "world")
            .unwrap();
        assert!(world.stamp_monotonic_clock());
        world
            .publish_json(
                lamp_ipc::monotonic_us(),
                &serde_json::json!({"people_in_view": 1}),
            )
            .unwrap();
        assert_eq!(
            now(&boot_a).as_deref(),
            Some("What you know of the room now: 1 person is in view.")
        );
        let boot_b = lamp_bus::Bus::new(&root.0).unwrap().boot_id(Some("boot-b"));
        let kept = boot_b.latest(TOPIC).unwrap().unwrap();
        assert!(kept.expired && kept.header.expires_ms.is_none());
        assert!(fresh_at(kept.header.at_unix_ms, unix_ms_now()));
        assert_eq!(now(&boot_b), None);
    }

    /// Read from the bus's kept value: told while it lasts, nothing once it
    /// has expired; kept with no lifetime, told while fresh.
    #[test]
    fn read_from_the_bus_while_it_lasts() {
        let root = Root::new("bus");
        let bus = lamp_bus::Bus::new(&root.0).unwrap();
        assert_eq!(now(&bus), None);
        let mut world = bus
            .publisher(TOPIC, lamp_bus::Kind::Latest, "world")
            .unwrap();
        world.expires_after(Some(Duration::from_secs(3)));
        world
            .publish_json(
                lamp_ipc::monotonic_us(),
                &serde_json::json!({
                    "people_in_view": 1, "known_in_view": 0, "tasks_running": 0,
                }),
            )
            .unwrap();
        assert_eq!(
            fact(Some(&bus)),
            "\n\nWhat you know of the room now: 1 person is in view, not known to you."
        );
        let mut forever = bus
            .publisher(TOPIC, lamp_bus::Kind::Latest, "world")
            .unwrap();
        forever
            .publish_json(
                lamp_ipc::monotonic_us(),
                &serde_json::json!({"people_in_view": 2}),
            )
            .unwrap();
        assert_eq!(
            now(&bus).as_deref(),
            Some("What you know of the room now: 2 people are in view.")
        );
    }
}
