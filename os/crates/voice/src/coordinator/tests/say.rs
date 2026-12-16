//! The say service's turn (#939): a say becomes the voice's written turn
//! through the real coordinator path, and its asker is told `spoken` only
//! when the turn completed with its audio played whole through the real
//! speaker control; a turn cut short, or one with no audio, is `dropped`
//! with what became of it. The provider PCM and speaker receipts are
//! authored, not acoustic evidence.
use super::*;
use crate::say::{Answer, Outcome};
use pai_audio::ownership::PlaybackCursor;
use std::sync::mpsc;

struct Speaker {
    channels: WorkerChannels,
}
impl SpeakerControlIo for Speaker {
    fn next_speaker_event(&mut self) -> io::Result<Option<WorkerEvent>> {
        self.channels.control.receive()
    }
    fn publish_speaker_snapshot(&mut self, snapshot: Snapshot) -> io::Result<()> {
        self.channels.control.send(Control::Authority { snapshot })
    }
}

struct Test {
    _directory: SessionDirectory,
    speaker: Speaker,
    peer: WorkerChannels,
    owner: Controller,
    reply: Option<Reply>,
    pending: Option<PendingSpeaker>,
    snapshot: Snapshot,
    mask: PlaybackMask,
    trace: SessionState,
    cloud: CloudAvailability,
    sequence: u64,
    cursor: u64,
    answered: mpsc::Receiver<Answer>,
    /// The news the last turn ended with as heard (#1390).
    heard: Vec<String>,
    /// The skill of the say the last turn answered `spoken` (#8773).
    spoken: Option<String>,
}

impl Test {
    /// A say taken by the voice and begun: its written turn submitted to
    /// the provider, which has started it.
    fn new() -> Self {
        Self::writing("Remind them to call the bank.")
    }

    /// As [`Self::new`], the written turn saying `written`.
    fn writing(written: &str) -> Self {
        Self::writing_for("reminders", written)
    }

    /// As [`Self::writing`], the say asked by `skill`.
    fn writing_for(skill: &str, written: &str) -> Self {
        Self::writing_origin(
            skill,
            written,
            (crate::speak_now::Source::Answer, "skill_says"),
        )
    }

    fn writing_origin(
        skill: &str,
        written: &str,
        (source, basis): (crate::speak_now::Source, &'static str),
    ) -> Self {
        Self::writing_ticket(written, (source, basis), crate::say::ticket_for_test(skill))
    }

    fn writing_ticket(
        written: &str,
        (source, basis): (crate::speak_now::Source, &'static str),
        (ticket, answered): (crate::say::Ticket, mpsc::Receiver<Answer>),
    ) -> Self {
        let directory = SessionDirectory::create().unwrap();
        let (channels, peer) = pair(&directory, "speaker");
        let (mut provider, mut provider_peer) = pair(&directory, "provider");
        let mut speaker = Speaker { channels };
        let mut owner = Controller::new(new_boot().unwrap(), now());
        owner
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = MonoTime::from_micros(monotonic_us() + 1_000_000);
        owner
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        owner
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        let mut reply = None;
        let mut queue = VecDeque::new();
        let mut trace = SessionState::default();
        let snapshot = commit_written_turn(
            source,
            &mut owner,
            &mut reply,
            &mut queue,
            written,
            false,
            basis,
            1,
            PlayoutStart::default(),
            &mut trace,
            |state| speaker.publish_speaker_snapshot(state),
        )
        .unwrap();
        reply.as_mut().unwrap().say = Some(ticket);
        let turn = reply.as_ref().unwrap().owner;
        assert!(matches!(queue.front(), Some(ProviderInput::Written {
            request, session: 1, text, look: false, ..
        }) if *request == turn.turn() && text == written));
        let mut cloud = CloudAvailability::default();
        cloud.observe(ready_link(1, 1), monotonic_us()).unwrap();
        flush_provider_input(&cloud, &mut reply, &mut queue, &mut provider.data).unwrap();
        assert!(matches!(
            provider_peer.data.receive::<ProviderInput>().unwrap(),
            Some(ProviderInput::Written { request, .. }) if request == turn.turn()
        ));
        observe_provider_output(
            &mut cloud,
            &mut reply,
            &ProviderOutput::Started {
                request: turn.turn(),
                session: 1,
                waiting_for_barrier: false,
            },
        )
        .unwrap();
        Self {
            _directory: directory,
            speaker,
            peer,
            owner,
            reply,
            pending: None,
            snapshot,
            mask: PlaybackMask::new(TurnTaking::VadOnly),
            trace,
            cloud,
            sequence: 0,
            cursor: 0,
            answered,
            heard: Vec::new(),
            spoken: None,
        }
    }

    fn renew_input_evidence(&mut self) {
        let until = MonoTime::from_micros(monotonic_us() + 1_000_000);
        self.owner
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        self.owner
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
    }

    fn event(&mut self, event: WorkerEvent) {
        self.peer.control.send(event).unwrap();
        service_speaker_control(
            &mut self.speaker,
            &mut self.owner,
            &mut self.reply,
            &mut self.pending,
            &mut self.mask,
            &mut self.snapshot,
            &mut 0,
            &mut 16,
            &mut self.trace,
            &mut None,
        )
        .unwrap();
    }

    fn queue_generation(&mut self, value: i16) {
        self.renew_input_evidence();
        let request = self.reply.as_ref().unwrap().owner.turn();
        let received_at = monotonic_us();
        let samples = vec![value; 240];
        observe_provider_output(
            &mut self.cloud,
            &mut self.reply,
            &ProviderOutput::Audio {
                spoken: true,
                request,
                sequence: self.sequence + 1,
                provider_event_at_us: received_at,
                source_frames: samples.len(),
                source_offset: 0,
                samples: samples.clone(),
            },
        )
        .unwrap();
        let current = self.reply.as_mut().unwrap();
        current.append_provider_audio(samples, received_at);
        current.had_audio = true;
        observe_provider_output(
            &mut self.cloud,
            &mut self.reply,
            &ProviderOutput::GenerationComplete { request },
        )
        .unwrap();
    }

    /// One generation of the model's audio, handed to the speaker.
    fn generation(&mut self, value: i16) -> SpeakerChunk {
        self.queue_generation(value);
        dispatch_speaker_chunk(
            &mut self.owner,
            &mut self.reply,
            &mut self.speaker.channels.data,
            &mut self.pending,
            &mut self.sequence,
            &mut self.snapshot,
            &mut self.mask,
        )
        .unwrap();
        let chunk = self.peer.data.receive::<SpeakerChunk>().unwrap().unwrap();
        self.trace
            .receipts
            .dispatched(chunk.permit.owner(), chunk.chunk_sequence)
            .unwrap();
        chunk
    }

    fn accept(&mut self, chunk: &SpeakerChunk, frames: usize) {
        let at = monotonic_us();
        self.event(WorkerEvent::Playback {
            owner: chunk.permit.owner(),
            turn: chunk.permit.owner().turn(),
            sequence: chunk.chunk_sequence,
            first_sample: PlaybackCursor {
                epoch: 1,
                frame: self.cursor,
            },
            end_sample: PlaybackCursor {
                epoch: 1,
                frame: self.cursor + frames as u64,
            },
            queue_observed_at_us: at,
            queued_frames: 0,
            accepted_frames: frames,
            observed_at_us: at,
        });
        self.cursor += frames as u64;
    }

    fn retire(&mut self, chunk: &SpeakerChunk) {
        self.event(WorkerEvent::SpeechRetired {
            owner: chunk.permit.owner(),
            sequence: chunk.chunk_sequence,
            final_sample: PlaybackCursor {
                epoch: 1,
                frame: self.cursor,
            },
            observed_at_us: monotonic_us(),
        });
    }

    fn provider_complete(&mut self) {
        let request = self.reply.as_ref().unwrap().owner.turn();
        observe_provider_output(
            &mut self.cloud,
            &mut self.reply,
            &ProviderOutput::TurnComplete {
                request,
                idle: true,
            },
        )
        .unwrap();
    }

    /// As the voice's loop ends a settled turn: completed, published, and
    /// the say answered.
    fn finish_if_settled(&mut self) -> bool {
        let current = self.reply.as_mut().unwrap();
        if !current.settled(&self.pending) {
            return false;
        }
        self.owner.complete_turn(now(), current.owner).unwrap();
        self.snapshot = self.owner.snapshot(now()).unwrap();
        self.speaker
            .publish_speaker_snapshot(self.snapshot)
            .unwrap();
        self.spoken = current.answer_say(&self.pending, self.snapshot);
        self.heard = current.heard_news(&self.pending, self.snapshot);
        self.reply = None;
        true
    }
}

/// #8773 (`PAI_AIR_FACTS` with `PAI_SKILL_SAY_WAITS`): a say answered
/// `spoken` names its skill as its turn ends; the Stuffy air skill's tells
/// the provider workers the air's note is told, with both switches on, and
/// no other skill's does, nor one cut short. With either switch off it tells
/// nothing: `PAI_AIR_FACTS` alone, on in the product, is today's.
#[test]
fn only_the_stuffy_air_skills_line_said_whole_tells_the_air_told() {
    for (skill, tells) in [
        (crate::air_told::SKILL, true),
        ("posture", false),
        ("reminders", false),
    ] {
        let mut test = Test::writing_for(skill, "Suggest a window.");
        let first = test.generation(17);
        test.provider_complete();
        test.accept(&first, 240);
        test.retire(&first);
        assert!(test.finish_if_settled());
        assert_eq!(test.answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
        assert_eq!(test.spoken.as_deref(), Some(skill));
        assert_eq!(
            tells_air_said(true, test.spoken.as_deref()),
            tells,
            "{skill}"
        );
        assert!(!tells_air_said(false, test.spoken.as_deref()));
    }
    let mut cut = Test::writing_for(crate::air_told::SKILL, "Suggest a window.");
    let first = cut.generation(17);
    cut.accept(&first, 120);
    cancel_reply(
        &mut cut.owner,
        &mut cut.reply,
        &mut cut.trace,
        "user_interrupted",
    )
    .unwrap();
    assert!(matches!(
        cut.answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped(_)))
    ));
    assert_eq!(cut.spoken, None, "cut short: nothing to tell");
    assert!(!tells_air_said(true, None));
}

/// Two generations, each accepted and retired, then the provider's
/// completion: `spoken`, and not a moment before the turn settles.
#[test]
fn a_say_whose_turn_completes_with_its_audio_played_is_spoken() {
    let mut test = Test::new();
    let first = test.generation(17);
    test.accept(&first, 240);
    test.retire(&first);
    assert!(!test.finish_if_settled(), "one generation is not the turn");
    assert!(test.answered.try_recv().is_err());
    let second = test.generation(23);
    test.provider_complete();
    test.accept(&second, 240);
    assert!(!test.finish_if_settled(), "accepted is not retired");
    assert!(test.answered.try_recv().is_err());
    test.retire(&second);
    assert!(test.finish_if_settled());
    assert_eq!(test.answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
}

/// #6749 D (lamp-52e6, 13 Nov): a skill task's ask said whole, with gaps in
/// its playback, was answered `dropped`
/// (`audio_written_with_playback_gaps_unscored`), so pai-skills counted it
/// unsaid and asked again 10 min later. A say that played to its end
/// through gaps, nobody's turn taken over it, is `spoken`, however much of
/// it the gaps' zeros were; one cut over its gaps is still dropped.
#[test]
fn a_say_played_to_its_end_through_gaps_is_spoken() {
    for zeros in [0, 64, 2_400] {
        let mut test = Test::new();
        let first = test.generation(17);
        test.accept(&first, 240);
        test.retire(&first);
        let current = test.reply.as_mut().unwrap();
        current.playback_gaps = 2;
        current.gap_zeros.total = zeros;
        test.provider_complete();
        assert!(test.finish_if_settled());
        assert_eq!(
            test.answered.try_recv(),
            Ok(Answer::Done(Outcome::Spoken)),
            "{zeros} zero frames"
        );
    }
    let mut cut = Test::new();
    let first = cut.generation(17);
    cut.accept(&first, 120);
    cut.reply.as_mut().unwrap().playback_gaps = 1;
    cancel_reply(
        &mut cut.owner,
        &mut cut.reply,
        &mut cut.trace,
        "user_interrupted",
    )
    .unwrap();
    assert_eq!(
        cut.answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("user_interrupted".into())))
    );
}

