use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::{fs::OpenOptionsExt, net::UnixListener};

// This fixture runs the real app erase dispatcher/writer with a closed camera.
// The existing Voice worker fixture supplies the completed enrollment receipt.
fn app_erased_owner_refresh(named: bool, idle: bool) {
    use lamp_eyes::required_face::runtime::{Dispatch, Runtime};
    let mut f = Fixture::new();
    let person = wire::PersonId::new("p-0123456789abcdef").unwrap();
    let people = f.root.join("people.json");
    let mut print = vec![0.0_f32; 128];
    print[0] = 1.0;
    let data = json!({"version":1,"people":[{
        "name":"Generated Person", "id":person.as_str(),
        "prints":[print], "added_unix_s":1
    }]});
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&people)
        .unwrap();
    write!(file, "{data}").unwrap();
    drop(file);
    let mut eyes = Runtime::start(people, Arc::new(|| None)).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while eyes.person_for_forget(person.as_str()).is_none() {
        eyes.poll(lamp_ipc::monotonic_us());
        assert!(Instant::now() < until, "Eyes durable inventory not ready");
        std::thread::park_timeout(Duration::from_millis(1));
    }
    let Dispatch::Immediate(Reply::Authority { authority }) =
        eyes.dispatch(Request::State, lamp_ipc::monotonic_us())
    else {
        panic!("Eyes authority unavailable")
    };
    f.peer.lock().unwrap().authority = Some(authority);
    f.known_source(0);
    f.success();
    f.speak(Delivery::Whole);
    let walk = f.walk.as_mut().unwrap();
    walk.drain_storage_for_test(f.now);
    walk.desired.walk_id = Some(17);
    walk.desired.walk_v2_evidence_generation = 1;
    walk.desired.owner = named.then(|| "Generated Person".to_owned());
    walk.save();
    walk.drain_storage_for_test(f.now);
    assert_eq!(
        walk.committed.walk_v2_face_target,
        Some(person.target_digest())
    );
    assert!(walk.committed.walk_v2_face_receipt.is_some());
    assert!(walk.committed.steps.contains_key(Step::WhoYouAre.name()));
    assert!(std::fs::read(&f.checkpoint).unwrap().len() > 500);

    // Route an actual socket app request through the production parser and
    // app-forget runtime, then expose its inventory through the refresh socket.
    let socket = f.root.join("who.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let mut app = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    writeln!(app, "{}", json!({"forget":person.as_str()})).unwrap();
    let (mut accepted, _) = listener.accept().unwrap();
    let mut line = String::new();
    BufReader::new(&accepted).read_line(&mut line).unwrap();
    let Some(lamp_eyes::who::Ask::Forget(id)) = lamp_eyes::who::ask_of(line.trim().as_bytes())
    else {
        panic!("app request parser");
    };
    let (dispatch, metadata) = eyes.forget_named(&id, lamp_ipc::monotonic_us()).unwrap();
    let Dispatch::Pending(pending) = dispatch else {
        panic!("app erase not queued")
    };
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some((_, reply)) = eyes
            .poll(lamp_ipc::monotonic_us())
            .into_iter()
            .find(|(id, _)| *id == pending)
        {
            writeln!(accepted, "{}", metadata.finish(reply)).unwrap();
            break;
        }
        assert!(Instant::now() < until, "app erase not durable");
        std::thread::park_timeout(Duration::from_millis(1));
    }
    line.clear();
    BufReader::new(app).read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&line).unwrap()["forgot"],
        true
    );
    assert_eq!(eyes.people_json(), json!({"people":[]}));
    // Use the actual v2 refresh path: no name-only legacy notification may
    // substitute for the authenticated target inspection. Ambiguous retained
    // legacy rows have their own refusal regression.
    crate::onboarding::walk_v2::set_on_for_test(true);
    crate::known_faces::refresh_owner_for_test(&f.root.join("progress.json"), &socket);
    crate::onboarding::walk_v2::set_on_for_test(false);
    let mailbox = super::super::super::mailbox_of(&f.root.join("progress.json"));
    let told = std::fs::read_to_string(&mailbox).unwrap_or_default();
    assert!(
        told.trim().is_empty(),
        "v2 refresh emitted a legacy name row"
    );
    eprintln!(
        "checkpoint-red named={named} legacy_mailbox_emitted={}",
        !told.is_empty()
    );
    f.walk.as_mut().unwrap().apply_mailbox(&told, f.now);
    // Old legacy posts can predate v2; qualify this generated copy for the
    // private-store cleanup contract, never silently chmod product files.
    if mailbox.exists() {
        std::fs::set_permissions(&mailbox, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut idle_owner = if idle {
        let owner = f.walk.as_mut().unwrap().fixture_storage.take();
        drop(f.walk.take());
        owner
    } else {
        None
    };
    f.samples.clear();
    f.peer.lock().unwrap().inspection_socket = Some(socket);
    listener.set_nonblocking(true).unwrap();
    let stop_proof = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_server = stop_proof.clone();
    let proof_server = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if stop_server.load(std::sync::atomic::Ordering::Acquire) {
                return;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_millis(500)))
                        .unwrap();
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).unwrap() == 0 {
                        // The real presence reader connects, rejects this
                        // unqualified host peer, and closes before sending.
                        // Only a later authenticated fixture request can
                        // drive the inventory proof below.
                        continue;
                    }
                    let request = wire::decode_request(line.trim().as_bytes()).unwrap();
                    let dispatch = eyes.dispatch(request, lamp_ipc::monotonic_us());
                    let reply = match dispatch {
                        Dispatch::Immediate(reply) => reply,
                        Dispatch::Pending(id) => loop {
                            if let Some((_, reply)) = eyes
                                .poll(lamp_ipc::monotonic_us())
                                .into_iter()
                                .find(|(seen, _)| *seen == id)
                            {
                                break reply;
                            }
                            assert!(Instant::now() < until);
                            std::thread::park_timeout(Duration::from_millis(1));
                        },
                    };
                    eprintln!("real Eyes inspection reply: {reply:?}");
                    let mut bytes = wire::encode_reply(&reply).unwrap();
                    bytes.push(b'\n');
                    stream.write_all(&bytes).unwrap();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("proof accept: {e}"),
            }
            assert!(Instant::now() < until, "no maintenance query");
            std::thread::park_timeout(Duration::from_millis(1));
        }
    });
    let until = Instant::now() + Duration::from_secs(5);
    while std::fs::read_to_string(&f.checkpoint)
        .unwrap()
        .contains("binding")
    {
        if let Some(owner) = &idle_owner {
            f.now += 100_000;
            let measured = Instant::now();
            maintain_idle(f.shared.as_ref().unwrap(), &owner.client(), f.now);
            f.samples.push(measured.elapsed().as_micros());
        } else {
            f.tick(false, false);
        }
        assert!(Instant::now() < until, "no durable checkpoint scrub");
        std::thread::park_timeout(Duration::from_millis(1));
    }
    stop_proof.store(true, std::sync::atomic::Ordering::Release);
    proof_server.join().unwrap();
    // Let the sole transaction acknowledgement reach the setup lease owner.
    for _ in 0..20 {
        if let Some(owner) = &idle_owner {
            f.now += 100_000;
            let measured = Instant::now();
            maintain_idle(f.shared.as_ref().unwrap(), &owner.client(), f.now);
            f.samples.push(measured.elapsed().as_micros());
        } else {
            f.tick(false, false);
        }
        std::thread::park_timeout(Duration::from_millis(1));
    }
    if let Some(owner) = idle_owner.as_mut() {
        assert_eq!(
            owner.finish(Duration::from_secs(1)).unwrap(),
            crate::onboarding::storage::StorageShutdown::Finished
        );
    }
    drop(idle_owner);
    let first = f.samples[0];
    f.samples.sort_unstable();
    let max = *f.samples.last().unwrap();
    let p95 = f.samples[(f.samples.len() * 95 / 100).min(f.samples.len() - 1)];
    eprintln!(
        "checkpoint maintenance named={named} idle={idle} samples={} first_us={first} p95_us={p95} max_us={max}",
        f.samples.len()
    );
    assert!(p95 < 1_000, "main maintenance/apply p95 {p95} us");
    drop(f.walk.take());
    finish(f.shared.take().unwrap()).unwrap();
    let worker = Worker::start_with_known(
        f.checkpoint.clone(),
        Some(f.known.clone()),
        Generated(f.peer.clone()),
    )
    .unwrap();
    f.shared = Some(Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
        required_face::Config { enabled: true },
        boot(91),
        worker,
    )))));
    f.boot = boot(2);
    let mut restored = Onboarding::at(f.root.join("progress.json"));
    restored.set_walk_v2();
    restored.attach_required_face(f.shared.clone(), f.boot, f.now);
    f.walk = Some(restored);
    let walk = f.walk.as_ref().unwrap();
    assert!(
        walk.committed.walk_v2_face_target.is_none(),
        "erased setup target survives production owner-refresh/mailbox/restart (named={named})"
    );
    assert!(walk.committed.walk_v2_face_receipt.is_none());
    assert!(walk.committed.owner.is_none());
    assert!(walk.committed.walk_v2_paused);
    assert!(!walk.committed.walk_v2_name_decided);
    assert!(!walk.committed.steps.contains_key(Step::WhoYouAre.name()));
}

