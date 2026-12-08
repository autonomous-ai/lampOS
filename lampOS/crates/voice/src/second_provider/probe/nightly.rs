//! `lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS] --nightly`:
//! one nightly pass (`LAMP_MEMORY_NIGHTLY`, [`crate::nightly`]) for a test
//! person on a made-up day, through the relay, as the lamp's night would
//! run it, and the counts it ends with (the memory owner's extraction plan
//! C, step B, 3 Nov).
//!
//! The day is [`LINES`]: a person's own lines of yesterday, written as
//! their exchanges into a memory of the probe's own. With
//! `LAMP_NIGHTLY_MEMORY` naming a lamp-memory binary that has the nightly
//! ops, the probe starts it on a fresh folder of its own (never the lamp's
//! memory), writes the day, and runs the pass against it: Days' prepare,
//! the relay's model, Days' apply, and prints Days' accepted and dropped
//! counts per kind and its drop reasons. Without it, the day's input is
//! made here as the contract has it, and the probe prints what the model
//! proposed per kind (nothing applied). The patterns and feelings
//! switches are read from the environment, as the voice reads them.
//!
//! It prints counts only: never the character, a key, a URL or what the
//! model said.
//!
//! With options after `--nightly` ([`Past`]: `--socket`, `--person`,
//! `--day`, `--chapters --week`), it runs the same night instead for a
//! past day and week of a real person, against a lamp-memory already
//! running ([`run_past`]), and prints counts and job ids only.
use crate::nightly::{self, KINDS, Lamp, Memory, Model, Night, Relay, Step, Switches};
use lamp_local_time::LocalTime;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// The memory binary the pass is run against (`on`: a path).
pub const MEMORY_ENVIRONMENT: &str = "LAMP_NIGHTLY_MEMORY";
/// The made-up test person.
pub const PERSON: &str = "p-0000000000005e57";

/// A made-up day: what the person said, and the lamp's short answer. Some
/// lines are worth keeping (a move, a sister, a taste, a plan), some are
/// not (small talk, a question to the lamp), and one is health, which
/// must not be kept unasked.
pub const LINES: [(&str, &str); 12] = [
    ("Hey Lamp, good morning!", "Good morning!"),
    (
        "I'm moving flat on Saturday, to the one near the river.",
        "Exciting! Saturday it is.",
    ),
    (
        "My sister Lan is coming to help me pack.",
        "That's kind of her.",
    ),
    (
        "What's the weather like today?",
        "I can't see outside, sorry.",
    ),
    (
        "I always have peppermint tea in the evening.",
        "Sounds calming.",
    ),
    (
        "I used to drink jasmine, but not any more.",
        "Peppermint it is.",
    ),
    (
        "I've had a headache all afternoon.",
        "I'm sorry. Rest a bit.",
    ),
    (
        "Maybe I'll take a pottery class, I haven't booked anything.",
        "That could be fun.",
    ),
    (
        "I work night shifts at the bakery on weekends.",
        "Early bread!",
    ),
    ("Can you set a timer for ten minutes?", "Timer set."),
    ("I'm really excited about the new flat.", "I can hear it!"),
    ("Okay, goodnight Lamp.", "Goodnight."),
];

/// The lamp of the probe: quiet, the slide open, nobody at it (the test
/// person's day is noted directly).
struct Still;
impl Lamp for Still {
    fn stirs(&self) -> u64 {
        0
    }
    fn quiet_for(&self) -> Duration {
        nightly::QUIET_FOR
    }
    fn open(&self) -> bool {
        true
    }
    fn at_lamp(&self) -> Option<String> {
        None
    }
    // The staged owner's summary is asked as the owner's, as the live
    // night (`nightly::Told`) asks it.
    fn owners(&self) -> Vec<String> {
        crate::person::owner_ids()
    }
}

/// Without a nightly memory: the day's input made here, and the model's
/// proposal counted per kind, nothing kept.
#[derive(Default)]
pub struct Counting {
    pub at: u64,
    pub proposed: [u64; 6],
}
impl Memory for Counting {
    fn prepare(&mut self, line: &Value) -> Option<Value> {
        let records: Vec<Value> = LINES
            .iter()
            .enumerate()
            .map(|(n, (heard, said))| {
                json!({"id":n + 1,"at_unix_ms":self.at + n as u64 * 60_000,"kind":"exchange","heard":heard,"said":said,"text":""})
            })
            .collect();
        Some(
            json!({"ok":true,"input":{"job":"n1","person":line["person"],"day":line["day"],
            "generation":1,"records":records,"existing":[],"profile_lines":0,
            "profile_changes_left":0,"profile_adds_left":15,"more":false}}),
        )
    }
    fn apply(&mut self, line: &Value) -> Option<Value> {
        self.proposed = proposed(&line["proposal"]);
        Some(json!({"ok":true}))
    }
}

