//! Run actual wall-clock pauses across the product pool's 25-second limit.
use super::*;
use std::{net::SocketAddr, sync::Arc};
use tokio::task::JoinSet;

async fn post(chat: &Chat, messages: &[Message]) -> ((SocketAddr, SocketAddr), u64) {
    let started = Instant::now();
    let mut stream = chat.send(messages).await.unwrap();
    let socket = stream.probe_socket().unwrap();
    assert_eq!(
        stream.next().await.unwrap(),
        Some(ChatEvent::Text("answer".into()))
    );
    let first_us = started.elapsed().as_micros() as u64;
    assert_eq!(stream.next().await.unwrap(), Some(ChatEvent::Done));
    assert!(stream.next().await.unwrap().is_none());
    (socket, first_us)
}

async fn compare(gap_ms: u64, call_warm: bool, tail: bool, repetition: usize) {
    let fixture = Fixture::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (seen, mut received) = mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        for id in 1.. {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::spawn(serve(
                socket,
                id,
                Reply {
                    new_socket_ms: 129,
                    ..QUICK
                },
                seen.clone(),
            ));
        }
    });

    let mut chat = Chat::deepseek_at(
        &url,
        "deepseek-flash",
        "test",
        fixture.declare.clone(),
        false,
    )
    .unwrap();
    chat.http_tail = tail.then(HttpTail::new);
    let chat = Arc::new(chat);
    let first = fixture.messages(0);
    let (previous, _) = post(&chat, &first).await;
    let idle = tokio::time::Instant::now();
    let (previous_id, _, previous_body) = received.recv().await.unwrap();
    assert_eq!(previous_body, chat.body(&first).to_string().as_bytes());

    // A speech-start warm may finish during the two seconds before the chat
    // POST. The answer does not wait for a warm that is still in flight.
    tokio::time::sleep_until(idle + Duration::from_millis(gap_ms - 2000)).await;
    let warm = call_warm.then(|| {
        let chat = chat.clone();
        tokio::spawn(async move { chat.warm().await })
    });
    tokio::time::sleep_until(idle + Duration::from_millis(gap_ms)).await;
    let next = fixture.messages(1);
    let (current, first_us) = post(&chat, &next).await;
    let warmed = match warm {
        Some(task) => match task.await.unwrap() {
            Some((200, _)) => true,
            None => false,
            response => panic!("unexpected models GET {response:?}"),
        },
        None => false,
    };
    let mut get_id = None;
    let mut post_id = None;
    for _ in 0..(1 + usize::from(warmed)) {
        let (id, _, body) = received.recv().await.unwrap();
        if body.is_empty() {
            assert!(get_id.replace(id).is_none());
        } else {
            assert_eq!(body, chat.body(&next).to_string().as_bytes());
            assert!(post_id.replace(id).is_none());
        }
    }
    let id = post_id.unwrap();
    assert_eq!(warmed, call_warm && gap_ms - 2_000 >= 20_000);
    assert_eq!(id == previous_id, current == previous);
    println!(
        "CADENCE {}",
        serde_json::json!({
            "gap_ms":gap_ms, "warm_enabled":call_warm, "tail_enabled":tail,
            "repetition":repetition, "models_get":warmed,
            "used_previous_chat_socket":id == previous_id,
            "used_warm_socket":get_id.map(|warm| warm==id),
            "warm_used_previous_socket":get_id.map(|warm| warm==previous_id),
            "paid_new_socket_cost":id != previous_id && get_id != Some(id),
            "first_content_us":first_us
        })
    );
    server.abort();
}

#[tokio::test]
#[ignore = "wall-clock HTTP replay with the shipped idle pool; allow 92 seconds"]
async fn replay_desk_cadence() {
    assert_eq!(std::env::var("LAMP_SECOND_CHAT_KEPT").as_deref(), Ok("on"));
    let mut jobs = JoinSet::new();
    for gap in [2_000, 24_000, 31_800, 91_100] {
        for warm in [false, true] {
            for tail in [false, true] {
                for repetition in 0..3 {
                    jobs.spawn(compare(gap, warm, tail, repetition));
                }
            }
        }
    }
    while let Some(result) = jobs.join_next().await {
        result.unwrap();
    }
}
