//! The memory's nightly pass, done by the voice (`LAMP_MEMORY_NIGHTLY`,
//! the memory owner's extraction plan C, step B, 3 Nov). The night runner
//! is adapted from the Tiers night (`tiers_night`, #5000, on Tiers' own
//! bounds from the first builder on #4710), ported to Days.
//!
//! lamp-memory runs with no network, so the pass is split: for each known
//! person heard on an earlier day, the voice asks Days for that day's
//! bounded input (`nightly_prepare`), sends it to the lamp's model through
//! the relay (the same client the voice's replies use), and gives the
//! model's proposal back (`nightly_apply`), where Days checks each item
//! alone and keeps the good ones. The contract is
//! `docs/memory.md` "The nightly pass".
//!
//! Only with `LAMP_MEMORY_NIGHTLY=on` in the voice's environment, the
//! memory's socket, the second route's file and its relay
//! (`deepseek_base_url`): then one thread of its own, which every
//! [`LOOK_EVERY`] does nothing unless all of these hold:
//!
//! - it is the lamp's night ([`NIGHT_FROM_HOUR`] to [`NIGHT_UNTIL_HOUR`],
//!   local);
//! - nobody has spoken or written to the lamp for [`QUIET_FOR`], or what
//!   [`QUIET_ENVIRONMENT`] sets ([`stir`],
//!   called where the voice hears speech and where it hands a line on);
//! - the privacy slide is open and has been told within [`OPEN_FRESH`]
//!   ([`privacy`], from the privacy gate);
//! - this night's calls, bytes and tokens are under [`NIGHT_CALLS`],
//!   [`NIGHT_BYTES`] and [`NIGHT_TOKENS`].
//!
//! Only a known person's own scope ([`lamp_msgs::known::is_person_id`]):
//! never the room, a rules scope or a guest. The people are those the
//! eyes knew at the lamp ([`Lamp::at_lamp`]) when someone had spoken since
//! the night thread's last look (every [`LOOK_EVERY`], off the turn's
//! path; the memory's writer runs in the route workers, so this is how the
//! voice's own process learns who talked), on a day before today, at most
//! [`MOST_PENDING`] of them, at most [`DAYS_BACK`] days back; held in
//! memory only, so a restart loses that day's list. Days itself keeps only
//! the person's own records with their own words.
//!
//! A call is bounded by [`CALL_TIMEOUT`] and stops at once, the call in
//! flight dropped and nothing applied, when anyone speaks, a line is
//! handed on, or the slide closes; the batch is asked again after the next
//! quiet (Days gives the same job back). A reply the voice cannot read, or
//! a call that timed out, is applied as an empty proposal, which closes the
//! job with nothing kept, so nothing is retried in a loop. With
//! [`RETRY_ENVIRONMENT`] on, such a job is first asked once more, as an
//! interrupted call is, after the next quiet and within the night's caps;
//! only a second failure closes it empty. Nothing of it is
//! ever said or shown: the module has no speech, ring or bus of its own.
//!
//! With [`ANY_QUIET_ENVIRONMENT`] on too (#9396, a proposal), the hours
//! are dropped: at any hour, once a day has ended, at the first look where
//! the quiet, the slide and the budget hold, the budget counted per local
//! day with the same caps; weekly chapters follow the same gate. From the
//! thread's first look the voice also asks Days who talked on days not yet
//! passed (`nightly_pending`, ids and days only) and merges it, so a
//! restart loses no day; with no answer it asks again at each later look,
//! and an older memory's `unknown_op` leaves the list as this run hears
//! it. Off, the hours hold and Days is not asked.
//!
//! Off, none of it runs and [`stir`] and [`privacy`] are one atomic load. The day's words are held only for the call and never
//! journalled: the journal has counts per kind and reason, never text or a
//! person's id.
use futures_util::{FutureExt, future::LocalBoxFuture};
use lamp_local_time::LocalTime;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

