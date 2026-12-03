//! A developer's task uses the same durable prepare/confirm route as Voice.
//! Admission is returned before agent work; progress and final words use a
//! separate bridge channel. The original tasks topics are never rewritten.
//! No model, credential, old SDK or agent transport belongs in this module.
use crate::{Shared, feeds::Frame, services};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Semaphore, broadcast, oneshot, watch},
    task::JoinHandle,
};

pub const EVENTS_TOPIC: &str = "think/slow/events";
const MOST_JOBS: usize = 16;
const MOST_TASK_BYTES: usize = 3_000;
const MOST_ANSWER_BYTES: usize = 4_096;
const CALL_WITHIN: Duration = Duration::from_secs(2);
const POLL_EVERY: Duration = Duration::from_secs(1);
const WATCH_WITHIN: Duration = Duration::from_secs(30 * 60);
const GUARD_TRIES: usize = 3;

/// One bridge run owns its bounded watchers. A disconnected requester does
/// not cancel an accepted agent job; stopping this bridge stops its watches.
pub(crate) struct Jobs {
    slots: Arc<Semaphore>,
    stopping: watch::Sender<bool>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    nonce: AtomicU64,
}
impl Default for Jobs {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MOST_JOBS)),
            stopping: watch::Sender::new(false),
            workers: Mutex::new(Vec::new()),
            nonce: AtomicU64::new(0),
        }
    }
}
impl Jobs {
    pub(crate) async fn stop(&self) {
        self.stopping.send_replace(true);
        self.slots.close();
        let workers =
            std::mem::take(&mut *self.workers.lock().unwrap_or_else(PoisonError::into_inner));
        for worker in &workers {
            worker.abort();
        }
        for worker in workers {
            let _ = worker.await;
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    task: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Task {
    store: String,
    id: u64,
}
impl Task {
    // A recreated store can reuse a number: diagnostics name both parts.
    fn key(&self) -> String {
        format!("{}:{}", self.store, self.id)
    }
    fn event(&self, state: &str) -> Value {
        json!({"task_id": self.id.to_string(), "store": self.store, "state": state, "completion": "unverified"})
    }
    fn matches(&self, value: &Value) -> bool {
        value["store_id"] == self.store && value["task"].as_u64() == Some(self.id)
    }
}

/// Called from a bridge connection. The independent bounded worker keeps
/// tracking a confirmation whose response races the connection closing.
pub(crate) async fn service(shared: &Arc<Shared>, req: Value) -> Result<Value, String> {
    let request: Request =
        serde_json::from_value(req).map_err(|_| "expected {task: string}".to_owned())?;
    if request.task.trim().is_empty()
        || request.task.len() > MOST_TASK_BYTES
        || request
            .task
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("task must be nonblank text of at most 3000 UTF-8 bytes".to_owned());
    }
    if *shared.slow.stopping.borrow() {
        return Err("bridge is stopping".to_owned());
    }
    let permit =
        shared.slow.slots.clone().try_acquire_owned().map_err(|_| {
            "16 slow jobs are already tracked, or the bridge is stopping".to_owned()
        })?;
    // Subscribe before confirmation: an immediately completed task must
    // not disappear between admission and starting its watch.
    let step_feed = shared
        .feeds
        .topic(&shared.config.bus, "tasks/step")
        .map_err(|_| "task step subscription unavailable".to_owned())?;
    let status_feed = shared
        .feeds
        .topic(&shared.config.bus, "tasks/status")
        .map_err(|_| "task status subscription unavailable".to_owned())?;
    let (steps, _) = step_feed.join(&shared.config.bus.now());
    let (statuses, _) = status_feed.join(&shared.config.bus.now());
    let directory = shared.config.sockets.tasks.clone();
    let nonce = format!(
        "bridge-{}-{}-{}",
        std::process::id(),
        shared.session,
        shared.slow.nonce.fetch_add(1, Ordering::Relaxed)
    );
    let mut stopping = shared.slow.stopping.subscribe();
    let (answer, received) = oneshot::channel();
    let worker = tokio::spawn(async move {
        let _permit = permit;
        let _feeds = (step_feed, status_feed);
        if *stopping.borrow() {
            return;
        }
        let admission = tokio::select! {
            _ = stopping.changed() => return,
            result = admit(&directory, &request.task, &nonce) => result,
        };
        match admission {
            Ok((task, uncertain)) => {
                let response = if uncertain {
                    Err(format!(
                        "confirmation outcome unknown for {}; listen for its events before resubmitting",
                        task.key()
                    ))
                } else {
                    Ok(json!({"task_id": task.id.to_string(), "store": task.store}))
                };
                let _ = answer.send(response);
                publish_event(&task.event(if uncertain { "unknown" } else { "queued" }));
                tokio::select! {
                    _ = stopping.changed() => {},
                    _ = follow(&directory, &task, steps, statuses) => {},
                }
            }
            Err(why) => {
                let _ = answer.send(Err(why));
            }
        }
    });
    {
        let mut workers = shared
            .slow
            .workers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        workers.retain(|worker| !worker.is_finished());
        workers.push(worker);
    }
    received
        .await
        .map_err(|_| "bridge stopped before admission was known".to_owned())?
}

fn valid_store(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| {
        id.len() == 32
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
fn guard(status: &Value, nonce: &str) -> Result<Value, String> {
    let store = valid_store(&status["store_id"]).ok_or("invalid task store identity")?;
    let revision = status["revision"].as_u64().ok_or("invalid task revision")?;
    Ok(json!({"store_id": store, "revision": revision, "request_id": nonce}))
}
fn checked(value: Value) -> Result<Value, String> {
    if value["ok"] == true {
        return Ok(value);
    }
    let code = value["error"].as_str().filter(|code| {
        code.len() <= 64
            && !code.is_empty()
            && code
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    });
    Err(format!(
        "tasks refused or did not answer: {}",
        code.unwrap_or("unavailable")
    ))
}
async fn ask(path: &Path, value: &Value) -> Value {
    services::one_line(path, value, CALL_WITHIN)
        .await
        .unwrap_or(Value::Null)
}

/// Only an explicit revision conflict is retried. A missing mutation
/// response never leads to another prepare or confirm being sent blindly.
async fn admit(dir: &Path, text: &str, nonce: &str) -> Result<(Task, bool), String> {
    let public = dir.join("request.sock");
    let trusted = dir.join("voice.sock");
    let mut status = checked(ask(&public, &json!({"op":"status"})).await)?;
    let session = status["summary"]["session_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("task session unavailable")?
        .to_owned();
    let store = valid_store(&status["store_id"])
        .ok_or("invalid task store identity")?
        .to_owned();
    let mut prepared = None;
    for attempt in 0..GUARD_TRIES {
        if status["store_id"] != store || status["summary"]["session_id"] != session {
            return Err("tasks restarted before preparation".to_owned());
        }
        let reply = ask(
            &trusted,
            &json!({"op":"prepare", "guard":guard(&status, &format!("{nonce}-prepare"))?,
            "target":"lamp", "text":text}),
        )
        .await;
        if reply["ok"] == false && reply["error"] == "conflict" && attempt + 1 < GUARD_TRIES {
            status = checked(ask(&public, &json!({"op":"status"})).await)?;
            continue;
        }
        prepared = Some(checked(reply)?);
        break;
    }
    let prepared = prepared.ok_or("tasks stayed busy during preparation")?;
    if prepared["store_id"] != store {
        return Err("tasks store changed during preparation".to_owned());
    }
    let id = prepared["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("invalid prepared task id")?;
    let digest = prepared["prepared_digest"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing prepared digest")?;
    let task = Task { store, id };
    let mut current = prepared.clone();
    for attempt in 0..GUARD_TRIES {
        let reply = ask(
            &trusted,
            &json!({"op":"confirm", "guard":guard(&current, &format!("{nonce}-confirm"))?,
            "id":id, "prepared_digest":digest, "session_id":session}),
        )
        .await;
        if reply["ok"] == false && reply["error"] == "conflict" && attempt + 1 < GUARD_TRIES {
            current = checked(ask(&public, &json!({"op":"status"})).await)?;
            if current["store_id"] != task.store || current["summary"]["session_id"] != session {
                return Err("tasks restarted before confirmation".to_owned());
            }
            continue;
        }
        if reply["ok"] == false {
            return checked(reply).map(|_| (task, false));
        }
        // Transport failure, an old server or a malformed response after
        // confirm may still mean queued: retain this exact id's watch.
        let confirmed = reply["ok"] == true
            && reply["store_id"] == task.store
            && reply["id"].as_u64() == Some(id)
            && reply["queued"] == true;
        return Ok((task, !confirmed));
    }
    Err("tasks stayed busy during confirmation".to_owned())
}

fn from_tasks(frame: &Frame) -> Option<Value> {
    if frame.key.as_ref()?.0 != "tasks" {
        return None;
    }
    serde_json::from_slice(&frame.payload).ok()
}

async fn follow(
    dir: &Path,
    task: &Task,
    steps: broadcast::Receiver<Arc<Frame>>,
    statuses: broadcast::Receiver<Arc<Frame>>,
) {
    // A missing/slow optional progress reader must never hold up the durable
    // answer. Both futures belong to this watcher and are dropped on stop.
    let state = follow_state(dir, task, steps, statuses);
    tokio::pin!(state);
    tokio::select! {
        _ = &mut state => {},
        _ = follow_progress(dir, task) => state.await,
    }
}

/// The existing Tasks reader exposes the latest line, not a replay log.
/// Only the admitted store/task's working lines become developer events.
#[derive(Default)]
struct ProgressCursor {
    last: Option<(u64, u32)>,
}
impl ProgressCursor {
    fn event(&mut self, task: &Task, reply: &Value) -> Option<Value> {
        if reply["ok"] != true
            || reply["store_id"] != task.store
            || reply["id"].as_u64() != Some(task.id)
        {
            return None;
        }
        let progress = &reply["progress"];
        if progress["state"] != "working" {
            return None;
        }
        let run = progress["run"].as_u64().filter(|run| *run > 0)?;
        let changes = u32::try_from(progress["changes"].as_u64()?).ok()?;
        let at = progress["read_unix_ms"].as_u64().filter(|at| *at > 0)?;
        let key = (run, changes);
        // Reads are sequential on fresh sockets, so a different run names
        // the current Tasks instance, not an out-of-order response. Its
        // wall-clock start can be lower after a clock correction/restart.
        if self
            .last
            .is_some_and(|(last_run, last_change)| run == last_run && changes <= last_change)
        {
            return None;
        }
        let about = progress["about"].as_str()?.trim();
        if about.is_empty() {
            return None;
        }
        // Agent text is data, never a terminal control sequence or an
        // instruction. Keep whitespace, replacing other control characters.
        let about: String = about
            .chars()
            .map(|c| {
                if c.is_control() && !matches!(c, '\n' | '\r' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        if about.trim().is_empty() {
            return None;
        }
        let about = lamp_msgs::cut_whole_chars(about.trim(), MOST_ANSWER_BYTES);
        self.last = Some(key);
        let mut event = task.event("working");
        event["untrusted"] = json!(true);
        event["step"] = json!({"task":task.id, "store_id":task.store,
            "kind":"progress", "n":changes, "run":run, "tool":"",
            "at_unix_ms":at, "about":about, "untrusted":true});
        Some(event)
    }
}

async fn follow_progress(dir: &Path, task: &Task) {
    let path = dir.join("request.sock");
    let mut cursor = ProgressCursor::default();
    let mut tick = tokio::time::interval(POLL_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let reply = ask(&path, &json!({"op":"get_progress", "id":task.id})).await;
        // A product without this optional reader still completes normally.
        // Transient not_read/not_found or transport failures may recover.
        if reply["ok"] == false
            && matches!(
                reply["error"].as_str(),
                Some("progress_off" | "unsupported" | "bad_request" | "not_on_this_route")
            )
        {
            return;
        }
        if let Some(event) = cursor.event(task, &reply) {
            publish_event(&event);
        }
    }
}

async fn follow_state(
    dir: &Path,
    task: &Task,
    mut steps: broadcast::Receiver<Arc<Frame>>,
    mut statuses: broadcast::Receiver<Arc<Frame>>,
) {
    let mut tick = tokio::time::interval(POLL_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let deadline = tokio::time::Instant::now() + WATCH_WITHIN;
    let mut last_state = String::new();
    let mut failures = 0;
    loop {
        let poll = tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                let mut event = task.event("unknown");
                event["error"] = json!("tracking timed out; the agent may still be working");
                publish_event(&event);
                return;
            },
            _ = tick.tick() => true,
            step = steps.recv() => {
                if let Ok(step) = step && let Some(value) = from_tasks(&step) && task.matches(&value) {
                    let mut event = task.event("working");
                    event["step"] = value;
                    publish_event(&event);
                }
                false
            },
            status = statuses.recv() => {
                if let Ok(status) = status && let Some(value) = from_tasks(&status) {
                    value["store_id"] == task.store
                } else { false }
            },
        };
        if !poll {
            continue;
        }
        match inspect(dir, task).await {
            Ok(Some((event, done))) => {
                failures = 0;
                if done || event["state"].as_str() != Some(last_state.as_str()) {
                    last_state = event["state"].as_str().unwrap_or_default().to_owned();
                    publish_event(&event);
                }
                if done {
                    return;
                }
            }
            Ok(None) => {
                failures = 0;
            }
            Err(why) => {
                failures += 1;
                if failures >= 3 {
                    let mut event = task.event("unknown");
                    event["error"] = json!(why);
                    publish_event(&event);
                    return;
                }
            }
        }
    }
}

/// Read the newest observation itself, never assume a redacted reply
/// step contains final words. Both store identity and observation id must
/// agree across reads; an old answer from another task/store is refused.
async fn inspect(dir: &Path, task: &Task) -> Result<Option<(Value, bool)>, String> {
    let path = dir.join("request.sock");
    let detail = checked(ask(&path, &json!({"op":"get_task", "id":task.id})).await)?;
    if detail["store_id"] != task.store || detail["task"]["id"].as_u64() != Some(task.id) {
        return Err("task store or identity changed".to_owned());
    }
    let dispatch = detail["task"]["dispatch"]["state"]
        .as_str()
        .unwrap_or_default();
    match dispatch {
        "not_sent" | "cancelled" | "invalidated" => {
            let mut event = task.event(if dispatch == "cancelled" {
                "stopped"
            } else {
                "failed"
            });
            event["error"] = json!(dispatch);
            return Ok(Some((event, true)));
        }
        "uncertain" if detail["task"]["dispatch"]["code"] == "start_checking" => {
            // Tasks is checking whether the original start took effect. Keep
            // watching its durable state; never issue another start here.
            return Ok(Some((task.event("starting"), false)));
        }
        "uncertain" => {
            let mut event = task.event("unknown");
            event["error"] = json!("agent handoff outcome is uncertain; do not blindly resubmit");
            return Ok(Some((event, true)));
        }
        _ => {}
    }
    if back_at_work(&detail) {
        return Ok(Some((task.event("working"), false)));
    }
    let Some(last) = detail["observations"].as_array().and_then(|all| all.last()) else {
        return Ok(Some((
            task.event(match dispatch {
                "prepared" => "unknown",
                "queued" => "queued",
                "attempting" | "pending" => "starting",
                _ => "working",
            }),
            false,
        )));
    };
    let Some(observation_id) = last["id"].as_u64() else {
        return Err("invalid task observation".to_owned());
    };
    let digest = last["digest"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("invalid observation digest")?;
    match last["state"].as_str() {
        Some("failed" | "stopped" | "needs-input") => {
            let state = if last["state"] == "needs-input" {
                "needs_input"
            } else {
                last["state"].as_str().unwrap()
            };
            return Ok(Some((task.event(state), true)));
        }
        Some("idle") => {}
        _ => return Ok(Some((task.event("working"), false))),
    }
    let observed = checked(
        ask(
            &path,
            &json!({"op":"get_observation", "id":task.id, "observation_id":observation_id}),
        )
        .await,
    )?;
    if observed["store_id"] != task.store
        || observed["id"].as_u64() != Some(task.id)
        || observed["observation"]["id"].as_u64() != Some(observation_id)
        || observed["observation"]["digest"] != digest
        || observed["data"]["state"] != "idle"
    {
        return Err("task observation identity or state changed".to_owned());
    }
    let Some(answer) = observed["data"]["answer"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None); // Idle with no answer can mean the task has not begun.
    };
    // The observation endpoint can still return a retained older answer.
    // Re-read its owner after fetching the words: a newer observation,
    // cancellation or a resumed agent supersedes this candidate.
    let current = checked(ask(&path, &json!({"op":"get_task", "id":task.id})).await)?;
    if current["store_id"] != task.store || current["task"]["id"].as_u64() != Some(task.id) {
        return Err("task store or identity changed while reading answer".to_owned());
    }
    let newest = current["observations"]
        .as_array()
        .and_then(|all| all.last());
    if back_at_work(&current)
        || current["task"]["dispatch"] != detail["task"]["dispatch"]
        || newest.is_none_or(|newest| {
            newest["id"] != last["id"]
                || newest["digest"] != last["digest"]
                || newest["state"] != last["state"]
        })
    {
        return Ok(None);
    }
    let mut event = task.event("finished");
    event["answer"] = json!(lamp_msgs::cut_whole_chars(answer, MOST_ANSWER_BYTES));
    event["untrusted"] = json!(true);
    Ok(Some((event, true)))
}

fn back_at_work(detail: &Value) -> bool {
    detail["task"]["read"]["state"] == "failed" && detail["task"]["read"]["code"] == "working"
}

/// The bridge-made channel only; no copy is written onto the lamp bus.
pub fn publish_event(event: &Value) {
    crate::feeds::publish_made(crate::feeds::Made::ThinkSlowEvents, event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::atomic::AtomicUsize};
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::UnixListener,
    };

    const STORE: &str = "11111111111111111111111111111111";
    const OTHER: &str = "22222222222222222222222222222222";
    const SESSION: &str = "33333333333333333333333333333333";
    fn identity(mut value: Value, revision: u64) -> Value {
        value["ok"] = json!(true);
        value["store_id"] = json!(STORE);
        value["revision"] = json!(revision);
        value
    }
    fn status() -> Value {
        identity(json!({"summary":{"session_id":SESSION}}), 0)
    }
    fn prepared() -> Value {
        identity(json!({"id":42,"prepared_digest":"digest"}), 1)
    }
    fn confirmed() -> Value {
        identity(json!({"id":42,"queued":true}), 2)
    }
    fn task() -> Task {
        Task {
            store: STORE.into(),
            id: 42,
        }
    }
    fn detail(state: &str) -> Value {
        identity(
            json!({"task":{"id":42,"dispatch":{"state":"accepted"}},
            "observations":[{"id":1,"state":state,"digest":"answer-digest"}]}),
            3,
        )
    }
    fn observation(answer: &str) -> Value {
        identity(
            json!({"id":42,"observation":{"id":1,"digest":"answer-digest"},
            "data":{"state":"idle","answer":answer}}),
            3,
        )
    }

    fn progress(run: u64, changes: u32, about: &str) -> Value {
        identity(
            json!({"id":42,"progress":{"state":"working","run":run,
            "changes":changes,"read_unix_ms":12345,"about":about}}),
            3,
        )
    }

    #[test]
    fn progress_lines_are_owned_bounded_and_once_per_change_within_each_run() {
        let mut cursor = ProgressCursor::default();
        let first = progress(100, 0, "  Reading the first source  ");
        let event = cursor.event(&task(), &first).unwrap();
        assert_eq!(event["step"]["about"], "Reading the first source");
        assert_eq!(event["step"]["n"], 0);
        assert_eq!(event["step"]["kind"], "progress");
        assert_eq!(event["untrusted"], true);
        assert_eq!(event["step"]["untrusted"], true);
        assert!(cursor.event(&task(), &first).is_none());
        assert!(
            cursor
                .event(&task(), &progress(100, 2, "Comparing findings"))
                .is_some()
        );
        assert!(
            cursor
                .event(&task(), &progress(100, 1, "Older line"))
                .is_none()
        );
        assert!(
            cursor
                .event(&task(), &progress(101, 0, "After restart"))
                .is_some()
        );
        assert!(
            cursor
                .event(
                    &task(),
                    &progress(99, 0, "Restart after clock moved backward")
                )
                .is_some()
        );
        assert!(
            cursor
                .event(&task(), &progress(99, 0, "Repeated restart line"))
                .is_none()
        );
        assert!(
            cursor
                .event(&task(), &progress(99, 1, "Next line after restart"))
                .is_some()
        );
        for (path, invalid) in [
            (vec!["store_id"], json!(OTHER)),
            (vec!["id"], json!(43)),
            (vec!["ok"], json!(false)),
            (vec!["progress", "state"], json!("idle")),
            (vec!["progress", "run"], json!(0)),
            (vec!["progress", "changes"], json!(u64::MAX)),
            (vec!["progress", "read_unix_ms"], json!(0)),
            (vec!["progress", "about"], json!(null)),
            (vec!["progress", "about"], json!(" \n\t")),
        ] {
            let mut bad = progress(102, 0, "Not an owned working line");
            let mut field = &mut bad;
            for key in path {
                field = &mut field[key];
            }
            *field = invalid;
            assert!(cursor.event(&task(), &bad).is_none(), "{bad}");
        }
        let event = cursor
            .event(
                &task(),
                &progress(102, 0, &format!("\u{1b}[31m{}", "é".repeat(3000))),
            )
            .unwrap();
        let about = event["step"]["about"].as_str().unwrap();
        assert!(about.len() <= MOST_ANSWER_BYTES && !about.contains('\u{1b}'));
        assert_eq!(
            cursor.last,
            Some((102, 0)),
            "invalid samples must not consume a change"
        );
    }

    #[tokio::test]
    async fn old_or_disabled_progress_stops_only_the_optional_reader() {
        for code in [
            "progress_off",
            "unsupported",
            "bad_request",
            "not_on_this_route",
        ] {
            let calls = Arc::new(AtomicUsize::new(0));
            let seen = calls.clone();
            let mock = sockets(move |_, request| {
                assert_eq!(request, json!({"op":"get_progress","id":42}));
                seen.fetch_add(1, Ordering::Relaxed);
                json!({"ok":false,"error":code})
            })
            .await;
            tokio::time::timeout(Duration::from_secs(1), follow_progress(&mock.dir, &task()))
                .await
                .unwrap();
            assert_eq!(calls.load(Ordering::Relaxed), 1);
        }
    }

    #[tokio::test]
    async fn legacy_progress_refusal_keeps_the_final_answer_and_has_no_steps() {
        const OLD_STORE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let mock = sockets(move |_, request| {
            let mut reply = match request["op"].as_str().unwrap() {
                "get_progress" => {
                    seen.fetch_add(1, Ordering::Relaxed);
                    json!({"ok":false,"error":"bad_request",
                        "message":"Send one bounded JSON object with recognized fields."})
                }
                "get_task" => detail(if seen.load(Ordering::Relaxed) == 0 {
                    "working"
                } else {
                    "idle"
                }),
                "get_observation" => observation("Old Tasks still finishes"),
                _ => panic!("{request}"),
            };
            reply["store_id"] = json!(OLD_STORE);
            reply
        })
        .await;
        let (_steps, steps) = broadcast::channel(4);
        let (_statuses, statuses) = broadcast::channel(4);
        let mut events = crate::feeds::Made::ThinkSlowEvents.sender().subscribe();
        let watched = Task {
            store: OLD_STORE.into(),
            id: 42,
        };
        tokio::time::timeout(
            Duration::from_secs(3),
            follow(&mock.dir, &watched, steps, statuses),
        )
        .await
        .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let mut final_seen = false;
        while let Ok(frame) = events.try_recv() {
            let event: Value = serde_json::from_slice(&frame.payload).unwrap();
            if event["store"] != OLD_STORE {
                continue;
            }
            assert!(
                event.get("step").is_none() && event.get("error").is_none(),
                "{event}"
            );
            if event["state"] == "finished" {
                assert_eq!(event["answer"], "Old Tasks still finishes");
                final_seen = true;
            }
        }
        assert!(final_seen);
    }

    #[tokio::test]
    async fn stalled_progress_never_delays_final_words_and_is_cancelled() {
        let mock = sockets(|_, _| Value::Null).await;
        let dir = mock.dir.join("stalled-progress");
        std::fs::create_dir_all(&dir).unwrap();
        let listener = UnixListener::bind(dir.join("request.sock")).unwrap();
        let began_progress = Arc::new(tokio::sync::Notify::new());
        let closed_progress = Arc::new(tokio::sync::Notify::new());
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let began = began_progress.clone();
        let closed = closed_progress.clone();
        let done = finished.clone();
        let server = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (began, closed, done) = (began.clone(), closed.clone(), done.clone());
                tokio::spawn(async move {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    let request: Value = serde_json::from_str(&line).unwrap();
                    let reply = match request["op"].as_str().unwrap() {
                        "get_progress" => {
                            began.notify_one();
                            line.clear();
                            assert_eq!(reader.read_line(&mut line).await.unwrap(), 0);
                            closed.notify_one();
                            return;
                        }
                        "get_task" => detail(if done.load(Ordering::Acquire) {
                            "idle"
                        } else {
                            "working"
                        }),
                        "get_observation" => observation("Final without a progress reply"),
                        _ => panic!("{request}"),
                    };
                    reader
                        .get_mut()
                        .write_all(format!("{reply}\n").as_bytes())
                        .await
                        .unwrap();
                });
            }
        });
        let (_steps, steps) = broadcast::channel(4);
        let (statuses, status_rx) = broadcast::channel(4);
        let watched = task();
        let watcher = tokio::spawn(async move { follow(&dir, &watched, steps, status_rx).await });
        tokio::time::timeout(Duration::from_secs(1), began_progress.notified())
            .await
            .unwrap();
        finished.store(true, Ordering::Release);
        let at = std::time::Instant::now();
        statuses
            .send(Arc::new(Frame {
                at_ns: 0,
                key: Some(("tasks".into(), "test".into(), 1)),
                payload: serde_json::to_vec(&json!({"store_id":STORE})).unwrap(),
            }))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), watcher)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), closed_progress.notified())
            .await
            .unwrap();
        eprintln!(
            "slow final with stalled progress observed_ms={:.2}",
            at.elapsed().as_secs_f64() * 1000.0
        );
        server.abort();
    }

    struct Sockets {
        dir: PathBuf,
        workers: Vec<JoinHandle<()>>,
    }
    impl Drop for Sockets {
        fn drop(&mut self) {
            for worker in &self.workers {
                worker.abort();
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    async fn sockets(handler: impl Fn(bool, Value) -> Value + Send + Sync + 'static) -> Sockets {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = PathBuf::from(format!(
            "/tmp/lbs-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let handler = Arc::new(handler);
        let mut workers = Vec::new();
        for (name, trusted) in [("request.sock", false), ("voice.sock", true)] {
            let listener = UnixListener::bind(dir.join(name)).unwrap();
            let handler = handler.clone();
            workers.push(tokio::spawn(async move {
                loop {
                    let Ok((stream, _)) = listener.accept().await else {
                        return;
                    };
                    let handler = handler.clone();
                    tokio::spawn(async move {
                        let mut reader = BufReader::new(stream);
                        let mut line = String::new();
                        if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                            return;
                        }
                        let reply = handler(trusted, serde_json::from_str(&line).unwrap());
                        if reply.is_null() {
                            return;
                        } // Lost response after a possible commit.
                        let _ = reader
                            .get_mut()
                            .write_all(format!("{reply}\n").as_bytes())
                            .await;
                    });
                }
            }));
        }
        Sockets { dir, workers }
    }

    #[tokio::test]
    async fn admission_uses_only_lamp_and_exact_digest_session_and_revision() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let mock = sockets(move |trusted, request| {
            seen.lock().unwrap().push(request.clone());
            match request["op"].as_str().unwrap() {
                "status" => {
                    assert!(!trusted);
                    status()
                }
                "prepare" => {
                    assert!(trusted);
                    assert_eq!(request["target"], "lamp");
                    assert_eq!(request["text"], "Check tomorrow's weather");
                    assert_eq!(request["guard"]["store_id"], STORE);
                    assert_eq!(request["guard"]["revision"], 0);
                    prepared()
                }
                "confirm" => {
                    assert!(trusted);
                    assert_eq!(request["id"], 42);
                    assert_eq!(request["prepared_digest"], "digest");
                    assert_eq!(request["session_id"], SESSION);
                    assert_eq!(request["guard"]["revision"], 1);
                    confirmed()
                }
                other => panic!("unexpected {other}"),
            }
        })
        .await;
        let (found, uncertain) = admit(&mock.dir, "Check tomorrow's weather", "bridge-first")
            .await
            .unwrap();
        assert_eq!(found, task());
        assert!(!uncertain);
        assert_eq!(calls.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn uncertain_confirmation_is_never_resent_and_keeps_its_exact_id() {
        let confirms = Arc::new(AtomicUsize::new(0));
        let seen = confirms.clone();
        let mock = sockets(move |_, request| match request["op"].as_str().unwrap() {
            "status" => status(),
            "prepare" => prepared(),
            "confirm" => {
                seen.fetch_add(1, Ordering::Relaxed);
                Value::Null
            }
            _ => panic!(),
        })
        .await;
        assert_eq!(
            admit(&mock.dir, "task", "bridge-uncertain").await.unwrap(),
            (task(), true)
        );
        assert_eq!(confirms.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn only_explicit_revision_conflicts_retry_and_store_restart_refuses() {
        let confirms = Arc::new(AtomicUsize::new(0));
        let reads = Arc::new(AtomicUsize::new(0));
        let c = confirms.clone();
        let r = reads.clone();
        let mock = sockets(move |_, request| match request["op"].as_str().unwrap() {
            "status" => {
                if r.fetch_add(1, Ordering::Relaxed) == 0 {
                    status()
                } else {
                    identity(json!({"summary":{"session_id":SESSION}}), 2)
                }
            }
            "prepare" => prepared(),
            "confirm" => {
                if c.fetch_add(1, Ordering::Relaxed) == 0 {
                    json!({"ok":false,"error":"conflict"})
                } else {
                    assert_eq!(request["guard"]["revision"], 2);
                    confirmed()
                }
            }
            _ => panic!(),
        })
        .await;
        assert!(!admit(&mock.dir, "task", "bridge-conflict").await.unwrap().1);
        assert_eq!(confirms.load(Ordering::Relaxed), 2);
        let mock = sockets(|_, request| match request["op"].as_str().unwrap() {
            "status" => status(),
            "prepare" => {
                let mut p = prepared();
                p["store_id"] = json!(OTHER);
                p
            }
            "confirm" => panic!("must not confirm another store's task"),
            _ => panic!(),
        })
        .await;
        assert!(
            admit(&mock.dir, "task", "bridge-reset")
                .await
                .unwrap_err()
                .contains("store changed")
        );
    }

    #[tokio::test]
    async fn final_words_come_from_the_matching_observation_and_are_utf8_bounded() {
        let answer = format!("  {}  ", "đ".repeat(3000));
        let mock = sockets(move |_, request| match request["op"].as_str().unwrap() {
            "get_task" => detail("idle"),
            "get_observation" => {
                assert_eq!(request["observation_id"], 1);
                observation(&answer)
            }
            _ => panic!(),
        })
        .await;
        let (event, done) = inspect(&mock.dir, &task()).await.unwrap().unwrap();
        assert!(done);
        assert_eq!(event["task_id"], "42");
        assert_eq!(event["store"], STORE);
        assert_eq!(event["state"], "finished");
        assert_eq!(event["answer"].as_str().unwrap().len(), 4096);
        assert_eq!(event["untrusted"], true);
        assert_eq!(event["completion"], "unverified");
    }

    #[tokio::test]
    async fn nonfinished_or_blank_observations_never_carry_a_finished_answer() {
        for state in ["failed", "stopped", "needs-input", "working"] {
            let state = state.to_owned();
            let mock = sockets(move |_, request| {
                assert_eq!(request["op"], "get_task");
                detail(&state)
            })
            .await;
            let (event, _) = inspect(&mock.dir, &task()).await.unwrap().unwrap();
            assert!(event.get("answer").is_none());
            assert_ne!(event["state"], "finished");
        }
        let mock = sockets(|_, request| {
            if request["op"] == "get_task" {
                detail("idle")
            } else {
                observation(" \n ")
            }
        })
        .await;
        assert_eq!(inspect(&mock.dir, &task()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn store_task_observation_or_state_mismatch_never_returns_an_answer() {
        for wrong in ["store", "task", "observation", "digest", "state"] {
            let mock = sockets(move |_, request| {
                if request["op"] == "get_task" {
                    return detail("idle");
                }
                let mut answer = observation("other task's answer");
                match wrong {
                    "store" => answer["store_id"] = json!(OTHER),
                    "task" => answer["id"] = json!(43),
                    "observation" => answer["observation"]["id"] = json!(2),
                    "digest" => answer["observation"]["digest"] = json!("other"),
                    "state" => answer["data"]["state"] = json!("working"),
                    _ => unreachable!(),
                }
                answer
            })
            .await;
            assert!(inspect(&mock.dir, &task()).await.is_err(), "{wrong}");
        }
    }

    #[tokio::test]
    async fn resumed_replaced_or_cancelled_work_cannot_finish_an_old_answer() {
        for change in [
            "working_before",
            "working_after",
            "newest",
            "cancelled",
            "store",
        ] {
            let reads = Arc::new(AtomicUsize::new(0));
            let seen = reads.clone();
            let mock = sockets(move |_, request| {
                if request["op"] == "get_observation" {
                    assert_ne!(change, "working_before");
                    return observation("old answer");
                }
                let mut d = detail("idle");
                let after = seen.fetch_add(1, Ordering::Relaxed) > 0;
                if change == "working_before" || (change == "working_after" && after) {
                    d["task"]["read"] = json!({"state":"failed","code":"working"});
                } else if after {
                    match change {
                        "newest" => d["observations"][0]["id"] = json!(2),
                        "cancelled" => d["task"]["dispatch"]["state"] = json!("cancelled"),
                        "store" => d["store_id"] = json!(OTHER),
                        _ => {}
                    }
                }
                d
            })
            .await;
            let result = inspect(&mock.dir, &task()).await;
            if let Ok(Some((event, done))) = result {
                assert!(!done, "{change}");
                assert!(event.get("answer").is_none(), "{change}");
            }
        }
    }

    fn shared_at(dir: &Path) -> Arc<Shared> {
        let bus = lamp_bus::Bus::new(dir.join("bus")).unwrap();
        let mut paths = crate::Sockets::under(dir);
        paths.tasks = dir.to_owned();
        Arc::new(Shared {
            config: crate::Config::new(bus, paths),
            channels: Mutex::new(crate::channels::Table::new()),
            client_topics: Mutex::default(),
            rescanning: tokio::sync::Mutex::default(),
            changed: watch::Sender::new(0),
            feeds: crate::feeds::Feeds::default(),
            slow: Jobs::default(),
            session: "test".into(),
            apps: crate::apps::Apps::default(),
            lamp: "127.0.0.1:0".into(),
            connections: AtomicUsize::new(0),
        })
    }

    #[tokio::test]
    async fn start_checking_keeps_watching_through_recovery_to_final_words() {
        const RECOVERING_STORE: &str = "44444444444444444444444444444444";
        let recovered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = recovered.clone();
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = starts.clone();
        let mock = sockets(move |_, request| {
            let mut reply = match request["op"].as_str().unwrap() {
                "status" => status(),
                "prepare" => prepared(),
                "confirm" => {
                    counted.fetch_add(1, Ordering::Relaxed);
                    confirmed()
                }
                "get_task" if !seen.load(Ordering::Acquire) => identity(
                    json!({"task":{"id":42,"dispatch":{
                        "state":"uncertain","code":"start_checking"}},"observations":[]}),
                    2,
                ),
                "get_task" => detail("idle"),
                "get_observation" => observation("Recovered final answer"),
                "get_progress" => json!({"ok":false,"error":"progress_off"}),
                _ => panic!("unexpected request: {request}"),
            };
            reply["store_id"] = json!(RECOVERING_STORE);
            reply
        })
        .await;
        let shared = shared_at(&mock.dir);
        let mut events = crate::feeds::Made::ThinkSlowEvents.sender().subscribe();
        let admitted = service(&shared, json!({"task":"test recovery"}))
            .await
            .unwrap();
        assert_eq!(admitted, json!({"task_id":"42","store":RECOVERING_STORE}));
        for expected in ["starting", "finished"] {
            let event = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let frame = events.recv().await.unwrap();
                    let event: Value = serde_json::from_slice(&frame.payload).unwrap();
                    if event["store"] == RECOVERING_STORE && event["task_id"] == "42" {
                        if event["state"] == "queued" {
                            continue;
                        }
                        break event;
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(event["state"], expected, "{event}");
            if expected == "starting" {
                assert_eq!(shared.slow.slots.available_permits(), MOST_JOBS - 1);
                assert!(event.get("answer").is_none());
                recovered.store(true, Ordering::Release);
            } else {
                assert_eq!(event["answer"], "Recovered final answer");
                assert_eq!(event["untrusted"], true);
            }
        }
        assert_eq!(starts.load(Ordering::Relaxed), 1);
        shared.slow.stop().await;
        assert_eq!(shared.slow.slots.available_permits(), MOST_JOBS);
        shared.feeds.stop_all(Duration::from_secs(1)).await;
    }

    #[tokio::test]
    async fn other_uncertain_handoffs_remain_terminal_without_an_answer() {
        let mock = sockets(|_, _| {
            identity(
                json!({"task":{"id":42,"dispatch":{
                "state":"uncertain","code":"start_unknown"}},"observations":[]}),
                2,
            )
        })
        .await;
        let (event, done) = inspect(&mock.dir, &task()).await.unwrap().unwrap();
        assert!(done);
        assert_eq!(event["state"], "unknown");
        assert!(event.get("answer").is_none());
    }

    #[tokio::test]
    async fn a_silent_tasks_dependency_is_bounded_and_does_not_block_other_intake() {
        let mock = sockets(|_, _| Value::Null).await;
        let path = mock.dir.join("silent");
        std::fs::create_dir_all(&path).unwrap();
        let listener = UnixListener::bind(path.join("request.sock")).unwrap();
        let shared = shared_at(&path);
        let worker_shared = shared.clone();
        let began = std::time::Instant::now();
        let worker =
            tokio::spawn(async move { service(&worker_shared, json!({"task":"test"})).await });
        // Keep the accepted stream open without reading or answering it.
        let (_stream, _) = listener.accept().await.unwrap();
        let second = std::time::Instant::now();
        assert!(service(&shared, json!({"task":""})).await.is_err());
        let other_ms = second.elapsed().as_secs_f64() * 1000.0;
        assert!(other_ms < 250.0, "intake blocked {other_ms} ms");
        let result = tokio::time::timeout(Duration::from_secs(4), worker)
            .await
            .unwrap()
            .unwrap();
        assert!(result.unwrap_err().contains("unavailable"));
        let timeout_ms = began.elapsed().as_secs_f64() * 1000.0;
        assert!(timeout_ms >= 1900.0);
        shared.slow.stop().await;
        shared.feeds.stop_all(Duration::from_secs(1)).await;
        eprintln!(
            "slow silent Tasks deadline_ms={timeout_ms:.2} independent_intake_ms={other_ms:.2}"
        );
    }

    #[tokio::test]
    async fn tracked_jobs_are_bounded_and_shutdown_retires_every_worker() {
        let mock = sockets(|_, request| match request["op"].as_str().unwrap() {
            "status" => status(),
            "prepare" => prepared(),
            "confirm" => confirmed(),
            "get_progress" => json!({"ok":false,"error":"bad_request"}),
            "get_task" => identity(
                json!({"task":{"id":42,"dispatch":{"state":"accepted"}},"observations":[]}),
                2,
            ),
            _ => panic!(),
        })
        .await;
        let shared = shared_at(&mock.dir);
        for bad in [
            json!({"task":""}),
            json!({"task":"test","extra":true}),
            json!({"task":4}),
        ] {
            assert!(service(&shared, bad).await.is_err());
        }
        let mut timings = Vec::new();
        for _ in 0..MOST_JOBS {
            let began = std::time::Instant::now();
            assert_eq!(
                service(&shared, json!({"task":"test"})).await.unwrap(),
                json!({"task_id":"42","store":STORE})
            );
            timings.push(began.elapsed().as_secs_f64() * 1000.0);
        }
        assert!(
            service(&shared, json!({"task":"test"}))
                .await
                .unwrap_err()
                .contains("16 slow jobs")
        );
        shared.slow.stop().await;
        assert!(shared.slow.workers.lock().unwrap().is_empty());
        assert_eq!(shared.slow.slots.available_permits(), MOST_JOBS);
        assert!(
            service(&shared, json!({"task":"test"}))
                .await
                .unwrap_err()
                .contains("stopping")
        );
        shared.feeds.stop_all(Duration::from_secs(1)).await;
        eprintln!("slow admission local stub first/repeated ms: {timings:?}");
    }

    #[test]
    fn only_tasks_source_and_matching_store_task_can_supply_a_step() {
        let mut frame = Frame {
            at_ns: 0,
            payload: json!({"store_id":STORE,"task":42,"result":""})
                .to_string()
                .into_bytes(),
            key: Some(("bridge".into(), "boot".into(), 1)),
        };
        assert!(from_tasks(&frame).is_none());
        frame.key.as_mut().unwrap().0 = "tasks".into();
        let value = from_tasks(&frame).unwrap();
        assert!(task().matches(&value));
        assert!(
            !Task {
                store: OTHER.into(),
                id: 42
            }
            .matches(&value)
        );
        assert!(
            !Task {
                store: STORE.into(),
                id: 43
            }
            .matches(&value)
        );
    }
}
