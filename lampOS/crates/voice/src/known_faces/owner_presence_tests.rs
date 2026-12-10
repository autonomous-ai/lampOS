//! Process-isolated production refresh regressions: no direct cache publication.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

const CHILD: &str = "LAMP_OWNER_PRESENCE_TEST_CHILD";

fn isolated(name: &str, run: impl FnOnce()) {
    if std::env::var(CHILD).ok().as_deref() == Some(name) {
        run();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("known_faces::owner_presence_tests::{name}"),
            "--nocapture",
        ])
        .env(CHILD, name)
        .env(
            crate::onboarding::walk_v2::ENVIRONMENT,
            if name == "default_off_keeps_legacy_owner_removal" {
                "off"
            } else {
                "on"
            },
        )
        .env_remove(crate::person::ENVIRONMENT)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
}

struct Fixture {
    root: PathBuf,
    file: PathBuf,
    socket: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("op-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(root).unwrap();
        let file = root.join("progress.json");
        let socket = root.join("who.sock");
        std::fs::write(&file, br#"{"steps":{},"owner":"Example Name"}"#).unwrap();
        Self { root, file, socket }
    }
    fn answer(&self, answer: Value) -> std::thread::JoinHandle<()> {
        let listener = UnixListener::bind(&self.socket).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&line).unwrap(),
                json!({"list":true})
            );
            writeln!(stream, "{answer}").unwrap();
        })
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn worker_process_refreshes_owner_without_checkpoint() {
    isolated("worker_process_refreshes_owner_without_checkpoint", || {
        assert_eq!(owner_now(), None, "fresh process, no service publication");
        assert!(!anonymous_attachment_allowed(), "cold process is unknown");
        let f = Fixture::new();
        let before = std::fs::read(&f.file).unwrap();
        let server = f.answer(json!({"people":["Example Name"]}));
        let start = Instant::now();
        refresh_owner(Some(&f.file), Some(&f.socket));
        eprintln!(
            "first production refresh_us={}",
            start.elapsed().as_micros()
        );
        assert_eq!(owner_now().as_deref(), Some("Example Name"));
        assert_eq!(
            crate::app_remember::owners_face_first(),
            vec![memory_person("Example Name")]
        );
        assert_eq!(std::fs::read(&f.file).unwrap(), before);
        assert!(!crate::onboarding::mailbox_of(&f.file).exists());
        server.join().unwrap();
    });
}

