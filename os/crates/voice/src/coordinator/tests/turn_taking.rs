//! Deterministic tests of the production observation/decision/commit functions.
use super::*;
use crate::{activity::START_BLOCKS, turn_taking::TAIL_US};
use pai_audio::ownership::PlaybackCursor;
use std::{cell::RefCell, rc::Rc};

thread_local! {
    static CLOCK: RefCell<std::rc::Weak<crate::scenario_clock::Scope>> =
        const { RefCell::new(std::rc::Weak::new()) };
}

/// All live harnesses on this test thread share their dated history. The last
/// one releases the scope, including when a test shadows an earlier harness.
fn fixture_clock() -> Rc<crate::scenario_clock::Scope> {
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        if let Some(scope) = clock.upgrade() {
            return scope;
        }
        let scope = Rc::new(
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 600_000_000).unwrap(),
        );
        *clock = Rc::downgrade(&scope);
        scope
    })
}

struct Harness {
    owner: Controller,
    reply: Option<Reply>,
    mask: PlaybackMask,
    detector: TurnDetector,
    admission: InputAdmission,
    trace: SessionState,
    lineage: CaptureLineage,
    base: u64,
    sequence: u64,
    /// The microphone's and the admission's leases renewed with each block.
    renew: bool,
    /// Each block heard by the mask with echo evidence, nothing playing, as
    /// the loop hears it (`hear_capture_block`), and whose reply it heard.
    echo: bool,
    heard_reply: Option<TurnOwner>,
    _clock: Rc<crate::scenario_clock::Scope>,
}
impl Harness {
    /// Duplex with the first answer still pending and renewed input leases.
    fn duplex(lag: u64) -> Self {
        let mut h = Self::with_lag(TurnTaking::Duplex, lag);
        h.admission = InputAdmission::with_hold(crate::admission::Hold::DUPLEX);
        h.renew = true;
        h.mask = PlaybackMask::duplex();
        h.echo = true;
        h.reply.as_mut().unwrap().pcm.clear();
        h
    }
    fn new(policy: TurnTaking) -> Self {
        Self::with_lag(policy, 500_000)
    }
    fn with_lag(policy: TurnTaking, lag: u64) -> Self {
        let clock = fixture_clock();
        let base = monotonic_us() - lag;
        let time = MonoTime::from_micros(base);
        let mut owner = Controller::new(new_boot().unwrap(), time);
        owner
            .set_microphone_permission(time, Permission::Allowed)
            .unwrap();
        let until = MonoTime::from_micros(base + 900_000);
        owner
            .set_capture(time, CaptureState::RetainingUntil(until))
            .unwrap();
        owner
            .set_admission(time, AdmissionState::OpenUntil(until))
            .unwrap();
        let turn = owner.admit(time, AdmittedInput::NewTurn).unwrap();
        let plan = owner
            .plan_output(time, turn, OutputKind::Speech, None)
            .unwrap();
        owner.input_ended(time, turn).unwrap();
        let lineage = CaptureLineage {
            worker: new_boot().unwrap(),
            epoch: 1,
            dsp_epoch: 1,
            privacy_generation: owner.snapshot(time).unwrap().microphone_generation(),
        };
        let reply = Reply {
            owner: turn,
            cloud: submitted_request(),
            local_input_ended: true,
            plan,
            playback: None,
            pcm: vec![7; 480].into(),
            generation_done: false,
            provider_idle: false,
            input_sequence: 1,
            setup_input: None,
            had_audio: false,
            unspoken_lead: 0,
            voice_level: 0,
            told_stop: None,
            final_chunk: None,
            playback_gaps: 0,
            gap_zeros: GapZeros::default(),
            notice: Default::default(),
            media: Default::default(),
            local_only: None,
            reminder: None,
            say: None,
            news: Vec::new(),
            news_not_heard: None,
            down_line_said: false,
            make_waiting: false,
            stayed_quiet: false,
            last_provider_audio_at_us: None,
            start: pai_audio::playout::StartGate::new(0),
            need: pai_audio::playout::StartNeed::default(),
            handed: 0,
            sounded: false,
        };
        Self {
            owner,
            reply: Some(reply),
            mask: PlaybackMask::new(policy),
            detector: TurnDetector::default(),
            admission: InputAdmission::default(),
            trace: SessionState::default(),
            lineage,
            base,
            sequence: 0,
            renew: false,
            echo: false,
            heard_reply: None,
            _clock: clock,
        }
    }
    fn old(&self) -> TurnOwner {
        self.reply.as_ref().unwrap().owner
    }
    fn dispatch(&mut self, offset: u64) {
        self.mask
            .dispatched(self.old(), 1, self.base + offset, 240)
            .unwrap();
    }
    fn accepted(&mut self, written: u64, received: u64) {
        self.mask
            .accepted(
                self.old(),
                1,
                PlaybackCursor {
                    epoch: 1,
                    frame: 480,
                },
                PlaybackCursor {
                    epoch: 1,
                    frame: 720,
                },
                240,
                self.base + written,
                self.base + written,
                self.base + received,
            )
            .unwrap();
    }
    fn drain(&mut self, offset: u64) {
        self.mask
            .drained(
                self.old(),
                1,
                PlaybackCursor {
                    epoch: 1,
                    frame: 720,
                },
                self.base + offset,
                self.base + offset,
            )
            .unwrap();
    }
    fn feed(&mut self, offset: u64, score: f32) -> Result<Option<Accepted>> {
        self.feed_received(offset, offset, score)
    }
    fn feed_received(
        &mut self,
        offset: u64,
        received: u64,
        score: f32,
    ) -> Result<Option<Accepted>> {
        self.sequence += 1;
        let at_us = self.base + received;
        if self.renew {
            let time = MonoTime::from_micros(at_us);
            let until = MonoTime::from_micros(at_us + 900_000);
            self.owner
                .set_capture(time, CaptureState::RetainingUntil(until))?;
            self.owner
                .set_admission(time, AdmissionState::OpenUntil(until))?;
        }
        let read_us = self.base + offset;
        let context = AdmissionContext {
            capture: self.lineage,
            authority: self.owner.snapshot(MonoTime::from_micros(at_us))?,
        };
        let observation = ObservedAudio {
            sequence: self.sequence,
            captured_at_us: read_us,
            samples: [self.sequence as i16; 160],
        };
        let quiet = super::duplex::evidence(200, None);
        let evidence = Some(&quiet);
        let heard = if self.echo {
            let (heard, yielded) = hear_capture_block(
                &mut self.mask,
                &self.reply,
                &mut self.heard_reply,
                self.sequence,
                read_us,
                score,
                evidence,
                at_us,
                &mut self.trace,
            )?;
            if yielded {
                self.detector.reach_back();
            }
            heard
        } else {
            score
        };
        let (update, _) = observe_prospective_heard(
            &mut self.mask,
            &mut self.detector,
            &mut self.admission,
            context,
            observation,
            read_us - 10_000,
            heard,
            evidence.is_some().then_some(score),
            at_us,
        )?;
        if let Some(r) = update.rejection {
            record_input_rejection(&mut self.trace, r)?;
        }
        let candidate = match update.step {
            AdmissionStep::Candidate(c) => Some(c),
            AdmissionStep::None => self
                .admission
                .pending_evidence(at_us, AcceptanceBasis::DirectedSessionVadOnly)
                .map(|(c, _)| c),
            AdmissionStep::Rejected(r) => {
                record_input_rejection(&mut self.trace, r)?;
                None
            }
            _ => None,
        };
        match candidate {
            Some(c) => decide_prospective_input(
                &self.mask,
                &mut self.detector,
                &mut self.admission,
                c,
                context,
                at_us,
                &mut self.trace,
            ),
            None => Ok(None),
        }
    }
    fn commit(&mut self, accepted: Accepted) -> VecDeque<ProviderInput> {
        self.commit_with(accepted, false)
    }
    fn commit_with(&mut self, accepted: Accepted, cut_in: bool) -> VecDeque<ProviderInput> {
        self.commit_told(accepted, cut_in, false, false)
    }
    /// Committed with how much of the reply it cuts was played
    /// (`PAI_SAID_AS_HEARD`).
    fn commit_heard(
        &mut self,
        accepted: Accepted,
        cut: crate::said_as_heard::HeardOfCut,
    ) -> VecDeque<ProviderInput> {
        let mut queue = VecDeque::new();
        commit_admitted_input(
            &mut self.owner,
            &mut self.reply,
            &mut None,
            &mut queue,
            accepted,
            1,
            false,
            false,
            true,
            None,
            Some(cut),
            false,
            false,
            false,
            true,
            PlayoutStart::default(),
            &mut self.trace,
            |_| Ok(()),
        )
        .unwrap();
        queue
    }
    fn commit_told(
        &mut self,
        accepted: Accepted,
        cut_in: bool,
        after_stop: bool,
        follows_on: bool,
    ) -> VecDeque<ProviderInput> {
        let mut queue = VecDeque::new();
        commit_admitted_input(
            &mut self.owner,
            &mut self.reply,
            &mut None,
            &mut queue,
            accepted,
            1,
            false,
            false,
            cut_in,
            after_stop.then_some((1, 1)),
            None,
            follows_on,
            false,
            false,
            true,
            PlayoutStart::default(),
            &mut self.trace,
            |_| Ok(()),
        )
        .unwrap();
        queue
    }
}

