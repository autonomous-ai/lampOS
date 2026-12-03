//! Speak only a whole, current read that the first tool round already answers (#9189).
use super::net::ToolCall;
use serde_json::Value;

pub(crate) const ENVIRONMENT: &str = "LAMP_SECOND_READ_REPLY";

#[derive(Clone, Copy)]
pub(super) enum Read {
    Sitting,
    ListReminders,
    CountReminders,
}

/// The model has already chosen and called the tool. These whole questions
/// limit when its result can finish the turn without interpretation.
pub(super) fn asked(heard: &str, calls: &[ToolCall]) -> Option<Read> {
    let [call] = calls else { return None };
    let args = call.args.as_object()?;
    // STT can transcribe the same wake name with or without punctuation.
    let words = crate::known_faces::lower_words(heard).join(" ");
    let greeting = words
        .strip_prefix("hey ")
        .or_else(|| words.strip_prefix("hi "))
        .unwrap_or(&words);
    let words = crate::attention::past_the_name(greeting).unwrap_or(&words);
    let words = words.strip_prefix("please ").unwrap_or(words);
    let words = words.strip_suffix(" please").unwrap_or(words);
    match call.name.as_str() {
        crate::desk_time::NAME if args.is_empty() => match words {
            "how long have i been here"
            | "how long have i been sitting here"
            | "how long have i been at my desk"
            | "how long have i been sitting at my desk"
            | "how long have i been sitting" => Some(Read::Sitting),
            _ => None,
        },
        crate::tools::reminders_asked::LIST
            if args.iter().all(|(key, value)| match key.as_str() {
                "pending_only" => value == false,
                "after_id" => value.as_u64() == Some(0),
                _ => false,
            }) =>
        {
            match words {
                "list my reminders"
                | "read my reminders"
                | "what reminders do i have"
                | "what are my reminders"
                | "what reminders have i set" => Some(Read::ListReminders),
                "how many reminders do i have"
                | "how many reminders have i set"
                | "do i have any reminders"
                | "are there any reminders" => Some(Read::CountReminders),
                _ => None,
            }
        }
        _ => None,
    }
}

impl Read {
    pub(super) fn line(self, told: &Value) -> Option<String> {
        match self {
            Self::Sitting => sitting(told),
            Self::ListReminders | Self::CountReminders => {
                let count = current_reminder_count(told)?;
                match (count, self) {
                    (0, _) => Some("I don't see any reminders set.".into()),
                    (1, Self::CountReminders) => Some("I see one reminder set.".into()),
                    (n, Self::CountReminders) => Some(format!("I see {n} reminders set.")),
                    _ => None,
                }
            }
        }
    }
}

/// desk_time's "say" contains instructions and an illustrative time. Speak
/// only its measured duration or its fixed no-reading line. Nothing else in
/// the result, including a clock or an instruction, reaches speech.
fn sitting(told: &Value) -> Option<String> {
    let fields = told.as_object()?;
    if !fields.keys().all(|key| {
        matches!(
            key.as_str(),
            "say" | "known" | "at_the_desk" | "sat_down_at"
        )
    }) {
        return None;
    }
    if let Some(known) = fields.get("known") {
        return (known == false
            && !fields.contains_key("at_the_desk")
            && !fields.contains_key("sat_down_at"))
        .then(|| crate::desk_time::NOT_CAUGHT.to_owned());
    }
    let duration = fields.get("at_the_desk")?.as_str()?;
    if duration == "a minute or two" {
        return Some("A minute or two.".into());
    }
    let amount = duration.strip_prefix("about ")?;
    if matches!(amount, "an hour" | "an hour and a half") {
        return Some(format!("About {amount}."));
    }
    let (number, unit) = amount.split_once(' ')?;
    let count = number.parse::<u32>().ok()?;
    (count >= 2 && matches!(unit, "minutes" | "hours")).then(|| format!("About {count} {unit}."))
}

/// A full first page of the current schedule. Held-back items, pagination,
/// recent deliveries and skill records all need the normal interpretation.
/// Never use a label, a skill's instructions or the text of a reminder as speech.
fn current_reminder_count(told: &Value) -> Option<usize> {
    let fields = told.as_object()?;
    if !fields.keys().all(|key| {
        matches!(
            key.as_str(),
            "items"
                | "complete"
                | "pending_only"
                | "next_after_id"
                | "said_complete"
                | "said_recently"
        )
    }) || fields.get("complete")? != true
        || fields.get("pending_only")? != false
        || !fields.get("next_after_id")?.is_null()
    {
        return None;
    }
    match (fields.get("said_recently"), fields.get("said_complete")) {
        (None, None) => {}
        (Some(said), Some(complete)) if *complete == true && said.as_array()?.is_empty() => {}
        _ => return None,
    }
    let items = fields.get("items")?.as_array()?;
    // The schedule returns at most eight items in increasing ID order.
    let mut previous_id = 0;
    for item in items {
        let id = item["id"].as_u64()?;
        if id <= previous_id
            || item["kind"] != "reminder"
            || !matches!(
                item["state"].as_str(),
                Some("pending" | "scheduled" | "waiting_for_clock")
            )
        {
            return None;
        }
        previous_id = id;
    }
    (items.len() <= 8).then_some(items.len())
}
