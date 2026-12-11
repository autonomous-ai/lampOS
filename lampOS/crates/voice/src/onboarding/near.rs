//! "How you sound" (#1803): the lamp learns how loud its person is when they
//! call it by name from their usual seat, for the busy-near rule
//! (`lamp_near_call`, Fourth's #753).
//!
//! Each prompt is one exact invitation token, as the privacy step's: the core
//! onboarding skill asks the say service for it, and only the whole prompt's
//! playback opens a try. The try's window is measured in Unix milliseconds, as
//! the bus's headers are: the prompt's end is read from the Unix clock at the
//! moment its playback is known to be whole, never derived from the
//! coordinator's monotonic clock. A hearing's start is its header's time less
//! its `ago_ms`.
//!
//! Evidence is only numbers already on the bus: `name/heard` (score),
//! `ears/level` (mic1's level over the room's quiet) and `voice/state` (when
//! the lamp spoke). Nothing of the sound is kept; no voice identity and no
//! mic2 ratio is used. The measurement itself is `lamp_near_call::near_try`.
//!
//! The detector misses some voices on some lamps (#3923, lamp-29e7: three
//! bare "Lamp"s of four unheard). A line begun while the step waits for a
//! call whose words speech to text heard as the name alone is a call too
//! ([`Onboarding::near_text_call`]): its start, as the coordinator heard
//! the line's speech begin, joins the evidence, and its rise is read from
//! mic1 as a hearing's is (`lamp_near_call::near_try_with_said`). Only its
//! start is kept, never its words.
//!
//! The name part ends when three accepted tries make a bar and the bar's
//! file is written, or, with any old bar removed, when five prompts cannot
//! reach three or the tries spread too far. Then the sentence part (the
//! first builder's ruling (a), 20 October): the person says a sentence from
//! where they sit, in their own words. It is done only on the voice's own
//! evidence: a line ended in the window ([`SENTENCE_WINDOW_US`]) with words
//! come back for it, said close (the room microphone rose over its quiet
//! during the line as far as this person's own calls from the seat did, less
//! 3 dB, or 6 dB with no call accepted, never over the near rule's bar nor
//! under 3 dB: `sentence_bar`), and
//! its words covering it (at
//! least one for each second of the line's speech, [`MS_A_WORD`]). Short of
//! that it is coached once, "a little louder" for the level, "a little
//! closer" for the words, then done or failed. Only counts are kept. The
//! step's outcome is the sentence part's; the name part's is its bar file.
//! The model may only skip it. Every file operation runs on the onboarding
//! storage worker; the interaction loop only buffers bounded evidence and
//! submits.
//!
//! V2 teaches one strict product "Hey Lamp" call in at most three persisted
//! invitation attempts. It does not calibrate loudness, collect a sentence, or
//! touch an existing near-call file. A whole prompt and the current coordinator
//! request's speech interval authorize the call; detector hits and room levels
//! do not. The first accepted call is persisted immediately, and only its
//! committed progress may finish the step. Cut/gapped/unheard prompts return
//! their reservation and retry, bounded by a persisted three-minute opportunity.
//! A timeout ends later, never unavailable or a fabricated accepted call.
#[cfg(test)]
pub use super::legacy_words::{
    NEAR_DONE, NEAR_FAILED, SENTENCE_AGAIN, SENTENCE_CLOSER, SENTENCE_DONE, SENTENCE_FAILED,
    SENTENCE_FIRST, SENTENCE_LOUDER,
};

use super::{
    Delivery, FRESH_MS, GONE_US, MOST_UNSAID, NOT_SAID, Onboarding, Outcome, START_QUIET_US,
    STEP_GIVE_UP_US, Step, TIMED_OUT_QUIET_US, fresh_token, storage,
};
use lamp_near_call::{
    Calibrated, Hearing, Level, MOST_PROMPTS, RISE_MS, Rejected, SCORE, Said, Spoke, Try,
    WINDOW_MS, asks_again, near_try_with_said,
};
use lamp_turn_owner::BootId;
use serde_json::json;
use std::time::Duration;

/// A hearing of the name this sure or more is the step's call in walk v1,
/// though under the busy-near rule's bar (`lamp_near_call::SCORE`): the
/// detector heard "Hey Lamp", and the step only needs that it was called.
pub(crate) const STEP_CALL_SCORE: f32 = 0.8;
/// How much longer a try with no hearing yet waits for the detector's word,
/// which may reach the bus after the person's line.
pub(crate) const HIT_LATE_MS: u64 = 2_000;

/// Evidence is gathered to the end of the rise window of a hearing that
/// began at the window's very end.
const COLLECT_MS: u64 = WINDOW_MS + RISE_MS;
/// The last level and a final `name/heard` are published a moment after the
/// span they describe; the try is judged this long after it.
const DELIVERY_GRACE_US: u64 = 300_000;
/// The answer to a call try just judged (its next prompt, "Got it. Once
/// more." or "I didn't catch that.") waits only this much quiet, not the
/// walk's 3 s (`START_QUIET_US`): it follows the call as a reply would.
const ANSWER_QUIET_US: u64 = 500_000;
/// The Unix clock may drift from the monotonic one by this much over a try;
/// more is a jump, and the try's window can't be trusted.
pub(super) const CLOCK_SLACK_MS: u64 = 1_000;
/// Speaking history kept from before the prompt's end: at least the
/// echo guard (`ECHO_BEFORE_MS`, 500 ms) before any hearing in the window.
const HISTORY_MS: u64 = 1_500;
/// A hearing said to have begun longer ago than this is not believed.
const MOST_AGO_MS: u64 = 10_000;
/// Evidence held at most: 8.5 s of levels at ten a second is 85.
const MOST_SEEN: usize = 256;
/// The bus is read at most this often.
const LOOK_EVERY_US: u64 = 20_000;
/// A name begun this long before the prompt's end, over its last word, whose
/// final hearing came after it, is the person answering early: people start
/// answering as the lamp finishes (lamp-52e6, row 10: names begun 237 to
/// 478 ms before the end). Its reply is held as a call's, but it is not a
/// try: its sound sits under the lamp's own voice, and the ears flag
/// `own_voice` for 0.5 s past the end (`lamp-ears`, `own_tail_ms`), so its
/// rise can't be read; nor can it be told from the lamp's own last word
/// heard as the name. The prompt is offered again under [`MOST_REOFFERS`].
/// The detector's own allowance, `crate::activity::CALL_BEFORE_US`.
const OVER_PROMPT_MS: u64 = crate::activity::CALL_BEFORE_US / 1_000;
/// A name heard beginning while the lamp speaks its prompt, or this soon
/// after the prompt's end, is the lamp's own "Hey Lamp" or its echo
/// (lamp-52e6, 9 Nov: hits at 0.96 to 0.997 over and 1.1 s after the
/// lamp's own prompt): never a call, nor a gap that offers the prompt again.
/// Only a hearing begun after it is judged on its score. lamp-voice has no
/// echo tail of its own; this is lamp-body's `first_stand::ECHO_TAIL_US`.
const ECHO_TAIL_MS: u64 = 1_500;
/// A prompt cut before it played whole (someone spoke over it), or answered
/// over its last word ([`OVER_PROMPT_MS`]), is offered again with its own
/// number, this many times in a step at most.
const MOST_REOFFERS: u8 = 2;
/// A call heard surely and still refused (answered over the prompt, the
/// lamp speaking, no level) is asked for again this many times in a step at
/// most; one more ends the name part (#5563, lamp-3e83: "Hey Lamp" heard
/// and asked for again, more than five tries in all).
const MOST_HEARD_ASKS: u8 = 2;
/// Why a call try is given back when the second route said its down line
/// for a line begun in its window (#5563).
const SLOW: &str = "the provider was slow";

/// PARKED (#4080): the step teaches the call (the lead, 9 Nov): one
/// accepted call ends it, a miss gets one reminder, and no bar or sentence
/// is asked. To bring back the three-call bar and the sentence part, set
/// this to true (the flow's `three_calls` starts from it).
pub(super) const THREE_CALLS: bool = false;
/// Teaching the call: its prompts, the first and one reminder (#4080).
const TEACH_PROMPTS: u8 = 2;
/// V2 spends a persisted invitation reservation before offering each window.
/// A restart may conservatively spend a partly played reservation, but cannot
/// reset the budget. One never-heard reservation may be returned by Progress.
const V2_PROMPTS: u8 = 3;
const V2_LET_THROUGH_US: u64 = 180_000_000;
/// With the walk led from the app, how long "how you sound" stays told as
/// asked before it ends done: the app's `onboarding.step` sees `asked`,
/// then `done` (lamp-cloud reads the walk's latest state on its own beat).
const TOLD_ASKED_US: u64 = 3_000_000;

/// Why a gapped prompt with nothing said after it is given back.
const GAPPED: &str = "the prompt was played with a gap";
/// The sentence's level bar is never under this rise over the room's quiet
/// (a doubling of its power): in a loud office, where the person's own
/// calls rose only 3.9 dB (lamp-52e6, row 10), a line under it is not told
/// from the room's own swing.
const SENTENCE_LOWEST_DB: f32 = 3.0;
/// The sentence's level bar when no call from the seat was accepted, in place
/// of the near rule's 18 dB, which is a call's bar: a sentence said from the
/// seat rose 9.2 dB on lamp-52e6 (row 10, 20 October) and 10.7 to 11.0 dB on
/// lamp-c0a4 (#2844), so at 18 dB a person whose calls were all refused
/// failed the whole step on their sentence (lamp-52e6, 27 October, #3504).
/// It is 52e6's seat sentence less `UNDER_QUIETEST_DB`, as a bar is made from
/// calls; the same voice from twice as far rises about 4.5 dB, under it.
const SENTENCE_NO_CALL_DB: f32 = 6.0;
/// The sentence part's prompts: the first, and one coached.
pub(crate) const SENTENCE_PROMPTS: u8 = 2;
/// A line said for the sentence ends within this long of the prompt's end:
/// a moment to think of something to say, and a sentence.
const SENTENCE_WINDOW_US: u64 = 15_000_000;
/// The words of a line ended in the window are waited for this long past
/// it: on the second route they came within a second of the line's end.
const WORDS_WAIT_US: u64 = 3_000_000;
/// A call's line that ended in the window has its words waited for this
/// long past the try's usual judgement, at most (#3923): a "Lamp" begun
/// near the window's end has its words back about a second after it.
const TEXT_WAIT_US: u64 = 1_500_000;
/// Words covering a line: at least one for each this many milliseconds of
/// its speech, half the pace of ordinary speech (two to three words a
/// second). A line whose words came back fewer is a fragment.
const MS_A_WORD: u64 = 1_000;

