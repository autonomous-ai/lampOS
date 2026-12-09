//! The setup walk led from the app (`LAMP_ONBOARDING_APP_LEADS=on`, the
//! owner on 9 Dec, `docs/onboarding.md`, "The walk led from the app"): the
//! phone says which step runs, the lamp runs exactly that step (its lines,
//! its listening, the face phase inside "who you are") and then waits. It
//! never moves on by itself while the app leads.
//!
//! The app's asks come from lamp-cloud alone, on the voice's own socket
//! beside the say service's (`face_angles::start_app_socket`, by its
//! peer's cgroup), one line each: `{"walk": {"start": {...}}}`, `{"walk":
//! {"go": {...}}}` or `{"walk": {"finish": {...}}}`. The socket's thread
//! answers at once from the runner's last view ([`View`], set on every
//! heartbeat) and queues the ask ([`Command`]); the runner takes the queue
//! on its next tick.
//!
//! Never stranded: the app leads only while it is there. A walk not yet
//! begun waits [`WAIT_US`] for the app's `start`, then the lamp leads
//! itself as before; while the app leads, no `go` within [`WAIT_US`] of
//! quiet after a step's last line (or the app's `start`), at most
//! [`MOST_WAIT_US`] in all, and the lamp goes on by itself to the next
//! step, never a redo the person asked by voice (`asked`, the app's). A
//! later `start` or `go` takes the lead back from the next step's start.
use super::Step;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Mutex;

/// `on` exactly; off unless set. The same name in the voice's unit and in
/// lamp-cloud's (which lists the app's kinds in `can` with it).
pub const ENVIRONMENT: &str = "LAMP_ONBOARDING_APP_LEADS";

/// Whether the switch is on in this process.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// What the lamp says, fixed, when someone asks it by voice to redo setup
/// with the switch on (the owner, 9 Dec: re-onboarding starts from the
/// app), during a walk or after it; said in the owner's language
/// (`in_language::LINES`), the menu names as the app has them.
pub const REDO_IN_THE_APP: &str = "(Say only this, nothing before or after it: \"To set me up again, open the app and choose Onboarding, then Re-onboarding.\")";

/// How long the lamp waits for the app before it leads itself: for the
/// app's `start` once the walk could begin, and for the next `go` once a
/// step ended (or the app's `start` came), counted from the end of the
/// lamp's last line (Mobile's review on #9839).
pub const WAIT_US: u64 = 30_000_000;
/// The longest wait for the next `go` in all, the lamp's lines included:
/// a lamp that never goes quiet still never strands the person.
pub const MOST_WAIT_US: u64 = 90_000_000;

/// What the app asked, for the runner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Take the lead: the walk under way keeps its id; one not yet dated is
    /// given this one.
    Lead { walk_id: u64 },
    /// The whole walk again, led by the app, with this new id.
    Over { walk_id: u64 },
    /// Run this step, again if it ended.
    Go { step: Step },
    /// End the walk: its steps not ended are left for later, and the
    /// closing is said.
    Finish,
}

/// The runner's state of the walk, as the socket's thread answers from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub walk_id: Option<u64>,
    pub order: Vec<Step>,
    pub under_way: bool,
    pub running: Option<Step>,
    pub app_leads: bool,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static COMMANDS: Mutex<VecDeque<Command>> = Mutex::new(VecDeque::new());
/// The most asks waiting for the runner.
const MOST_WAITING: usize = 16;

