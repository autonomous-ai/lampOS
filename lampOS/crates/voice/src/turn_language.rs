//! Validate legacy computer turn language requests and report once that they are ignored.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// A language a turn may ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnLanguage {
    /// Deepgram's `multi`.
    Multi,
}

impl TurnLanguage {
    /// The `language` the speech to text is asked for.
    pub fn code(self) -> &'static str {
        match self {
            Self::Multi => "multi",
        }
    }

    /// The language a name asks for; none for any other.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "multi" => Some(Self::Multi),
            _ => None,
        }
    }
}

static SAID_OFF: AtomicBool = AtomicBool::new(false);

pub fn ignore(asked: Option<TurnLanguage>) {
    let Some(asked) = asked else { return };
    if !SAID_OFF.swap(true, Ordering::Relaxed) {
        eprintln!(
            "lamp-voice: a turn asked to be heard in {}: ignored",
            asked.code()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_multi_is_a_language_and_only_by_its_exact_name() {
        assert_eq!(TurnLanguage::parse("multi"), Some(TurnLanguage::Multi));
        for other in [
            "",
            "Multi",
            "multi ",
            "en",
            "vi",
            "multi&model=x",
            "multi\n",
        ] {
            assert_eq!(TurnLanguage::parse(other), None, "{other:?}");
        }
        assert_eq!(TurnLanguage::Multi.code(), "multi");
    }

    #[test]
    fn the_wire_takes_the_closed_set_and_nothing_else() {
        assert_eq!(
            serde_json::from_str::<TurnLanguage>("\"multi\"").unwrap(),
            TurnLanguage::Multi
        );
        assert!(serde_json::from_str::<TurnLanguage>("\"vi\"").is_err());
        assert_eq!(
            serde_json::to_string(&TurnLanguage::Multi).unwrap(),
            "\"multi\""
        );
    }
}
