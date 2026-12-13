//! Owner bookkeeping and actual Unix bus reporting; no device/acoustic claims.
use super::*;
use crate::action_evidence::{CAPABILITIES, Evidence, HandReports, Ledger};
use lamp_audio::ownership::PlaybackCursor;
use lamp_ipc::action_evidence::Reporter;
use lamp_msgs::{
    ActionCapability, ActionCoverage, ActionDone, ActionDoneV2, ActionEffectKind, ActionServer,
    ActionSpeechContext as Context, ActionStopPhase,
};

fn cursor(frame: u64) -> PlaybackCursor {
    PlaybackCursor { epoch: 1, frame }
}
fn accepted(ledger: &mut Ledger, owner: TurnOwner, at: u64) {
    ledger.accepted(owner, 1, cursor(0), cursor(240), 240, 240, at, at, at);
}

#[test]
fn owner_context_needs_pcm_and_uses_inclusive_observed_segment_end() {
    let (_, current, _) = active_reply();
    let mut ledger = Ledger::default();
    assert_eq!(ledger.context(1), Context::Unknown);
    assert_eq!(ledger.context(31_000_000), Context::Unknown);
    // Provider audio/current.playback in this fixture cannot populate it.
    accepted(&mut ledger, current.owner, 32_000_000);
    assert_eq!(ledger.context(32_000_000), Context::Speaking);
    ledger.drained(current.owner, 1, cursor(240), 32_010_000, 32_010_000);
    for delta in [0, 29_999_999, 30_000_000] {
        assert_eq!(ledger.context(32_010_000 + delta), Context::EndedWithin30s);
    }
    assert_eq!(ledger.context(62_010_001), Context::OutsideWindow);
}

#[test]
fn final_retirement_never_extends_a_nonfinal_segment_end() {
    let (_, current, _) = active_reply();
    let mut ledger = Ledger::default();
    accepted(&mut ledger, current.owner, 100);
    ledger.drained(current.owner, 1, cursor(240), 200, 200);
    ledger.drained(current.owner, 1, cursor(240), 400, 400);
    assert_eq!(ledger.context(30_000_201), Context::OutsideWindow);
    // A later actually accepted segment starts speaking again.
    ledger.accepted(
        current.owner,
        2,
        cursor(240),
        cursor(480),
        240,
        240,
        30_000_202,
        30_000_202,
        30_000_202,
    );
    assert_eq!(ledger.context(30_000_202), Context::Speaking);
}

#[test]
fn owner_context_faults_remain_unknown_even_after_thirty_seconds() {
    let (_, current, _) = active_reply();
    for fault in 0..8 {
        let mut ledger = Ledger::default();
        accepted(&mut ledger, current.owner, 100);
        match fault {
            0 => ledger.invalidate(), // reset, failed/missing receipt or worker loss
            1 => {
                assert_eq!(ledger.context(99), Context::Unknown);
            }
            2 => ledger.drained(current.owner, 2, cursor(240), 200, 200),
            3 => ledger.drained(current.owner, 1, cursor(239), 200, 200),
            4 => ledger.drained(current.owner, 1, cursor(240), 99, 200),
            5 => ledger.drained(current.owner, 1, cursor(240), 201, 200),
            7 => ledger.drained(current.owner, 1, cursor(240), 110_101, 110_101),
            _ => ledger.accepted(
                current.owner,
                2,
                cursor(240),
                cursor(500),
                240,
                240,
                200,
                200,
                200,
            ),
        }
        assert_eq!(
            ledger.context(31_000_000),
            Context::Unknown,
            "fault {fault}"
        );
        ledger.drained(current.owner, 1, cursor(240), 32_000_000, 32_000_000);
        assert_eq!(
            ledger.context(63_000_000),
            Context::Unknown,
            "fault {fault}"
        );
    }
}

#[test]
fn missing_acceptance_and_restart_cannot_age_into_outside_window() {
    let (_, current, _) = active_reply();
    let mut ledger = Ledger::default();
    ledger.drained(current.owner, 1, cursor(240), 200, 200);
    assert_eq!(ledger.context(31_000_000), Context::Unknown);
    ledger = Ledger::default();
    assert_eq!(ledger.context(61_000_000), Context::Unknown);
}

