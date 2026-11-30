//! `LAMP_REMINDER_WAITS_FOR_POLICY` (the first builder, 1 Dec 2026): a due
//! reminder whose skill the Policy holds waits for the Policy's say, not for
//! the voice's own [`crate::say::SKILL_WAITS_US`].
//!
//! On lamp-dbda's A/B that night (build 17042, `lamp-policy --gate
//! --gate-by-rule`, `LAMP_SKILLS_ASK=policy`), a timer came due during room
//! talk:
//! 1. The reminders skill asked the Policy, and the Policy answered `wait`:
//!    someone was talking.
//! 2. lamp-skills dropped the run, so nothing asked the voice for the
//!    reminder.
//! 3. After 10 s the voice said it itself, over the talk. It was cut, and
//!    said again later: 12.8 s from due to spoken, against 2.7 s without
//!    the gate.
//!
//! With the switch:
//! - lamp-skills asks the Policy again about a reminder it holds.
//! - The Policy holds a reminder only while a line was heard in the last 3 s
//!   or the lamp speaks (`lamp_policy::moment::REMINDER_QUIET`).
//! - The voice reads the reminder skill's asks (`skills/ask`, `act`
//!   `reminder`) and the Policy's answers to them (`policy/decisions`).
//!   While the Policy's last answer to one is `wait`, and fresh
//!   ([`HOLD_LIVES_US`]), a due reminder waits for its skill's say, at most
//!   [`POLICY_WAITS_AT_MOST_US`] from when it was first held. Past that, the
//!   voice says it at the next quiet second, as it always did after its
//!   10 s.
//!
//! With no live Policy (nothing asked, nothing answered, or no `wait` for
//! [`HOLD_LIVES_US`]), the 10 s stand: a reminder never waits on a part being
//! up, and a person's reminder is never dropped.
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{Decision, SkillAsk};
use std::collections::VecDeque;
use std::time::Duration;

/// Where the coordinator reads the switch: `on` exactly, off unless set.
pub const ENVIRONMENT: &str = "LAMP_REMINDER_WAITS_FOR_POLICY";

/// Whether [`ENVIRONMENT`] is on in this process.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// The longest a due reminder waits on the Policy's hold, from when it was
/// first held for its skill. After that the voice says it at the next quiet
/// second, as after its own 10 s: a person's reminder is never dropped
/// (the first builder, 1 Dec 2026).
pub const POLICY_WAITS_AT_MOST_US: u64 = 120_000_000;

/// How long the Policy's `wait` holds a reminder after it was given.
/// lamp-skills asks again every 2 s while the Policy holds it
/// (`lamp-skills`' `ASK_AGAIN`), so a hold not renewed in this long means
/// the Policy or the skill is gone. Then the voice's own 10 s stand.
pub const HOLD_LIVES_US: u64 = 6_000_000;

/// How long after the Policy lets a held reminder go (`say_now`) the voice
/// still waits for its skill's say: the skill is told, looks at the face and
/// asks within a moment, and the reminder's first hold is long past the
/// voice's own 10 s by then (Seventh on #9186). Without it the voice said
/// such a reminder itself, and the skill's ask was left waiting.
pub const GRANT_GRACE_US: u64 = 5_000_000;

/// The reminder asks remembered, newest last.
const ASKS_KEPT: usize = 16;

/// A skill's ask to say a reminder the person set (`lamp_msgs::ACTS`).
const REMINDER: &str = "reminder";

/// The most messages read from either topic in one pass.
const READ_AT_MOST: usize = 64;

/// What is known of the Policy's answers to the reminder skill's asks.
#[derive(Debug, Default)]
pub struct Holds {
    /// The numbers of the reminder asks seen on `skills/ask`, newest last.
    asks: VecDeque<u64>,
    /// When the Policy last answered `wait` to one of them, by the voice's
    /// clock; none once it said anything else.
    held_us: Option<u64>,
    /// When the hold began: the skill's ask for this reminder comes after it.
    since_us: Option<u64>,
    /// When the Policy let a held reminder go ([`GRANT_GRACE_US`]).
    granted_us: Option<u64>,
}

