//! What the person wants of the lamp over time (the core loop's goals,
//! #9152, `docs/core-loop.md`): quiet hours, focus windows and the budget of
//! nudges the lamp may start itself. The policy keeps them and is the only
//! publisher of `goals/state` (latest); anything may ask it to change them
//! on `goals/set` (an event). Times and counts only: no words, no person's
//! name.
use crate::Invalid;
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

/// Minutes in a day: a window's ends are minutes after local midnight.
pub const DAY_MINUTES: u16 = 24 * 60;
/// The budget of nudges when nobody has set one: one an hour and six a day
/// (the product owner, 30 Nov 2026).
pub const NUDGES_PER_HOUR: u8 = 1;
pub const NUDGES_PER_DAY: u8 = 6;
/// At most this many focus windows are kept.
pub const MOST_FOCUS: usize = 8;
/// What a [`GoalSet`] may change.
pub const GOAL_KINDS: [&str; 3] = ["quiet_hours", "focus", "nudge_budget"];
/// What a [`GoalSet`] may do.
pub const GOAL_OPS: [&str; 2] = ["set", "clear"];
/// Who may have set the goals last: who asks on `goals/set`, or the defaults.
pub const GOAL_SETTERS: [&str; 4] = ["person", "app", "agent", "default"];

/// A stretch of the lamp's local day, from `from_min` up to `to_min`, both
/// minutes after midnight. One that ends before it begins runs past
/// midnight (22:00 to 07:00 is `1320` to `420`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalWindow {
    pub from_min: u16,
    pub to_min: u16,
}

impl GoalWindow {
    pub fn check(&self) -> Result<(), Invalid> {
        if self.from_min >= DAY_MINUTES || self.to_min >= DAY_MINUTES {
            return Err(Invalid("a window's ends are 0 to 1439 minutes".into()));
        }
        if self.from_min == self.to_min {
            return Err(Invalid("a window has a length".into()));
        }
        Ok(())
    }

    /// Whether `minute` (after local midnight) is inside, its start in and
    /// its end out.
    pub fn holds(&self, minute: u16) -> bool {
        if self.from_min < self.to_min {
            (self.from_min..self.to_min).contains(&minute)
        } else {
            minute >= self.from_min || minute < self.to_min
        }
    }
}

/// The goals as they are now (`goals/state`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goals {
    /// The lamp starts nothing itself in this window, a reminder the person
    /// set aside. None unless set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_hours: Option<GoalWindow>,
    /// Windows the person asked to keep for work: the same, every day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub focus: Vec<GoalWindow>,
    /// At most this many nudges an hour and a day, from every source.
    pub nudges_per_hour: u8,
    pub nudges_per_day: u8,
    /// Who set the goals last (`person`, `app`, `agent`, `default`), and
    /// when, in Unix milliseconds (0 for the defaults).
    pub set_by: String,
    pub set_at_unix_ms: u64,
}

impl Default for Goals {
    fn default() -> Self {
        Self {
            quiet_hours: None,
            focus: Vec::new(),
            nudges_per_hour: NUDGES_PER_HOUR,
            nudges_per_day: NUDGES_PER_DAY,
            set_by: "default".into(),
            set_at_unix_ms: 0,
        }
    }
}

impl Goals {
    pub const TYPE: &str = "lamp_msgs/Goals";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "goals/state";

