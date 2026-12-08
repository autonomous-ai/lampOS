//! The lamp's name, heard (`name/heard`, `docs/name.md`), for a body that
//! turns to a call (`body::Limits::look_at_name`). Looked at once a step and
//! never waited for: the body's loop reads and writes the servos every
//! 20 ms and a hearing is a few bytes, a few times a minute at most.
//!
//! With `LAMP_NAME_WORDLESS_BAR=on` (#5385), only a hearing at [`WORDLESS_BAR`]
//! or more is turned to: the body cannot know whether words follow it (the
//! voice knows them about 1.7 s later), and a hearing under the bar with no
//! words is no call. A real call under the bar still has the voice's own
//! listening, which turns the lamp up from the moment the person's speech
//! began; only the glance for a call with nobody in view, and the 2 s of
//! listening a call adds when the voice is at rest, are left out.
//!
//! With `LAMP_BODY_CALL_NEEDS_LINE=on` (#9784), a hearing is held until the
//! voice says a line was opened for it (`voice/state` listening or
//! thinking) and turned to then, said in one journal line with how long it
//! was held; with no line within [`LINE_WITHIN_MS`] it is let go, said in
//! one journal line, and the lamp does not move. A wake nobody speaks after
//! (another lamp's call, the lamp's own voice, a sound the voice's floor
//! turned away) no longer turns the lamp to no one. A call whose line opens
//! at once turns as fast as before; "Lamp, ... question" turns when the
//! question begins, as a person turns to whoever goes on speaking to them
//! (rule 8), not before.

use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{NameHeard, Voice, VoiceState};
use std::{
    io,
    time::{Duration, Instant},
};

/// A hearing whose name began longer ago than this is not a call to turn
/// to now: the listener says one a tenth of a second or more after the
/// name began, so anything later is a body that was busy or a bus behind.
const FRESH_MS: u32 = 1_500;

/// The switch, in the body's environment: `on` exactly. The voice's second
/// worker reads the same one (`lamp_voice::second_provider::wordless_call`).
pub const WORDLESS_ENVIRONMENT: &str = "LAMP_NAME_WORDLESS_BAR";
/// The least a hearing scores to be turned to with the switch on.
pub const WORDLESS_BAR: f32 = 0.99;

/// The switch, in the body's environment: `on` exactly (#9784).
pub const LINE_ENVIRONMENT: &str = "LAMP_BODY_CALL_NEEDS_LINE";
/// With it on, how long after a hearing the voice has to say it listens
/// for the hearing to be turned to. A call said "Lamp, ... (pause) ...
/// question" opens its line only when the question begins: the voice waits
/// for it up to `NAME_CARRIES_FOR` after the name's end (2.5 s; 5 s at
/// night, `lamp_voice::second_provider`). On Finn on 8 Dec (#9784's A/B,
/// B1) three such calls, answered by the voice, were let go at the first
/// 1 s; their words were heard 3.3, 4.6 and 5.9 s after the hearing. 6.5 s
/// covers the night's 5 s carry, the name itself and the bus.
pub const LINE_WITHIN_MS: u64 = 6_500;

/// Whether a hearing waits for the voice's line, from the switch's value:
/// only when it is `on` exactly.
pub fn needs_line_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The journal's line for a hearing taken as a call once its line opened,
/// `waited_ms` after it was heard (the perk-up's delay, #9784).
pub fn line_said(waited_ms: u128) -> String {
    format!(
        "lamp-body: a name hearing taken as a call {waited_ms} ms after it, on the voice's line ({LINE_ENVIRONMENT})"
    )
}

/// The journal's line for a hearing let go with no line.
pub fn no_line_said() -> String {
    format!(
        "lamp-body: a name hearing with no line within {LINE_WITHIN_MS} ms: not turned ({LINE_ENVIRONMENT})"
    )
}

/// The bar a hearing is turned to at, from the switch's value: none (any
/// hearing) unless it is `on` exactly.
pub fn bar_from(value: Option<&str>) -> Option<f32> {
    (value == Some("on")).then_some(WORDLESS_BAR)
}

