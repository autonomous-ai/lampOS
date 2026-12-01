//! The core loop's timing gate (#9199, #9152): one `turn-clock` line in the
//! journal for each chat attempt of each request the voice takes, with the
//! moments the A/B times it by, each read from CLOCK_MONOTONIC in
//! nanoseconds, the clock every process of one boot shares. Counts and
//! times only: never a word, a name or a sound.
//!
//! ```text
//! turn-clock v=1 boot=<boot_id> pid=<pid> turn=<request id> attempt=<n> loop=<on|off> ask=<ask id|na|none> final_ns=<u64|none> ask_ns=<u64|na|none> grant_ns=<u64|na|none> request_ns=<u64|none> first_write_ns=<u64|none> outcome=<answered|held|ended|failed|cancelled>
//! ```
//!
//! - `boot`: `/proc/sys/kernel/random/boot_id` as read; `pid`: the
//!   coordinator's process, which writes every line.
//! - `turn`: the request number the voice logs ("request N"), the
//!   coordinator's turn.
//! - `attempt`: from 1, one more for each chat request of the request's
//!   first chat round handed to the HTTP client (a retry: the near route's
//!   fall, the person's own model refused, a second try). Each has its own line,
//!   with its own `request_ns`; one with none has attempt 1. An attempt
//!   followed by another is `failed`; the last carries the request's
//!   outcome and its first write. Every line of a request is written when
//!   the request ends: only then are all its attempts known.
//! - `loop`: `on` only with `LAMP_VOICE_ASK_POLICY=on` in this process. Off,
//!   `ask`, `ask_ns` and `grant_ns` are `na`.
//! - `ask`: the voice's ask of the Policy, the request's whole line with
//!   words published on `voice/heard`, by that message's number there (its
//!   header's `seq`, which the Policy's `grant-clock` line names as its
//!   `ask`); `ask_ns` as it was handed to the bus, so before any answer.
//!   `none` for a request with no such line.
//! - `grant_ns`: the Policy's attention decision on the request
//!   (`policy/decisions`) reached the voice's reader ([`LISTENER`], with the
//!   loop on only, which is also what tells lamp-policy to write its
//!   `grant-clock` lines). With an ask, the line waits for it at most
//!   [`GRANT_WAIT_NS`]; `none` if none came.
//! - `final_ns`: the second route had the line's final words from speech to
//!   text.
//! - `request_ns`: the attempt's chat request was handed to the HTTP
//!   client's send (`Chat::send_watched`).
//! - `first_write_ns`: the speaker accepted the chunk holding the request's
//!   first answer sample: the observation `speaker_first_write` records
//!   (ALSA accepted; acoustic onset unmeasured), in microseconds, written
//!   as nanoseconds. A wait cue before the answer is not answer audio.
//! - `outcome`: `answered`, its first answer audio written; `held`, the
//!   voice's rules held it (or held it as unclear); `ended`, no words, or
//!   nothing to answer; `failed`, a request error; `cancelled`, ended
//!   before it settled (the person went on talking, a mute).
//!
//! Every line keeps the order of its moments (final words, request, first
//! write; ask, grant): an attempt whose request did not come between its
//! final words and its first answer audio (a fixed line said before the
//! model was asked) says `none` for it, as that segment was not the
//! answer's.
//!
//! Nothing here waits or locks on the voice's paths. Each moment is read
//! where it happens and handed on with a `try_send` (dropped and counted
//! with the queue full); a thread of its own keeps the requests open, reads
//! the Policy's decisions with the loop on, and writes the lines.
use futures_util::{Stream, StreamExt};
use lamp_msgs::Decision;
use serde_json::Value;
use std::{
    collections::VecDeque,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, sync_channel},
    },
    task::{Context, Poll},
    time::Duration,
};

/// The lines' version.
pub const VERSION: u32 = 1;
/// The voice's subscriber name on `policy/decisions` for the clock, there
/// only with the loop on. lamp-policy writes its `grant-clock` lines only
/// while a subscriber of this name listens (its `policy::VOICE_CLOCK`), so
/// a run with the loop off has none.
pub const LISTENER: &str = "voice_turn_clock";
/// The longest a line with an ask waits for the Policy's answer to it: the
/// Policy's own 3 s deadline, with room for questions queued before it.
pub const GRANT_WAIT_NS: u64 = 10_000_000_000;
/// The longest a request's line waits, once it ended, for the second
/// route's moments, which come just before the end unless its task was
/// stopped.
pub const WORKER_WAIT_NS: u64 = 1_000_000_000;
/// Facts handed to the clock's thread and not yet taken; past them a fact
/// is dropped and counted.
pub const FACTS: usize = 256;
/// Requests whose lines are not written yet.
const MOST_OPEN: usize = 32;
/// The Policy's answers come before their request's ask was told (the
/// voice's thread slow to hand it over), kept for it.
const EARLY_KEPT: usize = 8;
/// Requests of this run whose lines are written, kept so that a fact come
/// late makes no second line.
const WRITTEN_KEPT: usize = 64;
/// How long the thread waits for a decision or a fact before it looks at
/// what is due.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Chat attempts of one request's first round whose times are kept.
pub const MOST_ATTEMPTS: usize = 8;

/// What the second route says of one request (`ProviderOutput::Stages`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worker {
    pub final_ns: Option<u64>,
    /// Each chat attempt of the first round, handed to the client's send.
    pub sent_ns: Vec<u64>,
    /// The voice's rules held the line, which had words.
    pub held: bool,
}

