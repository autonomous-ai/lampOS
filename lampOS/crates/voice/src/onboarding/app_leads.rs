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
//! The app may stop the walk (`{"walk": {"stop": {"walk_id", "reason"}}}`,
//! Mobile on #9839, 10 Dec): either reason, `closed` or `skipped`, ends it
//! for good (the owner, 11 Dec): steps not ended left for later, never
//! offered again by voice, its own line, `onboarding.done` with `skipped`.
//! Only the app's silence pauses it (below).
//!
//! The lamp never acts on its own once an app led (the owner, 10 Dec): an
//! app that led and then said nothing for [`WAIT_US`] (no `start`, `go`,
//! `stop`, or `onboarding.get`, which lamp-cloud passes on as `seen`) is
//! read as `stop closed`. Only a walk no app ever led goes on by itself: it
//! waits [`WAIT_US`] for the app's `start`, then the lamp leads it.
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

/// How long the lamp waits for the app: for its `start` once the walk
/// could begin (then the lamp leads itself), and, while it leads, for any
/// word from it (then the walk pauses, as `stop closed`).
pub const WAIT_US: u64 = 30_000_000;

/// What the lamp says when the app stops the walk to finish later
/// (`stop` `closed`), in the owner's language (`in_language::LINES`).
pub const STOPPED_CLOSED: &str = "(Say only this, nothing before or after it: \"Okay, let's finish later. Open the app when you're ready.\")";
/// What the lamp says, once, when the app stops the walk (`stop`, either
/// reason), instead of the closing, followed like it by [`CALL_GUIDE`]
/// (the owner, 11 Dec: one who cancelled by mistake still knows how to
/// call the lamp).
pub const STOPPED_SKIPPED: &str = "(Say only this, nothing before or after it: \"No problem, you can set me up again in the app any time.\")";
/// "Where you sit" asked again by the app with its four photos already
/// kept this walk (after `stop closed`): said once, the step done.
pub const PHOTOS_ALREADY: &str = "(Say only this, nothing before or after it: \"Your photos are already taken, so let's go on.\")";
/// The outcome the step a `stop` cut is told with (`onboarding.step`).
pub const STOPPED: &str = "stopped";

/// With the switch on, the walk has no "how you sound" (the owner, 11
/// Dec): where you sit, who you are, touch, then the closing, which ends
/// with this sentence (`Onboarding::closing_line`), said in the owner's
/// language (`in_language::LINES`): the call and the question in one
/// breath, never the name alone. After a stopped walk's line too
/// ([`STOPPED_SKIPPED`]).
pub const CALL_GUIDE: &str = "Whenever you need me, just say 'Hey Lamp' and then your question, like 'Hey Lamp, what time is it?'";

/// `order` as the walk runs it with the switch on (`on`): without "how you
/// sound". An older app's `go how_you_sound` is still taken, and ends it
/// done at once, nothing said or listened for.
pub fn walk_order(order: &[Step], on: bool) -> Vec<Step> {
    order
        .iter()
        .copied()
        .filter(|step| !on || *step != Step::HowYouSound)
        .collect()
}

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
    /// Stop the walk: `closed` or `skipped`, either ends it as skipped.
    Stop { skipped: bool },
    /// The app is there (its `onboarding.get`, passed on by lamp-cloud).
    Seen,
}

/// The runner's state of the walk, as the socket's thread answers from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub walk_id: Option<u64>,
    pub order: Vec<Step>,
    pub under_way: bool,
    pub running: Option<Step>,
    pub app_leads: bool,
    /// Paused by the app (`stop closed`) or by its silence.
    pub paused: bool,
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

