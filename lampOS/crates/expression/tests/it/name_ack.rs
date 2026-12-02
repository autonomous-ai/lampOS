use lamp_expression::{Catalogue, Engine, Input};
use lamp_msgs::{
    ClockStamp, JointState, Light, NameHeard, Voice, VoiceEvent, VoiceProgress, VoiceTiming,
};

fn stamp(at_us: u64) -> ClockStamp {
    ClockStamp {
        clock_id: "boot".into(),
        at_us,
        sequence: at_us + 1,
    }
}

fn timing(at_us: u64, accepting_input: bool) -> VoiceTiming {
    VoiceTiming {
        stamp: stamp(at_us),
        session_id: "voice".into(),
        turn: 1,
        request: 1,
        state: Voice::Listening,
        accepting_input,
        event: VoiceEvent::State,
        first_audio_us: None,
    }
}

fn send(engine: &mut Engine, input: Input) {
    engine.ingest(input.stamp().at_us, input).unwrap();
}

fn fixture(score: Option<f32>) -> Engine {
    fixture_with_protocol(score, false)
}

fn fixture_with_protocol(score: Option<f32>, resumable: bool) -> Engine {
    let mut catalogue = Catalogue::builtin();
    catalogue.resumable_voice = resumable;
    let mut engine = Engine::new(catalogue, true, "boot")
        .unwrap()
        .with_name_ack_score(score);
    send(
        &mut engine,
        if resumable {
            Input::Progress(VoiceProgress {
                timing: timing(0, true),
                audio_generation: 1,
                held: false,
            })
        } else {
            Input::Voice(timing(0, true))
        },
    );
    send(
        &mut engine,
        Input::Joints {
            stamp: stamp(0),
            value: JointState {
                name: ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
                    .map(str::to_owned)
                    .to_vec(),
                position: vec![0.0; 5],
                commanded: vec![],
                velocity: vec![],
                effort: vec![],
            },
        },
    );
    send(
        &mut engine,
        Input::Light {
            stamp: stamp(0),
            value: Light::new(true, "warm", 2).unwrap(),
        },
    );
    engine
}

fn call(engine: &mut Engine, score: f32) {
    send(
        engine,
        Input::Name {
            stamp: stamp(100_000),
            value: NameHeard { score, ago_ms: 10 },
        },
    );
}

#[test]
fn qualified_name_reaches_head_and_optional_light_without_yaw_or_voice_change() {
    let mut on = fixture(Some(0.995));
    let mut off = fixture(None);
    call(&mut on, 0.999);
    call(&mut off, 0.999);
    let active = on.tick(120_000);
    let baseline = off.tick(120_000);
    let a = active.body.unwrap();
    let b = baseline.body.unwrap();
    // Old readers receive ordinary offsets only. Body applies the optional
    // lift after its own current permission/session check.
    assert_eq!(a.offsets.head_pitch, b.offsets.head_pitch);
    assert!(a.name_ack.unwrap() > 0.0);
    assert_eq!(b.name_ack, None);
    assert_eq!(a.offsets.base_yaw, b.offsets.base_yaw);
    assert_eq!(a.offsets.shoulder, b.offsets.shoulder);
    assert_eq!(a.offsets.elbow, b.offsets.elbow);
    assert_eq!(a.lease, b.lease);
    let light = active.light.unwrap();
    assert!(light.name_ack.unwrap() > 0.0);
    let old = baseline.light.unwrap();
    assert_eq!(old.name_ack, None);
    assert_eq!(light.face, old.face);
    assert_eq!(light.setting, old.setting);
    assert_eq!(light.brightness, old.brightness);
    assert_eq!(active.state.turn, baseline.state.turn);
}

#[test]
fn below_bar_and_off_are_identical_to_no_hearing() {
    for score in [None, Some(0.999)] {
        let mut heard = fixture(score);
        let mut quiet = fixture(score);
        call(&mut heard, 0.998);
        let heard = heard.tick(120_000);
        let quiet = quiet.tick(120_000);
        assert_eq!(heard.body, quiet.body);
        assert_eq!(heard.light, quiet.light);
        assert_eq!(heard.state.behaviours, quiet.state.behaviours);
    }
}

