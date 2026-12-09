//! Holder-operated silent comparison for #9658. No audio sink, retry or fallback.
use super::{
    DIALOGUE_MODEL, DIALOGUE_OPEN_WITHIN, Frame, SocketRequest, TtsProvider, request,
    socket_answer, socket_request, upgrade_request,
};
use crate::second_config::{self, SecondConfig};
use crate::second_provider::{net, probe};
use futures_util::{SinkExt, StreamExt};
use std::{
    io,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};

const PIECES: [&str; 21] = [
    "The kitchen clock is running.",
    "The window faces the garden.",
    "There are three cups on the table.",
    "The train leaves in an hour.",
    "The next stop is near the park.",
    "The book is on the shelf.",
    "A small umbrella fits in the bag.",
    "The library opens after breakfast.",
    "The paper is ready to fold.",
    "The station clock shows noon.",
    "The red bicycle has a bell.",
    "The flowers are beside the door.",
    "A little rain is coming tomorrow.",
    "The water is warm enough now.",
    "The blue bowl is on the counter.",
    "The ticket is in the envelope.",
    "The painting hangs above the chair.",
    "A short walk takes ten minutes.",
    "The calendar is open to Friday.",
    "The reading lamp is on the desk.",
    "The clock will chime at seven.",
];

const CHAT_LEAD: Duration = Duration::from_millis(400);
const MOST_PCM: usize = 1 << 20;
type Outcome<T> = Result<T, u16>;

// A byte count and clocks only. A partial response never produces a successful row.
#[derive(Default)]
struct Audio {
    first_us: Option<u64>,
    bytes: usize,
}

impl Audio {
    fn add(&mut self, start: Instant, n: usize) -> Outcome<()> {
        self.bytes = self
            .bytes
            .checked_add(n)
            .filter(|n| *n <= MOST_PCM)
            .ok_or(4u16)?;
        if n > 0 && self.first_us.is_none() {
            self.first_us = Some(start.elapsed().as_micros() as u64);
        }
        Ok(())
    }

    fn finish(self, start: Instant) -> Outcome<(u64, u64, usize)> {
        if self.bytes == 0 || !self.bytes.is_multiple_of(2) {
            return Err(4);
        }
        Ok((
            self.first_us.ok_or(4u16)?,
            start.elapsed().as_micros() as u64,
            self.bytes,
        ))
    }
}

fn company(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && u.host_str().is_some_and(|h| h.ends_with(".autonomous.ai"))
    })
}

async fn http(
    client: &reqwest::Client,
    r: &super::Request,
    start: Instant,
    previous: &mut Option<(SocketAddr, SocketAddr)>,
) -> Outcome<(u64, u64, usize)> {
    let mut response = client
        .post(&r.url)
        .header(r.header, &r.value)
        .header("content-type", "application/json")
        .body(r.body.to_string())
        .send()
        .await
        .map_err(|_| 2u16)?;
    if response.status().as_u16() != 200 {
        return Err(response.status().as_u16());
    }
    let link = (
        net::local_socket(&response).ok_or(3u16)?,
        response.remote_addr().ok_or(3u16)?,
    );
    if previous.is_some_and(|p| p != link) || !net::keeps_its_connection(&response) {
        return Err(3);
    }
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        mime.as_str(),
        "audio/pcm" | "audio/raw" | "audio/l16" | "application/octet-stream" | "audio/x-pcm"
    ) {
        return Err(4);
    }
    let mut audio = Audio::default();
    while let Some(bytes) = response.chunk().await.map_err(|_| 2u16)? {
        audio.add(start, bytes.len())?;
    }
    *previous = Some(link);
    audio.finish(start)
}

#[derive(Default)]
struct Opening {
    lead_us: u64,
    transport_us: u64,
    upgrade_us: u64,
    after_ready_us: u64,
}

type Transport = tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>;

