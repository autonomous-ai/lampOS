//! Optional conversation-window addressedness, with a fixed speech-end deadline.
//! Only an exact final-text `room` verdict may hold a window admission.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    task::{AbortHandle, JoinHandle},
    time::Instant,
};

pub const ENVIRONMENT: &str = "LAMP_WINDOW_WORDS";
pub const HELD: &str = "window line addressed to the room (LAMP_WINDOW_WORDS)";
pub const DEADLINE: Duration = Duration::from_secs(1);
pub const PROMPT: &str = include_str!("window_words/prompt.txt");
/// Last forwarded microphone packet, before the coordinator's End. Using
/// this earlier boundary includes queue/endpoint delay without a new wire field.
pub(crate) fn captured_end(captured_us: u64, now_us: u64) -> Option<Instant> {
    if captured_us == 0 || captured_us > now_us {
        return None;
    }
    Instant::now().checked_sub(Duration::from_micros(now_us - captured_us))
}
pub(crate) const TEXT_BYTES: usize = 4096;
const HISTORY_BYTES: usize = 32768;
const HISTORY_LINES: usize = 64;
const RETAIN: Duration = Duration::from_secs(20);
pub type Judge =
    Arc<dyn Fn(Value) -> Pin<Box<dyn Future<Output = Option<Verdict>> + Send>> + Send + Sync>;
