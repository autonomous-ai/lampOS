//! Goals set by voice (#9152 step 6, `LAMP_VOICE_GOALS`), off unless the
//! worker's environment says exactly `on`.
//!
//! The person tells the lamp what they want of it from now on ("be quiet
//! after 10 pm", "help me focus from 9 to 12", "fewer reminders") and the
//! model calls [`NAME`]. The voice asks the policy for it on `goals/set`
//! ([`GoalSet`], by [`BY`]); the policy keeps the goals on `goals/state`
//! ([`Goals`]) and holds what the lamp would start itself by them
//! (`lamp-policy --gate`, `docs/policy.md`). A reminder the person set
//! still comes. One function sets and clears, so it costs one of the
//! model's functions.
//!
//! The model is told the goals as they will be, worked out the way the
//! policy works them out ([`Goals::applied`] on the goals now on
//! `goals/state`), and only when someone took the ask on `goals/set`: with
//! nobody there it is told the lamp can't keep goals yet, and never
//! promises one. Times and counts only leave the turn, never the person's
//! words.
use lamp_gemini::{Tool, ToolCall};
use lamp_msgs::{GOAL_KINDS, GoalSet, GoalWindow, Goals, NUDGES_PER_DAY, NUDGES_PER_HOUR};
use serde_json::{Value, json};

/// Where the worker reads whether the model may set goals. `on` only.
pub const ENVIRONMENT: &str = "LAMP_VOICE_GOALS";

/// The model's function.
pub const NAME: &str = "lamp_goal";

/// Who asks on `goals/set`: the person, said to the lamp.
pub const BY: &str = "person";

/// "Fewer reminders" with no number said: one nudge an hour and three a
/// day, half the day the lamp has when nobody set one.
pub const FEWER_PER_HOUR: u8 = 1;
pub const FEWER_PER_DAY: u8 = 3;

/// What the model is told when nobody keeps goals.
pub const NOT_YET: &str =
    "The lamp can't keep goals like this yet: say so plainly, and don't promise it.";

/// Whether the switch is on in this process's environment.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Whether `name` is the goals function.
pub fn is_tool(name: &str) -> bool {
    name == NAME
}

/// The model's function for goals.
pub fn tool() -> Tool {
    Tool {
        name: NAME.into(),
        description: "Call this when the person asks you to change, from now on, what you start on your \
                      own: quiet hours (\"be quiet after 10 pm\"), a focus window (\"help me focus from 9 \
                      to 12\"), or how many nudges you start (\"fewer reminders\"). Clear takes one back \
                      (\"you can talk again\"). Not for one reminder or timer: reminders they set still \
                      come. Then say in a few words what you'll do, as its answer says."
            .into(),
        parameters: Some(json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": ["set", "clear"]},
                "goal": {"type": "string", "enum": GOAL_KINDS},
                "from": {"type": "string", "description": "quiet_hours or focus: when it begins each day, HH:MM in 24 hours. Quiet hours said with one end only are the night: from 22:00, or until 07:00."},
                "until": {"type": "string", "description": "quiet_hours or focus: when it ends each day, HH:MM in 24 hours."},
                "per_hour": {"type": "integer", "description": "nudge_budget: at most this many an hour, if they said a number."},
                "per_day": {"type": "integer", "description": "nudge_budget: at most this many a day, if they said a number."}
            },
            "required": ["action", "goal"]
        })),
        silent: false,
    }
}