fn bus() -> (SessionDirectory, lamp_bus::Bus) {
    let directory = SessionDirectory::create().unwrap();
    let bus = lamp_bus::Bus::new(directory.path.join("evidence")).unwrap();
    (directory, bus)
}
fn evidence(bus: &lamp_bus::Bus) -> Evidence {
    Evidence {
        reporter: Reporter::new(bus, ActionServer::Voice, CAPABILITIES).unwrap(),
        ledger: Ledger::default(),
    }
}

#[test]
fn real_bus_voice_capabilities_never_certify_complete_source_coverage() {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionCoverage::TOPIC, "test", ActionCoverage::TYPE)
        .unwrap();
    let mut evidence = evidence(&bus);
    let (_, current, _) = active_reply();
    accepted(&mut evidence.ledger, current.owner, monotonic_us());
    evidence.cancellation(false).accepted(true);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "no closed Voice coverage checkpoint");
        let message = hears.recv(remaining).unwrap().expect("Voice checkpoint");
        let coverage = ActionCoverage::from_message(&message).unwrap();
        assert_eq!(coverage.server, ActionServer::Voice);
        assert_eq!(
            coverage.capabilities,
            [
                ActionCapability::PlaybackStop,
                ActionCapability::SpeechContext
            ]
        );
        assert!(!coverage.source_known);
        if coverage.terminal_sequence == 1 {
            assert_eq!(coverage.published, 1);
            assert_eq!(coverage.queue_dropped, 0);
            assert_eq!(coverage.publish_failed, 0);
            assert_eq!(coverage.rejected, 0);
            // A closed, lossless prefix still cannot establish absence of
            // events on Voice paths this implementation does not observe.
            break;
        }
    }
}

#[test]
fn real_bus_tap_is_deduplicated_by_the_existing_receiver_and_off_has_no_tickets() {
    for enabled in [false, true] {
        let (_directory, bus) = bus();
        let mut hears = bus
            .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
            .unwrap();
        let mut evidence = enabled.then(|| evidence(&bus));
        let mut controls =
            HandControls::with_test_tap("evidence-clock", monotonic_us() - 400_000).unwrap();
        if let Some(evidence) = &evidence {
            controls.action_reports = Some(HandReports::new(evidence.reporter.clone()));
        }
        let first = controls.poll().unwrap();
        assert!(first.head_tap_at_us.is_some());
        assert!(!first.stop);
        if let Some(evidence) = &mut evidence {
            controls
                .action_reports
                .as_mut()
                .unwrap()
                .finish(evidence, false);
        }
        let second = controls.poll().unwrap();
        assert!(second.head_tap_at_us.is_none());
        if let Some(evidence) = &mut evidence {
            controls
                .action_reports
                .as_mut()
                .unwrap()
                .finish(evidence, false);
            assert_eq!(evidence.reporter.totals().reserved, 1);
            let message = hears.recv(Duration::from_secs(2)).unwrap().unwrap();
            let ActionDoneV2::Observation(row) = ActionDoneV2::from_message(&message).unwrap()
            else {
                panic!("observation");
            };
            assert_eq!(row.v2.effect.effect_kind, ActionEffectKind::PlaybackTap);
            assert_eq!(row.v2.effect.speech_context, Context::Unknown);
            assert_eq!(row.v2.effect.stop_phase, ActionStopPhase::Unknown);
            let value: Value = message.parse().unwrap();
            assert!(value.get("command").is_none());
            assert!(
                !String::from_utf8(message.payload.to_vec())
                    .unwrap()
                    .contains("evidence-clock")
            );
        } else {
            assert!(controls.action_reports.is_none());
        }
        assert!(hears.recv(Duration::from_millis(40)).unwrap().is_none());
    }
}

