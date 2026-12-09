//! One hop (`LAMP_VOICE_ONE_HOP=on`, off unless set, in no product unit):
//! one socket per voice line between the lamp and the relay, which hears the
//! line, asks the chat and makes the answer's speech itself, so the line's
//! sound goes up once and the answer's words and sound come down once,
//! instead of three connections each way (speech to text, chat, and a new
//! speech request per sentence). Only the transport changes: the lamp still
//! decides the line's end, runs its call rules and checks on the words, and
//! builds every chat request; the relay asks the services with exactly what
//! the lamp would have sent them. The wire is version 1, in
//! `docs/second-voice.md` ("One hop").
//!
//! Up, on one socket opened as the line begins (`<listening base>/ws/voice/one-hop`,
//! the listening socket's key and header):
//! - `config` first: `{"type":"config","v":1,"stt":{"query":…}}`, the query
//!   the lamp's own listening socket would have asked with;
//! - the line's audio as binary frames, and speech to text's own messages
//!   (`KeepAlive`, `Finalize`, `ForceEndTurn`, `CloseStream`) as they are;
//! - `go` once the line is answered, with the exact chat request, the voice
//!   and how many words the first piece may be; `tool_result` with the
//!   exact request of each round after a call; `cancel`.
//!
//! Down: speech to text's events as they are, `stt_closed` when its side
//! ends; each round's `chat_head` (the chat's status), `chat` (each
//! server-sent event's payload, as written) and `chat_end`; and the
//! answer's speech as `segment` (a piece of its words, announced before
//! the chat event that completed it), binary audio frames (the segment's
//! number, 4 bytes little-endian, then 24 kHz mono 16-bit PCM) and
//! `segment_end`.
//!
//! The lamp says a piece in the relay's audio only when its words are
//! whole segments the relay made, in order; any other piece (a fixed line,
//! words the lamp reshaped or held) is asked of the voice as before, and
//! segments the lamp never says are let go. Nothing here carries a key, a
//! URL or a word into the journal.
use super::{CONNECT, Error, Result, STALL, openai_base, tls};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};
use tokio_tungstenite::{
    Connector, connect_async_tls_with_config,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::HeaderValue,
        protocol::{CloseFrame, WebSocketConfig, frame::coding::CloseCode},
    },
};

/// `on` only; off unless set, and in no product unit.
pub const ENVIRONMENT: &str = "LAMP_VOICE_ONE_HOP";

/// Whether the unit's environment turns one hop on: `on`, and nothing else.
pub fn on() -> bool {
    on_for(std::env::var(ENVIRONMENT).ok().as_deref())
}

fn on_for(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The wire's version, said in `config`.
pub(crate) const VERSION: u32 = 1;
/// The one-hop socket's path under the listening base.
const PATH: &str = "ws/voice/one-hop";
/// Frames waiting to be written: about 8 s of a line's 20 ms blocks.
const OUT_QUEUE: usize = 400;
const MAX_MESSAGE: usize = 1 << 20;
/// A ping when nothing else went for this long, so nothing on the way
/// takes a quiet socket (a parked line, a long answer's speech) for dead.
const PING_AFTER: Duration = Duration::from_secs(20);
/// How long a piece waits for its first audio from the relay before it is
/// asked of the voice as before: the speech socket's bound, about twice a
/// kept HTTP connection's first audio.
pub(crate) const FIRST_AUDIO_WITHIN: Duration = super::tts::SOCKET_FIRST_AUDIO_WITHIN;
/// The most of a refusal's answer kept, as over HTTP.
const HEAD_BYTES: usize = super::REFUSAL_BYTES;
/// The most segments one socket keeps; past it the relay's are let go.
const MOST_SEGMENTS: usize = 512;
// About 22 seconds of 24 kHz mono PCM, across every waiting piece.
const PCM_BUDGET: usize = 1 << 20;
const CHUNK_BUDGET: usize = 1024;
const CANCEL_WITHIN: Duration = Duration::from_millis(50);

/// The one-hop socket's URL under the listening `base_url`: the relay's
/// listening base made a websocket one, as the speech-to-text socket's is.
pub(crate) fn url(base_url: &str) -> Result<reqwest::Url> {
    let base = openai_base(base_url)
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let url = reqwest::Url::parse(&format!("{base}/{PATH}")).map_err(|_| Error::Url)?;
    secure(url)
}

/// `wss` only; `ws` in tests, or to a loopback address
/// `LAMP_VOICE_LOOPBACK_SERVICES=on` allows, as the listening socket's.
fn secure(url: reqwest::Url) -> Result<reqwest::Url> {
    match url.scheme() {
        "wss" => Ok(url),
        "ws" if cfg!(test)
            || (crate::second_config::loopback_services_on()
                && crate::second_config::is_loopback_literal(url.as_str())) =>
        {
            Ok(url)
        }
        _ => Err(Error::Url),
    }
}

/// Words as a piece and a segment are compared: their letters and digits
/// alone, in lower case, so spacing, punctuation and a list marker the lamp
/// took out never part a piece from the relay's words; a tag, a number or a
/// word the lamp changed does.
pub(crate) fn key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The first run of whole segments from `cursor` whose words together are
/// `want` ([`key`]), as `(first, last)`; segments before the first are the
/// lamp's to let go. `None` when no run is: the piece is not the relay's.
fn find(segments: &[Segment], cursor: usize, want: &str) -> Option<(usize, usize)> {
    if want.is_empty() {
        return None;
    }
    for first in cursor..segments.len() {
        let mut got = String::new();
        for (last, segment) in segments.iter().enumerate().skip(first) {
            got.push_str(&segment.key);
            if got == want {
                return Some((first, last));
            }
            if !want.starts_with(&got) {
                break;
            }
        }
    }
    None
}

/// A piece of the answer the relay is saying.
#[derive(Debug, Default)]
struct Segment {
    /// Its number on the wire.
    seg: u32,
    key: String,
    /// Its audio as it came, each chunk taken once by the piece saying it.
    chunks: std::collections::VecDeque<Vec<u8>>,
    /// Its end: `Ok` whole, `Err` with the relay's status (0 when none).
    end: Option<std::result::Result<(), u16>>,
    /// No piece of the lamp's says it: its audio is not kept.
    let_go: bool,
}

/// A round's status as the relay told it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Head {
    pub status: u16,
    /// The share of the lamp's day used (`crate::day_shed::HEADER`).
    pub day_used: Option<String>,
    pub retry_after: Option<u64>,
    /// A refusal's answer, at most [`HEAD_BYTES`].
    pub body: Vec<u8>,
}