#[test]
fn app_erase_reconciles_persisted_named_setup() {
    app_erased_owner_refresh(true, false);
}
#[test]
fn app_erase_reconciles_persisted_anonymous_setup() {
    app_erased_owner_refresh(false, false);
}

fn completed_for_scrub() -> (Fixture, crate::onboarding::reconcile::Scrub) {
    let mut f = Fixture::new();
    f.known_source(0);
    f.success();
    f.speak(Delivery::Whole);
    let walk = f.walk.as_mut().unwrap();
    walk.desired.walk_id = Some(17);
    walk.desired.walk_v2_evidence_generation = 1;
    walk.desired.owner = Some("Generated Private Owner".into());
    walk.desired.face_again_names = vec![lamp_msgs::known::person_id("Generated Private Owner")];
    walk.desired.near_call_prompts = 1;
    walk.save();
    walk.drain_storage_for_test(f.now);
    let before = walk.committed.clone();
    drop(f.walk.take());
    finish(f.shared.take().unwrap()).unwrap();
    let checkpoint = required_face::store::load(&f.checkpoint).unwrap().unwrap();
    let request = crate::onboarding::reconcile::Scrub {
        progress: f.root.join("progress.json"),
        checkpoint: checkpoint.digest,
        token: boot(44),
        target: before.walk_v2_face_target,
        before,
    };
    (f, request)
}