impl Fixture {
    fn checkpoint(&self) -> PathBuf {
        self.root
            .join("progress.json.required-face")
            .join("checkpoint.json")
    }
    fn put_checkpoint(&self, bytes: &[u8]) {
        std::fs::create_dir_all(self.checkpoint().parent().unwrap()).unwrap();
        std::fs::write(self.checkpoint(), bytes).unwrap();
    }
    fn serve(
        &self,
        reply: impl FnOnce(Value) -> Value + Send + 'static,
    ) -> std::thread::JoinHandle<()> {
        let _ = std::fs::remove_file(&self.socket);
        let listener = UnixListener::bind(&self.socket).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let answer = reply(serde_json::from_str(&line).unwrap());
            let _ = writeln!(stream, "{answer}");
        })
    }
    fn refresh(&self, reply: Value) {
        let server = self.serve(move |_| reply);
        refresh_owner(Some(&self.file), Some(&self.socket));
        server.join().unwrap();
    }
    fn inspect(&self, present: bool) {
        let server = self.serve(move |request| target_reply(request, present));
        refresh_owner(Some(&self.file), Some(&self.socket));
        server.join().unwrap();
    }
    fn bind_owner(&self) {
        let checkpoint = completed_checkpoint();
        let progress = crate::onboarding::Progress {
            owner: Some("Example Name".into()),
            walk_id: Some(17),
            walk_v2_evidence_generation: 1,
            walk_v2_face_target: Some(checkpoint.binding().target),
            walk_v2_face_receipt: checkpoint.receipt_id(),
            ..Default::default()
        };
        std::fs::write(&self.file, serde_json::to_vec(&progress).unwrap()).unwrap();
        self.put_checkpoint(&checkpoint.encode().unwrap());
    }
}
const PERSON: &str = "p-0123456789abcdef";
const OTHER: &str = "p-fedcba9876543210";
fn trust_fixture() {
    // Only this process/thread's transport fixture: production still requires
    // the lampos UID and lamp-eyes.service. A separate test refuses the host.
    owner_presence::TRUST_TEST_PEER.with(|trust| trust.set(true));
}
fn target_reply(request: Value, present: bool) -> Value {
    use lamp_msgs::required_face::{Reply, Request};
    let Request::InspectTarget { query, target } =
        lamp_msgs::required_face::decode_request(&serde_json::to_vec(&request).unwrap()).unwrap()
    else {
        panic!("bound setups must never use the legacy list");
    };
    assert_eq!(
        target,
        lamp_msgs::required_face::PersonId::new(PERSON)
            .unwrap()
            .target_digest()
    );
    serde_json::from_slice(
        &lamp_msgs::required_face::encode_reply(&Reply::TargetState {
            query,
            target,
            authority: completed_checkpoint().binding().authority,
            revision: 7,
            present,
        })
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn legacy_checkpoint_presence_never_posts_or_erases() {
    isolated("legacy_checkpoint_presence_never_posts_or_erases", || {
        let f = Fixture::new();
        f.put_checkpoint(b"legacy undecodable checkpoint");
        let before = std::fs::read(&f.file).unwrap();
        let checkpoint = std::fs::read(f.checkpoint()).unwrap();
        for (reply, expected) in [
            (json!({"people":["example name"]}), Some("Example Name")),
            (json!({"people":[]}), None),
            (json!({"broken":true}), None),
        ] {
            f.refresh(reply);
            assert_eq!(owner_now().as_deref(), expected);
            assert_eq!(std::fs::read(&f.file).unwrap(), before);
            assert_eq!(std::fs::read(f.checkpoint()).unwrap(), checkpoint);
            assert!(!crate::onboarding::mailbox_of(&f.file).exists());
        }
    });
}

#[test]
fn bound_owner_requires_verified_target_and_matching_stable_alias() {
    isolated(
        "bound_owner_requires_verified_target_and_matching_stable_alias",
        || {
            let f = Fixture::new();
            f.bind_owner();
            trust_fixture();
            f.inspect(true);
            assert_eq!(
                owner_now(),
                None,
                "cold alias must not invent a name-derived memory ID"
            );
            assert!(crate::app_remember::owners_face_first().is_empty());
            note_seen("Example Name", Some(PERSON));
            assert_eq!(owner_now().as_deref(), Some("Example Name"));
            assert_eq!(crate::app_remember::owners_face_first(), [PERSON]);
            // A still exists; B now has the same display alias. Presence of A is
            // true, so only the stable binding can prevent assigning its role to B.
            note_seen("Example Name", Some(OTHER));
            f.inspect(true);
            assert_eq!(owner_now(), None);
            assert!(crate::app_remember::owners_face_first().is_empty());
            note_seen("Example Name", Some(PERSON));
            f.inspect(false);
            assert_eq!(owner_now(), None, "absent A cannot borrow B's same alias");
            assert!(!crate::onboarding::mailbox_of(&f.file).exists());
        },
    );
}

#[test]
fn bound_presence_refuses_unqualified_host_peer_before_request() {
    isolated(
        "bound_presence_refuses_unqualified_host_peer_before_request",
        || {
            let f = Fixture::new();
            f.bind_owner();
            note_seen("Example Name", Some(PERSON));
            let listener = UnixListener::bind(&f.socket).unwrap();
            let server = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut line = String::new();
                assert_eq!(BufReader::new(stream).read_line(&mut line).unwrap(), 0);
            });
            refresh_owner(Some(&f.file), Some(&f.socket));
            server.join().unwrap();
            assert_eq!(owner_now(), None);
        },
    );
}

