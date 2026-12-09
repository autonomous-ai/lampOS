//! One hop's services against a stand-in relay on a local socket, with a
//! stand-in for the route's own services that records what went as before.
use super::*;
use crate::second_provider::services::tests::config_at;
use futures_util::SinkExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as Frame;

/// The route's own services, recording each call that reached them.
#[derive(Default)]
struct Before {
    calls: Mutex<Vec<String>>,
}

impl Before {
    fn called(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

/// The route's own listening: it hears how much sound it was sent.
#[derive(Default)]
struct HeardBefore(Mutex<usize>);

impl Listener for HeardBefore {
    fn send(&self, samples: &[i16]) -> net::Result<()> {
        *self.0.lock().unwrap() += samples.len();
        Ok(())
    }

    fn finish(self: Box<Self>, _request: u64) -> BoxFuture<'static, net::Result<String>> {
        let samples = *self.0.lock().unwrap();
        Box::pin(async move { Ok(format!("as before, {samples} samples")) })
    }
}

impl Services for Before {
    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        self.called("listen");
        Box::pin(async { Ok(Box::new(HeardBefore::default()) as Box<dyn Listener>) })
    }

    fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.called(format!("chat {}", messages.len()));
        stream::iter([Ok(ChatEvent::Text("as before".into())), Ok(ChatEvent::Done)]).boxed()
    }

    fn speak(&self, text: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
        self.called(format!("speak {text}"));
        stream::iter([Ok(vec![7i16; 10])]).boxed()
    }

    fn spoken(&self, request: u64) {
        self.called(format!("spoken {request}"));
    }

    fn open_speech_ahead(&self, request: u64) {
        self.called(format!("open_speech_ahead {request}"));
    }
}

/// What the stand-in relay was sent, by kind.
#[derive(Debug, PartialEq)]
enum Got {
    Config(Value),
    Audio(usize),
    Stt(String),
    Go(Value),
    ToolResult(Value),
    Cancel,
}

/// How the stand-in relay answers a round.
#[derive(Clone)]
enum Answer {
    /// A head of 200, these segments and chat payloads, then the audio.
    Speaks(Vec<(&'static str, &'static str)>),
    /// The socket ends before the head.
    Ends,
}

struct Relay {
    base: String,
    got: mpsc::UnboundedReceiver<Got>,
}

/// A relay that hears a Nova-3 line as `heard`, answers each round as
/// `answers` says in turn, and records what it was sent.
async fn relay(heard: &'static str, answers: Vec<Answer>) -> Relay {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/v1/ai/v1", listener.local_addr().unwrap());
    let (told, got) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        let (mut write, mut read) = socket.split();
        let mut answers = answers.into_iter();
        let mut audio = 0usize;
        while let Some(Ok(frame)) = read.next().await {
            let text = match frame {
                Frame::Binary(bytes) => {
                    audio += bytes.len();
                    let _ = told.send(Got::Audio(bytes.len()));
                    continue;
                }
                Frame::Text(text) => text.to_string(),
                Frame::Close(_) => break,
                _ => continue,
            };
            let message: Value = serde_json::from_str(&text).unwrap();
            match message["type"].as_str().unwrap_or_default() {
                "config" => {
                    let _ = told.send(Got::Config(message));
                }
                "go" | "tool_result" => {
                    let _ = told.send(if message["type"] == "go" {
                        Got::Go(message.clone())
                    } else {
                        Got::ToolResult(message.clone())
                    });
                    match answers.next() {
                        Some(Answer::Speaks(said)) => {
                            let say = |value: Value| Frame::text(value.to_string());
                            let _ = write
                                .send(say(
                                    json!({"type": "chat_head", "status": 200, "headers": {}}),
                                ))
                                .await;
                            for (seg, (segment, data)) in said.iter().enumerate() {
                                let _ = write
                                    .send(say(
                                        json!({"type": "segment", "seg": seg, "text": segment}),
                                    ))
                                    .await;
                                let _ =
                                    write.send(say(json!({"type": "chat", "data": data}))).await;
                            }
                            let _ = write
                                .send(say(json!({"type": "chat", "data": "[DONE]"})))
                                .await;
                            let _ = write.send(say(json!({"type": "chat_end"}))).await;
                            for seg in 0..said.len() as u32 {
                                let mut frame = seg.to_le_bytes().to_vec();
                                frame.extend([0x10u8, 0x00].repeat(100));
                                let _ = write.send(Frame::binary(frame)).await;
                                let _ = write
                                    .send(say(
                                        json!({"type": "segment_end", "seg": seg, "ok": true}),
                                    ))
                                    .await;
                            }
                        }
                        Some(Answer::Ends) | None => break,
                    }
                }
                "cancel" => {
                    let _ = told.send(Got::Cancel);
                    break;
                }
                kind => {
                    let _ = told.send(Got::Stt(kind.to_owned()));
                    if kind == "Finalize" || kind == "CloseStream" {
                        let seconds = audio as f64 / 32_000.0;
                        let results = json!({
                            "type": "Results", "is_final": true, "speech_final": true,
                            "from_finalize": kind == "Finalize", "start": 0.0, "duration": seconds,
                            "channel": {"alternatives": [{"transcript": heard}]}
                        });
                        let _ = write.send(Frame::text(results.to_string())).await;
                    }
                    if kind == "CloseStream" {
                        let closed = json!({"type": "stt_closed", "code": 1000, "reason": ""});
                        let _ = write.send(Frame::text(closed.to_string())).await;
                    }
                }
            }
        }
    });
    Relay { base, got }
}