/// The whole pass: `on` only.
pub const ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY";
/// Patterns asked for and sent `patterns:true`: `on` only.
pub const PATTERNS_ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY_PATTERNS";
/// Feelings asked for and sent `feelings:true`: `on` only.
pub const FEELINGS_ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY_FEELINGS";
/// Weekly chapters (B2): `on` only, and only with [`ENVIRONMENT`] on. Each
/// known person heard in a week gets one call for that week's chapter, the
/// first night after it ends, after that night's days; and a recall of
/// theirs naming a day or span is told their chapters of it
/// ([`chapters_on`]).
pub const CHAPTERS_ENVIRONMENT: &str = "LAMP_MEMORY_WEEKLY_CHAPTERS";
/// A day's call that timed out or gave a reply that did not read is asked
/// once more before its job is closed empty: `on` only (#9378).
pub const RETRY_ENVIRONMENT: &str = "LAMP_NIGHTLY_RETRY_ONCE";
/// The night at any quiet window after a day ends, and who talked rebuilt
/// from Days at the thread's start (#9396): `on` only, with [`ENVIRONMENT`]
/// on; off unless set.
pub const ANY_QUIET_ENVIRONMENT: &str = "LAMP_NIGHTLY_ANY_QUIET";
/// Nightly summaries (#9395, a proposal): `on` only, and only with
/// [`ENVIRONMENT`] on. A known person with a day applied tonight gets one
/// call for their summary, after their days; the owner's days and summary
/// come first, and while they wait the night's last call is theirs.
pub const SUMMARY_ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY_SUMMARY";
/// Settle (#9682, a proposal): `on` only, and only with [`ENVIRONMENT`]
/// on. A day's prepare also gives the person's older facts, profile lines
/// and kept things like its records (`similar`), in the same call, and
/// each new fact or profile line says how it settles against them: add,
/// update (the old one superseded), retire (superseded, nothing new) or
/// skip (a duplicate). Sent `settle:true` to Days only when on.
pub const SETTLE_ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY_SETTLE";
/// Knowledge (#9425, the approved proposal): `on` only, and only with
/// [`ENVIRONMENT`] and [`PATTERNS_ENVIRONMENT`] on. A day's prepare also
/// gives the person's live patterns, and the prompt asks for one seen
/// again in its same words, citing the day's records and the pattern; Days
/// then adds those records and their day to it, so a habit's evidence
/// builds up over weeks. Sent `knowledge:true` to Days only when on.
pub const HABIT_WEEKS_ENVIRONMENT: &str = "LAMP_MEMORY_HABIT_WEEKS";
/// A week waits for its chapter this many days after its Sunday at most.
pub const WEEKS_BACK: i64 = 7;
/// The drop reasons Days counts for a chapter; any other key is not read.
pub const CHAPTER_REASONS: [&str; 7] = [
    "shape",
    "unknown_source",
    "forgotten",
    "grounded",
    "private_kind",
    "full",
    "done",
];
/// The night's hours, local.
pub const NIGHT_FROM_HOUR: u8 = 3;
pub const NIGHT_UNTIL_HOUR: u8 = 6;
/// No line heard or handed on for this long: the lamp is idle.
pub const QUIET_FOR: Duration = Duration::from_secs(20 * 60);
/// Where the voice reads the quiet in place of [`QUIET_FOR`], a whole
/// number of seconds from [`QUIET_LEAST`] to [`QUIET_MOST`], so a row can
/// see a pass start by itself in minutes (Leo, 3 Dec). Anything else is
/// said once at the thread's start, and [`QUIET_FOR`] holds.
pub const QUIET_ENVIRONMENT: &str = "LAMP_MEMORY_NIGHTLY_QUIET_S";
/// The shortest quiet the setting takes: under it, a pause in talk would
/// pass for idle.
pub const QUIET_LEAST: Duration = Duration::from_secs(60);
/// The longest: past it, a lamp with any daytime talk would not run.
pub const QUIET_MOST: Duration = Duration::from_secs(4 * 3_600);
/// The privacy slide counts as open only when told so this recently.
pub const OPEN_FRESH: Duration = Duration::from_secs(1);
/// How often the thread looks whether it may work, with nothing in hand.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);
/// The most one model call may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// A night's calls, bytes (prompt and reply) and tokens at most. The
/// tokens are the relay's own count (`usage`) when it gives one, else one
/// token a byte; before a call, its prompt's bytes over [`BYTES_A_TOKEN`]
/// plus [`REPLY_TOKENS`] must fit what is left.
pub const NIGHT_CALLS: u32 = 16;
pub const NIGHT_BYTES: u64 = 1 << 20;
pub const NIGHT_TOKENS: u64 = 200_000;
pub const BYTES_A_TOKEN: u64 = 3;
pub const REPLY_TOKENS: u64 = 8_192;
/// How long the memory's socket is waited for a prepare or an apply.
pub const MEMORY_WAIT: Duration = Duration::from_secs(3);
/// A prepare's answer at most: Days' 64 KiB input and its framing.
pub const MOST_PREPARE_BYTES: u64 = 80 * 1024;
/// A model reply at most: what still fits Days' 64 KiB request line.
pub const MOST_REPLY_BYTES: usize = 60 * 1024;
/// Days' request line at most (`lamp_memory::protocol::MOST_LINE_BYTES`).
pub const MOST_LINE_BYTES: usize = 64 * 1024;
/// People and days waiting for a pass at most, and how many days back.
pub const MOST_PENDING: usize = 32;
/// Mirrored by `lamp_memory::nightly::DAYS_BACK`, the days a forget marks
/// for the night, and pinned equal by lamp-memory's
/// `tests/nightly_days_back.rs`.
pub const DAYS_BACK: i64 = 3;
/// How often a call in flight looks whether it must stop.
const STOP_CHECK: Duration = Duration::from_millis(20);

/// The item kinds of an apply's answer, in Days' order.
pub const KINDS: [&str; 6] = ["episode", "fact", "profile", "pattern", "ahead", "feeling"];
/// The drop reasons Days counts; any other key is not read.
pub const REASONS: [&str; 18] = [
    "shape",
    "unknown_source",
    "forgotten",
    "lamp_words",
    "question",
    "restates",
    "private_kind",
    "range",
    "days",
    "date",
    "supersede",
    "profile_cap",
    "off",
    "too_many",
    "full",
    "fingerprint",
    "skip",
    "retire",
];

static ON: AtomicBool = AtomicBool::new(false);
static CHAPTERS: AtomicBool = AtomicBool::new(false);

/// Whether a recall is told chapters: [`CHAPTERS_ENVIRONMENT`] and
/// [`ENVIRONMENT`] both `on` when the voice started. Off, one load.
pub fn chapters_on() -> bool {
    CHAPTERS.load(Ordering::Relaxed)
}

/// A route's worker's own [`chapters_on`]: its recall runs there, in a
/// cleared environment where no night starts, so it reads
/// [`CHAPTERS_ENVIRONMENT`] and [`ENVIRONMENT`] itself, both `on` as
/// `worker_command` passes them. Only ever switches it on, never off.
pub fn chapters_from_environment() {
    let on = |name: &str| switched_on(std::env::var(name).ok().as_deref());
    if on(ENVIRONMENT) && on(CHAPTERS_ENVIRONMENT) {
        CHAPTERS.store(true, Ordering::Relaxed);
    }
}
/// Speech, a line, or the slide closing: each moves it on.
static STIRS: AtomicU64 = AtomicU64::new(0);
static LAST_STIR_US: AtomicU64 = AtomicU64::new(0);
static OPEN_AT_US: AtomicU64 = AtomicU64::new(0);

/// Someone spoke, or a line was handed on: the night stops at once and
/// waits for its quiet ([`Bounds::quiet_for`]) again. Off, one load.
pub fn stir() {
    if ON.load(Ordering::Relaxed) {
        LAST_STIR_US.store(lamp_ipc::monotonic_us(), Ordering::Relaxed);
        STIRS.fetch_add(1, Ordering::Relaxed);
    }
}

/// The privacy gate's latest: open (input allowed) or not. Closed stops a
/// call in flight at once. Off, one load.
pub fn privacy(open: bool) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    if open {
        OPEN_AT_US.store(lamp_ipc::monotonic_us(), Ordering::Relaxed);
    } else if OPEN_AT_US.swap(0, Ordering::Relaxed) != 0 {
        STIRS.fetch_add(1, Ordering::Relaxed);
    }
}

