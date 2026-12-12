//! What a person teaches the lamp about how to behave with them (#813):
//! corrections and standing preferences, kept as short plain rules and
//! obeyed in every later session.
//!
//! Off unless the provider worker has `LAMP_MEMORY_RULES=on` and the Days
//! memory (`LAMP_MEMORY_DAYS=on`); without both the model is told of no new
//! function, the memory is asked nothing new and every note is as before.
//!
//! - **Three functions for the model** ([`tools`]): `keep_rule`,
//!   `forget_rule` and `list_rules`. Not tasks, reminders or facts: those
//!   stay `remember`.
//! - **Kept beside, never in, a person's memory**: the rules of the person
//!   with memory id `p-<hex>` are the memory's `kept` entries of scope
//!   `r-<hex>`, and the room's of `r-everyone` ([`scope`]). So a recall
//!   never returns a rule, and a rule is never told to anyone else.
//! - **Told to each new session** ([`note`]): the room's, and the known
//!   person's after them: every rule, at most six a scope ([`admit`]).
//! - **A typed fact for the policy** ([`facts`], `lamp_msgs::Rules` on
//!   `memory/rules`): whether someone asked the lamp not to speak first,
//!   at all or in the mornings. Never the words of a rule.
//!
//! No word of a rule is ever logged.
use lamp_gemini::{Tool, ToolCall};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex, OnceLock,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

/// Only the exact value `on` enables rules, and only with the Days memory.
/// The coordinator passes this one setting through its cleared worker
/// environment, like `LAMP_MEMORY_DAYS`.
pub const ENVIRONMENT: &str = "LAMP_MEMORY_RULES";

pub const KEEP_RULE: &str = "keep_rule";
pub const FORGET_RULE: &str = "forget_rule";
pub const LIST_RULES: &str = "list_rules";

/// The longest rule kept: one short sentence, never a person's whole words.
const RULE_BYTES: usize = 200;
/// The most rules one scope keeps. A new one past it is refused with words
/// the model can say, never made room for by dropping an older one; so a
/// session is told every rule, at most 6 x 200 bytes of rule text a scope.
pub const MOST_RULES: usize = 6;
/// What a read of one scope asks for: the store's most, so that every rule
/// is listed, told and counted in the fact, never a newest slice of them.
const READ_BYTES: u64 = 16_384;
/// What a rule about speaking first is marked with in the memory.
const QUIET: &str = "[quiet] ";
const QUIET_MORNINGS: &str = "[quiet_mornings] ";
/// What a rule about one kind of thing said unprompted is marked with,
/// after any of the two above: `[unprompted <about> <limit>...] `.
const TYPED: &str = "[unprompted ";
/// What a boundary is marked with, before any other mark (#9508,
/// `LAMP_MEMORY_REOPEN`): `[boundary <subject>] `, a subject they asked the
/// lamp never to bring up itself. Never offered to reopen; still answered.
const BOUNDARY: &str = "[boundary ";
/// The longest boundary subject kept: a few words.
const BOUNDARY_BYTES: usize = 60;

static ON: OnceLock<bool> = OnceLock::new();
static BUS: OnceLock<PathBuf> = OnceLock::new();

pub fn from_environment() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

#[cfg(test)]
thread_local! {
    /// The switch for one test's own thread ([`on_for_test`]): the process
    /// switch is set once, and other tests read it off.
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this test's thread has the switch on ([`set_on_for_test`]).
#[cfg(test)]
fn on_for_test() -> bool {
    ON_FOR_TEST.with(std::cell::Cell::get)
}

#[cfg(not(test))]
fn on_for_test() -> bool {
    false
}

/// The switch on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: bool) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// Set once, by [`crate::remember::start`].
pub(crate) fn switch(on: bool) {
    let _ = ON.set(on);
}

pub fn on() -> bool {
    ON.get() == Some(&true) || on_for_test()
}

/// Where the typed fact is published: the bus's root, when the voice has a
/// bus. Without it the rules still work; the policy is not told. With the
/// bus, the room's rules are read from the memory on `memory` and said at
/// once (#1747): one call, so the start's fact is never left out.
pub fn bus_on(root: &Path, memory: &Path) {
    let _ = BUS.set(root.to_owned());
    crate::remember::tell_rules_at_start(memory.to_owned());
}

pub fn tools() -> Vec<Tool> {
    let mut tools = vec![
        Tool {
            name: KEEP_RULE.into(),
            description: "Call this every time the person corrects how you behave with them or says how you should \
                          behave from now on, even when they say it in passing and you have already started doing \
                          it: anything with 'from now on', 'always', 'never', 'stop ...', 'don't call me ...', \
                          'you don't need to ...' about you. For example 'from now on keep your answers to one short \
                          sentence', 'please stop calling me buddy', 'never tell me the weather unless I ask'. Doing \
                          it only in this conversation is not enough: without this call you will do it wrong again \
                          tomorrow. Not for a one-off request about this answer alone ('say that again more slowly'), \
                          and not for tasks, reminders or things to remember: those are remember. Give the rule as \
                          one short plain sentence about what you will or will not do, such as 'Keep answers to one \
                          short sentence.', never their whole words. Then say back briefly what you will do \
                          differently."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "rule": {"type": "string", "description": "The rule, in one short sentence."},
                    "speaking_up": {"type": "string", "enum": ["never_first", "not_first_in_mornings"],
                        "description": "Only for a rule about you speaking first, unprompted: never_first if they asked you never to, not_first_in_mornings if only in the mornings. Leave out otherwise."},
                    "about": {"type": "string", "enum": ["greeting", "news", "both", "light"],
                        "description": "Only for a rule about one kind of thing you do unprompted: greeting when they arrive, news of work you were doing for them, or both; or light, your light going out by itself when nobody is there, which takes never only ('keep the light on'). Give with it what they asked: never, not_before, not_from or not_while_talking. Leave out otherwise. A light rule is the room's, whoever says it."},
                    "never": {"type": "boolean", "description": "With about: not at all."},
                    "not_before": {"type": "string", "description": "With about: not before this local time, as HH:MM in 24 hours, such as 09:00 for 'don't greet me before nine'."},
                    "not_from": {"type": "string", "description": "With about: not from this local time on, as HH:MM in 24 hours, such as 22:00 for 'no news after ten at night'."},
                    "not_while_talking": {"type": "boolean", "description": "With about: not while they are talking, on a call or with someone."}
                },
                "required": ["rule"]
            })),
            silent: false,
        },
        Tool {
            name: FORGET_RULE.into(),
            description: "Call this when the person takes back one of the rules they gave you, such as 'you can tell \
                          me the weather again' or 'forget that rule'. Give the number of the rule they take back, \
                          as numbered under 'How you were asked to behave' or by list_rules; if you are not sure \
                          which one, call list_rules first. Then stop following it. For 'you can turn your light \
                          off again' give about: light instead of a number: it takes back keeping the light on, \
                          whoever asked for it."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "number": {"type": "integer", "description": "The number of the rule they take back."},
                    "about": {"type": "string", "enum": ["light"], "description": "Instead of a number: light, to take back keeping the light on."}
                }
            })),
            silent: false,
        },
        Tool {
            name: LIST_RULES.into(),
            description: "Call this when the person asks what they asked you to do or not to do, or how they asked \
                          you to behave. Each rule comes with its number, for forget_rule only: tell them the \
                          rules in your own words, never their numbers."
                .into(),
            parameters: None,
            silent: false,
        },
    ];
    // A boundary (#9508): declared only with the switch, so off the
    // declaration is as before.
    if crate::remember::reopen::on()
        && let Some(properties) = tools[0]
            .parameters
            .as_mut()
            .and_then(|parameters| parameters.get_mut("properties"))
    {
        properties["boundary"] = json!({"type": "string",
            "description": "Only for a subject they asked you never to bring up yourself, such as 'don't mention my work anymore': one to four words naming it, such as 'their work'. Give the rule as 'Do not bring up their work unless they ask.' Leave out otherwise."});
    }
    tools
}

