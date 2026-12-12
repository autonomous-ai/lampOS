//! The detector's CPU savers ([`Cost`]): `LAMP_EYES_SPEECH_GATE` as the
//! study ran it (lamp-vision-evals `data/npu-silero-20261211/scripts/
//! gen_probs.py`, variant `g50k20`), `LAMP_EYES_SPEECH_BURST` the same
//! probabilities and spans a little later, and both off as before.
use super::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Call {
    Read(f32),
    Skip,
    Reset,
}

/// A model that carries something from window to window, as Silero's state
/// and context do, and keeps every call with the time of the block it came
/// in. Its probability rises with the sound and falls off over a few windows
/// after it; `script` gives the next reads' probabilities instead while any
/// are left.
struct Carried {
    state: f64,
    context: f32,
    calls: Vec<(Call, u64)>,
    clock: Rc<Cell<u64>>,
    script: VecDeque<f32>,
}

impl Carried {
    fn new(clock: Rc<Cell<u64>>) -> Self {
        Self {
            state: 0.0,
            context: 0.0,
            calls: Vec::new(),
            clock,
            script: VecDeque::new(),
        }
    }

    fn scripted(script: &[f32]) -> Self {
        let mut model = Self::new(Rc::default());
        // Then 0 for every read after.
        model.script = script
            .iter()
            .copied()
            .chain(std::iter::repeat_n(0.0, 1_000))
            .collect();
        model
    }

    /// The calls alone, in order.
    fn calls(&self) -> Vec<Call> {
        self.calls.iter().map(|(call, _)| *call).collect()
    }
}

impl Probability for Carried {
    fn probability(&mut self, window: &[f32]) -> Result<f32> {
        let square: f64 = window
            .iter()
            .map(|sample| f64::from(*sample) * f64::from(*sample))
            .sum();
        self.state = 0.7 * self.state + (square / window.len() as f64).sqrt();
        let own = (self.state * 4.0 + f64::from(self.context.abs())).min(1.0) as f32;
        let probability = self.script.pop_front().unwrap_or(own);
        self.context = window[window.len() - 1];
        self.calls.push((Call::Read(probability), self.clock.get()));
        Ok(probability)
    }

    fn skip(&mut self, window: &[f32]) {
        self.context = window[window.len() - 1];
        self.calls.push((Call::Skip, self.clock.get()));
    }

    fn reset(&mut self) {
        self.state = 0.0;
        self.context = 0.0;
        self.calls.push((Call::Reset, self.clock.get()));
    }
}

const GATE: Cost = Cost {
    gate: true,
    burst: 1,
};

/// A sound of `n` windows: stretches of silence, room noise near -60 dBFS,
/// sound just under and just over -50 dBFS, talk (a loud tone), a one-window
/// knock, and talk fading out.
fn sound() -> Vec<i16> {
    let mut seed = 12_345u64;
    let mut noise = |amplitude: i64| {
        seed = (seed * 1_103_515_245 + 12_345) % (1 << 31);
        ((seed >> 16) as i64 % (2 * amplitude + 1) - amplitude) as i16
    };
    let mut out = Vec::new();
    let tone = |out: &mut Vec<i16>, windows: usize, amplitude: f64| {
        for _ in 0..windows * WINDOW {
            let n = out.len() as f64;
            out.push((amplitude * (n * 0.07).sin()) as i16);
        }
    };
    out.extend(std::iter::repeat_n(0i16, 30 * WINDOW));
    for _ in 0..40 * WINDOW {
        out.push(noise(57));
    }
    // A steady 103 is -50.05 dBFS, 104 -49.97.
    out.extend(std::iter::repeat_n(103i16, 10 * WINDOW));
    out.extend(std::iter::repeat_n(104i16, 10 * WINDOW));
    tone(&mut out, 25, 9_000.0);
    out.extend(std::iter::repeat_n(0i16, 40 * WINDOW));
    tone(&mut out, 1, 12_000.0);
    for _ in 0..30 * WINDOW {
        out.push(noise(40));
    }
    tone(&mut out, 30, 6_000.0);
    for (k, amplitude) in [3_000.0, 900.0, 300.0, 90.0, 30.0].iter().enumerate() {
        tone(&mut out, 3 + k, *amplitude);
    }
    for _ in 0..40 * WINDOW {
        out.push(noise(20));
    }
    out
}

