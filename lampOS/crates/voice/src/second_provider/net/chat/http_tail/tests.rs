//! Loopback HTTP/1.1 with the application terminator and transport terminator
//! in separate writes. The server counts actual accepted sockets.
use super::*;
use crate::second_provider::{
    net::{Chat, ChatEvent, Message},
    probe::{http_tail::Fixture, percentile},
};
use std::time::Instant;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

#[derive(Clone, Copy)]
struct Reply {
    close: bool,
    tail_ms: u64,
    new_socket_ms: u64,
    head_ms: u64,
    content_ms: u64,
}

const QUICK: Reply = Reply {
    close: false,
    tail_ms: 8,
    new_socket_ms: 0,
    head_ms: 0,
    content_ms: 0,
};

async fn pause(ms: u64) {
    if ms != 0 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

type Request = (usize, Instant, Vec<u8>);

async fn read_request(socket: &mut BufReader<TcpStream>) -> std::io::Result<Option<Vec<u8>>> {
    let mut request_line = String::new();
    if socket.read_line(&mut request_line).await? == 0 {
        return Ok(None);
    }
    let models = request_line == "GET /v1/models HTTP/1.1\r\n";
    let mut length = None;
    loop {
        let mut line = String::new();
        if socket.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.strip_prefix("content-length: ") {
            length = Some(value.trim().parse().unwrap());
        }
    }
    if models {
        assert_eq!(length.unwrap_or(0), 0);
        return Ok(Some(Vec::new()));
    }
    assert!(request_line.starts_with("POST "));
    let mut body = vec![0; length.unwrap()];
    socket.read_exact(&mut body).await?;
    Ok(Some(body))
}

async fn serve(
    socket: TcpStream,
    id: usize,
    reply: Reply,
    seen: mpsc::UnboundedSender<Request>,
) -> std::io::Result<()> {
    socket.set_nodelay(true)?;
    let mut socket = BufReader::new(socket);
    let mut fresh = true;
    loop {
        let Some(body) = read_request(&mut socket).await? else {
            return Ok(());
        };
        let models = body.is_empty();
        seen.send((id, Instant::now(), body)).unwrap();
        pause(if fresh { reply.new_socket_ms } else { 0 } + reply.head_ms).await;
        fresh = false;
        if models {
            socket.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: application/json\r\n\r\n{}").await?;
            continue;
        }
        let close = if reply.close {
            "Connection: close\r\n"
        } else {
            ""
        };
        let header = format!(
            "HTTP/1.1 200 OK\r\n{close}Transfer-Encoding: chunked\r\nContent-Type: text/event-stream\r\n\r\n"
        );
        socket.get_mut().write_all(header.as_bytes()).await?;
        pause(reply.content_ms).await;
        let data = "data: {\"choices\":[{\"delta\":{\"content\":\"answer\"}}]}\n\ndata: [DONE]\n\n";
        let packet = format!("{:x}\r\n{data}\r\n", data.len());
        socket.get_mut().write_all(packet.as_bytes()).await?;
        pause(reply.tail_ms).await;
        socket.get_mut().write_all(b"0\r\n\r\n").await?;
        if reply.close {
            return Ok(());
        }
    }
}

async fn replay(reply: Reply, pairs: usize) -> [Vec<usize>; 2] {
    let fixture = Fixture::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (seen, mut requests) = mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        for id in 1.. {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::spawn(serve(socket, id, reply, seen.clone()));
        }
    });
    let mut sockets: [Vec<usize>; 2] = Default::default();
    for arm in [0, 1] {
        let mut chat = Chat::deepseek_at(
            &url,
            "deepseek-flash",
            "test",
            fixture.declare.clone(),
            false,
        )
        .unwrap();
        chat.http_tail = (arm == 1).then(HttpTail::new);
        let mut previous_socket = None;
        let mut timings: [Vec<u64>; 4] = Default::default();
        for i in 0..=pairs {
            let index = i.saturating_sub(1);
            let messages = fixture.messages(index);
            let expected = chat.body(&messages).to_string();
            let (opens_before, _) = chat.probe_connection();
            let start = Instant::now();
            let mut stream = chat.send(&messages).await.unwrap();
            let head = start.elapsed();
            let socket = stream.probe_socket().expect("loopback HTTP socket info");
            assert_eq!(
                stream.next().await.unwrap(),
                Some(ChatEvent::Text("answer".into()))
            );
            let first = start.elapsed();
            assert_eq!(stream.next().await.unwrap(), Some(ChatEvent::Done));
            assert!(stream.next().await.unwrap().is_none());
            let end = start.elapsed();
            let (id, arrival, body) = requests.recv().await.unwrap();
            assert_eq!(body, expected.as_bytes());
            let fresh = sockets[arm].last() != Some(&id);
            let (opens_after, duration) = chat.probe_connection();
            assert_eq!(previous_socket != Some(socket), fresh);
            previous_socket = Some(socket);
            // Opening the connector can race taking an idle socket. The
            // response endpoints, above, identify which socket actually won.
            if opens_after == opens_before + 1 && fresh {
                assert!(duration.is_some());
            }
            sockets[arm].push(id);
            if i != 0 {
                for (times, interval) in timings.iter_mut().zip([arrival - start, head, first, end])
                {
                    times.push(interval.as_micros() as u64);
                }
            }
        }
        let stats = timings.map(|times| {
            (
                percentile(&times, 50).unwrap(),
                percentile(&times, 90).unwrap(),
            )
        });
        println!(
            "tail_arm={arm} measured={pairs} new_after_warm={} us_p50_p90_arrival_head_first_done={stats:?}",
            sockets[arm]
                .windows(2)
                .filter(|ids| ids[0] != ids[1])
                .count()
        );
    }
    server.abort();
    sockets
}

