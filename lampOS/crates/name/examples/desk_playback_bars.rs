//! Host-only admission gate after the unchanged 0.90 name grids.
//! The route bit belongs to the time of the scored sound, including late scores.
use lamp_name::{
    hear::Hearer,
    quiet::{LEAD, Quiet},
    said::Hearings,
};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone, Copy)]
struct Score {
    at: usize,
    now: usize,
    value: f32,
}

fn scores(hearer: &mut Quiet<Hearer>, pcm: &[u8]) -> Result<Vec<Score>, Error> {
    if !pcm.len().is_multiple_of(640) {
        return Err("incomplete 20 ms frame".into());
    }
    hearer.forget();
    let mut result = Vec::new();
    for bytes in pcm.chunks_exact(640) {
        let frame: [i16; 320] =
            std::array::from_fn(|i| i16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]));
        let block = hearer.hear(&frame)?;
        let first = hearer.steps() + 1 - block.scores.len();
        for (step, score) in (first..).zip(block.scores) {
            result.push(Score {
                now: step * 80,
                at: step.saturating_sub(score.late as usize) * 80,
                value: score.name,
            });
        }
    }
    if result.len() != pcm.len() / 2560 {
        return Err("unexpected score count".into());
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum Support {
    None,
    Render(f32),
    Residual(f64),
}

struct Candidate {
    label: String,
    bar: f32,
    support: Support,
    hearings: Hearings,
    count: usize,
}
impl Candidate {
    fn new(label: String, bar: f32, support: Support) -> Self {
        Self {
            label,
            bar,
            support,
            hearings: Hearings::new(0.9),
            count: 0,
        }
    }
    fn allows(&self, linear: bool, score: f32, reference: f32, levels: &[f64]) -> bool {
        !linear
            || (score >= self.bar
                && match self.support {
                    Support::None => true,
                    Support::Render(margin) => score - reference >= margin,
                    Support::Residual(power) => {
                        levels.iter().filter(|&&e| e >= power).take(8).count() == 8
                    }
                })
    }
}

fn candidates() -> Vec<Candidate> {
    let mut result = Vec::new();
    for bar in [0.90, 0.95, 0.97, 0.98, 0.99, 0.995, 0.997, 0.999] {
        result.push(Candidate::new(format!("bar-{bar:.3}"), bar, Support::None));
    }
    for bar in [0.90, 0.95, 0.98] {
        for margin in [0.03, 0.10] {
            result.push(Candidate::new(
                format!("bar-{bar:.3}-ref-{margin:.2}"),
                bar,
                Support::Render(margin),
            ));
        }
        for db in [-55, -50] {
            result.push(Candidate::new(
                format!("bar-{bar:.3}-post-{db}"),
                bar,
                Support::Residual(10f64.powf(f64::from(db) / 10.)),
            ));
        }
    }
    result
}

fn using_linear(route: &[u8], sound_ms: usize) -> bool {
    let end = sound_ms / 10;
    route[end.saturating_sub(8)..end].contains(&1)
}

// A stream can return a step late while the other stream returns one from
// the current instant. Admit only votes owned by their own sound interval.
fn routed_vote(w: Score, p: Score, linear: bool, post_linear: bool, pass: bool) -> Score {
    let wake = if linear && pass { w.value } else { 0.0 };
    if !post_linear && (p.value >= wake || !linear) {
        return p;
    }
    Score { value: wake, ..w }
}

#[derive(Clone, Copy, PartialEq)]
enum Replay {
    Single,
    Continuous,
    RestoredOnly,
    AllContinuous,
}

fn process(
    hearer: &mut Quiet<Hearer>,
    folder: &Path,
    out: &mut impl Write,
    mode: Replay,
) -> Result<(), Error> {
    let continuous = mode != Replay::Single;
    let key = folder
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid file name")?;
    let wake = fs::read(folder.join("wake.pcm"))?;
    let post = fs::read(folder.join("post.pcm"))?;
    let render = fs::read(folder.join("reference.pcm"))?;
    let route = fs::read(folder.join("linear-route.u8"))?;
    if wake.len() != post.len() || wake.len() != render.len() || route.len() * 320 != wake.len() {
        return Err("inconsistent stream lengths".into());
    }
    let clean = scores(hearer, &post)?;
    let mic = if post == wake {
        clean.clone()
    } else {
        scores(hearer, &wake)?
    };
    let reference = if continuous {
        clean.clone()
    } else {
        scores(hearer, &render)?
    };
    let levels: Vec<f64> = post
        .chunks_exact(320)
        .map(|block| {
            block
                .chunks_exact(2)
                .map(|p| (f64::from(i16::from_le_bytes([p[0], p[1]])) / 32768.).powi(2))
                .sum::<f64>()
                / 160.
        })
        .collect();
    let clock = Instant::now();
    let mut original = Hearings::new(0.90);
    let mut original_count = 0;
    let mut variants = if mode == Replay::RestoredOnly {
        vec![Candidate::new(
            "post-or-linear-0.950-post45".into(),
            0.95,
            Support::Residual(10f64.powf(-4.5)),
        )]
    } else if continuous {
        vec![
            Candidate::new("bar-0.900".into(), 0.90, Support::None),
            Candidate::new(
                "history-post55".into(),
                0.90,
                Support::Residual(10f64.powf(-5.5)),
            ),
            Candidate::new(
                "history-0.950-post45".into(),
                0.95,
                Support::Residual(10f64.powf(-4.5)),
            ),
            Candidate::new(
                "history-0.980-post48".into(),
                0.98,
                Support::Residual(10f64.powf(-4.8)),
            ),
        ]
    } else {
        candidates()
    };
    if mode == Replay::AllContinuous {
        variants.push(Candidate::new(
            "post-or-linear-0.950-post45".into(),
            0.95,
            Support::Residual(10f64.powf(-4.5)),
        ));
    }
    // The reference model can return a score late. Only information already
    // emitted by both scorers at this decision is visible to the guard.
    let mut rendered = vec![0f32; reference.len() + 1];
    for ((w, r), p) in mic.iter().zip(&reference).zip(&clean) {
        if w.now != r.now || w.now != p.now {
            return Err("model clocks disagree".into());
        }
        let time = |ms: usize| clock + Duration::from_millis(ms as u64);
        if let Some(h) = original.score_of(p.value, time(p.at), time(p.now)) {
            original_count += 1;
            writeln!(
                out,
                "{key}\tcurrent\theard\t{}\t{:.7}",
                p.now.saturating_sub(h.ago_ms as usize),
                h.score
            )?;
        }
        rendered[r.at / 80] = rendered[r.at / 80].max(r.value);
        let end = w.at / 10;
        let linear = using_linear(&route, w.at);
        let reference_max = rendered[(w.at / 80).saturating_sub(6)..=w.at / 80]
            .iter()
            .copied()
            .fold(0f32, f32::max);
        for c in &mut variants {
            // The energy check uses only final AEC samples preceding this score.
            // Eight above-threshold 10 ms blocks in the last 800 ms corroborate the hearing.
            let pass = c.allows(
                linear,
                w.value,
                reference_max,
                &levels[end.saturating_sub(80)..end],
            );
            let vote = if continuous && matches!(c.support, Support::Residual(_)) {
                let post_end = p.at / 10;
                let corroborated = c.label == "post-or-linear-0.950-post45"
                    && p.value >= 0.90
                    && levels[post_end.saturating_sub(80)..post_end]
                        .iter()
                        .filter(|&&e| e >= 10f64.powf(-4.5))
                        .take(8)
                        .count()
                        == 8;
                routed_vote(
                    *w,
                    *p,
                    linear,
                    using_linear(&route, p.at) && !corroborated,
                    pass,
                )
            } else {
                Score {
                    value: if pass { w.value } else { 0.0 },
                    ..*w
                }
            };
            if let Some(h) = c
                .hearings
                .score_of(vote.value, time(vote.at), time(vote.now))
            {
                c.count += 1;
                writeln!(
                    out,
                    "{key}\t{}\theard\t{}\t{:.7}",
                    c.label,
                    w.now.saturating_sub(h.ago_ms as usize),
                    h.score
                )?;
            }
        }
    }
    writeln!(out, "{key}\tcurrent\tend\t{}\t{original_count}", mic.len())?;
    for c in variants {
        writeln!(out, "{key}\t{}\tend\t{}\t{}", c.label, mic.len(), c.count)?;
    }
    Ok(())
}
fn main() -> Result<(), Error> {
    let mut args = env::args_os().skip(1);
    let models = args.next().ok_or("missing models")?;
    let h = Hearer::load(Path::new(&models))?
        .with_step_ms(10)?
        .with_wake(0.03, 0.9)?
        .waiting(true)
        .with_lead(LEAD)?;
    let mut h = Quiet::new(h, None);
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut args = args.peekable();
    let mode = if args.next_if(|s| s == "--restore-current-hits").is_some() {
        Replay::RestoredOnly
    } else if args.next_if(|s| s == "--continuous-all").is_some() {
        Replay::AllContinuous
    } else if args.next_if(|s| s == "--continuous").is_some() {
        Replay::Continuous
    } else {
        Replay::Single
    };
    for folder in args {
        process(&mut h, Path::new(&folder), &mut out, mode)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stricter_bar_applies_only_to_linear_source() {
        for c in candidates() {
            assert!(c.allows(false, 0.91, 1.0, &[]));
        }
        let c = Candidate::new(String::new(), 0.98, Support::None);
        assert!(!c.allows(true, 0.979, 0., &[]));
        assert!(c.allows(true, 0.98, 0., &[]));
    }
    #[test]
    fn a_late_vote_must_belong_to_its_own_source_interval() {
        let mut route = [0; 24];
        route[8..16].fill(1);
        let w = Score {
            at: 80,
            now: 240,
            value: 0.999,
        };
        let p = Score {
            at: 240,
            now: 240,
            value: 0.91,
        };
        assert!(!using_linear(&route, w.at));
        assert!(using_linear(&route, 160));
        // A high hybrid score in a current-path interval must be ignored.
        let selected = routed_vote(
            w,
            p,
            using_linear(&route, w.at),
            using_linear(&route, p.at),
            true,
        );
        assert_eq!(selected.value, p.value);
        assert_eq!(selected.at, p.at);
        // Simultaneous late arrivals can be from two legitimately owned sounds.
        let w = Score { at: 160, ..w };
        assert_eq!(routed_vote(w, p, true, false, true).at, w.at);
        assert_eq!(routed_vote(w, p, true, false, false).at, p.at);
        assert_eq!(routed_vote(w, p, false, true, true).value, 0.0);
    }
    #[test]
    fn support_requires_independent_evidence() {
        let c = Candidate::new(String::new(), 0.95, Support::Render(0.10));
        assert!(!c.allows(true, 0.97, 0.90, &[]));
        assert!(c.allows(true, 0.97, 0.80, &[]));
        let c = Candidate::new(String::new(), 0.95, Support::Residual(0.01));
        assert!(!c.allows(true, 0.97, 0., &[0.02; 7]));
        assert!(c.allows(true, 0.97, 0., &[0.02; 8]));
    }
}
