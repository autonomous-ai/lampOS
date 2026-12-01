//! First-round requests, personal lookups and output while Finalize is held.
use super::person_scope_seen::{clean, known_file};
use super::*;
use crate::memory_scope::FaceCache;
use crate::speaking_faces::SpeakingFaces;

const EARLY: &str = "What time is it";
const FINAL: &str = "What time is it?";
const OTHER: &str = "What time is sunset?";
const REPLY: &str = "It is noon.";
const PERSONAL_HIT: &str = "Synthetic personal memory from the desk fixture.";

type Lookups = Arc<Mutex<Vec<(String, Option<String>)>>>;
type LookupGate = (Arc<tokio::sync::Notify>, tokio::sync::oneshot::Receiver<()>);

struct Desk {
    engine: Engine,
    script: Arc<Script>,
    eyes: Arc<SpeakingFaces>,
    known: std::path::PathBuf,
    finish: Arc<FinishGate>,
    chat: Arc<tokio::sync::Notify>,
    lookups: Lookups,
    lookup_gate: Arc<Mutex<Option<LookupGate>>>,
    request: u64,
    seq: u64,
    camera_lag_us: u64,
    audio_lag_us: u64,
    audio_known: bool,
}

impl Drop for Desk {
    fn drop(&mut self) {
        clean(&self.known);
    }
}

impl Desk {
    fn new(request: u64, final_words: &str, called: bool, enabled: bool) -> Self {
        Self::with_delay(request, final_words, called, enabled, None)
    }