#[test]
fn real_bus_cancellation_uses_pre_cancel_context_and_failed_send_has_no_acceptance() {
    for failed in [false, true] {
        let (directory, bus) = bus();
        let mut hears = bus
            .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
            .unwrap();
        let mut evidence = evidence(&bus);
        let (mut owner, current, _) = active_reply();
        accepted(
            &mut evidence.ledger,
            current.owner,
            lamp_ipc::monotonic_us(),
        );
        let mut reply = Some(current);
        let (mut speaker, peer) = pair(&directory, "speaker");
        let mut peer = Some(peer);
        if failed {
            drop(peer.take());
        }
        let report = evidence.cancellation(false);
        let result = hand::cancel(
            &mut owner,
            &mut reply,
            &mut speaker.control,
            &mut None,
            &mut VecDeque::new(),
            &mut InputAdmission::default(),
            &mut TurnDetector::default(),
            false,
            monotonic_us(),
            monotonic_us,
        );
        if failed {
            assert!(result.is_err());
            drop(report);
            assert_eq!(evidence.reporter.totals().rejected, 1);
            assert!(hears.recv(Duration::from_millis(40)).unwrap().is_none());
        } else {
            let cancellation = result.unwrap();
            report.accepted(cancellation.cancelled_turn.is_some());
            evidence.invalidate();
            let Some(Control::Authority { snapshot }) =
                peer.as_mut().unwrap().control.receive().unwrap()
            else {
                panic!("authority");
            };
            assert!(snapshot.owner().is_none());
            let message = hears.recv(Duration::from_secs(2)).unwrap().unwrap();
            let ActionDoneV2::Observation(row) = ActionDoneV2::from_message(&message).unwrap()
            else {
                panic!("observation");
            };
            assert_eq!(row.v2.effect.speech_context, Context::Speaking);
            assert_eq!(
                row.v2.effect.stop_phase,
                ActionStopPhase::CancellationAccepted
            );
            assert_eq!(
                evidence.ledger.context(lamp_ipc::monotonic_us()),
                Context::Unknown
            );
        }
    }
}

fn stop_state(at: u64, sequence: u64) -> lamp_msgs::ControlsState {
    use lamp_msgs::{
        ClockStamp, ControlGesture, ControlIntent, ControlSource, ControlsState, Gesture, HoldTier,
    };
    let stamp = ClockStamp {
        clock_id: "evidence-clock".into(),
        at_us: at,
        sequence,
    };
    ControlsState {
        stamp: stamp.clone(),
        session_id: "evidence-controls".into(),
        enabled: true,
        ready: true,
        fault: None,
        buttons: vec![],
        head_active: false,
        base_ready: false,
        base_held_us: None,
        base_tier: HoldTier::None,
        latest_stop: Some(ControlGesture {
            stamp,
            session_id: "evidence-controls".into(),
            source: ControlSource::Button,
            name: "primary".into(),
            gesture: Gesture::Tap,
            intent: ControlIntent::Stop,
            duration_us: 100_000,
            released_us: at,
            enabled: true,
        }),
        latest_mute: None,
        event_sequence: sequence,
        rejected_inputs: 0,
        privacy: None,
        no_privacy_slide: false,
    }
}

#[test]
fn real_bus_two_button_events_in_one_poll_keep_two_recognitions_not_heartbeat_duplicates() {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut evidence = evidence(&bus);
    let at = monotonic_us();
    let (mut controls, sender) = HandControls::with_test_sender("evidence-clock", at).unwrap();
    controls.action_reports = Some(HandReports::new(evidence.reporter.clone()));
    sender.send(stop_state(at, 1));
    sender.send(stop_state(at, 1));
    sender.send(stop_state(at, 2));
    assert!(controls.poll().unwrap().stop);
    controls
        .action_reports
        .as_mut()
        .unwrap()
        .finish(&mut evidence, false);
    assert_eq!(evidence.reporter.totals().reserved, 2);
    for sequence in 1..=2 {
        let message = hears.recv(Duration::from_secs(2)).unwrap().unwrap();
        let ActionDoneV2::Observation(row) = ActionDoneV2::from_message(&message).unwrap() else {
            panic!("observation");
        };
        assert_eq!(row.v2.observation_seq, sequence);
        assert_eq!(row.v2.effect.effect_kind, ActionEffectKind::Stop);
        assert_eq!(row.v2.effect.stop_phase, ActionStopPhase::Recognized);
    }
    assert!(hears.recv(Duration::from_millis(40)).unwrap().is_none());
}

#[test]
fn pending_receipts_override_known_context_and_hand_buffer_is_bounded() {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut evidence = evidence(&bus);
    let (_, current, _) = active_reply();
    accepted(
        &mut evidence.ledger,
        current.owner,
        lamp_ipc::monotonic_us(),
    );
    let mut reports = HandReports::new(evidence.reporter.clone());
    for _ in 0..65 {
        reports.observe(ActionEffectKind::PlaybackTap);
    }
    assert_eq!(evidence.reporter.totals().reserved, 65);
    assert_eq!(evidence.reporter.totals().rejected, 1);
    reports.finish(&mut evidence, true);
    let message = hears.recv(Duration::from_secs(2)).unwrap().unwrap();
    let ActionDoneV2::Observation(row) = ActionDoneV2::from_message(&message).unwrap() else {
        panic!("observation");
    };
    assert_eq!(row.v2.effect.speech_context, Context::Unknown);
}

