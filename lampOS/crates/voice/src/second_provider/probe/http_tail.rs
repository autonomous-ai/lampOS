//! Silent #9658 transport trial. Each fresh process sends one warm-up, then
//! one half of the 50 synthetic requests used by the shipped dbda probe.
//! The operator selects the transport switch per process. No tools are run.
use super::{cache, deepseek_relay, relay_routes, routes_on};
use crate::second_config;
use crate::second_provider::net::{self, Chat, ChatEvent, ChatStream, Message};
use std::{io, path::Path, sync::Arc, time::Instant};

pub(crate) struct Fixture {
    pub(crate) declare: net::Declare,
    note: String,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        use crate::app_tools::{self, Offered};
        let offered = [Offered {
            function: "gym_coach_get_progress".into(),
            app: "gym-coach".into(),
            title: "Gym Coach".into(),
            tool: lamp_msgs::AppTool {
                name: "get_progress".into(),
                description: "Tell how the training went this week.".into(),
                parameters: None,
                outside: false,
            },
        }];
        let mut tools = cache::functions();
        tools.extend(app_tools::functions(&offered));
        let note = app_tools::section_with(&offered, |_| None).expect("one synthetic tool");
        Self {
            declare: Arc::new(move || tools.clone()),
            note,
        }
    }

    pub(crate) fn messages(&self, index: usize) -> [Message; 3] {
        let questions = [
            "Why does ice float?",
            "Why does a shadow move?",
            "How do birds keep warm?",
            "Why does the moon look bright?",
        ];
        [
            Message::system(crate::config::CHAT_INSTRUCTION),
            Message::system(format!(
                "{}\n\n{}",
                cache::changing(index as u32),
                self.note
            )),
            Message::user(questions[index % questions.len()]),
        ]
    }
}

/// Verify the frozen fixture without opening a socket or loading a credential.
pub fn check() -> io::Result<()> {
    let fixture = Fixture::new();
    let chat = Chat::deepseek(
        second_config::DEEPSEEK_MODEL,
        "offline",
        fixture.declare.clone(),
        false,
    )
    .map_err(io::Error::other)?;
    let shape = chat.measured(&fixture.messages(0), None, &[]);
    if shape != (9563, 13) || fixture.note.len() != 448 {
        return Err(io::Error::other("unexpected chat fixture shape"));
    }
    println!(
        "http_tail_fixture requests_per_block=26 scored=25 warmup=1 first_bytes={} tools={} context_bytes={}",
        shape.0,
        shape.1,
        fixture.note.len()
    );
    Ok(())
}

fn direct_usage(stream: &ChatStream, text: bool, called: bool) -> io::Result<(u64, u64)> {
    if stream.stopped_at_length() {
        return Err(io::Error::other("probe answer stopped at its token limit"));
    }
    if !stream.stopped_normally() {
        return Err(io::Error::other("probe answer lacks a normal stop"));
    }
    match net::cache_counts(stream.usage()) {
        (Some(tokens), Some(cached)) if text && !called => Ok((tokens, cached)),
        _ => Err(io::Error::other(
            "probe answer did not match the direct text/usage contract",
        )),
    }
}

