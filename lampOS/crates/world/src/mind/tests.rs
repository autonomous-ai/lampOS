use super::*;
use lamp_bus::Publisher;
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

fn admission(since_us: u64) -> Option<Admission> {
    Some(Admission {
        since_us,
        valid_until_us: since_us + 40_000,
    })
}

fn setup() -> (tempfile::TempDir, Bus, u64, Arc<AtomicU64>) {
    let dir = tempfile::Builder::new()
        .prefix("mind")
        .tempdir_in("/tmp")
        .unwrap();
    let at = 10_000_000;
    let time = Arc::new(AtomicU64::new(at));
    let read = time.clone();
    let bus = Bus::new(dir.path())
        .unwrap()
        .clocks(|| 1000, move || read.load(Ordering::Relaxed));
    (dir, bus, at, time)
}

fn clock(bus: &Bus, at: u64) -> Clock<'_> {
    Clock {
        boot: bus.this_boot(),
        now_us: at,
        now_unix_ms: bus.now().unix_ms,
    }
}

fn publisher(bus: &Bus, topic: &str, source: &str) -> Publisher {
    let mut p = bus
        .publisher_declared(topic, &declaration_of(topic).unwrap(), source)
        .unwrap();
    assert!(p.stamp_monotonic_clock());
    p
}

fn lease(bus: &Bus, p: &mut Publisher, at: u64, seq: u64, generation: u64) {
    let privacy = MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: bus.this_boot().unwrap().into(),
            at_us: at,
            sequence: seq,
        },
        session_id: p.boot().into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: generation,
        observed_us: at - 1000,
        expires_at_us: at + 40_000,
        permitted: true,
        physical_muted: Some(false),
        no_slide: false,
    };
    p.publish_json(at, &privacy).unwrap();
}

#[test]
fn posture_requires_two_measured_joints_and_matching_endpoints() {
    let mut j = JointState {
        name: JOINTS.iter().rev().map(|n| n.to_string()).collect(),
        position: vec![0., 0., std::f64::consts::FRAC_PI_2, 0., 0.],
        velocity: vec![],
        commanded: vec![0.; 5],
        effort: vec![],
    };
    let (deg, c) = angles(&j).unwrap();
    assert_eq!(deg, [0, 0, 90, 0, 0]);
    let mut limits: BodyLimits = serde_json::from_value(json!({
        "joints":[{"name":"elbow","min":0,"max":4095,"folded":3072,"stand":2048},
                  {"name":"shoulder","min":0,"max":4095,"folded":2048,"stand":3072}],
        "speed":1,"acceleration":1,"heat_stop":69,"stands":true
    }))
    .unwrap();
    assert_eq!(posture(c, &limits), Some(LampPosture::Folded));
    assert_eq!(
        posture([0, 3072, 2048, 0, 0], &limits),
        Some(LampPosture::Standing)
    );
    assert_eq!(
        posture([0, 2500, 2800, 0, 0], &limits),
        Some(LampPosture::Between)
    );
    assert_eq!(posture([0, 2048, 2048, 0, 0], &limits), None);
    limits.stands = false;
    assert_eq!(posture(c, &limits), None);
    j.name[0] = "elbow".into();
    assert!(angles(&j).is_none());
}