#[test]
fn checkpoint_scrub_recovers_every_durable_crash_boundary_without_identity_tombstone() {
    use crate::onboarding::reconcile::{marker, scrub, scrub_with};
    for stop in 0..=5 {
        let (f, mut request) = completed_for_scrub();
        let original = std::fs::read(&f.checkpoint).unwrap();
        let name_store = f.root.join("typed-person-name");
        std::fs::write(&name_store, b"Independent typed name").unwrap();
        let result = scrub_with(&f.checkpoint, &request, |boundary| {
            if boundary == stop {
                Err(std::io::Error::other("generated crash"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_err(), "crash boundary {stop}");
        let current = required_face::store::load(&f.checkpoint).unwrap().unwrap();
        request.checkpoint = current.digest;
        request.before =
            serde_json::from_slice(&std::fs::read(&request.progress).unwrap()).unwrap();
        if stop == 0 {
            assert_eq!(current.bytes, original);
            assert!(marker(&current.bytes).is_none());
            // A pre-marker crash requires a fresh authenticated proof. This
            // direct storage test deliberately supplies that original ticket.
        } else {
            assert!(marker(&current.bytes).is_some());
            request.target = None;
        }
        let cleared = scrub(&f.checkpoint, &request).unwrap();
        assert_eq!(cleared.near_call_prompts, 1);
        assert_eq!(
            cleared.steps.get(Step::WhereYouSit.name()),
            request.before.steps.get(Step::WhereYouSit.name())
        );
        assert!(cleared.owner.is_none() && cleared.face_again_names.is_empty());
        assert!(cleared.walk_v2_face_scrub.is_none() && cleared.walk_v2_paused);
        let marker = std::fs::read_to_string(&f.checkpoint).unwrap();
        for private in [
            "binding",
            "target",
            "receipt",
            "proof",
            "before",
            "after",
            "pending",
            "Generated",
        ] {
            assert!(
                !marker.contains(private),
                "retained {private} at boundary {stop}"
            );
        }
        assert_eq!(
            std::fs::read(name_store).unwrap(),
            b"Independent typed name"
        );
        // Repeated recovery of the final marker is idempotent.
        request.checkpoint = required_face::store::load(&f.checkpoint)
            .unwrap()
            .unwrap()
            .digest;
        request.before = cleared.clone();
        request.target = None;
        assert_eq!(scrub(&f.checkpoint, &request).unwrap(), cleared);
    }
}

#[test]
fn checkpoint_scrub_refuses_new_progress_checkpoint_and_ambiguous_private_copies() {
    use crate::onboarding::reconcile::{scrub, scrub_with};
    for conflict in ["progress", "checkpoint", "partial", "symlink", "hardlink"] {
        let (f, request) = completed_for_scrub();
        let original = std::fs::read(&f.checkpoint).unwrap();
        let copy = f
            .checkpoint
            .with_file_name(".required-face-store.tmp-99-99");
        match conflict {
            "progress" => {
                let result = scrub_with(&f.checkpoint, &request, |boundary| {
                    if boundary == 1 {
                        let mut newer = request.before.clone();
                        newer.owner = Some("Newer owner".into());
                        std::fs::write(&request.progress, serde_json::to_vec(&newer).unwrap())?;
                    }
                    Ok(())
                });
                assert!(result.is_err());
                let newer: crate::onboarding::Progress =
                    serde_json::from_slice(&std::fs::read(&request.progress).unwrap()).unwrap();
                assert_eq!(newer.owner.as_deref(), Some("Newer owner"));
                continue;
            }
            "checkpoint" => {
                std::fs::write(&f.checkpoint, b"substituted checkpoint").unwrap();
            }
            "partial" => {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&copy)
                    .unwrap()
                    .write_all(b"partial")
                    .unwrap();
            }
            "symlink" => std::os::unix::fs::symlink(&f.checkpoint, &copy).unwrap(),
            "hardlink" => std::fs::hard_link(&f.checkpoint, &copy).unwrap(),
            _ => unreachable!(),
        }
        assert!(scrub(&f.checkpoint, &request).is_err(), "{conflict}");
        if conflict != "checkpoint" {
            assert_eq!(std::fs::read(&f.checkpoint).unwrap(), original);
        }
        let progress: crate::onboarding::Progress =
            serde_json::from_slice(&std::fs::read(&request.progress).unwrap()).unwrap();
        assert_eq!(progress, request.before);
    }
}

#[test]
fn checkpoint_scrub_erases_owned_legacy_and_scoped_temps() {
    let (f, request) = completed_for_scrub();
    let copy = f
        .checkpoint
        .with_file_name(".required-face-store.tmp-99-99");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&copy)
        .unwrap()
        .write_all(&std::fs::read(&f.checkpoint).unwrap())
        .unwrap();
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    assert!(!copy.exists());
    for entry in std::fs::read_dir(f.checkpoint.parent().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() != ".required-face-store.lock" {
            assert!(!std::fs::read_to_string(path).unwrap().contains("binding"));
        }
    }
}

#[test]
fn inspection_socket_refuses_unqualified_host_peer_before_transmitting() {
    use std::io::Read;
    let f = Fixture::new();
    let path = f.root.join("unauthenticated.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut bytes = [0; 1];
        assert_eq!(
            stream.read(&mut bytes).unwrap(),
            0,
            "private query transmitted to unknown peer"
        );
    });
    let mut socket = Socket {
        path,
        eyes_uid: Some(rustix::process::geteuid().as_raw()),
        verifier: None,
        runtime: tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap(),
    };
    let query = wire::encode_request(&Request::InspectTarget {
        query: boot(21),
        target: [7; 32],
    })
    .unwrap();
    assert_eq!(
        socket.inspect(&query, &mut [0; 4096], Duration::from_millis(500)),
        Err(TransportFault::Unavailable)
    );
    server.join().unwrap();
    for (uid, unit, expected, allowed) in [
        (9, Some("lamp-eyes.service"), Some(9), true),
        (8, Some("lamp-eyes.service"), Some(9), false),
        (9, Some("lamp-voice.service"), Some(9), false),
        (9, None, Some(9), false),
        (9, Some("lamp-eyes.service"), None, false),
    ] {
        let peer = lamp_ipc::caller::Caller {
            pid: 42,
            uid,
            unit: unit.map(str::to_owned),
        };
        assert_eq!(
            lamp_ipc::caller::is_unit_as(Some(&peer), expected, "lamp-eyes.service"),
            allowed
        );
    }
}

#[test]
fn app_erase_reconciles_idle_named_setup_without_onboarding() {
    app_erased_owner_refresh(true, true);
}
#[test]
fn app_erase_reconciles_idle_anonymous_setup_without_onboarding() {
    app_erased_owner_refresh(false, true);
}

#[test]
fn inspection_absence_cannot_clear_present_wrong_or_changed_setup() {
    for change in [
        "present",
        "query",
        "target",
        "unavailable",
        "authority",
        "revision",
        "owner_revision",
        "name",
        "receipt",
        "identity",
        "redo",
        "progress",
        "restart",
        "mailbox",
    ] {
        let mut f = Fixture::new();
        f.success();
        f.speak(Delivery::Whole);
        let walk = f.walk.as_mut().unwrap();
        walk.desired.walk_id = Some(17);
        walk.desired.walk_v2_evidence_generation = 1;
        walk.save();
        walk.drain_storage_for_test(f.now);
        let old_target = walk.committed.walk_v2_face_target;
        let path = f.root.join("inspect.sock");
        let listener = UnixListener::bind(&path).unwrap();
        f.peer.lock().unwrap().inspection_socket = Some(path);
        let (noticed, seen) = std::sync::mpsc::sync_channel(1);
        let (release, released) = std::sync::mpsc::sync_channel(1);
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let Request::InspectTarget { query, target } =
                wire::decode_request(line.trim().as_bytes()).unwrap()
            else {
                panic!("not inspection")
            };
            noticed.send(()).unwrap();
            released.recv_timeout(Duration::from_millis(400)).unwrap();
            let reply = if change == "unavailable" {
                Reply::TargetUnavailable {
                    query,
                    reason: wire::Unavailable::Unsupported,
                }
            } else {
                Reply::TargetState {
                    query: if change == "query" { boot(92) } else { query },
                    target: if change == "target" { [93; 32] } else { target },
                    authority: Authority {
                        privacy_epoch: if change == "authority" { 0 } else { 1 },
                        reset_generation: if change == "revision" { 1 } else { 2 },
                    },
                    revision: if change == "revision" { 0 } else { 2 },
                    present: change == "present",
                }
            };
            let mut bytes = wire::encode_reply(&reply).unwrap();
            bytes.push(b'\n');
            stream.write_all(&bytes).unwrap();
        });
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            f.tick(false, false);
            if seen.try_recv().is_ok() {
                break;
            }
            assert!(Instant::now() < until, "inspection not scheduled: {change}");
            std::thread::park_timeout(Duration::from_millis(1));
        }
        let walk = f.walk.as_mut().unwrap();
        match change {
            "name" => walk.desired.owner = Some("Newer name".into()),
            "receipt" => walk.desired.walk_v2_face_receipt = Some(boot(94)),
            "identity" => walk.desired.walk_v2_face_target = Some([95; 32]),
            "redo" => {
                walk.desired.walk_v2_face_redo = true;
                walk.desired.walk_v2_evidence_generation += 1;
            }
            "progress" => walk.desired.near_call_prompts = 1,
            "owner_revision" => crate::known_faces::owner_forgotten(),
            "restart" => f
                .shared
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .restart_for_voice(boot(96), f.now)
                .unwrap(),
            "mailbox" => walk.apply_mailbox(
                &json!({"face_forgotten":true,"TargetState":{"present":false,"target":old_target}})
                    .to_string(),
                f.now,
            ),
            _ => {}
        }
        // The forged row has no effect. Make the actual authenticated reply
        // stale as well so this case cannot incidentally pass from real proof.
        if change == "mailbox" {
            walk.desired.walk_v2_evidence_generation += 1;
        }
        walk.save();
        release.send(()).unwrap();
        server.join().unwrap();
        for _ in 0..20 {
            f.tick(false, false);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert!(
            std::fs::read_to_string(&f.checkpoint)
                .unwrap()
                .contains("binding"),
            "cleared on {change}"
        );
        assert!(
            !f.shared.as_ref().unwrap().lock().unwrap().privacy_held(),
            "applied stale proof: {change}"
        );
        assert!(
            f.walk
                .as_ref()
                .unwrap()
                .committed
                .walk_v2_face_receipt
                .is_some()
        );
    }
}