#[test]
fn delayed_presence_cannot_cross_progress_checkpoint_or_forget() {
    isolated(
        "delayed_presence_cannot_cross_progress_checkpoint_or_forget",
        || {
            let f = Fixture::new();
            for case in ["owner", "generation", "checkpoint", "forget"] {
                std::fs::write(&f.file, br#"{"steps":{},"owner":"Example Name"}"#).unwrap();
                let _ = std::fs::remove_file(f.checkpoint());
                f.refresh(json!({"people":["Example Name"]}));
                assert_eq!(owner_now().as_deref(), Some("Example Name"));
                let file = f.file.clone();
                let checkpoint = f.checkpoint();
                let server = f.serve(move |request| {
                assert_eq!(request, json!({"list":true}));
                match case {
                    "owner" => std::fs::write(file, br#"{"steps":{},"owner":"Other Name"}"#).unwrap(),
                    "generation" => std::fs::write(file, br#"{"steps":{},"owner":"Example Name","walk_v2_evidence_generation":2}"#).unwrap(),
                    "checkpoint" => {
                        std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
                        std::fs::write(checkpoint, serde_json::to_vec(&json!({"schema":2,"erased":lamp_turn_owner::BootId::new([9;16]).unwrap()})).unwrap()).unwrap();
                    }
                    "forget" => owner_forgotten(),
                    _ => unreachable!(),
                }
                json!({"people":["Example Name"]})
            });
                refresh_owner(Some(&f.file), Some(&f.socket));
                server.join().unwrap();
                assert_eq!(owner_now(), None, "{case}");
                assert!(
                    !anonymous_attachment_allowed(),
                    "{case} must not become no-face"
                );
                assert!(!crate::onboarding::mailbox_of(&f.file).exists());
            }
        },
    );
}

#[test]
fn background_start_populates_its_own_process_cache() {
    isolated("background_start_populates_its_own_process_cache", || {
        let f = Fixture::new();
        let server = f.answer(json!({"people":["Example Name"]}));
        let started = Instant::now();
        keep_owner_fresh(Some(f.file.clone()), Some(f.socket.clone()));
        let until = Instant::now() + Duration::from_secs(2);
        while owner_now().is_none() {
            assert!(Instant::now() < until, "worker cache never populated");
            std::thread::park_timeout(Duration::from_millis(1));
        }
        server.join().unwrap();
        eprintln!(
            "background cold presence_us={}",
            started.elapsed().as_micros()
        );
        assert_eq!(
            crate::app_remember::owners_face_first(),
            [memory_person("Example Name")]
        );
    });
}

#[test]
fn slow_presence_keeps_cache_reads_off_io_and_times_out() {
    isolated(
        "slow_presence_keeps_cache_reads_off_io_and_times_out",
        || {
            let f = Fixture::new();
            f.refresh(json!({"people":["Example Name"]}));
            let (arrived, waiting) = std::sync::mpsc::channel();
            let (release, held) = std::sync::mpsc::channel();
            let server = f.serve(move |_| {
                arrived.send(()).unwrap();
                let _ = held.recv_timeout(Duration::from_secs(5));
                json!({"people":["Example Name"]})
            });
            let file = f.file.clone();
            let socket = f.socket.clone();
            let start = Instant::now();
            let refresh = std::thread::spawn(move || refresh_owner(Some(&file), Some(&socket)));
            waiting.recv_timeout(Duration::from_secs(1)).unwrap();
            let mut max = Duration::ZERO;
            let mut over_a_ms = 0;
            for _ in 0..1000 {
                let start = Instant::now();
                assert_eq!(owner_now().as_deref(), Some("Example Name"));
                let took = start.elapsed();
                max = max.max(took);
                over_a_ms += usize::from(took >= Duration::from_millis(1));
            }
            refresh.join().unwrap();
            let elapsed = start.elapsed();
            release.send(()).unwrap();
            server.join().unwrap();
            assert_eq!(owner_now(), None, "v2 timeout does not renew presence");
            assert!(elapsed >= LIST_WITHIN && elapsed < Duration::from_secs(4));
            // Off I/O: a read that waited on the held presence server would
            // take until the refresh gave up (LIST_WITHIN, 3 s), so none comes
            // near it; and the reads are fast, a few at most held up by the
            // host. One read of 1,000 at 1.26 ms failed the old 1 ms bound on
            // a loaded runner (#9674, ARM64 run 48619260708, 11 Dec).
            assert!(max < LIST_WITHIN / 10, "cached read {max:?}");
            assert!(
                over_a_ms <= 10,
                "{over_a_ms} of 1,000 cached reads took 1 ms or more"
            );
            eprintln!(
                "slow total_ms={} cached_read_max_us={}",
                elapsed.as_millis(),
                max.as_micros()
            );
        },
    );
}

mod generated_checkpoint {
    use crate::onboarding::required_face::*;
    use lamp_turn_owner::BootId;
    use sha2::{Digest, Sha256};
    fn digest(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }
    use proof::{Anchor, Capture, Competitor, Distance, Gate, Proof, Verification, Yaw};

    fn boot(n: u8) -> BootId {
        BootId::new([n; 16]).unwrap()
    }

    fn binding() -> Binding {
        Binding {
            attempt: Attempt {
                boot: boot(1),
                number: 1,
            },
            authority: Authority {
                privacy_epoch: 3,
                reset_generation: 4,
            },
            target: proof::PersonId::new(super::PERSON).unwrap().target_digest(),
            verification_bank: None,
            gallery_revision: 6,
            identity_revision: 7,
            recipe: 1,
        }
    }

    fn controller() -> Controller {
        Controller::new(Config { enabled: true }, boot(1), binding().authority)
    }

    fn receipt() -> Receipt {
        let binding = binding();
        let anchors = (0..9)
            .map(|i| Anchor {
                capture: Capture {
                    sequence: i + 1,
                    at_us: i * 500_000,
                },
                yaw: match i % 3 {
                    0 => Yaw::Front,
                    1 => Yaw::Left,
                    _ => Yaw::Right,
                },
                distance: if i < 5 {
                    Distance::Seat
                } else {
                    Distance::Closer
                },
                gate: Gate::ConfirmedFitAlone,
            })
            .collect();
        Receipt {
            binding,
            receipt_id: boot(9),
            committed_revision: 7,
            committed_identity_revision: 8,
            durably_committed: true,
            proof: Proof {
                binding,
                camera_boot: boot(2),
                camera_epoch: 10,
                anchor_set: [8; 32],
                anchors,
                look_away: Capture {
                    sequence: 10,
                    at_us: 4_250_000,
                },
                look_back: Capture {
                    sequence: 11,
                    at_us: 4_500_000,
                },
                verification: std::array::from_fn(|i| Verification {
                    capture: Capture {
                        sequence: 12 + i as u64,
                        at_us: 5_000_000 + i as u64 * 500_000,
                    },
                    score: 0.8,
                    competitor: Competitor::Best(0.2),
                    gate: Gate::ConfirmedFitAlone,
                }),
            },
        }
    }

    fn persist(step: Step) -> Persist {
        step.effects
            .into_iter()
            .find_map(|e| match e {
                Effect::Persist(p) => Some(p),
                _ => None,
            })
            .expect("one pending persistence intent")
    }

    fn acknowledge(c: &mut Controller, p: &Persist) -> Step {
        assert!(c.permits(&Effect::Persist(p.clone())));
        c.persisted(p.token, store::WriteOutcome::Durable(digest(&p.bytes)))
    }

    fn started() -> Controller {
        let mut c = controller();
        let p = persist(c.begin(binding()));
        assert!(matches!(
            acknowledge(&mut c, &p).effects.as_slice(),
            [Effect::NoticeOwed(_)]
        ));
        c
    }

    fn admitted() -> Controller {
        let mut c = started();
        let token = c.notice_started(11).unwrap();
        let p = persist(c.notice_finished(token, Playback::Whole, 10_000));
        assert!(
            matches!(acknowledge(&mut c, &p).effects.as_slice(), [Effect::Begin(b)] if *b == binding())
        );
        c
    }

    fn completed_for_redo() -> Controller {
        let mut c = admitted();
        let p = persist(c.verified(receipt()));
        acknowledge(&mut c, &p);
        assert_eq!(c.state(), State::Complete);
        c
    }

    pub(super) fn completed_checkpoint() -> Checkpoint {
        completed_for_redo().checkpoint().unwrap().clone()
    }
}
use generated_checkpoint::completed_checkpoint;

#[test]
fn owner_snapshot_keeps_ids_across_alias_change_for_all_readers() {
    isolated(
        "owner_snapshot_keeps_ids_across_alias_change_for_all_readers",
        || {
            let f = Fixture::new();
            f.bind_owner();
            trust_fixture();
            note_seen("Example Name", Some(PERSON));
            f.inspect(true);
            let snapshot = owner_snapshot().unwrap();
            let state = OwnerState::Known(snapshot.clone());
            let (name, ids) = crate::person::by_default_snapshot(None).unwrap();
            assert_eq!(name, "Example Name");
            assert_eq!(ids, [PERSON]);
            note_seen("Example Name", Some(OTHER));
            assert_eq!(
                memory_person("Example Name"),
                OTHER,
                "general face resolution remains unchanged"
            );
            assert_eq!(
                crate::person::owner_ids_with_face(Some(&snapshot)),
                [PERSON]
            );
            assert!(crate::person::owner_ids().is_empty());
            assert!(crate::app_remember::owners_face_first().is_empty());
            assert_eq!(crate::person::by_default_snapshot(None), None);
            assert_eq!(
                crate::person::someone_else_by_ids(
                    &ids,
                    Some(1),
                    Some("Example Name"),
                    false,
                    false,
                    None
                ),
                Some("a known face that isn't theirs")
            );
            let t = Instant::now();
            let arrived = crate::attachments::Arrived {
                attach: lamp_msgs::AttachRef {
                    path: "/unused".into(),
                    id: "0123456789abcdef".into(),
                    kind: "photo".into(),
                    mime: "image/jpeg".into(),
                    bytes: 1,
                    sent_at: 0,
                },
                at: t,
                open_at_arrival: true,
                carried: false,
            };
            for (owner, person, accepted) in [
                (
                    crate::attachments::Owner::from_state(&state),
                    Some(PERSON),
                    true,
                ),
                (
                    crate::attachments::Owner::from_state(&state),
                    Some(OTHER),
                    false,
                ),
                (crate::attachments::Owner::Unavailable, None, false),
            ] {
                assert_eq!(
                    crate::attachments::may_carry(
                        &arrived,
                        crate::attachments::Line {
                            owner,
                            person,
                            faces: Some(1)
                        },
                        Some(t),
                        t
                    ),
                    accepted
                );
            }
            // Independent typed setup remains its own source, even when the face
            // association is unavailable; this repair does not redefine it.
            let typed = f.root.join("typed-name");
            std::fs::write(&typed, "Typed Owner").unwrap();
            crate::person::set_for_test(Some(typed));
            assert_eq!(crate::person::owner_ids(), [memory_person("Typed Owner")]);
            assert_eq!(
                crate::app_remember::owners_face_first(),
                [memory_person("Typed Owner")]
            );
            crate::person::set_for_test(None);
        },
    );
}

#[test]
fn actual_app_forget_clears_presence_without_legacy_erasure_or_resurrection() {
    isolated(
        "actual_app_forget_clears_presence_without_legacy_erasure_or_resurrection",
        || {
            use lamp_eyes::required_face::runtime::{Dispatch, Runtime};
            use std::os::unix::fs::PermissionsExt;
            let f = Fixture::new();
            std::fs::set_permissions(&f.root, std::fs::Permissions::from_mode(0o700)).unwrap();
            let people = f.root.join("people.json");
            let mut print = vec![0.0_f32; 128];
            print[0] = 1.0;
            std::fs::write(
                &people,
                serde_json::to_vec(&json!({"version":1,"people":[{
                    "name":"Example Name","id":PERSON,"prints":[print],"added_unix_s":1
                }]}))
                .unwrap(),
            )
            .unwrap();
            std::fs::set_permissions(&people, std::fs::Permissions::from_mode(0o600)).unwrap();
            let mut eyes = Runtime::start(people, std::sync::Arc::new(|| None)).unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            while eyes.person_for_forget(PERSON).is_none() {
                eyes.poll(lamp_ipc::monotonic_us());
                assert!(Instant::now() < until);
                std::thread::park_timeout(Duration::from_millis(1));
            }
            f.refresh(eyes.people_json());
            assert_eq!(owner_now().as_deref(), Some("Example Name"));
            let (Dispatch::Pending(id), metadata) =
                eyes.forget_named(PERSON, lamp_ipc::monotonic_us()).unwrap()
            else {
                panic!("real erase must queue");
            };
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some((_, reply)) = eyes
                    .poll(lamp_ipc::monotonic_us())
                    .into_iter()
                    .find(|(done, _)| *done == id)
                {
                    assert_eq!(metadata.finish(reply)["forgot"], true);
                    break;
                }
                assert!(Instant::now() < until);
                std::thread::park_timeout(Duration::from_millis(1));
            }
            let before = std::fs::read(&f.file).unwrap();
            f.refresh(eyes.people_json());
            assert_eq!(owner_now(), None);
            assert_eq!(std::fs::read(&f.file).unwrap(), before);
            assert!(!crate::onboarding::mailbox_of(&f.file).exists());
            // Authenticated cleanup's durable marker beats still-old progress and
            // any later legacy name, including a re-enrollment with the same alias.
            f.put_checkpoint(
                &serde_json::to_vec(
                    &json!({"schema":2,"erased":lamp_turn_owner::BootId::new([9;16]).unwrap()}),
                )
                .unwrap(),
            );
            let _ = std::fs::remove_file(&f.socket);
            let listener = UnixListener::bind(&f.socket).unwrap();
            listener.set_nonblocking(true).unwrap();
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(owner_now(), None);
            assert!(
                listener.accept().is_err(),
                "marker must reject before inventory exchange"
            );
            assert_eq!(std::fs::read(&f.file).unwrap(), before);
        },
    );
}

#[test]
fn bound_presence_rejects_mismatched_and_older_replies() {
    isolated(
        "bound_presence_rejects_mismatched_and_older_replies",
        || {
            let f = Fixture::new();
            f.bind_owner();
            trust_fixture();
            note_seen("Example Name", Some(PERSON));
            f.inspect(true);
            for case in ["query", "target", "revision", "authority"] {
                let server = f.serve(move |request| {
                    let mut reply = target_reply(request, true);
                    let state = &mut reply["required_face_v1"];
                    match case {
                        "query" => {
                            state["query"] = json!(lamp_turn_owner::BootId::new([99; 16]).unwrap())
                        }
                        "target" => state["target"] = json!(([99_u8; 32])),
                        "revision" => state["revision"] = json!(6),
                        "authority" => state["authority"]["reset_generation"] = json!(1),
                        _ => unreachable!(),
                    }
                    reply
                });
                refresh_owner(Some(&f.file), Some(&f.socket));
                server.join().unwrap();
                assert_eq!(owner_now(), None, "{case}");
                assert!(
                    !anonymous_attachment_allowed(),
                    "{case} must not become no-face"
                );
                assert!(!crate::onboarding::mailbox_of(&f.file).exists());
            }
        },
    );
}

#[test]
fn bound_without_matching_checkpoint_never_falls_back_to_names() {
    isolated(
        "bound_without_matching_checkpoint_never_falls_back_to_names",
        || {
            let f = Fixture::new();
            f.bind_owner();
            trust_fixture();
            note_seen("Example Name", Some(PERSON));
            for bytes in [None, Some(b"legacy".as_slice())] {
                if let Some(bytes) = bytes {
                    f.put_checkpoint(bytes);
                } else {
                    std::fs::remove_file(f.checkpoint()).unwrap();
                }
                let _ = std::fs::remove_file(&f.socket);
                let listener = UnixListener::bind(&f.socket).unwrap();
                listener.set_nonblocking(true).unwrap();
                refresh_owner(Some(&f.file), Some(&f.socket));
                assert_eq!(owner_now(), None);
                assert!(listener.accept().is_err());
            }
        },
    );
}

#[test]
fn default_off_keeps_legacy_owner_removal() {
    isolated("default_off_keeps_legacy_owner_removal", || {
        assert!(!crate::onboarding::walk_v2::on());
        let f = Fixture::new();
        f.refresh(json!({"people":["Example Name"]}));
        assert_eq!(owner_now().as_deref(), Some("Example Name"));
        f.refresh(json!({"people":[]}));
        assert_eq!(owner_now(), None);
        assert_eq!(
            std::fs::read_to_string(crate::onboarding::mailbox_of(&f.file)).unwrap(),
            "{\"face_forgotten\":true,\"owner\":\"Example Name\"}\n"
        );
    });
}

#[test]
fn bound_delayed_progress_and_slow_auth_do_not_renew_owner() {
    isolated(
        "bound_delayed_progress_and_slow_auth_do_not_renew_owner",
        || {
            let f = Fixture::new();
            f.bind_owner();
            trust_fixture();
            note_seen("Example Name", Some(PERSON));
            let mut elapsed = Vec::new();
            for _ in 0..3 {
                let start = Instant::now();
                f.inspect(true);
                elapsed.push(start.elapsed().as_micros());
                assert_eq!(owner_now().as_deref(), Some("Example Name"));
            }
            eprintln!("authenticated first/repeat refresh_us={elapsed:?}");
            let file = f.file.clone();
            let server = f.serve(move |request| {
                let mut progress: Value =
                    serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
                progress["walk_v2_evidence_generation"] = json!(2);
                std::fs::write(&file, serde_json::to_vec(&progress).unwrap()).unwrap();
                target_reply(request, true)
            });
            refresh_owner(Some(&f.file), Some(&f.socket));
            server.join().unwrap();
            assert_eq!(owner_now(), None);
            assert!(
                !anonymous_attachment_allowed(),
                "delayed bound progress is unknown"
            );
            f.inspect(true);
            let (release, held) = std::sync::mpsc::channel();
            let server = f.serve(move |request| {
                let _ = held.recv_timeout(Duration::from_secs(2));
                target_reply(request, true)
            });
            let start = Instant::now();
            refresh_owner(Some(&f.file), Some(&f.socket));
            let elapsed = start.elapsed();
            release.send(()).unwrap();
            server.join().unwrap();
            assert_eq!(owner_now(), None);
            assert_eq!(
                owner_snapshot().unwrap().person,
                None,
                "unavailable is not a no-face fallback"
            );
            assert!(elapsed >= Duration::from_millis(500) && elapsed < Duration::from_millis(1500));
            eprintln!("authenticated slow refresh_ms={}", elapsed.as_millis());
        },
    );
}

fn anonymous_attachment_allowed() -> bool {
    let t = Instant::now();
    let state = owner_state();
    let arrived = crate::attachments::Arrived {
        attach: lamp_msgs::AttachRef {
            path: "/unused".into(),
            id: "0123456789abcdef".into(),
            kind: "photo".into(),
            mime: "image/jpeg".into(),
            bytes: 1,
            sent_at: 0,
        },
        at: t,
        open_at_arrival: true,
        carried: false,
    };
    crate::attachments::may_carry(
        &arrived,
        crate::attachments::Line {
            owner: crate::attachments::Owner::from_state(&state),
            person: None,
            faces: Some(1),
        },
        Some(t),
        t,
    )
}

#[test]
fn only_confirmed_no_face_allows_anonymous_attachment_fallback() {
    isolated(
        "only_confirmed_no_face_allows_anonymous_attachment_fallback",
        || {
            assert_eq!(owner_state(), OwnerState::Unknown);
            assert!(!anonymous_attachment_allowed());
            let f = Fixture::new();
            std::fs::write(&f.file, br#"{"steps":{}}"#).unwrap();
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(owner_state(), OwnerState::NoFace);
            assert!(anonymous_attachment_allowed());
            for bytes in [
                b"legacy checkpoint".to_vec(),
                completed_checkpoint().encode().unwrap(),
                serde_json::to_vec(
                    &json!({"schema":2,"erased":lamp_turn_owner::BootId::new([9;16]).unwrap(),
                    "pending":{"before":([1_u8;32]),"after":([2_u8;32])}}),
                )
                .unwrap(),
            ] {
                f.put_checkpoint(&bytes);
                refresh_owner(Some(&f.file), Some(&f.socket));
                assert_eq!(
                    owner_state(),
                    OwnerState::Unknown,
                    "checkpoint cannot confirm no-face"
                );
                assert!(!anonymous_attachment_allowed());
            }
            f.put_checkpoint(
                &serde_json::to_vec(
                    &json!({"schema":2,"erased":lamp_turn_owner::BootId::new([9;16]).unwrap()}),
                )
                .unwrap(),
            );
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(
                owner_state(),
                OwnerState::NoFace,
                "completed erasure plus clear progress"
            );
            assert!(anonymous_attachment_allowed());
            std::fs::remove_file(f.checkpoint()).unwrap();
            for bytes in [
                b"{".as_slice(),
                br#"{"steps":{},"owner":"Example Name","walk_v2_face_redo":true}"#.as_slice(),
            ] {
                std::fs::write(&f.file, bytes).unwrap();
                refresh_owner(Some(&f.file), Some(&f.socket));
                assert_eq!(owner_state(), OwnerState::Unknown);
                assert!(!anonymous_attachment_allowed());
            }
            std::fs::remove_file(&f.file).unwrap();
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(owner_state(), OwnerState::Unknown);
            assert!(!anonymous_attachment_allowed());
            std::fs::create_dir(&f.file).unwrap();
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(owner_state(), OwnerState::Unknown);
            assert!(!anonymous_attachment_allowed());
            std::fs::remove_dir(&f.file).unwrap();
            std::fs::write(&f.file, br#"{"steps":{},"owner":"Example Name"}"#).unwrap();
            let rename = OwnerRename::begin(
                &ToolCall {
                    id: "1".into(),
                    name: REMEMBER.into(),
                    args: json!({"replace":true,"name":"Other Name"}),
                },
                Some(&f.file),
            )
            .unwrap();
            refresh_owner(Some(&f.file), Some(&f.socket));
            assert_eq!(owner_state(), OwnerState::Unknown);
            assert!(!anonymous_attachment_allowed());
            drop(rename);
            f.refresh(json!({"people":[]}));
            assert!(
                !anonymous_attachment_allowed(),
                "a legacy list cannot affirm no saved owner"
            );
            owner_forgotten();
            assert_eq!(owner_state(), OwnerState::Unknown);
            assert!(!anonymous_attachment_allowed());
        },
    );
}
