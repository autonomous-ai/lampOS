//! With `PAI_FIRST_WORDS=kept`, a line's sound begins a moment before its
//! first word. An ordinary start keeps 300 ms more than the
//! usual 300 ms, never past a block heard while the lamp was sounding, and
//! never later than the usual start. A yield's start and a start without the
//! extra retention are unchanged.
use pai_voice::activity::{
    Activity, ObservedAudio, PRE_ROLL_BLOCKS, QUIET_STARTS_AFTER_NAME_US,
    QUIET_STARTS_AFTER_SPOKE_US, SOFT_START_LEAD_BLOCKS, START_BLOCKS, TurnDetector,
    quiet_starts_open,
};

fn frame(sequence: u64) -> ObservedAudio {
    ObservedAudio {
        sequence,
        captured_at_us: sequence * 10_000,
        samples: [0; 160],
    }
}

/// 120 blocks of quiet heard with the lamp silent, then `before`, whether each
/// block was heard with the lamp silent, the last just ahead of the onset; then
/// the onset, six blocks over the start's bar, heard with the lamp silent as
/// `onset_silent` says, marked a yield on its last block when `yield_start`.
/// The sequence the start's audio begins at, and the onset's first.
fn start(kept: bool, before: &[bool], onset_silent: bool, yield_start: bool) -> (u64, u64) {
    let mut detector = TurnDetector::v1_baseline();
    detector.keep_first_words(kept);
    let mut sequence = 0;
    for silent in std::iter::repeat_n(true, 120).chain(before.iter().copied()) {
        sequence += 1;
        detector.lamp_silent(silent);
        assert!(matches!(
            detector.push_heard(frame(sequence), 0.0, Some(0.0)),
            Activity::Quiet
        ));
    }
    let onset = sequence + 1;
    for n in 1..=START_BLOCKS {
        sequence += 1;
        if yield_start && n == START_BLOCKS {
            detector.reach_back();
        }
        detector.lamp_silent(onset_silent);
        if let Activity::Start(audio) = detector.push_heard(frame(sequence), 0.95, Some(0.95)) {
            assert!(!audio.is_empty());
            assert!(
                audio
                    .windows(2)
                    .all(|pair| pair[1].sequence == pair[0].sequence + 1)
            );
            assert_eq!(audio.last().unwrap().sequence, sequence);
            return (audio[0].sequence, onset);
        }
    }
    panic!("the onset did not start an utterance");
}

/// The usual start for an onset: 300 ms back from its sixth block.
fn usual(onset: u64) -> u64 {
    onset + START_BLOCKS as u64 - PRE_ROLL_BLOCKS as u64
}

/// "what" on lamp-4ace: started 278 ms after the word began, so the usual
/// 300 ms began 12 ms before it, and the word was lost. With first words
/// kept, the line's sound begins 300 ms earlier still.
#[test]
fn a_soft_start_keeps_300_ms_more_only_with_first_words() {
    let (begins, onset) = start(true, &[true; 40], true, false);
    assert_eq!(begins, usual(onset) - SOFT_START_LEAD_BLOCKS as u64);
    let (begins, onset) = start(false, &[true; 40], true, false);
    assert_eq!(begins, usual(onset));
}

/// A block heard while the lamp was sounding, 10 blocks before the usual
/// start: the line begins after it, never in the lamp's own voice.
#[test]
fn a_soft_start_never_reaches_into_the_lamps_own_sound() {
    let mut before = [true; 40];
    before[40 - 24 - 10] = false;
    let (begins, onset) = start(true, &before, true, false);
    assert_eq!(begins, usual(onset) - 9);
}

/// The reviewer's P2 on #3392: every block, the onset's own among them,
/// heard while the lamp was sounding (a reply not yet over): the usual start,
/// with its audio, never one with none.
#[test]
fn a_start_heard_all_with_the_lamp_sounding_begins_as_usual() {
    let (begins, onset) = start(true, &[false; 40], false, false);
    assert_eq!(begins, usual(onset));
    // Silent until the onset, the onset not: still the usual start.
    let (begins, onset) = start(true, &[true; 40], false, false);
    assert_eq!(begins, usual(onset));
}

/// A soft start never reaches before what the detector keeps: with first
/// words kept that is 1.6 s, so 300 ms more is always there; and it is the
/// same 300 ms more after a short quiet as after a long one.
#[test]
fn a_soft_start_keeps_the_same_300_ms_after_any_quiet() {
    for quiet in [24 + SOFT_START_LEAD_BLOCKS, 60, 200] {
        let (begins, onset) = start(true, &vec![true; quiet], true, false);
        assert_eq!(
            begins,
            usual(onset) - SOFT_START_LEAD_BLOCKS as u64,
            "{quiet}"
        );
    }
}

/// A yield's start reaches back by its own scores (here all 0): the usual
/// start.
#[test]
fn a_yields_start_is_not_a_soft_start() {
    let (begins, onset) = start(true, &[true; 40], true, true);
    assert_eq!(begins, usual(onset));
}

