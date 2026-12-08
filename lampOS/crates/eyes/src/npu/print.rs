//! The face print on the NPU (#8964), behind `LAMP_EYES_NPU`'s `,print`:
//! SFace on lamp-npu's `print` op, the aligned face (`who::align`, f32
//! planes 0..255) sent as it is and made half floats there, the print
//! (`fc1`, 128 numbers) back and made of length one here, as
//! `who::Recogniser::print` makes the CPU's.
//!
//! Only recognition checks ask it. A print that may be kept is the CPU's
//! ([`may_ask`]): a face being remembered, a speaker's anchor with
//! `LAMP_REMEMBER_SPEAKER`, and, while a face from a photo waits for its
//! person's yes, every check's print, since one that matches the photo is
//! kept with it on that yes (`photo::Unconfirmeds::saw`). So every kept
//! print stays a CPU print, as all the kept prints the NPU's were measured
//! against were (lamp-6baf, 5 Dec: 2,635 recorded checks, the likeness
//! within 0.0011 of the CPU's).
//!
//! - `shadow` (`,print=shadow`, or `,print` after `shadow`): the CPU's print
//!   decides; the NPU prints the same face, and every minute the journal
//!   says how the two agreed, naming nobody: the same face's two prints'
//!   cosine, the likeness differences to everyone known, the checks on the
//!   other side of a bar, and both paths' times.
//! - `on`: the NPU's print decides, but the CPU prints the check when the
//!   NPU fails (any refusal, no socket, a late or malformed answer), and
//!   when any likeness the check decides by is within [`PRINT_BORDER`] of
//!   a bar ([`BARS`]): to each person kept, and after a gap to the held
//!   face's last print (`who::decision_likenesses`). The NPU's largest
//!   difference measured on lamp-6baf is under a quarter of the border; the
//!   held face's last print, in memory only, may be the NPU's too, which at
//!   most doubles that, still under half of it: so no name can differ from
//!   the CPU's.
use super::{Breaker, Failure, MOST_TIMES, Mode, exchange, ms, percentile, through};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

/// The aligned face: 112 square, three planes.
pub const SIDE: usize = 112;
pub const VALUES: usize = 3 * SIDE * SIDE;
/// A print's numbers.
pub const PRINT: usize = 128;
/// The bars a likeness is judged at: the hold's, a rematch's and the
/// mismatch rule's 0.30 (`who::HOLD_LIKENESS`, `REMATCH_LIKENESS`,
/// `NEAR_PERSON`), a match's 0.363 (`who::SAME_PERSON`), and #9601's strict
/// 0.36 and 0.45, guarded too should that switch be on.
pub const BARS: [(&str, f32); 4] = [
    ("0.30", crate::who::HOLD_LIKENESS),
    ("0.36", 0.36),
    ("0.363", crate::who::SAME_PERSON),
    ("0.45", 0.45),
];
/// In `on`, an NPU likeness this near a bar is checked by the CPU's print.
/// The NPU's largest difference from the CPU's was 0.0011 on lamp-6baf's
/// 2,635 recorded checks (0.0026 emulated); 2.7 % of those checks had
/// someone this near a bar.
pub const PRINT_BORDER: f32 = 0.005;
/// How often the journal says how the prints went.
pub const REPORT_EVERY: Duration = Duration::from_secs(60);

/// Whether this check's print may come from the NPU: never while a face
/// is being remembered, while a recognition print may become a speaker's
/// kept anchor (`LAMP_REMEMBER_SPEAKER`), nor while a face from a photo
/// waits for its person's yes (`photo_waiting`), whose matching prints are
/// kept with it on that yes.
pub fn may_ask(taking: bool, remember_speaker: bool, photo_waiting: bool) -> bool {
    !taking && !remember_speaker && !photo_waiting
}

/// The ask's line for one aligned face.
pub fn ask_line() -> Value {
    json!({"op": "print", "width": SIDE, "height": SIDE, "layout": "rgb_planar_f32", "bytes": 4 * VALUES})
}

/// The aligned face's values as the bytes asked: little-endian f32, each
/// clamped to 0..255 (`who::align`'s bilinear sums overshoot 255 by float
/// error, 255.00002 in half of lamp-6baf's recorded faces); a value not a
/// number is no face to send.
pub fn aligned_bytes(aligned: &[f32]) -> Result<Vec<u8>, String> {
    if let Some(index) = aligned.iter().position(|value| !value.is_finite()) {
        return Err(format!("value {index} of the aligned face is not a number"));
    }
    Ok(aligned
        .iter()
        .flat_map(|value| value.clamp(0.0, 255.0).to_le_bytes())
        .collect())
}

