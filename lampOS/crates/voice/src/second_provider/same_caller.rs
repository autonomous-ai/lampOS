//! The same caller (#9697 goal 2; the PM, 11 Dec 06:46 and 07:51, with
//! Quiet; on with no switch under the owner's word of 11 Dec 07:37): with
//! the one simple rule (`LAMP_SIMPLE_CALL`), a line it lets out only as
//! begun within 20 s of the lamp's last words (`worker::SIMPLE_GOING_ON`)
//! is held, [`HELD`], when its voice is plainly another than the caller's:
//! the cosine of its CAM++ print against the print of the line that began
//! the conversation (`same_voice::Voices::like_asker`) under [`BAR`]. Never
//! against the conversation's voice, which takes in every line answered in
//! it, so that after one line of a television or a video was answered the
//! set would be its voice. On lamp-dbda on 10–11 Dec a clip with speech,
//! looping near the lamp, kept the going-on window open, and a television
//! or a video in a home will do the same: on that night's mic2 it holds 48
//! of the 256 chain heads, every printed loop line after a played call, and
//! none of the follow-up goal's 72 pairs (lowest 0.42; #9697 c7605444103).
//!
//! The prints are the product's own (`LAMP_SAME_VOICE_MODEL`, read through
//! `worker::Heeding::kept_voices`, the services' or the join's): no other
//! rule's reading of them changes. A line with no cosine stands: none of its
//! own (under 1.5 s, begun over the lamp's voice, not come yet) or no
//! caller's print. Calls, lines after a call and heard calls keep their
//! paths. A chain begun by a call from the television itself has it for its
//! caller, and this lets it through.
//!
//! Each going-on line gets one counts line in the journal, never a word: its
//! cosine to the caller or why there is none, the face turned, its length,
//! its speech (`ProviderInput::Voiced`), the speech to text's confidence,
//! the lamp's own words, motion and sound in the 15 s before it, and whether
//! it was held.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime};

#[cfg(test)]
use crate::scenario_clock::monotonic_us;
#[cfg(not(test))]
use lamp_ipc::monotonic_us;

/// A going-on line whose cosine to the caller is under this is another
/// voice's: the one bar of every rule that reads a voice.
pub const BAR: f32 = crate::same_voice::DIFFERENT_BELOW;
/// Why a going-on line is held.
pub const HELD: &str = "another voice than the caller's in a line let out only as begun within 20 s of the lamp's words";
/// Why a going-on line too short to print is held: the gate held another
/// voice since the lamp's last answer (#9697, Quiet's rule).
pub const HELD_UNPRINTED: &str = "a line too short to print, after another voice than the caller's was held since the lamp's last answer";

/// Quiet's registered length bar from 10–11 Dec's w and w2 (#9697): a line
/// under 0.6 s, which cut 30 of the 256 chain heads at none of the 124 call
/// first lines, the nearest of them 0.73 s. Thin, so it is only shown
/// beside each going-on line in the counts line and never acts.
pub const LENGTH_SHADOW_MS: u64 = 600;

/// How far back the lamp's own motion and sound are kept for each line.
pub const BEFORE: Duration = Duration::from_secs(15);
/// How often the lamp's own motion and sound are read.
const EVERY: Duration = Duration::from_millis(100);
/// A joint turning at least this fast, in radians a second, is moving.
const MOVING_RAD_S: f64 = 0.05;
/// A `voice/sound` interval this fresh, in milliseconds, is sounding.
const SOUND_FRESH_MS: u64 = 300;

/// A line's likeness to its caller, or why there is none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Caller {
    /// The cosine of its print against the caller's.
    Like(f32),
    /// Its print was asked for and has not come.
    Coming,
    /// No print of its own: under 1.5 s, or begun over the lamp's voice.
    NoPrint,
    /// Its print came, and the conversation has no caller's print.
    NoCaller,
    /// No prints are made on this lamp.
    NoPrints,
}

/// A line's speech, as the coordinator counted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voiced {
    pub blocks: u32,
    pub span_ms: u32,
    pub median: u8,
    pub upper_tenth: u8,
}

impl Voiced {
    pub fn voiced_ms(&self) -> u32 {
        self.blocks.saturating_mul(lamp_audio::BLOCK_MS)
    }

    /// The voiced share of the line's span; a span of none is all voiced.
    pub fn share(&self) -> f32 {
        if self.span_ms == 0 {
            return 1.0;
        }
        (self.voiced_ms() as f32 / self.span_ms as f32).min(1.0)
    }
}

