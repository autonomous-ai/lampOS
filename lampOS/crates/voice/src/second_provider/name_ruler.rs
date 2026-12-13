//! The words rule as the voice runs it (`LAMP_NAME_WORDS=on`, #9697):
//! lamp-name's steps read from the bus all the time (`name/step`,
//! `lamp-name --steps`), the turn in hand's sound kept for a wake segment's
//! second read, the read itself on a speech-to-text stream of its own, and
//! the rule on each line ([`super::name_rule`]). No word is kept or written:
//! a read's words are reduced to an [`Opening`] where they arrive.
//!
//! What leaves the lamp: a wake segment is cut only from the sound of the
//! turn in hand, which the voice is already sending to the same speech to
//! text. Nothing of the room outside a line is sent.
//!
//! Each second read belongs to its request's turn ([`Job`]). The turn's
//! end, a stop, a mute, a privacy change and the voice's own end each end
//! it ([`Ruler::retire`], [`Ruler::privacy`], `Drop`): from that call's
//! return not one more block of its sound is sent, whether its stream was
//! still opening or its queue was full, and its result, if one comes, puts
//! nothing back (Reviewer-three's P2 on #9732).

use super::name_rule::{
    Bars, ENVIRONMENT, LateRule, More, Opening, Path, Read, Refused, Ruled, anchored_line,
    decide_more, more_shadowed, opening, read_ended, read_timed, ruled, ruled_late,
    waits_for_no_late_read,
};
use super::net;
use super::services::{Listener, Services};
use std::{
    path::Path as FilePath,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

/// The bus takes a subscriber's name only as `[a-z][a-z0-9_]{0,31}`: a
/// hyphen here kept the words rule off on build 18572 (#9697).
const SUBSCRIBER: &str = "second_name_steps";
/// How long the reader waits on the bus before it looks at `stop`.
const READ_EVERY: Duration = Duration::from_millis(100);
/// The stream's queue was full: the same block is offered again after this.
const QUEUE_FULL_WAIT: Duration = Duration::from_millis(20);
/// While a line waits for its segment's read, it looks this often.
const SETTLE_EVERY: Duration = Duration::from_millis(20);

/// A speech-to-text stream being opened.
pub type Listening = futures_util::future::BoxFuture<'static, net::Result<Box<dyn Listener>>>;

struct Kept {
    bars: Bars,
    /// The two more steps: off, journalled only, or ruling.
    more: More,
    ruled: Mutex<Ruled>,
    /// What the newest line's own words open with, and its request.
    line: Mutex<Option<(u64, Opening)>>,
    /// Bounded request-specific metadata for names kept across a newer line.
    kept_lines: Mutex<Vec<KeptLine>>,
    /// The second reads that may still be out.
    jobs: Mutex<Vec<Job>>,
    /// The microphone or the camera is not allowed: no sound is kept.
    private: AtomicBool,
    /// A late hearing is ruled too, or ruled and only said
    /// (`LAMP_NAME_WORDS_LATE`): 0 off, 1 shadow, 2 on.
    late: AtomicU8,
    /// The line whose rule waits on its second read now ([`Ruler::settle`]).
    waiting: Mutex<Option<Waiting>>,
    /// Lines given up for a newer one while their rule waited, whose rule
    /// finishes on its own ([`Ruler::turn_dropped`]): a few at most, each
    /// for its read's 3 s.
    finishing: Mutex<Vec<u64>>,
    /// Calls such lines made, for the line after them
    /// ([`Ruler::take_dropped`]): when each line began, and its score. The
    /// newest [`DROPPED_KEPT`].
    dropped: Mutex<Vec<(u64, f32)>>,
    /// What the rule's own lines said, for a test to read.
    #[cfg(test)]
    said: Mutex<Vec<String>>,
}

/// Classification and settled admission only: never transcript text.
#[derive(Clone, Copy)]
struct KeptLine {
    request: u64,
    opening: Opening,
    settled: Option<(u64, Option<bool>)>,
}

const KEPT_LINES: usize = 8;

/// A line whose rule waits on its second read: its request, when it began,
/// and what its own words open with, kept here since a newer line's words
/// take [`Kept::line`]'s place.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    request: u64,
    began_us: u64,
    line: Option<Opening>,
}

/// How many calls of lines given up while their rule waited are kept for
/// the line after them: a line takes them at its judgement, so more than a
/// few is lines no judgement read.
const DROPPED_KEPT: usize = 8;

/// `mutex`'s value, also after a panic elsewhere held it.
fn held<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Kept {
    /// One of the rule's own journal lines.
    fn say(&self, line: String) {
        eprintln!("{line}");
        #[cfg(test)]
        self.said
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(line);
    }
}

/// A sent second read's journal line: said once, when it answers, or when
/// it ends unanswered, also by its task being aborted with its turn
/// ([`read_ended`]).
struct ReadSaid {
    kept: Arc<Kept>,
    request: u64,
    asked: tokio::time::Instant,
    /// Past [`super::name_rule::SEGMENT_WAIT`], only measured now.
    late: bool,
    done: bool,
}