/// A print of length one, as `who` makes the CPU's; `None` for one of
/// another length or of no length.
pub fn unit(values: &[f32]) -> Option<Vec<f32>> {
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    (values.len() == PRINT && length.is_finite() && length > 1e-6)
        .then(|| values.iter().map(|v| v / length).collect())
}

/// The print an answer's one tensor holds: `[1, 128]`, read through its
/// quantisation, then of length one.
pub fn print_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = tensors else {
        return Err(format!("{} tensors, not 1", tensors.len()));
    };
    if described["dims"] != json!([1, PRINT]) {
        return Err(format!("a print of {}, not [1, 128]", described["dims"]));
    }
    let values = super::dequantise(described, bytes)?;
    unit(&values).ok_or_else(|| "a print of no length".to_owned())
}

/// The NPU's print of one face, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintAnswer {
    pub print: Vec<f32>,
    pub took: Duration,
}

/// Asks the socket at `socket` for one aligned face's print, within `wait`.
pub fn ask(socket: &Path, aligned: &[f32], wait: Duration) -> Result<PrintAnswer, Failure> {
    let began = Instant::now();
    if aligned.len() != VALUES {
        return Err(Failure::Failed(format!(
            "an aligned face of {} values",
            aligned.len()
        )));
    }
    let face = aligned_bytes(aligned).map_err(Failure::Failed)?;
    let (answer, bytes) = exchange(socket, &ask_line(), &face, wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    let print = print_of(tensors, &bytes).map_err(Failure::Failed)?;
    Ok(PrintAnswer {
        print,
        took: began.elapsed(),
    })
}

fn likeness(one: &[f32], other: &[f32]) -> f32 {
    one.iter().zip(other).map(|(a, b)| a * b).sum()
}

fn keep<T>(values: &mut Vec<T>, value: T) {
    if values.len() < MOST_TIMES {
        values.push(value);
    }
}

/// The value at `share` of `values`, by nearest rank.
fn rank(values: &[f32], share: f64) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = ((share * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[at - 1])
}

/// How one minute's prints went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrintAgreement {
    /// `shadow`: faces both printed, compared.
    pub compared: u64,
    /// Each compared face's two prints' cosine.
    pub same: Vec<f32>,
    /// `|likeness(NPU) - likeness(CPU)|` to each person known, per face.
    pub differences: Vec<f32>,
    pub difference_sum: f64,
    pub difference_count: u64,
    pub difference_max: f32,
    /// Faces on the other side of a bar than the CPU's, by bar, with the
    /// largest distance from it either print had.
    pub flips: BTreeMap<&'static str, (u64, f32)>,
    /// Faces with someone within [`PRINT_BORDER`] of a bar.
    pub near_bar: u64,
    pub cpu_times: Vec<Duration>,
    pub npu_times: Vec<Duration>,
    /// `on`: faces the NPU's print decided, those the CPU's decided at a
    /// bar, and those it decided as the NPU failed.
    pub npu_prints: u64,
    pub guarded: u64,
    pub fallbacks: u64,
    pub failures: BTreeMap<String, u64>,
}

impl PrintAgreement {
    /// One face both printed: the CPU's print, the NPU's, and the likeness
    /// to each person known of each.
    pub fn compare(
        &mut self,
        cpu: &[f32],
        npu: &[f32],
        cpu_likeness: &[f32],
        npu_likeness: &[f32],
    ) {
        self.compared += 1;
        keep(&mut self.same, likeness(cpu, npu));
        let mut near = false;
        for (&a, &b) in cpu_likeness.iter().zip(npu_likeness) {
            let difference = (a - b).abs();
            keep(&mut self.differences, difference);
            self.difference_sum += f64::from(difference);
            self.difference_count += 1;
            self.difference_max = self.difference_max.max(difference);
            for (label, bar) in BARS {
                if (a >= bar) != (b >= bar) {
                    let entry = self.flips.entry(label).or_default();
                    entry.0 += 1;
                    entry.1 = entry.1.max((a - bar).abs().max((b - bar).abs()));
                }
                near |= (a - bar).abs() < PRINT_BORDER;
            }
        }
        self.near_bar += u64::from(near);
    }

    fn failed(&mut self, failure: &Failure) {
        *self.failures.entry(failure.word().to_owned()).or_default() += 1;
    }

    fn quiet(&self) -> bool {
        self.compared == 0
            && self.npu_prints == 0
            && self.guarded == 0
            && self.fallbacks == 0
            && self.failures.is_empty()
    }