pub async fn run(path: &Path, first: usize) -> io::Result<()> {
    check()?;
    let config =
        second_config::load_from_path(path)?.with_environment(|name| std::env::var_os(name))?;
    if config.hosted.deepseek_model != second_config::DEEPSEEK_MODEL {
        return Err(io::Error::other(
            "configured model differs from the frozen dbda probe",
        ));
    }
    let routes = relay_routes(&config, routes_on()).await;
    let relay = deepseek_relay(&config, &routes)
        .ok_or_else(|| io::Error::other("no configured DeepSeek relay"))?;
    let fixture = Fixture::new();
    let chat = Chat::deepseek_at(
        relay.url(),
        &config.hosted.deepseek_model,
        config.llm_key.expose(),
        fixture.declare.clone(),
        false,
    )
    .map_err(io::Error::other)?;
    let enabled = std::env::var(net::CHAT_HTTP_TAIL_ENVIRONMENT).as_deref() == Ok("on");
    println!(
        "http_tail_block enabled={enabled} first={first} model={}{}",
        config.hosted.deepseek_model,
        relay.told()
    );
    let paired = std::env::var("LAMP_HTTP_TAIL_PROBE_PAIRED").as_deref() == Ok("on");
    let mut previous_socket = None;
    for (warm, index) in std::iter::once((true, 50)).chain((first..first + 25).map(|i| (false, i)))
    {
        if paired {
            // Let the HTTP body and pool continue on this single-thread runtime
            // while the operator is waiting for the other arm's reply.
            tokio::task::spawn_blocking(move || {
                let mut next = String::new();
                io::stdin().read_line(&mut next)?;
                if next.trim_end().parse::<usize>() != Ok(index) {
                    return Err(io::Error::other(
                        "missing or out-of-order paired probe index",
                    ));
                }
                Ok(())
            })
            .await
            .map_err(io::Error::other)??;
        }
        let messages = fixture.messages(index);
        let (before, _) = chat.probe_connection();
        let start = Instant::now();
        let mut stream = chat.send(&messages).await.map_err(io::Error::other)?;
        let head = start.elapsed().as_millis();
        let socket = stream.probe_socket();
        let transport = match (previous_socket, socket) {
            (Some(old), Some(current)) if old == current => "kept",
            (Some(_), Some(_)) => "changed",
            (None, Some(_)) if warm => "first",
            _ => "unknown",
        };
        previous_socket = socket;
        let (after, latest) = chat.probe_connection();
        let opens = after - before;
        let open_ms = if opens == 1 {
            latest.map(|duration| duration.as_millis())
        } else {
            None
        };
        let mut first_event = None;
        let mut content = None;
        let mut text = false;
        let mut called = false;
        while let Some(event) = stream.next().await.map_err(io::Error::other)? {
            let ms = start.elapsed().as_millis();
            first_event.get_or_insert(ms);
            match event {
                ChatEvent::Text(_) => {
                    text = true;
                    content.get_or_insert(ms);
                }
                ChatEvent::ToolCalls(_) => {
                    called = true;
                    content.get_or_insert(ms);
                }
                _ => {}
            }
        }
        let (tokens, cached) = direct_usage(&stream, text, called)?;
        println!(
            "http_tail_row enabled={enabled} warm={warm} index={index} head_ms={head} socket={transport} opens={opens} open_ms={open_ms:?} event_ms={first_event:?} content_ms={content:?} end_ms={} prompt_tokens=Some({tokens}) cached_tokens=Some({cached}) text={text} tool={called} finish_reason=stop",
            start.elapsed().as_millis()
        );
        if paired {
            io::Write::flush(&mut io::stdout())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    #[tokio::test]
    async fn text_and_usage_qualify_only_after_a_normal_finish() {
        for reason in [Some("length"), Some("stop"), Some("content_filter"), None] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut len = None;
                loop {
                    let mut line = String::new();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(size) = line.strip_prefix("content-length: ") {
                        len = Some(size.trim().parse::<usize>().unwrap());
                    }
                }
                socket.read_exact(&mut vec![0; len.unwrap()]).await.unwrap();
                let packet = serde_json::json!({
                    "choices": [{"delta":{"content":"answer"}, "finish_reason": reason}],
                    "usage": {"prompt_tokens":20, "prompt_cache_hit_tokens":12}
                });
                let data = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {packet}\n\ndata: [DONE]\n\n"
                );
                socket.get_mut().write_all(data.as_bytes()).await.unwrap();
            });
            let chat = Chat::deepseek_at(
                &base,
                "deepseek-flash",
                "fixture",
                Arc::new(Vec::new),
                false,
            )
            .unwrap();
            let mut stream = chat.send(&[Message::user("a question")]).await.unwrap();
            assert_eq!(
                stream.next().await.unwrap(),
                Some(ChatEvent::Text("answer".into()))
            );
            assert_eq!(stream.next().await.unwrap(), Some(ChatEvent::Done));
            assert!(stream.next().await.unwrap().is_none());
            assert_eq!(net::cache_counts(stream.usage()), (Some(20), Some(12)));
            let result = direct_usage(&stream, true, false);
            if reason == Some("stop") {
                assert_eq!(result.unwrap(), (20, 12));
            } else {
                assert!(result.is_err(), "{reason:?}");
            }
            server.await.unwrap();
        }
    }
}