/// The body's end of `name/heard`.
pub struct NameIn {
    heard: Subscriber,
    /// The least score turned to (`LAMP_NAME_WORDLESS_BAR`); none: any.
    bar: Option<f32>,
    /// Under `LAMP_BODY_CALL_NEEDS_LINE`: the bus `voice/state` is read
    /// on, and the hearing held for its line.
    line: Option<(Bus, LineWait)>,
}

impl NameIn {
    /// `bar`: the least score turned to, from [`bar_from`]; none, any
    /// fresh hearing, as before. `needs_line`: from [`needs_line_from`].
    pub fn on(bus: &Bus, bar: Option<f32>, needs_line: bool) -> io::Result<Self> {
        Ok(Self {
            bar,
            line: needs_line.then(|| (bus.clone(), LineWait::default())),
            heard: bus.subscribe_typed(
                NameHeard::TOPIC,
                crate::bus_out::SOURCE,
                NameHeard::TYPE,
            )?,
        })
    }

    /// Whether a fresh hearing came since the last look. Never waits.
    pub fn called(&mut self) -> bool {
        let mut called = false;
        for _ in 0..8 {
            let Ok(Some(message)) = self.heard.recv(Duration::ZERO) else {
                break;
            };
            called |= message
                .parse::<NameHeard>()
                .is_ok_and(|heard| taken(&heard, self.bar));
        }
        let wait = self.line.as_mut().map(|(bus, wait)| {
            // `voice/state` is read only while a hearing is held.
            let voice = || {
                bus.latest(VoiceState::TOPIC)
                    .ok()
                    .flatten()
                    .filter(|message| !message.expired)
                    .and_then(|message| message.parse::<VoiceState>().ok())
                    .map(|voice| voice.state)
            };
            (wait, voice)
        });
        match turned(wait, called, Instant::now()) {
            Held::Turn(None) => true,
            Held::Turn(Some(waited)) => {
                eprintln!("{}", line_said(waited.as_millis()));
                true
            }
            Held::Waiting => false,
            Held::LetGo => {
                eprintln!("{}", no_line_said());
                false
            }
        }
    }
}

/// What a hearing comes to this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// Turned to now; with the switch, how long it was held for its line.
    Turn(Option<Duration>),
    /// Nothing heard, or held for its line.
    Waiting,
    /// No line within [`LINE_WITHIN_MS`]: not turned to.
    LetGo,
}

/// `called`: a hearing taken this step. Without the switch (`wait` none)
/// it is turned to at once, as before; with it, as [`LineWait::step`] says.
fn turned(
    wait: Option<(&mut LineWait, impl FnOnce() -> Option<Voice>)>,
    called: bool,
    now: Instant,
) -> Held {
    match wait {
        Some((wait, voice)) => wait.step(called, now, voice),
        None if called => Held::Turn(None),
        None => Held::Waiting,
    }
}

/// Under `LAMP_BODY_CALL_NEEDS_LINE`: since when a hearing is held.
#[derive(Debug, Default)]
struct LineWait {
    since: Option<Instant>,
}

/// Whether the voice's state says a line was opened for a hearing: it
/// listens or thinks (a short call's line may be over by the time the
/// body looks). Speaking is no line: the body takes no call while the
/// voice speaks (`body.rs`, `mood != Mood::Speaking`).
fn line_open(voice: Option<Voice>) -> bool {
    matches!(voice, Some(Voice::Listening | Voice::Thinking))
}

impl LineWait {
    /// A second hearing while one is held does not lengthen the wait.
    /// `voice` (`voice/state` now) is asked only while one is held.
    fn step(&mut self, heard: bool, now: Instant, voice: impl FnOnce() -> Option<Voice>) -> Held {
        let Some(since) = self.since.or(heard.then_some(now)) else {
            return Held::Waiting;
        };
        self.since = Some(since);
        let within = now.saturating_duration_since(since) <= Duration::from_millis(LINE_WITHIN_MS);
        if within && line_open(voice()) {
            self.since = None;
            Held::Turn(Some(now.saturating_duration_since(since)))
        } else if within {
            Held::Waiting
        } else {
            self.since = None;
            Held::LetGo
        }
    }
}

