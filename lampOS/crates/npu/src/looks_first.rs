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
//! as it is asked (10 Dec's monitor stand-in: 0.2 to 0.8 % of looks on the
//! CPU, against the NPU goal's 0.1 %).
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
//!   eyes have stopped looking, and it runs as it comes;
//! - **a look that finds an encoder running waits for it** while the run is
//!   expected to end within the hold from the look's arrival, so the look's
//!   whole ask stays inside the eyes' 150 ms; otherwise it is `busy` at
//!   once, as off.
//!
//! Eyes that say no due (a build before it, or without `,asd`) get exactly
//! what off gives: an encoder runs as it comes and a look behind one is
//! `busy` at once.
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
/// lamp-6baf (354 to 392 ms, 8 and 9 Dec).
pub const VISUAL_RUN_GUESS: Duration = Duration::from_millis(400);
/// Any other model's expected run with none kept (the audio encoder's p95
/// was 6.8 ms).
pub const RUN_GUESS: Duration = Duration::from_millis(20);
/// The longest `next_ms` taken; one past it is none.
pub const MOST_NEXT_MS: u64 = 10_000;

/// Looks first's lines, on with the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LooksFirst {
    /// The longest a look waits behind an encoder, from its arrival: the
    /// eyes give the whole ask 150 ms, and its own run (12 ms at p95 beside
    /// an encoder), its frame and its answer fit in the rest.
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
}

impl Default for LooksFirst {
    fn default() -> Self {
        Self {
            hold: Duration::from_millis(100),
            burst: Duration::from_millis(120),
            stopped: Duration::from_secs(1),
            early: Duration::from_millis(5),
            asd_wait: Duration::from_millis(1200),
            asd_margin: Duration::from_millis(150),
            runs_for: Duration::from_secs(30),
        }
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
    /// When the eyes' next look is due, as their last `faces` ask said;
    /// `None` when it said none.
    pub due: Option<Instant>,
}

impl Turns {
    /// A look's op arrived at `at`.
    pub fn look_arrived(&mut self, at: Instant) {
        self.look = Some(at);
    }

    /// A `faces` ask that arrived at `at` said the next look is due
    /// `next_ms` after it, or said nothing.
    pub fn faces_asked(&mut self, at: Instant, next_ms: Option<u64>) {
        self.due = next_ms
            .filter(|ms| *ms <= MOST_NEXT_MS)
            .map(|ms| at + Duration::from_millis(ms));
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
        // A look under way: after it, woken at its answer.
        if turns.look.is_some() {
            return wait(now + self.burst);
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
        turns.faces_asked(at, next_ms);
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
        turns.faces_asked(t0 + ms(250), None);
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
        turns.faces_asked(t0, Some(500));
        // Under way: a short audio run waits too, woken at its answer.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(2), ms(5), far),
            Plan::Wait(t0 + ms(122))
        );
        turns.look_done(t0 + ms(6));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(10), ms(5), far),
            Plan::Wait(t0 + ms(126))
        );
        assert_eq!(first.plan_run(&turns, t0 + ms(126), ms(5), far), Plan::Go);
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
        turns.faces_asked(t0, Some(250));
        turns.look_done(t0 + ms(5));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(125), ms(400), far),
            Plan::Wait(t0 + ms(250))
        );
        // And the other way: 250 ms apart, the next due in 500 ms.
        let mut turns = looked(t0 - ms(250), Some(250));
        turns.look_arrived(t0);
        turns.faces_asked(t0, Some(500));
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
        turns.faces_asked(t0 + ms(620), Some(250));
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
