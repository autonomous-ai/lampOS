//! Content-free observations about the last answer (#9147). This observes
//! the existing admission rule; it never admits speech or changes an answer.
//! The hot path retains only numeric identities and fixed kinds. One bounded
//! queue moves bus I/O off the voice reactor, with no retry or persistence.
use lamp_bus::Bus;
use lamp_msgs::{Feedback, FeedbackKind, FeedbackSource, FeedbackTarget};
use lamp_turn_owner::BootId;
use std::{
    io,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
};

pub(crate) const ENVIRONMENT: &str = "LAMP_FEEDBACK_GIVEN";
const QUEUE: usize = 64;
const WITHIN_US: u64 = crate::follows_on::WITHIN_US;

worker_global! {
    fn forget_generation() -> OnceLock<Arc<AtomicU64>> = OnceLock::new();
}

/// No allocation or lock, and nothing initialized while the switch is off.
/// A forget invalidates both the answer context and observations queued before it.
pub(crate) fn forget() {
    if let Some(generation) = forget_generation().get() {
        generation.fetch_add(1, Ordering::SeqCst);
    }
}

/// A snapshot at this utterance's start, before asynchronous speech to text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Candidate {
    request: u64,
    started_us: u64,
    until_us: u64,
    epoch: u64,
    forget: u64,
}

#[derive(Default)]
struct State {
    privacy: Option<(bool, u64, bool, u64)>,
    active: u64,
    newest: u64,
    floor: u64,
    last: Option<Candidate>,
    forget: u64,
    emitted: u64,
}

struct Shared {
    state: Mutex<State>,
    allowed: AtomicBool,
    epoch: AtomicU64,
    forget: Arc<AtomicU64>,
    dropped: AtomicU64,
}

#[derive(Clone, Copy)]
struct Observation {
    target: Candidate,
    kind: FeedbackKind,
    at_us: u64,
}

/// One observer per second-route worker. Off: no publisher, queue or thread.
#[derive(Clone)]
pub(crate) struct Observer {
    shared: Arc<Shared>,
    to: SyncSender<Observation>,
}

impl Observer {
    pub(crate) fn start(
        value: Option<&str>,
        root: Option<&Path>,
        coordinator: BootId,
        only_voice: bool,
    ) -> io::Result<Option<Self>> {
        let Some(root) = root.filter(|_| value == Some("on") && only_voice) else {
            return Ok(None);
        };
        // Startup, never the first correction's path. Bus failure disables
        // this optional observation and does not take down healthy voice.
        let bus = Bus::new(root)?;
        let mut publisher =
            bus.publisher_declared(Feedback::TOPIC, &Feedback::declaration(), "voice")?;
        let forget = forget_generation()
            .get_or_init(|| Arc::new(AtomicU64::new(0)))
            .clone();
        let (observer, observations) = Self::queue(forget);
        let shared = observer.shared.clone();
        let coordinator_boot: String = coordinator
            .bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        std::thread::Builder::new()
            .name("voice-feedback".into())
            .spawn(move || {
                for observation in observations {
                    if !shared.valid(observation.target) {
                        shared.drop_one();
                        continue;
                    }
                    let feedback = Feedback {
                        kind: observation.kind,
                        source: FeedbackSource::Voice,
                        target: FeedbackTarget::Request {
                            coordinator_boot: coordinator_boot.clone(),
                            request_id: observation.target.request,
                        },
                    };
                    if publisher
                        .publish_json(observation.at_us, &feedback)
                        .is_err()
                    {
                        shared.drop_one();
                    }
                }
            })?;
        Ok(Some(observer))
    }

    fn queue(forget: Arc<AtomicU64>) -> (Self, Receiver<Observation>) {
        let (to, from) = mpsc::sync_channel(QUEUE);
        let seen = forget.load(Ordering::SeqCst);
        (
            Self {
                shared: Arc::new(Shared {
                    state: Mutex::new(State {
                        forget: seen,
                        ..State::default()
                    }),
                    allowed: AtomicBool::new(false),
                    epoch: AtomicU64::new(0),
                    forget,
                    dropped: AtomicU64::new(0),
                }),
                to,
            },
            from,
        )
    }

