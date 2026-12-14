//! When a run of scores is one hearing of the name.
//!
//! The models give a score every 80 ms, and a name that is said raises it
//! for several steps in a row. That is one hearing, said once, with the
//! highest score it reached. A fall or a gap ends the hearing.
//! Its first sign is said as soon as the score reaches the bar ([`Hearings::rising`],
//! `name/rising`, #782): a person looks up at their name as it is said.
use lamp_msgs::{NameHeard, StopHeard};
use std::time::{Duration, Instant};

/// End an open run if scores stop arriving for the source gap interval.
pub const GAP: Duration = Duration::from_millis(500);
/// Four 80 ms model steps. Merge nearby peaks of one name without delaying
/// either its first sign or its report. Compare sound time, even for a late grid.
const SAME_CALL: Duration = Duration::from_millis(320);
/// Stop words retain their independent one-second cooldown.
pub const HOLD_OFF: Duration = Duration::from_secs(1);

pub struct Hearings {
    least: f32,
    /// A hearing going on: when it began and the highest score so far.
    open: Option<(Instant, f32)>,
    last_score: Option<Instant>,
    closed_through: Option<Instant>,
    /// Whether the open hearing's first sign has been said.
    rising_said: bool,
}

impl Hearings {
    /// Scores of `least` or more are the name being heard.
    pub fn new(least: f32) -> Self {
        Self {
            least,
            open: None,
            last_score: None,
            closed_through: None,
            rising_said: false,
        }
    }

    /// Whether a hearing is going on.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The first sign of a hearing that has just begun, once: the score it
    /// began with, and how long ago it reached the bar. Nothing when no
    /// hearing is open or its first sign has been said.
    pub fn rising(&mut self, now: Instant) -> Option<NameHeard> {
        let (began, score) = self.open?;
        if self.rising_said {
            return None;
        }
        self.rising_said = true;
        Some(NameHeard {
            score,
            ago_ms: u32::try_from(now.saturating_duration_since(began).as_millis())
                .unwrap_or(u32::MAX),
        })
    }

    /// When the hearing going on began, if one is.
    pub fn began(&self) -> Option<Instant> {
        self.open.map(|(began, _)| began)
    }

    fn close(&mut self, now: Instant) -> Option<NameHeard> {
        let (began, score) = self.open.take()?;
        self.closed_through = self.last_score.take().map(|last| last + SAME_CALL);
        Some(NameHeard {
            score,
            ago_ms: u32::try_from(now.saturating_duration_since(began).as_millis())
                .unwrap_or(u32::MAX),
        })
    }

    /// A score that came at `now`, of the sound at `now`. A hearing, if one
    /// is over with it.
    pub fn score(&mut self, score: f32, now: Instant) -> Option<NameHeard> {
        self.score_of(score, now, now)
    }

    /// A score that came at `now`, of the sound at `at` (#6114): a woken
    /// grid's best for a name can come a second or more after the name was
    /// said, and a hearing it opens is dated from `at`, so its `ago_ms`
    /// reaches back to the sound and the voice puts the name where it was
    /// said. Ignore a replay of sound already covered by a closed run.
    pub fn score_of(&mut self, score: f32, at: Instant, now: Instant) -> Option<NameHeard> {
        let at = at.min(now);
        if let Some(end) = self.closed_through
            && at < end
        {
            // A dip can be followed by a sustained second peak. Keep that
            // peak together, but never extend the interval for quiet steps
            // or let late sound move the boundary of a newer open call.
            if self.open.is_none() && score >= self.least {
                self.closed_through = Some(end.max(at + SAME_CALL));
            }
            return None;
        }
        if self.open.is_some() || score >= self.least {
            self.last_score = Some(self.last_score.map_or(at, |last| last.max(at)));
        }
        match (&mut self.open, score >= self.least) {
            (Some((began, highest)), true) => {
                *highest = highest.max(score.min(1.0));
                *began = (*began).min(at);
                None
            }
            (Some(_), false) => self.close(now),
            (None, true) => {
                self.open = Some((at, score.min(1.0)));
                self.rising_said = false;
                None
            }
            (None, false) => None,
        }
    }

    /// The sound stopped coming, or some of it was lost: a hearing that
    /// is open is said as it stands, dated from when it began.
    pub fn cut(&mut self, now: Instant) -> Option<NameHeard> {
        self.close(now)
    }

    /// Time has passed with no score. Flush the last run on a source gap.
    pub fn tick(&mut self, now: Instant) -> Option<NameHeard> {
        self.last_score
            .is_some_and(|last| now.saturating_duration_since(last) >= GAP)
            .then(|| self.close(now))
            .flatten()
    }
}

/// When a stop word is heard (#828, `docs/stop-word.md`): at the first step
/// the stop model's score reaches the bar, said at once, since a stop is
/// wanted now and not when the word is over; then nothing new for
/// [`HOLD_OFF`], so one word is one hearing.
pub struct Stops {
    least: f32,
    quiet_until: Option<Instant>,
}