impl Holds {
    /// A skill asked the Policy: `number`, to do `act`. Only reminders are
    /// kept.
    pub fn asked(&mut self, number: u64, act: &str) {
        if act != REMINDER {
            return;
        }
        if self.asks.len() == ASKS_KEPT {
            self.asks.pop_front();
        }
        self.asks.push_back(number);
    }

    /// The Policy decided `choice` on `ask` at `now_us`. Only an answer to a
    /// reminder ask counts: `wait` holds the reminder, anything else lets it
    /// go to its skill.
    pub fn decided(&mut self, ask: Option<u64>, choice: &str, now_us: u64) {
        if !ask.is_some_and(|ask| self.asks.contains(&ask)) {
            return;
        }
        if choice == "wait" {
            if !self.live(now_us) {
                self.since_us = Some(now_us);
            }
            self.held_us = Some(now_us);
            self.granted_us = None;
        } else {
            // Let go: after a hold, its skill's say is waited for a moment.
            if self.held_us.is_some() {
                self.granted_us = Some(now_us);
            }
            self.held_us = None;
        }
    }

    /// Whether the Policy holds the reminder at `now_us`, or let it go a
    /// moment ago: its last answer to a reminder ask was `wait`, within
    /// [`HOLD_LIVES_US`], or `say_now` after one, within [`GRANT_GRACE_US`].
    pub fn holds(&self, now_us: u64) -> bool {
        self.live(now_us)
    }

    /// While [`Self::holds`]: when the hold began, which the skill's ask for
    /// this reminder comes after.
    pub fn held_since(&self, now_us: u64) -> Option<u64> {
        self.since_us.filter(|_| self.live(now_us))
    }

    /// The reminder was said, with its skill's ask or by the voice: nothing
    /// is held any more.
    pub fn done(&mut self) {
        self.held_us = None;
        self.since_us = None;
        self.granted_us = None;
    }

    fn live(&self, now_us: u64) -> bool {
        self.held_us
            .is_some_and(|at| now_us.saturating_sub(at) <= HOLD_LIVES_US)
            || self
                .granted_us
                .is_some_and(|at| now_us.saturating_sub(at) <= GRANT_GRACE_US)
    }
}

/// [`Holds`] read from the bus.
pub struct Watch {
    asks: Subscriber,
    decisions: Subscriber,
    holds: Holds,
}

impl Watch {
    /// Subscribed to `skills/ask` and `policy/decisions` on `bus`.
    pub fn open(bus: &Bus) -> std::io::Result<Self> {
        Ok(Self {
            asks: bus.subscribe_typed(SkillAsk::TOPIC, "voice", SkillAsk::TYPE)?,
            decisions: bus.subscribe_typed(Decision::TOPIC, "voice", Decision::TYPE)?,
            holds: Holds::default(),
        })
    }

    /// From the bus of this process's environment, or none (said once).
    pub fn from_environment() -> Option<Self> {
        match Bus::from_environment().and_then(|bus| Self::open(&bus)) {
            Ok(watch) => Some(watch),
            Err(error) => {
                eprintln!(
                    "lamp-voice: a reminder cannot wait for the Policy, so its own 10 s stand: {error} ({ENVIRONMENT})"
                );
                None
            }
        }
    }

    /// What came since the last pass, taken in at `now_us`: the asks first,
    /// so an answer that came with its ask is matched.
    pub fn read(&mut self, now_us: u64) {
        for _ in 0..READ_AT_MOST {
            let Ok(Some(message)) = self.asks.recv(Duration::ZERO) else {
                break;
            };
            if let Ok(ask) = message.parse::<SkillAsk>() {
                self.holds.asked(ask.ask, &ask.act);
            }
        }
        for _ in 0..READ_AT_MOST {
            let Ok(Some(message)) = self.decisions.recv(Duration::ZERO) else {
                break;
            };
            if let Ok(decision) = message.parse::<Decision>() {
                self.holds.decided(decision.ask, &decision.choice, now_us);
            }
        }
    }