/// A round asked on the socket: its head, then its events.
pub(crate) struct Round {
    pub head: oneshot::Receiver<Head>,
    pub carried: mpsc::UnboundedReceiver<super::Carried>,
}

/// Where a round's answer goes as it comes: its head, then its events.
struct RoundSink {
    head: Option<oneshot::Sender<Head>>,
    carried: mpsc::UnboundedSender<super::Carried>,
    /// Its `[DONE]` came: the lamp may ask the next round, whose answer the
    /// relay sends only after this one's `chat_end`.
    done: bool,
}

#[derive(Default)]
struct State {
    /// Speech to text's events for the line's stream, until its side ends.
    stt: Option<mpsc::UnboundedSender<Message>>,
    /// The rounds asked and not yet ended, in order: the first is the one
    /// being answered.
    rounds: std::collections::VecDeque<RoundSink>,
    /// How many rounds were asked.
    asked: u32,
    segments: Vec<Segment>,
    pcm_bytes: usize,
    pcm_chunks: usize,
    /// Segments before it are said or let go.
    cursor: usize,
    /// Why the socket ended; it takes nothing after.
    ended: Option<&'static str>,
}

impl State {
    fn release(&mut self, at: usize) {
        let segment = &mut self.segments[at];
        segment.let_go = true;
        let chunks = std::mem::take(&mut segment.chunks);
        self.pcm_chunks -= chunks.len();
        self.pcm_bytes -= chunks.iter().map(Vec::len).sum::<usize>();
    }
}

/// One line's socket to the relay.
pub(crate) struct Hop {
    out: mpsc::Sender<Message>,
    state: Arc<Mutex<State>>,
    /// Bumped at each segment, audio and end, for the pieces waiting.
    changed: watch::Sender<u64>,
    stopping: watch::Sender<bool>,
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
}

impl Hop {
    /// The socket at `url`, signed with the relay's `key` as the listening
    /// socket is, told `config` with `query`, the listening's own.
    pub(crate) async fn open(url: &reqwest::Url, key: &str, query: &str) -> Result<Self> {
        let mut request = url.as_str().into_client_request().map_err(|_| Error::Url)?;
        let mut auth =
            HeaderValue::from_str(&format!("Token {key}")).map_err(|_| Error::Protocol("key"))?;
        auth.set_sensitive(true);
        request.headers_mut().insert("authorization", auth);
        let (socket, _) = tokio::time::timeout(
            CONNECT,
            connect_async_tls_with_config(
                request,
                Some(socket_config()),
                true,
                Some(Connector::Rustls(Arc::new(tls()?))),
            ),
        )
        .await
        .map_err(|_| Error::Timeout("one-hop connect"))?
        .map_err(|error| match error {
            tokio_tungstenite::tungstenite::Error::Http(response) => {
                Error::Status(response.status().as_u16())
            }
            _ => Error::Transport("one-hop connect"),
        })?;
        Ok(Self::on(socket, query))
    }

    /// [`Self::open`] on a socket already made, for tests too.
    pub(crate) fn on<S>(socket: tokio_tungstenite::WebSocketStream<S>, query: &str) -> Self
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static,
    {
        let (write, read) = socket.split();
        let (out, queued) = mpsc::channel(OUT_QUEUE);
        let state = Arc::new(Mutex::new(State::default()));
        let (changed, _) = watch::channel(0);
        let config = json!({"type": "config", "v": VERSION, "stt": {"query": query}});
        // First in the queue, so first on the wire.
        let _ = out.try_send(Message::text(config.to_string()));
        let (stopping, stop) = watch::channel(false);
        let writer = tokio::spawn(write_all(
            write,
            queued,
            state.clone(),
            changed.clone(),
            stop,
        ));
        let reader = {
            let (state, changed, stopping) = (state.clone(), changed.clone(), stopping.clone());
            tokio::spawn(async move {
                read_all(read, state, changed).await;
                stopping.send_replace(true);
            })
        };
        Self {
            out,
            state,
            changed,
            reader,
            writer,
            stopping,
        }
    }

    /// Whether it still carries anything: not once it ended.
    pub(crate) fn alive(&self) -> bool {
        self.state.lock().is_ok_and(|state| state.ended.is_none()) && !self.writer.is_finished()
    }