    fn with_delay(
        request: u64,
        final_words: &str,
        called: bool,
        enabled: bool,
        first_event_after: Option<Duration>,
    ) -> Self {
        let eyes = Arc::new(SpeakingFaces::default());
        let known = known_file(&format!("prepared-{request}"), &eyes);
        let cache = Arc::new(FaceCache::default());
        let finish = Arc::new(FinishGate::default());
        let chat = Arc::new(tokio::sync::Notify::new());
        let lookups = Arc::new(Mutex::new(Vec::new()));
        let observed = lookups.clone();
        let lookup_gate: Arc<Mutex<Option<LookupGate>>> = Arc::default();
        let gate = lookup_gate.clone();
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(final_words.to_owned())].into()),
            early: Mutex::new([vec![net::Early::Words(EARLY.to_owned())]].into()),
            chats: Mutex::new(
                (0..2)
                    .map(|_| vec![text(REPLY), Ok(ChatEvent::Done)])
                    .collect(),
            ),
            chat_began: Some(chat.clone()),
            first_event_after,
            finish_gate: Some(finish.clone()),
            ..Default::default()
        });
        let (engine, _, _) = scripted(script.clone());
        let engine = engine
            .with_memory_scope(
                lamp_turn_owner::BootId::new([43; 16]).unwrap(),
                cache.clone(),
                Arc::new(|_, _, _, _, _| panic!("no tool should run")),
                Some(Arc::new(|lease| {
                    Told::from(format!(
                        "scope {:?}",
                        lease.scope().and_then(|s| s.person())
                    ))
                })),
            )
            .remembering(Arc::new(move |_, words, lease| {
                let person = lease
                    .and_then(|s| s.scope())
                    .and_then(|s| s.person())
                    .map(str::to_owned);
                let hit = person.as_ref().map(|_| PERSONAL_HIT.to_owned());
                observed.lock().unwrap().push((words.to_string(), person));
                if words == EARLY
                    && let Some((entered, release)) = gate.lock().unwrap().take()
                {
                    entered.notify_one();
                    let _ = release.blocking_recv();
                }
                hit
            }))
            .seeing_who_speaks(eyes.clone(), known.clone())
            .scoping_by_sight(true)
            .taking_simple_calls()
            .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)))
            .judging_kept_lines(Arc::new(move |_, _, _| called))
            .preparing(!enabled)
            .announcing(false);
        let mut engine = if enabled {
            engine.preparing_seen(Arc::new(move |_, _| called))
        } else {
            engine
        };
        engine.memory_camera(true, 1);
        engine.privacy((true, 1, true, 1));
        cache.replace(
            cache.begin_refresh(),
            crate::known_faces::FaceObservation::read(&known),
        );
        Self {
            engine,
            script,
            eyes,
            known,
            finish,
            chat,
            lookups,
            lookup_gate,
            request,
            seq: 0,
            camera_lag_us: 0,
            audio_lag_us: 0,
            audio_known: true,
        }
    }

    fn frame(&mut self, ids: &[(&str, bool)]) {
        self.frame_at(ids, monotonic_us().checked_sub(self.camera_lag_us));
    }

    fn frame_at(&mut self, ids: &[(&str, bool)], captured: Option<u64>) {
        self.seq += 1;
        let faces = lamp_msgs::Faces {
            faces: ids
                .iter()
                .map(|&(id, yes)| lamp_msgs::Face {
                    id: id.into(),
                    xmin: 0.1,
                    ymin: 0.1,
                    xmax: 0.5,
                    ymax: 0.5,
                    confidence: 1.0,
                    yaw: None,
                    pitch: None,
                    looking: None,
                    facing: Some(true),
                    follows: None,
                    speaking: Some(lamp_msgs::Speaking {
                        state: if yes {
                            lamp_msgs::SpeakingState::Yes
                        } else {
                            lamp_msgs::SpeakingState::No
                        },
                        score: 1.0,
                        from: None,
                    }),
                })
                .collect(),
        };
        self.eyes.look_captured(
            Instant::now(),
            Some((("eyes", self.seq), &faces)),
            false,
            captured,
        );
    }

    async fn end(&mut self, ids: &[(&str, bool)]) -> tokio::time::Instant {
        self.frame(ids);
        self.engine.submit(start(self.request));
        for seq in 1..=6 {
            tokio::time::sleep(Duration::from_millis(10)).await;
            self.frame(ids);
            let capture_end = monotonic_us() - self.audio_lag_us;
            self.engine.submit(ProviderInput::Audio {
                capture_span_us: self.audio_known.then_some(lamp_audio::capture::SampleSpan {
                    epoch: 1,
                    sequence: seq,
                    from_us: capture_end - 10_000,
                    to_us: capture_end,
                }),
                request: self.request,
                privacy_generation: 1,
                sequence: seq,
                read_completed_at_us: monotonic_us(),
                samples: vec![0; lamp_audio::CAPTURE_SAMPLES],
            });
        }
        assert!(
            self.lookups.lock().unwrap().is_empty(),
            "personal memory before End"
        );
        assert!(
            self.script.asked.lock().unwrap().is_empty(),
            "chat before End"
        );
        let ended = tokio::time::Instant::now();
        self.engine.submit(end(self.request));
        tokio::time::timeout(Duration::from_secs(2), self.finish.entered.notified())
            .await
            .unwrap();
        ended
    }

    fn stall_lookup(&self) -> (Arc<tokio::sync::Notify>, tokio::sync::oneshot::Sender<()>) {
        let (resume, held) = tokio::sync::oneshot::channel();
        let entered = Arc::new(tokio::sync::Notify::new());
        *self.lookup_gate.lock().unwrap() = Some((entered.clone(), held));
        (entered, resume)
    }

    async fn no_early_request(&self) {
        assert!(
            tokio::time::timeout(Duration::from_millis(50), self.chat.notified())
                .await
                .is_err()
        );
        assert!(self.script.asked.lock().unwrap().is_empty());
        assert!(self.script.spoken.lock().unwrap().is_empty());
    }

    async fn done(&mut self) {
        self.finish.resume.notify_one();
        let labels = turn(&mut self.engine).await;
        assert_eq!(
            labels
                .iter()
                .filter(|l| l.as_str() == "said:It is noon.")
                .count(),
            1,
            "{labels:?}"
        );
        assert!(labels.iter().any(|l| l.starts_with("audio:")), "{labels:?}");
    }
}

