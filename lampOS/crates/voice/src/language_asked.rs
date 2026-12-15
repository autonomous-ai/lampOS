//! "Lamp, speak Spanish from now on": a system function the model calls
//! when the person at the lamp asks it to change the language it speaks in
//! from now on. Until now only the app, the cloud or the SDK could
//! (`language.set`), and the lamp answered one turn in the new language, or
//! agreed, and then went on in the old one. "Lamp, use Brian's voice" is
//! the second function here, [`VOICE_NAME`], the same way: the app's
//! `voice.set` line, `{"voice": name}`, a name in the lamp's voices.
//!
//! The change goes to the same root helper the app's does, `lamp-setup
//! change` on [`SOCKET`], as the app's own line, `{"language": code}`, and
//! the helper checks it again, writes it with setup's own writers and
//! restarts the voice once it rests. The voice reads the language at start
//! and says its changed line in the new language, as after the app's change.
//!
//! Each change restarts the voice, and `lamp-voice.service` allows 10 starts
//! in 10 minutes. So at most [`MOST_SENT`] changes are sent in
//! [`SENT_WITHIN`], counted in [`SENT_FILE`] since the restart clears the
//! process; past that the person is told to wait or use the app.
//!
//! Anyone heard at the lamp may ask, as for the volume (the Lead's call on
//! #10737). Only for a line heard at the lamp (`heard`), never a typed one
//! or a skill's, and not while onboarding is under way. Never a skill.
use lamp_gemini::Tool;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// The function the model calls for the language.
pub const NAME: &str = "change_language";
/// The function the model calls for the voice.
pub const VOICE_NAME: &str = "change_voice";
/// Root's change helper (`deploy/product/lamp-setup-change.socket`).
pub const SOCKET: &str = "/run/lampos-setup-change/change.sock";
/// How long the helper is waited on: it answers once the file is written,
/// before the voice restarts, after waiting up to its own 8 s for
/// lamp-update's lock (`lamp_setup::change::CLOSE_LOCK_MOST`). Well past
/// that, so a lock freed at the helper's last look is still answered here;
/// a reply lost even so is told as unconfirmed, never as nothing changed.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(15);
/// The changes sent at most in [`SENT_WITHIN`]: each restarts the voice,
/// well under `lamp-voice.service`'s `StartLimitBurst=10` in 600 s.
pub const MOST_SENT: usize = 3;
/// The window [`MOST_SENT`] is counted in, in seconds.
pub const SENT_WITHIN: u64 = 600;
/// When each change was sent, unix seconds, one a line: kept across the
/// restart each change makes.
pub const SENT_FILE: &str = "/var/lib/lampOS/voice/language-asked";

/// The provider worker's flag: the functions are declared with it.
pub const FLAG: &str = "--language-asked";
/// The provider worker's flag for the voice's function, right after
/// [`FLAG`]: only with the chosen voice's switch on
/// (`LAMP_CHOSEN_VOICE=on`), as the app's `voice.set` is, since without it
/// the voice never reads the file a change writes.
pub const VOICE_FLAG: &str = "--voice-asked";

/// [`FLAG`] on a lamp with root's change helper at `socket` (set up, as the
/// app's changes need), and [`VOICE_FLAG`] after it with `chosen_voice`
/// `on`; nothing on a lamp without the helper. No switch of its own.
pub fn arguments(socket: &Path, chosen_voice: Option<&str>) -> Vec<String> {
    if !socket.exists() {
        return Vec::new();
    }
    let mut flags = vec![FLAG.to_owned()];
    if chosen_voice == Some("on") {
        flags.push(VOICE_FLAG.to_owned());
    }
    flags
}

/// The languages the lamp speaks: code, English name, and the names it
/// may be given by, folded ([`folded`]), as setup's `LANGUAGES` takes them.
pub const LANGUAGES: [(&str, &str, &[&str]); 8] = [
    (
        "en",
        "English",
        &["english", "tienganh", "anglais", "ingles", "engelsk"],
    ),
    (
        "vi",
        "Vietnamese",
        &["vietnamese", "tiengviet", "vietnamien", "vietnamita"],
    ),
    (
        "ja",
        "Japanese",
        &["japanese", "nihongo", "tiengnhat", "japonais", "japones"],
    ),
    (
        "zh",
        "Chinese",
        &[
            "chinese",
            "mandarin",
            "zhongwen",
            "tiengtrung",
            "chinois",
            "chino",
        ],
    ),
    (
        "ko",
        "Korean",
        &["korean", "hangugeo", "tienghan", "coreen", "coreano"],
    ),
    (
        "fr",
        "French",
        &["french", "francais", "tiengphap", "frances", "fransk"],
    ),
    (
        "da",
        "Danish",
        &["danish", "dansk", "tiengdanmach", "danois", "danes"],
    ),
    (
        "es",
        "Spanish",
        &[
            "spanish",
            "espanol",
            "castellano",
            "tiengtaybannha",
            "espagnol",
            "spansk",
        ],
    ),
];

