//! Answer, then stop (`LAMP_REPLY_STOP`, #9695): one sentence told after the
//! character, asking the model to answer each part it was asked and then stop.
//!
//! In the 7 Dec agent-judged comparison, too-long replies were the largest
//! reason Lamp lost (54 of 91 lost pairs). The sentence adds no word cap, so
//! a question that asks for detail still gets it. Off by default: off, the
//! instruction is byte for byte what it was. On every voice route and after a
//! forget alike, before the care line, which stays last.

/// The switch: `on` exactly turns it on.
pub const ENVIRONMENT: &str = "LAMP_REPLY_STOP";

/// The sentence told after the character.
pub const SENTENCE: &str = "Answer each requested part accurately, then stop.";

/// Whether the environment turns it on.
pub fn on_from_environment() -> bool {
    on(std::env::var(ENVIRONMENT).ok().as_deref())
}

/// Whether `value` turns it on: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// `character` with the sentence after it when `on`, else unchanged.
pub fn with_stop(character: String, on: bool) -> String {
    if on {
        format!("{character}\n\n{SENTENCE}")
    } else {
        character
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CAMERA_CHAT_INSTRUCTION, CHAT_INSTRUCTION};

    #[test]
    fn only_on_exactly_turns_it_on() {
        assert!(on(Some("on")));
        for value in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some(" on"),
            Some("1"),
            Some("true"),
        ] {
            assert!(!on(value), "{value:?}");
        }
    }

    #[test]
    fn off_leaves_every_instruction_byte_identical() {
        for instruction in [
            CHAT_INSTRUCTION,
            CAMERA_CHAT_INSTRUCTION,
            "a private instruction file",
        ] {
            assert_eq!(with_stop(instruction.to_owned(), false), instruction);
        }
    }

    #[test]
    fn on_adds_the_one_sentence_after_the_character() {
        for instruction in [CHAT_INSTRUCTION, CAMERA_CHAT_INSTRUCTION] {
            let told = with_stop(instruction.to_owned(), true);
            assert_eq!(told, format!("{instruction}\n\n{SENTENCE}"));
            assert_eq!(told.matches(SENTENCE).count(), 1);
        }
        // No word cap: the sentence names no number of words or sentences.
        assert!(!SENTENCE.chars().any(|c| c.is_ascii_digit()));
        assert!(!SENTENCE.contains("words") && !SENTENCE.contains("sentence"));
    }
}
