//! Silero VAD's cost a window, under tract (pai-eyes until now) against the
//! network computed here (`own_speech::silero`), on the same pinned file, for
//! a lamp micro-bench: `silero_bench MODEL [SECONDS]`. The signal is made up
//! here (tones in noise, the same every run): no sound is read or kept.
//!
//! - **Same answers:** first both ways read the same 4,000 windows with their
//!   state carried; the largest probability difference is printed.
//! - **Cost:** then each way alone, in blocks of SECONDS / 8 (default 60 s in
//!   all), ABBA, in two patterns: `bursts`, 4 windows back to back each 128
//!   ms, as the eyes read them (`own_speech::BURST_WINDOWS`), the thread
//!   asleep between, and `back-to-back`. Each window is timed by this
//!   thread's own CPU clock, so a wait for a core is not counted, and by the
//!   wall clock.
//!
//! Prints numbers only.
#![allow(unsafe_code)]

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use pai_eyes::own_speech::silero::{INPUT, Net, State, Work};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A burst's windows and how often one comes, as the eyes read them.
const BURST: usize = 4;
const BURST_EVERY: Duration = Duration::from_millis(128);

/// This thread's CPU time, in seconds.
fn cpu_s() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid pointer to a timespec on this stack.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

/// Tones at speech-like pitches, switched on and off, in noise: -1 to 1.
fn signal(samples: usize) -> Vec<f32> {
    let mut noise = 7u64;
    (0..samples)
        .map(|n| {
            noise = noise
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let unit = (noise >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
            let t = n as f32 / 16_000.0;
            let on = ((t * 1.7).sin() > 0.0) as u8 as f32;
            let voice = 0.25 * (2.0 * std::f32::consts::PI * 180.0 * t).sin()
                + 0.12 * (2.0 * std::f32::consts::PI * 540.0 * t).sin()
                + 0.06 * (2.0 * std::f32::consts::PI * 1_260.0 * t).sin();
            on * voice + 0.01 * unit
        })
        .collect()
}

/// One way of reading a window, its state carried.
trait Way {
    fn read(&mut self, input: &[f32; INPUT]) -> Result<f32>;
    fn reset(&mut self) -> Result<()>;
}

struct Here<'a> {
    net: &'a Net,
    state: State,
    work: Work,
}

impl Way for Here<'_> {
    fn read(&mut self, input: &[f32; INPUT]) -> Result<f32> {
        Ok(self.net.step(input, &mut self.state, &mut self.work))
    }
    fn reset(&mut self) -> Result<()> {
        self.state = State::default();
        Ok(())
    }
}

struct Tract {
    plan: Arc<TypedRunnableModel>,
    state: Tensor,
    rate: Tensor,
}