/// The quiet for [`QUIET_ENVIRONMENT`]'s value: unset, [`QUIET_FOR`]; a
/// whole number of seconds in [`QUIET_LEAST`]..=[`QUIET_MOST`], that; any
/// other, `None`.
pub fn quiet_of(value: Option<&str>) -> Option<Duration> {
    let Some(value) = value else {
        return Some(QUIET_FOR);
    };
    let quiet = Duration::from_secs(value.trim().parse().ok()?);
    (QUIET_LEAST..=QUIET_MOST).contains(&quiet).then_some(quiet)
}

/// Whether a switch's value is `on`.
pub fn switched_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// What the lamp is doing, as the night reads it.
pub trait Lamp: Send {
    /// Moves on with every stir and every closing of the slide.
    fn stirs(&self) -> u64;
    fn quiet_for(&self) -> Duration;
    /// The slide open, and told so within [`OPEN_FRESH`].
    fn open(&self) -> bool;
    /// The memory's id of the known person the eyes see at the lamp now.
    fn at_lamp(&self) -> Option<String>;
    /// The lamp's owner's memory ids, none when it has no owner.
    fn owners(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The lamp as [`stir`] and [`privacy`] tell it, and the eyes' known file.
pub struct Told;
impl Lamp for Told {
    fn stirs(&self) -> u64 {
        STIRS.load(Ordering::Relaxed)
    }
    fn quiet_for(&self) -> Duration {
        let since = lamp_ipc::monotonic_us().saturating_sub(LAST_STIR_US.load(Ordering::Relaxed));
        Duration::from_micros(since)
    }
    fn open(&self) -> bool {
        let at = OPEN_AT_US.load(Ordering::Relaxed);
        at != 0 && lamp_ipc::monotonic_us().saturating_sub(at) < OPEN_FRESH.as_micros() as u64
    }
    fn at_lamp(&self) -> Option<String> {
        crate::known_faces::known_from_environment()
            .map(|name| crate::known_faces::memory_person(&name))
    }
    fn owners(&self) -> Vec<String> {
        crate::person::owner_ids()
    }
}

/// Days' two nightly ops: each takes the request line and gives Days'
/// answer, or nothing when none came.
pub trait Memory: Send {
    fn prepare(&mut self, line: &Value) -> Option<Value>;
    fn apply(&mut self, line: &Value) -> Option<Value>;
    /// A weekly chapter's op (`weekly_prepare`, `weekly_apply`); none
    /// unless Days has them.
    fn weekly(&mut self, _line: &Value) -> Option<Value> {
        None
    }
    /// `nightly_pending` (#9396); none unless Days has it.
    fn pending(&mut self, _line: &Value) -> Option<Value> {
        None
    }
    /// A summary's op (`summary_prepare`, `summary_apply`); none unless
    /// Days has them.
    fn summary(&mut self, _line: &Value) -> Option<Value> {
        None
    }
}

/// Days on its socket.
pub struct Socket(pub PathBuf);
impl Memory for Socket {
    fn prepare(&mut self, line: &Value) -> Option<Value> {
        crate::tools::exchange_up_to(&self.0, line, MEMORY_WAIT, MOST_PREPARE_BYTES)
    }
    fn apply(&mut self, line: &Value) -> Option<Value> {
        crate::tools::exchange(&self.0, line, MEMORY_WAIT)
    }
    fn weekly(&mut self, line: &Value) -> Option<Value> {
        crate::tools::exchange_up_to(&self.0, line, MEMORY_WAIT, MOST_PREPARE_BYTES)
    }
    fn pending(&mut self, line: &Value) -> Option<Value> {
        crate::tools::exchange_up_to(&self.0, line, MEMORY_WAIT, MOST_PREPARE_BYTES)
    }
    fn summary(&mut self, line: &Value) -> Option<Value> {
        crate::tools::exchange_up_to(&self.0, line, MEMORY_WAIT, MOST_PREPARE_BYTES)
    }
}

/// The Monday (days since 1970-01-01) of the week of local day `day`.
pub fn monday_of(day: i64) -> i64 {
    // 1970-01-01 was a Thursday.
    day - (day + 3).rem_euclid(7)
}

/// The `nightly_prepare` line for `person`'s `day` (`YYYY-MM-DD`), after
/// record `after_id`; `settle:true` only with [`SETTLE_ENVIRONMENT`] on,
/// `knowledge:true` only with [`HABIT_WEEKS_ENVIRONMENT`] on.
pub fn prepare_line(person: &str, day: &str, after_id: u64, switches: Switches) -> Value {
    let mut line = json!({"op":"nightly_prepare","person":person,"day":day,"after_id":after_id});
    if switches.settle {
        line["settle"] = json!(true);
    }
    if switches.knowledge {
        line["knowledge"] = json!(true);
    }
    line
}

/// The `nightly_apply` line: the switches passed through as the contract
/// says, and the proposal as the model gave it. A line over Days'
/// [`MOST_LINE_BYTES`] carries an empty proposal instead, which closes the
/// job with nothing kept.
pub fn apply_line(person: &str, job: &str, switches: Switches, proposal: Value) -> Value {
    let line = |proposal| {
        let mut line = json!({"op":"nightly_apply","person":person,"job":job,
            "patterns":switches.patterns,"feelings":switches.feelings,"proposal":proposal});
        if switches.settle {
            line["settle"] = json!(true);
        }
        if switches.knowledge {
            line["knowledge"] = json!(true);
        }
        line
    };
    let full = line(proposal);
    if full.to_string().len() < MOST_LINE_BYTES {
        full
    } else {
        line(json!({}))
    }
}

/// What a prepare gave: the job, the model's input, and where the next
/// batch of the day starts when there is one.
#[derive(Debug, PartialEq)]
pub struct Prepared {
    pub job: String,
    pub input: Value,
    /// The last record's id, when Days said `more:true`.
    pub more_after: Option<u64>,
}

/// A prepare Days refused, or answered not as the contract has it.
#[derive(Debug, PartialEq, Eq)]
pub struct Refused;

/// A prepare's answer read: a job, `Ok(None)` for `"reason":"nothing"`,
/// or [`Refused`].
pub fn prepared_of(answer: &Value) -> Result<Option<Prepared>, Refused> {
    if answer["ok"] != true {
        return Err(Refused);
    }
    if answer.get("input").is_none() && answer["reason"] == "nothing" {
        return Ok(None);
    }
    let input = answer
        .get("input")
        .filter(|input| input.is_object())
        .ok_or(Refused)?;
    let job = input["job"]
        .as_str()
        .filter(|job| !job.is_empty())
        .ok_or(Refused)?;
    let records = input["records"].as_array().ok_or(Refused)?;
    let last = records
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .max();
    let more_after = if input["more"] == true { last } else { None };
    Ok(Some(Prepared {
        job: job.to_owned(),
        input: input.clone(),
        more_after,
    }))
}

/// An apply's counts: accepted and dropped per kind ([`KINDS`]) and the
/// drop reasons ([`REASONS`]). Only these keys and whole numbers are read,
/// so nothing else of an answer can reach the journal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub accepted: [u64; 6],
    pub dropped: [u64; 6],
    pub reasons: [u64; 16],
}

impl Counts {
    pub fn of(answer: &Value) -> Option<Self> {
        if answer["ok"] != true {
            return None;
        }
        let read = |object: &Value, keys: &[&str], into: &mut [u64]| {
            for (key, count) in keys.iter().zip(into.iter_mut()) {
                *count = object[key].as_u64().unwrap_or(0);
            }
        };
        let mut counts = Self::default();
        read(&answer["accepted"], &KINDS, &mut counts.accepted);
        read(&answer["dropped"], &KINDS, &mut counts.dropped);
        read(&answer["reasons"], &REASONS, &mut counts.reasons);
        Some(counts)
    }