/// How a request ended, as the coordinator's `turn_finished` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// Settled, the provider having failed.
    Failed,
    /// Settled otherwise.
    Settled,
    /// Cancelled: held as unclear, to be asked again.
    Unclear,
    /// Cancelled: the model said nothing.
    NothingSaid,
    /// Cancelled for a failure.
    CancelledFailing,
    /// Cancelled before it settled, for anything else.
    Cancelled,
}

/// One thing the clock is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
    /// A voice run began (`session_boot`): requests are counted from 1 again,
    /// so every line of the run before is written now.
    NewRun,
    /// Request `turn`'s whole line with words was published on `voice/heard`
    /// as message `ask`, at `at_ns`.
    Asked { turn: u64, ask: u64, at_ns: u64 },
    /// The second route's moments for request `turn`.
    Worker { turn: u64, worker: Worker },
    /// The speaker accepted request `turn`'s first answer audio at `at_ns`.
    AnswerWritten { turn: u64, at_ns: u64 },
    /// Request `turn` ended, at `at_ns`.
    Finished {
        turn: u64,
        at_ns: u64,
        finish: Finish,
    },
}

/// The facts the coordinator's session records carry: a new run, and a
/// request's end.
pub fn fact_of(event: &Value) -> Option<Fact> {
    match event["kind"].as_str()? {
        "session_boot" => Some(Fact::NewRun),
        "turn_finished" => {
            let turn = event["turn"].as_u64()?;
            let at_ns = event["at_us"].as_u64()?.saturating_mul(1_000);
            let outcome = event["outcome"].as_str().unwrap_or_default();
            let finish = match (event["settled"].as_bool() == Some(true), outcome) {
                (true, "provider_failed") => Finish::Failed,
                (true, _) => Finish::Settled,
                (false, "unclear") => Finish::Unclear,
                (false, "nothing_said") => Finish::NothingSaid,
                (false, reason) if reason.ends_with("_failed") => Finish::CancelledFailing,
                (false, _) => Finish::Cancelled,
            };
            Some(Fact::Finished {
                turn,
                at_ns,
                finish,
            })
        }
        _ => None,
    }
}

/// The outcome a line says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Answered,
    Held,
    Ended,
    Failed,
    Cancelled,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::Held => "held",
            Self::Ended => "ended",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Default)]
struct Entry {
    turn: u64,
    ask: Option<(u64, u64)>,
    grant_ns: Option<u64>,
    worker: Option<Worker>,
    first_write_ns: Option<u64>,
    finished: Option<(u64, Finish)>,
}

impl Entry {
    /// The last attempt's outcome. Its first answer audio written, it was
    /// answered, however it ended after.
    fn outcome(&self) -> Outcome {
        let held = self.worker.as_ref().is_some_and(|worker| worker.held);
        if self.first_write_ns.is_some() {
            return Outcome::Answered;
        }
        match self.finished.map(|(_, finish)| finish) {
            Some(Finish::Failed | Finish::CancelledFailing) => Outcome::Failed,
            Some(Finish::Unclear) => Outcome::Held,
            Some(Finish::Settled | Finish::NothingSaid) if held => Outcome::Held,
            Some(Finish::Settled | Finish::NothingSaid) => Outcome::Ended,
            Some(Finish::Cancelled) | None => Outcome::Cancelled,
        }
    }
}

/// The requests whose lines are not written yet, and the lines due.
#[derive(Debug)]
pub struct Book {
    loop_on: bool,
    boot: String,
    pid: u32,
    open: VecDeque<Entry>,
    written: VecDeque<u64>,
    ready: Vec<String>,
    /// Grants come before their request's ask: (request, when).
    early: VecDeque<(u64, u64)>,
}

impl Book {
    /// `boot` as read from the kernel, none where it can't be read.
    pub fn new(loop_on: bool, boot: Option<&str>, pid: u32) -> Self {
        Self {
            loop_on,
            boot: boot.unwrap_or("none").to_owned(),
            pid,
            open: VecDeque::new(),
            written: VecDeque::new(),
            ready: Vec::new(),
            early: VecDeque::new(),
        }
    }

    fn entry(&mut self, turn: u64) -> Option<&mut Entry> {
        if self.written.contains(&turn) {
            return None;
        }
        if let Some(index) = self.open.iter().position(|entry| entry.turn == turn) {
            return self.open.get_mut(index);
        }
        if self.open.len() >= MOST_OPEN
            && let Some(oldest) = self.open.pop_front()
        {
            // An ended request's line is written now; one that never ended
            // is let go: nothing is known of how it ended.
            if oldest.finished.is_some() {
                self.ready.extend(self.lines(&oldest));
                self.wrote(oldest.turn);
            }
        }
        self.open.push_back(Entry {
            turn,
            ..Entry::default()
        });
        self.open.back_mut()
    }

    fn wrote(&mut self, turn: u64) {
        if self.written.len() >= WRITTEN_KEPT {
            self.written.pop_front();
        }
        self.written.push_back(turn);
    }

