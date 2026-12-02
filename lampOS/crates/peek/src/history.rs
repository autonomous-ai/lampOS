//! The timeline's turns kept across a restart (#9211), as V1's Flow
//! Monitor kept 7 days: in monitor mode only, one line in
//! `$STATE_DIRECTORY/turns.jsonl` (the unit's `StateDirectory=lampos-peek`,
//! `/var/lib/lampos-peek`, 0700; the file 0600) for each turn once it is
//! over, the same [`Entry`] the page shows, with its task's agent; words
//! only of a turn the lamp answered or began itself ([`as_kept`], the first
//! builder's third condition). Kept [`KEEP_MS`] (7 days) and at most
//! [`MOST_BYTES`] (32 MB), whichever comes first: enforced at start
//! ([`History::load`]), at least every [`TIDY_EVERY_MS`] (an hour) with or
//! without turns ([`History::tidy`]), and the size on every append; the
//! file is written again without the old lines. Read back at start into
//! the timeline (the newest [`crate::timeline::KEPT`]) and paged by
//! `/history` ([`page`]). Outside monitor mode the file is removed at start
//! ([`forget`]), by the unit before that (`ExecStartPre=`), and by root's
//! helper at the owner's Off; nothing is written. It never leaves the lamp.
//!
//! The appends are made on a thread of their own ([`spawn`]), from a
//! bounded queue the watcher never waits on: a full disk, or a file that
//! can't be written or read, is said once in the journal and the live
//! page goes on.
use crate::timeline::{Entry, Step};
use lamp_msgs::TurnVerdict;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Where systemd says the unit's `StateDirectory=` is. Unset (a run by
/// hand, the tests' binary), no history is kept.
pub const STATE_DIRECTORY: &str = "STATE_DIRECTORY";
/// The file in it.
pub const FILE: &str = "turns.jsonl";
/// How long a turn is kept, by its first step: 7 days, as V1 kept its
/// flow events.
pub const KEEP_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// How often the writer enforces [`KEEP_MS`] and [`MOST_BYTES`], turns or
/// none: hourly, so a line past 7 days is gone within the hour, and a lamp
/// in steady use writes the file again at most once an hour for age. Lines
/// older than [`KEEP_MS`] are never read back or shown.
pub const TIDY_EVERY_MS: u64 = 60 * 60 * 1000;
/// The most bytes the file holds: past it, the oldest lines go until it
/// is three quarters of it, so it is written again once per 8 MB of
/// turns, not on every one.
pub const MOST_BYTES: u64 = 32 * 1024 * 1024;
/// The turns on one page of `/history`.
pub const PAGE: usize = 50;
/// The most turns waiting to be written: past it, a turn waits in the
/// timeline for the next second ([`crate::timeline::Timeline::store_finished`]).
pub const QUEUE: usize = 64;

/// Now, in milliseconds since 1970.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The file being written again: beside it, then renamed over it.
fn fresh_path(path: &Path) -> PathBuf {
    path.with_extension("jsonl.new")
}

/// A line read as a turn, or none when it does not read (cut by a full
/// disk, say).
fn read(line: &[u8]) -> Option<Entry> {
    serde_json::from_slice(line).ok()
}

/// Whether a turn begun at `start` is still kept at `now`.
fn within(start: u64, now: u64) -> bool {
    now.saturating_sub(start) <= KEEP_MS
}

/// `entry` as the kept file holds it (the first builder's third condition
/// on #9211): the words heard and said, and its agent's arguments and
/// results, only of a turn the lamp answered (`voice/turn` answered, never
/// held back) or began itself (no words heard: what it said is its own).
/// A turn it held, room talk or the 20 s window not taken, or one with no
/// verdict, keeps its steps, times, decision and reason, never a word: a
/// guest talking near the lamp is not kept for 7 days.
pub fn as_kept(entry: &Entry) -> Entry {
    let mut kept = entry.clone();
    let verdict = |wanted: TurnVerdict| {
        entry
            .steps
            .iter()
            .any(|(_, step)| *step == Step::Understood(wanted))
    };
    let heard = entry
        .steps
        .iter()
        .any(|(_, step)| matches!(step, Step::Heard(_)));
    let own = !verdict(TurnVerdict::HeldBack) && (verdict(TurnVerdict::Answered) || !heard);
    if own {
        return kept;
    }
    for (_, step) in &mut kept.steps {
        match step {
            Step::Heard(words) | Step::Said(words) => *words = None,
            // Its exchange with the model keeps its tools and times only.
            Step::Exchanged(exchange) => *exchange = exchange.clone().without_words(),
            _ => {}
        }
    }
    if let Some(agent) = &mut kept.agent {
        for step in agent.steps.iter_mut().chain(&mut agent.end) {
            step.args.clear();
            step.result.clear();
        }
    }
    kept
}