    pub fn accepted_total(&self) -> u64 {
        self.accepted.iter().sum()
    }

    pub fn dropped_total(&self) -> u64 {
        self.dropped.iter().sum()
    }

    /// The journal's words: kinds and reasons with their counts.
    pub fn told(&self) -> String {
        format!(
            "accepted {} ({}), dropped {} ({}), reasons {}",
            self.accepted_total(),
            nonzero(&KINDS, &self.accepted),
            self.dropped_total(),
            nonzero(&KINDS, &self.dropped),
            self.reasons_told()
        )
    }

    /// The drop reasons counted, or `none`.
    pub fn reasons_told(&self) -> String {
        nonzero(&REASONS, &self.reasons)
    }
}

/// `keys` with their counts, those above 0 only, or `none`.
fn nonzero(keys: &[&str], counts: &[u64]) -> String {
    let said: Vec<String> = keys
        .iter()
        .zip(counts)
        .filter(|(_, count)| **count > 0)
        .map(|(key, count)| format!("{key} {count}"))
        .collect();
    if said.is_empty() {
        "none".to_owned()
    } else {
        said.join(", ")
    }
}

/// The two sensitive kinds' switches, passed through to apply, and
/// settle's ([`SETTLE_ENVIRONMENT`]) and knowledge's
/// ([`HABIT_WEEKS_ENVIRONMENT`]), passed to prepare and apply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub patterns: bool,
    pub feelings: bool,
    pub settle: bool,
    pub knowledge: bool,
}

impl Switches {
    pub fn from_environment() -> Self {
        let on = |name| switched_on(std::env::var(name).ok().as_deref());
        Self {
            patterns: on(PATTERNS_ENVIRONMENT),
            feelings: on(FEELINGS_ENVIRONMENT),
            settle: on(SETTLE_ENVIRONMENT),
            // Knowledge grows patterns: without them it has none to grow.
            knowledge: on(HABIT_WEEKS_ENVIRONMENT) && on(PATTERNS_ENVIRONMENT),
        }
    }
}

/// What a model call gave: its text, and the tokens the service counted.
pub struct Reply {
    pub text: String,
    pub tokens: Option<u64>,
}

/// A model call in flight.
pub type Asked<'a> = LocalBoxFuture<'a, Option<Reply>>;

/// The night's model. Its future is dropped to stop a call in flight.
pub trait Model: Send {
    fn ask<'a>(&'a self, system: &'a str, input: &'a str) -> Asked<'a>;
}

/// The relay's DeepSeek, thinking off, as the memory's observation pass
/// asks it (`second_provider::worker::observer_at`).
pub struct Relay(pub crate::second_provider::net::Chat);
impl Model for Relay {
    fn ask<'a>(&'a self, system: &'a str, input: &'a str) -> Asked<'a> {
        use crate::second_provider::net::{ChatEvent, Message};
        async move {
            let mut stream = self
                .0
                .send(&[
                    Message::system(system.to_owned()),
                    Message::user(input.to_owned()),
                ])
                .await
                .ok()?;
            let mut text = String::new();
            while let Some(event) = stream.next().await.ok()? {
                match event {
                    ChatEvent::Text(piece) => {
                        text.push_str(&piece);
                        if text.len() > MOST_REPLY_BYTES {
                            return None;
                        }
                    }
                    ChatEvent::Done => break,
                    _ => {}
                }
            }
            let count = |pointer: &str| stream.usage()?.pointer(pointer)?.as_u64();
            let tokens = count("/prompt_tokens")
                .zip(count("/completion_tokens"))
                .map(|(prompt, completion)| prompt + completion);
            Some(Reply { text, tokens })
        }
        .boxed_local()
    }
}

/// A night's bounds.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub calls: u32,
    pub bytes: u64,
    pub tokens: u64,
    pub timeout: Duration,
    pub quiet_for: Duration,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            calls: NIGHT_CALLS,
            bytes: NIGHT_BYTES,
            tokens: NIGHT_TOKENS,
            timeout: CALL_TIMEOUT,
            quiet_for: QUIET_FOR,
        }
    }
}

/// What one look did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Not the night, not quiet, or the slide closed: nothing asked.
    Waiting,
    /// This night's calls, bytes or tokens are spent.
    Spent,
    /// Nobody heard on an earlier day is waiting.
    NoWork,
    /// Days had nothing of that person's day.
    Nothing,
    /// Days refused the prepare, or gave no answer: that day is let go.
    Refused,
    /// The proposal was applied; Days' counts.
    Applied(Box<Counts>),
    /// A week's chapter was applied: kept or not, and Days' drop reasons
    /// ([`CHAPTER_REASONS`] only).
    Chapter { kept: bool, reasons: String },
    /// A person's summary was applied: kept or not, and Days' drop reasons
    /// ([`summary::SUMMARY_REASONS`] only).
    Summary { kept: bool, reasons: String },
    /// The proposal could not be read, or the call timed out: applied
    /// empty, which closes the job with nothing kept.
    Emptied(Emptied),
    /// The call timed out or its reply did not read, a first time for this
    /// job ([`RETRY_ENVIRONMENT`]): nothing applied, asked once more after
    /// the next quiet, as after [`Step::Stopped`].
    Retrying(Emptied),
    /// Applied, but Days' answer was not read.
    Unanswered,
    /// Someone spoke or the slide closed during the call: dropped, nothing
    /// applied, asked again after the next quiet.
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emptied {
    TimedOut,
    Unread,
}

