//! "Lamp, speak Spanish from now on" and "Lamp, use Adam's voice": a system
//! function the model calls when the person at the lamp asks it to change
//! the language it speaks in, or its voice, from now on. Until now only the
//! app, the cloud or the SDK could (`language.set`, `voice.set`), and the
//! lamp answered one turn in the new language, or agreed, and then went on
//! in the old one.
//!
//! The change goes to the same root helper the app's does, `lamp-setup
//! change` on [`SOCKET`], one line (`{"language": code}` or `{"voice":
//! name}`), and the helper checks it again, writes it with setup's own
//! writers and restarts the voice once it rests. The voice reads both files
//! at start, and says the language's changed line in the new language as it
//! does after the app's change. One change a call: the helper holds the
//! update lock until the voice has restarted, so a second would wait on the
//! very voice that asked for it.
//!
//! Only for a line heard at the lamp (`heard`), never a typed one or a
//! skill's, and not while onboarding is under way. Never a skill.
use lamp_gemini::Tool;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// The function the model calls.
pub const NAME: &str = "change_language_or_voice";
/// Root's change helper (`deploy/product/lamp-setup-change.socket`).
pub const SOCKET: &str = "/run/lampos-setup-change/change.sock";
/// How long the helper is waited on: it answers once the file is written,
/// before the voice restarts, after waiting up to its own 8 s for
/// lamp-update's lock (`lamp_setup::change::CLOSE_LOCK_MOST`). Well past
/// that, so a lock freed at the helper's last look is still answered here;
/// a reply lost even so is told as unconfirmed, never as nothing changed.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(15);

