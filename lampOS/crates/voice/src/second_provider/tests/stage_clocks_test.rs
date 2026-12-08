//! Drive ordinary, retained and discarded prepared chats through an actual HTTP client.
use super::*;
use futures_util::TryStreamExt;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Notify;

struct Local {
    script: Script,
    chat: Arc<net::Chat>,
    read_text: Arc<Notify>,
    retry: bool,
}

impl Services for Local {
    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        self.script.listen()
    }

    fn speak(&self, text: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
        self.script.speak(text)
    }

    fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
        let chat = self.chat.clone();
        let signal = self.read_text.clone();
        let retry = self.retry;
        stream::once(async move {
            if retry {
                drop(chat.send(&messages).await?);
            }
            chat.send(&messages).await
        })
        .map_ok(move |response| {
            stream::try_unfold(
                (response, signal.clone()),
                |(mut response, signal)| async move {
                    let event = response.next().await?;
                    if let Some(ChatEvent::Text(ref text)) = event
                        && !text.trim().is_empty()
                    {
                        signal.notify_one();
                    }
                    Ok(event.map(|e| (e, (response, signal))))
                },
            )
        })
        .try_flatten()
        .boxed()
    }

    fn chat_only(
        &self,
        messages: Vec<Message>,
        _: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat(messages)
    }
}

const REPLY: &str = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Four.\"}}]}\n\ndata: [DONE]\n\n";

async fn server(
    n: usize,
    body: &'static str,
    header_seen: Option<Arc<Notify>>,
    drop_first: bool,
) -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        for attempt in 0..n {
            let (socket, _) = listener.accept().await.unwrap();
            let mut input = BufReader::new(socket);
            let mut line = String::new();
            let mut length = None;
            loop {
                line.clear();
                assert_ne!(input.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = Some(n.trim().parse::<usize>().unwrap());
                }
            }
            input
                .read_exact(&mut vec![0; length.unwrap()])
                .await
                .unwrap();
            if attempt == 0 && drop_first {
                continue;
            }
            let mut socket = input.into_inner();
            if header_seen.is_some() {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            if let Some(seen) = &header_seen {
                seen.notified().await;
                tokio::time::sleep(Duration::from_millis(45)).await;
            }
            socket.write_all(body.as_bytes()).await.unwrap();
        }
    });
    (url, task)
}

#[tokio::test]
async fn provider_stage_clocks_belong_only_to_the_answered_chat() {
    check_selected_chat_clocks(false).await;
}

#[tokio::test]
async fn end_only_stage_clocks_belong_only_to_the_answered_chat() {
    check_selected_chat_clocks(true).await;
}

