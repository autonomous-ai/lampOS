use super::*;
use crate::mesh::Heard;
use crate::speaking::Mouths;
use pai_msgs::SpeakingState;

/// A model for tests: a window more than half of whose samples are loud is
/// sure speech, any other sure silence.
struct Loud {
    resets: u32,
}

impl Probability for Loud {
    fn probability(&mut self, window: &[f32]) -> Result<f32> {
        let loud = window.iter().filter(|sample| sample.abs() > 0.5).count();
        Ok(if 2 * loud > window.len() { 1.0 } else { 0.0 })
    }

    fn skip(&mut self, _window: &[f32]) {}

    fn reset(&mut self) {
        self.resets += 1;
    }
}

fn feed() -> Feed<Loud> {
    Feed::new(Loud { resets: 0 })
}

/// A 20 ms block, loud (speech to [`Loud`]) or silent.
fn block(loud: bool) -> Vec<i16> {
    vec![if loud { 30_000 } else { 0 }; 320]
}

/// Blocks 20 ms apart from sequence `first`, published exactly at their
/// ends from `t0_us`, loud where `loud` says.
fn give(feed: &mut Feed<Loud>, spans: &mut Spans, t0_us: u64, first: u64, loud: &[bool]) {
    for (k, &loud) in loud.iter().enumerate() {
        let sequence = first + k as u64;
        let at_us = t0_us + (sequence + 1) * 20_000;
        feed.block(&block(loud), sequence, at_us, false, spans);
    }
}

/// Probabilities, one a window from 0: the spans as (from, end) in ms.
fn spans_of(probabilities: &[f32]) -> (Vec<(u64, u64)>, Spans) {
    let mut smoother = Smoother::default();
    let mut spans = Spans::default();
    for (k, &probability) in probabilities.iter().enumerate() {
        smoother.push(probability, k as u64 * WINDOW_US, &mut spans);
    }
    let mut out: Vec<(u64, u64)> = spans
        .closed
        .iter()
        .map(|(from, end)| (from / 1_000, end / 1_000))
        .collect();
    if let Some(from) = spans.open_from_us {
        out.push((from / 1_000, u64::MAX));
    }
    (out, spans)
}

#[test]
fn the_switch_is_on_only_as_on() {
    assert!(on(Some("on")));
    for value in [
        None,
        Some(""),
        Some("ON"),
        Some("1"),
        Some("true"),
        Some("on "),
    ] {
        assert!(!on(value), "{value:?}");
    }
}

#[test]
fn the_model_path_is_the_product_one_unless_set() {
    assert_eq!(model_path_from(None), PathBuf::from(MODEL_FILE));
    assert_eq!(model_path_from(Some("".into())), PathBuf::from(MODEL_FILE));
    assert_eq!(
        model_path_from(Some("/tmp/model.onnx".into())),
        PathBuf::from("/tmp/model.onnx")
    );
}

/// The switch off: `feed_heard` touches nothing, so the gate, the mesh's
/// own gate and anything else reading `Heard` see `voice/heard`'s line
/// exactly as before, at every look.
#[test]
fn off_the_line_stays_voice_heard_exactly_as_before() {
    let mut heard = Heard::default();
    let mut twin = Heard::default();
    for (finished, request, at) in [
        (false, 7, 1_000_000),
        (true, 7, 4_000_000),
        (false, 8, 9_000_000),
    ] {
        heard.words(finished, Some(request), at);
        twin.words(finished, Some(request), at);
    }
    for now_us in (0..15_000_000u64).step_by(50_000) {
        feed_heard(None, &mut heard, now_us.saturating_sub(300_000), now_us);
        assert_eq!(format!("{heard:?}"), format!("{twin:?}"));
        assert_eq!(heard.speech(now_us), twin.speech(now_us), "{now_us}");
        assert_eq!(heard.hears(now_us), twin.hears(now_us), "{now_us}");
    }
}

/// On, the eyes' own spans at the look's frame are the line, whatever
/// `voice/heard` said, and the look tells the detector it was made.
#[test]
fn on_the_line_is_the_eyes_own_spans_at_the_frame() {
    let shared = Shared::default();
    assert!(!shared.looking(1_000_000));
    shared.with(|spans| {
        spans.open(1_000_000, 1_100_000);
        spans.close(1_000_000, 2_000_000, 2_000_000);
        spans.open(5_000_000, 8_000_000);
        spans.paused();
    });
    let mut heard = Heard::default();
    heard.words(false, Some(1), 3_000_000);
    let own = Some(&shared);
    let mut line = |look_us: u64, now_us: u64| {
        feed_heard(own, &mut heard, look_us, now_us);
        heard.speech(now_us)
    };
    assert!(!line(900_000, 3_100_000));
    assert!(line(1_500_000, 3_100_000));
    // voice/heard has a line here; the eyes heard none.
    assert!(!line(3_100_000, 3_100_000));
    assert!(!line(4_999_999, 9_000_000));
    // The open span covers its start as far as it has come; in its pause,
    // nothing past that.
    assert!(line(5_000_000, 5_100_000));
    assert!(line(7_000_000, 7_100_000));
    assert!(!line(8_000_000, 8_100_000));
    // The talk going on, later looks are in it too.
    shared.with(|spans| spans.voiced(8_050_000));
    assert!(line(8_200_000, 8_300_000));
    assert!(shared.looking(8_300_000));
    assert!(!shared.looking(8_300_000 + LOOKS_GONE_US));
    // The ASD gate stays open after a heard look, as after a finished line.
    assert!(heard.hears(8_300_000 + crate::mesh::AFTER_LINE_US));
}