    pub fn fact(&mut self, fact: Fact) {
        match fact {
            Fact::NewRun => {
                for entry in std::mem::take(&mut self.open) {
                    self.ready.extend(self.lines(&entry));
                }
                self.written.clear();
                self.early.clear();
            }
            Fact::Asked { turn, ask, at_ns } => {
                if !self.loop_on {
                    return;
                }
                let early = self
                    .early
                    .iter()
                    .position(|(of, _)| *of == turn)
                    .and_then(|index| self.early.remove(index))
                    .map(|(_, at_ns)| at_ns);
                if let Some(entry) = self.entry(turn) {
                    entry.ask.get_or_insert((ask, at_ns));
                    if let Some(at_ns) = early {
                        entry.grant_ns.get_or_insert(at_ns);
                    }
                }
            }
            Fact::Worker { turn, worker } => {
                if let Some(entry) = self.entry(turn) {
                    entry.worker.get_or_insert(worker);
                }
            }
            Fact::AnswerWritten { turn, at_ns } => {
                if let Some(entry) = self.entry(turn) {
                    entry.first_write_ns.get_or_insert(at_ns);
                }
            }
            Fact::Finished {
                turn,
                at_ns,
                finish,
            } => {
                if let Some(entry) = self.entry(turn) {
                    entry.finished.get_or_insert((at_ns, finish));
                }
            }
        }
    }

    /// The Policy's attention decision on request `turn` came at `at_ns`:
    /// the grant of an open request's ask, the first one only. One come
    /// before its ask was told is kept for it.
    pub fn granted(&mut self, turn: u64, at_ns: u64) {
        if let Some(entry) = self
            .open
            .iter_mut()
            .find(|entry| entry.turn == turn && entry.ask.is_some())
        {
            entry.grant_ns.get_or_insert(at_ns);
            return;
        }
        if self.loop_on && !self.written.contains(&turn) {
            if self.early.len() >= EARLY_KEPT {
                self.early.pop_front();
            }
            self.early.push_back((turn, at_ns));
        }
    }

    /// The lines due at `now_ns`: each request that ended, once its second
    /// route's moments came (at most [`WORKER_WAIT_NS`] after its end) and,
    /// with an ask, the Policy's answer to it (at most [`GRANT_WAIT_NS`]
    /// after the ask).
    pub fn due(&mut self, now_ns: u64) -> Vec<String> {
        let mut lines = std::mem::take(&mut self.ready);
        let mut index = 0;
        while index < self.open.len() {
            let entry = &self.open[index];
            let due = entry.finished.is_some_and(|(ended_ns, _)| {
                let worker =
                    entry.worker.is_some() || now_ns >= ended_ns.saturating_add(WORKER_WAIT_NS);
                let grant = match entry.ask {
                    Some((_, ask_ns)) => {
                        entry.grant_ns.is_some() || now_ns >= ask_ns.saturating_add(GRANT_WAIT_NS)
                    }
                    None => true,
                };
                worker && grant
            });
            if due {
                if let Some(entry) = self.open.remove(index) {
                    lines.extend(self.lines(&entry));
                    self.wrote(entry.turn);
                }
            } else {
                index += 1;
            }
        }
        lines
    }

    /// Every line still open, as it stands: the voice is stopping.
    pub fn all(&mut self) -> Vec<String> {
        let mut lines = std::mem::take(&mut self.ready);
        for entry in std::mem::take(&mut self.open) {
            lines.extend(self.lines(&entry));
        }
        lines
    }

    /// One line for each attempt of `entry`.
    fn lines(&self, entry: &Entry) -> Vec<String> {
        let number =
            |value: Option<u64>| value.map_or_else(|| "none".to_owned(), |v| v.to_string());
        let policy = |value: Option<u64>| {
            if self.loop_on {
                number(value)
            } else {
                "na".to_owned()
            }
        };
        let worker = entry.worker.clone().unwrap_or_default();
        let attempts = worker.sent_ns.len().max(1);
        let grant_ns = entry
            .grant_ns
            .filter(|grant| entry.ask.is_some_and(|(_, ask)| ask <= *grant));
        (1..=attempts)
            .map(|attempt| {
                let last = attempt == attempts;
                let first_write_ns = entry.first_write_ns.filter(|_| last);
                // A request between the final words and the first answer
                // audio, or none.
                let request_ns = worker.sent_ns.get(attempt - 1).copied().filter(|sent| {
                    worker.final_ns.is_none_or(|ready| ready <= *sent)
                        && first_write_ns.is_none_or(|written| *sent <= written)
                });
                format!(
                    "turn-clock v={VERSION} boot={} pid={} turn={} attempt={attempt} loop={} ask={} final_ns={} ask_ns={} grant_ns={} request_ns={} first_write_ns={} outcome={}",
                    self.boot,
                    self.pid,
                    entry.turn,
                    if self.loop_on { "on" } else { "off" },
                    policy(entry.ask.map(|(ask, _)| ask)),
                    number(worker.final_ns),
                    policy(entry.ask.map(|(_, at_ns)| at_ns)),
                    policy(grant_ns),
                    number(request_ns),
                    number(first_write_ns),
                    if last {
                        entry.outcome()
                    } else {
                        Outcome::Failed
                    }
                    .as_str(),
                )
            })
            .collect()
    }
}

/// The clock's thread, told facts without waiting.
pub struct TurnClock {
    facts: Option<SyncSender<Fact>>,
    lost: Arc<AtomicU64>,
    done: Option<Receiver<()>>,
}