/// DNS, TCP and certificate-verified TLS only. The authenticated upgrade
/// and every application frame wait for the piece-ready milestone.
async fn transport(s: &SocketRequest) -> Outcome<Transport> {
    let url = reqwest::Url::parse(&s.url).map_err(|_| 1u16)?;
    if !(url.scheme() == "wss" || cfg!(test) && url.scheme() == "ws") {
        return Err(1);
    }
    let name = url.host_str().ok_or(1u16)?;
    let port = url.port_or_known_default().ok_or(1u16)?;
    let tcp = tokio::net::TcpStream::connect((name, port))
        .await
        .map_err(|_| 2u16)?;
    tcp.set_nodelay(true).map_err(|_| 2u16)?;
    if cfg!(test) && url.scheme() == "ws" {
        return Ok(Transport::Plain(tcp));
    }
    let server = rustls::pki_types::ServerName::try_from(name.to_owned()).map_err(|_| 1u16)?;
    let tls = tokio_rustls::TlsConnector::from(std::sync::Arc::new(net::tls().map_err(|_| 2u16)?));
    Ok(Transport::Rustls(
        tls.connect(server, tcp).await.map_err(|_| 2u16)?,
    ))
}

async fn dialogue(
    s: &SocketRequest,
    text: &str,
    lead: Duration,
    clocks: &mut Opening,
) -> Outcome<(u64, u64, usize)> {
    let began = Instant::now();
    let ready_at = tokio::time::Instant::from_std(began + lead);
    let connect = async {
        let stream = transport(s).await;
        (stream, began.elapsed().as_micros() as u64)
    };
    tokio::pin!(connect);
    let early = tokio::select! {
        ready = &mut connect => Some(ready),
        () = tokio::time::sleep_until(ready_at) => None,
    };
    tokio::time::sleep_until(ready_at).await;
    let start = Instant::now();
    clocks.lead_us = start.duration_since(began).as_micros() as u64;
    let deadline = tokio::time::Instant::from_std(start + DIALOGUE_OPEN_WITHIN);
    let connected = match early {
        Some(result) => Ok(result),
        None => tokio::time::timeout_at(deadline, connect).await,
    };
    clocks.after_ready_us = start.elapsed().as_micros() as u64;
    let (stream, elapsed) = connected.map_err(|_| 7u16)?;
    clocks.transport_us = elapsed;
    let stream = stream?;
    let request = upgrade_request(s).map_err(|_| 1u16)?;
    let upgrade = Instant::now();
    let response =
        tokio::time::timeout_at(deadline, tokio_tungstenite::client_async(request, stream)).await;
    clocks.upgrade_us = upgrade.elapsed().as_micros() as u64;
    clocks.after_ready_us = start.elapsed().as_micros() as u64;
    let (mut ws, _) = response.map_err(|_| 6u16)?.map_err(|e| match e {
        tokio_tungstenite::tungstenite::Error::Http(response) => response.status().as_u16(),
        _ => 2,
    })?;
    ws.send(Frame::Text(s.opening().to_string().into()))
        .await
        .map_err(|_| 2u16)?;
    for m in s.messages(text).ok_or(4u16)? {
        ws.send(Frame::Text(m.to_string().into()))
            .await
            .map_err(|_| 2u16)?;
    }
    let mut audio = Audio::default();
    while let Some(m) = ws.next().await {
        match m.map_err(|_| 2u16)? {
            Frame::Text(m) => {
                let decoded = socket_answer(m.as_ref()).ok_or(4u16)?;
                audio.add(start, decoded.audio.len())?;
                if decoded.last {
                    return audio.finish(start);
                }
            }
            Frame::Ping(_) | Frame::Pong(_) => {}
            _ => return Err(4),
        }
    }
    Err(4)
}

