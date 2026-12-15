//! The second voice route: speech-to-text, an OpenAI-compatible chat model
//! and text-to-speech in place of one Live session, configured by
//! [`crate::second_config`].
//!
//! [`Engine`] speaks the provider protocol ([`ProviderInput`] in,
//! [`ProviderOutput`] out) over three services behind [`Services`]; the
//! worker loop in [`worker::run`] carries it over the ordinary provider IPC,
//! as [`crate::fixture_provider`] does; [`worker::serve`] is the process
//! `lamp-voice worker second` (role `second`).
//!
//! A spoken turn: `Started` at once and speech-to-text opened while the
//! person is still talking; at the end, their words (`Transcript` with no
//! request), then the chat answer cut into sentences, each said as a
//! `Transcript` for the request and its audio. Speech of a sentence starts
//! while the chat is still writing the next one; audio keeps sentence order.
//! A written turn is the same from the chat on.
//!
//! With `--sounds-checked` (`LAMP_SHORT_SOUNDS=quiet-room-checked`, #800),
//! a spoken turn whose end came marked as a short sound let through is
//! answered only when what was heard is, whole, a short word said to the
//! lamp ([`crate::not_speech::short_word`]), or it has a word in it and
//! the lamp's own last line was a question in a conversation going on
//! ([`Asked`], 17 October); otherwise it ends quietly after its words, as
//! the Live route holds it. This route has no ears and no eyes, so the
//! heard words and the thread are all that can show it was said to the
//! lamp: a sound said close or facing the lamp but not heard as a short
//! word is held here where the Live route would answer it.
//!
//! With a [`Heed`] (`--attention`, `worker::Heeding`), a spoken turn's words
//! are judged by the Live route's rule for whom it answers before the chat
//! is asked; words it holds end the turn unanswered (#1014).
//!
//! Failures are `TurnFailed` with the stage the coordinator accepts
//! (`coordinator/cloud.rs`): `InputOpen` while the request's input is still
//! coming (speech-to-text could not be opened or fed); `AwaitingResponse`
//! after its end and before any answer audio (final transcript, chat or
//! speech failed); `Responding` once some answer audio was sent.
//! `NotDelivered` is never used: `Started` always comes first. `Interrupted`
//! and `Ended` are never sent.
use crate::provider_flow::PACKET_SAMPLES;
use crate::provider_worker::{FailedStage, Fault, ProviderInput, ProviderOutput, ReminderDeferral};
use futures_util::{StreamExt, future::BoxFuture};
use lamp_ipc::monotonic_us;
use net::{ChatEvent, Message, Sentences};
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc,
    task::{JoinHandle, JoinSet},
};

mod after_forget;
mod agent_reply;

mod held_rename;
pub mod limit_local;
pub mod link;
pub mod name_rule;
pub mod name_ruler;
pub mod name_words;
pub mod net;
pub mod policy;
pub mod probe;
pub mod same_caller;
mod services;
pub mod speech_tags;
mod stage_clocks;
pub mod wordless_call;
pub mod worker;

/// Functions offered in the chat request being measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatTold {
    Every,
    Only(&'static [&'static str]),
    Without(&'static [&'static str]),
}
pub use services::{Listener, Net, Routable, Services};

/// What a refused keep's line said at once needs (#7877), each kept apart
/// so the journal can name the one that failed.
#[derive(Clone, Copy, Debug)]
struct RefusedGate {
    heard: bool,
    first_calls: bool,
    held_forget_ran: bool,
    worded: bool,
    only_keeps: bool,
}

impl RefusedGate {
    /// The first condition that keeps the line from being said, or none;
    /// `refused_all`: every call came back refused with nobody known.
    fn failed(self, refused_all: bool) -> Option<&'static str> {
        [
            (!self.heard, "not a spoken line"),
            (!self.first_calls, "not round 1's first calls"),
            (self.held_forget_ran, "a held forget ran"),
            (self.worded, "the model's words came beside the call"),
            (!self.only_keeps, "the line asks more than a keep"),
            (!refused_all, "not every call was so refused"),
        ]
        .into_iter()
        .find_map(|(fails, why)| fails.then_some(why))
    }
}

#[cfg(test)]
mod tests;

/// Said once before the first answer after a quiet spell, so the person
/// knows the different voice is the lamp's. Never said when this route is
/// the lamp's only voice ([`Engine::announcing`]).
pub const ANNOUNCEMENT: &str = "My voice sounds a little different just now.";
/// How long without an answer before the announcement is said again.
pub const ANNOUNCE_AFTER: Duration = Duration::from_secs(120);
/// The last request is words-only and counts toward the same cap.
pub const MAX_ROUNDS: usize = response_policy::ROUNDS;
pub(crate) const WORDS_AFTER_CAP_NOTE: &str = "(For you to know: this request may call no more functions, and they have heard no answer yet. Answer them now, in a few words, from what the functions above answered: say what was found, or say plainly that you couldn't find it or couldn't do it. Never say you will check again.)";
/// What the lamp says when that round has no words either: never silence
/// after the person waited through every round.
pub(crate) const UNFINISHED_LINE: &str = response_policy::FAILURE;
/// What the lamp says when a request ends at a set that was held, the
/// hearing rule's or the Policy's, after a cancel of the same request took
/// its old one away and nothing replaced it (the first builder's words on
/// #9003): the person would otherwise be left with neither, and told
/// nothing. A request ending at a held schedule call with nothing changed,
/// or after a move, which set its one again, says nothing at all.
pub(crate) const CANCELLED_NOT_SET_LINE: &str =
    "I cancelled the old one, but didn't set the new one.";

/// What a call is answered that can't run once an app the model started in
/// the same round holds the turn (`start_app`, #7415): another app start, a
/// skill made by voice, a sleep or a recording would speak over the app.
pub(crate) const APP_TOOK_THE_TURN: &str = "not run: an app took the turn";
pub const CUE_AFTER: Duration = response_policy::WAIT;
#[cfg(test)]
const BEGIN_WITHIN: Duration = response_policy::BUDGET;
pub const REGION_FILE_ENVIRONMENT: &str = "LAMP_REGION_FILE";
pub const REGION_FILE: &str = "/var/lib/lampos-cloud/region";

/// Whether the region file's text (`None`: missing or unreadable) places
/// the lamp in mainland China.
pub fn in_china(region: Option<&str>) -> bool {
    region.is_some_and(|region| region.trim() == "CN")
}

/// The region file's text, from [`REGION_FILE_ENVIRONMENT`] or
/// [`REGION_FILE`].
pub fn region_from_file() -> Option<String> {
    let path = std::env::var_os(REGION_FILE_ENVIRONMENT)
        .unwrap_or_else(|| std::ffi::OsString::from(REGION_FILE));
    // As one regular file in the cloud's folder, of at most 256 bytes (`others_file`).
    crate::others_file::read_text(std::path::Path::new(&path), 256)
        .ok()
        .flatten()
}

pub const COULD_NOT_LOOK: &str = response_policy::FAILURE;
pub const CARRY_WITHIN: Duration = Duration::from_secs(30);
/// How soon before a line began the conversation's person's face must have
/// been in view for a line no face was seen speaking to be carried as
/// theirs (#4339, `LAMP_CONVERSATION_CARRIES`): their face in view through
/// the line carries it; gone longer, or an empty view from the start, and
/// the line is the room's, as before #4339 (the Reviewer-lead's P2 on #4479,
/// decided by lamp-memory's owner).
pub const CARRY_UNSEEN_WITHIN: Duration = Duration::from_secs(5);
/// How long a line that may go on from the one it cut short waits for a
/// voice print still to come ([`Joined::Coming`]): the same-voice child's
/// prints came 181–311 ms after they were asked on lamp-52e6 on 21 Oct
/// (Seventh on Queue #2602, 17:3x). Only such a line pays it.
pub const JOIN_WAIT: Duration = Duration::from_millis(300);
/// Functions one chat request of this route may be told of. Live's bound of
/// [`lamp_gemini::MAX_TOOLS`] (32) is Gemini Live's; the chat models this
/// route asks take far more (DeepSeek's API up to 128). On lamp-4ace on
/// 22 Oct the lamp's own 17 actions, its skills' and the voice's own came to
/// 37, and Live's bound left out the time, the search and the light scenes
/// from 00:35 on, and the web search too after the look became one of the
/// core at 15:42: "what's the weather in Hanoi" was answered from the
/// lamp's own place, with no search (the owner at the lamp, 16:0x).
/// It was 48 until 17 Nov: by then a product lamp's spoken turn had 52
/// (the voice's own 30 with lamp-services' 3, the actions part's 17,
/// `use_skill`, and the search, its fetch, the weather and the look), so
/// every turn left out the fetch, the time elsewhere, `reports_state` and
/// the weather (lamp-9adf's bound line on #7448, #7433). 64 keeps them with
/// room for what is switched on next, within DeepSeek's 128.
pub const MAX_TOOLS: usize = 64;
/// The most bytes of a function's description this route is held to, its
/// own and not Gemini Live's 1,024 ([`lamp_gemini::MOST_DESCRIPTION_BYTES`]):
/// DeepSeek through the relay is told the descriptions as they are
/// (`net::chat`), and CI holds every description this route declares to
/// this (the first builder's ruling on #8756). One probe through the relay
/// (lamp-52e6, build 16345, 26 Nov 20:35, 56 tools a request, thinking off)
/// had every size taken, 1,024 to 16,384 bytes, its first byte at 177 to
/// 224 ms with no growth with size; 16,384 is the largest measured.
pub const MOST_DESCRIPTION_BYTES: usize = 16_384;
/// How often it asks again meanwhile.
const JOIN_POLL: Duration = Duration::from_millis(25);
/// How soon after the cut line's end a line must begin to be joined with
/// its words ([`Engine::joining_cut_words`]). A join needs one
/// person's sign as well. On lamp-4ace on 21 Oct at 18:36 a played request
/// with a 1.2 s pause in it began its second half 1635 ms after the first
/// half's end, past 1.5 s. 3 s, not 2.5: in the owner's test on lamp-4ace
/// on 22 Oct (19:04-19:08), request 36 began about 2.6 s after request 35,
/// which it cut short, ended (at least 2.14 s by the journal; 35's wait
/// sound came 1.79 s after its end and was cut 0.81 s in), and the
/// others 1.45 to 2.45 s after.
pub const JOIN_WITHIN: Duration = Duration::from_millis(3_000);
/// The most words a chain of lines cut short is asked with, its newest
/// line's own among them ([`Engine::joining_cut_words`]): the oldest pieces
/// past it are let go. People's requests broke into 3 or 4 pieces at
/// natural pauses on lamp-4ace on 22 Oct ("Lamp. / I've been feeling a bit
/// tired lately. / Like, every afternoon, / Why could that be?", 14 words);
/// the longest played request was under 40 words.
pub const CHAIN_MOST_WORDS: usize = 60;
/// How long a chain of lines cut short keeps its oldest piece: past this
/// since that piece's words were kept, it is let go.
pub const CHAIN_MOST_FOR: Duration = Duration::from_secs(20);
/// The function the model looks with on this route ([`Engine::looking_by_call`]).
pub const LOOK_CALL: &str = "take_a_look";
/// What the lamp says as it looks by a call the model made with no words.
pub const LOOKING: &str = "Let me look.";
/// With Gemini's speech, the answer's first piece goes once this many words
/// have come, if no sentence or clause ended sooner
/// ([`Engine::cutting_first_words`]; the first builder on #1712: "cut at the
/// first clause, a comma or about 6 words").
pub const FIRST_WORDS: usize = 6;
/// With the configured voice (ElevenLabs on the lamps), the first piece
/// goes once this many words have come (#1712, the first builder at 18:26:
/// a 9-word first clause waited 2.8 s before it went to the voice).
pub const CONFIGURED_FIRST_WORDS: usize = 4;

/// How many words the answer's first piece waits for.
pub fn first_words_for(gemini_speech: bool) -> usize {
    if gemini_speech {
        FIRST_WORDS
    } else {
        CONFIGURED_FIRST_WORDS
    }
}
/// Cached in the owner's language before the service becomes unavailable.
pub const DOWN_LINE: &str = response_policy::FAILURE;
/// How long 429s must keep coming, with no answer between, before they are
/// taken for a usage limit: a rate burst's per-minute window passes in one.
pub const LIMIT_AFTER: Duration = Duration::from_secs(120);
/// How long after the last usage-limit
/// refusal a line is taken as still at the limit, its chat not asked: after
/// it, one line asks the chat again to find whether the limit has passed,
/// as a held refusal tries once a minute (#4265; Heron on #7612).
pub const LIMIT_TRY_AGAIN: Duration = Duration::from_secs(60);
/// A due timer's line at the usage limit, in
/// place of the chat turn the limit refuses (#7642, V2's ruling A).
pub const LIMIT_TIMER_DONE: &str = "Your timer is done.";
/// [`LIMIT_TIMER_DONE`] for a reminder, its words being the chat's to say.
pub const LIMIT_REMINDER_DUE: &str = "You have a reminder.";

/// Whether a refusal before any word is passing (429, a 5xx), which the slow
/// line suits, or one asking again won't mend.
fn passing(status: u16) -> bool {
    status == 429 || status >= 500
}
/// The kept line is at most 8 s of speech, so the longest is never cut
/// before "ask me again": the Japanese down line is about 6 s (5.97 s in the
/// macOS voice, Reviewer-three's P2 on #4723), and the English reached the
/// old 4 s bound on lamp-c0a4 on 30 Oct (`the down line is 4000 ms`), cut.
/// Three kept lines are at most about 1.2 MB.
const DOWN_LINE_MOST_SAMPLES: usize = 8 * 24_000;
/// The sounds, said by this route's own voice, so at the reply's level.
pub const CUE_WORDS: [&str; 3] = ["Hmm.", "Mm.", "Hm."];
/// A sound is at most 0.6 s, its last 30 ms faded out.
const CUE_MOST_SAMPLES: usize = net::TTS_SAMPLE_RATE as usize * 6 / 10;
const CUE_FADE_SAMPLES: usize = net::TTS_SAMPLE_RATE as usize * 3 / 100;
/// The tool whose call means the words were not for the lamp.
const NOT_FOR_ME: &str = "not_for_me";

/// Told before a round asked again after a reply that only narrated a
/// call as words ("Calling recall about Lily."): not said.
pub(crate) const CALL_ALOUD_NOTE: &str = "(For you to know: your last reply only described a function call in words, and it was not said. Never say a function's name or that you are calling one: call the function itself, or answer in words.)";

/// `history` (the messages before a turn's ask) without the calls kept from
/// earlier turns (`LAMP_HISTORY_KEEPS_CALLS`): each kept call's assistant
/// message and its result, and how many messages went; `None` when it holds
/// none. A chat that refuses them in round 1 (a call given back with no
/// thought signature, or naming a function not offered now) is asked once
/// more without them, so a turn never ends "can't answer" for them (the
/// Reviewer-lead's P2 on #5018).
pub(crate) fn without_kept_calls(history: &[Message]) -> Option<(Vec<Message>, usize)> {
    let kept = |id: Option<&str>| id.is_some_and(|id| id.starts_with(crate::thread::KEPT_CALL_ID));
    let is_kept = |message: &Message| {
        (message.role == "tool" && kept(message.tool_call_id.as_deref()))
            || (message.role == "assistant"
                && !message.tool_calls.is_empty()
                && message
                    .tool_calls
                    .iter()
                    .all(|call| kept(call["id"].as_str())))
    };
    let without: Vec<Message> = history.iter().filter(|m| !is_kept(m)).cloned().collect();
    let dropped = history.len() - without.len();
    (dropped > 0).then_some((without, dropped))
}

/// The arguments a call of `name` made with `args` is kept with for a
/// later turn's history (`LAMP_HISTORY_KEEPS_CALLS`), or `None`: not kept.
/// A call made with none is kept bare, whatever its function. A light's or
/// volume's call ([`crate::tools::is_light_or_volume`]), or a Schedule's
/// ([`crate::tools::SCHEDULE_NAMES`]), is kept with its own arguments, at
/// most [`crate::thread::KEPT_ARGS_BYTES`] of compact JSON (#5045(a));
/// past that, bare if its function takes none
/// ([`crate::tools::LIGHT_OR_VOLUME_BARE`]), else not kept (every
/// Schedule function takes some). Any other call made with arguments (a
/// keep's, a skill's by its own function) is never kept: its arguments are the person's own
/// words, and told bare it would teach calling it bare (Fourteen's P3 on
/// #5018). A Schedule call's arguments (a reminder's text) are the same
/// thread's words, kept in RAM only and never journalled: without them, on
/// lamp-52e6 at 9928 (4 Nov 09:30), a timer set earlier was told in words
/// alone, and "Lamp, set a timer to one minute." was answered "Timer set.
/// It rings at 9:39 am." with no call, and no timer existed.
///
/// A service write ([`crate::services::WRITE`]) is kept with only its
/// fields that are no one's words, [`WRITE_KEPT_FIELDS`]: which service,
/// which action and the send's id, never a recipient, a subject, a body, a
/// title, an event's id or the person's "said" (lamp-06c1 at 11913, 11 Nov:
/// each earlier write was told as words alone, its read-back and its
/// "Added", and the second write of a kind in the conversation was read
/// back by the model itself, no call, three rows of three).
///
/// A skill's call through [`crate::use_skill::NAME`] is kept with its
/// `skill`, `choice`, `flag` and `kind` only, [`SKILL_KEPT_FIELDS`] (a
/// skill's name, a word from its own list, a yes-or-no, a word from its
/// kinds; never the person's words),
/// and only when every field it has is one of those (#7076: on lamp-52e6 on
/// 14 Nov a second "Lamp, I'm unplugging you now." 8 s after a
/// prepare-unplug run was answered in words, `calls=none`: the earlier
/// asks were told as words alone, the lamp's answer with no call).
pub(crate) fn kept_args(name: &str, args: &serde_json::Value) -> Option<serde_json::Value> {
    let bare = || serde_json::Value::Object(serde_json::Map::new());
    // An installed app's tool is kept by its name alone, never an argument
    // (#8406: "a bad knee" never rides a later turn).
    if crate::app_tools::is_app_function(name) || crate::app_tools::was_called(name) {
        return Some(bare());
    }
    if args.as_object().is_none_or(serde_json::Map::is_empty) {
        return Some(bare());
    }
    if name == crate::services::WRITE {
        let kept: serde_json::Map<String, serde_json::Value> = args
            .as_object()?
            .iter()
            .filter(|(field, value)| {
                WRITE_KEPT_FIELDS.contains(&field.as_str()) && value.is_string()
            })
            .map(|(field, value)| (field.clone(), value.clone()))
            .collect();
        let kept = serde_json::Value::Object(kept);
        return (kept.to_string().len() <= crate::thread::KEPT_ARGS_BYTES).then_some(kept);
    }
    if name == crate::use_skill::NAME {
        let fields = args.as_object()?;
        let kept = fields.iter().all(|(field, value)| {
            SKILL_KEPT_FIELDS.contains(&field.as_str()) && (value.is_string() || value.is_boolean())
        }) && fields
            .get("skill")
            .is_some_and(serde_json::Value::is_string);
        return (kept && args.to_string().len() <= crate::thread::KEPT_ARGS_BYTES)
            .then(|| args.clone());
    }
    if !crate::tools::is_light_or_volume(name) && !crate::tools::is_schedule_tool(name) {
        return None;
    }
    if args.to_string().len() <= crate::thread::KEPT_ARGS_BYTES {
        return Some(args.clone());
    }
    crate::tools::LIGHT_OR_VOLUME_BARE
        .contains(&name)
        .then(bare)
}

/// The only fields a kept service write keeps ([`kept_args`]): none is
/// anyone's words. An event's id is left out too: a later write copying an
/// earlier one's would name an event that may be gone.
pub(crate) const WRITE_KEPT_FIELDS: [&str; 3] = ["service", "action", "send_id"];

/// The only fields a kept `use_skill` call may have ([`kept_args`]).
pub(crate) const SKILL_KEPT_FIELDS: [&str; 4] = ["skill", "choice", "flag", "kind"];

/// A kept `confirm_agent_task`, as told in a later turn's history
/// ([`kept_result`]): the task was handed over then, and a later bare "how
/// far is it?" or "is it done?" is about it. On c0a4 (ROW c0a4-5, L4s en)
/// a yes taken in code kept nothing, and the next turn's "how far is it?"
/// got `calls=none` and "How far is what?" (#7930). Read at call time:
/// `check_agent_task` with no task answers the newest work.
/// A new ask, even one in the same words, is a task of its own: on b028
/// (kit-9646 AT, 11 Dec) the same spoken ask 2 min after a done task got
/// `check_agent_task` and the old task read back, 3 of 13 tries (#10207).
pub(crate) const TASK_HANDED_OVER: &str = "(done earlier: handed over then, runs on its own. A bare \"how far is it\", \"is it done\" or \"how's it going\" is about it: call check_agent_task. A new ask, even in the same words, needs its own start_agent_task.)";

/// A kept skill's call, as told in a later turn's history ([`kept_result`]):
/// it ran then, and a new ask for it is a call of its own (#7076).
pub(crate) const SKILL_RAN_EARLIER: &str = "(done earlier: the skill ran then. The rest of its result was not kept. A new ask for it needs its own call.)";

/// A kept service write's result, as told in a later turn's history
/// ([`kept_result`]): its status only, never its read-back.
pub(crate) const WRITE_PREPARED: &str = "(done earlier: prepared, nothing sent; the read_back the lamp said next came from this call, and waited for a yes. The rest of its result was not kept. A new write needs its own call.)";
pub(crate) const WRITE_DONE: &str = "(done earlier: done by the service. The rest of its result was not kept. A new write needs its own call.)";
pub(crate) const WRITE_NOT_DONE: &str = "(done earlier: not done. The rest of its result was not kept. A new write needs its own call.)";

/// A `make_skill` call that removed a skill the person made, asked a
/// remove's question, or turned one off or on, as kept for a later turn's
/// history (`LAMP_HISTORY_KEEPS_CALLS`, #7683): its one argument by the
/// made skill's own name from its answer (`made.json`'s, never the words
/// heard), and its result as one of these fixed lines. Before, no
/// `make_skill` with arguments was kept ([`kept_args`]), so each earlier
/// remove was told as words alone, the lamp's "Remove moon fact?" and
/// "moon fact is removed.", and on lamp-9adf (18 Nov 14:38) "remove
/// planet fact" then "Yes." were answered in words with `calls=none`, and
/// nothing was removed. A make's call is not kept: its arguments are the
/// person's request.
pub(crate) fn kept_made(
    name: &str,
    told: &serde_json::Value,
) -> Option<(serde_json::Value, Option<&'static str>)> {
    if name != crate::made_skill::MAKE || told.get("error").is_some() {
        return None;
    }
    let named = |field: &str| {
        told[field]
            .as_str()
            .filter(|made| !made.is_empty() && made.len() <= crate::thread::KEPT_ARGS_BYTES / 2)
    };
    let (field, made, result) = if let Some(made) = named("removed") {
        (crate::made_remove::REMOVE, made, MADE_REMOVED)
    } else if let Some(made) = named(crate::made_remove::REMOVE)
        && told[crate::skill_write_yes::APPROVE_ID].is_string()
    {
        (crate::made_remove::REMOVE, made, MADE_REMOVE_ASKED)
    } else if let Some(made) = named(crate::made_turn::TURN_OFF) {
        (crate::made_turn::TURN_OFF, made, MADE_TURNED)
    } else if let Some(made) = named(crate::made_turn::TURN_ON) {
        (crate::made_turn::TURN_ON, made, MADE_TURNED)
    } else {
        return None;
    };
    Some((serde_json::json!({ field: made }), Some(result)))
}

/// A kept remove's yes ([`kept_made`]).
pub(crate) const MADE_REMOVED: &str = "(done earlier: removed on their yes to the lamp's question; what the lamp said next came from this call. The rest of its result was not kept. A new remove needs its own make_skill call, which asks them first.)";
/// A kept remove that asked its question ([`kept_made`]).
pub(crate) const MADE_REMOVE_ASKED: &str = "(done earlier: nothing removed yet; the question the lamp asked next came from this call, and waited for their yes. The rest of its result was not kept. A new remove needs its own make_skill call.)";
/// A kept turn off or on ([`kept_made`]).
pub(crate) const MADE_TURNED: &str = "(done earlier: done; what the lamp said next came from this call. The rest of its result was not kept. A new turn off or on needs its own make_skill call.)";

/// What a call answered with an error is kept as, bare, for a later turn's
/// history (`LAMP_HISTORY_KEEPS_CALLS`): never told as a call, only as the
/// note after its turn's words, [`failed_then_note`]
/// (`worker::messages_marked`).
pub(crate) const FAILED_THEN: &str = "(failed then)";

/// A call refused because the body could not move then (lamp-skills'
/// `CANNOT_MOVE`, #6834), kept as [`FAILED_THEN`] is but told later as
/// [`MOVE_THEN_NOTE`] (#8640).
pub(crate) const COULD_NOT_MOVE_THEN: &str = "(could not move then)";

/// How lamp-skills' refusal of a move while the body is down begins
/// (`lamp_skills::CANNOT_MOVE`; the voice does not build on lamp-skills).
pub(crate) const CANNOT_MOVE_SAID: &str = "I can't move right now";

/// Told after the lamp's words of an earlier turn whose move was refused
/// because the body was down (#8640: on lamp-52e6, 26 Nov 07:51, after ten
/// such refusals and lamp-body back, seven "dance" asks in a row got
/// `calls=none` and no dance).
pub(crate) const MOVE_THEN_NOTE: &str = "(For you to know: in that turn your body couldn't move, at that moment only. It may move again now: when they ask you to dance, move or make a gesture, call it again; you are told if it still can't. Never say you can't move unless a call in your own turn just said so.)";

/// Told once after the history of a request whose kept exchanges hold a
/// move refused because the body was down, while the body can move now
/// (`worker::history_told`, `worker::BODY_MOVES`). #8640's row on lamp
/// 16345: once lamp-body was back up the model kept saying its arm and
/// head were stuck and called no dance (0 of 10), with nothing telling it
/// the body moves again.
pub(crate) const MOVES_AGAIN_NOTE: &str = "(For you to know: your body can move again now. What was said earlier about not moving was true then, not now: when they ask you to dance, move or make a gesture, call it.)";

/// Told after the lamp's words of an earlier turn in which `names` were
/// answered with an error: that failure was that one try, never how things
/// stand now. On lamp-9adf at 13929 (17 Nov 23:20) "what time is sunrise
/// tomorrow in Hanoi?", "the top headlines on VnExpress" and "how is Apple
/// stock doing today?" each got `calls=none` and "I couldn't reach …
/// just now", in the weather's own failure words ("the weather couldn't be
/// reached just now"): the history kept the lamp's failure line as words
/// alone, and the model carried it as a lasting state, a search it never
/// tried included.
pub(crate) fn failed_then_note(names: &[&str]) -> String {
    format!(
        "(For you to know: in that turn {} answered with an error. What you said there was about that one try, never how things stand now: for a new ask, call the function again, and say you couldn't reach or do something only when a call in your own turn failed.)",
        names.join(", ")
    )
}

/// What a kept call's result is told as in a later turn's history
/// (`LAMP_HISTORY_KEEPS_CALLS`, [`crate::thread::KeptCall::result`]): a
/// service write's status by its answer `told`, prepared
/// ([`WRITE_PREPARED`]), done ([`WRITE_DONE`], [`crate::services::went`])
/// or neither ([`WRITE_NOT_DONE`]); a skill's call through `use_skill`,
/// [`SKILL_RAN_EARLIER`]; `None` for any other call, told the plain kept
/// result.
pub(crate) fn kept_result(name: &str, told: &serde_json::Value) -> Option<&'static str> {
    // An installed app's tool: its outcome alone, never a word of the
    // result (#8406).
    if crate::app_tools::is_app_function(name) || crate::app_tools::was_called(name) {
        return Some(crate::app_tools::outcome(told));
    }
    if name == crate::use_skill::NAME {
        return Some(SKILL_RAN_EARLIER);
    }
    // A task handed over, by the model's confirm or by the yes taken in
    // code, is told as running, for a bare "how far is it?" later (#7930).
    if name == crate::agent_tasks::CONFIRM {
        return (told.get("handing_over") == Some(&serde_json::Value::Bool(true)))
            .then_some(TASK_HANDED_OVER);
    }
    if name != crate::services::WRITE {
        return None;
    }
    Some(if crate::services::went(told) {
        WRITE_DONE
    } else if told
        .get("read_back")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|read_back| !read_back.trim().is_empty())
        && told
            .get("send_id")
            .and_then(serde_json::Value::as_str)
            .is_some()
    {
        WRITE_PREPARED
    } else {
        WRITE_NOT_DONE
    })
}

/// Told before a round asked again after a reply that was only a step's
/// own word with no call ("Louder.", lamp-52e6, 3 Nov): not said, and
/// nothing changed.
pub(crate) fn step_alone_note(word: &str) -> String {
    format!(
        "(For you to know: your last reply was only \"{word}\" and called no function, so nothing changed, and it was not said. Words alone never change the light or the volume: to make the change, call its function now; the lamp says the word itself after the call. If no change was asked for, answer in words.)"
    )
}
/// Microphone packets (10 ms each) held while speech-to-text connects:
/// 30 s, more than its 10 s connect bound and as much as the coordinator
/// replays at once when a line moves to this route (`coordinator/second.rs`).
const AUDIO_QUEUE: usize = 3_000;
/// Output events waiting for the worker loop; the rest wait in their task.
const OUTPUT_QUEUE: usize = 4;
/// Sentences queued ahead of the one being said.
const SENTENCES_AHEAD: usize = 2;
/// Packets of one sentence held while an earlier one is said: a whole
/// reply's worth, so a waiting download is never left unread for long.
const SENTENCE_PACKETS: usize = crate::provider_flow::MAX_REPLY_SAMPLES / PACKET_SAMPLES;

/// Runs one tool call: `(request, heard, name, arguments)` to the result the
/// model reads. `heard` is false for a request the lamp wrote itself (a
/// `Written` turn): nothing anyone said can confirm work in it, as on the
/// Live route (`tools::run_call`).
pub type ToolRunner =
    Arc<dyn Fn(u64, bool, String, Value) -> BoxFuture<'static, Value> + Send + Sync>;
/// A tool runner carrying the admitted request's immutable memory authority.
/// The second route's guard showed a request's own ask for everything
/// (#3608): its words now, the same person's ask just before, or their yes
/// to one held. Only this module makes one, so only this route can mark a
/// request as asking for everything, the mark a forget of everything needs
/// before it takes the face too
/// ([`crate::memory_scope::ScopeLease::mark_everything_asked`], #3564).
pub(crate) struct EverythingShown(());

/// A carried line's held keep released by its person's own seen yes
/// ([`take_held_forget`]). Only this module makes one, so only the second
/// route's held run marks a request's `remember` as that yes
/// ([`crate::memory_scope::ScopeLease::release_held_keep`]).
pub(crate) struct HeldKeepYes(());

/// A one-face line's person's yes to the named forget the lamp asked them
/// about once (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, the PM's cost ruling on
/// #5627, [`ask_once_forget`]). Only this module makes one, so only that
/// yes marks the one forget by id that may run on such a line
/// ([`crate::memory_scope::ScopeLease::mark_forget_agreed`]).
pub(crate) struct OneFaceForgetYes(());

/// [`OneFaceForgetYes`] for a test of the memory route's agreed forget.
#[cfg(test)]
pub(crate) fn one_face_forget_yes_for_test() -> OneFaceForgetYes {
    OneFaceForgetYes(())
}

/// [`EverythingShown`] for a test of the face step itself.
#[cfg(test)]
pub(crate) fn everything_shown_for_test() -> EverythingShown {
    EverythingShown(())
}

pub type ScopedToolRunner = Arc<
    dyn Fn(u64, bool, String, Value, crate::memory_scope::ScopeLease) -> BoxFuture<'static, Value>
        + Send
        + Sync,
>;
/// A separate capability for the worker's microphone turns. Messages receives
/// only `ToolRunner`, even when a text message asks to speak its answer aloud.
pub(crate) type RequestedAudioRunner = Arc<
    dyn Fn(
            lamp_msgs::RequestedAudioContext,
            lamp_gemini::ToolCall,
            crate::memory_scope::ScopeLease,
        ) -> BoxFuture<'static, crate::tools::ToolAnswer>
        + Send
        + Sync,
>;

#[derive(Clone, Copy)]
struct SpokenTurn {
    request: u64,
    session: u64,
    privacy_generation: u64,
    captured: bool,
    setup_words: Option<[u8; 32]>,
    enrollment_generation: crate::remember_speaker::Generation,
}

fn setup_words_digest(words: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(words.as_bytes()).into()
}

fn setup_authorized(shared: &Shared, turn: SpokenTurn) -> bool {
    crate::onboarding::walk_v2::on()
        && !shared.private_now.load(Ordering::SeqCst)
        && shared
            .setup_authority
            .lock()
            .is_ok_and(|authority| *authority == Some((turn.request, turn.privacy_generation)))
        && shared
            .begun
            .lock()
            .is_ok_and(|begun| *begun == Some((turn.request, turn.session)))
}

// The background room-speaker publish must use the request's existing proof;
// the room reading itself supplies no enrollment evidence.
fn publish_room_line(
    mut seen: crate::speaking_faces::LineSeen,
    remember_speaker: bool,
    lease: Option<&crate::memory_scope::ScopeLease>,
) {
    if remember_speaker {
        if let Some(lease) = lease {
            crate::speaking_faces::saw_line_scoped(seen, lease);
        }
    } else {
        // The off path keeps room-speaker attribution without enrollment.
        seen.enrollment = None;
        crate::speaking_faces::saw_line(seen);
    }
}

fn audio_scope_current(
    scope: &crate::memory_scope::ScopeLease,
    context: &lamp_msgs::RequestedAudioContext,
) -> bool {
    scope.is_current()
        && scope.key().request == context.request
        && scope.key().session == context.provider_session
        && crate::process::boot_text(scope.key().worker) == context.worker_boot
}

/// The system message for a turn, built when the turn's chat begins.
pub type System = Arc<dyn Fn() -> Told + Send + Sync>;
/// The system message built for the admitted request's immutable scope, never
/// for whoever is in view when the chat begins.
pub type ScopedSystem = Arc<dyn Fn(&crate::memory_scope::ScopeLease) -> Told + Send + Sync>;

/// What a turn's chat is told: the system message, and the exchanges just
/// before it as messages (user, then assistant), oldest first. Both come
/// from the thread, so they are the person's at the lamp only and nothing
/// that was forgotten (`crate::thread::Thread::forget`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Told {
    pub text: String,
    /// What changes from one turn to the next (the memory note, the time,
    /// the room's facts and the thread), told as a system message after
    /// the exchanges, so `text` keeps only what stays. `None`: all in `text`.
    pub after: Option<String>,
    pub history: Vec<Message>,
}
impl From<String> for Told {
    /// With no exchanges before it.
    fn from(text: String) -> Self {
        Self {
            text,
            after: None,
            history: Vec::new(),
        }
    }
}
impl Told {
    /// The chat's messages before a turn's notes and words: the system
    /// message, the exchanges, then [`Self::after`]. What stays from one
    /// request to the next comes first, as a service's prompt cache holds
    /// only a prefix that is the same as before (#1712, the first builder
    /// at 18:56: DeepSeek's `prompt_cache_hit_tokens`).
    pub fn messages(self) -> Vec<Message> {
        let mut messages = vec![Message::system(self.text)];
        messages.extend(self.history);
        messages.extend(self.after.map(Message::system));
        messages
    }

    /// Without `section` wherever its system text holds it (a dated
    /// follow-up's, reviewer-two's P2 on #3059); the exchanges as they are.
    pub fn without(mut self, section: &str) -> Self {
        if section.is_empty() {
            return self;
        }
        self.text = self.text.replace(section, "");
        self.after = self.after.map(|after| after.replace(section, ""));
        self
    }
}

/// What the model is told when its answer to a line said to the lamp by name
/// had no words and called nothing (retry after an empty reply).
pub(crate) const NO_WORDS_AGAIN_NOTE: &str = "(For you to know: they called you by name and your answer had no words, so they heard nothing. Answer them now, in a few words. If you can't, say so briefly.)";

/// What the lamp says when the model's second answer to a line said to it
/// by name has no words either (retry after an empty reply): never
/// silence after its name.
pub(crate) const NO_WORDS_LINE: &str = "Sorry, I lost my words there. Could you ask me again?";

/// How long a parked look's ask is kept on the second route
/// (`LAMP_LOOK_OUTLASTS_WORDLESS`): the coordinator's wait for the lines
/// that parked it ([`crate::sight::PARKED_LOOK_WAITS`]), then the look's
/// own wait to begin once it goes on, counted afresh
/// ([`crate::sight::LOOK_BEGINS_WITHIN`]), and [`PARKED_ASK_SLACK`] for its
/// look turn to reach this route. So a look the coordinator still sends
/// always finds its ask here (the Reviewer-lead's P3 on #9684: at 30 s, a
/// look sent at the edge lost "They asked").
pub(crate) const PARKED_ASK_KEPT: std::time::Duration = std::time::Duration::from_secs(
    crate::sight::PARKED_LOOK_WAITS.as_secs()
        + crate::sight::LOOK_BEGINS_WITHIN.as_secs()
        + PARKED_ASK_SLACK.as_secs(),
);

/// [`PARKED_ASK_KEPT`]'s margin past the coordinator's two waits: this
/// route parks the ask as the newer line's turn begins here, which can be a
/// little before the coordinator parks the look.
pub(crate) const PARKED_ASK_SLACK: std::time::Duration = std::time::Duration::from_secs(5);

/// Where the worker reads whether a person's words cut short by a line let
/// out, and not joined to it, are answered in its place when that line's
/// answer only declines ([`Engine::answering_cut_words_a_decline_leaves`]):
/// `on`, and nothing else. On lamp-52e6 on 10 Nov 09:5x an 8-word ask cut
/// by a 1-word line in a busy room with no face seen was let go, and the
/// model's `not_for_me` on the one word left it unanswered (#5961).
pub const CUT_ASK_ANSWERED_ENVIRONMENT: &str = "LAMP_CUT_ASK_ANSWERED";

/// What a turn of short answers is said when its calls' own lines differ
/// ("Brighter." with "Quieter."): one line, never two (#2877).
pub(crate) const SHORT_DONE_TOGETHER: &str = "Done.";

/// Why a line is held by [`crate::for_me::admit`]: no call and no
/// conversation going on.
pub(crate) const SIMPLE_HELD: &str = "not \"Hey Lamp\", and no conversation going on";

/// Why a line is held by [`crate::for_me::admit`]: nothing was said
/// in it (a sound, a cough, room noise), and no tap.
pub(crate) const SIMPLE_NO_WORDS: &str = "no words heard in it";

pub(crate) fn unless_simple(value: Option<String>) -> Option<String> {
    // Live has its own admission logic. Do not disable it on migrated units.
    value.filter(|_| !crate::coordinator::second_is_primary())
}

/// [`unless_simple`] with the switch given.
#[cfg(test)]
pub(crate) fn unless_simple_with(value: Option<String>, simple: bool) -> Option<String> {
    value.filter(|_| !simple)
}

/// Where the worker reads whether a reply to a line told
/// `worker::CONVERSATION_ALONE` that opens with the words "not for me" is
/// taken as `not_for_me` ([`Engine::declining_in_words`]): `on`, and nothing
/// else.
pub const NOT_FOR_ME_WORDS_ENVIRONMENT: &str = "LAMP_NOT_FOR_ME_WORDS";

/// Where the worker reads whether a line that cut the one before it short
/// is asked with that one's words when the same person said both: `on`,
/// and nothing else ([`Engine::joining_cut_words`]). On lamp-4ace on 21 Oct
/// a line's words were let go when the next one cut them short 31 times,
/// most in two-person scenes, where that is right (the first builder on
/// Queue #2602 at 17:22); a person who paused mid-request lost its first
/// half the same way (Eighth's long request).
pub const JOIN_CUT_WORDS_ENVIRONMENT: &str = "LAMP_JOIN_CUT_WORDS";

/// Where the worker reads whether the join of cut words reads the voice
/// prints made for the linked services (`LAMP_SAME_VOICE_FOR=services`), or,
/// where none are made (the private room, no services), prints of its own:
/// `on`, and nothing else (#8003: on lamp-9adf on 19 Nov one person's 21 s
/// request said in the dark was heard as five lines, and only the last was
/// asked). Only with [`JOIN_CUT_WORDS_ENVIRONMENT`].
pub const JOIN_SAME_VOICE_ENVIRONMENT: &str = "LAMP_JOIN_SAME_VOICE";

#[cfg(test)]
thread_local! {
    /// [`ONE_FACE_FORGETS_ON_YES_ENVIRONMENT`] for one test's own thread
    /// ([`set_one_face_forgets_on_yes_for_test`]).
    static ONE_FACE_FORGETS_ON_YES_FOR_TEST: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// The product never treats a single face as authorization.
pub fn one_face_forgets_on_yes() -> bool {
    #[cfg(test)]
    if let Some(on) = ONE_FACE_FORGETS_ON_YES_FOR_TEST.with(std::cell::Cell::get) {
        return on;
    }
    false
}

/// [`ONE_FACE_FORGETS_ON_YES_ENVIRONMENT`] on or off for the calling test's
/// thread alone; `None` reads the environment again.
#[cfg(test)]
pub(crate) fn set_one_face_forgets_on_yes_for_test(on: Option<bool>) {
    ONE_FACE_FORGETS_ON_YES_FOR_TEST.with(|cell| cell.set(on));
}

/// Talks dropped by a refused forget they asked for
/// ([`refused_forget_drops`]), for the journal's count and tests.
#[cfg(not(test))]
pub static REFUSED_FORGET_TALK_DROPS: AtomicU64 = AtomicU64::new(0);

/// Whether a refused `forget` or `forget_everything` drops the talk: one
/// they `asked` for (their words on this line). A forget they asked for,
/// refused before the memory (the one-face rule, [`one_face_refused`], among
/// others), drops the conversation's thread and running notes
/// (`thread::Thread::forget_talk`, never the waiting service write) once the
/// round's calls are answered, as a forget that reaches the memory already
/// does, so what was said before it is never told to a later turn (#10166).
/// A forget held for their yes, asked about once, or called unasked drops
/// nothing.
pub(crate) fn refused_forget_drops(name: &str, asked: bool) -> bool {
    matches!(
        name,
        crate::remember::FORGET | crate::remember::FORGET_EVERYTHING
    ) && asked
}

/// A forget refused past the round's own checks (the late look in
/// `tools`, a held forget's run, the never-kept note): it ran only because
/// it was asked for, or their yes ran it. The drop waits for the round's
/// calls to be answered, or the turn's end, never mid-call.
#[cfg(not(test))]
static REFUSED_FORGET_WAITS: AtomicBool = AtomicBool::new(false);

// Every test that refuses an asked forget drops now, so tests running
// beside each other must not take or count one another's.
#[cfg(test)]
pub static REFUSED_FORGET_TALK_DROPS: PerTestThread = PerTestThread(&DROPS_HERE);
#[cfg(test)]
static REFUSED_FORGET_WAITS: PerTestThread = PerTestThread(&WAITS_HERE);
#[cfg(test)]
thread_local! {
    static DROPS_HERE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static WAITS_HERE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The two statics above in a test build: each test's own thread's value.
#[cfg(test)]
pub struct PerTestThread(&'static std::thread::LocalKey<std::cell::Cell<u64>>);

#[cfg(test)]
impl PerTestThread {
    pub fn load(&self, _: Ordering) -> u64 {
        self.0.with(std::cell::Cell::get)
    }

    fn fetch_add(&self, more: u64, _: Ordering) {
        self.0.with(|held| held.set(held.get() + more));
    }

    fn store(&self, on: bool, _: Ordering) {
        self.0.with(|held| held.set(u64::from(on)));
    }

    fn swap(&self, on: bool, _: Ordering) -> bool {
        self.0.with(|held| held.replace(u64::from(on)) != 0)
    }
}

/// [`REFUSED_FORGET_WAITS`] set for `name`'s refusal.
pub(crate) fn refused_forget_waits(name: &str) {
    if refused_forget_drops(name, true) {
        REFUSED_FORGET_WAITS.store(true, Ordering::Release);
    }
}

/// A waiting refusal taken: whether one waited.
pub(crate) fn take_refused_forget_wait() -> bool {
    REFUSED_FORGET_WAITS.swap(false, Ordering::AcqRel)
}

/// A forget they asked for, refused before the memory: the conversation's
/// thread and running notes go (`thread::Thread::forget_talk`). `why`: the
/// refusal, for the journal.
pub(crate) fn drop_refused_forget_talk(why: &str) {
    crate::thread::THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .forget_talk();
    REFUSED_FORGET_TALK_DROPS.fetch_add(1, Ordering::AcqRel);
    eprintln!(
        "lamp-voice second: a forget they asked for was refused ({why}); the conversation's thread is dropped"
    );
}

/// What a `not_for_me` is answered in a turn named to a face
/// (#2191): the model is asked once more.
pub(crate) const NAMED_TO_A_FACE_ANSWER: &str =
    "Not taken: they called you by name while facing you, so this is said to you. Answer them.";

/// Where the worker reads whether a skill's answer with `"look": true`
/// (`skills/look-for-things`' `look_for`, #941) asks the coordinator for
/// the turn's full look, as on the Live route ([`Engine::looking_for_skills`]):
/// `on`, and nothing else.
pub const SKILL_LOOK_ENVIRONMENT: &str = "LAMP_SECOND_SKILL_LOOK";

/// The note after a round's call results, when that round said `said`
/// before its calls: the person heard it, so the next round says only what
/// the results add ([`Engine::saying_once`]).
pub(crate) fn said_once_note(said: &str) -> String {
    format!(
        "(For you to know, not to answer: before these calls you already said aloud \"{}\", and the person heard it. Do not say it again in other words or confirm twice. Say only what the results add that you have not said, such as the time it is set for or that it failed, in a few words, or nothing if they add nothing.)",
        said.trim()
    )
}

use crate::confirmation::short_done_line;
#[cfg(test)]
pub(crate) use crate::confirmation::timer_line;

/// Whether `said` plainly holds more than one ask, so the round after an
/// answer at once is still asked (`LAMP_SECOND_SAY_WITH_CALL`, #2135). A
/// dropped question is the bad failure and a second confirmation the safe
/// one, so it leans to more. The words are cut into clauses at a sentence's
/// end (not a point between digits, "2.5"), a comma or semicolon, and
/// "and", "also", "then" or "plus"; a clause of only thanks, a greeting, the
/// name or "okay" asks nothing, nor does the line's first word set off as a
/// name is ([`first_word_set_off`]), the lamp called however its name was
/// heard ("Amen. Make it warmer.", "Hey, Lynn. It's too bright.": macOS
/// `say`'s "Hey Lamp" on candidate 9276 on lamp-4ace, the first builder on
/// #4710, 21:4x), unless a question mark sets it off or it is a word of an
/// ask ("Weather? …", "Brighter, and …"); a call's own words ("take out
/// the trash and recycling", a reminder's `text`) are its ask. It is more when a clause
/// holds no word of a light, the volume or a timer ("what's the weather"),
/// when a clause after the first is a question ("Make it cozy, what's on my
/// calendar today?", where "on" alone would pass), or when there are more
/// clauses than the round's calls. "Make it warmer." "It's too bright."
/// "Make it warmer and brighter." (two calls), "Make it cozy." (two calls)
/// and "Make it warmer. Thanks!" are one (Reviewer-three's P2s on #4726 and
/// #4729). With one ask, the turn ends with the acting part's words: on
/// lamp-4ace on 31 Oct the next round, told the lamp had answered, said the
/// reminder again in other words ("Two minutes — I'll nudge you at 12:03.",
/// the first builder on #4710).
pub(crate) fn asks_more(said: &str, calls: &[net::ToolCall]) -> bool {
    const JOINING: [&str; 4] = ["and", "also", "then", "plus"];
    const FILLER: [&str; 18] = [
        "thanks", "thank", "you", "please", "okay", "ok", "cheers", "lamp", "hey", "hi", "hello",
        "great", "cool", "now", "so", "oh", "much", "very",
    ];
    const ASKING: [&str; 21] = [
        "what", "what's", "whats", "how", "how's", "when", "where", "who", "who's", "why", "which",
        "whose", "is", "are", "can", "could", "will", "would", "do", "does", "tell",
    ];
    // The starts of words a light, volume or timer ask holds.
    const CHANGING: [&str; 30] = [
        "bright", "dim", "dark", "warm", "cool", "cozy", "cosy", "colo", "light", "glow", "red",
        "blue", "green", "yellow", "white", "pink", "purple", "orange", "loud", "quiet", "soft",
        "volume", "sound", "music", "timer", "remind", "minute", "second", "hour", "alarm",
    ];
    const TURNING: [&str; 6] = ["on", "off", "up", "down", "turn", "switch"];
    // The line's first word set off as a name is: the lamp called, asking
    // nothing, when more follows it.
    let said = match first_word_set_off(said) {
        Some((start, end)) => {
            let word = said[start..end].to_lowercase();
            let rest = said[end..].trim_start();
            let of_an_ask = ASKING.contains(&word.as_str())
                || TURNING.contains(&word.as_str())
                || CHANGING.iter().any(|stem| word.starts_with(stem));
            let more = rest[1.min(rest.len())..].contains(char::is_alphanumeric);
            if !of_an_ask && !rest.starts_with('?') && more {
                &rest[1..]
            } else {
                said
            }
        }
        None => said,
    };
    let mut line = said.to_lowercase();
    for text in calls.iter().filter_map(|call| call.args["text"].as_str()) {
        let text = text.trim().to_lowercase();
        if !text.is_empty() {
            line = line.replace(&text, " ");
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let digit = |at: Option<usize>| {
        at.and_then(|at| chars.get(at))
            .is_some_and(char::is_ascii_digit)
    };
    // Each part with whether it ended with a question mark.
    let mut parts: Vec<(String, bool)> = vec![(String::new(), false)];
    for (at, &c) in chars.iter().enumerate() {
        match c {
            '.' if digit(at.checked_sub(1)) && digit(Some(at + 1)) => {
                parts.last_mut().expect("a part").0.push(c)
            }
            '.' | '!' | '?' | ',' | ';' => {
                parts.last_mut().expect("a part").1 = c == '?';
                parts.push((String::new(), false));
            }
            _ => parts.last_mut().expect("a part").0.push(c),
        }
    }
    let mut clauses: usize = 0;
    for (part, asked) in &parts {
        let words: Vec<&str> = part
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|word| !word.is_empty())
            .collect();
        // "Two and a half minutes", as speech to text writes it: an "and"
        // before a fraction joins a number, not two asks (Reviewer-three on
        // the first builder's run of 31 Oct, 15:34).
        let fraction = |at: usize| {
            matches!(
                words.get(at + 1..),
                Some(["a", "half" | "quarter", ..] | ["half", ..])
            )
        };
        let mut clause: Vec<&str> = Vec::new();
        for at in 0..=words.len() {
            let word = words.get(at).copied();
            if let Some(word) = word
                && (!JOINING.contains(&word) || (word == "and" && fraction(at)))
            {
                clause.push(word);
                continue;
            }
            let last = word.is_none();
            if clause.iter().any(|word| !FILLER.contains(word)) {
                clauses += 1;
                let changes = clause.iter().any(|word| {
                    TURNING.contains(word) || CHANGING.iter().any(|stem| word.starts_with(stem))
                });
                let question =
                    clause.first().is_some_and(|word| ASKING.contains(word)) || (last && *asked);
                if !changes || (clauses > 1 && question) {
                    return true;
                }
            }
            clause.clear();
        }
    }
    clauses > calls.len().max(1)
}

/// An `HH:MM` clock on a 12-hour clock: "07:52" is "7:52 am", "19:52"
/// "7:52 pm", "00:05" "12:05 am" and "12:30" "12:30 pm". `None` for
/// anything but a 24-hour `HH:MM`.
pub(crate) fn spoken_clock(clock: &str) -> Option<String> {
    let (hour, minute) = clock.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 {
        return None;
    }
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    if hour > 23 || minute > 59 {
        return None;
    }
    let half = if hour < 12 { "am" } else { "pm" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    Some(format!("{hour}:{minute:02} {half}"))
}

/// The note the round after an answer at once is asked with
/// (`LAMP_SECOND_SAY_WITH_CALL`): the acting part's `line` was already said
/// aloud and heard, as [`said_once_note`] tells the model's own words. Told
/// only that the lamp "says" it, round 2 said each of
/// three "already"s again in its own words on candidate 9276 ("Already as
/// warm as I go — that's my limit.", the first builder on #4710, 21:4x).
pub(crate) fn said_at_once_note(line: &str) -> String {
    format!(
        "(For you to know, not to answer: the lamp itself already said aloud \"{line}\" for this, and the person heard it. Do not say it again, in other words, or say what changed or didn't. If they asked for anything else in the same words, answer only that. If there is no further answer, return exactly {SILENT_AFTER_MARKER}, a control marker the lamp does not speak. Do not write Nothing or describe your silence instead of that marker; ordinary words, including Nothing when it answers a further question, are still spoken.)"
    )
}

/// An explicit end after the acting part already answered. Ordinary words,
/// including "Nothing." as an answer to a further question, stay words.
const SILENT_AFTER_MARKER: &str = "<no_further_answer>";

/// Only a possible leading marker waits for more text, at most the marker's
/// length. Divergent text is released in that same chunk; no round is added.
#[derive(Default)]
struct SilentAfter {
    held: String,
    decided: bool,
}

impl SilentAfter {
    fn piece(&mut self, piece: String) -> String {
        if self.decided {
            return piece;
        }
        let piece = if self.held.is_empty() {
            piece.trim_start()
        } else {
            piece.as_str()
        };
        let mut text = std::mem::take(&mut self.held);
        text.push_str(piece);
        if let Some(rest) = text.strip_prefix(SILENT_AFTER_MARKER) {
            self.decided = true;
            return rest.to_owned();
        }
        if SILENT_AFTER_MARKER.starts_with(&text) {
            self.held = text;
            return String::new();
        }
        self.decided = true;
        text
    }

    /// An incomplete marker is ordinary text, not a reason to lose words.
    fn finish(&mut self) -> String {
        self.decided = true;
        std::mem::take(&mut self.held)
    }
}
/// Whether a spoken turn's words were said to the lamp, judged before they
/// are answered: `(request, (began_us, ended_us), heard)` to why it is not
/// answered, or nothing. The window is the microphone's read time of the
/// request's first and last packets, so a line replayed to this route keeps
/// the time it was said. The worker's is the Live route's own rule
/// (`worker::Heeding`, `crate::attention`).
/// The rule's verdict on a spoken turn: its request, when its line was said,
/// what was heard, the request it goes on from (`continues`): the one
/// begun just before it, in the same session; and how long its sound began
/// before its usual start by a soft start's lead, in microseconds, when its
/// window begins with its own first sound, else 0 (#4226).
pub type Heed =
    Arc<dyn Fn(u64, (u64, u64), &str, Option<u64>, u64) -> Option<&'static str> + Send + Sync>;
/// The rule is told a request began in a turn a computer opened
/// (`ProviderInput::TurnOpened`, `crate::control_turn`): its line is a call,
/// as a tap's (`crate::attention::Attention::turn_opened`).
pub type Opened = Arc<dyn Fn(u64) + Send + Sync>;
/// Whether the same person said a line cut short and the line that cut it
/// ([`Engine::joining_cut_words`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Joined {
    /// The same person, and why: the two lines' voices, or one face seen
    /// speaking both.
    Same(&'static str),
    /// No sign of a second person, and what was seen, in counts: at most
    /// one face in view, no other voice heard in the conversation, no two
    /// faces seen speaking. A line let out is asked with the cut words; a
    /// held one is not, since only the voices or one face tell whose its
    /// words are (owner's test on lamp-4ace on 22 Oct, 19:04-19:08: 5 of 28
    /// lines were a request's second half answered alone, with neither a
    /// voice print nor a speaking face to join them).
    NoSecond(String),
    /// A print still to come, and what is known without it, for once
    /// [`JOIN_WAIT`] is over.
    Coming(Box<Joined>),
    /// Two people, or nothing to tell, and which: the cut line's words go,
    /// as today, and the journal says why.
    Not(String),
}
/// Why [`Joined::Not`] when two faces were seen speaking the two lines.
pub const TWO_FACES_SPEAKING: &str = "two faces were seen speaking them";
/// How [`Joined::Not`]'s why opens when the two lines' voice prints are
/// two people's, the cosine after it.
pub const TWO_VOICES: &str = "two voices (cosine";
/// Why [`Joined::Not`] when no one-speaker check is set
/// ([`Engine::telling_one_speaker`]).
pub const NOTHING_TELLS_ONE_SPEAKER: &str = "nothing here tells whether one person said both";
/// How the last sign in [`Joined::Not`]'s why opens when no room was kept
/// for a line (the worker's `no_second_person`), its request after it.
pub const NOTHING_KEPT_OF_THE_ROOM: &str = "nothing kept of the room at request";
/// How the last sign in [`Joined::Not`]'s why ends when at most one face
/// was in view at each line, and the room was neither busy nor known to be
/// quiet (the worker's `no_second_person`).
pub const ROOM_NOT_KNOWN_QUIET: &str = ", in a room not known to be quiet";

impl Joined {
    /// Whether the verdict told the two lines apart: two faces seen
    /// speaking them, or two voices by their prints. Not a refusal for
    /// want of a sign, nor a sign of someone else in the room (#7976:
    /// only a line nothing could tell apart is held as a split one).
    pub fn told_apart(&self) -> bool {
        matches!(self, Joined::Not(why) if why == TWO_FACES_SPEAKING || why.starts_with(TWO_VOICES))
    }

    /// Whether the verdict is "not one person" for want of evidence alone
    /// (`LAMP_CALLED_NAME_JOINS`, #10108): its last sign is that nothing
    /// tells one speaker, that no room was kept, or that the room, with at
    /// most one face in view at each line, was not known to be quiet. Any
    /// other sign is evidence of a second person (two faces or two voices
    /// telling the lines apart, another voice or two faces speaking in the
    /// conversation, more than one face in view, a busy room) or a reason
    /// not known here: false.
    pub fn for_want_of_a_sign(&self) -> bool {
        let Joined::Not(why) = self else {
            return false;
        };
        let sign = why.rsplit("; ").next().unwrap_or(why);
        sign == NOTHING_TELLS_ONE_SPEAKER
            || sign.starts_with(NOTHING_KEPT_OF_THE_ROOM)
            || sign.ends_with(ROOM_NOT_KNOWN_QUIET)
    }
}

/// Asked of the line cut short and the line that cut it, by request.
pub type SameSpeaker = Arc<dyn Fn(u64, u64) -> Joined + Send + Sync>;
/// Where a spoken turn's verdict is said (`voice/turn`, #1155): its
/// request, and whether it is answered or its answer held back.
pub type Verdicts = Arc<dyn Fn(u64, lamp_msgs::TurnVerdict) + Send + Sync>;
/// Where a turn's decision is said (`voice/decision`, #7267): names and
/// numbers only.
pub type Decisions = Arc<dyn Fn(lamp_msgs::VoiceDecision) + Send + Sync>;
/// Where a turn's exchange with the model is said (`voice/exchange`,
/// #9211): the exchange, its words in it when they were kept, and whether
/// the lamp answered the turn, the only turn whose words may go anywhere.
pub type Exchanges = Arc<dyn Fn(lamp_msgs::VoiceExchange, bool) + Send + Sync>;
/// Told that `request` ended as a cut-in over the lamp's answer
/// (`ProviderInput::End { cut_in: true }`), before the rule judges it.
pub type CutIn = Arc<dyn Fn(u64) + Send + Sync>;
/// After the rule held `request`: why it was held as unclear, if it was, and
/// whether the lamp hums for it (a misheard cut-in, `LAMP_MISHEARD_HUM`), as
/// the Live worker tells the coordinator (`ProviderOutput::Unclear`, #926).
pub type AskAgain = Arc<dyn Fn(u64) -> Option<(&'static str, bool)> + Send + Sync>;
/// A spoken line's sound as this route takes it, for the same-voice check
/// (`LAMP_SAME_VOICE_MODEL`, `worker::Heeding::hear`): its start, said over
/// the lamp's voice or not, its samples, and its end.
pub enum Heard<'a> {
    Began {
        over_the_lamps_voice: bool,
    },
    /// Begun over nothing of the lamp's but the last request's wait sound:
    /// in the clear, but not printed for the same-voice check.
    BeganOverTheWaitSound,
    Samples(&'a [i16]),
    Ended,
}
/// What hears each spoken line's sound, by its request.
pub type Hearing = Arc<dyn Fn(u64, Heard<'_>) + Send + Sync>;
/// Told each line the listener opened once it ends, by its request, and
/// when it was said: from its first sound read to its last, by the lamp's
/// monotonic clock ([`Engine::telling_lines_heard`]).
pub type LineHeard = Arc<dyn Fn(u64, (u64, u64)) + Send + Sync>;
/// Told each spoken line's speech by the coordinator's detector, by its
/// request, before its End ([`Engine::telling_lines_voiced`],
/// the same caller).
pub type LineVoiced = Arc<dyn Fn(u64, same_caller::Voiced) + Send + Sync>;
/// Told each spoken line's words as soon as its speech to text has written
/// them, by its request, with when it was said, before anything waits or
/// judges it ([`Engine::telling_words_back`]).
pub type WordsBack = Arc<dyn Fn(u64, (u64, u64), &str) + Send + Sync>;
/// Whether the lamp's own last line before `request` was a question, in a
/// conversation going on (`worker::lamp_just_asked`): then a checked sound
/// with a word in it is the person's answer, as on the Live route.
pub type Asked = Arc<dyn Fn(u64) -> bool + Send + Sync>;
/// The lamp's eye for a look: the newest picture, as a JPEG, or why there
/// is none (`worker::serve` reads the eyes' look file with the Live route's
/// bounds).
pub type Look = Arc<dyn Fn() -> Result<Vec<u8>, &'static str> + Send + Sync>;

/// The eye read with the window given: no picture written longer ago than
/// it ([`Engine::looking_again`]).
pub type LookWithin = Arc<dyn Fn(Duration) -> Result<Vec<u8>, &'static str> + Send + Sync>;
/// The engine's clock, for the announcement's spell.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;
/// The note a spoken request's words earn when they name one of the staff
/// (`worker::staff_noting`, `crate::staff_note`): `(request, heard)` to the
/// note, or nothing.
pub type StaffNote = Arc<dyn Fn(u64, &str) -> Option<String> + Send + Sync>;

/// What memory holds that may fit a spoken request's words ([`Engine::remembering`]),
/// asked with the request's lease when this route scopes context: its
/// admitted scope, narrowed or not, is the one searched.
pub type Remembered = Arc<
    dyn Fn(u64, &str, Option<&crate::memory_scope::ScopeLease>) -> Option<String> + Send + Sync,
>;
/// The note a spoken request earns when the lamp's name was heard as it
/// began (`worker::Heeding::telling_the_name`, `crate::called`): asked
/// after the request is judged, with its request.
pub type NameNote = Arc<dyn Fn(u64) -> Option<&'static str> + Send + Sync>;
/// An installed skill's own ask phrases, by its function's name
/// (`crate::tools::skill_asks`, #5749): what a called skill's recording
/// may play for besides a line that asks to play.
pub type SkillAsks = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;
/// The note a spoken request gets while a task this voice prepared waits
/// for the person's yes (`crate::agent_tasks::pending_note`): with its
/// request, to the note or nothing.
pub type TaskNote = Arc<dyn Fn(u64) -> Option<String> + Send + Sync>;
/// A heard line's plain no to a task this voice prepared and read back
/// (`crate::agent_tasks::declined`, #6582): with its request and words, the
/// task dropped and the note it gets, or nothing.
pub type TaskDeclined = Arc<dyn Fn(u64, &str) -> Option<String> + Send + Sync>;
/// A heard line's whole plain yes to a task this voice prepared and read
/// back (`crate::agent_tasks::yes_taken`, #7027): with its request, words
/// and the lamp's owner who said it (`services::owner_of`, for the task's
/// linked record), the task started in code and the note it gets, or
/// nothing. Blocking: it asks the tasks part.
pub type TaskYes = Arc<dyn Fn(u64, &str, Option<&str>) -> Option<String> + Send + Sync>;
/// The note for a turn while the work this voice handed over last is still
/// open (`crate::agent_tasks::open_work_note`, #7930), with its request.
/// Blocking: it asks the tasks part, asked only while work was handed over
/// (`crate::agent_tasks::work_handed`).
pub type OpenWorkNote = Arc<dyn Fn(u64) -> Option<String> + Send + Sync>;
/// [`TaskNote`] with the request's own words too: a new ask while a task
/// waits replaces it (#6547 B, `crate::agent_tasks::pending_note`).
pub type WaitingNote = Arc<dyn Fn(u64, &str) -> Option<String> + Send + Sync>;
/// The note a spoken line gets from its own words: at setup, a line that
/// spells the person's name is told the read-back to say, the name as a
/// word (`crate::onboarding::spelled_name_note_now`, #5580 row 2).
pub type WordsNote = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
/// The note's section for a dated follow-up withheld now, to be cut from
/// what a chat is told ([`Engine::asking_after_events`]).
pub type EventWithheld = Arc<dyn Fn() -> Option<String> + Send + Sync>;
/// Told, by request, that the request's answer began to be heard.
pub type AirHeard = Arc<dyn Fn(u64) + Send + Sync>;
/// What the lamp did, for the rule for whom it answers
/// (`worker::Heeding::lamp_did`), as the Live worker tells its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    /// A task, a timer or a reminder asked of its parts, at this time: a
    /// question about its work later is for it (`attention::worked`).
    Worked(u64),
    /// Its own turn (news, a reminder) began to be heard at this time: a
    /// reply to it is for it (`attention::news_told`).
    Spoke(u64),
    /// Its words sent so far will have been played by this time, as if the
    /// audio plays as it is sent, each packet after the one before: a
    /// conversation goes on from the end of what it said, not from when its
    /// answer began (#1712, the first builder at 19:21). The first field is
    /// the request its words answer. With
    /// the call rule a fixed line's words are told too (a stop's "Okay,
    /// I'll stop there.", `Shared::fixed_words_sent`): every time the lamp
    /// speaks, the window opens.
    Said(u64, u64),
    /// The model declined this request (`not_for_me`, called or written as
    /// words) and no tool ran for it: with `LAMP_DECLINE_SILENT`, it is no
    /// conversation with the lamp, and what its let-out began is undone
    /// (#3945).
    Declined(u64),
    /// A line began right after a stop (its Start's `after_stop`): what the
    /// lamp was saying was stopped. With
    /// the call rule a stop said aloud is told too, at the stop, before
    /// its own line (`Shared::stop_said`), and the window stays: the lamp's
    /// words end where the stop cut them, by the time it is told, and only
    /// the call's carry ends.
    Stopped,
    /// With the call rule, the lamp went quiet by this time, its words
    /// cut or over: the authority holds no owner ([`Engine::stop_through`]:
    /// a hand or head stop delivered, the mute, a gap, or its turn over).
    /// Its words end here at the latest, never at a later line's start
    /// (Reviewer-three's P2 on #8892); nothing else is told by it.
    WentQuiet(u64),
    /// With the call rule, this request's answer was cut before any of
    /// it was handed to the speaker (the cutting line's `heard_of_cut`, 0
    /// samples): the words it was told as `Said` were never heard, so they
    /// move the conversation's window nothing (#9697, 494 on gd, 12 Dec).
    Unheard(u64),
}
/// Where the engine says what the lamp did.
pub type LampDid = Arc<dyn Fn(Did) + Send + Sync>;
/// Whether lamp-name heard the name in a request's line, by its request
/// ([`Engine::knowing_the_name_fired`]).
pub type NameFired = Arc<dyn Fn(u64) -> bool + Send + Sync>;
/// The note a spoken request gets on whether it called the lamp by name
/// ([`Engine::noting_whether_called`]): with its request and words.
pub type CallNote = Arc<dyn Fn(u64, &str) -> Option<&'static str> + Send + Sync>;
/// Told a spoken request's words once they are heard and it is to be
/// answered, before its chat begins ([`Engine::hearing_words`]).
pub type WordsHeard = Arc<dyn Fn(u64, &str) + Send + Sync>;
/// Whether a call, by its request and name, is held as not said to the
/// lamp ([`Engine::holding_calls`]).
pub type CallHold = Arc<dyn Fn(u64, &str) -> bool + Send + Sync>;
/// Whether a call of a spoken request, by its request, name and arguments,
/// starts a made skill's said start on a line nothing shows was said to
/// the lamp ([`Engine::holding_said_starts`]).
pub type SaidHold = Arc<dyn Fn(u64, &str, &Value) -> bool + Send + Sync>;
/// Whether a call of this name goes to the skills, whose answer alone can
/// ask for a look ([`Engine::looking_for_skills`]).
pub type SkillCall = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// What the Policy makes of a call in a spoken turn
/// ([`Engine::holding_for_the_policy`], `crate::policy_holds`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policed {
    /// Run it, as without the switch.
    Run,
    /// Not run: the Policy judged the turn not for the lamp.
    Held,
}
/// The Policy's gate for a call, by its request and name: it waits for the
/// turn's decision, at most `crate::policy_holds::WAIT`.
pub type PolicyGate = Arc<dyn Fn(u64, String) -> BoxFuture<'static, Policed> + Send + Sync>;

/// Told as a spoken line begins, with the scope its turn is told in
/// ([`NoteAhead::begin`]).
pub type NoteBegin = Arc<dyn Fn(Option<&crate::memory_scope::ScopeLease>) + Send + Sync>;
/// Awaited just before a turn is told, with the scope it is told in
/// ([`NoteAhead::ready`]).
pub type NoteReady =
    Arc<dyn Fn(Option<crate::memory_scope::ScopeLease>) -> BoxFuture<'static, ()> + Send + Sync>;

/// The memory's note for a run of turns, asked as a spoken line begins and
/// read off the worker's loop ([`Engine::asking_the_note_ahead`]). Each is
/// given the scope the turn is told in ([`told`]): its lease when this route
/// scopes context, none otherwise.
#[derive(Clone)]
pub struct NoteAhead {
    /// Told as a spoken line begins: the note is asked then, on a thread of
    /// its own, if it is due. It never waits.
    pub begin: NoteBegin,
    /// Awaited just before a turn is told: done once the note asked for its
    /// scope is in, or once what is left of the note's 300 ms from that ask
    /// has passed. Building the turn then reads nothing.
    pub ready: NoteReady,
    /// Told when the camera or the microphone closes or opens: a note asked
    /// before is never told after.
    pub forget: Arc<dyn Fn() + Send + Sync>,
}

mod response_policy;
/// What every turn task shares.
mod turn_state;
struct Shared {
    estimates: crate::speaker_memory::Estimates,
    state_bus: Option<lamp_bus::Bus>,
    services: Arc<dyn Services>,
    tools: ToolRunner,
    scoped_tools: Option<ScopedToolRunner>,
    requested_audio: Option<(String, RequestedAudioRunner)>,
    system: System,
    after_forget_instruction: String,
    scoped_system: Option<ScopedSystem>,
    /// Without scoped context, the turn's `system` given its line's lease,
    /// read only for the typed name (#2602, [`Engine::reading_the_lease_for_the_name`]).
    lease_system: Option<ScopedSystem>,
    clock: Clock,
    /// When answer audio was last sent.
    answered_at: Mutex<Option<Instant>>,
    /// When the words sent so far will have been played ([`Did::Said`]).
    said_until_us: AtomicU64,
    /// The newest answer's pieces as sent, its request first: each one's
    /// words (none for a wait sound) and samples, so a cut answer is kept
    /// as what was heard of it (`LAMP_SAID_AS_HEARD`, [`Engine::said_as_heard`]).
    said: Mutex<(
        u64,
        Vec<crate::said_as_heard::Piece>,
        crate::not_speech::CallsLeftOut,
    )>,
    /// Audio packets sent by this process.
    sequence: AtomicU64,
    out: mpsc::Sender<ProviderOutput>,
    heed: Option<Heed>,
    /// [`Engine::opening`]: the rule told of a computer's turn.
    opened: Option<Opened>,
    /// Where each judged turn's verdict is said, when it is.
    verdicts: Option<Verdicts>,
    /// Where each answered turn's decision is said, with its tools.
    decisions: Option<Decisions>,
    /// Where each answered or failed turn's exchange is said (#9211).
    exchanges: Option<Exchanges>,
    /// The newest line that goes on from an earlier one, folded into it or
    /// chained after it, and that earlier request: `(request, host)`, for
    /// its decision's `host_request`.
    hosted: Mutex<Option<(u64, u64)>>,
    /// [`Engine::asking_again`]: told of cut-ins, and asked after a hold.
    ask_again: Option<(CutIn, AskAgain)>,
    /// When a cut-in was last held as misheard with the lamp's hum: the
    /// first request asked within `misheard_hum::NOTE_WITHIN_US` of it is
    /// told so ([`crate::misheard_hum::NOTE`]), once.
    misheard_at_us: Mutex<Option<u64>>,
    /// [`Engine::holding_answers`]: a spoken turn answered only with a
    /// holding phrase sends `HoldingAnswer`.
    /// [`Engine::saying_once`]: a round that said words before its calls
    /// tells the next one so ([`said_once_note`]).
    said_once: bool,
    /// [`Engine::declining_in_words`]: a reply to a line told
    /// `worker::CONVERSATION_ALONE` that opens with "not for me" is
    /// `not_for_me`.
    declines_in_words: bool,
    /// [`Engine::declining_silently`]: on a spoken line that may not be for
    /// the lamp, round 1's words wait for its end, and a decline says
    /// nothing (#3945).
    declines_silent: bool,
    /// [`Engine::holding_round_one_when`]: with `declines_silent`, whether a
    /// request's round 1 words wait; none, every such line's do.
    round_one_held: Option<Busy>,
    /// [`Engine::speaking_tags`]: each piece of a reply is cut into what
    /// the voice is given and the lamp's words; `Some(true)` when the voice
    /// reads tags.
    speech_tags: Option<bool>,
    /// [`Engine::saying_at_once`] (#2135).
    say_at_once: bool,
    /// [`Engine::rendering_make_opening`] (#7554).
    make_opening_ahead: bool,
    /// [`Engine::telling_desk_noticing`] (#7767): seen activity's file.
    desk_noticing: Option<std::path::PathBuf>,
    /// [`Engine::asking_again_for_no_words`] (#3704).
    no_words_again: bool,
    /// [`Engine::answering_cut_words_a_decline_leaves`] (#5961).
    cut_ask_answered: bool,
    /// The line let out whose cut words wait on its answer
    /// (`LAMP_CUT_ASK_ANSWERED`): still set when [`answer`] returns, its
    /// answer only declined, and they are answered in its place.
    declined_in_place: Mutex<Option<u64>>,
    /// The words cut short just before the last spoken line, none of their
    /// answer heard and not joined to it, the line begun within
    /// [`JOIN_WITHIN`] of their end (#7976, with `LAMP_MAKE_NO_ASKS`): told
    /// beside its words in its first chat round, and kept so a line that
    /// cuts it short in turn is told them too ([`keep_split_before`]).
    split_before: Mutex<Option<SplitBefore>>,
    /// The words cut short and the line that cut them, by request, when
    /// the join's verdict told the two apart: two faces seen speaking them,
    /// or two voices by their prints ([`Joined::told_apart`]). Such a line
    /// is never held as a split one (#7976).
    cut_told_apart: Mutex<Option<(u64, u64)>>,
    measure_stages: bool,
    hearing: Option<Hearing>,
    /// Told each line's span once it ends, words or none
    /// ([`Engine::telling_lines_heard`]).
    line_heard: Option<LineHeard>,
    /// Told each line's speech ([`Engine::telling_lines_voiced`]).
    line_voiced: Option<LineVoiced>,
    /// Told each line's words once written ([`Engine::telling_words_back`]).
    words_back: Option<WordsBack>,
    asked: Option<Asked>,
    /// `LAMP_SHORT_REPLIES_CARRY` (#8772): whether a conversation is going on
    /// for a checked sound ([`Engine::carrying_short_sounds_in_conversation`]).
    sound_carries: Option<Asked>,
    /// the call rule ([`Engine::taking_simple_calls`]).
    simple_call: bool,
    /// The sounds made while a first round is awaited, when switched on.
    cues: Option<Arc<Cues>>,
    /// [`DOWN_LINE`], when switched on.
    down: Option<Arc<DownLine>>,
    /// At the usage limit, a plain light or volume ask is done without the
    /// model (#7346, [`Engine::for_limit_language`]).
    limit_local: bool,
    /// The owner's language, read at start (`None`: English): every fixed
    /// line this route says itself is said in it ([`Shared::fixed`], #4473).
    language: Option<crate::language::Language>,
    /// The model is offered `stop_agent_task` (`LAMP_TASKS_STOP` or
    /// `LAMP_TASKS_NOW`, the tasks part's `place.stops()`,
    /// [`Engine::offering_task_stops`]): only then may
    /// a stop that names the agent's work skip the usual stop
    /// line, and only while work handed over may be going.
    task_stops: bool,
    /// Each chat request of a cut-in's turn writes its prompt's journal
    /// block ([`crate::cut_in_prompt_log`], `LAMP_CUT_IN_PROMPT_LOG`).
    prompt_log: bool,
    /// The newest requests begun over the lamp's audible answer, with
    /// [`Self::prompt_log`] only, at most [`BEGUN_OVER_KEPT`].
    begun_over: Mutex<std::collections::VecDeque<u64>>,
    /// The privacy switch closed or the microphone muted, as the worker's
    /// authority last said ([`Engine::privacy`]; so too before any): no
    /// prompt's words are journaled ([`Self::prompt_log`]).
    private_now: AtomicBool,
    setup_authority: Mutex<Option<(u64, u64)>>,
    /// The fixed answers' clips, rendered ahead ([`FixedClips`]).
    fixed_clips: Arc<FixedClips>,
    /// A turn after a quiet spell opens with [`ANNOUNCEMENT`]: not when
    /// this route is the lamp's only voice (`LAMP_VOICE_ROUTE=second`).
    announce: bool,
    /// The words last heard, with their request: a request that goes on
    /// from one given up after an early end begins with them.
    heard_last: Mutex<Option<(u64, String)>>,
    /// The words of the latest answer sent to the voice so far, and its
    /// request: for the journal's count of a line's words that were the
    /// lamp's own ([`shared_words`]), never its words.
    lamp_said: Mutex<(u64, String)>,
    /// The stop to be told (`after_stop`), with the request it is for.
    stop_untold: Mutex<Option<StopToTell>>,
    /// Words cut short are not answered in a held line's place when either
    /// opens with a word said to a person ([`Engine::letting_go_cut_words_said_to_a_person`]).
    cut_to_a_person: bool,
    /// With `LAMP_STAFF_NOTE=on`: the note for words that name the staff.
    staff: Option<StaffNote>,
    /// With `LAMP_OWNER_PLACE=on`: the note for words that need a place
    /// ([`Engine::noting_the_place`]).
    place: Option<StaffNote>,
    /// With `LAMP_SERVICES_TOLD=on`: the note for the owner's line naming
    /// what is linked in the app's Connectors ([`Engine::telling_what_is_linked`]).
    linked: Option<Remembered>,
    /// With `LAMP_SERVICE_RECORDS_TOLD=on`: the note for the owner's line
    /// with their recent service records ([`Engine::telling_service_records`]).
    records: Option<Remembered>,
    /// What memory holds that may fit a spoken request's words
    /// ([`Engine::remembering`]).
    remembered: Option<Remembered>,
    /// With `LAMP_MEMORY_EVENTS`: the line a session's first turn, a
    /// greeting alone, is given for a dated follow-up
    /// ([`Engine::asking_after_events`], #2805, #2602 22 Oct 22:17).
    event_turn: Option<Remembered>,
    /// The note's section to cut for a withheld dated follow-up
    /// ([`Engine::asking_after_events`]).
    event_withheld: Option<EventWithheld>,
    /// The memory's note asked as a spoken line begins
    /// ([`Engine::asking_the_note_ahead`]).
    note_ahead: Option<NoteAhead>,
    /// With `LAMP_NAME_NOTE=on`: the note for a line the lamp's name began.
    name_note: Option<NameNote>,
    /// The note for a line let out only as the conversation going on.
    conversation_alone: Option<NameNote>,
    /// The note for the first line said after the lamp's own news
    /// ([`Engine::noting_after_news`], #8701).
    after_news: Option<NameNote>,
    /// Whether a line let out only as the conversation going on is surely
    /// someone else's ([`Engine::telling_someone_elses`], #7664).
    someone_elses: Option<Busy>,
    /// A called skill's own ask phrases: a line that holds one that asks to
    /// play is an ask for its recording ([`Engine::playing_for_skill_asks`]).
    skill_asks: Option<SkillAsks>,
    /// A test's copy of each end-of-request line for a make refused for
    /// the person's own words ([`Shared::their_ask_after_said`], #8451).
    #[cfg(test)]
    their_ask_journal: Option<Arc<Mutex<Vec<String>>>>,
    /// Whether a request was judged in a busy room ([`Engine::judging_busy`]):
    /// a line that may follow on from the lamp is not told so there.
    busy: Option<Busy>,
    /// Whether a request began with the lamp's name said to a face turned
    /// to the lamp ([`Engine::answering_named_to_a_face`]).
    named_to_a_face: Option<Busy>,
    /// The note on whether a line called the lamp by name.
    call_note: Option<CallNote>,
    /// Whether lamp-name heard the name in a request's line (#3504 N4).
    name_fired: Option<NameFired>,
    /// Whether lamp-name heard the name as a request's line began
    /// ([`Engine::knowing_the_name_led`]).
    /// With the tasks part: the note that a prepared task waits for a yes.
    task_waiting: Option<WaitingNote>,
    /// With the tasks part: a heard plain no drops the task waiting (#6582).
    task_declined: Option<TaskDeclined>,
    /// With the tasks part: a heard whole plain yes starts the task waiting
    /// in code, before the chat round (#7027).
    task_yes: Option<TaskYes>,
    /// With the tasks part: the note that work handed over is still open
    /// (#7930).
    open_work: Option<OpenWorkNote>,
    /// With the setup walk: a line that spells the person's name, told how
    /// to say it back ([`Engine::noting_a_spelled_name`]).
    spelled_name: Option<WordsNote>,
    /// With `LAMP_AIR_FACTS=on`: the air's note, when it is due, and what
    /// is told once that request's answer begins to be heard.
    air: Option<(TaskNote, AirHeard)>,
    /// With `LAMP_AIR_FACTS=on`: what marks the air's note told when the
    /// Stuffy air skill's own line was said whole (#8773), with when.
    air_said: Option<Arc<dyn Fn(u64) + Send + Sync>>,
    /// What the lamp did, told to the rule ([`Engine::telling_what_it_did`]).
    did: Option<LampDid>,
    /// Calls held as not said to the lamp ([`Engine::holding_calls`]).
    hold: Option<CallHold>,
    /// Said starts held as not said to the lamp
    /// ([`Engine::holding_said_starts`]).
    said_hold: Option<SaidHold>,
    /// Calls that wait for the Policy's decision ([`Engine::holding_for_the_policy`]).
    policy: Option<PolicyGate>,
    /// Told a spoken request's words before its chat ([`Engine::hearing_words`]).
    words_heard: Option<WordsHeard>,
    /// The model looks by calling [`LOOK_CALL`] ([`Engine::looking_by_call`]).
    look_by_call: bool,
    /// [`Engine::looking_before_words`] (`LAMP_LOOK_BEFORE_WORDS`).
    look_before_words: bool,
    /// [`Engine::saying_looks_at_once`] (`LAMP_LOOK_SAYS_AT_ONCE`).
    look_says_at_once: bool,
    /// The spoken line that said the look's phrase as its round was asked
    /// last (`LAMP_LOOK_SAYS_AT_ONCE`), with its session: only that line's
    /// look turns read it ([`Engine::look_turn_at_once`]), and it is let go
    /// once another look is asked or a later spoken line begins with that
    /// look no longer to come ([`let_go_said_at_once`]).
    look_said_at_once: Mutex<Option<(u64, u64)>>,
    /// The look turn begun last that goes on from such a line's look, read
    /// by its answer ([`said_at_once_for`]): set as it is begun, before its
    /// task, so the answer never races the mark.
    look_turn_at_once: Mutex<Option<u64>>,
    /// A skill's answer with `"look": true` asks for the turn's look
    /// ([`Engine::looking_for_skills`]): which calls go to the skills.
    skill_look: Option<SkillCall>,
    /// A push on the body during a skill's search ends it for this route
    /// too ([`Engine::stopping_searches_by_hand`], #2904).
    search_pushed: Option<Arc<Mutex<crate::search_pushed::SearchPushed>>>,
    /// A spoken turn's chat begins on the line's early words
    /// ([`Engine::preparing`]).
    prepare: bool,
    /// Each turn's journal line on its tools ([`Engine::noting_turn_tools`],
    /// `LAMP_MEMORY_REPLACES`, #2510).
    note_tools: bool,
    /// A test's copy of each such line ([`Shared::turn_tools_said`]).
    #[cfg(test)]
    tools_journal: Option<Arc<Mutex<Vec<String>>>>,
    /// A listener is kept connected for the next line
    /// ([`Engine::keeping_a_listener_ready`]): the one kept, and how many
    /// have been opened, so an expiry takes only its own.
    keep_listener: bool,
    /// A line ended by a confident verdict keeps its answer back for the
    /// grace, and a line begun with the lamp's name is never held as a short
    /// sound ([`Engine::joining_pauses`], `LAMP_ENDPOINT_PAUSE_JOIN`).
    pause_join: bool,
    /// The request whose answer's first sound is kept back, until when, and
    /// once the grace is over whether it may go on (no newer line began in
    /// it) ([`ProviderInput::PauseJoin`], [`Shared::kept_for_the_pause`]).
    /// One slot is enough: only the turn in hand is ever kept, and a newer
    /// `PauseJoin` comes only for a newer turn, whose `begin` already
    /// dropped the older one's task (its `Turn`), so nothing still waits on
    /// the slot it overwrites (Sixth's P3 on #4916).
    pause_kept: Mutex<Option<(u64, tokio::time::Instant, Option<bool>)>>,
    /// The request whose words a newer line cut short in its pause's grace
    /// ([`Engine::cut_short`]): if that line is answered but not joined to
    /// them (another person's), they are still answered, first, in its
    /// answer ([`pause_join::EARLIER_LINE`], Sixth's P2 on #4916).
    pause_cut: Mutex<Option<u64>>,
    /// Whether the lamp is asleep for the night and resting through sounds
    /// (`LAMP_REST_THROUGH_SOUNDS=on`, [`Engine::resting_through_sounds`]):
    /// its answer to its name alone is then held back.
    night_rest: Option<NightRest>,
    /// The name after any greeting is the name alone, as a call
    /// ([`Engine::greeting_its_name`]).
    name_alone_greeted: bool,
    /// A short line's heard words are journaled ([`Engine::journaling_short_lines`]).
    short_line_text: bool,
    /// The words rule's running parts ([`Engine::ruling_by_name_words`],
    /// `LAMP_NAME_WORDS`, #9697).
    name_rule: Option<Arc<name_ruler::Ruler>>,
    /// A line marked as only the name whose words came back empty is judged
    /// by its own (empty) words, not by the call word put in for it
    /// ([`Engine::judging_a_wordless_call_by_its_words`], #8114; always on in
    /// the worker).
    wordless_by_own_words: bool,
    /// lamp-name's best hearing in a line, for a short sound heard in it
    /// at its bar ([`Engine::knowing_the_name_in_a_line`], #7891).
    name_in_line: Option<wordless_call::BestHeard>,
    /// `LAMP_CARE_LINE` (#7689): words of self-harm caught on a line, and
    /// the fixed care line said after its answer ([`Engine::caring`]).
    care: Option<Arc<crate::care_line::Care>>,
    spare: Mutex<Option<Kept>>,
    spares: AtomicU64,
    /// The last send try's attempt id ([`send_attempt_in_context`], #5853).
    send_attempts: AtomicU64,
    /// The send tries [`sent_with_words`] put in carried rounds, by attempt
    /// id, the newest [`crate::services::RECEIPTS_KEPT`]: a call id alone
    /// may be a finished round's other call's (the P3 on #5863).
    carried_attempts: Mutex<std::collections::VecDeque<u64>>,
    /// The write's send under way, or answered, for a turn a newer line may
    /// cut before its round is carried ([`SentWrite`], #5853).
    sent_write: Mutex<Vec<SentWrite>>,
    /// The request answering words whose own write was sent
    /// ([`sent_with_words`]), with the send's own request and what a
    /// `service_write` in its turn is told instead of running, if anything
    /// (#5853). Cleared as that turn ends.
    write_sent_in: Mutex<Option<(u64, u64, Option<&'static str>)>>,
    /// The privacy generation one was opened under before any line
    /// ([`Engine::listening`]); `None` again when listening stops.
    warmed: Mutex<Option<u64>>,
    /// The request begun last, with its session, for a look asked by a call.
    begun: Mutex<Option<(u64, u64)>>,
    /// The request whose only sound so far is its wait sound
    /// ([`CUE_AFTER`]): a line begun over it is begun in the clear
    /// ([`Shared::only_its_wait_sound`]).
    wait_sound_only: Mutex<Option<u64>>,
    /// What goes after the look turn's question, with the session the look
    /// was asked for: a skill's note for its picture ([`picture_note`]), or
    /// [`HEAD_STILL_NOTE`] for the route's own look call. It is
    /// given once to that session's next look turn, after its question, and
    /// let go as any other turn begins.
    look_note: Mutex<Option<(u64, String)>>,
    /// The route's own look asked in a spoken turn, with the model's
    /// arguments and the line's words (`LAMP_LOOK_TOLD`,
    /// `LAMP_LOOK_KEPT_WITH_ASK`, [`crate::look_told`]): taken by that
    /// session's next look turn, let go as any other turn begins.
    look_asked: Mutex<Option<crate::look_told::LookAsk>>,
    /// `LAMP_LOOK_OUTLASTS_WORDLESS=on` ([`Engine::parking_looks_for_wordless_lines`]):
    /// a look asked and not begun when another turn begins is parked here,
    /// with when, instead of let go; the look turn takes it as it takes
    /// [`Shared::look_asked`], and it is let go once older than
    /// [`PARKED_ASK_KEPT`].
    look_parked: Mutex<Option<(crate::look_told::LookAsk, Instant)>>,
    look_outlasts: bool,
    /// `LAMP_LOOK_CARRIES_STILL=on` ([`Engine::carrying_parked_looks`]): the
    /// eyes' still, for a spoken line that takes the turn while a look is
    /// parked ([`carry_parked_look`]). `None`: off.
    carry_still: Option<Look>,
    /// The look the coordinator still holds as a line begins
    /// (`ProviderInput::LookHeld`): that line's request, the look's asking
    /// turn and its still's ask id. Only that look, with that still, may go
    /// with that line ([`carry_parked_look`]).
    look_held: Mutex<Option<(u64, u64, u64)>>,
    /// The parked look a spoken line carries now ([`Carrying`]): out of
    /// [`Shared::look_parked`] until the line answers it, put back or let
    /// go. Here, not in the line's task, so a mute or privacy close, a stop,
    /// the coordinator letting it go (each lets it go) and a newer line
    /// cutting its line (which puts it back, [`Shared::put_back_carried`])
    /// reach it too (the reviews' P2s on #9756).
    look_carrying: Mutex<Option<CarriedLook>>,
    /// A look a line put back while it may still answer (a refused still,
    /// its words answered in its place): its put-back (`LookPutBack`) is owed
    /// the coordinator, told at that line's end only if nothing was answered
    /// (the review's P2 on #9756: told at once, an answer after it no longer
    /// dropped the look, and an empty look turn followed).
    look_put_back_owed: Mutex<Option<ProviderOutput>>,
    /// Every carried look's outcome for the coordinator (`LookCarried`,
    /// `LookPutBack`), one per line: pushed at once where it is decided, with
    /// no wait between taking the carry and telling it, and read before any
    /// other output, a newer line's `Started` among them, and never filtered
    /// by a retire (the reviews on #9756: three rounds found a tell lost in a
    /// wait for room, or overtaken by a newer line's start).
    look_outcomes: Mutex<VecDeque<ProviderOutput>>,
    /// How many times [`Shared::look_note`] has been set: a note's mark.
    look_note_set: AtomicU64,
    /// The mark of the note kept with the parked look, 0 for none: letting
    /// the parked look go lets go that note only, never a newer one set
    /// since (the Reviewer-lead's P3 on #9684).
    look_parked_note: AtomicU64,
    /// The look turn begun last, with the route's own ask it took and its
    /// picture's note ([`LookAnswering`]): a newer line that cuts it while
    /// it is answered is said in the journal, and with
    /// `LAMP_LOOK_ANSWER_OUTLASTS` parks them ([`Engine::look_answer_cut`]).
    look_answering: Mutex<Option<LookAnswering>>,
    /// `LAMP_LOOK_ANSWER_OUTLASTS`: what a cut look turn parked
    /// ([`AnswerParked`]): its ask, if any, is [`Shared::look_parked`], its
    /// note, if any, is back in [`Shared::look_note`] marked
    /// [`Shared::look_parked_note`]. While it is here a turn begun keeps that
    /// note, as one with a parked ask does; the next look turn takes both,
    /// and when its answer was first cut.
    look_answer_parked: Mutex<Option<AnswerParked>>,
    /// `LAMP_LOOK_ANSWER_OUTLASTS=on` ([`Engine::parking_cut_look_answers`]).
    look_answer_outlasts: bool,
    /// `LAMP_LOOK_TOLD=on`: the look's arguments and memory's hits for its
    /// question go beside the picture ([`Engine::telling_looks_what_was_said`]).
    look_told: bool,
    /// `LAMP_LOOK_KEPT_WITH_ASK=on`: the look's turn is the asker's, and is
    /// kept with the question ([`Engine::keeping_looks_with_their_ask`]).
    look_kept: bool,
    /// The spoken request being answered and its words, until any of its
    /// answer is heard or its turn ends.
    in_flight: Mutex<Option<Carried>>,
    /// Changed under in_flight at admitted forget; receipt handles keep their birth epoch.
    send_content_epoch: Arc<AtomicU64>,
    /// The last request whose answer was heard.
    answered_request: Mutex<Option<u64>>,
    /// A spoken request's words whose turn ended before any of its answer
    /// was heard (a newer line began): answered in the next line's place
    /// if that line is held ([`CARRY_WITHIN`], #1712).
    cut: Mutex<Option<Carried>>,
    /// With the call rule, the newest lines the one rule let out, by
    /// request ([`Shared::let_out_by_the_rule`]): only their words are
    /// answered in a held line's place ([`Shared::words_let_out`]).
    ///
    /// Kept by request number alone, since within one worker the numbers
    /// never start again (the Reviewer-lead's P3 on #8892): one provider
    /// worker runs per service cycle (`coordinator::spawn_rig`, called by
    /// `run_cycle`), and that cycle's turn owner numbers every turn, spoken,
    /// written, a reminder or a computer's, by its own counter, never reset
    /// (`turn_owner::Controller::admit`). A cycle numbering from 1 again (a
    /// mute, a head sleep, a privacy switch: `coordinator::cycle_controller`)
    /// spawns a new worker, with a `Shared` of its own.
    let_out: Mutex<VecDeque<u64>>,
    /// The request last held, its words not answered: never chained into a
    /// later line's ([`Engine::chain_heard`]).
    held_last: Mutex<Option<u64>>,
    /// The newest request whose words were put in flight: asked once, so
    /// never chained again from what was heard ([`Engine::chain_heard`]).
    asked_last: Mutex<Option<u64>>,
    /// Whether one person said a line cut short and the line that cut it
    /// ([`Engine::joining_cut_words`]).
    same_speaker: Option<SameSpeaker>,
    /// Takes a request whose answer was never played out of the thread, when
    /// its words are joined into a later line or answered in a held line's
    /// place ([`Engine::unsaying_joined`]).
    unsay_joined: Option<Arc<dyn Fn(u64) + Send + Sync>>,
    /// The answer's first piece goes once this many words have come
    /// ([`Engine::cutting_first_words`]).
    first_words: Option<usize>,
    /// The answer's first piece goes at its `!` or `?` without waiting for
    /// the next piece (#9658, [`net::Sentences::at_mark`]); off only in tests
    /// ([`Engine::cutting_first_at_mark`]).
    first_at_mark: bool,
    /// Seeing someone speak (`LAMP_SECOND_SPEAKING_FACE=on`,
    /// [`crate::speaking_faces`]): the eyes' looks and their known file.
    speaking: Option<(
        Arc<crate::speaking_faces::SpeakingFaces>,
        std::path::PathBuf,
    )>,
    /// A forget the model called unasked, held for that person's yes
    /// ([`HeldForget`]).
    held_forget: Mutex<HeldForgets>,
    /// The first setup save refused only for the read-back's yes, held for
    /// the person's next turn ([`HeldSave`]).
    held_save: Mutex<Option<HeldSave>>,
    /// When the lamp last asked about a face added from a photo
    /// ([`crate::photo_faces::is_ask`]), until its answer is called
    /// (`photo_face_yes`, `photo_face_no`): a yes is held for it
    /// ([`a_yes_held`]) within [`crate::photo_faces::ANSWER_WITHIN`].
    photo_asked_at: Mutex<Option<Instant>>,
    /// The save a held one ran: its request, name and answer, so a model
    /// call after the yes never saves twice.
    saved_by_hold: Mutex<Option<(u64, String, Value, Instant)>>,
    /// When a face save last kept a face, the model's or a held one's, so
    /// a yes to the read-back with no save called never saves twice
    /// ([`yes_save`]).
    face_kept_at: Mutex<Option<Instant>>,
    /// A face rename's yes judged by its guards and a rename held for it
    /// (`LAMP_NAMES_RENAME_YES`, #5485, [`Engine::holding_renames_for_yes`]).
    rename_yes: bool,
    /// The face rename the lamp asked about, held for the person's yes
    /// ([`held_rename::HeldRename`]).
    held_rename: Mutex<held_rename::HeldRenames>,
    /// A held rename whose question was cut before its name was heard is
    /// asked again once, not dropped (`LAMP_NAME_LEARN_FIX`, #7331,
    /// [`Engine::learning_names`]).
    name_learn_fix: bool,
    /// Where a held rename reads what was played of a cut answer; the
    /// thread's when unset ([`held_rename::take`]).
    cut_window: Option<CutWindow>,
    /// Where a held save reads what was said; the thread's window when
    /// unset ([`said_window`]).
    said_window: Option<SaidWindow>,
    /// Whether onboarding's "who you are" is open, for a yes to the
    /// read-back with no save called ([`yes_save`]); the walk's file when
    /// unset.
    setup_open: Option<SetupOpen>,
    /// A face kept with nothing asked (`LAMP_FACE_NO_ASK`, names checked,
    /// [`Engine::keeping_faces_unasked`]): a yes at setup runs no save and
    /// asks no face question ([`yes_save`]).
    face_no_ask: bool,
    /// Where the eyes read speaking (`LAMP_EYES_SPEAKING=on`): the eyes'
    /// looks and their known file, and a held forget's yes counts only
    /// from the held person's face seen saying it (#2377).
    forget_sight: Option<(
        Arc<crate::speaking_faces::SpeakingFaces>,
        std::path::PathBuf,
    )>,
    /// The one kept thing a named forget on a one-face line asks to remove
    /// ([`ask_once_forget`]); `None`, the memory's own
    /// (`remember::one_face_forget_target`). A test's in its place.
    forget_target: Option<ForgetTarget>,

    remember_speaker: bool,
    enrollment_sight: Option<Arc<crate::speaking_faces::SpeakingFaces>>,
    /// A line is a known person's only when their own face was seen
    /// speaking it (`LAMP_PERSON_SCOPE_SEEN`, [`Engine::scoping_by_sight`]).
    scope_seen: bool,
    /// With [`Self::scope_seen`], a known person's line no face was seen
    /// speaking, in their conversation going on, is carried as it, not the
    /// room's (`LAMP_CONVERSATION_CARRIES`, [`Engine::carrying_conversations`]):
    /// the known person (a memory id) whose conversation is going on as
    /// request `request` is heard; none, off.
    carries: Option<GoingOnWith>,
    /// With [`Self::carries`], a skill's awaited yes is carried from the
    /// end of its say-back as played and read by the short-line rule
    /// (`LAMP_SKILL_YES_CARRY`, [`Engine::carrying_skill_yes_from_question`]).
    skill_yes_carry: bool,
    /// The session person (`LAMP_SESSION_PERSON`, [`Engine::keeping_session_person`]):
    /// while their face is in view, another face in view does not narrow
    /// their line to the room. None, off.
    session_person: Option<Arc<crate::session_person::SessionPerson>>,
    /// A carried line may save into the conversation's scope
    /// (`LAMP_CONVERSATION_CARRIED_SAVES`, [`Engine::saving_carried`]).
    carried_saves: bool,
    /// A carried line is read and kept as its person's, forgets refused
    /// (`LAMP_CONVERSATION_CARRIED_MEMORY`, [`Engine::reading_carried`]).
    carried_memory: bool,
    /// Who was seen saying a known person's line is kept for its services
    /// write (`LAMP_SERVICES`, [`Engine::keeping_sight_for_services`]).
    services_sight: bool,
    /// With [`Self::carries`], a silent face doesn't count
    /// (`LAMP_CONVERSATION_CARRIES_PAST_SILENT`,
    /// [`Engine::carrying_past_silent`]): whether the conversation has
    /// shown another voice; none, any other face in view keeps a line the
    /// room's.
    past_silent: Option<AnotherVoice>,

    /// With [`Self::scope_seen`], whether the conversation has shown another
    /// voice (`LAMP_PERSON_SCOPE_ONE_FACE`, [`Engine::scoping_by_one_face`]):
    /// a known person's line their known face alone was in view through, no
    /// face seen speaking it, keeps for them while this reads `false`, its
    /// reads the room's. None, off.
    one_face: Option<Arc<AtomicBool>>,
    /// With [`Self::one_face`], a line the one-face rule takes is read as
    /// its person's, forgets refused (`LAMP_PERSON_SCOPE_ONE_FACE_READS`,
    /// [`Engine::reading_by_one_face`]).
    one_face_reads: bool,
    /// With [`Self::scope_seen`], a line narrowed to the room whose known
    /// person's own face was the one face in view through it, none seen
    /// speaking it, is told their name for its reply
    /// (`LAMP_SECOND_NAME_ONE_FACE`, [`Engine::naming_by_one_face`]).
    name_one_face: bool,
    /// Each function a turn ran and nothing refused, handed on by request
    /// ([`Engine::keeping_calls`]); none, nothing kept (a test's engine).
    keeps_calls: Option<CallsKept>,
}

/// [`Shared::past_silent`]: whether the conversation going on has shown
/// another person by voice (the rule's `Heeding::another_person`: another
/// voice than the conversation's, a print under
/// [`crate::same_voice::DIFFERENT_BELOW`] against it, or two faces seen
/// speaking a line), read without waiting.
pub(crate) type AnotherVoice = Arc<dyn Fn() -> bool + Send + Sync>;

/// [`Shared::carries`]: the known person whose conversation is going on as a
/// request is heard, and whether it was only opened by a room's line named
/// for them, which carries a keep only ([`crate::thread::Thread::going_on_how`]).
/// With the lamp's question it answers (its request, and when that answer
/// ended as played: [`asked_for_carry`]), the 45 s count from there
/// ([`crate::thread::Thread::going_on_asked`], #7148).
pub(crate) type GoingOnWith =
    Arc<dyn Fn(u64, Option<(u64, Instant)>) -> Option<(String, bool)> + Send + Sync>;

/// The lamp's question a line in `request` answers, for the carry
/// (`LAMP_SKILL_YES_CARRY`, #7148): with `on`, while a skill's yes is
/// awaited after its say-back (#6749 C), that answer's request and when it
/// ended as played, `played_us` read at `now_us` and `now`; a say-back
/// still playing ends no sooner than `now`. None off, or with no yes
/// awaited: the carry counts from the exchange, as before.
fn asked_for_carry(
    on: bool,
    asked: impl FnOnce() -> Option<(u64, u64)>,
    now_us: u64,
    now: Instant,
) -> Option<(u64, Instant)> {
    let (request, played_us) = on.then(asked).flatten()?;
    let ago = Duration::from_micros(now_us.saturating_sub(played_us));
    Some((request, now.checked_sub(ago).unwrap_or(now)))
}

/// [`Shared::keeps_calls`]: request `request`'s turn ran function `name`
/// with the arguments it is told with ([`kept_args`]), its result told as
/// [`kept_result`] gives it ([`crate::thread::Thread::called_told`]).
pub(crate) type CallsKept =
    Arc<dyn Fn(u64, &str, &serde_json::Value, Option<&'static str>) + Send + Sync>;

/// A carry's sign that nobody else is in the talk, beside no face seen
/// speaking the line (#4339): with [`Shared::past_silent`]
/// (`LAMP_CONVERSATION_CARRIES_PAST_SILENT`), the eyes looked through it and
/// the conversation has shown no other voice, whatever silent faces were in
/// view; without it, no face but `face` in any look through it
/// ([`crate::speaking_faces::SpeakingFaces::no_other_face_in_view`]).
fn no_other_shown(
    shared: &Shared,
    eyes: &crate::speaking_faces::SpeakingFaces,
    face: Option<&str>,
    begun: Instant,
    finishing: Instant,
) -> bool {
    match &shared.past_silent {
        Some(another) => eyes.looked_between(begun, finishing) && !another(),
        None => eyes.no_other_face_in_view(face, begun, finishing),
    }
}

/// A known person's line read for the carry (#4339): no face found saying
/// it, nobody else shown ([`no_other_shown`]), their own face in view
/// through it or within [`CARRY_UNSEEN_WITHIN`] before it, and `going_on`
/// (whose conversation the thread says is going on, asked only then) theirs.
/// Whether that conversation carries a keep only; none, not carried.
fn unseen_carry(
    shared: &Shared,
    eyes: &crate::speaking_faces::SpeakingFaces,
    speakers: &crate::speaking_faces::Speakers,
    own_face: Option<&str>,
    (begun, finishing): (Instant, Instant),
    person: &str,
    going_on: impl FnOnce() -> Option<(String, bool)>,
) -> Option<bool> {
    let sighted = speakers.is_empty()
        && no_other_shown(shared, eyes, own_face, begun, finishing)
        && eyes.face_seen_between(
            own_face,
            begun.checked_sub(CARRY_UNSEEN_WITHIN).unwrap_or(begun),
            finishing,
        );
    if !sighted {
        return None;
    }
    going_on()
        .filter(|(going_on, _)| going_on == person)
        .map(|(_, keep_only)| keep_only)
}

/// Who was seen saying a line answering a skill's say-back
/// (`LAMP_SKILL_YES_CARRY`, #7148): `speakers` as read; with `yes_awaited`
/// and nobody found, the line read again by the short-line rule
/// ([`crate::speaking_faces::SpeakingFaces::short_line_speakers_with_boot`],
/// as #7422 reads a held rename's yes), so a one-word yes their face was
/// read saying in under three looks is theirs, and another face's is that
/// face's.
fn skill_yes_speakers(
    eyes: &crate::speaking_faces::SpeakingFaces,
    speakers: crate::speaking_faces::Speakers,
    yes_awaited: bool,
    begun: Instant,
    finishing: Instant,
) -> crate::speaking_faces::Speakers {
    if yes_awaited && speakers.is_empty() {
        return eyes.short_line_speakers_with_boot(begun, finishing);
    }
    speakers
}

/// Why [`Engine::carrying_past_silent_where_heard`] leaves the switch
/// inactive; none, it acts.
fn past_silent_inactive(keeps: bool, hears: bool) -> Option<&'static str> {
    match (keeps, hears) {
        (true, true) => None,
        (false, _) => Some(
            "the rule keeps no sign of another voice here (LAMP_JOIN_CUT_WORDS or the former name wait keep it)",
        ),
        (true, false) => Some(
            "no voice can show another person here (no printer started, a standby beside Live, the prints for the linked services only, or neither LAMP_SPOKEN_TO nor LAMP_MEMORY_FOLLOWS_FACE on)",
        ),
    }
}

/// [`spoken`]'s second look at a line carried past a silent face, once the
/// rule has had it: why it is the room's after all; none, still carried.
/// `heed_set`, the route has a rule; `heed_ran`, the rule judged this very
/// line. A rule that skipped it (held or empty) left the
/// sign of another voice as the line before set it, so this line's voice is
/// unknown and it is not carried (the Reviewer-lead's P3 on #4610); with no
/// rule at all, `another` alone answers.
fn carried_past_silent_undone(
    heed_set: bool,
    heed_ran: bool,
    another: &AnotherVoice,
) -> Option<&'static str> {
    if heed_set && !heed_ran {
        Some("the rule never heard its voice, so whether another voice spoke is unknown")
    } else if another() {
        Some("another voice shown in the conversation")
    } else {
        None
    }
}

/// Carries a line into `person`'s conversation going on: in full
/// ([`ScopeLease::carry_conversation`], #4339), or, for a conversation only
/// opened by a room's line named for them, its keep alone, held for their
/// seen yes, with every read the room's (`ScopeLease::carry_keep_only`,
/// Heron's P2 on #5448); that only with `LAMP_CONVERSATION_CARRIED_SAVES`,
/// since it carries nothing else.
///
/// [`ScopeLease::carry_conversation`]: crate::memory_scope::ScopeLease::carry_conversation
fn carry_into(
    shared: &Shared,
    lease: &crate::memory_scope::ScopeLease,
    person: &str,
    keep_only: bool,
) -> bool {
    if keep_only {
        shared.carried_saves && lease.carry_keep_only(person)
    } else {
        lease.carry_conversation(person)
    }
}

/// The journal's words for what a carried line is told ([`carry_into`]).
fn carried_told(lease: &crate::memory_scope::ScopeLease) -> &'static str {
    if lease.carried_for().is_some() {
        "told from that conversation, never memory's"
    } else {
        "opened only by a line named for them: its keep alone carried, held for their yes, told as the room's"
    }
}

/// The journal's words for the carry's sign ([`no_other_shown`]).
fn carried_as(shared: &Shared) -> &'static str {
    if shared.past_silent.is_some() {
        "no other face seen speaking it and no other voice in the conversation (LAMP_CONVERSATION_CARRIES_PAST_SILENT)"
    } else {
        "no other face in view"
    }
}

/// Who the eyes saw speaking a line from `begun` to `finishing`, and the
/// known person with their face, as `speaking_faces::not_theirs` reads
/// them. With `seen_only` (`LAMP_PERSON_SCOPE_SEEN`) each id is kept with
/// the eyes' boot, the known face's too ([`SpeakingFaces::known_with_boot`]),
/// as the held forget's sight is (#3037): after the eyes start again a
/// reused id is someone else, and a known face with no boot is nobody's.
/// Without it, the bare ids, as before. A follow of the known face the
/// eyes' last look still says at the line's end waits for their print to
/// decide (`speaking_faces::known_once_decided`, #4966), and an unsure hold
/// for a print (`speaking_faces::known_once_printed`, #5738).
///
/// [`SpeakingFaces::known_with_boot`]: crate::speaking_faces::SpeakingFaces::known_with_boot
async fn line_sight(
    eyes: &Arc<crate::speaking_faces::SpeakingFaces>,
    known: &std::path::Path,
    begun: Instant,
    finishing: Instant,
    seen_only: bool,
) -> (
    crate::speaking_faces::Speakers,
    Option<(String, String)>,
    bool,
) {
    let known_file = known.to_owned();
    let known = known.to_owned();
    if seen_only {
        let speakers = eyes.speakers_with_boot(begun, finishing);
        let eyes_now = eyes.clone();
        // The known face as last named, if it left view within
        // `CARRY_UNSEEN_WITHIN` before the line or during it: the eyes'
        // file is stale by the line's end (lamp-06c1, 5 Nov, S4).
        let since = begun.checked_sub(CARRY_UNSEEN_WITHIN).unwrap_or(begun);
        let pair =
            tokio::task::spawn_blocking(move || eyes_now.known_lately(&known, since, finishing))
                .await
                .ok()
                .flatten();
        // A follow of the known face still pending at the line's end: the
        // eyes' print decides, never the link (#4966).
        let pair = crate::speaking_faces::known_once_decided(
            eyes,
            &known_file,
            pair,
            finishing,
            crate::speaking_faces::FOLLOW_DECIDED_WITHIN,
        )
        .await;
        // An unsure hold (nobody near, or their face not printed since a
        // gap) ties the line to no one until a print decides (#5738).
        let read = {
            let (eyes, file) = (eyes.clone(), known_file.clone());
            move || eyes.known_with_boot(&file)
        };
        let pair = crate::speaking_faces::known_once_printed(
            &known_file,
            pair,
            finishing,
            crate::speaking_faces::FOLLOW_DECIDED_WITHIN,
            read,
        )
        .await;
        // The known face the only one in view through the line (lamp-3e83).
        let alone = pair
            .as_ref()
            .is_some_and(|(_, face)| eyes.alone_in_view(face, begun, finishing));
        (speakers, pair, alone)
    } else {
        let speakers = eyes.speakers(begun, finishing);
        let pair =
            tokio::task::spawn_blocking(move || crate::speaking_faces::known_with_face(&known))
                .await
                .ok()
                .flatten();
        let read = {
            let file = known_file.clone();
            move || crate::speaking_faces::known_with_face(&file)
        };
        let pair = crate::speaking_faces::known_once_printed(
            &known_file,
            pair,
            finishing,
            crate::speaking_faces::FOLLOW_DECIDED_WITHIN,
            read,
        )
        .await;
        (speakers, pair, false)
    }
}

/// [`Engine::scoping_by_one_face`]'s rule for one line from `begun` to
/// `finishing`: the switch on (`another_voice` given) and the conversation
/// showing no other voice, and `face`, the line's known person's own
/// (`boot/f3`), the one face the eyes saw through it
/// ([`crate::speaking_faces::SpeakingFaces::one_face_in_view`]). No face of
/// theirs known, or the switch off: `false`.
/// Whether the one-face rule (`LAMP_PERSON_SCOPE_ONE_FACE`) has recorded
/// another voice in the conversation. `false` with the rule off.
fn another_voice_heard(another_voice: Option<&AtomicBool>) -> bool {
    another_voice.is_some_and(|another| another.load(Ordering::Acquire))
}

/// Whether the one-face rule's tracker is there and has recorded no other
/// voice in the conversation: fails closed, `false` with no tracker (the
/// rule off, dropped by a drop-in, or not acted on), so a lone face is
/// named for its reply (`LAMP_SECOND_NAME_ONE_FACE`) only where another
/// voice would have been seen (Heron's P2 on #5404: with no tracker, an
/// off-camera guest's "what's my name?" was told the silent owner's name).
fn no_other_voice_known(another_voice: Option<&AtomicBool>) -> bool {
    another_voice.is_some_and(|another| !another.load(Ordering::Acquire))
}

/// [`no_other_voice_known`] for a line's conversation mark
/// (`ScopeLease::name_for_conversation`): the one-face rule's tracker there
/// with no other voice, and, with `LAMP_CONVERSATION_CARRIES_PAST_SILENT`,
/// its sign of another person not shown either. Fails closed.
fn no_other_voice_shown(shared: &Shared) -> bool {
    no_other_voice_known(shared.one_face.as_deref())
        && !shared.past_silent.as_ref().is_some_and(|another| another())
}

/// `LAMP_SESSION_PERSON`: the session's verdict on `request`'s `line`,
/// heard by `now` (the route's clock), its journal lines said (counts and
/// words, never a name), with the voice's thread's last close. `true` for the session person's line.
fn session_judged(
    session: &crate::session_person::SessionPerson,
    request: u64,
    line: &crate::session_person::Line<'_>,
    now: Instant,
) -> bool {
    let closed_at = crate::thread::THREAD
        .lock()
        .ok()
        .and_then(|thread| thread.closed_at());
    let judged = session.line(line, now, closed_at);
    for told in &judged.told {
        eprintln!("lamp-voice second: request {request}: {told}");
    }
    let theirs = judged.verdict == crate::session_person::Verdict::Theirs;
    // A session person's line is never a guest's (#8639; the Reviewer-lead's
    // ask 2 on #8903): its mark, if admission set one, is cleared here.
    if theirs {
        crate::remember::guest::mark_line(request, false);
    }
    theirs
}

/// Whether a line admitted for a known person is a guest's (#8639,
/// `LAMP_MEMORY_GUEST_MARKED`), the memory owner's call of 30 Nov (15:1x on
/// #8903), "Mine, unless stranger is seen": their own face (or the face the
/// eyes follow as them) in the looks through it, `in_view`, and a face not
/// theirs seen speaking it, `someone_elses`
/// ([`crate::speaking_faces::someone_elses`], the reading that takes the
/// line from them to the room). A line no such face was seen speaking stays
/// theirs, or the room's as today, never a guest's; an unknown face alone,
/// their face not in the looks, is none either (the first builder's option
/// b: an owner the eyes miss is no guest).
///
/// When unsure, no guest (the Reviewer-lead's P3s on #8903): `fresh`, the
/// line admitted on a fresh match, not a name the eyes hold (`held`) or
/// `LAMP_FACE_STICKY` keeps, as the session person's rule reads it (3);
/// `own_still`, their own face's mouth read still by the mesh through it
/// and never speaking ([`crate::speaking_faces::SpeakingFaces::read_still_by_mesh`]),
/// so a guest's moving mouth never takes a line their face may have said (2);
/// and `only_enrolled`, no one enrolled but them who could be the unmatched
/// face ([`crate::remember::guest::only_enrolled`]), so a household member
/// whose print fails is never a guest (1).
fn guest_seen(
    in_view: bool,
    someone_elses: bool,
    fresh: bool,
    own_still: bool,
    only_enrolled: bool,
) -> bool {
    in_view && someone_elses && fresh && own_still && only_enrolled
}

fn one_face_theirs(
    another_voice: Option<&AtomicBool>,
    eyes: &crate::speaking_faces::SpeakingFaces,
    face: Option<&str>,
    begun: Instant,
    finishing: Instant,
) -> bool {
    another_voice.is_some_and(|another| !another.load(Ordering::Acquire))
        && face.is_some_and(|face| eyes.one_face_in_view(face, begun, finishing))
}

/// Words the speech to text wrote for "Lamp" at a line's start on
/// lamp-4ace in 22 Oct's played rounds that the shape in
/// [`sounds_like_the_name`] misses.
pub(crate) const HEARD_FOR_THE_NAME: [&str; 5] = ["louvre", "month", "life", "light", "length"];

/// People's names of the name's shape, that a colleague may call at a desk
/// ("Lynn, pass me that"), English and Vietnamese: never the lamp's
/// (the first builder's P3 on 3d0b34d50).
const NAMES_OF_ITS_SHAPE: [&str; 15] = [
    "lynn", "lyn", "lin", "linn", "lane", "lan", "len", "lam", "lim", "liam", "loan", "luan",
    "lien", "leanne", "lorne",
];

/// How a word sounds beside the lamp's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LikeTheName {
    /// One of [`HEARD_FOR_THE_NAME`]: the name as the speech to text wrote
    /// it on lamp-4ace, no word a colleague is called by.
    AsHeard,
    /// Only its shape: one syllable from an L to an M, P or N ("Lump",
    /// "Loom", "Leon"), a shape people's names can have too.
    Shape,
    Not,
}

/// How `word` sounds beside the lamp's name: as it was heard for it
/// ([`HEARD_FOR_THE_NAME`]), or by its shape, one syllable from an L to an
/// M, P or N ("-mb" as "Lamb" is an M), never a person's name of that
/// shape on [`NAMES_OF_ITS_SHAPE`], compared after a silent "e" is let go
/// ("Lynne", "Lane"). Never a word with an apostrophe.
fn like_the_name(word: &str) -> LikeTheName {
    let word = word.to_ascii_lowercase();
    if !word.chars().all(|c| c.is_ascii_alphabetic()) || word.is_empty() {
        return LikeTheName::Not;
    }
    if HEARD_FOR_THE_NAME.contains(&word.as_str()) {
        return LikeTheName::AsHeard;
    }
    let spoken = spoken_form(&word);
    // Each name as it is spoken too, so "Leanne" is "leann" on both sides
    // (reviewer-three's P3 on 1600b0a69).
    if NAMES_OF_ITS_SHAPE
        .iter()
        .any(|name| spoken_form(name) == spoken)
    {
        return LikeTheName::Not;
    }
    let vowel = |c: char| "aeiouy".contains(c);
    let syllables = spoken
        .chars()
        .zip(std::iter::once(' ').chain(spoken.chars()))
        .filter(|(c, before)| vowel(*c) && !vowel(*before))
        .count();
    if spoken.starts_with('l') && syllables == 1 && spoken.ends_with(['m', 'p', 'n']) {
        LikeTheName::Shape
    } else {
        LikeTheName::Not
    }
}

/// A lower-case word as it is spoken, for its shape: a silent "e" after a
/// consonant let go ("line", "lane": it ends no syllable), and "-mb" as
/// an M ("Lamb").
fn spoken_form(word: &str) -> String {
    let vowel = |c: char| "aeiouy".contains(c);
    let spoken = match word.strip_suffix('e') {
        Some(stem) if stem.chars().last().is_some_and(|c| !vowel(c)) => stem,
        _ => word,
    };
    spoken
        .strip_suffix("mb")
        .map_or(spoken.to_owned(), |stem| format!("{stem}m"))
}

/// Whether a word sounds like the lamp's name at all ([`like_the_name`]):
/// with `LAMP_NAME_SIGN_TIED`, a one-word line whose word doesn't is never
/// taken as the name with no look (`attention::Attention::weigh_the_name`,
/// #8092).
pub(crate) fn sounds_like_the_name(word: &str) -> bool {
    like_the_name(word) != LikeTheName::Not
}

/// Where a line's first word lies, when it is set off as a name is: past
/// a greeting at most ("Hey"), followed by a comma or a stop, or the whole
/// line, its own piece. Its byte range in `text`.
pub(crate) fn first_word_set_off(text: &str) -> Option<(usize, usize)> {
    let word_at = |from: usize| {
        let start = from + text[from..].find(|c: char| c.is_alphanumeric() || c == '\'')?;
        let len = text[start..]
            .find(|c: char| !(c.is_alphanumeric() || c == '\''))
            .unwrap_or(text.len() - start);
        Some((start, start + len))
    };
    let (mut start, mut end) = word_at(0)?;
    if ["hey", "ok", "okay", "hi"]
        .iter()
        .any(|greeting| text[start..end].eq_ignore_ascii_case(greeting))
    {
        (start, end) = word_at(end)?;
    }
    let after = text[end..].trim_start();
    (after.is_empty() || after.starts_with([',', '.', '!', '?', ';', ':'])).then_some((start, end))
}

/// Words a line often opens with, set off, that are said, not a wake heard
/// as another word ([`wake_heard_as`]): "Yes, please.", "Well, …", "Dạ, …".
pub(crate) const OPENS_SET_OFF: &[&str] = &[
    "yes",
    "yeah",
    "yep",
    "no",
    "nope",
    "so",
    "well",
    "please",
    "thanks",
    "thank",
    "sorry",
    "actually",
    "wait",
    "now",
    "and",
    "but",
    "also",
    "right",
    "sure",
    "alright",
    "fine",
    "good",
    "great",
    "cool",
    "nice",
    "hmm",
    "hm",
    "mm",
    "um",
    "umm",
    "uh",
    "oh",
    "hello",
    "listen",
    "look",
    "again",
    "then",
    "anyway",
    "v\u{e2}ng",
    "d\u{1ea1}",
    "\u{1eeb}",
    "kh\u{f4}ng",
    "nh\u{e9}",
    "\u{e0}",
    "\u{1a1}i",
];

/// #3504 finding N4: on a line lamp-name heard the lamp's name in (the
/// voice's own sign, [`Engine::knowing_the_name_fired`], or its name note
/// given), the first word past a greeting, set off as a name is
/// ([`first_word_set_off`]: "Ramon. …", "Edeland, …", "Hey, mom. …"), is
/// the lamp's name as speech to text wrote it, not a person's: when it is
/// not "Lamp" itself, is none of [`OPENS_SET_OFF`], and more is said after it. Text
/// alone can't tell the misheard name from a person's (Ramon, Ilan and Elan
/// are names too), so this is read only on such a line. The word, and the
/// line after it. N4b (lamp-06c1, 28 Oct): a line may open with one
/// greeting of its own before it, set off too ("Hello. Gaswa, I changed
/// jobs."), which [`GREETINGS`] passes over.
pub(crate) fn wake_heard_as(text: &str) -> Option<(&str, &str)> {
    let text = past_greeting(text);
    let (start, end) = first_word_set_off(text)?;
    let word = &text[start..end];
    let lower = unicode_normalization::UnicodeNormalization::nfc(word)
        .collect::<String>()
        .to_lowercase();
    let rest = text[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
    let named = lower == "lamp" || lower == "lamb";
    let common = OPENS_SET_OFF.contains(&lower.as_str()) || NOT_A_NAME.contains(&lower.as_str());
    // A line that goes on to call the lamp by its name as itself had its
    // first word heard right, a person's name: "Hello, Anna. Lamp, …"
    // (Reviewer-three's P2 on #4069), and past "Hey" or "Hi" too ("Hey,
    // Anna. Lamp, …", the Reviewer-lead's P3 on #4078). Only the name said
    // as an address counts, never the noun ("Hello. Gaswa, turn off the
    // lamp.", the Reviewer-lead's P2 on #4078).
    (!rest.is_empty() && !named && !common && !addresses_the_name(rest)).then_some((word, rest))
}

/// The line's words past the lamp's name, heard as itself ([`name_call_rest`]:
/// "Hey Lamp. Make me a skill that …", kit-8101's second ROW, lamp-52e6,
/// 20 Nov 15:54) or, on a line that names the lamp (`named`, as `answer`
/// knows it), as another word ([`wake_heard_as`]): "Hey, Lynn, make me a
/// skill that …" is "make me a skill that …". `None` on a line that opens
/// with no call of the lamp, or calls a person ("Hey, Anna, …" with no name
/// heard). The one reading the made-skill matcher and
/// `LAMP_MAKE_SKILL_ASKED`'s force share (#8022), so they can't drift.
pub(crate) fn past_the_name_heard_as(said: &str, named: bool) -> Option<&str> {
    name_call_rest(said).or_else(|| {
        named
            .then(|| wake_heard_as(said))
            .flatten()
            .map(|(_, rest)| rest)
    })
}

/// Greetings a line may open with, set off by a comma or a stop, before
/// the lamp's name as heard ([`wake_heard_as`]), NFC lower case. "Hey",
/// "hi", "ok" and "okay" are passed over by [`first_word_set_off`] itself,
/// as lamp-voice reads them today.
const GREETINGS: &[&str] = &[
    "hello",
    "good morning",
    "good afternoon",
    "good evening",
    "xin ch\u{e0}o",
    "ch\u{e0}o",
    "alo",
];

/// `text` past one greeting of [`GREETINGS`] set off by a comma or a stop
/// ("Hello. …", "Good morning, …"), with what follows it; `text` itself
/// when it opens with none, or the greeting is all there is. The cut is at
/// a character boundary of `text` whose NFC lower-case prefix is the
/// greeting, so a decomposed accent ("chào" written as "cha" and a
/// combining grave) is never split (the Reviewer-lead's P3 on #4069).
fn past_greeting(text: &str) -> &str {
    let lead = text.trim_start();
    for greeting in GREETINGS {
        let Some(cut) = lead
            .char_indices()
            .map(|(at, _)| at)
            .chain([lead.len()])
            .skip(1)
            .take(2 * greeting.chars().count() + 2)
            .find(|&at| {
                unicode_normalization::UnicodeNormalization::nfc(&lead[..at])
                    .collect::<String>()
                    .to_lowercase()
                    == *greeting
                    && !lead[at..]
                        .starts_with(|c: char| unicode_normalization::char::is_combining_mark(c))
            })
        else {
            continue;
        };
        if !lead[cut..].starts_with([',', '.', '!', ';', ':']) {
            continue;
        }
        let rest = lead[cut..].trim_start_matches(|c: char| !c.is_alphanumeric());
        if !rest.is_empty() {
            return rest;
        }
    }
    text
}

/// What follows a line's opening call of the lamp by its name as itself,
/// past one greeting at most ("Hey, Lamp. …", "Lamp, …", "Hello. Hey
/// Lamp, …"), set off as [`first_word_set_off`] reads it; `None` when the
/// line opens with no such call, or the call is all there is.
fn name_call_rest(text: &str) -> Option<&str> {
    let text = past_greeting(text);
    let (start, end) = first_word_set_off(text)?;
    let word = &text[start..end];
    if !(word.eq_ignore_ascii_case("lamp") || word.eq_ignore_ascii_case("lamb")) {
        return None;
    }
    let rest = text[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
    (!rest.is_empty()).then_some(rest)
}

/// Whether `text` calls the lamp by its name as itself, "Lamp" or "Lamb",
/// as an address: the word opens a sentence or clause (at the start, or
/// after a stop or a comma), or follows a greeting ("Hey Lamp", "Hey,
/// Lamp"). It needn't be set off itself, since speech to text often drops
/// that comma ("Lamp what's the weather?", "Lamp ơi, …"; both readers' P2
/// on #4274). The noun is never the call, as a word before it means it
/// opens no clause: "turn off the lamp.", "dim my lamp, please", "the lamp
/// is too bright", "lamps", "the lamp's shade". Named limit: a list
/// ("desk, lamp, and chair") reads as a call.
fn addresses_the_name(text: &str) -> bool {
    let words: Vec<(usize, usize)> = text
        .char_indices()
        .filter(|&(at, c)| {
            (c.is_alphanumeric() || c == '\'')
                && !text[..at].ends_with(|p: char| p.is_alphanumeric() || p == '\'')
        })
        .map(|(at, _)| {
            let len = text[at..]
                .find(|c: char| !(c.is_alphanumeric() || c == '\''))
                .unwrap_or(text.len() - at);
            (at, at + len)
        })
        .collect();
    words.iter().enumerate().any(|(i, &(start, end))| {
        let word = &text[start..end];
        if !(word.eq_ignore_ascii_case("lamp") || word.eq_ignore_ascii_case("lamb")) {
            return false;
        }
        let before = text[..start].trim_end();
        let opens = before.is_empty() || before.ends_with([',', '.', '!', '?', ';', ':']);
        let greeted = i > 0 && {
            let (from, to) = words[i - 1];
            ["hey", "hi", "ok", "okay", "hello"]
                .iter()
                .any(|greeting| text[from..to].eq_ignore_ascii_case(greeting))
                && text[to..start]
                    .trim_matches(|c: char| c.is_whitespace() || c == ',')
                    .is_empty()
        };
        opens || greeted
    })
}

/// Words that open a line set off and are said, never a name heard for the
/// lamp's (the reviewer-lead's HOLD on `0990f0a27`: "Tomorrow, I see the
/// dentist at 3" must keep its day): time and day words, verbs a request
/// opens with, and discourse words, English and Vietnamese, NFC lower case.
pub(crate) const NOT_A_NAME: &[&str] = &[
    // Time and day.
    "today",
    "tomorrow",
    "tonight",
    "yesterday",
    "now",
    "later",
    "soon",
    "morning",
    "afternoon",
    "evening",
    "night",
    "noon",
    "weekend",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mai",
    "nay",
    "s\u{e1}ng",
    "tr\u{1b0}a",
    "chi\u{1ec1}u",
    "t\u{1ed1}i",
    "\u{111}\u{00ea}m",
    "h\u{f4}m",
    // Verbs a request opens with.
    "remember",
    "remind",
    "forget",
    "delete",
    "tell",
    "set",
    "turn",
    "play",
    "stop",
    "show",
    "call",
    "add",
    "look",
    "find",
    "check",
    "make",
    "put",
    "start",
    "open",
    "close",
    "read",
    "nh\u{1edb}",
    "qu\u{ea}n",
    "nh\u{1eaf}c",
    "b\u{1ead}t",
    "t\u{1eaf}t",
    "m\u{1edf}",
    "x\u{f3}a",
    "k\u{1ec3}",
    "n\u{f3}i",
    "cho",
    // Discourse words.
    "honestly",
    "seriously",
    "really",
    "first",
    "second",
    "finally",
    "besides",
    "otherwise",
    "plus",
    "though",
    "however",
    "anyway",
    "basically",
    "luckily",
    "sadly",
    "guys",
    "everyone",
    "everybody",
    "hello",
    "hi",
    "okay",
    "ok",
    "alright",
    "listen",
    "excuse",
    "wow",
    "nh\u{01b0}ng",
    "v\u{e0}",
    "r\u{1ed3}i",
    "th\u{1ebf}",
    "\u{1eeb}",
];

/// What the model is told of [`wake_heard_as`]'s word: not a name.
pub(crate) fn wake_note(word: &str) -> String {
    format!(
        "(For you to know, not to answer: \"{word}\" at the start of what they said is how your name, Lamp, was heard. It is nobody's name: never call them by it, and never keep it as a name or in anything you remember.)"
    )
}

/// With `LAMP_MEMORY_KEEP_HEARD` (`keep_heard`) and lamp-name's hearing of
/// the name in the line (`named`), a line opening with [`wake_heard_as`]'s word: its request's
/// own line is held without it, so a kept fact is never worded with it
/// (lamp-06c1, 27 Oct: "Edeland's dog is called Moe"), and the model is
/// told it is no name. `None` changes nothing: the switch off, no name
/// heard, or no such word.
pub(crate) fn wake_not_a_name(
    request: u64,
    text: &str,
    named: bool,
    keep_heard: bool,
) -> Option<String> {
    if !(named && keep_heard) {
        return None;
    }
    let Some((word, rest)) = wake_heard_as(text) else {
        // The name heard as itself is no part of what they said to keep
        // either (lamp-06c1, 28 Oct: "They said: Hey, Lamp. …" kept): the
        // line is held without the call, and the model is told nothing.
        if let Some(rest) = name_call_rest(text)
            && let Ok(mut thread) = crate::thread::THREAD.lock()
        {
            thread.line_of(request, rest);
            eprintln!(
                "lamp-voice second: request {request}: it opens by calling the lamp by name: its line is kept without the call (LAMP_MEMORY_KEEP_HEARD)"
            );
        }
        return None;
    };
    if let Ok(mut thread) = crate::thread::THREAD.lock() {
        thread.line_of(request, rest);
    }
    eprintln!(
        "lamp-voice second: request {request}: its first word, set off, is the lamp's name as heard, not a name: the model is told, and its line is kept without it (LAMP_MEMORY_KEEP_HEARD)"
    );
    Some(wake_note(word))
}

/// Timing metadata for an explicit continuation. No audio crosses a request boundary.
struct LineTiming {
    request: u64,
    session: u64,
    /// When it ended, by the engine's clock; `None` while it goes on.
    ended: Option<Instant>,
    /// The line before it in this session and how long after that one's
    /// end it began, or, when its words began with the line just
    /// before it, that line's own (`LAMP_JOIN_CUT_WORDS`): a chain goes on
    /// across a line folded into the next.
    link: Option<(u64, Duration)>,
    /// When it began by the engine's clock, or, folded, when the line it
    /// began with did: where a chain's piece is timed from
    /// ([`CHAIN_MOST_FOR`]).
    began: Instant,
}

/// A spoken request's words, kept while it is answered ([`Shared::in_flight`],
/// [`Shared::cut`]).
#[derive(Clone)]
struct Carried {
    request: u64,
    /// Its words, oldest first: one part, or with `LAMP_JOIN_CUT_WORDS` the
    /// chain of lines cut short before it and then its own.
    parts: Vec<Part>,
    at: Instant,
    /// The request whose line said these words: `request`'s own, or, for
    /// words answered in a held line's place, the line they came from. A
    /// join compares that line's speaker, never the held line's
    /// ([`joined_with_cut`]).
    said_by: u64,
    /// Links of the chain no line's verdict has judged one person's yet,
    /// the earlier request and the later: a line cut short before it was
    /// asked ([`Engine::chain_heard`]), or one cut while its join waited.
    unchecked: Vec<(u64, u64)>,
    /// The request that first tried a memory write for these words
    /// ([`WriteOwner`]), shared with a held line answering them again.
    memory_write_owner: WriteOwner,
    /// The chat rounds its answer finished before it was cut, each call
    /// with its result: a held line answering these words again goes on
    /// from them, never searching again from nothing (#5026, lamp-0529,
    /// 3 Nov: two searches and a page lost to a 0-word line).
    rounds: Vec<Message>,
    /// Epoch of these copied tool rounds, preserved by carried snapshots.
    rounds_epoch: u64,
    /// Another person's words, cut short in their pause's grace and not
    /// joined to these (`LAMP_ENDPOINT_PAUSE_JOIN`), oldest first: told
    /// first, never joined, in the answer of whichever line answers these,
    /// so a line that cuts these short in turn does not lose them again
    /// (Seventh's P3 on #4916). Empty for any other words.
    earlier: Vec<Part>,
}

/// The known person every part of `parts` was settled as said by, seen or
/// read as carried ([`crate::memory_scope::said_line`]), the same one for
/// all; `None` for none, or any part unsettled or another's.
fn said_saying(parts: &[Part]) -> Option<String> {
    let mut said = parts
        .iter()
        .map(|part| crate::memory_scope::said_line(part.request).map(|(person, _)| person));
    let first = said.next()??;
    said.all(|person| person.as_deref() == Some(first.as_str()))
        .then_some(first)
}

#[cfg(test)]
mod said_saying_tests {
    use super::*;

    /// lamp-0c4e, 10 Nov: words read as a carried person's are theirs for
    /// a held line answering them, as words seen said are; a chain only
    /// when every part was settled as the same person's, seen or read.
    #[test]
    fn words_are_said_by_a_person_only_when_every_part_was_settled_as_theirs() {
        use crate::memory_scope::{SaidAs, mark_said_line};
        let part = |request| Part {
            request,
            text: "what do I like to drink".into(),
            at: Instant::now(),
            lines: 1,
        };
        let (read, seen, unsettled, other) = (9_211, 9_212, 9_213, 9_214);
        mark_said_line(read, Some(("p-a", SaidAs::ReadCarried)));
        mark_said_line(seen, Some(("p-a", SaidAs::Seen)));
        mark_said_line(other, Some(("p-b", SaidAs::ReadCarried)));
        assert_eq!(said_saying(&[part(read)]).as_deref(), Some("p-a"));
        assert_eq!(
            said_saying(&[part(read), part(seen)]).as_deref(),
            Some("p-a")
        );
        assert_eq!(said_saying(&[part(read), part(unsettled)]), None);
        assert_eq!(said_saying(&[part(read), part(other)]), None);
        assert_eq!(said_saying(&[]), None);
    }
}

/// Which request first tried `remember`, `forget` or `forget_everything`
/// for one spoken line's words. A held line with no words of its own that
/// answers those words again shares it, so it cannot write again what the
/// first one wrote, or may have (lamp-06c1, 26 Oct, build 6963: one
/// "remember my favourite planet is Saturn" was kept three times, two
/// empty held lines answering its words again). New words get their own.
type WriteOwner = Arc<Mutex<Option<u64>>>;

/// Whether `name` writes memory, for [`WriteOwner`]: `remember`, `forget`
/// and `forget_everything`.
fn writes_memory(name: &str) -> bool {
    matches!(
        name,
        crate::remember::REMEMBER | crate::remember::FORGET | crate::remember::FORGET_EVERYTHING
    )
}

/// Whether `request` may write memory for its words ([`WriteOwner`]):
/// with no owner, always; else it claims the owner if no request has, and
/// may if it is the one that did. A poisoned owner refuses. Called only
/// for a call [`run_tool`] would send ([`reaches_memory`]): one refused
/// before it is sent claims nothing, so a later answer to the same words
/// may still try (Reviewer-two and reviewer-three on #3614).
fn claims_write(owner: Option<&WriteOwner>, request: u64) -> bool {
    owner.is_none_or(|owner| {
        owner
            .lock()
            .is_ok_and(|mut owner| *owner.get_or_insert(request) == request)
    })
}

/// Whether [`run_tool`] would send `name` on: not a memory call on a line
/// held only by a gap, nor a call with the route's scoped tools and no
/// scope (`unavailable`).
fn reaches_memory(
    shared: &Shared,
    name: &str,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> bool {
    let held = memory_refused(scope, name);
    let unavailable = shared.scoped_tools.is_some() && scope.is_none();
    !held && !unavailable
}

/// What the model is told of a memory write refused by [`WriteOwner`].
const CARRIED_MEMORY_WRITE: &str = "Not done: a memory change was already tried for these words. Do not call it again; if you are not sure it was kept, say so.";

/// One line's words in a chain cut short ([`Carried::parts`]): its request,
/// its words, when its line began by the engine's clock, and how many lines
/// they are (two when its words began with the line before it).
#[derive(Clone)]
struct Part {
    request: u64,
    text: String,
    at: Instant,
    lines: u16,
}

impl Carried {
    /// `request`'s own `text`, kept at `at`, said by `said_by`.
    fn own(request: u64, text: String, at: Instant, said_by: u64) -> Self {
        Self {
            request,
            parts: vec![Part {
                request,
                text,
                at,
                lines: 1,
            }],
            at: Instant::now(),
            said_by,
            unchecked: Vec::new(),
            memory_write_owner: WriteOwner::default(),
            rounds: Vec::new(),
            rounds_epoch: 0,
            earlier: Vec::new(),
        }
    }

    /// All its words, oldest first.
    fn text(&self) -> String {
        words_of(&self.parts)
    }
}

/// The words of `parts`, oldest first, one space between.
fn words_of(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|part| part.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A stop to be told beside a request's chat ([`crate::provider_worker::STOPPED_NOTE`]).
#[derive(Clone, Copy)]
struct StopToTell {
    request: u64,
    /// When the request that carried `after_stop` began: told only within
    /// [`crate::not_speech::TELL_STOP_WITHIN_US`] of it, as the coordinator
    /// tells it.
    since: tokio::time::Instant,
    /// Its request's chat was asked with it.
    asked: bool,
}

/// The wait's sounds, rendered once by [`Services::speak`] and kept in
/// memory; none is written anywhere.
#[derive(Default)]
struct Cues {
    clips: Mutex<Vec<Vec<i16>>>,
    rendering: AtomicBool,
    /// The clip played last, so the next is another.
    last: AtomicU64,
}

impl Cues {
    /// Render the sounds the first time a turn may need them.
    fn render(self: &Arc<Self>, services: &Arc<dyn Services>) {
        if self.rendering.swap(true, Ordering::AcqRel) {
            return;
        }
        let cues = self.clone();
        let services = services.clone();
        tokio::spawn(async move {
            for words in CUE_WORDS {
                let mut clip = Vec::new();
                let mut speech = services.speak(words.to_owned());
                while let Some(Ok(packet)) = speech.next().await {
                    clip.extend(packet);
                    if clip.len() >= CUE_MOST_SAMPLES {
                        break;
                    }
                }
                if let Ok(mut clips) = cues.clips.lock()
                    && !clip.is_empty()
                {
                    clips.push(soft(clip));
                }
            }
            // None came (speech failed): tried again at the next spoken turn.
            if cues.clips.lock().is_ok_and(|clips| clips.is_empty()) {
                eprintln!(
                    "lamp-voice second: the wait's sounds could not be said; trying again at the next turn"
                );
                cues.rendering.store(false, Ordering::Release);
            }
        });
    }

    /// The next sound, never the one played last; none until rendered.
    fn next(&self) -> Option<Vec<i16>> {
        let clips = self.clips.lock().ok()?;
        if clips.is_empty() {
            return None;
        }
        let index = (self.last.fetch_add(1, Ordering::Relaxed) as usize + 1) % clips.len();
        clips.get(index).cloned()
    }
}

/// A single failure recording and the service's recovery state.
#[derive(Default)]
struct DownLine {
    cannot: Mutex<Option<Vec<i16>>>,
    /// When the first of the 429s before any word came, with no chat round
    /// begun and no other refusal since, and when this run last said
    /// the failure line (#7346).
    refused_since: Mutex<Option<(tokio::time::Instant, Option<tokio::time::Instant>)>>,
    /// When [`Self::refused`] last took a refusal for the usage limit in
    /// the service's own word (not 429s that last), with no round begun
    /// since.
    limited_at: Mutex<Option<tokio::time::Instant>>,
    rendering: AtomicBool,
}

impl DownLine {
    /// Each line rendered in `language`, the owner's (`None`: English).
    fn render(
        self: &Arc<Self>,
        services: &Arc<dyn Services>,
        language: Option<crate::language::Language>,
    ) {
        if self.rendering.swap(true, Ordering::AcqRel) {
            return;
        }
        let line = self.clone();
        let services = services.clone();
        tokio::spawn(async move {
            let words = crate::language::fixed_in(language, DOWN_LINE);
            let clip = render_line(&services, words).await;
            if clip.is_empty() {
                line.rendering.store(false, Ordering::Release);
            } else if let Ok(mut kept) = line.cannot.lock() {
                *kept = Some(clip);
            }
        });
    }

    fn cannot_clip(&self) -> Option<Vec<i16>> {
        self.cannot.lock().ok()?.clone()
    }

    /// A refusal before any word with `status`: how long the 429s have
    /// come, once that is [`LIMIT_AFTER`] or more, or at once when the
    /// service named it its usage limit (`word`, #7346) or the day is spent.
    /// Only an explicit usage limit permits the next local action. Another status
    /// ends the run of them.
    // ponytail: a burst, hours of no turn, then another burst reads as one
    // run; an answered round in between (the usual case) ends it.
    fn refused(&self, status: u16, word: bool, spent: bool) -> Option<Duration> {
        let mut since = self.refused_since.lock().ok()?;
        if status != 429 {
            *since = None;
            self.set_limited(None);
            return None;
        }
        let now = tokio::time::Instant::now();
        let lasted = now.duration_since(since.get_or_insert((now, None)).0);
        // Only the service's own word keys the local asks (#7642: no
        // two-minute guess); the timed run still says the limit line.
        self.set_limited(word.then_some(now));
        (word || spent || lasted >= LIMIT_AFTER).then_some(lasted)
    }

    /// A chat round began: the 429s, if any, have passed.
    fn answered(&self) {
        if let Ok(mut since) = self.refused_since.lock() {
            *since = None;
        }
        self.set_limited(None);
    }

    fn set_limited(&self, at: Option<tokio::time::Instant>) {
        if let Ok(mut limited_at) = self.limited_at.lock() {
            *limited_at = at;
        }
    }

    /// Whether the last refusal was the usage limit, less than
    /// [`LIMIT_TRY_AGAIN`] ago, and no round has begun since
    /// ([`limit_local_ask`]).
    fn limited(&self) -> bool {
        self.limited_at
            .lock()
            .ok()
            .and_then(|at| *at)
            .is_some_and(|at| at.elapsed() < LIMIT_TRY_AGAIN)
    }

    /// Whether the usage limit is known: its word heard within
    /// [`LIMIT_TRY_AGAIN`] ([`Self::limited`]), or this run of 429s already
    /// heard its line ([`say_cannot`]), no round begun since. A chat asked now
    /// would be refused, and its line says nothing more for most asks
    /// (`LAMP_LOOK_SAYS_AT_ONCE` says no look phrase ahead of it).
    fn limit_known(&self) -> bool {
        self.limited()
            || self
                .refused_since
                .lock()
                .is_ok_and(|since| since.is_some_and(|(_, said)| said.is_some()))
    }

    fn limit_said(&self) {
        if let Ok(mut since) = self.refused_since.lock()
            && let Some((_, at)) = since.as_mut()
        {
            *at = Some(tokio::time::Instant::now());
        }
    }
}

/// The route's fixed answers ([`crate::spoken_stop::LINE`],
/// [`crate::cut_in_wordless::LINE`]), each rendered once in the owner's
/// language as the worker starts and kept in memory, so one is played at
/// once, never rendered after the cut it answers ([`render_fixed`] then).
#[derive(Default)]
struct FixedClips {
    clips: Mutex<Vec<(&'static str, Vec<i16>)>>,
    rendering: AtomicBool,
}

impl FixedClips {
    /// Each of `lines` (English) not kept yet, rendered in `language`; one
    /// that fails is tried again at the next line's start.
    fn render(
        self: &Arc<Self>,
        services: &Arc<dyn Services>,
        language: Option<crate::language::Language>,
        lines: Vec<&'static str>,
    ) {
        if lines.iter().all(|line| self.kept(line).is_some())
            || self.rendering.swap(true, Ordering::AcqRel)
        {
            return;
        }
        let kept = self.clone();
        let services = services.clone();
        tokio::spawn(async move {
            for english in lines {
                if kept.kept(english).is_some() {
                    continue;
                }
                let clip =
                    render_line(&services, crate::language::fixed_in(language, english)).await;
                if clip.is_empty() {
                    eprintln!(
                        "lamp-voice second: the fixed line \"{english}\" could not be said ahead; trying again at the next line"
                    );
                } else {
                    kept.keep(english, clip);
                }
            }
            kept.rendering.store(false, Ordering::Release);
        });
    }

    /// `english`'s clip, if rendered.
    fn kept(&self, english: &str) -> Option<Vec<i16>> {
        let clips = self.clips.lock().ok()?;
        clips
            .iter()
            .find(|(line, _)| *line == english)
            .map(|(_, clip)| clip.clone())
    }

    fn keep(&self, english: &'static str, clip: Vec<i16>) {
        if let Ok(mut clips) = self.clips.lock()
            && !clips.iter().any(|(line, _)| *line == english)
        {
            clips.push((english, clip));
        }
    }
}

/// One of the route's fixed answers to `request` (`english`, said in the
/// owner's language), the model not asked: told as the lamp's words, kept
/// in the thread as theirs, and played as the lamp's words, never as a wait
/// sound, so the journal says its first answer audio (`why`) or that it
/// could not be said, and a line begun over it is begun over the lamp's
/// voice. From its clip rendered ahead ([`FixedClips`]) at once; if none
/// is kept, streamed from the voice as it comes, as the turn's piece (so a
/// piece that fails to start is asked again on a connection of its own),
/// and asked once more if it came with no sound. Before, it was rendered
/// whole after the cut and only then played: on lamp-06c1 on 30 Oct at
/// 15:53:43 the stop line, its voice slow, was still unplayed when a
/// wordless line replaced its turn 5 s later, and the person heard nothing.
async fn say_fixed(shared: &Shared, request: u64, english: &'static str, why: &str) {
    if play_fixed(shared, (request, Instant::now()), english, why, true).await {
        complete_fixed(shared, request).await;
    }
}

/// `fixed reminder wording` (#9784): a due reminder or timer on time,
/// alone and not again, said as the lamp's own line, the offline ring's
/// words ([`crate::language::ring_words`]: "You have a reminder." or, for a
/// timer, "Your timer is done." in the owner's language, and its text),
/// streamed from the voice with no chat asked.
/// Phrased by a chat, it came too late for a gap in room talk (gaps p50
/// 4.1 s, n=3888): the next person's line began 0.0-1.3 s after its audio
/// began (n=22), and it was 22 of the 23 unasked lines over a person in
/// 20.53 scene-hours on one lamp, 8-9 Dec (#9784,
/// ~/lamp-rows/seventh-goal2/REMINDER-FIGURES-1209.md). Kept in the thread as the lamp's words, as any fixed line, so a
/// question about what it just said is answered from them.
async fn say_reminder_fixed(shared: &Shared, request: u64, line: String) {
    eprintln!(
        "lamp-voice second: request {request}: a due reminder is said as the lamp's own line, no chat asked (fixed reminder wording)"
    );
    let most = crate::say::tts_cache::MOST_FRAMES as usize;
    let why = "fixed reminder wording";
    if play_words(
        shared,
        (request, Instant::now()),
        (&line, None, most),
        why,
        true,
    )
    .await
    .is_some()
    {
        complete_fixed(shared, request).await;
    }
}

/// A fixed answer's last events: its words are over, and its turn.
async fn complete_fixed(shared: &Shared, request: u64) {
    if shared
        .emit(ProviderOutput::GenerationComplete { request })
        .await
    {
        shared
            .emit(ProviderOutput::TurnComplete {
                request,
                idle: true,
            })
            .await;
    }
}

/// [`say_fixed`]'s line, its turn not ended: told, kept and played, from its
/// clip when rendered ahead. With `kept_words` false (a bridge before an
/// answer said again), its sound counts in what was heard but its words are
/// never said again after a later cut. False when the turn is gone.
async fn play_fixed(
    shared: &Shared,
    (request, heard_at): (u64, Instant),
    english: &'static str,
    why: &str,
    kept_words: bool,
) -> bool {
    let line = shared.fixed(english);
    let kept = shared.fixed_clips.kept(english);
    match play_words(
        shared,
        (request, heard_at),
        (line, kept, DOWN_LINE_MOST_SAMPLES),
        why,
        kept_words,
    )
    .await
    {
        None => false,
        Some((_, whole)) => {
            // Kept for the next time only when said whole.
            if let Some(clip) = whole {
                shared.fixed_clips.keep(english, clip);
            }
            true
        }
    }
}

/// [`play_fixed`]'s words `line`: from `kept`, its clip rendered ahead,
/// else streamed from the voice, at most `most` samples. None when the
/// turn is gone; else how many samples played, and the clip when it was
/// streamed whole (for its keeper to keep). The care line (#7689) is
/// played this way too.
async fn play_words(
    shared: &Shared,
    (request, heard_at): (u64, Instant),
    (line, kept, most): (&str, Option<Vec<i16>>, usize),
    why: &str,
    kept_words: bool,
) -> Option<(usize, Option<Vec<i16>>)> {
    if !shared
        .emit(ProviderOutput::Transcript {
            request: Some(request),
            text: line.to_owned(),
            finished: false,
        })
        .await
    {
        return None;
    }
    shared.said_piece(request, kept_words.then_some(line));
    let ahead = kept.is_some();
    let mut first = true;
    let mut play = |samples: Vec<i16>| {
        if std::mem::replace(&mut first, false) {
            eprintln!(
                "lamp-voice second: request {request} first answer audio {} ms after the words were heard: its fixed line, {} ({why})",
                heard_at.elapsed().as_millis(),
                if ahead { "rendered ahead" } else { "said now" }
            );
        }
        ProviderOutput::Audio {
            spoken: true,
            request,
            sequence: shared.sequence.fetch_add(1, Ordering::Relaxed) + 1,
            provider_event_at_us: monotonic_us(),
            source_frames: samples.len(),
            source_offset: 0,
            samples,
        }
    };
    let mut played = 0;
    let mut whole = None;
    if let Some(clip) = kept {
        for part in clip.chunks(PACKET_SAMPLES) {
            let audio = play(part.to_vec());
            if !shared.emit(audio).await {
                return None;
            }
            shared.said_samples(request, part.len());
            shared.fixed_words_sent(request, part.len());
            played += part.len();
        }
    } else {
        let mut clip = Vec::new();
        for _ in 0..2 {
            let mut speech = shared
                .services
                .speak_for(line.to_owned(), net::Turn { request, heard_at });
            let mut failed = false;
            while let Some(packet) = speech.next().await {
                let Ok(packet) = packet else {
                    failed = true;
                    break;
                };
                // Only EOF proves a complete clip. At the exact limit read
                // the next event, but never play or cache an excess sample.
                let remaining = most.saturating_sub(played);
                let accepted = packet.len().min(remaining);
                for part in packet[..accepted].chunks(PACKET_SAMPLES) {
                    let audio = play(part.to_vec());
                    if !shared.emit(audio).await {
                        return None;
                    }
                    shared.said_samples(request, part.len());
                    shared.fixed_words_sent(request, part.len());
                    played += part.len();
                }
                if accepted < packet.len() {
                    failed = true;
                    break;
                }
                clip.extend(packet);
            }
            if played > 0 {
                if !failed {
                    whole = Some(clip);
                }
                break;
            }
        }
    }
    if played == 0 {
        eprintln!(
            "lamp-voice second: request {request}: its fixed line could not be said: the voice gave no sound for it twice ({why})"
        );
    }
    Some((played, whole))
}

impl Shared {
    /// The note for a parked look's picture, let go with it: only the note
    /// kept when it was parked, never one a newer look set since.
    /// The look a line carries, when `which` holds for it, let go (`why`),
    /// never put back as parked: its note goes, and its asking exchange no
    /// longer waits for the look's words and is kept at once, as it stands
    /// (Twelve's P2 on #8019). For a mute or privacy close, a stop, the
    /// coordinator letting it go, or its line's task gone (the re-review's
    /// P2 on #9756); a newer line cutting its line puts it back instead
    /// ([`Shared::put_back_carried`]). True when one was let go.
    fn let_go_carried(&self, which: impl Fn(&CarriedLook) -> bool, why: &str) -> bool {
        let Some(carried) = self
            .look_carrying
            .lock()
            .ok()
            .and_then(|mut carrying| carrying.take_if(|carried| which(carried)))
        else {
            return false;
        };
        self.let_go_taken(carried, why);
        true
    }

    /// A stop's carry by a line up to `through` that has not told the look
    /// ended (stopped or cut while it waited for room in the output queue),
    /// taken and let go (`why`), never put back; its end (`LookCarried`) is
    /// given back for the caller to tell, built from the very carry taken
    /// (the final re-review's P3s on #9756). `None` with no such carry.
    fn let_go_stop_carry(&self, through: u64, why: &str) -> Option<ProviderOutput> {
        let carried = self
            .look_carrying
            .lock()
            .ok()?
            .take_if(|carried| carried.stop && carried.line <= through)?;
        let told = ProviderOutput::LookCarried {
            request: carried.line,
            session: carried.session,
            look: carried.ask.request,
        };
        self.let_go_taken(carried, why);
        Some(told)
    }

    /// A carried look's outcome told the coordinator ([`Shared::look_outcomes`]).
    fn tell_look_outcome(&self, told: ProviderOutput) {
        if let Ok(mut outcomes) = self.look_outcomes.lock() {
            outcomes.push_back(told);
        }
    }

    /// The line `request` played its answer: a put-back it owed (a refused
    /// still, its words answered in its place) is never told, by its end or
    /// by a retire after (the review's P3 on #9756).
    fn line_answered(&self, request: u64) {
        if let Ok(mut owed) = self.look_put_back_owed.lock() {
            owed.take_if(|told| {
                matches!(told, ProviderOutput::LookPutBack { request: of, .. } if *of == request)
            });
        }
    }

    /// The put-back owed for a line up to `through` (`LookPutBack`), taken.
    fn take_put_back_owed(&self, through: u64) -> Option<ProviderOutput> {
        self.look_put_back_owed.lock().ok()?.take_if(|told| {
            matches!(told, ProviderOutput::LookPutBack { request, .. } if *request <= through)
        })
    }

    /// The let-go of a carry already taken: said, its note let go and its
    /// asking exchange kept as it stands ([`Self::let_go_carried`]).
    fn let_go_taken(&self, carried: CarriedLook, why: &str) {
        eprintln!(
            "lamp-voice second: request {}: the look parked from request {} it carried is let go: {why} (LAMP_LOOK_CARRIES_STILL)",
            carried.line, carried.ask.request
        );
        self.let_go_parked_note();
        let waited = crate::thread::THREAD.lock().is_ok_and(|mut thread| {
            let waited = thread.waits_for_look(carried.ask.request);
            thread.look_let_go(carried.ask.request);
            waited
        });
        if waited {
            crate::remember::finished(carried.ask.request);
        }
    }

    /// The look a line carries, when `which` holds for it, put back as parked
    /// (`why`), as it was before the line took it; let go instead, its
    /// exchange kept as it stands, when another look has been parked since.
    /// The look's put-back is returned to be told (`LookPutBack`), so the
    /// coordinator sends it on and never drops it for what the line played.
    fn put_back_carried(
        &self,
        which: impl Fn(&CarriedLook) -> bool,
        why: &str,
    ) -> Option<ProviderOutput> {
        let told = self.look_parked.lock().ok().and_then(|mut parked| {
            if parked.is_some() {
                return None;
            }
            let carried = self
                .look_carrying
                .lock()
                .ok()?
                .take_if(|carried| which(carried))?;
            eprintln!(
                "lamp-voice second: request {}: the look parked from request {} is put back: {why} (LAMP_LOOK_CARRIES_STILL)",
                carried.line, carried.ask.request
            );
            let told = ProviderOutput::LookPutBack {
                request: carried.line,
                session: carried.session,
                look: carried.ask.request,
            };
            *parked = Some((carried.ask, carried.since));
            Some(told)
        });
        if told.is_none() {
            self.let_go_carried(which, "another look was parked since");
        }
        told
    }

    /// The look told held with the line `line` (`LookHeld`) that the line did
    /// not carry, let go with the route's parked ask of it (`why`): its note
    /// goes and its exchange no longer waits for it. Nothing when that line
    /// was told no look, or the ask is no longer parked.
    fn let_go_held_parked(&self, line: u64, why: &str) {
        // Off, no look is told held and nothing changes (`LAMP_LOOK_CARRIES_STILL`).
        if self.carry_still.is_none() {
            return;
        }
        let Some((_, look, _)) = self
            .look_held
            .lock()
            .ok()
            .and_then(|mut held| held.take_if(|(of, _, _)| *of == line))
        else {
            return;
        };
        if let Some((ask, _)) = self
            .look_parked
            .lock()
            .ok()
            .and_then(|mut parked| parked.take_if(|(ask, _)| ask.request == look))
        {
            eprintln!(
                "lamp-voice second: request {}: its parked look was let go: {why} (LAMP_LOOK_CARRIES_STILL)",
                ask.request
            );
            self.let_go_parked_note();
            if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(ask.request);
            }
        }
    }

    fn let_go_parked_note(&self) {
        let kept = self.look_parked_note.swap(0, Ordering::SeqCst);
        if kept != 0
            && let Ok(mut note) = self.look_note.lock()
            && self.look_note_set.load(Ordering::SeqCst) == kept
        {
            note.take();
        }
    }

    /// `LAMP_LOOK_ANSWER_OUTLASTS`: `request` asked a newer look, so what a
    /// cut look turn parked never goes on now, as the coordinator drops a
    /// parked look a newer one overtakes. Its ask and its note are let go
    /// here, before the newer look's note is kept, so the newer look's turn
    /// never takes them. Only with the switch: a look parked by a newer line
    /// alone (`LAMP_LOOK_OUTLASTS_WORDLESS`) is as before. Let go as the
    /// route asks the look, before the coordinator has taken it: one it
    /// refuses (its turn no longer in hand, or a reminder's) leaves the cut
    /// look's turn, if it is sent on, with its picture alone, read as old as
    /// it may be ([`Engine::look_read`]), without the ask or the note, never
    /// with another look's.
    fn let_go_parked_for_newer_look(&self, request: u64) {
        if !(self.look_answer_outlasts && self.look_outlasts) {
            return;
        }
        let Some(answer) = self
            .look_answer_parked
            .lock()
            .ok()
            .and_then(|mut parked| parked.take())
        else {
            return;
        };
        let ask = answer.ask.and_then(|of| {
            self.look_parked
                .lock()
                .ok()
                .and_then(|mut parked| parked.take_if(|(ask, _)| ask.request == of))
        });
        self.let_go_parked_note();
        eprintln!(
            "lamp-voice second: request {request} asked a newer look: what request {}'s cut look turn parked is let go (LAMP_LOOK_ANSWER_OUTLASTS)",
            answer.request
        );
        if let Some((ask, _)) = ask
            && let Ok(mut thread) = crate::thread::THREAD.lock()
        {
            thread.look_let_go(ask.request);
        }
    }
}

impl Shared {}

/// `text` said by the route's voice into one clip, at most
/// `DOWN_LINE_MOST_SAMPLES`; empty if the voice failed.
async fn render_line(services: &Arc<dyn Services>, text: &str) -> Vec<i16> {
    clip_of(services.speak(text.to_owned())).await
}

/// A voice's packets in one clip, at most `DOWN_LINE_MOST_SAMPLES`; empty
/// if the voice failed.
async fn clip_of(
    speech: futures_util::stream::BoxStream<'static, net::Result<Vec<i16>>>,
) -> Vec<i16> {
    clip_up_to(speech, DOWN_LINE_MOST_SAMPLES).await
}

/// [`clip_of`], at most `most` samples.
async fn clip_up_to(
    mut speech: futures_util::stream::BoxStream<'static, net::Result<Vec<i16>>>,
    most: usize,
) -> Vec<i16> {
    let mut clip = Vec::new();
    while let Some(packet) = speech.next().await {
        match packet {
            Ok(packet) => clip.extend(packet),
            Err(_) => return Vec::new(),
        }
        if clip.len() >= most {
            clip.truncate(most);
            break;
        }
    }
    clip
}

/// At most [`CUE_MOST_SAMPLES`], at half the reply's level (about -6 dB),
/// its end faded out.
fn soft(mut clip: Vec<i16>) -> Vec<i16> {
    clip.truncate(CUE_MOST_SAMPLES);
    for sample in &mut clip {
        *sample /= 2;
    }
    let len = clip.len();
    let fade = CUE_FADE_SAMPLES.min(len);
    for (index, sample) in clip[len - fade..].iter_mut().enumerate() {
        *sample = (i32::from(*sample) * (fade - index) as i32 / fade as i32) as i16;
    }
    clip
}

/// What a line's task is given while the line goes on: its sound, or that
/// it has gone quiet for a moment (`ProviderInput::Paused`,
/// `LAMP_SECOND_EARLY_FINALIZE`).
enum LinePart {
    Sound(Vec<i16>, u64),
    Pause,
}

struct Turn {
    request: u64,
    /// Open until the request's End; `None` after it.
    audio: Option<mpsc::Sender<LinePart>>,
    /// The End came marked as a short sound let through; set before the
    /// audio queue closes, read by the turn's task after.
    sound: Arc<AtomicBool>,
    /// When its first and last packets were read from the microphone.
    said: Arc<Mutex<(u64, u64)>>,
    /// What the coordinator marked it with, told beside its words.
    marks: Arc<Marks>,
    task: JoinHandle<()>,
    memory_scope: Option<crate::memory_scope::RequestScope>,
    /// `LAMP_NAME_WORDS`: the rule, told when this turn is over.
    name_rule: Option<Arc<name_ruler::Ruler>>,
}

/// Whether a request was judged in a busy room (`worker::Heeding`).
pub type Busy = Arc<dyn Fn(u64) -> bool + Send + Sync>;

#[cfg(test)]
const TEST_PENDING_VERDICT: &str = "test pending verdict";

/// Whether the lamp is asleep for the night, resting through sounds, now
/// (`expression/state` names [`RESTING_THROUGH_SOUNDS`]).
pub type NightRest = Arc<dyn Fn() -> bool + Send + Sync>;

/// What `expression/state` names while the night's sleep rests through
/// sounds (`lamp_expression::RESTING_THROUGH_SOUNDS`).
pub const RESTING_THROUGH_SOUNDS: &str = "resting_through_sounds";

/// Why a line is held near the end of the lamp's day ([`day_alone_held`]).
const DAY_NEAR_HELD: &str = "the lamp's day is nearly used, and the line reached it only as the conversation going on, surely from someone other than the one it was talking with: not sent only to be judged (LAMP_VOICE_DAY_SHED)";

/// Whether a line is held near the end of the lamp's day (#7664): the day
/// at or past `day_shed::NEAR`, and the line let out only as the
/// conversation going on, told [`worker::CONVERSATION_ALONE`], and surely
/// someone else's (`someone_elses`: another voice, or a face not the
/// caller's seen speaking it). The caller's own follow-up
/// ([`worker::FOLLOW_UP_NOTE`]), a line with nothing seen or heard to tell
/// the speakers apart (the owner whose face wasn't seen, the Reviewer-lead's
/// P2 on #7738) and a line with any other sign it was said to the lamp (no
/// note) are never held.
fn day_alone_held(level: crate::day_shed::Level, note: Option<&str>, someone_elses: bool) -> bool {
    level.sheds() && someone_elses && note == Some(worker::CONVERSATION_ALONE)
}

/// Why the answer to the lamp's name alone is held back in the night's
/// sleep ([`Engine::resting_through_sounds`]).
const NIGHT_REST_HELD: &str = "only the lamp's name, and the lamp asleep for the night: it stirs and is not woken by its own answer (LAMP_REST_THROUGH_SOUNDS)";

/// While resting for the night, the lamp only stirs at its name.
fn name_alone_held(shared: &Shared) -> Option<&'static str> {
    if shared.night_rest.as_ref().is_some_and(|night| night()) {
        Some(NIGHT_REST_HELD)
    } else {
        None
    }
}

/// Whether Expression's state says the night's sleep rests through sounds:
/// from Expression, not expired, valid, and naming
/// [`RESTING_THROUGH_SOUNDS`]. Anything else, as with no state at all, is
/// not, so the name alone is answered as by day.
pub fn rests_through_sounds(message: &lamp_bus::Message) -> bool {
    !message.expired
        && message.header.source == "expression"
        && message
            .parse::<lamp_msgs::ExpressionState>()
            .ok()
            .filter(|state| state.check().is_ok())
            .is_some_and(|state| {
                state
                    .behaviours
                    .iter()
                    .any(|name| name == RESTING_THROUGH_SOUNDS)
            })
}

/// What a spoken line is told beside its words from the coordinator's
/// marks, as the Live route tells them (#1712, item 4 of the first
/// builder's 20:15: the second worker dropped `Called`, and told none of
/// these). A written or reminded turn has none.
#[derive(Default)]
struct Marks {
    /// The privacy generation the line began under: a listener kept for it
    /// must be of the same one ([`Kept`]).
    privacy: u64,
    /// Begun over the lamp's audible answer, and not the first after a
    /// stop, which is told that instead, with `--cut-in-told`
    /// (`LAMP_CUT_IN_TOLD`, [`crate::cut_in_told::NOTE`]).
    cut_in: bool,
    /// Begun soon after the lamp's words finished playing (`Start`'s
    /// `follows_on`, follows on): told it may follow on from them
    /// ([`crate::follows_on::NOTE`]), unless its End marks a sound or it
    /// was judged in a busy room.
    follows_on: bool,
    /// Its End marked a short sound; the turn's [`Turn::sound`].
    sound: Arc<AtomicBool>,
    /// Only the lamp's name, its call's wait run out
    /// (`ProviderInput::Called`, [`crate::provider_worker::CALLED_NOTE`]).
    called: AtomicBool,
    /// Onboarding's sentence (#1803): its words are counted, never asked
    /// of the model nor kept ([`ProviderInput::CountOnly`]).
    count_only: AtomicBool,
    /// Begun while onboarding waits for a call (#3504): only the lamp's
    /// name supplies setup evidence ([`ProviderInput::StepCall`]).
    step_call: AtomicBool,
    setup_input: Mutex<Option<crate::provider_worker::SetupCapture>>,
    /// A cut-in's stop phrase, heard by the stop words while its commit
    /// waited for them ([`ProviderInput::StopWords`], #5076).
    stop_words: Mutex<Option<String>>,
    /// The line before it in this session and how long after that one's
    /// end this one began, when none of that one's words or sound began
    /// this one already ([`Engine::joining_cut_words`]). When its sound or
    /// words began with the line just before it (`folded`), that line's
    /// own, so a chain goes on across it.
    after_end: Option<(u64, Duration)>,
    /// Its words began with the line just before it.
    folded: bool,
    /// Begun during audible playback, excluding the waiting sound.
    over_the_lamps_voice: bool,
    /// When it began by the engine's clock, or, folded, when the line it
    /// began with did ([`LineTiming::began`]); none for a line not spoken.
    began: Option<Instant>,
    /// How long its sound began before its usual start by a soft start's
    /// lead (`Start`'s `soft_lead_us`, #4226): only while its window begins
    /// with its own first sound, and 0 once dated from an earlier name.
    soft_lead_us: AtomicU64,
}

/// What a line that was only the lamp's name is asked as when no words of
/// it came back: the name the coordinator heard, as Live's model hears it.
/// The attention judges such a line by these words too
/// (`attention::opens_with_the_name`, `LAMP_NAME_HEY_ONLY`).
pub(crate) const CALLED_WORDS: &str = "Lamp.";
/// Acknowledge a call without repeating a private offer or saying yes.
pub(crate) const CALL_ACK: &str = "I'm here.";

/// A line's words past a "hey" or "ok" before them, any case and
/// punctuation aside, an apostrophe kept in its word ("what's", "Lamp's")
/// (the former name wait).
fn past_a_greeting(text: &str) -> Vec<&str> {
    let mut words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '\u{2019}'))
        .filter(|word| !word.is_empty())
        .collect();
    if words.first().is_some_and(|first| {
        ["hey", "ok", "okay"]
            .iter()
            .any(|greeting| first.eq_ignore_ascii_case(greeting))
    }) {
        words.remove(0);
    }
    words
}

/// Whether a line's words are only the lamp's name
/// ([`net::key_terms::NAME`]), in any case and with any punctuation, with
/// "hey" or "ok" before it at most (the former name wait); or the
/// name alone as the owner's language writes it ("エイランク。", #4473).
fn name_alone(text: &str) -> bool {
    matches!(past_a_greeting(text)[..], [word] if word.eq_ignore_ascii_case(net::key_terms::NAME))
        || crate::attention::only_the_name_as_written(text, crate::language::at_start())
}

/// The lamp's name as speech-to-text wrote it for a played "Hey Lamp.",
/// "Hi Lamp." or "Hello Lamp." on lamp-9adf, build 20165, 13 Dec (#9784,
/// `LAMP_SHORT_LINE_TEXT`). Each was answered at once, and 5 of these
/// lines' replies landed on the question said after them: "Hello,
/// ma'am." (3), "Aram.", "Alam." (a 6th, "Hang on.", is a stop phrase and
/// stays one). Source: Alex's journal, B1-B3 of
/// `~/lamp-rows/seventh-9784/out-9adf-1213-201155-live`, its heard words in
/// `~/lamp-rows/seventh-9784/shorttext-alex-all.txt` (6 of 6 O1s). "Lam." is here too: a short line of it is not caught
/// as the name when no call's wait ended it ([`name_first`] needs "Lamp").
/// Never "lamb": "Lamb." answers "chicken or lamb?" (the Reviewer-lead's P2-1
/// on #10037).
const NAME_HEARD_AS: &[&str] = &["lam", "alam", "aram", "halan", "ma'am", "ma\u{2019}am"];

/// Whether a line is only the lamp's name as misheard ([`NAME_HEARD_AS`]),
/// after calling greetings at most ([`crate::attention::HEY_GREETINGS`]:
/// hey, hi, hello): "Hello, ma'am.", "Hey, Lam.", "Alam.". Never after
/// "ok", "okay" or "oh", said all day ("Okay, ma'am."), nor a line with
/// another word ("Thank you, ma'am.", "Lamb for dinner tonight?") nor a
/// question ("Ma'am?").
fn name_heard_as(text: &str) -> bool {
    if text.contains('?') {
        return false;
    }
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '\u{2019}'))
        .filter(|word| !word.is_empty())
        .collect();
    let is = |word: &&str, list: &[&str]| list.iter().any(|known| word.eq_ignore_ascii_case(known));
    let greetings = words
        .iter()
        .take_while(|word| is(word, crate::attention::HEY_GREETINGS))
        .count();
    matches!(&words[greetings..], [word] if is(word, NAME_HEARD_AS))
}

/// The most words of a line whose heard text `LAMP_SHORT_LINE_TEXT`
/// journals ([`short_line_text`]).
pub(crate) const SHORT_LINE_MOST_WORDS: usize = 3;

/// The most characters of that text journaled ([`short_line_text`]).
pub(crate) const SHORT_LINE_MOST_CHARS: usize = 80;

#[cfg(test)]
thread_local! {
    /// The heard words each `LAMP_SHORT_LINE_TEXT` journal line carried on
    /// this thread, for tests.
    pub(crate) static SHORT_LINES_JOURNALED: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A line's heard text to journal under `LAMP_SHORT_LINE_TEXT`: only for a
/// line of 1 to [`SHORT_LINE_MOST_WORDS`] words, trimmed and cut to
/// [`SHORT_LINE_MOST_CHARS`] characters; `None` for any longer line.
fn short_line_text(text: &str) -> Option<String> {
    let words = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '\u{2019}'))
        .filter(|word| !word.is_empty())
        .count();
    (1..=SHORT_LINE_MOST_WORDS)
        .contains(&words)
        .then(|| text.trim().chars().take(SHORT_LINE_MOST_CHARS).collect())
}

/// The most words a greeted name may have ([`greeted_name_alone`]).
const GREETED_NAME_MOST: usize = 4;

/// Whether a line's words are only the lamp's name after greetings the
/// attention passes over ([`crate::attention::GREETINGS`]) that include a
/// calling one ([`crate::attention::HEY_GREETINGS`]: "Hi Lamp.", "Hello,
/// Lamp.", "Oh hi Lamp", "Hey hey Lamp"), the name perhaps said twice
/// ("Hi Lamp, Lamp.") or heard as "Lamb" after it ("Hi Lamb."), at most
/// [`GREETED_NAME_MOST`] words, set off as a call
/// ([`crate::attention::begins_with_the_name`]); and [`name_alone`]
/// (`LAMP_NAME_ALONE_GREETED`, #9995). Never a line with any other word
/// ("Hi Lamp, what time is it?", "Hello there", "Lamp is broken"), nor a
/// bare "Lamb." or "Okay, lamb.": "ok", "okay" and "oh" are everyday words,
/// and "lamb" is food (#2191's "Lamb for dinner tonight?"; the
/// Reviewer-lead's P2-1 on #10037).
fn greeted_name_alone(text: &str) -> bool {
    if name_alone(text) {
        return true;
    }
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '\u{2019}'))
        .filter(|word| !word.is_empty())
        .collect();
    let is = |word: &&str, list: &[&str]| list.iter().any(|known| word.eq_ignore_ascii_case(known));
    let greetings = words
        .iter()
        .take_while(|word| is(word, crate::attention::GREETINGS))
        .count();
    let called = words[..greetings]
        .iter()
        .any(|word| is(word, crate::attention::HEY_GREETINGS));
    let names = &words[greetings..];
    words.len() <= GREETED_NAME_MOST
        && called
        && !names.is_empty()
        && names
            .iter()
            .all(|word| is(word, &[net::key_terms::NAME, "lamb"]))
        && crate::attention::begins_with_the_name(text)
}

/// Whether a line begins with the lamp's name, set off as a call at its
/// start ([`crate::attention::begins_with_the_name`]: "Lamp, …", "Hey Lamp
/// …"), however many words follow: such a line is never held as a short
/// sound (#4449: "Lamp, can you tell me", four words past the name, was;
/// since #7834 with any switch). Never the name later in a line ("Turn the
/// lamp off", a television's "…the lamp is…"), nor "Lamp is broken", where
/// it is not set off. Its own check: [`name_first`] and [`NAME_FIRST_MORE`],
/// the name's carry (the former name wait), stay as they are, and the
/// rule still judges the line as before (a repeat of the line before's end
/// stays no call, `LAMP_NAME_REPEAT_NOT_A_CALL`).
fn name_at_start(text: &str) -> bool {
    past_a_greeting(text)
        .first()
        .is_some_and(|first| first.eq_ignore_ascii_case(net::key_terms::NAME))
        && crate::attention::begins_with_the_name(text)
}

/// Whether a line is whole as it is, so never waits for the line after it
/// (the former name wait, El's P2 on the branch: "Lamp, stop."
/// waited 2.5 s): a stop or "never mind" ([`says_stop`], the stop words'
/// one list); a question past the name ("Lamp, what?"); or two words or
/// more past the name ending a sentence ("Lamp, lights off."). This route
/// has no turn-end verdict for its lines, and no verb list: a sentence's
/// end over two words is the simplest bound that keeps "Lamp. So",
/// "Lamp, can" and "Lamp. So." waiting.
fn whole_already(text: &str) -> bool {
    let past = past_a_greeting(text).len().saturating_sub(1);
    let end = text.trim_end();
    says_stop(text) || past >= 1 && end.ends_with('?') || past >= 2 && end.ends_with(['.', '!'])
}

impl Shared {
    /// `english`, a fixed line, in the owner's language
    /// (`language::FIXED_LINES`), English where none is chosen.
    fn fixed(&self, english: &'static str) -> &'static str {
        crate::language::fixed_in(self.language, english)
    }

    /// Whether `request` was judged in a busy room: by the rule's hook, or
    /// else by this process's room now, as the Live worker reads its own.
    fn busy(&self, request: u64) -> bool {
        match &self.busy {
            Some(busy) => busy(request),
            None => crate::room_told::room()
                .lock()
                .is_ok_and(|mut room| room.at(monotonic_us()) == crate::room_told::Room::Busy),
        }
    }
}
impl Drop for Turn {
    /// A turn given up stops its chat and speech at once.
    fn drop(&mut self) {
        self.memory_scope.take();
        self.task.abort();
        // `LAMP_NAME_WORDS`: a turn over, stopped or given up for the next
        // takes its second read with it. Nothing of its sound is sent after
        // (Reviewer-three's P2 on #9732).
        // A turn given up while its rule waited on its read has that rule
        // finished on its own (`Ruler::turn_dropped`, #9697).
        if let Some(rule) = &self.name_rule {
            rule.turn_dropped(self.request);
        }
    }
}

/// The second route's protocol state: at most one turn at a time.
pub struct Engine {
    shared: Arc<Shared>,
    output: mpsc::Receiver<ProviderOutput>,
    /// Events the engine itself says (`Started`, refusals); before any of
    /// the turn task's, so `Started` always precedes the turn's output.
    urgent: VecDeque<ProviderOutput>,
    turn: Option<Turn>,
    retired_through: u64,
    /// The request begun last, with its session.
    begun_last: Option<(u64, u64)>,
    /// `--sounds-checked`: a short sound is answered only when heard as a
    /// short word.
    sounds_checked: bool,
    /// `--cut-in-told` ([`Engine::telling_cut_ins`]).
    cut_in_told: bool,
    /// An answer's hand-on to memory is held until it is known how much of
    /// it was heard (`--said-as-heard`, [`crate::said_as_heard::HeldHandOn`]).
    holds_hand_on: bool,
    /// The eye a look reads, when the eyes keep a look file.
    look: Option<Look>,
    /// The same eye read for a look's turn sent on for its cut answer
    /// (`LAMP_LOOK_ANSWER_OUTLASTS`, [`Engine::looking_again`]).
    look_again: Option<LookWithin>,
    /// The look whose turn read the eye last (`Written`'s `look_of`) and
    /// when it first did, one slot for the last look only: that look's turn
    /// sent again for its cut answer reads its still within
    /// [`crate::sight::FULL_FRESH`] and the time since, whatever the route
    /// parked for it or let go (the re-review's P3 on #9896: a look asked by
    /// the words alone parks nothing). Cleared by a privacy close or a mute.
    look_read: Option<(u64, Instant)>,
    timing: Option<LineTiming>,
    /// A due reminder is said, not deferred ([`Engine::saying_reminders`]).
    reminders: bool,
    /// A plain one as a fixed line ([`Engine::saying_reminders_fixed`]).
    reminders_fixed: bool,
    /// The room kept on this route when it is the lamp's only voice
    /// ([`Engine::keeping_room`]): told on the bus and kept in its file.
    room_tick: Option<Box<dyn FnMut(u64) + Send>>,
    memory: Option<(lamp_turn_owner::BootId, Arc<crate::memory_scope::FaceCache>)>,
    memory_camera_allowed: bool,
    memory_camera_generation: Option<u64>,
    /// The last request admitted as a line the lamp began itself in the
    /// owner's scope (`LAMP_LAMP_LINES_OWNER`, #9373).
    lamp_line: Option<u64>,
    /// The camera's and the microphone's permission and generation last
    /// installed, and what is told when they change
    /// ([`Engine::forgetting_on_privacy`]).
    privacy: Option<(bool, u64, bool, u64)>,
    on_privacy: Option<Box<dyn FnMut() + Send>>,
    /// The count of voice makes under way in this process, forwarded as
    /// it changes (`ProviderOutput::MakesUnderWay`, #7418); none with the
    /// make's one run path off ([`Engine::telling_makes_under_way`]).
    makes_under_way: Option<tokio::sync::watch::Receiver<u32>>,
}

/// The busy room as this route hears it, in this process's one room
/// (`crate::room_told::room`), as the Live worker keeps its own: a line
/// heard and ended, the rule's verdict, the lamp speaking, doing something
/// or leaving a line unanswered. Read only when this route is the lamp's
/// only voice (`worker::Heeding::as_the_only_voice`); with Gemini's worker
/// beside it, the room is that worker's, read from the bus.
fn room(change: impl FnOnce(&mut crate::room_told::RoomTold)) {
    if let Ok(mut room) = crate::room_told::room().lock() {
        change(&mut room);
    }
}

impl Engine {
    /// `system` is asked for the system message at the start of each
    /// turn's chat (character, memory note and conversation so far).
    pub fn new(
        services: Arc<dyn Services>,
        system: impl Fn() -> Told + Send + Sync + 'static,
        tools: ToolRunner,
    ) -> Self {
        Self::with_clock(services, Arc::new(system), tools, Arc::new(Instant::now))
    }

    pub fn with_clock(
        services: Arc<dyn Services>,
        system: System,
        tools: ToolRunner,
        clock: Clock,
    ) -> Self {
        crate::consent::begin_worker();
        let (out, output) = mpsc::channel(OUTPUT_QUEUE);
        Self {
            shared: Arc::new(Shared {
                estimates: Default::default(),
                // Every chat the engine asks, by any of the services' ways,
                // goes through [`LettingGo`].
                services: Arc::new(LettingGo(services)),
                tools,
                scoped_tools: None,
                state_bus: None,
                requested_audio: None,
                system,
                after_forget_instruction: crate::language::instruction(
                    crate::config::CHAT_INSTRUCTION.to_owned(),
                    crate::language::at_start(),
                ),
                scoped_system: None,
                lease_system: None,
                clock,
                answered_at: Mutex::new(None),
                said_until_us: AtomicU64::new(0),
                said: Mutex::new((0, Vec::new(), crate::not_speech::CallsLeftOut::new())),
                sequence: AtomicU64::new(0),
                out,
                heed: None,
                opened: None,
                verdicts: None,
                decisions: None,
                exchanges: None,
                hosted: Mutex::new(None),
                ask_again: None,
                misheard_at_us: Mutex::new(None),
                said_once: false,
                declines_in_words: false,
                declines_silent: false,
                speech_tags: None,
                say_at_once: false,
                make_opening_ahead: false,
                desk_noticing: None,
                no_words_again: false,
                cut_ask_answered: false,
                declined_in_place: Mutex::new(None),
                split_before: Mutex::new(None),
                cut_told_apart: Mutex::new(None),
                measure_stages: false,
                hearing: None,
                line_heard: None,
                line_voiced: None,
                words_back: None,
                asked: None,
                sound_carries: None,
                simple_call: false,
                cues: None,
                down: None,
                limit_local: false,
                language: crate::language::at_start(),
                task_stops: false,
                prompt_log: false,
                begun_over: Mutex::default(),
                private_now: AtomicBool::new(true),
                setup_authority: Mutex::new(None),
                fixed_clips: Arc::default(),
                announce: true,
                heard_last: Mutex::new(None),
                lamp_said: Mutex::new((0, String::new())),
                stop_untold: Mutex::new(None),
                cut_to_a_person: false,
                staff: None,
                place: None,
                linked: None,
                records: None,
                remembered: None,
                event_turn: None,
                event_withheld: None,
                note_ahead: None,
                name_note: None,
                conversation_alone: None,
                after_news: None,
                someone_elses: None,
                skill_asks: None,
                #[cfg(test)]
                their_ask_journal: None,
                busy: None,
                round_one_held: None,
                named_to_a_face: None,
                call_note: None,
                name_fired: None,
                task_waiting: None,
                task_declined: None,
                task_yes: None,
                open_work: None,
                spelled_name: None,
                air: None,
                air_said: None,
                did: None,
                hold: None,
                said_hold: None,
                policy: None,
                words_heard: None,
                look_by_call: false,
                look_before_words: false,
                look_says_at_once: false,
                look_said_at_once: Mutex::new(None),
                look_turn_at_once: Mutex::new(None),
                skill_look: None,
                search_pushed: None,
                prepare: false,
                note_tools: false,
                #[cfg(test)]
                tools_journal: None,
                keep_listener: false,
                pause_join: false,
                pause_kept: Mutex::new(None),
                pause_cut: Mutex::new(None),
                night_rest: None,
                name_alone_greeted: false,
                short_line_text: false,
                name_rule: None,
                wordless_by_own_words: false,
                name_in_line: None,
                care: None,
                spare: Mutex::new(None),
                sent_write: Mutex::new(Vec::new()),
                write_sent_in: Mutex::new(None),
                spares: AtomicU64::new(0),
                send_attempts: AtomicU64::new(0),
                carried_attempts: Mutex::new(std::collections::VecDeque::new()),
                warmed: Mutex::new(None),
                begun: Mutex::new(None),
                wait_sound_only: Mutex::new(None),
                look_note: Mutex::new(None),
                look_asked: Mutex::new(None),
                look_parked: Mutex::new(None),
                look_outlasts: false,
                carry_still: None,
                look_held: Mutex::new(None),
                look_carrying: Mutex::new(None),
                look_put_back_owed: Mutex::new(None),
                look_outcomes: Mutex::new(VecDeque::new()),
                look_note_set: AtomicU64::new(0),
                look_parked_note: AtomicU64::new(0),
                look_answering: Mutex::new(None),
                look_answer_parked: Mutex::new(None),
                look_answer_outlasts: false,
                look_told: false,
                look_kept: false,
                in_flight: Mutex::new(None),
                send_content_epoch: Arc::new(AtomicU64::new(0)),
                answered_request: Mutex::new(None),
                cut: Mutex::new(None),
                let_out: Mutex::new(VecDeque::new()),
                held_last: Mutex::new(None),
                asked_last: Mutex::new(None),
                same_speaker: None,
                unsay_joined: None,
                first_words: None,
                first_at_mark: true,
                speaking: None,
                held_forget: Mutex::new(HeldForgets::default()),
                held_save: Mutex::new(None),
                photo_asked_at: Mutex::new(None),
                saved_by_hold: Mutex::new(None),
                face_kept_at: Mutex::new(None),
                rename_yes: false,
                held_rename: Mutex::new(held_rename::HeldRenames::default()),
                name_learn_fix: false,
                cut_window: None,
                said_window: None,
                setup_open: None,
                face_no_ask: false,
                forget_sight: None,
                forget_target: None,

                remember_speaker: false,
                enrollment_sight: None,
                scope_seen: false,
                carries: None,
                skill_yes_carry: false,
                session_person: None,
                carried_saves: false,
                carried_memory: false,
                services_sight: false,
                past_silent: None,
                one_face: None,
                one_face_reads: false,
                name_one_face: false,
                keeps_calls: None,
            }),
            output,
            urgent: VecDeque::new(),
            turn: None,
            retired_through: 0,
            begun_last: None,
            sounds_checked: false,
            cut_in_told: false,
            holds_hand_on: false,
            look: None,
            look_again: None,
            look_read: None,
            timing: None,
            reminders: false,
            reminders_fixed: false,
            room_tick: None,
            memory: None,
            memory_camera_allowed: false,
            memory_camera_generation: None,
            lamp_line: None,
            privacy: None,
            on_privacy: None,
            makes_under_way: None,
        }
    }

    /// Static configured instructions used after an admitted memory forget.
    /// They must contain no injected name, recalled memory, or conversation.
    pub(crate) fn with_after_forget_instruction(mut self, instruction: String) -> Self {
        Arc::get_mut(&mut self.shared)
            .expect("configure before the engine runs")
            .after_forget_instruction = instruction;
        self
    }

    /// `forget` is told each time the camera or the microphone is closed or
    /// opened, or its privacy generation changes (a close and reopen
    /// coalesced), as the worker installs each authority: what was seen
    /// before goes then (#2305's review). Before any turn only.
    pub fn forgetting_on_privacy(mut self, forget: Box<dyn FnMut() + Send>) -> Self {
        self.on_privacy = Some(forget);
        self
    }

    /// The camera's and the microphone's permission and generation from an
    /// installed authority; a change from the last tells
    /// [`Self::forgetting_on_privacy`]'s hook.
    pub(crate) fn privacy(&mut self, now: (bool, u64, bool, u64)) {
        // The camera or the microphone not allowed: the privacy switch
        // closed, or a mute (`LAMP_CUT_IN_PROMPT_LOG` stays silent).
        self.shared
            .private_now
            .store(!(now.0 && now.2), Ordering::SeqCst);
        // Lamp private: no app's live line outlasts it (`LAMP_APP_MEMORY`),
        // and the bus writer sets none while it is.
        crate::app_context::set_private(!(now.0 && now.2));
        if !(now.0 && now.2) {
            crate::app_context::clear_all();
        }
        // A look asked and not begun is dropped by a privacy close or a
        // mute: its asking exchange is kept at once, as it stands (Twelve's
        // P2 on #8019).
        if !(now.0 && now.2) {
            self.let_go_look(u64::MAX, "a privacy close or a mute");
            // Nor does a look's still outlast it: a look sent on after it
            // reads as any look does (`LAMP_LOOK_ANSWER_OUTLASTS`; the
            // re-review's P3 on #9896). Not at a stop, which also comes as
            // the wordless line that cut the look's answer ends.
            self.look_read = None;
        }
        // `LAMP_NAME_WORDS`: a privacy close, a mute, or any change of the
        // permission or its generation ends every second read at once, and
        // while either is not allowed no sound is kept for one.
        if let Some(rule) = &self.shared.name_rule {
            rule.privacy(
                !(now.0 && now.2),
                self.privacy.is_some_and(|was| was != now),
            );
        }
        if self.privacy.replace(now).is_some_and(|was| was != now) {
            if let Ok(mut proof) = self.shared.setup_authority.lock() {
                *proof = None;
            }
            if crate::onboarding::walk_v2::on() {
                crate::onboarding::walk_v2::clear_confirmation();
            }
            // A write read back and waiting for its send goes too
            // (Thirteen's P2 on #5968).
            crate::services::forget_waiting();
            // And a keep or forget held for their yes, the one-face forget
            // question among them: a yes after the switch answers nothing
            // in code (the person's ruling on #8215).
            if let Ok(mut hold) = self.shared.held_forget.lock()
                && let Some(held) = hold.held.take()
            {
                eprintln!(
                    "lamp-voice second: dropped a held forget ({}, held in request {}): the privacy switch changed; it is kept",
                    held.call.name, held.request
                );
            }
            // Words cut short a split line was told are not told across a
            // privacy close or a mute (Heron's P3 on #7990).
            if let Ok(mut split) = self.shared.split_before.lock() {
                *split = None;
            }
            if self.shared.remember_speaker {
                crate::remember_speaker::forget();
                if let Some(eyes) = &self.shared.enrollment_sight {
                    eyes.forget();
                }
            }
            if let Some(forget) = self.on_privacy.as_mut() {
                forget();
            }
            if let Some(ahead) = &self.shared.note_ahead {
                (ahead.forget)();
            }
        }
    }

    /// Bind tools to the observation at admission, independent of later face changes.
    pub fn with_memory_scope(
        mut self,
        boot: lamp_turn_owner::BootId,
        cache: Arc<crate::memory_scope::FaceCache>,
        runner: ScopedToolRunner,
        system: Option<ScopedSystem>,
    ) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.scoped_tools = Some(runner);
        shared.scoped_system = system;
        self.memory = Some((boot, cache));
        self
    }

    /// Without scoped context, a turn is still told for the person counted
    /// at the lamp, but through `system`, which reads the line's own lease
    /// for the typed name alone (#2602, the reviewer's P2 on #3050): the
    /// counted person stays the owner's for 30 s after they go.
    pub fn reading_the_lease_for_the_name(mut self, system: Option<ScopedSystem>) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.lease_system = system;
        self
    }

    fn memory_camera(&mut self, allowed: bool, generation: u64) {
        let changed = self
            .memory_camera_generation
            .is_some_and(|old| old != generation);
        self.memory_camera_generation = Some(generation);
        if (self.memory_camera_allowed != allowed || changed)
            && let Some((_, cache)) = &self.memory
        {
            cache.invalidate();
        }
        self.memory_camera_allowed = allowed;
        if (!allowed || changed)
            && let Some(scope) = self
                .turn
                .as_ref()
                .and_then(|turn| turn.memory_scope.as_ref())
            && scope
                .lease()
                .scope()
                .is_some_and(|scope| scope.person().is_some())
        {
            scope.revoke();
        }
    }

    /// Whether turns are told and kept for their admitted memory scope
    /// (a [`ScopedSystem`] given to [`Self::with_memory_scope`]).
    pub(crate) fn scopes_context(&self) -> bool {
        self.shared.scoped_system.is_some()
    }

    /// The current request's turn ended: if the lamp spoke its answer (its
    /// own first audio went, not an announcement's or a cue's), its known
    /// person is the one the lamp is talking with now, for the face cache's
    /// held gap (the short face hold). A line left unclear, judged not for
    /// the lamp, held or given up marks no one (the reviewers' P2 and P3 on
    /// #2265), nor does a request of no words left unanswered (a sound):
    /// the gap runs on from the answer before it. Called at the
    /// turn's end, so the gap is measured from the end of the answer.
    pub(crate) fn memory_answered(&self, request: u64, at: Instant) {
        let spoken = self
            .shared
            .answered_request
            .lock()
            .is_ok_and(|last| *last == Some(request));
        // A line the lamp began itself in the owner's scope (#9373) is no
        // one talking with it: it holds no one through a gap.
        if spoken
            && self.lamp_line != Some(request)
            && let (Some((_, cache)), Some(turn)) = (&self.memory, self.turn.as_ref())
            && turn.request == request
            && let Some(lease) = turn.memory_scope.as_ref().map(|scope| scope.lease())
            && let Some(scope) = lease.scope()
        {
            cache.answered(scope, at);
        }
        // `LAMP_SESSION_PERSON`: the session's quiet runs from the lamp's
        // last answer in it.
        if spoken && let Some(session) = &self.shared.session_person {
            session.answered(at);
        }
    }

    /// Authority of the current admitted request, including its immutable scope.
    pub(crate) fn memory_lease(&self) -> Option<crate::memory_scope::ScopeLease> {
        self.turn
            .as_ref()?
            .memory_scope
            .as_ref()
            .map(|scope| scope.lease())
    }

    /// A request scope for `request` in `scope`, as [`Self::memory_scope`]
    /// admits one; `None` without a memory.
    fn scope_of(
        &self,
        request: u64,
        session: u64,
        scope: crate::memory_scope::ScopeSnapshot,
    ) -> Option<crate::memory_scope::RequestScope> {
        self.memory.as_ref().map(|(worker, _)| {
            crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: *worker,
                    session,
                    request,
                },
                scope,
            )
        })
    }

    /// A look asked by a request up to `through` and not begun is dropped
    /// (`why`): its asking exchange no longer waits for the look's words and
    /// is kept at once, as it stands (Twelve's P2 on #8019).
    fn let_go_look(&self, through: u64, why: &str) {
        // A put-back owed is never told after a privacy close or a mute: the
        // coordinator lets its own look go on it (the review's P3 on #9756).
        self.shared.take_put_back_owed(through);
        // One a line carries now goes too, never put back (the re-review's
        // P2 on #9756).
        self.shared.let_go_carried(
            |carried| carried.line <= through || carried.ask.request <= through,
            why,
        );
        // A look turn's own ask is let go with it, and what a cut one parked
        // (`LAMP_LOOK_ANSWER_OUTLASTS`), its note too though it parked no
        // ask.
        if let Ok(mut answering) = self.shared.look_answering.lock() {
            answering.take_if(|answering| answering.request <= through);
        }
        if let Some(parked) = self
            .shared
            .look_answer_parked
            .lock()
            .ok()
            .and_then(|mut parked| parked.take_if(|parked| parked.request <= through))
        {
            self.let_go_parked_answer(parked);
        }
        if let Some((parked, _)) = self
            .shared
            .look_parked
            .lock()
            .ok()
            .and_then(|mut parked| parked.take_if(|(ask, _)| ask.request <= through))
            && let Ok(mut thread) = crate::thread::THREAD.lock()
        {
            self.let_go_parked_note();
            thread.look_let_go(parked.request);
        }
        let Some(ask) = self
            .shared
            .look_asked
            .lock()
            .ok()
            .and_then(|mut asked| asked.take_if(|ask| ask.request <= through))
        else {
            return;
        };
        let waited = crate::thread::THREAD.lock().is_ok_and(|mut thread| {
            let waited = thread.waits_for_look(ask.request);
            thread.look_let_go(ask.request);
            waited
        });
        eprintln!(
            "lamp-voice second: request {}: its look was dropped ({why}): its exchange is kept as it stands",
            ask.request
        );
        if waited {
            crate::remember::finished(ask.request);
        }
    }

    /// `LAMP_LOOK_SAYS_AT_ONCE`: whether a look turn in `session` going on
    /// from the look `asker` asked (its ask taken, or the look the coordinator
    /// names; `None` when neither is known) follows the line that said the
    /// look's phrase at once: only that line's look, never a later one's.
    fn look_turn_at_once(&self, session: u64, asker: Option<u64>) -> bool {
        self.shared.look_says_at_once
            && self.shared.look_said_at_once.lock().is_ok_and(|said| {
                said.is_some_and(|(of, line)| {
                    of == session && asker.is_none_or(|asker| asker == line)
                })
            })
    }

    /// A parked look (`LAMP_LOOK_OUTLASTS_WORDLESS`) for the look turn
    /// `request`, while it is fresh ([`PARKED_ASK_KEPT`]): only the look that
    /// turn goes on (`look_of`, the turn that asked it), never another
    /// look's ask (the re-review's P3 on #9756). `None`, and the parked ask
    /// left, for any other look.
    fn take_parked_look(
        &self,
        request: u64,
        look_of: Option<u64>,
    ) -> Option<crate::look_told::LookAsk> {
        let (ask, since) = self
            .shared
            .look_parked
            .lock()
            .ok()?
            .take_if(|(ask, _)| Some(ask.request) == look_of)?;
        if since.elapsed() > PARKED_ASK_KEPT {
            self.let_go_parked_note();
            if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(ask.request);
            }
            return None;
        }
        // Its note, if any, is the look turn's now, taken as any look's is.
        self.shared.look_parked_note.store(0, Ordering::SeqCst);
        eprintln!(
            "lamp-voice second: request {request}: the look parked from request {} goes on, the lines that parked it having played nothing (LAMP_LOOK_OUTLASTS_WORDLESS)",
            ask.request
        );
        Some(ask)
    }

    /// A parked look older than [`PARKED_ASK_KEPT`] is let go, its asking
    /// exchange kept as it stands.
    fn let_go_stale_parked_look(&self) {
        // What a cut look turn parked, once no look turn can come for it
        // (`LAMP_LOOK_ANSWER_OUTLASTS`): its ask and its note.
        if let Some(parked) = self
            .shared
            .look_answer_parked
            .lock()
            .ok()
            .and_then(|mut parked| parked.take_if(|parked| parked.stale()))
        {
            eprintln!(
                "lamp-voice second: request {}: what its cut look turn parked was let go: no look turn came for it (LAMP_LOOK_ANSWER_OUTLASTS)",
                parked.request
            );
            self.let_go_parked_answer(parked);
        }
        if let Some((ask, _)) =
            self.shared.look_parked.lock().ok().and_then(|mut parked| {
                parked.take_if(|(_, since)| since.elapsed() > PARKED_ASK_KEPT)
            })
        {
            eprintln!(
                "lamp-voice second: request {}: its parked look was let go: no look turn came for it (LAMP_LOOK_OUTLASTS_WORDLESS)",
                ask.request
            );
            self.let_go_parked_note();
            if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(ask.request);
            }
        }
    }

    /// The note for a parked look's picture, let go with it
    /// ([`Shared::let_go_parked_note`]).
    fn let_go_parked_note(&self) {
        self.shared.let_go_parked_note();
    }

    /// What a cut look turn parked, let go (`LAMP_LOOK_ANSWER_OUTLASTS`):
    /// its ask, if [`Shared::look_parked`] still holds it, its asking
    /// exchange kept as it stands, and its note, only that one.
    fn let_go_parked_answer(&self, parked: AnswerParked) {
        let ask = parked.ask.and_then(|request| {
            self.shared
                .look_parked
                .lock()
                .ok()
                .and_then(|mut kept| kept.take_if(|(ask, _)| ask.request == request))
        });
        self.let_go_parked_note();
        if let Some((ask, _)) = ask
            && let Ok(mut thread) = crate::thread::THREAD.lock()
        {
            thread.look_let_go(ask.request);
        }
    }

    /// The look turn `request` goes on from what a cut look turn parked
    /// (`LAMP_LOOK_ANSWER_OUTLASTS`), only when it is that same look's turn
    /// sent again (`look_of`, the turn that asked the look, as the
    /// coordinator names it) and while it is fresh ([`AnswerParked::stale`]):
    /// when that look's answer was first cut, kept with this turn so the
    /// limit counts from it. The parked note is this turn's now, taken as
    /// any look's note is; the parked ask is taken by [`Self::look_turn`].
    /// Any other look's turn lets them go: the coordinator sends the cut
    /// look on only as its own look's turn, so a look by the words alone
    /// after a cut answer that played never takes its question (the
    /// re-review's P2 on #9896).
    fn take_parked_answer(&self, request: u64, look_of: Option<u64>) -> Option<Instant> {
        let parked = self.shared.look_answer_parked.lock().ok()?.take()?;
        let why = if look_of != Some(parked.look) {
            Some("this turn is another look's")
        } else if parked.stale() {
            Some("it was parked too long ago")
        } else {
            None
        };
        if let Some(why) = why {
            eprintln!(
                "lamp-voice second: request {request}: what request {}'s cut look turn parked was let go: {why} (LAMP_LOOK_ANSWER_OUTLASTS)",
                parked.request
            );
            self.let_go_parked_answer(parked);
            return None;
        }
        self.shared.look_parked_note.store(0, Ordering::SeqCst);
        eprintln!(
            "lamp-voice second: request {request}: the look turn goes on from what request {}'s cut look turn parked (LAMP_LOOK_ANSWER_OUTLASTS)",
            parked.request
        );
        Some(parked.first_cut)
    }

    /// The route's own look asked in a spoken turn, taken for `session`'s
    /// look turn `request` (`look`): what the model wrote with it, and the
    /// asker's scope as it was asked, carried in the ask itself (the look
    /// request's authority retires the asking turn first, Twelve's P1 on
    /// #8019). Who is at the lamp is read again now (the memory owner's
    /// ruling on #8019, privacy first): the asker's scope holds only while
    /// they are still the one seen, or no face is in view and their gap
    /// holds them, with no other face, known or not, in the eyes' looks
    /// ([`asker_still_alone`]); anyone else in view, a privacy change, or
    /// the camera not allowed, and the look and its hits are the room's.
    /// Any other turn lets it go.
    fn look_turn(
        &mut self,
        request: u64,
        session: u64,
        look: bool,
        look_of: Option<u64>,
    ) -> Option<LookTurn> {
        if !look {
            return None;
        }
        let ask = self
            .shared
            .look_asked
            .lock()
            .ok()
            .and_then(|mut asked| asked.take())
            .or_else(|| self.take_parked_look(request, look_of))?;
        if ask.session != session {
            if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(ask.request);
            }
            return None;
        }
        let room = crate::memory_scope::ScopeSnapshot::room;
        let (scope, hits, held) = match &ask.asker {
            // No memory scope: the look's own lines read as before.
            None => (room(), None, false),
            Some(asker) => {
                let now = Instant::now();
                let seen_now = match &self.memory {
                    Some((_, cache)) if self.memory_camera_allowed => cache.snapshot(now),
                    _ => room(),
                };
                let eyes = self.shared.speaking.as_ref().map(|(eyes, known)| {
                    let face = eyes.known_with_boot(known).map(|(_, face)| face);
                    (eyes.clone(), face)
                });
                let from = now
                    .checked_sub(crate::speaking_faces::IN_VIEW_BEFORE)
                    .unwrap_or(now);
                let alone = asker_still_alone(
                    &asker.kept,
                    &seen_now,
                    eyes.as_ref()
                        .map(|(eyes, face)| (eyes.as_ref(), face.as_deref())),
                    from,
                    now,
                ) || look_in_session(
                    self.shared.session_person.as_deref(),
                    &asker.kept,
                    (self.shared.clock)(),
                );
                if !alone {
                    eprintln!(
                        "lamp-voice second: request {request}: the asker is not the one alone at the lamp as the look begins: the look and its hits are the room's"
                    );
                }
                let scope = if alone { asker.kept.clone() } else { room() };
                let hits = match &asker.hits {
                    Some(_) if !alone => Some(room()),
                    hits => hits.clone(),
                };
                (scope, hits, asker.held)
            }
        };
        let kept = self.shared.look_kept.then(|| scope.clone());
        // Its words go on in the asking exchange only while it is the
        // asker's (`thread::Thread::look_turn`).
        let theirs = ask
            .asker
            .as_ref()
            .is_none_or(|asker| asker.kept.person() == scope.person());
        if let Ok(mut thread) = crate::thread::THREAD.lock() {
            if kept.is_some() && theirs {
                thread.look_turn(request, ask.request);
            } else {
                thread.look_let_go(ask.request);
            }
        }
        Some(LookTurn {
            told: self.shared.look_told,
            ask,
            kept,
            hits,
            held,
        })
    }

    /// Carry only the exact long make's original spoken scope into its own
    /// whole-news turn. Presence confirms continuity; it does not identify a
    /// new speaker or widen a room request. Unknown continuity stays Room.
    fn long_make_scope(
        &self,
        request: u64,
        session: u64,
    ) -> Option<crate::memory_scope::RequestScope> {
        let asker = crate::tools::walk_runtime::news_asker(request)?;
        let now = Instant::now();
        let seen_now = match &self.memory {
            Some((_, cache)) if self.memory_camera_allowed => cache.snapshot(now),
            _ => crate::memory_scope::ScopeSnapshot::room(),
        };
        let eyes = self.shared.speaking.as_ref().map(|(eyes, known)| {
            let face = eyes.known_with_boot(known).map(|(_, face)| face);
            (eyes.clone(), face)
        });
        let from = now
            .checked_sub(crate::speaking_faces::IN_VIEW_BEFORE)
            .unwrap_or(now);
        let continuous = asker_still_alone(
            &asker,
            &seen_now,
            eyes.as_ref()
                .map(|(eyes, face)| (eyes.as_ref(), face.as_deref())),
            from,
            now,
        ) || look_in_session(
            self.shared.session_person.as_deref(),
            &asker,
            (self.shared.clock)(),
        );
        continuous
            .then(|| self.scope_of(request, session, asker))
            .flatten()
    }

    /// The owner's memory id for a line the lamp begins itself
    /// ([`crate::lamp_lines_owner::of`], `LAMP_LAMP_LINES_OWNER`, #9373),
    /// only with the camera allowed to memory, as a face's scope is: `None`,
    /// the room's as before, otherwise. The thread's note of a written turn
    /// asks the same (`worker::keep_written`), so it goes with its answer.
    pub(crate) fn lamp_line_owner(&self, input: &ProviderInput) -> Option<String> {
        if !self.memory_camera_allowed {
            return None;
        }
        crate::lamp_lines_owner::of(input)
    }

    /// The memory scope a turn is admitted with: a heard line's from the
    /// face cache; an unheard one's the room's, or `lamp_line`'s (the
    /// owner's memory id, [`Self::lamp_line_owner`]) as a sticky scope.
    fn memory_scope(
        &self,
        request: u64,
        session: u64,
        heard: bool,
        lamp_line: Option<&str>,
    ) -> Option<crate::memory_scope::RequestScope> {
        self.memory.as_ref().map(|(worker, cache)| {
            // A heard line with the camera allowed, its turn told and kept
            // by its own scope (as every turn is on a lamp): admitted as
            // the room's, its keeper is decided at its end (#2807,
            // `ScopeLease::face_at_end`), armed only if the face cache was
            // cold at its start or went cold before its end plus
            // `KEEPER_WAIT` (after a restart, a privacy change, a face
            // remembered or a known-file change, for up to `COLD_FOR` with
            // no face named), and if only during the line, only for a face
            // the eyes saw in view as it began; a warm cache with no change
            // through the line arms nothing (El's P2 on #3108).
            let late = heard && self.memory_camera_allowed && self.scopes_context();
            let scope = if heard && self.memory_camera_allowed {
                let now = std::time::Instant::now();
                let scope = cache.snapshot(now);
                // With the short face hold, why the line is or isn't
                // held: counts and ms only (c0a4's run on #2449).
                if let Some(told) = cache.gap_told(now) {
                    let whose = match (scope.held(), scope.person()) {
                        (true, _) => "held by a gap",
                        (false, Some(_)) => "a known face's",
                        (false, None) => "the room's",
                    };
                    eprintln!("lamp-voice second: request {request}: memory scope {whose}: {told}");
                }
                // Why a heard line is the room's when the eyes' snapshot is
                // empty, whatever the switches (the sticky plan's T0): a
                // reason, ms and counts, never a name.
                if let Some(told) = cache.room_told(now) {
                    eprintln!(
                        "lamp-voice second: request {request}: memory scope the room's: {told}"
                    );
                }
                // A line held only by a gap is never journalled, whether or
                // not its exchange is filed by its scope (as every turn is on
                // a lamp): kept out as it is admitted,
                // before any of its words or its end (the reviewer's P2 on
                // #2616).
                if scope.held() {
                    crate::remember::held_by_gap(request);
                }
                scope
            } else if let Some(owner) = lamp_line {
                eprintln!(
                    "lamp-voice second: request {request}: the lamp's own line, kept in the owner's scope (LAMP_LAMP_LINES_OWNER)"
                );
                crate::memory_scope::ScopeSnapshot::lamp_line_of(owner)
            } else {
                crate::memory_scope::ScopeSnapshot::room()
            };
            let key = crate::memory_scope::RequestKey {
                worker: *worker,
                session,
                request,
            };
            // A guest line (#8639, `LAMP_MEMORY_GUEST_MARKED`) is judged
            // only at the line's end, when the eyes saw who spoke it
            // ([`guest_seen`], the memory owner's call of 30 Nov): none at
            // admission, and none left from an earlier line of this id.
            crate::remember::guest::mark_line(request, false);
            if late {
                crate::memory_scope::RequestScope::looking_later(key, scope, cache.clone())
            } else {
                crate::memory_scope::RequestScope::new(key, scope)
            }
        })
    }

    /// A line any face other than the known person's was seen speaking
    /// through is told and kept as the room's (`LAMP_SECOND_SPEAKING_FACE=on`,
    /// [`crate::speaking_faces`]): `known` is the eyes' known file, with its
    /// face beside it. Only after [`Self::with_memory_scope`] with a scoped
    /// builder, as every lamp's is; refused otherwise (a test's).
    pub fn seeing_who_speaks(
        mut self,
        eyes: Arc<crate::speaking_faces::SpeakingFaces>,
        known: std::path::PathBuf,
    ) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        // Without a scoped builder a turn is told and filed for the sticky
        // person, whatever its lease says, so a narrowed line would still
        // carry their memory and history (Second on #2008): refused.
        if shared.scoped_system.is_none() {
            eprintln!(
                "lamp-voice second: seeing who speaks is not on: it needs each turn told by its own scope"
            );
            return self;
        }
        shared.speaking = Some((eyes, known));
        self
    }

    /// A line is in a known person's scope only when their own face was
    /// seen speaking it, else the room's, at its admission and for a late
    /// look's keeper alike (`LAMP_PERSON_SCOPE_SEEN=on`,
    /// `speaking_faces::not_theirs`). Without [`Self::seeing_who_speaks`]
    /// (its reader never started) no face is seen: every line the room's.
    pub fn scoping_by_sight(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.scope_seen = on;
        self
    }

    /// With [`Self::scoping_by_sight`], a known person's line narrowed to the
    /// room is also named for its reply when no face was seen speaking it,
    /// not carried, their own known face the one face in view through it
    /// (`SpeakingFaces::one_face_in_view`, the mouth not read) and no other
    /// voice heard by the one-face rule (`LAMP_SECOND_NAME_ONE_FACE=on`,
    /// the memory owner's call of 5 Nov, `speaking_faces::named_one_face`).
    /// Only `ScopeLease::named_for_reply` reads it: scope, memory, keeps,
    /// forgets and yes stay the room's. Off, only
    /// `speaking_faces::named_alone` names such a line, as before.
    pub fn naming_by_one_face(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.name_one_face = on;
        self
    }

    /// With [`Self::scoping_by_sight`], a known person's line no face was
    /// seen speaking is carried as their conversation's (#4339,
    /// `LAMP_CONVERSATION_CARRIES=on`, `ScopeLease::carry_conversation`)
    /// when it goes on from their last exchange within the conversation's
    /// 45 s, and the eyes, seeing through it, saw no other face: told from
    /// that conversation as it stood, never from memory's reads, keeps,
    /// forgets or a yes. Any other face, another known face seen speaking
    /// it, a quiet past 45 s, or no look through it, and it is the room's
    /// as before.
    pub fn carrying_conversations(self, on: bool) -> Self {
        // The process's own thread, read without waiting: a busy one is no
        // conversation shown, and the line the room's.
        self.carrying_conversations_by(on.then(|| -> GoingOnWith {
            Arc::new(|request: u64, asked: Option<(u64, Instant)>| {
                crate::thread::THREAD.try_lock().ok().and_then(|thread| {
                    thread.going_on_asked(request, std::time::Instant::now(), asked)
                })
            })
        }))
    }

    /// With [`Self::carrying_conversations`], while a skill's yes is awaited
    /// after its say-back (#6749 C), the line answering it is carried for
    /// the conversation's 45 s from the end of that say-back as played, not
    /// from the exchange's start (`LAMP_SKILL_YES_CARRY=on`, #7148): an
    /// agent's make and its say-back outlast 45 s, and the person's unseen
    /// "Yes." 36 to 40 s after it was dropped as the room's (lamp-9adf,
    /// 15 Nov). With no face found saying it, it is read again by the
    /// short-line rule (#7422's `short_line_speakers_with_boot`): a one-word
    /// yes spans under the three looks a line needs. Everything else of the
    /// carry stays: no other face in view, their face in view through it or
    /// within [`CARRY_UNSEEN_WITHIN`] before, and another face seen saying
    /// it narrows it.
    pub fn carrying_skill_yes_from_question(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.skill_yes_carry = on;
        self
    }

    /// `LAMP_SESSION_PERSON` (the memory owner's decisions of 23 Nov,
    /// [`crate::session_person`]): one session person per conversation, whose
    /// line, their face in view, another face in view does not narrow to the
    /// room unless a face not theirs is seen speaking it. Needs the memory
    /// scope's face cache ([`Self::with_memory_scope`]) and the eyes seeing
    /// who speaks ([`Self::seeing_who_speaks`]); without them it is said
    /// once and not acted on. Off, as before.
    pub fn keeping_session_person(mut self, on: bool) -> Self {
        if !on {
            return self;
        }
        let Some(cache) = self.memory.as_ref().map(|(_, cache)| cache.clone()) else {
            eprintln!(
                "lamp-voice second: LAMP_SESSION_PERSON is on, but not acted on: no memory scope"
            );
            return self;
        };
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        if shared.speaking.is_none() {
            eprintln!(
                "lamp-voice second: LAMP_SESSION_PERSON is on, but not acted on: it needs LAMP_SECOND_SPEAKING_FACE and LAMP_EYES_SPEAKING"
            );
            return self;
        }
        eprintln!(
            "lamp-voice second: one session person per conversation: while their face is in view, another face in view does not take their line to the room; a face not theirs seen speaking a line does (LAMP_SESSION_PERSON)"
        );
        shared.session_person = Some(Arc::new(crate::session_person::SessionPerson::new(cache)));
        self
    }

    /// With [`Self::carrying_conversations`], a carried line's `remember`
    /// and its journalled exchange go to the conversation's own scope, the
    /// carried person's (`LAMP_CONVERSATION_CARRIED_SAVES=on`,
    /// `ScopeLease::save_carried`). Its recall, note, hits, forgets and a
    /// yes stay refused, and a line admitted held only by a face's gap
    /// saves nothing.
    pub fn saving_carried(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.carried_saves = on;
        self
    }

    /// With [`Self::carrying_conversations`], a line carried in full is read
    /// and kept as the carried person's, as a lone known face's line is
    /// (`LAMP_CONVERSATION_CARRIED_MEMORY=on`, `ScopeLease::read_carried`):
    /// its recall, hits and note read their memory, and its `remember` is
    /// written in their scope at once, not held for a yes. No forget,
    /// correction or rule runs on it, no yes but to a face rename held for
    /// them (`LAMP_NAMES_RENAME_YES`, #6859), and it is never journalled. A
    /// line carried for a keep only stays as before. Only with
    /// [`Self::scoping_by_one_face`]'s tracker showing no other voice, their
    /// own face the one face in view through the line, and the rule having
    /// judged its voice: otherwise a carried line stays as before. Off, as
    /// before.
    pub fn reading_carried(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.carried_memory = on;
        self
    }

    /// [`Self::reading_carried`] where no voice print is taken for every
    /// rule (`hears` false, the product's `LAMP_SAME_VOICE_FOR=services`):
    /// the switch still acts (the memory owner's call, 10 Nov, after lamp-3e83
    /// held "It's correct." for a seen yes on a carried line). Another voice
    /// is then told apart only by the rule's other signs and the faces, as
    /// for a lone known face's read; said once at start. Before, it stayed
    /// inactive (Jarvis's P2 on #5842).
    pub(crate) fn reading_carried_where_heard(mut self, hears: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        if shared.carried_memory && !hears {
            eprintln!(
                "lamp-voice second: LAMP_CONVERSATION_CARRIED_MEMORY acts with no voice print for the rules: another voice is told apart only by the rule's other signs and the faces"
            );
        }
        self
    }

    /// With `LAMP_SERVICES=on`: who the eyes saw saying a known person's
    /// line is kept as it is admitted, before the chat begins, for the
    /// line's own services write (`services::seen_saying_owner`), whatever
    /// the room speaker says.
    pub fn keeping_sight_for_services(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.services_sight = on;
        self
    }

    /// With [`Self::carrying_conversations`], a silent face doesn't count
    /// (`LAMP_CONVERSATION_CARRIES_PAST_SILENT=on`, #4339): a line is
    /// carried with other faces in view, so long as no face was seen
    /// speaking it, the eyes looked through it, and `another` says the
    /// conversation has shown no other voice, both as the line is heard and
    /// again once the rule has judged it (its own print against the
    /// conversation's). The rest stands: nobody else named, their exchange
    /// within 45 s, their face in view through it or within
    /// [`CARRY_UNSEEN_WITHIN`] before it. Accepted risk (the lamp-memory
    /// owner, 30 Oct): a silent guest sitting by hears the person's thread
    /// on a carried line; never their saved memory.
    pub(crate) fn carrying_past_silent(mut self, another: AnotherVoice) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.past_silent = Some(another);
        self
    }

    /// [`Self::carrying_past_silent`] only where another voice can show:
    /// `keeps`, the rule keeps its sign of another person
    /// (`Heeding::keeps_line_rooms_now`), and `hears`, the same-voice check
    /// runs for this route (its printer started, the lamp's only voice, one
    /// of its switches on). Without either, `another` would never be set by
    /// a voice, so "no other voice" would always hold and a guest whose
    /// mouth isn't read would be carried (the Reviewer-lead's P2 on #4610):
    /// the carry stays as before the switch, any other face in view keeping
    /// a line the room's, said once at start with why.
    pub(crate) fn carrying_past_silent_where_heard(
        self,
        keeps: bool,
        hears: bool,
        another: AnotherVoice,
    ) -> Self {
        match past_silent_inactive(keeps, hears) {
            None => {
                eprintln!(
                    "lamp-voice second: a carried line counts no silent face: no other face seen speaking it and no other voice in the conversation is enough (LAMP_CONVERSATION_CARRIES_PAST_SILENT)"
                );
                self.carrying_past_silent(another)
            }
            Some(why) => {
                eprintln!(
                    "lamp-voice second: LAMP_CONVERSATION_CARRIES_PAST_SILENT is inactive: {why}; any other face in view keeps a line the room's"
                );
                self
            }
        }
    }

    /// With [`Self::scoping_by_sight`], a known person's line no face was
    /// seen speaking keeps for them, its reads the room's
    /// (`LAMP_PERSON_SCOPE_ONE_FACE=on`, the launch testers' item 1 on
    /// #3997; option 2 of reviewer-three's P1 on #4584), when their known
    /// face was the one face the eyes saw through it
    /// (`SpeakingFaces::one_face_in_view`) and `another_voice` (the
    /// rule's record that the conversation has shown another person: a
    /// voice printed as another's, or two faces seen speaking a line, since
    /// it began) reads `false` both as the line is admitted and once it is
    /// judged. A second face, an unknown face, another voice or no face in
    /// view, and it is as before. Never a held forget's yes
    /// ([`take_held_forget`]).
    pub fn scoping_by_one_face(mut self, another_voice: Arc<AtomicBool>) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.one_face = Some(another_voice);
        self
    }

    /// With [`Self::scoping_by_one_face`], a line its rule takes is told and
    /// read as its person's, its exchange journalled in their record, and no
    /// forget or yes runs on it (`LAMP_PERSON_SCOPE_ONE_FACE_READS=on`,
    /// #5522, `ScopeLease::read_by_one_face`). A line whose known face the
    /// eyes named late keeps its reads the room's, as they were told, but
    /// its record is theirs and its forgets refused too
    /// (`ScopeLease::keep_for_one_face_recorded`). Off, as before.
    pub fn reading_by_one_face(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.one_face_reads = on;
        self
    }

    /// The functions a turn runs are kept with its exchange in this
    /// process's thread ([`crate::thread::Thread::called`]), for a later
    /// turn's history. Only
    /// a call that ran and did not answer with an error or a keep not kept:
    /// never one declined, held, refused, or of a reminder or an add-on's
    /// quoted line, which are never run.
    pub fn keeping_calls(self) -> Self {
        self.keeping_calls_by(Some::<CallsKept>({
            Arc::new(
                |request: u64,
                 name: &str,
                 args: &serde_json::Value,
                 result: Option<&'static str>| {
                    if let Ok(mut thread) = crate::thread::THREAD.lock() {
                        thread.called_told(request, name, args, result);
                    }
                },
            )
        }))
    }

    /// [`Self::keeping_calls`] with `kept` given each call; none, off.
    pub(crate) fn keeping_calls_by(mut self, kept: Option<CallsKept>) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.keeps_calls = kept;
        self
    }

    /// [`Self::carrying_conversations`] with `going_on` naming whose
    /// conversation is going on; none, off.
    pub(crate) fn carrying_conversations_by(mut self, going_on: Option<GoingOnWith>) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.carries = going_on;
        self
    }

    /// A held forget's yes counts only from the held person's face seen
    /// saying it (`LAMP_EYES_SPEAKING=on`, #2377): `eyes` are the eyes'
    /// looks and `known` their known file, with its face beside it. Without
    /// it, the yes runs it while their face is the one at the lamp, as
    /// #2340 did.
    pub fn confirming_forgets_by_sight(
        mut self,
        eyes: Arc<crate::speaking_faces::SpeakingFaces>,
        known: std::path::PathBuf,
    ) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.forget_sight = Some((eyes, known));
        self
    }

    /// Where a held setup save reads what was said ([`HeldSave`]), in
    /// place of the thread's window.
    #[cfg(test)]
    pub(crate) fn reading_said_from(mut self, window: SaidWindow) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.said_window = Some(window);
        self
    }

    /// Where a yes to the read-back with no save called reads whether
    /// onboarding's "who you are" is open ([`yes_save`]), in place of the
    /// walk's file.
    #[cfg(test)]
    pub(crate) fn reading_setup_from(mut self, open: SetupOpen) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.setup_open = Some(open);
        self
    }

    /// A `remember_my_face` the lamp answered by asking whether to know the
    /// face by the new name instead is held for the asker's yes, which runs
    /// it with no model round, and while it has not run each turn of its
    /// session is told nothing was renamed (`LAMP_NAMES_RENAME_YES`, #5485,
    /// [`held_rename::HeldRename`]). Off, as before.
    pub fn holding_renames_for_yes(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.rename_yes = on;
        self
    }

    /// With `LAMP_FACE_NO_ASK` and names checked, a yes at setup with no
    /// save called runs none and asks no face question ([`yes_save`]): the
    /// setup face is kept only on the speaker's own proof
    /// (`known_faces::run_speaker`). Off, as before.
    pub fn keeping_faces_unasked(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.face_no_ask = on;
        self
    }

    /// A held rename whose question a line cut before its name was played
    /// is kept, and the model told to ask it again, once
    /// (`LAMP_NAME_LEARN_FIX`, #7331, [`held_rename::take`]). Off, such a
    /// rename is dropped as no yes, as before.
    pub fn learning_names(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.name_learn_fix = on;
        self
    }

    /// Where a held rename reads what was played of a cut answer, in place
    /// of the thread ([`CutWindow`]).
    #[cfg(test)]
    pub(crate) fn reading_cut_from(mut self, window: CutWindow) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.cut_window = Some(window);
        self
    }

    /// The one kept thing a named forget on a one-face line asks to remove
    /// is `target`'s answer, in place of the memory's
    /// ([`ask_once_forget`]), for a test.
    #[cfg(test)]
    pub(crate) fn targeting_one_face_forgets(mut self, target: ForgetTarget) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.forget_target = Some(target);
        self
    }

    /// Opt-in enrollment uses only the face seen speaking the exact audio
    /// interval. Missing eyes leaves it enabled but unable to save a face.
    pub fn remembering_speaker(
        mut self,
        on: bool,
        eyes: Option<Arc<crate::speaking_faces::SpeakingFaces>>,
    ) -> Self {
        let shared = Arc::get_mut(&mut self.shared).expect("configured before admission");
        shared.remember_speaker = on;
        shared.enrollment_sight = on.then_some(eyes).flatten();
        self
    }

    fn reading_state(mut self, bus: Option<lamp_bus::Bus>) -> Self {
        Arc::get_mut(&mut self.shared)
            .expect("before admission")
            .state_bus = bus;
        self
    }

    /// Short sounds let through are checked (`--sounds-checked`, #800).
    pub fn checking_sounds(mut self, on: bool) -> Self {
        self.sounds_checked = on;
        self
    }

    /// A spoken line begun over the lamp's audible answer, and not the
    /// first after a stop, is told [`crate::cut_in_told::NOTE`] beside its
    /// words (`--cut-in-told`, `LAMP_CUT_IN_TOLD=on`), as the Live route
    /// tells it.
    pub fn telling_cut_ins(mut self, on: bool) -> Self {
        self.cut_in_told = on;
        self
    }

    /// With `on` (`--said-as-heard`, `LAMP_SAID_AS_HEARD=on`), the worker
    /// holds each answer's hand-on to memory until it is known how much of it
    /// was heard ([`crate::said_as_heard::HeldHandOn`]).
    pub fn holding_hand_on(mut self, on: bool) -> Self {
        self.holds_hand_on = on;
        self
    }

    /// Whether answers' hand-ons to memory are held ([`Self::holding_hand_on`]).
    pub fn holds_hand_on(&self) -> bool {
        self.holds_hand_on
    }

    /// Whether a request was judged in a busy room, so a line that may
    /// follow on from the lamp is not told so there (follows on).
    /// Without it, this process's room says, as the Live worker reads its
    /// own. Before any turn only.
    pub fn judging_busy(mut self, busy: Busy) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.busy = Some(busy);
        }
        self
    }

    /// Whether a request began with the lamp's name said to a face turned
    /// to the lamp (`LAMP_NAMED_ALWAYS=on`, #2191): the model's `not_for_me`
    /// on it is not taken, and it is asked once more, told it was called
    /// ([`NAMED_TO_A_FACE_ANSWER`]). Before any turn only.
    pub fn answering_named_to_a_face(mut self, named: Busy) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.named_to_a_face = Some(named);
        }
        self
    }

    /// Installed only by a worker with the explicit requested-audio switch.
    pub(crate) fn requesting_audio(
        mut self,
        boot: lamp_turn_owner::BootId,
        runner: RequestedAudioRunner,
    ) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.requested_audio = Some((crate::process::boot_text(boot), runner));
        }
        self
    }

    /// With `LAMP_SHORT_REPLIES_CARRY` (#8772): a checked sound with a word
    /// in it is judged as a line when `going_on` says a conversation with the
    /// lamp is going on, whatever the lamp last said: "Two." after "Ready
    /// when you are!" in a doubling game (lamp-74ff, 26 Nov 21:00). Before
    /// any turn only.
    pub fn carrying_short_sounds_in_conversation(mut self, going_on: Asked) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.sound_carries = Some(going_on);
        }
        self
    }

    /// the call rule (the product owner, 27 Nov 2026): a checked short
    /// sound with a word in it, including a hesitation, is judged by the one rule
    /// ([`worker::Heeding::taking_simple_calls`]), whose window runs from the
    /// end of the lamp's last words to the line's own start. Before any turn
    /// only.
    pub fn taking_simple_calls(mut self) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.simple_call = true;
        }
        self
    }

    /// A checked sound with a word in it is answered when `asked` says the
    /// lamp has just asked something (17 October). Before any turn only.
    pub fn answering_the_lamp(mut self, asked: Asked) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.asked = Some(asked);
        }
        self
    }

    /// Whether the microphone may be listened to, and under which privacy
    /// generation, from each authority the worker installs: a kept listener
    /// goes at once when listening stops (the privacy switch, a mute) or
    /// the generation changes, before any line's sound could reach it
    /// (#1712, the first builder at 00:31).
    ///
    /// And with [`Self::keeping_a_listener_ready`], the first line's is
    /// opened here, once a generation, when listening is allowed and none
    /// is kept: the first line after the voice starts, or after listening
    /// comes back, goes to a socket already open. Each line opened the
    /// next one's, so the first had none: on lamp-4ace the first request
    /// after a start waited 753 ms for its socket, with 1,050 ms of its
    /// sound waiting (#2135, the first builder on #1722 at 01:15). It is
    /// kept [`KEPT_FOR`], as the next line's is. Outside a runtime, nothing
    /// is opened.
    pub fn listening(&self, allowed: bool, generation: u64) {
        if let Ok(mut spare) = self.shared.spare.lock()
            && spare
                .as_ref()
                .is_some_and(|kept| !allowed || kept.generation != generation)
            && let Some(kept) = spare.take()
        {
            kept.opening.abort();
        }
        if !self.shared.keep_listener {
            return;
        }
        let Ok(mut warmed) = self.shared.warmed.lock() else {
            return;
        };
        if !allowed {
            *warmed = None;
            return;
        }
        if *warmed == Some(generation) || tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        *warmed = Some(generation);
        drop(warmed);
        if self.shared.spare.lock().is_ok_and(|spare| spare.is_none()) {
            keep_a_listener(&self.shared, generation);
            eprintln!(
                "lamp-voice second: speech to text's socket opened before the first line (LAMP_SECOND_STT_WARM)"
            );
        }
    }

    /// Speech to text's socket for the next line is opened while this one
    /// is heard and kept with `KeepAlive`, so the next line's sound goes to
    /// it from its first block (`LAMP_SECOND_STT_WARM=on`, #1712, the first
    /// builder at 00:25). Each line opened its own socket as it began, and
    /// its sound waited until the socket was open, then went at once: on
    /// lamp-4ace 8 of 12 lines' words waited 0.9 to 2.3 s for Deepgram to
    /// hear the burst. A kept socket found closed is not used, and the line
    /// opens its own as before. The first line's is opened before it, as
    /// listening is allowed ([`Self::listening`], #2135). Before any turn
    /// only.
    pub fn keeping_a_listener_ready(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.keep_listener = on;
        }
        self
    }

    /// `LAMP_ENDPOINT_PAUSE_JOIN=on` (#4449): a line the coordinator ended
    /// on a confident verdict ([`ProviderInput::PauseJoin`]) keeps its
    /// answer's first sound back for the rest of
    /// [`crate::pause_join::GRACE`] after its speech ended, its chat and
    /// speech going on meanwhile, so a line set off in the grace cuts it
    /// short with none of it heard and is joined to it (with
    /// [`Self::joining_cut_words`]). A line begun with the lamp's name (set
    /// off first, [`name_at_start`]) is never held as a short sound, with
    /// the switch or without it (#7834). Before any turn only.
    pub fn joining_pauses(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.pause_join = on;
        }
        self
    }

    /// With `LAMP_REST_THROUGH_SOUNDS=on` (#1672, #4285): `night` says
    /// whether the lamp is asleep for the night now, resting through
    /// sounds. Then a line that is only the lamp's name, answered as a call
    /// otherwise ("Yes?"), is held back: its answer would wake the lamp,
    /// where the first builder's call on #4285 is that a bare name only
    /// stirs it and a line going on from the name wakes it. On lamp-06c1 at
    /// 03:20 on 4 Nov, "Lamp." alone was answered as a call once the name's
    /// wait was over, and the answer woke the lamp fully. Asked when the
    /// line would be answered, after the name's wait. Before any turn only.
    pub fn resting_through_sounds(mut self, night: NightRest) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.night_rest = Some(night);
        }
        self
    }

    /// With `LAMP_NAME_ALONE_GREETED=on` (#9995): a line whose words are only
    /// the lamp's name after a calling greeting ("Hi Lamp.", "Hello,
    /// Lamp.", "Oh hi Lamp", "Hi Lamb."; never a bare "Lamb." or "Okay,
    /// lamb."; [`greeted_name_alone`]) is the name alone, as a call.
    /// [`name_alone`] passes over "hey" and "ok" only, so in the 20 s
    /// window, where no call's wait ends the line and the coordinator sends
    /// no `Called`, "Hi Lamp." is answered at once as a window line (the
    /// code's behaviour, shown by the test; no such line is known to have
    /// been heard). With it, it waits for the line after it as a call does,
    /// and with [`Engine::looking_at_its_name`] it is held, a look and no
    /// reply. Seventh's 5 window talk-overs on Finn (of B-9941's 11) had
    /// heard word counts 3, 2, 2, 1, 1 (oc_dbg.py over the B1 blocks); their
    /// text was not kept. The two 1-word cases are a misheard name this does
    /// not catch; whether the 2-3-word ones were greeted names is not known.
    /// Needs [`Engine::carrying_the_name`]. Before any turn only.
    pub fn greeting_its_name(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.name_alone_greeted = on;
        }
        self
    }

    /// With `LAMP_SHORT_LINE_TEXT=on` (#9784): a line of at most
    /// [`SHORT_LINE_MOST_WORDS`] words that is answered, not held as the
    /// name alone, has its heard words journaled, at most
    /// [`SHORT_LINE_MOST_CHARS`] characters ([`short_line_text`]). It
    /// journals heard text, so it is a privacy switch: never in the product
    /// unit, only set by a kit's drop-in on a test lamp that hears synthetic
    /// voices and no person, and taken off at the kit's put-back. Scene B's
    /// replies to a call that landed on the question came from 2-word lines
    /// that were not "[hey] Lamp" ([`name_first`]), and which words they were
    /// is in no journal. Before any turn only.
    pub fn journaling_short_lines(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.short_line_text = on;
        }
        self
    }

    /// `LAMP_NAME_WORDS=on` (#9697): each turn's sound is given to `rule`
    /// for a wake segment's second read, a line's own words as written are
    /// told to it, and a line waits for its segment's read before it is
    /// judged ([`name_ruler::Ruler`]). Without it, as before. Before any
    /// turn only.
    pub fn ruling_by_name_words(mut self, rule: Arc<name_ruler::Ruler>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.name_rule = Some(rule);
        }
        self
    }

    /// A line that was only the lamp's name, with no words back, is judged
    /// by the rule with its own empty words, so the call word put in for it
    /// never counts as "its words calling it" (#8114; the worker always
    /// asks for it, a test may not).
    pub fn judging_a_wordless_call_by_its_words(mut self) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.wordless_by_own_words = true;
        }
        self
    }

    /// A line ended as a short sound, not heard as a short word, is no
    /// short sound when `best` says lamp-name heard the name in it at its
    /// own bar ([`crate::called::LEAST_SCORE`], `lamp-name --least`) or
    /// more: the rule judges it as any line (#7891). Without it, as before.
    /// Before any turn only.
    pub fn knowing_the_name_in_a_line(mut self, best: wordless_call::BestHeard) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.name_in_line = Some(best);
        }
        self
    }

    /// With `LAMP_CARE_LINE` (#7689): a line whose words say the person
    /// might harm themselves ([`crate::care_line::said_harm`]) is told so
    /// beside it, kept out of memory, and its answer is followed by the
    /// fixed care line for the lamp's region and language.
    pub fn caring(mut self, care: Option<Arc<crate::care_line::Care>>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.care = care;
        }
        self
    }

    /// A spoken turn's chat begins on the words its speech to text has
    /// before they are final (`LAMP_SECOND_PREPARED=on`, [`Prepared`]).
    /// Before any turn only.
    pub fn preparing(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.prepare = on;
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn measuring_provider_stages(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.measure_stages = on;
        }
        self
    }

    /// `LAMP_LOOK_TOLD=on` ([`crate::look_told::TOLD_ENVIRONMENT`]): the
    /// route's own look turn is told, beside the picture and before its
    /// note, what the model wrote with its `take_a_look` call (`question`,
    /// `told`) and memory's hits for the question (or the asking line) in
    /// the asker's scope; none for a held asker. With no arguments and no
    /// hits the note is as before. Before any turn only.
    pub fn telling_looks_what_was_said(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_told = on;
        }
        self
    }

    /// `LAMP_LOOK_KEPT_WITH_ASK=on` ([`crate::look_told::KEPT_ENVIRONMENT`]):
    /// the route's own look turn goes on from the spoken turn that asked it,
    /// in that turn's scope (the room's for a held, carried, revoked or
    /// unknown asker), and its words are kept with the question as one
    /// exchange (`thread::Thread::look_asked`). Words only, never the
    /// picture. A look the lamp began on its own is as before. Before any
    /// turn only.
    pub fn keeping_looks_with_their_ask(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_kept = on;
        }
        self
    }

    /// `LAMP_LOOK_OUTLASTS_WORDLESS=on`
    /// ([`crate::sight::LOOK_OUTLASTS_WORDLESS_ENVIRONMENT`]): a look the
    /// route's own call asked, not yet begun when another turn begins, is
    /// parked instead of let go, so the coordinator may still send its turn
    /// once that line ends with nothing played. Let go after
    /// [`PARKED_ASK_KEPT`], or as any look is (a stop, a privacy close, a
    /// mute). Before any turn only.
    pub fn parking_looks_for_wordless_lines(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_outlasts = on;
        }
        self
    }

    /// `LAMP_LOOK_CARRIES_STILL=on`
    /// ([`crate::sight::LOOK_CARRIES_STILL_ENVIRONMENT`]), with
    /// [`Engine::parking_looks_for_wordless_lines`]: a spoken line with words
    /// that takes the turn while a look is parked carries that look's still,
    /// read by `still`, and [`CARRY_NOTE`] ([`carry_parked_look`]); the
    /// coordinator is told (`LookCarried`), so the look never goes on after
    /// it. Before any turn only.
    pub fn carrying_parked_looks(mut self, still: Look) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.carry_still = Some(still);
        }
        self
    }

    /// `LAMP_LOOK_ANSWER_OUTLASTS=on`
    /// ([`crate::sight::LOOK_ANSWER_OUTLASTS_ENVIRONMENT`]), with
    /// [`Engine::parking_looks_for_wordless_lines`]: a look turn cut by a
    /// newer line or owner before any of its answer's words were sent parks
    /// the route's own ask it took, and its picture's note, as a look a newer
    /// line began before is parked, so the look turn the coordinator sends
    /// on once that line plays nothing takes them. Let go as a parked look
    /// is. Before any turn only.
    pub fn parking_cut_look_answers(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_answer_outlasts = on;
        }
        self
    }

    /// The look turn in hand, cut (`by`, for the journal) while it was
    /// answered: said, where it once ended with no line (lamp-6baf, 8 Dec,
    /// request 86: "Let me look.", then nothing). With
    /// `LAMP_LOOK_ANSWER_OUTLASTS` and `LAMP_LOOK_OUTLASTS_WORDLESS`, the
    /// route's own ask it took and its picture's note, whichever it took,
    /// are parked ([`Shared::look_answer_parked`]), whether or not any of its
    /// words were sent: the coordinator, which knows whether any of them
    /// played, sends the look turn on or not (the Reviewer-lead's P2 on
    /// #9896: a skill's look took no ask, and words sent but never played
    /// left the turn sent on with neither). A newer look asked meanwhile, or
    /// an answer first cut more than [`crate::sight::LOOK_ANSWER_OUTLASTS_FOR`]
    /// before, as the coordinator counts it, lets them go instead. A turn
    /// over already is nothing here. Called just before the turn is dropped.
    pub(crate) fn look_answer_cut(&self, by: &str) {
        let Some(answering) = self
            .shared
            .look_answering
            .lock()
            .ok()
            .and_then(|mut answering| answering.take())
        else {
            return;
        };
        let request = answering.request;
        let cut = self
            .turn
            .as_ref()
            .is_some_and(|turn| turn.request == request && !turn.task.is_finished());
        if !cut {
            return;
        }
        let said = self.shared.said.lock().is_ok_and(|said| {
            said.0 == request
                && said.1.iter().any(|piece| {
                    piece
                        .words
                        .as_deref()
                        .is_some_and(|words| !words.trim().is_empty())
                })
        });
        let parks = self.shared.look_answer_outlasts && self.shared.look_outlasts;
        if !parks {
            if !said {
                eprintln!(
                    "lamp-voice second: request {request}: the look's answer ended before any of it was said: {by}"
                );
            }
            return;
        }
        let when = if said {
            "after some of its words were sent"
        } else {
            "before any of its words were sent"
        };
        let let_go = |why: &str| {
            eprintln!(
                "lamp-voice second: request {request}: the look's answer was cut {when}: {by}; {why}, so what it took is let go (LAMP_LOOK_ANSWER_OUTLASTS)"
            );
            if let Some(ask) = &answering.ask
                && let Ok(mut thread) = crate::thread::THREAD.lock()
            {
                thread.look_let_go(ask.request);
            }
        };
        if answering.ask.is_none() && answering.note.is_none() {
            eprintln!(
                "lamp-voice second: request {request}: the look's answer was cut {when}: {by}; it took no ask or note of the route's own to park (LAMP_LOOK_ANSWER_OUTLASTS)"
            );
            return;
        }
        // Only a look the coordinator named can be sent on as its own.
        let Some(look) = answering.look_of else {
            let_go("the coordinator named no look for it");
            return;
        };
        let first_cut = answering.first_cut.unwrap_or_else(Instant::now);
        if first_cut.elapsed() > crate::sight::LOOK_ANSWER_OUTLASTS_FOR {
            let_go("its answer was first cut too long ago");
            return;
        }
        // A newer look asked while it was answered: the route's own (its
        // ask), or any (a new note's mark), goes in its place.
        let newer = self
            .shared
            .look_asked
            .lock()
            .is_ok_and(|asked| asked.is_some())
            || self.shared.look_note_set.load(Ordering::SeqCst) != answering.marks;
        if newer {
            let_go("a newer look was asked");
            return;
        }
        eprintln!(
            "lamp-voice second: request {request}: the look's answer was cut {when}: {by}; its {} parked, to go on if the look is sent again (LAMP_LOOK_ANSWER_OUTLASTS)",
            match (&answering.ask, &answering.note) {
                (Some(_), Some(_)) => "ask and note are",
                (Some(_), None) => "ask is",
                _ => "note is",
            }
        );
        let ask = answering.ask.as_ref().map(|ask| ask.request);
        // Any look parked before it goes: this one was taken after it.
        let older =
            self.shared
                .look_parked
                .lock()
                .ok()
                .and_then(|mut parked| match answering.ask {
                    Some(ask) => parked.replace((ask, Instant::now())),
                    None => parked.take(),
                });
        if let Some((older, _)) = older {
            self.let_go_parked_note();
            if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(older.request);
            }
        }
        // Its picture's note goes back, marked as the parked look's own, so
        // letting it go never takes a newer one.
        let mark = match answering.note {
            Some(note) => self.shared.look_note.lock().map_or(0, |mut kept| {
                *kept = Some(note);
                self.shared.look_note_set.fetch_add(1, Ordering::SeqCst) + 1
            }),
            None => 0,
        };
        self.shared.look_parked_note.store(mark, Ordering::SeqCst);
        if let Ok(mut parked) = self.shared.look_answer_parked.lock() {
            *parked = Some(AnswerParked {
                request,
                look,
                ask,
                first_cut,
                since: Instant::now(),
            });
        }
    }

    /// A round that
    /// said words before its calls ("A minute, starting now." with
    /// `set_timer`) tells the next round, after the calls' results, that the
    /// person heard them ([`said_once_note`]), so it adds only what is new,
    /// such as the time. Before any turn only.
    pub fn saying_once(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.said_once = on;
        }
        self
    }

    /// `LAMP_NOT_FOR_ME_WORDS=on` ([`NOT_FOR_ME_WORDS_ENVIRONMENT`]): on a
    /// line told `worker::CONVERSATION_ALONE`, a reply that is "not for me",
    /// whole or with the refusal's own clause after it
    /// ([`crate::not_speech::opens_not_for_me`]), ends as the `not_for_me`
    /// call does: nothing said, the line held back. Its first piece, and
    /// the announcement, wait only until its opening is known. A
    /// line with the name, a call, a turned face or an answer to the lamp's
    /// own question is never told that note, and nothing of it waits.
    /// Before any turn only.
    pub fn declining_in_words(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.declines_in_words = on;
        }
        self
    }

    /// `LAMP_DECLINE_SILENT=on` ([`DECLINE_SILENT_ENVIRONMENT`], #3945): on a
    /// spoken line told it may not be for the lamp (`worker::DECLINE_NOTE`
    /// or `worker::CONVERSATION_ALONE`) and judged where talk not for the
    /// lamp may be ([`Self::holding_round_one_when`]), round 1's words wait
    /// for the round's end, when its calls are known: beside a `not_for_me` call,
    /// or written as "not for me" ([`crate::not_speech::opens_not_for_me`]),
    /// nothing of them is said; else they are said as one piece. The worker
    /// is told the decline ([`Did::Declined`]). A line said by name, a
    /// written turn, and every round after one that called something, wait
    /// for nothing. Before any turn only.
    pub fn declining_silently(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.declines_silent = on;
        }
        self
    }

    /// With [`Self::declining_silently`], whether a request's round 1 words
    /// wait at all: only where talk not for the lamp may be, a busy room or
    /// a second voice or face (`worker::Heeding::holds_round_one`; the first
    /// builder's call on #3945: in a quiet room with one person every line
    /// is for the lamp, and the wait was latency on ordinary talk). Without
    /// it every line that may be declined waits, as before. Before any turn
    /// only.
    pub fn holding_round_one_when(mut self, held: Busy) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.round_one_held = Some(held);
        }
        self
    }

    /// Speech tags (#2901): `Some`, each
    /// piece of a reply goes through [`speech_tags::Tags`]: the voice is given
    /// one listed tag a reply at most, only when it reads them (`true`), and
    /// the lamp's words none. `None`, pieces are as written. Before any
    /// turn only.
    pub fn speaking_tags(mut self, voiced: Option<bool>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.speech_tags = voiced;
        }
        self
    }

    /// Said with the call (#2135): a round with no words of its own whose calls all give a short
    /// result for a light, the volume or one timer is answered at once by
    /// the part that acted: the calls' own short line ([`short_done_line`],
    /// lamp-actions' `"say"`), or the timer's
    /// [`timer_line`] from its own answer. A marked `already` result with
    /// its own words is eligible too. A single ask ends there; for anything
    /// else asked, the next round runs with [`said_at_once_note`], which
    /// says the line was heard and gives [`SILENT_AFTER_MARKER`] for no
    /// further answer. Never for a keep, a forget, a call that needs a yes,
    /// or one refused, failed or held: those turns go on as without the
    /// switch. Before any turn only.
    pub fn saying_at_once(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.say_at_once = on;
        }
        self
    }

    /// With a voice make offered (`LAMP_MAKE_SKILL=on`): the make's opening
    /// ([`crate::make_skill_agent::MAKE_OPENING`], #7554) rendered ahead in
    /// the owner's language as the worker starts ([`FixedClips`]), so a
    /// bare make_skill call's first audio never waits on the voice. Off,
    /// it is said by the voice as the turn's piece. Before any turn only.
    pub fn rendering_make_opening(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.make_opening_ahead = on;
        }
        self
    }

    /// With `LAMP_NOTICING_BY_DEFAULT` on and seen activity declared
    /// (#7767), `path`, seen activity's file: a heard line naming the
    /// looking is told the desk noticing's state read just then
    /// ([`crate::seen_yes::state_note`]), so the model never answers it
    /// from earlier turns (lamp-06c1's re-row of #8674, 26 Nov). `None`:
    /// nothing told. Before any turn only.
    pub fn telling_desk_noticing(mut self, path: Option<std::path::PathBuf>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.desk_noticing = path;
        }
        self
    }

    /// `LAMP_NO_WORDS_AGAIN=on` (retry after an empty reply, #3704): a
    /// spoken line that begins with the lamp's name, whose round gives no
    /// words and calls nothing, with nothing said or called earlier in the
    /// turn, is asked once more ([`NO_WORDS_AGAIN_NOTE`]); a second answer
    /// with no words either is answered [`NO_WORDS_LINE`]. A turn that
    /// called anything ends as before: a call may be told to say nothing.
    /// Before any turn only.
    pub fn asking_again_for_no_words(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.no_words_again = on;
        }
        self
    }

    /// `LAMP_CUT_ASK_ANSWERED=on` ([`CUT_ASK_ANSWERED_ENVIRONMENT`], #5961):
    /// words cut short by a line let out, not joined to it nor told first
    /// in its answer, are kept while it is answered. If its answer only
    /// declines (`not_for_me`, nothing said, run or done), they are answered
    /// in its place, as a held line's are; otherwise they are let go, as
    /// before. Never the lamp's name it was not shown said by, words after
    /// a stop, or words said to a person (`LAMP_NAME_SAID_TO_A_PERSON`).
    /// Before any turn only.
    pub fn answering_cut_words_a_decline_leaves(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.cut_ask_answered = on;
        }
        self
    }

    /// The chat's and the voice's connections opened as the route starts,
    /// as [`Services::warm`] opens them as each line begins: the first turn
    /// after a start, a written one above all, otherwise opens them inside
    /// the turn deadline. On lamp-29e7 an onboarding
    /// invitation 3 s after the second route started over had not begun in
    /// 3 s and ended unanswered (`no_audio_answer`, #3754). Within a Tokio
    /// runtime; no turn waits for it.
    pub fn warm_ahead(&self) {
        tokio::spawn(self.shared.services.warm());
    }

    /// A spoken turn's words are judged with `heed` before they are answered.
    /// Before any turn only: the turns share it.
    pub fn heeding(mut self, heed: Heed) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.heed = Some(heed);
        }
        self
    }

    /// The rule `heed` judges with is told, by `opened`, of a request begun
    /// in a turn a computer opened (`ProviderInput::TurnOpened`), before its
    /// words are judged. Before any turn only.
    pub fn opening(mut self, opened: Opened) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.opened = Some(opened);
        }
        self
    }

    /// A line that cut the one before it short, that one's answer not yet
    /// heard, is asked with that one's words before its own, as one line,
    /// when `same` says one person said both (`LAMP_JOIN_CUT_WORDS`): begun
    /// within [`JOIN_WITHIN`] of that one's end, in the same session.
    /// Let out, it is answered so; held, so are the words it cut short,
    /// which alone would be answered in its place. A line let out is also
    /// joined when `same` sees no sign of a second person
    /// ([`Joined::NoSecond`]); a held one is not. Otherwise as without it:
    /// in a two-person scene the second person's line let out is answered
    /// alone, and that one's words are let go. Before any turn only.
    pub fn joining_cut_words(mut self, same: SameSpeaker) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.same_speaker = Some(same);
        }
        self
    }

    /// With [`Self::joining_cut_words`]: a line cut short is joined only
    /// while none of its answer was heard, so any of that answer's words the
    /// thread kept were never played. Each request whose words are joined
    /// into a later line is given to `unsay` (`crate::thread::unsay` in the
    /// worker) once that line is asked ([`asked_unsaying`]): its unplayed answer is not the lamp's words in the history,
    /// and its question goes with the joined line, asked once with both
    /// (the first builder on #2602, 23 Oct 02:43: lamp-4ace's "Twenty past
    /// eight in…", never played, kept as said, and only Saigon answered).
    /// Words answered in a held line's place, not joined (#1712's carry),
    /// are unsaid too ([`unsay_carried`], reviewer-three's P3 on #3129).
    /// Before any turn only.
    pub fn unsaying_joined(mut self, unsay: Arc<dyn Fn(u64) + Send + Sync>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.unsay_joined = Some(unsay);
        }
        self
    }

    /// The model is offered `stop_agent_task` (`LAMP_TASKS_STOP` or
    /// `LAMP_TASKS_NOW`): a stop that names the agent's work ([`crate::spoken_stop::names_agent_work`])
    /// said while work handed over may be going is asked of the model, not
    /// answered with [`crate::spoken_stop::LINE`]. Before any turn only.
    pub fn offering_task_stops(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.task_stops = on;
        }
        self
    }

    /// Each chat request of a turn begun over the lamp's audible answer
    /// writes its prompt's journal block: its counts, then each message's
    /// role and first 80 characters (`LAMP_CUT_IN_PROMPT_LOG=on`, a debug
    /// switch for test lamps, #6218), never while private or muted.
    pub fn logging_cut_in_prompts(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.prompt_log = on;
        }
        self
    }

    pub fn asking_again(mut self, cut_in: CutIn, ask: AskAgain) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.ask_again = Some((cut_in, ask));
        }
        self
    }

    /// Each spoken line's sound is heard by `hearing` too, as the Live
    /// worker gives it to the same-voice check. Before any turn only.
    pub fn hearing(mut self, hearing: Hearing) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.hearing = Some(hearing);
        }
        self
    }

    /// Each line the listener opened is told to `heard` once it ends, with
    /// when it was said, whatever its words turn out to be: none, a hum or
    /// a sound included (`LAMP_FIRST_SECONDS_QUIET`, the ears' stream read
    /// outside every line). Before any turn only.
    pub fn telling_lines_heard(mut self, heard: LineHeard) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.line_heard = Some(heard);
        }
        self
    }

    /// Each line's speech by the coordinator's detector
    /// (`ProviderInput::Voiced`, sent only with the one simple rule) is
    /// told to `voiced` before its End. Before any turn only.
    pub fn telling_lines_voiced(mut self, voiced: LineVoiced) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.line_voiced = Some(voiced);
        }
        self
    }

    /// Each spoken line's words are told to `back` as soon as its speech to
    /// text has written them, with when it was said, before the line waits
    /// for anything or is judged (`LAMP_NAME_REPEAT_NOT_A_CALL`, #3923): a
    /// line's judging can come after the next line's, which then still
    /// reads the words before it. Before any turn only.
    pub fn telling_words_back(mut self, back: WordsBack) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.words_back = Some(back);
        }
        self
    }

    /// A spoken request whose words name one of the staff is asked with the
    /// Live route's note beside them (`LAMP_STAFF_NOTE=on`,
    /// `crate::staff_note`). Before any turn only.
    pub fn noting_staff(mut self, staff: StaffNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.staff = Some(staff);
        }
        self
    }

    /// A spoken request whose words need a place ("near me", the weather,
    /// opening hours) is asked with the owner's place beside them, when the
    /// app set one (`LAMP_OWNER_PLACE=on`, `crate::owner_place`, #4333).
    /// Any other request, and every text, is told nothing of it. Before any
    /// turn only.
    pub fn noting_the_place(mut self, place: StaffNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.place = Some(place);
        }
        self
    }

    /// A spoken request is asked with what the owner linked in the app's
    /// Connectors beside it, when the line is the owner's and something is
    /// linked (`LAMP_SERVICES_TOLD=on`, `crate::services_told`, #5523).
    /// Before any turn only.
    pub fn telling_what_is_linked(mut self, linked: Remembered) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.linked = Some(linked);
        }
        self
    }

    /// A spoken request is asked with the owner's recent service records
    /// beside it, when the line is the owner's (`LAMP_SERVICE_RECORDS_TOLD=on`,
    /// `crate::service_records::told`): read from what the voice holds, no
    /// wait. Before any turn only.
    pub fn telling_service_records(mut self, records: Remembered) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.records = Some(records);
        }
        self
    }

    /// A spoken request is asked with what memory holds that may fit its
    /// words (`LAMP_SECOND_MEMORY_HITS=on`, #2176 row 5c,
    /// `crate::remember::hits_note`), computed as its notes are, within a
    /// short bound. Before any turn only.
    pub fn remembering(mut self, note: Remembered) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.remembered = Some(note);
        }
        self
    }

    /// With `LAMP_MEMORY_EVENTS` (the first builder on #2805, 22 Oct
    /// 20:28, and on #2602, 22 Oct 22:17): a spoken request, not one held
    /// only by a gap, is asked with `note`'s line last among its notes, its
    /// own instructions, after the session's note is read, ahead or as the
    /// turn is told ([`Self::asking_the_note_ahead`]), and taken ([`event_line`]):
    /// `crate::remember::event_turn_note` gives it on the person's first
    /// line of a session they were offered a dated follow-up in, when that
    /// line only greets. Every chat is told without the note's section for
    /// it that `withheld` gives (`crate::remember::event_withheld`): before
    /// that line, and for the rest of a session whose first line asked
    /// something (reviewer-two's P2 on #3059). Before any turn only.
    pub fn asking_after_events(mut self, note: Remembered, withheld: EventWithheld) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.event_turn = Some(note);
            shared.event_withheld = Some(withheld);
        }
        self
    }

    /// The memory's note is asked as each spoken line begins, off the
    /// worker's loop, and a turn waits for it without blocking the loop
    /// ([`NoteAhead`]). Before any turn only.
    pub fn asking_the_note_ahead(mut self, ahead: NoteAhead) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.note_ahead = Some(ahead);
        }
        self
    }

    /// The room this route keeps, told on the bus and kept in its file by
    /// `tick` at each of the worker's ticks ([`Engine::tick_room`]), when
    /// this route is the lamp's only voice (#1712: with nothing publishing
    /// `room/state`, the route judged every line in an unknown room).
    pub fn keeping_room(mut self, tick: Box<dyn FnMut(u64) + Send>) -> Self {
        self.room_tick = Some(tick);
        self
    }

    /// At each of the worker's ticks: the room told and kept, if this route
    /// keeps it.
    pub fn tick_room(&mut self, now_us: u64) {
        if let Some(tick) = self.room_tick.as_mut() {
            tick(now_us);
        }
    }

    /// A spoken request whose line the lamp's name began is asked with the
    /// Live route's note beside it (`LAMP_NAME_NOTE=on`, `crate::called`).
    /// Before any turn only.
    pub fn noting_the_name(mut self, note: NameNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.name_note = Some(note);
        }
        self
    }

    /// What the lamp did is told to `did`: its work asked of its parts and
    /// its own turns heard, which the rule for whom it answers takes as
    /// the Live worker's does (#1712: after a hand-over and 104 s, every line
    /// was held as no conversation, where Live took a question about the
    /// work or a reply to its news). Before any turn only.
    pub fn telling_what_it_did(mut self, did: LampDid) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.did = Some(did);
        }
        self
    }

    /// `fired` says whether lamp-name heard the name in a request's line:
    /// the signal for [`wake_not_a_name`] (#3504 finding N4). Before any
    /// turn only.
    pub fn knowing_the_name_fired(mut self, fired: NameFired) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.name_fired = Some(fired);
        }
        self
    }

    /// Each spoken line is asked with `note`'s words beside it: answer it,
    /// when its words or the lamp's name called the lamp; otherwise, it may
    /// not be for the lamp, and then it is left alone (`worker::call_note`,
    /// #1712). Before any turn only.
    pub fn noting_whether_called(mut self, note: CallNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.call_note = Some(note);
        }
        self
    }

    /// A line the rule let out only as the conversation going on is asked
    /// with `note`'s words beside it (`worker::CONVERSATION_ALONE`): this
    /// route's model reads one line of words, not who said it to whom
    /// (#1712). Asked after the request is judged, with its request. Before
    /// any turn only.
    pub fn noting_the_conversation_alone(mut self, note: NameNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.conversation_alone = Some(note);
        }
        self
    }

    /// The first line said after the lamp's own news is asked with `note`'s
    /// words beside it (`worker::AFTER_NEWS_NOTE`): the news's words, still
    /// in this route's history, made a new request read as a follow-up to
    /// that result, answered by the lamp with nothing handed over (#8701).
    /// Asked after the request is judged, with its request. Before any turn
    /// only.
    pub fn noting_after_news(mut self, note: NameNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.after_news = Some(note);
        }
        self
    }

    /// Whether a line let out only as the conversation going on is surely
    /// someone else's, by voice or by a face seen speaking it that is not
    /// the caller's: near the end of the lamp's day only such a line is held
    /// ([`day_alone_held`], #7664). Before any turn only.
    pub fn telling_someone_elses(mut self, someone_elses: Busy) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.someone_elses = Some(someone_elses);
        }
        self
    }

    /// With the skills' files: a called skill's recording also plays for a
    /// line that holds one of that skill's own ask phrases that asks to
    /// play (`crate::requested_audio::asks_to_play_or_skill_ask`, #5749).
    /// Before any turn only.
    pub fn playing_for_skill_asks(mut self, asks: SkillAsks) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.skill_asks = Some(asks);
        }
        self
    }

    /// Each turn says in the journal whether `remember` was among the
    /// functions its chat was given, how many calls of each function it
    /// made, and whether its chat begun on the early words stood for round
    /// 1 (`LAMP_MEMORY_REPLACES=on`, #2510): names and counts only. Before
    /// any turn only.
    pub fn noting_turn_tools(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.note_tools = on;
        }
        self
    }

    /// A test's copy of each turn's tools line, as it is said.
    #[cfg(test)]
    fn keeping_turn_tools_journal(mut self, journal: Arc<Mutex<Vec<String>>>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.tools_journal = Some(journal);
        }
        self
    }

    /// A test's copy of each end-of-request line for a make refused for
    /// the person's own words for its start, as it is said (#8451).
    #[cfg(test)]
    fn keeping_their_ask_journal(mut self, journal: Arc<Mutex<Vec<String>>>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.their_ask_journal = Some(journal);
        }
        self
    }

    /// The answer's first piece is said once `words` words have come whole,
    /// if no sentence or clause ended sooner: for a voice asked one request
    /// a piece (`LAMP_SECOND_SPEECH=gemini`), whose first sound otherwise
    /// waits for the whole first sentence (#1712: through the relay, 1.89 s
    /// from the chat's first event to the first audio). Before any turn
    /// only.
    pub fn cutting_first_words(mut self, words: usize) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.first_words = Some(words);
        }
        self
    }

    /// Whether the answer's first piece goes as soon as the text so far ends
    /// in `!` or `?` (#9658; on unless a test turns it off): "Hey!" goes to the
    /// voice when it is written, not when the next piece's whitespace comes.
    /// The same holds as for a clause apply. Before any turn only.
    pub fn cutting_first_at_mark(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.first_at_mark = on;
        }
        self
    }

    /// The model looks by calling [`LOOK_CALL`], not only by its words: the
    /// coordinator is asked for the turn's full look (`LookAsked`, as for a
    /// skill's look step), the lamp says [`LOOKING`] if the model said
    /// nothing, and the turn ends there; its picture comes in the look turn
    /// after it (the first builder on #1712: a phrase rule is easy to trip).
    /// Before any turn only.
    pub fn looking_by_call(mut self) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_by_call = true;
        }
        self
    }

    /// `LAMP_LOOK_BEFORE_WORDS=on` ([`crate::look_first::ENVIRONMENT`]): with
    /// [`Self::looking_by_call`], once a spoken turn's answer opens with the
    /// lamp's words for a look ("Let me look."), nothing more the model
    /// writes in that round is said or kept; the round ends in the look, by
    /// its call or, with none, asked as the call would ask it. A round that
    /// calls other functions lets the hold go for the rounds after it
    /// ([`crate::look_first`]). Before any turn only.
    pub fn looking_before_words(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_before_words = on;
        }
        self
    }

    /// `LAMP_LOOK_SAYS_AT_ONCE=on` ([`crate::look_at_once::ENVIRONMENT`]):
    /// with [`Self::looking_by_call`] and the look's force
    /// (`LAMP_LOOK_ASKED_FORCED`), a spoken line whose first round the force
    /// makes call [`LOOK_CALL`] hears [`LOOKING`] as that round is asked,
    /// from its clip rendered ahead when there is one, in place of the one
    /// said after the call; that round's answer is held as one that opened
    /// with it, a round that fails or is not begun in time ends in the look
    /// as one with no call does, and the look turn after it says no look
    /// phrase of its own and never ends in silence. Before any turn only.
    pub fn saying_looks_at_once(mut self, on: bool) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.look_says_at_once = on;
        }
        self
    }

    /// `LAMP_SECOND_SKILL_LOOK=on` ([`SKILL_LOOK_ENVIRONMENT`]): a call that
    /// `skill` says goes to the skills, answered with `"look": true` (a
    /// skill's look step, #941), asks the coordinator for the turn's full
    /// look as [`LOOK_CALL`] does: the round's other calls are answered,
    /// the lamp says [`LOOKING`] if nothing of the answer was said, and the
    /// turn ends there, with no round for the model to say it will look;
    /// the picture comes in the look turn after it, as on the Live route.
    /// Before any turn only.
    pub fn looking_for_skills(mut self, skill: SkillCall) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.skill_look = Some(skill);
        }
        self
    }

    /// A push on the body during a skill's search (`body/hand`, read into
    /// `pushed` by [`crate::search_pushed::read_from`], #2904) ends it here
    /// as a spoken stop would: no look call of that conversation runs for
    /// [`crate::search_pushed::QUIET_US`] unless the person asks again in
    /// words, and the next request they ask is told
    /// ([`crate::search_pushed::NOTE`]). Before any turn only.
    pub fn stopping_searches_by_hand(
        mut self,
        pushed: Arc<Mutex<crate::search_pushed::SearchPushed>>,
    ) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.search_pushed = Some(pushed);
        }
        self
    }

    /// `heard` is told each spoken request's words once they are in and it
    /// is to be answered, before its chat begins: a search can start while
    /// the model's first round runs (#1712). Before any turn only.
    pub fn hearing_words(mut self, heard: WordsHeard) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.words_heard = Some(heard);
        }
        self
    }

    /// A call `hold` says is not the lamp's is not run: the model is told
    /// it was not done ([`crate::policy_holds::HELD`]), as the Live route
    /// tells it of a call the Policy holds (#1712: on lamp-4ace on 19 Oct
    /// "Yes, give me five minutes", said to someone else, set a timer).
    /// A request's change of the schedule is kept whole across its rounds
    /// ([`crate::policy_holds::Change`]): a set `hold` holds runs once a
    /// cancel or a move of the same request took its one away, still put to
    /// the Policy's gate, and a cancel or a move it lets run is held once a
    /// set of the request was held. A schedule call held so ends the request
    /// once its round's calls are answered: the model is asked nothing more,
    /// and the lamp says nothing, or [`CANCELLED_NOT_SET_LINE`] when a cancel
    /// of the request took its one away and nothing replaced it (#9003).
    /// Before any turn only.
    pub fn holding_calls(mut self, hold: CallHold) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.hold = Some(hold);
        }
        self
    }

    /// A call of a heard line that `hold` says starts a made skill's said
    /// start where nothing shows the line was said to the lamp is held as
    /// [`Self::holding_calls`] holds one: not run, and the model is told it
    /// was not done (#7448, with `LAMP_MADE_SKILL_SAID` on; the first
    /// builder at 20:55 on 17 Nov). Before any turn only.
    pub fn holding_said_starts(mut self, hold: SaidHold) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.said_hold = Some(hold);
        }
        self
    }

    /// With `LAMP_POLICY_HOLDS_ACTIONS=on` (#800, #1712): each call of a
    /// spoken turn is put to `gate` before it runs, which waits for the
    /// Policy's decision about the turn; a round's calls together, so the
    /// round waits `policy_holds::WAIT` at most. One it holds is not run: the model
    /// is told it was not done ([`crate::policy_holds::HELD`]), the round's
    /// other calls run as they would, and the turn ends there in silence,
    /// as `not_for_me` ends it: nothing more is said, and the model is not
    /// asked again. Before any turn only.
    pub fn holding_for_the_policy(mut self, gate: PolicyGate) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.policy = Some(gate);
        }
        self
    }

    /// While a task this voice prepared waits for the person's yes, a spoken
    /// request is told so beside its words (`note`, with the tasks part):
    /// this route's history keeps the words of its last exchanges, not its
    /// calls, so without it a yes was taken as a new hand-over (#1712).
    /// Before any turn only.
    pub fn noting_a_task_waiting(mut self, note: WaitingNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.task_waiting = Some(note);
        }
        self
    }

    /// A heard line that says a plain no to a task this voice prepared and
    /// read back drops it at once (`declined`, with the tasks part, #6582):
    /// no later yes starts it, and the line is told so in place of
    /// [`Engine::noting_a_task_waiting`]'s note. Before any turn only.
    pub fn declining_a_task_waiting(mut self, declined: TaskDeclined) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.task_declined = Some(declined);
        }
        self
    }

    /// A heard line that is a whole plain yes to a task this voice prepared
    /// and read back starts it in code (`yes`, with the tasks part, #7027),
    /// before the chat round begins: on lamp-9adf 2 of 5 such yeses were
    /// lost, one to a chat round that never began, one to a model that
    /// answered in words and called nothing. The line is told so in place
    /// of [`Engine::noting_a_task_waiting`]'s note. Before any turn only.
    pub fn taking_a_task_yes(mut self, yes: TaskYes) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.task_yes = Some(yes);
        }
        self
    }

    /// While the work this voice handed over last is still open, a spoken
    /// request is told so in one line (`note`, with the tasks part, #7930):
    /// on c0a4 (ROW c0a4-6) "Hey Lamp, how far is it?" right after a
    /// hand-over got "How far is what?" and no call. Asked off the
    /// runtime's thread only while work was handed over. Before any turn
    /// only.
    pub fn noting_open_work(mut self, note: OpenWorkNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.open_work = Some(note);
        }
        self
    }

    /// A spoken line whose own words spell the person's name at setup is
    /// told `note`'s words beside them, the read-back to say with the name
    /// as a word (#5580 row 2: with the nudge off, the model read "W a l t e
    /// r." back as "W-A-L-T-E-R"). Asked with the line's final words, for
    /// that turn only. Before any turn only.
    pub fn noting_a_spelled_name(mut self, note: WordsNote) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.spelled_name = Some(note);
        }
        self
    }

    /// Each judged turn's verdict is said with `told` (#1155): held back,
    /// or answered when it was judged and let out. Before any turn only.
    pub fn telling_verdicts(mut self, told: Verdicts) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.verdicts = Some(told);
        }
        self
    }

    /// Each answered turn's decision is said with `told` (`voice/decision`,
    /// #7267), with the names of the functions it called. Before any turn
    /// only.
    pub fn telling_decisions(mut self, told: Decisions) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.decisions = Some(told);
        }
        self
    }

    /// Each answered or failed turn's exchange with the model is said with
    /// `told` (`voice/exchange`, #9211): its calls in order and its stages'
    /// times; its words (the line sent, the reply, each call's arguments
    /// and result) only when lamp-peek said monitor mode on as the
    /// turn's rounds were asked (`lamp_ipc::monitor`). Before any turn
    /// only.
    pub fn telling_exchanges(mut self, told: Exchanges) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.exchanges = Some(told);
        }
        self
    }

    /// A spoken request is told, beside its words, that the air has been
    /// stuffy a while, when `note` says so (`LAMP_AIR_FACTS=on`,
    /// `crate::air_told`, as the Live route tells it), and `heard` is told
    /// the request once its answer's first audio goes: only then is the
    /// note spent, so a line cut short before any word keeps it (the
    /// reviewer's P3 on #1960). Before any turn only.
    pub fn noting_the_air(mut self, note: TaskNote, heard: AirHeard) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.air = Some((note, heard));
        }
        self
    }

    /// The Stuffy air skill's own line said whole (`Control::AirSaid`,
    /// #8773) is told `said`, with when, which marks the air's note told
    /// then ([`Self::noting_the_air`]'s): the model is not told again for
    /// three hours that it may suggest a window. Before any turn only.
    pub fn marking_the_air_said(mut self, said: Arc<dyn Fn(u64) + Send + Sync>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.air_said = Some(said);
        }
        self
    }

    /// The Stuffy air skill's own line was said whole at `at_us`
    /// ([`Self::marking_the_air_said`]); nothing without the air's note.
    pub fn air_said(&self, at_us: u64) {
        if let Some(said) = &self.shared.air_said {
            said(at_us);
        }
    }

    /// A spoken turn whose first round is slow makes one soft sound
    /// (sixth-P3; always on a lamp). Before any turn only.
    pub fn waiting_with_a_sound(mut self, on: bool) -> Self {
        if on {
            let shared = Arc::get_mut(&mut self.shared);
            debug_assert!(shared.is_some(), "the wait sound is set before any turn");
            if let Some(shared) = shared {
                shared.cues = Some(Arc::default());
            }
        }
        self
    }

    /// Words cut short by a held line are let go, not answered in its
    /// place, when they open with a word said to a person ("Ma'am, could
    /// …") or the held line does ("Sir, what time is this?"): talk between
    /// people, not to the lamp (`LAMP_NAME_SAID_TO_A_PERSON=on`, #3945's
    /// c0a4 run 2 on 29 Oct). Before any turn only.
    pub fn letting_go_cut_words_said_to_a_person(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared);
        debug_assert!(shared.is_some(), "set before any turn");
        if let Some(shared) = shared {
            shared.cut_to_a_person = on;
        }
        self
    }

    /// A turn whose first round has not begun within its bound says
    /// [`DOWN_LINE`] (always on a lamp). Before any turn only.
    pub fn saying_when_down(mut self, on: bool) -> Self {
        if on {
            let shared = Arc::get_mut(&mut self.shared);
            debug_assert!(shared.is_some(), "the down line is set before any turn");
            if let Some(shared) = shared {
                shared.down = Some(Arc::default());
            }
        }
        self
    }

    /// (#7346, done-when 4): while the chat is
    /// refused with the usage limit, a heard line that plainly asks for a
    /// light or volume change ([`limit_local::matched`]) runs that function
    /// with no model and says its own short line, rendered ahead
    /// ([`FixedClips`]), and a due timer or reminder is rung with its own
    /// line ([`limit_ring`], #7642). Only with the down line, whose run of
    /// refusals knows the limit. Before any turn only.
    pub fn for_limit_language(mut self, language: Option<crate::language::Language>) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.limit_local = language.is_none();
        }
        self
    }

    /// The owner's language in place of the one read at start (`None`:
    /// English), for its fixed lines: a test's, as the environment is read
    /// once per process.
    #[cfg(test)]
    pub(crate) fn in_language(mut self, language: Option<crate::language::Language>) -> Self {
        let shared = Arc::get_mut(&mut self.shared);
        debug_assert!(shared.is_some(), "the language is set before any turn");
        if let Some(shared) = shared {
            shared.language = language;
        }
        self
    }

    /// Whether a turn after a quiet spell opens with [`ANNOUNCEMENT`], said
    /// because this voice cannot be Gemini's: off when it is the lamp's only
    /// voice (`LAMP_VOICE_ROUTE=second`, `--only-voice`), with no other voice
    /// to differ from. Before any turn only.
    pub fn announcing(mut self, on: bool) -> Self {
        let shared = Arc::get_mut(&mut self.shared);
        debug_assert!(shared.is_some(), "the announcement is set before any turn");
        if let Some(shared) = shared {
            shared.announce = on;
        }
        self
    }

    /// A look reads its picture with `look` (`--eyes-look`: the voice's own
    /// still from `camera/image`, `look_topic`).
    pub fn looking(mut self, look: Look) -> Self {
        self.look = Some(look);
        self
    }

    /// `LAMP_LOOK_ANSWER_OUTLASTS`: how a look's turn sent on for its cut
    /// answer reads the eye: the still that look took, which is older than a
    /// fresh look's may be by as long as it has been since that look's turn
    /// first read it. It is read within [`crate::sight::FULL_FRESH`] and
    /// that time, so exactly as old as it may have been then, never older
    /// (the re-review's P3 on #9896: a fixed 45 s from the first cut was
    /// short by the time from the still to that cut and from the coordinator
    /// sending the look on to its turn). The coordinator sends it with a
    /// picture only while the eye's file holds that look's own still, by its
    /// id. Before any turn only.
    pub fn looking_again(mut self, look: LookWithin) -> Self {
        self.look_again = Some(look);
        self
    }

    /// Take one input. Must run inside a tokio runtime: a turn is a task.
    /// Input for a retired request, or for a request other than the
    /// current one, is dropped; the worker loop has checked authority.
    /// The wait sounds and the down lines rendered now, as the worker
    /// starts, so the first turn after a restart has its "hmm" ready and
    /// the speech connection is warm (#3755). Each renders once; one that
    /// fails is tried again at the next line. In a runtime only.
    pub fn render_lines(&self) {
        if let Some(cues) = &self.shared.cues {
            cues.render(&self.shared.services);
        }
        if let Some(down) = &self.shared.down {
            down.render(&self.shared.services, self.shared.language);
        }
        self.render_fixed_answers();
    }

    /// The fixed answers switched on, rendered ahead in the owner's
    /// language, so none waits on the voice after a cut ([`FixedClips`]).
    fn render_fixed_answers(&self) {
        let shared = &self.shared;
        let lines: Vec<&'static str> = [
            (true, crate::spoken_stop::LINE),
            (true, crate::make_skill_local::WONT_MAKE_LINE),
            // The one-face forget's "Okay, I'll keep it." (#8185), the same
            // way: in the owner's language only from its clip.
            (
                shared.one_face_reads && shared.language.is_some(),
                crate::remember::KEPT_IT_LINE,
            ),
            // The make's opening for a bare make_skill call (#7554), in
            // every language, so its first audio never waits on the voice.
            (
                shared.make_opening_ahead,
                crate::make_skill_agent::MAKE_OPENING,
            ),
            // The look's phrase said as a forced look's round is asked
            // (`LAMP_LOOK_SAYS_AT_ONCE`), so it never waits on the voice.
            (shared.look_says_at_once, LOOKING),
        ]
        .into_iter()
        .filter_map(|(on, line)| on.then_some(line))
        // At the limit, the light's and volume's own lines,
        // rendered while the voice still answers (#7346).
        .chain(
            lamp_actions::SAID_LINES
                .into_iter()
                .chain([LIMIT_TIMER_DONE, LIMIT_REMINDER_DUE])
                .filter(|_| shared.limit_local),
        )
        // And the pieces the time is said from there (#7642), last.
        .chain(limit_local::time_pieces().filter(|_| shared.limit_local))
        .collect();
        shared
            .fixed_clips
            .render(&shared.services, shared.language, lines);
        // The care line (`LAMP_CARE_LINE`), rendered ahead for the lamp's
        // region and language now, so a voice down later still says it (the
        // first builder's P2 on #7752). Rendered again the next time if not.
        if let Some(care) = &shared.care {
            let line = care.line();
            if care.clip(&line).is_none() {
                let (care, services) = (care.clone(), shared.services.clone());
                tokio::spawn(async move {
                    let clip =
                        clip_up_to(services.speak(line.clone()), crate::care_line::MOST_SAMPLES)
                            .await;
                    if clip.is_empty() {
                        eprintln!(
                            "lamp-voice second: the care line could not be rendered ahead; trying again at the next line"
                        );
                    } else {
                        care.keep_clip(&line, clip);
                    }
                });
            }
        }
    }

    pub fn submit(&mut self, input: ProviderInput) {
        // A line the lamp begins itself, the owner's with
        // `LAMP_LAMP_LINES_OWNER` (#9373): asked before the input is taken
        // apart; `None` for every other input.
        let lamp_line = self.lamp_line_owner(&input);
        if lamp_line.is_some()
            && let ProviderInput::Written { request, .. } | ProviderInput::Reminder { request, .. } =
                &input
        {
            self.lamp_line = Some(*request);
        }
        match input {
            ProviderInput::Start {
                request,
                session,
                privacy_generation,
                continues,
                continues_cut_off,
                after_stop,
                follows_on,
                over_the_lamps_voice,
                soft_lead_us,
                heard_of_cut,
                ..
            } => {
                // Token acquisition is the Start-processing observation boundary,
                // before other callbacks or locks can span a forget.
                // Events still queued upstream have no cache token yet.
                // An offer of seen activity is answered only in the line
                // right after it (#6543).
                crate::seen_yes::turn_began(request);
                // the call rule: an answer this line cut before any of
                // it reached the speaker was never heard. Its words count
                // for nothing: the route's own end of them comes back to
                // now, and the rule is told (#9697, 494 on gd, 12 Dec).
                if let Some(cut) = heard_of_cut.as_ref().filter(|cut| cut.samples == 0) {
                    self.shared.unheard(cut.request);
                }
                let previous = self.begun_last;
                // Begun over nothing of the lamp's but the last request's
                // wait sound: the person going on after a pause, not a
                // cut-in (lamp-4ace on 21 Oct at 18:36, the first builder on
                // #2602). Begun in the clear for the room's talk, the
                // conversation and the cut-in note, but with no voice print:
                // the sound is in its first samples, and on lamp-52e6 (21 Oct
                // 22:14-22:16) one such line of three read 0.17 against its
                // own voice and was held.
                let over_the_wait_sound = over_the_lamps_voice
                    && previous.is_some_and(|(previous, _)| {
                        let only = self.shared.only_its_wait_sound(previous);
                        if only {
                            eprintln!(
                                "lamp-voice second: request {request} began over only request {previous}'s wait sound: taken as begun in the clear"
                            );
                        }
                        only
                    });
                let over_the_lamps_voice = over_the_lamps_voice && !over_the_wait_sound;
                // `LAMP_NAME_WORDS`: every turn before this one is over for
                // its second read, kept for a coming name or not; but a line
                // whose rule waits on its read keeps it, for its rule to
                // finish if its turn is dropped (`Ruler::turn_dropped`).
                if let Some(rule) = &self.shared.name_rule {
                    rule.retire_for_a_newer_line(request.saturating_sub(1));
                }
                if !self.begin(request, session) {
                    return;
                }
                // The first line after a stop: what was stopped is never
                // asked again, in its place or joined to it.
                if after_stop {
                    self.let_go_cut(&format!("request {request} is the first line after a stop"));
                    // the call rule: the lamp's words ended at the stop,
                    // by now at the latest; what it says next counts from here.
                    self.shared.words_end_at_the_cut();
                    // The rule hears of it before this line is judged.
                    if let Some(did) = &self.shared.did {
                        did(Did::Stopped);
                    }
                }
                // the call rule: a line begun over the lamp's voice cut
                // it, as the coordinator cut the answer to take the line: its
                // words end here too, as at a stop.
                if over_the_lamps_voice {
                    self.shared.words_end_at_the_cut();
                }
                room(|room| {
                    room.heard(request, monotonic_us());
                    if over_the_lamps_voice {
                        room.began_over_the_lamp(request);
                    }
                });
                if over_the_lamps_voice {
                    self.shared.begun_over_the_lamp(request);
                }
                if let Some(hearing) = &self.shared.hearing {
                    hearing(
                        request,
                        if over_the_wait_sound {
                            Heard::BeganOverTheWaitSound
                        } else {
                            Heard::Began {
                                over_the_lamps_voice,
                            }
                        },
                    );
                }
                // The voice's connection opened while the person speaks, not
                // by the answer's first sentence (#1712).
                tokio::spawn(self.shared.services.warm());
                // The down line rendered by a person's first line too, not
                // only after a turn: a lamp started while the relay is down
                // has it for that line (lamp-52e6, #1195's run of 21 Oct).
                // Once only; a turn's chat begins after the line ends, but a line
                // said over the lamp's voice begins here too, and a short line
                // can end before a slow relay's render does: once a start, the
                // render can overlap a turn.
                if let Some(down) = &self.shared.down {
                    down.render(&self.shared.services, self.shared.language);
                }
                // And the fixed answers, one failed at the start tried again.
                self.render_fixed_answers();
                // The wait sounds too, as the line begins, not only once its
                // words are heard: one rendered by the time the chat is due
                // makes its "hmm" (#3755).
                if let Some(cues) = &self.shared.cues {
                    cues.render(&self.shared.services);
                }
                // A new line is not the sentence unless it is said to be.
                crate::thread::count_only(None);
                // Going on from a request whose end went early and was given
                // up when the person spoke again: its words begin this one,
                // as Gemini, which heard them, is told (`CUT_OFF_NOTE`). Only
                // that request's own words, in this session: taken at every
                // start, so none are kept for a later one. With none heard
                // yet (given up before its speech to text finished), this
                // one is asked alone (the reviewer on #1168).
                let last = self
                    .shared
                    .heard_last
                    .lock()
                    .ok()
                    .and_then(|mut last| last.take());
                // The line before's words, for a chain (`LAMP_JOIN_CUT_WORDS`).
                let heard_before = last.clone();
                let now = (self.shared.clock)();
                // How long after the line before it, in this session, this
                // one began (`LAMP_JOIN_CUT_WORDS`).
                let after_end = self
                    .timing
                    .as_ref()
                    .filter(|kept| kept.session == session && kept.request < request)
                    .and_then(|kept| {
                        kept.ended
                            .map(|end| (kept.request, now.saturating_duration_since(end)))
                    });
                // The line before's own link, which one its words
                // begin goes on with.
                let before_link = self
                    .timing
                    .as_ref()
                    .filter(|kept| kept.session == session && kept.request < request)
                    .map(|kept| (kept.request, kept.link, kept.began));
                // Only an explicit cut-off continuation inherits words.
                // A bare call opens the admission window on its own turn.
                let before = last
                    .filter(|(of, _)| continues_cut_off && previous == Some((*of, session)))
                    .map(|(_, words)| words);
                // A stop to tell: this request's own, or one left by the
                // request begun just before it in this session. Left when that
                // one was never asked (heard nothing, held, or replaced before
                // its chat), or, for a request going on from it, when it was
                // asked and then given up. Never past the coordinator's 2 min
                // (the reviewer on #1175).
                if let Ok(mut untold) = self.shared.stop_untold.lock() {
                    let now = tokio::time::Instant::now();
                    let within =
                        std::time::Duration::from_micros(crate::not_speech::TELL_STOP_WITHIN_US);
                    let left = untold.take().filter(|stop| {
                        previous == Some((stop.request, session))
                            && (!stop.asked || continues_cut_off)
                            && now.saturating_duration_since(stop.since) <= within
                    });
                    *untold = match (after_stop, left) {
                        (true, _) => Some(StopToTell {
                            request,
                            since: now,
                            asked: false,
                        }),
                        (false, Some(stop)) => Some(StopToTell {
                            request,
                            asked: false,
                            ..stop
                        }),
                        (false, None) => None,
                    };
                }
                // Its link: the line before's, when it begins with that
                // line's words, else its own.
                let folded = before.is_some();
                // Folded into the line before: that is its host (#7267).
                if folded
                    && let Some((host, _, _)) = before_link
                    && let Ok(mut hosted) = self.shared.hosted.lock()
                {
                    *hosted = Some((request, host));
                }
                let (link, began) = match before_link.filter(|_| folded) {
                    Some((_, link, began)) => (link, began),
                    None => (after_end, now),
                };
                if !folded
                    && !after_stop
                    && let Some((of, words)) = heard_before
                    && let Some((before, before_link, before_began)) = before_link
                    && of == before
                {
                    // Chained after the line before: that is its host.
                    if let Ok(mut hosted) = self.shared.hosted.lock() {
                        *hosted = Some((request, of));
                    }
                    self.chain_heard(request, (of, words, before_began), before_link);
                }
                let (audio, heard) = mpsc::channel(AUDIO_QUEUE);
                let sound = Arc::new(AtomicBool::new(false));
                let checked = self.sounds_checked.then(|| sound.clone());
                let marks = Arc::new(Marks {
                    cut_in: self.cut_in_told && over_the_lamps_voice && !after_stop,
                    follows_on,
                    sound: sound.clone(),
                    called: AtomicBool::new(false),
                    privacy: privacy_generation,
                    count_only: AtomicBool::new(false),
                    step_call: AtomicBool::new(false),
                    setup_input: Mutex::new(None),
                    stop_words: Mutex::new(None),
                    after_end: link,
                    folded,
                    over_the_lamps_voice,
                    began: Some(began),
                    soft_lead_us: AtomicU64::new(soft_lead_us),
                });
                let said = Arc::new(Mutex::new((0, 0)));
                self.timing = Some(LineTiming {
                    request,
                    session,
                    ended: None,
                    link,
                    began,
                });
                let memory_scope = self.memory_scope(request, session, true, None);
                let lease = memory_scope.as_ref().map(|scope| scope.lease());
                // The memory's note, asked now while the person speaks, off
                // the loop, so it is in by the line's end (lamp-4ace, 22 Oct
                // 17:45: asked at the end, it held the loop 300 ms and came
                // 60 ms too late).
                if let Some(ahead) = &self.shared.note_ahead {
                    (ahead.begin)(told_scope(&self.shared, lease.as_ref()));
                }
                let task = tokio::spawn(spoken(
                    self.shared.clone(),
                    (
                        SpokenTurn {
                            request,
                            session,
                            privacy_generation,
                            captured: false,
                            setup_words: None,
                            enrollment_generation: crate::remember_speaker::generation(),
                        },
                        lease,
                        marks.clone(),
                    ),
                    heard,
                    checked,
                    said.clone(),
                    before,
                    continues
                        .then_some(previous)
                        .flatten()
                        .filter(|(_, of)| *of == session)
                        .map(|(from, _)| from),
                ));
                self.turn = Some(Turn {
                    request,
                    audio: Some(audio),
                    sound,
                    said,
                    marks,
                    task,
                    memory_scope,
                    name_rule: self.shared.name_rule.clone(),
                });
            }
            ProviderInput::Audio {
                request,
                samples,
                read_completed_at_us,
                ..
            } => {
                let Some(turn) = self.turn.as_mut().filter(|turn| turn.request == request) else {
                    return;
                };
                let Some(audio) = turn.audio.as_ref() else {
                    return;
                };
                room(|room| room.hearing(monotonic_us()));
                if let Some(hearing) = &self.shared.hearing {
                    hearing(request, Heard::Samples(&samples));
                }
                // `LAMP_NAME_WORDS`: the turn's sound, for a wake segment's
                // second read.
                if let Some(rule) = &self.shared.name_rule {
                    rule.sound(
                        &self.shared.services,
                        request,
                        &samples,
                        read_completed_at_us,
                    );
                }
                if let Ok(mut said) = turn.said.lock() {
                    if said.0 == 0 {
                        said.0 = read_completed_at_us;
                    }
                    said.1 = read_completed_at_us;
                }
                match audio.try_send(LinePart::Sound(samples, read_completed_at_us)) {
                    Ok(()) => {}
                    // The task already failed the turn itself.
                    Err(mpsc::error::TrySendError::Closed(_)) => turn.audio = None,
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        self.turn = None;
                        self.urgent.push_back(ProviderOutput::TurnFailed {
                            request,
                            stage: FailedStage::InputOpen,
                            reason: Fault::Local,
                        });
                    }
                }
            }
            // Ended by a confident verdict (`LAMP_ENDPOINT_PAUSE_JOIN`): its
            // answer's first sound waits for the rest of the grace.
            ProviderInput::PauseJoin {
                request, kept_ms, ..
            } => {
                if self.shared.pause_join
                    && self
                        .turn
                        .as_ref()
                        .is_some_and(|turn| turn.request == request)
                    && let Ok(mut kept) = self.shared.pause_kept.lock()
                {
                    *kept = Some((
                        request,
                        tokio::time::Instant::now() + Duration::from_millis(kept_ms),
                        None,
                    ));
                    eprintln!(
                        "lamp-voice second: request {request}: ended by a confident verdict: its answer's first sound waits {kept_ms} ms more, for the line to go on (LAMP_ENDPOINT_PAUSE_JOIN)"
                    );
                }
            }
            // A cut-in committed before its yield's words came, and they
            // came a stop phrase (`LAMP_STOP_WORDS_COMMIT_WAITS`, #5076):
            // read by the turn's task once its own words are in, before its
            // End, which the coordinator held for them.
            ProviderInput::StopWords { request, words, .. } => {
                if let Some(turn) = self.turn.as_ref().filter(|turn| turn.request == request)
                    && let Ok(mut stop_words) = turn.marks.stop_words.lock()
                {
                    *stop_words = Some(words);
                }
            }
            // The line has gone quiet for a moment: its words so far are
            // asked for, the stream kept open (`LAMP_SECOND_EARLY_FINALIZE`).
            // A pause that can't be queued only loses the time it saves.
            ProviderInput::Paused { request, .. } => {
                if let Some(audio) = self
                    .turn
                    .as_ref()
                    .filter(|turn| turn.request == request)
                    .and_then(|turn| turn.audio.as_ref())
                {
                    let _ = audio.try_send(LinePart::Pause);
                }
            }
            // Only the lamp's name: told with the line's words, as Gemini's
            // model is told with its End (#1712).
            ProviderInput::Called { request, .. } => {
                if let Some(turn) = self.turn.as_ref().filter(|turn| turn.request == request) {
                    turn.marks.called.store(true, Ordering::Release);
                }
            }
            // The line's speech (the same caller), before its End and
            // so before the rule judges it.
            ProviderInput::Voiced {
                request,
                blocks,
                span_ms,
                median,
                upper_tenth,
                ..
            } => {
                if let Some(voiced) = &self.shared.line_voiced {
                    voiced(
                        request,
                        same_caller::Voiced {
                            blocks,
                            span_ms,
                            median,
                            upper_tenth,
                        },
                    );
                }
            }
            // Setup controls require the exact capture span and both current
            // privacy generations, before the actual input End.
            ProviderInput::SetupInput {
                request,
                privacy_generation,
                camera_generation,
                capture,
            } => {
                if crate::onboarding::walk_v2::on()
                    && capture.valid()
                    && !self.shared.private_now.load(Ordering::SeqCst)
                    && self.privacy == Some((true, camera_generation, true, privacy_generation))
                    && let Some(turn) = self.turn.as_ref().filter(|turn| {
                        turn.request == request && turn.marks.privacy == privacy_generation
                    })
                    && turn
                        .said
                        .lock()
                        .is_ok_and(|said| *said == (capture.first_read_us, capture.last_read_us))
                    && let (Ok(mut proof), Ok(mut authority)) = (
                        turn.marks.setup_input.lock(),
                        self.shared.setup_authority.lock(),
                    )
                {
                    *proof = Some(capture);
                    *authority = Some((request, privacy_generation));
                }
            }
            // Onboarding's sentence (#1803): set before the line's end, read
            // by the turn's task once its words are in. Its sound is not kept,
            // so no later line's speech to text hears it (the reviewer-lead
            // on #2031).
            ProviderInput::CountOnly { request, .. } => {
                self.timing.take_if(|kept| kept.request == request);
                if let Some(turn) = self.turn.as_ref().filter(|turn| turn.request == request) {
                    turn.marks.count_only.store(true, Ordering::Release);
                    crate::thread::count_only(Some(request));
                }
            }
            // Begun while onboarding is under way (#3748): a sleep asked
            // in it is not now.
            ProviderInput::Onboarding { request, .. } => {
                crate::sleep_asked::mark_onboarding(request);
            }
            // The look the coordinator still holds as this line begins
            // (`LAMP_LOOK_CARRIES_STILL`): only it, with its still, may go
            // with this line ([`carry_parked_look`]).
            ProviderInput::LookHeld {
                request,
                look,
                still,
                ..
            } => {
                if let Ok(mut held) = self.shared.look_held.lock() {
                    *held = Some((request, look, still));
                }
            }
            // The coordinator let that look go before the line answered it
            // (its parked lines did not end in time, one of them played, a
            // newer look, a push): it is carried no more, and the route's
            // own parked ask of it goes too, so no later look turn takes it
            // (the re-review's P3 on #9756).
            ProviderInput::LookLetGo { request, look, .. } => {
                if let Ok(mut held) = self.shared.look_held.lock() {
                    held.take_if(|(line, of, _)| *line == request && *of == look);
                }
                self.shared.let_go_carried(
                    |carried| carried.line == request && carried.ask.request == look,
                    "the coordinator let it go",
                );
                if let Some((ask, _)) = self
                    .shared
                    .look_parked
                    .lock()
                    .ok()
                    .and_then(|mut parked| parked.take_if(|(ask, _)| ask.request == look))
                {
                    eprintln!(
                        "lamp-voice second: request {}: its parked look was let go: the coordinator let it go (LAMP_LOOK_CARRIES_STILL)",
                        ask.request
                    );
                    self.let_go_parked_note();
                    if let Ok(mut thread) = crate::thread::THREAD.lock() {
                        thread.look_let_go(ask.request);
                    }
                }
            }
            // The walk under way or not (#5931): this process's own, read
            // as the model's words are said ([`crate::onboarding::model_words`]).
            ProviderInput::WalkUnderWay {
                on,
                updating,
                state,
                ..
            } => {
                crate::onboarding::set_under_way(on);
                // The first update's waiting line (#6284): this process's own.
                crate::onboarding::set_updating(updating);
                // Where the walk stands (#8871): this process's own.
                crate::onboarding::walk_v2::set_state(
                    state
                        .filter(|lines| on || lines.explicit_start_required)
                        .map(|lines| *lines),
                );
            }
            ProviderInput::LongMakeHeard { request, key, .. } => {
                if key.len() <= 160 {
                    let lease = self
                        .memory_lease()
                        .filter(|lease| lease.key().request == request);
                    let out = self.shared.out.clone();
                    let sent_key = key.clone();
                    if !crate::tools::walk_runtime::long_heard(
                        request,
                        key.clone(),
                        lease,
                        move || {
                            let _ = out.blocking_send(ProviderOutput::LongMakeFinished {
                                request,
                                key: sent_key,
                            });
                        },
                    ) {
                        self.urgent
                            .push_back(ProviderOutput::LongMakeFinished { request, key });
                    }
                }
            }
            // Begun in a computer's turn: the rule takes its line as a call,
            // as a tap's, whenever its words are judged.
            ProviderInput::TurnOpened { request, .. } => {
                if let Some(opened) = self.shared.opened.as_ref() {
                    opened(request);
                }
            }
            // Begun while onboarding waits for a call (#3504): read by the
            // turn's task once its words are in.
            ProviderInput::StepCall { request, .. } => {
                if let Some(turn) = self.turn.as_ref().filter(|turn| turn.request == request) {
                    turn.marks.step_call.store(true, Ordering::Release);
                }
            }
            ProviderInput::End {
                request,
                sound,
                cut_in,
                ..
            } => {
                // Before the rule judges the line: a cut-in over the lamp's
                // answer is judged as one (#828).
                if cut_in && let Some((told, _)) = &self.shared.ask_again {
                    told(request);
                }
                if let Some(kept) = self.timing.as_mut().filter(|kept| kept.request == request) {
                    kept.ended = Some((self.shared.clock)());
                }
                if let Some(turn) = self.turn.as_mut().filter(|turn| turn.request == request) {
                    room(|room| {
                        if sound {
                            room.ended_as_sound(request, monotonic_us());
                        } else {
                            room.ended(request, monotonic_us());
                        }
                    });
                    turn.sound.store(sound, Ordering::Release);
                    // Closing the queue is the end of input for the task.
                    turn.audio = None;
                    if let Some(hearing) = &self.shared.hearing {
                        hearing(request, Heard::Ended);
                    }
                    if let Some(heard) = &self.shared.line_heard
                        && let Ok(said) = turn.said.lock()
                        && said.0 != 0
                    {
                        heard(request, *said);
                    }
                }
            }
            ProviderInput::Written {
                request,
                session,
                text,
                look,
                search,
                quoted,
                look_of,
                ..
            } => {
                // A look turn sent on for a cut answer takes what that turn
                // parked, only as that look's own turn and while it is
                // fresh, and when its answer was first cut
                // (`LAMP_LOOK_ANSWER_OUTLASTS`); otherwise it is let go
                // first, its note with it.
                let first_cut = look
                    .then(|| self.take_parked_answer(request, look_of))
                    .flatten();
                // When this look's turn first read the eye, for its turn
                // sent again (the same `look_of`), whatever the route
                // parked for it or let go; a look's first turn is kept as
                // that.
                let first_read = match (look_of, self.look_read) {
                    (Some(of), Some((read, at))) if look && of == read => Some(at),
                    _ => None,
                };
                if look
                    && first_read.is_none()
                    && let Some(of) = look_of
                {
                    self.look_read = Some((of, Instant::now()));
                }
                // The note for the picture of the look asked (a skill's, by
                // [`picture_note`], or [`HEAD_STILL_NOTE`]), kept for this
                // session's look turn: taken
                // here, once, as any other turn would let it go.
                let picture_note_kept = self
                    .shared
                    .look_note
                    .lock()
                    .ok()
                    .and_then(|mut note| note.take())
                    .filter(|(of, _)| look && *of == session)
                    .map(|(_, note)| note);
                // The route's own look asked in a spoken turn, and its
                // asker's scope, read before the asker's turn is let go
                // (`LAMP_LOOK_TOLD`, `LAMP_LOOK_KEPT_WITH_ASK`).
                let look_turn = self.look_turn(request, session, look, look_of);
                // `LAMP_LOOK_SAYS_AT_ONCE`: whether this look turn goes on
                // from the look of the line that said its phrase at once,
                // kept before its task begins.
                let at_once = look
                    && !search
                    && self.look_turn_at_once(
                        session,
                        look_turn.as_ref().map(|turn| turn.ask.request).or(look_of),
                    );
                if let Ok(mut kept) = self.shared.look_turn_at_once.lock() {
                    *kept = at_once.then_some(request);
                }
                // What it took, kept while it is answered: a newer line that
                // cuts it first parks them again (`LAMP_LOOK_ANSWER_OUTLASTS`).
                let answering = look.then(|| LookAnswering {
                    request,
                    ask: look_turn.as_ref().map(|turn| turn.ask.clone()),
                    note: picture_note_kept.clone().map(|note| (session, note)),
                    first_cut,
                    marks: self.shared.look_note_set.load(Ordering::SeqCst),
                    look_of,
                });
                if !self.begin(request, session) {
                    // Refused (retired): its look never runs, and the asking
                    // exchange is kept as it stands (Twelve's P3 on #8019).
                    if let Some(turn) = &look_turn
                        && let Ok(mut thread) = crate::thread::THREAD.lock()
                    {
                        thread.look_let_go(turn.ask.request);
                    }
                    return;
                }
                // A search's own turn: the search a push may end goes on
                // from now (#2904).
                if search {
                    self.shared
                        .search_pushed(|pushed| pushed.went_on(monotonic_us()));
                }
                // The lamp taking a look: the eye's newest picture goes with
                // the words, as on the Live route. With none, the model is
                // told it saw nothing, never left to describe a picture it
                // was not given (sixth-P2, #1044).
                // A model that takes no picture is never sent one.
                let sees = self.shared.services.sees();
                if look && !sees {
                    eprintln!(
                        "lamp-voice second: the lamp looked: no picture with request {request}: the model takes none"
                    );
                }
                // A look's turn sent on for its cut answer goes with the
                // still that look took, read within `FULL_FRESH` plus the
                // time since the look's turn first read it
                // (`LAMP_LOOK_ANSWER_OUTLASTS`, [`Engine::looking_again`]):
                // by then it is older than a fresh look's still may be (the
                // re-review's P2 on #9896: after cc-11's 13.6 s line it
                // would have gone as "I couldn't see it"), whether or not
                // the route parked anything for it.
                let read = || match (&self.look_again, first_read) {
                    (Some(again), Some(at)) => Some(again(crate::sight::FULL_FRESH + at.elapsed())),
                    _ => self.look.as_ref().map(|look| look()),
                };
                let picture = (look && sees)
                    .then(|| match read() {
                        Some(Ok(jpeg)) => Some(jpeg),
                        Some(Err(why)) => {
                            eprintln!(
                                "lamp-voice second: the lamp looked: no picture with request {request}: {why}"
                            );
                            None
                        }
                        None => {
                            eprintln!(
                                "lamp-voice second: the lamp looked: no picture with request {request}: no look file"
                            );
                            None
                        }
                    })
                    .flatten();
                if let Some(jpeg) = &picture {
                    eprintln!(
                        "lamp-voice second: the lamp looked: a picture of {} bytes went with request {request}",
                        jpeg.len()
                    );
                }
                let text = if look && picture.is_none() {
                    crate::speak_up::NO_LOOK_NOTE.to_owned()
                } else {
                    text
                };
                // A full look whose still never came reaches here as the
                // no-look note without `look` (`sight::Look::turn`): a
                // look all the same, with its 5 s and its line (the reviewer
                // on #1154).
                let looking = look || text == crate::speak_up::NO_LOOK_NOTE;
                // The look's note (a skill's for its picture, or the route's
                // own look's [`HEAD_STILL_NOTE`]) goes after the question,
                // in the same words beside the picture; with no picture it would ask
                // the model about one it was not given, so it is left out.
                let text = match picture_note_kept {
                    Some(note) if picture.is_some() => {
                        eprintln!(
                            "lamp-voice second: request {request}: the look's note for the picture goes with it"
                        );
                        format!("{text}{note}")
                    }
                    Some(_) => {
                        eprintln!(
                            "lamp-voice second: request {request}: no picture, so the look's note for it is left out"
                        );
                        text
                    }
                    None => text,
                };
                // The can't-tell note after everything else, for a look of
                // the route's own with its picture, a call's or one the words
                // began (`LAMP_LOOK_SAYS_CANT_TELL`): told what it is, the
                // variant that keeps "it may be what they mean".
                let told_given = look_turn
                    .as_ref()
                    .is_some_and(|turn| turn.told && turn.ask.args.told.is_some());
                let text = turn_state::Snapshot::picture(
                    text,
                    look && !search,
                    picture.is_some(),
                    told_given,
                );
                // An add-on's quoted line is never the person's: no one's
                // memory is read or written with it (#2530 part 2).
                let memory_scope = if quoted {
                    eprintln!(
                        "lamp-voice second: request {request} is an add-on's quoted line: asked with no functions, kept out of memory"
                    );
                    // Its exchange never reaches the memory's journal either.
                    crate::remember::keep_out(request);
                    None
                } else if crate::onboarding::learn_later::is_ask(&text) {
                    // The walk's "What should I call you?" (#7876): its own
                    // line, said with no chat; no one's memory is read for
                    // it, and its exchange is kept out of memory.
                    eprintln!(
                        "lamp-voice second: request {request} is the walk's ask for a name: nothing read from memory, nothing kept (LAMP_FACE_LEARN_LATER)"
                    );
                    crate::remember::keep_out(request);
                    // The next line is its answer, judged by the model.
                    crate::onboarding::learn_later::asked_now();
                    None
                } else if let Some(scope) = look_turn
                    .as_ref()
                    .and_then(|turn| turn.kept.clone())
                    .and_then(|scope| self.scope_of(request, session, scope))
                {
                    // The look goes on from the turn that asked it, in its
                    // scope (`LAMP_LOOK_KEPT_WITH_ASK`).
                    let kept_lease = scope.lease();
                    let whose = if kept_lease
                        .scope()
                        .and_then(|scope| scope.person())
                        .is_some()
                    {
                        "the asker's"
                    } else {
                        "the room's"
                    };
                    eprintln!(
                        "lamp-voice second: request {request}: the look goes on from request {} in {whose} scope (LAMP_LOOK_KEPT_WITH_ASK)",
                        look_turn.as_ref().map_or(0, |turn| turn.ask.request)
                    );
                    Some(scope)
                } else {
                    self.long_make_scope(request, session).or_else(|| {
                        self.memory_scope(request, session, false, lamp_line.as_deref())
                    })
                };
                let lease = memory_scope.as_ref().map(|scope| scope.lease());
                // What was said of the look goes beside the picture, before
                // its note (`LAMP_LOOK_TOLD`); never without a picture.
                let told = look_turn
                    .filter(|turn| turn.told && picture.is_some())
                    .map(|turn| {
                        // With a memory scope, hits only in the asker's; a
                        // voice without one reads them as its lines do.
                        let hits = match &self.memory {
                            Some(_) => match turn.hits {
                                Some(scope) => LookHits::In(self.scope_of(request, session, scope)),
                                None => LookHits::None,
                            },
                            None => LookHits::In(None),
                        };
                        let hits = if turn.held { LookHits::None } else { hits };
                        (turn.ask, hits)
                    });
                let shared = self.shared.clone();
                let begun = Instant::now();
                let task = tokio::spawn(async move {
                    // Quoted data cannot reach either chat on the agent route.
                    // Keep it out of look enrichment and resumable speech too.
                    if quoted && shared.services.agent_route() {
                        return agent_reply::say_quote(&shared, request, &text).await;
                    }
                    let text = match told {
                        Some((ask, hits)) => {
                            look_told_text(&shared, request, &ask, hits, text).await
                        }
                        None => text,
                    };
                    answer(
                        &shared,
                        (request, lease),
                        text,
                        Asker::Written {
                            looking,
                            search,
                            quoted,
                        },
                        None,
                        picture,
                        Vec::new(),
                        Times::new(begun, shared.measure_stages),
                        None,
                        None,
                    )
                    .await
                });
                self.turn = Some(Turn {
                    request,
                    audio: None,
                    sound: Arc::default(),
                    said: Arc::default(),
                    marks: Arc::default(),
                    task,
                    memory_scope,
                    name_rule: self.shared.name_rule.clone(),
                });
                if let Some(answering) = answering
                    && let Ok(mut kept) = self.shared.look_answering.lock()
                {
                    *kept = Some(answering);
                }
            }
            ProviderInput::Reminder {
                request,
                session,
                text,
                late,
                late_by_ms,
                also,
                again,
                ids,
                timer,
                ..
            } => {
                // A timer alone is rung at the usage limit with its own
                // line; one said with others, as a reminder (#7642).
                let timer = timer && also.is_empty();
                // `fixed reminder wording` (#9784): a reminder or a timer
                // on time, alone and not again, said as the lamp's own line,
                // a timer with the ring's timer words (the room-talk scene's
                // water item is a timer, so it never hit the reminder-only
                // line: reminder_fixed 0 in the 2 of 2 blocks with the switch
                // on, Nova 10 Dec).
                let fixed = (self.reminders_fixed
                    && crate::provider_worker::reminder_plain(&also, late, late_by_ms, again))
                .then(|| {
                    let ring = crate::language::ring_words(self.shared.language, timer);
                    format!("{ring} {}", text.trim()).trim_end().to_owned()
                });
                // Deferred unless this route is the lamp's only voice and the
                // lamp says its reminders: standing by, Gemini says them once
                // it is back.
                let note = if self.reminders {
                    crate::provider_worker::reminder_note(&text, &also, late, late_by_ms, again)
                } else {
                    Err(ReminderDeferral::Disabled)
                };
                let note = match note {
                    Ok(note) => note,
                    Err(reason) => {
                        self.urgent.push_back(ProviderOutput::ReminderDeferred {
                            request,
                            session,
                            reason,
                        });
                        return;
                    }
                };
                if !self.begin(request, session) {
                    return;
                }
                // Each one its known creator set rang: their linked record
                // (`LAMP_SERVICE_RECORDS_REMINDERS`).
                crate::service_records::reminder_rows::said(
                    &ids,
                    crate::service_records::unix_ms(),
                );
                // Reminder data is not something to remember because it
                // was said (as on the Live route).
                crate::remember::keep_out(request);
                // The room's memory, as for any turn the lamp writes (#1794),
                // or with `LAMP_LAMP_LINES_OWNER` the owner's (#9373).
                let memory_scope = self.memory_scope(request, session, false, lamp_line.as_deref());
                let lease = memory_scope.as_ref().map(|scope| scope.lease());
                let shared = self.shared.clone();
                let task = tokio::spawn(async move {
                    // Untrusted reminder data must never be a prompt for a
                    // tool-capable agent. The agent route has no legacy chat.
                    if shared.services.agent_route() {
                        let earlier =
                            !crate::provider_worker::reminder_plain(&also, late, late_by_ms, false);
                        let mut prefix = String::new();
                        if again {
                            prefix.push_str(crate::language::reminder_cue(shared.language, true));
                            prefix.push(' ');
                        }
                        prefix.push_str(if earlier {
                            crate::language::reminder_cue(shared.language, false)
                        } else {
                            crate::language::ring_words(shared.language, timer)
                        });
                        // Each validated item has its own bounded render.
                        // A long first item cannot consume the next item's budget.
                        for (index, item) in std::iter::once(&text).chain(&also).enumerate() {
                            let line = if index == 0 {
                                format!("{prefix} {}", item.trim())
                            } else {
                                format!(" {}", item.trim())
                            };
                            if !agent_reply::deliver(&shared, request, &line, Some(index)).await {
                                return;
                            }
                        }
                        return complete_fixed(&shared, request).await;
                    }
                    if let Some(line) = fixed {
                        return say_reminder_fixed(&shared, request, line).await;
                    }
                    answer(
                        &shared,
                        (request, lease),
                        note,
                        Asker::Reminder { timer },
                        None,
                        None,
                        Vec::new(),
                        Times::new(Instant::now(), shared.measure_stages),
                        None,
                        None,
                    )
                    .await
                });
                self.turn = Some(Turn {
                    request,
                    audio: None,
                    sound: Arc::default(),
                    said: Arc::default(),
                    marks: Arc::default(),
                    task,
                    memory_scope,
                    name_rule: self.shared.name_rule.clone(),
                });
            }
        }
    }

    /// A due reminder is said, as the Live route says it, rather than
    /// deferred: when this route is the lamp's only voice
    /// (`LAMP_VOICE_ROUTE=second`) and the lamp says its reminders
    /// (`LAMP_SCHEDULE_SPEAK`). Before any turn only.
    pub fn saying_reminders(mut self, on: bool) -> Self {
        self.reminders = on;
        self
    }

    /// Fixed reminder wording (#9784): a due reminder said on time, alone and not again
    /// (`provider_worker::reminder_plain`) is said as the lamp's own line,
    /// with no chat asked ([`say_reminder_fixed`]). Before any turn only.
    pub fn saying_reminders_fixed(mut self, on: bool) -> Self {
        self.reminders_fixed = on;
        self
    }

    /// A new turn replaces any older one. False for a retired request.
    fn begin(&mut self, request: u64, session: u64) -> bool {
        if request <= self.retired_through {
            return false;
        }
        if let Ok(mut proof) = self.shared.setup_authority.lock() {
            *proof = None;
        }
        self.cut_short(request - 1);
        self.look_answer_cut(&format!("request {request} began"));
        self.turn = None;
        // The relay's routes this turn's chat and speech keep to its end are
        // settled now, for every turn begun, spoken, written or a reminder,
        // before it is warmed or asked (#2882, reviewer-two's P2 on #2919).
        self.shared.services.turn_begins();
        self.begun_last = Some((request, session));
        if let Ok(mut begun) = self.shared.begun.lock() {
            *begun = Some((request, session));
        }
        // So is a look asked by the route's own call: any other turn lets
        // it go, and its asking exchange is kept as it stands. With
        // LAMP_LOOK_OUTLASTS_WORDLESS it is parked instead, and one parked
        // too long ago is let go now.
        self.let_go_stale_parked_look();
        if let Ok(mut asked) = self.shared.look_asked.lock()
            && let Some(ask) = asked.take()
        {
            if self.shared.look_outlasts
                && let Ok(mut parked) = self.shared.look_parked.lock()
            {
                eprintln!(
                    "lamp-voice second: request {request} began before request {}'s look: the look is parked, not let go (LAMP_LOOK_OUTLASTS_WORDLESS)",
                    ask.request
                );
                if let Some((older, _)) = parked.replace((ask, Instant::now()))
                    && let Ok(mut thread) = crate::thread::THREAD.lock()
                {
                    thread.look_let_go(older.request);
                }
                // The note set for this look, if one is kept, is marked as
                // its own, so letting it go never takes a newer one.
                let mark = self.shared.look_note.lock().map_or(0, |note| {
                    if note.is_some() {
                        self.shared.look_note_set.load(Ordering::SeqCst)
                    } else {
                        0
                    }
                });
                self.shared.look_parked_note.store(mark, Ordering::SeqCst);
            } else if let Ok(mut thread) = crate::thread::THREAD.lock() {
                thread.look_let_go(ask.request);
            }
        }
        // A skill's note for its picture is for the look turn alone, which
        // takes it before it begins: any other turn lets it go, but one
        // whose look is parked (LAMP_LOOK_OUTLASTS_WORDLESS) keeps it with
        // the look, let go with it, and so does one a cut look turn parked
        // with no ask (LAMP_LOOK_ANSWER_OUTLASTS, a skill's look: the
        // Reviewer-lead's P2 on #9896).
        let parked = self
            .shared
            .look_parked
            .lock()
            .is_ok_and(|parked| parked.is_some())
            || self
                .shared
                .look_answer_parked
                .lock()
                .is_ok_and(|parked| parked.is_some());
        if !parked
            && let Ok(mut note) = self.shared.look_note.lock()
            && let Some((of, _)) = note.take()
        {
            eprintln!(
                "lamp-voice second: request {request} began: the skill's note for session {of}'s picture is let go"
            );
        }
        self.urgent.push_back(ProviderOutput::Started {
            request,
            session,
            waiting_for_barrier: false,
        });
        true
    }

    /// With `LAMP_SAID_AS_HEARD=on`, the words of `cut.request`'s answer
    /// played before a line or a Stop cut it ([`crate::said_as_heard::heard`]),
    /// and how many words it sent in all. `None` when this route sent no
    /// answer for it, or a newer one since.
    pub fn said_as_heard(&self, cut: crate::said_as_heard::HeardOfCut) -> Option<(String, usize)> {
        let said = self.shared.said.lock().ok()?;
        (said.0 == cut.request && !said.1.is_empty()).then(|| {
            (
                crate::said_as_heard::heard(&said.1, cut.samples),
                crate::said_as_heard::words_in(&said.1),
            )
        })
    }

    /// Requests up to `through` are over (spoken over, completed or
    /// abandoned): their task stops and their unsent output is dropped.
    pub fn retire_through(&mut self, through: u64) {
        self.retired_through = self.retired_through.max(through);
        // Retire second reads at the same boundary as their turns.
        // A line whose rule waits on its read keeps it, as at a newer
        // line's start; a stop retired it already (`stop_through`).
        if let Some(rule) = &self.shared.name_rule {
            rule.retire_for_a_newer_line(self.retired_through);
        }
        if let Ok(mut proof) = self.shared.setup_authority.lock()
            && proof.is_some_and(|(request, _)| request <= through)
        {
            *proof = None;
        }
        self.cut_short(self.retired_through);
        // A look a line carried that a newer line cut before it answered it
        // goes back as parked, as it was: the coordinator still holds the
        // parked look and sends it on once that line too ends with nothing
        // played, as `LAMP_LOOK_OUTLASTS_WORDLESS` alone does (the
        // independent review's P2 on #9756). A mute or a privacy close
        // (`privacy`, read first) and a stop (`stop_through`) let it go
        // before this.
        let through = self.retired_through;
        // A stop's carry the line has not told ended yet (cut before its
        // turn ran) is let go, never put back, and its end is told here, so
        // the coordinator never sends the look on after the stop (the final
        // re-review's P3 on #9756).
        let stop_told = self.shared.let_go_stop_carry(
            through,
            "a newer line cut the stop before it told the look ended",
        );
        let put_back_told = self
            .shared
            .put_back_carried(
                |carried| carried.line <= through,
                "a newer line began before its line answered it",
            )
            // One owed by a line put back earlier (a refused still), now cut
            // before it answered: told now.
            .or_else(|| self.shared.take_put_back_owed(through));
        if crate::barge_in::retire(
            self,
            self.turn.as_ref().map(|turn| turn.request),
            self.retired_through,
        ) {
            self.turn = None;
        }
        let retired = self.retired_through;
        // A retired line's output goes. A carried look's end told here goes
        // to the look outcomes, which no retire filters: every authority the
        // worker installs, a renewal every 20 ms among them, retires again
        // (the review's P2 on #9756). It is told once: its carry was taken
        // once.
        self.urgent
            .retain(|event| output_request(event).is_none_or(|r| r > retired));
        for told in [stop_told, put_back_told].into_iter().flatten() {
            self.shared.tell_look_outcome(told);
        }
    }

    /// Requests up to `through` were stopped, not cut by a newer line: the
    /// authority holds no owner (a hand or head stop, a spoken stop, the
    /// mute, a gap, or their turn over). As [`Self::retire_through`], but
    /// the words of one still being answered are let go, not kept for the
    /// next line, and so are words cut short before and not yet taken:
    /// stopped words never come back in a later line's place or joined to
    /// it (a reviewer's P2 on the join, 22 Oct: "Lamp, play some jazz", a
    /// hand stop, then "what time is it?" was asked as one line).
    pub fn stop_through(&mut self, through: u64) {
        // the call rule: with no owner the lamp is quiet. A hand or head
        // stop, the mute or a gap cut its words now, and a turn over ended
        // them already: they end here at the latest, in the route and the
        // rule, so a later line, told of the stop or not, never starts a
        // fresh 20 s (Reviewer-three's P2 on #8892).
        self.shared.went_quiet();
        // `LAMP_NAME_WORDS`: a stopped turn's second read ends here.
        if let Some(rule) = &self.shared.name_rule {
            rule.retire(through);
        }
        // A look turn stopped is no answer to park
        // (`LAMP_LOOK_ANSWER_OUTLASTS`).
        if let Ok(mut answering) = self.shared.look_answering.lock() {
            answering.take_if(|answering| answering.request <= through);
        }
        let stopped = self
            .shared
            .in_flight
            .lock()
            .ok()
            .and_then(|mut in_flight| in_flight.take_if(|carried| carried.request <= through));
        if let Some(stopped) = stopped {
            eprintln!(
                "lamp-voice second: request {}: stopped before its answer: its words are let go, not kept for the next line",
                stopped.request
            );
        }
        self.let_go_cut("a stop came after it");
        // A look a stopped line carried goes, never put back (the
        // re-review's P2 on #9756); a stop line's that it has not told ended
        // yet is told here, as the retire tells it (the final re-review's P3
        // on #9756).
        let stop_told = self.shared.let_go_stop_carry(
            through,
            "the stop was stopped before it told the look ended",
        );
        // A put-back owed by a stopped line is never told: the coordinator lets
        // its own look go on the stop.
        self.shared.take_put_back_owed(through);
        self.shared
            .let_go_carried(|carried| carried.line <= through, "its line was stopped");
        // A look asked is not dropped here: an authority with no owner
        // also comes as the asking turn ends ("Let me look." said), before
        // the look's picture comes with the next request (lamp-06c1, ROW on
        // #8019: 17 of 17 looks dropped). A mute or privacy close drops it
        // (`privacy`), a spoken stop or a close (`thread::close_now`), and
        // any other turn begun (`begin`).
        // Nor do its words heard and not yet asked go on in a chain
        // ([`Self::chain_heard`]).
        if let Ok(mut last) = self.shared.heard_last.lock() {
            last.take_if(|(of, _)| *of <= through);
        }
        // A name waiting for the line after it carries to none
        // (the former name wait): the stopped turn is dropped, never
        // kept for its words.
        if self
            .turn
            .as_ref()
            .is_some_and(|turn| turn.request <= through)
        {
            self.turn = None;
        }
        self.retire_through(through);
        if let Some(told) = stop_told {
            self.shared.tell_look_outcome(told);
        }
    }

    /// With `LAMP_JOIN_CUT_WORDS`: the line `of`, just before `request`,
    /// was cut short after its `words` came back but before it was asked, so
    /// they were in no slot and its turn is over. They go on in the chain:
    /// after the words cut short before it, when it began within
    /// [`JOIN_WITHIN`] of that line's end (`link`), the link to be judged at
    /// the next verdict; else on their own, and older ones are let go.
    /// Never when the words are those already kept or in flight, a line
    /// once asked (its answer may have been heard), nor a held line's.
    fn chain_heard(
        &self,
        request: u64,
        (of, words, began): (u64, String, Instant),
        link: Option<(u64, Duration)>,
    ) {
        let held = self
            .shared
            .held_last
            .lock()
            .ok()
            .is_some_and(|last| *last == Some(of))
            || self
                .shared
                .asked_last
                .lock()
                .ok()
                .is_some_and(|last| last.is_some_and(|last| last >= of));
        if self.shared.same_speaker.is_none() || words.trim().is_empty() || held {
            return;
        }
        // A stop or "never mind" withdraws the chain before it, as it does
        // in a line's own verdict (a reviewer's P2 on the chain, 22 Oct), in
        // any room (reviewer-three's P2, 23 Oct): before the busy room's
        // return below, which only skips the chaining.
        if says_stop(&words) {
            self.let_go_cut(&format!(
                "request {of}, cut short before it was asked, says stop or never mind (LAMP_JOIN_CUT_WORDS)"
            ));
            return;
        }
        // Chained not in a busy room: there a line cut while its verdict waits (the
        // Policy's, up to 2 s) is as likely talk to someone else
        // (reviewer-three, 23 Oct: "…after lunch." then "Lamp, what's on my
        // calendar?" was asked as one line).
        let busy_now = crate::room_told::room()
            .lock()
            .is_ok_and(|mut room| room.at(monotonic_us()) == crate::room_told::Room::Busy);
        if self.shared.busy(of) || busy_now {
            eprintln!(
                "lamp-voice second: request {of}: cut short before it was asked, in a busy room: its words are not chained (LAMP_JOIN_CUT_WORDS)"
            );
            return;
        }
        let Ok(mut cut) = self.shared.cut.lock() else {
            return;
        };
        let in_flight = self
            .shared
            .in_flight
            .lock()
            .ok()
            .is_some_and(|in_flight| in_flight.as_ref().is_some_and(|kept| kept.request >= of));
        if in_flight || cut.as_ref().is_some_and(|kept| kept.request >= of) {
            return;
        }
        let at = began;
        let part = Part {
            request: of,
            text: words,
            at,
            lines: 1,
        };
        let chain = match cut.take() {
            Some(mut chain)
                if chain.said_by == chain.request
                    && link.is_some_and(|(before, gap)| {
                        before == chain.request && gap <= JOIN_WITHIN
                    }) =>
            {
                chain.unchecked.push((chain.request, of));
                chain.parts.push(part);
                chain.request = of;
                chain.said_by = of;
                chain.at = Instant::now();
                chain
            }
            older => {
                if let Some(older) = older {
                    eprintln!(
                        "lamp-voice second: request {}'s words, cut short, are let go: request {of}, cut short before it was asked, did not go on from it (LAMP_JOIN_CUT_WORDS)",
                        older.request
                    );
                }
                Carried::own(of, part.text, at, of)
            }
        };
        eprintln!(
            "lamp-voice second: request {of}: cut short after its words came back, before it was asked; they wait for request {request}'s verdict, a chain of {} lines (LAMP_JOIN_CUT_WORDS)",
            chain.parts.iter().map(|part| part.lines).sum::<u16>()
        );
        *cut = Some(chain);
    }

    /// Words cut short and not yet taken are let go, and the journal says
    /// `why`.
    fn let_go_cut(&self, why: &str) {
        // Words a split line was told go with them (Heron's P3 on #7990).
        if let Ok(mut split) = self.shared.split_before.lock() {
            *split = None;
        }
        if let Some(cut) = self.shared.cut.lock().ok().and_then(|mut cut| cut.take()) {
            eprintln!(
                "lamp-voice second: request {}'s words, cut short, are let go: {why}",
                cut.request
            );
        }
    }

    /// A spoken request up to `through` still being answered, none of its
    /// answer heard, is cut short: its words are kept for the next line, and
    /// the journal says so (#1712: on lamp-4ace on 19 Oct the weather and a
    /// race result were searched, then ended by the next line, which was
    /// held, and were never said).
    fn cut_short(&self, through: u64) {
        let Some(carried) = self
            .shared
            .in_flight
            .lock()
            .ok()
            .and_then(|mut in_flight| in_flight.take_if(|carried| carried.request <= through))
        else {
            return;
        };
        eprintln!(
            "lamp-voice second: request {}: ended before its answer: a newer line began; its words wait for that line's verdict",
            carried.request
        );
        // Cut in its pause's grace, its answer still kept back
        // (`LAMP_ENDPOINT_PAUSE_JOIN`): never lost to another person's line.
        let in_the_grace = self.shared.pause_join
            && self.shared.pause_kept.lock().ok().is_some_and(|kept| {
                kept.is_some_and(|(of, until, _)| {
                    of == carried.request && tokio::time::Instant::now() < until
                })
            });
        if let Ok(mut cut) = self.shared.pause_cut.lock() {
            *cut = in_the_grace.then_some(carried.request);
        }
        if let Ok(mut cut) = self.shared.cut.lock() {
            *cut = Some(carried);
        }
    }

    /// `LAMP_MAKE_AGENT_ONE_PATH=on` (#7418): the count of voice makes
    /// under way ([`crate::make_skill_local::MakeUnderWay`]) is sent as it
    /// changes, with the bound [`crate::make_skill_agent::MAKE_WITHIN`].
    /// Off: never.
    pub fn telling_makes_under_way(mut self, on: bool) -> Self {
        self.makes_under_way = on.then(crate::make_skill_local::under_way);
        self
    }

    /// The makes under way, when their count changed since last told.
    fn makes_changed(&mut self) -> Option<ProviderOutput> {
        let makes = self.makes_under_way.as_mut()?;
        if !makes.has_changed().unwrap_or(false) {
            return None;
        }
        let count = *makes.borrow_and_update();
        Some(ProviderOutput::MakesUnderWay {
            count,
            within_ms: crate::make_skill_agent::MAKE_WITHIN.as_millis() as u64,
        })
    }

    /// A carried look's outcome, before any other output
    /// ([`Shared::look_outcomes`]).
    fn take_look_outcome(&self) -> Option<ProviderOutput> {
        self.shared
            .look_outcomes
            .lock()
            .ok()
            .and_then(|mut outcomes| outcomes.pop_front())
    }

    /// `event`, just taken from the turns' queue, unless an outcome was told
    /// meanwhile: that goes first and `event` next. An outcome is told before
    /// anything its line sends after (its answer's first audio), so once that
    /// is seen the outcome is too, and never goes after it.
    fn after_look_outcome(&mut self, event: ProviderOutput) -> ProviderOutput {
        match self.take_look_outcome() {
            Some(outcome) => {
                self.urgent.push_front(event);
                outcome
            }
            None => event,
        }
    }

    /// The next output ready now, if any.
    pub fn try_output(&mut self) -> Option<ProviderOutput> {
        loop {
            let event = match self.take_look_outcome().or_else(|| self.urgent.pop_front()) {
                Some(event) => event,
                None => match self.output.try_recv() {
                    Ok(event) => self.after_look_outcome(event),
                    // Nothing of a turn's waits: the makes' count, if it
                    // changed (#7418).
                    Err(_) => return self.makes_changed(),
                },
            };
            if self.current_output(&event) {
                return Some(event);
            }
        }
    }

    /// `event`, as if the engine had made it, for a test of what the worker
    /// does with its output.
    #[cfg(test)]
    pub(crate) fn queue_for_test(&mut self, event: ProviderOutput) {
        self.urgent.push_back(event);
    }

    /// The next output, waiting for it.
    #[cfg(test)]
    async fn next(&mut self) -> ProviderOutput {
        loop {
            let event = match self.take_look_outcome().or_else(|| self.urgent.pop_front()) {
                Some(event) => event,
                None => {
                    let event = self.output.recv().await.expect("the engine holds a sender");
                    self.after_look_outcome(event)
                }
            };
            if self.current_output(&event) {
                return event;
            }
        }
    }

    fn current_output(&self, event: &ProviderOutput) -> bool {
        // A carried look's end (`LookCarried`) goes even for a line just
        // retired: the route let the look go as it told it, and the
        // coordinator must not send it on after (the independent re-review's
        // P3 on #9756). It says nothing of the line but that.
        if look_settled(event) {
            return true;
        }
        output_request(event).is_none_or(|r| r > self.retired_through)
            && match event {
                ProviderOutput::RequestedAudio {
                    request,
                    session,
                    offer,
                } => {
                    self.begun_last == Some((*request, *session))
                        && self.shared.scoped_tools.as_ref().is_none_or(|_| {
                            self.turn
                                .as_ref()
                                .and_then(|turn| turn.memory_scope.as_ref())
                                .is_some_and(|scope| {
                                    audio_scope_current(&scope.lease(), &offer.context)
                                })
                        })
                }
                _ => true,
            }
    }
}

/// Whether `event` settles a carried look for the coordinator (`LookCarried`,
/// `LookPutBack`): it goes even for a line just retired, through the
/// engine's and the worker's filters, so the coordinator never sends a look
/// on after a stop or drops one a line only put back (the reviews on #9756).
pub(crate) fn look_settled(event: &ProviderOutput) -> bool {
    matches!(
        event,
        ProviderOutput::LookCarried { .. } | ProviderOutput::LookPutBack { .. }
    )
}

/// The request an output belongs to, as the fixture has it: failures and
/// refusals are owed even for a retired request.
pub(crate) fn output_request(event: &ProviderOutput) -> Option<u64> {
    match event {
        // Owed even for a retired request, as a failure is: an A/B scores
        // every request (#1686's follow-up).
        ProviderOutput::Ready { .. }
        | ProviderOutput::TurnFailed { .. }
        | ProviderOutput::Stages { .. }
        | ProviderOutput::ReminderDeferred { .. }
        | ProviderOutput::InputDiscarded { .. }
        | ProviderOutput::OwnershipAssumed { .. }
        | ProviderOutput::MadeRunNow { .. }
        // The makes under way, tied to no request (#7418).
        | ProviderOutput::MakesUnderWay { .. }
        | ProviderOutput::LongMakeFinished { .. }
        | ProviderOutput::Ended { .. } => None,
        ProviderOutput::Started { request, .. }
        | ProviderOutput::Audio { request, .. }
        | ProviderOutput::GenerationComplete { request }
        | ProviderOutput::Interrupted { request }
        | ProviderOutput::TurnComplete { request, .. }
        | ProviderOutput::Cases { request, .. }
        | ProviderOutput::HoldingAnswer { request, .. }
        | ProviderOutput::RequestedAudio { request, .. }
        | ProviderOutput::Unclear { request, .. }
        | ProviderOutput::LookAsked { request, .. }
        | ProviderOutput::LookCarried { request, .. }
        | ProviderOutput::LookPutBack { request, .. }
        | ProviderOutput::LookAtOnce { request, .. }
        | ProviderOutput::NewsAnswered { request, .. }
        | ProviderOutput::StopAnswered { request }
        | ProviderOutput::SleepAsked { request }
        | ProviderOutput::ServiceCalled { request }
        | ProviderOutput::StepCallHeard { request }
        | ProviderOutput::PersonTranscript { request, .. }
        | ProviderOutput::OwnWordsSaid { request }
        | ProviderOutput::DownLineSaid { request }
        | ProviderOutput::MakeWaiting { request } => Some(*request),
        ProviderOutput::Transcript { request, .. } => *request,
    }
}

/// Play the cached failure once and tell the coordinator it was delivered.
async fn say_cannot(shared: &Shared, request: u64, heard: bool) -> Result<bool, Stop> {
    let Some(clip) = shared
        .down
        .as_ref()
        .filter(|_| heard)
        .and_then(|down| down.cannot_clip())
    else {
        return Ok(false);
    };
    cue(shared, request, clip).await?;
    // The coordinator must not play a second failure cue for this request.
    if !shared.emit(ProviderOutput::DownLineSaid { request }).await {
        return Err(Stop::Gone);
    }
    eprintln!("lamp-voice second: request {request} said it can't answer just now");
    Ok(true)
}

/// The journal line for a line at the usage limit that is no plain ask
/// ([`limit_local_ask`]): its word count only, never its words.
fn limit_local_unmatched_line(request: u64, said: &str) -> String {
    format!(
        "lamp-voice second: request {request}: limit_local: no plain ask matched ({} words)",
        said.split_whitespace().count()
    )
}

/// (#7346, done-when 4): at the usage limit, a
/// heard line that plainly asks for a light or volume change
/// ([`limit_local::matched`]) runs the function the model would have called,
/// through the same runner, and the lamp says that function's own short
/// line ([`short_done_line`], one of [`lamp_actions::SAID_LINES`])
/// from its clip rendered ahead; with none kept, the change alone answers.
/// Told to the coordinator as the limit line is, so no `turn_lost` or
/// limit line follows it. False, with nothing said, when the line is no
/// such ask or its function was refused or failed: the limit's own way
/// then. A line that plainly asks the time
/// ([`limit_local::asks_the_time`], #7642) is answered from the lamp's
/// clock, said from its pieces rendered ahead ([`limit_local::time_said`]);
/// with the clock unknown or a piece not kept, the limit's own way.
async fn limit_local_ask(
    shared: &Shared,
    request: u64,
    said: &str,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> Result<bool, Stop> {
    if limit_local::asks_the_time(said) {
        let clip: Option<Vec<i16>> = crate::local_time::clock_here().and_then(|(hour, minute)| {
            limit_local::time_said(hour, minute)
                .into_iter()
                .map(|piece| shared.fixed_clips.kept(piece))
                .collect::<Option<Vec<_>>>()
                .map(|clips| clips.concat())
        });
        let Some(clip) = clip else {
            eprintln!(
                "lamp-voice second: request {request}: at the usage limit the time was asked, and the clock or its words are not at hand: the limit's own way"
            );
            return Ok(false);
        };
        cue(shared, request, clip).await?;
        eprintln!(
            "lamp-voice second: request {request}: at the usage limit the time was said without the model"
        );
        if !shared.emit(ProviderOutput::DownLineSaid { request }).await {
            return Err(Stop::Gone);
        }
        return Ok(true);
    }
    let Some((name, args)) = limit_local::matched(said) else {
        eprintln!("{}", limit_local_unmatched_line(request, said));
        return Ok(false);
    };
    let began = Instant::now();
    let call = net::ToolCall {
        id: format!("limit-local-{request}"),
        name: name.to_owned(),
        args,
        extra: None,
    };
    let told = run_tool(shared, request, true, &call, scope).await;
    if told.get("error").is_some() {
        eprintln!(
            "lamp-voice second: request {request}: at the usage limit {name} was asked without the model and refused: the limit's own way"
        );
        return Ok(false);
    }
    let line = short_done_line(std::slice::from_ref(&told));
    let clip = line.and_then(|line| {
        lamp_actions::SAID_LINES
            .into_iter()
            .find(|said| *said == line)
            .and_then(|line| shared.fixed_clips.kept(line))
    });
    let spoke = clip.is_some();
    if let Some(clip) = clip {
        cue(shared, request, clip).await?;
    }
    eprintln!(
        "lamp-voice second: request {request}: at the usage limit {name} was done without the model, {} in {} ms",
        if spoke {
            "its own line said"
        } else {
            "no line kept, so nothing said"
        },
        began.elapsed().as_millis()
    );
    if !shared.emit(ProviderOutput::DownLineSaid { request }).await {
        return Err(Stop::Gone);
    }
    Ok(true)
}

/// (#7642, V2's ruling A): at the usage limit a due
/// timer is rung with [`LIMIT_TIMER_DONE`] and a reminder with
/// [`LIMIT_REMINDER_DUE`], from its clip rendered ahead, in place of the
/// chat turn the limit refuses. The turn then ends answered, so the
/// coordinator completes the item with that audio, as said: no ring again,
/// and no attempt lost to the no-audio retries. Told as the lamp's own
/// words ([`ProviderOutput::OwnWordsSaid`]), so it ends no refusal. False,
/// with nothing said, when the clip isn't kept: the limit's way then.
async fn limit_ring(shared: &Shared, request: u64, timer: bool) -> Result<bool, Stop> {
    let line = if timer {
        LIMIT_TIMER_DONE
    } else {
        LIMIT_REMINDER_DUE
    };
    let Some(clip) = shared.fixed_clips.kept(line) else {
        eprintln!(
            "lamp-voice second: request {request}: at the usage limit \"{line}\" isn't rendered yet: the reminder's chat is asked"
        );
        return Ok(false);
    };
    cue(shared, request, clip).await?;
    eprintln!(
        "lamp-voice second: request {request}: at the usage limit the due {} was rung with \"{line}\", no chat asked",
        if timer { "timer" } else { "reminder" }
    );
    if !shared.emit(ProviderOutput::OwnWordsSaid { request }).await {
        return Err(Stop::Gone);
    }
    Ok(true)
}

pub fn fault(error: &net::Error) -> Fault {
    match error {
        net::Error::Url => Fault::Local,
        net::Error::Transport(_) => Fault::Transport,
        net::Error::Timeout(step) if step.contains("connect") => Fault::ConnectTimeout,
        net::Error::Timeout(_) => Fault::ResponseTimeout,
        net::Error::Status(401 | 403) | net::Error::KeyInvalid => Fault::Authentication,
        net::Error::Status(402) => Fault::QuotaExceeded,
        net::Error::Status(429) | net::Error::UsageLimit(_) => Fault::RateLimited,
        net::Error::Status(500..) => Fault::ServerUnavailable,
        net::Error::Status(_) => Fault::ServerRejected,
        net::Error::Protocol(_) => Fault::Protocol,
    }
}

impl Shared {
    /// False once the engine is gone; the task then just ends.
    async fn emit(&self, event: ProviderOutput) -> bool {
        // The calls of the request that failed in this process go to the
        // coordinator, which makes the turn's record, just before the
        // request's end (#8726).
        if let ProviderOutput::TurnComplete { request, .. } = &event {
            let (failed, proofs) = crate::turn_ledger::take(*request);
            if (!failed.is_empty() || !proofs.is_empty())
                && self
                    .out
                    .send(ProviderOutput::Cases {
                        request: *request,
                        failed,
                        proofs,
                    })
                    .await
                    .is_err()
            {
                return false;
            }
        }
        self.out.send(event).await.is_ok()
    }

    /// Waits while `request`'s answer is kept back for its pause's grace
    /// (`LAMP_ENDPOINT_PAUSE_JOIN`, [`ProviderInput::PauseJoin`]), before
    /// anything of the answer goes out or any of its calls runs, so its
    /// words stay where a line begun in the grace finds them (`in_flight`)
    /// and a half request never acts. At once for any other request, past
    /// the grace, or with the switch off. Whether the request may go on:
    /// `false` when a newer line began within its grace (that line has its
    /// words: the half request says and does nothing more), decided once,
    /// at the grace's end, for all of the request's waits. `true` for any
    /// request never kept, and once its grace passed with no newer line.
    /// Whether a line newer than `request` has begun: the person speaks
    /// again, and no wait sound goes over their words (#7332).
    fn newer_line_began(&self, request: u64) -> bool {
        self.begun
            .lock()
            .ok()
            .and_then(|begun| *begun)
            .is_some_and(|(latest, _)| latest > request)
    }

    async fn kept_for_the_pause(&self, request: u64) -> bool {
        let until = match self.pause_kept.lock().ok().and_then(|kept| *kept) {
            Some((of, _, Some(goes_on))) if of == request => return goes_on,
            Some((of, until, None)) if of == request => until,
            _ => return true,
        };
        tokio::time::sleep_until(until).await;
        let newer = self
            .begun
            .lock()
            .ok()
            .and_then(|begun| *begun)
            .is_some_and(|(latest, _)| latest > request);
        let Ok(mut kept) = self.pause_kept.lock() else {
            return !newer;
        };
        match kept.as_mut() {
            Some((of, _, goes_on)) if *of == request => *goes_on.get_or_insert(!newer),
            _ => !newer,
        }
    }

    /// `then` with the search a push may end ([`Engine::stopping_searches_by_hand`]),
    /// if there is one.
    fn search_pushed<T>(
        &self,
        then: impl FnOnce(&mut crate::search_pushed::SearchPushed) -> T,
    ) -> Option<T> {
        let pushed = self.search_pushed.as_ref()?;
        Some(then(
            &mut pushed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        ))
    }

    async fn fail(&self, request: u64, stage: FailedStage, error: &net::Error) {
        self.emit(ProviderOutput::TurnFailed {
            request,
            stage,
            reason: fault(error),
        })
        .await;
    }

    /// When `samples` more of the lamp's words sent at `now_us` will have
    /// been played, after those sent before them ([`Did::Said`]).
    fn said_through(&self, samples: usize, now_us: u64) -> u64 {
        let length_us = samples as u64 * 1_000_000 / u64::from(net::TTS_SAMPLE_RATE);
        let mut until = 0;
        let _ = self
            .said_until_us
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |before| {
                until = before.max(now_us) + length_us;
                Some(until)
            });
        until
    }

    /// A piece of `request`'s answer begins: its words, none for a wait
    /// sound. The first of a newer request's starts its record afresh.
    fn said_piece(&self, request: u64, words: Option<&str>) {
        // Any piece but the wait sound, which marks itself after this.
        if let Ok(mut only) = self.wait_sound_only.lock() {
            *only = None;
        }
        if let Ok(mut said) = self.said.lock() {
            if said.0 != request {
                *said = (request, Vec::new(), crate::not_speech::CallsLeftOut::new());
            }
            // A call written in the answer is left out of the thread
            // (`Thread::lamp_for`), so its words are left out here too, on
            // the same text: its sound still counts (the reviewer's P3 on
            // #2145).
            let words =
                words.filter(|words| said.2.keeps(request, &format!("{} ", words.trim_start())));
            said.1.push(crate::said_as_heard::Piece {
                words: words.map(str::to_owned),
                samples: 0,
            });
        }
    }

    /// Whether all the lamp has sounded for `request` is its wait sound,
    /// sounding still or not.
    fn only_its_wait_sound(&self, request: u64) -> bool {
        self.wait_sound_only
            .lock()
            .is_ok_and(|only| *only == Some(request))
    }

    /// `samples` more of `request`'s newest piece sent.
    fn said_samples(&self, request: u64, samples: usize) {
        if let Ok(mut said) = self.said.lock()
            && said.0 == request
            && let Some(piece) = said.1.last_mut()
        {
            piece.samples += samples as u64;
        }
    }

    /// With the call rule ([`Engine::taking_simple_calls`]), `samples`
    /// more of a fixed line's words sent for `request` ([`play_words`]: a
    /// stop's "Okay, I'll stop there.", the care line): told to the rule as
    /// an answer's are ([`Did::Said`], when they will have been played), and
    /// kept as the end of the lamp's words here, for every time the lamp
    /// speaks the window opens (the product owner, 27 Nov 2026: "any
    /// conversation has a 20s window so reminder, proactive, chatting,
    /// etc."). Without the switch a fixed line tells the rule nothing, as
    /// before: a stop's line keeps no conversation going.
    fn fixed_words_sent(&self, request: u64, samples: usize) {
        if !self.simple_call {
            return;
        }
        let until = self.said_through(samples, monotonic_us());
        if let Some(did) = &self.did {
            did(Did::Said(request, until));
        }
    }

    /// With the call rule, a cut: a stop, or a line begun over the
    /// lamp's voice (the coordinator cuts the answer to take it). The lamp's
    /// words end here, by now at the latest, so the route's own end of them
    /// (`said_until_us`, from which [`Self::said_through`] counts the next
    /// words) is brought back to now, never moved on. What was sent ahead
    /// and never played counts for nothing, and what the lamp says next, a
    /// spoken stop's own line first, counts from the cut, never from after
    /// the cut answer's unplayed rest (the Reviewer-lead's P2 on #8892).
    /// Without the switch, as before.
    fn words_end_at_the_cut(&self) {
        if self.simple_call {
            self.said_until_us
                .fetch_min(monotonic_us(), Ordering::Relaxed);
        }
    }

    /// With the call rule, `request`'s answer cut before any of it was
    /// handed to the speaker: the route's end of the lamp's words comes back
    /// to now ([`Self::words_end_at_the_cut`]), so what is said next counts
    /// from now, not from the unplayed words' end, and the rule is told
    /// ([`Did::Unheard`]). Without the switch, as before.
    fn unheard(&self, request: u64) {
        if !self.simple_call {
            return;
        }
        self.words_end_at_the_cut();
        if let Some(did) = &self.did {
            did(Did::Unheard(request));
        }
    }
    /// With the call rule, the lamp quiet now, the authority holding no
    /// owner ([`Engine::stop_through`]): the route's end of its words comes
    /// back to now, never moved on, and the rule is told
    /// ([`Did::WentQuiet`]). Without the switch, as before.
    fn went_quiet(&self) {
        if !self.simple_call {
            return;
        }
        let now_us = monotonic_us();
        self.said_until_us.fetch_min(now_us, Ordering::Relaxed);
        if let Some(did) = &self.did {
            did(Did::WentQuiet(now_us));
        }
    }

    /// With the call rule, a stop said aloud ("never mind", "stop",
    /// "enough", [`crate::spoken_stop`]), at the stop, before its own line:
    /// the lamp's words end here ([`Self::words_end_at_the_cut`]), and the rule
    /// is told the lamp stopped ([`Did::Stopped`]), as it is told of a hand's
    /// Stop when the next line begins. Without the switch, as before: the
    /// rule hears of no stop said aloud.
    fn stop_said(&self) {
        if !self.simple_call {
            return;
        }
        self.words_end_at_the_cut();
        if let Some(did) = &self.did {
            did(Did::Stopped);
        }
    }

    /// With the call rule, `request`'s line let out by the one rule:
    /// its words may be answered in a held line's place, should one cut
    /// them short ([`Self::words_let_out`]). The newest [`LET_OUT_KEPT`].
    fn let_out_by_the_rule(&self, request: u64) {
        if !self.simple_call {
            return;
        }
        if let Ok(mut let_out) = self.let_out.lock() {
            if let_out.len() == LET_OUT_KEPT {
                let_out.pop_front();
            }
            let_out.push_back(request);
        }
    }

    /// With the call rule (the product owner: the words decide
    /// nothing), whether `carried` may be answered in a held line's place:
    /// only when the one rule let out the line that said them
    /// (`said_by`). On lamp-dbda (28 Nov 08:18, lamp-name stopped) a bare
    /// "Lamp." no rule let out was answered in a held line's place, and the
    /// window its answer opened let played clips chain in for two hours.
    /// Without the switch, always, as before.
    fn words_let_out(&self, carried: &Carried) -> bool {
        !self.simple_call
            || self
                .let_out
                .lock()
                .is_ok_and(|let_out| let_out.contains(&carried.said_by))
    }

    fn announcement_due(&self) -> bool {
        let now = (self.clock)();
        self.answered_at
            .lock()
            .map(|at| at.is_none_or(|at| now.saturating_duration_since(at) >= ANNOUNCE_AFTER))
            .unwrap_or(true)
    }
}

async fn say_owed_care_line(shared: &Shared, request: u64, heard_at: Instant) {
    // `LAMP_CARE_LINE` (#7689): the care line owed, after whatever the
    // model said or failed to say: this care turn's, or one an earlier
    // turn owed when a cut, a stop or a newer line ended it (the P1s on
    // #7752). Not when a newer line took this turn: its answer says it.
    // Never the model's words: the line for the lamp's region and language,
    // from its clip rendered ahead when there is one.
    if let Some(care) = &shared.care
        && let Some(line) = care.owed_line(Instant::now())
        && {
            // The answer it follows is held from memory and the summary
            // too: the line says what the talk was about (the safety read's
            // P2 on #7752).
            crate::remember::keep_out(request);
            crate::care_line::hold_from_summary(request);
            true
        }
        && let Some((played, whole)) = play_words(
            shared,
            (request, heard_at),
            (&line, care.clip(&line), crate::care_line::MOST_SAMPLES),
            "the care line, LAMP_CARE_LINE",
            true,
        )
        .await
    {
        if let Some(clip) = whole {
            care.keep_clip(&line, clip);
        }
        if played == 0 {
            eprintln!(
                "lamp-voice second: request {request}: the care line could not be said: still owed to the next answer"
            );
        } else {
            care.said(&line, Instant::now());
            eprintln!("lamp-voice second: request {request}: the care line followed its answer");
            // Its words are over again, as the answer's were: what reads
            // the lamp's words line by line ends this one too.
            let _ = shared
                .emit(ProviderOutput::Transcript {
                    request: Some(request),
                    text: String::new(),
                    finished: true,
                })
                .await;
        }
    }
}

/// A spoken turn: listen until the queue closes, then answer the words.
/// With `checked` (the sound mark, when sounds are checked), a short sound
/// not heard as a short word is not answered; with a [`Heed`], words it
/// judges not said to the lamp are not either.
async fn spoken(
    shared: Arc<Shared>,
    context: (
        SpokenTurn,
        Option<crate::memory_scope::ScopeLease>,
        Arc<Marks>,
    ),
    mut heard: mpsc::Receiver<LinePart>,
    checked: Option<Arc<AtomicBool>>,
    said: Arc<Mutex<(u64, u64)>>,
    before: Option<String>,
    continues_from: Option<u64>,
) {
    let (mut turn, scope, marks) = context;
    // Captured at Start-arm entry, before begin or any other callbacks:
    // neither a delayed callback nor a task first polled after forgetting
    // may adopt the new generation for this already-processing line.
    let request = turn.request;
    // Known from its start, so a chat begun on its early words is asked
    // with it too.
    let cut_in: Vec<String> = marks
        .cut_in
        .then(|| crate::cut_in_told::NOTE.to_owned())
        .into_iter()
        .collect();
    let begun = Instant::now();
    // The listener kept ready for this line, if one is, of this privacy
    // generation, and still open; otherwise its own, opened now. One found
    // closed is dropped without a word.
    let kept = shared.spare.lock().ok().and_then(|mut spare| spare.take());
    let kept = match kept {
        Some(kept) if kept.generation == marks.privacy => match kept.opening.await {
            Ok(Ok(listener)) if listener.open() => Some(listener),
            _ => None,
        },
        Some(kept) => {
            kept.opening.abort();
            None
        }
        None => None,
    };
    let from = if kept.is_some() {
        "kept ready"
    } else {
        "opened"
    };
    let connected = match kept {
        Some(listener) => Ok(listener),
        None => shared.services.listen().await,
    };
    let mut listener = match connected {
        Ok(listener) => listener,
        Err(error) => {
            shared
                .stages(request, &Times::new(begun, shared.measure_stages))
                .await;
            return shared.fail(request, FailedStage::InputOpen, &error).await;
        }
    };
    // How long the line's sound waited for it, in its 10 ms blocks.
    eprintln!(
        "lamp-voice second: request {request}: speech to text {from} in {} ms, {} ms of the line's sound waiting",
        begun.elapsed().as_millis(),
        heard.len() * 10
    );
    // And the next line's, opened while this one is heard.
    if shared.keep_listener {
        keep_a_listener(&shared, marks.privacy);
    }
    // The words before they are final, for a chat begun on them.
    // An agent can act as soon as it sees a request. A speculative
    // request cannot be taken back when the final transcript changes.
    let agent = shared.services.agent_route();
    let mut early = if shared.prepare && !agent {
        listener.early()
    } else {
        None
    };
    let mut prepared: Option<Prepared> = None;
    let mut words_said = listener.said();
    // The last words speech to text had for this line, interim or final,
    // none empty: a cut-in whose final words come back empty may still have
    // had some on the way ([`words_on_the_way`]).
    let mut interim: Option<String> = None;
    // Every result's words for this line, in order, a result that only
    // grows the one before it standing in its place ([`add_line_words`]):
    // speech to text sends each result's own words, one segment at a time,
    // so a line whose finals all come back empty is judged on all of them,
    // never its last segment alone (#6992).
    let mut line_words: Vec<String> = Vec::new();
    let mut enrollment_audio = None;
    let mut enrollment_audio_valid = true;
    let mut setup_capture_valid = crate::onboarding::walk_v2::on()
        && before.as_ref().is_none_or(|words| words.trim().is_empty())
        && continues_from.is_none()
        && !marks.folded;
    loop {
        tokio::select! {
            Some(words) = next_said(&mut words_said) => {
                if !words.trim().is_empty() {
                    interim = Some(words.clone());
                    add_line_words(&mut line_words, &words);
                }
            }
            part = heard.recv() => match part {
                None => break,
                Some(LinePart::Sound(samples, read_completed_at_us)) => {
                    turn.captured |= !samples.is_empty();
                    setup_capture_valid &= !samples.is_empty() && read_completed_at_us != 0;
                    if shared.remember_speaker {
                        // The microphone clock, not STT's delayed queue:
                        // 16 kHz samples, timestamped when the read ended.
                        let duration_us = (samples.len() as u64).saturating_mul(1_000_000)
                            / u64::from(lamp_audio::CAPTURE_RATE);
                        let began_us = read_completed_at_us.checked_sub(duration_us);
                        match (enrollment_audio, began_us) {
                            (_, _) if samples.is_empty() => enrollment_audio_valid = false,
                            (None, Some(began)) => enrollment_audio = Some((began, read_completed_at_us)),
                            (Some((began, end)), Some(_)) if read_completed_at_us > end => {
                                enrollment_audio = Some((began, read_completed_at_us));
                            }
                            _ => enrollment_audio_valid = false,
                        }
                    }
                    if let Err(error) = listener.send(&samples) {
                        shared.stages(request, &Times::new(begun, shared.measure_stages)).await;
                        return shared.fail(request, FailedStage::InputOpen, &error).await;
                    }
                }
                // Only time is lost if it can't go: the End asks anyway.
                Some(LinePart::Pause) => {
                    if listener.flush().is_ok() {
                        eprintln!("lamp-voice second: request {request}: a pause: its words so far are asked for");
                    }
                }
            },
            Some(said) = next_early(&mut early) => {
                prepared = prepared_on(&shared, (request, scope.as_ref()), prepared, said, (&cut_in, &marks));
            }
        }
    }
    let finishing = Instant::now();
    let times = Times::new(finishing, shared.measure_stages);
    // A line admitted as the room's with the camera allowed (#2807): the
    // known face the cache names as of its end is looked for from the end
    // itself, not once the words are back, which on a lamp is often past the
    // end plus `KEEPER_WAIT` (reviewer-three's P2 on #3108). Whether it is
    // armed (the cache cold at its start, or gone cold by the end plus
    // `KEEPER_WAIT`: on lamp-c0a4 the eyes' known file changed mid-line) is
    // decided there too; with the eyes' view (their passing id beside the
    // known file, `LAMP_EYES_SPEAKING=on`) it keeps only for a face they saw
    // in view as the line began, cold at its start or not: the known file
    // also changes when a known person walks in (El's and reviewer-three's
    // P2s on #3108). Without the eyes' view, a line armed mid-line keeps for
    // nobody, and one begun cold only for a face named within one refresh
    // of its start. Who was seen speaking it is checked once the words are
    // in.
    let late_face = scope
        .as_ref()
        .filter(|scope| scope.may_look_later())
        .map(|lease| {
            let ends = lease.clone();
            let sight = shared.forget_sight.clone();
            tokio::task::spawn_blocking(move || match &sight {
                Some((eyes, known)) => ends.face_at_end_seen(
                    finishing,
                    Some(&|person: &str, since: Instant| {
                        eyes.known_in_view_since(known, person, since)
                    }),
                ),
                None => ends.face_at_end(finishing),
            })
        });
    let finish = listener.finish(request);
    tokio::pin!(finish);
    let finished = loop {
        tokio::select! {
            finished = &mut finish => {
                if shared.measure_stages && finished.is_ok()
                    && let Ok(mut marks) = times.lock() {
                    marks.stt_final_ready_us = Some(monotonic_us());
                }
                break finished
            },
            Some(said) = next_early(&mut early) => {
                prepared = prepared_on(&shared, (request, scope.as_ref()), prepared, said, (&cut_in, &marks));
            }
        }
    };
    // Every early word sent before the words were final counts: a
    // `TurnResumed` just before the end still takes them back.
    while let Some(said) = early.as_mut().and_then(|early| early.try_recv().ok()) {
        prepared = prepared_on(
            &shared,
            (request, scope.as_ref()),
            prepared,
            said,
            (&cut_in, &marks),
        );
    }
    // And the words that came while the final ones were asked for.
    while let Some(words) = words_said.as_mut().and_then(|said| said.try_recv().ok()) {
        if !words.trim().is_empty() {
            add_line_words(&mut line_words, &words);
            interim = Some(words);
        }
    }
    let interim = interim.filter(|words| !words.trim().is_empty());
    let line_words = Some(line_words.join(" ")).filter(|words| !words.trim().is_empty());
    let text = match finished {
        Ok(text) => {
            reached(&times, |times| &mut times.words);
            // Its words, told before anything waits or judges it
            // (`LAMP_NAME_REPEAT_NOT_A_CALL`, #3923).
            if let Some(back) = &shared.words_back {
                let window = said.lock().map_or((0, 0), |said| *said);
                back(request, window, &text);
            }
            eprintln!(
                "lamp-voice second: request {request} heard {} words, the last {} ms after the line ended",
                text.split_whitespace().count(),
                finishing.elapsed().as_millis()
            );
            tell_whose_words(&shared, request, &text);
            text
        }
        Err(error) => {
            eprintln!("lamp-voice second: request {request} speech to text failed: {error}");
            crate::turn_ledger::failed_by(
                request,
                lamp_msgs::doctor::CallKind::Stt,
                &error,
                finishing.elapsed(),
            );
            shared.stages(request, &times).await;
            return shared
                .fail(request, FailedStage::AwaitingResponse, &error)
                .await;
        }
    };
    // Admission still sees the usual evidence, including wake and echo
    // checks. Only this turn's final words can reach the agent.
    let agent_words = agent.then(|| text.clone());
    let setup_words = (setup_capture_valid
        && !text.trim().is_empty()
        && text.len() <= 4_096
        && !text.contains('\0'))
    .then(|| text.clone());
    // A cut-in over the lamp's answer whose final words came back empty,
    // though speech to text had words for it on the way (#4938's replay 2,
    // lamp-06c1 on 3 Nov at 02:34: "Stop Lamp." over a story committed with
    // 760 ms of speech, and its final words were none, so it was answered
    // as a cough). A stop among them is the stop it was
    // (`voice stop`). Other partial words allow a repeat question.
    let on_the_way = words_on_the_way(&text, interim.clone(), marks.over_the_lamps_voice);
    let text = match on_the_way.as_deref() {
        Some(words) if crate::spoken_stop::is_stop_request(words) => {
            eprintln!(
                "lamp-voice second: request {request}: its final words came back empty, but its {} words on the way were a stop: taken as said",
                words.split_whitespace().count()
            );
            words.to_owned()
        }
        _ => text,
    };
    // A cut-in committed before its yield's words came, whose words then
    // came a stop phrase while the commit waited for them (#5076, lamp-52e6
    // on 4 Nov: "Stop, Lamp." over a story, its own words back empty or
    // "Start land."): the stop it was (`LAMP_STOP_WORDS_COMMIT_WAITS`).
    let text = match marks
        .stop_words
        .lock()
        .ok()
        .and_then(|mut words| words.take())
    {
        Some(words)
            if !crate::spoken_stop::is_stop_request(&text)
                && crate::spoken_stop::is_stop_request(&words) =>
        {
            eprintln!(
                "lamp-voice second: request {request}: its {} words were no stop, but its yield's words were: taken as said (LAMP_STOP_WORDS_COMMIT_WAITS)",
                text.split_whitespace().count()
            );
            words
        }
        _ => text,
    };
    // A line in the clear whose final words came back empty, though speech
    // to text had a plain yes or no on the way, while a read-back awaits its
    // answer (#6840, lamp-9adf on 13 Nov: the owner's "Yes." to a calendar
    // move came back as 0 words, opened nothing, and the waiting write was
    // dropped at the next line). Only then, and only when the whole line's
    // words on the way (`line_words`, every result's, not the last segment's
    // alone: "Wait, not that one." then "Okay." is no yes) are the plain yes
    // or no; any other words on the way are thrown away as before, and the
    // journal counts them all. So too while an agent task's read-back waits for its
    // yes (#7027, `agent_tasks::awaits_yes`): the plain yes is then taken in
    // code before the chat round.
    let text = if on_the_way.is_none() && text.trim().is_empty() {
        let awaited = line_words.as_deref().is_some_and(|words| {
            crate::services::answer_awaited(words)
                || crate::skill_write_yes::answer_awaited(request, Instant::now())
                || crate::agent_tasks::awaits_yes(Instant::now())
        });
        match answer_on_the_way(&text, line_words.clone(), awaited) {
            Some(words) => {
                eprintln!(
                    "lamp-voice second: request {request}: its final words came back empty; its {} words on the way answer a waiting read-back: taken as said (#6840)",
                    words.split_whitespace().count()
                );
                words
            }
            None => {
                // A line lamp-name heard called at its start keeps them: the
                // person said "Hey Lamp" to it, and words a little off are
                // better than no answer at all (#9697, lamp-dbda on 11 Dec:
                // 9 called lines with their final words empty were held
                // silent in an office of people talking, against 2
                // answered). Any other line throws them away, as before.
                let window = said.lock().map_or((0, 0), |said| *said);
                let clear = !marks.over_the_lamps_voice
                    && !near_playback(window.0, shared.said_until_us.load(Ordering::Relaxed));
                let called = called_at_its_start(shared.name_in_line.as_ref(), window, clear);
                match (called, line_words.as_deref()) {
                    (Some(score), Some(words)) if !words.trim().is_empty() => {
                        eprintln!(
                            "lamp-voice second: request {request}: its final words came back empty; its {} words on the way go to it: lamp-name heard it called at its start at {score:.3} (#9697)",
                            words.split_whitespace().count()
                        );
                        words.to_owned()
                    }
                    _ => {
                        if let Some(words) = line_words.as_deref() {
                            eprintln!(
                                "lamp-voice second: request {request}: its final words came back empty; its {} words on the way are thrown away (#6840)",
                                words.split_whitespace().count()
                            );
                        }
                        text
                    }
                }
            }
        }
    } else {
        text
    };
    // Snapshot the actual line before name carries or older words are
    // joined. Those may belong to someone else and never prove this name.
    let enrollment_allowed = shared.remember_speaker
        && !marks.count_only.load(Ordering::Acquire)
        && scope.as_ref().is_some_and(|lease| lease.is_current());
    let enrollment = if enrollment_allowed && enrollment_audio_valid {
        shared.enrollment_sight.as_ref().and_then(|eyes| {
            let (began_us, ended_us) = enrollment_audio?;
            let now_us = monotonic_us();
            let now = Instant::now();
            let from = now.checked_sub(Duration::from_micros(now_us.checked_sub(began_us)?))?;
            let to = now.checked_sub(Duration::from_micros(now_us.checked_sub(ended_us)?))?;
            let face = eyes.enrollment_speaker(from, to)?;
            crate::remember_speaker::Proof::heard(
                face,
                began_us,
                ended_us,
                &text,
                turn.enrollment_generation,
            )
        })
    } else {
        None
    };
    if enrollment_allowed && let Some(lease) = scope.as_ref() {
        crate::speaking_faces::saw_line_scoped(
            crate::speaking_faces::LineSeen {
                request,
                enrollment: enrollment.clone(),
                ..crate::speaking_faces::LineSeen::default()
            },
            lease,
        );
    }
    // Seeing someone speak: a line admitted as the known person's that any
    // other face spoke is the room's, before anything is told or filed with
    // it. Only ever narrowed (the first builder, #1722 00:23).
    // With `LAMP_PERSON_SCOPE_SEEN`, no eyes to read is no face seen
    // speaking it: the room's (reviewer-two's P2 on #3437).
    let mut named = false;
    // Named by the one-face count rather than the mouth read
    // (`LAMP_SECOND_NAME_ONE_FACE`): its journal line says so.
    let mut named_by_one_face = false;
    // Named by `speaking_faces::named_alone` (no face seen speaking it, their
    // face alone in view with at least one look of it read speaking, never
    // their mouth seen saying it), or by the one-face count with their mouth
    // read speaking in at least one look (lamp-06c1, stock 10538, S4
    // request 291: read speaking in 1 of 9 looks, still in 7, so never
    // `alone_in_view`). Only this may open their conversation going on, for
    // a keep only; a face never read speaking, silent, never does
    // (Thirteen's P1 and Heron's P2 on #5448).
    let mut opens_conversation = false;
    // Carried by the rule a silent face doesn't count in
    // (`LAMP_CONVERSATION_CARRIES_PAST_SILENT`): judged again by the voice
    // once the rule has heard it.
    let mut carried_past_silent = false;
    // The carried person's own face, when a line is carried in full by
    // either rule below (`LAMP_CONVERSATION_CARRIED_MEMORY`'s look).
    let mut carried_face: Option<String> = None;
    let mut one_face = false;
    // No face seen speaking it at all and the admitted person's own known
    // face the only face in view through it: memory's hits may fall back to their scope
    // (`LAMP_SECOND_MEMORY_HITS`, the memory owner's call of 4 Nov).
    let mut hits_face = false;
    // Taken by the one-face rule and read as theirs
    // (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, [`Engine::reading_by_one_face`]).
    let mut read_by_one_face = false;
    // The session person's line (`LAMP_SESSION_PERSON`): not narrowed for
    // another face in view, nor for another voice in the conversation.
    let mut session_theirs = false;
    // Marked below only when their own face is seen saying it.
    use crate::speaker_memory::Speaker;
    let mut estimate = Speaker::Room;
    crate::memory_scope::mark_seen_line(request, None);
    if let Some(scope) = scope.as_ref()
        && let Some(person) = scope
            .scope()
            .and_then(|scope| scope.person())
            .map(str::to_owned)
        && let Some(why) = match &shared.speaking {
            Some((eyes, known)) => {
                let (speakers, pair, alone) =
                    line_sight(eyes, known, begun, finishing, shared.scope_seen).await;
                // `LAMP_SKILL_YES_CARRY`: the lamp's question this line
                // answers, while a skill's yes is awaited after its
                // say-back (#7148); a short yes no face was found saying is
                // read again by the short-line rule.
                let yes_awaited = shared.skill_yes_carry
                    && crate::skill_write_yes::answer_awaited(request, Instant::now());
                let speakers = skill_yes_speakers(eyes, speakers, yes_awaited, begun, finishing);
                let asked = asked_for_carry(
                    yes_awaited,
                    || crate::skill_write_yes::asked_until(request, Instant::now()),
                    monotonic_us(),
                    Instant::now(),
                );
                // With `LAMP_SERVICES`, who was seen saying it is kept for
                // the line's own services write before the chat begins: a
                // write is the owner's only when their face was seen saying
                // it (`services::seen_saying_owner`), and nothing else keeps
                // the reading without the room speaker.
                if shared.services_sight {
                    publish_room_line(
                        crate::speaking_faces::LineSeen {
                            request,
                            speakers: speakers.clone(),
                            known: pair.clone(),
                            enrollment: enrollment.clone(),
                        },
                        shared.remember_speaker,
                        Some(scope),
                    );
                }
                // Their face alone in view, none seen speaking it: the
                // room's scope, but its reply may be told the owner's typed
                // name (lamp-3e83; reviewer-three's P2 on #4090). A known
                // face not the owner's is told nothing by this rule alone
                // (`worker::known_person_for`).
                named = shared.scope_seen
                    && crate::speaking_faces::named_alone(&speakers, &person, pair.as_ref(), alone);
                opens_conversation = named;
                let known_face = pair.as_ref().map(|(_, face)| face.clone());
                // No face seen speaking it, in their conversation going on,
                // and no other face in view through it: carried as that
                // conversation's, never memory's (#4339, lamp-3e83).
                // Their own face only: a known file naming someone else
                // names no face that may be in view.
                let own_face = pair
                    .as_ref()
                    .filter(|(name, _)| crate::known_faces::memory_person(name) == person)
                    .map(|(_, face)| face.as_str());
                // `LAMP_SESSION_PERSON`: the session person's line, their own
                // face (or the face the eyes follow as them) in view and no
                // face not theirs seen speaking it, is read and kept as
                // theirs whatever other face is in view; no carry is needed.
                let own_in_view = eyes.face_followed_between(own_face, begun, finishing);
                let someone_elses =
                    crate::speaking_faces::someone_elses(&speakers, &person, pair.clone());
                let matched = scope
                    .scope()
                    .is_some_and(|admitted| !admitted.held() && !admitted.sticky());
                session_theirs = shared.session_person.as_ref().is_some_and(|session| {
                    let looked = eyes.looked_between(begun, finishing);
                    let line = crate::session_person::Line {
                        person: Some(&person),
                        matched,
                        in_view: own_in_view,
                        seen_saying: crate::speaking_faces::seen_saying(
                            &speakers,
                            &person,
                            pair.clone(),
                        ),
                        someone_elses,
                        others_in_view: looked
                            && !eyes.no_other_face_in_view(own_face, begun, finishing),
                        any_face: looked && !eyes.no_other_face_in_view(None, begun, finishing),
                    };
                    session_judged(session, request, &line, (shared.clock)())
                });
                // #8639, "Mine, unless stranger is seen" (the memory owner,
                // 30 Nov 15:1x on #8903): the guest's line, the room's and
                // marked, inside their session or not.
                if guest_seen(
                    own_in_view,
                    someone_elses,
                    matched,
                    own_face.is_some_and(|face| eyes.read_still_by_mesh(face, begun, finishing)),
                    crate::remember::guest::only_enrolled(&person),
                ) {
                    crate::remember::guest::mark_line(request, true);
                    if crate::remember::guest::on() {
                        eprintln!(
                            "lamp-voice second: request {request}: a face not the known person's seen speaking it beside theirs{}",
                            crate::remember::guest::journal(true)
                        );
                    }
                }
                let carried = !session_theirs
                    && shared.scope_seen
                    && unseen_carry(
                        &shared,
                        eyes,
                        &speakers,
                        own_face,
                        (begun, finishing),
                        &person,
                        || {
                            shared
                                .carries
                                .as_ref()
                                .and_then(|going_on| going_on(request, asked))
                        },
                    )
                    .is_some_and(|keep_only| carry_into(&shared, scope, &person, keep_only));
                if carried {
                    carried_past_silent = shared.past_silent.is_some();
                    carried_face = own_face.map(str::to_owned);
                    eprintln!(
                        "lamp-voice second: request {request}: no face was seen speaking it, in their conversation going on, {}: {} (LAMP_CONVERSATION_CARRIES)",
                        carried_as(&shared),
                        carried_told(scope)
                    );
                }
                // Their known face the one face through it, none seen
                // speaking it, no other voice in the conversation, and not
                // carried: the room's, as without the rule, but its keep is
                // theirs (`LAMP_PERSON_SCOPE_ONE_FACE`, the launch testers'
                // item 1 on #3997). Never their reads: a guest off camera
                // who begins the conversation while they sit silent looks
                // the same (reviewer-three's P1 on #4584, option 2). Taken
                // below, once narrowed; checked again once the line is
                // judged, for its own voice.
                // Memory's hits only, and only with no speaking evidence:
                // a face seen speaking it, known or not, that isn't theirs
                // leaves the silent face's scope unread. Their own known
                // face the only face in view through the line, by the
                // one-face keep's count (`SpeakingFaces::one_face_in_view`):
                // a second face, even silent, may be the off-camera voice's
                // listener or the voice itself, and no looks is not alone
                // (the first builder's call on #5272). Never with another
                // voice the one-face rule recorded in the conversation: any
                // sign of someone else wins (Heron's P2 on #5272).
                hits_face = !carried
                    && shared.remembered.is_some()
                    && speakers.is_empty()
                    && !another_voice_heard(shared.one_face.as_deref())
                    && own_face.is_some_and(|face| eyes.one_face_in_view(face, begun, finishing));
                // Their own known face the one face in view through it by the
                // one-face count, the mouth not read, none seen speaking it,
                // not carried and no other voice heard: still named for the
                // reply (`LAMP_SECOND_NAME_ONE_FACE`, the memory owner's call
                // of 5 Nov: "the 'talking' detection is not trustable";
                // lamp-06c1 request 6, the test face alone in 11 of 11 looks
                // and read still in 6, lost its name). Only the reply's name:
                // any face seen speaking it, theirs or not, or a second face
                // or voice, names nobody (the risk accepted for
                // `LAMP_SECOND_MEMORY_HITS` on 4 Nov, a smaller leak).
                // Checked whether or not the mouth rule named it: that rule
                // names only the owner, by the typed name, so a known face
                // not the owner's that passed both was told nothing
                // (lamp-06c1, build 10343, request 42: the test face alone in
                // 12 of 12 looks, read speaking in 2, still in 4, unread in
                // 6, said "I don't remember your name").
                if shared.name_one_face
                    && shared.scope_seen
                    && !carried
                    && crate::speaking_faces::named_one_face(
                        &speakers,
                        &person,
                        pair.as_ref(),
                        own_face.is_some_and(|face| eyes.one_face_in_view(face, begun, finishing)),
                        !no_other_voice_known(shared.one_face.as_deref()),
                    )
                {
                    named = true;
                    named_by_one_face = true;
                    opens_conversation |=
                        own_face.is_some_and(|face| eyes.read_speaking_in(face, begun, finishing));
                }
                one_face = !carried
                    && shared.scope_seen
                    && speakers.is_empty()
                    && one_face_theirs(
                        shared.one_face.as_deref(),
                        eyes,
                        own_face,
                        begun,
                        finishing,
                    );
                estimate = Speaker::estimate(
                    crate::speaking_faces::seen_saying(&speakers, &person, pair.clone()),
                    someone_elses,
                    // A silent passerby does not displace the person being
                    // tracked. Another speaker still takes the room path.
                    one_face || (session_theirs && own_in_view),
                );
                one_face = estimate == Speaker::InView;
                session_theirs &= estimate != Speaker::Room;
                let theirs = estimate == Speaker::SeenSpeaking || (carried && !someone_elses);
                let note = crate::speaking_faces::seen_speaking_note(
                    &speakers,
                    theirs,
                    known_face.as_deref(),
                )
                // With no face seen speaking it, what the eyes' looks held, in
                // counts (lamp-29e7: 18 of 20 lines so, nothing to say why).
                .map(|note| {
                    if speakers.is_empty() && shared.scope_seen {
                        format!(
                            "{note} [{}]",
                            eyes.sight_told(known_face.as_deref(), begun, finishing)
                        )
                    } else {
                        note
                    }
                });
                // Kept as theirs: one line saying whose face it was, so a
                // journal with two faces in view tells which one it went to.
                if theirs && let Some(note) = &note {
                    eprintln!(
                        "lamp-voice second: request {request}: {note}: told and kept as theirs"
                    );
                }
                // Remember the speaker for a later line answering these words.
                crate::memory_scope::mark_seen_line(
                    request,
                    (theirs && !carried && !speakers.is_empty()).then_some(person.as_str()),
                );
                note.filter(|_| !theirs)
            }
            None => shared
                .scope_seen
                .then(|| "no eyes read who spoke it (LAMP_PERSON_SCOPE_SEEN)".to_owned()),
        }
    {
        // `LAMP_PERSON_SCOPE_ONE_FACE_READS` (#5522): the line the one-face
        // rule takes is not narrowed, but told and read as theirs, its
        // forgets refused; checked again once the line is judged, for its
        // own voice (below). The chat begun on its early words was told as
        // theirs, and stays.
        if session_theirs && scope.read_by_one_face() {
            read_by_one_face = true;
            eprintln!(
                "lamp-voice second: request {request}: the session person's face in view, no face not theirs seen speaking it: told, read and kept as theirs, no forget or yes runs on it unless their mouth is seen saying it (LAMP_SESSION_PERSON)"
            );
        } else if one_face && shared.one_face_reads && scope.read_by_one_face() {
            read_by_one_face = true;
            eprintln!(
                "lamp-voice second: request {request}: no face was seen speaking it, the known person's face the one face in view and no other voice heard: told, read and kept as theirs, no forget or yes runs on it (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
            );
        } else {
            scope.narrow_to_room();
            if one_face && scope.take_by_one_face() {
                eprintln!(
                    "lamp-voice second: request {request}: no face was seen speaking it, the known person's face the one face in view and no other voice heard: told and read as the room's, its keep theirs (LAMP_PERSON_SCOPE_ONE_FACE)"
                );
            }
            if hits_face && scope.fall_back_to_face_for_hits() {
                eprintln!(
                    "lamp-voice second: request {request}: no face was seen speaking it, the known person's face the only face in view: memory's hits may read their scope, all else the room's (LAMP_SECOND_MEMORY_HITS)"
                );
            }
            if named {
                if named_by_one_face {
                    scope.name_for_reply_by_one_face();
                } else {
                    scope.name_for_reply();
                }
                // Its room's exchange opens their conversation going on for a
                // keep-only carry when `named_alone` named it, or the one-face
                // count with their mouth read speaking once, and the voice rule
                // is there with no other voice known, failing closed (lamp-06c1,
                // 5 Nov and 6 Nov, S4; Thirteen's P1 on #5448).
                if opens_conversation && no_other_voice_shown(&shared) {
                    scope.name_for_conversation();
                }
                // Only the one-face count tells a known face its name; the mouth
                // rule alone reaches the reply only as the owner's typed name
                // (`worker::known_person_for`).
                let told = if named_by_one_face {
                    "its reply told their name (LAMP_SECOND_NAME_ONE_FACE)"
                } else {
                    "its reply may be told only the owner's typed name"
                };
                eprintln!(
                    "lamp-voice second: request {request}: {why}, the known person's face alone in view: kept as the room's, {told}"
                );
            } else {
                eprintln!(
                    "lamp-voice second: request {request}: {why}: told and kept as the room's"
                );
            }
            if prepared.take().is_some() {
                eprintln!(
                    "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
                );
            }
        }
    }
    shared.estimates.tell(request, estimate);
    // `LAMP_SESSION_PERSON`: a line admitted as the room's ends the session
    // person's session with a face in view, or begins a room's with a guest.
    if let (Some(session), Some(lease), Some((eyes, _))) = (
        shared.session_person.as_ref(),
        scope.as_ref(),
        shared.speaking.as_ref(),
    ) && lease.admitted_person().is_none()
    {
        let looked = eyes.looked_between(begun, finishing);
        let any_face = looked && !eyes.no_other_face_in_view(None, begun, finishing);
        session_judged(
            session,
            request,
            &crate::session_person::Line {
                any_face,
                others_in_view: any_face,
                ..crate::session_person::Line::default()
            },
            (shared.clock)(),
        );
    }
    // A line admitted as the room's, no face named for it (lamp-06c1, 29 Oct:
    // 5 of 68 turns with the person in view throughout), in a known person's
    // conversation going on: carried as that conversation's, as their own
    // unseen line is above, when no face was seen speaking it and the eyes
    // saw no face but theirs through it (#4339). Never memory's.
    if let (Some(lease), Some(going_on), Some((eyes, known))) =
        (scope.as_ref(), shared.carries.as_ref(), &shared.speaking)
        && shared.scope_seen
        && lease.admitted_person().is_none()
        && lease.scope().is_some_and(|scope| scope.person().is_none())
        && let Some((person, keep_only)) = going_on(
            request,
            // `LAMP_SKILL_YES_CARRY`: from the lamp's question (#7148).
            asked_for_carry(
                shared.skill_yes_carry,
                || crate::skill_write_yes::asked_until(request, Instant::now()),
                monotonic_us(),
                Instant::now(),
            ),
        )
    {
        let (speakers, pair, _) = line_sight(eyes, known, begun, finishing, true).await;
        let face = pair
            .as_ref()
            .filter(|(name, _)| crate::known_faces::memory_person(name) == person)
            .map(|(_, face)| face.as_str());
        if speakers.is_empty()
            && no_other_shown(&shared, eyes, face, begun, finishing)
            && eyes.face_seen_between(
                face,
                begun.checked_sub(CARRY_UNSEEN_WITHIN).unwrap_or(begun),
                finishing,
            )
            && carry_into(&shared, lease, &person, keep_only)
        {
            carried_past_silent = shared.past_silent.is_some();
            carried_face = face.map(str::to_owned);
            eprintln!(
                "lamp-voice second: request {request}: admitted as the room's, no face seen speaking it, in a known person's conversation going on, {}: {} (LAMP_CONVERSATION_CARRIES)",
                carried_as(&shared),
                carried_told(lease)
            );
            if prepared.take().is_some() {
                eprintln!(
                    "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the room's"
                );
            }
        }
    }
    // Carried in full, by either rule above, with
    // `LAMP_CONVERSATION_CARRIED_MEMORY` (the memory owner's decision of 9
    // Nov, after lamp-06c1's S14 run): read and kept as the carried person's,
    // as a lone known face's line is, no forget, correction or rule run on
    // it, and no yes but to a face rename held for them
    // (`LAMP_NAMES_RENAME_YES`, `held_rename::carried_one_face`, #6859),
    // never journalled. Only with the one-face rule's tracker there
    // and no other voice it recorded in the conversation, nor
    // `past_silent`'s sign of another person: fails closed, so with no
    // tracker an off-camera guest's line just after their face stays held
    // and the room's (Thirteen's P2 on #5842). And only with their own face
    // the one face in view through the line, by the one-face count
    // (`SpeakingFaces::one_face_in_view`), as a lone known face's line is
    // read: a face seen only in the seconds before, gone or out of view as
    // it is said, is not enough (Jarvis's P2 on #5842: an off-camera guest
    // just after they walked out). The rule must also judge the line's own
    // voice, checked once it has (below). A keep-only carry stays as
    // before.
    let mut carried_memory = false;
    if shared.carried_memory
        && no_other_voice_shown(&shared)
        && let (Some(lease), Some((eyes, _))) = (scope.as_ref(), &shared.speaking)
        && carried_face
            .as_deref()
            .is_some_and(|face| eyes.one_face_in_view(face, begun, finishing))
        && lease.read_carried()
    {
        carried_memory = true;
        eprintln!(
            "lamp-voice second: request {request}: carried: read and kept as theirs, a keep written at once; no forget, correction or rule runs on it, and no yes but to a face rename held for them (LAMP_NAMES_RENAME_YES), never journalled (LAMP_CONVERSATION_CARRIED_MEMORY)"
        );
    }
    // Carried, by either rule above, with `LAMP_CONVERSATION_CARRIED_SAVES`:
    // its keep is held for the carried person's yes, their face seen saying
    // it, never written at once (the first builder's call on #4508).
    if !carried_memory
        && shared.carried_saves
        && let Some(lease) = scope.as_ref()
        && lease.save_carried()
    {
        eprintln!(
            "lamp-voice second: request {request}: carried: a keep waits for their yes, their face seen saying it; no reads, forgets or yes (LAMP_CONVERSATION_CARRIED_SAVES)"
        );
    }
    // A late look's keeper (#2807): the known face named by the line's end
    // (looked for from `finishing`, above), waiting at most `KEEPER_WAIT`
    // past it, and only if no other face was seen speaking it (the same
    // evidence and rule as the guard above, Eighth's P1 on #3108). Decided
    // beside the turn, never delaying it, and recorded for the keep
    // (`ScopeLease::keeper_within`).
    if let (Some(lease), Some(late_face)) = (scope.as_ref(), late_face) {
        let lease = lease.clone();
        let speaking = shared.speaking.clone();
        let seen_only = shared.scope_seen;
        let one_voice = shared.one_face.clone();
        let one_face_reads = shared.one_face_reads;
        tokio::spawn(async move {
            let found = late_face.await.ok().flatten();
            let named_late = found.is_some();
            let keeper = match (found, speaking) {
                (Some(person), Some((eyes, known))) => {
                    let (speakers, pair, _) =
                        line_sight(&eyes, &known, begun, finishing, seen_only).await;
                    // Their known face the one face through it, and no other
                    // voice: the keep is theirs, every read and forget the
                    // room's (`LAMP_PERSON_SCOPE_ONE_FACE`, reviewer-three's
                    // P1 on #4584, option 2).
                    let own_face = pair
                        .as_ref()
                        .filter(|(name, _)| crate::known_faces::memory_person(name) == person)
                        .map(|(_, face)| face.clone());
                    let one_face = seen_only
                        && speakers.is_empty()
                        && one_face_theirs(
                            one_voice.as_deref(),
                            &eyes,
                            own_face.as_deref(),
                            begun,
                            finishing,
                        );
                    if crate::speaking_faces::not_theirs(&speakers, &person, pair, seen_only) {
                        if one_face && one_face_reads && lease.keep_for_one_face_recorded(&person) {
                            eprintln!(
                                "lamp-voice second: request {request}: no face was seen speaking it, the known person's face the one face in view and no other voice heard: its keep and record are theirs, its reads the room's as told, no forget or yes runs on it (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
                            );
                        } else if one_face && lease.keep_for_one_face(&person) {
                            eprintln!(
                                "lamp-voice second: request {request}: no face was seen speaking it, the known person's face the one face in view and no other voice heard: its keep is theirs, its reads the room's (LAMP_PERSON_SCOPE_ONE_FACE)"
                            );
                        } else {
                            eprintln!(
                                "lamp-voice second: request {request}: {}: its keep stays the room's",
                                if speakers.is_empty() {
                                    "no face was seen speaking it (LAMP_PERSON_SCOPE_SEEN)"
                                } else {
                                    "a face not the known face's was seen speaking it"
                                }
                            );
                        }
                        None
                    } else {
                        Some(person)
                    }
                }
                (Some(_), None) if seen_only => {
                    eprintln!(
                        "lamp-voice second: request {request}: no eyes read who spoke it (LAMP_PERSON_SCOPE_SEEN): its keep stays the room's"
                    );
                    None
                }
                (found, _) => found,
            };
            // `LAMP_OWNER_AWAY_KEEP` (#9374): no face named for it by its
            // end, the owner named at the desk within 5 min, no other face
            // seen since and the one-face rule's tracker there with no other
            // voice: its keep and record are the owner's, its reads the
            // room's. A face named late but refused (another face seen
            // speaking it, Seventh's P2 on #9382) is none of it, nor a line
            // with no tracker to hear another voice (fails closed, his P1).
            // Decided before the record, which the keep waits for
            // (`ScopeLease::keeper_within`).
            if !named_late
                && let Some(owner) = crate::at_desk::owner_away()
                && no_other_voice_known(one_voice.as_deref())
                && lease.keep_for_owner_away(&owner)
            {
                eprintln!(
                    "lamp-voice second: request {request}: no face named for it, the owner named at the desk within 5 min and no other face seen since: its keep and record are the owner's, its reads the room's, no forget runs on it (LAMP_OWNER_AWAY_KEEP)"
                );
            }
            lease.record_keeper(keeper);
        });
    }
    // Who the eyes saw saying this line, with the known person and their
    // face as they were when it was heard: for a forget held for a yes
    // ([`take_held_forget`], #2377), and for a line asking to forget, whose
    // "forget my face" on a room's line forgets only a face seen saying it
    // (`known_faces::forget_name`, El's P2 on #3018). Read only then.
    if let Some((eyes, known)) = &shared.forget_sight {
        let held = shared
            .held_forget
            .lock()
            .is_ok_and(|hold| hold.held.is_some());
        // A face rename held for a yes reads it too (`LAMP_NAMES_RENAME_YES`).
        let renaming = held_rename::waits(&shared);
        let asks = crate::remember::asks_to_forget(&text);
        if held || asks || renaming {
            // Each id with the eyes' boot, the known face's too: after the
            // eyes start again a passing id names someone else (#3037).
            let speakers = eyes.speakers_with_boot(begun, finishing);
            let rename_speakers = renaming.then(|| eyes.speakers_with_boot(begun, finishing));
            let (eyes, known) = (eyes.clone(), known.clone());
            let pair = tokio::task::spawn_blocking(move || eyes.known_with_boot(&known))
                .await
                .ok()
                .flatten();
            // And with the room speaker, for who said it (#2849).
            if asks || crate::remember::room_speaker_on() {
                let seen = crate::speaking_faces::LineSeen {
                    request,
                    speakers: speakers.clone(),
                    known: pair.clone(),
                    enrollment: enrollment.clone(),
                };
                if shared.remember_speaker {
                    if let Some(lease) = scope.as_ref() {
                        crate::speaking_faces::saw_line_scoped(seen, lease);
                    }
                } else {
                    crate::speaking_faces::saw_line(seen);
                }
            }
            if let Some(rename_speakers) = rename_speakers {
                held_rename::keep_sight(&shared, (request, rename_speakers, pair.clone()));
            }
            if held && let Ok(mut hold) = shared.held_forget.lock() {
                hold.sight = Some((request, speakers, pair));
            }
        } else if crate::remember::room_speaker_on() {
            // Who said a room line (#2849, the room speaker): the
            // same reading, kept for the line's own writes (its exchange,
            // a remember it asks for), never waited for: the known file is
            // read beside the turn, and a line whose reading isn't in yet
            // when it is written simply has no speaker.
            let speakers = eyes.speakers_with_boot(begun, finishing);
            let (eyes, known) = (eyes.clone(), known.clone());
            let enrollment = enrollment.clone();
            let lease = scope.clone();
            let remember_speaker = shared.remember_speaker;
            drop(tokio::task::spawn_blocking(move || {
                publish_room_line(
                    crate::speaking_faces::LineSeen {
                        request,
                        speakers,
                        known: eyes.known_with_boot(&known),
                        enrollment,
                    },
                    remember_speaker,
                    lease.as_ref(),
                );
            }));
        }
    }
    // Onboarding's sentence (#1803): its words go to the coordinator to
    // be counted, and nowhere else. The model is never asked, so there is
    // no answer to it to keep or say, and no later request begins with it:
    // not its words, nor its sound (dropped at `CountOnly`).
    if marks.count_only.load(Ordering::Acquire) {
        drop(prepared.take());
        if shared
            .emit(ProviderOutput::Transcript {
                request: None,
                text,
                finished: true,
            })
            .await
        {
            shared
                .emit(ProviderOutput::TurnComplete {
                    request,
                    idle: true,
                })
                .await;
        }
        return;
    }
    // Report a bare practice call for the setup measurement before its
    // transcript arrives. The mark never consumes a turn or its answer.
    if marks.step_call.load(Ordering::Acquire)
        && before
            .as_ref()
            .is_none_or(|before| before.trim().is_empty())
        && (if crate::onboarding::walk_v2::on() {
            crate::onboarding::walk_v2::hey_lamp_first(&text)
        } else {
            name_alone(&text)
        })
        && !shared.emit(ProviderOutput::StepCallHeard { request }).await
    {
        return;
    }
    if let Ok(mut last) = shared.heard_last.lock() {
        *last = Some((request, text.clone()));
    }
    // A pending write counts each admitted request once.
    if text.chars().any(char::is_alphanumeric)
        && let Ok(mut thread) = crate::thread::THREAD.lock()
    {
        thread.line_heard(request, std::time::Instant::now());
    }
    if !shared
        .emit(ProviderOutput::Transcript {
            request: None,
            text: text.clone(),
            finished: true,
        })
        .await
    {
        return;
    }
    // Only current captured words authorize a recording: neither a carried
    // prefix nor the synthetic name below can supply a new spoken identity.
    turn.captured &= !text.trim().is_empty();
    // `LAMP_NAME_WORDS_SHADOW` counts what these words began with, as the
    // speech to text wrote them: noted here, before any are put in or mended.
    name_words::raw(request, &text);
    // `LAMP_NAME_WORDS`: what they open with is the rule's line read.
    if let Some(rule) = &shared.name_rule {
        rule.words(request, &text);
    }
    // What was heard in this request is told as heard; the model is asked
    // with the words of the one it goes on from before them.
    let went_on = before
        .as_ref()
        .is_some_and(|before| !before.trim().is_empty());
    let text = match before {
        Some(before) if !before.trim().is_empty() => {
            eprintln!(
                "lamp-voice second: request {request} goes on from the request given up: its {} words begin it",
                before.split_whitespace().count()
            );
            format!("{} {}", before.trim(), text.trim())
        }
        _ => text,
    };
    // No words of the person's in it, however it is asked below.
    let heard_none = text.trim().is_empty();
    let called = if heard_none {
        let window = said.lock().map_or((0, 0), |said| *said);
        marks.called.load(Ordering::Acquire)
            || called_at_its_start(
                shared.name_in_line.as_ref(),
                window,
                !marks.over_the_lamps_voice
                    && !near_playback(window.0, shared.said_until_us.load(Ordering::Relaxed)),
            )
            .is_some()
    } else {
        crate::attention::only_the_name(&text)
    };
    // The call word put in for a line with no words below is the
    // coordinator's, not the person's: the
    // rule judges the line by its own (empty) words, so it counts as called
    // only on a sure hearing or a face turned to the lamp, never as "its
    // words calling it" (#8114: lamp-74ff, 23 Nov 16:17:44, a 0-word line in
    // a busy room answered as "the text shows it was called", then seven
    // lines of the room's talk answered as its conversation).
    let wordless_call = called && heard_none && shared.wordless_by_own_words;
    let text = if called && text.trim().is_empty() {
        eprintln!(
            "lamp-voice second: request {request}: only the lamp's name was said, and no words of it came back: asked as the name"
        );
        CALLED_WORDS.to_owned()
    } else {
        text
    };
    // A bare call is answered on its own turn. It never takes the next line.
    let called =
        called || (shared.name_alone_greeted && greeted_name_alone(&text)) || name_heard_as(&text);
    // A detector-only call between a service read-back and its answer
    // deserves a prompt acknowledgment. Never turn it into consent.
    let acknowledge_call = called && heard_none && crate::services::awaits_an_answer();
    // The name alone is answered as a call: the name for one word misheard,
    // else its words, told it was a call as without the switch. A short
    // line begun with the name is answered as it is.
    // Whether its words, before any are asked as the name, are the name
    // alone ("Hey Lamp"), not "Hey Lamp, no.", nor one word asked as it.
    let only_the_name = name_alone(&text);
    // A line already whole ([`whole_already`]: a question, a stop, or a
    // sentence past its first word) is never only the name: it is asked as
    // it is, not told it was a call and answered with "Yes?" (lamp-4ace,
    // 25 Oct: the name heard in "Nice. And what was my sister's name
    // again?" was told as a call, and the model answered "May.").
    let called = called && !whole_already(&text);
    let empty = text.trim().is_empty();
    // A line of no words, even one asked as the name ("Lamp."), or one that
    // was a call of the lamp's name alone (`called` and `only_the_name`:
    // "Hey Lamp", never "Hey Lamp, no.", whose decline drops the write, nor
    // a lone "No." asked as the name): the lamp's answer to it is no answer of a new request's
    // to a waiting write's read-back (`services::answered_in_place`), so
    // the yes after it still sends (lamp-9adf, 14 Nov: "Hey Lamp" between
    // an event's read-back and its "Yes." was answered as a call, and the
    // yes found the event dropped, #6363). Not one said by the name just
    // before, whose words go with it.
    if empty || heard_none || (called && only_the_name) {
        crate::services::answered_in_place(request);
    }
    // Only the lamp's name, or said by it (the former name wait): it
    // shows it was said to the lamp, so it is never held as a short sound.
    // Nor a line begun with the name set off at its start, however many
    // words follow it, with or without `LAMP_ENDPOINT_PAUSE_JOIN` (#4449:
    // "Lamp, can you tell me" was held so; #7834: on lamp-9adf, where the
    // switch is off, "Lamp, put it back." was, 2 times in 5).
    let marked = checked.is_some_and(|sound| sound.load(Ordering::Acquire))
        && !crate::not_speech::short_word(&text)
        && !name_at_start(&text);
    // Nor one lamp-name heard the name in at its own bar (`--least`), its
    // words come back as another word: it shows it was said to the lamp,
    // and the rule judges it as any line, where a line of one or two words,
    // not a question, with nothing written for the name, is still not
    // answered on the hearing alone (#7918). On lamp-52e6 on 19 Nov
    // "Lamp?", heard at 0.917, was held so (#7891). Only one begun clear of
    // the lamp's voice and its echo tail: on lamp-4ace lamp-name heard the lamp's
    // own reply at 0.990 (the Reviewer-lead's P2 on #7994).
    let began_clear_of_the_lamp = !marks.over_the_lamps_voice
        && !near_playback(
            said.lock().map_or(0, |said| said.0),
            shared.said_until_us.load(Ordering::Relaxed),
        );
    let heard_at = shared
        .name_in_line
        .as_ref()
        .filter(|_| marked && began_clear_of_the_lamp)
        .and_then(|best| best(said.lock().map_or((0, 0), |said| *said)))
        .filter(|score| *score >= crate::called::LEAST_SCORE);
    if let Some(score) = heard_at {
        eprintln!(
            "lamp-voice second: request {request}: a short sound, but lamp-name heard the name in it at {score:.3}: judged as a line (#7891)"
        );
    }
    let marked = marked && heard_at.is_none();
    // A sound with a word in it, right after the lamp's own question in a
    // conversation going on, is the person's answer, as on the Live route
    // (lamp-4ace, 17 October 16:11: "Yes. Please start it." heard as
    // "bien"). The rule (`heed`) judges it as it does any line.
    let asked_by_the_lamp = marked
        && text.chars().any(char::is_alphanumeric)
        && shared.asked.as_ref().is_some_and(|asked| asked(request));
    // `LAMP_SHORT_REPLIES_CARRY` (#8772): in a conversation going on, a sound
    // with a word in it is judged as a line, the lamp's last words a question
    // or not.
    let began_us = said.lock().map_or(0, |said| said.0);
    let until_us = shared.said_until_us.load(Ordering::Relaxed);
    let in_the_window =
        until_us > 0 && began_us.saturating_sub(until_us) <= crate::follows_on::WITHIN_US;
    let carried_sound = marked
        && !asked_by_the_lamp
        && text.chars().any(char::is_alphanumeric)
        && in_the_window
        && shared
            .sound_carries
            .as_ref()
            .is_some_and(|going_on| going_on(request));
    // So too the answer a prepared write's read-back asked for, whatever it
    // says: the model judges it (`services::answer_awaited`).
    let answer_awaited = marked && crate::services::answer_awaited(&text);
    // And a whole plain yes or no while an agent task's read-back waits for
    // its yes (#7027, `agent_tasks::awaits_yes`): taken in code below, never
    // held as a short sound. Any other short sound is judged as before.
    let task_answer = marked
        && !answer_awaited
        && crate::agent_tasks::awaits_yes(Instant::now())
        && (crate::services::plain_yes(&text) || crate::services::plain_no(&text));
    // And a sound with a word in it while the lamp waits for a yes or no of
    // its own asking ([`a_yes_held`]: a keep, a forget, a setup save, a
    // rename, a skill's or a task's yes, a write's send): the person's reply
    // to the lamp, whatever its length (#7698: on lamp-06c1 on 18 Nov the
    // reply to the lamp's read-back was held so). The rule judges it.
    let yes_held = marked
        && !(asked_by_the_lamp || answer_awaited || task_answer)
        && text.chars().any(char::is_alphanumeric)
        && a_yes_held(&shared);
    // the call rule (#8892, Reviewer-three's P2): a short sound with a
    // word in it, including a hesitation, is judged by the one rule
    // (`worker::Heeding::simple_verdict`), whose window runs from the end of
    // the lamp's last words to the line's own start, and whose call carries
    // 15 s: never the thread's 45 s (`sound_carries`), counted from its first
    // stored answer, which a long answer or a late transcript outlasts.
    let simple_judges = marked && shared.simple_call && text.chars().any(char::is_alphanumeric);
    let answers = asked_by_the_lamp
        || carried_sound
        || answer_awaited
        || task_answer
        || yes_held
        || simple_judges;
    if carried_sound {
        eprintln!(
            "lamp-voice second: request {request}: a short sound with a word in it, in a conversation going on: judged as a line (LAMP_SHORT_REPLIES_CARRY)"
        );
    } else if asked_by_the_lamp {
        eprintln!(
            "lamp-voice second: request {request}: a short sound with a word in it, right after the lamp's own question, in a conversation going on: judged as a line"
        );
    } else if answer_awaited {
        eprintln!(
            "lamp-voice second: request {request}: a short sound that is the answer a waiting write's read-back asked for: judged as a line"
        );
    } else if task_answer {
        eprintln!(
            "lamp-voice second: request {request}: a short sound that is a plain yes or no to a task read back and waiting: judged as a line (#7027)"
        );
    } else if yes_held {
        eprintln!(
            "lamp-voice second: request {request}: a short sound with a word in it while the lamp waits for a yes or no of its own asking: judged as a line (#7698)"
        );
    } else if simple_judges {
        eprintln!(
            "lamp-voice second: request {request}: a short sound with a word in it: judged by the one rule"
        );
    }
    let held = marked && !answers;
    if held && !empty {
        eprintln!(
            "lamp-voice second: request {request}: its answer is held back: a short sound, and nothing shows it was said to the lamp: not heard as a short word (this route has no ears or eyes)"
        );
    }
    // Echo is decided on the microphone and playback signals upstream.
    // A sensitive action still requires proof of the speaker during or
    // shortly after playback, regardless of which words were transcribed.
    if !empty && !held && !began_clear_of_the_lamp {
        crate::services::line_in_echo_tail(request);
    }
    // `LAMP_CARE_LINE` (#7689): words of self-harm are never held by the
    // said-to-me rule (the first builder's P2 on #7752): they are answered,
    // and the care line follows, whoever said them.
    let care_caught = !empty
        && !held
        && shared.care.as_ref().is_some_and(|care| {
            crate::care_line::said_harm(&text) && !care.own_line_heard(&text, Instant::now())
        });
    // The rule judges this very line (`carried_past_silent_undone`).
    let heed_ran = shared.heed.is_some() && !empty && !held && !care_caught;
    // `LAMP_NAME_WORDS`: a line only the second read of its wake segment
    // decides waits for one that is out, at most `name_rule::SEGMENT_WAIT`
    // from when it was sent. Sure by its score, or its own words opening
    // with the call or with "OK Lamp", it waits for nothing.
    if heed_ran && let Some(rule) = &shared.name_rule {
        let began = said.lock().map_or(0, |said| said.0);
        rule.settle(request, began).await;
    }
    let mut heeded = match &shared.heed {
        _ if care_caught => None,
        Some(heed) if !empty && !held => {
            let window = said.lock().map_or((0, 0), |said| *said);
            let lead_us = marks.soft_lead_us.load(Ordering::Acquire);
            // A reply to a yes or no the lamp waits for is said to it
            // (`LAMP_SAID_TO_ME`, #7442).
            crate::said_to_me::awaiting_yes(a_yes_held(&shared), || {
                let judged = crate::for_me::judged_words(wordless_call, &text);
                heed(request, window, judged, continues_from, lead_us)
            })
        }
        _ => None,
    };
    // Let chain tests interrupt a turn after transcription but before its verdict.
    #[cfg(test)]
    if heeded == Some(TEST_PENDING_VERDICT) {
        tokio::time::sleep(Duration::from_secs(2)).await;
        heeded = None;
    }
    // Carried with a silent face in view (`LAMP_CONVERSATION_CARRIES_PAST_SILENT`):
    // the rule has now heard this line's own voice against the
    // conversation's. Another voice shown, or the rule never heard this
    // line, and it is the room's after all, before anything is told or kept
    // with it.
    // A line with no words of its own whose only reason is that the rule
    // never heard it waits for the words it may answer in its place: those
    // keep the scope their own line settled (below, lamp-0c4e, 10 Nov).
    let mut unheard_empty: Option<&'static str> = None;
    if carried_past_silent
        && let (Some(lease), Some(another)) = (scope.as_ref(), shared.past_silent.as_ref())
        && let Some(why) = carried_past_silent_undone(shared.heed.is_some(), heed_ran, another)
    {
        if empty && !another() {
            unheard_empty = Some("LAMP_CONVERSATION_CARRIES_PAST_SILENT");
        } else {
            lease.narrow_to_room();
            eprintln!(
                "lamp-voice second: request {request}: carried, then {why}: told and kept as the room's (LAMP_CONVERSATION_CARRIES_PAST_SILENT)"
            );
            if prepared.take().is_some() {
                eprintln!(
                    "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
                );
            }
        }
    }
    // `LAMP_PERSON_SCOPE_ONE_FACE`: a line whose keep was theirs by their
    // face alone in view, whose own judging showed another person (another
    // voice, or two faces seen speaking it), keeps nothing for them after
    // all, before the model is asked: the room's, keeps and all. So too a
    // line whose hits fell back to the face in view (`LAMP_SECOND_MEMORY_HITS`):
    // the narrow takes the fallback back (Heron's P2 on #5272).
    // And a line named by the one-face count (`LAMP_SECOND_NAME_ONE_FACE`):
    // the narrow takes the name back too.
    // Another voice heard as it was judged: a line named to open their
    // conversation opens none (Thirteen's P1 on #5448).
    if opens_conversation
        && !no_other_voice_shown(&shared)
        && let Some(scope) = scope.as_ref()
        && scope.named_for_conversation().is_some()
    {
        scope.drop_conversation_name();
        eprintln!(
            "lamp-voice second: request {request}: another voice in the conversation, heard as it was judged: it opens no conversation of the named person's"
        );
    }
    // A carried line read as its person's (`LAMP_CONVERSATION_CARRIED_MEMORY`)
    // the rule never judged (held, empty, or no rule): whether
    // another voice said it is unknown, so it is the room's after all, keeps
    // and all (Jarvis's P2 on #5842: fail closed unless a voice check ran on
    // this very line). One with no words of its own waits for the words it
    // may answer in its place (`unheard_empty`).
    if carried_memory && !heed_ran && empty && scope.is_some() {
        unheard_empty.get_or_insert("LAMP_CONVERSATION_CARRIED_MEMORY");
    } else if carried_memory
        && !heed_ran
        && let Some(scope) = scope.as_ref()
    {
        scope.narrow_to_room();
        eprintln!(
            "lamp-voice second: request {request}: carried, then the rule never heard its voice: told and kept as the room's (LAMP_CONVERSATION_CARRIED_MEMORY)"
        );
        if prepared.take().is_some() {
            eprintln!(
                "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
            );
        }
    }
    // So too a carried line read as its person's
    // (`LAMP_CONVERSATION_CARRIED_MEMORY`) another voice shows in.
    // Never the session person's line (`LAMP_SESSION_PERSON`): only a face
    // not theirs seen speaking it takes it to the room (the memory owner,
    // 23 Nov).
    if (one_face || hits_face || named_by_one_face || carried_memory)
        && !session_theirs
        && another_voice_heard(shared.one_face.as_deref())
        && let Some(scope) = scope.as_ref()
        && (scope.by_one_face()
            || scope.hits_by_face().is_some()
            || scope.named_by_one_face_for_reply().is_some())
    {
        scope.narrow_to_room();
        eprintln!(
            "lamp-voice second: request {request}: another voice in the conversation, heard as it was judged: its keep, hits and name are the room's too (LAMP_PERSON_SCOPE_ONE_FACE)"
        );
        // Read as theirs until now (`LAMP_PERSON_SCOPE_ONE_FACE_READS`):
        // the chat begun on its early words was told as theirs.
        if read_by_one_face && prepared.take().is_some() {
            eprintln!(
                "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
            );
        }
    }
    // Read as its carried person's, every check on its own voice done: its
    // words are theirs so, for a held line that answers them in its place
    // once they are cut short (`memory_scope::SaidAs::ReadCarried`). A
    // narrow after this takes the mark off.
    if carried_memory
        && unheard_empty.is_none()
        && let Some(lease) = scope.as_ref()
        && lease.reads_carried()
        && let Some(person) = lease
            .scope()
            .and_then(crate::memory_scope::ScopeSnapshot::person)
    {
        crate::memory_scope::mark_said_line(
            request,
            Some((person, crate::memory_scope::SaidAs::ReadCarried)),
        );
    }
    // A stop said over the lamp's own answer (#3985: on lamp-29e7 "Stop"
    // heard as "Stop them." was asked of the model, which said "Stop who?",
    // then "Stop telling story." got "I wasn't telling a story"). The cut-in
    // already stopped the answer; this line is answered here, in the route's
    // voice, and kept in the thread as the lamp's, so the next turn sees the
    // story, the stop and that the lamp stopped. Never carried words.
    // Judged after the held and heed verdicts, so the lamp's own
    // "Stop it!" heard back, or desk talk not for it, is never answered
    // (the Reviewer-lead's P2 on #4004).
    // Or just after the answer ended (Sixth's item 6 on #4710): a stop
    // always gets the same short line.
    // Never a stop that names the agent's work ("Stop that task.") while
    // the model can stop it: with `stop_agent_task` offered
    // (`LAMP_TASKS_STOP` or `LAMP_TASKS_NOW`) and work handed over that may be going
    // (`agent_tasks::work_handed`, memory only, no I/O), the model hears it
    // and stops it (`spoken_stop::names_agent_work`). Otherwise it is a
    // stop as any (the Reviewer-lead's P2 on #8996): the line, the close,
    // the agent ask forgotten.
    let just_after = !marks.over_the_lamps_voice
        && crate::spoken_stop::just_after(
            said.lock().map_or(0, |said| said.0),
            shared.said_until_us.load(Ordering::Relaxed),
        );
    // A stop heard while the lamp is quiet, with a skill run the voice asked
    // under way (#8475): a stop only when said to the lamp
    // (`made_run::quiet_stop_said_to_lamp`: a short stop line on its own,
    // or one named or said facing it, never a "stop" inside a longer
    // sentence), and then answered as a spoken stop is, the run taken as
    // stopped by the coordinator (`StopAnswered`).
    // #9697: a held bare stop must still cancel the run in the first
    // three seconds after speech. Keep the echo check in that interval
    // and leave longer requests (including agent tasks) to the usual rule.
    let could_be_echo = || {
        shared
            .lamp_said
            .lock()
            .is_ok_and(|said| crate::spoken_stop::could_be_echo(&text, &said.1))
    };
    let over = shared.lamp_said.lock().map_or(0, |said| said.0);
    let intervention = crate::barge_in::interrupt(
        &text,
        marks.over_the_lamps_voice,
        just_after,
        heeded.is_none(),
        held || went_on,
        || {
            could_be_echo()
                || crate::make_skill_local::more_than_a_take_back(request, &text, over)
                || (shared.task_stops
                    && crate::agent_tasks::work_handed()
                    && crate::spoken_stop::names_agent_work(&text))
        },
        || crate::made_run::take_stop(Instant::now()),
    );
    if let Some(quiet_run_stop) = intervention {
        drop(prepared.take());
        // Still a turn for the forget hold (Reviewer-three's P1 on #4004): a
        // held forget is let go and this line asked nothing, as `answer()`
        // does for any line that is not a yes, so a later "Yes." runs nothing.
        let asker = forget_asker(scope.as_ref());
        let _ = asked_just_before(
            &shared,
            (request, &text),
            true,
            forgets_asked(&text),
            asker.as_ref(),
            (shared.clock)(),
        );
        let _ = take_held_forget(
            &shared,
            request,
            true,
            &text,
            (asker.as_ref(), keep_asker(scope.as_ref()).as_ref()),
            YesLine::of(scope.as_ref()),
            (shared.clock)(),
        );
        // A stop whose words decline the make under way ends it too, by
        // the model's no's path, and says so (#7912, First on #7570); a
        // bare stop ends the speech only.
        let line = if !quiet_run_stop
            && crate::make_skill_local::declined_over_speech(request, &text, scope.as_ref(), over)
        {
            crate::make_skill_local::WONT_MAKE_LINE
        } else {
            crate::spoken_stop::LINE
        };
        // In the owner's language, as its other fixed lines (#4473).
        eprintln!(
            "lamp-voice second: request {request}: a stop said {}: answered \"{}\", the model not asked ({})",
            if quiet_run_stop {
                "to the lamp while a run is under way"
            } else if just_after {
                "just after the lamp's answer"
            } else {
                "over the lamp's answer"
            },
            shared.fixed(line),
            if quiet_run_stop {
                "#8475"
            } else {
                "voice stop"
            }
        );
        // The person stopped the lamp: the conversation is over, as after
        // the button's Stop or a computer's `turn.end`. The line stays in the
        // thread but keeps none going, so a room line said next needs a name,
        // a turn or a tap (the local leader, 4 Nov: else it started a fresh
        // 45 s of conversation).
        // Its own exchange is covered however late the line is written.
        // A look asked and not begun goes with it (#8019), a parked one too.
        if let Ok(mut asked) = shared.look_asked.lock() {
            asked.take();
        }
        if let Ok(mut parked) = shared.look_parked.lock() {
            parked.take();
        }
        crate::thread::close_now(Some(request));
        // A reminder's ring this line cut is held, not rung once more.
        let _ = shared.emit(ProviderOutput::StopAnswered { request }).await;
        // the call rule: the rule hears of the stop as of a hand's, at
        // the stop, and the stop's own line counts from it.
        shared.stop_said();
        return say_fixed(
            &shared,
            request,
            line,
            if quiet_run_stop {
                "#8475"
            } else {
                "voice stop"
            },
        )
        .await;
    }
    // Only the lamp's name, answered as a call, while the lamp is asleep
    // for the night and rests through sounds (`LAMP_REST_THROUGH_SOUNDS`,
    // #4285): held back, so the name only stirs it, and a TV's "Lamp." or a
    // name with nobody going on never wakes it. A line that goes on from
    // the name is said by it and answered as before, and wakes it.
    if heeded.is_none()
        && !held
        && !empty
        && (called || name_alone(&text))
        && let Some(why) = name_alone_held(&shared)
    {
        heeded = Some(why);
    }
    // `LAMP_VOICE_DAY_SHED` (#7664): near the end of the lamp's day, a line
    // let out only as the conversation going on, by someone other than the
    // one the lamp was talking with (`worker::CONVERSATION_ALONE`, never the
    // caller's own follow-up), is held, not sent to the model only to be
    // judged. A named line, a turn, a tap, a face or the caller's follow-up
    // still goes: the owner's own talk is never shed.
    if heeded.is_none()
        && !held
        && !empty
        && day_alone_held(
            crate::day_shed::worker_level(),
            shared
                .conversation_alone
                .as_ref()
                .and_then(|note| note(request)),
            shared
                .someone_elses
                .as_ref()
                .is_some_and(|someone_elses| someone_elses(request)),
        )
    {
        heeded = Some(DAY_NEAR_HELD);
    }
    if let Some(why) = heeded {
        eprintln!("lamp-voice second: request {request}: its answer is held back: {why}");
    }
    // Words cut short by this line: answered in its place if it is held,
    // dropped if it is answered itself (#1712).
    let carried = shared
        .cut
        .lock()
        .ok()
        .and_then(|mut cut| cut.take())
        .filter(|carried| carried.request < request && carried.at.elapsed() <= CARRY_WITHIN)
        // A stop or "never mind" withdraws them: never asked again, in its
        // place or joined to it.
        .filter(|carried| {
            let stop = says_stop(&text);
            if stop {
                eprintln!(
                    "lamp-voice second: request {}'s words, cut short, are let go: request {request} says stop or never mind",
                    carried.request
                );
            }
            !stop
        })
        // Talk between people (`LAMP_NAME_SAID_TO_A_PERSON=on`, #3945):
        // never answered in a held line's place.
        .filter(|carried| {
            let in_its_place = empty || held || heeded.is_some();
            let to_a_person = cut_said_to_a_person(
                shared.cut_to_a_person && in_its_place,
                &carried.text(),
                &text,
            );
            if let Some(word) = to_a_person {
                // Never played, so never the lamp's words (Sixth on #4507).
                let unsaid = unsay_pieces(&shared, request, carried).unwrap_or(0);
                eprintln!(
                    "lamp-voice second: request {}'s words, cut short, are let go: they or request {request} open with {word:?}, said to a person; their unplayed answers are not kept as the lamp's words ({unsaid} requests, LAMP_NAME_SAID_TO_A_PERSON)",
                    carried.request
                );
            }
            to_a_person.is_none()
        });
    // A line with no words of its own, carried, that the rule never heard
    // (above): it asks nothing of its own, so it adds no doubt to whose
    // words it answers in its place. Words cut short whose every part was
    // settled as the person it is carried for (`said_saying`) are answered
    // in that scope, theirs as their own line was; any other, or none, and
    // it is the room's, as before (lamp-0c4e, 10 Nov, requests 238 and 239:
    // a carried ask read with 3 hits, cut by a 0-word line, was answered
    // as the room's: "nothing in my memory says that"). A later narrow
    // still makes it the room's.
    if let Some(switch) = unheard_empty
        && let Some(lease) = scope.as_ref()
        // Narrowed since by a real sign (another voice): the room's already.
        && lease.scope().is_some_and(|scope| scope.person().is_some())
    {
        let theirs = carried
            .as_ref()
            .and_then(|carried| said_saying(&carried.parts).map(|person| (carried, person)))
            .filter(|(_, person)| {
                lease.carried_for() == Some(person.as_str())
                    && lease
                        .scope()
                        .is_some_and(|scope| scope.person() == Some(person.as_str()))
            });
        if let Some((carried, _)) = theirs {
            eprintln!(
                "lamp-voice second: request {request}: carried, no words of its own: request {}'s words, cut short, keep the scope they were settled in, the person's ({switch})",
                carried.request
            );
        } else {
            lease.narrow_to_room();
            eprintln!(
                "lamp-voice second: request {request}: carried, then the rule never heard its voice: told and kept as the room's ({switch})"
            );
            if prepared.take().is_some() {
                eprintln!(
                    "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
                );
            }
        }
    }
    // The turn's verdict, as the journal says it above (#1155): only for a
    // turn something judged, and never for one with nothing heard.
    if let Some(told) = shared.verdicts.as_ref().filter(|_| !empty) {
        if held || heeded.is_some() {
            told(request, lamp_msgs::TurnVerdict::HeldBack);
        } else if shared.heed.is_some() || marked {
            told(request, lamp_msgs::TurnVerdict::Answered);
        }
    }
    if empty
        || held
        || heeded.is_some()
        || agent_words
            .as_ref()
            .is_some_and(|words| words.trim().is_empty())
    {
        if let Ok(mut last) = shared.held_last.lock() {
            *last = Some(request);
        }
        // Left unanswered: a line held by the rule is not talk, nor are no
        // words at all, which are a sound (as a short sound already is).
        room(|room| {
            if empty {
                room.ended_as_sound(request, monotonic_us());
            }
            room.unanswered(request, monotonic_us());
        });
        // A held agent turn neither runs a local tool nor replays a
        // previous request. Replaying could perform the same action twice.
        if agent {
            if shared.stages(request, &times).await {
                shared
                    .emit(ProviderOutput::TurnComplete {
                        request,
                        idle: true,
                    })
                    .await;
            }
            return;
        }
        // the call rule: only words the one rule let out, by the line
        // that said them, are answered in a held line's place.
        let carried = carried.filter(|carried| {
            let let_out = shared.words_let_out(carried);
            if !let_out {
                eprintln!(
                    "lamp-voice second: request {}'s words, cut short, are not answered in request {request}'s place: the line that said them was not let out",
                    carried.request
                );
            }
            let_out
        });
        if let Some(carried) = carried {
            // In flight before any wait, so a line begun meanwhile carries
            // them (the Reviewer on #2657; reviewer-three's P3 on the chain).
            let holding = holding_while_joining(
                &shared,
                Carried {
                    request,
                    ..carried.clone()
                },
            );
            // A chain's links no verdict judged, judged for a held line:
            // only the voices or one face join them, against the chain's
            // newest piece (words answered in a held line's place are that
            // line's, not the held one's), all within one wait.
            let bound = tokio::time::Instant::now() + JOIN_WAIT;
            let against = carried
                .parts
                .last()
                .map_or(carried.request, |part| part.request);
            let carried = settled(
                shared.same_speaker.as_ref(),
                request,
                carried,
                (false, against, bound),
                None,
            )
            .await;
            if holding && !still_holding(&shared, request) {
                return;
            }
            // Only the carried words again keep their write's owner; joined
            // with new words, the line may ask for a write of its own.
            let (words, said_by, parts, owner, rounds, rounds_epoch) = if empty {
                unsay_carried(&shared, request, &carried);
                (
                    carried.text(),
                    carried.said_by,
                    carried.parts.clone(),
                    carried.memory_write_owner.clone(),
                    carried.rounds.clone(),
                    carried.rounds_epoch,
                )
            } else {
                // While the join waits for a print, the carried words are
                // where a newer line's cut finds them (the Reviewer on
                // #2657).
                let joining = holding_while_joining(
                    &shared,
                    Carried {
                        request,
                        ..carried.clone()
                    },
                );
                let joined = joined_with_cut(
                    &shared,
                    (request, false, bound),
                    &marks,
                    carried.clone(),
                    text.clone(),
                )
                .await;
                if let Err(lost) = asked_unsaying(&shared, (request, joining), &joined.2) {
                    return lost.report();
                }
                match joined {
                    (joined, None, parts) => {
                        (joined, request, parts, WriteOwner::default(), Vec::new(), 0)
                    }
                    (_, Some(carried), _) => {
                        unsay_carried(&shared, request, &carried);
                        (
                            carried.text(),
                            carried.said_by,
                            carried.parts,
                            carried.memory_write_owner,
                            carried.rounds,
                            carried.rounds_epoch,
                        )
                    }
                }
            };
            eprintln!(
                "lamp-voice second: request {request} is held, so request {}'s words, cut short by it, are answered in its place",
                carried.request
            );
            // An offer of seen activity given in the cut words goes with
            // them, held to being played whole in this request (#6543).
            crate::seen_yes::answered_in_place(carried.request, request);
            put_in_flight(
                &shared,
                Carried {
                    request,
                    parts,
                    at: carried.at,
                    said_by,
                    unchecked: Vec::new(),
                    memory_write_owner: owner.clone(),
                    rounds,
                    rounds_epoch,
                    earlier: carried.earlier.clone(),
                },
            );
            // Their go-ahead's write, sent while a cut turn still awaited it
            // (#5853): its result goes with the words, never prepared again.
            // Waited for with the words in flight, so a newer line that cuts
            // this one meanwhile carries them, and the send's record with
            // them.
            let sent_note = match sent_with_words(&shared, &origins(&carried), request).await {
                SentWith::Cut => return,
                SentWith::Nothing => None,
                SentWith::Told(note) => note,
            };
            let lease = scope.clone();
            // Another person's words the carried ones kept, cut short in
            // their pause's grace (`LAMP_ENDPOINT_PAUSE_JOIN`): told first,
            // and the line's keep is the room's (Seventh on #4916).
            let earlier = told_earlier(&shared, request, lease.as_ref(), &carried.earlier);
            let notes = earlier
                .into_iter()
                .chain(sent_note.map(str::to_owned))
                .collect();
            answer(
                &shared,
                (request, lease),
                words,
                Asker::Spoken,
                None,
                None,
                notes,
                times,
                None,
                Some(owner),
            )
            .await;
            return;
        }
        // Held as unclear: the coordinator asks again, or hums, as for the
        // Live route (#926, #828). Told once, before the turn completes.
        let delivered = if heeded.is_some()
            && let Some((_, ask)) = &shared.ask_again
            && let Some((why, cut_in)) = ask(request)
        {
            eprintln!(
                "lamp-voice second: request {request} was held as unclear ({why}): {}",
                if cut_in {
                    "the lamp hums, and the next request is told it was not caught"
                } else {
                    "the coordinator asks again"
                }
            );
            if cut_in && let Ok(mut at) = shared.misheard_at_us.lock() {
                *at = Some(monotonic_us());
            }
            let unclear = ProviderOutput::Unclear {
                request,
                why: why.to_owned(),
                cut_in,
            };
            shared.emit(unclear).await
        } else {
            true
        };
        if delivered && shared.stages(request, &times).await {
            shared
                .emit(ProviderOutput::TurnComplete {
                    request,
                    idle: true,
                })
                .await;
        }
        return;
    }
    // Past ordinary admission, echo, rest and stop handling. A bare
    // call is answered in place above. No model, service note or tool
    // gets the pending details. Real carried words keep their own path.
    if acknowledge_call && carried.is_none() {
        say_fixed(&shared, request, CALL_ACK, "#10573").await;
        return;
    }
    if shared.short_line_text
        && let Some(heard) = short_line_text(&text)
    {
        eprintln!(
            "lamp-voice second: request {request}: a short line is answered: heard {heard:?}, called {called}, said by a name {}, whole {} (LAMP_SHORT_LINE_TEXT)",
            false,
            whole_already(&text)
        );
        #[cfg(test)]
        SHORT_LINES_JOURNALED.with(|journaled| journaled.borrow_mut().push(heard.clone()));
    }
    // This route's speech checks are necessary but do not prove capture was
    // outside playback. Join the coordinator's exact original read span too.
    let setup_capture = setup_words.as_ref().and_then(|_| {
        marks
            .setup_input
            .lock()
            .ok()
            .and_then(|proof| *proof)
            .filter(|capture| {
                turn.captured
                    && began_clear_of_the_lamp
                    && said
                        .lock()
                        .is_ok_and(|said| *said == (capture.first_read_us, capture.last_read_us))
                    && setup_authorized(&shared, turn)
            })
    });
    if let (Some(capture), Some(setup_words)) = (setup_capture, setup_words) {
        turn.setup_words = Some(setup_words_digest(&setup_words));
        if !shared
            .emit(ProviderOutput::PersonTranscript {
                request,
                privacy_generation: turn.privacy_generation,
                capture,
                text: setup_words,
            })
            .await
        {
            return;
        }
    }
    if let Some(words) = agent_words {
        // Care and the exclusion from memory apply to every mind.
        // The regional line is delivered separately from the reply.
        if let Some(care) = &shared.care {
            let now = Instant::now();
            let asks = care.holds(now) && crate::care_line::asks_who_to_call(&words);
            if care_caught || asks {
                care.mark(now, asks);
                care.turn(request);
                crate::remember::keep_out(request);
                crate::care_line::hold_from_summary(request);
            }
        }
        shared.let_out_by_the_rule(request);
        if let Some(heard) = &shared.words_heard {
            heard(request, &words);
        }
        answer(
            &shared,
            (request, scope),
            words,
            Asker::Spoken,
            Some(turn),
            None,
            Vec::new(),
            times,
            None,
            None,
        )
        .await;
        return;
    }
    // the call rule: let out by the rule, so its words may be answered
    // in a held line's place should one cut them short.
    shared.let_out_by_the_rule(request);
    // Words cut short by this line, the same person's: asked before its
    // own, as one line (`LAMP_JOIN_CUT_WORDS`).
    let own = own_part(request, &text, &marks);
    // Another person's words the carried ones kept (`LAMP_ENDPOINT_PAUSE_JOIN`),
    // still told first whether or not this line joins the carried words.
    let kept_earlier = carried
        .as_ref()
        .map(|carried| carried.earlier.clone())
        .unwrap_or_default();
    let cut_from = carried.as_ref().map(origins).unwrap_or_default();
    let (text, carried, parts) = match carried {
        Some(carried) => {
            // While the join waits for a print, this line's own words are
            // where a newer line's cut finds them, as an answered line's are
            // once it is asked (the Reviewer on #2657); after the chain it
            // goes on from, when it began soon enough after it, that link
            // judged at the newer line's verdict.
            let joining = holding_while_joining(
                &shared,
                waiting_chain(request, &marks, &carried, own.clone()),
            );
            let bound = tokio::time::Instant::now() + JOIN_WAIT;
            let joined =
                joined_with_cut(&shared, (request, true, bound), &marks, carried, text).await;
            if let Err(lost) = asked_unsaying(&shared, (request, joining), &joined.2) {
                return lost.report();
            }
            joined
        }
        None => (text, None, vec![own]),
    };
    // Words not joined, a person's ask, kept while this line is answered:
    // answered in its place if its answer only declines
    // (`LAMP_CUT_ASK_ANSWERED`, #5961). Never the name, nor words said to a
    // person, as a held line's are not.
    let keep_cut = shared.cut_ask_answered
        && carried.as_ref().is_some_and(|carried| {
            cut_said_to_a_person(shared.cut_to_a_person, &carried.text(), &text).is_none()
        });
    // Words let go, or none carried: a send kept for them goes too (#5853);
    // kept, only once they are let go.
    let joined_sent = !cut_from.is_empty() && carried.is_none();
    if !joined_sent && !keep_cut {
        drop_sent_write(&shared, None);
    }
    // Words cut short in their pause's grace and not joined to this line,
    // another person's: still answered, first, in this answer
    // (`LAMP_ENDPOINT_PAUSE_JOIN`, Sixth's P2 on #4916), as the asker comes
    // first without the switch.
    let cut_in_the_grace = carried.as_ref().filter(|carried| {
        shared
            .pause_cut
            .lock()
            .ok()
            .and_then(|mut cut| cut.take())
            == Some(carried.request)
            // A bare name is no question: the name's own rules hold it.
            && !name_alone(&carried.text())
    });
    if let Some(carried) = cut_in_the_grace {
        eprintln!(
            "lamp-voice second: request {request}: not joined with request {}'s words, cut short in their pause's grace: the model is told to answer them first (LAMP_ENDPOINT_PAUSE_JOIN)",
            carried.request
        );
    }
    let cut_told = cut_in_the_grace.is_some();
    // Words cut short just before it and not joined (#7976): told beside
    // its words in its first round, whatever the model calls first, never
    // words told above as another person's. One lock, no I/O.
    let split = keep_split_before(
        &shared,
        request,
        &marks,
        carried.as_ref().filter(|_| !cut_told),
    );
    // Nothing showed one person said them all: in the dark no print and no
    // face, so the words may be another person's. The line's keep is the
    // room's, as words told first are (Heron's and Twelve's P2 on #7990),
    // and the chat begun early, asked as the person's, is dropped.
    if split.is_some() {
        if let Some(scope) = &scope {
            scope.narrow_to_room();
        }
        if prepared.take().is_some() {
            eprintln!(
                "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was asked as the person's, and the line is told cut words (#7976)"
            );
        }
    }
    let earlier_parts: Vec<Part> = kept_earlier
        .into_iter()
        .chain(
            cut_in_the_grace
                .into_iter()
                .flat_map(|carried| carried.parts.clone()),
        )
        .collect();
    // Told under this line's scope narrowed to the room's (Seventh's P2 on
    // #4916): another person's "remember…" is never kept as this line's
    // person's. The chat begun early was asked as theirs, so it is dropped.
    let earlier = told_earlier(&shared, request, scope.as_ref(), &earlier_parts);
    let earlier_told = earlier.is_some();
    if earlier_told && prepared.take().is_some() {
        eprintln!(
            "lamp-voice second: request {request}: the chat begun on its early words is dropped: it was told as the person's"
        );
    }
    // The first request answered after a misheard cut-in was hummed for,
    // within `NOTE_WITHIN_US`: the model is told it did not catch it, as the
    // Live worker tells it (`LAMP_MISHEARD_HUM`, #828). Once.
    let misheard = shared
        .misheard_at_us
        .lock()
        .ok()
        .and_then(|mut at| at.take())
        .filter(|held| crate::misheard_hum::answers_the_hum(*held, monotonic_us()))
        .map(|_| crate::misheard_hum::NOTE.to_owned());
    // The first request asked after a hand or the head stopped the lamp: the
    // model is told so, as Gemini is (`STOPPED_NOTE`, #1148), so the story
    // that was stopped is not begun again.
    let stopped = shared.stop_untold.lock().ok().and_then(|mut untold| {
        let stop = untold
            .as_mut()
            .filter(|stop| stop.request == request && !stop.asked)?;
        stop.asked = true;
        Some(crate::provider_worker::STOPPED_NOTE.to_owned())
    });
    // The first request asked after a push on the body ended a skill's
    // search: the model is told so, as of a stop, and these words may ask
    // for a look again (#2904).
    let pushed = shared
        .search_pushed(|pushed| pushed.asked(request, monotonic_us()))
        .flatten()
        .map(|note| {
            eprintln!(
                "lamp-voice second: request {request}: the model is told the person stopped the search with a hand"
            );
            note.to_owned()
        });
    let staff = shared
        .staff
        .as_ref()
        .and_then(|staff| staff(request, &text));
    // The owner's place, only for words that need a place (#4333).
    let place = shared
        .place
        .as_ref()
        .and_then(|place| place(request, &text));
    // What the owner linked in the app's Connectors, beside the owner's own
    // line alone (#5523): read from what `lamp-services` last said, no wait.
    let linked = shared
        .linked
        .as_ref()
        .and_then(|linked| linked(request, &text, scope.as_ref()));
    // The owner's recent service records, beside the owner's own line alone
    // (`LAMP_SERVICE_RECORDS_TOLD`): what the voice holds, no wait.
    let records = shared
        .records
        .as_ref()
        .and_then(|records| records(request, &text, scope.as_ref()));
    // The events the owner's last calendar read found, kept a few minutes
    // for a move or cancel by id (`LAMP_SERVICE_READ_IDS_KEPT`): beside
    // the asker's own line alone, no wait.
    let read_ids = crate::service_read_ids::note_for(
        crate::services::owner_of(scope.as_ref()).as_deref(),
        Instant::now(),
    );
    if let Some(note) = &read_ids {
        eprintln!(
            "lamp-voice second: request {request}: the owner's line is told {} event id(s) a calendar read kept, {} bytes (LAMP_SERVICE_READ_IDS_KEPT)",
            note.lines().filter(|line| line.starts_with("- ")).count(),
            note.len()
        );
    }
    // What memory holds for these words: the prepared chat's, when it was
    // begun on them (so its round still stands), else asked now, off the
    // runtime's thread (Fourth's P3 on #2229).
    let remembered = match prepared
        .as_ref()
        .filter(|prepared| prepared.matches_words(&text))
    {
        Some(prepared) => prepared.remembered.clone(),
        // A line held only by a gap is told no hits ([`held_by_gap`]).
        None if held_by_gap(scope.as_ref()) => None,
        None => match shared.remembered.clone() {
            Some(note) => {
                let words = text.clone();
                let lease = scope.clone();
                tokio::task::spawn_blocking(move || note(request, &words, lease.as_ref()))
                    .await
                    .ok()
                    .flatten()
            }
            None => None,
        },
    };
    // Its name heard as it began: told as the Live route tells it (#1712:
    // without it this route missed two calls this morning).
    let named = shared
        .name_note
        .as_ref()
        .and_then(|note| note(request))
        .map(str::to_owned);
    // The lamp's name heard as another word at the line's start is no name
    // (#3504 finding N4).
    let fired = shared
        .name_fired
        .as_ref()
        .is_some_and(|fired| fired(request));
    let wake = wake_not_a_name(
        request,
        &text,
        fired || named.is_some(),
        crate::remember::heard::on(),
    );
    // A task prepared and waiting for a yes: this route's history keeps the
    // words of its last exchanges, not its calls, so the model is told, or a
    // yes is taken as a new hand-over (#1712).
    // And a write read back and waiting for its "send", with what it holds
    // (#5962): never asked for again.
    // A plain no to a task read back drops it at once (#6582).
    crate::consent::addressed(
        request,
        turn.session,
        scope.as_ref(),
        &text,
        (shared.clock)(),
    );
    let declined = shared
        .task_declined
        .as_ref()
        .and_then(|declined| declined(request, &text));
    if declined.is_some() {
        eprintln!(
            "lamp-voice second: request {request}: a plain no to the task read back: the no taken in code, the task dropped before the chat round (#7027)"
        );
    }
    // A whole plain yes to it, heard clear of the lamp's voice, starts it in
    // code before the chat round (#7027): on lamp-9adf a round that never
    // began, or a model that answered in words alone, lost 2 of 5 such
    // yeses. Asked of the tasks part off the runtime's thread, bounded by
    // its deadline; the model's own confirm after it finds nothing waiting.
    // Only a plain yes while a task waits leaves the runtime's thread: any
    // other line costs nothing here.
    let taken = match (&declined, &shared.task_yes) {
        (None, Some(yes))
            if began_clear_of_the_lamp
                && crate::agent_tasks::awaits_yes(Instant::now())
                && crate::consent::task_yes(&text) =>
        {
            let (yes, words) = (yes.clone(), text.clone());
            let person = crate::services::owner_of(scope.as_ref());
            tokio::task::spawn_blocking(move || yes(request, &words, person.as_deref()))
                .await
                .ok()
                .flatten()
        }
        _ => None,
    };
    if taken.is_some() {
        eprintln!(
            "lamp-voice second: request {request}: a plain yes to the task read back: the yes taken in code, the task started before the chat round (#7027)"
        );
        // The lamp's own work, for a question about it later, as a model's
        // task call marks it (#829).
        if let Some(did) = &shared.did {
            did(Did::Worked(monotonic_us()));
        }
        // Kept as the model's own confirm is kept, told as handed over, so
        // a later turn's history shows the task started (#7930).
        if let Some(keep) = &shared.keeps_calls {
            keep(
                request,
                crate::agent_tasks::CONFIRM,
                &serde_json::Value::Object(serde_json::Map::new()),
                Some(TASK_HANDED_OVER),
            );
        }
    }
    let waiting = declined
        .or(taken)
        .or_else(|| {
            shared
                .task_waiting
                .as_ref()
                .and_then(|note| note(request, &text))
        })
        // A plain no to a skill run's write read back drops it at once
        // (#6432).
        .or_else(|| crate::services::run_declined(request, &text))
        .or_else(|| {
            let owner = crate::services::owner_of(scope.as_ref());
            crate::services::waiting_note(request, owner.as_deref(), Instant::now())
        });
    // Work handed over and still open (#7930), last in the chain: read
    // from the tasks part off the runtime's thread, only while work was
    // handed over and no other note won, so never on a line code took
    // above.
    let waiting = match (waiting, &shared.open_work) {
        (None, Some(note)) if crate::agent_tasks::work_handed() => {
            let note = note.clone();
            tokio::task::spawn_blocking(move || note(request))
                .await
                .ok()
                .flatten()
        }
        (waiting, _) => waiting,
    };
    // At setup, a line that spells their name: the read-back to say, the
    // name as a word, never its letters (#5580 row 2).
    let spelled = shared.spelled_name.as_ref().and_then(|note| note(&text));
    if spelled.is_some() {
        eprintln!(
            "lamp-voice second: request {request}: its words spell the person's name at setup: the model is told to say it back as the name"
        );
    }
    // Let out only as the conversation going on: it may be people's talk.
    let alone = shared
        .conversation_alone
        .as_ref()
        .and_then(|note| note(request))
        .map(str::to_owned);
    // The first line after the lamp's own news: a reply to it, or new work
    // to hand over (#8701).
    let after_news = shared
        .after_news
        .as_ref()
        .and_then(|note| note(request))
        .map(str::to_owned);
    if after_news.is_some() {
        eprintln!(
            "lamp-voice second: request {request}: the first thing said after the lamp's own news: the model is told a new request in it is handed over as any other"
        );
    }
    let mut state = turn_state::Snapshot::read(shared.state_bus.as_ref());
    state.linked = linked;
    if shared.state_bus.is_some() && crate::services::owner_of(scope.as_ref()).is_some() {
        state.skills = tokio::task::spawn_blocking(turn_state::Snapshot::skill_counts)
            .await
            .ok()
            .flatten();
    }
    state.desk = crate::seen_yes::state_note(shared.desk_noticing.as_deref(), &text);
    state.interrupted = (!cut_in.is_empty()).then(|| crate::cut_in_told::note(&text));
    let follows_on = (marks.follows_on && !marks.sound.load(Ordering::Acquire))
        .then(|| {
            if shared.busy(request) {
                eprintln!(
                    "lamp-voice second: request {request}: begun soon after the lamp spoke, in a busy room; the model is not told it may follow on"
                );
                None
            } else {
                eprintln!(
                    "lamp-voice second: request {request}: the model is told it may follow on from what the lamp said"
                );
                Some(crate::follows_on::NOTE.to_owned())
            }
        })
        .flatten();
    // A line that is a call with nothing past it answers no skill's
    // say-back waiting for its answer: none is taken in it, its round is
    // not forced to give one, and the wait goes on for the next line
    // (`skill_write_yes::line_heard`; lamp-9adf, 17 Nov 13:58: a lone name
    // put a made skill's code on). A call as the route tells the model one
    // (`called`, the coordinator's hearing of the name alone: "Hi Lamp",
    // "Lamp ơi"), or as the coordinator reads a line of the name alone
    // (`attention::only_the_name`: "Hello Lamp?"), or this route's own name
    // alone, or no words at all.
    // Its words too: only a plain yes the code reads confirms a made
    // skill's remove (`skill_write_yes::plain_answer`, #7683), and only a
    // plain replace a clash's replace (`made_clash::line_heard`).
    // A name-only event vetoes a write even if the recognizer supplied
    // words that the current language does not recognize as a greeting.
    let name_only = marks.called.load(Ordering::Acquire)
        || called
        || text.trim().is_empty()
        || name_alone(&text)
        || crate::attention::only_the_name(&text);
    crate::skill_write_yes::line_heard(request, name_only, &text);
    crate::made_clash::line_heard(request, name_only, &text);
    // A remove on the line right after one that found nothing is asked
    // only when this line names the skill (`made_remove::line_heard`).
    if !name_only {
        crate::made_remove::line_heard(request, &text);
    }
    let called = called.then(|| {
        eprintln!(
            "lamp-voice second: request {request}: only the lamp's name was said, and the model is told so"
        );
        crate::provider_worker::CALLED_NOTE.to_owned()
    });
    // A stuffy room, told beside what a person says (#1712's map, item 6).
    let air = shared.air.as_ref().and_then(|(note, _)| note(request));
    // Scope-specific notes require a known person currently in view.
    let known_in_view = scope
        .as_ref()
        .and_then(crate::memory_scope::ScopeLease::scope)
        .is_some_and(|scope| scope.person().is_some() && !scope.held());
    // Said by name: answer it; else it may not be for the lamp. The line let
    // out by a conversation alone has its own note for that.
    let call = alone
        .is_none()
        .then(|| {
            shared
                .call_note
                .as_ref()
                .and_then(|note| note(request, &text))
        })
        .flatten()
        .map(str::to_owned);
    let mut notes: Vec<String> = stopped
        .into_iter()
        .chain(earlier)
        .chain(split)
        .chain(pushed)
        .chain(misheard)
        .chain(staff)
        .chain(place)
        // A made skill's sends since the last told (#6066), once each.
        .chain(crate::skill_writes_told::note_for(request))
        // A skill said back and waiting for its yes (#6066, #6305, #6307):
        // its id, as this route's history keeps no call's answer.
        .chain(crate::skill_write_yes::waiting_note(
            request,
            Instant::now(),
        ))
        // A voice make still under way (lamp-9adf, 17 Nov): what is being
        // made, nothing of it on yet, and the id a no drops it by.
        .chain(crate::make_skill_local::making_note(request))
        // A made skill that clashes with one on the lamp, waiting for the
        // person's choice (#6593): its clash_id and question, for the same
        // reason (the Reviewer-lead's P1 on #6614).
        .chain(crate::made_clash::waiting_note(request, Instant::now()))
        // The skill made, or turned off or on, in the owner's conversation
        // (#7660): what "the skill you just made" and "it" mean.
        .chain(crate::just_made::note_here(
            request,
            scope.as_ref(),
            Instant::now(),
        ))
        // Makes waiting their turn (`LAMP_MAKE_QUEUE`, #7679): their labels
        // and ids, so "never mind the gold one" can drop one. None waiting
        // (always, with the switch off), nothing.
        .chain(crate::make_queue::note())
        // The walk Lamp leads by voice not finished (#8871 phase 2): its
        // answer to anything else brings the person back to the step, told
        // only that, never a step list.
        .chain(
            crate::onboarding::walk_v2::steer_note()
                .map(crate::onboarding::walk_v2::make_refused_note),
        )
        // An app's live context lines (`LAMP_APP_MEMORY`, #7415), each a
        // quoted note with its source, by #7900's short-lived note: told
        // for this turn only, never kept; nothing while Lamp is private.
        // Only on the owner's turn, by the known-person gate above: never a
        // guest's or the room's (the Reviewer-lead's P3 on #8313).
        .chain(crate::app_context::notes_for(
            crate::app_context::now_ms(),
            shared.private_now.load(Ordering::SeqCst),
            scope
                .as_ref()
                .and_then(crate::memory_scope::ScopeLease::scope)
                .filter(|_| known_in_view)
                .and_then(|scope| scope.person()),
        ))
        // An installed app's tools (#8406): their section,
        // on the owner's turn by the same gate, never while private, in the
        // care hold or for a line let in only as the conversation going on
        // or, with the call rule, as an unnamed follow-up to words that
        // asked nothing; this also marks the request the tools are offered
        // on. An app the line was told to as a phrase offers none on it
        // (#8386).
        .chain(crate::app_tools::notes_for(
            request,
            &text,
            crate::app_tools::now_ms(),
            shared.private_now.load(Ordering::SeqCst),
            shared
                .care
                .as_ref()
                .is_some_and(|care| care.holds(Instant::now()) || care.is_turn(request)),
            scope
                .as_ref()
                .and_then(crate::memory_scope::ScopeLease::scope)
                .filter(|_| known_in_view)
                .and_then(|scope| scope.person()),
        ))
        .chain(records)
        .chain(read_ids)
        .chain(remembered)
        .chain(named)
        .chain(wake)
        .chain(call)
        .chain(alone)
        .chain(after_news)
        .chain(waiting)
        .chain(spelled)
        .chain(follows_on)
        .chain(called)
        .chain(air)
        // `LAMP_KEEP_QUIETLY`: a known person's own plain facts kept quietly,
        // on a line they were seen saying; never in the room's scope (the
        // Reviewer-lead's P2s on #5053).
        .collect();
    let (kept_cut, let_go) = match carried.filter(|_| !cut_told) {
        Some(carried) if keep_cut => (Some(carried), None),
        carried => (None, carried),
    };
    if let Some(carried) = let_go {
        eprintln!(
            "lamp-voice second: request {}'s words, cut short, are let go: request {request} is answered",
            carried.request
        );
    }
    if let Some(kept) = &kept_cut {
        eprintln!(
            "lamp-voice second: request {}'s words, cut short, wait on request {request}'s answer: answered in its place if it only declines (LAMP_CUT_ASK_ANSWERED)",
            kept.request
        );
        if let Ok(mut declined) = shared.declined_in_place.lock() {
            *declined = Some(request);
        }
    }
    let memory_write_owner = WriteOwner::default();
    put_in_flight(
        &shared,
        Carried {
            request,
            parts,
            at: Instant::now(),
            said_by: request,
            unchecked: Vec::new(),
            memory_write_owner: memory_write_owner.clone(),
            rounds: Vec::new(),
            rounds_epoch: 0,
            // The earlier words told first stay with these, never joined:
            // a line that cuts this one short tells them again (Seventh's
            // P3 on #4916).
            earlier: if earlier_told {
                earlier_parts
            } else {
                Vec::new()
            },
        },
    );
    // Joined with words whose write their go-ahead sent while a cut turn
    // still awaited it (#5853): its result goes with them, its note before
    // the cut-in's, which come last.
    if joined_sent {
        match sent_with_words(&shared, &cut_from, request).await {
            SentWith::Cut => return,
            SentWith::Nothing | SentWith::Told(None) => {}
            SentWith::Told(Some(note)) => {
                notes.push(note.to_owned());
            }
        }
    }
    if let Some(care) = &shared.care {
        state.care(care, request, &text, care_caught);
    }
    notes.extend(state.note());
    if let Some(heard) = &shared.words_heard {
        heard(request, &text);
    }
    let lease = kept_cut.as_ref().and(scope.clone());
    let kept_times = kept_cut.as_ref().map(|_| times.clone());
    answer(
        &shared,
        (request, scope),
        text,
        Asker::Spoken,
        Some(turn),
        None,
        notes,
        times,
        prepared,
        Some(memory_write_owner),
    )
    .await;
    if let (Some(carried), Some(times)) = (kept_cut, kept_times) {
        answered_if_declined(&shared, (request, lease), carried, times).await;
    }
}

/// Words a line let out cut short and kept while it was answered
/// (`LAMP_CUT_ASK_ANSWERED`, #5961): answered in `request`'s place when its
/// answer only declined, as a held line's are (#1712); else let go, as
/// before, with any send kept for them (#5853).
async fn answered_if_declined(
    shared: &Shared,
    (request, lease): (u64, Option<crate::memory_scope::ScopeLease>),
    carried: Carried,
    times: Arc<Mutex<Times>>,
) {
    let declined = shared
        .declined_in_place
        .lock()
        .ok()
        .and_then(|mut declined| declined.take_if(|of| *of == request))
        .is_some()
        // the call rule: only words the one rule let out.
        && shared.words_let_out(&carried);
    if !declined {
        drop_sent_write(shared, None);
        eprintln!(
            "lamp-voice second: request {}'s words, cut short, are let go: request {request} is answered",
            carried.request
        );
        return;
    }
    eprintln!(
        "lamp-voice second: request {request} only declined, so request {}'s words, cut short by it, are answered in its place (LAMP_CUT_ASK_ANSWERED)",
        carried.request
    );
    crate::services::answered_in_place(request);
    crate::seen_yes::answered_in_place(carried.request, request);
    unsay_carried(shared, request, &carried);
    let owner = carried.memory_write_owner.clone();
    put_in_flight(
        shared,
        Carried {
            request,
            unchecked: Vec::new(),
            ..carried.clone()
        },
    );
    // Their go-ahead's write, as a held line's (#5853).
    let sent_note = match sent_with_words(shared, &origins(&carried), request).await {
        SentWith::Cut => return,
        SentWith::Nothing => None,
        SentWith::Told(note) => note,
    };
    let notes = told_earlier(shared, request, lease.as_ref(), &carried.earlier)
        .into_iter()
        .chain(sent_note.map(str::to_owned))
        .collect();
    answer(
        shared,
        (request, lease),
        carried.text(),
        Asker::Spoken,
        None,
        None,
        notes,
        times,
        None,
        Some(owner),
    )
    .await;
}

/// How long a listener kept for the next line is kept: a conversation's
/// lines come seconds apart, and after this the lamp keeps nothing open
/// (#1712, the first builder at 00:31: "at most a few minutes").
pub const KEPT_FOR: Duration = Duration::from_secs(180);

/// Whether a line's words are a stop, not a request going on: "never mind"
/// anywhere in them, or a stop word or pair of the stop words' one list
/// ([`crate::stop_words::stop_phrase`]: "Stop.", "Lamp, hold on.") in a
/// line of three words or fewer. The words it cut short are then let go,
/// held or let out (a reviewer's P2 on the join, 22 Oct).
fn says_stop(text: &str) -> bool {
    let words = crate::not_speech::plain_words(text);
    words
        .windows(2)
        .any(|pair| pair[0] == "never" && pair[1] == "mind")
        || words.iter().any(|word| word == "nevermind")
        || (words.len() <= 3 && crate::stop_words::stop_phrase(text))
}

/// The word said to a person ([`crate::attention::SAID_TO_A_PERSON`]) that
/// opens words `cut` short, or the line `held` that cut them, when `on`
/// (`LAMP_NAME_SAID_TO_A_PERSON=on`): they are then let go, not answered in
/// the held line's place. Words that call the lamp ([`crate::attention::called`])
/// are said to it, whoever the held line after them was said to
/// (Reviewer-three on #4507: "Lamp, what time is it in London right now?"
/// cut by "Sir, what time is this?").
fn cut_said_to_a_person(on: bool, cut: &str, held: &str) -> Option<&'static str> {
    if !on {
        return None;
    }
    crate::attention::said_to_a_person_in_a_cut_line(cut).or_else(|| {
        if crate::attention::called(cut) {
            None
        } else {
            crate::attention::said_to_a_person(held)
        }
    })
}

/// With `LAMP_JOIN_CUT_WORDS`, the words a line holds while its join waits
/// for a print, put in flight before the wait: a third line begun during
/// it is a cut, as any line's is, and carries them. Before, they were out
/// of every slot through the wait, and a line held after it found nothing:
/// the first question was lost (the Reviewer on #2657). `true` when the
/// join can wait.
fn holding_while_joining(shared: &Shared, held: Carried) -> bool {
    if shared.same_speaker.is_none() {
        return false;
    }
    put_in_flight(shared, held);
    true
}

/// What `request`'s answer is told of `earlier`, another person's words cut
/// short in their pause's grace and not joined to its own
/// ([`Carried::earlier`], `LAMP_ENDPOINT_PAUSE_JOIN`): to answer them first
/// ([`crate::pause_join::earlier_line`]), those older than
/// [`CHAIN_MOST_FOR`] let go. When it is told, `scope` is narrowed to the
/// room's for the whole answer (Seventh's P2 on #4916): the line's lease is
/// its person's, but the words may be a guest's, so a "remember my
/// birthday is in May" said by them is never kept as that person's, as
/// another voice in the conversation keeps nothing for them
/// (`LAMP_PERSON_SCOPE_ONE_FACE`). None, and nothing narrowed, with none.
fn told_earlier(
    shared: &Shared,
    request: u64,
    scope: Option<&crate::memory_scope::ScopeLease>,
    earlier: &[Part],
) -> Option<String> {
    let now = (shared.clock)();
    let kept: Vec<Part> = earlier
        .iter()
        .filter(|part| now.saturating_duration_since(part.at) <= CHAIN_MOST_FOR)
        .cloned()
        .collect();
    let words = words_of(&kept);
    if words.is_empty() {
        return None;
    }
    if let Some(scope) = scope {
        scope.narrow_to_room();
    }
    eprintln!(
        "lamp-voice second: request {request}: told to answer first another person's words cut short in their pause's grace, its keep the room's (LAMP_ENDPOINT_PAUSE_JOIN)"
    );
    Some(crate::pause_join::earlier_line(&words))
}

/// `carried` in flight, its request recorded as asked
/// ([`Shared::asked_last`]).
/// A finished chat round of `request` (its calls and their results), kept
/// with its words in flight so a held line answering them again goes on
/// from it (#5026).
fn carry_round(shared: &Shared, request: u64, epoch: u64, round: &[Message]) {
    if let Ok(mut in_flight) = shared.in_flight.lock()
        && let Some(carried) = in_flight.as_mut().filter(|carried| {
            carried.request == request
                && carried.rounds_epoch == epoch
                && epoch == shared.send_content_epoch.load(Ordering::Acquire)
                && epoch != u64::MAX
        })
    {
        carried.rounds.extend_from_slice(round);
    }
}

/// A write's send under way in `request`'s turn (#5853): its call, when it
/// began, its attempt id ([`send_attempt_in_context`]) and the route's answer once it
/// came. Every try of a request is kept, up to a batch's
/// [`net::MOST_CALLS`], refusals let go first, so a later try (the gate's
/// refusal of a write already sent) never hides the one that went (Third's
/// and Second's HOLDs on #5863); the newest [`SENDS_KEPT`] requests'. Kept
/// by [`sending`] until
/// the turn carries the round ([`carry_round`]), a turn given it ends
/// ([`sent_given_over`]) or its words are let go, so every newer line that
/// cuts the words while the send is still awaited finds what it did: the
/// cut turn never finished the round that would have carried it.
struct SentWrite {
    request: u64,
    attempt: u64,
    content: Arc<Mutex<SendContent>>,
    began: tokio::time::Instant,
    told: tokio::sync::watch::Receiver<Option<Value>>,
}

/// A receipt's display payload is separate from its send accounting. Handles
/// may outlive ledger eviction or a wait, so they retain the shared epoch.
struct SendContent {
    call: Option<net::ToolCall>,
    epoch: u64,
    current: Arc<AtomicU64>,
    answered: tokio::sync::watch::Sender<Option<Value>>,
}

impl SendContent {
    fn redact_if_old(&mut self) {
        if self.epoch != self.current.load(Ordering::Acquire) || self.epoch == u64::MAX {
            self.call = None;
            self.answered.send_modify(|told| {
                *told = told.as_ref().map(send_outcome_only);
            });
        }
    }

    fn finish(&mut self, told: Value) {
        self.redact_if_old();
        let told = if self.call.is_none() {
            send_outcome_only(&told)
        } else {
            told
        };
        self.answered.send_replace(Some(told));
    }
}

/// No old ID, arguments, service name, error detail or response body survives.
fn send_outcome_only(told: &Value) -> Value {
    if *told == crate::tools::unavailable() {
        crate::tools::unavailable()
    } else {
        // A saved draft's receipt keeps its success, never as "sent"
        // (Reviewer-two's HOLD on #5982 at `447e218c55`).
        if told["sent"] != true && told["saved"] == true {
            serde_json::json!({"sent": false, "saved": true})
        } else if told["sent"] != true && told["deleted"] == true {
            // A saved draft deleted (`delete_draft`): done, never "sent".
            serde_json::json!({"sent": false, "deleted": true})
        } else {
            serde_json::json!({"sent": told["sent"] == true})
        }
    }
}

/// Captured before constructing the runner, including synchronous runner work.
struct SendAttempt {
    id: u64,
    epoch: u64,
}

const SENT_REDACTED_NOTE: &str = "(For you to know: their earlier write was already sent. Its details were forgotten. Confirm only that it was sent; do not reconstruct its contents or call service_write again for it.)";
/// [`SENT_REDACTED_NOTE`] for a draft that was saved, never called sent.
const SAVED_REDACTED_NOTE: &str = "(For you to know: their earlier draft was already saved (or, if they asked, deleted), not sent. Its details were forgotten. Confirm only that it was done in their Gmail Drafts; do not reconstruct its contents or call service_write again for it.)";
const SEND_REDACTED_REFUSED_NOTE: &str = "(For you to know: the earlier write was not sent. Its details were forgotten; do not reconstruct or describe them.)";

/// Told the model answering words again whose own write their go-ahead
/// sent (#5853), beside the send's call and result.
const SENT_WRITE_NOTE: &str = "(For you to know: their go-ahead already sent the write they asked for (or, for a draft, saved it); its service_write call and result are given with their words. Say in a few words what was done; do not call service_write again for it.)";
/// The same, when the send's answer did not come within
/// [`crate::services::DEADLINE`]: sent, its result not known, never "nothing
/// was sent".
const SENT_UNKNOWN_NOTE: &str = "(For you to know: their go-ahead already sent the write they asked for, but its result is not known yet. Say it was sent and that you could not confirm it yet; do not call service_write again for it.)";
/// The same, when no answer came within the bound and the services hold
/// nothing of the send: not known to have gone, never "already sent".
const SEND_NOT_KNOWN_NOTE: &str = "(For you to know: their go-ahead asked for the write to be sent, but whether it went is not known. Say you could not confirm it; do not call service_write again for it.)";
/// What a `service_write` is told in that turn: nothing runs, nor "sent".
const SEND_NOT_KNOWN: &str = "Not run: whether the write their go-ahead asked for went is not known. Do not prepare it again; say you could not confirm it.";
/// How many requests' send tries are kept ([`SentWrite`]).
const SENDS_KEPT: usize = 8;
/// What a `service_write` is told in a turn answering words whose write was
/// sent ([`sent_already`]): nothing runs, so no new read-back follows.
const ALREADY_SENT: &str = "Not run: the write their go-ahead asked for was already sent (or, for a draft, saved). Do not prepare it again; confirm only that it was sent (or, for a draft, saved).";

/// A new attempt id for `call` when it is a write's send
/// ([`crate::services::may_send`]), and its arguments marked with it
/// ([`crate::services::ATTEMPT`]), so the services keep its receipt as its
/// own (#5853). Any other call: none, and its arguments as they are.
#[cfg(test)]
fn send_attempt(shared: &Shared, call: &net::ToolCall) -> (Option<SendAttempt>, Value) {
    let epoch = shared.send_content_epoch.load(Ordering::Acquire);
    send_attempt_in_context(shared, call, epoch)
}

fn send_attempt_in_context(
    shared: &Shared,
    call: &net::ToolCall,
    epoch: u64,
) -> (Option<SendAttempt>, Value) {
    if !crate::services::may_send(&call.name, &call.args) {
        return (None, call.args.clone());
    }
    let attempt = shared.send_attempts.fetch_add(1, Ordering::Relaxed) + 1;
    let mut args = call.args.clone();
    if let Some(marked) = args.as_object_mut() {
        marked.insert(crate::services::ATTEMPT.into(), attempt.into());
    }
    (Some(SendAttempt { id: attempt, epoch }), args)
}

/// Whether a kept try was answered and did not go: the first let go.
fn refused(sent: &SentWrite) -> bool {
    sent.told
        .borrow()
        .as_ref()
        .is_some_and(|told| !crate::services::went(told) && *told != crate::tools::unavailable())
}

/// `running`, `call` of `request`'s turn: a write's send (`attempt` from
/// [`send_attempt_in_context`]) is run on a task of its own, so it goes on to its
/// answer if a newer line cuts the turn, and kept in [`Shared::sent_write`]
/// with that answer (`told_of`) once it comes (#5853). Any other call:
/// `running` as it is.
fn sending<T: Send + 'static>(
    shared: &Shared,
    (request, attempt): (u64, Option<SendAttempt>),
    call: &net::ToolCall,
    running: BoxFuture<'static, T>,
    told_of: fn(&T) -> Value,
) -> BoxFuture<'static, T> {
    let Some(attempt) = attempt else {
        return running;
    };
    let (answered, told) = tokio::sync::watch::channel(None);
    let content = Arc::new(Mutex::new(SendContent {
        call: Some(call.clone()),
        epoch: attempt.epoch,
        current: shared.send_content_epoch.clone(),
        answered,
    }));
    // Same ordering as forget admission: in_flight, ledger, receipt. A runner
    // constructed before forget cannot register fresh display content afterward.
    let publication = shared.in_flight.lock().ok();
    if let Ok(mut state) = content.lock() {
        state.redact_if_old();
    }
    if let Ok(mut sent) = shared.sent_write.lock() {
        // The newest requests': an older request's tries go first, never a
        // newer one's for an older one's (Second's trace on #5863).
        let mut requests: Vec<u64> = sent.iter().map(|sent| sent.request).collect();
        requests.sort_unstable();
        requests.dedup();
        let fits = if requests.contains(&request) || requests.len() < SENDS_KEPT {
            true
        } else if requests[0] < request {
            let oldest = requests[0];
            sent.retain(|sent| sent.request != oldest);
            true
        } else {
            false
        };
        // A batch at its bound: a refused try goes, never one that went or
        // may have gone.
        let mine = sent.iter().filter(|sent| sent.request == request).count();
        let fits = fits
            && (mine < net::MOST_CALLS
                || sent
                    .iter()
                    .position(|sent| sent.request == request && refused(sent))
                    .map(|at| sent.remove(at))
                    .is_some());
        if fits {
            sent.push(SentWrite {
                request,
                attempt: attempt.id,
                content: content.clone(),
                began: tokio::time::Instant::now(),
                told,
            });
        }
    }
    drop(publication);
    let task = tokio::spawn(async move {
        let out = running.await;
        if let Ok(mut content) = content.lock() {
            content.finish(told_of(&out));
        }
        out
    });
    Box::pin(async move {
        match task.await {
            Ok(out) => out,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    })
}

/// The sends kept in [`Shared::sent_write`] dropped: `request`'s only, or
/// any with `None`.
fn drop_sent_write(shared: &Shared, request: Option<u64>) {
    if let Ok(mut sent) = shared.sent_write.lock() {
        sent.retain(|sent| request.is_some_and(|request| sent.request != request));
    }
}

/// The requests whose words `carried` holds: its own and each part's. A
/// send is kept by its own request, whichever line carries its words on
/// (#5853, the HOLD on #5863: a second cut carried them as the first held
/// line's).
fn origins(carried: &Carried) -> Vec<u64> {
    std::iter::once(carried.request)
        .chain(carried.parts.iter().map(|part| part.request))
        .collect()
}

/// What [`sent_with_words`] found.
enum SentWith {
    /// No send kept for the words.
    Nothing,
    /// A newer line cut `request` while it waited for the send's answer:
    /// the words, and the send's record, are that line's now.
    Cut,
    /// The send's call and result went with the words; the note to tell,
    /// if any.
    Told(Option<&'static str>),
}

/// The send a cut turn made for words `request` now answers again, held
/// or joined, their requests `origins` (#5853, lamp-9adf: the write was
/// sent, the held line's model was given no trace of it, and prepared a new
/// one). Called with the words in flight as `request`'s, so a newer line
/// that cuts it while it waits carries them on. Its answer is waited for,
/// bounded by [`crate::services::DEADLINE`] from when the send began; the
/// record is only read, and stays until a turn given it ends
/// ([`sent_given_over`]) or the words are let go. Its call and result go
/// into the words' carried rounds, as [`carry_round`] would have carried
/// them, once only. Sent, or passed the gate with no answer: the note, and
/// `request`'s turn runs no `service_write` ([`sent_already`]). Refused, or
/// never reaching the services: its result only, never told as sent.
async fn sent_with_words(shared: &Shared, origins: &[u64], request: u64) -> SentWith {
    // The newest of the words' requests that made a send: its tries.
    let kept: Vec<_> = shared
        .sent_write
        .lock()
        .map(|sent| {
            let origin = sent
                .iter()
                .map(|sent| sent.request)
                .filter(|request| origins.contains(request))
                .max();
            sent.iter()
                .filter(|sent| Some(sent.request) == origin)
                .map(|sent| {
                    (
                        sent.request,
                        sent.attempt,
                        sent.content.clone(),
                        sent.began,
                        sent.told.clone(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let Some(origin) = kept.first().map(|kept| kept.0) else {
        return SentWith::Nothing;
    };
    // Each try's answer, waited for within its own bound.
    let mut answers = Vec::new();
    for (_, attempt, content, began, mut told) in kept {
        let came = tokio::time::timeout_at(
            began + crate::services::DEADLINE,
            told.wait_for(Option::is_some),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .map(|told| told.clone().unwrap_or_default());
        answers.push((attempt, content, came));
    }
    // Serialize the final payload decision and publication with admission.
    // Never hold this guard while waiting for a runner or receipt.
    let Ok(mut publication) = shared.in_flight.lock() else {
        return SentWith::Cut;
    };
    let Some(held) = publication.as_mut().filter(|held| held.request == request) else {
        return SentWith::Cut;
    };
    // Each try with its own result (Second's HOLD on #5863: never another
    // try's): the route's answer, or, fenced to "not running" as a cut
    // turn's lease is no longer current, where the services got to with
    // that very try (`services::send_state`, by its attempt id).
    use crate::services::SendState;
    let unavailable = crate::tools::unavailable();
    let tries: Vec<Try> = answers
        .into_iter()
        .map(|(attempt, content, came)| {
            let call = content.lock().ok().and_then(|mut content| {
                content.redact_if_old();
                content.call.clone()
            });
            let own = came.clone().filter(|told| *told != unavailable);
            let (told, got) = match (own, crate::services::send_state(attempt), came) {
                (Some(told), _, _) => (told, Got::Told),
                (None, Some(SendState::Told(told)), _) => (told, Got::Told),
                (None, Some(SendState::Asked), _) => (unavailable.clone(), Got::Asked),
                (None, None, None) => (unavailable.clone(), Got::Unknown),
                // Answered "not running" before the services had it.
                (None, None, Some(told)) => (told, Got::Told),
            };
            let told = if call.is_none() {
                send_outcome_only(&told)
            } else {
                told
            };
            Try {
                attempt,
                call,
                told,
                got,
            }
        })
        .collect();
    let redacted = tries.iter().any(|tried| tried.call.is_none());
    // A saved draft is a success too: its repeat is refused as a sent
    // write's is (Reviewer-two's HOLD on #5982 at `447e218c55`).
    let confirmed = tries
        .iter()
        .any(|tried| tried.got == Got::Told && crate::services::went(&tried.told));
    let only_saved = !tries
        .iter()
        .any(|tried| tried.got == Got::Told && tried.told["sent"] == true);
    let asked = tries.iter().any(|tried| tried.got == Got::Asked);
    let unknown = tries.iter().any(|tried| tried.got == Got::Unknown);
    let note = if tries
        .iter()
        .any(|tried| tried.got == Got::Told && crate::services::went(&tried.told))
    {
        Some(match (redacted, only_saved) {
            (true, true) => SAVED_REDACTED_NOTE,
            (true, false) => SENT_REDACTED_NOTE,
            (false, _) => SENT_WRITE_NOTE,
        })
    } else if asked {
        Some(if redacted {
            SEND_NOT_KNOWN_NOTE
        } else {
            SENT_UNKNOWN_NOTE
        })
    } else if unknown {
        Some(SEND_NOT_KNOWN_NOTE)
    } else if redacted {
        Some(SEND_REDACTED_REFUSED_NOTE)
    } else {
        None
    };
    eprintln!(
        "lamp-voice second: request {request}: request {origin}'s {} send tr{} began before a newer line cut its answer; {} go with its words",
        tries.len(),
        if tries.len() == 1 { "y" } else { "ies" },
        match note {
            Some(SENT_WRITE_NOTE) => "the sent one and each try's own result",
            Some(SENT_REDACTED_NOTE) => "only confirmation of the earlier send",
            Some(SAVED_REDACTED_NOTE) => "only confirmation of the earlier saved draft",
            Some(SEND_REDACTED_REFUSED_NOTE) => "only the earlier refusal",
            Some(SENT_UNKNOWN_NOTE) => "a send whose result is not known",
            Some(_) => "a send not known to have gone",
            None => "their results, none sent,",
        }
    );
    let instead = if confirmed || asked && !redacted {
        Some(ALREADY_SENT)
    } else if asked || unknown {
        Some(SEND_NOT_KNOWN)
    } else {
        None
    };
    if let Ok(mut sent_in) = shared.write_sent_in.lock() {
        *sent_in = Some((request, origin, instead));
    }
    // Every try with its own result, so each call id meets its answer
    // (Second's repro on #5863); once only: already carried when every try's
    // attempt was, and its call id is still in the rounds. The call id
    // alone may be a finished round's other call's, a clock's `call_0`
    // before a send's `call_0` (the P3 on #5863).
    let visible: Vec<_> = tries
        .iter()
        .filter_map(|tried| tried.call.as_ref().map(|call| (tried, call)))
        .collect();
    let carried = shared.carried_attempts.lock().is_ok_and(|attempts| {
        visible.iter().all(|(tried, call)| {
            attempts.contains(&tried.attempt)
                && held
                    .rounds
                    .iter()
                    .any(|message| message.tool_call_id.as_deref() == Some(call.id.as_str()))
        })
    });
    if !carried {
        if let Ok(mut attempts) = shared.carried_attempts.lock() {
            for (tried, _) in &visible {
                if !attempts.contains(&tried.attempt) {
                    if attempts.len() >= crate::services::RECEIPTS_KEPT {
                        attempts.pop_front();
                    }
                    attempts.push_back(tried.attempt);
                }
            }
        }
        let calls: Vec<net::ToolCall> = visible.iter().map(|(_, call)| (*call).clone()).collect();
        held.rounds.push(Message::assistant_calls(None, &calls));
        held.rounds.extend(
            visible
                .iter()
                .map(|(tried, call)| Message::tool(call.id.clone(), tried.told.to_string())),
        );
    }
    SentWith::Told(note)
}

/// One send try as [`sent_with_words`] carries it: its call, its own
/// result, and how far it is known to have got.
struct Try {
    attempt: u64,
    call: Option<net::ToolCall>,
    told: Value,
    got: Got,
}

/// How far a send try is known to have got.
#[derive(PartialEq)]
enum Got {
    /// Its result is known: the service's answer, or its refusal.
    Told,
    /// Past the gate with no answer: it may have gone.
    Asked,
    /// No answer within the bound, and the services hold nothing of it.
    Unknown,
}

/// `request`'s turn over: a send given to it ([`sent_with_words`]) is done
/// with, its record dropped, and a later turn may write again (#5853).
/// Whether the lamp waits now on a person's answer that this line may be:
/// a task read back for its yes, a write's read-back, a skill's say-back, a
/// held forget or a held rename. Such a line is the lamp's to read as the
/// answer it is, never an app's trigger (#7736).
fn lamp_awaits_an_answer(shared: &Shared, request: u64) -> bool {
    let now = Instant::now();
    crate::agent_tasks::awaits_yes(now)
        || crate::services::awaits_an_answer()
        || crate::skill_write_yes::answer_awaited(request, now)
        || shared
            .held_forget
            .lock()
            .ok()
            .is_some_and(|held| held.held.is_some())
        || shared
            .held_rename
            .lock()
            .ok()
            .is_some_and(|held| held.is_held())
}

fn sent_given_over(shared: &Shared, request: u64) {
    let given = shared
        .write_sent_in
        .lock()
        .ok()
        .and_then(|mut sent_in| sent_in.take_if(|(of, _, _)| *of == request));
    if let Some((_, origin, _)) = given {
        drop_sent_write(shared, Some(origin));
    }
}

/// What `request`'s `name` call is told instead of running, when it is a
/// `service_write` in a turn answering words whose write was sent
/// ([`sent_with_words`]).
fn sent_already(shared: &Shared, request: u64, name: &str) -> Option<Value> {
    if name != crate::services::WRITE {
        return None;
    }
    let instead = shared.write_sent_in.lock().ok().and_then(|sent_in| {
        sent_in
            .filter(|(of, _, _)| *of == request)
            .and_then(|(_, _, instead)| instead)
    })?;
    Some(serde_json::json!({ "error": instead }))
}

/// Admission invalidates retained tool content even across copied handles,
/// late registration and completion. Accounting and human words remain.
fn forget_carried_context(shared: &Shared) {
    let Ok(mut in_flight) = shared.in_flight.lock() else {
        return;
    };
    // Every earlier display payload belongs to the previous context. This
    // also invalidates handles no longer present in the bounded ledger.
    let _ = shared
        .send_content_epoch
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |epoch| {
            Some(epoch.saturating_add(1))
        });
    let epoch = shared.send_content_epoch.load(Ordering::Acquire);
    if let Some(carried) = in_flight.as_mut() {
        carried.rounds.clear();
        carried.rounds_epoch = epoch;
    }
    // Receipt publication is invalidated by the epoch immediately. Scrub
    // each bounded payload at registration, completion or recovery rather
    // than waiting for every receipt lock and deallocation on this path.
}

/// Drop this request's rounds again after the forget returns. Admission has
/// already invalidated old producers; this keeps the completed forget batch
/// out of the resumed context without advancing the epoch a second time.
fn drop_carried_rounds(shared: &Shared, request: u64) {
    if let Ok(mut in_flight) = shared.in_flight.lock()
        && let Some(carried) = in_flight
            .as_mut()
            .filter(|carried| carried.request == request)
    {
        carried.rounds.clear();
    }
}

/// What a cut answer's finished rounds carried into a held line did
/// ([`carried_done`]).
#[derive(Debug, Default, PartialEq)]
#[cfg(test)]
struct CarriedDone {
    /// A call other than a `recall` ran and was not refused.
    kept: bool,
    /// One of those was a `remember`.
    remembered: bool,
    /// One of those was not a `remember`.
    other: bool,
}

/// [`CarriedDone`] of `messages`: each call matched to its tool result by
/// its id among its own round's results, judged as the call loop judges
/// its own (a result neither `remembered:false` nor an error did
/// something). A call with no result did nothing (C135).
#[cfg(test)]
fn carried_done(messages: &[Message]) -> CarriedDone {
    let mut done = CarriedDone::default();
    for (at, asked) in messages.iter().enumerate() {
        // A call's result is among the tool messages after its own
        // assistant message, up to the next one: ids repeat across rounds
        // (`call_0` made for each round's first call with none, Gemini's
        // `function-call-1` per response), Jarvis's P2 on #6570.
        let results = messages[at + 1..]
            .iter()
            .take_while(|message| message.role != "assistant")
            .filter(|message| message.role == "tool");
        for call in &asked.tool_calls {
            let (Some(id), Some(name)) = (call["id"].as_str(), call["function"]["name"].as_str())
            else {
                continue;
            };
            let Some(told) = results
                .clone()
                .find(|message| message.tool_call_id.as_deref() == Some(id))
                .and_then(Message::words)
                .and_then(|told| serde_json::from_str::<Value>(told).ok())
            else {
                continue;
            };
            let did = told["remembered"] != false && told.get("error").is_none();
            if did && name != crate::remember::RECALL {
                done.kept = true;
                done.remembered |= name == crate::remember::REMEMBER;
                done.other |= name != crate::remember::REMEMBER;
            }
        }
    }
    done
}

/// The finished rounds carried in with `request`'s words: a held line's,
/// answering words cut short (#5026). None for words of its own.
fn carried_rounds(shared: &Shared, request: u64) -> Vec<Message> {
    shared
        .in_flight
        .lock()
        .ok()
        .and_then(|in_flight| {
            in_flight
                .as_ref()
                .filter(|carried| carried.request == request)
                .map(|carried| carried.rounds.clone())
        })
        .unwrap_or_default()
}

fn put_in_flight(shared: &Shared, mut carried: Carried) {
    if let Ok(mut asked) = shared.asked_last.lock() {
        *asked = Some(asked.map_or(carried.request, |last| last.max(carried.request)));
    }
    if let Ok(mut in_flight) = shared.in_flight.lock() {
        let epoch = shared.send_content_epoch.load(Ordering::Acquire);
        if carried.rounds_epoch != epoch || epoch == u64::MAX {
            carried.rounds.clear();
        }
        carried.rounds_epoch = epoch;
        *in_flight = Some(carried);
    }
}

/// The line still holds its words after its join's wait: no newer line's
/// cut took them. Once one has, the line stops, as a cut line's task does,
/// and the newer line has the words.
fn still_holding(shared: &Shared, request: u64) -> bool {
    shared.in_flight.lock().ok().is_some_and(|in_flight| {
        in_flight
            .as_ref()
            .is_some_and(|held| held.request == request)
    })
}

/// Whether `request`'s line is asked after its join: with `joining`, only
/// while it still holds its words ([`still_holding`]). Then the pieces
/// joined into it (`parts`, but its own) had none of their answers heard,
/// and with [`Engine::unsaying_joined`] those answers leave the thread,
/// newest first so the oldest question leads the joined line's words
/// there. Checked and unsaid under the lock a newer line's cut takes the
/// words with, so a line whose chain is taken unsays nothing: its cut
/// exchanges stay, and the person's question is not lost (El's P2 on
/// #3129, #2145's P2). A lost join ends the old line.
fn asked_unsaying(
    shared: &Shared,
    (request, joining): (u64, bool),
    parts: &[Part],
) -> Result<(), crate::barge_in::LostJoin> {
    let Ok(in_flight) = shared.in_flight.lock() else {
        return crate::barge_in::check_join(request, joining, None);
    };
    crate::barge_in::check_join(
        request,
        joining,
        in_flight.as_ref().map(|held| held.request),
    )?;
    let Some(unsay) = shared.unsay_joined.as_ref() else {
        return Ok(());
    };
    let unsaid: Vec<u64> = parts
        .iter()
        .rev()
        .map(|part| part.request)
        .filter(|piece| *piece != request)
        .collect();
    if unsaid.is_empty() {
        return Ok(());
    }
    for piece in &unsaid {
        unsay(*piece);
    }
    drop(in_flight);
    eprintln!(
        "lamp-voice second: request {request}: {} lines joined into it had none of their answers played; those answers are not kept as the lamp's words (LAMP_JOIN_CUT_WORDS)",
        unsaid.len()
    );
    Ok(())
}

/// `request`'s own words in a chain: two lines when its words
/// began with the line before it.
fn own_part(request: u64, text: &str, marks: &Marks) -> Part {
    Part {
        request,
        text: text.to_owned(),
        at: marks.began.unwrap_or_else(Instant::now),
        lines: 1 + u16::from(marks.folded),
    }
}

/// What a line let out holds while its join waits for a print
/// ([`holding_while_joining`]): after `carried`'s chain, with that link to
/// be judged at a newer line's verdict, when it began within
/// [`JOIN_WITHIN`] of that chain's end and the words are that line's own;
/// else its own words alone.
fn waiting_chain(request: u64, marks: &Marks, carried: &Carried, own: Part) -> Carried {
    let linked = carried.said_by == carried.request
        && marks
            .after_end
            .is_some_and(|(of, gap)| of == carried.request && gap <= JOIN_WITHIN);
    if !linked {
        return Carried {
            earlier: carried.earlier.clone(),
            ..Carried::own(request, own.text, own.at, request)
        };
    }
    let mut chain = carried.clone();
    chain.unchecked.push((carried.request, request));
    chain.parts.push(own);
    Carried {
        request,
        at: Instant::now(),
        said_by: request,
        // New words, so a write of their own ([`WriteOwner`]), and a
        // question of their own to search for.
        memory_write_owner: WriteOwner::default(),
        rounds: Vec::new(),
        rounds_epoch: 0,
        ..chain
    }
}

/// `carried`'s chain judged for `request`, let out or held (`let_out`),
/// by `bound` (one wait for the verdict and the whole chain, a print still
/// to come waited for until then): its links no verdict judged, and every
/// older piece against `against`, the line the whole chain must be one
/// person's with, each pair once; `known`, the pair the verdict judged
/// already. While no pair says two people, all of it is kept. Once one
/// does, only the pieces one face seen speaking both or one voice shows to
/// be `against`'s speaker's are kept, never one that passed only on no sign
/// of a second person (a reviewer's P2 on the chain, 22 Oct, and
/// reviewer-three's: X seen saying the first piece, nobody the short
/// middle one, Y the last; the middle one is not Y's for want of a sign).
/// The journal says how many pieces go. Without a judge, as it came.
async fn settled(
    same: Option<&SameSpeaker>,
    request: u64,
    mut carried: Carried,
    (let_out, against, bound): (bool, u64, tokio::time::Instant),
    known: Option<((u64, u64), Joined)>,
) -> Carried {
    let Some(same) = same else {
        return carried;
    };
    let mut pairs = std::mem::take(&mut carried.unchecked);
    pairs.extend(
        carried
            .parts
            .iter()
            .map(|part| (part.request, against))
            .filter(|(earlier, against)| earlier < against),
    );
    pairs.sort_unstable();
    pairs.dedup();
    let mut said: Vec<((u64, u64), Joined)> = known.into_iter().collect();
    for pair in pairs {
        if said.iter().all(|(judged, _)| *judged != pair) {
            said.push((pair, said_by_one(same, pair, bound).await));
        }
    }
    let refused = said.iter().find_map(|((earlier, later), joined)| {
        link_holds(joined, let_out)
            .err()
            .map(|why| (*earlier, *later, why))
    });
    let Some((earlier, later, why)) = refused else {
        return carried;
    };
    let before = carried.parts.len();
    carried.parts.retain(|part| {
        part.request == against
            || said.iter().any(|(pair, joined)| {
                *pair == (part.request, against) && matches!(joined, Joined::Same(_))
            })
    });
    eprintln!(
        "lamp-voice second: request {request}: the chain cut short has two people in it, requests {earlier} and {later}: {why}; of its pieces only those one face or voice shows the same speaker said are kept, {} let go (LAMP_JOIN_CUT_WORDS)",
        before - carried.parts.len()
    );
    carried
}

/// What `same` says of whether one person said `before` and `request`, a
/// voice print still to come waited for until `bound`, then what is known
/// without it ([`Joined::Coming`]): for a join ([`joined_with_cut`]), a
/// chain's later-judged links ([`settled`]) and the lamp's name
/// ([`said_by_the_name`]).
async fn said_by_one(
    same: &SameSpeaker,
    (before, request): (u64, u64),
    bound: tokio::time::Instant,
) -> Joined {
    loop {
        match same(before, request) {
            Joined::Coming(without) if tokio::time::Instant::now() >= bound => {
                break match *without {
                    Joined::Not(why) => Joined::Not(format!(
                        "a voice print did not come in {} ms; {why}",
                        JOIN_WAIT.as_millis()
                    )),
                    without => without,
                };
            }
            Joined::Coming(_) => tokio::time::sleep(JOIN_POLL).await,
            said => break said,
        }
    }
}

/// Whether `joined` shows one person said both pieces of a link: no sign
/// of a second person only for a line let out.
fn link_holds(joined: &Joined, let_out: bool) -> Result<(), String> {
    match joined {
        Joined::Same(_) => Ok(()),
        Joined::NoSecond(_) if let_out => Ok(()),
        Joined::NoSecond(why) => Err(format!("{why}, but this line was held")),
        Joined::Not(why) => Err(why.clone()),
        Joined::Coming(_) => Err("a voice print still to come".to_owned()),
    }
}

/// Words cut short just before spoken line `request`, not joined to it
/// ([`Shared::split_before`], #7976): their parts, oldest first, with any
/// told the line they came from in turn, and how long after their end the
/// line began.
#[derive(Clone)]
struct SplitBefore {
    request: u64,
    parts: Vec<Part>,
    gap: Duration,
}

/// The note for spoken line `request` of the words `carried` it cut short
/// and was not joined to, when they were that line's own and the line just
/// before it, `request` begun within [`JOIN_WITHIN`] of their end, and they
/// were more than the lamp's name: a split line, whose first part is not
/// in the model's words (#7976). Told beside its words in its first chat
/// round, so the model judges whether they are one ask whatever it calls
/// first. A chain counts: when the cut line was itself told words cut
/// short just before it, those come first, oldest first, each link within
/// the join's window and the whole within [`CHAIN_MOST_FOR`]. Only when
/// nothing told the two lines apart: words a voice print or two speaking
/// faces showed another person's ([`Shared::cut_told_apart`]) are never
/// told; nor are words whose line already ran a call, or any told it
/// before them: that line acted on them, and telling them as not answered
/// would do it twice (Twelve's P2 on #7990). Anything else, or the switch
/// off, tells none and keeps none.
fn keep_split_before(
    shared: &Shared,
    request: u64,
    marks: &Marks,
    carried: Option<&Carried>,
) -> Option<String> {
    let apart = shared
        .cut_told_apart
        .lock()
        .ok()
        .and_then(|mut apart| apart.take());
    let Ok(mut kept) = shared.split_before.lock() else {
        return None;
    };
    let before = kept.take();
    let now = (shared.clock)();
    let split = carried
        .filter(|carried| carried.said_by == carried.request)
        .filter(|carried| apart != Some((carried.request, request)))
        .filter(|carried| !ran_a_call(&carried.rounds))
        .filter(|_| crate::make_no_asks::on())
        .and_then(|carried| {
            let (_, gap) = marks.after_end.filter(|(of, _)| *of == carried.request)?;
            let parts = split_parts(before, carried, now);
            let words = words_of(&parts);
            (gap <= JOIN_WITHIN
                && words.chars().any(char::is_alphanumeric)
                && !name_alone(&words)
                && !crate::attention::only_the_name(&words))
            .then_some(SplitBefore {
                request,
                parts,
                gap,
            })
        });
    kept.clone_from(&split);
    drop(kept);
    let split = split?;
    let said: Vec<&str> = split
        .parts
        .iter()
        .map(|part| part.text.trim())
        .filter(|text| !text.is_empty())
        .collect();
    eprintln!(
        "lamp-voice second: request {request}: told the words cut short just before it, not joined to it ({} line(s), {} words; it began {} ms after them): the model judges whether they are one ask (#7976)",
        said.len(),
        said.iter()
            .map(|text| text.split_whitespace().count())
            .sum::<usize>(),
        split.gap.as_millis()
    );
    Some(crate::make_no_asks::split_note(&said, split.gap))
}

/// The parts a split line is told ([`keep_split_before`]): those the cut
/// line `carried` was itself told, when `before` is that line's own and
/// each began within [`CHAIN_MOST_FOR`] of `now`, then `carried`'s own,
/// oldest first.
fn split_parts(before: Option<SplitBefore>, carried: &Carried, now: Instant) -> Vec<Part> {
    let mut parts: Vec<Part> = before
        .filter(|before| before.request == carried.request)
        .map(|before| before.parts)
        .unwrap_or_default();
    parts.retain(|part| now.saturating_duration_since(part.at) <= CHAIN_MOST_FOR);
    parts.extend(carried.parts.iter().cloned());
    parts
}

/// Whether finished chat rounds kept with a line's words ([`Carried::rounds`])
/// ran a call: a call's result among them.
fn ran_a_call(rounds: &[Message]) -> bool {
    rounds.iter().any(|message| message.role == "tool")
}

/// `text`, the words of `request`, let out or held (`let_out`), and
/// `carried`, the words of the line it cut short, none of whose answer was
/// heard, with the chain cut short before that line: all asked as one line
/// when one person said each link ([`Engine::joining_cut_words`]), or, for
/// a line let out, when nothing shows a second person ([`Joined::NoSecond`]);
/// each line begun within [`JOIN_WITHIN`] of the one before's end, and the
/// carried words that line's own. A print still to come is waited for up to
/// [`JOIN_WAIT`]. A link of the chain no verdict judged that fails breaks it
/// there, the pieces before it let go; past [`CHAIN_MOST_WORDS`] or
/// [`CHAIN_MOST_FOR`] the oldest pieces are let go too. Otherwise both as
/// they came, and the journal says why, in counts. The words asked, the
/// words let go if not joined, and the parts to keep in flight.
async fn joined_with_cut(
    shared: &Shared,
    (request, let_out, bound): (u64, bool, tokio::time::Instant),
    marks: &Marks,
    carried: Carried,
    text: String,
) -> (String, Option<Carried>, Vec<Part>) {
    let own = own_part(request, &text, marks);
    let Some(same) = shared.same_speaker.as_ref() else {
        return (text, Some(carried), vec![own]);
    };
    let not_joined = |why: &str| {
        eprintln!(
            "lamp-voice second: request {request}: not joined with request {}'s words, cut short by it: {why} (LAMP_JOIN_CUT_WORDS)",
            carried.request
        );
    };
    // Words carried through a held line are another line's: whose they are
    // is not what the held line's voice or face tells (the review of #2620).
    if carried.said_by != carried.request {
        not_joined(&format!(
            "its words were said in request {}, answered in a held line's place",
            carried.said_by
        ));
        return (text, Some(carried), vec![own]);
    }
    let Some((_, gap)) = marks.after_end.filter(|(of, _)| *of == carried.request) else {
        not_joined("its words began this line already, or it was not the line before");
        return (text, Some(carried), vec![own]);
    };
    if gap > JOIN_WITHIN {
        not_joined(&format!(
            "begun {} ms after its end, past {} ms",
            gap.as_millis(),
            JOIN_WITHIN.as_millis()
        ));
        return (text, Some(carried), vec![own]);
    }
    let said = said_by_one(same, (carried.request, request), bound).await;
    if said.told_apart()
        && let Ok(mut apart) = shared.cut_told_apart.lock()
    {
        *apart = Some((carried.request, request));
    }
    let verdict = said.clone();
    let why = match said {
        Joined::Same(why) => Ok(why.to_owned()),
        Joined::NoSecond(why) if let_out => Ok(why),
        Joined::NoSecond(why) => Err(format!(
            "{why}, but this line was held: a held line's words are joined only by the voices or one face"
        )),
        Joined::Not(why) => Err(why),
        Joined::Coming(_) => Err("a voice print still to come past the wait".to_owned()),
    };
    let why = match why {
        Ok(why) => why,
        Err(why) => {
            not_joined(&why);
            return (text, Some(carried), vec![own]);
        }
    };
    // The chain's links no verdict judged: one that fails breaks it there.
    let mut parts = settled(
        Some(same),
        request,
        carried.clone(),
        (let_out, request, bound),
        Some(((carried.request, request), verdict)),
    )
    .await
    .parts;
    parts.push(own);
    // At most so many words, and so long since its oldest piece.
    let now = (shared.clock)();
    let mut dropped = 0;
    while parts.len() > 1
        && (words_of(&parts).split_whitespace().count() > CHAIN_MOST_WORDS
            || now.saturating_duration_since(parts[0].at) > CHAIN_MOST_FOR)
    {
        parts.remove(0);
        dropped += 1;
    }
    let lines: u16 = parts.iter().map(|part| part.lines).sum();
    eprintln!(
        "lamp-voice second: request {request} goes on from request {}'s words, cut short {} ms before it began: {why}; {lines} lines are asked as one{} (LAMP_JOIN_CUT_WORDS)",
        carried.request,
        gap.as_millis(),
        if dropped > 0 {
            format!(
                ", its {dropped} oldest pieces let go past {CHAIN_MOST_WORDS} words or {} s",
                CHAIN_MOST_FOR.as_secs()
            )
        } else {
            String::new()
        }
    );
    (words_of(&parts), None, parts)
}

/// Words cut short and answered in held line `request`'s place, not joined
/// (#1712's carry): they are carried only while none of their answer was
/// heard, so any of it the thread kept was never played. With
/// [`Engine::unsaying_joined`] (`LAMP_JOIN_CUT_WORDS`) those answers leave
/// the thread as a joined line's do, newest first so the oldest question
/// leads: the request that last answered them (a held line's, when carried
/// through one) and each piece's own (reviewer-three's P3 on #3129: else
/// "Twenty past eight in…" stays the lamp's words and London is asked again
/// after it).
fn unsay_carried(shared: &Shared, request: u64, carried: &Carried) {
    if let Some(unsaid) = unsay_pieces(shared, request, carried) {
        eprintln!(
            "lamp-voice second: request {request}: the words answered in its place had none of their answers played; those answers are not kept as the lamp's words ({unsaid} requests, LAMP_JOIN_CUT_WORDS)"
        );
    }
}

/// Unsays `carried`'s pieces other than `request`, newest first: none of
/// their answers was played ([`Engine::unsaying_joined`]). How many, or
/// none without the unsaying.
fn unsay_pieces(shared: &Shared, request: u64, carried: &Carried) -> Option<usize> {
    let unsay = shared.unsay_joined.as_ref()?;
    let mut unsaid: Vec<u64> = carried
        .parts
        .iter()
        .map(|part| part.request)
        .chain([carried.request])
        .filter(|piece| *piece != request)
        .collect();
    unsaid.sort_unstable_by(|a, b| b.cmp(a));
    unsaid.dedup();
    for piece in &unsaid {
        unsay(*piece);
    }
    Some(unsaid.len())
}

/// Opens a listener for the next line under privacy `generation` and keeps
/// it, in place of any kept before, at most [`KEPT_FOR`]: a lamp nobody
/// talks to keeps nothing open ([`Engine::keeping_a_listener_ready`]).
fn keep_a_listener(shared: &Arc<Shared>, generation: u64) {
    let number = shared.spares.fetch_add(1, Ordering::Relaxed) + 1;
    if let Ok(mut spare) = shared.spare.lock()
        && let Some(old) = spare.replace(Kept {
            number,
            generation,
            opening: tokio::spawn(shared.services.listen()),
        })
    {
        old.opening.abort();
    }
    let expiring = Arc::downgrade(shared);
    tokio::spawn(async move {
        tokio::time::sleep(KEPT_FOR).await;
        if let Some(shared) = expiring.upgrade()
            && let Ok(mut spare) = shared.spare.lock()
            && spare.as_ref().is_some_and(|kept| kept.number == number)
            && let Some(kept) = spare.take()
        {
            kept.opening.abort();
        }
    });
}

/// A listener opening, or open, for the next line
/// ([`Engine::keeping_a_listener_ready`]): which one it is, the privacy
/// generation it was opened under, and its connection.
struct Kept {
    number: u64,
    generation: u64,
    opening: JoinHandle<net::Result<Box<dyn Listener>>>,
}

/// Where the worker reads [`Engine::journaling_short_lines`]: `on`, and
/// nothing else.
pub const SHORT_LINE_TEXT_ENVIRONMENT: &str = "LAMP_SHORT_LINE_TEXT";

/// Where the worker reads whether, right after a start, a line's room not
/// yet known only for want of history is taken as quiet for a join when the
/// ears show it is ([`worker::Heeding::showing_the_first_seconds_quiet`]):
/// `on`, and nothing else.
pub const FIRST_SECONDS_QUIET_ENVIRONMENT: &str = "LAMP_FIRST_SECONDS_QUIET";

/// Round 1 of a spoken turn's chat begun on the line's early words
/// (`LAMP_SECOND_PREPARED`, #1712, the first builder at 17:02: the route's
/// first word came about 3.4 s after a line, Live's 2.4 s). Its events are
/// kept as they come; nothing is said and no tool runs. When the line's
/// words are final it is kept if they are its words and nothing else asked
/// differs ([`Prepared::misfit`]), and dropped otherwise, or at once when
/// the person goes on. Neither the rule nor a tool runs early: both change
/// what the lamp knows or does.
struct Prepared {
    words: String,
    exact_user_text: bool,
    /// The notes beside the words known when it began (a cut-in's, and
    /// memory's for those words).
    notes: Vec<String>,
    /// What memory told for its words ([`Engine::remembering`]), asked as it
    /// began, so the final words, when they are its own, aren't asked again
    /// and its round still stands (Fourth's P2 on #2229).
    remembered: Option<String>,
    messages: Vec<Message>,
    events: mpsc::UnboundedReceiver<net::Result<ChatEvent>>,
    wire: Option<stage_clocks::Wire>,
    at: Instant,
    task: Option<JoinHandle<()>>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl Prepared {
    /// The chat asked on `words`, as round 1 would be asked: the turn's
    /// system message and history, the `notes` known so far, then the
    /// words.
    fn begin(
        shared: &Shared,
        scope: Option<&crate::memory_scope::ScopeLease>,
        words: String,
        notes: &[String],
        remembered: Option<String>,
        exact_user_text: bool,
    ) -> Self {
        // The memory's note before the cut-in's, as round 1 tells them.
        let notes: Vec<String> = remembered.iter().chain(notes).cloned().collect();
        let mut messages = told(shared, scope).messages();
        messages.extend(notes.iter().cloned().map(Message::system));
        messages.push(Message::user(words.clone()));
        let wire = shared.measure_stages.then(stage_clocks::Wire::default);
        let mut chat =
            stage_clocks::Wire::observing(wire.as_ref(), chat_for(shared, scope, messages.clone()));
        let (kept, events) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            while let Some(event) = chat.next().await {
                if kept.send(event).is_err() {
                    break;
                }
            }
        });
        Self {
            words,
            exact_user_text,
            notes,
            remembered,
            messages,
            events,
            wire,
            at: Instant::now(),
            task: Some(task),
        }
    }

    /// The same rule selects both speculative memory and the resulting chat.
    /// Words begun on an interim guess (pause or End) must be the final words
    /// in the same case, as a correction like "US" to "us" asks other things of
    /// memory; only punctuation and spacing may differ (#9658, 12 Dec: an exact
    /// match dropped a chat on "What time is it" for "What time is it?").
    fn matches_words(&self, final_text: &str) -> bool {
        if self.exact_user_text {
            cased_words(&self.words) == cased_words(final_text)
        } else {
            plain_words(&self.words) == plain_words(final_text)
        }
    }

    /// Why it can't stand for round 1 asked with `messages`: `base`, its
    /// system message and history; `notes` beside the words, then `said`.
    /// `None` when it can: the same words (as letters, digits and spaces,
    /// whatever the case), the same conversation, and the notes it was
    /// begun with, but for the name note on words that name the lamp,
    /// which tells nothing new.
    fn misfit(&self, base: &[Message], notes: &[String], said: &str) -> Option<&'static str> {
        let asked = &self.messages[..self.messages.len().saturating_sub(1)];
        let asked = asked.get(..asked.len().saturating_sub(self.notes.len()));
        let named = !self.exact_user_text && crate::attention::called_by_name_on(said, true);
        let told = notes.iter().filter(|note| {
            !(named && [crate::called::NOTE, crate::called::NOTE_HEARD_AS].contains(&note.as_str()))
        });
        if !self.matches_words(said) {
            Some("the final words are not the early ones")
        } else if asked != Some(base) {
            Some("the conversation changed")
        } else if !told.eq(self.notes.iter()) {
            Some("a note goes beside the words")
        } else {
            None
        }
    }

    /// Its events, those kept and those still to come, as round 1's.
    fn into_events(mut self) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
        let events = std::mem::replace(&mut self.events, mpsc::unbounded_channel().1);
        // The task goes with the stream: dropping it stops the chat.
        let task = AbortOnDrop(self.task.take());
        futures_util::stream::unfold((events, task), |(mut events, task)| async move {
            events.recv().await.map(|event| (event, (events, task)))
        })
        .boxed()
    }
}

/// A task stopped when this is dropped.
struct AbortOnDrop(Option<JoinHandle<()>>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

/// `words` as letters, digits and single spaces, lower case: what the early
/// and the final words are compared as.
/// How many of `heard`'s words are among `other`'s, each word as its letters
/// and digits in lower case ("It's" is "its"), so the count is never more
/// than the line's own words.
fn shared_words(heard: &str, other: &str) -> usize {
    let others: std::collections::HashSet<String> =
        other.split_whitespace().map(word_key).collect();
    heard
        .split_whitespace()
        .map(word_key)
        .filter(|word| !word.is_empty() && others.contains(word))
        .count()
}

/// A word as [`shared_words`] matches it: its letters and digits, lower case.
fn word_key(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The journal's count, never the words, of how many of a line's words were
/// in the line it cut short and in the lamp's latest answer so far (#1712,
/// the first builder at 03:48: on lamp-4ace one line said once became two
/// requests of 6 words each, the second begun with nothing played; the same
/// words again read as a replay, the lamp's own as an echo).
fn tell_whose_words(shared: &Shared, request: u64, heard: &str) {
    let cut = shared
        .cut
        .lock()
        .ok()
        .and_then(|cut| {
            cut.as_ref()
                .map(|carried| (carried.request, carried.text()))
        })
        .filter(|(of, _)| *of < request);
    let said = shared
        .lamp_said
        .lock()
        .ok()
        .map(|said| said.clone())
        .filter(|(of, said)| *of != 0 && *of < request && !said.trim().is_empty());
    if let Some(line) = whose_words(request, heard, cut, said) {
        eprintln!("{line}");
    }
}

/// Conservative playback timing for name recovery and write authorization.
/// It never suppresses or edits a transcript.
const PLAYBACK_TAIL_US: u64 = 1_500_000;

fn near_playback(began_us: u64, until_us: u64) -> bool {
    began_us != 0 && until_us != 0 && began_us <= until_us.saturating_add(PLAYBACK_TAIL_US)
}

/// The journal's line for [`tell_whose_words`]: `request`'s words counted
/// against the line it cut short (`cut`) and the lamp's answer so far
/// (`said`), each with its request, counts only. None with no words, or
/// nothing to compare them with.
fn whose_words(
    request: u64,
    heard: &str,
    cut: Option<(u64, String)>,
    said: Option<(u64, String)>,
) -> Option<String> {
    let words = heard.split_whitespace().count();
    if words == 0 || cut.is_none() && said.is_none() {
        return None;
    }
    let cut = cut.map_or(String::new(), |(of, text)| {
        format!(
            ", {} in request {of}'s words it cut short",
            shared_words(heard, &text)
        )
    });
    let said = said.map_or(String::new(), |(of, text)| {
        format!(
            ", {} in the lamp's answer to request {of} so far",
            shared_words(heard, &text)
        )
    });
    Some(format!(
        "lamp-voice second: request {request}: of its {words} words{cut}{said}"
    ))
}

/// `words`' letters and digits, in their case, one space between words:
/// [`plain_words`] without the lower case.
fn cased_words(words: &str) -> String {
    words
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn plain_words(words: &str) -> String {
    words
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The words speech to text had on the way for a line said over the lamp's
/// answer (`over`) whose final words (`text`) came back empty: `interim`,
/// the last of them that had any. None for a line with final words, or one
/// begun in the clear (#4938).
fn words_on_the_way(text: &str, interim: Option<String>, over: bool) -> Option<String> {
    interim.filter(|words| over && text.trim().is_empty() && !words.trim().is_empty())
}

/// The words speech to text had on the way for a line in the clear whose
/// final words (`text`) came back empty, while a read-back awaits its
/// answer (`awaited`: a services write's, [`crate::services::answer_awaited`],
/// a skill's yes, [`crate::skill_write_yes::answer_awaited`], or an agent
/// task's, [`crate::agent_tasks::awaits_yes`], #7027): `line`,
/// the whole line's words on the way ([`add_line_words`]), only when all of
/// them are a plain yes or no ([`crate::services::plain_yes`],
/// [`crate::services::plain_no`]). None otherwise, so nothing changes with
/// no answer awaited (#6840), and other words anywhere in the line keep it
/// from being an answer (Heron's P2 on #6992).
/// The score lamp-name heard the lamp's name at, at the start of the line
/// `window` (from [`crate::attention::NAME_BEFORE_US`] before it began to
/// [`crate::attention::HEY_AT_THE_START_US`] after, the reach of "Hey Lamp"
/// at a line's start), when at least [`crate::called::LEAST_SCORE`]; none
/// for a line not begun clear of the lamp's own voice (`clear`), whose
/// hearing may be the lamp's own words, or with no hearings to read.
fn called_at_its_start(
    best: Option<&wordless_call::BestHeard>,
    window: (u64, u64),
    clear: bool,
) -> Option<f32> {
    let best = best.filter(|_| clear)?;
    best((window.0, window.0 + crate::attention::HEY_AT_THE_START_US))
        .filter(|score| *score >= crate::called::LEAST_SCORE)
}

fn answer_on_the_way(text: &str, line: Option<String>, awaited: bool) -> Option<String> {
    line.filter(|words| {
        awaited
            && text.trim().is_empty()
            && (crate::services::plain_yes(words) || crate::services::plain_no(words))
    })
}

/// Adds one result's `words` to the line's (`line`), in order. A result
/// whose words begin with all of the last one's (an interim growing, or its
/// final) stands in its place, so a segment is kept once; any other result
/// is its own segment, added after. A revision that changes earlier words
/// is kept beside them: more words, never fewer, so never more of an answer
/// than was said (#6840, Heron's P2 on #6992).
fn add_line_words(line: &mut Vec<String>, words: &str) {
    if words.trim().is_empty() {
        return;
    }
    let grows = line.last().is_some_and(|last| {
        let last = plain_words(last);
        let words = plain_words(words);
        let last: Vec<&str> = last.split_whitespace().collect();
        let words: Vec<&str> = words.split_whitespace().collect();
        words.starts_with(&last)
    });
    if grows {
        line.pop();
    }
    line.push(words.to_owned());
}

/// The next of a listener's early words; never, once there are none.
/// The next result's words while the line is heard; pending once there are
/// none to come.
async fn next_said(said: &mut Option<mpsc::UnboundedReceiver<String>>) -> Option<String> {
    let Some(receiver) = said.as_mut() else {
        return std::future::pending().await;
    };
    match receiver.recv().await {
        Some(words) => Some(words),
        None => {
            *said = None;
            std::future::pending().await
        }
    }
}

async fn next_early(early: &mut Option<mpsc::UnboundedReceiver<net::Early>>) -> Option<net::Early> {
    let Some(receiver) = early.as_mut() else {
        return std::future::pending().await;
    };
    match receiver.recv().await {
        Some(said) => Some(said),
        None => {
            *early = None;
            std::future::pending().await
        }
    }
}

/// What a turn's chat is told ([`told_whole`]), with a dated follow-up's
/// section cut when it is withheld ([`cut_event`]).
fn told(shared: &Shared, scope: Option<&crate::memory_scope::ScopeLease>) -> Told {
    cut_event(shared, told_whole(shared, scope))
}

/// What a turn's chat is told, as the system gives it: for its admitted
/// scope when this route scopes context ([`Engine::with_memory_scope`]),
/// as before otherwise.
fn told_whole(shared: &Shared, scope: Option<&crate::memory_scope::ScopeLease>) -> Told {
    match (&shared.scoped_system, &shared.lease_system, scope) {
        (Some(system), _, Some(lease)) | (None, Some(system), Some(lease)) => system(lease),
        _ => (shared.system)(),
    }
}

/// `told` without the note's section for a dated follow-up that is
/// withheld now ([`Engine::asking_after_events`], `remember::event_withheld`):
/// before the person's first line decided it, and after a first line that
/// asked something (reviewer-two's P2 on #3059).
fn cut_event(shared: &Shared, told: Told) -> Told {
    match shared
        .event_withheld
        .as_ref()
        .and_then(|withheld| withheld())
    {
        Some(section) => told.without(&section),
        None => told,
    }
}

/// The scope [`told`] tells a turn in: its lease when this route scopes
/// context, none otherwise.
fn told_scope<'a>(
    shared: &Shared,
    scope: Option<&'a crate::memory_scope::ScopeLease>,
) -> Option<&'a crate::memory_scope::ScopeLease> {
    scope.filter(|_| shared.scoped_system.is_some())
}

/// The memory's note for the turn about to be told, waited for here, off
/// the worker's loop, at most what is left of its 300 ms from its ask
/// ([`NoteAhead::ready`]). Nothing without it.
async fn note_ready(shared: &Shared, scope: Option<&crate::memory_scope::ScopeLease>) {
    if let Some(ahead) = &shared.note_ahead {
        (ahead.ready)(told_scope(shared, scope).cloned()).await;
    }
}

/// What a turn's prepared chat is once `said` comes: begun on new early
/// words, kept on the same, dropped when the person went on.
fn prepared_on(
    shared: &Shared,
    (request, scope): (u64, Option<&crate::memory_scope::ScopeLease>),
    prepared: Option<Prepared>,
    said: net::Early,
    (notes, marks): (&[String], &Marks),
) -> Option<Prepared> {
    // Onboarding's sentence is never asked of the model, early or late.
    if marks.count_only.load(Ordering::Acquire) {
        return None;
    }
    // With `LAMP_PERSON_SCOPE_SEEN`, a person's line is not theirs until
    // their face is seen speaking it, which is read only at its end: no
    // memory, context or chat for them before that (Second's P2 on #3437).
    // The final words are asked as ever; a room's line may still prepare.
    if shared.scope_seen
        && scope
            .and_then(|lease| lease.scope())
            .is_some_and(|scope| scope.person().is_some())
    {
        return None;
    }
    let provisional = matches!(said, net::Early::PauseWords(_) | net::Early::EndWords(_));
    match said {
        net::Early::Words(words) | net::Early::PauseWords(words) | net::Early::EndWords(words) => {
            if prepared
                .as_ref()
                .is_some_and(|prepared| prepared.words == words)
            {
                return prepared;
            }
            drop(prepared);
            eprintln!(
                "lamp-voice second: request {request}: its chat is begun on the line's early words"
            );
            // Memory is asked here, on the early words, off the final
            // words' path; the final words reuse it when they are these.
            let remembered = shared
                .remembered
                .as_ref()
                .filter(|_| !held_by_gap(scope))
                .and_then(|note| note(request, &words, scope));
            // Give the quiet note before the cut-in, as in round one.
            // The cut-in's note as these words choose it (#7285).
            // The simple-call worker adds this fixed instruction on admission.
            // Its final note list must still match even for a tentative pause.
            let call = (provisional && shared.simple_call && shared.call_note.is_some())
                .then(|| worker::SIMPLE_NOTE.to_owned());
            let notes: Vec<String> = call
                .into_iter()
                .chain(crate::seen_yes::state_note(
                    shared.desk_noticing.as_deref(),
                    &words,
                ))
                .chain(
                    notes
                        .iter()
                        .map(|_| crate::cut_in_told::note(&words).to_owned()),
                )
                .collect();
            Some(Prepared::begin(
                shared,
                scope,
                words,
                &notes,
                remembered,
                provisional,
            ))
        }
        net::Early::Resumed => {
            if prepared.is_some() {
                eprintln!(
                    "lamp-voice second: request {request}: the chat begun on its early words is dropped: the person went on"
                );
            }
            None
        }
    }
}

/// Who asked the turn's chat, which sets what it may do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asker {
    /// A person spoke: the wait's sound and the down line may be heard, and
    /// a tool runs as heard.
    Spoken,
    /// The lamp wrote it (a hello, a "Sorry?", a skill's say), or a look
    /// with `looking`; with `search`, a skill's search's own turn
    /// (`ProviderInput::Written`'s `search`); with `quoted`, an add-on's
    /// line, asked with no functions and running none (#2530 part 2).
    Written {
        looking: bool,
        search: bool,
        quoted: bool,
    },
    /// A due reminder, said as the Live route says it: a note to say it, and
    /// no tool runs (`provider_worker::reminder_note`); `timer` for a timer
    /// alone, rung at the usage limit with its own line ([`limit_ring`]).
    Reminder { timer: bool },
}

/// A request's times for [`ProviderOutput::Stages`], from `from` (a spoken
/// request's line end as this route got it, a written one's start).
struct Times {
    from: Instant,
    stt_final_ready_us: Option<u64>,
    wire: Option<stage_clocks::Wire>,
    words: Option<u64>,
    cue: Option<u64>,
    chat: Option<u64>,
    audio: Option<u64>,
}

impl Times {
    fn new(from: Instant, measure: bool) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            from,
            stt_final_ready_us: None,
            wire: measure.then(stage_clocks::Wire::default),
            words: None,
            cue: None,
            chat: None,
            audio: None,
        }))
    }
}

/// Mark the stage `pick` chooses as reached now, if it was not yet.
fn reached(times: &Mutex<Times>, pick: impl FnOnce(&mut Times) -> &mut Option<u64>) {
    if let Ok(mut times) = times.lock() {
        let ms = u64::try_from(times.from.elapsed().as_millis()).unwrap_or(u64::MAX);
        pick(&mut times).get_or_insert(ms);
    }
}

impl Shared {
    /// The request's times, before its last event.
    async fn stages(&self, request: u64, times: &Mutex<Times>) -> bool {
        let Some(stages) = times.lock().ok().map(|times| ProviderOutput::Stages {
            request,
            words_ms: times.words,
            cue_ms: times.cue,
            chat_ms: times.chat,
            audio_ms: times.audio,
            provider_clocks: times
                .wire
                .as_ref()
                .and_then(stage_clocks::Wire::snapshot)
                .map(|mut wire| {
                    wire.stt_final_ready_us = times.stt_final_ready_us;
                    wire
                }),
        }) else {
            return true;
        };
        self.emit(stages).await
    }
}

impl Shared {
    /// A turn's tools line said ([`Engine::noting_turn_tools`]), and kept
    /// for a test that asked for it.
    fn turn_tools_said(&self, line: String) {
        #[cfg(test)]
        if let Some(journal) = &self.tools_journal {
            journal.lock().unwrap().push(line.clone());
        }
        eprintln!("{line}");
    }

    /// The end-of-request line for a make refused for the person's own
    /// words for its start said (#8469), and kept for a test that asked
    /// for it (#8451).
    fn their_ask_after_said(&self, line: String) {
        #[cfg(test)]
        if let Some(journal) = &self.their_ask_journal {
            journal.lock().unwrap().push(line.clone());
        }
        eprintln!("{line}");
    }
}

/// What a turn's journal line says of its tools
/// ([`Engine::noting_turn_tools`]): names and counts, never words.
#[derive(Default)]
struct TurnTools {
    /// Whether `remember` was given to any round's chat; `None` while no
    /// round has been asked, or from services that cannot say.
    remember_offered: Option<bool>,
    /// Each function called in any round, by name, and how many times.
    calls: std::collections::BTreeMap<String, usize>,
    /// The chat begun on the early words stood for round 1.
    prepared: bool,
    /// Whether the turn's words are kept for its exchange (#9211): with
    /// exchanges said and lamp-peek in monitor mode when it began.
    words: bool,
    /// Round 1's person's line as sent, kept with [`TurnTools::words`].
    sent: Option<lamp_msgs::ExchangeWords>,
    /// Each call in the order called, at most
    /// [`lamp_msgs::EXCHANGE_MOST_CALLS`]: its id, and the call as the
    /// exchange says it, its words only with [`TurnTools::words`].
    called: Vec<(String, lamp_msgs::ExchangeCall)>,
}

impl TurnTools {
    /// One round, asked on `messages` without `without` (or, `quoted`, with
    /// no function at all), and its `calls`. Without `services` (only the
    /// decision's names are wanted, #7267) what was offered is not asked.
    fn round(
        &mut self,
        services: Option<&dyn Services>,
        messages: &[Message],
        without: &[&str],
        calls: &[net::ToolCall],
        quoted: bool,
    ) {
        // A quoted line's round declares no function at all (#2530).
        let declared = if quoted {
            Some(false)
        } else {
            services.and_then(|services| {
                services.declares(messages, without, crate::remember::REMEMBER)
            })
        };
        if let Some(offered) = declared {
            self.remember_offered = Some(self.remember_offered.unwrap_or(false) || offered);
        }
        for call in calls {
            *self.calls.entry(function_name(&call.name)).or_default() += 1;
        }
        self.exchanged(messages, calls);
    }

    /// The exchange's part of a round (#9211): every call's name in the
    /// order called; with words kept, round 1's person's line, each call's
    /// arguments, and the results the round's messages give back for
    /// calls of earlier rounds.
    fn exchanged(&mut self, messages: &[Message], calls: &[net::ToolCall]) {
        if self.words {
            if self.sent.is_none() {
                self.sent = messages
                    .iter()
                    .rev()
                    .find(|message| message.role == "user")
                    .and_then(Message::words)
                    .map(lamp_msgs::ExchangeWords::of);
            }
            for message in messages.iter().filter(|message| message.role == "tool") {
                let Some(id) = message.tool_call_id.as_deref() else {
                    continue;
                };
                if let Some((_, call)) = self
                    .called
                    .iter_mut()
                    .find(|(called, call)| called == id && call.result.is_none())
                {
                    call.result = Some(lamp_msgs::ExchangeWords::of(
                        message.words().unwrap_or_default(),
                    ));
                }
            }
        }
        for call in calls {
            if self.called.len() >= lamp_msgs::EXCHANGE_MOST_CALLS {
                break;
            }
            let name = function_name(&call.name);
            self.called.push((
                call.id.clone(),
                lamp_msgs::ExchangeCall {
                    name: lamp_msgs::cut_whole_chars(&name, lamp_msgs::DECISION_MOST_TOOL_BYTES)
                        .to_owned(),
                    args: self
                        .words
                        .then(|| lamp_msgs::ExchangeWords::of(&call.args.to_string())),
                    result: None,
                },
            ));
        }
    }

    /// The turn's exchange (#9211): its calls, `reply` (the model's whole
    /// answer) and the line sent only with words kept, and its stages'
    /// times (`words`, `cue`, `chat`, `audio`, in ms).
    fn exchange(
        &self,
        request: u64,
        reply: Option<&str>,
        (words_ms, cue_ms, chat_first_ms, first_answer_audio_ms): (
            Option<u64>,
            Option<u64>,
            Option<u64>,
            Option<u64>,
        ),
    ) -> lamp_msgs::VoiceExchange {
        lamp_msgs::VoiceExchange {
            request,
            calls: self.called.iter().map(|(_, call)| call.clone()).collect(),
            words_ms,
            cue_ms,
            chat_first_ms,
            first_answer_audio_ms,
            sent: self.sent.clone().filter(|_| self.words),
            reply: reply
                .filter(|_| self.words)
                .map(lamp_msgs::ExchangeWords::of),
        }
    }

    fn line(&self, request: u64) -> String {
        let yes = |on: bool| if on { "y" } else { "n" };
        let calls = if self.calls.is_empty() {
            "none".to_owned()
        } else {
            self.calls
                .iter()
                .map(|(name, count)| format!("{name}:{count}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            "lamp-voice second: request {request}: tools: remember_offered={} calls={calls} prepared={}",
            self.remember_offered.map_or("?", yes),
            yes(self.prepared),
        )
    }
}

/// Record the first round's offered tools without recording the person's words.
fn round_one_line(
    request: u64,
    offered: impl Fn(&str) -> Option<bool>,
    forced: Option<Option<&str>>,
) -> String {
    let yes = |on: bool| if on { "y" } else { "n" };
    let offered = |name: &str| offered(name).map_or("?", yes);
    format!(
        "lamp-voice second: request {request}: round 1: task_offered={} make_offered={} forced={}",
        offered(crate::agent_tasks::START),
        offered(crate::made_skill::MAKE),
        forced.map_or("?", |forced| forced.unwrap_or("none"))
    )
}

/// A fault's category as a decision's error code (`voice/decision`,
/// #7267): `rate_limited`, `transport`, …; never server text.
fn fault_code(fault: &Fault) -> String {
    serde_json::to_value(fault)
        .ok()
        .and_then(|value| value["category"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "fault".to_owned())
}

/// A called function's name as the journal may say it: the model writes
/// it, so one that is no function name (lower-case letters, digits and `_`,
/// at most 64) is `other`, never its words.
fn function_name(name: &str) -> String {
    if !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        name.to_owned()
    } else {
        "other".to_owned()
    }
}

/// Where a skill's answer that asks for a look says what to do with the
/// picture (`lamp_skills::told`): its `next` goes on after this.
const PICTURE_COMES: &str = "When the picture comes:";
/// At most this many bytes of a skill's note for its picture.
const PICTURE_NOTE_MAX: usize = 1024;
/// Around a skill's note for its picture, after the look turn's question.
pub(crate) const PICTURE_NOTE_BEFORE: &str =
    "\n\n(The skill you called for this look said what to do with the picture: ";
pub(crate) const PICTURE_NOTE_AFTER: &str = ")";
/// After the look turn's question when the look was the route's own
/// [`LOOK_CALL`]: it takes a still picture where the head already points and
/// never moves it. Asked to "look to your right", the model called it and
/// said "now I'm looking across it from the other side" with the head still
/// (lamp-c0a4, 7 Nov, #5694).
pub(crate) const HEAD_STILL_NOTE: &str = "\n\n(Your head did not move for this look: say only what is in front of you, and never say you turned or looked to a side.)";

/// What goes after a carried look's line (`LAMP_LOOK_CARRIES_STILL`,
/// [`carry_note`]), `{line}` its words and `{asked}` the look's question
/// ([`carried_question`]). A line that only asks the lamp something else
/// gets both answered: on lamp-6baf's 9 Dec 22:56 run (obj-19) "What
/// time?" carried the still of "Can you tell me what this is?" and the
/// answer, told "do only that", was the time alone. Replayed
/// (`docs/verification/look-carries-still-20261211`, 8 runs a scene):
/// obj-19 answered the look and the
/// time 8 of 8, and the 7 Dec room lines (obj-32, obj-37, read-11) the look
/// 8 of 8. A line said to another person by name is left alone: "Mike, what
/// time is your meeting?" was answered 3 of 8 and "Anna, can you pass me
/// the stapler?" 0 of 8. A line that
/// takes the look back is left to the model, with no word list in code:
/// "Forget that. What time is it in Tokyo?" still described what it saw 3
/// of 8 and "Don't worry about that. ..." 8 of 8. Answering a look taken
/// back is a small annoyance; ending a look still wanted unanswered would
/// undo the switch. [`says_stop`] ("never mind" anywhere, a short stop)
/// still sends no still.
pub(crate) const CARRY_NOTE: &str = "\n\n(While you looked, this was also heard: \"{line}\". If it takes the look back (\"stop\", \"never mind\", \"forget that\", \"don't worry about it\"), do only what else it asks and say nothing about what you see. If it only asks you something else without taking the look back, answer both: what you were asked to look at{asked}, from what you see, and then that line. But a line said to someone else, such as one that begins with another person's name, is not for you: answer what you were asked from what you see, and leave that line alone, as you do when it is likely someone else in the room.)";

/// What a carried look was asked, for [`CARRY_NOTE`]: the question its
/// look call wrote, or else the words of the line that asked for it (on
/// obj-19 the call wrote none). Empty when neither has any words. The note
/// names at most [`CARRIED_QUESTION_MAX`] characters of it.
/// The most characters of a carried look's question [`CARRY_NOTE`] names.
pub(crate) const CARRIED_QUESTION_MAX: usize = 200;

pub(crate) fn carried_question(ask: &crate::look_told::LookAsk) -> &str {
    ask.args.question.as_deref().unwrap_or(&ask.heard).trim()
}

/// The words after a carried look's line `said`, beside its still: the
/// look's own notes ([`crate::speak_up::LOOK_FULL_NOTE`], with
/// `LAMP_LOOK_TOLD` what they asked and told, `told`, as its look turn
/// would say them; [`HEAD_STILL_NOTE`]; with `LAMP_LOOK_SAYS_CANT_TELL`
/// the can't-tell note its look turn would end with, `cant_tell`), then
/// [`CARRY_NOTE`] naming the line and what the look was asked, `asked`
/// ([`carried_question`]), last, as replayed.
pub(crate) fn carry_note(
    said: &str,
    asked: &str,
    told: Option<&crate::look_told::LookArgs>,
    cant_tell: Option<&str>,
) -> String {
    let look = match told {
        Some(args) => crate::look_told::turn_text(args, None, crate::speak_up::LOOK_FULL_NOTE),
        None => crate::speak_up::LOOK_FULL_NOTE.to_owned(),
    };
    let asked: String = asked.trim().chars().take(CARRIED_QUESTION_MAX).collect();
    let asked = if asked.is_empty() {
        String::new()
    } else {
        format!(", {}", serde_json::json!(asked.trim_end()))
    };
    let cant_tell = cant_tell
        .map(|note| format!("\n\n{note}"))
        .unwrap_or_default();
    format!(
        "\n\n{look}{HEAD_STILL_NOTE}{cant_tell}{}",
        CARRY_NOTE
            .replace("{line}", said.trim())
            .replace("{asked}", &asked)
    )
}

/// `LAMP_LOOK_CARRIES_STILL` ([`Engine::carrying_parked_looks`]): the look
/// parked (`LAMP_LOOK_OUTLASTS_WORDLESS`) that may go with this spoken line
/// `request` in `session`, said in `scope` (`None` for a voice with no
/// memory scope): its still and its ask, with when it was parked, taken out
/// of [`Shared::look_parked`] (a [`Carrying`] puts it back unless the line
/// answers it). Only the look the coordinator still held as the line began
/// (`ProviderInput::LookHeld`), with the still asked for it
/// ([`crate::sight::still_id`]), and only where its answer is kept as the
/// look's own would be ([`carry_keeps_scope`]). `None`, and the parked look
/// left as it was, when the switch is off, the model takes no picture, a
/// newer look is asked (that one goes, as any look does), the coordinator
/// let the look go (a stop, a head touch, a gap, a mute, a privacy close, a
/// line that played) or holds another, none is parked in this session or
/// it is stale, the eyes' still is another's, or the scopes differ.
fn carry_parked_look(
    shared: &Shared,
    request: u64,
    session: u64,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> Option<(Vec<u8>, crate::look_told::LookAsk, Instant, u64)> {
    let still = shared.carry_still.as_ref()?;
    if !shared.services.sees() {
        return None;
    }
    // A newer look asked wins: it goes as any look does.
    if shared.look_asked.lock().ok()?.is_some() {
        return None;
    }
    // The look the coordinator still held as this line began, told with it.
    let (_, look, still_asked) = shared
        .look_held
        .lock()
        .ok()?
        .filter(|(line, _, _)| *line == request)?;
    let mut parked = shared.look_parked.lock().ok()?;
    let (ask, since) = parked.as_ref()?;
    if ask.session != session || ask.request != look || since.elapsed() > PARKED_ASK_KEPT {
        return None;
    }
    let refused = |why: &str| {
        eprintln!(
            "lamp-voice second: request {request}: the look parked from request {look} is not carried: {why} (LAMP_LOOK_CARRIES_STILL)"
        );
    };
    if !carry_keeps_scope(shared, ask, scope) {
        refused("its answer would not be kept where the look's own would be");
        return None;
    }
    let jpeg = match still() {
        Ok(jpeg) if crate::sight::still_id(&jpeg) == Some(still_asked) => jpeg,
        Ok(_) => {
            refused("the eyes' still is not the one asked for it");
            return None;
        }
        Err(why) => {
            refused(why);
            return None;
        }
    };
    let (ask, since) = parked.take()?;
    drop(parked);
    if let Ok(mut held) = shared.look_held.lock() {
        held.take();
    }
    eprintln!(
        "lamp-voice second: request {request}: the look parked from request {look} goes with this line, its still of {} bytes with it (LAMP_LOOK_CARRIES_STILL)",
        jpeg.len()
    );
    Some((jpeg, ask, since, still_asked))
}

/// A stop said over a parked look (`LAMP_LOOK_CARRIES_STILL`,
/// [`says_stop`]): the look the coordinator still held as this line began,
/// taken out of [`Shared::look_parked`] with no still read or sent, so the
/// stop ends it and the model never sees it (the re-review's P2 on #9756:
/// "Stop, forget it." with the still was heeded 3 of 4 in the replay).
/// `None` where [`carry_parked_look`] would give none, whatever the scopes:
/// ending a look keeps nothing.
fn stop_parked_look(
    shared: &Shared,
    request: u64,
    session: u64,
) -> Option<(crate::look_told::LookAsk, Instant, u64)> {
    shared.carry_still.as_ref()?;
    if shared.look_asked.lock().ok()?.is_some() {
        return None;
    }
    let (_, look, still) = shared
        .look_held
        .lock()
        .ok()?
        .filter(|(line, _, _)| *line == request)?;
    let mut parked = shared.look_parked.lock().ok()?;
    let (ask, since) = parked.as_ref()?;
    if ask.session != session || ask.request != look || since.elapsed() > PARKED_ASK_KEPT {
        return None;
    }
    let (ask, since) = parked.take()?;
    drop(parked);
    if let Ok(mut held) = shared.look_held.lock() {
        held.take();
    }
    eprintln!(
        "lamp-voice second: request {request}: the look parked from request {look} ends with this stop, its still not sent (LAMP_LOOK_CARRIES_STILL)"
    );
    Some((ask, since, still))
}

/// Whether a carried look's answer, kept in the line's `scope`, is kept
/// where the look's own turn would keep it (`Engine::look_turn`): with no
/// memory scope, as before; a room's ask only in the room's; an asker's
/// only in the same scope, not held, and only while the asker is still the
/// one alone at the lamp ([`asker_still_alone`]) or their session holds
/// ([`look_in_session`]). A line said by someone else, another known
/// person or a guest in view, is never given the look (the review's P2 on
/// #9756: its description landed in that person's memory).
fn carry_keeps_scope(
    shared: &Shared,
    ask: &crate::look_told::LookAsk,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> bool {
    let line = match scope {
        None => None,
        // A revoked request's scope carries nothing.
        Some(lease) => match lease.scope() {
            Some(line) => Some(line),
            None => return false,
        },
    };
    match (&ask.asker, line) {
        (None, None) => true,
        (None, Some(line)) => line.person().is_none(),
        (Some(_), None) => false,
        (Some(asker), Some(line)) => {
            if asker.held || &asker.kept != line {
                return false;
            }
            if asker.kept.person().is_none() {
                return true;
            }
            let now = Instant::now();
            let eyes = shared.speaking.as_ref().map(|(eyes, known)| {
                let face = eyes.known_with_boot(known).map(|(_, face)| face);
                (eyes.clone(), face)
            });
            let from = now
                .checked_sub(crate::speaking_faces::IN_VIEW_BEFORE)
                .unwrap_or(now);
            asker_still_alone(
                &asker.kept,
                line,
                eyes.as_ref()
                    .map(|(eyes, face)| (eyes.as_ref(), face.as_deref())),
                from,
                now,
            ) || look_in_session(
                shared.session_person.as_deref(),
                &asker.kept,
                (shared.clock)(),
            )
        }
    }
}

/// A parked look a spoken line carries ([`Shared::look_carrying`]): the
/// line, the look's ask, and when it was parked.
struct CarriedLook {
    line: u64,
    ask: crate::look_told::LookAsk,
    since: Instant,
    /// The id its still was asked with, as told with the line (`LookHeld`).
    still: u64,
    /// The line's session, and whether the line is a stop
    /// ([`stop_parked_look`]): a stop's carry is never put back.
    session: u64,
    stop: bool,
}

/// A parked look carried by a spoken line (`LAMP_LOOK_CARRIES_STILL`),
/// held in [`Shared::look_carrying`] while the line's answer shows whether
/// it answered it: at the answer's first audio, or, for a stop
/// ([`says_stop`]), as soon as the line takes it, the look ends there
/// ([`Carrying::ended`]).
/// When the answer plays nothing (a silent decline, a failure, a still the
/// chat refused), it is put back as parked before the turn's end is told
/// ([`Carrying::put_back`]), so the coordinator may still send it, as
/// `LAMP_LOOK_OUTLASTS_WORDLESS` alone does (the review's P2 on #9756). A
/// mute or privacy close, a stop or the coordinator letting it go take it
/// out first and let it go ([`Shared::let_go_carried`]); a newer line
/// cutting the line puts it back as parked ([`Shared::put_back_carried`]);
/// its task gone or aborted with it still carried lets it go on drop, never
/// putting it back (the reviews' P2s on #9756).
struct Carrying<'a> {
    shared: &'a Shared,
    request: u64,
    session: u64,
}

impl<'a> Carrying<'a> {
    /// The line `request` in `session` carries `ask`, parked `since`, its
    /// still asked as `still`; `stop` for a stop line. One another line
    /// still carried is let go first.
    fn new(
        shared: &'a Shared,
        request: u64,
        session: u64,
        ask: crate::look_told::LookAsk,
        since: Instant,
        still: u64,
        stop: bool,
    ) -> Self {
        shared.let_go_carried(|_| true, "a newer line carries a look");
        if let Ok(mut carrying) = shared.look_carrying.lock() {
            *carrying = Some(CarriedLook {
                line: request,
                ask,
                since,
                still,
                session,
                stop,
            });
        }
        Self {
            shared,
            request,
            session,
        }
    }

    /// The look this line still carries, taken out.
    fn take(&self) -> Option<CarriedLook> {
        self.shared
            .look_carrying
            .lock()
            .ok()?
            .take_if(|carried| carried.line == self.request)
    }

    /// The look ends with this line: the coordinator is told
    /// (`LookCarried`, into [`Shared::look_outcomes`], read before the
    /// answer's first audio), so it never sends the look after the line; its
    /// note is let go and its asking exchange kept as it stands, as a look
    /// let go is. Nothing when it was let go already. No wait: the carry is
    /// taken and its end told in one step, so nothing stopping the line can
    /// fall between them.
    fn ended(&self) {
        let Some(CarriedLook { ask, .. }) = self.take() else {
            return;
        };
        self.shared.let_go_parked_note();
        let waited = crate::thread::THREAD.lock().is_ok_and(|mut thread| {
            let waited = thread.waits_for_look(ask.request);
            thread.look_let_go(ask.request);
            waited
        });
        if waited {
            crate::remember::finished(ask.request);
        }
        eprintln!(
            "lamp-voice second: request {}: the look parked from request {} is answered with this line (LAMP_LOOK_CARRIES_STILL)",
            self.request, ask.request
        );
        self.shared.tell_look_outcome(ProviderOutput::LookCarried {
            request: self.request,
            session: self.session,
            look: ask.request,
        });
    }

    /// The line did not answer it (`why`): put back as parked, as it was,
    /// unless another look has been parked since (then it is let go, its
    /// exchange kept as it stands). Nothing when it is no longer carried: a
    /// mute or privacy close, a stop or the coordinator let it go first
    /// ([`Shared::let_go_carried`]), or a newer line put it back
    /// ([`Shared::put_back_carried`]).
    /// Its put-back (`LookPutBack`) is owed the coordinator, told at this
    /// line's end only if nothing was answered ([`Shared::look_put_back_owed`]),
    /// so the coordinator sends the look on and never drops it for what this
    /// line played (a wait sound, "my thoughts are slow"; the look run of 9 Dec
    /// on #9756).
    fn put_back(&self, why: &str) {
        let told = self.shared.look_parked.lock().ok().and_then(|mut parked| {
            if parked.is_some() {
                return None;
            }
            let carried = self.take()?;
            eprintln!(
                "lamp-voice second: request {}: the look parked from request {} is put back: {why} (LAMP_LOOK_CARRIES_STILL)",
                self.request, carried.ask.request
            );
            // Held with this line again, as the coordinator told it: an
            // answer this line plays after (its words answered in its place,
            // a still refused) lets it go at the line's end
            // ([`Shared::let_go_held_parked`]; the re-review's P3 on #9756).
            if let Ok(mut held) = self.shared.look_held.lock()
                && held.is_none()
            {
                *held = Some((self.request, carried.ask.request, carried.still));
            }
            let told = ProviderOutput::LookPutBack {
                request: self.request,
                session: self.session,
                look: carried.ask.request,
            };
            *parked = Some((carried.ask, carried.since));
            Some(told)
        });
        match told {
            Some(told) => {
                if let Ok(mut owed) = self.shared.look_put_back_owed.lock() {
                    *owed = Some(told);
                }
            }
            None => {
                self.shared.let_go_carried(
                    |carried| carried.line == self.request,
                    "another look was parked since",
                );
            }
        }
    }
}

impl Drop for Carrying<'_> {
    /// Its line's task ended with the look still carried, neither answered
    /// nor put back (the engine gone, its task aborted): let go, never put
    /// back. A stop or a newer line took it out before this.
    fn drop(&mut self) {
        self.shared.let_go_carried(
            |carried| carried.line == self.request,
            "its line ended before it answered it",
        );
    }
}

/// What a skill's answer with a look says to do with its picture: the
/// words of its `next` after [`PICTURE_COMES`], at most
/// [`PICTURE_NOTE_MAX`] bytes, cut at a character's end. `None` without
/// them, or with nothing after them.
pub(crate) fn picture_note(answer: &Value) -> Option<String> {
    let (_, note) = answer["next"].as_str()?.split_once(PICTURE_COMES)?;
    let note = note.trim();
    let mut end = note.len().min(PICTURE_NOTE_MAX);
    while !note.is_char_boundary(end) {
        end -= 1;
    }
    let note = note[..end].trim_end();
    (!note.is_empty()).then(|| note.to_owned())
}

/// What goes after a look turn's question: a skill's `note` for its
/// picture, wrapped; for the route's own look (`search` false) with no note,
/// [`HEAD_STILL_NOTE`]; for a skill's look with no note, nothing, since a
/// skill's look (`look_for`) may have moved the head. The can't-tell note
/// (`LAMP_LOOK_SAYS_CANT_TELL`) is added in the look turn itself
/// ([`with_cant_tell`]), so a look the words began gets it too.
pub(crate) fn look_turn_note(search: bool, note: Option<String>) -> Option<String> {
    match note {
        Some(note) => Some(format!("{PICTURE_NOTE_BEFORE}{note}{PICTURE_NOTE_AFTER}")),
        None if !search => Some(HEAD_STILL_NOTE.to_owned()),
        None => None,
    }
}

/// A look the route's own call asked, as its look turn takes it
/// ([`Engine::look_turn`]).
struct LookTurn {
    /// `LAMP_LOOK_TOLD`: what was said goes beside the picture.
    told: bool,
    ask: crate::look_told::LookAsk,
    /// `LAMP_LOOK_KEPT_WITH_ASK`: the scope the look turn goes on in.
    kept: Option<crate::memory_scope::ScopeSnapshot>,
    /// The scope memory's hits for it are read in; none for a held,
    /// revoked or gone asker.
    hits: Option<crate::memory_scope::ScopeSnapshot>,
    /// The asker was held only by a face's gap: told no hits, as a held
    /// line never is.
    held: bool,
}

/// A look turn being answered, as begun ([`Shared::look_answering`]): its
/// request, the route's own ask it took, if any, and its picture's note,
/// with that note's session, if one went with it; when its look's answer
/// was first cut, if this turn goes on from that cut
/// (`LAMP_LOOK_ANSWER_OUTLASTS`); and [`Shared::look_note_set`] as it
/// began, so a newer look asked since is known by the mark of its note.
struct LookAnswering {
    request: u64,
    ask: Option<crate::look_told::LookAsk>,
    note: Option<(u64, String)>,
    first_cut: Option<Instant>,
    marks: u64,
    /// The turn that asked its look, as the coordinator named it
    /// (`Written`'s `look_of`): what it parks goes on only with that look.
    look_of: Option<u64>,
}

/// What a cut look turn parked ([`Shared::look_answer_parked`],
/// `LAMP_LOOK_ANSWER_OUTLASTS`): that turn's request, its look's (the turn
/// that asked it), its ask's request if it parked one, when its look's
/// answer was first cut and when it was parked.
#[derive(Clone, Copy, Debug)]
struct AnswerParked {
    request: u64,
    /// The turn that asked its look: only that look's turn takes it.
    look: u64,
    ask: Option<u64>,
    first_cut: Instant,
    since: Instant,
}

impl AnswerParked {
    /// No look turn sent on for it can come now: parked longer ago than a
    /// parked look's ask is kept ([`PARKED_ASK_KEPT`]), or its answer first
    /// cut longer ago than [`ANSWER_PARK_KEPT`].
    fn stale(&self) -> bool {
        self.since.elapsed() > PARKED_ASK_KEPT || self.first_cut.elapsed() > ANSWER_PARK_KEPT
    }
}

/// How long after a look's answer was first cut what its turn parked is
/// kept on this route (`LAMP_LOOK_ANSWER_OUTLASTS`): the coordinator sends
/// the look on no later than [`crate::sight::LOOK_ANSWER_OUTLASTS_FOR`]
/// after that cut, its look turn begins within
/// [`crate::sight::LOOK_BEGINS_WITHIN`], and [`PARKED_ASK_SLACK`] for that
/// turn to reach this route.
pub(crate) const ANSWER_PARK_KEPT: std::time::Duration = std::time::Duration::from_secs(
    crate::sight::LOOK_ANSWER_OUTLASTS_FOR.as_secs()
        + crate::sight::LOOK_BEGINS_WITHIN.as_secs()
        + PARKED_ASK_SLACK.as_secs(),
);

/// Where memory's hits for a look are read (`LAMP_LOOK_TOLD`).
enum LookHits {
    /// In this scope, the asker's; `None` for a voice with no memory scope,
    /// read as its lines are.
    In(Option<crate::memory_scope::RequestScope>),
    /// Not at all: a held, revoked or gone asker.
    None,
}

/// The scope a look turn goes on in from its asker's `lease`
/// (`LAMP_LOOK_KEPT_WITH_ASK`): the asker's while current, not held only by
/// a face's gap, and not carried as a conversation going on (whose lines
/// are never journalled as theirs); the room's otherwise.
pub(crate) fn look_scope(
    lease: &crate::memory_scope::ScopeLease,
) -> crate::memory_scope::ScopeSnapshot {
    match lease.scope() {
        Some(scope) if !scope.held() && !lease.reads_carried() && lease.carried_for().is_none() => {
            scope.clone()
        }
        _ => crate::memory_scope::ScopeSnapshot::room(),
    }
}

/// The scope memory's hits for a look are read in (`LAMP_LOOK_TOLD`): its
/// asker's, as the asking line's own hits would be; none for a revoked or
/// held one, as a held line is told none.
pub(crate) fn look_hits_scope(
    lease: &crate::memory_scope::ScopeLease,
) -> Option<crate::memory_scope::ScopeSnapshot> {
    lease.scope().filter(|scope| !scope.held()).cloned()
}

/// Whether a look's asker, `asked` (their scope as they asked), is still the
/// one at the lamp as the look begins (the memory owner's ruling on #8019,
/// privacy first): the face cache names them now (`now`: seen, or held by
/// their gap with no face in view), and, with the eyes' view (`eyes`, with
/// the known face's id), no other face, known or not, was in the eyes' looks
/// from `from` to `to`: only theirs when seen, none when held. A room's ask
/// has nobody to keep from: always.
pub(crate) fn asker_still_alone(
    asked: &crate::memory_scope::ScopeSnapshot,
    now: &crate::memory_scope::ScopeSnapshot,
    eyes: Option<(&crate::speaking_faces::SpeakingFaces, Option<&str>)>,
    from: Instant,
    to: Instant,
) -> bool {
    let Some(person) = asked.person() else {
        return true;
    };
    if now.person() != Some(person) {
        return false;
    }
    match eyes {
        None => true,
        Some((eyes, _)) if now.held() => eyes.no_other_face_in_view(None, from, to),
        Some((eyes, face)) => face.is_some() && eyes.no_other_face_in_view(face, from, to),
    }
}

/// `LAMP_SESSION_PERSON` (proposal §8): a look asked by `asked`, the asking
/// line's scope, stays theirs while their session is still open at `now`
/// (`session_person::SessionPerson::looks_for`: the same face cache
/// generation, not closed, not quiet), whatever other face is in view. A
/// room's ask, or no session, is [`asker_still_alone`]'s alone.
pub(crate) fn look_in_session(
    session: Option<&crate::session_person::SessionPerson>,
    asked: &crate::memory_scope::ScopeSnapshot,
    now: Instant,
) -> bool {
    let (Some(session), Some(person)) = (session, asked.person()) else {
        return false;
    };
    let closed_at = crate::thread::THREAD
        .lock()
        .ok()
        .and_then(|thread| thread.closed_at());
    session.looks_for(person, now, closed_at)
}

/// The route's own look, asked by its call in `request`'s spoken turn
/// (`ask_look` took it): kept for that session's look turn with the
/// model's `args` and the line's words (`heard`), with `LAMP_LOOK_TOLD` or
/// `LAMP_LOOK_KEPT_WITH_ASK` on. With the latter, the asking exchange waits
/// in the thread for the look's words (`thread::Thread::look_asked`), unless
/// the asker is held or carried: those lines are never journalled as
/// theirs, and the look's words go to the room's as before.
fn look_asked_by_call(
    shared: &Shared,
    request: u64,
    lease: Option<&crate::memory_scope::ScopeLease>,
    args: crate::look_told::LookArgs,
    heard: &str,
) {
    if !(shared.look_told || shared.look_kept) {
        return;
    }
    let Some(session) = begun_session(shared, request) else {
        return;
    };
    eprintln!(
        "lamp-voice second: request {request}: the look call wrote a question: {}, what they told: {}",
        if args.question.is_some() { "yes" } else { "no" },
        if args.told.is_some() { "yes" } else { "no" },
    );
    keep_look_ask(shared, (request, session), lease, args, heard);
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: the look's ask kept as its phrase is said, before
/// round 1's call, as [`look_asked_by_call`] keeps a look the line's words
/// asked with no call (no arguments, the line's words its question): so a
/// line that cuts in before the call parks it (`LAMP_LOOK_OUTLASTS_WORDLESS`)
/// and may carry its still (`LAMP_LOOK_CARRIES_STILL`) as it would a called
/// look's (the independent review's P2: the look was dropped, and the line
/// that cut in answered alone). The call, when it comes, keeps its own
/// arguments in its place.
fn look_asked_at_once(
    shared: &Shared,
    request: u64,
    lease: Option<&crate::memory_scope::ScopeLease>,
    heard: &str,
) {
    if !(shared.look_told || shared.look_kept) {
        return;
    }
    let Some(session) = begun_session(shared, request) else {
        return;
    };
    eprintln!(
        "lamp-voice second: request {request}: the look's ask is kept as its phrase is said, the line's words its question, before any call ({})",
        crate::look_at_once::ENVIRONMENT
    );
    keep_look_ask(
        shared,
        (request, session),
        lease,
        crate::look_told::LookArgs::default(),
        heard,
    );
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: the ask [`look_asked_at_once`] kept for
/// `request`, taken back with its exchange let go, for a round 1 the chat
/// refused: no look goes for it, parked, carried or sent.
fn look_ask_taken_back(shared: &Shared, request: u64) {
    let taken = shared
        .look_asked
        .lock()
        .ok()
        .and_then(|mut asked| asked.take_if(|ask| ask.request == request));
    if taken.is_some()
        && let Ok(mut thread) = crate::thread::THREAD.lock()
    {
        thread.look_let_go(request);
    }
}

/// The route's own look's ask kept for `session`'s look turn
/// ([`Shared::look_asked`]), with the asker's scope from its own lease, and,
/// with `LAMP_LOOK_KEPT_WITH_ASK`, its asking exchange waiting in the thread
/// for the look's words ([`look_asked_by_call`]).
fn keep_look_ask(
    shared: &Shared,
    (request, session): (u64, u64),
    lease: Option<&crate::memory_scope::ScopeLease>,
    args: crate::look_told::LookArgs,
    heard: &str,
) {
    // The asker's scope now, from the asking turn's own lease: by the look
    // turn the authority has retired this turn (Twelve's P1 on #8019).
    let asker = lease.map(|lease| crate::look_told::AskerScope {
        kept: look_scope(lease),
        hits: look_hits_scope(lease),
        held: lease
            .scope()
            .is_some_and(crate::memory_scope::ScopeSnapshot::held),
    });
    if let Ok(mut asked) = shared.look_asked.lock() {
        *asked = Some(crate::look_told::LookAsk {
            session,
            request,
            args,
            heard: heard.to_owned(),
            asker,
        });
    }
    let theirs = lease.is_none_or(|lease| {
        lease.scope().is_some_and(|scope| {
            !scope.held() && !lease.reads_carried() && lease.carried_for().is_none()
        })
    });
    if shared.look_kept
        && theirs
        && let Ok(mut thread) = crate::thread::THREAD.lock()
    {
        thread.look_asked(request);
    }
}

/// The look turn's words with `LAMP_LOOK_TOLD` ([`crate::look_told::turn_text`]):
/// the model's arguments and memory's hits for the question, or for the
/// asking line, read in `hits_scope` as a spoken line's are (none for a held
/// asker), before `note`. Counts only in the journal.
async fn look_told_text(
    shared: &Shared,
    request: u64,
    ask: &crate::look_told::LookAsk,
    hits: LookHits,
    note: String,
) -> String {
    let words = ask.args.hits_words(&ask.heard).map(str::to_owned);
    let hits = match (shared.remembered.clone(), words, hits) {
        (Some(remembered), Some(words), LookHits::In(scope)) => {
            let lease = scope.as_ref().map(|scope| scope.lease());
            let hits =
                tokio::task::spawn_blocking(move || remembered(request, &words, lease.as_ref()))
                    .await
                    .ok()
                    .flatten();
            drop(scope);
            hits
        }
        _ => None,
    };
    eprintln!(
        "lamp-voice second: request {request}: the look is told what was asked: question {}, what they told {}, memory's hits {} (LAMP_LOOK_TOLD)",
        if ask.args.question.is_some() {
            "yes"
        } else {
            "no"
        },
        if ask.args.told.is_some() { "yes" } else { "no" },
        if hits.is_some() { "yes" } else { "none" },
    );
    crate::look_told::turn_text(&ask.args, hits.as_deref(), &note)
}

/// The session `request` was begun in, while it is the turn in hand.
fn begun_session(shared: &Shared, request: u64) -> Option<u64> {
    shared
        .begun
        .lock()
        .ok()
        .and_then(|begun| *begun)
        .filter(|(of, _)| *of == request)
        .map(|(_, session)| session)
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: whether `request`, a look turn, goes on from
/// the look of a spoken line that said the look's phrase as its round was
/// asked ([`Engine::look_turn_at_once`], set as it was begun).
fn said_at_once_for(shared: &Shared, request: u64) -> bool {
    shared
        .look_turn_at_once
        .lock()
        .is_ok_and(|turn| *turn == Some(request))
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: whether the look of `asker`, a line that said
/// the look's phrase at once, may still come in a look turn: its ask kept,
/// parked or carried, or its cut answer parked (`LAMP_LOOK_ANSWER_OUTLASTS`).
fn at_once_look_to_come(shared: &Shared, asker: u64) -> bool {
    shared
        .look_asked
        .lock()
        .is_ok_and(|asked| asked.as_ref().is_some_and(|ask| ask.request == asker))
        || shared
            .look_parked
            .lock()
            .is_ok_and(|parked| parked.as_ref().is_some_and(|(ask, _)| ask.request == asker))
        || shared.look_carrying.lock().is_ok_and(|carrying| {
            carrying
                .as_ref()
                .is_some_and(|carried| carried.ask.request == asker)
        })
        || shared
            .look_answer_parked
            .lock()
            .is_ok_and(|parked| parked.as_ref().is_some_and(|parked| parked.look == asker))
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: the mark of the line that said the look's phrase
/// at once is let go (the independent review's P3: it covered every later
/// look of the session, unforced ones too, and was never cleared), when
/// `request` asks a look of its own (`asked`), or is a later spoken line
/// begun with that line's look no longer to come; a later look then says
/// its own phrase as before.
fn let_go_said_at_once(shared: &Shared, request: u64, asked: bool) {
    let Ok(mut said) = shared.look_said_at_once.lock() else {
        return;
    };
    let Some((_, asker)) = *said else {
        return;
    };
    if asker == request || (!asked && at_once_look_to_come(shared, asker)) {
        return;
    }
    *said = None;
    eprintln!(
        "lamp-voice second: request {request}: request {asker}'s look phrase said at once is let go: {} ({})",
        if asked {
            "a look of its own is asked"
        } else {
            "a later line began with its look no longer to come"
        },
        crate::look_at_once::ENVIRONMENT
    );
}

/// `LAMP_LOOK_SAYS_AT_ONCE`: round 1 of a spoken line whose look phrase was
/// said as it was asked, ended with no look call (`why`: it failed, or was
/// not begun in time), ends in the look as `LAMP_LOOK_BEFORE_WORDS` ends a
/// "Let me look." with no call: asked as its call would ask it, with the
/// line's words for the look turn, whose own bounds then say it is still
/// looking or could not look. A look that cannot be asked says
/// [`COULD_NOT_LOOK`] at once: never silence after the phrase.
async fn look_after_its_phrase(
    shared: &Shared,
    queue: &mut Queue<'_>,
    (request, heard): (u64, bool),
    (scope, args): (
        Option<&crate::memory_scope::ScopeLease>,
        crate::look_told::LookArgs,
    ),
    heard_words: &str,
    why: &str,
) -> Result<(), Stop> {
    let asked_look = ask_look(shared, request, heard, (LOOK_CALL, Value::Null), None).await?;
    eprintln!(
        "lamp-voice second: request {request} chat round 1 {why} after its look phrase was said at once: {} ({})",
        if asked_look {
            "the look is asked as its call would ask it"
        } else {
            "the look could not be asked; the lamp says it could not look"
        },
        crate::look_at_once::ENVIRONMENT
    );
    if asked_look {
        look_asked_by_call(shared, request, scope, args, heard_words);
    } else {
        queue.push(shared.fixed(COULD_NOT_LOOK).to_owned()).await?;
    }
    Ok(())
}

/// `LAMP_LOOK_BEFORE_WORDS`'s hold for a round about to be asked (#9612's
/// review): a fresh one, watching again from the round's first word, while
/// the turn has the hold (`offered`) and no round before it called anything;
/// none once one did, since the rounds after answer from what was found (a
/// service read, a recall) and never end in a look.
fn look_first_for_round(
    offered: bool,
    called_earlier: bool,
) -> Option<crate::look_first::LookFirst> {
    (offered && !called_earlier).then(crate::look_first::LookFirst::default)
}

/// `LAMP_LOOK_BEFORE_WORDS`'s journal line for a round whose answer said it
/// would look: how many characters of the model's words after them were not
/// said, and how the round ends, tagged with the switch that made the hold
/// (`by`: it, or `LAMP_LOOK_SAYS_AT_ONCE` for a round whose phrase the lamp
/// said as it was asked). Counts only, never the words.
fn look_first_line(request: u64, round: usize, held: usize, ends: &str, by: &str) {
    eprintln!(
        "lamp-voice second: request {request} chat round {round}: its words said it would look; {held} characters after them not said before the picture; {ends} ({by})"
    );
}

/// Asks the coordinator for `request`'s full look (`LookAsked`), made by a
/// call of `name`'s: dropped, and why, in a turn the lamp wrote itself
/// (unless `heard` says it may look all the same: a skill's search's own
/// turn) or one that is no longer the turn in hand. True when the look was
/// asked; then `note`, a skill's for the picture, is kept for the look turn,
/// or [`HEAD_STILL_NOTE`] for the route's own look call.
/// A skill's call, `args` with it, goes with the ask, so the coordinator can
/// walk its search on.
async fn ask_look(
    shared: &Shared,
    request: u64,
    heard: bool,
    (name, args): (&str, Value),
    note: Option<String>,
) -> Result<bool, Stop> {
    // A skill's look is a search's, which may go on in the lamp's own
    // turns; the route's own look call is not.
    let search = name != LOOK_CALL;
    let session = shared
        .begun
        .lock()
        .ok()
        .and_then(|begun| *begun)
        .filter(|(of, _)| *of == request)
        .map(|(_, session)| session);
    let now = monotonic_us();
    let dropped = if !heard {
        Some("the turn is one the lamp wrote itself")
    } else if session.is_none() {
        Some("its turn is not the one in hand")
    } else if shared
        .search_pushed(|pushed| pushed.holds(request, heard, name, &args, now))
        .unwrap_or(false)
    {
        Some(crate::search_pushed::WHY)
    } else {
        None
    };
    // A skill's look asked is its search's newest, which a push may end.
    if search && dropped.is_none() {
        shared.search_pushed(|pushed| pushed.looked(request, name, &args, now));
    }
    eprintln!(
        "lamp-voice second: request {request} called {name}: {}",
        dropped.unwrap_or("the look is asked of the coordinator")
    );
    // What goes after the look turn's question: a skill's note for its
    // picture, or, for the route's own look, that the head did not move.
    let note = look_turn_note(search, note);
    // A look parked before it never goes on now: let go first, so its note
    // is never taken for this one's (`LAMP_LOOK_OUTLASTS_WORDLESS`).
    if dropped.is_none() && session.is_some() {
        shared.let_go_parked_for_newer_look(request);
        // Another line's look phrase said at once is not this look's.
        if shared.look_says_at_once {
            let_go_said_at_once(shared, request, true);
        }
    }
    // Kept before the coordinator hears of the look, so its turn finds it.
    if dropped.is_none()
        && let Some(session) = session
        && let Ok(mut kept) = shared.look_note.lock()
    {
        *kept = note.map(|note| (session, note));
        // A new mark for the note set, read under its lock
        // ([`Shared::look_parked_note`]).
        shared.look_note_set.fetch_add(1, Ordering::SeqCst);
    }
    let asked_look = ProviderOutput::LookAsked {
        request,
        session: session.unwrap_or_default(),
        dropped: dropped.map(str::to_owned),
        search,
        call: search.then(|| crate::provider_worker::SearchCall {
            name: name.to_owned(),
            args,
        }),
    };
    if !shared.emit(asked_look).await {
        return Err(Stop::Gone);
    }
    Ok(dropped.is_none())
}

/// A forget the model called on a spoken turn whose own words don't ask for
/// one (`remember::asks_to_forget`), held in the engine for that person's
/// plain yes within `remember::HELD_FORGET_FOR`, and run as it was called
/// then. #2324, #2326 and #2331 let a yes confirm a forget by reading words,
/// and each was fooled, since the model writes the question; a held call
/// ties the yes to the forget the model tried to run (the first builder,
/// #1722 00:35).
struct HeldForget {
    call: net::ToolCall,
    request: u64,
    /// Whom it waits for: the admitted request's session and known person.
    asker: (u64, String),
    at: Instant,
    /// Whether the held turn's answer, said whole, asked them about a
    /// forget ([`settle_held_forget`]): until then no yes runs it (Fourth's
    /// P2 on #2340: a yes to "Want me to set a reminder?" ran the forget).
    asked: bool,
    /// A carried line's held keep ([`hold_carried_keep`]): that line's
    /// heard words, which its person's seen yes keeps
    /// ([`HeldKeepYes`]). A keep taken back on its own doubt
    /// ([`undo_doubted_keep`]): the words its question asked about. `None`
    /// for every other held call.
    line: Option<String>,
    /// A held keep whose answer was neither a yes nor a no
    /// (`known_faces::unclear_answer_to_keep`), asked about once more: the
    /// next unclear answer drops it ([`take_held_forget`]).
    asked_again: bool,
    /// A named forget on a line theirs only by their face alone in view,
    /// which the lamp asks about once ([`ask_once_forget`], #5627): only
    /// their yes within `remember::ONE_FACE_FORGET_YES_FOR`, seen said or
    /// in the private room, runs it ([`take_held_forget`]).
    one_face: bool,
    /// The lamp's answer that asked about it offered only this forget: its
    /// last question, with no "or" in it
    /// ([`crate::remember::offers_only_forgetting`], the second read's P2
    /// on #8215). Only then is a plain yes run in code
    /// ([`OneFaceAnswer::PlainYes`]); "…, or keep it?" or a question after
    /// it leaves the yes to the model.
    offered_alone: bool,
    /// Held on a line theirs by their face alone in view, for a yes on such
    /// a line (`LAMP_ONE_FACE_FORGETS_ON_YES`, [`hold_on_face_yes`]): only
    /// a yes on a line [`YesLine::in_view`], none but theirs seen speaking
    /// it, or one their face is seen saying, runs it, and its held run marks
    /// it agreed ([`Taken::Runs`]). Never on a carried, sticky or gap line.
    face_yes: bool,
}

/// The one kept thing of a person's a named forget asks to remove, by its
/// id, and the subject to ask about in their words (never the kept text): the call, the line's words, the person and the line's
/// lease ([`ask_once_forget`]).
pub(crate) type ForgetTarget = Arc<
    dyn Fn(
            &net::ToolCall,
            &str,
            &str,
            &crate::memory_scope::ScopeLease,
        ) -> Result<(u64, String), crate::remember::ForgetNotAsked>
        + Send
        + Sync,
>;

/// A person's spoken turn, for the turn after it: the forgets its own
/// words asked for by name (`remember::asks_to_forget` and
/// `remember::names_forget`), never their words.
struct SpokenBefore {
    request: u64,
    asker: Option<(u64, String)>,
    at: Instant,
    asked: Vec<&'static str>,
}

/// The forgets that `said` asks for and names: `forget_everything` and
/// `forget_my_face`, never a plain `forget`, which is always held.
fn forgets_asked(said: &str) -> Vec<&'static str> {
    if !crate::remember::asks_to_forget(said) {
        return Vec::new();
    }
    [
        crate::remember::FORGET_EVERYTHING,
        crate::known_faces::FORGET,
    ]
    .into_iter()
    .filter(|name| match *name {
        crate::remember::FORGET_EVERYTHING => crate::remember::asks_to_forget_everything(said),
        _ => crate::remember::names_forget(said, name),
    })
    .collect()
}

#[derive(Default)]
struct HeldForgets {
    /// The newest request that has looked at the hold: an older answer
    /// still running holds nothing past it.
    latest: u64,
    /// One at a time.
    held: Option<HeldForget>,
    /// The last spoken turn's words' ask, never the lamp's words: a turn
    /// the lamp wrote clears it ([`asked_just_before`]).
    before: Option<SpokenBefore>,
    /// Who the eyes saw saying the last spoken line read while a forget
    /// was held: its request, the faces seen speaking it and the known
    /// person with their face (`LAMP_EYES_SPEAKING=on`, #2377).
    sight: Option<SightRead>,

    /// The latest plain keep the second route ran on a line theirs by
    /// their own face alone in view, with the id the memory told it
    /// ([`mark_kept_by_face`]): what a bare forget after it peeks when the
    /// memory route's own mark gives nothing ([`face_kept_id`], row 8654
    /// L2: on lamp-06c1 that mark was not found for a keep it should have
    /// made).
    kept: Option<FaceKept>,
}

/// Whether `call` is a bare forget on the line `said`: no `source_id` (a
/// forget by id, the model's or the one [`agreed_on_face_yes`] makes, is
/// never bare), and no `about`, or one bare by the reading
/// `ask_once_forget` refuses one by (`remember::pick_forget` giving
/// [`crate::remember::ForgetPick::Last`]: no `about` heard where the line
/// asks to forget), so an `about` of `""`, `[]` or an unheard guess is bare
/// too (row 8654 L2 at 6c76c3257f, lamp-06c1: the model's `about` of 0
/// words was taken as named and the hold let it go with no line). No
/// `about` at all stays bare on a line that is only a yes ("Yes, please."),
/// as before.
fn bare_forget(call: &net::ToolCall, said: &str) -> bool {
    call.name == crate::remember::FORGET
        && call.args.get("source_id").is_none_or(Value::is_null)
        && (call.args.get("about").is_none_or(Value::is_null)
            || matches!(
                crate::remember::pick_forget(
                    &lamp_gemini::ToolCall {
                        id: call.id.clone(),
                        name: call.name.clone(),
                        args: call.args.clone(),
                    },
                    Some(said),
                    &crate::remember::Recent::default(),
                ),
                crate::remember::ForgetPick::Last
            ))
}

/// [`HeldForgets::kept`]: whose keep, in which session and request, its
/// id, and when.
struct FaceKept {
    session: u64,
    person: String,
    request: u64,
    id: u64,
    at: Instant,
}

/// With `LAMP_ONE_FACE_FORGETS_ON_YES`, after the second route ran `call`
/// in `request` and was told `told`: a plain new keep (`remember`, not a
/// correction, not one the store had already, with its id told) on a line
/// theirs by their own face alone in view (`ScopeLease::in_view_by_one_face`)
/// is marked as theirs ([`HeldForgets::kept`]). As the memory route's own
/// mark (`tools::ONE_FACE_KEPT`), any memory call but a bare forget ends
/// it, in the keep's own request too: after a recall or a forget by what
/// or which, "that" may be something else.
fn mark_kept_by_face(
    shared: &Shared,
    (request, said): (u64, &str),
    call: &net::ToolCall,
    told: &Value,
    scope: Option<&crate::memory_scope::ScopeLease>,
) {
    if !one_face_forgets_on_yes() || !crate::remember::is_tool(&call.name) {
        return;
    }
    let bare = bare_forget(call, said);
    let asker = scope
        .filter(|lease| {
            call.name == crate::remember::REMEMBER
                && !crate::remember::corrects(&call.name, &call.args)
                && lease.in_view_by_one_face()
        })
        .and_then(|lease| {
            let asker = keep_asker(Some(lease))?;
            (lease.kept_by_one_face().as_deref() == Some(asker.1.as_str())).then_some(asker)
        });
    let kept = told["remembered"] == true
        && told.get("replaced").is_none_or(Value::is_null)
        && told["existing"] != true
        && told["note"] != crate::remember::ALREADY_KEPT;
    let id = told["id"].as_u64().filter(|_| kept);
    let Ok(mut hold) = shared.held_forget.lock() else {
        return;
    };
    // Any memory call but a bare forget ends it, its own request included
    // (El's P2 1 at 6c76c3257f: a recall after the keep in the same
    // request, as the memory route's mark ends then too); a plain keep
    // then sets it anew.
    if !bare {
        hold.kept = None;
    }
    if let (Some((session, person)), Some(id)) = (asker, id) {
        hold.kept = Some(FaceKept {
            session,
            person,
            request,
            id,
            at: (shared.clock)(),
        });
    }
}

/// The keep a bare forget in `request`, on a line `asker`'s by their face
/// alone in view, is about: `(its request, its id)`, by the memory route's
/// mark (`tools::one_face_kept_why`), or else by the second route's own
/// ([`HeldForgets::kept`]: the same session and person, an earlier
/// request, within `remember::HELD_FORGET_FOR`), then `true`. `Err` with
/// the memory route's reason, in machine words, when neither has it.
fn face_kept_id(
    shared: &Shared,
    lease: &crate::memory_scope::ScopeLease,
    asker: &HeldAsker,
    request: u64,
) -> Result<((u64, u64), bool), &'static str> {
    let why = match crate::tools::one_face_kept_why(lease.key(), &asker.1) {
        Ok(kept) => return Ok((kept, false)),
        Err(why) => why,
    };
    let now = (shared.clock)();
    shared
        .held_forget
        .lock()
        .ok()
        .and_then(|hold| {
            hold.kept
                .as_ref()
                .filter(|kept| {
                    kept.session == asker.0
                        && kept.person == asker.1
                        && kept.request < request
                        && now.saturating_duration_since(kept.at)
                            <= crate::remember::HELD_FORGET_FOR
                })
                .map(|kept| ((kept.request, kept.id), true))
        })
        .ok_or(why)
}

/// A line's request, the faces seen speaking it, and the known person's
/// name with their face's id ([`HeldForgets::sight`]).
type SightRead = (
    u64,
    crate::speaking_faces::Speakers,
    Option<(String, String)>,
);

/// Every function that reads or writes someone's memory, their rules or
/// their face, or grants something as them, never declared to or run for a
/// line held only by a known face's gap (the reviewer's P2s on #2449 and
/// #2616): it may not be theirs. That is every function the memory runs
/// ([`crate::remember::is_tool_with`]), and every one of the eyes' that
/// keeps, forgets or says yes for someone. The legacy visitor permission
/// names still follow these guards when called without being offered.
/// A refusal grants nothing, whoever says it.
const MEMORY_CALLS: &[&str] = &[
    crate::remember::RECALL,
    crate::remember::REMEMBER,
    crate::remember::FORGET,
    crate::remember::FORGET_EVERYTHING,
    crate::rules::KEEP_RULE,
    crate::rules::FORGET_RULE,
    crate::rules::LIST_RULES,
    crate::known_faces::REMEMBER,
    crate::known_faces::FORGET,
    crate::known_faces::TELL,
    crate::photo_faces::YES,
];

/// [`MEMORY_CALLS`] but `remember`: what a carried line that saves
/// (`LAMP_CONVERSATION_CARRIED_SAVES`, `ScopeLease::saves_carried`) is still
/// refused. Only a keep of its own words: no read, forget, rule, face or yes.
const MEMORY_CALLS_BUT_REMEMBER: &[&str] = &[
    crate::remember::RECALL,
    crate::remember::FORGET,
    crate::remember::FORGET_EVERYTHING,
    crate::rules::KEEP_RULE,
    crate::rules::FORGET_RULE,
    crate::rules::LIST_RULES,
    crate::known_faces::REMEMBER,
    crate::known_faces::FORGET,
    crate::known_faces::TELL,
    crate::photo_faces::YES,
];

/// The eyes' functions a line held only by a gap may still call: refusals,
/// which grant nothing ([`MEMORY_CALLS`]).
#[cfg(test)]
const HELD_REFUSALS: &[&str] = &[crate::known_faces::DONT_TELL, crate::photo_faces::NO];

/// The calls a line someone's by the one-face rule with
/// `LAMP_PERSON_SCOPE_ONE_FACE_READS` never runs
/// (`ScopeLease::forgets_need_mouth`): every forget (one thing, everything,
/// a face, a rule), every yes granted as them, and their standing rules
/// (kept, listed or forgotten). Nothing saw the mouth say it, and a forget
/// is not undone (the memory owner, 16:49 on #5385). The lone face counts
/// for saving and recall only ("apply it" 16:43, the PM's reading 16:46):
/// a rule told to every later session of theirs acts for them beyond that
/// (the privacy read's P2 on #5592), and so does a role (`set_role`,
/// `end_role`, `LAMP_MEMORY_ROLE`): a guest off camera would end or replace
/// the owner's standing role (the privacy read on #5385). A `remember`
/// correcting a kept thing
/// (`replaces`) and a reminder's cancel or snooze are refused too
/// ([`one_face_refuses`]).
const ONE_FACE_REFUSED: &[&str] = &[
    crate::remember::FORGET,
    crate::remember::FORGET_EVERYTHING,
    crate::known_faces::FORGET,
    crate::rules::KEEP_RULE,
    crate::rules::LIST_RULES,
    crate::rules::FORGET_RULE,
    crate::remember::role::SET_ROLE,
    crate::remember::role::END_ROLE,
    crate::known_faces::TELL,
    crate::photo_faces::YES,
];

/// The reminder calls that change someone's reminders. On a one-face-read
/// line they run only with `LAMP_ONE_FACE_REMINDERS` on, whose cancel risk
/// the memory owner accepted on 4 Nov (`tools::schedule_whose`).
const ONE_FACE_REMINDER_CHANGES: [&str; 3] = [
    "cancel_reminder",
    "snooze_reminder",
    lamp_actions::schedule::MOVE,
];

/// What such a call is told instead of running ([`ONE_FACE_REFUSED`]).
pub(crate) const ONE_FACE_FORGET: &str =
    "Nothing was forgotten or changed. Say it again when only you are in front of me.";

/// Whether the call `name` with `args` is refused on a line someone's by
/// the one-face rule with `LAMP_PERSON_SCOPE_ONE_FACE_READS`, with
/// `reminders` the `LAMP_ONE_FACE_REMINDERS` switch: [`ONE_FACE_REFUSED`],
/// a `remember` that corrects a kept thing (a correction retires the old
/// fact, so it is destructive like a forget), and a reminder's cancel or
/// snooze unless `reminders`. A plain new keep still runs.
fn one_face_refuses(name: &str, args: &Value, reminders: bool) -> bool {
    ONE_FACE_REFUSED.contains(&name)
        || crate::remember::corrects(name, args)
        || (!reminders && ONE_FACE_REMINDER_CHANGES.contains(&name))
}

/// Whether `call` is refused on this scope by the one-face rule
/// ([`one_face_refuses`]), by every runner.
///
/// A line from a name the eyes hold (`LAMP_FACE_STICKY`,
/// `ScopeLease::sticky_held`) is refused all of them, the single-item yes
/// (#5627) included: a held identity never runs a forget, correction or
/// rule. Only the lamp's own take-back of its own keep still runs.
fn one_face_refused(scope: Option<&crate::memory_scope::ScopeLease>, call: &net::ToolCall) -> bool {
    scope.is_some_and(|scope| {
        scope.sticky_held()
            || (scope.forgets_need_mouth()
                && !(call.name == crate::remember::FORGET && scope.agreed_forget(&call.args))
                // The held run of the `forget_everything`, `forget_my_face`
                // or correction their yes agreed to, by their face alone in
                // view (`LAMP_ONE_FACE_FORGETS_ON_YES`): only that call.
                && !(one_face_forgets_on_yes() && scope.held_yes_agreed(&call.name, &call.args)))
    }) && one_face_refuses(
        &call.name,
        &call.args,
        crate::tools::schedule_whose::one_face_on(),
    )
}

/// What a memory call on a gap-held line is told instead of running.
const HELD_MEMORY_CALL: &str = "I can't see who is talking just now, so I can't look up, keep or forget anything, or take a yes, for anyone. Say so, and ask them to come back where I can see them.";

/// Whether this turn's scope is a known face's kept only by its held gap
/// (the short face hold): someone who left within 12 s of the lamp's last
/// answer to them may not be the one speaking, so the line is answered from
/// the conversation as it stood: no recall or search, no memory hits, and no
/// held forget run on it (the first builder's 22:10 and 01:43 on #2265).
fn held_by_gap(scope: Option<&crate::memory_scope::ScopeLease>) -> bool {
    scope
        .and_then(crate::memory_scope::ScopeLease::scope)
        .is_some_and(crate::memory_scope::ScopeSnapshot::held)
}

/// With `LAMP_MEMORY_EVENTS` ([`Engine::asking_after_events`], the first
/// builder on #2805, 22 Oct 20:28, and on #2602, 22 Oct 22:17): the line a
/// spoken request's own instructions get for the person's dated follow-up,
/// asked after the session's note is read, off the runtime's thread (whose
/// turn it is may read the face file). Never for a line held only by a
/// gap, which may be someone else's.
async fn event_line(
    shared: &Shared,
    request: u64,
    words: &str,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> Option<String> {
    let note = shared.event_turn.clone().filter(|_| !held_by_gap(scope))?;
    let (words, lease) = (words.to_owned(), scope.cloned());
    let line = tokio::task::spawn_blocking(move || note(request, &words, lease.as_ref()))
        .await
        .ok()
        .flatten()?;
    eprintln!(
        "lamp-voice second: request {request}: they only greeted, and the model is told to ask now how their dated follow-up went"
    );
    Some(line)
}

/// How many requests begun over the lamp's answer are kept for
/// [`Shared::begun_over`]: a turn asks its chat soon after its line begins.
const BEGUN_OVER_KEPT: usize = 8;

/// How many lines the one rule let out are kept for
/// [`Shared::words_let_out`] (the call rule): words are carried for a
/// held line only within [`CARRY_WITHIN`] of being cut, a few lines at most.
const LET_OUT_KEPT: usize = 16;

impl Shared {
    /// `request` began over the lamp's audible answer: kept, with
    /// `LAMP_CUT_IN_PROMPT_LOG`, for its turn's prompt block.
    fn begun_over_the_lamp(&self, request: u64) {
        if !self.prompt_log {
            return;
        }
        if let Ok(mut begun) = self.begun_over.lock() {
            if begun.len() == BEGUN_OVER_KEPT {
                begun.pop_front();
            }
            begun.push_back(request);
        }
    }

    /// Whether `request`'s turn journals its prompt: the switch on and the
    /// line begun over the lamp's audible answer.
    fn logs_prompt_of(&self, request: u64) -> bool {
        self.prompt_log
            && self
                .begun_over
                .lock()
                .is_ok_and(|begun| begun.contains(&request))
    }

    /// The journal block for one chat request of a cut-in's turn
    /// ([`crate::cut_in_prompt_log`]), unless private or muted now.
    fn log_prompt(&self, (request, round): (u64, usize), messages: &[Message], told: ChatTold) {
        // As the chat is sent ([`LettingGo`]).
        let messages = forgotten_notes_let_go(messages.to_vec());
        let private = self.private_now.load(Ordering::SeqCst);
        let asked = crate::cut_in_prompt_log::Asked {
            request,
            round,
            measured: (!private)
                .then(|| self.services.measured(&messages, told))
                .flatten(),
            messages: &messages,
        };
        if let Some(block) = crate::cut_in_prompt_log::told(true, true, private, &asked) {
            eprintln!("{block}");
        }
    }
}

/// The turn's chat: every function, or none of memory's for a line held
/// only by a gap ([`held_by_gap`]).
fn chat_for(
    shared: &Shared,
    scope: Option<&crate::memory_scope::ScopeLease>,
    messages: Vec<Message>,
) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
    match withheld(scope) {
        [] => shared.services.chat(messages),
        without => shared.services.chat_without(messages, without),
    }
}

/// `messages` as each chat is asked, every round and every try: a waiting
/// write's note whose write a forget or a privacy change has dropped since
/// it was taken is let go (`services::waiting_note_stands`; Reviewer-two's
/// HOLDs at `285f844b9e` and `6be2fc0fc7`: a forget between a turn's
/// rounds still reached the chat).
fn forgotten_notes_let_go(mut messages: Vec<Message>) -> Vec<Message> {
    messages.retain(|message| {
        message.role != "system"
            || message
                .words()
                .is_none_or(crate::services::waiting_note_stands)
    });
    messages
}

/// The engine's services with [`forgotten_notes_let_go`] on every chat's
/// messages as it is asked through `chat`, `chat_only` or `chat_without`.
struct LettingGo(Arc<dyn Services>);

impl Services for LettingGo {
    fn agent_route(&self) -> bool {
        self.0.agent_route()
    }
    fn agent_chat(
        &self,
        words: String,
    ) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
        self.0.agent_chat(words)
    }
    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        self.0.listen()
    }
    fn chat(
        &self,
        messages: Vec<Message>,
    ) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
        self.0.chat(forgotten_notes_let_go(messages))
    }
    fn chat_only(
        &self,
        messages: Vec<Message>,
        only: &'static [&'static str],
    ) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
        self.0.chat_only(forgotten_notes_let_go(messages), only)
    }
    fn chat_without(
        &self,
        messages: Vec<Message>,
        without: &'static [&'static str],
    ) -> futures_util::stream::BoxStream<'static, net::Result<ChatEvent>> {
        self.0
            .chat_without(forgotten_notes_let_go(messages), without)
    }
    fn declares(&self, messages: &[Message], without: &[&str], name: &str) -> Option<bool> {
        self.0.declares(messages, without, name)
    }
    fn forced(&self, messages: &[Message], without: &[&str]) -> Option<Option<&'static str>> {
        self.0
            .forced(&forgotten_notes_let_go(messages.to_vec()), without)
    }
    fn measured(&self, messages: &[Message], told: ChatTold) -> Option<(usize, usize)> {
        self.0
            .measured(&forgotten_notes_let_go(messages.to_vec()), told)
    }
    fn speak(
        &self,
        text: String,
    ) -> futures_util::stream::BoxStream<'static, net::Result<Vec<i16>>> {
        self.0.speak(text)
    }
    fn speak_for(
        &self,
        text: String,
        turn: net::Turn,
    ) -> futures_util::stream::BoxStream<'static, net::Result<Vec<i16>>> {
        self.0.speak_for(text, turn)
    }
    fn spoken(&self, request: u64) {
        self.0.spoken(request);
    }
    fn sees(&self) -> bool {
        self.0.sees()
    }
    fn warm(&self) -> BoxFuture<'static, ()> {
        self.0.warm()
    }
    fn open_speech_ahead(&self, request: u64) {
        self.0.open_speech_ahead(request);
    }
    fn turn_begins(&self) {
        self.0.turn_begins();
    }
    fn link_back(&self) {
        self.0.link_back();
    }
}

/// How [`chat_for`] tells a chat its functions.
fn told_for(scope: Option<&crate::memory_scope::ScopeLease>) -> ChatTold {
    match withheld(scope) {
        [] => ChatTold::Every,
        without => ChatTold::Without(without),
    }
}

/// The functions [`chat_for`] leaves out for this scope: every memory call
/// for a held line, but `remember` for a carried one that saves
/// (`LAMP_CONVERSATION_CARRIED_SAVES`), whose keep [`answer`] holds for the
/// carried person's yes ([`hold_carried_keep`]) and no runner ever writes.
fn withheld(scope: Option<&crate::memory_scope::ScopeLease>) -> &'static [&'static str] {
    if !held_by_gap(scope) {
        &[]
    } else if scope.is_some_and(|lease| lease.saves_carried().is_some()) {
        MEMORY_CALLS_BUT_REMEMBER
    } else {
        MEMORY_CALLS
    }
}

/// Whether a memory call `name` is refused on this scope, by every runner
/// ([`run_tool`] and [`answer`]'s): every memory call on a held line, the
/// `remember` of a carried one that saves among them, which is held for a
/// yes before it gets here, never written from a held scope.
fn memory_refused(scope: Option<&crate::memory_scope::ScopeLease>, name: &str) -> bool {
    held_by_gap(scope) && MEMORY_CALLS.contains(&name)
}

/// A carried line's `remember` (`LAMP_CONVERSATION_CARRIED_SAVES`,
/// `ScopeLease::saves_carried`), held for the carried person's own yes, in
/// memory only, never written or journalled while it waits (the first
/// builder's call on #4508, with Reviewer-three's 14:46: their face in view
/// is not enough, as it is in view while a guest speaks off camera). Held
/// as a forget is ([`hold_forget`]), so the same rules let it go: only a
/// plain yes on the next spoken turn, from the same session's person,
/// within `remember::HELD_FORGET_FOR`, with their face seen saying it and
/// no other, or with `LAMP_KEEP_QUIETLY_ONE_FACE` on a line theirs by the
/// face-in-view rule, no face seen saying it ([`take_held_forget`]); the
/// conversation's end, a forget, another face or anything else drops it.
/// Only where the eyes read speaking: without them nothing is held. What
/// the model is told.
fn hold_carried_keep(
    shared: &Shared,
    (request, said): (u64, &str),
    heard: bool,
    call: &net::ToolCall,
    scope: &crate::memory_scope::ScopeLease,
    person: &str,
) -> Value {
    let holding = (heard && shared.forget_sight.is_some()).then(|| {
        hold_forget(
            shared,
            request,
            call,
            (scope.key().session, person.to_owned()),
            (shared.clock)(),
        )
    });
    match holding {
        Some(Holding::Held) => {
            // The line's own heard words go with the hold: their yes keeps
            // those, never the yes's words.
            if let Ok(mut hold) = shared.held_forget.lock()
                && let Some(held) = hold.held.as_mut().filter(|held| held.request == request)
            {
                held.line = Some(said.to_owned());
            }
            crate::remember::held_keep_told()
        }
        _ => {
            eprintln!(
                "lamp-voice second: request {request}: a carried line's keep is not held: nothing kept (LAMP_CONVERSATION_CARRIED_SAVES)"
            );
            serde_json::json!({"remembered": false, "error": crate::remember::HELD_KEEP_REFUSED})
        }
    }
}

/// The same-voice check's hook (#4339's follow-up): whether the voice of
/// `request`'s line is the held keep's person's, from their last line seen
/// speaking. It would let their yes release a carried line's held keep
/// ([`take_held_forget`]) when the eyes did not see them say it. Not built
/// yet: never.
fn same_voice_releases(_held: &HeldForget, _request: u64) -> bool {
    false
}

/// Whom a turn's forget is held for, or whose yes runs one: the admitted
/// request's session and known person. None with nobody known (the room)
/// or no admitted scope: a forget isn't undone, so it takes no anonymous
/// yes, and such a turn is told to ask in words, as without the hold.
fn forget_asker(scope: Option<&crate::memory_scope::ScopeLease>) -> Option<(u64, String)> {
    // A scope held only by a known face's gap runs no one's forget: a yes
    // from out of the picture may not be theirs (the first builder's 01:43
    // on #2265).
    if held_by_gap(scope) {
        return None;
    }
    let scope = scope?;
    // Nor a line theirs only by their face alone in view
    // (`LAMP_PERSON_SCOPE_ONE_FACE_READS`): nothing saw them say it, so it
    // holds no forget, and its ask is no ask just before (the memory owner,
    // 16:49 on #5385).
    if scope.forgets_need_mouth() {
        return None;
    }
    let person = scope.scope()?.person()?.to_owned();
    Some((scope.key().session, person))
}

/// Whom a keep of this turn was made for, for its own next round's doubt
/// to take it back (`LAMP_MEMORY_DOUBT_UNDOES`, C37): [`forget_asker`], or
/// on a line its person's by their face alone in view
/// (`LAMP_PERSON_SCOPE_ONE_FACE_READS`) that line's own person, since the
/// lamp undoing its own keep a moment old forgets nothing they had (the
/// memory owner's call A, 11 Nov). Never on a line held only by a gap.
fn keep_asker(scope: Option<&crate::memory_scope::ScopeLease>) -> Option<(u64, String)> {
    if held_by_gap(scope) {
        return None;
    }
    let scope = scope?;
    let person = scope.scope()?.person()?.to_owned();
    Some((scope.key().session, person))
}

/// A held call's person: their session and known person ([`forget_asker`],
/// [`keep_asker`]).
type HeldAsker = (u64, String);

/// [`not_theirs`]'s reason for a line no one is known on.
const NO_ONE_KNOWN: &str = "not the same person: no one known on the line";

/// [`not_theirs`]'s reason for the same person in a later session.
const LATER_SESSION: &str = "not the same person: theirs, in a later session";

/// [`not_theirs`]'s reason for another known person.
const ANOTHER_PERSON: &str = "not the same person: another person";

/// A held yes's reason for coming past its time.
const TOO_LATE: &str = "too late";

/// Why a yes is not the held call's person's, as the journal says it, or
/// none when it is: no known person on the line (none admitted, a gap, a
/// cold face cache), the same person in a later session, or another
/// person. Each starts "not the same person", so old greps still match
/// (Thirteen's row on #5627: a dropped yes could not be told apart). Ids
/// are never said.
fn not_theirs(line: Option<&HeldAsker>, held: &HeldAsker) -> Option<&'static str> {
    match line {
        Some(line) if line == held => None,
        None => Some(NO_ONE_KNOWN),
        Some((_, person)) if *person == held.1 => Some(LATER_SESSION),
        Some(_) => Some(ANOTHER_PERSON),
    }
}

/// A one-face yes's lateness, then its person
/// ([`not_theirs`]): a late yes
/// reads as late, whoever the line is theirs by by then (Thirteen's row on
/// #5627, 42 s after the hold, journaled as "not the same person").
fn late_or_not_theirs(
    late: bool,
    line: Option<&HeldAsker>,
    held: &HeldAsker,
) -> Option<&'static str> {
    if late {
        Some(TOO_LATE)
    } else {
        not_theirs(line, held)
    }
}

/// What became of a held forget on a turn ([`take_held_forget`]).
enum Taken {
    /// Nothing held, or dropped: nothing runs and nothing is told (but see
    /// [`Taken::Unseen`], [`Taken::Unknown`] and [`Taken::NotTheirs`]).
    Nothing,
    /// Their yes runs exactly this call, with a carried keep's heard line
    /// ([`HeldForget::line`]), and whether it is a one-face line's named
    /// forget the lamp asked about ([`HeldForget::one_face`]).
    Runs(net::ToolCall, Option<String>, bool),
    /// A yes that would have run it, but the eyes did not see the held
    /// person's face say it (`LAMP_EYES_SPEAKING=on`, #2377): dropped, and
    /// the model is told the yes did not count.
    Unseen(String),
    /// A held forget's plain yes on a line no one is known on (no face, an
    /// unknown face, a carried line; #7454), too late or theirs in a later
    /// session (#7478): dropped, it is kept, and
    /// the model is told the yes did not count and that they may say it
    /// facing the lamp ([`crate::remember::unknown_yes_told`], #7454).
    Unknown(String),
    /// A one-face line's named forget the lamp asked about, on a later line
    /// that may be their yes (theirs, in time, seen saying it or in the
    /// private room): whether it is a yes is the model's to judge, with no
    /// yes word list (the owner's 13 Nov rule; the first builder's ruling
    /// on leg (e) of #7960's ROW, where "Lamp, yes." heard as "Loan. Yes."
    /// lost the forget). The model's `forget` on this line, naming nothing
    /// else, runs exactly this call ([`agreed_forget_call`]); no such call
    /// runs nothing and it is kept.
    Agrees(net::ToolCall),
    /// A held forget's yes from another known person, dropped: the model is
    /// told it was not theirs to give and nothing was forgotten, naming
    /// nothing of what was held ([`crate::remember::not_theirs_told`],
    /// #7478).
    NotTheirs,
    /// A held one-face forget's line dropped (not seen saying it, from no
    /// one known, too late, theirs in a later session or another person's),
    /// so nothing
    /// runs, and the note is told only if the model's round on this line
    /// calls that forget, by [`Taken::Agrees`]'s door (#7971), as the
    /// call's answer; a line it answers with no such call is told nothing
    /// (the Reviewer-lead's P2 on #7490: an hour-late "good morning" was
    /// told to ask about the old forget again).
    OnForget(net::ToolCall, String),
    /// A held keep's answer that was neither a yes nor a no
    /// (`known_faces::unclear_answer_to_keep`): held on for this turn, which
    /// the model is told to ask once more ([`crate::remember::KEEP_ASKED_AGAIN`]).
    AskAgain,
    /// A held one-face forget's answer that is only a no
    /// ([`OneFaceAnswer::OnlyNo`], #8185): dropped, it is kept, and the
    /// lamp says [`crate::remember::KEPT_IT_LINE`] itself with no model
    /// round ([`kept_line_clip`]). Where that line is not rendered ahead in
    /// the owner's language, as [`Taken::OnForget`] with the said-no note,
    /// told to the model beside the line too.
    KeptAtOnce(net::ToolCall, String),
}

/// What a held forget `name` dropped for `why` tells the model (#7478): a
/// yes too late, from no one known or theirs in a later session is told
/// that nothing was forgotten and it is still kept
/// ([`crate::remember::unknown_yes_told`]); another known person's yes, on
/// `line` (a late one judged by whose it is too), only that it was not
/// theirs to give, naming nothing of what was held
/// ([`crate::remember::not_theirs_told`]). Any other drop (no yes, a
/// turn the lamp wrote) and a held keep's are told nothing.
fn dropped_yes(name: String, why: &str, line: Option<&HeldAsker>, held: &HeldAsker) -> Taken {
    if name == crate::remember::REMEMBER {
        return Taken::Nothing;
    }
    if why == ANOTHER_PERSON || (why == TOO_LATE && not_theirs(line, held) == Some(ANOTHER_PERSON))
    {
        return Taken::NotTheirs;
    }
    match why {
        TOO_LATE | NO_ONE_KNOWN | LATER_SESSION => Taken::Unknown(name),
        _ => Taken::Nothing,
    }
}

/// A dropped one-face yes is reported only when the model calls that forget.
/// A late line from no one known names neither the kind of thing held nor its call.
fn dropped_on_forget(
    call: net::ToolCall,
    why: &str,
    line: Option<&HeldAsker>,
    held: &HeldAsker,
) -> Taken {
    let said = crate::remember::THAT_YES;
    let note = match dropped_yes(call.name.clone(), why, line, held) {
        Taken::NotTheirs => crate::remember::not_theirs_told(said),
        Taken::Unknown(_) if why == TOO_LATE && line.is_none() => {
            crate::remember::unknown_late_told(said)
        }
        Taken::Unknown(name) => crate::remember::unknown_told(&name, said),
        _ => return Taken::Nothing,
    };
    Taken::OnForget(call, note)
}

impl Taken {
    /// What the model is told of this, if anything ([`answer`]).
    fn told(&self) -> Option<String> {
        match self {
            Taken::Unseen(name) => Some(crate::remember::unseen_yes_told(name)),
            Taken::Unknown(name) => Some(crate::remember::unknown_yes_told(name)),
            Taken::NotTheirs => Some(crate::remember::not_theirs_told(crate::remember::THAT_YES)),
            Taken::AskAgain => Some(crate::remember::KEEP_ASKED_AGAIN.to_owned()),
            // Told only on the model's forget call ([`told_on_forget`]).
            Taken::Nothing
            | Taken::Runs(..)
            | Taken::Agrees(_)
            | Taken::OnForget(..)
            | Taken::KeptAtOnce(..) => None,
        }
    }
}

/// Whether a yes of any kind is held for the person's next words: a keep or
/// a forget ([`HeldForget`]), a setup face save ([`HeldSave`]), a face
/// added from a photo asked about and not yet answered (`photo_asked_at`,
/// within `photo_faces::ANSWER_WITHIN`: "Shall I remember you?" said, and
/// the lamp said something else after it), a face
/// rename held or asked ([`held_rename::waits`]), a skill's write or task
/// yes (`skill_write_yes::awaited`, which `skill_task_yes` waits through),
/// a made skill's clash waiting for their choice, an agent task read back
/// for `confirm_agent_task` (`agent_tasks::awaits_yes`), or a write waiting
/// for its send: the voice's own mail read back (#6009) or a skill run's
/// held write (`run_write_yes`, `services::write_waits`; Heron's P2 on
/// #6842). A line said then is
/// never read for a skill by its name or its asks
/// ([`crate::skill_named`], Thirteen's P1 on #6842).
fn a_yes_held(shared: &Shared) -> bool {
    let now = std::time::Instant::now();
    shared
        .held_forget
        .lock()
        .is_ok_and(|hold| hold.held.is_some())
        || shared.held_save.lock().is_ok_and(|hold| hold.is_some())
        || shared.photo_asked_at.lock().is_ok_and(|asked| {
            asked.is_some_and(|at| {
                now.saturating_duration_since(at) <= crate::photo_faces::ANSWER_WITHIN
            })
        })
        || held_rename::waits(shared)
        || crate::skill_write_yes::awaited(now)
        || crate::made_clash::awaited(now)
        || crate::agent_tasks::awaits_yes(now)
        || crate::services::write_waits(now)
}

/// How an answer to the one-face forget question is read (#8165), only
/// ever toward keeping: the model judges what it means (the owner's rule),
/// and the words here only stop a forget.
#[derive(Debug, PartialEq)]
enum OneFaceAnswer {
    /// A plain yes and nothing else (`agent_tasks::plain_yes_with`: "Yes.",
    /// "Yeah, go ahead.", "Okay lamp, please do."; #8185): it runs before
    /// round 1, as a one-face yes did before the model judged it
    /// ([`Taken::Runs`]), so it runs though the model calls no forget.
    PlainYes,
    /// Any other yes, or anything else: the model's forget call on the
    /// line, naming nothing else, runs it ([`Taken::Agrees`]).
    ModelsCall,
    /// A no with no forget word, or with every forget word negated ("No,
    /// don't forget it.", `known_faces::refuses`): kept, whatever the model
    /// calls.
    Refuses,
    /// A [`Self::Refuses`] that is only a no ("No.", "Lamp, no.", "No, keep
    /// it.", "No, don't forget it.", `known_faces::only_refuses`; #8185):
    /// kept, and answered by the lamp with no model round
    /// ([`Taken::KeptAtOnce`]).
    OnlyNo,
    /// Forget said and taken back in one line: a forget word negated and one
    /// not ("Forget it… no wait, don't delete it."). Kept, and asked once
    /// more.
    Unclear,
}

/// [`OneFaceAnswer`] of the line `said`, a plain yes only where the lamp's
/// question offered the forget alone (`offered_alone`,
/// [`HeldForget::offered_alone`]).
fn one_face_answer(said: &str, offered_alone: bool) -> OneFaceAnswer {
    if offered_alone && crate::agent_tasks::plain_yes_with(said, &[], &[]) {
        OneFaceAnswer::PlainYes
    } else if crate::known_faces::only_refuses(said) {
        OneFaceAnswer::OnlyNo
    } else if crate::known_faces::refuses(said) {
        OneFaceAnswer::Refuses
    } else if crate::remember::negates_a_forget(said) && crate::remember::forgets_unnegated(said) {
        OneFaceAnswer::Unclear
    } else {
        OneFaceAnswer::ModelsCall
    }
}

/// [`crate::remember::KEPT_IT_LINE`]'s clip, if it can be said now
/// ([`Taken::KeptAtOnce`]): in English, empty, said by the voice as the
/// turn's piece; in the owner's language, only its clip rendered ahead
/// ([`FixedClips`]).
fn kept_line_clip(shared: &Shared) -> Option<Vec<i16>> {
    match shared.language {
        None => Some(Vec::new()),
        Some(_) => shared.fixed_clips.kept(crate::remember::KEPT_IT_LINE),
    }
}

/// What a dropped one-face forget's note may name of the thing kept: its
/// subject in their words, only while no one else is in view, by the
/// private read-backs' gate (`services::owner_sees_alone`: the private
/// room, or the one face the eyes see; the person is already theirs here);
/// otherwise nothing.
fn kept_subject(held: &net::ToolCall) -> Option<&str> {
    (crate::person::private_room() || crate::services::owner_alone())
        .then(|| held.args["about"].as_str())
        .flatten()
}

/// What a held call's yes line is by the one-face rule
/// ([`take_held_forget`]): theirs by it at all (`ScopeLease::by_one_face`,
/// carried lines among them), and, with `LAMP_ONE_FACE_FORGETS_ON_YES` on,
/// its known person's for a yes with no face count and no mouth check
/// (`ScopeLease::theirs_for_a_yes`, the memory owner's call of 30 Nov on
/// #8654).
#[derive(Clone, Copy, Debug, Default)]
struct YesLine {
    by_one_face: bool,
    /// Theirs for a yes (`ScopeLease::theirs_for_a_yes`); the name is the
    /// old rule's, their face alone in view.
    in_view: bool,
}

impl YesLine {
    /// The line of `scope`, as the turn reads it.
    fn of(scope: Option<&crate::memory_scope::ScopeLease>) -> Self {
        Self {
            by_one_face: scope.is_some_and(crate::memory_scope::ScopeLease::by_one_face),
            in_view: one_face_forgets_on_yes()
                && scope.is_some_and(crate::memory_scope::ScopeLease::theirs_for_a_yes),
        }
    }
}

/// A line theirs by the one-face rule or not, never by their face alone in
/// view (a test's yes line).
impl From<bool> for YesLine {
    fn from(by_one_face: bool) -> Self {
        Self {
            by_one_face,
            in_view: false,
        }
    }
}

fn take_held_forget(
    shared: &Shared,
    request: u64,
    heard: bool,
    said: &str,
    (asker, line_person): (Option<&HeldAsker>, Option<&HeldAsker>),
    yes_line: impl Into<YesLine>,
    now: Instant,
) -> Taken {
    let yes_line = yes_line.into();
    let by_one_face = yes_line.by_one_face;
    let Ok(mut hold) = shared.held_forget.lock() else {
        return Taken::Nothing;
    };
    hold.latest = hold.latest.max(request);
    let sight = hold.sight.take();
    let Some(held) = hold.held.take() else {
        return Taken::Nothing;
    };
    // With `LAMP_ONE_FACE_FORGETS_ON_YES` (the memory owner's call of 30
    // Nov 15:2x on #8654, "keep it simple, single user experience"): this
    // yes line is its known person's (`ScopeLease::theirs_for_a_yes`), so
    // their yes counts with no face count and no mouth check: by sight or
    // by their face alone in view, whoever else is in view or seen
    // speaking. A carried, sticky, gap-held or narrowed line never is one,
    // and the yes is still theirs only ([`not_theirs`]).
    let face_yes_line = yes_line.in_view && one_face_forgets_on_yes();
    // A hold past its window and a grace (`remember::HELD_FORGET_GRACE`) is
    // let go silently: nothing runs, the thing stays kept, nothing is told,
    // and this line goes as a plain line, so a new ask long after is never
    // a late yes (the first builder on #7490).
    let window = if held.one_face {
        crate::remember::ONE_FACE_FORGET_YES_FOR
    } else {
        crate::remember::HELD_FORGET_FOR
    };
    if now.saturating_duration_since(held.at) > window + crate::remember::HELD_FORGET_GRACE {
        eprintln!(
            "lamp-voice second: request {request}: let go a held forget ({}, held in request {}): past its {} s and {} s of grace; this line is a plain line",
            held.call.name,
            held.request,
            window.as_secs(),
            crate::remember::HELD_FORGET_GRACE.as_secs()
        );
        return Taken::Nothing;
    }
    // A one-face line's named forget the lamp asked about once (#5627): only
    // a plain yes from the same session's person (`line_person`, whoever
    // the line is theirs by), within `remember::ONE_FACE_FORGET_YES_FOR`,
    // their face seen saying it, or in the private room on a line theirs by
    // their face alone in view. Too late or anyone else's keeps it. Whether
    // it is a yes is the model's ([`Taken::Agrees`]), but a no keeps it
    // whatever the model calls, and a line that says forget and takes it
    // back is asked once more ([`one_face_answer`], #8165).
    if held.one_face {
        let seen = shared.forget_sight.is_some()
            && sight.is_some_and(|(seen, speakers, known)| {
                seen == request
                    && crate::speaking_faces::seen_saying(&speakers, &held.asker.1, known)
            });
        let dropped = if !heard {
            Some("a turn the lamp wrote")
        } else if !held.asked {
            Some("the lamp did not ask about it")
        } else if held.request >= request {
            Some("not a later turn")
        } else if let Some(why) = late_or_not_theirs(
            now.saturating_duration_since(held.at) > crate::remember::ONE_FACE_FORGET_YES_FOR,
            line_person,
            &held.asker,
        ) {
            Some(why)
        } else if seen || (by_one_face && crate::person::private_room()) || face_yes_line {
            None
        } else {
            eprintln!(
                "lamp-voice second: request {request}: dropped a held one-face forget (held in request {}): their face was not seen saying the yes, outside the private room (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                held.request
            );
            // Told only if this line's round calls that forget (#7490).
            let note = crate::remember::unseen_yes_told(&held.call.name);
            return Taken::OnForget(held.call, note);
        };
        return match dropped {
            Some(why) => {
                eprintln!(
                    "lamp-voice second: request {request}: dropped a held one-face forget (held in request {}): {why}; it is kept",
                    held.request
                );
                // A line from no one known (#7454), too late or another
                // person's (#7478) is told, so the model never says it is
                // forgotten, but only if this line's round calls that
                // forget (#7490): any other line is told nothing.
                dropped_on_forget(held.call, why, line_person, &held.asker)
            }
            None => {
                let how = if seen {
                    "seen saying it"
                } else if by_one_face && crate::person::private_room() {
                    "the private room"
                } else {
                    "their face the one face in view"
                };
                match one_face_answer(said, held.offered_alone) {
                    OneFaceAnswer::ModelsCall
                        if !crate::agent_tasks::plain_yes_with(said, &[], &[]) =>
                    {
                        Taken::Nothing
                    }
                    answer @ (OneFaceAnswer::PlainYes | OneFaceAnswer::ModelsCall) => {
                        // A rejected reply must also intercept a matching model
                        // call. Otherwise an empty forget can reach the runner.
                        if crate::consent::Pending::new(
                            crate::consent::Kind::Forget,
                            held.request,
                            held.at,
                            crate::remember::ONE_FACE_FORGET_YES_FOR,
                            &held.call,
                        )
                        .take(request, now)
                        .is_none()
                        {
                            let note =
                                crate::remember::still_unclear_told(kept_subject(&held.call));
                            return Taken::OnForget(held.call, note);
                        }
                        if matches!(answer, OneFaceAnswer::PlainYes) {
                            Taken::Runs(held.call, None, true)
                        } else {
                            Taken::Agrees(held.call)
                        }
                    }
                    OneFaceAnswer::OnlyNo => {
                        eprintln!(
                            "lamp-voice second: request {request}: dropped a held one-face forget (held in request {}): their line is only a no ({how}); it is kept, and the lamp says so itself (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                            held.request
                        );
                        let note = crate::remember::said_no_told(kept_subject(&held.call));
                        Taken::KeptAtOnce(held.call, note)
                    }
                    OneFaceAnswer::Refuses => {
                        eprintln!(
                            "lamp-voice second: request {request}: dropped a held one-face forget (held in request {}): they said no ({how}); it is kept, whatever the model calls (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                            held.request
                        );
                        let note = crate::remember::said_no_told(kept_subject(&held.call));
                        Taken::OnForget(held.call, note)
                    }
                    OneFaceAnswer::Unclear if held.asked_again => {
                        eprintln!(
                            "lamp-voice second: request {request}: dropped a held one-face forget (held in request {}): asked once more, its answer still said forget and took it back ({how}); it is kept (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                            held.request
                        );
                        let note = crate::remember::still_unclear_told(kept_subject(&held.call));
                        Taken::OnForget(held.call, note)
                    }
                    OneFaceAnswer::Unclear => {
                        eprintln!(
                            "lamp-voice second: request {request}: held a one-face forget (held in request {}) on: its answer said forget and took it back ({how}); nothing runs, and the model's forget on this line asks once more (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                            held.request
                        );
                        // Its answer must ask about it again
                        // ([`settle_held_forget`]), and the next answer is
                        // judged as this one was, from now.
                        let call = held.call.clone();
                        hold.held = Some(HeldForget {
                            request,
                            at: now,
                            asked: false,
                            asked_again: true,
                            ..held
                        });
                        Taken::OnForget(call, crate::remember::FORGET_ASKED_AGAIN.to_owned())
                    }
                }
            }
        };
    }
    // A held keep's yes on a line theirs by the face-in-view rule
    // (`ScopeLease::by_one_face`: their known face the one face in view, or
    // the line carried and read as theirs, no face seen speaking it, no
    // other voice heard), with `LAMP_KEEP_QUIETLY_ONE_FACE`: the memory
    // owner's rule, "mouth detection only blocks the forget and nothing
    // else". Its person is the line's own (`line_person`), since such a
    // line holds no forget asker; another face seen speaking the yes is
    // never theirs. A held forget's yes is unchanged.
    // A held call's (`LAMP_ONE_FACE_FORGETS_ON_YES`, [`hold_on_face_yes`])
    // is never a carried line's keep: only [`face_yes_line`] lets it go
    // without the mouth.
    let keep_by_face = held.call.name == crate::remember::REMEMBER
        && !held.face_yes
        && by_one_face
        && crate::person::private_room()
        && !sight
            .as_ref()
            .is_some_and(|(seen, speakers, _)| *seen == request && !speakers.is_empty());
    // A call held for a yes by their face alone in view, on such a line: its
    // person is the line's own, as such a line holds no forget asker.
    let by_face = held.face_yes && face_yes_line;
    let asker = if keep_by_face || by_face {
        line_person
    } else {
        asker
    };
    let dropped = if !heard {
        Some("a turn the lamp wrote")
    } else if !held.asked {
        Some("the lamp did not ask about it")
    } else if held.request >= request {
        Some("not a later turn")
    } else if !(crate::known_faces::plain_agreement(said)
        || (held.call.name == crate::remember::REMEMBER
            && crate::known_faces::plain_agreement_to_keep(said)))
    {
        if held.call.name == crate::remember::REMEMBER
            && !held.asked_again
            && asker == Some(&held.asker)
            && now.saturating_duration_since(held.at) <= crate::remember::HELD_FORGET_FOR
            && crate::known_faces::unclear_answer_to_keep(said)
        {
            eprintln!(
                "lamp-voice second: request {request}: held a keep (held in request {}) on: its answer was neither a yes nor a no; the lamp asks once more",
                held.request
            );
            // This turn's answer must ask about it again
            // ([`settle_held_forget`]), and the next answer is judged as
            // this one was, from now.
            hold.held = Some(HeldForget {
                request,
                at: now,
                asked: false,
                asked_again: true,
                ..held
            });
            return Taken::AskAgain;
        }
        Some("not a plain yes")
    } else if let Some(why) = not_theirs(asker, &held.asker) {
        Some(why)
    } else if now.saturating_duration_since(held.at) > crate::remember::HELD_FORGET_FOR {
        Some(TOO_LATE)
    } else if held.call.name == crate::remember::REMEMBER
        && !by_face
        && shared.forget_sight.is_none()
    {
        // A carried line's keep is let go only on a yes their face is seen
        // saying ([`hold_carried_keep`]); a correction held for their yes by
        // their face alone in view needs no sight (`by_face`).
        Some("the eyes don't read who speaks")
    } else if keep_by_face || by_face {
        None
    } else if by_one_face {
        // A line theirs only by their face alone in view
        // (`LAMP_PERSON_SCOPE_ONE_FACE`) is no yes to a forget: nothing saw
        // them say it, and a forget is not undone.
        eprintln!(
            "lamp-voice second: request {request}: dropped a held forget ({}, held in request {}): their face was not seen saying the yes (LAMP_PERSON_SCOPE_ONE_FACE)",
            held.call.name, held.request
        );
        // Their forget, asked for when it was held: its talk goes (#10166).
        refused_forget_waits(&held.call.name);
        return Taken::Unseen(held.call.name);
    } else if shared.forget_sight.is_some()
        && !sight.is_some_and(|(seen, speakers, known)| {
            seen == request && crate::speaking_faces::seen_saying(&speakers, &held.asker.1, known)
        })
        && !(held.call.name == crate::remember::REMEMBER && same_voice_releases(&held, request))
    {
        eprintln!(
            "lamp-voice second: request {request}: dropped a held forget ({}, held in request {}): their face was not seen saying the yes",
            held.call.name, held.request
        );
        // Their forget, asked for when it was held: its talk goes (#10166).
        refused_forget_waits(&held.call.name);
        return Taken::Unseen(held.call.name);
    } else {
        None
    };
    match dropped {
        Some(why) => {
            eprintln!(
                "lamp-voice second: request {request}: dropped a held forget ({}, held in request {}): {why}",
                held.call.name, held.request
            );
            // A call held for a yes by their face says so in machine words
            // too (row 8654 L4): one still not asked when a later line takes
            // it is one whose turn was cut and never settled.
            if held.face_yes {
                eprintln!(
                    "lamp-voice second: request {request}: face-hold: dropped: {} ({}) (LAMP_ONE_FACE_FORGETS_ON_YES)",
                    if held.asked { "on_line" } else { "unfinished" },
                    held.call.name
                );
            }
            // A yes too late or not theirs is told (#7478).
            dropped_yes(held.call.name, why, asker, &held.asker)
        }
        None => {
            if keep_by_face {
                eprintln!(
                    "lamp-voice second: request {request}: their yes keeps the keep held in request {}: no face was seen saying it, their face the one face in view or the line carried (LAMP_KEEP_QUIETLY_ONE_FACE)",
                    held.request
                );
            }
            if by_face {
                eprintln!(
                    "lamp-voice second: request {request}: their plain yes runs the {} held in request {}: no face was seen saying it, their face the one face in view (LAMP_ONE_FACE_FORGETS_ON_YES)",
                    held.call.name, held.request
                );
            }
            // A call held for a yes by their face (seen saying it too) is
            // marked agreed by its held run, so it passes the one-face
            // refusal ([`one_face_refused`]) on a line theirs by one face.
            use crate::consent::{Kind, Pending};
            let kind = if held.call.name == crate::remember::REMEMBER {
                Kind::Keep
            } else {
                Kind::Forget
            };
            Pending::new(
                kind,
                held.request,
                held.at,
                crate::remember::HELD_FORGET_FOR,
                held.call,
            )
            .take(request, now)
            .map_or(Taken::Nothing, |call| {
                Taken::Runs(call, held.line, held.face_yes)
            })
        }
    }
}

/// What was played of a request's answer, when it is the answer the
/// thread holds as cut last (`crate::thread::Thread::cut_played`).
pub(crate) type CutWindow = Arc<dyn Fn(u64) -> Option<String> + Send + Sync>;

/// [`CutWindow`] for `request`: the test's, else the thread's.
fn cut_played(shared: &Shared, request: u64) -> Option<String> {
    match &shared.cut_window {
        Some(window) => window(request),
        None => crate::thread::THREAD
            .lock()
            .ok()
            .and_then(|thread| thread.cut_played(request)),
    }
}

/// What a held setup save reads of what was said.
pub(crate) type SaidWindow = Arc<dyn Fn() -> crate::known_faces::Said + Send + Sync>;

/// Whether onboarding's "who you are" is open, as a yes to the read-back
/// with no save called reads it ([`yes_save`]).
pub(crate) type SetupOpen = Arc<dyn Fn() -> bool + Send + Sync>;

/// How long a held setup save waits for the yes.
// One bound with the walk's: "who you are" stays open as long as a save is
// held (the Reviewer-lead's P3 on #5415).
const HELD_SAVE_FOR: Duration = Duration::from_micros(crate::onboarding::FACE_SAVE_HELD_US);

/// The first save at setup the eyes' check refused only for want of the
/// read-back's yes (`known_faces::refused_for_the_read_back`), held for the
/// same session's next spoken turn, as [`HeldForget`] is: on lamp-52e6, 5
/// Nov (#5391's check), the person said yes to "Walter. Have I got that
/// right?" and the model made no call, so no face was kept. On a plain yes
/// to the read-back (`known_faces::held_save_verdict`) the voice runs the
/// call itself, through the same runner and check as a model call; any
/// other next turn, another remember call, or [`HELD_SAVE_FOR`] drops it.
struct HeldSave {
    call: net::ToolCall,
    request: u64,
    session: Option<u64>,
    at: Instant,
}

fn said_window(shared: &Shared) -> crate::known_faces::Said {
    match &shared.said_window {
        Some(window) => window(),
        None => crate::thread::THREAD
            .lock()
            .map(|thread| thread.names_window(crate::known_faces::SAID_EXCHANGES))
            .unwrap_or_default(),
    }
}

/// Holds a setup save refused for the read-back's yes, in place of any.
fn hold_save(
    shared: &Shared,
    request: u64,
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) {
    if let Ok(mut held) = shared.held_save.lock() {
        eprintln!(
            "lamp-voice second: request {request}: held the setup face save for the yes to its read-back"
        );
        *held = Some(HeldSave {
            call: call.clone(),
            request,
            session: scope.map(|scope| scope.key().session),
            at: now,
        });
    }
}

/// Drops a held setup save, if any.
fn drop_held_save(shared: &Shared, request: u64, why: &str) {
    if let Ok(mut held) = shared.held_save.lock()
        && let Some(was) = held.take()
    {
        eprintln!(
            "lamp-voice second: request {request}: dropped the held setup face save (held in request {}): {why}",
            was.request
        );
        let_the_walk_go();
    }
}

/// Tells the walk a held setup save was let go, so "who you are" is no
/// longer kept open for it.
fn let_the_walk_go() {
    match crate::onboarding::file_from_environment() {
        Some(file) => crate::onboarding::face_save_let_go(&file),
        // Said, not silent: on lamp-52e6 the walk's file never reached this
        // worker and the step waited out the whole hold with no line to
        // show why (Fifth's row 6 on 10441, #5139).
        None => eprintln!(
            "lamp-voice second: the setup walk's file is not known here: the held face save's let-go is not posted"
        ),
    }
}

/// The held setup save request `request` runs, if any: only on the next
/// spoken turn of the same session, within [`HELD_SAVE_FOR`], when that
/// turn is a plain yes to the lamp's read-back. A turn the lamp wrote
/// leaves it as it is; any other turn drops it. A plain yes whose save is
/// dropped all the same (a second face seen saying it) comes back as
/// [`SetupSave::Dropped`] with why, for the model to be told: left
/// untold, it made up its own reason on lamp-52e6 (Fifth's run B on #5415, 5 Nov:
/// "I need to know who you are first"). It runs only on a yes to their
/// face (`known_faces::face_agreed`): a plain yes to the name said back
/// keeps it held and has the face question asked first
/// ([`SetupSave::AskFace`]).
fn take_held_save(
    shared: &Shared,
    request: u64,
    heard: bool,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) -> Option<SetupSave> {
    take_held_save_with(shared, request, heard, scope, now, let_the_walk_go)
}

fn take_held_save_with(
    shared: &Shared,
    request: u64,
    heard: bool,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
    release: impl FnOnce(),
) -> Option<SetupSave> {
    let mut hold = shared.held_save.lock().ok()?;
    let taken = hold.take();
    let (held, called) = match taken {
        Some(held) if !heard || held.request >= request => {
            *hold = Some(held);
            return None;
        }
        Some(held) => {
            drop(hold);
            (held, true)
        }
        // Nothing held: a plain yes to the face question the model called
        // no save for runs one all the same, at setup only, and a plain yes
        // to the name said back has that question asked ([`yes_save`]).
        None => {
            drop(hold);
            match yes_save(shared, request, heard, scope, now)? {
                Ok(save) => (save, false),
                Err(name) => {
                    eprintln!(
                        "lamp-voice second: request {request}: their yes to the read-back asks the face question before any setup face save"
                    );
                    return Some(SetupSave::AskFace(name));
                }
            }
        }
    };
    let seen_speaking = crate::speaking_faces::line_seen(request);
    let name = held
        .call
        .args
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let said = said_window(shared);
    let verdict = crate::known_faces::held_save_verdict(&name, &said);
    let plain_yes = verdict == crate::known_faces::HeldSaveVerdict::Runs;
    // A yes on a line held only by a face's gap, or carried in their
    // conversation (its scope held), is theirs with
    // `LAMP_KEEP_QUIETLY_ONE_FACE` by the face-in-view rule
    // ([`theirs_by_face`]): the memory owner's rule, "mouth detection only
    // blocks the forget and nothing else". On lamp-06c1 (18 Nov, request
    // 73) the owner's yes, their face the one face in view and the line
    // carried, dropped the save held in request 72 as a gap's line. The
    // scope's person must be the one the save keeps (Twelve's P3 on #7735):
    // known person B alone in view can't say the yes to A's held save.
    let save_by_face = held_by_gap(scope) && theirs_by_face(scope, request, &name);
    // Only a second face drops a plain yes the model should hear about.
    let mut told = false;
    let why = if now.saturating_duration_since(held.at) > HELD_SAVE_FOR {
        "too late"
    } else if held_by_gap(scope) && !save_by_face {
        "a line held only by a face's gap"
    } else if held.session.is_some() && scope.map(|scope| scope.key().session) != held.session {
        "not the same session"
    } else if seen_speaking
        .as_ref()
        .is_some_and(|line| line.speakers.len() > 1)
    {
        // The save stays the speaker's own: a second face seen speaking
        // the yes may be someone else's.
        told = plain_yes;
        "a second face seen at the yes"
    } else {
        // No face seen saying the yes, or none in view, still runs it (the
        // lead, 9 Nov: the owner may not face the lamp); the eyes then
        // keep nothing and the model is told why.
        match verdict {
            crate::known_faces::HeldSaveVerdict::Runs
                if !called || crate::known_faces::face_agreed(&name, &said) =>
            {
                use crate::consent::{Kind, Pending};
                let confirmation = if called {
                    Pending::new(Kind::Face, held.request, held.at, HELD_SAVE_FOR, held.call)
                } else {
                    Pending::read_back(Kind::Face, HELD_SAVE_FOR, held.call)
                };
                if let Some(call) = confirmation.take(request, now) {
                    if save_by_face {
                        let how = if seen_speaking
                            .as_ref()
                            .is_some_and(|line| !line.speakers.is_empty())
                        {
                            "their face was seen saying it"
                        } else {
                            "no face was seen saying it, their face the one face in view or the line carried"
                        };
                        eprintln!(
                            "lamp-voice second: request {request}: their yes to the face runs the setup face save on a line theirs by the face: {how} (LAMP_KEEP_QUIETLY_ONE_FACE)"
                        );
                    }
                    if called {
                        eprintln!(
                            "lamp-voice second: request {request}: their yes to the face runs the setup face save held in request {}",
                            held.request
                        );
                    } else {
                        eprintln!(
                            "lamp-voice second: request {request}: their yes to the face runs the setup face save no call asked for"
                        );
                    }
                    return Some(SetupSave::Runs(call));
                }
                told = called;
                "the reply did not confirm this face save"
            }
            // A yes to the name alone: the save waits on, for the yes to
            // the face question the model is now told to ask.
            crate::known_faces::HeldSaveVerdict::Runs
                if crate::known_faces::yes_to_the_read_back(&name, &said) =>
            {
                eprintln!(
                    "lamp-voice second: request {request}: their yes to the read-back asks the face question before the setup face save held in request {}",
                    held.request
                );
                if let Ok(mut hold) = shared.held_save.lock() {
                    *hold = Some(HeldSave { request, ..held });
                }
                return Some(SetupSave::AskFace(name));
            }
            crate::known_faces::HeldSaveVerdict::Runs => "not a plain yes to the face question",
            crate::known_faces::HeldSaveVerdict::Waits => "the lamp did not say the name back",
            crate::known_faces::HeldSaveVerdict::Drops => "not a plain yes to the read-back",
        }
    };
    if called {
        eprintln!(
            "lamp-voice second: request {request}: dropped the held setup face save (held in request {}): {why}",
            held.request
        );
        release();
    } else {
        // Nothing was held, so the walk was never told to wait for it.
        eprintln!(
            "lamp-voice second: request {request}: no setup face save on their yes to the face: {why}"
        );
    }
    told.then_some(SetupSave::Dropped(why))
}

/// The scoped line must belong to the same known person as the held save.
fn theirs_by_face(
    scope: Option<&crate::memory_scope::ScopeLease>,
    request: u64,
    name: &str,
) -> bool {
    let joined = crate::known_faces::letters_as_word(name);
    let saved = crate::known_faces::memory_person(joined.as_deref().unwrap_or(name));
    scope
        .and_then(crate::memory_scope::ScopeLease::scope)
        .and_then(crate::memory_scope::ScopeSnapshot::person)
        .is_some_and(|person| {
            person == saved
                && (crate::memory_scope::said_line(request).is_some_and(|(id, _)| id == person)
                    || crate::memory_scope::one_face_line(request).as_deref() == Some(person))
        })
}

/// What becomes of a setup face save on a turn ([`take_held_save`]).
enum SetupSave {
    /// Their yes to the face runs it, with no model call.
    Runs(net::ToolCall),
    /// A plain yes whose save is dropped all the same, and why, for the
    /// model to be told.
    Dropped(&'static str),
    /// Their plain yes to the name said back (the name here), before any
    /// yes to their face: the model is told to ask the face question, and
    /// the face waits for its yes (the first builder's HOLD on #5700).
    AskFace(String),
}

/// Notes that a face save kept a face now ([`yes_save`]).
fn note_face_kept(shared: &Shared, now: Instant) {
    if let Ok(mut kept) = shared.face_kept_at.lock() {
        *kept = Some(now);
    }
}

/// The setup face save a plain yes to their face runs when no save was
/// called for it, so the face no longer waits on the model (#5684, the
/// Walter trace: the model said "Now I'll take a quick look" with no call,
/// the face wait ended "who you are" with the name only, and its call a
/// request later kept nothing). Taken as a held one is, through the same
/// gates, runner and check as a model call: only on a spoken turn, while
/// onboarding's "who you are" is open, when this turn agrees to the face
/// kept under the name said back and agreed to (`known_faces::face_agreed`:
/// a plain yes to the face question after it, or a yes to the name that
/// asks for the face itself), and with no face kept within
/// [`HELD_SAVE_FOR`] (a save's step commits some seconds after it). A
/// plain yes to the name said back alone is no yes to the face (the first
/// builder's HOLD on #5700: setup asks "May I remember your face, so I
/// know you next time?" only after it): `Err` with the name, for the
/// model to ask that. The text is read first: the walk's small file only
/// on such a yes.
fn yes_save(
    shared: &Shared,
    request: u64,
    heard: bool,
    scope: Option<&crate::memory_scope::ScopeLease>,
    now: Instant,
) -> Option<Result<HeldSave, String>> {
    if !heard {
        return None;
    }
    // With `LAMP_FACE_NO_ASK` (the product owner's no-asks rule; the first
    // builder's ruling on #7810): a yes is no proof that the face in view
    // said the name, so it runs no save, and no face question is asked;
    // the face is kept only on the speaker's own proof
    // (`known_faces::run_speaker`), else the step ends with the name only.
    if shared.face_no_ask {
        return None;
    }
    let said = said_window(shared);
    let (name, face) = match crate::known_faces::face_agreed_name(&said) {
        Some(name) => (name, true),
        None => (crate::known_faces::read_back_name(&said)?, false),
    };
    let kept_lately = shared
        .face_kept_at
        .lock()
        .ok()
        .and_then(|kept| *kept)
        .is_some_and(|at| now.saturating_duration_since(at) <= HELD_SAVE_FOR);
    if kept_lately {
        return None;
    }
    let open = match &shared.setup_open {
        Some(open) => open(),
        None => crate::onboarding::file_from_environment()
            .is_some_and(|file| crate::onboarding::who_you_are_open(&file)),
    };
    if !open {
        return None;
    }
    if !face {
        return Some(Err(name));
    }
    Some(Ok(HeldSave {
        call: net::ToolCall {
            id: format!("yes-save-{request}"),
            name: crate::known_faces::REMEMBER.to_owned(),
            args: serde_json::json!({ "name": name }),
            extra: None,
        },
        request,
        session: scope.map(|scope| scope.key().session),
        at: now,
    }))
}

/// The answer of a save a held one already ran for `name` in `request`,
/// or within [`HELD_SAVE_FOR`] before it, for a model call after the yes:
/// never a second save, on the yes or a turn later (#5684: the model
/// called the save a request after the yes).
fn saved_already(shared: &Shared, request: u64, call: &net::ToolCall) -> Option<Value> {
    if call.name != crate::known_faces::REMEMBER
        || call.args.get("replace").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let name = call.args.get("name").and_then(Value::as_str)?.trim();
    let saved = shared.saved_by_hold.lock().ok()?;
    let (at, kept, _, when) = saved.as_ref()?;
    let recent = (shared.clock)().saturating_duration_since(*when) <= HELD_SAVE_FOR;
    ((*at == request || recent) && kept.eq_ignore_ascii_case(name))
        .then(|| serde_json::json!({"remembered": true, "note": crate::remember::ALREADY_KEPT}))
}

/// What came of holding a forget.
enum Holding {
    Held,
    /// One this turn already waits.
    OneWaits,
    /// A newer request has begun: nothing is held for this one.
    Stale,
}

fn hold_forget(
    shared: &Shared,
    request: u64,
    call: &net::ToolCall,
    asker: (u64, String),
    now: Instant,
) -> Holding {
    hold_forget_as(shared, request, call, asker, now, (false, false))
}

/// [`hold_forget`], with `one_face` as [`HeldForget::one_face`] and
/// `face_yes` as [`HeldForget::face_yes`].
fn hold_forget_as(
    shared: &Shared,
    request: u64,
    call: &net::ToolCall,
    asker: (u64, String),
    now: Instant,
    (one_face, face_yes): (bool, bool),
) -> Holding {
    let Ok(mut hold) = shared.held_forget.lock() else {
        return Holding::Stale;
    };
    if hold.latest != request {
        return Holding::Stale;
    }
    if let Some(held) = &hold.held {
        if held.request == request {
            return Holding::OneWaits;
        }
        eprintln!(
            "lamp-voice second: request {request}: dropped a held forget ({}, held in request {}): a new held call",
            held.call.name, held.request
        );
    }
    eprintln!(
        "lamp-voice second: request {request}: held a forget ({}) for their yes",
        call.name
    );
    hold.held = Some(HeldForget {
        call: call.clone(),
        request,
        asker,
        at: now,
        asked: false,
        line: None,
        asked_again: false,
        one_face,
        offered_alone: false,
        face_yes,
    });
    Holding::Held
}

/// Whether the model's `forget` call `args`, on a line saying `said`,
/// agrees to the one-face forget `held` ([`Taken::Agrees`]): it names
/// nothing else. A `source_id` other than the held one, or words of its own
/// that the line names ([`crate::remember::named_subject`]), make it that
/// other forget.
fn agreed_forget_call(held: &net::ToolCall, args: &Value, said: &str) -> bool {
    let other_id = args
        .get("source_id")
        .filter(|id| !id.is_null())
        .is_some_and(|id| *id != held.args["source_id"]);
    !other_id && crate::remember::named_subject(said).is_none()
}

/// [`Taken::Agrees`] on this round's `calls`: the first `forget` that
/// agrees ([`agreed_forget_call`]) becomes the held call, keeping its id,
/// marked agreed on `scope` so it runs as held
/// ([`crate::memory_scope::ScopeLease::agreed_forget`]); with none, the held
/// forget runs nothing and the kept thing stays.
fn agree_held_forget(
    request: u64,
    round: usize,
    said: &str,
    held: net::ToolCall,
    calls: &mut [net::ToolCall],
    scope: Option<&crate::memory_scope::ScopeLease>,
) {
    let agreed = calls.iter_mut().find(|call| {
        call.name == crate::remember::FORGET && agreed_forget_call(&held, &call.args, said)
    });
    match (agreed, scope, held.args["source_id"].as_u64()) {
        (Some(call), Some(scope), Some(id)) => {
            scope.mark_forget_agreed(&OneFaceForgetYes(()), id);
            call.args = held.args;
            eprintln!(
                "lamp-voice second: request {request} chat round {round}: the model's forget is their yes: the one-face forget held runs as held (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
            );
        }
        _ => eprintln!(
            "lamp-voice second: request {request} chat round {round}: dropped a held one-face forget: no forget on this line agrees to it; it is kept"
        ),
    }
}

/// [`Taken::OnForget`] on this round's `calls`: the id of the first call to
/// the dropped forget `held` that agrees to it ([`agreed_forget_call`], the
/// door of [`Taken::Agrees`], #7971), answered with the note and never run;
/// with none, nothing is told (the Reviewer-lead's P2 on #7490).
fn told_on_forget(
    request: u64,
    round: usize,
    said: &str,
    held: &net::ToolCall,
    calls: &[net::ToolCall],
) -> Option<String> {
    let call = calls
        .iter()
        .find(|call| call.name == held.name && agreed_forget_call(held, &call.args, said));
    match call {
        Some(call) => {
            eprintln!(
                "lamp-voice second: request {request} chat round {round}: {} not run: the held forget was dropped on this line; the model is told nothing was forgotten",
                call.name
            );
            Some(call.id.clone())
        }
        None => {
            eprintln!(
                "lamp-voice second: request {request} chat round {round}: the held forget dropped on this line: no forget on it agrees, nothing told"
            );
            None
        }
    }
}

/// A named `forget` on a line theirs only by their face alone in view
/// (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, the mouth not seen saying it),
/// asked about once (the PM's cost ruling on #5627): the one kept thing of
/// theirs it names is held as a forget by its id for their yes
/// ([`HeldForget::one_face`]), and the model is told to ask "Shall I forget
/// what you kept about …?" with the subject in their words, never the kept
/// text (the Reviewer-lead's P2 on #6673). Nothing is removed now. `None`, and the forget
/// is refused as before, for any other call or line: a bare forget, two
/// faces in view (the line is then nobody's by one face), a line held by a
/// gap, or no one kept thing named ([`crate::remember::one_face_forget_target`]).
/// The kept thing is looked up off the runtime's thread (#8204): its three
/// listings (the kept things, then the person's app-fact pages within the
/// same `tools::ASK_DEADLINE`, then the kept ids within another, #8228)
/// wait up to two `tools::ASK_DEADLINE`s in all on lamp-memory, and on
/// that thread the worker's control loop read nothing meanwhile, so the
/// coordinator's renewals filled its socket and the voice ended. The turn
/// still waits for it, so the forget's answer goes out in its place.
async fn ask_once_forget(
    shared: &Shared,
    request: u64,
    heard: bool,
    said: &str,
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> Option<Value> {
    let lease = scope?;
    // A line from a name the eyes hold (`LAMP_FACE_STICKY`) is asked
    // nothing: its forget is refused, as a held identity runs none.
    if !heard
        || call.name != crate::remember::FORGET
        || held_by_gap(scope)
        // Their yes to one asked about already ([`agree_held_forget`]).
        || lease.agreed_forget(&call.args)
        || lease.sticky_held()
    {
        return None;
    }
    let asker = keep_asker(scope)?;
    if lease.forgets_need_mouth() && lease.kept_by_one_face().as_deref() != Some(asker.1.as_str()) {
        return None;
    }
    let looking = {
        let (target, call, said) = (shared.forget_target.clone(), call.clone(), said.to_owned());
        let (person, lease) = (asker.1.clone(), lease.clone());
        tokio::task::spawn_blocking(move || match target {
            Some(target) => target(&call, &said, &person, &lease),
            None => crate::remember::one_face_forget_target(
                &lamp_gemini::ToolCall {
                    id: call.id,
                    name: call.name,
                    args: call.args,
                },
                &said,
                &person,
                &lease,
            ),
        })
    };
    let target = looking
        .await
        .unwrap_or(Err(crate::remember::ForgetNotAsked::ListingFailed(
            "its lookup ended",
        )));
    let (id, subject) = match target {
        Ok(target) => target,
        Err(why) => {
            eprintln!("{}", one_face_forget_not_asked(request, &why));
            // Told the real cause when what they name can put it right,
            // never the one-face refusal ([`ONE_FACE_FORGET`]): their face
            // was in view (#8038). A cause of the lamp's own is refused as before.
            let told = why.told()?;
            eprintln!(
                "lamp-voice second: request {request}: {} not run: {why} (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                call.name
            );
            return Some(serde_json::json!({ "error": told }));
        }
    };
    let held = net::ToolCall {
        id: call.id.clone(),
        name: crate::remember::FORGET.to_owned(),
        // The words it is about go with it: their yes takes that
        // person's exchanges about them too, as a forget about does (C128,
        // lamp-06c1 build 13523).
        args: serde_json::json!({ "source_id": id, "about": subject }),
        extra: None,
    };
    match hold_forget_as(
        shared,
        request,
        &held,
        asker,
        (shared.clock)(),
        (true, false),
    ) {
        Holding::Held => {
            eprintln!(
                "lamp-voice second: request {request}: a named forget on a one-face line is asked about once, held for their yes (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
            );
            Some(crate::remember::one_face_forget_asks(&subject))
        }
        Holding::OneWaits => Some(serde_json::json!({"error": crate::remember::ONE_FORGET_HELD})),
        Holding::Stale => None,
    }
}

/// With `LAMP_ONE_FACE_FORGETS_ON_YES` (the memory owner's ruling on
/// #8570): on a spoken line its person's by their own known face alone in
/// view, the mouth not seen saying it (`ScopeLease::in_view_by_one_face`),
/// with or without the voice's own copy of the eyes' speaking, `call` is
/// held for their one yes
/// ([`HeldForget::face_yes`]), never run now and never refused: a
/// `forget_everything` (unless `everything_refused`, these words asking
/// for something less or not to), a `forget_my_face`, a correction (a
/// `remember` with `replaces`), or a bare forget right after their
/// one-face keep, as the forget of that kept id
/// ([`face_kept_id`]). The model is told to ask once, by the
/// same notes as a held forget ([`crate::remember::held_forget_told`]) and,
/// for a correction, [`crate::remember::held_correction_told`]. With the
/// memory owner's call of 30 Nov 15:2x on #8654 ("keep it simple, single
/// user experience"), any line its known person's holds them, with no face
/// count and no mouth check (`ScopeLease::theirs_for_a_yes`): off a
/// one-face line (seen saying it, another face in view) any forget or
/// correction is held as called. `None`, and the call goes on as before,
/// for any other call or line, or the switch off.
fn hold_on_face_yes(
    shared: &Shared,
    request: u64,
    (heard, said): (bool, &str),
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
    everything_refused: bool,
) -> Option<Value> {
    // Off: as before, byte for byte, no line.
    if !one_face_forgets_on_yes() {
        return None;
    }
    // A forget of any kind, or a correction, not held says which check let
    // it go, in machine words only (row 8654 L2: lamp-06c1's journal could
    // not tell, twice).
    let held_kind = call.name == crate::remember::FORGET
        || call.name == crate::remember::FORGET_EVERYTHING
        || call.name == crate::known_faces::FORGET
        || crate::remember::corrects(&call.name, &call.args);
    let refused = |why: &str| {
        if held_kind {
            eprintln!(
                "lamp-voice second: request {request}: face-hold: refused: {why} ({}) (LAMP_ONE_FACE_FORGETS_ON_YES)",
                call.name
            );
        }
    };
    let Some(lease) = scope else {
        refused("no_scope");
        return None;
    };
    let bare = bare_forget(call, said);
    // No face count and no mouth check (the memory owner's call of 30 Nov
    // 15:2x on #8654, "keep it simple, single user experience"): any line
    // its known person's, by sight or by their face alone in view, however
    // many faces are in view (`ScopeLease::theirs_for_a_yes`).
    let why = if !heard {
        Some("not_heard")
    } else if held_by_gap(scope) {
        Some("gap_held")
    } else if !lease.theirs_for_a_yes() {
        Some("not_theirs")
    } else {
        None
    };
    if let Some(why) = why {
        refused(why);
        return None;
    }
    // Their face alone in view, the mouth not seen: as before, the line's
    // keep theirs by it, and a bare forget is the forget of that keep.
    let in_view = lease.in_view_by_one_face();
    let Some(asker) = keep_asker(scope)
        .filter(|asker| !in_view || lease.kept_by_one_face().as_deref() == Some(asker.1.as_str()))
    else {
        refused("not_theirs");
        return None;
    };
    // On a line theirs otherwise (by sight, or with another face in view):
    // the call is held as called, a forget of any kind, by what, which or
    // bare, among them; never the lamp's own take-back of its own keep, nor
    // a call their yes already agreed to.
    if !in_view
        && ((call.name == crate::remember::FORGET && lease.agreed_forget(&call.args))
            || lease.held_yes_agreed(&call.name, &call.args))
    {
        return None;
    }
    let held = if !in_view && call.name == crate::remember::FORGET {
        call.clone()
    } else if bare {
        // "Forget that" right after their one-face keep, its line naming
        // nothing else: the kept id, peeked, never taken.
        if crate::remember::named_subject(said).is_some() {
            refused("named");
            return None;
        }
        let id = match face_kept_id(shared, lease, &asker, request) {
            Ok(((_, id), own)) => {
                if own {
                    eprintln!(
                        "lamp-voice second: request {request}: face-hold: own_mark (LAMP_ONE_FACE_FORGETS_ON_YES)"
                    );
                }
                id
            }
            Err(why) => {
                refused(why);
                return None;
            }
        };
        net::ToolCall {
            id: call.id.clone(),
            name: crate::remember::FORGET.to_owned(),
            args: serde_json::json!({ "source_id": id }),
            extra: None,
        }
    } else if (call.name == crate::remember::FORGET_EVERYTHING && !everything_refused)
        || call.name == crate::known_faces::FORGET
        || crate::remember::corrects(&call.name, &call.args)
    {
        call.clone()
    } else {
        refused(if call.name == crate::remember::FORGET_EVERYTHING {
            "everything_refused"
        } else {
            "not_bare"
        });
        return None;
    };
    match hold_forget_as(
        shared,
        request,
        &held,
        asker,
        (shared.clock)(),
        (false, true),
    ) {
        Holding::Held => {
            // A held correction goes with its line's heard words, as a
            // carried, near or doubted keep's hold does: their yes runs it
            // against those, never the yes's own words, which are only a
            // yes and keep nothing (`remember::heard::yes_alone`; the row
            // on #9329: "ran", nothing kept).
            if crate::remember::corrects(&held.name, &held.args)
                && let Ok(mut hold) = shared.held_forget.lock()
                && let Some(kept) = hold.held.as_mut().filter(|kept| kept.request == request)
            {
                kept.line = Some(said.to_owned());
            }
            eprintln!(
                "lamp-voice second: request {request}: {}{} on a line theirs by their face alone in view is held for their yes (LAMP_ONE_FACE_FORGETS_ON_YES)",
                call.name,
                if bare && in_view {
                    ", right after their keep,"
                } else {
                    ""
                }
            );
            Some(if crate::remember::corrects(&held.name, &held.args) {
                crate::remember::held_correction_told()
            } else {
                crate::remember::held_forget_told(&held.name)
            })
        }
        Holding::OneWaits => {
            refused("one_waits");
            Some(serde_json::json!({"error": crate::remember::ONE_FORGET_HELD}))
        }
        Holding::Stale => {
            refused("stale");
            None
        }
    }
}

/// With `LAMP_ONE_FACE_FORGETS_ON_YES`, the memory owner's calls of 27 Nov
/// on #8654 ("yes-alone rule cover this too, like forgets and corrections",
/// 17:34; "Run on the request", 17:5x): a `set_role` or `end_role` on a
/// spoken line its person's by their own known face alone in view, the
/// mouth not seen saying it (`ScopeLease::in_view_by_one_face`: not
/// carried, sticky, narrowed or answering words seen said), the mouth not
/// used, not held by a face's gap, and the private room on,
/// runs on the request itself: no hold, no question, no new words. It marks
/// the lease (`ScopeLease::mark_held_yes`), so [`one_face_refused`] and the
/// memory's role gate (`remember::DaysClient::role_for_guarded`) let that
/// one call by. Off, or any other call or line: nothing, as before.
fn role_on_request(
    request: u64,
    heard: bool,
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
) {
    if !one_face_forgets_on_yes()
        || (call.name != crate::remember::role::SET_ROLE
            && call.name != crate::remember::role::END_ROLE)
    {
        return;
    }
    let Some(lease) = scope else {
        return;
    };
    // No `forget_sight` needed: the mouth is not used (the memory owner,
    // 27 Nov 14:11; off in the product since #8791).
    if !heard
        || held_by_gap(scope)
        || !lease.in_view_by_one_face()
        || !crate::person::private_room()
    {
        return;
    }
    if keep_asker(scope)
        .filter(|asker| lease.kept_by_one_face().as_deref() == Some(asker.1.as_str()))
        .is_none()
    {
        return;
    }
    lease.mark_held_yes(&OneFaceForgetYes(()), &call.name, &call.args);
    eprintln!(
        "lamp-voice second: request {request}: {} on a line theirs by their face alone in view runs on the request (LAMP_ONE_FACE_FORGETS_ON_YES)",
        call.name
    );
}

/// The journal line for a forget on a one-face line [`ask_once_forget`]
/// asks nothing about, saying why (Thirteen's row on #5627). Its words
/// before the reason are the line's from before, so old greps still match.
fn one_face_forget_not_asked(request: u64, why: &crate::remember::ForgetNotAsked) -> String {
    format!(
        "lamp-voice second: request {request}: a forget on a one-face line names no one kept thing of theirs: not asked: {why} (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
    )
}

/// What [`run_held_call`] did with a held call.
enum HeldRun {
    /// Not run: the line is held, by the rule or (`policy`) by the Policy.
    LineHeld { policy: bool },
    /// Not run: a memory write was already tried for these words
    /// ([`WriteOwner`]).
    WriteTaken,
    /// The request's scope was revoked, before or after it ran.
    Gone,
    /// Run, with its result.
    Ran(Value),
}

/// A call held for a yes ([`HeldForget`]), run: on their yes before round
/// 1 ([`Taken::Runs`]), and, with `LAMP_ONE_FACE_FORGETS_ON_YES`, at the
/// end of the held turn whose answer asked nothing (the memory owner's
/// call Q1 of 1 Dec on #8654, "Run it anyway", [`settle_held_forget`]).
/// One set of guards for both, so they never drift apart: the rule's hold
/// and the Policy, the scope, the words' one memory write, the marks its
/// run needs on the lease (everything asked, a carried keep let go, the
/// one-face forget and held yes agreed), and a forget's end of a rename
/// asked before it. `line` is a carried line's held keep; `one_face` a
/// call held for a yes by their face ([`HeldForget::face_yes`]).
async fn run_held_call(
    shared: &Shared,
    (request, heard): (u64, bool),
    (call, line, one_face): (&net::ToolCall, Option<&str>, bool),
    scope: Option<&crate::memory_scope::ScopeLease>,
    memory_write_owner: Option<&WriteOwner>,
    (ran_tool, dispatched): (&AtomicBool, &AtomicBool),
) -> HeldRun {
    let by_rule = shared
        .hold
        .as_ref()
        .is_some_and(|hold| hold(request, &call.name));
    let policed = match &shared.policy {
        Some(gate) if !by_rule => gate(request, call.name.clone()).await,
        _ => Policed::Run,
    };
    if scope.is_some_and(|scope| !scope.is_current()) {
        return HeldRun::Gone;
    }
    if by_rule || policed == Policed::Held {
        eprintln!(
            "lamp-voice second: request {request}: dropped a held forget ({}): the line is held",
            call.name
        );
        return HeldRun::LineHeld {
            policy: policed == Policed::Held,
        };
    }
    if writes_memory(&call.name)
        && reaches_memory(shared, &call.name, scope)
        && !claims_write(memory_write_owner, request)
    {
        // Their yes is these words' memory write too ([`WriteOwner`]).
        eprintln!(
            "lamp-voice second: request {request}: dropped a held forget ({}): a memory write was already tried for these words",
            call.name
        );
        return HeldRun::WriteTaken;
    }
    ran_tool.store(true, Ordering::Relaxed);
    dispatched.store(true, Ordering::Relaxed);
    // Their yes to a held `forget_everything`, not refused by these words
    // (`answer`): the request's own ask for everything, so it takes the
    // face too (#3564). Not on a line held only by a gap, whose memory call
    // `run_tool` refuses.
    if call.name == crate::remember::FORGET_EVERYTHING
        && heard
        && !held_by_gap(scope)
        && let Some(scope) = scope
    {
        scope.mark_everything_asked(&EverythingShown(()));
    }
    // Their seen yes to a carried line's held keep: its `remember` keeps
    // that line's words in their scope, a yes to the lamp's offer about it,
    // though the offer was told as the room's (lamp-06c1, 6 Nov, C55).
    if call.name == crate::remember::REMEMBER
        && let Some(line) = line
        && let Some(scope) = scope
    {
        scope.release_held_keep(line, &HeldKeepYes(()));
    }
    // An admitted forget (`forget`, `forget_everything`, `forget_my_face`)
    // ends a rename asked before it now, before it is awaited: neither a
    // scope revoked at its return nor this turn dropped mid-await leaves
    // the proposal for a later turn (Reviewer-three on #5792). Run or
    // failed, they asked to forget it.
    if crate::remember::is_forget(&call.name) {
        held_rename::forgot(shared, request);
        forget_carried_context(shared);
    }
    // Their yes to the one-face forget the lamp asked about (#5627): that
    // exact forget by id may run on this line, though it is theirs by one
    // face too.
    if one_face
        && let Some(scope) = scope
        && let Some(id) = call.args["source_id"].as_u64()
    {
        scope.mark_forget_agreed(&OneFaceForgetYes(()), id);
    }
    // Their yes to the `forget_everything`, `forget_my_face` or correction
    // held on a line theirs by their face alone in view
    // (`LAMP_ONE_FACE_FORGETS_ON_YES`, [`hold_on_face_yes`]): that exact
    // call may run on this line too; with the switch, a `forget` held as
    // called too (the memory owner's call of 30 Nov on #8654: held by
    // sight, its yes by one face).
    if one_face
        && (call.name != crate::remember::FORGET || one_face_forgets_on_yes())
        && let Some(scope) = scope
    {
        scope.mark_held_yes(&OneFaceForgetYes(()), &call.name, &call.args);
    }
    let result = run_tool(shared, request, heard, call, scope).await;
    if scope.is_some_and(|scope| !scope.is_current()) {
        return HeldRun::Gone;
    }
    // "ran" only when it kept or forgot: a refusal or a failed store is
    // journalled as such (the row on #9329 read "ran" with nothing kept).
    match held_not_done(&result) {
        None => eprintln!(
            "lamp-voice second: request {request}: ran a held forget ({})",
            call.name
        ),
        Some(why) => eprintln!(
            "lamp-voice second: request {request}: the held forget ({}) ran but was not kept: {why}",
            call.name
        ),
    }
    HeldRun::Ran(result)
}

/// Why a held call's run kept, changed or forgot nothing, in fixed words
/// (never the result's own): an error, a field answered `false`, or no
/// field saying it was done. `None` when it was done.
fn held_not_done(result: &Value) -> Option<&'static str> {
    if result.get("error").is_some() {
        return Some("error");
    }
    for (field, why) in [
        ("kept", "refused"),
        ("remembered", "not_remembered"),
        ("forgotten", "not_forgotten"),
        ("ok", "not_ok"),
    ] {
        if result[field] == false {
            return Some(why);
        }
    }
    let done = ["remembered", "forgotten", "ok"]
        .iter()
        .any(|field| result[*field] == true);
    (!done).then_some("no_outcome")
}

/// A call held for a yes by their face ([`HeldForget::face_yes`]) whose
/// turn's answer asked nothing, taken from the hold by
/// [`settle_held_forget`] to run anyway (the memory owner's call Q1 of 1
/// Dec on #8654): its call and carried line.
type RunsAnyway = (net::ToolCall, Option<String>);

/// The held turn `request` is over: its hold stands only if `answer`, the
/// lamp's words said whole, asks them about a forget
/// (`remember::asks_about_forgetting`: a question that names one). An
/// answer cut, failed or held (`None`) or one that asks anything else drops
/// it. On top of the call, so what the model writes never widens it. With
/// `LAMP_ONE_FACE_FORGETS_ON_YES`, a call held for a yes by their face
/// whose answer, said whole, asks nothing ([`asks_anything`]: no `?`) is not
/// dropped but taken to run anyway (the memory owner's call Q1 of 1 Dec on
/// #8654, "Run it anyway"): returned, for the turn's end to run through
/// [`run_held_call`]. One that asks anything else is still dropped, and so
/// is a `forget_everything` or `forget_my_face` ([`runs_anyway`]).
fn settle_held_forget(shared: &Shared, request: u64, answer: Option<&str>) -> Option<RunsAnyway> {
    let Ok(mut hold) = shared.held_forget.lock() else {
        return None;
    };
    let held = hold
        .held
        .as_mut()
        .filter(|held| held.request == request && !held.asked)?;
    let why = match answer {
        Some(answer)
            if if held.call.name == crate::remember::REMEMBER {
                crate::remember::asks_about_keeping(answer)
            } else {
                crate::remember::asks_about_forgetting(answer, &held.call.name)
            } =>
        {
            held.asked = true;
            held.offered_alone = held.call.name != crate::remember::REMEMBER
                && crate::remember::offers_only_forgetting(answer, &held.call.name);
            return None;
        }
        // A call held for a yes by their face, the answer asking nothing at
        // all: run anyway, never dropped (Q1). An answer that asks them
        // something else ("Which one do you mean?") drops it below, never
        // run on the model's guess before they reply (the Reviewer-lead's
        // P2 on #8654, 1 Dec). Never a `forget_everything` or
        // `forget_my_face`, which only their yes runs ([`runs_anyway`]).
        Some(answer)
            if held.face_yes
                && one_face_forgets_on_yes()
                && runs_anyway(&held.call.name)
                && !asks_anything(answer) =>
        {
            let held = hold.held.take()?;
            // Run on its own line, whose heard words hold it as any call's
            // do: never the line a yes on a later one runs against.
            return Some((held.call, None));
        }
        Some(_) => "the lamp's answer asked nothing about it",
        None => "its answer did not finish",
    };
    eprintln!(
        "lamp-voice second: request {request}: dropped a held forget ({}, held in request {request}): {why}",
        held.call.name
    );
    // A one-face hold's drop in machine words too (row 8654 L4: the model
    // neither asked nor called, and the hold went; whether the lamp may say
    // a fixed ask then is the owner's open question).
    if held.face_yes {
        eprintln!(
            "lamp-voice second: request {request}: face-hold: dropped: {} ({}) (LAMP_ONE_FACE_FORGETS_ON_YES)",
            match answer {
                Some(answer) if asks_anything(answer) => "asked_other",
                Some(_) if !runs_anyway(&held.call.name) => "needs_yes",
                Some(_) => "no_ask",
                None => "unfinished",
            },
            held.call.name
        );
    }
    hold.held = None;
    None
}

/// Whether a call held for a yes by their face may run anyway when its
/// answer asks nothing ([`settle_held_forget`]): a forget of one thing or a
/// correction. `forget_everything` and `forget_my_face` never are, only
/// their yes runs them (Fifth's HOLD, P2, on #9329).
fn runs_anyway(name: &str) -> bool {
    name != crate::remember::FORGET_EVERYTHING && name != crate::known_faces::FORGET
}

/// Whether the lamp's answer asks them anything: a `?` or `？` in it.
fn asks_anything(answer: &str) -> bool {
    answer.contains(['?', '\u{ff1f}'])
}

/// The forgets the same person's own spoken turn just before `request`, in
/// the same session and within `remember::HELD_FORGET_FOR`, asked for in
/// words and named (`asked`, [`forgets_asked`] of their words alone): one
/// of those the model calls on this turn runs at once, never asked twice
/// (Fourth's P3 on #2340: "Forget everything about me." "Everything,
/// really?" "Yes."). Records this turn for the next; a turn the lamp wrote
/// records nothing of its words and clears the one before. Nobody known,
/// nothing counts.
fn asked_just_before(
    shared: &Shared,
    (request, _): (u64, &str),
    heard: bool,
    asked: Vec<&'static str>,
    asker: Option<&(u64, String)>,
    now: Instant,
) -> Vec<&'static str> {
    let Ok(mut hold) = shared.held_forget.lock() else {
        return Vec::new();
    };
    if hold
        .before
        .as_ref()
        .is_some_and(|before| before.request >= request)
    {
        return Vec::new();
    }
    let before = hold.before.take();

    hold.before = heard.then(|| SpokenBefore {
        request,
        asker: asker.cloned(),
        at: now,
        asked,
    });
    match before {
        Some(before)
            if heard
                && asker.is_some()
                && before.asker.as_ref() == asker
                && now.saturating_duration_since(before.at) <= crate::remember::HELD_FORGET_FOR =>
        {
            before.asked
        }
        _ => Vec::new(),
    }
}

/// One call run by the route's runner: the admitted request's scoped one
/// when there is one.
async fn run_tool(
    shared: &Shared,
    request: u64,
    heard: bool,
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
) -> Value {
    let epoch = shared.send_content_epoch.load(Ordering::Acquire);
    run_tool_in_context(shared, request, heard, call, scope, epoch).await
}

async fn run_tool_in_context(
    shared: &Shared,
    request: u64,
    heard: bool,
    call: &net::ToolCall,
    scope: Option<&crate::memory_scope::ScopeLease>,
    epoch: u64,
) -> Value {
    // A memory call on a line held only by a gap runs for no one, however
    // it was asked: not declared to it, and refused if written anyway.
    if memory_refused(scope, &call.name) {
        eprintln!(
            "lamp-voice second: request {request}: a memory call on a line held only by a face's gap runs for no one"
        );
        return serde_json::json!({ "error": HELD_MEMORY_CALL });
    }
    // A forget, yes, rule, correction or reminder change on a line
    // someone's by their face alone in view
    // (`LAMP_PERSON_SCOPE_ONE_FACE_READS`): never run.
    if one_face_refused(scope, call) {
        eprintln!(
            "lamp-voice second: request {request}: {} not run: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
            call.name
        );
        // A held forget their yes ran, refused here: its talk goes (#10166).
        refused_forget_waits(&call.name);
        return serde_json::json!({ "error": ONE_FACE_FORGET });
    }
    // A send runs to its answer even if a newer line cuts the turn, its
    // receipt kept as its own (#5853).
    let (attempt, args) = send_attempt_in_context(shared, call, epoch);
    let running: BoxFuture<'static, Value> = match (&shared.scoped_tools, scope) {
        (Some(run), Some(scope)) => run(request, heard, call.name.clone(), args, scope.clone()),
        (Some(_), None) => Box::pin(std::future::ready(crate::tools::unavailable())),
        (None, _) => (shared.tools)(request, heard, call.name.clone(), args),
    };
    let running = sending(shared, (request, attempt), call, running, Value::clone);
    running.await
}

/// How an answer stopped short.
enum Stop {
    /// The shared response deadline passed:
    /// the route gave the turn up, not the model. It ends as a silent turn,
    /// but what was said is no talk the lamp left alone.
    GaveUp,
    /// `not_for_me`: nothing more is said, and the model judged the line
    /// not said to the lamp.
    Declined,
    /// The Policy held one of the turn's calls (#1984): nothing more is
    /// said. It ends as a silent turn; the Policy, which held it, is told
    /// no other verdict.
    Held,
    /// `start_app`: an app took the line and speaks for itself. Nothing more
    /// is said; the line was for the lamp, so it is no decline.
    Taken,
    Failed(Fault),
    /// The engine is gone.
    Gone,
}

/// A spoken piece's journal line once all its audio went to the speaker
/// (#8615 item 3): its place in the answer and its audio's length, so a
/// row tells the reply's gaps from its pieces.
fn piece_audio_line(request: u64, piece: usize, samples: usize) -> String {
    format!(
        "lamp-voice second: request {request} piece {piece} handed to the speaker: {} ms of audio",
        samples as u64 * 1_000 / u64::from(net::TTS_SAMPLE_RATE)
    )
}

async fn cue(shared: &Shared, request: u64, clip: Vec<i16>) -> Result<(), Stop> {
    unspoken(shared, request, clip, true).await
}

/// Wait audio is never counted as an answer or kept in history.
async fn unspoken(
    shared: &Shared,
    request: u64,
    clip: Vec<i16>,
    wait_sound: bool,
) -> Result<(), Stop> {
    if !shared.kept_for_the_pause(request).await {
        return Err(Stop::Gone);
    }
    // Its time counts in what was heard of the answer, with no words.
    shared.said_piece(request, None);
    if wait_sound && let Ok(mut only) = shared.wait_sound_only.lock() {
        *only = Some(request);
    }
    for part in clip.chunks(PACKET_SAMPLES) {
        let audio = ProviderOutput::Audio {
            spoken: false,
            request,
            sequence: shared.sequence.fetch_add(1, Ordering::Relaxed) + 1,
            provider_event_at_us: monotonic_us(),
            source_frames: part.len(),
            source_offset: 0,
            samples: part.to_vec(),
        };
        if !shared.emit(audio).await {
            return Err(Stop::Gone);
        }
        shared.said_samples(request, part.len());
    }
    Ok(())
}

/// Whether a round called one of the linked services' functions
/// ([`crate::services::is_tool`]: `service_read`, `service_write`,
/// `services_connected`), whose "Let me look." is a look-up, never the
/// eyes' (`ProviderOutput::ServiceCalled`).
fn calls_a_service(calls: &[net::ToolCall]) -> bool {
    calls
        .iter()
        .any(|call| crate::services::is_tool(&call.name))
}

/// Chat, speech and the turn's last events, for the person's `said`, with
/// the picture of a look (`looking`). The picture goes in this request only,
/// never into the thread or a later turn's history.
// Provenance and the prepared round remain separate from the turn's admission
// kind; carried answers can be spoken without receiving audio authority.
#[allow(clippy::too_many_arguments)]
async fn answer(
    shared: &Shared,
    context: (u64, Option<crate::memory_scope::ScopeLease>),
    said: String,
    asked: Asker,
    spoken: Option<SpokenTurn>,
    picture: Option<Vec<u8>>,
    notes: Vec<String>,
    times: Arc<Mutex<Times>>,
    prepared: Option<Prepared>,
    memory_write_owner: Option<WriteOwner>,
) {
    // Only a conversational request may reach a tool-capable agent. Quoted
    // add-on data and due reminders retain their no-tools delivery contract.
    if agent_reply::handles(shared.services.as_ref(), asked) {
        return agent_reply::answer(shared, context, said, asked, times).await;
    }
    let (request, scope) = context;
    // A refused forget's drop an earlier turn's early end left waiting
    // (a newer line cut it, a stale lease, a failed turn): taken before
    // this request's chat is told the thread (#10166).
    if take_refused_forget_wait() {
        drop_refused_forget_talk("before the memory");
    }
    let heard = asked == Asker::Spoken;
    let reminder = matches!(asked, Asker::Reminder { .. });
    // A photo the owner sent from the app (`LAMP_ATTACHMENTS`, #7659): a
    // spoken line with no look's picture carries it once, as a look's
    // picture goes, when it is theirs ([`crate::attachments::carried`]).
    // A look parked by this spoken line goes with it, its still and the
    // words for after the line (`LAMP_LOOK_CARRIES_STILL`,
    // [`carry_parked_look`]), before the app's photo, as a look's picture
    // goes before it.
    // A stop said over a parked look ends it with no still sent
    // ([`stop_parked_look`]); any other line may carry it.
    let stop_line = heard && says_stop(&said);
    // `LAMP_LOOK_SAYS_AT_ONCE`: a later spoken line lets go an earlier line's
    // look phrase said at once, unless that look may still come.
    if heard && shared.look_says_at_once {
        let_go_said_at_once(shared, request, false);
    }
    let found = match (&picture, &spoken) {
        (None, Some(turn)) if heard && !stop_line => {
            carry_parked_look(shared, request, turn.session, scope.as_ref())
                .map(|found| (found, turn.session))
        }
        _ => None,
    };
    let stopped = match (&picture, &spoken) {
        (None, Some(turn)) if stop_line => {
            stop_parked_look(shared, request, turn.session).map(|found| (found, turn.session))
        }
        _ => None,
    };
    // `carried`, the words for after the line; `carrying`, the look held
    // until the line's answer shows whether it answered it ([`Carrying`]).
    let (picture, attached, carried, carrying) = match (picture, found) {
        (Some(jpeg), _) => (Some(jpeg), false, None, None),
        (None, Some(((jpeg, ask, since, still), session))) => {
            // An answer from a carried still names only what it can see
            // well enough, as its look turn's would (`LAMP_LOOK_SAYS_CANT_TELL`,
            // the local3e merge review of #9756 and #9823): told what it is,
            // the variant that keeps "it may be what they mean".
            let told_given = shared.look_told && ask.args.told.is_some();
            let note = carry_note(
                &said,
                carried_question(&ask),
                shared.look_told.then_some(&ask.args),
                Some(crate::look_told::cant_tell_note(told_given)),
            );
            let carrying = Carrying::new(shared, request, session, ask, since, still, false);
            (Some(jpeg), false, Some(note), Some(carrying))
        }
        (None, None) if heard => {
            let photo =
                crate::attachments::carried(request, scope.as_ref(), shared.services.sees());
            let attached = photo.is_some();
            (photo, attached, None, None)
        }
        (None, None) => (None, false, None, None),
    };
    let carrying = carrying.or_else(|| {
        stopped.map(|((ask, since, still), session)| {
            Carrying::new(shared, request, session, ask, since, still, true)
        })
    });
    // A stop said over a parked look ends it even when its answer plays
    // nothing (a stop heeded).
    let carried_stop = stop_line && carrying.is_some();
    // A stop said over a parked look ends it at once: the coordinator is
    // told before anything else of the line (`LookCarried`), so a line that
    // cuts in before its answer never lets the look go on after the stop
    // (the independent review's P2 on #9756).
    if carried_stop && let Some(carrying) = carrying.as_ref() {
        carrying.ended();
    }
    // Whether the line names the lamp, known without the model: the name
    // in its words or its name detector's note
    // (#7346: after the first usage-limit line, only such a line hears it).
    let named = heard
        && (crate::attention::called_by_name_on(&said, true)
            || notes.iter().any(|note| {
                [crate::called::NOTE, crate::called::NOTE_HEARD_AS].contains(&note.as_str())
            }));
    // (#7346): only a line said to the lamp is
    // acted on without the model: one named, or one not let out only as the
    // conversation going on, which the model alone could judge not for it
    // (Heron on #7612: "Louder." from the TV).
    let limit_addressed = named
        || !notes
            .iter()
            .any(|note| note == worker::CONVERSATION_ALONE || note == worker::FOLLOW_UP_NOTE);
    // Each round's prompt journaled for a cut-in (`LAMP_CUT_IN_PROMPT_LOG`).
    let logs_prompt = heard && shared.logs_prompt_of(request);
    let looking = matches!(asked, Asker::Written { looking: true, .. });
    let searching = matches!(asked, Asker::Written { search: true, .. });
    let quoted = matches!(asked, Asker::Written { quoted: true, .. });
    let heard_at = Instant::now();
    // The request's own words, for a forget it calls (#3113): never the
    // next line, which may be someone else's.
    if heard && let Ok(mut thread) = crate::thread::THREAD.lock() {
        thread.line_of(request, &said);
    }
    // `LAMP_KEEP_QUIETLY`: an offer to keep said at most once a
    // conversation, never about a thing offered before, never on small
    // talk; a held keep's own ask always (#4508).
    // Its speech socket opened now, while the chat thinks, with the switch
    // (the speech socket).
    shared.services.open_speech_ahead(request);
    // Started now, with the chat request, so it is ready first.
    let mut speech = JoinSet::new();
    let announcement = (shared.announce && shared.announcement_due()).then(|| {
        start_speech(
            shared,
            &mut speech,
            ANNOUNCEMENT.to_owned(),
            net::Turn { request, heard_at },
        )
    });
    let (sentences, queued) = mpsc::channel(SENTENCES_AHEAD);
    let spoke = AtomicBool::new(false);
    // The answer's own first audio went (not the announcement's).
    let answered = AtomicBool::new(false);
    // Whether a tool ran for this line: one declined after is the lamp's.
    let ran = AtomicBool::new(false);
    let ran_tool = &ran;
    // A make refused for the person's own words for its start (#8469,
    // [`crate::make_skill_local::their_ask_told`]): how much of the lamp's
    // words for this request were given to the voice by then, so its end
    // journals what was said after it. This request's alone.
    let their_ask_said = Mutex::new(None::<usize>);
    let their_ask_at = &their_ask_said;
    // The words of the answer's sentences begun so far, for a call the
    // Policy holds after them.
    let words_begun = AtomicUsize::new(0);
    let words_out = &words_begun;
    // Accepted private audio or a confirmed held forget keeps the turn acted
    // after a later decline.
    let acted = AtomicBool::new(false);
    let dispatched = &acted;
    let mut queue = Queue {
        shared,
        speech: &mut speech,
        announcement,
        sentences,
        started: false,
        pieces: 0,
        request,
        heard_at,
        tags: shared.speech_tags.map(speech_tags::Tags::new),
        line: std::iter::once(&said)
            .chain(&notes)
            .fold(String::new(), |all, part| all + part),
        walk_notes: notes.join("\n"),
        heard_line: heard.then(|| said.clone()),
        claimed_stop: crate::seen_yes::ClaimWatch::default(),
        after_its_step: false,
        own_words: false,
    };
    let began = Instant::now();
    // The bounds below are on the runtime's clock, which a test can step.
    let begun = tokio::time::Instant::now();
    if heard && let Some(cues) = &shared.cues {
        cues.render(&shared.services);
    }
    // The picture of a look goes in round 1 only: a later round after a
    // tool is asked with the words alone (the reviewer on #1075).
    let mut seeing = picture.is_some();
    // A forget runs only on a spoken turn whose words ask for it (lamp-4ace,
    // 20 Oct 21:31: a question was answered with two forgets). One the model
    // calls unasked is held for that person's plain yes ([`HeldForget`]);
    // a yes with nothing held forgets nothing.
    // One the same person asked for in words on their turn just before
    // runs at once ([`asked_just_before`]).
    let asks_now = crate::remember::asks_to_forget(&said);
    // Whether a yes of any kind waits for these words, read before the
    // holds below take it: then the line is never read for a skill by its
    // name or its asks (Thirteen's P1 on #6842: a pushed skill's "yes
    // please" ran beside a held keep's yes).
    // What these words, the request's own, say of forgetting everything
    // ([`crate::remember::everything_asked`]): `Some(false)`, a refusal or
    // a smaller ask such as "forget that", outweighs an ask just before and
    // a held yes; `Some(true)` asks for it now.
    let everything_now = heard
        .then(|| crate::remember::everything_asked(&said))
        .flatten();
    let asker = forget_asker(scope.as_ref());
    let asked_before = asked_just_before(
        shared,
        (request, &said),
        heard,
        forgets_asked(&said),
        asker.as_ref(),
        (shared.clock)(),
    );
    let forget_may_run = crate::remember::forget_may_run(heard, asks_now);
    // A one-face forget whose yes is the model's to judge on this line
    // ([`Taken::Agrees`]): run by its `forget` call, naming nothing else.
    let mut held_forget_agreed = None;
    // A one-face forget dropped on this line, and its note, told
    // only on the model's call to that forget ([`Taken::OnForget`]).
    let mut held_forget_dropped = None;
    // A held one-face forget's answer that is only a no, said by the lamp
    // with no model round: its clip, empty for English said by the voice
    // ([`Taken::KeptAtOnce`]).
    let mut kept_at_once = None;
    let (mut held_forget_runs, unseen_yes) = match take_held_forget(
        shared,
        request,
        heard,
        &said,
        (asker.as_ref(), keep_asker(scope.as_ref()).as_ref()),
        YesLine::of(scope.as_ref()),
        (shared.clock)(),
    ) {
        Taken::Nothing => (None, None),
        // Their yes to a held `forget_everything` does not run it when the
        // same words say not to ("Yes. No, don't forget everything.").
        Taken::Runs(call, ..)
            if call.name == crate::remember::FORGET_EVERYTHING && everything_now == Some(false) =>
        {
            eprintln!(
                "lamp-voice second: request {request}: dropped a held forget ({}): their words say not to",
                call.name
            );
            (None, None)
        }
        Taken::Runs(call, line, one_face) => (Some((call, line, one_face)), None),
        Taken::Agrees(call) => {
            held_forget_agreed = Some(call);
            (None, None)
        }
        Taken::OnForget(call, note) => {
            held_forget_dropped = Some((call, note));
            (None, None)
        }
        // Only a no (#8185): the lamp's own line, with no model round,
        // when it can be said now; else the model is told they said no,
        // beside the line and on its forget call.
        Taken::KeptAtOnce(call, note) => match kept_line_clip(shared) {
            Some(clip) => {
                kept_at_once = Some(clip);
                (None, None)
            }
            None => {
                eprintln!(
                    "lamp-voice second: request {request}: \"{}\" is not rendered ahead in the owner's language yet; the model answers their no",
                    crate::remember::KEPT_IT_LINE
                );
                held_forget_dropped = Some((call, note.clone()));
                (None, Some(note))
            }
        },
        told @ (Taken::Unseen(_) | Taken::Unknown(_) | Taken::NotTheirs | Taken::AskAgain) => {
            (None, told.told())
        }
    };
    let (mut held_save_runs, held_save_dropped, face_to_ask) =
        match take_held_save(shared, request, heard, scope.as_ref(), (shared.clock)()) {
            Some(SetupSave::Runs(call)) => (Some(call), None, None),
            Some(SetupSave::Dropped(why)) => (None, Some(why), None),
            Some(SetupSave::AskFace(name)) => (None, None, Some(name)),
            None => (None, None, None),
        };
    // A face rename held for their yes (`LAMP_NAMES_RENAME_YES`, #5485).
    let (mut held_rename_runs, held_rename_dropped) =
        match held_rename::take(shared, request, heard, scope.as_ref(), (shared.clock)()) {
            held_rename::Taken::Runs(call) => (Some(call), None),
            held_rename::Taken::Dropped(name, why) => {
                (None, Some(held_rename::dropped_note(&name, why)))
            }
            // Its question was cut before it was heard (`LAMP_NAME_LEARN_FIX`).
            held_rename::Taken::AskAgain(name) => (None, Some(held_rename::ask_again_note(&name))),
            held_rename::Taken::Nothing => (None, None),
        };
    // And, while one asked has not run, that nothing was renamed.
    let rename_note = held_rename::asked_note(shared, request, scope.as_ref(), (shared.clock)());
    // Whether the line began with the lamp's name and asks for no silence
    // to be broken (`LAMP_NO_WORDS_AGAIN`): "Lamp, stop." or "Lamp, never
    // mind." is rightly answered with nothing (the Reviewer-lead's P2 on
    // #3712).
    let by_name = crate::attention::begins_with_the_name(&said) && !says_stop(&said);
    // The line's words, for whether it asks more than an answer at once
    // covers, and whether it asked for a reminder
    // (`LAMP_SECOND_SAY_WITH_CALL`, #2135).
    let heard_words = said.clone();
    let reminded = said.to_lowercase().contains("remind");
    let words = if looking && seeing {
        Message::user(turn_state::Snapshot::without_picture(&said).to_owned())
    } else {
        Message::user(said.clone())
    };
    let event_words = said.clone();
    // The line's words, for a carried keep held on it ([`hold_carried_keep`]).
    let carried_line = said.clone();
    // One of the onboarding walk's fixed lines, written by the lamp: if its
    // chat has not begun in time, its exact words are said as they are
    // rather than the walk's line left unsaid (lamp-52e6, 28 Oct 16:42).
    // Never a person's line, a reminder, a look or an add-on's quoted line.
    let written = matches!(
        asked,
        Asker::Written {
            looking: false,
            search: false,
            quoted: false
        }
    );
    let mut fixed = written
        .then(|| crate::onboarding::fixed_words(&said).map(str::to_owned))
        .flatten();
    // One the walk says itself (#3769, lamp-52e6 30 Oct 08:22: the model
    // said its own small talk in place of the sentence prompt): its words,
    // and no chat at all.
    // The photo face's ask (`photo_faces::turn`), the coordinator's: a yes
    // is held for it from now ([`a_yes_held`]), known from the turn alone.
    if written
        && crate::photo_faces::is_ask(&said)
        && let Ok(mut asked) = shared.photo_asked_at.lock()
    {
        *asked = Some(Instant::now());
    }
    let own = written
        .then(|| crate::onboarding::own_words(&said).map(str::to_owned))
        .flatten()
        // A spoken bulk request gets directions only, with no model or tool round.
        .or_else(|| {
            (everything_now == Some(true))
                .then(|| shared.fixed(crate::speaker_memory::REMOVE_IN_APP).to_owned())
        })
        // A made skill's line (#7937): its words as written, no chat asked.
        // Asked of the model beside the conversation, "Here is your daily
        // brief." was answered as the chat's next line (lamp-9adf, 19 Nov).
        .or_else(|| {
            quoted
                .then(|| crate::say::made_words(&said).map(str::to_owned))
                .flatten()
        })
        // A person who talks to the lamp while the first update after setup
        // holds the walk (#6284) hears that it is updating, and no chat.
        .or_else(|| {
            (heard && !said.trim().is_empty())
                .then(crate::onboarding::updating_words)
                .flatten()
        })
        // A person who asks where the walk Lamp leads stands (#8871: "which
        // step are we on?") hears the walk's own line from its real state,
        // with the step's ask in it, and no chat.
        .or_else(|| {
            heard
                .then(|| crate::onboarding::walk_v2::state_words(&said))
                .flatten()
        })
        // What the person says to the walk itself (#8871 phase 2): their
        // impatience, "what do I do?", a skip, a pause, carrying on or
        // starting over, answered with the walk's own line and its ask.
        .or_else(|| {
            (heard
                && spoken.is_some_and(|turn| {
                    turn.setup_words
                        .is_some_and(|digest| digest == setup_words_digest(&said))
                        && setup_authorized(shared, turn)
                }))
            .then(|| crate::onboarding::walk_v2::talk_words_posted(&said))
            .flatten()
        });
    // A chat begun on the early words was asked without the held forget's
    // result, or that its yes did not count, so it does not stand for
    // round 1.
    let prepared_for = prepared
        .filter(|_| {
            held_forget_runs.is_none()
                && kept_at_once.is_none()
                && unseen_yes.is_none()
                && held_save_runs.is_none()
                && held_save_dropped.is_none()
                && face_to_ask.is_none()
                && held_rename_runs.is_none()
                && held_rename_dropped.is_none()
                && rename_note.is_none()
                // Begun without the app's photo, which round 1 now carries.
                && !attached
                // Nor the carried look's still (`LAMP_LOOK_CARRIES_STILL`).
                && carried.is_none()
        })
        .map(|prepared| (prepared, said.clone()));
    // An empty line with context notes has no user message.
    let only_notes = said.trim().is_empty() && !notes.is_empty();
    let question = match picture {
        Some(jpeg) if attached => {
            Message::user_seeing(format!("{said}{}", crate::attachments::NOTE), &jpeg)
        }
        Some(jpeg) => match &carried {
            Some(note) => Message::user_seeing(format!("{said}{note}"), &jpeg),
            None => Message::user_seeing(said, &jpeg),
        },
        None => Message::user(said),
    };
    let writing_times = times.clone();
    // The turn's tools, for its journal line (`LAMP_MEMORY_REPLACES`).
    // Its words, for its exchange, only with lamp-peek in monitor mode
    // now (#9211): looked at once as the turn begins, and again before they
    // go anywhere (`lamp_ipc::monitor::send_words`).
    let turn_tools = Mutex::new(TurnTools {
        words: shared.exchanges.is_some() && lamp_ipc::monitor::on(),
        ..TurnTools::default()
    });
    // Its first answer audio after the words were heard, in ms, for its
    // decision (`voice/decision`, #7267).
    let first_reply_ms = Mutex::new(None::<u32>);
    // Its tools' names for its decision too (`voice/decision`, #7267).
    let tools_noted =
        (shared.note_tools || shared.decisions.is_some() || shared.exchanges.is_some())
            .then_some(&turn_tools);
    // `LAMP_NOT_FOR_ME_WORDS`: on a line told it may be people's talk, the
    // reply's text is held until its opening is known: "not for me" written
    // as words is the decline itself (lamp-4ace, r06, request 131). On any
    // other line, or with the switch off, nothing is held.
    let mut opening = (shared.declines_in_words
        && notes
            .iter()
            .any(|note| note == worker::CONVERSATION_ALONE || note == worker::FOLLOW_UP_NOTE))
    .then(String::new);
    // `LAMP_DECLINE_SILENT`: on a spoken line told it may not be for the
    // lamp, round 1's words are held to its end, when its calls say whether
    // it is declined (#3945: words streamed before a `not_for_me` call were
    // said). A line told it was said by name holds nothing, nor one in a
    // quiet room with one voice and at most one face, where every line is
    // for the lamp (the first builder's call on #3945): its words stream
    // as without the switch.
    let may_be_declined = shared.declines_silent
        && heard
        && notes.iter().any(|note| {
            note == worker::DECLINE_NOTE
                || note == worker::CONVERSATION_ALONE
                || note == worker::FOLLOW_UP_NOTE
        });
    let round_one_held = may_be_declined
        && shared
            .round_one_held
            .as_ref()
            .is_none_or(|held| held(request));
    if may_be_declined && !round_one_held {
        eprintln!(
            "lamp-voice second: request {request}: a quiet room, one voice, no second face: its words are not held (LAMP_DECLINE_SILENT)"
        );
    }
    // Held too on a line naming an agent for the work (#6547 (1b)), so
    // round 1's words are not said before it is known whether it handed
    // the work over.
    let mut decline_held = round_one_held.then(String::new);
    // The scope and write owner a call held for a yes by their face runs
    // in at the turn's end, its answer asking nothing ([`run_held_call`]).
    let scope_at_end = scope.clone();
    let write_owner_at_end = memory_write_owner.clone();
    // The carried look, for the chat refusing its still ([`Carrying`]).
    let carrying_ref = carrying.as_ref();
    let writing = async move {
        if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
            return Err(Stop::Gone);
        }
        if let Some(words) = own {
            let whose = if quoted {
                "a made skill's line"
            } else {
                "a fixed lamp response"
            };
            eprintln!(
                "lamp-voice second: request {request} is {whose}; its words are said, no chat asked"
            );
            shared.emit(ProviderOutput::OwnWordsSaid { request }).await;
            queue.own_words = true;
            queue.push(words).await?;
            return Ok(());
        }
        // Only a no to the one-face forget question (#8185): kept, and the
        // lamp says so itself, with no model round.
        if let Some(clip) = kept_at_once {
            let line = shared.fixed(crate::remember::KEPT_IT_LINE);
            eprintln!(
                "lamp-voice second: request {request}: their no keeps the one-face forget's thing; \"{line}\" said{} with no chat asked (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                if clip.is_empty() {
                    ""
                } else {
                    " from its clip rendered ahead"
                }
            );
            // The lamp's own words, as its other own lines are: no model
            // answered this turn.
            shared.emit(ProviderOutput::OwnWordsSaid { request }).await;
            if clip.is_empty() {
                queue.push(line.to_owned()).await?;
            } else {
                queue.push_clip(line, clip).await?;
            }
            return Ok(());
        }
        // The memory's note asked as the line began, waited for here, never
        // on the loop: building the context below reads nothing.
        note_ready(shared, scope.as_ref()).await;
        if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
            return Err(Stop::Gone);
        }
        let mut context_epoch = shared.send_content_epoch.load(Ordering::Acquire);
        let told = told_whole(shared, scope.as_ref());
        // Building it can wait on the memory service: a request revoked
        // meanwhile is not asked with what was read for it.
        if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
            return Err(Stop::Gone);
        }
        // A dated follow-up's line, last among the notes: asked only now,
        // once the session's note is in (read as the line began or as the
        // turn is told, its follow-up read for this answered turn, and
        // taken just above), as a session's first line is the one that
        // opens it and the offer is made as it opens. Then the note's
        // section for it is cut unless that line only greeted
        // (reviewer-two's P2 on #3059).
        let mut notes = notes;
        if !heard {
            notes.extend(turn_state::Snapshot::read(shared.state_bus.as_ref()).note());
        }
        // The line after the walk's "What should I call you?" (#7876): the
        // model judges whether it is a name or a decline.
        if heard && crate::onboarding::learn_later::answering() {
            notes.push(crate::onboarding::learn_later::ANSWER_NOTE.to_owned());
        }
        if heard && let Some(line) = event_line(shared, request, &event_words, scope.as_ref()).await
        {
            notes.push(line);
        }
        // A waiting write's note taken before a forget or a privacy change
        // is let go (Thirteen's P2 on #5968), here after the turn's last
        // wait before its chat: from here to the chat's ask nothing waits
        // (Reviewer-two's HOLD at `e8d16c10d3`: a forget during the event
        // note's read still reached the chat).
        notes.retain(|note| crate::services::waiting_note_stands(note));
        let mut messages = cut_event(shared, told).messages();
        // A chat begun on the early words stands for round 1 if it fits.
        let mut prepared = prepared_for.and_then(|(prepared, said)| {
            match prepared.misfit(&messages, &notes, &said) {
                None => {
                    eprintln!(
                        "lamp-voice second: request {request}: the chat begun on its early words is kept, begun {} ms ago",
                        prepared.at.elapsed().as_millis()
                    );
                    Some(prepared)
                }
                Some(why) => {
                    eprintln!(
                        "lamp-voice second: request {request}: the chat begun on its early words is dropped: {why}"
                    );
                    None
                }
            }
        });
        // A note beside the request, never anyone's words (as on the Live
        // route, where a note goes beside what the model hears).
        messages.extend(notes.into_iter().map(Message::system));
        // The held forget their yes runs, before round 1, as any call of a
        // spoken turn: never on a line the rule holds, and with the Policy's
        // decision.
        let mut held_forget_ran = false;
        let mut call_statuses = Vec::new();
        let mut forgot_before_question = false;
        if let Some((call, line, one_face)) = held_forget_runs.take() {
            match run_held_call(
                shared,
                (request, heard),
                (&call, line.as_deref(), one_face),
                scope.as_ref(),
                memory_write_owner.as_ref(),
                (ran_tool, dispatched),
            )
            .await
            {
                HeldRun::Gone => return Err(Stop::Gone),
                HeldRun::LineHeld { policy: true } => return Err(Stop::Held),
                HeldRun::LineHeld { policy: false } | HeldRun::WriteTaken => {}
                HeldRun::Ran(result) => {
                    call_statuses.push(after_forget::status(&call.name, &result));
                    if crate::remember::is_forget(&call.name) {
                        context_epoch = shared.send_content_epoch.load(Ordering::Acquire);
                        messages = after_forget::context(
                            &shared.after_forget_instruction,
                            &words,
                            &call_statuses,
                            0,
                        );
                        forgot_before_question = true;
                    } else {
                        let held_keep_ran =
                            call.name == crate::remember::REMEMBER && result["remembered"] == true;
                        // A keep or correction their yes ran that did not keep
                        // (the memory's error or `remembered: false`, or the
                        // memory route's refusal, `kept: false`) is never told
                        // as kept: the existing "not done" note says it could
                        // not be changed (the Reviewer-lead's P2 on #8654).
                        messages.push(Message::system(if call.name == crate::remember::REMEMBER
                        && !held_keep_ran
                    {
                        format!(
                            "(For you to know: they said yes. {} Do not call remember again for it.)",
                            crate::seen_yes::NOT_KEPT
                        )
                    } else if call.name == crate::remember::REMEMBER {
                    format!(
                        "(For you to know: they said yes, so what you asked to keep for them is kept now, with this result: {result}. Say in a few words that it is kept, and do not call remember again for it.)"
                    )
                } else {
                    format!(
                        "(For you to know: they said yes, so the {} you asked them about has run, with this result: {result}. Report only what the result confirms, and do not call it again.)",
                        call.name
                    )
                }));
                    }
                    held_forget_ran = true;
                }
            }
        }
        // Their yes to the read-back runs the setup face save held for it
        // ([`HeldSave`]), before round 1, through the same runner and check
        // as a model call; the model is told it is kept.
        // When the held setup face save ended, if it ran.
        if let Some(call) = held_save_runs.take() {
            let by_rule = shared
                .hold
                .as_ref()
                .is_some_and(|hold| hold(request, &call.name));
            if by_rule {
                eprintln!(
                    "lamp-voice second: request {request}: dropped the held setup face save: the line is held"
                );
            } else {
                let result = run_tool(shared, request, heard, &call, scope.as_ref()).await;
                // The save is the eyes' wait (1.5-3.3 s on lamp-52e6), bounded
                // by its own timeout, before round 1 is sent: round 1's start
                // bound runs from its end, not the line's, or it is spent
                // (lamp-52e6, request 9: the yes to the face ended "my
                // thoughts are slow").
                if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
                    return Err(Stop::Gone);
                }
                if result["ok"] == true {
                    ran_tool.store(true, Ordering::Relaxed);
                    dispatched.store(true, Ordering::Relaxed);
                    let name = call
                        .args
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .trim()
                        .to_owned();
                    let now = (shared.clock)();
                    if let Ok(mut saved) = shared.saved_by_hold.lock() {
                        *saved = Some((request, name, result.clone(), now));
                    }
                    note_face_kept(shared, now);
                    eprintln!("lamp-voice second: request {request}: ran the held setup face save");
                    messages.push(Message::system(format!(
                        "(For you to know: they said yes to keeping their face, so it is kept now, with this result: {result}. Say in a few words that you will know them, and do not call remember_my_face again for it.)"
                    )));
                } else {
                    eprintln!(
                        "lamp-voice second: request {request}: the held setup face save kept nothing"
                    );
                    let why = result["error"].as_str().unwrap_or("the eyes kept nothing");
                    messages.push(Message::system(format!(
                        "(For you to know: they said yes, but their face could not be kept: {why}. Do not say you will know their face; you may ask them to look at you and try again.)"
                    )));
                }
            }
        }
        // Their plain yes to the read-back, its held face save dropped all
        // the same: told why, so the model neither says it will know them
        // nor makes up a reason.
        if let Some(why) = held_save_dropped {
            messages.push(Message::system(format!(
                "(For you to know: they said yes, but their face could not be kept: {why}. Do not say you will know their face; you may ask them to look at you and try again.)"
            )));
        }
        // Their plain yes to the name said back, with no yes to their face
        // yet: the model asks setup's face question, and the face waits for
        // its yes ([`SetupSave::AskFace`]).
        if let Some(name) = face_to_ask {
            messages.push(Message::system(format!(
                "(For you to know: they said yes to their name, {name}, and their face is not kept yet. Ask only this now, in the language you are speaking: \"May I remember your face, so I know you next time?\" Do not call remember_my_face, and do not say you will look at or know their face, until they say yes to it.)"
            )));
        }
        // Their yes to the new name runs the face rename held for it
        // ([`held_rename::HeldRename`]), before round 1, through the same
        // runner and checks as a model call; the model is told the result.
        // Read before a held forget ran: never told past its clean start.
        let mut rename_told = rename_note.filter(|_| !forgot_before_question);
        if let Some(call) = held_rename_runs.take() {
            let name = call
                .args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let by_rule = shared
                .hold
                .as_ref()
                .is_some_and(|hold| hold(request, &call.name));
            if by_rule {
                eprintln!(
                    "lamp-voice second: request {request}: dropped the held face rename: the line is held"
                );
            } else {
                let result = run_tool(shared, request, heard, &call, scope.as_ref()).await;
                if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
                    return Err(Stop::Gone);
                }
                if result["ok"] == true {
                    ran_tool.store(true, Ordering::Relaxed);
                    dispatched.store(true, Ordering::Relaxed);
                    held_rename::ran(shared, request, &name);
                    eprintln!("lamp-voice second: request {request}: ran the held face rename");
                    messages.push(Message::system(held_rename::ran_note(&name, &result)));
                    rename_told = None;
                } else {
                    eprintln!(
                        "lamp-voice second: request {request}: the held face rename renamed nothing"
                    );
                    let why = result["error"]
                        .as_str()
                        .unwrap_or("the eyes renamed nothing");
                    messages.push(Message::system(held_rename::not_ran_note(&name, why)));
                }
            }
        }
        if let Some(note) = held_rename_dropped.filter(|_| !forgot_before_question) {
            messages.push(Message::system(note));
        }
        if let Some(note) = rename_told {
            messages.push(Message::system(note));
        }
        // A make refused for the person's own words for its start (#8469,
        // [`crate::make_skill_local::their_ask_told`]), and what the model
        // was told: the person spoke once, so a later make in this request
        // makes nothing and is given this answer, never one of the model's
        // own words for its start (lamp-06c1: round 2 kept "go pebble").
        let mut their_ask_told: Option<Value> = None;
        // The skill turned off the lamp turned on for the ask and ran
        // (`LAMP_MADE_SKILL_OFF_SAID`), and what the model was told of it: a
        // model's call of it after is given this answer, never run again.
        let mut on_ran: Option<((String, Value), Value)> = None;
        // A skill they made or added turned off (`LAMP_MADE_SKILL_OFF_SAID`,
        // #7562's row on lamp-9adf, 18 Nov 03:2x): turned back on only by
        // `make_skill`'s `turn_on`, never said on without it. Two small
        // local files read; nothing when none is off.
        if let Some(note) = crate::made_turn::off_note_here(request, heard) {
            messages.push(Message::system(note));
        }
        if let Some(told) = unseen_yes {
            messages.push(Message::system(told));
        }
        if !forgot_before_question && !only_notes {
            messages.push(question);
        } else {
            seeing = false;
        }
        // What round 1 was asked, kept for the rounds after it.
        if let Some(prepared) = &prepared {
            messages.clone_from(&prepared.messages);
        }
        let mut asked_at = messages.len() - 1;
        // Whether round 1 was asked again without the history's kept calls
        // ([`without_kept_calls`]), once.
        let mut kept_calls_dropped = false;
        // A held line answering cut words goes on from the rounds their
        // answer finished (#5026).
        // After a forget run before the question, none: they carry what was
        // said before it (#4848).
        let rounds = if forgot_before_question {
            Vec::new()
        } else {
            carried_rounds(shared, request)
        };
        // The request's change of the schedule, kept whole across all its
        // rounds against the hearing rule's holds (`policy_holds::Change`,
        // Fifth's gate on lamp-52e6 at 16714: a cancel ran, its set was held
        // a round later, and no timer was left).
        let mut change = crate::policy_holds::Change::default();
        // A skill the person made or added turned off and on by voice
        // (`LAMP_MADE_SKILL_OFF_SAID`, #7562's rows on lamp-9adf, 18 Nov):
        // whether a `turn_on` turned one on in this turn (its function's
        // answer that it is off is then [`crate::made_turn::just_on`]); the
        // note of a turn's candidates still unchosen, and whether the turn
        // was asked once more for them already.
        let mut turned_on_now = false;
        // The made skill the model's own `turn_on` turned on in this turn:
        // its run now after is said with the undo line (#7562's request 9).
        let mut model_on: Option<String> = None;
        if !rounds.is_empty() {
            eprintln!(
                "lamp-voice second: request {request} goes on from {} messages of the cut answer's finished rounds",
                rounds.len()
            );
            messages.extend(rounds);
        }
        // Round 1's bounds run from here or from a held setup face save's end.
        let mut named_asked_again = false;
        // A line said to the lamp by name answered with no words, asked once
        // more (`LAMP_NO_WORDS_AGAIN`, #3704).
        let mut no_words_asked_again = false;
        // A reply that only narrated a call as words, asked once more.
        let mut aloud_asked_again = false;
        // Whether an earlier round of the turn called anything: a turn
        // answered with its calls' own line is one whose first calls are
        // all short (#2877).
        let mut called_earlier = false;
        // `LAMP_LOOK_BEFORE_WORDS`: whether a round before called anything
        // but a `not_for_me` not taken: a round asked again after a named
        // decline starts watching afresh, as round 1 (the re-check's P3 on
        // #9612). Apart from `called_earlier`, whose readers (the decline's
        // ask again) count that call, so the switch off is unchanged.
        let mut look_called_earlier = false;
        // Whether the coordinator was told this request called a linked
        // service (`ProviderOutput::ServiceCalled`): once a request.
        let mut service_told = false;
        // Only rounds told that the acting part already answered may use
        // the nonspoken marker. It never changes an ordinary first round.
        let mut answered_at_once = false;
        // A line that is only a yes, just after this scope's memory write
        // was done (lamp-06c1, build 10538, 6 Nov, S13 req 339: "Yes.
        // Please forget it." after a done forget was answered with a
        // `recall`, and the lamp asked again what to forget): the model is
        // told before round 1 that it is done already. With
        // `LAMP_MEMORY_KEEP_HEARD` only, as `heard::yes_alone` is. A done
        // keep or change backs this turn's "Kept.", as a held keep's does.
        let done_already = (heard && !held_forget_ran)
            .then(|| crate::remember::heard::done_already(request, scope.as_ref()))
            .flatten();
        if let Some((Some(note), _)) = &done_already {
            messages.push(Message::system(note.clone()));
        }
        // (#7346): a spoken line is tried as an ask
        // with no model at the usage limit, at round 1 only.
        let limit_local = shared.limit_local && heard && !quoted;
        // And a due timer or reminder is rung with its own line (#7642).
        let limit_ring_timer = match asked {
            Asker::Reminder { timer } if shared.limit_local => Some(timer),
            _ => None,
        };
        // `LAMP_LOOK_BEFORE_WORDS` ([`crate::look_first`]): in a spoken turn
        // offered the look, once the answer opens with the lamp's words for
        // a look, nothing more the model writes in that round is said or
        // kept; the round ends in the look. Read before any other hold, so
        // none of them, nor the round's text, ever has those words.
        let mut look_first = (shared.look_before_words && shared.look_by_call && heard)
            .then(crate::look_first::LookFirst::default);
        // The switch that made the hold, for its journal lines: this one, or
        // `LAMP_LOOK_SAYS_AT_ONCE` for a round whose phrase was said as it
        // was asked.
        let mut look_first_by = crate::look_first::ENVIRONMENT;
        // `LAMP_LOOK_SAYS_AT_ONCE` ([`crate::look_at_once`]): whether this
        // spoken line said the look's phrase as its round 1 was asked; whether
        // this is the look turn after such a line; and, for either, the
        // answer's own leading look phrase, never said again.
        let mut said_at_once = false;
        let at_once_look =
            looking && !searching && shared.look_says_at_once && said_at_once_for(shared, request);
        let mut look_said = at_once_look.then(crate::look_at_once::LookSaid::default);
        if at_once_look {
            eprintln!(
                "lamp-voice second: request {request}: the look turn after a look phrase said at once: its own leading look phrase is not said, and it never ends in silence ({})",
                crate::look_at_once::ENVIRONMENT
            );
        }
        let mut round = 0;
        // Reserve the last round for speaking, within the same cap.
        let mut past_cap_from = 0;
        while round < MAX_ROUNDS {
            let words_round = round + 1 == MAX_ROUNDS;
            // `LAMP_LOOK_BEFORE_WORDS` holds within one round only (#9612's
            // review): every round starts watching again, so a round asked
            // again (a skill-choice retry, the retry after a named
            // not_for_me) is never held for the last round's "Let me
            // look."; and once any round has called something (a service
            // read, a recall), the rounds after it answer from what those
            // calls found and are never held, nor end in a look.
            if look_first.is_some() {
                let held = look_first
                    .as_ref()
                    .filter(|first| first.said())
                    .map(crate::look_first::LookFirst::held);
                if let Some(held) = held {
                    look_first_line(
                        request,
                        round,
                        held,
                        "the round was asked again, so the hold starts over",
                        look_first_by,
                    );
                }
                // Where `LAMP_LOOK_BEFORE_WORDS` made the hold; one made only
                // for the look's phrase said at once (`LAMP_LOOK_SAYS_AT_ONCE`)
                // holds its round 1 alone.
                look_first = look_first_for_round(
                    shared.look_before_words && shared.look_by_call && heard,
                    look_called_earlier,
                );
                look_first_by = crate::look_first::ENVIRONMENT;
            }
            if words_round {
                past_cap_from = queue.pieces;
                eprintln!(
                    "lamp-voice second: request {request}: final chat round of {MAX_ROUNDS}: answer from the completed calls"
                );
                messages.push(Message::system(WORDS_AFTER_CAP_NOTE));
            }
            if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
                return Err(Stop::Gone);
            }
            round += 1;
            // What the voice was given before this round: whether it said any.
            let pieces_before = queue.pieces;
            let mut refused = false;
            let told = if quoted || words_round {
                ChatTold::Only(&[])
            } else {
                told_for(scope.as_ref())
            };
            if logs_prompt {
                // Round 1 begun early is asked as it was begun.
                let asked = match &prepared {
                    Some(prepared) if round == 1 && !quoted => &prepared.messages,
                    _ => &messages,
                };
                shared.log_prompt((request, round), asked, told);
            }
            // Already at the usage limit: a plain light or volume ask is
            // done at once, and any other line ends as the limit does, with
            // no chat asked (Heron on #7612: the
            // chat would only be refused again).
            if round == 1
                && !said_at_once
                && limit_local
                && shared.down.as_ref().is_some_and(|down| down.limited())
            {
                if !(limit_addressed
                    && limit_local_ask(shared, request, &heard_words, scope.as_ref()).await?)
                {
                    say_cannot(shared, request, heard).await?;
                }
                return Err(Stop::Failed(Fault::RateLimited));
            }
            // Already at the usage limit: a due timer or reminder is rung
            // with its own line, with no chat asked (#7642).
            if round == 1
                && let Some(timer) = limit_ring_timer
                && shared.down.as_ref().is_some_and(|down| down.limited())
                && limit_ring(shared, request, timer).await?
            {
                return Ok(());
            }
            // What round 1 was offered and forced, on the messages it is
            // asked as round 1's prompt log reads them, and whether the
            // line asks to make a skill: never a word (#8022 case 2).
            // `LAMP_LOOK_SAYS_AT_ONCE`: the force makes this spoken line's
            // round 1 call the look.
            let mut forces_look = false;
            if round == 1 && !quoted {
                let asked = prepared
                    .as_ref()
                    .map_or(&messages, |prepared| &prepared.messages);
                let without = withheld(scope.as_ref());
                let services = shared.services.as_ref();
                let forced = services.forced(asked, without);
                let line = round_one_line(
                    request,
                    |name| services.declares(asked, without, name),
                    forced,
                );
                eprintln!("{line}");
                forces_look = shared.look_says_at_once && heard && forced == Some(Some(LOOK_CALL));
                // Not with the usage limit known: its chat would be refused,
                // and a later ask hears nothing then (#7362), never "Let me
                // look." and a could-not-look line (the third review's P3).
                if forces_look && shared.down.as_ref().is_some_and(|down| down.limit_known()) {
                    forces_look = false;
                    eprintln!(
                        "lamp-voice second: request {request} chat round 1: the force makes it call {LOOK_CALL}, but the usage limit is known: no look phrase said at once ({})",
                        crate::look_at_once::ENVIRONMENT
                    );
                }
                // Which check refused a reminders line its force (#8181).
            }
            let mut stream = match prepared.take() {
                // Quoted lines and rounds beyond the cap declare no functions.
                _ if quoted || words_round => shared.services.chat_only(messages.clone(), &[]),
                Some(prepared) if round == 1 => {
                    if let Some(noted) = tools_noted
                        && let Ok(mut noted) = noted.lock()
                    {
                        noted.prepared = true;
                    }
                    if shared.measure_stages
                        && let Ok(mut times) = writing_times.lock()
                    {
                        times.wire.clone_from(&prepared.wire);
                    }
                    prepared.into_events()
                }
                _ => chat_for(shared, scope.as_ref(), messages.clone()),
            };
            // `LAMP_LOOK_SAYS_AT_ONCE`: the round the force makes call the
            // look is asked, so the lamp says it will look now, once a
            // turn, from its clip rendered ahead when there is one, rather
            // than after the model's call (lamp-6baf, 11 Dec, request 14:
            // 1647 ms after the words). Its own words are then held as a
            // round that opened with the phrase holds them, with
            // `LAMP_LOOK_BEFORE_WORDS` or without it, and a later round's
            // leading look phrase is not said again.
            if forces_look {
                if !std::mem::replace(&mut said_at_once, true) {
                    let line = shared.fixed(LOOKING);
                    let clip = shared.fixed_clips.kept(LOOKING);
                    eprintln!(
                        "lamp-voice second: request {request} chat round 1: the force makes it call {LOOK_CALL}: \"{LOOKING}\" said as the round is asked, {} ms after the words were heard{} ({})",
                        heard_at.elapsed().as_millis(),
                        if clip.is_some() {
                            ", from its clip rendered ahead"
                        } else {
                            ""
                        },
                        crate::look_at_once::ENVIRONMENT
                    );
                    // The look's ask kept now, before the phrase is pushed:
                    // a line that cuts in before the call parks it as it
                    // would a called look's. The coordinator is told the
                    // phrase is this line's, so the look its words ask is
                    // the one this line's ask joins.
                    look_asked_at_once(shared, request, scope.as_ref(), &heard_words);
                    let said = ProviderOutput::LookAtOnce {
                        request,
                        taken_back: false,
                    };
                    if !shared.emit(said).await {
                        return Err(Stop::Gone);
                    }
                    match clip {
                        Some(clip) => queue.push_clip(line, clip).await?,
                        None => queue.push(line.to_owned()).await?,
                    }
                    if let Some(session) = begun_session(shared, request)
                        && let Ok(mut said) = shared.look_said_at_once.lock()
                    {
                        *said = Some((session, request));
                    }
                }
                // Held whatever `LAMP_LOOK_BEFORE_WORDS` says: words before
                // the picture, in any language, never follow the phrase, and
                // a round with no call ends in the look its words would ask.
                look_first = Some(crate::look_first::LookFirst::said_already());
                look_first_by = crate::look_at_once::ENVIRONMENT;
                // Watched afresh as round 1 is asked (again): a round's own
                // words held, or a later round's first words, never open
                // with a second look phrase.
                look_said = Some(crate::look_at_once::LookSaid::default());
            }
            let round_wire = if shared.measure_stages && round == 1 {
                writing_times
                    .lock()
                    .ok()
                    .and_then(|times| times.wire.clone())
            } else {
                None
            };
            stream = stage_clocks::Wire::observing(round_wire.as_ref(), stream);
            let mut first = true;
            let mut split = Sentences::default();
            let mut text = String::new();
            let mut calling_tool = false;
            // A possible hearing veto must be resolved before the speaker
            // can report a change. Reuse the hearing rule, without parsing
            // the answer or waiting for another model decision.
            let may_hold = !words_round
                && shared.hold.as_ref().is_some_and(|hold| {
                    crate::policy_holds::SETS_TO_COME
                        .iter()
                        .any(|name| hold(request, name))
                });
            let mut before_result = may_hold.then(String::new);
            // After a turn's candidates, the round's words wait for its end
            let mut calls = Vec::new();
            let mut reasoning = None;
            let mut called_us = 0;
            let mut silent_after = answered_at_once.then(SilentAfter::default);
            // Tool text, tags and stage directions out of the round's text
            // before anything reads it (29e7 item 5); a listed speech tag
            // stays for the queue's own `Tags`.
            let mut stage = speech_tags::Stage::new(shared.speech_tags.is_some());
            // A reply's opening, held until it is known whether it narrates
            // a call as words ("Calling not_for_me.", lamp-06c1, 30 Oct);
            // one that does is never said, nor kept as the lamp's words for
            // the next turn to copy: that sentence is dropped, and the
            // function it names.
            let mut aloud_held = Some(String::new());
            let mut aloud: Option<String> = None;
            // The reply, when it was only a step's own word ("Louder.",
            // `not_speech::step_word_alone`): the same, told so.
            let mut step_alone: Option<String> = None;
            // The lamp's own make opening said for a bare make_skill call
            // in this round ([`crate::make_skill_agent::MAKE_OPENING`]).
            let mut make_opened = false;
            // The stream named a make_skill call's first argument in this
            // round: its decision on the opening stands.
            let mut make_argued = false;
            loop {
                let next = stream.next().await;
                let Some(event) = next else { break };
                let event = match event {
                    // A rejected picture ends this request. A retry without
                    // evidence cannot answer the same question.
                    Err(net::Error::Status(_))
                        if response_policy::rejected_picture(seeing, first, round) =>
                    {
                        if let Some(carrying) = carrying_ref {
                            carrying.put_back("the chat refused its still");
                        }
                        return queue
                            .push(shared.fixed(response_policy::FAILURE).to_owned())
                            .await;
                    }
                    Ok(event) => event,
                    Err(error) => {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round} failed after {} ms: {error}",
                            began.elapsed().as_millis()
                        );
                        crate::turn_ledger::failed_by(
                            request,
                            lamp_msgs::doctor::CallKind::Llm,
                            &error,
                            began.elapsed(),
                        );
                        // Refused with the history's kept calls in it: asked
                        // once more without them, in words only.
                        if first
                            && round == 1
                            && !kept_calls_dropped
                            && let net::Error::Status(status) = &error
                            && !passing(*status)
                            && let Some((without, dropped)) =
                                without_kept_calls(&messages[..asked_at])
                        {
                            eprintln!(
                                "lamp-voice second: request {request} the chat refused the history's {dropped} kept call message(s) ({status}); asked again without them"
                            );
                            messages.splice(..asked_at, without);
                            asked_at -= dropped;
                            kept_calls_dropped = true;
                            refused = true;
                            break;
                        }
                        // An onboarding fixed line whose chat failed before
                        // any word (a 402 in 0.9 s, lamp-52e6 29 Oct 07:35)
                        // is said in its own words, as one not begun in time.
                        if first
                            && round == 1
                            && let Some(words) = fixed.take()
                        {
                            eprintln!(
                                "lamp-voice second: request {request} chat round {round} failed; the onboarding line's own words are said"
                            );
                            shared.emit(ProviderOutput::OwnWordsSaid { request }).await;
                            queue.push(words).await?;
                            return Ok(());
                        }
                        // `LAMP_LOOK_SAYS_AT_ONCE`: after the look's phrase a
                        // round 1 that fails ends in the look as one not begun
                        // in time does, never in silence after the phrase. One
                        // the chat refused before any event (a usage limit, a
                        // 4xx) goes on to the refusal's own line below, and no
                        // look is asked for it (the independent review's P3).
                        let refused_at_once = round == 1
                            && said_at_once
                            && first
                            && match &error {
                                net::Error::UsageLimit(_) => true,
                                net::Error::Status(status) => (400..500).contains(status),
                                _ => false,
                            };
                        if round == 1 && said_at_once && !refused_at_once {
                            // A call streamed before the failure keeps its
                            // question and what they told for the look turn.
                            let args = calls
                                .iter()
                                .find(|call: &&net::ToolCall| call.name == LOOK_CALL)
                                .map(|call| crate::look_told::LookArgs::from_args(&call.args))
                                .unwrap_or_default();
                            look_after_its_phrase(
                                shared,
                                &mut queue,
                                (request, heard),
                                (scope.as_ref(), args),
                                &heard_words,
                                "failed",
                            )
                            .await?;
                            return Ok(());
                        }
                        // The look its phrase promised is taken back: its ask
                        // goes, and the coordinator is told, so it lets the
                        // look the phrase's words asked go however the turn
                        // ends (a failure, a timer rung at the limit): no
                        // still is sent for a refused round.
                        if refused_at_once {
                            eprintln!(
                                "lamp-voice second: request {request} chat round 1 was refused after its look phrase was said at once: no look is asked for it ({})",
                                crate::look_at_once::ENVIRONMENT
                            );
                            look_ask_taken_back(shared, request);
                            let taken_back = ProviderOutput::LookAtOnce {
                                request,
                                taken_back: true,
                            };
                            if !shared.emit(taken_back).await {
                                return Err(Stop::Gone);
                            }
                        }
                        // Whether the refusal's own line was said.
                        let mut refusal_said = false;
                        // A chat that answers with a refusal before any word
                        // is as down as one that never begins: a line, not
                        // silence (#1844's B). The slow line only for one
                        // that passes (429, a 5xx); a key, credit or request
                        // refused says it can't answer, with no promise
                        // (the Reviewer-lead's P3 on #3771). A usage limit,
                        // in the service's word or by 429s that last, says
                        // so (#7346).
                        let refusal = match error {
                            net::Error::Status(status) => Some((status, None)),
                            net::Error::UsageLimit(reset) => Some((429, Some(reset))),
                            _ => None,
                        };
                        if first
                            && round == 1
                            && let Some((status, word)) = refusal
                        {
                            let limited = shared.down.as_ref().and_then(|down| {
                                // A spent day read on the relay's answers
                                // (#7664) advances only the spoken notice.
                                let spent = crate::day_shed::worker_level()
                                    == crate::day_shed::Level::Spent;
                                down.refused(status, word.is_some(), spent)
                            });
                            if limited.is_some() {
                                // At the limit, a plain light or
                                // volume ask is done with no model instead,
                                // only on the service's own usage-limit
                                // word, not 429s that last (#7642).
                                if limit_local
                                    && word.is_some()
                                    && limit_addressed
                                    && limit_local_ask(
                                        shared,
                                        request,
                                        &heard_words,
                                        scope.as_ref(),
                                    )
                                    .await?
                                {
                                    return Err(Stop::Failed(fault(&error)));
                                }
                                // And a due timer or reminder is rung, on the
                                // same usage-limit word only: plain 429s that
                                // last fail the turn as before, for the item
                                // to be offered again (#7642).
                                if let Some(rung) = response_policy::ring_due(
                                    shared,
                                    request,
                                    limit_ring_timer,
                                    word.is_some(),
                                )
                                .await
                                {
                                    return rung;
                                }
                                if let Some(down) = &shared.down {
                                    down.limit_said();
                                }
                            }
                            refusal_said = say_cannot(shared, request, heard).await?;
                        }
                        // `LAMP_LOOK_SAYS_AT_ONCE`: never the phrase alone. A
                        // refusal that said nothing (the usage limit already
                        // said in this run, as `say_limit` keeps it, or a
                        // line not switched on or not rendered) is answered
                        // with "I couldn't get a good look." (the second
                        // review's P2: "Let me look." and then silence).
                        if refused_at_once && !refusal_said {
                            eprintln!(
                                "lamp-voice second: request {request} chat round 1 was refused after its look phrase with no line of its own said; the lamp says it could not look ({})",
                                crate::look_at_once::ENVIRONMENT
                            );
                            queue.push(shared.fixed(COULD_NOT_LOOK).to_owned()).await?;
                            return Ok(());
                        }
                        // `LAMP_LOOK_SAYS_AT_ONCE`: the look turn after the
                        // phrase said at once, failed before any of its
                        // answer was said, says it could not look, as one
                        // not begun in time does: never silence after it.
                        if at_once_look && !queue.started {
                            eprintln!(
                                "lamp-voice second: request {request} look round failed before any of its answer was said; the lamp says it could not look ({})",
                                crate::look_at_once::ENVIRONMENT
                            );
                            queue.push(shared.fixed(COULD_NOT_LOOK).to_owned()).await?;
                            return Ok(());
                        }
                        return Err(Stop::Failed(fault(&error)));
                    }
                };
                if first {
                    first = false;
                    if round == 1 {
                        reached(&writing_times, |times| &mut times.chat);
                    }
                    if let Some(down) = &shared.down {
                        down.answered();
                    }
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round} first event in {} ms",
                        began.elapsed().as_millis()
                    );
                }
                // Round 1 names a make_skill call for a new skill with no
                // words before it and nothing said yet (lamp-9adf, 18 Nov,
                // #7554: a bare call's first audio at 8104 ms, after the
                // make and round 2): the lamp says the make's own opening
                // at once, once, from its clip rendered ahead. Words the
                // model gave are said as they came instead. A new make is
                // a call whose arguments name its `request`; a remove, a
                // run, a list or a yes gives its own argument alone and is
                // said nothing first. Both paths read that one rule, and
                // neither weighs what else the call carries: the stream
                // must decide before the rest of the arguments come, so
                // it reads the first argument's name
                // ([`ChatEvent::Argued`]); with no stream event for the
                // round's make_skill calls their whole calls are read, for
                // a `request` among the arguments (parsed, they keep no
                // order). Once the stream named a make_skill argument,
                // its decision stands and the whole calls are not read
                // again for it, but a `given_name` first (#7911), which
                // the schema's sorted keys stream first in any call that
                // carries it: it decides nothing, and the whole calls do.
                let new_make = match &event {
                    ChatEvent::Argued(name, first) if name == crate::made_skill::MAKE => {
                        match crate::make_skill_local::new_make_argument(first) {
                            Some(new) => {
                                make_argued = true;
                                new
                            }
                            // `given_name` first decides nothing: the
                            // whole calls do, by their `request`.
                            None => false,
                        }
                    }
                    ChatEvent::ToolCalls(asked) if !words_round && !make_argued => {
                        asked.iter().any(|call| {
                            call.name == crate::made_skill::MAKE
                                && crate::make_skill_local::asks_a_new_make(&call.args)
                        })
                    }
                    _ => false,
                };
                // Not while another make is under way or waits
                // (`LAMP_MAKE_QUEUE`, #7679; never with it off): this one
                // waits its turn, and its one line is "I'll make it next",
                // never "I'll make it now" before it. One lock, no I/O.
                // Nor after a make refused for the person's own words for
                // its start (#8469): a later one makes nothing.
                if new_make
                    && round == 1
                    && their_ask_told.is_none()
                    && !queue.started
                    && !text.chars().any(char::is_alphanumeric)
                    && !crate::make_queue::busy()
                    && !std::mem::replace(&mut make_opened, true)
                {
                    let english = crate::make_skill_agent::MAKE_OPENING;
                    let line = shared.fixed(english);
                    let clip = shared.fixed_clips.kept(english);
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: a make_skill call named with no words before it: the lamp's opening said, {} ms in{}",
                        began.elapsed().as_millis(),
                        if clip.is_some() {
                            ", from its clip rendered ahead"
                        } else {
                            ""
                        }
                    );
                    match clip {
                        Some(clip) => queue.push_clip(line, clip).await?,
                        None => queue.push(line.to_owned()).await?,
                    }
                }
                match event {
                    ChatEvent::Calling(_) | ChatEvent::Argued(..) => calling_tool = !words_round,
                    // Once a call starts, its outcome is still unknown.
                    ChatEvent::Text(_) if calling_tool || !calls.is_empty() => continue,
                    ChatEvent::Text(piece) => {
                        let piece = match silent_after.as_mut() {
                            Some(silent) => silent.piece(piece),
                            None => piece,
                        };
                        let piece = stage.piece(&piece);
                        if piece.is_empty() {
                            continue;
                        }
                        // After the lamp's words for a look, held: never
                        // said, never the round's text (`LAMP_LOOK_BEFORE_WORDS`).
                        let piece = match look_first.as_mut() {
                            None => piece,
                            Some(first) => match first.piece(piece) {
                                Some(piece) if !piece.is_empty() => piece,
                                _ => continue,
                            },
                        };
                        // The lamp said its look phrase already: the answer's
                        // own leading one is never said again, nor kept as
                        // its words (`LAMP_LOOK_SAYS_AT_ONCE`).
                        let piece = match look_said.as_mut() {
                            None => piece,
                            Some(said) => {
                                let before = said.dropped();
                                let piece = said.piece(piece);
                                if !before && said.dropped() {
                                    eprintln!(
                                        "lamp-voice second: request {request} chat round {round}: its answer's own look phrase is not said again ({})",
                                        crate::look_at_once::ENVIRONMENT
                                    );
                                }
                                match piece {
                                    Some(piece) => piece,
                                    None => continue,
                                }
                            }
                        };
                        text.push_str(&piece);
                        // A call narrated as words: its sentence goes, and
                        // what follows it is the reply.
                        let piece = match aloud_held.as_mut() {
                            None => piece,
                            Some(held) => {
                                held.push_str(&piece);
                                match crate::not_speech::opens_with_a_call_aloud(held, false) {
                                    None => continue,
                                    Some(None) => aloud_held.take().unwrap_or_default(),
                                    Some(Some((end, name))) => {
                                        let rest = held[end..].trim_start().to_owned();
                                        text.drain(..end);
                                        aloud_held = None;
                                        aloud = Some(name);
                                        if rest.is_empty() {
                                            continue;
                                        }
                                        rest
                                    }
                                }
                            }
                        };
                        // `LAMP_NOT_FOR_ME_WORDS`: nothing goes to the voice
                        // until the reply's opening is known; then what was
                        // held goes on as one piece.
                        let piece = match opening.as_mut() {
                            None => piece,
                            Some(held) => {
                                held.push_str(&piece);
                                match crate::not_speech::opens_not_for_me(held, false) {
                                    None => continue,
                                    Some(true) => {
                                        eprintln!(
                                            "lamp-voice second: request {request}: its reply opens with \"not for me\" on a line let out only as the conversation going on: taken as not_for_me, nothing said (LAMP_NOT_FOR_ME_WORDS)"
                                        );
                                        return Err(Stop::Declined);
                                    }
                                    Some(false) => opening.take().unwrap_or_default(),
                                }
                            }
                        };
                        // `LAMP_DECLINE_SILENT`: held to the round's end.
                        let piece = match decline_held.as_mut().or(before_result.as_mut()) {
                            None => piece,
                            Some(held) => {
                                held.push_str(&piece);
                                continue;
                            }
                        };
                        // The model has chosen to speak: the announcement
                        // need not wait for its first sentence.
                        // A call written as words opens nothing: no
                        // announcement for it (lamp-4ace, 17:12).
                        if piece.chars().any(char::is_alphanumeric)
                            && !crate::not_speech::names_a_function(&text)
                        {
                            queue.announce().await?;
                        }
                        let mut sentences = split.push(&piece);
                        // An opening that may yet offer to keep waits for
                        // its sentence's end (K2): "Want me to keep" alone
                        // would be said before its offer is known.
                        // So does a step word in the walk (#5890): its ask
                        // is read whole before it is said or dropped.
                        if sentences.is_empty()
                            && !queue.started
                            && !crate::onboarding::may_open_a_step(split.pending())
                        {
                            let marked = shared.first_at_mark.then(|| split.at_mark()).flatten();
                            sentences.extend(marked.or_else(|| split.clause()).or_else(|| {
                                shared.first_words.and_then(|words| split.words(words))
                            }));
                        }
                        for sentence in sentences {
                            queue.push(sentence).await?;
                        }
                    }
                    // The round past the cap declares no function: a call
                    // in it is never run.
                    ChatEvent::ToolCalls(asked) if words_round => eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} call(s) past the round cap not run",
                        asked.len()
                    ),
                    ChatEvent::ToolCalls(asked) => {
                        called_us = monotonic_us();
                        calls = asked;
                    }
                    ChatEvent::Reasoning(details) => reasoning = Some(details),
                    ChatEvent::Searched => {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round} searched the web in {} ms",
                            began.elapsed().as_millis()
                        )
                    }
                    ChatEvent::Done => break,
                }
            }
            if refused {
                // What the refused round wrote is not said.
                if let Some(held) = decline_held.as_mut() {
                    held.clear();
                }
                continue;
            }
            // A partial marker has not reached the other opening filters
            // yet. Give it to their normal end-of-round path too.
            // So does what the stage filter still waited on.
            let mut rest = silent_after
                .as_mut()
                .map(|silent| stage.piece(&silent.finish()))
                .unwrap_or_default();
            rest.push_str(&stage.finish());
            if !rest.is_empty()
                && let Some(first) = look_first.as_mut()
            {
                rest = first.piece(rest).unwrap_or_default();
            }
            // The lamp said its look phrase already: the round's last words,
            // and what was held of its opening, go through the same watch as
            // its streamed words (`LAMP_LOOK_SAYS_AT_ONCE`, the independent
            // review's P3).
            if let Some(said) = look_said.as_mut() {
                let before = said.dropped();
                let mut kept = if rest.is_empty() {
                    String::new()
                } else {
                    said.piece(rest).unwrap_or_default()
                };
                kept.push_str(&said.finish());
                if !before && said.dropped() {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: its answer's own look phrase is not said again ({})",
                        crate::look_at_once::ENVIRONMENT
                    );
                }
                rest = kept;
            }
            if !rest.is_empty() {
                text.push_str(&rest);
                aloud_held.get_or_insert_default().push_str(&rest);
            }
            // The round ended with its opening still not known whether it
            // narrates a call: whole now. A narration is not said.
            // A step's own word alone is one only while nothing was called
            // earlier in the turn: after a real step, it is the answer.
            if let Some(held) = aloud_held.take().filter(|held| !held.is_empty()) {
                let step = crate::not_speech::step_word_alone(&held, true)
                    .flatten()
                    .is_some();
                match crate::not_speech::opens_with_a_call_aloud(&held, true) {
                    Some(Some((end, name))) if !(step && called_earlier) => {
                        if step {
                            step_alone = Some(held.trim().to_owned());
                        }
                        text.drain(..end);
                        aloud = Some(name);
                    }
                    // No narration: on to the holds after it, else said.
                    _ => match opening.as_mut() {
                        Some(opening) => opening.push_str(&held),
                        None => {
                            for sentence in split.push(&held) {
                                queue.push(sentence).await?;
                            }
                        }
                    },
                }
            }
            // A call narrated as words was not said (lamp-06c1, 30 Oct).
            // With nothing else in its round, the model meant the call:
            // `not_for_me` is taken as the decline it names, unless the
            // line called the lamp by name to a face (#2191); another is
            // asked for once more, told to call it. So is a reply that was
            // only a step's own word ("Louder.", lamp-52e6, 3 Nov): beside
            // the step's call, the call's own line answers it.
            if let Some(name) = aloud.take() {
                match step_alone.as_deref() {
                    Some(word) => eprintln!(
                        "lamp-voice second: request {request} chat round {round}: its reply was only \"{word}\", {name}'s own word: not said, {} call(s) in its round",
                        calls.len()
                    ),
                    None => eprintln!(
                        "lamp-voice second: request {request} chat round {round}: its reply narrated a call of {name} as words: that sentence not said, {} call(s) in its round",
                        calls.len()
                    ),
                }
                if calls.is_empty() && !text.chars().any(char::is_alphanumeric) && !queue.started {
                    let named = heard
                        && shared
                            .named_to_a_face
                            .as_ref()
                            .is_some_and(|named| named(request));
                    if name == NOT_FOR_ME && !named {
                        return Err(Stop::Declined);
                    }
                    let asked_again = &mut aloud_asked_again;
                    if round < MAX_ROUNDS && !std::mem::replace(asked_again, true) {
                        messages.push(Message::system(match step_alone.take() {
                            Some(word) => step_alone_note(&word),
                            None => CALL_ALOUD_NOTE.to_owned(),
                        }));
                        continue;
                    }
                }
            }
            // The round ended with its opening still not known ("Not for"):
            // whole now, and said unless it is the decline.
            if let Some(held) = opening.take_if(|held| !held.is_empty()) {
                if crate::not_speech::opens_not_for_me(&held, true) == Some(true) {
                    eprintln!(
                        "lamp-voice second: request {request}: its reply is \"not for me\" on a line let out only as the conversation going on: taken as not_for_me, nothing said (LAMP_NOT_FOR_ME_WORDS)"
                    );
                    return Err(Stop::Declined);
                }
                match decline_held.as_mut().or(before_result.as_mut()) {
                    Some(declined) => declined.push_str(&held),
                    None => {
                        for sentence in split.push(&held) {
                            queue.push(sentence).await?;
                        }
                    }
                }
            }
            // `LAMP_DECLINE_SILENT`: round 1's words, held to its end. Beside
            // a `not_for_me` call none is said, whether the decline is taken
            // below or the model is asked once more; "not for me" written as
            // the reply is the decline itself. Else they go on as streamed,
            // now as one piece. Later rounds hold nothing.
            crate::confirmation::discard_prediction(
                may_hold,
                &calls,
                &mut text,
                &mut before_result,
                &mut decline_held,
            );
            if let Some(held) = decline_held
                .take()
                .or(before_result.filter(|s| !s.is_empty()))
            {
                if calls.iter().any(|call| call.name == NOT_FOR_ME) {
                    if held.chars().any(char::is_alphanumeric) {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: its words before not_for_me are not said (LAMP_DECLINE_SILENT)"
                        );
                    }
                } else if crate::not_speech::opens_not_for_me(&held, true) == Some(true) {
                    eprintln!(
                        "lamp-voice second: request {request}: its reply is \"not for me\" on a line that may not be for the lamp: taken as not_for_me, nothing said (LAMP_DECLINE_SILENT)"
                    );
                    return Err(Stop::Declined);
                } else {
                    let piece = held;
                    if piece.chars().any(char::is_alphanumeric)
                        && !crate::not_speech::names_a_function(&text)
                    {
                        queue.announce().await?;
                    }
                    for sentence in split.push(&piece) {
                        queue.push(sentence).await?;
                    }
                }
            }
            if let Some(noted) = tools_noted
                && let Ok(mut noted) = noted.lock()
            {
                noted.round(
                    shared.note_tools.then_some(shared.services.as_ref()),
                    &messages,
                    withheld(scope.as_ref()),
                    &calls,
                    quoted,
                );
            }
            // Before the unfinished last words are said.
            if !calls.is_empty() {
                let names: Vec<&str> = calls.iter().map(|call| call.name.as_str()).collect();
                eprintln!(
                    "lamp-voice second: request {request} chat round {round} called {}",
                    names.join(", ")
                );
            }
            // No call runs while its pause's grace keeps the answer back
            // (`LAMP_ENDPOINT_PAUSE_JOIN`, Reviewer-two on #4449): a line
            // begun in it cuts this one short, and a half request never
            // acts, as a chat begun early runs no tool
            // (`LAMP_SECOND_PREPARED`).
            if !calls.is_empty() && !shared.kept_for_the_pause(request).await {
                eprintln!(
                    "lamp-voice second: request {request} chat round {round}: a line began in its pause's grace: none of its {} call(s) runs (LAMP_ENDPOINT_PAUSE_JOIN)",
                    calls.len()
                );
                return Err(Stop::Gone);
            }
            // A round that calls anything but a wait's answer: no made
            // skill's remove is confirmed in this request (#6960), told
            // before any of its calls runs.
            crate::skill_write_yes::round_called(
                request,
                calls.iter().map(|call| (call.name.as_str(), &call.args)),
            );
            // The photo face's answer called: no yes is held for it after.
            if calls
                .iter()
                .any(|call| crate::photo_faces::is_tool(&call.name))
                && let Ok(mut asked) = shared.photo_asked_at.lock()
            {
                *asked = None;
            }
            // A linked service called (lamp-9adf, 4 Nov 21:45: "Let me
            // look." then `service_read` for a calendar, and a picture of
            // the room after it): the coordinator is told before the call
            // runs, while its words are still being said, so the turn's
            // "Let me look." takes no picture. Once a request.
            if !service_told && calls_a_service(&calls) {
                service_told = true;
                if !shared.emit(ProviderOutput::ServiceCalled { request }).await {
                    return Err(Stop::Gone);
                }
            }
            let first_calls = !called_earlier;
            called_earlier |= !calls.is_empty();
            if calls.iter().any(|call| call.name == NOT_FOR_ME) {
                let named = heard
                    && shared
                        .named_to_a_face
                        .as_ref()
                        .is_some_and(|named| named(request));
                if !named || std::mem::replace(&mut named_asked_again, true) {
                    return Err(Stop::Declined);
                }
                // Called by name while faced (#2191): the decline is not
                // taken, and the model is asked once more. Every call of
                // the round is answered so, none run: the next round calls
                // again what it needs.
                eprintln!(
                    "lamp-voice second: request {request} chat round {round}: not_for_me not taken: it began with the lamp's name said to a face turned to the lamp (LAMP_NAMED_ALWAYS); asked once more"
                );
                messages.push(Message::assistant_calls_with(
                    Some(std::mem::take(&mut text)),
                    &calls,
                    reasoning.take(),
                ));
                for call in &calls {
                    messages.push(Message::tool(
                        call.id.clone(),
                        NAMED_TO_A_FACE_ANSWER.to_owned(),
                    ));
                }
                continue;
            }
            // `LAMP_LOOK_BEFORE_WORDS`: only calls that go on to run end the
            // hold for the rounds after: a named decline's round, whatever
            // else it called, ran none of it (the re-check's P3 on #9612).
            look_called_earlier |= !calls.is_empty();
            // A look asked by its own call (#1712): the coordinator takes the
            // turn's full look, and the turn ends here; its picture comes in
            // the look turn after it. Only in a turn someone spoke.
            if shared.look_by_call && calls.iter().any(|call| call.name == LOOK_CALL) {
                if let Some(rest) = split.finish() {
                    queue.push(rest).await?;
                }
                let asked_look =
                    ask_look(shared, request, heard, (LOOK_CALL, Value::Null), None).await?;
                // What the model wrote with its look, and the line's words,
                // for the look turn (`LAMP_LOOK_TOLD`,
                // `LAMP_LOOK_KEPT_WITH_ASK`).
                if asked_look {
                    let args = calls
                        .iter()
                        .find(|call| call.name == LOOK_CALL)
                        .map(|call| crate::look_told::LookArgs::from_args(&call.args))
                        .unwrap_or_default();
                    look_asked_by_call(shared, request, scope.as_ref(), args, &heard_words);
                }
                if asked_look && !queue.started {
                    queue.push(shared.fixed(LOOKING).to_owned()).await?;
                } else if at_once_look && !queue.started {
                    // `LAMP_LOOK_SAYS_AT_ONCE`: the look turn after the
                    // phrase said at once asked for another look, which its
                    // own turn cannot take, with nothing said: it says it
                    // could not look, never silence after the phrase.
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: the look turn called {LOOK_CALL} with nothing said; the lamp says it could not look ({})",
                        crate::look_at_once::ENVIRONMENT
                    );
                    queue.push(shared.fixed(COULD_NOT_LOOK).to_owned()).await?;
                }
                if let Some(first) = look_first.as_ref().filter(|first| first.said()) {
                    look_first_line(
                        request,
                        round,
                        first.held(),
                        "its take_a_look call looks",
                        look_first_by,
                    );
                }
                return Ok(());
            }
            if let Some(rest) = split.finish() {
                queue.push(rest).await?;
            }
            // No words and no call, after nothing said or called in the
            // turn, to a line that began with the lamp's name: never silence
            // (`LAMP_NO_WORDS_AGAIN`, #3704). Asked once more; with no words
            // again, the lamp says it lost them.
            if calls.is_empty()
                && shared.no_words_again
                && asked == Asker::Spoken
                && !called_earlier
                && !queue.started
                && !text.chars().any(char::is_alphanumeric)
                && by_name
            {
                if !std::mem::replace(&mut no_words_asked_again, true) {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: no words and no call for a line begun with the lamp's name; asked once more (LAMP_NO_WORDS_AGAIN)"
                    );
                    messages.push(Message::system(NO_WORDS_AGAIN_NOTE.to_owned()));
                    continue;
                }
                eprintln!(
                    "lamp-voice second: request {request} chat round {round}: no words again for a line begun with the lamp's name; said \"{NO_WORDS_LINE}\" (LAMP_NO_WORDS_AGAIN)"
                );
                queue.push(shared.fixed(NO_WORDS_LINE).to_owned()).await?;
                return Ok(());
            }
            // `LAMP_LOOK_BEFORE_WORDS`: the answer said it would look and
            // called nothing (request 153 on lamp-6baf, 4 Dec): what it
            // wrote after its words was not said, and the look is asked now
            // as its call would ask it, with the line's words for the look
            // turn, so the picture comes as soon as "Let me look." is said.
            if calls.is_empty()
                && !service_told
                && let Some(first) = look_first.as_ref().filter(|first| first.said())
            {
                look_first_line(
                    request,
                    round,
                    first.held(),
                    "no call: the look is asked as its call would ask it",
                    look_first_by,
                );
                let asked_look =
                    ask_look(shared, request, heard, (LOOK_CALL, Value::Null), None).await?;
                if asked_look {
                    look_asked_by_call(
                        shared,
                        request,
                        scope.as_ref(),
                        crate::look_told::LookArgs::default(),
                        &heard_words,
                    );
                }
                if asked_look && !queue.started {
                    queue.push(shared.fixed(LOOKING).to_owned()).await?;
                }
                return Ok(());
            }
            if calls.is_empty() {
                if words_round && queue.pieces == pieces_before {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: no words past the round cap either; said \"{UNFINISHED_LINE}\""
                    );
                    queue.push(shared.fixed(UNFINISHED_LINE).to_owned()).await?;
                } else if at_once_look && !queue.started {
                    // `LAMP_LOOK_SAYS_AT_ONCE`: the look turn after the
                    // phrase said at once ended with nothing said (only a
                    // look phrase of its own, not said again): it says it
                    // could not look, never silence after the phrase.
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: the look turn said nothing; the lamp says it could not look ({})",
                        crate::look_at_once::ENVIRONMENT
                    );
                    queue.push(shared.fixed(COULD_NOT_LOOK).to_owned()).await?;
                }
                return Ok(());
            }
            // An add-on's quoted line calls nothing, though none was
            // declared: what it said is said, and the turn ends.
            if quoted {
                eprintln!(
                    "lamp-voice second: request {request} is an add-on's quoted line: its {} call(s) are refused, a quoted add-on turn calls nothing",
                    calls.len()
                );
                return Ok(());
            }
            // A reminder is only said: its words are data, never an ask
            // (as the Live route's tool gate holds it).
            if reminder {
                eprintln!(
                    "lamp-voice second: request {request} is a reminder: its calls are not run"
                );
                return Ok(());
            }
            // Its calls run now: the next round is out.
            // `LAMP_LOOK_BEFORE_WORDS`: an answer that said it would look and
            // called other functions instead ("Let me look." before a search
            // is a look-up): the rounds after answer from what they find, so
            // the hold is let go; what it held stays unsaid.
            if let Some(first) = look_first.as_mut().filter(|first| first.said()) {
                let held = first.let_go();
                look_first_line(
                    request,
                    round,
                    held,
                    &format!(
                        "it called {} other function(s), so the hold is let go for the rounds after",
                        calls.len()
                    ),
                    look_first_by,
                );
            }
            if std::mem::take(&mut seeing) {
                messages[asked_at] = words.clone();
            }
            // Words said before the calls, for the next round's note
            // (`LAMP_SECOND_SAID_ONCE`): never a call written as words, which
            // is not said.
            let said_once = (shared.said_once
                && text.chars().any(char::is_alphanumeric)
                && !crate::not_speech::names_a_function(&text))
            .then(|| said_once_note(&text));
            // A turn that may be answered with its calls' own line
            // (#2877): these are its first calls, no held
            // forget ran before them, and the model said no words beside
            // them. Any word is beyond the ask (a call written as words
            // too), and the turn goes on to its next round.
            let may_answer_short = shared.say_at_once
                && first_calls
                && !held_forget_ran
                && !text.chars().any(char::is_alphanumeric);
            // Or the model's own words came with those calls, though it is
            // told to say nothing beside them (`confirmation::with_instructions`):
            // when each call did what was asked, those words answered a single
            // ask, and the next round would only say it again
            // (`LAMP_SECOND_SAY_WITH_CALL`, the first builder's run on 31 Oct,
            // 15:34: "Warmer it is" once, but a second round after words has
            // said the change twice).
            let may_end_worded = shared.say_at_once
                && first_calls
                && !held_forget_ran
                && text.chars().any(char::is_alphanumeric)
                && !crate::not_speech::names_a_function(&text);
            // What each call was told, while every one may be answered short.
            let mut short_told: Vec<Value> = Vec::new();
            // A line that only asks to keep, round 1's first calls all
            // `remember`, no words beside them: one whose every keep was
            // refused with nobody known speaking is said plainly by the lamp
            // (#7877). Each
            // condition kept apart, for the journal when one fails.
            let only_remember = !calls.is_empty()
                && calls
                    .iter()
                    .all(|call| call.name == crate::remember::REMEMBER);
            let refused_gate = RefusedGate {
                heard,
                first_calls,
                held_forget_ran,
                worded: text.chars().any(char::is_alphanumeric),
                only_keeps: crate::keep_at_once::only_keeps_refused(&heard_words),
            };
            // What each `remember` was told, when every call is one.
            let mut refused_told: Vec<Value> = Vec::new();
            let round_at = messages.len();
            messages.push(Message::assistant_calls_with(
                Some(text),
                &calls,
                reasoning.take(),
            ));
            let mut forgot_this_round = false;
            // A forget they asked for, refused before the memory
            // ([`refused_forget_drops`], #10166): the thread goes
            // once every call of the round is answered, never before, so no
            // call of it loses the line it was heard in.
            // Their yes to the one-face forget held, as the model judged
            // it: its `forget` naming nothing else runs the held call
            // exactly, by its kept id and words, never the raw call; one
            // naming another thing is that other forget, and the held one
            // is kept ([`Taken::Agrees`]).
            if let Some(held) = held_forget_agreed.take() {
                agree_held_forget(
                    request,
                    round,
                    &heard_words,
                    held,
                    &mut calls,
                    scope.as_ref(),
                );
            }
            // A held forget dropped on this line (#7478): its note is the
            // answer to the model's call to that forget, by the same door,
            // and that call runs nothing; with no such call nothing is told
            // ([`Taken::OnForget`], the Reviewer-lead's P2 on #7490).
            let dropped_told = held_forget_dropped.take().and_then(|(held, note)| {
                told_on_forget(request, round, &heard_words, &held, &calls).map(|id| (id, note))
            });
            // A forget the model called, whatever becomes of it below
            // (held for their yes, asked about once, refused): its
            // exchange is kept out of the journal and the conversation it
            // was asked in is observed by no pass, as for one the memory
            // answers (#8038: decided by the call, never by the words).
            for call in &calls {
                crate::remember::forget_called(request, &call.name);
            }
            // A skill's call answered with `"look": true`, by its name, with
            // its arguments and its note for the picture
            // (`LAMP_SECOND_SKILL_LOOK`).
            let mut skill_looked: Option<(String, Value, Option<String>)> = None;
            let held_by_rule: Vec<bool> = calls
                .iter()
                .map(|call| {
                    shared
                        .hold
                        .as_ref()
                        .is_some_and(|hold| hold(request, &call.name))
                        || heard
                            && shared
                                .said_hold
                                .as_ref()
                                .is_some_and(|hold| hold(request, &call.name, &call.args))
                })
                .collect();
            // The Policy's decisions about a spoken turn's calls (#800,
            // #1712), waited for together: one `policy_holds::WAIT` for the
            // round, as the Live route parks a round's calls at once, never
            // one wait after another (the peer read on #1984: three actions
            // with the Policy down took 6 s). The lamp's own turns, and calls
            // the rule holds, are never put to it; a set the rule holds that
            // the request's change may yet free is (`Change::may_run`,
            // Reviewer-three's HOLD on #9003), so it runs only as the Policy
            // lets it.
            let may_run = change.may_run(
                &calls
                    .iter()
                    .zip(&held_by_rule)
                    .map(|(call, held)| (call.name.as_str(), *held))
                    .collect::<Vec<_>>(),
            );
            let policed: Vec<Policed> = match &shared.policy {
                Some(gate) if heard => {
                    let waits = calls.iter().zip(&may_run).map(|(call, may_run)| {
                        if !*may_run {
                            Box::pin(async { Policed::Run }) as BoxFuture<'static, Policed>
                        } else {
                            gate(request, call.name.clone())
                        }
                    });
                    let policed = futures_util::future::join_all(waits).await;
                    if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
                        return Err(Stop::Gone);
                    }
                    policed
                }
                _ => vec![Policed::Run; calls.len()],
            };
            // A held call still ends the turn even if a forget stops the batch.
            let policy_held = policed.contains(&Policed::Held);
            // A schedule call the hearing rule held in this round, which ends
            // the request after the round, and a set held in it by the rule
            // or the Policy (#9003).
            let mut hearing_held = false;
            let mut set_held = false;
            // An app the model started in this round took the line
            // (`start_app`, #7415): the round's other calls still run, as
            // they were asked ("turn the volume down and start the coach",
            // the Reviewer-lead's must-fix on #8131), and the request ends
            // as taken once they are answered. `reached` is how many calls
            // the loop came to, so none is left without a word.
            let mut app_took = false;
            let mut reached = 0;
            for (call_index, ((call, held), policed)) in
                calls.iter().zip(held_by_rule).zip(policed).enumerate()
            {
                reached = call_index + 1;
                // A call that can't run once an app holds the turn: another
                // `start_app` (the line is taken already), a skill made by
                // voice (its waiting line would speak over the app) and a
                // sleep (it would end the app's turn). Answered as not run
                // and journalled, never dropped without a word.
                if app_took
                    && (call.name == crate::app_triggers::START_APP
                        || call.name == crate::made_skill::MAKE
                        || crate::sleep_asked::is_tool(&call.name))
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: an app took the turn ({})",
                        call.name,
                        crate::app_triggers::ENVIRONMENT
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({"error": APP_TOOK_THE_TURN}).to_string(),
                    ));
                    continue;
                }
                if let Some((_, note)) = dropped_told.as_ref().filter(|(id, _)| *id == call.id) {
                    messages.push(Message::tool(call.id.clone(), note.clone()));
                    continue;
                }
                // The request's change of the schedule runs whole or not at
                // all, across its rounds (`policy_holds::Change`): a set the
                // rule holds runs once a cancel or a move of the request took
                // its one away, as the Policy lets it; a cancel or a move it
                // lets run is held once a set of the request was held.
                let judged = change.judge(&call.name, held);
                if judged == crate::policy_holds::Judged::Whole {
                    eprintln!(
                        "lamp-voice second: request {request} asked for {}: not held by the hearing rule, as a cancel or a move of the same request took its one away: the change runs whole",
                        call.name
                    );
                }
                let schedule_set = crate::policy_holds::SETS_TO_COME.contains(&call.name.as_str());
                if judged.held() {
                    eprintln!(
                        "lamp-voice second: request {request} asked for {}: held, {}",
                        call.name,
                        if judged == crate::policy_holds::Judged::Unchanged {
                            "as a set of the same request was held: nothing changes"
                        } else {
                            "nothing shows it was said to the lamp"
                        }
                    );
                    hearing_held |=
                        crate::policy_holds::SCHEDULE_HELD.contains(&call.name.as_str());
                    set_held |= schedule_set;
                    messages.push(Message::tool(
                        call.id.clone(),
                        crate::policy_holds::held().to_string(),
                    ));
                    continue;
                }
                if policed == Policed::Held {
                    set_held |= schedule_set;
                    messages.push(Message::tool(
                        call.id.clone(),
                        crate::policy_holds::held().to_string(),
                    ));
                    continue;
                }
                // A push on the body ended the search: its look is not
                // called again, so the base does not turn again, unless
                // the person asks in words (#2904).
                if shared
                    .search_pushed(|pushed| {
                        pushed.holds(request, heard, &call.name, &call.args, monotonic_us())
                    })
                    .unwrap_or(false)
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: {}",
                        call.name,
                        crate::search_pushed::WHY
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({"error": crate::search_pushed::HELD}).to_string(),
                    ));
                    continue;
                }
                // The lamp's own work, for a question about it later, as the
                // Live worker marks it for any turn not held (#829).
                if (crate::agent_tasks::is_tool(&call.name)
                    || crate::tools::is_schedule_tool(&call.name))
                    && let Some(did) = &shared.did
                {
                    did(Did::Worked(monotonic_us()));
                }
                // Or one their turn just before asked for by name.
                let asked_just_before = heard && asked_before.contains(&call.name.as_str());
                if let Some(told) = crate::speaker_memory::before_forget(
                    &call.name,
                    &call.args,
                    scope.as_ref(),
                    heard.then_some(heard_words.as_str()),
                    held_forget_ran,
                    ask_once_forget(shared, request, heard, &heard_words, call, scope.as_ref()),
                )
                .await
                {
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                let everything_refused = call.name == crate::remember::FORGET_EVERYTHING
                    && (everything_now == Some(false)
                        || (everything_now.is_none() && asks_now && !asked_just_before));
                if call.name != crate::remember::FORGET
                    && !held_forget_ran
                    && let Some(told) = hold_on_face_yes(
                        shared,
                        request,
                        (heard, &heard_words),
                        call,
                        scope.as_ref(),
                        everything_refused,
                    )
                {
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }

                role_on_request(request, heard, call, scope.as_ref());
                if one_face_refused(scope.as_ref(), call) {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE_READS)",
                        call.name
                    );
                    if refused_forget_drops(&call.name, forget_may_run) {
                        REFUSED_FORGET_WAITS.store(true, Ordering::Release);
                    }
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({ "error": ONE_FACE_FORGET }).to_string(),
                    ));
                    continue;
                }
                // `forget_everything` runs on a spoken turn only for its own
                // request's words asking for everything, their own ask just
                // before, or their yes to one held (run before round 1),
                // and never when these words refuse it or ask for something
                // less, whatever came before (lamp-06c1, 26 Oct; the HOLDs
                // on #3608). Called with no ask at all, it is held below.
                if call.name == crate::remember::FORGET_EVERYTHING
                    && heard
                    && (everything_now == Some(false)
                        || (everything_now.is_none() && asks_now && !asked_just_before))
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: their words ask for something else, or not to",
                        call.name
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({"error": crate::remember::NOT_ASKED_TO_FORGET_EVERYTHING})
                            .to_string(),
                    ));
                    continue;
                }
                // A spoken `forget_everything` from someone known never runs
                // on the turn that asks for it, however plainly (#3504, N3,
                // the person's decision, 27 Oct: "except my name" heard as
                // "accept my name" wiped one person). It is held and asked
                // about once, and only their yes to the hold runs it
                // ([`take_held_forget`], with the eyes' check that their face
                // said it), never an ask just before: a yes there is read
                // with no such check (the reviewer-lead's P2 on #3706).
                // Nobody known: as before, the memory refuses it.
                let everything_waits = call.name == crate::remember::FORGET_EVERYTHING
                    && heard
                    && forget_asker(scope.as_ref()).is_some();
                // Their yes to the one-face forget held, the model's call
                // already made the held one ([`agree_held_forget`]): it runs.
                // Not once the held forget ran before round 1 (#8185): the
                // model's own forget of it then is told it ran, never run
                // again.
                let agreed = !held_forget_ran
                    && call.name == crate::remember::FORGET
                    && scope
                        .as_ref()
                        .is_some_and(|scope| scope.agreed_forget(&call.args));
                if crate::remember::is_forget(&call.name)
                    && !agreed
                    && ((!forget_may_run && !asked_just_before) || everything_waits)
                {
                    let holding = match forget_asker(scope.as_ref()) {
                        _ if held_forget_ran => None,
                        Some(asker) if heard => {
                            Some(hold_forget(shared, request, call, asker, (shared.clock)()))
                        }
                        _ => Some(Holding::Stale),
                    };
                    let told = match holding {
                        None => serde_json::json!({"error": crate::remember::HELD_FORGET_RAN}),
                        Some(Holding::Held) => crate::remember::held_forget_told(&call.name),
                        Some(Holding::OneWaits) => {
                            serde_json::json!({"error": crate::remember::ONE_FORGET_HELD})
                        }
                        Some(Holding::Stale) => {
                            eprintln!(
                                "lamp-voice second: request {request} chat round {round}: {} not run: nothing they said asks to forget",
                                call.name
                            );
                            serde_json::json!({"error": crate::remember::NOT_ASKED_TO_FORGET})
                        }
                    };
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                if crate::remember::is_forget(&call.name) && asked_just_before && !forget_may_run {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} runs: their turn just before asked to forget",
                        call.name
                    );
                }
                // A carried line's keep (`LAMP_CONVERSATION_CARRIED_SAVES`)
                // waits for the carried person's yes, their face seen saying
                // it, and is never written now ([`hold_carried_keep`]).
                if call.name == crate::remember::REMEMBER
                    && let Some(lease) = scope.as_ref()
                    && let Some(person) = lease.saves_carried()
                {
                    let told = hold_carried_keep(
                        shared,
                        (request, &carried_line),
                        heard,
                        call,
                        lease,
                        person,
                    );
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                // A face rename their yes already ran
                // ([`held_rename::HeldRename`]): never a second.
                if let Some(told) = held_rename::renamed_already(shared, request, call) {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: the held rename ran already",
                        call.name
                    );
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                // Words whose own write their go-ahead sent, answered again
                // (#5853): never a second write, nor one prepared again.
                if let Some(told) = sent_already(shared, request, &call.name) {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: the write their go-ahead asked for was already sent",
                        call.name
                    );
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                // The skill the heard words read back already: never run
                // by `use_skill`, nor read back twice (V2 on #6413).
                // A make after one refused for the person's own words for
                // its start (#8469): nothing made, the same answer given.
                if let Some(told) = &their_ask_told
                    && crate::make_skill_local::makes_a_skill(&call.name, &call.args)
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: a make in this request was refused for the person's own words for its start: told the same",
                        call.name
                    );
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                // The skill the heard words ran by its name already: never
                // run twice (#6772).
                // The skill turned off that the lamp turned on for the ask
                // and ran (`LAMP_MADE_SKILL_OFF_SAID`): never run twice.
                if let Some((ran, told)) = &on_ran
                    && crate::skill_named::same_skill_again(&call.name, &call.args, ran)
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: the lamp turned that skill on for the ask and ran it already",
                        call.name
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        crate::made_turn::ran_already(told).to_string(),
                    ));
                    continue;
                }
                // A face save their yes already ran ([`HeldSave`]): never a
                // second.
                if let Some(told) = saved_already(shared, request, call) {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: the held setup save kept it already",
                        call.name
                    );
                    messages.push(Message::tool(call.id.clone(), told.to_string()));
                    continue;
                }
                // A memory call on a line held only by a gap runs for no one,
                // by either runner: refused here, before the requested-audio
                // runner too, which never reaches `run_tool`'s own refusal
                // (Reviewer-two, 03:38 on #3614).
                if memory_refused(scope.as_ref(), &call.name) {
                    eprintln!(
                        "lamp-voice second: request {request}: a memory call on a line held only by a face's gap runs for no one"
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({ "error": HELD_MEMORY_CALL }).to_string(),
                    ));
                    continue;
                }
                // A memory write for words another request already tried one
                // for ([`WriteOwner`]): claimed by the first to send one, the
                // rest refused ([`claims_write`]).
                if writes_memory(&call.name)
                    && reaches_memory(shared, &call.name, scope.as_ref())
                    && !claims_write(memory_write_owner.as_ref(), request)
                {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: a memory write was already tried for these words",
                        call.name
                    );
                    messages.push(Message::tool(
                        call.id.clone(),
                        serde_json::json!({"error": CARRIED_MEMORY_WRITE}).to_string(),
                    ));
                    continue;
                }
                // The request's own ask for everything, as the guard above
                // read it (its words, or their ask just before), goes with
                // this call on its lease: only then does `forget_everything`
                // take the face too (#3564; Reviewer-two's P2s at 01:12 and
                // 02:20). Never on the tool's name alone.
                if call.name == crate::remember::FORGET_EVERYTHING
                    && heard
                    && (everything_now == Some(true) || asked_just_before)
                    && let Some(scope) = scope.as_ref()
                {
                    scope.mark_everything_asked(&EverythingShown(()));
                }
                ran_tool.store(true, Ordering::Relaxed);
                // An admitted forget (`forget`, `forget_everything`,
                // `forget_my_face`) ends a rename asked before it now,
                // before either runner is awaited: neither a scope
                // revoked at its return nor this turn dropped mid-await
                // leaves the proposal for a later turn (Reviewer-three on
                // #5792). Run or failed, they asked to forget it.
                if crate::remember::is_forget(&call.name) {
                    held_rename::forgot(shared, request);
                    forget_carried_context(shared);
                }
                // A voice make's waiting line is said in this turn as the
                // agent begins ([`said_while_made`], #6749).
                // `start_app` is refused, nothing sent, for a line let in
                // only as the conversation going on (another person's or the
                // TV's words must not start the owner's app) and while
                // the lamp waits on a yes to a task, forget or rename.
                let app_start_blocked = call.name == crate::app_triggers::START_APP
                    && (shared
                        .conversation_alone
                        .as_ref()
                        .and_then(|note| note(request))
                        == Some(worker::CONVERSATION_ALONE)
                        || lamp_awaits_an_answer(shared, request)
                        // A care turn (#7689 part 2): no app takes it.
                        || shared.care.as_ref().is_some_and(|care| care.is_turn(request)));
                // An installed app's tool (#8406): refused,
                // nothing sent, as `start_app` is for the same lines, and
                // otherwise checked and told to the app off the runtime's
                // thread, up to `app_tools::ANSWER_WITHIN`.
                let app_tool = crate::app_tools::is_app_function(&call.name);
                let app_tool_blocked = app_tool
                    && (lamp_awaits_an_answer(shared, request)
                        || shared.care.as_ref().is_some_and(|care| {
                            care.is_turn(request) || care.holds(Instant::now())
                        })
                        || shared.private_now.load(Ordering::SeqCst));
                let answering = async {
                    if app_tool {
                        let (function, args) = (call.name.clone(), call.args.clone());
                        let told = tokio::task::spawn_blocking(move || {
                            crate::app_tools::answer(
                                request,
                                &function,
                                &args,
                                app_tool_blocked,
                                crate::app_tools::now_ms(),
                            )
                        })
                        .await
                        .unwrap_or_else(|_| crate::tools::unavailable());
                        return crate::tools::ToolAnswer::plain(told);
                    }
                    if app_start_blocked {
                        eprintln!(
                            "lamp-voice second: request {request}: start_app refused: the line is not plainly for the lamp, an answer is awaited, or it is a care turn ({})",
                            crate::app_triggers::ENVIRONMENT
                        );
                        return crate::tools::ToolAnswer::plain(serde_json::json!({
                            "error": "not now: nothing was started"
                        }));
                    }
                    match (&shared.requested_audio, spoken) {
                        (Some((worker_boot, runner)), Some(turn)) if turn.captured => {
                            let context = lamp_msgs::RequestedAudioContext {
                                worker_boot: worker_boot.clone(),
                                provider_session: turn.session,
                                request,
                                privacy_generation: turn.privacy_generation,
                                call_id: call.id.clone(),
                                issued_us: called_us,
                            };
                            let mut answer = match scope
                                .as_ref()
                                .filter(|scope| audio_scope_current(scope, &context))
                            {
                                Some(scope) => {
                                    let (attempt, args) =
                                        send_attempt_in_context(shared, call, context_epoch);
                                    let running = runner(
                                        context.clone(),
                                        lamp_gemini::ToolCall {
                                            id: call.id.clone(),
                                            name: call.name.clone(),
                                            args,
                                        },
                                        scope.clone(),
                                    );
                                    sending(
                                        shared,
                                        (request, attempt),
                                        call,
                                        running,
                                        |answer: &crate::tools::ToolAnswer| answer.told.clone(),
                                    )
                                    .await
                                }
                                None => {
                                    crate::tools::ToolAnswer::plain(crate::tools::unavailable())
                                }
                            };
                            let now = monotonic_us();
                            answer.requested_audio = answer.requested_audio.filter(|offer| {
                                offer.check().is_ok()
                                    && offer.context == context
                                    && now >= offer.issued_us
                                    && now < offer.start_before_us
                            });
                            // A recording plays only for a line that asks to
                            // play (#5764): talk about music got one on
                            // lamp-52e6 on 9 Nov, the skill's "only when …
                            // explicitly asks" left to the model. Refused, and
                            // the model told so, never its "next" confirmation.
                            // A line that holds the called skill's own ask to
                            // play asks too (#5749).
                            if answer.requested_audio.is_some()
                                && !crate::requested_audio::asks_to_play(&heard_words)
                                && !shared.skill_asks.as_ref().is_some_and(|asks| {
                                    crate::requested_audio::asks_to_play_or_skill_ask(
                                        &heard_words,
                                        &asks(crate::skill_named::function_of(
                                            &call.name, &call.args,
                                        )),
                                    )
                                })
                            {
                                eprintln!(
                                    "lamp-voice second: request {request}: {} offered a recording for a line that did not ask to play; refused",
                                    call.name
                                );
                                answer = crate::tools::ToolAnswer::plain(serde_json::json!({
                                    "error": crate::requested_audio::NOT_ASKED_TO_PLAY
                                }));
                            }
                            answer
                        }
                        _ => crate::tools::ToolAnswer::plain(
                            run_tool_in_context(
                                shared,
                                request,
                                heard,
                                call,
                                scope.as_ref(),
                                context_epoch,
                            )
                            .await,
                        ),
                    }
                };
                let mut answer = answering.await;
                if scope.as_ref().is_some_and(|scope| !scope.is_current()) {
                    return Err(Stop::Gone);
                }
                // A cancel or a move that took its one away lets the
                // request's sets after it run ([`crate::policy_holds::Change`]).
                change.ran(&call.name, &answer.told);
                // A plain keep by their face alone in view, or a memory call
                // ending one, for a bare forget after it (row 8654 L2).
                mark_kept_by_face(
                    shared,
                    (request, &heard_words),
                    call,
                    &answer.told,
                    scope.as_ref(),
                );
                // An app the model started (`start_app`, #7415) took the
                // line and speaks for itself: the request ends after this
                // round as the fast path's does, with no further round and
                // no words; the round's other calls are answered first.
                if call.name == crate::app_triggers::START_APP && answer.told["started"] == true {
                    eprintln!(
                        "lamp-voice second: request {request}: the model started an app, which took the line: the request ends after this round's other calls ({})",
                        crate::app_triggers::ENVIRONMENT
                    );
                    app_took = true;
                    continue;
                }
                // A recording offered once an app holds the turn would play
                // over the app: not played, and the model told so.
                if app_took && answer.requested_audio.is_some() {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} offered a recording after an app took the turn; not played ({})",
                        call.name,
                        crate::app_triggers::ENVIRONMENT
                    );
                    answer = crate::tools::ToolAnswer::plain(serde_json::json!({
                        "error": APP_TOOK_THE_TURN
                    }));
                }
                // A skill turned off, its function asked for on a heard line
                // (`LAMP_MADE_SKILL_OFF_SAID`; the first builder, 18:41 on 18
                // Nov, from the product owner: nothing is asked of the
                // person, an offer becomes the action and one line with an
                // undo): the lamp turns it on through `make_skill`'s own
                // `turn_on`, the owner's alone (a guest's is refused there and
                // told plainly), and runs it again in this turn. No words of
                // the line are read: the model's call of the skill is the ask.
                let mut on_for_ask: Option<String> = None;
                if crate::made_turn::ran_turned_off(&answer.told)
                    && !turned_on_now
                    && heard
                    && crate::made_skill::off_said_on()
                {
                    let (name, args) = crate::made_turn::on_for_ask(&call.name, &call.args);
                    let on = net::ToolCall {
                        extra: None,
                        id: crate::made_turn::ON_FOR_ASK_ID.into(),
                        name,
                        args,
                    };
                    let on_told = run_tool_in_context(
                        shared,
                        request,
                        heard,
                        &on,
                        scope.as_ref(),
                        context_epoch,
                    )
                    .await;
                    if crate::made_turn::turned(&on.name, &on.args, &on_told)
                        && on_told["off"] == false
                    {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: a skill turned off asked for use: turned on for the ask, run again (LAMP_MADE_SKILL_OFF_SAID)"
                        );
                        turned_on_now = true;
                        on_for_ask = Some(crate::made_turn::spoken_of(&call.name, &call.args));
                    } else {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: a skill turned off asked for use: not turned on, told so (LAMP_MADE_SKILL_OFF_SAID)"
                        );
                        answer.told = crate::made_turn::not_turned_on(&on_told);
                    }
                }
                // A skill's function still answered off just after a
                // `turn_on` turned it on in this turn ("turn on btc price
                // and run it", or the lamp's own above; lamp-skills reads
                // its `off` file again within 2 s): run again after a short
                // wait, at most `RERUNS` times; still off, told it was just
                // turned on, never that it is off. So for `make_skill`'s run
                // now of it, refused `made_run::STOPPED` (#7562's request 9).
                if turned_on_now && crate::made_turn::still_off(&call.name, &answer.told) {
                    for _ in 0..crate::made_turn::RERUNS {
                        tokio::time::sleep(crate::made_turn::RERUN_AFTER).await;
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: {} still off just after its turn on: run again (LAMP_MADE_SKILL_OFF_SAID)",
                            call.name
                        );
                        answer.told = run_tool_in_context(
                            shared,
                            request,
                            heard,
                            call,
                            scope.as_ref(),
                            context_epoch,
                        )
                        .await;
                        if !crate::made_turn::still_off(&call.name, &answer.told) {
                            break;
                        }
                    }
                    if crate::made_turn::still_off(&call.name, &answer.told) {
                        answer.told = crate::made_turn::just_on();
                    }
                }
                // A run that failed after a turn on in this turn for the ask
                // (the lamp's own above, or the model's `turn_on` then its
                // run now; Heron's P2 on #7562): the skill is turned off
                // again, as the owner had it, through `make_skill`'s own
                // `turn_off`, and said plainly that it didn't run and is
                // still off; never run again in this turn.
                if crate::made_skill::off_said_on()
                    && let Some(why) = crate::made_turn::failed_after_turn_on(
                        model_on.as_deref(),
                        on_for_ask.is_some(),
                        &call.name,
                        &answer.told,
                    )
                {
                    let spoken = on_for_ask.take().unwrap_or_else(|| {
                        crate::made_skill::spoken_name(model_on.as_deref().unwrap_or_default())
                    });
                    model_on = None;
                    let (name, args) = crate::made_turn::off_again(&spoken);
                    let off = net::ToolCall {
                        extra: None,
                        id: crate::made_turn::OFF_AGAIN_ID.into(),
                        name,
                        args,
                    };
                    let off_told = run_tool_in_context(
                        shared,
                        request,
                        heard,
                        &off,
                        scope.as_ref(),
                        context_epoch,
                    )
                    .await;
                    answer.told = if crate::made_turn::turned(&off.name, &off.args, &off_told)
                        && off_told["off"] == true
                    {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: a skill turned on for the ask didn't run: turned off again (LAMP_MADE_SKILL_OFF_SAID)"
                        );
                        turned_on_now = false;
                        crate::made_turn::not_run_still_off(&spoken, &why)
                    } else {
                        eprintln!(
                            "lamp-voice second: request {request} chat round {round}: a skill turned on for the ask didn't run, and wasn't turned off again (LAMP_MADE_SKILL_OFF_SAID)"
                        );
                        crate::made_turn::not_run_left_on(&spoken, &why)
                    };
                    on_ran = Some(((call.name.clone(), call.args.clone()), answer.told.clone()));
                }
                // The run now of the skill the model's own `turn_on` turned
                // on in this turn (#7562's row on lamp-9adf, 18 Nov, request
                // 9: "tell me a space fact with my space facts skill" was a
                // turn on, then, told so, its run): said with the undo line,
                // once in the turn (Heron's P3): a run of it again after is
                // said as any run.
                if let Some(told) = crate::made_run::ran_after_turn_on(
                    model_on.as_deref(),
                    &call.name,
                    &answer.told,
                ) {
                    answer.told = told;
                    model_on = None;
                }
                // Turned on for the ask: said with one line and its undo,
                // and never run again in this turn.
                if let Some(spoken) = on_for_ask {
                    answer.told = crate::made_turn::turned_on_for_ask(&spoken, &answer.told);
                    on_ran = Some(((call.name.clone(), call.args.clone()), answer.told.clone()));
                }
                if crate::made_turn::turned(&call.name, &call.args, &answer.told) {
                    if answer.told["off"] == false {
                        turned_on_now = true;
                        model_on = answer.told[crate::made_turn::TURN_ON]
                            .as_str()
                            .map(str::to_owned);
                    }
                }
                // The first setup save refused only for the read-back's yes
                // is held for that yes ([`HeldSave`]); any other answer to a
                // save drops one held.
                if call.name == crate::known_faces::REMEMBER {
                    if answer.told["ok"] == true {
                        note_face_kept(shared, (shared.clock)());
                    }
                    if heard && crate::known_faces::refused_for_the_read_back(&answer.told) {
                        hold_save(shared, request, call, scope.as_ref(), (shared.clock)());
                    } else {
                        drop_held_save(shared, request, "a new save call");
                    }
                    // A rename the answer asks about is held for their yes
                    // (`LAMP_NAMES_RENAME_YES`); any other drops one held.
                    held_rename::after_face_save(
                        shared,
                        request,
                        heard,
                        call,
                        &answer.told,
                        scope.as_ref(),
                    );
                }
                call_statuses.push(after_forget::status(&call.name, &answer.told));
                if crate::remember::is_forget(&call.name) {
                    context_epoch = shared.send_content_epoch.load(Ordering::Acquire);
                    messages = after_forget::context(
                        &shared.after_forget_instruction,
                        &words,
                        &call_statuses,
                        calls.len() - call_index - 1,
                    );
                    asked_at = messages.len() - 1;
                    seeing = false;
                    prepared = None;
                    answered_at_once = false;
                    forgot_this_round = true;
                    // Later calls were planned from the context just discarded.
                    // Ask again from the person's words, never run those arguments.
                    break;
                }
                // A finished task's news asked about (`check_agent_task`):
                // its key is never the model's, and the coordinator puts it
                // on this turn, so the tasks part is told it was heard once
                // the turn is heard whole, as on the Live route (#1390).
                if crate::agent_tasks::is_tool(&call.name)
                    && let Some(key) = crate::agent_tasks::take_news_key(&mut answer.told)
                {
                    eprintln!(
                        "lamp-voice second: request {request} was answered the news ({key}); it rides on the turn"
                    );
                    if !shared
                        .emit(ProviderOutput::NewsAnswered { request, key })
                        .await
                    {
                        return Err(Stop::Gone);
                    }
                }
                // Asked to sleep, and told the line to say (#3748): the
                // coordinator asks the sleep once this turn has played, as on
                // the Live route. Not now during onboarding: told otherwise.
                if (answer.sleep
                    || (crate::sleep_asked::is_tool(&call.name)
                        && answer.told == crate::sleep_asked::told(false)))
                    && !shared.emit(ProviderOutput::SleepAsked { request }).await
                {
                    return Err(Stop::Gone);
                }
                // A made skill run now by the owner's voice: kept by the
                // coordinator, whose say service lets its failure answer
                // this conversation (#7363); this process's record is never
                // read there (El's P1).
                // Noted in this process too, as under way, so a stop said to
                // the lamp while it is quiet can end it (#8475).
                if let Some(skill) = crate::made_run::ran_of(&answer.told) {
                    crate::made_run::ran_here(&skill, Instant::now());
                    if !shared
                        .emit(ProviderOutput::MadeRunNow { request, skill })
                        .await
                    {
                        return Err(Stop::Gone);
                    }
                }
                if skill_looked.is_none()
                    && answer.told["look"] == true
                    && shared
                        .skill_look
                        .as_ref()
                        .is_some_and(|skill| skill(&call.name))
                {
                    skill_looked = Some((
                        call.name.clone(),
                        call.args.clone(),
                        picture_note(&answer.told),
                    ));
                }
                if may_answer_short || may_end_worded {
                    short_told.push(answer.told.clone());
                }
                if only_remember {
                    refused_told.push(answer.told.clone());
                }
                let did = answer.told["remembered"] != false && answer.told.get("error").is_none();
                // What it did, for a later turn's history
                // (`LAMP_HISTORY_KEEPS_CALLS`): never the call for the rest
                // of the functions, which would give a later turn all of
                // them (`worker::few_tools`), and only as [`kept_args`]
                // keeps it: bare, or a light's, volume's or Schedule's call
                // with its own arguments (#5045(a): colour turns told as
                // words alone were copied as "Done." with no call, and a
                // timer turn as "Timer set." with none), or a service
                // write's with its service, action and send id, told its
                // status ([`kept_result`]).
                if did
                    && call.name != worker::MORE
                    && let Some(keep) = &shared.keeps_calls
                    && let Some((args, result)) =
                        kept_made(&call.name, &answer.told).or_else(|| {
                            kept_args(&call.name, &call.args)
                                .map(|args| (args, kept_result(&call.name, &answer.told)))
                        })
                {
                    keep(request, &call.name, &args, result);
                }
                // A call answered with an error is kept bare as failed
                // then ([`FAILED_THEN`]), told later only as a note after
                // its turn's words that it was that one try
                // ([`failed_then_note`]), never as a lasting state
                // (lamp-9adf at 13929, 17 Nov: "I couldn't reach … just
                // now" with `calls=none`, three asks in a row).
                if let Some(error) = answer.told.get("error")
                    && call.name != worker::MORE
                    && let Some(keep) = &shared.keeps_calls
                {
                    let moved = error
                        .as_str()
                        .is_some_and(|error| error.starts_with(CANNOT_MOVE_SAID));
                    keep(
                        request,
                        &call.name,
                        &serde_json::Value::Object(serde_json::Map::new()),
                        Some(if moved {
                            COULD_NOT_MOVE_THEN
                        } else {
                            FAILED_THEN
                        }),
                    );
                }
                if their_ask_told.is_none()
                    && crate::make_skill_local::makes_a_skill(&call.name, &call.args)
                    && crate::make_skill_local::their_ask_told(&answer.told)
                {
                    their_ask_told = Some(answer.told.clone());
                    let given = shared
                        .lamp_said
                        .lock()
                        .ok()
                        .filter(|said| said.0 == request)
                        .map_or(0, |said| said.1.len());
                    if let Ok(mut at) = their_ask_at.lock() {
                        *at = Some(given);
                    }
                }
                messages.push(Message::tool(call.id.clone(), answer.told.to_string()));
                if let Some(offer) = answer.requested_audio {
                    if !shared
                        .emit(ProviderOutput::RequestedAudio {
                            request,
                            session: offer.context.provider_session,
                            offer,
                        })
                        .await
                    {
                        return Err(Stop::Gone);
                    }
                    dispatched.store(true, Ordering::Relaxed);
                }
            }
            // A refused forget they asked for: what was said before it is
            // never told to a later turn (#10166). The reply this turn still
            // gives is recorded after, so the thread keeps it.
            if take_refused_forget_wait() {
                drop_refused_forget_talk("before the memory");
            }
            // An app took the line in this round: every call the loop came
            // to is answered; any it did not come to (a forget after the
            // start stops the batch) is journalled, and the request ends.
            if app_took {
                for call in &calls[reached..] {
                    eprintln!(
                        "lamp-voice second: request {request} chat round {round}: {} not run: an app took the turn ({})",
                        call.name,
                        crate::app_triggers::ENVIRONMENT
                    );
                }
                return Err(Stop::Taken);
            }
            // Every call answered: the round goes with the words if a line
            // cuts them now (#5026). After a forget, no round before it
            // goes (#4848): admission already cleared the retained rounds,
            // and this old batch must not put them back.
            // A send answered within its turn goes with the round, never
            // again on its own ([`sent_with_words`]).
            drop_sent_write(shared, Some(request));
            if forgot_this_round {
                drop_carried_rounds(shared, request);
            } else {
                carry_round(shared, request, context_epoch, &messages[round_at..]);
            }
            // A schedule call the hearing rule held ends the request here, as
            // a call the Policy holds does: the model is asked nothing more,
            // so no reply of its own can say the change was made, and with
            // nothing changed the lamp says nothing, as its held answer's
            // "Say nothing at all" always meant; the line may not have been
            // the lamp's. A set held, by either, after a cancel of the
            // request took its one away and nothing replaced it is said as
            // it stands; after a move, which set its one again, nothing is
            // missing (the first builder's rulings and Reviewer-three's P2
            // on #9003).
            if set_held && change.cancelled_unreplaced() {
                eprintln!(
                    "lamp-voice second: request {request}: a set was held after a cancel of the same request took its one away, with nothing replacing it; the turn ends here with the line that says so"
                );
                return queue
                    .push(shared.fixed(CANCELLED_NOT_SET_LINE).to_owned())
                    .await;
            }
            if hearing_held {
                eprintln!(
                    "lamp-voice second: request {request}: {} words were let out before a schedule call the hearing rule held; the turn ends here, and nothing more is said",
                    words_out.load(Ordering::Relaxed)
                );
                return Err(Stop::Held);
            }
            // Held: nothing more of the turn is said, as on the Live route,
            // where none of a held turn's sound is let out. What the model
            // said before its call may have gone out already: counted, for
            // the battery (the first builder on #1712, 20:46).
            if policy_held {
                eprintln!(
                    "lamp-voice second: request {request}: {} words were let out before a held call; the turn ends here, and nothing more is said",
                    words_out.load(Ordering::Relaxed)
                );
                return Err(Stop::Held);
            }
            if forgot_this_round {
                continue;
            }
            // A made skill the heard words started in code, run now, that
            // speaks its own words (`LAMP_MADE_SKILL_ASKS`,
            // `made_run::speaks_itself`): the turn ends here with no line of
            // the lamp's own, so the skill's say is the first thing heard,
            // never queued behind "Moon time is running now." (lamp-9adf,
            // 16 Nov 15:36: the skill's line came 20 s after the call, the
            // say service's quiet after the lamp's own turn). Refused, or a
            // run that says nothing itself, round 2 says what happened.
            // Every keep of a line that only asks to keep refused for want
            // of a known face (`LAMP_MEMORY_PERSONAL_NEEDS_FACE`, #7877):
            // the lamp says so itself, one true line that asks nothing, and
            // the turn ends with no second round, so no "Got it" is said
            // for what was not kept.
            let refused_all = only_remember
                && refused_told.len() == calls.len()
                && refused_told
                    .iter()
                    .all(crate::remember::needs_face::refused);
            if only_remember
                && refused_told
                    .iter()
                    .any(crate::remember::needs_face::refused)
                && let Some(why) = refused_gate.failed(refused_all)
            {
                eprintln!(
                    "lamp-voice second: request {request} chat round {round}: a keep refused with nobody known goes to round 2: {why} (LAMP_MEMORY_PERSONAL_NEEDS_FACE)"
                );
            }
            if refused_all && refused_gate.failed(true).is_none() {
                let line = shared.fixed(crate::remember::needs_face::REFUSED_LINE);
                eprintln!(
                    "lamp-voice second: request {request} chat round {round}: {} keep(s) refused, nobody known; the refusal said at once, and no round 2 is asked (LAMP_MEMORY_PERSONAL_NEEDS_FACE)",
                    calls.len()
                );
                queue.push(line.to_owned()).await?;
                return Ok(());
            }
            // A skill asked for a look (#941): as a look by its own call, the
            // coordinator takes the turn's full look once the lamp's words
            // play, and the turn ends here; its picture comes in the look
            // turn after it, with the skill's note for it. The lamp says it
            // will look itself rather than wait a round for the model to.
            // A look dropped (a turn the lamp wrote itself) ends nothing:
            // the next round answers with the skill's answer, as with the
            // switch off. In a search's own look turn
            // the skill's next look is taken though the lamp wrote the turn:
            // the person asked for the search, and lamp-skills ends it after
            // its last look. Every other turn the lamp wrote takes none
            // (#1146: pictures never chain with nobody speaking).
            if let Some((name, args, note)) = skill_looked
                && ask_look(shared, request, heard || searching, (&name, args), note).await?
            {
                if !queue.started {
                    queue.push(shared.fixed(LOOKING).to_owned()).await?;
                }
                return Ok(());
            }
            // Only results that survived the policy, hearing and forget boundaries
            // above can close a round. No second prompt to judge the speaker.
            use crate::confirmation::Delivery;
            match crate::confirmation::delivery(
                &calls,
                &short_told,
                reminded,
                &heard_words,
                may_answer_short,
                may_end_worded,
            ) {
                Some(Delivery::Finish(line)) => return queue.push(line).await,
                Some(Delivery::Continue(line)) => {
                    queue.push(line.clone()).await?;
                    messages.push(Message::system(said_at_once_note(&line)));
                    answered_at_once = true;
                }
                // Finish through the existing empty-queue fallback.
                Some(Delivery::AlreadySpoken) => break,
                None => {}
            }
            if let Some(note) = said_once {
                eprintln!(
                    "lamp-voice second: request {request} chat round {round} said words before its calls: the next round is told they were heard"
                );
                messages.push(Message::system(note));
            }
        }
        // Only a round past the cap that went on without ending the turn
        // (one refused) ends here: with no words of its own, the plain line
        // rather than nothing (#5826).
        if queue.pieces == past_cap_from {
            eprintln!(
                "lamp-voice second: request {request}: the rounds ran out with nothing found said; said \"{UNFINISHED_LINE}\""
            );
            queue.push(shared.fixed(UNFINISHED_LINE).to_owned()).await?;
        }
        Ok(())
    };
    let playback = Playback {
        shared,
        request,
        asked,
        heard_at,
        began,
        times: &times,
        spoke: &spoke,
        answered: &answered,
        words_out,
        first_reply_ms: &first_reply_ms,
        carrying: carrying.as_ref(),
        agent: false,
    };
    let writing = response_policy::respond(&playback, begun, writing);
    let saying = playback.say(queued);
    let ended = tokio::try_join!(writing, saying);
    // A stop said over a parked look ended it as the line took it (above);
    // any other line that played nothing puts it back before its turn's end
    // is told (below).
    // A request with a make refused for the person's own words for its
    // start (#8469): what the lamp said after it, for a lamp row to show
    // what the person heard.
    if let Some(given) = their_ask_said.lock().ok().and_then(|at| *at) {
        let after = shared
            .lamp_said
            .lock()
            .ok()
            .filter(|said| said.0 == request)
            .and_then(|said| said.1.get(given..).map(|words| words.trim().to_owned()))
            .unwrap_or_default();
        shared.their_ask_after_said(format!(
            "lamp-voice second: request {request}: a make was refused for the person's own words for its start; said after it: {after:?}"
        ));
    }
    report_reply(&playback, &ended, &ran, &turn_tools).await;
    // A forget held in this turn stands only on its answer said whole; one
    // held for a yes by their face whose answer asked nothing runs anyway
    // (the memory owner's call Q1 of 1 Dec on #8654), through the held
    // yes's own guards, never a `forget_everything` or `forget_my_face`
    // ([`runs_anyway`]). The model does not hear its result in this turn.
    if let Some((call, line)) = settle_held_forget(
        shared,
        request,
        ended.as_ref().ok().map(|(_, whole)| whole.as_str()),
    ) {
        let outcome = run_held_call(
            shared,
            (request, heard),
            (&call, line.as_deref(), true),
            scope_at_end.as_ref(),
            write_owner_at_end.as_ref(),
            (&ran, &acted),
        )
        .await;
        eprintln!(
            "lamp-voice second: request {request}: face-hold: {} ({}) (LAMP_ONE_FACE_FORGETS_ON_YES)",
            match outcome {
                HeldRun::Ran(_) => "ran: no_ask",
                HeldRun::LineHeld { .. } => "dropped: no_ask_line_held",
                HeldRun::WriteTaken => "dropped: no_ask_write_taken",
                HeldRun::Gone => "dropped: no_ask_gone",
            },
            call.name
        );
    }
    // Only declined, nothing said, run or done, with words it cut short
    // waiting on it (`LAMP_CUT_ASK_ANSWERED`, #5961): the turn is not over,
    // those words are answered in its place ([`answered_if_declined`]).
    // Else they are let go there.
    let in_its_place = matches!(ended, Err(Stop::Declined))
        && !ran.load(Ordering::Relaxed)
        && !answered.load(Ordering::Relaxed)
        && !acted.load(Ordering::Relaxed);
    let answered_in_place = shared.declined_in_place.lock().is_ok_and(|mut declined| {
        *declined == Some(request) && {
            if !in_its_place {
                *declined = None;
            }
            in_its_place
        }
    });
    if answered_in_place {
        // Its answer played nothing: a carried look goes back as parked
        // before the words in its place are answered (the re-review's P3 on
        // #9756), so the look goes on with its ask. Put back with the
        // `declined_in_place` lock released, so no other lock is ever taken
        // under it here.
        // Its put-back is told at the end of the answer in its place, only if
        // that plays nothing.
        if let Some(carrying) = carrying.as_ref() {
            carrying.put_back("its answer played nothing");
        }
        return;
    }
    // Only asking the person to wait ("One moment."), or ending with a
    // promise to check ("Let me look."), with nothing called:
    // the coordinator asks this route to go on, as it asks Gemini
    // (`LAMP_HOLDING_ANSWER`, `crate::holding_answer`; the first builder's
    // 22:54 on #1722). Only for someone who spoke.
    finish_reply(&playback, ended, &ran, &acted).await;
}

/// Both answer sources use the same bounded audio queue, delivery accounting,
/// privacy-aware monitoring and end-of-turn events.
struct Playback<'a> {
    agent: bool,
    shared: &'a Shared,
    request: u64,
    asked: Asker,
    heard_at: Instant,
    began: Instant,
    times: &'a Mutex<Times>,
    spoke: &'a AtomicBool,
    answered: &'a AtomicBool,
    words_out: &'a AtomicUsize,
    first_reply_ms: &'a Mutex<Option<u32>>,
    carrying: Option<&'a Carrying<'a>>,
}

impl Playback<'_> {
    async fn say(
        &self,
        mut queued: mpsc::Receiver<(String, Packets, bool)>,
    ) -> Result<String, Stop> {
        let Self {
            shared,
            request,
            asked,
            heard_at,
            began,
            times,
            spoke,
            answered,
            words_out,
            first_reply_ms,
            carrying,
            agent,
        } = *self;
        let mut after = false;
        // The answer's words, for a holding answer's check.
        let mut whole = String::new();
        // A piece the voice could not start twice (`services::UNSAID`,
        // #4338): said with the next piece, as one, so no sentence of the
        // answer is silently dropped.
        let mut carried: Option<String> = None;
        let mut pieces_said = 0;
        loop {
            let next = queued.recv().await;
            let Some((text, packets, ends)) = next else {
                break;
            };
            // Nothing of it goes out while its pause's grace keeps it back
            // (`LAMP_ENDPOINT_PAUSE_JOIN`): a line begun meanwhile cuts it
            // short unheard, and it says nothing more.
            if !shared.kept_for_the_pause(request).await {
                eprintln!(
                    "lamp-voice second: request {request}: a line began in its pause's grace: none of its answer is said (LAMP_ENDPOINT_PAUSE_JOIN)"
                );
                return Err(Stop::Gone);
            }
            // Its words, kept for a piece said with the next (#4338).
            let own = text.clone();
            // The announcement is heard, not written: the coordinator reads
            // an answer's opening words for its look ("Let me look.") and
            // for the body's gesture, and they are the model's (#1075 on
            // lamp-52e6: "My voice sounds… Let me look." took no look).
            // Sentences come trimmed: each after the first is said after a
            // space, so the lamp's words read "just now. Hmm," (#1014).
            let answering = agent || text != ANNOUNCEMENT;
            // The announcement's time counts in what was heard, its words
            // don't: they are never kept as the lamp's. Nor are the make's
            // opening's (#7554, [`crate::make_skill_agent::is_opening`]).
            shared.said_piece(
                request,
                (answering && (agent || !crate::make_skill_agent::is_opening(&text)))
                    .then_some(text.as_str()),
            );
            if answering {
                words_out.fetch_add(text.split_whitespace().count(), Ordering::Relaxed);
                if !agent {
                    whole.push(' ');
                }
                whole.push_str(&text);
                let words = ProviderOutput::Transcript {
                    request: Some(request),
                    text: if std::mem::replace(&mut after, true) && !agent {
                        format!(" {text}")
                    } else {
                        text
                    },
                    finished: false,
                };
                if !shared.emit(words).await {
                    return Err(Stop::Gone);
                }
            }
            // After a piece not said, this one is said with it, in order
            // (#4338): its own speech, already started, is let go. The two
            // go to the voice as the lamp's words, without the speech tags
            // (`LAMP_SECOND_SPEECH_TAGS`) the pieces were given apart.
            let (piece, mut packets) = match carried.take().filter(|_| answering) {
                Some(unsaid) => {
                    let joined = if agent {
                        format!("{unsaid}{own}")
                    } else {
                        format!("{unsaid} {own}")
                    };
                    eprintln!(
                        "lamp-voice second: request {request}: the piece not said goes with the next one, as one piece ({} words)",
                        joined.split_whitespace().count()
                    );
                    let speech = shared
                        .services
                        .speak_for(joined.clone(), net::Turn { request, heard_at });
                    (joined, speech)
                }
                None => (
                    own,
                    futures_util::stream::unfold(packets, |mut packets| async move {
                        packets.recv().await.map(|packet| (packet, packets))
                    })
                    .boxed(),
                ),
            };
            let mut played = false;
            let mut piece_samples = 0;
            loop {
                // Its first audio, too, is the next audio the gap's sound
                // waits for: the piece's words may come in time and its
                // audio not (row-8646).
                let packet = packets.next().await;
                let Some(packet) = packet else {
                    break;
                };
                let samples = match packet {
                    // Not started twice, and none of it played: kept for the
                    // next piece (#4338). The announcement is never carried.
                    Err(error) if services::unsaid(&error) && !played => {
                        if answering {
                            eprintln!(
                                "lamp-voice second: request {request}: a piece of the answer could not be started twice; it is said with the next piece"
                            );
                            carried = Some(piece);
                        }
                        break;
                    }
                    packet => packet.map_err(|error| Stop::Failed(fault(&error)))?,
                };
                played = true;
                if answering {
                    piece_samples += samples.len();
                }
                for part in samples.chunks(PACKET_SAMPLES) {
                    let audio = ProviderOutput::Audio {
                        spoken: answering,
                        request,
                        sequence: shared.sequence.fetch_add(1, Ordering::Relaxed) + 1,
                        provider_event_at_us: monotonic_us(),
                        source_frames: part.len(),
                        source_offset: 0,
                        samples: part.to_vec(),
                    };
                    // Its answer's first sound is handed on now: its words
                    // are no longer carried, before the await a newer line's
                    // cut could take them in, so words carried, joined and
                    // unsaid never had a sample at the speaker (El's and
                    // Fourteen's P3 on #3129).
                    if answering
                        && !answered.load(Ordering::Relaxed)
                        && let Ok(mut in_flight) = shared.in_flight.lock()
                    {
                        in_flight.take_if(|carried| carried.request == request);
                    }
                    // A carried look ends with this line, told before its
                    // answer's first audio (`LAMP_LOOK_CARRIES_STILL`).
                    if answering
                        && !answered.load(Ordering::Relaxed)
                        && let Some(carrying) = carrying
                    {
                        carrying.ended();
                    }
                    if !shared.emit(audio).await {
                        return Err(Stop::Gone);
                    }
                    shared.said_samples(request, part.len());
                    spoke.store(true, Ordering::Relaxed);
                    // The answer's, never the announcement's or a cue's.
                    if answering && !answered.swap(true, Ordering::Relaxed) {
                        if let Ok(mut last) = shared.answered_request.lock() {
                            *last = Some(request);
                        }
                        // Answered: a put-back it owed is never told.
                        shared.line_answered(request);
                        // The air's note, if this request was given it, is
                        // spent now its answer is heard.
                        if let Some((_, heard)) = &shared.air {
                            heard(request);
                        }
                        // An answer to someone, or the lamp's own turn or a
                        // reminder, which is no answer.
                        room(|room| {
                            if asked == Asker::Spoken {
                                room.spoke(request, monotonic_us());
                            } else {
                                room.spoke_unasked(request, monotonic_us());
                            }
                        });
                        // Its own turn heard: news someone may reply to.
                        if asked != Asker::Spoken
                            && let Some(did) = &shared.did
                        {
                            did(Did::Spoke(monotonic_us()));
                        }
                        reached(times, |times| &mut times.audio);
                        let first_ms = began.elapsed().as_millis();
                        eprintln!(
                            "lamp-voice second: request {request} first answer audio {first_ms} ms after the words were heard"
                        );
                        if let Ok(mut first) = first_reply_ms.lock() {
                            *first = Some(u32::try_from(first_ms).unwrap_or(u32::MAX));
                        }
                        if asked == Asker::Spoken {
                            worker::name_sounded(request);
                        }
                    }
                    if let Ok(mut at) = shared.answered_at.lock() {
                        *at = Some((shared.clock)());
                    }
                }
                // Each packet's words, as long as it plays, after the one
                // before it or from now.
                // Keep the playback clock for name recovery and speaker checks.
                if answering {
                    let until = shared.said_through(samples.len(), monotonic_us());
                    if let Some(did) = &shared.did {
                        did(Did::Said(request, until));
                    }
                    // Where a skill's yes is carried from (#7148).
                    if shared.skill_yes_carry {
                        crate::skill_write_yes::played_until(request, until);
                    }
                }
            }
            if answering && played {
                pieces_said += 1;
                eprintln!("{}", piece_audio_line(request, pieces_said, piece_samples));
            }
            // A make's waiting line on the one run path (#7371), played
            // whole: its generation is over, after its last audio, so the
            // lamp's playback ends and it thinks until the make's answer.
            // One carried unsaid ends nothing: it is said with the next.
            if ends
                && played
                && (!shared
                    .emit(ProviderOutput::GenerationComplete { request })
                    .await
                    || !shared.emit(ProviderOutput::MakeWaiting { request }).await)
            {
                return Err(Stop::Gone);
            }
        }
        // The answer's last piece could not be started twice: nothing came
        // after it to say it with (#4338).
        if carried.is_some() {
            eprintln!(
                "lamp-voice second: request {request}: the answer's last piece could not be started twice and was not said"
            );
        }
        // The lamp's words for the turn are over, said as the Live route
        // says its own are over: a last piece, empty and finished. Without
        // it, what reads the lamp's words line by line (the session's
        // records, `voice/said`) never had a line from this route (the
        // first builder, 19 Oct, lamp-4ace).
        if after {
            let done = ProviderOutput::Transcript {
                request: Some(request),
                text: String::new(),
                finished: true,
            };
            if !shared.emit(done).await {
                return Err(Stop::Gone);
            }
        }
        Ok(whole)
    }
}

async fn report_reply(
    playback: &Playback<'_>,
    ended: &Result<((), String), Stop>,
    ran: &AtomicBool,
    turn_tools: &Mutex<TurnTools>,
) {
    let Playback {
        shared,
        request,
        heard_at,
        times,
        first_reply_ms,
        ..
    } = *playback;
    if !matches!(ended, Err(Stop::Gone)) {
        say_owed_care_line(shared, request, heard_at).await;
    }
    if shared.note_tools
        && let Ok(noted) = turn_tools.lock()
    {
        shared.turn_tools_said(noted.line(request));
    }
    // The turn's decision (`voice/decision`, #7267): answered, with the
    // names its tools tally holds, once its model finished, or declined
    // after a tool ran (a decline before any is held back, `voice/turn`);
    // or failed, with the fault's category, or `gave_up` when its first
    // round never began. With its first answer audio's time and the line
    // it goes on from, when known.
    if let Some(told) = shared.decisions.as_ref() {
        let answered_here =
            ended.is_ok() || (matches!(ended, Err(Stop::Declined)) && ran.load(Ordering::Relaxed));
        let decision = match ended {
            Err(Stop::Failed(fault)) => Some(lamp_msgs::VoiceDecision::failed(
                request,
                &fault_code(fault),
            )),
            Err(Stop::GaveUp) => Some(lamp_msgs::VoiceDecision::failed(request, "gave_up")),
            _ if answered_here => turn_tools.lock().ok().map(|noted| {
                lamp_msgs::VoiceDecision::answered(request, noted.calls.keys().map(String::as_str))
            }),
            _ => None,
        };
        if let Some(mut decision) = decision {
            decision.first_reply_ms = first_reply_ms.lock().ok().and_then(|first| *first);
            decision.host_request = shared
                .hosted
                .lock()
                .ok()
                .and_then(|hosted| *hosted)
                .filter(|(of, _)| *of == request)
                .map(|(_, host)| host);
            told(decision);
        }
    }
    // The turn's exchange with the model (`voice/exchange`, #9211), once a
    // turn the lamp answered or that failed on its way, as its decision
    // is: its calls and stages' times, its words if they were kept. A line
    // declined or held has none, so its words go nowhere; only an answered
    // turn's words may (the first builder's condition 3 on #9211).
    if let Some(told) = shared.exchanges.as_ref() {
        let answered_here =
            ended.is_ok() || (matches!(ended, Err(Stop::Declined)) && ran.load(Ordering::Relaxed));
        let failed = matches!(ended, Err(Stop::Failed(_) | Stop::GaveUp));
        if (answered_here || failed)
            && let Ok(noted) = turn_tools.lock()
        {
            let stages = times
                .lock()
                .ok()
                .map(|times| (times.words, times.cue, times.chat, times.audio))
                .unwrap_or_default();
            let reply = ended.as_ref().ok().map(|(_, whole)| whole.as_str());
            told(noted.exchange(request, reply, stages), answered_here);
        }
    }
}

async fn finish_reply(
    playback: &Playback<'_>,
    ended: Result<((), String), Stop>,
    ran: &AtomicBool,
    acted: &AtomicBool,
) {
    let Playback {
        shared,
        request,
        asked,
        times,
        spoke,
        answered,
        carrying,
        ..
    } = *playback;
    // The voice's line on the turn's pieces (#1712).
    shared.services.spoken(request);
    let gave_up = matches!(ended, Err(Stop::GaveUp));
    let last = match ended {
        Ok(_) => {
            if !shared
                .emit(ProviderOutput::GenerationComplete { request })
                .await
            {
                return;
            }
            ProviderOutput::TurnComplete {
                request,
                idle: true,
            }
        }
        Err(Stop::GaveUp | Stop::Held | Stop::Taken) => ProviderOutput::TurnComplete {
            request,
            idle: true,
        },
        Err(Stop::Declined) => {
            // Counted for the day, with LAMP_VOICE_DAY_TALLY=on (#7347).
            crate::day_tally::declined(request);
            // A line the model declines is told held back, as a line the
            // rule holds is, unless a tool ran for it first (#1155, the
            // first builder on #1817).
            if let Some(told) = shared.verdicts.as_ref()
                && !ran.load(Ordering::Relaxed)
            {
                told(request, lamp_msgs::TurnVerdict::HeldBack);
            }
            // `LAMP_DECLINE_SILENT`: nor is it a conversation with the lamp
            // (#3945).
            if shared.declines_silent
                && !ran.load(Ordering::Relaxed)
                && let Some(did) = &shared.did
            {
                did(Did::Declined(request));
            }
            ProviderOutput::TurnComplete {
                request,
                idle: true,
            }
        }
        Err(Stop::Failed(reason)) => ProviderOutput::TurnFailed {
            request,
            stage: if spoke.load(Ordering::Relaxed) {
                FailedStage::Responding
            } else {
                FailedStage::AwaitingResponse
            },
            reason,
        },
        Err(Stop::Gone) => return,
    };
    // A carried look the line did not answer goes back as parked before the
    // turn's end is told, so the coordinator finds it there when it sends
    // the look on (the re-review's P3 on #9756).
    if let Some(carrying) = carrying {
        carrying.put_back("its answer played nothing");
    }
    if answered.load(Ordering::Relaxed) {
        // A line told the look held that played its answer without it (not
        // carried, or put back, its still refused): the coordinator drops
        // that look ("a line begun before it was answered"), after this
        // line's End, when no tell can reach the route. Its parked ask goes
        // here, so no later look turn takes it (the re-review's P3 on #9756),
        // and a put-back it owed is never told.
        // A carried look answered with the line is held no more: nothing.
        shared.take_put_back_owed(request);
        shared.let_go_held_parked(request, "its line played its answer");
    } else if let Some(told) = shared.take_put_back_owed(request) {
        // Nothing answered: the put-back goes before the turn's end, so the
        // coordinator sends the look on.
        shared.tell_look_outcome(told);
    }
    // Its turn over: nothing of it is carried.
    if let Ok(mut in_flight) = shared.in_flight.lock() {
        in_flight.take_if(|carried| carried.request == request);
    }
    sent_given_over(shared, request);
    // A spoken line the turn ended without answering: what the model left
    // alone, the busy room's talk. Not one the route gave up itself, its
    // chat not begun in time: that was said to the lamp, and held as the
    // rule's holds are (#1712, the first builder at 16:04: on lamp-4ace on
    // 19 October the owner's lines without the name, just after the lamp
    // had answered them, were held in the busy room as no conversation).
    if asked == Asker::Spoken
        && matches!(last, ProviderOutput::TurnComplete { .. })
        && !answered.load(Ordering::Relaxed)
        && !acted.load(Ordering::Relaxed)
    {
        room(|room| {
            if gave_up {
                room.held(request);
            }
            room.unanswered(request, monotonic_us());
        });
    }
    if !shared.stages(request, times).await {
        return;
    }
    shared.emit(last).await;
    // Rendered after a turn is out, never beside its chat and speech on a
    // slow relay (Nine on #1195).
    if let Some(down) = &shared.down {
        down.render(&shared.services, shared.language);
    }
}
type Packets = mpsc::Receiver<net::Result<Vec<i16>>>;

/// Speech of `text` downloading into its own queue, in the turn's set so
/// that it stops with the turn.
fn start_speech(
    shared: &Shared,
    speech: &mut JoinSet<()>,
    text: String,
    turn: net::Turn,
) -> Packets {
    let (packets, queued) = mpsc::channel(SENTENCE_PACKETS);
    let mut stream = shared.services.speak_for(text, turn);
    speech.spawn(async move {
        while let Some(packet) = stream.next().await {
            let failed = packet.is_err();
            if packets.send(packet).await.is_err() || failed {
                break;
            }
        }
    });
    queued
}

/// The new bypass belongs only to the enabled walk. Direct skill speech
/// keeps its preexisting guards and rewriting when that switch is off.
fn walk_owns_reply(notes: &str, text: &str, own: bool) -> bool {
    crate::onboarding::walk_v2::on()
        && (own || crate::onboarding::walk_v2::walk_quote_holds(notes, text))
}

/// Apply setup guards to model pieces only. Judge the original text before
/// model_words removes step prefixes, and never rewrite an exact own ask.
fn walk_reply_piece(
    text: String,
    line: &str,
    notes: &str,
    own: bool,
    closed_reply: &mut bool,
) -> Option<String> {
    if walk_owns_reply(notes, &text, own) {
        return Some(text);
    }
    if crate::onboarding::walk_v2::on() && *closed_reply {
        return None;
    }
    if let Some(instead) = crate::onboarding::walk_v2::after_its_step(&text) {
        *closed_reply = true;
        return instead;
    }
    if crate::onboarding::walk_v2::face_announced(&text) {
        return None;
    }
    Some(crate::onboarding::model_words(
        text,
        line,
        crate::onboarding::under_way_now(),
    ))
}

/// Sentences on their way to being said, each with its speech started.
struct Queue<'a> {
    shared: &'a Shared,
    speech: &'a mut JoinSet<()>,
    /// Said before the first sentence of the answer, if due.
    announcement: Option<Packets>,
    /// Each piece with whether its generation completes once it is played
    /// (the make's waiting lines on the one run path, #7371).
    sentences: mpsc::Sender<(String, Packets, bool)>,
    /// Some of the answer itself is on its way.
    started: bool,
    /// How many pieces of it went to the voice: whether a round said any.
    pieces: usize,
    /// Whose, and when its words were heard: for the journal's line when
    /// the first piece goes to the voice (#1712, the first builder at 17:27:
    /// the chat's first clause in about 0.9 s and the voice's first audio in
    /// about 0.3 s, but the first answer audio 1.4 to 3.9 s after the words).
    request: u64,
    heard_at: Instant,
    /// The reply's tags (`LAMP_SECOND_SPEECH_TAGS`); `None`, pieces as
    /// written.
    tags: Option<speech_tags::Tags>,
    /// The turn's line and notes: while the walk is under way, the step
    /// words they do not say are not said ([`crate::onboarding::model_words`]).
    line: String,
    /// Trusted context alone may authorize an exact walk quote. The
    /// person's spoken or typed words in `line` never grant that exemption.
    walk_notes: String,
    /// The person's line, for a turn they spoke (`Asker::Spoken`) alone, and
    /// the reply watched for a claim to have stopped looking with desk
    /// noticing on and no stop called ([`crate::seen_yes::ClaimWatch`],
    /// #7767): the stop is run before the piece that claims it is said.
    /// `None` for a written turn or a reminder, where the stop call never
    /// runs: nothing is watched (the Reviewer-lead's must-fix 2 on #8674).
    heard_line: Option<String>,
    claimed_stop: crate::seen_yes::ClaimWatch,
    /// Once a closed setup step or premature completion is suppressed, its
    /// remaining streamed pieces cannot reintroduce the same claim.
    after_its_step: bool,
    /// Code-owned walk and skill lines bypass model-only reply guards.
    own_words: bool,
}
impl Drop for Queue<'_> {
    /// The reply's end: its last piece judged for a claimed stop, and its
    /// tags in the journal, counts only, once it said something.
    fn drop(&mut self) {
        // A last piece with no stop of its own is judged for a claimed stop
        // now ([`crate::seen_yes::ClaimWatch::end`]).
        self.claimed_stop.end(
            self.shared.desk_noticing.as_deref(),
            self.request,
            self.heard_line.as_deref(),
        );
        if let Some(tags) = &mut self.tags
            && self.started
        {
            tags.finish();
            eprintln!(
                "lamp-voice second: request {} speech tags: {} given to the voice, {} dropped (LAMP_SECOND_SPEECH_TAGS)",
                self.request, tags.kept, tags.dropped
            );
        }
    }
}
impl Queue<'_> {
    async fn announce(&mut self) -> Result<(), Stop> {
        match self.announcement.take() {
            Some(packets) => self.send(ANNOUNCEMENT.to_owned(), packets, false).await,
            None => Ok(()),
        }
    }

    async fn push(&mut self, text: String) -> Result<(), Stop> {
        self.push_ending(text, false).await
    }

    /// [`Self::push`], and with `ends` its generation completes once it is
    /// played whole: `GenerationComplete` and then
    /// [`ProviderOutput::MakeWaiting`] go just after its last audio, in
    /// order, from the saying half (#7371).
    async fn push_ending(&mut self, text: String, ends: bool) -> Result<(), Stop> {
        let Some(text) = walk_reply_piece(
            text,
            &self.line,
            &self.walk_notes,
            self.own_words,
            &mut self.after_its_step,
        ) else {
            return Ok(());
        };
        // With tags (`LAMP_SECOND_SPEECH_TAGS`), the voice is given `spoken`
        // and everything else the lamp's words, which carry none.
        let (spoken, text) = match &mut self.tags {
            Some(tags) => tags.piece(&text),
            None => (text.clone(), text),
        };
        // A "sentence" with no word in it is not said: as the first words
        // of an answer, the coordinator would take it for silence.
        if !text.chars().any(char::is_alphanumeric) {
            return Ok(());
        }
        // A function call written as words is never said: `not_for_me{}`
        // is the call, so the turn ends in silence as for the real one; any
        // other is left out, and not run (its arguments are not read).
        if crate::not_speech::bare_call(&text) {
            if text.trim_start().starts_with(NOT_FOR_ME) {
                return Err(Stop::Declined);
            }
            return Ok(());
        }
        // A claim to have stopped looking, with desk noticing still on and
        // no stop called (lamp-06c1's third re-row of #8674, 26 Nov, Q3):
        // the stop is run now, before the words are said, so they are true.
        // The pieces are sentences and clauses with the whitespace between
        // them trimmed off (`Sentences`), so it is given back.
        self.claimed_stop.piece(
            self.shared.desk_noticing.as_deref(),
            self.request,
            &format!(" {text}"),
            self.heard_line.as_deref(),
        );
        self.announce().await?;
        if !self.started {
            eprintln!(
                "lamp-voice second: request {} first piece to the voice {} ms after the words were heard, {} words",
                self.request,
                self.heard_at.elapsed().as_millis(),
                text.split_whitespace().count()
            );
        }
        self.started = true;
        self.pieces += 1;
        if let Ok(mut said) = self.shared.lamp_said.lock() {
            if said.0 != self.request {
                *said = (self.request, String::new());
            }
            said.1.push(' ');
            said.1.push_str(&text);
        }
        let turn = net::Turn {
            request: self.request,
            heard_at: self.heard_at,
        };
        let packets = start_speech(self.shared, self.speech, spoken, turn);
        self.send(text, packets, ends).await
    }

    /// A fixed line (`line`) said from its clip rendered ahead, as the
    /// answer's piece: the same as [`Self::push`], but the voice not asked.
    async fn push_clip(&mut self, line: &str, clip: Vec<i16>) -> Result<(), Stop> {
        self.announce().await?;
        if !self.started {
            eprintln!(
                "lamp-voice second: request {} first piece to the voice {} ms after the words were heard, {} words, its clip rendered ahead",
                self.request,
                self.heard_at.elapsed().as_millis(),
                line.split_whitespace().count()
            );
        }
        self.started = true;
        self.pieces += 1;
        if let Ok(mut said) = self.shared.lamp_said.lock() {
            if said.0 != self.request {
                *said = (self.request, String::new());
            }
            said.1.push(' ');
            said.1.push_str(line);
        }
        let (packets, queued) = mpsc::channel(SENTENCE_PACKETS);
        self.speech.spawn(async move {
            for part in clip.chunks(PACKET_SAMPLES) {
                if packets.send(Ok(part.to_vec())).await.is_err() {
                    break;
                }
            }
        });
        self.send(line.to_owned(), queued, false).await
    }

    async fn send(&mut self, text: String, packets: Packets, ends: bool) -> Result<(), Stop> {
        // Closed only when the saying half stopped; its error is the one kept.
        self.sentences
            .send((text, packets, ends))
            .await
            .map_err(|_| Stop::Gone)
    }
}

#[cfg(test)]
mod requested_audio_tests {
    use super::*;
    use futures_util::stream::{self, BoxStream};
    use serde_json::json;

    pub(super) struct RecordingScript {
        pub(super) chats: Mutex<VecDeque<Vec<net::Result<ChatEvent>>>>,
        pub(super) messages: Mutex<Vec<Vec<Message>>>,
    }

    struct RecordedWords;
    impl Listener for RecordedWords {
        fn send(&self, _samples: &[i16]) -> net::Result<()> {
            Ok(())
        }
        fn finish(self: Box<Self>, _request: u64) -> BoxFuture<'static, net::Result<String>> {
            Box::pin(async { Ok("Please play relaxing music.".into()) })
        }
    }

    impl Services for RecordingScript {
        fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
            Box::pin(async { Ok(Box::new(RecordedWords) as Box<dyn Listener>) })
        }
        fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
            self.messages.lock().unwrap().push(messages);
            stream::iter(self.chats.lock().unwrap().pop_front().unwrap()).boxed()
        }
        fn speak(&self, _text: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
            stream::iter([Ok(vec![1; PACKET_SAMPLES])]).boxed()
        }
    }

    pub(super) fn offered(
        context: lamp_msgs::RequestedAudioContext,
    ) -> lamp_msgs::RequestedAudioOffer {
        lamp_msgs::RequestedAudioOffer {
            skills_boot: "skills-test".into(),
            definition_generation: 1,
            offer_id: 1,
            skill: "relaxing-music".into(),
            asset: "/local/relaxing.wav".into(),
            sha256: "a".repeat(64),
            frames: 24_000,
            issued_us: context.issued_us,
            start_before_us: context.issued_us + lamp_msgs::REQUESTED_AUDIO_START_US,
            finish_before_us: context.issued_us + lamp_msgs::REQUESTED_AUDIO_START_US + 1_000_000,
            context,
        }
    }

    #[tokio::test]
    async fn requested_audio_switch_keeps_the_admitted_identity() {
        for (requested_audio, written, scoped_context) in [false, true]
            .into_iter()
            .flat_map(|audio| [false, true].map(move |written| (audio, written)))
            .flat_map(|(audio, written)| [false, true].map(move |scoped| (audio, written, scoped)))
        {
            let directory = crate::process::SessionDirectory::create().unwrap();
            let face = directory.path.join("face");
            let cache = Arc::new(crate::memory_scope::FaceCache::default());
            let observe = |name: &str| {
                std::fs::write(&face, name).unwrap();
                assert!(cache.replace(
                    cache.begin_refresh(),
                    crate::known_faces::FaceObservation::read(&face)
                ));
            };
            let expected_person = (!written).then(|| crate::remember::person_id("admitted-face"));
            let script = Arc::new(RecordingScript {
                chats: Mutex::new(
                    [
                        vec![
                            Ok(ChatEvent::ToolCalls(vec![net::ToolCall {
                                extra: None,
                                id: "original-scoped-call".into(),
                                name: "play_relaxing_music".into(),
                                args: json!({}),
                            }])),
                            Ok(ChatEvent::Done),
                        ],
                        vec![Ok(ChatEvent::Done)],
                    ]
                    .into(),
                ),
                messages: Mutex::default(),
            });
            let ordinary_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let scoped_runner: ScopedToolRunner = {
                let calls = ordinary_calls.clone();
                let expected_person = expected_person.clone();
                Arc::new(move |request, heard, name, _, scope| {
                    assert_eq!(request, 7);
                    assert_eq!(heard, !written);
                    assert_eq!(name, "play_relaxing_music");
                    assert_eq!(scope.scope().unwrap().person(), expected_person.as_deref());
                    calls.fetch_add(1, Ordering::Relaxed);
                    Box::pin(async { json!({"next":"Confirm."}) })
                })
            };
            let contexts: Arc<Mutex<Vec<lamp_msgs::RequestedAudioContext>>> = Arc::default();
            let audio_runner: RequestedAudioRunner = {
                let contexts = contexts.clone();
                let expected_person = expected_person.clone();
                Arc::new(move |context, call, scope| {
                    assert_eq!(call.id, "original-scoped-call");
                    assert_eq!(call.name, "play_relaxing_music");
                    assert_eq!(call.args, json!({}));
                    assert!(audio_scope_current(&scope, &context));
                    assert_eq!(scope.scope().unwrap().person(), expected_person.as_deref());
                    contexts.lock().unwrap().push(context.clone());
                    Box::pin(async move {
                        crate::tools::ToolAnswer {
                            sleep: false,
                            told: json!({"next":"Confirm."}),
                            requested_audio: Some(offered(context)),
                        }
                    })
                })
            };
            let boot = lamp_turn_owner::BootId::new([9; 16]).unwrap();
            let mut engine = Engine::new(
                script.clone(),
                || Told::from("legacy context".to_owned()),
                Arc::new(|_, _, _, _| panic!("scope remains mandatory with either option off")),
            )
            .with_memory_scope(
                boot,
                cache.clone(),
                scoped_runner,
                scoped_context.then(|| {
                    Arc::new(|lease: &crate::memory_scope::ScopeLease| {
                        let scope = lease.scope().unwrap();
                        Told {
                            text: format!("context {:?}", scope.person()),
                            history: vec![Message::assistant(format!(
                                "history {:?}",
                                scope.person()
                            ))],
                            after: None,
                        }
                    }) as ScopedSystem
                }),
            )
            .announcing(false);
            if requested_audio {
                engine = engine.requesting_audio(boot, audio_runner);
            }
            engine.memory_camera(true, 1);
            observe("admitted-face");
            if written {
                engine.submit(ProviderInput::Written {
                    request: 7,
                    session: 3,
                    privacy_generation: 5,
                    text: "Please play relaxing music.".into(),
                    look: false,
                    search: false,
                    quoted: false,
                    look_of: None,
                });
            } else {
                engine.submit(ProviderInput::Start {
                    request: 7,
                    session: 3,
                    privacy_generation: 5,
                    continues: false,
                    continues_cut_off: false,
                    over_the_lamp: false,
                    after_stop: false,
                    follows_on: false,
                    over_the_lamps_voice: false,
                    heard_of_cut: None,
                    soft_lead_us: 0,
                });
                engine.submit(ProviderInput::Audio {
                    request: 7,
                    privacy_generation: 5,
                    sequence: 1,
                    read_completed_at_us: monotonic_us(),
                    samples: vec![1; 160],
                });
                // Context and the later tool must retain the identity admitted
                // at Start, even though another face is present before End.
                observe("later-face");
                engine.submit(ProviderInput::End {
                    request: 7,
                    privacy_generation: 5,
                    sound: false,
                    cut_in: false,
                });
            }
            let mut offers = Vec::new();
            loop {
                match tokio::time::timeout(Duration::from_secs(2), engine.next())
                    .await
                    .unwrap()
                {
                    ProviderOutput::RequestedAudio {
                        request,
                        session,
                        offer,
                    } => {
                        assert_eq!((request, session), (7, 3));
                        offers.push(offer);
                    }
                    ProviderOutput::TurnComplete { .. } => break,
                    ProviderOutput::TurnFailed { .. } => panic!("the scripted turn failed"),
                    _ => (),
                }
            }
            let has_audio = requested_audio && !written;
            assert_eq!(offers.len(), usize::from(has_audio));
            assert_eq!(
                ordinary_calls.load(Ordering::Relaxed),
                usize::from(!has_audio)
            );
            let contexts = contexts.lock().unwrap();
            assert_eq!(contexts.len(), usize::from(has_audio));
            if let Some(context) = contexts.first() {
                assert_eq!(context.worker_boot, crate::process::boot_text(boot));
                assert_eq!(
                    (
                        context.request,
                        context.provider_session,
                        context.privacy_generation
                    ),
                    (7, 3, 5)
                );
                assert_eq!(context.call_id, "original-scoped-call");
                assert!(context.issued_us > 0);
                assert_eq!(offers[0].context, *context);
            }
            let messages = script.messages.lock().unwrap();
            assert_eq!(messages.len(), 2);
            if scoped_context {
                let system = Message::system(format!("context {:?}", expected_person.as_deref()));
                let history =
                    Message::assistant(format!("history {:?}", expected_person.as_deref()));
                assert!(
                    messages
                        .iter()
                        .all(|round| round[0] == system && round[1] == history)
                );
                assert_eq!(messages[0].len(), 3);
            } else {
                assert_eq!(messages[0][0], Message::system("legacy context"));
                assert_eq!(messages[0].len(), 2);
            }
            let sent = format!("{messages:?}");
            assert!(!sent.contains(&crate::remember::person_id("later-face")));
            assert!(!sent.contains("requested_audio"));
            assert!(!sent.contains("/local/relaxing.wav"));
            let lease = engine
                .turn
                .as_ref()
                .unwrap()
                .memory_scope
                .as_ref()
                .unwrap()
                .lease();
            assert!(
                lease.is_current(),
                "generation completion retains the admitted owner"
            );
            engine.retire_through(7);
            assert!(!lease.is_current());
        }
    }

    #[tokio::test]
    async fn requested_audio_uses_only_the_spoken_runner_and_preserves_the_call_binding() {
        for mode in [
            "spoken",
            "written",
            "empty-input",
            "off",
            "changed-binding",
            "missing-scope",
            "wrong-worker",
        ] {
            let script = Arc::new(RecordingScript {
                chats: Mutex::new(
                    [
                        vec![
                            Ok(ChatEvent::ToolCalls(vec![net::ToolCall {
                                extra: None,
                                id: "call-original".into(),
                                name: "play_relaxing_music".into(),
                                args: json!({}),
                            }])),
                            Ok(ChatEvent::Done),
                        ],
                        vec![
                            Ok(ChatEvent::Text("A quiet piece is ready.".into())),
                            Ok(ChatEvent::Done),
                        ],
                    ]
                    .into(),
                ),
                messages: Mutex::default(),
            });
            let runner: ToolRunner = Arc::new(|_, _, _, _| {
                panic!("a configured request never falls back to unscoped tools")
            });
            let scoped: Arc<Mutex<Vec<(u64, bool)>>> = Arc::default();
            let seen_scoped = scoped.clone();
            let scoped_runner: ScopedToolRunner = Arc::new(move |request, heard, _, _, scope| {
                assert_eq!(scope.key().request, request);
                assert!(scope.is_current());
                seen_scoped.lock().unwrap().push((request, heard));
                Box::pin(async { json!({"next":"Confirm."}) })
            });
            let seen: Arc<Mutex<Vec<lamp_msgs::RequestedAudioContext>>> = Arc::default();
            let captured = seen.clone();
            let typed: RequestedAudioRunner = Arc::new(move |context, call, scope| {
                assert_eq!(context.call_id, call.id);
                assert_eq!(scope.key().request, context.request);
                assert_eq!(scope.key().session, context.provider_session);
                assert_eq!(
                    crate::process::boot_text(scope.key().worker),
                    context.worker_boot
                );
                assert!(scope.is_current());
                captured.lock().unwrap().push(context.clone());
                Box::pin(async move {
                    let mut offer = offered(context);
                    if mode == "changed-binding" {
                        offer.context.privacy_generation += 1;
                    }
                    crate::tools::ToolAnswer {
                        sleep: false,
                        told: json!({"next":"Confirm."}),
                        requested_audio: Some(offer),
                    }
                })
            });
            let boot = lamp_turn_owner::BootId::new([9; 16]).unwrap();
            let memory_boot = if mode == "wrong-worker" {
                lamp_turn_owner::BootId::new([8; 16]).unwrap()
            } else {
                boot
            };
            let mut engine = Engine::new(script.clone(), Told::default, runner)
                .with_memory_scope(memory_boot, Arc::default(), scoped_runner, None)
                .announcing(false);
            if mode == "missing-scope" {
                engine.memory = None;
            }
            if mode != "off" {
                engine = engine.requesting_audio(boot, typed);
            }
            if mode == "written" {
                engine.submit(ProviderInput::Written {
                    request: 7,
                    session: 3,
                    privacy_generation: 5,
                    text: "Please play relaxing music.".into(),
                    look: false,
                    search: false,
                    quoted: false,
                    look_of: None,
                });
            } else {
                engine.submit(ProviderInput::Start {
                    request: 7,
                    session: 3,
                    privacy_generation: 5,
                    continues: false,
                    continues_cut_off: false,
                    over_the_lamp: false,
                    after_stop: false,
                    follows_on: false,
                    over_the_lamps_voice: false,
                    heard_of_cut: None,
                    soft_lead_us: 0,
                });
                if mode != "empty-input" {
                    engine.submit(ProviderInput::Audio {
                        request: 7,
                        privacy_generation: 5,
                        sequence: 1,
                        read_completed_at_us: monotonic_us(),
                        samples: vec![1; 160],
                    });
                }
                engine.submit(ProviderInput::End {
                    request: 7,
                    privacy_generation: 5,
                    sound: false,
                    cut_in: false,
                });
            }
            let mut offers = Vec::new();
            loop {
                let output = tokio::time::timeout(Duration::from_secs(2), engine.next())
                    .await
                    .unwrap();
                match output {
                    ProviderOutput::RequestedAudio {
                        request: 7,
                        session: 3,
                        offer,
                    } => offers.push(offer),
                    ProviderOutput::TurnComplete { .. } => break,
                    ProviderOutput::TurnFailed { .. } => panic!("the scripted turn failed"),
                    _ => (),
                }
            }
            assert_eq!(offers.len(), usize::from(mode == "spoken"), "{mode}");
            if matches!(mode, "spoken" | "changed-binding") {
                assert!(scoped.lock().unwrap().is_empty());
                let contexts = seen.lock().unwrap();
                assert_eq!(contexts.len(), 1);
                let context = &contexts[0];
                assert_eq!(context.worker_boot, crate::process::boot_text(boot));
                assert_eq!(
                    (
                        context.request,
                        context.provider_session,
                        context.privacy_generation
                    ),
                    (7, 3, 5)
                );
                assert!(context.issued_us > 0);
            } else {
                assert!(seen.lock().unwrap().is_empty(), "{mode}");
                if matches!(mode, "missing-scope" | "wrong-worker") {
                    assert!(scoped.lock().unwrap().is_empty());
                } else {
                    assert_eq!(*scoped.lock().unwrap(), [(7, mode != "written")]);
                }
            }
            let messages = script.messages.lock().unwrap();
            let told = serde_json::to_string(&messages[1]).unwrap();
            assert!(!told.contains("requested_audio") && !told.contains("relaxing.wav"));
            if matches!(mode, "missing-scope" | "wrong-worker") {
                let tool = Message::tool("call-original", crate::tools::unavailable().to_string());
                assert_eq!(
                    serde_json::to_value(messages[1].last().unwrap()).unwrap(),
                    serde_json::to_value(tool).unwrap(),
                    "{mode}",
                );
            }
        }
    }

    #[tokio::test]
    async fn requested_audio_scope_is_checked_after_the_runner_and_before_queued_delivery() {
        for revoked in [false, true] {
            let script = Arc::new(RecordingScript {
                chats: Mutex::new(
                    [
                        vec![
                            Ok(ChatEvent::ToolCalls(vec![net::ToolCall {
                                extra: None,
                                id: "call-original".into(),
                                name: "play_relaxing_music".into(),
                                args: json!({}),
                            }])),
                            Ok(ChatEvent::Done),
                        ],
                        vec![Ok(ChatEvent::Done)],
                    ]
                    .into(),
                ),
                messages: Mutex::default(),
            });
            let entered = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let typed: RequestedAudioRunner = {
                let entered = entered.clone();
                let release = release.clone();
                Arc::new(move |context, call, scope| {
                    let entered = entered.clone();
                    let release = release.clone();
                    assert_eq!(call.id, "call-original");
                    assert!(audio_scope_current(&scope, &context));
                    Box::pin(async move {
                        entered.notify_one();
                        release.notified().await;
                        // Deliberately return even after revocation: the provider's
                        // final fence, not a cooperative runner, must suppress it.
                        crate::tools::ToolAnswer {
                            sleep: false,
                            told: json!({"next":"Confirm."}),
                            requested_audio: Some(offered(context)),
                        }
                    })
                })
            };
            let legacy: ToolRunner = Arc::new(|_, _, _, _| panic!("unscoped fallback"));
            let scoped: ScopedToolRunner = Arc::new(|_, _, _, _, _| panic!("lost audio context"));
            let boot = lamp_turn_owner::BootId::new([9; 16]).unwrap();
            let mut engine = Engine::new(script.clone(), Told::default, legacy)
                .with_memory_scope(boot, Arc::default(), scoped, None)
                .requesting_audio(boot, typed)
                .announcing(false);
            engine.submit(ProviderInput::Start {
                request: 7,
                session: 3,
                privacy_generation: 5,
                continues: false,
                continues_cut_off: false,
                over_the_lamp: false,
                after_stop: false,
                follows_on: false,
                over_the_lamps_voice: false,
                heard_of_cut: None,
                soft_lead_us: 0,
            });
            engine.submit(ProviderInput::Audio {
                request: 7,
                privacy_generation: 5,
                sequence: 1,
                read_completed_at_us: monotonic_us(),
                samples: vec![1; 160],
            });
            engine.submit(ProviderInput::End {
                request: 7,
                privacy_generation: 5,
                sound: false,
                cut_in: false,
            });
            tokio::time::timeout(Duration::from_secs(2), entered.notified())
                .await
                .unwrap();
            if revoked {
                engine
                    .turn
                    .as_ref()
                    .unwrap()
                    .memory_scope
                    .as_ref()
                    .unwrap()
                    .revoke();
            }
            release.notify_one();
            if revoked {
                tokio::time::timeout(
                    Duration::from_secs(2),
                    &mut engine.turn.as_mut().unwrap().task,
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(script.messages.lock().unwrap().len(), 1);
                while let Some(event) = engine.try_output() {
                    assert!(!matches!(event, ProviderOutput::RequestedAudio { .. }));
                }
            } else {
                let mut offer = None;
                loop {
                    match tokio::time::timeout(Duration::from_secs(2), engine.next())
                        .await
                        .unwrap()
                    {
                        ProviderOutput::RequestedAudio { offer: got, .. } => {
                            assert!(offer.replace(got).is_none(), "one private offer only");
                        }
                        ProviderOutput::TurnComplete { .. } => break,
                        ProviderOutput::TurnFailed { .. } => panic!("the scripted turn failed"),
                        _ => (),
                    }
                }
                let offer = offer.expect("the valid scoped reply is handed on");
                assert_eq!(offer.context.call_id, "call-original");
                assert_eq!(script.messages.lock().unwrap().len(), 2);
                let event = || ProviderOutput::RequestedAudio {
                    request: 7,
                    session: 3,
                    offer: offer.clone(),
                };
                // Generation completion does not drop the request's owner. A
                // still-queued offer can be delivered until that owner is revoked.
                engine.shared.out.try_send(event()).unwrap();
                assert!(matches!(
                    engine.try_output(),
                    Some(ProviderOutput::RequestedAudio { .. })
                ));
                engine.shared.out.try_send(event()).unwrap();
                engine
                    .turn
                    .as_ref()
                    .unwrap()
                    .memory_scope
                    .as_ref()
                    .unwrap()
                    .revoke();
                assert!(engine.try_output().is_none());
            }
        }
    }

    #[tokio::test]
    async fn requested_audio_queued_for_a_retired_or_replaced_turn_is_dropped() {
        let script = Arc::new(RecordingScript {
            chats: Mutex::default(),
            messages: Mutex::default(),
        });
        let runner: ToolRunner = Arc::new(|_, _, _, _| Box::pin(async { json!({}) }));
        let mut engine = Engine::new(script, Told::default, runner);
        let event = || ProviderOutput::RequestedAudio {
            request: 7,
            session: 3,
            offer: offered(lamp_msgs::RequestedAudioContext {
                worker_boot: "a".repeat(32),
                provider_session: 3,
                request: 7,
                privacy_generation: 5,
                call_id: "call-original".into(),
                issued_us: monotonic_us(),
            }),
        };
        engine.begin(7, 3);
        engine.urgent.clear();
        engine.shared.out.try_send(event()).unwrap();
        assert!(matches!(
            engine.try_output(),
            Some(ProviderOutput::RequestedAudio { .. })
        ));
        engine.shared.out.try_send(event()).unwrap();
        engine.begin(8, 3);
        engine.urgent.clear();
        assert!(engine.try_output().is_none());
        engine.shared.out.try_send(event()).unwrap();
        engine.begin(7, 4);
        engine.urgent.clear();
        assert!(engine.try_output().is_none());
        engine.begin(7, 3);
        engine.urgent.clear();
        engine.shared.out.try_send(event()).unwrap();
        engine.retire_through(7);
        assert!(engine.try_output().is_none());
    }
}

#[cfg(test)]
mod carryover_reply_tests {
    use super::walk_reply_piece;
    use crate::onboarding::{
        Step,
        walk_v2::{self, StateLines},
    };

    #[test]
    fn default_off_own_speech_keeps_existing_guards_and_model_rewriting() {
        walk_v2::set_on_for_test(false);
        crate::onboarding::set_under_way(true);
        let text = "Lovely, Walter. Step three: I'd like to remember your face.";
        let line = "Walter.";
        assert!(!super::walk_owns_reply(line, text, true));
        let expected = crate::onboarding::model_words(text.into(), line, true);
        assert_ne!(expected, text, "the existing rewrite is exercised");
        let mut closed = false;
        assert_eq!(
            walk_reply_piece(text.into(), line, "", true, &mut closed),
            Some(expected.clone())
        );
        // The disabled path also ignores any residual new suppression flag.
        closed = true;
        assert_eq!(
            walk_reply_piece(text.into(), line, "", true, &mut closed),
            Some(expected)
        );
        crate::onboarding::set_under_way(false);
        assert_eq!(
            walk_reply_piece(text.into(), line, "", true, &mut closed),
            Some(text.into())
        );
    }

    #[test]
    fn run_11_closed_number_stops_remaining_reply_but_own_ask_is_unchanged() {
        walk_v2::set_on_for_test(true);
        walk_v2::set_state(Some(StateLines {
            step: Step::TrySkill.name().into(),
            step_closed: true,
            ..Default::default()
        }));
        let mut closed = false;
        assert_eq!(
            walk_reply_piece(
                "Step 6 of 7: try a skill — say 'Hey Lamp, turn blue.'".into(),
                "Turn blue.",
                "",
                false,
                &mut closed
            ),
            None
        );
        assert!(closed);
        assert_eq!(
            walk_reply_piece(
                "Blue, as asked.".into(),
                "Turn blue.",
                "",
                false,
                &mut closed
            ),
            None
        );
        let own = "Want to see something fun? Say 'Hey Lamp, turn blue.'";
        assert_eq!(
            walk_reply_piece(own.into(), "", "", true, &mut closed),
            Some(own.into())
        );
        assert_eq!(
            walk_reply_piece(own.into(), "", walk_v2::TRY_FIRST, false, &mut closed),
            Some(own.into())
        );
        walk_v2::set_state(None);
        walk_v2::set_on_for_test(false);
    }

    #[test]
    fn runs_21_22_required_face_own_success_never_substitutes_next_ask() {
        walk_v2::set_on_for_test(true);
        let mut closed = false;
        walk_v2::set_state(Some(StateLines {
            step: Step::WhoYouAre.name().into(),
            ..Default::default()
        }));
        let ack = "Got it, I'll know you now.";
        assert_eq!(
            walk_reply_piece(ack.into(), "", "", true, &mut closed),
            Some(ack.into())
        );
        for (step, note) in [
            (Step::Touch, walk_v2::TOUCH_FIRST),
            (Step::HowYouSound, walk_v2::NEAR_FIRST),
            (Step::TrySkill, walk_v2::TRY_FIRST),
        ] {
            walk_v2::set_state(Some(StateLines {
                step: step.name().into(),
                ..Default::default()
            }));
            let marked = crate::onboarding::own_line(note.to_owned());
            let own = crate::onboarding::own_words(&marked).unwrap();
            assert_eq!(
                walk_reply_piece(own.into(), "", note, false, &mut closed),
                Some(own.into())
            );
        }
        walk_v2::set_state(None);
        walk_v2::set_on_for_test(false);
    }
}