impl TurnClock {
    /// For the coordinator: `loop` from `LAMP_VOICE_ASK_POLICY`, and with it
    /// on and the bus on (`LAMP_BUS`), the Policy's decisions read from
    /// `policy/decisions`. Lines go to the journal.
    pub fn from_environment() -> Self {
        let loop_on = crate::policy_ask::on_from_environment();
        let bus_on = std::env::var(crate::bus_out::ENVIRONMENT).is_ok_and(|value| value == "on");
        let decisions = if loop_on && bus_on {
            match lamp_bus::Bus::from_environment()
                .and_then(|bus| bus.subscribe_typed(Decision::TOPIC, LISTENER, Decision::TYPE))
            {
                Ok(decisions) => Some(decisions),
                Err(error) => {
                    eprintln!(
                        "lamp-voice: turn-clock: policy/decisions can't be read ({}): every grant_ns is none",
                        error.kind()
                    );
                    None
                }
            }
        } else {
            None
        };
        Self::start(
            Book::new(loop_on, lamp_bus::kernel_boot_id(), std::process::id()),
            decisions,
            |line| eprintln!("{line}"),
        )
    }

    /// `book` kept on a thread of its own, with the Policy's `decisions`
    /// when given, each line handed to `say`.
    pub fn start(
        mut book: Book,
        mut decisions: Option<lamp_bus::Subscriber>,
        say: impl Fn(&str) + Send + 'static,
    ) -> Self {
        let (facts, taken) = sync_channel::<Fact>(FACTS);
        let (finished, done) = sync_channel::<()>(1);
        let lost = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&lost);
        let thread = std::thread::Builder::new()
            .name("voice-turn-clock".into())
            .spawn(move || {
                let mut lost_told = 0;
                // Every fact handed over so far, taken: whether the voice is
                // stopping.
                let drain = |book: &mut Book| loop {
                    match taken.try_recv() {
                        Ok(fact) => book.fact(fact),
                        Err(TryRecvError::Empty) => break false,
                        Err(TryRecvError::Disconnected) => break true,
                    }
                };
                loop {
                    let mut ended = false;
                    match decisions.as_mut() {
                        Some(decisions) => match decisions.recv(LOOK_EVERY) {
                            Ok(Some(message)) => {
                                let at_ns = lamp_ipc::monotonic_ns();
                                // The facts handed over before it first: its
                                // ask is among them.
                                ended |= drain(&mut book);
                                if let Ok(decision) = message.parse::<Decision>()
                                    && decision.about == crate::policy_ask::ATTENTION
                                    && let Some(turn) = decision.request
                                {
                                    book.granted(turn, at_ns);
                                }
                            }
                            Ok(None) => {}
                            Err(_) => std::thread::sleep(LOOK_EVERY),
                        },
                        None => match taken.recv_timeout(LOOK_EVERY) {
                            Ok(fact) => book.fact(fact),
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => ended = true,
                        },
                    }
                    ended |= drain(&mut book);
                    let lines = if ended {
                        book.all()
                    } else {
                        book.due(lamp_ipc::monotonic_ns())
                    };
                    for line in lines {
                        say(&line);
                    }
                    let lost = counted.load(Ordering::Relaxed);
                    if lost > lost_told {
                        say(&format!(
                            "lamp-voice: turn-clock: {lost} facts in all were not taken: its queue was full"
                        ));
                        lost_told = lost;
                    }
                    if ended {
                        let _ = finished.send(());
                        return;
                    }
                }
            });
        match thread {
            Ok(_) => Self {
                facts: Some(facts),
                lost,
                done: Some(done),
            },
            Err(error) => {
                eprintln!(
                    "lamp-voice: turn-clock: its thread can't start ({}): no lines",
                    error.kind()
                );
                Self {
                    facts: None,
                    lost,
                    done: None,
                }
            }
        }
    }

    /// `fact`, handed to the thread; never waits: with its queue full the
    /// fact is dropped and counted.
    pub fn tell(&self, fact: Fact) {
        if let Some(facts) = &self.facts
            && facts.try_send(fact).is_err()
        {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The voice is stopping: every line still open is written as it
    /// stands, and this waits at most `wait` for that.
    pub fn finish(&mut self, wait: Duration) {
        drop(self.facts.take());
        if let Some(done) = self.done.take() {
            let _ = done.recv_timeout(wait);
        }
    }
}

impl Drop for TurnClock {
    fn drop(&mut self) {
        // The thread writes what is open and ends on its own.
        drop(self.facts.take());
    }
}

/// One request's moments in the second route's own process.
#[derive(Default)]
struct Slot {
    request: AtomicU64,
    final_ns: AtomicU64,
    held: AtomicBool,
    sent: AtomicUsize,
    sent_ns: [AtomicU64; MOST_ATTEMPTS],
}

/// Requests whose moments are kept at once: a request's slot is taken
/// again only this many requests later.
const SLOTS: usize = 64;

/// The second route's moments for its requests, kept by request: each
/// request's are written by its own task and read by it as the request
/// ends ([`Self::taken`]), with no lock.
pub struct Moments {
    slots: [Slot; SLOTS],
}

impl Default for Moments {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| Slot::default()),
        }
    }
}

impl Moments {
    /// `request`'s slot, emptied if it was an older request's.
    fn slot(&self, request: u64) -> &Slot {
        let slot = &self.slots[(request % SLOTS as u64) as usize];
        if slot.request.load(Ordering::SeqCst) != request {
            slot.final_ns.store(0, Ordering::SeqCst);
            slot.held.store(false, Ordering::SeqCst);
            slot.sent.store(0, Ordering::SeqCst);
            slot.request.store(request, Ordering::SeqCst);
        }
        slot
    }

    /// `request`'s final words are ready, now.
    pub fn final_ready(&self, request: u64) {
        let now = lamp_ipc::monotonic_ns();
        let slot = self.slot(request);
        if slot.final_ns.load(Ordering::SeqCst) == 0 {
            slot.final_ns.store(now, Ordering::SeqCst);
        }
    }