#[test]
fn v1_baseline_full_reply_echo_never_replaces_owner_or_queues_start() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let old = h.old();
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    for n in 1..=80 {
        let accepted = h.feed(20_000 + n * 10_000, 0.99).unwrap();
        assert!(
            accepted.is_none(),
            "own reply became a destructive candidate"
        );
    }
    assert_eq!(h.old(), old);
    assert!(h.reply.as_ref().unwrap().pcm.len() == 480);
    assert!(!h.trace.iter().any(|e| e["kind"] == "turn_finished"));
}

#[test]
fn v1_baseline_first_write_race_waits_then_discards_original_overlapping_input() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000); // First control drain saw no receipt; write is independently in flight.
    for n in 1..=u64::from(START_BLOCKS) {
        assert!(
            h.feed(10_000 + n * 10_000, 0.99).unwrap().is_none(),
            "unsettled write was assumed silent"
        );
    }
    assert!(
        h.admission
            .pending_evidence(h.base + 70_000, AcceptanceBasis::DirectedSessionVadOnly)
            .is_some()
    );
    h.accepted(11_000, 71_000); // Actual source time, not arrival, covers retained onset.
    assert!(h.feed(80_000, 0.99).unwrap().is_none());
    assert!(
        h.admission
            .pending_evidence(h.base + 80_000, AcceptanceBasis::DirectedSessionVadOnly)
            .is_none()
    );
    assert!(!h.admission.owns_stream());
}

/// `PAI_SAID_AS_HEARD`: a reply counts the samples it hands the speaker,
/// not its last chunk's padding. A line that cuts it is told how much was
/// played, on its Start and in its record. With no reply in hand, the next
/// line on a Stop's session is told what the Stop cut, once. Off, nothing.
#[test]
fn a_line_that_cuts_a_reply_is_told_how_much_of_it_was_played() {
    use crate::said_as_heard::HeardOfCut;
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let reply = h.reply.as_mut().unwrap();
    reply.pcm = vec![7; 600].into();
    reply.generation_done = true;
    // 240, 240 and its last 120, padded to 240.
    for _ in 0..3 {
        assert!(reply.next_speaker_chunk().is_some());
    }
    assert!(reply.next_speaker_chunk().is_none());
    assert_eq!(reply.handed, 600);
    let request = reply.owner.turn();
    let mut stop_cut = None;
    let cut = heard_of_cut(true, h.reply.as_ref(), &mut stop_cut, 1);
    assert_eq!(
        cut,
        Some(HeardOfCut {
            request,
            samples: 600
        })
    );
    assert_eq!(
        heard_of_cut(false, h.reply.as_ref(), &mut stop_cut, 1),
        None
    );
    // A Stop that cuts the reply keeps how much was played, and its
    // session, for the next line; off, nothing.
    let session = h.reply.as_ref().unwrap().cloud.session;
    assert_eq!(
        stop_cut_of(true, h.reply.as_ref()),
        Some((cut.unwrap(), session))
    );
    assert_eq!(stop_cut_of(false, h.reply.as_ref()), None);
    assert_eq!(stop_cut_of(true, None), None);
    let stopped = HeardOfCut {
        request: 3,
        samples: 4_800,
    };
    stop_cut = Some((stopped, 1));
    assert_eq!(heard_of_cut(true, None, &mut stop_cut, 1), Some(stopped));
    assert_eq!(heard_of_cut(true, None, &mut stop_cut, 1), None, "once");
    stop_cut = Some((stopped, 1));
    assert_eq!(heard_of_cut(true, None, &mut stop_cut, 2), None);
    assert!(stop_cut.is_none(), "another session's is let go");
    stop_cut = Some((stopped, 1));
    assert_eq!(heard_of_cut(false, None, &mut stop_cut, 1), None, "off");
    // The line that cuts it carries it.
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    h.drain(20_000);
    let mut accepted = None;
    for n in 1..=30 {
        if let Some(a) = h.feed(20_000 + TAIL_US + n * 10_000, 0.99).unwrap() {
            accepted = Some(a);
            break;
        }
    }
    let cut = cut.unwrap();
    let queue = h.commit_heard(accepted.expect("a line"), cut);
    assert!(
        queue.iter().any(|input| matches!(
            input,
            ProviderInput::Start {
                heard_of_cut: Some(told),
                ..
            } if *told == cut
        )),
        "{queue:?}"
    );
    let admitted = h
        .trace
        .iter()
        .find(|event| event["kind"] == "input_admitted")
        .expect("admitted");
    assert_eq!(
        admitted["heard_of_cut"],
        serde_json::json!({"request": request, "samples": 600})
    );
}

#[test]
fn v1_baseline_after_reply_starts_fresh_without_suppressed_prefix() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    h.drain(20_000);
    let until = 20_000 + TAIL_US;
    let mut accepted = None;
    for n in 1..=30 {
        let offset = 20_000 + n * 10_000;
        if let Some(a) = h.feed(offset, 0.99).unwrap() {
            accepted = Some(a);
            break;
        }
    }
    let accepted = accepted.expect("fresh post-tail onset was lost");
    assert!(
        accepted
            .audio
            .iter()
            .all(|f| f.captured_at_us - h.base > until)
    );
    assert_eq!(accepted.audio.len(), usize::from(START_BLOCKS));
    let queue = h.commit(accepted);
    assert_eq!(
        queue
            .iter()
            .filter(|e| matches!(e, ProviderInput::Start { .. }))
            .count(),
        1
    );
    assert_eq!(
        h.trace
            .iter()
            .filter(|e| e["outcome"] == "user_interrupted")
            .count(),
        1
    );
}

#[test]
fn v1_baseline_cloud_wait_without_any_write_still_accepts_resume() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let old = h.old();
    let mut accepted = None;
    for n in 1..=6 {
        accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
    }
    let queue = h.commit(accepted.unwrap());
    assert_ne!(h.old(), old);
    assert!(matches!(queue.front(), Some(ProviderInput::Start { .. })));
}

/// #926, the reviewer: a candidate that had already ended when it was
/// admitted queues its End in the commit itself; a cut-in's says so, an
/// ordinary turn's does not.
#[test]
fn an_input_ended_at_admission_carries_whether_it_cut_in() {
    for cut_in in [true, false] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        let mut accepted = None;
        for n in 1..=6 {
            accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
        }
        let mut accepted = accepted.unwrap();
        accepted.ended = true;
        let queue = h.commit_with(accepted, cut_in);
        let end = queue
            .iter()
            .find(|input| matches!(input, ProviderInput::End { .. }))
            .expect("an input ended at admission queues its End");
        assert!(
            matches!(end, ProviderInput::End { cut_in: marked, sound: false, .. } if *marked == cut_in),
            "{end:?}"
        );
    }
}

/// #829, the first builder at 16:33: the first request after a hand or
/// the head stopped the lamp says so in its Start, for the model to be
/// told, and in its record; any other says nothing.
#[test]
fn the_first_request_after_a_stop_says_so_in_its_start() {
    for after_stop in [true, false] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        let mut accepted = None;
        for n in 1..=6 {
            accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
        }
        let queue = h.commit_told(accepted.unwrap(), false, after_stop, false);
        assert!(
            matches!(queue.front(), Some(ProviderInput::Start { after_stop: told, .. }) if *told == after_stop),
            "{queue:?}"
        );
        let admitted = h
            .trace
            .iter()
            .find(|row| row["kind"] == "input_admitted")
            .unwrap();
        assert_eq!(
            admitted.get("after_stop").is_some(),
            after_stop,
            "{admitted}"
        );
    }
}

/// A request begun soon after the lamp's words finished says so in its
/// Start, for the model to be told it may follow on, and in its record
/// (follows on, #829, the first builder at 09:01); any other
/// says nothing. Nor does the first request after a Stop, which is told the
/// lamp's words are over (the reviewer on #1278).
#[test]
fn a_request_begun_soon_after_the_lamps_words_says_so_in_its_start() {
    for (follows_on, after_stop, marked) in [
        (true, false, true),
        (false, false, false),
        (true, true, false),
    ] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        let mut accepted = None;
        for n in 1..=6 {
            accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
        }
        let queue = h.commit_told(accepted.unwrap(), false, after_stop, follows_on);
        assert!(
            matches!(queue.front(), Some(ProviderInput::Start { follows_on: told, .. }) if *told == marked),
            "{queue:?}"
        );
        let admitted = h
            .trace
            .iter()
            .find(|row| row["kind"] == "input_admitted")
            .unwrap();
        assert_eq!(admitted.get("follows_on").is_some(), marked, "{admitted}");
    }
}