    // Never wait for a lock held by another task. All guarded work is small
    // bookkeeping; the publishing worker does not take this mutex.
    fn state(&self) -> Option<MutexGuard<'_, State>> {
        let Ok(mut state) = self.shared.state.try_lock() else {
            self.shared.drop_one();
            return None;
        };
        let generation = self.shared.forget.load(Ordering::SeqCst);
        if state.forget != generation {
            state.forget = generation;
            state.last = None;
            state.floor = state.floor.max(state.active);
        }
        Some(state)
    }

    pub(crate) fn privacy(&self, now: (bool, u64, bool, u64)) {
        // Close first, even if a contended state cannot be updated this tick.
        if !(now.0 && now.2) {
            self.shared.allowed.store(false, Ordering::SeqCst);
        }
        let Some(mut state) = self.state() else {
            return;
        };
        if state.privacy != Some(now) {
            self.shared.epoch.fetch_add(1, Ordering::SeqCst);
            state.last = None;
            state.floor = state.floor.max(state.active);
            state.privacy = Some(now);
        }
        self.shared.allowed.store(now.0 && now.2, Ordering::SeqCst);
    }

    pub(crate) fn begin(&self, request: u64) {
        if let Some(mut state) = self.state()
            && request > state.newest
        {
            state.newest = request;
            state.active = request;
        }
    }

    pub(crate) fn retire(&self, through: u64) {
        if let Some(mut state) = self.state()
            && state.active <= through
        {
            state.active = 0;
        }
    }

    /// At the audio enqueue boundary, never for a wait sound or a transcript.
    /// This proves queued answer audio, not physical playback on a lamp.
    pub(crate) fn answered(&self, request: u64, now_us: u64, until_us: u64) {
        let Some(mut state) = self.state() else {
            return;
        };
        if !self.shared.allowed.load(Ordering::SeqCst)
            || request == 0
            || request <= state.floor
            || state.active != request
            || now_us == 0
            || until_us < now_us
        {
            return;
        }
        let started_us = state
            .last
            .filter(|last| last.request == request)
            .map_or(now_us, |last| last.started_us);
        state.last = Some(Candidate {
            request,
            started_us,
            until_us,
            epoch: self.shared.epoch.load(Ordering::SeqCst),
            forget: state.forget,
        });
    }

    /// Discard unplayed queued duration; a cut cannot extend the reply window.
    pub(crate) fn cut(&self, now_us: u64) {
        if let Some(mut state) = self.state()
            && let Some(last) = &mut state.last
        {
            last.until_us = last.until_us.min(now_us);
        }
    }

    /// A hand stop is not spoken feedback, and leaves no target to judge.
    pub(crate) fn stopped(&self) {
        self.shared.epoch.fetch_add(1, Ordering::SeqCst);
        if let Some(mut state) = self.state() {
            state.last = None;
            state.floor = state.floor.max(state.active.saturating_sub(1));
        }
    }

    pub(crate) fn candidate(&self, request: u64) -> Option<Candidate> {
        let state = self.state()?;
        state
            .last
            .filter(|last| last.request < request && self.shared.valid(*last))
    }

    /// Called only for original final words after existing echo/admission
    /// checks. The input's audio start, not STT completion, dates the judgement.
    pub(crate) fn given(
        &self,
        request: u64,
        candidate: Option<Candidate>,
        kind: Option<FeedbackKind>,
        began_us: u64,
        at_us: u64,
    ) {
        let (Some(target), Some(kind)) = (candidate, kind) else {
            return;
        };
        let Some(mut state) = self.state() else {
            return;
        };
        if state.active != request
            || state.emitted >= request
            || target.request >= request
            || !self.shared.valid(target)
            || began_us < target.started_us
            || began_us > target.until_us.saturating_add(WITHIN_US)
            || began_us == 0
            || at_us < began_us
        {
            return;
        }
        state.emitted = request;
        if self
            .to
            .try_send(Observation {
                target,
                kind,
                at_us,
            })
            .is_err()
        {
            self.shared.drop_one();
        }
    }
}

impl Shared {
    fn valid(&self, target: Candidate) -> bool {
        self.allowed.load(Ordering::SeqCst)
            && self.epoch.load(Ordering::SeqCst) == target.epoch
            && self.forget.load(Ordering::SeqCst) == target.forget
    }