/// Whether `words` cover a line of `speech_ms` of speech ([`MS_A_WORD`]).
pub(super) fn words_cover(words: u64, speech_ms: u64) -> bool {
    words * MS_A_WORD >= speech_ms
}

/// What fell short in a sentence try: the coaching it gets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Short {
    /// Not said close: "a little louder".
    Level,
    /// No words, or too few to cover it: "a little closer".
    Coverage,
}

impl Short {
    fn name(self) -> &'static str {
        match self {
            Self::Level => "level",
            Self::Coverage => "coverage",
        }
    }
}

/// The last line ended in the sentence window: numbers only.
#[derive(Clone, Copy)]
struct Line {
    speech_ms: u64,
    /// The room microphone's largest rise over its quiet during it, in dB.
    rise_db: Option<f32>,
    words: Option<usize>,
}

/// One piece of evidence from the bus, already validated and dated in Unix
/// milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seen {
    /// A final hearing, and when it was sent: its name had ended by then.
    Hearing(Hearing, u64),
    /// A line whose words were the lamp's name alone (#3923).
    Said(Said),
    Level(Level),
    /// `voice/state` at this time: speaking or not.
    Speaking {
        at_ms: u64,
        speaking: bool,
    },
    /// A source began again, or an event was lost: a try open now is spoiled.
    Restart,
    /// A message that does not parse or is out of range: a try open now is
    /// spoiled rather than judged on part of its evidence.
    Invalid,
}

impl Seen {
    /// A final `name/heard` sent at `at_unix_ms`. Non-finite scores, scores
    /// outside 0..=1 and impossible ages are refused here; a valid score under
    /// [`SCORE`] stays a hearing so that `near_try` says it was unsure.
    pub(crate) fn hearing(at_unix_ms: u64, heard: &lamp_msgs::NameHeard) -> Self {
        let ago = u64::from(heard.ago_ms);
        if heard.check().is_err()
            || !heard.score.is_finite()
            || ago > MOST_AGO_MS
            || ago > at_unix_ms
        {
            return Self::Invalid;
        }
        Self::Hearing(
            Hearing {
                began_ms: at_unix_ms - ago,
                score: heard.score,
            },
            at_unix_ms,
        )
    }

    /// An `ears/level` reading sent at `at_unix_ms`.
    pub(crate) fn level(at_unix_ms: u64, sound: &lamp_msgs::RoomSound) -> Self {
        if sound.check().is_err() {
            return Self::Invalid;
        }
        Self::Level(Level {
            at_ms: at_unix_ms,
            level_db: sound.level_db,
            floor_db: sound.floor_db,
            own_voice: sound.own_voice,
        })
    }

    fn at_ms(&self) -> Option<u64> {
        match self {
            Self::Hearing(hearing, _) => Some(hearing.began_ms),
            Self::Said(said) => Some(said.began_ms),
            Self::Level(level) => Some(level.at_ms),
            Self::Speaking { at_ms, .. } => Some(*at_ms),
            Self::Restart | Self::Invalid => None,
        }
    }
}

struct Offer {
    token: u64,
    /// The sentence part's, else the name part's.
    sentence: bool,
    prompt: u8,
    ready: bool,
    claimed: bool,
    persisted: bool,
    offered_us: u64,
    bound: Option<(BootId, u64)>,
}

struct Listening {
    sentence: bool,
    prompt: u8,
    /// Unix milliseconds, read when the whole prompt's playback was known.
    ended_ms: u64,
    /// The coordinator's clock at the same moment: only for the deadline and
    /// the clock-jump check, never as a Unix time.
    ended_us: u64,
    /// Its prompt was said through with a gap (#4035): heard, so the window
    /// opens, but with nothing said in it the prompt is given back and no
    /// try is spent (lamp-29e7's re-test: a gapped prompt with no window
    /// let two calls fall to the chat, which led the step itself).
    gapped: bool,
}

#[derive(Default)]
pub(crate) struct NearFlow {
    /// The coordinator can deliver an invitation and read the bus.
    available: bool,
    pub(super) generation: u64,
    offer: Option<Offer>,
    listening: Option<Listening>,
    pub(super) retry_after_us: u64,
    /// Decided: the bar to keep, or none. Waits for idle storage.
    finishing: Option<Option<Calibrated>>,
    flight: Option<(storage::Tag, Outcome)>,
    seen: Vec<Seen>,
    spoiled: Option<&'static str>,
    /// The name part's outcome once its bar is stored: the sentence part
    /// follows. Memory only: a new voice cycle stores the bar again.
    named: Option<Outcome>,
    line: Option<Line>,
    short: Option<Short>,
    /// Prompts offered again after being cut ([`MOST_REOFFERS`]).
    reoffered: u8,
    /// Prompts the voice never said, offered again ([`MOST_UNSAID`]).
    unsaid: u8,
    /// Whether the last call try judged in this voice cycle was accepted:
    /// the next call prompt says "Got it. Say 'Hey Lamp' once more." (`near_again`) or "I
    /// didn't catch that." (`near_missed`). None until one is judged, and
    /// again after an absence, a pause or a mute: the step's first line,
    /// which says the phrase and that it asks three times (#3702).
    last: Option<bool>,
    /// A call's line ended in the try's window, its words not back yet
    /// ([`TEXT_WAIT_US`]): when it began, Unix milliseconds.
    awaited: Option<u64>,
    /// A call try was just judged: its answer waits [`ANSWER_QUIET_US`].
    answers: bool,
    /// A line begun in the open call try's window was answered by the
    /// second route's down line (#5563): refused, the try is given back.
    slow: bool,
    /// Call tries heard surely and still refused ([`MOST_HEARD_ASKS`]).
    /// Kept across an absence, as `reoffered` is.
    heard_refused: u8,
    /// PARKED (#4080): the three-call bar and the sentence part, as
    /// [`THREE_CALLS`] says; off, the step only teaches the call.
    pub(super) three_calls: bool,
    /// V2 teaches one strict product call, without acoustic calibration or a
    /// sentence. Its three-attempt budget is the persisted prompt count.
    pub(super) v2: bool,
    /// Monotonic bound within this process, alongside the persisted wall start.
    pub(super) v2_started_us: Option<u64>,
    /// The calls missed in this step, memory only ([`walk_v2::near_coach`]).
    pub(super) missed: u8,
    /// Why the last call try was missed.
    pub(super) miss: Option<super::walk_v2::Miss>,
    /// The newest level not the lamp's own with the room's quiet known,
    /// kept past the evidence's history: a try whose levels have none (the
    /// ears reopened, lamp-0c89, 11 Dec) takes its quiet
    /// (`lamp_near_call::FLOOR_HELD_MS`).
    floor: Option<Level>,
    /// The last call try refused, as one short word for the app
    /// (`onboarding.step`'s `why` on a failed step). Memory only.
    pub(super) why: Option<&'static str>,
    /// With the walk led from the app (`LAMP_ONBOARDING_APP_LEADS`), when
    /// the step was told the app as asked: it ends done [`TOLD_ASKED_US`]
    /// later, nothing said or listened for. Memory only.
    told_asked_us: Option<u64>,
}

impl NearFlow {
    /// Whether the sentence part is under way: its prompt offered or its
    /// line listened for.
    fn sentence_part(&self) -> bool {
        self.offer.as_ref().is_some_and(|offer| offer.sentence)
            || self
                .listening
                .as_ref()
                .is_some_and(|listening| listening.sentence)
    }

    /// Whether the name part waits for a call (#3504): from its prompt
    /// handed to the model, through its playing, to its try's judgement. A
    /// line begun in it that is only the lamp's name is the step's, not a
    /// turn (`ProviderInput::StepCall`).
    pub(crate) fn waits_for_call(&self) -> bool {
        self.offer
            .as_ref()
            .is_some_and(|offer| !offer.sentence && offer.claimed)
            || self
                .listening
                .as_ref()
                .is_some_and(|listening| !listening.sentence)
    }

    /// [`Onboarding::near_holds_reply`]'s rule, on this step's own evidence.
    pub(crate) fn holds_reply(&self, began_us: u64, at_us: u64) -> bool {
        let Some(listening) = self.listening.as_ref() else {
            return false;
        };
        // The sentence part holds nothing here: its line is held by its own
        // window, which lets the words come back.
        !listening.sentence
            && at_us >= listening.ended_us
            && at_us - listening.ended_us <= COLLECT_MS * 1_000
            && self.seen.iter().any(|seen| match seen {
                // The call's Unix start on the coordinator's clock, by the
                // prompt's end read on both.
                Seen::Hearing(hearing, heard_ms) => {
                    call_began_ms(hearing, *heard_ms, listening.ended_ms).is_some_and(|began| {
                        let heard_us =
                            listening.ended_us + (began - listening.ended_ms).saturating_mul(1_000);
                        heard_us.saturating_add(crate::activity::CALL_BEFORE_US) >= began_us
                    })
                }
                _ => false,
            })
    }