#[test]
fn one_retraction_on_expiry_and_on_revocation_without_replaying_cache() {
    let (_dir, bus, at, _time) = setup();
    let mut p = publisher(&bus, MindState::TOPIC, crate::PUBLISHER);
    let short = Time {
        at,
        until: at + 5000,
    };
    let long = Time {
        at,
        until: at + 10_000_000,
    };
    let view = MindState {
        people_in_view: short.fact(0),
        energy: long.fact(4),
        window_left_ms: long.fact(900),
        lamp_last_spoke_ms_ago: long.fact(100),
        ..Default::default()
    };
    p.publish_json(at, &view).unwrap();
    let kept = bus.latest(MindState::TOPIC).unwrap().unwrap();
    let mut d = Dispatch::default();
    let get = |d: &mut Dispatch, offset, ok: bool| {
        d.take(
            Some(&kept),
            clock(&bus, at + offset),
            if ok { admission(at) } else { None },
        )
    };
    assert_eq!(get(&mut d, 0, true).0, view);
    let (aged, lost) = get(&mut d, 5000, true);
    assert_eq!(lost, ["people_in_view"]);
    assert_eq!(aged.window_left_ms.unwrap().value, 895);
    assert_eq!(aged.lamp_last_spoke_ms_ago.unwrap().value, 105);
    assert!(get(&mut d, 6000, true).1.is_empty());
    assert_eq!(get(&mut d, 7000, false).1.len(), 3);
    assert_eq!(get(&mut d, 8000, true), (MindState::default(), vec![]));
    let mut fresh = Dispatch::default();
    assert_eq!(
        fresh
            .take(
                Some(&kept),
                clock(&bus, at + MindState::LASTS_US),
                Some(Admission {
                    since_us: at,
                    valid_until_us: at + MindState::LASTS_US + 1
                })
            )
            .0,
        MindState::default()
    );
    let mut foreign = clock(&bus, at);
    foreign.boot = Some("another-boot");
    assert_eq!(
        fresh.take(Some(&kept), foreign, admission(at)).0,
        MindState::default()
    );
}

#[test]
fn fresh_lease_and_mute_both_required_and_personal_input_is_explicit() {
    let (_dir, bus, at, _time) = setup();
    let w = World::new();
    let mut privacy = publisher(&bus, MicrophonePrivacy::TOPIC, "voice");
    let mut mute = publisher(&bus, VoiceMute::TOPIC, "voice");
    let mut faces = publisher(&bus, Faces::TOPIC, "eyes");
    let mut familiar = publisher(&bus, HumanFamiliar::TOPIC, "eyes");
    let mut activity = publisher(&bus, RoomActivity::TOPIC, "eyes");
    let mut doing = publisher(&bus, HumanDoing::TOPIC, "lamp_seen");
    let mut lean = Projection::new(at, PersonalState::Omit);
    let mut full = Projection::new(at, PersonalState::Include);
    let take = |p: &mut Projection, t| p.sample(&bus, &w, clock(&bus, t), false).unwrap();
    mute.publish_json(at, &json!({"muted":false})).unwrap();
    lease(&bus, &mut privacy, at, 1, 1);
    let mut before = Projection::new(at, PersonalState::Omit);
    for p in [&mut lean, &mut full, &mut before] {
        assert_eq!(take(p, at).people_in_view, None);
    }
    let t = at + 100_000;
    _time.store(t, Ordering::Relaxed);
    lease(&bus, &mut privacy, t, 2, 1);
    faces.publish_json(t,&json!({"faces":[{"id":"hidden","xmin":0.1,"ymin":0.1,"xmax":0.5,"ymax":0.5,"confidence":1.0}]})).unwrap();
    let a = take(&mut before, t);
    familiar
        .publish_json(t, &json!({"level":"regular"}))
        .unwrap();
    doing.publish_json(t,&json!({"last":"drinking","confidence":1.0,"drank_s_ago":5,"ate_s_ago":8,"break_s_ago":9})).unwrap();
    activity
        .publish_json(
            t,
            &RoomActivity {
                state: Activity::AtDesk,
                for_s: 6,
                sitting_s: 6,
                baseline: false,
                yawns: 0,
            },
        )
        .unwrap();
    let b = take(&mut lean, t);
    assert_eq!(a, b);
    assert_eq!(lean.next, before.next);
    assert_eq!(b.people_in_view.unwrap().value, 1);
    assert_eq!(b.facing_lamp, None);
    assert!(!serde_json::to_string(&b).unwrap().contains("hidden"));
    let personal = take(&mut full, t);
    assert!(personal.recognised.unwrap().value);
    assert_eq!(personal.activity.unwrap().value, Activity::AtDesk);
    assert_eq!(personal.drank_s_ago.unwrap().value, 5);
    lease(&bus, &mut privacy, t + 1000, 3, 2);
    assert_eq!(take(&mut lean, t + 1000).people_in_view, None);
    mute.publish_json(t + 2000, &json!({"muted":true})).unwrap();
    let closed = take(&mut lean, t + 2000);
    assert!(closed.mic_muted.unwrap().value);
    assert_eq!(closed.people_in_view, None);
}

