//! Goals set by voice (#9152 step 6, `LAMP_VOICE_GOALS`), off unless the
//! worker's environment says exactly `on`; off, the name [`NAME`] is any
//! skill's.
//!
//! The person tells the lamp what they want of it from now on ("be quiet
//! after 10 pm", "help me focus from 9 to 12", "fewer reminders") and the
//! model calls [`NAME`]. The voice asks the policy for it on `goals/set`
//! ([`GoalSet`], by [`BY`]); the policy writes the goals to its file and
//! only then puts them on `goals/state` ([`Goals`]), and holds what the
//! lamp would start itself by them (`lamp-policy --gate --gate-by-rule`,
//! `docs/policy.md`). A reminder the person set still comes. One function
//! sets and clears, so it costs one of the model's functions.
//!
//! A goal is kept only when `goals/state` says so, and only a `goals/state`
//! a live policy is saying counts ([`live_goals`]): there, readable, not
//! expired, and said by a publisher still alive on the bus, the same
//! instance (a policy restarted and not yet saying its goals again is
//! not). A goal those goals hold already is said so and asked of nobody.
//! Otherwise the voice asks, then waits at most [`CONFIRM_WITHIN`] for live
//! goals said after the ask that hold it: then the model is told it is
//! kept, with the goals as they are. With no live policy, a refusal or no
//! word in time, it is told it asked but can't confirm it
//! ([`UNCONFIRMED`]), and promises nothing: never "already". Times and
//! counts only leave the turn, never the person's words.
use lamp_gemini::{Tool, ToolCall};
use lamp_msgs::{GOAL_KINDS, GoalSet, GoalWindow, Goals, NUDGES_PER_DAY, NUDGES_PER_HOUR};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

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

/// The longest the voice waits for `goals/state` to hold an asked goal.
pub const CONFIRM_WITHIN: Duration = Duration::from_millis(500);

/// How often `goals/state` is read while the voice waits.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// What the model is told when the goal isn't confirmed.
pub const UNCONFIRMED: &str = "You asked for it, but the lamp hasn't confirmed it is set: say you asked and can't confirm it yet, and promise nothing.";

#[cfg(test)]
thread_local! {
    static ON_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The switch for this test's thread.
#[cfg(test)]
pub(crate) fn set_on_here(on: Option<bool>) {
    ON_HERE.with(|here| here.set(on));
}

/// Whether the switch is on in this process's environment.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = ON_HERE.with(std::cell::Cell::get) {
        return on;
    }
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

/// The count the model gave for `key`: none only when the key is left
/// out; a whole number from 0 to 255; anything else there (null, below 0,
/// a fraction, a word, too many) is refused, never taken as none.
fn count(args: &Value, key: &str) -> Result<Option<u8>, String> {
    let Some(value) = args.get(key) else {
        return Ok(None);
    };
    value
        .as_u64()
        .and_then(|count| u8::try_from(count).ok())
        .map(Some)
        .ok_or_else(|| {
            format!(
                "{key} is a whole number from 0 to 255, or left out when none was said, not {value}"
            )
        })
}

/// A window's end the model gave for `key`: none only when the key is left
/// out; else a time as words. Anything else there (null, a number, empty)
/// is refused, never taken as none: a clear with no window clears every
/// focus window, so a malformed one must not become it.
fn end<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    let Some(value) = args.get(key) else {
        return Ok(None);
    };
    value
        .as_str()
        .map(str::trim)
        .filter(|time| !time.is_empty())
        .map(Some)
        .ok_or_else(|| {
            format!("{key} is a time, HH:MM in 24 hours, or left out for no window, not {value}")
        })
}