/// The study's `run(x, held, gate=db >= -50, keep=True, hyst=20)`
/// (`gen_probs.py`), line for line, with `model` in place of ONNX Runtime:
/// a held window starts the model and the hold afresh and is 0; a window is
/// read when its `10 log10(mean square + 1e-12)` is at or over -50 or a read
/// window reached 0.05 within the 20 before it; one not read is 0, the
/// model's state kept and its context moved on.
fn study<P: Probability>(model: &mut P, x: &[f32], held: &[bool]) -> Vec<f32> {
    let mut since: u64 = 1_000_000_000;
    let mut out = vec![0.0f32; held.len()];
    for k in 0..held.len() {
        if held[k] {
            model.reset();
            since = 1_000_000_000;
            continue;
        }
        let w = &x[k * WINDOW..(k + 1) * WINDOW];
        let mean = w.iter().map(|s| f64::from(*s) * f64::from(*s)).sum::<f64>() / WINDOW as f64;
        let go = 10.0 * (mean + 1e-12).log10() >= -50.0 || since < 20;
        if go {
            out[k] = model.probability(w).unwrap();
            since = if out[k] >= 0.05 { 0 } else { since + 1 };
        } else {
            model.skip(w);
            since += 1;
        }
    }
    out
}

/// The sound through [`Feed`] with `cost` in window-sized blocks, the
/// windows `held` taken held: each window's probability (0 held or unread),
/// and the feed.
fn through_feed(cost: Cost, pcm: &[i16], held: &[bool]) -> (Vec<f32>, Feed<Carried>) {
    let mut feed = Feed::with_cost(Carried::new(Rc::default()), cost);
    let mut spans = Spans::default();
    for (k, held) in held.iter().enumerate() {
        let block = &pcm[k * WINDOW..(k + 1) * WINDOW];
        feed.take(
            block,
            k as u64,
            (k as u64 + 1) * WINDOW_US,
            false,
            false,
            *held,
            &mut spans,
        );
    }
    assert!(feed.flush(&mut spans));
    let mut read = feed
        .model
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Read(probability) => Some(probability),
            Call::Skip => Some(0.0),
            Call::Reset => None,
        });
    let out = held
        .iter()
        .map(|held| if *held { 0.0 } else { read.next().unwrap() })
        .collect();
    assert_eq!(read.next(), None, "a probability for no window");
    (out, feed)
}

fn as_f32(pcm: &[i16]) -> Vec<f32> {
    pcm.iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect()
}

/// The sound's windows, a stretch of them held (the lamp speaking) in the
/// middle of the second talk.
fn held_of(pcm: &[i16]) -> Vec<bool> {
    let n = pcm.len() / WINDOW;
    (0..n).map(|k| (200..206).contains(&k)).collect()
}

#[test]
fn the_switches_are_read_as_named() {
    assert_eq!(Cost::from_values(None, None), Cost::default());
    assert!(Cost::default().is_off());
    assert_eq!(Cost::default().describe(), "");
    assert!(Cost::from_values(Some("on"), None).gate);
    for value in ["ON", "1", "true", "on ", ""] {
        assert!(!Cost::from_values(Some(value), None).gate, "{value:?}");
    }
    assert_eq!(burst_windows(Some("on")), BURST_WINDOWS);
    assert_eq!(BURST_WINDOWS, 4);
    for count in 1..=BURST_MOST {
        assert_eq!(burst_windows(Some(&count.to_string())), count);
    }
    assert_eq!(BURST_MOST, 6);
    for value in ["0", "7", "8", "9", "+4", " 4", "4 ", "-4", "ON", "four", ""] {
        assert_eq!(burst_windows(Some(value)), 1, "{value:?}");
    }
    assert_eq!(burst_windows(None), 1);
    assert!(Cost::from_values(None, Some("1")).is_off());
    let both = Cost::from_values(Some("on"), Some("on"));
    assert_eq!(
        both,
        Cost {
            gate: true,
            burst: 4
        }
    );
    let said = both.describe();
    assert!(said.contains("-50 dBFS") && said.contains("0.05") && said.contains("640 ms"));
    assert!(
        said.contains("4 back to back, the first up to 96 ms later"),
        "{said}"
    );
}