/// The languages the lamp speaks, by code and English name, as setup's
/// `LANGUAGES` takes them.
pub const LANGUAGES: [(&str, &str); 8] = [
    ("en", "English"),
    ("vi", "Vietnamese"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ko", "Korean"),
    ("fr", "French"),
    ("da", "Danish"),
    ("es", "Spanish"),
];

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

pub fn is_tool(name: &str) -> bool {
    name == NAME
}

pub fn tool() -> Tool {
    Tool {
        name: NAME.into(),
        description:
            "Call this only when the person at the lamp asks you to speak another language \
                      from now on, or to change your voice from now on. Never to say a word or a \
                      line in another language: just say it. Give `language` or `voice`, one of \
                      them. Then say exactly what it gives you as \"say\", and nothing else."
                .into(),
        parameters: Some(json!({
            "type": "object",
            "properties": {
                "language": {
                    "type": "string",
                    "enum": LANGUAGES.iter().map(|(code, _)| *code).collect::<Vec<_>>(),
                    "description": "The language to speak from now on: en English, vi Vietnamese, ja Japanese, zh Chinese, ko Korean, fr French, da Danish, es Spanish."
                },
                "voice": {
                    "type": "string",
                    "description": "The voice's name, as the person said it. Leave it out to keep the voice."
                }
            }
        })),
        silent: false,
    }
}

/// What the model is told of `call`'s arguments, `heard` whether its line
/// was spoken at the lamp, `onboarding` whether onboarding is under way,
/// `now` the language spoken now. Asks the helper on `socket`.
pub fn answer(args: &Value, heard: bool, onboarding: bool, socket: &Path) -> Value {
    let mut helper = Helper::NotAsked;
    let told = answer_with(
        args,
        heard,
        onboarding,
        crate::language::at_start(),
        |line| {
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

/// The journal's line for a call: which kind of setting was asked and fixed
/// labels only, never a value the model passed (a voice's name is as the
/// person said it, and may be anyone's).
pub fn journal_line(args: &Value, heard: bool, onboarding: bool, helper: Helper) -> String {
    let given = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
    };
    let kind = match (given("language"), given("voice")) {
        (true, _) => "language",
        (false, true) => "voice",
        (false, false) => "none",
    };
    format!(
        "lamp-voice: {NAME} asked kind={kind} heard={heard} onboarding={onboarding}: the change helper {}",
        helper.label()
    )
}

/// [`answer`] with the language spoken now and the helper's exchange given.
pub fn answer_with(
    args: &Value,
    heard: bool,
    onboarding: bool,
    now: Option<crate::language::Language>,
    ask: impl FnOnce(&Value) -> Option<Option<Value>>,
) -> Value {
    if !heard {
        return say(NOT_HEARD);
    }
    if onboarding {
        return say(crate::sleep_asked::NOT_NOW);
    }
    let language = args
        .get("language")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|code| !code.is_empty());
    let voice = args
        .get("voice")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let (line, done) = match (language, voice) {
        (Some(code), _) => {
            let Some((code, name)) = LANGUAGES.iter().find(|(known, _)| *known == code) else {
                return say(&format!("{NO_SUCH_LANGUAGE} {}", spoken_languages()));
            };
            let current = now.map_or("en", crate::language::Language::code);
            if current == *code {
                return say(&format!(
                    "Say in a few words that you already speak {name}."
                ));
            }
            (
                json!({ "language": code }),
                format!(
                    "Done. Say only one short line, in the language you speak now, that you are switching to {name} now. Nothing else."
                ),
            )
        }
        (None, Some(asked)) => {
            let Some(name) = known_voice(asked) else {
                return say(&format!("{NO_SUCH_VOICE} {}", voice_names()));
            };
            (
                json!({ "voice": name }),
                format!(
                    "Done. Say only one short line, in the language you speak now, that you are switching to the voice {name} now. Nothing else."
                ),
            )
        }
        (None, None) => return say(ASK_WHICH),
    };
    match Helper::of(ask(&line).as_ref()) {
        Helper::Done => say(&done),
        Helper::Refused => say(NOT_SAVED),
        // Connected and asked, with no answer read: the helper may have
        // written it and will restart the voice, so never "nothing changed".
        Helper::NoAnswer | Helper::AnsweredOddly => say(NOT_CONFIRMED),
        Helper::NotReached | Helper::NotAsked => say(NOT_REACHED),
    }
}

/// Told for a typed line or a skill's call.
pub const NOT_HEARD: &str = "Say in a few words that your language and your voice are changed by asking you out loud at the lamp, or in the app.";
/// Told for a code not in [`LANGUAGES`].
pub const NO_SUCH_LANGUAGE: &str =
    "Nothing was changed: you do not speak that language yet. Say in a few words which you speak:";
/// Told for a name not in the lamp's voices.
pub const NO_SUCH_VOICE: &str = "Nothing was changed: there is no voice by that name. Say in a few words that you have no voice by that name, and name two or three of these:";
/// Told with neither given.
pub const ASK_WHICH: &str =
    "Nothing was changed. Ask in a few words which language or which voice they want.";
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
        .map(|(_, name)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn voice_names() -> String {
    lamp_msgs::chosen_voice::ELEVENLABS_VOICES
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `text` without case, accents or anything but letters and digits:
/// decomposed (NFD), its combining marks dropped, so a precomposed and a
/// decomposed "Huyền" both read "huyen"; "đ" reads "d".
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

/// The lamp's voice named `asked`, matched without case or accents, as the
/// person said it, or none.
fn known_voice(asked: &str) -> Option<&'static str> {
    let asked = folded(asked);
    lamp_msgs::chosen_voice::ELEVENLABS_VOICES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| folded(name) == asked)
        .filter(|name| lamp_msgs::chosen_voice::fit_voice(name).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;
    use std::cell::RefCell;

    fn said(value: &Value) -> &str {
        value["say"].as_str().unwrap()
    }

    #[test]
    fn a_language_asked_at_the_lamp_goes_to_the_helper_as_the_apps_does() {
        let sent = RefCell::new(None);
        let told = answer_with(&json!({"language": "es"}), true, false, None, |line| {
            *sent.borrow_mut() = Some(line.clone());
            Some(Some(json!({"done": {"language": "es"}})))
        });
        assert_eq!(sent.into_inner(), Some(json!({"language": "es"})));
        assert!(said(&told).starts_with("Done."), "{told}");
        assert!(said(&told).contains("switching to Spanish"));
    }

    #[test]
    fn a_voice_asked_by_name_goes_to_the_helper_by_its_own_name() {
        for (asked, name) in [
            ("adam", "Adam"),
            ("Agustin", "Agustín"),
            ("juan carlos", "Juan Carlos"),
        ] {
            let sent = RefCell::new(None);
            let told = answer_with(&json!({"voice": asked}), true, false, None, |line| {
                *sent.borrow_mut() = Some(line.clone());
                Some(Some(json!({"done": {"voice": name}})))
            });
            assert_eq!(sent.into_inner(), Some(json!({"voice": name})), "{asked}");
            assert!(said(&told).contains(name), "{told}");
        }
    }

    #[test]
    fn nothing_goes_to_the_helper_unless_heard_known_and_new() {
        let never = |_: &Value| -> Option<Option<Value>> { panic!("asked the helper") };
        let lang = json!({"language": "fr"});
        assert_eq!(
            said(&answer_with(&lang, false, false, None, never)),
            NOT_HEARD
        );
        assert_eq!(
            said(&answer_with(&lang, true, true, None, never)),
            crate::sleep_asked::NOT_NOW
        );
        let same = answer_with(&lang, true, false, Some(Language::French), never);
        assert!(said(&same).contains("already speak French"), "{same}");
        let english = answer_with(&json!({"language": "en"}), true, false, None, never);
        assert!(
            said(&english).contains("already speak English"),
            "{english}"
        );
        let unknown = answer_with(&json!({"language": "de"}), true, false, None, never);
        assert!(said(&unknown).starts_with(NO_SUCH_LANGUAGE), "{unknown}");
        assert!(said(&unknown).contains("Spanish"));
        let nobody = answer_with(&json!({"voice": "Gandalf"}), true, false, None, never);
        assert!(said(&nobody).starts_with(NO_SUCH_VOICE), "{nobody}");
        assert!(said(&nobody).contains("Rachel"));
        assert_eq!(
            said(&answer_with(&json!({}), true, false, None, never)),
            ASK_WHICH
        );
    }

    #[test]
    fn a_refusal_or_no_helper_is_never_told_as_done() {
        let lang = json!({"language": "ja"});
        let refused = answer_with(&lang, true, false, None, |_| {
            Some(Some(json!({"refused": "still applying"})))
        });
        assert_eq!(said(&refused), NOT_SAVED);
        // No socket: nothing was sent, so nothing changed.
        assert_eq!(
            said(&answer_with(&lang, true, false, None, |_| None)),
            NOT_REACHED
        );
        // Sent, and the answer not read in time (a lock freed late, a reply
        // lost): it may have been written, so it is unconfirmed.
        let late = answer_with(&lang, true, false, None, |_| Some(None));
        assert_eq!(said(&late), NOT_CONFIRMED);
        assert!(!said(&late).starts_with("Nothing was changed"));
        let odd = answer_with(&lang, true, false, None, |_| {
            Some(Some(json!({"other": 1})))
        });
        assert_eq!(said(&odd), NOT_CONFIRMED);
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

    /// Reviewer 3's P2 on #10737: the wait is well past the helper's own
    /// lock wait, so a lock freed at its last look is still answered.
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

    /// Reviewer 3's P1 on #10737: the journal names the kind and fixed
    /// labels, never what the model passed, asked or declined.
    #[test]
    fn the_journal_never_holds_a_value_the_model_passed() {
        const SENTINEL: &str = "Zyxwvut Sentinelname";
        for (args, kind) in [
            (json!({"voice": SENTINEL}), "kind=voice"),
            (json!({"language": SENTINEL}), "kind=language"),
            (
                json!({"language": "es", "voice": SENTINEL}),
                "kind=language",
            ),
            (json!({}), "kind=none"),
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
                    assert!(line.contains(kind), "{line}");
                }
            }
        }
        // An unknown name and a declined (typed) call reach no helper.
        let unknown = json!({"voice": SENTINEL});
        let never = |_: &Value| -> Option<Option<Value>> { panic!("asked the helper") };
        assert!(said(&answer_with(&unknown, true, false, None, never)).starts_with(NO_SUCH_VOICE));
        assert_eq!(
            said(&answer_with(&unknown, false, false, None, never)),
            NOT_HEARD
        );
    }

    /// Reviewer 3's P2 on #10737: Vietnamese and Spanish accents, precomposed
    /// or decomposed, match the voice's own name.
    #[test]
    fn voice_names_match_without_accents_in_either_form() {
        use unicode_normalization::UnicodeNormalization;
        for (asked, name) in [
            ("Huyền", "Huyen"),
            ("Huyen", "Huyen"),
            ("Ngân", "Ngan"),
            ("Agustin", "Agustín"),
            ("agustín", "Agustín"),
            ("Sofia", "Sofía"),
            ("ANA SOFIA", "Ana Sofía"),
        ] {
            assert_eq!(known_voice(asked), Some(name), "{asked}");
            let decomposed: String = asked.nfd().collect();
            assert_eq!(known_voice(&decomposed), Some(name), "{asked} decomposed");
            let composed: String = asked.nfc().collect();
            assert_eq!(known_voice(&composed), Some(name), "{asked} composed");
        }
        assert_eq!(folded("Đức"), "duc");
        assert_eq!(known_voice("nam"), None);
    }

    #[test]
    fn the_function_offers_the_eight_languages_setup_takes() {
        let tool = tool();
        let codes = tool.parameters.unwrap()["properties"]["language"]["enum"].clone();
        assert_eq!(
            codes,
            json!(["en", "vi", "ja", "zh", "ko", "fr", "da", "es"])
        );
        for (code, _) in LANGUAGES {
            if code != "en" {
                assert!(Language::parse(code).unwrap().is_some(), "{code}");
            }
        }
        assert!(
            tool.description
                .contains("Never to say a word or a line in another language")
        );
    }
}
