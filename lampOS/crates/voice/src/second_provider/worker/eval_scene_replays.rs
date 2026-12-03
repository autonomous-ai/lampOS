//! Counts/times-only rule replays from experience-eval build 16977 (#9174).
//! The private 2026-11-30 baseline journals are not runtime test inputs.
//! These exercise the real Heeding rule with synthetic words, not a detector,
//! transcription provider, speaker, acoustic latency or answer correctness.
use super::*;
use crate::room_told::Room;
use crate::second_provider::{Did, SIMPLE_HELD};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, Debug)]
struct Line {
    request: u64,
    began_ms: u64,
    ended_ms: u64,
    words: usize,
    hearing: Option<(u64, f32)>,
}

impl Line {
    const fn new(
        request: u64,
        (began_ms, ended_ms): (u64, u64),
        words: usize,
        hearing: Option<(u64, f32)>,
    ) -> Self {
        Self {
            request,
            began_ms,
            ended_ms,
            words,
            hearing,
        }
    }
}

/// Keep the journal's word count without copying any recorded words.
fn synthetic(words: usize) -> String {
    assert!(words > 0);
    let text = std::iter::repeat_n("sample", words)
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(text.split_whitespace().count(), words);
    text
}

fn replay(heeding: &mut Heeding, base: u64, line: Line) -> Option<&'static str> {
    assert!(line.began_ms < line.ended_ms, "{line:?}");
    let at = |ms| base + ms * 1_000;
    let names = line
        .hearing
        .map(|(ms, score)| vec![(at(ms), score)])
        .unwrap_or_default();
    let verdict = heeding.heed_signs(
        line.request,
        (at(line.began_ms), at(line.ended_ms)),
        &synthetic(line.words),
        signs(None, Room::Unknown, names),
    );
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    verdict
}

/// Calls stand on the recorded detector event, not a prior answer or carry.
fn called_scene(lines: &[Line]) {
    let base = monotonic_us();
    for &line in lines {
        assert!(line.hearing.is_some(), "{line:?}");
        assert_eq!(
            replay(&mut heeding(true, None), base, line),
            None,
            "{line:?}"
        );
        assert_eq!(
            replay(
                &mut heeding(true, None),
                base,
                Line {
                    hearing: None,
                    ..line
                },
            ),
            Some(SIMPLE_HELD),
            "the same synthetic words without a detected call: {line:?}",
        );
    }
}

/// Match the production own-request marker and restore it even on a panic.
fn own_line(heeding: &mut Heeding, request: u64, at_us: u64) -> Option<&'static str> {
    struct Restore(u64);
    impl Drop for Restore {
        fn drop(&mut self) {
            crate::attention::own_request().store(self.0, Ordering::Release);
        }
    }
    let _restore = Restore(crate::attention::own_request().swap(request, Ordering::AcqRel));
    // An own reminder has no microphone transcript. Its spoken word count
    // is not input to this judge.
    heeding.heed_signs(
        request,
        (at_us, at_us),
        "",
        signs(None, Room::Unknown, vec![]),
    )
}

/// A0-A2, requests 2-4: recognized counts and detector offsets from the
/// baseline journal. Each line has its own zero. Durations are inferred from
/// the acquisition receipt minus its age/offset and the reported end age,
/// rounded to milliseconds; they are not exact microphone timestamps.
const CALL_AND_QUESTION: [Line; 3] = [
    Line::new(2, (0, 3_576), 7, Some((1_135, 1.000))),
    Line::new(3, (0, 3_436), 8, Some((1_203, 1.000))),
    Line::new(4, (0, 4_012), 9, Some((1_222, 1.000))),
];

#[test]
fn scene_a_a_detected_call_and_question_in_one_line_are_answered() {
    let _one = crate::provider_worker::tests::one_thread();
    called_scene(&CALL_AND_QUESTION);
}

