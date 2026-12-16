//! A line's speech as the coordinator's own detector heard it, told once at
//! the line's confirming moment: the anchored check's coordinator side,
//! record-only (#9697; Core Loop's part 2 in c7628607902; the PM's piece 2).
//!
//! The second route's anchored shadow (#10294) says, per hearing, when a
//! check anchored on the hearing alone would have ruled, `saved_ms` before
//! the line's own ruling. Whether answering then would have been good
//! depends on what the room did after it, and only the coordinator hears
//! that: its detector's speech blocks, and the confirming moment at which
//! the lamp is sure the person has finished (`early_end.rs`: "its own end
//! of speech, the confirming moment, is still what lets the answer be
//! played"). So at that moment it tells the line's speech as spans, each
//! in ms before the moment, numbers only. Offline, with the anchored
//! ruling's time, they give:
//! - when the question went on to after the anchored ruling (the first
//!   pause after it);
//! - how many seconds of speech an answer at the anchored ruling would
//!   have been said over (the kit's "spoke over a person");
//! - how much sooner the answer could have begun.
//!
//! Nothing a person hears changes, and no switch is read: one journal line
//! per line, and its trace record.
use std::collections::VecDeque;

/// One microphone block.
const BLOCK_US: u64 = lamp_audio::BLOCK_MS as u64 * 1_000;
/// Speech blocks closer than this are one span: a word's own gaps, not a
/// pause anyone would answer in.
pub(super) const JOIN_GAP_US: u64 = 250_000;
/// Spans kept for one line, the newest; older ones are counted, not kept.
pub(super) const MAX_SPANS: usize = 24;
/// How far back a line's speech is kept: the second route's line bound.
pub(super) const KEPT_US: u64 = 30_000_000;

/// The speech spans of the line under way, by the detector's blocks.
#[derive(Debug, Default)]
pub(super) struct LineSpeech {
    /// (start, end) in the coordinator's monotonic microseconds, oldest
    /// first.
    spans: VecDeque<(u64, u64)>,
    /// Spans let go for the bounds.
    dropped: u32,
}