/// The voice's own speech parts join the line: a part from its first
/// `speaking` mark to the first mark that is not, held VOICE_HOLD_US past;
/// one going on covers every later time until its marks stop.
#[test]
fn the_voices_own_parts_join_the_line() {
    let mut spans = Spans::default();
    spans.voice_mark(false, 500_000);
    spans.voice_mark(true, 1_000_000);
    spans.voice_mark(true, 1_080_000);
    spans.voice_mark(false, 2_000_000);
    assert!(!spans.speech_at(999_999));
    assert!(spans.speech_at(1_500_000));
    assert!(spans.speech_at(2_000_000 + VOICE_HOLD_US));
    assert!(!spans.speech_at(2_000_001 + VOICE_HOLD_US));
    // A part going on.
    for at in (5_000_000..=7_000_000u64).step_by(100_000) {
        spans.voice_mark(true, at);
    }
    assert!(spans.speech_at(7_000_000));
    // Its marks stop: it ends where they did.
    spans.voice_gone(7_000_000);
    assert!(spans.speech_at(7_000_000 + VOICE_HOLD_US));
    assert!(!spans.speech_at(7_000_001 + VOICE_HOLD_US));
    // And the eyes' own spans beside them.
    spans.open(9_000_000, 9_500_000);
    spans.paused();
    assert!(spans.speech_at(9_200_000));
    assert!(!spans.voice_at(9_200_000));
}

/// A look the voice heard and the eyes did not is in the line too.
#[test]
fn a_look_the_voice_heard_is_in_the_line() {
    let shared = Shared::default();
    shared.with(|spans| {
        spans.voice_mark(true, 1_000_000);
        spans.voice_mark(false, 1_400_000);
    });
    let mut heard = Heard::default();
    feed_heard(Some(&shared), &mut heard, 1_200_000, 1_300_000);
    assert!(heard.speech(1_300_000));
    feed_heard(Some(&shared), &mut heard, 3_000_000, 3_100_000);
    assert!(!heard.speech(3_100_000));
}

#[test]
fn fewer_windows_in_a_row_than_the_onset_open_nothing() {
    let short = ONSET_WINDOWS as usize - 1;
    let mut probabilities = Vec::new();
    for _ in 0..5 {
        probabilities.extend(vec![0.99; short]);
        probabilities.extend([0.0, 0.0]);
    }
    let (spans, _) = spans_of(&probabilities);
    assert!(spans.is_empty(), "{spans:?}");
}

#[test]
fn the_onset_opens_a_span_from_its_first_window_less_pre() {
    let mut probabilities = vec![0.0; 10];
    probabilities.extend(vec![0.99; ONSET_WINDOWS as usize]);
    let (spans, state) = spans_of(&probabilities);
    // The first speech window starts at 320 ms.
    let from_us = 10 * WINDOW_US - PRE_US;
    assert_eq!(spans, vec![(from_us / 1_000, u64::MAX)]);
    assert!(state.is_open());
    assert!(state.speech_at(from_us));
    assert!(!state.speech_at(from_us - 1));
}

#[test]
fn a_window_between_the_bars_keeps_a_span_but_opens_none() {
    let between = (ON_BAR + OFF_BAR) / 2.0;
    let (spans, _) = spans_of(&[between; 20]);
    assert!(spans.is_empty());
    let mut probabilities = vec![0.99; ONSET_WINDOWS as usize];
    probabilities.extend([between; 20]);
    let (spans, state) = spans_of(&probabilities);
    assert_eq!(spans.len(), 1);
    assert!(state.is_open());
}

#[test]
fn a_pause_shorter_than_the_hangover_is_inside_the_span() {
    let pause = (HANGOVER_US / WINDOW_US) as usize - 1;
    let mut probabilities = vec![0.99; 5];
    probabilities.extend(vec![0.0; pause]);
    probabilities.extend(vec![0.99; 5]);
    probabilities.extend(vec![0.0; 30]);
    let (spans, _) = spans_of(&probabilities);
    assert_eq!(spans.len(), 1, "{spans:?}");
    // It ends TAIL_BACK_US before the last speech window's end (window 5 + pause + 5).
    let last_end_ms = ((5 + pause + 5) as u64 * WINDOW_US) / 1_000;
    assert_eq!(spans[0], (0, last_end_ms - TAIL_BACK_US / 1_000));
}

#[test]
fn a_pause_as_long_as_the_hangover_ends_the_span() {
    let pause = (HANGOVER_US / WINDOW_US) as usize + 4;
    let mut probabilities = vec![0.0; 8];
    probabilities.extend(vec![0.99; 5]);
    probabilities.extend(vec![0.0; pause]);
    probabilities.extend(vec![0.99; 5]);
    let (spans, _) = spans_of(&probabilities);
    assert_eq!(spans.len(), 2, "{spans:?}");
    let first_end_ms = (13 * WINDOW_US - TAIL_BACK_US) / 1_000;
    assert_eq!(spans[0], ((8 * WINDOW_US - PRE_US) / 1_000, first_end_ms));
    // The second starts at its first window less PRE_US, never before the
    // first one's end.
    let second_from_ms = ((13 + pause) as u64 * WINDOW_US - PRE_US) / 1_000;
    assert_eq!(spans[1].0, second_from_ms.max(first_end_ms));
}

/// A look in a pause asked before the talk comes back reads no speech; the
/// same look asked after it does, as the span then covers the pause.
#[test]
fn a_look_in_a_pause_reads_speech_once_the_talk_comes_back() {
    let mut smoother = Smoother::default();
    let mut spans = Spans::default();
    let mut k = 0u64;
    let mut push = |probability: f32, spans: &mut Spans| {
        smoother.push(probability, k * WINDOW_US, spans);
        k += 1;
    };
    for _ in 0..10 {
        push(0.99, &mut spans);
    }
    // A 0.32 s pause: the look at 0.5 s into it is past the tail.
    let pause_look_us = 10 * WINDOW_US + 200_000;
    for _ in 0..10 {
        push(0.0, &mut spans);
    }
    assert!(spans.is_open());
    assert!(!spans.speech_at(pause_look_us));
    for _ in 0..5 {
        push(0.99, &mut spans);
    }
    assert!(spans.speech_at(pause_look_us));
}

/// #10076's HOLD P3: while its newest window is speech an open span covers
/// a later look only up to GAP_US past that window's end, the gap after
/// which the detector's thread ends it itself; so a thread that died
/// outside the lock leaves no line open for every later look.
#[test]
fn an_open_span_goes_on_past_its_newest_window_only_for_the_gap() {
    let mut spans = Spans::default();
    spans.open(1_000_000, 1_500_000);
    for at_us in [1_200_000, 1_500_000, 1_500_000 + GAP_US] {
        assert!(spans.speech_at(at_us), "{at_us}");
        assert_eq!(spans.span_at(at_us), Some(1_000_000), "{at_us}");
    }
    assert!(!spans.speech_at(1_500_001 + GAP_US));
    assert_eq!(spans.span_at(1_500_001 + GAP_US), None);
    assert!(spans.is_open(), "the thread ends it, not the ask");
    // The next speech window moves the bound on.
    spans.voiced(1_532_000);
    assert!(spans.speech_at(1_532_000 + GAP_US));
    assert!(!spans.speech_at(1_532_001 + GAP_US));
    // In a pause, only to its end so far.
    spans.paused();
    assert!(spans.speech_at(1_531_999));
    assert!(!spans.speech_at(1_532_000));
}

