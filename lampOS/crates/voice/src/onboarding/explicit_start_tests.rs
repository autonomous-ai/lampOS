use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

const SECOND: u64 = 1_000_000;
const FACE: Framing = Framing {
    size: 0.2,
    x: 0.05,
    y: -0.1,
};

fn directory(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "lamp-explicit-start-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn at(file: PathBuf, product: ProductSetup, v2: bool) -> Onboarding {
    let owner = storage::ServiceStorage::start(storage::Paths {
        progress: file.clone(),
        checkpoint: file.parent().unwrap().join("privacy-pending.json"),
        mailbox: mailbox_of(&file),
        near_call: file.parent().unwrap().join("near-call.json"),
        room_sounds: file.parent().unwrap().join("room-sounds.json"),
        room_sounds_group: None,
        noticing_by_default: false,
    })
    .unwrap();
    let mut walk = Onboarding::with_storage(file, owner.client());
    walk.fixture_storage = Some(owner);
    walk.counted = false;
    walk_v2::set_on_for_test(v2);
    walk_v2::set_state(None);
    set_under_way(false);
    if v2 {
        walk.set_walk_v2();
    }
    walk.start_gate.product = product;
    walk.drain_storage_for_test(0);
    walk
}

fn new_walk(name: &str, progress: &Progress, product: ProductSetup, v2: bool) -> Onboarding {
    let file = directory(name).join("walk.json");
    std::fs::write(&file, serde_json::to_vec(progress).unwrap()).unwrap();
    at(file, product, v2)
}

fn wait(walk: &mut Onboarding, seconds: u64, face: Option<Framing>) -> Vec<String> {
    wait_from(walk, 0, seconds, face)
}

fn wait_from(
    walk: &mut Onboarding,
    from_us: u64,
    seconds: u64,
    face: Option<Framing>,
) -> Vec<String> {
    let mut notes = Vec::new();
    for tick in 0..seconds * 4 {
        let now = from_us + tick * SECOND / 4;
        walk.drain_storage_for_test(now);
        if let Some(note) = walk.tick(now, now, true, false, face, true) {
            notes.push(note);
        }
        walk.drain_storage_for_test(now);
    }
    notes
}

fn redo(walk: &Onboarding) -> Value {
    json!({"redo":true,"walk_confirmed":true,
        "walk_id":walk.committed.walk_id,
        "evidence_generation":walk.committed.walk_v2_evidence_generation})
}

#[test]
fn only_an_authoritative_missing_marker_permits_a_first_run() {
    let marker = directory("marker").join("done");
    assert_eq!(ProductSetup::at(&marker), ProductSetup::Absent);
    std::fs::write(&marker, b"done\n").unwrap();
    assert_eq!(ProductSetup::at(&marker), ProductSetup::Present);
    let dangling = marker.with_extension("link");
    std::os::unix::fs::symlink(marker.with_extension("missing"), &dangling).unwrap();
    assert_eq!(ProductSetup::at(&dangling), ProductSetup::Present);
    for kind in [
        io::ErrorKind::PermissionDenied,
        io::ErrorKind::Interrupted,
        io::ErrorKind::WouldBlock,
        io::ErrorKind::Other,
    ] {
        assert_eq!(
            ProductSetup::checked(Err(io::Error::from(kind))),
            ProductSetup::Unavailable
        );
    }
}

#[test]
fn a_pending_or_failed_probe_is_nonblocking_and_never_means_first_run() {
    for result in [
        ProductSetup::Absent,
        ProductSetup::Present,
        ProductSetup::Unavailable,
    ] {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let mut gate = WalkStartGate {
            result: Some(receive),
            ..WalkStartGate::default()
        };
        for _ in 0..100 {
            gate.poll();
            assert_eq!(gate.product, ProductSetup::Pending);
            assert!(!gate.allowed());
        }
        send.send(result).unwrap();
        gate.poll();
        assert_eq!(gate.allowed(), result == ProductSetup::Absent);
    }
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    drop(send);
    let mut gate = WalkStartGate {
        result: Some(receive),
        ..WalkStartGate::default()
    };
    gate.poll();
    assert_eq!(gate.product, ProductSetup::Unavailable);
    assert!(!gate.allowed());
}