pub struct Night<M, L, K> {
    pub memory: M,
    pub lamp: L,
    pub model: K,
    pub bounds: Bounds,
    pub switches: Switches,
    /// Unix ms.
    pub clock: Box<dyn Fn() -> u64 + Send>,
    pub local: LocalTime,
    night: i64,
    calls: u32,
    bytes: u64,
    tokens: u64,
    /// (local day, person) waiting for a pass, oldest day first.
    pending: BTreeSet<(i64, String)>,
    /// Each part-done (day, person)'s next batch: its after id. One per
    /// day, so a day the owner's goes ahead of resumes where it was.
    after: BTreeMap<(i64, String), u64>,
    /// Weekly chapters ([`CHAPTERS_ENVIRONMENT`]): off by default.
    pub chapters: bool,
    /// (the week's Monday, person) waiting for a chapter.
    weeks: BTreeSet<(i64, String)>,
    /// A day's failed call asked once more ([`RETRY_ENVIRONMENT`]): off by
    /// default.
    pub retry_once: bool,
    /// The jobs whose call failed once, each until it is applied or closed
    /// empty (another job between them keeps it). In memory only: a restart loses it
    /// (and the pending days with it), so a job may at most be tried afresh
    /// after one, never in a loop.
    failed_once: BTreeSet<String>,
    /// [`ANY_QUIET_ENVIRONMENT`]: off by default.
    pub any_quiet: bool,
    /// Days answered `nightly_pending` (or has no such op): not asked again.
    rebuilt: bool,
    /// Nightly summaries ([`SUMMARY_ENVIRONMENT`]): off by default.
    pub summaries: bool,
    /// People with a day applied tonight, waiting for their summary, and
    /// those whose summary was asked tonight.
    due: BTreeSet<String>,
    summed: BTreeSet<String>,
    /// The lamp's stirs at the last look.
    seen_stirs: u64,
    runtime: tokio::runtime::Runtime,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
}