    /// The Unix time of `at_us` on the coordinator's clock, by the prompt's
    /// end read on both, while the name part listens for a call.
    fn call_unix_ms(&self, at_us: u64) -> Option<(u64, u64)> {
        let listening = self
            .listening
            .as_ref()
            .filter(|listening| !listening.sentence)?;
        let at_ms = if at_us >= listening.ended_us {
            listening.ended_ms + (at_us - listening.ended_us) / 1_000
        } else {
            listening
                .ended_ms
                .saturating_sub((listening.ended_us - at_us) / 1_000)
        };
        Some((at_ms, listening.ended_ms))
    }

    /// A line spoken from `began_us` to `ended_us` on the coordinator's
    /// clock, whose words were the lamp's name alone (#3923), while the name
    /// part listens for a call: kept as evidence when it began from the
    /// history kept before the prompt's end (one over its last word is
    /// answered early) to the window's end. Its Unix start when kept;
    /// otherwise it is ignored, and why. Its end tells a hearing begun inside it,
    /// however far in, as its own call.
    pub(crate) fn text_call(&mut self, began_us: u64, ended_us: u64) -> Result<u64, &'static str> {
        let (began_ms, ended_ms) = self.call_unix_ms(began_us).ok_or("no call's try is open")?;
        if began_ms < ended_ms.saturating_sub(HISTORY_MS) {
            return Err("it began well before the prompt ended");
        }
        if began_ms > ended_ms + WINDOW_MS {
            return Err("it began after the try's window");
        }
        let line_ended_ms = self
            .call_unix_ms(ended_us.max(began_us))
            .map_or(began_ms, |(at, _)| at);
        self.awaited = None;
        // A line given up at a pause and going on (a slow "Hey, … Lamp")
        // keeps its start: its two words-backs are one line, not two calls.
        if let Some(Seen::Said(line)) = self
            .seen
            .iter_mut()
            .find(|seen| matches!(seen, Seen::Said(line) if line.began_ms == began_ms))
        {
            line.ended_ms = line.ended_ms.max(line_ended_ms);
            return Ok(began_ms);
        }
        if self.seen.len() >= MOST_SEEN {
            self.seen.remove(0);
        }
        self.seen.push(Seen::Said(Said {
            began_ms,
            ended_ms: line_ended_ms,
        }));
        Ok(began_ms)
    }

    /// V2 receives only strict StepCallHeard requests. The coordinator consumes
    /// that request's captured speech interval once; this check binds it to the
    /// current whole-prompt window. No level, detector score or echo-tail delay
    /// is required after the prompt actually ended.
    fn v2_text_call(
        &self,
        began_us: u64,
        ended_us: u64,
        now_ms: u64,
    ) -> Result<(u64, u8), &'static str> {
        let listening = self
            .listening
            .as_ref()
            .filter(|window| !window.sentence && !window.gapped)
            .ok_or("no whole call prompt is listening")?;
        if began_us < listening.ended_us || ended_us <= began_us {
            return Err("the line began before the whole prompt ended or has invalid bounds");
        }
        if ended_us > listening.ended_us.saturating_add(WINDOW_MS * 1_000) {
            return Err("the line is outside the current call window");
        }
        let began_ms = listening
            .ended_ms
            .saturating_add((began_us - listening.ended_us) / 1_000);
        let ended_ms = listening
            .ended_ms
            .saturating_add((ended_us - listening.ended_us) / 1_000);
        if now_ms.saturating_add(CLOCK_SLACK_MS) < ended_ms
            || now_ms
                > listening
                    .ended_ms
                    .saturating_add(COLLECT_MS + (DELIVERY_GRACE_US + TEXT_WAIT_US) / 1_000)
        {
            return Err("the current call's delivery time is outside its window");
        }
        // Whole playback is the authoritative end of the prompt itself. Only
        // later actual speaking can overlap the response; a room level's
        // own_voice tail or a detector/source reset cannot veto product words.
        let mut speaking: Vec<_> = self
            .seen
            .iter()
            .filter_map(|seen| match seen {
                Seen::Speaking { at_ms, speaking }
                    if *at_ms > listening.ended_ms && *at_ms < ended_ms =>
                {
                    Some((*at_ms, *speaking))
                }
                _ => None,
            })
            .collect();
        speaking.sort_by_key(|(at, _)| *at);
        let mut lamp_speaking = false;
        for (at, state) in speaking {
            if at <= began_ms {
                lamp_speaking = state;
            } else if lamp_speaking || state {
                return Err("the lamp spoke during the current call");
            }
        }
        if lamp_speaking {
            return Err("the lamp spoke during the current call");
        }
        Ok((began_ms, listening.prompt))
    }

    /// The call's line begun at `began_us` ended its turn with words more
    /// than the name, or none (#3923): the try waits for it no more. Another
    /// line's wait is left as it is.
    pub(crate) fn call_words_back(&mut self, began_us: u64) {
        if self
            .call_unix_ms(began_us)
            .is_some_and(|(began_ms, _)| self.awaited == Some(began_ms))
        {
            self.awaited = None;
        }
    }

    /// A call's line begun at `began_us` ended: begun in the window, its
    /// words are waited for before the try is judged ([`TEXT_WAIT_US`]).
    pub(crate) fn call_line_ended(&mut self, began_us: u64) {
        if let Some((began_ms, ended_ms)) = self.call_unix_ms(began_us)
            && (ended_ms..=ended_ms + WINDOW_MS).contains(&began_ms)
        {
            self.awaited = Some(began_ms);
        }
    }

    /// A line begun at `began_us` was answered by the second route's down
    /// line (#5563): begun from the history kept before the prompt's end to
    /// the window's end, its try, refused, is given back at its judgement.
    pub(crate) fn provider_slow(&mut self, began_us: u64) {
        if let Some((began_ms, ended_ms)) = self.call_unix_ms(began_us)
            && (ended_ms.saturating_sub(HISTORY_MS)..=ended_ms + WINDOW_MS).contains(&began_ms)
        {
            self.slow = true;
        }
    }

    /// A loop test's try window, open since `ended_us` (`ended_ms` on the
    /// Unix clock), with the name heard beginning at these Unix times.
    #[cfg(test)]
    pub(crate) fn listening_for_test(ended_ms: u64, ended_us: u64, names_ms: &[u64]) -> Self {
        Self {
            listening: Some(Listening {
                sentence: false,
                prompt: 1,
                ended_ms,
                ended_us,
                gapped: false,
            }),
            seen: names_ms
                .iter()
                .map(|&began_ms| {
                    Seen::Hearing(
                        Hearing {
                            began_ms,
                            score: 0.98,
                        },
                        began_ms + 600,
                    )
                })
                .collect(),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(super) fn seen(&self) -> &[Seen] {
        &self.seen
    }

    #[cfg(test)]
    pub(super) fn writing(&self) -> bool {
        self.flight.is_some()
    }

    #[cfg(test)]
    pub(super) fn named(&self) -> Option<Outcome> {
        self.named
    }

    #[allow(clippy::type_complexity)]
    fn take_evidence(
        &mut self,
    ) -> (
        Vec<Hearing>,
        Vec<Said>,
        Vec<Level>,
        Vec<Spoke>,
        Option<&'static str>,
    ) {
        let mut hearings = Vec::new();
        let mut said = Vec::new();
        let mut levels = Vec::new();
        let mut spoke: Vec<Spoke> = Vec::new();
        let mut open: Option<u64> = None;
        for seen in self.seen.drain(..) {
            match seen {
                Seen::Hearing(hearing, _) => hearings.push(hearing),
                Seen::Said(line) => said.push(line),
                Seen::Level(level) => levels.push(level),
                Seen::Speaking { at_ms, speaking } => match (speaking, open) {
                    (true, None) => open = Some(at_ms),
                    (false, Some(began_ms)) => {
                        spoke.push(Spoke {
                            began_ms,
                            ended_ms: Some(at_ms),
                        });
                        open = None;
                    }
                    _ => {}
                },
                Seen::Restart | Seen::Invalid => {}
            }
        }
        if let Some(began_ms) = open {
            spoke.push(Spoke {
                began_ms,
                ended_ms: None,
            });
        }
        // The room's quiet last known, when the history kept no longer
        // holds it: a level with none takes it (`near_try_with_said`).
        if let Some(floor) = self.floor
            && !levels.iter().any(|level| level.at_ms == floor.at_ms)
        {
            levels.insert(0, floor);
        }
        (hearings, said, levels, spoke, self.spoiled.take())
    }
}

/// The bus topics the step reads, each drained without waiting.
pub(crate) struct Ears {
    names: lamp_bus::Subscriber,
    levels: lamp_bus::Subscriber,
    states: lamp_bus::Subscriber,
    looked_at_us: Option<u64>,
}

impl Ears {
    /// Only with the bus switched on; a bus that cannot be used leaves the
    /// step unavailable.
    pub(crate) fn from_environment() -> Option<Self> {
        if std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        let bus = lamp_bus::Bus::from_environment().ok()?;
        let subscribe = |topic, kind| bus.subscribe_typed(topic, "onboarding", kind);
        Some(Self {
            names: subscribe(lamp_msgs::NameHeard::TOPIC, lamp_msgs::NameHeard::TYPE).ok()?,
            levels: subscribe(lamp_msgs::RoomSound::TOPIC, lamp_msgs::RoomSound::TYPE).ok()?,
            states: subscribe(lamp_msgs::VoiceState::TOPIC, lamp_msgs::VoiceState::TYPE).ok()?,
            looked_at_us: None,
        })
    }

    /// What arrived since the last look, at most every [`LOOK_EVERY_US`].
    pub(crate) fn take(&mut self, now_us: u64) -> Vec<Seen> {
        if self
            .looked_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < LOOK_EVERY_US)
        {
            return Vec::new();
        }
        self.looked_at_us = Some(now_us);
        let mut seen = Vec::new();
        let mut drain = |subscriber: &mut lamp_bus::Subscriber,
                         convert: &dyn Fn(&lamp_bus::Message) -> Seen,
                         events: bool| {
            for _ in 0..32 {
                let Ok(Some(message)) = subscriber.recv(Duration::ZERO) else {
                    break;
                };
                if message.publisher_restarted || (events && message.gap > 0) {
                    seen.push(Seen::Restart);
                }
                seen.push(convert(&message));
            }
        };
        drain(
            &mut self.names,
            &|message| {
                message
                    .parse::<lamp_msgs::NameHeard>()
                    .map_or(Seen::Invalid, |heard| {
                        Seen::hearing(message.header.at_unix_ms, &heard)
                    })
            },
            true,
        );
        // ponytail: a lost level is not a restart; only its peak may be
        // missed. Count gaps if missed peaks show up on a lamp.
        drain(
            &mut self.levels,
            &|message| {
                message
                    .parse::<lamp_msgs::RoomSound>()
                    .map_or(Seen::Invalid, |sound| {
                        Seen::level(message.header.at_unix_ms, &sound)
                    })
            },
            false,
        );
        drain(
            &mut self.states,
            &|message| {
                message
                    .parse::<lamp_msgs::VoiceState>()
                    .map_or(Seen::Invalid, |state| Seen::Speaking {
                        at_ms: message.header.at_unix_ms,
                        speaking: state.state == lamp_msgs::Voice::Speaking,
                    })
            },
            false,
        );
        seen
    }
}

