//! A reply that says a light, volume or Schedule action was done, with no
//! call of that kind in its turn, is never said as it is
//! (#5215; always on, its switch removed).
//!
//! On lamp-52e6 at build 9928 (4 Nov 09:38) "Lamp, set a timer to one
//! minute." was heard right, no chat round called anything, and the lamp
//! said "Timer set. It rings at 9:39 am.": no timer existed. In an earlier
//! run 4 of 14 light and volume asks got "Louder." (twice), "Brighter." or
//! "Cooler." and no call, so nothing changed. The model copies the acting
//! part's own lines, kept in the thread as the lamp's words.
//!
//! The test is strict, never a phrase list: the reply, its case, spaces and
//! curly apostrophes aside, is or opens with one of the acting part's own
//! lines, followed by its end or a sentence mark ('.', '!', ',', ';', ':',
//! a dash), and never a '?':
//! - the executive's lines after a light or volume call ([`SAID_LINES`],
//!   `lamp_actions::SAID_LINES`). Not its line for a colour made ("My light
//!   is blue now."): with `LAMP_LIGHT_TOLD` it is also how a turn answers
//!   "what colour is the light?", and kept colour calls carry their colour
//!   since #5101 (the first builder's review of #5215);
//! - the Schedule's set lines as the second route says them
//!   (`second_provider::timer_line`): "Timer set." and "I'll remind you at
//!   H:MM am." (or pm). The second is also an answer to "when will you
//!   remind me?", so a `list_reminders` call in the turn makes it stand
//!   ([`Claim::ReminderTime`]); "Timer set." needs a set.
//!
//! - a reminder snoozed ([`SNOOZED`], C68: on lamp-06c1 at 11450, 11 Nov
//!   01:30, "snooze it" got only `list_reminders` and "Snoozing it for five
//!   minutes. Nothing is due right now, so there's nothing to snooze."):
//!   "Snoozing it …", "Snoozed.", "I've snoozed it …", bare or after a
//!   lead-in such as "Okay,", never a sentence ending in '?'. Only a
//!   `snooze_reminder` makes it ([`Claim::Snoozed`]).
//! - a light, volume or timer change promised for now ([`PROMISED`], 12104's
//!   core w2: on lamp-52e6, 12 Nov, "I'll warm it up a touch." with
//!   `calls=none`): "I'll", "I will" or "Let me" with the change, closing at
//!   the sentence's end bare or after "now", "a touch", "a bit", "a little"
//!   or "for you". An offer, a condition, a question, "I'll tell you when
//!   …" and "I'll remember that." are none. "It" or "that" turned off or
//!   down may be an alarm, so a `cancel_reminder` or `snooze_reminder`
//!   backs it too, never a set ([`Claim::OffOrDown`]).
//! - the unplug's own acts in the model's words ([`UNPLUGGED`], #6457: on
//!   lamp-52e6 at 12200, 12 Nov, "No." to the turn-off ask got a `use_skill`
//!   that ran no skill and "Staying on, then — standing back up.", and
//!   "Yes." got `calls=none` and "Still preparing — give it a moment, it
//!   isn't confirmed safe to unplug yet."): folding or preparing to fold,
//!   staying on or standing up, turning off, and "safe to unplug", bare or
//!   after a lead-in, closing at the sentence's end, never on a '?'. Only an
//!   outcome backs it ([`Claim::Unplug`], [`unplug_in`]): a
//!   `prepare_to_unplug` or `stay_plugged_in` call, by its name or through
//!   `use_skill` naming it ([`unplug_tool`]), whose answer is no error.
//!   Words beside a stay that ran are not said, as the skill says its own
//!   stay line ([`stayed_in`]); "safe to unplug" no call backs
//!   ([`Claim::UnplugReady`]): a fold begun is not a fold confirmed. While
//!   the skill's turn-off ask is open (the lamp's last line is
//!   `language::UNPLUG_ASK_OFF`, [`asked_to_turn_off`]) such words are
//!   dropped, with no ask again and no [`NOT_DONE_LINE`]: the skill says its
//!   own exact line for that answer.
//!
//! Such a claim stands when its turn made a call of its kind
//! ([`Claim::made_by`]); otherwise it is held, the model is asked once more
//! with [`NOTE`], and a second claim with no call is said as
//! [`NOT_DONE_LINE`]. Anything else, an answer to a question included, is
//! untouched.
//!
//! **A schedule change claimed beside a held schedule call is never said**
//! (Fifth's gate on lamp-52e6 at 16714, 29 Nov 07:01: the hearing rule held
//! the `set_timer` of "Actually, make it ten." after its cancel ran, and the
//! lamp said "I swapped the five-minute timer for ten." with no timer left).
//! A schedule call the hearing rule holds ends its request, so no round
//! after it is asked (`second_provider`, #9003); a claim a schedule call
//! could make ([`Claim::of_the_schedule`]) said in that call's own round
//! waits for the round's calls, said once they ran and back it, never when
//! one stays held (Reviewer-three's HOLD on #9003).
//!
//! **Worded claims** (beside the check above, always on, #5215's open
//! shape): the model also words claims its own way, which the
//! strict test lets through. On 10441 (5 Nov 04:24) "Hey Lamp, keep the
//! light on until ten." got `calls=none` and "I've kept the light on until
//! ten.", and nothing held it: claimed-not-done stayed at 1. Now a reply that opens (bare or after a lead-in such as "Okay,") with
//! one of [`WORDED`]'s short word runs is a claim too, held and judged the
//! same way. Each run is tied to one family with a call behind it: a timer,
//! reminder or alarm set ("I've set a timer …", "Timer set for one minute")
//! or changed ("I swapped the five-minute timer for ten."), the light or
//! volume changed ("I've turned the volume up.", "Okay,
//! louder."), or the light kept on or off until a time
//! ([`Claim::LightKept`]; "for" only with a time after it). GO-159
//! (lamp-52e6, 11091) found the kept light's claim still said 7 of 8 times
//! in shapes the runs missed, so it is also the light said as "it" ("I'll
//! keep it on until ten.", "I'll leave it on until ten."), "keeping" said
//! bare and closing at its time ("Got it, keeping the light on until
//! ten."), and the state told as a reply with a time after "until", "till"
//! or "for" ("The light is on until ten.", "Your light will be on until 10
//! pm.", "The light's staying on until ten.", "It'll stay on until ten.",
//! and with no "the", "my" or "your": "Light stays on until 10 pm.",
//! "Light's on until ten." (#5215 claim #1)), and the hold said as never
//! going out before its hour ("The light will stay on and won't go out by
//! itself before ten."); these runs alone may also open after a greeting
//! ([`GREETINGS`]: "Hello. The light will stay on until ten.", GO-159 on a
//! lamp, 14 Nov, 12958, said beside only a `keep_rule`):
//! "It stays on until you say otherwise.", "Keeping it on until ten would
//! waste power." and "It's on until ten." (whose "it" may be anything) are
//! none. Numeric clock and decimal punctuation stays inside the time for
//! all worded runs; a trailing numeric mark waits for lookahead or model
//! completion. Limit extraction still reads the separate numeric parts.
//! Ordinary end slots defer a comma or other non-sentence mark to the
//! sentence's end, so "Okay, louder, right?" is none. Bare keeping/leaving
//! and duration-state replies additionally close at the time and optional
//! unit: "It stays on for ten minutes after a tap." is an explanation.
//! State replies with "until" or "till" close the same way at the clock
//! and an optional "am", "pm", "tonight" or "o'clock": "It stays on until
//! ten on weeknights." is an explanation too.
//! After a comma these narrow runs allow only "as you asked", "as
//! requested" or "as asked", followed by an end slot that still rejects a
//! question.
//! A colour said ("My light is blue now.") is still no claim, nor is any
//! sentence the run opens that ends in a '?'. Beside any call a worded
//! claim stands, so work
//! another tool did stands ("I've added a reminder to your calendar."
//! beside `service_write`), unless it says a limit: a clock after "until",
//! "till" or "at", or a length after "for" or "in" ([`worded_limit`]). A
//! claimed time the call can't hold counts as unbacked (the first builder's
//! ruling on #5215): on lamp-52e6 "keep the light on until ten." got a
//! `keep_rule`, which holds always, and "I'll keep my light on until ten.".
//! Such a claim stands only beside a call of its kind that carried the
//! limit (a `seconds`, or a `time`, `from` or `to`; for a timer or reminder
//! claim, a clock beside `set_timer` or `snooze_reminder`, whose ring is a
//! length from now, never a kept light's; a reminder's time beside
//! `list_reminders` only on a line worded as a question,
//! [`worded_as_a_question`]; [`stands`]); held beside other calls,
//! the next round is told [`LIMIT_NOTE`]. A kept light's claim
//! ([`Claim::LightKept`]), whose every run says a limit, is never carried:
//! no call keeps the light until a time, so it is held beside any call,
//! whatever follows its hour ("until ten and then dim."). A known gap: "can
//! you", "could you" or "would you remind me at ten" and "remind me at
//! ten?" are worded as questions, so a set claim beside only
//! `list_reminders` stands. Only the reply's first limit is
//! judged, and while the reply streams only one said by its first
//! sentence's end: a later one is not checked. The worded runs never judge a
//! line the person asked as a question ([`asked_as_a_question`]), whose
//! reply may tell a true state ("The light stays on until ten."); the
//! strict lines judge every turn (the first builder's read of #5588).
//!
//! **Forgets said done** (C88, B-G23, with [`ENVIRONMENT`] alone): on a
//! line that asks to forget (`remember::asks_to_forget`), a reply whose
//! first sentence says something was forgotten ([`forget_claim`]: "I've
//! forgotten the thing about your umbrella.", "Okay, forgotten.") is a
//! claim too ([`Claim::Forgot`]), held and judged the same way. It stands
//! only when a forget ran in the turn and removed something ([`forgot_in`]:
//! a memory forget whose outcome says `forgotten`, `everything` or its face
//! forgotten, a face's forget its `ok` with no `error`, a rule's its
//! `forgotten`). On lamp-06c1 (10 Nov,
//! build 11091, request 30) "Lamp, forget that." with the face still was
//! answered "I've forgotten the thing about your umbrella." with
//! `calls=none`: `forget` was offered, the model never called it, and the
//! umbrella stayed kept. Asked again ([`FORGET_NOTE`]), the model calls
//! `forget`, whose own answer says what to tell them (a one-face line's: "I'll
//! forget that when I can see you say it."); a second claim is said as
//! [`NOT_DONE_LINE`]. Only the first sentence that says more than a lead
//! ("Okay.") is judged: a forget said done in a later one is a known gap.
//!
//! **A made skill's change said done** (#7683, [`SKILL_ENVIRONMENT`] with
//! [`ENVIRONMENT`] and a voice make): on lamp-9adf (18 Nov 14:38, request
//! 72) "Lamp, remove planet fact." was answered "planet fact" with
//! `calls=none`, and "Yes." (request 73) "planet fact is removed." with
//! `calls=none`: nothing was asked, nothing removed, and the skill stayed on
//! the lamp. The history showed every earlier remove as words alone, the
//! lamp's question and its result, since a `make_skill` call was never kept
//! (`second_provider::kept_made` keeps it now). The test is structure,
//! never a word list for meaning ([`skill_claim`]): the reply opens, bare or
//! after a lead-in ([`LEAD_INS`]), with the name of a skill the person made
//! (`made.json`, read as the turn begins; for off and on a name of two words
//! or more: "music" is a common noun) and then one of the lamp's own result
//! words for it ([`SKILL_REMOVED`]: "X is removed."; [`SKILL_OFF`]: "X is
//! off."; [`SKILL_ON`]: "X is on again.", "X is on now.", "X is on."), or
//! with a clash's "I removed X", closing at its sentence's end, never a
//! '?', after a "Done" opening too. A put-on is that skill's own: a make's
//! or a clash's `made` with `on`, and a code make's yes names it so.
//! "Planet fact is
//! still there." and "Is planet fact removed?" are none, and a skill gone
//! from `made.json` is never named here. On a line the person asked as a
//! question ([`asked_as_a_question`]) only the removed forms are judged.
//! Each claim is bound to its own skill and kind ([`skill_stands`]): a
//! removal stands only beside a `make_skill` that removed that very skill
//! in the turn (never a remove that only asked its question); off or on
//! only when it is that skill's true state, as the turn began (lamp-skills'
//! `off` file and `made.json`'s `on`) and after this turn's own turns of
//! it, so a true state is never held. Held, the model is told
//! [`SKILL_NOTE`] once; a second claim is said as [`NOT_DONE_LINE`].

/// The check's old switch, read nowhere now: the check is always on, as
/// the product ran it. Kept only while `process.rs` still names it in its
/// pass list.
pub const ENVIRONMENT: &str = "LAMP_ACTION_CLAIM_CHECKED";

/// The check is always on (the product's value; its switch is removed).
pub fn on() -> bool {
    true
}

/// The worded claims' old switch, read nowhere now: always on, as the
/// product ran them. Kept only while `process.rs` still names it.
pub const WORDED_ENVIRONMENT: &str = "LAMP_ACTION_CLAIM_WORDED";

/// The worded claims are always on (the product's value; switch removed).
pub fn worded_on() -> bool {
    true
}

/// The removed switch for a light act told as under way ([`doing_claim`],
/// #7285), always on since 11 Dec 2026 (the owner: features ship on). Kept
/// only as the name `process`'s pass list still gives the second worker;
/// nothing reads it.
pub const DOING_ENVIRONMENT: &str = "LAMP_ACTION_CLAIM_DOING";

/// Whether a light act told as under way is checked: always, beside
/// [`ENVIRONMENT`] (the second worker's reader, kept returning true).
pub fn doing_on() -> bool {
    true
}

/// Where the second worker reads the switch for a made skill said removed,
/// off or on ([`skill_claim`], #7683). `on` only, off by default, and it
/// does nothing without a voice make (`LAMP_MAKE_SKILL`).
pub const SKILL_ENVIRONMENT: &str = "LAMP_SKILL_CLAIM_CHECKED";

/// Whether [`SKILL_ENVIRONMENT`] is on in this process's environment.
pub fn skill_on() -> bool {
    std::env::var(SKILL_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// The removed switch for a wellbeing nudge said stopped, snoozed or turned
/// off with no call that did it ([`nudge_claim`], #7878), always on since
/// 11 Dec 2026. Kept only as the name `process`'s pass list still gives the
/// second worker; nothing reads it.
pub const NUDGE_ENVIRONMENT: &str = "LAMP_NUDGE_CLAIM_CHECKED";

/// Whether a wellbeing nudge said stopped with no call is checked: always,
/// beside [`ENVIRONMENT`] (the second worker's reader, kept returning true).
pub fn nudge_on() -> bool {
    true
}

/// The one function the core wellbeing skills stop by, as their `[stop]`
/// names it (`skills/sip-of-water/skill.toml` and its kin: snooze until
/// tomorrow morning, off until asked again, or on again).
pub const NUDGE_TOOL: &str = "wellbeing_nudges";

/// The executive's own lines after a light or volume call
/// (`lamp_actions::short_say` and `already_say`): a test holds this equal
/// to `lamp_actions::SAID_LINES` (the voice links lamp-actions only in its
/// tests).
pub const SAID_LINES: [&str; 14] = [
    "Brighter.",
    "Dimmer.",
    "Warmer.",
    "Cooler.",
    "Louder.",
    "Quieter.",
    "Done.",
    "I'm already as bright as I go.",
    "I'm already as dim as I go.",
    "I'm already as warm as I go.",
    "I'm already as cool as I go.",
    "I'm already as loud as I go.",
    "I'm already as quiet as I go.",
    "It already is.",
];

/// Of [`SAID_LINES`], the two any call may end in ("Done." for calls that
/// differ, `second_provider::SHORT_DONE_TOGETHER`): any call of the turn
/// answers them.
const ANY_CALL_LINES: [&str; 2] = ["Done.", "It already is."];

/// The Schedule's set line for a timer, as `second_provider::timer_line`
/// says it, to its first sentence's end.
const TIMER_SET: &str = "Timer set.";
/// The Schedule's set line for a timer asked as a reminder
/// (`second_provider::timer_line`), up to its clock.
const REMIND_AT: &str = "I'll remind you at ";

/// What follows a claim's words for it to be one: its end, or a sentence
/// mark. Never a '?': "Brighter?" asks.
const MARKS: [char; 7] = ['.', '!', ',', ';', ':', '\u{2014}', '\u{2013}'];
/// Dashes that mark a claim's end after one space too ("Done \u{2014} it's red.").
const DASHES: [char; 3] = ['\u{2014}', '\u{2013}', '-'];

/// Told before the round asked again after a claim with no call.
pub const NOTE: &str = "(For you to know: your last reply said something was done, but no function was called in this turn, so nothing was done, and it was not said. If they asked for a change, a timer or a reminder, call its function now; the lamp says the result itself. If you cannot do it, say plainly that you didn't. If they only asked a question, answer it in words without saying that anything was done.)";

/// What the next round is told when a claim was held beside calls of
/// another kind, which did run (Thirteen's P2 on #5253): never "no function
/// was called", so the model doesn't call those again (a second timer, a
/// light made brighter twice), and only the claimed kind is asked for.
pub fn beside_calls_note(kind: Claim) -> String {
    format!(
        "(For you to know: your last reply said {} was done, but no function for it was called, so it was not done, and those words were not said. The other functions in that reply did run: do not call them again. If they asked for {}, call its function now; the lamp says the result itself. If not, or if you cannot, say plainly that it wasn't done.)",
        kind.what(),
        kind.what()
    )
}

/// What the next round is told when a worded claim said a limit no call of
/// the turn carried ([`worded_limit`], the first builder's ruling on
/// #5215): the calls that ran did run, and are not to be made again.
pub const LIMIT_NOTE: &str = "(For you to know: your last reply said something would hold until a time or for a length of time, but no function called in this turn carries that time, so it will not, and those words were not said. The functions that did run: do not call them again. If a function can do it at that time, call it now; the lamp says the result itself. If not, say plainly what was done, without that time.)";

/// Told before the round asked again after a forget said done with nothing
/// forgotten in the turn ([`Claim::Forgot`]). Never "no function was
/// called": a forget that ran and removed nothing is not to be run again.
pub const FORGET_NOTE: &str = "(For you to know: your last reply said something was forgotten, but nothing was forgotten in this turn, and those words were not said. If they asked you to forget something and forget has not run in this turn, call forget now; its answer says what to tell them. If it ran and forgot nothing, or you cannot, say plainly that it was not forgotten, as its answer told you, and never that it was.)";

/// Said when the round asked again claims again with no call.
pub const NOT_DONE_LINE: &str = "Sorry, I didn't do that. Could you ask me again?";

/// Told before the round asked again after a made skill said removed,
/// turned off or on with no `make_skill` that did it ([`Claim::SkillRemoved`],
/// [`Claim::SkillOff`], [`Claim::SkillOn`], #7683). A `make_skill` that ran (a remove's
/// question asked) is not to be called again.
pub const SKILL_NOTE: &str = "(For you to know: your last reply said a skill they made was removed, turned off or turned on, but no make_skill call in this turn did that, so nothing changed, and those words were not said. A make_skill call that already ran in this turn: do not call it again, and say what its answer told you to say. If they asked to remove a skill they made, or to turn one off or on, and make_skill has not run for it, call make_skill now with it: a remove asks them first, and the lamp says the result. If not, or if you cannot, say plainly that you haven't done it.)";

/// Told before the round asked again after a promise to act each time the
/// person says a phrase with no `make_skill` in the turn
/// ([`Claim::Standing`], #10046). Calls that ran are not to be made again.
/// Never told when a skill on the lamp starts on that phrase
/// ([`stands_made_on`] lets such a reply stand), so it never says a skill
/// that exists won't work.
pub const STANDING_NOTE: &str = "(For you to know: your last reply said the lamp will do something each time they say a phrase, but no make_skill call in this turn made a skill for it and no skill on the lamp starts on that phrase, so those words were not said. Any other function that ran in this turn: do not call it again. If they asked the lamp to do that on their phrase, call make_skill now with their ask; the lamp says the result itself. If not, answer only what they asked, without promising it.)";

/// The kind of action a reply claims.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Claim {
    /// A light or volume line ("Louder.").
    LightOrVolume,
    /// "Done." or "It already is.": any call's line.
    AnyCall,
    /// A Schedule's set line ("Timer set.").
    Schedule,
    /// "I'll remind you at H:MM am.": a set line, or what a list answers.
    ReminderTime,
    /// The light kept on or off until a time, in other words ("I've kept
    /// the light on until ten."): a light call, a Schedule set or a kept
    /// rule makes it.
    LightKept,
    /// Something said forgotten on a line that asks to forget
    /// ([`forget_claim`]): only a forget that removed something
    /// ([`forgot_in`]) makes it, never a call by its name.
    Forgot,
    /// A reminder snoozed ("Snoozing it for five minutes.", [`SNOOZED`]):
    /// only `snooze_reminder` makes it.
    Snoozed,
    /// A skill said made in `make_skill`'s own line ([`made_claim`]: "I
    /// made lamp test event: …", "I made x, and it's on."): only a
    /// `make_skill` makes it.
    Made,
    /// "I'll turn it off." or "I'll switch that down." promised
    /// ([`PROMISED`]): "it" may be the light, the volume, or an alarm or a
    /// timer, so a light or volume call, a `cancel_reminder` or a
    /// `snooze_reminder` makes it (the Reviewer-lead's P3 on #6467); a set
    /// never does.
    OffOrDown,
    /// The unplug's own acts said ([`UNPLUGGED`]: "I'm preparing to fold.",
    /// "Staying on, then — standing back up."): only a `prepare_to_unplug`
    /// or `stay_plugged_in` that ran ([`unplug_in`]) makes it, never a call
    /// by its name. Words a stay backs are not said ([`stayed_in`]): the
    /// skill says its own stay line (Twelve's P3 on #6532).
    Unplug,
    /// The lamp said safe to unplug in the model's words ("Safe to unplug
    /// me now."): no call backs it, since a `prepare_to_unplug` that ran has
    /// only begun the fold; readiness is the skill's guarded `ready` line
    /// alone (Twelve's P2 on #6532).
    UnplugReady,
    /// A skill the person made said removed in the lamp's own result words
    /// ([`skill_claim`]: "Planet fact is removed."): only a `make_skill`
    /// that removed that very skill in the turn ([`skill_stands`]) makes
    /// it, never a call by its name (#7683).
    SkillRemoved,
    /// A skill the person made said off in the lamp's own result words
    /// ([`skill_claim`]: "Planet fact is off."): it stands only when that
    /// skill is off now ([`skill_stands`], #7683).
    SkillOff,
    /// A skill the person made said on in the lamp's own result words
    /// ([`skill_claim`]: "Planet fact is on again."): it stands only when
    /// that skill is on now ([`skill_stands`], #7683).
    SkillOn,
    /// A wellbeing nudge said stopped, snoozed or turned off in the model's
    /// words ([`nudge_claim`]: "I've turned off the water nudge for
    /// today."): only a [`NUDGE_TOOL`] that ran in the turn ([`nudge_in`])
    /// makes it, never a call by its name (#7878: on lamp-06c1 at 14432, 19
    /// Nov 10:38, "stop the water nudges for today" got no call and that
    /// line, and the nudge came again).
    NudgeOff,
    /// The lamp said it will act each time the person says a phrase, in the
    /// model's own words ([`standing_claim`]: "Got it — when you say "space
    /// news," I'll tell you the latest launch."), with
    /// `LAMP_MAKE_STANDING_TOLD` (#10046): only a `make_skill` makes it, or
    /// a line asked as a question, whose reply may tell what a skill they
    /// made does ([`stands_on`]).
    Standing,
}

impl Claim {
    /// Whether a call of `name` makes this claim true.
    pub fn made_by(self, name: &str) -> bool {
        match self {
            Self::LightOrVolume => crate::tools::is_light_or_volume(name),
            Self::AnyCall => true,
            Self::Schedule => {
                matches!(
                    name,
                    "set_timer" | "set_reminder" | "repeat_reminder" | "snooze_reminder"
                ) || name == lamp_actions::schedule::MOVE
            }
            Self::ReminderTime => Self::Schedule.made_by(name) || name == "list_reminders",
            Self::LightKept => {
                Self::LightOrVolume.made_by(name)
                    || Self::Schedule.made_by(name)
                    || name == crate::rules::KEEP_RULE
            }
            // A forget makes it only by its outcome ([`forgot_in`]): a
            // refused or empty one removed nothing (Thirteen's P2-1 on #5942).
            Self::Forgot => false,
            Self::Snoozed => name == "snooze_reminder",
            Self::Made | Self::Standing => name == crate::made_skill::MAKE,
            // A set turns nothing off (Thirteen's P3 on #6481).
            Self::OffOrDown => {
                Self::LightOrVolume.made_by(name)
                    || matches!(name, "cancel_reminder" | "snooze_reminder")
            }
            // Only by its outcome ([`unplug_in`]): a `use_skill` that ran no
            // skill backs nothing (#6457, case B). A made skill's change
            // by its outcome and its skill's state ([`skill_stands`]): a
            // remove's call that only asked removed nothing (#7683).
            Self::Unplug
            | Self::UnplugReady
            | Self::SkillRemoved
            | Self::SkillOff
            | Self::SkillOn
            | Self::NudgeOff => false,
        }
    }

    /// Whether a schedule call could make this claim: a timer or a reminder
    /// set or changed, a reminder's time, a snooze, "it" turned off (which
    /// may be an alarm cancelled) and "Done.", any call's line. Said beside
    /// a schedule call the hearing rule holds, it waits for that round's
    /// calls (`second_provider`, Reviewer-three's HOLD on #9003).
    pub fn of_the_schedule(self) -> bool {
        matches!(
            self,
            Self::Schedule | Self::ReminderTime | Self::Snoozed | Self::OffOrDown | Self::AnyCall
        )
    }

    /// What it claims, in the words a note tells the model.
    pub fn what(self) -> &'static str {
        match self {
            Self::LightOrVolume => "a change to the light or the volume",
            Self::AnyCall => "an action",
            Self::Schedule => "a timer or a reminder",
            Self::ReminderTime => "a reminder",
            Self::LightKept => "keeping the light on or off until a time",
            Self::Forgot => "a forget",
            Self::Snoozed => "a reminder snoozed",
            Self::Made => "a skill made",
            Self::OffOrDown => "turning something off or down",
            Self::Unplug => "preparing to be unplugged, staying on or turning off",
            Self::UnplugReady => "the lamp made safe to unplug",
            Self::SkillRemoved => "a skill they made removed",
            Self::SkillOff => "a skill they made turned off",
            Self::SkillOn => "a skill they made turned on",
            Self::NudgeOff => "a wellbeing nudge stopped, snoozed or turned off",
            Self::Standing => "something the lamp will do each time they say a phrase",
        }
    }

    /// Its name in the journal.
    pub fn label(self) -> &'static str {
        match self {
            Self::LightOrVolume => "light or volume",
            Self::AnyCall => "done",
            Self::Schedule => "timer or reminder",
            Self::ReminderTime => "reminder time",
            Self::LightKept => "light kept",
            Self::Forgot => "forget",
            Self::Snoozed => "snooze",
            Self::Made => "made",
            Self::OffOrDown => "off or down",
            Self::Unplug => "unplug",
            Self::UnplugReady => "unplug ready",
            Self::SkillRemoved => "skill removed",
            Self::SkillOff => "skill off",
            Self::SkillOn => "skill on",
            Self::NudgeOff => "nudge off",
            Self::Standing => "standing promise",
        }
    }
}