#[test]
fn spans_older_than_kept_are_let_go() {
    let mut spans = Spans::default();
    spans.close(0, 1_000_000, 2_000_000);
    spans.close(3_000_000, 4_000_000, 4_000_000);
    assert!(spans.speech_at(500_000));
    // At 12.5 s the first (ended at 1 s) is past KEPT_US; the second isn't.
    spans.close(11_000_000, 12_000_000, 1_000_000 + KEPT_US + 1_500_000);
    assert!(!spans.speech_at(500_000), "{:?}", spans.closed);
    assert!(spans.speech_at(3_500_000));
}

/// Blocks in, spans out: a second of talk after half a second of silence
/// opens 96 ms in, put back to its first window less PRE_US, and ends
/// TAIL_BACK_US before the last loud window's end, once HANGOVER_US has passed.
#[test]
fn the_feed_times_windows_by_the_blocks_and_makes_spans() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    let mut loud = vec![false; 25];
    loud.extend([true; 50]);
    loud.extend([false; 50]);
    give(&mut feed, &mut spans, t0, 0, &loud);
    assert_eq!(spans.opened, 1);
    assert!(!spans.is_open());
    // The talk is from 500 ms to 1500 ms after t0. The windows are 32 ms
    // from t0: the first one wholly loud starts at 512 ms.
    let (from, end) = spans.closed[0];
    assert_eq!(from, t0 + 512_000 - PRE_US);
    // The last window with any of the talk: [1472, 1504) ms, half loud.
    assert_eq!(end, t0 + 1_504_000 - TAIL_BACK_US);
    assert!(spans.speech_at(t0 + 1_000_000));
    assert!(!spans.speech_at(t0 + 512_000 - PRE_US - 1));
    assert!(!spans.speech_at(t0 + 1_504_000 - TAIL_BACK_US));
    // 78 whole windows came; read in bursts of 4, the last 2 still wait.
    assert_eq!(feed.windows, 76);
    assert!(feed.flush(&mut spans));
    assert_eq!(feed.windows, 125 * 20 / 32);
    assert_eq!(spans.closed.len(), 1);
}

#[test]
fn the_feed_takes_out_the_publishing_jitter() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    // Each block published 3 to 17 ms late, never early: the windows are
    // timed from the smallest delay.
    for k in 0..100u64 {
        let late = [3_000, 17_000, 9_000, 3_000, 12_000][(k % 5) as usize];
        feed.block(
            &block(k >= 50),
            k,
            t0 + (k + 1) * 20_000 + late,
            false,
            &mut spans,
        );
    }
    assert!(spans.is_open());
    let from = spans.open_from_us.unwrap();
    // The talk starts at 1000 ms; the window [992, 1024) is mostly talk.
    assert_eq!(from, t0 + 3_000 + 992_000 - PRE_US);
}

#[test]
fn a_lost_block_ends_the_open_span_and_starts_the_model_afresh() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[true; 30]);
    assert!(spans.is_open());
    // Block 30 never came.
    feed.block(&block(false), 31, t0 + 32 * 20_000, false, &mut spans);
    assert!(!spans.is_open());
    assert_eq!(feed.model.resets, 1);
    // It ended where the sound was last heard, its hangover cut.
    let (_, end) = spans.closed[0];
    assert!(end <= t0 + 30 * 20_000, "{end}");
    // The bus's own count of a gap does the same.
    give(&mut feed, &mut spans, t0, 32, &[true; 30]);
    assert!(spans.is_open());
    feed.block(&block(true), 62, t0 + 63 * 20_000, true, &mut spans);
    assert!(!spans.is_open());
}

#[test]
fn no_sound_for_the_gap_ends_the_span() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[true; 30]);
    assert!(spans.is_open());
    let last = t0 + 30 * 20_000;
    feed.quiet_since(last, last + GAP_US - 1, &mut spans);
    assert!(spans.is_open());
    feed.quiet_since(last, last + GAP_US, &mut spans);
    assert!(!spans.is_open());
    // Muted, nothing opens.
    feed.quiet_since(last, last + 10 * GAP_US, &mut spans);
    assert_eq!(spans.opened, 1);
}

/// After a mute the voice's count may go on from where it stopped, though a
/// minute has passed: the blocks are timed from when they come again.
#[test]
fn after_a_mute_the_blocks_are_timed_afresh() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[true; 30]);
    let last = t0 + 30 * 20_000;
    feed.quiet_since(last, last + GAP_US, &mut spans);
    assert!(!spans.is_open());
    // Blocks 30 on, published a minute later.
    let t1 = t0 + 60_000_000;
    for k in 0..10u64 {
        feed.block(
            &block(true),
            30 + k,
            t1 + (k + 1) * 20_000,
            false,
            &mut spans,
        );
    }
    assert!(spans.is_open());
    assert_eq!(spans.open_from_us().unwrap(), t1); // Never before reading began again.
}

/// One block, a mute, and the voice's count running on a minute later:
/// the timing starts afresh, though no window was read before the mute.
#[test]
fn a_mute_after_a_single_block_starts_the_timing_over() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    feed.block(&block(true), 0, t0 + 20_000, false, &mut spans);
    feed.quiet_since(t0 + 20_000, t0 + 20_000 + GAP_US, &mut spans);
    let t1 = t0 + 60_000_000;
    for k in 0..10u64 {
        feed.block(
            &block(true),
            1 + k,
            t1 + (k + 1) * 20_000,
            false,
            &mut spans,
        );
    }
    assert!(spans.is_open());
    assert_eq!(spans.open_from_us().unwrap(), t1); // Never before reading began again.
}