    /// Why it ended, once it has, for the journal.
    pub(crate) fn ended(&self) -> Option<&'static str> {
        self.state.lock().ok().and_then(|state| state.ended)
    }

    /// The line's speech to text on this socket: a stream the lamp reads as
    /// it reads the service's own socket, Flux's when `on_flux`, its frames
    /// carried both ways ([`bridge`]).
    pub(crate) async fn line(&self, on_flux: bool) -> Result<super::SttStream> {
        let (events, heard) = mpsc::unbounded_channel();
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("one-hop state"))?;
            if state.ended.is_some() || state.stt.is_some() {
                return Err(Error::Transport("one-hop socket"));
            }
            state.stt = Some(events);
        }
        let (near, far) = tokio::io::duplex(64 << 10);
        let (stream, carried) = tokio::join!(
            tokio_tungstenite::client_async_with_config(
                "ws://one-hop.invalid/listen",
                near,
                Some(socket_config())
            ),
            tokio_tungstenite::accept_async_with_config(far, Some(socket_config())),
        );
        let (stream, _) = stream.map_err(|_| Error::Protocol("one-hop line"))?;
        let carried = carried.map_err(|_| Error::Protocol("one-hop line"))?;
        tokio::spawn(bridge(carried, heard, self.out.clone()));
        Ok(super::SttStream::over(stream, on_flux))
    }

    /// The answer's first round: `body` as the chat is asked it, `voice`
    /// (its id and model) for the relay's speech, `first_words` as the
    /// lamp's first piece waits for (0: a clause or a sentence).
    pub(crate) fn go(
        &self,
        request: u64,
        body: &Value,
        voice: Option<&(String, String)>,
        first_words: usize,
    ) -> Result<Round> {
        let mut frame = json!({
            "type": "go",
            "request": request,
            "body": body,
            "first_words": first_words,
        });
        if let Some((voice, model)) = voice {
            frame["tts"] = json!({
                "voice_id": voice,
                "model_id": model,
                // As a piece over HTTP is asked (`tts::request`): absent, the
                // voice's stored speed applies.
                "voice_settings": {"speed": 1.0},
            });
        }
        self.round(frame, true)
    }

    /// A round after the last one's calls: `body` as the chat is asked it.
    pub(crate) fn tool_result(&self, body: &Value) -> Result<Round> {
        self.round(json!({"type": "tool_result", "body": body}), false)
    }

    fn round(&self, frame: Value, first: bool) -> Result<Round> {
        let (head, heard) = oneshot::channel();
        let (carry, carried) = mpsc::unbounded_channel();
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("one-hop state"))?;
        if state.ended.is_some() {
            return Err(Error::Transport("one-hop socket"));
        }
        // The next round only once the last one's answer is whole (its
        // `[DONE]`); its own end may still be on its way.
        if state.rounds.iter().any(|round| !round.done) || (first != (state.asked == 0)) {
            return Err(Error::Protocol("one-hop round"));
        }
        self.out
            .try_send(Message::text(frame.to_string()))
            .map_err(|_| Error::Transport("one-hop socket"))?;
        state.asked += 1;
        state.rounds.push_back(RoundSink {
            head: Some(head),
            carried: carry,
            done: false,
        });
        Ok(Round {
            head: heard,
            carried,
        })
    }

    /// Whether a round's answer is still coming: one asked whose `[DONE]`
    /// has not come.
    #[cfg(test)]
    pub(crate) fn round_open(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| state.rounds.iter().any(|round| !round.done))
    }

    /// The relay's audio for `text`, when its words are the next whole
    /// segments the relay made: the segments before them are let go, and
    /// later pieces look after them. `None` when they are not.
    pub(crate) fn piece(&self, text: &str) -> Option<PieceAudio> {
        let mut state = self.state.lock().ok()?;
        if state.ended == Some("cancelled") {
            return None;
        }
        let cursor = state.cursor;
        let (first, last) = find(&state.segments, cursor, &key(text))?;
        state.cursor = last + 1;
        // What the lamp let go is never read: its audio is dropped, now and
        // as it comes.
        for skipped in cursor..first {
            state.release(skipped);
        }
        Some(PieceAudio {
            state: self.state.clone(),
            changed: self.changed.subscribe(),
            at: first,
            last,
            began: false,
        })
    }

    /// Stop the chat and the speech at once, and end the socket.
    pub(crate) fn cancel(&self) {
        ended(&self.state, &self.changed, "cancelled");
        self.stopping.send_replace(true);
        self.reader.abort();
    }
}

impl Drop for Hop {
    fn drop(&mut self) {
        // A line or answer let go: the relay stops at once; the writer ends
        // the socket once the queue is closed.
        if self.state.lock().is_ok_and(|state| state.ended.is_none()) {
            self.cancel();
        }
        self.reader.abort();
    }
}

fn socket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE))
}

/// The socket ended (`why`): speech to text's side closes, as a service's
/// close, a round in flight ends cut, and every piece waiting is told.
fn ended(state: &Mutex<State>, changed: &watch::Sender<u64>, why: &'static str) {
    if let Ok(mut state) = state.lock() {
        if why == "cancelled" {
            for at in 0..state.segments.len() {
                state.release(at);
            }
            state.ended = Some(why);
        } else if state.ended.is_none() {
            state.ended = Some(why);
        }
        if let Some(stt) = state.stt.take() {
            let _ = stt.send(Message::Close(Some(CloseFrame {
                code: CloseCode::Error,
                reason: "one hop ended".into(),
            })));
        }
        // A round whose head never came hears nothing (its sender gone);
        // one being read ends cut.
        for round in std::mem::take(&mut state.rounds) {
            let _ = round
                .carried
                .send(super::Carried::End(Err(Error::Transport("one-hop socket"))));
        }
    }
    changed.send_modify(|count| *count += 1);
}

/// Write what is queued, a ping when nothing went for a while, and end the
/// socket once the queue closes.
async fn write_all<W>(
    mut write: W,
    mut queued: mpsc::Receiver<Message>,
    state: Arc<Mutex<State>>,
    changed: watch::Sender<u64>,
    mut stop: watch::Receiver<bool>,
) where
    W: futures_util::Sink<Message> + Unpin,
{
    loop {
        let next = tokio::select! {
            biased;
            _ = stop.changed() => break,
            next = tokio::time::timeout(PING_AFTER, queued.recv()) => next,
        };
        let frame = match next {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(_) => Message::Ping(Vec::new().into()),
        };
        let sent = tokio::select! {
            biased;
            // An in-flight write may have handed part of its frame to the
            // transport. Drop the sink instead of flushing it after cancel.
            _ = stop.changed() => return,
            sent = tokio::time::timeout(STALL, write.send(frame)) => sent,
        };
        if !matches!(sent, Ok(Ok(()))) {
            ended(&state, &changed, "the link failed");
            return;
        }
    }
    drop(queued);
    if state.lock().is_ok_and(|s| s.ended == Some("cancelled")) {
        let _ = tokio::time::timeout(
            CANCEL_WITHIN,
            write.send(Message::text(json!({"type":"cancel"}).to_string())),
        )
        .await;
    }
}

