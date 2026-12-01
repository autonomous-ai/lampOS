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
//! - The Policy holds a reminder only while the voice listens, thinks or
//!   speaks, or within 3 s after it stopped or a line was heard
//!   (`lamp_policy::moment::REMINDER_QUIET`).
//! - The voice reads the reminder skill's asks (`skills/ask`, `act`
//!   `reminder`) and the Policy's answers to them (`policy/decisions`).
//!   While the Policy's last answer to one is `wait`, and fresh (given
//!   within [`HOLD_LIVES_US`], by its own stamp, never by when the voice read
//!   it), a due reminder waits for its skill's say, at most
//!   [`POLICY_WAITS_AT_MOST_US`] from when it was first held. Past that, the
//!   voice says it at the next quiet second, as it always did after its
//!   10 s.
//!
//! With no live Policy (nothing asked, nothing answered, or no `wait` for
//! [`HOLD_LIVES_US`]), the 10 s stand: a reminder never waits on a part being
//! up, and a person's reminder is never dropped.
use lamp_bus::{Bus, Header, Now, StampClock, Subscriber};
use lamp_msgs::{Decision, SkillAsk};
use std::collections::VecDeque;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

    /// The Policy decided `choice` on `ask`, given at `at_us` by the voice's
    /// clock: when the Policy gave it, never when it was read
    /// (`given_at`). Only an answer to a reminder ask counts: `wait` holds
    /// the reminder, anything else lets it go to its skill.
    pub fn decided(&mut self, ask: Option<u64>, choice: &str, at_us: u64) {
        if !ask.is_some_and(|ask| self.asks.contains(&ask)) {
            return;
        }
        if choice == "wait" {
            if !self.live(at_us) {
                self.since_us = Some(at_us);
            }
            self.held_us = Some(at_us);
            self.granted_us = None;
        } else {
            // Let go: after a hold, its skill's say is waited for a moment.
            if self.held_us.is_some() {
                self.granted_us = Some(at_us);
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
    /// The bus's boot ([`Bus::this_boot`]), which a header's `clock` names
    /// when its `at_us` is this boot's CLOCK_MONOTONIC.
    boot: Option<String>,
}

impl Watch {
    /// Subscribed to `skills/ask` and `policy/decisions` on `bus`.
    pub fn open(bus: &Bus) -> std::io::Result<Self> {
        Ok(Self {
            asks: bus.subscribe_typed(SkillAsk::TOPIC, "voice", SkillAsk::TYPE)?,
            decisions: bus.subscribe_typed(Decision::TOPIC, "voice", Decision::TYPE)?,
            holds: Holds::default(),
            boot: bus.this_boot().map(str::to_owned),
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

    /// What came since the last pass, taken in at `now_us` (CLOCK_MONOTONIC):
    /// the asks first, so an answer that came with its ask is matched. Each
    /// answer counts from when it was given (`given_at`): one that waited
    /// in the queue past [`HOLD_LIVES_US`] holds nothing (Reviewer-three on
    /// #9186), and one whose time cannot be told here changes nothing.
    pub fn read(&mut self, now_us: u64) {
        let now = Now {
            unix_ms: wall_ms(),
            monotonic_us: now_us,
            boot_id: self.boot.as_deref(),
        };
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
            if let Ok(decision) = message.parse::<Decision>()
                && let Some(at_us) = given_at(&message.header, &now)
            {
                self.holds.decided(decision.ask, &decision.choice, at_us);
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

/// When the message under `header` was given, by the reader's monotonic
/// clock at `now`, judged as the bus judges a stamp ([`Header::stamp_clock`]):
/// - its `at_us`, when its `clock` says that is this boot's CLOCK_MONOTONIC;
/// - else by its wall clock's age (`at_unix_ms`), which the parts share. The
///   Policy's `at_us` is its time since it started, and lamp-skills' is 1,
///   so neither is read as this clock.
///
/// Never later than `now`; `None` for another boot's stamp, or one older than
/// the reader's clock reaches (a wall clock set forward since).
fn given_at(header: &Header, now: &Now<'_>) -> Option<u64> {
    match header.stamp_clock(now) {
        StampClock::Monotonic => Some(header.at_us.min(now.monotonic_us)),
        StampClock::OtherBoot => None,
        StampClock::Wall => now.monotonic_us.checked_sub(
            now.unix_ms
                .saturating_sub(header.at_unix_ms)
                .saturating_mul(1_000),
        ),
    }
}

/// The wall clock, in milliseconds since 1970.
fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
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

    /// A reminder ask and the Policy's `wait` on it, published on a bus at
    /// `root` whose wall clock is `late_ms` behind, the wait stamped
    /// `at_us` and, with `boot`, as that boot's CLOCK_MONOTONIC.
    fn ask_and_wait(root: &std::path::Path, late_ms: u64, at_us: u64, boot: Option<&str>) {
        let past = Bus::new(root)
            .unwrap()
            .rescan_every(Duration::ZERO)
            .boot_id(boot)
            .clocks(
                move || wall_ms().saturating_sub(late_ms),
                lamp_bus::monotonic_us,
            );
        let mut asks = past
            .publisher_declared(SkillAsk::TOPIC, &SkillAsk::declaration(), "skills")
            .unwrap();
        let mut decisions = past
            .publisher_declared(Decision::TOPIC, &Decision::declaration(), "policy")
            .unwrap();
        assert_eq!(decisions.stamp_monotonic_clock(), boot.is_some());
        let ask = SkillAsk {
            ask: 7,
            skill: "reminders".into(),
            act: REMINDER.into(),
            person: None,
            away_min: None,
            there_s: None,
        };
        // lamp-skills stamps 1, as it does on the lamp.
        asks.publish_json(1, &ask).unwrap();
        let wait = Decision {
            about: "moment".into(),
            choice: "wait".into(),
            probability: 0.1,
            answers: Default::default(),
            by: "rule".into(),
            took_ms: 0,
            shadow: false,
            request: None,
            task: None,
            arrival: None,
            ask: Some(ask.ask),
            proposal: None,
        };
        decisions.publish_json(at_us, &wait).unwrap();
    }

    /// Reviewer-three on #9186: a reminder ask and the Policy's `wait` left
    /// in the queue 6.1 s used to be read as a fresh hold. An answer counts
    /// from when it was given: by its wall clock, or by its CLOCK_MONOTONIC
    /// stamp of this boot though its wall clock says now. One given now still
    /// holds.
    #[test]
    fn a_wait_left_in_the_queue_counts_from_when_it_was_given() {
        let late_ms = HOLD_LIVES_US / 1_000 + 100;
        let late_us = late_ms * 1_000;
        let boot = "reminder-waits-test";
        for (case, late_ms, back_us, boot, holds) in [
            ("6.1 s by the wall clock", late_ms, 0, None, false),
            ("6.1 s by this boot's clock", 0, late_us, Some(boot), false),
            ("given now", 0, 0, None, true),
        ] {
            // Short: a socket's whole path has to fit in 103 bytes.
            let root = std::path::PathBuf::from(format!(
                "/tmp/lvrw-{}-{}",
                std::process::id(),
                usize::from(back_us > 0) + 2 * usize::from(holds)
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let bus = Bus::new(&root)
                .unwrap()
                .rescan_every(Duration::ZERO)
                .boot_id(boot);
            let mut watch = Watch::open(&bus).unwrap();
            let at_us = lamp_bus::monotonic_us() - back_us;
            ask_and_wait(&root, late_ms, at_us, boot);
            let now = lamp_bus::monotonic_us();
            watch.read(now);
            assert_eq!(watch.holds(now), holds, "{case}");
            drop((watch, bus));
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// When an answer was given: never later than now, and none for another
    /// boot's stamp or one older than the reader's clock reaches.
    #[test]
    fn an_answer_is_dated_by_its_own_stamp() {
        let header = |at_us: u64, at_unix_ms: u64, clock: Option<&str>| Header {
            topic: Decision::TOPIC.into(),
            kind: lamp_bus::Kind::Event,
            enc: lamp_bus::JSON.into(),
            type_name: None,
            source: "policy".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us,
            at_unix_ms,
            expires_ms: None,
            clock: clock.map(str::to_owned),
        };
        let now = Now {
            unix_ms: 1_800_000_000_000,
            monotonic_us: 100 * S,
            boot_id: Some("this"),
        };
        // The wall clock: 6.1 s before now; the Policy's own `at_us` unread.
        let wall = header(3, now.unix_ms - 6_100, None);
        assert_eq!(given_at(&wall, &now), Some(100 * S - 6_100_000));
        // This boot's CLOCK_MONOTONIC wins over a wall clock that says now.
        let this_boot = header(90 * S, now.unix_ms, Some("this"));
        assert_eq!(given_at(&this_boot, &now), Some(90 * S));
        // Never later than now.
        assert_eq!(
            given_at(&header(101 * S, now.unix_ms, Some("this")), &now),
            Some(100 * S)
        );
        assert_eq!(
            given_at(&header(1, now.unix_ms + 2_000, None), &now),
            Some(100 * S)
        );
        // Another boot's stamp, or one older than this clock reaches.
        assert_eq!(
            given_at(&header(90 * S, now.unix_ms, Some("other")), &now),
            None
        );
        assert_eq!(
            given_at(&header(1, now.unix_ms - 101_000, None), &now),
            None
        );
    }
}