#[test]
fn voice_cycles_share_one_probe_and_do_not_cache_first_run_absence() {
    let (entered, starts) = std::sync::mpsc::sync_channel(1);
    let (release, results) = std::sync::mpsc::sync_channel(1);
    let worker = SetupProbe::start(move || {
        entered.send(()).unwrap();
        results.recv().unwrap()
    })
    .unwrap();
    let timeout = std::time::Duration::from_secs(2);
    let mut first = worker.request();
    starts.recv_timeout(timeout).unwrap();
    first.poll();
    assert_eq!(first.product, ProductSetup::Pending);
    for _ in 0..100 {
        let restarted = worker.request();
        assert_eq!(restarted.product, ProductSetup::Unavailable);
        assert!(restarted.result.is_none());
        assert!(!restarted.allowed());
    }
    assert!(matches!(
        starts.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    release.send(ProductSetup::Absent).unwrap();
    assert_eq!(
        first.result.take().unwrap().recv_timeout(timeout).unwrap(),
        ProductSetup::Absent
    );

    let mut next = worker.request();
    starts.recv_timeout(timeout).unwrap();
    assert!(!next.allowed());
    release.send(ProductSetup::Present).unwrap();
    next.product = next.result.take().unwrap().recv_timeout(timeout).unwrap();
    assert_eq!(next.product, ProductSetup::Present);
    assert!(!next.allowed());
}

#[test]
fn a_configured_or_unchecked_lamp_is_quiet_with_no_face_or_an_unknown_face() {
    for product in [
        ProductSetup::Present,
        ProductSetup::Pending,
        ProductSetup::Unavailable,
    ] {
        for face in [None, Some(FACE)] {
            let mut walk = new_walk("idle", &Progress::default(), product, true);
            assert!(wait(&mut walk, 100, face).is_empty());
            assert!(!walk.walk_start_allowed());
            assert_eq!(walk.under_way(), Some(false));
            assert!(!walk.leading());
            assert!(!walk.looking());
            assert!(!walk.rising(100 * SECOND));
            assert!(!walk.face_light_hold());
            assert!(!walk.pending().walk);
            assert!(walk.pending().asking.is_none());
            assert!(walk.desired.steps.is_empty());
            assert_eq!(walk.desired.walk_v2_face_attempts, 0);
            let state = walk_v2::state().unwrap();
            assert!(state.explicit_start_required);
            assert!(!state.waits);
            assert!(!state.name_pending);
            assert_eq!(state.answer_opened_unix_ms, None);
            assert!(state.walk_id.is_some_and(|id| id != 0));
            assert_ne!(state.evidence_generation, 0);
        }
    }
}

#[test]
fn first_run_and_switch_off_keep_their_existing_automatic_start() {
    for (v2, product) in [(true, ProductSetup::Absent), (false, ProductSetup::Present)] {
        let mut walk = new_walk("first-run-or-legacy", &Progress::default(), product, v2);
        assert!(walk.walk_start_allowed());
        assert_eq!(walk.under_way(), Some(true));
        assert!(!wait(&mut walk, 6, Some(FACE)).is_empty());
        if !v2 {
            assert_eq!(walk_v2::state(), None);
            assert!(!walk.start_gate.control_fenced);
        }
    }
}

#[test]
fn an_idle_configured_lamp_keeps_the_ring_held_until_its_shared_face_driver_is_checked() {
    let mut walk = new_walk(
        "idle-face-cleanup",
        &Progress::default(),
        ProductSetup::Present,
        true,
    );
    let progress = walk.file.canonicalize().unwrap();
    let shared =
        required_face_flow::start(&progress, progress.with_file_name("eyes.sock")).unwrap();
    // The previous voice cycle's worker cannot yet be inspected. No socket
    // work is submitted; residual capture must be treated as possible.
    let guard = shared.lock().unwrap();
    walk.attach_required_face(Some(shared.clone()), BootId::new([91; 16]).unwrap(), 0);
    walk.poll_required_face(SECOND, true, true, true);
    assert!(walk.face_flow.needs_light_hold());
    assert!(
        walk.face_light_hold(),
        "idle start gate must not mask residual capture"
    );
    assert!(!walk.walk_start_allowed());
    assert_eq!(walk.under_way(), Some(false));
    assert!(!walk.leading());
    assert!(!walk.looking());
    assert!(
        walk.tick(SECOND, SECOND, true, false, Some(FACE), true)
            .is_none()
    );
    assert!(walk.face_light_hold());
    assert!(!walk.pending().walk);
    drop(guard);
    drop(walk);
    required_face_flow::finish(shared).unwrap();
}

#[test]
fn restored_progress_pause_and_owed_words_do_not_authorize_setup() {
    let progress = Progress {
        walk_id: Some(41),
        walk_v2_evidence_generation: 9,
        walk_v2_paused: true,
        walk_v2_name_decided: true,
        walk_v2_face_fault_lines: 2,
        walk_v2_face_fault_paused: true,
        ..Progress::default()
    };
    let mut walk = new_walk("restored", &progress, ProductSetup::Present, true);
    walk.owed = Some(walk_v2::NAME_FIRST.into());
    walk.waiting_since_us = Some(0);
    assert!(wait(&mut walk, 100, Some(FACE)).is_empty());
    assert!(!walk.face_light_hold());
    assert_eq!(walk.committed.walk_v2_face_fault_lines, 2);
    assert!(walk.committed.walk_v2_face_fault_paused);
    let current = redo(&walk);
    for row in [
        json!({"redo":true}),
        json!({"redo":true,"walk_confirmed":true,"walk_id":41,"evidence_generation":9}),
        json!({"walk":"resume","walk_id":current["walk_id"],
            "evidence_generation":current["evidence_generation"]}),
    ] {
        walk.apply_mailbox(&row.to_string(), 101 * SECOND);
        assert!(!walk.walk_start_allowed());
        assert!(walk.voice_paused);
    }
    assert!(!walk.current_walk_skill_evidence(&json!({
        "walk_id":current["walk_id"],"evidence_generation":current["evidence_generation"],
        "face_target":vec![7;32]
    })));
}

#[test]
fn a_confirmed_redo_left_in_the_old_mailbox_cannot_arm_a_new_voice_cycle() {
    let progress = Progress {
        walk_id: Some(41),
        walk_v2_evidence_generation: 9,
        ..Progress::default()
    };
    let file = directory("old-mailbox").join("walk.json");
    std::fs::write(&file, serde_json::to_vec(&progress).unwrap()).unwrap();
    std::fs::write(
        mailbox_of(&file),
        "{\"redo\":true,\"walk_confirmed\":true,\"walk_id\":41,\"evidence_generation\":9}\n",
    )
    .unwrap();
    let mut walk = at(file, ProductSetup::Present, true);
    assert!(!walk.walk_start_allowed());
    assert!(wait(&mut walk, 6, Some(FACE)).is_empty());
    assert_eq!(walk.committed.walk_v2_evidence_generation, 10);
}

#[test]
fn only_fresh_confirmed_setup_starts_and_a_restart_disarms_it_again() {
    let mut walk = new_walk(
        "confirmed",
        &Progress::default(),
        ProductSetup::Present,
        true,
    );
    assert!(wait(&mut walk, 2, Some(FACE)).is_empty());
    walk.heard("start setup", 2 * SECOND);
    walk.heard("yes", 2 * SECOND + 1);
    assert!(
        !walk.walk_start_allowed(),
        "raw transcript is not start authority"
    );
    let mut rows = Vec::new();
    assert!(walk_v2::talk_words("yes", |_| panic!("unsolicited yes")).is_none());
    assert!(walk_v2::talk_words("start setup", |row| rows.push(row.clone())).is_some());
    assert!(rows.is_empty());
    assert!(!walk.walk_start_allowed());
    assert!(walk_v2::talk_words("yes", |row| rows.push(row.clone())).is_some());
    assert_eq!(rows.len(), 1);
    walk.desired.walk_v2_face_fault_lines = 2;
    walk.desired.walk_v2_face_fault_paused = true;
    walk.apply_mailbox(&rows[0].to_string(), 3 * SECOND);
    assert!(walk.walk_start_allowed());
    assert_eq!(walk.desired.walk_v2_face_fault_lines, 0);
    assert!(!walk.desired.walk_v2_face_fault_paused);
    let notes = wait(&mut walk, 6, Some(FACE));
    assert!(
        notes.iter().any(|line| line == walk_v2::SIT_FIRST),
        "{notes:?}"
    );
    let file = walk.file.clone();
    let old_generation = walk.committed.walk_v2_evidence_generation;
    let previous_confirmation = redo(&walk);
    drop(walk);
    let mut restarted = at(file, ProductSetup::Present, true);
    assert!(restarted.committed.walk_v2_evidence_generation > old_generation);
    assert!(wait(&mut restarted, 100, Some(FACE)).is_empty());
    assert!(!restarted.walk_start_allowed());
    restarted.apply_mailbox(&previous_confirmation.to_string(), 101 * SECOND);
    assert!(!restarted.walk_start_allowed());
}

#[test]
fn completed_legacy_setup_needs_the_exact_redo_phrase_and_a_fresh_yes() {
    for walk_id in [None, Some(0), Some(41)] {
        let completed = Progress {
            steps: Step::IDS
                .into_iter()
                .map(|step| {
                    (
                        step.to_owned(),
                        Kept {
                            outcome: Outcome::Done,
                            at_unix_s: 1,
                            framing: None,
                            offered_at_unix_s: None,
                            later_offers: 0,
                            ended_at_unix_ms: None,
                        },
                    )
                })
                .collect(),
            walk_id,
            sentence_prompts: 1,
            ..Progress::default()
        };
        completed.check().unwrap();
        assert_eq!(completed.walk_id, walk_id);
        let mut walk = new_walk("completed-redo", &completed, ProductSetup::Present, true);
        assert!(wait(&mut walk, 600, None).is_empty());
        assert_eq!(walk.under_way(), Some(false));
        let state = walk_v2::state().unwrap();
        assert!(state.explicit_start_required);
        assert!(state.walk_id.is_some_and(|id| id != 0));
        assert_ne!(state.evidence_generation, 0);
        for words in [
            "Yes.",
            "Hey Lamp, how do I redo the setup?",
            "try again",
            "turn blue",
        ] {
            assert!(walk_v2::talk_words(words, |_| panic!("unasked start")).is_none());
            assert!(!walk.walk_start_allowed());
        }
        let mut posted = Vec::new();
        let phrase = "Hey Lamp, redo the setup.";
        assert!(walk_v2::talk_words(phrase, |row| posted.push(row.clone())).is_some());
        assert!(posted.is_empty(), "the phrase alone is only a question");
        assert!(wait_from(&mut walk, 600 * SECOND, 2, None).is_empty());
        assert!(!walk.walk_start_allowed());
        assert!(walk_v2::talk_words("what time is it", |_| panic!("unrelated line")).is_none());
        assert!(walk_v2::talk_words("Yes.", |_| panic!("stale confirmation")).is_none());
        assert!(!walk.walk_start_allowed());
        assert!(walk_v2::talk_words(phrase, |row| posted.push(row.clone())).is_some());
        assert!(walk_v2::talk_words("Yes.", |row| posted.push(row.clone())).is_some());
        assert_eq!(posted.len(), 1);
        walk.apply_mailbox(&posted[0].to_string(), 602 * SECOND);
        walk.drain_storage_for_test(602 * SECOND);
        assert!(walk.walk_start_allowed());
        assert_eq!(walk.under_way(), Some(true));
        assert_eq!(walk.desired.walk_v2_face_attempts, 0);
        assert!(wait_from(&mut walk, 602 * SECOND, 600, None).len() <= 2);
        assert_eq!(walk.desired.walk_v2_face_attempts, 0);
        assert!(walk.desired.walk_v2_face_fault_lines <= 2);
    }
}

#[test]
fn face_fault_budget_is_compatible_bounded_and_not_a_start_capability() {
    let old: Progress = serde_json::from_value(json!({"steps":{}})).unwrap();
    assert_eq!(old.walk_v2_face_fault_lines, 0);
    assert!(!old.walk_v2_face_fault_paused);
    let value = serde_json::to_value(&old).unwrap();
    assert!(value.get("walk_v2_face_fault_lines").is_none());
    assert!(value.get("walk_v2_face_fault_paused").is_none());
    let mut bounded = Progress {
        walk_v2_face_fault_lines: 2,
        walk_v2_face_fault_paused: true,
        ..old
    };
    assert!(bounded.check().is_ok());
    bounded.walk_v2_face_fault_lines = 3;
    assert!(bounded.check().is_err());
}