/// Read what the relay sends and hand each part to its reader.
async fn read_all<R>(mut read: R, state: Arc<Mutex<State>>, changed: watch::Sender<u64>)
where
    R: futures_util::Stream<
            Item = std::result::Result<Message, tokio_tungstenite::tungstenite::Error>,
        > + Unpin,
{
    let why = loop {
        match read.next().await {
            Some(Ok(Message::Text(text))) => {
                if let Some(why) = heard(&state, &changed, text.as_str()) {
                    break why;
                }
            }
            Some(Ok(Message::Binary(bytes))) => audio(&state, &changed, &bytes),
            Some(Ok(Message::Close(_))) | None => break "the relay closed it",
            Some(Ok(_)) => {}
            Some(Err(_)) => break "the link failed",
        }
    };
    ended(&state, &changed, why);
}

/// One text frame from the relay; why the socket ends, when it does.
fn heard(state: &Mutex<State>, changed: &watch::Sender<u64>, text: &str) -> Option<&'static str> {
    let message: Value = match serde_json::from_str(text) {
        Ok(message) => message,
        // Not one-hop's own: speech to text's, as it came.
        Err(_) => {
            to_stt(state, text);
            return None;
        }
    };
    let Ok(mut held) = state.lock() else {
        return Some("one-hop state");
    };
    if let Some(why) = held.ended {
        return Some(why);
    }
    match message["type"].as_str() {
        Some("stt_closed") => {
            let code = message["code"]
                .as_u64()
                .and_then(|code| u16::try_from(code).ok())
                .unwrap_or(1011);
            let reason: String = message["reason"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(120)
                .collect();
            if let Some(stt) = held.stt.take() {
                let _ = stt.send(Message::Close(Some(CloseFrame {
                    code: code.into(),
                    reason: reason.into(),
                })));
            }
        }
        Some("chat_head") => {
            let head = Head {
                status: message["status"]
                    .as_u64()
                    .and_then(|status| u16::try_from(status).ok())
                    .unwrap_or(0),
                day_used: message
                    .pointer(&format!("/headers/{}", crate::day_shed::HEADER))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                retry_after: message
                    .pointer("/headers/retry-after")
                    .and_then(Value::as_str)
                    .and_then(super::retry_after_seconds),
                body: message["body"]
                    .as_str()
                    .map(|body| body.as_bytes()[..body.len().min(HEAD_BYTES)].to_vec())
                    .unwrap_or_default(),
            };
            if let Some(told) = held.rounds.front_mut().and_then(|round| round.head.take()) {
                let _ = told.send(head);
            }
        }
        Some("chat") => {
            if let (Some(round), Some(data)) = (held.rounds.front_mut(), message["data"].as_str()) {
                round.done |= data == "[DONE]";
                let _ = round.carried.send(super::Carried::Data(data.to_owned()));
            }
        }
        Some("chat_end") => {
            if let Some(round) = held.rounds.pop_front() {
                let end = match message["error"].as_str() {
                    None => Ok(()),
                    Some("timeout") => Err(Error::Timeout("response")),
                    Some(_) => Err(Error::Transport("response")),
                };
                let _ = round.carried.send(super::Carried::End(end));
            }
        }
        Some("segment") => {
            let (Some(seg), Some(words)) = (
                message["seg"]
                    .as_u64()
                    .and_then(|seg| u32::try_from(seg).ok()),
                message["text"].as_str(),
            ) else {
                return Some("the relay sent a segment it did not number");
            };
            if held
                .segments
                .iter()
                .any(|segment| segment.seg == seg && segment.end.is_none())
            {
                return Some("the relay reused a segment number");
            }
            if held.segments.len() < MOST_SEGMENTS {
                held.segments.push(Segment {
                    seg,
                    key: key(words),
                    ..Segment::default()
                });
            }
            drop(held);
            changed.send_modify(|count| *count += 1);
        }
        Some("segment_end") => {
            let seg = message["seg"].as_u64();
            let end = if message["ok"].as_bool() == Some(true) {
                Ok(())
            } else {
                Err(message["status"]
                    .as_u64()
                    .and_then(|status| u16::try_from(status).ok())
                    .unwrap_or(0))
            };
            if let Some(segment) = held
                .segments
                .iter_mut()
                .rev()
                .find(|segment| Some(u64::from(segment.seg)) == seg)
            {
                segment.end = Some(end);
            }
            drop(held);
            changed.send_modify(|count| *count += 1);
        }
        Some("error") => {
            // A code alone, in one case and short, as a refusal's codes are.
            let why = message["why"].as_str().unwrap_or_default();
            if !why.is_empty()
                && why.len() <= 40
                && why.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            {
                eprintln!("lamp-voice second: one hop: the relay refused the socket ({why})");
            } else {
                eprintln!("lamp-voice second: one hop: the relay refused the socket");
            }
            return Some("the relay refused it");
        }
        // Speech to text's own (`Results`, `TurnInfo`, `Metadata`, …).
        _ => {
            drop(held);
            to_stt(state, text);
        }
    }
    None
}

/// Speech to text's event, as it came, for the line's stream.
fn to_stt(state: &Mutex<State>, text: &str) {
    if let Ok(state) = state.lock()
        && let Some(stt) = &state.stt
    {
        let _ = stt.send(Message::text(text));
    }
}

/// A binary frame from the relay: a segment's audio.
fn audio(state: &Mutex<State>, changed: &watch::Sender<u64>, bytes: &[u8]) {
    let Some((number, pcm)) = bytes.split_first_chunk::<4>() else {
        return;
    };
    let seg = u32::from_le_bytes(*number);
    if pcm.is_empty() {
        return;
    }
    let Ok(mut state) = state.lock() else { return };
    if state.ended.is_some() {
        return;
    }
    let Some(at) = state.segments.iter().rposition(|s| s.seg == seg) else {
        return;
    };
    if state.segments[at].let_go || state.segments[at].end.is_some() {
        return;
    }
    if pcm.len() > PCM_BUDGET - state.pcm_bytes || state.pcm_chunks == CHUNK_BUDGET {
        state.release(at);
    } else {
        state.segments[at].chunks.push_back(pcm.to_vec());
        state.pcm_bytes += pcm.len();
        state.pcm_chunks += 1;
    }
    drop(state);
    changed.send_modify(|count| *count += 1);
}