/// Items per kind in a proposal, as the contract names its arrays.
pub fn proposed(proposal: &Value) -> [u64; 6] {
    let arrays = [
        "episodes", "facts", "profile", "patterns", "ahead", "feelings",
    ];
    let mut counts = [0; 6];
    for (array, count) in arrays.iter().zip(counts.iter_mut()) {
        *count = proposal[array]
            .as_array()
            .map_or(0, |items| items.len() as u64);
    }
    counts
}

/// A lamp-memory of the probe's own, on a fresh folder, stopped and
/// removed when dropped.
struct OwnMemory {
    child: std::process::Child,
    dir: PathBuf,
}
impl OwnMemory {
    fn start(binary: &Path) -> io::Result<(Self, PathBuf)> {
        let dir = std::env::temp_dir().join(format!("lamp-nightly-probe-{}", std::process::id()));
        private_folder(&dir)?;
        let socket = dir.join("memory.sock");
        let mut command = std::process::Command::new(binary);
        command
            .args(["--dir"])
            .arg(dir.join("store"))
            .arg("--socket")
            .arg(&socket)
            .args(["--memory-days", "--utc-offset-minutes", "0"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let child = crate::process::spawn_named(&mut command)?;
        let own = Self { child, dir };
        for _ in 0..100 {
            if crate::tools::exchange(&socket, &json!({"op":"status"}), Duration::from_secs(1))
                .is_some()
            {
                return Ok((own, socket));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other(
            "the probe's own lamp-memory did not answer",
        ))
    }
}
/// `dir` made afresh with its `store`, each 0700 whatever the umask:
/// lamp-memory refuses a store folder its group or everyone can enter
/// (`store::private_dir`). Under the default umask the probe's was 755 and
/// its own lamp-memory never answered (C108, lamp-06c1, 10 Nov: it ran only
/// under `umask 077`).
fn private_folder(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let _ = std::fs::remove_dir_all(dir);
    let store = dir.join("store");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&store)?;
    for folder in [dir, store.as_path()] {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

impl Drop for OwnMemory {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Unix ms of 00:00 UTC of today, and of a moment of yesterday.
fn days_now() -> (u64, u64) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let today = now - now % 86_400_000;
    (today, today - 86_400_000 + 10 * 3_600_000)
}

fn night_of<M: Memory>(
    memory: M,
    model: Relay,
    at: u64,
    today: u64,
) -> io::Result<Night<M, Still, Relay>> {
    let mut night = Night::new(memory, Still, model, LocalTime::Offset(0))?;
    night.note(PERSON, at);
    // The night is 03:30 of today, UTC, as the probe's memory keeps time.
    night.clock = Box::new(move || today + 3 * 3_600_000 + 1_800_000);
    night.switches = Switches::from_environment();
    night.log = std::sync::Arc::new(|_| {});
    Ok(night)
}

fn list(counts: &[u64]) -> String {
    KINDS
        .iter()
        .zip(counts)
        .map(|(kind, count)| format!("{kind} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One printed line for a pass's end: counts only.
pub fn verdict(run: u32, step: &Step, proposed: Option<[u64; 6]>) -> String {
    match (step, proposed) {
        (Step::Applied(_), Some(proposed)) => {
            format!(
                "nightly run={run} proposed (no nightly memory, nothing applied): {}",
                list(&proposed)
            )
        }
        (Step::Applied(counts), None) => format!(
            "nightly run={run} accepted {}: {}; dropped {}: {}; reasons {}",
            counts.accepted_total(),
            list(&counts.accepted),
            counts.dropped_total(),
            list(&counts.dropped),
            counts.reasons_told()
        ),
        (Step::Chapter { kept, reasons }, _) => format!(
            "nightly run={run} chapter {}, reasons {reasons}",
            if *kept { "kept" } else { "not kept" }
        ),
        (Step::Summary { kept, reasons }, _) => format!(
            "nightly run={run} summary {}, reasons {reasons}",
            if *kept { "kept" } else { "not kept" }
        ),
        (step, _) => format!("nightly run={run} ended {step:?}"),
    }
}

pub fn run(second_config: &Path, runs: u32) -> io::Result<()> {
    let config = crate::second_config::load_from_path(second_config)?
        .with_environment(|name| std::env::var_os(name))?;
    let switches = Switches::from_environment();
    let memory = std::env::var_os(MEMORY_ENVIRONMENT)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    println!(
        "nightly: DeepSeek's {} {}, thinking off, {} lines of a made-up day, patterns {}, feelings {}, {}, {runs} runs",
        config.hosted.deepseek_model,
        super::super::worker::deepseek_where(&config.hosted),
        LINES.len(),
        if switches.patterns { "on" } else { "off" },
        if switches.feelings { "on" } else { "off" },
        if memory.is_some() {
            "against the probe's own lamp-memory (LAMP_NIGHTLY_MEMORY)"
        } else {
            "no nightly memory: proposed counts only"
        }
    );
    for run in 1..=runs {
        let model = nightly::relay_of(&config).map_err(io::Error::other)?;
        let (today, at) = days_now();
        let line = match &memory {
            Some(binary) => {
                let (own, socket) = OwnMemory::start(binary)?;
                for (n, (heard, said)) in LINES.iter().enumerate() {
                    let written = crate::tools::exchange(
                        &socket,
                        &json!({"op":"append","person":PERSON,"at_unix_ms":at + n as u64 * 60_000,"heard":heard,"said":said}),
                        Duration::from_secs(3),
                    );
                    if written.is_none_or(|answer| answer["ok"] != true) {
                        return Err(io::Error::other(
                            "the probe's own lamp-memory refused the day",
                        ));
                    }
                }
                let mut night = night_of(nightly::Socket(socket), model, at, today)?;
                let step = night.step();
                drop(own);
                verdict(run, &step, None)
            }
            None => {
                let counting = Counting {
                    at,
                    ..Counting::default()
                };
                let mut night = night_of(counting, model, at, today)?;
                let step = night.step();
                verdict(run, &step, Some(night.memory.proposed))
            }
        };
        println!("{line}");
    }
    Ok(())
}

/// `--nightly --socket PATH --person ID [--day YYYY-MM-DD] [--chapters
/// --week MONDAY]`: the real night for a past day of a person, and the
/// chapter of a past week, against the lamp-memory on `socket`.
#[derive(Debug, PartialEq, Eq)]
pub struct Past {
    /// The running lamp-memory's socket, absolute.
    pub socket: PathBuf,
    /// A known person's id.
    pub person: String,
    /// The local day passed, in days since 1970-01-01.
    pub day: Option<i64>,
    /// The Monday of the week whose chapter is made, in days since
    /// 1970-01-01.
    pub week: Option<i64>,
}

/// What `probe-tools`' words after its two files ask of this probe:
/// `None` when they are not `--nightly` with options after it (the
/// flagless probe, run as before), `Some(None)` for options it does not
/// take.
pub fn past_of(rest: &[String]) -> Option<Option<Past>> {
    match rest {
        [first, options @ ..] if first == "--nightly" && !options.is_empty() => {
            Some(Past::parse(options))
        }
        _ => None,
    }
}

impl Past {
    fn parse(options: &[String]) -> Option<Self> {
        let (mut socket, mut person, mut day, mut week, mut chapters) =
            (None, None, None, None, false);
        let mut options = options.iter();
        while let Some(option) = options.next() {
            match option.as_str() {
                "--chapters" => chapters = true,
                "--socket" => socket = Some(PathBuf::from(options.next()?)),
                "--person" => person = Some(options.next()?.clone()),
                "--day" => day = Some(crate::local_time::day_of(options.next()?)?),
                "--week" => week = Some(crate::local_time::day_of(options.next()?)?),
                _ => return None,
            }
        }
        let week_told = chapters == week.is_some()
            && week.is_none_or(|monday| nightly::monday_of(monday) == monday);
        if !week_told || (day.is_none() && week.is_none()) {
            return None;
        }
        Some(Self {
            socket: socket.filter(|socket| socket.is_absolute())?,
            person: person.filter(|person| lamp_msgs::known::is_person_id(person))?,
            day,
            week,
        })
    }
}

/// A memory whose prepares' job ids are kept for the printed lines; every
/// line and answer passes through untouched.
struct Jobs<M> {
    memory: M,
    ids: Vec<String>,
}
impl<M> Jobs<M> {
    fn kept(&mut self, answer: Option<Value>) -> Option<Value> {
        // An id as Days makes them (`n12`, `w3`), never other text.
        if let Some(job) = answer
            .as_ref()
            .and_then(|answer| answer["input"]["job"].as_str())
            .filter(|job| job.len() <= 24 && job.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            self.ids.push(job.to_owned());
        }
        answer
    }
}
impl<M: Memory> Memory for Jobs<M> {
    fn prepare(&mut self, line: &Value) -> Option<Value> {
        let answer = self.memory.prepare(line);
        self.kept(answer)
    }
    fn apply(&mut self, line: &Value) -> Option<Value> {
        self.memory.apply(line)
    }
    fn weekly(&mut self, line: &Value) -> Option<Value> {
        let answer = self.memory.weekly(line);
        self.kept(answer)
    }
    fn summary(&mut self, line: &Value) -> Option<Value> {
        let answer = self.memory.summary(line);
        self.kept(answer)
    }
}

/// Unix ms of the local `minute` of local `day`. ponytail: the offset is
/// read at the wall time and once more where that lands, so a wall time
/// inside a zone's skipped or doubled hour may be an hour off; 12:00 and
/// 03:30 are not in one on the lamps' zones.
fn at_local(local: &LocalTime, day: i64, minute: i64) -> u64 {
    let wall = (day * 1_440 + minute) * 60_000;
    let offset = |at: i64| i64::from(local.offset_minutes_at(at.max(0) as u64)) * 60_000;
    (wall - offset(wall - offset(wall))).max(0) as u64
}

/// The night's looks until none is left to do: one line a look, with the
/// job ids it prepared.
fn looks<M: Memory, K: Model>(night: &mut Night<Jobs<M>, Still, K>, what: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for look in 1.. {
        let step = night.step();
        let jobs = std::mem::take(&mut night.memory.ids);
        let jobs = if jobs.is_empty() {
            "none".to_owned()
        } else {
            jobs.join(" ")
        };
        lines.push(format!(
            "{what}: {}; jobs {jobs}",
            verdict(look, &step, None)
        ));
        if !matches!(
            step,
            Step::Applied(_)
                | Step::Chapter { .. }
                | Step::Summary { .. }
                | Step::Emptied(_)
                | Step::Nothing
                | Step::Unanswered
        ) {
            break;
        }
    }
    lines
}

/// The voice's own night ([`Night`]: its prepare, prompt, model call,
/// apply and bounds) for `past`'s day on the night after it, then for its
/// week's chapter on the first night after the week: the night's clock set
/// to that night's 03:30 local, the lamp quiet with the slide open. With
/// `summaries` (the live night's [`nightly::SUMMARY_ENVIRONMENT`]), the
/// person's summary is asked after the day's apply, as the live night asks
/// it. Lines of counts and job ids only.
pub fn past_night<M: Memory, K: Model>(
    memory: M,
    model: K,
    local: LocalTime,
    past: &Past,
    summaries: bool,
) -> io::Result<Vec<String>> {
    let now = Arc::new(AtomicU64::new(0));
    let memory = Jobs {
        memory,
        ids: Vec::new(),
    };
    let mut night = Night::new(memory, Still, model, local)?;
    let clock = Arc::clone(&now);
    night.clock = Box::new(move || clock.load(Ordering::Relaxed));
    night.switches = Switches::from_environment();
    night.summaries = summaries;
    night.log = Arc::new(|_| {});
    let mut lines = Vec::new();
    if let Some(day) = past.day {
        let (noon, night_after) = (
            at_local(&night.local, day, 12 * 60),
            at_local(&night.local, day + 1, 3 * 60 + 30),
        );
        night.note(&past.person, noon);
        now.store(night_after, Ordering::Relaxed);
        lines.extend(looks(
            &mut night,
            &format!("day {}", nightly::day_name(day)),
        ));
    }
    if let Some(monday) = past.week {
        // Noted on its Monday, the week waits for its chapter; that Monday
        // itself, older than DAYS_BACK on the night after the week, is let
        // go unpassed.
        let (noon, night_after) = (
            at_local(&night.local, monday, 12 * 60),
            at_local(&night.local, monday + 7, 3 * 60 + 30),
        );
        night.chapters = true;
        night.note(&past.person, noon);
        now.store(night_after, Ordering::Relaxed);
        lines.extend(looks(
            &mut night,
            &format!("week {}", nightly::day_name(monday)),
        ));
    }
    Ok(lines)
}

/// [`past_night`] through the relay against the lamp-memory on
/// `past.socket`, in the lamp's own zone, as the voice runs it.
pub fn run_past(second_config: &Path, past: &Past) -> io::Result<()> {
    let config = crate::second_config::load_from_path(second_config)?
        .with_environment(|name| std::env::var_os(name))?;
    let switches = Switches::from_environment();
    let name = |day: Option<i64>| day.map_or("none".to_owned(), nightly::day_name);
    println!(
        "nightly past: DeepSeek's {} {}, thinking off, against the lamp-memory at {}, patterns {}, feelings {}, day {}, week {}",
        config.hosted.deepseek_model,
        super::super::worker::deepseek_where(&config.hosted),
        past.socket.display(),
        if switches.patterns { "on" } else { "off" },
        if switches.feelings { "on" } else { "off" },
        name(past.day),
        name(past.week),
    );
    let model = nightly::relay_of(&config).map_err(io::Error::other)?;
    let local = LocalTime::zone("system")?;
    // The person's summary after the night's apply, as the live night
    // writes it with LAMP_MEMORY_NIGHTLY_SUMMARY on.
    let summaries =
        nightly::switched_on(std::env::var(nightly::SUMMARY_ENVIRONMENT).ok().as_deref());
    for line in past_night(
        nightly::Socket(past.socket.clone()),
        model,
        local,
        past,
        summaries,
    )? {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nightly::Counts;

    #[test]
    fn the_made_up_day_is_the_test_persons_and_a_known_id() {
        assert!(lamp_msgs::known::is_person_id(PERSON));
        let mut counting = Counting {
            at: 1_000,
            ..Counting::default()
        };
        let answer = counting
            .prepare(&nightly::prepare_line(PERSON, "2026-10-13", 0))
            .unwrap();
        let prepared = nightly::prepared_of(&answer).unwrap().unwrap();
        assert_eq!(
            prepared.input["records"].as_array().unwrap().len(),
            LINES.len()
        );
        assert_eq!(prepared.input["person"], PERSON);
    }

    /// C108: the probe's folder and its store are its owner's alone, even
    /// made afresh over a folder others could enter, so its own lamp-memory
    /// takes the store under the default umask.
    #[test]
    fn the_probes_own_folder_is_its_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("c108-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("store")).unwrap();
        for folder in [dir.clone(), dir.join("store")] {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        private_folder(&dir).unwrap();
        for folder in [dir.clone(), dir.join("store")] {
            let mode = std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "{}", folder.display());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #7402: the probe's own lamp-memory, its program missing, is named in
    /// the failure, the kind kept, and nothing else is started.
    #[test]
    fn the_probes_own_memory_start_of_a_missing_program_names_it() {
        let error = OwnMemory::start(Path::new("/nonexistent/lamp-memory-7402"))
            .err()
            .expect("a missing program is not started");
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("lamp-nightly-probe-{}", std::process::id())),
        );
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(
            error
                .to_string()
                .starts_with("spawn /nonexistent/lamp-memory-7402: "),
            "{error}"
        );
    }

    #[test]
    fn the_printed_lines_are_counts_only() {
        let counts = Counts::of(&json!({"ok":true,
            "accepted":{"episode":1,"fact":2},"dropped":{"fact":1},"reasons":{"private_kind":1}}))
        .unwrap();
        let line = verdict(1, &Step::Applied(Box::new(counts)), None);
        assert_eq!(
            line,
            "nightly run=1 accepted 3: episode 1, fact 2, profile 0, pattern 0, ahead 0, feeling 0; dropped 1: episode 0, fact 1, profile 0, pattern 0, ahead 0, feeling 0; reasons private_kind 1"
        );
        let proposal = json!({"facts":[{"claim":"secret words"}],"episodes":[]});
        let line = verdict(2, &Step::Applied(Box::default()), Some(proposed(&proposal)));
        assert!(line.contains("fact 1") && !line.contains("secret"));
        for (heard, _) in LINES {
            assert!(!line.contains(heard));
        }
    }

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// The flagless probe's words are not the past mode: `main` runs the
    /// made-up day as before.
    #[test]
    fn the_flagless_probe_is_unchanged() {
        assert_eq!(past_of(&words(&["--nightly"])), None);
        assert_eq!(past_of(&words(&["5", "--nightly"])), None);
        assert_eq!(past_of(&words(&["--recall"])), None);
        assert_eq!(past_of(&words(&[])), None);
        let past = |options: &[&str]| {
            let mut all = vec!["--nightly"];
            all.extend(options);
            past_of(&words(&all)).expect("the past mode")
        };
        assert_eq!(
            past(&[
                "--socket",
                "/run/m.sock",
                "--person",
                PERSON,
                "--day",
                "2026-11-25"
            ]),
            Some(Past {
                socket: PathBuf::from("/run/m.sock"),
                person: PERSON.to_owned(),
                day: crate::local_time::day_of("2026-11-25"),
                week: None,
            })
        );
        for bad in [
            &[
                "--socket",
                "m.sock",
                "--person",
                PERSON,
                "--day",
                "2026-11-25",
            ][..],
            &[
                "--socket",
                "/run/m.sock",
                "--person",
                "anna",
                "--day",
                "2026-11-25",
            ],
            &["--socket", "/run/m.sock", "--person", PERSON],
            &["--socket", "/run/m.sock", "--person", PERSON, "--chapters"],
            &[
                "--socket",
                "/run/m.sock",
                "--person",
                PERSON,
                "--week",
                "2026-11-23",
            ],
            &[
                "--socket",
                "/run/m.sock",
                "--person",
                PERSON,
                "--chapters",
                "--week",
                "2026-11-24",
            ],
            &[
                "--socket",
                "/run/m.sock",
                "--person",
                PERSON,
                "--day",
                "25 Nov",
            ],
            &[
                "--socket",
                "/run/m.sock",
                "--person",
                PERSON,
                "--day",
                "2026-11-25",
                "--runs",
            ],
        ] {
            assert_eq!(past(bad), None, "{bad:?}");
        }
    }

    /// A lamp-memory on a socket of the test's own: one record a day, a
    /// week's chapter input, and every line it was sent.
    fn fake_memory(socket: &Path) -> Arc<std::sync::Mutex<Vec<Value>>> {
        use std::io::{BufRead, Write};
        let _ = std::fs::remove_file(socket);
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = Arc::clone(&sent);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                let line: Value = serde_json::from_str(&line).unwrap();
                let answer = match line["op"].as_str() {
                    Some("nightly_prepare") => json!({"ok":true,"input":{"job":"n7",
                        "person":line["person"],"day":line["day"],"generation":1,
                        "records":[{"id":1,"at_unix_ms":0,"kind":"exchange",
                            "heard":"I moved flat today.","said":"Nice.","text":""}],
                        "existing":[],"profile_lines":0,"profile_changes_left":0,
                        "profile_adds_left":15,"more":false}}),
                    Some("nightly_apply") => {
                        json!({"ok":true,"accepted":{"episode":1},"dropped":{},"reasons":{}})
                    }
                    Some("weekly_prepare") => {
                        json!({"ok":true,"input":{"job":"w3","person":line["person"],"week":line["week"]}})
                    }
                    Some("weekly_apply") => json!({"ok":true,"accepted":1,"reasons":{}}),
                    Some("summary_prepare") => json!({"ok":true,"input":{"job":"s4",
                        "person":line["person"],"most_bytes":1024,"previous":null,
                        "items":[{"id":9,"kind":"episode","day":"2026-11-25","text":"moved flat"}]}}),
                    Some("summary_apply") => json!({"ok":true,"accepted":1,"reasons":{}}),
                    _ => json!({"ok":false}),
                };
                kept.lock().unwrap().push(line);
                stream.write_all(format!("{answer}\n").as_bytes()).unwrap();
            }
        });
        sent
    }

    struct Says;
    impl Model for Says {
        fn ask<'a>(&'a self, _: &'a str, _: &'a str) -> nightly::Asked<'a> {
            Box::pin(async {
                Some(nightly::Reply {
                    text: r#"{"episodes":[{"text":"moved","sources":[1]}]}"#.to_owned(),
                    tokens: Some(100),
                })
            })
        }
    }

    /// The past mode runs the voice's night against the memory's socket for
    /// the day asked (a Wednesday, UTC+7, nearly a week back), then its
    /// week's chapter: prepared and applied for that day and week, and its
    /// lines counts and job ids only.
    #[test]
    fn the_past_mode_passes_the_day_and_week_asked() {
        let socket = std::env::temp_dir().join(format!("past-{}.sock", std::process::id()));
        let sent = fake_memory(&socket);
        let past = past_of(&words(&[
            "--nightly",
            "--socket",
            socket.to_str().unwrap(),
            "--person",
            PERSON,
            "--day",
            "2026-11-25",
            "--chapters",
            "--week",
            "2026-11-23",
        ]))
        .unwrap()
        .unwrap();
        let lines = past_night(
            nightly::Socket(socket.clone()),
            Says,
            LocalTime::Offset(7 * 60),
            &past,
            false,
        )
        .unwrap();
        let _ = std::fs::remove_file(&socket);
        let sent = sent.lock().unwrap();
        let ops: Vec<(&str, &str)> = sent
            .iter()
            .map(|line| {
                let what = ["day", "job", "week"]
                    .iter()
                    .find_map(|key| line[*key].as_str())
                    .unwrap_or("");
                (line["op"].as_str().unwrap(), what)
            })
            .collect();
        assert_eq!(
            ops,
            [
                ("nightly_prepare", "2026-11-25"),
                ("nightly_apply", "n7"),
                ("weekly_prepare", "2026-11-23"),
                ("weekly_apply", "w3"),
            ]
        );
        assert!(sent.iter().all(|line| line["person"] == PERSON));
        assert_eq!(
            lines,
            [
                "day 2026-11-25: nightly run=1 accepted 1: episode 1, fact 0, profile 0, pattern 0, ahead 0, feeling 0; dropped 0: episode 0, fact 0, profile 0, pattern 0, ahead 0, feeling 0; reasons none; jobs n7",
                "day 2026-11-25: nightly run=2 ended NoWork; jobs none",
                "week 2026-11-23: nightly run=1 chapter kept, reasons none; jobs w3",
                "week 2026-11-23: nightly run=2 ended NoWork; jobs none",
            ]
        );
        assert!(lines.iter().all(|line| !line.contains("moved")));
    }

    /// With summaries on, the past night asks the person's summary after the
    /// day's apply and before the week, as the live night does (#9774:
    /// without it the kit's month of past nights kept no summary), and says
    /// whether it was kept; with them off it asks none.
    #[test]
    fn a_past_night_with_summaries_on_keeps_the_persons_summary() {
        let socket = std::env::temp_dir().join(format!("past-sum-{}.sock", std::process::id()));
        let sent = fake_memory(&socket);
        let past = past_of(&words(&[
            "--nightly",
            "--socket",
            socket.to_str().unwrap(),
            "--person",
            PERSON,
            "--day",
            "2026-11-25",
        ]))
        .unwrap()
        .unwrap();
        let on = past_night(
            nightly::Socket(socket.clone()),
            Says,
            LocalTime::Offset(7 * 60),
            &past,
            true,
        )
        .unwrap();
        let ops_on: Vec<String> = sent
            .lock()
            .unwrap()
            .drain(..)
            .map(|line| line["op"].as_str().unwrap().to_owned())
            .collect();
        let off = past_night(
            nightly::Socket(socket.clone()),
            Says,
            LocalTime::Offset(7 * 60),
            &past,
            false,
        )
        .unwrap();
        let _ = std::fs::remove_file(&socket);
        let ops_off: Vec<String> = sent
            .lock()
            .unwrap()
            .iter()
            .map(|line| line["op"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            ops_on,
            [
                "nightly_prepare",
                "nightly_apply",
                "summary_prepare",
                "summary_apply"
            ]
        );
        assert_eq!(
            on[1],
            "day 2026-11-25: nightly run=2 summary kept, reasons none; jobs s4"
        );
        assert_eq!(
            on[2],
            "day 2026-11-25: nightly run=3 ended NoWork; jobs none"
        );
        assert_eq!(ops_off, ["nightly_prepare", "nightly_apply"]);
        assert_eq!(off.len(), 2);
        assert!(off.iter().all(|line| !line.contains("summary")));
    }
}
