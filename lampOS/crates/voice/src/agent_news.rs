//! Temporary Claude profile. One line at a quiet task-news boundary.
//! No network, queue wait or text logging on the coordinator thread.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

pub(crate) fn valid(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 240
        && !s.chars().any(char::is_control)
        && !s.contains(['<', '>'])
}
fn id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}
#[derive(Deserialize)]
struct Item {
    id: String,
    text: String,
    chars: usize,
    at: f64,
}
#[derive(Deserialize)]
struct Items {
    unheard: Vec<Item>,
    cursor: Option<String>,
}
fn parse(body: Value) -> Option<Items> {
    body.get("cursor")?;
    let data: Items = serde_json::from_value(body).ok()?;
    if data.unheard.len() > 4
        || data.cursor.as_deref().is_some_and(|x| !id(x))
        || data.unheard.iter().enumerate().any(|(i, x)| {
            !id(&x.id)
                || !x.at.is_finite()
                || x.at <= 0.0
                || data.unheard[..i].iter().any(|y| y.id == x.id)
        })
        || data
            .unheard
            .last()
            .is_some_and(|last| Some(&last.id) != data.cursor.as_ref())
    {
        return None;
    }
    Some(data)
}

enum Command {
    Fence(u64),
    Poll,
    Ack(String),
}
enum ResultLine {
    Fenced,
    Head(Option<Item>),
    Acked,
    Failed,
    Inactive,
}
struct Boundary {
    reset: u64,
    ids: Vec<String>,
}
impl Boundary {
    fn remains(&self, items: &Items) -> bool {
        items.unheard.iter().any(|item| self.ids.contains(&item.id))
    }
}
struct Local {
    boundary: Option<Boundary>,
    client: reqwest::Client,
    base: String,
}
impl Local {
    async fn fetch(&self, path: &str, body: Option<Value>) -> Option<Value> {
        let url = format!("{}{path}", self.base);
        let req = match body {
            Some(value) => self
                .client
                .post(url)
                .header("Content-Type", "application/json")
                .body(value.to_string()),
            None => self.client.get(url),
        };
        let mut resp = req.bearer_auth("loopback-test").send().await.ok()?;
        if resp.status() != 200 {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.ok()? {
            if chunk.len() > 65536 - bytes.len() {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).ok()
    }
    async fn run(&mut self, cmd: Command) -> Option<ResultLine> {
        if let Command::Ack(key) = cmd {
            let ack = self.fetch("/events/ack", Some(json!({"id":key}))).await?;
            if ack["acked"] == true {
                return Some(ResultLine::Acked);
            }
            // The agent can itself deliver and retire the line in a later turn.
            let queue = parse(self.fetch("/events", None).await?)?;
            return (!queue.unheard.iter().any(|x| x.id == key)).then_some(ResultLine::Acked);
        }
        let health = self.fetch("/health", None).await?;
        if health["engine"] != "claude" || health["ready"]["claude"] != true {
            return Some(ResultLine::Inactive);
        }
        let data = parse(self.fetch("/events", None).await?)?;
        if let Command::Fence(reset) = cmd {
            // Save only IDs, before any destructive request. A lost response or
            // failed readback must never move this reset's cutoff forward.
            if self.boundary.as_ref().is_none_or(|b| b.reset != reset) {
                self.boundary = Some(Boundary {
                    reset,
                    ids: data.unheard.iter().map(|x| x.id.clone()).collect(),
                });
            }
            let boundary = self.boundary.as_ref()?;
            if boundary.remains(&data) {
                // parse requires the last ID to equal the cursor.
                let through = boundary.ids.last()?;
                self.fetch("/events/fence", Some(json!({"through":through})))
                    .await?;
                if boundary.remains(&parse(self.fetch("/events", None).await?)?) {
                    return None;
                }
            }
            return Some(ResultLine::Fenced);
        }
        let head = data.unheard.into_iter().next();
        if head
            .as_ref()
            .is_some_and(|x| !valid(&x.text) || x.chars != x.text.chars().count())
        {
            return None;
        }
        Some(ResultLine::Head(head))
    }
}

pub(crate) struct Outbox {
    tx: mpsc::SyncSender<Command>,
    rx: mpsc::Receiver<ResultLine>,
    due: Instant,
    pending: Option<Instant>,
    invalidate: bool,
    fence: bool,
    reset_id: u64,
    playing: Option<(u64, String)>,
    ack: Option<String>,
    generation: Option<u64>,
    last: Option<String>,
}
impl Outbox {
    pub(crate) fn start() -> Option<Self> {
        let url = std::env::var(crate::second_config::DEEPSEEK_BASE_URL_ENV).ok()?;
        if !crate::second_config::loopback_services_on()
            || std::env::var("LAMP_VOICE_ROUTE").as_deref() != Ok("second")
            || std::env::var("LAMP_SECOND_CHAT").as_deref() != Ok("deepseek")
            || url != "http://127.0.0.1:8791/v1"
        {
            return None;
        }
        let (tx, commands) = mpsc::sync_channel(1);
        let (results, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("agent-news".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                let Ok(tls) = crate::second_provider::net::tls() else {
                    return;
                };
                let Ok(client) = reqwest::Client::builder()
                    .tls_backend_preconfigured(tls)
                    .redirect(reqwest::redirect::Policy::none())
                    .no_proxy()
                    .timeout(Duration::from_millis(350))
                    .build()
                else {
                    return;
                };
                let mut local = Local {
                    boundary: None,
                    client,
                    base: "http://127.0.0.1:8791".into(),
                };
                while let Ok(cmd) = commands.recv() {
                    let result = runtime
                        .block_on(local.run(cmd))
                        .unwrap_or(ResultLine::Failed);
                    if results.send(result).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self::new(tx, rx))
    }
    fn new(tx: mpsc::SyncSender<Command>, rx: mpsc::Receiver<ResultLine>) -> Self {
        Self {
            tx,
            rx,
            due: Instant::now(),
            pending: None,
            invalidate: false,
            fence: true,
            reset_id: 0,
            playing: None,
            ack: None,
            generation: None,
            last: None,
        }
    }
    pub(crate) fn reset(&mut self) {
        self.reset_id = self.reset_id.wrapping_add(1);
        self.fence = true;
        self.invalidate = true;
        self.playing = None;
    }
    pub(crate) fn finished(&mut self, turn: u64, whole: bool) {
        if let Some((_, key)) = self.playing.take_if(|(n, _)| *n == turn)
            && whole
        {
            self.ack = Some(key);
            self.due = Instant::now();
        }
    }
    pub(crate) fn started(&mut self, turn: u64, key: String) {
        self.last = Some(key.clone());
        self.playing = Some((turn, key));
    }
    pub(crate) fn tick(
        &mut self,
        now: Instant,
        generation: u64,
        idle: bool,
        active: Option<u64>,
    ) -> Option<(String, String)> {
        if self.generation.replace(generation) != Some(generation) {
            self.reset();
        }
        // Interrupted playback never earns an ack, and does not clear a
        // newer arrival behind it. The agent still owns that queue.
        self.playing.take_if(|(turn, _)| Some(*turn) != active);
        if !idle && !self.fence {
            self.invalidate = true;
        }
        if let Some(sent) = self.pending {
            let result = self.rx.try_recv().ok()?;
            self.pending = None;
            match result {
                ResultLine::Acked => self.ack = None,
                ResultLine::Fenced if !self.invalidate => self.fence = false,
                ResultLine::Head(Some(item))
                    if !self.invalidate
                        && !self.fence
                        && idle
                        && self.ack.is_none()
                        && self.last.as_ref() != Some(&item.id)
                        && now.duration_since(sent) < Duration::from_secs(1) =>
                {
                    return Some((item.id, item.text));
                }
                ResultLine::Inactive => self.reset(),
                _ => (),
            }
        }
        if now >= self.due && self.playing.is_none() && (idle || self.fence || self.ack.is_some()) {
            let cmd = if let Some(key) = &self.ack {
                Command::Ack(key.clone())
            } else if self.fence {
                Command::Fence(self.reset_id)
            } else {
                Command::Poll
            };
            self.due = now + Duration::from_secs(5);
            if self.tx.try_send(cmd).is_ok() {
                self.pending = Some(now);
                self.invalidate = false;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(id: &str) -> Item {
        Item {
            id: id.into(),
            at: 1800000000.0,
            chars: 4,
            text: "Done".into(),
        }
    }
    fn rig() -> (
        Outbox,
        mpsc::Receiver<Command>,
        mpsc::SyncSender<ResultLine>,
        Instant,
    ) {
        let (tx, cmd) = mpsc::sync_channel(1);
        let (reply, rx) = mpsc::sync_channel(1);
        let mut b = Outbox::new(tx, rx);
        let now = Instant::now();
        assert!(b.tick(now, 1, true, None).is_none());
        assert!(matches!(cmd.try_recv().unwrap(), Command::Fence(1)));
        reply.send(ResultLine::Fenced).unwrap();
        b.tick(now, 1, true, None);
        (b, cmd, reply, now + Duration::from_secs(6))
    }
    #[test]
    fn only_complete_audio_acks_the_playing_id_and_lost_ack_never_replays() {
        let (mut b, cmd, reply, now) = rig();
        b.tick(now, 1, true, None);
        assert!(matches!(cmd.try_recv().unwrap(), Command::Poll));
        reply.send(ResultLine::Head(Some(line("one")))).unwrap();
        let (key, text) = b.tick(now, 1, true, None).unwrap();
        assert_eq!(text, "Done");
        b.started(9, key);
        b.finished(8, true);
        b.tick(now, 1, false, Some(9));
        assert!(cmd.try_recv().is_err());
        b.finished(9, true);
        for i in 0..2 {
            let at = now + Duration::from_secs(i * 6);
            b.tick(at, 1, false, None);
            assert!(matches!(cmd.try_recv().unwrap(),Command::Ack(id) if id=="one"));
            reply
                .send(if i == 0 {
                    ResultLine::Failed
                } else {
                    ResultLine::Acked
                })
                .unwrap();
            assert!(b.tick(at, 1, true, None).is_none());
        }
        for (i, id) in ["one", "two"].into_iter().enumerate() {
            let at = now + Duration::from_secs(12 + 6 * i as u64);
            b.tick(at, 1, true, None);
            assert!(matches!(cmd.try_recv().unwrap(), Command::Poll));
            reply.send(ResultLine::Head(Some(line(id)))).unwrap();
            assert_eq!(b.tick(at, 1, true, None).is_some(), id == "two");
        }
    }
    #[test]
    fn speech_priority_mute_and_delayed_http_invalidate_an_inflight_offer() {
        for why in ["busy", "mute", "stop", "late"] {
            let (mut b, cmd, reply, now) = rig();
            assert!(b.tick(now, 1, false, None).is_none());
            assert!(cmd.try_recv().is_err());
            b.tick(now, 1, true, None);
            assert!(matches!(cmd.try_recv().unwrap(), Command::Poll));
            if why == "busy" {
                b.tick(now, 1, false, Some(2));
            }
            if why == "stop" {
                b.reset();
            }
            reply.send(ResultLine::Head(Some(line("before")))).unwrap();
            let at = if why == "late" {
                now + Duration::from_secs(2)
            } else {
                now
            };
            assert!(
                b.tick(at, if why == "mute" { 2 } else { 1 }, true, None)
                    .is_none(),
                "{why}"
            );
            if matches!(why, "mute" | "stop") {
                assert!(b.fence);
            }
        }
    }
    #[test]
    fn partial_playout_does_not_ack() {
        let (mut b, cmd, _, now) = rig();
        b.started(4, "one".into());
        b.finished(4, false);
        b.tick(now, 1, true, None);
        assert!(!matches!(cmd.try_recv(), Ok(Command::Ack(_))));
    }
    #[test]
    fn malformed_cursor_duplicate_and_unbounded_speech_are_rejected() {
        let item = json!({"id":"x","at":1800000000,"chars":4,"text":"Done"});
        assert!(parse(json!({"unheard":[item],"cursor":"x"})).is_some());
        for x in [
            json!({"unheard":[]}),
            json!({"unheard":[item],"cursor":"z"}),
            json!({"unheard":[item,item],"cursor":"x"}),
            json!({"unheard":[],"cursor":""}),
        ] {
            assert!(parse(x).is_none());
        }
        for words in ["", "  ", "ok\nnext", "<speak>", "\u{0}"] {
            assert!(!valid(words));
        }
        assert!(!valid(&"a".repeat(241)));
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn fence_only_the_snapshot_then_ack_only_the_new_head() {
        run_race(false, false).await;
    }
    #[tokio::test]
    async fn lost_fence_response_preserves_new_arrival() {
        run_race(true, false).await;
    }
    #[tokio::test]
    async fn failed_readback_preserves_new_arrival() {
        run_race(false, true).await;
    }
    async fn run_race(lost: bool, invalid: bool) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let http = tokio::spawn(async move {
            let queue = |id: &str| json!({"cursor":id,"unheard":[{"id":id,"at":1800000000,"chars":4,"text":"Done"}]});
            let ready = json!({"engine":"claude","ready":{"claude":true}});
            let mut steps = vec![
                ("GET /health", None, ready.clone()),
                ("GET /events", None, queue("stale")),
                (
                    "POST /events/fence",
                    Some(json!({"through":"stale"})),
                    if lost {
                        Value::Null
                    } else {
                        json!({"fenced":true})
                    },
                ),
            ];
            if invalid {
                steps.push(("GET /events", None, json!({})));
            }
            if invalid || lost {
                steps.push(("GET /health", None, ready.clone()));
            }
            steps.extend([
                ("GET /events", None, queue("fresh")),
                ("GET /health", None, ready),
                ("GET /events", None, queue("fresh")),
                (
                    "POST /events/ack",
                    Some(json!({"id":"fresh"})),
                    json!({"acked":true}),
                ),
                (
                    "GET /health",
                    None,
                    json!({"engine":null,"ready":{"claude":true}}),
                ),
            ]);
            for (route, body, response) in steps {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                let expected = body.map(|v| v.to_string()).unwrap_or_default();
                while !data.windows(4).any(|s| s == b"\r\n\r\n")
                    || !data.ends_with(expected.as_bytes())
                {
                    assert!(data.len() < 8192 && socket.read_buf(&mut data).await.unwrap() > 0);
                }
                assert!(data.starts_with(format!("{route} HTTP/").as_bytes()));
                if response.is_null() {
                    continue;
                }
                let bytes = response.to_string();
                socket.write_all(format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{bytes}",bytes.len()).as_bytes()).await.unwrap();
            }
        });
        let mut local = Local {
            boundary: None,
            client: reqwest::Client::builder()
                .tls_backend_preconfigured(crate::second_provider::net::tls().unwrap())
                .no_proxy()
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap(),
            base,
        };
        if lost || invalid {
            assert!(local.run(Command::Fence(1)).await.is_none());
        }
        assert!(matches!(
            local.run(Command::Fence(1)).await,
            Some(ResultLine::Fenced)
        ));
        let Some(ResultLine::Head(Some(item))) = local.run(Command::Poll).await else {
            panic!("no new event")
        };
        assert_eq!(item.id, "fresh");
        assert!(matches!(
            local.run(Command::Ack(item.id)).await,
            Some(ResultLine::Acked)
        ));
        assert!(matches!(
            local.run(Command::Poll).await,
            Some(ResultLine::Inactive)
        ));
        http.await.unwrap();
    }
}