pub fn is_tool(name: &str) -> bool {
    matches!(name, KEEP_RULE | FORGET_RULE | LIST_RULES)
}

/// The memory's scope for the rules of this person ([`crate::remember::person_id`]),
/// or of the room's for `None`: beside their memory, never in it.
pub fn scope(person: Option<&str>) -> String {
    let person = person.map_or("everyone", |id| id.strip_prefix("p-").unwrap_or(id));
    format!("r-{person}")
}

/// The memory's request for a call, or what to tell the model at once.
pub fn request(call: &ToolCall, now_unix_ms: u64, scope: &str) -> Result<Value, Value> {
    Ok(match call.name.as_str() {
        KEEP_RULE => {
            let rule = call
                .args
                .get("rule")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            if !rule.chars().any(char::is_alphanumeric) {
                return Err(json!({"error": "There was no rule in that for me to keep."}));
            }
            if rule.len() > RULE_BYTES {
                return Err(
                    json!({"error": "That is too long for a rule: give it as one short sentence."}),
                );
            }
            let mark = match call.args.get("speaking_up").and_then(Value::as_str) {
                Some("never_first") => QUIET,
                Some("not_first_in_mornings") => QUIET_MORNINGS,
                _ => "",
            };
            let typed = typed_mark(&call.args)?;
            let boundary = boundary_mark(&call.args);
            json!({"op":"remember","person":scope,"at_unix_ms":now_unix_ms,"text":format!("{boundary}{mark}{typed}{rule}")})
        }
        // Never a default: "forget that rule" once took back the last rule
        // kept instead of the one meant (lamp-52e6, PR #822).
        FORGET_RULE => match call
            .args
            .get("number")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0 && *id <= i64::MAX as u64)
        {
            Some(id) => json!({"op":"forget","person":scope,"id":id}),
            None => return Err(which()),
        },
        _ => read_request(scope),
    })
}

/// The mark of a boundary from the `boundary` argument (#9508): empty
/// without the switch, or without a subject with a letter or digit in it.
/// Brackets are taken out, so the mark always reads back.
fn boundary_mark(args: &Value) -> String {
    let Some(subject) = args
        .get("boundary")
        .and_then(Value::as_str)
        .filter(|_| crate::remember::reopen::on())
    else {
        return String::new();
    };
    let subject: String = subject
        .chars()
        .filter(|c| !matches!(c, '[' | ']'))
        .collect();
    let subject = subject.split_whitespace().collect::<Vec<_>>().join(" ");
    if subject.len() > BOUNDARY_BYTES || !subject.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    format!("{BOUNDARY}{subject}] ")
}

/// The mark of a rule about one kind of thing said unprompted, from the
/// `about` arguments: empty when the rule has none, so it is told to
/// sessions and enforced by nothing. A limit that cannot be read is
/// refused with words the model can say, never kept half-typed.
fn typed_mark(args: &Value) -> Result<String, Value> {
    let time = |name: &str| -> Result<Option<u16>, Value> {
        let Some(value) = args.get(name).filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        minute(value.as_str().unwrap_or_default()).map(Some).ok_or_else(
            || json!({"error": format!("{name} must be a time of day as HH:MM in 24 hours, such as 09:00.")}),
        )
    };
    // A limit of the wrong type is refused, never read as false: the
    // provider does not hold the model to the declared schema.
    let flag = |name: &str| -> Result<bool, Value> {
        match args.get(name).filter(|value| !value.is_null()) {
            None => Ok(false),
            Some(value) => value
                .as_bool()
                .ok_or_else(|| json!({"error": format!("{name} must be true or false.")})),
        }
    };
    let (never, talking) = (flag("never")?, flag("not_while_talking")?);
    // The time the rule's own words name wins over a different hour given
    // beside them (#4346: "Quiet from ten at night until seven." was kept
    // with not_from 21:00, and the lamp went quiet an hour early).
    let words = args.get("rule").and_then(Value::as_str).unwrap_or_default();
    let before = time("not_before")?.map(|minute| as_said(minute, words, BEFORE_CUES));
    let from = time("not_from")?.map(|minute| as_said(minute, words, FROM_CUES));
    if !never && !talking && before.is_none() && from.is_none() {
        return Ok(String::new());
    }
    let about = match args.get("about").and_then(Value::as_str) {
        Some(about @ ("greeting" | "news" | "both")) => about,
        // #1677: the light going out when nobody is there, held or not.
        Some("light") if never && !talking && before.is_none() && from.is_none() => "light",
        Some("light") => {
            return Err(
                json!({"error": "For the light, give never only: keep the light on, or not."}),
            );
        }
        _ => {
            return Err(
                json!({"error": "Say what that is about: about must be greeting, news, both or light."}),
            );
        }
    };
    if before.is_some() && before == from {
        return Err(json!({"error": "not_before and not_from cannot be the same time."}));
    }
    let mut mark = format!("{TYPED}{about}");
    if never {
        mark.push_str(" never");
    }
    if let Some(minute) = before {
        mark.push_str(&format!(" not_before={minute}"));
    }
    if let Some(minute) = from {
        mark.push_str(&format!(" not_from={minute}"));
    }
    if talking {
        mark.push_str(" not_while_talking");
    }
    mark.push_str("] ");
    Ok(mark)
}

/// The words before the hour a rule's `not_from` names ("quiet from ten",
/// "after ten", "between ten and seven"), and before its `not_before`'s
/// ("until seven", "not before nine"). Not "to": it is also a time's own
/// word ("quarter to seven"), and an allowed window's end ("only from 8am
/// to 10pm", the reviewer-lead's P1 and P2 on #5439). Not "past" either:
/// it is a time's own word ("quarter past ten", P3 on 35630e1ce0).
const FROM_CUES: &[&str] = &["from", "after", "between"];
const BEFORE_CUES: &[&str] = &["until", "till", "til", "before"];