#[test]
fn loss_of_readiness_or_privacy_clears_the_cue_without_replay() {
    for privacy in [false, true] {
        let mut engine = fixture(Some(0.99));
        call(&mut engine, 1.0);
        assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
        if privacy {
            engine.set_privacy_muted(true);
        } else {
            send(&mut engine, Input::Voice(timing(130_000, false)));
        }
        assert_eq!(engine.tick(140_000).light.unwrap().name_ack, None);
        engine.set_privacy_muted(false);
        send(&mut engine, Input::Voice(timing(150_000, true)));
        assert_eq!(engine.tick(160_000).light.unwrap().name_ack, None);
    }
}

#[test]
fn loss_and_restore_in_one_input_drain_cannot_revive_the_cue() {
    for kind in 0..3 {
        let mut engine = fixture(Some(0.99));
        call(&mut engine, 1.0);
        assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
        match kind {
            0 => {
                send(&mut engine, Input::Voice(timing(130_000, false)));
                send(&mut engine, Input::Voice(timing(140_000, true)));
            }
            1 => {
                engine.set_rest_paused(130_000, true);
                engine.set_rest_paused(140_000, false);
            }
            _ => {
                engine.set_offline(true);
                engine.set_offline(false);
            }
        }
        assert_eq!(engine.tick(150_000).light.unwrap().name_ack, None);
    }
}

#[test]
fn queued_name_from_before_readiness_loss_cannot_start_a_new_cue_after_restore() {
    for resumable in [false, true] {
        for kind in 0..4 {
            let mut engine = fixture_with_protocol(Some(0.99), resumable);
            match kind {
                0 => {
                    for (at, accepting) in [(20_000, false), (30_000, true)] {
                        let voice = timing(at, accepting);
                        send(
                            &mut engine,
                            if resumable {
                                Input::Progress(VoiceProgress {
                                    timing: voice,
                                    audio_generation: 1,
                                    held: false,
                                })
                            } else {
                                Input::Voice(voice)
                            },
                        );
                    }
                }
                1 => {
                    engine.set_offline(true);
                    engine.set_offline(false);
                }
                2 => {
                    engine.set_privacy_muted(true);
                    engine.set_privacy_muted(false);
                }
                _ => {
                    engine.set_rest_paused(20_000, true);
                    engine.set_rest_paused(30_000, false);
                }
            }
            engine
                .ingest(
                    40_000,
                    Input::Name {
                        stamp: stamp(10_000),
                        value: NameHeard {
                            score: 1.0,
                            ago_ms: 0,
                        },
                    },
                )
                .unwrap();
            assert_eq!(engine.tick(60_000).light.unwrap().name_ack, None);
            // A genuinely newer name still works. No earlier accepted name
            // or cooldown can accidentally make the negative assertion pass.
            engine
                .ingest(
                    80_000,
                    Input::Name {
                        stamp: stamp(70_000),
                        value: NameHeard {
                            score: 1.0,
                            ago_ms: 0,
                        },
                    },
                )
                .unwrap();
            assert!(engine.tick(100_000).light.unwrap().name_ack.unwrap() > 0.0);
        }
    }
}