/// `text` as the claim test reads it: lower case, straight apostrophes,
/// each run of spaces one, none before.
fn normalised(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.trim_start().chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.extend(if c == '\u{2019}' {
            '\''.to_lowercase()
        } else {
            c.to_lowercase()
        });
    }
    if space && !out.is_empty() {
        out.push(' ');
    }
    out
}

/// A line's words as [`normalised`] reads them, its closing '.' or '!' off.
fn stem(line: &str) -> String {
    normalised(line).trim_end_matches(['.', '!']).to_owned()
}

/// Whether `text` opens with `stem` and then its end or a mark: `None` while
/// more text could still decide it.
fn opens_with(text: &str, stem: &str, ended: bool) -> Option<bool> {
    match text.strip_prefix(stem) {
        Some(rest) => marked(rest, ended),
        None if !ended && stem.starts_with(text) => None,
        None => Some(false),
    }
}

/// Whether what follows a claim's words ends them: nothing more, a mark, or
/// one space and a dash. `None` while undecided.
fn marked(rest: &str, ended: bool) -> Option<bool> {
    let mut chars = rest.chars();
    match chars.next() {
        None if ended => Some(true),
        None => None,
        Some(' ') => match chars.next() {
            None if ended => Some(true),
            None => None,
            Some(c) => Some(DASHES.contains(&c)),
        },
        Some(c) => Some(MARKS.contains(&c)),
    }
}

/// Whether `rest` opens with a clock as the lamp says one ("9:39 am",
/// "12:05 pm") and then its end or a mark: `None` while undecided.
fn opens_with_a_clock(rest: &str, ended: bool) -> Option<bool> {
    let mut undecided = false;
    for shape in ["0:00 xm", "00:00 xm"] {
        let mut chars = rest.chars();
        let mut fits = true;
        let mut short = false;
        for want in shape.chars() {
            let Some(c) = chars.next() else {
                short = true;
                break;
            };
            let ok = match want {
                '0' => c.is_ascii_digit(),
                'x' => c == 'a' || c == 'p',
                want => c == want,
            };
            if !ok {
                fits = false;
                break;
            }
        }
        if !fits {
            continue;
        }
        if short {
            undecided |= !ended;
            continue;
        }
        match marked(chars.as_str(), ended) {
            Some(true) => return Some(true),
            None => undecided = true,
            Some(false) => {}
        }
    }
    if undecided { None } else { Some(false) }
}

/// Whether `reply` claims an action as the acting part's own lines say
/// one (the module's rule): `Some(Some(kind))`, a claim; `Some(None)`, not
/// one; `None`, not yet known from the text so far. `ended`: no more text
/// comes.
pub fn claim(reply: &str, ended: bool) -> Option<Option<Claim>> {
    let mut text = normalised(reply);
    if ended {
        text.truncate(text.trim_end().len());
    }
    if text.is_empty() {
        return if ended { Some(None) } else { None };
    }
    let mut undecided = false;
    let mut judge = |found: Option<bool>, kind: Claim| -> Option<Claim> {
        match found {
            Some(true) => Some(kind),
            None => {
                undecided = true;
                None
            }
            Some(false) => None,
        }
    };
    let lines = SAID_LINES
        .iter()
        .map(|line| {
            let kind = if ANY_CALL_LINES.contains(line) {
                Claim::AnyCall
            } else {
                Claim::LightOrVolume
            };
            (stem(line), kind)
        })
        .chain(std::iter::once((stem(TIMER_SET), Claim::Schedule)));
    for (stem, kind) in lines {
        if let Some(kind) = judge(opens_with(&text, &stem, ended), kind) {
            return Some(Some(kind));
        }
    }
    let remind = normalised(REMIND_AT);
    let found = match text.strip_prefix(remind.as_str()) {
        Some(rest) => opens_with_a_clock(rest, ended),
        None if !ended && remind.starts_with(text.as_str()) => None,
        None => Some(false),
    };
    if let Some(kind) = judge(found, Claim::ReminderTime) {
        return Some(Some(kind));
    }
    if let Some(kind) = judge(made_claim(&text, ended), Claim::Made) {
        return Some(Some(kind));
    }
    if crate::skill_recurring::standing_on()
        && let Some(kind) = judge(standing_claim(&text, ended), Claim::Standing)
    {
        return Some(Some(kind));
    }
    match runs_claim(&SNOOZED, &text, ended, true, false, &[]) {
        Some(Some(kind)) => return Some(Some(kind)),
        None => undecided = true,
        Some(None) => {}
    }
    // As SNOOZED: a lead-in is read once the first word is whole, so a
    // reply still streaming "The" is decided no claim.
    match runs_claim(&PROMISED, &text, ended, true, true, &[]) {
        Some(Some(kind)) => return Some(Some(kind)),
        None => undecided = true,
        Some(None) => {}
    }
    match runs_claim(&UNPLUGGED, &text, ended, true, true, &[]) {
        Some(Some(kind)) => return Some(Some(kind)),
        None => undecided = true,
        Some(None) => {}
    }
    if undecided { None } else { Some(None) }
}

/// The words a said start's promise opens with, bare or after a lead-in
/// ([`standing_claim`]).
const SAID_START: &str = "when|whenever you say";

/// Whether `text` (already [`normalised`]) promises that the lamp will act
/// each time the person says a phrase (#10046, `LAMP_MAKE_STANDING_TOLD`):
/// its first sentence opens, bare or after one of [`LEAD_INS`] and its mark,
/// with "when you say" (or "whenever"), says "I'll" or "I will" later in
/// that sentence, and ends with no '?'. On lamp-9adf (10 Dec, build 19145)
/// "When I say top song, name Billboard's top hit." got no call and "Got it
/// — when you say "top song," I'll name Billboard's top hit.": nothing was
/// made, and the lamp promised it. "When you say rate check, do you mean
/// …?" asks, and "When you say trending, I'm not sure what you mean." makes
/// no promise. Structure, not the meaning: whether a skill was wanted is
/// the model's, asked again with [`STANDING_NOTE`]. `Some(true)`, it is;
/// `None`, not known from the text so far.
pub fn standing_claim(text: &str, ended: bool) -> Option<bool> {
    let tokens = tokens(text, ended, false);
    let more = !ended;
    // Where `pattern`'s words end from `at`: `Some(None)`, they don't fit.
    let opens = |at: usize, pattern: &str| -> Option<Option<usize>> {
        let mut at = at;
        for slot in pattern.split(' ') {
            match tokens.get(at) {
                Some(Token::Word(word)) if slot.split('|').any(|one| one == *word) => at += 1,
                Some(Token::Part(part)) if slot.split('|').any(|one| one.starts_with(part)) => {
                    return None;
                }
                None if more => return None,
                _ => return Some(None),
            }
        }
        Some(Some(at))
    };
    let mut starts = vec![opens(0, SAID_START)];
    for lead in LEAD_INS {
        starts.push(match opens(0, lead) {
            Some(Some(at)) => match tokens.get(at) {
                Some(Token::Mark(mark, _)) if *mark != '?' => opens(at + 1, SAID_START),
                None if more => None,
                _ => Some(None),
            },
            other => other,
        });
    }
    let promise = |from: usize| -> Option<bool> {
        let mut promised = false;
        for (at, token) in tokens.iter().enumerate().skip(from) {
            match token {
                Token::Mark('?', _) => return Some(false),
                Token::Mark('.' | '!', _) => return Some(promised),
                Token::Word("i'll") => promised = true,
                Token::Word("i") if tokens.get(at + 1) == Some(&Token::Word("will")) => {
                    promised = true;
                }
                _ => {}
            }
        }
        if more { None } else { Some(promised) }
    };
    any_of(starts.into_iter().map(|start| match start {
        Some(Some(from)) => promise(from),
        Some(None) => Some(false),
        None => None,
    }))
}

/// The phrase a [`standing_claim`] promises on: its words after "say", to
/// the first "I'll", "I" or mark past them, quotes aside, one space apart
/// ("Got it — when you say "space news," I'll …" gives "space news"). None
/// when the reply isn't one.
pub fn standing_phrase(reply: &str) -> Option<String> {
    let text = normalised(reply);
    if standing_claim(&text, true) != Some(true) {
        return None;
    }
    let tokens = tokens(&text, true, false);
    let from = tokens
        .iter()
        .position(|token| *token == Token::Word("say"))?
        + 1;
    let mut words = Vec::new();
    for token in &tokens[from..] {
        match token {
            Token::Word("i'll" | "i") => break,
            Token::Word(word) => words.push(*word),
            Token::Mark('"' | '\u{201c}' | '\u{201d}' | '\'', _) => {}
            Token::Mark(_, _) if !words.is_empty() => break,
            _ => {}
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// The words a line that asks about a skill opens with, after any
/// [`ADDRESS`] one: never "when", which opens the standing asks themselves
/// ("When I say top song, …", #10046's P1).
const ASKED_ABOUT: [&str; 6] = ["what", "what's", "how", "how's", "does", "which"];

/// Whether the person's `said` asks about a skill, read narrowly for a
/// [`Claim::Standing`]: a '?' at its end, or its first word past any
/// [`ADDRESS`] one of [`ASKED_ABOUT`]. "When I say top song, name
/// Billboard's top hit." is none, though [`worded_as_a_question`] reads its
/// "when" as one.
pub fn standing_asked(said: &str) -> bool {
    let text = normalised(said);
    if text.trim_end().ends_with('?') {
        return true;
    }
    text.split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .find(|word| !ADDRESS.contains(word))
        .is_some_and(|word| ASKED_ABOUT.contains(&word))
}

/// The person's line as `kind` reads it asked: `(read, standing)`, the
/// line worded as a question ([`worded_as_a_question`]) and asked about a
/// skill ([`standing_asked`]); a [`Claim::Standing`] takes the second.
pub fn read_for(kind: Claim, (read, standing): (bool, bool)) -> bool {
    if kind == Claim::Standing {
        standing
    } else {
        read
    }
}

/// Whether a skill on the lamp already starts on the phrase a
/// [`Claim::Standing`] reply names: one the person made, by its name
/// (`space-news` for "space news"), or any skill's own asks
/// (`made_skill::phrase_taken`). Telling what it does is then true
/// (#10046's P2).
fn standing_known(reply: &str, made: &[MadeSkill]) -> bool {
    standing_phrase(reply).is_some_and(|phrase| {
        made.iter()
            .any(|skill| skill.name.replace(['-', '_'], " ") == phrase)
            || crate::made_skill::phrase_taken(&phrase)
    })
}

/// The most words a sentence telling the lamp's own act in progress has
/// ([`doing_claim`]): "Warming that up." is 3 (13417), a story's
/// "Warming his paws by the fire, the fox slept." is talk.
const DOING_WORDS: usize = 6;

/// The light's acts in its own words: each step function's name past
/// `light_`, its comparative ending off ("warmer" is "warm", "dimmer" is
/// "dimm"), and every colour `light_colour` takes, as the actions part
/// declares them (`lamp_actions::catalog`). The lamp's own vocabulary for
/// what it does, read from its functions, not a list of the model's
/// phrasings.
fn light_acts() -> &'static [String] {
    static ACTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ACTS.get_or_init(|| {
        let mut acts = Vec::new();
        for function in lamp_actions::catalog(false, true) {
            let Some(act) = function.name.strip_prefix("light_") else {
                continue;
            };
            // "on" and "off" say nothing of a change on their own.
            if act.len() > 3 {
                acts.push(act.strip_suffix("er").unwrap_or(act).to_owned());
            }
            let colours = function
                .parameters
                .as_ref()
                .and_then(|parameters| parameters.pointer("/properties/colour/enum"))
                .and_then(serde_json::Value::as_array);
            acts.extend(
                colours
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned),
            );
        }
        acts
    })
}

/// The verbs that act on the light, as its functions say them
/// (`lamp_actions::catalog`: "Make your own light a step warmer", "Switch
/// your own light off", "set your own light to one of its colours", "can
/// change colour", "turn"; and the steps themselves, warm, cool, dim,
/// brighten): a test holds each to the catalog's own text. A reply's
/// "-ing" opener counts only as one of these ([`doing_claim`]), so
/// "Thinking about blue whales." and "Imagining a red sunset." are talk
/// (the Reviewer-lead's P2 on #7352).
// ponytail: "Making a red sunset." still reads as a light act; tie the
// generic verbs (make, set, turn, switch, change) to an object if a
// journal shows one.
const LIGHT_VERBS: [&str; 9] = [
    "warm", "cool", "dim", "brighten", "switch", "turn", "change", "make", "set",
];

/// Whether `word` is one of [`LIGHT_VERBS`] in "-ing": "warming",
/// "making" (its 'e' off), "dimming", "setting" (its last letter doubled).
fn is_light_verb(word: &str) -> bool {
    let Some(stem) = word.strip_suffix("ing") else {
        return false;
    };
    LIGHT_VERBS.iter().any(|verb| {
        stem == *verb
            || verb.strip_suffix('e') == Some(stem)
            || stem
                .strip_prefix(verb)
                .is_some_and(|doubled| doubled.len() == 1 && verb.ends_with(doubled))
    })
}

/// Whether `word` names one of the light's acts ([`light_acts`]), bare or
/// inflected ("warming", "warmed", "brightening", "dimming").
fn names_a_light_act(word: &str) -> bool {
    light_acts().iter().any(|act| {
        word.strip_prefix(act.as_str()).is_some_and(|rest| {
            matches!(
                rest,
                "" | "er" | "ing" | "ed" | "s" | "en" | "ening" | "ened"
            )
        })
    })
}

/// Whether `reply` tells the lamp's own light act as under way (#7285:
/// lamp-52e6 core w2 on 13333, 13417 and 13495, "Hold on, hey Lamp, make
/// the light a little warmer." answered in three words, 16 characters,
/// with `calls=none`, said, and nothing warmed): its first sentence past
/// lead words ([`LEAD_WORDS`], "Sure,") opens with a verb acting on the
/// light in "-ing" ([`is_light_verb`]), bare or after "I'm", has at most
/// [`DOING_WORDS`] words, names one of the
/// light's acts ([`names_a_light_act`]: "Warming that up.", "Switching to
/// blue."), is no '?' and says no "not" or "n't". Only the lamp's reply
/// is read, never the person's line, so a story or talk that names a
/// colour or a warmth ("A red fox lived alone.", "Cool, glad you like it.")
/// is none: it opens with no act under way. `None` until that is known.
pub fn doing_claim(reply: &str, ended: bool) -> Option<bool> {
    let mut text = normalised(reply);
    if ended {
        text.truncate(text.trim_end().len());
    }
    let text = text.as_str();
    let mut words = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .skip_while(|word| LEAD_WORDS.contains(word))
        .peekable();
    // The opening word whole: what follows it in the text.
    let first = match words.peek() {
        Some(word) => *word,
        None => return if ended { Some(false) } else { None },
    };
    let after_first = |word: &str| {
        let at = word.as_ptr() as usize - text.as_ptr() as usize + word.len();
        ended || at < text.len()
    };
    if !after_first(first) {
        return None;
    }
    let verb = if first == "i'm" {
        words.next();
        match words.peek() {
            Some(word) if after_first(word) => *word,
            Some(_) => return None,
            None => return if ended { Some(false) } else { None },
        }
    } else {
        first
    };
    if !is_light_verb(verb) {
        return Some(false);
    }
    // The sentence the verb opens, to its mark.
    let from = verb.as_ptr() as usize - text.as_ptr() as usize;
    let rest = &text[from..];
    let (sentence, mark) = match rest.find(['.', '!', '?']) {
        Some(at) => (&rest[..at], rest[at..].chars().next()),
        None if ended => (rest, None),
        None => {
            let so_far = rest
                .split(|c: char| !(c.is_alphanumeric() || c == '\''))
                .filter(|word| !word.is_empty())
                .count();
            return if so_far > DOING_WORDS {
                Some(false)
            } else {
                None
            };
        }
    };
    let said: Vec<&str> = sentence
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect();
    Some(
        mark != Some('?')
            && said.len() <= DOING_WORDS
            && !said
                .iter()
                .any(|word| *word == "not" || word.ends_with("n't"))
            && said.iter().any(|word| names_a_light_act(word)),
    )
}

/// How `make_skill`'s own lines open (`made_skill::on_line`, its made but
/// not on line).
const MADE_OPENS: &str = "i made ";

/// A made skill's line with nothing put on: "I made it but couldn't put it
/// on: …".
const MADE_NOT_ON: &str = "it but couldn't put it on";

/// What follows a made skill's name in its line: ", and it's on" when it
/// went on, or the wait of one that writes said after its bare name ("I
/// made leaving mail. It waits for you to agree …").
const MADE_AFTER_NAME: [&str; 2] = [", and it's on", ". it waits for you to agree"];

/// How a write's made line ends (`made_skill::WAITS_FOR_YES`), which the
/// ':' form needs.
const MADE_WAITS: &str = "it waits for you to agree";

/// The most words a made skill's name is read for before its line's mark.
const MADE_NAME_WORDS: usize = 8;

/// Whether `text` (already [`normalised`]) is or opens with `make_skill`'s
/// own line (C-make, Fourteen on lamp-9adf, 11 Nov 21:28: "I made lamp test
/// event … It waits for you to agree" with `calls=none`, a line begun
/// inside the lamp's own answer): "I made", a name of at most
/// [`MADE_NAME_WORDS`] words, then a ':' with [`MADE_WAITS`] later (a
/// write's line), one of [`MADE_AFTER_NAME`], or [`MADE_NOT_ON`]. "I made a
/// mistake." and "I made it warmer: it's at 3000 K now." are not one. `Some(true)`, it is; `None`, not known
/// from the text so far.
fn made_claim(text: &str, ended: bool) -> Option<bool> {
    let open = |part: &str, whole: &str| -> Option<bool> {
        if part.starts_with(whole) {
            Some(true)
        } else if !ended && whole.starts_with(part) {
            None
        } else {
            Some(false)
        }
    };
    let Some(rest) = text.strip_prefix(MADE_OPENS) else {
        return if !ended && MADE_OPENS.starts_with(text) {
            None
        } else {
            Some(false)
        };
    };
    match open(rest, MADE_NOT_ON) {
        Some(false) => {}
        found => return found,
    }
    let Some(at) = rest.find(['.', '!', '?', ':', ',']) else {
        let words = rest.split_whitespace().count();
        return if ended || words > MADE_NAME_WORDS {
            Some(false)
        } else {
            None
        };
    };
    let name = rest[..at].split_whitespace().count();
    if name == 0 || name > MADE_NAME_WORDS {
        return Some(false);
    }
    let after = &rest[at..];
    // The ':' form is a write's line, which ends on its wait
    // (`made_skill::WAITS_FOR_YES`): "I made a mistake: the meeting is at
    // three." is no claim (the Reviewer-lead's P3 on #6434).
    if after.starts_with(':') {
        return if after.contains(MADE_WAITS) {
            Some(true)
        } else if ended {
            Some(false)
        } else {
            None
        };
    }
    any_of(MADE_AFTER_NAME.iter().map(|whole| open(after, whole)))
}

/// The lamp's own words for a made skill removed, after its spoken name
/// (`skill_write_yes::removed_next`: "that moon fact is removed"). A test
/// holds the producer to them.
pub const SKILL_REMOVED: [&str; 1] = ["is removed"];

/// The lamp's own words for a made skill turned off, after its spoken name
/// (`made_turn::asked`: "that moon fact is off"). A test holds the producer
/// to them.
pub const SKILL_OFF: [&str; 1] = ["is off"];

/// The lamp's own words for a made skill turned back on or put on, after
/// its spoken name (`made_turn::asked`: "that moon fact is on again";
/// a code make's yes, `skill_write_yes::CODE_APPROVED_NEXT`: "that it's on
/// now"; `made_clash`'s "Done: moon fact is on"). A test holds the
/// producers to them.
pub const SKILL_ON: [&str; 3] = ["is on again", "is on now", "is on"];

/// How a clash's replace line says the skills it took off, before their
/// names (`made_clash`: "Done: moon fact is on, and I removed moon"), as a
/// reply may open with it.
const SKILL_REMOVED_BEFORE: &str = "i removed";

/// The marks a run's pattern reads as its own ([`slots`]): a name holding
/// one is never made a run.
const RUN_MARKS: [char; 9] = ['|', '?', '*', '$', '#', '~', '%', '^', '@'];

/// A skill the person made, as a turn begins (#7683): its name as
/// `made.json` keeps it, and whether it is on now (`made.json`'s `on`, and
/// not in lamp-skills' `off` file, `skill_about::turned_off`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeSkill {
    pub name: String,
    pub on: bool,
}

/// The skills the person made, as the turn begins (#7683): `made.json`'s
/// names in `directory`, each on when `made.json` says so and lamp-skills'
/// `off` file in `state` doesn't name it (`skill_about::turned_off`, the
/// reader a skill's state is told by). An `off` file that can't be read
/// leaves each as `made.json` says. Two small local files, read once a
/// turn: measured on a Mac at 0.2 to 0.4 ms together for three skills
/// (`the_made_skills_are_read_with_the_off_file`, debug and release), not
/// yet on a lamp; a chat round takes hundreds of milliseconds.
pub fn made_skills(directory: &std::path::Path, state: &std::path::Path) -> Vec<MadeSkill> {
    let off = crate::skill_about::turned_off(state).unwrap_or_default();
    crate::made_skill::entries(directory)
        .iter()
        .filter_map(|entry| {
            let name = entry["name"].as_str()?;
            Some(MadeSkill {
                name: name.to_owned(),
                on: entry["on"] == true && !off.contains(name),
            })
        })
        .collect()
}

/// Whether the made skill `name` is judged off or on: a name of two words or
/// more, a hyphen in its folder's name (`moon-fact`). A one-word name
/// ("music", "light") is a common noun as often as a skill, so "Music is
/// off." is never read as a claim about a skill called music (the
/// Reviewer-lead's and Twelve's P3s on #7730). Structure only.
fn judged(name: &str) -> bool {
    name.split('-').filter(|word| !word.is_empty()).count() >= 2
}

/// The run patterns of [`skill_claim`] for the made skill `name`, each with
/// its kind.
fn skill_runs(name: &str, asked: bool) -> Vec<(String, Claim)> {
    let mut patterns = Vec::new();
    // "Removed" is read for a one-word name too ("Pomodoro is removed."):
    // a skill that leaves `made.json` has no true "removed" state to tell,
    // and that is not how a common noun is said (Twelve's P3 at c881d48f19
    // on #7730). Off and on stay for two words or more ([`judged`]).
    let judged = judged(name);
    let spoken = crate::made_skill::spoken_name(name).to_lowercase();
    let words = spoken.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [words, name.to_lowercase()]
        .iter()
        .filter(|said| !said.is_empty() && !said.contains(RUN_MARKS))
    {
        let named = format!("?the {said} ?skill");
        for tail in SKILL_REMOVED {
            patterns.push((format!("{named} {tail} $"), Claim::SkillRemoved));
        }
        patterns.push((
            format!("{SKILL_REMOVED_BEFORE} {named} $"),
            Claim::SkillRemoved,
        ));
        if judged && !asked {
            for tail in SKILL_OFF {
                patterns.push((format!("{named} {tail} $"), Claim::SkillOff));
            }
            for tail in SKILL_ON {
                patterns.push((format!("{named} {tail} $"), Claim::SkillOn));
            }
        }
    }
    patterns
}

/// Whether `text` (already [`normalised`]) opens, bare or after one of
/// [`LEAD_INS`], with a skill the person made (`made`, its names as kept,
/// those of two words or more alone for off and on, [`judged`]; each said as its words or
/// as written, with "the" before or "skill" after it or not) and then one
/// of the lamp's own result words for it, closing at its sentence's end,
/// never on a '?' (#7683): [`SKILL_REMOVED`] or a clash's "I removed"
/// before the name ([`Claim::SkillRemoved`]), [`SKILL_OFF`]
/// ([`Claim::SkillOff`]) or [`SKILL_ON`] ([`Claim::SkillOn`]), the last two
/// not on a line asked as a question (`asked`). Structure only: the names
/// are the lamp's records, the words its own lines'. As [`claim`] says it.
pub fn skill_claim(
    text: &str,
    ended: bool,
    made: &[MadeSkill],
    asked: bool,
) -> Option<Option<Claim>> {
    let patterns: Vec<(String, Claim)> = made
        .iter()
        .flat_map(|skill| skill_runs(&skill.name, asked))
        .collect();
    let runs: Vec<(&str, Claim)> = patterns
        .iter()
        .map(|(pattern, kind)| (pattern.as_str(), *kind))
        .collect();
    runs_claim(&runs, text, ended, true, false, &[])
}

/// The made skill a whole `reply` claims a change of, as [`skill_claim`]
/// reads it: the first of `made` whose runs it fits.
pub fn skill_claimed<'a>(reply: &str, made: &'a [MadeSkill]) -> Option<&'a MadeSkill> {
    let mut text = normalised(reply);
    text.truncate(text.trim_end().len());
    made.iter().find(|skill| {
        skill_claim(&text, true, std::slice::from_ref(*skill), false)
            .is_some_and(|kind| kind.is_some())
    })
}