impl<M: Memory, L: Lamp, K: Model> Night<M, L, K> {
    pub fn new(memory: M, lamp: L, model: K, local: LocalTime) -> std::io::Result<Self> {
        Ok(Self {
            memory,
            lamp,
            model,
            bounds: Bounds::default(),
            switches: Switches::default(),
            clock: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64)
            }),
            local,
            night: i64::MIN,
            calls: 0,
            bytes: 0,
            tokens: 0,
            pending: BTreeSet::new(),
            after: BTreeMap::new(),
            chapters: false,
            weeks: BTreeSet::new(),
            retry_once: false,
            failed_once: BTreeSet::new(),
            any_quiet: false,
            rebuilt: false,
            summaries: false,
            due: BTreeSet::new(),
            summed: BTreeSet::new(),
            seen_stirs: 0,
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .enable_io()
                .build()?,
            log: Arc::new(|line| eprintln!("lamp-voice: {line}")),
        })
    }

    /// This night's calls, bytes and tokens so far.
    pub fn spent(&self) -> (u32, u64, u64) {
        (self.calls, self.bytes, self.tokens)
    }

    /// How many person-days wait for a pass.
    pub fn waiting(&self) -> usize {
        self.pending.len()
    }

    fn may_work(&self) -> bool {
        self.lamp.open() && self.lamp.quiet_for() >= self.bounds.quiet_for
    }

    /// `person` talked at `at_unix_ms`: their day waits for a pass. Only a
    /// known person's id ([`lamp_msgs::known::is_person_id`]).
    pub fn note(&mut self, person: &str, at_unix_ms: u64) {
        self.note_day(person, self.local.day(at_unix_ms));
    }

    fn note_day(&mut self, person: &str, day: i64) {
        if lamp_msgs::known::is_person_id(person) {
            self.pending.insert((day, person.to_owned()));
            if self.chapters {
                self.weeks.insert((monday_of(day), person.to_owned()));
            }
        }
    }

    /// Who talked since the last look, as days to pass: the known person
    /// at the lamp when the stirs moved on; only days within [`DAYS_BACK`],
    /// at most [`MOST_PENDING`], the oldest let go first.
    fn take_heard(&mut self, now: u64, today: i64) {
        let stirs = self.lamp.stirs();
        if stirs != self.seen_stirs {
            self.seen_stirs = stirs;
            if let Some(person) = self.lamp.at_lamp() {
                self.note(&person, now);
            }
        }
        self.pending
            .retain(|(day, _)| *day >= today - DAYS_BACK && *day <= today);
        while self.pending.len() > MOST_PENDING {
            self.pending.pop_first();
        }
        self.weeks
            .retain(|(monday, _)| *monday + 6 >= today - WEEKS_BACK && *monday <= today);
        while self.weeks.len() > MOST_PENDING {
            self.weeks.pop_first();
        }
    }

    /// With [`ANY_QUIET_ENVIRONMENT`], at each look until Days answers:
    /// Days' known persons' days not yet passed (`nightly_pending`) join
    /// the list, so a restart loses no day. Only days within [`DAYS_BACK`].
    /// No answer (Days not listening yet, at boot) leaves it owed for the
    /// next look; `ok:true` or an older memory's `unknown_op` ends it, the
    /// latter adding nothing. Off, Days is not asked.
    pub fn rebuild(&mut self) {
        if !self.any_quiet || self.rebuilt {
            return;
        }
        let Some(answer) = self
            .memory
            .pending(&json!({"op":"nightly_pending","days_back":DAYS_BACK}))
        else {
            return;
        };
        if answer["ok"] != true && answer["error"] != "unknown_op" {
            return;
        }
        self.rebuilt = true;
        let Some(listed) = answer["pending"]
            .as_array()
            .filter(|_| answer["ok"] == true)
        else {
            return (self.log)(
                "nightly: the memory gave no pending days; who talked is this run's",
            );
        };
        let today = self.local.day((self.clock)());
        let before = self.pending.len();
        for item in listed {
            let (Some(person), Some(name)) = (item["person"].as_str(), item["day"].as_str()) else {
                continue;
            };
            if let Some(day) = (today - DAYS_BACK..=today).find(|day| day_name(*day) == name) {
                self.note_day(person, day);
            }
        }
        (self.log)(&format!(
            "nightly: {} person-days waiting from the memory",
            self.pending.len() - before
        ));
    }

    /// How many person-weeks wait for a chapter.
    pub fn weeks_waiting(&self) -> usize {
        self.weeks.len()
    }

    /// The day `day` is done for `person`: its batches all applied, or let
    /// go.
    fn done(&mut self, day: i64, person: &str) {
        self.pending.remove(&(day, person.to_owned()));
        self.after.remove(&(day, person.to_owned()));
    }

    /// One look: at most one batch prepared, asked and applied.
    pub fn step(&mut self) -> Step {
        self.rebuild();
        let now = (self.clock)();
        let today = self.local.day(now);
        self.take_heard(now, today);
        // With any_quiet, any hour: only days before today are passed.
        // HOOK (#9396, #9372): with LAMP_DESK_OWNER_HOLD on, an any_quiet
        // look should also wait while someone is at the desk
        // (`crate::at_desk`), once #9372 merges; not wired yet.
        if !self.any_quiet
            && !(NIGHT_FROM_HOUR..NIGHT_UNTIL_HOUR).contains(&self.local.hour_of_day(now))
        {
            return Step::Waiting;
        }
        if today != self.night {
            self.night = today;
            (self.calls, self.bytes, self.tokens) = (0, 0, 0);
            self.due.clear();
            self.summed.clear();
        }
        if !self.may_work() {
            return Step::Waiting;
        }
        if self.calls >= self.bounds.calls
            || self.bytes >= self.bounds.bytes
            || self.tokens >= self.bounds.tokens
        {
            return Step::Spent;
        }
        let owners = if self.summaries {
            self.lamp.owners()
        } else {
            Vec::new()
        };
        if let Some(person) = self.summary_next(today, &owners) {
            return self.summary(&person, owners.contains(&person));
        }
        // The night's last call is the owner's summary's while it may come:
        // theirs now if a day of theirs was applied, else no other work.
        if self.owner_waits(today, &owners) && self.calls + 1 >= self.bounds.calls {
            return match owners.iter().find(|owner| self.due.contains(*owner)) {
                Some(owner) => self.summary(owner, true),
                None => Step::Spent,
            };
        }
        let next = if owners.is_empty() {
            self.pending.iter().find(|(day, _)| *day < today)
        } else {
            // The owner's days first.
            self.pending
                .iter()
                .filter(|(day, _)| *day < today)
                .min_by_key(|(day, person)| (!owners.contains(person), *day))
        };
        let Some((day, person)) = next.cloned() else {
            // The days done: a week over waits for its chapter.
            let week = self
                .weeks
                .iter()
                .find(|(monday, _)| *monday + 6 < today)
                .cloned();
            return match week {
                Some((monday, person)) if self.chapters => self.chapter(monday, &person),
                _ => Step::NoWork,
            };
        };
        let after_id = self.after.get(&(day, person.clone())).copied().unwrap_or(0);
        let stirs = self.lamp.stirs();
        let prepared = self
            .memory
            .prepare(&prepare_line(
                &person,
                &day_name(day),
                after_id,
                self.switches,
            ))
            .ok_or(Refused)
            .and_then(|answer| prepared_of(&answer));
        let prepared = match prepared {
            Ok(Some(prepared)) => prepared,
            Ok(None) => {
                self.done(day, &person);
                return self.told(Step::Nothing);
            }
            Err(Refused) => {
                self.done(day, &person);
                return self.told(Step::Refused);
            }
        };
        let system = crate::nightly_prompt::system(self.switches);
        let input = crate::nightly_prompt::user(&prepared.input);
        let (proposal, emptied) = match self.ask(&system, &input, stirs) {
            Ok(asked) => asked,
            Err(step) => return self.told(step),
        };
        if let Some(why) = emptied
            && self.retry_once
            && self.failed_once.insert(prepared.job.clone())
        {
            // As an interrupted call: nothing applied, the day and its
            // batch kept, and Days gives the same job back at the next look.
            return self.told(Step::Retrying(why));
        }
        // Applied or closed empty: the job is no longer owed its retry.
        self.failed_once.remove(&prepared.job);
        let answer =
            self.memory
                .apply(&apply_line(&person, &prepared.job, self.switches, proposal));
        if self.summaries
            && emptied.is_none()
            && !self.summed.contains(&person)
            && answer
                .as_ref()
                .and_then(Counts::of)
                .is_some_and(|counts| counts.accepted_total() > 0)
        {
            self.due.insert(person.clone());
        }
        match prepared.more_after.filter(|after| *after > after_id) {
            Some(after) => {
                self.after.insert((day, person), after);
            }
            None => self.done(day, &person),
        }
        let step = match (emptied, answer.as_ref().and_then(Counts::of)) {
            (Some(emptied), _) => Step::Emptied(emptied),
            (None, Some(counts)) => Step::Applied(Box::new(counts)),
            (None, None) => Step::Unanswered,
        };
        self.told(step)
    }

    /// One model call within the night's bounds: the proposal read (empty
    /// when unread or timed out, and why), or the step that ends it
    /// ([`Step::Spent`], [`Step::Stopped`]).
    fn ask(
        &mut self,
        system: &str,
        input: &str,
        stirs: u64,
    ) -> Result<(Value, Option<Emptied>), Step> {
        let size = (system.len() + input.len()) as u64;
        let reserve = size / BYTES_A_TOKEN + REPLY_TOKENS;
        if self.bytes + size + MOST_REPLY_BYTES as u64 > self.bounds.bytes
            || self.tokens + reserve > self.bounds.tokens
        {
            // Not asked: the job waits in Days, and the day for the next
            // night (within DAYS_BACK).
            self.calls = self.bounds.calls;
            return Err(Step::Spent);
        }
        if self.lamp.stirs() != stirs || !self.may_work() {
            return Err(Step::Stopped);
        }
        self.calls += 1;
        self.bytes += size;
        let (lamp, model, timeout) = (&self.lamp, &self.model, self.bounds.timeout);
        let asked = self.runtime.block_on(async {
            let call = tokio::time::timeout(timeout, model.ask(system, input));
            tokio::pin!(call);
            loop {
                tokio::select! {
                    biased;
                    done = &mut call => break Some(done),
                    () = tokio::time::sleep(STOP_CHECK) => {
                        if lamp.stirs() != stirs || !lamp.open() {
                            // The call in flight is dropped with this
                            // future: cancelled.
                            break None;
                        }
                    }
                }
            }
        });
        let (proposal, emptied) = match asked {
            None => return Err(Step::Stopped),
            Some(Err(_)) => {
                self.tokens += reserve;
                (json!({}), Some(Emptied::TimedOut))
            }
            Some(Ok(reply)) => {
                let (text, tokens) = reply.map_or((String::new(), None), |r| (r.text, r.tokens));
                self.bytes += text.len() as u64;
                self.tokens += tokens.unwrap_or(size + text.len() as u64);
                if self.lamp.stirs() != stirs || !self.lamp.open() {
                    return Err(Step::Stopped);
                }
                match proposal_of(&text) {
                    Some(proposal) => (proposal, None),
                    None => (json!({}), Some(Emptied::Unread)),
                }
            }
        };
        Ok((proposal, emptied))
    }

    /// A week's chapter for `person`: prepared, asked and applied once;
    /// the week is let go whatever came of it.
    fn chapter(&mut self, monday: i64, person: &str) -> Step {
        let stirs = self.lamp.stirs();
        let line = json!({"op":"weekly_prepare","person":person,"week":day_name(monday)});
        let input = match self.memory.weekly(&line) {
            Some(answer) if answer["ok"] == true && answer["reason"] == "nothing" => {
                self.weeks.remove(&(monday, person.to_owned()));
                return self.told(Step::Nothing);
            }
            Some(answer)
                if answer["ok"] == true
                    && answer["input"]["job"]
                        .as_str()
                        .is_some_and(|job| !job.is_empty()) =>
            {
                answer["input"].clone()
            }
            _ => {
                self.weeks.remove(&(monday, person.to_owned()));
                return self.told(Step::Refused);
            }
        };
        let system = crate::nightly_prompt::chapter_system();
        let user = crate::nightly_prompt::chapter_user(&input);
        let (proposal, emptied) = match self.ask(system, &user, stirs) {
            Ok(asked) => asked,
            Err(step) => return self.told(step),
        };
        let applied = self
            .memory
            .weekly(&json!({"op":"weekly_apply","person":person,
            "job":input["job"],"proposal":proposal}));
        self.weeks.remove(&(monday, person.to_owned()));
        let step = match (emptied, applied) {
            (Some(emptied), _) => Step::Emptied(emptied),
            (None, Some(answer)) if answer["ok"] == true => Step::Chapter {
                kept: answer["accepted"] == 1,
                reasons: nonzero(
                    &CHAPTER_REASONS,
                    &CHAPTER_REASONS.map(|key| answer["reasons"][key].as_u64().unwrap_or(0)),
                ),
            },
            (None, _) => Step::Unanswered,
        };
        self.told(step)
    }

    fn told(&self, step: Step) -> Step {
        (self.log)(&format!(
            "nightly: {}; tonight {} of {} calls, {} of {} bytes, {} of {} tokens, {} waiting",
            told(&step),
            self.calls,
            self.bounds.calls,
            self.bytes,
            self.bounds.bytes,
            self.tokens,
            self.bounds.tokens,
            self.pending.len()
        ));
        step
    }

    /// Looks for ever: at once again after a batch applied, else every
    /// [`LOOK_EVERY`].
    pub fn run(mut self) {
        loop {
            let step = self.step();
            if !matches!(
                step,
                Step::Applied(_)
                    | Step::Chapter { .. }
                    | Step::Summary { .. }
                    | Step::Emptied(_)
                    | Step::Nothing
                    | Step::Unanswered
            ) {
                std::thread::sleep(LOOK_EVERY);
            }
        }
    }
}