#[test]
fn the_gates_bar_is_minus_50_dbfs_of_the_mean_square() {
    let steady = |value: i16| vec![f32::from(value) / 32_768.0; WINDOW];
    assert!(!loud(&steady(0)));
    assert!(!loud(&steady(103)), "-50.05 dBFS");
    assert!(loud(&steady(104)), "-49.97 dBFS");
    assert!(loud(&steady(-104)));
    // Half the window at 147 (-46.9 dBFS) is -49.96 over the window.
    let mut half = steady(0);
    half[..WINDOW / 2].fill(147.0 / 32_768.0);
    assert!(loud(&half));
    half[..WINDOW / 2].fill(146.0 / 32_768.0);
    assert!(!loud(&half));
}

/// The gate on is the study's loop exactly, window for window, its held
/// stretch included; in bursts too.
#[test]
fn the_gate_reads_as_the_study_ran_it() {
    let pcm = sound();
    let held = held_of(&pcm);
    let want = study(&mut Carried::new(Rc::default()), &as_f32(&pcm), &held);
    for burst in [1, 2, 4, 6] {
        let (got, feed) = through_feed(Cost { gate: true, burst }, &pcm, &held);
        assert_eq!(got, want, "bursts of {burst}");
        let unheld = held.iter().filter(|held| !**held).count() as u64;
        assert_eq!(feed.windows, unheld);
        // Silence, room noise and -50.05 dBFS left unread, some quiet
        // windows read in the hold after talk, and 104 read.
        let calls = feed.model.calls();
        let skips = calls.iter().filter(|call| **call == Call::Skip).count() as u64;
        assert_eq!(feed.skipped, skips);
        assert!(skips > 100, "{skips}");
        assert!(skips < unheld / 2, "{skips} of {unheld}");
    }
    // Which windows: the first 80 (silence, noise, 103) unread, the next
    // 10 (104) read, and the 20 quiet windows after the talk read in the
    // hold while it lasts.
    let (_, feed) = through_feed(GATE, &pcm, &held);
    let calls: Vec<Call> = feed.model.calls();
    assert!(calls[..80].iter().all(|call| *call == Call::Skip));
    assert!(
        calls[80..90]
            .iter()
            .all(|call| matches!(call, Call::Read(_)))
    );
    let after_talk = &calls[115..155];
    let read = after_talk
        .iter()
        .filter(|call| matches!(call, Call::Read(_)))
        .count();
    assert!(read >= GATE_HOLD_WINDOWS as usize, "{read}");
    assert!(after_talk.contains(&Call::Skip));
}

/// Off, every window is read as it comes, nothing is left unread, no
/// burst is counted and the minute line ends as before.
#[test]
fn off_every_window_is_read_as_before() {
    let pcm = sound();
    let held = held_of(&pcm);
    let (got, feed) = through_feed(Cost::default(), &pcm, &held);
    // The plain loop: every window not held read, the model started afresh
    // after each held one.
    let x = as_f32(&pcm);
    let mut model = Carried::new(Rc::default());
    let want: Vec<f32> = held
        .iter()
        .enumerate()
        .map(|(k, held)| {
            if *held {
                model.reset();
                0.0
            } else {
                model.probability(&x[k * WINDOW..(k + 1) * WINDOW]).unwrap()
            }
        })
        .collect();
    assert_eq!(got, want);
    assert!(!feed.model.calls().contains(&Call::Skip));
    assert_eq!((feed.skipped, feed.bursts), (0, 0));
    assert_eq!(cost_words(&feed), "");
    assert_eq!(
        Feed::new(Carried::new(Rc::default())).cost(),
        Cost::default()
    );
    // On, the line says the savers' counts.
    let (_, feed) = through_feed(
        Cost {
            gate: true,
            burst: 4,
        },
        &pcm,
        &held,
    );
    let words = cost_words(&feed);
    assert!(
        words.starts_with("; savers (gate on, bursts of 4): "),
        "{words}"
    );
    assert!(words.contains(&format!("{} windows left unread by the gate", feed.skipped)));
    assert!(words.contains(&format!("{} bursts", feed.bursts)));
    assert!(feed.bursts > 0);
}