impl Way for Tract {
    fn read(&mut self, input: &[f32; INPUT]) -> Result<f32> {
        let outputs = self.plan.run(tvec!(
            Tensor::from_shape(&[1, INPUT], input)?.into(),
            self.state.clone().into(),
            self.rate.clone().into()
        ))?;
        let probability = *outputs[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .next()
            .ok_or("no probability")?;
        self.state = outputs[1].clone().into_tensor();
        Ok(probability)
    }
    fn reset(&mut self) -> Result<()> {
        self.state = Tensor::zero::<f32>(&[2, 1, 128])?;
        Ok(())
    }
}

/// The windows' CPU and wall times, in seconds.
#[derive(Default)]
struct Times {
    cpu: Vec<f64>,
    wall: Vec<f64>,
}

impl Times {
    fn say(&mut self, name: &str) {
        for v in [&mut self.cpu, &mut self.wall] {
            v.sort_by(f64::total_cmp);
        }
        let q = |v: &[f64], p: f64| v[((v.len() - 1) as f64 * p) as usize] * 1e3;
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64 * 1e3;
        println!(
            "{name}: {} windows; CPU ms a window mean {:.3} p50 {:.3} p95 {:.3}; wall ms mean {:.3} p50 {:.3} p95 {:.3}",
            self.cpu.len(),
            mean(&self.cpu),
            q(&self.cpu, 0.5),
            q(&self.cpu, 0.95),
            mean(&self.wall),
            q(&self.wall, 0.5),
            q(&self.wall, 0.95)
        );
    }
}

/// `way` alone for `seconds`, from window `*k` on (round the signal), in
/// bursts of [`BURST`] each [`BURST_EVERY`] or back to back.
fn block(
    way: &mut dyn Way,
    sound: &[f32],
    k: &mut usize,
    seconds: f64,
    bursts: bool,
    times: &mut Times,
) -> Result<()> {
    let windows = (sound.len() - INPUT) / 512;
    let began = Instant::now();
    while began.elapsed().as_secs_f64() < seconds {
        let burst_began = Instant::now();
        for _ in 0..if bursts { BURST } else { 1 } {
            if *k == windows {
                *k = 0;
                way.reset()?;
            }
            let input: &[f32; INPUT] = sound[*k * 512..*k * 512 + INPUT].try_into()?;
            let (c0, w0) = (cpu_s(), Instant::now());
            std::hint::black_box(way.read(std::hint::black_box(input))?);
            times.cpu.push(cpu_s() - c0);
            times.wall.push(w0.elapsed().as_secs_f64());
            *k += 1;
        }
        if bursts {
            std::thread::sleep(BURST_EVERY.saturating_sub(burst_began.elapsed()));
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let model = Path::new(args.get(1).ok_or("usage: silero_bench MODEL [SECONDS]")?);
    let seconds: f64 = args.get(2).map_or(Ok(60.0), |s| s.parse())?;
    // The file must be the pinned one: pai-eyes' own loader checks its size and SHA-256.
    pai_eyes::own_speech::Vad::load(model)?;
    let bytes = std::fs::read(model)?;
    let net = Net::from_onnx(&bytes)?;
    let plan = tract_onnx::onnx()
        .model_for_read(&mut bytes.as_slice())?
        .with_input_fact(0, f32::fact([1, INPUT]).into())?
        .with_input_fact(1, f32::fact([2, 1, 128]).into())?
        .with_input_fact(2, i64::scalar_fact().into())?
        .into_optimized()?
        .into_runnable()?;
    // 4,000 windows of 512, the context before the first.
    let sound = signal(4_000 * 512 + INPUT);
    let mut here = Here {
        net: &net,
        state: State::default(),
        work: Work::default(),
    };
    let mut tract = Tract {
        plan,
        state: Tensor::zero::<f32>(&[2, 1, 128])?,
        rate: tensor0(16_000i64),
    };
    let mut worst = 0.0f32;
    for k in 0..4_000 {
        let input: &[f32; INPUT] = sound[k * 512..k * 512 + INPUT].try_into()?;
        worst = worst.max((here.read(input)? - tract.read(input)?).abs());
    }
    println!(
        "same answers: 4000 windows, largest |probability difference| here against tract {worst:.2e}"
    );
    for bursts in [true, false] {
        let pattern = if bursts { "bursts" } else { "back-to-back" };
        let (mut here_times, mut tract_times) = (Times::default(), Times::default());
        let (mut here_k, mut tract_k) = (0, 0);
        here.reset()?;
        tract.reset()?;
        for first_here in [true, false, false, true] {
            if first_here {
                block(
                    &mut here,
                    &sound,
                    &mut here_k,
                    seconds / 8.0,
                    bursts,
                    &mut here_times,
                )?;
            } else {
                block(
                    &mut tract,
                    &sound,
                    &mut tract_k,
                    seconds / 8.0,
                    bursts,
                    &mut tract_times,
                )?;
            }
        }
        here_times.say(&format!("{pattern} here"));
        tract_times.say(&format!("{pattern} tract"));
    }
    Ok(())
}
