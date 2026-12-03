//! Skills follow the person's quiet hours (#8866), the one window Actions
//! keeps and says on `quiet/window` (`lamp_msgs::QuietWindow`), set from
//! the app with `quiet.set`.
//!
//! A manifest names the window instead of fixed hours in two places:
//!
//! - `[limits] during = "quiet"`: the skill's output ceilings hold while
//!   the window is on and the local time is inside it, and not at all
//!   while it is off ([`night`], `crate::limits`).
//! - A trigger's `during = { after = "quiet_start", for = "2h" }` or
//!   `{ after = "quiet_end", for = "5h" }`: the trigger may hold from the
//!   window's start, or its end, for that long, whether the window is on
//!   or off ([`Follows`]). Off lifts the ceilings only; the evening glow
//!   and the morning hum keep their hours. Only a night-like window moves
//!   them ([`night_like`]: a start from 18:00 to 02:59 and an end from
//!   04:00 to 11:59); any other, a nap in the afternoon say, leaves them at
//!   the default window's start and end, 21:00 and 06:00, while the
//!   ceilings still follow it.
//!
//! The old `{ from = "HH:MM", to = "HH:MM" }` form is unchanged and never
//! follows the window. With no window heard yet, the window is the lamp's
//! old fixed night ([`QuietWindow::default`], on, 21:00 to 06:00), so a
//! lamp nobody set behaves as before; a window heard is kept while Actions
//! is down, since it is the person's setting, not a reading.
use crate::{Skill, daily::Window};
use lamp_bus::Bus;
use lamp_msgs::{MINUTES_A_DAY, QuietWindow};
use std::time::{Duration, Instant};

/// How often the kept `quiet/window` is read: as often as Actions says it.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);

/// `[limits] during`'s word for the window.
pub const LIMITS_WORD: &str = "quiet";

/// Which end of the window a trigger's hours begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// `after = "quiet_start"`.
    Start,
    /// `after = "quiet_end"`.
    End,
}

/// A trigger's hours from one end of the window, `minutes` long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Follows {
    pub after: Anchor,
    pub minutes: u16,
}

impl Follows {
    /// `after` is `quiet_start` or `quiet_end`, and `lasting` a whole
    /// number of minutes or hours, from a minute to less than a day
    /// (`30m`, `2h`), so the hours it makes always have a start and an end
    /// that differ.
    pub fn parse(after: &str, lasting: &str) -> Result<Self, String> {
        let after = match after {
            "quiet_start" => Anchor::Start,
            "quiet_end" => Anchor::End,
            other => {
                return Err(format!(
                    "after {other:?}: quiet_start or quiet_end, the quiet hours' start or end"
                ));
            }
        };
        let us = crate::duration_us(lasting)?;
        let minutes = (us % 60_000_000 == 0)
            .then_some(us / 60_000_000)
            .filter(|minutes| (1..u64::from(MINUTES_A_DAY)).contains(minutes))
            .ok_or_else(|| format!("for {lasting:?}: whole minutes, from 1m to less than a day"))?;
        Ok(Self {
            after,
            minutes: minutes as u16,
        })
    }

    /// The hours these make with `quiet`, on or off: from its start or
    /// end when it is [`night_like`], else from the default window's.
    pub fn window(&self, quiet: &QuietWindow) -> Window {
        let default = QuietWindow::default();
        let quiet = if night_like(quiet) { quiet } else { &default };
        let from = match self.after {
            Anchor::Start => quiet.start,
            Anchor::End => quiet.end,
        } % MINUTES_A_DAY;
        Window::of_minutes(from, (from + self.minutes) % MINUTES_A_DAY)
            .expect("a checked length below a day makes a window")
    }
}

