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
//! CPU, against the NPU goal's 0.1 %). On:
//!
//! - **an encoder starts only where the next look would wait for it at most
//!   [`LooksFirst::hold`]**: never while a look is under way or within
//!   [`LooksFirst::burst`] of one's answer (its mesh and print follow), and
//!   only if its expected run ends by the next look's arrival, as the eyes'
//!   cadence now says it comes less [`LooksFirst::early`], plus the hold.
//!   Otherwise it waits for that
//!   look, woken at each look's answer; and it is `busy` (never against the
//!   eyes' breaker) once waiting longer would leave too little of the eyes'
//!   1.2 s for its run and answer;
//! - **a look that finds an encoder running waits for it** while the run is
//!   expected to end within the hold from the look's arrival, so the look's
//!   whole ask stays inside the eyes' 150 ms; otherwise it is `busy` at
//!   once, as off.
//!
//! An encoder's expected run is the longest of its last [`RUNS_KEPT`], or
//! [`VISUAL_RUN_GUESS`] for the visual one (a few ms for the audio one)
//! before its first. The eyes' cadence is the shorter of the last two gaps
//! between `faces` asks (250 ms following a face, 500 ms while one sits
//! still, 600 ms with nobody there), [`LooksFirst::cadence`] before two;
//! with no `faces` ask for [`LooksFirst::stopped`] the eyes are not looking
//! and an encoder runs as it comes.
//!
//! Everything here is arithmetic on instants; `faces` keeps the [`Turns`]
//! under one lock and waits on its condition variable.
use std::time::{Duration, Instant};

/// The switch, in lamp-npu.service's environment: `on` exactly; off
/// otherwise.
pub const SWITCH: &str = "LAMP_NPU_LOOKS_FIRST";

/// An encoder's runs kept for its expected length: the longest of them.
pub const RUNS_KEPT: usize = 8;
/// The visual encoder's expected run before its first: above its p95 on
/// lamp-6baf (354 to 392 ms, 8 and 9 Dec).
pub const VISUAL_RUN_GUESS: Duration = Duration::from_millis(400);
/// Any other model's expected run before its first (the audio encoder's
/// p95 was 6.8 ms).
pub const RUN_GUESS: Duration = Duration::from_millis(20);

/// Looks first's lines, on with the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LooksFirst {
    /// The longest a look waits behind an encoder, from its arrival: the
    /// eyes give the whole ask 150 ms, and its own run (12 ms at p95 beside
    /// an encoder), its frame and its answer fit in the rest.
    pub hold: Duration,
    /// After a look's op is answered, how long the same look's `mesh` and
    /// `print` may still follow it (the eyes decode and crop between them,
    /// beside Light-ASD's own crops).
    pub burst: Duration,
    /// No `faces` ask for this long: the eyes are not looking (past their
    /// slowest cadence, 600 ms with nobody there).
    pub stopped: Duration,
    /// The eyes' cadence before two `faces` asks are seen: their quickest,
    /// `LOOK_EVERY`.
    pub cadence: Duration,
    /// How much sooner than the cadence says a look may come: a frame at 25
    /// a second (a look takes the newest frame once it is due, so the gaps
    /// run up to a frame long and the shortest of two may be).
    pub early: Duration,
    /// What the eyes give one Light-ASD ask, from its connection to its
    /// answer's last byte.
    pub asd_wait: Duration,
    /// What an encoder's ask keeps of that past its expected run: its
    /// answer, and the wait to be read behind a held look.
    pub asd_margin: Duration,
}