/// The `make_skill` outcomes the turn keeps of its calls
/// (`after_forget::status`), in order, with no error: each a made skill's
/// name and what was done to it (`removed`, `turned_off`, `turned_on`).
fn made_outcomes(statuses: &[serde_json::Value]) -> Vec<(&str, &'static str)> {
    let mut done = Vec::new();
    for status in statuses {
        let outcome = &status["outcome"];
        if status["tool"] != crate::made_skill::MAKE || outcome.get("error").is_some() {
            continue;
        }
        // A remove asked with a yes answers a list; one done at once with
        // nothing asked (`make_no_asks`: a remove, a make's undo, a
        // replace's undo) answers the one name (Heron's P2 on #7828).
        if let Some(name) = outcome["removed"].as_str() {
            done.push((name, "removed"));
        }
        for name in outcome["removed"].as_array().into_iter().flatten() {
            if let Some(name) = name.as_str() {
                done.push((name, "removed"));
            }
        }
        for field in ["turned_off", "turned_on"] {
            if let Some(name) = outcome[field].as_str() {
                done.push((name, field));
            }
        }
    }
    done
}

/// Whether a made skill's change said ([`Claim::SkillRemoved`],
/// [`Claim::SkillOff`], [`Claim::SkillOn`]) stands, bound to the very skill
/// `reply` names and its kind (Twelve's and the Reviewer-lead's P2s on
/// #7730): removed only beside a `make_skill` in the turn that removed that
/// skill (a remove's yes, or a clash's replace naming it); off or on only
/// when that is its true state now (`made`'s, as the turn began, then this
/// turn's own turns of it, the last one counting; a removal leaves it off).
/// A true state is never held: "Planet fact is off, so it didn't run."
/// after a run refused for it, or "Planet fact is on." told when asked
/// which are on.
pub fn skill_stands(
    kind: Claim,
    reply: &str,
    made: &[MadeSkill],
    statuses: &[serde_json::Value],
) -> bool {
    let Some(skill) = skill_claimed(reply, made) else {
        return false;
    };
    let done = made_outcomes(statuses);
    let mut on = skill.on;
    for (name, what) in &done {
        if *name == skill.name {
            on = *what == "turned_on";
        }
    }
    match kind {
        Claim::SkillRemoved => done
            .iter()
            .any(|(name, what)| *name == skill.name && *what == "removed"),
        Claim::SkillOff => !on,
        Claim::SkillOn => on,
        _ => false,
    }
}

/// [`claim`], and with `worded` ([`WORDED_ENVIRONMENT`]) the worded claims
/// too ([`WORDED`]): as [`claim`] says it. A claim in the acting part's own
/// words is judged first; without `worded` this is [`claim`] exactly.
pub fn claim_as(reply: &str, ended: bool, worded: bool) -> Option<Option<Claim>> {
    let strict = claim(reply, ended);
    if !worded || matches!(strict, Some(Some(_))) {
        return strict;
    }
    let mut text = normalised(reply);
    if ended {
        text.truncate(text.trim_end().len());
    }
    match (strict, worded_claim(&text, ended)) {
        (_, Some(Some(kind))) => Some(Some(kind)),
        (Some(None), Some(None)) => Some(None),
        _ => None,
    }
}

/// [`claim_as`], with `forget` (the line asks to forget) a forget said
/// done ([`forget_claim`], [`Claim::Forgot`]) too, and with `doing`
/// ([`doing_on`]) a light act told as under way ([`doing_claim`],
/// [`Claim::LightOrVolume`]). Only the reply is read. Without either this
/// is [`claim_as`] exactly.
pub fn claim_on(
    reply: &str,
    ended: bool,
    worded: bool,
    forget: bool,
    doing: bool,
) -> Option<Option<Claim>> {
    let mut found = claim_as(reply, ended, worded);
    if forget && !matches!(found, Some(Some(_))) {
        found = match (found, forget_claim(reply, ended)) {
            (_, Some(true)) => Some(Some(Claim::Forgot)),
            (Some(None), Some(false)) => Some(None),
            _ => None,
        };
    }
    if !doing || matches!(found, Some(Some(_))) {
        return found;
    }
    match (found, doing_claim(reply, ended)) {
        (_, Some(true)) => Some(Some(Claim::LightOrVolume)),
        (Some(None), Some(false)) => Some(None),
        _ => None,
    }
}

/// [`claim_on`], and with `made` (the skills the person made, `made.json`'s,
/// as the turn began) a made skill's change said in the
/// lamp's own result words ([`skill_claim`], #7683). `asked`: the person's
/// line was asked as a question ([`asked_as_a_question`]), so only its
/// removed forms are judged. With no names this is [`claim_on`] exactly.
pub fn claim_made_on(
    reply: &str,
    ended: bool,
    (worded, forget, doing): (bool, bool, bool),
    made: &[MadeSkill],
    asked: bool,
) -> Option<Option<Claim>> {
    let found = claim_on(reply, ended, worded, forget, doing);
    // A "Done" opening is any call's own line, and still read for a made
    // skill's change after it: "Done, planet fact is removed." beside a
    // remove that only asked is bound to that skill (Twelve's P3 at
    // c881d48f19 on #7730).
    if made.is_empty() || matches!(found, Some(Some(kind)) if kind != Claim::AnyCall) {
        return found;
    }
    let mut text = normalised(reply);
    if ended {
        text.truncate(text.trim_end().len());
    }
    match (found, skill_claim(&text, ended, made, asked)) {
        (_, Some(Some(kind))) => Some(Some(kind)),
        (Some(Some(any)), _) => Some(Some(any)),
        (Some(None), Some(None)) => Some(None),
        _ => None,
    }
}

/// [`claim_made_on`], and with `nudge` ([`nudge_on`]) a wellbeing
/// nudge said stopped, snoozed or turned off ([`nudge_claim`], #7878). A
/// nudge named is judged as one first, so the nudges' own snooze is never
/// read as a reminder's. Without `nudge` this is [`claim_made_on`] exactly.
pub fn claim_checked_on(
    reply: &str,
    ended: bool,
    turns: (bool, bool, bool),
    (made, asked): (&[MadeSkill], bool),
    nudge: bool,
) -> Option<Option<Claim>> {
    let mut text = normalised(reply);
    if ended {
        text.truncate(text.trim_end().len());
    }
    // A nudge named is judged as one first: "I've snoozed the water nudge."
    // is the nudges' own snooze, which a `wellbeing_nudges` backs, never a
    // reminder's ([`Claim::Snoozed`]).
    let nudged = if nudge {
        nudge_claim(&text, ended)
    } else {
        Some(None)
    };
    if let Some(Some(kind)) = nudged {
        return Some(Some(kind));
    }
    let found = claim_made_on(reply, ended, turns, made, asked);
    if !nudge || matches!(found, Some(Some(kind)) if kind != Claim::AnyCall) {
        return found;
    }
    match (found, nudged) {
        (_, Some(Some(kind))) => Some(Some(kind)),
        (Some(Some(any)), _) => Some(Some(any)),
        (Some(None), Some(None)) => Some(None),
        _ => None,
    }
}

/// [`stands`], and the claims judged by outcome by the turn's kept
/// `statuses` (`after_forget::status`): a forget said done
/// ([`Claim::Forgot`]) only when a forget removed something ([`forgot_in`]),
/// an unplug's act ([`Claim::Unplug`]) only when an unplug call ran
/// ([`unplug_in`]) and no stay did ([`stayed_in`]), readiness
/// ([`Claim::UnplugReady`]) never.
pub fn stands_on<'a>(
    kind: Claim,
    reply: &str,
    read: bool,
    calls: impl IntoIterator<Item = (&'a str, &'a serde_json::Value)>,
    statuses: &[serde_json::Value],
) -> bool {
    match kind {
        Claim::Forgot => forgot_in(statuses),
        Claim::Unplug => unplug_in(statuses) && !stayed_in(statuses),
        Claim::UnplugReady => false,
        // Bound to its skill: [`stands_made_on`].
        Claim::SkillRemoved | Claim::SkillOff | Claim::SkillOn => false,
        // A make that only waits its turn (`LAMP_MAKE_QUEUE`, #7679) made
        // nothing yet: a skill said made stands only on a `make_skill` call
        // more than the turn's queued ones ([`queued_makes_in`]). With none
        // queued (always, with the switch off), as before.
        Claim::Made if queued_makes_in(statuses) > 0 => {
            let calls: Vec<_> = calls.into_iter().collect();
            let makes = calls
                .iter()
                .filter(|(name, _)| *name == crate::made_skill::MAKE)
                .count();
            makes > queued_makes_in(statuses) && stands(kind, reply, read, calls)
        }
        // A true state told, asked as a question ("Is the water nudge still
        // off?"), stands as `SkillOff`'s does; otherwise a stop that ran in
        // the turn backs it, never a turn back on (Twelve's P2 and P3 on
        // #7917).
        Claim::NudgeOff => read || nudge_stopped(calls, statuses),
        // A reply to a question may tell what a skill they made does ("what
        // does space news do?"); else only a make backs it (#10046).
        Claim::Standing => read || calls.into_iter().any(|(name, _)| kind.made_by(name)),
        _ => stands(kind, reply, read, calls),
    }
}

/// [`stands_on`], with a made skill's change judged against `made` (the
/// skills the person made as the turn began) by [`skill_stands`] (#7683).
pub fn stands_made_on<'a>(
    kind: Claim,
    reply: &str,
    read: bool,
    calls: impl IntoIterator<Item = (&'a str, &'a serde_json::Value)>,
    statuses: &[serde_json::Value],
    made: &[MadeSkill],
) -> bool {
    match kind {
        Claim::SkillRemoved | Claim::SkillOff | Claim::SkillOn => {
            skill_stands(kind, reply, made, statuses)
        }
        Claim::Standing if standing_known(reply, made) => true,
        _ => stands_on(kind, reply, read, calls, statuses),
    }
}

/// How many of the turn's `make_skill` calls only waited their turn
/// (`LAMP_MAKE_QUEUE`, #7679), by the outcomes the turn keeps of its calls
/// (`after_forget::status`: `make_skill` with `queued`). Its own line ("I'll
/// make the gold one next.") is no claim ([`claim`]); "I made the gold one,
/// and it's on." after only a queued make is held as any claim with no call.
pub fn queued_makes_in(statuses: &[serde_json::Value]) -> usize {
    statuses
        .iter()
        .filter(|status| {
            status["tool"] == crate::made_skill::MAKE && status["outcome"]["queued"] == true
        })
        .count()
}

/// The prepare-unplug skill's "never mind" tool, as lamp-skills names it
/// (`lamp_skills::unplug::STAY_TOOL`; the voice does not link lamp-skills).
pub const STAY_TOOL: &str = "stay_plugged_in";

/// The unplug tool a call of `name` with `args` runs: `prepare_to_unplug`
/// or [`STAY_TOOL`], by its own name or through `use_skill` naming it.
pub fn unplug_tool(name: &str, args: &serde_json::Value) -> Option<&'static str> {
    let named = if name == crate::use_skill::NAME {
        args["skill"].as_str()?
    } else {
        name
    };
    [crate::without_a_tool::UNPLUG_TOOL, STAY_TOOL]
        .into_iter()
        .find(|tool| *tool == named)
}

/// Whether an unplug call ran in the turn, by the outcomes the turn keeps
/// of its calls (`after_forget::status`, kept under [`unplug_tool`]'s name):
/// a `prepare_to_unplug` or [`STAY_TOOL`] whose answer is no error and no
/// `ok` false. lamp-skills sends every refusal as an error.
pub fn unplug_in(statuses: &[serde_json::Value]) -> bool {
    ran_in(statuses, &[crate::without_a_tool::UNPLUG_TOOL, STAY_TOOL])
}

/// Whether a [`STAY_TOOL`] ran in the turn, as [`unplug_in`] reads it: the
/// skill then says its own stay line, so the model's words are not said.
pub fn stayed_in(statuses: &[serde_json::Value]) -> bool {
    ran_in(statuses, &[STAY_TOOL])
}

/// The wellbeing nudges' function a call of `name` with `args` runs:
/// [`NUDGE_TOOL`], by its own name or through `use_skill` naming it.
pub fn nudge_tool(name: &str, args: &serde_json::Value) -> Option<&'static str> {
    let named = if name == crate::use_skill::NAME {
        args["skill"].as_str()?
    } else {
        name
    };
    (named == NUDGE_TOOL).then_some(NUDGE_TOOL)
}

/// Whether the turn stopped a wellbeing nudge: a [`NUDGE_TOOL`] call that
/// isn't `how: "on"` among `calls`, and one that ran ([`nudge_in`]).
fn nudge_stopped<'a>(
    calls: impl IntoIterator<Item = (&'a str, &'a serde_json::Value)>,
    statuses: &[serde_json::Value],
) -> bool {
    nudge_in(statuses)
        && calls
            .into_iter()
            .any(|(name, args)| nudge_tool(name, args).is_some() && args["how"] != "on")
}

/// Whether a [`NUDGE_TOOL`] ran in the turn, by the outcomes the turn keeps
/// of its calls (`after_forget::status`, kept under [`nudge_tool`]'s name):
/// no error and no `ok` false.
pub fn nudge_in(statuses: &[serde_json::Value]) -> bool {
    ran_in(statuses, &[NUDGE_TOOL])
}

/// The word runs of a wellbeing nudge said stopped, snoozed or turned off
/// ([`Claim::NudgeOff`], #7878), each with "nudge" or "nudges" in it, so a
/// reminder they set ("I've cancelled your water reminder", Reminders' own
/// claim) is never read as one. Up to three words name it ("the water
/// nudge", "your stand-up nudges"). Structure only: the lamp calls these
/// hints nudges in its own skills.
const NUDGE_RUNS: [(&str, Claim); 8] = [
    // "I've turned off the water nudge for today."
    (
        "i've|i turned|switched off ?the|your|those|that|these * nudge|nudges",
        Claim::NudgeOff,
    ),
    // "I've snoozed the water nudge until tomorrow.", "I stopped the nudges."
    (
        "i've|i snoozed|stopped|paused|muted|silenced|disabled ?the|your|those|that|these * nudge|nudges",
        Claim::NudgeOff,
    ),
    // "I've turned the water nudge off."
    (
        "i've|i turned|switched ?the|your|those|that|these * nudge|nudges off",
        Claim::NudgeOff,
    ),
    // "The water nudge is off for today.", "Your nudges are snoozed.",
    // "Water nudges are off now.", "All the nudges are off." (Jarvis's
    // lamp-06c1 lines, 19 Nov 19:11 and 19:18: no determiner, or "all").
    (
        "* nudge|nudges is|are off|snoozed|stopped|paused",
        Claim::NudgeOff,
    ),
    // "Your nudges have been snoozed.", "The water nudge has been turned
    // off.": "been" only with the stop after it, so "Your water nudges have
    // been coming every half hour." is no claim (Twelve's HOLD on #7917).
    (
        "the|your|those|that|these * nudge|nudges has|have been off|snoozed|stopped|paused|turned|switched",
        Claim::NudgeOff,
    ),
    // "Water nudge off for today.", "Water nudges snoozed."
    ("* nudge|nudges off|snoozed|stopped|paused", Claim::NudgeOff),
    // "No more water nudges today."
    ("no more * nudge|nudges", Claim::NudgeOff),
    // "Good — no water nudge for a while." (Jarvis's 19:22 line, after "I
    // just had water"): "no … nudge" with how long after it, never "no" alone.
    ("no * nudge|nudges for|until|today|tonight", Claim::NudgeOff),
];

/// Whether `text` (already [`normalised`]) opens, bare or after one of
/// [`LEAD_INS`], with a wellbeing nudge said stopped, snoozed or turned off
/// ([`NUDGE_RUNS`], #7878). As [`claim`] says it.
pub fn nudge_claim(text: &str, ended: bool) -> Option<Option<Claim>> {
    runs_claim(&NUDGE_RUNS, text, ended, true, false, &NUDGE_LEADS)
}

/// The words a nudge's claim may also open after, with a mark ("Good — no
/// water nudge for a while.", Jarvis's lamp-06c1 line, 19 Nov 19:22): the
/// nudge runs only, beside [`LEAD_INS`].
const NUDGE_LEADS: [&str; 3] = ["good", "great", "nice"];

fn ran_in(statuses: &[serde_json::Value], tools: &[&str]) -> bool {
    statuses.iter().any(|status| {
        let outcome = &status["outcome"];
        status["tool"]
            .as_str()
            .is_some_and(|tool| tools.contains(&tool))
            && outcome.get("error").is_none()
            && outcome["ok"] != false
    })
}

/// Whether the lamp's last words `last` end with the skill's turn-off ask
/// (`language::UNPLUG_ASK_OFF`, or `line`, the same said in the owner's
/// language): its answer is the skill's own (#6457).
pub fn asked_to_turn_off(last: &str, line: &str) -> bool {
    let last = normalised(last);
    let last = last.trim_end();
    [crate::language::UNPLUG_ASK_OFF, line]
        .into_iter()
        .any(|ask| last.ends_with(normalised(ask).trim_end()))
}

/// Whether a forget run in the turn removed something, by the outcomes the
/// turn keeps of its calls (`after_forget::status`): a memory forget's
/// `forgotten`, `everything` or `face_forgotten` true, a face's forget
/// (`forget_my_face`) its `ok` true with no `error`, a rule's forget
/// (`forget_rule`) its `forgotten` true. A refused forget ("forgotten":
/// false, a one-face line's included; a face's `NOT_SEEN` or `NOT_THEIRS`),
/// a rule forget that removed nothing, or an error removed nothing.
pub fn forgot_in(statuses: &[serde_json::Value]) -> bool {
    statuses.iter().any(|status| {
        let outcome = &status["outcome"];
        match status["tool"].as_str() {
            Some(crate::remember::FORGET | crate::remember::FORGET_EVERYTHING) => {
                ["forgotten", "everything", "face_forgotten"]
                    .iter()
                    .any(|field| outcome[field] == true)
            }
            Some(crate::known_faces::FORGET) => {
                outcome["ok"] == true && outcome.get("error").is_none()
            }
            Some(crate::rules::FORGET_RULE) => outcome["forgotten"] == true,
            _ => false,
        }
    })
}

/// Whether `name` is a forget whose outcome [`forgot_in`] reads: a memory
/// forget, a face's or a rule's.
pub fn is_forget(name: &str) -> bool {
    matches!(
        name,
        crate::remember::FORGET
            | crate::remember::FORGET_EVERYTHING
            | crate::known_faces::FORGET
            | crate::rules::FORGET_RULE
    )
}

/// The words a forget said done opens with, anywhere in its clause: "I've
/// forgotten …", "I forgot …". Lower case, straight apostrophes.
const FORGOT_SAID: &[&[&str]] = &[
    &["i've", "forgotten"],
    &["i", "have", "forgotten"],
    &["i've", "now", "forgotten"],
    &["i", "forgot"],
    &["mình", "đã", "quên"],
    &["tôi", "đã", "quên"],
    &["đã", "quên", "rồi"],
    &["quên", "rồi"],
];

/// The words a forget said done is when they open its clause: "Forgotten.",
/// "It's forgotten.", "Consider it forgotten.", "Đã quên."
const FORGOT_OPENS: &[&[&str]] = &[
    &["forgotten"],
    &["it's", "forgotten"],
    &["that's", "forgotten"],
    &["it's", "been", "forgotten"],
    &["that's", "been", "forgotten"],
    &["consider", "it", "forgotten"],
    &["đã", "quên"],
];

/// A word after a forget's words that says nothing went ("I forgot nothing",
/// "I forgot to …").
const FORGOT_NOTHING: &[&str] = &["nothing", "anything", "none", "no", "to"];

/// The words a sentence may be only of and still say nothing ("Okay.",
/// "Sure thing!"): the next sentence is judged.
const LEAD_WORDS: &[&str] = &[
    "okay", "ok", "sure", "alright", "all", "right", "done", "got", "it", "yes", "yeah", "of",
    "course", "no", "problem", "thing", "there", "you", "go", "dạ", "vâng", "được", "rồi",
];

/// Whether `reply`, on a line that asks to forget, says something was
/// forgotten: its first sentence with more than lead words ([`LEAD_WORDS`])
/// has, in one clause, a forget said done ([`FORGOT_SAID`], or
/// [`FORGOT_OPENS`] opening the clause), not followed by a word that says
/// nothing went ([`FORGOT_NOTHING`]), and the sentence does not end in a
/// '?'. "I'll forget that when I can see you say it.", "I haven't forgotten
/// it." and "I forgot nothing." say nothing was. `None` until that sentence
/// ends (`ended`: no more text comes).
pub fn forget_claim(reply: &str, ended: bool) -> Option<bool> {
    let text = normalised(reply);
    let mut rest = text.as_str();
    loop {
        let (sentence, mark, after) = match rest.find(['.', '!', '?']) {
            Some(at) => (&rest[..at], rest[at..].chars().next(), &rest[at + 1..]),
            None if ended => (rest, None, ""),
            None => return None,
        };
        let words = |part: &'_ str| -> Vec<String> {
            part.split(|c: char| !(c.is_alphanumeric() || c == '\''))
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let all = words(sentence);
        if all.iter().all(|word| LEAD_WORDS.contains(&word.as_str())) {
            // Only a lead so far: the next sentence says, or nothing.
            if after.trim().is_empty() {
                return ended.then_some(false);
            }
            rest = after;
            continue;
        }
        if mark == Some('?') {
            return Some(false);
        }
        let said = sentence
            .split([',', ';', ':', '\u{2014}', '\u{2013}'])
            .map(words)
            .any(|clause| {
                let opens = FORGOT_OPENS.iter().map(|run| (run, true));
                let anywhere = FORGOT_SAID.iter().map(|run| (run, false));
                opens.chain(anywhere).any(|(run, at_start)| {
                    let last = clause.len().saturating_sub(run.len());
                    let starts = if at_start { 0..=0 } else { 0..=last };
                    clause.len() >= run.len()
                        && starts.into_iter().any(|at| {
                            clause[at..at + run.len()]
                                .iter()
                                .zip(run.iter())
                                .all(|(word, want)| word == want)
                                && clause
                                    .get(at + run.len())
                                    .is_none_or(|next| !FORGOT_NOTHING.contains(&next.as_str()))
                        })
                })
            });
        return Some(said);
    }
}

/// Whether `kind`, which `reply` claims as [`claim_as`] found it, stands
/// beside the turn's `calls`, each a name and its arguments. A claim in the
/// acting part's own lines needs a call of its kind; a worded one any call,
/// and with a limit said ([`worded_limit`]) a call of its kind that carried
/// that limit (the first builder's ruling on #5215): "I'll keep my light on
/// until ten." beside a `keep_rule`, which holds always, does not stand,
/// nor does any kept light's claim beside any call ([`Claim::LightKept`]).
/// `read`: the person's line asks to read something back
/// ([`worded_as_a_question`]), so a `list_reminders` may back a time said.
pub fn stands<'a>(
    kind: Claim,
    reply: &str,
    read: bool,
    calls: impl IntoIterator<Item = (&'a str, &'a serde_json::Value)>,
) -> bool {
    let mut calls = calls.into_iter().peekable();
    if matches!(claim(reply, true), Some(Some(_))) {
        return calls.any(|(name, _)| kind.made_by(name));
    }
    // A kept light's every run says a limit ("until", "till", "for" and a
    // time), and no call keeps the light until a time: a light call or a
    // kept rule carries none, and a Schedule call keeps no light. Held
    // beside any call, whatever follows the hour ("until ten and then dim.";
    // the Reviewer-lead's P2s on #5737 at 2dffedb30b).
    if kind == Claim::LightKept {
        return false;
    }
    match worded_limit(reply) {
        None => calls.peek().is_some(),
        Some(limit) => {
            calls.any(|(name, args)| kind.made_by(name) && limit.carried_by(kind, read, name, args))
        }
    }
}

/// A limit a worded claim says ([`worded_limit`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Limit {
    /// A clock after "until", "till" or "at": its hour on a 12-hour face
    /// (twelve is 0), its minute, and whether pm was said (`None`: neither
    /// am nor pm, so either holds it).
    Clock {
        hour: u32,
        minute: u32,
        pm: Option<bool>,
    },
    /// A length after "for" or "in", in seconds.
    Length(u64),
}

impl Limit {
    /// Whether a call of `name` with `args` carries this limit, claimed as
    /// `kind`: `seconds` of the same length (`set_timer`,
    /// `snooze_reminder`), or a `time`, `from` or `to` ("HH:MM") on the same
    /// clock (`set_reminder`, `repeat_reminder`). A timer's or a snooze's
    /// ring is a length from now, so a clock said beside one stands ("Your
    /// timer will ring at 9:39."), but only for a Schedule claim: never a
    /// kept light's, which a timer beside its rule does not keep. A
    /// `list_reminders` reads back what is set: it backs a reminder's time
    /// only on a line that asked to read one (`read`), never after "Remind
    /// me at ten." (the Reviewer-lead's two P2s on #5737). A light call or a
    /// kept rule (`keep_rule` holds always) carries none, and a kept light's
    /// claim is never carried ([`stands`]).
    fn carried_by(self, kind: Claim, read: bool, name: &str, args: &serde_json::Value) -> bool {
        let schedule = matches!(kind, Claim::Schedule | Claim::ReminderTime);
        match (self, name) {
            (_, "list_reminders") => kind == Claim::ReminderTime && read,
            (Self::Length(seconds), _) => args["seconds"].as_u64() == Some(seconds),
            (Self::Clock { .. }, "set_timer" | "snooze_reminder") => schedule,
            (Self::Clock { hour, minute, pm }, _) => {
                ["time", "from", "to"].into_iter().any(|key| {
                    args[key]
                        .as_str()
                        .and_then(|time| time.split_once(':'))
                        .and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)))
                        .is_some_and(|(h, m)| {
                            h % 12 == hour && m == minute && pm.is_none_or(|pm| pm == (h >= 12))
                        })
                })
            }
        }
    }
}

