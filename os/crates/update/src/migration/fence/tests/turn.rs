//! Case 8. Drive the production wait and first-stop check on a simulated
//! monotonic clock. The manager records every request, including triggers.
use super::*;
use crate::{
    quiet::{Heard, QUIET},
    world::{Clock, Ears},
};
use pai_msgs::{Voice, VoiceMute};
use std::{cell::Cell, time::Duration};

#[derive(Default)]
struct Time {
    ms: Cell<u64>,
}
impl Clock for Time {
    fn now_ms(&self) -> u64 {
        self.ms.get()
    }
}

struct Feed<'a>(&'a Time, Box<dyn Fn(u64) -> Vec<Heard>>);
impl Ears for Feed<'_> {
    fn listen(&mut self, wait: Duration) -> Vec<Heard> {
        self.0.ms.set(self.0.now_ms() + wait.as_millis() as u64);
        (self.1)(self.0.now_ms())
    }
    fn health(&mut self) -> Option<pai_msgs::Health> {
        unreachable!()
    }
}

fn product() -> (tempfile::TempDir, Fence, Manager) {
    let (tmp, fence) = templates();
    let mut pairs = fence.aliases;
    pairs.insert("lampos.target".into(), "pai.target".into());
    for part in ["voice.service", "schedule.service", "skills-manage.socket"] {
        pairs.insert(format!("lamp-{part}"), format!("pai-{part}"));
    }
    let mut manager = Manager::default();
    manager.started.push(VOICE.into());
    manager.inventories.push_back(
        "lamp-app@case8.service loaded active running\nlamp-skills-manage@1.service loaded activating start".into(),
    );
    (tmp, Fence::new(&fence.root, 17, &pairs).unwrap(), manager)
}

#[test]
fn no_stop_during_a_turn_even_when_it_begins_after_admission() {
    for turn in [Voice::Listening, Voice::Thinking, Voice::Speaking] {
        let (_tmp, fence, mut manager) = product();
        let clock = Time::default();
        let mut feed = Feed(
            &clock,
            Box::new(move |ms| {
                vec![Heard::State(if ms >= 60_000 {
                    turn
                } else {
                    Voice::Resting
                })]
            }),
        );
        let mut watch = Boundary::wait(&mut feed, &clock, &mut manager, QUIET, None).unwrap();
        assert_eq!(clock.now_ms(), 45_000);
        // The last approval and reload can consume the rest of the minute.
        clock.ms.set(60_000);
        let why = fence
            .prepare_with(0, &mut manager, Some(&mut watch))
            .unwrap_err();
        assert!(why.starts_with("the voice is"), "{why}");
        assert!(manager.stops.is_empty(), "{:?}", manager.stops);
        fence.cancel_before_copy(&mut manager).unwrap();
    }
}

#[test]
fn fresh_speech_restarts_the_full_wait_then_voice_is_first() {
    let (_tmp, fence, mut manager) = product();
    let clock = Time::default();
    let mut feed = Feed(
        &clock,
        Box::new(|ms| match ms {
            1_000 => vec![Heard::State(Voice::Listening)],
            2_000 => vec![Heard::State(Voice::Thinking)],
            3_000 => vec![Heard::State(Voice::Speaking)],
            45_000 => vec![Heard::State(Voice::Resting), Heard::Speech],
            _ => vec![Heard::State(Voice::Resting)],
        }),
    );
    let mut watch = Boundary::wait(&mut feed, &clock, &mut manager, QUIET * 2, None).unwrap();
    assert_eq!(clock.now_ms(), 90_000);
    assert!(manager.stops.is_empty());
    fence
        .stop_both(&mut manager, false, Some(&mut watch))
        .unwrap();
    assert_eq!(manager.stops[0], VOICE);
    assert_eq!(manager.stops.iter().filter(|s| *s == VOICE).count(), 1);
    for name in [
        "lampos.target",
        "lamp-app@case8.service",
        "lamp-skills-manage@1.service",
        "lamp-schedule.service",
    ] {
        assert!(manager.stops.iter().any(|s| s == name), "{name}");
    }
}

