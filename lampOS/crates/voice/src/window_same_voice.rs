//! A conversation-local opening voice for the optional simple-call window rule.
//! No identity, persistence, bus output or network use. Inference uses the
//! existing local child and never delays admission waiting for its answer.
use crate::same_voice::{self, Printer};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

pub(crate) const ENVIRONMENT: &str = "LAMP_WINDOW_SAME_VOICE";
pub(crate) const HELD: &str =
    "following window held for a different voice (LAMP_WINDOW_SAME_VOICE)";
const KEPT: usize = 4;

#[derive(Clone)]
pub(crate) struct Window(Arc<Mutex<State>>);

struct Entry {
    request: u64,
    token: u64,
    print: Option<Vec<f32>>,
}
struct Clip {
    request: u64,
    samples: Vec<i16>,
}
struct State {
    printer: Box<dyn Printer>,
    forgot: Option<crate::bus_out::ForgotIn>,
    next: u64,
    active: bool,
    entries: VecDeque<Entry>,
    clip: Option<Clip>,
    opener: Option<(u64, Option<Vec<f32>>)>,
    deadline: Option<u64>,
}

impl Window {
    pub(crate) fn new(printer: Box<dyn Printer>) -> Self {
        Self(Arc::new(Mutex::new(State {
            printer,
            forgot: None,
            next: 0,
            active: false,
            entries: VecDeque::new(),
            clip: None,
            opener: None,
            deadline: None,
        })))
    }

    pub(crate) fn forgetting_on(self, root: Option<&std::path::Path>) -> Self {
        if let Ok(mut state) = self.0.lock() {
            state.forgot = root
                .and_then(|root| lamp_bus::Bus::new(root).ok())
                .and_then(|bus| crate::bus_out::ForgotIn::on(&bus).ok());
        }
        self
    }

    /// Called even while idle by the existing worker tick. Expired prints
    /// are unusable immediately at the deadline, and released on that tick.
    pub(crate) fn tick(&self, now: u64) {
        if let Ok(mut state) = self.0.lock() {
            state.expire(now);
            state.poll();
        }
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.clear();
        }
    }

    /// The current simple-call end is authoritative, including cuts. Never
    /// recreate an expired opening voice when delayed speech renews a window.
    pub(crate) fn words_until(&self, end: Option<u64>, now: u64) {
        if let Ok(mut state) = self.0.lock() {
            state.expire(now);
            if state.active {
                if let Some(end) = end {
                    state.deadline = Some(end.saturating_add(crate::follows_on::WITHIN_US));
                }
                state.expire(now);
            }
        }
    }

    pub(crate) fn hear(&self, request: u64, heard: &crate::second_provider::Heard<'_>, now: u64) {
        use crate::second_provider::Heard;
        if let Ok(mut state) = self.0.lock() {
            state.expire(now);
            state.poll();
            match heard {
                Heard::Began {
                    over_the_lamps_voice,
                } => {
                    state.entries.retain(|entry| entry.request != request);
                    state.clip = (!over_the_lamps_voice).then(|| Clip {
                        request,
                        samples: Vec::with_capacity(same_voice::ASKED_AT),
                    });
                    // A prospective caller has bounded retention even before
                    // the first answer. A later verdict cannot revive it.
                    if state.deadline.is_none() {
                        state.deadline = Some(now.saturating_add(crate::follows_on::WITHIN_US));
                    }
                }
                Heard::BeganOverTheWaitSound => state.clip = None,
                Heard::Samples(samples) => {
                    if let Some(clip) = state.clip.as_mut().filter(|c| c.request == request) {
                        let room = same_voice::ASKED_AT.saturating_sub(clip.samples.len());
                        clip.samples
                            .extend_from_slice(&samples[..samples.len().min(room)]);
                        if clip.samples.len() == same_voice::ASKED_AT && state.active {
                            state.ask();
                        }
                    }
                }
                Heard::Ended => {
                    if state.active && state.clip.as_ref().is_some_and(|c| c.request == request) {
                        state.ask();
                    }
                }
            }
        }
    }

    /// Only an explicit admitted caller replaces the opening voice. A short
    /// new caller deliberately removes the old reference; follow-ups never
    /// train it, even when an uncertain or late comparison admitted them.
    pub(crate) fn opened(&self, request: u64, now: u64) {
        if let Ok(mut state) = self.0.lock() {
            state.expire(now);
            state.poll();
            state.active = true;
            if state
                .clip
                .as_ref()
                .is_some_and(|clip| clip.request == request)
            {
                state.ask();
                state.poll();
            }
            let entry = state.entries.iter().find(|e| e.request == request);
            let opener = entry.map(|e| (e.token, e.print.clone()));
            state.opener = opener;
            state.entries.retain(|e| e.request == request);
            state.deadline = Some(now.saturating_add(crate::follows_on::WITHIN_US));
        }
    }

    pub(crate) fn decided(&self, request: u64) {
        if let Ok(mut state) = self.0.lock() {
            if state
                .clip
                .as_ref()
                .is_some_and(|clip| clip.request == request)
            {
                state.clip = None;
            }
            if !state.active {
                state.clear();
            }
        }
    }

    /// Unknown includes short/overlap/busy/late/failed inference and malformed
    /// prints. Strictly below 0.30 only; no blocking wait or inferred identity.
    pub(crate) fn different(&self, request: u64, now: u64) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        state.expire(now);
        state.poll();
        let Some((_, Some(opener))) = &state.opener else {
            return false;
        };
        let Some(print) = state
            .entries
            .iter()
            .find(|e| e.request == request)
            .and_then(|e| e.print.as_deref())
        else {
            return false;
        };
        same_voice::cosine(opener, print)
            .is_some_and(|score| score.is_finite() && score < same_voice::DIFFERENT_BELOW)
    }
}