/// Earliest and latest start, and earliest and latest end, of a window the
/// evening glow and the morning hum follow, in minutes of the local day: a
/// start from 18:00 through midnight to 02:59, an end from 04:00 to 11:59.
pub const NIGHT_STARTS: (u16, u16) = (18 * 60, 3 * 60);
pub const NIGHT_ENDS: (u16, u16) = (4 * 60, 12 * 60);

/// Whether `quiet` is a night: it starts in the evening or the small hours
/// ([`NIGHT_STARTS`]) and ends in the morning ([`NIGHT_ENDS`]). Only such a
/// window moves the evening glow and the morning hum; a window in the day
/// (13:00 to 15:00) or one that ends before midnight (22:00 to 23:00) would
/// put the glow at noon or the hum at night, so they keep the default
/// window's hours. The ceilings follow any window.
pub fn night_like(quiet: &QuietWindow) -> bool {
    let (late, early) = NIGHT_STARTS;
    let (morning, noon) = NIGHT_ENDS;
    quiet.check().is_ok()
        && (quiet.start >= late || quiet.start < early)
        && (morning..noon).contains(&quiet.end)
}

/// The night ceilings' hours: the window while it is on, none while off.
pub fn night(quiet: &QuietWindow) -> Option<Window> {
    if !quiet.on || quiet.check().is_err() {
        return None;
    }
    Window::of_minutes(quiet.start, quiet.end)
}

/// Each trigger that follows the window takes the hours it makes now. One
/// with fixed hours is left as it is.
pub fn follow(skills: &mut [Skill], quiet: &QuietWindow) {
    for trigger in skills
        .iter_mut()
        .flat_map(|skill| skill.triggers.iter_mut())
    {
        if let Some(follows) = trigger.follows_quiet {
            trigger.during = Some(follows.window(quiet));
        }
    }
}

/// Skills' end of `quiet/window`: the newest window Actions said, read at
/// most once a second, kept when nothing new can be read.
pub struct Heard {
    bus: Bus,
    looked: Option<Instant>,
    window: QuietWindow,
}

impl Heard {
    pub fn on(bus: Bus) -> Self {
        Self {
            bus,
            looked: None,
            window: QuietWindow::default(),
        }
    }