/// A person speaks over it: the voice cancels the turn, and the asker is
/// told it was dropped, and why.
#[test]
fn a_say_cut_short_is_dropped_with_why() {
    let mut test = Test::new();
    let first = test.generation(17);
    test.accept(&first, 120);
    cancel_reply(
        &mut test.owner,
        &mut test.reply,
        &mut test.trace,
        "user_interrupted",
    )
    .unwrap();
    assert_eq!(
        test.answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("user_interrupted".into())))
    );
}

/// #7689 (`PAI_CARE_LINE`): with the care hold holding, a skill's say
/// nobody asked for that is under way is cut, and its asker is told only
/// `held`, nothing of why. The voice's own say, or any say with the hold
/// not holding, is never cut by it.
#[test]
fn the_care_hold_cuts_a_skills_say_under_way_and_tells_its_asker_only_held() {
    let mut test = Test::writing("Here's a fun fact about otters!");
    let first = test.generation(17);
    test.accept(&first, 120);
    assert!(
        !care_cuts(true, test.reply.as_ref()),
        "the voice's own say is not the hold's"
    );
    let (ticket, answered) = crate::say::unasked_ticket_for_test("fun-facts");
    test.reply.as_mut().unwrap().say = Some(ticket);
    assert!(
        !care_cuts(false, test.reply.as_ref()),
        "the hold not holding"
    );
    assert!(care_cuts(true, test.reply.as_ref()));
    cut_for_care(&mut test.owner, &mut test.reply, &mut test.trace).unwrap();
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("held".into())))
    );
    assert!(test.reply.is_none());
    // The queued sound the speaker drops is the cut's own, expected: never
    // an unexpected discard that ends the voice (App Only's P1 on #8388).
    assert!(test.trace.receipts.discard(first.permit.owner()));
    assert!(!care_cuts(true, test.reply.as_ref()), "nothing left to cut");
}

/// "Where you sit"'s intro through the coordinator's own path (jarvis's P3
/// on #4120): the walk's note committed as a written turn, bound to it by
/// `bind_opener`, and reported as the loop reports it. Played whole and
/// settled, it keeps `opened`; a head touch that stops it after some of it
/// played (gone unsettled, so `Cut`) leaves `opened` false.
#[test]
fn the_setup_intro_is_kept_as_said_only_when_its_committed_turn_was_heard_whole() {
    use crate::onboarding::{Delivery, Framing, Onboarding};
    let face = Framing {
        size: 0.2,
        x: 0.0,
        y: 0.0,
    };
    for whole in [true, false] {
        let directory =
            std::env::temp_dir().join(format!("lv-say-opener-{}-{whole}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir(&directory).unwrap();
        let mut walk = Onboarding::at(directory.join("progress.json"));
        let note = (1..20)
            .find_map(|second| {
                let at = second * 1_000_000;
                walk.drain_storage_for_test(at);
                walk.tick(at, at, true, false, Some(face), true)
            })
            .expect("the intro");
        // The opener: the intro, then step one's ask.
        assert!(
            note.contains("Step one: sit where you usually sit, and look at me."),
            "{note}"
        );
        let mut test = Test::writing(&note);
        let bound = {
            let owner = test.reply.as_ref().unwrap().owner;
            (owner.boot(), owner.turn())
        };
        assert!(walk.bind_opener(bound.0, bound.1));
        assert_eq!(walk.invitation_binding(), Some(bound));
        let mut audio = false;
        let first = test.generation(17);
        if whole {
            test.provider_complete();
            test.accept(&first, 240);
            test.retire(&first);
            latch_invitation_sounded(&test.reply, Some(bound), &mut audio);
            // As the loop's settled report.
            let current = test.reply.as_mut().unwrap();
            assert!(current.settled(&test.pending));
            test.owner.complete_turn(now(), current.owner).unwrap();
            test.snapshot = test.owner.snapshot(now()).unwrap();
            let delivery = current.invitation_delivery(&test.pending, test.snapshot, audio);
            assert_eq!(delivery, Delivery::Whole);
            test.reply = None;
            walk.invitation_finished(bound.0, bound.1, delivery, monotonic_us());
        } else {
            test.accept(&first, 120);
            latch_invitation_sounded(&test.reply, Some(bound), &mut audio);
            cancel_reply(
                &mut test.owner,
                &mut test.reply,
                &mut test.trace,
                "head_stop",
            )
            .unwrap();
            assert!(test.reply.is_none());
            // As the loop's "gone unsettled" report.
            assert_eq!(walk.invitation_binding(), Some(bound));
            let delivery = Delivery::unsettled(audio);
            assert_eq!(delivery, Delivery::Cut);
            walk.invitation_finished(bound.0, bound.1, delivery, monotonic_us());
        }
        assert_eq!(walk.invitation_binding(), None);
        walk.drain_storage_for_test(0);
        assert_eq!(walk.kept().opened, whole, "whole {whole}");
        let _ = fs::remove_dir_all(&directory);
    }
}

/// The model said nothing: the turn settles with no audio, and the say is
/// dropped as `no_audio_answer`.
#[test]
fn a_say_the_model_left_silent_is_dropped() {
    let mut test = Test::new();
    test.provider_complete();
    assert!(test.finish_if_settled());
    assert_eq!(
        test.answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("no_audio_answer".into())))
    );
}

/// The news a turn told: two tasks told together, as `tell_together` gives
/// them, put on the turn by the news branch's own `news_on` (the reviewer
/// on #1425: with that a no-op, no harness would ever close).
const NEWS: [&str; 2] = ["s1:147:67", "s1:148:70"];
/// The keys of the news begun since the last call ([`crate::task_news::begun`]).
fn begun_keys() -> Vec<String> {
    crate::task_news::take_begun()
        .into_iter()
        .map(|(_, key)| key)
        .collect()
}
fn telling_news(test: &mut Test) {
    let told = crate::task_news::News {
        key: NEWS[0].into(),
        note: "(News from work you handed over.)".into(),
        until: None,
        progress: None,
        finished: None,
        also: vec![NEWS[1].into()],
        short: None,
    };
    news_on(
        told,
        crate::task_news::NotHeard(std::sync::mpsc::channel().0),
        &mut test.reply,
    );
    assert_eq!(test.reply.as_ref().unwrap().news, NEWS);
}

/// #1390, the reviewer on #1425: the news a turn told reaches the tasks
/// part (so that its harness may be closed) only as the turn ends heard
/// whole, on the proof a say's `spoken` takes; every key told together
/// with it too, and not a moment before.
/// #6530: the tasks part is told the news began as its first words reach
/// the speaker, so the harness closes then, not once the turn ends.
#[test]
fn news_heard_whole_is_handed_on_as_the_turn_ends() {
    let _ = crate::task_news::take_begun();
    let mut test = Test::new();
    telling_news(&mut test);
    let chunk = test.generation(17);
    test.provider_complete();
    assert!(
        crate::task_news::take_begun().is_empty(),
        "nothing played yet"
    );
    test.accept(&chunk, 240);
    assert_eq!(begun_keys(), NEWS, "begun as it plays");
    assert!(!test.finish_if_settled(), "accepted is not retired");
    test.retire(&chunk);
    assert!(test.finish_if_settled());
    assert_eq!(test.heard, NEWS);
    assert!(crate::task_news::take_begun().is_empty());
}

/// #1390, the follow-up to #1425: news the person asked about
/// (`check_agent_task`) comes from the provider worker as `NewsAnswered`
/// for the request it was answered in. On that turn it is handed on as the
/// turn ends heard whole, like news told unasked; for another request, a
/// turn already over, it is let go.
#[test]
fn news_answered_to_a_question_rides_on_its_own_turn() {
    let mut test = Test::new();
    let turn = test.reply.as_ref().unwrap().owner.turn();
    for (request, key) in [(turn, "s1:2:4"), (turn + 1, "s1:3:5"), (turn, "s1:2:4")] {
        observe_provider_output(
            &mut test.cloud,
            &mut test.reply,
            &ProviderOutput::NewsAnswered {
                request,
                key: key.into(),
            },
        )
        .unwrap();
    }
    let chunk = test.generation(17);
    test.provider_complete();
    test.accept(&chunk, 240);
    test.retire(&chunk);
    assert!(test.finish_if_settled());
    assert_eq!(test.heard, ["s1:2:4"]);
}

/// A Stop or the person speaking over it cancels the turn: the news goes
/// with it, never handed on as heard. Its telling began, so its harness
/// is closed all the same (#6530); cut before any word played, it stays
/// open.
#[test]
fn news_cut_short_is_never_handed_on() {
    let _ = crate::task_news::take_begun();
    let mut test = Test::new();
    telling_news(&mut test);
    let chunk = test.generation(17);
    test.accept(&chunk, 120);
    cancel_reply(
        &mut test.owner,
        &mut test.reply,
        &mut test.trace,
        "user_interrupted",
    )
    .unwrap();
    assert!(test.reply.is_none());
    assert!(test.heard.is_empty());
    assert!(
        crate::task_news::take_begun()
            .iter()
            .map(|(_, key)| key.as_str())
            .take(2)
            .eq(NEWS)
    );

    let mut before = Test::new();
    telling_news(&mut before);
    let _ = before.generation(17);
    cancel_reply(
        &mut before.owner,
        &mut before.reply,
        &mut before.trace,
        "user_interrupted",
    )
    .unwrap();
    assert!(before.heard.is_empty());
    assert!(crate::task_news::take_begun().is_empty());
}

/// A turn that ends with no audio, or with a gap in its playback, is no news
/// heard. (Muting the mic takes the turn from its owner: it is cut short.)
/// #6530, on a lamp on 12 Nov: a news played with gaps
/// (`audio_written_with_playback_gaps_unscored`) kept its harness open 71 s
/// after the task went idle. Its telling began, so the tasks part is told
/// at once, whatever the score; a turn that played nothing tells nothing.
#[test]
fn news_not_heard_whole_is_never_handed_on() {
    let _ = crate::task_news::take_begun();
    let mut silent = Test::new();
    telling_news(&mut silent);
    silent.provider_complete();
    assert!(silent.finish_if_settled());
    assert!(silent.heard.is_empty());
    assert!(crate::task_news::take_begun().is_empty());

    let mut gap = Test::new();
    telling_news(&mut gap);
    let chunk = gap.generation(17);
    gap.accept(&chunk, 240);
    assert_eq!(begun_keys(), NEWS, "begun as it plays");
    gap.retire(&chunk);
    gap.reply.as_mut().unwrap().playback_gaps = 1;
    gap.provider_complete();
    assert!(gap.finish_if_settled());
    assert!(gap.heard.is_empty());
    // Begun again as the turn ends: the tasks part takes each key once
    // ([`crate::task_news::TaskNews::begun`]).
    assert_eq!(begun_keys(), NEWS);
}