#[test]
fn erased_marker_waits_for_current_confirmed_redo_before_fresh_enrollment() {
    let (mut f, request) = completed_for_scrub();
    crate::onboarding::walk_v2::set_on_for_test(true);
    let old_association =
        crate::onboarding::forget::Association::capture(&request.progress).unwrap();
    crate::onboarding::walk_v2::set_on_for_test(false);
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    let worker = Worker::start_with_known(
        f.checkpoint.clone(),
        Some(f.known.clone()),
        Generated(f.peer.clone()),
    )
    .unwrap();
    f.shared = Some(Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
        required_face::Config { enabled: true },
        boot(91),
        worker,
    )))));
    f.boot = boot(2);
    let mut walk = Onboarding::at(f.root.join("progress.json"));
    walk.set_walk_v2();
    walk.attach_required_face(f.shared.clone(), f.boot, f.now);
    f.walk = Some(walk);
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        f.tick(false, false);
        if f.shared
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .maintenance
            .settled()
        {
            break;
        }
        if Instant::now() >= until {
            let driver = f.shared.as_ref().unwrap().lock().unwrap();
            panic!(
                "recovery: {:?}, checkpoint_available={}, storage={:?}, desired={:?}, committed={:?}",
                driver.maintenance,
                driver.maintenance_snapshot().is_some(),
                f.walk.as_ref().unwrap().storage.snapshot().map(|s| (
                    s.ready,
                    s.busy,
                    s.epoch,
                    s.face_scrub,
                    s.failed
                )),
                f.walk.as_ref().unwrap().desired,
                f.walk.as_ref().unwrap().committed
            );
        }
        std::thread::park_timeout(Duration::from_millis(1));
    }
    let walk = f.walk.as_mut().unwrap();
    walk.drain_storage_for_test(f.now);
    walk.apply_mailbox(r#"{"redo":true}"#, f.now);
    assert!(f.shared.as_ref().unwrap().lock().unwrap().privacy_held());
    let proof = json!({"redo":true,"walk_confirmed":true,
        "walk_id":walk.committed.walk_id,
        "evidence_generation":walk.committed.walk_v2_evidence_generation});
    walk.apply_mailbox(&proof.to_string(), f.now);
    assert!(
        walk.face_flow.erased_redo_pending && walk.desired.walk_v2_face_redo,
        "redo refused: {:?}",
        walk.records
    );
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        f.tick(false, false);
        if !f.shared.as_ref().unwrap().lock().unwrap().privacy_held() {
            break;
        }
        if Instant::now() >= until {
            let driver = f.shared.as_ref().unwrap().lock().unwrap();
            let walk = f.walk.as_ref().unwrap();
            panic!(
                "activation: {:?}, pending={}, idle={}, failed={}, ready={:?}, desired={:?}, committed={:?}, records={:?}",
                driver.maintenance,
                walk.face_flow.erased_redo_pending,
                walk.storage_idle(),
                walk.storage_failed,
                walk.storage
                    .snapshot()
                    .map(|s| (s.ready, s.busy, s.epoch, s.face_scrub, s.failed)),
                walk.desired,
                walk.committed,
                walk.records
            );
        }
        std::thread::park_timeout(Duration::from_millis(1));
    }
    assert!(!f.shared.as_ref().unwrap().lock().unwrap().privacy_held());
    assert!(!f.shared.as_ref().unwrap().lock().unwrap().has_receipt());
    assert_eq!(
        f.shared.as_ref().unwrap().lock().unwrap().forget_target(),
        None
    );
    // Persist the new optional name, then restart both owners before the
    // first face checkpoint. A durable fresh marker preserves this new name.
    let walk = f.walk.as_mut().unwrap();
    walk.desired.owner = Some("Newly Confirmed Name".into());
    walk.desired.walk_v2_name_decided = true;
    walk.save();
    walk.drain_storage_for_test(f.now);
    assert!(crate::onboarding::reconcile::fresh(
        &std::fs::read(&f.checkpoint).unwrap()
    ));
    drop(f.walk.take());
    finish(f.shared.take().unwrap()).unwrap();
    let worker = Worker::start_with_known(
        f.checkpoint.clone(),
        Some(f.known.clone()),
        Generated(f.peer.clone()),
    )
    .unwrap();
    f.shared = Some(Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
        required_face::Config { enabled: true },
        boot(97),
        worker,
    )))));
    f.boot = boot(3);
    let mut restored = Onboarding::at(f.root.join("progress.json"));
    restored.set_walk_v2();
    restored.attach_required_face(f.shared.clone(), f.boot, f.now);
    f.walk = Some(restored);
    for _ in 0..20 {
        f.tick(false, false);
        std::thread::park_timeout(Duration::from_millis(1));
    }
    assert_eq!(
        f.walk.as_ref().unwrap().committed.owner.as_deref(),
        Some("Newly Confirmed Name")
    );
    assert!(!f.shared.as_ref().unwrap().lock().unwrap().privacy_held());
    // The person chooses an anonymous fresh identity. Complete the real face
    // worker and ensure a delayed old association cannot attach its old name.
    let mut known_sidecar = f.known.as_os_str().to_owned();
    known_sidecar.push("-required-face-v2");
    match std::fs::remove_file(PathBuf::from(known_sidecar)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("generated known file: {error}"),
    }
    let walk = f.walk.as_mut().unwrap();
    walk.desired.owner = None;
    walk.desired.walk_v2_name_decided = true;
    walk.desired.steps.insert(
        Step::WhereYouSit.name().into(),
        request.before.steps[Step::WhereYouSit.name()].clone(),
    );
    walk.save();
    walk.drain_storage_for_test(f.now);
    walk.led = Some(crate::onboarding::Led {
        step: Step::WhoYouAre,
        asked_us: Some(f.now),
        ..Default::default()
    });
    let reserves = f.reserves();
    f.wait(Intent::Notice);
    assert_eq!(f.reserves(), reserves + 1);
    assert!(!f.walk.as_ref().unwrap().required_face_complete);
    f.success();
    f.speak(Delivery::Whole);
    let walk = f.walk.as_mut().unwrap();
    walk.drain_storage_for_test(f.now);
    assert!(walk.required_face_complete);
    assert_ne!(walk.committed.walk_v2_face_target, request.target);
    assert!(walk.committed.owner.is_none());
    crate::onboarding::walk_v2::set_on_for_test(true);
    assert!(!old_association.post(
        &request.progress,
        json!({"owner_linked":"Generated Private Owner"})
    ));
    crate::onboarding::walk_v2::set_on_for_test(false);
    walk.drain_storage_for_test(f.now);
    assert!(walk.committed.owner.is_none());
    assert!(
        !std::fs::read_to_string(crate::onboarding::mailbox_of(&request.progress))
            .unwrap_or_default()
            .contains("Generated Private Owner")
    );
}