fn fresh(heard: &NameHeard) -> bool {
    heard.check().is_ok() && heard.ago_ms <= FRESH_MS
}

/// A fresh hearing at `bar` or more, or at any score with none.
fn taken(heard: &NameHeard, bar: Option<f32>) -> bool {
    fresh(heard) && bar.is_none_or(|bar| heard.score >= bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sound_and_recent_hearing_is_a_call() {
        let heard = |score, ago_ms| NameHeard { score, ago_ms };
        assert!(fresh(&heard(0.8, 300)));
        assert!(fresh(&heard(0.8, FRESH_MS)));
        assert!(!fresh(&heard(0.8, FRESH_MS + 1)));
        assert!(!fresh(&heard(1.5, 300)));
    }

    #[test]
    fn only_on_exactly_sets_the_wordless_bar() {
        assert_eq!(bar_from(Some("on")), Some(0.99));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("0.99")] {
            assert_eq!(bar_from(value), None, "{value:?}");
        }
    }

    /// #5385: with the switch on, a hearing under 0.99 (lamp-75c9's 0.941
    /// in its own move's sound) is not turned to; at 0.99 or more it is.
    /// Off, any fresh hearing is, as before.
    #[test]
    fn with_the_wordless_bar_only_a_sure_hearing_is_a_call() {
        let heard = |score, ago_ms| NameHeard { score, ago_ms };
        let on = bar_from(Some("on"));
        assert!(!taken(&heard(0.941, 75), on));
        assert!(!taken(&heard(0.989, 75), on));
        assert!(taken(&heard(0.99, 75), on));
        assert!(taken(&heard(1.0, 75), on));
        assert!(!taken(&heard(1.0, FRESH_MS + 1), on));
        for score in [0.8, 0.941, 0.989, 0.99, 1.0] {
            assert_eq!(taken(&heard(score, 75), None), fresh(&heard(score, 75)));
            assert!(taken(&heard(score, 75), None), "{score}");
        }
    }

    #[test]
    fn only_on_exactly_needs_a_line() {
        assert!(needs_line_from(Some("on")));
        for value in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!needs_line_from(value), "{value:?}");
        }
    }

    /// #9784: with the switch on, a hearing is turned to on the step the
    /// voice says it listens, within a second of it.
    #[test]
    fn a_hearing_with_a_line_opened_is_turned_to() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = LineWait::default();
        assert_eq!(wait.step(true, at(0), || None), Held::Waiting);
        assert_eq!(wait.step(false, at(400), || None), Held::Waiting);
        assert_eq!(
            wait.step(false, at(420), || Some(Voice::Listening)),
            Held::Turn(Some(Duration::from_millis(420)))
        );
        // Let go once turned: the line going on is no second call.
        assert_eq!(
            wait.step(false, at(440), || Some(Voice::Listening)),
            Held::Waiting
        );
        // A line already open as the hearing comes turns at once.
        assert_eq!(
            wait.step(true, at(5_000), || Some(Voice::Listening)),
            Held::Turn(Some(Duration::ZERO))
        );
        assert_eq!(
            LineWait::default().step(true, at(0), || Some(Voice::Listening)),
            Held::Turn(Some(Duration::ZERO))
        );
        assert_eq!(
            line_said(420),
            "lamp-body: a name hearing taken as a call 420 ms after it, on the voice's line (LAMP_BODY_CALL_NEEDS_LINE)"
        );
    }

    /// #9784: no line within the second: not turned, said once, and a line
    /// opening later does not turn it either.
    #[test]
    fn a_hearing_with_no_line_in_time_is_not_turned_to() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = LineWait::default();
        assert_eq!(wait.step(true, at(0), || None), Held::Waiting);
        // A second hearing while held does not lengthen the wait.
        assert_eq!(wait.step(true, at(600), || None), Held::Waiting);
        assert_eq!(wait.step(false, at(LINE_WITHIN_MS), || None), Held::Waiting);
        assert_eq!(
            wait.step(false, at(LINE_WITHIN_MS + 20), || None),
            Held::LetGo
        );
        // Late: the line opens after the second.
        assert_eq!(
            wait.step(false, at(LINE_WITHIN_MS + 40), || Some(Voice::Listening)),
            Held::Waiting
        );
        // Late on the first step it is looked at, too.
        let mut late = LineWait::default();
        assert_eq!(late.step(true, at(0), || None), Held::Waiting);
        assert_eq!(
            late.step(false, at(LINE_WITHIN_MS + 1), || Some(Voice::Listening)),
            Held::LetGo
        );
        assert_eq!(
            no_line_said(),
            "lamp-body: a name hearing with no line within 6500 ms: not turned (LAMP_BODY_CALL_NEEDS_LINE)"
        );
    }

    /// A short call's line may already be over: a hearing whose voice
    /// thinks turns; a voice speaking (already or next) does not, as the
    /// body takes no call while it speaks.
    #[test]
    fn a_line_already_thinking_turns_and_speaking_does_not() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = LineWait::default();
        assert_eq!(
            wait.step(true, at(0), || Some(Voice::Thinking)),
            Held::Turn(Some(Duration::ZERO))
        );
        let mut wait = LineWait::default();
        assert_eq!(
            wait.step(true, at(0), || Some(Voice::Resting)),
            Held::Waiting
        );
        assert_eq!(
            wait.step(false, at(300), || Some(Voice::Speaking)),
            Held::Waiting
        );
        let mut own = LineWait::default();
        assert_eq!(
            own.step(true, at(0), || Some(Voice::Speaking)),
            Held::Waiting
        );
        assert_eq!(
            own.step(false, at(500), || Some(Voice::Speaking)),
            Held::Waiting
        );
        assert_eq!(
            own.step(false, at(LINE_WITHIN_MS + 1), || Some(Voice::Speaking)),
            Held::LetGo
        );
    }

    /// #9784, Finn B1 (8 Dec): three "name, pause, question" calls the
    /// voice answered were let go at 1 s. Replayed with the voice resting
    /// until it listens no earlier than the words' end (3.31, 4.56, 5.88 s
    /// after the hearing, the latest their line can have opened): each is
    /// turned to then, with the true time held. A wake with no words after
    /// it is still let go, once, at the bound.
    #[test]
    fn a_call_with_a_pause_before_its_question_is_turned_to() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for heard_ms in [3_310, 4_560, 5_880] {
            let mut wait = LineWait::default();
            assert_eq!(
                wait.step(true, at(0), || Some(Voice::Resting)),
                Held::Waiting
            );
            for ms in (20..heard_ms).step_by(20) {
                assert_eq!(
                    wait.step(false, at(ms), || Some(Voice::Resting)),
                    Held::Waiting,
                    "{heard_ms} at {ms}"
                );
            }
            assert_eq!(
                wait.step(false, at(heard_ms), || Some(Voice::Listening)),
                Held::Turn(Some(Duration::from_millis(heard_ms))),
                "{heard_ms}"
            );
        }
        let mut no_words = LineWait::default();
        assert_eq!(
            no_words.step(true, at(0), || Some(Voice::Resting)),
            Held::Waiting
        );
        let mut let_go = 0;
        for ms in (20..=LINE_WITHIN_MS + 100).step_by(20) {
            if no_words.step(false, at(ms), || Some(Voice::Resting)) == Held::LetGo {
                let_go += 1;
                assert!(ms > LINE_WITHIN_MS, "let go at {ms}");
            }
        }
        assert_eq!(let_go, 1);
    }

    /// Nothing held and nothing heard: `voice/state` is not read.
    #[test]
    fn nothing_held_reads_no_voice_state() {
        let mut wait = LineWait::default();
        assert_eq!(
            turned(Some((&mut wait, || panic!("read"))), false, Instant::now()),
            Held::Waiting
        );
    }

    /// Off: a hearing is turned to at once, with no wait and no read of
    /// `voice/state`, as before.
    #[test]
    fn without_the_switch_a_hearing_turns_at_once() {
        let off = None::<(&mut LineWait, fn() -> Option<Voice>)>;
        assert_eq!(turned(off, true, Instant::now()), Held::Turn(None));
        let off = None::<(&mut LineWait, fn() -> Option<Voice>)>;
        assert_eq!(turned(off, false, Instant::now()), Held::Waiting);
    }
}
