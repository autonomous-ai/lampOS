//! Host-only sensitivity replay of the nine complete, cue-free stage rows on
//! #9658 (comment 7514697368). The ask is synthetic in every row. Neither early
//! final timing nor eligibility was captured on the lamp.
use super::*;

const ASK: &str = "Hey Lamp, what time is it?";
const ANSWER: &str = "It is noon.";

const DESK_ROWS: [(u64, u64, u64, u64, u64); 9] = [
    (158, 600, 269, 1734, 2355),
    (159, 1200, 275, 1152, 1575),
    (161, 1500, 301, 1469, 1900),
    (174, 1200, 232, 1329, 1688),
    (212, 1500, 272, 1326, 1700),
    (215, 400, 276, 1428, 2117),
    (224, 1500, 309, 1737, 2344),
    (225, 1500, 238, 1454, 1894),
    (452, 1500, 266, 1279, 1922),
];

#[derive(Clone, Copy)]
struct StageRow {
    quiet: u64,
    finalize: u64,
    words_to_event: u64,
    event_to_audio: u64,
}

impl StageRow {
    fn from_offsets(quiet: u64, words: u64, event: u64, audio: u64) -> Self {
        Self {
            quiet,
            finalize: words,
            words_to_event: event - words,
            event_to_audio: audio - event,
        }
    }

    async fn replay(self, on: bool, early_at: u64) -> u64 {
        let ms = Duration::from_millis;
        let (send, early) = mpsc::unbounded_channel();
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(ASK.into())].into()),
            live_early: Mutex::new(Some(early)),
            finish_after: Some(ms(self.finalize)),
            first_event_after: Some(ms(self.words_to_event)),
            speech_after: Some(ms(self.event_to_audio)),
            chats: Mutex::new([vec![text(ANSWER), Ok(ChatEvent::Done)]].into()),
            ..Default::default()
        });
        let (engine, tools, _) = scripted(script.clone());
        let mut engine = engine
            .announcing(false)
            .taking_simple_calls()
            .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)));
        Arc::get_mut(&mut engine.shared).unwrap().called_question = on;
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        let started = tokio::time::Instant::now();
        if on && early_at < self.quiet {
            tokio::time::sleep_until(started + ms(early_at)).await;
            send.send(net::Early::Words(ASK.into())).unwrap();
        }
        tokio::time::sleep_until(started + ms(self.quiet)).await;
        assert!(script.spoken.lock().unwrap().is_empty());
        assert!(tools.lock().unwrap().is_empty());
        engine.submit(end(1));
        let mut first_audio = None;
        tokio::time::timeout(ms(8000), async {
            loop {
                match engine.next().await {
                    ProviderOutput::Audio { .. } => {
                        first_audio.get_or_insert(started.elapsed().as_millis() as u64);
                    }
                    ProviderOutput::TurnComplete { .. } => break,
                    _ => {}
                }
            }
        })
        .await
        .unwrap();
        let first = first_audio.unwrap();
        assert!(first >= self.quiet + self.finalize);
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        assert_eq!(*script.spoken.lock().unwrap(), [ANSWER]);
        first
    }
}

#[tokio::test(start_paused = true)]
async fn desk_rows_replay_preparation_at_two_final_arrival_times() {
    for (turn, quiet, words, event, audio) in DESK_ROWS {
        let row = StageRow::from_offsets(quiet, words, event, audio);
        let off = row.replay(false, 0).await;
        assert!(off.abs_diff(quiet + audio) <= 20);
        for early_at in [500, 1000] {
            let on = row.replay(true, early_at).await;
            let room = if early_at < quiet {
                (quiet + words - early_at).min(row.words_to_event)
            } else {
                0
            };
            assert!(
                (off - room).abs_diff(on) <= 20,
                "{turn}: off {off}, on {on}, room {room}"
            );
            eprintln!("desk-prepare turn={turn} final_ms={early_at} off_ms={off} on_ms={on}");
        }
    }
}

/// Sensitivity to a successful private STT confirmation. Zero final wait is
/// conditional on a reusable confirmation already being available at ordinary
/// End. The separate PCM replay measures how often that condition holds.
#[tokio::test(start_paused = true)]
async fn desk_rows_replay_prepared_chat_and_already_confirmed_words() {
    for (turn, quiet, words, event, audio) in DESK_ROWS {
        let ordinary = StageRow::from_offsets(quiet, words, event, audio);
        let confirmed = StageRow {
            finalize: 0,
            ..ordinary
        };
        let baseline = ordinary.replay(false, 0).await;
        let confirmed_only = confirmed.replay(false, 0).await;
        assert!(confirmed_only.abs_diff(baseline - words) <= 20);
        for early_at in [500, 1000] {
            let prepared_only = ordinary.replay(true, early_at).await;
            let both = confirmed.replay(true, early_at).await;
            assert!(both <= confirmed_only + 20 && both <= prepared_only + 20);
            let expected = if early_at < quiet {
                quiet.max(early_at + ordinary.words_to_event) + ordinary.event_to_audio
            } else {
                quiet + ordinary.words_to_event + ordinary.event_to_audio
            };
            assert!(
                both.abs_diff(expected) <= 20,
                "turn={turn} both={both} expected={expected}"
            );
            eprintln!(
                "desk-confirm turn={turn} early_ms={early_at} off_ms={baseline} confirmed_ms={confirmed_only} prepared_ms={prepared_only} both_ms={both}"
            );
        }
    }
}