/// `minute`, or the hour the rule's words name after one of `cues` when it
/// sits near the model's: an hour off ("quiet from ten" given as 21:00,
/// #4346), or twelve off with the half of the day said ("until 7am" given
/// as 19:00). The half comes from the words ("pm", "at night", "in the
/// evening"; "am", "in the morning"), else from `minute`; its minutes are
/// kept. A digit hour past twelve is taken as said. A time's minutes are
/// never its hour: "ten past eleven" names eleven and "quarter to seven"
/// six, while "five to seven" may be a window as well as 06:55, so it
/// leaves `minute` as given. `minute` also stands when its hour is one the
/// words name after one of `cues` or a window's "to" / "and": the model
/// may have read an allowed window ("only greet me from 8am to 8pm", kept
/// as quiet before 08:00 and from 20:00) the other way round from the cues.
/// The hour after the other end's cues does not count: "from ten at night
/// until nine" given as from 21:00 is still the model an hour off.
/// Any other hour is the model reading the words another way, and `minute`
/// stands, as do words that name no hour after a cue.
fn as_said(minute: u16, words: &str, cues: &[&str]) -> u16 {
    const HOURS: [&str; 12] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    let lower = words.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == ':'))
        .filter(|word| !word.is_empty())
        .collect();
    let hour_of = |word: &str| -> Option<(u16, Option<bool>)> {
        if let Some(index) = HOURS.iter().position(|hour| *hour == word) {
            return Some((index as u16 + 1, None));
        }
        let (number, half) = match word.strip_suffix("pm") {
            Some(number) => (number, Some(true)),
            None => match word.strip_suffix("am") {
                Some(number) => (number, Some(false)),
                None => (word, None),
            },
        };
        let hours = number.split(':').next()?;
        let hour =
            (!hours.is_empty() && hours.len() <= 2 && hours.bytes().all(|b| b.is_ascii_digit()))
                .then(|| hours.parse::<u16>().ok())
                .flatten()
                .filter(|hour| *hour < 24)?;
        Some((hour, half))
    };
    // The time that begins at `at`, as its hour, its half when said, and
    // the index after it: None when no time begins there, Some(None) when
    // the words could name two different hours ("five to seven").
    let time_at = |at: usize| -> Option<Option<(u16, Option<bool>, usize)>> {
        let minutes = |word: &str| {
            matches!(word, "quarter" | "half" | "twenty")
                || HOURS.contains(&word)
                || (word.len() <= 2 && word.bytes().all(|b| b.is_ascii_digit()))
        };
        if let (Some(&first), Some(&by), Some(hour)) = (
            words.get(at),
            words.get(at + 1),
            words.get(at + 2).and_then(|word| hour_of(word)),
        ) {
            if minutes(first) && by == "past" {
                return Some(Some((hour.0, hour.1, at + 3)));
            }
            if minutes(first) && by == "to" {
                if first != "quarter" {
                    return Some(None);
                }
                let earlier = match hour.0 {
                    0 => 23,
                    1 => 12,
                    hour => hour - 1,
                };
                return Some(Some((earlier, hour.1, at + 3)));
            }
        }
        if matches!(words.get(at), Some(&("quarter" | "half"))) {
            return Some(None);
        }
        hour_of(words.get(at)?).map(|(hour, half)| Some((hour, half, at + 1)))
    };
    // The said hour in 24 hours, the half from the words after it, else
    // from `minute`; with whether the half was said.
    let in_hours = |(hour, half, after): (u16, Option<bool>, usize)| -> (u16, bool) {
        let half = half.or(match &words[after.min(words.len())..] {
            ["pm" | "tonight", ..] | ["at", "night", ..] | ["in", "the", "evening", ..] => {
                Some(true)
            }
            ["am", ..] | ["in", "the", "morning", ..] => Some(false),
            _ => None,
        });
        let said_half = half.is_some() || hour > 12;
        let hour = match (hour, half) {
            (13.., _) | (0, _) => hour,
            (hour, Some(true)) => hour % 12 + 12,
            (hour, Some(false)) => hour % 12,
            (hour, None) => hour % 12 + if minute / 60 >= 12 { 12 } else { 0 },
        };
        (hour, said_half)
    };
    let mut named = (1..words.len())
        .filter(|at| cues.contains(&words[at - 1]) || matches!(words[at - 1], "to" | "and"))
        .filter_map(|at| time_at(at).flatten());
    if named.any(|time| in_hours(time).0 == minute / 60) {
        return minute;
    }
    let said = (1..words.len())
        .filter(|at| cues.contains(&words[at - 1]))
        .find_map(time_at);
    let Some(Some(time)) = said else {
        return minute;
    };
    let (hour, said_half) = in_hours(time);
    let off = (24 + hour - minute / 60) % 24;
    if matches!(off, 1 | 23) || (said_half && off == 12) {
        hour * 60 + minute % 60
    } else {
        minute
    }
}

/// `HH:MM`, 24 hours, as the minute of the day.
fn minute(time: &str) -> Option<u16> {
    // Digits only: `parse` alone takes a sign, so "+1:+2" read as 01:02.
    let (hours, minutes) = time.split_once(':')?;
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if !(1..=2).contains(&hours.len()) || minutes.len() != 2 || !digits(hours) || !digits(minutes) {
        return None;
    }
    let (hours, minutes) = (hours.parse::<u16>().ok()?, minutes.parse::<u16>().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// The limits a typed mark's words give, for the kinds it is about: the
/// greeting, news, and whether the light is kept on (#1677). An unknown
/// word is left out: a newer voice's limit is not enforced by this one,
/// rather than misread.
fn limits(mark: &str) -> (lamp_msgs::Unprompted, bool, bool, bool) {
    let mut words = mark.split(' ');
    let about = words.next().unwrap_or_default();
    let mut limits = lamp_msgs::Unprompted::default();
    for word in words {
        match word.split_once('=') {
            None if word == "never" => limits.never = true,
            None if word == "not_while_talking" => limits.not_while_talking = true,
            Some(("not_before", minute)) => limits.not_before_minute = minute.parse().ok(),
            Some(("not_from", minute)) => limits.not_from_minute = minute.parse().ok(),
            _ => {}
        }
    }
    (
        limits,
        matches!(about, "greeting" | "both"),
        matches!(about, "news" | "both"),
        about == "light" && limits.never,
    )
}

/// Every limit of both, the strictest winning: the latest `not_before`,
/// the earliest `not_from`.
fn strictest(a: lamp_msgs::Unprompted, b: lamp_msgs::Unprompted) -> lamp_msgs::Unprompted {
    lamp_msgs::Unprompted {
        never: a.never || b.never,
        not_before_minute: a.not_before_minute.max(b.not_before_minute),
        not_from_minute: match (a.not_from_minute, b.not_from_minute) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        },
        not_while_talking: a.not_while_talking || b.not_while_talking,
    }
}

/// What the model is told for a number not given or not one of theirs:
/// nothing was removed.
fn which() -> Value {
    json!({"forgotten": false, "note": "Nothing was removed: I need the number of the rule they take back. Call list_rules, and if it is still not clear which one, ask them."})
}

/// One kept rule, without its mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: u64,
    pub at_unix_ms: u64,
    pub text: String,
    pub quiet: bool,
    pub quiet_mornings: bool,
    /// Its typed mark's words, `about` first, such as `greeting never`:
    /// empty for a rule with none.
    pub mark: String,
    /// Its limits on the greeting, and on news, said unprompted.
    pub hello: lamp_msgs::Unprompted,
    pub news: lamp_msgs::Unprompted,
    /// Asked to keep the light on: light-out never starts (#1677).
    pub keep_light_on: bool,
    /// A boundary's subject (#9508): never brought up by the lamp itself.
    pub boundary: Option<String>,
}

/// A record ID as the store gives them, 1 to `i64::MAX`; anything else is
/// a malformed answer.
pub fn valid_id(id: &Value) -> Option<u64> {
    id.as_u64().filter(|id| *id > 0 && *id <= i64::MAX as u64)
}

/// The rules in the memory's answer to `kept`, oldest first.
pub fn rules(answer: &Value) -> Option<Vec<Rule>> {
    if answer["ok"] != true {
        return None;
    }
    answer
        .get("entries")?
        .as_array()?
        .iter()
        .map(|entry| {
            parse(
                entry.get("id").and_then(valid_id)?,
                entry.get("at_unix_ms")?.as_u64()?,
                entry.get("text")?.as_str()?,
            )
        })
        .collect()
}

/// One kept rule from its stored text, its marks read off.
fn parse(id: u64, at_unix_ms: u64, text: &str) -> Option<Rule> {
    let (boundary, text) = match text
        .strip_prefix(BOUNDARY)
        .and_then(|text| text.split_once("] "))
    {
        Some((subject, text)) => (Some(subject.to_owned()), text),
        None => (None, text),
    };
    let (quiet, quiet_mornings, text) = if let Some(text) = text.strip_prefix(QUIET) {
        (true, false, text)
    } else if let Some(text) = text.strip_prefix(QUIET_MORNINGS) {
        (false, true, text)
    } else {
        (false, false, text)
    };
    let none = lamp_msgs::Unprompted::default();
    let (text, mark, hello, news, keep_light_on) = match text
        .strip_prefix(TYPED)
        .and_then(|text| text.split_once("] "))
    {
        Some((mark, text)) => {
            let (limits, hello, news, light) = limits(mark);
            let only = |about| if about { limits } else { none };
            (text, mark, only(hello), only(news), light)
        }
        None => (text, "", none, none, false),
    };
    Some(Rule {
        id,
        at_unix_ms,
        text: text.to_owned(),
        quiet,
        quiet_mornings,
        mark: mark.to_owned(),
        hello,
        news,
        keep_light_on,
        boundary,
    })
}

