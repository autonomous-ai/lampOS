//! Duplex sentence boundaries, capture continuity and playback filtering.
pub mod capture;

use crate::options::{DirectedOptions, Endpoint, TurnTaking};

/// The duplex service always uses the acoustic model with a silence fallback.
/// Replay and directed fixtures configure their own measurement profiles.
pub(crate) fn configure(options: &mut DirectedOptions) {
    if options.turn_taking == TurnTaking::Duplex {
        options.endpoint = Endpoint::SmartTurnFast;
        options.end_silence_blocks = Some(60);
        options.endpoint_commit_blocks = None;
        options.call_wait_blocks = None;
    }
}

use crate::activity::{
    ConfirmPolicy, ObservedAudio, PRE_ROLL_BLOCKS, REACH_LEAD_BLOCKS, SILENCE_PROBABILITY,
    SOFT_START_LEAD_BLOCKS,
};
use lamp_audio::duplex::Heard;
use std::collections::VecDeque;

pub(crate) const SHORT_VERDICT_BLOCKS: u16 = 20;
pub(crate) const LEAST_SPEECH_MS: u16 = 500;
pub(crate) const UNFINISHED_BELOW: f32 = 0.5;
pub(crate) const UNSURE_MS: u16 = 1200;

pub(crate) fn least_speech_ms(least: u16) -> Option<u16> {
    (LEAST_SPEECH_MS <= least.saturating_mul(10)).then_some(LEAST_SPEECH_MS)
}
pub(crate) fn short_verdict_blocks(least: u16) -> u16 {
    if least > SHORT_VERDICT_BLOCKS {
        SHORT_VERDICT_BLOCKS
    } else {
        0
    }
}

/// The model and fallback share the same quiet clock. A negative or
/// indeterminate answer cannot start another wait after the first.
pub(crate) fn with_product_dials(mut policy: ConfirmPolicy) -> ConfirmPolicy {
    if let Some(ms) = least_speech_ms(policy.least_speech_blocks) {
        policy = policy.with_floor_ms(ms);
        policy.incomplete_blocks = (UNSURE_MS / 10).max(policy.fallback_blocks);
    }
    policy.short_verdict_blocks = short_verdict_blocks(policy.least_speech_blocks);
    policy.with_dials(Some(UNFINISHED_BELOW), Some(UNSURE_MS))
}

/// Reuse the render comparison made by PlaybackMask. Keep the sample
/// clock intact even during a run of matched playback in an active turn.
pub(crate) fn filter(frame: &mut ObservedAudio, heard: Option<Heard>, score: f32) -> Option<f32> {
    match heard {
        Some(Heard::Own) => {
            frame.samples.fill(0);
            None
        }
        None | Some(Heard::Unknown) => None,
        Some(_) => Some(score),
    }
}

/// One contiguous suffix. Stop extending it at missing evidence or a
/// sentence-length pause. Preserve the detector's triggering blocks.
pub(crate) fn start(
    scores: &VecDeque<Option<f32>>,
    silent: &VecDeque<bool>,
    pause: usize,
) -> usize {
    let usual = scores.len().saturating_sub(PRE_ROLL_BLOCKS);
    let mut begin = usual;
    let mut quiet = 0;
    let mut clean = true;
    for i in (0..scores.len()).rev() {
        let Some(score) = scores[i] else {
            return begin.max((i + 1).min(usual));
        };
        clean &= silent[i];
        if clean && i >= usual.saturating_sub(SOFT_START_LEAD_BLOCKS) {
            begin = begin.min(i);
        }
        if score >= SILENCE_PROBABILITY {
            quiet = 0;
            begin = begin.min(i.saturating_sub(REACH_LEAD_BLOCKS));
        } else {
            quiet += 1;
            if quiet >= pause {
                break;
            }
        }
    }
    begin
}

/// The only quiet deadline for a scored pause, in 10 ms capture blocks.
pub(crate) fn deadline(
    policy: &ConfirmPolicy,
    speech: u16,
    probability: f32,
) -> (&'static str, u16) {
    if probability >= policy.complete_probability {
        let blocks = if speech >= policy.least_speech_blocks {
            policy.commit_blocks
        } else {
            policy.fallback_blocks
        };
        ("model_complete", blocks)
    } else if probability < policy.incomplete_probability {
        ("model_incomplete", policy.incomplete_blocks)
    } else {
        ("model_uncertain", policy.uncertain_wait_blocks())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matched_playback_is_silent_and_overlap_survives() {
        let mut frame = ObservedAudio {
            samples: [32; 160],
            sequence: 1,
            captured_at_us: 10_000,
        };
        for heard in [Heard::Over, Heard::Clear] {
            assert_eq!(filter(&mut frame, Some(heard), 0.9), Some(0.9));
            assert_eq!(frame.samples, [32; 160]);
        }
        assert_eq!(filter(&mut frame, Some(Heard::Own), 0.9), None);
        assert_eq!(frame.samples, [0; 160]);
        assert_eq!(frame.sequence, 1);
    }

    #[test]
    fn duplex_service_has_no_second_wait() {
        let mut options = DirectedOptions {
            turn_taking: TurnTaking::Duplex,
            call_wait_blocks: Some(200),
            ..Default::default()
        };
        configure(&mut options);
        assert_eq!(options.call_wait_blocks, None);
        assert_eq!(options.end_silence_blocks, Some(60));
        assert_eq!(options.endpoint, Endpoint::SmartTurnFast);
    }

    #[test]
    fn a_pause_or_unknown_block_bounds_the_same_history() {
        let mut scores = VecDeque::from([Some(0.0); 160]);
        let silent = VecDeque::from([false; 160]);
        scores[45] = Some(0.9);
        scores[106] = Some(0.9);
        assert_eq!(start(&scores, &silent, 60), 86);
        scores[95] = None;
        assert_eq!(start(&scores, &silent, 60), 96);
    }
}
