//! Text calls for an installed robot. The acoustic detector is independent.
//! No robot or id "lamp" leaves all of the lamp's language and alias rules in charge.
use lamp_robot_file::RobotFile;
use std::sync::OnceLock;

worker_global! {
    fn installed() -> OnceLock<RobotName> = OnceLock::new();
}

/// Read before the coordinator or any voice worker starts listening.
pub fn load() -> std::io::Result<()> {
    configure(RobotFile::installed()?);
    Ok(())
}

fn configure(file: Option<RobotFile>) {
    if let Some(file) = file.filter(|file| file.id != "lamp") {
        installed().get_or_init(|| RobotName::new(file.name.trim()));
    }
}

pub(crate) fn robot() -> Option<&'static RobotName> {
    installed().get()
}

pub(crate) fn name() -> &'static str {
    robot().map_or(crate::second_provider::net::key_terms::NAME, |robot| {
        robot.name.as_str()
    })
}

pub(crate) struct RobotName {
    name: String,
    // The worker passes these as static notes. Render them once, before any turn.
    pub(crate) heard: String,
    pub(crate) heard_as: String,
    pub(crate) called_note: String,
    pub(crate) second_look: String,
}

// Treat a compound or possessive as a single word. Match against the original
// slices so case changes never shift the byte offset of the remaining request.
fn separator(c: char) -> bool {
    !c.is_alphanumeric() && !matches!(c, '-' | '\'' | '’')
}

fn take(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches(separator);
    text.split_at(text.find(separator).unwrap_or(text.len()))
}

impl RobotName {
    fn new(name: &str) -> Self {
        let note = |text: &str| {
            text.replace("a lamp on a desk", "you")
                .replace("Lamp", name)
        };
        Self {
            name: name.to_owned(),
            heard: note(crate::called::NOTE),
            heard_as: note(crate::called::NOTE_HEARD_AS),
            called_note: note(crate::provider_worker::CALLED_NOTE),
            second_look: note(crate::second_look::NOTE),
        }
    }

    /// The remaining words, including an empty slice for a greeting alone.
    pub(crate) fn after_call<'a>(&self, text: &'a str) -> Option<&'a str> {
        let (greeting, rest) = take(text);
        if !["hey", "hi", "hello"]
            .iter()
            .any(|g| greeting.eq_ignore_ascii_case(g))
        {
            return None;
        }
        self.after_name(rest)
    }

    pub(crate) fn after_name<'a>(&self, mut text: &'a str) -> Option<&'a str> {
        let mut expected = self.name.trim_start_matches(separator);
        if expected.is_empty() {
            return None;
        }
        while !expected.is_empty() {
            let (word, rest) = take(text);
            let (part, next) = take(expected);
            if !word.eq_ignore_ascii_case(part) && word.to_lowercase() != part.to_lowercase() {
                return None;
            }
            text = rest;
            expected = next.trim_start_matches(separator);
        }
        Some(text.trim_start_matches(separator))
    }

    pub(crate) fn called(&self, text: &str) -> bool {
        self.after_call(text).is_some()
    }

    pub(crate) fn alone(&self, text: &str) -> bool {
        self.after_call(text)
            .or_else(|| self.after_name(text))
            .is_some_and(str::is_empty)
    }
}

/// Strip a configured address before interpreting a command. Lamp retains
/// each command's existing vocabulary.
pub(crate) fn without_call(text: &str) -> &str {
    robot().and_then(|r| r.after_call(text)).unwrap_or(text)
}

#[cfg(test)]
pub(crate) fn reachy() {
    configure(Some(
        RobotFile::parse(
            r#"
id = "reachy-mini"
name = "Reachy Mini"
[voice]
"#,
            "You can turn your head. See robot.toml for my parts.",
        )
        .unwrap(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention;

    #[test]
    fn missing_file_and_lamp_id_keep_lamp_rules() {
        configure(None);
        assert_eq!(name(), "Lamp");
        assert!(attention::explicit_greeting("Hey Lamp, good morning"));
        configure(Some(
            RobotFile::parse(
                r#"
id = "lamp"
name = "Autonomous Lamp"
[voice]
"#,
                "You are a lamp. See robot.toml for my parts.",
            )
            .unwrap(),
        ));
        assert_eq!(name(), "Lamp");
        assert!(attention::explicit_greeting("Hey Lamp, good morning"));
        assert!(!attention::explicit_greeting("Hey Autonomous Lamp"));
    }

    #[test]
    fn one_complete_opening_supplies_the_same_call_and_remainder_on_both_routes() {
        reachy();
        for call in ["Hey Reachy Mini", "HI, Reachy Mini!", "hello reachy mini"] {
            assert!(attention::only_the_name(call));
            let line = format!("{call}, turn blue");
            assert!(attention::called(&line));
            assert!(attention::called_by_name(&line));
            assert!(attention::begins_with_the_name(&line));
            assert!(!attention::addresses_someone_else(&line));
            assert!(!attention::only_the_name(&line));
            assert_eq!(
                crate::second_provider::past_the_name_heard_as(&line, false),
                Some("turn blue")
            );
            assert!(crate::second_provider::name_rule::opening(&line).calls);
        }
        for line in [
            "Hey Lamp",
            "Hi Lamb",
            "OK Reachy Mini",
            "Reachy Mini, listen",
            "Hey Reachy",
            "Hello Reachy Mini's owner",
            "Hi Reachy Mini-bot",
            "I said Hey Reachy Mini",
            "Um, hey Reachy Mini",
        ] {
            assert!(!attention::explicit_greeting(line), "{line}");
            assert!(!attention::called(line), "{line}");
            assert!(!attention::called_by_name(line), "{line}");
            assert!(
                !crate::second_provider::name_rule::opening(line).calls,
                "{line}"
            );
        }
    }

    #[test]
    fn call_notes_and_commands_use_the_same_name() {
        reachy();
        for note in [
            crate::called::note(false),
            crate::called::note(true),
            crate::second_look::note(),
            crate::provider_worker::called_note(),
        ] {
            assert!(note.contains("Reachy Mini"));
            assert!(!note.contains("Lamp"));
        }
        assert!(crate::look_asked::asks_to_look(
            "Hey Reachy Mini, what is this?"
        ));
        assert!(crate::not_speech::short_word("Hello Reachy Mini!"));
        assert!(!crate::not_speech::short_word("Hey Lamp"));
    }

    #[test]
    fn hyphens_and_digits_belong_to_the_name() {
        let robot = RobotName::new("Unitree Go2-W");
        assert_eq!(robot.after_call("Hi Unitree GO2-W, sit"), Some("sit"));
        assert!(!robot.called("Hi Unitree Go2, sit"));
    }
}