/// #828, the reviewer on #1291: a request admitted over a reply in hand says
/// so in its Start, and says it was over the lamp's voice only when that
/// reply had sound: `(over_the_lamp, over_the_lamps_voice)` is
/// `(true, false)` over a silent reply waiting for its answer, and
/// `(true, true)` over one that had sound.
#[test]
fn a_request_over_a_reply_with_sound_says_so_in_its_start() {
    for had_audio in [false, true] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        h.reply.as_mut().unwrap().had_audio = had_audio;
        let mut accepted = None;
        for n in 1..=6 {
            accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
        }
        let queue = h.commit_told(accepted.unwrap(), false, false, false);
        assert!(
            matches!(
                queue.front(),
                Some(ProviderInput::Start {
                    over_the_lamp: true,
                    over_the_lamps_voice,
                    ..
                }) if *over_the_lamps_voice == had_audio
            ),
            "{queue:?}"
        );
    }
}

#[test]
fn vad_only_keeps_existing_experiment_semantics() {
    let mut h = Harness::new(TurnTaking::VadOnly);
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    let mut accepted = None;
    for n in 1..=6 {
        accepted = h.feed(20_000 + n * 10_000, 0.99).unwrap().or(accepted);
    }
    assert!(accepted.is_some());
}

#[test]
fn v1_baseline_delayed_rejection_uses_latest_retained_evidence_without_renewing_deadline() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000);
    for n in 2..=18 {
        assert!(h.feed(n * 10_000, 0.99).unwrap().is_none());
    }
    let (original, _) = h
        .admission
        .pending_evidence(h.base + 180_000, AcceptanceBasis::DirectedSessionV1Baseline)
        .unwrap();
    assert_eq!(original.trigger_read_at_us, h.base + 70_000);
    h.mask.rejected(1, h.base + 181_000).unwrap();
    let accepted = h
        .feed(190_000, 0.99)
        .unwrap()
        .expect("fresh retained evidence must replace stale trigger evidence");
    assert_eq!(accepted.candidate.id, original.id);
    assert_eq!(
        accepted.candidate.decision_deadline_us,
        original.decision_deadline_us
    );
    assert_eq!(
        accepted.audio.last().unwrap().captured_at_us,
        h.base + 190_000
    );
    assert!(
        accepted.audio.last().unwrap().captured_at_us - accepted.candidate.trigger_read_at_us
            > 100_000
    );
}

#[test]
fn v1_baseline_unresolved_dispatch_expires_without_replacing_reply() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let original = h.old();
    h.dispatch(10_000);
    for n in 2..=20 {
        assert!(h.feed(n * 10_000, 0.99).unwrap().is_none());
    }
    assert!(
        h.feed(210_000, 0.99)
            .unwrap_err()
            .to_string()
            .contains("write evidence expired")
    );
    assert_eq!(h.old(), original);
    assert!(!h.trace.iter().any(|e| e["kind"] == "input_admitted"));
}

#[test]
fn v1_baseline_does_not_suppress_previously_accepted_input_or_owned_outage_drain() {
    for outage in [false, true] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        let mut accepted = None;
        for n in 1..=6 {
            accepted = h.feed(n * 10_000, 0.99).unwrap().or(accepted);
        }
        assert!(accepted.is_some());
        if outage {
            h.admission
                .discard_stream_until_end(h.base + 60_000)
                .unwrap();
        }
        h.dispatch(61_000);
        h.accepted(62_000, 62_000);
        assert!(h.feed(70_000, 0.99).unwrap().is_none());
        assert!(h.admission.owns_stream());
        assert_eq!(
            h.mask.suppressed_blocks(),
            0,
            "accepted input cannot silently disappear"
        );
    }
}

#[test]
fn v1_baseline_long_output_gap_reopens_without_completing_reply() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let old = h.old();
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    h.drain(20_000);
    assert!(!h.reply.as_ref().unwrap().generation_done);
    assert!(h.reply.as_ref().unwrap().pcm.len() == 480);
    let mut accepted = None;
    for n in 1..=6 {
        accepted = h.feed(120_000 + n * 10_000, 0.99).unwrap().or(accepted);
    }
    assert_eq!(h.old(), old);
    assert!(!h.trace.iter().any(|e| e["kind"] == "turn_finished"));
    let queue = h.commit(accepted.unwrap());
    assert_ne!(h.old(), old);
    assert!(matches!(queue.front(), Some(ProviderInput::Start { .. })));
}

#[test]
fn v1_baseline_privacy_loss_and_capture_lineage_change_never_reopen_old_candidate() {
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000);
    for n in 2..=7 {
        assert!(h.feed(n * 10_000, 0.99).unwrap().is_none());
    }
    let (old, _) = h
        .admission
        .pending_evidence(h.base + 70_000, AcceptanceBasis::DirectedSessionV1Baseline)
        .unwrap();
    h.lineage.dsp_epoch += 1;
    h.detector.discard_inactive_prefix();
    h.mask.clear_read_lineage();
    assert!(h.feed(80_000, 0.99).unwrap().is_none());
    assert!(h.trace.iter().any(|e| e["reason"] == "capture_changed"));
    let context = AdmissionContext {
        capture: h.lineage,
        authority: h
            .owner
            .snapshot(MonoTime::from_micros(h.base + 80_000))
            .unwrap(),
    };
    assert!(matches!(
        h.admission
            .decide(
                Evidence {
                    candidate: old.id,
                    through_sequence: old.trigger_sequence,
                    produced_at_us: h.base + 80_000,
                    verdict: Verdict::Accept(AcceptanceBasis::DirectedSessionV1Baseline)
                },
                context,
                h.base + 80_000
            )
            .unwrap(),
        Decision::Ignored
    ));
    h.accepted(11_000, 81_000);
    h.owner
        .set_microphone_permission(MonoTime::from_micros(h.base + 82_000), Permission::Denied)
        .unwrap();
    assert!(h.feed(90_000, 0.99).is_err());
    assert!(
        !h.owner
            .snapshot(MonoTime::from_micros(h.base + 90_000))
            .unwrap()
            .listening_ready(MonoTime::from_micros(h.base + 90_000))
    );
}