    fn drop_one(&self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// Deliberately narrow English phrases. Read at most 192 bytes; never copy
/// a correction's private suffix. Negation, quotation and incidental uses
/// of these words are not classified. This is not a sentiment model.
pub(crate) fn classify(text: &str) -> Option<FeedbackKind> {
    let mut end = text.len().min(192);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &text[..end];
    if prefix.trim_start().starts_with(['\'', '"', '‘', '“']) {
        return None;
    }
    let mut words = prefix.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’');
    let mut next = || words.find(|word| !word.is_empty());
    let first = next()?;
    // Only a leading direct call may be omitted; no substring matching.
    let first = if first.eq_ignore_ascii_case("hey") {
        if !next()?.eq_ignore_ascii_case("lamp") {
            return None;
        }
        next()?
    } else {
        first
    };
    if first.eq_ignore_ascii_case("no")
        && next().is_some_and(|w| w.eq_ignore_ascii_case("i"))
        && next().is_some_and(|w| w.eq_ignore_ascii_case("meant"))
    {
        return Some(FeedbackKind::Correction);
    }
    if (first.eq_ignore_ascii_case("that's") || first.eq_ignore_ascii_case("that’s"))
        && next().is_some_and(|w| w.eq_ignore_ascii_case("wrong"))
    {
        return Some(FeedbackKind::Correction);
    }
    // Stop has to be a complete short request, never a truncated long line.
    let direct_stop = first.eq_ignore_ascii_case("stop")
        || first.eq_ignore_ascii_case("enough")
        || (first.eq_ignore_ascii_case("never")
            && next().is_some_and(|w| w.eq_ignore_ascii_case("mind")));
    if text.len() <= 192 && direct_stop && crate::spoken_stop::is_stop_request(text) {
        return Some(FeedbackKind::Stop);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn ready() -> (Observer, Receiver<Observation>) {
        let pair = Observer::queue(Arc::new(AtomicU64::new(0)));
        pair.0.privacy((true, 1, true, 1));
        pair.0.begin(41);
        pair.0.answered(41, 1_000_000, 2_000_000);
        pair
    }

    #[test]
    fn only_direct_fixed_phrases_are_feedback() {
        for words in [
            "No, I meant tomorrow.",
            "no i meant PRIVATE",
            "Hey Lamp, no, I meant red.",
            "That's wrong.",
            "That’s wrong!",
            "HEY LAMP that's wrong",
        ] {
            assert_eq!(classify(words), Some(FeedbackKind::Correction), "{words}");
        }
        for words in [
            "Stop.",
            "Hey Lamp, stop!",
            "Stop telling the story.",
            "Never mind.",
        ] {
            assert_eq!(classify(words), Some(FeedbackKind::Stop), "{words}");
        }
        for words in [
            "",
            "Yes",
            "That's right.",
            "Don't stop.",
            "I said that's wrong.",
            "\"That's wrong\" is a phrase.",
            "‘no I meant’",
            "No, I mean later.",
            "How do I stop the bus?",
            "The bus stop is here.",
            "That is wrong.",
            "No I meantness.",
        ] {
            assert_eq!(classify(words), None, "{words}");
        }
        let long = format!("No, I meant {}", "private suffix ".repeat(10_000));
        assert_eq!(classify(&long), Some(FeedbackKind::Correction));
        assert_eq!(classify(&format!("{}stop", " ".repeat(10_000))), None);
        assert_eq!(classify(&"é".repeat(500)), None);
    }

    #[test]
    fn it_targets_the_previous_actual_answer_once_not_the_feedback_request() {
        let (out, from) = ready();
        out.begin(99);
        let candidate = out.candidate(99);
        for _ in 0..3 {
            out.given(
                99,
                candidate,
                classify("That's wrong."),
                3_000_000,
                4_000_000,
            );
        }
        let observed = from.try_recv().unwrap();
        assert_eq!(observed.target.request, 41);
        assert_eq!(observed.kind, FeedbackKind::Correction);
        assert!(from.try_recv().is_err());
    }

    #[test]
    fn missing_expired_self_old_and_preanswer_inputs_have_no_target() {
        for (request, began, now) in [
            (41, 3_000_000, 4_000_000),
            (99, 0, 4_000_000),
            (99, 999_999, 4_000_000),
            (99, 22_000_001, 23_000_000),
            (99, 3_000_000, 2_000_000),
        ] {
            let (out, from) = ready();
            out.begin(request);
            out.given(
                request,
                out.candidate(request),
                Some(FeedbackKind::Correction),
                began,
                now,
            );
            assert!(from.try_recv().is_err(), "{request}/{began}");
        }
        let (out, from) = ready();
        out.begin(99);
        let candidate = out.candidate(99);
        out.begin(100);
        out.given(
            99,
            candidate,
            Some(FeedbackKind::Stop),
            3_000_000,
            4_000_000,
        );
        out.given(100, None, Some(FeedbackKind::Stop), 3_000_000, 4_000_000);
        assert!(from.try_recv().is_err());
    }

    #[test]
    fn boundary_and_delayed_stt_use_the_original_audio_start() {
        let (out, from) = ready();
        out.begin(99);
        out.given(
            99,
            out.candidate(99),
            Some(FeedbackKind::Correction),
            22_000_000,
            80_000_000,
        );
        assert_eq!(from.try_recv().unwrap().target.request, 41);
    }

    #[test]
    fn a_cut_never_counts_the_unsounded_rest_as_reply_time() {
        let (out, from) = ready();
        out.answered(41, 2_000_000, 80_000_000);
        out.cut(3_000_000);
        out.begin(99);
        let target = out.candidate(99);
        out.given(
            99,
            target,
            Some(FeedbackKind::Correction),
            23_000_001,
            24_000_000,
        );
        assert!(from.try_recv().is_err());
        out.given(
            99,
            target,
            Some(FeedbackKind::Correction),
            23_000_000,
            24_000_000,
        );
        assert_eq!(from.try_recv().unwrap().target.until_us, 3_000_000);
    }

    #[test]
    fn privacy_forget_and_hand_stop_invalidate_context_and_queued_observations() {
        for change in 0..4 {
            let (out, from) = ready();
            out.begin(99);
            let target = out.candidate(99).unwrap();
            out.given(
                99,
                Some(target),
                Some(FeedbackKind::Stop),
                3_000_000,
                4_000_000,
            );
            match change {
                0 => {
                    out.privacy((false, 2, false, 2));
                    out.privacy((true, 3, true, 3));
                }
                1 => out.privacy((true, 2, true, 1)),
                2 => {
                    out.shared.forget.fetch_add(1, Ordering::SeqCst);
                }
                _ => out.stopped(),
            }
            assert!(!out.shared.valid(from.try_recv().unwrap().target));
            assert!(out.candidate(100).is_none());
            out.answered(41, 5_000_000, 6_000_000);
            assert!(
                out.candidate(100).is_none(),
                "late old audio cannot restore forgotten context"
            );
            out.begin(100);
            out.answered(100, 5_000_000, 6_000_000);
            assert!(
                out.candidate(101).is_some(),
                "a new answer creates new context"
            );
        }
    }

    #[test]
    fn retire_rejects_late_words_but_completion_keeps_the_last_answer() {
        let (out, from) = ready();
        out.retire(41);
        out.begin(99);
        let target = out.candidate(99);
        assert!(target.is_some());
        out.retire(99);
        out.given(99, target, Some(FeedbackKind::Stop), 3_000_000, 4_000_000);
        assert!(from.try_recv().is_err());
    }

    #[test]
    fn a_stalled_publisher_and_a_contended_state_never_block_the_caller() {
        let (out, from) = ready();
        for request in 42..(42 + QUEUE as u64 + 5) {
            out.begin(request);
            out.given(
                request,
                out.candidate(request),
                Some(FeedbackKind::Correction),
                3_000_000,
                4_000_000,
            );
        }
        assert_eq!(from.try_iter().count(), QUEUE);
        assert_eq!(out.shared.dropped.load(Ordering::Relaxed), 5);
        let held = out.shared.state.lock().unwrap();
        assert!(out.candidate(200).is_none());
        drop(held);
        drop(from);
        out.begin(200);
        out.given(
            200,
            out.candidate(200),
            Some(FeedbackKind::Stop),
            3_000_000,
            4_000_000,
        );
        assert_eq!(out.shared.dropped.load(Ordering::Relaxed), 7);
    }

    #[test]
    fn off_and_a_secondary_route_create_no_bus() {
        let root = std::env::temp_dir().join(format!("fboff{}", std::process::id()));
        assert!(!root.exists());
        let boot = BootId::new([1; 16]).unwrap();
        for value in [None, Some("off"), Some("ON"), Some("1"), Some("")] {
            assert!(
                Observer::start(value, Some(&root), boot, true)
                    .unwrap()
                    .is_none()
            );
        }
        assert!(
            Observer::start(Some("on"), Some(&root), boot, false)
                .unwrap()
                .is_none()
        );
        assert!(
            Observer::start(Some("on"), None, boot, true)
                .unwrap()
                .is_none()
        );
        assert!(!root.exists());
    }

    #[test]
    #[ignore = "host latency measurement; run explicitly with --ignored --nocapture"]
    fn feedback_classification_and_enqueue_latency() {
        for mode in ["drained", "stalled", "disconnected"] {
            let (out, from) = ready();
            let mut receiver = Some(from);
            if mode == "disconnected" {
                receiver.take();
            }
            let mut ns = Vec::new();
            for request in 42..10_042 {
                out.begin(request);
                let candidate = out.candidate(request);
                let began = Instant::now();
                out.given(
                    request,
                    candidate,
                    classify("No, I meant tomorrow."),
                    3_000_000,
                    4_000_000,
                );
                ns.push(began.elapsed().as_nanos());
                if mode == "drained" {
                    let _ = receiver.as_ref().unwrap().try_recv();
                }
            }
            let first = ns[0];
            ns.sort_unstable();
            let p99 = ns[ns.len() * 99 / 100];
            println!(
                "feedback_latency mode={mode} build=debug n={} first_ns={first} p50_ns={} p99_ns={p99} max_ns={} dropped={}",
                ns.len(),
                ns[ns.len() / 2],
                ns.last().unwrap(),
                out.shared.dropped.load(Ordering::Relaxed)
            );
            assert!(
                p99 < 100_000,
                "host classification + enqueue target: p99 < 100 us"
            );
        }
    }
}