/// What the lamp itself did in the [`BEFORE`] before a line began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnActs {
    pub moving_ms: u64,
    pub moved_ago_ms: Option<u64>,
    pub sounding_ms: u64,
    pub sounded_ago_ms: Option<u64>,
}

/// Readings of the lamp's own motion and sound: `(at_us, moving, sounding)`.
type Readings = Arc<Mutex<VecDeque<(u64, bool, bool)>>>;

/// The gate's state in the rule.
#[derive(Default)]
pub struct Gate {
    voiced: VecDeque<(u64, Voiced)>,
    readings: Option<Readings>,
    /// The gate held a line as another voice since the lamp's last answer
    /// ([`Self::judge`]): a line too short to print is then held too.
    held_since_answer: bool,
    /// The request whose answer the lamp told last ([`Self::answered`]).
    answered: Option<u64>,
}

impl Gate {
    /// Told a line's speech ([`crate::provider_worker::ProviderInput::Voiced`]).
    pub fn voiced(&mut self, request: u64, voiced: Voiced) {
        self.voiced.retain(|(of, _)| *of != request);
        self.voiced.push_back((request, voiced));
        while self.voiced.len() > 16 {
            self.voiced.pop_front();
        }
    }

    pub fn voiced_of(&self, request: u64) -> Option<Voiced> {
        self.voiced
            .iter()
            .find(|(of, _)| *of == request)
            .map(|(_, voiced)| *voiced)
    }

    /// Whether a going-on line is held: only with a cosine to the caller
    /// under [`BAR`].
    pub fn holds(caller: Caller) -> bool {
        matches!(caller, Caller::Like(like) if like < BAR)
    }

    /// The gate's verdict on a going-on line, why it is held: [`HELD`] for a
    /// cosine under [`BAR`] ([`Self::holds`]), which the gate remembers
    /// until the lamp's next answer; then [`HELD_UNPRINTED`] for a line with
    /// no print of its own (Quiet's rule, #9697 c7649285046, #9012's design
    /// point 2: a line too short to judge counts as a follow-up only when no
    /// other voice has been heard since the lamp's answer). Every other line
    /// stands.
    pub fn judge(&mut self, caller: Caller) -> Option<&'static str> {
        if Self::holds(caller) {
            self.held_since_answer = true;
            return Some(HELD);
        }
        (caller == Caller::NoPrint && self.held_since_answer).then_some(HELD_UNPRINTED)
    }

    /// The lamp told `request`'s answer's words: another voice held before
    /// it no longer holds an unprinted line after it.
    pub fn answered(&mut self, request: u64) {
        if self.answered != Some(request) {
            self.answered = Some(request);
            self.held_since_answer = false;
        }
    }

    /// A privacy change: nothing the gate held before it counts after it.
    pub fn forget(&mut self) {
        self.held_since_answer = false;
    }

    /// Read the lamp's own motion (`body/joint_states`) and sound
    /// (`voice/sound`) from now on, on a thread of its own that ends with
    /// the gate.
    pub fn read_own_acts(&mut self, root: &Path) {
        if self.readings.is_some() {
            return;
        }
        let Ok(bus) = lamp_bus::Bus::new(root) else {
            return;
        };
        let readings: Readings = Arc::default();
        let kept: Weak<Mutex<VecDeque<(u64, bool, bool)>>> = Arc::downgrade(&readings);
        let started = std::thread::Builder::new()
            .name("second-own-acts".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(EVERY);
                    let now_us = monotonic_us();
                    let now_ms = unix_ms(SystemTime::now());
                    let moving = bus
                        .latest(lamp_msgs::JointState::TOPIC)
                        .ok()
                        .flatten()
                        .filter(|message| now_ms.saturating_sub(message.header.at_unix_ms) < 1_000)
                        .and_then(|message| message.parse::<lamp_msgs::JointState>().ok())
                        .is_some_and(|joints| {
                            joints
                                .velocity
                                .iter()
                                .any(|speed| speed.abs() >= MOVING_RAD_S)
                        });
                    let sounding = bus
                        .latest(lamp_msgs::VoiceSound::TOPIC)
                        .ok()
                        .flatten()
                        .is_some_and(|message| {
                            now_ms.saturating_sub(message.header.at_unix_ms) <= SOUND_FRESH_MS
                        });
                    let Some(readings) = kept.upgrade() else {
                        return;
                    };
                    let Ok(mut readings) = readings.lock() else {
                        return;
                    };
                    readings.push_back((now_us, moving, sounding));
                    let keep_us = 2 * BEFORE.as_micros() as u64;
                    while readings
                        .front()
                        .is_some_and(|(at, _, _)| now_us.saturating_sub(*at) > keep_us)
                    {
                        readings.pop_front();
                    }
                }
            });
        if started.is_ok() {
            self.readings = Some(readings);
        }
    }

    /// The lamp's own motion and sound in the [`BEFORE`] before `began_us`;
    /// none without the readings.
    pub fn own_acts(&self, began_us: u64) -> Option<OwnActs> {
        let readings = self.readings.as_ref()?.lock().ok()?;
        Some(own_acts_in(readings.iter().copied(), began_us))
    }
}