#[test]
fn scrub_removes_attributed_setup_temp_and_keeps_other_mailbox_rows() {
    let (f, request) = completed_for_scrub();
    let next = request.progress.with_extension("storage-next");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)
        .unwrap()
        .write_all(&std::fs::read(&request.progress).unwrap())
        .unwrap();
    let mailbox = crate::onboarding::mailbox_of(&request.progress);
    let other = "{\"unrelated\":\"preserved\"}\n";
    let bound = json!({"walk_id":request.before.walk_id,"evidence_generation":request.before.walk_v2_evidence_generation,
        "face_target":request.target,"name":"Generated Private Owner"});
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&mailbox)
        .unwrap()
        .write_all(format!("{bound}\n{other}").as_bytes())
        .unwrap();
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    assert!(!next.exists());
    assert_eq!(std::fs::read_to_string(mailbox).unwrap(), other);
}

#[test]
fn delayed_real_forget_producer_cannot_reappend_identity_after_scrub() {
    let (f, request) = completed_for_scrub();
    crate::onboarding::walk_v2::set_on_for_test(true);
    let ticket = crate::onboarding::forget::Ticket::capture(&request.progress).unwrap();
    crate::onboarding::walk_v2::set_on_for_test(false);
    let effect = crate::known_faces::VerifiedForget {
        person: wire::PersonId::new("p-0123456789abcdef").unwrap(),
        before: Authority {
            privacy_epoch: 1,
            reset_generation: 1,
        },
        after: Authority {
            privacy_epoch: 1,
            reset_generation: 2,
        },
    };
    assert_eq!(Some(effect.person.target_digest()), request.target);
    let (ready, noticed) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    let progress = request.progress.clone();
    let producer = std::thread::spawn(move || {
        crate::onboarding::walk_v2::set_on_for_test(true);
        // Real tool admission already captured this exact ticket. Model a
        // worker descheduled before posting its acknowledged gallery erase.
        ready.send(()).unwrap();
        blocked.recv_timeout(Duration::from_secs(2)).unwrap();
        ticket.post(&progress, effect, || true);
    });
    noticed.recv_timeout(Duration::from_secs(1)).unwrap();
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    release.send(()).unwrap();
    producer.join().unwrap();
    assert!(!crate::onboarding::mailbox_of(&request.progress).exists());
}

#[test]
fn scrub_preserves_other_targets_with_the_same_display_name() {
    let (f, request) = completed_for_scrub();
    let owner = request.before.owner.as_deref().unwrap();
    let other_target = [67_u8; 32];
    assert_ne!(request.target, Some(other_target));
    let other_rows = [
        json!({"face_target":other_target,"owner_linked":owner}),
        json!({"face_target":other_target,"owner_renamed":{"from":owner,"to":"Other Alias"}}),
        json!({"face_target":other_target,"owner_renamed":{"from":"Other Alias","to":owner}}),
        json!({"face_target":other_target,"face_forgotten":true,"owner":owner}),
    ];
    let retained = other_rows
        .iter()
        .map(|row| format!("{row}\n"))
        .collect::<String>();
    let own = json!({"face_target":request.target,"owner_linked":owner,
        "walk_id":request.before.walk_id,"evidence_generation":777});
    let lines = format!("{own}\n{retained}");
    for path in [
        crate::onboarding::mailbox_of(&request.progress),
        crate::onboarding::mailbox_of(&request.progress).with_extension("storage-taking"),
    ] {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
    }
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    for path in [
        crate::onboarding::mailbox_of(&request.progress),
        crate::onboarding::mailbox_of(&request.progress).with_extension("storage-taking"),
    ] {
        assert_eq!(std::fs::read_to_string(path).unwrap(), retained);
    }
}

#[test]
fn scrub_refuses_name_only_association_without_target_attribution() {
    let (f, request) = completed_for_scrub();
    let path = crate::onboarding::mailbox_of(&request.progress);
    let row = json!({"owner_linked":request.before.owner});
    let lines = format!("{row}\n");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap()
        .write_all(lines.as_bytes())
        .unwrap();
    assert!(crate::onboarding::reconcile::scrub(&f.checkpoint, &request).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), lines);
    assert_eq!(
        serde_json::from_slice::<super::super::super::Progress>(
            &std::fs::read(&request.progress).unwrap()
        )
        .unwrap(),
        request.before
    );
}