impl Onboarding {
    /// The coordinator says whether it can deliver this step's invitation
    /// (say service and bus) and read its evidence.
    pub(crate) fn set_near_available(&mut self, available: bool) {
        if self.near.available && !available {
            self.invalidate_near();
        }
        self.near.available = available;
    }

    pub(super) fn near_available(&self) -> bool {
        self.near.available
    }

    /// While this step is led, or while a prompt of its own is claimed or
    /// its try is open: a try in flight keeps its evidence and its call
    /// whatever the walk's lead says between ticks (#3923).
    fn collecting(&self) -> bool {
        self.led
            .as_ref()
            .is_some_and(|led| led.step == Step::HowYouSound)
            || self.near.offer.as_ref().is_some_and(|offer| offer.claimed)
            || self.near.listening.is_some()
    }

    /// Bounded evidence, kept only while this step collects (`collecting`:
    /// led, or a prompt of its own claimed or its try open). Restart and
    /// invalid evidence spoil a try being listened for.
    pub(crate) fn near_seen(&mut self, seen: Seen) {
        if let Seen::Level(level) = &seen
            && !level.own_voice
            && level.floor_db.is_some_and(f32::is_finite)
            && self.near.floor.is_none_or(|kept| kept.at_ms <= level.at_ms)
        {
            self.near.floor = Some(*level);
        }
        if !self.collecting() {
            return;
        }
        match seen.at_ms() {
            None => {
                if self.near.listening.is_some() {
                    self.near.spoiled = Some(if seen == Seen::Restart {
                        "a source began again"
                    } else {
                        "invalid evidence"
                    });
                }
                return;
            }
            Some(at) => {
                if let Some(listening) = self.near.listening.as_ref()
                    && at > listening.ended_ms.saturating_add(COLLECT_MS)
                {
                    return;
                }
            }
        }
        self.near.seen.push(seen);
        let newest = self.near.seen.iter().filter_map(Seen::at_ms).max();
        let from = match self.near.listening.as_ref() {
            Some(listening) => listening.ended_ms.saturating_sub(HISTORY_MS),
            None => newest.unwrap_or(0).saturating_sub(HISTORY_MS),
        };
        // The last speaking mark before `from` says whether the lamp was
        // speaking then, so it stays too.
        let state_at_from = self
            .near
            .seen
            .iter()
            .rposition(|seen| matches!(seen, Seen::Speaking { at_ms, .. } if *at_ms < from));
        let mut index = 0;
        self.near.seen.retain(|seen| {
            let keep = Some(index) == state_at_from || seen.at_ms().is_some_and(|at| at >= from);
            index += 1;
            keep
        });
        if self.near.seen.len() > MOST_SEEN {
            let extra = self.near.seen.len() - MOST_SEEN;
            self.near.seen.drain(..extra);
        }
    }

    /// Drop everything in flight for this step. An offer never handed to the
    /// model gives its prompt back; a claimed one counts.
    pub(super) fn invalidate_near(&mut self) {
        if let Some((sentence, prompt)) = self
            .near
            .offer
            .as_ref()
            .filter(|offer| !offer.claimed)
            .map(|offer| (offer.sentence, offer.prompt))
            && *self.prompts(sentence) == prompt
        {
            *self.prompts(sentence) = prompt - 1;
            *self.unheard(sentence) = 0;
            self.save();
        }
        // The name part's stored bar stands: the sentence part goes on. The
        // prompts offered again stay counted, so absence can't renew them.
        // The last try is forgotten: after an absence, a pause or a mute the
        // next prompt names the phrase again, never "Got it" (#3702).
        let (named, reoffered, unsaid, heard_refused) = (
            self.near.named,
            self.near.reoffered,
            self.near.unsaid,
            self.near.heard_refused,
        );
        self.forget_near();
        self.near.named = named;
        self.near.reoffered = reoffered;
        self.near.unsaid = unsaid;
        self.near.heard_refused = heard_refused;
    }

    /// The committed-to-be prompt count of a part.
    fn prompts(&mut self, sentence: bool) -> &mut u8 {
        if sentence {
            &mut self.desired.sentence_prompts
        } else {
            &mut self.desired.near_call_prompts
        }
    }

    /// The part's prompt counted but not yet heard (#3754): given back as
    /// the next voice cycle starts (`Progress::give_unheard_back`).
    fn unheard(&mut self, sentence: bool) -> &mut u8 {
        if sentence {
            &mut self.desired.sentence_unheard
        } else {
            &mut self.desired.near_call_unheard
        }
    }

    /// The part's prompt was heard: it counts for good, across a restart.
    fn prompt_heard(&mut self, sentence: bool) {
        if *self.unheard(sentence) != 0 {
            *self.unheard(sentence) = 0;
            self.save();
        }
    }

    /// [`Onboarding::invitation_sounded`]: the bound prompt's first audio
    /// reached the speaker.
    pub(super) fn near_invitation_sounded(&mut self, voice_boot: BootId, turn: u64) {
        if self.near_binding() == Some((voice_boot, turn))
            && let Some(sentence) = self.near.offer.as_ref().map(|offer| offer.sentence)
        {
            self.prompt_heard(sentence);
        }
    }

    /// Memory only: what a storage fence or failure leaves of this step. The
    /// kept prompts and tries come back from storage. Keep the opportunity's
    /// monotonic start: pause and storage fences must not renew its deadline.
    /// An explicit redo resets that start at its own boundary.
    pub(super) fn forget_near(&mut self) {
        self.near.offer = None;
        self.near.listening = None;
        self.near.finishing = None;
        self.near.flight = None;
        self.near.seen.clear();
        self.near.spoiled = None;
        self.near.named = None;
        self.near.line = None;
        self.near.short = None;
        self.near.reoffered = 0;
        self.near.unsaid = 0;
        self.near.last = None;
        self.near.awaited = None;
        self.near.answers = false;
        self.near.slow = false;
        self.near.heard_refused = 0;
        self.near.told_asked_us = None;
    }

    pub(super) fn near_pending(&self) -> Option<lamp_msgs::OnboardingInvitation> {
        let offer = self.near.offer.as_ref()?;
        Some(lamp_msgs::OnboardingInvitation {
            invitation: offer.token,
            generation: self.near.generation,
            // The sentence's prompts follow the name's five.
            attempt: u64::from(offer.prompt)
                + if offer.sentence {
                    MOST_PROMPTS as u64
                } else {
                    0
                },
            step: lamp_msgs::OnboardingStep::HowYouSound,
            ready: offer.ready && offer.persisted && !offer.claimed && self.storage_idle(),
        })
    }

    pub(super) fn take_near_invitation(&mut self, token: u64, now_us: u64) -> Option<String> {
        if !self.storage_idle()
            || self
                .seen_us
                .is_none_or(|seen| now_us.saturating_sub(seen) > FRESH_MS * 1_000)
        {
            return None;
        }
        let offer = self.near.offer.as_mut()?;
        if offer.token != token || !offer.ready || !offer.persisted || offer.claimed {
            return None;
        }
        offer.claimed = true;
        offer.ready = false;
        let (sentence, prompt) = (offer.sentence, offer.prompt);
        self.near.answers = false;
        if self.near.v2 && !sentence {
            let words = if prompt == 1 {
                super::walk_v2::NEAR_FIRST
            } else {
                super::walk_v2::NEAR_RETRY
            };
            return Some(super::own_line(words.to_owned()));
        }
        let note = Some(
            match (sentence, prompt, self.near.short) {
                // Each call prompt answers the last try (#3702).
                (false, _, _) => match self.near.last {
                    Some(true) => self.definition.words.near_again.as_str(),
                    // An older file without `near_missed` says the first line,
                    // never "Got it" for a miss.
                    Some(false) if self.definition.words.near_missed.is_some() => {
                        self.definition.words.near_missed.as_deref().unwrap()
                    }
                    // Its first line opens with the step counter (#4080),
                    // unless the step is offered again.
                    _ => {
                        let again = self.desired.steps.contains_key(Step::HowYouSound.name());
                        let note = self.definition.note(Step::HowYouSound, again).to_owned();
                        return Some(if again {
                            note
                        } else {
                            self.counted_note(Step::HowYouSound, note, false)
                        });
                    }
                },
                (true, 1, _) => self.definition.words.sentence_first.as_str(),
                (true, _, Some(Short::Level)) => self.definition.words.sentence_louder.as_str(),
                (true, _, Some(Short::Coverage)) => self.definition.words.sentence_closer.as_str(),
                // A new voice cycle: what fell short is not known.
                (true, _, None) => self.definition.words.sentence_again.as_str(),
            }
            .to_owned(),
        );
        // The sentence's prompts are the walk's own lines, its exact words
        // said by the route, never the model's (#3769, lamp-52e6 30 Oct 08:22).
        if sentence {
            note.map(super::own_line)
        } else {
            note
        }
    }