/// Journal lines 894/905/923/934 give 7/2/8/7 heard words. The sound and
/// detector stamps match #9166's B4-B6 replay, in ms after 1796055400 s.
/// A call with no line, then a missed call, then a call ending that question:
/// B4's question starts 3,250 ms after its hearing; B6's starts 2,690 ms after.
/// No accepted call or previous answer is invented to make either play.
const PAUSED_CALL: [Line; 4] = [
    Line {
        request: 29,
        began_ms: 16_210,
        ended_ms: 17_580,
        words: 7,
        hearing: Some((12_960, 0.902)),
    },
    Line {
        request: 30,
        began_ms: 19_770,
        ended_ms: 20_790,
        words: 2,
        hearing: None,
    },
    Line {
        request: 31,
        began_ms: 23_260,
        ended_ms: 28_750,
        words: 8,
        hearing: Some((27_640, 0.935)),
    },
    Line {
        request: 32,
        began_ms: 30_330,
        ended_ms: 32_360,
        words: 7,
        hearing: None,
    },
];

#[test]
fn scene_b_an_unclaimed_call_does_not_take_its_paused_question_with_the_switch_off() {
    let _one = crate::provider_worker::tests::one_thread();
    let base = monotonic_us();
    let mut heeding = heeding(true, None);
    for line in PAUSED_CALL {
        assert_eq!(
            replay(&mut heeding, base, line),
            Some(SIMPLE_HELD),
            "{line:?}"
        );
    }
}

/// C1.0-C1.4, requests 45-49, in ms after 1796055500 s. Begins are
/// request-open receipt proxies, ends use the reported end ages. Reply ends
/// are queue-duration estimates, not speaker-completion receipts. The third
/// gap is shorter because request 46 queued 10,320 ms. A nearby incidental
/// wake is intentionally absent: every recorded verdict used the window.
const FOLLOW_UPS: [(Line, u64); 5] = [
    (Line::new(45, (92_994, 95_063), 3, None), 97_724),
    (Line::new(46, (105_064, 107_087), 2, None), 119_520),
    (Line::new(47, (122_632, 124_689), 3, None), 128_014),
    (Line::new(48, (135_353, 137_135), 2, None), 139_984),
    (Line::new(49, (147_324, 149_217), 2, None), 152_841),
];

#[test]
fn scene_c_five_follow_ups_use_each_answers_renewed_twenty_second_window() {
    let _one = crate::provider_worker::tests::one_thread();
    let base = monotonic_us();
    let at = |ms| base + ms * 1_000;
    let mut heeding = heeding(true, None);
    let first_end = 85_599; // Request 44: 880 ms from its first queue receipt.
    let mut previous_end = first_end;
    heeding.lamp_did(Did::Said(44, at(first_end)));
    for (line, answer_end) in FOLLOW_UPS {
        assert!((previous_end..=previous_end + 20_000).contains(&line.began_ms));
        assert!(
            heeding.called_at.is_none(),
            "a call carry must not mask the window"
        );
        assert_eq!(replay(&mut heeding, base, line), None, "{line:?}");
        assert!(!heeding.attention.simple_called());
        assert!(!heeding.attention.judged_own());
        assert_eq!(
            replay(&mut self::heeding(true, None), base, line),
            Some(SIMPLE_HELD),
            "no answer, no follow-up window: {line:?}",
        );
        heeding.lamp_did(Did::Said(line.request, at(answer_end)));
        assert_eq!(
            heeding.said_until_us,
            Some(at(answer_end)),
            "request {} renews the window to its own answer end",
            line.request,
        );
        previous_end = answer_end;
    }
    // Holding only the first answer cannot admit the fifth follow-up.
    let mut not_renewed = self::heeding(true, None);
    not_renewed.lamp_did(Did::Said(44, at(first_end)));
    assert_eq!(
        replay(&mut not_renewed, base, FOLLOW_UPS[4].0),
        Some(SIMPLE_HELD),
    );
    // Synthetic boundary probes on the completed sequence, not recorded
    // scene timings. The first probe has no answer to renew the window;
    // distinct requests prevent a cached verdict from masking the edge.
    for (request, gap, expected) in [(50, 20_000, None), (51, 20_001, Some(SIMPLE_HELD))] {
        assert!(heeding.called_at.is_none());
        let after = previous_end + gap;
        assert_eq!(
            replay(
                &mut heeding,
                base,
                Line::new(request, (after, after + 1_000), 2, None)
            ),
            expected,
            "{gap} ms after the final answer",
        );
        assert_eq!(heeding.said_until_us, Some(at(previous_end)));
    }
}