#[test]
fn scrub_checks_same_name_attribution_in_retained_ram() {
    for attribution in [
        "target",
        "name",
        "prior-alias",
        "anonymous",
        "receipt",
        "malformed",
    ] {
        let attributed = attribution == "target";
        let (f, mut request) = completed_for_scrub();
        if attribution == "anonymous" {
            request.before.owner = None;
            std::fs::write(
                &request.progress,
                serde_json::to_vec(&request.before).unwrap(),
            )
            .unwrap();
        }
        let mailbox = crate::onboarding::mailbox_of(&request.progress);
        let mut other = json!({"owner_linked":request.before.owner});
        if matches!(attribution, "prior-alias" | "anonymous") {
            other = json!({"owner_linked":"Generated Prior Alias"});
        }
        if attribution == "receipt" {
            other = json!({"face_receipt":boot(9)});
        }
        if attributed {
            other["face_target"] = json!(vec![67_u8; 32]);
        }
        let mut retained = other.to_string();
        if attribution == "malformed" {
            assert_eq!(retained.pop(), Some('}'));
        }
        retained.push('\n');
        let own = json!({"face_target":request.target,"owner_linked":request.before.owner});
        let lines = format!("{own}\n{retained}");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&mailbox)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        let mut owner =
            crate::onboarding::storage::ServiceStorage::start(crate::onboarding::storage::Paths {
                progress: request.progress.clone(),
                checkpoint: f.root.join("privacy-pending.json"),
                mailbox: mailbox.clone(),
                near_call: f.root.join("near-call.json"),
                room_sounds: f.root.join("room-sounds.json"),
                room_sounds_group: None,
                noticing_by_default: false,
            })
            .unwrap();
        let client = owner.client();
        let until = Instant::now() + Duration::from_secs(5);
        while !client.snapshot().unwrap().ready {
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert!(matches!(
            client.read_mailbox().unwrap(),
            crate::onboarding::storage::Submit::Queued(_)
        ));
        while client.snapshot().unwrap().busy {
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        let epoch = client
            .begin_face_scrub(&request.before, request.token, request.target)
            .unwrap()
            .unwrap();
        let cleared = crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
        let result =
            client.finish_face_scrub(request.token, epoch, Ok(cleared), request.target, true);
        let snapshot = client.snapshot().unwrap();
        if attributed {
            result.unwrap();
            assert_eq!(snapshot.mailbox.unwrap().1, retained);
            assert!(snapshot.ready && snapshot.face_scrub.is_none());
        } else {
            assert!(result.is_err());
            assert_eq!(snapshot.mailbox.unwrap().1, lines);
            assert!(!snapshot.ready && snapshot.face_scrub == Some(request.token));
        }
        owner.finish(Duration::from_secs(2)).unwrap();
    }
}

#[test]
fn scrub_refuses_unbound_legacy_alias_even_when_the_current_name_differs_or_is_absent() {
    for named in [true, false] {
        for taking in [false, true] {
            let (f, mut request) = completed_for_scrub();
            request.before.owner = named.then(|| "Generated Current Alias".to_owned());
            std::fs::write(
                &request.progress,
                serde_json::to_vec(&request.before).unwrap(),
            )
            .unwrap();
            let mailbox = crate::onboarding::mailbox_of(&request.progress);
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&mailbox)
                .unwrap();
            // The real legacy producer can append after capturing an earlier
            // alias. Current owner/name equality does not identify its target.
            crate::onboarding::walk_v2::set_on_for_test(false);
            crate::onboarding::owner_linked(&request.progress, "Generated Prior Alias");
            let path = if taking {
                let path = mailbox.with_extension("storage-taking");
                std::fs::rename(&mailbox, &path).unwrap();
                path
            } else {
                mailbox
            };
            let lines = std::fs::read_to_string(&path).unwrap();
            assert!(lines.contains("Generated Prior Alias"));
            let checkpoint = std::fs::read(&f.checkpoint).unwrap();
            assert!(
                crate::onboarding::reconcile::scrub(&f.checkpoint, &request).is_err(),
                "unbound legacy alias was classified as unrelated: named={named}, taking={taking}"
            );
            assert_eq!(std::fs::read_to_string(path).unwrap(), lines);
            assert_eq!(std::fs::read(&f.checkpoint).unwrap(), checkpoint);
        }
    }
}

#[test]
fn scrub_refuses_truncated_disk_rows_without_deleting_their_bytes() {
    for taking in [false, true] {
        let (f, request) = completed_for_scrub();
        let mailbox = crate::onboarding::mailbox_of(&request.progress);
        let path = if taking {
            mailbox.with_extension("storage-taking")
        } else {
            mailbox
        };
        let row = json!({"owner_linked":request.before.owner,"face_target":request.target});
        let mut lines = row.to_string();
        assert_eq!(lines.pop(), Some('}'));
        lines.push('\n');
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        let checkpoint = std::fs::read(&f.checkpoint).unwrap();
        assert!(crate::onboarding::reconcile::scrub(&f.checkpoint, &request).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), lines);
        assert_eq!(std::fs::read(&f.checkpoint).unwrap(), checkpoint);
    }
}

#[test]
fn scrub_attributes_stale_generation_identity_rows_without_executing_them() {
    let (f, _request) = completed_for_scrub();
    let person = wire::PersonId::new("p-0123456789abcdef").unwrap();
    let row = |id: &str, generation| {
        json!({"required_face_forgotten": {
        "ticket":{"walk_id":17,"generation":generation,"receipt":boot(9)},
        "erased":{"person":id,"before":{"privacy_epoch":1,"reset_generation":1},"after":{"privacy_epoch":1,"reset_generation":2}}
    }}).to_string()
    };
    let other = row("p-fedcba9876543210", 1);
    let lines = format!(
        "{}\n{}\n{}\n",
        row(person.as_str(), 1),
        row(person.as_str(), 777),
        other
    );
    let filtered =
        crate::onboarding::reconcile::filter_mailbox(&lines, person.target_digest()).unwrap();
    assert_eq!(filtered, format!("{other}\n"));
    assert!(
        std::fs::read_to_string(&f.checkpoint)
            .unwrap()
            .contains("binding"),
        "filtering never applies absence"
    );
}

#[test]
fn authenticated_present_target_populates_owner_alias_and_late_present_is_fenced() {
    let mut f = Fixture::new();
    f.known_source(0);
    f.success();
    f.speak(Delivery::Whole);
    let walk = f.walk.as_mut().unwrap();
    walk.desired.walk_id = Some(17);
    walk.desired.walk_v2_evidence_generation = 1;
    walk.desired.owner = Some("Generated Face Alias".into());
    walk.save();
    walk.drain_storage_for_test(f.now);
    assert_eq!(
        walk.committed.walk_v2_face_target,
        Some(
            wire::PersonId::new("p-0123456789abcdef")
                .unwrap()
                .target_digest()
        )
    );
    f.tick(false, false);
    // A display alias alone cannot identify a bound owner. Populate the
    // observed stable ID through the real typed-known reader, as the reply
    // worker's face refresher does, rather than publishing an owner directly.
    f.known_source(0);
    let mut known_path = f.known.as_os_str().to_owned();
    known_path.push("-required-face-v2");
    let known_path = PathBuf::from(known_path);
    let mut known: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&known_path).unwrap()).unwrap();
    known["required_face_known_v2"]["display_name"] = json!("Generated Face Alias");
    std::fs::write(&known_path, serde_json::to_vec(&known).unwrap()).unwrap();
    crate::onboarding::walk_v2::set_on_for_test(true);
    let observed = crate::known_faces::FaceObservation::read_required(&f.known).unwrap();
    crate::onboarding::walk_v2::set_on_for_test(false);
    assert_eq!(observed.person(), "p-0123456789abcdef");
    let path = f.root.join("present.sock");
    let listener = UnixListener::bind(&path).unwrap();
    f.peer.lock().unwrap().inspection_socket = Some(path);
    crate::known_faces::owner_forgotten();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let Request::InspectTarget { query, target } =
            wire::decode_request(line.trim().as_bytes()).unwrap()
        else {
            panic!("not inspection")
        };
        let mut bytes = wire::encode_reply(&Reply::TargetState {
            query,
            target,
            authority: Authority {
                privacy_epoch: 1,
                reset_generation: 2,
            },
            revision: 2,
            present: true,
        })
        .unwrap();
        bytes.push(b'\n');
        stream.write_all(&bytes).unwrap();
    });
    let until = Instant::now() + Duration::from_secs(5);
    while crate::known_faces::owner_now().as_deref() != Some("Generated Face Alias") {
        f.tick(false, false);
        assert!(
            Instant::now() < until,
            "authenticated owner association missing"
        );
        std::thread::park_timeout(Duration::from_millis(1));
    }
    server.join().unwrap();
    let typed = f.root.join("typed-name");
    std::fs::write(&typed, "Generated Typed Name\n").unwrap();
    crate::person::set_for_test(Some(typed.clone()));
    let ids = crate::person::owner_ids();
    let face = crate::known_faces::owner_snapshot()
        .unwrap()
        .person
        .expect("authenticated owner stable ID");
    assert_eq!(face, "p-0123456789abcdef");
    assert!(ids.contains(&face));
    assert!(ids.contains(&crate::known_faces::memory_person("Generated Typed Name")));
    let result =
        crate::person::forget_if(&typed, (json!({"forgotten":true}), true), Some(&face), &ids);
    assert_eq!(result.0["name"], "forgotten too");
    assert!(!typed.exists());
    crate::person::set_for_test(None);
    let old = crate::known_faces::owner_revision().unwrap();
    crate::known_faces::owner_forgotten();
    assert!(!crate::known_faces::publish_owner_present(
        Some("Generated Face Alias"),
        old,
        None,
    ));
    assert_eq!(crate::known_faces::owner_now(), None);
    assert!(
        std::fs::read_to_string(&f.checkpoint)
            .unwrap()
            .contains("binding")
    );
}

