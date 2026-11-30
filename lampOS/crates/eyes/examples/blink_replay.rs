//! Offline, stdin-only replay of `lamp-blink-trial/1` JSONL (#8971).
//!
//! `blink_replay [--enable] < trials.jsonl` writes one numeric summary per
//! planned sitting, in input order, for all 40 frozen settings. Without the
//! explicit flag every reducer uses `Config::default()` and remains disabled.
//! Nothing selects settings, interprets source identities or opens input files.
//!
//! Every input field is required, including nullable fields (write `null`).
//! Unknown fields, duplicate fields, unknown enum values, trailing JSON and
//! inconsistent clocks are rejected. Each line, including its newline, is at
//! most 1 MiB; total input is at most 128 MiB and 5,000 trials. A trial has at
//! most 2,000 samples and a window of at most 30 seconds. All given times are
//! within that window; known entry precedes the candidate and paired accepts.
//! Captures precede their result-ready times. Ready times are nondecreasing;
//! capture order is deliberately left unchanged so the actual gate measures
//! duplicate/reversed-capture resets. Finite scores outside [0, 1] likewise go
//! to the gate, while floating-point/clock overflow is malformed input.
//!
//! `usable_count` means at least one observation accepted by the enabled
//! reducer, not complete temporal coverage or a qualified blink result.
//! Disabled reducers have zero accepted observations. No-data and no-candidate
//! trials still have `planned_count: 1`. `drop_count` counts loss markers,
//! since a boolean marker cannot say how many frames were lost.
//!
//! Each setting reports historical confirmation by N, first completion (also
//! when late), and active retention separately. Retention at window end also
//! requires a valid capture within the last 100 ms; missing tail coverage is
//! explicitly revoked. A paired loss by N is null without a candidate deadline
//! or when the window ends before N. Full-window paired losses remain counted,
//! including no-candidate baseline accepts. Censoring is not a timeout.
//!
//! Output contains enums, counts and relative times, never raw samples, track
//! tokens, absolute times, paths or arbitrary input text. Errors are fixed
//! messages. Earlier valid rows may already have been written on error; a run
//! is complete only when the process exits successfully. Replay/animated faces
//! can pass; these results do not establish human retention or general liveness.

use lamp_eyes::blink::{
    self, Config, CurrentContext, Gate, Observation, Outcome, Parameters, Reason, ResetReason,
    Stamp,
};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

const MAX_SAMPLES: usize = 2_000;
const MAX_WINDOW_US: u64 = 30_000_000;
const LIMITS: Limits = Limits {
    line_bytes: 1024 * 1024,
    input_bytes: 128 * 1024 * 1024,
    trials: 5_000,
};