impl ReadSaid {
    fn ms(&self) -> u64 {
        u64::try_from(self.asked.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn say(&mut self, read: &Read) {
        self.done = true;
        self.kept
            .say(read_timed(self.request, read, self.ms(), self.late));
    }
}

impl Drop for ReadSaid {
    fn drop(&mut self) {
        if !self.done {
            self.kept
                .say(read_ended(self.request, self.ms(), self.late));
        }
    }
}

/// A second read that was sent: whose turn it is, whether it may still
/// send, and its task.
struct Job {
    request: u64,
    /// False once it is ended. The task holds this lock over each block it
    /// sends, so one that ends it knows no block goes after.
    live: Arc<Mutex<bool>>,
    task: tokio::task::AbortHandle,
}

impl Job {
    fn end(&self) {
        *self.live.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.task.abort();
    }
}

/// The rule's running parts. The reader stops when this is dropped.
pub struct Ruler {
    kept: Arc<Kept>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
    /// False for the view a dropped line's rule finishes on
    /// ([`Self::turn_dropped`]): its end retires nothing.
    owns: bool,
}

impl Ruler {
    /// With lamp-name's steps read from the bus at `root`, and the two more
    /// steps as `more` says ([`super::name_rule::MORE_ENVIRONMENT`]).
    pub fn on(root: &FilePath, bars: Bars, more: More) -> std::io::Result<Self> {
        let bus = lamp_bus::Bus::new(root)?;
        let steps = bus.subscribe_typed(
            lamp_msgs::NameHeard::STEP_TOPIC,
            SUBSCRIBER,
            lamp_msgs::NameHeard::TYPE,
        )?;
        let mut ruler = Self::unread_more(bars, more);
        ruler.reader = Some(
            std::thread::Builder::new()
                .name("lamp-voice-name-steps".to_owned())
                .spawn({
                    let kept = Arc::clone(&ruler.kept);
                    let stop = Arc::clone(&ruler.stop);
                    move || read(steps, &kept, &stop)
                })?,
        );
        Ok(ruler)
    }

    /// With no reader: steps are given by [`Self::step`].
    pub fn unread(bars: Bars) -> Self {
        Self::unread_more(bars, More::Off)
    }

    /// [`Self::unread`], with the two more steps as `more` says.
    pub fn unread_more(bars: Bars, more: More) -> Self {
        Self {
            kept: Arc::new(Kept {
                bars,
                more,
                ruled: Mutex::new(Ruled::default()),
                line: Mutex::new(None),
                kept_lines: Mutex::new(Vec::new()),
                jobs: Mutex::new(Vec::new()),
                private: AtomicBool::new(false),
                late: AtomicU8::new(0),
                waiting: Mutex::new(None),
                finishing: Mutex::new(Vec::new()),
                dropped: Mutex::new(Vec::new()),
                #[cfg(test)]
                said: Mutex::new(Vec::new()),
            }),
            stop: Arc::new(AtomicBool::new(false)),
            reader: None,
            owns: true,
        }
    }

    pub fn bars(&self) -> &Bars {
        &self.kept.bars
    }

    /// Rule a late hearing too, only say what it would rule, or neither
    /// ([`super::name_rule::LATE_ENVIRONMENT`]): off unless asked.
    pub fn ruling_late(&self, late: LateRule) {
        let late = match late {
            LateRule::Off => 0,
            LateRule::Shadow => 1,
            LateRule::On => 2,
        };
        self.kept.late.store(late, Ordering::Relaxed);
    }

    fn late(&self) -> LateRule {
        match self.kept.late.load(Ordering::Relaxed) {
            2 => LateRule::On,
            1 => LateRule::Shadow,
            _ => LateRule::Off,
        }
    }

    fn ruled(&self) -> std::sync::MutexGuard<'_, Ruled> {
        self.kept.ruled.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A step of lamp-name's for the sound at `at_us`, by this process's clock.
    pub fn step(&self, at_us: u64, score: f32) {
        self.ruled().step(at_us, score, &self.kept.bars);
    }

    /// `request`'s own words as the speech to text wrote them, before any
    /// is mended or put in: only what they open with is kept.
    pub fn words(&self, request: u64, heard: &str) {
        if self.kept.private.load(Ordering::SeqCst) {
            return;
        }
        let opening = opening(heard);
        if let Ok(mut line) = self.kept.line.lock() {
            *line = Some((request, opening));
        }
        let mut lines = held(&self.kept.kept_lines);
        lines.retain(|line| line.request != request);
        lines.push(KeptLine {
            request,
            opening,
            settled: None,
        });
        let over = lines.len().saturating_sub(KEPT_LINES);
        lines.drain(..over);
    }

    /// The request's retained original-word classification, never words
    /// inserted or rendered for a callback. Missing/private evidence is absent.
    pub fn opening_of(&self, request: u64) -> Option<Opening> {
        if self.kept.private.load(Ordering::SeqCst) {
            return None;
        }
        held(&self.kept.kept_lines)
            .iter()
            .find(|line| line.request == request)
            .map(|line| line.opening)
    }

    /// `samples` of `request`'s turn, the last heard at `end_us`. A wake
    /// segment whose sound is whole with them is sent for its second read,
    /// on a stream of its own from `services`. Within a tokio runtime.
    pub fn sound(&self, services: &Arc<dyn Services>, request: u64, samples: &[i16], end_us: u64) {
        self.sound_heard_by(|| services.listen_in(None), request, samples, end_us);
    }

    /// [`Self::sound`], each second read on the stream `listen` opens.
    pub fn sound_heard_by(
        &self,
        listen: impl Fn() -> Listening,
        request: u64,
        samples: &[i16],
        end_us: u64,
    ) {
        if self.kept.private.load(Ordering::SeqCst) {
            return;
        }
        let due = {
            let mut ruled = self.ruled();
            ruled.sound(request, samples, end_us);
            ruled.due(&self.kept.bars, Instant::now())
        };
        for (segment, sound) in due {
            let listening = listen();
            let kept = Arc::clone(&self.kept);
            let live = Arc::new(Mutex::new(true));
            let task = tokio::spawn({
                let live = Arc::clone(&live);
                async move {
                    let mut said = ReadSaid {
                        kept: Arc::clone(&kept),
                        request,
                        asked: tokio::time::Instant::now(),
                        late: false,
                        done: false,
                    };
                    let mut reading = Box::pin(second_read(listening, sound, &live));
                    let read = tokio::time::timeout(super::name_rule::SEGMENT_WAIT, &mut reading)
                        .await
                        .unwrap_or(Read::Late);
                    // An ended read's result is no evidence: `back` takes
                    // only a read still out, and ending it gave it up.
                    kept.ruled
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .back(segment, read);
                    if read != Read::Late {
                        said.say(&read);
                        return;
                    }
                    said.late = true;
                    // Late: ruled so above. It sends no more sound: marked
                    // ended here, a read still sending gives up at its next
                    // block ("given up"); one whose sound all went is still
                    // listened for, only to say how late and as what, and
                    // its result changes nothing. Its turn ending aborts it,
                    // and `said` then says it ended unanswered.
                    *live.lock().unwrap_or_else(|e| e.into_inner()) = false;
                    let then =
                        tokio::time::timeout(super::name_rule::LATE_READ_MEASURED_FOR, reading)
                            .await
                            .unwrap_or(Read::Late);
                    said.say(&then);
                }
            })
            .abort_handle();
            let mut jobs = self.kept.jobs.lock().unwrap_or_else(|e| e.into_inner());
            jobs.retain(|job| !job.task.is_finished());
            jobs.push(Job {
                request,
                live,
                task,
            });
        }
    }

    /// The turns through `through` are over or were stopped: their kept
    /// sound goes, and each second read of theirs ends here, sending
    /// nothing more. A line given up while its rule waited
    /// ([`Self::turn_dropped`]) through `through` makes no call either.
    pub fn retire(&self, through: u64) {
        held(&self.kept.kept_lines).retain(|line| line.request > through);
        held(&self.kept.waiting).take_if(|waiting| waiting.request <= through);
        held(&self.kept.finishing).retain(|request| *request > through);
        self.end_through(through, &[]);
    }

    /// A newer line took the turns through `through` over (its start, or
    /// its authority): as [`Self::retire`], but a line whose rule waits on
    /// its read keeps it, for its turn may be dropped next and its rule
    /// finish on its own ([`Self::turn_dropped`]), and so does a line whose
    /// rule is finishing.
    pub fn retire_for_a_newer_line(&self, through: u64) {
        let mut keep = held(&self.kept.finishing).clone();
        keep.extend(held(&self.kept.waiting).map(|waiting| waiting.request));
        self.end_through(through, &keep);
    }

    /// `request`'s turn is dropped: given up for a newer line, or after a
    /// stop, which retired it first ([`Self::retire`]). Given up while its
    /// rule waited on its second read (#9697, the busy room's requests 103
    /// and 158 on 11 Dec: the next line began about a second into the wait,
    /// and the line was never ruled), its rule finishes here on its own,
    /// bounded by the same wait, and a call it makes is kept for the line
    /// after it ([`Self::take_dropped`]). Otherwise, as
    /// [`Self::retire_for_a_newer_line`].
    pub fn turn_dropped(&self, request: u64) {
        let waiting = held(&self.kept.waiting).take_if(|waiting| waiting.request == request);
        let runtime = tokio::runtime::Handle::try_current();
        match (waiting, runtime) {
            (Some(waiting), Ok(runtime)) if !self.kept.private.load(Ordering::SeqCst) => {
                let keep = {
                    let mut finishing = held(&self.kept.finishing);
                    finishing.push(request);
                    finishing.clone()
                };
                self.end_through(request, &keep);
                let view = Self {
                    kept: Arc::clone(&self.kept),
                    stop: Arc::clone(&self.stop),
                    reader: None,
                    owns: false,
                };
                runtime.spawn(async move { view.finish(waiting).await });
            }
            _ => self.retire_for_a_newer_line(request),
        }
    }

    /// A dropped line's rule, finished: it waits as its turn would have,
    /// rules, and keeps a call for the next line unless a stop, a mute or
    /// a privacy change retired it meanwhile. Then its read ends.
    async fn finish(&self, waiting: Waiting) {
        let Waiting {
            request,
            began_us,
            line,
        } = waiting;
        self.settle_on(request, began_us, line).await;
        let ruling = self.rule_on(request, began_us, line, true);
        // Still finishing, unless a stop, a mute or a privacy change took it
        // meanwhile; the others still finishing keep their reads.
        let (still, others) = {
            let mut finishing = held(&self.kept.finishing);
            let still = finishing.contains(&request);
            finishing.retain(|other| *other != request);
            (still, finishing.clone())
        };
        let call = ruling
            .and_then(|(score, ruling)| ruling.ok().map(|path| (score, path)))
            .filter(|_| still);
        eprintln!("{}", given_up_ruled(request, call, still));
        if let Some((score, _)) = call {
            let mut dropped = held(&self.kept.dropped);
            dropped.push((began_us, score));
            let over = dropped.len().saturating_sub(DROPPED_KEPT);
            dropped.drain(..over);
        }
        self.end_through(request, &others);
    }

    /// Calls of lines given up while their rule waited, not yet taken:
    /// when each line began, by this process's clock, and its score. The
    /// next line's judgement places each as a call no line took
    /// (`LAMP_HEARD_CALL_TAKES_NEXT_LINE`).
    pub fn take_dropped(&self) -> Vec<(u64, f32)> {
        std::mem::take(&mut *held(&self.kept.dropped))
    }

    /// The turns through `through` but those in `keep` are retired: their
    /// sound and reads end.
    fn end_through(&self, through: u64, keep: &[u64]) {
        self.ruled().retire_but(through, keep);
        held(&self.kept.jobs).retain(|job| {
            let ends = job.request <= through && !keep.contains(&job.request);
            if ends {
                job.end();
            }
            !ends && !job.task.is_finished()
        });
    }

    /// Every turn so far, as [`Self::retire`]: a mute, a privacy change or
    /// the voice's end.
    fn retire_all(&self) {
        held(&self.kept.kept_lines).clear();
        held(&self.kept.waiting).take();
        held(&self.kept.finishing).clear();
        self.ruled().retire_all();
        for job in self
            .kept
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
        {
            job.end();
        }
    }

    /// The camera's and the microphone's permission as the engine was told
    /// it: `private` when either is not allowed (the privacy switch closed,
    /// or a mute), `changed` when the permission or its generation is not
    /// the last one's. Either ends every second read and lets the kept
    /// sound go; while private no sound is kept at all.
    pub fn privacy(&self, private: bool, changed: bool) {
        self.kept.private.store(private, Ordering::SeqCst);
        if private || changed {
            self.retire_all();
        }
    }

    /// What `request`'s own words open with, if they are the newest noted.
    fn line(&self, request: u64) -> Option<Opening> {
        self.kept
            .line
            .lock()
            .ok()
            .and_then(|line| *line)
            .filter(|(of, _)| *of == request)
            .map(|(_, opening)| opening)
    }

    /// Waits while the second read of `request`'s line, begun at
    /// `began_us`, is out: until it is back, or its time is up. Only a line
    /// the second read decides waits: one that is sure by its score, or
    /// whose own words open with the call, a vowel-only word and the name,
    /// or "OK Lamp", is ruled at once
    /// ([`super::name_rule::decided_by_the_line`]).
    pub async fn settle(&self, request: u64, began_us: u64) {
        let line = self.line(request);
        *held(&self.kept.waiting) = Some(Waiting {
            request,
            began_us,
            line,
        });
        self.settle_on(request, began_us, line).await;
        held(&self.kept.waiting).take_if(|waiting| waiting.request == request);
    }

    /// [`Self::settle`] with `request`'s own words' opening as `line`.
    async fn settle_on(&self, request: u64, began_us: u64, line: Option<Opening>) {
        loop {
            // The lock is let go before the wait.
            let until = self
                .ruled()
                .waits_until(began_us, line.as_ref(), &self.kept.bars);
            match until {
                Some(until) if Instant::now() < until => {}
                _ => break,
            }
            tokio::time::sleep(SETTLE_EVERY).await;
        }
        // A late hearing's own read, only for a line its start does not
        // make a call already (`LAMP_NAME_WORDS_LATE=on`; its shadow waits
        // for nothing). The start as the rule rules it, with
        // `LAMP_NAME_WORDS_MORE` too.
        if self.late() != LateRule::On
            || self.ruled().start_calls_now(
                request,
                began_us,
                line.as_ref(),
                &self.kept.bars,
                self.kept.more,
            )
        {
            return;
        }
        loop {
            let until = self
                .ruled()
                .late_waits_until(request, began_us, &self.kept.bars);
            match until {
                Some(until) if Instant::now() < until => {}
                _ => break,
            }
            tokio::time::sleep(SETTLE_EVERY).await;
        }
        let ends = self
            .ruled()
            .late_call_ends_the_wait(request, began_us, &self.kept.bars);
        if let Some((path, out)) = ends {
            eprintln!("{}", waits_for_no_late_read(request, path, out));
        }
    }

    /// The rule on `request`'s line, begun at `began_us`, said in the
    /// journal: the hearing's score and whether it is a call. None when
    /// lamp-name gave no step in the line's window and, with
    /// `LAMP_NAME_WORDS_LATE`, the line has no late hearing either.
    pub fn rule(&self, request: u64, began_us: u64) -> Option<(f32, Result<Path, Refused>)> {
        self.rule_on(request, began_us, self.line(request), true)
    }

    /// Only the active verdict already recorded for this request. Unlike
    /// kept_call, never evaluate an opening on behalf of an unjudged line.
    pub(super) fn accepted_at(&self, request: u64, began_us: u64) -> bool {
        !self.kept.private.load(Ordering::SeqCst)
            && held(&self.kept.kept_lines)
                .iter()
                .any(|line| line.request == request && line.settled == Some((began_us, Some(true))))
    }

    /// The name admission for a kept request, without another journal row.
    /// Missing metadata or a read still pending is a hold, not no steps.
    /// None denotes an observed no-step decision; the active rule refuses it.
    pub fn kept_call(&self, request: u64, began_us: u64) -> Option<bool> {
        if self.kept.private.load(Ordering::SeqCst) {
            return self.kept_call_result(request, "private", Some(false));
        }
        let Some(line) = held(&self.kept.kept_lines)
            .iter()
            .find(|line| line.request == request)
            .copied()
        else {
            return self.kept_call_result(request, "missing", Some(false));
        };
        if let Some((at, ruling)) = line.settled
            && at == began_us
        {
            return self.kept_call_result(request, "settled", ruling);
        }
        // A kept name may never have reached normal judgement. Evaluate
        // its own captured classification, never the callback's rendered
        // name, and do not turn an in-flight read into an unread fallback.
        let pending = {
            let ruled = self.ruled();
            ruled
                .waits_until(began_us, Some(&line.opening), &self.kept.bars)
                .is_some_and(|until| Instant::now() < until)
                || (self.late() == LateRule::On
                    && !ruled.start_calls_now(
                        request,
                        began_us,
                        Some(&line.opening),
                        &self.kept.bars,
                        self.kept.more,
                    )
                    && ruled
                        .late_waits_until(request, began_us, &self.kept.bars)
                        .is_some_and(|until| Instant::now() < until))
        };
        if pending {
            return self.kept_call_result(request, "pending", Some(false));
        }
        let ruling = self
            .rule_on(request, began_us, Some(line.opening), false)
            .map(|(_, ruling)| ruling.is_ok());
        self.kept_call_result(request, "evaluated", ruling)
    }

    /// A diagnostic for this lookup, not a second main-rule row or a
    /// final answer verdict: independent admission may still let it out.
    fn kept_call_result(&self, request: u64, source: &str, ruling: Option<bool>) -> Option<bool> {
        let decision = match ruling {
            Some(true) => "call",
            Some(false) => "refused",
            None => "no_steps",
        };
        self.kept.say(format!(
            "lamp-voice second: request {request}: kept name rule: decision={decision} source={source} (LAMP_NAME_WORDS)"
        ));
        ruling
    }

    /// [`Self::rule`] with `request`'s own words' opening as `line`.
    fn rule_on(
        &self,
        request: u64,
        began_us: u64,
        line: Option<Opening>,
        journal: bool,
    ) -> Option<(f32, Result<Path, Refused>)> {
        // Sure hearings since the last line that fell in no line: the voice
        // took none for them, and no hearing opens a call without one.
        let no_line = if journal {
            self.ruled().no_line(began_us)
        } else {
            Vec::new()
        };
        for score in no_line {
            eprintln!(
                "{}",
                ruled(None, Err(Refused::NoLine), score, None, &Read::None, 0)
            );
        }
        // The anchored check's shadow (#9697), read before the rule takes
        // a read still out as late: said after the line's own lines.
        let (anchored, line_end) = {
            let ruled = self.ruled();
            (
                ruled.anchored(request, began_us, &self.kept.bars),
                ruled.line_end_of(request),
            )
        };
        let first = self.ruled().rule(began_us, line.as_ref(), &self.kept.bars);
        let after_ms = lamp_ipc::monotonic_us().saturating_sub(began_us) / 1_000;
        // The two more steps (`LAMP_NAME_WORDS_MORE`): off, the rule's own
        // ruling as before. Journalled only, it still stands, and a second
        // line says theirs. On, theirs: on the hearing's best over the
        // line's own sound, also when no step of the first 2.5 s is kept.
        let early = match self.kept.more {
            More::Off => first,
            more => {
                let whole = match (self.ruled().whole(request, began_us), first) {
                    (Some(whole), Some((score, _, _))) => Some(whole.max(score)),
                    (whole, first) => whole.or(first.map(|(score, _, _)| score)),
                };
                whole.and_then(|whole| {
                    let read = first.map_or(Read::None, |(_, _, read)| read);
                    let theirs = decide_more(
                        whole,
                        line.as_ref(),
                        read.opening(),
                        &self.kept.bars,
                        more.another(),
                    );
                    if more.rules() {
                        Some((whole, theirs, read))
                    } else {
                        if journal {
                            eprintln!(
                                "{}",
                                more_shadowed(
                                    request,
                                    theirs,
                                    whole,
                                    first.map(|(_, ruling, _)| ruling)
                                )
                            );
                        }
                        first
                    }
                })
            }
        };
        if journal && let Some((score, ruling, read)) = early {
            eprintln!(
                "{}",
                ruled(Some(request), ruling, score, line.as_ref(), &read, after_ms)
            );
        }
        // `LAMP_NAME_WORDS_LATE`: a line its start makes no call, or that
        // has no step there, has its late hearings ruled, each on its own
        // window and its own words. A call there is the line's.
        // Its shadow rules them the same with what is in hand, changing
        // nothing, says so as `path=late shadow`, and the line's ruling
        // stands.
        let say = |late: &super::name_rule::Late, shadow: bool| {
            if !journal {
                return;
            }
            let now = lamp_ipc::monotonic_us();
            eprintln!(
                "{}",
                ruled_late(
                    request,
                    late,
                    now.saturating_sub(late.at_us) / 1_000,
                    late.at_us.saturating_sub(began_us) / 1_000,
                    shadow,
                )
            );
        };
        let late = match (early, self.late()) {
            (Some((_, Ok(_), _)), _) | (_, LateRule::Off) => None,
            (_, LateRule::Shadow) => {
                let shadow = self.ruled().shadow_late(request, began_us, &self.kept.bars);
                if let Some(shadow) = &shadow {
                    say(shadow, true);
                }
                None
            }
            (_, LateRule::On) => {
                let late = self.ruled().rule_late(request, began_us, &self.kept.bars);
                late.inspect(|late| say(late, false))
            }
        };
        let now = lamp_ipc::monotonic_us();
        if journal {
            for anchored in &anchored {
                eprintln!("{}", anchored_line(request, anchored, line_end, now));
            }
        }
        let ruling = match (early, late) {
            (_, Some(late)) if late.ruling.is_ok() => Some((late.score, late.ruling)),
            (Some((score, ruling, _)), _) => Some((score, ruling)),
            (None, Some(late)) => Some((late.score, late.ruling)),
            (None, None) => None,
        };
        if journal
            && let Some(kept) = held(&self.kept.kept_lines)
                .iter_mut()
                .find(|kept| kept.request == request && Some(kept.opening) == line)
        {
            kept.settled = Some((began_us, ruling.map(|(_, result)| result.is_ok())));
        }
        ruling
    }

    /// The running state, for a test to set up or look at.
    #[cfg(test)]
    pub fn with_ruled<R>(&self, with: impl FnOnce(&mut Ruled, &Bars) -> R) -> R {
        with(&mut self.ruled(), &self.kept.bars)
    }

    /// Second reads that came too late, and that failed, so far.
    pub fn missed(&self) -> (u64, u64) {
        let ruled = self.ruled();
        (ruled.late, ruled.failed)
    }
}

impl Drop for Ruler {
    fn drop(&mut self) {
        if !self.owns {
            return;
        }
        // No second read outlives the voice.
        self.retire_all();
        self.stop.store(true, Ordering::Relaxed);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// One wake segment read alone: the stream opened, the sound given whole,
/// and what its words open with. The words go no further than here. Ended
/// (`live` false), it sends nothing more: each block goes under `live`'s
/// lock, so the one that ended it knows none follows.
async fn second_read(listening: Listening, sound: Vec<i16>, live: &Mutex<bool>) -> Read {
    let Ok(listener) = listening.await else {
        return Read::Failed;
    };
    for block in sound.chunks(lamp_audio::CAPTURE_SAMPLES) {
        // `send` never waits: a full queue refuses the block and keeps
        // nothing of it, so it is offered again until taken.
        loop {
            let sent = {
                let live = live.lock().unwrap_or_else(|e| e.into_inner());
                if !*live {
                    return Read::None;
                }
                listener.send(block)
            };
            match sent {
                Ok(()) => break,
                Err(net::Error::Protocol(_)) => tokio::time::sleep(QUEUE_FULL_WAIT).await,
                Err(_) => return Read::Failed,
            }
        }
    }
    if !*live.lock().unwrap_or_else(|e| e.into_inner()) {
        return Read::None;
    }
    match listener.finish_aside().await {
        Ok(words) => Read::Back(opening(&words)),
        Err(_) => Read::Failed,
    }
}

/// The reader: each step as it comes, dated by this process's clock, until
/// `stop`. A bus that fails is said once and tried again.
/// The journal's line for a line given up for a newer one while its rule
/// waited ([`Ruler::turn_dropped`]): what its finished rule made of it, in
/// codes and a score only.
fn given_up_ruled(request: u64, call: Option<(f32, Path)>, still: bool) -> String {
    let ruled = match call {
        Some((score, path)) => format!(
            "a call path={} score={score:.3}, kept for the line after it",
            path.as_str()
        ),
        None if still => "no call".to_owned(),
        None => "retired meanwhile, no call kept".to_owned(),
    };
    format!(
        "lamp-voice second: request {request}: name words: given up for a newer line while its rule waited: {ruled} ({ENVIRONMENT})"
    )
}

fn read(mut steps: lamp_bus::Subscriber, kept: &Kept, stop: &AtomicBool) {
    let mut failing = false;
    while !stop.load(Ordering::Relaxed) {
        match steps.recv(READ_EVERY) {
            Ok(Some(message)) => {
                failing = false;
                let Ok(step) = message.parse::<lamp_msgs::NameHeard>() else {
                    continue;
                };
                let now_us = lamp_ipc::monotonic_us();
                let now_ms = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis().try_into().unwrap_or(u64::MAX));
                // Its publisher's monotonic clock is its own: dated by the
                // wall clock both share.
                let ago_ms =
                    now_ms.saturating_sub(message.header.at_unix_ms) + u64::from(step.ago_ms);
                kept.ruled.lock().unwrap_or_else(|e| e.into_inner()).step(
                    now_us.saturating_sub(ago_ms * 1_000),
                    step.score,
                    &kept.bars,
                );
            }
            Ok(None) => failing = false,
            Err(why) => {
                if !failing {
                    eprintln!(
                        "lamp-voice second: lamp-name's steps cannot be read: {why}; trying again ({ENVIRONMENT})"
                    );
                    failing = true;
                }
                std::thread::sleep(READ_EVERY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::future::BoxFuture;

    /// A speech to text that takes any sound and, `after` its end is asked
    /// for, gives `words`; or never answers.
    struct Fake {
        words: Option<&'static str>,
        after: Duration,
        taken: Arc<Mutex<Vec<usize>>>,
        /// Its queue is full, refusing every block, until then.
        full_until: Option<tokio::time::Instant>,
    }

    impl Listener for Fake {
        fn send(&self, samples: &[i16]) -> net::Result<()> {
            if self
                .full_until
                .is_some_and(|until| tokio::time::Instant::now() < until)
            {
                return Err(net::Error::Protocol("queue full"));
            }
            self.taken.lock().unwrap().push(samples.len());
            Ok(())
        }
        fn finish(self: Box<Self>, _request: u64) -> BoxFuture<'static, net::Result<String>> {
            Box::pin(async move {
                tokio::time::sleep(self.after).await;
                match self.words {
                    Some(words) => Ok(words.to_owned()),
                    None => std::future::pending().await,
                }
            })
        }
    }

    fn fake(
        words: Option<&'static str>,
        after_ms: u64,
        taken: &Arc<Mutex<Vec<usize>>>,
    ) -> impl Fn() -> Listening {
        fake_full(words, after_ms, None, taken)
    }

    /// [`fake`], whose queue refuses every block for `full_ms` from when
    /// the read is asked for.
    fn fake_full(
        words: Option<&'static str>,
        after_ms: u64,
        full_ms: Option<u64>,
        taken: &Arc<Mutex<Vec<usize>>>,
    ) -> impl Fn() -> Listening {
        let taken = Arc::clone(taken);
        move || {
            let listener: Box<dyn Listener> = Box::new(Fake {
                words,
                after: Duration::from_millis(after_ms),
                taken: Arc::clone(&taken),
                full_until: full_ms
                    .map(|ms| tokio::time::Instant::now() + Duration::from_millis(ms)),
            });
            Box::pin(async move { Ok(listener) })
        }
    }

    /// The rule's second-read lines said so far.
    fn reads_said(ruler: &Ruler) -> Vec<String> {
        ruler
            .kept
            .said
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.contains("second read:"))
            .cloned()
            .collect()
    }

    /// The ms a read line says it ended at.
    fn said_at_ms(line: &str) -> u64 {
        line.rsplit(" at ")
            .next()
            .and_then(|rest| rest.split(' ').next())
            .and_then(|ms| ms.parse().ok())
            .unwrap()
    }

    /// A line begun at 10.0 s whose name's score rose at 10.5 s to `top`,
    /// its turn's sound to 11.5 s given, and its own words `line`.
    fn line(ruler: &Ruler, listen: impl Fn() -> Listening, top: f32, line: &str) {
        ruler.step(10_500_000, 0.35);
        ruler.step(10_580_000, top);
        ruler.sound_heard_by(&listen, 7, &vec![3; 16_000 * 18 / 10], 11_500_000);
        ruler.words(7, line);
    }

    /// The bus takes a subscriber's name only as `[a-z][a-z0-9_]{0,31}`; with
    /// a hyphen the subscription is refused, and the words rule then stays off
    /// for the whole run, said once in the journal (#9697: `second-name-steps`
    /// on build 18572). The bus's own check is reached through a real bus.
    #[test]
    fn the_rule_subscribes_under_a_name_the_bus_takes() {
        // Short: a subscriber's socket path must fit a Unix socket address.
        let root = std::path::PathBuf::from("/tmp").join(format!("lvr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let subscribe = |name: &str| {
            bus.subscribe_typed(
                lamp_msgs::NameHeard::STEP_TOPIC,
                name,
                lamp_msgs::NameHeard::TYPE,
            )
            .map(|_| ())
        };
        let taken = subscribe(SUBSCRIBER).map_err(|why| why.to_string());
        let refused = subscribe("second-name-steps").err();
        drop(bus);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(taken, Ok(()), "the bus refuses {SUBSCRIBER:?}");
        let refused = refused.expect("the old name is refused");
        assert_eq!(
            refused.kind(),
            std::io::ErrorKind::InvalidInput,
            "{refused}"
        );
    }

    /// The second read is sent whole on a stream of its own, the line waits
    /// for its answer, and the call opens after it: here 300 ms after the
    /// read was sent.
    #[tokio::test(start_paused = true)]
    async fn a_line_waits_for_its_segments_read_and_is_a_call_by_it() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        let began = tokio::time::Instant::now();
        line(
            &ruler,
            fake(Some("Hey Lamp."), 300, &taken),
            0.62,
            "Halem, what time is it?",
        );
        ruler.settle(7, 10_000_000).await;
        let waited = began.elapsed();
        assert!(
            waited >= Duration::from_millis(300) && waited < Duration::from_millis(340),
            "{waited:?}"
        );
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.62, Ok(Path::Segment))));
        // 1.4 s before the first step at 0.3 is before the turn's sound,
        // which began at 9.7 s: from there to 10.95 s, in 10 ms blocks.
        let taken = taken.lock().unwrap();
        assert_eq!(taken.iter().sum::<usize>(), 16 * 1_250);
        assert!(
            taken
                .iter()
                .all(|block| *block <= lamp_audio::CAPTURE_SAMPLES)
        );
        assert_eq!(ruler.missed(), (0, 0));
    }

    /// A second read that never answers: the line waits 3.0 s from when it
    /// was sent and no longer, and is no call; counted late.
    #[tokio::test(start_paused = true)]
    async fn a_second_read_that_never_answers_is_waited_for_3_s_and_is_no_call() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        let began = tokio::time::Instant::now();
        line(&ruler, fake(None, 0, &taken), 0.95, "What time is it?");
        ruler.settle(7, 10_000_000).await;
        let waited = began.elapsed();
        assert!(
            waited >= Duration::from_millis(3_000) && waited < Duration::from_millis(3_040),
            "{waited:?}"
        );
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        assert_eq!(ruler.missed(), (1, 0));
        // Its words coming after all change nothing.
        ruler.with_ruled(|ruled, _| ruled.back(10_500_000, Read::Back(opening("Hey Lamp"))));
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
    }

    /// A read that answers 4 s after it was asked for, past the 3 s wait:
    /// ruled late and no call, and what it then says changes nothing; it is
    /// only measured (#9697, 11 Dec).
    #[tokio::test(start_paused = true)]
    async fn a_read_back_after_its_wait_is_still_late_and_only_measured() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        line(
            &ruler,
            fake(Some("Hey Lamp"), 4_000, &taken),
            0.95,
            "What time is it?",
        );
        ruler.settle(7, 10_000_000).await;
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        let sent = taken.lock().unwrap().iter().sum::<usize>();
        // Past the wait, and past when its words came: still late, and no
        // more of its sound was sent.
        tokio::time::sleep(Duration::from_millis(2_000)).await;
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        assert_eq!(ruler.missed(), (1, 0));
        assert_eq!(taken.lock().unwrap().iter().sum::<usize>(), sent);
    }