#[tokio::test]
async fn prepared_speaker_sends_only_after_end_and_reuses_one_personal_round() {
    let mut desk = Desk::new(9_179_001, FINAL, true, true);
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_millis(500), desk.chat.notified())
        .await
        .expect("the verified owner gets a personal chat while Finalize is pending");
    let owner = Some(crate::remember::person_id("A"));
    assert_eq!(
        *desk.lookups.lock().unwrap(),
        [(EARLY.into(), owner.clone())]
    );
    assert_eq!(
        desk.script.asked.lock().unwrap()[0][0],
        Message::system(format!("scope {owner:?}"))
    );
    assert!(
        desk.script.spoken.lock().unwrap().is_empty(),
        "no speech synthesis before Finalize"
    );
    desk.done().await;
    let asked = desk.script.asked.lock().unwrap();
    assert!(asked[0].contains(&Message::system(PERSONAL_HIT)));
    assert!(asked[0].contains(&Message::system(worker::SIMPLE_NOTE)));
    if crate::keep_quietly::on() {
        assert!(
            asked[0].contains(&Message::system(crate::keep_quietly::quiet_note(
                crate::remember::doubted::unsure_not_kept_on(),
            )))
        );
    }
    assert_eq!(asked.len(), 1);
    assert_eq!(desk.lookups.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn prepared_speaker_and_called_question_share_one_slot_and_cancel_on_resume() {
    for (index, busy, resumed) in [(0, false, false), (1, true, false), (2, false, true)] {
        let mut desk = Desk::new(9_204_100 + index, FINAL, true, true);
        Arc::get_mut(&mut desk.engine.shared)
            .unwrap()
            .called_question = true;
        let slot = desk.engine.shared.preparation_slot.clone();
        let _other = busy.then(|| slot.clone().try_acquire_owned().unwrap());
        if resumed {
            desk.script.early.lock().unwrap()[0].push(net::Early::Resumed);
        }
        desk.end(&[("f1", true)]).await;
        desk.frame(&[("f1", true)]);
        if busy || resumed {
            desk.no_early_request().await;
            assert!(desk.lookups.lock().unwrap().is_empty());
        } else {
            tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
                .await
                .unwrap();
            assert!(slot.clone().try_acquire_owned().is_err());
        }
        assert!(desk.script.spoken.lock().unwrap().is_empty());
        desk.done().await;
        assert_eq!(desk.script.asked.lock().unwrap().len(), 1);
        assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
    }
}

#[tokio::test]
async fn prepared_speaker_resume_cancels_a_pending_lookup_or_an_already_buffered_answer() {
    for (index, during_lookup) in [(0, true), (1, false)] {
        let mut desk = Desk::new(9_204_110 + index, OTHER, true, true);
        let slot = desk.engine.shared.preparation_slot.clone();
        let (events, early) = mpsc::unbounded_channel();
        *desk.script.live_early.lock().unwrap() = Some(early);
        events.send(net::Early::Words(EARLY.into())).unwrap();
        let stalled = during_lookup.then(|| desk.stall_lookup());
        if !during_lookup {
            desk.script.chats.lock().unwrap()[0] =
                vec![text("Discard this answer."), Ok(ChatEvent::Done)];
        }
        desk.end(&[("f1", true)]).await;
        desk.frame(&[("f1", true)]);
        let began = stalled.as_ref().map_or(&desk.chat, |(entered, _)| entered);
        tokio::time::timeout(Duration::from_secs(1), began.notified())
            .await
            .unwrap();
        assert!(slot.clone().try_acquire_owned().is_err());
        events.send(net::Early::Resumed).unwrap();
        let released = tokio::time::timeout(Duration::from_secs(1), slot.acquire())
            .await
            .unwrap()
            .unwrap();
        drop(released);
        if let Some((_, release)) = stalled {
            release.send(()).unwrap();
        }
        assert!(desk.script.spoken.lock().unwrap().is_empty());
        desk.done().await;
        let asked = desk.script.asked.lock().unwrap();
        assert_eq!(asked.len(), if during_lookup { 1 } else { 2 });
        assert_eq!(asked.last().unwrap().last(), Some(&Message::user(OTHER)));
        assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
    }
}

#[tokio::test]
async fn prepared_speaker_ambiguous_uncalled_and_default_off_use_only_final_words() {
    for (case, ids, called, enabled) in [
        (2, vec![("f1", false)], true, true),
        (3, vec![("f1", true), ("f2", true)], true, true),
        (4, vec![("f1", true)], false, true),
        (5, vec![("f1", true)], true, false),
        (6, vec![("f2", true)], true, true),
        (7, vec![], true, true),
    ] {
        let mut desk = Desk::new(9_179_000 + case, FINAL, called, enabled);
        desk.end(&ids).await;
        desk.frame(&ids);
        desk.no_early_request().await;
        assert!(desk.lookups.lock().unwrap().is_empty());
        desk.done().await;
        let lookups = desk.lookups.lock().unwrap();
        assert_eq!(lookups.len(), 1);
        assert_eq!(lookups[0].0, FINAL);
        if [2, 3, 6, 7].contains(&case) {
            assert!(lookups[0].1.is_none());
            let asked = desk.script.asked.lock().unwrap();
            assert_eq!(asked[0][0], Message::system("scope None"));
            assert!(!asked[0].contains(&Message::system(PERSONAL_HIT)));
        }
    }
}

#[tokio::test]
async fn prepared_speaker_late_observation_and_missing_frame_fall_back() {
    for (case, lost) in [(8, false), (9, true)] {
        let mut desk = Desk::new(9_179_000 + case, FINAL, true, true);
        desk.end(&[("f1", true)]).await;
        if lost {
            desk.seq += 1; // The bus reader missed a publisher sequence.
            desk.frame(&[("f1", true)]);
        }
        desk.no_early_request().await;
        assert!(desk.lookups.lock().unwrap().is_empty());
        desk.done().await;
        desk.frame(&[("f1", true)]);
        assert_eq!(desk.script.asked.lock().unwrap().len(), 1);
        assert_eq!(desk.lookups.lock().unwrap()[0].0, FINAL);
    }
}

#[tokio::test]
async fn prepared_speaker_changed_final_words_discard_the_buffered_tool_and_audio() {
    let mut desk = Desk::new(9_179_010, OTHER, true, true);
    desk.script.chats.lock().unwrap()[0] = vec![
        text("Discard this answer."),
        Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            "remember",
            json!({"text":"discard this"}),
        )])),
        Ok(ChatEvent::Done),
    ];
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
        .await
        .unwrap();
    assert!(desk.script.spoken.lock().unwrap().is_empty());
    desk.done().await;
    let asked = desk.script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].last(), Some(&Message::user(EARLY)));
    assert_eq!(asked[1].last(), Some(&Message::user(OTHER)));
    assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
}

