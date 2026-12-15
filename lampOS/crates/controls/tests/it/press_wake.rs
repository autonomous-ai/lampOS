use lamp_controls::{
    mute::MuteRecord,
    receiver::{Effects, Receiver},
};
use lamp_msgs::{
    ClockStamp, ControlFault, ControlGesture, ControlIntent, ControlSource, ControlsState, Gesture,
    HoldTier,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const START: u64 = 3_000_000;
const STEP: u64 = 100_000;
const HOLD: u64 = 2_000_000;
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Root(PathBuf);

impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "controls-press-wake-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("mute.json")
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn record(muted: bool) -> MuteRecord {
    let mut record = MuteRecord::new("boot").unwrap();
    if muted {
        record.request_mute(1_000_000);
    }
    record
}

fn state() -> ControlsState {
    ControlsState {
        privacy: None,
        stamp: ClockStamp {
            clock_id: "boot".into(),
            at_us: START,
            sequence: 0,
        },
        session_id: "first".into(),
        enabled: true,
        ready: true,
        fault: None,
        buttons: vec![],
        head_active: false,
        base_ready: false,
        base_held_us: None,
        base_tier: HoldTier::None,
        latest_stop: None,
        latest_mute: None,
        event_sequence: 0,
        rejected_inputs: 0,
        no_privacy_slide: false,
    }
}

struct Rig {
    receiver: Receiver,
    sample: ControlsState,
    now: u64,
}

impl Rig {
    fn new(muted: bool, hold_clear: bool) -> Self {
        let receiver = if hold_clear {
            Receiver::with_wake_clear(record(muted), START).unwrap()
        } else {
            Receiver::new(record(muted)).unwrap()
        };
        let mut rig = Self {
            receiver,
            sample: state(),
            now: START,
        };
        rig.tick(START);
        rig
    }

    fn tick(&mut self, at_us: u64) -> Effects {
        assert!(at_us >= self.now);
        self.now = at_us;
        self.sample.stamp.sequence += 1;
        self.sample.stamp.at_us = at_us;
        self.receiver.observe(at_us, &self.sample).unwrap()
    }

    fn through(&mut self, at_us: u64) {
        while self.now < at_us {
            self.tick((self.now + STEP).min(at_us));
        }
    }

    fn publish_hold(&mut self, pressed_us: u64, released_us: u64, published_us: u64) -> Effects {
        self.sample.event_sequence += 1;
        self.sample.latest_mute = Some(ControlGesture {
            stamp: ClockStamp {
                clock_id: "boot".into(),
                at_us: published_us,
                sequence: self.sample.event_sequence,
            },
            session_id: self.sample.session_id.clone(),
            source: ControlSource::Button,
            name: "primary".into(),
            gesture: Gesture::LongPress,
            intent: ControlIntent::SoftwareMute,
            duration_us: released_us - pressed_us,
            released_us,
            enabled: true,
        });
        self.tick(published_us)
    }

    fn hold(&mut self) -> Effects {
        let pressed = self.now + STEP;
        self.through(pressed + HOLD - STEP);
        self.publish_hold(pressed, pressed + HOLD, pressed + HOLD)
    }

    fn stop(&mut self) -> Effects {
        let at_us = self.now + STEP;
        self.sample.event_sequence += 1;
        self.sample.latest_stop = Some(ControlGesture {
            stamp: ClockStamp {
                clock_id: "boot".into(),
                at_us,
                sequence: self.sample.event_sequence,
            },
            session_id: self.sample.session_id.clone(),
            source: ControlSource::Button,
            name: "primary".into(),
            gesture: Gesture::Tap,
            intent: ControlIntent::Stop,
            duration_us: 1_000,
            released_us: at_us,
            enabled: true,
        });
        self.tick(at_us)
    }

    fn change_session(&mut self) {
        self.sample.session_id = "replacement".into();
        self.sample.stamp.sequence = 0;
        self.sample.event_sequence = 0;
        self.sample.latest_mute = None;
        self.sample.latest_stop = None;
        self.tick(self.now + STEP);
    }
}

/// #9036: a hold asks sleep once, fresh, and never mutes or clears: the
/// record is the owner's to change ([`Receiver::request_sleep`]), and a
/// second hold asks nothing of a lamp already asleep, as a first did.
#[test]
fn a_hold_asks_sleep_once_and_never_mutes_or_clears() {
    for muted in [false, true] {
        let mut rig = Rig::new(muted, true);
        let effect = rig.hold();
        let (_, began, released) = effect.released_hold.expect("asks sleep");
        assert_eq!(released - began, HOLD);
        assert_eq!(effect.software_muted, muted, "the record unchanged");
        assert!(!effect.stop && !effect.stop_requested && !effect.wake_requested);
        assert!(!rig.receiver.clear_pending(), "a hold never clears");
        assert_eq!(rig.tick(rig.now + STEP).released_hold, None, "once");
    }
}

/// #9036: a hold's release must be fresh, its publication alone is not
/// enough; a hold of another publisher session asks once, as its own.
#[test]
fn a_stale_hold_asks_no_sleep() {
    let mut rig = Rig::new(false, true);
    let pressed = START + STEP;
    let release = pressed + HOLD;
    let publish = release + 500_000;
    rig.through(publish - STEP);
    assert_eq!(
        rig.publish_hold(pressed, release, publish).released_hold,
        None
    );
}

/// #9036 (the reviewer's P3 on 5d7fc02d1c): a later press on a listening
/// lamp cancels a hold's sleep in the same snapshot, and fences any pending
/// clear; an older retained Stop in the same snapshot does not cancel the
/// later hold.
#[test]
fn a_later_press_cancels_a_holds_sleep_and_an_older_one_does_not() {
    let mut rig = Rig::new(false, true);
    let pressed = rig.now + STEP;
    let release = pressed + HOLD;
    rig.through(release - STEP);
    rig.sample.event_sequence = 1;
    rig.sample.latest_stop = Some(press(&rig, 1, release - STEP));
    let effect = rig.publish_hold(pressed, release, release);
    assert!(effect.stop_requested && effect.released_hold.is_some());
    let later = rig.stop();
    assert!(later.stop_requested && later.released_hold.is_none());
    rig.sample.event_sequence += 1;
    let sequence = rig.sample.event_sequence;
    rig.sample.latest_stop = Some(press(&rig, sequence, rig.now + STEP));
    let hold = rig.sample.latest_mute.as_mut().unwrap();
    hold.stamp.sequence = sequence - 1;
    let effect = rig.tick(rig.now + STEP);
    assert!(effect.stop_requested && effect.released_hold.is_none());
}

fn press(rig: &Rig, sequence: u64, at_us: u64) -> ControlGesture {
    ControlGesture {
        stamp: ClockStamp {
            clock_id: "boot".into(),
            at_us,
            sequence,
        },
        session_id: rig.sample.session_id.clone(),
        source: ControlSource::Button,
        name: "primary".into(),
        gesture: Gesture::Tap,
        intent: ControlIntent::Stop,
        duration_us: 1_000,
        released_us: at_us,
        enabled: true,
    }
}

/// #9036: a short press on a muted lamp is a wake of its own, as a head tap
/// is; saving its proposal precedes the live change, and the same retained
/// press cannot clear again after a restart.
#[test]
fn a_press_on_a_muted_lamp_asks_its_own_wake_saved_before_it_opens() {
    let root = Root::new();
    let mut rig = Rig::new(true, true);
    rig.receiver.mute_record().save(&root.file()).unwrap();
    let first = rig.stop();
    assert!(first.stop_requested && first.wake_requested);
    let prepared = rig.receiver.prepare_clear(rig.now).unwrap();
    assert!(!prepared.record().muted);
    assert!(
        rig.receiver.mute_record().muted,
        "muted until it is committed"
    );
    assert!(rig.receiver.prepare_clear(rig.now).is_err());
    prepared.record().save(&root.file()).unwrap();
    rig.receiver.commit_clear(prepared).unwrap();
    assert!(!rig.receiver.mute_record().muted);
    let mut restarted = Receiver::with_wake_clear(
        MuteRecord::load(&root.file(), "boot", rig.now).unwrap(),
        rig.now,
    )
    .unwrap();
    let effect = restarted.observe(rig.now, &rig.sample).unwrap();
    assert!(!effect.wake_requested && !effect.software_muted);
}

/// #9036: a press on a listening lamp is only Stop, and a press on a muted
/// one wakes nothing without `with_wake_clear`.
#[test]
fn a_press_wakes_only_a_muted_lamp_whose_owner_takes_clears() {
    let mut awake = Rig::new(false, true);
    let effect = awake.stop();
    assert!(effect.stop_requested && !effect.wake_requested);
    assert!(!awake.receiver.clear_pending());
    let mut one_way = Rig::new(true, false);
    let effect = one_way.stop();
    assert!(effect.stop_requested && !effect.wake_requested);
    assert!(!one_way.receiver.clear_pending());
}

/// A press begun before the receiver's start, or a publisher restart, a
/// fault or a gap in the observations during it, wakes nothing.
#[test]
fn a_press_across_a_restart_fault_or_gap_wakes_nothing() {
    for interruption in 0..4 {
        let mut rig = Rig::new(true, true);
        match interruption {
            0 => rig.change_session(),
            1 => {
                rig.sample.ready = false;
                rig.sample.fault = Some(ControlFault::Missing);
                rig.tick(rig.now + STEP);
                rig.sample.ready = true;
                rig.sample.fault = None;
            }
            2 => {
                rig.tick(rig.now + 300_000);
            }
            _ => rig.receiver.fence_wake_clear(rig.now + STEP).unwrap(),
        }
        // Pressed before the fence: its 1 ms began before this tick.
        let at_us = rig.now + 500;
        rig.sample.event_sequence += 1;
        let sequence = rig.sample.event_sequence;
        rig.sample.latest_stop = Some(press(&rig, sequence, at_us));
        let effect = rig.tick(at_us.max(rig.now + STEP));
        assert!(!effect.wake_requested, "interruption {interruption}");
        assert!(rig.stop().wake_requested, "a later one does");
    }
}

#[test]
fn expired_or_failed_persistence_never_releases_the_live_latch() {
    let mut rig = Rig::new(true, true);
    assert!(rig.stop().wake_requested);
    let prepared = rig.receiver.prepare_clear(rig.now).unwrap();
    assert!(prepared.record().save(Path::new("relative.json")).is_err());
    drop(prepared);
    assert!(rig.receiver.mute_record().muted);
    assert!(!rig.receiver.clear_pending());
    assert!(rig.receiver.prepare_clear(rig.now).is_err());
    assert!(rig.stop().wake_requested);
    rig.now += 500_000;
    assert!(rig.receiver.prepare_clear(rig.now).is_err());
    assert!(rig.receiver.mute_record().muted);
    assert!(!rig.receiver.clear_pending());
}

#[test]
fn newer_owner_fence_stop_fault_or_session_invalidates_prepared_clear() {
    for change in 0..5 {
        let mut rig = Rig::new(true, true);
        assert!(rig.stop().wake_requested);
        let prepared = rig.receiver.prepare_clear(rig.now).unwrap();
        match change {
            0 => rig.receiver.fence_wake_clear(rig.now).unwrap(),
            1 => {
                assert!(rig.stop().stop_requested);
            }
            2 => {
                rig.sample.ready = false;
                rig.sample.fault = Some(ControlFault::Missing);
                rig.tick(rig.now + STEP);
            }
            3 => rig.change_session(),
            _ => {
                assert!(rig.receiver.observe(rig.now - 1, &rig.sample).is_err());
            }
        }
        assert!(
            rig.receiver.commit_clear(prepared).is_err(),
            "change {change}"
        );
        assert!(rig.receiver.mute_record().muted);
    }
}

#[test]
fn rejected_state_cancels_pending_clear_without_changing_mute() {
    for malformed in 0..4 {
        let mut rig = Rig::new(true, true);
        assert!(rig.stop().wake_requested);
        let mut rejected = rig.sample.clone();
        match malformed {
            0 => rejected.enabled = false,
            1 => rejected.stamp.clock_id = "other-boot".into(),
            2 => rejected.stamp.at_us = rig.now + 1,
            _ => rejected.stamp.sequence = 0,
        }
        assert!(rig.receiver.observe(rig.now, &rejected).is_err());
        assert!(!rig.receiver.clear_pending());
        assert!(rig.receiver.mute_record().muted);
    }
}

#[test]
fn a_prepared_clear_belongs_only_to_its_original_receiver() {
    let mut first = Rig::new(true, true);
    let mut second = Rig::new(true, true);
    assert!(first.stop().wake_requested);
    assert!(second.stop().wake_requested);
    assert_eq!(first.receiver.mute_record(), second.receiver.mute_record());
    let prepared = first.receiver.prepare_clear(first.now).unwrap();
    assert!(second.receiver.commit_clear(prepared).is_err());
    assert!(second.receiver.mute_record().muted);
}

#[test]
fn receiver_refuses_a_start_before_its_saved_watermark() {
    let mut record = record(true);
    record.request_mute(START + 1);
    assert!(Receiver::with_wake_clear(record, START).is_err());
}
