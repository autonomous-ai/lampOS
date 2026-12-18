//! Latest gaze and mood targets. Only the body applies them, under the
//! same arbitration, stillness and lease rules as the datagram inputs.

use crate::{
    gaze::{Seen, Sight},
    gesture::Mood,
};
use pai_bus::{Bus, Declaration, Header, Kind, Message, Now, StampClock, Subscriber, Writer};
use pai_msgs::body_command;
use serde::{Deserialize, Serialize};
use std::{
    io,
    time::{Duration, Instant},
};

// The Connect SDK bridge is started only in developer mode. Its clients
// may publish both targets, but only the bridge itself has this identity.
const BRIDGE: Writer = Writer::new("pai-bridge.service", "pai");
/// pai-skills as it runs on a lamp: the one sender of a skill's look and
/// mood it takes (`pai-skills` reads it to know whether it is named so).
pub const SKILLS: Writer = Writer::new("pai-skills.service", "pai");
/// The senders `body/gaze_command` is taken from (pai-skills tests its look
/// against this very list).
pub const GAZE: &[Writer] = &[Writer::new("pai-eyes.service", "pai"), SKILLS, BRIDGE];
const MOOD: &[Writer] = &[Writer::new("pai-voice.service", "root"), SKILLS, BRIDGE];