/// D55/D59/D63, requests 104/108/113, in ms after 1796056000 s.
/// Receipt/onset proxies and reported end ages, with recognized word counts.
/// The scorer attached later speech to 104/108; their own verdicts were held.
const ROOM_TALK: [Line; 3] = [
    Line::new(104, (58_956, 61_205), 6, None),
    Line::new(108, (124_837, 127_751), 9, None),
    Line::new(113, (191_182, 196_934), 16, None),
];

#[test]
fn scene_d_room_talk_without_a_call_or_answer_window_is_held() {
    let _one = crate::provider_worker::tests::one_thread();
    let base = monotonic_us();
    for line in ROOM_TALK {
        assert_eq!(
            replay(&mut heeding(true, None), base, line),
            Some(SIMPLE_HELD),
            "{line:?}",
        );
    }
}

#[test]
fn scene_d_a_due_reminder_is_own_speech_and_its_cut_end_opens_the_reply_window() {
    let _one = crate::provider_worker::tests::one_thread();
    let base = monotonic_us();
    let at = |ms| base + ms * 1_000;
    let room_line = ROOM_TALK[1];
    let due = 125_314;
    let held = 128_032;
    let dispatched = 128_314;
    let first_queue = 130_324;
    let cut = 132_317;
    assert!(room_line.began_ms < due && due < room_line.ended_ms);
    assert!(room_line.ended_ms < held && held < dispatched && dispatched < first_queue);
    let mut heeding = heeding(true, None);
    assert_eq!(replay(&mut heeding, base, room_line), Some(SIMPLE_HELD));
    assert!(
        heeding.said_until_us.is_none(),
        "a due item is not spoken feedback"
    );
    let prior_own = crate::attention::own_request().load(Ordering::Acquire);
    assert_eq!(own_line(&mut heeding, 109, at(dispatched)), None);
    assert_eq!(
        crate::attention::own_request().load(Ordering::Acquire),
        prior_own,
        "the own marker returns to its exact prior value",
    );
    assert!(heeding.attention.judged_own());
    assert!(
        heeding.said_until_us.is_none(),
        "admission alone opens no reply window"
    );
    heeding.lamp_did(Did::Spoke(at(first_queue)));
    // The real trace cut the reminder at 45,360 / 51,840 samples. Its cut
    // receipt supersedes the uncut queue-duration estimate of 132,484 ms.
    heeding.lamp_did(Did::Said(109, at(cut)));
    assert_eq!(heeding.said_until_us, Some(at(cut)));
    let after = Line::new(110, (132_319, 134_479), 8, None);
    assert_eq!(replay(&mut heeding, base, after), None);
    assert!(
        !heeding.attention.judged_own(),
        "the following room line is not the lamp's own turn"
    );
    assert!(!heeding.attention.simple_called());
    // No further answer is modeled here. A recorded later room line is held.
    assert_eq!(replay(&mut heeding, base, ROOM_TALK[2]), Some(SIMPLE_HELD));
}

/// E0/E1/E3, requests 173/174/177. As in A, each inferred line starts at
/// zero and carries its recorded detector offset. These assert admission
/// of called room questions, not correctness of a model's room knowledge.
const ROOM_QUESTIONS: [Line; 3] = [
    Line::new(173, (0, 4_457), 9, Some((1_150, 1.000))),
    Line::new(174, (0, 3_367), 8, Some((1_198, 0.999))),
    Line::new(177, (0, 4_686), 8, Some((1_196, 0.998))),
];

#[test]
fn scene_e_a_room_question_with_a_detected_call_is_answered() {
    let _one = crate::provider_worker::tests::one_thread();
    called_scene(&ROOM_QUESTIONS);
}