/// The line's speech-to-text frames both ways: what its stream sends goes
/// up as it is, and what the relay sends for it comes down to the stream.
async fn bridge(
    carried: tokio_tungstenite::WebSocketStream<tokio::io::DuplexStream>,
    mut heard: mpsc::UnboundedReceiver<Message>,
    out: mpsc::Sender<Message>,
) {
    let (mut down, mut up) = carried.split();
    let mut closing = false;
    loop {
        tokio::select! {
            sent = up.next() => match sent {
                Some(Ok(frame @ (Message::Binary(_) | Message::Text(_)))) => {
                    if out.send(frame).await.is_err() {
                        break;
                    }
                }
                // The stream ended or was let go: nothing more goes up.
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            event = heard.recv(), if !closing => match event {
                Some(frame @ Message::Close(_)) => {
                    closing = true;
                    let _ = down.send(frame).await;
                }
                Some(frame) => {
                    if down.send(frame).await.is_err() {
                        break;
                    }
                }
                None => {
                    closing = true;
                    let _ = down
                        .send(Message::Close(Some(CloseFrame {
                            code: CloseCode::Error,
                            reason: "one hop ended".into(),
                        })))
                        .await;
                }
            },
        }
    }
}

/// What became of a round asked on the socket.
pub(crate) enum Answered {
    /// Its events, read as an HTTP answer's are.
    Events(futures_util::stream::BoxStream<'static, Result<super::ChatEvent>>),
    /// The chat refused it, read as over HTTP (its usage limit included).
    Refused(Error),
    /// The socket ended before its answer began: nothing of it reached the
    /// lamp, so it may be asked as before.
    Ended,
}

/// A round's answer: its head waited for as an HTTP request's response is
/// ([`CONNECT`] and [`STALL`]), told to `watch` as a request on a kept
/// connection, and journaled with its size and how soon it began, never
/// its words. Its events then come as an HTTP answer's; one let go before
/// its end stops the relay ([`Hop::cancel`]), as the turn it belonged to
/// was stopped.
pub(crate) async fn answer(
    round: Round,
    hop: Arc<Hop>,
    (request, number): (u64, u32),
    body: &Value,
    model: &str,
    watch: Option<&super::Watch>,
) -> Answered {
    let asked = Instant::now();
    if let Some(watch) = watch {
        watch.reach().went(None);
    }
    let head = match tokio::time::timeout(CONNECT + STALL, round.head).await {
        Ok(Ok(head)) => head,
        Ok(Err(_)) => return Answered::Ended,
        Err(_) => return Answered::Refused(Error::Timeout("request")),
    };
    if let Some(watch) = watch {
        watch.reach().answer_began();
    }
    let whole = (200..300).contains(&head.status);
    crate::day_shed::heard(head.day_used.as_deref(), whole);
    let count = |field: &str| body[field].as_array().map_or(0, Vec::len);
    eprintln!(
        "lamp-voice second: request {request} one hop chat round {number}: {} bytes, {} messages, {} tools; its answer began in {} ms, HTTP {}",
        body.to_string().len(),
        count("messages"),
        count("tools"),
        asked.elapsed().as_millis(),
        head.status
    );
    if !whole {
        return Answered::Refused(super::refused(
            head.status,
            head.retry_after,
            &head.body,
            false,
        ));
    }
    let answer = Answer {
        events: super::ChatStream::carried(round.carried, model, asked),
        hop,
        whole: false,
    };
    Answered::Events(
        futures_util::stream::try_unfold(answer, |mut answer| async move {
            let event = answer.events.next().await?;
            if matches!(event, None | Some(super::ChatEvent::Done)) {
                answer.whole = true;
            }
            Ok(event.map(|event| (event, answer)))
        })
        .boxed(),
    )
}

/// A round's events as the engine reads them; let go before their end, the
/// relay is stopped.
struct Answer {
    events: super::ChatStream,
    hop: Arc<Hop>,
    whole: bool,
}

impl Drop for Answer {
    fn drop(&mut self) {
        if !self.whole {
            self.hop.cancel();
        }
    }
}

/// A piece's audio from the relay's segments, in order.
pub(crate) struct PieceAudio {
    state: Arc<Mutex<State>>,
    changed: watch::Receiver<u64>,
    /// The segment read now, and the piece's last.
    at: usize,
    last: usize,
    /// Some audio was given.
    began: bool,
}

/// Why a piece's audio from the relay never began, for the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotBegun {
    /// The relay could not make a segment of it (its status, 0 when none).
    Refused(u16),
    /// The socket ended first.
    Ended,
    /// Every segment ended with no audio.
    Empty,
}

impl Drop for PieceAudio {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            for at in self.at..=self.last {
                state.release(at);
            }
        }
    }
}

impl PieceAudio {
    /// Its next audio, 24 kHz mono 16-bit PCM; `None` at its end. A
    /// segment the relay could not make, or the socket ending, is an error
    /// once audio began and [`NotBegun`] before.
    pub(crate) async fn next(&mut self) -> std::result::Result<Option<Vec<u8>>, NotBegun> {
        loop {
            {
                let mut state = self.state.lock().map_err(|_| NotBegun::Ended)?;
                let ended = state.ended.is_some();
                if state.ended == Some("cancelled") {
                    return Err(NotBegun::Ended);
                }
                let Some(segment) = state.segments.get_mut(self.at) else {
                    return Err(NotBegun::Ended);
                };
                if segment.let_go {
                    return Err(NotBegun::Ended);
                }
                if let Some(chunk) = segment.chunks.pop_front() {
                    state.pcm_bytes -= chunk.len();
                    state.pcm_chunks -= 1;
                    self.began = true;
                    return Ok(Some(chunk));
                }
                match segment.end {
                    Some(Ok(())) => {
                        if self.at == self.last {
                            return if self.began {
                                Ok(None)
                            } else {
                                Err(NotBegun::Empty)
                            };
                        }
                        self.at += 1;
                        continue;
                    }
                    Some(Err(status)) => return Err(NotBegun::Refused(status)),
                    None if ended => return Err(NotBegun::Ended),
                    None => {}
                }
            }
            if self.changed.changed().await.is_err() {
                return Err(NotBegun::Ended);
            }
        }
    }

