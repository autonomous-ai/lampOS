//! Schedule words shared by reminders and the voice's attention rule.
/// Words that ask for something on the schedule, or call the lamp.
const SCHEDULE_WORDS: [&str; 10] = [
    "timer",
    "timers",
    "reminder",
    "reminders",
    "remind",
    "alarm",
    "alarms",
    "countdown",
    "lamp",
    "lamp's",
];

/// Whether `heard` names a timer, a reminder or the lamp (the first
/// builder on #1522, 19:04): in a busy room, with the switch, a reply that
/// follows the lamp sets nothing on the schedule without such a word. On
/// lamp-4ace at 18:4x Daniel's "Yes, give me five minutes.", to Samantha,
/// set a five-minute timer that rang mid-day.
pub fn names_the_schedule(heard: &str) -> bool {
    schedule_words(heard).next().is_some()
}

/// Whether `heard` names a timer, a reminder, an alarm or a countdown
/// itself, a word of [`SCHEDULE_WORDS`] other than "remind" or the lamp:
/// a fresh ask ("Set another timer."), not a reply that gives the asked
/// one's label ("Remind me to take my pills."; Sixth's P3 on #8321).
pub fn names_a_schedule_item(heard: &str) -> bool {
    schedule_words(heard).any(|word| !matches!(word.as_str(), "remind" | "lamp" | "lamp's"))
}

/// The words of `heard` in [`SCHEDULE_WORDS`], lowercased.
fn schedule_words(heard: &str) -> impl Iterator<Item = String> + '_ {
    heard
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .map(str::to_lowercase)
        .filter(|word| SCHEDULE_WORDS.contains(&word.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A reply sets a timer in a busy room only when its words name one,
    /// a reminder or the lamp (the first builder on #1522, 19:04).
    #[test]
    fn only_a_line_naming_a_timer_a_reminder_or_the_lamp_names_the_schedule() {
        for named in [
            "Set a timer for five minutes, please.",
            "Remind me at six.",
            "And a reminder for the call.",
            "Lamp, five minutes.",
            "Make it a TIMER for ten.",
        ] {
            assert!(names_the_schedule(named), "{named}");
        }
        for talk in [
            "Yes, give me five minutes.",
            "I'll be there in ten minutes.",
            "Lampshade looks dusty.",
            "",
        ] {
            assert!(!names_the_schedule(talk), "{talk}");
        }
        // Known misses (the reviewer on #1594): asks for the schedule that
        // name no timer, reminder or the lamp. Each is refused only on a
        // following `stay_quiet` in a busy room, and not when it answers
        // the lamp's own question.
        for missed in [
            "Wake me at seven.",
            "Count down five minutes.",
            "Set one for ten.",
        ] {
            assert!(!names_the_schedule(missed), "{missed}");
        }
    }
}
