//! Looks first (`LAMP_NPU_LOOKS_FIRST`, #9157): the order of the eyes'
//! looks and Light-ASD's encoders on the one NPU.
//!
//! The NPU runs one network at a time and never stops one midway. A look
//! (`faces`, then `mesh` and `print` for its faces) takes a few
//! milliseconds and the eyes' turn waits for it, 150 ms at most
//! (`lamp_eyes::npu::WAIT`); a visual encoder's run takes 0.3 to 0.4 s on
//! lamp-6baf and the eyes' Light-ASD thread gives its ask 1.2 s
//! (`lamp_eyes::npu::asd::WAIT`). Off, a look that finds an encoder running
//! is `busy` at once and done on the eyes' CPU, and an encoder runs as soon
//! as it is asked.
//!
//! With `,asd` in their switch the eyes say, with each `faces` ask, when
//! their next look is due (`next_ms`, from the ask), and never look before
//! it (`lamp_eyes::npu::NextLook`). On, lamp-npu runs the encoders against
//! that due, never a guess:
//!
//! - **an encoder starts only where the next look would wait for it at most
//!   [`LooksFirst::hold`]**: never while a look's op is under way or within
//!   [`LooksFirst::burst`] of one's answer (its next op may follow), and
//!   only if its expected run ends by the due, less [`LooksFirst::early`],
//!   plus the hold. Otherwise it waits for that look, woken at each look's
//!   answer; and it is `busy` (never against the eyes' breaker) once
//!   waiting longer would leave too little of the eyes' 1.2 s for its run
//!   and answer. With no look for [`LooksFirst::stopped`] past the due the
//!   eyes have stopped looking, and an ask still in time runs as it comes
//!   (the visual one's time is shorter than that, so only one asked well
//!   after the missed due);
//! - **a look that finds an encoder running waits for it** while the run is
//!   expected to end within the hold from the look's arrival, so the look's
//!   whole ask stays inside the eyes' 150 ms; otherwise it is `busy` at
//!   once, as off.
//!
//! Eyes that say no due (a build before it, or without `,asd`) get exactly
//! what off gives: an encoder runs as it comes and a look behind one is
//! `busy` at once.
//!
//! **A share while a line is heard.** Light-ASD asks only while the voice
//! hears a line, and while the eyes look four times a second a visual run
//! never fits between two looks: on lamp-6baf, looks first alone (10 Dec
//! 12:30 and 12:45, 10 minutes each of the monitor stand-in's talk10) kept
//! 2,326 of 2,326 and 2,334 of 2,334 face looks on the NPU, and Light-ASD
//! read 0 seconds in either
//! (`docs/verification/npu-share-lamp-6baf-20261210/`). So eyes that say
//! their due and take a share (`"shares":true` on their `faces` ask) are
//! given one: at a look's answer, with a visual
//! encoder's ask waiting that cannot fit before the due look and whose turn
//! it is in its read cycle ([`Cycle`]: one share each
//! [`LooksFirst::share_every`], going round the faces read in it), the
//! answer says the next look comes no sooner than the look's tail
//! ([`LooksFirst::share_tail`]: its mesh's lead and the burst), the run and
//! [`LooksFirst::share_margin`] on (`next_after_ms`), and the run starts
//! after the look's last op and its burst. The eyes put their next look
//! there: it waits for the run instead of finding the NPU held, so no look
//! is done on the CPU for it; after a look that also printed (its print
//! comes after its mesh, so its tail is longer) the next one may be held
//! for the rest of the run, within the hold. The look after one share comes
//! at most the window less the cadence later than it would have. A run
//! expected past
//! [`LooksFirst::share_run_most`] is given none, and so is one the encoder's
//! heat budget would refuse (`faces`, before it waits). Outside a line
//! there is no encoder's ask, so nothing of it happens.
//!
//! An encoder's expected run is the longest of its runs in the last
//! [`LooksFirst::runs_for`] (at most [`RUNS_KEPT`]), so one slow run ages
//! out; with none, [`VISUAL_RUN_GUESS`] for the visual one and
//! [`RUN_GUESS`] for the audio one.
//!
//! Everything here is arithmetic on instants; `faces` keeps the [`Turns`]
//! under one lock and waits on its condition variable.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The switch, in lamp-npu.service's environment: `on` exactly; off
/// otherwise.
pub const SWITCH: &str = "LAMP_NPU_LOOKS_FIRST";

/// An encoder's runs kept for its expected length: the longest of them.
pub const RUNS_KEPT: usize = 8;
/// The visual encoder's expected run with none kept: above its p95 on
/// lamp-6baf (each minute's p95 333 to 372 ms in 10 Dec 23:28's 14 minute
/// lines, `docs/verification/npu-share-lamp-6baf-20261210/`).
pub const VISUAL_RUN_GUESS: Duration = Duration::from_millis(400);
/// Any other model's expected run with none kept (the audio encoder's p95
/// was at most 3.4 ms in each of those 14 minute lines).
pub const RUN_GUESS: Duration = Duration::from_millis(20);
/// The longest `next_ms` taken; one past it is none.
pub const MOST_NEXT_MS: u64 = 10_000;