    /// The voice's rules held `request`'s line, which had words.
    pub fn held(&self, request: u64) {
        self.slot(request).held.store(true, Ordering::SeqCst);
    }

    /// A chat attempt of `request`'s first round is handed to the client's
    /// send, now.
    pub fn sent(&self, request: u64) {
        let now = lamp_ipc::monotonic_ns();
        let slot = self.slot(request);
        let attempt = slot.sent.load(Ordering::SeqCst);
        if let Some(at) = slot.sent_ns.get(attempt) {
            at.store(now, Ordering::SeqCst);
            slot.sent.store(attempt + 1, Ordering::SeqCst);
        }
    }

    /// What `request` came to, as its route tells it at its end.
    pub fn taken(&self, request: u64) -> Worker {
        let slot = &self.slots[(request % SLOTS as u64) as usize];
        if slot.request.load(Ordering::SeqCst) != request {
            return Worker::default();
        }
        let sent = slot.sent.load(Ordering::SeqCst).min(MOST_ATTEMPTS);
        Worker {
            final_ns: Some(slot.final_ns.load(Ordering::SeqCst)).filter(|at| *at > 0),
            sent_ns: slot.sent_ns[..sent]
                .iter()
                .map(|at| at.load(Ordering::SeqCst))
                .collect(),
            held: slot.held.load(Ordering::SeqCst),
        }
    }
}

/// The request whose first round is being polled, for the chat client.
#[derive(Clone)]
struct FirstRoundOf {
    moments: Arc<Moments>,
    request: u64,
}

tokio::task_local! {
    static FIRST_ROUND: FirstRoundOf;
}

/// A request's first-round chat events, polled so that each chat request
/// handed to the HTTP client meanwhile counts as one of its attempts
/// ([`handing`]): a retry made inside the stream (a near route's fall, a
/// refused own model, a second try) is one more.
pub struct FirstRound<S> {
    inner: S,
    of: FirstRoundOf,
}

/// `stream`, request `request`'s first round, with its attempts counted in
/// `moments`.
pub fn first_round<S>(stream: S, moments: Arc<Moments>, request: u64) -> FirstRound<S> {
    FirstRound {
        inner: stream,
        of: FirstRoundOf { moments, request },
    }
}

impl<S: Stream + Unpin> Stream for FirstRound<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<S::Item>> {
        let this = &mut *self;
        let of = this.of.clone();
        FIRST_ROUND.sync_scope(of, || this.inner.poll_next_unpin(context))
    }
}

/// Said by the chat client as it hands a request to the HTTP client's send:
/// one more attempt of the first round being polled, if one is.
pub fn handing() {
    let _ = FIRST_ROUND.try_with(|of| of.moments.sent(of.request));
}

/// What a turn's answer audio is among the samples the coordinator hands
/// the speaker: where its first sample is, and the chunk that holds it. The
/// request's first answer write is that chunk's first acceptance.
#[derive(Debug, Default)]
pub(crate) struct AnswerWrite {
    begins_at: Option<u64>,
    due: bool,
    chunk: Option<u64>,
    told: bool,
}

impl AnswerWrite {
    /// Answer audio is added behind `queued` samples, `handed` having gone
    /// to the speaker before them.
    pub(crate) fn appended(&mut self, handed: u64, queued: usize) {
        self.begins_at
            .get_or_insert(handed.saturating_add(queued as u64));
    }

    /// A chunk of `taken` samples goes to the speaker, `handed` having gone
    /// before it.
    pub(crate) fn taking(&mut self, handed: u64, taken: usize) {
        if self.chunk.is_none()
            && self
                .begins_at
                .is_some_and(|at| at < handed.saturating_add(taken as u64))
        {
            self.due = true;
        }
    }

    /// The chunk just taken was handed over as `sequence`.
    pub(crate) fn handed_as(&mut self, sequence: u64) {
        if std::mem::take(&mut self.due) {
            self.chunk = Some(sequence);
        }
    }