/// #939, (c): with the switch, a due reminder or news waits for a skill's
/// ask, at most `SKILL_WAITS_US` from when it was first held: taken with
/// the ask's ticket when one is there, said by the voice once it has
/// waited, and at once without the switch. Another one due begins its own
/// wait; an ask for the other source is not taken.
#[test]
fn a_due_reminder_or_news_waits_for_a_skill_at_most_its_time() {
    use crate::say::{SKILL_WAITS_US, Says, Source};
    let mut held = None;
    let mut idle = Says::idle_for_test();
    // Without the switch and nobody asking: said at once, as always.
    assert!(matches!(
        for_skill(
            Some(&mut idle),
            Source::Schedule,
            false,
            "s/1/1",
            None,
            &mut held,
            0
        ),
        Some(None)
    ));
    // With no say service nothing can ask: said at once, switch or not
    // (Fourth on #1038).
    assert!(matches!(
        for_skill(None, Source::Schedule, true, "s/1/1", None, &mut held, 0),
        Some(None)
    ));
    assert_eq!(held, None);
    // With it and nobody asking: held, and said by the voice at 10 s.
    let mut wait = |key: &str, at: u64, held: &mut Option<(String, u64)>| {
        for_skill(Some(&mut idle), Source::Schedule, true, key, None, held, at)
    };
    assert!(wait("s/1/1", 1_000, &mut held).is_none());
    assert!(wait("s/1/1", SKILL_WAITS_US, &mut held).is_none());
    // Another reminder due begins its own wait.
    assert!(wait("s/2/1", SKILL_WAITS_US + 5, &mut held).is_none());
    assert!(matches!(
        wait("s/2/1", 2 * SKILL_WAITS_US + 5, &mut held),
        Some(None)
    ));
    assert_eq!(held, None);
    // Without the switch, a skill that asked is still told: its ask is
    // taken, and it moves with the words (Fourth on #1038).
    let (mut says, answered) = Says::asking_for_test(Source::Schedule, "reminders", 60_000_000);
    let ticket = for_skill(
        Some(&mut says),
        Source::Schedule,
        false,
        "s/3/1",
        None,
        &mut held,
        2_000,
    )
    .flatten()
    .expect("the skill's ticket, switch off");
    ticket.answer(Outcome::Spoken);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    // A skill asked for news: a reminder does not take it; news does.
    let (mut says, answered) = Says::asking_for_test(Source::Tasks, "task-news", 60_000_000);
    assert!(
        for_skill(
            Some(&mut says),
            Source::Schedule,
            true,
            "s/4/1",
            None,
            &mut held,
            2_000
        )
        .is_none()
    );
    let taken = for_skill(
        Some(&mut says),
        Source::Tasks,
        true,
        "t/7",
        None,
        &mut held,
        2_000,
    );
    let ticket = taken.flatten().expect("the skill's ticket");
    assert_eq!(ticket.skill(), "task-news");
    assert_eq!(held, None);
    ticket.answer(Outcome::Spoken);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    assert_eq!(says.waiting(), 0);
}

/// The reviewer on #1042: news of task 9 is first in line, and the Task
/// news skill asks for task 10. With `PAI_TASK_NEWS=skill` 9's news does
/// not take 10's ask: it waits its 10 s for an ask of its own, then the
/// voice says it, and 10's ask is still there for 10's news.
#[test]
fn news_takes_only_an_ask_for_its_own_task() {
    use crate::say::{SKILL_WAITS_US, Says, Source};
    let (mut says, answered) =
        Says::asking_for_task_test(Source::Tasks, "task-news", Some(10), 60_000_000);
    let mut held = None;
    let mut nine = |now_us| {
        for_skill(
            Some(&mut says),
            Source::Tasks,
            true,
            "s:9:1",
            Some(9),
            &mut held,
            now_us,
        )
    };
    assert!(nine(1_000).is_none(), "9 waits for its own ask");
    assert!(matches!(nine(1_000 + SKILL_WAITS_US), Some(None)));
    let ticket = for_skill(
        Some(&mut says),
        Source::Tasks,
        true,
        "s:10:1",
        Some(10),
        &mut held,
        2_000 + SKILL_WAITS_US,
    )
    .flatten()
    .expect("10's ask, for 10's news");
    ticket.answer(Outcome::Spoken);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
}

/// The reviewer's P2 on #1667: news waits for the Task news skill from when
/// the voice had it, the moment the skill asks, and not from when it could
/// first be told. Settled while nobody was there and first told 30 s later,
/// when someone is back, the skill's ask is long gone: the voice tells it
/// at once, not 10 s later still. Had 3 s before it can be told, it waits
/// out the rest of the 10 s, from when it was had however often it is held
/// again, and the skill's ask is taken when it comes. A reminder, nothing
/// had for it, waits all 10 s from when it can be said.
#[test]
fn news_waits_for_its_skill_from_when_the_voice_had_it() {
    use crate::say::{SKILL_WAITS_US, Says, Source};
    let had = 1_000_000;
    let mut idle = Says::idle_for_test();
    let news = |says: &mut Says, key: &str, task, now_us, held: &mut Option<(String, u64)>| {
        hold_from(held, key, Some(had));
        for_skill(Some(says), Source::Tasks, true, key, task, held, now_us)
    };
    let mut held = None;
    assert!(matches!(
        news(&mut idle, "s:9:1", Some(9), had + 30_000_000, &mut held),
        Some(None)
    ));
    assert_eq!(held, None);
    assert!(news(&mut idle, "s:10:1", Some(10), had + 3_000_000, &mut held).is_none());
    // Held again on later ticks, and had later by the caller's count: the
    // wait keeps its start.
    hold_from(&mut held, "s:10:1", Some(had + 5_000_000));
    assert_eq!(held, Some(("s:10:1".to_owned(), had)));
    assert!(
        for_skill(
            Some(&mut idle),
            Source::Tasks,
            true,
            "s:10:1",
            Some(10),
            &mut held,
            had + SKILL_WAITS_US - 1
        )
        .is_none()
    );
    assert!(matches!(
        news(
            &mut idle,
            "s:10:1",
            Some(10),
            had + SKILL_WAITS_US,
            &mut held
        ),
        Some(None)
    ));
    // Within its 10 s, the skill's ask for it is taken: the sway comes with
    // the words.
    let (mut says, answered) =
        Says::asking_for_task_test(Source::Tasks, "task-news", Some(11), 60_000_000);
    let ticket = news(&mut says, "s:11:1", Some(11), had + 5_000_000, &mut held)
        .flatten()
        .expect("11's ask, for 11's news");
    ticket.answer(Outcome::Spoken);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    // Nothing had: held from when it can be said, as a reminder is.
    hold_from(&mut held, "s/1/1", None);
    assert_eq!(held, None);
    let reminder = |held: &mut Option<(String, u64)>, now_us| {
        for_skill(
            Some(&mut Says::idle_for_test()),
            Source::Schedule,
            true,
            "s/1/1",
            None,
            held,
            now_us,
        )
    };
    assert!(reminder(&mut held, had + 30_000_000).is_none());
    assert!(reminder(&mut held, had + 30_000_000 + SKILL_WAITS_US - 1).is_none());
    assert!(matches!(
        reminder(&mut held, had + 30_000_000 + SKILL_WAITS_US),
        Some(None)
    ));
}

/// [`news_for_skill`] counts the wait from when the news came in
/// (`TaskNews::found_at`): in 30 s ago, told at once; in 3 s ago, it waits.
#[test]
fn news_first_in_line_waits_from_when_it_came_in() {
    use crate::say::Says;
    use std::time::Duration;
    let news = |task: u64| crate::task_news::News {
        key: format!("s1:{task}:1"),
        note: "(News from work you handed over.)".into(),
        until: None,
        progress: None,
        finished: None,
        also: Vec::new(),
        short: None,
    };
    let mut idle = Says::idle_for_test();
    let mut held = None;
    let mut long_ago =
        crate::task_news::TaskNews::waiting_for_test(news(9), Duration::from_secs(30));
    assert!(matches!(
        news_for_skill(&mut long_ago, Some(&mut idle), true, &mut held),
        Some(None)
    ));
    let mut lately = crate::task_news::TaskNews::waiting_for_test(news(10), Duration::from_secs(3));
    assert!(news_for_skill(&mut lately, Some(&mut idle), true, &mut held).is_none());
    assert!(held.is_some_and(|(key, _)| key == "s1:10:1"));
}

/// #938: an owner with nothing under way and listening ready, as at rest.
fn resting_owner() -> Controller {
    let mut owner = Controller::new(new_boot().unwrap(), now());
    owner
        .set_microphone_permission(now(), Permission::Allowed)
        .unwrap();
    let until = MonoTime::from_micros(monotonic_us() + 1_000_000);
    owner
        .set_capture(now(), CaptureState::RetainingUntil(until))
        .unwrap();
    owner
        .set_admission(now(), AdmissionState::OpenUntil(until))
        .unwrap();
    owner
}

/// The say service's gates at rest, but for what `reply` and `admission`
/// say: nothing queued or pending, quiet heard, 15 s since the last turn.
fn sound_now(
    owner: &mut Controller,
    reply: &Option<Reply>,
    admission: &InputAdmission,
    says: &crate::say::Says,
) -> crate::say::SoundNow {
    let snapshot = owner.snapshot(now()).unwrap();
    skill_sound_now(
        SoundGates {
            at_us: monotonic_us(),
            paused: false,
            snapshot: &snapshot,
            reply,
            provider_queue: &VecDeque::new(),
            speaker_pending: &None,
            playback_mask: &PlaybackMask::new(TurnTaking::VadOnly),
            admission,
            submission_draining: false,
            heard_quiet: true,
            reply_owed: false,
            reminder_waiting: false,
            since_turn_us: crate::say::QUIET_US,
        },
        says,
    )
}

/// A skill's sound taken from `says` and played, or refused.
fn take_sound(
    says: &mut crate::say::Says,
    now_is: &crate::say::SoundNow,
    owner: &mut Controller,
    reply: &mut Option<Reply>,
    trace: &mut SessionState,
) -> bool {
    play_skill_sound(
        says,
        now_is,
        monotonic_us(),
        owner,
        reply,
        &mut VecDeque::new(),
        &mut None,
        &mut InputAdmission::default(),
        &mut TurnDetector::default(),
        &mut false,
        PlayoutStart::default(),
        trace,
        None,
        |_| Ok(()),
    )
    .unwrap()
    .is_some()
}

/// The speaker's side of a sound: its chunks dispatched and each accepted.
struct Played {
    _directory: SessionDirectory,
    speaker: Speaker,
    peer: WorkerChannels,
    last: SpeakerChunk,
    cursor: u64,
    snapshot: Snapshot,
    mask: PlaybackMask,
    /// Every sample the speaker was handed, in turn.
    heard: Vec<i16>,
}

fn play_sound(
    owner: &mut Controller,
    reply: &mut Option<Reply>,
    pending: &mut Option<PendingSpeaker>,
    trace: &mut SessionState,
    chunks: usize,
) -> Played {
    play_sound_with(owner, reply, pending, trace, chunks, |_| {})
}

/// [`play_sound`], `before` called with each chunk's number before it is
/// handed to the speaker.
fn play_sound_with(
    owner: &mut Controller,
    reply: &mut Option<Reply>,
    pending: &mut Option<PendingSpeaker>,
    trace: &mut SessionState,
    chunks: usize,
    mut before: impl FnMut(usize),
) -> Played {
    let directory = SessionDirectory::create().unwrap();
    let (channels, mut peer) = pair(&directory, "speaker");
    let mut speaker = Speaker { channels };
    let mut snapshot = owner.snapshot(now()).unwrap();
    let mut mask = PlaybackMask::new(TurnTaking::VadOnly);
    let (mut sequence, mut cursor, mut last) = (0, 0, None);
    let mut heard = Vec::new();
    for at in 0..chunks {
        before(at);
        dispatch_speaker_chunk(
            owner,
            reply,
            &mut speaker.channels.data,
            pending,
            &mut sequence,
            &mut snapshot,
            &mut mask,
        )
        .unwrap();
        let chunk = peer.data.receive::<SpeakerChunk>().unwrap().unwrap();
        heard.extend_from_slice(&chunk.samples);
        trace
            .receipts
            .dispatched(chunk.permit.owner(), chunk.chunk_sequence)
            .unwrap();
        let at = monotonic_us();
        peer.control
            .send(WorkerEvent::Playback {
                owner: chunk.permit.owner(),
                turn: chunk.permit.owner().turn(),
                sequence: chunk.chunk_sequence,
                first_sample: PlaybackCursor {
                    epoch: 1,
                    frame: cursor,
                },
                end_sample: PlaybackCursor {
                    epoch: 1,
                    frame: cursor + 240,
                },
                queue_observed_at_us: at,
                queued_frames: 0,
                accepted_frames: 240,
                observed_at_us: at,
            })
            .unwrap();
        service_speaker_control(
            &mut speaker,
            owner,
            reply,
            pending,
            &mut mask,
            &mut snapshot,
            &mut 0,
            &mut 16,
            trace,
            &mut None,
        )
        .unwrap();
        cursor += 240;
        last = Some(chunk);
    }
    Played {
        _directory: directory,
        speaker,
        peer,
        last: last.unwrap(),
        cursor,
        snapshot,
        mask,
        heard,
    }
}