#[test]
fn silence_is_left_unread_and_talk_is_read() {
    let silence = vec![0i16; 50 * WINDOW];
    let held = vec![false; 50];
    let (got, feed) = through_feed(GATE, &silence, &held);
    assert!(got.iter().all(|p| *p == 0.0));
    assert_eq!((feed.windows, feed.skipped), (50, 50));
    assert!(feed.model.calls().iter().all(|call| *call == Call::Skip));
    // The same silence with the gate off: all 50 read.
    let (_, feed) = through_feed(Cost::default(), &silence, &held);
    assert_eq!((feed.windows, feed.skipped), (50, 0));
    // Talk: every window read, gate on or off, the same probabilities.
    let talk: Vec<i16> = (0..30 * WINDOW)
        .map(|n| (8_000.0 * (n as f64 * 0.05).sin()) as i16)
        .collect();
    let held = vec![false; 30];
    let (on, feed) = through_feed(GATE, &talk, &held);
    assert_eq!(feed.skipped, 0);
    assert_eq!(on, through_feed(Cost::default(), &talk, &held).0);
    assert!(on.iter().all(|p| *p > 0.5), "{on:?}");
}

/// The hold: after a read window at 0.05 or over, the next 20 windows
/// (640 ms) are read however quiet; a read window under 0.05 starts none;
/// one at 0.05 or over in the hold starts it again.
#[test]
fn the_gate_holds_640_ms_after_a_window_at_0_05() {
    let quiet_after_one_loud = |loud_windows: usize, quiet: usize| {
        let mut pcm = vec![10_000i16; loud_windows * WINDOW];
        pcm.extend(std::iter::repeat_n(0i16, quiet * WINDOW));
        pcm
    };
    let run = |script: &[f32], pcm: &[i16]| {
        let mut feed = Feed::with_cost(Carried::scripted(script), GATE);
        let mut spans = Spans::default();
        for (k, block) in pcm.chunks(WINDOW).enumerate() {
            feed.block(
                block,
                k as u64,
                (k as u64 + 1) * WINDOW_US,
                false,
                &mut spans,
            );
        }
        feed.model.calls()
    };
    let reads_then_skips = |calls: &[Call]| {
        let reads = calls
            .iter()
            .take_while(|call| matches!(call, Call::Read(_)))
            .count();
        assert!(
            calls[reads..].iter().all(|call| *call == Call::Skip),
            "{calls:?}"
        );
        reads
    };
    let pcm = quiet_after_one_loud(1, 30);
    // At the bar: the loud window and the 20 after it read.
    assert_eq!(reads_then_skips(&run(&[GATE_HOLD_BAR], &pcm)), 21);
    assert_eq!(reads_then_skips(&run(&[0.9], &pcm)), 21);
    // Under it: none after.
    assert_eq!(reads_then_skips(&run(&[0.049], &pcm)), 1);
    // A quiet window read at 0.05 in the hold (the 5th after) holds 20 more.
    let mut script = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.05];
    script.extend([0.0; 40]);
    assert_eq!(reads_then_skips(&run(&script, &pcm)), 26);
    // The last loud window starts the hold, not the first.
    let pcm = quiet_after_one_loud(3, 30);
    assert_eq!(reads_then_skips(&run(&[0.9, 0.9, 0.01], &pcm)), 3 + 19);
}

/// A break (the lamp speaking, a lost block) ends the hold with the model's
/// state; a window left unread keeps the state and moves the context on.
#[test]
fn a_break_ends_the_hold_and_an_unread_window_keeps_the_state() {
    let mut feed = Feed::with_cost(Carried::scripted(&[0.9]), GATE);
    let mut spans = Spans::default();
    let loud = vec![10_000i16; WINDOW];
    let mut quiet = vec![0i16; WINDOW];
    quiet[WINDOW - 1] = 21;
    feed.take(&loud, 0, WINDOW_US, false, false, false, &mut spans);
    let state = feed.model.state;
    assert!(state > 0.0);
    // In the hold: read.
    feed.take(&quiet, 1, 2 * WINDOW_US, false, false, false, &mut spans);
    assert!(matches!(feed.model.calls().last(), Some(Call::Read(_))));
    // Held: the model and the hold start afresh.
    feed.take(&quiet, 2, 3 * WINDOW_US, false, false, true, &mut spans);
    assert_eq!(feed.model.calls().last(), Some(&Call::Reset));
    feed.take(&quiet, 3, 4 * WINDOW_US, false, false, false, &mut spans);
    assert_eq!(feed.model.calls().last(), Some(&Call::Skip));
    // Unread: the state as it was, the context the window's end.
    feed.model.state = 0.25;
    feed.take(&quiet, 4, 5 * WINDOW_US, false, false, false, &mut spans);
    assert_eq!(feed.model.calls().last(), Some(&Call::Skip));
    assert_eq!(feed.model.state, 0.25);
    assert_eq!(feed.model.context, 21.0 / 32_768.0);
    // A lost block ends the hold too.
    let mut feed = Feed::with_cost(Carried::scripted(&[0.9]), GATE);
    feed.block(&loud, 0, WINDOW_US, false, &mut spans);
    feed.block(&quiet, 2, 3 * WINDOW_US, false, &mut spans);
    assert_eq!(
        feed.model.calls(),
        vec![Call::Read(0.9), Call::Reset, Call::Skip]
    );
}