    /// The window now. Never waits longer than a file read.
    pub fn now(&mut self) -> QuietWindow {
        let now = Instant::now();
        if self
            .looked
            .is_none_or(|at| now.duration_since(at) >= LOOK_EVERY)
        {
            self.looked = Some(now);
            if let Some(window) = self
                .bus
                .latest(QuietWindow::TOPIC)
                .ok()
                .flatten()
                .as_ref()
                .and_then(QuietWindow::from_message)
            {
                self.window = window;
            }
        }
        self.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATE: QuietWindow = QuietWindow {
        on: true,
        start: 22 * 60,
        end: 7 * 60,
    };

    #[test]
    fn hours_follow_either_end_and_may_cross_midnight() {
        let evening = Follows::parse("quiet_start", "2h").unwrap();
        let morning = Follows::parse("quiet_end", "5h").unwrap();
        let old = QuietWindow::default();
        assert_eq!(
            evening.window(&old),
            Window::parse("21:00", "23:00").unwrap()
        );
        assert_eq!(
            morning.window(&old),
            Window::parse("06:00", "11:00").unwrap()
        );
        assert_eq!(
            evening.window(&LATE),
            Window::parse("22:00", "00:00").unwrap()
        );
        assert_eq!(
            morning.window(&LATE),
            Window::parse("07:00", "12:00").unwrap()
        );
        // Off moves nothing: the glow and the hum keep their hours.
        let off = QuietWindow { on: false, ..LATE };
        assert_eq!(evening.window(&off), evening.window(&LATE));
        let late_start = QuietWindow {
            on: true,
            start: 23 * 60 + 30,
            end: 6 * 60,
        };
        assert_eq!(
            evening.window(&late_start),
            Window::parse("23:30", "01:30").unwrap()
        );
        assert_eq!(
            Follows::parse("quiet_end", "90m").unwrap().minutes,
            90,
            "minutes too"
        );
    }

    /// A window that is not a night leaves the glow and the hum at the
    /// default hours; the ceilings still follow it.
    #[test]
    fn only_a_night_moves_the_glow_and_the_hum() {
        let evening = Follows::parse("quiet_start", "2h").unwrap();
        let morning = Follows::parse("quiet_end", "5h").unwrap();
        let at = |start: u16, end: u16| QuietWindow {
            on: true,
            start,
            end,
        };
        let default = (
            Window::parse("21:00", "23:00").unwrap(),
            Window::parse("06:00", "11:00").unwrap(),
        );
        // A nap, an evening that ends before midnight, a day shift's
        // sleep, a start in the morning.
        for quiet in [
            at(13 * 60, 15 * 60),
            at(22 * 60, 23 * 60),
            at(8 * 60, 16 * 60),
            at(3 * 60, 9 * 60),
            at(17 * 60 + 59, 6 * 60),
            at(22 * 60, 12 * 60),
            at(22 * 60, 3 * 60 + 59),
        ] {
            assert!(!night_like(&quiet), "{quiet:?}");
            assert_eq!(
                (evening.window(&quiet), morning.window(&quiet)),
                default,
                "{quiet:?}"
            );
            assert_eq!(night(&quiet), Window::of_minutes(quiet.start, quiet.end));
        }
        // The bounds themselves are nights.
        for quiet in [
            at(18 * 60, 4 * 60),
            at(2 * 60 + 59, 11 * 60 + 59),
            at(0, 7 * 60),
        ] {
            assert!(night_like(&quiet), "{quiet:?}");
            assert_eq!(
                evening.window(&quiet),
                Window::of_minutes(quiet.start, (quiet.start + 120) % MINUTES_A_DAY).unwrap()
            );
        }
    }

    #[test]
    fn a_follow_names_an_end_and_a_length_under_a_day() {
        for (after, lasting) in [
            ("quiet", "2h"),
            ("start", "2h"),
            ("quiet_start", "24h"),
            ("quiet_start", "1440m"),
            ("quiet_start", "0m"),
            ("quiet_start", "90s"),
            ("quiet_start", "two hours"),
        ] {
            assert!(Follows::parse(after, lasting).is_err(), "{after} {lasting}");
        }
        assert!(Follows::parse("quiet_start", "1439m").is_ok());
        assert!(Follows::parse("quiet_end", "1m").is_ok());
    }

    #[test]
    fn the_night_is_the_window_only_while_it_is_on() {
        assert_eq!(night(&LATE), Some(Window::parse("22:00", "07:00").unwrap()));
        assert_eq!(night(&QuietWindow { on: false, ..LATE }), None);
        assert_eq!(
            night(&QuietWindow::default()),
            Some(Window::parse("21:00", "06:00").unwrap())
        );
    }

    #[test]
    fn the_window_heard_is_kept_and_the_default_comes_first() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut heard = Heard::on(bus.clone());
        assert_eq!(heard.now(), QuietWindow::default());
        let mut actions = bus
            .publisher_declared(
                QuietWindow::TOPIC,
                &QuietWindow::declaration(),
                QuietWindow::SOURCE,
            )
            .unwrap();
        actions.publish_json(1, &LATE).unwrap();
        // Read again only once a second has passed.
        assert_eq!(heard.now(), QuietWindow::default());
        heard.looked = None;
        assert_eq!(heard.now(), LATE);
        // Something that is not a window keeps the last one heard.
        actions
            .publish_json(2, &serde_json::json!({"on": true}))
            .unwrap();
        heard.looked = None;
        assert_eq!(heard.now(), LATE);
        std::fs::remove_dir_all(root.path().join(QuietWindow::TOPIC)).unwrap();
        heard.looked = None;
        assert_eq!(heard.now(), LATE, "Actions gone: the person's window stays");
    }
}