/// Whether the app's walk is paused now, in the runner's process: the
/// walk's focus (no chat) is off while it is.
static PAUSED_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_paused_now(on: bool) {
    PAUSED_NOW.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn paused_now() -> bool {
    PAUSED_NOW.load(std::sync::atomic::Ordering::Relaxed)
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
        paused: false,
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
        // The app's `get` every 10 s: one `seen` waiting is enough.
        if command == Command::Seen && waiting.contains(&Command::Seen) {
            return;
        }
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
            // An older app's `go how_you_sound`, out of the order: taken,
            // and done at once (`walk_order`).
            .filter(|step| view.order.contains(step) || *step == Step::HowYouSound)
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
    if let Some(stop) = ask.get("stop") {
        if !same_walk(walk_id(stop)) {
            return json!({"taken": false, "walk_id": view.walk_id});
        }
        let skipped = match stop.get("reason").and_then(Value::as_str) {
            Some("closed") => false,
            Some("skipped") => true,
            _ => return json!({"taken": false, "reasons": ["closed", "skipped"]}),
        };
        queue(Command::Stop { skipped });
        return json!({"taken": true, "walk_id": view.walk_id,
            "stopped": view.running.map(Step::name)});
    }
    if ask.get("seen").is_some() {
        queue(Command::Seen);
        return json!({"seen": true});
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
    /// Since when the lamp waits for the app's `start`, by the voice's
    /// clock (a walk no app led yet).
    pub waiting_since_us: Option<u64>,
    /// When the app leading last said anything, by the voice's clock.
    pub heard_us: Option<u64>,
    /// Paused: by the app's `stop closed`, or by its silence.
    pub paused: bool,
    /// The step a `stop` cut, and when (Unix ms): told the app as
    /// `stopped` until a step runs again.
    pub stopped: Option<(Step, u64)>,
    /// The walk ended by `stop skipped`: `onboarding.done` says so.
    pub skipped: bool,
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
            paused: false,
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
        // With the switch on the order has no "how you sound"; an older
        // app's go for it is still taken.
        let order = walk_order(&view().order, true);
        assert_eq!(order, [Step::WhereYouSit, Step::WhoYouAre, Step::Touch]);
        assert_eq!(walk_order(&view().order, false), view().order);
        let no_call = View {
            order,
            ..view()
        };
        assert_eq!(
            answer(&json!({"start": {}}), Some(&no_call), 1)["order"],
            json!(["where_you_sit", "who_you_are", "touch"])
        );
        assert_eq!(
            answer(
                &json!({"go": {"walk_id": 7, "step": "how_you_sound"}}),
                Some(&no_call),
                1
            )["taken"],
            true
        );
        assert_eq!(
            take_commands(),
            [
                Command::Lead { walk_id: 7 },
                Command::Go {
                    step: Step::HowYouSound
                }
            ]
        );
        // In the same test: the queue is the process's own.
        the_apps_stop_names_the_step_it_cuts_and_seen_waits_once();
    }

    /// Mobile on #9839, 10 Dec: `stop` with `closed` or `skipped`, answered
    /// with the step it cuts; another walk's or another reason refused; the
    /// app's `get` passed on as `seen`, one waiting at most.
    fn the_apps_stop_names_the_step_it_cuts_and_seen_waits_once() {
        take_commands();
        let running = View {
            running: Some(Step::WhoYouAre),
            ..view()
        };
        assert_eq!(
            answer(
                &json!({"stop": {"walk_id": 7, "reason": "closed"}}),
                Some(&running),
                1
            ),
            json!({"taken": true, "walk_id": 7, "stopped": "who_you_are"})
        );
        assert_eq!(
            answer(
                &json!({"stop": {"walk_id": 7, "reason": "skipped"}}),
                Some(&view()),
                1
            ),
            json!({"taken": true, "walk_id": 7, "stopped": null})
        );
        assert_eq!(
            answer(
                &json!({"stop": {"walk_id": 6, "reason": "closed"}}),
                Some(&view()),
                1
            ),
            json!({"taken": false, "walk_id": 7})
        );
        assert_eq!(
            answer(
                &json!({"stop": {"walk_id": 7, "reason": "bored"}}),
                Some(&view()),
                1
            )["taken"],
            false
        );
        assert_eq!(
            answer(&json!({"seen": {}}), Some(&view()), 1),
            json!({"seen": true})
        );
        answer(&json!({"seen": {}}), Some(&view()), 1);
        assert_eq!(
            take_commands(),
            [
                Command::Stop { skipped: false },
                Command::Stop { skipped: true },
                Command::Seen,
            ]
        );
    }
}