/// What keeping a rule does beside the rules its scope already keeps
/// (#4346, the setup walk on lamp-c0a4 on 5 Nov).
#[derive(Debug, PartialEq)]
pub enum Beside {
    /// The same rule is kept already, as this one: nothing is written, so
    /// "no hello" said twice is one rule.
    Already(u64),
    /// Keep `line`; then forget `replaces`, the older rules about the same
    /// thing with the same limit, so "ten, not nine" replaces the nine. A
    /// limit of theirs the new rule does not give is carried into `line`:
    /// "ten, not nine" keeps the "until seven".
    Keep { line: Value, replaces: Vec<u64> },
}

/// What keeping `line`, a [`request`] for [`KEEP_RULE`], does beside the
/// rules `kept` in its scope. Only a typed rule (a mark) replaces another:
/// the words of an untyped one are kept again only when they differ.
pub fn beside(kept: &[Rule], mut line: Value) -> Beside {
    let Some(new) = line["text"].as_str().and_then(|text| parse(0, 0, text)) else {
        return Beside::Keep {
            line,
            replaces: vec![],
        };
    };
    let flags = |rule: &Rule| (rule.quiet, rule.quiet_mornings);
    if let Some(old) = kept.iter().find(|old| {
        flags(old) == flags(&new)
            && old.mark == new.mark
            && old.boundary == new.boundary
            && (!new.mark.is_empty() || old.text.trim().eq_ignore_ascii_case(new.text.trim()))
    }) {
        return Beside::Already(old.id);
    }
    if new.mark.is_empty() {
        return Beside::Keep {
            line,
            replaces: vec![],
        };
    }
    let words =
        |mark: &str| -> Vec<String> { mark.split(' ').skip(1).map(str::to_owned).collect() };
    let key = |word: &str| word.split('=').next().unwrap_or_default().to_owned();
    let about = |mark: &str| mark.split(' ').next().unwrap_or_default().to_owned();
    let mut merged = words(&new.mark);
    let mut replaces = vec![];
    for old in kept {
        let shares = |merged: &[String]| {
            words(&old.mark)
                .iter()
                .any(|word| merged.iter().any(|ours| key(ours) == key(word)))
        };
        if old.mark.is_empty()
            || flags(old) != flags(&new)
            || about(&old.mark) != about(&new.mark)
            || !shares(&words(&new.mark))
        {
            continue;
        }
        for word in words(&old.mark) {
            if !merged.iter().any(|ours| key(ours) == key(&word)) {
                merged.push(word);
            }
        }
        replaces.push(old.id);
    }
    if replaces.is_empty() {
        return Beside::Keep { line, replaces };
    }
    // The order `typed_mark` writes them in; a newer voice's word last.
    let rank = |word: &String| {
        ["never", "not_before", "not_from", "not_while_talking"]
            .iter()
            .position(|known| key(word) == *known)
            .unwrap_or(4)
    };
    merged.sort_by_key(rank);
    let prefix = match flags(&new) {
        (true, _) => QUIET,
        (_, true) => QUIET_MORNINGS,
        _ => "",
    };
    let mark = std::iter::once(about(&new.mark))
        .chain(merged)
        .collect::<Vec<_>>()
        .join(" ");
    line["text"] = json!(format!("{prefix}{TYPED}{mark}] {}", new.text));
    Beside::Keep { line, replaces }
}

/// What to tell the model for the memory's answer, and whether the rules
/// changed. `None` for an answer that is not one to that request. `when`
/// says how long ago a moment was, the way a person would.
pub fn answer_for(
    name: &str,
    answer: &Value,
    when: impl Fn(u64) -> String,
) -> Option<(Value, bool)> {
    if answer["ok"] != true {
        return match answer.get("error").and_then(Value::as_str)? {
            "full" if name == KEEP_RULE => Some((
                json!({"error": "I am keeping as many rules as I can. Ask which one they want me to drop."}),
                false,
            )),
            "empty" => Some((
                json!({"error": "There was no rule in that for me to keep."}),
                false,
            )),
            _ => None,
        };
    }
    Some(match name {
        KEEP_RULE => {
            answer.get("id").and_then(valid_id)?;
            (
                json!({"kept_rule": true, "note": "Follow it from now on, with them, without being reminded."}),
                true,
            )
        }
        // `forget {id}` answers how many records went: a count, nothing else.
        FORGET_RULE => match answer.get("removed")?.as_u64()? {
            0 => (which(), false),
            _ => (
                json!({"forgotten": true, "note": "Stop following it from now on."}),
                true,
            ),
        },
        _ => {
            let listed: Vec<Value> = rules(answer)?
                .iter()
                .map(|rule| json!({"number": rule.id, "rule": rule.text, "when": when(rule.at_unix_ms)}))
                .collect();
            if listed.is_empty() {
                (
                    json!({"rules": [], "note": "They have not asked you for anything like that."}),
                    false,
                )
            } else {
                (
                    json!({"rules": listed, "note": "The numbers are for forget_rule only: never say them."}),
                    false,
                )
            }
        }
    })
}

/// The memory's request for every rule of a scope.
pub fn read_request(scope: &str) -> Value {
    json!({"op":"kept","person":scope,"max_bytes":READ_BYTES})
}

/// Whether one more rule may be kept beside these, or what to tell the
/// model: nothing is dropped to make room.
pub fn admit(kept: &[Rule]) -> Result<(), Value> {
    if kept.len() >= MOST_RULES {
        return Err(json!({"kept_rule": false, "note": format!(
            "Nothing was kept: I already keep {MOST_RULES} rules for them, the most I keep. Tell them, and ask which rule they want me to drop; then call forget_rule with its number and keep the new one."
        )}));
    }
    Ok(())
}

/// The room's rules, and the known person's when someone is, read before
/// `until`. `None` when either could not be had.
#[allow(clippy::type_complexity)]
pub fn read(
    ask: impl Fn(&Value, Duration) -> Option<Value>,
    person: Option<&str>,
    until: Instant,
) -> Option<(Vec<Rule>, Option<Vec<Rule>>)> {
    let one = |person: Option<&str>| {
        let left = until.checked_duration_since(Instant::now())?;
        rules(&ask(&read_request(&scope(person)), left)?)
    };
    let room = one(None)?;
    let theirs = match person {
        Some(person) => Some(one(Some(person))?),
        None => None,
    };
    Some((room, theirs))
}

/// What a session is told of the rules: nothing at all when there are
/// none. The rules `forget_rule` acts on (theirs, or the room's when
/// nobody is known) are numbered.
pub fn note(room: &[Rule], theirs: Option<&[Rule]>) -> String {
    if room.is_empty() && theirs.is_none_or(<[Rule]>::is_empty) {
        return String::new();
    }
    let mut note = String::from(
        "\n\nHow you were asked to behave\nThese are corrections and standing preferences people gave you about \
         how you behave with them. Follow them without being reminded and do not mention them unless asked; if \
         someone asks what they asked of you, call list_rules. A number in brackets is for forget_rule only: never \
         say it.\n",
    );
    // A boundary (#9508), said only when one is kept.
    if room
        .iter()
        .chain(theirs.unwrap_or_default())
        .any(|rule| rule.boundary.is_some())
    {
        note.push_str(BOUNDARY_RULE);
    }
    let lines = |note: &mut String, rules: &[Rule], numbered: bool| {
        for rule in rules {
            note.push_str("- ");
            if numbered {
                note.push_str(&format!("({}) ", rule.id));
            }
            note.push_str(&rule.text);
            note.push('\n');
        }
    };
    match theirs {
        None => {
            note.push_str("Asked in this room:\n");
            lines(&mut note, room, true);
        }
        Some(theirs) => {
            if !room.is_empty() {
                note.push_str("Asked in this room by someone unknown:\n");
                lines(&mut note, room, false);
            }
            if !theirs.is_empty() {
                note.push_str(
                    "Asked by the person at the lamp as this conversation began, whose face you know:\n",
                );
                lines(&mut note, theirs, true);
            }
        }
    }
    note
}

/// What a session is told beside a boundary (#9508).
pub const BOUNDARY_RULE: &str = "A rule not to bring something up is a boundary: never raise that subject yourself, but when they ask about it, answer as usual.\n";

