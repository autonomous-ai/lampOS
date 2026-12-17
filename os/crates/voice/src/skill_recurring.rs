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
use pai_gemini::Tool;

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
     they want the lamp itself to act at a time, every day (read their mail, \"every morning at \
     seven, turn the light warm\") or when a web value passes a mark (a price under a number), \
     call make_skill instead, never a reminder nor the light now. Words said to them at a time \
     or every day (\"every day at nine, say good morning\") stay a reminder.";

/// What `service_read`'s description adds, first, beside its rule
/// (`crate::services::tools_told`), so it is never the part cut.
pub const READ_TOLD: &str = "This reads now. When the person wants it read later or on a \
     repeat (\"every morning at nine, read me my new emails\"), call make_skill instead.";

/// Where the standing asks' switch is read (`LAMP_MAKE_STANDING_TOLD`,
/// #10046): only the exact value `on`; off unless set.
///
/// On lamp-9adf (Alex, build 19145, 10 Dec, kit-10046's live row,
/// ~/lamp-rows/skill-builder/kit-10046/out-10046-9adf-live-1210-145417/,
/// its asks.tsv and log.txt) spoken standing asks were answered with no `make_skill`: "When I say
/// space news, tell me the latest launch." called `remember` and said "Got
/// it — when you say "space news," I'll tell you the latest launch."; "When
/// I say top song, name Billboard's top hit." called nothing and said the
/// same kind of promise; "When I say rate check, tell me the euro to dollar
/// rate." called `web_search` and read a rate once; "Tell me if Bitcoin
/// goes above sixty thousand." searched and asked "Want me to set that
/// up?". `make_skill`'s description named the triggers a skill has (a time,
/// someone coming or going, a pat …) but not a said phrase nor a web value,
/// and what it can do (light, head, words, hum, a linked service) but not a
/// read of the web; the watch was told only on its `request` parameter
/// ([`REQUEST_TOLD`]), since the description had to stay within Gemini
/// Live's 1,024 bytes. `remember`'s "keep it in mind for later" fit a phrase's
/// standing rule, and `web_search`'s "a price" fit a watch. Nothing told the
/// model that a promise to act later needs the make: the action claims'
/// "I'll tell you when …" is no claim (`action_claim`'s `PROMISED`).
///
/// With the switch, and only while `make_skill` is declared, the model is
/// told in the four functions' own words: `make_skill`'s description
/// ([`STANDING_TOLD`], within the second route's 16,384 bytes, past Live's
/// 1,024), `remember` ([`REMEMBER_TOLD`]), `keep_rule` ([`RULE_TOLD`]) and `web_search`
/// ([`SEARCH_TOLD`]). The line between a make and a rule is who starts the
/// act: a lamp act the lamp starts by itself (a time, a repeat, a sensed
/// event, a web value, a lamp act or a fetch on a phrase) is a make, even
/// one a built-in skill does, which `make_core_offer` turns on when it is
/// off; of those on, only a core greeter (`make_core_offer::GREETERS`,
/// Welcome back) is named and never made again (#2825's one hello), any
/// other is made as asked; how it answers
/// when spoken to is a rule; words at a time stay a reminder. The model judges what was
/// meant: nothing here matches the person's words, and no code reads the
/// reply. A guard that held a "when you say X, I'll …" reply with no make
/// (`action_claim`) was tried and dropped (the coordinator, 10 Dec, after
/// two pre-reviews): an English reply-shape matcher held true say-backs of
/// a kept rule or a remember, let question-shaped asks by, and kept finding
/// new holes. Only the told words are kept; what they change is not yet
/// measured by a sourced run (the lamp ROW's `#10191 make-call` line
/// measures it, docs/second-voice.md).
pub const STANDING_ENVIRONMENT: &str = "LAMP_MAKE_STANDING_TOLD";

#[cfg(test)]
thread_local! {
    static STANDING_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether [`STANDING_ENVIRONMENT`] is on in this process.
pub fn standing_on() -> bool {
    #[cfg(test)]
    if let Some(on) = STANDING_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(STANDING_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`standing_on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_standing_here(on: Option<bool>) {
    STANDING_HERE.with(|here| here.set(on));
}

/// What `make_skill`'s description adds with [`STANDING_ENVIRONMENT`] on:
/// a standing ask, by its meaning, is a make, in each of the shapes
/// kit-10046 heard go elsewhere, the line drawn by who starts the act, and
/// a promise to act later needs the call.
pub const STANDING_TOLD: &str = " A standing ask is a make, judged by meaning, with or without the word skill: a lamp act \
     beyond words said at a time, which the lamp starts by itself: a read, a fetch, its \
     light, head or hum at a time or on a repeat (\"every morning at eight, read me the top \
     headline\"), on a sensed event (\"when the air gets stuffy, flash the light red\"), when \
     a web value passes a mark (\"tell me if Bitcoin goes above sixty thousand\"), or each \
     time they say a phrase with a lamp act or a fetch (\"when I say space news, tell me the \
     latest launch\": a skill hears its phrase, and may read the web), or the light at a time \
     (\"every morning at seven, turn the light warm\"). Call this for it now: \
     never remember it, search it once or answer it now in its place. Words said to them at a \
     time or every day (\"every day at nine, say good morning\", \"remind me every day at \
     nine to take my pills\") stay a reminder. An ask a built-in skill does is a make too: \
     the lamp turns that skill on when it is off. A hello when they come back or sit down is \
     Welcome back's, the lamp's one greeter: the lamp names it and its undo when it is \
     on. How you \
     answer when they speak to you (units, answer length, what to call them) is keep_rule's. \
     Never say a standing skill will act later, on a repeat or on \
     their phrase unless this call made it; a reminder or timer its own function set is none.";

/// What `remember`'s description adds with [`STANDING_ENVIRONMENT`] on.
pub const REMEMBER_TOLD: &str = " Never for an ask that the lamp itself start a lamp act later, on a repeat, on a sensed \
     event, when a web value passes a mark, or each time they say a phrase with an action \
     (\"when I say space news, tell me the latest launch\"): that is make_skill's. What a \
     phrase means to them (\"when I say the usual I mean an oat latte\") stays a remember.";

/// What `keep_rule`'s description adds with [`STANDING_ENVIRONMENT`] on:
/// its "how you should behave from now on" fit "when I say X, do Y" (the
/// coordinator's count of kit-10046's live runs on Alex, Kai and Finn,
/// 10 Dec 16:3x: `keep_rule` the most-called among the `words-no-call`
/// lines of ~/lamp-rows/skill-builder/kit-10046/out-10046-*-live-1210-*/
/// asks.tsv).
pub const RULE_TOLD: &str = " A rule is how you answer when they speak to you, even on a phrase (units, answer length, \
     what to call them, the words you greet them with), or a limit on speaking first (not \
     after 10 pm). A lamp act the lamp starts by itself is make_skill's, never this, even one \
     a built-in skill does (\"greet me when I sit down\"): at a time, on a repeat, on a sensed \
     event, when a web value passes a mark, or a lamp act or a fetch each time they say a \
     phrase (\"when I say movie time, dim the light\").";

/// What `web_search`'s description adds with [`STANDING_ENVIRONMENT`] on.
pub const SEARCH_TOLD: &str = " An ask to be told when or if a value passes a mark, on a repeat, or each time they say a \
     phrase with an action is make_skill's: call it, never this alone. A value asked as it is \
     now (\"is Bitcoin above sixty thousand right now?\") stays a search.";

/// Each of `tools` named `name` told `told` after its own words, once, when
/// the two still fit `most`, the route's bound for a description; one that
/// would not is left as it was.
pub fn tell(tools: &mut [Tool], name: &str, told: &str, most: usize) {
    for tool in tools.iter_mut().filter(|tool| tool.name == name) {
        if !tool.description.contains(told.trim()) && tool.description.len() + told.len() <= most {
            tool.description.push_str(told);
        }
    }
}

/// The reminders told, by name.
const REMINDERS: [&str; 2] = ["set_reminder", "repeat_reminder"];

/// Live's most for a description, which the tests hold a told reminder to.
#[cfg(test)]
const MOST_DESCRIPTION_BYTES: usize = pai_gemini::MOST_DESCRIPTION_BYTES;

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
            let mut tools: Vec<Tool> = pai_actions::schedule::catalog_with(every)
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

    /// #10046: the standing asks' switch is its own, off unless `on`, and
    /// a function is told once, only by its name, only within the bound.
    #[test]
    fn a_standing_ask_is_told_once_by_name_within_the_bound() {
        set_standing_here(None);
        assert!(!standing_on());
        set_standing_here(Some(true));
        assert!(standing_on());
        set_standing_here(None);
        let mut tools = vec![
            tool("remember", "Keep it."),
            tool("recall", "Find it."),
            tool("remember", &"x".repeat(1_000)),
        ];
        tell(&mut tools, "remember", REMEMBER_TOLD, 1_024);
        tell(&mut tools, "remember", REMEMBER_TOLD, 1_024);
        assert_eq!(tools[0].description, format!("Keep it.{REMEMBER_TOLD}"));
        assert_eq!(tools[1].description, "Find it.");
        assert_eq!(tools[2].description.len(), 1_000);
        // Each told shape the live row missed is named, by meaning.
        for shape in [
            "when I say space news, tell me the latest launch",
            "tell me if Bitcoin goes above sixty thousand",
            "every morning at eight",
            "never remember it, search it once or answer it now",
            "Never say a standing skill will act later",
            "How you answer when they speak to you",
        ] {
            assert!(STANDING_TOLD.contains(shape), "{shape}");
        }
        assert!(SEARCH_TOLD.contains("make_skill's"));
        assert!(REMEMBER_TOLD.contains("make_skill's"));
        assert!(RULE_TOLD.contains("make_skill's"));
        // #10046's P2: how the lamp talks or behaves stays a rule; no told
        // text sends a repeat to a make by "again".
        assert!(RULE_TOLD.starts_with(" A rule is how you answer when they speak to you"));
        assert!(REMEMBER_TOLD.ends_with("stays a remember."));
        // Drawn by who starts the act, never the topic: a greeting the lamp
        // starts on a sitting down is a make, even one a built-in skill
        // does, which the core offer turns on or names, never made twice
        // (#10046's fourth pre-review); words at a time stay a reminder
        // (`REMINDER_TOLD`).
        assert!(RULE_TOLD.contains("is make_skill's, never this"));
        assert!(RULE_TOLD.contains("greet me when I sit down"));
        assert!(STANDING_TOLD.contains("Welcome back's, the lamp's one greeter"));
        assert!(STANDING_TOLD.contains("names it and its undo when it is on"));
        assert!(!STANDING_TOLD.contains("never makes a second one"));
        assert!(!STANDING_TOLD.contains("light out"));
        assert!(STANDING_TOLD.contains("every day at nine, say good morning"));
        assert!(STANDING_TOLD.contains("stay a reminder"));
        assert!(REMEMBER_TOLD.contains("with an action"));
        assert!(SEARCH_TOLD.contains("with an action"));
        assert!(!STANDING_TOLD.contains("greetings"));
        assert!(!RULE_TOLD.contains("greetings"));
        for told in [STANDING_TOLD, REMEMBER_TOLD, RULE_TOLD, SEARCH_TOLD] {
            assert!(!told.contains(" again"), "{told}");
        }
        assert!(SEARCH_TOLD.ends_with("stays a search."));
        // #10680 (21434: "Every morning at seven, turn the light on warm."
        // set a reminder and the light now on Hermes, no make): the light
        // at a time is shown as a make on both sides of the choice.
        for told in [STANDING_TOLD, REMINDER_TOLD] {
            assert!(
                told.contains("every morning at seven, turn the light warm"),
                "{told}"
            );
        }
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