struct SocketSpeaker {
    channels: WorkerChannels,
    published: Vec<Snapshot>,
}
impl SpeakerControlIo for SocketSpeaker {
    fn next_speaker_event(&mut self) -> io::Result<Option<WorkerEvent>> {
        self.channels.control.receive()
    }
    fn publish_speaker_snapshot(&mut self, snapshot: Snapshot) -> io::Result<()> {
        self.published.push(snapshot);
        Ok(())
    }
}
fn socket_pending(h: &mut Harness) -> Option<PendingSpeaker> {
    let permit = h
        .owner
        .issue_output(
            MonoTime::from_micros(h.base + 1),
            h.reply.as_ref().unwrap().plan,
            200_000,
        )
        .unwrap();
    Some(PendingSpeaker {
        origin: SpeechOrigin::Provider,
        sequence: 1,
        permit,
        accepted: 0,
        final_chunk: false,
        report_due_us: u64::MAX,
    })
}
fn write_receipt(h: &Harness, frames: usize, first: u64, completed: u64) -> WorkerEvent {
    WorkerEvent::Playback {
        owner: h.old(),
        turn: h.old().turn(),
        sequence: 1,
        accepted_frames: frames,
        queued_frames: 240,
        first_sample: PlaybackCursor {
            epoch: 1,
            frame: first,
        },
        end_sample: PlaybackCursor {
            epoch: 1,
            frame: first + frames as u64,
        },
        observed_at_us: h.base + completed,
        queue_observed_at_us: h.base + completed,
    }
}
fn service_socket(
    h: &mut Harness,
    io: &mut SocketSpeaker,
    pending: &mut Option<PendingSpeaker>,
    budget: &mut usize,
) -> bool {
    let mut snapshot = h.owner.snapshot(now()).unwrap();
    service_speaker_control(
        io,
        &mut h.owner,
        &mut h.reply,
        pending,
        &mut h.mask,
        &mut snapshot,
        &mut 0,
        budget,
        &mut h.trace,
        &mut None,
    )
    .unwrap()
}
#[test]
fn independent_speaker_socket_second_drain_catches_first_write_after_empty_check() {
    let directory = SessionDirectory::create().unwrap();
    let (channels, mut peer) = pair(&directory, "speaker");
    let mut io = SocketSpeaker {
        channels,
        published: vec![],
    };
    let mut h = Harness::with_lag(TurnTaking::V1Baseline, 100_000);
    let old = h.old();
    let mut pending = socket_pending(&mut h);
    h.dispatch(10_000);
    let mut budget = 32;
    // Use the actual channel read to prove the first priority check was empty.
    // Snapshot at the same source time here avoids moving the test controller
    // beyond the original capture observations about to be retained.
    let mut snapshot = h
        .owner
        .snapshot(MonoTime::from_micros(h.base + 10_000))
        .unwrap();
    assert!(
        service_speaker_control(
            &mut io,
            &mut h.owner,
            &mut h.reply,
            &mut pending,
            &mut h.mask,
            &mut snapshot,
            &mut 0,
            &mut budget,
            &mut h.trace,
            &mut None,
        )
        .unwrap()
    );
    for n in 2..=7 {
        assert!(h.feed(n * 10_000, 0.99).unwrap().is_none());
    }
    peer.control
        .send(write_receipt(&h, 240, 480, 11_000))
        .unwrap();
    assert!(service_socket(&mut h, &mut io, &mut pending, &mut budget));
    let context = AdmissionContext {
        capture: h.lineage,
        authority: h.owner.snapshot(now()).unwrap(),
    };
    let at = monotonic_us();
    let (candidate, _) = h
        .admission
        .pending_evidence(at, AcceptanceBasis::DirectedSessionV1Baseline)
        .unwrap();
    assert!(
        decide_prospective_input(
            &h.mask,
            &mut h.detector,
            &mut h.admission,
            candidate,
            context,
            at,
            &mut h.trace
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(h.old(), old);
    assert!(pending.is_none());
    assert!(io.published.last().unwrap().playback().is_some());
    assert!(!h.trace.iter().any(|e| e["outcome"] == "user_interrupted"));
}

#[test]
fn speaker_control_budget_exhaustion_defers_pending_candidate_and_fault_keeps_priority() {
    let directory = SessionDirectory::create().unwrap();
    let (channels, mut peer) = pair(&directory, "speaker");
    let mut io = SocketSpeaker {
        channels,
        published: vec![],
    };
    let mut h = Harness::with_lag(TurnTaking::V1Baseline, 100_000);
    let old = h.old();
    let mut pending = socket_pending(&mut h);
    h.dispatch(10_000);
    for n in 2..=7 {
        assert!(h.feed(n * 10_000, 0.99).unwrap().is_none());
    }
    peer.control
        .send(write_receipt(&h, 120, 480, 11_000))
        .unwrap();
    peer.control
        .send(WorkerEvent::Fault {
            code: "test-only speaker failure".into(),
        })
        .unwrap();
    let mut budget = 1;
    assert!(!service_socket(&mut h, &mut io, &mut pending, &mut budget));
    assert_eq!(budget, 0);
    assert!(!service_socket(&mut h, &mut io, &mut pending, &mut budget));
    assert!(
        h.admission
            .pending_evidence(monotonic_us(), AcceptanceBasis::DirectedSessionV1Baseline)
            .is_some()
    );
    assert_eq!(h.old(), old);
    let mut snapshot = h.owner.snapshot(now()).unwrap();
    budget = 32;
    assert!(
        service_speaker_control(
            &mut io,
            &mut h.owner,
            &mut h.reply,
            &mut pending,
            &mut h.mask,
            &mut snapshot,
            &mut 0,
            &mut budget,
            &mut h.trace,
            &mut None,
        )
        .unwrap_err()
        .to_string()
        .contains("test-only speaker failure")
    );
    assert!(!h.trace.iter().any(|e| e["outcome"] == "user_interrupted"));
}

#[test]
fn actual_reset_receipt_preserves_old_mask_then_accepts_fresh_successor_epoch() {
    let directory = SessionDirectory::create().unwrap();
    let (channels, mut peer) = pair(&directory, "speaker");
    let mut io = SocketSpeaker {
        channels,
        published: vec![],
    };
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000);
    h.accepted(11_000, 11_000);
    let old = h.old();
    // The old nonfinal cursor already retired: no queued ownership-failure
    // record exists, but successful stop still reports its exact old range.
    peer.control
        .send(WorkerEvent::PlaybackClockReset {
            previous: pai_audio::ownership::QueuedRange {
                epoch: 1,
                retired_through: 720,
                accepted_through: 720,
            },
            next_epoch: 2,
            observed_at_us: h.base + 330_000,
        })
        .unwrap();
    let mut budget = 32;
    let mut pending = None;
    assert!(service_socket(&mut h, &mut io, &mut pending, &mut budget));
    let received = monotonic_us() - h.base;
    assert!(h.feed_received(430_000, received, 0.99).unwrap().is_none());
    assert_eq!(h.mask.suppressed_blocks(), 1);
    let mut accepted = None;
    for n in 1..=6 {
        let received = monotonic_us() - h.base;
        accepted = h
            .feed_received(430_000 + n * 10_000, received, 0.99)
            .unwrap()
            .or(accepted);
    }
    let _queue = h.commit(accepted.expect("fresh input after reset tail was lost"));
    assert_ne!(h.old(), old);
    h.owner.input_ended(now(), h.old()).unwrap();
    h.reply.as_mut().unwrap().local_input_ended = true;
    h.reply.as_mut().unwrap().cloud = submitted_request();
    h.reply.as_mut().unwrap().pcm = vec![9; 480].into();
    let mut sequence = 1;
    let mut snapshot = h.owner.snapshot(now()).unwrap();
    dispatch_speaker_chunk(
        &mut h.owner,
        &mut h.reply,
        &mut io.channels.data,
        &mut pending,
        &mut sequence,
        &mut snapshot,
        &mut h.mask,
    )
    .unwrap();
    let sent = peer.data.receive::<SpeakerChunk>().unwrap().unwrap();
    let written = monotonic_us();
    peer.control
        .send(WorkerEvent::Playback {
            owner: sent.permit.owner(),
            turn: sent.permit.owner().turn(),
            sequence: sent.chunk_sequence,
            accepted_frames: 240,
            queued_frames: 240,
            first_sample: PlaybackCursor {
                epoch: 2,
                frame: 480,
            },
            end_sample: PlaybackCursor {
                epoch: 2,
                frame: 720,
            },
            observed_at_us: written,
            queue_observed_at_us: written,
        })
        .unwrap();
    assert!(service_socket(&mut h, &mut io, &mut pending, &mut budget));
    assert_eq!(h.old(), sent.permit.owner());
    assert!(h.reply.as_ref().unwrap().playback.is_some());
    assert!(
        !h.trace
            .iter()
            .any(|e| e["kind"] == "speech_final_sample_retired")
    );
}

#[test]
fn pre_dispatch_input_can_replace_reply_and_late_old_write_cannot_fault_successor() {
    let directory = SessionDirectory::create().unwrap();
    let (channels, mut peer) = pair(&directory, "speaker");
    let mut io = SocketSpeaker {
        channels,
        published: vec![],
    };
    let mut h = Harness::new(TurnTaking::V1Baseline);
    let old = h.old();
    h.dispatch(465_000);
    let mut accepted = None;
    for n in 1..=6 {
        accepted = h
            .feed_received(390_000 + n * 10_000, 475_000 + n, 0.99)
            .unwrap()
            .or(accepted);
    }
    let queue = h.commit(accepted.expect("strictly pre-dispatch onset was incorrectly masked"));
    assert!(matches!(queue.front(), Some(ProviderInput::Start { .. })));
    let successor = h.old();
    assert_ne!(old, successor);
    peer.control
        .send(WorkerEvent::Playback {
            owner: old,
            turn: old.turn(),
            sequence: 1,
            accepted_frames: 240,
            queued_frames: 240,
            first_sample: PlaybackCursor {
                epoch: 1,
                frame: 480,
            },
            end_sample: PlaybackCursor {
                epoch: 1,
                frame: 720,
            },
            observed_at_us: h.base + 467_000,
            queue_observed_at_us: h.base + 467_000,
        })
        .unwrap();
    let mut budget = 32;
    assert!(service_socket(&mut h, &mut io, &mut None, &mut budget));
    assert_eq!(h.old(), successor);
    assert!(h.reply.as_ref().unwrap().playback.is_none());
    assert!(h.admission.owns_stream());
    assert!(!h.trace.iter().any(|e| e["kind"] == "speaker_first_write"));
}

#[test]
fn valid_control_receipts_and_short_read_gap_never_forward_masked_preroll() {
    use crate::wire::{Envelope, ReceiveOrder, decode, encode};
    let mut h = Harness::new(TurnTaking::V1Baseline);
    h.dispatch(10_000);
    for n in 2..=11 {
        assert!(h.feed(n * 10_000, 0.0).unwrap().is_none());
    }
    let worker = new_boot().unwrap();
    let mut order = ReceiveOrder::new(worker);
    let acceptance = Envelope {
        boot: worker,
        sequence: 1,
        sent_at_us: h.base + 12_000,
        payload: write_receipt(&h, 240, 480, 11_000),
    };
    let packet: Envelope<WorkerEvent> = decode(&encode(&acceptance).unwrap()).unwrap();
    order.accept(&packet, h.base + 111_000, 100_000).unwrap();
    h.accepted(11_000, 111_000);
    let drain = Envelope {
        boot: worker,
        sequence: 2,
        sent_at_us: h.base + 21_000,
        payload: WorkerEvent::SpeechDrained {
            owner: h.old(),
            sequence: 1,
            last_sample: PlaybackCursor {
                epoch: 1,
                frame: 720,
            },
            observed_at_us: h.base + 20_000,
        },
    };
    let packet: Envelope<WorkerEvent> = decode(&encode(&drain).unwrap()).unwrap();
    order.accept(&packet, h.base + 111_000, 100_000).unwrap();
    h.mask
        .drained(
            h.old(),
            1,
            PlaybackCursor {
                epoch: 1,
                frame: 720,
            },
            h.base + 20_000,
            h.base + 111_000,
        )
        .unwrap();
    // The next actual read starts after the tail. Its 21 ms completion gap is
    // within the existing 50 ms continuity rule; no PCM sequence was dropped.
    let mut accepted = None;
    for n in 0..6 {
        accepted = h.feed(131_000 + n * 10_000, 0.99).unwrap().or(accepted);
    }
    let accepted = accepted.expect("six fresh onset blocks must remain usable");
    println!(
        "acceptance_age_us=99000 drain_age_us=90000 tail_end_offset_us=120000 next_first_read_offset_us=121000 capture_completion_gap_us=21000 accepted_prefix_offsets={:?}",
        accepted
            .audio
            .iter()
            .map(|f| f.captured_at_us - h.base)
            .collect::<Vec<_>>()
    );
    assert!(
        accepted
            .audio
            .iter()
            .all(|f| f.captured_at_us >= h.base + 131_000),
        "old masked quiet prefix was sent with a fresh user onset"
    );
    assert_eq!(accepted.audio.len(), 6);
    assert_eq!(accepted.candidate.first_read_at_us, h.base + 20_000);
    assert_eq!(accepted.candidate.trigger_read_at_us, h.base + 181_000);
    assert_eq!(accepted.candidate.decision_deadline_us, h.base + 381_000);
    assert_eq!(
        h.trace
            .iter()
            .find(|e| e["kind"] == "input_prefix_sanitized")
            .unwrap()["removed_blocks"],
        10
    );
    let queued = h.commit(accepted);
    assert!(matches!(queued.front(), Some(ProviderInput::Start { .. })));
    let fresh_samples: Vec<_> = queued
        .iter()
        .filter_map(|input| match input {
            ProviderInput::Audio { samples, .. } => Some(samples[0]),
            _ => None,
        })
        .collect();
    assert_eq!(fresh_samples, vec![11, 12, 13, 14, 15, 16]);
}

/// `PAI_OWN_LINE_KEEPS` (#2220): while a line the lamp started on its own
/// (a skill's say, news it tells, its hello to someone arriving or a line of
/// the setup walk) hasn't sounded, a new sound waits. The lamp's name heard
/// as it began takes the turn; otherwise it's let go once the line sounds,
/// or at its own deadline. A sound begun once the line sounds is judged as
/// before (a cut-in), and so is anything with the switch off, for an
/// answer to someone, or in a block heard without echo evidence.
#[test]
fn a_line_the_lamp_starts_waits_out_the_rooms_sound_until_it_sounds() {
    let mut h = Harness::new(TurnTaking::Duplex);
    let trigger = h.base + 300_000;
    let candidate = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(1),
        capture: h.lineage,
        displaced_owner: None,
        trigger_sequence: 6,
        trigger_read_at_us: trigger,
        first_read_at_us: trigger - 60_000,
        decision_deadline_us: trigger + 1_200_000,
    };
    let (ticket, _answered) = crate::say::ticket_for_test("welcome-back");
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = Some(ticket);
        assert!(!reply.had_audio && reply.playback.is_none());
    }
    let wait = |h: &Harness, waited, name, at| {
        let wait = OwnLineWait {
            on: true,
            waited,
            heard: true,
            name_began_us: name,
            ..OwnLineWait::default()
        };
        while_own_line_waits(wait, h.reply.as_ref(), &candidate, at)
    };
    assert_eq!(wait(&h, false, None, trigger), WhileOwnLineWaits::Wait);
    // A block the mask heard without echo evidence can't be held whole:
    // decided as before (the reviewer on #2242, P3 1).
    let heard = OwnLineWait {
        on: true,
        heard: true,
        ..OwnLineWait::default()
    };
    let unheard = OwnLineWait {
        heard: false,
        ..heard
    };
    assert_eq!(
        while_own_line_waits(unheard, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
    assert_eq!(
        wait(&h, true, None, trigger + 500_000),
        WhileOwnLineWaits::Wait
    );
    assert_eq!(
        wait(&h, true, None, trigger + 1_100_000),
        WhileOwnLineWaits::LetGo("deadline")
    );
    // The lamp's name, heard as it began, takes the turn; an older one is
    // no call.
    let call = crate::activity::CALL_BEFORE_US;
    assert_eq!(
        wait(&h, false, Some(trigger - call), trigger),
        WhileOwnLineWaits::Decide
    );
    assert_eq!(
        wait(&h, false, Some(trigger - call - 1), trigger),
        WhileOwnLineWaits::Wait
    );
    // The line's own person (#2287's follow-up): a face seen speaking
    // through the sound, turned to the lamp, decides it at once; the room's
    // sound with no such face waits. The name still comes first.
    let theirs = OwnLineWait {
        theirs: true,
        ..heard
    };
    assert_eq!(
        while_own_line_waits(theirs, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::Theirs
    );
    assert_eq!(
        while_own_line_waits(
            OwnLineWait {
                name_began_us: Some(trigger),
                ..theirs
            },
            h.reply.as_ref(),
            &candidate,
            trigger
        ),
        WhileOwnLineWaits::Decide
    );
    assert_eq!(
        while_own_line_waits(heard, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::Wait
    );
    // The line sounds: one that waited is let go, one begun now is a cut-in
    // as before.
    h.reply.as_mut().unwrap().had_audio = true;
    assert_eq!(
        wait(&h, true, None, trigger + 600_000),
        WhileOwnLineWaits::LetGo("sounded")
    );
    assert_eq!(
        wait(&h, false, None, trigger + 600_000),
        WhileOwnLineWaits::AsBefore
    );
    // Off, or an answer to someone's words: as before.
    h.reply.as_mut().unwrap().had_audio = false;
    assert_eq!(
        while_own_line_waits(
            OwnLineWait::default(),
            h.reply.as_ref(),
            &candidate,
            trigger
        ),
        WhileOwnLineWaits::AsBefore
    );
    h.reply.as_mut().unwrap().input_sequence = 1;
    assert_eq!(wait(&h, false, None, trigger), WhileOwnLineWaits::AsBefore);
    // No line at all: as before.
    assert_eq!(
        while_own_line_waits(heard, None, &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
    // A written turn with no ticket: the lamp's own only as the turn it
    // began itself (its hello to someone arriving, a line of the setup
    // walk) or with news it tells. Another written turn, a look's, is as
    // before.
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = None;
    }
    let turn = h.reply.as_ref().unwrap().owner.turn();
    let began = |h: &Harness, lamp_began| {
        let wait = OwnLineWait {
            lamp_began,
            ..heard
        };
        while_own_line_waits(wait, h.reply.as_ref(), &candidate, trigger)
    };
    assert_eq!(began(&h, None), WhileOwnLineWaits::AsBefore);
    assert_eq!(began(&h, Some(turn + 1)), WhileOwnLineWaits::AsBefore);
    assert_eq!(began(&h, Some(turn)), WhileOwnLineWaits::Wait);
    h.reply.as_mut().unwrap().news = vec!["task-1".to_owned()];
    assert_eq!(began(&h, None), WhileOwnLineWaits::Wait);
    // News on an answer to someone's words is no line of the lamp's own.
    h.reply.as_mut().unwrap().input_sequence = 1;
    assert_eq!(began(&h, Some(turn)), WhileOwnLineWaits::AsBefore);
}

/// #4868, the night of 2 Nov: the first answer after a restart, its request
/// the third turn the lamp left unanswered, was taken as begun in a quiet
/// room. Whether the room was busy as a reply began was taken before the
/// room counted the turn the request displaced. Now it is taken after: two
/// unanswered turns and a third displaced by the request make the answer's
/// room busy, so the busy-room rule is in force for it.
#[test]
fn the_turn_a_request_displaces_counts_toward_the_room_its_answer_began_in() {
    let mut room = crate::body_link::Attention::default();
    let mut own_line_busy = None;
    let mut clock = 1_000_000;
    // Three turns of the room's talk, none answered; the third owns the
    // lamp when the request displaces it.
    for turn in 1..=3 {
        for _ in 0..3 {
            observe_room(
                &mut room,
                Some((turn, false)),
                Some(turn),
                &mut own_line_busy,
                clock,
            );
            clock += 40_000;
        }
    }
    assert_eq!(own_line_busy, Some((3, false)));
    // The request's turn: the same tick counts the third turn unanswered.
    observe_room(
        &mut room,
        Some((4, false)),
        Some(4),
        &mut own_line_busy,
        clock,
    );
    assert_eq!(own_line_busy, Some((4, true)));
    // Taken once a line: its own audio, an answer, changes nothing.
    observe_room(
        &mut room,
        Some((4, true)),
        Some(4),
        &mut own_line_busy,
        clock + 40_000,
    );
    assert!(!room.busy());
    assert_eq!(own_line_busy, Some((4, true)));
}

/// the lamp's own line over talk (#2602's design): while a line the lamp
/// started on its own is sounding, talk over it in a room busy as the line
/// began is let go (`busy_room`), unless the lamp's name, a stop word or a
/// face turned to the lamp is in it. A room that wasn't busy (or the switch
/// off: `busy` is false either way), an answer to a person, and a line that
/// hasn't sounded yet are as before.
#[test]
fn talk_over_the_lamps_own_line_in_a_busy_room_is_let_go() {
    let mut h = Harness::new(TurnTaking::Duplex);
    let trigger = h.base + 300_000;
    let candidate = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(1),
        capture: h.lineage,
        displaced_owner: None,
        trigger_sequence: 6,
        trigger_read_at_us: trigger,
        first_read_at_us: trigger - 60_000,
        decision_deadline_us: trigger + 1_200_000,
    };
    let (ticket, _answered) = crate::say::ticket_for_test("stretch");
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = Some(ticket);
        reply.had_audio = true;
        // One block accepted by the speaker: the line has sounded.
        reply.handed = 240;
        reply.sounded = true;
    }
    let busy = OwnLineWait {
        heard: true,
        busy: true,
        ..OwnLineWait::default()
    };
    let in_it = Some(trigger - crate::activity::CALL_BEFORE_US);
    let table = [
        (
            "busy, no name, no face",
            busy,
            WhileOwnLineWaits::LetGo("busy_room"),
        ),
        (
            "with PAI_OWN_LINE_KEEPS too",
            OwnLineWait { on: true, ..busy },
            WhileOwnLineWaits::LetGo("busy_room"),
        ),
        (
            "the lamp's name",
            OwnLineWait {
                name_began_us: in_it,
                ..busy
            },
            WhileOwnLineWaits::AsBefore,
        ),
        (
            "a name heard before it",
            OwnLineWait {
                name_began_us: Some(trigger - crate::activity::CALL_BEFORE_US - 1),
                ..busy
            },
            WhileOwnLineWaits::LetGo("busy_room"),
        ),
        (
            "a face turned to the lamp",
            OwnLineWait {
                theirs: true,
                ..busy
            },
            WhileOwnLineWaits::AsBefore,
        ),
        (
            "a stop word",
            OwnLineWait {
                stop_began_us: in_it,
                ..busy
            },
            WhileOwnLineWaits::AsBefore,
        ),
        (
            "a room not busy, or the switch off",
            OwnLineWait {
                busy: false,
                ..busy
            },
            WhileOwnLineWaits::AsBefore,
        ),
        (
            "heard without echo evidence",
            OwnLineWait {
                heard: false,
                ..busy
            },
            WhileOwnLineWaits::AsBefore,
        ),
    ];
    // Judged once the name could have been said (see the test after this).
    let past = trigger + OWN_LINE_NAME_LAG_US;
    for (case, wait, then) in table {
        assert_eq!(
            while_own_line_waits(wait, h.reply.as_ref(), &candidate, past),
            then,
            "{case}"
        );
    }
    // Provider audio queued short of a speaker block (an unfinished
    // 240-frame tail: no playback, nothing handed) is no sounding line yet:
    // talk over it is admitted as before (reviewer-two's P2 on #2920).
    {
        let reply = h.reply.as_mut().unwrap();
        reply.handed = 0;
        reply.sounded = false;
        reply.generation_done = false;
        reply.pcm = vec![1_i16; 120].into();
        assert!(!reply.has_speaker_chunk());
        assert!(reply.playback.is_none());
    }
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
    // Its first block handed to the speaker and not yet accepted (no
    // playback): not sounding yet either (reviewer-two's second P2).
    h.reply.as_mut().unwrap().handed = 240;
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
    // A line that sounded and then paused (for a yield: playback ended,
    // its rest queued) is still sounding for the room.
    h.reply.as_mut().unwrap().sounded = true;
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &candidate, past),
        WhileOwnLineWaits::LetGo("busy_room")
    );
    // Not yet sounding: only `PAI_OWN_LINE_KEEPS` waits, as before.
    h.reply.as_mut().unwrap().had_audio = false;
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
    assert_eq!(
        while_own_line_waits(
            OwnLineWait { on: true, ..busy },
            h.reply.as_ref(),
            &candidate,
            trigger
        ),
        WhileOwnLineWaits::Wait
    );
    // An answer to a person's words keeps today's rules.
    {
        let reply = h.reply.as_mut().unwrap();
        reply.had_audio = true;
        reply.input_sequence = 1;
    }
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &candidate, trigger),
        WhileOwnLineWaits::AsBefore
    );
}