/// The typed fact for the policy: the room's rules and theirs together.
pub fn facts(person: Option<&str>, room: &[Rule], theirs: &[Rule]) -> lamp_msgs::Rules {
    let all = || room.iter().chain(theirs);
    lamp_msgs::Rules {
        person: person.unwrap_or("everyone").to_owned(),
        quiet: all().any(|rule| rule.quiet),
        quiet_mornings: all().any(|rule| rule.quiet || rule.quiet_mornings),
        rules: u32::try_from(all().count()).unwrap_or(u32::MAX),
        hello: all()
            .map(|rule| rule.hello)
            .fold(Default::default(), strictest),
        news: all()
            .map(|rule| rule.news)
            .fold(Default::default(), strictest),
        // The room's (#1677): the light is one thing everyone at the lamp
        // shares, and it goes out only when nobody is there.
        keep_light_on: room.iter().any(|rule| rule.keep_light_on),
    }
}

/// Whether `call` keeps a rule about the light: kept in the room's scope,
/// whoever says it (#1677, the first builder on 19 Oct).
pub fn keeps_light(call: &ToolCall) -> bool {
    call.name == KEEP_RULE && call.args.get("about").and_then(Value::as_str) == Some("light")
}

/// Whether `call` takes back keeping the light on: every such rule of the
/// room's, without a number (the room's rules are not numbered for a known
/// person).
pub fn forgets_light(call: &ToolCall) -> bool {
    call.name == FORGET_RULE
        && call.args.get("number").is_none_or(Value::is_null)
        && call.args.get("about").and_then(Value::as_str) == Some("light")
}

/// Say the fact on `memory/rules`, kept until the next, from a thread of its
/// own: the bus's file work never holds up a session's note or a call.
/// Coalescing: only the newest fact waits, and an older one not yet said is
/// replaced. A bus that cannot be used is said once and changes nothing
/// else.
pub fn publish(facts: &lamp_msgs::Rules) {
    // A test's own switch ([`set_on_for_test`]) never says anything on the
    // process's one bus, which another test may be reading.
    if on_for_test() {
        return;
    }
    let Some(root) = BUS.get() else { return };
    SAID.store(true, std::sync::atomic::Ordering::Release);
    // Held only to put or take one fact, never across the bus's work: a
    // newer fact must not be dropped because the publisher is taking one.
    match WAITING.lock() {
        Ok(mut waiting) => *waiting = Some(facts.clone()),
        Err(_) => return,
    }
    let wake = WAKE.get_or_init(|| {
        let (wake, woken) = sync_channel::<()>(1);
        let root = root.clone();
        let spawned = std::thread::Builder::new()
            .name("lamp-voice-rules-bus".into())
            .spawn(move || publisher(&root, &woken));
        if spawned.is_err() {
            eprintln!("lamp-voice provider: no thread for the rules' bus; they are not published");
        }
        wake
    });
    let _ = wake.try_send(());
}

/// Whether any fact has been given to the publisher since this process
/// started.
static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a fact has been said since the start.
pub fn said() -> bool {
    SAID.load(std::sync::atomic::Ordering::Acquire)
}

/// The room's fact read at the voice's start (#1747): said only if no
/// session or rule has said one first, so a newer fact with a known
/// person's limits is never replaced by the room's alone.
pub fn publish_first(facts: &lamp_msgs::Rules) {
    if on_for_test() {
        return;
    }
    if !said() {
        publish(facts);
    }
}

/// The newest fact not yet said, and the publisher thread's wake-up.
static WAITING: Mutex<Option<lamp_msgs::Rules>> = Mutex::new(None);
static WAKE: OnceLock<SyncSender<()>> = OnceLock::new();

fn publisher(root: &Path, woken: &Receiver<()>) {
    let mut out: Option<lamp_bus::Publisher> = None;
    let mut said = false;
    while woken.recv().is_ok() {
        let Some(facts) = WAITING.lock().ok().and_then(|mut waiting| waiting.take()) else {
            continue;
        };
        // A test holds this to stand for a bus whose file work hangs.
        #[cfg(test)]
        let _stalled = tests::STALL.lock();
        if out.is_none() {
            out = lamp_bus::Bus::new(root)
                .and_then(|bus| {
                    bus.publisher_declared(
                        lamp_msgs::Rules::TOPIC,
                        &lamp_msgs::Rules::declaration(),
                        crate::bus_out::SOURCE,
                    )
                })
                .map_err(|error| {
                    if !std::mem::replace(&mut said, true) {
                        eprintln!(
                            "lamp-voice provider: rules are not published on the bus: {error}"
                        );
                    }
                })
                .ok();
        }
        if let Some(publisher) = out.as_mut() {
            let _ = publisher.publish_json(0, &facts);
        }
        let (count, changed) = &HANDLED;
        if let Ok(mut count) = count.lock() {
            *count += 1;
            changed.notify_all();
        }
    }
}

/// How many facts the publisher thread has handled, published or not: what
/// a test waits on instead of the clock.
static HANDLED: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

#[cfg(test)]
fn handled() -> u64 {
    *HANDLED.0.lock().unwrap()
}