/// The ask on `goals/set` for the model's arguments, or why there is none.
pub fn goal_set(args: &Value) -> Result<GoalSet, String> {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let window = match (end(args, "from")?, end(args, "until")?) {
        (None, None) => None,
        (Some(from), Some(until)) => Some(GoalWindow {
            from_min: minutes(from)?,
            to_min: minutes(until)?,
        }),
        _ => return Err("a window needs both ends, from and until, as HH:MM".into()),
    };
    let (per_hour, per_day) = (count(args, "per_hour")?, count(args, "per_day")?);
    let mut set = GoalSet {
        op: text("action").unwrap_or_default().into(),
        kind: text("goal").unwrap_or_default().into(),
        window,
        per_hour: None,
        per_day: None,
        by: BY.into(),
    };
    if set.op == "set" && set.kind == "nudge_budget" {
        let (hour, day) = match (per_hour, per_day) {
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

/// Whether `goals` already hold what `set` asks: the window set or gone,
/// the budget at what was asked or back at the default.
pub fn holds(goals: &Goals, set: &GoalSet) -> bool {
    match (set.op.as_str(), set.kind.as_str()) {
        ("set", "quiet_hours") => set.window.is_some() && goals.quiet_hours == set.window,
        ("clear", "quiet_hours") => goals.quiet_hours.is_none(),
        ("set", "focus") => set
            .window
            .is_some_and(|window| goals.focus.contains(&window)),
        ("clear", "focus") => match set.window {
            Some(window) => !goals.focus.contains(&window),
            None => goals.focus.is_empty(),
        },
        ("set", "nudge_budget") => {
            set.per_hour == Some(goals.nudges_per_hour) && set.per_day == Some(goals.nudges_per_day)
        }
        ("clear", "nudge_budget") => {
            goals.nudges_per_hour == NUDGES_PER_HOUR && goals.nudges_per_day == NUDGES_PER_DAY
        }
        _ => false,
    }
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
    answer_on(bus.as_ref(), &call.args, CONFIRM_WITHIN)
}

/// The goals a live policy is saying on `goals/state` now, and when it said
/// them (Unix ms). None unless they are there, readable and whole, not
/// expired, and said by a publisher still alive on the bus, the very
/// instance that said them: a kept value whose publisher has gone, or one
/// from before the policy restarted, is no policy's word now. Never the
/// defaults in place of goals nobody is saying.
fn live_goals(bus: &lamp_bus::Bus) -> Option<(Goals, u64)> {
    let message = bus.latest(Goals::TOPIC).ok().flatten()?;
    if message.expired {
        return None;
    }
    let alive =
        bus.publishers(Goals::TOPIC).ok()?.iter().any(|source| {
            source.name == message.header.source && source.boot == message.header.boot
        });
    if !alive {
        return None;
    }
    let goals = message.parse::<Goals>().ok()?;
    goals.check().ok()?;
    Some((goals, message.header.at_unix_ms))
}

fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// [`answer`] on `bus`, waiting at most `confirm_within` for `goals/state`.
fn answer_on(bus: Option<&lamp_bus::Bus>, args: &Value, confirm_within: Duration) -> Value {
    let set = match goal_set(args) {
        Ok(set) => set,
        Err(why) => return json!({"error": why}),
    };
    let Some(bus) = bus else {
        return unconfirmed(&set, "there is no bus");
    };
    // "Already" only from goals a live policy is saying now: with none, the
    // ask goes out and only the policy's word can keep it.
    if let Some((now, _)) = live_goals(bus)
        && holds(&now, &set)
    {
        eprintln!(
            "lamp-voice: the person's goal {} {} is so already; nothing asked ({ENVIRONMENT})",
            set.op, set.kind
        );
        return json!({"kept": true, "status": "already", "goals": told(&now)});
    }
    let asked_at = unix_ms_now();
    let delivered = bus
        .publisher_declared(
            GoalSet::TOPIC,
            &GoalSet::declaration(),
            crate::bus_out::SOURCE,
        )
        .and_then(|mut out| out.publish_json(lamp_ipc::monotonic_us(), &set))
        .map(|published| published.delivered);
    match delivered {
        Ok(0) => return unconfirmed(&set, "nobody took it on goals/set"),
        Err(why) => return unconfirmed(&set, &why.to_string()),
        Ok(_) => {}
    }
    let began = Instant::now();
    loop {
        // The wait's end first: goals read after it never confirm.
        if began.elapsed() >= confirm_within {
            return unconfirmed(&set, "no live goals/state held it in time");
        }
        if let Some((goals, said)) = live_goals(bus)
            && said >= asked_at
            && holds(&goals, &set)
        {
            eprintln!(
                "lamp-voice: the person's goal {} {} is kept on goals/state, {} ms after it was asked ({ENVIRONMENT})",
                set.op,
                set.kind,
                began.elapsed().as_millis()
            );
            return json!({"kept": true, "status": "kept", "goals": told(&goals)});
        }
        std::thread::sleep(LOOK_EVERY.min(confirm_within.saturating_sub(began.elapsed())));
    }
}

fn unconfirmed(set: &GoalSet, why: &str) -> Value {
    eprintln!(
        "lamp-voice: the person's goal {} {} is not confirmed: {why} ({ENVIRONMENT})",
        set.op, set.kind
    );
    json!({"kept": false, "status": "unconfirmed", "say": UNCONFIRMED})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn window(from_min: u16, to_min: u16) -> Option<GoalWindow> {
        Some(GoalWindow { from_min, to_min })
    }

    fn quiet() -> Value {
        json!({"action": "set", "goal": "quiet_hours", "from": "22:00", "until": "07:00"})
    }

    struct Root(PathBuf);
    impl Root {
        fn new(name: &str) -> Self {
            let root = PathBuf::from(format!("/tmp/pg-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }
        fn bus(&self) -> lamp_bus::Bus {
            lamp_bus::Bus::new(&self.0).unwrap()
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The policy's goals put on `goals/state` on `bus`, by a publisher that
    /// is gone at once: the value stays, its source does not.
    fn state(bus: &lamp_bus::Bus, goals: &Goals) {
        drop(saying(bus, goals));
    }

    /// A live policy saying `goals` on `goals/state` on `bus`, alive while
    /// the publisher it gives back is kept.
    fn saying(bus: &lamp_bus::Bus, goals: &Goals) -> lamp_bus::Publisher {
        let mut policy = bus
            .publisher_declared(Goals::TOPIC, &Goals::declaration(), "policy")
            .unwrap();
        policy.publish_json(1, goals).unwrap();
        policy
    }

    /// The goals kept on `goals/state`, whoever said them.
    fn kept_on(bus: &lamp_bus::Bus) -> Goals {
        bus.latest(Goals::TOPIC).unwrap().unwrap().parse().unwrap()
    }

    /// The goals that look like the defaults: each would be "already" if
    /// a missing or dead `goals/state` were taken for the defaults
    /// (Reviewer-three's P2 at 7a3f29d6de).
    fn default_shaped() -> [Value; 4] {
        [
            json!({"action": "clear", "goal": "quiet_hours"}),
            json!({"action": "clear", "goal": "focus"}),
            json!({"action": "clear", "goal": "nudge_budget"}),
            json!({"action": "set", "goal": "nudge_budget", "per_hour": 1, "per_day": 6}),
        ]
    }

    #[test]
    fn quiet_hours_and_focus_are_set_as_windows() {
        assert_eq!(
            goal_set(&quiet()).unwrap(),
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

    /// A budget there but null, below 0, a fraction, a word or past 255 is
    /// refused, never taken as no number (Reviewer-four's P3 and
    /// Reviewer-three's P2 on #9164): `per_day: -1` never becomes the
    /// default day.
    #[test]
    fn a_budget_that_is_no_whole_count_is_refused() {
        for wrong in [
            json!(null),
            json!(-1),
            json!(2.5),
            json!("two"),
            json!(true),
            json!(300),
        ] {
            for key in ["per_hour", "per_day"] {
                let mut args = json!({"action": "set", "goal": "nudge_budget"});
                args[key] = wrong.clone();
                let refused = goal_set(&args).unwrap_err();
                assert!(refused.starts_with(key), "{args}: {refused}");
            }
        }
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
            assert!(
                answer_on(None, &wrong, CONFIRM_WITHIN)["error"].is_string(),
                "{wrong}"
            );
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

    /// Each ask against the goals that would hold it, and those that
    /// wouldn't.
    #[test]
    fn what_holds_a_goal() {
        let set = |args: Value| goal_set(&args).unwrap();
        let quiet_set = set(quiet());
        let with_quiet = Goals {
            quiet_hours: window(1320, 420),
            ..Goals::default()
        };
        assert!(holds(&with_quiet, &quiet_set));
        assert!(!holds(&Goals::default(), &quiet_set));
        let clear_quiet = set(json!({"action": "clear", "goal": "quiet_hours"}));
        assert!(holds(&Goals::default(), &clear_quiet));
        assert!(!holds(&with_quiet, &clear_quiet));
        let fewer = set(json!({"action": "set", "goal": "nudge_budget"}));
        assert!(!holds(&Goals::default(), &fewer));
        let back = set(json!({"action": "clear", "goal": "nudge_budget"}));
        assert!(holds(&Goals::default(), &back));
    }

    /// No policy on the bus, or no bus: the model is told it asked and
    /// can't confirm it, and nothing is promised.
    #[test]
    fn with_no_policy_a_goal_is_unconfirmed() {
        let root = Root::new("none");
        let bus = root.bus();
        let unconfirmed = json!({"kept": false, "status": "unconfirmed", "say": UNCONFIRMED});
        let began = Instant::now();
        assert_eq!(answer_on(Some(&bus), &quiet(), CONFIRM_WITHIN), unconfirmed);
        assert!(began.elapsed() < CONFIRM_WITHIN, "nobody took it: no wait");
        assert_eq!(answer_on(None, &quiet(), CONFIRM_WITHIN), unconfirmed);
    }

    /// Someone took the ask on `goals/set` but `goals/state` never held
    /// it: unconfirmed after the wait, never kept (Reviewer-three's P2).
    #[test]
    fn a_goal_only_a_passive_listener_took_is_unconfirmed() {
        let root = Root::new("passive");
        let bus = root.bus();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "listener", GoalSet::TYPE)
            .unwrap();
        // goals/state is there, without the goal.
        state(&bus, &Goals::default());
        let wait = Duration::from_millis(150);
        let began = Instant::now();
        let told = answer_on(Some(&bus), &quiet(), wait);
        assert!(began.elapsed() >= wait);
        assert_eq!(told["kept"], false, "{told}");
        assert_eq!(told["status"], "unconfirmed", "{told}");
        let asked: GoalSet = ear
            .recv(Duration::from_secs(2))
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(asked.by, "person");
        assert_eq!(asked, goal_set(&quiet()).unwrap());
    }

    /// A clear whose window's ends are there but no times (numbers, null,
    /// empty) is refused before the bus: it never becomes "clear every
    /// focus window", and both windows stay (Reviewer-three's P2 on #9164).
    /// Only a clear with the window left out clears them all.
    #[test]
    fn a_malformed_clear_is_refused_and_every_window_stays() {
        for (from, until) in [
            (json!(9), json!(12)),
            (json!(null), json!(null)),
            (json!(""), json!("")),
            (json!("  "), json!("12:00")),
            (json!(9), json!("12:00")),
        ] {
            let args = json!({"action": "clear", "goal": "focus", "from": from, "until": until});
            assert!(goal_set(&args).is_err(), "{args}");
        }
        let only_from = json!({"action": "clear", "goal": "focus", "from": 9});
        assert!(goal_set(&only_from).is_err());
        let root = Root::new("malformed");
        let bus = root.bus();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "policy", GoalSet::TYPE)
            .unwrap();
        let two = Goals {
            focus: vec![
                GoalWindow {
                    from_min: 540,
                    to_min: 720,
                },
                GoalWindow {
                    from_min: 840,
                    to_min: 960,
                },
            ],
            ..Goals::default()
        };
        state(&bus, &two);
        let malformed = json!({"action": "clear", "goal": "focus", "from": 9, "until": 12});
        let told = answer_on(Some(&bus), &malformed, CONFIRM_WITHIN);
        assert!(told["error"].is_string(), "{told}");
        assert!(ear.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(kept_on(&bus), two);
        let all = goal_set(&json!({"action": "clear", "goal": "focus"})).unwrap();
        assert_eq!(all.window, None);
    }

    /// No `goals/state` at all: a goal that looks like the defaults is
    /// never "already". It is asked, and with no word back it is
    /// unconfirmed.
    #[test]
    fn with_no_goals_state_nothing_is_already() {
        let root = Root::new("missing");
        let bus = root.bus();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "listener", GoalSet::TYPE)
            .unwrap();
        assert!(bus.latest(Goals::TOPIC).unwrap().is_none());
        for args in default_shaped() {
            let told = answer_on(Some(&bus), &args, Duration::ZERO);
            assert_eq!(told["status"], "unconfirmed", "{args}: {told}");
            assert!(
                ear.recv(Duration::from_secs(2)).unwrap().is_some(),
                "{args}: asked"
            );
        }
    }

    /// A `goals/state` that can't be read as whole goals, from a live
    /// publisher: never "already", never kept.
    #[test]
    fn an_unreadable_goals_state_is_never_already() {
        let root = Root::new("unreadable");
        let bus = root.bus();
        let mut policy = bus
            .publisher_declared(Goals::TOPIC, &Goals::declaration(), "policy")
            .unwrap();
        let not_goals = json!({"quiet_hours": "after ten", "nudges_per_hour": "one"});
        let not_whole = Goals {
            nudges_per_hour: 3,
            nudges_per_day: 1,
            ..Goals::default()
        };
        for kept in [not_goals, serde_json::to_value(&not_whole).unwrap()] {
            policy.publish_json(1, &kept).unwrap();
            for args in default_shaped() {
                let told = answer_on(Some(&bus), &args, Duration::ZERO);
                assert_eq!(told["status"], "unconfirmed", "{kept} {args}: {told}");
            }
        }
    }

    /// Goals kept on `goals/state` whose publisher has gone: no policy is
    /// saying them, so a goal they hold is not "already".
    #[test]
    fn goals_whose_publisher_has_gone_are_never_already() {
        let root = Root::new("gone");
        let bus = root.bus();
        state(
            &bus,
            &Goals {
                quiet_hours: window(1320, 420),
                ..Goals::default()
            },
        );
        assert!(bus.publishers(Goals::TOPIC).unwrap().is_empty());
        assert!(bus.latest(Goals::TOPIC).unwrap().is_some());
        let told = answer_on(Some(&bus), &quiet(), Duration::ZERO);
        assert_eq!(told["status"], "unconfirmed", "{told}");
        for args in default_shaped() {
            state(&bus, &Goals::default());
            let told = answer_on(Some(&bus), &args, Duration::ZERO);
            assert_eq!(told["status"], "unconfirmed", "{args}: {told}");
        }
    }

    /// The policy restarted: a new publisher of the same name is alive but
    /// has not said its goals again, and the kept value is the old one's.
    /// Not "already" until the new one says them.
    #[test]
    fn goals_from_before_the_policy_restarted_are_never_already() {
        let root = Root::new("restarted");
        let bus = root.bus();
        let with_quiet = Goals {
            quiet_hours: window(1320, 420),
            ..Goals::default()
        };
        state(&bus, &with_quiet);
        let mut again = bus
            .publisher_declared(Goals::TOPIC, &Goals::declaration(), "policy")
            .unwrap();
        again.alive().unwrap();
        let old = bus.latest(Goals::TOPIC).unwrap().unwrap().header;
        let live = bus.publishers(Goals::TOPIC).unwrap();
        assert!(live.iter().any(|source| source.name == old.source));
        assert!(!live.iter().any(|source| source.boot == old.boot));
        let told = answer_on(Some(&bus), &quiet(), Duration::ZERO);
        assert_eq!(told["status"], "unconfirmed", "{told}");
        again.publish_json(1, &with_quiet).unwrap();
        let told = answer_on(Some(&bus), &quiet(), Duration::ZERO);
        assert_eq!(told["status"], "already", "{told}");
    }

    /// A goal the goals a live policy is saying hold already is said so,
    /// and nothing is asked.
    #[test]
    fn a_goal_already_set_is_said_so_and_not_asked_again() {
        let root = Root::new("already");
        let bus = root.bus();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "policy", GoalSet::TYPE)
            .unwrap();
        let _policy = saying(
            &bus,
            &Goals {
                quiet_hours: window(1320, 420),
                ..Goals::default()
            },
        );
        let told = answer_on(Some(&bus), &quiet(), CONFIRM_WITHIN);
        assert_eq!(told["kept"], true, "{told}");
        assert_eq!(told["status"], "already", "{told}");
        assert!(ear.recv(Duration::from_millis(100)).unwrap().is_none());
        let _defaults = saying(&bus, &Goals::default());
        for args in default_shaped() {
            let told = answer_on(Some(&bus), &args, Duration::ZERO);
            assert_eq!(told["status"], "already", "{args}: {told}");
        }
    }

    /// A live policy takes the ask, writes it and says it on `goals/state`:
    /// kept, and told as the goals now are.
    #[test]
    fn a_goal_the_policy_commits_is_kept() {
        let root = Root::new("kept");
        let bus = root.bus();
        let mut ear = bus
            .subscribe_typed(GoalSet::TOPIC, "policy", GoalSet::TYPE)
            .unwrap();
        let kept = Goals {
            focus: vec![GoalWindow {
                from_min: 540,
                to_min: 720,
            }],
            ..Goals::default()
        };
        let mut policy_out = saying(&bus, &kept);
        let (done, finished) = std::sync::mpsc::channel::<()>();
        let policy = std::thread::spawn(move || {
            let set: GoalSet = ear
                .recv(Duration::from_secs(2))
                .unwrap()
                .unwrap()
                .parse()
                .unwrap();
            let next = kept.applied(&set, 5).unwrap();
            policy_out.publish_json(2, &next).unwrap();
            // Alive until the voice has its answer.
            let _ = finished.recv_timeout(Duration::from_secs(5));
        });
        let told = answer_on(Some(&bus), &quiet(), CONFIRM_WITHIN);
        let _ = done.send(());
        policy.join().unwrap();
        assert_eq!(told["kept"], true, "{told}");
        assert_eq!(told["status"], "kept", "{told}");
        assert!(
            told["goals"]
                .as_str()
                .unwrap()
                .starts_with("From now on: quiet hours from 22:00 to 07:00; focus from 09:00 to 12:00; at most 1 nudge an hour and 6 a day."),
            "{told}"
        );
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