/// #938: a skill's sound at rest is played as the lamp's own turn, and
/// its asker told `begun`, then `spoken` once it played to its end; and
/// another within 30 s is refused.
#[test]
fn a_skill_sound_played_to_its_end_is_spoken() {
    let (mut says, answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let admission = InputAdmission::default();
    let now_is = sound_now(&mut owner, &reply, &admission, &says);
    assert_eq!(crate::say::may_play_sound(&now_is), Ok(()));
    assert!(take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        reply.as_ref().unwrap().notice.origin(),
        SpeechOrigin::SkillSound
    );
    // An app's sound is admitted as an app's, not the lamp's own (#8988).
    let admitted = trace
        .iter()
        .find(|row| row["kind"] == "input_admitted")
        .expect("its own turn");
    assert_eq!(admitted["admission_basis"], "skill_sound");
    assert_eq!(admitted["origin"], "app", "{admitted}");
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
    let mut played = play_sound(&mut owner, &mut reply, &mut pending, &mut trace, 2);
    assert!(played.last.end_of_speech);
    assert!(
        !reply.as_ref().unwrap().settled(&pending),
        "accepted is not retired"
    );
    played
        .peer
        .control
        .send(WorkerEvent::SpeechRetired {
            owner: played.last.permit.owner(),
            sequence: played.last.chunk_sequence,
            final_sample: PlaybackCursor {
                epoch: 1,
                frame: played.cursor,
            },
            observed_at_us: monotonic_us(),
        })
        .unwrap();
    service_speaker_control(
        &mut played.speaker,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut played.mask,
        &mut played.snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    let current = reply.as_mut().unwrap();
    assert!(current.settled(&pending));
    owner.complete_turn(now(), current.owner).unwrap();
    let snapshot = owner.snapshot(now()).unwrap();
    current.answer_say(&pending, snapshot);
    reply = None;
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    // Another sound within 30 s of it: refused.
    let (mut again, answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    again.sound_played(monotonic_us());
    let now_is = sound_now(&mut owner, &reply, &admission, &again);
    assert!(!take_sound(
        &mut again, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(reply.is_none());
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Refused(
            "a sound played less than 30 s ago".into()
        )))
    );
}

/// The local leader's 2 Nov: a paired computer's exact line, its words as
/// sent with no model, is played as the lamp's own turn once nobody is
/// talking with the lamp, its asker told `begun`, then `spoken` once it
/// played to its end. While a conversation with the lamp goes on it waits,
/// unanswered, and plays after.
#[test]
fn an_exact_line_waits_for_the_person_then_is_played_to_spoken() {
    let (mut says, answered) = crate::say::Says::exact_for_test("control", vec![400; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let admission = InputAdmission::default();
    // Someone is talking with the lamp: it waits, unanswered, and nothing
    // plays.
    let talking = crate::say::SoundNow {
        conversing: true,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(!take_exact(
        &mut says, &talking, &mut owner, &mut reply, &mut trace
    ));
    assert!(reply.is_none());
    assert!(answered.try_recv().is_err(), "still waiting");
    // The person has stopped: played as the lamp's own line. (The voice's
    // thread is a global other tests write to, so its conversation is set
    // here, not read.)
    let now_is = crate::say::SoundNow {
        conversing: false,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(take_exact(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        reply.as_ref().unwrap().notice.origin(),
        SpeechOrigin::ExactLine
    );
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
    let mut played = play_sound(&mut owner, &mut reply, &mut pending, &mut trace, 2);
    assert!(played.last.end_of_speech);
    played
        .peer
        .control
        .send(WorkerEvent::SpeechRetired {
            owner: played.last.permit.owner(),
            sequence: played.last.chunk_sequence,
            final_sample: PlaybackCursor {
                epoch: 1,
                frame: played.cursor,
            },
            observed_at_us: monotonic_us(),
        })
        .unwrap();
    service_speaker_control(
        &mut played.speaker,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut played.mask,
        &mut played.snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    let current = reply.as_mut().unwrap();
    assert!(current.settled(&pending));
    owner.complete_turn(now(), current.owner).unwrap();
    let snapshot = owner.snapshot(now()).unwrap();
    current.answer_say(&pending, snapshot);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
}

/// lamp-52e6, 10 Nov: a skill's exact ask played to `spoken` never reached
/// the chat's history, so the next ask to unplug was answered from the
/// model's own last words ("I'm preparing to fold") with no call. Once
/// spoken, the line is the lamp's own in the next chat request's history.
#[test]
fn an_exact_skill_line_said_is_in_the_next_chat_requests_history() {
    let line = "My arm is folded. Shall I turn myself off now? Say yes, and I will.";
    let (mut says, answered) = crate::say::Says::words_for_test(
        "unplug",
        crate::say::Words::ExactSound {
            samples: vec![400; 480],
            text: Some(line.to_owned()),
            pieces: None,
        },
        crate::say::NORMAL_PRIORITY,
    );
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let admission = InputAdmission::default();
    let now_is = crate::say::SoundNow {
        conversing: false,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(take_exact(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
    let mut played = play_sound(&mut owner, &mut reply, &mut pending, &mut trace, 2);
    played
        .peer
        .control
        .send(WorkerEvent::SpeechRetired {
            owner: played.last.permit.owner(),
            sequence: played.last.chunk_sequence,
            final_sample: PlaybackCursor {
                epoch: 1,
                frame: played.cursor,
            },
            observed_at_us: monotonic_us(),
        })
        .unwrap();
    service_speaker_control(
        &mut played.speaker,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut played.mask,
        &mut played.snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    let current = reply.as_mut().unwrap();
    owner.complete_turn(now(), current.owner).unwrap();
    let snapshot = owner.snapshot(now()).unwrap();
    // The voice's thread is a global other tests write to, and their turns
    // are numbered as this one is: a fresh thread just before, and the line
    // looked for among the room's history, not as the whole of it.
    *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
    current.answer_say(&pending, snapshot);
    let (_, history) = crate::second_provider::worker::thread_and_history(0, None, None, None);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    assert!(
        history.contains(&crate::second_provider::net::Message::assistant(line)),
        "{history:?}"
    );
}

/// Waits up to 2 s for `what`.
fn until(what: impl Fn() -> bool) {
    for _ in 0..400 {
        if what() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("not within 2 s");
}

/// Fourteen's HOLD on #7897: a long exact line of three pieces whose third
/// fails to render plays its first two whole and in order, then ends; it
/// was not said whole, so it is never `spoken`, however its two pieces
/// played.
#[test]
fn a_long_exact_line_whose_last_piece_fails_to_render_is_not_spoken() {
    let line = "First, the lamp kept the room warm all evening and dimmed itself slowly while you read. \
        Second, it listened for the kettle and the door and asked before it turned the speaker up. \
        Third, it noted the weather at seven each morning and kept a short list of the day's tasks.";
    let render: crate::say::tts_cache::Render = Box::new(|text: &str| {
        if text.starts_with("First") {
            Ok(vec![100; 4_800])
        } else if text.starts_with("Second") {
            Ok(vec![200; 4_800])
        } else {
            Err("offline".into())
        }
    });
    let dir = std::env::temp_dir().join(format!("lamp-pieces-short-{}", std::process::id()));
    let cache = std::sync::Arc::new(crate::say::tts_cache::TtsCache::new(
        &dir, "Rachel", "m", "en", render,
    ));
    let Ok(crate::say::tts_cache::Played::Pieces(pieces)) = cache.render_played(line, None) else {
        panic!("rendered in pieces");
    };
    let feed = pieces.feed();
    // The second rendered at once, the third only once the first is taken.
    until(|| feed.held_samples() == 9_600);
    let (mut says, answered) = crate::say::Says::words_for_test(
        "fig-facts",
        crate::say::Words::ExactSound {
            samples: Vec::new(),
            text: None,
            pieces: Some(pieces),
        },
        crate::say::NORMAL_PRIORITY,
    );
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let admission = InputAdmission::default();
    let now_is = crate::say::SoundNow {
        conversing: false,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(take_exact(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
    // The first piece's 20 chunks, then the third's render fails, then the
    // second's 20, the last of them the line's end.
    let mut played = play_sound_with(&mut owner, &mut reply, &mut pending, &mut trace, 40, |at| {
        if at == 20 {
            until(|| feed.short());
        }
    });
    assert_eq!(played.heard.len(), 9_600);
    assert!(played.heard[..4_800].iter().all(|&sample| sample == 100));
    assert!(
        played.heard[4_800..9_360]
            .iter()
            .all(|&sample| sample == 200)
    );
    played
        .peer
        .control
        .send(WorkerEvent::SpeechRetired {
            owner: played.last.permit.owner(),
            sequence: played.last.chunk_sequence,
            final_sample: PlaybackCursor {
                epoch: 1,
                frame: played.cursor,
            },
            observed_at_us: monotonic_us(),
        })
        .unwrap();
    service_speaker_control(
        &mut played.speaker,
        &mut owner,
        &mut reply,
        &mut pending,
        &mut played.mask,
        &mut played.snapshot,
        &mut 0,
        &mut 16,
        &mut trace,
        &mut None,
    )
    .unwrap();
    let current = reply.as_mut().unwrap();
    owner.complete_turn(now(), current.owner).unwrap();
    let snapshot = owner.snapshot(now()).unwrap();
    current.answer_say(&pending, snapshot);
    assert!(
        matches!(answered.try_recv(), Ok(Answer::Done(Outcome::Dropped(_)))),
        "a line cut short by a piece not rendered is never spoken"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An exact line's event says the words it plays.
#[test]
fn an_exact_lines_event_carries_its_text() {
    let line = "Okay, I'll stay.";
    let (mut says, _answered) = crate::say::Says::words_for_test(
        "unplug",
        crate::say::Words::ExactSound {
            samples: vec![400; 480],
            text: Some(line.to_owned()),
            pieces: None,
        },
        crate::say::NORMAL_PRIORITY,
    );
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let now_is = crate::say::SoundNow {
        conversing: false,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(take_exact(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    let row = trace
        .iter()
        .find(|row| row["kind"] == "exact_line")
        .expect("an exact_line event");
    assert_eq!(row["text"], line, "{row}");
    // A computer's or an app's exact say is admitted as an app's (#8988).
    let admitted = trace
        .iter()
        .find(|row| row["kind"] == "input_admitted")
        .expect("its own turn");
    assert_eq!(admitted["admission_basis"], "exact_line");
    assert_eq!(admitted["origin"], "app", "{admitted}");
}

/// lamp-75c9, 2 Nov, 19:15: in a busy office the voice hears speech most of
/// the time, none of it to the lamp. An exact line plays through it: the
/// room's speech and a candidate line being heard, with no turn and no
/// conversation, do not hold it.
#[test]
fn an_exact_line_plays_through_the_rooms_speech() {
    let (mut says, answered) = crate::say::Says::exact_for_test("control", vec![400; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let office = crate::say::SoundNow {
        listening: true,
        since_turn_us: 0,
        conversing: false,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(take_exact(
        &mut says, &office, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        reply.as_ref().unwrap().notice.origin(),
        SpeechOrigin::ExactLine
    );
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
}

/// #5999 (the Reviewer-lead's HOLD on #6111): a skill's step's exact line,
/// asked `quiet`, keeps the quiet its priority bought it as a say: Dusty
/// air's nudge (priority 5) waits while two people talk in the room and
/// for [`crate::say::QUIET_US`] since the last turn, unanswered, and is
/// said once the room is quiet.
#[test]
fn a_skills_exact_line_waits_for_the_rooms_quiet_then_is_said() {
    let (mut says, answered) = crate::say::Says::quiet_exact_for_test(
        "dusty-air",
        vec![400; 480],
        crate::say::NORMAL_PRIORITY,
    );
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let rest = sound_now(&mut owner, &reply, &admission, &says);
    for (held, why) in [
        (
            crate::say::SoundNow {
                listening: true,
                conversing: false,
                ..rest
            },
            "someone in the room is speaking",
        ),
        (
            crate::say::SoundNow {
                since_turn_us: crate::say::QUIET_US - 1,
                conversing: false,
                ..rest
            },
            "the last turn is nearer than its quiet",
        ),
    ] {
        assert!(
            !take_exact(&mut says, &held, &mut owner, &mut reply, &mut trace),
            "{why}"
        );
        assert!(reply.is_none(), "{why}");
        assert!(answered.try_recv().is_err(), "{why}: still waiting");
    }
    let quiet = crate::say::SoundNow {
        conversing: false,
        ..rest
    };
    assert!(take_exact(
        &mut says, &quiet, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        reply.as_ref().unwrap().notice.origin(),
        SpeechOrigin::ExactLine
    );
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
}

/// #6899 (row-5747n D, lamp-52e6, build 12200, 12 Nov 09:13): "Yes." to the
/// turn-off ask under an update lock, and the voice model answered it in a
/// turn of its own. The skill's update line then waited out its 30 s while
/// that conversation went on, and was never said. The prepare-unplug
/// skill's exact lines answer the person's own unplug conversation: they
/// don't wait for it, only for the lamp's speaker. Another's exact line
/// still waits.
#[test]
fn the_unplug_skills_exact_line_answers_the_conversation_it_is_in() {
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let (mut other, other_answered) = crate::say::Says::exact_for_test("control", vec![400; 480]);
    let talking = crate::say::SoundNow {
        conversing: true,
        ..sound_now(&mut owner, &reply, &admission, &other)
    };
    assert!(!take_exact(
        &mut other, &talking, &mut owner, &mut reply, &mut trace
    ));
    assert!(other_answered.try_recv().is_err(), "still waiting");
    let (mut says, answered) = crate::say::Says::words_for_test(
        "prepare-unplug",
        crate::say::Words::ExactSound {
            samples: vec![400; 480],
            text: Some(crate::language::UNPLUG_UPDATING.to_owned()),
            pieces: None,
        },
        8,
    );
    let speaking = crate::say::SoundNow {
        playing: true,
        ..talking
    };
    assert!(
        !take_exact(&mut says, &speaking, &mut owner, &mut reply, &mut trace),
        "it waits for the lamp's own words to end"
    );
    assert!(take_exact(
        &mut says, &talking, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        reply.as_ref().unwrap().notice.origin(),
        SpeechOrigin::ExactLine
    );
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
}

/// #7363 (El's P1): on the product's second route a made skill is run now
/// in the worker's process, and the say service reads the run in the
/// coordinator's. The worker tells it as `MadeRunNow`, over the wire, and
/// only once the coordinator has kept it does the skill's failure line,
/// asked as the answer, play through the conversation going on. Before
/// that it waits as any exact line.
#[test]
fn a_run_made_in_the_worker_lets_its_failure_answer_the_conversation() {
    let skill = "fig-facts-worker-7363";
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let (mut says, answered) = crate::say::Says::answers_exact_for_test(skill, vec![400; 480]);
    let talking = crate::say::SoundNow {
        conversing: true,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(
        !take_exact(&mut says, &talking, &mut owner, &mut reply, &mut trace),
        "no run kept here yet: it waits for the conversation"
    );
    assert!(answered.try_recv().is_err(), "still waiting");
    // The worker's side: the run's own answer to the model, as `made_run`
    // makes it, told the coordinator over the worker's channel.
    let told = json!({crate::made_run::RUN: skill, "ran": true, "says": false});
    let output = ProviderOutput::MadeRunNow {
        request: 40,
        skill: crate::made_run::ran_of(&told).unwrap(),
    };
    let wire = serde_json::to_string(&output).unwrap();
    let ProviderOutput::MadeRunNow {
        request,
        skill: got,
    } = serde_json::from_str::<ProviderOutput>(&wire).unwrap()
    else {
        panic!("{wire}");
    };
    // The coordinator's side keeps it.
    made_run_now(request, &got, &mut trace).unwrap();
    assert!(take_exact(
        &mut says, &talking, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
}

/// #7060 (case B on lamp-52e6: "unplug", the fold, the ask, "No."): the
/// "No." was still the voice model's turn in flight, queued but not yet
/// played, when the skill's stay line came. The line answers the
/// conversation, not that turn: it waits until the lamp has nothing on its
/// way to the speaker and nobody is heard, then plays. Taken at once, it
/// opened a sound turn that never played and was dropped as "the voice has
/// gone".
#[test]
fn the_unplug_skills_exact_line_waits_for_a_turn_still_on_its_way() {
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let (mut says, answered) = crate::say::Says::words_for_test(
        "prepare-unplug",
        crate::say::Words::ExactSound {
            samples: vec![400; 480],
            text: Some(crate::language::UNPLUG_STAY.to_owned()),
            pieces: None,
        },
        8,
    );
    let rest = sound_now(&mut owner, &reply, &admission, &says);
    let queued = crate::say::SoundNow {
        conversing: true,
        speaking: true,
        playing: false,
        ..rest
    };
    assert!(
        !take_exact(&mut says, &queued, &mut owner, &mut reply, &mut trace),
        "it waits for the turn still on its way"
    );
    assert!(answered.try_recv().is_err(), "still waiting");
    let heard = crate::say::SoundNow {
        conversing: true,
        listening: true,
        ..rest
    };
    assert!(
        !take_exact(&mut says, &heard, &mut owner, &mut reply, &mut trace),
        "it waits while someone is heard"
    );
    assert!(answered.try_recv().is_err(), "still waiting");
    let done = crate::say::SoundNow {
        conversing: true,
        speaking: false,
        listening: false,
        ..rest
    };
    assert!(take_exact(
        &mut says, &done, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
}

/// An exact line asked while the lamp is muted is refused at once, with
/// why, and nothing plays.
#[test]
fn an_exact_line_while_muted_is_refused() {
    let (mut says, answered) = crate::say::Says::exact_for_test("control", vec![400; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let admission = InputAdmission::default();
    let muted = crate::say::SoundNow {
        muted: true,
        ..sound_now(&mut owner, &reply, &admission, &says)
    };
    assert!(!take_exact(
        &mut says, &muted, &mut owner, &mut reply, &mut trace
    ));
    assert!(reply.is_none());
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Refused("the lamp is muted".into())))
    );
}

fn take_exact(
    says: &mut crate::say::Says,
    now_is: &crate::say::SoundNow,
    owner: &mut Controller,
    reply: &mut Option<Reply>,
    trace: &mut SessionState,
) -> bool {
    play_exact_line(
        says,
        now_is,
        monotonic_us(),
        owner,
        reply,
        PlayoutStart::default(),
        trace,
        None,
        |_| Ok(()),
    )
    .unwrap()
    .is_some()
}

/// #938: a skill's sound cut before its end, as by a person speaking over
/// it, is `dropped` with why, never `spoken`.
#[test]
fn a_skill_sound_cut_short_is_dropped() {
    let (mut says, answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let admission = InputAdmission::default();
    let now_is = sound_now(&mut owner, &reply, &admission, &says);
    assert!(take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
    let _played = play_sound(&mut owner, &mut reply, &mut pending, &mut trace, 1);
    cancel_reply(&mut owner, &mut reply, &mut trace, "user_interrupted").unwrap();
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("user_interrupted".into())))
    );
}

/// #938: with a reply open, or a candidate of someone's speech not yet a
/// turn, a skill's sound is refused at once and never played later.
#[test]
fn a_skill_sound_is_refused_while_a_reply_or_a_candidate_is_open() {
    let mut owner = resting_owner();
    let mut trace = SessionState::default();
    // A reply open: a say's written turn.
    let (mut says, answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut reply = None;
    let mut queue = VecDeque::new();
    commit_written_turn(
        crate::speak_now::Source::Answer,
        &mut owner,
        &mut reply,
        &mut queue,
        "Remind them to call the bank.",
        false,
        "skill_says",
        1,
        PlayoutStart::default(),
        &mut trace,
        |_| Ok(()),
    )
    .unwrap();
    let turn = reply.as_ref().unwrap().owner;
    let admission = InputAdmission::default();
    let now_is = sound_now(&mut owner, &reply, &admission, &says);
    assert!(!take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(reply.as_ref().unwrap().owner, turn, "the reply goes on");
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Refused(
            "the lamp is speaking".into()
        )))
    );
    assert!(says.take_sound(monotonic_us()).is_none(), "never later");
    // A candidate open: speech heard, not yet a turn.
    let mut owner = resting_owner();
    let (mut says, answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut admission = InputAdmission::default();
    // The authority issued at the very moment the speech is observed: one
    // issued a microsecond later is not yet current at `at`, and the
    // candidate is refused as unavailable (failed about 1 run in 5).
    let at = monotonic_us();
    let authority = owner.snapshot(MonoTime::from_micros(at)).unwrap();
    let update = admission
        .observe(
            Activity::Start(vec![ObservedAudio {
                sequence: 1,
                captured_at_us: at,
                samples: [7; pai_audio::CAPTURE_SAMPLES],
            }]),
            AdmissionContext {
                capture: CaptureLineage {
                    worker: new_boot().unwrap(),
                    epoch: 1,
                    dsp_epoch: 2,
                    privacy_generation: authority.microphone_generation(),
                },
                authority,
            },
            at,
        )
        .unwrap();
    assert!(matches!(update.step, AdmissionStep::Candidate(_)));
    assert!(!admission.owns_stream(), "a candidate, not a stream");
    let mut reply = None;
    let now_is = sound_now(&mut owner, &reply, &admission, &says);
    assert!(!take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(reply.is_none());
    assert_eq!(
        answered.try_recv(),
        Ok(Answer::Done(Outcome::Refused(
            "the lamp is listening".into()
        )))
    );
}

/// #3697: the shutdown's last words play right after a turn, within 30 s of
/// another sound and over the lamp's own speech, which they cut; another
/// skill's sound is refused in each case, and a muted lamp refuses both.
#[test]
fn the_shutdowns_last_words_play_where_another_sound_is_refused() {
    let busy = |owner: &mut Controller, reply: &Option<Reply>, says: &crate::say::Says| {
        let at_rest = sound_now(owner, reply, &InputAdmission::default(), says);
        [
            crate::say::SoundNow {
                since_turn_us: 0,
                ..at_rest
            },
            crate::say::SoundNow {
                since_sound_us: Some(0),
                ..at_rest
            },
        ]
    };
    let mut trace = SessionState::default();
    for case in 0..2 {
        let mut owner = resting_owner();
        let mut reply = None;
        let (mut chime, chime_answer) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
        let now_is = busy(&mut owner, &reply, &chime)[case];
        assert!(!take_sound(
            &mut chime, &now_is, &mut owner, &mut reply, &mut trace
        ));
        assert!(matches!(
            chime_answer.try_recv(),
            Ok(Answer::Done(Outcome::Refused(_)))
        ));
        let (mut last, last_answer) = crate::say::Says::sound_for_test("shutdown", vec![500; 480]);
        assert!(take_sound(
            &mut last, &now_is, &mut owner, &mut reply, &mut trace
        ));
        assert!(matches!(last_answer.try_recv(), Ok(Answer::Begun(_))));
    }
    // Over the lamp's own speech: another sound is refused, the last words
    // cut it and play.
    let mut owner = resting_owner();
    let mut reply = None;
    commit_written_turn(
        crate::speak_now::Source::Answer,
        &mut owner,
        &mut reply,
        &mut VecDeque::new(),
        "Remind them to call the bank.",
        false,
        "skill_says",
        1,
        PlayoutStart::default(),
        &mut trace,
        |_| Ok(()),
    )
    .unwrap();
    let speaking = reply.as_ref().unwrap().owner;
    let (mut chime, chime_answer) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let now_is = sound_now(&mut owner, &reply, &InputAdmission::default(), &chime);
    assert!(now_is.speaking);
    assert!(!take_sound(
        &mut chime, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        chime_answer.try_recv(),
        Ok(Answer::Done(Outcome::Refused(
            "the lamp is speaking".into()
        )))
    );
    let (mut last, last_answer) = crate::say::Says::sound_for_test("shutdown", vec![500; 480]);
    assert!(take_sound(
        &mut last, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert!(matches!(last_answer.try_recv(), Ok(Answer::Begun(_))));
    let current = reply.as_ref().unwrap();
    assert_ne!(current.owner, speaking, "the speech was cut");
    assert_eq!(current.notice.origin(), SpeechOrigin::SkillSound);
    // Muted: the last words are refused too.
    let mut owner = resting_owner();
    let mut reply = None;
    let (mut last, last_answer) = crate::say::Says::sound_for_test("shutdown", vec![500; 480]);
    let now_is = crate::say::SoundNow {
        muted: true,
        ..sound_now(&mut owner, &reply, &InputAdmission::default(), &last)
    };
    assert!(!take_sound(
        &mut last, &now_is, &mut owner, &mut reply, &mut trace
    ));
    assert_eq!(
        last_answer.try_recv(),
        Ok(Answer::Done(Outcome::Refused("the lamp is muted".into())))
    );
}

/// #1144: the ring asks for no frame while a skill's sound plays; the loop
/// tells it so (`tell_ring_of_turn`), and only the head tap's "hm?" is shown.
#[test]
fn the_ring_prepares_no_frame_for_a_skill_sound() {
    // Without telling the ring, a skill's sound turn gets a frame: the
    // control.
    let (mut says, _answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let now_is = sound_now(&mut owner, &reply, &InputAdmission::default(), &says);
    assert!(take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    let mut ring = crate::choreography::RingChoreographer::new(40).unwrap();
    assert!(
        ring.prepare(&mut owner, now()).unwrap().is_some(),
        "the control shows the frame the sound must not have"
    );
    // Told as the loop tells it: nothing, in that pass and after.
    let (mut says, _answered) = crate::say::Says::sound_for_test("chime", vec![500; 480]);
    let mut owner = resting_owner();
    let (mut reply, mut trace) = (None, SessionState::default());
    let now_is = sound_now(&mut owner, &reply, &InputAdmission::default(), &says);
    assert!(take_sound(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    let origin = reply.as_ref().unwrap().notice.origin();
    assert_eq!(origin, SpeechOrigin::SkillSound);
    let mut ring = crate::choreography::RingChoreographer::new(40).unwrap();
    tell_ring_of_turn(&mut ring, Some(origin), false, false);
    assert!(ring.prepare(&mut owner, now()).unwrap().is_none());
    assert!(ring.prepare(&mut owner, now()).unwrap().is_none());
}

/// The local leader's lamp-29e7 finding, 4 Nov: a computer's exact line
/// is shown speaking on the ring. The ring prepares its frames while the line plays,
/// with the line's own level, so the camera's mark is drawn on them and a
/// computer's camera stream goes on (pai-control ends it when the mark
/// hasn't been drawn for a second). A skill's chime stays unshown.
#[test]
fn an_exact_line_is_shown_speaking_with_its_own_level() {
    let (mut says, _answered) = crate::say::Says::exact_for_test("control", vec![4_000; 4_800]);
    let mut owner = resting_owner();
    let (mut reply, mut pending, mut trace) = (None, None, SessionState::default());
    let now_is = crate::say::SoundNow {
        conversing: false,
        ..sound_now(&mut owner, &reply, &InputAdmission::default(), &says)
    };
    assert!(take_exact(
        &mut says, &now_is, &mut owner, &mut reply, &mut trace
    ));
    let origin = reply.as_ref().unwrap().notice.origin();
    assert_eq!(origin, SpeechOrigin::ExactLine);
    // Shown on the ring alone: still unshown to the head, the room and the
    // voice's state, so `voice/state` doesn't say speaking and a computer's
    // lease isn't suspended by its own say (the local leader's P2).
    assert!(origin.unshown() && !origin.ring_unshown());
    assert!(SpeechOrigin::SkillSound.ring_unshown());
    // The voice's state, which pai-control reads as talking (and suspends
    // every lease for), the head and the room follow: resting, not speaking.
    let folder =
        std::env::temp_dir().join(format!("lamp-voice-exact-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let bus = pai_bus::Bus::new(&folder).unwrap();
    let mut out = crate::bus_out::BusOut::on(&bus).unwrap();
    tell_voice_of_turn(
        &mut out,
        owner.snapshot(now()).unwrap(),
        Some(origin),
        false,
        false,
        monotonic_us(),
    );
    let message = bus.latest(pai_msgs::VoiceState::TOPIC).unwrap().unwrap();
    assert_eq!(
        message.parse::<pai_msgs::VoiceState>().unwrap().state,
        pai_msgs::Voice::Resting
    );
    let _ = std::fs::remove_dir_all(&folder);
    // Told as the loop tells it: a frame, and another later in the line.
    let mut ring = crate::choreography::RingChoreographer::new(40).unwrap();
    tell_ring_of_turn(&mut ring, Some(origin), false, false);
    assert!(ring.prepare(&mut owner, now()).unwrap().is_some());
    // Played, the line's own level is what the speaking face follows.
    let _played = play_sound(&mut owner, &mut reply, &mut pending, &mut trace, 2);
    assert!(reply.as_ref().unwrap().voice_level > 0);
}

/// #8875: a line the detector opened, as the loop tells `voice/state` of
/// it with `PAI_SIMPLE_CALL`: resting while it has no call, listening from
/// the tick pai-name's rising comes, and never back to resting for that
/// line; the ring shows no frame while it is held. Off, listening at once.
#[test]
fn a_detector_line_is_said_on_voice_state_only_from_its_call() {
    let folder = std::env::temp_dir().join(format!("lamp-voice-quiet-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let bus = pai_bus::Bus::new(&folder).unwrap();
    let mut out = crate::bus_out::BusOut::on(&bus).unwrap();
    let mut owner = resting_owner();
    let turn = owner.admit(now(), AdmittedInput::NewTurn).unwrap().turn();
    let began = monotonic_us();
    let mut quiet = quiet_line::QuietLine::default();
    quiet.began(turn, began, false);
    let mut said = |quiet: &mut quiet_line::QuietLine,
                    simple: bool,
                    signs: quiet_line::Signs,
                    snapshot: Snapshot| {
        let held = quiet.holds(simple, Some(turn), signs, monotonic_us());
        tell_voice_of_turn(&mut out, snapshot, None, held, false, monotonic_us());
        bus.latest(pai_msgs::VoiceState::TOPIC)
            .unwrap()
            .unwrap()
            .parse::<pai_msgs::VoiceState>()
            .unwrap()
            .state
    };
    let listening = owner.snapshot(now()).unwrap();
    assert!(listening.input_active());
    let none = quiet_line::Signs::default();
    assert_eq!(
        said(&mut quiet, false, none, listening),
        pai_msgs::Voice::Listening
    );
    assert_eq!(
        said(&mut quiet, true, none, listening),
        pai_msgs::Voice::Resting
    );
    assert_eq!(
        said(&mut quiet, true, none, listening),
        pai_msgs::Voice::Resting
    );
    let named = quiet_line::Signs {
        name_began_us: Some(began + 300_000),
        ..none
    };
    assert_eq!(
        said(&mut quiet, true, named, listening),
        pai_msgs::Voice::Listening
    );
    assert_eq!(
        said(&mut quiet, true, none, listening),
        pai_msgs::Voice::Listening
    );
    let _ = std::fs::remove_dir_all(&folder);
    // The ring as the loop tells it: no frame for a held line, the
    // listening face once it is shown.
    let mut ring = crate::choreography::RingChoreographer::new(40).unwrap();
    tell_ring_of_turn(&mut ring, None, true, false);
    assert!(ring.prepare(&mut owner, now()).unwrap().is_none());
    tell_ring_of_turn(&mut ring, None, false, false);
    let frame = ring.prepare(&mut owner, now()).unwrap().unwrap();
    assert_eq!(frame.phase, crate::ring_wire::RingPhase::Listening);
    assert!(!frame.listening);
    // A call shown late (the first builder on #9042): the ring's face is
    // the listening one, as for the head tap's "hm?", by the same gate.
    let mut late = crate::choreography::RingChoreographer::new(40).unwrap();
    tell_ring_of_turn(&mut late, None, false, true);
    let frame = late.prepare(&mut owner, now()).unwrap().unwrap();
    assert!(frame.listening);
}

/// #8773 beside #8875: the talk a skill's say waits out
/// (`PAI_SKILL_SAY_WAITS`) reads the phase the loop tells `voice/state`,
/// the same pass (`voice_phase`). A line the detector opened, held by
/// `PAI_SIMPLE_CALL` until a call, is said resting there, so it opens no
/// talk though the microphone takes it in; its call shows it, and the talk
/// opens.
#[test]
fn a_held_line_opens_no_talk_until_its_call() {
    let mut owner = resting_owner();
    let turn = owner.admit(now(), AdmittedInput::NewTurn).unwrap().turn();
    let began = monotonic_us();
    let mut quiet = quiet_line::QuietLine::default();
    quiet.began(turn, began, false);
    let listening = owner.snapshot(now()).unwrap();
    assert!(persons_turn(listening, None));
    let mut talk = crate::say::Talk::default();
    let mut open = |quiet: &mut quiet_line::QuietLine, signs: quiet_line::Signs| {
        let held = quiet.holds(true, Some(turn), signs, monotonic_us());
        talk.voice(
            crate::bus_out::voice_of(voice_phase(listening, None, held, false)),
            persons_turn(listening, None),
            monotonic_us(),
        );
        talk.open()
    };
    let none = quiet_line::Signs::default();
    assert!(!open(&mut quiet, none));
    assert!(!open(&mut quiet, none));
    let named = quiet_line::Signs {
        name_began_us: Some(began + 300_000),
        ..none
    };
    assert!(open(&mut quiet, named));
    assert!(open(&mut quiet, none));
}

/// #2530 part 2, the first builder's 22:25: an add-on's quoted say is the
/// second route's alone. The Live provider refuses it with why, and every
/// other say is taken on either route as before.
#[test]
fn an_add_ons_quoted_say_is_taken_by_the_second_route_alone() {
    assert_eq!(
        quoted_refused(true, "provider"),
        Some("add-on says need the second route")
    );
    assert_eq!(quoted_refused(true, "second"), None);
    assert_eq!(quoted_refused(false, "provider"), None);
    assert_eq!(quoted_refused(false, "second"), None);
}

/// Sixth's P3 on #3835: a request begun while the walk is under way is
/// marked right after its Start, in the same queue and before any of its
/// sound, so the worker has the mark before the model can call
/// `go_to_sleep`, and answers it not now: never the line, then a sleep
/// refused. The sentence's `CountOnly` keeps its place first.
#[test]
fn a_request_begun_in_the_walk_is_marked_before_any_of_its_sound() {
    let kinds = |marks: Vec<ProviderInput>| -> Vec<String> {
        marks
            .iter()
            .map(|input| {
                serde_json::to_value(input).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    };
    assert!(after_start(7, 3, false, false).is_empty());
    assert_eq!(kinds(after_start(7, 3, false, true)), ["onboarding"]);
    assert_eq!(kinds(after_start(7, 3, true, false)), ["count_only"]);
    assert_eq!(
        kinds(after_start(7, 3, true, true)),
        ["count_only", "onboarding"]
    );
    let [
        ProviderInput::Onboarding {
            request,
            privacy_generation,
        },
    ] = after_start(7, 3, false, true)[..]
    else {
        panic!("one Onboarding");
    };
    assert_eq!((request, privacy_generation), (7, 3));
    // Off without the switch, and with no walk known.
    assert!(!sleep_not_now(false, None, None));
    assert!(!sleep_not_now(true, None, None));
}

/// #5931: the second route's worker, another process, is told the walk's
/// state with each turn while it is under way (a worker started since
/// learns it), once as it ends or a conversation begins, and never more
/// outside it.
#[test]
fn the_worker_is_told_the_walk_with_each_turn_while_it_is_under_way() {
    assert!(walk_to_tell(None, (1, false)));
    assert!(!walk_to_tell(Some((1, false)), (2, false)));
    assert!(walk_to_tell(None, (1, true)));
    assert!(!walk_to_tell(Some((1, true)), (1, true)));
    assert!(walk_to_tell(Some((1, true)), (2, true)));
    assert!(walk_to_tell(Some((2, true)), (2, false)));
    assert!(walk_to_tell(Some((2, true)), (3, false)));
    assert!(!walk_to_tell(Some((3, false)), (4, false)));
}

/// "Lamp, go to sleep" (#3748, the reviewer-lead's P2 on #3835): its sleep
/// is asked only once its line was heard whole, through the same turn's end
/// a say's `spoken` takes.
#[test]
fn a_sleep_asked_aloud_is_asked_once_its_line_is_heard_whole() {
    let mut test = Test::new();
    let turn = test.reply.as_ref().unwrap().owner.turn();
    let mut sleep = SleepOwed::default();
    sleep.asked(turn, monotonic_us());
    let first = test.generation(17);
    test.accept(&first, 240);
    assert_eq!(
        sleep.due(test.reply.as_ref(), monotonic_us()),
        None,
        "playing"
    );
    test.provider_complete();
    test.retire(&first);
    let current = test.reply.as_mut().unwrap();
    assert!(current.settled(&test.pending));
    test.owner.complete_turn(now(), current.owner).unwrap();
    test.snapshot = test.owner.snapshot(now()).unwrap();
    sleep.turn_ended(current, &test.pending, test.snapshot);
    test.reply = None;
    assert_eq!(sleep.due(None, monotonic_us()), Some(turn));
    assert_eq!(sleep.due(None, monotonic_us()), None, "once");
}

/// lamp-52e6, 28 Oct (#4035): an onboarding invitation played to its end
/// through a yield that resumed, with a playback gap and nobody's turn
/// taken over it, is `Gapped`: not heard whole, and not cut either.
#[test]
fn an_invitation_played_through_with_a_gap_is_gapped_not_cut() {
    use crate::onboarding::Delivery;
    for gaps in [0, 1] {
        let mut test = Test::new();
        let first = test.generation(17);
        test.accept(&first, 240);
        test.provider_complete();
        test.retire(&first);
        let current = test.reply.as_mut().unwrap();
        current.playback_gaps = gaps;
        assert!(current.settled(&test.pending));
        test.owner.complete_turn(now(), current.owner).unwrap();
        test.snapshot = test.owner.snapshot(now()).unwrap();
        let delivery = current.invitation_delivery(&test.pending, test.snapshot, true);
        let expected = if gaps == 0 {
            Delivery::Whole
        } else {
            Delivery::Gapped
        };
        assert_eq!(delivery, expected, "{gaps} gap(s)");
        assert_eq!(
            current.heard_whole(&test.pending, test.snapshot),
            gaps == 0,
            "a gap is still no whole line for every other reader"
        );
    }
}

/// The person cuts in ("wait, no") while the lamp says its line: the turn
/// is cancelled, and no sleep is ever asked.
#[test]
fn a_sleep_asked_aloud_is_dropped_when_the_person_cuts_in() {
    let mut test = Test::new();
    let turn = test.reply.as_ref().unwrap().owner.turn();
    let mut sleep = SleepOwed::default();
    sleep.asked(turn, monotonic_us());
    let first = test.generation(17);
    test.accept(&first, 120);
    cancel_reply(
        &mut test.owner,
        &mut test.reply,
        &mut test.trace,
        "user_interrupted",
    )
    .unwrap();
    assert_eq!(sleep.due(test.reply.as_ref(), monotonic_us()), None);
    // Nor later, past its cap.
    let later = monotonic_us() + crate::sleep_asked::LINE_PLAYED_WITHIN_US + 1;
    assert_eq!(sleep.due(None, later), None);
}

/// A turn that ends with nothing played closes no microphone.
#[test]
fn a_sleep_asked_aloud_is_dropped_when_its_turn_has_no_audio() {
    let mut test = Test::new();
    let turn = test.reply.as_ref().unwrap().owner.turn();
    let mut sleep = SleepOwed::default();
    sleep.asked(turn, monotonic_us());
    test.provider_complete();
    let current = test.reply.as_mut().unwrap();
    assert!(current.settled(&test.pending));
    test.owner.complete_turn(now(), current.owner).unwrap();
    test.snapshot = test.owner.snapshot(now()).unwrap();
    sleep.turn_ended(current, &test.pending, test.snapshot);
    test.reply = None;
    assert_eq!(sleep.due(None, monotonic_us()), None);
}

/// Its cap passed with the line still sounding: asked; passed with nothing
/// sounded yet: dropped.
#[test]
fn at_its_cap_a_sleep_is_asked_only_if_its_line_has_sounded() {
    let mut test = Test::new();
    let turn = test.reply.as_ref().unwrap().owner.turn();
    let at = monotonic_us();
    let cap = at + crate::sleep_asked::LINE_PLAYED_WITHIN_US;
    let mut sleep = SleepOwed::default();
    sleep.asked(turn, at);
    assert_eq!(sleep.due(test.reply.as_ref(), cap), None, "nothing sounded");
    sleep.asked(turn, at);
    let first = test.generation(17);
    test.accept(&first, 240);
    assert_eq!(
        sleep.due(test.reply.as_ref(), cap - 1),
        None,
        "before the cap"
    );
    assert_eq!(sleep.due(test.reply.as_ref(), cap), Some(turn));
}

/// The speaker's ownership ledger, given each authority the coordinator
/// published in order, as the speaker worker installs and checks it: what
/// it then reports, a discard or a retired cancelled tail, handled as the
/// loop handles it.
struct LedgerSpeaker {
    guard: pai_turn_owner::BoundaryGuard,
    ledger: pai_audio::ownership::PlaybackOwnership,
}

impl LedgerSpeaker {
    fn new(owner: &mut Controller) -> Self {
        let boot = owner.snapshot(now()).unwrap().boot();
        // One reading for the snapshot and its install: the install's own
        // `now()`, read first, could be a microsecond before the snapshot's,
        // and the guard refuses a snapshot issued after the install's time
        // (`FutureState`, 2 of 11 runs on a Mac, and #4607's ARM64;
        // Seventh's 19:01 on #3997).
        let at = now();
        let mut guard = pai_turn_owner::BoundaryGuard::new(boot, at);
        guard.install(at, owner.snapshot(at).unwrap()).unwrap();
        Self {
            guard,
            ledger: pai_audio::ownership::PlaybackOwnership::new(),
        }
    }

    /// `frames` of `permit`'s speech accepted by the device.
    fn accept(&mut self, permit: OutputPermit, frames: usize) {
        let token = self.guard.zero_authority(now()).unwrap();
        self.ledger.push_clock(permit, token, frames).unwrap();
    }

    fn install(
        &mut self,
        snapshots: &[Snapshot],
        owner: &mut Controller,
        reply: &mut Option<Reply>,
        trace: &mut SessionState,
    ) -> Result<()> {
        for snapshot in snapshots {
            self.guard.install(now(), *snapshot).unwrap();
            if let Err(failure) = self.ledger.check_clock_owned(now(), &mut self.guard) {
                self.ledger.clear().unwrap();
                handle_playback_discard(
                    owner,
                    reply,
                    trace,
                    WorkerEvent::PlaybackDiscarded {
                        owner: failure.owner,
                        reason: failure.reason.into(),
                        queued_frames: 456,
                        other_owners: failure.other_owners,
                        observed_at_us: monotonic_us(),
                    },
                )?;
            }
        }
        // The device plays out what it holds.
        self.ledger.retire_to(0);
        if let Some(tail) = self.ledger.take_retired_tail() {
            let at = monotonic_us();
            handle_cancelled_tail_retirement(
                reply,
                trace,
                WorkerEvent::CancelledTailRetired {
                    owner: tail.owner,
                    superseded_by: tail.superseded_by,
                    first_sample: tail.first_sample,
                    end_sample: tail.end_sample,
                    queued_frames: tail.queued_frames,
                    speech_frames: tail.speech_frames,
                    started_at_us: tail.started_at_us,
                    observed_at_us: at,
                },
                at,
            )?;
        }
        Ok(())
    }
}

/// lamp-52e6, 30 Oct (#3748 part 3): "Lamp, go to sleep" while the model's
/// turn still had audio queued at the speaker. Its turn is cut for the
/// cached sleep line, which plays as a turn of its own; then the person
/// speaks over the line. The cut's audio was kept as a cancelled tail
/// superseded by the line's turn, which only a person's interruption may
/// have, and the voice ended. The cut now revokes the speaker first, its
/// audio an expected discard, and the person's line over the sleep line
/// supersedes it as any interruption does.
#[test]
fn a_sleep_asked_aloud_over_queued_audio_cuts_it_and_the_person_may_speak_over_its_line() {
    let (mut owner, current, permit) = active_reply();
    let mut trace = SessionState::default();
    let asked = current.owner;
    trace
        .receipts
        .admitted(
            asked,
            owner.snapshot(now()).unwrap().issued_at().as_micros(),
        )
        .unwrap();
    let mut reply = Some(current);
    let mut speaker = LedgerSpeaker::new(&mut owner);
    speaker.accept(permit, 456);
    let mut published = Vec::new();
    let (mut admission, mut detector) = (InputAdmission::default(), TurnDetector::default());
    cut_for_last_words(
        &mut owner,
        &mut reply,
        &mut VecDeque::new(),
        &mut None,
        &mut admission,
        &mut detector,
        &mut trace,
        |state| {
            published.push(state);
            Ok(())
        },
    )
    .unwrap();
    let (_, line) = crate::coordinator::speaker_tone::commit_sound_turn(
        &mut owner,
        &mut reply,
        NoticeDelivery::sound(SpeechOrigin::SleepBreath, vec![1_234; 480]),
        "asked_sleep_line",
        "test",
        0,
        PlayoutStart::default(),
        &mut trace,
        |state| {
            published.push(state);
            Ok(())
        },
    )
    .unwrap();
    speaker
        .install(&published, &mut owner, &mut reply, &mut trace)
        .expect("the cut's queued audio is retired without ending the voice");
    assert!(
        trace.iter().any(|row| row["kind"] == "playback_discarded"
            && row["owner"] == json!(asked)
            && row["expected_cancellation"] == true),
        "the cut's audio is an expected discard"
    );
    // The line sounding, the person speaks over it: a newer line.
    let line_permit = owner
        .issue_output(now(), reply.as_ref().unwrap().plan, 100_000)
        .unwrap();
    speaker.accept(line_permit, 456);
    cancel_reply(&mut owner, &mut reply, &mut trace, "user_interrupted").unwrap();
    let newer = owner.admit(now(), AdmittedInput::NewTurn).unwrap();
    let snapshot = owner.snapshot(now()).unwrap();
    trace
        .receipts
        .admitted(newer, snapshot.issued_at().as_micros())
        .unwrap();
    speaker
        .install(&[snapshot], &mut owner, &mut reply, &mut trace)
        .expect("the line's tail is superseded by the person's turn");
    assert!(
        trace
            .iter()
            .any(|row| row["kind"] == "cancelled_tail_retired"
                && row["owner"] == json!(line)
                && row["superseded_by"] == json!(newer))
    );
}

/// `PAI_REMINDER_WAITS_FOR_POLICY` (the first builder, 1 Dec 2026): while
/// the Policy holds a due reminder (someone talking), it waits for its
/// skill's say past the voice's 10 s.
/// - Let go at a pause, the hold's start stands for a moment (Seventh on
///   #9186: `Holds::held_since` keeps it through `GRANT_GRACE_US`), and the
///   skill's ask, sent since, is taken.
/// - With no ask by the end of the grace, the voice says it.
/// - An ask read before the hold began, another reminder's, is never taken.
/// - Talk that never pauses has it said by the voice at the 120 s cap.
/// - With no live Policy, the voice's own 10 s, as before.
/// - News never waits on the hold, and other says wait behind a held
///   reminder only its own 10 s.
#[test]
fn a_reminder_the_policy_holds_waits_for_its_say_at_most_two_minutes() {
    use crate::reminder_waits::POLICY_WAITS_AT_MOST_US;
    use crate::say::{SKILL_WAITS_US, Says, Source};
    let wait = |says: &mut Says, at: u64, policy: Option<u64>, held: &mut Option<(String, u64)>| {
        for_skill_held(
            Some(says),
            Source::Schedule,
            true,
            "s/1/1",
            None,
            held,
            (at, policy),
        )
    };
    let mut idle = Says::idle_for_test();
    let hold = Some(1_000);
    // Held while someone talks: no fallback at 10 s, nor at a minute.
    let mut held = None;
    assert!(wait(&mut idle, 1_000, hold, &mut held).is_none());
    assert!(wait(&mut idle, 1_000 + SKILL_WAITS_US, hold, &mut held).is_none());
    assert!(wait(&mut idle, 60_000_000, hold, &mut held).is_none());
    // Let go at 61 s: in the grace the hold's start stands, and the skill's
    // ask, read since (at 140 s here), is taken.
    let (mut says, answered) = Says::asking_for_test(Source::Schedule, "reminders", 200_000_000);
    let ticket = wait(&mut says, 61_000_000, hold, &mut held)
        .flatten()
        .expect("the skill's say, taken");
    ticket.answer(Outcome::Spoken);
    assert_eq!(answered.try_recv(), Ok(Answer::Done(Outcome::Spoken)));
    assert_eq!(held, None);
    // Let go, and no ask by the end of the grace: the voice says it.
    let mut held = None;
    assert!(wait(&mut idle, 1_000, hold, &mut held).is_none());
    assert!(matches!(
        wait(&mut idle, 66_000_001, None, &mut held),
        Some(None)
    ));
    // An ask read at 0, before the hold began at 0.5 s: another reminder's,
    // never taken for this one.
    let mut held = None;
    let (mut older, _) = Says::asking_for_test(Source::Schedule, "reminders", 60_000_000);
    assert!(
        wait(&mut older, 1_000_000, Some(500_000), &mut held).is_none(),
        "an ask from before the hold"
    );
    // Talk that never pauses: said by the voice at the cap.
    let mut held = None;
    assert!(wait(&mut idle, 1_000, hold, &mut held).is_none());
    assert!(
        wait(&mut idle, POLICY_WAITS_AT_MOST_US, hold, &mut held).is_none(),
        "just under the cap"
    );
    assert!(matches!(
        wait(&mut idle, 1_000 + POLICY_WAITS_AT_MOST_US, hold, &mut held),
        Some(None)
    ));
    assert_eq!(held, None);
    // No live Policy: the voice's own 10 s, as before.
    assert!(wait(&mut idle, 1_000, None, &mut held).is_none());
    assert!(matches!(
        wait(&mut idle, 1_000 + SKILL_WAITS_US, None, &mut held),
        Some(None)
    ));
    // News never waits on the Policy's hold.
    let mut held = None;
    let mut news = |at: u64, held: &mut Option<(String, u64)>| {
        for_skill_held(
            Some(&mut idle),
            Source::Tasks,
            true,
            "t/1",
            None,
            held,
            (at, hold),
        )
    };
    assert!(news(1_000, &mut held).is_none());
    assert!(matches!(
        news(1_000 + SKILL_WAITS_US, &mut held),
        Some(None)
    ));
    // Other says wait behind a held reminder only its own 10 s.
    let held = Some(("s/1/1".to_owned(), 1_000));
    assert!(!held_past_its_wait(&held, hold, SKILL_WAITS_US));
    assert!(held_past_its_wait(&held, hold, 1_000 + SKILL_WAITS_US));
    assert!(!held_past_its_wait(&held, None, 1_000 + SKILL_WAITS_US));
    assert!(!held_past_its_wait(&None, hold, 1_000 + SKILL_WAITS_US));
}

/// #10162: a task's news committed as a written turn
/// ([`crate::task_news::BASIS`]) keeps its news marker. A
/// turn on any other basis, a skill's say here, is queued unmarked.
#[test]
fn only_a_tasks_news_turn_is_queued_marked_as_news() {
    use crate::speak_now::Source;
    for (source, basis, marked) in [
        (Source::News, crate::task_news::BASIS, true),
        (Source::Answer, "skill_says", false),
    ] {
        let mut owner = resting_owner();
        let mut trace = SessionState::default();
        let mut reply = None;
        let mut queue = VecDeque::new();
        commit_written_turn(
            source,
            &mut owner,
            &mut reply,
            &mut queue,
            "(Nobody has spoken. News from work you handed over.)",
            false,
            basis,
            1,
            PlayoutStart::default(),
            &mut trace,
            |_| Ok(()),
        )
        .unwrap();
        assert!(
            matches!(
                queue.front(),
                Some(ProviderInput::Written { news, .. }) if *news == marked
            ),
            "{basis}: {queue:?}"
        );
    }
}

#[test]
fn speak_now_rechecks_photo_and_onboarding_when_night_begins_before_playback() {
    use crate::speak_now::{Arbiter, Source};
    use pai_msgs::OnboardingStep;
    let arbiter = Arbiter::default();
    for origin in [
        PHOTO_PROMPT,
        invitation_origin(OnboardingStep::Privacy),
        invitation_origin(OnboardingStep::HowYouSound),
        invitation_origin(OnboardingStep::GivingWay),
        invitation_origin(OnboardingStep::Unknown),
    ] {
        let mut test = Test::writing_origin("onboarding", "Invitation", origin);
        let reply = test.reply.as_mut().unwrap();
        if origin == PHOTO_PROMPT {
            reply.say = None;
        } else {
            assert!(!reply.say.as_ref().unwrap().unasked());
        }
        assert!(reply.awaiting_start());
        assert!(reply.may_begin(&arbiter, test.snapshot).is_ok());
        TEST_QUIET_HOURS.with(|hours| hours.set(true));
        let night = reply.may_begin(&arbiter, test.snapshot);
        TEST_QUIET_HOURS.with(|hours| hours.set(false));
        assert_eq!(night, Err("quiet_hours"), "{origin:?}");
    }
    for source in [Source::Answer, Source::Reminder] {
        let test = Test::writing_origin("reminders", "Requested", (source, "skill_says"));
        TEST_QUIET_HOURS.with(|hours| hours.set(true));
        let night = test
            .reply
            .as_ref()
            .unwrap()
            .may_begin(&arbiter, test.snapshot);
        TEST_QUIET_HOURS.with(|hours| hours.set(false));
        assert_eq!(night, Ok(()));
    }
}

/// Use the shipped trigger and words. The skill waits before submitting its
/// say, but a person can still start talking while the audio is being made.
fn skill_yields_before_first_packet(skill: &str, manifest: &str, wait: &str, cooldown: &str) {
    use crate::say::{NORMAL_PRIORITY, Says};
    use crate::speak_now::{Arbiter, Source};

    let file: toml::Table = toml::from_str(manifest).unwrap();
    let trigger = &file["trigger"][0];
    assert_eq!(trigger["wait"].as_str(), Some(wait));
    assert_eq!(trigger["cooldown"].as_str(), Some(cooldown));
    let say = file["do"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|action| action.get("say"))
        .unwrap();
    let note = say.as_str().or_else(|| say["note"].as_str()).unwrap();
    let (mut says, answered) = Says::note_for_test(skill, note, NORMAL_PRIORITY);
    let (written, _, ticket, _) = says.take(0).unwrap();
    assert_eq!(ticket.skill(), skill);
    assert!(ticket.unasked());
    let mut test =
        Test::writing_ticket(&written, (Source::Answer, "skill_says"), (ticket, answered));
    test.queue_generation(17);
    let mut arbiter = Arbiter::default();
    let current = test.reply.as_ref().unwrap();
    assert!(current.awaiting_start() && current.has_speaker_chunk());
    assert_eq!(current.may_begin(&arbiter, test.snapshot), Ok(()));
    arbiter.observe(0, true, Some(current.owner.turn()));
    assert!(
        arbiter
            .cancel_denied(
                &mut test.owner,
                &mut test.reply,
                &mut test.trace,
                test.snapshot,
                test.pending.is_some()
            )
            .unwrap()
    );
    assert_eq!(
        test.answered.try_recv(),
        Ok(Answer::Done(Outcome::Dropped("person_speaking".into())))
    );
    assert!(test.reply.is_none());
    assert!(test.peer.data.receive::<SpeakerChunk>().unwrap().is_none());
}

#[test]
fn speak_now_welcome_back_yields_to_a_person() {
    skill_yields_before_first_packet(
        "welcome-back",
        include_str!("../../../../../../skills/welcome-back/skill.toml"),
        "60s",
        "20m",
    );
}

#[test]
fn speak_now_sit_back_yields_to_a_person() {
    skill_yields_before_first_packet(
        "sit-back",
        include_str!("../../../../../../skills/sit-back/skill.toml"),
        "10m",
        "30m",
    );
}

#[test]
fn speak_now_due_audio_survives_speech_and_starts_once_after_a_full_pause() {
    use crate::speak_now::{Arbiter, Source};
    use crate::task_news::PAUSE_US;
    for source in [Source::Reminder, Source::News] {
        let mut test = Test::writing_origin("reminders", "Requested", (source, "skill_says"));
        test.queue_generation(17);
        let mut arbiter = Arbiter::default();
        let turn = test.reply.as_ref().unwrap().owner.turn();
        arbiter.observe(0, true, Some(turn));
        assert!(arbiter.hold(test.reply.as_ref(), false, PAUSE_US));
        arbiter.observe(PAUSE_US, true, Some(turn));
        arbiter.observe(PAUSE_US + 1, false, None);
        assert!(arbiter.hold(test.reply.as_ref(), false, 2 * PAUSE_US - 1));
        assert!(!arbiter.hold(test.reply.as_ref(), false, 2 * PAUSE_US));
        assert!(test.peer.data.receive::<SpeakerChunk>().unwrap().is_none());
        assert_eq!(
            test.reply
                .as_ref()
                .unwrap()
                .may_begin(&arbiter, test.snapshot),
            Ok(())
        );
        dispatch_speaker_chunk(
            &mut test.owner,
            &mut test.reply,
            &mut test.speaker.channels.data,
            &mut test.pending,
            &mut test.sequence,
            &mut test.snapshot,
            &mut test.mask,
        )
        .unwrap();
        assert!(test.peer.data.receive::<SpeakerChunk>().unwrap().is_some());
        assert!(test.peer.data.receive::<SpeakerChunk>().unwrap().is_none());
    }
}

#[test]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py"]
fn skill_quiet() {
    use pai_msgs::Voice;
    for (conversation, limit) in [(false, 15_000_000), (true, 60_000_000)] {
        let clock =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(24), 2_000_000).unwrap();
        clock.set_pump(|_| Ok(())).unwrap();
        let (mut says, answered) = crate::say::Says::quiet_exact_for_test(
            "dusty-air",
            vec![400; 480],
            crate::say::NORMAL_PRIORITY,
        );
        let mut talk = crate::say::Talk::default();
        let start = monotonic_us();
        talk.voice(Voice::Listening, conversation, start);
        for (speaking, elapsed) in [
            (true, 0),
            (false, 0),
            (false, 14_999_999),
            (false, limit - 1),
            (false, limit),
        ] {
            crate::scenario_clock::elapse_in_pass(Duration::from_micros(
                start + elapsed - monotonic_us(),
            ))
            .unwrap();
            let at = monotonic_us();
            if !speaking {
                talk.voice(Voice::Resting, false, at);
            }
            says.hold_for_talk(talk.holds(at), at);
            let mut owner = resting_owner();
            let (mut reply, mut trace) = (None, SessionState::default());
            let rest = sound_now(&mut owner, &reply, &InputAdmission::default(), &says);
            let now = crate::say::SoundNow {
                listening: speaking || !reminder_quiet(at, start, start, Some(at)),
                conversing: talk.open(),
                since_turn_us: if speaking { limit } else { elapsed },
                ..rest
            };
            let began = take_exact(&mut says, &now, &mut owner, &mut reply, &mut trace);
            assert_eq!(
                began,
                elapsed == limit,
                "conversation={conversation} speaking={speaking} quiet_us={elapsed}"
            );
            if elapsed < limit {
                assert!(reply.is_none());
                assert!(answered.try_recv().is_err());
            } else {
                assert!(matches!(answered.try_recv(), Ok(Answer::Begun(_))));
            }
        }
    }
}
