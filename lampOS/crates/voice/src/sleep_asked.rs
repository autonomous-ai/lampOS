//! "Lamp, go to sleep" (#3748): a system function the model calls when the
//! person asks the lamp to sleep. The lamp says one fixed line, and once it
//! has played the coordinator asks the same sleep a hand held on the head
//! asks (`HandControls::ask_sleep`): the microphones close, the ring shows
//! its asleep face, and a tap on the head wakes it.
//!
//! Never while onboarding is under way (#3767): the model is told so, and
//! nothing sleeps. Declared only with `LAMP_SLEEP_ASKED=on`; never a skill.
use lamp_gemini::Tool;
use serde_json::{Value, json};

/// The function the model calls.
pub const NAME: &str = "go_to_sleep";
/// What the lamp says as it goes to sleep, before the microphones close.
pub const LINE: &str = lamp_msgs::SLEEP_LINE;
/// The latest a sleep is asked after the model was told its line, if the
/// line's turn never ends: the line takes about 3 s to say.
pub const LINE_PLAYED_WITHIN_US: u64 = 8_000_000;
/// What the model is told while onboarding is under way.
pub const NOT_NOW: &str = "Not now: we are in the middle of getting to know each other. Say so in a few words, and that they can ask again once we are done.";

/// The request that began while onboarding was under way, as the
/// coordinator marked it (`ProviderInput::Onboarding`): one at a time, as
/// requests are, kept for the worker's two routes alike.
static DURING_ONBOARDING: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// `request` began while onboarding was under way: its call is not now.
pub fn mark_onboarding(request: u64) {
    if let Ok(mut marked) = DURING_ONBOARDING.lock() {
        *marked = Some(request);
    }
}

/// Whether `request` began while onboarding was under way.
pub fn during_onboarding(request: u64) -> bool {
    DURING_ONBOARDING
        .lock()
        .is_ok_and(|marked| *marked == Some(request))
}

pub fn is_tool(name: &str) -> bool {
    name == NAME
}

pub fn tool() -> Tool {
    Tool {
        name: NAME.into(),
        description: "Call this only when the person asks you to go to sleep, or to sleep now. \
                      You will stop listening until they tap your head. Then say exactly what it \
                      gives you as \"say\", and nothing else."
            .into(),
        parameters: None,
        silent: false,
    }
}

/// What the model is told of its call: the line to say, or, while onboarding
/// is under way, that it is not now.
pub fn told(onboarding: bool) -> Value {
    told_in(onboarding, crate::language::at_start())
}

/// [`told`] with the line in `language`'s words (#4473 (c)); English as
/// it is.
fn told_in(onboarding: bool, language: Option<crate::language::Language>) -> Value {
    if onboarding {
        json!({ "say": NOT_NOW })
    } else {
        let line = crate::language::fixed_in(language, LINE);
        json!({ "say": format!("Say only this, nothing before or after it: \"{line}\"") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_told_the_line_or_not_now() {
        let asleep = told(false);
        assert!(asleep["say"].as_str().unwrap().contains(LINE));
        let walking = told(true);
        assert_eq!(walking["say"], NOT_NOW);
        assert!(!walking["say"].as_str().unwrap().contains(LINE));
    }

    /// #4473 (c): English is told today's words byte for byte; another
    /// language its own.
    #[test]
    fn the_model_is_told_the_line_in_the_owners_language() {
        use crate::language::Language;
        assert_eq!(
            told_in(false, None)["say"],
            format!("Say only this, nothing before or after it: \"{LINE}\"")
        );
        let vietnamese = told_in(false, Some(Language::Vietnamese));
        let said = vietnamese["say"].as_str().unwrap();
        assert!(said.contains(Language::Vietnamese.fixed(LINE).unwrap()));
        assert!(!said.contains(LINE));
        assert_eq!(told_in(true, Some(Language::Korean))["say"], NOT_NOW);
    }

    #[test]
    fn only_the_marked_request_is_during_onboarding() {
        mark_onboarding(41);
        assert!(during_onboarding(41));
        assert!(!during_onboarding(42));
        mark_onboarding(43);
        assert!(!during_onboarding(41), "one at a time");
        assert!(during_onboarding(43));
    }

    #[test]
    fn the_tool_is_the_voices_own() {
        let tool = tool();
        assert_eq!(tool.name, NAME);
        assert!(tool.parameters.is_none());
        assert!(!tool.silent);
        assert!(is_tool(NAME) && !is_tool("sleep"));
    }
}