/// Looks first's lines, on with the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LooksFirst {
    /// The longest a look waits behind an encoder, from its arrival: the
    /// eyes give the whole ask 150 ms, and its own run, its frame and its
    /// answer fit in the rest (a look's detection on the NPU took at most
    /// 15.7 ms at p95, as the eyes timed it, in each of 10 Dec 23:28's 85
    /// ten-second lines, `docs/verification/npu-share-lamp-6baf-20261210/`).
    pub hold: Duration,
    /// After a look's op is answered, how long the same look's next op may
    /// still follow it: the eyes decode, crop and run a CPU print between
    /// them (`mesh` after `faces`, the check's `print` after the activity
    /// print, lamp-eyes' main.rs).
    pub burst: Duration,
    /// No look for this long past its due: the eyes have stopped looking.
    pub stopped: Duration,
    /// How much sooner than its due a look may reach lamp-npu: the eyes
    /// never ask before it, so only the socket's own time.
    pub early: Duration,
    /// What the eyes give one Light-ASD ask, from its connection to its
    /// answer's last byte.
    pub asd_wait: Duration,
    /// What an encoder's ask keeps of that past its expected run: its
    /// answer, and the wait to be read behind a held look.
    pub asd_margin: Duration,
    /// How long a run counts toward the expected length.
    pub runs_for: Duration,
    /// One share in a read cycle this long, begun by the first visual ask
    /// after the last cycle: Light-ASD reads the lone face each second, so
    /// one visual window a second, in step with its reads (shares timed from
    /// each other would drift behind the reads by the looks' own steps); a
    /// little under a second for the reads' own jitter.
    pub share_every: Duration,
    /// At least this long between two shares: so the looks are put off at
    /// most about once a second, and shares still follow the reads each
    /// second (a share comes only at a look's answer, and the looks after
    /// one come at 0.57 s and 0.82 s: a longer floor would push each share
    /// past the next read's).
    pub share_apart: Duration,
    /// After a `faces` answer, how long before the look's mesh is answered:
    /// asked about 20 ms on, run about 7 ms. A shared run starts the burst
    /// after it ([`LooksFirst::share_tail`]).
    pub share_lead: Duration,
    /// A visual run expected longer than this is given no share, so a look
    /// is never put off by more than [`LooksFirst::longest_share`].
    pub share_run_most: Duration,
    /// What a share keeps past the tail and the expected run: a run a
    /// little longer than expected still ends before the next look.
    pub share_margin: Duration,
    /// A run expected this short (the audio encoder's, a few ms) goes as
    /// it comes outside a look's op, burst or not: a look's op that finds
    /// it running waits at most this, well inside the hold. With a print on
    /// every look a look's ops and burst outlast the 250 ms between looks,
    /// and an audio run kept to the gaps would never go (the eyes ask the
    /// audio encoder before the visual one, so no read would be made).
    pub short: Duration,
}

impl Default for LooksFirst {
    fn default() -> Self {
        Self {
            hold: Duration::from_millis(100),
            // A chosen margin, not sized from a count: lamp-npu's minute
            // line gives the longest gap and how many came past the burst,
            // not how many it measured. On lamp-6baf (10 Dec) none came
            // past it in any of four runs' 44 minute lines
            // (`docs/verification/npu-share-lamp-6baf-20261210/`).
            burst: Duration::from_millis(120),
            stopped: Duration::from_secs(1),
            early: Duration::from_millis(5),
            asd_wait: Duration::from_millis(1200),
            asd_margin: Duration::from_millis(150),
            runs_for: Duration::from_secs(30),
            share_every: Duration::from_millis(900),
            share_apart: Duration::from_millis(750),
            share_lead: Duration::from_millis(30),
            // Each minute's longest visual run was at most 389 ms in 10 Dec
            // 23:28's 14 minute lines.
            share_run_most: Duration::from_millis(450),
            share_margin: Duration::from_millis(40),
            short: Duration::from_millis(25),
        }
    }
}

impl LooksFirst {
    /// After a `faces` answer, how long the look's own tail lasts before a
    /// shared run starts: the mesh's lead and the burst after it.
    pub fn share_tail(&self) -> Duration {
        self.share_lead + self.burst
    }

    /// The longest a share puts the next look off after a look's answer:
    /// the tail, the longest run given one and the margin (640 ms). The
    /// eyes take no more (`lamp_eyes::npu::MOST_PUT_OFF_MS`, held to this by
    /// a test).
    pub fn longest_share(&self) -> Duration {
        self.share_tail() + self.share_run_most + self.share_margin
    }
}

/// Looks first from the switch's value: `on` exactly.
pub fn from_switch(value: Option<&str>) -> Option<LooksFirst> {
    (value == Some("on")).then(LooksFirst::default)
}

/// What to do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Run now (an encoder).
    Go,
    /// Wait until then, or until woken by a look's answer or an encoder's
    /// end, and plan again.
    Wait(Instant),
    /// Answer `busy`.
    Busy,
}

/// Where the looks and the encoders are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    /// A look's op under way, read and not yet answered: when it arrived.
    pub look: Option<Instant>,
    /// When the last look's op was answered.
    pub look_answered: Option<Instant>,
    /// An encoder's run about to start or under way: when, and how long it
    /// is expected to take.
    pub run: Option<(Instant, Duration)>,
    /// When the eyes' next look is due, as their last `faces` ask said
    /// (or a share put it later); `None` when it said none.
    pub due: Option<Instant>,
    /// Whether the eyes' last `faces` ask said they take a share, and when
    /// it arrived.
    pub shares: bool,
    pub faces_at: Option<Instant>,
    /// An encoder's ask waiting for its turn: since when, its expected run,
    /// and whether it is the visual encoder's.
    pub waiting: Option<Waiting>,
    /// The visual asks' read cycle, for whose turn the share is, and when
    /// the last share was given.
    pub cycle: Cycle,
    pub last_share: Option<Instant>,
}

/// An encoder's ask waiting for its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// When the ask arrived.
    pub since: Instant,
    pub run: Duration,
    pub visual: bool,
    /// A visual ask's place in its read cycle ([`Cycle::ask`]).
    pub place: u32,
    /// When its run must start by ([`LooksFirst::run_deadline`]): no share
    /// is given that it could not use by then.
    pub deadline: Instant,
    /// A share given to it: the end of its window, the next look's due.
    /// Its run is counted as using the share only if it ends by then.
    pub shared_until: Option<Instant>,
}

/// The visual asks of one read cycle, about a second
/// ([`LooksFirst::share_every`]): the share goes to one of them, in turn,
/// so with two faces read in the same order each second the second is not
/// left without. The turn goes round only after two cycles in a row of two
/// asks or more: one read pushed into the next cycle (by a read before it
/// that waited) does not take the lone face's turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cycle {
    /// When this cycle began, with its first visual ask.
    pub start: Option<Instant>,
    /// Visual asks in it so far, and in the cycle before.
    pub asks: u32,
    pub asks_before: u32,
    /// Cycles in a row, before this one, with two asks or more.
    pub paired: u32,
    /// The place whose turn this cycle's share is, and whether it was
    /// given.
    pub turn: u32,
    pub shared: bool,
}