impl Stops {
    /// Scores of `least` or more are a stop word being heard.
    pub fn new(least: f32) -> Self {
        Self {
            least,
            quiet_until: None,
        }
    }

    /// The stop model's score for a step: a hearing at the step it first
    /// reaches the bar, outside the hold-off of the last one.
    pub fn score(&mut self, score: f32, now: Instant) -> Option<StopHeard> {
        if score < self.least || self.quiet_until.is_some_and(|until| now < until) {
            return None;
        }
        self.quiet_until = Some(now + HOLD_OFF);
        Some(StopHeard { score, ago_ms: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-step dip below the name bar still belongs to the same call.
    #[test]
    fn issue_6114_a_dip_inside_a_call_still_says_the_name_once() {
        let start = Instant::now();
        let (mut name, mut nears) = (Hearings::new(0.9), Hearings::new(0.5));
        let (mut heard, mut near) = (Vec::new(), Vec::new());
        for (step, score) in [0.2, 0.93, 0.7, 0.972, 0.6, 0.2, 0.1]
            .into_iter()
            .enumerate()
        {
            let at = start + Duration::from_millis(80 * step as u64);
            heard.extend(name.score(score, at));
            near.extend(nears.score(score, at));
        }
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!(heard[0].score >= 0.9, "{heard:?}");
        assert_eq!(near.len(), 1, "{near:?}");
    }

    #[test]
    fn late_scores_after_the_fall_never_repeat_the_call_or_its_rise() {
        let start = Instant::now();
        let mut name = Hearings::new(0.9);
        let mut rises = Vec::new();
        let mut heard = Vec::new();
        // The first grid has fallen. A woken grid delivers two high
        // scores for the tail of that call after quiet first-grid scores.
        for (sound, arrival, score) in [
            (0, 0, 0.93),
            (80, 80, 0.2),
            (1_920, 1_920, 0.1),
            (160, 2_000, 0.97),
            (2_080, 2_080, 0.1),
            (240, 2_160, 0.98),
            (320, 2_160, 0.1),
        ] {
            let now = start + ms(arrival);
            heard.extend(name.score_of(score, start + ms(sound), now));
            rises.extend(name.rising(now));
        }
        assert_eq!(rises.len(), 1);
        assert_eq!(heard.len(), 1);
        assert!(!name.is_open());

        // A genuine repeat in that same catch-up batch still counts.
        let came = start + ms(2_160);
        assert_eq!(name.score_of(0.97, start + ms(720), came), None);
        assert_eq!(name.rising(came).unwrap().ago_ms, 1_440);
        assert_eq!(
            name.score_of(0.2, start + ms(800), came).unwrap().ago_ms,
            1_440
        );
    }

    /// Distinct rises from the same late batch must both count.
    #[test]
    fn issue_6114_a_late_call_after_a_stray_in_the_same_batch_is_heard() {
        let start = Instant::now();
        let came = start + Duration::from_millis(2_400);
        let mut name = Hearings::new(0.9);
        let mut heard = Vec::new();
        let at = |ms: u64| start + Duration::from_millis(ms);
        for (sound, score) in [
            (0, 0.95),
            (80, 0.3),
            (1_500, 0.97),
            (1_580, 0.98),
            (1_660, 0.3),
        ] {
            heard.extend(name.score_of(score, at(sound), came));
        }
        heard.extend(name.tick(came + Duration::from_secs(1)));
        assert_eq!(heard.len(), 2, "the stray and the call: {heard:?}");
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// #782: the first sign as the score reaches the bar, once, before the
    /// hearing itself, which is said when the score falls as before.
    #[test]
    fn a_hearing_is_first_signed_as_it_begins_and_said_when_it_falls() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        assert_eq!(hearings.score(0.2, start), None);
        assert_eq!(hearings.rising(start), None);
        let opened = start + ms(80);
        assert!(!hearings.is_open());
        assert_eq!(hearings.score(0.93, opened), None);
        assert!(hearings.is_open());
        let first = hearings.rising(opened).unwrap();
        assert_eq!((first.score, first.ago_ms), (0.93, 0));
        assert_eq!(hearings.rising(opened + ms(80)), None);
        // It goes on rising, then falls: one hearing, at its highest, dated
        // from the first sign.
        assert_eq!(hearings.score(1.0, opened + ms(80)), None);
        let said = hearings.score(0.1, opened + ms(480)).unwrap();
        assert_eq!((said.score, said.ago_ms), (1.0, 480));
        // A new rise counts at four steps after the fall, before 1 s.
        let again = opened + ms(800);
        assert_eq!(hearings.score(0.95, again), None);
        assert_eq!(hearings.rising(again).map(|sign| sign.score), Some(0.95));
    }

    /// #6114 (lamp-52e6, #6078): "Lamp" at a line's start reached the bar
    /// only on a woken grid's score, given about a second after it was said.
    /// Dated by when it came, its `ago_ms` put the name past the voice's
    /// 1.3 s start window; dated by the sound it is of, it reaches back to
    /// the start. A late score of the same call is not a second hearing.
    #[test]
    fn a_hearing_is_dated_by_the_sound_its_score_is_of() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        // The first grid alone: under the bar at the start.
        assert_eq!(hearings.score(0.4, start), None);
        // At 1.2 s the woken grid's 0.94 comes, of the sound at 0.08 s.
        let came = start + ms(1_200);
        assert_eq!(hearings.score_of(0.94, start + ms(80), came), None);
        let first = hearings.rising(came).unwrap();
        assert_eq!(first.ago_ms, 1_120, "back to the sound, not 0");
        // Its next score falls: the hearing is said, dated from the sound.
        let said = hearings
            .score_of(0.2, start + ms(160), came + ms(80))
            .unwrap();
        assert_eq!((said.score, said.ago_ms), (0.94, 1_200));
        // A late duplicate of sound already covered is ignored.
        assert_eq!(
            hearings.score_of(0.95, start + ms(80), came + ms(160)),
            None
        );
        assert!(!hearings.is_open());
        // A first-grid hearing that a late score of earlier sound joins is
        // dated from the earlier sound.
        let mut joined = Hearings::new(0.9);
        let at = start + ms(5_000);
        assert_eq!(joined.score(0.92, at), None);
        assert_eq!(joined.score_of(0.97, at - ms(400), at + ms(80)), None);
        let said = joined.score(0.1, at + ms(160)).unwrap();
        assert_eq!((said.score, said.ago_ms), (0.97, 560));
    }

    #[test]
    fn a_run_of_high_scores_is_one_hearing_said_when_the_score_falls() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        // Talk, then the name over four steps, then talk.
        let scores = [0.01, 0.2, 0.93, 0.999, 0.97, 0.95, 0.3, 0.02];
        let mut said = Vec::new();
        for (step, score) in scores.into_iter().enumerate() {
            if let Some(heard) = hearings.score(score, start + ms(80 * step as u64)) {
                said.push((step, heard));
            }
        }
        // Once, at the step the score fell, with the highest it reached
        // and how long ago it began.
        assert_eq!(said.len(), 1);
        let (step, heard) = said[0];
        assert_eq!(step, 6);
        assert_eq!(heard.score, 0.999);
        assert_eq!(heard.ago_ms, 320);
        assert_eq!(heard.check(), Ok(()));
    }

    #[test]
    fn a_sustained_score_never_creates_multiple_calls() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        let mut said = Vec::new();
        // Three seconds of nothing but high scores, 80 ms apart.
        for step in 0..38u64 {
            if let Some(heard) = hearings.score(0.95, start + ms(80 * step)) {
                said.push((step, heard.ago_ms));
            }
        }
        assert!(said.is_empty());
        assert_eq!(hearings.score(0.1, start + ms(3040)).unwrap().ago_ms, 3040);
    }