#[tokio::test]
async fn prepared_speaker_rechecks_revocation_before_lookup_and_before_send() {
    for (case, during_lookup) in [(11, false), (12, true)] {
        let mut desk = Desk::new(9_179_000 + case, FINAL, true, true);
        let (entered, release) = desk.stall_lookup();
        desk.end(&[("f1", true)]).await;
        if during_lookup {
            desk.frame(&[("f1", true)]);
            tokio::time::timeout(Duration::from_secs(1), entered.notified())
                .await
                .unwrap();
        }
        desk.engine.memory_camera(false, 2);
        desk.engine.memory_camera(true, 3);
        desk.frame(&[("f1", true)]);
        let _ = release.send(());
        desk.no_early_request().await;
        assert_eq!(
            desk.lookups.lock().unwrap().len(),
            usize::from(during_lookup)
        );
        desk.finish.resume.notify_one();
        desk.engine.stop_through(desk.request);
    }
}

#[tokio::test]
async fn prepared_speaker_slow_personal_lookup_cannot_hold_finalize_or_post_late() {
    let mut desk = Desk::new(9_179_013, FINAL, true, true);
    let (entered, release) = desk.stall_lookup();
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_secs(1), entered.notified())
        .await
        .unwrap();
    // The ordinary final answer must be deliverable while the slow early lookup is still blocked.
    tokio::time::timeout(Duration::from_secs(2), desk.done())
        .await
        .unwrap();
    release.send(()).unwrap();
    assert_eq!(desk.script.asked.lock().unwrap().len(), 1);
    assert_eq!(
        desk.script.asked.lock().unwrap()[0].last(),
        Some(&Message::user(FINAL))
    );
}