/// The bus tolerates 50 ms of skew. Commands must still be within their
/// own lifetime at intake, on the clock selected by the bus.
fn fresh(header: &Header, now: Now<'_>) -> bool {
    let Some(lifetime @ 1..=body_command::MAX_AGE_MS) = header.expires_ms else {
        return false;
    };
    match header.stamp_clock(&now) {
        StampClock::Monotonic => now
            .monotonic_us
            .checked_sub(header.at_us)
            .is_some_and(|age| age <= lifetime * 1_000),
        StampClock::Wall => now
            .unix_ms
            .checked_sub(header.at_unix_ms)
            .is_some_and(|age| age <= lifetime),
        StampClock::OtherBoot => false,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MoodCommand {
    pub mood: Mood,
    pub level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toward: Option<f32>,
}

impl MoodCommand {
    pub const TOPIC: &'static str = body_command::MOOD_TOPIC;
    pub const TYPE: &'static str = body_command::MOOD_TYPE;

    pub fn declaration() -> Declaration {
        body_command::mood()
    }

    pub fn reading_toward(self) -> Option<f32> {
        self.toward
            .filter(|x| self.mood == Mood::Reading && x.abs() <= 1.0)
    }
}

impl Seen {
    pub const TOPIC: &'static str = body_command::GAZE_TOPIC;
    pub const TYPE: &'static str = body_command::GAZE_TYPE;

    pub fn declaration() -> Declaration {
        body_command::gaze()
    }
}

pub struct Targets<T> {
    input: Subscriber,
    expected: &'static str,
    decode: fn(&Message) -> Option<T>,
}

impl Targets<MoodCommand> {
    pub fn moods(bus: &Bus) -> io::Result<Self> {
        Self::on(bus, MoodCommand::TOPIC, MoodCommand::TYPE, MOOD, |m| {
            m.parse().ok()
        })
    }
}

impl Targets<Seen> {
    pub fn gaze(bus: &Bus) -> io::Result<Self> {
        // Only explicit null releases a look. A missing field is malformed.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Command {
            #[serde(deserialize_with = "Deserialize::deserialize")]
            face: Option<Sight>,
        }
        Self::on(bus, Seen::TOPIC, Seen::TYPE, GAZE, |m| {
            let Command { face } = m.parse().ok()?;
            Some(Seen { face })
        })
    }
}

impl<T> Targets<T> {
    fn on(
        bus: &Bus,
        topic: &str,
        expected: &'static str,
        writers: &'static [Writer],
        decode: fn(&Message) -> Option<T>,
    ) -> io::Result<Self> {
        // Checked subscriptions never read the unauthenticated retained file.
        let input = bus.subscribe_from(topic, crate::ask::SOURCE, expected, writers)?;
        Ok(Self {
            input,
            expected,
            decode,
        })
    }

    /// At most one sample per step: the newest of what is already queued.
    pub fn newest(&mut self) -> Option<T> {
        self.newest_before(Instant::now() + Duration::from_micros(500), 32)
    }

    /// What is already queued is read whatever the clock says, so a thread
    /// preempted here does not return an older sample while a newer one
    /// waits. These reads run on the 20 ms servo loop, so `most` bounds
    /// them, rejected traffic included. `deadline` bounds only the look for
    /// what arrived while the queue was read.
    fn newest_before(&mut self, deadline: Instant, most: usize) -> Option<T> {
        let mut target = None;
        let mut left = most;
        while let Ok(Some(message)) = self.input.recv_queued(&mut left) {
            target = self.accept(&message).or(target);
        }
        for _ in 0..left {
            let Ok(Some(message)) = self.input.recv_with_deadline(Duration::ZERO, deadline) else {
                break;
            };
            target = self.accept(&message).or(target);
        }
        target
    }

    fn accept(&self, message: &Message) -> Option<T> {
        let h = &message.header;
        let wanted = h.kind == Kind::Latest
            && h.type_name.as_deref() == Some(self.expected)
            && fresh(h, self.input.now())
            && message.payload.len() <= 512;
        wanted.then(|| (self.decode)(message)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            Self(PathBuf::from(format!(
                "/tmp/lbt-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // The host need not have a lampos account. Substitute root for that
    // account only in the fixture, after checking the actual subscription.
    fn fixture<T>(bus: &Bus, mut targets: Targets<T>, unit: &'static str, uid: u32) -> Targets<T> {
        const TEST_GAZE: &[Writer] = &[
            Writer::new(GAZE[0].unit, "root"),
            Writer::new(GAZE[1].unit, "root"),
            Writer::new(GAZE[2].unit, "root"),
        ];
        let writers = targets.input.writers().unwrap();
        let listed = if targets.input.topic() == Seen::TOPIC {
            assert_eq!(
                writers,
                &[
                    Writer::new("pai-eyes.service", "pai"),
                    Writer::new("pai-skills.service", "pai"),
                    Writer::new("pai-bridge.service", "pai"),
                ]
            );
            TEST_GAZE
        } else {
            assert_eq!(
                writers,
                &[
                    Writer::new("pai-voice.service", "root"),
                    Writer::new("pai-skills.service", "pai"),
                    Writer::new("pai-bridge.service", "pai"),
                ]
            );
            MOOD
        };
        targets.input = bus
            .subscribe_from_naming(
                targets.input.topic(),
                "fixture",
                targets.expected,
                listed,
                Box::new(move |_| {
                    Some(pai_bus::caller::Caller {
                        unit: Some(unit.into()),
                        uid,
                        pid: std::process::id(),
                    })
                }),
            )
            .unwrap();
        targets
    }

    #[test]
    fn commands_need_the_right_unit_and_uid_even_with_a_plausible_source() {
        for (gaze_unit, mood_unit, uid) in [
            ("pai-voice.service", "pai-eyes.service", 0),
            ("pai-eyes.service", "pai-voice.service", 1),
            ("lamp-other.service", "lamp-other.service", 0),
        ] {
            let root = Scratch::new();
            let bus = Bus::new(&root.0).unwrap();
            let mut gaze = fixture(&bus, Targets::gaze(&bus).unwrap(), gaze_unit, uid);
            let mut mood = fixture(&bus, Targets::moods(&bus).unwrap(), mood_unit, uid);
            let mut eyes = bus
                .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
                .unwrap();
            let mut voice = bus
                .publisher_declared(MoodCommand::TOPIC, &MoodCommand::declaration(), "voice")
                .unwrap();
            eyes.publish_json(1, &Seen { face: None }).unwrap();
            voice
                .publish_json(1, &json!({"mood":"reading","level":0}))
                .unwrap();
            assert_eq!(gaze.newest(), None);
            assert_eq!(mood.newest(), None);
            assert_eq!((gaze.input.refused(), mood.input.refused()), (1, 1));
        }
    }

    #[test]
    fn no_sender_identity_never_falls_back_to_the_retained_file() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap();
        let mut gaze = Targets::gaze(&bus).unwrap();
        let mut eyes = bus
            .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
            .unwrap();
        eyes.publish_json(1, &Seen { face: None }).unwrap();
        assert_eq!(gaze.newest(), None);
        assert_eq!(gaze.input.refused(), 1);
        assert_eq!(gaze.newest(), None);
    }

    #[test]
    fn intake_has_no_grace_on_either_clock() {
        for age in [250_u64, 251, 275] {
            let root = Scratch::new();
            let bus = Bus::new(&root.0)
                .unwrap()
                .boot_id(Some("boot"))
                .clocks(|| 1000, || 1_000_000);
            let mut gaze = fixture(&bus, Targets::gaze(&bus).unwrap(), "pai-bridge.service", 0);
            let mut mood = fixture(&bus, Targets::moods(&bus).unwrap(), "pai-voice.service", 0);
            let earlier = Bus::new(&root.0)
                .unwrap()
                .boot_id(Some("boot"))
                .clocks(move || 1000 - age, || 0);
            let mut eyes = earlier
                .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
                .unwrap();
            // Keep wall time current so the monotonic check cannot pass
            // accidentally by using the wall time of the same sample.
            let mut voice = bus
                .publisher_declared(MoodCommand::TOPIC, &MoodCommand::declaration(), "voice")
                .unwrap();
            assert!(voice.stamp_monotonic_clock());
            eyes.publish_json(1, &Seen { face: None }).unwrap();
            voice
                .publish_json(1_000_000 - age * 1000, &json!({"mood":"reading","level":0}))
                .unwrap();
            assert_eq!(gaze.newest().is_some(), age == 250);
            assert_eq!(mood.newest().is_some(), age == 250);
        }
    }

    #[test]
    fn latest_gaze_is_one_observation_and_null_is_a_real_release() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap();
        let mut input = fixture(&bus, Targets::gaze(&bus).unwrap(), "pai-eyes.service", 0);
        let mut eyes = bus
            .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
            .unwrap();
        assert_eq!(
            bus.declaration(Seen::TOPIC).unwrap(),
            Some(Seen::declaration())
        );
        let face = Seen {
            face: Some(Sight {
                x: 0.2,
                y: -0.3,
                size: 0.4,
                turned: 0.0,
            }),
        };
        let gone = Seen { face: None };
        eyes.publish_json(1, &gone).unwrap();
        eyes.publish_json(2, &face).unwrap();
        assert_eq!(input.newest(), Some(face));
        assert_eq!(input.newest(), None);
        eyes.publish_json(3, &json!({})).unwrap();
        assert_eq!(input.newest(), None);
        eyes.publish_json(4, &gone).unwrap();
        assert_eq!(input.newest(), Some(gone));
        assert_eq!(input.newest(), None);
    }

    fn face_at(x: f32) -> Seen {
        Seen {
            face: Some(Sight {
                x,
                y: -0.3,
                size: 0.4,
                turned: 0.0,
            }),
        }
    }

    // The deadline has passed before the first read, as it has for a thread
    // that was preempted, and the bus clocks stand still: nothing here
    // depends on how long anything takes.
    #[test]
    fn two_queued_samples_give_the_newer_one_with_the_deadline_already_passed() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap().clocks(|| 1000, || 0);
        let mut input = fixture(&bus, Targets::gaze(&bus).unwrap(), "pai-eyes.service", 0);
        let mut eyes = bus
            .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
            .unwrap();
        eyes.publish_json(1, &Seen { face: None }).unwrap();
        eyes.publish_json(2, &face_at(0.2)).unwrap();
        let passed = Instant::now();
        assert_eq!(input.newest_before(passed, 32), Some(face_at(0.2)));
        assert_eq!(input.newest_before(passed, 32), None);
    }

    #[test]
    fn one_step_reads_no_more_of_the_queue_than_its_share() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap().clocks(|| 1000, || 0);
        let mut input = fixture(&bus, Targets::gaze(&bus).unwrap(), "pai-eyes.service", 0);
        let mut eyes = bus
            .publisher_declared(Seen::TOPIC, &Seen::declaration(), "eyes")
            .unwrap();
        for (at, x) in [(1, 0.1), (2, 0.2), (3, 0.3)] {
            eyes.publish_json(at, &face_at(x)).unwrap();
        }
        let passed = Instant::now();
        assert_eq!(input.newest_before(passed, 2), Some(face_at(0.2)));
        assert_eq!(input.newest_before(passed, 2), Some(face_at(0.3)));
    }

    #[test]
    fn mood_targets_only_and_no_replay_on_start_or_expiry() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap().clocks(|| 1000, || 0);
        let mut voice = bus
            .publisher_declared(MoodCommand::TOPIC, &MoodCommand::declaration(), "voice")
            .unwrap();
        let pose = MoodCommand {
            mood: Mood::Reading,
            level: 64,
            toward: Some(-0.5),
        };
        voice.publish_json(1, &pose).unwrap();
        let mut input = fixture(&bus, Targets::moods(&bus).unwrap(), "pai-voice.service", 0);
        assert_eq!(input.newest(), None);
        // Start a publisher after subscription so discovery needs no sleep.
        let mut skill = bus
            .publisher_declared(MoodCommand::TOPIC, &MoodCommand::declaration(), "skills")
            .unwrap();
        for value in [
            json!({"gesture":"nod"}),
            json!({"quiet":false}),
            json!({"mood":"speaking","level":256}),
            json!({"mood":"resting","level":0,"replace":true}),
        ] {
            skill.publish_json(2, &value).unwrap();
            assert_eq!(input.newest(), None);
        }
        skill.publish_json(3, &pose).unwrap();
        assert_eq!(input.newest(), Some(pose));
        assert_eq!(pose.reading_toward(), Some(-0.5));
        assert_eq!(input.newest(), None);
        for age in [None, Some(Duration::from_secs(2))] {
            skill.expires_after(age);
            skill.publish_json(4, &pose).unwrap();
            assert_eq!(input.newest(), None);
        }
        let earlier = Bus::new(&root.0).unwrap().clocks(|| 100, || 0);
        let mut stale = earlier
            .publisher_declared(MoodCommand::TOPIC, &MoodCommand::declaration(), "old")
            .unwrap();
        stale.publish_json(5, &pose).unwrap();
        assert_eq!(input.newest(), None);
    }

    #[test]
    fn wrong_kind_or_missing_type_cannot_command_a_body() {
        let root = Scratch::new();
        let bus = Bus::new(&root.0).unwrap();
        let mut gaze = fixture(&bus, Targets::gaze(&bus).unwrap(), "pai-eyes.service", 0);
        let mut eyes = bus
            .publisher_declared(
                Seen::TOPIC,
                &Declaration::new(Seen::TYPE, 1, Kind::Event).lasting(Duration::from_millis(100)),
                "eyes",
            )
            .unwrap();
        eyes.publish_json(1, &Seen { face: None }).unwrap();
        assert_eq!(gaze.newest(), None);
        let mut moods = fixture(&bus, Targets::moods(&bus).unwrap(), "pai-voice.service", 0);
        let mut raw = bus
            .publisher(MoodCommand::TOPIC, Kind::Latest, "raw")
            .unwrap();
        raw.expires_after(Some(Duration::from_millis(100)));
        raw.publish_json(2, &json!({"mood":"listening","level":7}))
            .unwrap();
        assert_eq!(moods.newest(), None);
    }
}