/// [`Gate::own_acts`] over readings `(at_us, moving, sounding)`, each worth
/// one reading's time.
pub fn own_acts_in(readings: impl Iterator<Item = (u64, bool, bool)>, began_us: u64) -> OwnActs {
    let every_ms = EVERY.as_millis() as u64;
    let from_us = began_us.saturating_sub(BEFORE.as_micros() as u64);
    let mut acts = OwnActs::default();
    for (at_us, moving, sounding) in readings {
        if at_us < from_us || at_us >= began_us {
            continue;
        }
        let ago_ms = (began_us - at_us) / 1_000;
        if moving {
            acts.moving_ms += every_ms;
            acts.moved_ago_ms = Some(acts.moved_ago_ms.map_or(ago_ms, |was| was.min(ago_ms)));
        }
        if sounding {
            acts.sounding_ms += every_ms;
            acts.sounded_ago_ms = Some(acts.sounded_ago_ms.map_or(ago_ms, |was| was.min(ago_ms)));
        }
    }
    acts
}

/// The speech to text's confidence in a line's words: the mean and least
/// of its final segments' confidences, and how many there were.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Confidence {
    pub mean: f32,
    pub least: f32,
    pub finals: u32,
}

/// The newest line's confidence and its request, set at the line's end
/// (`net::stt`), before the line is judged.
static HEARD: std::sync::Mutex<Option<(u64, Option<Confidence>)>> = std::sync::Mutex::new(None);

/// Notes `request`'s confidence (`None`: the service gave none, as on
/// Flux), only with the one simple rule.
pub fn heard_with(request: u64, confidence: Option<Confidence>) {
    if !crate::second_provider::simple_call_on() {
        return;
    }
    if let Ok(mut heard) = HEARD.lock() {
        *heard = Some((request, confidence));
    }
}

/// `request`'s confidence ([`heard_with`]), if it was noted.
pub fn confidence_of(request: u64) -> Option<Confidence> {
    HEARD
        .lock()
        .ok()
        .and_then(|heard| *heard)
        .filter(|(of, _)| *of == request)
        .and_then(|(_, confidence)| confidence)
}

/// What the counts line tells of one judged line.
#[derive(Clone, Copy)]
pub struct Judged<'a> {
    pub request: u64,
    /// The rule's path: its verdict's reason.
    pub path: &'a str,
    pub caller: Caller,
    /// A face turned to the lamp through the line, as the rule saw it.
    pub turned: Option<bool>,
    pub line_ms: u64,
    pub voiced: Option<Voiced>,
    pub confidence: Option<Confidence>,
    /// How long after the end of the lamp's last words the line began.
    pub words_ended_ago_ms: Option<u64>,
    pub acts: Option<OwnActs>,
    /// Why the gate held it ([`Gate::judge`]); none: let out.
    pub held: Option<&'static str>,
}

