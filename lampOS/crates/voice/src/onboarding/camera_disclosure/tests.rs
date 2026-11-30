use super::*;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

pub(crate) struct Fixture {
    pub paths: storage::Paths,
    pub service: storage::ServiceStorage,
    root: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        Self::hook(Box::new(|_| Ok(())))
    }

    fn hook(hook: Box<dyn FnMut(Tag) -> io::Result<()> + Send>) -> Self {
        let root = std::env::temp_dir().join(format!(
            "camera-disclosure-{}",
            crate::process::boot_text(crate::process::new_boot().unwrap())
        ));
        fs::create_dir(&root).unwrap();
        let paths = storage::Paths {
            progress: root.join("progress.json"),
            checkpoint: root.join("privacy.json"),
            mailbox: root.join("progress.told"),
            near_call: root.join("near.json"),
            room_sounds: root.join("room-sounds.json"),
            room_sounds_group: None,
            noticing_by_default: false,
        };
        let service = storage::ServiceStorage::start_with_hook(paths.clone(), hook).unwrap();
        let fixture = Self {
            paths,
            service,
            root,
        };
        until(|| fixture.service.client().snapshot().unwrap().ready);
        fixture
    }

    pub(crate) fn runner(&self, at_us: u64) -> Runner {
        let mut runner = Runner::new(self.service.client());
        runner.observe_for_test(observation(at_us));
        runner
    }

    pub(crate) fn outcome(&self) -> Option<Outcome> {
        read_record(&path(&self.paths.progress))
            .ok()
            .flatten()
            .map(|r| r.outcome)
    }

    pub(crate) fn flush(&self, runner: &mut Runner, at_us: u64) {
        until(|| {
            runner.poll(at_us);
            !runner.write_pending()
        });
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.service.finish(Duration::from_secs(2));
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !done() {
        assert!(Instant::now() < deadline, "bounded storage wait timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(crate) fn observation(at_us: u64) -> Observation {
    Observation {
        at_us,
        enabled: true,
        configured: true,
        new_setup: false,
        noticing: true,
        present: true,
        daytime: true,
        quiet_room: true,
    }
}

pub(crate) fn local(now_us: u64) -> Local {
    Local {
        now_us,
        allowed: true,
        idle: true,
        quiet_us: UPGRADE_QUIET_US,
    }
}

pub(crate) fn reserve(runner: &mut Runner, source: Source, boot: BootId, at_us: u64) {
    runner.reserve(source, boot, local(at_us));
    until(|| {
        runner.poll(at_us);
        matches!(runner.phase, Phase::Reserved(_))
    });
    assert_eq!(runner.ready(local(at_us), true, true), Some(source));
}

fn boot() -> BootId {
    BootId::new([17; 16]).unwrap()
}
const AT: u64 = 20_000_000;

#[test]
fn setup_and_upgrade_share_one_durable_attempt_for_every_output_outcome() {
    for source in [Source::Setup, Source::Upgrade] {
        for (delivery, outcome) in [
            (super::super::Delivery::Whole, Outcome::Whole),
            (super::super::Delivery::Gapped, Outcome::Gapped),
            (super::super::Delivery::Cut, Outcome::Cut),
            (super::super::Delivery::Unsaid, Outcome::Unsaid),
        ] {
            let fixture = Fixture::new();
            let mut runner = fixture.runner(AT);
            reserve(&mut runner, source, boot(), AT);
            assert_eq!(fixture.outcome(), Some(Outcome::Reserved), "not heard yet");
            let binding = Binding {
                boot: boot(),
                turn: 7,
            };
            assert!(!runner.bind(Binding {
                boot: BootId::new([18; 16]).unwrap(),
                turn: 7
            }));
            assert!(runner.bind(binding));
            assert!(!runner.finish(
                Binding { turn: 8, ..binding },
                super::super::Delivery::Whole,
            ));
            assert!(matches!(runner.phase, Phase::Bound(_)));
            assert!(runner.finish(binding, delivery));
            assert!(!runner.finish(binding, super::super::Delivery::Whole));
            fixture.flush(&mut runner, AT);
            assert_eq!(fixture.outcome(), Some(outcome));
            // Neither redo/progress rewriting nor a new Voice/rollback cycle
            // consumes this sibling. Even legacy progress with no dates/ID.
            for progress in [b"{}".as_slice(), b"{\"walk_id\":0}"] {
                fs::write(&fixture.paths.progress, progress).unwrap();
                let mut restarted = fixture.runner(AT + 1);
                restarted.reserve(Source::Upgrade, boot(), local(AT + 1));
                assert!(matches!(restarted.phase, Phase::Spent));
                assert!(!restarted.wants_setup());
            }
            assert!(
                !write(
                    &fixture.paths.progress,
                    &Record::reserved(source, boot(), AT),
                    true
                )
                .unwrap()
            );
        }
    }
}

#[test]
fn reservation_crash_boundaries_never_replay_or_claim_hearing() {
    for crash in [
        WritePoint::BeforeCreate,
        WritePoint::Created,
        WritePoint::Written,
        WritePoint::FileSynced,
        WritePoint::DirectorySynced,
    ] {
        let fixture = Fixture::new();
        let record = Record::reserved(Source::Setup, boot(), AT);
        let result = write_with(&fixture.paths.progress, &record, true, |at| {
            if at == crash {
                Err(io::Error::other("injected crash"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_err(), "{crash:?} never authorizes dispatch");
        match load(&fixture.paths.progress) {
            Stored::Available => assert_eq!(crash, WritePoint::BeforeCreate),
            Stored::Taken(record) => assert_eq!(record.outcome, Outcome::Reserved),
            Stored::Blocked => assert_eq!(crash, WritePoint::Created),
            Stored::Pending => panic!("disk read is never pending"),
        }
    }
}

#[test]
fn crash_during_outcome_replacement_keeps_consumed_truthful_record() {
    for crash in [
        WritePoint::Created,
        WritePoint::Written,
        WritePoint::FileSynced,
        WritePoint::Renamed,
        WritePoint::DirectorySynced,
    ] {
        let fixture = Fixture::new();
        let mut record = Record::reserved(Source::Upgrade, boot(), AT);
        assert!(write(&fixture.paths.progress, &record, true).unwrap());
        record.binding = Some(Binding {
            boot: boot(),
            turn: 1,
        });
        record.outcome = Outcome::Whole;
        assert!(
            write_with(&fixture.paths.progress, &record, false, |at| {
                if at == crash {
                    Err(io::Error::other("injected crash"))
                } else {
                    Ok(())
                }
            })
            .is_err()
        );
        assert!(matches!(
            fixture.outcome(),
            Some(Outcome::Reserved | Outcome::Whole)
        ));
        assert!(
            !write(
                &fixture.paths.progress,
                &Record::reserved(Source::Setup, boot(), AT),
                true
            )
            .unwrap()
        );
    }
}

#[test]
fn corrupt_unknown_missing_parent_or_nonregular_storage_fails_closed() {
    use std::os::unix::fs::symlink;
    for bytes in [
        b"".as_slice(),
        b"{",
        b"null",
        b"{\"version\":2}",
        &[b'x'; 2049],
    ] {
        let fixture = Fixture::new();
        fs::write(path(&fixture.paths.progress), bytes).unwrap();
        assert_eq!(load(&fixture.paths.progress), Stored::Blocked);
    }
    let fixture = Fixture::new();
    let file = path(&fixture.paths.progress);
    symlink(fixture.root.join("absent"), &file).unwrap();
    assert_eq!(load(&fixture.paths.progress), Stored::Blocked);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert_eq!(load(&fixture.paths.progress), Stored::Blocked);
    fs::remove_dir(&file).unwrap();
    fs::write(file.with_extension("next"), b"orphan").unwrap();
    assert_eq!(load(&fixture.paths.progress), Stored::Blocked);
    assert_eq!(
        load(&fixture.root.join("absent/progress.json")),
        Stored::Blocked
    );
}

#[test]
fn eligibility_requires_positive_fresh_evidence_and_quiet_upgrade_context() {
    let good = observation(AT);
    assert!(good.allows(Source::Upgrade, AT));
    assert!(!good.allows(Source::Upgrade, AT - 1));
    assert!(!good.allows(Source::Upgrade, AT + EVIDENCE_US));
    for bad in [
        Observation {
            enabled: false,
            ..good
        },
        Observation {
            noticing: false,
            ..good
        },
        Observation {
            present: false,
            ..good
        },
    ] {
        assert!(!bad.allows(Source::Setup, AT));
        assert!(!bad.allows(Source::Upgrade, AT));
    }
    for bad in [
        Observation {
            configured: false,
            ..good
        },
        Observation {
            daytime: false,
            ..good
        },
        Observation {
            quiet_room: false,
            ..good
        },
    ] {
        assert!(!bad.allows(Source::Upgrade, AT));
        assert!(
            bad.allows(Source::Setup, AT),
            "a guarded setup does not wait for five-minute room quiet"
        );
    }
    for bad in [
        Local {
            allowed: false,
            ..local(AT)
        },
        Local {
            idle: false,
            ..local(AT)
        },
        Local {
            quiet_us: SETUP_QUIET_US - 1,
            ..local(AT)
        },
    ] {
        assert!(!bad.begins(Source::Setup));
        assert!(!bad.begins(Source::Upgrade));
    }
    assert!(
        !Local {
            quiet_us: UPGRADE_QUIET_US - 1,
            ..local(AT)
        }
        .begins(Source::Upgrade)
    );
    // The shared definition: 22:00 through 06:59, unknown handled by Probe.
    for minute in [0, 6 * 60 + 59, 22 * 60, 1439] {
        assert!(lamp_local_time::quiet_hours(minute));
    }
    for minute in [7 * 60, 21 * 60 + 59] {
        assert!(!lamp_local_time::quiet_hours(minute));
    }
}

#[test]
fn changed_gate_slow_preparation_or_lost_setup_authority_spends_reservation_silently() {
    for changed in 0..5 {
        let fixture = Fixture::new();
        let mut runner = fixture.runner(AT);
        reserve(&mut runner, Source::Setup, boot(), AT);
        let mut local = local(AT);
        let mut setup = true;
        match changed {
            0 => local.now_us += EVIDENCE_US,
            1 => local.allowed = false,
            2 => local.idle = false,
            3 => setup = false,
            _ => runner.observe_for_test(Observation {
                present: false,
                ..observation(AT)
            }),
        }
        assert_eq!(runner.ready(local, setup, false), None);
        fixture.flush(&mut runner, local.now_us);
        assert_eq!(fixture.outcome(), Some(Outcome::Unsaid));
        assert!(!runner.wants_setup());
    }
}

#[test]
fn binding_failure_and_epoch_fence_never_make_another_attempt() {
    let fixture = Fixture::new();
    let mut runner = fixture.runner(AT);
    reserve(&mut runner, Source::Setup, boot(), AT);
    assert!(!runner.bind(Binding {
        boot: boot(),
        turn: 0
    }));
    runner.abandon();
    fixture.flush(&mut runner, AT);
    assert_eq!(fixture.outcome(), Some(Outcome::Unsaid));
    fixture.service.client().fence(None).unwrap();
    runner.poll(AT);
    assert!(!runner.wants_setup());
    runner.reserve(Source::Upgrade, boot(), local(AT));
    assert!(matches!(runner.phase, Phase::Spent));
}

#[test]
fn disclosure_write_failure_isolated_from_progress_and_privacy_storage() {
    let fixture = Fixture::hook(Box::new(|tag| {
        if tag.revision == 2 {
            Err(io::Error::other("camera reserve failed"))
        } else {
            Ok(())
        }
    }));
    let mut runner = fixture.runner(AT);
    runner.reserve(Source::Upgrade, boot(), local(AT));
    until(|| {
        runner.poll(AT);
        runner.fenced
    });
    let snapshot = fixture.service.client().snapshot().unwrap();
    assert!(snapshot.ready && snapshot.failed.is_none());
    assert_eq!(snapshot.camera_disclosure, Stored::Blocked);
    assert!(matches!(
        fixture
            .service
            .client()
            .commit(Default::default(), false)
            .unwrap(),
        Submit::Queued(_)
    ));
    until(|| !fixture.service.client().snapshot().unwrap().busy);
    assert!(
        fixture
            .service
            .client()
            .snapshot()
            .unwrap()
            .failed
            .is_none()
    );
}

#[test]
fn slow_reserve_and_probe_leave_host_sync_poll_under_one_millisecond_p99() {
    // Host scheduling measurement, not a device/acoustic qualification. The
    // worker is deliberately stalled; no timing includes disk or TTS waits.
    for preparation in [false, true] {
        let (entered, seen) = mpsc::sync_channel(1);
        let (release, freed) = mpsc::sync_channel(1);
        let fixture = Fixture::hook(Box::new(move |tag| {
            if tag.revision == 2 {
                entered.send(()).unwrap();
                freed
                    .recv_timeout(Duration::from_secs(3))
                    .map_err(io::Error::other)?;
            }
            Ok(())
        }));
        let mut runner = fixture.runner(AT);
        if preparation {
            fixture.service.client().camera_observe().unwrap();
        } else {
            runner.reserve(Source::Upgrade, boot(), local(AT));
        }
        seen.recv_timeout(Duration::from_secs(2)).unwrap();
        let mut micros = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let start = Instant::now();
            runner.poll(AT);
            std::hint::black_box(runner.wants_setup());
            assert_eq!(runner.ready(local(AT), true, true), None);
            micros.push(start.elapsed().as_nanos());
        }
        release.send(()).unwrap();
        micros.sort_unstable();
        eprintln!(
            "camera disclosure host sync preparation={preparation} p50={}ns p99={}ns max={}ns",
            micros[500], micros[990], micros[999]
        );
        assert!(micros[990] < 1_000_000);
        until(|| !fixture.service.client().snapshot().unwrap().busy);
        runner.poll(AT + EVIDENCE_US);
        assert_eq!(runner.ready(local(AT + EVIDENCE_US), true, true), None);
    }
}

#[test]
fn canonical_line_is_exact_own_words_and_not_a_question_or_tool_request() {
    let note = super::super::said_as_is(WORDS).unwrap();
    assert_eq!(super::super::own_words(&note), Some(WORDS));
    assert!(!WORDS.contains('?'));
    assert!(WORDS.contains("send pictures to the cloud"));
    assert!(WORDS.ends_with("Say stop looking any time."));
}

#[test]
fn service_restart_progress_redo_and_consent_stop_start_keep_the_sibling() {
    let mut fixture = Fixture::new();
    let mut runner = fixture.runner(AT);
    reserve(&mut runner, Source::Setup, boot(), AT);
    runner.abandon();
    fixture.flush(&mut runner, AT);
    let bytes = fs::read(path(&fixture.paths.progress)).unwrap();
    let redone = super::super::Progress::default().redone();
    assert!(matches!(
        fixture.service.client().commit(redone, false).unwrap(),
        Submit::Queued(_)
    ));
    until(|| !fixture.service.client().snapshot().unwrap().busy);
    for key in [
        lamp_msgs::consent::SEEN_ACTIVITY,
        lamp_msgs::consent::FACE_EXPRESSIONS,
    ] {
        let consent = lamp_msgs::consent::file_in(&fixture.root, key).unwrap();
        for state in ["no", "yes"] {
            fs::write(
                &consent,
                serde_json::to_vec(&serde_json::json!({"version":1, key:state})).unwrap(),
            )
            .unwrap();
            assert_eq!(fs::read(path(&fixture.paths.progress)).unwrap(), bytes);
        }
    }
    assert_eq!(
        fixture.service.finish(Duration::from_secs(2)).unwrap(),
        storage::StorageShutdown::Finished
    );
    fixture.service = storage::ServiceStorage::start(fixture.paths.clone()).unwrap();
    until(|| fixture.service.client().snapshot().unwrap().ready);
    let mut restarted = fixture.runner(AT + 1);
    restarted.reserve(Source::Upgrade, boot(), local(AT + 1));
    assert!(matches!(restarted.phase, Phase::Spent));
    assert_eq!(fs::read(path(&fixture.paths.progress)).unwrap(), bytes);
}

#[test]
fn probe_uses_effective_consent_and_does_not_infer_presence_or_room_quiet() {
    let fixture = Fixture::new();
    let mut probe = Probe {
        enabled: true,
        by_default: true,
        consent: fixture.root.clone(),
        setup_done: fixture.root.join("done"),
        new_setup: false,
        presence: None,
        bus: None,
    };
    assert!(
        !probe.observe().noticing,
        "default-on still requires the old-nos migration"
    );
    fs::write(fixture.root.join(lamp_msgs::consent::OLD_NOS_DONE), b"{}").unwrap();
    fs::write(&probe.setup_done, b"done").unwrap();
    let observed = probe.observe();
    assert!(observed.noticing && observed.configured && !observed.new_setup);
    assert!(!observed.present && !observed.quiet_room);
    let seen =
        lamp_msgs::consent::file_in(&fixture.root, lamp_msgs::consent::SEEN_ACTIVITY).unwrap();
    for bytes in [b"{\"seen_activity\":\"no\"}".as_slice(), b"broken"] {
        fs::write(&seen, bytes).unwrap();
        assert!(!probe.observe().noticing);
    }
}
