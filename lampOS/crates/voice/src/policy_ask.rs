//! Each line's verdict put beside the policy's decision on it (#9152 step
//! 4, `LAMP_VOICE_ASK_POLICY`), off unless the second worker's environment
//! says exactly `on`: a shadow, which changes nothing the lamp does.
//!
//! The policy (`lamp-policy`, `docs/policy.md`) already judges every line
//! the voice hears, "is this said to the lamp?", from `voice/heard`, and
//! says what it chose on `policy/decisions` ([`lamp_msgs::Decision`],
//! `about` `attention`: `answer`, `look_up` or `stay_quiet`, with the
//! line's request). That is the lamp's one way of asking the policy and
//! hearing its decision, so answers get no topic of their own. With the
//! switch, the voice reads those decisions and puts each beside its own
//! verdict on the same line, the simple call's (`LAMP_SIMPLE_CALL`), in its
//! journal: both, who decided, and how long after the voice's verdict the
//! policy's came, or that none came.
//!
//! The voice never waits for the policy and its verdict stands, whatever
//! the policy chose and whenever it came: nothing the person hears changes
//! and no line is slower. A verdict is handed to the observer's thread
//! through a small queue ([`HANDOFF`]) with no lock taken; with the
//! observer behind and the queue full, it is dropped and counted, never
//! waited on. What the journal gives is how often the two agree, which the
//! policy has to show before it decides answers itself. Requests and
//! choices only: no words, no face.
use crate::attention::Verdict;
use lamp_msgs::Decision;
use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the second worker reads whether it puts the two side by side.
/// `on` only.
pub const ENVIRONMENT: &str = "LAMP_VOICE_ASK_POLICY";

/// The voice's subscriber name on `policy/decisions`.
pub const LISTENER: &str = "voice_policy_ask";

/// The policy's decision about a line heard ("is this said to the lamp?").
pub const ATTENTION: &str = "attention";

/// How long a verdict waits for the policy's decision on its line, and a
/// decision for the voice's verdict, before it is let go.
pub const FORGET_AFTER: Duration = Duration::from_secs(30);

/// At most this many verdicts, and as many decisions, wait for the other.
pub const MOST_WAITING: usize = 32;

/// How long the observer waits on `policy/decisions` before it takes the
/// verdicts handed to it, looks for those that waited too long, and for
/// its stop.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// At most this many verdicts wait in the handoff for the observer; past
/// them a verdict is dropped and counted, never waited on.
pub const HANDOFF: usize = 16;

/// Whether the switch is on in this process's environment.
pub fn on_from_environment() -> bool {
    on(std::env::var(ENVIRONMENT).ok().as_deref())
}

fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The voice's verdicts and the policy's decisions waiting for each other,
/// and how many lines were put side by side.
#[derive(Debug, Default)]
pub struct Book {
    voice: VecDeque<(u64, Verdict, Instant)>,
    policy: VecDeque<(u64, Decision, Instant)>,
    compared: u32,
    agreed: u32,
}

impl Book {
    /// The voice's verdict on `request`, made `at`: the journal's line when
    /// the policy's decision on it came already, within [`FORGET_AFTER`].
    pub fn voice(&mut self, request: u64, verdict: Verdict, at: Instant) -> Option<String> {
        if let Some(index) = self
            .policy
            .iter()
            .position(|(of, _, came)| *of == request && within(at, *came))
        {
            let (_, decision, came) = self.policy.remove(index)?;
            return Some(self.side_by_side(request, verdict, &decision, after_ms(at, came)));
        }
        keep(&mut self.voice, (request, verdict, at));
        None
    }

    /// The policy's `decision`, come `at`: the journal's line when the
    /// voice's verdict on its line is here already, within
    /// [`FORGET_AFTER`]. A decision about anything but a line heard, or on
    /// no request, is none of the voice's.
    pub fn policy(&mut self, decision: Decision, at: Instant) -> Option<String> {
        let request = decision.request.filter(|_| decision.about == ATTENTION)?;
        if let Some(index) = self
            .voice
            .iter()
            .position(|(of, _, judged)| *of == request && within(*judged, at))
        {
            let (_, verdict, judged) = self.voice.remove(index)?;
            return Some(self.side_by_side(request, verdict, &decision, after_ms(judged, at)));
        }
        keep(&mut self.policy, (request, decision, at));
        None
    }