/// A step in the journal's words: counts only, no word of the day and no
/// person's id.
fn told(step: &Step) -> String {
    match step {
        Step::Waiting => "waiting".into(),
        Step::Spent => "spent".into(),
        Step::NoWork => "nobody waiting".into(),
        Step::Nothing => "nothing of that day".into(),
        Step::Refused => "the memory refused the prepare; that day let go".into(),
        Step::Applied(counts) => format!("applied, {}", counts.told()),
        Step::Chapter { kept, reasons } => format!(
            "a week's chapter {}, reasons {reasons}",
            if *kept { "kept" } else { "not kept" }
        ),
        Step::Summary { kept, reasons } => format!(
            "a person's summary {}, reasons {reasons}",
            if *kept { "kept" } else { "not kept" }
        ),
        Step::Emptied(Emptied::TimedOut) => "the model's call timed out; applied empty".into(),
        Step::Emptied(Emptied::Unread) => "the model's reply did not read; applied empty".into(),
        Step::Retrying(Emptied::TimedOut) => {
            "the model's call timed out; asked once more after the next quiet".into()
        }
        Step::Retrying(Emptied::Unread) => {
            "the model's reply did not read; asked once more after the next quiet".into()
        }
        Step::Unanswered => "applied; the memory's answer did not read".into(),
        Step::Stopped => {
            "stopped: someone spoke or the slide closed; the call dropped, nothing applied".into()
        }
    }
}

/// The local day `day` (days since 1970-01-01) as `YYYY-MM-DD`.
pub fn day_name(day: i64) -> String {
    let (year, month, date) = crate::local_time::civil(day);
    format!("{year:04}-{month:02}-{date:02}")
}

/// The model's text as one JSON object, a code fence around it allowed.
pub fn proposal_of(text: &str) -> Option<Value> {
    let text = text.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|t| t.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    serde_json::from_str::<Value>(text)
        .ok()
        .filter(Value::is_object)
}