    pub(super) fn bind_near_invitation(
        &mut self,
        token: u64,
        voice_boot: BootId,
        turn: u64,
    ) -> bool {
        let Some(offer) = self.near.offer.as_mut() else {
            return false;
        };
        if offer.token != token || !offer.claimed || offer.bound.is_some() || turn == 0 {
            return false;
        }
        offer.bound = Some((voice_boot, turn));
        true
    }

    pub(super) fn near_binding(&self) -> Option<(BootId, u64)> {
        self.near.offer.as_ref().and_then(|offer| offer.bound)
    }

    pub(super) fn near_invitation_refused(&mut self, token: u64, now_us: u64) {
        if self
            .near
            .offer
            .as_ref()
            .is_some_and(|offer| offer.token == token && offer.bound.is_none())
        {
            let prompt = self.near.offer.as_ref().expect("matched offer").prompt;
            // The prompt was committed to the budget: it counts.
            self.near.offer = None;
            if self.near.v2 {
                self.v2_incomplete_prompt(prompt, "the invitation was not delivered", now_us);
                return;
            }
            self.near.retry_after_us = now_us.saturating_add(1_000_000);
        }
    }

    /// A prompt that made no try is offered again with its own number and
    /// spends none of the budget, [`MOST_REOFFERS`] times in a step at most.
    fn offer_again(&mut self, sentence: bool, prompt: u8) -> bool {
        let again = self.near.reoffered < MOST_REOFFERS && *self.prompts(sentence) == prompt;
        if again {
            self.near.reoffered += 1;
            *self.prompts(sentence) = prompt - 1;
            *self.unheard(sentence) = 0;
            self.save();
        }
        again
    }

    /// The prompt's playback heard through (whole or with a gap) is the only
    /// start of a try. Its end is read from the Unix clock now, at that
    /// boundary.
    pub(super) fn near_invitation_finished(
        &mut self,
        voice_boot: BootId,
        turn: u64,
        delivery: Delivery,
        now_us: u64,
    ) {
        if self.near_binding() != Some((voice_boot, turn)) {
            return;
        }
        let offer = self.near.offer.take().expect("a bound offer");
        // The cue a test driven from outside times its answer by (#3504).
        eprintln!(
            "lamp-voice onboarding: how_you_sound prompt {} played {} ({})",
            offer.prompt,
            match delivery {
                Delivery::Whole => "whole",
                Delivery::Cut => "cut",
                Delivery::Gapped => "with a gap",
                Delivery::Unsaid => "not said",
            },
            if offer.sentence { "sentence" } else { "call" }
        );
        if self.near.v2 && delivery != Delivery::Whole {
            if delivery != Delivery::Unsaid {
                self.prompt_heard(false);
            }
            self.v2_incomplete_prompt(
                offer.prompt,
                match delivery {
                    Delivery::Cut => "the prompt was cut",
                    Delivery::Gapped => "the prompt was gapped",
                    _ => "the prompt was not said",
                },
                now_us,
            );
            return;
        }
        if delivery == Delivery::Unsaid {
            // Never said, never asked: its prompt is given back, and none of
            // the cut prompts' budget is spent (#3754).
            self.give_prompt_back(offer.sentence, offer.prompt, NOT_SAID, now_us);
            return;
        }
        // Some of it played: heard, if its first audio was not told already.
        self.prompt_heard(offer.sentence);
        if delivery == Delivery::Cut {
            self.near.retry_after_us = now_us.saturating_add(1_000_000);
            let kind = if offer.sentence {
                "onboarding_sentence_try"
            } else {
                "onboarding_near_try"
            };
            // Someone spoke over it (an office's voices, or the person
            // answering early).
            let again = self.offer_again(offer.sentence, offer.prompt);
            self.note_try(json!({"kind":kind,"prompt":offer.prompt,
                "accepted":false,"why":"the prompt was not played whole",
                "offered_again":again,"at_us":now_us}));
            return;
        }
        // History from before the prompt's end is kept (the echo guard); a
        // spoil from before this try is not.
        self.near.spoiled = None;
        self.near.line = None;
        self.near.awaited = None;
        self.near.slow = false;
        // Whole, or said through with a gap (#4035): either way the person
        // heard it, so the try's window opens.
        self.near.listening = Some(Listening {
            sentence: offer.sentence,
            prompt: offer.prompt,
            ended_ms: (self.unix_clock)(),
            ended_us: now_us,
            gapped: delivery == Delivery::Gapped,
        });
    }

    /// A prompt that asked nothing of the person (never said), or a gapped
    /// one nothing was said after: its prompt is given back and none of the
    /// budget is spent, [`MOST_UNSAID`] times at most, then `not_available`.
    fn give_prompt_back(&mut self, sentence: bool, prompt: u8, why: &str, now_us: u64) {
        if *self.prompts(sentence) == prompt {
            *self.prompts(sentence) = prompt - 1;
            *self.unheard(sentence) = 0;
            self.save();
        }
        self.near.unsaid = self.near.unsaid.saturating_add(1);
        let again = self.near.unsaid <= MOST_UNSAID;
        let kind = if sentence {
            "onboarding_sentence_try"
        } else {
            "onboarding_near_try"
        };
        self.records.push(json!({"kind":kind,"prompt":prompt,
            "accepted":false,"why":why,"offered_again":again,"at_us":now_us}));
        if again {
            self.near.retry_after_us = now_us.saturating_add(1_000_000);
        } else {
            self.invalidate_near();
            self.finish(Step::HowYouSound, Outcome::NotAvailable, None, now_us);
        }
    }

    /// Whether the voice holds its reply to an utterance whose speech began
    /// at `began_us`, at `at_us` (#1803): a try's window is open, from the
    /// prompt's end to the end of its collection (7 s), and the lamp's name
    /// was heard in the window as the utterance began, since an answer within
    /// a second of the name spoils the try. Something said without the name
    /// ("skip that") is not held; the coordinator lets one with more said
    /// than a call through too.
    pub(crate) fn near_holds_reply(&self, began_us: u64, at_us: u64) -> bool {
        self.near.holds_reply(began_us, at_us)
    }

