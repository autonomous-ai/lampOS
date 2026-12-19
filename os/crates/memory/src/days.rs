//! Opt-in memory across days. Raw records, their provenance, and the search
//! index commit together. The legacy JSONL path remains the default.
//!
//! Only this process opens the database. Model work uses a bounded snapshot
//! and comes back through a generation-checked apply; no model is called here.
use crate::{
    search,
    store::{
        self, Ask, Day, Entry, Exchange, Kept, Kind, LocalTime, Options, Person, Removed, Status,
    },
    tidy,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

pub const DATABASE: &str = "memory-days.sqlite3";
/// A follow-up's observation is at least this old: not the same conversation.
pub const FOLLOW_UP_AFTER_MS: u64 = 6 * 3_600_000;
/// And at most this old: a wedding three weeks ago isn't asked about.
pub const FOLLOW_UP_WITHIN_MS: u64 = 14 * 86_400_000;
/// At most one follow-up a day for a person, so open threads never nag.
pub const FOLLOW_UP_EVERY_MS: u64 = 86_400_000;
/// An observation with an event day is asked about at most this many local
/// days after it, instead of [`FOLLOW_UP_WITHIN_MS`] from when it was said.
pub const FOLLOW_UP_WITHIN_DAYS: u32 = 14;
/// With `until_asked` (#1693, the first builder on #2602, 22 Oct 09:4x), a
/// follow-up, dated or not (13:1x), the lamp has not been heard asking about is offered in at most
/// this many sessions, each on its own day ([`FOLLOW_UP_EVERY_MS`]): the
/// first and at most two more, so it never nags. The last offer is recorded
/// as given, as without `until_asked`.
pub const FOLLOW_UP_OFFERS: u32 = 3;
pub const NOTE_BYTES: usize = 1200;
/// With `profile` (`Days::session_open_with`), the note's first pass of
/// preferences and kept facts fills at most this much of the note and at
/// most [`PROFILE_FACTS`] facts, half of [`NOTE_BYTES`].
pub const PROFILE_BYTES: usize = 600;
pub const PROFILE_FACTS: usize = 30;
/// With `rich` (`Days::session_open_rich`, the voice's
/// `PAI_MEMORY_NOTE_RICH`, #9389), a known person's own note may be up to
/// this many bytes, whatever the voice asks; the room's and any other
/// scope's stay at [`NOTE_BYTES`].
pub const RICH_NOTE_MOST: usize = 32_768;
/// A known person's cap with `rich` when the request names none
/// (`PAI_MEMORY_NOTE_BYTES` unset on the voice).
pub const RICH_NOTE_BYTES: usize = 16_384;
/// With `rich`, the person's summary (their latest weekly chapter, else
/// their newest talk note) takes at most this many bytes, and never more
/// than half of the note's cap.
pub const SUMMARY_BYTES: usize = 8_192;
/// With `rich`, a note holds at most this many facts. The voice keeps at
/// most 64 sources in a session's context (`remember::SOURCE_IDS`) and
/// stops journalling past them; the room's note of 1,200 bytes holds at
/// most [`ROOM_NOTE_MOST_FACTS`] even of the shortest facts, so the room's
/// and the person's together leave at least [`RECALL_SOURCES`] for the
/// session's recalls (Fifth's P2 on #9397).
pub const RICH_FACTS: usize = 20;
/// With `habits` (`Days::session_open_habits`, the voice's
/// the habits note, #9425), a known person's own note holds at
/// most this many of their habits, adding at most [`HABITS_BYTES`] to it.
pub const HABITS_MOST: usize = 3;
pub const HABITS_BYTES: usize = 300;
/// A habit whose last day seen (the newest of its `days`) is more than
/// this many days before today is no longer told (#9425): it fades from
/// the note before its 90-day delete (`nightly::FADE_DAYS`), and is told
/// again once a night grows it on a new day.
pub const HABIT_QUIET_DAYS: u32 = 28;
/// A habit is told only once its `days` hold at least this many days (#9425).
/// Storing a pattern still needs only two (`nightly::Apply::pattern`).
pub const HABIT_LEAST_DAYS: u32 = 3;
/// ...and only once its newest day is at least this many days after its
/// oldest (#9425), so a burst of nearby days is not yet a habit.
pub const HABIT_LEAST_SPAN_DAYS: u32 = 14;
/// The room's 1,200-byte note's most facts: one-byte threads with
/// one-digit ids, the shortest a note can tell
/// (`days::a_rich_note_and_the_rooms_leave_the_voice_room_for_recalls`).
pub const ROOM_NOTE_MOST_FACTS: usize = 30;
/// What the room's and a person's rich note leave of the voice's 64
/// sources: two recalls of six.
pub const RECALL_SOURCES: usize = 12;
const _: () = assert!(ROOM_NOTE_MOST_FACTS + RICH_FACTS + RECALL_SOURCES <= 64);
/// With `rich`, a fact's score halves about every 21 days
/// (`exp(-age_days / RICH_DAYS)`), times its kind's weight
/// ([`rich_weight`]).
const RICH_DAYS: f64 = 30.0;
pub const UNUSED_DAYS: u64 = 30;
pub const MAX_RECORDS: u64 = 50_000;
pub const MAX_OBSERVATIONS: u64 = 2048;
pub const MAX_SESSIONS: u64 = 32;
pub const MAX_PENDING: u64 = 8;
/// A talk note's category (`talk_note`, #1693's long-conversation plan,
/// step 3): the voice's running summary of one conversation, kept at its
/// end. It is an observation, so its links to its conversation's exchanges
/// and every forget's walks carry it, but kept inactive: a build before it
/// reads only active observations into a session's note, so even after a
/// rollback it is never told unasked. Only `talk_notes` reads it.
pub const TALK: &str = "talk";
/// The most a talk note may be: the voice's own cap, about 1,600 tokens.
pub const TALK_BYTES: usize = 6_400;
/// The most `talk_notes` gives in one answer, and by default.
pub const TALK_NOTES_MOST: usize = 4;
pub const TALK_NOTES_BYTES: usize = 12_800;
/// A talk note as `talk_notes` gives it: its id, its day and its text.
pub type TalkNote = (u64, String, String);
pub(crate) const DAY_MS: u64 = 86_400_000;
/// Times a kept thing was said again (#4753) waiting for the line that said
/// them, at most this many ([`Days::said_pending`]).
const SAID_PENDING: usize = 64;
const MAX_IMPORT_FILE: u64 = 64 * 1024 * 1024;

/// Typed, content-free failures. SQL and model output never become log text.
#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: &'static str,
    /// Why a `refused` request was refused (#2510): a code, no content.
    pub reason: Option<&'static str>,
}
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            reason: None,
        }
    }
    /// A request refused for `reason` (#2510): nothing was written.
    pub fn refused(reason: &'static str, message: &'static str) -> Self {
        Self {
            code: "refused",
            message,
            reason: Some(reason),
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::new("storage", "the memory transaction could not be completed")
    }
}
impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::new(
            "storage",
            "the memory files could not be opened or made durable",
        )
    }
}
/// `conversation_end`'s refusal for a pass over [`tidy::MAX_INPUT_BYTES`]:
/// the voice counts it by "exceeds 32 KiB" (#1693, step 2).
pub const INPUT_TOO_LARGE_REFUSED: &str = "the tidy input exceeds 32 KiB";
fn bad(message: &'static str) -> Error {
    Error::new("bad_request", message)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub id: u64,
    pub person: String,
    pub kind: String,
    pub at_unix_ms: u64,
    pub heard: String,
    pub said: String,
    pub text: String,
    pub category: Option<tidy::Category>,
    pub source_ids: Vec<u64>,
    pub supersedes: Option<u64>,
    pub active: bool,
}
impl Record {
    pub fn bytes(&self) -> usize {
        self.heard.len() + self.said.len() + self.text.len()
    }
    fn legacy(&self) -> Option<Entry> {
        match self.kind.as_str() {
            "exchange" => Some(Entry::Exchange(Exchange {
                id: self.id,
                at_unix_ms: self.at_unix_ms,
                heard: self.heard.clone(),
                said: self.said.clone(),
            })),
            "kept" => Some(Entry::Kept(Kept {
                id: self.id,
                at_unix_ms: self.at_unix_ms,
                text: self.text.clone(),
            })),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub session: String,
    pub opened_unix_ms: u64,
    pub generation: u64,
    pub note: String,
    pub source_ids: Vec<u64>,
    pub invalidated: bool,
}

/// `plain`, a no-word query of [`Days::find_more_fused`] ending in
/// `ORDER BY ... LIMIT ?6`, as a `spread` read (#9959): the same rows in
/// the same order, of which only `?6` come back, with how many there were.
/// The day's kept facts the order puts first stay first, as many as fit;
/// the places left go to the other rows spread evenly over all of them,
/// the first and the last kept when two or more are left (one left: the
/// first, the newest). Row `i` of `T` rows is chosen when `i * (s - 1) /
/// (T - 1)`, for `s` places, steps up at it (and row 0). One query: only
/// the chosen ids leave SQLite.
fn spread_sql(plain: &str) -> String {
    let (head, tail) = plain
        .split_once(" ORDER BY ")
        .expect("a no-word query is ordered");
    let order = tail.strip_suffix(" LIMIT ?6").expect("and limited by ?6");
    let from = head
        .strip_prefix("SELECT e.id,e.day FROM ")
        .expect("and selects the id and the day");
    // Only the person's own no-word query puts a day's kept facts first.
    let kept_first = if order.starts_with("CASE WHEN ?8 AND ?3 IS NOT NULL AND e.kind='kept'") {
        "?8 AND ?3 IS NOT NULL AND e.kind='kept'"
    } else {
        "0"
    };
    format!(
        "SELECT id,day,c FROM (SELECT e.id AS id,e.day AS day,row_number() OVER (ORDER BY {order})-1 AS n,count(*) OVER () AS c,sum(CASE WHEN {kept_first} THEN 1 ELSE 0 END) OVER () AS k FROM {from}) \
         WHERE n<min(k,?6) OR (n>=k AND ?6>min(k,?6) AND (c-k<=?6-min(k,?6) OR n=k OR (?6-min(k,?6)>1 AND ((n-k)*(?6-min(k,?6)-1))/(c-k-1)!=((n-k-1)*(?6-min(k,?6)-1))/(c-k-1)))) ORDER BY n"
    )
}

/// What a recall or search asks beside its [`Ask`] (#2176). The default
/// asks what it always did.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wider<'a> {
    /// The last day of a span that begins on the ask's day, inclusive.
    pub last_day: Option<Day>,
    /// The second version (`recall_v2`): a question's common words match
    /// nothing ([`search::query_with`]), and a day or span finds what was
    /// kept on it, not only exchanges.
    pub second: bool,
    /// With `newer_first`: of the
    /// records found, a later one of the person's own that corrects an
    /// earlier one ([`search::corrected_by`]) goes before it. Only the
    /// order changes: the same records, the same `more`. A known person's
    /// own scope only: for the room's (`Person::everyone`) it is ignored.
    pub newer_first: bool,
    /// The voice's the stemmed recall (`stem`, #9390 F2): a query's
    /// words also match by their stem as a prefix
    /// ([`search::query_stemmed`]), and when that finds nothing, by their
    /// first four characters ([`search::query_prefix`]).
    pub stem: bool,
    /// The conversation going on (`not_ids`, #9390 F2): these ids of the
    /// person's are never found, so they take no place of an older line.
    pub not_ids: &'a [u64],
    /// The voice's `PAI_MEMORY_GUEST_MARKED` (`guest`, #8639): only the
    /// room's lines and kept facts marked a guest's
    /// ([`pai_msgs::known::GUEST_SPEAKER`] in `speakers`), the kept facts
    /// with or without a day. The limit and bytes are the same. A known
    /// person's own scope is never filtered: there it is ignored.
    pub guest: bool,
    /// The voice's `PAI_MEMORY_DAY_LINES_NO_WORD` (`day_lines`): a day or
    /// span asked with words that match none of its lines gives the span's
    /// lines as a search or recall with no words would, the same person's
    /// only. Without a day, or with a match, as before.
    pub day_lines: bool,
    /// #9959 (`spread`): a day or span read with no words gives lines
    /// spread evenly across it, oldest to newest, not only its newest: on
    /// lamp-52e6 on 18 Dec a day of 402 room lines gave its last 40
    /// minutes. Words found, or no day, as before.
    pub spread: bool,
    /// A recall's own search (`fused`, #9681): with
    /// [`Days::enable_recall_fused`], a known person's own search ranks
    /// keyword, meaning and names together. A turn's hits ask it only with
    /// the voice's `PAI_MEMORY_HITS_MEANING`, bounded (`meaning_within`).
    pub fused: bool,
    /// With `fused`, a turn's hits (`meaning_within_ms`, the voice's
    /// `PAI_MEMORY_HITS_MEANING`): the meaning search's question is waited
    /// on at most this long; later, the search answers its keyword hits
    /// alone, as without `fused`, and journals the cut. None: as a recall,
    /// waited on whole.
    pub meaning_within: Option<std::time::Duration>,
    /// With `fused`, the meaning search's question in place of the ask's
    /// query (`meaning_query`, the voice's
    /// the sentence meaning question): the whole line heard embeds
    /// closer to a line said in other words than its few focus words do.
    /// The keyword and names lists still read the query. None or blank: the
    /// query, as before.
    pub meaning_query: Option<&'a str>,
    /// The voice's `PAI_MEMORY_LOOKUP_FOCUS` (`alias`): a query word that
    /// is a role the person named someone by ("my brother Soren", "our
    /// sheepdog Bramble", "a gecko named Noodle") also asks for that name
    /// ([`search::alias_names`]), and "pet" for their one pet's. The same
    /// request: the person's lines are read once more inside it.
    pub alias: bool,
    /// With `alias`, the names the ask's query stands for, read once by the
    /// caller ([`Days::alias_names`]) that also answers them; None: read
    /// here.
    pub aliases: Option<&'a [String]>,
}

#[cfg(test)]
thread_local! {
    /// How many times [`Days::alias_names`] read the store on this test's
    /// thread.
    pub(crate) static ALIAS_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// At most this many later changes pulled in per found line.
const PULL_PER_LINE: usize = 2;
/// A change is pulled in only within this long after the line it changes.
const PULL_WITHIN_MS: u64 = 30 * DAY_MS;
/// At most this many later exchanges read for one search's pull: it runs
/// inside the turn's bounded hits search (#9813, Rule 7).
/// ponytail: a fixed cap, oldest after the first found line first; an SQL
/// prefilter on the cue words if a store's month outgrows it.
const PULL_SCAN_MOST: usize = 200;

/// How many rows a word search reads to rank by match count (#9762).
/// ponytail: a fixed pool; an entry the index ranks past it is never seen,
/// raise it if a store's word searches fill it.
const RANK_POOL: usize = 200;

/// The places, from 0, a fused search's best lines only meaning found take
/// when it interleaves them ([`meaning_in`]): the 2nd and 4th.
const MEANING_SLOTS: [usize; 2] = [1, 3];

/// `ranked` (a fused search's pool, by match count) with `lifted` (its best
/// lines only meaning found, by fused rank) moved up to [`MEANING_SLOTS`],
/// never down, so the first place stays the line holding most of the
/// question's words (by match count, whichever list found it; with no such
/// word, fusion's order). A line only
/// meaning found holds none of the question's words, so by match count alone
/// it goes behind every line sharing one: ten of those filled the answer, and
/// the last 3 of 10 places (this switch before) never reached the 5 told
/// (C-MISSES-1209 R2: 11 of 87 misses). ponytail: two fixed places, no score
/// floor; a floor if far-off lines take them.
fn meaning_in(mut ranked: Vec<Record>, lifted: &[u64]) -> Vec<Record> {
    for (&slot, id) in MEANING_SLOTS.iter().zip(lifted) {
        if let Some(at) = ranked.iter().position(|record| record.id == *id)
            && at > slot
        {
            let record = ranked.remove(at);
            ranked.insert(slot, record);
        }
    }
    ranked
}

/// `pool` (in the index's order: score, then newest) ordered by how many of
/// `query`'s distinct content words ([`search::content_words`]) each holds,
/// most first; ties keep the index's order, and among an equal count one
/// entry per day goes first, then the rest (#9762).
fn rank_match_first(query: &str, pool: Vec<(Record, String)>) -> Vec<Record> {
    let words = search::content_words(query);
    let mut counted: Vec<(usize, Record, String)> = pool
        .into_iter()
        .map(|(record, day)| {
            let held =
                search::content_words(&format!("{} {} {}", record.heard, record.said, record.text));
            let count = words.iter().filter(|word| held.contains(word)).count();
            (count, record, day)
        })
        .collect();
    // Stable: an equal count keeps the index's order.
    counted.sort_by_key(|(count, _, _)| std::cmp::Reverse(*count));
    let mut ranked = Vec::with_capacity(counted.len());
    let mut group = vec![];
    let mut counted = counted.into_iter().peekable();
    while let Some((count, record, day)) = counted.next() {
        group.push((record, day));
        if counted.peek().is_some_and(|(next, _, _)| *next == count) {
            continue;
        }
        let mut days = BTreeSet::new();
        let (first, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut group)
            .into_iter()
            .partition(|(_, day)| days.insert(day.clone()));
        ranked.extend(first.into_iter().chain(rest).map(|(record, _)| record));
    }
    ranked
}

/// No service thread or network client belongs to this store; a model only
/// with `PAI_MEMORY_SEMANTIC=on` ([`crate::semantic`]).
pub struct Days {
    pub(crate) db: Connection,
    dir: PathBuf,
    keep_days: u32,
    pub(crate) local: LocalTime,
    pub(crate) now: u64,
    set_aside: Option<String>,
    /// When a kept thing was said again (#4753), by its rid, until the
    /// exchange that said it is written: the voice's `remember` comes
    /// during the turn and its line after it (`append_linked`), linked to
    /// the kept thing as a source. That line is the time's one origin
    /// ([`Self::add`]), so forgetting it takes the time. Never on disk: a
    /// time whose line is never written (lost, or the memory restarted in
    /// between) is never told. The oldest goes past [`SAID_PENDING`].
    said_pending: std::collections::VecDeque<(i64, u64)>,
    /// #9762: a word search ranks by how
    /// many of the query's content words an entry holds, one per day first
    /// ([`rank_match_first`]). Off unless [`Self::enable_rank_match_first`].
    rank_match_first: bool,
    /// Fused recall (#9681): off unless [`Self::enable_recall_fused`].
    recall_fused: bool,
    /// Meaning-only lines interleaved: off unless
    /// [`Self::enable_fused_interleave`].
    fused_interleave: bool,
    /// Later changes pulled in: off unless
    /// [`Self::enable_correction_pull`].
    correction_pull: bool,
    /// `PAI_MEMORY_ABOUT_ME_MORE`: `about_me` answers up to
    /// [`crate::summaries::ABOUT_ME_MORE_LINES`]. Off unless
    /// [`Self::enable_about_me_more`].
    pub(crate) about_me_more: bool,
    /// `PAI_MEMORY_ABOUT_ME_THREADS`: `about_me` also answers the person's
    /// fact and thread lines. Off unless [`Self::enable_about_me_threads`].
    pub(crate) about_me_threads: bool,
    /// Each forget about a thing of a person's service records
    /// ([`crate::service_records`]): whose, its subjects and when, so a
    /// record asked before it that matches it is refused. Never on disk,
    /// since it names what was forgotten; the voice drops its waiting
    /// changes before it sends the forget, so only one already in flight
    /// can come after it. The oldest goes past
    /// [`crate::service_records::FORGOT_ABOUT_HELD`].
    pub(crate) records_forgot_about: std::collections::VecDeque<(String, Vec<Vec<String>>, u64)>,
    /// Each forget about a mail contact
    /// ([`crate::service_contacts`]): whose, the addresses it removed and
    /// when, so a record asked before it that was sent to one of them is
    /// refused. Never on disk, held as [`Self::records_forgot_about`] is.
    pub(crate) records_forgot_addresses: std::collections::VecDeque<(String, Vec<String>, u64)>,
    /// The exchanges the last forget removed, each by its scope, id and
    /// turn id on the account (#7771): the voice asks the account's history
    /// to delete the same turns. Never on disk; taken by the request's
    /// answer ([`Self::take_forgot`]).
    forgot: Vec<Forgot>,
    /// What each recent forget's answer had no room for, under the token
    /// its answer gave, paged by `forgot_exchanges` with that token
    /// ([`Self::forgot_page`]): a forget between never replaces another's
    /// rest (the first builder's P2 on #7935). The oldest goes past
    /// [`FORGOT_RESTS_KEPT`]. Never on disk.
    forgot_rests: std::collections::VecDeque<(String, std::collections::VecDeque<Forgot>)>,
    /// This open store's random base for those tokens, read on its first
    /// rest, and how many it has given.
    forgot_rest_base: Option<u64>,
    forgot_rests_made: u64,
    /// Whether this request's forget was asked with
    /// `pai_msgs::MEMORY_HISTORY_UNSENT_FIELD` (set by the request's
    /// answer, never on disk): its removed ids are then kept in its own
    /// transaction ([`crate::history_unsent::keep`]), and the rows' range
    /// told in its answer ([`Self::take_unsent`]).
    pub(crate) unsent_asked: bool,
    unsent: Option<(u64, u64)>,
    /// This store's epoch for the account's history ids
    /// ([`pai_msgs::history_turn_id`], #7771), kept in `settings`.
    epoch: String,
    /// Meaning search's backend (#9388), none unless
    /// [`Self::enable_semantic`].
    pub(crate) semantic: Option<Box<dyn crate::semantic::Semantic>>,
    _held: File,
}

fn private_file(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() || m.permissions().mode() & 0o077 != 0 => Err(Error::new(
            "storage",
            "memory files must be regular files with owner-only permissions",
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)?
                .sync_all()?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

/// A store that closes writes what reads marked used ([`Days::mark_used`]).
impl Drop for Days {
    fn drop(&mut self) {
        if let Err(error) = self.write_used() {
            eprintln!("pai-memory: the marks of use were not written as the store closed: {error}");
        }
    }
}

impl Days {
    pub fn open(options: Options, now: u64) -> Result<Self> {
        let offset_out_of_range = matches!(
            options.local,
            LocalTime::Offset(minutes) if !(-720..=840).contains(&minutes)
        );
        if options.keep_days == 0 || offset_out_of_range {
            return Err(bad("invalid retention or UTC offset"));
        }
        store::private_dir(&options.dir)?;
        if fs::symlink_metadata(&options.dir)?.file_type().is_symlink() {
            return Err(bad("the memory directory cannot be a symlink"));
        }
        let held = File::open(&options.dir)?;
        held.try_lock().map_err(|_| {
            Error::new(
                "busy",
                "the memory directory could not be locked exclusively",
            )
        })?;
        let path = options.dir.join(DATABASE);
        private_file(&path)?;
        // Read before any setting below is applied: `journal_mode` alone
        // would rewrite a newer build's database.
        let version: u64 =
            Connection::open(&path)?.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 1 {
            set_aside(&options.dir, version, now)?;
            private_file(&path)?;
        }
        // SQLite inherits the database's private mode for its rollback journal.
        let mut db = Connection::open(&path)?;
        db.busy_timeout(std::time::Duration::from_millis(50))?;
        // EXTRA also syncs the rollback-journal unlink's directory entry;
        // FULL alone can lose the most recent commit on power failure here.
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=DELETE; PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON; PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY;")?;
        db.execute_batch(include_str!("days.sql"))?;
        // #10672: an `agent_asks` made before it kept how each task ended.
        if !db
            .prepare("SELECT 1 FROM pragma_table_info('agent_asks') WHERE name='state'")?
            .exists([])?
        {
            db.execute_batch("ALTER TABLE agent_asks ADD COLUMN state TEXT NOT NULL DEFAULT ''")?;
        }
        crate::service_records::migrate(&mut db)?;
        let set_aside = kept_aside(&options.dir)?;
        let mut this = Self {
            db,
            dir: options.dir,
            keep_days: options.keep_days,
            local: options.local,
            now,
            set_aside,
            said_pending: std::collections::VecDeque::new(),
            records_forgot_about: std::collections::VecDeque::new(),
            records_forgot_addresses: std::collections::VecDeque::new(),
            forgot: Vec::new(),
            forgot_rests: std::collections::VecDeque::new(),
            forgot_rest_base: None,
            forgot_rests_made: 0,
            unsent_asked: false,
            unsent: None,
            rank_match_first: false,
            fused_interleave: false,
            about_me_more: false,
            about_me_threads: false,
            epoch: String::new(),
            recall_fused: false,
            semantic: None,
            correction_pull: false,
            _held: held,
        };
        this.import()?;
        this.epoch = history_epoch(&mut this.db)?;
        this.clean_legacy()?;
        // A summary on a row an older build forgot goes before any is told.
        crate::summaries::stale(&this.db)?;
        this.maintain(now)?;
        Ok(this)
    }

    /// The first import is one transaction. Cleanup is resumed after a crash,
    /// before a request can be served; legacy mode refuses this directory.
    fn import(&mut self) -> Result<()> {
        let complete: Option<u64> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE key='import_complete'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if complete == Some(1) {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        for person in legacy_people(&self.dir)? {
            ensure_person(&tx, &person)?;
            for path in legacy_files(&self.dir.join(person.as_str()))? {
                if path.extension().is_some_and(|s| s == "tmp") {
                    continue;
                }
                let metadata = fs::symlink_metadata(&path)?;
                if !metadata.is_file() || metadata.len() > MAX_IMPORT_FILE {
                    return Err(bad("an import file is not regular or exceeds 64 MiB"));
                }
                let bytes = fs::read(&path)?;
                for line in bytes
                    .split(|b| *b == b'\n')
                    .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
                {
                    let record = if path.file_name().is_some_and(|s| s == "kept.jsonl") {
                        serde_json::from_slice::<Kept>(line).ok().map(|e| Record {
                            id: e.id,
                            person: person.as_str().into(),
                            kind: "kept".into(),
                            at_unix_ms: e.at_unix_ms,
                            heard: String::new(),
                            said: String::new(),
                            text: store::tidy(&e.text, store::TEXT_BYTES),
                            category: None,
                            source_ids: vec![],
                            supersedes: None,
                            active: true,
                        })
                    } else {
                        serde_json::from_slice::<Exchange>(line)
                            .ok()
                            .map(|e| Record {
                                id: e.id,
                                person: person.as_str().into(),
                                kind: "exchange".into(),
                                at_unix_ms: e.at_unix_ms,
                                heard: store::tidy(&e.heard, store::HEARD_BYTES),
                                said: store::tidy(&e.said, store::SAID_BYTES),
                                text: String::new(),
                                category: None,
                                source_ids: vec![],
                                supersedes: None,
                                active: true,
                            })
                    };
                    match record {
                        Some(record)
                            if record.id > 0
                                && record.id < i64::MAX as u64
                                && Day::at(record.at_unix_ms, &self.local).is_some() =>
                        {
                            let count: u64 = tx.query_row(
                                "SELECT count(*) FROM entries WHERE person=?",
                                [person.as_str()],
                                |r| r.get(0),
                            )?;
                            if count >= MAX_RECORDS {
                                return Err(Error::new(
                                    "full",
                                    "the import exceeds the per-person record limit",
                                ));
                            }
                            insert_record(&tx, &record, &self.local, record.at_unix_ms)?;
                            tx.execute(
                                "UPDATE people SET next_id=max(next_id,?2) WHERE person=?1",
                                params![person.as_str(), record.id + 1],
                            )?;
                        }
                        _ => {
                            tx.execute(
                                "UPDATE people SET skipped=skipped+1 WHERE person=?",
                                [person.as_str()],
                            )?;
                        }
                    }
                }
            }
        }
        tx.execute(
            "INSERT INTO settings(key,value) VALUES('import_complete',1)",
            [],
        )?;
        tx.execute_batch("PRAGMA user_version=1;")?;
        tx.commit()?;
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }

    fn clean_legacy(&self) -> Result<()> {
        for person in legacy_people(&self.dir)? {
            let dir = self.dir.join(person.as_str());
            for path in legacy_files(&dir)? {
                fs::remove_file(path)?;
            }
            File::open(&dir)?.sync_all()?;
            // Leave unrelated files alone. They are not imported or searched.
            match fs::remove_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {}
                Err(e) => return Err(e.into()),
            }
        }
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }

    /// #9762: word searches
    /// (a turn's hits and a recall with words) rank by match count first.
    pub fn enable_rank_match_first(&mut self) {
        self.rank_match_first = true;
    }

    /// A known person's own `search` ranks its keyword hits, their
    /// meaning search's ([`crate::semantic`], when on) and the lines naming
    /// the names and places it names together ([`search::fused`], #9681).
    pub fn enable_recall_fused(&mut self) {
        self.recall_fused = true;
    }

    /// Interleaves: a fused search ranked by
    /// match count gives its 2nd and 4th places to its 2 best lines only
    /// meaning found ([`meaning_in`]).
    pub fn enable_fused_interleave(&mut self) {
        self.fused_interleave = true;
    }

    /// The correction pull: a known person's search or
    /// recall also gives, for each line found, up to [`PULL_PER_LINE`] of
    /// their later lines within [`PULL_WITHIN_MS`] that change it
    /// ([`search::follows_up`]), each just before the line it changes; the
    /// same limit and bytes, cut from the tail.
    pub fn enable_correction_pull(&mut self) {
        self.correction_pull = true;
    }

    /// Switches `PAI_MEMORY_ABOUT_ME_MORE` on (#9388): `about_me` answers
    /// up to [`crate::summaries::ABOUT_ME_MORE_LINES`].
    pub fn enable_about_me_more(&mut self) {
        self.about_me_more = true;
    }

    /// Switches `PAI_MEMORY_ABOUT_ME_THREADS` on (#9774): `about_me` also
    /// answers up to [`crate::summaries::ABOUT_ME_FACT_LINES`] fact lines,
    /// then up to [`crate::summaries::ABOUT_ME_THREAD_LINES`] thread lines.
    pub fn enable_about_me_threads(&mut self) {
        self.about_me_threads = true;
    }

    pub fn maintain(&mut self, now: u64) -> Result<u64> {
        // A backwards clock cannot revive old data or move last use backwards.
        self.now = self.now.max(now);
        // Today's local day, less the days kept, as the journal store
        // counts them: a day around a clock change is 23 or 25 hours.
        let day = Day::at(self.now, &self.local)
            .and_then(|today| today.before(self.keep_days))
            .map_or_else(|| "1970-01-01".into(), |d| d.to_string());
        let unused = self.now.saturating_sub(UNUSED_DAYS * DAY_MS);
        // An event still to come, or within its follow-up window, outlives
        // both rules (#1693): an event day on or after this one is kept, so
        // a wedding 50 days out is there to ask about the day after it.
        let event = Day::at(self.now, &self.local)
            .and_then(|today| today.before(FOLLOW_UP_WITHIN_DAYS))
            .map_or_else(|| "1970-01-01".into(), |d| d.to_string());
        let today =
            Day::at(self.now, &self.local).map_or_else(|| "1970-01-01".into(), |d| d.to_string());
        // An app's fact lasts `app_fact::KEPT_DAYS` local days, the day it
        // was kept the first (#7415).
        let app_facts = Day::at(self.now, &self.local)
            .and_then(|today| today.before(pai_msgs::app_fact::KEPT_DAYS))
            .map_or_else(|| "1970-01-01".into(), |d| d.to_string());
        let tx = self.db.transaction()?;
        keep_origins(&tx)?;
        tx.execute("DELETE FROM doomed", [])?;
        tx.execute("INSERT INTO doomed SELECT rid FROM entries WHERE (kind='exchange' AND day<?1) OR (kind='observation' AND coalesce(category,'') NOT IN ('talk','episode','fact','profile','pattern','ahead','feeling','chapter') AND max(used_unix_ms,coalesce((SELECT at FROM temp.used_now u WHERE u.rid=entries.rid),0))<?2 AND NOT EXISTS (SELECT 1 FROM event_days d WHERE d.rid=entries.rid AND d.day>=?3))",params![day,unused,event])?;
        // A guest's kept fact (#8639, the memory owner's call of 27 Nov
        // 17:58) expires as the exchanges do, by the same `keep_days`.
        tx.execute(
            "INSERT OR IGNORE INTO doomed SELECT e.rid FROM entries e JOIN speakers s ON s.rid=e.rid WHERE e.kind='kept' AND e.day<?1 AND e.person=?2 AND s.speaker=?3",
            params![day, Person::EVERYONE, pai_msgs::known::GUEST_SPEAKER],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO doomed SELECT rid FROM app_facts WHERE kept_day<=?1",
            [&app_facts],
        )?;
        // Nightly pass B's items close on their own end days, and an
        // episode, feeling or pattern after 90 unused days, never with
        // their source exchanges (`nightly::expire`).
        crate::nightly::expire(&tx, &today, &day, self.now)?;
        crate::chapters::expire(&tx, self.now)?;
        crate::summaries::expire(&tx, self.now)?;
        descendants(&tx, Some(&event))?;
        // Rows aging out leave a nightly summary's sources; the summary
        // stays (#9395). A forget's `erase` still takes it.
        crate::summaries::retire(&tx)?;
        let count = erase(&tx)?;
        tx.execute(
            "DELETE FROM sessions WHERE opened_unix_ms<?",
            [self.now.saturating_sub(DAY_MS)],
        )?;
        tx.execute(
            "DELETE FROM jobs WHERE at_unix_ms<?",
            [self.now.saturating_sub(DAY_MS)],
        )?;
        tx.commit()?;
        // A set-aside database lasts no longer than the journal does (#2067).
        let before = self.now.saturating_sub(u64::from(self.keep_days) * DAY_MS) / 1000;
        if remove_set_aside(&self.dir, Some(before))? {
            self.set_aside = kept_aside(&self.dir)?;
        }
        Ok(count)
    }

    pub fn append(
        &mut self,
        person: &Person,
        at: u64,
        heard: &str,
        said: &str,
        sources: &[u64],
    ) -> Result<u64> {
        self.append_ruled(person, at, heard, said, sources, &[])
    }
    /// [`Self::append`], linked also to rules of the person's own rules
    /// scope ([`Person::rules`]) that the answer may have followed, so that
    /// forgetting such a rule removes this exchange too (#813).
    pub fn append_ruled(
        &mut self,
        person: &Person,
        at: u64,
        heard: &str,
        said: &str,
        sources: &[u64],
        rules: &[u64],
    ) -> Result<u64> {
        self.append_ruled_by(person, at, heard, said, sources, rules, None)
    }
    /// [`Self::append_ruled`], said by `speaker` (#2849, the voice's
    /// the room speaker): the room's line, kept with the id of the
    /// one known person seen saying it ([`speaker_of`]), for their
    /// [`Self::forget_said`].
    #[allow(clippy::too_many_arguments)]
    pub fn append_ruled_by(
        &mut self,
        person: &Person,
        at: u64,
        heard: &str,
        said: &str,
        sources: &[u64],
        rules: &[u64],
        speaker: Option<&str>,
    ) -> Result<u64> {
        self.append_keeper(
            person,
            at,
            (heard, said),
            sources,
            rules,
            speaker,
            None,
            None,
        )
    }

    /// [`Self::append_ruled_by`], citing `keeper`'s kept things (the
    /// voice's `PAI_PERSON_SCOPE_ONE_FACE`): a room line whose keep was
    /// that one known person's, told and read as the room's, is linked to
    /// the kept things of theirs it used, across the two scopes. Their
    /// forget of one then takes this line too when it carries the kept
    /// thing's words (the Core-verifier's GATE 23 FAIL on lamp-52e6, 4 Nov:
    /// "Jasmine cheese — that's the favorite I have for you, Henry" stayed
    /// in the room's log after Henry's forget), and their forget everything
    /// takes it whole ([`empty`]). No other room line is reached: only one
    /// that cites what goes. Nothing of theirs is told in the room's reads:
    /// a record's `source_ids` are its own scope's only. `agent_task`, when
    /// some, marks the exchange as the lamp's news of what became of work
    /// handed to the person's agent (#10672, `category`
    /// [`pai_msgs::known::AGENT_TASK`]), which the night reads in a known
    /// person's own scope (`nightly::NIGHT_READS`) while the exchange they
    /// asked it in is not forgotten: each task's ask, that hand-off's id and
    /// how the task engine says it ended (`agent_asks`).
    #[allow(clippy::too_many_arguments)]
    pub fn append_keeper(
        &mut self,
        person: &Person,
        at: u64,
        (heard, said): (&str, &str),
        sources: &[u64],
        rules: &[u64],
        speaker: Option<&str>,
        keeper: Option<(&str, &[u64])>,
        agent_task: Option<&[(String, u64, String)]>,
    ) -> Result<u64> {
        let speaker = speaker_of(person, speaker)?;
        let keeper = keeper_of(person, keeper)?;
        let heard = store::tidy(heard, store::HEARD_BYTES);
        let said = store::tidy(said, store::SAID_BYTES);
        if heard.is_empty() && said.is_empty() {
            return Err(Error::new("empty", "there is no exchange to remember"));
        }
        self.add(
            person,
            at,
            (&heard, &said, ""),
            sources,
            rules,
            None,
            Said {
                on: None,
                speaker,
                keeper: keeper.as_ref().map(|(keeper, ids)| (keeper, *ids)),
                agent_task: agent_task.map(|asks| {
                    asks.iter()
                        .map(|(asked, handoff, state)| {
                            (
                                store::tidy(asked, store::HEARD_BYTES),
                                *handoff,
                                state.clone(),
                            )
                        })
                        .collect()
                }),
            },
        )
    }
    pub fn remember(&mut self, person: &Person, at: u64, text: &str) -> Result<u64> {
        self.remember_from(person, at, text, &[])
    }

    /// [`Self::remember`], with the exchanges of the conversation it came up
    /// in (`from`, the person's own, at most 64): forgetting it then removes
    /// them too (#1693).
    pub fn remember_from(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
    ) -> Result<u64> {
        self.remember_once_from(person, at, text, from, false)
            .map(|(id, _)| id)
    }

    /// [`Self::remember_from`]; with `once` (#2176,
    /// `PAI_MEMORY_REMEMBER_ONCE`), a text this person already keeps, active
    /// and the same words ignoring case, spacing and a final punctuation mark
    /// ([`same_text`]), is that kept thing: its id, `true`, and no entry is
    /// written; it gains `from` as sources, so forgetting it removes both
    /// conversations' exchanges. Without `once`, as before.
    pub fn remember_once_from(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        once: bool,
    ) -> Result<(u64, bool)> {
        self.remember_on(person, at, text, from, once, None)
    }

    /// [`Self::remember_once_from`], with the day it is about (#1693, the
    /// voice's `PAI_MEMORY_EVENTS`): `on`, `YYYY-MM-DD`, kept in
    /// `event_days` for the kept entry when it is a real day from the local
    /// day of `at` to [`EVENT_WITHIN_DAYS`] after it ([`kept_day`]); any
    /// other `on` is dropped and the fact kept undated. A kept thing that
    /// is found already (`once`) gains the day when it has none, and takes
    /// it when it differs from the one it has, later (a weekly "dentist on
    /// Friday" said again for next Friday) or earlier (#4753: "Lily comes
    /// Sunday now" back to Saturday; the day is a real one still to come,
    /// [`kept_day`]); then its follow-up row goes, so the new day is
    /// followed up once in turn. The same day, or none (a mere mention),
    /// changes nothing. When `at` is after it was kept and last said, it
    /// is a time it was said again (`said_again`, [`Self::last_said`]),
    /// held until the line that said it is written ([`Self::said_pending`]).
    /// The sources and the day commit together.
    pub fn remember_on(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        once: bool,
        on: Option<&str>,
    ) -> Result<(u64, bool)> {
        self.remember_on_by(person, at, text, from, once, on, None)
    }

    /// [`Self::remember_on`], said by `speaker` (#2849): the room's kept
    /// thing with the id of the one known person seen saying it. A kept
    /// thing `once` finds is written to by nothing, and so gains no speaker:
    /// it may first have been someone else's words. `once` finds a guest's
    /// fact only for a guest ([`Self::kept_already`]): anyone else's keep of
    /// its words is a new, unmarked one.
    #[allow(clippy::too_many_arguments)]
    pub fn remember_on_by(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        once: bool,
        on: Option<&str>,
        speaker: Option<&str>,
    ) -> Result<(u64, bool)> {
        let speaker = speaker_of(person, speaker)?;
        let on = on.and_then(|on| kept_day(on, at, &self.local));
        let text = self.kept_text(person, text, from)?;
        if once
            && let Some(id) = self.kept_already(
                person,
                &text,
                speaker == Some(pai_msgs::known::GUEST_SPEAKER),
            )?
        {
            let tx = self.db.transaction()?;
            link_sources(&tx, person, id, from)?;
            let rid: i64 = tx.query_row(
                "SELECT rid FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id],
                |r| r.get(0),
            )?;
            let said = said_after(&tx, rid, at)?;
            if let Some(on) = on {
                // Either way (#4753): a restated day is the day now.
                let moved = tx.execute(
                    "UPDATE event_days SET day=?2 WHERE rid=?1 AND day!=?2",
                    params![rid, on.to_string()],
                )?;
                if moved > 0 {
                    tx.execute("DELETE FROM follow_ups WHERE rid=?", [rid])?;
                    // And its offers: the new day is offered afresh.
                    tx.execute("DELETE FROM follow_up_offers WHERE rid=?", [rid])?;
                } else {
                    tx.execute(
                        "INSERT OR IGNORE INTO event_days(rid,day) VALUES(?1,?2)",
                        params![rid, on.to_string()],
                    )?;
                }
            }
            tx.commit()?;
            if said {
                self.said_pending.retain(|(pending, _)| *pending != rid);
                if self.said_pending.len() == SAID_PENDING {
                    self.said_pending.pop_front();
                }
                self.said_pending.push_back((rid, at));
            }
            return Ok((id, true));
        }
        self.kept_room(person)?;
        self.add(
            person,
            at,
            ("", "", &text),
            from,
            &[],
            None,
            on_said(on, speaker),
        )
        .map(|id| (id, false))
    }

    /// A correction (#2510, the voice's `PAI_MEMORY_REPLACES`): `text`
    /// kept as [`Self::remember_from`] keeps it, replacing this person's
    /// kept thing `old`, which `shown` (what the asking session was shown)
    /// must hold, and which must be kept, active and not newer than `at`.
    /// The new one, the link `replacements(newer, older)` and the old one
    /// made inactive commit together; refused, nothing is written. Never
    /// `once`: a correction is always its new version. Forgetting either
    /// removes both ([`versions`]).
    pub fn remember_replacing(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        old: u64,
        shown: &[u64],
    ) -> Result<u64> {
        self.remember_replacing_on(person, at, text, from, old, shown, None)
    }

    /// [`Self::remember_replacing`], the correction with its own day `on`
    /// as [`Self::remember_on`] keeps one. The replaced one's day goes in
    /// the same transaction, whether or not the correction has one: what
    /// is only history is never followed up.
    #[allow(clippy::too_many_arguments)]
    pub fn remember_replacing_on(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        old: u64,
        shown: &[u64],
        on: Option<&str>,
    ) -> Result<u64> {
        self.remember_replacing_on_by(person, at, text, from, old, shown, on, None)
    }

    /// [`Self::remember_replacing_on`], said by `speaker` (#2849): the
    /// room's correction with the id of the one known person seen saying it.
    /// It is a version of what it replaces, so their [`Self::forget_said`]
    /// removes both, as any forget of either does.
    #[allow(clippy::too_many_arguments)]
    pub fn remember_replacing_on_by(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        from: &[u64],
        old: u64,
        shown: &[u64],
        on: Option<&str>,
        speaker: Option<&str>,
    ) -> Result<u64> {
        let speaker = speaker_of(person, speaker)?;
        // Not shown first: an id this session never saw says nothing of
        // what it is, or whether it is.
        if !shown.contains(&old) {
            return Err(Error::refused(
                "not_shown",
                "only a kept thing this session was shown can be replaced",
            ));
        }
        let Some(record) = self.record(person, old)? else {
            return Err(Error::refused(
                "unknown",
                "the replaced ID is not this person's",
            ));
        };
        if record.kind != "kept" {
            return Err(Error::refused(
                "not_kept",
                "only a kept thing can be replaced",
            ));
        }
        if !record.active {
            return Err(Error::refused(
                "inactive",
                "the kept thing was already replaced",
            ));
        }
        if record.at_unix_ms > at {
            return Err(Error::refused(
                "not_older",
                "a correction cannot be older than what it replaces",
            ));
        }
        let on = on.and_then(|on| kept_day(on, at, &self.local));
        let text = self.kept_text(person, text, from)?;
        self.kept_room(person)?;
        // A guest's correction (#8639, the Reviewer-lead's P2 on #8903)
        // retires only a guest's fact: one the household kept stays active,
        // and the guest's words are kept beside it as the guest's, so a
        // guest's "actually …" never takes away the household's fact (theirs
        // expires at 30 days; nothing would bring the household's back).
        let replaced = (speaker != Some(pai_msgs::known::GUEST_SPEAKER)
            || self.guest_ids(person)?.contains(&old))
        .then_some(old);
        self.add(
            person,
            at,
            ("", "", &text),
            from,
            &[],
            replaced,
            on_said(on, speaker),
        )
    }

    /// Whether a correction of `old` in `text` would only say it again: `old`
    /// is a kept thing of this person's, active, not newer than `at`, that
    /// `shown` holds (each as [`Self::remember_replacing_on_by`] checks), and
    /// its words are `text`'s, the same as `once` compares them
    /// ([`once_text`]: C81 on lamp-06c1, stock 11091, 10 Nov, "They said: my
    /// gym locker code is 441." kept as heard, then "Gym locker code is 441."
    /// replaced it as a new id and no time it was said again was kept).
    /// Anything else is `false`, and the correction goes on to be checked,
    /// and refused or kept, as before.
    pub fn restates(
        &self,
        person: &Person,
        at: u64,
        text: &str,
        old: u64,
        shown: &[u64],
    ) -> Result<bool> {
        if !shown.contains(&old) {
            return Ok(false);
        }
        let Some(record) = self.record(person, old)? else {
            return Ok(false);
        };
        let text = store::tidy(text, store::TEXT_BYTES);
        Ok(record.kind == "kept"
            && record.active
            && record.at_unix_ms <= at
            && !text.is_empty()
            && once_text(person, &record.text) == once_text(person, &text))
    }

    /// A remember's `from`, the person's own exchanges, and its text tidied.
    fn kept_text(&self, person: &Person, text: &str, from: &[u64]) -> Result<String> {
        for id in from {
            let exchange: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM entries WHERE person=? AND id=? AND kind='exchange')",
                params![person.as_str(), id],
                |r| r.get(0),
            )?;
            if !exchange {
                return Err(bad(
                    "a kept thing comes only from the person's own exchanges",
                ));
            }
        }
        let text = store::tidy(text, store::TEXT_BYTES);
        if text.is_empty() {
            return Err(Error::new("empty", "there is no text to remember"));
        }
        Ok(text)
    }

    /// Whether this person's kept list has room for one more. Only active
    /// kept things count: a replaced version (#2510) is history, not a slot;
    /// nor is an app's fact (#7415), held to its source's own bounds.
    fn kept_room(&self, person: &Person) -> Result<()> {
        let count: u64 = self.db.query_row(
            "SELECT count(*) FROM entries WHERE person=? AND kind='kept' AND active=1 AND rid NOT IN (SELECT rid FROM app_facts)",
            [person.as_str()],
            |r| r.get(0),
        )?;
        if count >= store::KEPT_ENTRIES as u64 {
            return Err(Error::new(
                "full",
                "the kept list is full; nothing was removed",
            ));
        }
        Ok(())
    }

    /// The id of this person's active kept thing with `text`, the same by
    /// [`once_text`]. Never an app's fact (#7415): a person's own line in
    /// its words is their own, and stays when the app goes. Never a guest's
    /// fact either, unless `guest` (a guest's keep) asks (Reviewer-four's P2
    /// on #8903): the household's keep of a guest's words is its own, kept
    /// unmarked beside the guest's, and never expires with it at 30 days. A
    /// guest's keep of the household's words finds the household's, as before.
    fn kept_already(&self, person: &Person, text: &str, guest: bool) -> Result<Option<u64>> {
        let wanted = once_text(person, text);
        let mut statement = self.db.prepare(
            "SELECT id,text FROM entries WHERE person=?1 AND kind='kept' AND active=1 AND rid NOT IN (SELECT rid FROM app_facts) AND (?2 OR rid NOT IN (SELECT rid FROM speakers WHERE speaker=?3)) ORDER BY id",
        )?;
        let mut rows = statement.query(params![
            person.as_str(),
            guest,
            pai_msgs::known::GUEST_SPEAKER
        ])?;
        while let Some(row) = rows.next()? {
            let kept: String = row.get(1)?;
            if once_text(person, &kept) == wanted {
                return Ok(Some(row.get(0)?));
            }
        }
        Ok(None)
    }

    // The one private writer of an exchange or a kept entry: each argument
    // is a column or its links; `said` is its event day and who said it,
    // each kept in its side table.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        person: &Person,
        at: u64,
        (heard, said, text): (&str, &str, &str),
        sources: &[u64],
        rules: &[u64],
        supersedes: Option<u64>,
        Said {
            on,
            speaker,
            keeper,
            agent_task,
        }: Said<'_>,
    ) -> Result<u64> {
        if Day::at(at, &self.local).is_none() {
            return Err(Error::new(
                "bad_time",
                "the timestamp is outside 1970 through 9999",
            ));
        }
        let tx = self.db.transaction()?;
        ensure_person(&tx, person)?;
        validate_sources(&tx, person, sources, false)?;
        // Rules are the person's own, in the scope beside theirs, and only
        // kept entries: another person's are never linked.
        let ruled = match rules {
            [] => None,
            _ => {
                let scope = person
                    .rules()
                    .ok_or_else(|| bad("this person has no rules scope"))?;
                validate_sources(&tx, &scope, rules, false)?;
                for id in rules {
                    let kept: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM entries WHERE person=? AND id=? AND kind='kept')",
                        params![scope.as_str(), id],
                        |r| r.get(0),
                    )?;
                    if !kept {
                        return Err(bad("a rule ID is not a kept rule"));
                    }
                }
                Some(scope)
            }
        };
        let id = next_id(&tx, person)?;
        let record = Record {
            id,
            person: person.as_str().into(),
            kind: if text.is_empty() { "exchange" } else { "kept" }.into(),
            at_unix_ms: at,
            heard: heard.into(),
            said: said.into(),
            text: text.into(),
            category: None,
            source_ids: sources.to_vec(),
            supersedes,
            active: true,
        };
        // A replaced kept thing's day goes with its being replaced (#1693):
        // only the current version is ever followed up.
        if let Some(old) = supersedes {
            tx.execute(
                "DELETE FROM event_days WHERE rid IN (SELECT rid FROM entries WHERE person=?1 AND id=?2)",
                params![person.as_str(), old],
            )?;
        }
        insert_record(&tx, &record, &self.local, self.now)?;
        // An agent's task news (#10672): marked, with what was asked and
        // the person's own exchange it was asked in, in the entry's
        // transaction; a hand-off that is no exchange of theirs refuses it.
        // A forget of a hand-off takes the news by this row ([`forget_in`]),
        // never by a source link: one would walk on to every later line
        // whose session was shown the news.
        if let Some(asks) = &agent_task {
            let news: i64 = tx.query_row(
                "SELECT rid FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id],
                |r| r.get(0),
            )?;
            tx.execute(
                "UPDATE entries SET category=?2 WHERE rid=?1",
                params![news, pai_msgs::known::AGENT_TASK],
            )?;
            for (asked, handoff, state) in asks {
                let handoff: i64 = tx
                    .query_row(
                        "SELECT rid FROM entries WHERE person=?1 AND id=?2 AND kind='exchange' AND rid!=?3",
                        params![person.as_str(), handoff, news],
                        |r| r.get(0),
                    )
                    .optional()?
                    .ok_or_else(|| bad("a hand-off ID is not an exchange of this person"))?;
                tx.execute(
                    "INSERT OR IGNORE INTO agent_asks(rid,handoff,asked,state) VALUES(?1,?2,?3,?4)",
                    params![news, handoff, asked, state],
                )?;
            }
        }
        // An exchange linked to a kept thing said again (#4753) is the line
        // that said it: the time is recorded now, with this line its origin.
        let mut said = Vec::new();
        if text.is_empty() && !self.said_pending.is_empty() {
            for source in sources {
                let rid: i64 = tx.query_row(
                    "SELECT rid FROM entries WHERE person=?1 AND id=?2",
                    params![person.as_str(), source],
                    |r| r.get(0),
                )?;
                if let Some(&(_, at)) = self.said_pending.iter().find(|(r, _)| *r == rid) {
                    if said_after(&tx, rid, at)? {
                        tx.execute(
                            "INSERT OR IGNORE INTO said_again(rid,at_unix_ms,origin) VALUES(?1,?2,?3)",
                            params![rid, at, id],
                        )?;
                    }
                    said.push(rid);
                }
            }
        }
        if let Some(on) = on {
            tx.execute(
                "INSERT INTO event_days(rid,day) SELECT rid,?3 FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id, on.to_string()],
            )?;
        }
        // Who said it (#2849): only ever the room's, checked by `speaker_of`.
        if let Some(speaker) = speaker {
            tx.execute(
                "INSERT INTO speakers(rid,speaker) SELECT rid,?3 FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id, speaker],
            )?;
        }
        // The kept things of the one known person whose keep this room
        // line was that it cites (checked by `keeper_of`): linked as its
        // sources across the two scopes, so their forget reaches it.
        if let Some((keeper, ids)) = keeper {
            for kept in ids {
                tx.execute(
                    "INSERT OR IGNORE INTO sources(child,parent) SELECT c.rid,k.rid FROM entries c JOIN entries k ON k.person=?3 AND k.id=?4 AND k.kind='kept' WHERE c.person=?1 AND c.id=?2",
                    params![person.as_str(), id, keeper.as_str(), kept],
                )?;
            }
        }
        if let Some(scope) = ruled {
            let rid: i64 = tx.query_row(
                "SELECT rid FROM entries WHERE person=? AND id=?",
                params![person.as_str(), id],
                |r| r.get(0),
            )?;
            for rule in rules {
                tx.execute(
                    "INSERT INTO sources(child,parent) SELECT ?1,rid FROM entries WHERE person=?2 AND id=?3",
                    params![rid, scope.as_str(), rule],
                )?;
            }
        }
        // A known person's kept thing, findable by meaning (#9388); an
        // exchange's own words too, when the backend takes exchanges.
        let meaning = if text.is_empty() { heard } else { text };
        crate::semantic::index(&mut self.semantic, &tx, person, id, meaning);
        tx.commit()?;
        self.said_pending.retain(|(rid, _)| !said.contains(rid));
        Ok(id)
    }

    pub fn kept(&self, person: &Person, max_bytes: usize) -> Result<Vec<Kept>> {
        self.kept_with(person, max_bytes, false)
    }

    /// [`Self::kept`], with `observations` what was noticed of the person
    /// too (#3113): their current observations, by the same ids, so a
    /// forget by name reaches "my favourite colour" kept without being
    /// asked. Newest first up to `max_bytes`, given oldest first.
    pub fn kept_with(
        &self,
        person: &Person,
        max_bytes: usize,
        observations: bool,
    ) -> Result<Vec<Kept>> {
        // A replaced kept thing (#2510) is no longer kept: only its history;
        // and a superseded observation is no longer what was noticed. An
        // app's fact (#7415) is not the person's own list: recall finds it.
        let mut statement=self.db.prepare("SELECT id,at_unix_ms,text FROM entries WHERE person=?1 AND (kind='kept' OR (?2 AND kind='observation')) AND active=1 AND rid NOT IN (SELECT rid FROM app_facts) ORDER BY id DESC")?;
        let rows = statement.query_map(params![person.as_str(), observations], |r| {
            Ok(Kept {
                id: r.get(0)?,
                at_unix_ms: r.get(1)?,
                text: r.get(2)?,
            })
        })?;
        let mut entries = vec![];
        let mut room = max_bytes.min(16384);
        for row in rows {
            let row = row?;
            if row.text.len() > room {
                break;
            }
            room -= row.text.len();
            entries.push(row);
        }
        entries.reverse();
        Ok(entries)
    }

    /// `person`'s own app facts (#7415), each with its source
    /// (`app:<name>`), for a forget about a thing alone (`kept
    /// {app_facts}`): never the hits note's list. Newest first up to
    /// `max_bytes` of the entries as the answer gives them (JSON, id, time
    /// and source with each text), so a page always fits the voice's answer
    /// cap (Tests' P2 on #9333: text bytes alone let 15,600 bytes of short
    /// facts serialize to 51,517); below `before` when given, given oldest
    /// first, and whether more were left out past the bytes.
    pub fn kept_app_facts(
        &self,
        person: &Person,
        max_bytes: usize,
        before: Option<u64>,
    ) -> Result<(Vec<(Kept, String)>, bool)> {
        let mut statement=self.db.prepare("SELECT e.id,e.at_unix_ms,e.text,a.source FROM entries e JOIN app_facts a ON a.rid=e.rid WHERE e.person=?1 AND e.kind='kept' AND e.active=1 AND e.id<?2 ORDER BY e.id DESC")?;
        let before = before.map_or(i64::MAX, |id| i64::try_from(id).unwrap_or(i64::MAX));
        let rows = statement.query_map(params![person.as_str(), before], |r| {
            Ok((
                Kept {
                    id: r.get(0)?,
                    at_unix_ms: r.get(1)?,
                    text: r.get(2)?,
                },
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut entries = vec![];
        let mut room = max_bytes.min(16384);
        let mut more = false;
        for row in rows {
            let row = row?;
            // The entry as `days_protocol` answers it, and its comma.
            let mut entry = serde_json::to_value(&row.0).unwrap_or_default();
            entry["source"] = serde_json::Value::from(row.1.as_str());
            let bytes = entry.to_string().len() + 1;
            if bytes > room {
                more = true;
                break;
            }
            room -= bytes;
            entries.push(row);
        }
        entries.reverse();
        Ok((entries, more))
    }

    pub fn recall(&self, person: &Person, ask: &Ask<'_>) -> Result<Vec<Entry>> {
        self.recall_wider(person, ask, Wider::default())
    }

    /// [`Self::recall`], with a span of days and the second version's
    /// rules ([`Wider`], #2176).
    pub fn recall_wider(&self, person: &Person, ask: &Ask<'_>, wider: Wider) -> Result<Vec<Entry>> {
        Ok(self.recall_wider_more(person, ask, wider)?.0)
    }

    /// [`Self::recall_wider`], and whether there was more than it gives
    /// ([`Self::find_more`]).
    pub fn recall_wider_more(
        &self,
        person: &Person,
        ask: &Ask<'_>,
        wider: Wider,
    ) -> Result<(Vec<Entry>, bool)> {
        let (records, more) = self.find_more(person, ask, &[], false, false, wider)?;
        let mut entries: Vec<Entry> = records.into_iter().filter_map(|r| r.legacy()).collect();
        entries.sort_by_key(|r| (r.at_unix_ms(), r.id()));
        Ok((entries, more))
    }

    /// Ranked data, never an answer. No overlap means no memory. A caller must
    /// still judge whether any returned record actually answers its question.
    pub fn search(&mut self, person: &Person, ask: &Ask<'_>, history: bool) -> Result<Vec<Record>> {
        self.search_wider(person, ask, history, Wider::default())
    }

    /// [`Self::search`], with a span of days and the second version's
    /// rules ([`Wider`], #2176).
    pub fn search_wider(
        &mut self,
        person: &Person,
        ask: &Ask<'_>,
        history: bool,
        wider: Wider,
    ) -> Result<Vec<Record>> {
        Ok(self.search_wider_more(person, ask, &[], history, wider)?.0)
    }

    /// [`Self::search_wider`], whether there was more than it gives
    /// ([`Self::find_more`]), and the ids a fused search found only by
    /// meaning, not by its keywords (none unfused; `meant` in the answer);
    /// with `also`, the query's other words searched too, into one list
    /// (#9773).
    pub fn search_wider_more(
        &mut self,
        person: &Person,
        ask: &Ask<'_>,
        also: &[String],
        history: bool,
        wider: Wider,
    ) -> Result<(Vec<Record>, bool, Vec<u64>)> {
        // Nothing to search for in the query nor in any other word, except
        // a day asked with `day_lines`: the day's lines ([`Self::find_more`],
        // RL's P2-1 on #9706).
        let words = || ask.query.into_iter().chain(also.iter().map(String::as_str));
        if ask.query.is_none()
            || (words().all(|query| search::query_with(query, wider.second).is_none())
                && !(wider.day_lines && ask.day.is_some()))
        {
            return Ok((Vec::new(), false, Vec::new()));
        }
        // #9681: a known person's own lines, by meaning too. Meaning search
        // off or failing gives none: keyword and names still rank. It reads
        // the query alone, and fusion needs the query's own expression
        // (`find_more_fused`), so a query of only common words searched for
        // its `also` words asks no meaning search whose lines would be
        // dropped (#9773, pre-review P3-1 on #9923). Without `also`, as
        // before.
        let fused = wider.fused
            && self.recall_fused
            && pai_msgs::known::is_person_id(person.as_str())
            && (also.is_empty()
                || ask
                    .query
                    .is_some_and(|query| search::query_with(query, wider.second).is_some()));
        let meant = if !fused {
            None
        } else if self.semantic.is_none() {
            Some(Vec::new())
        } else {
            // ponytail: any likeness counts; a floor score if a corpus shows
            // far-off lines crowding the answer.
            let query = wider
                .meaning_query
                .filter(|asked| !asked.trim().is_empty())
                .unwrap_or_else(|| ask.query.unwrap_or_default());
            match self.semantic_find_within(
                person,
                query,
                crate::semantic::MOST_FOUND,
                true,
                wider.meaning_within,
            ) {
                Ok(Some(found)) => Some(
                    found
                        .into_iter()
                        .filter(|&(_, score)| score > 0.0)
                        .map(|(id, _)| id)
                        .collect(),
                ),
                // A turn's hits past their meaning bound: the keyword hits
                // alone, as a search without `fused` gives them.
                Ok(None) => {
                    let cut = wider.meaning_within.unwrap_or_default().as_millis();
                    eprintln!("pai-memory: hits meaning cut at {cut} ms, keywords told");
                    None
                }
                Err(_) => Some(Vec::new()),
            }
        };
        let (records, more, meant_only) =
            self.find_more_fused(person, ask, also, true, history, wider, meant.as_deref())?;
        let used: Vec<u64> = records
            .iter()
            .filter(|record| record.kind == "observation")
            .map(|record| record.id)
            .collect();
        self.mark_used(person, &used)?;
        Ok((records, more, meant_only))
    }

    /// What a read gave is used, so it does not fade ([`UNUSED_DAYS`], the
    /// nightly `give_way`): `ids` of `person` marked now, once a day each, in
    /// the connection's memory (`temp.used_now`), never in a write the voice
    /// waits for (#9390: the turn's own search was cut at 60 ms while it
    /// committed with fsync). Expiry reads a held mark as the entry's last use,
    /// so a held use fades only when its own time is old and `maintain`, run
    /// before every request, commits nothing for it; [`Self::write_used`]
    /// writes them when a conversation closes (`session_close`), at the
    /// nightly pass and when the store is dropped. The process has no signal handler (main.rs), so a kill or a
    /// power cut loses the marks since the last of those, at most a day's,
    /// and never an entry. Marks are only compared in days.
    pub(crate) fn mark_used(&mut self, person: &Person, ids: &[u64]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let given = serde_json::to_string(ids).unwrap_or_else(|_| "[]".into());
        self.db.execute(
            "INSERT INTO temp.used_now(rid,at) SELECT rid,?3 FROM entries WHERE person=?1 AND id IN (SELECT value FROM json_each(?2)) AND used_unix_ms<?4 AND rid NOT IN (SELECT rid FROM temp.used_now)",
            params![person.as_str(), given, self.now, self.now.saturating_sub(DAY_MS)],
        )?;
        Ok(())
    }

    /// The held marks ([`Self::mark_used`]) written, in one transaction,
    /// and let go. Nothing held, nothing written.
    pub(crate) fn write_used(&mut self) -> Result<()> {
        let held: u64 = self
            .db
            .query_row("SELECT count(*) FROM temp.used_now", [], |r| r.get(0))?;
        if held == 0 {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE entries SET used_unix_ms=max(used_unix_ms,(SELECT at FROM temp.used_now u WHERE u.rid=entries.rid)) WHERE rid IN (SELECT rid FROM temp.used_now)",
            [],
        )?;
        tx.execute("DELETE FROM temp.used_now", [])?;
        tx.commit()?;
        Ok(())
    }

    /// The event day attached to this person's record, if one was kept.
    /// Search replies may include it so Voice can distinguish a coming
    /// event from one that already happened; older readers ignore the field.
    pub fn event_day(&self, person: &Person, id: u64) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT d.day FROM event_days d JOIN entries e ON e.rid=d.rid WHERE e.person=?1 AND e.id=?2 ORDER BY d.day LIMIT 1",
                params![person.as_str(), id],
                |row| row.get(0),
            )
            .optional()?)
    }
    /// Every event day kept for this person's records, by id, the earliest
    /// of each, in one query: the kept list's ([`Self::kept_with`]) days for
    /// its reply (#3987).
    pub fn event_days(&self, person: &Person) -> Result<std::collections::HashMap<u64, String>> {
        let mut statement = self.db.prepare(
            "SELECT e.id,min(d.day) FROM event_days d JOIN entries e ON e.rid=d.rid WHERE e.person=?1 GROUP BY e.id",
        )?;
        let rows = statement.query_map(params![person.as_str()], |row| {
            Ok((row.get::<_, u64>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    /// When each of this person's kept things was last said, by id, for
    /// those said again since they were kept (#4753, `said_again`); one not
    /// here was last said at its own `at_unix_ms`. In one query, as
    /// [`Self::event_days`].
    pub fn last_said(&self, person: &Person) -> Result<std::collections::HashMap<u64, u64>> {
        let mut statement = self.db.prepare(
            "SELECT e.id,max(a.at_unix_ms) FROM said_again a JOIN entries e ON e.rid=a.rid WHERE e.person=?1 GROUP BY e.id",
        )?;
        let rows = statement.query_map(params![person.as_str()], |row| {
            Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    /// The ids of the room's lines and kept facts marked a guest's (#8639,
    /// [`pai_msgs::known::GUEST_SPEAKER`]); none for a person's own scope,
    /// which is never marked. In one query, as [`Self::event_days`].
    pub fn guest_ids(&self, person: &Person) -> Result<BTreeSet<u64>> {
        if person.as_str() != Person::EVERYONE {
            return Ok(BTreeSet::new());
        }
        let mut statement = self.db.prepare(
            "SELECT e.id FROM speakers s JOIN entries e ON e.rid=s.rid WHERE e.person=?1 AND s.speaker=?2",
        )?;
        let rows = statement.query_map(
            params![person.as_str(), pai_msgs::known::GUEST_SPEAKER],
            |row| row.get::<_, u64>(0),
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    /// `person`'s next active exchange after their exchange `id` (said at
    /// `at_unix_ms`), when it was said at most `within_ms` after it: the
    /// line that goes on from it ("my dog Biscuit is a beagle", then "he's
    /// terrified of thunder"). The next of theirs by id (a person's ids
    /// count up in the order their lines are added, as they are said); none
    /// when that one is later or none follows.
    /// A search's `follow_ms` (the voice's the told next lines).
    pub(crate) fn next_said(
        &self,
        person: &Person,
        id: u64,
        at_unix_ms: u64,
        within_ms: u64,
    ) -> Result<Option<Record>> {
        let next: Option<(u64, u64)> = self
            .db
            .query_row(
                "SELECT id,at_unix_ms FROM entries WHERE person=?1 AND kind='exchange' AND id>?2 AND active=1 ORDER BY id LIMIT 1",
                params![person.as_str(), id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match next {
            Some((next, at)) if at >= at_unix_ms && at - at_unix_ms <= within_ms => {
                self.record(person, next)
            }
            _ => Ok(None),
        }
    }

    /// `person`'s newest exchange that changes their exchange `id` (said
    /// at `at_unix_ms`, `heard`) by the correction pull's own rule or a
    /// "scratch the" / "change of plans" cue opening the line or a clause
    /// ([`search::changes_what`]),
    /// said at most [`PULL_WITHIN_MS`] after it,
    /// read from the [`PULL_SCAN_MOST`] exchanges added after it: "scratch
    /// the hurdy gurdy, they want synthwave" for "I'm planning to pitch them
    /// a folk score with a hurdy gurdy". Each found line's own scan, so a
    /// change the pull's one scan from the answer's oldest line does not
    /// reach is still found. A search's `changes` (the voice's
    /// the told next lines).
    pub(crate) fn changed_by(
        &self,
        person: &Person,
        id: u64,
        at_unix_ms: u64,
        heard: &str,
    ) -> Result<Option<Record>> {
        let mut statement = self.db.prepare_cached(
            "SELECT id,at_unix_ms,heard FROM entries WHERE person=?1 AND kind='exchange' AND id>?2 AND active=1 ORDER BY id LIMIT ?3",
        )?;
        // Lines are added in the order they are said: the scan ends at the
        // first one past the bound, and the last change found is the newest.
        let mut newest = None;
        let rows =
            statement.query_map(params![person.as_str(), id, PULL_SCAN_MOST as i64], |row| {
                Ok((
                    row.get::<_, u64>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
        for row in rows {
            let (newer, at, said) = row?;
            if at > at_unix_ms.saturating_add(PULL_WITHIN_MS) {
                break;
            }
            if at > at_unix_ms && search::changes_what(heard, &said) {
                newest = Some(newer);
            }
        }
        match newest {
            Some(newer) => self.record(person, newer),
            None => Ok(None),
        }
    }

    /// The names `query`'s role words stand for in `person`'s own lines
    /// ([`search::alias_names`]), from their lines saying "my", "our",
    /// "named" or "called". ponytail: reads up to 400 such lines per
    /// request; an alias table kept at write time if a store grows past it.
    /// A `search` with `alias` also answers them (`aliases`, the voice's
    /// the role-name alias).
    pub(crate) fn alias_names(&self, person: &Person, query: &str) -> Result<Vec<String>> {
        #[cfg(test)]
        ALIAS_READS.with(|reads| reads.set(reads.get() + 1));
        let mut statement = self.db.prepare_cached(
            "SELECT e.heard FROM search JOIN entries e ON e.rid=search.rowid WHERE search MATCH '\"my\" OR \"our\" OR \"named\" OR \"called\"' AND e.person=?1 AND e.kind='exchange' AND e.active=1 ORDER BY e.at_unix_ms DESC LIMIT 400",
        )?;
        let lines = statement
            .query_map(params![person.as_str()], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(search::alias_names(query, &lines))
    }

    /// The records a search or recall gives, and whether more matched than
    /// it gives: one record past `limit`, or one that `max_bytes` left out
    /// (#3627: a voice tells a span's answer partial only when it is).
    /// With `also` (#9773), the query and each of those other words are
    /// keyword-searched alike, the same person, day, kinds and rules, and
    /// merged into one list: each record at the best rank any of them gave
    /// it, a tie to one the query itself found, then to the newer id.
    fn find_more(
        &self,
        person: &Person,
        ask: &Ask<'_>,
        also: &[String],
        observations: bool,
        history: bool,
        wider: Wider,
    ) -> Result<(Vec<Record>, bool)> {
        let (records, more, _) =
            self.find_more_fused(person, ask, also, observations, history, wider, None)?;
        Ok((records, more))
    }

    /// [`Self::find_more`]; with `meant` (#9681, a known person's meaning
    /// search ids, closest first, maybe none) and words asked, its keyword
    /// hits, `meant` and the lines naming the query's names
    /// ([`search::names`]) ranked together ([`search::fused`]). Each list
    /// holds only lines the keyword search could give: this person's, in
    /// the same days, kinds and activeness. Also the fused list's ids
    /// `meant` holds and its keyword hits do not, in its order (none
    /// unfused).
    #[allow(clippy::too_many_arguments)]
    fn find_more_fused(
        &self,
        person: &Person,
        ask: &Ask<'_>,
        also: &[String],
        observations: bool,
        history: bool,
        wider: Wider,
        meant: Option<&[u64]>,
    ) -> Result<(Vec<Record>, bool, Vec<u64>)> {
        // A query's words as searched, and its expression.
        // `read`: the names given for it (`Wider::aliases`), or none read yet.
        let words = |query: Option<&str>,
                     read: Option<&[String]>|
         -> Result<(Option<String>, Option<String>)> {
            let query = query.filter(|q| !q.trim().is_empty());
            // `alias`: the names a role in the query stands for, as more words.
            let widened = match query {
                Some(query) if wider.alias => {
                    let names = match read {
                        Some(names) => names.to_vec(),
                        None => self.alias_names(person, query)?,
                    };
                    (!names.is_empty()).then(|| format!("{query} {}", names.join(" ")))
                }
                _ => None,
            };
            let query = widened.or(query.map(str::to_owned));
            let expression = query.as_deref().and_then(|query| {
                if wider.stem {
                    search::query_stemmed(query, wider.second)
                } else {
                    search::query_with(query, wider.second)
                }
            });
            Ok((query, expression))
        };
        let (query, expression) = words(ask.query, wider.aliases)?;
        let query = query.as_deref();
        // #9773: the other words, each the same way.
        let others = also
            .iter()
            .map(|word| words(Some(word), None))
            .collect::<Result<Vec<_>>>()?;
        let any_expression = expression.is_some() || others.iter().any(|(_, e)| e.is_some());
        // All common words: nothing, except a day asked with `day_lines`,
        // whose lines the no-word query gives below (RL's P2-1 on #9706).
        if query.is_some() && !any_expression && !(wider.day_lines && ask.day.is_some()) {
            return Ok((vec![], false, vec![]));
        }
        let day = ask.day.map(|d| d.to_string());
        // One day is a span from it to itself; `day_to` without a first day
        // is never asked ([`crate::days_protocol`]).
        let last = wider.last_day.or(ask.day).map(|d| d.to_string());
        // A guest's lines only (#8639): the room's, never a person's own.
        let guest = wider.guest && person.as_str() == Person::EVERYONE;
        let pick = |words: bool| match (words, guest) {
            (true, false) => {
                "SELECT e.id,e.day FROM search JOIN entries e ON e.rid=search.rowid WHERE search MATCH ?1 AND e.person=?2 AND (?3 IS NULL OR ((e.kind='exchange' OR (?8 AND e.kind='kept')) AND e.day BETWEEN ?3 AND ?7)) AND (?4 OR e.kind!='observation') AND coalesce(e.category,'')!='talk' AND (?5 OR e.active=1) AND e.id NOT IN (SELECT value FROM json_each(?9)) ORDER BY search.rank,e.at_unix_ms DESC,e.id DESC LIMIT ?6"
            }
            (false, false) => {
                "SELECT e.id,e.day FROM entries e WHERE ?1 IS NULL AND e.person=?2 AND (?3 IS NULL OR e.day BETWEEN ?3 AND ?7) AND ((?4 AND e.kind!='kept') OR e.kind='exchange' OR (?8 AND ?3 IS NOT NULL AND e.kind='kept')) AND coalesce(e.category,'')!='talk' AND (?5 OR e.active=1) AND e.id NOT IN (SELECT value FROM json_each(?9)) ORDER BY CASE WHEN ?8 AND ?3 IS NOT NULL AND e.kind='kept' THEN 0 ELSE 1 END,e.at_unix_ms DESC,e.id DESC LIMIT ?6"
            }
            // Its lines and its kept facts, a day or not; nothing else.
            (true, true) => {
                "SELECT e.id,e.day FROM search JOIN entries e ON e.rid=search.rowid WHERE search MATCH ?1 AND e.person=?2 AND e.kind IN ('exchange','kept') AND (?3 IS NULL OR e.day BETWEEN ?3 AND ?7) AND (?5 OR e.active=1) AND ?4 IN (0,1) AND ?8 IN (0,1) AND EXISTS (SELECT 1 FROM speakers s WHERE s.rid=e.rid AND s.speaker='guest') AND e.id NOT IN (SELECT value FROM json_each(?9)) ORDER BY search.rank,e.at_unix_ms DESC,e.id DESC LIMIT ?6"
            }
            (false, true) => {
                "SELECT e.id,e.day FROM entries e WHERE ?1 IS NULL AND e.person=?2 AND e.kind IN ('exchange','kept') AND (?3 IS NULL OR e.day BETWEEN ?3 AND ?7) AND (?5 OR e.active=1) AND ?4 IN (0,1) AND ?8 IN (0,1) AND EXISTS (SELECT 1 FROM speakers s WHERE s.rid=e.rid AND s.speaker='guest') AND e.id NOT IN (SELECT value FROM json_each(?9)) ORDER BY e.at_unix_ms DESC,e.id DESC LIMIT ?6"
            }
        };
        let limit = ask.limit.min(50);
        // #9762: with the switch, a word search reads a wider pool and
        // ranks it by match count ([`rank_match_first`]); off, as before.
        let fused = meant.filter(|_| expression.is_some());
        // How many hits one query reads: with words, the match-count pool
        // (#9762) or, fused, more to rank against the others; else one past
        // the limit.
        let asked = |words: bool| {
            if self.rank_match_first && words {
                RANK_POOL
            } else if fused.is_some() {
                // Fused, more keyword hits to rank against the others, and one
                // past the most a search gives, so `more` still says so.
                51
            } else {
                limit + 1
            }
        };
        let not_ids = serde_json::to_string(wider.not_ids).expect("ids are JSON");
        let find = |expression: &Option<String>| -> Result<Vec<(u64, String)>> {
            let asked = asked(expression.is_some());
            Ok(self
                .db
                .prepare(pick(expression.is_some()))?
                .query_map(
                    params![
                        expression,
                        person.as_str(),
                        day,
                        observations,
                        history,
                        asked,
                        last,
                        wider.second,
                        not_ids
                    ],
                    |r| Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?)),
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        };
        // #9959 `spread`: a no-word read of a day or span gives `limit` rows
        // spread over all of them ([`spread_sql`]), and how many there were.
        let spread = wider.spread && day.is_some();
        let spread_total = std::cell::Cell::new(0usize);
        let no_words = || -> Result<Vec<(u64, String)>> {
            if !spread {
                return find(&None);
            }
            let rows = self
                .db
                .prepare(&spread_sql(pick(false)))?
                .query_map(
                    params![
                        Option::<String>::None,
                        person.as_str(),
                        day,
                        observations,
                        history,
                        limit,
                        last,
                        wider.second,
                        not_ids
                    ],
                    |r| {
                        Ok((
                            r.get::<_, u64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, usize>(2)?,
                        ))
                    },
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            spread_total.set(rows.first().map_or(0, |row| row.2));
            Ok(rows.into_iter().map(|(id, day, _)| (id, day)).collect())
        };
        // One query's keyword hits; none for words without an expression
        // (only an `also` word can leave the query so, #9773).
        let keyword =
            |query: Option<&str>, expression: &Option<String>| -> Result<Vec<(u64, String)>> {
                if query.is_some() && expression.is_none() {
                    return Ok(vec![]);
                }
                let mut found = if expression.is_none() {
                    no_words()?
                } else {
                    find(expression)?
                };
                // `stem`: the prefix fallback only when the stemmed query found
                // nothing (#9390 F2).
                if found.is_empty()
                    && wider.stem
                    && let Some(prefix) =
                        query.and_then(|query| search::query_prefix(query, wider.second))
                {
                    found = find(&Some(prefix))?;
                }
                Ok(found)
            };
        let mut found = keyword(query, &expression)?;
        if !others.is_empty() {
            // #9773: each id at the best rank any word gave it; a tie to
            // one the query itself found, then to the newer id, so an
            // alternate's hit never pushes the query's own out at a tie
            // (RL's P3 on #9923). ponytail: best rank, not a fusion of its
            // own.
            let mut best = std::collections::HashMap::new();
            for (rank, (id, day)) in found.into_iter().enumerate() {
                best.insert(id, (rank, true, day));
            }
            for (query, expression) in &others {
                for (rank, (id, day)) in keyword(query.as_deref(), expression)?
                    .into_iter()
                    .enumerate()
                {
                    let at = best.entry(id).or_insert((rank, false, day));
                    at.0 = at.0.min(rank);
                }
            }
            let mut merged: Vec<_> = best.into_iter().collect();
            merged.sort_by_key(|&(id, (rank, own, _))| (rank, !own, std::cmp::Reverse(id)));
            merged.truncate(asked(true));
            found = merged
                .into_iter()
                .map(|(id, (_, _, day))| (id, day))
                .collect();
        }
        // `day_lines` (the voice's `PAI_MEMORY_DAY_LINES_NO_WORD`): a day
        // or span asked with words none of its lines share gives that
        // span's lines, by the no-word query of the same `person` (and the
        // same guest rule): never another person's. Words asked but none
        // searchable give no keyword hits (`keyword`), so the no-word query
        // runs here for them too.
        let mut words = any_expression;
        if found.is_empty() && wider.day_lines && query.is_some() && day.is_some() {
            found = no_words()?;
            words = false;
        }
        let by_match = self.rank_match_first && words;
        // #9959: a spread read had more rows than it gave.
        let spreading = !words && spread_total.get() > found.len();
        let mut more = found.len() > limit || spreading;
        // #9773: an `also` word's matches count as the query's, here and in
        // the fused re-rank below.
        let counted = std::iter::once(query.unwrap_or_default())
            .chain(others.iter().filter_map(|(query, _)| query.as_deref()))
            .collect::<Vec<_>>()
            .join(" ");
        // The keyword order: the index's, or by match count (#9762).
        let mut ranked: Option<Vec<Record>> = None;
        let mut ids: Vec<u64> = if by_match {
            let pool = found
                .into_iter()
                .map(|(id, day)| {
                    let record = self
                        .record(person, id)?
                        .ok_or_else(|| bad("a search record is missing"))?;
                    Ok((record, day))
                })
                .collect::<Result<Vec<_>>>()?;
            let records = rank_match_first(&counted, pool);
            let ids = records.iter().map(|record| record.id).collect();
            ranked = Some(records);
            ids
        } else {
            found.into_iter().map(|(id, _)| id).collect()
        };
        let names = search::names(query.unwrap_or_default());
        let mut meant_only = vec![];
        if let Some(meant) = fused.filter(|meant| !meant.is_empty() || !names.is_empty()) {
            // The keyword search's own filter, without its words. ponytail:
            // reads every such line of the person's to match names, a few
            // ms for thousands; an index of names if a store grows past it.
            let mut lines = self.db.prepare(
                "SELECT e.id,e.heard||' '||e.said||' '||e.text FROM entries e WHERE e.person=?1 AND (?2 IS NULL OR ((e.kind='exchange' OR (?6 AND e.kind='kept')) AND e.day BETWEEN ?2 AND ?5)) AND (?3 OR e.kind!='observation') AND coalesce(e.category,'')!='talk' AND (?4 OR e.active=1) AND e.id NOT IN (SELECT value FROM json_each(?7)) ORDER BY e.at_unix_ms DESC,e.id DESC",
            )?;
            let mut eligible = std::collections::HashSet::new();
            let mut named = Vec::new();
            for line in lines.query_map(
                params![
                    person.as_str(),
                    day,
                    observations,
                    history,
                    last,
                    wider.second,
                    not_ids
                ],
                |r| Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?)),
            )? {
                let (id, text) = line?;
                eligible.insert(id);
                let count = search::names_in(&names, &text);
                if count > 0 {
                    named.push((id, count));
                }
            }
            named.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
            let meant: Vec<u64> = meant
                .iter()
                .copied()
                .filter(|id| eligible.contains(id))
                .collect();
            let named: Vec<u64> = named.into_iter().map(|(id, _)| id).collect();
            let fused_ids = search::fused(&[&ids, &meant, &named]);
            let keyword = std::mem::replace(&mut ids, fused_ids);
            meant_only = ids
                .iter()
                .copied()
                .filter(|id| meant.contains(id) && !keyword.contains(id))
                .collect();
            // Fusion's order replaces the keyword one. With
            // the interleave and #9762, a recall's fused list
            // that holds a line only meaning found is ranked by match count
            // and its 2 best such lines take the 2nd and 4th places; without
            // one (meaning search off, failing, finding none above 0, or only
            // lines the keyword search found too) fusion's order stands, so
            // a names-only fusion is ranked as without the switch. A turn's
            // hits (bounded, `meaning_within`) keep fusion's order too: the
            // re-rank reads each fused line again, outside that bound.
            let lifted: Vec<u64> =
                if self.fused_interleave && by_match && wider.meaning_within.is_none() {
                    meant_only
                        .iter()
                        .copied()
                        .take(MEANING_SLOTS.len())
                        .collect()
                } else {
                    vec![]
                };
            ranked = if lifted.is_empty() {
                None
            } else {
                let pool = ids
                    .iter()
                    .map(|&id| {
                        let record = self
                            .record(person, id)?
                            .ok_or_else(|| bad("a search record is missing"))?;
                        let day: String = self.db.query_row(
                            "SELECT day FROM entries WHERE person=?1 AND id=?2",
                            params![person.as_str(), id],
                            |r| r.get(0),
                        )?;
                        Ok((record, day))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let ranked = rank_match_first(&counted, pool);
                Some(meaning_in(ranked, &lifted))
            };
        }
        if fused.is_some() {
            ids.truncate(limit + 1);
            // A spread day had more than it gives, whatever is left of it.
            more = ids.len() > limit || spreading;
        }
        let records: Vec<Record> = match ranked {
            Some(records) => records,
            None => ids
                .into_iter()
                .take(limit)
                .map(|id| {
                    self.record(person, id)?
                        .ok_or_else(|| bad("a search record is missing"))
                })
                .collect::<Result<Vec<_>>>()?,
        };
        let mut result = vec![];
        let mut room = ask.max_bytes.min(16384);
        for entry in records.into_iter().take(limit) {
            if entry.bytes() > room {
                more = true;
                // A spread day's older lines still fit after a long one
                // (#9959): the day is not cut to its newest.
                if spreading {
                    continue;
                }
                break;
            }
            room -= entry.bytes();
            result.push(entry);
        }
        // A known person's own lines only, as `newer_first` below.
        if self.correction_pull && person.as_str() != Person::EVERYONE {
            more |= self.pull_corrections(
                person,
                &mut result,
                limit,
                ask.max_bytes.min(16384),
                wider.not_ids,
            )?;
        }
        // Never the room's set: its lines are many speakers', and one's
        // line must not mark another's `earlier` (the HOLD on #5049).
        if wider.newer_first && person.as_str() != Person::EVERYONE {
            let corrected = search::corrected_by(&person_lines(&result));
            let mut ranked: Vec<Option<Record>> = result.into_iter().map(Some).collect();
            result = search::newer_first(&corrected)
                .into_iter()
                .filter_map(|line| ranked[line].take())
                .collect();
        }
        Ok((result, more, meant_only))
    }

    /// [`Self::enable_correction_pull`] over `result`: the person's later
    /// exchanges that change a found line ([`search::follows_up`]), the
    /// newest first, each just before that line (one already in `result`
    /// below it moved there), then `limit` and `room` cut from the tail.
    /// Whether the cut left any out.
    fn pull_corrections(
        &self,
        person: &Person,
        result: &mut Vec<Record>,
        limit: usize,
        room: usize,
        not_ids: &[u64],
    ) -> Result<bool> {
        let Some(first) = result.iter().map(|record| record.at_unix_ms).min() else {
            return Ok(false);
        };
        let last = result
            .iter()
            .map(|record| record.at_unix_ms)
            .max()
            .unwrap_or(first);
        let started = std::time::Instant::now();
        let later = self.pull_scan(
            person,
            first,
            last.saturating_add(PULL_WITHIN_MS),
            not_ids,
            PULL_SCAN_MOST,
        )?;
        // Counts and time only, never a word.
        eprintln!(
            "pai-memory days: correction pull read {} of at most {PULL_SCAN_MOST} later lines in {} ms",
            later.len(),
            started.elapsed().as_millis()
        );
        if later.is_empty() {
            return Ok(false);
        }
        // A change already found below its line (so cut from the model's
        // top few) moves to just before it, as a pulled one does; one
        // already above it stays where it is (#9813).
        let found: BTreeMap<u64, usize> = result
            .iter()
            .enumerate()
            .map(|(rank, record)| (record.id, rank))
            .collect();
        let mut taken: BTreeSet<u64> = found.keys().copied().collect();
        let mut moved = BTreeSet::new();
        let picks: BTreeMap<u64, Vec<u64>> = person_lines(result)
            .into_iter()
            .enumerate()
            .map(|(rank, (at, line, words))| {
                let ids = later
                    .iter()
                    .filter(|(id, later_at, heard)| {
                        *later_at > at
                            && *later_at <= at.saturating_add(PULL_WITHIN_MS)
                            && search::follows_up(words, heard)
                            && match found.get(id) {
                                Some(&below) => below > rank && moved.insert(*id),
                                None => taken.insert(*id),
                            }
                    })
                    .take(PULL_PER_LINE)
                    .map(|(id, _, _)| *id)
                    .collect();
                (line, ids)
            })
            .collect();
        let order: Vec<u64> = result.iter().map(|record| record.id).collect();
        let mut records: BTreeMap<u64, Record> = std::mem::take(result)
            .into_iter()
            .map(|record| (record.id, record))
            .collect();
        for &id in picks.values().flatten() {
            if let std::collections::btree_map::Entry::Vacant(slot) = records.entry(id) {
                slot.insert(
                    self.record(person, id)?
                        .ok_or_else(|| bad("a search record is missing"))?,
                );
            }
        }
        // A line after its picks, and a moved pick after its own picks; a
        // pick is always later than its line, so this ends.
        fn put(
            id: u64,
            picks: &BTreeMap<u64, Vec<u64>>,
            records: &mut BTreeMap<u64, Record>,
            pulled: &mut Vec<Record>,
        ) {
            for &pick in picks.get(&id).into_iter().flatten() {
                put(pick, picks, records, pulled);
            }
            pulled.extend(records.remove(&id));
        }
        let mut pulled = Vec::with_capacity(records.len());
        for id in order {
            if !moved.contains(&id) {
                put(id, &picks, &mut records, &mut pulled);
            }
        }
        let given = pulled.len();
        let mut used = 0;
        let kept = pulled
            .iter()
            .take(limit)
            .take_while(|record| {
                used += record.bytes();
                used <= room
            })
            .count();
        pulled.truncate(kept);
        *result = pulled;
        Ok(kept < given)
    }

    /// [`Self::pull_corrections`]'s read: `person`'s active exchanges after
    /// `after` up to `until`, never one of `not_ids` (the conversation going
    /// on, so a change said moments ago is not told back as a memory), at
    /// most `most` of them, the oldest first; given newest first.
    fn pull_scan(
        &self,
        person: &Person,
        after: u64,
        until: u64,
        not_ids: &[u64],
        most: usize,
    ) -> Result<Vec<(u64, u64, String)>> {
        let not_ids = serde_json::to_string(not_ids).expect("ids are JSON");
        let mut later = self
            .db
            .prepare(
                "SELECT id,at_unix_ms,heard FROM entries WHERE person=?1 AND kind='exchange' AND active=1 AND coalesce(category,'')!='talk' AND at_unix_ms>?2 AND at_unix_ms<=?3 AND id NOT IN (SELECT value FROM json_each(?4)) ORDER BY at_unix_ms,id LIMIT ?5",
            )?
            .query_map(params![person.as_str(), after, until, not_ids, most], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        later.reverse();
        Ok(later)
    }

    /// For `newer_first`: which of `records` a later one of them corrects
    /// ([`search::corrected_by`]), each `true` one an earlier version.
    pub fn earlier(records: &[Record]) -> Vec<bool> {
        search::corrected_by(&person_lines(records))
            .into_iter()
            .map(|newer| newer.is_some())
            .collect()
    }

    /// [`Self::earlier`], for a recall's entries.
    pub fn earlier_entries(entries: &[Entry]) -> Vec<bool> {
        let lines: Vec<(u64, u64, &str)> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Exchange(exchange) => {
                    (exchange.at_unix_ms, exchange.id, exchange.heard.as_str())
                }
                Entry::Kept(kept) => (kept.at_unix_ms, kept.id, kept.text.as_str()),
            })
            .collect();
        search::corrected_by(&lines)
            .into_iter()
            .map(|newer| newer.is_some())
            .collect()
    }

    pub fn record(&self, person: &Person, id: u64) -> Result<Option<Record>> {
        read_record(&self.db, person, id)
    }

    /// When this person's record `id` was replaced (#2510): the
    /// `at_unix_ms` of the newer version that replaced it, through
    /// `replacements`; `None` for one never replaced.
    pub fn replaced_at(&self, person: &Person, id: u64) -> Result<Option<u64>> {
        Ok(self.db.query_row(
            "SELECT min(n.at_unix_ms) FROM replacements r JOIN entries o ON o.rid=r.older JOIN entries n ON n.rid=r.newer WHERE o.person=?1 AND o.id=?2 AND n.person=?1",
            params![person.as_str(), id],
            |r| r.get::<_, Option<u64>>(0),
        )?)
    }

    /// An observation of `person`'s, as the observe pass keeps one, for
    /// tests: `active` false is one superseded.
    #[cfg(test)]
    pub(crate) fn observe_for_test(
        &mut self,
        person: &Person,
        at: u64,
        text: &str,
        active: bool,
    ) -> u64 {
        ensure_person(&self.db, person).unwrap();
        let id = next_id(&self.db, person).unwrap();
        insert_record(
            &self.db,
            &Record {
                id,
                person: person.as_str().into(),
                kind: "observation".into(),
                at_unix_ms: at,
                heard: String::new(),
                said: String::new(),
                text: text.into(),
                category: Some(tidy::Category::Preference),
                source_ids: vec![],
                supersedes: None,
                active,
            },
            &self.local,
            self.now,
        )
        .unwrap();
        id
    }

    /// A targeted forget by the selective rule ([`selective_descendants`]).
    pub fn forget(&mut self, person: &Person, id: u64) -> Result<u64> {
        self.forget_linked(person, id, true)
    }

    /// [`Self::forget`], `selective` or not. Not, everything linked to a
    /// kept thing or an observation goes with it, as before this rule: what
    /// a request without `selective` gets, so an older voice, and one whose
    /// links say what was used (the used-sources link), forget as before.
    pub fn forget_linked(&mut self, person: &Person, id: u64, selective: bool) -> Result<u64> {
        // Marked first, found or not: what they asked to forget may be a
        // line nothing else names (`Days::forget_mark`).
        self.forget_mark(person)?;
        let count = self.forget_here(person, id, selective)?;
        self.forget_set_aside()?;
        Ok(count)
    }

    /// A known person's own exchanges (what they said and the lamp said,
    /// never kept) with every key word of any of `about` (a forget about a
    /// thing's subjects, as `service_records_forget` matches them: lower
    /// case, without accents, a plural its singular), each forgotten as
    /// `forget {id}` of an exchange forgets it: what derives from it goes
    /// too (its talk notes), never a kept thing (#3113). A forget about a
    /// thing matched kept things and observations only, so recall still
    /// found the talk about it (lamp-06c1, 11 Nov: "forget the recheck
    /// party", then "what happened with the recheck party?"). The room's
    /// exchanges are everyone's in the house: never reached here. Marked
    /// for the night first, found or not ([`Self::forget_mark`]). How many
    /// exchanges went.
    pub fn exchanges_forget(&mut self, person: &Person, about: &[Vec<String>]) -> Result<u64> {
        crate::service_records::owner_only(person)?;
        let subjects = crate::service_records::subjects_of(about);
        if subjects.is_empty() {
            return Ok(0);
        }
        self.forget_mark(person)?;
        let matching = self.exchanges_about(person, &subjects)?;
        // Each is forgotten as `forget {id}` forgets it, in turn, but all in
        // one transaction: one commit for the lot, not one a turn. lamp-06c1,
        // 21 Nov: ~101 matching turns took ~15 s at one commit each, far past
        // the voice's answer budget. A failure part way removes none.
        let tx = self.db.transaction()?;
        // The sources kept as `origins` once for the lot, not once a turn:
        // a forget only removes links, so a second time adds none.
        keep_origins(&tx)?;
        let (mut removed, mut gone, mut unsent) = (0, Vec::new(), None);
        for id in matching {
            if let Some((count, took, kept)) =
                forget_in(&tx, person, id, false, self.unsent_asked, &self.epoch, true)?
            {
                if count > 0 {
                    removed += 1;
                }
                gone.extend(took);
                unsent = crate::history_unsent::joined(unsent, kept);
            }
        }
        tx.commit()?;
        self.told(gone);
        self.unsent = crate::history_unsent::joined(self.unsent, unsent);
        if removed > 0 {
            self.forget_set_aside()?;
        }
        Ok(removed)
    }

    /// `person`'s own exchanges with every key word of any of `subjects`,
    /// oldest first ([`Self::exchanges_forget`]).
    fn exchanges_about(&self, person: &Person, subjects: &[Vec<String>]) -> Result<Vec<u64>> {
        let mut statement = self.db.prepare(
            "SELECT id,heard,said FROM entries WHERE person=?1 AND kind='exchange' ORDER BY id",
        )?;
        Ok(statement
            .query_map([person.as_str()], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|(_, heard, said)| {
                crate::service_records::about_any(subjects, &format!("{heard} {said}"))
            })
            .map(|(id, _, _)| id)
            .collect())
    }

    fn forget_here(&mut self, person: &Person, id: u64, selective: bool) -> Result<u64> {
        let tx = self.db.transaction()?;
        let Some((count, gone, unsent)) = forget_in(
            &tx,
            person,
            id,
            selective,
            self.unsent_asked,
            &self.epoch,
            false,
        )?
        else {
            return Ok(0);
        };
        tx.commit()?;
        self.told(gone);
        self.unsent = crate::history_unsent::joined(self.unsent, unsent);
        Ok(count)
    }
    /// The room's lines `speaker` said (#2849, the voice's
    /// the room speaker, after that person's own `forget_all`):
    /// the room's (`everyone`) exchanges and kept things whose `speakers`
    /// row is theirs, with their versions but for a version someone else
    /// was seen saying (a correction of theirs by another, or theirs of
    /// another's: those words are the other's); and an observation of the
    /// room's made only from those, every one of its sources among them.
    /// A kept thing goes only when it is named, here by its own speakers
    /// row (#3113, Friday's P1 on #3213): one kept in a conversation they
    /// spoke in, said by someone unseen, stays. One also made from anyone
    /// else's line stays, and so does that line: the walk never climbs from
    /// what goes to its other sources, and takes no sibling (the #3127
    /// shape). Nothing of any person's own scope is reached. How many went.
    pub fn forget_said(&mut self, speaker: &str) -> Result<u64> {
        if !pai_msgs::known::is_person_id(speaker) {
            return Err(bad("a speaker is the id of one person the eyes know"));
        }
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM doomed", [])?;
        tx.execute(
            "INSERT INTO doomed SELECT e.rid FROM speakers s JOIN entries e ON e.rid=s.rid WHERE s.speaker=?1 AND e.person=?2",
            params![speaker, Person::EVERYONE],
        )?;
        // Their versions, both ways, stopping at one someone else was seen
        // saying: it stays, and so does what lies past it (Friday's P2 on
        // #3213). An adopted version is now someone's own and stops this
        // room-only walk too; adoption keeps its links for ordinary forget.
        tx.execute(
            "WITH RECURSIVE chain(rid) AS (SELECT rid FROM doomed UNION SELECT r.newer FROM replacements r JOIN chain c ON r.older=c.rid JOIN entries e ON e.rid=r.newer WHERE e.person=?2 AND NOT EXISTS (SELECT 1 FROM speakers p WHERE p.rid=r.newer AND p.speaker!=?1) UNION SELECT r.older FROM replacements r JOIN chain c ON r.newer=c.rid JOIN entries e ON e.rid=r.older WHERE e.person=?2 AND NOT EXISTS (SELECT 1 FROM speakers p WHERE p.rid=r.older AND p.speaker!=?1)) INSERT OR IGNORE INTO doomed SELECT rid FROM chain",
            params![speaker, Person::EVERYONE],
        )?;
        // One step down from what is named, never up: only what has at
        // least one source and none outside it, read whole before any of
        // it joins, so nothing goes for having come from what goes this way.
        let made: Vec<i64> = tx
            .prepare("SELECT e.rid FROM entries e WHERE e.person=?2 AND e.kind='observation' AND e.rid NOT IN (SELECT rid FROM doomed) AND EXISTS (SELECT 1 FROM sources s WHERE s.child=e.rid) AND NOT EXISTS (SELECT 1 FROM sources s WHERE s.child=e.rid AND s.parent NOT IN (SELECT rid FROM doomed)) AND NOT EXISTS (SELECT 1 FROM speakers p WHERE p.rid=e.rid AND p.speaker!=?1)")?
            .query_map(params![speaker, Person::EVERYONE], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for rid in made {
            tx.execute("INSERT OR IGNORE INTO doomed VALUES (?1)", [rid])?;
        }
        talk_with_doomed(&tx)?;
        said_again_with_doomed(&tx)?;
        let gone = doomed_exchanges(&tx)?;
        let unsent = crate::history_unsent::keep(&tx, self.unsent_asked, &self.epoch, &gone, None)?;
        let count = erase(&tx)?;
        tx.commit()?;
        self.told(gone);
        self.unsent = crate::history_unsent::joined(self.unsent, unsent);
        self.forget_set_aside()?;
        Ok(count)
    }
    pub fn forget_last(&mut self, person: &Person, only: Option<Kind>) -> Result<Option<Removed>> {
        self.forget_mark(person)?;
        let kind = only.map(|k| match k {
            Kind::Kept => "kept",
            Kind::Exchange => "exchange",
        });
        let id:Option<u64>=self.db.query_row("SELECT id FROM entries WHERE person=?1 AND kind!='observation' AND (?2 IS NULL OR kind=?2) ORDER BY id DESC LIMIT 1",params![person.as_str(),kind],|r|r.get(0)).optional()?;
        let Some(id) = id else {
            self.forget_set_aside()?;
            return Ok(None);
        };
        let record = self
            .record(person, id)?
            .ok_or_else(|| bad("the last record is missing"))?;
        self.forget(person, id)?;
        Ok(Some(Removed {
            kind: if record.kind == "kept" {
                Kind::Kept
            } else {
                Kind::Exchange
            },
            id,
            at_unix_ms: record.at_unix_ms,
        }))
    }
    pub fn forget_all(&mut self, person: Option<&Person>) -> Result<u64> {
        let tx = self.db.transaction()?;
        let mut gone = Vec::new();
        let count = empty(&tx, person, &mut gone)?;
        crate::service_records::mark_forgot(&tx, person, self.now)?;
        // Everyone's forget everything reaches nothing on the account: none
        // kept for it. A known person's is kept as their whole history.
        let unsent = match person {
            Some(person) => crate::history_unsent::keep(
                &tx,
                self.unsent_asked,
                &self.epoch,
                &gone,
                Some(person.as_str()),
            )?,
            None => None,
        };
        // Everyone's forget everything wipes the store whole: a new epoch,
        // so no id given after it names a turn of before (#7771). What it
        // removed is told under the old.
        let epoch = if person.is_none() {
            Some(mint_history_epoch(&tx)?)
        } else {
            None
        };
        tx.commit()?;
        self.told(gone);
        self.unsent = crate::history_unsent::joined(self.unsent, unsent);
        if let Some(epoch) = epoch {
            self.epoch = epoch;
        }
        self.forget_set_aside()?;
        Ok(count)
    }

    /// `gone` (scope and id) taken for the answer, each with its turn id
    /// under this store's epoch now.
    fn told(&mut self, gone: Vec<(String, u64)>) {
        let epoch = &self.epoch;
        self.forgot
            .extend(gone.into_iter().map(|(scope, id)| Forgot {
                turn: pai_msgs::history_turn_id(epoch, &scope, id),
                scope,
                id,
            }));
    }

    /// This store's epoch for the account's history ids (#7771).
    pub fn history_epoch(&self) -> &str {
        &self.epoch
    }

    /// The exchanges the forgets since the last call removed, by scope and
    /// id, and none kept after (#7771).
    pub fn take_forgot(&mut self) -> Vec<Forgot> {
        std::mem::take(&mut self.forgot)
    }

    /// The range of the rows this request's forgets kept for the account's
    /// history ([`crate::history_unsent`]), and none kept after.
    pub fn take_unsent(&mut self) -> Option<(u64, u64)> {
        self.unsent.take()
    }

    /// The ids a forget's answer had no room for, kept for paging beside
    /// every other forget's, under the token returned (`None` for no
    /// rest, and nothing kept). The token is this open store's own random
    /// base and a count, so one given before a restart (or a reopen), or by
    /// another store, never names a rest kept after.
    pub fn keep_forgot_rest(&mut self, rest: Vec<Forgot>) -> Option<String> {
        if rest.is_empty() {
            return None;
        }
        let base = *self.forgot_rest_base.get_or_insert_with(forgot_rest_base);
        self.forgot_rests_made += 1;
        let token = format!("{:016x}", base.wrapping_add(self.forgot_rests_made));
        while self.forgot_rests.len() >= FORGOT_RESTS_KEPT {
            if let Some((_, gone)) = self.forgot_rests.pop_front() {
                eprintln!(
                    "pai-memory days: {} exchange ids of an older forget were never paged; let go",
                    gone.len()
                );
            }
        }
        self.forgot_rests.push_back((token.clone(), rest.into()));
        Some(token)
    }

    /// The next `most` of what [`Self::keep_forgot_rest`] kept under
    /// `token`, and whether more remain; `None` for a token not kept (never
    /// given, let go, paged out, or from before a restart). The last page
    /// lets the rest go.
    pub fn forgot_page(&mut self, token: &str, most: usize) -> Option<(Vec<Forgot>, bool)> {
        let at = self
            .forgot_rests
            .iter()
            .position(|(kept, _)| kept == token)?;
        let rest = &mut self.forgot_rests[at].1;
        let take = rest.len().min(most);
        let page = rest.drain(..take).collect();
        let more = !rest.is_empty();
        if !more {
            self.forgot_rests.remove(at);
        }
        Some((page, more))
    }

    /// Everything kept for one person and every rule in their rules scope
    /// (`Person::rules`), in one transaction: the app's removal of the
    /// person (`docs/memory.md`, "Forgetting a person"). The same erase as
    /// [`Self::forget_all`] of each, so a crash between them never leaves
    /// the person forgotten and their rules kept. Their id comes off every
    /// room line they were seen saying in the same transaction, so no one
    /// later remembered by the same name takes those lines over
    /// (reviewer-three's P2 on #3213); the lines stay, as they did before
    /// the speakers table. The removed entries, then the removed rules.
    pub fn forget_person(&mut self, person: &Person) -> Result<(u64, u64)> {
        let rules = person
            .rules()
            .ok_or_else(|| Error::new("bad_person", "the person has no rules scope"))?;
        let tx = self.db.transaction()?;
        let removed = empty(&tx, Some(person), &mut Vec::new())?;
        let ruled = empty(&tx, Some(&rules), &mut Vec::new())?;
        tx.execute("DELETE FROM speakers WHERE speaker=?1", [person.as_str()])?;
        crate::service_records::mark_forgot(&tx, Some(person), self.now)?;
        tx.commit()?;
        self.forget_set_aside()?;
        Ok((removed, ruled))
    }

    /// A set-aside database is the person's memory too, and this build can't
    /// reach a fact or a person inside it: every forget removes it whole,
    /// with its sidecars, so nothing said forgotten stays on disk (#2067).
    pub(crate) fn forget_set_aside(&mut self) -> Result<()> {
        remove_set_aside(&self.dir, None)?;
        self.set_aside = None;
        Ok(())
    }

    /// The newest database a newer build wrote that this one set aside,
    /// while it is still in the directory: health says it on every start.
    pub fn set_aside(&self) -> Option<&str> {
        self.set_aside.as_deref()
    }

    /// Enable connection-local counters for health reports. Their table and
    /// triggers are temporary; the durable schema and records are unchanged.
    /// Repeated calls do nothing, and reopening the store disables them.
    pub fn enable_health_counts(&mut self) -> Result<()> {
        crate::health_counts::enable(&mut self.db)?;
        Ok(())
    }

    /// Tell each added, removed or moved exchange and kept thing to the
    /// tiered store's mirror (`PAI_MEMORY_TIERS`, [`crate::tiers`]). Its
    /// table and triggers are temporary, like the health counts'; the
    /// durable schema and records are unchanged, and a store never enabled
    /// has neither.
    pub fn enable_tiers_log(&mut self) -> Result<()> {
        crate::tiers_log::enable(&mut self.db)?;
        Ok(())
    }

    /// Undo [`Self::enable_tiers_log`]: its triggers and table go, with
    /// whatever was not taken, so nothing grows on a connection whose
    /// tiers could not start. Done once it is off.
    pub fn disable_tiers_log(&mut self) -> Result<()> {
        crate::tiers_log::disable(&self.db)?;
        Ok(())
    }

    /// The changes since the last take, after [`Self::enable_tiers_log`].
    /// Call between requests, so each change told is committed.
    pub fn take_tiers_log(&mut self) -> Result<Vec<crate::tiers_log::Change>> {
        Ok(crate::tiers_log::take(&self.db)?)
    }

    /// Every exchange and kept thing held, by scope and id.
    pub fn tiers_known(&self) -> Result<Vec<(String, u64)>> {
        Ok(crate::tiers_log::known(&self.db)?)
    }

    /// Constant-time counts on this connection, after `enable_health_counts`.
    /// Call between requests so the snapshot describes committed records.
    pub fn health_counts(&self) -> Result<crate::health_counts::Counts> {
        Ok(crate::health_counts::sqlite(&self.db)?)
    }

    pub fn status(&self, person: Option<&Person>) -> Result<Vec<Status>> {
        let mut statement=self.db.prepare("SELECT p.person,sum(CASE WHEN e.kind='exchange' THEN 1 ELSE 0 END),sum(CASE WHEN e.kind='kept' THEN 1 ELSE 0 END),coalesce(sum(length(CAST(e.heard AS BLOB))+length(CAST(e.said AS BLOB))+length(CAST(e.text AS BLOB))),0),min(CASE WHEN e.kind='exchange' THEN e.day END),max(CASE WHEN e.kind='exchange' THEN e.day END),p.skipped FROM people p LEFT JOIN entries e ON e.person=p.person WHERE ?1 IS NULL OR p.person=?1 GROUP BY p.person ORDER BY p.person")?;
        Ok(statement
            .query_map([person.map(Person::as_str)], |r| {
                Ok(Status {
                    person: r.get(0)?,
                    exchanges: r.get(1)?,
                    kept: r.get(2)?,
                    bytes: r.get(3)?,
                    oldest_day: r.get(4)?,
                    newest_day: r.get(5)?,
                    skipped_lines: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// A role write belongs to the exact session that admitted it. Check
    /// under the write transaction, so a forget cannot slip between the
    /// check and the mutation. Missing and invalidated sessions fail closed.
    pub fn role_set_session(
        &mut self,
        person: &Person,
        session: &str,
        generation: u64,
        name: &str,
    ) -> Result<()> {
        known_only(person)?;
        identifier(session)?;
        let name = store::tidy(name, ROLE_BYTES);
        if !name.chars().any(char::is_alphanumeric) {
            return Err(Error::new("empty", "there is no name for the role"));
        }
        let tx = self.db.transaction()?;
        role_session(&tx, person, session, generation)?;
        tx.execute("INSERT INTO roles(person,name,at_unix_ms) VALUES(?1,?2,?3) ON CONFLICT(person) DO UPDATE SET name=excluded.name,at_unix_ms=excluded.at_unix_ms", params![person.as_str(), name, self.now])?;
        tx.commit()?;
        Ok(())
    }

    pub fn role_end_session(
        &mut self,
        person: &Person,
        session: &str,
        generation: u64,
    ) -> Result<bool> {
        known_only(person)?;
        identifier(session)?;
        let tx = self.db.transaction()?;
        role_session(&tx, person, session, generation)?;
        let ended = tx.execute("DELETE FROM roles WHERE person=?1", [person.as_str()])? > 0;
        tx.commit()?;
        Ok(ended)
    }

    /// `person`'s role, if they set one and have not ended it.
    pub fn role(&self, person: &Person) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT name FROM roles WHERE person=?1",
                [person.as_str()],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn session_open(
        &mut self,
        person: &Person,
        session: &str,
        max_bytes: usize,
    ) -> Result<Note> {
        self.session_open_with(person, session, max_bytes, false)
    }

    /// [`Days::session_open`], with the voice's `PAI_MEMORY_PROFILE`
    /// (`profile`, the memory owner's Tiers-ideas plan, 3 Nov; the owner
    /// profile idea adapted from memory-tiers, `tiers/recall-adapter`):
    /// the note is filled in two passes. First a band of at most
    /// [`PROFILE_BYTES`] and [`PROFILE_FACTS`] of preferences and kept
    /// facts, newest first, so open threads cannot crowd tastes and habits
    /// out. Then promises, threads and the rest, as without it, in what is
    /// left of the same cap. The candidates, the person and the cap are
    /// the ones without it, and the chosen facts are written in the same
    /// order: only which of them fit can change. Without it, the note is
    /// the one before it, byte for byte. A frozen note is reused as it is.
    pub fn session_open_with(
        &mut self,
        person: &Person,
        session: &str,
        max_bytes: usize,
        profile: bool,
    ) -> Result<Note> {
        self.session_open_rich(person, session, max_bytes, profile, false, false)
    }

    /// [`Days::session_open_with`], and with `rich` (the voice's
    /// `PAI_MEMORY_NOTE_RICH`, #9389, off unless set, on in the product): a known
    /// person's own note may be up to [`RICH_NOTE_MOST`] bytes
    /// ([`note_cap`]), and holds their summary in its own field,
    /// `"summary"` (their latest current weekly chapter, else their newest
    /// talk note, its oldest key facts left out to fit; at most
    /// [`SUMMARY_BYTES`] and half the cap). The room's, a rules scope's and
    /// any other scope's note has no summary and keeps [`NOTE_BYTES`]. In
    /// every scope the facts are ranked: promises and facts with an event
    /// day first, then by kind weight times `exp(-age_days / 30)`
    /// ([`rich_weight`]), at most [`RICH_FACTS`], filled greedily, the
    /// profile band first with `profile`, and written in that order. A
    /// forget that takes a chapter or a talk note invalidates the person's
    /// frozen notes as any forget does, and the next open no longer finds
    /// it. Without `rich`, the note is [`Days::session_open_with`]'s, byte
    /// for byte.
    ///
    /// With `rich` and `nightly` (the voice's
    /// `PAI_MEMORY_NOTE_NIGHTLY_SUMMARY`, #9395, off unless set, on in
    /// the product, #9674), a known person's own note also holds their latest nightly
    /// summary ([`Days::summary`]) in `"about"`, the note's first field: it
    /// takes the summary's room first ([`SUMMARY_BYTES`], half the cap), and
    /// the chapter or talk note only what it leaves; one past that room, or
    /// past the cap once escaped, is left out. Never in the room's or any
    /// other scope's note, never another person's. Without `nightly`, the
    /// note is as before, byte for byte.
    pub fn session_open_rich(
        &mut self,
        person: &Person,
        session: &str,
        max_bytes: usize,
        profile: bool,
        rich: bool,
        nightly: bool,
    ) -> Result<Note> {
        self.session_open_habits(person, session, max_bytes, profile, rich, nightly, false)
    }

    /// [`Days::session_open_rich`], and with `habits` (the voice's
    /// the habits note, #9425, off unless set): the owner's own note (the
    /// voice asks only on the owner's open) also holds their habits in its own field, `"habits"`
    /// (`[{id,text}]`, [`Days::note_habits`]): at most [`HABITS_MOST`],
    /// adding at most [`HABITS_BYTES`], taken from the cap before the facts
    /// as the summary is. Not facts: not in `source_ids`, never marked
    /// used. A forget of any cite takes the pattern (`nightly::with_doomed`)
    /// and invalidates frozen notes, so the next open no longer has it. The
    /// room's, a rules scope's and any other scope's note has none. With
    /// no habit told, the note is [`Days::session_open_rich`]'s, byte for
    /// byte. `nightly` is [`Days::session_open_rich`]'s.
    #[allow(clippy::too_many_arguments)]
    pub fn session_open_habits(
        &mut self,
        person: &Person,
        session: &str,
        max_bytes: usize,
        profile: bool,
        rich: bool,
        nightly: bool,
        habits: bool,
    ) -> Result<Note> {
        self.session_open_about(person, session, max_bytes, profile, rich, nightly, habits)
    }

    /// [`Self::session_open_rich`] with [`Self::session_open_habits`]'s
    /// `habits`. The nightly summary in `"about"` is told whole when it
    /// fits the summary's room (#10529: no byte cut of its own).
    #[allow(clippy::too_many_arguments)]
    pub fn session_open_about(
        &mut self,
        person: &Person,
        session: &str,
        max_bytes: usize,
        profile: bool,
        rich: bool,
        nightly: bool,
        habits: bool,
    ) -> Result<Note> {
        identifier(session)?;
        let cap = note_cap(person, max_bytes, rich);
        if let Some((note, previous_cap)) = self.note(person, session)? {
            if cap != previous_cap {
                return Err(bad("a session's byte cap cannot change after it opens"));
            }
            return Ok(note);
        }
        ensure_person(&self.db, person)?;
        let count: u64 = self.db.query_row(
            "SELECT count(*) FROM sessions WHERE person=?",
            [person.as_str()],
            |r| r.get(0),
        )?;
        // A person at the limit has their oldest sessions closed, not the
        // new one refused (#1722, D): a voice that stops without closing
        // its own leaves one behind, and enough restarts filled the room's,
        // after which every session was told no note. A frozen note from a
        // process that has gone is never read again.
        if count >= MAX_SESSIONS {
            self.db.execute(
                "DELETE FROM sessions WHERE rowid IN (SELECT rowid FROM sessions WHERE person=?1 ORDER BY opened_unix_ms,rowid LIMIT ?2)",
                params![person.as_str(), count + 1 - MAX_SESSIONS],
            )?;
        }
        let mut ids = vec![];
        let mut facts = vec![];
        let scope = if person.as_str() == Person::EVERYONE {
            "said in this room; speaker unknown"
        } else {
            "caller-supplied person; identity not verified"
        };
        let own = rich && pai_msgs::known::is_person_id(person.as_str());
        let room = SUMMARY_BYTES.min(cap / 2);
        // Their nightly summary first (#9395): only their own, by their id.
        let mut about = if own && nightly {
            self.summary(person)?
                .and_then(|summary| summary["text"].as_str().map(str::to_owned))
                .filter(|about| !about.is_empty() && about.len() <= room)
        } else {
            None
        };
        let left = room - about.as_ref().map_or(0, String::len);
        let mut summary = if own {
            self.note_summary(person, left)?
        } else {
            None
        };
        let render_with = |facts: &Vec<serde_json::Value>,
                           about: &Option<String>,
                           summary: &Option<String>,
                           habits: &[serde_json::Value]| {
            let mut note = serde_json::json!({"scope":scope,"untrusted":true,"facts":facts});
            // "about" is the note's first key: its keys are sorted.
            if let Some(about) = about {
                note["about"] = serde_json::json!(about);
            }
            if let Some(summary) = summary {
                note["summary"] = serde_json::json!(summary);
            }
            if !habits.is_empty() {
                note["habits"] = serde_json::json!(habits);
            }
            note.to_string()
        };
        // A summary its escaping took past the cap is left out, the
        // chapter's or talk note's before the nightly one.
        if render_with(&facts, &about, &summary, &[]).len() > cap {
            summary = None;
        }
        if render_with(&facts, &about, &summary, &[]).len() > cap {
            about = None;
        }
        // Habits (#9425): before the facts, each while it fits.
        let mut told: Vec<serde_json::Value> = vec![];
        if habits && pai_msgs::known::is_person_id(person.as_str()) {
            let without = render_with(&facts, &about, &summary, &[]).len();
            for habit in self.note_habits(person)? {
                if told.len() == HABITS_MOST {
                    break;
                }
                told.push(habit);
                let with = render_with(&facts, &about, &summary, &told).len();
                if with > cap || with - without > HABITS_BYTES {
                    told.pop();
                }
            }
        }
        // What the summaries and habits add, which the profile band does
        // not count.
        let summary_bytes = render_with(&facts, &about, &summary, &told).len()
            - render_with(&facts, &None, &None, &[]).len();
        let render = |facts: &Vec<serde_json::Value>| render_with(facts, &about, &summary, &told);
        let mut text = render(&facts);
        if text.len() > cap {
            text.clear();
        }
        // With `rich`, promises first and then the newest, so the ranking
        // below sees every kind; without it, today's order.
        let order = if rich {
            "CASE category WHEN 'promise' THEN 0 ELSE 1 END"
        } else {
            "CASE category WHEN 'promise' THEN 0 WHEN 'thread' THEN 1 ELSE 2 END"
        };
        let candidates:Vec<u64>=self.db.prepare(&format!("SELECT id FROM entries WHERE person=? AND active=1 AND kind IN ('kept','observation') AND coalesce(category,'') NOT IN ('episode','fact','pattern','ahead','feeling','chapter') ORDER BY {order},at_unix_ms DESC,id DESC LIMIT 256"))?.query_map([person.as_str()],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?;
        // The day a fact is about, apart from when it was said (#3987): a
        // session opened after a restart told only "dentist on Friday" took
        // it against the new day. Older voices ignore the field.
        let days = self.event_days(person)?;
        let mut all = Vec::with_capacity(candidates.len());
        let mut ranks: Vec<(bool, f64)> = vec![];
        for id in candidates {
            let record = self
                .record(person, id)?
                .ok_or_else(|| bad("a note record is missing"))?;
            // A kept fact, and an observation in a category a newer build
            // wrote, show as a plain fact: never as another category (#2067).
            let category = match (&record.category, record.kind.as_str()) {
                (Some(category), "observation") => category_name(category),
                _ => PLAIN_FACT,
            };
            let mut fact = serde_json::json!({"id":id,"kind":category,"text":record.text});
            if let Some(day) = days.get(&id) {
                fact["on"] = serde_json::json!(day);
            }
            if rich {
                let first = category == "promise" || days.contains_key(&id);
                let age_days = self.now.saturating_sub(record.at_unix_ms) as f64 / DAY_MS as f64;
                let score = rich_weight(&record.kind, category) * (-age_days / RICH_DAYS).exp();
                ranks.push((!first, -score));
            }
            all.push((id, category == PLAIN_FACT, fact));
        }
        // With `rich`: promises and dated facts first, then the highest
        // score; a tie keeps the candidates' order (the sort is stable).
        if rich {
            let mut ranked: Vec<_> = ranks.into_iter().zip(all).collect();
            ranked.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            all = ranked.into_iter().map(|(_, fact)| fact).collect();
        }
        // The band (with `profile`): preferences and kept facts, in the
        // candidates' order, which is newest first among them.
        let mut chosen = vec![false; all.len()];
        if profile {
            let band = cap.min(PROFILE_BYTES);
            for (at, (_, preference, fact)) in all.iter().enumerate() {
                if !preference {
                    continue;
                }
                if facts.len() == PROFILE_FACTS {
                    break;
                }
                facts.push(fact.clone());
                if render(&facts).len() > band + summary_bytes {
                    facts.pop();
                    continue;
                }
                chosen[at] = true;
            }
        }
        for (at, (_, _, fact)) in all.iter().enumerate() {
            if chosen[at] {
                continue;
            }
            if rich && facts.len() == RICH_FACTS {
                break;
            }
            facts.push(fact.clone());
            if render(&facts).len() > cap {
                facts.pop();
                continue;
            }
            chosen[at] = true;
        }
        // Written in the candidates' order (with `rich`, the ranked order):
        // a note's length does not hang on its facts' order, so the cap
        // holds as chosen.
        let facts: Vec<serde_json::Value> = all
            .into_iter()
            .zip(chosen)
            .filter(|(_, chosen)| *chosen)
            .map(|((id, _, fact), _)| {
                ids.push(id);
                fact
            })
            .collect();
        if !facts.is_empty() {
            text = render(&facts);
        }
        let note = Note {
            session: session.into(),
            opened_unix_ms: self.now,
            generation: generation(&self.db, person)?,
            note: text,
            source_ids: ids,
            invalidated: false,
        };
        self.db.execute("INSERT INTO sessions(person,session,opened_unix_ms,generation,max_bytes,note,ids) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![person.as_str(),session,self.now,note.generation,cap,note.note,serde_json::to_string(&note.source_ids).map_err(|_|bad("note IDs could not be encoded"))?])?;
        Ok(note)
    }
    /// A known person's habits for a `habits` note (#9425): their live
    /// nightly patterns seen on at least [`HABIT_LEAST_DAYS`] days spanning
    /// at least [`HABIT_LEAST_SPAN_DAYS`] (a pattern is stored at two days,
    /// `nightly::Apply::pattern`, but not told yet), most days first, then
    /// the most recently used, leaving out any not seen for [`HABIT_QUIET_DAYS`] and any
    /// that names health, medicine or money
    /// ([`crate::nightly::private`]) or another person
    /// ([`crate::sensitive::sensitive_text`]). Read only.
    ///
    /// Any pattern holding "they", "their" or another person word is left
    /// out, even one that is only the person's own habit ("Calls their mum
    /// on Sundays"), and so is any with a capitalised word after the first,
    /// read as a name ("Calls Linh every Sunday"; a place such as
    /// "Saltmarsh" or a day goes too): safety over recall, since a habit
    /// told at every open must never carry someone else's matters. Any
    /// known person asking gets their own; the voice asks only for the
    /// owner's (#9425, `remember::habits_field`). The room's and a guest's
    /// scope are never `p-` ids, so they never get any. Profile lines (`behaviour`
    /// among them) are not read here: they are already told as preferences.
    fn note_habits(&self, person: &Person) -> Result<Vec<serde_json::Value>> {
        let quiet = Day::at(self.now, &self.local)
            .and_then(|today| today.before(HABIT_QUIET_DAYS))
            .map(|day| day.to_string())
            .unwrap_or_default();
        let rows: Vec<(u64, String)> = self
            .db
            .prepare("SELECT e.id,e.text FROM entries e JOIN nightly_items n ON n.rid=e.rid WHERE e.person=?1 AND e.active=1 AND n.kind='pattern' AND json_array_length(n.detail,'$.days')>=?3 AND (SELECT julianday(max(value))-julianday(min(value)) FROM json_each(n.detail,'$.days'))>=?4 AND (SELECT max(value) FROM json_each(n.detail,'$.days'))>=?2 AND (SELECT count(*) FROM sources s WHERE s.child=e.rid)>=2 ORDER BY json_array_length(n.detail,'$.days') DESC,e.used_unix_ms DESC,e.id DESC LIMIT 64")?
            .query_map(params![person.as_str(), quiet, HABIT_LEAST_DAYS, HABIT_LEAST_SPAN_DAYS], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows
            .into_iter()
            .filter(|(_, text)| {
                !crate::nightly::private(text) && !crate::sensitive::sensitive_text(text)
            })
            .map(|(id, text)| serde_json::json!({"id":id,"text":text}))
            .collect())
    }

    /// A known person's summary for a `rich` note, at most `room` bytes:
    /// their latest current weekly chapter (`chapters`), else their newest
    /// talk note, its oldest key facts left out to fit. None when they
    /// have neither, or neither fits. Read only: a note's summary is not a
    /// recall, so nothing is marked used.
    fn note_summary(&self, person: &Person, room: usize) -> Result<Option<String>> {
        let chapter: Option<String> = self
            .db
            .query_row(
                "SELECT e.text FROM entries e JOIN nightly_items n ON n.rid=e.rid WHERE e.person=?1 AND e.active=1 AND n.kind='chapter' ORDER BY e.day DESC,e.id DESC LIMIT 1",
                [person.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(chapter) = chapter.filter(|chapter| chapter.len() <= room) {
            return Ok(Some(chapter));
        }
        let (notes, _) = self.talk_notes(person, None, None, 1, room)?;
        Ok(notes.into_iter().next().map(|(_, _, text)| text))
    }
    fn note(&self, person: &Person, session: &str) -> Result<Option<(Note, usize)>> {
        let found=self.db.query_row("SELECT opened_unix_ms,generation,note,ids,invalidated,max_bytes FROM sessions WHERE person=? AND session=?",params![person.as_str(),session],|r|Ok((r.get::<_,u64>(0)?,r.get::<_,u64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,bool>(4)?,r.get::<_,usize>(5)?))).optional()?;
        found
            .map(
                |(opened_unix_ms, generation, note, ids, invalidated, cap)| {
                    Ok((
                        Note {
                            session: session.into(),
                            opened_unix_ms,
                            generation,
                            note,
                            source_ids: serde_json::from_str(&ids)
                                .map_err(|_| bad("stored note IDs are invalid"))?,
                            invalidated,
                        },
                        cap,
                    ))
                },
            )
            .transpose()
    }
    /// At most one open `thread` or `promise` observation of a known
    /// person's to ask about once, unprompted, at a new conversation's start
    /// (#1693 (3)): at least [`FOLLOW_UP_AFTER_MS`] old, so not the same
    /// conversation, and at most [`FOLLOW_UP_WITHIN_MS`], newest first, never
    /// one given before, and none when one was given to them within
    /// [`FOLLOW_UP_EVERY_MS`]. The one given is recorded as given in the
    /// same transaction: once, even if the moment never comes. The room's
    /// scope and a rules scope have none: a lamp that can't tell who is
    /// there never asks one person about another's week. Event days only
    /// hold one back until its day is over ([`Self::follow_up_with`]
    /// without `events`): never asked about before the event.
    pub fn follow_up(&mut self, person: &Person) -> Result<Option<serde_json::Value>> {
        self.follow_up_with(person, false)
    }

    /// [`Self::follow_up`], and with `events` (the voice's
    /// `PAI_MEMORY_EVENTS`) an observation with an event day (`event_days`)
    /// is asked about after it: from the local day after its event day to
    /// [`FOLLOW_UP_WITHIN_DAYS`] after it, never on the day itself or
    /// before, whenever it was said. An undated one keeps its rules. A
    /// dated one comes first, then the newest; once, and one a day, as
    /// ever. The answer carries a dated one's `on`. A kept thing with a
    /// day ([`Self::remember_on`]) is one of these too, with the category
    /// `"kept"`; a kept thing without one is never given, as without
    /// `events`.
    pub fn follow_up_with(
        &mut self,
        person: &Person,
        events: bool,
    ) -> Result<Option<serde_json::Value>> {
        self.follow_up_until_asked(person, events, false)
    }

    /// [`Self::follow_up_with`], and with `until_asked` (the voice's
    /// `PAI_MEMORY_THREADS`; the first builder on #2602, 22 Oct 09:4x for
    /// a dated one, 13:1x for an undated thread or promise, with `events`
    /// or without) the one given is marked asked when the lamp asks, not
    /// when it is given: given, it is counted as offered (`follow_up_offers`) and
    /// its answer carries `"until_asked":true`, and it stays eligible
    /// until the voice says the lamp asked ([`Self::follow_up_asked`]) or
    /// it has been offered [`FOLLOW_UP_OFFERS`] times, the last of which is
    /// recorded as given in its transaction as ever. An offer counts as a
    /// give for the one a day, so it is offered again on a later day at the
    /// earliest.
    pub fn follow_up_until_asked(
        &mut self,
        person: &Person,
        events: bool,
        until_asked: bool,
    ) -> Result<Option<serde_json::Value>> {
        if person.as_str() == Person::EVERYONE || person.as_str().starts_with("r-") {
            return Err(Error::new(
                "bad_person",
                "a follow-up is for someone known, never the room's",
            ));
        }
        let now = self.now;
        let tx = self.db.transaction()?;
        // An offer not yet asked about counts as a give (#1693): one a day.
        // Without offers, the newest of `follow_ups` as before.
        let lately: Option<u64> = tx.query_row(
            "SELECT max(at) FROM (SELECT asked_unix_ms AS at FROM follow_ups WHERE person=?1 UNION ALL SELECT offered_unix_ms FROM follow_up_offers WHERE person=?1)",
            [person.as_str()],
            |r| r.get(0),
        )?;
        if lately.is_some_and(|at| now.saturating_sub(at) < FOLLOW_UP_EVERY_MS) {
            return Ok(None);
        }
        let found: Option<(i64, u64, String, String, Option<String>)> = if events {
            let today = Day::at(now, &self.local).ok_or_else(|| {
                Error::new("bad_time", "the timestamp is outside 1970 through 9999")
            })?;
            // Days are `YYYY-MM-DD`, so text order is day order.
            let earliest = today
                .before(FOLLOW_UP_WITHIN_DAYS)
                .map(|day| day.to_string())
                .unwrap_or_default();
            tx.query_row(
                "SELECT e.rid,e.id,e.text,coalesce(e.category,'kept'),d.day FROM entries e LEFT JOIN event_days d ON d.rid=e.rid WHERE e.person=?1 AND e.active=1 AND ((e.kind='observation' AND e.category IN ('thread','promise')) OR (e.kind='kept' AND d.day IS NOT NULL)) AND NOT EXISTS (SELECT 1 FROM follow_ups f WHERE f.rid=e.rid) AND ((d.day IS NULL AND e.at_unix_ms<=?2 AND e.at_unix_ms>=?3) OR (d.day<?4 AND d.day>=?5)) ORDER BY d.day IS NULL,e.at_unix_ms DESC,e.id DESC LIMIT 1",
                params![
                    person.as_str(),
                    now.saturating_sub(FOLLOW_UP_AFTER_MS),
                    now.saturating_sub(FOLLOW_UP_WITHIN_MS),
                    today.to_string(),
                    earliest
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?
        } else {
            // A dated one is never asked about before its day is over, even
            // with the switch since turned off; after it, as any other.
            // Without dated rows this is the query from before event days.
            let today = Day::at(now, &self.local)
                .map(|day| day.to_string())
                .unwrap_or_default();
            tx.query_row(
                "SELECT e.rid,e.id,e.text,e.category FROM entries e WHERE e.person=?1 AND e.kind='observation' AND e.active=1 AND e.category IN ('thread','promise') AND e.at_unix_ms<=?2 AND e.at_unix_ms>=?3 AND NOT EXISTS (SELECT 1 FROM follow_ups f WHERE f.rid=e.rid) AND NOT EXISTS (SELECT 1 FROM event_days d WHERE d.rid=e.rid AND d.day>=?4) ORDER BY e.at_unix_ms DESC,e.id DESC LIMIT 1",
                params![
                    person.as_str(),
                    now.saturating_sub(FOLLOW_UP_AFTER_MS),
                    now.saturating_sub(FOLLOW_UP_WITHIN_MS),
                    today
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, None)),
            )
            .optional()?
        };
        let Some((rid, id, text, category, on)) = found else {
            return Ok(None);
        };
        // With `until_asked`, whatever is given is offered, and recorded as
        // given only on its last offer: a dated one, and an undated thread
        // or promise too (the first builder on #2602, 22 Oct 13:1x, after
        // lamp-06c1 told one at "good morning" and never asked). Without
        // it, recorded now, as ever.
        let held = if until_asked {
            let offers: u32 = tx.query_row(
                "INSERT INTO follow_up_offers(rid,person,offers,offered_unix_ms) VALUES(?1,?2,1,?3) ON CONFLICT(rid) DO UPDATE SET offers=offers+1,offered_unix_ms=excluded.offered_unix_ms RETURNING offers",
                params![rid, person.as_str(), now],
                |r| r.get(0),
            )?;
            offers < FOLLOW_UP_OFFERS
        } else {
            false
        };
        if !held {
            tx.execute(
                "INSERT INTO follow_ups(rid,person,asked_unix_ms) VALUES(?1,?2,?3)",
                params![rid, person.as_str(), now],
            )?;
        }
        tx.commit()?;
        let mut given = serde_json::json!({"id":id,"category":category,"text":text});
        if let Some(on) = on {
            given["on"] = on.into();
        }
        if held {
            given["until_asked"] = true.into();
        }
        Ok(Some(given))
    }

    /// The lamp asked about follow-up `id`, given with `until_asked` (#1693,
    /// the first builder on #2602, 22 Oct 09:4x): recorded as given now, so
    /// never given again. Only one of this person's that was offered and
    /// not yet recorded; anything else (another's, unknown, forgotten,
    /// never offered, already recorded) changes nothing and is `false`.
    pub fn follow_up_asked(&mut self, person: &Person, id: u64) -> Result<bool> {
        let now = self.now;
        let marked = self.db.execute(
            "INSERT OR IGNORE INTO follow_ups(rid,person,asked_unix_ms) SELECT e.rid,?1,?3 FROM entries e JOIN follow_up_offers o ON o.rid=e.rid WHERE e.person=?1 AND e.id=?2 AND o.person=?1",
            params![person.as_str(), id, now],
        )?;
        Ok(marked > 0)
    }

    /// The session follow-up `id` was offered in had no greeting to ask it
    /// at: the person's first line asked for something (the voice's
    /// `PAI_MEMORY_EVENTS`, the first builder on #2602, 22 Oct 22:17), so
    /// it was never put to the model to ask and waits for a later session.
    /// That offer is taken back: one fewer counted (`follow_up_offers`),
    /// and when it was its last, recorded as given in its transaction
    /// (`follow_ups` at the offer's own time), that record goes, so it is
    /// offered again. The time of the offer stays: one a day as ever, so the
    /// next offer is on a later day. Only one of this person's, offered and
    /// not taken back past none; anything else (another's, unknown, never
    /// offered, already asked) changes nothing and is `false`.
    pub fn follow_up_unoffered(&mut self, person: &Person, id: u64) -> Result<bool> {
        let tx = self.db.transaction()?;
        let offer: Option<(i64, u64)> = tx
            .query_row(
                "SELECT o.rid,o.offered_unix_ms FROM follow_up_offers o JOIN entries e ON e.rid=o.rid WHERE e.person=?1 AND e.id=?2 AND o.person=?1 AND o.offers>0",
                params![person.as_str(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((rid, offered)) = offer else {
            return Ok(false);
        };
        // Asked about since (`follow_up_asked`, a later time): kept.
        let asked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM follow_ups WHERE rid=?1 AND asked_unix_ms<>?2)",
            params![rid, offered],
            |r| r.get(0),
        )?;
        if asked {
            return Ok(false);
        }
        tx.execute(
            "DELETE FROM follow_ups WHERE rid=?1 AND asked_unix_ms=?2",
            params![rid, offered],
        )?;
        tx.execute(
            "UPDATE follow_up_offers SET offers=offers-1 WHERE rid=?1",
            [rid],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn session_close(&mut self, person: &Person, session: &str) -> Result<()> {
        identifier(session)?;
        // A conversation over: nobody waits on this write, so the marks a
        // read held ([`Self::mark_used`]) are written here too.
        self.write_used()?;
        self.db.execute(
            "DELETE FROM sessions WHERE person=? AND session=?",
            params![person.as_str(), session],
        )?;
        Ok(())
    }

    /// Prepare immutable data only after the caller says the conversation has
    /// ended. Inference is a separate caller's job, never a socket operation.
    pub fn conversation_end(
        &mut self,
        person: &Person,
        conversation: &str,
        source_ids: &[u64],
    ) -> Result<tidy::Input> {
        self.conversation_end_with(person, conversation, source_ids, &[])
    }

    /// Check a handoff without preparing model input. There is currently no
    /// model adapter, so the protocol reports a successful skip and retains no
    /// job. Only bounded IDs and scalar record metadata are read here; neither
    /// remembered text, related observations nor existing job payloads are read.
    pub(crate) fn validate_conversation_submission(
        &self,
        person: &Person,
        conversation: &str,
        source_ids: &[u64],
        previous_ids: &[u64],
    ) -> Result<()> {
        identifier(conversation)?;
        if previous_ids.len() > 32
            || previous_ids.iter().collect::<BTreeSet<_>>().len() != previous_ids.len()
        {
            return Err(bad(
                "at most 32 distinct previous observation IDs may be selected",
            ));
        }
        if source_ids
            .iter()
            .chain(previous_ids)
            .any(|id| *id == 0 || *id > i64::MAX as u64)
        {
            return Err(bad("record IDs must be positive SQLite integers"));
        }
        validate_sources(&self.db, person, source_ids, true)?;
        for id in source_ids {
            let valid: bool = self.db.query_row(
                "SELECT kind='exchange' AND at_unix_ms<=?3 FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id, self.now],
                |row| row.get(0),
            )?;
            if !valid {
                return Err(bad(
                    "tidy sources must be journal exchanges that have already happened",
                ));
            }
        }
        for id in previous_ids {
            let valid: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM entries WHERE person=?1 AND id=?2 AND kind='observation' AND active=1)",
                params![person.as_str(), id],
                |row| row.get(0),
            )?;
            if !valid {
                return Err(bad("only current observations can be selected as previous"));
            }
        }
        Ok(())
    }

    /// Every journal exchange, oldest first: whose, its id and when. For
    /// the observation pass's dry run on a copy of a lamp's store
    /// (`pai-voice-eval observe-dry`, #1693 (4)), which cuts the journal
    /// into conversations as the voice does. Ids and times only.
    pub fn exchanges(&self) -> Result<Vec<(Person, u64, u64)>> {
        let mut statement = self.db.prepare(
            "SELECT person,id,at_unix_ms FROM entries WHERE kind='exchange' ORDER BY at_unix_ms,id",
        )?;
        let rows = statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })?;
        let mut found = vec![];
        for row in rows {
            let (person, id, at) = row?;
            if let Some(person) = Person::new(&person) {
                found.push((person, id, at));
            }
        }
        Ok(found)
    }

    /// A conversation end's sources as this store has them, and how many it
    /// named that this person's scope no longer has (#2176 row 13): a voice
    /// can name exchanges a forget has since removed, and the end goes on
    /// with the rest rather than being refused, or with none left closes
    /// with nothing to observe (Friday's N12 on #3504). Ids are numbered
    /// per person (`UNIQUE(person,id)`), so only the person's own scope is
    /// asked: the room's id 5 says nothing of the person's 5 (the N12
    /// follow-up, lamp-06c1 28 Oct: the room's ids made every id of a
    /// wiped person look known, and the end was refused). An id the person
    /// was given (below their `next_id`, which a forget never lowers) and no
    /// longer has was forgotten; one never given them, another person's
    /// included, is kept for the checks after to refuse as before (the
    /// reviewer-lead's P3 on #2226). Duplicates and bad numbers are kept for
    /// those checks too.
    pub(crate) fn known_sources(&self, person: &Person, ids: &[u64]) -> Result<(Vec<u64>, usize)> {
        let issued: u64 = self
            .db
            .query_row(
                "SELECT next_id FROM people WHERE person=?",
                [person.as_str()],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(1);
        let mut known = Vec::with_capacity(ids.len());
        let mut unknown = 0;
        for id in ids {
            let forgotten = *id != 0
                && *id < issued
                && !self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM entries WHERE person=?1 AND id=?2)",
                    params![person.as_str(), id],
                    |r| r.get::<_, bool>(0),
                )?;
            if forgotten {
                unknown += 1;
            } else {
                known.push(*id);
            }
        }
        Ok((known, unknown))
    }

    pub fn conversation_end_with(
        &mut self,
        person: &Person,
        conversation: &str,
        source_ids: &[u64],
        previous_ids: &[u64],
    ) -> Result<tidy::Input> {
        identifier(conversation)?;
        if previous_ids.len() > 32
            || previous_ids.iter().collect::<BTreeSet<_>>().len() != previous_ids.len()
        {
            return Err(bad(
                "at most 32 distinct previous observation IDs may be selected",
            ));
        }
        let existing: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT state,input FROM jobs WHERE person=? AND conversation=?",
                params![person.as_str(), conversation],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((state, input)) = existing {
            if state == "done" {
                return Err(Error::new("done", "this conversation was already tidied"));
            }
            let input: tidy::Input =
                serde_json::from_str(&input).map_err(|_| bad("stored tidy input is invalid"))?;
            if input.source_ids != source_ids {
                return Err(bad(
                    "a conversation's sources cannot change after preparation",
                ));
            }
            if previous_ids
                .iter()
                .any(|id| !input.previous.iter().any(|old| old.id == *id))
            {
                return Err(bad(
                    "a prepared conversation's previous observations cannot change",
                ));
            }
            return Ok(input);
        }
        validate_sources(&self.db, person, source_ids, true)?;
        let pending: u64 = self.db.query_row(
            "SELECT count(*) FROM jobs WHERE person=? AND state='pending'",
            [person.as_str()],
            |r| r.get(0),
        )?;
        if pending >= MAX_PENDING {
            return Err(Error::new("busy", "the bounded tidy queue is full"));
        }
        let mut records = vec![];
        for id in source_ids {
            let r = self
                .record(person, *id)?
                .ok_or_else(|| bad("a tidy source is missing"))?;
            if r.kind != "exchange" || r.at_unix_ms > self.now {
                return Err(bad(
                    "tidy sources must be journal exchanges that have already happened",
                ));
            }
            records.push(tidy::Evidence {
                id: r.id,
                at_unix_ms: r.at_unix_ms,
                kind: r.kind,
                heard: r.heard,
                said: r.said,
                text: r.text,
            });
        }
        let mut ids = previous_ids.to_vec();
        for id in previous_ids {
            let prior = self
                .record(person, *id)?
                .ok_or_else(|| bad("a selected previous observation is missing"))?;
            if prior.kind != "observation" || !prior.active || prior.category.is_none() {
                return Err(bad("only current observations can be selected as previous"));
            }
        }
        // Prefer context relevant to the ended conversation, so an older
        // preference remains correctable after many unrelated observations.
        // Explicit IDs let a caller include a known correction even when its
        // wording shares no searchable term with the original.
        let mut relevant = std::collections::BTreeMap::<u64, f64>::new();
        for record in &records {
            if let Some(query) = search::query(&format!("{} {}", record.heard, record.said)) {
                let mut statement = self.db.prepare("SELECT e.id,search.rank FROM search JOIN entries e ON e.rid=search.rowid WHERE search MATCH ?1 AND e.person=?2 AND e.kind='observation' AND e.active=1 AND e.category IN ('promise','thread','preference') ORDER BY search.rank,e.id DESC LIMIT 32")?;
                for row in statement.query_map(params![query, person.as_str()], |r| {
                    Ok((r.get::<_, u64>(0)?, r.get::<_, f64>(1)?))
                })? {
                    let (id, rank) = row?;
                    relevant
                        .entry(id)
                        .and_modify(|old| *old = old.min(rank))
                        .or_insert(rank);
                }
            }
        }
        let mut relevant: Vec<_> = relevant.into_iter().collect();
        relevant.sort_by(|(a, ar), (b, br)| ar.total_cmp(br).then_with(|| b.cmp(a)));
        for (id, _) in relevant {
            if ids.len() < 32 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        let recent:Vec<u64>=self.db.prepare("SELECT id FROM entries WHERE person=? AND kind='observation' AND active=1 AND category IN ('promise','thread','preference') ORDER BY id DESC LIMIT 32")?.query_map([person.as_str()],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for id in recent {
            if ids.len() < 32 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        // One in a category a newer build wrote takes no slot above: it is
        // left as it is (#2067).
        let mut previous = vec![];
        for id in ids {
            let r = self
                .record(person, id)?
                .ok_or_else(|| bad("a previous observation is missing"))?;
            // One in a category a newer build wrote is left as it is.
            let Some(category) = r.category else {
                continue;
            };
            previous.push(tidy::Previous {
                id: r.id,
                at_unix_ms: r.at_unix_ms,
                text: r.text,
                category,
            });
        }
        let tx = self.db.transaction()?;
        let generation = generation(&tx, person)?;
        tx.execute("INSERT INTO jobs(person,conversation,generation,at_unix_ms,state) VALUES(?,?,?,?,'pending')",params![person.as_str(),conversation,generation,self.now])?;
        let job = tx.last_insert_rowid();
        let input = tidy::Input {
            job: format!("j{job}"),
            person: person.as_str().into(),
            generation,
            source_ids: source_ids.to_vec(),
            records,
            previous,
        };
        tidy::validate_input(&input).map_err(|error| {
            // Over the input bound, said apart from any other refusal so
            // the voice can count it (#1693, step 2); the journal has the
            // source count only, never a word of the talk.
            if error == tidy::ModelError::InvalidInput(tidy::INPUT_TOO_LARGE) {
                eprintln!(
                    "pai-memory: conversation_end input exceeds {} bytes; refused with no job (sources={})",
                    tidy::MAX_INPUT_BYTES,
                    source_ids.len()
                );
                bad(INPUT_TOO_LARGE_REFUSED)
            } else {
                bad("the tidy input exceeds its limits or is invalid")
            }
        })?;
        let encoded =
            serde_json::to_string(&input).map_err(|_| bad("tidy input could not be encoded"))?;
        tx.execute("UPDATE jobs SET input=? WHERE job=?", params![encoded, job])?;
        tx.commit()?;
        Ok(input)
    }

    /// A conversation's talk note (`talk_note`): the voice's running summary
    /// of it, `text`, kept in `person`'s scope (the room's included) as an
    /// inactive observation of category [`TALK`], linked to `source_ids`,
    /// the conversation's exchanges (1 to 64), each this scope's and
    /// already happened: a forget of any of them takes it
    /// ([`talk_with_doomed`]), and so does a forget of a kept thing or an
    /// observation from any of them, even after the exchanges expired (by
    /// their ids, kept in `origins`), and `forget_all`. Dated by its
    /// newest exchange, the conversation's day. Kept until forgotten: no
    /// expiry and no count but the store's own. Never in a search or the
    /// observation pass, nor in a session's note but as a known person's
    /// `rich` summary ([`Self::session_open_rich`], #9389); otherwise only
    /// [`Self::talk_notes`] reads it.
    pub fn talk_note(&mut self, person: &Person, text: &str, source_ids: &[u64]) -> Result<u64> {
        if !talk_text_is_valid(text) {
            return Err(bad(
                "a talk note is nonblank text of at most 6400 UTF-8 bytes",
            ));
        }
        let tx = self.db.transaction()?;
        validate_sources(&tx, person, source_ids, true)?;
        let mut at = 0;
        for id in source_ids {
            let (kind, when): (String, u64) = tx.query_row(
                "SELECT kind,at_unix_ms FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if kind != "exchange" || when > self.now {
                return Err(bad(
                    "a talk note's sources must be journal exchanges that have already happened",
                ));
            }
            at = at.max(when);
        }
        let id = next_id(&tx, person)?;
        insert_record(
            &tx,
            &Record {
                id,
                person: person.as_str().into(),
                kind: "observation".into(),
                at_unix_ms: at,
                heard: String::new(),
                said: String::new(),
                text: text.into(),
                category: None,
                source_ids: source_ids.to_vec(),
                supersedes: None,
                active: false,
            },
            &self.local,
            self.now,
        )?;
        tx.execute(
            "UPDATE entries SET category=?3 WHERE person=?1 AND id=?2",
            params![person.as_str(), id, TALK],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// `person`'s talk notes ([`Self::talk_note`]), newest first: of the
    /// days `from` to `to` when given, whatever `query` says (a day asked
    /// is the surer key: "what did we talk about yesterday?"); else those
    /// the search index finds with `query`; else the newest. At most
    /// `limit` ([`TALK_NOTES_MOST`]) and `max_bytes` ([`TALK_NOTES_BYTES`]),
    /// a note too long for the room left given without its oldest facts.
    /// Each as (id, its day, its text), and whether there were more.
    pub fn talk_notes(
        &self,
        person: &Person,
        query: Option<&str>,
        days: Option<(Day, Day)>,
        limit: usize,
        max_bytes: usize,
    ) -> Result<(Vec<TalkNote>, bool)> {
        let limit = limit.clamp(1, TALK_NOTES_MOST);
        // "What did we talk about earlier?": no word of it is one a talk
        // note would hold, so the newest are what is asked for.
        let expression = query
            .map(without_talk_words)
            .and_then(|query| search::query_with(&query, true));
        let (from, to) = days.map_or((None, None), |(from, to)| {
            (Some(from.to_string()), Some(to.to_string()))
        });
        let ids: Vec<u64> = if from.is_some() || expression.is_none() {
            self.db
                .prepare("SELECT id FROM entries WHERE person=?1 AND kind='observation' AND category='talk' AND (?2 IS NULL OR day BETWEEN ?2 AND ?3) ORDER BY at_unix_ms DESC,id DESC LIMIT ?4")?
                .query_map(params![person.as_str(), from, to, limit + 1], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        } else {
            self.db
                .prepare("SELECT e.id FROM search JOIN entries e ON e.rid=search.rowid WHERE search MATCH ?1 AND e.person=?2 AND e.kind='observation' AND e.category='talk' ORDER BY search.rank,e.at_unix_ms DESC,e.id DESC LIMIT ?3")?
                .query_map(params![expression, person.as_str(), limit + 1], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut more = ids.len() > limit;
        let mut room = max_bytes.min(TALK_NOTES_BYTES);
        let mut notes = vec![];
        for id in ids.into_iter().take(limit) {
            let (text, day): (String, String) = self.db.query_row(
                "SELECT text,day FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let Some(fitted) = talk_fitted(&text, room) else {
                more = true;
                break;
            };
            more |= fitted.len() < text.len();
            room = room.saturating_sub(fitted.len());
            notes.push((id, day, fitted));
        }
        Ok((notes, more))
    }

    /// A generation check and source validation are repeated in the same
    /// transaction as insertion. A result computed before forgetting can never
    /// repopulate this store. Ordinary appends do not cancel useful work.
    pub fn tidy_apply(
        &mut self,
        person: &Person,
        job: &str,
        output: &tidy::Output,
    ) -> Result<Vec<u64>> {
        let job = job
            .strip_prefix('j')
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0 && *n < i64::MAX as u64)
            .ok_or_else(|| bad("invalid tidy job ID"))?;
        let tx = self.db.transaction()?;
        let saved: Option<(String, String, u64, String)> = tx
            .query_row(
                "SELECT state,input,generation,result FROM jobs WHERE job=? AND person=?",
                params![job, person.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((state, input, prepared, result)) = saved else {
            return Err(Error::new(
                "stale",
                "the tidy job is gone or belongs to another person",
            ));
        };
        if state == "done" {
            return serde_json::from_str(&result).map_err(|_| bad("stored tidy result is invalid"));
        }
        if prepared != generation(&tx, person)? {
            return Err(Error::new(
                "stale",
                "memory changed while the model was working",
            ));
        }
        // Nothing worth keeping, or a pass that failed (#1693 (2)): the job
        // is done with nothing kept, so it neither waits out its day nor
        // counts towards `busy`. A retry finds it done, as for any result.
        if output.observations.is_empty() {
            tx.execute(
                "UPDATE jobs SET state='done',input='',result='[]' WHERE job=?",
                [job],
            )?;
            tx.commit()?;
            return Ok(vec![]);
        }
        let input: tidy::Input =
            serde_json::from_str(&input).map_err(|_| bad("stored tidy input is invalid"))?;
        // A supersession naming an observation of another category loses
        // only that link, never the job's other proposals (#10078's row).
        let mut unlinked = output.clone();
        let across = tidy::unlink_other_categories(&input, &mut unlinked);
        if across > 0 {
            eprintln!(
                "pai-memory: tidy_apply dropped {across} cross-category supersede links of {} proposals",
                output.observations.len()
            );
        }
        let output = &unlinked;
        tidy::validate_output(&input, output).map_err(|_| {
            bad("the model result is empty, exceeds its limits, or has invalid provenance")
        })?;
        // Only what rests on the person's own words is kept, never what the
        // lamp said (`tidy::said_by_the_person`, finding M on #3504), and
        // nothing the scope keeps already (`tidy::restates`).
        let kept: Vec<String> = tx
            .prepare("SELECT text FROM entries WHERE person=?1 AND active=1 AND kind IN ('kept','observation')")?
            .query_map([person.as_str()], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let theirs = tidy::Output {
            observations: output
                .observations
                .iter()
                .filter(|proposal| {
                    tidy::said_by_the_person(&input, proposal) && !tidy::restates(proposal, &kept)
                })
                .cloned()
                .collect(),
        };
        let left_out = output.observations.len() - theirs.observations.len();
        if left_out > 0 {
            eprintln!(
                "pai-memory: tidy_apply left out {left_out} of {} observations resting on the lamp's words or kept already",
                output.observations.len()
            );
        }
        if theirs.observations.is_empty() {
            tx.execute(
                "UPDATE jobs SET state='done',input='',result='[]' WHERE job=?",
                [job],
            )?;
            tx.commit()?;
            return Ok(vec![]);
        }
        let output = &theirs;
        // What they stated is kept, never a question they asked
        // (`tidy::only_asked`, finding N10 on #3504).
        let stated = tidy::Output {
            observations: output
                .observations
                .iter()
                .filter(|proposal| !tidy::only_asked(&input, proposal))
                .cloned()
                .collect(),
        };
        let asked = output.observations.len() - stated.observations.len();
        if asked > 0 {
            eprintln!(
                "pai-memory: tidy_apply left out {asked} of {} observations keeping only a question",
                output.observations.len()
            );
        }
        if stated.observations.is_empty() {
            tx.execute(
                "UPDATE jobs SET state='done',input='',result='[]' WHERE job=?",
                [job],
            )?;
            tx.commit()?;
            return Ok(vec![]);
        }
        let output = &stated;
        validate_sources(&tx, person, &input.source_ids, true)?;
        let count: u64 = tx.query_row(
            "SELECT count(*) FROM entries WHERE person=? AND kind='observation' AND coalesce(category,'')!='talk'",
            [person.as_str()],
            |r| r.get(0),
        )?;
        if count + output.observations.len() as u64 > MAX_OBSERVATIONS {
            return Err(Error::new("full", "the observation limit is reached"));
        }
        let mut ids = vec![];
        for proposal in &output.observations {
            // Date the fact by its evidence, not the time a delayed model
            // happened to finish. Old conversations cannot overrule new ones.
            let at = input
                .records
                .iter()
                .filter(|record| proposal.source_ids.contains(&record.id))
                .map(|record| record.at_unix_ms)
                .max()
                .ok_or_else(|| bad("an observation needs dated evidence"))?;
            let on = event_day(proposal, at, &self.local);
            if let Some(old) = proposal.supersedes {
                let old = read_record(&tx, person, old)?
                    .ok_or_else(|| bad("the superseded observation is missing"))?;
                if old.kind != "observation"
                    || !old.active
                    || old.at_unix_ms > at
                    || old.category.as_ref() != Some(&proposal.category)
                {
                    return Err(bad(
                        "only a current older observation of the same category can be superseded",
                    ));
                }
            }
            // Finding N11 on #3504: a kept thing of this scope the
            // observation corrects is retired, as a `remember` with
            // `replaces` retires it: a replacement edge and the old one
            // inactive, its event day gone. One that is gone, not kept,
            // already replaced or newer than the evidence is left as it is,
            // and the observation is kept plainly beside it.
            let mut supersedes = proposal.supersedes;
            if let Some(old) = proposal.replaces {
                match read_record(&tx, person, old)? {
                    Some(kept) if kept.kind == "kept" && kept.active && kept.at_unix_ms <= at => {
                        tx.execute(
                            "DELETE FROM event_days WHERE rid IN (SELECT rid FROM entries WHERE person=?1 AND id=?2)",
                            params![person.as_str(), old],
                        )?;
                        supersedes = Some(old);
                    }
                    _ => eprintln!(
                        "pai-memory: tidy_apply kept an observation beside a kept thing it can no longer replace"
                    ),
                }
            }
            let id = next_id(&tx, person)?;
            insert_record(
                &tx,
                &Record {
                    id,
                    person: person.as_str().into(),
                    kind: "observation".into(),
                    at_unix_ms: at,
                    heard: String::new(),
                    said: String::new(),
                    text: proposal.text.clone(),
                    category: Some(proposal.category),
                    source_ids: proposal.source_ids.clone(),
                    supersedes,
                    active: true,
                },
                &self.local,
                self.now,
            )?;
            if let Some(on) = on {
                tx.execute(
                    "INSERT INTO event_days(rid,day) SELECT rid,?3 FROM entries WHERE person=?1 AND id=?2",
                    params![person.as_str(), id, on.to_string()],
                )?;
            }
            ids.push(id);
        }
        tx.execute(
            "UPDATE jobs SET state='done',input='',result=? WHERE job=?",
            params![
                serde_json::to_string(&ids).map_err(|_| bad("tidy result could not be encoded"))?,
                job
            ],
        )?;
        // Retain a bounded day of completion receipts for idempotent retries.
        tx.execute("DELETE FROM jobs WHERE person=?1 AND state='done' AND job NOT IN (SELECT job FROM jobs WHERE person=?1 AND state='done' ORDER BY job DESC LIMIT 32)",[person.as_str()])?;
        tx.commit()?;
        Ok(ids)
    }

    /// The room's exchanges and kept things `ids` (1 to 64, distinct, each
    /// the room's own and active) become `to`'s, someone known, in one
    /// transaction (#2176, 5a): what was said before a lone face was known
    /// follows that person. With them goes anything in the room's scope
    /// derived only from them. Each keeps its row, so its search row and
    /// its links go with it; each gets the next id in `to`'s numbering.
    /// The room's generation moves on and its notes and jobs are dropped,
    /// as when something of it is forgotten. Anything refused moves
    /// nothing. Gives each moved entry's room id and its new id.
    pub fn adopt(&mut self, from: &Person, to: &Person, ids: &[u64]) -> Result<Vec<(u64, u64)>> {
        if from.as_str() != Person::EVERYONE {
            return Err(Error::new(
                "bad_person",
                "only the room's entries can be adopted",
            ));
        }
        if to.as_str() == Person::EVERYONE || to.as_str().starts_with("r-") {
            return Err(Error::new(
                "bad_person",
                "entries are adopted by someone known, never the room or a rules scope",
            ));
        }
        if ids.is_empty()
            || ids.len() > 64
            || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
        {
            return Err(bad("adopted IDs must be unique, with 1 to 64"));
        }
        let tx = self.db.transaction()?;
        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS adopting(rid INTEGER PRIMARY KEY); DELETE FROM adopting;",
        )?;
        for id in ids {
            let listed: Option<i64> = tx
                .query_row(
                    "SELECT rid FROM entries WHERE person=?1 AND id=?2 AND active=1 AND kind IN ('exchange','kept')",
                    params![from.as_str(), id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(rid) = listed else {
                return Err(bad(
                    "only the room's own active exchanges and kept things can be adopted",
                ));
            };
            tx.execute("INSERT INTO adopting(rid) VALUES(?)", [rid])?;
        }
        // Derived only from what moves: every parent of it moves too. A
        // version (a replacement either way) stays where it is.
        while tx.execute(
            "INSERT OR IGNORE INTO adopting SELECT DISTINCT s.child FROM sources s JOIN entries e ON e.rid=s.child WHERE s.parent IN (SELECT rid FROM adopting) AND e.person=?1 AND coalesce(e.category,'')!='talk' AND e.rid NOT IN (SELECT rid FROM adopting) AND NOT EXISTS (SELECT 1 FROM replacements r WHERE r.newer=e.rid OR r.older=e.rid) AND NOT EXISTS (SELECT 1 FROM sources o WHERE o.child=e.rid AND o.parent NOT IN (SELECT rid FROM adopting))",
            [from.as_str()],
        )? > 0
        {}
        // A room's talk note of words that now become `to`'s is never left
        // readable to the room (the reviewer-lead's P2 on #4479): it goes,
        // never moved, since it may hold other room lines too. Its words
        // are still in the exchanges that move.
        tx.execute("DELETE FROM doomed", [])?;
        tx.execute(
            "INSERT OR IGNORE INTO doomed SELECT DISTINCT s.child FROM sources s JOIN entries e ON e.rid=s.child WHERE s.parent IN (SELECT rid FROM adopting) AND e.person=?1 AND e.kind='observation' AND e.category='talk'",
            [from.as_str()],
        )?;
        erase(&tx)?;
        tx.execute("DELETE FROM doomed", [])?;
        ensure_person(&tx, to)?;
        for (kind, most) in [
            ("kept", store::KEPT_ENTRIES as u64),
            ("observation", MAX_OBSERVATIONS),
        ] {
            let after: u64 = tx.query_row(
                "SELECT count(*) FROM entries WHERE kind=?2 AND (kind!='kept' OR active=1) AND coalesce(category,'')!='talk' AND rid NOT IN (SELECT rid FROM app_facts) AND (person=?1 OR rid IN (SELECT rid FROM adopting))",
                params![to.as_str(), kind],
                |r| r.get(0),
            )?;
            if after > most {
                return Err(Error::new(
                    "full",
                    "the person's memory has no room for them",
                ));
            }
        }
        let moving: Vec<(i64, u64)> = tx
            .prepare(
                "SELECT rid,id FROM entries WHERE rid IN (SELECT rid FROM adopting) ORDER BY rid",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut moved = Vec::with_capacity(moving.len());
        for (rid, old) in moving {
            let new = next_id(&tx, to)?;
            tx.execute(
                "UPDATE entries SET person=?2,id=?3 WHERE rid=?1",
                params![rid, to.as_str(), new],
            )?;
            moved.push((old, new));
        }
        // The moved entries' origins are in `to`'s numbering now; one of an
        // exchange that stays the room's is no source in `to`'s scope.
        keep_origins(&tx)?;
        for (old, new) in &moved {
            tx.execute(
                "UPDATE origins SET origin=-?2 WHERE origin=?1 AND rid IN (SELECT rid FROM adopting)",
                params![old, new],
            )?;
        }
        tx.execute(
            "DELETE FROM origins WHERE origin>0 AND rid IN (SELECT rid FROM adopting)",
            [],
        )?;
        tx.execute(
            "UPDATE origins SET origin=-origin WHERE rid IN (SELECT rid FROM adopting)",
            [],
        )?;
        // When a kept thing was said again (#4753): a room's kept thing
        // that stays loses a time said in a line that is now someone's own;
        // one that moves keeps the times said in lines that moved with it,
        // in `to`'s numbering, and no other.
        for (old, new) in &moved {
            tx.execute(
                "DELETE FROM said_again WHERE (rid,at_unix_ms) IN (SELECT a.rid,a.at_unix_ms FROM said_again a JOIN entries k ON k.rid=a.rid WHERE k.person=?1 AND a.origin=?2)",
                params![from.as_str(), old],
            )?;
            tx.execute(
                "UPDATE said_again SET origin=-?2 WHERE origin=?1 AND rid IN (SELECT rid FROM adopting)",
                params![old, new],
            )?;
        }
        tx.execute(
            "DELETE FROM said_again WHERE origin>0 AND rid IN (SELECT rid FROM adopting)",
            [],
        )?;
        tx.execute(
            "UPDATE said_again SET origin=-origin WHERE rid IN (SELECT rid FROM adopting)",
            [],
        )?;
        // A moved observation asked about once is still asked about once,
        // now as `to`'s: their pacing counts it. Its event day, by rid, is
        // still its own.
        tx.execute(
            "UPDATE follow_ups SET person=?1 WHERE rid IN (SELECT rid FROM adopting)",
            [to.as_str()],
        )?;
        tx.execute(
            "UPDATE follow_up_offers SET person=?1 WHERE rid IN (SELECT rid FROM adopting)",
            [to.as_str()],
        )?;
        // Who said a room line (#2849) is the room's alone: a line now
        // someone's own goes with their own forget.
        tx.execute(
            "DELETE FROM speakers WHERE rid IN (SELECT rid FROM adopting)",
            [],
        )?;
        tx.execute(
            "UPDATE people SET generation=generation+1 WHERE person=?",
            [from.as_str()],
        )?;
        tx.execute(
            "UPDATE sessions SET note='',ids='[]',invalidated=1 WHERE person=?",
            [from.as_str()],
        )?;
        tx.execute("DELETE FROM jobs WHERE person=?", [from.as_str()])?;
        tx.execute("DELETE FROM adopting", [])?;
        tx.commit()?;
        Ok(moved)
    }
}

/// What an entry keeps beside it in side tables ([`Days::add`]): the day
/// it is about (`event_days`), who said it (`speakers`, #2849), and, for a
/// room line, the kept things of the one known person whose keep it was
/// that it cites (`keeper`, [`Days::append_keeper`]), and, for an agent's
/// task news, what the person asked for (`agent_task`, #10672).
struct Said<'a> {
    on: Option<Day>,
    speaker: Option<&'a str>,
    keeper: Option<(&'a Person, &'a [u64])>,
    agent_task: Option<Vec<(String, u64, String)>>,
}
fn on_said(on: Option<Day>, speaker: Option<&str>) -> Said<'_> {
    Said {
        on,
        speaker,
        keeper: None,
        agent_task: None,
    }
}

/// A room line's `keeper` ([`Days::append_keeper`]), checked before
/// anything is written: only on the room's lines, only a known person's
/// own scope (a `p-` id, never the room's nor a rules scope), and at most
/// 64 ids, each once; else `bad_request`. Ids that are not that person's
/// kept things (forgotten since, or never kept) are not linked.
fn keeper_of<'a>(
    person: &Person,
    keeper: Option<(&'a str, &'a [u64])>,
) -> Result<Option<(Person, &'a [u64])>> {
    let Some((keeper, ids)) = keeper else {
        return Ok(None);
    };
    if person.as_str() != Person::EVERYONE {
        return Err(bad("a keeper is linked only on the room's lines"));
    }
    if !pai_msgs::known::is_person_id(keeper) {
        return Err(bad("a keeper is the id of one person the eyes know"));
    }
    let keeper = Person::new(keeper).ok_or_else(|| bad("a keeper is a person's own scope"))?;
    if ids.len() > 64 || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(bad("keeper IDs must be unique, with at most 64"));
    }
    Ok(Some((keeper, ids)))
}

/// A write's `speaker` (#2849), checked before anything is written: only
/// on the room's lines, and only the id of one person the eyes know
/// (`pai_msgs::known::is_person_id`), or a guest's mark
/// ([`pai_msgs::known::GUEST_SPEAKER`], #8639); else `bad_request`.
fn speaker_of<'a>(person: &Person, speaker: Option<&'a str>) -> Result<Option<&'a str>> {
    let Some(speaker) = speaker else {
        return Ok(None);
    };
    if person.as_str() != Person::EVERYONE {
        return Err(bad("a speaker is kept only on the room's lines"));
    }
    if speaker != pai_msgs::known::GUEST_SPEAKER && !pai_msgs::known::is_person_id(speaker) {
        return Err(bad("a speaker is the id of one person the eyes know"));
    }
    Ok(Some(speaker))
}

/// What two kept things are compared by (#2176): NFC, lower case, white
/// space trimmed and collapsed, and punctuation at the end dropped.
pub(crate) fn same_text(text: &str) -> String {
    let lower: String = text.nfc().flat_map(char::to_lowercase).nfc().collect();
    let words = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    words
        .trim_end_matches(|c: char| c.is_whitespace() || is_punctuation(c))
        .to_owned()
}

/// [`same_text`]'s text in a person's own scope, for `once` alone: a
/// leading "my" or "the" dropped, as both name the same thing of theirs
/// there (C81, stock 10538 on lamp-06c1, 6 Nov: "The gym locker code is
/// 441." kept, "My gym locker code is 441." said again and kept twice). In
/// the room's, "my" is whoever said it, so it is never folded.
/// A line the voice kept as heard leads with "They said: " (its
/// `remember::heard::SAID`), which is folded first: "They said: my gym
/// locker code is 441." is "Gym locker code is 441." (C81, stock 11091 on
/// lamp-06c1, 10 Nov).
fn own_text(same: &str) -> &str {
    let same = same.strip_prefix("they said: ").unwrap_or(same);
    ["my ", "the "]
        .iter()
        .find_map(|lead| same.strip_prefix(lead))
        .unwrap_or(same)
}

/// The words `once` compares in `person`'s scope: [`same_text`], in a
/// person's own scope [`own_text`] too, and in either [`digit_text`].
fn once_text(person: &Person, text: &str) -> String {
    let same = same_text(text);
    if person.as_str() != Person::EVERYONE {
        digit_text(own_text(&same))
    } else {
        digit_text(&same)
    }
}

/// The digit a whole word names, "zero" to "nine" or the digit itself, and
/// with a comma after it ("four, four, one").
fn single_digit(word: &str) -> Option<char> {
    let word = word.strip_suffix(',').unwrap_or(word);
    const WORDS: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    if let Some(n) = WORDS.iter().position(|w| *w == word) {
        return char::from_digit(n as u32, 10);
    }
    let mut chars = word.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_digit() => Some(c),
        _ => None,
    }
}

/// [`same_text`]'s words with each whole number word from "zero" to "nine"
/// a digit, and each run of single digits one number: "four four one" and
/// "4 4 1" are "441" (C81 on lamp-06c1, stock 12226, 12 Nov: "They said:
/// my gym locker code is four four one." kept as heard and "My gym locker
/// code is 441." kept again as a new id, never marked said again). Only
/// whole words are read, so "someone", "often" or "tone" stay as they are,
/// and "oh" is never a zero. For comparing alone: the kept text is never
/// changed.
fn digit_text(same: &str) -> String {
    let mut out = String::with_capacity(same.len());
    let mut in_digits = false;
    for word in same.split(' ') {
        match single_digit(word) {
            Some(digit) => {
                if !in_digits && !out.is_empty() {
                    out.push(' ');
                }
                out.push(digit);
                in_digits = true;
            }
            None => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(word);
                in_digits = false;
            }
        }
    }
    out
}

fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '…' | '。' | '！' | '？' | '，' | '、' | '；' | '：')
}

fn identifier(value: &str) -> Result<()> {
    if (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        Ok(())
    } else {
        Err(bad("an identifier is 1 to 64 of a-z, 0-9, _ and -"))
    }
}

/// A newer build's database (`user_version` above 1): the person's own
/// memory, so it is kept whole under a new name until a forget removes it
/// or its stamp is older than `keep_days` (#2067), and this build starts a
/// new one (#1680, as pai-tasks does).
/// Nothing reads it back yet. Its sidecars, if any outlived the close, keep
/// their pairing. The journal line names only files.
fn set_aside(dir: &Path, version: u64, now: u64) -> Result<()> {
    // Stamped by the store's clock, as `keep_days` counts it.
    let since = now / 1000;
    let mut kept = format!("{DATABASE}.newer-db{version}-{since}");
    // The directory is locked, so nothing else names a file here meanwhile.
    for n in 1.. {
        if fs::symlink_metadata(dir.join(&kept)).is_err() {
            break;
        }
        kept = format!("{DATABASE}.newer-db{version}-{since}.{n}");
    }
    for sidecar in ["-journal", "-wal", "-shm"] {
        let from = dir.join(format!("{DATABASE}{sidecar}"));
        if fs::symlink_metadata(&from).is_ok() {
            fs::rename(from, dir.join(format!("{kept}{sidecar}")))?;
        }
    }
    fs::rename(dir.join(DATABASE), dir.join(&kept))?;
    File::open(dir)?.sync_all()?;
    eprintln!(
        "pai-memory: memory across days was written by a newer build (database version {version}, this build reads 1); it is set aside as {kept}, and this build starts with an empty store"
    );
    Ok(())
}

/// Remove every database [`set_aside`] kept in `dir`, with its sidecars:
/// all of them for a forget, or with `before`, those stamped at that second
/// or earlier: `keep_days` old. The journal line names only the files. True if any went.
fn remove_set_aside(dir: &Path, before: Option<u64>) -> Result<bool> {
    let prefix = format!("{DATABASE}.newer-db");
    let mut removed = vec![];
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        if before.is_none_or(|before| stamp(rest).is_some_and(|since| since <= before)) {
            fs::remove_file(dir.join(name))?;
            removed.push(name.to_owned());
        }
    }
    if removed.is_empty() {
        return Ok(false);
    }
    File::open(dir)?.sync_all()?;
    removed.sort();
    let why = if before.is_some() {
        "memory a newer build wrote is keep_days old and was removed"
    } else {
        "a forget also removed the memory a newer build wrote"
    };
    eprintln!("pai-memory: {why}: {}", removed.join(", "));
    Ok(true)
}

/// The `<seconds>` of `<version>-<seconds>[.n][sidecar]`.
fn stamp(rest: &str) -> Option<u64> {
    rest.split('-')
        .nth(1)
        .and_then(|s| s.split('.').next())
        .and_then(|s| s.parse::<u64>().ok())
}

/// The newest database set aside by [`set_aside`] still in `dir`.
fn kept_aside(dir: &Path) -> Result<Option<String>> {
    let prefix = format!("{DATABASE}.newer-db");
    let mut newest: Option<(u64, String)> = None;
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        if ["-journal", "-wal", "-shm"]
            .iter()
            .any(|s| rest.ends_with(s))
        {
            continue;
        }
        let since = stamp(rest).unwrap_or(0);
        if newest.as_ref().is_none_or(|(at, _)| since >= *at) {
            newest = Some((since, name.to_owned()));
        }
    }
    Ok(newest.map(|(_, name)| name))
}

fn legacy_people(dir: &Path) -> Result<Vec<Person>> {
    let mut people = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if let Some(person) = entry.file_name().to_str().and_then(Person::new) {
            let meta = entry.file_type()?;
            if meta.is_symlink() {
                return Err(bad("a person directory cannot be a symlink"));
            }
            if meta.is_dir() {
                store::private_dir(&entry.path())?;
                people.push(person);
            }
        }
    }
    people.sort();
    Ok(people)
}
fn legacy_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let base = name.strip_suffix(".tmp").unwrap_or(&name);
        if base == "kept.jsonl"
            || base
                .strip_prefix("journal-")
                .and_then(|s| s.strip_suffix(".jsonl"))
                .and_then(Day::parse)
                .is_some()
        {
            if !entry.file_type()?.is_file() {
                return Err(bad("an import file cannot be a symlink or directory"));
            }
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}
/// The longest role name kept: a name, never a person's whole words.
pub const ROLE_BYTES: usize = 60;

/// Only a known person (`p-` ids) has a role.
fn known_only(person: &Person) -> Result<()> {
    if pai_msgs::known::is_person_id(person.as_str()) {
        Ok(())
    } else {
        Err(Error::new(
            "bad_person",
            "only a known person can have a role",
        ))
    }
}

pub(crate) fn ensure_person(db: &Connection, person: &Person) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO people(person) VALUES(?)",
        [person.as_str()],
    )?;
    Ok(())
}
pub(crate) fn next_id(db: &Connection, person: &Person) -> Result<u64> {
    let count: u64 = db.query_row(
        "SELECT count(*) FROM entries WHERE person=?",
        [person.as_str()],
        |r| r.get(0),
    )?;
    if count >= MAX_RECORDS {
        return Err(Error::new("full", "the per-person record limit is reached"));
    }
    let id: u64 = db.query_row(
        "SELECT next_id FROM people WHERE person=?",
        [person.as_str()],
        |r| r.get(0),
    )?;
    if id >= i64::MAX as u64 {
        return Err(Error::new("full", "the person's record IDs are exhausted"));
    }
    db.execute(
        "UPDATE people SET next_id=next_id+1 WHERE person=?",
        [person.as_str()],
    )?;
    Ok(id)
}
pub(crate) fn generation(db: &Connection, person: &Person) -> Result<u64> {
    Ok(db.query_row(
        "SELECT generation FROM people WHERE person=?",
        [person.as_str()],
        |r| r.get(0),
    )?)
}
/// Whether `at` is after the kept thing `rid` was kept and after it was
/// last said (#4753): a time it was said again. An older or the same time
/// is none. Inside the caller's transaction.
fn said_after(tx: &Transaction<'_>, rid: i64, at: u64) -> Result<bool> {
    let newest: u64 = tx.query_row(
        "SELECT max(e.at_unix_ms,coalesce((SELECT max(a.at_unix_ms) FROM said_again a WHERE a.rid=e.rid),0)) FROM entries e WHERE e.rid=?",
        [rid],
        |r| r.get(0),
    )?;
    Ok(at > newest)
}

/// A time a kept thing was said again goes with its origin, the line that
/// said it, when a forget takes that line (#4753, as [`talk_with_doomed`]
/// for talk notes): a forgotten line leaves no time behind. Any entry of
/// the scope as origin, not only an exchange (Reviewer-lead's P3). In the
/// caller's transaction, before [`erase`]; never on expiry, so an exchange
/// that ages out at `keep_days` leaves the time it was said again.
pub(crate) fn said_again_with_doomed(tx: &Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM said_again WHERE (rid,at_unix_ms) IN (SELECT a.rid,a.at_unix_ms FROM said_again a JOIN entries k ON k.rid=a.rid JOIN entries x ON x.person=k.person AND x.id=a.origin WHERE x.rid IN (SELECT rid FROM doomed))",
        [],
    )?;
    Ok(())
}

/// Links `from`, validated as a new remember's are, to the kept thing `id`
/// that `once` found (#2176): forgetting it then removes this
/// conversation's exchanges too. Links it already has stay one. Inside the
/// caller's transaction, with the day it may take ([`Days::remember_on`]).
fn link_sources(tx: &Transaction<'_>, person: &Person, id: u64, from: &[u64]) -> Result<()> {
    validate_sources(tx, person, from, false)?;
    for source in from {
        tx.execute(
            "INSERT OR IGNORE INTO sources(child,parent) SELECT c.rid,p.rid FROM entries c JOIN entries p ON p.person=c.person WHERE c.person=?1 AND c.id=?2 AND p.id=?3",
            params![person.as_str(), id, source],
        )?;
    }
    Ok(())
}

fn validate_sources(db: &Connection, person: &Person, ids: &[u64], required: bool) -> Result<()> {
    if ids.len() > 64
        || (required && ids.is_empty())
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err(bad("source IDs must be unique, with at most 64"));
    }
    for id in ids {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM entries WHERE person=? AND id=?)",
            params![person.as_str(), id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(bad("a source ID does not exist for this person"));
        }
    }
    Ok(())
}
pub(crate) fn insert_record(
    db: &Connection,
    r: &Record,
    local: &LocalTime,
    used: u64,
) -> Result<()> {
    let day = Day::at(r.at_unix_ms, local)
        .ok_or_else(|| Error::new("bad_time", "the timestamp is outside 1970 through 9999"))?
        .to_string();
    let category = r.category.as_ref().map(category_name);
    db.execute("INSERT INTO entries(person,id,kind,at_unix_ms,day,heard,said,text,category,used_unix_ms,active) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![r.person,r.id,r.kind,r.at_unix_ms,day,r.heard,r.said,r.text,category,used,r.active])?;
    let rid = db.last_insert_rowid();
    db.execute(
        "INSERT INTO search(rowid,body) VALUES(?,?)",
        params![
            rid,
            search::text(&format!("{} {} {}", r.heard, r.said, r.text))
        ],
    )?;
    for id in &r.source_ids {
        db.execute("INSERT INTO sources(child,parent) SELECT ?1,rid FROM entries WHERE person=?2 AND id=?3",params![rid,r.person,id])?;
    }
    if let Some(old) = r.supersedes {
        db.execute("INSERT INTO replacements(newer,older) SELECT ?1,rid FROM entries WHERE person=?2 AND id=?3",params![rid,r.person,old])?;
        db.execute(
            "UPDATE entries SET active=0 WHERE person=? AND id=?",
            params![r.person, old],
        )?;
    }
    Ok(())
}
/// At most this many days after its evidence's day, an event's day: a
/// wedding next month, not a plan for next year.
pub const EVENT_WITHIN_DAYS: u32 = 60;

/// A proposal's event day (#1693): a real `YYYY-MM-DD`, of a `thread` or
/// `promise` (a preference has no day), from the local day of its newest
/// evidence `at` to [`EVENT_WITHIN_DAYS`] after it. Any other `on` is
/// dropped and the observation kept undated: a day the model got wrong, or
/// one already past ("my exam was yesterday"), never costs the batch.
fn event_day(proposal: &tidy::Proposal, at: u64, local: &LocalTime) -> Option<Day> {
    if proposal.category == tidy::Category::Preference {
        return None;
    }
    kept_day(proposal.on.as_deref()?, at, local)
}

/// What one forget in a transaction took ([`forget_in`]): how many rows
/// went, the exchanges among them (scope and id), and the range of the rows
/// kept for the account's history.
type Forgotten = (u64, Vec<(String, u64)>, Option<(u64, u64)>);

/// One forget of `person`'s record `id` in `tx` ([`Days::forget_here`]),
/// uncommitted: how many rows went, the exchanges among them (scope and id)
/// and the rows kept for the account's history (`asked`, under `epoch`).
/// `None` for a record not there (never, or already gone in `tx`).
/// `origins_kept`: [`keep_origins`] already ran in `tx` (one of
/// [`Days::exchanges_forget`]'s turns).
fn forget_in(
    tx: &Transaction<'_>,
    person: &Person,
    id: u64,
    selective: bool,
    asked: bool,
    epoch: &str,
    origins_kept: bool,
) -> Result<Option<Forgotten>> {
    let Some(record) = read_record(tx, person, id)? else {
        return Ok(None);
    };
    tx.execute("DELETE FROM doomed", [])?;
    tx.execute(
        "INSERT INTO doomed SELECT rid FROM entries WHERE person=? AND id=?",
        params![person.as_str(), id],
    )?;
    versions(tx)?;
    // A kept thing or an observation with no distinctive word ("Stop.")
    // takes no walk (#8031): it, its literal copies and the exchanges it
    // came from go, with every version it replaced back to the first
    // (the same kept thing at an earlier time: the first builder's HOLD
    // on #8033), and no other kept thing. lamp-06c1, 20 Nov: forgetting
    // a kept "Stop." by id took 28 rows, four of them kept things.
    let wordless = selective
        && (record.kind == "observation" || record.kind == "kept")
        && walk_words(&doomed_texts(tx)?).is_empty();
    if wordless {
        tx.execute(
            "WITH RECURSIVE chain(rid) AS (SELECT rid FROM entries WHERE person=?1 AND id=?2 UNION SELECT r.older FROM replacements r JOIN chain c ON r.newer=c.rid) DELETE FROM doomed WHERE rid IN (SELECT rid FROM entries WHERE kind='kept') AND rid NOT IN (SELECT rid FROM chain)",
            params![person.as_str(), id],
        )?;
    }
    // Forgetting an extracted fact also removes its evidence, otherwise a
    // later tidy pass could simply extract the same fact again; and a
    // kept thing goes with the conversation it came up in (#1693,
    // `remember_from`). This can remove an entire exchange containing
    // more than one subject. One step back, the person's own exchanges
    // only: an exchange's own sources are what its session was shown,
    // not where the fact came from, so climbing them removed kept things
    // that were only shown (#2003). A rule the exchange followed, in the
    // scope beside theirs, is not evidence either.
    //
    // The evidence goes, but nothing goes because it derives from the
    // evidence (#3113): with forget-all a kept thing's
    // sources are its conversation's exchanges, so one exchange can be
    // the evidence of the colour and a source of the wedding, and of
    // other things noticed in it. Forgetting the colour took the wedding;
    // forgetting the wedding took the colour. So the walk below starts
    // from what is named (with its versions) only, and the evidence joins
    // after it; a link from something kept to a removed exchange goes by
    // the foreign key, as on expiry.
    let evidence: Vec<i64> = if record.kind == "observation" || record.kind == "kept" {
        tx.prepare("SELECT DISTINCT s.parent FROM sources s JOIN doomed d ON s.child=d.rid JOIN entries e ON e.rid=s.parent WHERE e.person=?1 AND e.kind='exchange'")?
            .query_map([person.as_str()], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    } else {
        Vec::new()
    };
    // A kept thing or an observation takes what carries its words, not
    // all that was shown it ([`selective_descendants`]); an exchange,
    // all that derives from it, as before.
    if selective && (record.kind == "observation" || record.kind == "kept") {
        selective_descendants(tx, person)?;
    } else {
        descendants(tx, None)?;
    }
    for rid in evidence {
        tx.execute("INSERT OR IGNORE INTO doomed VALUES (?1)", [rid])?;
    }
    // An agent's task news whose hand-off goes (#10672): the news line, and
    // below what was made from it (its talk notes, the night's items);
    // nothing else, never a later line that only cites the news.
    tx.execute(
        "INSERT OR IGNORE INTO doomed SELECT rid FROM agent_asks WHERE handoff IN (SELECT rid FROM doomed)",
        [],
    )?;
    if !origins_kept {
        keep_origins(tx)?;
    }
    talk_from_doomed(tx)?;
    // Nightly pass B: what rests on anything going goes too.
    crate::nightly::with_doomed(tx)?;
    said_again_with_doomed(tx)?;
    let gone = doomed_exchanges(tx)?;
    let unsent = crate::history_unsent::keep(tx, asked, epoch, &gone, None)?;
    let count = erase(tx)?;
    Ok(Some((count, gone, unsent)))
}

/// `on` as an event day said at `at`: a real `YYYY-MM-DD` from the local
/// day of `at` to [`EVENT_WITHIN_DAYS`] after it, else `None`. The one
/// check of an observation's day ([`event_day`]) and a kept thing's
/// ([`Days::remember_on`]).
fn kept_day(on: &str, at: u64, local: &LocalTime) -> Option<Day> {
    let on = Day::parse(on)?;
    let said = Day::at(at, local)?;
    let far = on
        .before(EVENT_WITHIN_DAYS)
        .is_some_and(|start| start > said);
    (said <= on && !far).then_some(on)
}
/// The label a plain fact carries in a session note, the one voice reads
/// for a kept fact (`voice/src/remember.rs`).
const PLAIN_FACT: &str = "preference";
/// A session note's byte cap ([`Days::session_open_rich`]): `max_bytes`,
/// at most [`RICH_NOTE_MOST`] for a known person's own note with `rich`,
/// else at most [`NOTE_BYTES`].
pub fn note_cap(person: &Person, max_bytes: usize, rich: bool) -> usize {
    if rich && pai_msgs::known::is_person_id(person.as_str()) {
        max_bytes.min(RICH_NOTE_MOST)
    } else {
        max_bytes.min(NOTE_BYTES)
    }
}

/// A fact's kind weight in a `rich` note's ranking: a thing the person
/// asked to keep weighs most, then a preference the lamp noticed, then an
/// open thread (and a promise, which comes first anyway).
fn rich_weight(kind: &str, shown: &str) -> f64 {
    match (kind, shown) {
        ("kept", _) => 3.0,
        (_, "preference") => 2.0,
        _ => 1.0,
    }
}

fn category_name(category: &tidy::Category) -> &'static str {
    match category {
        tidy::Category::Promise => "promise",
        tidy::Category::Thread => "thread",
        tidy::Category::Preference => "preference",
    }
}
/// A category a newer build wrote is none here: the record is kept as
/// stored, never read as another category, tidied over or superseded
/// (#1680).
fn category_from(name: &str) -> Option<tidy::Category> {
    match name {
        "promise" => Some(tidy::Category::Promise),
        "thread" => Some(tidy::Category::Thread),
        "preference" => Some(tidy::Category::Preference),
        _ => None,
    }
}
/// Each record's time, id and the person's own words: what was heard for
/// an exchange, the text of anything else; never the lamp's words.
fn person_lines(records: &[Record]) -> Vec<(u64, u64, &str)> {
    records
        .iter()
        .map(|record| {
            let words = if record.kind == "exchange" {
                &record.heard
            } else {
                &record.text
            };
            (record.at_unix_ms, record.id, words.as_str())
        })
        .collect()
}
/// A record's source ids in its own scope, by its own `sources` rows. The
/// order is forced (`CROSS JOIN`): left to SQLite, `ORDER BY p.id` had it
/// walk every line of the scope by `UNIQUE(person,id)` for each record read,
/// so reading a search's 200 room hits ([`RANK_POOL`]) of 22,000 room lines
/// took 200 ms on a Mac Studio, 9 ms in this order (p50 of 20 runs each),
/// and the room's search a median 1.8 s on Kai (35 searches), past a
/// recall's 1500 ms bound (#11525).
const RECORD_SOURCE_IDS_SQL: &str = "SELECT p.id FROM entries c CROSS JOIN sources s ON s.child=c.rid CROSS JOIN entries p ON p.rid=s.parent WHERE c.person=?1 AND c.id=?2 AND p.person=c.person ORDER BY p.id";
fn read_record(db: &Connection, person: &Person, id: u64) -> Result<Option<Record>> {
    let mut record=db.query_row("SELECT id,kind,at_unix_ms,heard,said,text,category,active FROM entries WHERE person=? AND id=?",params![person.as_str(),id],|r|{let category:Option<String>=r.get(6)?; Ok(Record{id:r.get(0)?,person:person.as_str().into(),kind:r.get(1)?,at_unix_ms:r.get(2)?,heard:r.get(3)?,said:r.get(4)?,text:r.get(5)?,category:category.and_then(|c|category_from(&c)),source_ids:vec![],supersedes:None,active:r.get(7)?})}).optional()?;
    if let Some(record) = &mut record {
        record.source_ids = db
            .prepare(RECORD_SOURCE_IDS_SQL)?
            .query_map(params![person.as_str(), id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        record.supersedes=db.query_row("SELECT p.id FROM replacements s JOIN entries c ON c.rid=s.newer JOIN entries p ON p.rid=s.older WHERE c.person=? AND c.id=?",params![person.as_str(),id],|r|r.get(0)).optional()?;
    }
    Ok(record)
}
fn versions(db: &Connection) -> Result<()> {
    db.execute("WITH RECURSIVE chain(rid) AS (SELECT rid FROM doomed UNION SELECT r.newer FROM replacements r JOIN chain c ON r.older=c.rid UNION SELECT r.older FROM replacements r JOIN chain c ON r.newer=c.rid) INSERT OR IGNORE INTO doomed SELECT rid FROM chain",[])?;
    Ok(())
}

/// What goes with a targeted `selective` forget of a kept thing or an
/// observation (the doomed rows: it and its versions), by each version's
/// distinctive words ([`search::content_words`]), without the
/// observation writer's opening verbs for the linked walk ([`OPENERS`]):
/// - reached from them through old source links, through rows that stay as
///   well as rows that go, every exchange or observation, of any scope,
///   that carries one word of any version;
/// - of `person`'s own, linked or not, every one that is a copy of one
///   version: all of that version's words, or its whole text.
///
/// A row only shown them, with none of their words, stays (lamp-06c1, 26
/// Oct: a forgotten peanut allergy took 75 exchanges, 73 with no allergy
/// word, all linked because each turn's session was shown it).
///
/// The first builder's condition (#3504): a copy left behind is the
/// failure that matters, so a linked row goes on one shared word, a few
/// unrelated ones with it ("allergic to cats" with "allergic to
/// peanuts"), and a wordless row in between does not stop the walk
/// (Reviewer-two, 03:15). An unlinked row needs a version's every word, or
/// "favourite colour is violet" would take every "favourite" the person
/// said; each version on its own, so a copy of the new "violet" goes
/// without the old "teal". A mixed exchange goes whole. A paraphrase with
/// none of the words ("avoid those") stays: old links say what was shown,
/// not used, and typed provenance is what replaces this. A fact with no
/// distinctive word ("Stop.") takes no walk, only its literal copies
/// (#8031: the whole walk, [`descendants`], took four other kept things on
/// lamp-06c1). Kept things never go here unless named: no walk, and no
/// version of a row it reached ([`walk_versions`]), adds one.
/// Only rows the search index finds are read (#3871): the rule once read
/// every row of the person's, 9 s on a 9.6 MB store on lamp-4ace.
fn selective_descendants(db: &Connection, person: &Person) -> Result<()> {
    let texts = doomed_texts(db)?;
    // A fact whose words the index may hold otherwise ("İstanbul": Fourteen
    // on #3902) reads every row, as before #3871: slow, never short.
    let read = if texts.iter().any(|text| search::splits_unlike_index(text)) {
        Read::Every
    } else {
        Read::Indexed
    };
    selective_rows(db, person, &texts, read).map(|_| ())
}

/// Which rows [`selective_rows`] reads and checks word by word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Read {
    /// Every row the rule could take, as #3613 did.
    Every,
    /// Only those the search index finds with the fact's words, and every
    /// one whose words it may hold otherwise
    /// ([`search::splits_unlike_index`]): the same rows go (#3871).
    Indexed,
}

/// Rows with a character past ASCII, as SQLite's `GLOB` reads them: the
/// only ones [`search::splits_unlike_index`] can be true of.
const NOT_ASCII: &str = "*[^\u{1}-\u{7f}]*";

/// The verbs the observation writer opens an observation with, which say
/// nothing of what it is about: the generic verbs of [`tidy::about_words`]
/// ("Likes …", "Prefers …", "Wants …", "Enjoys …") and the "Asked …" of
/// [`tidy::only_asked`] ("Asked the lamp to remind them …"), with "ask",
/// "asks" and "wanted". In [`search::content_words`]' form when used. Only
/// [`selective_rows`]' linked walk leaves them out; search keeps them.
const OPENERS: &[&str] = &[
    "want",
    "wants",
    "wanted",
    "ask",
    "asks",
    "asked",
    "like",
    "likes",
    "liked",
    "prefer",
    "prefers",
    "preferred",
    "enjoy",
    "enjoys",
];

/// [`selective_descendants`] for the doomed rows' `texts`, reading what
/// `read` says: how many rows it checked word by word.
fn selective_rows(db: &Connection, person: &Person, texts: &[String], read: Read) -> Result<u64> {
    let own: Vec<BTreeSet<String>> = texts
        .iter()
        .map(|text| {
            search::content_words(text)
                .into_iter()
                .collect::<BTreeSet<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect();
    // Whole texts, short ones too: a two-letter value has no distinctive
    // word, so its exact copy is found only this way (Reviewer-two, 04:50).
    let literals: Vec<String> = texts
        .iter()
        .map(|text| literal(text))
        .filter(|text| !text.is_empty())
        .collect();
    // The linked walk's words leave out the observation writer's opening
    // verbs ([`OPENERS`]): "Wants the light a little warmer." took every
    // linked "Wants …" observation (C136). A fact of nothing but them keeps
    // them, so the walk is never wider than before. Copies still need every
    // word of a version, openers included.
    let any = walk_words(texts);
    let doom = |rid: i64| db.execute("INSERT OR IGNORE INTO doomed VALUES (?1)", [rid]);
    // Read when the index found it (`hit`), or its words may be held
    // otherwise; every row read, with `Read::Every`.
    let checked = std::cell::Cell::new(0_u64);
    let read_row = |hit: bool, body: &str| {
        let read = read == Read::Every || hit || search::splits_unlike_index(body);
        checked.set(checked.get() + u64::from(read));
        read
    };
    // No distinctive word ("Stop."): no walk at all, only its copies below
    // (#8031). The whole walk ([`descendants`]) took other kept things.
    if !any.is_empty() {
        // Every row reachable through links, those that stay included: one
        // recursive walk on `sources_parent`, each row once (#3871). Of
        // those, only the ones the search index finds with a word of the
        // fact, or past ASCII, are read.
        let candidates: Vec<(bool, String, i64)> = db
            .prepare(
                "WITH RECURSIVE reach(rid) AS (SELECT rid FROM doomed UNION SELECT s.child FROM sources s JOIN reach r ON s.parent=r.rid JOIN entries e ON e.rid=s.child WHERE e.kind!='kept') SELECT e.rid IN (SELECT rowid FROM search WHERE search MATCH ?1) AS hit,e.heard||' '||e.said||' '||e.text,e.rid FROM entries e WHERE e.rid IN (SELECT rid FROM reach) AND e.rid NOT IN (SELECT rid FROM doomed) AND (?2 OR hit OR e.heard||e.said||e.text GLOB ?3)",
            )?
            .query_map(params![any_word(&any), read == Read::Every, NOT_ASCII], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (hit, body, rid) in candidates {
            if read_row(hit, &body)
                && search::content_words(&body)
                    .iter()
                    .any(|word| any.contains(word))
            {
                doom(rid)?;
            }
        }
    }
    // The person's own copies of a version, linked or not: only the rows
    // the search index finds with every word of one version, or every word
    // of one whole text, or past ASCII, are read and checked as before
    // (#3871).
    let Some(copies) = copy_words(&own, &literals) else {
        walk_versions(db)?;
        return Ok(checked.get());
    };
    let rows: Vec<(bool, i64, [String; 3])> = db
        .prepare("SELECT e.rid IN (SELECT rowid FROM search WHERE search MATCH ?1) AS hit,e.rid,e.heard,e.said,e.text FROM entries e WHERE e.person=?2 AND e.kind!='kept' AND e.rid NOT IN (SELECT rid FROM doomed) AND (?3 OR hit OR e.heard||e.said||e.text GLOB ?4)")?
        .query_map(
            params![copies, person.as_str(), read == Read::Every, NOT_ASCII],
            |r| Ok((r.get(0)?, r.get(1)?, [r.get(2)?, r.get(3)?, r.get(4)?])),
        )?
        .collect::<rusqlite::Result<_>>()?;
    for (hit, rid, fields) in rows {
        let body = fields.join(" ");
        if !read_row(hit, &body) {
            continue;
        }
        let words: BTreeSet<String> = search::content_words(&body).into_iter().collect();
        // Whole words only: "it is so" is not in "bit is sour". A text of
        // fewer than three characters is a copy only as a whole field
        // ("OK" is not every line with "ok" in it).
        let whole = format!(" {} ", literal(&body));
        let copied = |text: &String| {
            if text.chars().count() < 3 {
                fields.iter().any(|field| literal(field) == *text)
            } else {
                whole.contains(&format!(" {text} "))
            }
        };
        if own.iter().any(|version| version.is_subset(&words)) || literals.iter().any(copied) {
            doom(rid)?;
        }
    }
    walk_versions(db)?;
    Ok(checked.get())
}

/// The texts of the doomed rows.
fn doomed_texts(db: &Connection) -> Result<Vec<String>> {
    Ok(db
        .prepare("SELECT text FROM entries WHERE rid IN (SELECT rid FROM doomed)")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// The words [`selective_rows`]' linked walk follows for `texts`: their
/// distinctive words ([`search::content_words`]) without the observation
/// writer's opening verbs ([`OPENERS`]), or with them when there is
/// nothing else. None: a text with no distinctive word ("Stop."), which
/// takes no walk (#8031).
fn walk_words(texts: &[String]) -> BTreeSet<String> {
    let all: BTreeSet<String> = texts
        .iter()
        .flat_map(|text| search::content_words(text))
        .collect();
    let openers: BTreeSet<String> = OPENERS
        .iter()
        .flat_map(|word| search::content_words(word))
        .collect();
    let distinct: BTreeSet<String> = all.difference(&openers).cloned().collect();
    if distinct.is_empty() { all } else { distinct }
}

/// [`versions`] for what a forget's walk reached: each doomed row's
/// versions, but never a kept thing (#8031). The named row's own versions,
/// of any kind, are doomed before any walk ([`Days::forget_here`]); a kept
/// thing reached only as the version of a walked row that wasn't named (a
/// kept thing a tidy observation corrected, finding N11) stays, hidden,
/// never current again.
fn walk_versions(db: &Connection) -> Result<()> {
    db.execute("WITH RECURSIVE chain(rid) AS (SELECT rid FROM doomed UNION SELECT r.newer FROM replacements r JOIN chain c ON r.older=c.rid JOIN entries e ON e.rid=r.newer WHERE e.kind!='kept' UNION SELECT r.older FROM replacements r JOIN chain c ON r.newer=c.rid JOIN entries e ON e.rid=r.older WHERE e.kind!='kept') INSERT OR IGNORE INTO doomed SELECT rid FROM chain",[])?;
    Ok(())
}

/// The search index's question for rows with one of `words`
/// ([`search::content_words`]' form), wider than the words: each as a
/// prefix, so "peanut" finds "peanuts" and "allerg" "allergy", and accents
/// folded. What it finds is checked word by word ([`selective_descendants`]).
fn any_word(words: &BTreeSet<String>) -> String {
    words
        .iter()
        .map(|word| format!("\"{word}\"*"))
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// The search index's question for rows that may be a copy of a version:
/// every word of one version, each as a prefix, or every word of one whole
/// text; wider than a copy, so what it finds is checked as before. `None`
/// when there is nothing a copy could be of.
fn copy_words(own: &[BTreeSet<String>], literals: &[String]) -> Option<String> {
    let groups: Vec<String> = own
        .iter()
        .map(|version| {
            version
                .iter()
                .map(|word| format!("\"{word}\"*"))
                .collect::<Vec<_>>()
        })
        .chain(literals.iter().map(|text| {
            text.split(' ')
                .map(|word| format!("\"{word}\""))
                .collect::<Vec<_>>()
        }))
        .filter(|group| !group.is_empty())
        .map(|group| format!("({})", group.join(" AND ")))
        .collect();
    (!groups.is_empty()).then(|| groups.join(" OR "))
}

/// A text as [`selective_descendants`] compares it whole: [`search::text`]'s
/// form, each run of anything but letters and digits one space, trimmed.
fn literal(text: &str) -> String {
    search::text(text)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What goes with the doomed rows: for a forget (`expiry` None), all that
/// derives from them and every version, except a kept thing that isn't
/// itself doomed already (#3113); for expiry, from the first day whose
/// events no longer hold (`expiry`), what derives from them only.
pub(crate) fn descendants(db: &Connection, expiry: Option<&str>) -> Result<()> {
    if let Some(event) = expiry {
        // Expiry: a kept thing never expires, even one remembered with its
        // conversation (#1693): the walk stops at it, and its link to an
        // expired exchange goes by the foreign key (#2176). So does an
        // observation whose event day is on or after `event`: it is kept to
        // its follow-up window. Nor does it take an exchange (#10186): an
        // exchange ages out by its own day alone. The voice links each
        // exchange to all its session was shown, so a line a day old would
        // go with a plan that ended, with what was noticed 30 days before, or
        // with an old exchange a recall gave; and the walk does not pass
        // through it to what was noticed in it. A forget, below, still
        // follows those links.
        db.execute("WITH RECURSIVE chain(rid) AS (SELECT rid FROM doomed UNION SELECT s.child FROM sources s JOIN chain c ON s.parent=c.rid JOIN entries e ON e.rid=s.child WHERE e.kind NOT IN ('kept','exchange') AND coalesce(e.category,'') NOT IN ('talk','episode','fact','profile','pattern','ahead','feeling','chapter') AND NOT EXISTS (SELECT 1 FROM event_days d WHERE d.rid=s.child AND d.day>=?1)) INSERT OR IGNORE INTO doomed SELECT rid FROM chain",[event])?;
    } else {
        // A forget: a kept thing goes only when it is named (the doomed rows
        // this walk starts from, with their versions), never because it
        // derives from a doomed row (#3113). With forget-all a
        // kept thing's sources are its conversation's exchanges, so a named
        // exchange would take every kept thing said in its conversation. Its
        // link to the exchange goes by the foreign key, as on expiry. Nor
        // as a version of a row the walk reached (#8031): a named kept
        // thing's versions are doomed before the walk ([`Days::forget_here`]).
        db.execute("WITH RECURSIVE chain(rid) AS (SELECT rid FROM doomed UNION SELECT s.child FROM sources s JOIN chain c ON s.parent=c.rid JOIN entries e ON e.rid=s.child WHERE e.kind!='kept' UNION SELECT r.newer FROM replacements r JOIN chain c ON r.older=c.rid JOIN entries e ON e.rid=r.newer WHERE e.kind!='kept' UNION SELECT r.older FROM replacements r JOIN chain c ON r.newer=c.rid JOIN entries e ON e.rid=r.older WHERE e.kind!='kept') INSERT OR IGNORE INTO doomed SELECT rid FROM chain",[])?;
    }
    Ok(())
}
/// Indexed session/person lookup; it never creates a person or a session.
fn role_session(tx: &Transaction<'_>, person: &Person, session: &str, expected: u64) -> Result<()> {
    let valid: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sessions s JOIN people p ON p.person=s.person WHERE s.person=?1 AND s.session=?2 AND s.invalidated=0 AND s.generation=?3 AND p.generation=?3)",
        params![person.as_str(), session, expected], |row| row.get(0),
    )?;
    if valid {
        Ok(())
    } else {
        Err(Error::new(
            "stale_session",
            "the role's session is no longer current",
        ))
    }
}

/// Every entry of `person`, or of every person for `None`, erased in the
/// caller's transaction, with their session notes, jobs and skipped count.
/// `gone` takes the exchanges it removes, by scope and id (#7771).
fn empty(
    tx: &Transaction<'_>,
    person: Option<&Person>,
    gone: &mut Vec<(String, u64)>,
) -> Result<u64> {
    tx.execute("DELETE FROM doomed", [])?;
    tx.execute(
        "INSERT INTO doomed SELECT rid FROM entries WHERE ?1 IS NULL OR person=?1",
        [person.map(Person::as_str)],
    )?;
    // A person's forget everything also takes the room's lines that cite
    // what was kept as theirs ([`Days::append_keeper`]): lines whose keep
    // was theirs by the one-face rule. No other room line.
    // A rules scope's (`r-…`) is never one: a room line cites only the
    // room's rules.
    if let Some(person) = person.filter(|person| pai_msgs::known::is_person_id(person.as_str())) {
        tx.execute(
            "INSERT OR IGNORE INTO doomed SELECT DISTINCT s.child FROM sources s JOIN entries c ON c.rid=s.child JOIN entries k ON k.rid=s.parent WHERE k.person=?1 AND k.kind='kept' AND c.person=?2 AND c.kind='exchange'",
            params![person.as_str(), Person::EVERYONE],
        )?;
        room_from_citing(tx, person)?;
        talk_with_doomed(tx)?;
    }
    // erase advances people with doomed entries. Advance empty people too:
    // closing/reopening the same session name cannot revive a pre-forget token.
    tx.execute(
        "UPDATE people SET generation=generation+1 WHERE (?1 IS NULL OR person=?1) AND NOT EXISTS(SELECT 1 FROM entries e JOIN doomed d ON d.rid=e.rid WHERE e.person=people.person)",
        [person.map(Person::as_str)],
    )?;
    gone.extend(doomed_exchanges(tx)?);
    let count = erase(tx)?;
    // Empty people also have job and snapshot metadata, but keep the high
    // water mark so a stale external reference can never name a new entry.
    tx.execute(
        "UPDATE sessions SET note='',ids='[]',invalidated=1 WHERE ?1 IS NULL OR person=?1",
        [person.map(Person::as_str)],
    )?;
    tx.execute(
        "DELETE FROM jobs WHERE ?1 IS NULL OR person=?1",
        [person.map(Person::as_str)],
    )?;
    crate::nightly::empty(tx, person)?;
    crate::chapters::empty(tx, person)?;
    crate::summaries::empty(tx, person)?;
    // A role they asked the lamp to play goes with everything else of theirs.
    tx.execute(
        "DELETE FROM roles WHERE ?1 IS NULL OR person=?1",
        [person.map(Person::as_str)],
    )?;
    // Their service records too (the voice's `PAI_SERVICE_RECORDS`),
    // counted, so a forget of someone who kept only records still says it
    // removed something.
    let count = count + crate::service_records::empty(tx, person)?;
    // And their mail contacts (the voice's `PAI_SERVICE_CONTACTS`).
    let count = count + crate::service_contacts::empty(tx, person)?;
    tx.execute(
        "UPDATE people SET skipped=0 WHERE ?1 IS NULL OR person=?1",
        [person.map(Person::as_str)],
    )?;
    Ok(count)
}
/// With [`empty`]'s forget everything of `person`, after the room's lines
/// citing their kept things are doomed (Thirteen's P2 on #5291): what was
/// made from those lines, reached parent to child through `sources` (a
/// kept thing never), that carries a word of one of `person`'s kept
/// things. Read as [`selective_rows`]' walk reads a row: only those the
/// search index finds with one of the words, or whose words it may hold
/// otherwise ([`search::splits_unlike_index`]), each checked word by word
/// ([`search::content_words`]). What was made from them without any of
/// the words, others' room memory, stays; talk notes go by
/// [`talk_with_doomed`] after.
fn room_from_citing(tx: &Transaction<'_>, person: &Person) -> Result<()> {
    let texts: Vec<String> = tx
        .prepare("SELECT text FROM entries WHERE person=?1 AND kind='kept'")?
        .query_map([person.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let any: BTreeSet<String> = texts
        .iter()
        .flat_map(|text| search::content_words(text))
        .collect();
    if any.is_empty() {
        return Ok(());
    }
    let every = texts.iter().any(|text| search::splits_unlike_index(text));
    let candidates: Vec<(bool, String, i64)> = tx
        .prepare(
            "WITH RECURSIVE reach(rid) AS (SELECT s.child FROM sources s JOIN entries c ON c.rid=s.child JOIN entries k ON k.rid=s.parent WHERE k.person=?1 AND k.kind='kept' AND c.person=?2 AND c.kind='exchange' UNION SELECT s.child FROM sources s JOIN reach r ON s.parent=r.rid JOIN entries e ON e.rid=s.child WHERE e.kind!='kept') SELECT e.rid IN (SELECT rowid FROM search WHERE search MATCH ?3) AS hit,e.heard||' '||e.said||' '||e.text,e.rid FROM entries e WHERE e.rid IN (SELECT rid FROM reach) AND e.rid NOT IN (SELECT rid FROM doomed) AND (?4 OR hit OR e.heard||e.said||e.text GLOB ?5)",
        )?
        .query_map(
            params![person.as_str(), Person::EVERYONE, any_word(&any), every, NOT_ASCII],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?
        .collect::<rusqlite::Result<_>>()?;
    for (hit, body, rid) in candidates {
        let read = every || hit || search::splits_unlike_index(&body);
        if read
            && search::content_words(&body)
                .iter()
                .any(|word| any.contains(word))
        {
            tx.execute("INSERT OR IGNORE INTO doomed VALUES (?1)", [rid])?;
        }
    }
    versions(tx)
}

/// A talk note goes with any one of its sources that goes (#2176's sweep
/// for talk notes): it is one note of the whole conversation, in the
/// lamp's words, so it may carry what was forgotten in any of them. Never
/// on expiry: an exchange that ages out leaves the note kept.
pub(crate) fn talk_with_doomed(tx: &Transaction<'_>) -> Result<()> {
    keep_origins(tx)?;
    talk_from_doomed(tx)
}

/// [`talk_with_doomed`] with `origins` already kept.
fn talk_from_doomed(tx: &Transaction<'_>) -> Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO doomed SELECT DISTINCT s.child FROM sources s JOIN entries e ON e.rid=s.child WHERE s.parent IN (SELECT rid FROM doomed) AND e.kind='observation' AND e.category='talk'",
        [],
    )?;
    // Past its exchanges' expiry (reviewer-three's P1 on #4479): a talk note
    // of the same scope that shares a source exchange id with anything
    // going, or is of an exchange going, goes too ([`keep_origins`]). Found
    // from what goes, by `origins_by` ([`ORIGIN_SHARERS`]), never by joining
    // every talk note the scope has: that ran once a turn of a forget about
    // a thing and grew with every note kept (lamp-06c1, 21 Nov).
    tx.execute(
        &format!(
            "INSERT OR IGNORE INTO doomed {}",
            origin_sharers("entries t", "t.kind='observation' AND t.category='talk'")
        ),
        [],
    )?;
    Ok(())
}

/// The rows that share an origin with a doomed row `d` of the same scope,
/// or have `d` as an origin: `t` of `from`, when `also` holds for it and
/// `d`. Driven from `doomed` ([`ORIGIN_SHARERS`]).
pub(crate) fn origin_sharers(from: &str, also: &str) -> String {
    ORIGIN_SHARERS
        .iter()
        .map(|origin| {
            format!("SELECT t.rid FROM doomed x CROSS JOIN entries d ON d.rid=x.rid {origin} CROSS JOIN {from} ON t.rid=o.rid WHERE t.person=d.person AND coalesce(d.category,'')!='talk' AND {also}")
        })
        .collect::<Vec<_>>()
        .join(" UNION ")
}

/// How a row `t`'s origin `o` meets a doomed row `d`: `d` is the origin
/// (`d.id`), or one of `d`'s own origins (`od`) is the same. The two halves
/// of the one rule, each by an index (`origins_by`, then the primary key).
const ORIGIN_SHARERS: [&str; 2] = [
    "CROSS JOIN origins o ON o.origin=d.id",
    "CROSS JOIN origins od ON od.rid=d.rid CROSS JOIN origins o ON o.origin=od.origin",
];

/// Each kept thing's and observation's source exchanges, by id in its own
/// scope, into `origins`, where they outlive the exchanges' expiry: before
/// any exchange expires, and before a forget reads them.
fn keep_origins(tx: &Transaction<'_>) -> Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO origins(rid,origin) SELECT c.rid,p.id FROM sources s JOIN entries c ON c.rid=s.child JOIN entries p ON p.rid=s.parent WHERE c.person=p.person AND c.kind IN ('kept','observation') AND p.kind='exchange'",
        [],
    )?;
    Ok(())
}
/// Words that ask about a talk itself, not what it was about: a
/// `talk_notes` query of only these (and [`search`]'s common words) gives
/// the newest. On lamp-06c1 on 30 October, "what did we talk about?" found
/// none of the 7 talk notes kept.
const TALK_WORDS: &[&str] = &[
    "talk",
    "talked",
    "talking",
    "talks",
    "chat",
    "chatted",
    "chatting",
    "conversation",
    "conversations",
    "discuss",
    "discussed",
    "discussing",
    "said",
    "say",
    "saying",
    "spoke",
    "speak",
    "speaking",
    "earlier",
    "before",
    "just",
    "now",
    "today",
    "yesterday",
    "ago",
    "last",
    "time",
    "then",
    "again",
    "all",
    "everything",
    "anything",
    "something",
    "stuff",
    "things",
    "thing",
    "nói",
    "chuyện",
    "lúc",
    "nãy",
    "hôm",
    "nay",
    "qua",
    "vừa",
    "đã",
    "trước",
    "chúng",
    "ta",
    "mình",
];

/// `query` without [`TALK_WORDS`], case aside.
fn without_talk_words(query: &str) -> String {
    let talk: Vec<String> = TALK_WORDS.iter().map(|word| search::text(word)).collect();
    search::text(query)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !talk.iter().any(|known| known == word))
        .collect::<Vec<_>>()
        .join(" ")
}
/// A talk note's text: nonblank, at most [`TALK_BYTES`], lines but no
/// other control character.
fn talk_text_is_valid(text: &str) -> bool {
    text.len() <= TALK_BYTES
        && !text.trim().is_empty()
        && !text.chars().any(|c| c.is_control() && c != '\n')
}
/// `text` in at most `room` bytes: the oldest `- ` lines go first, never
/// its first line or its end; nothing when even that does not fit.
fn talk_fitted(text: &str, room: usize) -> Option<String> {
    let mut lines: Vec<&str> = text.lines().collect();
    let size = |lines: &[&str]| lines.iter().map(|line| line.len() + 1).sum::<usize>();
    while size(&lines) > room + 1 {
        let oldest = (1..lines.len().saturating_sub(1))
            .find(|&index| lines[index].trim_start().starts_with("- "))?;
        lines.remove(oldest);
    }
    Some(lines.join("\n"))
}
/// An exchange a forget removed (#7771): its scope and id, and its turn id
/// on the account ([`pai_msgs::history_turn_id`]) under the epoch it was
/// given in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Forgot {
    pub scope: String,
    pub id: u64,
    pub turn: String,
}

/// The settings key of the store's epoch (#7771).
const HISTORY_EPOCH: &str = "history_epoch";

/// The most forgets whose rest waits to be paged at once
/// ([`Days::keep_forgot_rest`]): far past one voice's forgets in flight.
pub const FORGOT_RESTS_KEPT: usize = 8;

/// A new random base for an open store's [`Days::keep_forgot_rest`]
/// tokens (the clock and the process id if `/dev/urandom` can't be read).
fn forgot_rest_base() -> u64 {
    let mut bytes = [0u8; 8];
    match File::open("/dev/urandom").and_then(|mut f| io::Read::read_exact(&mut f, &mut bytes)) {
        Ok(()) => u64::from_be_bytes(bytes),
        Err(_) => {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            nanos ^ (u64::from(std::process::id()) << 32)
        }
    }
}

/// The store's epoch, minted when there is none: a new store, or one made
/// before epochs (no turn was saved under it: both of #7771's switches
/// were off).
fn history_epoch(db: &mut Connection) -> Result<String> {
    let kept: Option<u32> = db
        .query_row(
            "SELECT value FROM settings WHERE key=?1",
            [HISTORY_EPOCH],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(kept) = kept {
        return Ok(format!("{kept:08x}"));
    }
    let tx = db.transaction()?;
    let epoch = mint_history_epoch(&tx)?;
    tx.commit()?;
    Ok(epoch)
}

/// A new random epoch, kept in place of the old in the caller's
/// transaction.
fn mint_history_epoch(tx: &Transaction<'_>) -> Result<String> {
    let mut bytes = [0u8; 4];
    io::Read::read_exact(&mut File::open("/dev/urandom")?, &mut bytes)?;
    let epoch = u32::from_be_bytes(bytes);
    tx.execute(
        "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)",
        params![HISTORY_EPOCH, epoch],
    )?;
    Ok(format!("{epoch:08x}"))
}

/// The exchanges among what is doomed, each by its scope and id, read
/// before [`erase`] (#7771).
fn doomed_exchanges(tx: &Transaction<'_>) -> Result<Vec<(String, u64)>> {
    Ok(tx
        .prepare("SELECT e.person,e.id FROM entries e JOIN doomed d ON d.rid=e.rid WHERE e.kind='exchange' ORDER BY e.person,e.id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn erase(tx: &Transaction<'_>) -> Result<u64> {
    let people: Vec<String> = tx
        .prepare("SELECT DISTINCT person FROM entries WHERE rid IN (SELECT rid FROM doomed)")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for person in people {
        tx.execute(
            "UPDATE people SET generation=generation+1 WHERE person=?",
            [&person],
        )?;
        tx.execute(
            "UPDATE sessions SET note='',ids='[]',invalidated=1 WHERE person=?",
            [&person],
        )?;
        tx.execute("DELETE FROM jobs WHERE person=?", [&person])?;
    }
    // A nightly summary resting on any row going goes with it (#9395);
    // `maintain` retired the rows that only age out first.
    crate::summaries::gone(tx)?;
    tx.execute(
        "DELETE FROM search WHERE rowid IN (SELECT rid FROM doomed)",
        [],
    )?;
    let count = tx.execute(
        "DELETE FROM entries WHERE rid IN (SELECT rid FROM doomed)",
        [],
    )? as u64;
    let remain:u64=tx.query_row("SELECT (SELECT count(*) FROM entries WHERE rid IN (SELECT rid FROM doomed))+(SELECT count(*) FROM search WHERE rowid IN (SELECT rid FROM doomed))",[],|r|r.get(0))?;
    if remain != 0 {
        return Err(Error::new("storage", "the deletion could not be verified"));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The correction pull: the question matches the old plan,
    /// not its later change. Off, only the old line; on, the change just
    /// before it, in search and recall.
    #[test]
    fn correction_pull_puts_a_later_change_before_the_old_line() {
        let now = 1_791_892_800_000;
        for on in [false, true] {
            let dir = std::env::temp_dir().join(format!(
                "lamp-days-correction-pull-{on}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            let options = Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            };
            let mut store = Days::open(options, now).unwrap();
            if on {
                store.enable_correction_pull();
            }
            let reg = Person::new("mai").unwrap();
            let old = store
                .append(
                    &reg,
                    now - 22 * DAY_MS,
                    "Wednesday dinner at the Fox with Reg",
                    "Lovely.",
                    &[],
                )
                .unwrap();
            let change = store
                .append(
                    &reg,
                    now - 21 * DAY_MS,
                    "Reg says Saturday instead",
                    "Noted.",
                    &[],
                )
                .unwrap();
            let ask = Ask {
                query: Some("when is the dinner at the Fox?"),
                day: None,
                limit: 8,
                max_bytes: 4096,
            };
            let search: Vec<u64> = store
                .search(&reg, &ask, false)
                .unwrap()
                .iter()
                .map(|record| record.id)
                .collect();
            let recall: Vec<u64> = store
                .recall(&reg, &ask)
                .unwrap()
                .iter()
                .map(Entry::id)
                .collect();
            if on {
                assert_eq!(search, [change, old], "on");
                assert!(recall.contains(&change), "on: {recall:?}");
            } else {
                assert_eq!(search, [old], "off");
                assert!(!recall.contains(&change), "off: {recall:?}");
            }
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #9813 (the 9 Dec replay, class R3): a change the search already
    /// found, ranked below the line it changes, moves to just before that
    /// line; one ranked above it stays. Off, the index's order. Moving adds
    /// nothing: the same lines, so the limit and bytes still hold.
    #[test]
    fn correction_pull_moves_a_found_change_up_to_its_old_line() {
        let now = 1_791_892_800_000;
        let dir = std::env::temp_dir().join(format!(
            "lamp-days-correction-pull-move-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let reg = Person::new("mai").unwrap();
        let old = store
            .append(
                &reg,
                now - 22 * DAY_MS,
                "Wednesday dinner at the Fox with Reg",
                "Lovely.",
                &[],
            )
            .unwrap();
        let change = store
            .append(
                &reg,
                now - 21 * DAY_MS,
                "Reg says the dinner is Saturday instead",
                "Noted.",
                &[],
            )
            .unwrap();
        for day in [12, 11, 10] {
            store
                .append(
                    &reg,
                    now - day * DAY_MS,
                    "the Fox put a new dinner menu up at the Fox",
                    "Nice.",
                    &[],
                )
                .unwrap();
        }
        let search = |store: &mut Days, query: &str, limit: usize, max_bytes: usize| {
            let ask = Ask {
                query: Some(query),
                day: None,
                limit,
                max_bytes,
            };
            store.search(&reg, &ask, false).unwrap()
        };
        let ids = |records: &[Record]| records.iter().map(|r| r.id).collect::<Vec<_>>();
        let at = |records: &[Record], id: u64| records.iter().position(|r| r.id == id).unwrap();
        // Below: the old line ranks above its change.
        let below = "when is the Wednesday dinner at the Fox?";
        let off = search(&mut store, below, 8, 4096);
        let (old_at, change_at) = (at(&off, old), at(&off, change));
        assert!(old_at < change_at, "the setup: {:?}", ids(&off));
        store.enable_correction_pull();
        let mut want = ids(&off);
        want.remove(change_at);
        want.insert(old_at, change);
        assert_eq!(ids(&search(&mut store, below, 8, 4096)), want, "moved");
        // The limit and bytes: the same lines, so the same cut.
        let room = off.iter().map(Record::bytes).sum::<usize>();
        let on = search(&mut store, below, off.len(), room);
        assert_eq!(ids(&on), want, "limit and bytes");
        // Above: the change already ranks above the old line, as off.
        let above = "is it Saturday instead for dinner with Reg?";
        let on = search(&mut store, above, 8, 4096);
        assert!(at(&on, change) < at(&on, old), "the setup: {:?}", ids(&on));
        store.correction_pull = false;
        assert_eq!(ids(&on), ids(&search(&mut store, above, 8, 4096)), "above");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9813 (RL's P2): a change in `not_ids`, the conversation going on,
    /// is never pulled in: said moments ago, it is not a memory to tell.
    #[test]
    fn correction_pull_never_pulls_the_conversation_going_on() {
        let now = 1_791_892_800_000;
        let dir = std::env::temp_dir().join(format!(
            "lamp-days-correction-pull-not-ids-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        store.enable_correction_pull();
        let reg = Person::new("mai").unwrap();
        let old = store
            .append(
                &reg,
                now - 22 * DAY_MS,
                "Wednesday dinner at the Fox with Reg",
                "Lovely.",
                &[],
            )
            .unwrap();
        let change = store
            .append(
                &reg,
                now - 1_000,
                "Reg says Saturday instead",
                "Noted.",
                &[],
            )
            .unwrap();
        let ask = Ask {
            query: Some("when is the dinner at the Fox?"),
            day: None,
            limit: 8,
            max_bytes: 4096,
        };
        let ids = |store: &mut Days, not_ids: &[u64]| -> Vec<u64> {
            let wider = Wider {
                not_ids,
                ..Wider::default()
            };
            store
                .search_wider(&reg, &ask, false, wider)
                .unwrap()
                .iter()
                .map(|record| record.id)
                .collect()
        };
        assert_eq!(ids(&mut store, &[]), [change, old]);
        assert_eq!(ids(&mut store, &[change]), [old]);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9813 (RL's P2, Rule 7): the pull's read stops at its bound, the
    /// oldest after the found line kept, given newest first; the bound is
    /// small.
    #[test]
    fn correction_pull_scan_stops_at_its_bound() {
        const { assert!(PULL_SCAN_MOST <= 200) };
        let now = 1_791_892_800_000;
        let dir = std::env::temp_dir().join(format!(
            "lamp-days-correction-pull-bound-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let reg = Person::new("mai").unwrap();
        let ids: Vec<u64> = (0..5u64)
            .map(|n| {
                store
                    .append(&reg, now - (10 - n) * DAY_MS, "a line", "Noted.", &[])
                    .unwrap()
            })
            .collect();
        let read = |most: usize| -> Vec<u64> {
            store
                .pull_scan(&reg, now - 11 * DAY_MS, now, &[], most)
                .unwrap()
                .into_iter()
                .map(|(id, _, _)| id)
                .collect()
        };
        assert_eq!(read(3), [ids[2], ids[1], ids[0]]);
        assert_eq!(read(PULL_SCAN_MOST).len(), 5);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #9813 (RL): what the pull adds to a search, on a store of 5,000 of
    /// one person's lines over 30 days (one in ten a change), the same 200
    /// searches off then on. Run by hand:
    /// `cargo test -p pai-memory --lib -- correction_pull_cost --ignored --nocapture`.
    #[test]
    #[ignore]
    fn correction_pull_cost() {
        let now = 1_791_892_800_000;
        let dir = std::env::temp_dir().join(format!(
            "lamp-days-correction-pull-cost-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let mai = Person::new("mai").unwrap();
        let names = [
            "Reg", "Ines", "Tomas", "Priya", "Kofi", "Lena", "Arlo", "Nadia",
        ];
        let things = [
            "dinner",
            "football",
            "dentist",
            "train",
            "concert",
            "garden",
            "yoga",
            "book club",
        ];
        let days = ["Monday", "Wednesday", "Friday", "Saturday", "Sunday"];
        let lines = 5_000u64;
        for n in 0..lines {
            let (name, thing, day) = (
                names[n as usize % names.len()],
                things[(n / 3) as usize % things.len()],
                days[(n / 7) as usize % days.len()],
            );
            let heard = if n % 10 == 9 {
                format!("{name} says the {thing} is {day} instead")
            } else {
                format!("{thing} with {name} on {day}, line {n}")
            };
            let at = now - 30 * DAY_MS + n * (29 * DAY_MS / lines);
            store.append(&mai, at, &heard, "Okay.", &[]).unwrap();
        }
        let asks: Vec<String> = (0..200)
            .map(|n| {
                format!(
                    "when is the {} with {}?",
                    things[n % things.len()],
                    names[(n / 2) % names.len()]
                )
            })
            .collect();
        let time = |store: &mut Days| -> (u128, u128) {
            let mut took: Vec<u128> = asks
                .iter()
                .map(|query| {
                    let ask = Ask {
                        query: Some(query),
                        day: None,
                        limit: 10,
                        max_bytes: 4096,
                    };
                    let started = std::time::Instant::now();
                    store.search(&mai, &ask, false).unwrap();
                    started.elapsed().as_micros()
                })
                .collect();
            took.sort_unstable();
            (took[took.len() / 2], took[took.len() * 9 / 10])
        };
        let off = time(&mut store);
        store.enable_correction_pull();
        let on = time(&mut store);
        eprintln!(
            "correction pull cost, 5000 lines, 200 searches: off p50 {} us p90 {} us; on p50 {} us p90 {} us",
            off.0, off.1, on.0, on.1
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #844: retention counts New York's local days, as the journal store
    /// does, across both of its 2026 clock changes, kept a day: Oct 31's
    /// exchange stays at 23:30 on Nov 1 (a 25-hour day), and Mar 7's goes
    /// at 00:30 on Mar 9 (after a 23-hour day). The same when it is opened
    /// again then, which maintains at once.
    #[test]
    fn retention_counts_local_days_across_both_clock_changes() {
        for (name, at, now, kept) in [
            ("autumn", 1_793_462_400_000, 1_793_593_800_000, 1),
            ("spring", 1_772_902_800_000, 1_773_030_600_000, 0),
        ] {
            let dir =
                std::env::temp_dir().join(format!("lamp-days-dst-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let options = || Options {
                dir: dir.clone(),
                keep_days: 1,
                local: LocalTime::zone("America/New_York").unwrap(),
            };
            let everyone = Person::everyone();
            let mut store = Days::open(options(), at).unwrap();
            store.append(&everyone, at, "here", "yes", &[]).unwrap();
            store.maintain(now).unwrap();
            let exchanges = |store: &Days| store.status(Some(&everyone)).unwrap()[0].exchanges;
            assert_eq!(exchanges(&store), kept, "{name}");
            drop(store);
            let reopened = Days::open(options(), now).unwrap();
            assert_eq!(exchanges(&reopened), kept, "{name}, reopened");
            drop(reopened);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// `next_said` and `changed_by` (the voice's the told next lines,
    /// #10404 pre-review P3-1): the asker's own active lines only, though
    /// another person said more lines in between and after, and a change
    /// is read only up to 30 days after the line.
    #[test]
    fn a_next_line_and_a_change_are_the_askers_own_active_lines() {
        let dir = std::env::temp_dir().join(format!("lamp-days-follow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let options = Options {
            dir: dir.clone(),
            keep_days: 60,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let asker = Person::new("mai").unwrap();
        let other = Person::new("reg").unwrap();
        const MINUTE: u64 = 60_000;
        let start = now - 50 * DAY_MS;
        let curry = store
            .append(
                &asker,
                start,
                "I'm planning to cook her a mango curry",
                "Yum.",
                &[],
            )
            .unwrap();
        // Their own line just after it, no longer active.
        let gone = store
            .append(
                &asker,
                start + MINUTE,
                "the curry needs coconut",
                "Ok.",
                &[],
            )
            .unwrap();
        store
            .db
            .execute(
                "UPDATE entries SET active=0 WHERE person=?1 AND id=?2",
                params![asker.as_str(), gone],
            )
            .unwrap();
        // Another person says more lines meanwhile, ids of their own.
        for n in 1..=3 {
            store
                .append(
                    &other,
                    start + n * MINUTE,
                    &format!("the kettle broke again {n}"),
                    "Oh.",
                    &[],
                )
                .unwrap();
        }
        let next = store
            .append(
                &asker,
                start + 4 * MINUTE,
                "she loves anything with mango",
                "Nice.",
                &[],
            )
            .unwrap();
        assert_eq!(
            store
                .next_said(&asker, curry, start, 5 * MINUTE)
                .unwrap()
                .map(|r| r.id),
            Some(next)
        );
        store
            .db
            .execute(
                "UPDATE entries SET active=0 WHERE person=?1 AND id=?2",
                params![asker.as_str(), next],
            )
            .unwrap();
        assert_eq!(
            store
                .next_said(&asker, curry, start, 5 * MINUTE)
                .unwrap()
                .map(|r| r.id),
            None
        );
        let change = store
            .append(
                &asker,
                start + 2 * DAY_MS,
                "scratch the curry, I've booked a pottery class instead",
                "Fun.",
                &[],
            )
            .unwrap();
        for n in 1..=4 {
            store
                .append(
                    &other,
                    start + 3 * DAY_MS + n * MINUTE,
                    &format!("scratch the curry, the mango was off {n}"),
                    "Oh.",
                    &[],
                )
                .unwrap();
        }
        // Said 31 days after the line: past the 30 the scan reads.
        store
            .append(
                &asker,
                start + 31 * DAY_MS,
                "scratch the curry, we're eating out instead",
                "Okay.",
                &[],
            )
            .unwrap();
        let heard = "I'm planning to cook her a mango curry";
        assert_eq!(
            store
                .changed_by(&asker, curry, start, heard)
                .unwrap()
                .map(|r| r.id),
            Some(change)
        );
        store
            .db
            .execute(
                "UPDATE entries SET active=0 WHERE person=?1 AND id=?2",
                params![asker.as_str(), change],
            )
            .unwrap();
        assert_eq!(
            store
                .changed_by(&asker, curry, start, heard)
                .unwrap()
                .map(|r| r.id),
            None
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #2176: a kept thing no longer active (replaced) is not what `once`
    /// finds; the same text is kept anew.
    #[test]
    fn a_remember_once_passes_over_a_kept_thing_no_longer_active() {
        let dir = std::env::temp_dir().join(format!("lamp-days-once-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let everyone = Person::everyone();
        let first = store.remember_once_from(&everyone, now, "coffee black", &[], true);
        assert_eq!(first.unwrap(), (1, false));
        let again = store.remember_once_from(&everyone, now, "Coffee black!", &[], true);
        assert_eq!(again.unwrap(), (1, true));
        store
            .db
            .execute("UPDATE entries SET active=0 WHERE id=1", [])
            .unwrap();
        let anew = store.remember_once_from(&everyone, now, "coffee black", &[], true);
        assert_eq!(anew.unwrap(), (2, false));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// C81 on stock 10538 (lamp-06c1, 6 Nov, S8 req 316/324): "my gym
    /// locker code is four four one" was kept as "The gym locker code is
    /// 441." and, said again, sent as "My gym locker code is 441.": `once`
    /// missed it and a second entry was kept, so "last said" never moved. In
    /// a person's own scope "my" and "the" at the start name the same thing
    /// of theirs. In the room's, "my" is whoever said it, so it stays apart;
    /// and a different word after the start is a different thing.
    #[test]
    fn a_remember_once_in_their_scope_finds_my_and_the_alike() {
        let dir = std::env::temp_dir().join(format!("lamp-days-once-my-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let olivia = Person::new("p-b2471d941bf88836").unwrap();
        let (gym, existing) = store
            .remember_once_from(&olivia, now, "The gym locker code is 441.", &[], true)
            .unwrap();
        assert!(!existing);
        let again = store.remember_once_from(&olivia, now, "My gym locker code is 441.", &[], true);
        assert_eq!(again.unwrap(), (gym, true), "the same kept thing");
        let other = store
            .remember_once_from(&olivia, now, "My bike lock code is 441.", &[], true)
            .unwrap();
        assert!(!other.1, "another thing");
        let everyone = Person::everyone();
        let (room, _) = store
            .remember_once_from(&everyone, now, "The wifi is Kestrel-7", &[], true)
            .unwrap();
        let mine = store.remember_once_from(&everyone, now, "My wifi is Kestrel-7", &[], true);
        assert_ne!(mine.unwrap(), (room, true), "the room's my is apart");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// C81: number words and digits are the same words to `once`, word by
    /// word: a run of single digits is one number, other words keep theirs.
    #[test]
    fn once_text_reads_number_words_as_digits() {
        let olivia = Person::new("p-b2471d941bf88836").unwrap();
        let everyone = Person::everyone();
        for person in [&olivia, &everyone] {
            let same = |a: &str, b: &str| once_text(person, a) == once_text(person, b);
            assert!(same(
                "gym locker code is four four one",
                "gym locker code is 441"
            ));
            assert!(same("gym locker code is 4 4 1.", "Gym locker code is 441"));
            assert!(same("code is four, four, one", "code is 441"));
            assert!(!same(
                "gym locker code is four four one",
                "gym locker code is 442"
            ));
            assert!(!same("code is four forty one", "code is 441"));
            assert!(same("One more thing", "1 more thing"));
            assert!(!same("one more thing", "more thing"));
            assert!(!same("one more thing", "two more things"));
        }
        assert_eq!(
            once_text(&olivia, "Someone often hums a tone, oh well"),
            "someone often hums a tone, oh well"
        );
        assert_eq!(once_text(&olivia, "one more thing"), "1 more thing");
        assert_eq!(
            once_text(&olivia, "Room 12 is on floor 3 4"),
            "room 12 is on floor 34"
        );
    }

    /// C81 on stock 12226 (lamp-06c1, 12 Nov, run-1447 req 34/37): "They
    /// said: my gym locker code is four four one." kept as heard, then "My
    /// gym locker code is 441." kept again as a second id. `once` finds it
    /// now, and a correction in those words restates it; 442 is another.
    #[test]
    fn a_remember_once_finds_number_words_said_as_digits() {
        let dir = std::env::temp_dir().join(format!("lamp-days-once-num-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let olivia = Person::new("p-b2471d941bf88836").unwrap();
        let heard = "They said: my gym locker code is four four one.";
        let (gym, existing) = store
            .remember_once_from(&olivia, now, heard, &[], true)
            .unwrap();
        assert!(!existing);
        let again = store.remember_once_from(&olivia, now, "My gym locker code is 441.", &[], true);
        assert_eq!(again.unwrap(), (gym, true), "the same kept thing");
        let restated = store.restates(&olivia, now, "Gym locker code is 441.", gym, &[gym]);
        assert!(restated.unwrap(), "a correction in its words says it again");
        let other = store
            .remember_once_from(&olivia, now, "My gym locker code is 442.", &[], true)
            .unwrap();
        assert!(!other.1, "another number is another thing");
        assert_eq!(store.record(&olivia, gym).unwrap().unwrap().text, heard);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #2176: a remember `once` that finds the kept thing links the new
    /// conversation's exchanges to it, so forgetting it removes both.
    #[test]
    fn a_remember_once_links_its_sources_to_the_kept_thing_it_finds() {
        let dir = std::env::temp_dir().join(format!("lamp-days-once-src-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let options = Options {
            dir: dir.clone(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        };
        let mut store = Days::open(options, now).unwrap();
        let mai = Person::new("p-0123456789abcdef").unwrap();
        let a = store
            .append(&mai, now, "I take coffee black", "noted", &[])
            .unwrap();
        let b = store
            .append(&mai, now, "coffee black, remember", "sure", &[])
            .unwrap();
        let other = store.append(&mai, now, "nice day", "it is", &[]).unwrap();
        let (k, existing) = store
            .remember_once_from(&mai, now, "coffee black", &[a], true)
            .unwrap();
        assert!(!existing);
        let again = store.remember_once_from(&mai, now, "Coffee black.", &[b], true);
        assert_eq!(again.unwrap(), (k, true));
        assert_eq!(
            store.record(&mai, k).unwrap().unwrap().source_ids,
            vec![a, b]
        );
        // A source that isn't the person's exchange is refused, nothing linked.
        assert!(
            store
                .remember_once_from(&mai, now, "coffee black", &[k], true)
                .is_err()
        );
        assert_eq!(store.kept(&mai, 16384).unwrap().len(), 1);
        store.forget(&mai, k).unwrap();
        for id in [k, a, b] {
            assert!(store.record(&mai, id).unwrap().is_none(), "{id}");
        }
        assert!(store.record(&mai, other).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// lamp-06c1, 26 Oct (75 exchanges went with one allergy): a targeted
    /// forget takes every exchange of theirs that carries the fact's words,
    /// linked to it or not, and none that was only shown it (the first
    /// builder's condition on #3504, both ways).
    #[test]
    fn targeted_forget_keeps_unrelated_exchanges_shown_the_fact() {
        let dir =
            std::env::temp_dir().join(format!("lamp-days-selective-forget-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let mut store = Days::open(
            Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            now,
        )
        .unwrap();
        let person = Person::new("p-0123456789abcdef").unwrap();
        let evidence = store
            .append(
                &person,
                now,
                "I am allergic to peanuts",
                "I will remember",
                &[],
            )
            .unwrap();
        let allergy = store
            .remember_from(&person, now, "allergic to peanuts", &[evidence])
            .unwrap();
        let weather = store
            .append(
                &person,
                now + 1,
                "Will it rain tomorrow?",
                "Sunny skies",
                &[allergy],
            )
            .unwrap();
        let related = store
            .append(
                &person,
                now + 2,
                "Can I eat peanuts?",
                "Avoid peanuts because of your allergy",
                &[allergy],
            )
            .unwrap();
        let later_weather = store
            .append(&person, now + 3, "What about Friday?", "Cloudy", &[related])
            .unwrap();
        let allergy_reply = store
            .append(&person, now + 4, "Do I have an allergy?", "Yes", &[allergy])
            .unwrap();
        // Never linked to the fact, but a copy of it all the same; and one
        // with only some of its words, never linked, stays.
        let unlinked = store
            .append(
                &person,
                now + 5,
                "Remember I'm allergic to peanuts",
                "Noted",
                &[],
            )
            .unwrap();
        let some_words = store
            .append(
                &person,
                now + 6,
                "I bought peanuts for the party",
                "Nice",
                &[],
            )
            .unwrap();
        let unlinked_weather = store
            .append(&person, now + 7, "Is it windy?", "A little", &[])
            .unwrap();
        let unrelated = store.remember(&person, now, "likes jazz").unwrap();
        assert_eq!(store.forget(&person, allergy).unwrap(), 5);
        for id in [evidence, allergy, related, allergy_reply, unlinked] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        for id in [
            weather,
            later_weather,
            unlinked_weather,
            some_words,
            unrelated,
        ] {
            assert!(store.record(&person, id).unwrap().is_some(), "{id}");
        }
        // What a search for the fact still finds shares one of its words at
        // most, and is no copy of it.
        let found = store
            .search(
                &person,
                &Ask {
                    query: Some("allergic peanuts"),
                    day: None,
                    limit: 8,
                    max_bytes: 4096,
                },
                false,
            )
            .unwrap();
        assert_eq!(
            found.iter().map(|record| record.id).collect::<Vec<_>>(),
            [some_words]
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    fn scratch(name: &str) -> (std::path::PathBuf, Days, Person, u64) {
        let dir = std::env::temp_dir().join(format!("lamp-days-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let store = Days::open(
            Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            now,
        )
        .unwrap();
        (dir, store, Person::new("p-0123456789abcdef").unwrap(), now)
    }

    /// A record's source ids are read from its own `sources` rows, never by
    /// walking every line of its scope ([`RECORD_SOURCE_IDS_SQL`]); and
    /// still only its own scope's parents, in id order.
    #[test]
    fn a_records_sources_are_read_from_its_own_rows_not_its_whole_scope() {
        let (dir, mut store, person, now) = scratch("source-ids");
        let plan: Vec<String> = store
            .db
            .prepare(&format!("EXPLAIN QUERY PLAN {RECORD_SOURCE_IDS_SQL}"))
            .unwrap()
            .query_map(params![person.as_str(), 1], |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            plan.iter().all(|step| !step.contains("(person=?)")),
            "{plan:?}"
        );
        assert!(
            plan.iter()
                .any(|step| step.starts_with("SEARCH p USING INTEGER PRIMARY KEY")),
            "{plan:?}"
        );
        let tea = store.append(&person, now, "tea", "mint", &[]).unwrap();
        let coffee = store
            .append(&person, now + 1, "coffee", "black", &[])
            .unwrap();
        let line = store
            .append(&person, now + 2, "drinks", "both", &[coffee, tea])
            .unwrap();
        // A parent in another scope (a keeper's link, `append_keeper`) is
        // not this scope's source.
        let room = Person::new(Person::EVERYONE).unwrap();
        let other = store.append(&room, now, "tea", "mint", &[]).unwrap();
        store
            .db
            .execute(
                "INSERT INTO sources(child,parent) SELECT c.rid,p.rid FROM entries c, entries p WHERE c.person=?1 AND c.id=?2 AND p.person=?3 AND p.id=?4",
                params![person.as_str(), line, room.as_str(), other],
            )
            .unwrap();
        assert_eq!(
            store.record(&person, line).unwrap().unwrap().source_ids,
            [tea, coffee]
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #10078's row, 13 Dec: one proposal superseding an observation of
    /// another category refused the whole job, so nothing of that talk was
    /// kept. Now only that link goes: both proposals are kept, the old
    /// observation stays current, and the dropped links are counted.
    #[test]
    fn a_supersede_across_categories_drops_only_the_link() {
        let (dir, mut store, person, now) = scratch("supersede-across");
        let proposal = |text: &str, category, source, supersedes| tidy::Proposal {
            text: text.into(),
            category,
            source_ids: vec![source],
            supersedes,
            on: None,
            replaces: None,
        };
        let first = store
            .append(
                &person,
                now - 2,
                "I will drink green tea every morning",
                "Nice",
                &[],
            )
            .unwrap();
        let job = store.conversation_end(&person, "first", &[first]).unwrap();
        let old = store
            .tidy_apply(
                &person,
                &job.job,
                &tidy::Output {
                    observations: vec![proposal(
                        "Will drink green tea every morning",
                        tidy::Category::Promise,
                        first,
                        None,
                    )],
                },
            )
            .unwrap()[0];
        let second = store
            .append(
                &person,
                now - 1,
                "I gave up green tea, mint tea for me now, and I cycle to work",
                "Got it",
                &[],
            )
            .unwrap();
        let job = store
            .conversation_end(&person, "second", &[second])
            .unwrap();
        assert!(job.previous.iter().any(|previous| previous.id == old));
        let mut output = tidy::Output {
            observations: vec![
                proposal(
                    "Drinks mint tea now",
                    tidy::Category::Preference,
                    second,
                    Some(old),
                ),
                proposal("Cycles to work", tidy::Category::Thread, second, None),
            ],
        };
        assert_eq!(tidy::unlink_other_categories(&job, &mut output.clone()), 1);
        let kept = store.tidy_apply(&person, &job.job, &output).unwrap();
        assert_eq!(kept.len(), 2, "{kept:?}");
        let old_row = read_record(&store.db, &person, old).unwrap().unwrap();
        assert!(old_row.active, "the old observation stays current");
        let mint = read_record(&store.db, &person, kept[0]).unwrap().unwrap();
        assert_eq!(mint.supersedes, None);
        // Any other bad supersession still refuses the job.
        output.observations[0].supersedes = Some(9_999);
        let job = store.conversation_end(&person, "third", &[second]).unwrap();
        assert!(store.tidy_apply(&person, &job.job, &output).is_err());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A forget without `selective` (an older voice, or one with
    /// the used-sources link) is as before: a linked follow-up without the
    /// fact's words goes, an unlinked copy stays. With it, the other way.
    #[test]
    fn without_selective_a_forget_is_as_before() {
        for selective in [false, true] {
            let (dir, mut store, person, now) = scratch(&format!("selective-{selective}"));
            let teal = store
                .remember(&person, now, "My favourite colour is teal")
                .unwrap();
            let follow_up = store
                .append(
                    &person,
                    now + 1,
                    "why do I like it?",
                    "It reminds you of the sea",
                    &[teal],
                )
                .unwrap();
            let copy = store
                .append(
                    &person,
                    now + 2,
                    "my favourite colour is teal",
                    "Noted",
                    &[],
                )
                .unwrap();
            store.forget_linked(&person, teal, selective).unwrap();
            assert_eq!(store.record(&person, copy).unwrap().is_none(), selective);
            assert_eq!(
                store.record(&person, follow_up).unwrap().is_none(),
                !selective
            );
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// Reviewer-two, 03:15 on #3613: (a) a wordless row that stays does not
    /// stop the walk, so "avoid peanuts" linked through it goes; (b) a copy
    /// of the newer version goes on its own words, without the older's; (c)
    /// a fact with no distinctive word still takes its literal copies.
    #[test]
    fn the_walk_goes_through_rows_that_stay_and_copies_match_one_version() {
        let (dir, mut store, person, now) = scratch("selective-walk");
        let allergy = store.remember(&person, now, "allergic to peanuts").unwrap();
        let bridge = store
            .append(&person, now + 1, "What's the weather?", "Sunny", &[allergy])
            .unwrap();
        let avoid = store
            .append(
                &person,
                now + 2,
                "Can I have that?",
                "Avoid peanuts",
                &[bridge],
            )
            .unwrap();
        store.forget(&person, allergy).unwrap();
        assert!(store.record(&person, bridge).unwrap().is_some());
        assert!(store.record(&person, avoid).unwrap().is_none());

        let teal = store
            .remember(&person, now, "My favourite colour is teal")
            .unwrap();
        let violet = store
            .remember_replacing(
                &person,
                now + 3,
                "My favourite colour is violet",
                &[],
                teal,
                &[teal],
            )
            .unwrap();
        let copy = store
            .append(&person, now + 4, "favourite colour violet", "Noted", &[])
            .unwrap();
        store.forget(&person, violet).unwrap();
        assert!(store.record(&person, copy).unwrap().is_none());

        let ok = store.remember(&person, now, "it is so").unwrap();
        let literal = store
            .append(&person, now + 5, "Remember: it is so!", "Fine", &[])
            .unwrap();
        let other = store.append(&person, now + 6, "is it?", "So", &[]).unwrap();
        store.forget(&person, ok).unwrap();
        assert!(store.record(&person, literal).unwrap().is_none());
        assert!(store.record(&person, other).unwrap().is_some());

        // A two-letter value (Reviewer-two, 04:50 on #3613): its exact
        // copy goes; a line that only has it in a longer word, or among
        // other words, stays.
        let short = store.remember(&person, now, "B2").unwrap();
        let copy = store.append(&person, now + 7, "b2", "Noted", &[]).unwrap();
        let longer = store.append(&person, now + 8, "B22", "Noted", &[]).unwrap();
        let among = store
            .append(&person, now + 9, "Seat B2 is free", "Okay", &[])
            .unwrap();
        let unrelated = store.append(&person, now + 10, "Hello", "Hi", &[]).unwrap();
        store.forget(&person, short).unwrap();
        assert!(store.record(&person, copy).unwrap().is_none());
        for id in [longer, among, unrelated] {
            assert!(store.record(&person, id).unwrap().is_some(), "{id}");
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #8031 (lamp-06c1, 20 Nov): forgetting a kept "Stop." by id took 28
    /// rows, four of them other things the person kept. A forget with no
    /// distinctive word takes it, its literal copies and the exchange it
    /// came from (with the versions it replaced), and no other kept thing:
    /// not one from the same exchange, one from an exchange shown it, one
    /// an observation the walk once reached replaced, or that one's older
    /// version. A worded forget, and forget everything, are as before.
    #[test]
    fn a_wordless_forget_takes_no_other_kept_thing() {
        let (dir, mut store, person, now) = scratch("wordless-kept");
        let said = store
            .append(&person, now, "Lamp, stop.", "Okay", &[])
            .unwrap();
        let stop = store.remember_from(&person, now, "Stop.", &[said]).unwrap();
        let same_exchange = store
            .remember_from(&person, now, "Stop the water nudges", &[said])
            .unwrap();
        let shown = store
            .append(
                &person,
                now + 1,
                "Remind me to drink water",
                "Sure",
                &[stop],
            )
            .unwrap();
        let from_shown = store
            .remember_from(&person, now + 1, "No more water nudges today", &[shown])
            .unwrap();
        let older = store
            .remember(&person, now + 2, "Nudges stop at noon")
            .unwrap();
        let replaced = store
            .remember_replacing(
                &person,
                now + 3,
                "Nudges stop after lunch",
                &[],
                older,
                &[older],
            )
            .unwrap();
        ensure_person(&store.db, &person).unwrap();
        let observation = next_id(&store.db, &person).unwrap();
        insert_record(
            &store.db,
            &Record {
                id: observation,
                person: person.as_str().into(),
                kind: "observation".into(),
                at_unix_ms: now + 4,
                heard: String::new(),
                said: String::new(),
                text: "Wants quiet after lunch.".into(),
                category: Some(tidy::Category::Thread),
                source_ids: vec![shown],
                supersedes: Some(replaced),
                active: true,
            },
            &store.local,
            store.now,
        )
        .unwrap();
        let copy = store.append(&person, now + 5, "stop", "Okay", &[]).unwrap();
        store.forget(&person, stop).unwrap();
        for id in [stop, said, copy] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        let kept = [same_exchange, from_shown, replaced, older];
        for id in kept.into_iter().chain([shown, observation]) {
            assert!(store.record(&person, id).unwrap().is_some(), "{id}");
        }

        // A worded forget still takes its versions, as before.
        let teal = store
            .remember(&person, now, "Favourite colour teal")
            .unwrap();
        let violet = store
            .remember_replacing(
                &person,
                now + 8,
                "Favourite colour violet",
                &[],
                teal,
                &[teal],
            )
            .unwrap();
        store.forget(&person, violet).unwrap();
        assert!(store.record(&person, teal).unwrap().is_none());

        // Forget everything still takes every kept thing.
        store.forget_all(Some(&person)).unwrap();
        for id in kept {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The first builder's HOLD on #8033: a version is the same kept thing
    /// at an earlier time, so a wordless forget of "Stop!", which replaced
    /// "Stop", leaves neither, current or not; a kept thing outside the
    /// chain stays.
    #[test]
    fn a_wordless_forget_takes_the_versions_it_replaced() {
        let (dir, mut store, person, now) = scratch("wordless-versions");
        let other = store
            .remember(&person, now, "Stop the water nudges")
            .unwrap();
        let first = store.remember(&person, now + 1, "Stop").unwrap();
        let again = store
            .remember_replacing(&person, now + 2, "Stop!", &[], first, &[first])
            .unwrap();
        store.forget(&person, again).unwrap();
        for id in [again, first] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        let kept: Vec<u64> = store
            .kept(&person, 16384)
            .unwrap()
            .iter()
            .map(|kept| kept.id)
            .collect();
        assert_eq!(kept, [other]);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The Reviewer-lead's P2 on #8033, a kept thing a tidy observation
    /// corrected (finding N11: kept "Locker is 440", observation "Locker is
    /// 441"). A named row's own replaced versions go, of any kind: forgetting
    /// the observation takes 440. A kept thing reached only as the version
    /// of an unnamed walked row stays, hidden, never current again: a
    /// worded forget whose walk takes the observation leaves 440 inactive.
    #[test]
    fn a_kept_thing_an_observation_corrected_goes_only_with_the_named_row() {
        fn corrected(store: &mut Days, person: &Person, now: u64) -> (u64, u64, u64) {
            let said = store.remember(person, now, "My locker is 441").unwrap();
            let old = store.remember(person, now, "Locker is 440").unwrap();
            let shown = store
                .append(person, now + 1, "Which locker?", "441", &[said])
                .unwrap();
            ensure_person(&store.db, person).unwrap();
            let observation = next_id(&store.db, person).unwrap();
            insert_record(
                &store.db,
                &Record {
                    id: observation,
                    person: person.as_str().into(),
                    kind: "observation".into(),
                    at_unix_ms: now + 2,
                    heard: String::new(),
                    said: String::new(),
                    text: "Locker is 441.".into(),
                    category: Some(tidy::Category::Thread),
                    source_ids: vec![shown],
                    supersedes: Some(old),
                    active: true,
                },
                &store.local,
                store.now,
            )
            .unwrap();
            store
                .db
                .execute(
                    "UPDATE entries SET active=0 WHERE person=?1 AND id=?2",
                    params![person.as_str(), old],
                )
                .unwrap();
            (said, old, observation)
        }
        let (dir, mut store, person, now) = scratch("observation-corrected");
        let (_, old, observation) = corrected(&mut store, &person, now);
        store.forget(&person, observation).unwrap();
        for id in [observation, old] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        drop(store);
        fs::remove_dir_all(&dir).unwrap();

        let (dir, mut store, person, now) = scratch("observation-walked");
        let (said, old, observation) = corrected(&mut store, &person, now);
        store.forget(&person, said).unwrap();
        for id in [said, observation] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        assert!(!store.record(&person, old).unwrap().unwrap().active);
        assert!(
            store
                .kept(&person, 16384)
                .unwrap()
                .iter()
                .all(|kept| kept.id != old)
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// C136 (lamp-06c1, 12 Nov): forgetting "Wants the light a little
    /// warmer." took five calendar asks and a story line linked to it,
    /// each only sharing the observation writer's opening "Wants". An
    /// opening verb is no word of the fact: the linked rows with the fact's
    /// own words, and its copies, still go.
    #[test]
    fn a_forget_takes_no_linked_observation_on_an_opening_verb_alone() {
        let (dir, mut store, person, now) = scratch("selective-openers");
        fn observe(store: &Days, person: &Person, at: u64, text: &str, sources: &[u64]) -> u64 {
            ensure_person(&store.db, person).unwrap();
            let id = next_id(&store.db, person).unwrap();
            insert_record(
                &store.db,
                &Record {
                    id,
                    person: person.as_str().into(),
                    kind: "observation".into(),
                    at_unix_ms: at,
                    heard: String::new(),
                    said: String::new(),
                    text: text.into(),
                    category: Some(tidy::Category::Thread),
                    source_ids: sources.to_vec(),
                    supersedes: None,
                    active: true,
                },
                &store.local,
                store.now,
            )
            .unwrap();
            id
        }
        let light = observe(
            &store,
            &person,
            now,
            "Wants the light a little warmer.",
            &[],
        );
        let shown = store
            .append(&person, now + 1, "Add an event at 10PM", "Done", &[light])
            .unwrap();
        let event = observe(
            &store,
            &person,
            now + 2,
            "Wants an event 'x' at 10PM.",
            &[shown],
        );
        let story = observe(
            &store,
            &person,
            now + 3,
            "Wants a long story at bedtime.",
            &[shown],
        );
        let asked = observe(
            &store,
            &person,
            now + 4,
            "Asked the lamp to remind them at 9PM.",
            &[shown],
        );
        let linked = observe(
            &store,
            &person,
            now + 5,
            "Likes the light dim at night.",
            &[shown],
        );
        let copy = observe(
            &store,
            &person,
            now + 6,
            "Wants the light a little warmer.",
            &[],
        );
        store.forget(&person, light).unwrap();
        for id in [light, linked, copy] {
            assert!(store.record(&person, id).unwrap().is_none(), "{id}");
        }
        for id in [shown, event, story, asked] {
            assert!(store.record(&person, id).unwrap().is_some(), "{id}");
        }

        // A fact of nothing but an opening verb keeps the walk on it, as
        // before: no wider.
        let bare = store
            .append(&person, now + 7, "I want it", "Sure", &[])
            .unwrap();
        let wants = store.remember(&person, now + 8, "Wants it").unwrap();
        let after = store
            .append(&person, now + 9, "Do you still want it?", "Yes", &[wants])
            .unwrap();
        let other = store
            .append(&person, now + 10, "Is it late?", "A little", &[wants])
            .unwrap();
        store.forget(&person, wants).unwrap();
        assert!(store.record(&person, after).unwrap().is_none());
        assert!(store.record(&person, other).unwrap().is_some());
        assert!(store.record(&person, bare).unwrap().is_none());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #2176 (5a): the room's exchange and kept thing become A's, with the
    /// link between them, their search rows, and an exchange derived only
    /// from them; one also derived from something staying stays, its link
    /// kept. Targeted forgetting keeps the mixed line whose words do not
    /// expose the named fact. Another person's ids,
    /// an inactive one, or any refused id move nothing.
    #[test]
    fn the_rooms_early_words_are_adopted_whole_and_nothing_else_is() {
        let dir = std::env::temp_dir().join(format!("lamp-days-adopt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = 1_791_892_800_000;
        let mut store = Days::open(
            Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            now,
        )
        .unwrap();
        let room = Person::everyone();
        let a = Person::new("p-a").unwrap();
        let b = Person::new("p-b").unwrap();
        let older = store
            .remember(&room, now, "the room's older thing")
            .unwrap();
        assert_eq!(
            store.append(&a, now, "theirs before", "yes", &[]).unwrap(),
            1
        );
        assert_eq!(store.append(&a, now, "and again", "yes", &[]).unwrap(), 2);
        let said = store
            .append(&room, now, "my sister marries in june", "lovely", &[])
            .unwrap();
        let kept = store
            .remember_from(&room, now, "sister marries in june", &[said])
            .unwrap();
        let derived = store
            .append(&room, now, "about june", "noted", &[kept])
            .unwrap();
        let mixed = store
            .append(&room, now, "both", "ok", &[kept, older])
            .unwrap();
        let mut bs = 0;
        for _ in 0..10 {
            bs = store.append(&b, now, "b's own", "fine", &[]).unwrap();
        }
        let inactive = store.append(&room, now, "gone quiet", "ok", &[]).unwrap();
        store
            .db
            .execute(
                "UPDATE entries SET active=0 WHERE person='everyone' AND id=?",
                [inactive],
            )
            .unwrap();
        // A follow-up row on what moves goes with it; one on what stays,
        // stays the room's.
        let follow_up = |store: &Days, rid_of: u64| {
            store
                .db
                .execute(
                    "INSERT INTO follow_ups(rid,person,asked_unix_ms) SELECT rid,'everyone',?2 FROM entries WHERE person='everyone' AND id=?1",
                    params![rid_of, now],
                )
                .unwrap()
        };
        assert_eq!(follow_up(&store, derived), 1);
        assert_eq!(follow_up(&store, mixed), 1);
        let followed = |store: &Days, who: &str| -> u64 {
            store
                .db
                .query_row(
                    "SELECT count(*) FROM follow_ups WHERE person=?",
                    [who],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let generation = super::generation(&store.db, &room).unwrap();
        for (ids, why) in [
            (vec![said, 999], "an id the room hasn't"),
            (vec![said, bs], "an id only another has"),
            (vec![said, inactive], "an inactive one"),
            (vec![said, said], "twice"),
            (vec![], "none"),
        ] {
            assert_eq!(
                store.adopt(&room, &a, &ids).unwrap_err().code,
                "bad_request",
                "{why}"
            );
        }
        assert_eq!(store.adopt(&b, &a, &[bs]).unwrap_err().code, "bad_person");
        assert_eq!(
            store.adopt(&room, &room, &[said]).unwrap_err().code,
            "bad_person"
        );
        assert_eq!(
            store
                .adopt(&room, &a.rules().unwrap(), &[said])
                .unwrap_err()
                .code,
            "bad_person"
        );
        assert!(
            store.record(&room, said).unwrap().is_some(),
            "nothing moved"
        );
        assert_eq!(super::generation(&store.db, &room).unwrap(), generation);

        assert_eq!(followed(&store, "everyone"), 2, "nothing moved");
        let moved = store.adopt(&room, &a, &[said, kept]).unwrap();
        assert_eq!(moved, [(said, 3), (kept, 4), (derived, 5)]);
        assert_eq!(
            (followed(&store, "everyone"), followed(&store, "p-a")),
            (1, 1)
        );
        for id in [said, kept, derived] {
            assert!(store.record(&room, id).unwrap().is_none(), "{id}");
        }
        let theirs = store.record(&a, 4).unwrap().unwrap();
        assert_eq!((theirs.kind.as_str(), theirs.source_ids), ("kept", vec![3]));
        assert_eq!(store.record(&a, 5).unwrap().unwrap().source_ids, [4]);
        let ask = Ask {
            query: Some("june sister"),
            day: None,
            limit: 8,
            max_bytes: 4096,
        };
        let found = |store: &mut Days, who: &Person| -> Vec<u64> {
            let mut ids: Vec<u64> = store
                .search(who, &ask, false)
                .unwrap()
                .iter()
                .map(|r| r.id)
                .collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(found(&mut store, &a), [3, 4, 5]);
        assert!(found(&mut store, &room).is_empty());
        assert_eq!(
            store.kept(&a, 4096).unwrap()[0].text,
            "sister marries in june"
        );
        // The room's generation moved on, as for anything of it gone.
        assert_eq!(super::generation(&store.db, &room).unwrap(), generation + 1);
        // Still the room's, still linked: its words do not expose this fact.
        assert!(store.record(&room, mixed).unwrap().is_some());
        assert_eq!(
            store.adopt(&room, &a, &[derived]).unwrap_err().code,
            "bad_request"
        );
        assert_eq!(store.forget(&a, 4).unwrap(), 3);
        assert!(store.record(&room, mixed).unwrap().is_some());
        assert!(store.record(&room, older).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A days store of about `megabytes` MB, generated (never a lamp's
    /// own): a person's month of exchanges, each linked to the kept things
    /// its session was shown, the fact among them in one of twenty; observations
    /// made from exchanges; the room's exchanges; and a few lines that carry
    /// the fact's words, linked or not. The fact's id.
    fn big_store(name: &str, megabytes: u64) -> (std::path::PathBuf, Days, Person, u64) {
        let (dir, mut store, person, now) = scratch(name);
        let seed = std::cell::Cell::new(0x2545_f491_4f6c_dd1d_u64);
        let next = |below: u64| {
            let mut x = seed.get();
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            seed.set(x);
            x % below
        };
        const SYLLABLES: [&str; 16] = [
            "ka", "lo", "mi", "ren", "tu", "sa", "vi", "del", "mon", "ra", "jo", "qu", "zi", "nor",
            "bel", "fen",
        ];
        // Half the words Vietnamese, so most lines are past ASCII and the
        // forget reads them to check (`search::splits_unlike_index`).
        const VIETNAMESE: [&str; 16] = [
            "mưa", "bếp", "chợ", "nhà", "sông", "lá", "gió", "trà", "đèn", "cá", "núi", "hoa",
            "mây", "bàn", "ghế", "sách",
        ];
        let vocabulary: Vec<String> = (0..4096_u64)
            .map(|n| {
                let syllables = if n % 4 < 2 { SYLLABLES } else { VIETNAMESE };
                (0..2 + n % 2)
                    .map(|k| syllables[((n >> (4 * k)) % 16) as usize])
                    .collect::<Vec<_>>()
                    .join(if n % 4 < 2 { "" } else { " " })
            })
            .collect();
        let words = |count: u64| {
            (0..count)
                .map(|_| vocabulary[next(4096) as usize].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let fact = store.remember(&person, now, "allergic to peanuts").unwrap();
        let tx = store.db.transaction().unwrap();
        let rid_of = |tx: &Transaction<'_>, who: &Person, id: u64| -> i64 {
            tx.query_row(
                "SELECT rid FROM entries WHERE person=?1 AND id=?2",
                params![who.as_str(), id],
                |r| r.get(0),
            )
            .unwrap()
        };
        let fact_rid = rid_of(&tx, &person, fact);
        let room = Person::new(Person::EVERYONE).unwrap();
        tx.execute(
            "INSERT OR IGNORE INTO people(person) VALUES(?1)",
            [room.as_str()],
        )
        .unwrap();
        let mut ids = [fact + 1, 1];
        let mut insert = |tx: &Transaction<'_>,
                          who: &Person,
                          kind: &str,
                          at: u64,
                          [heard, said, text]: [&str; 3],
                          parents: &[i64]|
         -> i64 {
            let slot = usize::from(who.as_str() == Person::EVERYONE);
            let id = ids[slot];
            ids[slot] += 1;
            let day = Day::at(at, &LocalTime::Offset(0)).unwrap().to_string();
            tx.execute("INSERT INTO entries(person,id,kind,at_unix_ms,day,heard,said,text,used_unix_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?4)", params![who.as_str(), id, kind, at, day, heard, said, text]).unwrap();
            let rid = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO search(rowid,body) VALUES(?1,?2)",
                params![rid, search::text(&format!("{heard} {said} {text}"))],
            )
            .unwrap();
            for parent in parents {
                tx.execute(
                    "INSERT OR IGNORE INTO sources(child,parent) VALUES(?1,?2)",
                    params![rid, parent],
                )
                .unwrap();
            }
            rid
        };
        let start = now - 25 * 86_400_000;
        let kept: Vec<i64> = (0..300)
            .map(|n| {
                let text = format!("likes {}", words(4));
                insert(&tx, &person, "kept", start + n, ["", "", &text], &[])
            })
            .collect();
        let mut exchanges = Vec::new();
        let mut at = start + 1_000;
        let mut n = 0_u64;
        loop {
            n += 1;
            at += 60_000;
            if n.is_multiple_of(500) {
                let size: u64 = tx
                    .query_row(
                        "SELECT page_count*page_size FROM pragma_page_count(),pragma_page_size()",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                if size >= megabytes << 20 {
                    break;
                }
            }
            let who = if n.is_multiple_of(5) { &room } else { &person };
            let mut heard = words(10);
            match n % 97 {
                0 => heard.push_str(" peanuts"),
                1 => heard.push_str(" I am allergic to peanuts"),
                _ => {}
            }
            let said = words(36);
            let mut parents: Vec<i64> = (0..6).map(|_| kept[next(300) as usize]).collect();
            if who == &person && next(20) == 0 {
                parents.push(fact_rid);
            }
            let rid = insert(&tx, who, "exchange", at, [&heard, &said, ""], &parents);
            if who == &person {
                exchanges.push(rid);
            }
            if n.is_multiple_of(20) {
                let parents: Vec<i64> = (0..5)
                    .map(|_| exchanges[next(exchanges.len() as u64) as usize])
                    .collect();
                let text = words(20);
                insert(
                    &tx,
                    &person,
                    "observation",
                    at + 1,
                    ["", "", &text],
                    &parents,
                );
            }
        }
        for (who, id) in [(&person, ids[0]), (&room, ids[1])] {
            tx.execute(
                "UPDATE people SET next_id=?2 WHERE person=?1",
                params![who.as_str(), id],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        (dir, store, person, fact)
    }

    /// #3871 (lamp-4ace, 27 Oct: a targeted forget took about 9 s on a
    /// 9.6 MB store, past the voice's 1.5 s, so the lamp said it couldn't):
    /// on a store of about 10 MB it answers inside the voice's wait, and
    /// takes what #3613 takes there: the fact, every line linked to it or of
    /// theirs that carries its words, and none only shown it.
    #[test]
    fn a_targeted_forget_on_a_ten_megabyte_store_answers_inside_the_voice_wait() {
        let (dir, mut store, person, fact) = big_store("forget-ten-megabytes", 10);
        let size = fs::metadata(dir.join(DATABASE)).unwrap().len();
        assert!(size >= 10 << 20, "{size}");
        let count = |store: &Days, query: &str| -> u64 {
            store
                .db
                .query_row(query, [person.as_str()], |r| r.get(0))
                .unwrap()
        };
        const COPIES: &str =
            "SELECT count(*) FROM entries WHERE person=?1 AND heard LIKE '%allergic to peanuts%'";
        const LINKED: &str = "SELECT count(*) FROM entries e JOIN sources s ON s.child=e.rid JOIN entries f ON f.rid=s.parent WHERE f.person=?1 AND f.kind='kept' AND f.text='allergic to peanuts'";
        const LINKED_WORD: &str = "SELECT count(*) FROM entries e JOIN sources s ON s.child=e.rid JOIN entries f ON f.rid=s.parent WHERE f.person=?1 AND f.kind='kept' AND f.text='allergic to peanuts' AND e.heard LIKE '%peanuts%' AND e.heard NOT LIKE '%allergic to peanuts%'";
        const ONE_WORD: &str = "SELECT count(*) FROM entries WHERE person=?1 AND heard LIKE '%peanuts%' AND heard NOT LIKE '%allergic%'";
        let (copies, linked, linked_word, one_word) = (
            count(&store, COPIES),
            count(&store, LINKED),
            count(&store, LINKED_WORD),
            count(&store, ONE_WORD),
        );
        assert!(copies > 0 && linked > linked_word && one_word > linked_word);
        let rows = count(&store, "SELECT count(*) FROM entries WHERE ?1 IS NOT NULL");
        // What the rule reads and checks is bounded by the lines with the
        // fact's words, not the person's every line as #3613 did (#3871),
        // and choosing them fits the voice's wait with room to spare in any
        // build: #3613's rule took 11 s optimized, 137 s not. The rest of a
        // forget, the deletion and the commit, is the disk's, and waits on
        // every other test's writes here; `forget_timing_on_ten_megabytes`
        // times it all, alone.
        let started = std::time::Instant::now();
        let (_, checked) = chosen(&mut store, &person, fact, Read::Indexed);
        let took = started.elapsed();
        assert!(
            took < std::time::Duration::from_millis(1_500),
            "choosing what a targeted forget takes took {} ms",
            took.as_millis()
        );
        assert!(
            checked <= linked_word + one_word + copies,
            "{checked} of {rows}"
        );
        let removed = store.forget(&person, fact).unwrap();
        // The fact, each of the person's copies of it, and each line linked
        // to it with one of its words; a line of theirs with one word, never
        // linked, stays, as does every line only shown it.
        assert_eq!(removed, 1 + copies + linked_word);
        assert!(store.record(&person, fact).unwrap().is_none());
        assert_eq!(count(&store, COPIES), 0);
        assert_eq!(count(&store, ONE_WORD), one_word - linked_word);
        assert_eq!(
            count(&store, "SELECT count(*) FROM entries WHERE ?1 IS NOT NULL"),
            rows - removed
        );
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The rows [`selective_rows`] takes for `id`, read as `read`, nothing
    /// erased, and how many it checked word by word.
    fn chosen(store: &mut Days, person: &Person, id: u64, read: Read) -> (BTreeSet<i64>, u64) {
        let tx = store.db.transaction().unwrap();
        tx.execute("DELETE FROM doomed", []).unwrap();
        tx.execute(
            "INSERT INTO doomed SELECT rid FROM entries WHERE person=? AND id=?",
            params![person.as_str(), id],
        )
        .unwrap();
        versions(&tx).unwrap();
        let texts: Vec<String> = tx
            .prepare("SELECT text FROM entries WHERE rid IN (SELECT rid FROM doomed)")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let checked = selective_rows(&tx, person, &texts, read).unwrap();
        let doomed = tx
            .prepare("SELECT rid FROM doomed")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        (doomed, checked)
    }

    /// Fourteen's P2 on #3902: the index reads "İstanbul" as "istanbul",
    /// where the fact's words are "stanbul", so it missed 33 of the 70 rows
    /// #3613 took. Every fact here, with a combining mark, a private-use
    /// character or Vietnamese, and each of its copies upper-cased, in NFD,
    /// alone, linked, linked through a line that stays and not linked,
    /// takes the same rows read through the index as read whole; and
    /// forgetting "İstanbul trip 2027" takes its upper-cased copy.
    #[test]
    fn the_index_takes_the_same_rows_as_reading_every_one() {
        use unicode_normalization::UnicodeNormalization;
        let (dir, mut store, person, now) = scratch("selective-same-rows");
        let mut at = now;
        let mut line = |store: &mut Days, heard: &str, said: &str, sources: &[u64]| {
            at += 1;
            store.append(&person, at, heard, said, sources).unwrap()
        };
        let facts = [
            (
                "İstanbul trip 2027",
                vec!["İSTANBUL TRIP 2027", "my trip to istanbul"],
            ),
            ("stanbul tour", vec!["İstanbul tour", "İSTANBUL TOUR"]),
            (
                "allergic to peanuts",
                vec!["\u{e000}peanuts I am allergic", "peanuts\u{e000} allergic"],
            ),
            (
                "Bố thích ăn phở ở Đà Nẵng",
                vec!["BỐ THÍCH ĂN PHỞ Ở ĐÀ NẴNG", "bo thich an pho o da nang"],
            ),
            ("phở", vec!["PHỞ", "phở bò", "pho"]),
            ("Đà Nẵng", vec!["ĐÀ NẴNG", "đi Đà Nẵng", "Da Nang"]),
        ];
        let mut ids = Vec::new();
        for (fact, others) in &facts {
            let id = store.remember(&person, now, fact).unwrap();
            let mut variants: Vec<String> = vec![
                fact.to_string(),
                fact.to_uppercase(),
                fact.nfd().collect(),
                format!("Remember: {fact}!"),
            ];
            variants.extend(fact.split(' ').map(str::to_owned));
            variants.extend(others.iter().map(|other| other.to_string()));
            variants.extend(others.iter().map(|other| other.nfd().collect::<String>()));
            for variant in &variants {
                let bridge = line(&mut store, "What's the weather?", "Sunny", &[id]);
                line(&mut store, variant, "Noted", &[]);
                line(&mut store, "And then?", variant, &[id]);
                line(&mut store, variant, "Okay", &[bridge]);
            }
            ids.push(id);
        }
        for (id, (fact, _)) in ids.iter().zip(&facts) {
            let (every, _) = chosen(&mut store, &person, *id, Read::Every);
            let (indexed, _) = chosen(&mut store, &person, *id, Read::Indexed);
            assert!(every.len() > 1, "{fact}");
            assert_eq!(indexed, every, "{fact}");
        }
        let copy = line(&mut store, "İSTANBUL TRIP 2027", "Noted", &[]);
        store.forget(&person, ids[0]).unwrap();
        assert!(store.record(&person, copy).unwrap().is_none());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// #3871's numbers on the machine that runs this, with and without
    /// #3613's rule, its forget inside the voice's 1.5 s when optimized:
    /// `cargo test -p pai-memory --release --lib forget_timing --
    /// --ignored --nocapture`, alone, as the disk is part of it.
    #[test]
    #[ignore]
    fn forget_timing_on_ten_megabytes() {
        for selective in [false, true] {
            let (dir, mut store, person, fact) = big_store(&format!("timing-{selective}"), 10);
            let size = fs::metadata(dir.join(DATABASE)).unwrap().len();
            let rows: u64 = store
                .db
                .query_row("SELECT count(*) FROM entries", [], |r| r.get(0))
                .unwrap();
            let started = std::time::Instant::now();
            let removed = store.forget_linked(&person, fact, selective).unwrap();
            let took = started.elapsed();
            eprintln!(
                "selective {selective}: {size} bytes, {rows} rows, {removed} removed in {} ms",
                took.as_millis()
            );
            // Inside the voice's wait, built as it ships.
            assert!(
                !selective
                    || cfg!(debug_assertions)
                    || took < std::time::Duration::from_millis(1_500),
                "{} ms",
                took.as_millis()
            );
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn the_live_connection_requests_durable_commits_and_private_deletion() {
        let dir = std::env::temp_dir().join(format!("lamp-days-pragmas-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Days::open(
            Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            1_791_892_800_000,
        )
        .unwrap();
        for (pragma, expected) in [
            ("synchronous", 3),
            ("fullfsync", 1),
            ("foreign_keys", 1),
            ("secure_delete", 1),
            ("temp_store", 2),
        ] {
            let actual: u64 = store
                .db
                .query_row(&format!("PRAGMA {pragma}"), [], |row| row.get(0))
                .unwrap();
            assert_eq!(actual, expected, "{pragma}");
        }
        let journal: String = store
            .db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "delete");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A talk note (#1693's long-conversation plan, step 3) is kept in its
    /// scope with its conversation's day, found by `talk_notes` by that day
    /// or its words, never in a session's note, a search or the observation
    /// pass's previous; it outlives its exchanges' expiry, and goes with any
    /// one of them forgotten.
    #[test]
    fn a_talk_note_is_found_by_its_day_and_goes_with_a_forgotten_exchange() {
        let (dir, mut store, person, now) = scratch("talk-note");
        let first = store
            .append(
                &person,
                now,
                "let's play a capitals quiz",
                "First: Peru?",
                &[],
            )
            .unwrap();
        let second = store
            .append(&person, now + 1_000, "Lima", "Right, one point", &[])
            .unwrap();
        let text = "Current activity: capitals quiz, question 2, score 1\nKey facts:\n- plays a capitals quiz";
        store.maintain(now + 10_000).unwrap();
        let note = store.talk_note(&person, text, &[first, second]).unwrap();
        let day = Day::at(now + 1_000, &LocalTime::Offset(0)).unwrap();
        let (found, more) = store
            .talk_notes(&person, None, Some((day, day)), 2, 6400)
            .unwrap();
        assert_eq!(found, vec![(note, day.to_string(), text.to_owned())]);
        assert!(!more);
        let (found, _) = store
            .talk_notes(&person, Some("quiz"), None, 2, 6400)
            .unwrap();
        assert_eq!(found.len(), 1);
        // An ask about the talk itself (lamp-06c1, 30 Oct: none of 7 found
        // so) is the newest; a subject it doesn't have, nothing.
        for asked in [
            "what did we talk about earlier",
            "what we talked about",
            "the conversation before",
            "chúng ta đã nói chuyện gì lúc nãy",
        ] {
            let (found, _) = store
                .talk_notes(&person, Some(asked), None, 2, 6400)
                .unwrap();
            assert_eq!(found.len(), 1, "{asked}");
        }
        assert!(
            store
                .talk_notes(
                    &person,
                    Some("what did we say about the dentist"),
                    None,
                    2,
                    6400
                )
                .unwrap()
                .0
                .is_empty()
        );
        // Another day, another scope: nothing.
        let other = day.before(1).unwrap();
        assert!(
            store
                .talk_notes(&person, None, Some((other, other)), 2, 6400)
                .unwrap()
                .0
                .is_empty()
        );
        assert!(
            store
                .talk_notes(&Person::everyone(), None, None, 2, 6400)
                .unwrap()
                .0
                .is_empty()
        );
        // Never in a session's note, nor a search, nor told as a fact.
        let opened = store.session_open(&person, "s-talk", 1200).unwrap();
        assert!(!opened.note.contains("capitals"), "{}", opened.note);
        let ask = Ask {
            query: Some("quiz"),
            day: None,
            limit: 10,
            max_bytes: 16384,
        };
        let searched = store.search(&person, &ask, true).unwrap();
        assert!(
            searched.iter().all(|record| record.id != note),
            "{searched:?}"
        );
        assert!(
            store
                .kept_with(&person, 16384, true)
                .unwrap()
                .iter()
                .all(|kept| kept.id != note)
        );
        // The exchanges age out; the note stays.
        let later = now + 40 * DAY_MS;
        store.maintain(later).unwrap();
        assert!(store.record(&person, first).unwrap().is_none());
        assert!(store.record(&person, note).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The used mark of `id` of `person`'s, as written.
    fn used_written(store: &Days, person: &Person, id: u64) -> Option<u64> {
        store
            .db
            .query_row(
                "SELECT used_unix_ms FROM entries WHERE person=?1 AND id=?2",
                params![person.as_str(), id],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
    }

    fn found(store: &mut Days, person: &Person, word: &str, id: u64) {
        let ask = Ask {
            query: Some(word),
            day: None,
            limit: 10,
            max_bytes: 16384,
        };
        let records = store.search(person, &ask, true).unwrap();
        assert!(records.iter().any(|record| record.id == id), "{records:?}");
    }

    /// A search writes nothing (the turn's search waits on no commit,
    /// #9390): what it found is held used in memory, once a day, and the
    /// nightly pass writes it.
    #[test]
    fn a_search_holds_what_it_found_used_and_the_nightly_pass_writes_it() {
        let (dir, mut store, person, now) = scratch("used-held-nightly");
        let old = now - 40 * DAY_MS;
        let id = store.observe_for_test(&person, old, "The kayak is green", true);
        store
            .db
            .execute("UPDATE entries SET used_unix_ms=?1", [old])
            .unwrap();
        let changes = |store: &Days| -> u64 {
            store
                .db
                .query_row("SELECT total_changes()", [], |r| r.get(0))
                .unwrap()
        };
        let before = changes(&store);
        found(&mut store, &person, "kayak", id);
        store.now = now + 3_600_000;
        found(&mut store, &person, "kayak", id);
        assert_eq!(used_written(&store, &person, id), Some(old));
        let held: u64 = store
            .db
            .query_row("SELECT at FROM temp.used_now", [], |r| r.get(0))
            .unwrap();
        assert_eq!(held, now, "held once, at the first find of the day");
        assert_eq!(
            changes(&store) - before,
            1,
            "one held row in memory, no entry written"
        );
        let day = Day::at(store.now, &LocalTime::Offset(0))
            .unwrap()
            .to_string();
        let _ = store.nightly_prepare(&person, &day, 0, false, false);
        assert_eq!(used_written(&store, &person, id), Some(now));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Expiry reads the held marks: an observation found today is never
    /// pruned as unused before its mark is written; one not found is.
    #[test]
    fn a_held_use_keeps_an_observation_from_expiring() {
        let (dir, mut store, person, now) = scratch("used-held-prune");
        let old = now - 40 * DAY_MS;
        let kept = store.observe_for_test(&person, old, "The kayak is green", true);
        let gone = store.observe_for_test(&person, old, "The lantern is red", true);
        store
            .db
            .execute("UPDATE entries SET used_unix_ms=?1", [old])
            .unwrap();
        found(&mut store, &person, "kayak", kept);
        store.maintain(now + 10).unwrap();
        assert!(store.record(&person, kept).unwrap().is_some());
        assert!(store.record(&person, gone).unwrap().is_none());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A conversation that closes writes the held marks: nobody waits on it.
    #[test]
    fn a_closed_conversation_writes_what_was_held_used() {
        let (dir, mut store, person, now) = scratch("used-held-session");
        let old = now - 40 * DAY_MS;
        let id = store.observe_for_test(&person, old, "The kayak is green", true);
        store
            .db
            .execute("UPDATE entries SET used_unix_ms=?1", [old])
            .unwrap();
        found(&mut store, &person, "kayak", id);
        assert_eq!(used_written(&store, &person, id), Some(old));
        store.session_close(&person, "s-1").unwrap();
        assert_eq!(used_written(&store, &person, id), Some(now));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A store that closes writes its held marks: reopened, the mark is
    /// there.
    #[test]
    fn a_store_that_closes_writes_what_it_held_used() {
        let (dir, mut store, person, now) = scratch("used-held-close");
        let old = now - 40 * DAY_MS;
        let id = store.observe_for_test(&person, old, "The kayak is green", true);
        store
            .db
            .execute("UPDATE entries SET used_unix_ms=?1", [old])
            .unwrap();
        found(&mut store, &person, "kayak", id);
        assert_eq!(used_written(&store, &person, id), Some(old));
        drop(store);
        let reopened = Days::open(
            Options {
                dir: dir.clone(),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            now,
        )
        .unwrap();
        assert_eq!(used_written(&reopened, &person, id), Some(now));
        drop(reopened);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A forget of one of its exchanges, or of a kept thing whose evidence
    /// it shares, takes the talk note; `forget_all` too; another scope's
    /// stays.
    #[test]
    fn a_talk_note_goes_with_any_forget_of_its_conversation() {
        for how in ["exchange", "kept", "all"] {
            let (dir, mut store, person, now) = scratch(&format!("talk-forget-{how}"));
            let budget = store
                .append(&person, now, "my budget is 300 dollars", "Got it", &[])
                .unwrap();
            let other = store
                .append(&person, now + 1, "and I like tea", "Nice", &[])
                .unwrap();
            let kept = store
                .remember_from(&person, now + 2, "budget is 300 dollars", &[budget])
                .unwrap();
            store.maintain(now + 10).unwrap();
            let note = store
                .talk_note(
                    &person,
                    "Current activity: none\nKey facts:\n- a budget",
                    &[budget, other],
                )
                .unwrap();
            let room = store
                .append(&Person::everyone(), now, "hello", "Hi", &[])
                .unwrap();
            let room_note = store
                .talk_note(&Person::everyone(), "Current activity: none", &[room])
                .unwrap();
            match how {
                "exchange" => {
                    store.forget(&person, other).unwrap();
                }
                "kept" => {
                    store.forget(&person, kept).unwrap();
                }
                _ => {
                    store.forget_all(Some(&person)).unwrap();
                }
            }
            assert!(store.record(&person, note).unwrap().is_none(), "{how}");
            assert!(
                store
                    .record(&Person::everyone(), room_note)
                    .unwrap()
                    .is_some(),
                "{how}"
            );
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// Reviewer-three's P1 on #4479: a talk note never expires, so the
    /// forget of a kept thing from its conversation takes it after the
    /// exchanges themselves expired (day 40) as before it (day 5).
    #[test]
    fn a_forget_past_the_exchanges_expiry_still_takes_the_talk_note() {
        for days in [5, 40] {
            let (dir, mut store, person, now) = scratch(&format!("talk-expired-{days}"));
            let budget = store
                .append(&person, now, "my budget is 300 dollars", "Got it", &[])
                .unwrap();
            let kept = store
                .remember_from(&person, now + 1, "budget is 300 dollars", &[budget])
                .unwrap();
            store.maintain(now + 10).unwrap();
            let note = store
                .talk_note(
                    &person,
                    "Current activity: none\nKey facts:\n- Budget: $300 a month",
                    &[budget],
                )
                .unwrap();
            let later = now + days * DAY_MS;
            store.maintain(later).unwrap();
            assert_eq!(
                store.record(&person, budget).unwrap().is_some(),
                days < 30,
                "{days}: the exchange's expiry"
            );
            assert!(store.record(&person, note).unwrap().is_some(), "{days}");
            store.forget(&person, kept).unwrap();
            assert!(store.record(&person, note).unwrap().is_none(), "{days}");
            let (found, _) = store
                .talk_notes(&person, Some("budget"), None, 8, 64 * 1024)
                .unwrap();
            assert!(found.is_empty(), "{days}: {found:?}");
            drop(store);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    /// An exchange is kept `keep_days` (30) from its own day. The voice
    /// links each exchange to every source its session was shown
    /// (a voice without the used-sources link), an older exchange a recall gave
    /// among them. When that older exchange ages out, the exchange linked
    /// to it, 3 days old, stays. Asked as the voice asks (`append_linked`
    /// with `source_ids`, then any request, which runs the expiry); the
    /// link is read in `sources` first, so a pass is "linked and kept".
    #[test]
    fn a_recent_exchange_linked_to_an_expiring_exchange_is_kept() {
        let (dir, mut store, person, now) = scratch("recent-linked-exchange");
        let who = person.as_str().to_owned();
        let ask = |store: &mut Days, request: serde_json::Value, at: u64| -> serde_json::Value {
            let line = crate::days_protocol::answer(store, request.to_string().as_bytes(), at).line;
            let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(answer["ok"], true, "{request}: {answer}");
            answer
        };
        let append = |store: &mut Days, at: u64, heard: &str, sources: &[u64]| -> u64 {
            let request = serde_json::json!({"op":"append_linked","person":who,"at_unix_ms":at,
                "heard":heard,"said":"Noted.","source_ids":sources});
            ask(store, request, at)["id"].as_u64().unwrap()
        };
        // A at T0. 28 days on: B with A as its source, and C with none.
        let recent = now + 28 * DAY_MS;
        let a = append(&mut store, now, "the zorple sleeps in the quib", &[]);
        let b = append(&mut store, recent, "the flonk hums at dusk", &[a]);
        let c = append(&mut store, recent + 1, "the wimble is plaid", &[]);
        // The link is there before the expiry: B is A's child in `sources`.
        let links: u64 = store
            .db
            .query_row(
                "SELECT count(*) FROM sources s JOIN entries c ON c.rid=s.child JOIN entries p ON p.rid=s.parent WHERE c.person=?1 AND c.id=?2 AND c.kind='exchange' AND p.person=?1 AND p.id=?3 AND p.kind='exchange'",
                params![who, b, a],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 1, "B is linked to A before the expiry");
        // Day 31: A is past the 30 days kept; B and C, 3 days old, are not.
        let later = now + 31 * DAY_MS;
        let oldest_kept = Day::at(later, &LocalTime::Offset(0))
            .and_then(|today| today.before(30))
            .unwrap()
            .to_string();
        let day = |store: &Days, id: u64| -> String {
            store
                .db
                .query_row(
                    "SELECT day FROM entries WHERE person=?1 AND id=?2",
                    params![who, id],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert!(day(&store, a) < oldest_kept, "A is due to age out");
        assert!(day(&store, b) >= oldest_kept, "B is not due by its own day");
        assert!(day(&store, c) >= oldest_kept, "C is not due by its own day");
        ask(
            &mut store,
            serde_json::json!({"op":"status","person":who}),
            later,
        );
        let there = [a, b, c].map(|id| store.record(&person, id).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
        assert!(!there[0], "A, 31 days old, ages out");
        assert!(there[2], "C, 3 days old and linked to nothing, stays");
        assert!(
            there[1],
            "B, 3 days old, was erased with the 31-day-old exchange it was linked to"
        );
    }

    /// The same through what was noticed: a session's note shows an
    /// observation, so the voice links that session's exchanges to it. An
    /// observation goes when the exchange it was noticed in ages out, used
    /// or not; an exchange linked to it, 3 days old, stays. Asked as the
    /// voice asks: `conversation_end` and `tidy_apply`, then `session_open`
    /// and `append_linked` with the note's own `source_ids`.
    #[test]
    fn a_recent_exchange_linked_to_a_noticed_thing_whose_source_ages_out_is_kept() {
        let (dir, mut store, person, now) = scratch("recent-linked-noticed");
        let who = person.as_str().to_owned();
        let ask = |store: &mut Days, request: serde_json::Value, at: u64| -> serde_json::Value {
            let line = crate::days_protocol::answer(store, request.to_string().as_bytes(), at).line;
            let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(answer["ok"], true, "{request}: {answer}");
            answer
        };
        let append = |store: &mut Days, at: u64, heard: &str, sources: &serde_json::Value| {
            let request = serde_json::json!({"op":"append_linked","person":who,"at_unix_ms":at,
                "heard":heard,"said":"Noted.","source_ids":sources});
            ask(store, request, at)["id"].as_u64().unwrap()
        };
        let none = serde_json::json!([]);
        // Day 0: A, and what the observe pass noticed in it.
        let a = append(&mut store, now, "I take zorple tea with honey", &none);
        let job = ask(
            &mut store,
            serde_json::json!({"op":"conversation_end","person":who,"conversation":"talk-0","source_ids":[a]}),
            now + 1,
        )["input"]["job"]
            .clone();
        let noticed = ask(
            &mut store,
            serde_json::json!({"op":"tidy_apply","person":who,"job":job,"observations":[
                {"text":"Takes zorple tea with honey","category":"preference","source_ids":[a],"supersedes":null}]}),
            now + 2,
        )["ids"][0]
            .as_u64()
            .unwrap();
        // 28 days on: a session's note shows it; B is linked to all the
        // note showed, C to nothing.
        let recent = now + 28 * DAY_MS;
        let shown = ask(
            &mut store,
            serde_json::json!({"op":"session_open","person":who,"session":"talk-28"}),
            recent,
        )["snapshot"]["source_ids"]
            .clone();
        assert_eq!(shown, serde_json::json!([noticed]), "the note shows it");
        // A search finds it that day, so it is used: not unused for 30 days.
        found(&mut store, &person, "zorple", noticed);
        let held: u64 = store
            .db
            .query_row(
                "SELECT u.at FROM temp.used_now u JOIN entries e ON e.rid=u.rid WHERE e.person=?1 AND e.id=?2",
                params![who, noticed],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(held, recent, "its use that day is held");
        let b = append(&mut store, recent, "the flonk hums at dusk", &shown);
        let c = append(&mut store, recent + 1, "the wimble is plaid", &none);
        // The link is there before the expiry: B is its child in `sources`.
        let links: u64 = store
            .db
            .query_row(
                "SELECT count(*) FROM sources s JOIN entries c ON c.rid=s.child JOIN entries p ON p.rid=s.parent WHERE c.person=?1 AND c.id=?2 AND c.kind='exchange' AND p.person=?1 AND p.id=?3 AND p.kind='observation'",
                params![who, b, noticed],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 1, "B is linked to what was noticed");
        // Day 31: A is past the 30 days kept; B and C are 3 days old.
        ask(
            &mut store,
            serde_json::json!({"op":"status","person":who}),
            now + 31 * DAY_MS,
        );
        let there = [a, noticed, b, c].map(|id| store.record(&person, id).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
        assert!(!there[0], "A, 31 days old, ages out");
        assert!(!there[1], "what was noticed in A goes with it, though used");
        assert!(there[3], "C, 3 days old and linked to nothing, stays");
        assert!(
            there[2],
            "B, 3 days old, was erased with what its session's note showed"
        );
    }

    /// The reviewer-lead's P2 on #4479: room lines adopted by someone known
    /// take the room's talk note made from any of them, so the room can no
    /// longer recall those words; a room talk note of other lines stays.
    #[test]
    fn an_adopted_room_line_takes_the_rooms_talk_note_of_it() {
        let (dir, mut store, person, now) = scratch("talk-adopt");
        let room = Person::everyone();
        let said = store
            .append(&room, now, "my budget is 300 dollars", "Got it", &[])
            .unwrap();
        let other = store.append(&room, now + 1, "hello", "Hi", &[]).unwrap();
        store.maintain(now + 10).unwrap();
        let note = store
            .talk_note(
                &room,
                "Current activity: none\nKey facts:\n- a budget",
                &[said, other],
            )
            .unwrap();
        let apart = store
            .append(&room, now + 2, "it rains", "Yes", &[])
            .unwrap();
        store.maintain(now + 10).unwrap();
        let stays = store
            .talk_note(&room, "Current activity: none", &[apart])
            .unwrap();
        let moved = store.adopt(&room, &person, &[said]).unwrap();
        assert_eq!(moved.len(), 1);
        assert!(store.record(&room, note).unwrap().is_none());
        assert!(store.record(&room, stays).unwrap().is_some());
        let (found, _) = store.talk_notes(&room, None, None, 8, 64 * 1024).unwrap();
        assert!(
            found
                .iter()
                .all(|(_, _, summary)| !summary.contains("budget"))
        );
        assert!(store.record(&room, other).unwrap().is_some());
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A talk note is refused with another scope's source, a source that is
    /// no exchange, no source, or text past its bound; and too long a note
    /// for the room asked is given without its oldest facts, its end kept.
    #[test]
    fn a_talk_note_is_checked_and_fitted() {
        let (dir, mut store, person, now) = scratch("talk-checked");
        let mine = store.append(&person, now, "hi", "hello", &[]).unwrap();
        let kept = store.remember(&person, now, "coffee black").unwrap();
        let room = store
            .append(&Person::everyone(), now, "x", "y", &[])
            .unwrap();
        assert!(store.talk_note(&person, "a note", &[]).is_err());
        assert!(store.talk_note(&person, "a note", &[kept]).is_err());
        assert!(store.talk_note(&person, " \n ", &[mine]).is_err());
        assert!(
            store
                .talk_note(&person, &"x".repeat(TALK_BYTES + 1), &[mine])
                .is_err()
        );
        // Ids are numbered a scope: the room's is not the person's.
        assert!(store.talk_note(&person, "a note", &[room + 10]).is_err());
        let facts: Vec<String> = (0..100).map(|n| format!("- fact {n:03}")).collect();
        let text = format!(
            "Current activity: none\nKey facts:\n{}\n- the newest",
            facts.join("\n")
        );
        store.talk_note(&person, &text, &[mine]).unwrap();
        let (found, more) = store.talk_notes(&person, None, None, 2, 300).unwrap();
        assert!(more);
        let given = &found[0].2;
        assert!(given.len() <= 300, "{}", given.len());
        assert!(given.starts_with("Current activity: none\nKey facts:"));
        assert!(given.ends_with("- the newest"));
        assert!(!given.contains("- fact 000"));
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// A forget about a thing's talk notes and nightly items found from what
/// goes ([`origin_sharers`]) against the statements that joined every one
/// of them, kept here only as the oracle.
#[cfg(test)]
mod origin_walk {
    use super::*;

    const NOW: u64 = 1_791_892_800_000;
    const OWNER: &str = "p-0123456789abcdef";
    const OTHER: &str = "p-fedcba9876543210";

    /// A small deterministic generator: the same seed, the same graph.
    struct Seeded(u64);

    impl Seeded {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) % n as u64) as usize
        }

        fn chance(&mut self, percent: usize) -> bool {
            self.below(100) < percent
        }
    }

    fn options(dir: &Path) -> Options {
        Options {
            dir: dir.to_path_buf(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lamp-days-one-walk-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// One row of `person`'s, by hand: its rid.
    fn entry(
        db: &Connection,
        person: &str,
        id: u64,
        kind: &str,
        heard: &str,
        category: Option<&str>,
    ) -> i64 {
        let day = Day::at(NOW, &LocalTime::Offset(0)).unwrap().to_string();
        db.execute("INSERT OR IGNORE INTO people(person) VALUES(?1)", [person])
            .unwrap();
        db.execute(
            "UPDATE people SET next_id=max(next_id,?2+1) WHERE person=?1",
            params![person, id],
        )
        .unwrap();
        let (heard, text) = if kind == "exchange" {
            (heard, "")
        } else {
            ("", heard)
        };
        db.execute("INSERT INTO entries(person,id,kind,at_unix_ms,day,heard,said,text,category,used_unix_ms,active) VALUES(?1,?2,?3,?4,?5,?6,'ok',?7,?8,?4,1)",params![person,id,kind,NOW,day,heard,text,category]).unwrap();
        let rid = db.last_insert_rowid();
        db.execute(
            "INSERT INTO search(rowid,body) VALUES(?1,?2)",
            params![rid, search::text(&format!("{heard} {text}"))],
        )
        .unwrap();
        rid
    }

    fn link(db: &Connection, child: i64, parent: i64) {
        db.execute(
            "INSERT OR IGNORE INTO sources(child,parent) VALUES(?1,?2)",
            [child, parent],
        )
        .unwrap();
    }

    fn replaces(db: &Connection, newer: i64, older: i64) {
        db.execute(
            "INSERT OR IGNORE INTO replacements(newer,older) VALUES(?1,?2)",
            [newer, older],
        )
        .unwrap();
        db.execute("UPDATE entries SET active=0 WHERE rid=?1", [older])
            .unwrap();
    }

    /// What a graph has: each row's rid and what it is.
    #[derive(Default)]
    struct Graph {
        exchanges: Vec<(i64, u64, bool)>,
        kept: Vec<i64>,
        talk: Vec<i64>,
        noticed: Vec<i64>,
        nightly: Vec<i64>,
    }

    /// A seeded graph of `person`'s, from `first` on: exchanges, half of
    /// them about coffee, some shown a kept thing or a talk note; kept
    /// things, talk notes, other observations and nightly items made from
    /// them (the coffee turns among them), from each other and from
    /// earlier versions; times said again; and with `expired`, some
    /// exchanges gone by expiry after their `origins` were kept, so only
    /// those link what was made from them.
    fn seeded(
        db: &Connection,
        person: &str,
        seed: u64,
        first: u64,
        rows: usize,
        expired: bool,
    ) -> Graph {
        let mut rng = Seeded(seed);
        let mut graph = Graph::default();
        let mut id = first;
        for n in 0..rows {
            id += 1;
            let pick = |rng: &mut Seeded, from: &[i64]| from[rng.below(from.len())];
            let exchanges: Vec<i64> = graph.exchanges.iter().map(|e| e.0).collect();
            let kind = if exchanges.len() < 3 {
                0
            } else {
                rng.below(10)
            };
            match kind {
                0..=4 => {
                    let coffee = rng.chance(50);
                    let heard = if coffee {
                        format!("coffee {n}")
                    } else {
                        format!("tea {n}")
                    };
                    let rid = entry(db, person, id, "exchange", &heard, None);
                    // What its session was shown.
                    let shown: Vec<i64> = graph
                        .kept
                        .iter()
                        .chain(&graph.talk)
                        .chain(&graph.nightly)
                        .copied()
                        .collect();
                    if !shown.is_empty() && rng.chance(25) {
                        link(db, rid, pick(&mut rng, &shown));
                    }
                    graph.exchanges.push((rid, id, coffee));
                }
                5 => {
                    let rid = entry(db, person, id, "kept", &format!("kept {n}"), None);
                    for _ in 0..=rng.below(3) {
                        link(db, rid, pick(&mut rng, &exchanges));
                    }
                    if !graph.kept.is_empty() && rng.chance(25) {
                        replaces(db, rid, pick(&mut rng, &graph.kept));
                    }
                    graph.kept.push(rid);
                }
                6 | 7 => {
                    let rid = entry(
                        db,
                        person,
                        id,
                        "observation",
                        &format!("talk {n}"),
                        Some("talk"),
                    );
                    for _ in 0..=rng.below(3) {
                        link(db, rid, pick(&mut rng, &exchanges));
                    }
                    if !graph.talk.is_empty() && rng.chance(20) {
                        replaces(db, rid, pick(&mut rng, &graph.talk));
                    }
                    graph.talk.push(rid);
                }
                8 => {
                    let category = ["promise", "thread", "preference"][rng.below(3)];
                    let rid = entry(
                        db,
                        person,
                        id,
                        "observation",
                        &format!("noticed {n}"),
                        Some(category),
                    );
                    for _ in 0..=rng.below(2) {
                        link(db, rid, pick(&mut rng, &exchanges));
                    }
                    if !graph.kept.is_empty() && rng.chance(30) {
                        link(db, rid, pick(&mut rng, &graph.kept));
                    }
                    graph.noticed.push(rid);
                }
                _ => {
                    let kind = ["episode", "fact", "profile", "pattern"][rng.below(4)];
                    let rid = entry(
                        db,
                        person,
                        id,
                        "observation",
                        &format!("night {n}"),
                        Some(kind),
                    );
                    db.execute(
                        "INSERT INTO nightly_items(rid,person,kind,night) VALUES(?1,?2,?3,'2026-10-13')",
                        params![rid, person, kind],
                    )
                    .unwrap();
                    let cited: Vec<i64> = exchanges
                        .iter()
                        .chain(&graph.kept)
                        .chain(&graph.talk)
                        .chain(&graph.noticed)
                        .chain(&graph.nightly)
                        .copied()
                        .collect();
                    for _ in 0..=rng.below(3) {
                        link(db, rid, pick(&mut rng, &cited));
                    }
                    if !graph.nightly.is_empty() && rng.chance(25) {
                        replaces(db, rid, pick(&mut rng, &graph.nightly));
                    }
                    graph.nightly.push(rid);
                }
            }
        }
        for _ in 0..graph.kept.len() / 2 {
            let (kept, line) = (
                graph.kept[rng.below(graph.kept.len())],
                graph.exchanges[rng.below(graph.exchanges.len())].1,
            );
            db.execute(
                "INSERT OR IGNORE INTO said_again(rid,at_unix_ms,origin) VALUES(?1,?2,?3)",
                params![kept, NOW + line, line],
            )
            .unwrap();
        }
        db.execute(
            "INSERT OR IGNORE INTO sessions(person,session,opened_unix_ms,generation,max_bytes,note,ids) VALUES(?1,'s1',?2,0,4096,'a note','[1]')",
            params![person, NOW],
        )
        .unwrap();
        if expired {
            let tx = db.unchecked_transaction().unwrap();
            keep_origins(&tx).unwrap();
            tx.commit().unwrap();
            for (rid, _, _) in graph.exchanges.clone() {
                if rng.chance(15) {
                    db.execute("DELETE FROM search WHERE rowid=?1", [rid])
                        .unwrap();
                    db.execute("DELETE FROM entries WHERE rid=?1", [rid])
                        .unwrap();
                    graph.exchanges.retain(|e| e.0 != rid);
                }
            }
        }
        graph
    }

    /// One exchange's forget as [`forget_in`] did it before
    /// [`origin_sharers`] (a8ae82eece), with its statements as they were:
    /// the oracle.
    fn forget_turn_before(
        tx: &Transaction<'_>,
        person: &Person,
        id: u64,
        asked: bool,
        epoch: &str,
    ) -> Result<Option<Forgotten>> {
        if read_record(tx, person, id)?.is_none() {
            return Ok(None);
        }
        tx.execute("DELETE FROM doomed", [])?;
        tx.execute(
            "INSERT INTO doomed SELECT rid FROM entries WHERE person=? AND id=?",
            params![person.as_str(), id],
        )?;
        versions(tx)?;
        descendants(tx, None)?;
        keep_origins(tx)?;
        tx.execute("INSERT OR IGNORE INTO doomed SELECT DISTINCT s.child FROM sources s JOIN entries e ON e.rid=s.child WHERE s.parent IN (SELECT rid FROM doomed) AND e.kind='observation' AND e.category='talk'", [])?;
        tx.execute("INSERT OR IGNORE INTO doomed SELECT DISTINCT t.rid FROM entries t JOIN origins o ON o.rid=t.rid WHERE t.kind='observation' AND t.category='talk' AND EXISTS (SELECT 1 FROM entries d WHERE d.rid IN (SELECT rid FROM doomed) AND d.person=t.person AND coalesce(d.category,'')!='talk' AND (d.id=o.origin OR EXISTS (SELECT 1 FROM origins od WHERE od.rid=d.rid AND od.origin=o.origin)))", [])?;
        loop {
            let mut added = tx.execute("INSERT OR IGNORE INTO doomed SELECT DISTINCT s.child FROM sources s JOIN nightly_items n ON n.rid=s.child WHERE s.parent IN (SELECT rid FROM doomed) AND s.child NOT IN (SELECT rid FROM doomed)", [])?;
            added += tx.execute("INSERT OR IGNORE INTO doomed SELECT DISTINCT t.rid FROM nightly_items t JOIN origins o ON o.rid=t.rid WHERE t.rid NOT IN (SELECT rid FROM doomed) AND EXISTS (SELECT 1 FROM entries d WHERE d.rid IN (SELECT rid FROM doomed) AND d.person=t.person AND coalesce(d.category,'')!='talk' AND NOT EXISTS (SELECT 1 FROM nightly_items nd WHERE nd.rid=d.rid) AND (d.id=o.origin OR EXISTS (SELECT 1 FROM origins od WHERE od.rid=d.rid AND od.origin=o.origin)))", [])?;
            added += tx.execute("INSERT OR IGNORE INTO doomed SELECT r.older FROM replacements r JOIN nightly_items n ON n.rid=r.older WHERE r.newer IN (SELECT rid FROM doomed) AND r.older NOT IN (SELECT rid FROM doomed)", [])?;
            added += tx.execute("INSERT OR IGNORE INTO doomed SELECT r.newer FROM replacements r JOIN nightly_items n ON n.rid=r.newer WHERE r.older IN (SELECT rid FROM doomed) AND r.newer NOT IN (SELECT rid FROM doomed)", [])?;
            if added == 0 {
                break;
            }
        }
        said_again_with_doomed(tx)?;
        let gone = doomed_exchanges(tx)?;
        let unsent = crate::history_unsent::keep(tx, asked, epoch, &gone, None)?;
        let count = erase(tx)?;
        Ok(Some((count, gone, unsent)))
    }

    /// [`Days::exchanges_forget`] as it was before (a8ae82eece): a turn at
    /// a time by [`forget_turn_before`], `origins` kept each turn.
    fn per_turn(store: &mut Days, person: &Person, about: &[Vec<String>]) -> Result<u64> {
        let subjects = crate::service_records::subjects_of(about);
        store.forget_mark(person)?;
        let matching = store.exchanges_about(person, &subjects)?;
        let tx = store.db.transaction()?;
        let (mut removed, mut gone, mut unsent) = (0, Vec::new(), None);
        for id in matching {
            if let Some((count, took, kept)) =
                forget_turn_before(&tx, person, id, store.unsent_asked, &store.epoch)?
            {
                if count > 0 {
                    removed += 1;
                }
                gone.extend(took);
                unsent = crate::history_unsent::joined(unsent, kept);
            }
        }
        tx.commit()?;
        store.told(gone);
        store.unsent = crate::history_unsent::joined(store.unsent, unsent);
        if removed > 0 {
            store.forget_set_aside()?;
        }
        Ok(removed)
    }

    /// Every row a forget can touch, as text.
    fn rows(db: &Connection) -> Vec<String> {
        let mut all = Vec::new();
        for query in [
            "SELECT rid,person,id,kind,active FROM entries ORDER BY rid",
            "SELECT rowid,'','','','' FROM search ORDER BY rowid",
            "SELECT child,parent,'','','' FROM sources ORDER BY child,parent",
            "SELECT newer,older,'','','' FROM replacements ORDER BY newer,older",
            "SELECT rid,origin,'','','' FROM origins ORDER BY rid,origin",
            "SELECT rid,at_unix_ms,origin,'','' FROM said_again ORDER BY rid,at_unix_ms,origin",
            "SELECT rid,person,kind,'','' FROM nightly_items ORDER BY rid",
            "SELECT seq,scope,coalesce(turn,''),'','' FROM history_unsent ORDER BY seq",
            "SELECT person,next_id,generation,skipped,'' FROM people ORDER BY person",
            "SELECT person,session,generation,note,ids||invalidated FROM sessions ORDER BY person,session",
            "SELECT person,day,at_unix_ms,'','' FROM nightly_forgets ORDER BY person,day,at_unix_ms",
        ] {
            let mut statement = db.prepare(query).unwrap();
            let found = statement
                .query_map([], |r| {
                    let mut row = Vec::new();
                    for column in 0..5 {
                        row.push(match r.get_ref(column)? {
                            rusqlite::types::ValueRef::Integer(n) => n.to_string(),
                            rusqlite::types::ValueRef::Text(t) => {
                                String::from_utf8_lossy(t).into_owned()
                            }
                            other => format!("{other:?}"),
                        });
                    }
                    Ok(row.join("|"))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            all.push(query.to_owned());
            all.extend(found);
        }
        all
    }

    /// Two copies of one seeded store (the same epoch): one forgets the
    /// coffee turns as before ([`per_turn`]), the other as
    /// [`Days::exchanges_forget`] does now. The same rows go and stay, the
    /// same account history rows in the same order, the same `removed`, the
    /// same exchanges told; and the graphs reach what has to stay the same:
    /// talk notes and nightly items made from the coffee turns, a coffee
    /// turn taken by another's walk, a time said again.
    #[test]
    fn a_forget_about_a_thing_takes_what_it_took_before_its_talk_notes_were_found_by_index() {
        let about = [vec!["coffee".to_owned()]];
        let person = Person::new(OWNER).unwrap();
        let (mut talk, mut nightly, mut taken_by_another, mut said_again) = (0, 0, 0, 0);
        for seed in 0..120u64 {
            let (old, new) = (
                scratch(&format!("old-{seed}")),
                scratch(&format!("new-{seed}")),
            );
            let expired = seed % 3 == 0;
            let graph = {
                let store = Days::open(options(&old), NOW).unwrap();
                let graph = seeded(&store.db, OWNER, seed, 0, 60, expired);
                // Another person's coffee talk, never reached.
                seeded(&store.db, OTHER, seed + 1000, 0, 20, false);
                graph
            };
            // The copy's directory made as a store makes it, then the
            // seeded file put in its place.
            drop(Days::open(options(&new), NOW).unwrap());
            fs::copy(old.join(DATABASE), new.join(DATABASE)).unwrap();
            let (mut a, mut b) = (
                Days::open(options(&old), NOW).unwrap(),
                Days::open(options(&new), NOW).unwrap(),
            );
            assert_eq!(a.epoch, b.epoch);
            a.unsent_asked = true;
            b.unsent_asked = true;
            let before = rows(&a.db);
            let count = |db: &Connection, query: &str| -> u64 {
                db.query_row(query, [], |r| r.get(0)).unwrap()
            };
            let said_before = count(&a.db, "SELECT count(*) FROM said_again");
            let oracle = per_turn(&mut a, &person, &about).unwrap();
            let walked = b.exchanges_forget(&person, &about).unwrap();
            assert_eq!(walked, oracle, "seed {seed}: removed");
            assert_eq!(b.take_forgot(), a.take_forgot(), "seed {seed}: told");
            assert_eq!(
                b.take_unsent(),
                a.take_unsent(),
                "seed {seed}: unsent range"
            );
            let (left_a, left_b) = (rows(&a.db), rows(&b.db));
            assert_eq!(left_b, left_a, "seed {seed}: rows left");
            assert_ne!(left_a, before, "seed {seed}: something went");
            let coffee = graph.exchanges.iter().filter(|e| e.2).count() as u64;
            if oracle < coffee {
                taken_by_another += 1;
            }
            let gone = |rids: &[i64]| {
                rids.iter().any(|rid| {
                    count(
                        &a.db,
                        &format!("SELECT count(*) FROM entries WHERE rid={rid}"),
                    ) == 0
                })
            };
            talk += u64::from(gone(&graph.talk));
            nightly += u64::from(gone(&graph.nightly));
            said_again += u64::from(count(&a.db, "SELECT count(*) FROM said_again") < said_before);
            drop((a, b));
            let _ = fs::remove_dir_all(old);
            let _ = fs::remove_dir_all(new);
        }
        assert!(
            talk > 20,
            "talk notes made from the turns went in {talk} graphs"
        );
        assert!(
            nightly > 20,
            "nightly items made from the turns went in {nightly} graphs"
        );
        assert!(
            taken_by_another > 5,
            "a coffee turn taken by another's walk in {taken_by_another} graphs"
        );
        assert!(
            said_again > 5,
            "a time said again went in {said_again} graphs"
        );
    }

    /// The first builder's privacy check on #8125: what outlives a forget
    /// about a thing is never made from the forgotten turns. No talk note,
    /// nightly item or other observation made from one stays, by sources
    /// down through what isn't an exchange (an exchange's sources are what
    /// its session was shown, not what it was made from) or a kept thing
    /// (one goes only when it is named, #3113); and no
    /// talk note or nightly item stays with an `origins` row naming one;
    /// an `origins` row naming one is a kept thing's. With exchanges gone
    /// by expiry too, so `origins` alone links some.
    #[test]
    fn what_a_forget_about_a_thing_leaves_is_never_made_from_its_turns() {
        let about = [vec!["coffee".to_owned()]];
        let person = Person::new(OWNER).unwrap();
        let mut checked = 0;
        for seed in 0..80u64 {
            let dir = scratch(&format!("privacy-{seed}"));
            let mut store = Days::open(options(&dir), NOW).unwrap();
            let graph = seeded(&store.db, OWNER, seed, 0, 60, seed % 2 == 0);
            let forgotten: Vec<i64> = graph
                .exchanges
                .iter()
                .filter(|e| e.2)
                .map(|e| e.0)
                .collect();
            let ids: Vec<u64> = graph
                .exchanges
                .iter()
                .filter(|e| e.2)
                .map(|e| e.1)
                .collect();
            // Made from them: what has one of them as a source, and so on
            // down, never an exchange or a kept thing.
            let mut made: BTreeSet<i64> = forgotten.iter().copied().collect();
            loop {
                let more: Vec<i64> = store
                    .db
                    .prepare("SELECT s.child,s.parent FROM sources s JOIN entries c ON c.rid=s.child WHERE c.kind='observation'")
                    .unwrap()
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                    .unwrap()
                    .filter_map(|row| row.ok())
                    .filter(|(child, parent)| made.contains(parent) && !made.contains(child))
                    .map(|(child, _)| child)
                    .collect();
                if more.is_empty() {
                    break;
                }
                made.extend(more);
            }
            store.exchanges_forget(&person, &about).unwrap();
            for rid in &made {
                let kind: Option<String> = store
                    .db
                    .query_row("SELECT kind FROM entries WHERE rid=?1", [rid], |r| r.get(0))
                    .optional()
                    .unwrap();
                assert_eq!(
                    kind, None,
                    "seed {seed}: row {rid}, made from a forgotten turn, stays"
                );
                checked += 1;
            }
            for id in &ids {
                let staying: Vec<(String, Option<String>, bool)> = store
                    .db
                    .prepare("SELECT e.kind,e.category,EXISTS(SELECT 1 FROM nightly_items n WHERE n.rid=e.rid) FROM origins o JOIN entries e ON e.rid=o.rid WHERE e.person=?1 AND o.origin=?2")
                    .unwrap()
                    .query_map(params![OWNER, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .unwrap()
                    .collect::<rusqlite::Result<_>>()
                    .unwrap();
                for (kind, category, night) in staying {
                    assert_eq!(
                        kind, "kept",
                        "seed {seed}: a {category:?} (nightly {night}) names forgotten turn {id}"
                    );
                }
            }
            drop(store);
            let _ = fs::remove_dir_all(dir);
        }
        assert!(
            checked > 500,
            "{checked} rows made from forgotten turns checked"
        );
    }

    /// Flat round to round (the first builder on #8125): a second 100-turn
    /// forget about a thing on the same store, after the first left more
    /// talk notes and nightly items behind and more were made, is no slower
    /// than the first, with room so a busy machine doesn't fail it.
    /// Through each turn the old walk re-joined every talk note and nightly
    /// item the person has, so it slowed as they grew (lamp-06c1, 21 Nov:
    /// 1861 ms, then 2834 ms).
    #[test]
    fn a_second_hundred_turn_forget_about_a_thing_is_no_slower_than_the_first() {
        let dir = scratch("flat");
        let mut store = Days::open(options(&dir), NOW).unwrap();
        let person = Person::new(OWNER).unwrap();
        let about = [vec!["coffee".to_owned()]];
        let mut next = 0;
        let mut round = |store: &mut Days, background: usize| -> std::time::Duration {
            // What stays: talk notes and nightly items of other talk.
            let tea: Vec<i64> = (0..background)
                .map(|n| {
                    next += 1;
                    entry(
                        &store.db,
                        OWNER,
                        next,
                        "exchange",
                        &format!("tea {n}"),
                        None,
                    )
                })
                .collect();
            for (n, pair) in tea.chunks(2).enumerate() {
                next += 1;
                let talk = entry(
                    &store.db,
                    OWNER,
                    next,
                    "observation",
                    &format!("talk {n}"),
                    Some("talk"),
                );
                next += 1;
                let night = entry(
                    &store.db,
                    OWNER,
                    next,
                    "observation",
                    &format!("night {n}"),
                    Some("episode"),
                );
                store.db.execute("INSERT INTO nightly_items(rid,person,kind,night) VALUES(?1,?2,'episode','2026-10-13')", params![night, OWNER]).unwrap();
                for rid in pair {
                    link(&store.db, talk, *rid);
                    link(&store.db, night, *rid);
                }
            }
            // The 100 turns about it, with what was made from them.
            for n in 0..100 {
                next += 1;
                let turn = entry(
                    &store.db,
                    OWNER,
                    next,
                    "exchange",
                    &format!("coffee {n}"),
                    None,
                );
                if n % 4 == 0 {
                    next += 1;
                    let talk = entry(
                        &store.db,
                        OWNER,
                        next,
                        "observation",
                        &format!("coffee talk {n}"),
                        Some("talk"),
                    );
                    link(&store.db, talk, turn);
                    next += 1;
                    let night = entry(
                        &store.db,
                        OWNER,
                        next,
                        "observation",
                        &format!("coffee night {n}"),
                        Some("fact"),
                    );
                    store.db.execute("INSERT INTO nightly_items(rid,person,kind,night) VALUES(?1,?2,'fact','2026-10-13')", params![night, OWNER]).unwrap();
                    link(&store.db, night, turn);
                }
            }
            let started = std::time::Instant::now();
            assert_eq!(store.exchanges_forget(&person, &about).unwrap(), 100);
            started.elapsed()
        };
        let first = round(&mut store, 100);
        let second = round(&mut store, 600);
        assert!(
            second <= first * 2 + std::time::Duration::from_millis(250),
            "first {first:?}, second {second:?}"
        );
        drop(store);
        let _ = fs::remove_dir_all(dir);
    }
}