/// Remove the kept turns: outside monitor mode, at start. A file already
/// gone is fine; any other failure is said.
pub fn forget(path: &Path) {
    for path in [path.to_path_buf(), fresh_path(path)] {
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("lamp-peek: the kept turns could not be removed: {error}");
        }
    }
}

/// What a kept turn is, for the Turns tab and `/history` (#9211).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Words heard: someone spoke.
    Voice,
    /// No words heard: the lamp began it (a reminder, task news, a written
    /// turn), or its line was heard under another request.
    Lamp,
    /// A task made outside a voice turn ([`Entry::own_task`]).
    Task,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Voice, Kind::Lamp, Kind::Task];

    pub fn of(entry: &Entry) -> Self {
        if entry.own_task.is_some() {
            Kind::Task
        } else if entry
            .steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Heard(_)))
        {
            Kind::Voice
        } else {
            Kind::Lamp
        }
    }

    /// Its name in an address: `voice`, `lamp`, `task`.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Voice => "voice",
            Kind::Lamp => "lamp",
            Kind::Task => "task",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// What the page calls it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Voice => "voice turns",
            Kind::Lamp => "begun by the lamp",
            Kind::Task => "tasks",
        }
    }
}

/// The UTC day of `unix_ms`, as `YYYY-MM-DD` (the civil calendar from a
/// day count, Howard Hinnant's `civil_from_days`).
pub fn day(unix_ms: u64) -> String {
    let z = (unix_ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// How many turns are kept, by UTC day and kind: what the Turns tab lists.
pub type Counts = BTreeMap<(String, Kind), usize>;

/// Which kept turns `/history` shows: of one day, of one kind, or all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub day: Option<String>,
    pub kind: Option<Kind>,
}

impl Filter {
    fn takes(&self, entry: &Entry) -> bool {
        self.day
            .as_ref()
            .is_none_or(|wanted| *wanted == day(entry.start()))
            && self.kind.is_none_or(|kind| kind == Kind::of(entry))
    }

    /// Its part of an address, `day=…&kind=…&`, or nothing.
    pub fn query(&self) -> String {
        let mut query = String::new();
        if let Some(day) = &self.day {
            query.push_str(&format!("day={day}&"));
        }
        if let Some(kind) = self.kind {
            query.push_str(&format!("kind={}&", kind.name()));
        }
        query
    }
}

/// The kept turns' file, as this process last wrote it.
#[derive(Debug)]
pub struct History {
    path: PathBuf,
    most_bytes: u64,
    /// Its size, as last read or written.
    bytes: u64,
    /// The first step of its oldest turn, as far as is known.
    oldest: Option<u64>,
    /// Its turns by day and kind, for the Turns tab.
    counts: Arc<Mutex<Counts>>,
}

impl History {
    /// The file at `path`, at most `most_bytes` ([`MOST_BYTES`] on a lamp).
    /// Nothing is read or written yet.
    pub fn new(path: PathBuf, most_bytes: u64) -> Self {
        Self {
            path,
            most_bytes,
            bytes: 0,
            oldest: None,
            counts: Arc::default(),
        }
    }

    /// Its turns by day and kind, as it keeps them up to date.
    pub fn counts(&self) -> Arc<Mutex<Counts>> {
        Arc::clone(&self.counts)
    }

    fn counted(&self) -> std::sync::MutexGuard<'_, Counts> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The newest `most` turns kept and still within [`KEEP_MS`] at `now`,
    /// oldest first, a line that does not read skipped, every one counted
    /// by day and kind; then the file written again when a turn in it is
    /// past 7 days or it is past `most_bytes` ([`Self::tidy`]). No file is
    /// no turn; one that can't be read is said, and no turn.
    // ponytail: parses the whole file once at start (32 MB at most) to count
    // it; keep the counts beside it if a lamp's start is ever slow.
    pub fn load(&mut self, now: u64, most: usize) -> Vec<Entry> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => {
                eprintln!("lamp-peek: the kept turns can't be read: {error}");
                return Vec::new();
            }
        };
        let (mut newest, mut counts, mut first) = (VecDeque::new(), Counts::new(), None);
        for line in BufReader::new(file).split(b'\n') {
            let line = match line {
                Ok(line) => line,
                Err(error) => {
                    eprintln!("lamp-peek: the kept turns can't be read: {error}");
                    break;
                }
            };
            let Some(entry) = read(&line) else {
                continue;
            };
            let start = entry.start();
            first.get_or_insert(start);
            if !within(start, now) {
                continue;
            }
            *counts.entry((day(start), Kind::of(&entry))).or_default() += 1;
            newest.push_back(entry);
            if newest.len() > most {
                newest.pop_front();
            }
        }
        self.bytes = fs::metadata(&self.path).map_or(0, |meta| meta.len());
        self.oldest = first;
        *self.counted() = counts;
        if let Err(error) = self.tidy(now) {
            eprintln!("lamp-peek: the kept turns could not be pruned: {error}");
        }
        newest.into()
    }

    /// Append `entry` as one line, as [`as_kept`] has it (the file made
    /// 0600), then, when the file is past `most_bytes`, write it again
    /// without the oldest lines. No fsync for a line: a turn lost to a power
    /// cut is a page's line, not the lamp's state.
    pub fn append(&mut self, entry: &Entry, now: u64) -> io::Result<()> {
        let mut line = serde_json::to_vec(&as_kept(entry))?;
        line.push(b'\n');
        OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.path)?
            .write_all(&line)?;
        self.bytes += line.len() as u64;
        let start = entry.start();
        self.oldest = Some(self.oldest.map_or(start, |oldest| oldest.min(start)));
        *self
            .counted()
            .entry((day(start), Kind::of(entry)))
            .or_default() += 1;
        if self.bytes > self.most_bytes {
            self.prune(now)?;
        }
        Ok(())
    }

    /// Enforce both bounds at `now`: write the file again when its oldest
    /// turn is past [`KEEP_MS`] or it is past `most_bytes`; else nothing.
    pub fn tidy(&mut self, now: u64) -> io::Result<()> {
        let old = self.oldest.is_some_and(|oldest| !within(oldest, now));
        if old || self.bytes > self.most_bytes {
            self.prune(now)?;
        }
        Ok(())
    }

    /// Write the file again with only the turns within [`KEEP_MS`] at `now`
    /// that read, and, past `most_bytes`, only the newest of them that fit
    /// in three quarters of it: to a file beside it, synced, then renamed
    /// over it, so a stop or a power cut leaves the old file or the new.
    /// The counts are those of what is kept.
    fn prune(&mut self, now: u64) -> io::Result<()> {
        let text = fs::read(&self.path)?;
        let fresh: Vec<(u64, Kind, &[u8])> = text
            .split(|byte| *byte == b'\n')
            .filter_map(|line| read(line).map(|entry| (entry.start(), Kind::of(&entry), line)))
            .filter(|(start, _, _)| within(*start, now))
            .collect();
        let total: u64 = fresh.iter().map(|(_, _, line)| line.len() as u64 + 1).sum();
        let room = if total > self.most_bytes {
            self.most_bytes / 4 * 3
        } else {
            total
        };
        let (mut from, mut bytes) = (fresh.len(), 0);
        while from > 0 && bytes + (fresh[from - 1].2.len() as u64) < room {
            from -= 1;
            bytes += fresh[from].2.len() as u64 + 1;
        }
        let kept = &fresh[from..];
        let new = fresh_path(&self.path);
        // Made new, 0600: one left behind keeps no other mode.
        if let Err(error) = fs::remove_file(&new)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&new)?;
        for (_, _, line) in kept {
            file.write_all(line)?;
            file.write_all(b"\n")?;
        }
        file.sync_all()?;
        fs::rename(&new, &self.path)?;
        self.bytes = bytes;
        self.oldest = kept.iter().map(|(start, _, _)| *start).min();
        let mut counts = Counts::new();
        for (start, kind, _) in kept {
            *counts.entry((day(*start), *kind)).or_default() += 1;
        }
        *self.counted() = counts;
        Ok(())
    }
}