#[test]
fn busy_stale_and_unseen_voice_time_out_without_stopping_anything() {
    for events in [
        (|_| vec![Heard::State(Voice::Speaking)]) as fn(u64) -> Vec<Heard>,
        |ms| {
            if ms <= 40_000 {
                vec![Heard::State(Voice::Resting)]
            } else {
                vec![]
            }
        },
        |_| vec![],
    ] {
        let (_tmp, fence, mut manager) = product();
        let clock = Time::default();
        let mut feed = Feed(&clock, Box::new(events));
        let why = Boundary::wait(&mut feed, &clock, &mut manager, QUIET, None)
            .err()
            .unwrap();
        assert!(why.starts_with("no quiet moment in 45 s"));
        assert_eq!(clock.now_ms(), 45_000);
        assert!(manager.stops.is_empty());
        assert!(fence.released().unwrap());
    }
}

#[test]
fn physical_privacy_and_mute_are_quiet_unless_in_a_turn() {
    for event in [
        Heard::Slide { closed: true },
        Heard::Mute(VoiceMute {
            muted: true,
            reason: None,
            muted_by: None,
            control: false,
            hears_name: false,
        }),
    ] {
        let (_tmp, _fence, mut manager) = product();
        let clock = Time::default();
        let mut feed = Feed(&clock, Box::new(move |_| vec![event]));
        assert!(Boundary::wait(&mut feed, &clock, &mut manager, QUIET, None).is_ok());
        assert_eq!(clock.now_ms(), 1000);
        feed.1 = Box::new(move |_| vec![event, Heard::State(Voice::Listening)]);
        assert!(Boundary::wait(&mut feed, &clock, &mut manager, QUIET, None).is_err());
        assert!(manager.stops.is_empty());
    }
}

#[test]
fn a_stopped_voice_must_still_be_stopped_or_quiet_after_reload() {
    let (_tmp, fence, mut manager) = product();
    manager.started.clear();
    let clock = Time::default();
    let mut feed = Feed(&clock, Box::new(|_| vec![Heard::State(Voice::Speaking)]));
    let mut watch = Boundary::wait(&mut feed, &clock, &mut manager, QUIET, None).unwrap();
    assert_eq!(clock.now_ms(), 0);
    manager.started.push(VOICE.into());
    assert!(
        fence
            .prepare_with(0, &mut manager, Some(&mut watch))
            .is_err()
    );
    assert!(manager.stops.is_empty());
}

#[test]
fn installed_voice_state_from_both_legacy_releases_reaches_the_wait() {
    use crate::world::{BusEars, Monotonic};
    use pai_msgs::VoiceState;
    let tmp = tempfile::Builder::new()
        .prefix("mv-")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = pai_bus::Bus::new(tmp.path()).unwrap();
    let mut state = bus
        .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
        .unwrap();
    state
        .publish_json(
            1,
            &VoiceState {
                state: Voice::Speaking,
            },
        )
        .unwrap();
    // 21233 and 21434 use the same topic, type spelling and JSON payload.
    for name in ["declaration", "latest"] {
        let path = tmp.path().join(VoiceState::TOPIC).join(name);
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("pai_msgs/VoiceState", "lamp_msgs/VoiceState");
        assert!(text.contains("lamp_msgs/VoiceState"));
        fs::write(path, text).unwrap();
    }
    let mut ears = BusEars::named(tmp.path(), "migration", &mut |why| panic!("{why}"));
    let mut manager = Manager::default();
    manager.started.push(VOICE.into());
    let clock = Monotonic::default();
    let why = Boundary::wait(
        &mut ears,
        &clock,
        &mut manager,
        Duration::from_secs(1),
        None,
    )
    .err()
    .unwrap();
    assert!(why.contains("voice is speaking"), "{why}");
    assert!(manager.stops.is_empty());
}