#[derive(Clone, Copy)]
struct Limits {
    line_bytes: usize,
    input_bytes: usize,
    trials: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
enum Schema {
    #[serde(rename = "lamp-blink-trial/1")]
    V1,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Label {
    Person,
    Object,
    Replay,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Evidence {
    Observed,
    Authored,
    Constant,
    Synthetic,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Split {
    Calibration,
    Holdout,
    Regression,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Family {
    Person,
    Print,
    Screen,
    Other,
    Replay,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Generation {
    track: u64,
    camera: u64,
    consent: u64,
}

impl Generation {
    fn token(self) -> blink::Generation {
        blink::Generation {
            track: self.track,
            camera: self.camera,
            consent: self.consent,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    capture_us: u64,
    ready_us: u64,
    generation: Generation,
    #[serde(deserialize_with = "required_option")]
    current_generation: Option<Generation>,
    camera_permitted: bool,
    face_expressions_permitted: bool,
    quality_usable: bool,
    eyes_observable: bool,
    #[serde(deserialize_with = "required_option")]
    left: Option<f32>,
    #[serde(deserialize_with = "required_option")]
    right: Option<f32>,
    dropped_before: bool,
}

impl Sample {
    fn observation(self) -> Observation {
        Observation {
            stamp: Stamp {
                capture_us: self.capture_us,
                generation: self.generation.token(),
            },
            ready_us: self.ready_us,
            left: self.left,
            right: self.right,
            quality_usable: self.quality_usable,
            eyes_observable: self.eyes_observable,
        }
    }

    fn current(self) -> CurrentContext {
        CurrentContext {
            now_us: self.ready_us,
            generation: self.current_generation.map(Generation::token),
            camera_permitted: self.camera_permitted,
            face_expressions_permitted: self.face_expressions_permitted,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    #[serde(deserialize_with = "string_enum")]
    schema: Schema,
    #[serde(deserialize_with = "string_enum")]
    label: Label,
    #[serde(deserialize_with = "string_enum")]
    evidence: Evidence,
    #[serde(deserialize_with = "string_enum")]
    split: Split,
    #[serde(deserialize_with = "string_enum")]
    family: Family,
    window_start_us: u64,
    window_end_us: u64,
    #[serde(deserialize_with = "required_option")]
    first_candidate_us: Option<u64>,
    #[serde(deserialize_with = "required_option")]
    entry_us: Option<u64>,
    #[serde(deserialize_with = "required_option")]
    baseline_ready_us: Option<u64>,
    #[serde(deserialize_with = "required_option")]
    movement_ready_us: Option<u64>,
    #[serde(deserialize_with = "bounded_samples")]
    samples: Vec<Sample>,
}

// Derived unit enums can also accept externally tagged JSON objects. The
// metadata contract permits only string spellings, including JSON escapes.
fn string_enum<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let value = String::deserialize(deserializer)?;
    T::deserialize(de::value::StringDeserializer::<D::Error>::new(value))
}

// A normal Option field implicitly accepts a missing key. deserialize_with
// makes it required while still permitting an explicit JSON null.
fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

fn bounded_samples<'de, D>(deserializer: D) -> Result<Vec<Sample>, D::Error>
where
    D: Deserializer<'de>,
{
    struct Samples;
    impl<'de> de::Visitor<'de> for Samples {
        type Value = Vec<Sample>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a bounded numeric sample array")
        }

        fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
        where
            A: de::SeqAccess<'de>,
        {
            let mut samples =
                Vec::with_capacity(sequence.size_hint().unwrap_or(0).min(MAX_SAMPLES));
            while let Some(sample) = sequence.next_element()? {
                if samples.len() == MAX_SAMPLES {
                    return Err(de::Error::custom("sample limit exceeded"));
                }
                samples.push(sample);
            }
            Ok(samples)
        }
    }
    deserializer.deserialize_seq(Samples)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplayError {
    Arguments,
    Input,
    Output,
    LineLimit,
    InputLimit,
    TrialLimit,
    Malformed,
    ClockRange,
    ClockOverflow,
    SampleLimit,
    NoCandidateSamples,
    ScoreOverflow,
    Evaluation,
}

impl ReplayError {
    fn message(self) -> &'static str {
        match self {
            Self::Arguments => "usage: blink_replay [--enable] < trials.jsonl",
            Self::Input => "blink_replay: input read failed",
            Self::Output => "blink_replay: output write failed",
            Self::LineLimit => "blink_replay: JSONL line limit exceeded",
            Self::InputLimit => "blink_replay: total input limit exceeded",
            Self::TrialLimit => "blink_replay: trial limit exceeded",
            Self::Malformed => "blink_replay: malformed trial JSON",
            Self::ClockRange => "blink_replay: inconsistent clock ranges",
            Self::ClockOverflow => "blink_replay: confirmation deadline overflow",
            Self::SampleLimit => "blink_replay: sample limit exceeded",
            Self::NoCandidateSamples => "blink_replay: samples require a raw candidate",
            Self::ScoreOverflow => "blink_replay: score overflow",
            Self::Evaluation => "blink_replay: invalid evaluation configuration",
        }
    }
}

impl Trial {
    fn validate(&self) -> Result<(), ReplayError> {
        let duration = self
            .window_end_us
            .checked_sub(self.window_start_us)
            .ok_or(ReplayError::ClockRange)?;
        if duration > MAX_WINDOW_US {
            return Err(ReplayError::ClockRange);
        }
        let in_window = |at| (self.window_start_us..=self.window_end_us).contains(&at);
        for at in [
            self.first_candidate_us,
            self.entry_us,
            self.baseline_ready_us,
            self.movement_ready_us,
        ]
        .into_iter()
        .flatten()
        {
            if !in_window(at) {
                return Err(ReplayError::ClockRange);
            }
        }
        if let Some(entry) = self.entry_us {
            for at in [
                self.first_candidate_us,
                self.baseline_ready_us,
                self.movement_ready_us,
            ]
            .into_iter()
            .flatten()
            {
                if at < entry {
                    return Err(ReplayError::ClockRange);
                }
            }
        }
        if self.samples.len() > MAX_SAMPLES {
            return Err(ReplayError::SampleLimit);
        }
        let Some(candidate) = self.first_candidate_us else {
            return if self.samples.is_empty() {
                Ok(())
            } else {
                Err(ReplayError::NoCandidateSamples)
            };
        };
        // Reject any unrepresentable grid deadline even when disabled, rather
        // than silently shortening the longest N through saturation.
        candidate
            .checked_add(10_000_000)
            .ok_or(ReplayError::ClockOverflow)?;
        let mut previous_ready = None;
        for sample in &self.samples {
            if !in_window(sample.capture_us)
                || !in_window(sample.ready_us)
                || sample.capture_us < candidate
                || sample.ready_us < sample.capture_us
                || previous_ready.is_some_and(|last| sample.ready_us < last)
            {
                return Err(ReplayError::ClockRange);
            }
            if sample.left.is_some_and(|score| !score.is_finite())
                || sample.right.is_some_and(|score| !score.is_finite())
            {
                return Err(ReplayError::ScoreOverflow);
            }
            previous_ready = Some(sample.ready_us);
        }
        Ok(())
    }
}

fn parse(line: &[u8]) -> Result<Trial, ReplayError> {
    let trial: Trial = serde_json::from_slice(line).map_err(|_| ReplayError::Malformed)?;
    trial.validate()?;
    Ok(trial)
}

#[derive(Debug, Serialize)]
struct FirstConfirmation {
    capture_offset_us: u64,
    ready_offset_us: u64,
    candidate_to_confirmation_us: u64,
    entry_to_confirmation_us: Option<u64>,
    capture_to_result_us: u64,
    added_delay_vs_baseline_us: Option<i64>,
}

#[derive(Debug, Serialize)]
struct SettingResult {
    open: f32,
    closed: f32,
    k: u8,
    n_seconds: u8,
    deadline_offset_us: Option<u64>,
    by_n: bool,
    first_confirmation: Option<FirstConfirmation>,
    late_first_completion: bool,
    confirmed_in_window: bool,
    retained_at_end: bool,
    timeout_count: u8,
    censored_count: u8,
    baseline_by_n: Option<bool>,
    movement_by_n: Option<bool>,
    lost_baseline_by_n_count: Option<u8>,
    lost_baseline_full_window_count: u8,
    #[serde(skip)]
    valid_count: usize,
}

#[derive(Debug, Serialize)]
struct TrialResult {
    schema: &'static str,
    ordinal: usize,
    label: Label,
    evidence: Evidence,
    split: Split,
    family: Family,
    enabled: bool,
    window_duration_us: u64,
    candidate_offset_us: Option<u64>,
    entry_offset_us: Option<u64>,
    baseline_in_window: bool,
    movement_in_window: bool,
    planned_count: u8,
    usable_count: u8,
    unusable_count: u8,
    no_candidate_count: u8,
    no_data_count: u8,
    sample_count: usize,
    valid_count: usize,
    drop_count: usize,
    settings: Vec<SettingResult>,
}

fn accepted(outcome: &Outcome) -> bool {
    match outcome.reason {
        Reason::Disabled | Reason::DiscardedObsolete => false,
        Reason::Reset(reason) => matches!(
            reason,
            ResetReason::SampleGap | ResetReason::GenerationChanged | ResetReason::DroppedSample
        ),
        _ => true,
    }
}

fn evaluate_setting(
    trial: &Trial,
    p: Parameters,
    enabled: bool,
) -> Result<SettingResult, ReplayError> {
    let deadline = trial
        .first_candidate_us
        .map(|at| at + u64::from(p.window_seconds) * 1_000_000);
    let config = if enabled {
        Config {
            enabled: true,
            parameters: Some(p),
        }
    } else {
        Config::default()
    };
    let mut valid_count = 0;
    let mut first = None;
    let mut retained = false;
    let mut by_n = false;
    if let Some(candidate) = trial.first_candidate_us {
        let mut gate = Gate::new(config, candidate).map_err(|_| ReplayError::Evaluation)?;
        let mut last_valid_capture = None;
        for sample in &trial.samples {
            let current = sample.current();
            let result = if sample.dropped_before {
                gate.observe_after_drop(sample.observation(), current)
            } else {
                gate.observe(sample.observation(), current)
            };
            if accepted(&result) {
                valid_count += 1;
                last_valid_capture = Some(sample.capture_us);
            }
        }
        let mut current = trial.samples.last().map_or(
            CurrentContext {
                now_us: trial.window_end_us,
                generation: None,
                camera_permitted: false,
                face_expressions_permitted: false,
            },
            |sample| sample.current(),
        );
        current.now_us = trial.window_end_us;
        let result = if last_valid_capture
            .is_some_and(|at| trial.window_end_us - at > blink::MAX_SAMPLE_GAP_US)
        {
            gate.reset(ResetReason::TimerExpired, current)
        } else {
            gate.check_current(current)
        };
        first = result.first_confirmation;
        by_n = result.met_deadline;
        retained = result.confirmed;
    }
    let baseline_by_n = deadline.map(|end| trial.baseline_ready_us.is_some_and(|at| at <= end));
    let movement_by_n = deadline.map(|end| trial.movement_ready_us.is_some_and(|at| at <= end));
    let observed_deadline = deadline.is_some_and(|end| trial.window_end_us >= end);
    let first_confirmation = first.map(|confirmation| {
        let at = confirmation.ready_us;
        FirstConfirmation {
            capture_offset_us: confirmation.stamp.capture_us - trial.window_start_us,
            ready_offset_us: at - trial.window_start_us,
            candidate_to_confirmation_us: at
                - trial.first_candidate_us.expect("confirmed candidate"),
            entry_to_confirmation_us: trial.entry_us.map(|entry| at - entry),
            capture_to_result_us: at - confirmation.stamp.capture_us,
            // Window offsets fit in i64 even near the u64 clock limit.
            added_delay_vs_baseline_us: trial.baseline_ready_us.map(|baseline| {
                (at - trial.window_start_us) as i64 - (baseline - trial.window_start_us) as i64
            }),
        }
    });
    Ok(SettingResult {
        open: p.open_at_or_below,
        closed: p.closed_at_or_above,
        k: p.minimum_consecutive_closed,
        n_seconds: p.window_seconds,
        deadline_offset_us: deadline.map(|at| at - trial.window_start_us),
        by_n,
        late_first_completion: first
            .is_some_and(|confirmation| deadline.is_some_and(|end| confirmation.ready_us > end)),
        confirmed_in_window: first.is_some(),
        retained_at_end: retained,
        timeout_count: u8::from(observed_deadline && !by_n),
        censored_count: u8::from(deadline.is_some() && !observed_deadline),
        baseline_by_n,
        movement_by_n,
        lost_baseline_by_n_count: observed_deadline
            .then_some(u8::from(baseline_by_n == Some(true) && !by_n)),
        lost_baseline_full_window_count: u8::from(
            trial.baseline_ready_us.is_some() && first.is_none(),
        ),
        first_confirmation,
        valid_count,
    })
}

fn evaluate(trial: &Trial, ordinal: usize, enabled: bool) -> Result<TrialResult, ReplayError> {
    trial.validate()?;
    let mut settings = Vec::with_capacity(40);
    for open_at_or_below in blink::OPEN_GRID {
        for closed_at_or_above in blink::CLOSED_GRID {
            for minimum_consecutive_closed in blink::CLOSED_SAMPLES_GRID {
                for window_seconds in blink::WINDOW_SECONDS_GRID {
                    settings.push(evaluate_setting(
                        trial,
                        Parameters {
                            open_at_or_below,
                            closed_at_or_above,
                            minimum_consecutive_closed,
                            window_seconds,
                        },
                        enabled,
                    )?);
                }
            }
        }
    }
    let valid_count = settings.first().map_or(0, |setting| setting.valid_count);
    debug_assert!(
        settings
            .iter()
            .all(|setting| setting.valid_count == valid_count)
    );
    let usable = valid_count > 0;
    Ok(TrialResult {
        schema: "lamp-blink-replay/1",
        ordinal,
        label: trial.label,
        evidence: trial.evidence,
        split: trial.split,
        family: trial.family,
        enabled,
        window_duration_us: trial.window_end_us - trial.window_start_us,
        candidate_offset_us: trial
            .first_candidate_us
            .map(|at| at - trial.window_start_us),
        entry_offset_us: trial.entry_us.map(|at| at - trial.window_start_us),
        baseline_in_window: trial.baseline_ready_us.is_some(),
        movement_in_window: trial.movement_ready_us.is_some(),
        planned_count: 1,
        usable_count: u8::from(usable),
        unusable_count: u8::from(!usable),
        no_candidate_count: u8::from(trial.first_candidate_us.is_none()),
        no_data_count: u8::from(trial.samples.is_empty()),
        sample_count: trial.samples.len(),
        valid_count,
        drop_count: trial
            .samples
            .iter()
            .filter(|sample| sample.dropped_before)
            .count(),
        settings,
    })
}

fn read_line<R: BufRead>(
    reader: &mut R,
    line: &mut Vec<u8>,
    total: &mut usize,
    limits: Limits,
) -> Result<bool, ReplayError> {
    line.clear();
    loop {
        let buffer = reader.fill_buf().map_err(|_| ReplayError::Input)?;
        if buffer.is_empty() {
            return Ok(!line.is_empty());
        }
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let length = newline.map_or(buffer.len(), |at| at + 1);
        let next_total = total
            .checked_add(length)
            .filter(|count| *count <= limits.input_bytes)
            .ok_or(ReplayError::InputLimit)?;
        if line
            .len()
            .checked_add(length)
            .is_none_or(|count| count > limits.line_bytes)
        {
            return Err(ReplayError::LineLimit);
        }
        line.extend_from_slice(&buffer[..length]);
        reader.consume(length);
        *total = next_total;
        if newline.is_some() {
            return Ok(true);
        }
    }
}

fn replay<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    enabled: bool,
    limits: Limits,
) -> Result<(), ReplayError> {
    let mut line = Vec::new();
    let mut total = 0;
    let mut ordinal = 0;
    while read_line(&mut reader, &mut line, &mut total, limits)? {
        if ordinal == limits.trials {
            return Err(ReplayError::TrialLimit);
        }
        ordinal += 1;
        let trial = parse(&line)?;
        let result = evaluate(&trial, ordinal, enabled)?;
        serde_json::to_writer(&mut writer, &result).map_err(|_| ReplayError::Output)?;
        writer.write_all(b"\n").map_err(|_| ReplayError::Output)?;
    }
    writer.flush().map_err(|_| ReplayError::Output)
}

fn enabled(mut arguments: impl Iterator<Item = OsString>) -> Result<bool, ReplayError> {
    match arguments.next() {
        None => Ok(false),
        Some(argument) if argument == "--enable" && arguments.next().is_none() => Ok(true),
        _ => Err(ReplayError::Arguments),
    }
}

fn main() -> ExitCode {
    let result = enabled(std::env::args_os().skip(1))
        .and_then(|on| replay(io::stdin().lock(), io::stdout().lock(), on, LIMITS));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", error.message());
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::io::Cursor;

    fn sample(at: u64, score: f32) -> Sample {
        let generation = Generation {
            track: 7,
            camera: 11,
            consent: 13,
        };
        Sample {
            capture_us: at,
            ready_us: at,
            generation,
            current_generation: Some(generation),
            camera_permitted: true,
            face_expressions_permitted: true,
            quality_usable: true,
            eyes_observable: true,
            left: Some(score),
            right: Some(score),
            dropped_before: false,
        }
    }

    fn trial() -> Trial {
        Trial {
            schema: Schema::V1,
            label: Label::Person,
            evidence: Evidence::Synthetic,
            split: Split::Regression,
            family: Family::Person,
            window_start_us: 0,
            window_end_us: 1_000_000,
            first_candidate_us: Some(0),
            entry_us: Some(0),
            baseline_ready_us: Some(5_000),
            movement_ready_us: Some(15_000),
            samples: vec![
                sample(0, 0.0),
                sample(10_000, 1.0),
                sample(20_000, 1.0),
                sample(30_000, 0.0),
            ],
        }
    }

    fn row(trial: &Trial) -> Vec<u8> {
        let mut row = serde_json::to_vec(trial).unwrap();
        row.push(b'\n');
        row
    }

    fn run(input: &[u8], enabled: bool) -> Result<Vec<u8>, ReplayError> {
        let mut output = Vec::new();
        replay(Cursor::new(input), &mut output, enabled, LIMITS)?;
        Ok(output)
    }

    fn setting(result: &TrialResult, n: u8, k: u8) -> &SettingResult {
        result
            .settings
            .iter()
            .find(|setting| setting.n_seconds == n && setting.k == k)
            .unwrap()
    }

    #[test]
    fn delayed_ready_time_crosses_n_even_when_capture_is_early() {
        for last_ready in [1_000_000, 1_000_001] {
            let mut trial = trial();
            trial.window_end_us = 1_100_000;
            for (sample, ready) in trial
                .samples
                .iter_mut()
                .zip([800_000, 900_000, 950_000, last_ready])
            {
                sample.ready_us = ready;
            }
            let result = evaluate(&trial, 1, true).unwrap();
            let at_one = setting(&result, 1, 2);
            let first = at_one.first_confirmation.as_ref().unwrap();
            assert_eq!(
                (
                    first.capture_offset_us,
                    first.ready_offset_us,
                    first.capture_to_result_us
                ),
                (30_000, last_ready, last_ready - 30_000)
            );
            assert_eq!(at_one.by_n, last_ready == 1_000_000);
            assert_eq!(at_one.late_first_completion, last_ready > 1_000_000);
            assert_eq!(at_one.timeout_count, u8::from(last_ready > 1_000_000));
            assert_eq!(
                at_one.lost_baseline_by_n_count,
                Some(u8::from(last_ready > 1_000_000))
            );
            assert_eq!(at_one.lost_baseline_full_window_count, 0);
            assert!(setting(&result, 2, 2).by_n);
        }
    }

    #[test]
    fn initially_closed_eyes_and_movement_are_not_blink_confirmation() {
        let mut trial = trial();
        trial.samples = vec![sample(0, 1.0), sample(10_000, 1.0), sample(20_000, 0.0)];
        let result = evaluate(&trial, 1, true).unwrap();
        assert!(result.movement_in_window);
        assert_eq!(result.valid_count, 3);
        for setting in result.settings {
            assert!(!setting.by_n);
            assert!(setting.first_confirmation.is_none());
            assert_eq!(setting.movement_by_n, Some(true));
        }
    }

    #[test]
    fn drop_discards_closure_and_first_post_drop_open_rearms() {
        let mut trial = trial();
        trial.window_end_us = 100_000;
        trial.samples[3].dropped_before = true;
        trial.samples.extend([
            sample(40_000, 1.0),
            sample(50_000, 1.0),
            sample(60_000, 0.0),
        ]);
        let result = evaluate(&trial, 1, true).unwrap();
        assert_eq!((result.drop_count, result.valid_count), (1, 7));
        for setting in result.settings {
            assert_eq!(
                setting
                    .first_confirmation
                    .as_ref()
                    .unwrap()
                    .capture_offset_us,
                60_000
            );
            assert!(setting.by_n && setting.retained_at_end);
        }
    }

    #[test]
    fn revocation_at_delivery_prevents_old_reopening_from_confirming() {
        let mut trial = trial();
        trial.samples[3].face_expressions_permitted = false;
        trial.samples.extend([
            sample(40_000, 0.0),
            sample(50_000, 1.0),
            sample(60_000, 1.0),
            sample(70_000, 0.0),
        ]);
        for sample in &mut trial.samples[4..] {
            sample.generation.consent += 1;
            sample.current_generation = Some(sample.generation);
        }
        let result = evaluate(&trial, 1, true).unwrap();
        assert_eq!(result.valid_count, 7);
        for setting in result.settings {
            assert_eq!(setting.first_confirmation.unwrap().ready_offset_us, 70_000);
        }
    }

    #[test]
    fn reversed_captures_are_fed_to_the_gate_without_sorting_or_omission() {
        let mut trial = trial();
        trial.samples = vec![
            sample(0, 0.0),
            sample(20_000, 1.0),
            Sample {
                ready_us: 30_000,
                ..sample(10_000, 1.0)
            },
            sample(40_000, 0.0),
            sample(50_000, 1.0),
            sample(60_000, 1.0),
            sample(70_000, 0.0),
        ];
        let parsed = parse(&row(&trial)).unwrap();
        assert_eq!(parsed.samples[2].capture_us, 10_000);
        let result = evaluate(&parsed, 1, true).unwrap();
        assert_eq!((result.sample_count, result.valid_count), (7, 6));
        for setting in result.settings {
            assert_eq!(setting.first_confirmation.unwrap().ready_offset_us, 70_000);
        }
    }

    #[test]
    fn tail_coverage_and_retention_are_separate_from_historical_acceptance() {
        for end in [130_000, 130_001] {
            let mut trial = trial();
            trial.window_end_us = end;
            let result = evaluate(&trial, 1, true).unwrap();
            for setting in result.settings {
                assert!(setting.by_n && setting.confirmed_in_window);
                assert_eq!(setting.retained_at_end, end == 130_000);
                assert_eq!(setting.first_confirmation.unwrap().ready_offset_us, 30_000);
                assert_eq!(setting.lost_baseline_full_window_count, 0);
            }
        }
    }

    #[test]
    fn entry_and_signed_paired_delay_are_not_fabricated_or_saturated() {
        let mut trial = trial();
        trial.baseline_ready_us = Some(40_000);
        let result = evaluate(&trial, 1, true).unwrap();
        let first = setting(&result, 1, 2).first_confirmation.as_ref().unwrap();
        assert_eq!(first.entry_to_confirmation_us, Some(30_000));
        assert_eq!(first.added_delay_vs_baseline_us, Some(-10_000));
        trial.entry_us = None;
        trial.baseline_ready_us = None;
        let result = evaluate(&trial, 1, true).unwrap();
        let first = setting(&result, 1, 2).first_confirmation.as_ref().unwrap();
        assert_eq!(
            (
                first.entry_to_confirmation_us,
                first.added_delay_vs_baseline_us
            ),
            (None, None)
        );
    }

    #[test]
    fn unusable_scores_remain_in_the_denominator_and_overflow_is_rejected() {
        let mut trial = trial();
        trial.samples[0].left = None;
        trial.samples[1].left = Some(-0.1);
        trial.samples[2].right = Some(1.1);
        trial.samples[3].eyes_observable = false;
        let result = evaluate(&parse(&row(&trial)).unwrap(), 1, true).unwrap();
        assert_eq!(
            (
                result.planned_count,
                result.usable_count,
                result.unusable_count,
                result.valid_count
            ),
            (1, 0, 1, 0)
        );
        assert!(
            result
                .settings
                .iter()
                .all(|s| s.first_confirmation.is_none())
        );
        trial.samples[0].left = Some(f32::INFINITY);
        assert_eq!(trial.validate(), Err(ReplayError::ScoreOverflow));
        let mut value = serde_json::to_value(self::trial()).unwrap();
        value["samples"][0]["left"] = serde_json::json!(1e100);
        assert!(matches!(
            parse(&serde_json::to_vec(&value).unwrap()),
            Err(ReplayError::ScoreOverflow | ReplayError::Malformed)
        ));
    }

    #[test]
    fn all_fields_including_nullable_keys_are_required() {
        let valid = serde_json::to_value(trial()).unwrap();
        for field in [
            "schema",
            "label",
            "evidence",
            "split",
            "family",
            "window_start_us",
            "window_end_us",
            "first_candidate_us",
            "entry_us",
            "baseline_ready_us",
            "movement_ready_us",
            "samples",
        ] {
            let mut value = valid.clone();
            value.as_object_mut().unwrap().remove(field);
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed,
                "missing {field}"
            );
        }
        for field in [
            "capture_us",
            "ready_us",
            "generation",
            "current_generation",
            "camera_permitted",
            "face_expressions_permitted",
            "quality_usable",
            "eyes_observable",
            "left",
            "right",
            "dropped_before",
        ] {
            let mut value = valid.clone();
            value["samples"][0].as_object_mut().unwrap().remove(field);
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed,
                "missing {field}"
            );
        }
        for field in ["track", "camera", "consent"] {
            let mut value = valid.clone();
            value["samples"][0]["generation"]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed
            );
        }
    }

    #[test]
    fn unknown_fields_at_every_level_and_unknown_enums_are_rejected() {
        let valid = serde_json::to_value(trial()).unwrap();
        for path in ["top", "sample", "generation", "current_generation"] {
            let mut value = valid.clone();
            let object = match path {
                "top" => &mut value,
                "sample" => &mut value["samples"][0],
                field => &mut value["samples"][0][field],
            };
            object["source_path"] = serde_json::json!("private source text");
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed
            );
        }
        for field in ["schema", "label", "evidence", "split", "family"] {
            let mut value = valid.clone();
            value[field] = serde_json::json!("unknown private text");
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed
            );
            let mut value = valid.clone();
            let name = value[field].as_str().unwrap().to_owned();
            value[field] = serde_json::json!({name: null});
            assert_eq!(
                parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
                ReplayError::Malformed
            );
        }
    }

    #[test]
    fn duplicate_keys_trailing_data_invalid_utf8_and_clock_overflow_are_fixed_errors() {
        let row = row(&trial());
        let text = std::str::from_utf8(&row).unwrap();
        let duplicated = text.replacen("{", "{\"label\":\"person\",", 1);
        assert_eq!(
            parse(duplicated.as_bytes()).unwrap_err(),
            ReplayError::Malformed
        );
        for suffix in [
            b"{}".as_slice(),
            b"private trailing text".as_slice(),
            &[0xff],
        ] {
            let mut malformed = row.clone();
            malformed.extend_from_slice(suffix);
            assert_eq!(parse(&malformed).unwrap_err(), ReplayError::Malformed);
        }
        for value in ["18446744073709551616", "-1", "1e400"] {
            let malformed = text.replacen(
                "\"window_start_us\":0",
                &format!("\"window_start_us\":{value}"),
                1,
            );
            assert_eq!(
                parse(malformed.as_bytes()).unwrap_err(),
                ReplayError::Malformed
            );
        }
        assert!(run(b"", true).unwrap().is_empty());
        assert_eq!(run(b"\n", true), Err(ReplayError::Malformed));
    }

    #[test]
    fn inconsistent_clock_ranges_are_rejected_but_exact_thirty_seconds_is_allowed() {
        let valid = trial();
        let mut at_limit = valid.clone();
        at_limit.window_end_us = MAX_WINDOW_US;
        assert!(at_limit.validate().is_ok());
        let mut cases = Vec::new();
        let mut invalid = valid.clone();
        invalid.window_end_us = MAX_WINDOW_US + 1;
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.window_start_us = invalid.window_end_us + 1;
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.first_candidate_us = Some(invalid.window_end_us + 1);
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.entry_us = Some(1);
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.baseline_ready_us = Some(invalid.window_end_us + 1);
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.movement_ready_us = Some(invalid.window_end_us + 1);
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.samples[1].ready_us = 9_999;
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.samples[1].ready_us = invalid.window_end_us + 1;
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.samples[0].ready_us = 15_000;
        cases.push(invalid);
        let mut invalid = valid.clone();
        invalid.first_candidate_us = Some(1);
        cases.push(invalid);
        for invalid in cases {
            assert_eq!(invalid.validate(), Err(ReplayError::ClockRange));
        }
        let overflow = Trial {
            window_start_us: u64::MAX - 10,
            window_end_us: u64::MAX,
            first_candidate_us: Some(u64::MAX - 10),
            entry_us: None,
            baseline_ready_us: None,
            movement_ready_us: None,
            samples: Vec::new(),
            ..valid
        };
        assert_eq!(overflow.validate(), Err(ReplayError::ClockOverflow));
        assert_eq!(
            evaluate(&overflow, 1, false).unwrap_err(),
            ReplayError::ClockOverflow
        );
    }

    #[test]
    fn sample_array_is_bounded_during_deserialization() {
        let mut trial = trial();
        trial.samples = vec![sample(0, 0.0); MAX_SAMPLES];
        let exact = row(&trial);
        assert!(exact.len() < LIMITS.line_bytes);
        assert_eq!(parse(&exact).unwrap().samples.len(), MAX_SAMPLES);
        trial.samples.push(sample(0, 0.0));
        assert_eq!(parse(&row(&trial)).unwrap_err(), ReplayError::Malformed);
        assert_eq!(trial.validate(), Err(ReplayError::SampleLimit));
    }

    #[test]
    fn byte_and_trial_caps_bound_reads_and_processing() {
        assert_eq!(
            (LIMITS.line_bytes, LIMITS.input_bytes, LIMITS.trials),
            (1_048_576, 134_217_728, 5_000)
        );
        let mut trial = trial();
        trial.samples.clear();
        trial.first_candidate_us = None;
        let one = row(&trial);
        let limits = Limits {
            line_bytes: one.len(),
            input_bytes: one.len() * 2,
            trials: 2,
        };
        let mut output = Vec::new();
        replay(Cursor::new(&one), &mut output, true, limits).unwrap();
        assert!(!output.is_empty());
        let mut no_output = Vec::new();
        assert_eq!(
            replay(
                Cursor::new(&one),
                &mut no_output,
                true,
                Limits {
                    line_bytes: one.len() - 1,
                    ..limits
                }
            ),
            Err(ReplayError::LineLimit)
        );
        assert!(no_output.is_empty());
        assert_eq!(
            replay(
                Cursor::new(&one),
                &mut no_output,
                true,
                Limits {
                    input_bytes: one.len() - 1,
                    ..limits
                }
            ),
            Err(ReplayError::InputLimit)
        );
        assert!(no_output.is_empty());
        let two = [one.as_slice(), one.as_slice()].concat();
        replay(Cursor::new(&two), Vec::new(), true, limits).unwrap();
        assert_eq!(
            replay(
                Cursor::new(&two),
                Vec::new(),
                true,
                Limits {
                    trials: 1,
                    ..limits
                }
            ),
            Err(ReplayError::TrialLimit)
        );
        let three = [two.as_slice(), one.as_slice()].concat();
        assert_eq!(
            replay(Cursor::new(&three), Vec::new(), true, limits),
            Err(ReplayError::InputLimit)
        );
        let mut total = usize::MAX;
        assert_eq!(
            read_line(&mut Cursor::new(b"x"), &mut Vec::new(), &mut total, LIMITS),
            Err(ReplayError::InputLimit)
        );
    }

    #[test]
    fn output_and_errors_exclude_private_text_raw_samples_tokens_and_absolute_times() {
        const PRIVATE: &str = "private-person /private/source.jpg";
        let mut value = serde_json::to_value(trial()).unwrap();
        value["identity"] = serde_json::json!(PRIVATE);
        let error = run(&serde_json::to_vec(&value).unwrap(), true).unwrap_err();
        assert_eq!(error, ReplayError::Malformed);
        assert!(!error.message().contains(PRIVATE));
        let mut trial = trial();
        let origin = 9_876_543_210_123;
        trial.window_start_us += origin;
        trial.window_end_us += origin;
        trial.first_candidate_us = trial.first_candidate_us.map(|at| at + origin);
        trial.entry_us = trial.entry_us.map(|at| at + origin);
        trial.baseline_ready_us = trial.baseline_ready_us.map(|at| at + origin);
        trial.movement_ready_us = trial.movement_ready_us.map(|at| at + origin);
        let token = 8_765_432_109_876;
        for sample in &mut trial.samples {
            sample.capture_us += origin;
            sample.ready_us += origin;
            sample.generation.track = token;
            sample.current_generation = Some(sample.generation);
        }
        let output = String::from_utf8(run(&row(&trial), true).unwrap()).unwrap();
        assert!(!output.contains(&origin.to_string()) && !output.contains(&token.to_string()));
        for field in [
            "\"samples\"",
            "\"generation\"",
            "\"current_generation\"",
            "\"capture_us\"",
            "\"ready_us\"",
            "\"left\"",
            "\"right\"",
            "\"track\"",
            "\"source_path\"",
        ] {
            assert!(!output.contains(field));
        }
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(
            value["settings"][0]["first_confirmation"]["ready_offset_us"],
            30_000
        );
    }

    #[test]
    fn io_errors_are_fixed_and_a_successful_run_requires_flush() {
        struct BrokenInput;
        impl io::Read for BrokenInput {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("private input details"))
            }
        }
        let error = replay(io::BufReader::new(BrokenInput), Vec::new(), true, LIMITS).unwrap_err();
        assert_eq!(error, ReplayError::Input);
        assert!(!error.message().contains("private"));
        struct BrokenOutput;
        impl Write for BrokenOutput {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("private output details"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let error = replay(Cursor::new(row(&trial())), BrokenOutput, true, LIMITS).unwrap_err();
        assert_eq!(error, ReplayError::Output);
        assert!(!error.message().contains("private"));
        struct FailedFlush;
        impl Write for FailedFlush {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("private flush details"))
            }
        }
        assert_eq!(
            replay(Cursor::new(row(&trial())), FailedFlush, true, LIMITS),
            Err(ReplayError::Output)
        );
    }