/// lamp-52e6 on 22 Oct (the lamp's own line over talk): "Lamp, wait." said
/// over a skill's say in a busy room. `pai-name` says a name once it is
/// over (there 482 ms after it began), and the talk had been let go as
/// `busy_room` on its first blocks: the say went on `spoken`. Now talk with
/// no name yet stays pending (`ForName`), the line playing on, until
/// `OWN_LINE_NAME_LAG_US` after its trigger: a name said late in it still
/// takes it as before, and with none it is let go then. Before its decision
/// deadline in any case.
#[test]
fn a_name_said_late_in_talk_over_the_lamps_own_line_in_a_busy_room_still_stops_it() {
    let mut h = Harness::new(TurnTaking::Duplex);
    let trigger = h.base + 300_000;
    let first_read = trigger - 60_000;
    let candidate = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(1),
        capture: h.lineage,
        displaced_owner: None,
        trigger_sequence: 6,
        trigger_read_at_us: trigger,
        first_read_at_us: first_read,
        decision_deadline_us: trigger + 1_200_000,
    };
    let (ticket, _answered) = crate::say::ticket_for_test("stretch");
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = Some(ticket);
        reply.had_audio = true;
        reply.handed = 240;
        reply.sounded = true;
    }
    let busy = OwnLineWait {
        heard: true,
        busy: true,
        ..OwnLineWait::default()
    };
    let judge = |wait, at_us| while_own_line_waits(wait, h.reply.as_ref(), &candidate, at_us);
    // Its first blocks: no name yet, and none could have been said.
    assert_eq!(judge(busy, trigger), WhileOwnLineWaits::ForName);
    assert_eq!(
        judge(busy, first_read + 500_000),
        WhileOwnLineWaits::ForName
    );
    // The name began with the talk and is said 600 ms after: as before.
    let named = OwnLineWait {
        name_began_us: Some(first_read),
        ..busy
    };
    assert_eq!(
        judge(named, first_read + 600_000),
        WhileOwnLineWaits::AsBefore
    );
    // A stop word said late, the same.
    let stopped = OwnLineWait {
        stop_began_us: Some(first_read),
        ..busy
    };
    assert_eq!(
        judge(stopped, first_read + 600_000),
        WhileOwnLineWaits::AsBefore
    );
    // With `PAI_OWN_LINE_KEEPS` too.
    assert_eq!(
        judge(OwnLineWait { on: true, ..busy }, trigger),
        WhileOwnLineWaits::ForName
    );
    // No name by then: the room's.
    assert_eq!(
        judge(busy, trigger + OWN_LINE_NAME_LAG_US),
        WhileOwnLineWaits::LetGo("busy_room")
    );
    // A short hold's deadline comes first: let go before it.
    let short = crate::admission::Candidate {
        decision_deadline_us: trigger + 200_000,
        ..candidate
    };
    assert_eq!(
        while_own_line_waits(busy, h.reply.as_ref(), &short, trigger + 100_000),
        WhileOwnLineWaits::LetGo("busy_room")
    );
    // A room not busy, or the switch off: as before, at once.
    assert_eq!(
        judge(
            OwnLineWait {
                busy: false,
                ..busy
            },
            trigger
        ),
        WhileOwnLineWaits::AsBefore
    );
}