    /// Whether the Policy holds the reminder at `now_us` ([`Holds::holds`]).
    pub fn holds(&self, now_us: u64) -> bool {
        self.holds.holds(now_us)
    }

    /// [`Holds::held_since`].
    pub fn held_since(&self, now_us: u64) -> Option<u64> {
        self.holds.held_since(now_us)
    }

    /// [`Holds::done`].
    pub fn done(&mut self) {
        self.holds.done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    /// Only an answer to a reminder ask counts. `wait` holds it, for
    /// [`HOLD_LIVES_US`] unless renewed, and anything else lets it go.
    #[test]
    fn the_policys_wait_on_a_reminder_ask_holds_it_while_fresh() {
        let mut holds = Holds::default();
        holds.asked(7, "unprompted");
        holds.decided(Some(7), "wait", S);
        assert!(!holds.holds(S), "not a reminder's ask");
        holds.asked(8, "reminder");
        holds.decided(Some(9), "wait", S);
        assert!(!holds.holds(S), "not its number");
        holds.decided(Some(8), "wait", S);
        assert!(holds.holds(S));
        assert!(holds.holds(S + HOLD_LIVES_US));
        assert!(!holds.holds(S + HOLD_LIVES_US + 1), "not renewed: gone");
        holds.asked(10, "reminder");
        holds.decided(Some(10), "wait", 5 * S);
        assert!(holds.holds(5 * S + HOLD_LIVES_US), "renewed");
        holds.decided(Some(10), "say_now", 6 * S);
        assert!(holds.holds(6 * S), "granted: its skill's say waited for");
        assert!(holds.holds(6 * S + GRANT_GRACE_US));
        assert!(!holds.holds(6 * S + GRANT_GRACE_US + 1), "past the grace");
    }

    /// Seventh on #9186: a grant after a long hold keeps the hold's start for
    /// [`GRANT_GRACE_US`], so the skill's ask, sent after it, is taken; once
    /// the reminder is said nothing is held. A `say_now` with no hold before
    /// it gives no grace: the voice's own 10 s cover its skill.
    #[test]
    fn a_grant_after_a_hold_keeps_its_start_for_a_moment() {
        let mut holds = Holds::default();
        holds.asked(1, "reminder");
        holds.decided(Some(1), "say_now", S);
        assert_eq!(holds.held_since(S), None, "no hold before it");
        holds.asked(2, "reminder");
        holds.decided(Some(2), "wait", 2 * S);
        for (number, at) in [(3, 4 * S), (4, 6 * S)] {
            holds.asked(number, "reminder");
            holds.decided(Some(number), "wait", at);
        }
        assert_eq!(holds.held_since(6 * S), Some(2 * S), "from its first wait");
        holds.asked(5, "reminder");
        holds.decided(Some(5), "say_now", 61 * S);
        assert_eq!(
            holds.held_since(61 * S),
            Some(2 * S),
            "granted, in the grace"
        );
        assert_eq!(holds.held_since(61 * S + GRANT_GRACE_US + 1), None);
        holds.done();
        assert_eq!(holds.held_since(61 * S), None, "said: nothing held");
        // A new hold long after one lapsed starts afresh.
        holds.asked(6, "reminder");
        holds.decided(Some(6), "wait", 100 * S);
        assert_eq!(holds.held_since(100 * S), Some(100 * S));
    }

    /// The asks kept are bounded: an old number's answer no longer counts.
    #[test]
    fn the_reminder_asks_kept_are_bounded() {
        let mut holds = Holds::default();
        for number in 0..=ASKS_KEPT as u64 {
            holds.asked(number, "reminder");
        }
        holds.decided(Some(0), "wait", S);
        assert!(!holds.holds(S));
        holds.decided(Some(ASKS_KEPT as u64), "wait", S);
        assert!(holds.holds(S));
    }
}