/// The microphone's 20 ms blocks of `pcm`, the voice's count from 0 and each
/// published at its end, with a lost block, the lamp speaking, and a mute:
/// the calls with the time of the block each came in, the spans, and the
/// feed.
fn through_blocks(cost: Cost, pcm: &[i16]) -> (Vec<(Call, u64)>, Spans, Feed<Carried>) {
    let clock = Rc::new(Cell::new(0));
    let mut feed = Feed::with_cost(Carried::new(clock.clone()), cost);
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    let mut late = 0;
    for (k, block) in pcm.chunks_exact(320).enumerate() {
        let k = k as u64;
        if k == 90 {
            continue; // lost
        }
        if k == 300 {
            // No sound for 0.2 s, then the count goes on a second later.
            let last = t0 + k * 20_000;
            clock.set(last + GAP_US);
            feed.quiet_since(last, last + GAP_US, &mut spans);
            late += 1_000_000;
        }
        let at_us = t0 + (k + 1) * 20_000 + late;
        clock.set(at_us);
        let held = (200..215).contains(&k);
        feed.take(block, k, at_us, false, false, held, &mut spans);
    }
    clock.set(u64::MAX);
    assert!(feed.flush(&mut spans));
    (feed.model.calls.clone(), spans, feed)
}

/// Bursts read the same windows to the same probabilities and make the
/// same spans as one window at a time, the gate on or off; a break reads
/// what waited before the model starts afresh.
#[test]
fn bursts_give_the_same_probabilities_and_spans() {
    let pcm = sound();
    for gate in [false, true] {
        let (one, one_spans, one_feed) = through_blocks(Cost { gate, burst: 1 }, &pcm);
        assert_eq!(one_feed.bursts, 0);
        for burst in [2, 3, 4, 5, 6] {
            let (calls, spans, feed) = through_blocks(Cost { gate, burst }, &pcm);
            let plain = |calls: &[(Call, u64)]| calls.iter().map(|(c, _)| *c).collect::<Vec<_>>();
            assert_eq!(plain(&calls), plain(&one), "gate {gate}, bursts of {burst}");
            assert_eq!(spans.closed, one_spans.closed);
            assert_eq!(spans.opened, one_spans.opened);
            assert!(spans.opened >= 2, "{}", spans.opened);
            assert_eq!(
                (feed.windows, feed.skipped, feed.breaks),
                (one_feed.windows, one_feed.skipped, one_feed.breaks)
            );
            assert!(feed.bursts > 0);
            // Never earlier than one window at a time.
            for ((_, at), (_, one_at)) in calls.iter().zip(&one) {
                assert!(at >= one_at);
            }
        }
    }
}

/// How much later a window is read in bursts of 4 on the microphone's
/// 20 ms blocks: its probability, and so a span's opening, comes 0 to 96 ms
/// of sound later, at most 100 ms (5 blocks) after it would one at a time,
/// 48 ms on average; a span's times do not change.
#[test]
fn in_bursts_of_4_a_window_is_read_at_most_100_ms_later() {
    let clock = Rc::new(Cell::new(0));
    let read_at = |burst: usize| {
        let mut feed = Feed::with_cost(Carried::new(clock.clone()), Cost { gate: false, burst });
        let mut spans = Spans::default();
        for k in 0..1_000u64 {
            let at_us = (k + 1) * 20_000;
            clock.set(at_us);
            feed.block(&[1_000; 320], k, at_us, false, &mut spans);
        }
        feed.model
            .calls
            .iter()
            .map(|(_, at)| *at)
            .collect::<Vec<_>>()
    };
    let (one, four) = (read_at(1), read_at(4));
    assert_eq!(one.len(), 625);
    assert_eq!(four.len(), 624, "the last burst still waits for its fourth");
    let later: Vec<u64> = four.iter().zip(&one).map(|(b, a)| b - a).collect();
    assert_eq!(later.iter().max(), Some(&100_000));
    assert_eq!(later.iter().min(), Some(&0));
    let mean = later.iter().sum::<u64>() as f64 / later.len() as f64;
    assert!((mean - 48_000.0).abs() < 500.0, "{mean}");
    // The four of a burst are read in the same block.
    for burst in four.chunks(4) {
        assert!(burst.iter().all(|at| *at == burst[0]));
    }
    // One at a time, a window is read in the block its last sample came in.
    for (k, at) in one.iter().enumerate() {
        let last_sample = (k as u64 + 1) * WINDOW as u64 - 1;
        assert_eq!(*at, (last_sample / 320 + 1) * 20_000);
    }
}