    /// The minute's journal line: counts and numbers, no name.
    pub fn line(&self, mode: Mode) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let times = |label: &str, times: &[Duration]| {
            format!(
                "{label} p50 {} p95 {} ms",
                ms(percentile(times, 0.5)),
                ms(percentile(times, 0.95))
            )
        };
        let (npu, cpu) = (times("NPU", &self.npu_times), times("CPU", &self.cpu_times));
        match mode {
            Mode::On => format!(
                "{} print=on, last minute: {} faces printed by the NPU, {} by the CPU within PRINT_BORDER ({PRINT_BORDER}) of a bar, {} by the CPU as the NPU failed (NPU failed: {failures}); {npu}, {cpu}",
                super::ENVIRONMENT,
                self.npu_prints,
                self.guarded,
                self.fallbacks
            ),
            _ => {
                let same = match (
                    rank(&self.same, 0.05),
                    self.same.iter().copied().reduce(f32::min),
                ) {
                    (Some(p5), Some(least)) => {
                        format!("same face's prints' cosine p5 {p5:.4} min {least:.4}")
                    }
                    _ => "same face's prints' cosine -".to_owned(),
                };
                let difference = if self.difference_count == 0 {
                    "likeness difference -".to_owned()
                } else {
                    format!(
                        "likeness difference to everyone known mean {:.4} p99 {:.4} max {:.4}",
                        self.difference_sum / self.difference_count as f64,
                        rank(&self.differences, 0.99).unwrap_or(0.0),
                        self.difference_max
                    )
                };
                let flips = if self.flips.is_empty() {
                    "none".to_owned()
                } else {
                    self.flips
                        .iter()
                        .map(|(bar, (count, margin))| format!("{bar} {count} (within {margin:.4})"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                format!(
                    "{} print=shadow, last minute: {} faces compared, {same}, {difference}; other side of a bar than the CPU: {flips}; {} with someone within PRINT_BORDER ({PRINT_BORDER}) of a bar; {cpu}, {npu}; NPU failed: {failures}",
                    super::ENVIRONMENT,
                    self.compared,
                    self.near_bar
                )
            }
        }
    }
}

/// Asks the NPU for an aligned face's print.
pub type PrintAsker = Box<dyn FnMut(&[f32]) -> Result<PrintAnswer, Failure> + Send>;

/// `,print`'s state on the look's thread.
pub struct Prints {
    pub mode: Mode,
    asker: PrintAsker,
    pub agreement: PrintAgreement,
    said_at: Instant,
    /// The print's own breaker (`super::Breaker`).
    pub breaker: Breaker,
}

impl Prints {
    pub fn new(mode: Mode, asker: PrintAsker, now: Instant) -> Self {
        Self {
            mode,
            asker,
            agreement: PrintAgreement::default(),
            said_at: now,
            breaker: Breaker::new("print"),
        }
    }

    /// One recognition check's print of `aligned`: `likeness` gives a
    /// print's likeness to each person known, `cpu` the CPU's print.
    pub fn print<E>(
        &mut self,
        aligned: &[f32],
        likeness: impl Fn(&[f32]) -> Vec<f32>,
        cpu: impl FnOnce() -> Result<Vec<f32>, E>,
    ) -> Result<Vec<f32>, E> {
        let agreement = &mut self.agreement;
        match self.mode {
            Mode::Off => cpu(),
            Mode::Shadow => {
                let npu = through(&mut self.breaker, || (self.asker)(aligned));
                let began = Instant::now();
                let found = cpu();
                let took = began.elapsed();
                if let Ok(found) = &found {
                    keep(&mut agreement.cpu_times, took);
                    match &npu {
                        Ok(answer) => {
                            keep(&mut agreement.npu_times, answer.took);
                            agreement.compare(
                                found,
                                &answer.print,
                                &likeness(found),
                                &likeness(&answer.print),
                            );
                        }
                        Err(failure) => agreement.failed(failure),
                    }
                }
                found
            }
            Mode::On => {
                let npu = through(&mut self.breaker, || (self.asker)(aligned));
                let answer = match npu {
                    Ok(answer) => answer,
                    Err(failure) => {
                        agreement.failed(&failure);
                        agreement.fallbacks += 1;
                        let began = Instant::now();
                        let found = cpu();
                        keep(&mut agreement.cpu_times, began.elapsed());
                        return found;
                    }
                };
                keep(&mut agreement.npu_times, answer.took);
                let at_a_bar = likeness(&answer.print)
                    .iter()
                    .any(|how| BARS.iter().any(|(_, bar)| (how - bar).abs() < PRINT_BORDER));
                if at_a_bar {
                    agreement.guarded += 1;
                    let began = Instant::now();
                    let found = cpu();
                    keep(&mut agreement.cpu_times, began.elapsed());
                    return found;
                }
                agreement.npu_prints += 1;
                Ok(answer.print)
            }
        }
    }

    /// Every [`REPORT_EVERY`], the journal's line, and the counts begin
    /// again; nothing for a quiet minute.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        self.said_at = now;
        let agreement = std::mem::take(&mut self.agreement);
        (!agreement.quiet()).then(|| agreement.line(self.mode))
    }
}