    /// The Reviewer-lead's P2-2 on #10279: a read still sending at its 3 s
    /// wait (its queue full to 4 s) is marked ended there, so it sends no
    /// block after, though the queue takes them from 4 s: it gives up, and
    /// says so.
    #[tokio::test(start_paused = true)]
    async fn a_late_read_still_sending_sends_nothing_more_and_says_it_gave_up() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        line(
            &ruler,
            fake_full(Some("Hey Lamp"), 0, Some(4_000), &taken),
            0.95,
            "What time is it?",
        );
        ruler.settle(7, 10_000_000).await;
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        assert!(taken.lock().unwrap().is_empty());
        let said = reads_said(&ruler);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("late past 3000 ms, then given up at 30"),
            "{said:?}"
        );
    }

    /// The Reviewer-lead's P2-1 on #10279: a read whose turn ends before it
    /// answers still says a line. Late (asked 3 s before, its words due at
    /// 6 s, its turn retired at 4 s): late past 3000 ms, then ended
    /// unanswered at 4000 ms. In time (its words due at 2 s, its turn
    /// retired at 0.5 s): ended unanswered at 500 ms.
    #[tokio::test(start_paused = true)]
    async fn a_read_ended_with_its_turn_still_says_a_line() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        line(
            &ruler,
            fake(Some("Hey Lamp"), 6_000, &taken),
            0.95,
            "What time is it?",
        );
        ruler.settle(7, 10_000_000).await;
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        tokio::time::sleep(Duration::from_millis(1_000)).await;
        ruler.retire(7);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let said = reads_said(&ruler);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("late past 3000 ms, then ended unanswered at "),
            "{said:?}"
        );
        assert!((4_000..4_100).contains(&said_at_ms(&said[0])), "{said:?}");
        // Its words, due at 6 s, say nothing more.
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        assert_eq!(reads_said(&ruler).len(), 1);

        let ruler = Ruler::unread(Bars::FROZEN);
        line(
            &ruler,
            fake(Some("Hey Lamp"), 2_000, &taken),
            0.95,
            "What time is it?",
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        ruler.retire(7);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let said = reads_said(&ruler);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(": ended unanswered at "), "{said:?}");
        assert!(!said[0].contains("late past"), "{said:?}");
        assert!((500..600).contains(&said_at_ms(&said[0])), "{said:?}");
    }

    /// A stream that cannot be opened: no wait, no call, counted failed.
    #[tokio::test(start_paused = true)]
    async fn a_second_read_that_fails_is_no_call_and_holds_nothing_up() {
        let ruler = Ruler::unread(Bars::FROZEN);
        let began = tokio::time::Instant::now();
        let refused = || -> Listening { Box::pin(async { Err(net::Error::Transport("connect")) }) };
        line(&ruler, refused, 0.95, "What time is it?");
        ruler.settle(7, 10_000_000).await;
        assert!(began.elapsed() < Duration::from_millis(40));
        assert_eq!(
            ruler.rule(7, 10_000_000),
            Some((0.95, Err(Refused::NoPath)))
        );
        assert_eq!(ruler.missed(), (0, 1));
    }

    /// Sure, and the line's own words, wait for nothing.
    #[tokio::test(start_paused = true)]
    async fn sure_and_the_lines_own_words_wait_for_no_read() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::FROZEN);
        let began = tokio::time::Instant::now();
        line(&ruler, fake(None, 0, &taken), 0.9995, "What time is it?");
        ruler.settle(7, 10_000_000).await;
        assert_eq!(began.elapsed(), Duration::ZERO);
        assert!(
            taken.lock().unwrap().is_empty(),
            "no read for a sure hearing"
        );
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.9995, Ok(Path::Sure))));
        // Under the segment's bar: the line's words alone.
        let ruler = Ruler::unread(Bars::FROZEN);
        ruler.step(10_500_000, 0.2);
        ruler.sound_heard_by(fake(None, 0, &taken), 7, &vec![3; 16_000 * 2], 11_500_000);
        ruler.words(7, "Hey Lamp, what time is it?");
        ruler.settle(7, 10_000_000).await;
        assert_eq!(began.elapsed(), Duration::ZERO);
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.2, Ok(Path::Line))));
        // Another request's words are not this line's.
        assert_eq!(ruler.rule(8, 10_000_000), Some((0.2, Err(Refused::NoPath))));
    }

    /// Reviewer-three's P2 on #9732 and the first builder's ruling: only a
    /// line the second read decides waits for it. A read sent at 0.62 and
    /// never answered holds up neither a hearing that became sure after it
    /// was sent, nor a line whose own words open with the call, a
    /// vowel-only word and the name, or "OK Lamp"; and it is not counted
    /// late.
    #[tokio::test(start_paused = true)]
    async fn a_line_its_score_or_own_words_decide_waits_for_no_second_read_already_sent() {
        for (later, words, ruling) in [
            (Some(0.9995), "What time is it?", (0.9995, Ok(Path::Sure))),
            (None, "Hey Lamp, what time is it?", (0.62, Ok(Path::Line))),
            (
                None,
                "A lamp, what time is it?",
                (0.62, Ok(Path::LineVowel)),
            ),
            (None, "OK Lamp, lights on.", (0.62, Err(Refused::OkLamp))),
        ] {
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = Ruler::unread(Bars::DEFAULT);
            let began = tokio::time::Instant::now();
            line(&ruler, fake(None, 0, &taken), 0.62, words);
            tokio::task::yield_now().await;
            assert!(!taken.lock().unwrap().is_empty(), "the read was sent");
            if let Some(sure) = later {
                ruler.step(10_900_000, sure);
            }
            ruler.settle(7, 10_000_000).await;
            assert_eq!(began.elapsed(), Duration::ZERO, "{words}");
            assert_eq!(ruler.rule(7, 10_000_000), Some(ruling), "{words}");
            assert_eq!(ruler.missed(), (0, 0), "{words}");
        }
    }

    /// A speech to text whose stream opens `after`, and whose queue is full
    /// while `full`.
    struct Slow {
        full: Arc<AtomicBool>,
        taken: Arc<Mutex<Vec<usize>>>,
    }

    impl Listener for Slow {
        fn send(&self, samples: &[i16]) -> net::Result<()> {
            if self.full.load(Ordering::SeqCst) {
                return Err(net::Error::Protocol("the queue is full"));
            }
            self.taken.lock().unwrap().push(samples.len());
            Ok(())
        }
        fn finish(self: Box<Self>, _request: u64) -> BoxFuture<'static, net::Result<String>> {
            Box::pin(async { Ok("Hey Lamp".to_owned()) })
        }
    }

    fn slow(
        after_ms: u64,
        full: &Arc<AtomicBool>,
        taken: &Arc<Mutex<Vec<usize>>>,
    ) -> impl Fn() -> Listening {
        let (full, taken) = (Arc::clone(full), Arc::clone(taken));
        move || {
            let listener: Box<dyn Listener> = Box::new(Slow {
                full: Arc::clone(&full),
                taken: Arc::clone(&taken),
            });
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(after_ms)).await;
                Ok(listener)
            })
        }
    }

    /// Reviewer-three's P2 on #9732: a second read whose stream is still
    /// opening, or whose queue is full, sends nothing once its turn is
    /// retired, a mute or a privacy change comes, or the ruler goes; and
    /// its result puts no evidence back.
    #[tokio::test(start_paused = true)]
    async fn an_ended_second_read_sends_nothing_more_and_restores_nothing() {
        for full_queue in [false, true] {
            for how in ["retire", "mute", "privacy change", "drop"] {
                let taken = Arc::new(Mutex::new(Vec::new()));
                let full = Arc::new(AtomicBool::new(full_queue));
                let ruler = Ruler::unread(Bars::DEFAULT);
                let opens_after = if full_queue { 0 } else { 50 };
                line(
                    &ruler,
                    slow(opens_after, &full, &taken),
                    0.62,
                    "What time is it?",
                );
                // The opening is asked for, or the full queue was tried.
                tokio::time::sleep(Duration::from_millis(30)).await;
                assert!(taken.lock().unwrap().is_empty());
                let mut ruler = Some(ruler);
                match how {
                    "retire" => ruler.as_ref().unwrap().retire(7),
                    "mute" => ruler.as_ref().unwrap().privacy(true, false),
                    "privacy change" => ruler.as_ref().unwrap().privacy(false, true),
                    _ => drop(ruler.take()),
                }
                // The stream opens and its queue empties: too late.
                full.store(false, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(500)).await;
                assert_eq!(
                    taken.lock().unwrap().iter().sum::<usize>(),
                    0,
                    "{how}, full queue {full_queue}: sound was sent after it"
                );
                if let Some(ruler) = ruler {
                    let began = tokio::time::Instant::now();
                    ruler.settle(7, 10_000_000).await;
                    assert_eq!(began.elapsed(), Duration::ZERO, "{how}");
                    assert_eq!(
                        ruler.rule(7, 10_000_000),
                        Some((0.62, Err(Refused::NoPath))),
                        "{how}"
                    );
                    assert_eq!(ruler.missed(), (0, 0), "{how}");
                    // While private no sound is kept, so none is read.
                    if how == "mute" {
                        ruler.step(20_500_000, 0.62);
                        ruler.sound_heard_by(
                            slow(0, &full, &taken),
                            8,
                            &vec![3; 16_000 * 2],
                            21_500_000,
                        );
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        assert_eq!(taken.lock().unwrap().iter().sum::<usize>(), 0);
                    }
                }
            }
        }
    }

    /// #9697 (the busy room on 11 Dec, requests 103 and 158): a line whose
    /// rule waits on its segment's read, given up for a newer line about a
    /// second in, its turn dropped. Its rule finishes on its own when the
    /// read is back, and its call is kept, once, for the line after it.
    #[tokio::test(start_paused = true)]
    async fn a_line_given_up_while_its_rule_waits_is_ruled_and_its_call_kept_for_the_next() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Arc::new(Ruler::unread(Bars::FROZEN));
        line(
            &ruler,
            fake(Some("Hey Lamp."), 1_000, &taken),
            0.62,
            "Halem, what time is it?",
        );
        let settling = tokio::spawn({
            let ruler = Arc::clone(&ruler);
            async move { ruler.settle(7, 10_000_000).await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        // The next line begins: the turn before it is retired for it, then
        // dropped, its task with it.
        ruler.retire_for_a_newer_line(7);
        settling.abort();
        ruler.turn_dropped(7);
        assert!(ruler.take_dropped().is_empty());
        tokio::time::sleep(Duration::from_millis(1_000)).await;
        assert_eq!(ruler.take_dropped(), vec![(10_000_000, 0.62)]);
        assert!(ruler.take_dropped().is_empty());
        assert_eq!(ruler.missed(), (0, 0));
    }

    /// Two lines given up within the 3 s (Reviewer 1's P3 on #10288): the
    /// second's finish neither takes the first's place nor ends its read,
    /// and each keeps its own call.
    #[tokio::test(start_paused = true)]
    async fn two_lines_given_up_within_the_wait_each_keep_their_call() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Arc::new(Ruler::unread(Bars::FROZEN));
        let listen = fake(Some("Hey Lamp."), 1_000, &taken);
        line(&ruler, &listen, 0.62, "Halem, what time is it?");
        let settling = tokio::spawn({
            let ruler = Arc::clone(&ruler);
            async move { ruler.settle(7, 10_000_000).await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        ruler.retire_for_a_newer_line(7);
        settling.abort();
        ruler.turn_dropped(7);
        // The next line, 3 s on, as the first.
        ruler.step(13_500_000, 0.35);
        ruler.step(13_580_000, 0.62);
        ruler.sound_heard_by(&listen, 8, &vec![3; 16_000 * 18 / 10], 14_500_000);
        ruler.words(8, "Halem, what time is it?");
        let settling = tokio::spawn({
            let ruler = Arc::clone(&ruler);
            async move { ruler.settle(8, 13_000_000).await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        ruler.retire_for_a_newer_line(8);
        settling.abort();
        ruler.turn_dropped(8);
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        assert_eq!(
            ruler.take_dropped(),
            vec![(10_000_000, 0.62), (13_000_000, 0.62)]
        );
        assert_eq!(ruler.missed(), (0, 0));
    }

    /// A stop, a mute or a privacy change while a given-up line's rule
    /// finishes retires it: its read ends, and no call is kept.
    #[tokio::test(start_paused = true)]
    async fn a_given_up_line_stopped_while_its_rule_finishes_keeps_no_call() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Arc::new(Ruler::unread(Bars::FROZEN));
        line(
            &ruler,
            fake(Some("Hey Lamp."), 1_000, &taken),
            0.62,
            "Halem, what time is it?",
        );
        let settling = tokio::spawn({
            let ruler = Arc::clone(&ruler);
            async move { ruler.settle(7, 10_000_000).await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        ruler.retire_for_a_newer_line(7);
        settling.abort();
        ruler.turn_dropped(7);
        tokio::time::sleep(Duration::from_millis(200)).await;
        ruler.retire(8);
        tokio::time::sleep(Duration::from_millis(1_000)).await;
        assert!(ruler.take_dropped().is_empty());
    }

    /// A newer line's start keeps the read of a line whose rule waits: a
    /// turn kept running (for a coming name) rules on it itself, as before,
    /// and nothing is kept for the next line. A turn dropped with its rule
    /// done already leaves nothing to finish.
    #[tokio::test(start_paused = true)]
    async fn a_newer_lines_start_leaves_a_waiting_lines_read_to_its_own_rule() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Arc::new(Ruler::unread(Bars::FROZEN));
        line(
            &ruler,
            fake(Some("Hey Lamp."), 1_000, &taken),
            0.62,
            "Halem, what time is it?",
        );
        let settling = tokio::spawn({
            let ruler = Arc::clone(&ruler);
            async move { ruler.settle(7, 10_000_000).await }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        ruler.retire_for_a_newer_line(7);
        settling.await.unwrap();
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.62, Ok(Path::Segment))));
        ruler.turn_dropped(7);
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        assert!(ruler.take_dropped().is_empty());
        assert_eq!(ruler.missed(), (0, 0));
    }

    /// A read's own turn retired takes it; an older turn retired does not.
    #[tokio::test(start_paused = true)]
    async fn retiring_an_older_turn_leaves_the_turn_in_hands_read() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = Ruler::unread(Bars::DEFAULT);
        line(
            &ruler,
            fake(Some("Hey Lamp."), 300, &taken),
            0.62,
            "Halem, what time is it?",
        );
        ruler.retire(6);
        ruler.settle(7, 10_000_000).await;
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.62, Ok(Path::Segment))));
    }

    /// #9697: the two more steps, on the production caller. Off and
    /// journalled only, a line is ruled on its first 2.5 s as before; on,
    /// on its best over its own sound, to the last sample the voice sent for
    /// it, and a greeting and another name in its own words is a call from
    /// 0.95. A step after the line's own sound, while it waits to be ruled,
    /// is not its; neither is any once its turn is retired or another
    /// request's sound came. No step at all is still no hearing.
    #[tokio::test(start_paused = true)]
    async fn the_more_steps_rule_on_the_lines_own_sound_only_when_on() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let another = "Hey Sam, what time is it?";
        // (steps, the line's sound end, words) -> the ruling off, shadow, on.
        let ruled = |more: More, steps: &[(u64, f32)], end_us: u64, words: &str| {
            let ruler = Ruler::unread_more(Bars::DEFAULT, more);
            ruler.sound_heard_by(fake(None, 0, &taken), 7, &[3; 1_600], end_us);
            for (at, score) in steps {
                ruler.step(*at, *score);
            }
            ruler.words(7, words);
            ruler.rule(7, 10_000_000)
        };
        let all = |steps: &[(u64, f32)], end_us: u64, words: &str| {
            [More::Off, More::Shadow, More::On].map(|more| ruled(more, steps, end_us, words))
        };
        let no = |score| Some((score, Err(Refused::NoPath)));
        let call = |score| Some((score, Ok(Path::LineAnother)));
        // A late peak inside the line's own sound (it ends at 14 s).
        let late = [(10_100_000, 0.2), (13_500_000, 0.97)];
        assert_eq!(
            all(&late, 14_000_000, another),
            [no(0.2), no(0.2), call(0.97)]
        );
        // The line's sound ended at 11 s: the 0.97 at 13.5 s is a later
        // sound's, heard while the line waited for its words.
        assert_eq!(all(&late, 11_000_000, another), [no(0.2), no(0.2), no(0.2)]);
        // Under the bar, or other words: no call.
        let low = [(10_100_000, 0.2), (13_500_000, 0.94)];
        assert_eq!(all(&low, 14_000_000, another)[2], no(0.94));
        assert_eq!(all(&late, 14_000_000, "What time is it?")[2], no(0.97));
        assert_eq!(
            all(&[(13_500_000, 0.9995)], 14_000_000, "OK Lamp, lights on.")[2],
            Some((0.9995, Err(Refused::OkLamp)))
        );
        // No step in the first 2.5 s: off and shadow have no hearing to rule
        // on, as before; on rules on the line's own later step.
        let after = [(13_500_000, 0.97)];
        assert_eq!(all(&after, 14_000_000, another), [None, None, call(0.97)]);
        // No step at all in the line's sound: no hearing either way.
        assert_eq!(
            all(&[(16_000_000, 0.97)], 14_000_000, another),
            [None, None, None]
        );
        // A long line: its first step has left the 20 s kept by the time a
        // later one of its own is in.
        let long = [(10_100_000, 0.2), (33_000_000, 0.97), (34_500_000, 0.1)];
        assert_eq!(all(&long, 34_600_000, another), [None, None, call(0.97)]);
        // A retired turn, and another request's sound after the line's: its
        // window only.
        let ruler = Ruler::unread_more(Bars::DEFAULT, More::On);
        ruler.sound_heard_by(fake(None, 0, &taken), 7, &[3; 1_600], 14_000_000);
        ruler.step(10_100_000, 0.2);
        ruler.step(13_500_000, 0.97);
        ruler.words(7, another);
        ruler.retire(7);
        assert_eq!(ruler.rule(7, 10_000_000), no(0.2));
        let ruler = Ruler::unread_more(Bars::DEFAULT, More::On);
        ruler.sound_heard_by(fake(None, 0, &taken), 7, &[3; 1_600], 14_000_000);
        ruler.sound_heard_by(fake(None, 0, &taken), 8, &[3; 1_600], 15_000_000);
        ruler.step(10_100_000, 0.2);
        ruler.step(13_500_000, 0.97);
        ruler.words(7, another);
        assert_eq!(ruler.rule(7, 10_000_000), no(0.2));
    }

    /// Play 128 on lamp-dbda's c arm (9 Dec, #9697): the voice's line began
    /// 1.6 s before the call, so lamp-name's steps for it, to 0.914, came
    /// 3.4 s into the line, past its first 2.5 s. Here: a line begun at
    /// 10.0 s, a weak step at 11.0 s or none, the call's steps from 13.4 s,
    /// the turn's sound to 16.5 s.
    const PLAY_128: [(u64, f32); 5] = [
        (13_400_000, 0.45),
        (13_600_000, 0.61),
        (13_800_000, 0.89),
        (13_900_000, 0.914),
        (14_200_000, 0.55),
    ];
    /// What the line's own words open with: not the call.
    const OTHER_WORDS: &str = "So the thing is, hey lamp, what time is it?";

    /// A line begun at 10.0 s with `steps`, its turn's last 5 s of sound to
    /// 16.5 s, and its own words `line`; the switch as `late` says.
    fn late_line(
        late: LateRule,
        listen: impl Fn() -> Listening,
        steps: &[(u64, f32)],
        line: &str,
    ) -> Ruler {
        let ruler = Ruler::unread(Bars::FROZEN);
        ruler.ruling_late(late);
        for (at, score) in steps {
            ruler.step(*at, *score);
        }
        ruler.sound_heard_by(&listen, 7, &vec![3; 16_000 * 5], 16_500_000);
        ruler.words(7, line);
        ruler
    }

    /// Play 128's shape. Off, as on the lamp: with no step in the line's
    /// first 2.5 s nothing is ruled, and with a weak one only it is. On, the
    /// late hearing is ruled on its own window and its own segment's second
    /// read, cut from its own sound, and the line waits for that read; its
    /// call is the line's.
    #[tokio::test(start_paused = true)]
    async fn play_128s_late_call_is_ruled_on_its_own_words_and_is_the_lines() {
        let weak = [&[(11_000_000, 0.31)][..], &PLAY_128[..]].concat();
        for (steps, off) in [
            (&PLAY_128[..], None),
            (&weak[..], Some((0.31, Err(Refused::NoPath)))),
        ] {
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = late_line(
                LateRule::Off,
                fake(Some("Hey Lamp."), 300, &taken),
                steps,
                OTHER_WORDS,
            );
            ruler.settle(7, 10_000_000).await;
            assert_eq!(ruler.rule(7, 10_000_000), off, "off: {steps:?}");

            let taken = Arc::new(Mutex::new(Vec::new()));
            let began = tokio::time::Instant::now();
            let ruler = late_line(
                LateRule::On,
                fake(Some("Hey Lamp."), 300, &taken),
                steps,
                OTHER_WORDS,
            );
            ruler.settle(7, 10_000_000).await;
            let waited = began.elapsed();
            assert!(
                waited >= Duration::from_millis(300) && waited < Duration::from_millis(340),
                "{waited:?}"
            );
            assert_eq!(
                ruler.rule(7, 10_000_000),
                Some((0.914, Ok(Path::Segment))),
                "on: {steps:?}"
            );
            // Its own sound: 1.4 s before its first step at the bar
            // (13.4 s) to 0.45 s after.
            assert_eq!(taken.lock().unwrap().iter().sum::<usize>(), 16 * 1_850);
            assert_eq!(ruler.missed(), (0, 0));
        }
    }

    /// qt1's request 252 (11 Dec, #9697): a long room line with a late
    /// hearing whose segment needs its second read, and a later one sure by
    /// its score. The sure one is the line's call at once: the line waits
    /// for no read still out, as in a busy room the next line begins about
    /// a second after this one's words and drops a line still waiting. The
    /// read not waited for is not counted late.
    #[tokio::test(start_paused = true)]
    async fn a_sure_late_call_waits_for_no_other_late_read() {
        let steps = [&PLAY_128[..], &[(16_200_000, 1.0)][..]].concat();
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = late_line(
            LateRule::On,
            fake(Some("Hey Lamp."), 2_000, &taken),
            &steps,
            OTHER_WORDS,
        );
        let began = tokio::time::Instant::now();
        ruler.settle(7, 10_000_000).await;
        assert_eq!(began.elapsed(), Duration::ZERO);
        assert_eq!(ruler.rule(7, 10_000_000), Some((1.0, Ok(Path::Sure))));
        assert_eq!(ruler.missed(), (0, 0));
        assert_eq!(
            waits_for_no_late_read(7, Path::Sure, 1),
            "lamp-voice second: request 7: name words: a late call in hand: path=sure reads_not_waited=1 (LAMP_NAME_WORDS_LATE)"
        );

        // With no sure one, the line still waits for the read it needs.
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = late_line(
            LateRule::On,
            fake(Some("Hey Lamp."), 2_000, &taken),
            &PLAY_128,
            OTHER_WORDS,
        );
        let began = tokio::time::Instant::now();
        ruler.settle(7, 10_000_000).await;
        assert!(began.elapsed() >= Duration::from_millis(2_000));
        assert_eq!(ruler.rule(7, 10_000_000), Some((0.914, Ok(Path::Segment))));
    }

    /// `LAMP_NAME_WORDS_MORE=whole` (#9697): the whole line's score rules,
    /// so Play 128's late steps make a line whose own words open with the
    /// call a call at its start ([`Path::Line`]), as `on` does; but a line
    /// opening with a greeting and another name is no call at any score,
    /// the one off-loop would-call on LATE-NOW 3's talk legs (ud's request
    /// 219, `line_another` at 0.997).
    #[tokio::test(start_paused = true)]
    async fn with_more_whole_the_line_rules_on_its_whole_but_another_name_is_no_call() {
        let another: Vec<(u64, f32)> = PLAY_128
            .iter()
            .map(|(at, score)| (*at, if *score > 0.9 { 0.997 } else { *score }))
            .collect();
        for (more, steps, words, ruled) in [
            (
                More::Whole,
                &PLAY_128[..],
                "Hey Lamp, what time is it?",
                Some((0.914, Ok(Path::Line))),
            ),
            (
                More::On,
                &another[..],
                "Hey Sam, what time is it?",
                Some((0.997, Ok(Path::LineAnother))),
            ),
            (
                More::Whole,
                &another[..],
                "Hey Sam, what time is it?",
                Some((0.997, Err(Refused::NoPath))),
            ),
        ] {
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = Ruler::unread_more(Bars::FROZEN, more);
            for (at, score) in steps {
                ruler.step(*at, *score);
            }
            ruler.sound_heard_by(
                fake(Some("Hey Sam."), 300, &taken),
                7,
                &vec![3; 16_000 * 5],
                16_500_000,
            );
            ruler.words(7, words);
            ruler.settle(7, 10_000_000).await;
            assert_eq!(ruler.rule(7, 10_000_000), ruled, "{more:?} {words}");
        }
    }

    /// The Reviewer-lead's P2 on #10018: with `LAMP_NAME_WORDS_MORE=on` the
    /// rule rules a line's start on the hearing's best over its whole sound,
    /// so Play 128's late steps (0.914, none in the first 2.5 s) make a line
    /// whose own words open with the call ([`Path::Line`]), or, from
    /// [`super::name_rule::ANOTHER_BAR`], with a greeting and another name
    /// ([`Path::LineAnother`]), a call at its start. The settle rules the
    /// start the same, so the line waits for no late hearing's read, and
    /// the rule's ruling is the start's.
    #[tokio::test(start_paused = true)]
    async fn with_more_on_a_line_its_start_rules_waits_for_no_late_read() {
        let another: Vec<(u64, f32)> = PLAY_128
            .iter()
            .map(|(at, score)| (*at, if *score > 0.9 { 0.96 } else { *score }))
            .collect();
        for (steps, words, ruled) in [
            (
                &PLAY_128[..],
                "Hey Lamp, what time is it?",
                (0.914, Ok(Path::Line)),
            ),
            (
                &another[..],
                "Hey Sam, what time is it?",
                (0.96, Ok(Path::LineAnother)),
            ),
        ] {
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = Ruler::unread_more(Bars::FROZEN, More::On);
            ruler.ruling_late(LateRule::On);
            for (at, score) in steps {
                ruler.step(*at, *score);
            }
            ruler.sound_heard_by(
                fake(Some("Hey Lamp."), 300, &taken),
                7,
                &vec![3; 16_000 * 5],
                16_500_000,
            );
            ruler.words(7, words);
            let began = tokio::time::Instant::now();
            ruler.settle(7, 10_000_000).await;
            assert_eq!(began.elapsed(), Duration::ZERO, "{words}");
            assert_eq!(ruler.rule(7, 10_000_000), Some(ruled), "{words}");
        }
    }

    /// A late hearing the rule does not hold is no call, whatever the
    /// line's own words: under the segment's bar (no read is sent at all),
    /// its own read not the call, or "OK Lamp"; and a hearing after the
    /// line's own sound is another sound's, not the line's.
    #[tokio::test(start_paused = true)]
    async fn a_late_hearing_the_rule_does_not_hold_is_no_call() {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let under = [(13_400_000, 0.22), (13_900_000, 0.28)];
        let ruler = late_line(
            LateRule::On,
            fake(Some("Hey Lamp."), 300, &taken),
            &under,
            OTHER_WORDS,
        );
        let began = tokio::time::Instant::now();
        ruler.settle(7, 10_000_000).await;
        assert_eq!(began.elapsed(), Duration::ZERO);
        assert!(taken.lock().unwrap().is_empty(), "no read under the bar");
        assert_eq!(ruler.rule(7, 10_000_000), None);

        for (read, ruling) in [
            ("What time is it?", Err(Refused::NoPath)),
            ("OK Lamp.", Err(Refused::OkLamp)),
        ] {
            let ruler = late_line(
                LateRule::On,
                fake(Some(read), 300, &taken),
                &PLAY_128,
                OTHER_WORDS,
            );
            ruler.settle(7, 10_000_000).await;
            assert_eq!(ruler.rule(7, 10_000_000), Some((0.914, ruling)), "{read}");
        }

        // The line's sound ended at 16.5 s: steps from 16.8 s are a later
        // sound's, heard while the line waited for its words.
        let after: Vec<(u64, f32)> = PLAY_128
            .iter()
            .map(|(at, score)| (at + 3_400_000, *score))
            .collect();
        let ruler = late_line(
            LateRule::On,
            fake(Some("Hey Lamp."), 300, &taken),
            &after,
            OTHER_WORDS,
        );
        ruler.settle(7, 10_000_000).await;
        assert_eq!(ruler.rule(7, 10_000_000), None);
    }

    /// `shadow`: play 128's late call is ruled with what is in hand and
    /// only said. The line waits for nothing more, its ruling is the
    /// switch off's, and no read is counted late. A read still out when the
    /// line is ruled is `late`: never a call, and not given up.
    #[tokio::test(start_paused = true)]
    async fn the_shadow_rules_a_late_hearing_and_changes_nothing() {
        let weak = [&[(11_000_000, 0.31)][..], &PLAY_128[..]].concat();
        for (steps, off) in [
            (&PLAY_128[..], None),
            (&weak[..], Some((0.31, Err(Refused::NoPath)))),
        ] {
            // Its read back before the line is ruled.
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = late_line(
                LateRule::Shadow,
                fake(Some("Hey Lamp."), 300, &taken),
                steps,
                OTHER_WORDS,
            );
            tokio::time::sleep(Duration::from_millis(400)).await;
            let began = tokio::time::Instant::now();
            ruler.settle(7, 10_000_000).await;
            assert_eq!(began.elapsed(), Duration::ZERO, "{steps:?}");
            let shadow = ruler.with_ruled(|ruled, bars| ruled.shadow_late(7, 10_000_000, bars));
            assert_eq!(
                shadow.map(|late| (late.score, late.ruling)),
                Some((0.914, Ok(Path::Segment))),
                "{steps:?}"
            );
            assert_eq!(ruler.rule(7, 10_000_000), off, "{steps:?}");
            assert_eq!(ruler.missed(), (0, 0));
        }
        // Its read still out when the line is ruled.
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ruler = late_line(
            LateRule::Shadow,
            fake(Some("Hey Lamp."), 300, &taken),
            &PLAY_128,
            OTHER_WORDS,
        );
        let began = tokio::time::Instant::now();
        ruler.settle(7, 10_000_000).await;
        assert_eq!(began.elapsed(), Duration::ZERO);
        let shadow = ruler.with_ruled(|ruled, bars| ruled.shadow_late(7, 10_000_000, bars));
        assert_eq!(
            shadow.map(|late| (late.ruling, late.read)),
            Some((Err(Refused::NoPath), Read::Late))
        );
        assert_eq!(ruler.rule(7, 10_000_000), None);
        assert_eq!(ruler.missed(), (0, 0));
    }

    /// With the switch, a line its start rules is ruled as before: a call
    /// at its start stands, waits for no late read and is not changed by a
    /// late hearing; and a start that is no call, with no late hearing, is
    /// the same no call.
    #[tokio::test(start_paused = true)]
    async fn with_the_switch_a_line_its_start_rules_is_ruled_as_before() {
        for late in [LateRule::Off, LateRule::Shadow, LateRule::On] {
            // By its segment's read, waited for as before.
            let taken = Arc::new(Mutex::new(Vec::new()));
            let ruler = Ruler::unread(Bars::FROZEN);
            ruler.ruling_late(late);
            line(
                &ruler,
                fake(Some("Hey Lamp."), 300, &taken),
                0.62,
                "Halem, what time is it?",
            );
            ruler.settle(7, 10_000_000).await;
            assert_eq!(
                ruler.rule(7, 10_000_000),
                Some((0.62, Ok(Path::Segment))),
                "{late:?}"
            );
            // No call at its start and no late hearing: the same no call.
            let ruler = Ruler::unread(Bars::FROZEN);
            ruler.ruling_late(late);
            line(
                &ruler,
                fake(Some("What time is it?"), 300, &taken),
                0.62,
                "What time is it?",
            );
            ruler.settle(7, 10_000_000).await;
            assert_eq!(
                ruler.rule(7, 10_000_000),
                Some((0.62, Err(Refused::NoPath))),
                "{late:?}"
            );
            // A call by its own words at its start, with a late hearing
            // whose read never answers: ruled at once, by its start.
            let early = [&[(10_500_000, 0.35), (10_580_000, 0.62)][..], &PLAY_128[..]].concat();
            let ruler = late_line(
                late,
                fake(None, 0, &taken),
                &early,
                "Hey Lamp, what time is it?",
            );
            let began = tokio::time::Instant::now();
            ruler.settle(7, 10_000_000).await;
            assert_eq!(began.elapsed(), Duration::ZERO, "{late:?}");
            assert_eq!(
                ruler.rule(7, 10_000_000),
                Some((0.62, Ok(Path::Line))),
                "{late:?}"
            );
        }
    }
}

#[cfg(test)]
mod kept_call_tests {
    use super::*;

    #[test]
    fn kept_call_uses_its_own_classification_even_before_normal_judgement() {
        for (words, score, expected) in [
            ("OK Lamp.", Some(0.95), Some(false)),
            ("Hey Lamp.", Some(0.62), Some(true)),
            ("Hey Lamp.", None, None),
        ] {
            let rule = Ruler::unread(Bars::DEFAULT);
            if let Some(score) = score {
                rule.step(1_100_000, score);
            }
            rule.words(1, words);
            rule.words(2, "Other words.");
            assert_eq!(rule.kept_call(1, 1_000_000), expected);
            assert_eq!(rule.kept_call(99, 1_000_000), Some(false));
        }
    }

    #[test]
    fn kept_call_metadata_is_bounded_and_cleared_on_stop_and_privacy() {
        let rule = Ruler::unread(Bars::DEFAULT);
        rule.step(1_100_000, 0.62);
        rule.words(1, "Hey Lamp.");
        assert_eq!(rule.rule(1, 1_000_000).unwrap().1, Ok(Path::Line));
        for request in 2..=KEPT_LINES as u64 + 1 {
            rule.words(request, "Other words.");
        }
        assert_eq!(held(&rule.kept.kept_lines).len(), KEPT_LINES);
        assert_eq!(rule.kept_call(1, 1_000_000), Some(false));
        rule.words(10, "Hey Lamp.");
        rule.retire_for_a_newer_line(10);
        assert_eq!(rule.kept_call(10, 1_000_000), Some(true));
        rule.retire(10);
        assert_eq!(rule.kept_call(10, 1_000_000), Some(false));
        rule.words(11, "Hey Lamp.");
        rule.privacy(true, true);
        rule.words(12, "Hey Lamp.");
        rule.privacy(false, false);
        assert!(held(&rule.kept.kept_lines).is_empty());
        assert_eq!(rule.kept_call(11, 1_000_000), Some(false));
        assert_eq!(rule.kept_call(12, 1_000_000), Some(false));
    }

    #[test]
    fn kept_call_does_not_turn_a_pending_read_into_unread_admission() {
        let rule = Ruler::unread(Bars::DEFAULT);
        let began = 1_000_000;
        rule.step(began + 500_000, 0.95);
        rule.words(1, "Other words.");
        rule.with_ruled(|ruled, bars| {
            ruled.sound(1, &vec![1; 16_000 * 3], began + 2_700_000);
            assert_eq!(ruled.due(bars, Instant::now()).len(), 1);
        });
        assert_eq!(rule.kept_call(1, began), Some(false));
        rule.with_ruled(|ruled, bars| {
            assert!(
                ruled
                    .waits_until(began, Some(&opening("Other words.")), bars)
                    .is_some_and(|until| Instant::now() < until)
            );
        });
    }
}
