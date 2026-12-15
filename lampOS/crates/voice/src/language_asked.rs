//! "Lamp, speak Spanish from now on": a system function the model calls
//! when the person at the lamp asks it to change the language it speaks in
//! from now on. Until now only the app, the cloud or the SDK could
//! (`language.set`), and the lamp answered one turn in the new language, or
//! agreed, and then went on in the old one. The voice (`voice.set`) is not
//! changed here: the app keeps it.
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

/// The function the model calls.
pub const NAME: &str = "change_language";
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

/// The provider worker's flag: the function is declared with it.
pub const FLAG: &str = "--language-asked";

/// [`FLAG`] on a lamp with root's change helper at `socket` (set up, as the
/// app's changes need), nothing on one without: no switch of its own.
pub fn arguments(socket: &Path) -> Vec<String> {
    if socket.exists() {
        vec![FLAG.to_owned()]
    } else {
        Vec::new()
    }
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

pub fn is_tool(name: &str) -> bool {
    name == NAME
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
pub fn answer(args: &Value, heard: bool, onboarding: bool, socket: &Path) -> Value {
    let mut helper = Helper::NotAsked;
    let sent = Path::new(SENT_FILE);
    let now = unix_now();
    let told = answer_with(
        args,
        heard,
        onboarding,
        crate::language::at_start(),
        sends_left(&read_sent(sent), now),
        |line| {
            record_sent(sent, now);
            let reply = crate::tools::reached(socket, line, ANSWER_WITHIN);
            helper = Helper::of(reply.as_ref());
            reply
        },
    );
    eprintln!("{}", journal_line(args, heard, onboarding, helper));
    told
}

/// What became of the helper's exchange, as the journal names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    NotAsked,
    Done,
    Refused,
    AnsweredOddly,
    NoAnswer,
    NotReached,
}

impl Helper {
    /// From [`crate::tools::reached`]'s outcome.
    pub fn of(reply: Option<&Option<Value>>) -> Self {
        match reply {
            None => Self::NotReached,
            Some(None) => Self::NoAnswer,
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
            Self::NoAnswer => "gave no answer in time",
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
        Helper::NoAnswer | Helper::AnsweredOddly => say(NOT_CONFIRMED),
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
/// Told past [`MOST_SENT`] changes in [`SENT_WITHIN`].
pub const TOO_SOON: &str = "Nothing was changed: the language was changed several times just now. Say in a few words that they can change it again in a few minutes, or in the app.";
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
        .map(|c| if c == 'đ' { 'd' } else { c })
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
                Helper::NoAnswer,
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
        assert!(arguments(&socket).is_empty());
        std::fs::write(&socket, "").unwrap();
        assert_eq!(arguments(&socket), [FLAG]);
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