impl Relay {
    async fn next(&mut self) -> Got {
        tokio::time::timeout(Duration::from_secs(5), self.got.recv())
            .await
            .expect("the relay was sent nothing more")
            .expect("the relay ended")
    }

    /// The next of what it was sent that isn't the line's sound or speech
    /// to text's own.
    async fn next_own(&mut self) -> Got {
        loop {
            match self.next().await {
                Got::Audio(_) | Got::Stt(_) => continue,
                got => return got,
            }
        }
    }
}

fn chat() -> Arc<net::Chat> {
    Arc::new(
        net::Chat::deepseek_at(
            "https://relay.example.invalid/api/v1/ai/v1/deepseek",
            "deepseek-flash",
            "relay-key",
            Arc::new(Vec::new),
            false,
        )
        .unwrap(),
    )
}

fn one_hop(name: &str, base: &str, before: Arc<Before>) -> OneHop<Before> {
    let config = Arc::new(config_at(
        name,
        "relay-key",
        "https://relay.example.invalid/api/v1/ai",
        base,
    ));
    OneHop::new(
        before,
        Parts {
            base_url: base.to_owned(),
            key: "relay-key".to_owned(),
            config,
            chat: chat(),
            voice: ("voice1".to_owned(), "eleven_v4_turbo".to_owned()),
        },
        4,
    )
    .ok()
    .unwrap()
}

/// A line heard over the socket: its words, back as the route's own.
async fn heard_line(hop: &OneHop<Before>, request: u64) -> String {
    let line = hop.listen_in(None).await.unwrap();
    line.send(&[300; 1600]).unwrap();
    tokio::time::timeout(Duration::from_secs(5), line.finish(request))
        .await
        .unwrap()
        .unwrap()
}

fn turn(request: u64) -> net::Turn {
    net::Turn {
        request,
        heard_at: Instant::now(),
    }
}