/// A model whose every window's probability is kept: 0 for one left unread.
struct Recorded<P> {
    inner: P,
    out: Vec<f32>,
}

impl<P: Probability> Probability for Recorded<P> {
    fn probability(&mut self, window: &[f32]) -> Result<f32> {
        let probability = self.inner.probability(window)?;
        self.out.push(probability);
        Ok(probability)
    }

    fn skip(&mut self, window: &[f32]) {
        self.inner.skip(window);
        self.out.push(0.0);
    }

    fn reset(&mut self) {
        self.inner.reset();
    }
}

/// With the pinned model in `lampOS/.cache/speech/` (models/speech/SOURCE.md):
/// on the made-up signal at a quarter of its level (its room noise near
/// -61 dBFS, its voiced stretches well over the gate's bar), the gate on
/// gives the study's loop's probabilities with the same model, bit for bit,
/// in bursts of 4 too.
#[test]
#[ignore = "needs silero_vad_16k_op15.onnx in lampOS/.cache/speech"]
fn with_the_model_the_gate_and_bursts_read_as_the_study() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/speech/silero_vad_16k_op15.onnx");
    let pcm: Vec<i16> = super::tests::made_up()
        .iter()
        .map(|sample| sample / 4)
        .collect();
    let n = pcm.len() / WINDOW;
    let held: Vec<bool> = (0..n).map(|k| (40..43).contains(&k)).collect();
    let want = study(&mut Vad::load(&path).unwrap(), &as_f32(&pcm), &held);
    let want: Vec<f32> = want
        .iter()
        .zip(&held)
        .filter(|(_, held)| !**held)
        .map(|(p, _)| *p)
        .collect();
    let unread = want.iter().filter(|p| **p == 0.0).count();
    assert!(
        unread > 5 && unread < want.len() - 5,
        "{unread} of {}",
        want.len()
    );
    for burst in [1, 4] {
        let model = Recorded {
            inner: Vad::load(&path).unwrap(),
            out: Vec::new(),
        };
        let mut feed = Feed::with_cost(model, Cost { gate: true, burst });
        let mut spans = Spans::default();
        for (k, held) in held.iter().enumerate() {
            let block = &pcm[k * WINDOW..(k + 1) * WINDOW];
            feed.take(
                block,
                k as u64,
                (k as u64 + 1) * WINDOW_US,
                false,
                false,
                *held,
                &mut spans,
            );
        }
        assert!(feed.flush(&mut spans));
        assert_eq!(feed.model.out, want, "bursts of {burst}");
        assert_eq!(feed.skipped as usize, unread);
    }
}

/// Blocks of steady talk from block 0, published at `at(k)`: the spans with
/// bursts of `burst`, and whether a look at each block's own time (no frame
/// lag) read the line, from `looks_from` on.
fn steady_talk(
    burst: usize,
    blocks: u64,
    at: impl Fn(u64) -> u64,
    talk: std::ops::Range<u64>,
    looks_from: u64,
) -> (Spans, Vec<bool>) {
    let mut feed = Feed::with_cost(Carried::new(Rc::default()), Cost { gate: false, burst });
    let mut spans = Spans::default();
    let mut looks = Vec::new();
    for k in 0..blocks {
        let level = if talk.contains(&k) { 10_000 } else { 0 };
        feed.block(&[level; 320], k, at(k), false, &mut spans);
        if (looks_from..talk.end).contains(&k) {
            looks.push(spans.speech_at(at(k)));
        }
    }
    assert!(feed.flush(&mut spans));
    (spans, looks)
}