#[test]
fn old_latest_is_lost_on_publisher_restart_and_unread_work_is_unknown() {
    let (_dir, bus, at, _time) = setup();
    let mut p = Projection::new(at, PersonalState::Omit);
    let mut tasks = publisher(&bus, TaskStatus::TOPIC, "tasks");
    let mut t = json!({"store_id":"0123456789abcdef0123456789abcdef","run":1,"tasks":[]});
    tasks.publish_json(at, &t).unwrap();
    let sample = |p: &mut Projection, dt| {
        p.sample(&bus, &World::new(), clock(&bus, at + dt), false)
            .unwrap()
    };
    assert_eq!(sample(&mut p, 0).tasks_running.unwrap().value, 0);
    drop(tasks);
    let mut replacement = publisher(&bus, TaskStatus::TOPIC, "tasks");
    assert_eq!(sample(&mut p, 100_000).tasks_running, None);
    _time.store(at + 200_000, Ordering::Relaxed);
    t["unread"] = json!([1]);
    replacement.publish_json(at + 200_000, &t).unwrap();
    assert_eq!(sample(&mut p, 200_000).tasks_running, None);
}

#[test]
fn renewal_of_the_view_does_not_renew_the_source() {
    let (_dir, bus, at, _time) = setup();
    let mut p = Projection::new(at, PersonalState::Omit);
    let mut light = publisher(&bus, Light::TOPICS[1], "ring");
    light.expires_after(Some(std::time::Duration::from_millis(200)));
    light
        .publish_json(at, &Light::new(true, "blue", 3).unwrap())
        .unwrap();
    let get = |p: &mut Projection, t| {
        p.sample(&bus, &World::new(), clock(&bus, t), false)
            .unwrap()
            .level
    };
    let first = get(&mut p, at).unwrap();
    assert_eq!(first.valid_until_us, at + 200_000);
    assert_eq!(get(&mut p, at + 100_000), Some(first));
    assert_eq!(get(&mut p, at + 200_000), None);
}

#[test]
fn dispatch_needs_no_live_producer_and_refuses_malformed_input() {
    use std::time::Instant;
    let (_dir, bus, at, _) = setup();
    let mut p = publisher(&bus, MindState::TOPIC, crate::PUBLISHER);
    let t = Time {
        at,
        until: at + 1_000_000,
    };
    let v = MindState {
        joint_deg: t.fact([15, 30, 90, 0, 45]),
        light_on: t.fact(false),
        level: t.fact(3),
        people_in_view: t.fact(0),
        energy: t.fact(2),
        quiet_hours: t.fact(false),
        room: t.fact(Room::Quiet),
        speaker_muted: t.fact(false),
        volume_raw: t.fact(30),
        pending_notices: t.fact(1),
        health_level: t.fact(Level::Ok),
        ..Default::default()
    };
    p.publish_json(at, &v).unwrap();
    let mut m = bus.latest(MindState::TOPIC).unwrap().unwrap();
    drop(p);
    let now = clock(&bus, at);
    let mut d = Dispatch::default();
    let start = Instant::now();
    let (first, lost) = d.take(Some(&m), now, admission(at));
    let initial = start.elapsed();
    assert_eq!(first, v);
    assert!(lost.is_empty());
    let mut samples = Vec::new();
    for _ in 0..1000 {
        let start = Instant::now();
        let (again, lost) = d.take(Some(&m), now, admission(at));
        samples.push(start.elapsed());
        assert_eq!(again, v);
        assert!(lost.is_empty());
    }
    samples.sort_unstable();
    eprintln!(
        "dispatch first {initial:?}, 1000 repeats p50 {:?} p90 {:?}",
        samples[499], samples[899]
    );
    let mut injected = serde_json::to_value(&v).unwrap();
    injected["words"] = json!("private");
    m.payload = serde_json::to_vec(&injected).unwrap();
    let (empty, lost) = d.take(Some(&m), now, admission(at));
    assert_eq!(empty, MindState::default());
    assert_eq!(lost.len(), 11);
    assert!(d.take(None, now, admission(at)).1.is_empty());
}