/// The voice drops 160 ms of sound without counting it: once every block of
/// the last 0.5 s is that late, the timing starts afresh from the new delay.
#[test]
fn a_hole_the_count_does_not_show_starts_the_timing_over() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[false; 50]);
    // Blocks 50 on are published 160 ms later than their count says.
    let hole = 160_000;
    for k in 50..120u64 {
        feed.block(
            &block(k >= 100),
            k,
            t0 + (k + 1) * 20_000 + hole,
            false,
            &mut spans,
        );
    }
    assert_eq!(feed.holes, 1);
    assert!(spans.is_open());
    // The talk starts at block 100, 2 s after t0 by the count, 160 ms later
    // in fact: within the window the timing's new start puts it in.
    let from = spans.open_from_us().unwrap();
    let truth = t0 + 2_000_000 + hole - PRE_US;
    assert!(from.abs_diff(truth) < WINDOW_US, "{from} against {truth}");
}

#[test]
fn the_lamps_own_voice_holds_the_sound_unread_and_a_while_after() {
    let mut voice = OwnVoice {
        bus: None,
        read_at_us: 0,
        speaking_until_us: 0,
    };
    assert!(!voice.held(1_000_000));
    voice.heard(true, 1_000_000);
    assert!(voice.held(1_000_000));
    assert!(voice.held(1_000_000 + OWN_VOICE_TAIL_US - 1));
    assert!(!voice.held(1_000_000 + OWN_VOICE_TAIL_US));
}

/// No look for 5 s (the camera closed) or the lamp speaking and 0.3 s after:
/// the sound is held unread; otherwise read.
#[test]
fn no_look_or_the_lamps_own_voice_holds_the_sound() {
    let shared = Shared::default();
    let mut voice = OwnVoice {
        bus: None,
        read_at_us: 0,
        speaking_until_us: 0,
    };
    let t = 10_000_000;
    // No look made yet.
    assert!(held_now(&shared, &mut voice, t));
    shared.looked(t);
    assert!(!held_now(&shared, &mut voice, t + 1));
    // The lamp speaks.
    voice.heard(true, t + 1_000);
    assert!(held_now(&shared, &mut voice, t + 2_000));
    assert!(held_now(
        &shared,
        &mut voice,
        t + 1_000 + OWN_VOICE_TAIL_US - 1
    ));
    assert!(!held_now(
        &shared,
        &mut voice,
        t + 1_000 + OWN_VOICE_TAIL_US
    ));
    // The looks stop.
    assert!(!held_now(&shared, &mut voice, t + LOOKS_GONE_US - 1));
    assert!(held_now(&shared, &mut voice, t + LOOKS_GONE_US));
}

/// A held block ends the open span at once and reads nothing; read again
/// after, the talk opens a new span, timed afresh.
#[test]
fn a_held_block_ends_the_span_and_reads_nothing() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    for k in 0..30u64 {
        assert!(feed.take(
            &block(true),
            k,
            t0 + (k + 1) * 20_000,
            false,
            false,
            false,
            &mut spans
        ));
    }
    assert!(spans.is_open());
    // The whole windows still waiting for their burst are read as the hold
    // begins, as a break reads them, and nothing after.
    let windows = feed.windows + feed.ready.len() as u64;
    assert_eq!(windows, 9_600 / WINDOW as u64);
    // The lamp speaks for 2 s: its echo is never read.
    for k in 30..130u64 {
        assert!(!feed.take(
            &block(true),
            k,
            t0 + (k + 1) * 20_000,
            false,
            false,
            true,
            &mut spans
        ));
        assert!(!spans.is_open());
    }
    assert_eq!(feed.windows, windows);
    assert_eq!(spans.opened, 1);
    // Someone talks after it: a new span, from its own time.
    let t1 = t0 + 131 * 20_000;
    for k in 0..10u64 {
        feed.take(
            &block(true),
            130 + k,
            t1 + (k + 1) * 20_000,
            false,
            false,
            false,
            &mut spans,
        );
    }
    assert!(spans.is_open());
    assert_eq!(spans.opened, 2);
    assert_eq!(spans.open_from_us().unwrap(), t1); // Never before reading began again.
}

/// Review P2: the lamp's own voice held the sound unread until T and the
/// person replies at once: the span starts at T, not 96 ms into the lamp's
/// own tail, so a look framed just before T reads no line.
#[test]
fn after_a_hold_no_span_starts_before_reading_began_again() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    for k in 0..50u64 {
        feed.take(
            &block(true),
            k,
            t0 + (k + 1) * 20_000,
            false,
            false,
            true,
            &mut spans,
        );
    }
    let t = t0 + 50 * 20_000;
    for k in 50..60u64 {
        feed.take(
            &block(true),
            k,
            t0 + (k + 1) * 20_000,
            false,
            false,
            false,
            &mut spans,
        );
    }
    assert!(spans.is_open());
    assert_eq!(spans.open_from_us().unwrap(), t);
    assert!(!spans.speech_at(t - 50_000));
    assert!(spans.speech_at(t + 10_000));
}

/// The tuned settings by what they do, in numbers, so moving any of them
/// fails here: 2 windows at 0.98 open (0.97 never), 96 ms early; a pause
/// under 0.05 for 608 ms is inside, 640 ms ends it; 0.05 itself keeps it; the
/// end is the last such window's own end.
#[test]
fn the_tuned_settings_do_what_was_tuned() {
    let (spans, _) = spans_of(&[0.0, 0.97, 0.97, 0.97, 0.97, 0.0]);
    assert!(spans.is_empty());
    // One sure window alone opens nothing: two in a row are needed.
    let (spans, _) = spans_of(&[0.0, 0.99, 0.0, 0.0, 0.99, 0.0, 0.99, 0.0]);
    assert!(spans.is_empty(), "{spans:?}");
    let (spans, _) = spans_of(&[0.0, 0.0, 0.0, 0.0, 0.98, 0.98]);
    assert_eq!(spans, vec![(128 - 96, u64::MAX)]);
    let mut bridged = vec![0.99, 0.99];
    bridged.extend([0.04; 19]);
    bridged.extend([0.99, 0.99]);
    bridged.extend([0.0; 30]);
    let (spans, _) = spans_of(&bridged);
    assert_eq!(spans.len(), 1, "{spans:?}");
    let mut ended = vec![0.99, 0.99];
    ended.extend([0.04; 20]);
    ended.extend([0.99, 0.99]);
    let (spans, _) = spans_of(&ended);
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert_eq!(spans[0], (0, 64));
    let mut kept = vec![0.99, 0.99];
    kept.extend([0.05; 40]);
    let (_, state) = spans_of(&kept);
    assert!(state.is_open());
    let mut three = vec![0.99; 3];
    three.extend([0.0; 25]);
    let (spans, _) = spans_of(&three);
    assert_eq!(spans, vec![(0, 96)]);
}

