//! `pai-eyes-replay`: a recording made with `pai-eyes --record on` run
//! through the eyes' own code on a laptop, so a change to detection,
//! recognition or the identity decision can be measured on the lamp's own
//! frames (scholes-P1, `docs/vision-eval.md`, "Replay").
//!
//! For each recorded look it decodes the frame, finds the faces, gives them
//! their passing ids and keeps the sitter's judge as the bus does, updates
//! the hold as the look loop does, and, where the recorded look had a
//! recognition check, reads the near face's print and decides with
//! `identity::check`. Clocks come from each look's `at_us`. It writes one
//! line per look in the recording's own format, beside a copy of the
//! session's `timeline.jsonl`, so `pai-vision-eval score` and `agree` read
//! the replay as they read the lamp.

use std::{
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use pai_eyes::{
    activity,
    bus_out::{self, Ids},
    faces::{Detector, Face},
    identity,
    picture::Picture,
    record,
    who::{self, Held, NEAR_ENOUGH, People, Recent, Recogniser, Takeover},
};
use serde::Deserialize;

const USAGE: &str = "pai-eyes-replay --recording DIR --people FILE --models DIR [--unit FILE] [--gate LIMITS] [--bars BARS] [--cache FILE] [--decode zune|turbo] [--out DIR]
pai-eyes-replay --asd DIR --visual ONNX --audio ONNX --head BIN [--out DIR] [--lookahead FRAMES] [--interpolate on|off] [--hop-ms MS] [--every N] [--region on|off] [--arrive-fps N] [--jitter-us US]

Runs a recording made with pai-eyes --record on (DIR/looks.jsonl and DIR/frames/) through
the eyes' own detection, passing ids, hold and identity decision, a check where the recorded
look had one, clocks from each look's at_us. --people is the session's people file as it was
after its enrolment: with someone remembered in the recording, nobody is known until the look
after the last one that was taking their prints (the eyes keep them as that look ends),
everyone in the file from then on; with none, everyone from the start. --models holds face_detection_yunet_2023mar.onnx and
face_recognition_sface_2021dec.onnx. --unit is the eyes' unit file whose Environment= lines
set the switches the decision reads (PAI_FACE_STICKY and the rest); without it they are read
from this process's environment, as the eyes read them. --gate turns PAI_FACE_MISMATCH_LETS_GO
on with other limits than the product's, for tuning: after=K,below=L,score=S,eyes=PX,turn=DEG,
tilt=DEG,any=N (the slow rule's count, 0 never),anyscore=S (its score floor),
anyeyes=PX and anyturn=DEG (the front it counts, 8 and 45; 0 and 180 count any),
awayms=MS (a face away from the one held uncounted while they were seen within it, 3000; 0 counts it), each optional. --bars sets other bars than the product's, for tuning: same=L (a match,
0.363), rematch=L (T7's, 0.30), hold=L (a miss still like them, and the mismatch's bar, 0.30),
sticky=S (the sticky hold from the held face's last sighting, 30), each optional, over
PAI_FACE_STRICT_MATCH's when the unit turns that on. --decode turbo decodes each frame whole with
libjpeg-turbo (pai_eyes::look_decode::whole, the look's decode with the gaze on) in place of
zune-jpeg's (zune, the default). --cache FILE
keeps each look's faces and the near face's print at a check (owner-only; prints are a
person's): read when it is there, so detection and recognition run once per recording, written
when it is not. Writes looks.jsonl, one line per look in the recording's format,
checks.jsonl, one line per check with the near face's score, eye distance, turn and tilt, its
likeness and path, a copy of timeline.jsonl and of the people file, in --out (DIR/replay by
default, made new).

With --asd, a recording at 25 frames a second (DIR/frames.bin, DIR/faces.jsonl and DIR/mfcc.f32,
pai_eyes::asd::replay) goes through the lamp's own Light-ASD read (PAI_EYES_SPEAKING_ASD), its
two encoders run by tract from their ONNX files and its head from asd_head_f32.bin; it writes
scores.jsonl, each face's scores for each second read, in --out (DIR/asd-replay by default).
--lookahead (5 by default: the lamp's), --interpolate (on), --hop-ms (1000) and --every (1) set the read's
smoothing for an experiment (pai_eyes::asd::Smoothing); --region off decodes whole frames with
zune-jpeg instead of the faces' region with libjpeg-turbo, each frame cut to its faces' rows at its
restart markers first, as the lamp does; --arrive-fps N
leaves out frames evenly so only N of each 25 arrive (about 21 on a lamp); --jitter-us US moves
each frame's timestamp by a fixed pseudo-random amount up to US either way, as a camera's are.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--asd DIR …`: Light-ASD's read on a recording at 25 frames a second
    // (`pai_eyes::asd::replay`), the lamp's own code with tract's encoders.
    if args.first().map(String::as_str) == Some("--asd") {
        if let Err(error) = pai_eyes::asd::replay::main(&args) {
            eprintln!("pai-eyes-replay --asd: {error}");
            std::process::exit(2);
        }
        return;
    }
    if let Err(error) = run(&args) {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

/// The switches the hold and the decision read, by the eyes' names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Switches {
    known_hold: bool,
    known_on_id: bool,
    refound: bool,
    sticky: bool,
    follow_near: bool,
    session_person: bool,
    takeover_score: bool,
    /// `PAI_EYES_SPEAKING`: passing ids are given out only while speaking
    /// is judged (`BusOut::speaking_id`).
    speaking: bool,
    /// `PAI_FACE_MISMATCH_LETS_GO` (`identity::Mismatch`).
    mismatch: bool,
    /// `PAI_FACE_STRICT_MATCH` (`identity::Bars::STRICT`).
    strict: bool,
}

impl Switches {
    /// From a unit file's `Environment=KEY=VALUE` lines.
    fn from_unit(text: &str) -> Self {
        let on = |key: &str| {
            text.lines()
                .filter_map(|line| line.trim().strip_prefix("Environment="))
                .filter_map(|pair| pair.trim_matches('"').split_once('='))
                .rfind(|(name, _)| *name == key)
                .is_some_and(|(_, value)| value == "on")
        };
        Self {
            known_hold: on(who::KNOWN_HOLD_ENVIRONMENT),
            known_on_id: on(who::KNOWN_ON_ID_ENVIRONMENT),
            refound: on(who::REFOUND_ENVIRONMENT),
            sticky: on(who::STICKY_ENVIRONMENT),
            follow_near: on(who::FOLLOW_NEAR_NEW_ID_ENVIRONMENT),
            session_person: on(who::SESSION_PERSON_ENVIRONMENT),
            takeover_score: on(who::TAKEOVER_SCORE_ENVIRONMENT),
            speaking: on(pai_eyes::speaking::ENVIRONMENT),
            mismatch: on(identity::MISMATCH_ENVIRONMENT),
            strict: on(identity::STRICT_ENVIRONMENT),
        }
    }

    /// From this process's environment, as the eyes read it.
    fn from_environment() -> Self {
        Self {
            known_hold: who::known_hold_on(),
            known_on_id: who::known_on_id_on(),
            refound: who::refound_on(),
            sticky: who::sticky_on(),
            follow_near: who::follow_near_new_id_on(),
            session_person: who::session_person_on(),
            takeover_score: who::takeover_score_on(),
            speaking: pai_eyes::speaking::from_environment().is_some(),
            mismatch: identity::Mismatch::from_environment().gate.is_some(),
            strict: identity::strict_on(),
        }
    }

    /// The hold, built as the eyes build it.
    fn held(self) -> Held {
        Held::new(self.known_hold)
            .following(bus_out::follows_on(self.known_hold, self.refound))
            .holds_on_id(self.known_on_id)
            .sticky(self.sticky)
            .follows_near(self.follow_near)
            .follows_within_gap(self.session_person)
    }
}

/// The fields of a recorded look the replay takes as given: its time, its
/// frame, whether a check was made on it and whether someone was being
/// remembered (the voice's ask, not the eyes' decision).
#[derive(Debug, Deserialize)]
struct Recorded {
    look: u64,
    at_us: u64,
    at_unix_ms: u64,
    #[serde(default)]
    frame: Option<String>,
    #[serde(default)]
    check: Option<serde_json::Value>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    taking: bool,
    /// Made from the picture lifted (`dark::Made::Lifted`): no check.
    #[serde(default)]
    lifted: bool,
    /// A plain try passed over in the dark (`dark::Looked::PassedOver`):
    /// the look made nothing.
    #[serde(default)]
    passed_over: bool,
    #[serde(default)]
    dropped: u64,
}

/// The first look on which the session's people are known: the one after
/// the last look taking someone's prints, as the eyes keep a remembered
/// face once that look ends (the runner's `remembered` stamp comes later,
/// with the answer); with nobody remembered, the first; still taking at the
/// end, none.
fn enrolled_from(looks: &[Recorded]) -> u64 {
    match looks.iter().rposition(|look| look.taking) {
        None => 0,
        Some(last) => looks.get(last + 1).map_or(u64::MAX, |look| look.look),
    }
}

struct Options {
    recording: PathBuf,
    people: PathBuf,
    models: PathBuf,
    unit: Option<PathBuf>,
    gate: Option<identity::Gate>,
    bars: Tuning,
    cache: Option<PathBuf>,
    out: Option<PathBuf>,
    /// `--decode turbo`: libjpeg-turbo's whole frame (`look_decode::whole`).
    turbo: bool,
}

/// `--bars`: the bars and the sticky hold, the product's unless set.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    bars: identity::Bars,
    hold: Option<f32>,
    sticky: Option<Duration>,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            bars: identity::Bars::PRODUCT,
            hold: None,
            sticky: None,
        }
    }
}

/// The bars the replay decides at: `--bars` when given, else
/// `PAI_FACE_STRICT_MATCH`'s with the switch on, else the product's.
fn resolved(switches: Switches, bars: Tuning) -> Tuning {
    if bars != Tuning::default() || !switches.strict {
        return bars;
    }
    Tuning {
        bars: identity::Bars::STRICT,
        hold: Some(identity::STRICT_HOLD),
        sticky: None,
    }
}

fn tuning(text: &str) -> Result<Tuning, String> {
    let mut tuning = Tuning::default();
    for pair in text.split(',').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("--bars: {pair} is not key=value"))?;
        let number = value
            .parse::<f32>()
            .map_err(|_| format!("--bars: {value} is not a number"))?;
        match key {
            "same" => tuning.bars.same = number,
            "rematch" => tuning.bars.rematch = number,
            "hold" => tuning.hold = Some(number),
            "sticky" => tuning.sticky = Some(Duration::from_secs_f32(number)),
            _ => return Err(format!("--bars: {key} is not known")),
        }
    }
    Ok(tuning)
}

/// `--gate`'s limits over the product's: `after=3,below=0.3,score=0.85`.
fn gate(text: &str) -> Result<identity::Gate, String> {
    let mut gate = identity::Gate::PRODUCT;
    for pair in text.split(',').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("--gate: {pair} is not key=value"))?;
        let number = || {
            value
                .parse::<f32>()
                .map_err(|_| format!("--gate: {value} is not a number"))
        };
        match key {
            "after" => {
                gate.after = value
                    .parse()
                    .map_err(|_| format!("--gate: after={value} is not a count"))?;
            }
            "below" => gate.below = number()?,
            "score" => gate.least_score = number()?,
            "eyes" => gate.least_eyes_px = number()?,
            "turn" => gate.most_turned_deg = number()?,
            "tilt" => gate.most_tilted_deg = number()?,
            "anyscore" => gate.least_any_score = number()?,
            "anyeyes" => gate.least_any_eyes_px = number()?,
            "anyturn" => gate.most_any_turned_deg = number()?,
            "awayms" => {
                gate.away_while_seen_ms = value
                    .parse()
                    .map_err(|_| format!("--gate: awayms={value} is not a count"))?;
            }
            "any" => {
                gate.after_any = value
                    .parse()
                    .map_err(|_| format!("--gate: any={value} is not a count"))?;
            }
            _ => return Err(format!("--gate: {key} is not known")),
        }
    }
    Ok(gate)
}

fn options(args: &[String]) -> Result<Options, String> {
    let (mut recording, mut people, mut models, mut unit, mut out) = (None, None, None, None, None);
    let (mut limits, mut bars, mut cache, mut turbo) = (None, Tuning::default(), None, false);
    let mut rest = args.iter();
    while let Some(key) = rest.next() {
        let value = rest
            .next()
            .map(PathBuf::from)
            .ok_or_else(|| format!("{key} needs a value\n\n{USAGE}"));
        match key.as_str() {
            "--recording" => recording = Some(value?),
            "--people" => people = Some(value?),
            "--models" => models = Some(value?),
            "--unit" => unit = Some(value?),
            "--gate" => limits = Some(gate(&value?.to_string_lossy())?),
            "--bars" => bars = tuning(&value?.to_string_lossy())?,
            "--cache" => cache = Some(value?),
            "--out" => out = Some(value?),
            "--decode" => {
                turbo = match value?.to_str() {
                    Some("turbo") => true,
                    Some("zune") => false,
                    _ => return Err(format!("--decode is zune or turbo\n\n{USAGE}")),
                }
            }
            _ => return Err(format!("{key}: not known\n\n{USAGE}")),
        }
    }
    let need = |value: Option<PathBuf>, name: &str| {
        value.ok_or_else(|| format!("{name} is required\n\n{USAGE}"))
    };
    Ok(Options {
        recording: need(recording, "--recording")?,
        people: need(people, "--people")?,
        models: need(models, "--models")?,
        unit,
        gate: limits,
        bars,
        cache,
        out,
        turbo,
    })
}

fn run(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    let say = |path: &Path, error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let switches = match &options.unit {
        Some(unit) => Switches::from_unit(&fs::read_to_string(unit).map_err(|e| say(unit, &e))?),
        None => Switches::from_environment(),
    };
    eprintln!("pai-eyes-replay: switches {switches:?}");
    let detector = Detector::load(&options.models.join("face_detection_yunet_2023mar.onnx"))
        .map_err(|error| format!("the detector: {error}"))?;
    let recogniser = Recogniser::load(&options.models.join("face_recognition_sface_2021dec.onnx"))
        .map_err(|error| format!("the recogniser: {error}"))?;
    let out = options
        .out
        .clone()
        .unwrap_or_else(|| options.recording.join("replay"));
    // Owner-only, as the recording is: likeness to a person's prints.
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&out)
        .map_err(|error| say(&out, &error))?;
    // The people file is copied, so nothing the replay does writes to it.
    let people_copy = out.join("people.json");
    let people_bytes = fs::read(&options.people).map_err(|error| say(&options.people, &error))?;
    write_private(&people_copy, &people_bytes)?;
    let everyone = People::open(people_copy).map_err(|error| format!("the people: {error}"))?;
    let nobody = People::open(out.join("nobody.json")).map_err(|error| format!("{error}"))?;
    let timeline = options.recording.join("timeline.jsonl");
    if let Ok(text) = fs::read_to_string(&timeline) {
        write_private(&out.join("timeline.jsonl"), text.as_bytes())?;
    }
    let looks_path = options.recording.join("looks.jsonl");
    let mut looks = Vec::new();
    for line in
        BufReader::new(fs::File::open(&looks_path).map_err(|e| say(&looks_path, &e))?).lines()
    {
        let line = line.map_err(|error| say(&looks_path, &error))?;
        if !line.trim().is_empty() {
            looks.push(
                serde_json::from_str::<Recorded>(&line)
                    .map_err(|error| say(&looks_path, &error))?,
            );
        }
    }
    let enrolled = enrolled_from(&looks);
    let written = out.join("looks.jsonl");
    let mut lines = BufWriter::new(private_file(&written)?);
    let tuned = resolved(switches, options.bars);
    let gate = options
        .gate
        .or(switches.mismatch.then_some(identity::Gate::PRODUCT))
        .map(|gate| identity::Gate {
            below: tuned.hold.unwrap_or(gate.below),
            ..gate
        });
    if tuned != Tuning::default() {
        eprintln!("pai-eyes-replay: bars {tuned:?}");
    }
    if let Some(gate) = gate {
        eprintln!("pai-eyes-replay: PAI_FACE_MISMATCH_LETS_GO on, {gate:?}");
    }
    let mut replay = Replay::new(switches, gate, tuned, &detector, &recogniser);
    replay.turbo = options.turbo;
    let cached = match &options.cache {
        Some(path) if path.exists() => Some(read_cache(path)?),
        _ => None,
    };
    let mut caching = Vec::new();
    let (mut count, mut checks) = (0_u64, 0_u64);
    for recorded in &looks {
        let people = if recorded.look < enrolled {
            &nobody
        } else {
            &everyone
        };
        let sight = match &cached {
            Some(cached) => cached.get(&recorded.look).cloned().flatten(),
            None => {
                let frame = recorded
                    .frame
                    .as_ref()
                    .and_then(|name| fs::read(options.recording.join("frames").join(name)).ok());
                let sight = replay.sight(frame.as_deref(), recorded.check.is_some());
                if options.cache.is_some() {
                    caching.push(cache_line(recorded.look, sight.as_ref()));
                }
                sight
            }
        };
        let look = replay.look(recorded, sight.as_ref(), people);
        checks += u64::from(look.check.is_some());
        count += 1;
        let text = serde_json::to_string(&look).map_err(|error| error.to_string())?;
        writeln!(lines, "{text}").map_err(|error| say(&written, &error))?;
    }
    lines.flush().map_err(|error| say(&written, &error))?;
    if let (Some(path), None) = (&options.cache, &cached) {
        let mut text = caching.join("\n");
        text.push('\n');
        write_private(path, text.as_bytes())?;
        eprintln!(
            "pai-eyes-replay: the faces and prints kept in {}",
            path.display()
        );
    }
    let checked = out.join("checks.jsonl");
    let mut text = replay.checks.join("\n");
    text.push('\n');
    write_private(&checked, text.as_bytes())?;
    eprintln!(
        "pai-eyes-replay: {count} looks, {checks} checks, written to {}",
        written.display()
    );
    Ok(())
}

/// A new file of the owner's only (0600), emptied if it was there.
fn private_file(path: &Path) -> Result<fs::File, String> {
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    private_file(path)?
        .write_all(bytes)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// What a look's frame gives: the working picture's size, the faces found,
/// and at a check the near face's print and how long it took.
#[derive(Clone, Debug, PartialEq)]
struct Sight {
    filled: (usize, usize),
    faces: Vec<Face>,
    print: Option<Vec<f32>>,
    print_ms: Option<u128>,
}

/// The near face: the tallest at least `who::NEAR_ENOUGH` of the picture,
/// as the look loop takes it.
fn near_of(faces: &[Face], tall: f32) -> Option<usize> {
    faces
        .iter()
        .enumerate()
        .filter(|(_, face)| face.height / tall >= NEAR_ENOUGH)
        .max_by(|a, b| (a.1.height / tall).total_cmp(&(b.1.height / tall)))
        .map(|(index, _)| index)
}

/// One cache line: a look's sight, or none when its frame gave nothing.
fn cache_line(look: u64, sight: Option<&Sight>) -> String {
    let json = sight.map_or_else(
        || serde_json::json!({ "look": look }),
        |sight| {
            let faces: Vec<serde_json::Value> = sight
                .faces
                .iter()
                .map(|face| {
                    let marks: Vec<f32> = face.marks.iter().flat_map(|(x, y)| [*x, *y]).collect();
                    serde_json::json!([face.score, face.x, face.y, face.width, face.height, marks])
                })
                .collect();
            serde_json::json!({
                "look": look,
                "filled": [sight.filled.0, sight.filled.1],
                "faces": faces,
                "print": sight.print,
                "print_ms": sight.print_ms.map(|ms| u64::try_from(ms).unwrap_or(u64::MAX)),
            })
        },
    );
    json.to_string()
}

#[derive(Deserialize)]
struct CacheLine {
    look: u64,
    #[serde(default)]
    filled: Option<(usize, usize)>,
    #[serde(default)]
    faces: Vec<(f32, f32, f32, f32, f32, [f32; 10])>,
    #[serde(default)]
    print: Option<Vec<f32>>,
    #[serde(default)]
    print_ms: Option<u64>,
}

fn read_cache(path: &Path) -> Result<std::collections::BTreeMap<u64, Option<Sight>>, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let line: CacheLine = serde_json::from_str(line)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let sight = line.filled.map(|filled| Sight {
                filled,
                faces: line
                    .faces
                    .iter()
                    .map(|(score, x, y, width, height, marks)| Face {
                        score: *score,
                        x: *x,
                        y: *y,
                        width: *width,
                        height: *height,
                        marks: [
                            (marks[0], marks[1]),
                            (marks[2], marks[3]),
                            (marks[4], marks[5]),
                            (marks[6], marks[7]),
                            (marks[8], marks[9]),
                        ],
                    })
                    .collect(),
                print: line.print.clone(),
                print_ms: line.print_ms.map(u128::from),
            });
            Ok((line.look, sight))
        })
        .collect()
}

/// The replay's state across looks: what the eyes keep between them.
struct Replay<'a> {
    switches: Switches,
    detector: &'a Detector,
    recogniser: &'a Recogniser,
    ids: Ids,
    judge: activity::Judge,
    held: Held,
    recent: Recent,
    takeover: Takeover,
    known: Option<identity::Known>,
    mismatch: identity::Mismatch,
    bars: identity::Bars,
    /// The first look's time, and the instant it stands for.
    start: Option<(u64, Instant)>,
    /// One JSON line per check: the near face's measures, likeness, path.
    checks: Vec<String>,
    /// Each frame decoded whole by libjpeg-turbo (`--decode turbo`).
    turbo: bool,
}

impl<'a> Replay<'a> {
    fn new(
        switches: Switches,
        gate: Option<identity::Gate>,
        tuning: Tuning,
        detector: &'a Detector,
        recogniser: &'a Recogniser,
    ) -> Self {
        let mut held = switches.held();
        if let Some(hold) = tuning.hold {
            held = held.holds_at(hold);
        }
        if let Some(sticky) = tuning.sticky {
            held = held.sticky_for(sticky);
        }
        let mut ids = Ids::default();
        ids.follows = bus_out::follows_on(switches.known_hold, switches.refound);
        Self {
            switches,
            detector,
            recogniser,
            ids,
            judge: activity::Judge::default(),
            held,
            bars: tuning.bars,
            recent: Recent::default(),
            takeover: Takeover::default(),
            known: None,
            mismatch: identity::Mismatch::new(gate),
            start: None,
            checks: Vec::new(),
            turbo: false,
        }
    }

    /// The instant a look's `at_us` stands for.
    fn instant(&mut self, at_us: u64) -> Instant {
        let (first, base) = *self.start.get_or_insert((at_us, Instant::now()));
        base + Duration::from_micros(at_us.saturating_sub(first))
    }

    /// One look, as the look loop makes it; its line.
    /// What a frame gives, as the look loop makes it: decoded (the full
    /// frame kept with the hold on, for the print), its faces found, and at
    /// a check the near face's print. None when it cannot be read.
    fn sight(&self, frame: Option<&[u8]>, check: bool) -> Option<Sight> {
        let full_crop = self.held.on();
        let (picture, full) = frame.and_then(|bytes| {
            if self.turbo {
                pai_eyes::look_decode::whole(bytes)
                    .ok()
                    .map(|(picture, full, _)| (picture, full_crop.then_some(full)))
            } else if full_crop {
                Picture::from_jpeg_full(bytes)
                    .ok()
                    .map(|(picture, full)| (picture, Some(full)))
            } else {
                Picture::from_jpeg(bytes)
                    .ok()
                    .map(|picture| (picture, None))
            }
        })?;
        let faces = self.detector.find(&picture).ok()?;
        let tall = picture.filled.1.max(1) as f32;
        let began = Instant::now();
        let print = near_of(&faces, tall)
            .filter(|_| check)
            .and_then(|index| match full.as_ref() {
                Some(full) => who::align_full(full, &faces[index].marks),
                None => who::align(&picture, &faces[index].marks),
            })
            .and_then(|aligned| self.recogniser.print(&aligned).ok());
        let print_ms = print.as_ref().map(|_| began.elapsed().as_millis());
        Some(Sight {
            filled: picture.filled,
            faces,
            print,
            print_ms,
        })
    }

    /// One look, as the look loop makes it; its line.
    fn look(
        &mut self,
        recorded: &Recorded,
        sight: Option<&Sight>,
        people: &People,
    ) -> record::Look {
        let now_us = recorded.at_us;
        let now = self.instant(now_us);
        let mut line = record::Look {
            look: recorded.look,
            at_us: recorded.at_us,
            at_unix_ms: recorded.at_unix_ms,
            frame: recorded.frame.clone(),
            picture: [0, 0],
            faces: Vec::new(),
            near: None,
            check: None,
            path: None,
            known: None,
            taking: recorded.taking,
            lifted: recorded.lifted,
            passed_over: recorded.passed_over,
            dropped: recorded.dropped,
        };
        // A frame that cannot be read, or a look passed over in the dark,
        // is a look that made nothing.
        if let Some(sight) = sight.filter(|_| !recorded.passed_over) {
            self.seen(&mut line, now_us, now, sight, recorded, people);
        }
        line.known = self.known.as_ref().map(|known| known.0.clone());
        line
    }

    fn seen(
        &mut self,
        line: &mut record::Look,
        now_us: u64,
        now: Instant,
        sight: &Sight,
        recorded: &Recorded,
        people: &People,
    ) {
        let (faces, filled) = (sight.faces.as_slice(), sight.filled);
        // The bus's part (`BusOut::saw`): passing ids and the sitter's judge.
        let boxes: Vec<[f32; 4]> = faces
            .iter()
            .map(|face| bus_out::edges(face, filled))
            .collect();
        let numbers = self.ids.of(&boxes, now_us);
        self.judge
            .looked(now_us, &activity::Look::all(faces, filled));
        let tall = filled.1.max(1) as f32;
        let ids = &self.ids;
        self.held.looked(
            |id| {
                id.strip_prefix('f')
                    .and_then(|number| number.parse().ok())
                    .is_some_and(|number| ids.index_of(number).is_some())
            },
            who::any_near(faces, tall),
        );
        let heights: Vec<f32> = faces.iter().map(|face| face.height / tall).collect();
        let near = near_of(faces, tall).map(|index| (index, (&faces[index], &heights[index])));
        line.saw(faces, filled, near.map(|(index, _)| index));
        let speaking = self.switches.speaking;
        let near_id = near
            .and_then(|(index, _)| numbers.get(index))
            .filter(|_| speaking)
            .map(|number| format!("f{number}"));
        if let Some((_, (face, _))) = near {
            self.held.saw_near_at(
                now,
                near_id.as_deref(),
                face.x + face.width / 2.0,
                face.width,
            );
        }
        // A check, where the lamp made one; never on a lifted look, as the
        // look loop makes none there (`dark::look`).
        if recorded.check.is_none() || recorded.lifted {
            return;
        }
        let followed = near_id
            .as_deref()
            .and_then(|id| id.strip_prefix('f')?.parse::<u32>().ok())
            .filter(|_| speaking)
            .and_then(|number| self.ids.followed(number))
            .map(|old| format!("f{old}"));
        if self.known.is_some() {
            let near_faces = heights.iter().filter(|h| **h >= NEAR_ENOUGH).count();
            let follows =
                self.held
                    .follow(now, near_id.as_deref(), followed.as_deref(), near_faces);
            if !follows {
                self.held.follow_near(
                    now,
                    near.zip(near_id.as_deref())
                        .map(|((_, (face, _)), id)| (id, face.x + face.width / 2.0, face.width)),
                    near_faces,
                    self.judge.not_standing_up(),
                );
            }
        }
        let (print, print_ms) = (sight.print.clone(), sight.print_ms);
        let likeness = print.as_deref().map_or_else(Vec::new, |print| {
            people
                .names()
                .into_iter()
                .filter_map(|name| people.likeness_to(&name, print).map(|how| (name, how)))
                .collect()
        });
        let seen = near.map(|(_, (face, _))| identity::near(face, filled, near_id.as_deref()));
        let measures = serde_json::json!({
            "look": recorded.look,
            "at_unix_ms": recorded.at_unix_ms,
            "score": seen.map(|near| near.score),
            "eyes_px": seen.map(|near| near.eyes_px),
            "turned_deg": seen.and_then(|near| near.turned_deg),
            "tilted_deg": seen.and_then(|near| near.tilted_deg),
            "likeness": likeness,
        });
        line.checked(likeness, print_ms);
        // Someone being remembered: the voice's ask, taken as recorded; the
        // eyes make no decision on it.
        if recorded.path.as_deref() == Some("taking") {
            line.path = Some("taking");
            return;
        }
        let decision = identity::check(
            &mut identity::State {
                people,
                recent: &mut self.recent,
                held: &mut self.held,
                takeover: &mut self.takeover,
                known: &mut self.known,
                mismatch: &mut self.mismatch,
            },
            identity::Check {
                print: print.as_deref(),
                near: seen,
                now,
                takeover_score: self.switches.takeover_score,
                bars: self.bars,
            },
            |_| None,
        );
        line.path = Some(decision.path().as_str());
        let mut measures = measures;
        measures["path"] = line.path.into();
        self.checks.push(measures.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_come_from_the_units_environment_lines() {
        let unit = "[Service]\nEnvironment=PAI_BUS=on\nEnvironment=PAI_FACE_KNOWN_HOLD=on\n\
                    Environment=PAI_FACE_STICKY=on\nEnvironment=PAI_FACE_REFOUND=off\n\
                    Environment=PAI_FACE_REFOUND=on\nEnvironment=PAI_EYES_SPEAKING=on\n\
                    # Environment=PAI_FACE_TAKEOVER_SCORE=on\nEnvironment=PAI_EYES_VISITS=\n";
        let switches = Switches::from_unit(unit);
        assert!(switches.known_hold && switches.sticky && switches.speaking);
        // The last line for a key wins, as systemd reads them.
        assert!(switches.refound);
        // A comment is not a setting.
        assert!(!switches.takeover_score);
        assert!(switches.held().on());
        assert!(!Switches::default().held().on());
    }

    #[test]
    fn replay_keeps_an_uncertain_match_private_with_the_hold_alone() {
        let mut held = Switches::from_unit("Environment=PAI_FACE_KNOWN_HOLD=on").held();
        let now = Instant::now();
        held.matched(now, Some("f3".into()));
        let check = now + who::RECOGNISE_EVERY;
        assert_eq!(held.unprinted(check, false, None), who::Unprinted::Unsure);
        assert_eq!(
            held.unprinted(check, true, Some("f3")),
            who::Unprinted::Unsure
        );
        assert!(who::recognise_due_unsure(
            Some(check),
            held.unsure(),
            true,
            check + who::REFOUND_RETRY
        ));
    }

    fn recorded(look: u64, taking: bool) -> Recorded {
        Recorded {
            look,
            at_us: look * 250_000,
            at_unix_ms: look * 250,
            frame: None,
            check: None,
            path: None,
            taking,
            lifted: false,
            passed_over: false,
            dropped: 0,
        }
    }

    /// A recorded look says whether it was lifted; a recording made before
    /// that reads as not.
    #[test]
    fn a_recorded_look_says_whether_it_was_lifted() {
        let read = |line: &str| serde_json::from_str::<Recorded>(line).unwrap().lifted;
        assert!(read(r#"{"look":1,"at_us":1,"at_unix_ms":1,"lifted":true}"#));
        assert!(!read(r#"{"look":1,"at_us":1,"at_unix_ms":1}"#));
    }

    /// A recorded look says whether it was passed over in the dark.
    #[test]
    fn a_recorded_look_says_whether_it_was_passed_over() {
        let read = |line: &str| serde_json::from_str::<Recorded>(line).unwrap().passed_over;
        assert!(read(
            r#"{"look":1,"at_us":1,"at_unix_ms":1,"passed_over":true}"#
        ));
        assert!(!read(r#"{"look":1,"at_us":1,"at_unix_ms":1}"#));
    }

    #[test]
    fn people_are_known_from_the_look_after_the_last_taking() {
        let looks: Vec<Recorded> = [false, true, true, false, true, false, false]
            .into_iter()
            .enumerate()
            .map(|(index, taking)| recorded(index as u64 + 1, taking))
            .collect();
        // Looks 2, 3 and 5 took prints: known from look 6.
        assert_eq!(enrolled_from(&looks), 6);
        // Nobody remembered: known from the start.
        assert_eq!(enrolled_from(&[recorded(1, false), recorded(2, false)]), 0);
        // Still taking at the end: never known in it.
        assert_eq!(
            enrolled_from(&[recorded(1, false), recorded(2, true)]),
            u64::MAX
        );
    }

    #[test]
    fn the_gate_takes_limits_over_the_products() {
        let limits = gate("after=2,below=0.25,score=0.8,eyes=6,turn=35,tilt=20,any=7").unwrap();
        assert_eq!(limits.after_any, 7);
        assert_eq!(
            (
                limits.after,
                limits.below,
                limits.least_score,
                limits.least_eyes_px
            ),
            (2, 0.25, 0.8, 6.0)
        );
        assert_eq!(
            (limits.most_turned_deg, limits.most_tilted_deg),
            (35.0, 20.0)
        );
        assert_eq!(gate("").unwrap(), identity::Gate::PRODUCT);
        assert!(gate("after=two").is_err() && gate("speed=1").is_err() && gate("after").is_err());
        let unit = "Environment=PAI_FACE_MISMATCH_LETS_GO=on\n";
        assert!(Switches::from_unit(unit).mismatch);
        assert!(!Switches::from_unit("").mismatch);
    }

    #[test]
    fn the_strict_switch_sets_the_bars_unless_bars_are_given() {
        let strict = Switches {
            strict: true,
            ..Switches::default()
        };
        let tuned = resolved(strict, Tuning::default());
        assert_eq!(tuned.bars, identity::Bars::STRICT);
        assert_eq!(tuned.hold, Some(identity::STRICT_HOLD));
        assert_eq!(
            resolved(Switches::default(), Tuning::default()),
            Tuning::default()
        );
        let given = tuning("same=0.5").unwrap();
        assert_eq!(resolved(strict, given), given);
        let unit = "Environment=PAI_FACE_STRICT_MATCH=on\n";
        assert!(Switches::from_unit(unit).strict && !Switches::from_unit("").strict);
    }

    #[test]
    fn bars_take_other_values_than_the_products() {
        let tuned = tuning("same=0.4,rematch=0.33,hold=0.32,sticky=15").unwrap();
        assert_eq!((tuned.bars.same, tuned.bars.rematch), (0.4, 0.33));
        assert_eq!(
            (tuned.hold, tuned.sticky),
            (Some(0.32), Some(Duration::from_secs(15)))
        );
        assert_eq!(tuning("").unwrap(), Tuning::default());
        assert_eq!(Tuning::default().bars, identity::Bars::PRODUCT);
        assert!(tuning("same").is_err() && tuning("speed=1").is_err() && tuning("same=x").is_err());
    }

    #[test]
    fn a_sight_reads_back_from_its_cache_line_as_it_was_written() {
        let face = Face {
            score: 0.912_345_6,
            x: 101.25,
            y: 40.125,
            width: 30.5,
            height: 38.75,
            marks: [(1.1, 2.2), (3.3, 4.4), (5.5, 6.6), (7.7, 8.8), (9.9, 10.1)],
        };
        let sight = Sight {
            filled: (320, 240),
            faces: vec![face],
            print: Some((0..128).map(|index| (index as f32).sin() / 11.3).collect()),
            print_ms: Some(152),
        };
        let path =
            std::env::temp_dir().join(format!("lamp-eyes-replay-cache-{}", std::process::id()));
        let text = [cache_line(7, Some(&sight)), cache_line(8, None)].join("\n");
        std::fs::write(&path, text).unwrap();
        let read = read_cache(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read[&7], Some(sight));
        assert_eq!(read[&8], None);
    }

    #[test]
    fn options_need_the_recording_the_people_and_the_models() {
        let args = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(options(&args("--recording r --people p --models m")).is_ok());
        assert!(options(&args("--recording r --people p")).is_err());
        assert!(options(&args("--recording r --people p --models m --frames f")).is_err());
        assert!(options(&args("--recording")).is_err());
    }
}