async fn base(config: &SecondConfig) -> Outcome<String> {
    if !company(&config.llm_base_url) || !company(&config.tts_base_url) {
        return Err(1);
    }
    let routes = if probe::routes_on() && !config.pinned.speech {
        let auth = format!("Bearer {}", config.llm_key.expose());
        let reply = net::get_json(&net::routes::url(&config.llm_base_url), &auth).await;
        match net::routes::read(reply) {
            net::routes::Read::Routes {
                routes, refused, ..
            } if !refused.contains(&"speech") => routes,
            _ => return Err(1),
        }
    } else {
        Default::default()
    };
    let relay = probe::speech_relay(config, &routes);
    if !company(relay.url()) {
        return Err(1);
    }
    Ok(relay.url().to_owned())
}

async fn pairs(config_path: &Path) -> Outcome<()> {
    let env = |key: &str| std::env::var_os(key);
    let c = second_config::load_from_path(config_path)
        .and_then(|c| c.with_environment(env))
        .map_err(|_| 1u16)?;
    let creds = env(second_config::CREDENTIALS_ENV);
    let own = env(second_config::OWN_KEYS_ENV).is_some_and(|v| v == "on");
    if own
        && creds
            .as_deref()
            .is_none_or(|c| Path::new(c).read_dir().is_err())
    {
        return Err(1);
    }
    let (c, _) = c.with_own_keys(own, creds.as_deref());
    if c.tts_model.as_deref() != Some(DIALOGUE_MODEL)
        || c.tts_provider != TtsProvider::ElevenLabs
        || c.tts_key != c.llm_key
        || c.hosted.lamps_voice.is_some()
        || c.hosted.own_gemini_voice.is_some()
        || env("LAMP_SECOND_SPEECH").is_some_and(|v| !v.is_empty() && v != "elevenlabs")
    {
        return Err(1);
    }
    let base = base(&c).await?;
    let key = c.tts_key.expose();
    let voice = c.tts_voice.as_deref();
    let socket = socket_request(&base, key, voice, Some(DIALOGUE_MODEL)).map_err(|_| 1u16)?;
    let opens = net::watch::Opens::default();
    let client = net::kept_builder(None)
        .map_err(|_| 1u16)?
        .no_proxy()
        .retry(reqwest::retry::never())
        .connector_layer(opens.clone())
        .build()
        .map_err(|_| 1u16)?;
    let mut kept = None;
    for (pair, text) in PIECES.iter().enumerate() {
        let r = request(
            TtsProvider::ElevenLabs,
            &base,
            key,
            voice,
            Some(DIALOGUE_MODEL),
            text,
        )
        .map_err(|_| 1u16)?
        .ok_or(1u16)?;
        for position in 0..2 {
            let ws = (pair + position) % 2 == 1;
            let mut clocks = Opening::default();
            let trial = async {
                if ws {
                    dialogue(&socket, text, CHAT_LEAD, &mut clocks).await
                } else {
                    let began = Instant::now();
                    tokio::time::sleep(CHAT_LEAD).await;
                    clocks.lead_us = began.elapsed().as_micros() as u64;
                    let measured = http(&client, &r, Instant::now(), &mut kept).await?;
                    if opens.began() != 1 {
                        return Err(3);
                    }
                    Ok(measured)
                }
            };
            let result = tokio::time::timeout(CHAT_LEAD + Duration::from_secs(12), trial)
                .await
                .unwrap_or(Err(5));
            let (status, first, done, bytes) = match result {
                Ok((first, done, bytes)) => (0, first, done, bytes),
                Err(code) => (code, 0, 0, 0),
            };
            println!(
                "{pair} {position} {} {status} {first} {done} {bytes} {} {} {} {}",
                u8::from(ws),
                clocks.lead_us,
                clocks.transport_us,
                clocks.upgrade_us,
                clocks.after_ready_us
            );
            if status != 0 {
                return Err(status);
            }
        }
    }
    Ok(())
}