#[test]
fn dispatch_fences_a_new_generation_even_without_a_denied_turn() {
    let (_dir, bus, at, _time) = setup();
    let mut p = publisher(&bus, MindState::TOPIC, crate::PUBLISHER);
    let view = MindState {
        people_in_view: Time {
            at,
            until: at + 40_000,
        }
        .fact(1),
        ..Default::default()
    };
    p.publish_json(at, &view).unwrap();
    let m = bus.latest(MindState::TOPIC).unwrap().unwrap();
    let mut d = Dispatch::default();
    assert_eq!(d.take(Some(&m), clock(&bus, at), admission(at)).0, view);
    // A controller restart and a changed microphone generation both
    // advance the independently supplied floor. No denied dispatch.
    let mut expired = Dispatch::default();
    assert_eq!(
        expired
            .take(
                Some(&m),
                clock(&bus, at + 2000),
                Some(Admission {
                    since_us: at,
                    valid_until_us: at + 2000
                })
            )
            .0,
        MindState::default()
    );
    let current = admission(at + 1000);
    let now = clock(&bus, at + 2000);
    assert_eq!(
        d.take(Some(&m), now, current),
        (MindState::default(), vec!["people_in_view"])
    );
    assert_eq!(
        d.take(Some(&m), now, current),
        (MindState::default(), vec![])
    );
    assert_eq!(d.take(Some(&m), now, admission(at)).0, MindState::default());
    p.publish_json(at + 2000, &view).unwrap();
    let newer = bus.latest(MindState::TOPIC).unwrap().unwrap();
    assert_eq!(d.take(Some(&newer), now, current).0, MindState::default());
}

#[test]
fn same_generation_gap_excludes_the_gap_and_overlaps_keep_coverage() {
    let (_dir, bus, at, time) = setup();
    let mut privacy = publisher(&bus, MicrophonePrivacy::TOPIC, "voice");
    let mut mute = publisher(&bus, VoiceMute::TOPIC, "voice");
    let mut faces = publisher(&bus, Faces::TOPIC, "eyes");
    let mut projection = Projection::new(at, PersonalState::Omit);
    let mut w = World::new();
    let mut seq = 0;
    let mut pass = |offset, w: &World| {
        let now = at + offset;
        time.store(now, Ordering::Relaxed);
        seq += 1;
        lease(&bus, &mut privacy, now, seq, 1);
        projection.sample(&bus, w, clock(&bus, now), false)
    };
    mute.publish_json(at, &json!({"muted":false})).unwrap();
    faces.publish_json(at, &json!({"faces":[]})).unwrap();
    let first = pass(0, &w).unwrap();
    assert_eq!(first.people_in_view.unwrap().value, 0);
    time.store(at + 60_000, Ordering::Relaxed);
    faces.publish_json(at+60_000,&json!({"faces":[{"id":"gap","xmin":0.1,"ymin":0.1,"xmax":0.5,"ymax":0.5,"confidence":1.0}]})).unwrap();
    let gap = pass(110_000, &w).unwrap();
    assert_eq!(gap.people_in_view, None);
    assert!(gap.lost_since(&first).contains(&"people_in_view"));
    for offset in [140_000, 170_000, 200_000] {
        assert!(pass(offset, &w).is_none());
    }
    let still = pass(210_000, &w).unwrap();
    assert_eq!(still.people_in_view, None);
    assert!(still.lost_since(&gap).is_empty());
    time.store(at + 220_000, Ordering::Relaxed);
    faces
        .publish_json(at + 220_000, &json!({"faces":[]}))
        .unwrap();
    for offset in [240_000, 270_000, 300_000] {
        assert!(pass(offset, &w).is_none());
    }
    let restored = pass(310_000, &w).unwrap();
    assert_eq!(restored.people_in_view.unwrap().observed_us, at + 220_000);

    // Even a gap shorter than the ordinary cadence forces a publication.
    w.verdict = Some((at + 360_000, TurnVerdict::Answered));
    let mut voice = publisher(&bus, VoiceState::TOPIC, "voice");
    voice
        .publish_json(
            at + 375_000,
            &VoiceState {
                state: Voice::Listening,
            },
        )
        .unwrap();
    let lost = pass(375_000, &w).unwrap();
    assert!(lost.voice_state.is_some());
    assert!(lost.talking_to.is_none());
    assert!(lost.people_in_view.is_none());
}