/// Either function's name.
pub fn is_tool(name: &str) -> bool {
    name == NAME || name == VOICE_NAME
}

/// The language's function, and the voice's with `voice` (its flag).
pub fn tools(voice: bool) -> Vec<Tool> {
    let mut tools = vec![tool()];
    if voice {
        tools.push(voice_tool());
    }
    tools
}

/// The voice's function: a name in the lamp's voices, as said.
pub fn voice_tool() -> Tool {
    Tool {
        name: VOICE_NAME.into(),
        description: "Call this only when the person at the lamp asks you to use another of your \
                      voices from now on, by name or kind. Never for louder, softer, faster, \
                      whispering or acting a character: that is how you speak, not which voice. Give \
                      the voice's name as they said it. If they ask for a kind of voice (a man's, a \
                      woman's) and name none, call it with that word: it gives you names to offer. \
                      Then say exactly what it gives you as \"say\", and nothing else."
            .into(),
        parameters: Some(json!({
            "type": "object",
            "properties": {
                "voice": {
                    "type": "string",
                    "description": "The voice's name alone, as the person said it (\"Brian\", not \"Brian's voice\")."
                }
            },
            "required": ["voice"]
        })),
        silent: false,
    }
}

pub fn tool() -> Tool {
    Tool {
        name: NAME.into(),
        description:
            "Call this only when the person at the lamp asks you to speak another language \
                      from now on. Never to say a word or a line in another language, and never \
                      when they only mention a language: just answer. Then say exactly what it \
                      gives you as \"say\", and nothing else."
                .into(),
        parameters: Some(json!({
            "type": "object",
            "properties": {
                "language": {
                    "type": "string",
                    "enum": LANGUAGES.iter().map(|(code, _, _)| *code).collect::<Vec<_>>(),
                    "description": "The language to speak from now on: en English, vi Vietnamese, ja Japanese, zh Chinese, ko Korean, fr French, da Danish, es Spanish."
                }
            },
            "required": ["language"]
        })),
        silent: false,
    }
}

/// What the model is told of `call`'s arguments, `heard` whether its line
/// was spoken at the lamp, `onboarding` whether onboarding is under way.
/// Asks the helper on `socket`, counting sends in [`SENT_FILE`].
pub fn answer(name: &str, args: &Value, heard: bool, onboarding: bool, socket: &Path) -> Value {
    let mut helper = Helper::NotAsked;
    let sent = Path::new(SENT_FILE);
    let now = unix_now();
    let left = sends_left(&read_sent(sent), now);
    let ask = |line: &Value| {
        record_sent(sent, now);
        let reply = crate::tools::reached(socket, line, ANSWER_WITHIN);
        helper = Helper::of(reply.as_ref());
        reply
    };
    let (told, line) = if name == VOICE_NAME {
        let now = crate::chosen_voice::voice(|key| std::env::var_os(key)).unwrap_or_else(|| {
            crate::language::at_start()
                .map_or(
                    lamp_msgs::chosen_voice::ELEVENLABS_VOICES[0].0,
                    |language| language.voice(),
                )
                .to_owned()
        });
        let told = voice_answer_with(args, heard, onboarding, &now, left, ask);
        (told, voice_journal_line(args, heard, onboarding, helper))
    } else {
        let told = answer_with(
            args,
            heard,
            onboarding,
            crate::language::at_start(),
            left,
            ask,
        );
        (told, journal_line(args, heard, onboarding, helper))
    };
    eprintln!("{line}");
    told
}