/// A voice part holds a look 0.5 s past its end, and not a microsecond more.
#[test]
fn a_voice_part_holds_half_a_second() {
    let mut spans = Spans::default();
    spans.voice_mark(true, 1_000_000);
    spans.voice_mark(false, 2_000_000);
    assert!(spans.voice_at(2_500_000));
    assert!(!spans.voice_at(2_500_001));
}

/// Looks may begin before the first block: the first span still starts no
/// earlier than the stream's first window.
#[test]
fn the_first_span_starts_no_earlier_than_the_stream() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[true; 10]);
    assert_eq!(spans.open_from_us().unwrap(), t0);
}

/// The voice's marks as the detector's thread takes them: a restarted voice
/// ends the part going on at its message; marks that stop end it at the
/// last one once a second has passed with none; and meanwhile it covers no
/// look past its last mark and the hold (review P3).
#[test]
fn the_voices_marks_restart_and_stop() {
    let mut spans = Spans::default();
    spans.voice_message(false, Some(true), 1_000_000);
    spans.voice_message(false, Some(true), 1_100_000);
    // Marks stop while speaking: covered to the last mark and the hold only.
    assert!(spans.voice_at(1_100_000 + VOICE_HOLD_US));
    assert!(!spans.voice_at(1_100_001 + VOICE_HOLD_US));
    spans.voice_quiet(1_100_000, 1_100_000 + VOICE_MARKS_GONE_US - 1);
    assert!(spans.voice_from_us.is_some());
    spans.voice_quiet(1_100_000, 1_100_000 + VOICE_MARKS_GONE_US);
    assert!(spans.voice_from_us.is_none());
    assert_eq!(spans.voice_parts.back(), Some(&(1_000_000, 1_100_000)));
    // A restarted voice: the part going on ends at its message, and its
    // mark starts the next.
    spans.voice_message(false, Some(true), 5_000_000);
    spans.voice_message(true, Some(true), 5_300_000);
    assert_eq!(spans.voice_parts.back(), Some(&(5_000_000, 5_300_000)));
    assert_eq!(spans.voice_from_us, Some(5_300_000));
    // A message that does not parse changes nothing but the restart.
    spans.voice_message(false, None, 5_400_000);
    assert_eq!(spans.voice_from_us, Some(5_300_000));
}

#[test]
fn a_restarted_voice_starts_the_timing_over() {
    let mut feed = feed();
    let mut spans = Spans::default();
    let t0 = 1_000_000_000;
    give(&mut feed, &mut spans, t0, 0, &[true; 30]);
    feed.restarted(&mut spans);
    assert!(!spans.is_open());
    // Its count begins at 0 again, 10 s on.
    let t1 = t0 + 10_000_000;
    let mut loud = vec![false, false];
    loud.extend([true; 8]);
    give(&mut feed, &mut spans, t1, 0, &loud);
    assert!(spans.is_open());
    // The talk starts at 40 ms; the window [32, 64) is mostly talk, and the
    // span starts no earlier than the first window read again.
    assert_eq!(spans.open_from_us.unwrap(), t1);
}

/// The speaking read with HEARD given the eyes' own spans:
/// a talking face is speaking inside a span and not outside it.
#[test]
fn the_spans_reach_the_speaking_read() {
    let shared = Shared::default();
    shared.with(|spans| {
        spans.open(0, 100_000);
        spans.close(0, 2_500_000, 2_500_000);
    });
    let mut heard = Heard::default();
    let mut mouths = Mouths::heard_for_tests(false);
    let marks = [
        (0.0, 0.0),
        (20.0, 0.0),
        (10.0, 10.0),
        (0.0, 20.0),
        (20.0, 20.0),
    ];
    let said: Vec<SpeakingState> = (0..24u64)
        .map(|look| {
            let at_us = look * 250_000;
            mouths.set_head_moved(Some(false), 0);
            feed_heard(Some(&shared), &mut heard, at_us, at_us);
            mouths.set_line_heard(heard.speech(at_us));
            let open = [0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look as usize % 6];
            mouths
                .judge_with_diagnostics(1, &marks, Some(5.0), Some(open), at_us)
                .0
                .state
        })
        .collect();
    assert!(
        said[4..10].iter().all(|state| *state == SpeakingState::Yes),
        "{said:?}"
    );
    assert!(
        said[10..].iter().all(|state| *state != SpeakingState::Yes),
        "{said:?}"
    );
}