    /// Its audio as a voice's stream: after the first, an end the relay
    /// never finished is a broken piece, as a cut HTTP body is.
    pub(crate) fn into_stream(self) -> futures_util::stream::BoxStream<'static, Result<Vec<u8>>> {
        futures_util::stream::try_unfold(self, |mut piece| async move {
            match piece.next().await {
                Ok(Some(audio)) => Ok(Some((audio, piece))),
                Ok(None) => Ok(None),
                Err(_) => Err(Error::Transport("one-hop speech")),
            }
        })
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn it_is_on_for_on_alone() {
        assert!(on_for(Some("on")));
        for value in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("1"),
            Some("on "),
        ] {
            assert!(!on_for(value), "{value:?}");
        }
    }

    #[test]
    fn the_socket_is_under_the_listening_base() {
        // The base as the listening socket takes it (`openai_base`, tested in
        // `net`), made a websocket one.
        assert_eq!(
            url("https://relay.example.invalid/ai/v1/")
                .unwrap()
                .as_str(),
            "wss://relay.example.invalid/ai/v1/ws/voice/one-hop"
        );
        assert!(secure(reqwest::Url::parse("http://relay.example.invalid/x").unwrap()).is_err());
    }

    fn segments(words: &[&str]) -> Vec<Segment> {
        words
            .iter()
            .enumerate()
            .map(|(at, words)| Segment {
                seg: at as u32,
                key: key(words),
                ..Segment::default()
            })
            .collect()
    }

    #[test]
    fn a_piece_is_whole_segments_in_order_and_skips_what_the_lamp_let_go() {
        let said = segments(&[
            "Sure, it's",
            "three o'clock in Hanoi.",
            "Calling not_for_me.",
            "- New CEO named.",
            "[laughs] That's funny.",
        ]);
        // The first piece as the relay cut it, then the rest of the sentence.
        assert_eq!(find(&said, 0, &key("Sure, it's")), Some((0, 0)));
        assert_eq!(
            find(&said, 1, &key("three o'clock in Hanoi.")),
            Some((1, 1))
        );
        // One piece joining two segments.
        assert_eq!(
            find(&said, 0, &key("Sure, it's three o'clock in Hanoi.")),
            Some((0, 1))
        );
        // A narration the lamp dropped is skipped; a list marker it took
        // out and a full stop it added part nothing.
        assert_eq!(find(&said, 2, &key("New CEO named")), Some((3, 3)));
        // A tag the lamp kept is the relay's; one it dropped is not.
        assert_eq!(find(&said, 4, &key("[laughs] That's funny.")), Some((4, 4)));
        assert_eq!(find(&said, 4, &key("That's funny.")), None);
        // Words cut inside a segment, or never said by the relay, are not.
        assert_eq!(find(&said, 0, &key("Sure,")), None);
        assert_eq!(find(&said, 0, &key("Hmm.")), None);
        assert_eq!(find(&said, 0, &key("...")), None);
    }

    /// A stand-in relay on a local socket: what it is sent, as it came.
    struct Relay {
        url: reqwest::Url,
        sent: mpsc::UnboundedReceiver<Message>,
        say: mpsc::UnboundedSender<Message>,
    }

    async fn relay() -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = reqwest::Url::parse(&format!(
            "ws://{}/api/v1/ai/v1/{PATH}",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let (sent_to, sent) = mpsc::unbounded_channel();
        let (say, mut said) = mpsc::unbounded_channel::<Message>();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let (mut write, mut read) = socket.split();
            loop {
                tokio::select! {
                    got = read.next() => match got {
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                        Some(Ok(message)) => {
                            let close = matches!(message, Message::Close(_));
                            let _ = sent_to.send(message);
                            if close {
                                break;
                            }
                        }
                        _ => break,
                    },
                    say = said.recv() => match say {
                        Some(message) => {
                            if write.send(message).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    },
                }
            }
        });
        Relay { url, sent, say }
    }

    impl Relay {
        async fn next(&mut self) -> Message {
            tokio::time::timeout(Duration::from_secs(5), self.sent.recv())
                .await
                .expect("the lamp sent nothing")
                .expect("the socket ended")
        }

        async fn next_json(&mut self) -> Value {
            loop {
                match self.next().await {
                    Message::Text(text) => return serde_json::from_str(text.as_str()).unwrap(),
                    Message::Binary(_) => continue,
                    other => panic!("not a text frame: {other:?}"),
                }
            }
        }

        fn say(&self, message: Value) {
            self.say.send(Message::text(message.to_string())).unwrap();
        }

        fn say_audio(&self, seg: u32, samples: &[i16]) {
            let mut frame = seg.to_le_bytes().to_vec();
            frame.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
            self.say.send(Message::binary(frame)).unwrap();
        }
    }

    async fn opened(relay: &Relay, query: &str) -> Hop {
        Hop::open(&relay.url, "lamp-key", query).await.unwrap()
    }

    #[tokio::test]
    async fn config_goes_first_and_a_line_is_heard_through_the_socket() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=flux-general-en&encoding=linear16").await;
        let config = relay.next_json().await;
        assert_eq!(config["type"], "config");
        assert_eq!(config["v"], VERSION);
        assert_eq!(
            config["stt"]["query"],
            "model=flux-general-en&encoding=linear16"
        );
        let mut line = hop.line(true).await.unwrap();
        let mut words = line.take_words().unwrap();
        // 80 ms: one of Flux's messages.
        line.send(&[100; 1280]).unwrap();
        // The line's audio reaches the relay as the stream sent it.
        let audio = loop {
            match relay.next().await {
                Message::Binary(bytes) => break bytes,
                Message::Text(_) => continue,
                other => panic!("{other:?}"),
            }
        };
        assert!(!audio.is_empty());
        // Flux's events come back through the socket as they are.
        relay.say(json!({
            "type": "TurnInfo", "event": "EndOfTurn", "turn_index": 0,
            "audio_window_start": 0.0, "audio_window_end": 0.02,
            "transcript": "hey lamp what time is it", "words": [],
            "end_of_turn_confidence": 0.9
        }));
        let heard = tokio::time::timeout(Duration::from_secs(5), words.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(heard, "hey lamp what time is it");
        // The end of the line: Flux's own end, then the relay's close of
        // speech to text's side, which ends the stream with its words.
        let finished = tokio::spawn(line.finish(7));
        loop {
            let message = relay.next_json().await;
            if message["type"] == "CloseStream" {
                break;
            }
        }
        relay.say(json!({"type": "stt_closed", "code": 1000, "reason": ""}));
        let words = tokio::time::timeout(Duration::from_secs(5), finished)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(words, "hey lamp what time is it");
        // The socket stays for the answer.
        assert!(hop.alive());
    }

    #[tokio::test]
    async fn a_round_is_read_as_an_http_answer_and_its_speech_by_whole_segments() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=nova-3-general").await;
        let _config = relay.next_json().await;
        let body = json!({"model": "deepseek-flash", "stream": true, "messages": []});
        let voice = ("voice1".to_owned(), "eleven_v4_turbo".to_owned());
        let round = hop.go(42, &body, Some(&voice), 4).unwrap();
        let go = relay.next_json().await;
        assert_eq!(go["type"], "go");
        assert_eq!(go["request"], 42);
        assert_eq!(go["body"], body);
        assert_eq!(go["first_words"], 4);
        assert_eq!(go["tts"]["voice_id"], "voice1");
        assert_eq!(go["tts"]["model_id"], "eleven_v4_turbo");
        assert_eq!(go["tts"]["voice_settings"]["speed"], 1.0);
        // A second go, or a tool round while this one is open, is refused.
        assert!(hop.go(42, &body, None, 4).is_err());
        assert!(hop.tool_result(&body).is_err());
        relay.say(
            json!({"type": "chat_head", "status": 200, "headers": {"x-usage-day-used": "0.25"}}),
        );
        relay.say(json!({"type": "segment", "seg": 0, "text": "Sure, it's"}));
        relay.say(
            json!({"type": "chat", "data": r#"{"choices":[{"delta":{"content":"Sure, it's "}}]}"#}),
        );
        relay.say(json!({"type": "segment", "seg": 1, "text": "three."}));
        relay.say(json!({"type": "chat", "data": r#"{"choices":[{"delta":{"content":"three. "},"finish_reason":"stop"}]}"#}));
        relay.say(json!({"type": "chat", "data": "[DONE]"}));
        relay.say(json!({"type": "chat_end"}));
        relay.say_audio(0, &[1000; 1200]);
        relay.say(json!({"type": "segment_end", "seg": 0, "ok": true}));
        relay.say_audio(1, &[2000; 600]);
        relay.say(json!({"type": "segment_end", "seg": 1, "ok": true}));
        let head = round.head.await.unwrap();
        assert_eq!(head.status, 200);
        assert_eq!(head.day_used.as_deref(), Some("0.25"));
        let mut answer =
            super::super::ChatStream::carried(round.carried, "deepseek-flash", Instant::now());
        let mut events = Vec::new();
        while let Some(event) = answer.next().await.unwrap() {
            events.push(event);
        }
        assert_eq!(
            events,
            [
                super::super::ChatEvent::Text("Sure, it's ".into()),
                super::super::ChatEvent::Text("three. ".into()),
                super::super::ChatEvent::Done,
            ]
        );
        // The round ends with its `chat_end`, which may come just after.
        tokio::time::timeout(Duration::from_secs(5), async {
            while hop.round_open() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the round ended");
        // The lamp's pieces: the first words, then the rest.
        let mut first = hop.piece("Sure, it's").expect("the relay's first segment");
        let audio = first.next().await.unwrap().unwrap();
        assert_eq!(audio.len(), 2400);
        assert_eq!(first.next().await.unwrap(), None);
        // Whole, through a voice's stream: cut into packets, made louder.
        let rest = hop.piece("three.").expect("the relay's second segment");
        let mut speech = super::super::TtsStream::carried(rest.into_stream());
        let mut samples = Vec::new();
        while let Some(packet) = speech.next().await.unwrap() {
            samples.extend(packet);
        }
        assert_eq!(samples.len(), 600);
        assert!(samples.iter().all(|&sample| sample == 4000));
        // A line of the lamp's own is no segment of the relay's.
        assert!(hop.piece("Hmm.").is_none());
        // The next round, after the last one's end.
        let next = json!({"model": "deepseek-flash", "messages": [{"role": "tool"}]});
        let _round = hop.tool_result(&next).unwrap();
        let asked = relay.next_json().await;
        assert_eq!(asked["type"], "tool_result");
        assert_eq!(asked["body"], next);
    }

    #[tokio::test]
    async fn a_refused_round_comes_with_its_status_and_its_answer() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=nova-3-general").await;
        let _config = relay.next_json().await;
        let round = hop.go(3, &json!({}), None, 4).unwrap();
        let go = relay.next_json().await;
        assert!(go.get("tts").is_none());
        let refusal =
            r#"{"error":{"code":"usage_limit","message":"x","reset_at":"2026-12-03T00:00:00Z"}}"#;
        relay.say(json!({
            "type": "chat_head", "status": 429,
            "headers": {"retry-after": "60"}, "body": refusal
        }));
        relay.say(json!({"type": "chat_end"}));
        let head = round.head.await.unwrap();
        assert_eq!(head.status, 429);
        assert_eq!(head.retry_after, Some(60));
        assert_eq!(head.body, refusal.as_bytes());
        assert!(matches!(
            super::super::refused(head.status, head.retry_after, &head.body, false),
            Error::UsageLimit(Some(_))
        ));
    }

    #[tokio::test]
    async fn a_segment_the_relay_could_not_make_and_an_ended_socket_never_begin() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=nova-3-general").await;
        let _config = relay.next_json().await;
        let _round = hop.go(5, &json!({}), None, 0).unwrap();
        let _go = relay.next_json().await;
        relay.say(json!({"type": "segment", "seg": 0, "text": "One."}));
        relay.say(json!({"type": "segment", "seg": 1, "text": "Two."}));
        relay.say(json!({"type": "segment_end", "seg": 0, "ok": false, "status": 429}));
        // The segments' announcements are read before the piece asks.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut one = hop.piece("One.").unwrap();
        assert_eq!(one.next().await, Err(NotBegun::Refused(429)));
        let mut two = hop.piece("Two.").unwrap();
        drop(relay);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(5), two.next())
                .await
                .unwrap(),
            Err(NotBegun::Ended)
        );
        assert!(!hop.alive());
    }

    #[tokio::test]
    async fn cancelling_a_full_writer_discards_the_queue_and_cancels_once() {
        let (out, queued) = mpsc::channel(OUT_QUEUE);
        for _ in 0..OUT_QUEUE {
            out.try_send(Message::Binary(vec![0, 1].into())).unwrap();
        }
        let state = Arc::new(Mutex::new(State::default()));
        let (changed, _) = watch::channel(0);
        let (stop, stopping) = watch::channel(false);
        ended(&state, &changed, "cancelled");
        stop.send_replace(true);
        let (written, mut received) = mpsc::unbounded_channel();
        let sink = futures_util::sink::unfold(written, |written, msg| async move {
            written.send(msg).unwrap();
            Ok::<_, ()>(written)
        });
        write_all(Box::pin(sink), queued, state, changed, stopping).await;
        let frame = received.recv().await.unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(frame.to_text().unwrap()).unwrap()["type"],
            "cancel"
        );
        assert!(received.recv().await.is_none());
        assert!(out.is_closed());
    }

    #[tokio::test]
    async fn a_blocked_writer_exits_when_cancelled() {
        let (out, queued) = mpsc::channel(1);
        out.try_send(Message::text("waiting")).unwrap();
        let (entered, waiting) = oneshot::channel();
        let sink = futures_util::sink::unfold(entered, |entered, _| async move {
            entered.send(()).unwrap();
            std::future::pending::<std::result::Result<oneshot::Sender<()>, ()>>().await
        });
        let state = Arc::new(Mutex::new(State::default()));
        let (changed, _) = watch::channel(0);
        let (stop, stopping) = watch::channel(false);
        let writer = tokio::spawn(write_all(
            Box::pin(sink),
            queued,
            state.clone(),
            changed.clone(),
            stopping,
        ));
        waiting.await.unwrap();
        ended(&state, &changed, "cancelled");
        stop.send_replace(true);
        tokio::time::timeout(Duration::from_millis(150), writer)
            .await
            .unwrap()
            .unwrap();
        assert!(out.is_closed());
    }

    #[tokio::test]
    async fn dropped_over_budget_and_cancelled_audio_is_released() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=nova-3-general").await;
        let _ = relay.next_json().await;
        let first = [0; 1028];
        hop.state.lock().unwrap().segments = segments(&["One.", "Two.", "Three.", "Four."]);
        let counts = || {
            let held = hop.state.lock().unwrap();
            (held.pcm_bytes, held.pcm_chunks)
        };
        let mut piece = hop.piece("One.").unwrap();
        audio(&hop.state, &hop.changed, &first);
        assert_eq!(piece.next().await.unwrap().unwrap().len(), 1024);
        audio(&hop.state, &hop.changed, &first);
        drop(piece);
        audio(&hop.state, &hop.changed, &first);
        assert_eq!(counts(), (0, 0));

        let frame = |seg: u32, size| {
            let mut buf = seg.to_le_bytes().to_vec();
            buf.resize(size + 4, 0);
            buf
        };
        audio(&hop.state, &hop.changed, &frame(1, PCM_BUDGET / 2));
        audio(&hop.state, &hop.changed, &frame(2, PCM_BUDGET / 2));
        assert_eq!(counts(), (PCM_BUDGET, 2));
        audio(&hop.state, &hop.changed, &frame(1, 2));
        assert_eq!(counts(), (PCM_BUDGET / 2, 1));
        assert_eq!(
            hop.piece("Two.").unwrap().next().await,
            Err(NotBegun::Ended)
        );
        let mut three = hop.piece("Three.").unwrap();
        for _ in 1..CHUNK_BUDGET {
            audio(&hop.state, &hop.changed, &frame(3, 2));
        }
        assert_eq!(counts().1, CHUNK_BUDGET);
        audio(&hop.state, &hop.changed, &frame(3, 2));
        assert_eq!(counts(), (PCM_BUDGET / 2, 1));
        hop.cancel();
        audio(&hop.state, &hop.changed, &frame(2, 2));
        assert_eq!(counts(), (0, 0));
        assert_eq!(three.next().await, Err(NotBegun::Ended));
        assert!(hop.piece("Four.").is_none());
    }

    #[tokio::test]
    async fn a_hop_let_go_cancels_at_the_relay() {
        let mut relay = relay().await;
        let hop = opened(&relay, "model=nova-3-general").await;
        let _config = relay.next_json().await;
        drop(hop);
        assert_eq!(relay.next_json().await["type"], "cancel");
    }

    #[tokio::test]
    async fn a_refused_upgrade_is_its_status() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut stream, &mut buffer).await;
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n")
                .await;
        });
        let url = reqwest::Url::parse(&format!("ws://{address}/{PATH}")).unwrap();
        assert!(matches!(
            Hop::open(&url, "lamp-key", "model=nova-3-general").await,
            Err(Error::Status(404))
        ));
    }
}
