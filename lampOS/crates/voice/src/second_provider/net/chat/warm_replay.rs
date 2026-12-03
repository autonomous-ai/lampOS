//! Offline timing fixture. The peer models a setup cost once per new socket.
//! Retiring the preceding connection explicitly avoids sleeping through every idle gap.
use super::{Chat, ChatEvent, Message, warm_interval};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

const QUESTIONS: &str =
    include_str!("../../../../../../docs/verification/chat-warm-early/questions.tsv");
const SETUP: Duration = Duration::from_millis(120);

async fn serve(socket: TcpStream, expire: bool) {
    socket.set_nodelay(true).unwrap();
    let mut socket = BufReader::new(socket);
    let mut first = true;
    loop {
        let mut line = String::new();
        if socket.read_line(&mut line).await.unwrap() == 0 {
            return;
        }
        let warm = line.starts_with("GET /v1/models ");
        assert!(warm || line.starts_with("POST /v1/chat/completions "));
        let mut length = 0;
        loop {
            line.clear();
            assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((_, n)) = line.to_ascii_lowercase().split_once("content-length:") {
                length = n.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        socket.read_exact(&mut body).await.unwrap();
        let seed = if warm {
            false
        } else {
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            body["messages"][0]["content"] == "prime the pool"
        };
        if first {
            tokio::time::sleep(SETUP).await;
            first = false;
        }
        let close = expire && seed;
        let (kind, reply) = if warm {
            ("application/json", "{}")
        } else {
            (
                "text/event-stream",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Answer.\"}}]}\n\ndata: [DONE]\n\n",
            )
        };
        let connection = if close { "close" } else { "keep-alive" };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: {connection}\r\n\r\n{reply}",
            reply.len()
        );
        socket
            .get_mut()
            .write_all(response.as_bytes())
            .await
            .unwrap();
        if close {
            return;
        }
    }
}

async fn ask(chat: &Chat, question: &str) -> u128 {
    let start = Instant::now();
    let mut stream = chat.send(&[Message::user(question)]).await.unwrap();
    assert_eq!(
        stream.next().await.unwrap(),
        Some(ChatEvent::Text("Answer.".into()))
    );
    let elapsed = start.elapsed().as_millis();
    assert_eq!(stream.next().await.unwrap(), Some(ChatEvent::Done));
    elapsed
}

#[tokio::test]
#[ignore = "timed offline replay, see docs/verification/chat-warm-early"]
async fn first_event_on_the_evals_questions() {
    use futures_util::{StreamExt, stream};
    for expire in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                tokio::spawn(serve(socket, expire));
            }
        });
        let base = base.as_str();
        stream::iter(QUESTIONS.lines().enumerate())
            .for_each_concurrent(4, |(index, line)| async move {
                let (id, rest) = line.split_once('\t').unwrap();
                let (speech_ms, question) = rest.split_once('\t').unwrap();
                let speech = Duration::from_millis(speech_ms.parse().unwrap());
                for pair in 0..2 {
                    let early = (index + pair) % 2 == 1;
                    let mut chat =
                        Chat::with(base, "fixture", "fixture", Arc::new(Vec::new)).unwrap();
                    chat.warm_after = warm_interval(true, early.then_some("on"));
                    ask(&chat, "prime the pool").await;
                    *chat.last_sent.lock().unwrap() =
                        Some(Instant::now() - Duration::from_secs(10));
                    let chat = Arc::new(chat);
                    let warming = chat.clone();
                    let warm = tokio::spawn(async move { warming.warm().await });
                    // Wait only for the measured duration of the fixture utterance.
                    tokio::time::sleep(speech).await;
                    let opened = chat.opens.began();
                    let ms = ask(&chat, question).await;
                    let new = chat.opens.began() != opened;
                    let warmed = warm.await.unwrap().is_some_and(|(status, _)| status == 200);
                    assert_eq!(warmed, early);
                    assert_eq!(new, expire && !early);
                    println!("REPLAY\t{id}\t{expire}\t{early}\t{warmed}\t{new}\t{ms}");
                }
            })
            .await;
        server.abort();
    }
}
