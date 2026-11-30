//! Caller verification for the simple-call window (#9012). Only the explicit
//! opening and its accepted follow-ups contribute to the in-memory reference.
use crate::agent_asks::Since;
use crate::attention::Verdict;
use crate::same_voice::{LEAST_SAMPLES, MOST_SAMPLES, PRE_ROLL_SAMPLES, Printer, cosine};
use crate::second_provider::Heard;
use std::collections::VecDeque;

pub(in crate::second_provider) const HELD: &str =
    "the follow-up could not be verified as the caller's voice";
pub(super) const MODEL: &str = "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx";
// Below half a second there is too little voiced audio to score for this rule.
const MIN_CALLER_SAMPLES: usize = crate::same_voice::RATE / 2;
const WINDOW: u64 = crate::follows_on::WITHIN_US;
const CAPTURE: usize = crate::activity::MAX_UTTERANCE_BLOCKS as usize * lamp_audio::CAPTURE_SAMPLES;
const MAX_CAPTURE_US: u64 = crate::activity::MAX_UTTERANCE_BLOCKS as u64 * 10_000;

enum Evidence {
    Recording(Vec<i16>),
    Captured(Vec<i16>),
    Silent,
    Short,
    Pending(u64),
    Printed(Vec<f32>),
    Missing,
}

struct Line {
    request: u64,
    began: u64,
    retain_until: u64,
    samples: usize,
    evidence: Evidence,
    verdict: Option<bool>,
}