/// The journal's line for a voice call: the lamp's own voice name when the
/// asked one is in its voices (a catalogue name, never a person's), else
/// `other`, and fixed labels.
pub fn voice_journal_line(args: &Value, heard: bool, onboarding: bool, helper: Helper) -> String {
    let asked = args
        .get("voice")
        .and_then(Value::as_str)
        .and_then(known_voice)
        .unwrap_or("other");
    format!(
        "lamp-voice: {VOICE_NAME} asked {asked} heard={heard} onboarding={onboarding}: the change helper {}",
        helper.label()
    )
}

/// The voice's answer, as [`answer_with`] is the language's.
pub fn voice_answer_with(
    args: &Value,
    heard: bool,
    onboarding: bool,
    now: &str,
    left: usize,
    ask: impl FnOnce(&Value) -> Option<Option<Value>>,
) -> Value {
    if !heard {
        return say(VOICE_NOT_HEARD);
    }
    if onboarding {
        return say(crate::sleep_asked::NOT_NOW);
    }
    let Some(asked) = args
        .get("voice")
        .and_then(Value::as_str)
        .filter(|asked| !asked.trim().is_empty())
    else {
        return say(VOICE_ASK_WHICH);
    };
    let Some(name) = known_voice(asked) else {
        return say(&format!("{NO_SUCH_VOICE} {}", voice_names()));
    };
    if folded(now) == folded(name) {
        return say(&format!(
            "Nothing was changed. Say in a few words that you already speak in the voice {name}."
        ));
    }
    if left == 0 {
        return say(TOO_SOON);
    }
    match Helper::of(ask(&json!({ "voice": name })).as_ref()) {
        Helper::Done => say(&format!(
            "Done. Say only one short line, in the language you speak now, that you are switching to the voice {name} now. Nothing else."
        )),
        Helper::Refused => say(NOT_SAVED),
        Helper::MissingHelperReply | Helper::AnsweredOddly => say(NOT_CONFIRMED),
        Helper::NotReached | Helper::NotAsked => say(NOT_REACHED),
    }
}

/// Told for a typed line or a skill's voice call.
pub const VOICE_NOT_HEARD: &str = "Say in a few words that your voice is changed by asking you out loud at the lamp, or in the app.";
/// Told with no voice given.
pub const VOICE_ASK_WHICH: &str = "Nothing was changed. Ask in a few words which voice they want.";
/// Told for a name not in the lamp's voices: the names to offer.
pub const NO_SUCH_VOICE: &str = "Nothing was changed: there is no voice by that name. Say in a few words that you have no voice by that name, and offer two or three of these by name:";

fn voice_names() -> String {
    lamp_msgs::chosen_voice::ELEVENLABS_VOICES
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The lamp's voice named `asked`, matched without case or accents, as the
/// person said it, or none.
fn known_voice(asked: &str) -> Option<&'static str> {
    // "Brian's", as a model may keep it from "use Brian's voice".
    let trimmed = asked.trim();
    let asked = folded(
        trimmed
            .strip_suffix("'s")
            .or_else(|| trimmed.strip_suffix("’s"))
            .unwrap_or(trimmed),
    );
    if asked.is_empty() {
        return None;
    }
    lamp_msgs::chosen_voice::ELEVENLABS_VOICES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| folded(name) == asked)
        .filter(|name| lamp_msgs::chosen_voice::fit_voice(name).is_ok())
}

/// What became of the helper's exchange, as the journal names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    NotAsked,
    Done,
    Refused,
    AnsweredOddly,
    /// The change was sent. Tell the person that its outcome is unconfirmed.
    MissingHelperReply,
    NotReached,
}

impl Helper {
    /// From [`crate::tools::reached`]'s outcome.
    pub fn of(reply: Option<&Option<Value>>) -> Self {
        match reply {
            None => Self::NotReached,
            Some(None) => Self::MissingHelperReply,
            Some(Some(reply)) if reply.get("done").is_some() => Self::Done,
            Some(Some(reply)) if reply.get("refused").is_some() => Self::Refused,
            Some(Some(_)) => Self::AnsweredOddly,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::NotAsked => "not asked",
            Self::Done => "done",
            Self::Refused => "refused",
            Self::AnsweredOddly => "answered oddly",
            Self::MissingHelperReply => "gave no answer in time",
            Self::NotReached => "not reached",
        }
    }
}

/// The journal's line for a call: the language's code when it is one the
/// lamp speaks, else `other`, and fixed labels; never another value the
/// model passed.
pub fn journal_line(args: &Value, heard: bool, onboarding: bool, helper: Helper) -> String {
    let asked = args
        .get("language")
        .and_then(Value::as_str)
        .and_then(code_of)
        .unwrap_or("other");
    format!(
        "lamp-voice: {NAME} asked {asked} heard={heard} onboarding={onboarding}: the change helper {}",
        helper.label()
    )
}