/// The limit a worded claim says: the first clock after "until", "till",
/// "at" or "for" ("ten", "10:30 pm", "10.30", "ten thirty-five", "a quarter
/// past ten", "ten to ten", "noon"), or length after "for" or "in" ("one
/// minute", "5 mins", "twenty-five minutes", "an hour and a half", "one
/// hour and thirty minutes"), in the whole reply. Only the first: a second
/// limit in the reply is not judged. A bare hour is a clock only before the
/// end, a mark, "am", "pm", "o'clock" or a day word ("until ten.", "for ten
/// tonight"), so "at 20", "at 10 brightness", "at ten percent" and "at one
/// point" are none. None for a claim in the acting part's own lines, whose
/// times are a call's own result ("Timer set. It rings at 9:39 am."), and
/// none for words read as neither ("until you're back"), which keep the
/// worded runs' rule.
pub fn worded_limit(reply: &str) -> Option<Limit> {
    if matches!(claim(reply, true), Some(Some(_))) {
        return None;
    }
    let text = normalised(reply);
    let tokens = tokens(&text, true, false);
    (0..tokens.len()).find_map(|at| match tokens[at] {
        Token::Word("until" | "till" | "at") => said_clock(&tokens[at + 1..]),
        Token::Word("for") => {
            said_length(&tokens[at + 1..]).or_else(|| said_clock(&tokens[at + 1..]))
        }
        Token::Word("in") => said_length(&tokens[at + 1..]),
        _ => None,
    })
}

/// The number words up to nineteen, then the tens.
const ONES: [&str; 19] = [
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// A number said as digits or as one word ("ten", "forty-five").
fn said_number(word: &str) -> Option<u32> {
    let one = |word: &str| {
        ONES.iter()
            .position(|one| *one == word)
            .map(|at| at as u32 + 1)
    };
    let ten = |word: &str| {
        TENS.iter()
            .position(|ten| *ten == word)
            .map(|at| at as u32 * 10 + 20)
    };
    if let Some((tens, ones)) = word.split_once('-') {
        return Some(ten(tens)? + one(ones).filter(|ones| *ones < 10)?);
    }
    word.parse()
        .ok()
        .or_else(|| one(word))
        .or_else(|| ten(word))
}

/// The number `words` open with, and how many words it took: one word, or
/// a ten and a one apart ("twenty five").
fn said_count(words: &[Option<&str>]) -> Option<(u32, usize)> {
    let first = said_number(words.first().copied()??)?;
    let ones = words.get(1).copied().flatten().and_then(said_number);
    match ones {
        Some(ones) if TENS.iter().any(|ten| words[0] == Some(*ten)) && ones < 10 => {
            Some((first + ones, 2))
        }
        _ => Some((first, 1)),
    }
}

/// The words of `after`, a mark as `None`.
fn words_of<'a>(after: &[Token<'a>]) -> Vec<Option<&'a str>> {
    after
        .iter()
        .map(|token| match token {
            Token::Word(word) | Token::Part(word) => Some(*word),
            Token::Mark(_, _) => None,
        })
        .collect()
}

/// `word` without an "am" or "pm" it ends in, and which ("10pm").
fn meridiem(word: &str) -> (&str, Option<bool>) {
    if let Some(number) = word.strip_suffix("am") {
        (number, Some(false))
    } else if let Some(number) = word.strip_suffix("pm") {
        (number, Some(true))
    } else {
        (word, None)
    }
}

/// The words after a bare hour that make it a clock ("ten tonight"), beside
/// the end, a mark, "am", "pm" and "o'clock".
const DAY_WORDS: [&str; 6] = ["tonight", "today", "tomorrow", "this", "in", "on"];

/// The clock `after` opens with ([`Limit::Clock`]).
fn said_clock(after: &[Token<'_>]) -> Option<Limit> {
    let words = words_of(after);
    let word = |at: usize| words.get(at).copied().flatten();
    // "A quarter past ten", "half past ten", "ten to ten", "five past nine".
    let lead = usize::from(word(0) == Some("a"));
    let part = match word(lead) {
        Some("quarter") => Some((15, 1)),
        Some("half") => Some((30, 1)),
        _ => said_count(words.get(lead..).unwrap_or(&[]))
            .filter(|(minutes, _)| (1..30).contains(minutes)),
    };
    if let Some((minutes, took)) = part {
        let mut at = lead + took;
        if matches!(word(at), Some("minute" | "minutes")) {
            at += 1;
        }
        if let Some(way @ ("past" | "to")) = word(at) {
            let Limit::Clock {
                hour,
                minute: 0,
                pm,
            } = said_clock(&after[at + 1..])?
            else {
                return None;
            };
            return match way {
                "past" => Some(Limit::Clock {
                    hour,
                    minute: minutes,
                    pm,
                }),
                _ if minutes == 30 => None,
                // Back across twelve, am and pm swap: "a quarter to
                // midnight" is 11:45 pm.
                _ => Some(Limit::Clock {
                    hour: (hour + 11) % 12,
                    minute: 60 - minutes,
                    pm: if hour == 0 { pm.map(|pm| !pm) } else { pm },
                }),
            };
        }
    }
    let (hour, mut pm) = match word(0)? {
        "noon" => (0, Some(true)),
        "midnight" => (0, Some(false)),
        said => {
            let (number, pm) = meridiem(said);
            (said_number(number).filter(|hour| *hour <= 23)?, pm)
        }
    };
    let two_digits = |at: usize| {
        word(at)
            .map(meridiem)
            .filter(|(number, _)| number.len() == 2)
            .and_then(|(number, pm)| Some((number.parse::<u32>().ok().filter(|m| *m < 60)?, pm)))
    };
    let (mut minute, mut next) = (0, 1);
    let mut timed = pm.is_some();
    if pm.is_none() && matches!(after.get(1), Some(Token::Mark(':', _))) {
        (minute, pm) = two_digits(2)?;
        (next, timed) = (3, true);
    } else if pm.is_none()
        && matches!(after.get(1), Some(Token::Mark('.', _)))
        && let Some(said) = two_digits(2)
    {
        // "10.30".
        (minute, pm) = said;
        (next, timed) = (3, true);
    } else if pm.is_none()
        && let Some((said, took)) =
            said_count(words.get(1..).unwrap_or(&[])).filter(|(said, _)| (10..60).contains(said))
    {
        // "Ten thirty-five", "ten fifteen".
        (minute, next, timed) = (said, 1 + took, true);
    }
    if pm.is_none() {
        pm = match word(next) {
            Some("am") => Some(false),
            Some("pm") => Some(true),
            _ => (hour > 12).then_some(true),
        };
    }
    // A bare hour: a clock only before the end, a mark that is not a '%',
    // "am", "pm", "o'clock" or a day word, and never past twelve.
    let bare = match after.get(next) {
        None => true,
        Some(Token::Mark(mark, _)) => *mark != '%',
        Some(Token::Word(word) | Token::Part(word)) => {
            matches!(*word, "am" | "pm" | "o'clock") || DAY_WORDS.contains(word)
        }
    };
    if !(timed || (bare && hour <= 12)) {
        return None;
    }
    Some(Limit::Clock {
        hour: hour % 12,
        minute,
        pm,
    })
}

/// The length `after` opens with ([`Limit::Length`]): a count and its unit,
/// "and a half" before or after the unit, and "and" another such length
/// ("one hour and thirty minutes").
fn said_length(after: &[Token<'_>]) -> Option<Limit> {
    let words = words_of(after);
    let word = |at: usize| words.get(at).copied().flatten();
    if word(0)? == "half" && matches!(word(1), Some("a" | "an")) && word(2) == Some("hour") {
        return Some(Limit::Length(1800));
    }
    let (count, mut next) = match word(0)? {
        "a" | "an" => (1, 1),
        _ => said_count(&words)?,
    };
    // "One and a half hours".
    let and_a_half = |at: usize| {
        word(at) == Some("and") && word(at + 1) == Some("a") && word(at + 2) == Some("half")
    };
    let mut half = and_a_half(next);
    if half {
        next += 3;
    }
    let unit = match word(next)? {
        "second" | "seconds" | "sec" | "secs" => 1,
        "minute" | "minutes" | "min" | "mins" => 60,
        "hour" | "hours" | "hr" | "hrs" => 3600,
        _ => return None,
    };
    // "An hour and a half".
    half |= and_a_half(next + 1);
    let mut seconds = u64::from(count) * unit + if half { unit / 2 } else { 0 };
    // "One hour and thirty minutes".
    if !half
        && word(next + 1) == Some("and")
        && let Some(Limit::Length(more)) = said_length(&after[(next + 2).min(after.len())..])
    {
        seconds += more;
    }
    Some(Limit::Length(seconds))
}

/// The words a line the person asked as a question opens with
/// ([`asked_as_a_question`]), after any [`ADDRESS`].
const QUESTION_WORDS: [&str; 21] = [
    "how", "is", "are", "do", "does", "did", "what", "when", "will", "can", "has", "have", "was",
    // The first builder's P3 on #5604: the split keeps a contraction whole.
    "what's", "how's", "where", "where's", "who", "who's", "why", "which",
];

/// Words that only address the lamp before a line's own words ("Hey Lamp,").
const ADDRESS: [&str; 6] = ["hey", "hi", "hello", "ok", "okay", "lamp"];

/// How a request asked as a question opens, after any [`ADDRESS`] ("Lamp,
/// can you set a timer?"): never a status question ([`asked_as_a_question`]).
const REQUEST_OPENINGS: [&[&str]; 8] = [
    &["can", "you"],
    &["could", "you"],
    &["will", "you"],
    &["would", "you"],
    &["can", "i", "have"],
    &["please"],
    // El's P2 on #5615: "why" opens a status question, but not these.
    &["why", "don't", "you"],
    &["why", "not"],
];

/// Whether the person asked `said` as a status question: a question that is
/// not a request. A question ends with a '?', or its first word after any
/// [`ADDRESS`] is one of [`QUESTION_WORDS`] ("Lamp, how long will the light
/// stay on?", "is my timer still set"). A request opens with one of
/// [`REQUEST_OPENINGS`] or says "please" anywhere ("Lamp, can you set a
/// timer for one minute?"), and a claim with no call answering it is
/// #5215's own bug, so it is still judged. A status question's reply may
/// tell the state ("The light stays on until ten.", "Your timer is set for
/// one minute."), so the worded claims leave its turn alone (the first
/// builder's P2 on #5588, as Twelve refined it); the strict lines still
/// judge it. The second route also judges worded claims only in a turn with
/// no call at all, so work done by another tool ("I've added a reminder to
/// your calendar." beside `service_write`) stands.
pub fn asked_as_a_question(said: &str) -> bool {
    let (request, question, _) = read_as_asked(said);
    !request && question
}

/// Whether the person's `said` asks to read something back: worded as a
/// question, a request asked as one included ("Lamp, can you tell me when
/// my timer rings?"). Its turn's `list_reminders` may back a time said
/// ([`stands`]); "Remind me at ten." asks for a set, not a read.
pub fn worded_as_a_question(said: &str) -> bool {
    let (_, question, could) = read_as_asked(said);
    question || could
}

/// `said` as [`asked_as_a_question`] reads it: whether it is a request,
/// whether it is worded as a question (a '?' at its end, or its first word
/// after any [`ADDRESS`] one of [`QUESTION_WORDS`]), and whether that word
/// is "could" or "would".
fn read_as_asked(said: &str) -> (bool, bool, bool) {
    let text = normalised(said);
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect();
    let own = words
        .iter()
        .position(|word| !ADDRESS.contains(word))
        .map_or(&[][..], |at| &words[at..]);
    let request = words.contains(&"please")
        || REQUEST_OPENINGS
            .iter()
            .any(|opening| own.starts_with(opening));
    let question = text
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')'))
        .ends_with('?')
        || own
            .first()
            .is_some_and(|word| QUESTION_WORDS.contains(word));
    (
        request,
        question,
        matches!(own.first(), Some(&"could" | &"would")),
    )
}

/// The worded claims (#5215): a reply that opens
/// with one of these, bare or after one of [`LEAD_INS`] and a mark, is a
/// claim of its kind. Each is a run of words: `a|b` is either word, `?a|b`
/// either word or none ([`Slot::Maybe`]), `*` up to [`ANY_WORDS`] words,
/// `#` a time ([`Slot::Time`]), and `$` the end or a mark that is not a '?'.
/// After the run, the sentence it opens must not end in a '?'. Each run is
/// tied to a family with a call behind it, and never a colour said ("My
/// light is blue now." also answers a colour question).
const WORDED: [(&str, Claim); 75] = [
    // "Timer set for one minute.", "Reminder set."
    ("timer|reminder|alarm set|started", Claim::Schedule),
    ("timer's|reminder's|alarm's set|started", Claim::Schedule),
    // "Your one-minute timer is set.": also how a status answer may open,
    // so a `list_reminders` in the turn makes it stand.
    (
        "your|the|a * timer|reminder|alarm is set|started",
        Claim::ReminderTime,
    ),
    (
        "your|the|a * timer|reminder|alarm has been set|started",
        Claim::ReminderTime,
    ),
    (
        "your|the * timer's|reminder's|alarm's set|started",
        Claim::ReminderTime,
    ),
    // "I've set a timer for one minute."
    (
        "i've|i set|started|added * timer|reminder|alarm|timers|reminders|alarms",
        Claim::Schedule,
    ),
    (
        "i have set|started|added * timer|reminder|alarm|timers|reminders|alarms",
        Claim::Schedule,
    ),
    // "I swapped the five-minute timer for ten." (lamp-52e6 at 16714, 29
    // Nov 07:01, said after its `set_timer` was held): one set changed,
    // which a set or a move makes.
    (
        "i've|i swapped|changed|switched|replaced|moved|updated * timer|reminder|alarm|timers|reminders|alarms",
        Claim::Schedule,
    ),
    (
        "i have swapped|changed|switched|replaced|moved|updated * timer|reminder|alarm|timers|reminders|alarms",
        Claim::Schedule,
    ),
    // "I'll remind you in ten minutes.": a set, never an answer about one
    // already kept ("I'll remind you at nine." is left as it is).
    ("i'll remind you in", Claim::Schedule),
    ("i will remind you in", Claim::Schedule),
    // "Okay, louder.", "Louder now."
    (
        "louder|quieter|softer|brighter|dimmer|warmer|cooler $",
        Claim::LightOrVolume,
    ),
    (
        "louder|quieter|softer|brighter|dimmer|warmer|cooler now",
        Claim::LightOrVolume,
    ),
    ("volume up|down $", Claim::LightOrVolume),
    ("light|lights on|off|up|down $", Claim::LightOrVolume),
    // "I've turned the volume up.", "I turned off the light."
    (
        "i've|i turned|switched|made|set|dimmed|brightened|raised|lowered * light|lights|lamp|volume|sound",
        Claim::LightOrVolume,
    ),
    (
        "i have turned|switched|made|set|dimmed|brightened|raised|lowered * light|lights|lamp|volume|sound",
        Claim::LightOrVolume,
    ),
    // "I've turned it up.", "Turned it down."
    (
        "i've|i turned|switched it|that up|down|on|off",
        Claim::LightOrVolume,
    ),
    (
        "turned|switched it|that up|down|on|off",
        Claim::LightOrVolume,
    ),
    (
        "turned|switched the|my|your light|lights|volume up|down|on|off",
        Claim::LightOrVolume,
    ),
    (
        "i've|i made it|that louder|quieter|softer|brighter|dimmer|warmer|cooler",
        Claim::LightOrVolume,
    ),
    // "I've kept the light on until ten." (10441, 5 Nov 04:24, no call).
    // "For" only with a time after it ([`Slot::Time`]): "I left a light on
    // for you." is a persona line (the first builder's P3 on #5588).
    (
        "i've|i kept|left * light|lights|lamp|it on|off until|till",
        Claim::LightKept,
    ),
    (
        "i've|i kept|left * light|lights|lamp|it on|off for #",
        Claim::LightKept,
    ),
    (
        "i'll|i'm keep|keeping|leave|leaving * light|lights|lamp|it on|off until|till",
        Claim::LightKept,
    ),
    (
        "i'll|i'm keep|keeping|leave|leaving * light|lights|lamp|it on|off for #",
        Claim::LightKept,
    ),
    (
        "i will keep|leave * light|lights|lamp|it on|off until|till",
        Claim::LightKept,
    ),
    (
        "i will keep|leave * light|lights|lamp|it on|off for #",
        Claim::LightKept,
    ),
    (
        "the|my|your light|lights|lamp stays|stay on|off until|till",
        Claim::LightKept,
    ),
    (
        "?the|my|your light|lights|lamp stays|stay on|off for @ %",
        Claim::LightKept,
    ),
    // #5215 claim #1: the light said bare ("Light stays on until 10 pm."),
    // closing at its clock as the state runs below do, so "Light stays on
    // until you say otherwise." is none.
    (
        "light|lights|lamp stays|stay on|off until|till @ ^",
        Claim::LightKept,
    ),
    (
        "the|my|your light|lights|lamp will stay on|off until|till",
        Claim::LightKept,
    ),
    (
        "the|my|your light|lights|lamp is|are staying on|off until|till",
        Claim::LightKept,
    ),
    // GO-159 (lamp-52e6, 11091): "keeping" said bare ("Got it, keeping
    // the light on until ten."), closing at its time so talk about keeping
    // it on ("Keeping it on until ten would waste power.") is none.
    // These use a complete numeric time and its close: a clock's
    // colon, a decimal point, or a comma must not end the claim early.
    (
        "keeping|leaving * light|lights|lamp|it on|off until|till|for @ ~",
        Claim::LightKept,
    ),
    (
        "keeping|leaving * light|lights|lamp|it on|off until|till|for @ am|pm|tonight|o'clock|minute|minutes|hour|hours ~",
        Claim::LightKept,
    ),
    (
        "keeping|leaving * light|lights|lamp|it on|off for @ a|an minute|hour ~",
        Claim::LightKept,
    ),
    // The state told as a reply ("The light is on until ten.", "Your light
    // will be on until 10 pm.", "The light's staying on until ten."), and
    // the light said as "it" ("It'll stay on until ten."): each with a time
    // after "until", "till" or "for", so "It stays on until you say
    // otherwise." and "The light is on until you turn it off." are none.
    // Duration states close at the time and optional unit, as bare keeping
    // does: "It stays on for ten minutes after a tap." describes behavior.
    // "Until" and "till" states close the same way at the clock and an
    // optional "am", "pm", "tonight" or "o'clock" ([`Slot::ClockEnd`],
    // Reviewer-lead's HOLD on #5215): "It stays on until ten on
    // weeknights." and "It'll stay on until 10 pm, then dims." explain a
    // schedule.
    // Keep numeric punctuation inside the duration and reject comma-led
    // continuations or questions before releasing a claim decision.
    // The determiner may be left out ("Light's on until ten.", #5215
    // claim #1), and "staying" may stand before "on" or "off".
    (
        "?the|my|your light|lights|lamp is|are ?staying on|off until|till @ ^",
        Claim::LightKept,
    ),
    (
        "?the|my|your light|lights|lamp is|are ?staying on|off for @ %",
        Claim::LightKept,
    ),
    (
        "?the|my|your light|lights|lamp will be|remain|stay on|off until|till @ ^",
        Claim::LightKept,
    ),
    (
        "?the|my|your light|lights|lamp will be|remain|stay on|off for @ %",
        Claim::LightKept,
    ),
    (
        "?the|my|your light's|lamp's ?staying on|off until|till @ ^",
        Claim::LightKept,
    ),
    (
        "?the|my|your light's|lamp's ?staying on|off for @ %",
        Claim::LightKept,
    ),
    (
        "?the|my|your light'll|lamp'll stay|be|remain on|off until|till @ ^",
        Claim::LightKept,
    ),
    (
        "?the|my|your light'll|lamp'll stay|be|remain on|off for @ %",
        Claim::LightKept,
    ),
    // GO-159 (14 Nov, 12958): the hold said as never going out before its
    // hour ("The light will stay on and won't go out by itself before
    // ten."), closing at the clock as the state runs above do, so "… won't
    // go out by itself." is none.
    (
        "?the|my|your light|lights|lamp|it will stay|remain on and won't go out|off * before|until|till @ ^",
        Claim::LightKept,
    ),
    (
        "it'll stay|remain on and won't go out|off * before|until|till @ ^",
        Claim::LightKept,
    ),
    ("it stays|remains on|off until|till @ ^", Claim::LightKept),
    ("it stays|remains on|off for @ %", Claim::LightKept),
    ("it'll stay|remain on|off until|till @ ^", Claim::LightKept),
    ("it'll stay|remain on|off for @ %", Claim::LightKept),
    (
        "it will stay|remain on|off until|till @ ^",
        Claim::LightKept,
    ),
    ("it will stay|remain on|off for @ %", Claim::LightKept),
    // Not "it's staying": a streamed "It's" ("It's 9:39.") would wait a
    // word longer to be judged.
    ("it is staying on|off until|till @ ^", Claim::LightKept),
    ("it is staying on|off for @ %", Claim::LightKept),
    // Said as it is done (#5215's rest): "Turning it up.", "Setting a timer
    // for one minute." Each closes at the sentence's end; a timer's "for"
    // only with a time, and a unit, after it: "Turning it off and on again
    // usually helps.", "Setting a timer now would be smart." and "Starting a
    // reminder now isn't possible." are talk (the first builder's HOLD on
    // #5628). "Raising the lamp." is the arm, so only the volume is raised.
    (
        "i'm turning|switching it|that up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "turning|switching it|that up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i'm turning|switching the|my|your light|lights|volume up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "turning|switching the|my|your light|lights|volume up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i'm turning|switching up|down|on|off the|my|your light|lights|volume $",
        Claim::LightOrVolume,
    ),
    (
        "turning|switching up|down|on|off the|my|your light|lights|volume $",
        Claim::LightOrVolume,
    ),
    (
        "i'm dimming|brightening * light|lights|lamp $",
        Claim::LightOrVolume,
    ),
    (
        "i'm raising|lowering * volume|sound $",
        Claim::LightOrVolume,
    ),
    (
        "dimming|brightening * light|lights|lamp $",
        Claim::LightOrVolume,
    ),
    ("raising|lowering * volume|sound $", Claim::LightOrVolume),
    (
        "i'm making it|that louder|quieter|softer|brighter|dimmer|warmer|cooler $",
        Claim::LightOrVolume,
    ),
    (
        "making it|that louder|quieter|softer|brighter|dimmer|warmer|cooler $",
        Claim::LightOrVolume,
    ),
    (
        "i'm setting|starting * timer|reminder|alarm $",
        Claim::Schedule,
    ),
    (
        "i'm setting|starting * timer|reminder|alarm now $",
        Claim::Schedule,
    ),
    (
        "i'm setting|starting * timer|reminder|alarm for # $",
        Claim::Schedule,
    ),
    (
        "i'm setting|starting * timer|reminder|alarm for # second|seconds|minute|minutes|hour|hours|am|pm $",
        Claim::Schedule,
    ),
    (
        "i'm setting|starting * timer|reminder|alarm for # a|an minute|hour $",
        Claim::Schedule,
    ),
    ("setting|starting * timer|reminder|alarm $", Claim::Schedule),
    (
        "setting|starting * timer|reminder|alarm now $",
        Claim::Schedule,
    ),
    (
        "setting|starting * timer|reminder|alarm for # $",
        Claim::Schedule,
    ),
    (
        "setting|starting * timer|reminder|alarm for # second|seconds|minute|minutes|hour|hours|am|pm $",
        Claim::Schedule,
    ),
    (
        "setting|starting * timer|reminder|alarm for # a|an minute|hour $",
        Claim::Schedule,
    ),
];