    /// At `now`, the verdicts that waited [`FORGET_AFTER`] for the policy,
    /// each said as such and let go; the decisions that waited as long are
    /// let go unsaid.
    pub fn expire(&mut self, now: Instant) -> Vec<String> {
        let old = |at: &Instant| now.saturating_duration_since(*at) >= FORGET_AFTER;
        self.policy.retain(|(.., at)| !old(at));
        let mut told = Vec::new();
        // Kept in the order judged: the oldest first.
        while self.voice.front().is_some_and(|(.., at)| old(at)) {
            let Some((request, verdict, _)) = self.voice.pop_front() else {
                break;
            };
            told.push(format!(
                "lamp-voice second: request {request}: no attention decision from the policy within {} s of the voice's own verdict, {} ({ENVIRONMENT})",
                FORGET_AFTER.as_secs(),
                said(verdict)
            ));
        }
        told
    }

    /// How many lines were put side by side, and on how many the policy
    /// chose what the voice did.
    pub fn counts(&self) -> (u32, u32) {
        (self.compared, self.agreed)
    }

    fn side_by_side(
        &mut self,
        request: u64,
        verdict: Verdict,
        decision: &Decision,
        after_ms: i64,
    ) -> String {
        let agree = matches!(verdict, Verdict::Play(_)) == (decision.choice == "answer");
        self.compared += 1;
        if agree {
            self.agreed += 1;
        }
        format!(
            "lamp-voice second: request {request}: the policy chose {} (by {}, {:.2}, in {} ms) {} the voice's own verdict, {}: {}; the voice's verdict stands ({ENVIRONMENT})",
            decision.choice,
            decision.by,
            decision.probability,
            decision.took_ms,
            if after_ms >= 0 {
                format!("{after_ms} ms after")
            } else {
                format!("{} ms before", after_ms.unsigned_abs())
            },
            said(verdict),
            if agree { "the same" } else { "they differ" },
        )
    }
}

/// `entry` kept last, the oldest let go past [`MOST_WAITING`].
fn keep<T>(waiting: &mut VecDeque<T>, entry: T) {
    if waiting.len() >= MOST_WAITING {
        waiting.pop_front();
    }
    waiting.push_back(entry);
}

/// Whether a verdict at `judged` and a decision at `came` are near enough
/// to be put side by side: less than [`FORGET_AFTER`] apart, either way.
fn within(judged: Instant, came: Instant) -> bool {
    judged
        .saturating_duration_since(came)
        .max(came.saturating_duration_since(judged))
        < FORGET_AFTER
}

/// How long after the voice's verdict, at `judged`, the policy's decision
/// came, at `came`: below 0 when it came first.
fn after_ms(judged: Instant, came: Instant) -> i64 {
    let ms = |since: Duration| i64::try_from(since.as_millis()).unwrap_or(i64::MAX);
    if came >= judged {
        ms(came - judged)
    } else {
        -ms(judged - came)
    }
}

/// The voice's verdict in the journal's words.
fn said(verdict: Verdict) -> String {
    match verdict {
        Verdict::Play(why) => format!("answer ({why})"),
        Verdict::Hold(why) => format!("hold ({why})"),
    }
}

/// The voice's side: a small queue its verdicts are handed to, never
/// waited on, and the observer's thread, which alone reads the policy's
/// decisions, puts the two side by side and says them. Dropped, the thread
/// ends within [`LOOK_EVERY`].
pub struct PolicyAsk {
    verdicts: SyncSender<(u64, Verdict, Instant)>,
    /// The observer's book: only its thread and a test lock it, never a
    /// verdict's handoff.
    book: Arc<Mutex<Book>>,
    dropped: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl PolicyAsk {
    /// The policy's decisions read from `policy/decisions` on the bus at
    /// `root`, on the observer's own thread.
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = lamp_bus::Bus::new(root)?;
        let mut decisions = bus.subscribe_typed(Decision::TOPIC, LISTENER, Decision::TYPE)?;
        let (verdicts, handed) = sync_channel(HANDOFF);
        let book = Arc::new(Mutex::new(Book::default()));
        let dropped = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (reading, dropping, stopping) =
            (Arc::clone(&book), Arc::clone(&dropped), Arc::clone(&stop));
        std::thread::Builder::new()
            .name("voice-policy-ask".into())
            .spawn(move || {
                let mut dropped_told = 0;
                while !stopping.load(Ordering::Acquire) {
                    let decision = match decisions.recv(LOOK_EVERY) {
                        Ok(message) => message.and_then(|message| message.parse::<Decision>().ok()),
                        Err(_) => {
                            std::thread::sleep(LOOK_EVERY);
                            None
                        }
                    };
                    let now = Instant::now();
                    let Ok(mut book) = reading.lock() else {
                        break;
                    };
                    // What waited too long goes first, so it is said as
                    // such and never put beside a decision that came late.
                    let mut told = book.expire(now);
                    while let Ok((request, verdict, judged)) = handed.try_recv() {
                        told.extend(book.voice(request, verdict, judged));
                    }
                    told.extend(decision.and_then(|decision| book.policy(decision, now)));
                    drop(book);
                    let dropped = dropping.load(Ordering::Relaxed);
                    if dropped > dropped_told {
                        told.push(format!(
                            "lamp-voice second: {dropped} verdicts in all were not put beside the policy's: the observer was behind ({ENVIRONMENT})"
                        ));
                        dropped_told = dropped;
                    }
                    for line in told {
                        eprintln!("{line}");
                    }
                }
            })?;
        Ok(Self {
            verdicts,
            book,
            dropped,
            stop,
        })
    }

