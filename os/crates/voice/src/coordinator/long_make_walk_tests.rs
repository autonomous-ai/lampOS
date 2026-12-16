//! Generated control and local-IPC checks for the actual long-make completion
//! boundary. No model, installation, lamp audio or skill-success evidence runs.
use super::*;

struct Case {
    _clock: crate::scenario_clock::Scope,
    owner: Controller,
    reply: Option<Reply>,
    news: Option<(u64, String)>,
    finish: LongMakeFinishState,
}

impl Case {
    fn new() -> Self {
        let clock =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
        let (mut owner, mut reply, _) = super::tests::active_reply();
        owner
            .playback_ended(now(), reply.playback.take().unwrap())
            .unwrap();
        reply.pcm.clear();
        reply.provider_idle = true;
        reply.generation_done = true;
        reply.cloud.outcome = Some(RequestOutcome::Complete);
        assert!(reply.whole_provider_output(&None));
        let news = Some((reply.owner.turn(), format!("ready {}", "a".repeat(64))));
        Self {
            _clock: clock,
            owner,
            reply: Some(reply),
            news,
            finish: LongMakeFinishState::default(),
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        self.owner.snapshot(now()).unwrap()
    }

    fn step(
        &mut self,
        send: impl FnMut(&ProviderInput) -> io::Result<()>,
    ) -> io::Result<LongMakeWait> {
        let snapshot = self.snapshot();
        self.step_at(true, snapshot, send)
    }

    fn step_at(
        &mut self,
        enabled: bool,
        snapshot: Snapshot,
        send: impl FnMut(&ProviderInput) -> io::Result<()>,
    ) -> io::Result<LongMakeWait> {
        long_make_finish_step(
            &mut self.finish,
            LongMakeBoundary {
                enabled,
                reply: self.reply.as_ref(),
                speaker_pending: &None,
                news: self.news.as_ref(),
                snapshot,
                now_us: monotonic_us(),
            },
            send,
        )
    }

    fn acknowledge(&mut self, request: u64, key: &str) {
        self.finish.acknowledge(request, key, monotonic_us());
    }

    fn elapse_with_capture(&mut self, mut us: u64) {
        // Healthy input renewals continue during the bounded background wait.
        // This is logical scenario time, not a host or acoustic measurement.
        while us > 0 {
            let advance = us.min(100_000);
            let until = MonoTime::from_micros(monotonic_us() + 500_000);
            self.owner
                .set_capture(now(), CaptureState::RetainingUntil(until))
                .unwrap();
            self.owner
                .set_admission(now(), AdmissionState::OpenUntil(until))
                .unwrap();
            crate::scenario_clock::elapse_in_pass(Duration::from_micros(advance)).unwrap();
            us -= advance;
        }
    }
}

fn no_send(_: &ProviderInput) -> io::Result<()> {
    panic!("no activation may be sent at this boundary")
}

#[test]
fn real_ipc_keeps_owner_until_exact_ack_and_never_posts_success() {
    let directory = SessionDirectory::create().unwrap();
    let (mut worker, mut peer) =
        Worker::command_fixture(&directory.path, "provider", "exec sleep 60");
    let mut case = Case::new();
    let original = case.reply.as_ref().unwrap().owner;
    let (request, key) = case.news.clone().unwrap();
    assert!(
        case.step(|input| worker.channels.data.send(input))
            .unwrap()
            .waiting
    );
    let Some(ProviderInput::LongMakeHeard {
        request: sent,
        privacy_generation,
        key: sent_key,
    }) = peer.data.receive().unwrap()
    else {
        panic!("the real data channel must carry one activation attempt")
    };
    assert_eq!((sent, sent_key), (request, key.clone()));
    assert_eq!(privacy_generation, case.snapshot().microphone_generation());
    assert_eq!(case.snapshot().owner(), Some(original));

    for (wrong_request, wrong_key) in [(request + 1, key.clone()), (request, "ready wrong".into())]
    {
        peer.data
            .send(ProviderOutput::LongMakeFinished {
                request: wrong_request,
                key: wrong_key,
            })
            .unwrap();
        let Some(ProviderOutput::LongMakeFinished { request, key }) =
            worker.channels.data.receive().unwrap()
        else {
            panic!("the generated worker reply must arrive")
        };
        case.acknowledge(request, &key);
        assert!(case.step(no_send).unwrap().waiting);
        assert_eq!(case.snapshot().owner(), Some(original));
    }
    peer.data
        .send(ProviderOutput::LongMakeFinished {
            request,
            key: key.clone(),
        })
        .unwrap();
    let Some(ack @ ProviderOutput::LongMakeFinished { .. }) =
        worker.channels.data.receive().unwrap()
    else {
        panic!("the exact generated worker acknowledgement must arrive")
    };
    let encoded = serde_json::to_value(&ack).unwrap();
    for field in ["outcome", "step", "made", "success"] {
        assert!(
            encoded.get(field).is_none(),
            "ACK is not success: {encoded}"
        );
    }
    case.acknowledge(request, &key);
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    assert_eq!(
        case.snapshot().owner(),
        Some(original),
        "ACK itself retires nothing"
    );
    // This is the real owner API used only after the loop's wait is released.
    case.owner.complete_turn(now(), original).unwrap();
    assert!(case.snapshot().owner().is_none());
    case.finish.clear();
    case.acknowledge(request, &key);
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    assert!(peer.data.receive::<ProviderInput>().unwrap().is_none());
}

#[test]
fn gapped_cut_incomplete_or_unplayed_output_never_arms_activation() {
    for fault in 0..5 {
        let mut case = Case::new();
        let current = case.reply.as_mut().unwrap();
        match fault {
            0 => current.playback_gaps = 1,
            1 => current.cloud.outcome = None,
            2 => current.had_audio = false,
            3 => current.pcm.push_back(123),
            4 => current.provider_idle = false,
            _ => unreachable!(),
        }
        assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
        assert!(case.finish.pending.is_none());
    }
    let mut case = Case::new();
    let mut trace = SessionState::default();
    cancel_reply(&mut case.owner, &mut case.reply, &mut trace, "test_cut").unwrap();
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    assert!(case.snapshot().owner().is_none());
}

#[test]
fn full_socket_retries_only_until_one_send_and_unsent_ack_is_ignored() {
    let mut case = Case::new();
    let (request, key) = case.news.clone().unwrap();
    assert!(
        case.step(|_| Err(io::ErrorKind::WouldBlock.into()))
            .unwrap()
            .waiting
    );
    let deadline = case.finish.pending.as_ref().unwrap().deadline_us;
    case.acknowledge(request, &key);
    assert!(!case.finish.pending.as_ref().unwrap().acknowledged);
    case.elapse_with_capture(100_000);
    let mut sends = 0;
    assert!(
        case.step(|_| {
            sends += 1;
            Ok(())
        })
        .unwrap()
        .waiting
    );
    assert_eq!(sends, 1);
    assert_eq!(case.finish.pending.as_ref().unwrap().deadline_us, deadline);
    for _ in 0..3 {
        assert!(case.step(no_send).unwrap().waiting);
    }
    case.acknowledge(request, &key);
    case.acknowledge(request, &key);
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    case.finish.clear();
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
}

#[test]
fn original_ten_second_deadline_rejects_late_ack_and_reports_timeout_once() {
    let mut case = Case::new();
    let (request, key) = case.news.clone().unwrap();
    assert!(case.step(|_| Ok(())).unwrap().waiting);
    let deadline = case.finish.pending.as_ref().unwrap().deadline_us;
    case.elapse_with_capture(9_999_999);
    assert!(case.step(no_send).unwrap().waiting);
    case.elapse_with_capture(1);
    assert_eq!(monotonic_us(), deadline);
    case.acknowledge(request, &key);
    assert!(!case.finish.pending.as_ref().unwrap().acknowledged);
    assert_eq!(
        case.step(no_send).unwrap(),
        LongMakeWait {
            waiting: false,
            timed_out: Some(request)
        }
    );
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    case.finish.clear();
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
}

#[test]
fn privacy_and_interruption_revoke_without_waiting_for_activation_ack() {
    for muted in [true, false] {
        let mut case = Case::new();
        let (request, key) = case.news.clone().unwrap();
        assert!(case.step(|_| Ok(())).unwrap().waiting);
        if muted {
            let revoked = revoke_for_mute(&mut case.owner, &mut case.reply, |_| Ok(()));
            assert!(revoked.unpublished.is_none());
            assert!(crate::privacy_bus::denied_only(case.snapshot()));
        } else {
            let mut trace = SessionState::default();
            cancel_reply(
                &mut case.owner,
                &mut case.reply,
                &mut trace,
                "test_interrupted",
            )
            .unwrap();
        }
        assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
        assert!(case.finish.pending.is_none());
        assert!(case.snapshot().owner().is_none());
        case.acknowledge(request, &key);
        assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    }
}

#[test]
fn expired_authority_clears_pending_and_fresh_same_owner_cannot_rearm() {
    let mut case = Case::new();
    let old = case.snapshot();
    let original = old.owner().unwrap();
    assert!(case.step(|_| Ok(())).unwrap().waiting);
    case.elapse_with_capture(old.expires_at().as_micros() - monotonic_us());
    assert_eq!(
        case.step_at(true, old, no_send).unwrap(),
        LongMakeWait::default()
    );
    assert!(case.finish.pending.is_none());
    assert_eq!(case.snapshot().owner(), Some(original));
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
}

#[test]
fn disabled_or_wrong_news_never_dispatches_and_same_turn_cannot_change_package() {
    let mut case = Case::new();
    let snapshot = case.snapshot();
    assert_eq!(
        case.step_at(false, snapshot, no_send).unwrap(),
        LongMakeWait::default()
    );
    case.news.as_mut().unwrap().0 += 1;
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    case.news.as_mut().unwrap().0 -= 1;
    let key = case.news.as_ref().unwrap().1.clone();
    for bad in [String::new(), "a".repeat(161), "ready\ninvalid".into()] {
        case.news.as_mut().unwrap().1 = bad;
        assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    }
    case.news.as_mut().unwrap().1 = key.clone();
    assert!(case.step(|_| Ok(())).unwrap().waiting);
    case.news.as_mut().unwrap().1 = format!("ready {}", "b".repeat(64));
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
    case.news.as_mut().unwrap().1 = key;
    assert_eq!(case.step(no_send).unwrap(), LongMakeWait::default());
}

#[test]
fn transport_failure_is_not_success_or_an_acknowledgement() {
    let mut case = Case::new();
    let error = case
        .step(|_| Err(io::ErrorKind::BrokenPipe.into()))
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    let pending = case.finish.pending.as_ref().unwrap();
    assert!(!pending.sent && !pending.acknowledged);
}