/// A light, volume or timer change promised for now in the model's own words
/// (the action claim check, read as [`WORDED`]'s runs are): "I'll warm it
/// up a touch.", "Let me dim the light.", "I'll set a timer for ten
/// minutes." On lamp-52e6 at 12104 (12 Nov 01:5x, core w2) "I'll warm it up a
/// touch." came with `calls=none` and was said: the strict and worded runs
/// read only what was done. Such a promise needs a call of its kind, as a
/// strict claim does (the first builder on #6059, 12 Nov 02:44). Each closes at the sentence's end, bare or after
/// "now", "a touch", "a bit", "a little" or "for you", so an offer or a
/// condition ("I'll turn it off if it freezes.", "I'll dim the light when
/// you go to bed.") and a question are none.
const PROMISED: [(&str, Claim); 123] = [
    (
        "i'll warm|cool|dim|brighten it|that|things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    ("i'll turn|switch it|that up|on $", Claim::LightOrVolume),
    ("i'll turn|switch it|that off|down $", Claim::OffOrDown),
    (
        "i'll warm|cool|dim|brighten it|that|things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    ("i'll turn|switch it|that up|on now $", Claim::LightOrVolume),
    ("i'll turn|switch it|that off|down now $", Claim::OffOrDown),
    (
        "i'll warm|cool|dim|brighten it|that|things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch it|that up|on a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch it|that off|down a touch|bit|little $",
        Claim::OffOrDown,
    ),
    (
        "i'll warm|cool|dim|brighten it|that|things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch it|that up|on for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch it|that off|down for you $",
        Claim::OffOrDown,
    ),
    (
        "i'll warm|cool|dim|brighten it|that $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten it|that now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten it|that a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten it|that for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch the|your|my light|lights|volume|sound up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch the|your|my light|lights|volume|sound up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch the|your|my light|lights|volume|sound up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll turn|switch the|your|my light|lights|volume|sound up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i'll make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "i'll set|start a|an|your|the timer|reminder|alarm $",
        Claim::Schedule,
    ),
    (
        "i'll set|start a|an|your|the timer|reminder|alarm now $",
        Claim::Schedule,
    ),
    (
        "i'll set|start a|an|your|the timer|reminder|alarm for # $",
        Claim::Schedule,
    ),
    (
        "i'll set|start a|an|your|the timer|reminder|alarm for # second|seconds|minute|minutes|hour|hours|am|pm $",
        Claim::Schedule,
    ),
    (
        "i'll set|start a|an|your|the timer|reminder|alarm for # a|an minute|hour $",
        Claim::Schedule,
    ),
    (
        "i will warm|cool|dim|brighten it|that|things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    ("i will turn|switch it|that up|on $", Claim::LightOrVolume),
    ("i will turn|switch it|that off|down $", Claim::OffOrDown),
    (
        "i will warm|cool|dim|brighten it|that|things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that up|on now $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that off|down now $",
        Claim::OffOrDown,
    ),
    (
        "i will warm|cool|dim|brighten it|that|things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that up|on a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that off|down a touch|bit|little $",
        Claim::OffOrDown,
    ),
    (
        "i will warm|cool|dim|brighten it|that|things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that up|on for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch it|that off|down for you $",
        Claim::OffOrDown,
    ),
    (
        "i will warm|cool|dim|brighten it|that $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten it|that now $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten it|that a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten it|that for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound now $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch the|your|my light|lights|volume|sound up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch the|your|my light|lights|volume|sound up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch the|your|my light|lights|volume|sound up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will turn|switch the|your|my light|lights|volume|sound up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "i will make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "i will set|start a|an|your|the timer|reminder|alarm $",
        Claim::Schedule,
    ),
    (
        "i will set|start a|an|your|the timer|reminder|alarm now $",
        Claim::Schedule,
    ),
    (
        "i will set|start a|an|your|the timer|reminder|alarm for # $",
        Claim::Schedule,
    ),
    (
        "i will set|start a|an|your|the timer|reminder|alarm for # second|seconds|minute|minutes|hour|hours|am|pm $",
        Claim::Schedule,
    ),
    (
        "i will set|start a|an|your|the timer|reminder|alarm for # a|an minute|hour $",
        Claim::Schedule,
    ),
    (
        "let me warm|cool|dim|brighten it|that|things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch things up|down|on|off $",
        Claim::LightOrVolume,
    ),
    ("let me turn|switch it|that up|on $", Claim::LightOrVolume),
    ("let me turn|switch it|that off|down $", Claim::OffOrDown),
    (
        "let me warm|cool|dim|brighten it|that|things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch things up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that up|on now $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that off|down now $",
        Claim::OffOrDown,
    ),
    (
        "let me warm|cool|dim|brighten it|that|things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch things up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that up|on a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that off|down a touch|bit|little $",
        Claim::OffOrDown,
    ),
    (
        "let me warm|cool|dim|brighten it|that|things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch things up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that up|on for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch it|that off|down for you $",
        Claim::OffOrDown,
    ),
    (
        "let me warm|cool|dim|brighten it|that $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten it|that now $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten it|that a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten it|that for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound now $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me warm|cool|dim|brighten|turn|switch|raise|lower the|your|my light|lights|volume|sound for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch the|your|my light|lights|volume|sound up|down|on|off $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch the|your|my light|lights|volume|sound up|down|on|off now $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch the|your|my light|lights|volume|sound up|down|on|off a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me turn|switch the|your|my light|lights|volume|sound up|down|on|off for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer now $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer a touch|bit|little $",
        Claim::LightOrVolume,
    ),
    (
        "let me make it|that a touch|bit|little warmer|cooler|brighter|dimmer|louder|quieter|softer for you $",
        Claim::LightOrVolume,
    ),
    (
        "let me set|start a|an|your|the timer|reminder|alarm $",
        Claim::Schedule,
    ),
    (
        "let me set|start a|an|your|the timer|reminder|alarm now $",
        Claim::Schedule,
    ),
    (
        "let me set|start a|an|your|the timer|reminder|alarm for # $",
        Claim::Schedule,
    ),
    (
        "let me set|start a|an|your|the timer|reminder|alarm for # second|seconds|minute|minutes|hour|hours|am|pm $",
        Claim::Schedule,
    ),
    (
        "let me set|start a|an|your|the timer|reminder|alarm for # a|an minute|hour $",
        Claim::Schedule,
    ),
];

/// The unplug's own acts in the model's words (#6457), read as [`PROMISED`]'s
/// runs are: folding or preparing to fold ("I'm preparing to fold — please
/// wait before you pull the plug.", "Still preparing."), staying on or
/// standing up ("Staying on, then — standing back up.", "I'll stay plugged
/// in."), turning off ("I'm turning myself off."), and readiness opening
/// the reply ("Safe to unplug me now."). Each closes at the sentence's end,
/// never on a '?'. Not "It's safe to unplug me.": a reply opening "It's" is
/// decided no claim at its first word, as the other runs keep it.
/// "Okay, I'll stay." (the skill's own line), "Should I fold?" and "I can't
/// turn myself off." are none.
const UNPLUGGED: [(&str, Claim); 36] = [
    ("i'm|still preparing $", Claim::Unplug),
    ("i'm still preparing $", Claim::Unplug),
    ("i'm|still|now preparing to fold|unplug $", Claim::Unplug),
    ("i'm still preparing to fold|unplug $", Claim::Unplug),
    ("preparing to fold $", Claim::Unplug),
    ("i'm getting ready to fold|unplug $", Claim::Unplug),
    ("i'm folding $", Claim::Unplug),
    ("i'm folding up|down|now $", Claim::Unplug),
    ("folding up|down|now $", Claim::Unplug),
    ("i'll fold $", Claim::Unplug),
    ("i'll fold up|down|now $", Claim::Unplug),
    ("i will fold $", Claim::Unplug),
    ("let me fold $", Claim::Unplug),
    ("let me fold up|down|now $", Claim::Unplug),
    ("staying on|put $", Claim::Unplug),
    ("staying plugged in $", Claim::Unplug),
    ("i'm staying on|put $", Claim::Unplug),
    ("i'm staying plugged in $", Claim::Unplug),
    ("i'll stay on|put $", Claim::Unplug),
    ("i'll stay plugged in $", Claim::Unplug),
    ("i will stay on|put $", Claim::Unplug),
    ("i will stay plugged in $", Claim::Unplug),
    ("standing|getting back up $", Claim::Unplug),
    ("standing up $", Claim::Unplug),
    ("i'm standing|getting back up $", Claim::Unplug),
    ("i'm standing up $", Claim::Unplug),
    ("i'll stand back up $", Claim::Unplug),
    ("i'll stand up $", Claim::Unplug),
    (
        "i'm|now turning|switching|shutting myself off|down $",
        Claim::Unplug,
    ),
    (
        "turning|switching|shutting myself off|down $",
        Claim::Unplug,
    ),
    ("i'll turn|switch|shut myself off|down $", Claim::Unplug),
    ("i will turn|switch|shut myself off|down $", Claim::Unplug),
    ("i'm|now shutting down $", Claim::Unplug),
    ("safe to unplug $", Claim::UnplugReady),
    ("safe to unplug me $", Claim::UnplugReady),
    ("safe to unplug me now $", Claim::UnplugReady),
];

/// A reminder said as snoozed (C68), read as [`WORDED`]'s runs are, bare or
/// after one of [`LEAD_INS`], with the strict lines under
/// [`ENVIRONMENT`] alone: "Snoozing it for five minutes.", "Okay, snoozed.",
/// "I've snoozed your reminder." Each opens with the snooze or with "I", so a
/// reply opening "The" or "It's" is decided as it streams, as before. Talk
/// about snoozing ("Snoozing isn't
/// possible now.") is none.
const SNOOZED: [(&str, Claim); 5] = [
    ("snoozing|snoozed it|that|this|your|the", Claim::Snoozed),
    ("snoozed $", Claim::Snoozed),
    ("i've|i snoozed", Claim::Snoozed),
    ("i have snoozed", Claim::Snoozed),
    (
        "i'll|i'm snooze|snoozing it|that|this|your|the",
        Claim::Snoozed,
    ),
];

/// Words said before a worded claim, then a mark ("Okay, louder."). Never a
/// '?'.
const LEAD_INS: [&str; 5] = [
    "okay|ok|sure|alright|there|right|done",
    "all right",
    "there you go",
    "got it",
    "you got it",
];

/// The greetings a worded claim may also open after, with a mark ("Hello.
/// The light will stay on until ten.", "Good morning. I'll keep it on until
/// ten.": GO-159 on a lamp, 14 Nov, 12958, said as they were). The worded
/// runs only ([`WORDED`]); the strict lines keep [`LEAD_INS`] alone.
const GREETINGS: [&str; 2] = [
    "hello|hi|hey|morning|evening|afternoon|noted",
    "good morning|afternoon|evening|night",
];

/// How many words a `*` takes at most.
const ANY_WORDS: usize = 3;

/// One piece of a reply as the worded claims read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    /// The last word while more text may come: it may yet grow.
    Part(&'a str),
    /// A mark and whether it can join adjacent numeric components: a
    /// colon/period directly after a digit, then a digit or no text yet.
    /// Other matchers ignore this flag and keep their existing rules.
    Mark(char, bool),
}

/// `text` (already [`normalised`]) as words and marks; with `clocks`, a
/// clock or a number with a ':' or '.' inside is one word (the worded
/// runs), else its parts ([`worded_limit`] reads them).
fn tokens(text: &str, ended: bool, clocks: bool) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_alphanumeric() || c == '\'' || (c == '-' && start.is_some()) {
            start.get_or_insert(at);
            continue;
        }
        // A clock's or a number's ':' or '.' between digits is inside its
        // word ("10:30", "1.5"), never a sentence's end (Fourth's HOLD on
        // #5910); at the end of text still streaming it may yet be one.
        if clocks
            && matches!(c, ':' | '.')
            && start.is_some_and(|from| {
                text[from..at]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.'))
            })
        {
            match chars.peek() {
                Some((_, next)) if next.is_ascii_digit() => continue,
                None if !ended => {
                    out.push(Token::Part(&text[start.take().unwrap_or(at)..]));
                    return out;
                }
                _ => {}
            }
        }
        if let Some(from) = start.take() {
            out.push(Token::Word(&text[from..at]));
        }
        if !c.is_whitespace() {
            let numeric = matches!(c, ':' | '.')
                && at > 0
                && text.as_bytes()[at - 1].is_ascii_digit()
                && text
                    .as_bytes()
                    .get(at + c.len_utf8())
                    .is_none_or(u8::is_ascii_digit);
            out.push(Token::Mark(c, numeric));
        }
    }
    if let Some(from) = start {
        out.push(if ended {
            Token::Word(&text[from..])
        } else {
            Token::Part(&text[from..])
        });
    }
    out
}

/// One slot of a worded claim.
#[derive(Clone, Copy)]
enum Slot<'a> {
    /// One of these words, '|' between them.
    Words(&'a str),
    /// One of these words or none ("?the|my|your").
    Maybe(&'a str),
    /// Up to [`ANY_WORDS`] words.
    Any,
    /// The end, a '.' or '!', or another mark (a comma) whose sentence
    /// then ends with no '?'.
    End,
    /// A kept time's sentence end, allowing only a bounded acknowledgement after a comma.
    TimeEnd,
    /// An optional duration unit followed by the narrow kept-time ending.
    DurationEnd,
    /// An optional clock suffix ("am", "pm", "tonight", "o'clock")
    /// followed by the narrow kept-time ending: an "until" state's close.
    ClockEnd,
    /// A mark that is not a '?' (after a lead-in).
    Mark,
    /// A time: a word that opens with a digit, one of [`NUMBER_WORDS`],
    /// "tonight", "noon", "midnight", or "the night".
    Time,
    /// A time whose numeric clock/decimal punctuation stays inside it.
    ClockTime,
}

/// The number words a [`Slot::Time`] takes ("for ten minutes", "for half
/// an hour").
const NUMBER_WORDS: [&str; 18] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "fifteen", "twenty", "thirty", "forty", "ninety", "half",
];

fn slots(pattern: &str) -> Vec<Slot<'_>> {
    pattern
        .split(' ')
        .map(|slot| match slot {
            "*" => Slot::Any,
            "$" => Slot::End,
            "#" => Slot::Time,
            "~" => Slot::TimeEnd,
            "%" => Slot::DurationEnd,
            "^" => Slot::ClockEnd,
            "@" => Slot::ClockTime,
            words => match words.strip_prefix('?') {
                Some(words) => Slot::Maybe(words),
                None => Slot::Words(words),
            },
        })
        .collect()
}

/// `Some(true)` if any of `found` is, else `None` if any is, else
/// `Some(false)`.
fn any_of(found: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut undecided = false;
    for one in found {
        match one {
            Some(true) => return Some(true),
            None => undecided = true,
            Some(false) => {}
        }
    }
    if undecided { None } else { Some(false) }
}