pub(crate) type Candidate = Arc<dyn Fn(u64, (u64, u64), &str) -> bool + Send + Sync>;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Lamp,
    Room,
    Unknown,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    verdict: Verdict,
}
/// Malformed, extra-field and non-closed replies never hold a line.
pub fn decode(text: &str) -> Verdict {
    if text.len() > 128 {
        return Verdict::Unknown;
    }
    serde_json::from_str::<Reply>(text).map_or(Verdict::Unknown, |reply| reply.verdict)
}
#[derive(Clone, Serialize)]
struct Line {
    role: &'static str,
    text: String,
}
struct Receipt {
    request: u64,
    text: String,
    verdict: Verdict,
}
#[derive(Default)]
struct State {
    epoch: u64,
    last_request: u64,
    sequence: u64,
    history: VecDeque<Line>,
    receipts: VecDeque<Receipt>,
    until: Option<Instant>,
    job: Option<AbortHandle>,
    last_human: Option<u64>,
    forgot: Option<crate::bus_out::ForgotIn>,
}
impl State {
    fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.sequence = self.sequence.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.history.clear();
        self.receipts.clear();
        self.until = None;
        self.last_human = None;
    }
    fn expire(&mut self) {
        if self.until.is_some_and(|until| Instant::now() >= until) {
            self.clear();
        }
    }
    fn append(&mut self, role: &'static str, text: &str) {
        if text.is_empty() || text.len() > TEXT_BYTES {
            return;
        }
        self.history.push_back(Line {
            role,
            text: text.to_owned(),
        });
        while self.history.len() > HISTORY_LINES
            || self
                .history
                .iter()
                .map(|line| line.text.len())
                .sum::<usize>()
                > HISTORY_BYTES
        {
            self.history.pop_front();
        }
        self.until.get_or_insert_with(|| Instant::now() + RETAIN);
    }
}
impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
    }
}
#[derive(Clone)]
pub(crate) struct Window {
    state: Arc<Mutex<State>>,
    judge: Judge,
    candidate: Candidate,
}
#[derive(Clone, Copy)]
pub(crate) struct Token {
    request: u64,
    epoch: u64,
}
pub(crate) struct Pending {
    request: u64,
    text: String,
    sequence: u64,
    task: JoinHandle<Verdict>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Window {
    pub(crate) fn token(&self, request: u64) -> Token {
        Token {
            request,
            epoch: self.state.lock().map_or(u64::MAX, |mut state| {
                state.expire();
                if request > state.last_request {
                    state.last_request = request;
                    state.sequence = state.sequence.wrapping_add(1);
                    if let Some(job) = state.job.take() {
                        job.abort();
                    }
                }
                state.epoch
            }),
        }
    }
    /// Retirement also happens after a completed answer. Cancel its work,
    /// but retain the conversation; explicit stops clear it separately.
    pub(crate) fn retire_through(&self, through: u64) {
        if let Ok(mut state) = self.state.lock()
            && state.last_request <= through
        {
            state.epoch = state.epoch.wrapping_add(1);
            state.sequence = state.sequence.wrapping_add(1);
            if let Some(job) = state.job.take() {
                job.abort();
            }
            state.receipts.clear();
            state.last_human = None;
        }
    }
    fn current(&self, token: Token) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| state.epoch == token.epoch)
    }
    pub(crate) fn new(judge: Judge, candidate: Candidate) -> Self {
        Self {
            state: Arc::new(Mutex::new(State::default())),
            judge,
            candidate,
        }
    }
    pub(crate) fn forgetting_on(self, root: Option<&std::path::Path>) -> Self {
        if let Ok(mut state) = self.state.lock() {
            state.forgot = root
                .and_then(|root| lamp_bus::Bus::new(root).ok())
                .and_then(|bus| crate::bus_out::ForgotIn::on(&bus).ok());
        }
        self
    }
    pub(crate) fn clear(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.clear();
        }
    }
    pub(crate) fn tick(&self, now_us: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.expire();
            let forgot = state
                .forgot
                .as_mut()
                .is_some_and(|forgot| !forgot.forgotten(now_us).is_empty());
            if forgot {
                state.clear();
            }
        }
    }
    pub(crate) fn words_until(&self, until_us: u64, now_us: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.expire();
            let expires_us = until_us.saturating_add(RETAIN.as_micros() as u64);
            if expires_us <= now_us {
                state.clear();
            } else {
                state.until = Some(Instant::now() + Duration::from_micros(expires_us - now_us));
            }
        }
    }
    /// Retain only admitted speech or a line eligible for judgment inside
    /// the current window. Ignored idle room talk never becomes later context.
    pub(crate) fn heard_if_eligible(
        &self,
        token: Token,
        text: &str,
        sound: (u64, u64),
        admitted: bool,
    ) {
        // The candidate reads Heeding; never call it while holding State.
        if admitted || (self.candidate)(token.request, sound, text) {
            self.heard(token, text);
        }
    }
    fn heard(&self, token: Token, text: &str) {
        if !self.current(token) {
            return;
        }
        let request = token.request;
        if let Ok(mut state) = self.state.lock() {
            state.expire();
            if state.epoch != token.epoch
                || request < state.last_request
                || state.last_human.is_some_and(|last| last > request)
            {
                return;
            }
            if state.last_human != Some(request) {
                state.append("human", text);
                state.last_human = Some(request);
            }
        }
    }
    /// Only complete pieces actually handed to the speaker are kept.
    pub(crate) fn said(&self, request: u64, text: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.expire();
            if state.last_human == Some(request) {
                state.append("lamp", text);
            }
        }
    }
    pub(crate) fn prepare(
        &self,
        token: Token,
        text: &str,
        ended: Instant,
        sound: (u64, u64),
    ) -> Option<Pending> {
        if !self.current(token) {
            return None;
        }
        let request = token.request;
        if text.trim().is_empty()
            || text.len() > TEXT_BYTES
            || Instant::now() >= ended + DEADLINE
            || !(self.candidate)(request, sound, text)
        {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        state.expire();
        if state.epoch != token.epoch || request < state.last_request {
            return None;
        }
        state.last_request = request;
        if let Some(job) = state.job.take() {
            job.abort();
        }
        state.sequence = state.sequence.wrapping_add(1);
        let sequence = state.sequence;
        let input = json!({"conversation": state.history, "current_line": text});
        let judge = self.judge.clone();
        let task = tokio::spawn(async move {
            tokio::time::timeout_at(ended + DEADLINE, judge(input))
                .await
                .ok()
                .flatten()
                .unwrap_or(Verdict::Unknown)
        });
        state.job = Some(task.abort_handle());
        Some(Pending {
            request,
            text: text.to_owned(),
            sequence,
            task,
        })
    }
    /// A changed transcript gets a new ask, never a new deadline.
    pub(crate) async fn resolve(
        &self,
        token: Token,
        text: &str,
        ended: Instant,
        sound: (u64, u64),
        pending: Option<Pending>,
    ) {
        if !self.current(token) {
            return;
        }
        let request = token.request;
        let mut pending = pending.filter(|p| p.request == request && p.text == text);
        if !(self.candidate)(request, sound, text) {
            return;
        }
        if pending.is_none() {
            pending = self.prepare(token, text, ended, sound);
        }
        let Some(mut pending) = pending else {
            return;
        };
        let verdict = tokio::time::timeout_at(ended + DEADLINE, &mut pending.task)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or(Verdict::Unknown);
        if let Ok(mut state) = self.state.lock() {
            state.expire();
            if state.sequence != pending.sequence || state.epoch != token.epoch {
                return;
            }
            state.job = None;
            // A callback that completes after the bound cannot hold even if its
            // completion and the timeout become runnable on the same tick.
            let verdict = if Instant::now() > ended + DEADLINE {
                Verdict::Unknown
            } else {
                verdict
            };
            state.receipts.push_back(Receipt {
                request,
                text: text.to_owned(),
                verdict,
            });
            while state.receipts.len() > 4 {
                state.receipts.pop_front();
            }
            eprintln!(
                "lamp-voice: request {request} window words: {:?}, {} ms after last forwarded packet (LAMP_WINDOW_WORDS)",
                verdict,
                ended.elapsed().as_millis()
            );
        }
    }
    pub(crate) fn room(&self, request: u64, text: &str) -> bool {
        self.state.lock().is_ok_and(|mut state| {
            state.expire();
            state
                .receipts
                .iter()
                .any(|r| r.request == request && r.text == text && r.verdict == Verdict::Room)
        })
    }
}