/// Some of the file's lines, as [`tail`] reads them.
#[derive(Debug, Default)]
struct Tail {
    /// Oldest first.
    lines: Vec<Vec<u8>>,
    /// How many lines `keep` took.
    total: usize,
}

/// The lines `keep` takes but the `skip` newest, at most `count` of them,
/// oldest first. Read through once, never holding more than `skip +
/// count` lines.
// ponytail: reads the whole file for any page (32 MB at most), and parses
// each line for a filter; seek from the end if a lamp's page is ever slow.
fn tail(path: &Path, skip: usize, count: usize, keep: impl Fn(&[u8]) -> bool) -> io::Result<Tail> {
    let most = skip.saturating_add(count);
    let mut ring = VecDeque::new();
    let mut tail = Tail::default();
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        let line = line?;
        if line.is_empty() || !keep(&line) {
            continue;
        }
        tail.total += 1;
        ring.push_back(line);
        if ring.len() > most {
            ring.pop_front();
        }
    }
    let shown = ring.len().saturating_sub(skip);
    tail.lines = ring.into_iter().take(shown).collect();
    Ok(tail)
}

/// Page `page` of the kept turns at `now`, newest first, [`PAGE`] a page
/// (page 0 the newest), a line that does not read skipped; and whether
/// older pages are there. No file is no turn.
pub fn page(path: &Path, page: usize, now: u64) -> io::Result<(Vec<Entry>, bool)> {
    page_where(path, page, now, &Filter::default())
}