async fn all<T>(stream: BoxStream<'static, net::Result<T>>) -> Vec<T> {
    tokio::time::timeout(Duration::from_secs(5), stream.map(Result::unwrap).collect())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_line_is_heard_and_answered_on_its_one_socket() {
    let mut relay = relay(
        "what time is it",
        vec![Answer::Speaks(vec![
            (
                "Sure, it's",
                r#"{"choices":[{"delta":{"content":"Sure, it's "}}]}"#,
            ),
            (
                "three o'clock.",
                r#"{"choices":[{"delta":{"content":"three o'clock. "},"finish_reason":"stop"}]}"#,
            ),
        ])],
    )
    .await;
    let before = Arc::new(Before::default());
    let hop = one_hop("answered", &relay.base, before.clone());
    assert_eq!(heard_line(&hop, 11).await, "what time is it");
    let Got::Config(config) = relay.next_own().await else {
        panic!("config first");
    };
    // The listening's own query, as its socket would have asked.
    let query = config["stt"]["query"].as_str().unwrap();
    assert!(
        query.starts_with("model=nova-3-general&encoding=linear16"),
        "{query}"
    );
    assert!(query.contains("keyterm=Lamp"), "{query}");
    // The answer takes the line's socket, and its chat goes on it.
    hop.open_speech_ahead(11);
    let messages = vec![
        Message::system("be brief"),
        Message::user("what time is it"),
    ];
    let events = all(hop.chat(messages.clone())).await;
    let Got::Go(go) = relay.next_own().await else {
        panic!("go");
    };
    assert_eq!(go["request"], 11);
    assert_eq!(go["body"], chat().body_for(&messages, None, &[]));
    assert_eq!(go["tts"]["voice_id"], "voice1");
    assert_eq!(go["first_words"], 4);
    assert_eq!(
        events,
        [
            ChatEvent::Text("Sure, it's ".into()),
            ChatEvent::Text("three o'clock. ".into()),
            ChatEvent::Done,
        ]
    );
    // Its pieces in the relay's speech, louder as every piece is; a line
    // of the lamp's own as before.
    let first = all(hop.speak_for("Sure, it's".into(), turn(11))).await;
    assert_eq!(first.concat(), vec![32i16; 100]);
    let cue = all(hop.speak_for("Hmm.".into(), turn(11))).await;
    assert_eq!(cue, [vec![7i16; 10]]);
    let rest = all(hop.speak_for("three o'clock.".into(), turn(11))).await;
    assert_eq!(rest.concat().len(), 100);
    // The turn's end stops the relay.
    hop.spoken(11);
    assert_eq!(relay.next_own().await, Got::Cancel);
    assert_eq!(
        before.calls(),
        ["speak Hmm.", "spoken 11"],
        "only the lamp's own line and the turn's end went as before"
    );
}

#[tokio::test]
async fn a_round_after_calls_follows_the_last_and_another_chat_goes_as_before() {
    let said = vec![(
        "Done.",
        r#"{"choices":[{"delta":{"content":"Done. "},"finish_reason":"stop"}]}"#,
    )];
    let mut relay = relay(
        "set a timer",
        vec![Answer::Speaks(said.clone()), Answer::Speaks(said)],
    )
    .await;
    let before = Arc::new(Before::default());
    let hop = one_hop("rounds", &relay.base, before.clone());
    heard_line(&hop, 12).await;
    hop.open_speech_ahead(12);
    let first = vec![Message::user("set a timer")];
    let wire = crate::second_provider::stage_clocks::Wire::default();
    let observed =
        |stream| crate::second_provider::stage_clocks::Wire::observing(Some(&wire), stream);
    all(observed(hop.chat(first.clone()))).await;
    let mut next = first.clone();
    next.push(Message::tool("call_0", "{\"ok\":true}"));
    all(observed(hop.chat(next.clone()))).await;
    assert_eq!(
        wire.snapshot(),
        Some(crate::provider_worker::ProviderStageClocks::default())
    );
    let mut asked = Vec::new();
    while asked.len() < 2 {
        if let got @ (Got::Go(_) | Got::ToolResult(_)) = relay.next_own().await {
            asked.push(got);
        }
    }
    let Got::ToolResult(result) = &asked[1] else {
        panic!("the second round is a tool result");
    };
    assert_eq!(result["body"], chat().body_for(&next, None, &[]));
    // A chat that does not follow the last round (a judgement of the
    // reply) is asked as before.
    let other = all(hop.chat(vec![Message::user("judge this")])).await;
    assert_eq!(other[0], ChatEvent::Text("as before".into()));
    assert_eq!(before.calls(), ["chat 1"]);
}

#[tokio::test]
async fn a_round_whose_socket_ends_before_its_answer_is_asked_as_before() {
    let relay = relay("hello", vec![Answer::Ends]).await;
    let before = Arc::new(Before::default());
    let hop = one_hop("ended", &relay.base, before.clone());
    heard_line(&hop, 13).await;
    hop.open_speech_ahead(13);
    let events = all(hop.chat(vec![Message::user("hello")])).await;
    assert_eq!(events[0], ChatEvent::Text("as before".into()));
    assert_eq!(before.calls(), ["chat 1"]);
    // Its pieces are said as before too.
    let said = all(hop.speak_for("Hi there.".into(), turn(13))).await;
    assert_eq!(said, [vec![7i16; 10]]);
}

/// End-only preparation asks round one before the accepted line's speech socket
/// is claimed. Count which service handles that chat and its first spoken piece.
#[tokio::test]
async fn a_prepared_chat_before_claim_uses_the_ordinary_chat_and_voice() {
    let mut relay = relay("what time is it", vec![]).await;
    let before = Arc::new(Before::default());
    let hop = one_hop("prepared", &relay.base, before.clone());
    let request = 23;
    let line = hop.listen_in(None).await.unwrap();
    line.send(&[300; 1600]).unwrap();

    let events = all(hop.chat(vec![Message::user("what time is it")])).await;
    assert_eq!(
        events,
        [ChatEvent::Text("as before".into()), ChatEvent::Done]
    );
    assert_eq!(line.finish(request).await.unwrap(), "what time is it");

    hop.open_speech_ahead(request);
    let audio = all(hop.speak_for("as before".into(), turn(request))).await;
    assert_eq!(audio, [vec![7i16; 10]]);
    hop.spoken(request);
    assert_eq!(before.calls(), ["chat 1", "speak as before", "spoken 23"]);
    loop {
        match relay.next().await {
            Got::Go(_) | Got::ToolResult(_) => panic!("prepared reply used the relay chat"),
            Got::Cancel => break,
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_chat_from_another_task_or_a_turn_with_no_line_goes_as_before() {
    let mut relay = relay("hello", vec![]).await;
    let before = Arc::new(Before::default());
    let hop = Arc::new(one_hop("tasks", &relay.base, before.clone()));
    heard_line(&hop, 14).await;
    hop.open_speech_ahead(14);
    let elsewhere = hop.clone();
    let events =
        tokio::spawn(async move { all(elsewhere.chat(vec![Message::user("hello")])).await })
            .await
            .unwrap();
    assert_eq!(events[0], ChatEvent::Text("as before".into()));
    // A written turn has no line: answered as before from the start, and
    // the spoken turn beside it keeps its socket.
    hop.open_speech_ahead(15);
    assert!(before.calls().contains(&"open_speech_ahead 15".to_owned()));
    hop.spoken(15);
    // The spoken turn's own end stops the relay.
    hop.spoken(14);
    loop {
        if relay.next().await == Got::Cancel {
            break;
        }
    }
    assert_eq!(
        before.calls(),
        ["chat 1", "open_speech_ahead 15", "spoken 15", "spoken 14"]
    );
}

#[tokio::test]
async fn a_line_whose_socket_does_not_open_listens_as_before() {
    // Nothing listens there.
    let free = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/v1/ai/v1", free.local_addr().unwrap());
    drop(free);
    let before = Arc::new(Before::default());
    let hop = one_hop("refused", &base, before.clone());
    assert!(hop.listen_in(None).await.is_ok());
    assert_eq!(before.calls(), ["listen"]);
}

#[tokio::test]
async fn a_line_whose_socket_ends_midway_is_heard_again_as_before() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/v1/ai/v1", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        // The config, then the line's first sound, then the socket ends.
        while let Some(Ok(frame)) = socket.next().await {
            if matches!(frame, Frame::Binary(_)) {
                break;
            }
        }
    });
    let before = Arc::new(Before::default());
    let hop = one_hop("midway", &base, before.clone());
    let line = hop.listen_in(None).await.unwrap();
    line.send(&[300; 1600]).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The line goes on after the socket ended.
    line.send(&[300; 1600]).unwrap();
    let words = tokio::time::timeout(Duration::from_secs(5), line.finish(21))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(words, "as before, 3200 samples");
    assert_eq!(before.calls(), ["listen"]);
}

#[tokio::test]
async fn a_relay_that_refuses_the_socket_is_not_asked_again_for_a_while() {
    // An older relay, without the socket: 404 at the upgrade.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/v1/ai/v1", listener.local_addr().unwrap());
    let asked = Arc::new(AtomicU32::new(0));
    let count = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            let mut request = [0u8; 2048];
            let _ = tokio::io::AsyncReadExt::read(&mut stream, &mut request).await;
            let _ = tokio::io::AsyncWriteExt::write_all(
                &mut stream,
                b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n",
            )
            .await;
        }
    });
    let before = Arc::new(Before::default());
    let hop = one_hop("refusing", &base, before.clone());
    assert!(hop.listen_in(None).await.is_ok());
    assert!(hop.listen_in(None).await.is_ok());
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked once, then not");
    assert_eq!(before.calls(), ["listen", "listen"]);
}