/// #2602 (lamp-06c1, 22:21:49 on 21 Oct, `PAI_OWN_LINE_KEEPS=on`): a
/// sound let go at its deadline while the lamp's own hello waited stays
/// that sound while it goes on. The played room talk was let go at +2.144 s,
/// the hello's first audio came at +2.291 s, and the same talk rose again as
/// a new candidate at +2.343 s: it is let go too, and the hello is spoken.
/// A new sound after a gap of the wait's quiet (300 ms), speech that starts
/// after the first audio with nothing let go before it, or the lamp's name
/// in it, are a cut-in as before; and with the switch off nothing changes.
#[test]
fn a_sound_let_go_at_its_deadline_stays_that_sound_past_the_own_lines_first_audio() {
    let mut h = Harness::new(TurnTaking::Duplex);
    let (ticket, _answered) = crate::say::ticket_for_test("welcome-back");
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = Some(ticket);
    }
    let turn = h.reply.as_ref().unwrap().owner.turn();
    // The hello begins at `h.base`; the room's sound waited from +1.041 s.
    let at = |ms: u64| h.base + ms * 1_000;
    let first = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(1),
        capture: h.lineage,
        displaced_owner: None,
        trigger_sequence: 6,
        trigger_read_at_us: at(1_041),
        first_read_at_us: at(981),
        decision_deadline_us: at(2_244),
    };
    let on = OwnLineWait {
        on: true,
        heard: true,
        ..OwnLineWait::default()
    };
    let waited = OwnLineWait { waited: true, ..on };
    assert_eq!(
        while_own_line_waits(on, h.reply.as_ref(), &first, at(1_041)),
        WhileOwnLineWaits::Wait
    );
    assert_eq!(
        while_own_line_waits(waited, h.reply.as_ref(), &first, at(2_144)),
        WhileOwnLineWaits::LetGo("deadline")
    );
    // Let go at +2.144 s, its last speech in the block before.
    let let_go = LetGoSound::new(turn, at(2_140));
    // The talk goes on block by block through the hello's first audio.
    let mut going_on = Some(let_go);
    for ms in (2_150..=2_343).step_by(10) {
        going_on = going_on.and_then(|sound| sound.heard(at(ms), true));
    }
    h.reply.as_mut().unwrap().had_audio = true;
    let again = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(2),
        trigger_sequence: 30,
        trigger_read_at_us: at(2_343),
        first_read_at_us: at(2_283),
        decision_deadline_us: at(3_543),
        ..first
    };
    let goes_on = |sound: Option<LetGoSound>, candidate: &crate::admission::Candidate| {
        sound.is_some_and(|sound| sound.goes_on(turn, candidate))
    };
    assert!(goes_on(going_on, &again));
    let carried = OwnLineWait {
        let_go_goes_on: goes_on(going_on, &again),
        ..on
    };
    assert_eq!(
        while_own_line_waits(carried, h.reply.as_ref(), &again, at(2_343)),
        WhileOwnLineWaits::LetGo("goes_on")
    );
    // The same sound under another turn is no longer the line's.
    assert!(!going_on.unwrap().goes_on(turn + 1, &again));
    // The lamp's name in it is a call, judged as before.
    assert_eq!(
        while_own_line_waits(
            OwnLineWait {
                name_began_us: Some(at(2_300)),
                ..carried
            },
            h.reply.as_ref(),
            &again,
            at(2_343)
        ),
        WhileOwnLineWaits::AsBefore
    );
    // A new sound after a gap: the talk stopped at +2.140 s, and 300 ms of
    // quiet (the wait's `WAIT_QUIET_BLOCKS`) ends it. One that rises at
    // +2.5 s is a cut-in as before.
    let mut gapped = Some(let_go);
    let mut ms = 2_150;
    while ms < 2_440 {
        gapped = gapped.and_then(|sound| sound.heard(at(ms), false));
        ms += 10;
    }
    assert!(gapped.is_some(), "29 quiet blocks are still that sound");
    gapped = gapped.and_then(|sound| sound.heard(at(2_440), false));
    assert!(gapped.is_none(), "the 30th quiet block ends it");
    let after_gap = crate::admission::Candidate {
        trigger_read_at_us: at(2_560),
        first_read_at_us: at(2_500),
        ..again
    };
    assert!(!goes_on(gapped, &after_gap));
    assert_eq!(
        while_own_line_waits(on, h.reply.as_ref(), &after_gap, at(2_560)),
        WhileOwnLineWaits::AsBefore
    );
    // A sound that begins later than 300 ms after the one let go stopped is
    // no continuation even if the gap was never seen as quiet.
    assert!(!let_go.goes_on(turn, &after_gap));
    // Speech that starts after the first audio, nothing let go before it:
    // a cut-in as before.
    assert!(!goes_on(None, &again));
    assert_eq!(
        while_own_line_waits(on, h.reply.as_ref(), &again, at(2_343)),
        WhileOwnLineWaits::AsBefore
    );
    // With the switch off: as before, whatever was let go.
    assert_eq!(
        while_own_line_waits(
            OwnLineWait {
                on: false,
                ..carried
            },
            h.reply.as_ref(),
            &again,
            at(2_343)
        ),
        WhileOwnLineWaits::AsBefore
    );
}