    #[test]
    fn explicit_enable_is_required_and_paths_are_not_arguments() {
        assert!(!enabled(std::iter::empty()).unwrap());
        assert!(enabled([OsString::from("--enable")].into_iter()).unwrap());
        for args in [
            vec!["--enable", "--enable"],
            vec!["input.jsonl"],
            vec!["--enable", "input.jsonl"],
            vec!["--unknown-private-value"],
        ] {
            assert_eq!(
                enabled(args.into_iter().map(OsString::from)),
                Err(ReplayError::Arguments)
            );
        }
        let result = evaluate(&trial(), 1, false).unwrap();
        assert!(!result.enabled);
        assert_eq!((result.settings.len(), result.valid_count), (40, 0));
        for setting in result.settings {
            assert!(!setting.by_n && !setting.confirmed_in_window && !setting.retained_at_end);
            assert!(setting.first_confirmation.is_none());
        }
    }

    #[test]
    fn all_settings_and_trials_are_preserved_without_selection() {
        let result = evaluate(&trial(), 3, true).unwrap();
        assert_eq!(
            (
                result.ordinal,
                result.settings.len(),
                result.planned_count,
                result.valid_count
            ),
            (3, 40, 1, 4)
        );
        for open in blink::OPEN_GRID {
            for closed in blink::CLOSED_GRID {
                for k in blink::CLOSED_SAMPLES_GRID {
                    for n in blink::WINDOW_SECONDS_GRID {
                        assert_eq!(
                            result
                                .settings
                                .iter()
                                .filter(|s| s.open == open
                                    && s.closed == closed
                                    && s.k == k
                                    && s.n_seconds == n)
                                .count(),
                            1
                        );
                    }
                }
            }
        }
        let mut input = row(&trial());
        let mut other = trial();
        other.label = Label::Replay;
        other.family = Family::Replay;
        other.evidence = Evidence::Constant;
        other.split = Split::Holdout;
        input.extend(row(&other));
        let output = run(&input, true).unwrap();
        let records: Vec<Value> = output
            .split(|b| *b == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["ordinal"], 1);
        assert_eq!(records[1]["ordinal"], 2);
        assert_eq!(records[1]["label"], "replay");
        assert_eq!(records[1]["evidence"], "constant");
        assert_eq!(records[1]["split"], "holdout");
        assert_eq!(records[1]["settings"].as_array().unwrap().len(), 40);
    }