#[tokio::test]
async fn prepared_speaker_privacy_reopen_or_forgotten_context_during_lookup_cannot_send() {
    for (request, forget) in [(9_179_014, false), (9_179_015, true)] {
        let mut desk = Desk::new(request, FINAL, true, true);
        let (entered, release) = desk.stall_lookup();
        desk.end(&[("f1", true)]).await;
        desk.frame(&[("f1", true)]);
        tokio::time::timeout(Duration::from_secs(1), entered.notified())
            .await
            .unwrap();
        if forget {
            forget_carried_context(&desk.engine.shared);
        } else {
            desk.engine.privacy((false, 2, true, 1));
            desk.engine.privacy((true, 3, true, 1));
        }
        release.send(()).unwrap();
        desk.no_early_request().await;
        desk.done().await;
        assert_eq!(desk.script.asked.lock().unwrap().len(), 1);
        assert_eq!(
            desk.script.asked.lock().unwrap()[0].last(),
            Some(&Message::user(FINAL))
        );
    }
}

#[tokio::test]
async fn prepared_speaker_rechecks_the_wire_tool_offer_at_round_one() {
    let mut desk = Desk::new(9_179_016, FINAL, true, true);
    desk.script.chats.lock().unwrap()[0] = vec![text("Discard this answer."), Ok(ChatEvent::Done)];
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
        .await
        .unwrap();
    *desk.script.offer.lock().unwrap() = (json!([{"name":"look"}]), Value::Null);
    desk.done().await;
    assert_eq!(desk.script.asked.lock().unwrap().len(), 2);
    assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
}

#[tokio::test]
async fn prepared_speaker_losing_the_final_identity_discards_the_personal_round() {
    let mut desk = Desk::new(9_179_017, FINAL, true, true);
    desk.script.chats.lock().unwrap()[0] = vec![text("Discard this answer."), Ok(ChatEvent::Done)];
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
        .await
        .unwrap();
    std::fs::write(&desk.known, "B").unwrap();
    desk.done().await;
    let asked = desk.script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1][0], Message::system("scope None"));
    assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
}

#[tokio::test]
async fn prepared_speaker_an_unsure_print_at_final_discards_the_buffered_answer() {
    let mut desk = Desk::new(9_179_021, FINAL, true, true);
    desk.script.chats.lock().unwrap()[0] = vec![text("Discard this answer."), Ok(ChatEvent::Done)];
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
        .await
        .unwrap();
    let unsure = crate::speaking_faces::known_unsure_of(&desk.known);
    std::fs::write(&unsure, "A").unwrap();
    desk.done().await;
    std::fs::remove_file(unsure).unwrap();
    assert_eq!(desk.script.asked.lock().unwrap().len(), 2);
    assert_eq!(*desk.script.spoken.lock().unwrap(), [REPLY]);
}

#[tokio::test]
async fn prepared_speaker_overlaps_finalize_to_first_answer_audio() {
    for (enabled, expected) in [(false, 650), (true, 400)] {
        let mut desk = Desk::with_delay(
            9_179_018 + u64::from(enabled),
            FINAL,
            true,
            enabled,
            Some(Duration::from_millis(400)),
        );
        let ended = desk.end(&[("f1", true)]).await;
        desk.frame(&[("f1", true)]);
        if enabled {
            tokio::time::timeout(Duration::from_secs(1), desk.chat.notified())
                .await
                .unwrap();
            tokio::task::yield_now().await;
        }
        tokio::time::pause();
        tokio::time::advance(Duration::from_millis(250)).await;
        assert!(desk.script.spoken.lock().unwrap().is_empty());
        desk.finish.resume.notify_one();
        loop {
            let event = tokio::time::timeout(Duration::from_secs(2), desk.engine.next())
                .await
                .unwrap();
            if matches!(event, ProviderOutput::Audio { .. }) {
                break;
            }
        }
        let elapsed = ended.elapsed().as_millis();
        eprintln!(
            "verified desk host replay: enabled={enabled} End to first answer PCM {elapsed} ms"
        );
        assert!(
            (expected - 6..expected + 120).contains(&elapsed),
            "enabled={enabled}: {elapsed} ms"
        );
        tokio::time::resume();
    }
}

#[tokio::test]
async fn prepared_speaker_another_heard_voice_vetoes_the_lone_visible_speaker() {
    let mut desk = Desk::new(9_179_021, FINAL, true, true);
    Arc::get_mut(&mut desk.engine.shared).unwrap().one_face = Some(Arc::new(AtomicBool::new(true)));
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    desk.no_early_request().await;
    assert!(desk.lookups.lock().unwrap().is_empty());
    desk.done().await;
}