#[tokio::test]
async fn later_http_end_can_reuse_the_socket_only_if_the_server_keeps_it() {
    let [_, on] = replay(QUICK, 3).await;
    assert!(on.windows(2).all(|ids| ids[0] == ids[1]));
    for ids in replay(
        Reply {
            close: true,
            ..QUICK
        },
        2,
    )
    .await
    {
        assert!(ids.windows(2).all(|pair| pair[0] != pair[1]));
    }
}

#[tokio::test]
async fn a_stalled_http_end_gives_way_to_a_new_socket() {
    let [_, on] = replay(
        Reply {
            tail_ms: 5000,
            ..QUICK
        },
        2,
    )
    .await;
    assert!(on.windows(2).all(|ids| ids[0] != ids[1]));
}

#[tokio::test]
#[ignore = "wall-clock loopback replay of the 50 warm request shapes"]
async fn replay_fifty() {
    replay(
        Reply {
            head_ms: 519,
            new_socket_ms: 129,
            content_ms: 396,
            ..QUICK
        },
        50,
    )
    .await;
}

#[tokio::test]
async fn an_unfinished_answer_never_starts_a_tail_and_an_http_eof_stays_an_error() {
    for cancel in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            read_request(&mut socket).await.unwrap().unwrap();
            let event = "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n";
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{event}",
                event.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        });
        let mut chat = Chat::with(&url, "m", "test", Arc::new(Vec::new)).unwrap();
        let tail = HttpTail::new();
        chat.http_tail = Some(tail.clone());
        let mut stream = chat.send(&[Message::user("question")]).await.unwrap();
        assert_eq!(
            stream.next().await.unwrap(),
            Some(ChatEvent::Text("partial".into()))
        );
        if !cancel {
            assert!(stream.next().await.is_err());
        }
        drop(stream);
        assert_eq!(tail.0.available_permits(), 1);
        server.await.unwrap();
    }
}

#[tokio::test]
#[ignore = "wall-clock controls for the 50-request replay"]
async fn replay_fifty_without_connection_cost() {
    for close in [false, true] {
        println!("server_close={close} imposed_setup_ms=0");
        replay(Reply { close, ..QUICK }, 50).await;
    }
}

mod cadence;