impl Line {
    fn submit(&mut self, printer: &mut Option<Box<dyn Printer>>, next_job: &mut u64) {
        if let Evidence::Captured(pcm) = &self.evidence {
            *next_job += 1;
            self.evidence = if printer.as_mut().is_some_and(|p| p.ask(*next_job, pcm)) {
                Evidence::Pending(*next_job)
            } else {
                Evidence::Missing
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VoiceMatch {
    Same,
    Different,
    Uncertain,
}

fn speaker_match(score: f32, shorter: usize) -> VoiceMatch {
    let same_from = if shorter < LEAST_SAMPLES {
        0.50
    } else if shorter < MOST_SAMPLES {
        0.45
    } else {
        0.55
    };
    if score >= same_from {
        VoiceMatch::Same
    } else if shorter < LEAST_SAMPLES && score >= 0.30 {
        VoiceMatch::Uncertain
    } else {
        VoiceMatch::Different
    }
}

struct Conversation {
    opening: u64,
    admitted: u64,
    answered: Option<u64>,
    until: u64,
    // Retain the reference while a verified request awaits its first sound.
    // Only actual playback advances the admission window.
    awaiting_playback_until: Option<u64>,
    other_since_answer: bool,
    short_opening: bool,
    // The sum of unit embeddings has the same direction as their mean.
    reference: Vec<f32>,
    longest: usize,
}

impl Conversation {
    fn covers(&self, line: &Line) -> bool {
        line.request > self.opening && line.began <= self.until
    }

    fn compare(&self, unit: &[f32], samples: usize) -> VoiceMatch {
        match cosine(&self.reference, unit) {
            Some(score) => speaker_match(score, samples.min(self.longest)),
            None if self.short_opening && samples < LEAST_SAMPLES => VoiceMatch::Uncertain,
            None => VoiceMatch::Different,
        }
    }

    // A different voice can have no transcript. Its acoustic evidence still
    // closes the short-reply exception for this answer.
    fn observe(&mut self, line: &Line) {
        if self.covers(line)
            && self
                .answered
                .is_some_and(|answered| line.request > answered)
        {
            self.other_since_answer |= match &line.evidence {
                Evidence::Printed(unit) => {
                    self.compare(unit, line.samples) == VoiceMatch::Different
                }
                Evidence::Missing => true,
                _ => false,
            };
        }
    }
}

// The lamp opened this exchange itself. There is no caller to print.
// Only a playback receipt for this announcement or one of its admitted
// replies may extend its ordinary simple-call window.
struct Announcement {
    request: u64,
    began: u64,
    admitted: u64,
    played_until: Option<u64>,
}

pub(super) struct CallerVoiceprint {
    printer: Option<Box<dyn Printer>>,
    next_job: u64,
    // The line currently heard and the preceding one that can still be judged.
    lines: VecDeque<Line>,
    conversation: Option<Conversation>,
    announcement: Option<Announcement>,
    since: Since,
}

impl CallerVoiceprint {
    pub(super) fn new(printer: Option<Box<dyn Printer>>) -> Self {
        Self {
            printer,
            next_job: 0,
            lines: VecDeque::new(),
            conversation: None,
            announcement: None,
            since: Since::now(),
        }
    }

    fn cancel_print(&mut self) {
        if let Some(printer) = &mut self.printer {
            printer.cancel();
        }
    }

    pub(super) fn clear(&mut self) {
        self.cancel_print();
        self.lines.clear();
        self.conversation = None;
        self.announcement = None;
        self.since = Since::now();
    }

    pub(super) fn lamp_spoke(&mut self, request: u64, began: u64) {
        if self
            .conversation
            .as_ref()
            .is_some_and(|call| call.admitted >= request)
            || self
                .announcement
                .as_ref()
                .is_some_and(|own| own.admitted >= request)
        {
            return;
        }
        self.clear();
        self.announcement = Some(Announcement {
            request,
            began,
            admitted: request,
            played_until: None,
        });
    }

    pub(super) fn maintain(&mut self, now: u64) {
        if self.since.forgotten() {
            self.clear();
        }
        self.lines.retain(|line| now <= line.retain_until);
        if self.conversation.as_ref().is_some_and(|call| {
            now > call.until
                && call.awaiting_playback_until.is_none_or(|end| now > end)
                && !self
                    .lines
                    .iter()
                    .any(|line| call.covers(line) && line.verdict.is_none())
        }) {
            let expired = self.conversation.take().expect("checked above");
            // Preserve a later, outside-window capture: it may be a fresh call.
            self.lines
                .retain(|line| line.request > expired.opening && !expired.covers(line));
            self.cancel_print();
        }
        while let Some((job, result)) = self.printer.as_mut().and_then(|printer| printer.answer()) {
            let Some(line) = self
                .lines
                .iter_mut()
                .find(|line| matches!(line.evidence, Evidence::Pending(id) if id == job))
            else {
                continue;
            };
            line.evidence = result
                .ok()
                .and_then(|print| {
                    crate::same_voice::mean_of_units(std::iter::once(print.as_slice()))
                })
                .map_or(Evidence::Missing, Evidence::Printed);
            if let Some(call) = &mut self.conversation {
                if call.opening == line.request {
                    if let Evidence::Printed(unit) = &line.evidence {
                        call.reference.clone_from(unit);
                        call.longest = line.samples;
                    }
                } else {
                    call.observe(line);
                }
            }
        }
    }

    pub(super) fn hear(&mut self, request: u64, heard: &Heard<'_>, now: u64) {
        match heard {
            Heard::Began { .. } | Heard::BeganOverTheWaitSound => {
                self.maintain(now);
                if self.lines.len() == 2
                    && let Some(mut old) = self.lines.pop_front()
                    && matches!(old.evidence, Evidence::Pending(_) | Evidence::Recording(_))
                    && let Some(call) = &mut self.conversation
                {
                    old.evidence = Evidence::Missing;
                    call.observe(&old);
                }
                self.lines.push_back(Line {
                    request,
                    began: now,
                    retain_until: now.saturating_add(MAX_CAPTURE_US + WINDOW),
                    samples: 0,
                    verdict: None,
                    evidence: if matches!(
                        heard,
                        Heard::Began {
                            over_the_lamps_voice: false
                        }
                    ) {
                        Evidence::Recording(Vec::new())
                    } else {
                        Evidence::Missing
                    },
                });
            }
            Heard::Samples(samples) => {
                let Some(line) = self.lines.back_mut().filter(|line| line.request == request)
                else {
                    return;
                };
                if let Evidence::Recording(pcm) = &mut line.evidence {
                    if samples.len() <= (CAPTURE + PRE_ROLL_SAMPLES).saturating_sub(pcm.len()) {
                        pcm.extend_from_slice(samples);
                    } else {
                        line.evidence = Evidence::Missing;
                    }
                }
            }
            Heard::Ended => {
                self.maintain(now);
                let Some(line) = self.lines.back_mut().filter(|line| line.request == request)
                else {
                    return;
                };
                line.retain_until = now.saturating_add(WINDOW);
                if let Evidence::Recording(pcm) = &line.evidence {
                    let speech = speech_span(pcm);
                    line.samples = speech.len();
                    line.evidence = if speech.is_empty() {
                        Evidence::Silent
                    } else if speech.len() < MIN_CALLER_SAMPLES {
                        Evidence::Short
                    } else {
                        Evidence::Captured(speech.to_vec())
                    };
                }
                if let Some(call) = &mut self.conversation
                    && call.covers(line)
                {
                    line.submit(&mut self.printer, &mut self.next_job);
                    call.observe(line);
                }
            }
        }
    }

    pub(super) fn pending(&mut self, request: u64, began: u64, now: u64) -> bool {
        self.maintain(now);
        if let Some(line) = self.lines.iter_mut().find(|line| line.request == request)
            && began != 0
        {
            line.began = began;
            if self
                .conversation
                .as_ref()
                .is_some_and(|call| call.covers(line))
            {
                line.submit(&mut self.printer, &mut self.next_job);
            }
        }
        self.conversation.as_ref().is_some_and(|call| {
            self.lines.iter().any(|line| {
                (line.request == call.opening || (line.request <= request && call.covers(line)))
                    && matches!(line.evidence, Evidence::Pending(_))
            })
        })
    }

    pub(super) fn said(&mut self, request: u64, until: u64) {
        if let Some(own) = self
            .announcement
            .as_mut()
            .filter(|own| own.admitted == request && until >= own.began)
        {
            own.played_until = own.played_until.max(Some(until));
        }
        if let Some(call) = self
            .conversation
            .as_mut()
            .filter(|call| call.admitted == request)
        {
            let end = until.saturating_add(WINDOW);
            if call.answered == Some(request) {
                call.until = call.until.max(end);
            } else {
                call.answered = Some(request);
                call.other_since_answer = false;
                call.until = end;
            }
            call.awaiting_playback_until = None;
        }
    }

    pub(super) fn went_quiet(&mut self, now: u64) {
        if let Some(own) = &mut self.announcement {
            own.played_until = own.played_until.map(|until| until.min(now));
        }
        if let Some(call) = self.conversation.as_mut()
            && call.answered.is_some()
        {
            call.until = call.until.min(now.saturating_add(WINDOW));
        }
    }

    pub(super) fn judge(&mut self, request: u64, began: u64, verdict: Verdict) -> Verdict {
        let now = super::monotonic_us();
        self.maintain(now);
        let waiting = now.max(began).saturating_add(MAX_CAPTURE_US);
        if matches!(verdict, Verdict::Play(super::SIMPLE_CALLED)) {
            if self
                .announcement
                .as_ref()
                .is_some_and(|own| request <= own.request || request < own.admitted)
            {
                return Verdict::Hold(HELD);
            }
            self.announcement = None;
            if let Some(old) = &self.conversation {
                if old.opening > request {
                    return Verdict::Hold(HELD);
                }
                if old.opening == request {
                    return verdict;
                }
                // This explicit call may already be printing as an ordinary
                // line in the old window. Only that job belongs to both sides.
                if !self.lines.iter().any(|line| {
                    line.request == request && matches!(line.evidence, Evidence::Pending(_))
                }) {
                    self.cancel_print();
                }
                self.lines.retain(|line| line.request >= request);
            }
            let mut call = Conversation {
                opening: request,
                admitted: request,
                answered: None,
                other_since_answer: false,
                until: now
                    .max(began)
                    .saturating_add(super::CALL_CARRIES_FOR.as_micros() as u64),
                awaiting_playback_until: Some(waiting),
                reference: Vec::new(),
                longest: 0,
                short_opening: false,
            };
            if let Some(line) = self.lines.iter_mut().find(|line| line.request == request) {
                // Outside a conversation the model only runs after the rule hears a call.
                line.submit(&mut self.printer, &mut self.next_job);
                call.short_opening =
                    matches!(line.evidence, Evidence::Short) && self.printer.is_some();
                if let Evidence::Printed(unit) = &line.evidence {
                    call.reference.clone_from(unit);
                    call.longest = line.samples;
                }
                line.verdict = Some(true);
            }
            self.conversation = Some(call);
            return verdict;
        }
        if !matches!(
            verdict,
            Verdict::Play(super::SIMPLE_GOING_ON | super::SIMPLE_AFTER_THE_CALL)
        ) {
            if let Some(line) = self.lines.iter_mut().find(|line| line.request == request)
                && matches!(line.evidence, Evidence::Captured(_))
            {
                line.evidence = Evidence::Missing;
            }
            return verdict;
        }
        if let Some(own) = &mut self.announcement
            && matches!(verdict, Verdict::Play(super::SIMPLE_GOING_ON))
            && request > own.request
            && request >= own.admitted
            && began >= own.began
            && crate::follows_on::due(true, false, own.played_until, began)
        {
            own.admitted = request;
            if let Some(line) = self.lines.iter_mut().find(|line| line.request == request) {
                line.evidence = Evidence::Missing;
                line.verdict = Some(true);
            }
            return verdict;
        }
        let Some(call) = self
            .conversation
            .as_mut()
            .filter(|call| request >= call.opening && began <= call.until)
        else {
            return Verdict::Hold(HELD);
        };
        let unresolved = self.lines.iter().any(|line| {
            line.request < request
                && call.covers(line)
                && matches!(line.evidence, Evidence::Recording(_) | Evidence::Pending(_))
        });
        let Some(line) = self.lines.iter_mut().find(|line| line.request == request) else {
            call.other_since_answer = true;
            return Verdict::Hold(HELD);
        };
        if let Some(allowed) = line.verdict {
            return if allowed {
                verdict
            } else {
                Verdict::Hold(HELD)
            };
        }
        let short_reply = line.samples < LEAST_SAMPLES
            && call.answered.is_some()
            && !call.other_since_answer
            && !unresolved
            && (call.short_opening || !call.reference.is_empty());
        let allowed = match &line.evidence {
            Evidence::Short => short_reply,
            Evidence::Printed(unit) => match call.compare(unit, line.samples) {
                VoiceMatch::Same => {
                    for (total, value) in call.reference.iter_mut().zip(unit) {
                        *total += value;
                    }
                    call.longest = call.longest.max(line.samples);
                    true
                }
                VoiceMatch::Uncertain => short_reply,
                VoiceMatch::Different => false,
            },
            _ => false,
        };
        line.verdict = Some(allowed);
        if allowed {
            call.admitted = call.admitted.max(request);
            call.awaiting_playback_until = Some(waiting);
            verdict
        } else {
            call.other_since_answer = true;
            Verdict::Hold(HELD)
        }
    }
}

impl Drop for CallerVoiceprint {
    fn drop(&mut self) {
        self.cancel_print();
    }
}

/// The detector includes 300 ms of pre-roll and endpoint silence. Use the
/// median energy of the pre-roll as the room floor; trim edge frames until
/// they rise 6 dB above it, keeping all interior speech and pauses.
fn speech_span(pcm: &[i16]) -> &[i16] {
    let Some(speech) = pcm.get(PRE_ROLL_SAMPLES..) else {
        return &[];
    };
    let block = lamp_audio::CAPTURE_SAMPLES;
    let power = |frame: &[i16]| {
        frame.iter().map(|&s| i64::from(s).pow(2)).sum::<i64>() / frame.len() as i64
    };
    let mut floor: Vec<i64> = pcm[..PRE_ROLL_SAMPLES].chunks(block).map(power).collect();
    let middle = floor.len() / 2;
    let threshold = *floor.select_nth_unstable(middle).1 * 4;
    let active = |frame: &[i16]| power(frame) > threshold;
    let Some(first) = speech.chunks(block).position(active) else {
        return &[];
    };
    let last = speech
        .chunks(block)
        .rposition(active)
        .expect("the first active frame");
    // The VAD needs several active blocks to start. Recover speech already
    // underway at the end of its pre-roll without including an earlier noise.
    let lead = if first == 0 {
        pcm[..PRE_ROLL_SAMPLES]
            .rchunks_exact(block)
            .take_while(|frame| active(frame))
            .count()
            * block
    } else {
        0
    };
    let start = PRE_ROLL_SAMPLES + first * block - lead;
    let end = PRE_ROLL_SAMPLES + ((last + 1) * block).min(speech.len());
    &pcm[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn follow_up_voiceprint_short_score_edges() {
        let short = LEAST_SAMPLES - 1;
        assert_eq!(speaker_match(0.299, short), VoiceMatch::Different);
        assert_eq!(speaker_match(0.30, short), VoiceMatch::Uncertain);
        assert_eq!(speaker_match(0.499, short), VoiceMatch::Uncertain);
        assert_eq!(speaker_match(0.50, short), VoiceMatch::Same);
        assert_eq!(speaker_match(0.449, LEAST_SAMPLES), VoiceMatch::Different);
        assert_eq!(speaker_match(0.45, LEAST_SAMPLES), VoiceMatch::Same);
        assert_eq!(speaker_match(0.549, MOST_SAMPLES), VoiceMatch::Different);
        assert_eq!(speaker_match(0.55, MOST_SAMPLES), VoiceMatch::Same);
    }

    #[derive(Default)]
    struct Work {
        jobs: Vec<(u64, usize, i16, i16)>,
        replies: VecDeque<(u64, Result<Vec<f32>, String>)>,
    }
    struct Delayed(Arc<Mutex<Work>>);

    impl Printer for Delayed {
        fn ask(&mut self, job: u64, speech: &[i16]) -> bool {
            self.0.lock().unwrap().jobs.push((
                job,
                speech.len(),
                speech[0],
                speech[speech.len() - 1],
            ));
            true
        }
        fn answer(&mut self) -> Option<(u64, Result<Vec<f32>, String>)> {
            self.0.lock().unwrap().replies.pop_front()
        }
    }

    fn line(caller: &mut CallerVoiceprint, id: u64, now: u64) {
        let mut pcm = vec![30; PRE_ROLL_SAMPLES + 1600];
        pcm.extend(vec![1000; MOST_SAMPLES]);
        pcm.extend(vec![2000; LEAST_SAMPLES]);
        pcm.extend([30; 1600]);
        caller.hear(
            id,
            &Heard::Began {
                over_the_lamps_voice: false,
            },
            now,
        );
        caller.hear(id, &Heard::Samples(&pcm), now);
        caller.hear(id, &Heard::Ended, now);
    }

    #[test]
    fn follow_up_voiceprint_keeps_speech_that_started_in_the_vad_preroll() {
        let block = lamp_audio::CAPTURE_SAMPLES;
        let mut pcm = vec![12; PRE_ROLL_SAMPLES - 2 * block];
        pcm[..block].fill(2000); // An isolated transient before the call.
        pcm.extend(vec![1300; 2 * block]);
        pcm.extend(vec![1800; MOST_SAMPLES]);
        pcm.extend([12; 1600]);
        let speech = speech_span(&pcm);
        assert_eq!(speech.len(), 2 * block + MOST_SAMPLES);
        assert_eq!((speech[0], speech[speech.len() - 1]), (1300, 1800));
    }

    #[test]
    fn follow_up_voiceprint_prints_only_the_call_and_ignores_jobs_from_before_erase() {
        let _one = crate::provider_worker::tests::one_thread();
        let work = Arc::new(Mutex::new(Work::default()));
        let mut caller = CallerVoiceprint::new(Some(Box::new(Delayed(work.clone()))));
        let now = super::super::monotonic_us();
        let called = Verdict::Play(super::super::SIMPLE_CALLED);
        line(&mut caller, 1, now);
        caller.judge(1, now, Verdict::Hold(crate::second_provider::SIMPLE_HELD));
        assert!(work.lock().unwrap().jobs.is_empty());
        line(&mut caller, 2, now);
        caller.judge(2, now, called);
        let (old, n, first, last) = work.lock().unwrap().jobs[0];
        assert_eq!((n, first, last), (MOST_SAMPLES + LEAST_SAMPLES, 1000, 2000));
        crate::agent_asks::forget();
        caller.maintain(now);
        assert!(caller.conversation.is_none() && caller.lines.is_empty());
        line(&mut caller, 2, now);
        caller.judge(2, now, called);
        let fresh = work.lock().unwrap().jobs[1].0;
        assert_ne!(old, fresh);
        work.lock()
            .unwrap()
            .replies
            .push_back((old, Ok(vec![1., 0.])));
        assert!(caller.pending(2, now, now));
        assert!(caller.conversation.as_ref().unwrap().reference.is_empty());
        work.lock()
            .unwrap()
            .replies
            .push_back((fresh, Ok(vec![0., 3.])));
        assert!(!caller.pending(2, now, now));
        assert_eq!(caller.conversation.as_ref().unwrap().reference, [0., 1.]);
        caller.said(2, now);
        caller.maintain(now + WINDOW + 1);
        assert!(caller.conversation.is_none() && caller.lines.is_empty());
    }
}

#[cfg(test)]
#[path = "caller_voiceprint_lifetime_tests.rs"]
mod lifetime_tests;