/// [`page`] of the turns `filter` takes: of one day, of one kind.
pub fn page_where(
    path: &Path,
    page: usize,
    now: u64,
    filter: &Filter,
) -> io::Result<(Vec<Entry>, bool)> {
    let skip = page.saturating_mul(PAGE);
    let all = *filter == Filter::default();
    let keep = |line: &[u8]| {
        all || read(line).is_some_and(|entry| within(entry.start(), now) && filter.takes(&entry))
    };
    let tail = match tail(path, skip, PAGE, keep) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), false)),
        other => other?,
    };
    let entries = tail
        .lines
        .iter()
        .rev()
        .filter_map(|line| read(line))
        .filter(|entry| within(entry.start(), now))
        .collect();
    Ok((entries, tail.total > skip.saturating_add(PAGE)))
}

/// How long the writer waits for a turn at `now` when it last tidied at
/// `tidied`: until the next [`TIDY_EVERY_MS`] is due, and not at all once
/// it is.
fn until_tidy(now: u64, tidied: u64) -> Duration {
    Duration::from_millis(TIDY_EVERY_MS.saturating_sub(now.saturating_sub(tidied)))
}

/// The writer: a thread that appends each turn sent, in order, and
/// [`History::tidy`]s every [`TIDY_EVERY_MS`] whether or not a turn came,
/// until every sender is gone. A failed write is said once, until one
/// succeeds again, and never stops the thread.
pub fn spawn(mut history: History) -> io::Result<(SyncSender<Entry>, JoinHandle<()>)> {
    let (sender, turns) = sync_channel::<Entry>(QUEUE);
    let writing = thread::Builder::new()
        .name("lamp-peek-history".into())
        .spawn(move || {
            let mut failing = false;
            let mut tidied = now_unix_ms();
            loop {
                let came = turns.recv_timeout(until_tidy(now_unix_ms(), tidied));
                let now = now_unix_ms();
                let written = match came {
                    Ok(entry) => history.append(&entry, now),
                    Err(RecvTimeoutError::Timeout) => Ok(()),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let written = written.and_then(|()| {
                    if until_tidy(now, tidied).is_zero() {
                        tidied = now;
                        history.tidy(now)
                    } else {
                        Ok(())
                    }
                });
                match written {
                    Ok(()) => failing = false,
                    Err(error) if !failing => {
                        failing = true;
                        eprintln!("lamp-peek: the kept turns could not be written: {error}");
                    }
                    Err(_) => {}
                }
            }
        })?;
    Ok((sender, writing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Agent;
    use lamp_msgs::{StepKind, TaskStep};
    use std::os::unix::fs::PermissionsExt;

    /// A folder of the test's own.
    fn folder(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("lamp-peek-history-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// A turn heard at `start` with its words, answered, and said.
    fn turn(request: u64, start: u64) -> Entry {
        Entry {
            request,
            steps: vec![
                (start, Step::Heard(Some(format!("words of turn {request}")))),
                (start + 100, Step::Understood(TurnVerdict::Answered)),
                (start + 900, Step::Said(Some("said <b>back</b>".into()))),
            ],
            ended_at: Some(start + 900),
            agent: None,
            skill_run: None,
            own_task: None,
        }
    }

    fn lines(path: &Path) -> usize {
        fs::read_to_string(path).unwrap().lines().count()
    }

    fn requests(entries: &[Entry]) -> Vec<u64> {
        entries.iter().map(|entry| entry.request).collect()
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_bounds_are_seven_days_32_mb_and_an_hour() {
        assert_eq!(KEEP_MS, 604_800_000);
        assert_eq!(MOST_BYTES, 33_554_432);
        assert_eq!(TIDY_EVERY_MS, 3_600_000);
        assert_eq!(PAGE, 50);
    }

    /// A new history on the same file, as after a restart, reads back the
    /// turns the last one wrote, words and all, in a 0600 file.
    #[test]
    fn kept_turns_are_read_back_after_a_restart() {
        let root = folder("restart");
        let path = root.join(FILE);
        let mut history = History::new(path.clone(), MOST_BYTES);
        let turns: Vec<Entry> = (1..=3)
            .map(|request| turn(request, request * 10_000))
            .collect();
        for entry in &turns {
            history.append(entry, 40_000).unwrap();
        }
        assert_eq!(mode(&path), 0o600);
        let mut again = History::new(path.clone(), MOST_BYTES);
        assert_eq!(again.load(40_000, 500), turns);
        // Only the newest asked for.
        assert_eq!(again.load(40_000, 2), turns[1..]);
        // And a turn appended after it follows them.
        again.append(&turn(4, 40_000), 41_000).unwrap();
        assert_eq!(History::new(path, MOST_BYTES).load(41_000, 500).len(), 4);
        fs::remove_dir_all(root).unwrap();
    }

    /// On a fake clock: a turn past 7 days is never read back or paged;
    /// an append leaves it, and the hourly tidy, turns or none, writes the
    /// file again without it.
    #[test]
    fn the_hourly_tidy_drops_a_turn_older_than_seven_days() {
        let root = folder("days");
        let path = root.join(FILE);
        let mut history = History::new(path.clone(), MOST_BYTES);
        history.append(&turn(1, 0), 1_000).unwrap();
        history.append(&turn(2, KEEP_MS), KEEP_MS + 1_000).unwrap();
        let now = KEEP_MS + 2_000;
        history.append(&turn(3, now), now).unwrap();
        assert_eq!(lines(&path), 3);
        assert_eq!(page(&path, 0, now).unwrap().0.len(), 2);
        // Within 7 days, the tidy changes nothing.
        history.tidy(KEEP_MS).unwrap();
        assert_eq!(lines(&path), 3);
        history.tidy(now).unwrap();
        assert_eq!(lines(&path), 2);
        assert_eq!(mode(&path), 0o600);
        let kept = History::new(path.clone(), MOST_BYTES).load(now, 500);
        assert_eq!(requests(&kept), [2, 3]);
        assert!(!fresh_path(&path).exists());
        // The writer's wait: the rest of the hour, none once it is due.
        assert_eq!(
            until_tidy(1_000, 1_000),
            Duration::from_millis(TIDY_EVERY_MS)
        );
        assert_eq!(
            until_tidy(1_000 + TIDY_EVERY_MS - 5, 1_000),
            Duration::from_millis(5)
        );
        assert!(until_tidy(1_000 + TIDY_EVERY_MS, 1_000).is_zero());
        fs::remove_dir_all(root).unwrap();
    }

    /// At start the bounds are enforced before anything is read back: a
    /// turn past 7 days, and a file past its cap, are written again.
    #[test]
    fn the_bounds_are_enforced_at_start() {
        let root = folder("start");
        let path = root.join(FILE);
        let mut history = History::new(path.clone(), MOST_BYTES);
        for request in 1..=40 {
            history
                .append(&turn(request, request * 1_000), 50_000)
                .unwrap();
        }
        let size = fs::metadata(&path).unwrap().len();
        // Days later the first ten are past 7 days.
        let now = KEEP_MS + 10_500;
        let kept = History::new(path.clone(), MOST_BYTES).load(now, 500);
        assert_eq!(requests(&kept), (11..=40).collect::<Vec<_>>());
        assert_eq!(lines(&path), 30);
        // A smaller cap at start: three quarters of it kept, the newest.
        let cap = size / 4;
        let kept = History::new(path.clone(), cap).load(now, 500);
        assert!(fs::metadata(&path).unwrap().len() <= cap / 4 * 3);
        assert_eq!(kept.last().map(|entry| entry.request), Some(40));
        assert_eq!(mode(&path), 0o600);
        fs::remove_dir_all(root).unwrap();
    }

    /// With a cap of 4 KB, the file never stays past it: the oldest lines
    /// go until it is three quarters of it, and the newest stay. A `.new`
    /// left behind with another mode is made again 0600.
    #[test]
    fn at_the_size_cap_the_oldest_turns_go() {
        let root = folder("cap");
        let path = root.join(FILE);
        fs::write(fresh_path(&path), b"left").unwrap();
        fs::set_permissions(fresh_path(&path), fs::Permissions::from_mode(0o644)).unwrap();
        let cap = 4_096;
        let mut history = History::new(path.clone(), cap);
        for request in 1..=100 {
            history
                .append(&turn(request, request * 1_000), 200_000)
                .unwrap();
            assert!(fs::metadata(&path).unwrap().len() <= cap, "after {request}");
        }
        let kept = History::new(path.clone(), cap).load(200_000, 500);
        assert!(kept.len() > 5 && kept.len() < 100, "{}", kept.len());
        assert_eq!(kept.last().map(|entry| entry.request), Some(100));
        let requests = requests(&kept);
        assert!(
            requests.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{requests:?}"
        );
        assert_eq!(mode(&path), 0o600);
        fs::remove_dir_all(root).unwrap();
    }

    /// Only the lamp's own turns keep their words (the first builder's
    /// third condition): a turn held back, one with no verdict, keeps its
    /// steps and times and no word, nor its agent's; an answered one, and
    /// one the lamp began itself, keep theirs.
    #[test]
    fn only_the_lamps_own_turns_keep_their_words() {
        let root = folder("held");
        let path = root.join(FILE);
        let mut held = turn(1, 1_000);
        held.steps[1].1 = Step::Understood(TurnVerdict::HeldBack);
        held.agent = Some(Agent {
            steps: vec![TaskStep {
                task: 5,
                engine: "openclaw".into(),
                n: 1,
                at_unix_ms: 1_200,
                kind: StepKind::Call,
                tool: "look".into(),
                args: "a guest's words".into(),
                result: "more words".into(),
                ok: None,
                store_id: None,
            }],
            ..Agent::default()
        });
        // Its exchange with the model, words and all, as monitor mode
        // takes it from the words socket: kept with no word.
        let exchange = lamp_msgs::VoiceExchange {
            request: 1,
            calls: vec![lamp_msgs::ExchangeCall {
                name: "weather".into(),
                args: Some(lamp_msgs::ExchangeWords::of("a guest's city")),
                result: Some(lamp_msgs::ExchangeWords::of("a guest's weather")),
            }],
            words_ms: Some(300),
            cue_ms: None,
            chat_first_ms: Some(900),
            first_answer_audio_ms: None,
            sent: Some(lamp_msgs::ExchangeWords::of("a guest's line")),
            reply: Some(lamp_msgs::ExchangeWords::of("a reply to a guest")),
        };
        held.steps.push((1_150, Step::Exchanged(exchange.clone())));
        let mut unjudged = turn(2, 2_000);
        unjudged.steps.remove(1);
        let answered = turn(3, 3_000);
        let own = Entry {
            request: 4,
            steps: vec![(4_000, Step::Said(Some("Time to stretch.".into())))],
            ended_at: Some(4_000),
            agent: None,
            skill_run: None,
            own_task: None,
        };
        let mut history = History::new(path.clone(), MOST_BYTES);
        for entry in [&held, &unjudged, &answered, &own] {
            history.append(entry, 5_000).unwrap();
        }
        let text = fs::read_to_string(&path).unwrap();
        for gone in [
            "words of turn 1",
            "words of turn 2",
            "a guest",
            "more words",
        ] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        assert!(!text.contains("a reply to a guest"), "{text}");
        let back = History::new(path, MOST_BYTES).load(5_000, 500);
        assert_eq!(
            back[0].steps,
            [
                (1_000, Step::Heard(None)),
                (1_100, Step::Understood(TurnVerdict::HeldBack)),
                (1_900, Step::Said(None)),
                (1_150, Step::Exchanged(exchange.without_words())),
            ]
        );
        let agent = back[0].agent.as_ref().unwrap();
        assert_eq!(
            (agent.steps[0].tool.as_str(), agent.steps[0].args.as_str()),
            ("look", "")
        );
        assert_eq!(back[1].steps[0].1, Step::Heard(None));
        assert_eq!(back[2], answered);
        assert_eq!(back[3], own);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_day_is_its_utc_date() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400_000), "2000-02-29");
        assert_eq!(day(1_764_547_200_000 - 1), "2025-11-30");
        assert_eq!(day(1_764_547_200_000), "2025-12-01");
        assert_eq!(day(4_107_542_400_000), "2100-03-01");
    }

    /// The Turns tab's counts (#9211): each kept turn by its UTC day and
    /// kind (words heard, begun by the lamp, a task's own card), kept up
    /// on append, read again at start and after a prune; `/history` pages
    /// a day's or a kind's turns alone.
    #[test]
    fn kept_turns_are_counted_and_paged_by_day_and_kind() {
        let root = folder("kinds");
        let path = root.join(FILE);
        let first = 1_764_547_200_000 - 60_000;
        let second = 1_764_547_200_000 + 60_000;
        let lamp = |request: u64, at: u64| Entry {
            request,
            steps: vec![(at, Step::Said(Some("Time to stretch.".into())))],
            ended_at: Some(at),
            agent: None,
            skill_run: None,
            own_task: None,
        };
        let task = Entry {
            request: 0,
            steps: vec![(second + 5_000, Step::Did("task 102 seen".into()))],
            ended_at: None,
            agent: None,
            skill_run: None,
            own_task: Some(102),
        };
        let mut history = History::new(path.clone(), MOST_BYTES);
        let counts = history.counts();
        for entry in [
            turn(1, first),
            lamp(2, first + 1_000),
            turn(3, second),
            lamp(4, second + 1_000),
            task,
            turn(5, second + 9_000),
        ] {
            history.append(&entry, second + 10_000).unwrap();
        }
        let expected: Counts = [
            (("2025-11-30".to_owned(), Kind::Voice), 1),
            (("2025-11-30".to_owned(), Kind::Lamp), 1),
            (("2025-12-01".to_owned(), Kind::Voice), 2),
            (("2025-12-01".to_owned(), Kind::Lamp), 1),
            (("2025-12-01".to_owned(), Kind::Task), 1),
        ]
        .into_iter()
        .collect();
        assert_eq!(*counts.lock().unwrap(), expected);
        let mut again = History::new(path.clone(), MOST_BYTES);
        again.load(second + 10_000, 500);
        assert_eq!(*again.counts().lock().unwrap(), expected);
        // Days later, the first day past 7 days: pruned, and counted so.
        let later = first + KEEP_MS + 30_000;
        again.tidy(later).unwrap();
        assert_eq!(
            again
                .counts()
                .lock()
                .unwrap()
                .keys()
                .map(|(day, _)| day.as_str())
                .collect::<Vec<_>>(),
            ["2025-12-01", "2025-12-01", "2025-12-01"]
        );
        let paged = |filter: Filter| {
            let (entries, more) = page_where(&path, 0, second + 10_000, &filter).unwrap();
            (requests(&entries), more)
        };
        let day = |day: &str| Some(day.to_owned());
        assert_eq!(
            paged(Filter {
                day: day("2025-12-01"),
                kind: Some(Kind::Voice)
            }),
            (vec![5, 3], false)
        );
        assert_eq!(
            paged(Filter {
                day: None,
                kind: Some(Kind::Task)
            }),
            (vec![0], false)
        );
        assert_eq!(
            paged(Filter {
                day: day("2025-12-01"),
                kind: None
            }),
            (vec![5, 0, 4, 3], false)
        );
        assert_eq!(Kind::named("lamp"), Some(Kind::Lamp));
        assert_eq!(Kind::named("?"), None);
        assert_eq!(
            Filter {
                day: day("2025-12-01"),
                kind: Some(Kind::Task)
            }
            .query(),
            "day=2025-12-01&kind=task&"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// `/history`'s pages: newest first, [`PAGE`] a page, and whether
    /// older ones are there.
    #[test]
    fn the_history_pages_newest_first() {
        let root = folder("pages");
        let path = root.join(FILE);
        assert_eq!(page(&path, 0, 0).unwrap(), (Vec::new(), false));
        let mut history = History::new(path.clone(), MOST_BYTES);
        for request in 1..=120 {
            history
                .append(&turn(request, request * 1_000), 200_000)
                .unwrap();
        }
        let paged = |at: usize| {
            let (entries, more) = page(&path, at, 200_000).unwrap();
            (requests(&entries), more)
        };
        assert_eq!(paged(0), ((71..=120).rev().collect(), true));
        assert_eq!(paged(1), ((21..=70).rev().collect(), true));
        assert_eq!(paged(2), ((1..=20).rev().collect(), false));
        assert_eq!(paged(3), (Vec::new(), false));
        assert_eq!(paged(usize::MAX), (Vec::new(), false));
        fs::remove_dir_all(root).unwrap();
    }

    /// A line that does not read, or half a line a full disk left, is
    /// skipped; the turns around it are read.
    #[test]
    fn a_line_that_does_not_read_is_skipped() {
        let root = folder("malformed");
        let path = root.join(FILE);
        let mut history = History::new(path.clone(), MOST_BYTES);
        history.append(&turn(1, 1_000), 5_000).unwrap();
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"not a turn\n{\"request\":2,\"steps\":[[\n\xff\xfe\n")
            .unwrap();
        history.append(&turn(3, 3_000), 5_000).unwrap();
        let read = History::new(path.clone(), MOST_BYTES).load(5_000, 500);
        assert_eq!(requests(&read), [1, 3]);
        let (paged, more) = page(&path, 0, 5_000).unwrap();
        assert_eq!(requests(&paged), [3, 1]);
        assert!(!more);
        fs::remove_dir_all(root).unwrap();
    }

    /// Outside monitor mode the file, and a half-written one beside it,
    /// are removed; with none there, nothing is said or made.
    #[test]
    fn forget_removes_the_kept_turns() {
        let root = folder("forget");
        let path = root.join(FILE);
        History::new(path.clone(), MOST_BYTES)
            .append(&turn(1, 1_000), 2_000)
            .unwrap();
        fs::write(fresh_path(&path), b"half").unwrap();
        forget(&path);
        assert!(!path.exists() && !fresh_path(&path).exists());
        forget(&path);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    /// A file that can't be written is said, and the writer goes on: the
    /// next turn is written once it can be.
    #[test]
    fn a_failed_append_never_stops_the_writer() {
        let root = folder("fails");
        let path = root.join("missing").join(FILE);
        let (sender, writing) = spawn(History::new(path.clone(), MOST_BYTES)).unwrap();
        sender.send(turn(1, now_unix_ms())).unwrap();
        sender.send(turn(2, now_unix_ms())).unwrap();
        // Time for both to fail before the folder is there.
        thread::sleep(Duration::from_millis(300));
        fs::create_dir_all(root.join("missing")).unwrap();
        sender.send(turn(3, now_unix_ms())).unwrap();
        drop(sender);
        writing.join().unwrap();
        let kept = History::new(path, MOST_BYTES).load(now_unix_ms(), 500);
        assert_eq!(kept.last().map(|entry| entry.request), Some(3));
        fs::remove_dir_all(root).unwrap();
    }
}
