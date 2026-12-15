//! `lamp-name`: listen to what the microphone hears, on the bus, for the
//! lamp's name, and say when it was heard. See `docs/name.md`.
use lamp_bus::{Bus, Notice, Publisher};
use lamp_msgs::{Audio, Diagnostic, Level, NameHeard, audio_continuity::Stamp};
use lamp_name::{
    hear::Hearer,
    quiet::{self, Loudness, Quiet},
    said::{GAP, Hearings},
};
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: lamp-name --models ABSOLUTE_DIR [--name-model ABSOLUTE_FILE] [--microphone mic1|mic2] [--least SCORE] [--step-ms 80|40|20|10] [--near SCORE] [--steps SCORE] [--bus-root ABSOLUTE_DIR]\n       lamp-name check MODELS_DIR [--name-model ABSOLUTE_FILE] [--step-ms 80|40|20|10 [--wake SCORE]] FILE...";
const HELP: &str = "Hears the lamp's name in what its microphone hears. See docs/name.md.

  --models      a directory holding melspectrogram.onnx, embedding_model.onnx and name.onnx
  --name-model  absolute path to the robot's classifier (default: name.onnx in --models)
  --microphone  whose sound to listen to, as the voice publishes it on the bus (mic2)
  --least       the score from which the name counts as heard, 0.5 to 1 (0.9)
  --step-ms     80, 40, 20 or 10: a step's score is the highest of 80 / STEP_MS grids, each this
                much later than the one before, so a name between two steps of 80 ms is
                scored where it lies (#694); the models' work grows as many times (80)
  --near        also say each hearing that reaches this lower bar, 0.05 to under --least,
                on name/near when it is over, with its highest score; nothing else changes.
  --steps       also say every step's score at this or over, 0.05 to under 1, on name/step
                as it comes, with the time of its sound: what the voice's words rule reads
                (LAMP_NAME_WORDS, #9697).
                Nothing else changes. Off unless set
  --bus-root    the bus's directory (LAMP_BUS_ROOT, or /run/lampos-bus)

It listens to MICROPHONE/audio and publishes name/rising as each hearing begins,
name/heard when it is over, name/near with --near, and how it is on diagnostics.
It keeps no sound and writes none down.

lamp-name check MODELS_DIR FILE... runs the same models over files of sound (16 kHz, one
channel, 16 bits, raw or WAV) and prints for each every time it would have said the name
was heard (seconds into the file, and the score), its highest score and when, and then how
long a step took: for trying the models where they are installed. It touches no bus.
Only check accepts --wake SCORE (0.01 to 0.5, step under 80 ms) to replay
the former cascade. Live scoring runs all selected grids.";

/// The name it publishes under, and reports as.
const NAME: &str = "name";
const DEFAULT_LEAST: f32 = 0.9;
#[cfg(test)]
const DEFAULT_NEAR: f32 = 0.5;
/// The floor of a run of scores that stayed under both bars and is still
/// worth a journal line (#3923): a "Lamp" misheard as "Ma'am" or "Blake"
/// is lost under the near bar, and the line tells about 0.3 from about 0.
/// A quiet room on lamp-c0a4 scored runs of 0.06 to 0.18 every 2 s with no
/// one talking (#3923), so a line is only written from 0.2.
const UNDER_BARS_LEAST: f32 = 0.2;
/// Cap under-bar diagnostics even during continuous room speech.
const UNDER_BARS_A_MINUTE: u32 = 10;

#[derive(Debug, PartialEq)]
struct Arguments {
    models: PathBuf,
    name_model: Option<PathBuf>,
    microphone: String,
    least: f32,
    /// `--step-ms`: the grids a step's score is the highest of (`hear::Grids`).
    step_ms: usize,
    /// `--near`: the lower bar of the hearings said on `name/near`.
    near: Option<f32>,
    /// `--steps`: the lowest score of the steps said on `name/step`.
    steps: Option<f32>,
    bus: Option<PathBuf>,
}

fn absolute(option: &str, value: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value);
    path.is_absolute()
        .then_some(path)
        .ok_or_else(|| format!("{option} must be an absolute path"))
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Option<Arguments>, String> {
    let (mut models, mut microphone, mut least, mut bus) = (None, None, None, None);
    let mut name_model = None;
    let mut step_ms = None;
    let mut near = None;
    let mut steps = None;
    while let Some(option) = arguments.next() {
        if option == "--help" || option == "-h" {
            return Ok(None);
        }
        let value = arguments
            .next()
            .ok_or_else(|| format!("{option} needs a value"))?;
        let twice = match option.as_str() {
            "--models" => models.replace(absolute(&option, &value)?).is_some(),
            "--name-model" => name_model.replace(absolute(&option, &value)?).is_some(),
            "--bus-root" => bus.replace(absolute(&option, &value)?).is_some(),
            "--microphone" => {
                if !Audio::TOPICS
                    .iter()
                    .any(|topic| topic.strip_suffix("/audio") == Some(value.as_str()))
                {
                    return Err("--microphone is mic1 or mic2".into());
                }
                microphone.replace(value).is_some()
            }
            "--least" => {
                let score: f32 = value
                    .parse()
                    .ok()
                    .filter(|score| (0.5..=1.0).contains(score))
                    .ok_or("--least is a score from 0.5 to 1")?;
                least.replace(score).is_some()
            }
            "--step-ms" => step_ms.replace(step_of(&value)?).is_some(),
            "--near" => near.replace(near_of(&value)?).is_some(),
            "--steps" => steps
                .replace(near_of(&value).map_err(|_| "--steps is a score from 0.05 to under 1")?)
                .is_some(),
            other => return Err(format!("unknown option {other}")),
        };
        if twice {
            return Err(format!("{option} was given twice"));
        }
    }
    let step_ms = step_ms.unwrap_or(80);
    let least = least.unwrap_or(DEFAULT_LEAST);
    if near.is_some_and(|near| near >= least) {
        return Err("--near is under --least".into());
    }
    Ok(Some(Arguments {
        name_model,
        models: models.ok_or("--models is required")?,
        microphone: microphone.unwrap_or_else(|| "mic2".to_owned()),
        least,
        step_ms,
        near,
        steps,
        bus,
    }))
}

/// `--near`'s score: from 0.05 to under 1 (and under `--least`, checked
/// once both are read).
fn near_of(value: &str) -> Result<f32, String> {
    value
        .parse()
        .ok()
        .filter(|score| (0.05..1.0).contains(score))
        .ok_or_else(|| "--near is a score from 0.05 to under --least".to_owned())
}

/// `--step-ms`'s step: one of `hear::STEPS_MS`.
fn step_of(value: &str) -> Result<usize, String> {
    value
        .parse()
        .ok()
        .filter(|ms| lamp_name::hear::STEPS_MS.contains(ms))
        .ok_or_else(|| "--step-ms is 80, 40, 20 or 10".to_owned())
}

/// Whether a block follows on from the last one: by the microphone's own
/// count, and by its owner's monotonic clock when it sent each, never by
/// when this process got to them, nor by a wall clock. Timing by arrival would mistake
/// processing delays for gaps. A lamp with no battery clock has its wall clock
/// set 30 to 70 s after boot (`lamp-schedule.service`), which would make a
/// gap of nothing or hide a real one. Times count within one publisher (its
/// name and the boot it picked); a new one is a fresh start.
#[derive(Default)]
struct Source {
    /// The publisher's name and boot, its last count, and when it sent the
    /// last block, by its monotonic clock.
    epoch: Option<(String, String)>,
    previous: Option<Stamp>,
}

#[derive(Debug, PartialEq)]
enum Follows {
    On,
    /// The count skipped: sound was lost.
    Lost,
    /// Sent too long after the last by its owner's clock (the
    /// microphone was closed, or its owner stalled), or by another
    /// publisher, or with that clock gone back.
    Gap,
}

impl Source {
    fn block(&mut self, source: &str, boot: &str, sequence: u64, at_us: u64) -> Follows {
        let same = self
            .epoch
            .as_ref()
            .is_some_and(|(name, picked)| name == source && picked == boot);
        let current = Stamp { sequence, at_us };
        let previous = self.previous.replace(current);
        if !same {
            self.epoch = Some((source.to_owned(), boot.to_owned()));
            return if previous.is_none() {
                Follows::On
            } else {
                Follows::Gap
            };
        }
        match previous {
            Some(last) if current.follows(last) => Follows::On,
            Some(last) if last.sequence.checked_add(1) != Some(sequence) => Follows::Lost,
            _ => Follows::Gap,
        }
    }
}

/// `--wake`'s score: from 0.01 to 0.5.
fn wake_of(value: &str) -> Result<f32, String> {
    value
        .parse()
        .ok()
        .filter(|score| (0.01..=0.5).contains(score))
        .ok_or_else(|| "--wake is a score from 0.01 to 0.5".to_owned())
}

/// `--wake` is for the later grids: refused with the 80 ms grid alone.
fn woken_step(wake: Option<f32>, step_ms: usize) -> Result<(), String> {
    if wake.is_some() && step_ms == 80 {
        return Err("--wake needs --step-ms under 80".to_owned());
    }
    Ok(())
}

/// One line to the journal. Never a score's cause: nothing of the sound
/// can be in one, because nothing of the sound is kept.
fn log(line: &str) {
    let _ = writeln!(io::stderr(), "lamp-name: {line}");
}

/// What is counted between two reports.
#[derive(Default)]
struct Counted {
    steps: u64,
    heard: u64,
    busy: Duration,
    /// The longest one block took, read beside `sound_lost`.
    longest: Duration,
    lost: u64,
}

/// How the part is, for the lamp's health.
fn report(
    sound: bool,
    source_gone: bool,
    failed: Option<&str>,
    counted: &Counted,
    total_heard: u64,
) -> Diagnostic {
    let (level, message) = if let Some(why) = failed {
        (Level::Error, format!("its models stopped working: {why}"))
    } else if source_gone {
        (
            Level::Warn,
            "no sound reaches it: the voice is not putting the microphone's sound on the bus"
                .to_owned(),
        )
    } else {
        (Level::Ok, String::new())
    };
    let each_ms = if counted.steps == 0 {
        0.0
    } else {
        counted.busy.as_secs_f64() * 1e3 / counted.steps as f64
    };
    Diagnostic::new(level, NAME, &message)
        .with("sound", if sound { "coming" } else { "none" })
        .with("heard", total_heard)
        .with("ms_a_step", format!("{each_ms:.1}"))
        .with("sound_lost", counted.lost)
}

/// Both event topics are shown alive while no name is heard, so that a
/// quiet longer than the bus's lease never takes either for gone (#891).
fn renew(heard: &mut Publisher, rising: &mut Publisher) {
    let _ = heard.alive();
    let _ = rising.alive();
}

fn run(arguments: &Arguments) -> io::Result<()> {
    let started = Instant::now();
    let models = Hearer::load_with_name(&arguments.models, arguments.name_model.as_deref())
        .and_then(|models| models.with_step_ms(arguments.step_ms))
        .map_err(io::Error::other)?;
    // The start's silence worked out once, copied back at each forget
    // (#6462).
    let models = models.with_lead(quiet::LEAD).map_err(io::Error::other)?;
    let mut hearer = Quiet::new(models);
    let mut loudness = Loudness::default();
    let loaded = started.elapsed();
    let bus = match &arguments.bus {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let topic = format!("{}/audio", arguments.microphone);
    let mut sound = bus.subscribe_typed(&topic, NAME, Audio::TYPE)?;
    let mut heard: Publisher =
        bus.publisher_declared(NameHeard::TOPIC, &NameHeard::declaration(), NAME)?;
    // The first sign of each hearing, as soon as the score reaches the bar
    // (#782): what looks up at the name, and a call's wait, read it.
    let mut rising: Publisher =
        bus.publisher_declared(NameHeard::RISING_TOPIC, &NameHeard::declaration(), NAME)?;
    let mut health: Publisher =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), NAME)?;
    // Hearings that reach the lower bar (`--near`), on a topic of their own.
    let mut nears = arguments.near.map(Hearings::new);
    let mut near_heard: Option<Publisher> = match arguments.near {
        Some(_) => {
            Some(bus.publisher_declared(NameHeard::NEAR_TOPIC, &NameHeard::declaration(), NAME)?)
        }
        None => None,
    };
    // Each step at `--steps` or over, for the voice's words rule (#9697).
    let mut step_heard: Option<Publisher> = match arguments.steps {
        Some(least) => {
            log(&format!(
                "steps={least}: each step's score at that or over is said on {}",
                NameHeard::STEP_TOPIC
            ));
            Some(bus.publisher_declared(NameHeard::STEP_TOPIC, &NameHeard::declaration(), NAME)?)
        }
        None => None,
    };
    log(&format!(
        "started models={} loaded_ms={} listening_to={topic} sleep_source=off least={} near={} quiet_below=off step_ms={} stop_least=off rescue=off not_while_speaking=off bus_root={}",
        arguments.models.display(),
        loaded.as_millis(),
        arguments.least,
        arguments
            .near
            .map_or("off".to_owned(), |score| score.to_string()),
        arguments.step_ms,
        bus.root().display(),
    ));
    let mut hearings = Hearings::new(arguments.least);
    // Whatever the switches are: a missed call shows how near it came.
    let mut under_bars = UnderBars::new(arguments.near.unwrap_or(arguments.least));
    if let Some(line) = under_bars.off() {
        log(&line);
    }
    let mut counted = Counted::default();
    let (mut total_heard, mut total_steps) = (0u64, 0u64);
    let mut source = Source::default();
    let mut last_sound: Option<Instant> = None;
    let mut source_gone = false;
    let mut failed: Option<String> = None;
    let mut reported = Instant::now();
    let mut told = Instant::now();
    let at_us = |now: Instant| now.saturating_duration_since(started).as_micros() as u64;
    loop {
        let message = sound.recv(Duration::from_millis(100))?;
        let now = Instant::now();
        for notice in sound.notices() {
            match notice {
                Notice::SourceGone => {
                    source_gone = true;
                    log("no sound reaches it: nobody publishes the microphone's sound");
                }
                Notice::SourceBack => {
                    source_gone = false;
                    log("the microphone's sound is published again");
                }
                _ => {}
            }
        }
        // A late batch can contain more than one call. Save the near
        // run at each fall, before the next call can change it.
        let mut finished = Vec::new();
        let mut record = |name: Option<NameHeard>, near: Option<NameHeard>| {
            if name.is_some() || near.is_some() {
                finished.push((name, near));
            }
        };
        // This pass's steps at `--steps` or over: each sound's time and score.
        let mut steps_said: Vec<(Instant, f32)> = Vec::new();
        if let Some(message) = message
            && failed.is_none()
        {
            match Audio::split(&message.payload) {
                Ok((header, samples))
                    if header.sample_rate == 16_000
                        && header.channels == 1
                        && header.sample_format == Audio::S16LE
                        && samples.len().is_multiple_of(2) =>
                {
                    // Sound that was lost, or that begins again after the
                    // microphone was closed: the models start afresh.
                    let follows = source.block(
                        &message.header.source,
                        &message.header.boot,
                        header.sequence,
                        message.header.at_us,
                    );
                    let lost = follows == Follows::Lost;
                    if follows != Follows::On {
                        counted.lost += u64::from(lost);
                        hearer.forget();
                        record(
                            hearings.cut(now),
                            nears.as_mut().and_then(|nears| nears.cut(now)),
                        );
                        if let Some(line) = under_bars.cut(now) {
                            log(&line);
                        }
                    }
                    last_sound = Some(now);
                    let block: Vec<i16> = samples
                        .chunks_exact(2)
                        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                        .collect();
                    loudness.add(&block);
                    let began = Instant::now();
                    match hearer.hear(&block) {
                        Ok(quiet::Heard { scores }) => {
                            let took = began.elapsed();
                            counted.busy += took;
                            counted.longest = counted.longest.max(took);
                            counted.steps += scores.len() as u64;
                            total_steps += scores.len() as u64;
                            // Each score is of a step counted back from the
                            // newest whole one, as in `check`.
                            let newest = hearer.steps() as u64;
                            let first = newest + 1 - scores.len() as u64;
                            for (step, score) in (first..).zip(scores) {
                                // #6114: the sound this score is of, the
                                // newest step having just come: a woken
                                // grid's score given `late` steps on is of
                                // sound that much older.
                                let of = sound_at(now, newest - step + u64::from(score.late));
                                let judged = score.name;
                                if arguments.steps.is_some_and(|least| judged >= least) {
                                    steps_said.push((of, judged));
                                }
                                record(
                                    hearings.score_of(judged, of, now),
                                    nears
                                        .as_mut()
                                        .and_then(|near| near.score_of(judged, of, now)),
                                );
                                if let Some(line) = under_bars.score(judged, now) {
                                    log(&line);
                                }
                                if let Some(first) = hearings.rising(now) {
                                    let _ = rising.publish_json(at_us(now), &first);
                                }
                            }
                        }
                        Err(why) => {
                            log(&format!("its models stopped working: {why}"));
                            failed = Some(why);
                        }
                    }
                }
                // Not sound of the kind this listens to: passed over.
                _ => counted.lost += 1,
            }
        }
        record(
            hearings.tick(now),
            nears.as_mut().and_then(|near| near.tick(now)),
        );
        if let Some(line) = under_bars.tick(now) {
            log(&line);
        }
        for (name_said, near_said) in finished {
            if let (Some(near), Some(publisher)) = (near_said, near_heard.as_mut()) {
                let _ = publisher.publish_json(at_us(now), &near);
                log(&format!(
                    "near its name: score={:.3} began_ms_ago={}",
                    near.score, near.ago_ms
                ));
            }
            if let Some(name) = name_said {
                total_heard += 1;
                counted.heard += 1;
                let _ = heard.publish_json(at_us(now), &name);
                log(&format!(
                    "heard its name: score={:.3} began_ms_ago={}",
                    name.score, name.ago_ms,
                ));
            }
        }
        if let Some(publisher) = step_heard.as_mut() {
            for (of, score) in steps_said {
                let step = NameHeard {
                    score: score.clamp(0.0, 1.0),
                    ago_ms: u32::try_from(now.saturating_duration_since(of).as_millis())
                        .unwrap_or(u32::MAX),
                };
                let _ = publisher.publish_json(at_us(now), &step);
            }
        }
        if now.duration_since(reported) >= Duration::from_millis(950) {
            reported = now;
            let coming = last_sound.is_some_and(|at| now.duration_since(at) < GAP);
            let _ = health.publish_json(
                at_us(now),
                &report(
                    coming,
                    source_gone,
                    failed.as_deref(),
                    &counted,
                    total_heard,
                ),
            );
            renew(&mut heard, &mut rising);
            if let Some(publisher) = near_heard.as_mut() {
                let _ = publisher.alive();
            }
            if let Some(publisher) = step_heard.as_mut() {
                let _ = publisher.alive();
            }
        }
        // Include the loudest sample of each step in the minute's diagnostics.
        if now.duration_since(told) >= Duration::from_secs(60) {
            told = now;
            let loudest = loudness.take();
            if counted.steps > 0 {
                log(&format!(
                    "last minute: steps={} rested=0 ms_a_step={:.1} longest_block_ms={:.1} heard={} stops=0 rescued_steps=0 sound_lost={} steps_in_all={total_steps} passed_over_in_all=0 passed_over_moving_in_all=0{}",
                    counted.steps,
                    counted.busy.as_secs_f64() * 1e3 / counted.steps.max(1) as f64,
                    counted.longest.as_secs_f64() * 1e3,
                    counted.heard,
                    counted.lost,
                    loudest.map_or(String::new(), |(median, top)| format!(
                        " loudest_db_p50={median:.1} loudest_db_p99={top:.1}"
                    )),
                ));
            }
            counted = Counted::default();
        }
    }
}

/// Date the score by the sound of its 80 ms step.
fn sound_at(now: Instant, back: u64) -> Instant {
    let step_us = lamp_name::hear::STEP as u64 * 1_000_000 / 16_000;
    now.checked_sub(Duration::from_micros(step_us.saturating_mul(back)))
        .unwrap_or(now)
}

/// The samples of a file of sound: raw, or after a WAV file's 44 bytes.
/// Runs of scores that stayed under both bars (#3923), for the journal
/// only: never published. A run from [`UNDER_BARS_LEAST`] whose best
/// stayed under `--near` (or `--least` without it) is one line, at most
/// [`UNDER_BARS_A_MINUTE`] a minute; those not written are counted on the
/// next line written.
struct UnderBars {
    hearings: Hearings,
    /// The lowest bar it says: `--near`, else `--least`.
    bar: f32,
    /// When this minute's lines began, and how many were written in it.
    minute: Option<(Instant, u32)>,
    not_written: u64,
}

impl UnderBars {
    fn new(bar: f32) -> Self {
        Self {
            hearings: Hearings::new(UNDER_BARS_LEAST),
            bar,
            minute: None,
            not_written: 0,
        }
    }

    /// The start-up line when no run can ever be written: a `--near` at or
    /// under [`UNDER_BARS_LEAST`] leaves nothing between the floor and the
    /// bar (Sixth's P3 on #3947).
    fn off(&self) -> Option<String> {
        (self.bar <= UNDER_BARS_LEAST).then(|| {
            format!(
                "under its bars is off: bar={} is at or under its floor {UNDER_BARS_LEAST}",
                self.bar
            )
        })
    }

    /// A judged score, as the name's hearings are given it.
    fn score(&mut self, score: f32, now: Instant) -> Option<String> {
        let over = self.hearings.score(score, now);
        self.line(over, now)
    }

    /// Sound lost: a run going on is over.
    fn cut(&mut self, now: Instant) -> Option<String> {
        let over = self.hearings.cut(now);
        self.line(over, now)
    }

    fn tick(&mut self, now: Instant) -> Option<String> {
        let over = self.hearings.tick(now);
        self.line(over, now)
    }

    fn line(&mut self, over: Option<NameHeard>, now: Instant) -> Option<String> {
        let run = over.filter(|run| run.score < self.bar)?;
        let written = match &mut self.minute {
            Some((began, written))
                if now.saturating_duration_since(*began) < Duration::from_secs(60) =>
            {
                written
            }
            minute => &mut minute.insert((now, 0)).1,
        };
        if *written >= UNDER_BARS_A_MINUTE {
            self.not_written += 1;
            return None;
        }
        *written += 1;
        let not_written = std::mem::take(&mut self.not_written);
        Some(format!(
            "under its bars: best={:.3} began_ms_ago={}{}",
            run.score,
            run.ago_ms,
            if not_written == 0 {
                String::new()
            } else {
                format!(" not_written_before={not_written}")
            }
        ))
    }
}

fn samples_of(bytes: &[u8]) -> Vec<i16> {
    let sound = if bytes.starts_with(b"RIFF") && bytes.len() >= 44 {
        &bytes[44..]
    } else {
        bytes
    };
    sound
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// `check`: the models over files, as the loop gives them sound, 20 ms at
/// a time.
fn check(models: &str, options: &CheckOptions<'_>) -> io::Result<()> {
    let CheckOptions {
        name_model,
        step_ms,
        wake,
        files,
    } = options;
    let directory = std::path::Path::new(models);
    let loaded = Hearer::load_with_name(directory, name_model.as_deref())
        .and_then(|loaded| loaded.with_step_ms(*step_ms))
        .and_then(|loaded| match wake {
            // Each block waits for the woken grids, so a file scores the
            // same every time.
            Some(bar) => loaded
                .with_wake(*bar, DEFAULT_LEAST)
                .map(|loaded| loaded.waiting(true)),
            None => Ok(loaded),
        })
        .map_err(io::Error::other)?;
    let loaded = loaded.with_lead(quiet::LEAD).map_err(io::Error::other)?;
    let mut hearer = Quiet::new(loaded);
    let (mut steps, mut worked, mut busy) = (0u64, 0u64, Duration::ZERO);
    for file in *files {
        let samples = samples_of(&std::fs::read(file)?);
        hearer.forget();
        let mut hearings = Hearings::new(DEFAULT_LEAST);
        let (mut highest, mut at_step) = (0f32, 0u64);
        // Each score is of the file's sound to the end of its step, the
        // first 80 ms after the start's silence (`quiet::LEAD`, #6114).
        let seconds = |step: u64| step as f64 * 0.08;
        let clock = Instant::now();
        // The file's own time, not this machine's.
        let at = |step: u64| clock + Duration::from_millis(80 * step);
        let said = |heard: Option<lamp_msgs::NameHeard>, step: u64| {
            if let Some(heard) = heard {
                let began_s = seconds(step) - f64::from(heard.ago_ms) / 1e3;
                println!("{file}\theard\t{began_s:.2}\t{:.4}", heard.score);
            }
        };
        for block in samples.chunks(320) {
            let began = Instant::now();
            let heard = hearer.hear(block).map_err(io::Error::other)?;
            busy += began.elapsed();
            // Each score is of a step counted back from the newest whole one.
            let newest = hearer.steps() as u64;
            let first = newest + 1 - heard.scores.len() as u64;
            worked += heard.scores.len() as u64;
            for (step, score) in (first..).zip(heard.scores) {
                let of = step.saturating_sub(u64::from(score.late));
                let score = score.name;
                if score > highest {
                    (highest, at_step) = (score, of);
                }
                said(hearings.score_of(score, at(of), at(step)), step);
            }
        }
        steps += hearer.steps() as u64;
        println!("{file}\thighest\t{:.2}\t{highest:.4}", seconds(at_step));
    }
    if worked > 0 {
        eprintln!(
            "lamp-name: {steps} steps of 80 ms, {worked} worked out, {:.2} ms each",
            busy.as_secs_f64() * 1e3 / worked as f64
        );
    }
    Ok(())
}

/// `check`'s options, and the files after them.
#[derive(Debug, PartialEq)]
struct CheckOptions<'a> {
    name_model: Option<PathBuf>,
    step_ms: usize,
    wake: Option<f32>,
    files: &'a [String],
}

/// `check` options, each at most once, before the files.
fn check_options(rest: &[String]) -> Result<CheckOptions<'_>, String> {
    let mut files = rest;
    let mut name_model = None;
    let (mut step_ms, mut wake) = (None, None);
    loop {
        match files {
            [option, value, more @ ..] if option == "--name-model" && name_model.is_none() => {
                name_model = Some(absolute(option, value)?);
                files = more;
            }
            [option, value, more @ ..] if option == "--step-ms" && step_ms.is_none() => {
                step_ms = Some(step_of(value)?);
                files = more;
            }
            [option, value, more @ ..] if option == "--wake" && wake.is_none() => {
                wake = Some(wake_of(value)?);
                files = more;
            }
            [option, ..] if option.starts_with("--") => {
                return Err(format!("unknown or repeated option {option}"));
            }
            _ => {
                let step_ms = step_ms.unwrap_or(80);
                woken_step(wake, step_ms)?;
                return Ok(CheckOptions {
                    name_model,
                    step_ms,
                    wake,
                    files,
                });
            }
        }
    }
}