    /// Sound lost in the middle of a hearing: said at once, and dated from
    /// its first high score, not 0.8 s before it.
    #[test]
    fn a_hearing_cut_short_is_said_then_and_dated_from_when_it_began() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        assert_eq!(hearings.cut(start), None);
        assert_eq!(hearings.score(0.97, start + ms(80)), None);
        let heard = hearings.cut(start + ms(240)).unwrap();
        assert_eq!((heard.score, heard.ago_ms), (0.97, 160));
        assert_eq!(hearings.cut(start + ms(300)), None);
        assert_eq!(hearings.score(1.0, start + ms(560)), None);
        assert!(hearings.tick(start + ms(1_060)).is_some());
    }

    #[test]
    fn a_stop_word_is_said_at_the_step_it_reaches_the_bar_and_once_a_second() {
        let start = Instant::now();
        let mut stops = Stops::new(0.9);
        assert_eq!(stops.score(0.89, start), None);
        let heard = stops.score(0.93, start + ms(80)).unwrap();
        assert_eq!((heard.score, heard.ago_ms), (0.93, 0));
        // The same word, still over the bar: not said again.
        assert_eq!(stops.score(0.99, start + ms(160)), None);
        assert_eq!(stops.score(0.99, start + ms(80) + HOLD_OFF - ms(1)), None);
        // A second later, another word is another hearing.
        let again = stops.score(0.95, start + ms(80) + HOLD_OFF).unwrap();
        assert_eq!(again.score, 0.95);
    }

    #[test]
    fn a_hearing_whose_sound_stops_coming_is_said_by_the_clock() {
        let start = Instant::now();
        let mut hearings = Hearings::new(0.9);
        assert_eq!(hearings.score(0.96, start), None);
        assert_eq!(hearings.tick(start + ms(400)), None);
        let heard = hearings.tick(start + ms(800)).unwrap();
        assert_eq!((heard.score, heard.ago_ms), (0.96, 800));
        // Nothing is open, so the clock says nothing more.
        assert_eq!(hearings.tick(start + ms(5_000)), None);
        // And a score under the least never opens one.
        assert_eq!(hearings.score(0.89, start + ms(6_000)), None);
        assert_eq!(hearings.tick(start + ms(9_000)), None);
    }
}