    /// The voice's verdict on `request`, now, handed to the observer.
    /// Never waits and takes no lock: with the queue full the verdict is
    /// counted as dropped ([`Self::dropped`]) and the line goes on as it
    /// would.
    pub fn voice(&self, request: u64, verdict: Verdict) {
        if self
            .verdicts
            .try_send((request, verdict, Instant::now()))
            .is_err()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// How many verdicts were not handed over: the observer was behind.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// How many lines were put side by side, and on how many the two agree.
    pub fn counts(&self) -> (u32, u32) {
        self.book
            .lock()
            .map(|book| book.counts())
            .unwrap_or_default()
    }
}

impl Drop for PolicyAsk {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn decision(request: Option<u64>, about: &str, choice: &str) -> Decision {
        Decision {
            about: about.into(),
            choice: choice.into(),
            probability: 0.8,
            answers: Default::default(),
            by: "rule".into(),
            took_ms: 3,
            shadow: true,
            request,
            task: None,
            arrival: None,
            ask: None,
            proposal: None,
        }
    }

    #[test]
    fn only_on_turns_it_on() {
        assert!(on(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("yes")] {
            assert!(!on(value), "{value:?}");
        }
    }

    /// The voice's verdict first, the policy's decision 120 ms later: one
    /// line with both, and they agree.
    #[test]
    fn a_verdict_and_the_decision_after_it_are_put_side_by_side() {
        let mut book = Book::default();
        let judged = Instant::now();
        assert_eq!(book.voice(9, Verdict::Play("called"), judged), None);
        let told = book
            .policy(
                decision(Some(9), ATTENTION, "answer"),
                judged + Duration::from_millis(120),
            )
            .unwrap();
        assert!(told.contains("request 9: the policy chose answer (by rule, 0.80, in 3 ms) 120 ms after the voice's own verdict, answer (called): the same"), "{told}");
        assert!(told.contains("the voice's verdict stands"), "{told}");
        assert_eq!(book.counts(), (1, 1));
    }

    /// The policy's decision first: kept for the verdict, then one line,
    /// and they differ; nothing else changes.
    #[test]
    fn a_decision_before_the_verdict_waits_for_it() {
        let mut book = Book::default();
        let came = Instant::now();
        assert_eq!(
            book.policy(decision(Some(4), ATTENTION, "stay_quiet"), came),
            None
        );
        let told = book
            .voice(
                4,
                Verdict::Play("going on"),
                came + Duration::from_millis(30),
            )
            .unwrap();
        assert!(
            told.contains("30 ms before the voice's own verdict, answer (going on): they differ"),
            "{told}"
        );
        assert_eq!(book.counts(), (1, 0));
        // A look up is not an answer.
        assert_eq!(book.voice(5, Verdict::Hold("held"), came), None);
        let told = book
            .policy(decision(Some(5), ATTENTION, "look_up"), came)
            .unwrap();
        assert!(told.contains("hold (held): the same"), "{told}");
        assert_eq!(book.counts(), (2, 1));
    }

    /// Only the policy's decisions on a line heard, with its request, are
    /// the voice's: another decision is never kept or put beside a verdict.
    #[test]
    fn only_a_decision_on_a_line_heard_is_the_voices() {
        let mut book = Book::default();
        let now = Instant::now();
        assert_eq!(
            book.policy(decision(Some(3), "progress", "say_now"), now),
            None
        );
        assert_eq!(book.policy(decision(None, ATTENTION, "answer"), now), None);
        assert!(book.policy.is_empty());
        assert_eq!(book.voice(3, Verdict::Play("called"), now), None);
        assert_eq!(
            book.policy(decision(Some(8), ATTENTION, "answer"), now),
            None
        );
        assert_eq!(book.counts(), (0, 0));
    }

    /// A verdict no decision came for is said and let go after
    /// FORGET_AFTER; a decision no verdict came for is let go unsaid.
    #[test]
    fn what_waited_too_long_is_let_go() {
        let mut book = Book::default();
        let then = Instant::now();
        book.voice(1, Verdict::Hold("held"), then);
        book.policy(decision(Some(2), ATTENTION, "answer"), then);
        assert!(book.expire(then + Duration::from_secs(29)).is_empty());
        let told = book.expire(then + FORGET_AFTER);
        assert_eq!(told.len(), 1);
        assert!(told[0].contains("request 1: no attention decision from the policy within 30 s of the voice's own verdict, hold (held)"), "{}", told[0]);
        assert!(book.voice.is_empty() && book.policy.is_empty());
        assert!(book.expire(then + FORGET_AFTER * 2).is_empty());
    }

    /// A verdict and a decision on the same line more than FORGET_AFTER
    /// apart are never put side by side, whichever came first and however
    /// late the observer looks: the verdict is said to have had none
    /// (Reviewer-three's P3 at 7a3f29d6de).
    #[test]
    fn a_pair_more_than_the_wait_apart_is_never_compared() {
        let mut book = Book::default();
        let judged = Instant::now();
        assert_eq!(book.voice(9, Verdict::Play("called"), judged), None);
        let late = judged + FORGET_AFTER + Duration::from_millis(1);
        assert_eq!(
            book.policy(decision(Some(9), ATTENTION, "answer"), late),
            None
        );
        assert_eq!(book.counts(), (0, 0));
        let told = book.expire(late);
        assert_eq!(told.len(), 1);
        assert!(
            told[0].contains("request 9: no attention decision"),
            "{}",
            told[0]
        );
        let mut book = Book::default();
        assert_eq!(
            book.policy(decision(Some(4), ATTENTION, "answer"), judged),
            None
        );
        assert_eq!(book.voice(4, Verdict::Play("called"), late), None);
        assert_eq!(book.counts(), (0, 0));
    }

    /// However many lines come with no decision, the waits stay bounded.
    #[test]
    fn each_wait_is_bounded() {
        let mut book = Book::default();
        let now = Instant::now();
        for request in 0..100 {
            book.voice(request, Verdict::Hold("held"), now);
            book.policy(decision(Some(1_000 + request), ATTENTION, "answer"), now);
        }
        assert_eq!(
            (book.voice.len(), book.policy.len()),
            (MOST_WAITING, MOST_WAITING)
        );
        assert_eq!(book.voice.front().map(|(request, ..)| *request), Some(68));
    }

    /// Read from the bus: a decision the policy publishes on
    /// `policy/decisions` is put beside the voice's verdict on its line.
    #[test]
    fn the_policys_decisions_are_read_from_the_bus() {
        let root = PathBuf::from(format!("/tmp/pa-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ask = PolicyAsk::on(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut out = bus
            .publisher_declared(Decision::TOPIC, &Decision::declaration(), "policy")
            .unwrap();
        let published = out
            .publish_json(
                lamp_ipc::monotonic_us(),
                &decision(Some(7), ATTENTION, "answer"),
            )
            .unwrap();
        assert_eq!(published.delivered, 1);
        ask.voice(7, Verdict::Play("called"));
        let began = Instant::now();
        while ask.counts() != (1, 1) && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ask.counts(), (1, 1));
        drop(ask);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The observer holding its book (stuck, or slow): each verdict is
    /// still handed over at once, with no lock taken; past the handoff's
    /// room it is dropped and counted, and the line goes on. Let go, the
    /// observer takes what waited (Reviewer-four's P2 on #9164).
    #[test]
    fn a_verdict_never_waits_on_the_observer() {
        let root = PathBuf::from(format!("/tmp/pa-stuck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ask = Arc::new(PolicyAsk::on(&root).unwrap());
        let held = ask.book.lock().unwrap();
        let more = 10;
        // The verdicts are handed over on a thread of their own while this
        // one holds the book. A handoff that waited on the book would never
        // be done: the book is let go before anything is asserted, so such
        // a wait fails here instead of hanging (Reviewer-three).
        let (all, all_handed) = std::sync::mpsc::channel();
        let voice = {
            let ask = Arc::clone(&ask);
            std::thread::spawn(move || {
                for request in 0..(HANDOFF + more) as u64 {
                    ask.voice(request, Verdict::Hold("held"));
                }
                let _ = all.send(());
            })
        };
        let at_once = all_handed.recv_timeout(Duration::from_secs(2)).is_ok();
        drop(held);
        let ended = at_once || all_handed.recv_timeout(Duration::from_secs(5)).is_ok();
        assert!(ended, "the handoff never ended");
        voice.join().unwrap();
        assert!(at_once, "a verdict waited on the observer's book");
        assert_eq!(ask.dropped(), more as u64);
        let began = Instant::now();
        while ask.book.lock().unwrap().voice.len() < HANDOFF
            && began.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ask.book.lock().unwrap().voice.len(), HANDOFF);
        drop(ask);
        let _ = std::fs::remove_dir_all(&root);
    }
}