#[test]
fn completed_hearing_cannot_cross_a_readiness_privacy_session_or_turn_fence() {
    for resumable in [false, true] {
        for interruption in 0..7 {
            let mut engine = fixture_with_protocol(Some(0.99), resumable);
            let voice = |engine: &mut Engine, value: VoiceTiming, held| {
                send(
                    engine,
                    if resumable {
                        Input::Progress(VoiceProgress {
                            timing: value,
                            // A newly held generation must advance; its
                            // later resume keeps that same generation.
                            audio_generation: if interruption == 6 { 2 } else { 1 },
                            held,
                        })
                    } else {
                        Input::Voice(value)
                    },
                );
            };
            match interruption {
                0 => {
                    voice(&mut engine, timing(20_000, false), false);
                    voice(&mut engine, timing(40_000, true), false);
                }
                1 => {
                    engine.set_privacy_muted(true);
                    engine.tick(20_000);
                    engine.set_privacy_muted(false);
                    engine.tick(40_000);
                }
                2 => {
                    engine.set_offline(true);
                    engine.tick(20_000);
                    engine.set_offline(false);
                    engine.tick(40_000);
                }
                3 => {
                    engine.set_rest_paused(20_000, true);
                    engine.set_rest_paused(40_000, false);
                }
                4 => {
                    let mut fresh = timing(40_000, true);
                    fresh.session_id = "replacement".into();
                    voice(&mut engine, fresh, false);
                }
                5 => {
                    let mut cancelled = timing(20_000, false);
                    cancelled.event = VoiceEvent::Cancelled;
                    voice(&mut engine, cancelled, false);
                    let mut fresh = timing(40_000, true);
                    fresh.turn = 2;
                    fresh.request = 2;
                    voice(&mut engine, fresh, false);
                }
                _ => {
                    // A resumable hold has its own fence even when the
                    // timing's input-ready bit remains set. The older
                    // protocol represents the interruption as input loss.
                    voice(&mut engine, timing(20_000, resumable), resumable);
                    voice(&mut engine, timing(40_000, true), false);
                }
            }
            assert_eq!(engine.tick(60_000).light.unwrap().name_ack, None);
            send(
                &mut engine,
                Input::Name {
                    stamp: stamp(100_000),
                    value: NameHeard {
                        score: 1.0,
                        // Producer-valid completed episode: began at 10 ms,
                        // published after the loss and restoration.
                        ago_ms: 90,
                    },
                },
            );
            let stale = engine.tick(120_000);
            assert_eq!(
                stale.light.unwrap().name_ack,
                None,
                "protocol {resumable}, interruption {interruption}"
            );
            assert_eq!(stale.body.unwrap().name_ack, None);
            // This hearing began after the boundary. Its success also
            // proves the rejection was not masked by the repeat cooldown.
            send(
                &mut engine,
                Input::Name {
                    stamp: stamp(140_000),
                    value: NameHeard {
                        score: 1.0,
                        ago_ms: 20,
                    },
                },
            );
            let fresh = engine.tick(160_000);
            assert!(fresh.light.unwrap().name_ack.unwrap() > 0.0);
            assert!(fresh.body.unwrap().name_ack.unwrap() > 0.0);
        }
    }
}

#[test]
fn fresh_joints_after_a_stall_do_not_hide_the_expired_evidence() {
    let mut engine = fixture(Some(0.99));
    call(&mut engine, 1.0);
    assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
    send(
        &mut engine,
        Input::Joints {
            stamp: stamp(300_000),
            value: JointState {
                name: ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
                    .map(str::to_owned)
                    .to_vec(),
                position: vec![0.0; 5],
                commanded: vec![],
                velocity: vec![],
                effort: vec![],
            },
        },
    );
    assert_eq!(engine.tick(320_000).light.unwrap().name_ack, None);
}

#[test]
fn speaking_new_session_and_stale_joints_cannot_replay_a_name() {
    for kind in 0..3 {
        let mut engine = fixture(Some(0.99));
        call(&mut engine, 1.0);
        let mut voice = timing(130_000, true);
        if kind == 0 {
            voice.state = Voice::Speaking;
        }
        if kind == 1 {
            voice.session_id = "new-voice".into();
        }
        send(&mut engine, Input::Voice(voice));
        let at = if kind == 2 { 300_000 } else { 140_000 };
        assert_eq!(engine.tick(at).light.unwrap().name_ack, None);
    }
}

#[test]
fn user_light_off_never_receives_the_new_light_envelope() {
    let mut engine = fixture(Some(0.99));
    send(
        &mut engine,
        Input::Light {
            stamp: stamp(50_000),
            value: Light::new(false, "warm", 2).unwrap(),
        },
    );
    call(&mut engine, 1.0);
    let light = engine.tick(120_000).light.unwrap();
    assert_eq!(light.name_ack, None);
    assert_eq!(light.brightness, 0.0);
}