/// The timing's base moves (the smallest publish delay of the last 5 s
/// drops 8 ms at block 129): each window is timed as one at a time times
/// it, whatever the burst, so every span is the same to the microsecond
/// (before, in fours the windows kept the old base until the buffer next
/// emptied, 32 blocks on, and a span began 8 ms later).
#[test]
fn a_moving_base_times_the_windows_as_one_at_a_time() {
    let t0 = 1_000_000_000;
    let at = |k: u64| t0 + (k + 1) * 20_000 + if k < 129 { 20_000 } else { 12_000 };
    let (one, _) = steady_talk(1, 400, at, 140..300, 0);
    assert_eq!(one.opened, 1);
    let from = one.closed[0].0;
    // On the new base: the talk's first window starts at block 140's first
    // sample or later, 12 ms after its nominal time, less the pre-roll.
    assert_eq!((from + PRE_US - t0 - 12_000) % 1_000, 0);
    assert!(from + PRE_US >= t0 + 140 * 20_000 + 12_000, "{from}");
    for burst in 2..=BURST_MOST {
        let (spans, _) = steady_talk(burst, 400, at, 140..300, 0);
        assert_eq!(spans.closed, one.closed, "bursts of {burst}");
    }
}

/// In steady talk a look at the newest block's own time (no frame lag)
/// reads the line with bursts of up to [`BURST_MOST`]: the newest window
/// read is at most 188 ms behind, inside `GAP_US`. With 7 it could fall
/// 220 ms behind and looks mid-talk would read none, so 7 is refused.
#[test]
fn in_steady_talk_bursts_up_to_the_most_drop_no_look() {
    let at = |k: u64| 1_000_000_000 + (k + 1) * 20_000;
    // From 1 s into the talk, well after any burst's span has opened.
    for burst in 1..=BURST_MOST {
        let (spans, looks) = steady_talk(burst, 1_000, at, 0..950, 50);
        assert!(spans.is_open());
        let dropped = looks.iter().filter(|read| !**read).count();
        assert_eq!(
            dropped,
            0,
            "bursts of {burst}: {dropped} of {}",
            looks.len()
        );
    }
    for burst in [7, 8] {
        let (_, looks) = steady_talk(burst, 1_000, at, 0..950, 50);
        assert!(looks.iter().any(|read| !*read), "bursts of {burst}");
    }
}

/// A model that, at each window, notes whether the spans' lock was free.
struct Probe {
    shared: Shared,
    free: Vec<bool>,
}

impl Probability for Probe {
    fn probability(&mut self, _window: &[f32]) -> Result<f32> {
        self.free.push(self.shared.0.try_lock().is_ok());
        Ok(1.0)
    }

    fn skip(&mut self, _window: &[f32]) {}

    fn reset(&mut self) {}
}

/// On the detector's thread, with either saver on, the spans' lock is taken
/// for each change alone: the model runs with it free, a burst's windows
/// too, so a look never waits for one. With both off the lock is held
/// across the model's call, as before the savers: that route is unchanged.
#[test]
fn the_model_runs_with_the_spans_lock_free_only_with_a_saver_on() {
    for (cost, free) in [
        (Cost::default(), false),
        (
            Cost {
                gate: true,
                burst: 1,
            },
            true,
        ),
        (
            Cost {
                gate: false,
                burst: 4,
            },
            true,
        ),
    ] {
        let shared = Shared::default();
        let probe = Probe {
            shared: shared.clone(),
            free: Vec::new(),
        };
        let mut feed = Feed::with_cost(probe, cost);
        let mut mfcc = None;
        let now_us = 50_000_000;
        let pcm = [10_000i16; 320];
        for k in 0..100u64 {
            let block = Block {
                restarted: false,
                gap: false,
                stamp_us: now_us - 2_000_000 + (k + 1) * 20_000,
                sound: Some((k, &pcm)),
            };
            assert_eq!(
                take(&mut feed, &mut mfcc, &shared, &block, now_us, || false),
                Took::Read,
                "{cost:?}"
            );
        }
        // 62 whole windows came; in bursts of 4 the last two still wait.
        let read = if cost.burst == 4 { 60 } else { 62 };
        assert_eq!(feed.model.free.len(), read, "{cost:?}");
        assert!(
            feed.model.free.iter().all(|got| *got == free),
            "{cost:?}: the lock free at the model's call {free}"
        );
        // And the spans were made all the same.
        assert!(shared.with(|spans| spans.opened).unwrap() >= 1, "{cost:?}");
    }
}