/// Fixed budget of one excluded pair followed by twenty scored pairs.
pub async fn run(config: &Path) -> io::Result<()> {
    pairs(config)
        .await
        .map_err(|code| io::Error::other(format!("speech probe {code}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relay_and_pcm_limits() {
        for url in [
            "https://api.elevenlabs.io/v1",
            "http://campaign-api.autonomous.ai",
            "https://campaign-api.autonomous.ai.example",
            "https://name@campaign-api.autonomous.ai",
        ] {
            assert!(!company(url));
        }
        assert!(company("https://campaign-api.autonomous.ai/api/v1/ai"));
        let now = Instant::now();
        for n in [0, 1, 3] {
            let mut a = Audio::default();
            a.add(now, n).unwrap();
            assert!(a.finish(now).is_err());
        }
        let mut a = Audio::default();
        assert!(a.add(now, MOST_PCM + 1).is_err());
        assert_eq!(
            PIECES
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            21
        );
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    #[tokio::test]
    async fn http_requires_the_warmed_socket_and_normal_pcm() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(stream);
            for index in 0..3 {
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert_ne!(stream.read_line(&mut head).await.unwrap(), 0);
                }
                let head = head.to_ascii_lowercase();
                assert!(head.starts_with("post /piece http/1.1"));
                assert!(head.contains("xi-api-key: synthetic"));
                let len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                let mut body = vec![0; len];
                stream.read_exact(&mut body).await.unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap()["text"],
                    PIECES[1]
                );
                let mime = if index == 2 {
                    "application/json"
                } else {
                    "application/octet-stream"
                };
                stream
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: 4\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
                stream.write_all(&[0, 1, 2, 3]).await.unwrap();
            }
        });
        let r = super::super::Request {
            url: format!("http://{addr}/piece"),
            header: "xi-api-key",
            value: "synthetic".into(),
            body: json!({"text":PIECES[1]}),
        };
        let client = net::kept_builder(None).unwrap().no_proxy().build().unwrap();
        let mut kept = None;
        for _ in 0..2 {
            let (first, done, bytes) = http(&client, &r, Instant::now(), &mut kept).await.unwrap();
            assert!(first >= 9_000 && done >= first);
            assert_eq!(bytes, 4);
        }
        assert_eq!(http(&client, &r, Instant::now(), &mut kept).await, Err(4));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn prepared_transport_shares_the_deadline_and_requires_tls() {
        for secure in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut first = [0; 1];
                stream.read_exact(&mut first).await.unwrap();
                if secure {
                    assert_eq!(first, [22]); // TLS handshake
                    let _ = stream.write_all(b"invalid TLS").await;
                } else {
                    assert_eq!(first, [b'G']);
                    tokio::time::sleep(DIALOGUE_OPEN_WITHIN + Duration::from_millis(100)).await;
                }
            });
            let scheme = if secure { "wss" } else { "ws" };
            let request = SocketRequest {
                url: format!("{scheme}://{addr}/"),
                header: "authorization",
                value: "Bearer synthetic".into(),
                shape: super::super::SocketShape::Dialogue,
                voice: "v".into(),
            };
            let mut clocks = Opening::default();
            let outcome =
                dialogue(&request, PIECES[1], Duration::from_millis(20), &mut clocks).await;
            assert_eq!(outcome, Err(if secure { 2 } else { 6 }));
            if secure {
                assert_eq!(clocks.upgrade_us, 0);
            } else {
                assert!(clocks.after_ready_us >= 400_000);
            }
            server.await.unwrap();
        }
    }

    /// A relay can choose 101 promptly while its final header bytes are in flight.
    #[tokio::test]
    async fn dialogue_needs_the_complete_upgrade_before_its_deadline() {
        use tokio_tungstenite::tungstenite::{handshake::derive_accept_key, protocol::Role};

        for late in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut conn = BufReader::new(stream);
                let mut header = String::new();
                while !header.ends_with("\r\n\r\n") {
                    assert_ne!(conn.read_line(&mut header).await.unwrap(), 0);
                }
                let key = header
                    .lines()
                    .filter_map(|s| s.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("Sec-WebSocket-Key"))
                    .unwrap()
                    .1
                    .trim();
                let reply = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n",
                    derive_accept_key(key.as_bytes())
                );
                let mut tcp = conn.into_inner();
                tcp.write_all(reply.as_bytes()).await.unwrap();
                if late {
                    // The status and required fields have arrived. Without the blank
                    // line the client waits, then closes without sending a text frame.
                    let mut byte = [0u8; 1];
                    let remaining =
                        tokio::time::timeout(Duration::from_secs(2), tcp.read(&mut byte))
                            .await
                            .unwrap()
                            .unwrap();
                    assert_eq!(remaining, 0);
                    return;
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
                tcp.write_all(b"\r\n").await.unwrap();
                let mut ws =
                    tokio_tungstenite::WebSocketStream::from_raw_socket(tcp, Role::Server, None)
                        .await;
                for _ in 0..4 {
                    assert!(ws.next().await.unwrap().unwrap().is_text());
                }
                ws.send(Frame::Text(
                    r#"{"audio":"AAECAw==","is_final":true}"#.into(),
                ))
                .await
                .unwrap();
            });
            let request = SocketRequest {
                url: format!("ws://{addr}/"),
                header: "authorization",
                value: "Bearer synthetic".into(),
                shape: super::super::SocketShape::Dialogue,
                voice: "v".into(),
            };
            let mut clocks = Opening::default();
            let result =
                dialogue(&request, PIECES[1], Duration::from_millis(20), &mut clocks).await;
            if late {
                assert_eq!(result, Err(6));
                assert!(clocks.after_ready_us >= 400_000);
            } else {
                assert_eq!(result.unwrap().2, 4);
                assert!(clocks.upgrade_us >= 39_000);
            }
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn dialogue_includes_upgrade_and_requires_final_even_after_audio() {
        for final_marker in [true, false] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                // TCP is established during the lead. No HTTP request (including
                // its credentials) may arrive until the piece is available.
                let mut first_byte = [0u8];
                assert!(
                    tokio::time::timeout(Duration::from_millis(20), stream.peek(&mut first_byte))
                        .await
                        .is_err()
                );
                stream.peek(&mut first_byte).await.unwrap();
                assert_eq!(first_byte, [b'G']);
                tokio::time::sleep(Duration::from_millis(20)).await;
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                for expected in [
                    json!({"voices":["v"]}),
                    json!({"inputs":[{"text":PIECES[1],"voice_id":"v"}]}),
                    json!({"flush":true}),
                    json!({"close_socket":true}),
                ] {
                    let msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
                    assert_eq!(serde_json::from_str::<Value>(&msg).unwrap(), expected);
                }
                ws.send(Frame::Text(r#"{"audio":"AAECAw=="}"#.into()))
                    .await
                    .unwrap();
                if final_marker {
                    ws.send(Frame::Text(r#"{"is_final":true}"#.into()))
                        .await
                        .unwrap();
                } else {
                    ws.close(None).await.unwrap();
                }
            });
            let s = SocketRequest {
                url: format!("ws://{addr}/"),
                header: "authorization",
                value: "Bearer synthetic".into(),
                shape: super::super::SocketShape::Dialogue,
                voice: "v".into(),
            };
            let mut clocks = Opening::default();
            let result = dialogue(&s, PIECES[1], Duration::from_millis(100), &mut clocks).await;
            assert!(clocks.lead_us >= 100_000 && clocks.transport_us < clocks.lead_us);
            assert!(clocks.after_ready_us >= clocks.upgrade_us && clocks.upgrade_us >= 19_000);
            if final_marker {
                let (first, done, bytes) = result.unwrap();
                assert!(first >= 19_000 && done >= first);
                assert_eq!(bytes, 4);
            } else {
                assert_eq!(result, Err(4));
            }
            server.await.unwrap();
        }
    }
}