struct SpeakerReceipts(VecDeque<WorkerEvent>);
impl SpeakerControlIo for SpeakerReceipts {
    fn next_speaker_event(&mut self) -> io::Result<Option<WorkerEvent>> {
        Ok(self.0.pop_front())
    }
    fn publish_speaker_snapshot(&mut self, _: Snapshot) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn coordinator_validates_pcm_then_drain_and_reset_never_proves_output_stopped() {
    let (_directory, bus) = bus();
    // Open the bus reporter before starting the 100 ms output permit.
    let reporter = evidence(&bus);
    let (mut owner, mut current, permit) = active_reply();
    current.voice_level = 37;
    current.media.spoken_audio = true;
    let turn = current.owner;
    let session = current.cloud.session;
    let mut reply = Some(current);
    let mut trace = SessionState::default();
    let (feed, rows) = m2_receipts::Feed::channel(4);
    trace.m2 = Some(feed);
    trace.action_evidence = Some(reporter);
    trace.receipts.admitted(turn, monotonic_us()).unwrap();
    trace.receipts.dispatched(turn, 1).unwrap();
    let mut pending = Some(PendingSpeaker {
        origin: SpeechOrigin::Provider,
        sequence: 1,
        permit,
        accepted: 0,
        final_chunk: true,
        report_due_us: monotonic_us() + 100_000,
    });
    let mut snapshot = owner.snapshot(now()).unwrap();
    let accepted_at = monotonic_us();
    let mut receipts = SpeakerReceipts(VecDeque::from([WorkerEvent::Playback {
        owner: turn,
        turn: turn.turn(),
        sequence: 1,
        first_sample: cursor(0),
        end_sample: cursor(240),
        queued_frames: 240,
        accepted_frames: 240,
        observed_at_us: accepted_at,
        queue_observed_at_us: accepted_at,
    }]));
    let mut mask = PlaybackMask::new(TurnTaking::VadOnly);
    service_speaker_control(
        &mut receipts,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut mask,
        &mut snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    assert!(pending.is_none());
    assert_eq!(
        trace
            .action_evidence
            .as_mut()
            .unwrap()
            .ledger
            .context(monotonic_us()),
        Context::Speaking
    );
    let at = monotonic_us();
    receipts.0.push_back(WorkerEvent::SpeechDrained {
        owner: turn,
        sequence: 1,
        last_sample: cursor(240),
        observed_at_us: at,
    });
    service_speaker_control(
        &mut receipts,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut mask,
        &mut snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    assert_eq!(
        trace
            .action_evidence
            .as_mut()
            .unwrap()
            .ledger
            .context(monotonic_us()),
        Context::EndedWithin30s
    );
    receipts.0.push_back(WorkerEvent::PlaybackClockReset {
        previous: lamp_audio::ownership::QueuedRange {
            epoch: 1,
            retired_through: 0,
            accepted_through: 240,
        },
        next_epoch: 2,
        observed_at_us: monotonic_us(),
    });
    service_speaker_control(
        &mut receipts,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut mask,
        &mut snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    let evidence = trace.action_evidence.as_mut().unwrap();
    assert_eq!(evidence.ledger.context(monotonic_us()), Context::Unknown);
    assert_eq!(evidence.reporter.totals().reserved, 0);
    let write = serde_json::to_value(rows.try_recv().unwrap()).unwrap();
    assert_eq!(write["request"], turn.turn());
    assert_eq!(write["session"], session);
    assert_eq!(write["sequence"], 1);
    assert_eq!(write["chunk_accepted"], 240);
    assert_eq!(write["end_us"], accepted_at + 10_000);
    assert_eq!(write["level"], 37);
    assert_eq!(write["answer"], true);
    let reset = serde_json::to_value(rows.try_recv().unwrap()).unwrap();
    assert_eq!(reset["kind"], "reset");
    assert!(rows.try_recv().is_err());
}

#[test]
fn missing_drain_receipt_expires_to_unknown_instead_of_speaking_forever() {
    let (_, current, _) = active_reply();
    let mut ledger = Ledger::default();
    ledger.accepted(
        current.owner,
        1,
        cursor(0),
        cursor(240),
        240,
        240,
        100,
        100,
        100,
    );
    assert_eq!(ledger.context(110_100), Context::Speaking);
    assert_eq!(ledger.context(110_101), Context::Unknown);
    assert_eq!(ledger.context(31_000_000), Context::Unknown);
}

#[test]
fn action_evidence_host_bookkeeping_latency_with_unread_subscriber() {
    let (_directory, bus) = bus();
    let _unread = bus
        .subscribe_typed(ActionDone::TOPIC, "unread", ActionDone::TYPE)
        .unwrap();
    let mut evidence = evidence(&bus);
    let mut reports = HandReports::new(evidence.reporter.clone());
    let mut times = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let started = Instant::now();
        reports.observe(ActionEffectKind::PlaybackTap);
        reports.finish(&mut evidence, false);
        times.push(started.elapsed().as_nanos());
    }
    let first = times[0];
    times.sort_unstable();
    eprintln!(
        "action evidence host ns: first={first} p50={} p99={} max={} target_p99=100000; receipt reservation + context + bounded enqueue; no device/acoustic boundary",
        times[5_000], times[9_900], times[9_999]
    );
    assert_eq!(evidence.reporter.totals().reserved, 10_000);
}

/// Seed through the coordinator's receipt consumer, so a missing post-cut
/// discard/reset/cue receipt cannot be hidden by test-only invalidation.
struct LastWordsEvidence {
    owner: Controller,
    reply: Option<Reply>,
    pending: Option<PendingSpeaker>,
    trace: SessionState,
}
impl LastWordsEvidence {
    fn new(bus: &lamp_bus::Bus, drained: bool, completed: bool) -> Self {
        let (owner, current, permit) = active_reply();
        let turn = current.owner;
        let mut trace = SessionState::default();
        trace.action_evidence = Some(evidence(bus));
        trace.receipts.admitted(turn, monotonic_us()).unwrap();
        trace.receipts.dispatched(turn, 1).unwrap();
        let mut fixture = Self {
            owner,
            reply: Some(current),
            pending: Some(PendingSpeaker {
                origin: SpeechOrigin::Provider,
                sequence: 1,
                permit,
                accepted: 0,
                final_chunk: true,
                report_due_us: monotonic_us() + 100_000,
            }),
            trace,
        };
        let at = monotonic_us();
        fixture.receipt(WorkerEvent::Playback {
            owner: turn,
            turn: turn.turn(),
            sequence: 1,
            first_sample: cursor(0),
            end_sample: cursor(240),
            queued_frames: 240,
            accepted_frames: 240,
            observed_at_us: at,
            queue_observed_at_us: at,
        });
        assert!(fixture.pending.is_none());
        if drained {
            fixture.receipt(WorkerEvent::SpeechDrained {
                owner: turn,
                sequence: 1,
                last_sample: cursor(240),
                observed_at_us: monotonic_us(),
            });
        }
        if completed {
            assert!(drained);
            fixture.receipt(WorkerEvent::SpeechRetired {
                owner: turn,
                sequence: 1,
                final_sample: cursor(240),
                observed_at_us: monotonic_us(),
            });
            fixture.owner.complete_turn(now(), turn).unwrap();
            fixture.trace.receipts.completed(turn).unwrap();
            fixture.reply = None;
        }
        assert_eq!(
            fixture.evidence().ledger.context(monotonic_us()),
            if drained {
                Context::EndedWithin30s
            } else {
                Context::Speaking
            }
        );
        fixture
    }

    fn evidence(&mut self) -> &mut Evidence {
        self.trace.action_evidence.as_mut().unwrap()
    }

    fn receipt(&mut self, event: WorkerEvent) {
        let mut snapshot = self.owner.snapshot(now()).unwrap();
        service_speaker_control(
            &mut SpeakerReceipts(VecDeque::from([event])),
            &mut self.owner,
            &mut self.reply,
            &mut self.pending,
            &mut PlaybackMask::new(TurnTaking::VadOnly),
            &mut snapshot,
            &mut 0,
            &mut 16,
            &mut self.trace,
            &mut None,
        )
        .unwrap();
    }

    fn cut(&mut self, fail_publish: bool) -> Result<(bool, Snapshot)> {
        cut_for_last_words(
            &mut self.owner,
            &mut self.reply,
            &mut VecDeque::new(),
            &mut self.pending,
            &mut InputAdmission::default(),
            &mut TurnDetector::default(),
            &mut self.trace,
            |state| {
                assert!(state.owner().is_none());
                if fail_publish {
                    Err(io::Error::other("test publish failure"))
                } else {
                    Ok(())
                }
            },
        )
    }

    fn stop(&mut self, directory: &SessionDirectory) {
        let (mut speaker, mut peer) = pair(directory, "speaker");
        let receipt_pending = self.pending.is_some();
        let report = self.evidence().cancellation(receipt_pending);
        let cancellation = hand::cancel(
            &mut self.owner,
            &mut self.reply,
            &mut speaker.control,
            &mut self.pending,
            &mut VecDeque::new(),
            &mut InputAdmission::default(),
            &mut TurnDetector::default(),
            false,
            monotonic_us(),
            monotonic_us,
        )
        .unwrap();
        report.accepted(cancellation.cancelled_turn.is_some());
        assert!(matches!(
            peer.control.receive().unwrap(),
            Some(Control::Authority { .. })
        ));
    }

    fn tap(&mut self) {
        let mut controls =
            HandControls::with_test_tap("evidence-clock", monotonic_us() - 400_000).unwrap();
        controls.action_reports = Some(HandReports::new(self.evidence().reporter.clone()));
        assert!(controls.poll().unwrap().head_tap_at_us.is_some());
        controls
            .action_reports
            .as_mut()
            .unwrap()
            .finish(self.evidence(), false);
    }
}

fn next_effect(hears: &mut lamp_bus::Subscriber) -> lamp_msgs::ActionEffect {
    let message = hears
        .recv(Duration::from_secs(2))
        .unwrap()
        .expect("observation");
    let ActionDoneV2::Observation(row) = ActionDoneV2::from_message(&message).unwrap() else {
        panic!("observation");
    };
    row.v2.effect
}

fn last_words_cut_context(drained: bool, completed: bool) {
    let (directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, drained, completed);
    let mut controls = HandControls::with_test_button_hold(
        "evidence-clock",
        monotonic_us(),
        0,
        &directory.path.join("mute"),
    )
    .unwrap();
    controls.set_sleep_line(true);
    controls.may_say_hold_line();
    assert!(controls.poll().unwrap().hold_line);
    fixture.cut(false).unwrap();
    assert!(fixture.reply.is_none() && fixture.pending.is_none());
    // No speaker event is delivered between the authority cut and either
    // consumer: this is the delayed/absent discard, reset or cue receipt gap.
    fixture.tap();
    fixture.stop(&directory);
    let tap = next_effect(&mut hears);
    let stop = next_effect(&mut hears);
    assert_eq!(tap.effect_kind, ActionEffectKind::PlaybackTap);
    assert_eq!(stop.stop_phase, ActionStopPhase::CancellationAccepted);
    assert_eq!(tap.speech_context, Context::Unknown);
    assert_eq!(stop.speech_context, Context::Unknown);
}

#[test]
fn last_words_cut_accepted_pcm_is_unknown_before_any_speaker_receipt() {
    last_words_cut_context(false, false);
}

#[test]
fn last_words_cut_drained_segment_is_unknown_before_any_speaker_receipt() {
    last_words_cut_context(true, false);
}

#[test]
fn last_words_cut_completed_reply_cannot_reuse_retained_drained_context() {
    last_words_cut_context(true, true);
}

fn last_words_cut_error_context(stale_owner: bool) {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, true, false);
    if stale_owner {
        fixture
            .owner
            .cancel_turn(now(), fixture.reply.as_ref().unwrap().owner)
            .unwrap();
    }
    // StaleOwner fails inside cancel_reply, earlier than publish; the
    // other case reaches publish and fails there instead.
    let error = fixture.cut(!stale_owner).unwrap_err();
    assert_eq!(
        error.to_string(),
        if stale_owner {
            "turn ownership has been revoked or superseded"
        } else {
            "test publish failure"
        }
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Unknown);
}

#[test]
fn last_words_cut_cancel_error_cannot_leave_known_context() {
    last_words_cut_error_context(true);
}

#[test]
fn last_words_cut_publish_error_cannot_leave_known_context() {
    last_words_cut_error_context(false);
}

#[test]
fn last_words_cut_preserves_poll_recognition_but_not_later_stop_acceptance() {
    let (directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, false, false);
    let at = monotonic_us();
    let (mut controls, sender) = HandControls::with_test_sender("evidence-clock", at).unwrap();
    controls.action_reports = Some(HandReports::new(fixture.evidence().reporter.clone()));
    sender.send(stop_state(at, 1));
    assert!(controls.poll().unwrap().stop);
    // The production loop finishes poll recognition before the button-sleep
    // cut, then accepts a coalesced stop after that cut. Keep that ordering.
    controls
        .action_reports
        .as_mut()
        .unwrap()
        .finish(fixture.evidence(), false);
    fixture.cut(false).unwrap();
    fixture.stop(&directory);
    let recognized = next_effect(&mut hears);
    let cancelled = next_effect(&mut hears);
    assert_eq!(recognized.stop_phase, ActionStopPhase::Recognized);
    assert_eq!(recognized.speech_context, Context::Speaking);
    assert_eq!(cancelled.stop_phase, ActionStopPhase::CancellationAccepted);
    assert_eq!(cancelled.speech_context, Context::Unknown);
}

#[test]
fn last_words_cut_later_observation_stays_unknown_until_supervised_restart() {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, true, true);
    fixture.cut(false).unwrap();
    // Even a later valid acceptance cannot repair the poisoned cycle.
    let (_, current, _) = active_reply();
    let at = monotonic_us();
    fixture.evidence().ledger.accepted(
        current.owner,
        1,
        cursor(240),
        cursor(480),
        240,
        240,
        at,
        at,
        at,
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Unknown);
    fixture.evidence().restart();
    assert_eq!(
        fixture.evidence().ledger.context(monotonic_us()),
        Context::Unknown
    );
    accepted(
        &mut fixture.evidence().ledger,
        current.owner,
        monotonic_us(),
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Speaking);
}

#[test]
fn last_words_cut_host_latency_with_reporting_off_and_on() {
    for enabled in [false, true] {
        let (_directory, bus) = bus();
        let mut owner = Controller::new(new_boot().unwrap(), now());
        let mut trace = SessionState::default();
        trace.action_evidence = enabled.then(|| evidence(&bus));
        let mut times = Vec::with_capacity(10_000);
        let mut reply = None;
        let mut queue = VecDeque::new();
        let mut pending = None;
        let mut admission = InputAdmission::default();
        let mut detector = TurnDetector::default();
        for _ in 0..10_000 {
            let started = Instant::now();
            cut_for_last_words(
                &mut owner,
                &mut reply,
                &mut queue,
                &mut pending,
                &mut admission,
                &mut detector,
                &mut trace,
                |_| Ok(()),
            )
            .unwrap();
            times.push(started.elapsed().as_nanos());
        }
        let first = times[0];
        times.sort_unstable();
        eprintln!(
            "last words cut host ns: enabled={enabled} first={first} p50={} p99={} max={} target_p99=100000; idle helper entry to return, no-op authority publisher, no speaker receipt or device boundary",
            times[5_000], times[9_900], times[9_999]
        );
        assert_eq!(trace.action_evidence.is_some(), enabled);
        if let Some(evidence) = trace.action_evidence.as_ref() {
            assert_eq!(evidence.reporter.totals().reserved, 0);
        }
    }
}

fn required_face_cut_context(drained: bool) {
    let (directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, drained, false);
    let current = fixture.reply.as_ref().unwrap().owner;
    let bound = (current.boot(), current.turn());
    let mut walk = crate::onboarding::Onboarding::at(directory.path.join("progress.json"));
    walk.set_walk_v2();
    // The coordinator retains this turn identity after the face flow is fenced.
    assert!(!required_face_output_allowed(
        &mut walk,
        bound,
        Some(bound),
        monotonic_us(),
    ));
    let (mut speaker, mut peer) = pair(&directory, "speaker");
    cut_for_required_face(
        &mut fixture.owner,
        &mut fixture.reply,
        &mut VecDeque::new(),
        &mut fixture.pending,
        &mut fixture.trace,
        |snapshot| {
            assert!(snapshot.owner().is_none());
            speaker.control.send(Control::Authority { snapshot })
        },
    )
    .unwrap();
    assert!(fixture.reply.is_none() && fixture.pending.is_none());
    assert!(matches!(
        peer.control.receive().unwrap(),
        Some(Control::Authority { .. })
    ));
    // No discard/reset receipt arrives between the production authority cut
    // and either real-bus observation. This composes helpers, not a full loop.
    fixture.tap();
    let stop_directory = SessionDirectory::create().unwrap();
    fixture.stop(&stop_directory);
    let tap = next_effect(&mut hears);
    let stop = next_effect(&mut hears);
    assert_eq!(tap.effect_kind, ActionEffectKind::PlaybackTap);
    assert_eq!(stop.stop_phase, ActionStopPhase::CancellationAccepted);
    assert_eq!(tap.speech_context, Context::Unknown);
    assert_eq!(stop.speech_context, Context::Unknown);
}

#[test]
fn required_face_cut_accepted_pcm_is_unknown_before_any_speaker_receipt() {
    required_face_cut_context(false);
}

#[test]
fn required_face_cut_drained_segment_is_unknown_before_any_speaker_receipt() {
    required_face_cut_context(true);
}

fn required_face_cut_error_context(stale_owner: bool) {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, true, false);
    if stale_owner {
        fixture
            .owner
            .cancel_turn(now(), fixture.reply.as_ref().unwrap().owner)
            .unwrap();
    }
    let mut published = false;
    let error = cut_for_required_face(
        &mut fixture.owner,
        &mut fixture.reply,
        &mut VecDeque::new(),
        &mut fixture.pending,
        &mut fixture.trace,
        |_| {
            published = true;
            Err(io::Error::other("test face-cut publish failure"))
        },
    )
    .unwrap_err();
    assert_eq!(published, !stale_owner);
    assert_eq!(
        error.to_string(),
        if stale_owner {
            "turn ownership has been revoked or superseded"
        } else {
            "test face-cut publish failure"
        }
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Unknown);
}