/// `HH:MM` (or `H:MM`) as minutes after midnight.
fn minutes(time: &str) -> Result<u16, String> {
    let wrong = || format!("a time is HH:MM in 24 hours, not {time:?}");
    let digits = |part: &str| -> Option<u16> {
        if part.is_empty() || part.len() > 2 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let (hours, minutes) = time.split_once(':').ok_or_else(wrong)?;
    match (
        digits(hours),
        digits(minutes).filter(|_| minutes.len() == 2),
    ) {
        (Some(hours), Some(minutes)) if hours < 24 && minutes < 60 => Ok(hours * 60 + minutes),
        _ => Err(wrong()),
    }
}

/// Minutes after midnight as `HH:MM`.
fn hh_mm(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The ask on `goals/set` for the model's arguments, or why there is none.
pub fn goal_set(args: &Value) -> Result<GoalSet, String> {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let count = |key: &str| {
        args.get(key)
            .and_then(Value::as_u64)
            .map(|count| u8::try_from(count).unwrap_or(u8::MAX))
    };
    let window = match (text("from"), text("until")) {
        (None, None) => None,
        (Some(from), Some(until)) => Some(GoalWindow {
            from_min: minutes(from)?,
            to_min: minutes(until)?,
        }),
        _ => return Err("a window needs both ends, from and until, as HH:MM".into()),
    };
    let mut set = GoalSet {
        op: text("action").unwrap_or_default().into(),
        kind: text("goal").unwrap_or_default().into(),
        window,
        per_hour: None,
        per_day: None,
        by: BY.into(),
    };
    if set.op == "set" && set.kind == "nudge_budget" {
        let (hour, day) = match (count("per_hour"), count("per_day")) {
            (None, None) => (FEWER_PER_HOUR, FEWER_PER_DAY),
            (Some(hour), None) => (hour, hour.max(NUDGES_PER_DAY)),
            (None, Some(day)) => (day.min(NUDGES_PER_HOUR), day),
            (Some(hour), Some(day)) => (hour, day),
        };
        set.per_hour = Some(hour);
        set.per_day = Some(day);
    }
    set.check().map_err(|why| why.0)?;
    Ok(set)
}

/// The goals in words for the model: times and counts.
pub fn told(goals: &Goals) -> String {
    let mut told = Vec::new();
    if let Some(window) = &goals.quiet_hours {
        told.push(format!(
            "quiet hours from {} to {}",
            hh_mm(window.from_min),
            hh_mm(window.to_min)
        ));
    }
    for window in &goals.focus {
        told.push(format!(
            "focus from {} to {}",
            hh_mm(window.from_min),
            hh_mm(window.to_min)
        ));
    }
    told.push(format!(
        "at most {} nudge{} an hour and {} a day",
        goals.nudges_per_hour,
        if goals.nudges_per_hour == 1 { "" } else { "s" },
        goals.nudges_per_day
    ));
    format!(
        "From now on: {}. Nothing you start yourself comes in quiet hours or focus; reminders they set still come.",
        told.join("; ")
    )
}

/// What the model is told for `call`.
pub fn answer(call: &ToolCall) -> Value {
    let bus = lamp_bus::Bus::from_environment().ok();
    let unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    answer_on(bus.as_ref(), &call.args, unix_ms)
}

/// [`answer`] on `bus`, at `unix_ms`.
fn answer_on(bus: Option<&lamp_bus::Bus>, args: &Value, unix_ms: u64) -> Value {
    let set = match goal_set(args) {
        Ok(set) => set,
        Err(why) => return json!({"error": why}),
    };
    let Some(bus) = bus else {
        return not_yet("there is no bus");
    };
    let now = bus
        .latest(Goals::TOPIC)
        .ok()
        .flatten()
        .and_then(|message| message.parse::<Goals>().ok())
        .unwrap_or_default();
    let next = match now.applied(&set, unix_ms) {
        Ok(next) => next,
        Err(why) => return json!({"error": why.0}),
    };
    let published = bus
        .publisher_declared(
            GoalSet::TOPIC,
            &GoalSet::declaration(),
            crate::bus_out::SOURCE,
        )
        .and_then(|mut out| out.publish_json(lamp_ipc::monotonic_us(), &set));
    match published {
        Ok(published) if published.delivered > 0 => {
            eprintln!(
                "lamp-voice: the person's goal {} {} was taken on goals/set ({ENVIRONMENT})",
                set.op, set.kind
            );
            json!({"kept": true, "goals": told(&next)})
        }
        Ok(_) => not_yet("nobody took it on goals/set"),
        Err(why) => not_yet(&why.to_string()),
    }
}

fn not_yet(why: &str) -> Value {
    eprintln!("lamp-voice: a goal was not kept: {why} ({ENVIRONMENT})");
    json!({"error": NOT_YET})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn window(from_min: u16, to_min: u16) -> Option<GoalWindow> {
        Some(GoalWindow { from_min, to_min })
    }

    #[test]
    fn quiet_hours_and_focus_are_set_as_windows() {
        let quiet = goal_set(
            &json!({"action": "set", "goal": "quiet_hours", "from": "22:00", "until": "07:00"}),
        )
        .unwrap();
        assert_eq!(
            quiet,
            GoalSet {
                op: "set".into(),
                kind: "quiet_hours".into(),
                window: window(1320, 420),
                per_hour: None,
                per_day: None,
                by: "person".into(),
            }
        );
        let focus =
            goal_set(&json!({"action": "set", "goal": "focus", "from": "9:00", "until": "12:00"}))
                .unwrap();
        assert_eq!(focus.window, window(540, 720));
        let all = goal_set(&json!({"action": "clear", "goal": "focus"})).unwrap();
        assert_eq!((all.op.as_str(), all.window), ("clear", None));
    }

    /// "Fewer reminders" with no number is half the day's nudges; a number
    /// said is kept, the other end made to fit it.
    #[test]
    fn fewer_nudges_with_or_without_a_number() {
        let budget = |args: Value| {
            let set = goal_set(&args).unwrap();
            (set.per_hour, set.per_day)
        };
        assert_eq!(
            budget(json!({"action": "set", "goal": "nudge_budget"})),
            (Some(1), Some(3))
        );
        assert_eq!(
            budget(json!({"action": "set", "goal": "nudge_budget", "per_day": 2})),
            (Some(1), Some(2))
        );
        assert_eq!(
            budget(json!({"action": "set", "goal": "nudge_budget", "per_day": 0})),
            (Some(0), Some(0))
        );
        assert_eq!(
            budget(json!({"action": "set", "goal": "nudge_budget", "per_hour": 2})),
            (Some(2), Some(6))
        );
        assert_eq!(
            budget(json!({"action": "clear", "goal": "nudge_budget"})),
            (None, None)
        );
    }

    #[test]
    fn a_wrong_goal_or_time_is_refused_before_the_bus() {
        for wrong in [
            json!({"action": "set", "goal": "dance"}),
            json!({"action": "forget", "goal": "focus"}),
            json!({"action": "set", "goal": "quiet_hours", "from": "10pm", "until": "07:00"}),
            json!({"action": "set", "goal": "quiet_hours", "from": "22:00"}),
            json!({"action": "set", "goal": "focus"}),
            json!({"action": "set", "goal": "focus", "from": "24:00", "until": "07:00"}),
            json!({"action": "set", "goal": "focus", "from": "09:60", "until": "12:00"}),
            json!({"action": "set", "goal": "nudge_budget", "per_hour": 4, "per_day": 2}),
        ] {
            assert!(goal_set(&wrong).is_err(), "{wrong}");
            assert!(answer_on(None, &wrong, 1)["error"].is_string(), "{wrong}");
        }
    }

    #[test]
    fn the_goals_are_told_as_times_and_counts() {
        let goals = Goals {
            quiet_hours: window(1320, 420),
            focus: vec![GoalWindow {
                from_min: 540,
                to_min: 720,
            }],
            nudges_per_hour: 1,
            nudges_per_day: 3,
            ..Goals::default()
        };
        assert_eq!(
            told(&goals),
            "From now on: quiet hours from 22:00 to 07:00; focus from 09:00 to 12:00; at most 1 nudge an hour and 3 a day. Nothing you start yourself comes in quiet hours or focus; reminders they set still come."
        );
    }

    /// With nobody on `goals/set` the model is told the lamp can't keep
    /// goals yet; with the policy there it gets the ask, by the person, and
    /// the model is told the goals as they will be, on top of those kept.
    #[test]
    fn a_goal_is_kept_only_when_the_policy_takes_it() {
        let root = PathBuf::from(format!("/tmp/pg-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let quiet =
            json!({"action": "set", "goal": "quiet_hours", "from": "22:00", "until": "07:00"});
        assert_eq!(answer_on(Some(&bus), &quiet, 1), json!({"error": NOT_YET}));
        // The policy: its goals now, a focus window, and its ear on goals/set.
        let kept = Goals {
            focus: vec![GoalWindow {
                from_min: 540,
                to_min: 720,
            }],
            ..Goals::default()
        };
        bus.publisher_declared(Goals::TOPIC, &Goals::declaration(), "policy")
            .unwrap()
            .publish_json(1, &kept)
            .unwrap();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "policy", GoalSet::TYPE)
            .unwrap();
        let told = answer_on(Some(&bus), &quiet, 1_800_000_000_000);
        assert_eq!(told["kept"], true, "{told}");
        assert!(
            told["goals"]
                .as_str()
                .unwrap()
                .starts_with("From now on: quiet hours from 22:00 to 07:00; focus from 09:00 to 12:00; at most 1 nudge an hour and 6 a day."),
            "{told}"
        );
        let asked: GoalSet = ear
            .recv(Duration::from_secs(2))
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(asked, goal_set(&quiet).unwrap());
        assert_eq!(asked.by, "person");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_tool_offers_the_known_goals_only() {
        let tool = tool();
        assert_eq!(tool.name, NAME);
        let goals = &tool.parameters.unwrap()["properties"]["goal"]["enum"];
        assert_eq!(goals, &json!(GOAL_KINDS));
        assert!(is_tool(NAME) && !is_tool("set_timer"));
        assert!(tool.description.len() < 600, "{}", tool.description.len());
    }
}