    /// The newest goals, kept for a part that starts later.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if let Some(window) = &self.quiet_hours {
            window.check()?;
        }
        if self.focus.len() > MOST_FOCUS {
            return Err(Invalid("at most eight focus windows".into()));
        }
        for window in &self.focus {
            window.check()?;
        }
        if self.nudges_per_day < self.nudges_per_hour {
            return Err(Invalid("a day's nudges are at least an hour's".into()));
        }
        // A category, never free text: a saved file must not carry words
        // onto `goals/state` (Reviewer-four, #9160).
        if !GOAL_SETTERS.contains(&self.set_by.as_str()) {
            return Err(Invalid(
                "who set the goals is person, app, agent or default".into(),
            ));
        }
        Ok(())
    }

    /// Whether the lamp's own initiative is held at `minute` (after local
    /// midnight): inside the quiet hours or a focus window.
    pub fn quiet_at(&self, minute: u16) -> bool {
        self.quiet_hours.is_some_and(|window| window.holds(minute))
            || self.focus.iter().any(|window| window.holds(minute))
    }

    /// `set` applied: the goals after it, or why it is refused.
    pub fn applied(&self, set: &GoalSet, unix_ms: u64) -> Result<Self, Invalid> {
        set.check()?;
        let mut next = self.clone();
        match (set.op.as_str(), set.kind.as_str()) {
            ("set", "quiet_hours") => next.quiet_hours = set.window,
            ("clear", "quiet_hours") => next.quiet_hours = None,
            ("set", "focus") => {
                let window = set.window.expect("checked: a focus set has a window");
                if !next.focus.contains(&window) {
                    next.focus.push(window);
                }
            }
            ("clear", "focus") => match set.window {
                Some(window) => next.focus.retain(|kept| *kept != window),
                None => next.focus.clear(),
            },
            ("set", "nudge_budget") => {
                next.nudges_per_hour = set.per_hour.expect("checked");
                next.nudges_per_day = set.per_day.expect("checked");
            }
            ("clear", "nudge_budget") => {
                next.nudges_per_hour = NUDGES_PER_HOUR;
                next.nudges_per_day = NUDGES_PER_DAY;
            }
            _ => return Err(Invalid("an op is set or clear, of a known kind".into())),
        }
        next.set_by = set.by.clone();
        next.set_at_unix_ms = unix_ms;
        next.check()?;
        Ok(next)
    }
}

/// A change to the goals asked of the policy (`goals/set`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalSet {
    /// `set` or `clear` ([`GOAL_OPS`]).
    pub op: String,
    /// `quiet_hours`, `focus` or `nudge_budget` ([`GOAL_KINDS`]).
    pub kind: String,
    /// For `quiet_hours` and `focus`: needed to set; for `focus`, clearing
    /// one window, or all without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<GoalWindow>,
    /// For `nudge_budget`: needed to set, both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_hour: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_day: Option<u8>,
    /// Who asks: `person` (said to the lamp), `app`, or `agent`.
    pub by: String,
}

impl GoalSet {
    pub const TYPE: &str = "lamp_msgs/GoalSet";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "goals/set";

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if !GOAL_OPS.contains(&self.op.as_str()) {
            return Err(Invalid("an op is set or clear".into()));
        }
        if !GOAL_KINDS.contains(&self.kind.as_str()) {
            return Err(Invalid(
                "a goal is quiet_hours, focus or nudge_budget".into(),
            ));
        }
        if !["person", "app", "agent"].contains(&self.by.as_str()) {
            return Err(Invalid("who asks is person, app or agent".into()));
        }
        if let Some(window) = &self.window {
            window.check()?;
        }
        match (self.op.as_str(), self.kind.as_str()) {
            ("set", "quiet_hours" | "focus") if self.window.is_none() => {
                Err(Invalid("setting a window needs one".into()))
            }
            ("set", "nudge_budget") => match (self.per_hour, self.per_day) {
                (Some(hour), Some(day)) if hour <= day => Ok(()),
                (Some(_), Some(_)) => Err(Invalid("a day's nudges are at least an hour's".into())),
                _ => Err(Invalid("a budget needs per_hour and per_day".into())),
            },
            _ => Ok(()),
        }
    }
}