#[test]
fn unstamped_body_uses_publication_time_not_process_uptime() {
    let dir = tempfile::Builder::new()
        .prefix("legacy")
        .tempdir_in("/tmp")
        .unwrap();
    let start = 600_000_000;
    let time = Arc::new(AtomicU64::new(start));
    let wall = time.clone();
    let mono = time.clone();
    let bus = Bus::new(dir.path()).unwrap().clocks(
        move || wall.load(Ordering::Relaxed) / 1000,
        move || mono.load(Ordering::Relaxed),
    );
    let body = || {
        bus.publisher_declared(JointState::TOPIC, &JointState::declaration(), "body")
            .unwrap()
    };
    let mut joints = body();
    let state =
        json!({"name":JOINTS,"position":[0.,0.,0.,0.,0.],"velocity":[],"effort":[],"commanded":[]});
    joints.publish_json(10_000_000, &state).unwrap();
    let mut p = Projection::new(start, PersonalState::Omit);
    let mut sample = |offset| {
        time.store(start + offset, Ordering::Relaxed);
        p.sample(&bus, &World::new(), clock(&bus, start + offset), false)
            .unwrap()
            .joint_deg
    };
    assert!(sample(0).is_none());
    time.store(start + 100_000, Ordering::Relaxed);
    joints.publish_json(10_100_000, &state).unwrap();
    let fact = sample(100_000).unwrap();
    assert_eq!(fact.value, [0; 5]);
    assert_eq!(fact.observed_us, start + 99_000);
    assert_eq!(sample(200_000), Some(fact));
    assert!(sample(400_000).is_none());
    time.store(start + 500_000, Ordering::Relaxed);
    joints.publish_json(10_500_000, &state).unwrap();
    assert!(sample(500_000).is_some());
    drop(joints);
    let mut replacement = body();
    assert!(sample(600_000).is_none());
    time.store(start + 700_000, Ordering::Relaxed);
    replacement.publish_json(100_000, &state).unwrap();
    assert_eq!(sample(700_000).unwrap().observed_us, start + 699_000);
}

fn split_clocks() -> (tempfile::TempDir, Bus, Arc<AtomicU64>, Arc<AtomicU64>) {
    let dir = tempfile::Builder::new()
        .prefix("split")
        .tempdir_in("/tmp")
        .unwrap();
    let wall = Arc::new(AtomicU64::new(600_000));
    let mono = Arc::new(AtomicU64::new(600_000_000));
    let wall_read = wall.clone();
    let mono_read = mono.clone();
    let bus = Bus::new(dir.path()).unwrap().clocks(
        move || wall_read.load(Ordering::Relaxed),
        move || mono_read.load(Ordering::Relaxed),
    );
    (dir, bus, wall, mono)
}

