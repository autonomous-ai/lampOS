use super::*;
use lamp_bus::Publisher;
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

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
    let get = |d: &mut Dispatch, offset, ok| d.take(Some(&kept), clock(&bus, at + offset), ok);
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
        get(&mut fresh, MindState::LASTS_US, true).0,
        MindState::default()
    );
    let mut foreign = clock(&bus, at);
    foreign.boot = Some("another-boot");
    assert_eq!(
        fresh.take(Some(&kept), foreign, true).0,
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
    let (first, lost) = d.take(Some(&m), now, true);
    let initial = start.elapsed();
    assert_eq!(first, v);
    assert!(lost.is_empty());
    let mut samples = Vec::new();
    for _ in 0..1000 {
        let start = Instant::now();
        let (again, lost) = d.take(Some(&m), now, true);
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
    let (empty, lost) = d.take(Some(&m), now, true);
    assert_eq!(empty, MindState::default());
    assert_eq!(lost.len(), 11);
    assert!(d.take(None, now, true).1.is_empty());
}