fn main() -> ExitCode {
    // Its log lines never block it or end it, and its last ones reach the
    // journal (`lamp_ipc::log_relay`).
    let _log = lamp_ipc::log_relay::guard();
    let given: Vec<String> = std::env::args().skip(1).collect();
    if let [command, models, rest @ ..] = given.as_slice()
        && command == "check"
    {
        let options = match check_options(rest) {
            Ok(read) => read,
            Err(why) => {
                eprintln!("lamp-name: {why}\n{USAGE}");
                return ExitCode::from(2);
            }
        };
        if options.files.is_empty() {
            eprintln!("lamp-name: check needs a file\n{USAGE}");
            return ExitCode::from(2);
        }
        return match check(models, &options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("lamp-name: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let arguments = match parse(given.into_iter()) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("lamp-name: {why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-name: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Result<Option<Arguments>, String> {
        parse(text.split_whitespace().map(str::to_owned))
    }

    /// #891: a quiet longer than the lease leaves both topics with their
    /// publisher, as the heartbeat renews both; renewing one alone loses
    /// the other.
    #[test]
    fn a_quiet_longer_than_the_lease_keeps_both_topics_alive() {
        let root = std::path::PathBuf::from(format!("/tmp/lnr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(&root).unwrap().lease(Duration::from_millis(300));
        let declared = NameHeard::declaration();
        let mut heard = bus
            .publisher_declared(NameHeard::TOPIC, &declared, NAME)
            .unwrap();
        let mut rising = bus
            .publisher_declared(NameHeard::RISING_TOPIC, &declared, NAME)
            .unwrap();
        let live = |topic: &str| bus.publishers(topic).unwrap().len();
        // Each half is half a second, still longer than the lease, renewed
        // every 100 ms as before: what lapses is 200 ms past its lease at
        // the check, and what is renewed is never within 200 ms of it
        // (#1128).
        for _ in 0..5 {
            renew(&mut heard, &mut rising);
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            (live(NameHeard::TOPIC), live(NameHeard::RISING_TOPIC)),
            (1, 1)
        );
        // The heartbeat as it was: only one renewed, every 100 ms, until the
        // other has lapsed, not a fixed half second (#1806).
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while live(NameHeard::RISING_TOPIC) != 0 {
            assert!(std::time::Instant::now() < until, "never lapsed");
            let _ = heard.alive();
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            (live(NameHeard::TOPIC), live(NameHeard::RISING_TOPIC)),
            (1, 0)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_and_check_accept_one_absolute_classifier_path() {
        let live = of("--models /m --name-model /other/robot.onnx")
            .unwrap()
            .unwrap();
        let args = [
            "--name-model",
            "/other/robot.onnx",
            "--step-ms",
            "10",
            "a.wav",
        ]
        .map(String::from);
        let check = check_options(&args).unwrap();
        assert_eq!(live.name_model, Some(PathBuf::from("/other/robot.onnx")));
        assert_eq!(check.name_model, live.name_model);
        assert_eq!(check.files, &["a.wav"]);
        for bad in [
            "--name-model",
            "--name-model relative.onnx",
            "--name-model /a --name-model /b",
        ] {
            assert!(of(&format!("--models /m {bad}")).is_err());
            let words: Vec<_> = bad.split_whitespace().map(String::from).collect();
            assert!(check_options(&words).is_err());
        }
    }

    /// `--steps` (#9697): off unless set, a score from 0.05 to under 1, once.
    #[test]
    fn steps_observe_their_threshold() {
        let steps = |text: &str| of(text).map(|read| read.unwrap().steps);
        assert_eq!(steps("--models /m"), Ok(None));
        assert_eq!(steps("--models /m --steps 0.1"), Ok(Some(0.1)));
        assert_eq!(steps("--models /m --near 0.5 --steps 0.05"), Ok(Some(0.05)));
        for refused in [
            "--models /m --steps 0.01",
            "--models /m --steps 1",
            "--models /m --steps on",
            "--models /m --steps 0.1 --steps 0.2",
        ] {
            assert!(of(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_near_bar_says_hearings_under_the_bar_and_changes_nothing_else() {
        let near = |text: &str| of(text).map(|read| read.unwrap().near);
        assert_eq!(near("--models /m"), Ok(None));
        assert_eq!(near("--models /m --near 0.5"), Ok(Some(0.5)));
        assert_eq!(near("--models /m --least 0.95 --near 0.9"), Ok(Some(0.9)));
        for refused in [
            "--models /m --near 0.9",
            "--models /m --near 0.95",
            "--models /m --near 0.01",
            "--models /m --near x",
            "--models /m --near 0.5 --near 0.6",
        ] {
            assert!(of(refused).is_err(), "{refused}");
        }
        // One run of scores up to 0.62: near, and not the name.
        let start = Instant::now();
        let (mut name, mut nears) = (Hearings::new(0.9), Hearings::new(DEFAULT_NEAR));
        let (mut heard, mut near) = (Vec::new(), Vec::new());
        for (step, score) in [0.1, 0.55, 0.62, 0.58, 0.2, 0.1].into_iter().enumerate() {
            let at = start + Duration::from_millis(80 * step as u64);
            heard.extend(name.score(score, at));
            near.extend(nears.score(score, at));
        }
        assert!(heard.is_empty());
        assert_eq!(
            near,
            [NameHeard {
                score: 0.62,
                ago_ms: 240
            }]
        );
    }

    /// #3923: a run that stayed under both bars is one journal line with
    /// its best; one that reached the near bar is said as near, not here.
    #[test]
    fn a_run_under_both_bars_is_one_line_and_one_at_the_near_bar_is_none() {
        let start = Instant::now();
        let at = |step: u64| start + Duration::from_millis(80 * step);
        let mut under = UnderBars::new(DEFAULT_NEAR);
        let lines: Vec<String> = [0.01, 0.12, 0.31, 0.22, 0.02]
            .into_iter()
            .zip(0..)
            .filter_map(|(score, step)| under.score(score, at(step)))
            .collect();
        assert_eq!(lines, ["under its bars: best=0.310 began_ms_ago=160"]);
        // A quiet room's runs, under the floor, are no line.
        let mut under = UnderBars::new(DEFAULT_NEAR);
        let lines: Vec<String> = [0.01, 0.12, 0.18, 0.15, 0.02]
            .into_iter()
            .zip(0..)
            .filter_map(|(score, step)| under.score(score, at(step)))
            .collect();
        assert!(lines.is_empty(), "{lines:?}");
        let mut under = UnderBars::new(DEFAULT_NEAR);
        let lines: Vec<String> = [0.01, 0.2, 0.5, 0.3, 0.02]
            .into_iter()
            .zip(0..)
            .filter_map(|(score, step)| under.score(score, at(step)))
            .collect();
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// A near bar at or under the floor leaves no run to write, and says so
    /// once at start; any bar over it says nothing.
    #[test]
    fn under_its_bars_says_at_start_when_it_is_off() {
        assert_eq!(
            UnderBars::new(0.2).off().as_deref(),
            Some("under its bars is off: bar=0.2 is at or under its floor 0.2")
        );
        assert!(UnderBars::new(0.05).off().is_some());
        assert_eq!(UnderBars::new(0.21).off(), None);
        assert_eq!(UnderBars::new(DEFAULT_NEAR).off(), None);
        assert_eq!(UnderBars::new(DEFAULT_LEAST).off(), None);
        // And it is true: a run of 0.19 under a 0.2 bar is no line.
        let start = Instant::now();
        let mut under = UnderBars::new(0.2);
        let lines: Vec<String> = [0.01, 0.19, 0.19, 0.01]
            .into_iter()
            .zip(0..)
            .filter_map(|(score, step)| {
                under.score(score, start + Duration::from_millis(80 * step))
            })
            .collect();
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// A room that talks all day writes ten lines a minute, not one a
    /// second; the next line written says how many were not.
    #[test]
    fn under_its_bars_is_ten_lines_a_minute_at_most() {
        let start = Instant::now();
        let mut under = UnderBars::new(DEFAULT_NEAR);
        let mut lines = Vec::new();
        // A run of 0.3 every 1.2 s for two minutes.
        for run in 0..100u64 {
            let began = start + Duration::from_millis(1_200 * run);
            lines.extend(under.score(0.3, began));
            lines.extend(under.score(0.01, began + Duration::from_millis(80)));
        }
        assert_eq!(lines.len(), 20, "{lines:?}");
        assert!(!lines[9].contains("not_written_before"));
        assert!(
            lines[10].ends_with(" not_written_before=40"),
            "{}",
            lines[10]
        );
    }

    #[test]
    fn the_options_are_read_and_the_rest_have_their_defaults() {
        assert_eq!(
            of("--models /opt/lampOS/name/models").unwrap().unwrap(),
            Arguments {
                name_model: None,
                models: "/opt/lampOS/name/models".into(),
                microphone: "mic2".into(),
                least: 0.9,
                step_ms: 80,
                near: None,
                steps: None,
                bus: None,
            }
        );
        assert_eq!(
            of("--least 0.999 --microphone mic1 --bus-root /run/lampos-bus --models /m")
                .unwrap()
                .unwrap(),
            Arguments {
                name_model: None,
                models: "/m".into(),
                microphone: "mic1".into(),
                least: 0.999,
                step_ms: 80,
                near: None,
                steps: None,
                bus: Some("/run/lampos-bus".into()),
            }
        );
        assert_eq!(of("--help").unwrap(), None);
    }

    #[test]
    fn check_takes_plain_files_and_rejects_unknown_options() {
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert!(check_options(&words("--unknown 0.95 a.wav")).is_err());
        let plain = words("a.wav");
        assert_eq!(
            check_options(&plain).unwrap(),
            CheckOptions {
                name_model: None,
                step_ms: 80,
                wake: None,
                files: &plain[..]
            }
        );
    }

    /// `--step-ms` (#694): 80 unless given, 40, 20 or 10 when it is, in the
    /// program and in `check`; any other step is refused.
    #[test]
    fn the_step_is_read_in_the_program_and_in_check() {
        assert_eq!(of("--models /m --step-ms 40").unwrap().unwrap().step_ms, 40);
        assert_eq!(of("--step-ms 20 --models /m").unwrap().unwrap().step_ms, 20);
        assert_eq!(of("--models /m --step-ms 10").unwrap().unwrap().step_ms, 10);
        assert_eq!(
            of("--models /m --step-ms 30").unwrap_err(),
            "--step-ms is 80, 40, 20 or 10"
        );
        assert_eq!(
            of("--models /m --step-ms 40 --step-ms 40").unwrap_err(),
            "--step-ms was given twice"
        );
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let given = words("--step-ms 40 a.wav");
        let read = check_options(&given).unwrap();
        assert_eq!((read.step_ms, read.files.len()), (40, 1));
        assert!(check_options(&words("--step-ms 30 a.wav")).is_err());
    }

    /// Reviewer-two's two P2s on #2759: blocks sent 20 ms apart by their
    /// owner's monotonic clock follow on however late they are read (a
    /// wake's second of catch-up), and whatever the wall clock does; over
    /// 50 ms between two is a gap, so is the clock gone back or another
    /// publisher, and a skipped count is lost.
    #[test]
    fn a_block_follows_on_by_its_owners_clock_not_when_it_was_read() {
        let mut source = Source::default();
        let ms = |ms: u64| ms * 1_000;
        assert_eq!(source.block("voice", "b1", 0, ms(1_000)), Follows::On);
        // Fifty blocks read in a burst after a slow step: sent 20 ms apart.
        for k in 1..=50 {
            assert_eq!(
                source.block("voice", "b1", k, ms(1_000 + 20 * k)),
                Follows::On,
                "{k}"
            );
        }
        // One more microsecond than the sentence reader accepts also
        // breaks name recognition, even while source health is still good.
        let mut boundary = Source::default();
        assert_eq!(boundary.block("voice", "b", 0, 10), Follows::On);
        assert_eq!(boundary.block("voice", "b", 1, 50_010), Follows::On);
        assert_eq!(boundary.block("voice", "b", 2, 100_011), Follows::Gap);
        assert_eq!(boundary.block("voice", "b", 3, 120_011), Follows::On);
        // The owner stopped sending for half a second: a gap.
        assert_eq!(source.block("voice", "b1", 51, ms(2_500)), Follows::Gap);
        assert_eq!(source.block("voice", "b1", 52, ms(2_520)), Follows::On);
        // A count skipped: lost, whatever the times.
        assert_eq!(source.block("voice", "b1", 54, ms(2_540)), Follows::Lost);
        assert_eq!(source.block("voice", "b1", 55, ms(2_560)), Follows::On);
        // Its clock gone back within one publisher: not trusted, a gap.
        assert_eq!(source.block("voice", "b1", 56, ms(1_200)), Follows::Gap);
        assert_eq!(source.block("voice", "b1", 57, ms(1_220)), Follows::On);
        // The voice restarted: a new boot, its count and clock from the
        // start, is a fresh start, not lost.
        assert_eq!(source.block("voice", "b2", 0, ms(10)), Follows::Gap);
        assert_eq!(source.block("voice", "b2", 1, ms(30)), Follows::On);
        // Another publisher on the topic, likewise.
        assert_eq!(source.block("other", "b2", 2, ms(50)), Follows::Gap);
    }

    /// Reviewer-two's control on #2759: the first grid hears a call at 0 ms
    /// and it falls at 80 ms; that call's fine score, a woken grid's, comes
    /// 1.2 s later, past the hold-off. It is heard once, not twice. A fine
    /// score of a call the first grid missed is heard, once.
    #[test]
    fn a_late_fine_score_of_a_call_already_heard_is_not_heard_again() {
        use lamp_name::hear::{Grids, Score};
        let score = |name| Score {
            name,
            stop: None,
            late: 0,
        };
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let heard = |late_number: u64, first: &[f32]| {
            let mut grids = Grids::new(2);
            grids.hearing_at(DEFAULT_LEAST);
            let mut hearings = Hearings::new(DEFAULT_LEAST);
            let mut said = 0;
            for (step, name) in first.iter().enumerate() {
                if step == 15 {
                    grids.later(1, late_number, score(0.99));
                }
                let judged = grids.first(score(*name)).name;
                let now = at(80 * step as u64);
                said += usize::from(hearings.score(judged, now).is_some());
                said += usize::from(hearings.tick(now).is_some());
            }
            said += usize::from(hearings.cut(at(80 * first.len() as u64)).is_some());
            said
        };
        let mut first = vec![0.0; 30];
        first[0] = 0.95;
        assert_eq!(
            heard(0, &first),
            1,
            "the call the first grid heard, heard once"
        );
        assert_eq!(
            heard(0, &[0.0; 30]),
            1,
            "a call only the fine grid heard, heard once"
        );
        // Reviewer-two's 09:37: the same call's fine score at 2560 ms, its
        // first-grid high gone from the history, is let go as gone by, not
        // heard again.
        let late = |at_step: usize| {
            let mut grids = Grids::new(2);
            grids.hearing_at(DEFAULT_LEAST);
            let mut hearings = Hearings::new(DEFAULT_LEAST);
            let mut said = 0;
            for step in 0..70 {
                if step == at_step {
                    grids.later(1, 0, score(0.99));
                }
                let name = if step == 0 { 0.95 } else { 0.0 };
                let now = at(80 * step as u64);
                said += usize::from(hearings.score(grids.first(score(name)).name, now).is_some());
                said += usize::from(hearings.tick(now).is_some());
            }
            said
        };
        for at_step in [31, 32, 40, 42, 43, 60] {
            assert_eq!(late(at_step), 1, "at {} ms", 80 * at_step);
        }
    }

    #[test]
    fn wake_cascade_is_only_available_for_offline_comparisons() {
        let live = of("--models /m --step-ms 10").unwrap().unwrap();
        assert_eq!(live.step_ms, 10);
        assert_eq!(
            of("--models /m --step-ms 10 --wake 0.03").unwrap_err(),
            "unknown option --wake"
        );
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        for bad in ["0", "0.6", "x"] {
            assert!(check_options(&words(&format!("--wake {bad} --step-ms 10 a.wav"))).is_err());
        }
        let given = words("--wake 0.05 --step-ms 20 a.wav");
        let read = check_options(&given).unwrap();
        assert_eq!(
            (read.step_ms, read.wake, read.files.len()),
            (20, Some(0.05), 1)
        );
        assert!(check_options(&words("--wake 0.05 a.wav")).is_err());
    }

    #[test]
    fn anything_else_is_refused_with_the_reason() {
        for refused in [
            "",
            "--models relative",
            "--models /m --microphone mic3",
            "--models /m --least 0.2",
            "--models /m --least high",
            "--models /m --least 1.5",
            "--models /m --bus-root relative",
            "--models /m --models /n",
            "--models /m --record /tmp/sound",
            "--models",
        ] {
            assert!(of(refused).is_err(), "{refused:?}");
        }
        assert_eq!(of("").unwrap_err(), "--models is required");
    }

    #[test]
    fn the_part_is_well_while_it_listens_and_says_when_no_sound_reaches_it() {
        let counted = Counted {
            steps: 100,
            heard: 2,
            busy: Duration::from_millis(210),
            longest: Duration::from_millis(4),
            lost: 1,
        };
        let well = report(true, false, None, &counted, 7);
        assert_eq!(
            (well.level, well.name.as_str(), well.message.as_str()),
            (Level::Ok, "name", "")
        );
        let facts: Vec<(&str, &str)> = well
            .values
            .iter()
            .map(|fact| (fact.key.as_str(), fact.value.as_str()))
            .collect();
        assert_eq!(
            facts,
            [
                ("sound", "coming"),
                ("heard", "7"),
                ("ms_a_step", "2.1"),
                ("sound_lost", "1")
            ]
        );
        // The microphone closed: no sound, and nothing the matter.
        let quiet = report(false, false, None, &Counted::default(), 7);
        assert_eq!(quiet.level, Level::Ok);
        assert_eq!(quiet.values[0].value, "none");
        assert_eq!(quiet.values[2].value, "0.0");
        // Nobody publishes the sound at all.
        let deaf = report(false, true, None, &Counted::default(), 0);
        assert_eq!(deaf.level, Level::Warn);
        assert!(deaf.message.starts_with("no sound reaches it"));
        // Its models failed, which is said before anything else.
        let broken = report(false, true, Some("name.onnx: no score"), &counted, 7);
        assert_eq!(broken.level, Level::Error);
        assert_eq!(
            broken.message,
            "its models stopped working: name.onnx: no score"
        );
    }
}
