//! What the acting tool returned for the speaker.
pub(crate) const NOT_DONE_LINE: &str = "Sorry, I didn't do that. Could you ask me again?";

use crate::second_provider::{SHORT_DONE_TOGETHER, net, spoken_clock};
use serde_json::Value;

/// Apply the same contract when the model must translate or explain a result.
pub(crate) fn with_instructions(character: String) -> String {
    format!(
        "{character} When calling a function, say nothing in that reply. Wait for its result. Report only what its result confirms. A request, a pending decision or a failure does not mean the action happened."
    )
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
