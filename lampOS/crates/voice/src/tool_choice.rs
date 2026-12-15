//! Shared guidance is independent of the transcript and the available tools.
const GUIDANCE: &str = "Use a tool only when the person’s request calls for it. Use the conversation to fill its required inputs. If a required detail is missing or a choice is unclear, ask one short question instead of guessing. Distinguish asking about an action from asking to do it. Report only what the result confirms.";

pub(crate) fn instruction(character: &str) -> String {
    format!("{character}\n{GUIDANCE}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_general_instruction_preserves_the_character() {
        let text = instruction("Character.");
        assert_eq!(text, format!("Character.\n{GUIDANCE}"));
        assert!(GUIDANCE.split_terminator('.').count() <= 6);
        assert!(!GUIDANCE.contains('_'));
    }

    #[test]
    fn timers_require_a_duration() {
        let timer = lamp_actions::schedule::catalog()
            .into_iter()
            .find(|tool| tool.name == "set_timer")
            .unwrap();
        let schema = timer.parameters.unwrap();
        assert!(
            schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| key == "seconds")
        );
        assert_eq!(schema["properties"]["seconds"]["minimum"], 1);
    }
}