#[test]
fn a_model_of_another_size_or_digest_is_refused() {
    let dir = std::env::temp_dir().join(format!("own-speech-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let small = dir.join("small.onnx");
    std::fs::write(&small, b"not a model").unwrap();
    let error = Vad::load(&small).err().unwrap().to_string();
    assert!(error.contains("unexpected size"), "{error}");
    let same_size = dir.join("same.onnx");
    std::fs::write(&same_size, vec![0u8; MODEL_BYTES as usize]).unwrap();
    let error = Vad::load(&same_size).err().unwrap().to_string();
    assert!(error.contains("pinned SHA256"), "{error}");
    assert!(Vad::load(&dir.join("none.onnx")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `make_reference.py`'s signal, number for number.
pub(super) fn made_up() -> Vec<i16> {
    const R: [(f64, f64); 3] = [
        (1.876397, -0.950231),
        (1.706480, -0.924465),
        (0.994942, -0.906491),
    ];
    let (mut st, mut ys, mut next_pulse) = (12345u64, [[0.0f64; 2]; 3], 0usize);
    (0..48_000usize)
        .map(|n| {
            st = (st * 1_103_515_245 + 12_345) % (1 << 31);
            let noise = ((st >> 16) % 401) as i64 - 200;
            let tenth = n / 1600;
            let voiced = (5..15).contains(&tenth) || (20..26).contains(&tenth);
            let mut x = 0.0;
            if n == next_pulse {
                next_pulse = n + 100 + (n / 800) % 7 * 5;
                if voiced {
                    x = 300.0 * (1 + (n / 1200) % 3) as f64;
                }
            }
            for (i, (a1, a2)) in R.iter().enumerate() {
                let y = a1 * ys[i][0] + a2 * ys[i][1] + x;
                ys[i][1] = ys[i][0];
                ys[i][0] = y;
                x = y * 0.5;
            }
            ((x + 0.5).floor() as i64 + noise).clamp(-32_768, 32_767) as i16
        })
        .collect()
}

fn reference() -> serde_json::Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/own_speech/reference.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_made_up_signal_is_the_references() {
    let reference = reference();
    let first: Vec<i64> = reference["first_samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_i64().unwrap())
        .collect();
    let made: Vec<i64> = made_up()[7990..8010]
        .iter()
        .map(|sample| i64::from(*sample))
        .collect();
    assert_eq!(made, first);
}

/// With the pinned model in `os/.cache/speech/` (models/speech/SOURCE.md):
/// the network computed here (`silero`) gives ONNX Runtime's probabilities
/// on the made-up signal, window by window with the state carried, to 1e-5.
#[test]
#[ignore = "needs silero_vad_16k_op15.onnx in os/.cache/speech"]
fn the_detector_reads_the_made_up_signal_as_onnx_runtime_does() {
    let mut vad = Vad::load(&cached_model()).unwrap();
    let samples: Vec<f32> = made_up()
        .iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect();
    let expected: Vec<f64> = reference()["probabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_f64().unwrap())
        .collect();
    assert_eq!(expected.len(), samples.len() / WINDOW);
    for (k, want) in expected.iter().enumerate() {
        let got = vad
            .probability(&samples[k * WINDOW..(k + 1) * WINDOW])
            .unwrap();
        assert!(
            (f64::from(got) - want).abs() < 1e-5,
            "window {k}: here {got}, onnx runtime {want}"
        );
    }
    // Started afresh, the first window reads as the first did.
    vad.reset();
    let again = vad.probability(&samples[..WINDOW]).unwrap();
    assert!((f64::from(again) - expected[0]).abs() < 1e-5);
}

/// With the pinned model: the network computed here against tract running
/// the same file (the eyes' runtime until the CPU goal's change), window by
/// window with the state carried, on the made-up signal and on it with
/// made-up noise at four levels, held and skipped windows included: every
/// probability within 1e-5, and the state's every value within 1e-5 of its
/// size (the cell's values grow past 100, where a float's step is 1.5e-5).
#[test]
#[ignore = "needs silero_vad_16k_op15.onnx in os/.cache/speech"]
fn the_detector_gives_tracts_numbers_for_the_same_file() {
    use tract_onnx::prelude::*;
    let path = cached_model();
    let bytes = std::fs::read(&path).unwrap();
    let plan = tract_onnx::onnx()
        .model_for_read(&mut bytes.as_slice())
        .unwrap()
        .with_input_fact(0, f32::fact([1, CONTEXT + WINDOW]).into())
        .unwrap()
        .with_input_fact(1, f32::fact([2, 1, 128]).into())
        .unwrap()
        .with_input_fact(2, i64::scalar_fact().into())
        .unwrap()
        .into_optimized()
        .unwrap()
        .into_runnable()
        .unwrap();
    let clean: Vec<f32> = made_up()
        .iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect();
    let mut noise = 12_345u64;
    let (mut worst, mut worst_state) = (0.0f32, 0.0f32);
    let mut windows = 0;
    for level in [0.0f32, 0.001, 0.03, 0.3] {
        let samples: Vec<f32> = clean
            .iter()
            .map(|sample| {
                noise = noise
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let unit = (noise >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
                (sample + level * unit).clamp(-1.0, 1.0)
            })
            .collect();
        let mut vad = Vad::load(&path).unwrap();
        let mut state = Tensor::zero::<f32>(&[2, 1, 128]).unwrap();
        let mut context = [0.0f32; CONTEXT];
        for (k, window) in samples.chunks_exact(WINDOW).enumerate() {
            // Every seventh window left unread, as the gate leaves one.
            if k % 7 == 6 {
                vad.skip(window);
                context.copy_from_slice(&window[WINDOW - CONTEXT..]);
                continue;
            }
            let got = vad.probability(window).unwrap();
            let mut input = context.to_vec();
            input.extend_from_slice(window);
            let outputs = plan
                .run(tvec!(
                    Tensor::from_shape(&[1, CONTEXT + WINDOW], &input)
                        .unwrap()
                        .into(),
                    state.clone().into(),
                    tensor0(i64::from(RATE)).into()
                ))
                .unwrap();
            let want = *outputs[0]
                .to_plain_array_view::<f32>()
                .unwrap()
                .iter()
                .next()
                .unwrap();
            state = outputs[1].clone().into_tensor();
            context.copy_from_slice(&window[WINDOW - CONTEXT..]);
            worst = worst.max((got - want).abs());
            let tract_state: Vec<f32> = state
                .to_plain_array_view::<f32>()
                .unwrap()
                .iter()
                .copied()
                .collect();
            for (here, there) in vad.state.values.iter().zip(&tract_state) {
                worst_state = worst_state.max((here - there).abs() / there.abs().max(1.0));
            }
            windows += 1;
        }
    }
    assert!(windows > 300, "{windows}");
    assert!(worst < 1e-5, "largest probability difference {worst}");
    assert!(
        worst_state < 1e-5,
        "largest state difference {worst_state} of its size"
    );
}

fn cached_model() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/speech/silero_vad_16k_op15.onnx")
}

/// SPAN's line is the voice's line too, from its request's first speech
/// mark to VOICE_HOLD_US past its last, joined with the eyes' own span at
/// the earlier start: a pause mark changes nothing, a new request starts a
/// new line, and a voice that restarted drops it.
#[test]
fn the_span_line_joins_the_voices_line_from_its_requests_first_mark() {
    let mut spans = Spans::default();
    assert_eq!(spans.span_at(1_000_000), None);
    spans.voice_line_mark(false, Some((true, 7)), 1_000_000);
    spans.voice_line_mark(false, Some((false, 7)), 1_300_000);
    spans.voice_line_mark(false, Some((true, 7)), 1_600_000);
    assert_eq!(spans.span_at(999_999), None);
    assert_eq!(spans.span_at(1_300_000), Some(1_000_000));
    assert_eq!(spans.span_at(1_600_000 + VOICE_HOLD_US), Some(1_000_000));
    assert_eq!(spans.span_at(1_600_001 + VOICE_HOLD_US), None);
    // The eyes' own span beside it: the earlier start.
    spans.open(1_200_000, 1_900_000);
    assert_eq!(spans.span_at(1_500_000), Some(1_000_000));
    spans.open(900_000, 1_900_000);
    assert_eq!(spans.span_at(1_500_000), Some(900_000));
    // Its own span alone past the voice's hold, while it goes on.
    spans.voiced(2_100_000);
    assert_eq!(spans.span_at(2_200_000), Some(900_000));
    // It ends; a new request is a new line.
    spans.close(900_000, 1_900_000, 2_300_000);
    assert_eq!(spans.span_at(2_300_000), None);
    spans.voice_line_mark(false, Some((true, 8)), 3_000_000);
    assert_eq!(spans.span_at(3_100_000), Some(3_000_000));
    // A message that does not parse changes nothing; a restarted voice
    // drops the line.
    spans.voice_line_mark(false, None, 3_200_000);
    assert_eq!(spans.span_at(3_200_000), Some(3_000_000));
    spans.voice_line_mark(true, None, 3_300_000);
    assert_eq!(spans.span_at(3_300_000), None);
}

/// The live fault this fixes (lamp-vision-evals `attention-next-20261210/`,
/// 9 and 10 Dec quiet runs): with PAI_EYES_SPEECH_OWN the look's own thread
/// reads no voice/activity, so `mesh::Heard::span` had only the eyes' own
/// span and a look only the voice held was `no`. Now the voice's line reaches
/// SPAN through `feed_heard`, with its start as the veto's.
#[test]
fn a_look_only_the_voices_line_holds_reaches_spans_line() {
    let shared = Shared::default();
    // The marks as the detector's thread takes them off voice/activity.
    shared.with(|spans| {
        spans.voice_activity(false, Some((true, 3)), 1_000_000, true);
        spans.voice_activity(false, Some((true, 3)), 1_400_000, true);
        spans.voice_activity(false, Some((false, 3)), 1_480_000, true);
    });
    let mut heard = Heard::default();
    feed_heard(Some(&shared), &mut heard, 1_700_000, 1_750_000);
    // The line gate and SPAN's line both hold the look, from the request's
    // first mark (the veto's start).
    assert!(heard.speech(1_750_000));
    assert_eq!(heard.span(1_750_000), Some(1_000_000));
    feed_heard(Some(&shared), &mut heard, 2_000_000, 2_050_000);
    assert_eq!(heard.span(2_050_000), None);
}

/// Review P2 of a510291b0c: SPAN's voice line needs PAI_EYES_HEARD_ACTIVITY,
/// as without the eyes' own detector. With it off, the voice's parts still
/// gate the line, but SPAN's line is the eyes' own spans alone, as before.
#[test]
fn with_heard_activity_off_the_voices_line_is_not_joined() {
    for line in [false, true] {
        let shared = Shared::default();
        shared.with(|spans| {
            spans.voice_activity(false, Some((true, 3)), 1_000_000, line);
            spans.voice_activity(false, Some((false, 3)), 1_400_000, line);
        });
        let mut heard = Heard::default();
        feed_heard(Some(&shared), &mut heard, 1_200_000, 1_250_000);
        assert!(heard.speech(1_250_000), "{line}");
        assert_eq!(
            heard.span(1_250_000),
            line.then_some(1_000_000),
            "HEARD_ACTIVITY {line}"
        );
    }
}

/// Review P3 of a510291b0c: request 7's line holds to 5.30 s; request 8's
/// first mark, at 5.05 s, is taken before a look framed at 5.00 s is asked.
/// That look is still held by request 7's line, from its first mark; one
/// framed after 5.05 s by request 8's, the newest that holds it.
#[test]
fn a_look_framed_before_the_next_requests_first_mark_keeps_the_line_before() {
    let mut spans = Spans::default();
    spans.voice_line_mark(false, Some((true, 7)), 4_700_000);
    spans.voice_line_mark(false, Some((true, 7)), 4_800_000);
    spans.voice_line_mark(false, Some((false, 7)), 4_880_000);
    spans.voice_line_mark(false, Some((true, 8)), 5_050_000);
    assert_eq!(spans.span_at(5_000_000), Some(4_700_000));
    assert_eq!(spans.span_at(5_100_000), Some(5_050_000));
    // Past request 7's hold, only request 8's.
    assert_eq!(
        spans.span_at(4_800_000 + VOICE_HOLD_US + 1),
        Some(5_050_000)
    );
    // Only the newest VOICE_LINES_KEPT lines are kept.
    for request in 9..9 + VOICE_LINES_KEPT as u64 {
        spans.voice_line_mark(false, Some((true, request)), request * 1_000_000);
    }
    assert_eq!(spans.voice_lines.len(), VOICE_LINES_KEPT);
    assert!(
        spans
            .voice_lines
            .iter()
            .all(|(request, _, _)| *request >= 9)
    );
}

/// Light-ASD's read's ring is given to the detector's thread once, through
/// any clone of the spans; none until it is given.
#[test]
fn the_reads_ring_is_given_to_the_detectors_thread_once() {
    let shared = Shared::default();
    let thread = shared.clone();
    assert!(thread.2.get().is_none(), "no MFCCs until the read is given");
    let target = || crate::asd::mfcc::Target {
        sound: Default::default(),
        counts: Default::default(),
        open: Default::default(),
    };
    let given = target();
    assert!(shared.send_mfcc_to(given.clone()));
    assert!(!shared.send_mfcc_to(target()), "a second is refused");
    let seen = thread.2.get().expect("the thread's clone sees it");
    assert!(std::sync::Arc::ptr_eq(&seen.sound, &given.sound));
}

// Light-ASD's sound on the detector's thread (`crate::asd::mfcc`).

/// A 20 ms block of a made-up sound, `k` its count.
fn sounding(k: u64) -> Vec<i16> {
    (0..320u64)
        .map(|i| ((((k * 320 + i) * 7_919) % 4_001) as i64 - 2_000) as i16)
        .collect()
}

/// Blocks `counts` of the detector's sound through [`take`], block k
/// published at `t0_us` + its end, taken at `now_us`, never held.
fn take_blocks(
    feed: &mut Feed<Loud>,
    mfcc: &mut Option<crate::asd::mfcc::Filler>,
    shared: &Shared,
    t0_us: u64,
    counts: std::ops::Range<u64>,
    now_us: u64,
) {
    for k in counts {
        let pcm = sounding(k);
        let block = Block {
            restarted: false,
            gap: false,
            stamp_us: t0_us + (k + 1) * 20_000,
            sound: Some((k, &pcm)),
        };
        take(feed, mfcc, shared, &block, now_us, || false);
    }
}

#[test]
fn the_sound_is_made_before_the_hold_by_the_unclamped_stamp_and_restarted_before_the_split() {
    let target = crate::asd::mfcc::Target {
        sound: Default::default(),
        counts: Default::default(),
        open: std::sync::Arc::new(true.into()),
    };
    let shared = Shared::default();
    assert!(shared.send_mfcc_to(target.clone()));
    let now_us = 50_000_000;
    shared.looked(now_us);
    let mut feed = feed();
    let mut mfcc = None;
    // Published 1 s "ahead" of the thread's clock: the detector clamps its
    // time to now, the sound keeps the stamp, as the stand-in did.
    let t0_us = now_us + 1_000_000;
    for k in 0..10u64 {
        let pcm = sounding(k);
        let block = Block {
            restarted: false,
            gap: false,
            stamp_us: t0_us + (k + 1) * 20_000,
            sound: Some((k, &pcm)),
        };
        let made = std::cell::Cell::new(None);
        // Held: the detector reads nothing, the sound is made all the same,
        // and was made before the hold was asked.
        let took = take(&mut feed, &mut mfcc, &shared, &block, now_us, || {
            made.set(Some(target.counts.lock().unwrap().mfcc_records));
            true
        });
        assert_eq!(took, Took::Held);
        let frames = if k == 0 { 0 } else { 2 * k };
        assert_eq!(made.get(), Some(frames), "block {k}: made before the hold");
    }
    assert_eq!(feed.windows, 0, "the detector read nothing");
    assert_eq!(
        target.sound.lock().unwrap().oldest_us(),
        Some(t0_us),
        "timed by the stamp, not clamped to now"
    );
    // A restarted voice's first message, refused: its timing starts over
    // all the same, and no hold is asked of it.
    let restarted = Block {
        restarted: true,
        gap: false,
        stamp_us: t0_us + 5_000_000,
        sound: None,
    };
    let took = take(&mut feed, &mut mfcc, &shared, &restarted, now_us, || {
        panic!("a refused block is never held")
    });
    assert_eq!(took, Took::Refused);
    // Its count from 0, 5 s on: timed by it, not bunched behind the last.
    let t1_us = t0_us + 5_000_000;
    take_blocks(&mut feed, &mut mfcc, &shared, t1_us, 0..3, now_us);
    assert_eq!(
        target.sound.lock().unwrap().newest_us(),
        Some(t1_us + 30_000)
    );
}

/// Never asked: no frame is offered here.
struct Unasked;

impl crate::asd::Encoders for Unasked {
    fn visual(&mut self, _crops: &[f32]) -> std::result::Result<Vec<f32>, crate::npu::Failure> {
        Err(crate::npu::Failure::Failed("not asked".into()))
    }

    fn audio(&mut self, _mfcc: &[f32]) -> std::result::Result<Vec<f32>, crate::npu::Failure> {
        Err(crate::npu::Failure::Failed("not asked".into()))
    }
}

#[test]
fn the_camera_closing_empties_the_reads_ring_and_keeps_it_empty_until_it_opens() {
    let n = crate::npu::asd::EMBEDDING;
    let head =
        crate::asd::Head::from_numbers(n, &vec![0.0; 2 * (2 * 3 * n * n + 2 * 3 * n) + 2 * n + 2])
            .unwrap();
    let asd = crate::asd::Asd::start_with(head, Unasked).unwrap();
    let shared = Shared::default();
    assert!(shared.send_mfcc_to(asd.mfcc_target()));
    let (mut feed, mut mfcc) = (feed(), None);
    let ring = || {
        let sound = asd.sound.lock().unwrap();
        (sound.len(), sound.oldest_us())
    };
    // Stamped ahead of the clock, so the crop thread's 2 s by age keeps them.
    let t0_us = pai_ipc::monotonic_us() + 1_000_000;
    let now_us = pai_ipc::monotonic_us();
    shared.looked(now_us);
    // Looks made, but the camera not yet open: nothing.
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 0..25, now_us);
    assert_eq!(ring(), (0, None));
    assert!(mfcc.is_none(), "nothing made");
    // Open: filled.
    asd.seeing();
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 25..75, now_us);
    assert!(ring().0 > 90, "{:?}", ring());
    // Closed (a close, a failure or seeing not permitted all clear the read):
    // emptied at once, and kept empty though a look was made within 5 s.
    asd.clear();
    assert_eq!(ring(), (0, None));
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 75..125, now_us);
    assert_eq!(ring(), (0, None));
    let filler = mfcc.as_ref().expect("made while open");
    assert_eq!(filler.blocks, 50, "none made while closed");
    // The crop thread takes the clear in turn (within its idle step).
    std::thread::sleep(Duration::from_micros(crate::asd::IDLE_CHECK_US + 100_000));
    assert_eq!(ring(), (0, None));
    // Open again: filled again, from the blocks after it opened.
    asd.seeing();
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 125..175, now_us);
    let (frames, oldest) = ring();
    assert!(frames > 90, "{frames}");
    assert!(oldest >= Some(t0_us + 125 * 20_000), "{oldest:?}");
    // No look for 5 s, the camera open: none made, and the sound let go.
    let later_us = now_us + LOOKS_GONE_US;
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 175..200, later_us);
    assert_eq!(mfcc.as_ref().unwrap().blocks, 100, "none made with no look");
    // Closed by permission's end the same way: emptied, kept empty.
    asd.clear();
    shared.looked(later_us);
    take_blocks(&mut feed, &mut mfcc, &shared, t0_us, 200..250, later_us);
    assert_eq!(ring(), (0, None));
}