/// Wait until the publisher thread has handled a fact after `seen`. The
/// timeout only guards against a hung test; it decides nothing.
#[cfg(test)]
fn wait_handled(seen: u64) {
    let (count, changed) = &HANDLED;
    let (count, timeout) = changed
        .wait_timeout_while(count.lock().unwrap(), Duration::from_secs(60), |count| {
            *count <= seen
        })
        .unwrap();
    assert!(
        !timeout.timed_out(),
        "the publisher handled nothing: {count}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both voice routes say the rules' fact on the bus (#5409): the second
    /// route, the product's, started the memory but never `bus_on`, so
    /// `memory/rules` stayed empty and lamp-policy's `--rules` held nothing.
    #[test]
    fn both_routes_say_the_rules_on_the_bus() {
        for (route, source) in [
            ("provider_worker", include_str!("provider_worker.rs")),
            (
                "second_provider/worker",
                include_str!("second_provider/worker.rs"),
            ),
        ] {
            assert!(
                source.contains("crate::rules::bus_on(root, socket)"),
                "{route}"
            );
        }
    }

    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall {
            id: "c1".into(),
            name: name.into(),
            args,
        }
    }

    fn rule(id: u64, text: &str) -> Rule {
        rules(&json!({"ok":true,"entries":[{"id":id,"at_unix_ms":1,"text":text}]})).unwrap()[0]
            .clone()
    }

    /// #9508: with `LAMP_MEMORY_REOPEN`, keep_rule declares `boundary`; a
    /// rule kept with one is marked, read back with its subject and told
    /// without the mark, and the same boundary twice is one rule. Off, a
    /// `boundary` argument is not kept.
    #[test]
    fn a_boundary_is_kept_as_a_marked_rule_only_with_the_switch() {
        let args = json!({"rule":"Do not bring up their work unless they ask.","boundary":" their [work] "});
        let off = request(&call(KEEP_RULE, args.clone()), 1, "r-x").unwrap();
        assert_eq!(off["text"], "Do not bring up their work unless they ask.");
        crate::remember::reopen::set_on_for_test(true);
        let declared = tools()[0].parameters.as_ref().unwrap()["properties"]["boundary"].clone();
        let line = request(&call(KEEP_RULE, args), 1, "r-x").unwrap();
        let empty = request(
            &call(KEEP_RULE, json!({"rule":"Be brief.","boundary":"[ ]"})),
            1,
            "r-x",
        )
        .unwrap();
        crate::remember::reopen::set_on_for_test(false);
        assert_eq!(declared["type"], "string");
        assert_eq!(empty["text"], "Be brief.");
        assert_eq!(
            line["text"],
            "[boundary their work] Do not bring up their work unless they ask."
        );
        let kept = rule(3, line["text"].as_str().unwrap());
        assert_eq!(kept.boundary.as_deref(), Some("their work"));
        assert_eq!(kept.text, "Do not bring up their work unless they ask.");
        assert_eq!(
            beside(std::slice::from_ref(&kept), line),
            Beside::Already(3)
        );
        let told = note(&[], Some(&[kept]));
        assert!(told.contains(BOUNDARY_RULE));
        assert!(!told.contains("[boundary"));
        // No boundary kept: the note is as before.
        assert!(!note(&[], Some(&[rule(4, "Be brief.")])).contains(BOUNDARY_RULE));
    }

    /// lamp-52e6, PR #822: "from now on please keep your answers to one
    /// short sentence" was obeyed in the session and never kept. The
    /// declaration names the standing forms, and leaves one-off requests out.
    #[test]
    fn keep_rule_is_declared_for_standing_corrections_and_not_one_off_requests() {
        let tools = tools();
        for tool in &tools {
            tool.validate().unwrap();
        }
        let keep = &tools[0].description;
        for form in [
            "from now on",
            "'always'",
            "'never'",
            "'stop ...'",
            "'don't call me ...'",
            "one short sentence",
            "not enough",
            "one-off request",
        ] {
            assert!(keep.contains(form), "{form}");
        }
        let forget = &tools[1];
        assert!(forget.description.contains("list_rules"));
        // A number, or about: light (#1677), so neither is required alone.
        let parameters = forget.parameters.as_ref().unwrap();
        assert_eq!(parameters["required"], Value::Null);
        assert_eq!(parameters["properties"]["about"]["enum"], json!(["light"]));
    }

    /// #1677: "keep the light on" is a typed rule about the light, never
    /// only; it is the room's, kept there whoever says it, and the fact says
    /// it from the room's rules alone. "You can turn your light off again"
    /// takes it back without a number.
    #[test]
    fn keep_the_light_on_is_the_rooms_rule_and_taken_back_without_a_number() {
        let keep = |args| request(&call(KEEP_RULE, args), 7, "r-everyone");
        let kept = keep(json!({"rule":"Keep the light on.","about":"light","never":true})).unwrap();
        assert_eq!(kept["text"], "[unprompted light never] Keep the light on.");
        assert!(keeps_light(&call(
            KEEP_RULE,
            json!({"rule":"x","about":"light","never":true})
        )));
        assert!(!keeps_light(&call(
            KEEP_RULE,
            json!({"rule":"x","about":"news","never":true})
        )));
        // Never only: a time or talking is refused with words to say.
        for args in [
            json!({"rule":"x","about":"light","never":true,"not_before":"09:00"}),
            json!({"rule":"x","about":"light","not_from":"22:00"}),
            json!({"rule":"x","about":"light","never":true,"not_while_talking":true}),
        ] {
            let told = keep(args.clone()).unwrap_err();
            assert!(
                told["error"].as_str().unwrap().contains("never only"),
                "{args}"
            );
        }
        // Read back: the room's rule sets the fact; the same rule among a
        // person's (kept before this) does not, and greeting rules don't.
        let light = rule(4, "[unprompted light never] Keep the light on.");
        assert!(light.keep_light_on);
        assert_eq!(light.text, "Keep the light on.");
        assert!(!rule(5, "[unprompted greeting never] Don't greet me.").keep_light_on);
        assert!(facts(Some("p-1"), std::slice::from_ref(&light), &[]).keep_light_on);
        assert!(facts(None, std::slice::from_ref(&light), &[]).keep_light_on);
        assert!(!facts(Some("p-1"), &[], std::slice::from_ref(&light)).keep_light_on);
        // Taken back with about: light and no number; a number is as ever.
        assert!(forgets_light(&call(FORGET_RULE, json!({"about":"light"}))));
        assert!(!forgets_light(&call(
            FORGET_RULE,
            json!({"about":"light","number":3})
        )));
        assert!(!forgets_light(&call(FORGET_RULE, json!({"number":3}))));
    }

    #[test]
    fn a_rule_is_kept_beside_the_persons_memory_with_its_mark() {
        assert_eq!(scope(Some("p-be9688998f085098")), "r-be9688998f085098");
        assert_eq!(scope(None), "r-everyone");
        let keep = |args| request(&call(KEEP_RULE, args), 7, "r-x");
        assert_eq!(
            keep(json!({"rule":" Do not tell them the weather. ","speaking_up":"not_first_in_mornings"})).unwrap(),
            json!({"op":"remember","person":"r-x","at_unix_ms":7,"text":"[quiet_mornings] Do not tell them the weather."})
        );
        assert_eq!(
            keep(json!({"rule":"Call them Minh."})).unwrap()["text"],
            "Call them Minh."
        );
        assert!(keep(json!({"rule":" ... "})).is_err());
        assert!(keep(json!({"rule":"x".repeat(201)})).is_err());
        assert_eq!(
            request(&call(FORGET_RULE, json!({"number":3})), 7, "r-x").unwrap(),
            json!({"op":"forget","person":"r-x","id":3})
        );
        // No number, or not a rule's: the memory is asked nothing.
        for args in [json!({}), json!({"number":0}), json!({"number":"first"})] {
            let told = request(&call(FORGET_RULE, args), 7, "r-x").unwrap_err();
            assert_eq!(told["forgotten"], false);
            assert!(told["note"].as_str().unwrap().contains("list_rules"));
        }
        assert_eq!(
            request(&call(LIST_RULES, json!({})), 7, "r-x").unwrap(),
            json!({"op":"kept","person":"r-x","max_bytes":16384})
        );
    }

    #[test]
    fn the_mark_becomes_the_typed_fact_and_never_reaches_the_model() {
        let morning = rule(1, "[quiet_mornings] Do not speak first in the morning.");
        assert_eq!(morning.text, "Do not speak first in the morning.");
        let name = rule(2, "Call them Minh.");
        let fact = facts(Some("p-1"), &[name], &[morning]);
        assert_eq!(
            fact,
            lamp_msgs::Rules {
                person: "p-1".into(),
                quiet: false,
                quiet_mornings: true,
                rules: 2,
                hello: Default::default(),
                news: Default::default(),
                keep_light_on: false,
            }
        );
        let never = rule(3, "[quiet] Never speak first.");
        let fact = facts(None, &[never], &[]);
        assert!(fact.quiet && fact.quiet_mornings && fact.person == "everyone");
        let (listed, changed) = answer_for(
            LIST_RULES,
            &json!({"ok":true,"entries":[{"id":1,"at_unix_ms":1,"text":"[quiet_mornings] Do not speak first in the morning."}]}),
            |_| "today".into(),
        )
        .unwrap();
        assert!(!changed);
        assert_eq!(
            listed["rules"],
            json!([{"number":1,"rule":"Do not speak first in the morning.","when":"today"}])
        );
    }

    /// #813: "don't greet me before nine" and "no news while I'm on a call"
    /// become the policy's hard rules, kept as a mark the model never sees.
    #[test]
    fn a_rule_about_greeting_or_news_becomes_typed_limits_for_the_policy() {
        let keep = |args: Value| request(&call(KEEP_RULE, args), 7, "r-x");
        let text = |request: Value| request["text"].as_str().unwrap().to_owned();
        let greet = text(
            keep(json!({"rule":"Do not greet them before nine.","about":"greeting","not_before":"09:00"}))
                .unwrap(),
        );
        assert_eq!(
            greet,
            "[unprompted greeting not_before=540] Do not greet them before nine."
        );
        let call_news = text(
            keep(json!({"rule":"No news while they are on a call.","about":"news","not_while_talking":true}))
                .unwrap(),
        );
        let late = text(
            keep(json!({"rule":"Nothing unasked after ten at night.","about":"both","not_from":"22:00","speaking_up":"not_first_in_mornings"}))
                .unwrap(),
        );
        assert!(late.starts_with("[quiet_mornings] [unprompted both not_from=1320] "));
        let (greet, call_news, late) = (rule(1, &greet), rule(2, &call_news), rule(3, &late));
        assert_eq!(greet.text, "Do not greet them before nine.");
        assert_eq!(late.text, "Nothing unasked after ten at night.");
        assert!(late.quiet_mornings);
        let fact = facts(Some("p-1"), &[late], &[greet, call_news]);
        assert_eq!(
            fact.hello,
            lamp_msgs::Unprompted {
                not_before_minute: Some(540),
                not_from_minute: Some(1320),
                ..Default::default()
            }
        );
        assert_eq!(
            fact.news,
            lamp_msgs::Unprompted {
                not_from_minute: Some(1320),
                not_while_talking: true,
                ..Default::default()
            }
        );
        // The strictest of two windows; a word a newer voice wrote is left out.
        let earlier = rule(
            4,
            "[unprompted greeting not_from=1260 louder] Quiet from nine at night.",
        );
        assert_eq!(
            facts(
                None,
                &[earlier],
                &[rule(5, "[unprompted greeting never] Never greet.")]
            )
            .hello,
            lamp_msgs::Unprompted {
                never: true,
                not_from_minute: Some(1260),
                ..Default::default()
            }
        );
        // A rule with no limit is told to sessions and enforces nothing.
        // Explicit false or null is no limit, as before.
        let unset = keep(
            json!({"rule":"Call them Minh.","about":"news","never":false,"not_while_talking":null}),
        );
        assert_eq!(unset.unwrap()["text"], "Call them Minh.");
        let plain = keep(json!({"rule":"Call them Minh.","about":"greeting"})).unwrap();
        assert_eq!(plain["text"], "Call them Minh.");
        let fact = facts(None, &[rule(6, "Call them Minh.")], &[]);
        assert_eq!((fact.hello, fact.news), Default::default());
        // A limit that cannot be read is refused, never kept half-typed.
        for bad in [
            json!({"rule":"r","not_before":"09:00"}),
            json!({"rule":"r","about":"weather","never":true}),
            json!({"rule":"r","about":"news","not_before":"9"}),
            json!({"rule":"r","about":"news","not_before":"24:00"}),
            json!({"rule":"r","about":"news","not_before":"09:5"}),
            json!({"rule":"r","about":"news","not_before":"+1:+2"}),
            json!({"rule":"r","about":"news","not_before":"-0:00"}),
            json!({"rule":"r","about":"news","not_before":" 9:00"}),
            json!({"rule":"r","about":"news","not_before":"09: 00"}),
            json!({"rule":"r","about":"news","not_from":"23:60"}),
            json!({"rule":"r","about":"news","not_from":"123:00"}),
            json!({"rule":"r","about":"greeting","never":"true"}),
            json!({"rule":"r","about":"news","not_while_talking":1}),
            json!({"rule":"r","about":"greeting","never":"true","not_before":"09:00"}),
            json!({"rule":"r","about":"news","not_before":540}),
            json!({"rule":"r","about":"news","not_before":"09:00","not_from":"09:00"}),
        ] {
            assert!(keep(bad.clone()).unwrap_err()["error"].is_string(), "{bad}");
        }
    }

    /// #4346, the setup walk on lamp-c0a4 on 5 Nov: "ten at night until
    /// seven" was kept as quiet from nine (not_from=1260). The hour the
    /// rule's own words name is kept, in the half of the day they say.
    #[test]
    fn quiet_hours_are_kept_at_the_hour_the_rule_says() {
        let text = |args: Value| {
            request(&call(KEEP_RULE, args), 7, "r-x").unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            text(
                json!({"rule":"Quiet from ten at night until seven.","about":"both","not_from":"21:00","not_before":"07:00"})
            ),
            "[unprompted both not_before=420 not_from=1320] Quiet from ten at night until seven."
        );
        // "Ten, not nine": the hour after "from", in the model's half of the day.
        assert_eq!(
            text(json!({"rule":"Quiet from ten, not nine.","about":"both","not_from":"21:00"})),
            "[unprompted both not_from=1320] Quiet from ten, not nine."
        );
        for (rule, from, minute) in [
            ("No news after 10pm.", "21:00", "1320"),
            ("No news after 10:30 PM.", "21:30", "1350"),
            ("No news after ten thirty.", "22:30", "1350"),
            ("Nothing after 22:00.", "21:00", "1320"),
            ("No news after ten at night.", "10:00", "1320"),
            ("No news in the evening.", "21:00", "1260"),
        ] {
            let kept = text(json!({"rule":rule,"about":"news","not_from":from}));
            assert!(
                kept.contains(&format!("not_from={minute}]")),
                "{rule}: {kept}"
            );
        }
        assert_eq!(
            text(
                json!({"rule":"Do not greet me until 7am.","about":"greeting","not_before":"19:00"})
            ),
            "[unprompted greeting not_before=420] Do not greet me until 7am."
        );
        assert_eq!(
            text(
                json!({"rule":"Do not greet them before nine.","about":"greeting","not_before":"09:00"})
            ),
            "[unprompted greeting not_before=540] Do not greet them before nine."
        );
        // The reviewer-lead's P1 and P2 on #5439: an allowed window, and a
        // time's own "to", leave the model's hours as given.
        assert_eq!(
            text(
                json!({"rule":"Only greet me from 8am to 10pm.","about":"greeting","not_before":"08:00","not_from":"22:00"})
            ),
            "[unprompted greeting not_before=480 not_from=1320] Only greet me from 8am to 10pm."
        );
        assert_eq!(
            text(
                json!({"rule":"Only greet me between 8am and 10pm.","about":"greeting","not_before":"08:00","not_from":"22:00"})
            ),
            "[unprompted greeting not_before=480 not_from=1320] Only greet me between 8am and 10pm."
        );
        assert_eq!(
            text(
                json!({"rule":"Don't greet me before quarter to seven.","about":"greeting","not_before":"06:45"})
            ),
            "[unprompted greeting not_before=405] Don't greet me before quarter to seven."
        );
        // The reviewer-lead's HOLD on 35630e1ce0: a twelve-hour allowed
        // window (P1), a time's minutes taken as its hour (P2), and "past"
        // as a cue (P3), with the hours already right kept as they are.
        for (rule, before, from, mark) in [
            (
                "Only greet me from 8am to 8pm.",
                "08:00",
                "20:00",
                "not_before=480 not_from=1200",
            ),
            (
                "Only greet me from 7am to 7pm.",
                "07:00",
                "19:00",
                "not_before=420 not_from=1140",
            ),
            (
                "Only greet me from 9pm to 10pm.",
                "21:00",
                "22:00",
                "not_before=1260 not_from=1320",
            ),
            ("Quiet from ten past eleven.", "", "23:10", "not_from=1390"),
            ("Quiet from ten past nine.", "", "21:10", "not_from=1270"),
            (
                "Don't greet me until five to seven.",
                "06:55",
                "",
                "not_before=415",
            ),
            (
                "No news before quarter past ten; quiet from eleven.",
                "10:15",
                "23:00",
                "not_before=615 not_from=1380",
            ),
            // Kept working, as given or corrected as before.
            ("Quiet from ten.", "", "21:00", "not_from=1320"),
            ("Quiet from half past eleven.", "", "22:30", "not_from=1410"),
            ("No news after 9 pm.", "", "20:00", "not_from=1260"),
            (
                "No news between 7 and 9.",
                "21:00",
                "19:00",
                "not_before=1260 not_from=1140",
            ),
            ("Quiet from midnight.", "", "00:00", "not_from=0"),
            ("No news before noon.", "12:00", "", "not_before=720"),
            ("Quiet from 12am.", "", "00:00", "not_from=0"),
            ("No news before 12pm.", "12:00", "", "not_before=720"),
            (
                "Chỉ chào từ 8 giờ sáng đến 10 giờ tối.",
                "08:00",
                "22:00",
                "not_before=480 not_from=1320",
            ),
            (
                "Quiet from ten at night until seven.",
                "07:00",
                "21:00",
                "not_before=420 not_from=1320",
            ),
            (
                "Only greet me from 8am to 10pm.",
                "08:00",
                "22:00",
                "not_before=480 not_from=1320",
            ),
            // The reviewer-lead's HOLD on f5124c87a6: the hour an hour off
            // is the other end's, and is corrected all the same.
            (
                "Quiet from ten at night until nine.",
                "",
                "21:00",
                "not_from=1320",
            ),
            (
                "Quiet from nine at night until eight.",
                "",
                "20:00",
                "not_from=1260",
            ),
            ("Quiet from ten until nine.", "10:00", "", "not_before=540"),
        ] {
            let mut args = json!({"rule": rule, "about": "both"});
            for (name, time) in [("not_before", before), ("not_from", from)] {
                if !time.is_empty() {
                    args[name] = json!(time);
                }
            }
            assert_eq!(
                text(args),
                format!("[unprompted both {mark}] {rule}"),
                "{rule}"
            );
        }
    }

    /// #4346: "no hello" said twice is one rule, and "ten, not nine"
    /// replaces the nine, keeping its "until seven".
    #[test]
    fn a_rule_kept_again_is_one_rule_and_a_correction_replaces_it() {
        let kept = [
            rule(
                4,
                "[unprompted greeting never] No hello when they sit down.",
            ),
            rule(
                5,
                "[unprompted both not_before=420 not_from=1260] Quiet from nine at night until seven.",
            ),
            rule(6, "Call them Minh."),
        ];
        let line = |args: Value| request(&call(KEEP_RULE, args), 7, "r-x").unwrap();
        assert_eq!(
            beside(
                &kept,
                line(json!({"rule":"Don't say hello.","about":"greeting","never":true}))
            ),
            Beside::Already(4)
        );
        assert_eq!(
            beside(&kept, line(json!({"rule":"call them minh. "}))),
            Beside::Already(6)
        );
        let Beside::Keep {
            line: kept_line,
            replaces,
        } = beside(
            &kept,
            line(
                json!({"rule":"Quiet from ten at night, not nine.","about":"both","not_from":"21:00"}),
            ),
        )
        else {
            panic!("a correction is kept");
        };
        assert_eq!(replaces, [5]);
        assert_eq!(
            kept_line["text"],
            "[unprompted both not_before=420 not_from=1320] Quiet from ten at night, not nine."
        );
        // Another kind, or no shared limit, replaces nothing.
        for args in [
            json!({"rule":"No news while I'm on a call.","about":"news","not_while_talking":true}),
            json!({"rule":"Never say anything unasked.","about":"both","never":true}),
            json!({"rule":"Answer in short sentences."}),
        ] {
            let Beside::Keep { replaces, .. } = beside(&kept, line(args.clone())) else {
                panic!("{args}");
            };
            assert!(replaces.is_empty(), "{args}");
        }
        // The same words under another flag are another rule: a quiet one
        // is not the plain one kept again (the reviewer-lead's P3 on #5439).
        let quiet = [rule(8, "[quiet] Call them Minh.")];
        assert!(matches!(
            beside(&quiet, json!({"text": "Call them Minh."})),
            Beside::Keep { .. }
        ));
    }

    #[test]
    fn a_session_is_told_the_rooms_rules_and_only_the_known_persons_numbered() {
        assert_eq!(note(&[], None), "");
        assert_eq!(note(&[], Some(&[])), "");
        let room = [rule(4, "Answer in short sentences.")];
        let theirs = [rule(9, "Do not call them sir.")];
        let told = note(&room, Some(&theirs));
        assert!(told.contains("- Answer in short sentences.\n"), "{told}");
        assert!(told.contains("- (9) Do not call them sir.\n"), "{told}");
        assert!(note(&room, None).contains("- (4) Answer in short sentences.\n"));
    }

    /// What the publisher thread waits on while a test stands for a bus
    /// whose file work hangs (a declaration FIFO nobody writes, on the lamp).
    pub(super) static STALL: Mutex<()> = Mutex::new(());

    /// The only test that names a bus: [`BUS`] is set once per process.
    /// A bus that hangs does not hold up a session's note; once it moves the
    /// fact is kept there. Nothing here waits on the clock but a hang guard.
    #[test]
    fn the_fact_is_kept_on_the_bus_and_a_stalled_bus_never_holds_up_a_session() {
        use std::{
            io::{BufRead, BufReader, Write},
            os::unix::net::UnixListener,
        };
        let root = PathBuf::from(format!("/tmp/lvr-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // A memory with one room rule and no session note, answering every
        // request: a failed open is closed by the client in the background.
        let socket = root.join("m.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .ok();
                let answer = if line.contains("\"kept\"") {
                    json!({"ok":true,"entries":[{"id":1,"at_unix_ms":1,"text":"[quiet] Never speak first."}]})
                } else {
                    json!({"ok":false,"error":"storage"})
                };
                let _ = stream.write_all(format!("{answer}\n").as_bytes());
            }
        });
        // The bus taken with the memory: the room's rules are said with no
        // session at all (#1747), as after a reboot before anyone speaks.
        bus_on(&root, &socket);
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let at_start = facts(None, &[rule(1, "[quiet] Never speak first.")], &[]);
        let mut said_at_start = None;
        for _ in 0..500 {
            said_at_start = bus
                .latest(lamp_msgs::Rules::TOPIC)
                .ok()
                .flatten()
                .and_then(|message| message.parse::<lamp_msgs::Rules>().ok());
            if said_at_start.is_some() {
                break;
            }
            // A hang guard only: the start's thread publishes once.
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(said_at_start, Some(at_start));
        let client = crate::remember::DaysClient::new(socket).unwrap();
        let stalled = STALL.lock().unwrap();
        let before = handled();
        let started = Instant::now();
        let note = client.told_for_session(1, None, true);
        let took = started.elapsed();
        assert!(note.contains("- (1) Never speak first.\n"), "{note}");
        assert!(took < Duration::from_millis(300), "{took:?}");
        // The publisher is still held: nothing it was given is done.
        assert_eq!(handled(), before);
        drop(stalled);
        let fact = facts(
            Some("p-1"),
            &[],
            &[rule(
                1,
                "[quiet_mornings] Do not speak first in the morning.",
            )],
        );
        // Each try waits for the publisher to handle a fact, not for the
        // clock; another test's fact can be the one handled, so a few tries.
        let mut kept = None;
        for _ in 0..20 {
            let seen = handled();
            publish(&fact);
            wait_handled(seen);
            kept = bus
                .latest(lamp_msgs::Rules::TOPIC)
                .ok()
                .flatten()
                .and_then(|message| message.parse::<lamp_msgs::Rules>().ok());
            if kept.as_ref() == Some(&fact) {
                break;
            }
        }
        assert_eq!(kept, Some(fact));
        drop(client);
        // The client's background closes may still be writing beside it.
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn forgetting_says_whether_a_rule_went() {
        let forgot = |removed| {
            answer_for(FORGET_RULE, &json!({"ok":true,"removed":removed}), |_| {
                String::new()
            })
        };
        assert_eq!(forgot(json!(1)).unwrap().0["forgotten"], true);
        assert!(forgot(json!(1)).unwrap().1);
        assert_eq!(forgot(json!(0)).unwrap().0["forgotten"], false);
        // Anything but a count is a malformed acknowledgement.
        for removed in [
            json!(null),
            json!(false),
            json!(true),
            json!("1"),
            json!(-1),
            json!(1.5),
            json!({"kind":"kept","id":2,"at_unix_ms":1}),
        ] {
            assert!(forgot(removed.clone()).is_none(), "{removed}");
        }
        let kept = |id| answer_for(KEEP_RULE, &json!({"ok":true,"id":id}), |_| String::new());
        assert_eq!(kept(json!(1)).unwrap().0["kept_rule"], true);
        for id in [
            json!(0),
            json!(u64::MAX),
            json!(-1),
            json!("1"),
            json!(null),
        ] {
            assert!(kept(id.clone()).is_none(), "{id}");
        }
        assert!(
            answer_for(KEEP_RULE, &json!({"ok":false,"error":"storage"}), |_| {
                String::new()
            })
            .is_none()
        );
    }
}