/// The goals' topics, apart from the first topics.
pub fn goals_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (Goals::TOPIC, Goals::declaration()),
        (GoalSet::TOPIC, GoalSet::declaration()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus(from_min: u16, to_min: u16) -> GoalSet {
        GoalSet {
            op: "set".into(),
            kind: "focus".into(),
            window: Some(GoalWindow { from_min, to_min }),
            per_hour: None,
            per_day: None,
            by: "person".into(),
        }
    }

    #[test]
    fn the_defaults_are_one_nudge_an_hour_and_six_a_day_and_nothing_quiet() {
        let goals = Goals::default();
        assert_eq!(goals.check(), Ok(()));
        assert_eq!((goals.nudges_per_hour, goals.nudges_per_day), (1, 6));
        assert!((0..DAY_MINUTES).all(|minute| !goals.quiet_at(minute)));
        assert_eq!(
            serde_json::to_string(&goals).unwrap(),
            r#"{"nudges_per_hour":1,"nudges_per_day":6,"set_by":"default","set_at_unix_ms":0}"#
        );
    }

    #[test]
    fn a_window_past_midnight_holds_both_sides_of_it() {
        let night = GoalWindow {
            from_min: 22 * 60,
            to_min: 7 * 60,
        };
        assert!(night.holds(23 * 60));
        assert!(night.holds(0));
        assert!(night.holds(6 * 60 + 59));
        assert!(!night.holds(7 * 60));
        assert!(!night.holds(12 * 60));
        let morning = GoalWindow {
            from_min: 9 * 60,
            to_min: 12 * 60,
        };
        assert!(morning.holds(9 * 60));
        assert!(!morning.holds(12 * 60));
        assert!(!morning.holds(8 * 60 + 59));
    }

    #[test]
    fn sets_and_clears_change_the_goals_and_say_who() {
        let goals = Goals::default();
        let focused = goals.applied(&focus(540, 720), 1_000).unwrap();
        assert!(focused.quiet_at(600));
        assert_eq!(
            (focused.set_by.as_str(), focused.set_at_unix_ms),
            ("person", 1_000)
        );
        // The same window twice is kept once.
        let again = focused.applied(&focus(540, 720), 2_000).unwrap();
        assert_eq!(again.focus.len(), 1);
        let budget = GoalSet {
            op: "set".into(),
            kind: "nudge_budget".into(),
            window: None,
            per_hour: Some(0),
            per_day: Some(2),
            by: "app".into(),
        };
        let fewer = again.applied(&budget, 3_000).unwrap();
        assert_eq!((fewer.nudges_per_hour, fewer.nudges_per_day), (0, 2));
        let cleared = fewer
            .applied(
                &GoalSet {
                    op: "clear".into(),
                    kind: "focus".into(),
                    window: None,
                    per_hour: None,
                    per_day: None,
                    by: "agent".into(),
                },
                4_000,
            )
            .unwrap();
        assert!(cleared.focus.is_empty());
        assert!(!cleared.quiet_at(600));
    }

    #[test]
    fn a_wrong_set_is_refused_and_the_goals_stay() {
        let goals = Goals::default();
        for wrong in [
            GoalSet {
                window: None,
                ..focus(540, 720)
            },
            GoalSet {
                window: Some(GoalWindow {
                    from_min: 600,
                    to_min: 600,
                }),
                ..focus(540, 720)
            },
            GoalSet {
                window: Some(GoalWindow {
                    from_min: 1_440,
                    to_min: 10,
                }),
                ..focus(540, 720)
            },
            GoalSet {
                by: "stranger".into(),
                ..focus(540, 720)
            },
            GoalSet {
                kind: "mood".into(),
                ..focus(540, 720)
            },
            GoalSet {
                op: "set".into(),
                kind: "nudge_budget".into(),
                window: None,
                per_hour: Some(3),
                per_day: Some(2),
                by: "app".into(),
            },
        ] {
            assert!(goals.applied(&wrong, 1).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_goals_lines_hold_times_and_counts_only() {
        let goals = Goals::default().applied(&focus(540, 720), 7).unwrap();
        let line = serde_json::to_string(&goals).unwrap();
        assert_eq!(
            line,
            r#"{"focus":[{"from_min":540,"to_min":720}],"nudges_per_hour":1,"nudges_per_day":6,"set_by":"person","set_at_unix_ms":7}"#
        );
    }

    /// Reviewer-four on #9160: who set the goals is a category, never free
    /// text, so a saved file cannot put words on `goals/state`.
    #[test]
    fn who_set_the_goals_is_a_category_never_free_text() {
        for by in GOAL_SETTERS {
            let goals = Goals {
                set_by: by.into(),
                ..Goals::default()
            };
            assert_eq!(goals.check(), Ok(()), "{by}");
        }
        for wrong in ["", "stranger", "remind me at nine", "app "] {
            let goals = Goals {
                set_by: wrong.into(),
                ..Goals::default()
            };
            assert!(goals.check().is_err(), "{wrong:?}");
        }
    }
}