    /// A line begun at `began_us` whose words were the lamp's name alone
    /// (#3923, the second route's `StepCallHeard`): a call, while this step
    /// is led and its name part listens for one ([`NearFlow::text_call`]).
    pub(crate) fn near_text_call(
        &mut self,
        began_us: u64,
        ended_us: u64,
    ) -> Result<u64, &'static str> {
        if !self.collecting() {
            return Err("the step is not led");
        }
        if self.app.on {
            return Err("led from the app, the step takes no call");
        }
        if self.near.v2 {
            if self.desired.walk_v2_call_accepted
                || self.desired.walk_v2_paused
                || self.storage_failed
                || !self.near.available
            {
                return Err("the current call cannot be accepted");
            }
            let (began_ms, prompt) =
                self.near
                    .v2_text_call(began_us, ended_us, (self.unix_clock)())?;
            if prompt == 0
                || prompt > V2_PROMPTS
                || prompt != self.desired.near_call_prompts
                || self.committed.near_call_prompts < prompt
            {
                return Err("the current invitation budget is not committed");
            }
            self.near.listening = None;
            self.near.awaited = None;
            self.near.seen.clear();
            self.near.spoiled = None;
            self.near.last = Some(true);
            self.near.answers = true;
            self.desired.walk_v2_call_accepted = true;
            self.asked_told = Some((Step::HowYouSound, super::unix_ms()));
            self.mark_tried(Step::HowYouSound);
            self.save();
            self.note_try(json!({"kind":"onboarding_near_try","prompt":prompt,
                "accepted":true,"heard_by":"product_call","rise_db":null,"score":null,
                "at_us":ended_us}));
            return Ok(began_ms);
        }
        self.near.text_call(began_us, ended_us)
    }

    /// A call's line begun at `began_us` was answered by the second route's
    /// down line (#5563): its try is the provider's, not the person's.
    pub(crate) fn near_provider_slow(&mut self, began_us: u64) {
        if self.collecting() {
            self.near.provider_slow(began_us);
        }
    }

    /// [`NearFlow::call_words_back`].
    pub(crate) fn near_call_words_back(&mut self, began_us: u64) {
        self.near.call_words_back(began_us);
    }

    /// [`NearFlow::call_line_ended`], while this step collects (`collecting`).
    pub(crate) fn near_call_line_ended(&mut self, began_us: u64) {
        if self.collecting() {
            self.near.call_line_ended(began_us);
        }
    }

    /// [`NearFlow::waits_for_call`], while this step collects (`collecting`).
    /// In walk v1, the whole of the step's name part, not only a prompt's
    /// window (lamp-0c89, 9 Dec 12:06: "Hey Lamp" said three times was
    /// answered as a chat's call, "what do you need"): a line that is only
    /// the lamp's name is the step's, never a turn.
    pub(crate) fn near_waits_for_call(&self) -> bool {
        // Led from the app, the step waits for nothing: "Hey Lamp, what time
        // is it?" is a request, answered as any other.
        !self.app.on
            && self.collecting()
            && (self.near.waits_for_call()
                || (!self.near.v2 && !self.near.sentence_part() && self.walk_led_now()))
    }

    /// Whether "how you sound" is led now, in a walk under way.
    fn walk_led_now(&self) -> bool {
        self.under_way() == Some(true)
            && self
                .led
                .as_ref()
                .is_some_and(|led| led.step == Step::HowYouSound)
    }

    /// Whether the sentence part's window is open at `at_us`, from the
    /// prompt's end to [`SENTENCE_WINDOW_US`] on: a line that ends in it is
    /// the sentence. The voice lets it reach the words, and holds the
    /// model's answer to it (`coordinator.rs`, `sentence_window`).
    pub(crate) fn sentence_window(&self, at_us: u64) -> bool {
        self.near.listening.as_ref().is_some_and(|listening| {
            listening.sentence
                && at_us >= listening.ended_us
                && at_us - listening.ended_us <= SENTENCE_WINDOW_US
        })
    }

    /// A line ended at `at_us`: its speech in milliseconds, and the room
    /// microphone's largest rise over its quiet during it (none without the
    /// bus). Taken only in the sentence window; a later line replaces it.
    pub(crate) fn sentence_line(&mut self, speech_ms: u64, rise_db: Option<f32>, at_us: u64) {
        if self.sentence_window(at_us) {
            self.near.line = Some(Line {
                speech_ms,
                rise_db,
                words: None,
            });
        }
    }

    /// The rise a sentence said close reaches: this person's quietest
    /// accepted call from the seat less `UNDER_QUIETEST_DB`, as their bar is
    /// made, so it is relative to this room's quiet at this hour; with no
    /// call accepted, [`SENTENCE_NO_CALL_DB`]; never over the near rule's bar
    /// (`crate::attention::near_rise_db`, 18 dB unless calibrated), and never
    /// under [`SENTENCE_LOWEST_DB`]. People farther off rose 9.8 to 15.1 dB
    /// in a quiet room, under a quiet room's bar of 18 dB and under the
    /// calls' own less 3 dB.
    fn sentence_bar(&self) -> f32 {
        let bar = crate::attention::near_rise_db();
        self.desired
            .near_call_tries
            .iter()
            .map(|done| done.rise_db)
            .reduce(f32::min)
            .map_or(SENTENCE_NO_CALL_DB.min(bar), |quietest| {
                (quietest - lamp_near_call::UNDER_QUIETEST_DB)
                    .min(bar)
                    .max(SENTENCE_LOWEST_DB)
            })
    }

    /// How many words came back for the line, never the words. Taken once,
    /// while its try is open.
    pub(crate) fn sentence_words(&mut self, words: usize) {
        if self
            .near
            .listening
            .as_ref()
            .is_some_and(|listening| listening.sentence)
            && let Some(line) = self.near.line.as_mut()
            && line.words.is_none()
        {
            line.words = Some(words);
        }
    }

    /// Judge the sentence try once a line's words are in, or once the
    /// window and the words' wait have passed.
    fn sentence_judge(&mut self, now_us: u64) {
        let Some(listening) = self.near.listening.as_ref() else {
            return;
        };
        // A line whose words came back none ("okay", a hum, the room) is not
        // the sentence: the window stays open for one with words.
        let worded = self
            .near
            .line
            .is_some_and(|line| line.words.is_some_and(|words| words > 0));
        if !worded && now_us < listening.ended_us + SENTENCE_WINDOW_US + WORDS_WAIT_US {
            return;
        }
        let listening = self.near.listening.take().expect("open");
        let line = self.near.line.take();
        if listening.gapped && line.is_none() {
            self.near.seen.clear();
            self.give_prompt_back(true, listening.prompt, GAPPED, now_us);
            return;
        }
        if line.is_some() {
            self.mark_tried(Step::HowYouSound);
        }
        self.near.seen.clear();
        let bar = self.sentence_bar();
        let close = |line: &Line| line.rise_db.is_some_and(|rise| rise >= bar);
        let short = match line {
            None => Some(Short::Level),
            Some(line) => {
                let words = line.words.unwrap_or(0) as u64;
                if words == 0 {
                    Some(Short::Coverage)
                } else if !close(&line) {
                    Some(Short::Level)
                } else if !words_cover(words, line.speech_ms) {
                    Some(Short::Coverage)
                } else {
                    None
                }
            }
        };
        self.note_try(json!({"kind":"onboarding_sentence_try",
            "prompt":listening.prompt,"accepted":short.is_none(),
            "short":short.map(Short::name),"words":line.and_then(|line| line.words),
            "speech_ms":line.map(|line| line.speech_ms),
            "rise_db":line.and_then(|line| line.rise_db),"bar_db":bar,
            "said_close":line.as_ref().map(close),"at_us":now_us}));
        let outcome = match short {
            None => Outcome::Done,
            Some(short) if self.desired.sentence_prompts < SENTENCE_PROMPTS => {
                self.near.short = Some(short);
                self.near.retry_after_us = now_us.saturating_add(1_000_000);
                return;
            }
            Some(_) => Outcome::Failed,
        };
        self.sentence_finished(outcome, now_us);
    }

    fn sentence_finished(&mut self, outcome: Outcome, now_us: u64) {
        // Nothing heard in either part, call or sentence: later (#3996).
        // A call the name part took, kept from before a restart, counts.
        let called = self.near.named == Some(Outcome::Done);
        let outcome = if outcome == Outcome::Failed && !called && !self.was_tried(Step::HowYouSound)
        {
            Outcome::Later
        } else {
            outcome
        };
        self.finish(Step::HowYouSound, outcome, None, now_us);
        self.owed = Some(match outcome {
            Outcome::Done => self.definition.words.sentence_done.clone(),
            Outcome::Later => self.later_line(Step::HowYouSound),
            _ => self.definition.words.sentence_failed.clone(),
        });
        // The call wasn't learned: said after the sentence's line, unless
        // the step is left for later.
        if !called && outcome != Outcome::Later {
            self.owed_after = Some(self.definition.words.near_failed.clone());
        }
    }

    /// Judge the try being listened for, once its evidence is all in. Pure
    /// computation on bounded buffers; never waits for storage.
    pub(super) fn near_judge(&mut self, now_us: u64) {
        if self.near.v2 {
            let due = self.near.listening.as_ref().is_some_and(|window| {
                now_us
                    >= window.ended_us.saturating_add(
                        COLLECT_MS * 1_000
                            + DELIVERY_GRACE_US
                            + if self.near.awaited.is_some() {
                                TEXT_WAIT_US
                            } else {
                                0
                            },
                    )
            });
            if due {
                let window = self.near.listening.take().expect("due");
                self.near.awaited = None;
                self.near.seen.clear();
                self.near.spoiled = None;
                self.near.last = Some(false);
                self.near.answers = true;
                self.note_try(json!({"kind":"onboarding_near_try","prompt":window.prompt,
                    "accepted":false,"completed_window":true,"why":"no current strict product call",
                    "rise_db":null,"score":null,"at_us":now_us}));
            }
            return;
        }
        if self
            .near
            .listening
            .as_ref()
            .is_some_and(|listening| listening.sentence)
        {
            self.sentence_judge(now_us);
            return;
        }
        // Judged as soon as a sure call (SCORE or more) is heard: once its
        // rise window is in (a call begun over the prompt's end, from that
        // end). With none heard surely, at the window's end and the rise
        // window after it: a weaker hearing may still count by its words,
        // and its line's End, which says they are on their way, can come
        // after its rise window. A call's line still waiting for its words
        // holds the judgement until they come, never past the window, the
        // rise window and TEXT_WAIT_US.
        let awaited = self.near.awaited.is_some();
        let due = self.near.listening.as_ref().is_some_and(|listening| {
            if awaited {
                return now_us
                    >= listening.ended_us + COLLECT_MS * 1_000 + DELIVERY_GRACE_US + TEXT_WAIT_US;
            }
            let after_ms = self
                .near
                .seen
                .iter()
                .filter_map(|seen| match seen {
                    Seen::Hearing(hearing, _)
                        if hearing.score >= SCORE && !own_hearing(hearing, listening.ended_ms) =>
                    {
                        Some(hearing.began_ms)
                    }
                    _ => None,
                })
                .filter(|began| *began <= listening.ended_ms + WINDOW_MS)
                .max()
                .map_or(COLLECT_MS, |began| began - listening.ended_ms + RISE_MS);
            // Nothing heard yet, by the detector or in words: its word may
            // come late (lamp-0c89, 9 Dec 14:20: "heard at 0.91" in the very
            // second the try was judged unheard), so it is waited for
            // [`HIT_LATE_MS`] more.
            let nothing_yet = !self.near.seen.iter().any(|seen| match seen {
                Seen::Hearing(hearing, _) => !own_hearing(hearing, listening.ended_ms),
                Seen::Said(_) => true,
                _ => false,
            });
            // Not for a prompt said with a gap (given back with nothing
            // heard) nor a line the slow provider answered.
            let late = if nothing_yet && !listening.gapped && !self.near.slow {
                HIT_LATE_MS
            } else {
                0
            };
            now_us >= listening.ended_us + (after_ms + late) * 1_000 + DELIVERY_GRACE_US
        });
        if !due {
            return;
        }
        let listening = self.near.listening.take().expect("due");
        self.near.awaited = None;
        self.near.answers = true;
        let from_end = |ms: u64| ms as i64 - listening.ended_ms as i64;
        // Every name heard, as (ms from the prompt's end, score), for the
        // try's record and journal line.
        let heard: Vec<(i64, f32)> = self
            .near
            .seen
            .iter()
            .filter_map(|seen| match seen {
                Seen::Hearing(hearing, _) => Some((from_end(hearing.began_ms), hearing.score)),
                _ => None,
            })
            .collect();
        // Every line heard as the name alone, as ms from the prompt's end.
        let said: Vec<i64> = self
            .near
            .seen
            .iter()
            .filter_map(|seen| match seen {
                Seen::Said(line) => Some(from_end(line.began_ms)),
                _ => None,
            })
            .collect();
        // The lamp's own name heard over or just after its prompt
        // ([`ECHO_TAIL_MS`]): no call, and no gap of the person's.
        let own_heard = self.near.seen.iter().any(|seen| {
            matches!(seen, Seen::Hearing(hearing, _) if own_hearing(hearing, listening.ended_ms))
        });
        let calls_heard = heard
            .iter()
            .any(|(after_ms, _)| *after_ms >= ECHO_TAIL_MS as i64);
        // A line begun over the prompt's last word ([`OVER_PROMPT_MS`]); a
        // detector's hearing there is the lamp's own ([`ECHO_TAIL_MS`]).
        let early = self.near.seen.iter().any(|seen| match seen {
            // Its words came after the prompt, so only its start says it
            // was over the last word.
            Seen::Said(line) => {
                line.began_ms < listening.ended_ms
                    && line.began_ms + OVER_PROMPT_MS >= listening.ended_ms
            }
            _ => false,
        });
        // A call caught only as text is a try too (#3923; Seventh's P3 3 on
        // #4192).
        if calls_heard || !said.is_empty() {
            self.mark_tried(Step::HowYouSound);
        }
        let (mut hearings, said_lines, levels, mut spoke, spoiled) = self.near.take_evidence();
        hearings.retain(|hearing| !own_hearing(hearing, listening.ended_ms));
        // Walk v1 (lamp-0c89, 9 Dec 12:06: "Hey Lamp" heard at 0.925, under
        // the busy-near rule's 0.95, with no words from speech to text,
        // three times refused): the detector's own hearing of the call is
        // the step's call, at [`STEP_CALL_SCORE`] or more.
        if !self.near.v2 {
            for hearing in &mut hearings {
                if (STEP_CALL_SCORE..SCORE).contains(&hearing.score) {
                    hearing.score = SCORE;
                }
            }
        }
        if listening.gapped && !own_heard && !calls_heard && said.is_empty() {
            self.give_prompt_back(false, listening.prompt, GAPPED, now_us);
            return;
        }
        // The prompt itself: the lamp spoke until its end.
        spoke.push(Spoke {
            began_ms: listening.ended_ms.saturating_sub(1),
            ended_ms: Some(listening.ended_ms),
        });
        let expected_ms = listening.ended_ms + now_us.saturating_sub(listening.ended_us) / 1_000;
        let slow = std::mem::take(&mut self.near.slow);
        // Whether the call was heard surely and refused only for what the
        // person can't help (#5563, `MOST_HEARD_ASKS`).
        let mut heard_refused = false;
        let mut miss = super::walk_v2::Miss::Other;
        // The refusal's word for the app, and a missing level's counts.
        let mut slug = "";
        let mut levels_seen = None;
        let judged = if (self.unix_clock)().abs_diff(expected_ms) > CLOCK_SLACK_MS {
            slug = "clock_jumped";
            Err("the clock jumped".to_owned())
        } else if let Some(why) = spoiled {
            slug = "evidence_spoiled";
            Err(why.to_owned())
        } else if early && !slow {
            self.near.heard_refused = self.near.heard_refused.saturating_add(1);
            self.near.last = Some(false);
            self.near.miss = Some(super::walk_v2::Miss::Over);
            self.near.missed = self.near.missed.saturating_add(1);
            self.near.why = Some("answered_early");
            let again = self.offer_again(false, listening.prompt);
            self.note_try(json!({"kind":"onboarding_near_try",
                "prompt":listening.prompt,"accepted":false,"why":"answered_early",
                "offered_again":again,"heard":heard,"said":said,"at_us":now_us}));
            return;
        } else {
            near_try_with_said(listening.ended_ms, &hearings, &said_lines, &levels, &spoke).map_err(
                |why| {
                    heard_refused = matches!(
                        why,
                        Rejected::TwoHearings | Rejected::LampSpoke | Rejected::NoLevel(_)
                    );
                    miss = super::walk_v2::Miss::of(&why);
                    slug = why.slug();
                    if let Rejected::NoLevel(seen) = why {
                        levels_seen = Some(seen);
                    }
                    why.to_string()
                },
            )
        };
        // The chat's down line answered a line in this window (#5563): a
        // refusal is the provider's, never a miss of the person's. Its
        // prompt is given back, as one never said, under `MOST_UNSAID`.
        if slow && judged.is_err() {
            self.give_prompt_back(false, listening.prompt, SLOW, now_us);
            return;
        }
        if heard_refused {
            self.near.heard_refused = self.near.heard_refused.saturating_add(1);
        }
        // When the lamp spoke, as ms from the prompt's end (none: still).
        let spoke: Vec<(i64, Option<i64>)> = spoke
            .iter()
            .map(|span| (from_end(span.began_ms), span.ended_ms.map(from_end)))
            .collect();
        self.near.last = Some(judged.is_ok());
        if judged.is_err() {
            self.near.miss = Some(miss);
            self.near.missed = self.near.missed.saturating_add(1);
            self.near.why = Some(slug).filter(|slug| !slug.is_empty());
        }
        match judged {
            Ok(done) => {
                self.desired.near_call_tries.push(done);
                // Each call counted is told to the app (#8871 phase 2):
                // a new `at` with the count.
                if self.near.v2 {
                    self.asked_told = Some((Step::HowYouSound, super::unix_ms()));
                }
                self.save();
                self.note_try(
                    json!({"kind":"onboarding_near_try","prompt":listening.prompt,
                    "accepted":true,"rise_db":done.rise_db,"score":done.score,
                    "heard_by":done.heard_by.name(),"heard":heard,"said":said,"at_us":now_us}),
                );
            }
            Err(why) => {
                let mut record = json!({"kind":"onboarding_near_try",
                "prompt":listening.prompt,"accepted":false,"why":why,"heard":heard,
                "said":said,"spoke":spoke,"at_us":now_us});
                // Which level was missing (lamp-0c89, 11 Dec): those in the
                // rise window, the lamp's own among them, those with no
                // quiet known, and all held.
                if let Some(seen) = levels_seen {
                    record["levels_in_window"] = json!(seen.in_window);
                    record["levels_own_voice"] = json!(seen.own_voice);
                    record["levels_no_floor"] = json!(seen.no_floor);
                    record["levels_held"] = json!(seen.held);
                }
                self.note_try(record);
            }
        }
    }

    /// One journal line for each try, accepted or refused (#3504): the
    /// session's record of it, with the reason and the numbers that decided
    /// it. Numbers only: nothing of the sound or the words.
    fn note_try(&mut self, record: serde_json::Value) {
        eprintln!("lamp-voice onboarding: how_you_sound try: {record}");
        self.records.push(record);
    }

    /// The bar's write or removal completed on the storage worker in this
    /// epoch: only now is the step's outcome recorded.
    pub(super) fn near_stored(&mut self, epoch: u64, revision: u64, now_us: u64) {
        let Some((tag, outcome)) = self.near.flight else {
            return;
        };
        if tag.epoch != epoch || tag.revision > revision {
            return;
        }
        self.near.flight = None;
        self.near.finishing = None;
        // The name part is over; the step goes on to its sentence part.
        self.near.named = Some(outcome);
        self.records.push(json!({"kind":"onboarding_near_call",
            "outcome":outcome,"at_us":now_us}));
        // A name part short of a bar says `near_failed` at the step's end,
        // after the sentence's line, so a step left `later` says only that
        // one line (Seventh's P3 2 on #4192, the Reviewer-lead's P2 on #4269).
        if self.near.three_calls {
            self.owed = (outcome == Outcome::Done).then(|| self.definition.words.near_done.clone());
        }
    }

    /// Teaching the call ended (#4080): done on one accepted call, failed
    /// otherwise, missed or none heard, after its one reminder (the lead's
    /// rule: never `later`, the walk moves on). Its line is said before the
    /// walk's done line, when this step is last.
    fn teach_finished(&mut self, now_us: u64) {
        let (outcome, line) = if self.near.named == Some(Outcome::Done) {
            (Outcome::Done, self.definition.words.near_done.clone())
        } else {
            (Outcome::Failed, self.definition.words.near_failed.clone())
        };
        self.finish(Step::HowYouSound, outcome, None, now_us);
        self.owed_after = self.owed.replace(line);
    }

    fn v2_near_finished(&mut self, outcome: Outcome, now_us: u64) {
        self.near.offer = None;
        self.near.listening = None;
        self.near.awaited = None;
        self.near.seen.clear();
        let line = if outcome == Outcome::Done {
            super::walk_v2::NEAR_DONE
        } else {
            super::walk_v2::NEAR_FALLBACK
        };
        self.finish(Step::HowYouSound, outcome, None, now_us);
        self.owed_after = self.owed.replace(super::own_line(line.to_owned()));
    }

    /// Run 22: an incomplete prompt did not ask anything. Return its
    /// reservation, retry with bounded spacing, and retain the first start
    /// across restart. Only a completed listening window spends an attempt.
    fn v2_incomplete_prompt(&mut self, prompt: u8, why: &'static str, now_us: u64) {
        let again = self.desired.near_call_prompts == prompt && prompt != 0;
        self.desired.near_call_unheard = 0;
        if again {
            self.desired.near_call_given_back = true;
            self.desired.near_call_prompts = prompt.saturating_sub(1);
            self.near.unsaid = self.near.unsaid.saturating_add(1);
            let gap = if self.near.unsaid > MOST_UNSAID {
                5_000_000
            } else {
                1_000_000
            };
            self.near.retry_after_us = now_us.saturating_add(gap);
        }
        self.save();
        self.note_try(json!({"kind":"onboarding_near_try","prompt":prompt,
            "accepted":false,"completed_window":false,"why":why,
            "offered_again":again,"at_us":now_us}));
        if !again {
            self.v2_near_finished(Outcome::Later, now_us);
        }
    }

    /// Neither missing playback nor a restart may keep Call Lamp indefinitely.
    /// A backwards wall clock makes the old opportunity unknown, never success.
    fn v2_call_expired(&mut self, now_us: u64) -> bool {
        let started_us = *self.near.v2_started_us.get_or_insert(now_us);
        let wall_ms = (self.unix_clock)();
        // Without a usable persisted clock, a restart could renew the local
        // bound indefinitely. End incomplete instead of inventing a start.
        if wall_ms == 0 {
            return true;
        }
        let started_ms = self.desired.walk_v2_call_started_unix_ms;
        if started_ms == 0 {
            self.desired.walk_v2_call_started_unix_ms = wall_ms;
            self.save();
        }
        now_us < started_us
            || now_us.saturating_sub(started_us) >= V2_LET_THROUGH_US
            || (started_ms != 0
                && (wall_ms < started_ms
                    || wall_ms.saturating_sub(started_ms) >= V2_LET_THROUGH_US / 1_000))
    }

    /// The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`, the owner,
    /// 11 Dec): "how you sound" says nothing and listens for nothing. Told
    /// the app as asked, it ends done [`TOLD_ASKED_US`] later, so the app
    /// sees `asked` then `done`. No near-call bar is written: the call's
    /// bar stays what it was. How to call the lamp is said once, at the end
    /// of the walk's closing (`app_leads::CALL_GUIDE`).
    fn near_told_only(&mut self, now_us: u64) {
        self.near.offer = None;
        self.near.listening = None;
        self.near.awaited = None;
        self.near.seen.clear();
        let Some(told_us) = self.near.told_asked_us else {
            self.near.told_asked_us = Some(now_us);
            self.asked_told = Some((Step::HowYouSound, (self.unix_clock)()));
            self.records.push(json!({"kind":"onboarding_step",
                "step":Step::HowYouSound.name(),"state":"told_only","at_us":now_us}));
            return;
        };
        if now_us.saturating_sub(told_us) >= TOLD_ASKED_US {
            self.near.told_asked_us = None;
            self.desired.call_told_only = true;
            self.finish(Step::HowYouSound, Outcome::Done, None, now_us);
        }
    }

    /// The step being led, with storage idle.
    pub(super) fn near_tick(&mut self, now_us: u64, quiet_us: u64, can_speak: bool, present: bool) {
        // Led from the app, nobody needs to be there: nothing is said.
        if self.app.on {
            self.near_told_only(now_us);
            return;
        }
        if self
            .seen_us
            .is_some_and(|seen| now_us.saturating_sub(seen) >= GONE_US)
        {
            if self.near.offer.is_some() || self.near.listening.is_some() {
                self.records
                    .push(json!({"kind":"onboarding_stopped","why":"nobody_there",
                    "step":Step::HowYouSound.name(),"at_us":now_us}));
            }
            self.invalidate_near();
            self.drop_led();
            return;
        }
        if self.near.v2 && !self.desired.walk_v2_call_accepted && self.v2_call_expired(now_us) {
            if self.storage_idle() {
                self.note_try(json!({"kind":"onboarding_near_try","accepted":false,
                    "completed_window":false,"why":"three minute opportunity ended","at_us":now_us}));
                self.v2_near_finished(Outcome::Later, now_us);
            }
            return;
        }
        if self.near.v2 && !self.near.available {
            return;
        }
        if self.near.flight.is_some() || self.near.listening.is_some() {
            return;
        }
        if self.near.v2 {
            // Only the matching committed progress can complete the exercise.
            // No path in v2 submits a near-call bar write or removal.
            if !self.storage_idle() {
                return;
            }
            if self.desired.walk_v2_call_accepted {
                if self.committed.walk_v2_call_accepted {
                    self.v2_near_finished(Outcome::Done, now_us);
                }
                return;
            }
            if self.near.offer.is_none() && self.desired.near_call_prompts >= V2_PROMPTS {
                self.v2_near_finished(Outcome::Later, now_us);
                return;
            }
        }
        let sentence = !self.near.v2 && self.near.named.is_some();
        let prompts = *self.prompts(sentence);
        if sentence && !self.near.three_calls {
            self.teach_finished(now_us);
            return;
        }
        if self.near.v2 && now_us < self.near.retry_after_us {
            return;
        }
        let v2 = self.near.v2;
        let again = |prompts: u8, accepted: usize, three: bool| {
            if three {
                asks_again(usize::from(prompts), accepted)
            } else {
                accepted == 0 && prompts < TEACH_PROMPTS
            }
        };
        if sentence {
            // Every sentence prompt was used, its try never judged (a new
            // voice cycle): failed.
            if self.near.offer.is_none() && prompts >= SENTENCE_PROMPTS {
                self.sentence_finished(Outcome::Failed, now_us);
                return;
            }
        } else if !v2
            && self.near.offer.is_none()
            && self.near.finishing.is_none()
            && (!again(
                prompts,
                self.desired.near_call_tries.len(),
                self.near.three_calls,
            ) || self.near.heard_refused > MOST_HEARD_ASKS)
        {
            let at_unix_s = (self.unix_clock)() / 1_000;
            self.near.finishing = Some(Calibrated::of(
                self.desired.near_call_tries.clone(),
                at_unix_s,
            ));
        }
        if let Some(calibrated) = self.near.finishing.clone().filter(|_| !v2) {
            // Teaching, one accepted call is done; no bar is kept, so the
            // near rule keeps its default (#4080).
            let called = !self.near.three_calls && !self.desired.near_call_tries.is_empty();
            let outcome = if calibrated.is_some() || called {
                Outcome::Done
            } else {
                Outcome::Failed
            };
            match self.storage.near_call(calibrated) {
                Ok(storage::Submit::Queued(tag)) => {
                    self.near.flight = Some((tag, outcome));
                    self.storage_busy = true;
                }
                Ok(storage::Submit::Busy) => self.storage_busy = true,
                Ok(storage::Submit::Closed) => self.storage_failed("storage is closed"),
                Err(error) => self.storage_failed(error),
            }
            return;
        }
        if self.near.generation == 0 {
            let Ok(generation) = fresh_token() else {
                return;
            };
            self.near.generation = generation;
        }
        let quiet = if self.near.answers {
            ANSWER_QUIET_US
        } else {
            START_QUIET_US
        };
        let ready = can_speak && present && quiet_us >= quiet;
        if let Some(offer) = self.near.offer.as_mut() {
            if !offer.persisted {
                let committed = if offer.sentence {
                    self.committed.sentence_prompts
                } else {
                    self.committed.near_call_prompts
                };
                if committed >= offer.prompt {
                    offer.persisted = true;
                } else {
                    let (part, prompt) = (offer.sentence, offer.prompt);
                    *self.prompts(part) = prompt;
                    *self.unheard(part) = prompt;
                    self.save();
                    return;
                }
            }
            offer.ready = ready && !offer.claimed;
            if offer.bound.is_none()
                && now_us.saturating_sub(offer.offered_us) >= STEP_GIVE_UP_US
                && quiet_us >= TIMED_OUT_QUIET_US
            {
                let token = offer.token;
                self.near_invitation_refused(token, now_us);
            }
            return;
        }
        if !ready || now_us < self.near.retry_after_us {
            return;
        }
        let Ok(token) = fresh_token() else {
            return;
        };
        let prompt = prompts.saturating_add(1);
        debug_assert!(sentence || usize::from(prompt) <= MOST_PROMPTS);
        self.near.offer = Some(Offer {
            token,
            sentence,
            prompt,
            ready: true,
            claimed: false,
            persisted: false,
            offered_us: now_us,
            bound: None,
        });
        // Its budget is committed before the invitation is published, marked
        // unheard until its first audio plays (#3754): a voice stopped before
        // then gives it back as it starts again (`Progress::give_unheard_back`).
        *self.prompts(sentence) = prompt;
        *self.unheard(sentence) = prompt;
        self.save();
        if let Some(led) = self.led.as_mut() {
            led.asked_us = Some(now_us);
        }
        self.records.push(
            json!({"kind":"onboarding_step","step":Step::HowYouSound.name(),
            "state":"offered","part":if sentence { "sentence" } else { "name" },
            "prompt":prompt,"at_us":now_us}),
        );
    }
}

