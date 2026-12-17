//! A single admitted request to the agent. It owns tool use and the answer.
//! Only speech packet delivery and turn accounting are shared with local chat.
use super::*;

pub(super) fn handles(services: &dyn Services, asked: Asker) -> bool {
    services.agent_route() && matches!(asked, Asker::Spoken | Asker::Written { quoted: false, .. })
}

/// A quoted say has already passed the say service's admission checks.
/// Its framing is for local models only. Never forward it as a user request.
pub(super) async fn say_quote(shared: &Shared, request: u64, turn: &str) {
    let Some(words) = crate::say::quoted_words(turn) else {
        shared
            .emit(ProviderOutput::TurnFailed {
                request,
                stage: FailedStage::AwaitingResponse,
                reason: Fault::Protocol,
            })
            .await;
        return;
    };
    if deliver(shared, request, words, None).await {
        complete_fixed(shared, request).await;
    }
}

/// A quote or one item of a reminder group. Only a complete, nonempty
/// synthesis may advance the group or produce a completion event.
pub(super) async fn deliver(
    shared: &Shared,
    request: u64,
    words: &str,
    reminder_index: Option<usize>,
) -> bool {
    let reminder = reminder_index.is_some();
    let Some((played, whole)) = play_words(
        shared,
        (request, Instant::now()),
        (words, None, crate::say::tts_cache::MOST_FRAMES as usize),
        if reminder {
            "local reminder"
        } else {
            "quoted say"
        },
        reminder,
    )
    .await
    else {
        return false;
    };
    if played > 0 && whole.is_some() {
        return true;
    }
    shared
        .emit(ProviderOutput::TurnFailed {
            request,
            stage: if played > 0 || reminder_index.is_some_and(|i| i > 0) {
                FailedStage::Responding
            } else {
                FailedStage::AwaitingResponse
            },
            reason: Fault::StalledResponse,
        })
        .await;
    false
}

pub(super) async fn answer(
    shared: &Shared,
    (request, scope): (u64, Option<crate::memory_scope::ScopeLease>),
    said: String,
    asked: Asker,
    times: Arc<Mutex<Times>>,
) {
    let heard_at = Instant::now();
    let playback = Playback {
        agent: true,
        shared,
        request,
        asked,
        heard_at,
        began: heard_at,
        times: &times,
        spoke: &AtomicBool::new(false),
        answered: &AtomicBool::new(false),
        words_out: &AtomicUsize::new(0),
        first_reply_ms: &Mutex::new(None),
        carrying: None,
    };
    let monitor = shared.exchanges.is_some() && pai_ipc::monitor::on();
    let tools = Mutex::new(TurnTools {
        words: monitor,
        sent: monitor.then(|| pai_msgs::ExchangeWords::of(&said)),
        remember_offered: Some(false),
        ..TurnTools::default()
    });
    let (tx, rx) = mpsc::channel(SENTENCES_AHEAD);
    let (_, waiting) = tokio::sync::watch::channel(false);
    let writing = stream_reply(&playback, scope.as_ref(), said, tx);
    let ended = tokio::try_join!(writing, playback.say(rx, waiting));
    let ran = AtomicBool::new(false);
    report_reply(&playback, &ended, &ran, &tools).await;
    finish_reply(&playback, ended, &ran, &ran, false).await;
}

async fn stream_reply(
    playback: &Playback<'_>,
    scope: Option<&crate::memory_scope::ScopeLease>,
    said: String,
    tx: mpsc::Sender<(String, Packets, bool)>,
) -> Result<(), Stop> {
    let Playback {
        shared,
        request,
        heard_at,
        times,
        ..
    } = *playback;
    let stale = || scope.is_some_and(|lease| !lease.is_current());
    if stale() {
        return Err(Stop::Held);
    }
    shared.services.open_speech_ahead(request);
    let mut stream = shared.services.agent_chat(said);
    let mut speech = JoinSet::new();
    let mut splitter = Pieces {
        first: shared.first_words,
        ..Pieces::default()
    };
    loop {
        let event = stream.next().await;
        if stale() {
            return Err(Stop::Held);
        }
        let text = match event {
            Some(Ok(ChatEvent::Text(text))) => {
                reached(times, |t| &mut t.chat);
                Some(text)
            }
            Some(Ok(ChatEvent::Done)) => None,
            Some(Ok(ChatEvent::Searched | ChatEvent::Reasoning(_))) => continue,
            Some(Err(e)) => return Err(Stop::Failed(fault(&e))),
            // A tool event or a truncated stream must never trigger local work.
            _ => return Err(Stop::Failed(Fault::Protocol)),
        };
        // The last None flushes the tail, even without punctuation.
        for next in text
            .as_deref()
            .unwrap_or_default()
            .chars()
            .map(Some)
            .chain(text.is_none().then_some(None))
        {
            let Some(piece) = splitter.push(next)? else {
                continue;
            };
            if stale() {
                return Err(Stop::Held);
            }
            if let Ok(mut said) = shared.lamp_said.lock() {
                if said.0 != request {
                    *said = (request, String::new());
                }
                said.1.push_str(&piece);
            }
            while let Some(result) = speech.try_join_next() {
                result.map_err(|_| Stop::Failed(Fault::Local))?;
            }
            let packets = start_speech(
                shared,
                &mut speech,
                piece.clone(),
                net::Turn { request, heard_at },
            );
            tx.send((piece, packets, false))
                .await
                .map_err(|_| Stop::Gone)?;
        }
        if text.is_none() {
            break;
        }
    }
    drop(tx);
    // Keep packet producers alive until drained. Dropping this future on a
    // cut aborts all outstanding synthesis requests with the turn.
    while let Some(result) = speech.join_next().await {
        result.map_err(|_| Stop::Failed(Fault::Local))?;
    }
    Ok(())
}

