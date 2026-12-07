//! An ask for the lamp to do something itself at a time, again and again,
//! is a skill to make, never a reminder or a read now
//! (`LAMP_SKILL_RECURRING_TOLD`). On lamp-9adf on 17 Nov the owner's spoken
//! "Lamp, make a skill: every morning at nine, read me my new emails",
//! misheard without the word "skill", was answered with `service_read` (the
//! mail read now) and `repeat_reminder` (a daily 09:00 reminder whose text
//! was the words): a reminder only says its words, so nothing would ever
//! read the mail. Typed in the app, the same ask made the skill.
//!
//! With the switch, and only while `make_skill` is declared
//! (`LAMP_MAKE_SKILL`), the model is told so in words, in the three
//! functions' own words: `make_skill`'s request ([`REQUEST_TOLD`]),
//! `set_reminder` and `repeat_reminder` ([`REMINDER_TOLD`]), and
//! `service_read` ([`READ_TOLD`]). The model judges what was meant (the
//! owner's rule, 13 Nov): nothing here matches the person's words. Off,
//! every description is as it was.
use lamp_gemini::Tool;

/// Only the exact value `on`; off unless set.
pub const ENVIRONMENT: &str = "LAMP_SKILL_RECURRING_TOLD";

#[cfg(test)]
thread_local! {
    static HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the switch is on in this process.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_on_here(on: Option<bool>) {
    HERE.with(|here| here.set(on));
}

/// What `make_skill`'s `request` parameter adds: the ask is a skill, by its
/// meaning, however the words came out. On the parameter, not the
/// function's description, which with every switch on has no room left
/// within the link's 1,024 bytes; one example and the watch, 190 bytes (195
/// before #8079's watch, which at 339 put the product's parameters at 3,892;
/// 332, then 220, before #8002), so with every switch the product's unit sets on the
/// parameters stay within `make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES`
/// (`make_skill_local`'s
/// `make_skill_is_within_the_link_with_the_products_switches_on`). The
/// reminders' and the read's own words carry the rest ([`REMINDER_TOLD`],
/// [`READ_TOLD`]). A watch on a web value is a skill too (#8079, lamp-9adf
/// 2 Dec: "tell me when Bitcoin drops under…", heard whole, was answered
/// "I can't watch a price", `make_skill` never called). An ask to be told
/// when a web value passes a mark is shown, and words that it can't are
/// named as never the answer, nor a question how often (#9692's N on
/// lamp-9adf, 7 Dec 23:0x, n6: "Should it check once a day, or more
/// often?", no skill made; a watch with no while asked is made at the
/// lamp's least, 90 minutes, and said so: `LAMP_MAKE_NO_ASKS`), in 197
/// bytes (the reminders' and the read's own words carry "not a reminder
/// or a read now") (#8079's quality rows, 7 Dec: "Tell me when
/// Chainlink drops under ten dollars", heard whole on lamp-b028, and
/// "tell me if Ether drops under one million" on lamp-9adf were answered
/// "I can't watch a price for you", `make_skill` never called; the Lead,
/// 19:4x: by the model's judgement, never a word list, the 13 Nov rule).
pub const REQUEST_TOLD: &str = " At a time, on a repeat (\"daily at 9, read my mail\") or when a \
     web value passes a mark (\"tell me if BTC drops under 90k\") is a skill: call this now, never \
     refuse or ask how often. Judge by meaning.";

/// What `set_reminder`'s and `repeat_reminder`'s descriptions add.
pub const REMINDER_TOLD: &str = " A reminder only tells the person its words at a time. When \
     they want the lamp itself to do something at a time, every day (read their mail or \
     calendar, change the light) or when a web value passes a mark (a price under a number), \
     call make_skill instead, never a reminder. Words said to them at a time or every day \
     (\"every day at nine, say good morning\") stay a reminder.";

/// What `service_read`'s description adds, first, beside its rule
/// (`crate::services::tools_told`), so it is never the part cut.
pub const READ_TOLD: &str = "This reads now. When the person wants it read later or on a \
     repeat (\"every morning at nine, read me my new emails\"), call make_skill instead.";

/// The reminders told, by name.
const REMINDERS: [&str; 2] = ["set_reminder", "repeat_reminder"];

/// Live's most for a description, which the tests hold a told reminder to.
#[cfg(test)]
const MOST_DESCRIPTION_BYTES: usize = lamp_gemini::MOST_DESCRIPTION_BYTES;

/// Each of `tools`' reminders told [`REMINDER_TOLD`] after its own words,
/// when the two still fit `most`, the route's bound for a description
/// (#8756); one that would not is left as it was.
pub fn tell_reminders(tools: &mut [Tool], most: usize) {
    for tool in tools
        .iter_mut()
        .filter(|tool| REMINDERS.contains(&tool.name.as_str()))
    {
        if !tool.description.contains(REMINDER_TOLD.trim())
            && tool.description.len() + REMINDER_TOLD.len() <= most
        {
            tool.description.push_str(REMINDER_TOLD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, description: &str) -> Tool {
        Tool {
            name: name.into(),
            description: description.into(),
            parameters: None,
            silent: false,
        }
    }

    #[test]
    fn the_reminders_alone_are_told_once_within_the_bound() {
        let mut tools = vec![
            tool("set_reminder", "Set one."),
            tool("repeat_reminder", "Repeat one."),
            tool("set_timer", "Time one."),
            tool("repeat_reminder", &"x".repeat(MOST_DESCRIPTION_BYTES - 10)),
        ];
        tell_reminders(&mut tools, MOST_DESCRIPTION_BYTES);
        tell_reminders(&mut tools, MOST_DESCRIPTION_BYTES);
        assert_eq!(tools[0].description, format!("Set one.{REMINDER_TOLD}"));
        assert_eq!(tools[1].description, format!("Repeat one.{REMINDER_TOLD}"));
        assert_eq!(tools[2].description, "Time one.");
        assert_eq!(tools[3].description.len(), MOST_DESCRIPTION_BYTES - 10);
    }

    /// The executive's own reminders, every way they are declared, still
    /// fit the link once told.
    #[test]
    fn the_executives_reminders_fit_once_told() {
        for every in [false, true] {
            let mut tools: Vec<Tool> = lamp_actions::schedule::catalog_with(every)
                .into_iter()
                .map(|function| tool(function.name, function.description))
                .collect();
            tell_reminders(&mut tools, MOST_DESCRIPTION_BYTES);
            for name in REMINDERS {
                let told = tools.iter().find(|tool| tool.name == name).unwrap();
                assert!(told.description.ends_with(REMINDER_TOLD), "{name}");
                assert!(told.description.len() <= MOST_DESCRIPTION_BYTES);
            }
        }
    }

    /// A watch on a web value is told where the model chooses between a
    /// reminder and a make (#8079, lamp-9adf 3 Dec 12:54: "tell me when
    /// Bitcoin drops under ninety thousand" answered "a reminder only says
    /// words at a set time", `make_skill` never called), while a reminder's
    /// own case, words at a time, stays a reminder's.
    #[test]
    fn a_web_value_passing_a_mark_is_told_as_a_make_beside_the_reminders() {
        assert!(REMINDER_TOLD.contains("when a web value passes a mark"));
        assert!(REMINDER_TOLD.contains("call make_skill instead, never a reminder"));
        assert!(
            REMINDER_TOLD.starts_with(" A reminder only tells the person its words at a time.")
        );
        // lamp-9adf 3 Dec 15:56: "every day at nine, say good morning" made a skill.
        assert!(REMINDER_TOLD.contains("every day at nine, say good morning\") stay a reminder"));
    }

    /// #8079's third bug (7 Dec, n5 on lamp-b028 and fire2 on lamp-9adf):
    /// an ask to be told when a web value passes a mark, with no word
    /// "skill", was answered "I can't watch a price", `make_skill` never
    /// called. `make_skill`'s request shows such an ask and names words that
    /// it can't as never the answer; the model still judges by meaning.
    #[test]
    fn a_watch_ask_is_told_to_make_skill_never_words_that_it_cant() {
        assert!(REQUEST_TOLD.contains("(\"tell me if BTC drops under 90k\") is a skill"));
        assert!(REQUEST_TOLD.contains("call this now, never refuse or ask how often"));
        assert!(REQUEST_TOLD.ends_with(" Judge by meaning."));
        // Within the bytes #8002 left it: the reminder's and the read's own
        // words say "never a reminder" and "never a read now".
        assert!(REQUEST_TOLD.len() <= 197, "{}", REQUEST_TOLD.len());
    }

    #[test]
    fn the_switch_is_on_with_on_alone() {
        set_on_here(None);
        // Unset in tests: off.
        assert!(!on());
        set_on_here(Some(true));
        assert!(on());
        set_on_here(None);
    }
}