/// From the voice's environment: with the switch, the memory's socket and
/// the second route's relay, the night's thread is started; otherwise
/// nothing, and why is said once when the switch is set.
pub fn start_from_environment() {
    if !switched_on(std::env::var(ENVIRONMENT).ok().as_deref()) {
        return;
    }
    let said = |why: &str| eprintln!("lamp-voice: nightly off: {why}");
    let Some(socket) = std::env::var_os(crate::remember::ENVIRONMENT)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    else {
        return said("no memory socket (LAMP_MEMORY_SOCKET)");
    };
    let model = match relay_from_environment() {
        Ok(model) => model,
        Err(why) => return said(&why),
    };
    let local = match LocalTime::zone("system") {
        Ok(local) => local,
        Err(error) => return said(&error.to_string()),
    };
    let chapters = switched_on(std::env::var(CHAPTERS_ENVIRONMENT).ok().as_deref());
    let retry_once = switched_on(std::env::var(RETRY_ENVIRONMENT).ok().as_deref());
    let any_quiet = switched_on(std::env::var(ANY_QUIET_ENVIRONMENT).ok().as_deref());
    let value = std::env::var(QUIET_ENVIRONMENT).ok();
    let quiet = quiet_of(value.as_deref()).unwrap_or_else(|| {
        eprintln!(
            "lamp-voice: {QUIET_ENVIRONMENT}={value:?} is not a whole number of s from {} to {}; the nightly waits {} s",
            QUIET_LEAST.as_secs(),
            QUIET_MOST.as_secs(),
            QUIET_FOR.as_secs()
        );
        QUIET_FOR
    });
    // A recall finds the chapters already made even when no night runs.
    CHAPTERS.store(chapters, Ordering::Relaxed);
    let summaries = switched_on(std::env::var(SUMMARY_ENVIRONMENT).ok().as_deref());
    start(
        &socket,
        model,
        local,
        Switches::from_environment(),
        (chapters, summaries),
        retry_once,
        (any_quiet, quiet),
    );
}

/// The relay's model as the second route's file names it: the relay's own
/// credential, never a person's own key.
pub fn relay_from_environment() -> Result<Relay, String> {
    let config = match crate::second_config::load_from_env().and_then(|config| {
        config
            .map(|c| c.with_environment(|n| std::env::var_os(n)))
            .transpose()
    }) {
        Ok(Some(config)) => config,
        Ok(None) => return Err("no second route (LAMP_VOICE_SECOND_CONFIG)".into()),
        Err(error) => return Err(format!("the second route's file: {error}")),
    };
    relay_of(&config)
}

/// [`relay_from_environment`] for a second route's file already read.
pub fn relay_of(config: &crate::second_config::SecondConfig) -> Result<Relay, String> {
    let Some(base) = config.hosted.deepseek_base_url.clone() else {
        return Err("the second route has no relay (deepseek_base_url)".into());
    };
    crate::second_provider::net::Chat::deepseek_at(
        &base,
        &config.hosted.deepseek_model,
        config.llm_key.expose(),
        Arc::new(Vec::new),
        false,
    )
    .map(Relay)
    .map_err(|error| error.to_string())
}

fn start(
    socket: &Path,
    model: Relay,
    local: LocalTime,
    switches: Switches,
    (chapters, summaries): (bool, bool),
    retry_once: bool,
    (any_quiet, quiet): (bool, Duration),
) {
    LAST_STIR_US.store(lamp_ipc::monotonic_us(), Ordering::Relaxed);
    ON.store(true, Ordering::Relaxed);
    let mut night = match Night::new(Socket(socket.to_owned()), Told, model, local) {
        Ok(night) => night,
        Err(error) => {
            ON.store(false, Ordering::Relaxed);
            return eprintln!("lamp-voice: nightly off: {error}");
        }
    };
    night.switches = switches;
    night.chapters = chapters;
    night.retry_once = retry_once;
    night.any_quiet = any_quiet;
    night.summaries = summaries;
    if summaries {
        eprintln!(
            "lamp-voice: nightly summaries on: one a person with a day applied, the owner first ({SUMMARY_ENVIRONMENT})"
        );
    }
    if switches.settle {
        eprintln!(
            "lamp-voice: nightly settle on: each new fact or profile line settled against the person's similar older items in the same call ({SETTLE_ENVIRONMENT})"
        );
    }
    if switches.knowledge {
        eprintln!(
            "lamp-voice: nightly knowledge on: a day's call is given the person's live patterns, and one seen again gains that day's records as sources ({HABIT_WEEKS_ENVIRONMENT})"
        );
    }
    night.bounds.quiet_for = quiet;
    let spawned = std::thread::Builder::new()
        .name("lamp-voice-nightly".into())
        .spawn(move || night.run());
    match spawned {
        Ok(_) if any_quiet => eprintln!(
            "lamp-voice: nightly on: at the first quiet window after a day ends, after {} s quiet with the slide open, at most {NIGHT_CALLS} calls, {NIGHT_BYTES} bytes and {NIGHT_TOKENS} tokens a day; who talked rebuilt from the memory; patterns {}, feelings {}, weekly chapters {} (LAMP_MEMORY_NIGHTLY, LAMP_NIGHTLY_ANY_QUIET, LAMP_MEMORY_NIGHTLY_QUIET_S)",
            quiet.as_secs(),
            if switches.patterns { "on" } else { "off" },
            if switches.feelings { "on" } else { "off" },
            if chapters { "on" } else { "off" },
        ),
        Ok(_) => eprintln!(
            "lamp-voice: nightly on: {NIGHT_FROM_HOUR:02}:00 to {NIGHT_UNTIL_HOUR:02}:00, after {} s quiet with the slide open, at most {NIGHT_CALLS} calls, {NIGHT_BYTES} bytes and {NIGHT_TOKENS} tokens a night; patterns {}, feelings {}, weekly chapters {} (LAMP_MEMORY_NIGHTLY, LAMP_MEMORY_NIGHTLY_QUIET_S)",
            quiet.as_secs(),
            if switches.patterns { "on" } else { "off" },
            if switches.feelings { "on" } else { "off" },
            if chapters { "on" } else { "off" },
        ),
        Err(error) => {
            ON.store(false, Ordering::Relaxed);
            eprintln!("lamp-voice: nightly off: {error}");
        }
    }
}

#[path = "nightly_summary.rs"]
pub mod summary;

#[cfg(test)]
#[path = "nightly_tests.rs"]
mod tests;