#[test]
fn soft_speech_can_start_across_gaps_only_while_the_lamp_is_silent() {
    for silent in [true, false] {
        let mut detector = TurnDetector::v1_baseline();
        for n in 1..=11 {
            detector.lamp_silent(silent);
            let result = detector.push(frame(n), if n % 2 == 1 { 0.5 } else { 0.0 });
            if silent && n == 11 {
                assert!(matches!(result, Activity::Start(audio) if audio.len() == 11));
            } else {
                assert!(matches!(result, Activity::Quiet));
            }
        }
    }
}

#[test]
fn expired_soft_speech_cannot_start_a_later_turn() {
    let mut detector = TurnDetector::v1_baseline();
    for n in 1..=PRE_ROLL_BLOCKS as u64 + 5 {
        detector.lamp_silent(true);
        let speech = n <= 5 || n > PRE_ROLL_BLOCKS as u64;
        assert!(matches!(
            detector.push(frame(n), if speech { 0.5 } else { 0.0 }),
            Activity::Quiet
        ));
    }
}

/// Pushes 11 blocks heard with the lamp silent, the odd ones quiet speech
/// (0.5) and the even ones nothing, quiet openings open as `open` says; the
/// block a line started on, if any.
fn sparse_opening(detector: &mut TurnDetector, from: u64, open: bool) -> Option<u64> {
    let mut started = None;
    for n in from..from + 11 {
        detector.lamp_silent(true);
        detector.quiet_starts(open);
        let speech = (n - from).is_multiple_of(2);
        let probability = if speech { 0.5 } else { 0.0 };
        if matches!(detector.push(frame(n), probability), Activity::Start(_)) {
            started = started.or(Some(n));
        }
    }
    started
}

/// The listening start gate (the PM's 10:59 on #11258, Backend's
/// c7860297380): with nobody talking with the lamp, quiet speech, gaps or
/// none, never starts a line; inside a conversation it does, as #10529 made it.
#[test]
fn quiet_speech_starts_a_line_only_while_quiet_starts_are_open() {
    let mut open = TurnDetector::v1_baseline();
    assert_eq!(sparse_opening(&mut open, 1, true), Some(11));
    let mut closed = TurnDetector::v1_baseline();
    assert_eq!(sparse_opening(&mut closed, 1, false), None);
    // A run of quiet speech, all under the 0.80 bar: never a start.
    let mut closed = TurnDetector::v1_baseline();
    for n in 1..=PRE_ROLL_BLOCKS as u64 {
        detector_quiet(&mut closed, false);
        assert!(
            matches!(closed.push(frame(n), 0.7), Activity::Quiet),
            "block {n}"
        );
    }
}

fn detector_quiet(detector: &mut TurnDetector, open: bool) {
    detector.lamp_silent(true);
    detector.quiet_starts(open);
}

/// Closed, a line still starts on six blocks in a row at the 0.80 bar, on
/// the sixth, as before 20760.
#[test]
fn a_clear_opening_starts_a_line_with_quiet_starts_closed() {
    let mut detector = TurnDetector::v1_baseline();
    for n in 1..=START_BLOCKS as u64 {
        detector_quiet(&mut detector, false);
        let started = matches!(detector.push(frame(n), 0.9), Activity::Start(_));
        assert_eq!(started, n == START_BLOCKS as u64, "block {n}");
    }
}

/// Quiet speech heard while closed is not counted once they open: the
/// opening must be heard again, all of it, after they open.
#[test]
fn quiet_speech_heard_while_closed_does_not_count_once_open() {
    let mut detector = TurnDetector::v1_baseline();
    // Five quiet blocks with starts closed, then open: one more quiet block
    // would make six in the pre-roll had they been counted.
    for n in 1..=5 {
        detector_quiet(&mut detector, false);
        assert!(matches!(detector.push(frame(n), 0.5), Activity::Quiet));
    }
    for n in 6..=10 {
        detector_quiet(&mut detector, true);
        assert!(
            matches!(detector.push(frame(n), 0.5), Activity::Quiet),
            "block {n}"
        );
    }
    detector_quiet(&mut detector, true);
    assert!(matches!(detector.push(frame(11), 0.5), Activity::Start(_)));
}

/// Open within 20 s of the lamp's last words and 15 s of its name, the
/// simple rule's own windows; closed past both, and with neither.
#[test]
fn quiet_starts_are_open_only_near_the_lamps_words_or_its_name() {
    assert_eq!(QUIET_STARTS_AFTER_SPOKE_US, 20_000_000);
    assert_eq!(QUIET_STARTS_AFTER_NAME_US, 15_000_000);
    let at = 100_000_000;
    assert!(!quiet_starts_open(at, None, None));
    assert!(quiet_starts_open(at, Some(at - 20_000_000), None));
    assert!(!quiet_starts_open(at, Some(at - 20_000_001), None));
    assert!(quiet_starts_open(at, None, Some(at - 15_000_000)));
    assert!(!quiet_starts_open(at, None, Some(at - 15_000_001)));
    assert!(quiet_starts_open(
        at,
        Some(at - 60_000_000),
        Some(at - 2_000_000)
    ));
    assert!(!quiet_starts_open(
        at,
        Some(at - 60_000_000),
        Some(at - 60_000_000)
    ));
}