#[test]
fn scrub_waits_for_validated_producer_append_then_removes_identity() {
    let (f, request) = completed_for_scrub();
    crate::onboarding::walk_v2::set_on_for_test(true);
    let ticket = crate::onboarding::forget::Ticket::capture(&request.progress).unwrap();
    crate::onboarding::walk_v2::set_on_for_test(false);
    let effect = crate::known_faces::VerifiedForget {
        person: wire::PersonId::new("p-0123456789abcdef").unwrap(),
        before: Authority {
            privacy_epoch: 1,
            reset_generation: 1,
        },
        after: Authority {
            privacy_epoch: 1,
            reset_generation: 2,
        },
    };
    let (validated, validation) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    let progress = request.progress.clone();
    let producer = std::thread::spawn(move || {
        crate::onboarding::walk_v2::set_on_for_test(true);
        ticket.post_after_validation(
            &progress,
            effect,
            || true,
            || {
                validated.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(2)).unwrap();
            },
        );
    });
    validation.recv_timeout(Duration::from_secs(1)).unwrap();
    let checkpoint = f.checkpoint.clone();
    let progress = request.progress.clone();
    let (started, starting) = std::sync::mpsc::sync_channel(1);
    let (done, completion) = std::sync::mpsc::sync_channel(1);
    let scrubber = std::thread::spawn(move || {
        started.send(()).unwrap();
        let result = crate::onboarding::reconcile::scrub(&checkpoint, &request);
        done.send(result.is_ok()).unwrap();
        result
    });
    starting.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(
        completion.recv_timeout(Duration::from_millis(50)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    );
    assert!(
        std::fs::read_to_string(&f.checkpoint)
            .unwrap()
            .contains("binding")
    );
    release.send(()).unwrap();
    producer.join().unwrap();
    assert!(completion.recv_timeout(Duration::from_secs(2)).unwrap());
    scrubber.join().unwrap().unwrap();
    let mailbox = crate::onboarding::mailbox_of(&progress);
    assert!(
        std::fs::read_to_string(mailbox)
            .unwrap_or_default()
            .trim()
            .is_empty()
    );
    assert!(
        !std::fs::read_to_string(progress)
            .unwrap()
            .contains("Generated Private Owner")
    );
    assert!(
        !std::fs::read_to_string(&f.checkpoint)
            .unwrap()
            .contains("binding")
    );
}

#[test]
fn authenticated_inspection_slow_peer_uses_existing_half_second_bound() {
    let f = Fixture::new();
    let path = f.root.join("slow-inspection.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let (release, wait) = std::sync::mpsc::sync_channel(1);
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        assert!(matches!(
            wire::decode_request(line.trim().as_bytes()),
            Ok(Request::InspectTarget { .. })
        ));
        wait.recv_timeout(Duration::from_secs(2)).unwrap();
    });
    let mut socket = Socket {
        path,
        eyes_uid: Some(rustix::process::geteuid().as_raw()),
        verifier: Some(|peer, uid| peer.is_some_and(|p| Some(p.uid) == uid)),
        runtime: tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap(),
    };
    let query = wire::encode_request(&Request::InspectTarget {
        query: boot(22),
        target: [7; 32],
    })
    .unwrap();
    let started = Instant::now();
    assert_eq!(
        socket.inspect(&query, &mut [0; 4096], required_face::driver::RPC_DEADLINE),
        Err(TransportFault::Timeout)
    );
    let elapsed = started.elapsed();
    release.send(()).unwrap();
    server.join().unwrap();
    eprintln!(
        "authenticated slow-peer transport deadline_ms=500 elapsed_us={}",
        elapsed.as_micros()
    );
    assert!(elapsed >= Duration::from_millis(450) && elapsed < Duration::from_secs(1));
}

#[test]
fn owner_association_producers_cannot_rebind_or_repopulate_after_scrub() {
    let (f, request) = completed_for_scrub();
    crate::onboarding::walk_v2::set_on_for_test(true);
    let association = crate::onboarding::forget::Association::capture(&request.progress).unwrap();
    assert!(association.post(
        &request.progress,
        json!({"owner_renamed":{"from":"Generated Private Owner","to":"Generated New Alias"}})
    ));
    let mailbox = crate::onboarding::mailbox_of(&request.progress);
    let row: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&mailbox).unwrap()).unwrap();
    assert_eq!(row["face_target"], json!(request.target));
    assert_eq!(
        row["face_receipt"],
        json!(request.before.walk_v2_face_receipt)
    );
    crate::onboarding::reconcile::scrub(&f.checkpoint, &request).unwrap();
    assert!(!association.post(
        &request.progress,
        json!({"owner_linked":"Generated Private Owner"})
    ));
    crate::onboarding::owner_linked(&request.progress, "Generated Private Owner");
    crate::onboarding::owner_renamed(
        &request.progress,
        "Generated Private Owner",
        "Generated New Alias",
    );
    assert!(std::fs::read_to_string(&mailbox).unwrap().trim().is_empty());
    crate::onboarding::walk_v2::set_on_for_test(false);
    let mut walk = Onboarding::at(request.progress.clone());
    walk.set_walk_v2();
    walk.apply_mailbox(
        &json!({"owner_linked":"Generated Private Owner"}).to_string(),
        f.now,
    );
    walk.apply_mailbox(&row.to_string(), f.now);
    walk.drain_storage_for_test(f.now);
    assert!(walk.committed.owner.is_none());
    assert!(walk.committed.walk_v2_face_target.is_none());
    assert!(walk.committed.walk_v2_face_receipt.is_none());
}