#[test]
fn pause_offline_and_terminal_edges_cancel_without_replaying() {
    for kind in 0..5 {
        let mut engine = fixture(Some(0.99));
        call(&mut engine, 1.0);
        assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
        match kind {
            0 => engine.set_rest_paused(130_000, true),
            1 => engine.set_offline(true),
            _ => {
                let mut voice = timing(130_000, true);
                voice.event = match kind {
                    2 => VoiceEvent::Interrupted,
                    3 => VoiceEvent::Cancelled,
                    _ => VoiceEvent::Finished,
                };
                send(&mut engine, Input::Voice(voice));
            }
        }
        assert_eq!(engine.tick(140_000).light.and_then(|l| l.name_ack), None);
        engine.set_rest_paused(150_000, false);
        engine.set_offline(false);
        let mut voice = timing(150_000, true);
        voice.turn = 2;
        voice.request = 2;
        send(&mut engine, Input::Voice(voice));
        assert_eq!(engine.tick(160_000).light.and_then(|l| l.name_ack), None);
    }
}

#[test]
fn future_duplicate_and_delayed_names_never_restart_the_cue() {
    let mut engine = fixture(Some(0.99));
    let name = Input::Name {
        stamp: stamp(100_000),
        value: NameHeard {
            score: 1.0,
            ago_ms: 0,
        },
    };
    assert!(engine.ingest(99_000, name.clone()).is_err());
    engine.ingest(200_000, name.clone()).unwrap();
    assert_eq!(engine.tick(200_000).light.unwrap().name_ack, None);
    assert!(engine.ingest(200_001, name).is_err());
    assert_eq!(engine.tick(200_002).light.unwrap().name_ack, None);
}

#[test]
fn a_new_name_on_a_retired_turn_cannot_signal_readiness() {
    for event in [
        VoiceEvent::Interrupted,
        VoiceEvent::Cancelled,
        VoiceEvent::Finished,
    ] {
        let mut engine = fixture(Some(0.99));
        let mut voice = timing(50_000, true);
        voice.event = event;
        send(&mut engine, Input::Voice(voice));
        call(&mut engine, 1.0);
        assert_eq!(engine.tick(120_000).light.and_then(|l| l.name_ack), None);
    }
}

#[test]
fn fresh_resting_after_a_finished_turn_can_notice_a_new_call() {
    let mut engine = fixture(Some(0.99));
    let mut voice = timing(50_000, true);
    voice.state = Voice::Resting;
    voice.event = VoiceEvent::Finished;
    send(&mut engine, Input::Voice(voice));
    assert_eq!(engine.tick(60_000).light.unwrap().name_ack, None);
    send(
        &mut engine,
        Input::Name {
            stamp: stamp(80_000),
            value: NameHeard {
                score: 1.0,
                ago_ms: 70,
            },
        },
    );
    assert_eq!(engine.tick(90_000).light.unwrap().name_ack, None);
    send(
        &mut engine,
        Input::Name {
            stamp: stamp(100_000),
            value: NameHeard {
                score: 1.0,
                ago_ms: 10,
            },
        },
    );
    assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
}

#[test]
fn resumable_hold_cancels_and_resume_does_not_replay() {
    let mut engine = fixture_with_protocol(Some(0.99), true);
    call(&mut engine, 1.0);
    assert!(engine.tick(120_000).light.unwrap().name_ack.is_some());
    for (at, held) in [(130_000, true), (150_000, false)] {
        send(
            &mut engine,
            Input::Progress(VoiceProgress {
                timing: timing(at, true),
                audio_generation: 2,
                held,
            }),
        );
        assert_eq!(
            engine.tick(at + 10_000).light.and_then(|l| l.name_ack),
            None
        );
    }
}

/// Local planner cost only; no bus, detector, light or servo latency claim.
#[test]
#[ignore = "manual host planner timing; report hardware and build profile"]
fn name_ack_host_planner_cost() {
    use std::{hint::black_box, time::Instant};
    for score in [None, Some(0.99)] {
        let mut samples = Vec::with_capacity(2_000);
        for _ in 0..2_000 {
            let mut engine = fixture(score);
            call(&mut engine, 1.0);
            let start = Instant::now();
            black_box(engine.tick(120_000));
            samples.push(start.elapsed().as_nanos());
        }
        let first = samples[0];
        samples.sort_unstable();
        eprintln!(
            "name_ack score={score:?} samples={} first_ns={first} p50_ns={} p90_ns={} max_ns={}",
            samples.len(),
            samples[1_000],
            samples[1_800],
            samples[1_999]
        );
    }
}
