//! #10529. Exercise the installed definitions through the skills engine.
//! Policy approval is assumed. No speaker, motors or wall-clock sleeps.
use lamp_controls::{
    input::Level,
    mute::MuteRecord,
    receiver::Receiver,
    touch::{GpioSample, TouchConfig, TouchEngine},
};
use lamp_msgs::{ClockStamp, ExpressionRestOp, TouchGesture};
use lamp_skills::{Call, Engine};
use lamp_update::install;
use serde_json::{Value, json};
use std::{fs, path::Path};

const S: u64 = 1_000_000;
const MIN: u64 = 60 * S;

fn shipped(name: &str, hour: u64) -> Engine {
    assert!(install::PRODUCT_SKILLS.contains(&name));
    let root = tempfile::tempdir().unwrap();
    let prefix = format!("/var/lib/lampOS/skills/{name}/");
    let dir = root.path().join(name);
    for (path, text) in install::SETTINGS {
        if let Some(file) = path.strip_prefix(&prefix) {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    let skill = lamp_skills::load(&dir).unwrap();
    assert!(skill.enabled);
    let mut engine = Engine::new(vec![skill], true);
    engine.clock(0, 0, hour * 3_600_000);
    engine.set_energy(1);
    engine
}

// Include the skill's negative recordings (quiet hours, setup, hands,
// interrupted conditions) as well as the boundary cases below.
fn recordings(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills")
        .join(name);
    let (passed, missing) = lamp_skills::run_tests(&path).unwrap();
    assert!(passed > 0);
    assert_eq!(missing, 0);
}

fn send(engine: &mut Engine, us: u64, topic: &str, value: Value) -> Vec<Call> {
    engine
        .observe(topic, us, &serde_json::to_vec(&value).unwrap(), None)
        .into_iter()
        .flat_map(|run| run.calls)
        .collect()
}

fn awake(engine: &mut Engine) {
    for (topic, value) in [
        ("voice/state", json!({"state":"resting"})),
        ("expression/state", json!({"asleep":false})),
        ("body/hand", json!({"pushed":false})),
    ] {
        assert!(send(engine, 0, topic, value).is_empty());
    }
}

// 23:00–06:00. Fifteen minutes absent, awake and resting. A refused rest
// can be tried again after a one-minute cooldown.
#[test]
fn c05_night_sleep() {
    for (hour, interrupted) in [(23, false), (23, true), (6, false)] {
        let mut e = shipped("night-sleep", hour);
        awake(&mut e);
        let absent = |e: &mut Engine, t| send(e, t, "humans/faces/tracked", json!({"faces":[]}));
        // The eyes' empty readings expire. Keep them fresh through the wait.
        let mut rests = Vec::new();
        for at in (0..=16 * MIN).step_by(500_000) {
            let state = if interrupted && at == 14 * MIN {
                "speaking"
            } else {
                "resting"
            };
            assert!(send(&mut e, at, "voice/state", json!({"state":state})).is_empty());
            assert!(send(&mut e, at, "expression/state", json!({"asleep":false})).is_empty());
            for call in absent(&mut e, at) {
                assert!(matches!(call, Call::Rest(rest) if rest.op == ExpressionRestOp::Rest));
                rests.push(at);
            }
        }
        if hour == 6 || interrupted {
            assert!(rests.is_empty());
        } else {
            assert_eq!(rests, [15 * MIN, 16 * MIN], "{:?}", e.take_dropped());
        }
    }
}

// A sitter (sitting_s > 0) stands to one side, voice resting, no push.
// No turn from 23:00 to 06:00. At most one turn every ten minutes.
#[test]
fn c07_watch_you_leave() {
    recordings("watch-you-leave");
    let mut e = shipped("watch-you-leave", 10);
    awake(&mut e);
    for (at, side, want) in [
        (S, "left", Some("watch-left")),
        (5 * MIN, "right", None),
        (10 * MIN + S, "right", Some("watch-right")),
    ] {
        let calls: Vec<_> = e
            .observe(
                "room/stood_up",
                at,
                &serde_json::to_vec(&json!({"sitting_s":60,"side":side})).unwrap(),
                Some(5000),
            )
            .into_iter()
            .flat_map(|r| r.calls)
            .collect();
        match want {
            Some(name) => assert!(
                matches!(&calls[..], [Call::Move(m)] if m.name == name),
                "{at} {calls:?}"
            ),
            None => assert!(calls.is_empty()),
        }
    }
}

// At energy 1, music > 0.6 for 20 s, gap up to 5 s, no push or own
// voice, 2 s resting (wait up to 1 min), outside 23:00–06:00. Rearm
// below 0.3 for 5 min, with a separate 30 min cooldown.
#[test]
fn c08_music_sway() {
    recordings("music-sway");
    let mut e = shipped("music-sway", 10);
    awake(&mut e);
    let mut sways = vec![];
    for second in 0..=1840 {
        let music = match second {
            0..20 => 0.6,
            41..=350 | 380..=1819 => 0.2,
            _ => 0.8,
        };
        for call in send(
            &mut e,
            second * S,
            "ears/classes",
            json!({"scores":{"music":music},"own_voice":"clear"}),
        ) {
            assert!(matches!(call, Call::Move(ref m) if m.name == "sway"));
            sways.push(second);
        }
    }
    assert_eq!(sways, [40, 1840]);
}

// Sample the same uninterrupted four-second contact either moving across
// the pads or held still. Feed real controls/pet messages to the skill.
fn contact(name: &str, moving: bool) -> Vec<Call> {
    let mut e = shipped(name, 10);
    awake(&mut e);
    let mut reader = TouchEngine::new(
        TouchConfig {
            enabled: true,
            head_pads: vec!["left".into(), "right".into()],
            ..Default::default()
        },
        "boot",
        "controls",
    )
    .unwrap();
    let mut receiver = Receiver::with_wake_clear(MuteRecord::new("boot").unwrap(), 0).unwrap();
    let mut calls = vec![];
    let mut holds = 0;
    let mut ended = None;
    for n in 0..=1400 {
        let at = n * 10_000;
        let mask = match n {
            600..1000 if moving => [1, 3, 2, 3][(n as usize / 10) % 4],
            600..1000 => 1,
            _ => 0,
        };
        reader
            .ingest_gpio(
                at,
                GpioSample {
                    stamp: ClockStamp {
                        clock_id: "boot".into(),
                        at_us: at,
                        sequence: n + 1,
                    },
                    session_id: "gpio".into(),
                    primary: None,
                    reset: None,
                    head_pads: ["left", "right"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, p)| Level {
                            name: p.into(),
                            active: mask & (1 << i) != 0,
                        })
                        .collect(),
                },
            )
            .unwrap();
        let output = reader.tick(at);
        for event in output.events {
            if event.gesture == TouchGesture::Hold {
                holds += 1;
                assert_eq!(event.observed_us - event.began_us, 3 * S);
                assert!(
                    receiver
                        .request_sleep(at, event.began_us, event.observed_us)
                        .unwrap()
                );
            }
        }
        for pet in output.pets {
            pet.check().unwrap();
            if pet.ended {
                assert!(ended.replace(at).is_none());
            }
            for call in send(
                &mut e,
                at,
                "controls/pet",
                serde_json::to_value(pet).unwrap(),
            ) {
                assert!(ended.is_none(), "pat only during contact");
                calls.push(call);
            }
        }
        for call in send(
            &mut e,
            at,
            "controls/state",
            json!({"head_active":mask!=0,"ready":true}),
        ) {
            // The reader first confirms release across its pad gap.
            // The two-second clock starts at that edge, not the raw lift.
            assert_eq!(at - ended.expect("wiggle requires a pet end"), 2 * S);
            calls.push(call);
        }
    }
    assert_eq!(ended.is_some(), moving);
    assert_eq!(holds, usize::from(!moving));
    assert_eq!(receiver.mute_record().asleep(), !moving);
    calls
}

// A new pet while resting for 3 s, awake for 5 s, outside setup and
// 22:00–07:00. Rearm on pet end, 10 s cooldown, one short-lived line.
#[test]
fn c46_head_pat() {
    recordings("head-pat");
    let calls = contact("head-pat", true);
    assert!(
        matches!(&calls[..], [Call::Words(w)] if w.exact && w.priority == 8 && w.expires_ms == 3000),
        "{calls:?}"
    );
    assert!(contact("head-pat", false).is_empty());
}

// After pet end, ready pads free for 2 s within 10 s. Awake for 5 s,
// no push or setup, outside 22:00–07:00, 4 s cooldown.
#[test]
fn c47_head_pat_wiggle() {
    recordings("head-pat-wiggle");
    let calls = contact("head-pat-wiggle", true);
    assert!(
        matches!(&calls[..], [Call::Move(m)] if m.name == "pat-wiggle"),
        "{calls:?}"
    );
    assert!(contact("head-pat-wiggle", false).is_empty());
}