impl Cycle {
    /// A visual ask arrived at `at`: its place in its cycle, a cycle begun
    /// by the first ask `every` or more after the last one began. Each
    /// cycle's turn is the next place round the asks of the one before.
    pub fn ask(&mut self, at: Instant, every: Duration) -> u32 {
        if self.start.is_none_or(|start| at >= start + every) {
            self.paired = if self.asks > 1 { self.paired + 1 } else { 0 };
            self.asks_before = self.asks;
            self.turn = if self.paired > 1 {
                (self.turn + 1) % self.asks_before
            } else {
                0
            };
            self.start = Some(at);
            self.asks = 0;
            self.shared = false;
        }
        let place = self.asks;
        self.asks += 1;
        place
    }

    /// Whether the ask at `place` has this cycle's share, still to give.
    pub fn turn_of(&self, place: u32) -> bool {
        !self.shared && place == self.turn
    }
}

impl Turns {
    /// A look's op arrived at `at`.
    pub fn look_arrived(&mut self, at: Instant) {
        self.look = Some(at);
    }

    /// A `faces` ask that arrived at `at` said the next look is due
    /// `next_ms` after it, or said nothing, and whether the eyes take a
    /// share.
    pub fn faces_asked(&mut self, at: Instant, next_ms: Option<u64>, shares: bool) {
        self.due = next_ms
            .filter(|ms| *ms <= MOST_NEXT_MS)
            .map(|ms| at + Duration::from_millis(ms));
        self.shares = shares && self.due.is_some();
        self.faces_at = Some(at);
    }

    /// A share given at `at` to the waiting ask, the next look no sooner
    /// than `after` on.
    pub fn shared(&mut self, at: Instant, after: Duration) {
        self.due = Some(self.due.map_or(at + after, |due| due.max(at + after)));
        if let Some(waiting) = self.waiting.as_mut() {
            waiting.shared_until = Some(at + after);
        }
        self.cycle.shared = true;
        self.last_share = Some(at);
    }

    /// How long after the last look op's answer a `mesh` or `print` of the
    /// same look arrived at `at`: what [`LooksFirst::burst`] must cover.
    /// None with no answer before, or one a second or more ago.
    pub fn op_gap(&self, at: Instant) -> Option<Duration> {
        self.look_answered
            .and_then(|answered| at.checked_duration_since(answered))
            .filter(|gap| *gap < Duration::from_secs(1))
    }

    /// The look's op was answered (or refused) at `at`.
    pub fn look_done(&mut self, at: Instant) {
        self.look = None;
        self.look_answered = Some(at);
    }
}

impl LooksFirst {
    /// Whether an encoder's run expected to take `run` may start at `now`,
    /// its ask's answer due to start by `deadline`.
    pub fn plan_run(&self, turns: &Turns, now: Instant, run: Duration, deadline: Instant) -> Plan {
        if now >= deadline {
            return Plan::Busy;
        }
        // Eyes that say no due: as off.
        let Some(due) = turns.due else {
            return Plan::Go;
        };
        let wait = |until: Instant| {
            if until > deadline {
                Plan::Busy
            } else {
                Plan::Wait(until)
            }
        };
        // From eyes that take a share: a visual ask whose turn it is not
        // (fast reads' other ask, a second face's) and that cannot fit
        // between looks at the cadence the eyes said is told so at once,
        // leaving Light-ASD's thread to the next read.
        if let Some(waiting) = turns.waiting
            && waiting.visual
            && turns.shares
            && !turns.cycle.turn_of(waiting.place)
            && let Some(faces_at) = turns.faces_at
            && self.burst + run + self.early > due.saturating_duration_since(faces_at) + self.hold
        {
            return Plan::Busy;
        }
        // A look under way: after it, woken at its answer.
        if turns.look.is_some() {
            return wait(now + self.burst);
        }
        // A short run goes between a look's ops: one that comes meanwhile
        // waits at most the run.
        if run <= self.short {
            return Plan::Go;
        }
        // Its next op may follow.
        if let Some(answered) = turns.look_answered
            && now < answered + self.burst
        {
            return wait(answered + self.burst);
        }
        if now >= due + self.stopped {
            return Plan::Go;
        }
        if now + run + self.early <= due + self.hold {
            return Plan::Go;
        }
        if now < due {
            // After the next look.
            wait(due)
        } else {
            // The look is due and may come at any moment: wait for it, or
            // for the eyes to have stopped looking, at most until the
            // deadline.
            Plan::Wait((due + self.stopped).min(deadline))
        }
    }

    /// Whether a look that arrived at `arrived` and finds the NPU held may
    /// wait for it at `now`: while the encoder's run is expected to end
    /// within the hold, and only from eyes that say their due.
    pub fn plan_look(&self, turns: &Turns, arrived: Instant, now: Instant) -> Plan {
        let until = arrived + self.hold;
        if turns.due.is_none() || now >= until {
            return Plan::Busy;
        }
        match turns.run {
            Some((started, run)) if started + run > until => Plan::Busy,
            _ => Plan::Wait(until),
        }
    }

    /// Whether a `faces` look answered at `answered` gives a share: how long
    /// after the answer the next look is to come, or `None`.
    pub fn plan_share(&self, turns: &Turns, answered: Instant) -> Option<Duration> {
        if !turns.shares {
            return None;
        }
        let waiting = turns.waiting.filter(|waiting| waiting.visual)?;
        if waiting.run > self.share_run_most
            || !turns.cycle.turn_of(waiting.place)
            || turns
                .last_share
                .is_some_and(|at| answered < at + self.share_apart)
        {
            return None;
        }
        let start = answered + self.share_tail();
        // Its run could not start in the window before its deadline: the
        // looks are not put off for nothing.
        if start > waiting.deadline {
            return None;
        }
        // It fits before the due look as it is: no share needed.
        if turns
            .due
            .is_some_and(|due| start + waiting.run + self.early <= due + self.hold)
        {
            return None;
        }
        Some(self.share_tail() + waiting.run + self.share_margin)
    }