impl LineSpeech {
    /// A block the detector called speech, read completed at `end_us`.
    pub(super) fn speech(&mut self, end_us: u64) {
        let start = end_us.saturating_sub(BLOCK_US);
        match self.spans.back_mut() {
            Some((_, end)) if start <= end.saturating_add(JOIN_GAP_US) => {
                *end = (*end).max(end_us);
            }
            _ => self.spans.push_back((start, end_us)),
        }
        while self.spans.len() > MAX_SPANS
            || self
                .spans
                .front()
                .is_some_and(|(_, end)| end_us.saturating_sub(*end) > KEPT_US)
        {
            self.spans.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    /// The line is over (confirmed, or thrown out): nothing of it is kept.
    pub(super) fn clear(&mut self) {
        self.spans.clear();
        self.dropped = 0;
    }

    /// Each span as (ms before `confirmed_us` it began, ms before it ended),
    /// oldest first, and the speech in all, in ms.
    pub(super) fn before(&self, confirmed_us: u64) -> (Vec<(u64, u64)>, u64) {
        let ms = |us: u64| confirmed_us.saturating_sub(us) / 1_000;
        let spans: Vec<(u64, u64)> = self
            .spans
            .iter()
            .map(|(start, end)| (ms(*start), ms(*end)))
            .collect();
        let speech_ms = self
            .spans
            .iter()
            .map(|(start, end)| end.saturating_sub(*start))
            .sum::<u64>()
            / 1_000;
        (spans, speech_ms)
    }

    /// The journal line for request `turn` at its confirming moment, or
    /// `None` when the detector called nothing of it speech.
    pub(super) fn told(
        &self,
        turn: u64,
        confirmed_us: u64,
        end_sent_early: bool,
    ) -> Option<String> {
        if self.spans.is_empty() {
            return None;
        }
        let (spans, speech_ms) = self.before(confirmed_us);
        let spans = spans
            .iter()
            .map(|(began, ended)| format!("{began}-{ended}"))
            .collect::<Vec<_>>()
            .join(",");
        Some(format!(
            "lamp-voice: request {turn}: its line's speech at the confirming moment: spans_ms_before={spans} speech_ms={speech_ms} dropped={} end_sent_early={end_sent_early} at_us={confirmed_us} (shadow, #9697)",
            self.dropped
        ))
    }

    /// The same as a trace record.
    pub(super) fn record(
        &self,
        turn: u64,
        confirmed_us: u64,
        end_sent_early: bool,
    ) -> serde_json::Value {
        let (spans, speech_ms) = self.before(confirmed_us);
        serde_json::json!({"kind":"line_speech_shadow","turn":turn,"at_us":confirmed_us,
            "spans_ms_before":spans,"speech_ms":speech_ms,"dropped":self.dropped,
            "end_sent_early":end_sent_early})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Speech blocks from `from_ms` to `to_ms` (block ends), every 10 ms.
    fn say(line: &mut LineSpeech, from_ms: u64, to_ms: u64) {
        let mut at = from_ms;
        while at <= to_ms {
            line.speech(at * 1_000);
            at += lamp_audio::BLOCK_MS as u64;
        }
    }

    #[test]
    fn a_line_is_told_as_its_spans_before_the_confirming_moment() {
        let mut line = LineSpeech::default();
        // "Hey Lamp" with a 190 ms gap inside it (one span), a 590 ms
        // pause, the question, then the room going on after a 390 ms pause.
        say(&mut line, 1_010, 1_300);
        say(&mut line, 1_500, 1_800);
        say(&mut line, 2_400, 4_000);
        say(&mut line, 4_400, 9_000);
        let told = line.told(7, 9_600_000, false).unwrap();
        assert_eq!(
            told,
            "lamp-voice: request 7: its line's speech at the confirming moment: spans_ms_before=8600-7800,7210-5600,5210-600 speech_ms=7020 dropped=0 end_sent_early=false at_us=9600000 (shadow, #9697)"
        );
        let record = line.record(7, 9_600_000, false);
        assert_eq!(
            record["spans_ms_before"],
            serde_json::json!([[8600, 7800], [7210, 5600], [5210, 600]])
        );
        assert_eq!(record["speech_ms"], 7020);
    }

    #[test]
    fn a_pause_of_the_join_gap_or_less_is_inside_a_span_and_a_longer_one_is_not() {
        let mut line = LineSpeech::default();
        say(&mut line, 10, 100);
        // The next block starts JOIN_GAP_US after the last ended: joined.
        say(&mut line, 100 + JOIN_GAP_US / 1_000 + 10, 500);
        assert_eq!(line.before(500_000).0, vec![(500, 0)]);
        // One block past the gap: a new span.
        say(&mut line, 500 + JOIN_GAP_US / 1_000 + 20, 900);
        assert_eq!(line.before(900_000).0.len(), 2);
    }

    #[test]
    fn spans_are_bounded_by_count_and_age_and_the_dropped_are_counted() {
        let mut line = LineSpeech::default();
        for i in 0..(MAX_SPANS as u64 + 5) {
            say(&mut line, i * 1_000 + 10, i * 1_000 + 100);
        }
        assert_eq!(line.before(0).0.len(), MAX_SPANS);
        assert_eq!(line.dropped, 5);
        // Speech 31 s later lets go of all that ended over 30 s before it.
        say(&mut line, 60_010, 60_100);
        let (spans, _) = line.before(60_100_000);
        assert!(spans.iter().all(|(_, ended)| *ended <= KEPT_US / 1_000));
        assert!(
            line.told(1, 60_100_000, true)
                .unwrap()
                .contains("end_sent_early=true")
        );
    }

    #[test]
    fn nothing_called_speech_tells_nothing_and_a_cleared_line_starts_over() {
        let mut line = LineSpeech::default();
        assert_eq!(line.told(3, 1_000_000, false), None);
        say(&mut line, 10, 200);
        line.clear();
        assert_eq!(line.told(3, 1_000_000, false), None);
        assert_eq!(line.dropped, 0);
    }
}
