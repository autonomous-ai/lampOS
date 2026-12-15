//! What the acting tool returned for the speaker.
use crate::second_provider::{SHORT_DONE_TOGETHER, net, spoken_clock};
use serde_json::Value;

/// Apply the same contract when the model must translate or explain a result.
pub(crate) fn with_instructions(character: String) -> String {
    format!(
        "{character} When calling a function, say nothing in that reply. Wait for its result. Report only what its result confirms. A request, a pending decision or a failure does not mean the action happened."
    )
}

/// Never play a prediction of a scheduled change or forget before its result.
pub(crate) fn discard_prediction(
    may_hold: bool,
    calls: &[net::ToolCall],
    text: &mut String,
    before_result: &mut Option<String>,
    decline: &mut Option<String>,
) {
    if may_hold
        && calls.iter().any(|call| {
            crate::policy_holds::SCHEDULE_HELD.contains(&call.name.as_str())
                || crate::remember::is_forget(&call.name)
        })
    {
        text.clear();
        *before_result = None;
        *decline = None;
    }
}

pub(crate) enum Delivery {
    Finish(String),
    Continue(String),
    AlreadySpoken,
}

pub(crate) fn delivery(
    calls: &[net::ToolCall],
    results: &[Value],
    reminded: bool,
    heard: &str,
    short: bool,
    worded: bool,
) -> Option<Delivery> {
    let line = line(calls, results, reminded)?;
    if short {
        return Some(if crate::second_provider::asks_more(heard, calls) {
            Delivery::Continue(line)
        } else {
            Delivery::Finish(line)
        });
    }
    (worded
        && results.iter().all(|told| told["already"] != true)
        && !crate::second_provider::asks_more(heard, calls))
    .then_some(Delivery::AlreadySpoken)
}

/// Only an executed round can supply a confirmation. A missing result
/// includes calls stopped by cancellation or held for permission.
pub(crate) fn line(calls: &[net::ToolCall], results: &[Value], reminded: bool) -> Option<String> {
    if calls.is_empty() || calls.len() != results.len() || !results.iter().all(completed) {
        return None;
    }
    short_done_line(results)
        .map(str::to_owned)
        .or_else(|| timer_line(calls, results, reminded))
}

fn completed(result: &Value) -> bool {
    result.get("error").is_none()
        && result["ok"] != false
        && result.get("held").is_none()
        && result["queued"] != true
        && result["pending"] != true
        && result["cancelled"] != true
        && result
            .get("status")
            .is_none_or(|status| status == "committed")
}

pub(crate) fn short_done_line(told: &[Value]) -> Option<&str> {
    let mut says = told.iter().map(|told| {
        (completed(told) && told["next"].is_string())
            .then(|| told["say"].as_str())
            .flatten()
            .filter(|say| say.chars().any(char::is_alphanumeric))
    });
    let first = says.next()??;
    let mut line = first;
    for say in says {
        if say? != first {
            // "Done." for calls that differ, never over one that changed
            // nothing.
            if told.iter().any(|told| told["already"] == true) {
                return None;
            }
            line = SHORT_DONE_TOGETHER;
        }
    }
    Some(line)
}

pub(crate) fn timer_line(
    calls: &[net::ToolCall],
    told: &[Value],
    reminded: bool,
) -> Option<String> {
    let ([call], [told]) = (calls, told) else {
        return None;
    };
    if call.name != "set_timer" || told["status"] != "committed" {
        return None;
    }
    let clock = spoken_clock(told["clock"].as_str()?)?;
    Some(if reminded {
        format!("I'll remind you at {clock}.")
    } else {
        format!("Timer set. It rings at {clock}.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn call(name: &str) -> net::ToolCall {
        net::ToolCall {
            id: "a".into(),
            name: name.into(),
            args: json!({}),
            extra: None,
        }
    }
    #[test]
    fn a_prediction_cannot_confirm_a_timer_or_a_forget() {
        for tool in ["set_timer", "forget"] {
            let mut text = String::from("Done.");
            let mut before = Some(text.clone());
            let mut held = Some(text.clone());
            discard_prediction(true, &[call(tool)], &mut text, &mut before, &mut held);
            assert!(text.is_empty() && before.is_none() && held.is_none());
        }
    }

    #[test]
    fn a_completed_result_can_close_once_but_a_pending_one_cannot() {
        let calls = [call("light_brighter")];
        let result = [json!({"next":"short","say":"Brighter."})];
        let heard = "Brighter.";
        assert!(
            matches!(delivery(&calls, &result, false, heard, true, false),
            Some(Delivery::Finish(line)) if line == "Brighter.")
        );
        assert!(matches!(
            delivery(&calls, &result, false, heard, false, true),
            Some(Delivery::AlreadySpoken)
        ));
        let pending = [json!({"next":"short","say":"Brighter.","pending":true})];
        assert!(delivery(&calls, &pending, false, heard, true, true).is_none());
    }

    #[test]
    fn a_tool_owns_the_line_and_every_call_needs_a_result() {
        let calls = [call("light_brighter"), call("volume_down")];
        let said = json!({"next":"short","say":"Brighter."});
        assert_eq!(line(&[], &[], false), None);
        assert_eq!(line(&calls, std::slice::from_ref(&said), false), None);
        assert_eq!(
            line(&calls[..1], std::slice::from_ref(&said), false).as_deref(),
            Some("Brighter.")
        );
        assert_eq!(
            line(
                &calls,
                &[said, json!({"next":"short","say":"Quieter."})],
                false
            )
            .as_deref(),
            Some("Done.")
        );
    }
    #[test]
    fn a_field_named_say_alone_never_confirms_a_change() {
        let calls = [call("light_brighter")];
        for mut result in [
            json!({"error":"failed"}),
            json!({"ok":false}),
            json!({"held":"confirmation"}),
            json!({"queued":true}),
            json!({"pending":true}),
            json!({"cancelled":true}),
            json!({"status":"refused"}),
        ] {
            result["next"] = json!("short");
            result["say"] = json!("Done.");
            assert_eq!(line(&calls, &[result], false), None);
        }
        assert_eq!(line(&calls, &[json!({"say":"Done."})], false), None);
    }
}