#[test]
fn required_face_cut_cancel_error_cannot_leave_known_context() {
    required_face_cut_error_context(true);
}

#[test]
fn required_face_cut_publish_error_cannot_leave_known_context() {
    required_face_cut_error_context(false);
}

#[test]
fn required_face_cut_late_pcm_stays_unknown_until_supervised_restart() {
    let (_directory, bus) = bus();
    let mut hears = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut fixture = LastWordsEvidence::new(&bus, true, false);
    cut_for_required_face(
        &mut fixture.owner,
        &mut fixture.reply,
        &mut VecDeque::new(),
        &mut fixture.pending,
        &mut fixture.trace,
        |_| Ok(()),
    )
    .unwrap();
    let (_, current, _) = active_reply();
    let at = monotonic_us();
    fixture.evidence().ledger.accepted(
        current.owner,
        1,
        cursor(240),
        cursor(480),
        240,
        240,
        at,
        at,
        at,
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Unknown);
    fixture.evidence().restart();
    assert_eq!(
        fixture.evidence().ledger.context(monotonic_us()),
        Context::Unknown
    );
    accepted(
        &mut fixture.evidence().ledger,
        current.owner,
        monotonic_us(),
    );
    fixture.tap();
    assert_eq!(next_effect(&mut hears).speech_context, Context::Speaking);
}

