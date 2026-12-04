//! `lamp-eyes-replay`: a recording made with `lamp-eyes --record on` run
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
//! session's `timeline.jsonl`, so `lamp-vision-eval score` and `agree` read
//! the replay as they read the lamp.

use std::{
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use lamp_eyes::{
    activity,
    bus_out::{self, Ids},
    faces::{Detector, Face},
    identity,
    picture::Picture,
    record,
    who::{self, Held, NEAR_ENOUGH, People, Recent, Recogniser, Takeover},
};
use serde::Deserialize;

const USAGE: &str = "lamp-eyes-replay --recording DIR --people FILE --models DIR [--unit FILE] [--gate LIMITS] [--out DIR]

Runs a recording made with lamp-eyes --record on (DIR/looks.jsonl and DIR/frames/) through
the eyes' own detection, passing ids, hold and identity decision, a check where the recorded
look had one, clocks from each look's at_us. --people is the session's people file as it was
after its enrolment: with someone remembered in the recording, nobody is known until the look
after the last one that was taking their prints (the eyes keep them as that look ends),
everyone in the file from then on; with none, everyone from the start. --models holds face_detection_yunet_2023mar.onnx and
face_recognition_sface_2021dec.onnx. --unit is the eyes' unit file whose Environment= lines
set the switches the decision reads (LAMP_FACE_STICKY and the rest); without it they are read
from this process's environment, as the eyes read them. --gate turns LAMP_FACE_MISMATCH_LETS_GO
on with other limits than the product's, for tuning: after=K,below=L,score=S,eyes=PX,turn=DEG,
tilt=DEG,any=N (the slow rule's count, 0 never),anyscore=S (its score floor), each optional. Writes looks.jsonl, one line per look in the recording's format,
checks.jsonl, one line per check with the near face's score, eye distance, turn and tilt, its
likeness and path, a copy of timeline.jsonl and of the people file, in --out (DIR/replay by
default, made new).";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = run(&args) {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

/// The switches the hold and the decision read, by the eyes' names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Switches {
    full_crop: bool,
    known_hold: bool,
    known_unsure: bool,
    known_on_id: bool,
    refound: bool,
    sticky: bool,
    follow_near: bool,
    session_person: bool,
    takeover_score: bool,
    /// `LAMP_EYES_SPEAKING`: passing ids are given out only while speaking
    /// is judged (`BusOut::speaking_id`).
    speaking: bool,
    /// `LAMP_FACE_MISMATCH_LETS_GO` (`identity::Mismatch`).
    mismatch: bool,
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
            full_crop: on(who::FULL_CROP_ENVIRONMENT),
            known_hold: on(who::KNOWN_HOLD_ENVIRONMENT),
            known_unsure: on(who::KNOWN_UNSURE_ENVIRONMENT),
            known_on_id: on(who::KNOWN_ON_ID_ENVIRONMENT),
            refound: on(who::REFOUND_ENVIRONMENT),
            sticky: on(who::STICKY_ENVIRONMENT),
            follow_near: on(who::FOLLOW_NEAR_NEW_ID_ENVIRONMENT),
            session_person: on(who::SESSION_PERSON_ENVIRONMENT),
            takeover_score: on(who::TAKEOVER_SCORE_ENVIRONMENT),
            speaking: on(lamp_eyes::speaking::ENVIRONMENT),
            mismatch: on(identity::MISMATCH_ENVIRONMENT),
        }
    }

    /// From this process's environment, as the eyes read it.
    fn from_environment() -> Self {
        Self {
            full_crop: who::full_crop_on(),
            known_hold: who::known_hold_on(),
            known_unsure: who::known_unsure_on(),
            known_on_id: who::known_on_id_on(),
            refound: who::refound_on(),
            sticky: who::sticky_on(),
            follow_near: who::follow_near_new_id_on(),
            session_person: who::session_person_on(),
            takeover_score: who::takeover_score_on(),
            speaking: lamp_eyes::speaking::from_environment().is_some(),
            mismatch: identity::Mismatch::from_environment().gate.is_some(),
        }
    }

    /// The hold, built as the eyes build it.
    fn held(self) -> Held {
        Held::new(who::hold_on(self.full_crop, self.known_hold))
            .following(bus_out::follows_on(self.known_hold, self.refound))
            .unsure_holds(self.known_unsure)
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
    out: Option<PathBuf>,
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
    let mut limits = None;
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
            "--out" => out = Some(value?),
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
        out,
    })
}