impl Default for LooksFirst {
    fn default() -> Self {
        Self {
            hold: Duration::from_millis(100),
            burst: Duration::from_millis(40),
            stopped: Duration::from_secs(1),
            cadence: Duration::from_millis(250),
            early: Duration::from_millis(40),
            asd_wait: Duration::from_millis(1200),
            asd_margin: Duration::from_millis(150),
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
    /// Run now (an encoder), or take the NPU if it is free (a look).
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
    /// The last `faces` ask's arrival, and the last two gaps before it,
    /// the newest first.
    pub faces_at: Option<Instant>,
    pub gaps: [Option<Duration>; 2],
}

impl Turns {
    /// A look's op arrived at `at`: a `faces` ask (`faces`) also times the
    /// eyes' cadence; a gap of `stopped` or more is none.
    pub fn look_arrived(&mut self, at: Instant, faces: bool, stopped: Duration) {
        self.look = Some(at);
        if faces {
            let gap = self
                .faces_at
                .and_then(|last| at.checked_duration_since(last))
                .filter(|gap| *gap < stopped);
            self.gaps = [gap, self.gaps[0]];
            self.faces_at = Some(at);
        }
    }

    /// The look's op was answered (or refused) at `at`.
    pub fn look_done(&mut self, at: Instant) {
        self.look = None;
        self.look_answered = Some(at);
    }

    /// The eyes' cadence now: the shorter of the last two gaps, or
    /// `guess` before any.
    pub fn cadence(&self, guess: Duration) -> Duration {
        match self.gaps {
            [Some(newest), Some(before)] => newest.min(before),
            [Some(gap), None] | [None, Some(gap)] => gap,
            [None, None] => guess,
        }
    }
}

impl LooksFirst {
    /// Whether an encoder's run expected to take `run` may start at `now`,
    /// its ask's answer due to start by `deadline`.
    pub fn plan_run(&self, turns: &Turns, now: Instant, run: Duration, deadline: Instant) -> Plan {
        if now >= deadline {
            return Plan::Busy;
        }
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
        // Its mesh and print may follow.
        if let Some(answered) = turns.look_answered
            && now < answered + self.burst
        {
            return wait(answered + self.burst);
        }
        let Some(faces_at) = turns.faces_at else {
            return Plan::Go;
        };
        if now >= faces_at + self.stopped {
            return Plan::Go;
        }
        let next = faces_at + turns.cadence(self.cadence);
        if now + run + self.early <= next + self.hold {
            return Plan::Go;
        }
        if now < next {
            // After the next look.
            wait(next)
        } else {
            // The next look is late and may come at any moment: wait for
            // it, or for the eyes to have stopped looking, at most until
            // the deadline.
            Plan::Wait((faces_at + self.stopped).min(deadline))
        }
    }

    /// Whether a look that arrived at `arrived` and finds the NPU held may
    /// wait for it at `now`: while the encoder's run is expected to end
    /// within the hold.
    pub fn plan_look(&self, turns: &Turns, arrived: Instant, now: Instant) -> Plan {
        let until = arrived + self.hold;
        if now >= until {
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
}

/// An encoder's expected run: the longest of `runs`, or `guess` before any.
pub fn expected_run(runs: &std::collections::VecDeque<Duration>, guess: Duration) -> Duration {
    runs.iter().copied().max().unwrap_or(guess)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// Looks at `at`, each answered 5 ms after it arrived.
    fn looked(first: &LooksFirst, at: &[Instant]) -> Turns {
        let mut turns = Turns::default();
        for &look in at {
            turns.look_arrived(look, true, first.stopped);
            turns.look_done(look + ms(5));
        }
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
    fn with_no_look_seen_or_the_looks_stopped_an_encoder_runs_as_it_comes() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        assert_eq!(
            first.plan_run(&Turns::default(), t0, ms(400), far),
            Plan::Go
        );
        let turns = looked(&first, &[t0]);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(1000), ms(400), far),
            Plan::Go
        );
        // Within a second of the last look, at the guessed 250 ms cadence,
        // a 400 ms run from 45 ms on would hold the next look 195 ms: it
        // waits for it.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(45), ms(400), far),
            Plan::Wait(t0 + ms(250))
        );
    }

    #[test]
    fn an_encoder_never_starts_during_a_look_or_before_its_mesh_and_print_can_follow() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let mut turns = looked(&first, &[t0 - ms(500)]);
        turns.look_arrived(t0, true, first.stopped);
        // Under way: a short audio run waits too, woken at its answer.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(2), ms(5), far),
            Plan::Wait(t0 + ms(42))
        );
        turns.look_done(t0 + ms(6));
        assert_eq!(
            first.plan_run(&turns, t0 + ms(10), ms(5), far),
            Plan::Wait(t0 + ms(46))
        );
        assert_eq!(first.plan_run(&turns, t0 + ms(46), ms(5), far), Plan::Go);
    }

    #[test]
    fn a_run_starts_where_the_next_look_waits_at_most_the_hold() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        // Looking every 500 ms (one face sitting still): right after a look
        // a 400 ms run ends before the next.
        let turns = looked(&first, &[t0 - ms(1000), t0 - ms(500), t0]);
        assert_eq!(turns.cadence(first.cadence), ms(500));
        assert_eq!(first.plan_run(&turns, t0 + ms(45), ms(400), far), Plan::Go);
        // Up to 100 ms into the next look should it come 40 ms early: 160
        // ms after this one.
        assert_eq!(first.plan_run(&turns, t0 + ms(160), ms(400), far), Plan::Go);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(161), ms(400), far),
            Plan::Wait(t0 + ms(500))
        );
        // Looking every 250 ms (following a face): a 400 ms run never fits
        // and waits each time for the next look.
        let turns = looked(&first, &[t0 - ms(500), t0 - ms(250), t0]);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(45), ms(400), far),
            Plan::Wait(t0 + ms(250))
        );
        // A 250 ms run fits right after a look, up to 60 ms after it.
        assert_eq!(first.plan_run(&turns, t0 + ms(45), ms(250), far), Plan::Go);
        assert_eq!(first.plan_run(&turns, t0 + ms(60), ms(250), far), Plan::Go);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(61), ms(250), far),
            Plan::Wait(t0 + ms(250))
        );
        // The audio encoder's few ms fit almost anywhere.
        assert_eq!(first.plan_run(&turns, t0 + ms(240), ms(7), far), Plan::Go);
    }

    #[test]
    fn a_late_look_is_waited_for_until_the_eyes_have_stopped_looking() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        let far = t0 + ms(10_000);
        let turns = looked(&first, &[t0 - ms(250), t0]);
        // 300 ms after a look due at 250: it may come at any moment.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(300), ms(400), far),
            Plan::Wait(t0 + ms(1000))
        );
        // Waited for until the run's deadline at most, never refused for
        // a look that may yet come.
        assert_eq!(
            first.plan_run(&turns, t0 + ms(300), ms(400), t0 + ms(600)),
            Plan::Wait(t0 + ms(600))
        );
        assert_eq!(
            first.plan_run(&turns, t0 + ms(600), ms(400), t0 + ms(600)),
            Plan::Busy
        );
    }

    #[test]
    fn the_cadence_is_the_shorter_of_the_last_two_gaps_and_a_long_pause_is_none() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        assert_eq!(Turns::default().cadence(ms(250)), ms(250));
        assert_eq!(looked(&first, &[t0]).cadence(ms(250)), ms(250));
        assert_eq!(
            looked(&first, &[t0, t0 + ms(600)]).cadence(ms(250)),
            ms(600)
        );
        // From 250 to 500: one more look at 250 before 500 is believed.
        let turns = looked(&first, &[t0, t0 + ms(250), t0 + ms(750)]);
        assert_eq!(turns.cadence(ms(250)), ms(250));
        let turns = looked(&first, &[t0, t0 + ms(250), t0 + ms(750), t0 + ms(1250)]);
        assert_eq!(turns.cadence(ms(250)), ms(500));
        // A gap of a second or more (the camera closed): none.
        let turns = looked(&first, &[t0, t0 + ms(2000)]);
        assert_eq!(turns.gaps, [None, None]);
        let turns = looked(&first, &[t0, t0 + ms(2000), t0 + ms(2500)]);
        assert_eq!(turns.gaps, [Some(ms(500)), None]);
        assert_eq!(turns.cadence(ms(250)), ms(500));
        // mesh and print never time the cadence.
        let mut turns = looked(&first, &[t0]);
        turns.look_arrived(t0 + ms(10), false, first.stopped);
        assert_eq!(turns.faces_at, Some(t0));
        assert_eq!(turns.gaps, [None, None]);
    }

    #[test]
    fn an_encoder_is_busy_once_waiting_would_leave_too_little_for_its_run() {
        let first = LooksFirst::default();
        let t0 = Instant::now();
        // 1.2 s for the ask, 0.4 s of run, 0.15 s margin: by 650 ms.
        let deadline = first.run_deadline(t0, ms(400));
        assert_eq!(deadline, t0 + ms(650));
        let turns = looked(&first, &[t0 - ms(250), t0]);
        assert_eq!(
            first.plan_run(&turns, t0 + ms(45), ms(400), deadline),
            Plan::Wait(t0 + ms(250))
        );
        // A look under way at 640 ms: waiting for it passes 650 ms.
        let mut later = looked(&first, &[t0 + ms(385)]);
        later.look_arrived(t0 + ms(635), true, first.stopped);
        assert_eq!(
            first.plan_run(&later, t0 + ms(640), ms(400), deadline),
            Plan::Busy
        );
        assert_eq!(
            first.plan_run(&Turns::default(), deadline, ms(400), deadline),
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
    fn the_expected_run_is_the_longest_kept_or_the_guess() {
        let mut runs = std::collections::VecDeque::new();
        assert_eq!(expected_run(&runs, VISUAL_RUN_GUESS), ms(400));
        runs.extend([ms(299), ms(354), ms(301)]);
        assert_eq!(expected_run(&runs, VISUAL_RUN_GUESS), ms(354));
    }
}