/// [`answer`] with the language spoken now, the sends left in the window
/// and the helper's exchange given.
pub fn answer_with(
    args: &Value,
    heard: bool,
    onboarding: bool,
    now: Option<crate::language::Language>,
    left: usize,
    ask: impl FnOnce(&Value) -> Option<Option<Value>>,
) -> Value {
    if !heard {
        return say(NOT_HEARD);
    }
    if onboarding {
        return say(crate::sleep_asked::NOT_NOW);
    }
    let Some(asked) = args.get("language").and_then(Value::as_str) else {
        return say(ASK_WHICH);
    };
    let Some(code) = code_of(asked) else {
        return say(&format!("{NO_SUCH_LANGUAGE} {}", spoken_languages()));
    };
    let name = english_name(code);
    if now.map_or("en", crate::language::Language::code) == code {
        return say(&format!(
            "Say in a few words that you already speak {name}."
        ));
    }
    if left == 0 {
        return say(TOO_SOON);
    }
    match Helper::of(ask(&json!({ "language": code })).as_ref()) {
        Helper::Done => say(&format!(
            "Done. Say only one short line, in the language you speak now, that you are switching to {name} now. Nothing else."
        )),
        Helper::Refused => say(NOT_SAVED),
        // Connected and asked, with no answer read: the helper may have
        // written it and will restart the voice, so never "nothing changed".
        Helper::MissingHelperReply | Helper::AnsweredOddly => say(NOT_CONFIRMED),
        Helper::NotReached | Helper::NotAsked => say(NOT_REACHED),
    }
}

/// Told for a typed line or a skill's call.
pub const NOT_HEARD: &str = "Say in a few words that your language is changed by asking you out loud at the lamp, or in the app.";
/// Told for a language the lamp does not speak.
pub const NO_SUCH_LANGUAGE: &str =
    "Nothing was changed: you do not speak that language yet. Say in a few words which you speak:";
/// Told with no language given.
pub const ASK_WHICH: &str = "Nothing was changed. Ask in a few words which language they want.";
/// Told past [`MOST_SENT`] changes in [`SENT_WITHIN`], language and voice
/// counted together: each restarts the voice.
pub const TOO_SOON: &str = "Nothing was changed: the language or the voice was changed several times just now. Say in a few words that they can change it again in a few minutes, or in the app.";
/// Told when the helper refused.
pub const NOT_SAVED: &str = "Nothing was changed. Say in a few words that you could not change it just now, and to try again in a minute.";
/// Told when the helper was asked and its answer was not read.
pub const NOT_CONFIRMED: &str = "You do not know yet whether it changed. Say in a few words that you are not sure it went through, and that if nothing changes in a minute they can ask again or change it in the app.";
/// Told when the helper could not be reached: nothing was sent.
pub const NOT_REACHED: &str = "Nothing was changed. Say in a few words that you cannot change it right now, and that it can be changed in the app.";

fn say(text: &str) -> Value {
    json!({ "say": text })
}