    /// The speaker accepted frames of chunk `sequence`: whether that is the
    /// answer's first write, said once.
    pub(crate) fn accepted(&mut self, sequence: u64) -> bool {
        if self.told || self.chunk != Some(sequence) {
            return false;
        }
        self.told = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    const BOOT: &str = "2c1f0a3e-5b7d-4e58-9a14-0c5d8e7b2f61";
    const S: u64 = 1_000_000_000;

    fn worker(final_ns: u64, sent_ns: &[u64]) -> Worker {
        Worker {
            final_ns: Some(final_ns),
            sent_ns: sent_ns.to_vec(),
            held: false,
        }
    }

    fn settled(turn: u64, at_ns: u64) -> Fact {
        Fact::Finished {
            turn,
            at_ns,
            finish: Finish::Settled,
        }
    }

    /// The loop on: an answered request's one line, with every moment, is
    /// written once its Policy's answer came; nothing comes of it again.
    #[test]
    fn an_answered_request_with_the_loop_on_is_one_line_with_every_moment() {
        let mut book = Book::new(true, Some(BOOT), 4242);
        book.fact(Fact::Asked {
            turn: 7,
            ask: 31,
            at_ns: 100 * S + 2_000,
        });
        book.fact(Fact::Worker {
            turn: 7,
            worker: worker(100 * S, &[100 * S + 5_000]),
        });
        book.fact(Fact::AnswerWritten {
            turn: 7,
            at_ns: 101 * S,
        });
        book.fact(settled(7, 103 * S));
        // Ended, and its ask not yet answered: it waits.
        assert!(book.due(103 * S).is_empty());
        book.granted(7, 100 * S + 90_000);
        let lines = book.due(103 * S);
        assert_eq!(
            lines,
            [format!(
                "turn-clock v=1 boot={BOOT} pid=4242 turn=7 attempt=1 loop=on ask=31 final_ns=100000000000 ask_ns=100000002000 grant_ns=100000090000 request_ns=100000005000 first_write_ns=101000000000 outcome=answered"
            )]
        );
        // Written once: a late fact or grant makes no second line.
        book.fact(Fact::Worker {
            turn: 7,
            worker: worker(1, &[2]),
        });
        book.granted(7, 104 * S);
        book.fact(settled(7, 104 * S));
        assert!(book.due(200 * S).is_empty());
        assert!(book.all().is_empty());
    }

    /// The loop off: `na` for the ask and its grant, and the line is written
    /// as the request ends, with nothing waited for.
    #[test]
    fn with_the_loop_off_the_ask_and_grant_are_na() {
        let mut book = Book::new(false, Some(BOOT), 9);
        // Told an ask all the same: it is none of the line's.
        book.fact(Fact::Asked {
            turn: 3,
            ask: 4,
            at_ns: 5 * S,
        });
        book.fact(Fact::Worker {
            turn: 3,
            worker: worker(5 * S, &[5 * S + 7]),
        });
        book.fact(Fact::AnswerWritten {
            turn: 3,
            at_ns: 6 * S,
        });
        book.granted(3, 5 * S + 50);
        book.fact(settled(3, 8 * S));
        assert_eq!(
            book.due(8 * S),
            [format!(
                "turn-clock v=1 boot={BOOT} pid=9 turn=3 attempt=1 loop=off ask=na final_ns=5000000000 ask_ns=na grant_ns=na request_ns=5000000007 first_write_ns=6000000000 outcome=answered"
            )]
        );
    }

    /// The loop on: a request with no ask says `none` for it, and its line
    /// waits for nothing; an ask the Policy never answered waits its 10 s
    /// and says `none` for the grant.
    #[test]
    fn no_ask_and_no_grant_are_none_and_an_unanswered_ask_waits_its_bound() {
        let mut book = Book::new(true, Some(BOOT), 1);
        book.fact(Fact::Worker {
            turn: 1,
            worker: Worker::default(),
        });
        book.fact(settled(1, 2 * S));
        assert_eq!(
            book.due(2 * S),
            [format!(
                "turn-clock v=1 boot={BOOT} pid=1 turn=1 attempt=1 loop=on ask=none final_ns=none ask_ns=none grant_ns=none request_ns=none first_write_ns=none outcome=ended"
            )]
        );
        book.fact(Fact::Asked {
            turn: 2,
            ask: 8,
            at_ns: 3 * S,
        });
        book.fact(Fact::Worker {
            turn: 2,
            worker: Worker {
                final_ns: Some(3 * S - 10),
                sent_ns: Vec::new(),
                held: true,
            },
        });
        book.fact(settled(2, 3 * S + 5));
        assert!(book.due(3 * S + GRANT_WAIT_NS - 1).is_empty());
        let lines = book.due(3 * S + GRANT_WAIT_NS);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].ends_with(
                "turn=2 attempt=1 loop=on ask=8 final_ns=2999999990 ask_ns=3000000000 grant_ns=none request_ns=none first_write_ns=none outcome=held"
            ),
            "{}",
            lines[0]
        );
    }

    /// lamp-policy writes its `grant-clock` lines only while a reader of
    /// this name listens (`lamp_policy::policy::VOICE_CLOCK`): the two names
    /// change together, or the loop's runs lose the Policy's lines.
    #[test]
    fn the_readers_name_is_the_one_the_policy_looks_for() {
        assert_eq!(LISTENER, "voice_turn_clock");
    }

    /// The Policy's answer read before its ask was told: kept for it, and
    /// the line has both; a new run lets such answers go.
    #[test]
    fn a_grant_come_before_its_ask_is_kept_for_it() {
        let mut book = Book::new(true, Some(BOOT), 3);
        book.granted(4, 7 * S + 30);
        book.fact(Fact::Asked {
            turn: 4,
            ask: 9,
            at_ns: 7 * S + 10,
        });
        book.fact(Fact::Worker {
            turn: 4,
            worker: Worker::default(),
        });
        book.fact(settled(4, 7 * S + 50));
        let lines = book.due(7 * S + 60);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains(" ask=9 final_ns=none ask_ns=7000000010 grant_ns=7000000030 "),
            "{}",
            lines[0]
        );
        book.granted(5, 8 * S);
        book.fact(Fact::NewRun);
        book.fact(Fact::Asked {
            turn: 5,
            ask: 1,
            at_ns: 9 * S,
        });
        book.fact(Fact::Worker {
            turn: 5,
            worker: Worker::default(),
        });
        book.fact(settled(5, 9 * S));
        assert!(book.due(9 * S).is_empty(), "the old run's grant is gone");
    }

    /// Two chat attempts of one request (a retry): a line each, the first
    /// `failed` with its own request time, the last with the outcome and the
    /// first write.
    #[test]
    fn each_chat_attempt_of_a_request_is_its_own_line() {
        let mut book = Book::new(true, Some(BOOT), 2);
        book.fact(Fact::Asked {
            turn: 5,
            ask: 12,
            at_ns: 10 * S,
        });
        book.granted(5, 10 * S + 40);
        book.fact(Fact::Worker {
            turn: 5,
            worker: worker(10 * S - 3, &[10 * S + 100, 11 * S]),
        });
        book.fact(Fact::AnswerWritten {
            turn: 5,
            at_ns: 12 * S,
        });
        book.fact(settled(5, 13 * S));
        let lines = book.due(13 * S);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains(" turn=5 attempt=1 loop=on ask=12 final_ns=9999999997 ask_ns=10000000000 grant_ns=10000000040 request_ns=10000000100 first_write_ns=none outcome=failed"), "{}", lines[0]);
        assert!(lines[1].contains(" turn=5 attempt=2 loop=on ask=12 final_ns=9999999997 ask_ns=10000000000 grant_ns=10000000040 request_ns=11000000000 first_write_ns=12000000000 outcome=answered"), "{}", lines[1]);
    }

    /// Each way a request ends, as `turn_finished` says it, is its outcome.
    #[test]
    fn each_end_is_its_outcome() {
        let finished = |settled: bool, outcome: &str| {
            fact_of(
                &json!({"kind":"turn_finished","turn":4,"at_us":9,"settled":settled,"outcome":outcome}),
            )
        };
        let outcome = |fact: Option<Fact>, held: bool, written: bool| {
            let mut book = Book::new(false, Some(BOOT), 1);
            book.fact(Fact::Worker {
                turn: 4,
                worker: Worker {
                    held,
                    ..Worker::default()
                },
            });
            if written {
                book.fact(Fact::AnswerWritten { turn: 4, at_ns: 1 });
            }
            book.fact(fact.expect("a fact"));
            let lines = book.due(10 * S);
            assert_eq!(lines.len(), 1, "{lines:?}");
            lines[0].rsplit_once("outcome=").unwrap().1.to_owned()
        };
        assert_eq!(
            outcome(finished(true, "audio_written_unscored"), false, true),
            "answered"
        );
        assert_eq!(
            outcome(finished(false, "user_interrupted"), false, true),
            "answered"
        );
        assert_eq!(
            outcome(finished(true, "no_audio_answer"), true, false),
            "held"
        );
        assert_eq!(
            outcome(finished(true, "no_audio_answer"), false, false),
            "ended"
        );
        assert_eq!(
            outcome(finished(false, "nothing_said"), false, false),
            "ended"
        );
        assert_eq!(outcome(finished(false, "unclear"), false, false), "held");
        assert_eq!(
            outcome(finished(true, "provider_failed"), false, false),
            "failed"
        );
        assert_eq!(
            outcome(finished(false, "second_route_failed"), false, false),
            "failed"
        );
        assert_eq!(
            outcome(finished(false, "user_interrupted"), false, false),
            "cancelled"
        );
        assert_eq!(
            outcome(finished(false, "privacy_muted"), false, false),
            "cancelled"
        );
        assert_eq!(
            fact_of(&json!({"kind":"session_boot","at_us":1})),
            Some(Fact::NewRun)
        );
        assert_eq!(
            fact_of(&json!({"kind":"speaker_first_write","turn":4,"at_us":1})),
            None
        );
        assert_eq!(fact_of(&json!({"kind":"turn_finished","at_us":1})), None);
    }

    /// A request cancelled before its route's moments came: its line waits
    /// a moment for them, then is written without them. A new run writes
    /// what is open, and its request numbers begin again.
    #[test]
    fn a_line_waits_a_moment_for_the_route_and_a_new_run_writes_what_is_open() {
        let mut book = Book::new(false, Some(BOOT), 1);
        book.fact(Fact::Finished {
            turn: 6,
            at_ns: 20 * S,
            finish: Finish::Cancelled,
        });
        assert!(book.due(20 * S).is_empty());
        let lines = book.due(20 * S + WORKER_WAIT_NS);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("turn=6 attempt=1 loop=off ask=na final_ns=none ask_ns=na grant_ns=na request_ns=none first_write_ns=none outcome=cancelled"), "{}", lines[0]);
        book.fact(Fact::Worker {
            turn: 1,
            worker: worker(30 * S, &[30 * S + 1]),
        });
        book.fact(Fact::NewRun);
        let lines = book.due(30 * S);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("turn=1 attempt=1 "), "{}", lines[0]);
        // Request 6 again, in the new run, is a new line.
        book.fact(Fact::Worker {
            turn: 6,
            worker: Worker::default(),
        });
        book.fact(settled(6, 31 * S));
        assert_eq!(book.due(31 * S).len(), 1);
    }

    /// However many requests never end, the book stays bounded, and an
    /// ended one pushed out still gets its line.
    #[test]
    fn the_open_requests_are_bounded() {
        let mut book = Book::new(false, Some(BOOT), 1);
        book.fact(settled(1, S));
        book.fact(Fact::Worker {
            turn: 1,
            worker: Worker::default(),
        });
        // Not due yet at this clock: no `due` call.
        for turn in 2..200 {
            book.fact(Fact::AnswerWritten { turn, at_ns: S });
        }
        assert!(book.open.len() <= MOST_OPEN);
        let lines = book.due(0);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains(" turn=1 "), "{}", lines[0]);
    }

    /// The second route's moments: the final words and each attempt, kept
    /// by request, and an older request's taken by none.
    #[test]
    fn the_routes_moments_are_kept_by_request() {
        let moments = Moments::default();
        assert_eq!(moments.taken(3), Worker::default());
        moments.final_ready(3);
        moments.sent(3);
        moments.sent(3);
        let taken = moments.taken(3);
        assert!(taken.final_ns.is_some());
        assert_eq!(taken.sent_ns.len(), 2);
        assert!(taken.final_ns <= taken.sent_ns.first().copied());
        assert!(taken.sent_ns[0] <= taken.sent_ns[1]);
        assert!(!taken.held);
        // Request 67 takes 3's slot: 3's moments are gone, 67's fresh.
        moments.held(67);
        assert_eq!(moments.taken(3), Worker::default());
        assert_eq!(
            moments.taken(67),
            Worker {
                held: true,
                ..Worker::default()
            }
        );
        for _ in 0..MOST_ATTEMPTS + 3 {
            moments.sent(9);
        }
        assert_eq!(moments.taken(9).sent_ns.len(), MOST_ATTEMPTS);
    }

    /// The chat client's hand-over counts only while a first round is
    /// polled, for its own request.
    #[tokio::test]
    async fn only_a_first_rounds_hand_over_is_an_attempt() {
        let moments = Arc::new(Moments::default());
        handing();
        let calls = futures_util::stream::poll_fn(|_| {
            handing();
            Poll::Ready(Some(1))
        })
        .take(2);
        let mut round = first_round(Box::pin(calls), Arc::clone(&moments), 11);
        assert_eq!(round.next().await, Some(1));
        assert_eq!(round.next().await, Some(1));
        assert_eq!(moments.taken(11).sent_ns.len(), 2);
        handing();
        assert_eq!(moments.taken(11).sent_ns.len(), 2);
    }

    /// A line keeps its moments' order: a request not between the final
    /// words and the first answer audio, or a grant before its ask, is none.
    #[test]
    fn a_line_keeps_its_moments_in_order() {
        let mut book = Book::new(true, Some(BOOT), 1);
        book.fact(Fact::Asked {
            turn: 2,
            ask: 3,
            at_ns: 50,
        });
        book.granted(2, 40);
        book.fact(Fact::Worker {
            turn: 2,
            worker: worker(10, &[30]),
        });
        // A fixed line written before the model was asked.
        book.fact(Fact::AnswerWritten { turn: 2, at_ns: 20 });
        book.fact(settled(2, 60));
        let lines = book.due(60);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains(" ask=3 final_ns=10 ask_ns=50 grant_ns=none request_ns=none first_write_ns=20 outcome=answered"),
            "{}",
            lines[0]
        );
    }

    /// The chunk holding the answer's first sample, after a cue's, is the
    /// one whose acceptance is the first write, told once.
    #[test]
    fn the_answers_first_write_is_the_chunk_holding_its_first_sample() {
        let mut write = AnswerWrite::default();
        // A cue's 300 samples, then the answer's behind them.
        write.appended(0, 300);
        write.taking(0, 240);
        write.handed_as(1);
        assert!(!write.accepted(1));
        write.taking(240, 240);
        write.handed_as(2);
        write.taking(480, 240);
        write.handed_as(3);
        assert!(!write.accepted(3));
        assert!(write.accepted(2));
        assert!(!write.accepted(2));
        // An answer with no cue: its first chunk.
        let mut write = AnswerWrite::default();
        write.appended(0, 0);
        write.appended(0, 480);
        write.taking(0, 240);
        write.handed_as(1);
        assert!(write.accepted(1));
    }

    /// The thread: each line handed on once, the Policy's decision read from
    /// the bus as the grant, and what is open written as the voice stops.
    #[test]
    fn the_thread_writes_each_line_once_with_the_grant_from_the_bus() {
        let root = std::path::PathBuf::from(format!("/tmp/tc-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let decisions = bus
            .subscribe_typed(Decision::TOPIC, LISTENER, Decision::TYPE)
            .unwrap();
        let mut out = bus
            .publisher_declared(Decision::TOPIC, &Decision::declaration(), "policy")
            .unwrap();
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let saying = Arc::clone(&said);
        let mut clock = TurnClock::start(
            Book::new(true, Some(BOOT), 5),
            Some(decisions),
            move |line| saying.lock().unwrap().push(line.to_owned()),
        );
        let asked = lamp_ipc::monotonic_ns();
        clock.tell(Fact::Asked {
            turn: 2,
            ask: 6,
            at_ns: asked,
        });
        clock.tell(Fact::Worker {
            turn: 2,
            worker: worker(asked - 5, &[asked + 5]),
        });
        clock.tell(settled(2, asked + 10));
        // Unfinished at the stop: written as it stands.
        clock.tell(Fact::Worker {
            turn: 3,
            worker: Worker::default(),
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(said.lock().unwrap().is_empty(), "waits for the grant");
        let decision = Decision {
            about: crate::policy_ask::ATTENTION.into(),
            choice: "answer".into(),
            probability: 0.8,
            answers: Default::default(),
            by: "rule".into(),
            took_ms: 1,
            shadow: true,
            request: Some(2),
            task: None,
            arrival: None,
            ask: None,
            proposal: None,
        };
        out.publish_json(lamp_ipc::monotonic_us(), &decision)
            .unwrap();
        let began = std::time::Instant::now();
        while said.lock().unwrap().is_empty() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        {
            let said = said.lock().unwrap();
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].contains(" turn=2 attempt=1 loop=on ask=6 "),
                "{}",
                said[0]
            );
            assert!(!said[0].contains("grant_ns=none"), "{}", said[0]);
        }
        clock.finish(Duration::from_secs(5));
        let said = said.lock().unwrap();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[1].contains(" turn=3 attempt=1 ") && said[1].ends_with("outcome=cancelled"),
            "{}",
            said[1]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