/// The journal's counts line for a going-on line. Never a word.
pub fn line(judged: &Judged) -> String {
    let Judged {
        request,
        path,
        caller,
        turned,
        line_ms,
        voiced,
        confidence,
        words_ended_ago_ms,
        acts,
        held,
    } = *judged;
    let speech = voiced.map_or_else(
        || "voiced unknown".to_owned(),
        |voiced| {
            format!(
                "voiced {} ms of {} ms ({:.2}), levels {}/{}",
                voiced.voiced_ms(),
                voiced.span_ms,
                voiced.share(),
                voiced.median,
                voiced.upper_tenth
            )
        },
    );
    let sure = confidence.map_or_else(
        || "confidence unknown".to_owned(),
        |sure| {
            format!(
                "confidence {:.2} mean, {:.2} least, of {} finals",
                sure.mean, sure.least, sure.finals
            )
        },
    );
    let words = words_ended_ago_ms.map_or_else(
        || "the lamp's words: none".to_owned(),
        |ago| format!("the lamp's words ended {ago} ms before it"),
    );
    let ago =
        |ago: Option<u64>| ago.map_or_else(|| "none".to_owned(), |ago| format!("{ago} ms before"));
    let own = acts.map_or_else(
        || "its own motion and sound: not read".to_owned(),
        |acts| {
            format!(
                "moving {} ms of the 15 s before it (last {}), sounding {} ms (last {})",
                acts.moving_ms,
                ago(acts.moved_ago_ms),
                acts.sounding_ms,
                ago(acts.sounded_ago_ms)
            )
        },
    );
    let voice = match caller {
        Caller::Like(like) => format!("caller cosine {like:.2} against the bar {BAR:.2}"),
        Caller::Coming => "caller: its print had not come".to_owned(),
        Caller::NoPrint => "caller: no print of its own".to_owned(),
        Caller::NoCaller => "caller: no caller's print".to_owned(),
        Caller::NoPrints => "caller: no prints on this lamp".to_owned(),
    };
    let face = match turned {
        Some(true) => "face turned",
        Some(false) => "face not turned",
        None => "face unknown",
    };
    let length = if line_ms < LENGTH_SHADOW_MS {
        "under"
    } else {
        "over"
    };
    let verdict = if held == Some(HELD_UNPRINTED) {
        "held: too short to print, after another voice was held"
    } else if held.is_some() {
        "held: another voice than the caller's"
    } else {
        "let out"
    };
    format!(
        "lamp-voice second: request {request}: the same caller: path {path}; {voice}; {face}; line {line_ms} ms, {length} the {LENGTH_SHADOW_MS} ms length bar (shown only); {speech}; {sure}; {words}; {own}; {verdict}"
    )
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_going_on_line_is_held_only_under_the_bar() {
        assert_eq!(BAR, 0.30);
        assert!(Gate::holds(Caller::Like(0.12)));
        assert!(!Gate::holds(Caller::Like(0.30)), "at the bar: the caller's");
        assert!(!Gate::holds(Caller::Like(0.65)));
        for none in [
            Caller::Coming,
            Caller::NoPrint,
            Caller::NoCaller,
            Caller::NoPrints,
        ] {
            assert!(!Gate::holds(none), "no cosine never holds: {none:?}");
        }
    }

    #[test]
    fn voiced_share_is_of_the_span_and_capped() {
        let voiced = |blocks, span_ms| Voiced {
            blocks,
            span_ms,
            median: 0,
            upper_tenth: 0,
        };
        assert_eq!(voiced(40, 800).voiced_ms(), 400);
        assert!((voiced(40, 800).share() - 0.5).abs() < 1e-6);
        assert_eq!(voiced(40, 0).share(), 1.0);
        assert_eq!(voiced(90, 800).share(), 1.0);
    }

    #[test]
    fn own_acts_count_only_the_15_s_before_the_line() {
        let began = 100_000_000;
        let readings = vec![
            (began - 16_000_000, true, true),  // before the 15 s: not counted
            (began - 14_000_000, true, false), // moving, 14 s before
            (began - 3_000_000, false, true),  // sounding, 3 s before
            (began - 2_000_000, true, true),   // both, 2 s before
            (began, true, true),               // at the start: not before it
        ];
        let acts = own_acts_in(readings.into_iter(), began);
        assert_eq!(
            acts,
            OwnActs {
                moving_ms: 200,
                moved_ago_ms: Some(2_000),
                sounding_ms: 200,
                sounded_ago_ms: Some(2_000),
            }
        );
    }

    #[test]
    fn the_line_is_counts_only() {
        let voiced = Voiced {
            blocks: 12,
            span_ms: 800,
            median: 40,
            upper_tenth: 60,
        };
        let text = line(&Judged {
            request: 7,
            path: "begun within 20 s of the lamp's words",
            caller: Caller::Like(0.18),
            turned: Some(false),
            line_ms: 820,
            voiced: Some(voiced),
            confidence: Some(Confidence {
                mean: 0.91,
                least: 0.84,
                finals: 2,
            }),
            words_ended_ago_ms: Some(12_400),
            acts: Some(OwnActs {
                moving_ms: 300,
                moved_ago_ms: Some(4_000),
                sounding_ms: 0,
                sounded_ago_ms: None,
            }),
            held: Some(HELD),
        });
        assert_eq!(
            text,
            "lamp-voice second: request 7: the same caller: path begun within 20 s of the lamp's words; caller cosine 0.18 against the bar 0.30; face not turned; line 820 ms, over the 600 ms length bar (shown only); voiced 120 ms of 800 ms (0.15), levels 40/60; confidence 0.91 mean, 0.84 least, of 2 finals; the lamp's words ended 12400 ms before it; moving 300 ms of the 15 s before it (last 4000 ms before), sounding 0 ms (last none); held: another voice than the caller's"
        );
    }
}