    #[test]
    fn no_data_stays_planned_and_censoring_is_not_timeout() {
        let mut trial = trial();
        trial.samples.clear();
        let result = evaluate(&trial, 1, true).unwrap();
        assert_eq!(
            (
                result.planned_count,
                result.usable_count,
                result.unusable_count,
                result.no_data_count,
                result.no_candidate_count
            ),
            (1, 0, 1, 1, 0)
        );
        let complete = setting(&result, 1, 1);
        assert_eq!(
            (
                complete.timeout_count,
                complete.censored_count,
                complete.lost_baseline_by_n_count
            ),
            (1, 0, Some(1))
        );
        let censored = setting(&result, 2, 1);
        assert_eq!(
            (
                censored.timeout_count,
                censored.censored_count,
                censored.lost_baseline_by_n_count
            ),
            (0, 1, None)
        );
        for setting in &result.settings {
            assert!(setting.first_confirmation.is_none());
            assert_eq!(setting.lost_baseline_full_window_count, 1);
        }
    }

    #[test]
    fn no_candidate_counts_full_window_baseline_loss_without_inventing_n() {
        let mut trial = trial();
        trial.first_candidate_us = None;
        trial.samples.clear();
        let result = evaluate(&trial, 1, true).unwrap();
        assert_eq!(
            (
                result.planned_count,
                result.no_candidate_count,
                result.no_data_count
            ),
            (1, 1, 1)
        );
        assert!(result.baseline_in_window);
        for setting in result.settings {
            assert!(!setting.by_n);
            assert_eq!(setting.deadline_offset_us, None);
            assert_eq!(setting.baseline_by_n, None);
            assert_eq!(setting.lost_baseline_by_n_count, None);
            assert_eq!(setting.lost_baseline_full_window_count, 1);
            assert_eq!(setting.timeout_count, 0);
        }
        trial.samples.push(sample(0, 0.0));
        assert_eq!(trial.validate(), Err(ReplayError::NoCandidateSamples));
    }
}