/// #2602 (El on lamp-06c1, 08:17–09:08 on 22 Oct, build 5378 with #2705,
/// `PAI_OWN_LINE_KEEPS=on`): room noise still cut 3 of 3 hellos. In two, the
/// waiting sound was let go as `sounded` at the hello's first audio, and the
/// same played talk came back as a new candidate 56 ms and 67 ms after
/// `provider_first_audio`, ending the hello as a cut-in. However the wait
/// ends while a sound is held (its deadline, the line sounding, or a sound
/// going on from one let go), the held sound stays that sound while it goes
/// on with no 300 ms gap. The lamp's name, a face turned to the lamp, a new
/// sound after a gap, and speech after the first audio with nothing held
/// are a cut-in as before, and with the switch off nothing changes.
#[test]
fn a_sound_held_until_the_own_line_sounds_stays_that_sound_past_its_first_audio() {
    let mut h = Harness::new(TurnTaking::Duplex);
    let (ticket, _answered) = crate::say::ticket_for_test("welcome-back");
    {
        let reply = h.reply.as_mut().unwrap();
        reply.input_sequence = 0;
        reply.say = Some(ticket);
    }
    let turn = h.reply.as_ref().unwrap().owner.turn();
    let at = |ms: u64| h.base + ms * 1_000;
    // The hello's first audio at +1.600 s; the room's talk is held from
    // +1.041 s, its deadline (+2.800 s) still ahead when the hello sounds.
    let first_audio = 1_600;
    let held = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(1),
        capture: h.lineage,
        displaced_owner: None,
        trigger_sequence: 6,
        trigger_read_at_us: at(1_041),
        first_read_at_us: at(981),
        decision_deadline_us: at(2_800),
    };
    let on = OwnLineWait {
        on: true,
        heard: true,
        ..OwnLineWait::default()
    };
    let waited = OwnLineWait { waited: true, ..on };
    assert_eq!(
        while_own_line_waits(on, h.reply.as_ref(), &held, at(1_041)),
        WhileOwnLineWaits::Wait
    );
    assert_eq!(
        while_own_line_waits(waited, h.reply.as_ref(), &held, at(first_audio - 10)),
        WhileOwnLineWaits::Wait
    );
    h.reply.as_mut().unwrap().had_audio = true;
    let sounded = while_own_line_waits(waited, h.reply.as_ref(), &held, at(first_audio));
    assert_eq!(sounded, WhileOwnLineWaits::LetGo("sounded"));
    // Each way the wait ends while a sound is held keeps that sound; no
    // other outcome does.
    let kept = LetGoSound::let_go(sounded, turn, at(first_audio));
    assert_eq!(kept, Some(LetGoSound::new(turn, at(first_audio))));
    for why in ["deadline", "sounded", "goes_on"] {
        assert_eq!(
            LetGoSound::let_go(WhileOwnLineWaits::LetGo(why), turn, at(first_audio)),
            Some(LetGoSound::new(turn, at(first_audio))),
            "{why}"
        );
    }
    for other in [
        WhileOwnLineWaits::AsBefore,
        WhileOwnLineWaits::Decide,
        WhileOwnLineWaits::Theirs,
        WhileOwnLineWaits::Wait,
    ] {
        assert_eq!(LetGoSound::let_go(other, turn, at(first_audio)), None);
    }
    // The talk goes on block by block, and comes back as a new candidate
    // 56 ms and 67 ms after the first audio (its onset read 60 ms before).
    for back_ms in [56, 67] {
        let mut going_on = kept;
        for ms in (first_audio + 10..=first_audio + back_ms).step_by(10) {
            going_on = going_on.and_then(|sound| sound.heard(at(ms), true));
        }
        let again = crate::admission::Candidate {
            id: crate::admission::CandidateId::for_test(2),
            trigger_sequence: 30,
            trigger_read_at_us: at(first_audio + back_ms),
            first_read_at_us: at(first_audio + back_ms - 60),
            decision_deadline_us: at(first_audio + back_ms + 1_200),
            ..held
        };
        let carried = OwnLineWait {
            let_go_goes_on: going_on.is_some_and(|sound| sound.goes_on(turn, &again)),
            ..on
        };
        assert_eq!(
            while_own_line_waits(carried, h.reply.as_ref(), &again, at(first_audio + back_ms)),
            WhileOwnLineWaits::LetGo("goes_on"),
            "+{back_ms} ms"
        );
        // The lamp's name in it, or a face turned to the lamp speaking
        // through it: a cut-in as before.
        for person in [
            OwnLineWait {
                name_began_us: Some(at(first_audio + back_ms - 40)),
                ..carried
            },
            OwnLineWait {
                theirs: true,
                ..carried
            },
        ] {
            assert_eq!(
                while_own_line_waits(person, h.reply.as_ref(), &again, at(first_audio + back_ms)),
                WhileOwnLineWaits::AsBefore
            );
        }
        // Nothing held: speech after the first audio is a cut-in as before.
        assert_eq!(
            while_own_line_waits(on, h.reply.as_ref(), &again, at(first_audio + back_ms)),
            WhileOwnLineWaits::AsBefore
        );
        // The switch off: as before.
        assert_eq!(
            while_own_line_waits(
                OwnLineWait {
                    on: false,
                    ..carried
                },
                h.reply.as_ref(),
                &again,
                at(first_audio + back_ms)
            ),
            WhileOwnLineWaits::AsBefore
        );
    }
    // A new sound after a gap: 300 ms of quiet after the held sound's last
    // speech ends it, and one that rises after is a cut-in as before.
    let mut gapped = kept;
    for ms in (first_audio + 10..=first_audio + 300).step_by(10) {
        gapped = gapped.and_then(|sound| sound.heard(at(ms), false));
    }
    assert!(gapped.is_none());
    let after_gap = crate::admission::Candidate {
        id: crate::admission::CandidateId::for_test(3),
        trigger_read_at_us: at(first_audio + 420),
        first_read_at_us: at(first_audio + 360),
        decision_deadline_us: at(first_audio + 1_620),
        ..held
    };
    assert!(!kept.unwrap().goes_on(turn, &after_gap));
    assert_eq!(
        while_own_line_waits(on, h.reply.as_ref(), &after_gap, at(first_audio + 420)),
        WhileOwnLineWaits::AsBefore
    );
}