/// Reuse the lamp's maintained streaming chat transport, with no tools,
/// reasoning, retries or unbounded model output.
pub fn judge_at(base: &str, model: &str, key: &str) -> crate::second_provider::net::Result<Judge> {
    use crate::second_provider::net::{Chat, ChatEvent, Message};
    let chat = Arc::new(Chat::window_words_at(base, model, key)?);
    Ok(Arc::new(move |input| {
        let chat = chat.clone();
        Box::pin(async move {
            let messages = [Message::system(PROMPT), Message::user(input.to_string())];
            let Ok(mut stream) = chat.send(&messages).await else {
                return None;
            };
            let mut text = String::new();
            loop {
                match stream.next().await {
                    Ok(Some(ChatEvent::Text(piece))) if text.len() + piece.len() <= 128 => {
                        text.push_str(&piece)
                    }
                    Ok(Some(ChatEvent::Done)) if !stream.stopped_at_length() => {
                        return serde_json::from_str::<Reply>(&text)
                            .ok()
                            .map(|reply| reply.verdict);
                    }
                    _ => return None,
                }
            }
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn repeated_quiet_notifications_never_extend_the_original_expiry() {
        let w = window(Duration::ZERO, Verdict::Room);
        w.heard(w.token(1), "Scripted line");
        w.words_until(1_000_000, 1_000_000);
        for elapsed in 1..=21 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            w.words_until(1_000_000, 1_000_000 + elapsed * 1_000_000);
            assert_eq!(w.state.lock().unwrap().history.is_empty(), elapsed >= 20);
        }
    }
    #[tokio::test(start_paused = true)]
    async fn queued_or_invalid_capture_time_cannot_gain_judging_time() {
        let now = Instant::now();
        assert_eq!(
            captured_end(1_000_000, 1_300_000),
            now.checked_sub(Duration::from_millis(300))
        );
        assert!(captured_end(0, 1_000_000).is_none());
        assert!(captured_end(2_000_000, 1_000_000).is_none());
    }
    #[tokio::test]
    async fn memory_bus_forget_revokes_context_receipts_and_old_tokens() {
        let root = std::path::PathBuf::from(format!("/tmp/lww-forget-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let w = window(Duration::ZERO, Verdict::Room).forgetting_on(Some(&root));
        let token = w.token(1);
        w.heard(token, "Scripted line");
        w.resolve(token, "Room talk", Instant::now(), (1, 2), None)
            .await;
        let mut other = bus
            .publisher_declared(
                lamp_msgs::MemoryForgot::TOPIC,
                &lamp_msgs::MemoryForgot::declaration(),
                "eyes",
            )
            .unwrap();
        let mut memory = bus
            .publisher_declared(
                lamp_msgs::MemoryForgot::TOPIC,
                &lamp_msgs::MemoryForgot::declaration(),
                "memory",
            )
            .unwrap();
        other
            .publish_json(1, &lamp_msgs::MemoryForgot { person: None })
            .unwrap();
        w.tick(1_000_000);
        assert!(w.room(1, "Room talk"));
        memory
            .publish_json(2, &lamp_msgs::MemoryForgot { person: None })
            .unwrap();
        w.tick(1_500_000);
        assert!(!w.room(1, "Room talk"));
        assert!(w.state.lock().unwrap().history.is_empty());
        assert!(
            w.prepare(token, "Room talk", Instant::now(), (1, 2))
                .is_none()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[tokio::test]
    async fn transport_sends_only_bounded_judgment_and_rejects_unusable_replies() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (reply, finish, expected) in [
            (r#"{"verdict":"room"}"#, "stop", Some(Verdict::Room)),
            (r#"{"verdict":"unknown"}"#, "stop", Some(Verdict::Unknown)),
            (r#"{"verdict":"room","why":"extra"}"#, "stop", None),
            (r#"{"verdict":"room"}"#, "length", None),
            ("not JSON", "stop", None),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                let body = loop {
                    let mut chunk = [0; 4096];
                    let n = socket.read(&mut chunk).await.unwrap();
                    assert!(n > 0 && bytes.len() < 8192);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&bytes[..end]);
                        assert!(head.starts_with("POST /v1/chat/completions HTTP/1.1"));
                        let length: usize = head
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse().unwrap())
                            })
                            .unwrap();
                        if bytes.len() >= end + 4 + length {
                            break serde_json::from_slice::<Value>(
                                &bytes[end + 4..end + 4 + length],
                            )
                            .unwrap();
                        }
                    }
                };
                assert!(body.get("tools").is_none());
                assert_eq!(body["max_tokens"], 32);
                assert_eq!(body["temperature"], 0);
                assert_eq!(body["response_format"]["type"], "json_object");
                assert_eq!(body["messages"].as_array().unwrap().len(), 2);
                let input: Value =
                    serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
                assert_eq!(
                    input,
                    json!({"conversation":[],"current_line":"Scripted room talk"})
                );
                let event = json!({"choices":[{"delta":{"content":reply},"finish_reason":finish}]});
                let response = format!("data: {event}\n\ndata: [DONE]\n\n");
                socket.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{response}",response.len()).as_bytes()).await.unwrap();
            });
            let judge = judge_at(&format!("http://{address}/v1"), "test", "test-only").unwrap();
            assert_eq!(
                tokio::time::timeout(
                    Duration::from_secs(5),
                    judge(json!({"conversation":[],"current_line":"Scripted room talk"}))
                )
                .await
                .unwrap(),
                expected
            );
            server.await.unwrap();
        }
    }
    fn window(delay: Duration, verdict: Verdict) -> Window {
        Window::new(
            Arc::new(move |_| {
                Box::pin(async move {
                    tokio::time::sleep(delay).await;
                    Some(verdict)
                })
            }),
            Arc::new(|_, _, _| true),
        )
    }
    #[test]
    fn malformed_and_extra_fields_never_hold() {
        for text in [
            "room",
            "{}",
            r#"{"verdict":"room","why":"x"}"#,
            r#"{"verdict":"ROOM"}"#,
            r#"{"verdict":"room","verdict":"lamp"}"#,
        ] {
            assert_eq!(decode(text), Verdict::Unknown);
        }
        assert_eq!(decode(r#"{"verdict":"room"}"#), Verdict::Room);
    }
    #[tokio::test(start_paused = true)]
    async fn exact_early_words_arrive_before_the_final_and_wrong_requests_never_hold() {
        let w = window(Duration::from_millis(600), Verdict::Room);
        let end = Instant::now();
        let pending = w.prepare(w.token(1), "Room talk", end, (1, 2));
        tokio::time::sleep(Duration::from_millis(800)).await;
        w.resolve(w.token(1), "Room talk", end, (1, 2), pending)
            .await;
        assert!(w.room(1, "Room talk"));
        assert!(!w.room(2, "Room talk"));
        assert!(!w.room(1, "And tomorrow?"));
        assert_eq!(end.elapsed(), Duration::from_millis(800));
    }
    #[tokio::test(start_paused = true)]
    async fn revised_words_cannot_reuse_a_room_verdict_or_extend_the_deadline() {
        let w = window(Duration::from_millis(600), Verdict::Room);
        let end = Instant::now();
        let pending = w.prepare(w.token(1), "Room talk", end, (1, 2));
        tokio::time::sleep(Duration::from_millis(800)).await;
        w.resolve(w.token(1), "Actually Lamp, help", end, (1, 2), pending)
            .await;
        assert!(!w.room(1, "Actually Lamp, help"));
        assert!(!w.room(1, "Room talk"));
        assert_eq!(end.elapsed(), DEADLINE);
    }
    #[tokio::test(start_paused = true)]
    async fn late_unknown_and_final_words_after_the_deadline_preserve_admission() {
        for (delay, verdict) in [
            (Duration::from_secs(2), Verdict::Room),
            (Duration::ZERO, Verdict::Unknown),
            (Duration::ZERO, Verdict::Lamp),
        ] {
            let w = window(delay, verdict);
            let end = Instant::now();
            w.resolve(w.token(1), "And tomorrow?", end, (1, 2), None)
                .await;
            assert!(!w.room(1, "And tomorrow?"));
            assert!(end.elapsed() <= DEADLINE);
        }
        let w = window(Duration::ZERO, Verdict::Room);
        let end = Instant::now();
        tokio::time::sleep(Duration::from_secs(2)).await;
        w.resolve(w.token(1), "Room talk", end, (1, 2), None).await;
        assert!(!w.room(1, "Room talk"));
    }
    #[tokio::test(start_paused = true)]
    async fn clear_and_newer_request_revoke_inflight_decisions() {
        for newer in [false, true] {
            let w = window(Duration::from_millis(500), Verdict::Room);
            let end = Instant::now();
            let token = w.token(1);
            let first = w.prepare(token, "Room talk", end, (1, 2));
            if newer {
                let _new = w.token(2);
            } else {
                w.clear();
            }
            w.resolve(token, "Room talk", end, (1, 2), first).await;
            assert!(!w.room(1, "Room talk"));
        }
    }
    #[tokio::test(start_paused = true)]
    async fn retirement_cancels_old_stt_but_keeps_a_completed_conversation() {
        let w = window(Duration::ZERO, Verdict::Room);
        let token = w.token(1);
        w.heard(token, "What is six plus one?");
        w.said(1, "Seven.");
        w.retire_through(1);
        w.heard(token, "Late old transcript");
        w.said(1, "Late old answer");
        assert!(
            w.prepare(token, "Old line", Instant::now(), (1, 2))
                .is_none()
        );
        assert_eq!(w.state.lock().unwrap().history.len(), 2);
        w.heard(w.token(2), "And six plus two?");
        assert_eq!(w.state.lock().unwrap().history.len(), 3);
        w.clear();
        assert!(w.state.lock().unwrap().history.is_empty());
    }
    #[tokio::test(start_paused = true)]
    async fn retained_words_and_receipts_are_bounded_and_expire() {
        let w = window(Duration::ZERO, Verdict::Room);
        for i in 1..100 {
            w.heard(w.token(i), &"x".repeat(1000));
        }
        assert!(w.state.lock().unwrap().history.len() <= HISTORY_LINES);
        assert!(
            w.state
                .lock()
                .unwrap()
                .history
                .iter()
                .map(|l| l.text.len())
                .sum::<usize>()
                <= HISTORY_BYTES
        );
        let end = Instant::now();
        w.resolve(w.token(100), "Room talk", end, (1, 2), None)
            .await;
        assert!(w.room(100, "Room talk"));
        tokio::time::sleep(RETAIN).await;
        w.tick(30_000_000);
        assert!(!w.room(100, "Room talk"));
        assert!(w.state.lock().unwrap().history.is_empty());
    }
    #[tokio::test]
    async fn ineligible_calls_never_start_the_model() {
        let w = Window::new(
            Arc::new(|_| panic!("must not ask")),
            Arc::new(|_, _, _| false),
        );
        assert!(
            w.prepare(w.token(1), "Hey Lamp", Instant::now(), (1, 2))
                .is_none()
        );
        w.resolve(w.token(1), "Hey Lamp", Instant::now(), (1, 2), None)
            .await;
    }
}