#[test]
fn backward_wall_step_never_revives_a_kept_publication() {
    let (_dir, bus, wall, mono) = split_clocks();
    let mut body = bus
        .publisher_declared(JointState::TOPIC, &JointState::declaration(), "body")
        .unwrap();
    let state =
        json!({"name":JOINTS,"position":[0.,0.,0.,0.,0.],"velocity":[],"effort":[],"commanded":[]});
    let mut p = Projection::new(600_000_000, PersonalState::Omit);
    let mut sample = |mono_ms: u64, wall_ms: u64| {
        mono.store(mono_ms * 1000, Ordering::Relaxed);
        wall.store(wall_ms, Ordering::Relaxed);
        p.sample(&bus, &World::new(), clock(&bus, mono_ms * 1000), false)
            .unwrap()
            .joint_deg
    };
    assert!(sample(600_000, 600_000).is_none());
    wall.store(600_100, Ordering::Relaxed);
    body.publish_json(10_100_000, &state).unwrap();
    assert_eq!(sample(600_100, 600_100).unwrap().observed_us, 600_099_000);
    assert!(sample(600_500, 600_500).is_none());
    assert!(sample(600_600, 599_600).is_none());
    // Wall age is zero again. No write since the expired sample.
    assert!(sample(601_100, 600_100).is_none());
    // Even the same wall millisecond can contain a genuinely new sequence.
    body.publish_json(11_100_000, &state).unwrap();
    assert_eq!(sample(601_200, 600_200).unwrap().observed_us, 601_099_000);
}

#[test]
fn backward_step_fences_unread_joint_inside_the_cadence() {
    let (_dir, bus, wall, mono) = split_clocks();
    let mut body = bus
        .publisher_declared(JointState::TOPIC, &JointState::declaration(), "body")
        .unwrap();
    let state =
        json!({"name":JOINTS,"position":[0.,0.,0.,0.,0.],"velocity":[],"effort":[],"commanded":[]});
    let mut p = Projection::new(600_000_000, PersonalState::Omit);
    let mut sample = |mono_ms: u64, wall_ms: u64| {
        mono.store(mono_ms * 1000, Ordering::Relaxed);
        wall.store(wall_ms, Ordering::Relaxed);
        p.sample(&bus, &World::new(), clock(&bus, mono_ms * 1000), false)
    };
    assert!(sample(600_000, 600_000).unwrap().joint_deg.is_none());
    mono.store(600_010_000, Ordering::Relaxed);
    wall.store(600_010, Ordering::Relaxed);
    body.publish_json(10_010_000, &state).unwrap();
    assert!(sample(600_020, 599_020).is_none());
    assert!(sample(601_010, 600_010).unwrap().joint_deg.is_none());
    body.publish_json(11_010_000, &state).unwrap();
    assert_eq!(
        sample(601_110, 600_110)
            .unwrap()
            .joint_deg
            .unwrap()
            .observed_us,
        601_009_000
    );
}

#[test]
fn missing_reset_baseline_requires_a_second_publication() {
    let (_dir, bus, wall, mono) = split_clocks();
    let mut projection = Projection::new(600_000_000, PersonalState::Omit);
    let mut sample = |ms: u64, wall_ms: u64| {
        mono.store(ms * 1000, Ordering::Relaxed);
        wall.store(wall_ms, Ordering::Relaxed);
        projection
            .sample(&bus, &World::new(), clock(&bus, ms * 1000), false)
            .unwrap()
            .level
    };
    assert!(sample(600_000, 600_000).is_none());
    assert!(sample(600_100, 599_100).is_none());
    let mut light = bus
        .publisher_declared(Light::TOPICS[1], &Light::declaration(), "ring")
        .unwrap();
    let preset = Light::new(true, "blue", 2).unwrap();
    wall.store(599_200, Ordering::Relaxed);
    light.publish_json(1, &preset).unwrap();
    assert!(sample(600_200, 599_200).is_none());
    assert!(sample(600_300, 599_300).is_none());
    light.publish_json(2, &preset).unwrap();
    assert_eq!(sample(600_400, 599_400).unwrap().value, 2);
}