/// #5536: a short "yes" to the lamp's question, begun 10 ms after its
/// sound drained, is heard: only its first 100 ms fall in the tail. With no
/// echo evidence (this mask) a sound wholly inside the tail, and too short
/// to make an onset after it, is the lamp's own and is not.
#[test]
fn a_short_yes_begun_as_the_lamps_question_drains_is_heard() {
    for (ms, heard) in [(250u64, true), (150, false)] {
        let mut h = Harness::new(TurnTaking::V1Baseline);
        h.dispatch(10_000);
        h.accepted(11_000, 11_000);
        h.drain(20_000);
        let mut accepted = None;
        for n in 1..=80u64 {
            let score = if n * 10 <= ms { 0.99 } else { 0.01 };
            if let Some(a) = h.feed(20_000 + n * 10_000, score).unwrap() {
                accepted = Some(a);
                break;
            }
        }
        assert_eq!(accepted.is_some(), heard, "a {ms} ms yes");
    }
}

/// #5198: news a turn told that was not heard whole goes to
/// `NotHeard::not_heard`, whether the turn was cancelled (talked over: a
/// barge-in, `cancel_reply`) or ended not heard whole (`heard_news`): a
/// sign-in's question among it is asked again at the next pause. A task's
/// news is offered once more only when none of it reached the speaker
/// (#11410); once its words began, it is not.
#[test]
fn news_a_turn_did_not_get_heard_is_told_not_heard() {
    use crate::task_news::{NotHeard, Wake};
    let told = || {
        (
            vec!["sign-in-7-asking".to_owned(), "s1:2:3".to_owned()],
            std::sync::mpsc::channel::<Wake>(),
        )
    };
    let unplayed = [
        Wake::Cut("sign-in-7-asking".into()),
        Wake::Unplayed("s1:2:3".into()),
    ];
    for sounded in [false, true] {
        let sent = if sounded { 1 } else { 2 };
        let expected = &unplayed[..sent];
        // Talked over: the turn is cancelled.
        let mut h = Harness::new(TurnTaking::Duplex);
        let (news, (cut, cuts)) = told();
        {
            let reply = h.reply.as_mut().unwrap();
            reply.news = news;
            reply.news_not_heard = Some(NotHeard(cut));
            reply.sounded = sounded;
        }
        cancel_reply(&mut h.owner, &mut h.reply, &mut h.trace, "user_interrupted").unwrap();
        assert_eq!(cuts.try_iter().collect::<Vec<_>>(), expected, "{sounded}");
        // Ended, but not heard whole.
        let mut h = Harness::new(TurnTaking::Duplex);
        let (news, (cut, cuts)) = told();
        let snapshot = h.owner.snapshot(now()).unwrap();
        let reply = h.reply.as_mut().unwrap();
        reply.news = news;
        reply.news_not_heard = Some(NotHeard(cut));
        reply.sounded = sounded;
        assert!(reply.heard_news(&None, snapshot).is_empty());
        assert_eq!(cuts.try_iter().collect::<Vec<_>>(), expected, "{sounded}");
    }
}

/// Jarvis's P3 on #5579: a turn cancelled by a privacy mute, a privacy gap
/// or the service stopping was not talked over, so a sign-in's question in
/// it is not asked again at the next pause. A barge-in still is. A task's
/// news none of which played is offered once more only after the lamp's cut
/// for someone speaking, the provider's interruption or a capture gap
/// (#11410, `task_news::cut_offers_again`): never after the person's stop,
/// a mute, sleep, a revoked or lapsed speaker, or a privacy close.
#[test]
fn a_sign_in_question_cut_by_privacy_or_a_stop_is_not_talked_over() {
    use crate::receipt_history::{
        BODY_PUSHED, CAPTURE_GAP, HAND_STOP, HEAD_SLEEP, HEAD_STOP, SOFTWARE_MUTED, SPOKEN_STOP,
    };
    use crate::task_news::{NotHeard, Wake};
    let question = || Wake::Cut("sign-in-7-asking".into());
    let news = || Wake::Unplayed("s1:2:3".into());
    for (reason, cut, again) in [
        ("privacy_muted", false, false),
        ("privacy_gap", false, false),
        ("service_stopped", false, false),
        (SOFTWARE_MUTED, true, false),
        (HEAD_SLEEP, true, false),
        (HAND_STOP, true, false),
        (HEAD_STOP, true, false),
        (SPOKEN_STOP, true, false),
        (BODY_PUSHED, true, false),
        ("requested_audio_revoked", true, false),
        ("speaker_lapsed", true, false),
        ("reminder_authority_lost", true, false),
        ("user_interrupted", true, true),
        ("provider_interrupted", true, true),
        (CAPTURE_GAP, true, true),
        ("barge_in", true, false),
    ] {
        let mut h = Harness::new(TurnTaking::Duplex);
        let (tx, cuts) = std::sync::mpsc::channel::<Wake>();
        {
            let reply = h.reply.as_mut().unwrap();
            reply.news = vec!["sign-in-7-asking".to_owned(), "s1:2:3".to_owned()];
            reply.news_not_heard = Some(NotHeard(tx));
        }
        cancel_reply(&mut h.owner, &mut h.reply, &mut h.trace, reason).unwrap();
        let expected: Vec<Wake> = [cut.then(question), again.then(news)]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(cuts.try_iter().collect::<Vec<_>>(), expected, "{reason}");
    }
}

/// A quick correction takes the turn before the first answer arrives.
#[test]
fn a_short_correction_does_not_wait_for_the_first_answer() {
    for pause_ms in [500, 1_020, 2_000] {
        let mut h = Harness::duplex((pause_ms + 500) * 1_000);
        let old = h.old();
        for n in 1..=pause_ms / 10 {
            assert!(h.feed(n * 10_000, 0.0).unwrap().is_none());
        }
        let accepted = (1..=15)
            .find_map(|n| h.feed(pause_ms * 1_000 + n * 10_000, 0.99).unwrap())
            .expect("correction admitted within 150 ms");
        let queue = h.commit(accepted);
        assert_ne!(h.old(), old);
        assert!(matches!(queue.front(), Some(ProviderInput::Start { .. })));
    }
}

#[test]
fn a_tail_after_a_confident_pause_is_let_in_and_cuts_the_line() {
    // The 400 ms endpoint has just closed the first line. Speech resumes
    // 620 ms later (inside the grace) or 1.6 s later (a separate turn).
    for (join, gap_ms, joins) in [(true, 620, true), (true, 1_600, false), (false, 620, false)] {
        let mut h = Harness::duplex((gap_ms + 500) * 1_000);
        let old = h.old();
        let decision = crate::activity::EndpointDecision {
            basis: crate::pause_join::CONFIDENT,
            silence_ms: 400,
            probability: Some(0.91),
            fallback: None,
            verdict: None,
            call_wait_ms: None,
            short_asks: 0,
            speech_ms: None,
            rechecked_from: None,
            unfinished_wait_ms: None,
        };
        let mut paused = pause_join_note(
            join,
            Some(&decision),
            old.turn(),
            false,
            1,
            (h.base, h.base),
            (0, 64),
        )
        .map(|(note, end)| {
            assert!(matches!(
                note,
                ProviderInput::PauseJoin { kept_ms: 1_100, .. }
            ));
            (old.turn(), end)
        });
        for n in 1..=gap_ms / 10 {
            assert!(h.feed(n * 10_000, 0.0).unwrap().is_none());
        }
        let tail = (1..=15)
            .find_map(|n| h.feed(gap_ms * 1_000 + n * 10_000, 0.99).unwrap())
            .expect("tail admitted within 150 ms");
        let after_pause = crate::pause_join::goes_on(
            paused,
            h.reply
                .as_ref()
                .map(|r| (r.owner.turn(), answer_unheard(r))),
            tail.candidate.trigger_read_at_us,
        );
        assert_eq!(after_pause, joins);
        let queue = h.commit(tail);
        assert_ne!(h.old(), old);
        assert!(
            matches!(queue.front(), Some(ProviderInput::Start {request, ..}) if *request == h.old().turn())
        );
        if after_pause {
            pause_join_taken(&mut paused, h.reply.as_ref(), &mut h.trace).unwrap();
            assert!(paused.is_none());
        }
        let recorded = h
            .trace
            .iter()
            .filter(|event| event["kind"] == "pause_join_taken")
            .map(|event| event["turn"].as_u64().unwrap())
            .collect::<Vec<_>>();
        if joins {
            assert_eq!(recorded, [h.old().turn()]);
        } else {
            assert!(recorded.is_empty());
        }
    }
}