    /// When an encoder's ask that arrived at `arrived`, expected to run
    /// `run`, must start by.
    pub fn run_deadline(&self, arrived: Instant, run: Duration) -> Instant {
        arrived
            + self
                .asd_wait
                .saturating_sub(run)
                .saturating_sub(self.asd_margin)
    }

    /// An encoder's expected run at `now`: the longest of `runs` (each
    /// when it ended and how long it took) within [`LooksFirst::runs_for`],
    /// or `guess` with none.
    pub fn expected_run(
        &self,
        runs: &VecDeque<(Instant, Duration)>,
        now: Instant,
        guess: Duration,
    ) -> Duration {
        runs.iter()
            .filter(|(at, _)| now.saturating_duration_since(*at) < self.runs_for)
            .map(|(_, took)| *took)
            .max()
            .unwrap_or(guess)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// A look at `at`, answered 5 ms after it, saying its next is due
    /// `next_ms` after it.
    fn looked(at: Instant, next_ms: Option<u64>) -> Turns {
        let mut turns = Turns::default();
        turns.look_arrived(at);
        turns.faces_asked(at, next_ms, false);
        turns.look_done(at + ms(5));
        turns
    }

    #[test]
    fn the_switch_is_on_only_as_on() {
        assert_eq!(from_switch(Some("on")), Some(LooksFirst::default()));
        for off in [
            None,
            Some(""),
            Some("off"),
            Some("On"),
            Some("on "),
            Some("1"),
        ] {
            assert_eq!(from_switch(off), None, "{off:?}");
        }
    }

    #[test]
    fn eyes_that_say_no_due_get_what_off_gives() {
        // No look seen, or a look from eyes that say no due: an encoder
        // runs as it comes, even during a look, and a look behind one is
        // `busy` at once.
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        assert_eq!(
            first.plan_run(&Turns::default(), t0, ms(400), far),
            Plan::Go
        );
        let mut turns = looked(t0, None);
        assert_eq!(first.plan_run(&turns, t0 + ms(6), ms(400), far), Plan::Go);
        turns.look_arrived(t0 + ms(250));
        turns.faces_asked(t0 + ms(250), None, false);
        assert_eq!(first.plan_run(&turns, t0 + ms(251), ms(400), far), Plan::Go);
        turns.run = Some((t0 + ms(200), ms(60)));
        assert_eq!(
            first.plan_look(&turns, t0 + ms(250), t0 + ms(251)),
            Plan::Busy
        );
        // A due past MOST_NEXT_MS is none.
        let turns = looked(t0, Some(MOST_NEXT_MS + 1));
        assert_eq!(turns.due, None);
    }

    #[test]
    fn an_encoder_never_starts_during_a_look_or_before_its_next_op_can_follow() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let mut turns = Turns::default();
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(500), false);
        // Under way: even a short audio run waits, woken at its answer.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(2), ms(5), far),
            Plan::Wait(t0 + ms(122))
        );
        // Then a run longer than a short one waits for the burst.
        turns.look_done(t0 + ms(6));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(10), ms(60), far),
            Plan::Wait(t0 + ms(126))
        );
        assert_eq!(first.plan_run(&turns, t0 + ms(126), ms(60), far), Plan::Go);
    }

    #[test]
    fn a_short_run_goes_between_a_looks_ops_but_never_during_one() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let mut turns = Turns::default();
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(250), true);
        // During the faces op: after it.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(2), ms(20), far),
            Plan::Wait(t0 + ms(122))
        );
        // Answered: the audio run goes at once, in the burst; a visual run
        // does not.
        turns.look_done(t0 + ms(8));
        assert_eq!(first.plan_run(&turns, t0 + ms(9), ms(20), far), Plan::Go);
        assert_eq!(first.plan_run(&turns, t0 + ms(9), ms(25), far), Plan::Go);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(9), ms(26), far),
            Plan::Wait(t0 + ms(128))
        );
        // A look's op that finds it running waits for it, inside the hold.
        turns.run = Some((t0 + ms(9), ms(20)));
        assert_eq!(
            first.plan_look(&turns, t0 + ms(20), t0 + ms(20)),
            Plan::Wait(t0 + ms(120))
        );
    }

    #[test]
    fn a_run_starts_where_the_due_look_waits_at_most_the_hold() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        // Due in 500 ms (one face sitting still): after the look's burst a
        // 400 ms run ends before it.
        let turns = looked(t0, Some(500));
        assert_eq!(first.plan_run(&turns, t0 + ms(125), ms(400), far), Plan::Go);
        // Up to 100 ms into the due look, less 5 ms: 195 ms after this one.
        assert_eq!(first.plan_run(&turns, t0 + ms(195), ms(400), far), Plan::Go);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(196), ms(400), far),
            Plan::Wait(t0 + ms(500))
        );
        // Due in 250 ms (following a face): a 400 ms run never fits and
        // waits for the next look.
        let turns = looked(t0, Some(250));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(125), ms(400), far),
            Plan::Wait(t0 + ms(250))
        );
        // The audio encoder's few ms fit almost anywhere.
        assert_eq!(first.plan_run(&turns, t0 + ms(240), ms(7), far), Plan::Go);
    }

    #[test]
    fn the_due_the_eyes_say_counts_not_the_gaps_between_their_looks() {
        // The P1 on fbf8b240a2: looks 500 ms apart, then the eyes due again
        // 250 ms on (a face moved, a full look asked). They say so with the
        // look: no run starts that would hold the next one.
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let mut turns = looked(t0 - ms(500), Some(500));
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(250), false);
        turns.look_done(t0 + ms(5));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(125), ms(400), far),
            Plan::Wait(t0 + ms(250))
        );
        // And the other way: 250 ms apart, the next due in 500 ms.
        let mut turns = looked(t0 - ms(250), Some(250));
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(500), false);
        turns.look_done(t0 + ms(5));
        assert_eq!(first.plan_run(&turns, t0 + ms(125), ms(400), far), Plan::Go);
    }

    #[test]
    fn a_due_look_not_yet_come_is_waited_for_until_the_eyes_have_stopped_looking() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let turns = looked(t0, Some(250));
        // 300 ms after a look due at 250: it may come at any moment.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(300), ms(400), far),
            Plan::Wait(t0 + ms(1250))
        );
        // At most until the run's deadline, never refused for a look that
        // may yet come.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(300), ms(400), t0 + ms(600)),
            Plan::Wait(t0 + ms(600))
        );
        assert_eq!(
            first.plan_run(&turns, t0 + ms(600), ms(400), t0 + ms(600)),
            Plan::Busy
        );
        // A second past the due: the eyes have stopped looking.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(1250), ms(400), far),
            Plan::Go
        );
    }

    #[test]
    fn an_encoder_is_busy_once_waiting_would_leave_too_little_for_its_run() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        // 1.2 s for the ask, 0.4 s of run, 0.15 s margin: by 650 ms.
        let deadline = first.run_deadline(t0, ms(400));
        assert_eq!(deadline, t0 + ms(650));
        let turns = looked(t0 - ms(5), Some(255));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(120), ms(400), deadline),
            Plan::Wait(t0 + ms(250))
        );
        // A look under way at 625 ms: waiting past its burst passes 650 ms.
        let mut turns = looked(t0 + ms(375), Some(250));
        turns.look_arrived(t0 + ms(620));
        turns.faces_asked(t0 + ms(620), Some(250), false);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(625), ms(400), deadline),
            Plan::Busy
        );
        assert_eq!(
            first.plan_run(&looked(t0, Some(250)), deadline, ms(400), deadline),
            Plan::Busy
        );
        // Never past the ask's own wait, however long the run.
        assert_eq!(first.run_deadline(t0, ms(5000)), t0);
    }

    #[test]
    fn a_look_waits_for_a_run_that_ends_within_its_hold_and_is_busy_otherwise() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let mut turns = Turns {
            run: Some((t0, ms(300))),
            due: Some(t0 + ms(500)),
            ..Turns::default()
        };
        // Arrived 220 ms into a 300 ms run: it ends 80 ms on.
        assert_eq!(
            first.plan_look(&turns, t0 + ms(220), t0 + ms(221)),
            Plan::Wait(t0 + ms(320))
        );
        // Arrived 150 ms into it: 150 ms on, past the hold.
        assert_eq!(
            first.plan_look(&turns, t0 + ms(150), t0 + ms(151)),
            Plan::Busy
        );
        // A run past its expected end: busy at the hold.
        assert_eq!(
            first.plan_look(&turns, t0 + ms(220), t0 + ms(320)),
            Plan::Busy
        );
        // The NPU held with no run known (a run just ended): wait a moment.
        turns.run = None;
        assert_eq!(
            first.plan_look(&turns, t0, t0 + ms(1)),
            Plan::Wait(t0 + ms(100))
        );
    }

    #[test]
    fn a_looks_next_op_is_timed_from_the_answer_before_it() {
        let t0 = Instant::now();
        let turns = looked(t0, Some(250));
        assert_eq!(turns.op_gap(t0 + ms(45)), Some(ms(40)));
        assert_eq!(turns.op_gap(t0 + ms(2000)), None);
        assert_eq!(Turns::default().op_gap(t0), None);
    }

    #[test]
    fn the_share_window_is_the_tail_from_the_burst_the_run_and_its_margin() {
        let first = LooksFirst::default();
        assert_eq!(first.burst, ms(120));
        assert_eq!(first.share_tail(), ms(150));
        assert_eq!(first.longest_share(), ms(640));
    }

    #[test]
    fn a_share_is_given_for_a_waiting_visual_run_that_cannot_fit_in_its_turn() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let mut turns = Turns::default();
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(250), true);
        let since = t0 - ms(100);
        let place = turns.cycle.ask(since, first.share_every);
        let waiting = Waiting {
            since,
            run: ms(380),
            visual: true,
            place,
            deadline: first.run_deadline(since, ms(380)),
            shared_until: None,
        };
        // Nothing waiting: none.
        assert_eq!(first.plan_share(&turns, t0 + ms(8)), None);
        // A visual run waiting, which cannot fit before the look due at
        // 250: the next look 150 + 380 + 40 ms after the answer.
        turns.waiting = Some(waiting);
        assert_eq!(first.plan_share(&turns, t0 + ms(8)), Some(ms(570)));
        turns.shared(t0 + ms(8), ms(570));
        assert_eq!(turns.due, Some(t0 + ms(578)));
        turns.look_done(t0 + ms(8));
        // The run then goes after the burst.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(128), ms(380), t0 + ms(10_000)),
            Plan::Go
        );
        // One a cycle: a fast read half a second on gets none, and at four
        // looks a second can never fit: told busy at once. At two looks a
        // second it waits for its gap as before.
        let mut fast = turns.clone();
        let place = fast.cycle.ask(t0 + ms(400), first.share_every);
        assert_eq!(place, 1);
        fast.waiting = Some(Waiting {
            since: t0 + ms(400),
            place,
            deadline: first.run_deadline(t0 + ms(400), ms(380)),
            ..waiting
        });
        fast.look_arrived(t0 + ms(578));
        fast.faces_asked(t0 + ms(578), Some(250), true);
        fast.look_done(t0 + ms(586));
        assert_eq!(first.plan_share(&fast, t0 + ms(586)), None);
        assert_eq!(
            first.plan_run(&fast, t0 + ms(710), ms(380), t0 + ms(10_000)),
            Plan::Busy
        );
        fast.faces_asked(t0 + ms(578), Some(500), true);
        assert_eq!(
            first.plan_run(&fast, t0 + ms(710), ms(380), t0 + ms(10_000)),
            Plan::Go
        );
        // The next cycle (0.9 s on) has a share again, for its first ask
        // (one cycle of two is not yet two faces), and at least 0.75 s
        // after the last share.
        let mut next = fast.clone();
        let first_place = next.cycle.ask(t0 + ms(900), first.share_every);
        assert_eq!((first_place, next.cycle.turn), (0, 0));
        next.faces_asked(t0 + ms(578), Some(250), true);
        next.waiting = Some(Waiting {
            since: t0 + ms(900),
            place: first_place,
            deadline: first.run_deadline(t0 + ms(900), ms(380)),
            ..waiting
        });
        assert_eq!(first.plan_share(&next, t0 + ms(757)), None);
        assert_eq!(first.plan_share(&next, t0 + ms(1036)), Some(ms(570)));
        // Not for eyes that take no share, the audio run, a run expected
        // past 450 ms, or one that fits as it is (the look due in 500 ms).
        let fresh = |turns: &Turns| {
            let mut turns = turns.clone();
            turns.cycle = Cycle::default();
            let place = turns.cycle.ask(since, first.share_every);
            turns.waiting = Some(Waiting { place, ..waiting });
            turns
        };
        let mut no = fresh(&turns);
        no.faces_asked(t0, Some(250), false);
        assert_eq!(first.plan_share(&no, t0 + ms(8)), None);
        let mut audio = fresh(&turns);
        audio.waiting = Some(Waiting {
            visual: false,
            run: ms(7),
            ..audio.waiting.unwrap()
        });
        assert_eq!(first.plan_share(&audio, t0 + ms(8)), None);
        let mut slow = fresh(&turns);
        slow.faces_asked(t0, Some(250), true);
        slow.waiting = Some(Waiting {
            run: ms(451),
            ..slow.waiting.unwrap()
        });
        assert_eq!(first.plan_share(&slow, t0 + ms(8)), None);
        let mut fits = fresh(&turns);
        fits.faces_asked(t0, Some(500), true);
        assert_eq!(first.plan_share(&fits, t0 + ms(8)), None);
        // One whose run could not start in the window before its deadline
        // (asked 600 ms before the answer: it must start within 70 ms of
        // it, the window opens 150 ms after): none, the look not put off.
        // The same ask with time for it has its share.
        let mut late = fresh(&turns);
        late.faces_asked(t0, Some(250), true);
        late.last_share = None;
        late.waiting = Some(Waiting {
            since: t0 - ms(600),
            deadline: first.run_deadline(t0 - ms(600), ms(380)),
            ..late.waiting.unwrap()
        });
        assert_eq!(first.plan_share(&late, t0 + ms(8)), None);
        let mut in_time = late.clone();
        in_time.waiting = Some(Waiting {
            deadline: t0 + ms(8) + first.share_tail(),
            ..late.waiting.unwrap()
        });
        assert_eq!(first.plan_share(&in_time, t0 + ms(8)), Some(ms(570)));
        // The share is kept with the ask it went to: its window's end.
        in_time.shared(t0 + ms(8), ms(570));
        assert_eq!(
            in_time.waiting.and_then(|waiting| waiting.shared_until),
            Some(t0 + ms(578))
        );
        // No due said (eyes before it): none.
        let mut old = fresh(&turns);
        old.faces_asked(t0, None, true);
        assert!(!old.shares);
        assert_eq!(first.plan_share(&old, t0 + ms(8)), None);
    }

    #[test]
    fn the_share_goes_round_the_asks_of_a_cycle() {
        let every = ms(900);
        let t0 = Instant::now();
        let mut cycle = Cycle::default();
        // One face a second: always its turn.
        for second in 0..3 {
            let at = t0 + ms(1000 * second);
            assert_eq!(cycle.ask(at, every), 0);
            assert!(cycle.turn_of(0));
        }
        // Two faces a second, asked in the same order: the turn goes round.
        let mut turns = Vec::new();
        for second in 3..9 {
            let at = t0 + ms(1000 * second);
            let a = cycle.ask(at, every);
            let b = cycle.ask(at + ms(600), every);
            assert_eq!((a, b), (0, 1));
            turns.push(cycle.turn);
        }
        // After two cycles of two in a row they alternate.
        assert_eq!(turns, [0, 0, 1, 0, 1, 0]);
        // One cycle of two among single ones (a read pushed late) keeps
        // the turn on the first.
        let mut lone = Cycle::default();
        for second in 0..4 {
            let at = t0 + ms(1000 * second);
            assert_eq!(lone.ask(at, every), 0);
            assert_eq!(lone.turn, 0);
            if second == 1 {
                assert_eq!(lone.ask(at + ms(700), every), 1);
            }
        }
        // A share given ends the cycle's turn.
        cycle.shared = true;
        assert!(!cycle.turn_of(cycle.turn));
    }

    /// One look's op on the simulated NPU.
    #[derive(Clone, Copy, Debug)]
    struct Op {
        /// How long after the op before it is answered it is asked, and how
        /// long it runs.
        gap: Duration,
        run: Duration,
        faces: bool,
    }

    /// A heard line to simulate.
    #[derive(Clone, Copy, Debug)]
    struct Line {
        /// The eyes' cadence, Light-ASD's hop and the visual run expected.
        every: Duration,
        hop: Duration,
        visual: Duration,
        /// How much longer than expected each visual run really takes.
        over: Duration,
        /// The mesh's gap after the faces answer, the print's after the
        /// mesh's, in one look of `print_every`.
        mesh_gap: Duration,
        print_gap: Duration,
        print_every: u32,
        /// Faces read each hop, one after another.
        faces: usize,
    }

    impl Line {
        fn of(every: u64, hop: u64, visual: u64) -> Self {
            Self {
                every: ms(every),
                hop: ms(hop),
                visual: ms(visual),
                over: Duration::ZERO,
                mesh_gap: ms(20),
                print_gap: ms(85),
                print_every: 8,
                faces: 1,
            }
        }
    }

    /// What the simulation counted.
    #[derive(Debug, Default)]
    struct Counted {
        looks: u32,
        held: u32,
        held_most: Duration,
        on_cpu: u32,
        reads: [u32; 2],
        refused: u32,
        audio_refused: u32,
        put_off_most: Duration,
        shares: u32,
    }

    /// A minute of a heard line on lamp-6baf, simulated millisecond by
    /// millisecond on one NPU with the planner itself: the eyes look every
    /// `every`, never before the due they said or were given (a faces run
    /// of 8 ms, its mesh `mesh_gap` after its answer for 7 ms, and in one
    /// look of eight a print `print_gap` after the mesh's answer for 9 ms);
    /// Light-ASD reads each face every `hop`, one after another, the audio
    /// run of 7 ms then the visual run (the eyes' own order), each with the
    /// eyes' 1.2 s. Arithmetic on instants only, so each minute counts the
    /// same on every run.
    fn heard_line(first: &LooksFirst, line: Line) -> Counted {
        let t0 = Instant::now();
        let end = t0 + ms(60_000);
        let mut turns = Turns::default();
        let mut counted = Counted::default();
        let mut npu_free = t0;
        let mut ops: VecDeque<Op> = VecDeque::new();
        let mut op_at = t0;
        let mut next_look = t0;
        let mut natural = t0;
        let mut looks = 0u32;
        // Reads to make: (face, when asked); the read under way: its face,
        // when its ask arrived, its run, whether visual, its deadline.
        let mut reads: VecDeque<usize> = VecDeque::new();
        let mut asd: Option<(usize, Instant, Duration, bool, Instant)> = None;
        let mut next_hop = t0 + ms(30);
        let mut t = t0;
        while t < end {
            // A look begins when it is due.
            if ops.is_empty() && t >= next_look {
                counted.put_off_most = counted
                    .put_off_most
                    .max(t.saturating_duration_since(natural));
                looks += 1;
                counted.looks += 1;
                ops.push_back(Op {
                    gap: ms(0),
                    run: ms(8),
                    faces: true,
                });
                ops.push_back(Op {
                    gap: line.mesh_gap,
                    run: ms(7),
                    faces: false,
                });
                if looks.is_multiple_of(line.print_every) {
                    ops.push_back(Op {
                        gap: line.print_gap,
                        run: ms(9),
                        faces: false,
                    });
                }
                op_at = t;
                natural = t + line.every;
                next_look = natural;
            }
            // The look's next op, once asked.
            if let Some(op) = ops.front().copied()
                && t >= op_at
            {
                turns.look_arrived(t);
                if op.faces {
                    let next_ms = next_look.saturating_duration_since(t).as_millis() as u64;
                    turns.faces_asked(t, Some(next_ms), true);
                }
                // The NPU: free, or held by an encoder's run.
                let mut start = t;
                if npu_free > t {
                    match first.plan_look(&turns, t, t) {
                        Plan::Wait(_) if npu_free <= t + first.hold => {
                            counted.held += 1;
                            counted.held_most = counted.held_most.max(npu_free - t);
                            start = npu_free;
                        }
                        _ => counted.on_cpu += 1,
                    }
                }
                let answered = start + op.run;
                npu_free = npu_free.max(answered);
                if op.faces
                    && let Some(after) = first.plan_share(&turns, answered)
                {
                    turns.shared(answered, after);
                    counted.shares += 1;
                    next_look = next_look.max(answered + after);
                }
                ops.pop_front();
                if let Some(next) = ops.front() {
                    op_at = answered + next.gap;
                }
                turns.look_done(answered);
                t = answered;
                continue;
            }
            // Light-ASD's reads: each face every hop, one after another.
            if t >= next_hop {
                reads.extend(0..line.faces);
                next_hop += line.hop;
            }
            if asd.is_none()
                && let Some(face) = reads.pop_front()
            {
                turns.waiting = Some(Waiting {
                    since: t,
                    run: ms(20),
                    visual: false,
                    place: 0,
                    deadline: first.run_deadline(t, ms(20)),
                    shared_until: None,
                });
                asd = Some((face, t, ms(20), false, first.run_deadline(t, ms(20))));
            }
            if let Some((face, since, expected, is_visual, deadline)) = asd {
                match first.plan_run(&turns, t, expected, deadline) {
                    Plan::Go if npu_free <= t => {
                        turns.waiting = None;
                        turns.run = Some((t, expected));
                        let took = if is_visual {
                            expected + line.over
                        } else {
                            ms(7)
                        };
                        npu_free = t + took;
                        asd = if is_visual {
                            counted.reads[face] += 1;
                            None
                        } else {
                            // Then the visual run, asked as the audio's
                            // answer comes.
                            let at = t + took;
                            let place = turns.cycle.ask(at, first.share_every);
                            turns.waiting = Some(Waiting {
                                since: at,
                                run: line.visual,
                                visual: true,
                                place,
                                deadline: first.run_deadline(at, line.visual),
                                shared_until: None,
                            });
                            Some((
                                face,
                                at,
                                line.visual,
                                true,
                                first.run_deadline(at, line.visual),
                            ))
                        };
                    }
                    Plan::Busy => {
                        turns.waiting = None;
                        counted.refused += 1;
                        if !is_visual {
                            counted.audio_refused += 1;
                        }
                        asd = None;
                    }
                    _ => {}
                }
                let _ = since;
            }
            if turns
                .run
                .is_some_and(|(start, _)| npu_free <= t && start < t)
            {
                turns.run = None;
            }
            t += ms(1);
        }
        counted
    }

    /// Whether a look's longest hold in a simulated minute is within 5 ms
    /// of the `said` ms npu.md gives for it.
    fn held_near(counted: &Counted, said: u64) -> bool {
        counted.held_most >= ms(said - 5) && counted.held_most <= ms(said + 5)
    }

    #[test]
    fn a_heard_lines_minute_keeps_every_look_on_the_npu_and_reads_once_a_second() {
        let first = LooksFirst::default();
        // Looking four times a second at a face that moves, a 380 ms
        // visual run asked each second (1 s reads): one share each second.
        let counted = heard_line(&first, Line::of(250, 1000, 380));
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert!(counted.held_most <= first.hold, "{counted:?}");
        // A look after one that also printed is held for the rest of the
        // run: at most 51 ms in this minute, as npu.md says.
        assert!(held_near(&counted, 51), "{counted:?}");
        assert!(counted.reads[0] >= 59, "{counted:?}");
        // The look after a share comes at most its own 8 ms faces run (and
        // up to 7 ms it waited behind an audio run) and 150 + 380 + 40 ms
        // after it: 335 ms later than it would have.
        assert!(counted.put_off_most <= ms(335), "{counted:?}");
        // Each second one look comes that much later: about three looks a
        // second while a line is heard, against four.
        assert!(counted.looks >= 160, "{counted:?}");
        // Fast reads (one each 0.5 s): two asks each cycle, so the turn
        // goes round them as for two faces, about 50 reads a minute; the
        // other ask is told busy, never a look.
        let counted = heard_line(&first, Line::of(250, 500, 380));
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert!(counted.held_most <= first.hold, "{counted:?}");
        assert!(counted.reads[0] >= 48, "{counted:?}");
        // At the worst run given a share (450 ms): put off at most
        // 8 + 7 + 150 + 450 + 40 - 250 = 405 ms, once a second.
        let counted = heard_line(&first, Line::of(250, 1000, 450));
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert!(counted.reads[0] >= 58, "{counted:?}");
        assert!(counted.put_off_most <= ms(405), "{counted:?}");
        // Past it (a board holding the NPU back): no share, every look on
        // time and on the NPU, and the reads told busy.
        let counted = heard_line(&first, Line::of(250, 1000, 460));
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert_eq!(counted.shares, 0, "{counted:?}");
        assert_eq!(counted.put_off_most, ms(0), "{counted:?}");
    }

    #[test]
    fn a_run_longer_than_expected_and_late_mesh_and_print_put_no_look_on_the_cpu() {
        // The review's cases on de11d6d8aa: every visual run 25 ms over its
        // expected length, the mesh 110 ms after its faces answer, the
        // print 85 ms after the mesh. A look waits within its hold, or the
        // read waits for the next cycle; none goes to the CPU.
        let first = LooksFirst::default();
        let line = Line {
            over: ms(25),
            mesh_gap: ms(110),
            ..Line::of(250, 1000, 380)
        };
        let counted = heard_line(&first, line);
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert!(counted.held_most <= first.hold, "{counted:?}");
        // At most 72 ms, as npu.md says.
        assert!(held_near(&counted, 72), "{counted:?}");
        // Every read is still made: the audio run goes between the ops,
        // and the visual run's window holds the longer tail within the
        // next look's hold.
        assert!(counted.reads[0] >= 59, "{counted:?}");
        // Over by 25 ms alone: the margin holds it, every read made.
        let over = heard_line(
            &first,
            Line {
                over: ms(25),
                ..Line::of(250, 1000, 380)
            },
        );
        assert_eq!(over.on_cpu, 0, "{over:?}");
        assert!(over.held_most <= first.hold, "{over:?}");
        assert!(over.reads[0] >= 59, "{over:?}");
        // A late mesh alone: no look on the CPU either.
        let late = heard_line(
            &first,
            Line {
                mesh_gap: ms(110),
                ..Line::of(250, 1000, 380)
            },
        );
        assert_eq!(late.on_cpu, 0, "{late:?}");
        assert!(late.held_most <= first.hold, "{late:?}");
        assert!(late.reads[0] >= 59, "{late:?}");
    }

    #[test]
    fn a_print_on_every_look_still_leaves_the_audio_run_its_place() {
        // The review's case on fc4c7969ca: a print on every look 95 ms
        // after its mesh, so a look's ops and its burst outlast the 250 ms
        // between looks. The audio run goes between the ops (it is short);
        // the visual run takes its share.
        let first = LooksFirst::default();
        for (print_gap, print_every) in [(95, 1), (85, 1), (95, 2)] {
            let line = Line {
                print_gap: ms(print_gap),
                print_every,
                ..Line::of(250, 1000, 380)
            };
            let counted = heard_line(&first, line);
            assert_eq!(counted.on_cpu, 0, "{line:?} {counted:?}");
            assert!(counted.held_most <= first.hold, "{line:?} {counted:?}");
            assert_eq!(counted.audio_refused, 0, "{line:?} {counted:?}");
            assert!(counted.reads[0] >= 55, "{line:?} {counted:?}");
        }
    }

    #[test]
    fn two_faces_read_in_the_same_order_share_the_window_in_turn() {
        // Two faces read each second, A then B: after two such seconds the
        // share goes to A one second and B the next, so each is read about
        // every other second.
        let first = LooksFirst::default();
        let line = Line {
            faces: 2,
            ..Line::of(250, 1000, 380)
        };
        let counted = heard_line(&first, line);
        assert_eq!(counted.on_cpu, 0, "{counted:?}");
        assert!(counted.reads[0] >= 27, "{counted:?}");
        assert!(counted.reads[1] >= 27, "{counted:?}");
    }

    #[test]
    fn the_expected_run_is_the_longest_of_the_last_30_s_or_the_guess() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let mut runs = VecDeque::new();
        assert_eq!(first.expected_run(&runs, t0, VISUAL_RUN_GUESS), ms(400));
        runs.extend([(t0, ms(299)), (t0, ms(354)), (t0, ms(301))]);
        assert_eq!(first.expected_run(&runs, t0, VISUAL_RUN_GUESS), ms(354));
        // One slow run (a first run, the board holding back) ages out.
        runs.push_back((t0 + ms(1000), ms(560)));
        assert_eq!(
            first.expected_run(&runs, t0 + ms(29_000), VISUAL_RUN_GUESS),
            ms(560)
        );
        assert_eq!(
            first.expected_run(&runs, t0 + ms(31_000), VISUAL_RUN_GUESS),
            ms(400)
        );
    }
}