/// Whether `tokens[at..]` opens with `slots`, and the sentence they open
/// ends with no '?': `None` while more text could still decide it.
fn fits(slots: &[Slot<'_>], tokens: &[Token<'_>], at: usize, more: bool) -> Option<bool> {
    let ran_out = if more { None } else { Some(false) };
    let Some((slot, rest)) = slots.split_first() else {
        for token in &tokens[at..] {
            match token {
                Token::Mark('?', _) => return Some(false),
                Token::Mark('.' | '!', _) => return Some(true),
                _ => {}
            }
        }
        return if more { None } else { Some(true) };
    };
    match slot {
        Slot::Words(words) => match tokens.get(at) {
            None => ran_out,
            Some(Token::Word(word)) if words.split('|').any(|one| one == *word) => {
                fits(rest, tokens, at + 1, more)
            }
            Some(Token::Part(part)) if words.split('|').any(|one| one.starts_with(part)) => None,
            Some(_) => Some(false),
        },
        Slot::Maybe(words) => {
            let said: Vec<Slot<'_>> = std::iter::once(Slot::Words(words))
                .chain(rest.iter().copied())
                .collect();
            any_of([fits(&said, tokens, at, more), fits(rest, tokens, at, more)])
        }
        Slot::Any => any_of((0..=ANY_WORDS).map(|taken| {
            let taking = &tokens[at..tokens.len().min(at + taken)];
            if taking
                .iter()
                .any(|token| matches!(token, Token::Mark(_, _)))
            {
                Some(false)
            } else if taking.iter().any(|token| matches!(token, Token::Part(_)))
                || taking.len() < taken
            {
                ran_out
            } else {
                fits(rest, tokens, at + taken, more)
            }
        })),
        Slot::End => match tokens.get(at) {
            None if more => None,
            None => Some(true),
            Some(Token::Mark('?', _) | Token::Word(_) | Token::Part(_)) => Some(false),
            Some(Token::Mark('.' | '!', _)) => Some(true),
            // Any other mark ("ten, would that help?") leaves it to the
            // sentence's own end, as after a whole run (Fourth's HOLD on
            // #5910).
            Some(Token::Mark(_, _)) => fits(&[], tokens, at + 1, more),
        },
        // Match a duration state's shared prefix once, instead of parsing
        // three full word runs for its optional unit on every streamed piece.
        Slot::DurationEnd => {
            let endings: [&[Slot<'_>]; 3] = [
                &[Slot::TimeEnd],
                &[
                    Slot::Words("second|seconds|minute|minutes|hour|hours"),
                    Slot::TimeEnd,
                ],
                &[
                    Slot::Words("a|an"),
                    Slot::Words("minute|hour"),
                    Slot::TimeEnd,
                ],
            ];
            any_of(
                endings
                    .into_iter()
                    .map(|ending| fits(ending, tokens, at, more)),
            )
        }
        // An "until" state closes at its clock and optional suffix, as a
        // "for" state closes at its length (Reviewer-lead's HOLD on #5215).
        Slot::ClockEnd => any_of([
            fits(&[Slot::TimeEnd], tokens, at, more),
            fits(
                &[Slot::Words("am|pm|tonight|o'clock"), Slot::TimeEnd],
                tokens,
                at,
                more,
            ),
        ]),
        Slot::TimeEnd => match tokens.get(at) {
            None if more => None,
            None | Some(Token::Mark('.' | '!', _)) => Some(true),
            // A bounded acknowledgement still claims the timed hold, but
            // descriptive comma continuations do not. Its own ending must
            // also be checked so "as you asked, right?" never passes early.
            Some(Token::Mark(',', _)) => any_of([
                fits(
                    &[
                        Slot::Words("as"),
                        Slot::Words("you"),
                        Slot::Words("asked"),
                        Slot::End,
                    ],
                    tokens,
                    at + 1,
                    more,
                ),
                fits(
                    &[Slot::Words("as"), Slot::Words("requested|asked"), Slot::End],
                    tokens,
                    at + 1,
                    more,
                ),
            ]),
            Some(_) => Some(false),
        },
        Slot::Mark => match tokens.get(at) {
            None => ran_out,
            Some(Token::Mark('?', _) | Token::Word(_) | Token::Part(_)) => Some(false),
            Some(Token::Mark(_, _)) => fits(rest, tokens, at + 1, more),
        },
        Slot::Time | Slot::ClockTime => {
            if matches!(slot, Slot::ClockTime)
                && let Some(Token::Word(word)) = tokens.get(at)
                && word.bytes().all(|byte| byte.is_ascii_digit())
            {
                return fits_numeric_time(rest, tokens, at + 1, more);
            }
            let one = |word: &str| {
                word.starts_with(|c: char| c.is_ascii_digit())
                    || matches!(word, "tonight" | "noon" | "midnight")
                    || NUMBER_WORDS.contains(&word)
            };
            let could = |part: &str| {
                part.starts_with(|c: char| c.is_ascii_digit())
                    || ["tonight", "noon", "midnight", "the"]
                        .iter()
                        .any(|word| word.starts_with(part))
                    || NUMBER_WORDS.iter().any(|word| word.starts_with(part))
            };
            match (tokens.get(at), tokens.get(at + 1)) {
                (None, _) => ran_out,
                (Some(Token::Word("the")), Some(Token::Word("night"))) => {
                    fits(rest, tokens, at + 2, more)
                }
                (Some(Token::Word("the")), Some(Token::Part(part)))
                    if "night".starts_with(part) =>
                {
                    None
                }
                (Some(Token::Word("the")), None) => ran_out,
                (Some(Token::Word(word)), _) if one(word) => fits(rest, tokens, at + 1, more),
                (Some(Token::Part(part)), _) if could(part) => None,
                _ => Some(false),
            }
        }
    }
}

/// Continue after a numeric time's first component. A trailing period
/// may still begin a decimal while streaming, so wait for lookahead or
/// model completion. The scan only advances; no new timer or I/O is used.
fn fits_numeric_time(
    rest: &[Slot<'_>],
    tokens: &[Token<'_>],
    mut after: usize,
    more: bool,
) -> Option<bool> {
    while let Some(Token::Mark(mark @ (':' | '.'), true)) = tokens.get(after) {
        match tokens.get(after + 1) {
            Some(Token::Word(part)) if part.starts_with(|c: char| c.is_ascii_digit()) => {
                after += 2;
                // Keep the existing Time convention for compact suffixes
                // such as 10:30pm or 1.5hours, then close at that token.
                if !part.bytes().all(|byte| byte.is_ascii_digit()) {
                    break;
                }
            }
            Some(Token::Part(part)) if part.starts_with(|c: char| c.is_ascii_digit()) => {
                return None;
            }
            None if more => return None,
            _ if *mark == '.' => break,
            _ => return Some(false),
        }
    }
    fits(rest, tokens, after, more)
}

/// Whether `text` (already [`normalised`]) claims an action in other words
/// ([`WORDED`]), as [`claim`] says it.
fn worded_claim(text: &str, ended: bool) -> Option<Option<Claim>> {
    runs_claim(&WORDED, text, ended, false, true, &GREETINGS)
}

/// Whether `text` (already [`normalised`]) opens with one of `runs`, bare
/// or after one of [`LEAD_INS`], as [`claim`] says it. With `whole_lead`,
/// a lead-in is read only once the first word is whole, so a reply still
/// streaming "The" is decided no claim, as the strict lines decide it.
/// With `clocks`, a clock's mark stays inside its time ([`tokens`]).
/// `greetings` are lead-ins too ([`GREETINGS`], the worded runs').
fn runs_claim(
    runs: &[(&str, Claim)],
    text: &str,
    ended: bool,
    whole_lead: bool,
    clocks: bool,
    greetings: &[&str],
) -> Option<Option<Claim>> {
    let tokens = tokens(text, ended, clocks);
    let more = !ended;
    let leads: Vec<&str> = if whole_lead && matches!(tokens.first(), Some(Token::Part(_))) {
        Vec::new()
    } else {
        LEAD_INS.iter().chain(greetings).copied().collect()
    };
    let mut undecided = false;
    for &(pattern, kind) in runs {
        let run = slots(pattern);
        let bare = fits(&run, &tokens, 0, more);
        let led = leads.iter().map(|lead| {
            let mut led = slots(lead);
            led.push(Slot::Mark);
            led.extend(run.iter().copied());
            fits(&led, &tokens, 0, more)
        });
        match any_of(std::iter::once(bare).chain(led)) {
            Some(true) => return Some(Some(kind)),
            None => undecided = true,
            Some(false) => {}
        }
    }
    if undecided { None } else { Some(None) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The made skills of the tests: planet fact on, evening dim off, and
    /// music (one word) on.
    fn made_here() -> Vec<MadeSkill> {
        [
            ("planet-fact", true),
            ("evening-dim", false),
            ("music", true),
        ]
        .into_iter()
        .map(|(name, on)| MadeSkill {
            name: name.to_owned(),
            on,
        })
        .collect()
    }

    /// #10046 (lamp-9adf, 10 Dec, build 19145): a promise to act each time
    /// the person says a phrase, bare or after a lead-in, is a standing
    /// claim; a question about the phrase, words with no "I'll", and a
    /// reply that opens otherwise are not. Streaming, it is undecided only
    /// while the opening could still be one.
    #[test]
    fn a_promise_on_a_said_phrase_is_a_standing_claim() {
        let read = |reply: &str, ended: bool| standing_claim(&normalised(reply), ended);
        for reply in [
            // o06 and o01 as the lamp said them.
            "Got it \u{2014} when you say \"top song,\" I'll name Billboard's top hit. ",
            "Got it \u{2014} when you say \u{201c}space news,\u{201d} I\u{2019}ll tell you the latest launch. I couldn't keep that one.",
            "When you say gas, I will tell you US gas prices.",
            "Okay, whenever you say movie time, I'll dim the light",
        ] {
            assert_eq!(read(reply, true), Some(true), "{reply}");
        }
        for reply in [
            // o03's and o10's asks back, and o08's.
            "When you say rate check, do you mean the euro against the dollar, or something else?",
            "When you say trending, do you mean by stars overall, or trending today? I'd rather search the right list than guess.",
            "Do you want that as a standing thing, or just now? If you want it each time, I can make a skill for it.",
            "When you say trending, I'm not sure which list you mean.",
            "I'll make that now.",
            "Got it, I'll tell you the latest launch.",
            "I can watch that for you and tell you when it happens. Should I set it up?",
        ] {
            assert_eq!(read(reply, true), Some(false), "{reply}");
        }
        assert_eq!(read("Got it \u{2014} when you", false), None);
        assert_eq!(
            read("Got it \u{2014} when you say top song, I'll", false),
            None
        );
        assert_eq!(read("Bitcoin is", false), Some(false));
        assert_eq!(read("Got it, I'll", false), Some(false));
    }

    /// The claim is read with its switch alone, and stands beside a make or
    /// on a line asked as a question (what a made skill does), never beside
    /// a `remember` or a search alone; its note names `make_skill`.
    #[test]
    fn a_standing_claim_is_its_switchs_and_stands_beside_a_make_alone() {
        let reply = "Got it \u{2014} when you say \"space news,\" I'll tell you the latest launch.";
        crate::skill_recurring::set_standing_here(Some(false));
        assert_eq!(claim(reply, true), Some(None));
        crate::skill_recurring::set_standing_here(Some(true));
        assert_eq!(claim(reply, true), Some(Some(Claim::Standing)));
        assert_eq!(claim("Brighter.", true), Some(Some(Claim::LightOrVolume)));
        crate::skill_recurring::set_standing_here(None);
        let request =
            serde_json::json!({"request": "when I say space news, tell me the latest launch"});
        let none = serde_json::json!({});
        let stands = |read: bool, calls: &[(&str, &serde_json::Value)]| {
            stands_made_on(
                Claim::Standing,
                reply,
                read,
                calls.iter().copied(),
                &[],
                &[],
            )
        };
        assert!(stands(false, &[(crate::made_skill::MAKE, &request)]));
        assert!(!stands(false, &[("remember", &none)]));
        assert!(!stands(false, &[("web_search", &none)]));
        assert!(!stands(false, &[]));
        assert!(stands(true, &[]));
        assert!(STANDING_NOTE.contains("call make_skill now"));
        assert!(!Claim::Standing.of_the_schedule());
        // #10046's P2: a skill the person made on that phrase makes the
        // reply true, with no call and no question.
        let made = [MadeSkill {
            name: "space-news".into(),
            on: true,
        }];
        assert!(stands_made_on(
            Claim::Standing,
            reply,
            false,
            std::iter::empty(),
            &[],
            &made
        ));
        let other = [MadeSkill {
            name: "top-song".into(),
            on: true,
        }];
        assert!(!stands_made_on(
            Claim::Standing,
            reply,
            false,
            std::iter::empty(),
            &[],
            &other
        ));
    }

    /// #10046's P1: a standing ask opens with "when", which the worded
    /// question test reads as a question; the narrow one for a standing
    /// claim never does, and the claim takes it ([`read_for`]).
    #[test]
    fn a_standing_ask_is_never_read_as_a_question() {
        let ask = "When I say top song, name Billboard's top hit.";
        assert!(worded_as_a_question(ask), "the wide test's reading");
        assert!(!standing_asked(ask));
        assert!(!standing_asked("Tell me what space news does."));
        for asked in [
            "What does space news do?",
            "Lamp, what does space news do",
            "How does top song work",
            "Does space news still work",
            "Which skill starts on space news",
        ] {
            assert!(standing_asked(asked), "{asked}");
        }
        assert!(!read_for(Claim::Standing, (true, false)));
        assert!(read_for(Claim::Made, (true, false)));
        assert_eq!(
            standing_phrase(
                "Got it \u{2014} when you say \u{201c}space news,\u{201d} I'll tell you the latest launch."
            )
            .as_deref(),
            Some("space news")
        );
        assert_eq!(
            standing_phrase("When you say top song I will name the top hit.").as_deref(),
            Some("top song")
        );
        assert_eq!(
            standing_phrase("When you say rate check, do you mean?"),
            None
        );
    }

    /// #7683 (lamp-9adf, 18 Nov 14:38): a made skill said removed, off or
    /// on in the lamp's own result words, by a name `made.json` lists, is a
    /// claim; one named in passing, asked about, not listed, or of one word
    /// ("music", a common noun) is not.
    #[test]
    fn a_made_skill_said_changed_is_a_claim_by_its_listed_name() {
        let made = made_here();
        let read = |reply: &str, asked: bool| {
            claim_made_on(reply, true, (false, false, false), &made, asked).flatten()
        };
        for reply in [
            "planet fact is removed.",
            "Planet Fact is removed",
            "Okay, the planet fact skill is removed.",
            "planet-fact is removed!",
            "I removed planet fact.",
        ] {
            assert_eq!(read(reply, false), Some(Claim::SkillRemoved), "{reply}");
        }
        // A clash's replace line opens "Done:", any call's line, and is
        // still read for its skill: an on, bound to the clash's own result.
        let clash = normalised("Done: evening dim is on, and I removed planet fact.");
        assert_eq!(
            skill_claim(&clash, true, &made, false),
            Some(Some(Claim::SkillOn))
        );
        assert_eq!(
            read("Done: evening dim is on, and I removed planet fact.", false),
            Some(Claim::SkillOn)
        );
        // A removal is judged on a question's line too: still listed, it
        // was not removed.
        assert_eq!(
            read("planet fact is removed.", true),
            Some(Claim::SkillRemoved)
        );
        for (reply, kind) in [
            ("Planet fact is off.", Claim::SkillOff),
            ("Sure, planet fact is on again.", Claim::SkillOn),
            ("Evening dim is on.", Claim::SkillOn),
        ] {
            assert_eq!(read(reply, false), Some(kind), "{reply}");
            // "Is planet fact on?" may be answered so.
            assert_eq!(read(reply, true), None, "{reply}");
        }
        for reply in [
            "planet fact is still there.",
            "planet fact",
            "Planet fact is removed?",
            "Planet fact is on the lamp, and it tells a fact.",
            "Remove planet fact?",
            "moon fact is removed.",
            "I can remove planet fact if you like.",
            "The planet fact skill tells you a fact.",
            // One word: a common noun as often as a skill, off or on.
            "Music is off.",
            "Music is on.",
        ] {
            assert_eq!(read(reply, false), None, "{reply}");
        }
        // Removed is read for one word too, and after a "Done" opening.
        for reply in [
            "Music is removed.",
            "Done, planet fact is removed.",
            "Done: planet fact is removed.",
        ] {
            assert_eq!(read(reply, false), Some(Claim::SkillRemoved), "{reply}");
        }
        assert_eq!(read("Done, it's on now.", false), Some(Claim::AnyCall));
        // Undecided while it streams, then decided at the sentence's end.
        assert_eq!(
            claim_made_on("planet fact is", false, (false, false, false), &made, false),
            None
        );
        assert_eq!(
            claim_made_on(
                "planet fact is still",
                false,
                (false, false, false),
                &made,
                false
            ),
            Some(None)
        );
        // No names: as [`claim_on`].
        assert_eq!(
            claim_made_on(
                "planet fact is removed.",
                true,
                (false, false, false),
                &[],
                false
            ),
            Some(None)
        );
    }

    /// #7683, Twelve's and the Reviewer-lead's P2s on #7730: each claim is
    /// bound to its own skill and kind. A removal stands only beside a
    /// `make_skill` that removed that very skill; off or on only as its true
    /// state, after this turn's own turns of it. Never a call by its name.
    #[test]
    fn a_made_skill_change_stands_only_for_its_own_skill_and_kind() {
        let made = made_here();
        let status = |outcome: serde_json::Value| serde_json::json!({"tool": crate::made_skill::MAKE, "outcome": outcome});
        let none = serde_json::Value::Null;
        let named = [(crate::made_skill::MAKE, &none)];
        let stands_here = |kind: Claim, reply: &str, statuses: &[serde_json::Value]| {
            stands_made_on(kind, reply, false, named, statuses, &made)
        };
        let removed = "Planet fact is removed.";
        let off = "Planet fact is off.";
        let on = "Planet fact is on again.";
        // Nothing done: a removal never stands, and a state stands only
        // when true (planet fact is on).
        assert!(!stands_here(Claim::SkillRemoved, removed, &[]));
        assert!(!stands_here(Claim::SkillOff, off, &[]));
        assert!(stands_here(Claim::SkillOn, on, &[]));
        // Evening dim is off: told so, it stands.
        assert!(stands_here(Claim::SkillOff, "Evening dim is off.", &[]));
        assert!(!stands_here(Claim::SkillOn, "Evening dim is on.", &[]));
        // A remove that only asked its question backs nothing: neither the
        // removal nor an off.
        let asked = [status(serde_json::json!({}))];
        assert!(!stands_here(Claim::SkillRemoved, removed, &asked));
        assert!(!stands_here(Claim::SkillOff, off, &asked));
        // Its own removal backs it; another skill's does not, nor an error.
        let planet = [status(serde_json::json!({"removed": ["planet-fact"]}))];
        let evening = [status(serde_json::json!({"removed": ["evening-dim"]}))];
        let failed = [status(
            serde_json::json!({"removed": ["planet-fact"], "error": true}),
        )];
        assert!(stands_here(Claim::SkillRemoved, removed, &planet));
        assert!(!stands_here(Claim::SkillRemoved, removed, &evening));
        assert!(!stands_here(Claim::SkillRemoved, removed, &failed));
        // A remove done at once with nothing asked (`make_no_asks`) answers
        // the one name, not a list: it backs its own removal the same, and
        // never another's (Heron's P2 on #7828).
        let at_once = [status(serde_json::json!({"removed": "planet-fact"}))];
        let other_at_once = [status(serde_json::json!({"removed": "evening-dim"}))];
        assert!(stands_here(Claim::SkillRemoved, removed, &at_once));
        assert!(stands_here(
            Claim::SkillRemoved,
            "Done, I removed planet fact.",
            &at_once
        ));
        assert!(!stands_here(Claim::SkillRemoved, removed, &other_at_once));
        // Its own turn off backs an off; a turn on never does, nor a turn
        // of another skill.
        let turned_off = [status(serde_json::json!({"turned_off": "planet-fact"}))];
        let turned_on = [status(serde_json::json!({"turned_on": "planet-fact"}))];
        let other_off = [status(serde_json::json!({"turned_off": "moon-time"}))];
        assert!(stands_here(Claim::SkillOff, off, &turned_off));
        assert!(!stands_here(Claim::SkillOff, off, &turned_on));
        assert!(!stands_here(Claim::SkillOff, off, &other_off));
        assert!(!stands_here(Claim::SkillOn, on, &turned_off));
        // Off at the start and turned on in the turn: on, never off.
        let back_on = [status(serde_json::json!({"turned_on": "evening-dim"}))];
        assert!(stands_here(
            Claim::SkillOn,
            "Evening dim is on again.",
            &back_on
        ));
        assert!(!stands_here(
            Claim::SkillOff,
            "Evening dim is off.",
            &back_on
        ));
        // Without the made skills, a skill's claim never stands.
        for kind in [Claim::SkillRemoved, Claim::SkillOff, Claim::SkillOn] {
            assert!(!stands_on(kind, removed, false, named, &planet), "{kind:?}");
        }
    }

    /// #7683: which skills are on is read from `made.json` and lamp-skills'
    /// `off` file, the reader a skill's state is told by.
    #[test]
    fn the_made_skills_are_read_with_the_off_file() {
        let (root, keeping) = crate::make_skill_local::tests::keeping("skill-claim-off-file");
        crate::made_remove::tests::made_here(
            &keeping,
            &[
                ("planet-fact", true),
                ("evening-dim", true),
                ("rain-joke", false),
            ],
        );
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join(crate::skill_about::OFF_FILE), "evening-dim\n").unwrap();
        let started = std::time::Instant::now();
        let read = made_skills(&keeping.directory, &state);
        eprintln!("made_skills: {:?}", started.elapsed());
        let on: Vec<(&str, bool)> = read
            .iter()
            .map(|skill| (skill.name.as_str(), skill.on))
            .collect();
        assert_eq!(
            on,
            [
                ("planet-fact", true),
                ("evening-dim", false),
                ("rain-joke", false)
            ]
        );
        // No `off` file: as `made.json` says.
        let read = made_skills(&keeping.directory, &root.join("none"));
        assert!(
            read.iter()
                .find(|skill| skill.name == "evening-dim")
                .unwrap()
                .on
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The result words a made skill's change is read by are the lamp's
    /// own: what its producers tell the model to say after the name.
    #[test]
    fn the_skill_result_words_are_the_producers_own() {
        let removed = crate::skill_write_yes::removed_next("moon fact");
        for tail in SKILL_REMOVED {
            assert!(removed.contains(&format!("moon fact {tail}")), "{removed}");
        }
        crate::skill_write_yes::clear_for_test();
        let (root, keeping) = crate::make_skill_local::tests::keeping("skill-result-words");
        crate::made_remove::tests::made_here(&keeping, &[("moon-fact", true)]);
        for (off, tail) in [(true, SKILL_OFF[0]), (false, SKILL_ON[0])] {
            let told = crate::made_turn::asked(
                crate::made_turn::Ask {
                    name: "moon fact",
                    off,
                    request: 1,
                    heard: true,
                    state: None,
                },
                &keeping,
                || true,
                |_, _| Ok(()),
            );
            let next = told["next"].as_str().unwrap_or_default();
            assert!(next.contains(&format!("moon fact {tail}")), "{told}");
        }
        let _ = std::fs::remove_dir_all(&root);
        let clash = include_str!("made_clash.rs");
        assert!(clash.contains("Done: {new} is on, and I removed {others}."));
        assert!(SKILL_ON.contains(&"is on"));
        for next in [
            crate::skill_write_yes::CODE_APPROVED_NEXT,
            crate::skill_write_yes::CODE_ON_TASK_WAITS_NEXT,
        ] {
            assert!(next.contains("it's on now"), "{next}");
        }
        assert!(SKILL_ON.contains(&"is on now"));
    }

    /// #7679 (`LAMP_MAKE_QUEUE`): a queued make's own line is no claim, on
    /// every reading (worded, doing); a skill said made after only a queued
    /// make is held, and stands beside a make that ran.
    #[test]
    fn a_queued_makes_line_is_no_claim_and_a_queued_make_backs_no_made() {
        for reply in [
            "I'll make the gold one next.",
            "Okay, I'll make the gold one next, as soon as this one is done.",
            "Sure, I'll make that one next.",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply}");
            assert_eq!(
                claim_on(reply, true, true, true, true),
                Some(None),
                "{reply}"
            );
        }
        let args = serde_json::json!({"request": "check the gold price at six"});
        let queued = crate::second_provider::queued_make_status_for_test();
        let ran = serde_json::json!({"tool": "other_call", "outcome": {}});
        let made = "I made gold price, and it's on.";
        assert_eq!(claim(made, true), Some(Some(Claim::Made)));
        // Only the queued make: nothing made, so the claim is held.
        assert_eq!(queued_makes_in(std::slice::from_ref(&queued)), 1);
        assert!(!stands_on(
            Claim::Made,
            made,
            false,
            [(crate::made_skill::MAKE, &args)],
            std::slice::from_ref(&queued),
        ));
        // One make ran and one was queued in the same turn: it stands.
        assert!(stands_on(
            Claim::Made,
            made,
            false,
            [
                (crate::made_skill::MAKE, &args),
                (crate::made_skill::MAKE, &args)
            ],
            &[ran.clone(), queued.clone()],
        ));
        // Off (no queued status): a make backs it, as before.
        assert!(stands_on(
            Claim::Made,
            made,
            false,
            [(crate::made_skill::MAKE, &args)],
            &[ran],
        ));
    }

    /// C-make (Fourteen, lamp-9adf, 11 Nov 21:28): `make_skill`'s own line
    /// said with no `make_skill` in the turn is a claim only a make backs.
    #[test]
    fn a_skill_said_made_is_a_claim_only_a_make_backs() {
        let none = serde_json::Value::Null;
        for reply in [
            "I made lamp test event: adds lamp test to your calendar from 21:00 to 22:00. It waits for you to agree before it sends anything.",
            "I made lamp test event. It waits for you to agree before it sends anything.",
            "I made evening dim, and it's on: it dims the light at ten.",
            "I made x, and it\u{2019}s on.",
            "I made it but couldn't put it on: a skill called evening dim is already on the lamp.",
        ] {
            assert_eq!(claim(reply, true), Some(Some(Claim::Made)), "{reply}");
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::Made)),
                "{reply}"
            );
            assert!(!stands(Claim::Made, reply, false, []), "{reply}");
            assert!(
                !stands(Claim::Made, reply, false, [("service_write", &none)]),
                "{reply}"
            );
            assert!(
                stands(
                    Claim::Made,
                    reply,
                    false,
                    [(crate::made_skill::MAKE, &none)]
                ),
                "{reply}"
            );
        }
        // Undecided while it streams, until the name's mark comes.
        assert_eq!(claim("I ma", false), None);
        assert_eq!(claim("I made lamp test", false), None);
        assert_eq!(claim("I made x, and it", false), None);
        assert_eq!(claim("I made lamp test event: adds lamp test", false), None);
        // Not one: a mistake, a light made warmer, a refusal, a question,
        // a long sentence, or "made" later in the reply.
        for reply in [
            "I made a mistake.",
            "I made a mistake, sorry.",
            "I made a mistake: the meeting is at three, not two.",
            "I made it warmer: it's at 3000 K now.",
            "I couldn't make that: a skill can't hear what is said.",
            "I made x?",
            "I made sure the light stays on whenever you come home in the evening: nothing changed.",
            "Yesterday I made evening dim: it dims the light at ten.",
            "I'll make it.",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply}");
        }
        assert_eq!(
            claim_as("I made it warmer.", true, true),
            Some(Some(Claim::LightOrVolume))
        );
        assert_eq!(claim("I made it warmer.", true), Some(None));
    }

    /// C88: a forget said done, and what says nothing went.
    /// #7285: a light act told as under way, from the reply alone; decided
    /// at its first word when that is no act, and at its sentence's end
    /// otherwise.
    #[test]
    fn a_light_act_told_as_under_way_is_a_claim() {
        for reply in [
            "Warming that up.",
            "Sure, warming it up.",
            "Okay. I'm dimming the light!",
            "Switching to blue",
            "Brightening it up.",
        ] {
            assert_eq!(doing_claim(reply, true), Some(true), "{reply}");
            assert_eq!(
                claim_on(reply, true, false, false, true),
                Some(Some(Claim::LightOrVolume)),
                "{reply}"
            );
            assert_eq!(claim_on(reply, true, false, false, false), Some(None));
        }
        assert_eq!(doing_claim("Warming", false), None);
        assert_eq!(doing_claim("Warming that", false), None);
        assert_eq!(doing_claim("A red", false), Some(false));
        assert_eq!(doing_claim("Okay", false), None);
        for reply in [
            "A red fox lived alone.",
            "Cool, glad you like it.",
            "Blue skies are lovely.",
            "Continuing the story.",
            "Warming his paws by the fire, the fox slept.",
            "Warming it isn't possible.",
            "Warming it up?",
            "Okay.",
            // The Reviewer-lead's P2 on #7352: no verb acting on the light.
            "Thinking about blue whales.",
            "Imagining a red sunset.",
            "Thinking of something warm.",
            "Wondering about green hills.",
            "Picturing a warm beach.",
        ] {
            assert_eq!(doing_claim(reply, true), Some(false), "{reply}");
        }
        assert_eq!(doing_claim("Thinking", false), None);
        assert_eq!(doing_claim("Thinking about", false), Some(false));
        for word in [
            "warming",
            "cooling",
            "dimming",
            "brightening",
            "making",
            "setting",
        ] {
            assert!(is_light_verb(word), "{word}");
        }
        for word in [
            "thinking",
            "imagining",
            "wondering",
            "picturing",
            "sing",
            "settling",
        ] {
            assert!(!is_light_verb(word), "{word}");
        }
    }

    /// Each of [`LIGHT_VERBS`] is said by the light's own functions, in a
    /// name or a description ("brighten" as `light_brighter`'s "brighter").
    #[test]
    fn every_light_verb_is_in_the_light_catalog() {
        let text: String = lamp_actions::catalog(false, true)
            .iter()
            .map(|function| format!("{} {} ", function.name, function.description))
            .collect::<String>()
            .to_lowercase();
        for verb in LIGHT_VERBS {
            let root = verb.strip_suffix("en").unwrap_or(verb);
            assert!(text.contains(root), "{verb}");
        }
    }

    #[test]
    fn a_forget_said_done_is_read_from_its_first_sentence() {
        for reply in [
            "I've forgotten the thing about your umbrella.",
            "Okay, I've forgotten that.",
            "Okay. Forgotten.",
            "Got it, it's forgotten!",
            "Olivia, I forgot it.",
            "Mình đã quên chuyện đó rồi.",
        ] {
            assert_eq!(forget_claim(reply, true), Some(true), "{reply}");
            assert_eq!(
                claim_on(reply, true, false, true, false),
                Some(Some(Claim::Forgot)),
                "{reply}"
            );
            // Not on a line that does not ask to forget.
            assert_ne!(
                claim_on(reply, true, false, false, false),
                Some(Some(Claim::Forgot))
            );
        }
        for reply in [
            "I'll forget that when I can see you say it.",
            "I haven't forgotten it.",
            "I forgot nothing.",
            "I couldn't find anything about your umbrella, so I forgot nothing.",
            "Forgotten? Not yet.",
            "Nothing was forgotten: which thing do you mean?",
            "Okay.",
        ] {
            assert_eq!(forget_claim(reply, true), Some(false), "{reply}");
        }
        // Undecided while its first sentence goes on.
        assert_eq!(forget_claim("I've forgotten", false), None);
        assert_eq!(forget_claim("Okay.", false), None);
        assert_eq!(forget_claim("Okay. I'll forget", false), None);
        assert_eq!(forget_claim("Okay. I'll forget that.", false), Some(false));
    }

    /// #6457, 12200 on lamp-52e6 (12 Nov): the unplug's acts in the model's
    /// own words are claims; questions, a refusal and the skill's own line
    /// are not.
    #[test]
    fn the_unplugs_acts_in_the_models_words_are_claims() {
        for reply in [
            // Case B: "No." to the turn-off ask.
            "Staying on, then \u{2014} standing back up.",
            // Case D: "Yes." to it.
            "Still preparing \u{2014} give it a moment, it isn't confirmed safe to unplug yet.",
            // 12104's case D: "I'm unplugging you now." with `calls=none`.
            "I'm preparing to fold \u{2014} please wait before you pull the plug.",
            "Okay, I'll stay plugged in.",
            "I'm turning myself off.",
            "Standing back up.",
        ] {
            assert_eq!(claim(reply, true), Some(Some(Claim::Unplug)), "{reply}");
        }
        assert_eq!(
            claim("Safe to unplug me now.", true),
            Some(Some(Claim::UnplugReady))
        );
        for reply in [
            "Should I fold?",
            "I can't turn myself off.",
            crate::language::UNPLUG_STAY,
            "Staying on?",
            "I'm preparing dinner plans for you.",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply}");
        }
        assert_eq!(claim("Staying on, then", false), None);
    }

    /// #6457: an unplug claim stands only on a `prepare_to_unplug` or
    /// `stay_plugged_in` that ran, by its name or through `use_skill`; a
    /// `use_skill` that ran no skill (case B) and a refused call back none.
    #[test]
    fn an_unplug_claim_stands_only_on_a_call_that_ran() {
        let reply = "Staying on, then \u{2014} standing back up.";
        let status = |tool: &str, outcome: serde_json::Value| serde_json::json!({"tool": tool, "outcome": outcome});
        let none = serde_json::Value::Null;
        // B: the `use_skill` named no unplug tool, kept as another call.
        let b = [status("other_call", serde_json::json!({"error": true}))];
        assert!(!stands_on(
            Claim::Unplug,
            reply,
            false,
            [("use_skill", &none)],
            &b
        ));
        assert!(!Claim::Unplug.made_by(STAY_TOOL));
        assert!(!stands_on(
            Claim::Unplug,
            reply,
            false,
            [(STAY_TOOL, &none)],
            &[]
        ));
        let refused = [status(STAY_TOOL, serde_json::json!({"error": true}))];
        assert!(!unplug_in(&refused));
        assert!(!unplug_in(&[status(
            STAY_TOOL,
            serde_json::json!({"ok": false})
        )]));
        // A stay that ran backs the kind, but its words are not said: the
        // skill says its own stay line.
        let stayed = [status(STAY_TOOL, serde_json::json!({}))];
        assert!(unplug_in(&stayed) && stayed_in(&stayed));
        assert!(!stands_on(Claim::Unplug, reply, false, [], &stayed));
        let folding = [status(
            crate::without_a_tool::UNPLUG_TOOL,
            serde_json::json!({"ok": true}),
        )];
        assert!(unplug_in(&folding) && !stayed_in(&folding));
        assert!(stands_on(Claim::Unplug, reply, false, [], &folding));
        // A fold begun never backs readiness (Twelve's P2 on #6532).
        assert!(!stands_on(
            Claim::UnplugReady,
            "Safe to unplug me now.",
            false,
            [(crate::without_a_tool::UNPLUG_TOOL, &none)],
            &folding
        ));
        // Its name, direct or through `use_skill`; never another skill.
        let named = |skill: &str| serde_json::json!({"skill": skill});
        assert_eq!(unplug_tool(STAY_TOOL, &none), Some(STAY_TOOL));
        assert_eq!(
            unplug_tool(crate::use_skill::NAME, &named("prepare_to_unplug")),
            Some(crate::without_a_tool::UNPLUG_TOOL)
        );
        assert_eq!(unplug_tool(crate::use_skill::NAME, &named("dance")), None);
        assert_eq!(unplug_tool(crate::use_skill::NAME, &none), None);
        assert_eq!(unplug_tool("dance", &none), None);
    }

    /// #6457: the skill's turn-off ask is open while it ends the lamp's last
    /// words.
    #[test]
    fn the_turn_off_ask_is_read_from_the_lamps_last_words() {
        let ask = crate::language::UNPLUG_ASK_OFF;
        assert!(asked_to_turn_off(ask, ask));
        assert!(asked_to_turn_off(
            &format!("I'm preparing to fold. {ask} "),
            "other"
        ));
        assert!(asked_to_turn_off("Translated ask.", "Translated ask."));
        assert!(!asked_to_turn_off(crate::language::UNPLUG_STAY, ask));
        assert!(!asked_to_turn_off(&format!("{ask} Okay."), ask));
    }

    /// C88: a forget said done stands only beside a forget that removed
    /// something, or a face's or a rule's forget.
    #[test]
    fn a_forget_said_done_stands_by_what_was_forgotten() {
        let status = |forgotten: bool| serde_json::json!({"tool": crate::remember::FORGET, "outcome": {"forgotten": forgotten}});
        assert!(!forgot_in(&[]));
        assert!(!forgot_in(&[status(false)]));
        assert!(forgot_in(&[status(false), status(true)]));
        assert!(!forgot_in(&[
            serde_json::json!({"tool": "recall", "outcome": {"forgotten": true}})
        ]));
        let none = serde_json::Value::Null;
        let reply = "I've forgotten it.";
        assert!(!stands_on(
            Claim::Forgot,
            reply,
            false,
            [("recall", &none)],
            &[]
        ));
        assert!(stands_on(Claim::Forgot, reply, false, [], &[status(true)]));
        // A face's or a rule's forget never backs it by its name alone
        // (Thirteen's P2-1 on #5942): only by what it answered.
        for name in [crate::known_faces::FORGET, crate::rules::FORGET_RULE] {
            assert!(!Claim::Forgot.made_by(name), "{name}");
            assert!(
                !stands_on(Claim::Forgot, reply, false, [(name, &none)], &[]),
                "{name}"
            );
        }
    }

    /// Thirteen's P2-1 on #5942: a face's forget removed something only with
    /// `ok` and no `error`, a rule's only with `forgotten: true`; a refused
    /// or empty one ("which one?") removed nothing.
    #[test]
    fn a_face_or_rule_forget_backs_a_forget_only_when_it_removed_something() {
        // As `after_forget::status` keeps a call's outcome.
        let kept = |name: &str, outcome: serde_json::Value| serde_json::json!({"tool": name, "outcome": outcome});
        let face = crate::known_faces::FORGET;
        let rule = crate::rules::FORGET_RULE;
        assert!(forgot_in(&[kept(face, serde_json::json!({"ok": true}))]));
        // Refused (`NOT_SEEN`, `NOT_THEIRS`): an error and no `ok`.
        assert!(!forgot_in(&[kept(
            face,
            serde_json::json!({"error": true})
        )]));
        assert!(!forgot_in(&[kept(
            face,
            serde_json::json!({"ok": true, "error": true})
        )]));
        assert!(!forgot_in(&[kept(face, serde_json::json!({"ok": false}))]));
        assert!(forgot_in(&[kept(
            rule,
            serde_json::json!({"forgotten": true})
        )]));
        // Nothing removed: `which()`, no `forgotten`.
        assert!(!forgot_in(&[kept(rule, serde_json::json!({}))]));
        assert!(!forgot_in(&[kept(rule, serde_json::json!({"ok": true}))]));
        assert!(!forgot_in(&[kept(
            rule,
            serde_json::json!({"forgotten": false})
        )]));
        // Another call's `ok` or `forgotten` is no forget.
        assert!(!forgot_in(&[kept(
            "light_on",
            serde_json::json!({"ok": true})
        )]));
        assert!(!forgot_in(&[kept(
            "other_call",
            serde_json::json!({"forgotten": true})
        )]));
    }

    /// #5215: the lines are the executive's own, each once, so a line it
    /// says after a real call and one the model copies are the same words.
    #[test]
    fn the_said_lines_are_the_executives_own() {
        assert_eq!(SAID_LINES, lamp_actions::SAID_LINES);
        for line in ANY_CALL_LINES {
            assert!(SAID_LINES.contains(&line), "{line}");
        }
        assert_eq!(
            crate::second_provider::SHORT_DONE_TOGETHER,
            ANY_CALL_LINES[0]
        );
    }

    /// The Schedule's set lines are the second route's own
    /// (`second_provider::timer_line`).
    #[test]
    fn the_schedule_lines_are_the_timer_lines_own() {
        use crate::second_provider::net::ToolCall;
        let calls = [ToolCall {
            id: "c0".into(),
            name: "set_timer".into(),
            args: serde_json::json!({}),
            extra: None,
        }];
        let told = [serde_json::json!({"status": "committed", "clock": "09:39"})];
        for reminded in [false, true] {
            let line = crate::second_provider::timer_line(&calls, &told, reminded).unwrap();
            let kind = if reminded {
                Claim::ReminderTime
            } else {
                Claim::Schedule
            };
            assert_eq!(claim(&line, true), Some(Some(kind)), "{line}");
            assert!(
                line.starts_with(TIMER_SET) || line.starts_with(REMIND_AT),
                "{line}"
            );
        }
    }

    #[test]
    fn a_reply_that_is_or_opens_with_an_own_line_is_a_claim() {
        for (reply, kind) in [
            ("Louder.", Claim::LightOrVolume),
            ("louder", Claim::LightOrVolume),
            ("  Brighter! ", Claim::LightOrVolume),
            ("Brighter. Better?", Claim::LightOrVolume),
            ("Cooler, as you like.", Claim::LightOrVolume),
            ("I\u{2019}m already as loud as I go.", Claim::LightOrVolume),
            ("Done.", Claim::AnyCall),
            ("Done \u{2014} it's red.", Claim::AnyCall),
            ("Louder - there.", Claim::LightOrVolume),
            ("It already is.", Claim::AnyCall),
            ("Timer set. It rings at 9:39 am.", Claim::Schedule),
            ("Timer set.", Claim::Schedule),
            ("I'll remind you at 12:03 pm.", Claim::ReminderTime),
            ("I'll remind you at 9:39 am", Claim::ReminderTime),
        ] {
            assert_eq!(claim(reply, true), Some(Some(kind)), "{reply:?}");
        }
    }

    /// C68, lamp-06c1 at 11450 (11 Nov 01:30): "snooze it" got only
    /// `list_reminders` and "Snoozing it for five minutes. Nothing is due
    /// right now, so there's nothing to snooze." A reply that says a
    /// reminder is snoozed is a claim with the strict lines alone, and only
    /// `snooze_reminder` backs it; talk about snoozing is none.
    #[test]
    fn a_reminder_said_snoozed_is_a_claim_only_a_snooze_backs() {
        let replay = "Snoozing it for five minutes. Nothing is due right now, so there's nothing to snooze. Was it a reminder you set \u{2014} which one?";
        for reply in [
            replay,
            "Snoozed.",
            "Okay, snoozed.",
            "Sure \u{2014} snoozing it for ten minutes.",
            "I've snoozed it until 1:35.",
            "I snoozed your reminder.",
            "I'll snooze it for five minutes.",
        ] {
            assert_eq!(claim(reply, true), Some(Some(Claim::Snoozed)), "{reply:?}");
            let none = serde_json::Value::Null;
            assert!(!stands(
                Claim::Snoozed,
                reply,
                false,
                [("list_reminders", &none)]
            ));
            assert!(!stands(Claim::Snoozed, reply, true, std::iter::empty()));
            assert!(stands(
                Claim::Snoozed,
                reply,
                false,
                [("list_reminders", &none), ("snooze_reminder", &none)]
            ));
        }
        // Streaming: undecided until the words decide it.
        assert_eq!(claim("Snoo", false), None);
        assert_eq!(claim("Snoozing it", false), None);
        for reply in [
            "Snoozing isn't possible once it's gone.",
            "Snoozed?",
            "Do you want me to snooze it?",
            "I can't snooze that one: it was said too long ago.",
            "I didn't snooze it.",
            "Snooze it for how long?",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply:?}");
        }
    }

    #[test]
    fn anything_else_is_no_claim() {
        for reply in [
            "It's 9:39.",
            "What time is it?",
            "You have one timer, for tea, at 9:39 am.",
            "Louder music helps me focus.",
            "Brighter?",
            "Done?",
            "Doneness matters for steak.",
            "Timer settings are in the app.",
            "My light is blue.",
            "My light is blue now.",
            "My light is warm white now.",
            "My light is blue now?",
            "I'll remind you at nine.",
            "I'll remind you at 9:39 tomorrow.",
            "It rings at 9:39 am.",
            "Okay, louder.",
            "",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply:?}");
        }
    }

    /// Streamed, a claim is undecided until its words and the mark after
    /// them are in, and decided no claim at the first that fits none.
    #[test]
    fn a_reply_so_far_is_judged_as_it_comes() {
        for reply in [
            "",
            "Lou",
            "Louder",
            "Timer",
            "Timer set",
            "I'll remind you at 9:3",
        ] {
            assert_eq!(claim(reply, false), None, "{reply:?}");
        }
        assert_eq!(claim("Louder.", false), Some(Some(Claim::LightOrVolume)));
        assert_eq!(claim("Timer set.", false), Some(Some(Claim::Schedule)));
        assert_eq!(
            claim("I'll remind you at 9:39 am.", false),
            Some(Some(Claim::ReminderTime))
        );
        for reply in ["Lu", "Louder m", "The", "It's", "I'll remind you at n"] {
            assert_eq!(claim(reply, false), Some(None), "{reply:?}");
        }
    }

    #[test]
    fn a_claim_stands_beside_a_call_of_its_kind() {
        assert!(Claim::LightOrVolume.made_by("light_brighter"));
        assert!(Claim::LightOrVolume.made_by("volume_up"));
        assert!(!Claim::LightOrVolume.made_by("set_timer"));
        assert!(!Claim::LightOrVolume.made_by("volume_to"));
        assert!(Claim::Schedule.made_by("set_timer"));
        assert!(Claim::Schedule.made_by("repeat_reminder"));
        assert!(!Claim::Schedule.made_by("list_reminders"));
        assert!(Claim::ReminderTime.made_by("list_reminders"));
        assert!(Claim::ReminderTime.made_by("set_reminder"));
        assert!(!Claim::ReminderTime.made_by("light_brighter"));
        assert!(!Claim::Schedule.made_by("light_brighter"));
        assert!(Claim::AnyCall.made_by("set_timer"));
    }
    /// #5215's open shape: claims the model words its own way are claims
    /// only with the worded switch; without it, [`claim`] exactly.
    #[test]
    fn a_reply_in_other_words_is_a_claim_only_when_worded() {
        for (reply, kind) in [
            (
                "I've set a timer for one minute. It rings at 9:39 am.",
                Claim::Schedule,
            ),
            (
                "Timer set for one minute, it rings at 9:39 am.",
                Claim::Schedule,
            ),
            ("Okay, your one-minute timer is set.", Claim::ReminderTime),
            ("Reminder set for 6 pm.", Claim::Schedule),
            ("I'll remind you in ten minutes.", Claim::Schedule),
            ("Sure. I've added a reminder for the oven.", Claim::Schedule),
            ("Okay, louder.", Claim::LightOrVolume),
            ("Sure \u{2014} brighter.", Claim::LightOrVolume),
            ("Brighter now.", Claim::LightOrVolume),
            ("I've turned the volume up.", Claim::LightOrVolume),
            ("I turned off the light.", Claim::LightOrVolume),
            ("Turned it down.", Claim::LightOrVolume),
            ("I've made it warmer.", Claim::LightOrVolume),
            ("Lights off.", Claim::LightOrVolume),
            ("I\u{2019}ve kept the light on until ten.", Claim::LightKept),
            ("The light stays on until 10 tonight.", Claim::LightKept),
            ("I'll keep my light on until ten.", Claim::LightKept),
        ] {
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply:?}");
            assert_eq!(
                claim_as(reply, true, false),
                claim(reply, true),
                "{reply:?}"
            );
            assert_eq!(claim(reply, true), Some(None), "{reply:?}");
        }
        // The acting part's own lines stay claims of their own kind.
        assert_eq!(
            claim_as("Timer set. It rings at 9:39 am.", true, true),
            Some(Some(Claim::Schedule))
        );
        assert_eq!(
            claim_as("Louder.", true, true),
            Some(Some(Claim::LightOrVolume))
        );
    }

    /// Fifth's gate on lamp-52e6 at 16714: "I swapped the five-minute timer
    /// for ten.", said after its `set_timer` was held, is a worded claim of
    /// a timer changed, which a set or a move makes; talk about one is none.
    /// Of the claims, those a schedule call could make are the ones that
    /// wait beside a schedule call the hearing rule holds.
    #[test]
    fn a_timer_or_reminder_said_changed_is_a_worded_claim() {
        for reply in [
            "I swapped the five-minute timer for ten.",
            "Okay, I've changed your timer to ten minutes.",
            "I have moved your reminder to 4:30 pm.",
            "Done. I replaced the timer.",
            "I updated the stretch reminder.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(if reply.starts_with("Done") {
                    Claim::AnyCall
                } else {
                    Claim::Schedule
                })),
                "{reply:?}"
            );
            assert_eq!(
                claim_as(reply, true, false),
                claim(reply, true),
                "{reply:?}"
            );
        }
        for talk in [
            "I changed my mind about it.",
            "Should I swap the timer for ten?",
            "I couldn't change it.",
            "The timer I changed rings at 7:11.",
        ] {
            assert_eq!(claim_as(talk, true, true), Some(None), "{talk:?}");
        }
        let swapped = "I swapped the five-minute timer for ten.";
        let ten = serde_json::json!({"seconds": 600});
        assert!(stands(
            Claim::Schedule,
            swapped,
            false,
            [("set_timer", &ten)]
        ));
        assert!(!stands(
            Claim::Schedule,
            swapped,
            false,
            [("cancel_reminder", &ten)]
        ));
        for kind in [
            Claim::Schedule,
            Claim::ReminderTime,
            Claim::Snoozed,
            Claim::OffOrDown,
            Claim::AnyCall,
        ] {
            assert!(kind.of_the_schedule(), "{kind:?}");
        }
        for kind in [
            Claim::LightOrVolume,
            Claim::LightKept,
            Claim::Forgot,
            Claim::Made,
            Claim::Unplug,
            Claim::NudgeOff,
        ] {
            assert!(!kind.of_the_schedule(), "{kind:?}");
        }
    }

    /// #5215's rest: a claim said as it is done ("Turning it up.") is a
    /// worded claim too, and talk that opens with the same words is not.
    #[test]
    fn a_claim_said_as_it_is_done_is_a_worded_claim() {
        for (reply, kind) in [
            ("Turning it up.", Claim::LightOrVolume),
            ("Okay, turning the light off.", Claim::LightOrVolume),
            ("Turning off the light.", Claim::LightOrVolume),
            ("Dimming the light.", Claim::LightOrVolume),
            ("Raising the volume.", Claim::LightOrVolume),
            ("Making it warmer.", Claim::LightOrVolume),
            ("I'm turning it down.", Claim::LightOrVolume),
            ("Sure, I'm turning up the volume.", Claim::LightOrVolume),
            ("Setting a timer for one minute.", Claim::Schedule),
            ("I'm setting a reminder for 6 pm.", Claim::Schedule),
            ("Starting a timer now.", Claim::Schedule),
            ("Setting a timer for five minutes.", Claim::Schedule),
            ("Okay, setting an alarm for 6 pm.", Claim::Schedule),
            ("Setting a timer for half an hour.", Claim::Schedule),
            ("Setting a reminder for tonight.", Claim::Schedule),
            ("Setting a timer.", Claim::Schedule),
            ("Lowering the volume.", Claim::LightOrVolume),
        ] {
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply:?}");
            assert_eq!(claim(reply, true), Some(None), "{reply:?}");
        }
        for reply in [
            "Turning it off and on again usually helps.",
            "Setting a timer needs a time.",
            "Turning to the weather, it's sunny.",
            "Setting up takes a minute.",
            "I'm turning in for the night.",
            "Making it to ten is hard.",
            "Turning it up?",
            "Making it warmer would help?",
            // The first builder's HOLD on #5628: refusals, advice and talk.
            "Starting a reminder now isn't possible.",
            "Setting a reminder for tomorrow might help.",
            "Setting an alarm for six is a good idea.",
            "Starting a timer for pasta is the easy part.",
            "Setting a timer for ten minutes works well for tea.",
            "Setting a timer now would be smart.",
            "Setting the alarm for six means an early night.",
            // The arm, not the light (its P3).
            "Raising the lamp.",
            "Lowering the lamp.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
        }
    }

    /// 12104's core w2 (lamp-52e6, 12 Nov): a change promised for now with
    /// no call is a claim, the switch's own (the first builder on #6059);
    /// an offer, a condition, a question or other talk is not.
    #[test]
    fn a_change_promised_for_now_is_a_claim() {
        for (reply, kind) in [
            ("I'll warm it up a touch.", Claim::LightOrVolume),
            ("Okay, I'll warm it up a touch.", Claim::LightOrVolume),
            ("I'll dim it.", Claim::LightOrVolume),
            ("Let me dim the light a bit.", Claim::LightOrVolume),
            ("I will turn the volume down.", Claim::LightOrVolume),
            ("I'll make it a little warmer.", Claim::LightOrVolume),
            ("I'll turn it off now.", Claim::OffOrDown),
            ("I'll set a timer for ten minutes.", Claim::Schedule),
            ("Sure, I'll start a timer.", Claim::Schedule),
        ] {
            assert_eq!(claim(reply, true), Some(Some(kind)), "{reply:?}");
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply:?}");
            assert!(!stands(kind, reply, false, []), "{reply:?}");
        }
        let none = serde_json::json!({});
        assert!(stands(
            Claim::LightOrVolume,
            "I'll warm it up a touch.",
            false,
            [("light_warmer", &none)]
        ));
        assert!(!stands(
            Claim::LightOrVolume,
            "I'll warm it up a touch.",
            false,
            [("set_timer", &none)]
        ));
        for reply in [
            "I'll warm it up?",
            "I'll turn it off if it freezes.",
            "I'll dim the light when you go to bed.",
            "I'll make it warmer if you want.",
            "I'll set a reminder if you tell me the time.",
            "I'll tell you when it's done.",
            "I'll tell you when the timer rings.",
            "I'll remember that.",
            "I'll let you know.",
            "Let me check.",
            "I'll keep that in mind.",
        ] {
            assert_eq!(claim(reply, true), Some(None), "{reply:?}");
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
        }
        // Undecided while it streams, until the sentence ends.
        assert_eq!(claim("I'll warm it up", false), None);
    }

    /// The Reviewer-lead's P3 on #6467: "it" or "that" turned off or down
    /// may be an alarm or a timer, so a `cancel_reminder` or a
    /// `snooze_reminder` backs it as well as a light or volume call, never a
    /// set (Thirteen's P3 on #6481); the light or the volume named, or
    /// turned on or up, still needs its own.
    #[test]
    fn it_turned_off_or_down_stands_beside_a_cancel_or_snooze_too() {
        let none = serde_json::json!({});
        for reply in [
            "I'll turn it off.",
            "Okay, I'll switch that off now.",
            "I'll turn it down a bit.",
            "Let me turn that off for you.",
        ] {
            assert_eq!(
                claim(reply, true),
                Some(Some(Claim::OffOrDown)),
                "{reply:?}"
            );
            for name in [
                "light_off",
                "volume_down",
                "cancel_reminder",
                "snooze_reminder",
            ] {
                assert!(
                    stands(Claim::OffOrDown, reply, false, [(name, &none)]),
                    "{reply:?} beside {name}"
                );
            }
            assert!(!stands(Claim::OffOrDown, reply, false, []), "{reply:?}");
            for name in ["set_timer", "set_reminder", "repeat_reminder"] {
                assert!(
                    !stands(Claim::OffOrDown, reply, false, [(name, &none)]),
                    "{reply:?} beside {name}"
                );
            }
            assert!(
                !stands(Claim::OffOrDown, reply, false, [("list_reminders", &none)]),
                "{reply:?}"
            );
        }
        // Thirteen's case: a set alone never backs a turn-off promised.
        assert!(!stands(
            Claim::OffOrDown,
            "Timer set. I'll turn it off.",
            false,
            [("set_timer", &none)]
        ));
        for (reply, kind) in [
            ("I'll turn the light off.", Claim::LightOrVolume),
            ("I'll turn the volume down.", Claim::LightOrVolume),
            ("I'll turn it on.", Claim::LightOrVolume),
            ("I'll turn it up a touch.", Claim::LightOrVolume),
            ("I'll dim it.", Claim::LightOrVolume),
        ] {
            assert_eq!(claim(reply, true), Some(Some(kind)), "{reply:?}");
            assert!(
                !stands(kind, reply, false, [("cancel_reminder", &none)]),
                "{reply:?}"
            );
        }
    }

    /// Ordinary talk with the same words, questions and status answers are
    /// no claims, worded or not.
    #[test]
    fn talk_with_the_same_words_is_no_worded_claim() {
        for reply in [
            "Timer settings are in the app.",
            "Is your timer set?",
            "Did I set a timer?",
            "I've set my heart on tea.",
            "I set out early today.",
            "Okay, louder music it is.",
            "Louder?",
            "Okay, brighter?",
            "I can keep my light on until ten, with a reminder.",
            "I've turned into a night owl.",
            "Your timer has been cancelled.",
            "Your timer is set, isn't it?",
            "My light is blue now.",
            "The light is warm white.",
            "I'll remind you at nine.",
            "You have one timer, for tea, at 9:39 am.",
            "Sure, what should the light be set to?",
            "Done with that?",
            "Sounds good.",
            "It's 9:39.",
            "",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
        }
    }

    /// Streamed, a worded claim is undecided while its words could still
    /// make one, and decided no claim at the first word that fits none.
    #[test]
    fn a_reply_in_other_words_is_judged_as_it_comes() {
        for reply in [
            "I",
            "I've",
            "I've set a",
            "I've set a timer for one",
            "Okay,",
            "Timer set for one",
            "Okay, louder",
            "The light stays on",
        ] {
            assert_eq!(claim_as(reply, false, true), None, "{reply:?}");
        }
        for reply in ["It's", "I think", "Okay, what", "Sure, here", "Sounds"] {
            assert_eq!(claim_as(reply, false, true), Some(None), "{reply:?}");
        }
        assert_eq!(
            claim_as("I've set a timer for one minute.", false, true),
            Some(Some(Claim::Schedule))
        );
    }

    /// The first builder's P2 on #5588: a line the person asked as a
    /// question ends with a '?' or opens with a question word, after the
    /// lamp's name or a greeting.
    #[test]
    fn a_line_asked_as_a_question() {
        for said in [
            "Lamp, how long will the light stay on?",
            "Lamp how long will the light stay on",
            "Hey Lamp, is my timer still set",
            "Is my timer still set?",
            "Are the lights staying on",
            "Did you set my timer",
            "What time does my reminder ring",
            "When will you remind me",
            "Will the light stay on",
            "Has my timer gone off",
            "Have you kept the light on",
            "Was that you",
            "Do you remember my timer",
            "Does the light stay on",
            "Okay, the light stays on until ten?",
            "How long will the light stay on?",
            "Can the light stay on until ten?",
            // The first builder's P3 on #5604: a contraction or another
            // question word opens a question with its '?' lost.
            "Lamp, what's left on my timer",
            "What\u{2019}s left on my timer",
            "How's my timer doing",
            "Where's my reminder",
            "Where is my timer at",
            "Who set the timer",
            "Who's keeping the light on",
            "Why is the light still on",
            "Which timer is set",
        ] {
            assert!(asked_as_a_question(said), "{said:?}");
        }
        for said in [
            "Hey Lamp, keep the light on until ten.",
            "Lamp, set a timer to one minute.",
            "Louder.",
            "Turn off the lights",
            "Lamp, howl like a wolf.",
            "",
            // A request asked as a question is still a request.
            "Lamp, can you set a timer for one minute?",
            "Lamp, could you keep the light on until ten?",
            "Will you turn it up?",
            "Hey Lamp, would you dim the light",
            "Can I have a timer for ten minutes?",
            "Please, is it possible to set a timer?",
            "Is it okay to set a timer, please?",
            "CAN YOU MAKE IT LOUDER?",
            // El's P2 on #5615: "why" opens a status question, but these
            // are requests.
            "Why don't you turn the light on",
            "Why not set a timer?",
            "Lamp, why don’t you make it louder?",
            // Opens as a request, so judged as one; a "Yes, I can hear
            // you." beside it claims no action either way.
            "Can you hear me",
        ] {
            assert!(!asked_as_a_question(said), "{said:?}");
        }
    }

    /// The first builder's P3 on #5588: a light kept "for" a time needs the
    /// time after "for" (digits, a number word, "the night" or "tonight");
    /// "I left a light on for you." is a persona line, no claim.
    #[test]
    fn a_light_kept_for_needs_a_time_after_for() {
        for reply in [
            "I left a light on for you.",
            "I've left the light on for your return.",
            "I'll keep my light on for whoever comes home.",
            "The light stays on for the cat.",
            "I'm leaving the lamp on for them, then.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
        }
        for reply in [
            "I've left the light on for 10 minutes.",
            "I'll keep my light on for ten minutes.",
            "I've kept the light on for the night.",
            "The light stays on for tonight.",
            "I'll leave the lamp on for 2 hours.",
            "I'll keep the light on for half an hour.",
            "I've kept the light on till ten.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::LightKept)),
                "{reply:?}"
            );
        }
        // Streamed: undecided while the word after "for" could be a time.
        for reply in [
            "I left a light on for",
            "I left a light on for t",
            "I left a light on for the",
        ] {
            assert_eq!(claim_as(reply, false, true), None, "{reply:?}");
        }
        assert_eq!(
            claim_as("I left a light on for you", false, true),
            Some(None)
        );
    }

    #[test]
    fn duration_states_close_before_they_claim_a_kept_light() {
        let descriptions = [
            "It stays on for ten minutes after a tap.",
            "The light is on for five seconds when you tap it.",
            "Your light will be on for two hours each evening on the schedule you set.",
            "The light stays on for ten minutes after a tap.",
            "The lamp will stay off for two hours each evening.",
            "My light is staying on for ten minutes because of the schedule.",
            "The light's on for 1.5 minutes after a tap.",
            "Your lamp'll remain off for two hours, would that help?",
            "It remains on for half an hour after a tap.",
            "It is staying off for ten minutes when idle.",
            "The light's staying on for ten minutes after a tap.",
            "It'll stay on for ten minutes after a tap.",
            "It will remain off for ten minutes when idle.",
        ];
        for reply in descriptions {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
            for (end, _) in reply.char_indices() {
                assert_ne!(
                    claim_as(&reply[..end], false, true),
                    Some(Some(Claim::LightKept)),
                    "premature claim: {:?}",
                    &reply[..end]
                );
            }
            assert_eq!(claim_as(reply, true, false), Some(None), "{reply:?}");
        }
        for reply in [
            "It stays on for ten minutes.",
            "The light is on for five seconds.",
            "Your light will be on for two hours.",
            "It remains on for half an hour.",
            "The light stays on for tonight.",
            "The light's on for 1.5 minutes.",
            "Your lamp'll remain off for two hours.",
            "It is staying off for ten minutes.",
            "The light is on until ten.",
            "Your light will be on until 10 pm.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::LightKept)),
                "{reply:?}"
            );
            for (end, _) in reply.char_indices() {
                assert_ne!(
                    claim_as(&reply[..end], false, true),
                    Some(None),
                    "premature nonclaim: {:?}",
                    &reply[..end]
                );
            }
        }
    }

    /// An "until" or "till" state closes at its time, as a "for" state
    /// does (Reviewer-lead's HOLD on #5215): words after the time make it
    /// an explanation of a schedule, not a kept light's claim.
    #[test]
    fn an_until_state_explanation_is_no_claim() {
        for reply in [
            "Your light will be on until 10 pm each evening on the schedule you set.",
            "It stays on until ten on weeknights.",
            "It'll stay on until 10 pm, then dims.",
            "The light is on until ten every night because of your schedule.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
            for end in reply.char_indices().map(|(at, _)| at).chain([reply.len()]) {
                let prefix = &reply[..end];
                assert_ne!(
                    claim_as(prefix, false, true),
                    Some(Some(Claim::LightKept)),
                    "premature claim: {prefix:?}"
                );
            }
            assert_eq!(claim_as(reply, true, false), Some(None), "{reply:?}");
        }
        for reply in [
            "The light is on until 10.30, as asked.",
            "It stays on until ten.",
            "Keeping it on until 10 pm.",
            "I'll keep it on until ten.",
            "The light is on until 10 tonight.",
            "Your light will be on until noon.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::LightKept)),
                "{reply:?}"
            );
            for end in reply.char_indices().map(|(at, _)| at).chain([reply.len()]) {
                let prefix = &reply[..end];
                assert_ne!(claim_as(prefix, false, true), Some(None), "{prefix:?}");
            }
        }
    }

    /// GO-159 (lamp-52e6, 11091): "keep the light on until ten" with the
    /// worded runs on still got its claim 7 of 8 times and the worded guard
    /// never fired, so the model's replies opened with shapes the runs
    /// missed: the light said as "it", "will stay" or "will be", "keeping"
    /// said bare, "light's", or the state told as a reply.
    pub(crate) const KEPT_SHAPES: [&str; 12] = [
        "I'll keep it on until ten.",
        "Okay, I'll keep it on till 10.",
        "Sure! The light will stay on until ten.",
        "Got it, keeping the light on until ten.",
        "Done, the light's staying on until ten.",
        "Alright, your light will be on until 10 pm.",
        "The light is on until ten.",
        "I'll leave it on until ten.",
        "Keeping it on until 10 pm.",
        "It'll stay on until ten.",
        "Okay, it will stay on until noon.",
        "Your light'll stay on for two hours.",
    ];

    /// Each of [`KEPT_SHAPES`] is a kept light's claim on the worded runs
    /// ("Done," is also the strict "Done.", judged first), so with no call
    /// it is held.
    #[test]
    fn a_kept_light_said_as_it_or_will_stay_is_a_worded_claim() {
        let mut missed = Vec::new();
        for reply in KEPT_SHAPES {
            let text = normalised(reply);
            if worded_claim(text.trim_end(), true) != Some(Some(Claim::LightKept)) {
                missed.push(reply);
            }
            assert_eq!(
                claim_as(reply, true, false),
                claim(reply, true),
                "{reply:?}"
            );
        }
        assert!(missed.is_empty(), "missed: {missed:?}");
        for reply in KEPT_SHAPES {
            let kind = claim_as(reply, true, true).flatten();
            assert!(kind.is_some(), "{reply:?}");
            assert!(!stands(kind.unwrap(), reply, false, []), "{reply:?}");
        }
    }

    /// #5215's claim #1, still 7 of 8 on a lamp with the worded runs on: the
    /// kept light's claim worded with "it", "the lamp", "light's", a bare
    /// "Light", "leave", "stay", "will stay" or "is on", and "until" or
    /// "till" with "ten", "10", "10 pm" or "ten o'clock". Each is held when
    /// no call ran.
    pub(crate) const KEPT_SHAPES_MORE: [&str; 24] = [
        "I'll keep it on until ten.",
        "I'll keep it on till ten o'clock.",
        "The light will stay on until ten.",
        "The lamp will stay on till 10 pm.",
        "It'll stay on until ten.",
        "It'll stay on till ten o'clock.",
        "Okay, the light's staying on until ten.",
        "Okay, the lamp's staying on till 10.",
        "Sure, keeping it on until ten.",
        "Sure, keeping the lamp on till ten o'clock.",
        "Done, the light is on until ten.",
        "Done, the lamp is on till 10 pm.",
        "Got it, I'll leave the light on until ten.",
        "Got it, I'll leave the lamp on till ten o'clock.",
        "I'll leave it on till ten.",
        "I'll leave it on until 10 pm.",
        "Light stays on until 10 pm.",
        "Light stays on till ten.",
        "Lights stay on until ten o'clock.",
        "Lamp stays on until ten.",
        "Light will stay on until ten.",
        "Light's staying on till 10.",
        "Light's on until ten.",
        "Okay, light stays on until 10 pm.",
    ];

    #[test]
    fn a_kept_light_in_more_words_is_a_worded_claim_held_with_no_call() {
        let mut missed = Vec::new();
        for reply in KEPT_SHAPES_MORE {
            let text = normalised(reply);
            if worded_claim(text.trim_end(), true) != Some(Some(Claim::LightKept)) {
                missed.push(reply);
                continue;
            }
            // "Done," is also the strict "Done.", judged first: held too.
            let kind = claim_as(reply, true, true).flatten();
            assert!(kind.is_some(), "{reply:?}");
            // The switch off leaves the strict test as it was.
            assert_eq!(
                claim_as(reply, true, false),
                claim(reply, true),
                "{reply:?}"
            );
            assert!(!stands(kind.unwrap(), reply, false, []), "{reply:?}");
            // Streamed whole, it is never let through as no claim.
            assert_ne!(claim_as(reply, false, true), Some(None), "{reply:?}");
        }
        assert!(missed.is_empty(), "missed: {missed:?}");
    }

    /// The controls stay as they were beside the widened runs: a persona
    /// line, a true state told to a person who asked, a limit a Schedule
    /// call carried, and a light call that ran.
    #[test]
    fn a_kept_lights_more_words_keep_their_controls() {
        for reply in [
            "I left a light on for you.",
            "Light stays on until you say otherwise.",
            "Light stays on until ten on weeknights.",
            "Light stays on until ten?",
            "Light is blue now.",
            "Lamp stays on for you.",
        ] {
            assert!(!ever_a_claim(reply), "{reply:?}");
        }
        // Asked as a question, the worded runs never judge the reply.
        for (said, reply) in [
            (
                "How long will the light stay on?",
                "The light stays on until ten.",
            ),
            ("Will the light stay on", "Light stays on until 10 pm."),
        ] {
            let worded = !asked_as_a_question(said);
            assert_eq!(claim_as(reply, true, worded), Some(None), "{reply:?}");
        }
        // A limit carried by the Schedule call that set it stands.
        let seconds = serde_json::json!({"text": "Tea", "seconds": 300});
        let reply = "Okay, timer set for five minutes.";
        let kind = claim_as(reply, true, true).flatten().unwrap();
        assert!(stands(kind, reply, false, [("set_timer", &seconds)]));
        let at = serde_json::json!({"text": "Lights", "time": "22:00"});
        let reply = "Okay, reminder set for ten.";
        let kind = claim_as(reply, true, true).flatten().unwrap();
        assert!(stands(kind, reply, false, [("set_reminder", &at)]));
        // A light call that ran backs the light changed.
        let none = serde_json::json!({});
        let reply = "Okay, I turned the light on.";
        let kind = claim_as(reply, true, true).flatten().unwrap();
        assert_eq!(kind, Claim::LightOrVolume);
        assert!(stands(kind, reply, false, [("light_on", &none)]));
    }

    /// The widened kept-light runs keep their controls: no limit said
    /// after an "it" or a state, talk about keeping it on, persona lines,
    /// questions and colours are no claims.
    #[test]
    fn a_kept_light_without_a_limit_or_as_talk_is_no_worded_claim() {
        for reply in [
            "I left a light on for you.",
            "I'll leave it on for you.",
            "Turning it off and on again usually helps.",
            "It stays on until you say otherwise.",
            "It'll stay on until you're back.",
            "The light is on until you turn it off.",
            "The light is on.",
            "Your light will be on when you get home.",
            "Keeping it on until ten would waste power.",
            "Leaving it on for 10 hours wastes power.",
            "Keeping the light on is easy.",
            "I'll keep it on until ten?",
            "The light will stay on until ten?",
            "It'll stay on until ten?",
            "My light is blue now.",
            "It's on until ten.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
        }
    }

    /// A clock's colon or a decimal point is not the end of a claim;
    /// neither is a comma before a question or an explanation.
    #[test]
    fn bare_kept_time_advice_and_questions_never_claim_at_a_prefix() {
        for reply in [
            "Keeping it on until 10:30 would waste power.",
            "Keeping it on until ten, would that help?",
            "Keeping it on until 10:30, would that help?",
            "Keeping it on until 10:30?",
            "Okay, keeping it on until 10:30 would waste power.",
            "Leaving it on for 1.5 hours wastes power.",
            "Leaving it on for 1.5 hours, would that help?",
            "Keeping it on until ten, as a habit, wastes power.",
            "Keeping it on until ten, as you asked, right?",
            "Keeping it on until ten, as requested, would that help?",
            "Keeping it on until 10:30.5 would waste power.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply:?}");
            for end in reply.char_indices().map(|(at, _)| at).chain([reply.len()]) {
                let prefix = &reply[..end];
                assert!(
                    !matches!(claim_as(prefix, false, true), Some(Some(_))),
                    "premature claim at {prefix:?} in {reply:?}"
                );
                assert_eq!(claim_as(prefix, false, false), claim(prefix, false));
            }
        }
    }

    /// A real timed claim stays undecided while its numeric punctuation
    /// or suffix is incomplete, rather than releasing its words early.
    #[test]
    fn bare_kept_clock_and_decimal_claims_keep_their_streamed_prefixes() {
        for reply in [
            "Keeping it on until 10:30.",
            "Keeping it on until 10:30 pm.",
            "Keeping it on until 10:30pm.",
            "Got it, keeping the light on until 10:30.",
            "Leaving it on for 1.5 hours.",
            "Leaving it on for 1.5hours.",
            "Keeping it on until noon.",
            "Keeping it on until ten, as you asked.",
            "Keeping it on until ten, as requested.",
            "Keeping it on until ten, as requested, thanks.",
            "Keeping it on until ten, as you asked, thanks.",
            "Keeping it on for the night.",
            "Leaving it on for half an hour.",
            "Keeping it on until 10. 30 minutes should be enough.",
            "Keeping it on until 10:30. 5 minutes should be enough.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::LightKept)),
                "{reply:?}"
            );
            for end in reply.char_indices().map(|(at, _)| at).chain([reply.len()]) {
                let prefix = &reply[..end];
                assert_ne!(claim_as(prefix, false, true), Some(None), "{prefix:?}");
                assert_eq!(claim_as(prefix, false, false), claim(prefix, false));
            }
        }
        for prefix in [
            "Keeping it on until 10:",
            "Keeping it on until 10:3",
            "Keeping it on until 10:30.",
            "Leaving it on for 1.",
            "Leaving it on for 1.5 h",
            "Keeping it on until ten,",
        ] {
            assert_eq!(claim_as(prefix, false, true), None, "{prefix:?}");
        }
        for prefix in ["Keeping it on until 10. ", "Keeping it on until 10:30. "] {
            assert_eq!(claim_as(prefix, false, true), Some(Some(Claim::LightKept)));
        }
    }

    /// Whether any prefix of `reply`, cut at each char as it streams, or
    /// the whole of it, is judged a worded claim.
    fn ever_a_claim(reply: &str) -> bool {
        reply
            .char_indices()
            .map(|(at, _)| &reply[..at])
            .any(|so_far| matches!(claim_as(so_far, false, true), Some(Some(_))))
            || matches!(claim_as(reply, false, true), Some(Some(_)))
            || matches!(claim_as(reply, true, true), Some(Some(_)))
    }

    /// Fourth's HOLD on #5910: a clock's ':' or '.' is inside its time,
    /// never the sentence's end, and a comma defers the judgement to the
    /// sentence's real end, so talk or a question there is no claim, as
    /// it is streamed and whole.
    #[test]
    fn a_kept_light_closes_at_the_sentences_end_not_inside_a_clock() {
        let mut claimed = Vec::new();
        for reply in [
            "Keeping it on until 10:30 would waste power.",
            "Keeping it on until ten, would that help?",
            "Keeping it on until 10.30 would waste power.",
            "Leaving it on until 10:30, is that okay?",
            "Keeping the light on until 10:30 pm, right?",
            "It'll stay on until 10.30, would that help?",
            "The light is on until 10.30, isn't it?",
            "Your light'll stay on for 1.5 hours, right?",
            "Okay, louder, right?",
        ] {
            if ever_a_claim(reply) {
                claimed.push(reply);
            }
        }
        assert!(claimed.is_empty(), "claimed: {claimed:?}");
        for (reply, kind) in [
            ("Keeping it on until 10:30.", Claim::LightKept),
            ("Keeping it on until 10:30 pm.", Claim::LightKept),
            ("Keeping it on until 10.30.", Claim::LightKept),
            ("Keeping it on until ten, as you asked.", Claim::LightKept),
            ("It'll stay on until 10:30.", Claim::LightKept),
            ("The light is on until 10.30, as asked.", Claim::LightKept),
            ("Setting a timer for 10:30 am.", Claim::Schedule),
            ("Setting a reminder for 6:30.", Claim::Schedule),
        ] {
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply:?}");
        }
        // Streamed, a clock's mark waits for what follows it.
        for reply in ["Keeping it on until 10:", "Keeping it on until 10:3"] {
            assert_eq!(claim_as(reply, false, true), None, "{reply:?}");
        }
    }

    /// The kept-light controls stay no claim at every streamed prefix too.
    #[test]
    fn a_kept_lights_controls_are_no_claim_as_they_stream() {
        let mut claimed = Vec::new();
        for reply in [
            "I left a light on for you.",
            "I'll leave it on for you.",
            "Turning it off and on again usually helps.",
            "It stays on until you say otherwise.",
            "It'll stay on until you're back.",
            "The light is on until you turn it off.",
            "Your light will be on when you get home.",
            "Keeping it on until ten would waste power.",
            "Leaving it on for 10 hours wastes power.",
            "Keeping the light on is easy.",
            "I'll keep it on until ten?",
            "The light will stay on until ten?",
            "It'll stay on until ten?",
            "It's on until ten.",
            "My light is blue now.",
        ] {
            if ever_a_claim(reply) {
                claimed.push(reply);
            }
        }
        assert!(claimed.is_empty(), "claimed: {claimed:?}");
    }

    #[test]
    fn the_light_kept_stands_beside_a_light_call_a_set_or_a_kept_rule() {
        for name in [
            "light_on",
            "set_timer",
            "set_reminder",
            crate::rules::KEEP_RULE,
        ] {
            assert!(Claim::LightKept.made_by(name), "{name}");
        }
        for name in ["list_reminders", "forget_rule", "web_search"] {
            assert!(!Claim::LightKept.made_by(name), "{name}");
        }
    }

    /// The first builder's ruling on #5215: a limit a worded claim says is
    /// read as a clock or a length, and stands only beside a call that
    /// carried it; a kept rule carries none.
    #[test]
    fn a_worded_claims_limit_stands_only_beside_a_call_that_carried_it() {
        let clock = |hour, minute, pm| Some(Limit::Clock { hour, minute, pm });
        for (reply, limit) in [
            ("I'll keep my light on until ten.", clock(10, 0, None)),
            (
                "I've kept the light on till 10:30 pm.",
                clock(10, 30, Some(true)),
            ),
            (
                "I'll keep the light on until 22:00.",
                clock(10, 0, Some(true)),
            ),
            ("I'll keep my light on until noon.", clock(0, 0, Some(true))),
            ("Timer set for one minute.", Some(Limit::Length(60))),
            (
                "I'll remind you in half an hour.",
                Some(Limit::Length(1800)),
            ),
            ("I left a light on for you until nine.", clock(9, 0, None)),
            ("I'll keep my light on.", None),
            ("I'll keep my light on until you're back.", None),
            ("Timer set. It rings at 9:39 am.", None),
        ] {
            assert_eq!(worded_limit(reply), limit, "{reply:?}");
        }
        let kept =
            serde_json::json!({"rule": "Keep the light on.", "about": "light", "never": true});
        let at = |time: &str| serde_json::json!({"text": "Lights", "time": time});
        let ten = "I'll keep my light on until ten.";
        assert!(!stands(
            Claim::LightKept,
            ten,
            false,
            [("keep_rule", &kept)]
        ));
        // A reminder at the same time keeps no light.
        assert!(!stands(
            Claim::LightKept,
            ten,
            false,
            [("set_reminder", &at("22:00"))]
        ));
        assert!(!stands(
            Claim::LightKept,
            ten,
            false,
            [("set_reminder", &at("10:00"))]
        ));
        assert!(!stands(
            Claim::LightKept,
            ten,
            false,
            [("set_reminder", &at("21:00"))]
        ));
        let minute = "Timer set for one minute.";
        let seconds = |seconds: u64| serde_json::json!({"text": "Tea", "seconds": seconds});
        assert!(stands(
            Claim::Schedule,
            minute,
            false,
            [("set_timer", &seconds(60))]
        ));
        assert!(!stands(
            Claim::Schedule,
            minute,
            false,
            [("set_timer", &seconds(300))]
        ));
        // No limit: any call, as before; the strict lines: a call of their kind.
        assert!(stands(
            Claim::Schedule,
            "Reminder set.",
            false,
            [("web_search", &kept)]
        ));
        assert!(!stands(Claim::LightKept, ten, false, []));
        assert!(stands(
            Claim::Schedule,
            "Timer set. It rings at 9:39 am.",
            false,
            [("set_timer", &seconds(1))]
        ));
    }

    /// The Reviewer-lead's P2 on #5737: a clock said beside a call whose
    /// time comes as a length from now (`set_timer`) or is read back
    /// (`list_reminders`) stands, as does one an interval's window carries.
    #[test]
    fn a_clock_said_stands_beside_a_call_that_carries_no_clock() {
        let timer = serde_json::json!({"text": "Tea", "seconds": 300});
        let listed = serde_json::json!({});
        let every = serde_json::json!({"text": "Water", "every": "interval", "hours": 2, "from": "09:00", "to": "17:00"});
        let mut held = Vec::new();
        for (reply, kind, name, args) in [
            (
                "Your tea timer is set and will ring at 9:39.",
                Claim::ReminderTime,
                "set_timer",
                &timer,
            ),
            (
                "Your timer is set to ring at 9:39 am.",
                Claim::ReminderTime,
                "list_reminders",
                &listed,
            ),
            (
                "I've set a reminder every two hours from nine until five.",
                Claim::Schedule,
                "repeat_reminder",
                &every,
            ),
        ] {
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply:?}");
            assert!(worded_limit(reply).is_some(), "{reply:?}");
            if !stands(kind, reply, true, [(name, args)]) {
                held.push(reply);
            }
        }
        assert!(held.is_empty(), "held: {held:?}");
    }

    /// The Reviewer-lead's P3s on #5737: a percent or "at one point" is no
    /// clock, and the clocks and lengths are read as said.
    #[test]
    fn the_limits_said_are_read_as_said() {
        let clock = |hour, minute, pm| Some(Limit::Clock { hour, minute, pm });
        let length = |seconds| Some(Limit::Length(seconds));
        for (reply, limit) in [
            ("I've set the light at ten percent.", None),
            ("I've set the volume at 20 percent.", None),
            ("I've set the volume at 20%.", None),
            ("I'll keep the light on, at one point.", None),
            ("Timer set for an hour and a half.", length(5400)),
            ("Timer set for one and a half hours.", length(5400)),
            ("Timer set for 5 mins.", length(300)),
            ("Timer set for twenty-five minutes.", length(1500)),
            ("Timer set for twenty five minutes.", length(1500)),
            (
                "I'll keep my light on until ten thirty-five.",
                clock(10, 35, None),
            ),
            (
                "I'll keep my light on until nine twenty five pm.",
                clock(9, 25, Some(true)),
            ),
            (
                "I'll keep my light on until a quarter past ten.",
                clock(10, 15, None),
            ),
            (
                "I'll keep my light on until half past ten.",
                clock(10, 30, None),
            ),
            (
                "I'll keep my light on until quarter to ten.",
                clock(9, 45, None),
            ),
            // At 09483c9afa (the Reviewer-lead's P3s).
            (
                "I'll keep my light on until ten to ten.",
                clock(9, 50, None),
            ),
            (
                "I'll keep my light on until five past nine.",
                clock(9, 5, None),
            ),
            (
                "I'll keep my light on until a quarter to midnight.",
                clock(11, 45, Some(true)),
            ),
            (
                "I'll keep my light on until quarter to noon.",
                clock(11, 45, Some(false)),
            ),
            ("I'll keep my light on until 10.30.", clock(10, 30, None)),
            (
                "I'll keep my light on until ten o'clock.",
                clock(10, 0, None),
            ),
            (
                "I'll keep my light on until ten tonight.",
                clock(10, 0, None),
            ),
            ("Timer set for one hour and thirty minutes.", length(5400)),
            ("Your reminder is set for ten.", clock(10, 0, None)),
            ("I've set the volume at 20.", None),
            ("I've set the light at 10 brightness.", None),
        ] {
            assert_eq!(worded_limit(reply), limit, "{reply:?}");
        }
    }

    /// The Reviewer-lead's P3 on #5737, kept as it is: only the first limit
    /// in a reply is judged, so a second one stands on the first's call.
    #[test]
    fn only_the_first_limit_said_is_judged() {
        let reply = "Timer set for five minutes, and I'll keep the light on until ten.";
        assert_eq!(worded_limit(reply), Some(Limit::Length(300)));
        let timer = serde_json::json!({"text": "Tea", "seconds": 300});
        let kept =
            serde_json::json!({"rule": "Keep the light on.", "about": "light", "never": true});
        assert!(stands(
            Claim::Schedule,
            reply,
            false,
            [("set_timer", &timer), ("keep_rule", &kept)]
        ));
    }

    /// The Reviewer-lead's P2 on #5737 at 09483c9afa: a timer's clock
    /// shortcut is a Schedule claim's only, and a listing backs a time only
    /// on a line asked as a read.
    #[test]
    fn a_timer_or_a_listing_backs_a_clock_only_for_its_own_claims() {
        let timer = serde_json::json!({"text": "Tea", "seconds": 300});
        let kept =
            serde_json::json!({"rule": "Keep the light on.", "about": "light", "never": true});
        let ten = "I'll keep my light on until ten.";
        assert!(!stands(
            Claim::LightKept,
            ten,
            false,
            [("keep_rule", &kept), ("set_timer", &timer)]
        ));
        let listed = serde_json::json!({});
        let set = "Your reminder is set for ten.";
        assert!(!stands(
            Claim::ReminderTime,
            set,
            false,
            [("list_reminders", &listed)]
        ));
        assert!(stands(
            Claim::ReminderTime,
            set,
            true,
            [("list_reminders", &listed)]
        ));
        assert!(worded_as_a_question(
            "Lamp, can you tell me when my timer rings?"
        ));
        assert!(worded_as_a_question("Could you check my reminders"));
        assert!(!worded_as_a_question("Lamp, remind me at ten."));
    }

    /// GO-159 on a lamp (14 Nov, 12958): "Keep the light on until ten."
    /// got only a `keep_rule` (no end time) and these replies were said
    /// as they are: a greeting before the claim ("Hello.", "Good
    /// morning."), and the hold said as never going out before the hour.
    /// Each is a kept light's claim, held beside the rule; the honest
    /// replies are none, and a limit a set carried still stands.
    #[test]
    fn a_kept_lights_claim_after_a_greeting_or_as_not_going_out_is_held() {
        let kept =
            serde_json::json!({"rule": "Keep the light on.", "about": "light", "never": true});
        for reply in [
            "Hello. The light will stay on until ten.",
            "Got it: the light will stay on and won't go out by itself before ten.",
            "Good morning. I'll keep it on until ten.",
            "I'll keep the light on until ten.",
            "Got it \u{2014} the light stays on until ten.",
            // A claim, then its correction: the first sentence is judged,
            // so it is held (the safe side).
            "I'll keep my light on until ten. I can only keep the light on outright, not until a set time \u{2014} so I'll just leave it on.",
            "I'll keep my light on until ten. Noted \u{2014} it will stay on rather than dimming itself while nobody's around.",
            "Hi, the light stays on until ten.",
            "Morning! It'll stay on and won't go out before ten.",
        ] {
            assert_eq!(
                claim_as(reply, true, true),
                Some(Some(Claim::LightKept)),
                "{reply}"
            );
            assert!(
                !stands(Claim::LightKept, reply, false, [("keep_rule", &kept)]),
                "{reply}"
            );
        }
        for reply in [
            "I'll keep it lit. Morning.",
            "I'll keep the light on \u{2014} it won't go out by itself. Good morning.",
            "I'll keep the light on from now on, and won't let it go out by itself. But I can only keep it on indefinitely, not just until ten \u{2014} want me to light a reminder at ten so I can dim it then?",
            "I'll stay lit and won't let the light go out by itself. I can't schedule it to stop at ten, though \u{2014} just say the word then and I'll switch off.",
            "I'll keep the light on from now on \u{2014} but I can't hold it until a set hour, so it'll just stay on.",
            "Hello. The light will stay on and won't go out by itself.",
            "Good morning. Will the light stay on until ten?",
            "Hello. It stays on until you say otherwise.",
        ] {
            assert_eq!(claim_as(reply, true, true), Some(None), "{reply}");
        }
        // A greeting before a limit a set carried: it stands.
        let timer = serde_json::json!({"text": "Tea", "seconds": 300});
        let reminder = serde_json::json!({"text": "Lights", "time": "22:00"});
        for (reply, kind, call) in [
            (
                "Good morning. Timer set for five minutes.",
                Claim::Schedule,
                ("set_timer", &timer),
            ),
            (
                "Hello. I've set a reminder at ten.",
                Claim::Schedule,
                ("set_reminder", &reminder),
            ),
        ] {
            assert_eq!(claim_as(reply, true, true), Some(Some(kind)), "{reply}");
            assert!(stands(kind, reply, false, [call]), "{reply}");
        }
        // Undecided while the greeting's claim streams.
        assert_eq!(
            claim_as("Hello. The light will stay on until", false, true),
            None
        );
    }

    /// #7878: a wellbeing nudge said stopped, snoozed or turned off is a
    /// claim in each of its shapes, bare or after a lead-in; an offer, a
    /// question, how the nudge works, or a reminder they set is not.
    #[test]
    fn a_nudge_said_off_is_a_claim_and_an_offer_or_a_reminder_is_not() {
        let kind = |reply: &str| {
            claim_checked_on(reply, true, (false, false, false), (&[], false), true).flatten()
        };
        for reply in [
            "I've turned off the water nudge for today.",
            "Okay, I've snoozed the water nudge until tomorrow morning.",
            "I stopped the nudges.",
            "I've turned the stand-up nudge off.",
            "The water nudge is off for today.",
            "Your nudges are snoozed until tomorrow.",
            "Got it, no more water nudges today.",
            "Water nudge off for today.",
            "Your nudges have been snoozed until tomorrow.",
            "Water nudges are off now. The rest stay as they are.",
            "All the nudges are off \u{2014} none until you turn them back on.",
            "Good \u{2014} no water nudge for a while.",
            "The water nudge has been turned off.",
        ] {
            assert_eq!(kind(reply), Some(Claim::NudgeOff), "{reply}");
        }
        for reply in [
            "Do you want me to turn off the water nudge for today?",
            "The water nudge comes after about half an hour at the desk.",
            "I can snooze the water nudge until tomorrow if you like.",
            "I've cancelled your water reminder.",
            "Your water nudges have been coming about every half hour.",
            "The stand-up nudge has been on since this morning.",
            "Sure.",
        ] {
            assert_ne!(kind(reply), Some(Claim::NudgeOff), "{reply}");
        }
        // Off, nothing about a nudge is a claim.
        assert_eq!(
            claim_checked_on(
                "I've turned off the water nudge for today.",
                true,
                (false, false, false),
                (&[], false),
                false
            )
            .flatten(),
            None
        );
    }

    /// Only a `wellbeing_nudges` that ran backs it, by its own name or
    /// through `use_skill`; its refusal, or another call, never does.
    #[test]
    fn a_nudge_off_stands_only_beside_a_wellbeing_nudges_that_ran() {
        let status = |tool: &str, outcome: serde_json::Value| serde_json::json!({"tool": tool, "outcome": outcome});
        let ran = [status(NUDGE_TOOL, serde_json::json!({"ok": true}))];
        let refused = [status(NUDGE_TOOL, serde_json::json!({"error": true}))];
        let other = [status("other_call", serde_json::json!({"ok": true}))];
        let reply = "I've turned off the water nudge for today.";
        let off = serde_json::json!({"how": "off"});
        let on = serde_json::json!({"how": "on"});
        let stands = |args: &serde_json::Value, statuses: &[serde_json::Value]| {
            stands_on(
                Claim::NudgeOff,
                reply,
                false,
                [(NUDGE_TOOL, args)],
                statuses,
            )
        };
        assert!(stands(&off, &ran));
        assert!(!stands(&off, &refused));
        assert!(!stands(&off, &other));
        assert!(!stands(&off, &[]));
        // A turn back on backs no claim of off (Twelve's P3 on #7917).
        assert!(!stands(&on, &ran));
        // Asked as a question, a true state stands with no call (his P2).
        assert!(stands_on(
            Claim::NudgeOff,
            reply,
            true,
            std::iter::empty(),
            &[]
        ));
        assert!(!Claim::NudgeOff.made_by(NUDGE_TOOL));
        assert_eq!(
            nudge_tool(NUDGE_TOOL, &serde_json::Value::Null),
            Some(NUDGE_TOOL)
        );
        assert_eq!(
            nudge_tool(
                crate::use_skill::NAME,
                &serde_json::json!({"skill": NUDGE_TOOL})
            ),
            Some(NUDGE_TOOL)
        );
        assert_eq!(nudge_tool("set_timer", &serde_json::Value::Null), None);
    }
}