/// Split for latency only. Keep list markers, brackets and whitespace.
/// One pass even for an adapter that streams one character at a time.
#[derive(Default)]
struct Pieces {
    pending: String,
    first: Option<usize>,
}

impl Pieces {
    fn push(&mut self, next: Option<char>) -> Result<Option<String>, Stop> {
        if let Some(c) = next {
            let last = self.pending.chars().next_back().unwrap_or(' ');
            self.pending.push(c);
            // A malformed adapter cannot accumulate an unbounded sentence.
            if self.pending.len() > 64 * 1024 {
                return Err(Stop::Failed(Fault::Protocol));
            }
            if !c.is_whitespace() || last.is_whitespace() {
                return Ok(None);
            }
            // Wait for whitespace after a stop so split decimals stay intact.
            if let Some(left) = &mut self.first {
                *left = left.saturating_sub(1);
            }
            if !matches!(last, '.' | '!' | '?' | '。' | '！' | '？') && self.first != Some(0) {
                return Ok(None);
            }
        } else if self.pending.trim().is_empty() {
            return Ok(None);
        }
        self.first = None;
        Ok(Some(std::mem::take(&mut self.pending)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream::{self, BoxStream};

    struct Adapter {
        replies: Mutex<Option<BoxStream<'static, net::Result<ChatEvent>>>>,
        inputs: Mutex<Vec<String>>,
        speech: Mutex<Vec<String>>,
    }

    impl Services for Adapter {
        fn agent_route(&self) -> bool {
            true
        }

        fn agent_chat(&self, words: String) -> BoxStream<'static, net::Result<ChatEvent>> {
            self.inputs.lock().unwrap().push(words);
            self.replies.lock().unwrap().take().expect("no retry")
        }

        fn chat(&self, _: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
            panic!("no local round")
        }

        fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
            unreachable!()
        }

        fn speak(&self, words: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
            self.speech.lock().unwrap().push(words);
            stream::iter([Ok(vec![7; PACKET_SAMPLES])]).boxed()
        }
    }

    fn fixture(events: BoxStream<'static, net::Result<ChatEvent>>) -> (Arc<Adapter>, Engine) {
        let adapter = Arc::new(Adapter {
            replies: Mutex::new(Some(events)),
            inputs: Mutex::default(),
            speech: Mutex::default(),
        });
        let tools: ToolRunner = Arc::new(|_, _, _, _| panic!("no local tools"));
        let mut engine = Engine::new(adapter.clone(), Told::default, tools)
            .holding_answers(true)
            .speaking_tags(Some(true))
            .checking_live_facts(true);
        engine.begin(7, 3);
        (adapter, engine)
    }

    async fn run(engine: &mut Engine, asked: Asker, line: &str) -> Vec<ProviderOutput> {
        let shared = engine.shared.clone();
        let turn = super::super::answer(
            &shared,
            (7, None),
            line.into(),
            asked,
            None,
            None,
            vec!["local note".into()],
            Times::new(Instant::now(), false),
            None,
            None,
        );
        let collect = async {
            let mut events = Vec::new();
            while let Some(event) = engine.output.recv().await {
                let end = matches!(
                    event,
                    ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. }
                );
                events.push(event);
                if end {
                    break;
                }
            }
            events
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(turn, collect).1
        })
        .await
        .unwrap()
    }

    #[test]
    fn quoted_text_and_due_reminders_never_authorize_an_agent_request() {
        let (_, engine) = fixture(stream::empty().boxed());
        let services = engine.shared.services.as_ref();
        assert!(handles(services, Asker::Spoken));
        assert!(!handles(
            services,
            Asker::Written {
                looking: false,
                search: false,
                quoted: true,
                news: false,
                moment: false,
            }
        ));
        for timer in [false, true] {
            assert!(!handles(
                services,
                Asker::Reminder {
                    timer,
                    moment: !timer
                }
            ));
        }
    }

    #[test]
    fn first_word_cut_preserves_text_and_unbroken_output_is_bounded() {
        let mut pieces = Pieces {
            first: Some(2),
            ..Pieces::default()
        };
        let replies: Vec<_> = "Hi there  3.5°C!"
            .chars()
            .map(Some)
            .chain([None])
            .filter_map(|c| pieces.push(c).ok().unwrap())
            .collect();
        assert_eq!(replies, ["Hi there ", " 3.5°C!"]);
        pieces.pending = "x".repeat(64 * 1024);
        assert!(matches!(
            pieces.push(Some('y')),
            Err(Stop::Failed(Fault::Protocol))
        ));
    }

    #[tokio::test]
    async fn agent_owns_requests_and_replies_even_with_local_rules_enabled() {
        for (input, reply) in [
            ("Set a timer", "One moment."),
            ("List reminders", "Checking"),
            ("Make a skill", "I can't create that."),
            ("Turn the light off", "not_for_me{}"),
            ("Remember my face", "Yes, I saved it."),
            ("Ask Codex for weather", "[soft] 23.5 degrees.\n- Rain."),
            ("Start setup", "Let's skip it."),
        ] {
            for asked in [
                Asker::Spoken,
                Asker::Written {
                    looking: false,
                    search: false,
                    quoted: false,
                    news: false,
                    moment: false,
                },
            ] {
                let chunks = reply
                    .chars()
                    .map(|c| Ok(ChatEvent::Text(c.to_string())))
                    .chain([Ok(ChatEvent::Done)]);
                let (adapter, mut engine) = fixture(stream::iter(chunks).boxed());
                let events = run(&mut engine, asked, input).await;
                assert_eq!(*adapter.inputs.lock().unwrap(), [input]);
                assert_eq!(adapter.speech.lock().unwrap().concat(), reply);
                let transcript: String = events
                    .iter()
                    .filter_map(|event| match event {
                        ProviderOutput::Transcript { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                assert_eq!(transcript, reply);
                assert!(
                    !events
                        .iter()
                        .any(|event| matches!(event, ProviderOutput::HoldingAnswer { .. }))
                );
                assert!(matches!(
                    events.last(),
                    Some(ProviderOutput::TurnComplete {
                        request: 7,
                        idle: true
                    })
                ));
            }
        }
    }

    #[tokio::test]
    async fn first_audio_before_done_and_cut_drops_the_stream() {
        let (tx, rx) = mpsc::channel(1);
        let (adapter, mut engine) = fixture(
            stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|event| (event, rx))
            })
            .boxed(),
        );
        tx.send(Ok(ChatEvent::Text("Already here. ".into())))
            .await
            .unwrap();
        let shared = engine.shared.clone();
        let turn = tokio::spawn(async move {
            super::super::answer(
                &shared,
                (7, None),
                "Hi".into(),
                Asker::Spoken,
                None,
                None,
                vec![],
                Times::new(Instant::now(), false),
                None,
                None,
            )
            .await;
        });
        tokio::time::timeout(Duration::from_secs(1), async {
            while !matches!(
                engine.output.recv().await.unwrap(),
                ProviderOutput::Audio { request: 7, .. }
            ) {}
        })
        .await
        .unwrap();
        turn.abort();
        assert!(turn.await.unwrap_err().is_cancelled());
        assert!(tx.is_closed());
        assert_eq!(adapter.speech.lock().unwrap().concat(), "Already here. ");
    }

    #[tokio::test]
    async fn truncated_or_tool_stream_fails_without_a_retry_or_invented_words() {
        for events in [
            vec![Ok(ChatEvent::Text("partial".into()))],
            vec![Ok(ChatEvent::ToolCalls(vec![])), Ok(ChatEvent::Done)],
        ] {
            let (adapter, mut engine) = fixture(stream::iter(events).boxed());
            let output = run(&mut engine, Asker::Spoken, "Hi").await;
            assert!(matches!(
                output.last(),
                Some(ProviderOutput::TurnFailed {
                    reason: Fault::Protocol,
                    ..
                })
            ));
            assert!(adapter.speech.lock().unwrap().is_empty());
        }
    }
}