async fn check_selected_chat_clocks(at_end: bool) {
    let question = "What is two plus two?";
    for (enabled, early, retry, posts) in [
        (false, None, false, 1),
        (true, None, false, 1),
        (true, Some(question), false, 1),
        (true, Some("What time is it?"), false, 2),
        (true, None, true, 2),
    ] {
        let (url, serving) = server(posts, REPLY, None, false).await;
        let gate = Arc::new(FinishGate::default());
        let read_text = Arc::new(Notify::new());
        let (send, receive) = mpsc::unbounded_channel();
        let service = Arc::new(Local {
            script: Script {
                heard: Mutex::new([Ok(question.to_owned())].into()),
                live_early: Mutex::new(at_end.then_some(receive)),
                early: Mutex::new(
                    [early
                        .map(|s| vec![net::Early::Words(s.to_owned())])
                        .unwrap_or_default()]
                    .into(),
                ),
                finish_gate: early.map(|_| gate.clone()),
                ..Default::default()
            },
            chat: Arc::new(
                net::Chat::with(&url, "local", "synthetic", Arc::new(Vec::new)).unwrap(),
            ),
            read_text: read_text.clone(),
            retry,
        });
        let mut engine = Engine::new(
            service.clone(),
            || "SYSTEM".to_owned().into(),
            Arc::new(|_, _, _, _| panic!("unexpected tool")),
        )
        .announcing(false)
        .preparing(early.is_some())
        .measuring_provider_stages(enabled);
        if at_end {
            engine = engine
                .taking_simple_calls()
                .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)));
        }
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        let decision = monotonic_us();
        engine.submit(end(1));
        if at_end && let Some(words) = early {
            send.send(net::Early::EndWords(words.to_owned())).unwrap();
        }
        let test = async {
            if early.is_some() {
                read_text.notified().await;
                assert!(service.script.spoken.lock().unwrap().is_empty());
                gate.resume.notify_one();
            }
            let mut stages = None;
            loop {
                match engine.next().await {
                    ProviderOutput::Stages {
                        provider_clocks, ..
                    } => stages = Some(provider_clocks),
                    ProviderOutput::TurnComplete { .. } => break,
                    ProviderOutput::TurnFailed { .. } => panic!("failed turn"),
                    _ => {}
                }
            }
            serving.await.unwrap();
            assert_eq!(*service.script.spoken.lock().unwrap(), vec!["Four."]);
            let clocks = stages.unwrap();
            assert_eq!(clocks.is_some(), enabled);
            if at_end {
                println!(
                    "END_CLOCK_SAMPLE {}",
                    json!({
                        "enabled": enabled, "offered": early.is_some(), "exact": early == Some(question),
                        "retry": retry, "decision": decision, "observed": monotonic_us(), "clocks": clocks
                    })
                );
            }
            if let Some(c) = clocks {
                let final_us = c.stt_final_ready_us.unwrap();
                if retry {
                    assert_eq!(c.http_posts, 2);
                    assert_eq!(
                        (c.post_poll_us, c.success_headers_us, c.first_text_delta_us),
                        (None, None, None)
                    );
                } else {
                    assert_eq!(c.http_posts, 1);
                    let (sent, head, text) = (
                        c.post_poll_us.unwrap(),
                        c.success_headers_us.unwrap(),
                        c.first_text_delta_us.unwrap(),
                    );
                    assert!(sent <= head && head <= text);
                    if early == Some(question) {
                        assert!(text <= final_us)
                    } else {
                        assert!(final_us <= sent)
                    }
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(8), test)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn provider_stage_clocks_keep_concurrent_requests_and_empty_deltas_separate() {
    async fn read(body: &'static str) -> crate::provider_worker::ProviderStageClocks {
        let (url, task) = server(1, body, None, false).await;
        let client = net::Chat::with(&url, "local", "synthetic", Arc::new(Vec::new)).unwrap();
        let marks = stage_clocks::Wire::default();
        let read = stream::once(async move {
            let mut response = client.send(&[Message::user("Hello")]).await.unwrap();
            while response.next().await.unwrap().is_some() {}
        })
        .boxed();
        stage_clocks::Wire::observing(Some(&marks), read)
            .collect::<Vec<_>>()
            .await;
        task.await.unwrap();
        marks.snapshot().unwrap()
    }
    let (text, other) = tokio::join!(
        read(REPLY),
        read(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"   \"}}]}\n\ndata: [DONE]\n\n"
        )
    );
    assert_eq!((text.http_posts, other.http_posts), (1, 1));
    assert!(text.first_text_delta_us.is_some());
    assert!(other.success_headers_us.is_some() && other.first_text_delta_us.is_none());
}

#[tokio::test]
async fn provider_stage_clocks_distinguish_response_wait_from_stream_wait() {
    let header_seen = Arc::new(Notify::new());
    let (url, task) = server(1, REPLY, Some(header_seen.clone()), false).await;
    let client = net::Chat::with(&url, "local", "synthetic", Arc::new(Vec::new)).unwrap();
    let marks = stage_clocks::Wire::default();
    let read = stream::once(async move {
        let mut response = client.send(&[Message::user("Hello")]).await.unwrap();
        header_seen.notify_one();
        while response.next().await.unwrap().is_some() {}
    })
    .boxed();
    tokio::time::timeout(
        Duration::from_secs(8),
        stage_clocks::Wire::observing(Some(&marks), read).collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    task.await.unwrap();
    let c = marks.snapshot().unwrap();
    let to_head = c.success_headers_us.unwrap() - c.post_poll_us.unwrap();
    let to_text = c.first_text_delta_us.unwrap() - c.success_headers_us.unwrap();
    assert!(to_head >= 25_000 && to_text >= 45_000);
    eprintln!("loopback post_to_headers_us={to_head} headers_to_text_us={to_text}");
}

#[tokio::test]
async fn provider_stage_clocks_follow_the_first_round_across_a_network_resend() {
    for enabled in [false, true] {
        let (url, serving) = server(2, REPLY, None, true).await;
        let service = Arc::new(Local {
            script: Script {
                heard: Mutex::new([Ok("What is two plus two?".to_owned())].into()),
                ..Default::default()
            },
            chat: Arc::new(
                net::Chat::with(&url, "local", "synthetic", Arc::new(Vec::new)).unwrap(),
            ),
            read_text: Arc::new(Notify::new()),
            retry: false,
        });
        let (back, _) = link_back_after(Duration::ZERO);
        let mut engine = Engine::new(
            service.clone(),
            || "SYSTEM".to_owned().into(),
            Arc::new(|_, _, _, _| panic!("unexpected tool")),
        )
        .announcing(false)
        .resending(back)
        .measuring_provider_stages(enabled);
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        let answered = async {
            let mut stages = None;
            loop {
                match engine.next().await {
                    ProviderOutput::Stages {
                        provider_clocks, ..
                    } => stages = Some(provider_clocks),
                    ProviderOutput::TurnComplete { .. } => break,
                    ProviderOutput::TurnFailed { .. } => {
                        panic!("expected the resent chat to answer")
                    }
                    _ => {}
                }
            }
            serving.await.unwrap();
            assert_eq!(*service.script.spoken.lock().unwrap(), vec!["Four."]);
            stages.expect("answered turn has stages")
        };
        let clocks = tokio::time::timeout(Duration::from_secs(8), answered)
            .await
            .unwrap();
        assert_eq!(clocks.is_some(), enabled);
        if let Some(clocks) = clocks {
            assert_eq!(clocks.http_posts, 2);
            assert!(clocks.stt_final_ready_us.is_some());
            assert_eq!(
                (
                    clocks.post_poll_us,
                    clocks.success_headers_us,
                    clocks.first_text_delta_us
                ),
                (None, None, None)
            );
        }
    }
}