/// Whether the app leads the walk now, in this process: set by the runner
/// (and, in the second route's worker, from the coordinator's word with each
/// turn), read by `redo_setup`.
static APP_LEADS_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_leads_now(on: bool) {
    APP_LEADS_NOW.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn leads_now() -> bool {
    APP_LEADS_NOW.load(std::sync::atomic::Ordering::Relaxed)
}

/// The walk's view read from its progress file (`progress`, its JSON) and
/// `order`, for the app's asks before the walk's runner first ticks: the
/// voice waits with the privacy slide closed, and the runner runs only once
/// it opens (lamp-0c89, 9 Dec 15:00-15:22: six `start {"over":true}`
/// refused as "not ready", the slide closed). No file: no walk dated, under
/// way.
pub fn view_from_progress(progress: Option<&Value>, order: &[Step]) -> View {
    let steps = progress.and_then(|progress| progress.get("steps")?.as_object());
    View {
        walk_id: progress.and_then(|progress| progress.get("walk_id")?.as_u64()),
        order: order.to_vec(),
        under_way: order
            .iter()
            .any(|step| !steps.is_some_and(|steps| steps.contains_key(step.name()))),
        running: None,
        app_leads: false,
    }
}

/// With the switch on, the view set as the voice starts, from the walk's
/// file and order ([`view_from_progress`]), unless the runner set one.
pub fn set_view_at_start(file: Option<&std::path::Path>, order: &[Step]) {
    if !on() {
        return;
    }
    let progress = file
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if let Ok(mut kept) = VIEW.lock()
        && kept.is_none()
    {
        *kept = Some(view_from_progress(progress.as_ref(), order));
    }
}

pub(crate) fn set_view(view: View) {
    if let Ok(mut kept) = VIEW.lock() {
        *kept = Some(view);
    }
}

pub(crate) fn take_commands() -> Vec<Command> {
    COMMANDS
        .lock()
        .map(|mut waiting| waiting.drain(..).collect())
        .unwrap_or_default()
}

fn queue(command: Command) {
    if let Ok(mut waiting) = COMMANDS.lock() {
        if waiting.len() >= MOST_WAITING {
            waiting.pop_front();
        }
        waiting.push_back(command);
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
        .max(1)
}

fn order_names(order: &[Step]) -> Vec<&'static str> {
    order.iter().map(|step| step.name()).collect()
}

/// The answer to one of the app's asks (`ask`, the line's `walk` object),
/// from `view`; the ask queued when it is taken. `now_ms` mints a new walk's
/// id. Never an error for a refusal: `{"taken": false, ...}` says why, so
/// the app reads it as data.
pub fn answer(ask: &Value, view: Option<&View>, now_ms: u64) -> Value {
    let Some(view) = view else {
        return json!({"error": "the setup walk is not ready yet"});
    };
    let order = order_names(&view.order);
    if let Some(start) = ask.get("start") {
        let over = start.get("over").and_then(Value::as_bool) == Some(true);
        let (command, walk_id) = match view.walk_id {
            Some(walk_id) if view.under_way && !over => (Command::Lead { walk_id }, walk_id),
            None if view.under_way && !over => (Command::Lead { walk_id: now_ms }, now_ms),
            _ => (Command::Over { walk_id: now_ms }, now_ms),
        };
        queue(command);
        return json!({"walk_id": walk_id, "order": order});
    }
    let walk_id = |ask: &Value| ask.get("walk_id").and_then(Value::as_u64);
    let same_walk = |given: Option<u64>| given.is_some() && given == view.walk_id;
    if let Some(go) = ask.get("go") {
        if !same_walk(walk_id(go)) {
            return json!({"taken": false, "walk_id": view.walk_id});
        }
        let Some(step) = go
            .get("step")
            .and_then(Value::as_str)
            .and_then(Step::named)
            .filter(|step| view.order.contains(step))
        else {
            return json!({"taken": false, "order": order});
        };
        if let Some(running) = view.running.filter(|running| *running != step) {
            return json!({"taken": false, "busy": true, "step": running.name()});
        }
        queue(Command::Go { step });
        return json!({"taken": true, "walk_id": view.walk_id, "step": step.name()});
    }
    if let Some(finish) = ask.get("finish") {
        if !same_walk(walk_id(finish)) {
            return json!({"taken": false, "walk_id": view.walk_id});
        }
        queue(Command::Finish);
        return json!({"taken": true, "walk_id": view.walk_id});
    }
    json!({"error": "not_understood"})
}

/// [`answer`] for a line from the socket, with the runner's last view.
pub fn answer_line(ask: &Value) -> Value {
    let view = VIEW.lock().ok().and_then(|view| view.clone());
    answer(ask, view.as_ref(), now_ms())
}

/// The runner's part: who leads, the step the app let run, and since when
/// the lamp waits for the app.
#[derive(Clone, Debug, Default)]
pub struct Lead {
    /// The switch, read as the runner starts.
    pub on: bool,
    /// The app leads now.
    pub app: bool,
    /// The lamp leads itself: the app never came, or went quiet. Kept until
    /// the app takes the lead back.
    pub lamp: bool,
    /// The step the app's last `go` runs, until it ends.
    pub permitted: Option<Step>,
    /// Since when the lamp waits for the app in quiet, by the voice's
    /// clock: set again while the lamp speaks.
    pub waiting_since_us: Option<u64>,
    /// Since when the lamp waits for the app at all ([`MOST_WAIT_US`]).
    pub waiting_from_us: Option<u64>,
    /// A redo asked by voice while the app leads: what, and when (Unix ms).
    pub asked: Option<(String, u64)>,
    /// A whole redo the app asked for is under way: not turned into an ask.
    pub by_app: bool,
}

impl Lead {
    pub fn from_environment() -> Self {
        Self {
            on: on(),
            ..Self::default()
        }
    }

    /// Who leads, for the app: `app` or `lamp`.
    pub fn controlled_by(&self) -> &'static str {
        if self.app { "app" } else { "lamp" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View {
            walk_id: Some(7),
            order: vec![
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::Touch,
                Step::HowYouSound,
            ],
            under_way: true,
            running: None,
            app_leads: true,
        }
    }

    /// lamp-0c89, 9 Dec 15:00-15:22: with the slide closed the runner never
    /// ticked, and six `start {"over":true}` were refused as not ready. The
    /// view from the walk's file answers from the voice's start: a finished
    /// walk takes `start{over}` under a new id, one under way keeps its id,
    /// none is a walk not yet dated.
    #[test]
    fn the_view_from_the_walks_file_takes_start_before_the_walk_ticks() {
        let order = [
            Step::WhereYouSit,
            Step::WhoYouAre,
            Step::Touch,
            Step::HowYouSound,
        ];
        let done = json!({"walk_id": 7, "steps": {"where_you_sit": {}, "who_you_are": {},
            "touch": {}, "how_you_sound": {}}});
        let view = view_from_progress(Some(&done), &order);
        assert_eq!(view.walk_id, Some(7));
        assert!(!view.under_way, "a finished walk: start makes a new one");
        let half = json!({"walk_id": 8, "steps": {"where_you_sit": {}}});
        let view = view_from_progress(Some(&half), &order);
        assert!(view.under_way, "under way: start keeps its id");
        let none = view_from_progress(None, &order);
        assert_eq!(none.walk_id, None);
        assert!(none.under_way);
    }

    #[test]
    fn the_apps_asks_are_answered_from_the_view_and_queued() {
        take_commands();
        assert_eq!(
            answer(&json!({"start": {}}), Some(&view()), 99),
            json!({"walk_id": 7, "order": ["where_you_sit", "who_you_are", "touch", "how_you_sound"]})
        );
        assert_eq!(
            answer(&json!({"start": {"over": true}}), Some(&view()), 99)["walk_id"],
            99
        );
        let done = View {
            under_way: false,
            ..view()
        };
        assert_eq!(
            answer(&json!({"start": {}}), Some(&done), 100)["walk_id"],
            100
        );
        let not_dated = View {
            walk_id: None,
            ..view()
        };
        assert_eq!(
            answer(&json!({"start": {}}), Some(&not_dated), 101)["walk_id"],
            101
        );
        assert_eq!(
            take_commands(),
            [
                Command::Lead { walk_id: 7 },
                Command::Over { walk_id: 99 },
                Command::Over { walk_id: 100 },
                Command::Lead { walk_id: 101 },
            ]
        );
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 7, "step": "touch"}}),
                Some(&view()),
                1
            ),
            json!({"taken": true, "walk_id": 7, "step": "touch"})
        );
        assert_eq!(take_commands(), [Command::Go { step: Step::Touch }]);
        // Another walk's, an unknown step, a step running: refused, why said.
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 6, "step": "touch"}}),
                Some(&view()),
                1
            ),
            json!({"taken": false, "walk_id": 7})
        );
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 7, "step": "dance"}}),
                Some(&view()),
                1
            )["order"]
                .as_array()
                .map(Vec::len),
            Some(4)
        );
        let busy = View {
            running: Some(Step::WhoYouAre),
            ..view()
        };
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 7, "step": "touch"}}),
                Some(&busy),
                1
            ),
            json!({"taken": false, "busy": true, "step": "who_you_are"})
        );
        // The step running itself: taken, nothing changes.
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 7, "step": "who_you_are"}}),
                Some(&busy),
                1
            )["taken"],
            true
        );
        assert_eq!(
            answer(&json!({"finish": {"walk_id": 7}}), Some(&view()), 1),
            json!({"taken": true, "walk_id": 7})
        );
        assert_eq!(
            take_commands(),
            [
                Command::Go {
                    step: Step::WhoYouAre
                },
                Command::Finish
            ]
        );
        assert!(answer(&json!({"start": {}}), None, 1)["error"].is_string());
    }
}