#[test]
fn interrupted_scrub_rejects_delayed_producer_and_recovers_mailbox_without_consumer() {
    let (mut f, mut request) = completed_for_scrub();
    // Use the production checkpoint location for the real producer's durable
    // erase fence; no active Onboarding consumes or discards mailbox rows.
    let directory = f.root.join("progress.json.required-face");
    private_directory(&directory).unwrap();
    let path = directory.join("checkpoint.json");
    std::fs::rename(&f.checkpoint, &path).unwrap();
    f.checkpoint = path;
    crate::onboarding::walk_v2::set_on_for_test(true);
    let association = crate::onboarding::forget::Association::capture(&request.progress).unwrap();
    let forget_ticket = crate::onboarding::forget::Ticket::capture(&request.progress).unwrap();
    assert!(
        crate::onboarding::reconcile::scrub_with(&f.checkpoint, &request, |boundary| {
            if boundary == 1 {
                Err(std::io::Error::other("generated interruption after marker"))
            } else {
                Ok(())
            }
        })
        .is_err()
    );
    let posted = association.post(
        &request.progress,
        json!({"owner_linked":"Generated Private Owner"}),
    );
    forget_ticket.post(
        &request.progress,
        crate::known_faces::VerifiedForget {
            person: wire::PersonId::new("p-0123456789abcdef").unwrap(),
            before: Authority {
                privacy_epoch: 1,
                reset_generation: 1,
            },
            after: Authority {
                privacy_epoch: 1,
                reset_generation: 2,
            },
        },
        || true,
    );
    eprintln!("interrupted-scrub delayed_real_association_posted={posted}");
    crate::onboarding::walk_v2::set_on_for_test(false);
    let mailbox = crate::onboarding::mailbox_of(&request.progress);
    if !posted {
        assert!(
            std::fs::read_to_string(&mailbox)
                .unwrap_or_default()
                .trim()
                .is_empty(),
            "verified forget producer crossed erased marker"
        );
        // Retained rows from the vulnerable interrupted attempt must also be
        // recovered; refusing only future producers is insufficient.
        let row = json!({"owner_linked":"Generated Private Owner", "walk_id":request.before.walk_id,
            "evidence_generation":request.before.walk_v2_evidence_generation,
            "face_target":request.target,"face_receipt":request.before.walk_v2_face_receipt});
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&mailbox)
            .unwrap()
            .write_all(format!("{row}\n").as_bytes())
            .unwrap();
    }
    request.target = None;
    let mut owner =
        crate::onboarding::storage::ServiceStorage::start(crate::onboarding::storage::Paths {
            progress: request.progress.clone(),
            checkpoint: f.root.join("privacy-pending.json"),
            mailbox: mailbox.clone(),
            near_call: f.root.join("near-call.json"),
            room_sounds: f.root.join("room-sounds.json"),
            room_sounds_group: None,
            noticing_by_default: false,
        })
        .unwrap();
    // Poll the real storage mailbox into RAM first. Its ordinary reader
    // removes the disk copy, so recovery must scrub the retained snapshot too.
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let snapshot = owner.client().snapshot().unwrap();
        if snapshot.ready && !snapshot.busy {
            break;
        }
        assert!(Instant::now() < until);
        std::thread::park_timeout(Duration::from_millis(1));
    }
    assert!(matches!(
        owner.client().read_mailbox().unwrap(),
        crate::onboarding::storage::Submit::Queued(_)
    ));
    loop {
        let snapshot = owner.client().snapshot().unwrap();
        if !snapshot.busy {
            assert!(
                snapshot
                    .mailbox
                    .as_ref()
                    .is_some_and(|(_, lines)| lines.contains("Generated Private Owner"))
            );
            break;
        }
        assert!(Instant::now() < until);
        std::thread::park_timeout(Duration::from_millis(1));
    }
    let worker = Worker::start_with_known(
        f.checkpoint.clone(),
        Some(f.known.clone()),
        Generated(f.peer.clone()),
    )
    .unwrap();
    let shared = Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
        required_face::Config { enabled: true },
        boot(99),
        worker,
    ))));
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        f.now += 100_000;
        maintain_idle(&shared, &owner.client(), f.now);
        if shared.lock().unwrap().maintenance.settled() {
            break;
        }
        assert!(
            Instant::now() < until,
            "pending marker recovery did not settle"
        );
        std::thread::park_timeout(Duration::from_millis(1));
    }
    let snapshot = owner.client().snapshot().unwrap();
    assert_eq!(
        owner.finish(Duration::from_secs(1)).unwrap(),
        crate::onboarding::storage::StorageShutdown::Finished
    );
    finish(shared).unwrap();
    let disk = std::fs::read_to_string(&mailbox).unwrap_or_default();
    assert!(
        disk.trim().is_empty(),
        "interrupted recovery retained mailbox identity: {disk}"
    );
    assert!(
        snapshot
            .mailbox
            .as_ref()
            .is_none_or(|(_, bytes)| bytes.trim().is_empty()),
        "retained storage mailbox identity"
    );
    let progress = snapshot.progress.unwrap();
    assert!(
        progress.owner.is_none()
            && progress.walk_v2_face_target.is_none()
            && progress.walk_v2_face_receipt.is_none()
    );
    assert!(
        !posted,
        "producer accepted old progress after durable erase marker"
    );
}

#[test]
fn interrupted_recovery_refuses_private_rows_when_old_target_is_no_longer_attributable() {
    let (f, mut request) = completed_for_scrub();
    assert!(
        crate::onboarding::reconcile::scrub_with(&f.checkpoint, &request, |boundary| {
            if boundary == 2 {
                Err(std::io::Error::other(
                    "generated interruption after progress",
                ))
            } else {
                Ok(())
            }
        })
        .is_err()
    );
    let mailbox = crate::onboarding::mailbox_of(&request.progress);
    let row = json!({"owner_linked":"Unattributed old alias", "face_target":vec![6;32]});
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&mailbox)
        .unwrap()
        .write_all(
            format!(
                "{row}
"
            )
            .as_bytes(),
        )
        .unwrap();
    request.checkpoint = required_face::store::load(&f.checkpoint)
        .unwrap()
        .unwrap()
        .digest;
    request.before = serde_json::from_slice(&std::fs::read(&request.progress).unwrap()).unwrap();
    request.target = None;
    assert!(crate::onboarding::reconcile::scrub(&f.checkpoint, &request).is_err());
    assert_eq!(
        std::fs::read_to_string(&mailbox).unwrap(),
        format!(
            "{row}
"
        )
    );
    assert!(crate::onboarding::reconcile::marker(&std::fs::read(&f.checkpoint).unwrap()).is_some());
}