fn spoken_languages() -> String {
    LANGUAGES
        .iter()
        .map(|(_, name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn english_name(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(known, _, _)| *known == code)
        .map_or("English", |(_, name, _)| *name)
}

/// `text` without case, accents or anything but letters and digits:
/// decomposed (NFD), its combining marks dropped; "đ" reads "d".
fn folded(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    use unicode_normalization::char::is_combining_mark;
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .flat_map(|c| match c {
            'đ' => vec!['d'],
            'ø' => vec!['o'],
            'æ' => vec!['a', 'e'],
            other => vec![other],
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The code of the language `asked` names: a code in any case, with a
/// region after it ("es-ES", "zh_CN"), or one of its names, folded; none
/// for a language the lamp does not speak.
pub fn code_of(asked: &str) -> Option<&'static str> {
    let trimmed = asked.trim();
    let base = trimmed
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let whole = folded(trimmed);
    LANGUAGES
        .iter()
        .find(|(code, _, names)| *code == base || names.contains(&whole.as_str()))
        .map(|(code, _, _)| *code)
}

/// How many changes may still be sent at `now`, given the times in `sent`.
pub fn sends_left(sent: &[u64], now: u64) -> usize {
    let recent = sent
        .iter()
        .filter(|at| now.saturating_sub(**at) < SENT_WITHIN && **at <= now)
        .count();
    MOST_SENT.saturating_sub(recent)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The send times kept in `path`: none when it is missing or unreadable.
pub fn read_sent(path: &Path) -> Vec<u64> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

/// Keep `now` in `path` with the times still in the window, before the
/// helper is asked, so a restart it makes cannot lose it.
pub fn record_sent(path: &Path, now: u64) {
    let mut kept: Vec<u64> = read_sent(path)
        .into_iter()
        .filter(|at| now.saturating_sub(*at) < SENT_WITHIN && *at <= now)
        .collect();
    kept.push(now);
    let text: String = kept.iter().map(|at| format!("{at}\n")).collect();
    if let Err(error) = std::fs::write(path, text) {
        eprintln!(
            "lamp-voice: {NAME}: the send times were not kept: {}",
            error.kind()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;
    use std::cell::RefCell;

    fn said(value: &Value) -> &str {
        value["say"].as_str().unwrap()
    }

    fn never(_: &Value) -> Option<Option<Value>> {
        panic!("asked the helper")
    }

    #[test]
    fn a_language_asked_at_the_lamp_goes_to_the_helper_as_the_apps_does() {
        let sent = RefCell::new(None);
        let told = answer_with(&json!({"language": "es"}), true, false, None, 3, |line| {
            *sent.borrow_mut() = Some(line.clone());
            Some(Some(json!({"done": {"language": "es"}})))
        });
        assert_eq!(sent.into_inner(), Some(json!({"language": "es"})));
        assert!(said(&told).starts_with("Done."), "{told}");
        assert!(said(&told).contains("switching to Spanish"));
    }

    /// Leo's P3 3 on #10737: a code in any case, with a region, or a name.
    #[test]
    fn a_code_in_any_case_with_a_region_or_a_name_is_the_lamps_code() {
        for (asked, code) in [
            ("es", "es"),
            ("ES", "es"),
            ("es-ES", "es"),
            ("es_MX", "es"),
            ("zh-CN", "zh"),
            ("Spanish", "es"),
            ("Español", "es"),
            ("tiếng Việt", "vi"),
            ("Français", "fr"),
            ("dansk", "da"),
            (" Japanese ", "ja"),
        ] {
            assert_eq!(code_of(asked), Some(code), "{asked}");
            let sent = RefCell::new(None);
            answer_with(&json!({"language": asked}), true, false, None, 3, |line| {
                *sent.borrow_mut() = Some(line.clone());
                Some(Some(json!({"done": {}})))
            });
            assert_eq!(
                sent.into_inner(),
                Some(json!({"language": code})),
                "{asked}"
            );
        }
        for asked in ["de", "German", "", "e", "spa"] {
            assert_eq!(code_of(asked), None, "{asked}");
        }
    }

    #[test]
    fn nothing_goes_to_the_helper_unless_heard_known_new_and_within_the_bound() {
        let lang = json!({"language": "fr"});
        assert_eq!(
            said(&answer_with(&lang, false, false, None, 3, never)),
            NOT_HEARD
        );
        assert_eq!(
            said(&answer_with(&lang, true, true, None, 3, never)),
            crate::sleep_asked::NOT_NOW
        );
        let same = answer_with(&lang, true, false, Some(Language::French), 3, never);
        assert!(said(&same).contains("already speak French"), "{same}");
        let english = answer_with(&json!({"language": "en"}), true, false, None, 3, never);
        assert!(
            said(&english).contains("already speak English"),
            "{english}"
        );
        let unknown = answer_with(&json!({"language": "de"}), true, false, None, 3, never);
        assert!(said(&unknown).starts_with(NO_SUCH_LANGUAGE), "{unknown}");
        assert!(said(&unknown).contains("Spanish"));
        assert_eq!(
            said(&answer_with(&json!({}), true, false, None, 3, never)),
            ASK_WHICH
        );
        // A voice alone is not this function's: nothing is sent.
        let voice = json!({"voice": "Adam"});
        assert_eq!(
            said(&answer_with(&voice, true, false, None, 3, never)),
            ASK_WHICH
        );
        assert_eq!(
            said(&answer_with(&lang, true, false, None, 0, never)),
            TOO_SOON
        );
    }

    #[test]
    fn a_refusal_or_no_helper_is_never_told_as_done() {
        let lang = json!({"language": "ja"});
        let refused = answer_with(&lang, true, false, None, 3, |_| {
            Some(Some(json!({"refused": "still applying"})))
        });
        assert_eq!(said(&refused), NOT_SAVED);
        // No socket: nothing was sent, so nothing changed.
        assert_eq!(
            said(&answer_with(&lang, true, false, None, 3, |_| None)),
            NOT_REACHED
        );
        // Sent, and the answer not read in time (a lock freed late, a reply
        // lost): it may have been written, so it is unconfirmed.
        let late = answer_with(&lang, true, false, None, 3, |_| Some(None));
        assert_eq!(said(&late), NOT_CONFIRMED);
        assert!(!said(&late).starts_with("Nothing was changed"));
        let odd = answer_with(&lang, true, false, None, 3, |_| {
            Some(Some(json!({"other": 1})))
        });
        assert_eq!(said(&odd), NOT_CONFIRMED);
    }

    /// Leo's P2 2 on #10737: at most three changes in ten minutes, kept in
    /// a file across the restart each one makes, far under the unit's 10
    /// starts in 600 s.
    #[test]
    fn at_most_three_changes_in_ten_minutes_kept_across_a_restart() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        let burst: usize = unit
            .lines()
            .find_map(|line| line.strip_prefix("StartLimitBurst="))
            .and_then(|value| value.trim().parse().ok())
            .expect("lamp-voice's StartLimitBurst");
        let interval: u64 = unit
            .lines()
            .find_map(|line| line.strip_prefix("StartLimitIntervalSec="))
            .and_then(|value| value.trim().parse().ok())
            .expect("lamp-voice's StartLimitIntervalSec");
        assert!(MOST_SENT * 2 < burst, "{burst}");
        assert!(SENT_WITHIN >= interval, "{interval}");

        let dir = std::env::temp_dir().join(format!("language-sent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("language-asked");
        assert!(read_sent(&file).is_empty());
        assert_eq!(sends_left(&read_sent(&file), 10_000), 3);
        for at in [10_000, 10_100, 10_200] {
            record_sent(&file, at);
        }
        // Read again as the restarted voice would.
        assert_eq!(read_sent(&file), [10_000, 10_100, 10_200]);
        assert_eq!(sends_left(&read_sent(&file), 10_300), 0);
        assert_eq!(sends_left(&read_sent(&file), 10_000 + SENT_WITHIN), 1);
        assert_eq!(sends_left(&read_sent(&file), 10_200 + SENT_WITHIN), 3);
        // A clock set back counts nothing from the future.
        assert_eq!(sends_left(&read_sent(&file), 5_000), 3);
        // Old times are dropped as a new one is kept.
        record_sent(&file, 10_200 + SENT_WITHIN);
        assert_eq!(read_sent(&file), [10_200 + SENT_WITHIN]);
        std::fs::write(&file, "x\n12\n").unwrap();
        assert_eq!(read_sent(&file), [12]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The wait is well past the helper's own lock wait, so a lock freed at
    /// its last look is still answered (Reviewer 3's P2 on #10737).
    #[test]
    fn the_helper_is_waited_on_past_its_own_lock_wait() {
        let setup = include_str!("../../setup/src/change.rs");
        let most: u64 = setup
            .lines()
            .find_map(|line| {
                line.strip_prefix("pub const CLOSE_LOCK_MOST: Duration = Duration::from_secs(")
            })
            .and_then(|rest| rest.strip_suffix(");"))
            .and_then(|secs| secs.parse().ok())
            .expect("setup's CLOSE_LOCK_MOST");
        assert!(ANSWER_WITHIN >= Duration::from_secs(most + 5), "{most}");
    }

    /// The journal names the lamp's code or `other` and fixed labels, never
    /// what the model passed (Reviewer 3's P1 on #10737).
    #[test]
    fn the_journal_never_holds_a_value_the_model_passed() {
        const SENTINEL: &str = "Zyxwvut Sentinelname";
        for (args, asked) in [
            (json!({"language": SENTINEL}), "asked other"),
            (json!({"voice": SENTINEL}), "asked other"),
            (
                json!({"language": "Español", "voice": SENTINEL}),
                "asked es",
            ),
            (json!({}), "asked other"),
        ] {
            for helper in [
                Helper::NotAsked,
                Helper::Done,
                Helper::Refused,
                Helper::MissingHelperReply,
            ] {
                for (heard, onboarding) in [(true, false), (false, false), (true, true)] {
                    let line = journal_line(&args, heard, onboarding, helper);
                    assert!(!line.contains("Zyxwvut"), "{line}");
                    assert!(!line.contains("Sentinelname"), "{line}");
                    assert!(!line.contains("Español"), "{line}");
                    assert!(line.contains(asked), "{line}");
                }
            }
        }
    }

    #[test]
    fn declared_and_routed_only_on_a_lamp_with_the_change_helper() {
        let dir = std::env::temp_dir().join(format!("language-asked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("change.sock");
        assert!(arguments(&socket, None).is_empty());
        std::fs::write(&socket, "").unwrap();
        assert_eq!(arguments(&socket, None), [FLAG]);
        std::fs::remove_dir_all(&dir).unwrap();
        let flags = vec![FLAG.to_owned()];
        let (on, rest) = crate::tools::take(&flags).unwrap();
        assert!(on.language_asked && rest.is_empty());
        let names = |settings: &crate::tools::Settings| {
            crate::tools::declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        assert!(names(&on).iter().any(|name| name == NAME));
        assert_eq!(
            crate::tools::route(&on, NAME),
            crate::tools::Route::Language
        );
        let off = crate::tools::Settings::default();
        assert!(!names(&off).iter().any(|name| name == NAME));
        assert_eq!(crate::tools::route(&off, NAME), crate::tools::Route::Nobody);
    }

    #[test]
    fn a_voice_asked_by_name_goes_to_the_helper_by_its_own_name() {
        for (asked, name) in [
            ("adam", "Adam"),
            ("Brian", "Brian"),
            ("Agustin", "Agustín"),
            ("juan carlos", "Juan Carlos"),
            ("Huyền", "Huyen"),
            ("Ngân", "Ngan"),
            ("Brian's", "Brian"),
            ("Rachel’s", "Rachel"),
        ] {
            let sent = RefCell::new(None);
            let told =
                voice_answer_with(&json!({"voice": asked}), true, false, "Kimmy", 3, |line| {
                    *sent.borrow_mut() = Some(line.clone());
                    Some(Some(json!({"done": {}})))
                });
            assert_eq!(sent.into_inner(), Some(json!({"voice": name})), "{asked}");
            assert!(said(&told).contains(name), "{told}");
        }
    }

    /// Reviewer 3's ask on #10737, kept: either form of an accent.
    #[test]
    fn voice_names_match_without_accents_in_either_form() {
        use unicode_normalization::UnicodeNormalization;
        for (asked, name) in [("Huyền", "Huyen"), ("Ngân", "Ngan"), ("Agustín", "Agustín")] {
            let decomposed: String = asked.nfd().collect();
            let composed: String = asked.nfc().collect();
            assert_eq!(known_voice(&decomposed), Some(name), "{asked} decomposed");
            assert_eq!(known_voice(&composed), Some(name), "{asked} composed");
        }
        assert_eq!(folded("Søren Børge"), "sorenborge");
        assert_eq!(known_voice("Brian said hi"), None);
        assert_eq!(known_voice("'s"), None);
    }

    /// The same voice again sends nothing and spends no change.
    #[test]
    fn the_voice_in_use_again_sends_nothing() {
        let told = voice_answer_with(&json!({"voice": "brian's"}), true, false, "Brian", 3, never);
        assert!(
            said(&told).contains("already speak in the voice Brian"),
            "{told}"
        );
    }

    #[test]
    fn a_voice_is_sent_only_heard_known_and_within_the_shared_bound() {
        let adam = json!({"voice": "Adam"});
        assert_eq!(
            said(&voice_answer_with(&adam, false, false, "Rachel", 3, never)),
            VOICE_NOT_HEARD
        );
        assert_eq!(
            said(&voice_answer_with(&adam, true, true, "Rachel", 3, never)),
            crate::sleep_asked::NOT_NOW
        );
        assert_eq!(
            said(&voice_answer_with(&adam, true, false, "Rachel", 0, never)),
            TOO_SOON
        );
        for kind in ["a man's voice", "nam", "Gandalf", ""] {
            let told = voice_answer_with(&json!({"voice": kind}), true, false, "Rachel", 3, never);
            if kind.is_empty() {
                assert_eq!(said(&told), VOICE_ASK_WHICH);
            } else {
                assert!(said(&told).starts_with(NO_SUCH_VOICE), "{kind}: {told}");
                assert!(said(&told).contains("Brian") && said(&told).contains("Rachel"));
            }
        }
        assert_eq!(
            said(&voice_answer_with(
                &json!({}),
                true,
                false,
                "Rachel",
                3,
                never
            )),
            VOICE_ASK_WHICH
        );
        let late = voice_answer_with(&adam, true, false, "Rachel", 3, |_| Some(None));
        assert_eq!(said(&late), NOT_CONFIRMED);
        let refused = voice_answer_with(&adam, true, false, "Rachel", 3, |_| {
            Some(Some(json!({"refused": "x"})))
        });
        assert_eq!(said(&refused), NOT_SAVED);
    }

    /// A voice call's journal names a catalogue voice or `other`, never what
    /// the person said.
    #[test]
    fn the_voice_journal_never_holds_a_name_said() {
        for helper in [Helper::NotAsked, Helper::Done, Helper::Refused] {
            let line = voice_journal_line(
                &json!({"voice": "Zyxwvut Sentinelname"}),
                true,
                false,
                helper,
            );
            assert!(
                !line.contains("Zyxwvut") && line.contains("asked other"),
                "{line}"
            );
            let known = voice_journal_line(&json!({"voice": "huyền"}), true, false, helper);
            assert!(
                known.contains("asked Huyen") && !known.contains("huyền"),
                "{known}"
            );
        }
    }

    /// Leo's P2 1 on #10737: the voice's function only with the chosen
    /// voice's switch on, as the app's `voice.set`; the language's always
    /// with the helper.
    #[test]
    fn the_voice_function_only_with_the_chosen_voice_switch() {
        let dir = std::env::temp_dir().join(format!("voice-asked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("change.sock");
        assert!(arguments(&socket, Some("on")).is_empty());
        std::fs::write(&socket, "").unwrap();
        assert_eq!(arguments(&socket, Some("on")), [FLAG, VOICE_FLAG]);
        for off in [None, Some("off"), Some("ON"), Some("")] {
            assert_eq!(arguments(&socket, off), [FLAG], "{off:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        let names = |flags: &[&str]| {
            let flags: Vec<String> = flags.iter().map(|flag| (*flag).to_owned()).collect();
            let (settings, rest) = crate::tools::take(&flags).unwrap();
            assert!(rest.is_empty());
            let names: Vec<String> = crate::tools::declared(&settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect();
            (settings, names)
        };
        let (both, declared) = names(&[FLAG, VOICE_FLAG]);
        assert!(declared.iter().any(|name| name == NAME));
        assert!(declared.iter().any(|name| name == VOICE_NAME));
        assert_eq!(
            crate::tools::route(&both, VOICE_NAME),
            crate::tools::Route::Language
        );
        let (language, declared) = names(&[FLAG]);
        assert!(declared.iter().any(|name| name == NAME));
        assert!(!declared.iter().any(|name| name == VOICE_NAME));
        assert_eq!(
            crate::tools::route(&language, NAME),
            crate::tools::Route::Language
        );
        assert_eq!(
            crate::tools::route(&language, VOICE_NAME),
            crate::tools::Route::Nobody
        );
        let off = crate::tools::Settings::default();
        assert_eq!(
            crate::tools::route(&off, VOICE_NAME),
            crate::tools::Route::Nobody
        );
        let voice = voice_tool();
        assert!(
            voice.parameters.unwrap()["properties"]
                .get("language")
                .is_none()
        );
    }

    #[test]
    fn the_function_offers_the_eight_languages_setup_takes() {
        let tool = tool();
        let parameters = tool.parameters.unwrap();
        let codes = parameters["properties"]["language"]["enum"].clone();
        assert_eq!(
            codes,
            json!(["en", "vi", "ja", "zh", "ko", "fr", "da", "es"])
        );
        assert!(parameters["properties"].get("voice").is_none());
        for (code, _, names) in LANGUAGES {
            if code != "en" {
                assert!(Language::parse(code).unwrap().is_some(), "{code}");
            }
            for name in names {
                assert_eq!(folded(name), *name, "{name} is kept folded");
            }
        }
        assert!(
            tool.description
                .contains("Never to say a word or a line in another language")
        );
    }
}