#[test]
fn only_a_route_wholly_at_the_relay_goes_over_one_hop() {
    use super::super::worker::ChatRoute;
    let mut config = config_at(
        "chosen",
        "relay-key",
        "https://relay.example.invalid/api/v1/ai",
        "https://relay.example.invalid/api/v1/ai",
    );
    config.hosted.deepseek_base_url =
        Some("https://relay.example.invalid/api/v1/ai/v1/deepseek".into());
    let route = RouteFlags {
        chat: Some(ChatRoute::DeepSeek),
        ..RouteFlags::default()
    };
    assert_eq!(chosen_when(false, &config, route), Err("off"));
    assert_eq!(chosen_when(true, &config, route), Ok(()));
    // Another chat, or the chat's own address pinned by the unit.
    assert!(chosen_when(true, &config, RouteFlags::default()).is_err());
    let mut pinned = config.clone();
    pinned.pinned.chat = true;
    assert!(chosen_when(true, &pinned, route).is_err());
    // Listening with Deepgram's own key.
    let mut deepgram = config.clone();
    deepgram.stt = crate::second_config::Stt::Deepgram {
        key: crate::second_config::Key::for_test("deepgram"),
    };
    assert!(chosen_when(true, &deepgram, route).is_err());
    // A voice that isn't ElevenLabs.
    let mut openai = config;
    openai.tts_provider = TtsProvider::OpenAi;
    assert!(chosen_when(true, &openai, route).is_err());
}