#[test]
fn required_face_cut_reporting_off_preserves_authority_revocation() {
    let (_directory, bus) = bus();
    let mut fixture = LastWordsEvidence::new(&bus, false, false);
    fixture.trace.action_evidence = None;
    let mut published = false;
    let snapshot = cut_for_required_face(
        &mut fixture.owner,
        &mut fixture.reply,
        &mut VecDeque::new(),
        &mut fixture.pending,
        &mut fixture.trace,
        |snapshot| {
            assert!(snapshot.owner().is_none());
            published = true;
            Ok(())
        },
    )
    .unwrap();
    assert!(published && snapshot.owner().is_none());
    assert!(fixture.reply.is_none() && fixture.pending.is_none());
    assert!(fixture.trace.action_evidence.is_none());
}

#[test]
fn required_face_cut_host_latency_with_reporting_off_and_on() {
    for enabled in [false, true] {
        let (_directory, bus) = bus();
        let mut owner = Controller::new(new_boot().unwrap(), now());
        let mut trace = SessionState::default();
        trace.action_evidence = enabled.then(|| evidence(&bus));
        let mut times = Vec::with_capacity(10_000);
        for _ in 0..10_000 {
            let started = Instant::now();
            cut_for_required_face(
                &mut owner,
                &mut None,
                &mut VecDeque::new(),
                &mut None,
                &mut trace,
                |_| Ok(()),
            )
            .unwrap();
            times.push(started.elapsed().as_nanos());
        }
        let first = times[0];
        times.sort_unstable();
        eprintln!(
            "required face cut host ns: enabled={enabled} first={first} p50={} p99={} max={} target_p99=100000; idle helper entry to return, no-op authority publisher, no speaker receipt or device boundary",
            times[5_000], times[9_900], times[9_999]
        );
        assert_eq!(trace.action_evidence.is_some(), enabled);
        if let Some(evidence) = trace.action_evidence.as_ref() {
            assert_eq!(evidence.reporter.totals().reserved, 0);
        }
    }
}