#[tokio::test]
async fn prepared_speaker_publication_after_audio_cannot_cover_an_uncaptured_tail() {
    let mut desk = Desk::new(9_179_101, FINAL, true, true);
    let base = monotonic_us() - 800_000;
    let root = tempfile::Builder::new()
        .prefix("fc")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = lamp_bus::Bus::new(root.path()).unwrap();
    let mut publisher = bus
        .publisher_declared(
            lamp_msgs::Faces::TOPIC,
            &lamp_msgs::Faces::declaration(),
            "eyes",
        )
        .unwrap();
    let legacy = lamp_msgs::Faces { faces: vec![] };
    let get = || {
        let msg = bus.latest(lamp_msgs::Faces::TOPIC).unwrap().unwrap();
        crate::speaking_faces::captured_frame_time(&msg, monotonic_us())
    };
    publisher.publish_json(base, &legacy).unwrap();
    assert_eq!(get(), None);
    for publish in [100, 250, 350, 450, 650] {
        let at = base + publish * 1000;
        publisher
            .publish_json(
                at,
                &lamp_msgs::CapturedFaces {
                    tracked: &legacy,
                    frame_capture_monotonic_us: Some(at - 200_000),
                },
            )
            .unwrap();
        desk.frame_at(&[("f1", true)], get());
    }
    assert!(
        tokio::time::timeout(
            Duration::from_millis(20),
            desk.eyes.completed_speaker(base + 200_000, base + 600_000)
        )
        .await
        .is_err()
    );
    desk.frame_at(&[("f1", false), ("f2", true)], Some(base + 600_000));
    assert!(
        desk.eyes
            .completed_speaker(base + 200_000, base + 600_000)
            .await
            .is_none()
    );
}

#[tokio::test]
async fn prepared_speaker_missing_audio_capture_or_delayed_eyes_never_starts_a_personal_lookup() {
    for (case, known, lag) in [(102, false, 0), (103, true, 200_000)] {
        let mut desk = Desk::new(9_179_000 + case, FINAL, true, true);
        desk.audio_known = known;
        desk.camera_lag_us = lag;
        desk.end(&[("f1", true)]).await;
        desk.frame(&[("f1", true)]);
        desk.no_early_request().await;
        assert!(desk.lookups.lock().unwrap().is_empty());
        desk.done().await;
    }
}

#[tokio::test]
async fn prepared_speaker_joins_buffered_audio_by_capture_even_when_the_host_read_is_later() {
    let mut desk = Desk::new(9_179_104, FINAL, true, true);
    desk.audio_lag_us = 300_000;
    desk.camera_lag_us = 300_000;
    desk.end(&[("f1", true)]).await;
    desk.frame(&[("f1", true)]);
    tokio::time::timeout(Duration::from_millis(500), desk.chat.notified())
        .await
        .unwrap();
    assert_eq!(desk.lookups.lock().unwrap().len(), 1);
    desk.done().await;
}

#[test]
fn prepared_speaker_rejects_spliced_capture_epochs_and_skipped_source_blocks() {
    use crate::second_provider::prepared_speaker::AudioCoverage;
    use lamp_audio::capture::SampleSpan;

    let first = SampleSpan {
        epoch: 1,
        sequence: 7,
        from_us: 1000,
        to_us: 15000,
    };
    let next = SampleSpan {
        sequence: 8,
        from_us: 11000,
        to_us: 25000,
        ..first
    };
    for invalid in [
        None,
        Some(SampleSpan { epoch: 2, ..next }),
        Some(SampleSpan {
            sequence: 9,
            ..next
        }),
        Some(SampleSpan {
            from_us: 500,
            ..next
        }),
    ] {
        let mut audio = AudioCoverage::default();
        assert!(audio.add(Some(first)));
        assert!(!audio.add(invalid));
    }
    let mut valid = AudioCoverage::default();
    assert!(valid.add(Some(first)) && valid.add(Some(next)));
    assert_eq!(valid.interval, Some((1000, 25000)));
}