impl State {
    fn clear(&mut self) {
        self.active = false;
        self.entries.clear();
        self.clip = None;
        self.opener = None;
        self.deadline = None;
        // next is never reset: in-flight answers from an earlier window
        // cannot match a later request, including a reused request number.
    }
    fn expire(&mut self, now: u64) {
        if self
            .forgot
            .as_mut()
            .is_some_and(|forgot| !forgot.forgotten(now).is_empty())
        {
            self.clear();
        }
        if self.deadline.is_some_and(|end| now > end) {
            self.clear();
        }
    }
    fn ask(&mut self) {
        let Some(clip) = self.clip.take() else {
            return;
        };
        if clip
            .samples
            .len()
            .saturating_sub(same_voice::PRE_ROLL_SAMPLES)
            < same_voice::LEAST_SAMPLES
        {
            return;
        }
        let Some(token) = self.next.checked_add(1) else {
            return;
        };
        self.next = token;
        if self.printer.ask(token, &clip.samples) {
            if self.entries.len() == KEPT {
                self.entries.pop_front();
            }
            self.entries.push_back(Entry {
                request: clip.request,
                token,
                print: None,
            });
        }
    }
    fn poll(&mut self) {
        // Bounded work even for a faulty/mocked printer. Only outstanding
        // tokens of this window may supply a print; all others are dropped.
        for _ in 0..KEPT {
            let Some((token, result)) = self.printer.answer() else {
                break;
            };
            let Ok(print) = result else {
                continue;
            };
            if print.is_empty() || print.len() > 1024 || print.iter().any(|v| !v.is_finite()) {
                continue;
            }
            let known = self.entries.iter().any(|e| e.token == token);
            if !known {
                continue;
            }
            if let Some((opening, slot)) = self.opener.as_mut()
                && *opening == token
            {
                *slot = Some(print.clone());
            }
            if let Some(entry) = self.entries.iter_mut().find(|e| e.token == token) {
                entry.print = Some(print);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::second_provider::Heard;

    struct Synthetic(VecDeque<(u64, Result<Vec<f32>, String>)>);
    impl Printer for Synthetic {
        fn ask(&mut self, token: u64, samples: &[i16]) -> bool {
            let print = match samples[0] {
                1 => vec![1.0, 0.0],
                2 => vec![0.0, 1.0],
                3 => vec![0.30, (1.0f32 - 0.30 * 0.30).sqrt()],
                _ => vec![f32::NAN, 1.0],
            };
            self.0.push_back((token, Ok(print)));
            true
        }
        fn answer(&mut self) -> Option<(u64, Result<Vec<f32>, String>)> {
            self.0.pop_front()
        }
    }
    fn window() -> Window {
        Window::new(Box::new(Synthetic(VecDeque::new())))
    }
    fn line(w: &Window, request: u64, voice: i16, length: usize, now: u64) {
        w.hear(
            request,
            &Heard::Began {
                over_the_lamps_voice: false,
            },
            now,
        );
        w.hear(request, &Heard::Samples(&vec![voice; length]), now);
        w.hear(request, &Heard::Ended, now);
    }
    #[test]
    fn opening_voice_is_fixed_across_ten_followups_and_alternating_other_voice() {
        let w = window();
        line(&w, 1, 1, same_voice::ASKED_AT, 0);
        w.opened(1, 0);
        for i in 0..10 {
            line(&w, 2 + i * 2, 1, same_voice::ASKED_AT, i + 1);
            assert!(!w.different(2 + i * 2, i + 1));
            line(&w, 3 + i * 2, 2, same_voice::ASKED_AT, i + 1);
            assert!(w.different(3 + i * 2, i + 1));
            w.words_until(Some(i + 1), i + 1);
        }
    }
    #[test]
    fn short_overlap_invalid_and_threshold_prints_keep_admission() {
        let w = window();
        line(&w, 1, 1, same_voice::ASKED_AT, 0);
        w.opened(1, 0);
        line(&w, 2, 2, same_voice::LEAST_SAMPLES - 1, 1);
        assert!(!w.different(2, 1));
        line(&w, 3, 3, same_voice::ASKED_AT, 2);
        assert!(!w.different(3, 2), "0.30 is not below the threshold");
        line(&w, 4, 4, same_voice::ASKED_AT, 3);
        assert!(!w.different(4, 3));
        w.hear(
            5,
            &Heard::Began {
                over_the_lamps_voice: true,
            },
            4,
        );
        w.hear(5, &Heard::Samples(&vec![2; same_voice::ASKED_AT]), 4);
        w.hear(5, &Heard::Ended, 4);
        assert!(!w.different(5, 4));
    }
    #[test]
    fn new_call_with_no_print_removes_previous_voice() {
        let w = window();
        line(&w, 1, 1, same_voice::ASKED_AT, 0);
        w.opened(1, 0);
        line(&w, 2, 2, 100, 1);
        w.opened(2, 1);
        line(&w, 3, 2, same_voice::ASKED_AT, 2);
        assert!(!w.different(3, 2));
    }
    #[test]
    fn expiry_and_clear_discard_pending_answers_without_resurrection() {
        let w = window();
        line(&w, 1, 1, same_voice::ASKED_AT, 0);
        w.opened(1, 0);
        line(&w, 2, 2, same_voice::ASKED_AT, 1);
        w.tick(crate::follows_on::WITHIN_US + 1);
        let state = w.0.lock().unwrap();
        assert!(state.opener.is_none() && state.entries.is_empty() && state.clip.is_none());
        drop(state);
        assert!(!w.different(2, crate::follows_on::WITHIN_US + 2));
        line(&w, 1, 2, same_voice::ASKED_AT, 30_000_000);
        w.opened(1, 30_000_000);
        w.clear();
        assert!(!w.different(1, 30_000_001));
    }
    #[test]
    fn renewing_speech_extends_retention_but_a_cut_shortens_it() {
        let w = window();
        line(&w, 1, 1, same_voice::ASKED_AT, 0);
        w.opened(1, 0);
        w.words_until(Some(10_000_000), 1);
        w.tick(20_000_001);
        assert!(w.0.lock().unwrap().opener.is_some());
        w.words_until(Some(0), 20_000_002);
        assert!(
            w.0.lock().unwrap().opener.is_none(),
            "a cut shortens retention too"
        );
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::second_provider::Heard;
    type Answers = Arc<Mutex<VecDeque<(u64, Result<Vec<f32>, String>)>>>;
    struct Delayed {
        asked: Arc<Mutex<Vec<u64>>>,
        answers: Answers,
    }
    impl Printer for Delayed {
        fn ask(&mut self, token: u64, _: &[i16]) -> bool {
            self.asked.lock().unwrap().push(token);
            true
        }
        fn answer(&mut self) -> Option<(u64, Result<Vec<f32>, String>)> {
            self.answers.lock().unwrap().pop_front()
        }
    }
    fn feed(w: &Window, request: u64, now: u64) {
        w.hear(
            request,
            &Heard::Began {
                over_the_lamps_voice: false,
            },
            now,
        );
        w.hear(
            request,
            &Heard::Samples(&vec![1; same_voice::ASKED_AT]),
            now,
        );
        w.hear(request, &Heard::Ended, now);
    }
    #[test]
    fn window_same_voice_never_prints_room_lines_outside_a_conversation_and_rejects_old_tokens() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let answers = Answers::default();
        let w = Window::new(Box::new(Delayed {
            asked: asked.clone(),
            answers: answers.clone(),
        }));
        feed(&w, 1, 0);
        assert!(
            asked.lock().unwrap().is_empty(),
            "only PCM awaits the call verdict"
        );
        w.decided(1);
        assert!(w.0.lock().unwrap().clip.is_none());
        feed(&w, 2, 1);
        w.opened(2, 1);
        let old = asked.lock().unwrap()[0];
        assert!(!w.different(2, 2), "pending is unknown, never waited for");
        w.clear();
        feed(&w, 2, 3);
        w.opened(2, 3);
        let new = asked.lock().unwrap()[1];
        assert_ne!(old, new);
        answers.lock().unwrap().push_back((old, Ok(vec![0.0, 1.0])));
        w.tick(4);
        assert!(w.0.lock().unwrap().opener.as_ref().unwrap().1.is_none());
        answers.lock().unwrap().push_back((new, Ok(vec![1.0, 0.0])));
        w.tick(5);
        assert_eq!(
            w.0.lock().unwrap().opener.as_ref().unwrap().1,
            Some(vec![1.0, 0.0])
        );
        w.tick(3 + crate::follows_on::WITHIN_US + 1);
        assert!(w.0.lock().unwrap().opener.is_none());
        answers.lock().unwrap().push_back((new, Ok(vec![1.0, 0.0])));
        w.tick(3 + crate::follows_on::WITHIN_US + 2);
        assert!(w.0.lock().unwrap().entries.is_empty());
    }
}

#[cfg(test)]
mod bus_tests {
    use super::*;
    struct NoPrinter;
    impl Printer for NoPrinter {
        fn ask(&mut self, _: u64, _: &[i16]) -> bool {
            false
        }
        fn answer(&mut self) -> Option<(u64, Result<Vec<f32>, String>)> {
            None
        }
    }
    fn primed() -> Window {
        let w = Window::new(Box::new(NoPrinter));
        let mut state = w.0.lock().unwrap();
        state.active = true;
        state.deadline = Some(20_000_000);
        state.opener = Some((1, Some(vec![1.0; 192])));
        state.entries.push_back(Entry {
            request: 2,
            token: 2,
            print: Some(vec![1.0; 192]),
        });
        drop(state);
        w
    }
    #[test]
    fn window_same_voice_bus_forget_clears_even_without_new_audio() {
        let dir = crate::process::SessionDirectory::create().unwrap();
        let bus = lamp_bus::Bus::new(&dir.path).unwrap();
        let w = primed().forgetting_on(Some(&dir.path));
        let mut memory = bus
            .publisher_declared(
                lamp_msgs::MemoryForgot::TOPIC,
                &lamp_msgs::MemoryForgot::declaration(),
                "memory",
            )
            .unwrap();
        memory
            .publish_json(1, &lamp_msgs::MemoryForgot { person: None })
            .unwrap();
        w.tick(1_000_000);
        assert!(w.0.lock().unwrap().opener.is_none());
        assert!(w.0.lock().unwrap().entries.is_empty());
    }
    #[test]
    fn window_same_voice_comparison_host_cost() {
        let w = primed();
        let start = std::time::Instant::now();
        assert!(!w.different(2, 1));
        let first = start.elapsed();
        let mut times = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let start = std::time::Instant::now();
            std::hint::black_box(w.different(2, 1));
            times.push(start.elapsed());
        }
        times.sort();
        eprintln!(
            "window same voice cached comparison (192 dimensions, no bus/inference/contended lock): first_us={:.3} p50_us={:.3} p95_us={:.3} max_us={:.3}",
            first.as_secs_f64() * 1e6,
            times[500].as_secs_f64() * 1e6,
            times[950].as_secs_f64() * 1e6,
            times[999].as_secs_f64() * 1e6
        );
    }
    #[test]
    fn window_same_voice_missing_speech_end_keeps_provisional_expiry() {
        let w = primed();
        w.words_until(None, 1);
        w.tick(20_000_001);
        assert!(w.0.lock().unwrap().opener.is_none());
    }
}
