//! `lamp-vision-eval`: the identity session's runner, and its scorer
//! (`docs/vision-eval.md`).

use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::fs::OpenOptionsExt,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use lamp_vision_eval::{
    agree::{self, Agreement},
    attention,
    bands::{self, Bands},
    input::{Input, STOP},
    labels::{self, Labels},
    looks::Look,
    read_jsonl,
    score::{self, Score, Seen},
    script::{self, Do, Event, MOST_MINUTES, Person, SCREEN, Script},
    settle::{self, ASK_AFTER_MS, FIXED_S, NO_LOOKS_MS, Settle, Shows},
};

const USAGE: &str = "lamp-vision-eval session --people ID:enrolled|stranger[:glasses],... [--day N] [--remember] [--script guided|solo|empty|attention] [--minutes N] [--photo-minutes M] [--from STEP] [--who-socket PATH] [--out DIR]
lamp-vision-eval score [--as-stamped] [--arrivals] SESSION_DIR...
lamp-vision-eval bands [--as-stamped] SESSION_DIR...
lamp-vision-eval agree SESSION_DIR [--replayed DIR]
lamp-vision-eval attention SESSION_DIR [--replayed DIR] [--settle-s S]

session runs the identity script (docs/vision-eval.md) beside an eyes recording (lamp-eyes
--record on): it shows each person each step, waits the step's seconds or for Enter when
someone sits down or leaves, and stamps every step and change of the seat in timeline.jsonl
in --out (by default the newest folder under /var/lib/lampos-eyes/record, 0600, made new).
With --remember (day 1), each enrolled person is first remembered by the eyes through
--who-socket ({\"remember\":ID}), once one clear face sits still in the recording's looks (one
face a tenth of the picture high or more, nobody else in view, its detector score 0.80 or more,
clear of the picture's edges, still for 2 s, and 5 s after the step began; counted down on the
screen, or a fixed 8 s when no look can be read). IDs are never names: 1 to 16 letters, as PA
or SB (the eyes remember only letters). --day says which day this is (1 by default; 2 for the next
day's light). Typing stop and Enter at any moment ends the session there; --from STEP, in a
new recording with the same options, goes on from that step of the first person's script
(asking them to sit down first when they would be seated). --script solo runs one person alone for about 20 minutes (docs/vision-eval.md, \"Alone at
the lamp\"): they press Enter themselves, and a beep ends each countdown. --script empty
(\"Nobody at the lamp\") has the one person leave, then watches the empty desk for --minutes
(60 by default), after --photo-minutes with a printed generated face alone on it if asked.
--script attention (scholes-P3, docs/vision-eval.md, \"The attention set\") runs one enrolled
person through facing, turned, talking and silent steps, with a colleague asked in for the
steps tagged two; score it with attention below, after lamp-eyes-replay --attention on.
Where the seat changes hands with a generated face, the seat is stamped empty from the step's
start: the face goes up or down a few seconds before Enter.

score reads each session folder's timeline.jsonl and looks.jsonl and prints the identity
rubric for them together, with the seat empty from the start of each step where it changes
hands with a generated face (--as-stamped: as the timeline says; --arrivals: each known
person's arrival as the pictures time it); bands prints the same-person and impostor likeness
bands and the true and false accepts at each bar from 0.250 to 0.500. agree compares a replay of the session
(lamp-eyes-replay, in SESSION_DIR/replay unless --replayed names it) with what the lamp decided:
per look within the session (faces, near face, likeness, path, name held) and per second (the
answer score reads); the replay is trusted at 99 % of seconds or more. attention scores an
attention session (--script attention, replayed with lamp-eyes-replay --attention on): each
look's speaking for the tallest face, against its step's tags (speaks or silent), counted from
--settle-s (3) after the step's stamp; caught is yes in talking steps and false is yes in silent
ones, with the steps tagged two (a colleague in view) also given apart.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("session") => session(&args[1..]),
        Some("score") => score_command(&args[1..]),
        Some("bands") => bands_command(&args[1..]),
        Some("agree") => agree_command(&args[1..]),
        Some("attention") => attention_command(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Where a session's labels go and how they are stamped.
struct Timeline {
    file: fs::File,
}

impl Timeline {
    fn open(folder: &Path) -> Result<Self, String> {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(folder.join("timeline.jsonl"))
            .map_err(|error| format!("{}: {error}", folder.join("timeline.jsonl").display()))?;
        Ok(Self { file })
    }

    fn now() -> (u64, u64) {
        (unix_ms(), lamp_ipc::monotonic_us())
    }

    /// A step began for `person`.
    fn step(&mut self, person: &Person, step: &str, tags: &[&str]) -> Result<(), String> {
        let (at_unix_ms, at_us) = Self::now();
        self.write(&Event::Step {
            at_unix_ms,
            at_us,
            person: person.id.clone(),
            step: step.to_owned(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        })
    }

    /// The seat is now `who`'s, or empty.
    fn seat(&mut self, who: Option<&str>) -> Result<(), String> {
        let (at_unix_ms, at_us) = Self::now();
        self.write(&Event::Seat {
            at_unix_ms,
            at_us,
            who: who.map(str::to_owned),
        })
    }

    fn write(&mut self, event: &Event) -> Result<(), String> {
        let line = serde_json::to_string(event).map_err(|error| error.to_string())?;
        writeln!(self.file, "{line}")
            .and_then(|()| self.file.flush())
            .map_err(|error| error.to_string())
    }
}

/// The newest recording folder under `root`.
fn newest(root: &Path) -> Result<PathBuf, String> {
    fs::read_dir(root)
        .map_err(|error| format!("{}: {error}", root.display()))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("looks.jsonl").is_file())
        .filter_map(|entry| {
            Some((
                entry.file_name().to_str()?.parse::<u64>().ok()?,
                entry.path(),
            ))
        })
        .max_by_key(|(started, _)| *started)
        .map(|(_, path)| path)
        .ok_or_else(|| {
            format!(
                "no recording under {}: start lamp-eyes with --record on first",
                root.display()
            )
        })
}

fn session(args: &[String]) -> Result<(), String> {
    let (mut people, mut day, mut remember) = (Vec::new(), 1, false);
    let mut who_socket = PathBuf::from("/run/lampos-eyes/who.sock");
    let (mut out, mut from, mut chosen) = (None, None, Script::Guided);
    let (mut minutes, mut photo_minutes) = (None, None);
    let read_minutes = |key: &str, value: &str| -> Result<u32, String> {
        value
            .parse::<u32>()
            .ok()
            .filter(|minutes| (1..=MOST_MINUTES).contains(minutes))
            .ok_or_else(|| format!("{key} is a number of minutes from 1 to {MOST_MINUTES}"))
    };
    let mut rest = args.iter();
    while let Some(key) = rest.next() {
        let mut value = || {
            rest.next()
                .ok_or_else(|| format!("{key} needs a value\n\n{USAGE}"))
        };
        match key.as_str() {
            "--people" => {
                people = value()?
                    .split(',')
                    .map(Person::parse)
                    .collect::<Result<_, _>>()?;
            }
            "--day" => {
                day = value()?
                    .parse()
                    .map_err(|_| "--day is a number".to_owned())?
            }
            "--remember" => remember = true,
            "--who-socket" => who_socket = PathBuf::from(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--script" => chosen = Script::parse(value()?)?,
            "--minutes" => minutes = Some(read_minutes(key, value()?)?),
            "--photo-minutes" => photo_minutes = Some(read_minutes(key, value()?)?),
            "--from" => {
                from = Some(
                    value()?
                        .parse::<usize>()
                        .map_err(|_| "--from is a step's number".to_owned())?,
                );
            }
            _ => return Err(format!("{key}: not known\n\n{USAGE}")),
        }
    }
    if people.is_empty() {
        return Err(format!("--people is required\n\n{USAGE}"));
    }
    match &mut chosen {
        Script::Empty {
            minutes: empty,
            photo_minutes: photo,
        } => {
            *empty = minutes.unwrap_or(*empty);
            *photo = photo_minutes;
        }
        _ if minutes.is_some() || photo_minutes.is_some() => {
            return Err("--minutes and --photo-minutes are for --script empty".to_owned());
        }
        _ => {}
    }
    if chosen != Script::Guided && people.len() != 1 {
        return Err("--script solo, empty or attention is for one person (attention's colleague is asked in, not listed)".to_owned());
    }
    if let Some(from) = from {
        // Checked before anything is stamped.
        script::resume(&chosen.steps(&people[0], remember), from)?;
    }
    let folder = match out {
        Some(folder) => folder,
        None => newest(Path::new("/var/lib/lampos-eyes/record"))?,
    };
    let mut timeline = Timeline::open(&folder)?;
    println!("Labels in {}", folder.display());
    let (at_unix_ms, at_us) = Timeline::now();
    timeline.write(&Event::Begin {
        at_unix_ms,
        at_us,
        day,
        people: people.clone(),
    })?;
    let input = Input::start(BufReader::new(io::stdin()));
    for (place, person) in people.iter().enumerate() {
        let steps = chosen.steps(person, remember);
        let (first, seated) = match from.take() {
            Some(from) => script::resume(&steps, from)?,
            None => (0, false),
        };
        if seated {
            // Resumed where the person sits: stamp them sitting down again.
            println!(
                "\n[{}] before step {}: Sit down in the seat.",
                person.id,
                first + 1
            );
            timeline.step(person, "arrive", &[])?;
            if !enter(&input)? {
                return stopped(
                    &mut timeline,
                    &people[place..],
                    first + 1,
                    remember,
                    day,
                    chosen,
                );
            }
            timeline.seat(Some(&person.id))?;
        }
        for (index, step) in steps.iter().enumerate().skip(first) {
            println!(
                "\n[{}] step {} of {}: {}",
                person.id,
                index + 1,
                steps.len(),
                step.say
            );
            timeline.step(person, step.name, step.tags)?;
            if script::hands_over(&steps, index) {
                // The generated face goes up or down before Enter: nobody's
                // seat until then.
                timeline.seat(None)?;
            }
            let went_on = match step.action {
                Do::Timed(seconds) => count_down(seconds, &input),
                Do::Arrive | Do::Leave | Do::Screen => {
                    let went_on = enter(&input)?;
                    if went_on {
                        timeline.seat(match step.action {
                            Do::Arrive => Some(&person.id),
                            Do::Screen => Some(SCREEN),
                            _ => None,
                        })?;
                    }
                    went_on
                }
                Do::Remember => remember_person(
                    &mut timeline,
                    &input,
                    &who_socket,
                    &folder.join("looks.jsonl"),
                    person,
                )?,
                Do::Confirm => enter(&input)?,
                Do::GoNow(seconds) => {
                    let went_on = enter(&input)?;
                    if went_on {
                        println!("  Go now.");
                        if !count_down(seconds, &input) {
                            false
                        } else {
                            timeline.seat(None)?;
                            true
                        }
                    } else {
                        false
                    }
                }
            };
            if !went_on {
                return stopped(
                    &mut timeline,
                    &people[place..],
                    index + 1,
                    remember,
                    day,
                    chosen,
                );
            }
        }
    }
    let (at_unix_ms, at_us) = Timeline::now();
    timeline.write(&Event::End { at_unix_ms, at_us })?;
    println!("\nThe session is over. Stop the eyes' recording now.");
    Ok(())
}

/// Wait for Enter once a person has sat down or left; false when `stop` was
/// typed (or input ended) instead. Lines typed before the prompt are
/// thrown away.
fn enter(input: &Input) -> Result<bool, String> {
    if input.stopped() {
        return Ok(false);
    }
    print!("  Press Enter the moment it is done (or type {STOP}). ");
    io::stdout().flush().map_err(|error| error.to_string())?;
    Ok(input.line().is_some_and(|line| line != STOP))
}

/// Ask the eyes to remember `person` until they do, the person skips it, or
/// stops; false when stopped. Each ask waits first for one clear face sitting
/// still in the recording's `looks` ([`settle_face`]).
fn remember_person(
    timeline: &mut Timeline,
    input: &Input,
    who_socket: &Path,
    looks: &Path,
    person: &Person,
) -> Result<bool, String> {
    loop {
        match settle_face(input, looks, &person.id)? {
            Settled::Ready => {}
            Settled::Skip => return Ok(true),
            Settled::Stop => return Ok(false),
        }
        let answer = ask_to_remember(who_socket, &person.id);
        let (at_unix_ms, at_us) = Timeline::now();
        timeline.write(&Event::Remembered {
            at_unix_ms,
            at_us,
            who: person.id.clone(),
            answer: answer.clone(),
        })?;
        println!("  The eyes answered: {answer}");
        if !answer.contains("error") {
            return Ok(true);
        }
        let _ = input.stopped();
        print!("  Not remembered. Enter to try again, or type skip or {STOP}: ");
        io::stdout().flush().map_err(|error| error.to_string())?;
        match input.line().as_deref() {
            Some("skip") => return Ok(true),
            Some(STOP) | None => return Ok(false),
            Some(_) => {}
        }
    }
}

/// What came of the wait before remembering.
enum Settled {
    Ready,
    Skip,
    Stop,
}

/// Wait until one clear face sits still in the recording's `looks`, as the
/// eyes write them (`settle.rs`, docs/vision-eval.md "Remembering a
/// person"): at least 5 s from now, the last 2 s still, the countdown and
/// what is wrong shown where the person can read them. When no look can be
/// read (no recording in the session's folder), a fixed wait of
/// [`FIXED_S`] s counted down instead.
fn settle_face(input: &Input, looks: &Path, id: &str) -> Result<Settled, String> {
    println!("  {id} alone in the seat: sit, face the lamp, the other person out of view.");
    let flush = || io::stdout().flush().map_err(|error| error.to_string());
    let mut started = unix_ms();
    let mut tail = settle::Tail::at_end(looks).ok();
    let mut wait = Settle::new(started);
    let mut any = false;
    loop {
        if input.stopped() {
            println!();
            return Ok(Settled::Stop);
        }
        let now = unix_ms();
        if let Some(reading) = tail.as_mut() {
            match reading.looks() {
                Ok(read) => {
                    any |= !read.is_empty();
                    read.iter().for_each(|look| wait.look(look));
                }
                Err(_) => tail = None,
            }
        }
        let waited = now.saturating_sub(started);
        if tail.is_none() || (!any && waited >= NO_LOOKS_MS) {
            println!(
                "\r  No look from the eyes' recording in {}: a fixed wait of {FIXED_S} s.",
                looks.display()
            );
            let left = u64::from(FIXED_S).saturating_sub(waited / 1_000).max(1);
            return Ok(
                if count_down(u32::try_from(left).unwrap_or(FIXED_S), input) {
                    Settled::Ready
                } else {
                    Settled::Stop
                },
            );
        }
        let line = match wait.left_ms(now) {
            Some(0) => {
                println!("\r  Clear and still: the lamp remembers you now.{:30}", "");
                return Ok(Settled::Ready);
            }
            Some(left) => format!("hold still: remembering in {} s", left.div_ceil(1_000)),
            None => format!(
                "waiting: {}",
                wait.last()
                    .map_or_else(|| "no look yet".to_owned(), Shows::say)
            ),
        };
        print!("\r  {line:<72}");
        flush()?;
        if waited >= ASK_AFTER_MS {
            print!(
                "\n  No clear face for a minute. Enter to wait again, or type now (remember as it \
                 is), skip or {STOP}: "
            );
            flush()?;
            match input.line().as_deref() {
                Some("now") => return Ok(Settled::Ready),
                Some("skip") => return Ok(Settled::Skip),
                Some(STOP) | None => return Ok(Settled::Stop),
                Some(_) => {
                    // The looks written while the prompt waited are not this wait's.
                    if let Some(reading) = tail.as_mut() {
                        let _ = reading.looks();
                    }
                    started = unix_ms();
                    wait = Settle::new(started);
                }
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// End a session that was stopped at `step`: its labels end now, and the
/// person is told how to go on from that step.
fn stopped(
    timeline: &mut Timeline,
    rest: &[Person],
    step: usize,
    remember: bool,
    day: u32,
    chosen: Script,
) -> Result<(), String> {
    let (at_unix_ms, at_us) = Timeline::now();
    timeline.write(&Event::End { at_unix_ms, at_us })?;
    let people = rest.iter().map(Person::text).collect::<Vec<_>>().join(",");
    println!(
        "\n\nStopped at step {step}: the labels end here. Stop the eyes' recording now. To go on \
         later, start a new recording and run the session with\n  --people {people} --day {day}{} \
         --from {step}{}",
        if remember { " --remember" } else { "" },
        chosen.args()
    );
    Ok(())
}

/// Count `seconds` down; false when `stop` was typed meanwhile.
fn count_down(seconds: u32, input: &Input) -> bool {
    for left in (1..=seconds).rev() {
        print!("\r  {left:>3} s left ");
        let _ = io::stdout().flush();
        for _ in 0..10 {
            if input.stopped() {
                return false;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    // A beep: someone out of view hears when the time is up.
    println!("\r  done        \x07");
    true
}

/// Ask the eyes to remember `id`; their one-line answer, or what failed.
fn ask_to_remember(socket: &Path, id: &str) -> String {
    let asked = || -> io::Result<String> {
        let mut stream = UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        let ask = serde_json::json!({ "remember": id });
        writeln!(stream, "{ask}")?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(answer.trim().to_owned())
    };
    asked().unwrap_or_else(|error| format!("{{\"error\":\"{error}\"}}"))
}

/// Read one session folder: its labels, with the seat empty from the start
/// of each step where it changes hands with a generated face unless
/// `as_stamped`, its looks, and how many such steps there were.
fn read_session(folder: &Path, as_stamped: bool) -> Result<(Labels, Vec<Look>, usize), String> {
    let mut events: Vec<Event> = read_jsonl(&folder.join("timeline.jsonl"))?;
    let looks: Vec<Look> = read_jsonl(&folder.join("looks.jsonl"))?;
    let mut emptied = 0;
    if !as_stamped {
        (events, emptied) = labels::empty_hand_overs(&events);
    }
    let labels =
        Labels::from_events(&events).map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok((labels, looks, emptied))
}

/// The options before the session folders, and the folders.
fn options<'a>(args: &'a [String], known: &[&str]) -> Result<(Vec<&'a str>, &'a [String]), String> {
    let folders = args
        .iter()
        .position(|arg| !arg.starts_with("--"))
        .unwrap_or(args.len());
    let flags: Vec<&str> = args[..folders].iter().map(String::as_str).collect();
    if let Some(unknown) = flags.iter().find(|flag| !known.contains(flag)) {
        return Err(format!("{unknown}: not known\n\n{USAGE}"));
    }
    if folders == args.len() {
        return Err(USAGE.to_owned());
    }
    Ok((flags, &args[folders..]))
}

fn score_command(args: &[String]) -> Result<(), String> {
    let (flags, folders) = options(args, &["--as-stamped", "--arrivals"])?;
    let as_stamped = flags.contains(&"--as-stamped");
    let mut total = Score::default();
    for folder in folders {
        let (labels, looks, emptied) = read_session(Path::new(folder), as_stamped)?;
        let scored = score::score(&labels, &looks);
        println!(
            "{folder}: day {}, {} people, {} looks, {:.1} min{}",
            labels.day,
            labels.people.len(),
            looks.len(),
            (labels.end_ms - labels.start_ms) as f64 / 60_000.0,
            if as_stamped {
                ", the seat as stamped".to_owned()
            } else {
                format!(", the seat empty from the start of {emptied} hand-over steps")
            }
        );
        if flags.contains(&"--arrivals") {
            print_arrivals(&labels, &scored);
        }
        total.add(&scored);
    }
    println!("\n| Row | Measured | Bar | Met |\n|---|---|---|---|");
    for row in total.rows() {
        let met = match row.met {
            Some(true) => "yes",
            Some(false) => "**no**",
            None => "–",
        };
        println!("| {} | {} | {} | {met} |", row.metric, row.value, row.bar);
    }
    Ok(())
}

/// Each known person's arrival: when they were stamped seated, and how the
/// pictures time it.
fn print_arrivals(labels: &Labels, scored: &Score) {
    let at = |ms: u64| (ms.saturating_sub(labels.start_ms)) as f64 / 1_000.0;
    for arrival in &scored.arrivals {
        let seen = match arrival.seen {
            Seen::Timed { start_ms, named } => format!(
                "in view from {:+.1} s; {}",
                at(start_ms) - at(arrival.at_ms),
                named.map_or_else(
                    || "never named".to_owned(),
                    |named| format!("named {named:.1} s later")
                )
            ),
            Seen::HeldThrough { start_ms } => format!(
                "in view from {:+.1} s; the name held through",
                at(start_ms) - at(arrival.at_ms)
            ),
            Seen::InView => "in view all the search: not timed".to_owned(),
            Seen::Unseen => "never in view: not timed".to_owned(),
            Seen::Enrolment => "enrolment: not timed".to_owned(),
        };
        println!(
            "  {} sat at {:.1} s ({}): {seen}",
            arrival.who,
            at(arrival.at_ms),
            arrival.step
        );
    }
}

fn bands_command(args: &[String]) -> Result<(), String> {
    let (flags, folders) = options(args, &["--as-stamped"])?;
    let mut total = Bands::default();
    for folder in folders {
        let (labels, looks, _) = read_session(Path::new(folder), flags.contains(&"--as-stamped"))?;
        total.add(&bands::bands(&labels, &looks));
    }
    let show = |name: &str, values: &[f32]| match bands::quantiles(values) {
        Some([least, p5, p50, p95, most]) => println!(
            "{name}: {} checks, least {least:.3}, p5 {p5:.3}, median {p50:.3}, p95 {p95:.3}, most {most:.3}",
            values.len()
        ),
        None => println!("{name}: no checks"),
    };
    show("Same person", &total.same);
    show("Impostor", &total.impostor);
    println!("\n| Bar | True accepts | False accepts |\n|---|---|---|");
    for step in 0..=10 {
        let bar = 0.25 + 0.025 * step as f32;
        let (accept, false_accept) = total.at(bar);
        let percent = |share: Option<f64>| {
            share.map_or_else(|| "–".to_owned(), |share| format!("{:.1} %", share * 100.0))
        };
        println!(
            "| {bar:.3} | {} | {} |",
            percent(accept),
            percent(false_accept)
        );
    }
    Ok(())
}

fn agree_command(args: &[String]) -> Result<(), String> {
    let (folder, replayed) = match args {
        [folder] => (PathBuf::from(folder), PathBuf::from(folder).join("replay")),
        [folder, flag, replayed] if flag == "--replayed" => {
            (PathBuf::from(folder), PathBuf::from(replayed))
        }
        _ => return Err(USAGE.to_owned()),
    };
    let (labels, recorded, _) = read_session(&folder, false)?;
    let replay: Vec<Look> = read_jsonl(&replayed.join("looks.jsonl"))?;
    let agreement = agree::agree(&labels, &recorded, &replay);
    print_agreement(&folder, &replayed, &agreement);
    Ok(())
}

fn attention_command(args: &[String]) -> Result<(), String> {
    let mut rest = args.iter();
    let folder = PathBuf::from(rest.next().ok_or_else(|| USAGE.to_owned())?);
    let (mut replayed, mut settle_us) = (folder.join("replay"), attention::SETTLE_US);
    while let Some(key) = rest.next() {
        let value = rest
            .next()
            .ok_or_else(|| format!("{key} needs a value\n\n{USAGE}"))?;
        match key.as_str() {
            "--replayed" => replayed = PathBuf::from(value),
            "--settle-s" => {
                let seconds: f64 = value
                    .parse()
                    .map_err(|_| format!("--settle-s: seconds, not {value}"))?;
                if !(0.0..=60.0).contains(&seconds) {
                    return Err(format!("--settle-s: 0 to 60, not {value}"));
                }
                settle_us = (seconds * 1e6) as u64;
            }
            _ => return Err(format!("{key}: not known\n\n{USAGE}")),
        }
    }
    let events: Vec<Event> = read_jsonl(&folder.join("timeline.jsonl"))?;
    let looks: Vec<attention::Look> = read_jsonl(&replayed.join("attention.jsonl"))?;
    let report = attention::score(&events, &looks, settle_us);
    println!(
        "{}: {} looks replayed in {}, counted from {:.1} s after each step's stamp",
        folder.display(),
        looks.len(),
        replayed.display(),
        settle_us as f64 / 1e6
    );
    println!(
        "\n| Step | Expects | Two | Looks | yes | unknown | no face |\n|---|---|---|---|---|---|---|"
    );
    for counts in &report.steps {
        println!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            counts.step,
            if counts.talking { "talking" } else { "silent" },
            if counts.two { "yes" } else { "" },
            counts.looks,
            counts.yes,
            counts.unknown,
            counts.no_face
        );
    }
    let share = |(part, whole): (u64, u64)| {
        if whole == 0 {
            "–".to_owned()
        } else {
            format!(
                "{part} of {whole} ({:.1} %)",
                part as f64 / whole as f64 * 100.0
            )
        }
    };
    for (label, with_two) in [("all steps", true), ("without the two-person steps", false)] {
        let (caught, false_) = report.totals(with_two);
        println!(
            "\n{label}: caught {}, false {}",
            share(caught),
            share(false_)
        );
    }
    Ok(())
}

fn print_agreement(folder: &Path, replayed: &Path, agreement: &Agreement) {
    let share = |part: u32, whole: u32| {
        if whole == 0 {
            "–".to_owned()
        } else {
            format!(
                "{part} of {whole} ({:.1} %)",
                f64::from(part) / f64::from(whole) * 100.0
            )
        }
    };
    println!("{}: replayed in {}", folder.display(), replayed.display());
    println!(
        "Per look, {} in the session:\n  faces, boxes within {}: {} (the most a box moved: {:.4})\n  near face: {}\n  checks on both: {}; likeness within {}: {} (the most apart: {:.4})\n  path: {}\n  name held: {}",
        agreement.looks,
        agree::BOX_WITHIN,
        share(agreement.faces, agreement.looks),
        agreement.most_box,
        share(agreement.near, agreement.looks),
        agreement.checks,
        agree::LIKENESS_WITHIN,
        share(agreement.likeness, agreement.checks),
        agreement.most_likeness,
        share(agreement.paths, agreement.checks),
        share(agreement.known, agreement.looks),
    );
    println!(
        "Per second: the answer the same in {}: {}",
        share(agreement.seconds_same, agreement.seconds),
        if agreement.trusted() {
            "trusted (99 % or more)"
        } else {
            "**not trusted** (under 99 %)"
        }
    );
    let kinds = agreement.by_kind();
    if kinds.is_empty() {
        println!("No look differs.");
        return;
    }
    let counted: Vec<String> = kinds
        .iter()
        .map(|(kind, count)| format!("{} {count}", kind.name()))
        .collect();
    println!(
        "Looks that differ, by where they first do: {}",
        counted.join(", ")
    );
    for difference in agreement.differences.iter().take(12) {
        println!(
            "  look {}: {}: the lamp {}, the replay {}",
            difference.look,
            difference.kind.name(),
            difference.recorded,
            difference.replayed
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_come_before_the_folders() {
        let args: Vec<String> = ["--as-stamped", "--arrivals", "a", "b"]
            .map(str::to_owned)
            .into();
        let (flags, folders) = options(&args, &["--as-stamped", "--arrivals"]).unwrap();
        assert_eq!(flags, ["--as-stamped", "--arrivals"]);
        assert_eq!(folders, ["a", "b"]);
        // Bands takes no --arrivals; a folder is required.
        assert!(options(&args, &["--as-stamped"]).is_err());
        assert!(options(&args[..2], &["--as-stamped", "--arrivals"]).is_err());
        let (flags, folders) = options(&args[2..], &[]).unwrap();
        assert!(flags.is_empty() && folders.len() == 2);
    }
}