fn run(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    let say = |path: &Path, error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let switches = match &options.unit {
        Some(unit) => Switches::from_unit(&fs::read_to_string(unit).map_err(|e| say(unit, &e))?),
        None => Switches::from_environment(),
    };
    eprintln!("lamp-eyes-replay: switches {switches:?}");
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
    let gate = options
        .gate
        .or(switches.mismatch.then_some(identity::Gate::PRODUCT));
    if let Some(gate) = gate {
        eprintln!("lamp-eyes-replay: LAMP_FACE_MISMATCH_LETS_GO on, {gate:?}");
    }
    let mut replay = Replay::new(switches, gate, &detector, &recogniser);
    let (mut count, mut checks) = (0_u64, 0_u64);
    for recorded in &looks {
        let people = if recorded.look < enrolled {
            &nobody
        } else {
            &everyone
        };
        let frame = recorded
            .frame
            .as_ref()
            .and_then(|name| fs::read(options.recording.join("frames").join(name)).ok());
        let look = replay.look(recorded, frame.as_deref(), people);
        checks += u64::from(look.check.is_some());
        count += 1;
        let text = serde_json::to_string(&look).map_err(|error| error.to_string())?;
        writeln!(lines, "{text}").map_err(|error| say(&written, &error))?;
    }
    lines.flush().map_err(|error| say(&written, &error))?;
    let checked = out.join("checks.jsonl");
    let mut text = replay.checks.join("\n");
    text.push('\n');
    write_private(&checked, text.as_bytes())?;
    eprintln!(
        "lamp-eyes-replay: {count} looks, {checks} checks, written to {}",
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
    /// The first look's time, and the instant it stands for.
    start: Option<(u64, Instant)>,
    /// One JSON line per check: the near face's measures, likeness, path.
    checks: Vec<String>,
}

impl<'a> Replay<'a> {
    fn new(
        switches: Switches,
        gate: Option<identity::Gate>,
        detector: &'a Detector,
        recogniser: &'a Recogniser,
    ) -> Self {
        let mut ids = Ids::default();
        ids.follows = bus_out::follows_on(switches.known_hold, switches.refound);
        Self {
            switches,
            detector,
            recogniser,
            ids,
            judge: activity::Judge::default(),
            held: switches.held(),
            recent: Recent::default(),
            takeover: Takeover::default(),
            known: None,
            mismatch: identity::Mismatch::new(gate),
            start: None,
            checks: Vec::new(),
        }
    }

    /// The instant a look's `at_us` stands for.
    fn instant(&mut self, at_us: u64) -> Instant {
        let (first, base) = *self.start.get_or_insert((at_us, Instant::now()));
        base + Duration::from_micros(at_us.saturating_sub(first))
    }

    /// One look, as the look loop makes it; its line.
    fn look(&mut self, recorded: &Recorded, frame: Option<&[u8]>, people: &People) -> record::Look {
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
            dropped: recorded.dropped,
        };
        // As the loop: the full frame kept with the hold on, for the print.
        let full_crop = self.held.on();
        let decoded = frame.ok_or_else(String::new).and_then(|bytes| {
            if full_crop {
                Picture::from_jpeg_full(bytes).map(|(picture, full)| (picture, Some(full)))
            } else {
                Picture::from_jpeg(bytes).map(|picture| (picture, None))
            }
        });
        // A frame that cannot be read is a look that made nothing.
        if let Ok((picture, full)) = decoded
            && let Ok(faces) = self.detector.find(&picture)
        {
            self.seen(
                &mut line,
                now_us,
                now,
                &picture,
                full.as_ref(),
                &faces,
                recorded,
                people,
            );
        }
        line.known = self.known.as_ref().map(|known| known.0.clone());
        line
    }

    #[allow(clippy::too_many_arguments)]
    fn seen(
        &mut self,
        line: &mut record::Look,
        now_us: u64,
        now: Instant,
        picture: &Picture,
        full: Option<&lamp_eyes::picture::Frame>,
        faces: &[Face],
        recorded: &Recorded,
        people: &People,
    ) {
        // The bus's part (`BusOut::saw`): passing ids and the sitter's judge.
        let boxes: Vec<[f32; 4]> = faces
            .iter()
            .map(|face| bus_out::edges(face, picture.filled))
            .collect();
        let numbers = self.ids.of(&boxes, now_us);
        self.judge
            .looked(now_us, &activity::Look::all(faces, picture.filled));
        let tall = picture.filled.1.max(1) as f32;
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
        let near = faces
            .iter()
            .zip(&heights)
            .enumerate()
            .filter(|(_, (_, height))| **height >= NEAR_ENOUGH)
            .max_by(|a, b| a.1.1.total_cmp(b.1.1));
        line.saw(faces, picture.filled, near.map(|(index, _)| index));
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
        if recorded.check.is_none() {
            return;
        }
        // A check, where the lamp made one.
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
        let began = Instant::now();
        let print = near
            .and_then(|(_, (face, _))| match full.filter(|_| self.held.on()) {
                Some(full) => who::align_full(full, &face.marks),
                None => who::align(picture, &face.marks),
            })
            .and_then(|aligned| self.recogniser.print(&aligned).ok());
        let print_ms = print.as_ref().map(|_| began.elapsed().as_millis());
        let likeness = print.as_deref().map_or_else(Vec::new, |print| {
            people
                .names()
                .into_iter()
                .filter_map(|name| people.likeness_to(&name, print).map(|how| (name, how)))
                .collect()
        });
        let seen =
            near.map(|(_, (face, _))| identity::near(face, picture.filled, near_id.as_deref()));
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
        let unit = "[Service]\nEnvironment=LAMP_BUS=on\nEnvironment=LAMP_FACE_KNOWN_HOLD=on\n\
                    Environment=LAMP_FACE_STICKY=on\nEnvironment=LAMP_FACE_REFOUND=off\n\
                    Environment=LAMP_FACE_REFOUND=on\nEnvironment=LAMP_EYES_SPEAKING=on\n\
                    # Environment=LAMP_FACE_TAKEOVER_SCORE=on\nEnvironment=LAMP_EYES_VISITS=\n";
        let switches = Switches::from_unit(unit);
        assert!(switches.known_hold && switches.sticky && switches.speaking);
        // The last line for a key wins, as systemd reads them.
        assert!(switches.refound);
        // A comment is not a setting.
        assert!(!switches.takeover_score && !switches.full_crop);
        assert!(switches.held().on());
        assert!(!Switches::default().held().on());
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
            dropped: 0,
        }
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
        let unit = "Environment=LAMP_FACE_MISMATCH_LETS_GO=on\n";
        assert!(Switches::from_unit(unit).mismatch);
        assert!(!Switches::from_unit("").mismatch);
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