/// When a hearing's call began, for holding the reply in a try whose prompt
/// ended at `ended_ms`: its own start, or the prompt's end for a name begun
/// at most [`OVER_PROMPT_MS`] before it that ended after it (its final
/// hearing, sent at `heard_ms`, came after the end). None for one begun
/// earlier. A name begun before the end is never measured: the prompt is
/// offered again (`near_judge`).
/// A hearing begun before the prompt's end plus [`ECHO_TAIL_MS`]: the
/// lamp's own voice.
fn own_hearing(hearing: &Hearing, ended_ms: u64) -> bool {
    hearing.began_ms < ended_ms.saturating_add(ECHO_TAIL_MS)
}

fn call_began_ms(hearing: &Hearing, heard_ms: u64, ended_ms: u64) -> Option<u64> {
    if hearing.began_ms >= ended_ms {
        Some(hearing.began_ms)
    } else if hearing.began_ms + OVER_PROMPT_MS >= ended_ms && heard_ms > ended_ms {
        Some(ended_ms)
    } else {
        None
    }
}

/// Persisted tries are numbers someone could have edited: each must be one
/// `near_try` could have accepted, heard by the detector at its bar or by
/// speech to text with no score (`Try::heard_surely`).
pub(super) fn valid_try(done: &Try) -> bool {
    done.rise_db.is_finite()
        && (0.0..=-lamp_msgs::EARS_SILENCE_DB).contains(&done.rise_db)
        && done.heard_surely()
}
