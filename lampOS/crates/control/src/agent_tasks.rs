//! `agent.task`: a paired computer the owner granted `agent` gives the
//! lamp's own agent a task (docs/control.md, "A task for the lamp's agent").
//!
//! lamp-control asks lamp-tasks over its sockets in `dir` (the product's
//! `/run/lampos-tasks`): `status` and `targets` on the public `request.sock`,
//! then `prepare` and `confirm` on `app.sock`, where lamp-tasks knows
//! lamp-control's door by its unit (`LAMP_TASKS_COMPUTER_TASKS=on`, the
//! `Computer` route) and takes the computer's `agent` grant for the spoken
//! yes. OpenClaw or Hermes, the lamp's default. The task's steps (`tasks/step`) and its end
//! (`tasks/status`'s settled) come back as `task.progress` and `task.done`
//! to the computer that started it, and to no other.
use crate::protocol::{Error, ErrorCode};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Each round trip to lamp-tasks: its own client's deadline is 1.5 s.
const WAIT: Duration = Duration::from_secs(2);
/// The most an answer may be.
const ANSWER_MOST: u64 = 64 * 1024;
/// The most bytes of a `task.done`'s `result`, the agent's last words
/// (`lamp_msgs::TASK_STEP_MOST_ANSWER_BYTES`, as a reply step's text).
const RESULT_MOST: usize = lamp_msgs::TASK_STEP_MOST_ANSWER_BYTES;
/// The lamp's own target in lamp-tasks (`lamp_tasks::runtime::LAMP_TARGET`).
const LAMP_TARGET: &str = "lamp";
/// lamp-tasks' sockets' folder in the product (`--tasks-dir`).
pub const TASKS_DIR: &str = "/run/lampos-tasks";
/// The engines a computer's task goes to: the lamp's own agent, whichever is
/// its default (`targets`' `lamp`), told as it is. Both run through
/// lamp-tasks' same route and direct session; only OpenClaw's steps are read
/// yet, so a Hermes task has no `task.progress`.
pub const ENGINES: [&str; 2] = ["openclaw", "hermes"];
/// The most tasks whose owner is remembered: the oldest go first.
const OWNERS_MOST: usize = 256;

pub const OFF: &str = "Starting tasks from a computer is off on this lamp.";
pub const UNREACHABLE: &str = "The lamp's agent isn't reachable right now.";
pub const NOT_AN_AGENT: &str =
    "This lamp's agent isn't OpenClaw or Hermes, so it can't take a computer's task yet.";
pub const TAKEN_BACK: &str =
    "This computer's agent grant was taken back before the task started, so it didn't start.";

/// What lamp-control knows of the tasks it started: lamp-tasks' folder, and
/// which computer started each task.
#[derive(Clone)]
pub struct AgentTasks {
    dir: PathBuf,
    owners: Arc<Mutex<Owners>>,
    /// Each computer's count of times its `agent` was taken back (revoked,
    /// the grant removed, its last connection gone): a task asked before
    /// is confirmed only while the count is still the one it was asked
    /// under (the Reviewer's P2 on #9130).
    cuts: Arc<Mutex<HashMap<String, u64>>>,
}

/// What a task asked under the door's lock carries off it: the computer,
/// and its [`AgentTasks::cut`] count then.
pub struct Ticket {
    client: String,
    cut: u64,
}

/// A task as lamp-tasks names it: its store's id and its number there. A
/// store made again (its file lost or reset) counts from 1 again, so the
/// number alone could name another computer's task (Seventh's P3 on #9130).
type Key = (String, u64);

#[derive(Default)]
struct Owners {
    by_task: HashMap<Key, String>,
    order: std::collections::VecDeque<Key>,
    done: std::collections::HashSet<Key>,
    /// Each task's last `reply` step's result: its agent's last words, said
    /// with its `task.done`.
    last_reply: HashMap<Key, String>,
    /// lamp-tasks' store now, from the newest `status` or `tasks/status`:
    /// another store's tasks are forgotten.
    store: Option<String>,
}

impl Owners {
    /// The store is now `store`: every task of another is forgotten.
    fn store_is(&mut self, store: &str) {
        if self.store.as_deref() == Some(store) {
            return;
        }
        self.store = Some(store.to_owned());
        self.by_task.retain(|key, _| key.0 == store);
        self.order.retain(|key| key.0 == store);
        self.done.retain(|key| key.0 == store);
        self.last_reply.retain(|key, _| key.0 == store);
    }
}

impl AgentTasks {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            owners: Arc::default(),
            cuts: Arc::default(),
        }
    }

    /// lamp-tasks' sockets' folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The ticket of a task `client` asks now, taken while its grant is
    /// checked (under the door's lock).
    pub fn ticket(&self, client: &str) -> Ticket {
        let cuts = self.cuts.lock().expect("cuts");
        Ticket {
            client: client.to_owned(),
            cut: cuts.get(client).copied().unwrap_or(0),
        }
    }

    /// `client`'s `agent` is taken back: a task it asked that has not sent
    /// its confirm never sends it. One whose confirm is being written now is
    /// waited for, so once this returns no confirm of its goes out (one line
    /// on a connection already made: [`WAIT`] at worst; the connect is
    /// before, outside the lock).
    pub fn cut(&self, client: &str) {
        let mut cuts = self.cuts.lock().expect("cuts");
        *cuts.entry(client.to_owned()).or_insert(0) += 1;
    }

    /// Starts `text` on the lamp's own agent for the ticket's computer: its
    /// task number and engine, or why not in the lamp's words.
    pub fn start(&self, ticket: &Ticket, text: &str) -> Result<Value, Error> {
        let client = ticket.client.as_str();
        let public = self.dir.join("request.sock");
        let app = self.dir.join("app.sock");
        let unreachable = || Error::new(ErrorCode::Unavailable, UNREACHABLE);
        let status = ask(&public, &json!({"op": "status"})).map_err(|_| unreachable())?;
        let targets = ask(&public, &json!({"op": "targets"})).map_err(|_| unreachable())?;
        let Some(engine) =
            lamp_engine(&targets).filter(|engine| ENGINES.contains(&engine.as_str()))
        else {
            return Err(Error::new(ErrorCode::Refused, NOT_AN_AGENT));
        };
        let nonce = nonce();
        let prepared = ask(
            &app,
            &json!({"op": "prepare", "guard": guard(&status, format!("control-{nonce}-prepare")),
                    "text": text, "target": LAMP_TARGET}),
        )
        // No answer on the app's socket: lamp-tasks closed it, its computer
        // route being off (or no app socket at all).
        .map_err(|_| Error::new(ErrorCode::Off, OFF))?;
        let prepared = refused_or(prepared)?;
        let (Some(task), Some(digest)) = (
            prepared["id"].as_u64(),
            prepared["prepared_digest"].as_str(),
        ) else {
            return Err(unreachable());
        };
        let status = ask(&public, &json!({"op": "status"})).map_err(|_| unreachable())?;
        let session = status["summary"]["session_id"].as_str().unwrap_or_default();
        let confirm = json!({"op": "confirm", "guard": guard(&status, format!("control-{nonce}-confirm")),
                    "id": task, "prepared_digest": digest, "session_id": session});
        // The confirm goes only while the grant it was asked under stands,
        // checked and sent under `cuts`, so a revoke or a grant taken away
        // is either before it (nothing sent) or after it is sent.
        // Connected first, with its own deadline and outside `cuts`: a
        // lamp-tasks slow to accept never holds a revoke (the Reviewer's P2
        // on #9130). Under `cuts`, only the check and one line written.
        let stream = connect(&app).map_err(|_| Error::new(ErrorCode::Off, OFF))?;
        let sent = {
            let cuts = self.cuts.lock().expect("cuts");
            if cuts.get(client).copied().unwrap_or(0) != ticket.cut {
                eprintln!(
                    "lamp-control: agent.task: task {task} prepared for {client} not confirmed: its agent grant was taken back"
                );
                return Err(Error::new(ErrorCode::NoGrant, TAKEN_BACK));
            }
            write_line(stream, &confirm)
        };
        let confirmed = sent
            .and_then(answer)
            .map_err(|_| Error::new(ErrorCode::Off, OFF))?;
        refused_or(confirmed)?;
        let store = status["store_id"].as_str().unwrap_or_default();
        self.owned(store, task, client);
        eprintln!(
            "lamp-control: agent.task: task {task} started on the lamp's {engine} for {client} (its agent grant, no spoken yes)"
        );
        Ok(json!({"task": task, "engine": engine}))
    }

    /// The agent's last words on `task`, which ended: lamp-tasks' newest
    /// observation of it, `get_observation`'s `data.answer` (its route reads
    /// only a task this door confirmed), cut to [`RESULT_MOST`] bytes on a
    /// whole character. None with no answer, or when lamp-tasks can't be
    /// asked. Untrusted text, the agent's own.
    fn final_answer(&self, store: &str, task: u64) -> Option<String> {
        let app = self.dir.join("app.sock");
        let seen = ask(&app, &json!({"op": "get_task", "id": task})).ok()?;
        // Task numbers are per store: after a store replacement the same
        // number is another computer's task, so an answer from any store but
        // the one that settled this task is none (the Reviewer's P2).
        if seen["store_id"] != store {
            return None;
        }
        let newest = seen["observations"]
            .as_array()?
            .iter()
            .filter_map(|observation| observation["id"].as_u64())
            .max()?;
        let seen = ask(
            &app,
            &json!({"op": "get_observation", "id": task, "observation_id": newest}),
        )
        .ok()?;
        if seen["ok"] == false || seen["store_id"] != store {
            return None;
        }
        let answer = seen["data"]["answer"].as_str()?.trim();
        (!answer.is_empty()).then(|| lamp_msgs::cut_whole_chars(answer, RESULT_MOST).to_owned())
    }

    fn owned(&self, store: &str, task: u64, client: &str) {
        let mut owners = self.owners.lock().expect("owners");
        owners.store_is(store);
        let key = (store.to_owned(), task);
        owners.by_task.insert(key.clone(), client.to_owned());
        owners.order.push_back(key);
        while owners.order.len() > OWNERS_MOST {
            if let Some(old) = owners.order.pop_front() {
                owners.by_task.remove(&old);
                owners.done.remove(&old);
                owners.last_reply.remove(&old);
            }
        }
    }

    /// The events a bus message on `topic` makes, each with the computer it
    /// goes to: only tasks this door started, a task's end once.
    pub fn told(&self, topic: &str, payload: &Value, at: &str) -> Vec<(String, Value)> {
        let mut owners = self.owners.lock().expect("owners");
        let mut out = Vec::new();
        match topic {
            // A step names its store (lamp-tasks' `store_id`); one that
            // does not is no task's here: another topic's newest store is
            // not this step's (the Reviewer's P2 on #9130).
            "tasks/step" => {
                let (Some(task), Some(store)) =
                    (payload["task"].as_u64(), payload["store_id"].as_str())
                else {
                    return out;
                };
                // A call, a reply or an error is a step of the agent's; a
                // `prompt` (#9231's step 0, the task as handed over) is not.
                if !matches!(payload["kind"].as_str(), Some("call" | "reply" | "error")) {
                    return out;
                }
                let key = (store.to_owned(), task);
                if let Some(client) = owners.by_task.get(&key).cloned() {
                    out.push((client, progress(payload, at)));
                    if payload["kind"] == "reply"
                        && let Some(result) = payload["result"].as_str().filter(|r| !r.is_empty())
                    {
                        owners.last_reply.insert(key, result.to_owned());
                    }
                }
            }
            "tasks/status" => {
                let Some(store) = payload["store_id"].as_str() else {
                    return out;
                };
                owners.store_is(store);
                // The tasks of ours that ended now: the agent's last words
                // are asked of lamp-tasks without the lock held (two round
                // trips), only for one that finished.
                let mut ended = Vec::new();
                for settled in payload["settled"].as_array().into_iter().flatten() {
                    let Some(task) = settled["task"].as_u64() else {
                        continue;
                    };
                    let key = (store.to_owned(), task);
                    if owners.by_task.contains_key(&key) && !owners.done.contains(&key) {
                        ended.push((task, settled));
                    }
                }
                drop(owners);
                let answers: Vec<Option<String>> = ended
                    .iter()
                    .map(|(task, settled)| {
                        (settled["state"] == "idle")
                            .then(|| self.final_answer(store, *task))
                            .flatten()
                    })
                    .collect();
                let mut owners = self.owners.lock().expect("owners");
                for ((task, settled), answer) in ended.into_iter().zip(answers) {
                    let key = (store.to_owned(), task);
                    let Some(client) = owners.by_task.get(&key).cloned() else {
                        continue;
                    };
                    if owners.done.insert(key.clone()) {
                        let mut event = done(task, settled, at);
                        // lamp-tasks' answer is the agent's last words; the
                        // reply step seen on the bus (with no words since
                        // #9211, so none on a real brain) only if it gave none.
                        // Only a task that finished has a result.
                        if event["state"] == "finished"
                            && let Some(result) = answer.as_ref().or(owners.last_reply.get(&key))
                        {
                            event["result"] = json!(result);
                        }
                        out.push((client, event));
                    }
                }
            }
            _ => {}
        }
        out
    }
}

/// `task.progress` from a `tasks/step` payload: the agent's words in
/// `args` and `result`, as lamp-tasks cut them, each only when the step
/// carries some. A step with no words (#9231 puts every step on the bus
/// without them, `TaskStep::without_words`) is its number, kind, tool and
/// `ok` alone.
fn progress(step: &Value, at: &str) -> Value {
    let mut out = json!({"ev": "task.progress", "at": at, "task": step["task"], "n": step["n"],
        "kind": step["kind"], "tool": step["tool"]});
    for field in ["args", "result"] {
        if let Some(words) = step[field].as_str().filter(|words| !words.is_empty()) {
            out[field] = json!(words);
        }
    }
    if let Some(ok) = step["ok"].as_bool() {
        out["ok"] = json!(ok);
    }
    out
}

/// `task.done` from a settled task: lamp-tasks' `idle` is `finished`.
fn done(task: u64, settled: &Value, at: &str) -> Value {
    let state = match settled["state"].as_str() {
        Some("idle") => "finished",
        Some(state @ ("needs_input" | "stopped" | "failed")) => state,
        _ => "failed",
    };
    json!({"ev": "task.done", "at": at, "task": task, "state": state})
}

/// The lamp's own target's engine, from `targets`' answer.
fn lamp_engine(targets: &Value) -> Option<String> {
    targets["targets"]
        .as_array()?
        .iter()
        .find(|target| target["alias"] == LAMP_TARGET)
        .and_then(|target| target["engine"].as_str())
        .map(str::to_owned)
}

/// A mutation's guard from `status`: its store and revision, and a request
/// id of its own.
fn guard(status: &Value, request_id: String) -> Value {
    json!({"store_id": status["store_id"], "revision": status["revision"], "request_id": request_id})
}

/// lamp-tasks' answer, or its refusal in its own words.
fn refused_or(answer: Value) -> Result<Value, Error> {
    if answer["ok"] == true {
        Ok(answer)
    } else {
        Err(Error::new(
            ErrorCode::Refused,
            answer["message"]
                .as_str()
                .or_else(|| answer["error"].as_str())
                .unwrap_or("The lamp's agent refused it."),
        ))
    }
}

fn nonce() -> String {
    use ring::rand::SecureRandom as _;
    let mut bytes = [0u8; 8];
    let _ = ring::rand::SystemRandom::new().fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One request line to lamp-tasks at `socket` and its one answer line.
fn ask(socket: &Path, line: &Value) -> std::io::Result<Value> {
    send(socket, line).and_then(answer)
}

/// One request line written to lamp-tasks at `socket`: its stream, for
/// [`answer`].
fn send(socket: &Path, line: &Value) -> std::io::Result<UnixStream> {
    write_line(connect(socket)?, line)
}

/// A connection to lamp-tasks at `socket`, given up after [`WAIT`]: a Unix
/// socket's connect blocks while its listener's backlog is full, and std's
/// has no deadline of its own, so it runs on a short-lived thread.
fn connect(socket: &Path) -> std::io::Result<UnixStream> {
    let (tx, rx) = std::sync::mpsc::channel();
    let socket = socket.to_owned();
    std::thread::Builder::new()
        .name("lamp-tasks connect".into())
        .spawn(move || {
            let _ = tx.send(UnixStream::connect(&socket));
        })?;
    let stream = rx.recv_timeout(WAIT).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "lamp-tasks did not accept in time",
        )
    })??;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    Ok(stream)
}

/// One request line written on `stream` (its write deadline set): the stream, for [`answer`].
fn write_line(mut stream: UnixStream, line: &Value) -> std::io::Result<UnixStream> {
    writeln!(stream, "{line}")?;
    Ok(stream)
}

/// The one answer line on `stream`.
fn answer(stream: UnixStream) -> std::io::Result<Value> {
    let mut answer = String::new();
    BufReader::new(stream.take(ANSWER_MOST)).read_line(&mut answer)?;
    if answer.is_empty() {
        return Err(std::io::Error::other("closed with no answer"));
    }
    serde_json::from_str(&answer).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tasks_steps_and_end_go_only_to_the_computer_that_started_it_its_end_once() {
        let tasks = AgentTasks::new(PathBuf::from("/nowhere"));
        tasks.owned("s", 7, "c_aa");
        let step = json!({"task": 7, "engine": "openclaw", "n": 2, "at_unix_ms": 1, "kind": "reply",
            "tool": "", "args": "", "result": "Your notes are tidy.", "ok": true, "store_id": "s"});
        let told = tasks.told("tasks/step", &step, "2026-11-30T12:00:09Z");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, "c_aa");
        assert_eq!(told[0].1["ev"], "task.progress");
        assert_eq!(told[0].1["result"], "Your notes are tidy.");
        assert_eq!(told[0].1["ok"], true);
        // Another task's step: nobody here started it.
        assert!(
            tasks
                .told(
                    "tasks/step",
                    &json!({"task": 8, "n": 1, "store_id": "s"}),
                    "2026-11-30T12:00:09Z"
                )
                .is_empty()
        );
        let status = json!({"store_id": "s", "run": 1, "tasks": [], "unread": [],
            "settled": [{"task": 7, "engine": "openclaw", "state": "idle", "settled": true, "at_unix_ms": 5},
                        {"task": 8, "engine": "openclaw", "state": "failed", "settled": true, "at_unix_ms": 5}]});
        let told = tasks.told("tasks/status", &status, "2026-11-30T12:00:10Z");
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].0, "c_aa");
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": "2026-11-30T12:00:10Z", "task": 7, "state": "finished", "result": "Your notes are tidy."})
        );
        // Said again on the next status: not told twice.
        assert!(
            tasks
                .told("tasks/status", &status, "2026-11-30T12:00:11Z")
                .is_empty()
        );
    }

    /// Seventh's P3 on #9130: a store made again counts from 1 again, so a
    /// task is its store's and its number's: the old store's computer is
    /// never told of the new store's task 7.
    #[test]
    fn a_task_of_a_store_made_again_is_not_the_old_stores_computers() {
        let tasks = AgentTasks::new(PathBuf::from("/nowhere"));
        tasks.owned("old", 7, "c_aa");
        let settled = |store: &str| {
            json!({"store_id": store, "run": 2, "tasks": [], "unread": [],
                "settled": [{"task": 7, "engine": "openclaw", "state": "idle", "settled": true, "at_unix_ms": 5}]})
        };
        // lamp-tasks' store is new: its task 7 is nobody's here.
        assert!(
            tasks
                .told("tasks/status", &settled("new"), "2026-11-30T12:00:10Z")
                .is_empty()
        );
        let step = json!({"task": 7, "n": 1, "kind": "call", "tool": "t", "args": "", "result": "",
            "store_id": "new"});
        assert!(
            tasks
                .told("tasks/step", &step, "2026-11-30T12:00:11Z")
                .is_empty()
        );
        // And the old store's task is forgotten, not kept for its number.
        assert!(
            tasks
                .told("tasks/status", &settled("old"), "2026-11-30T12:00:12Z")
                .is_empty()
        );
        // A task of the new store started here is told.
        tasks.owned("new", 7, "c_bb");
        let told = tasks.told("tasks/step", &step, "2026-11-30T12:00:13Z");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, "c_bb");
    }

    /// The Reviewer-lead's note on #9130 (12:08): with #9231 every step is
    /// on the bus with no words, and a task's prompt is its step 0. A
    /// wordless step is told as its number, kind, tool and `ok`, with no
    /// `args` or `result`; the prompt is not told; and its `task.done` has
    /// no `result`, no reply's words having been seen.
    #[test]
    fn a_wordless_step_is_told_without_words_and_a_prompt_not_at_all() {
        let tasks = AgentTasks::new(PathBuf::from("/nowhere"));
        tasks.owned("s", 7, "c_aa");
        let at = "2026-12-01T12:00:00Z";
        let prompt = json!({"task": 7, "engine": "openclaw", "n": 0, "at_unix_ms": 1, "kind": "prompt",
            "tool": "", "args": "", "result": "", "store_id": "s"});
        assert!(tasks.told("tasks/step", &prompt, at).is_empty());
        for (n, kind, tool) in [(1, "call", "web_search"), (2, "reply", "")] {
            let step = json!({"task": 7, "engine": "openclaw", "n": n, "at_unix_ms": 1, "kind": kind,
                "tool": tool, "args": "", "result": "", "ok": true, "store_id": "s"});
            let told = tasks.told("tasks/step", &step, at);
            assert_eq!(
                told[0].1,
                json!({"ev": "task.progress", "at": at, "task": 7, "n": n, "kind": kind, "tool": tool, "ok": true})
            );
        }
        let settled = json!({"store_id": "s", "run": 1, "tasks": [], "unread": [],
            "settled": [{"task": 7, "engine": "openclaw", "state": "idle", "settled": true, "at_unix_ms": 5}]});
        let told = tasks.told("tasks/status", &settled, at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 7, "state": "finished"})
        );
    }

    /// The Reviewer's P2 on #9130: steps and statuses come on threads of
    /// their own, so the new store's task 7 may step before its store's
    /// first status is read. Its step names its store, and the old store's
    /// computer is not told of it; a step naming no store is no task's.
    #[test]
    fn a_new_stores_step_before_its_status_is_not_the_old_stores_computers() {
        let tasks = AgentTasks::new(PathBuf::from("/nowhere"));
        tasks.owned("old", 7, "c_aa");
        let step = |store: Option<&str>| {
            let mut step = json!({"task": 7, "n": 1, "kind": "reply", "tool": "", "args": "",
                "result": "the new store's private words"});
            if let Some(store) = store {
                step["store_id"] = json!(store);
            }
            step
        };
        assert!(
            tasks
                .told("tasks/step", &step(Some("new")), "2026-12-01T12:00:00Z")
                .is_empty(),
            "the new store's step went to the old store's computer"
        );
        assert!(
            tasks
                .told("tasks/step", &step(None), "2026-12-01T12:00:01Z")
                .is_empty(),
            "a step naming no store was routed"
        );
        // The old store's own step still goes to its computer.
        let told = tasks.told("tasks/step", &step(Some("old")), "2026-12-01T12:00:02Z");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, "c_aa");
    }

    /// The Reviewer's P2 on #9130: a task asked, then the computer's agent
    /// taken back while lamp-tasks is still preparing it: no confirm is
    /// sent, and the task is refused. Against a stand-in lamp-tasks whose
    /// `prepare` waits until the test lets it answer.
    #[test]
    fn a_task_whose_grant_is_taken_back_while_it_is_prepared_never_confirms() {
        use std::os::unix::net::UnixListener;
        use std::sync::mpsc;
        let dir = std::env::temp_dir().join(format!("agent-taken-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let listen = |name: &str| UnixListener::bind(dir.join(name)).unwrap();
        let (public, app) = (listen("request.sock"), listen("app.sock"));
        std::thread::spawn(move || {
            for stream in public.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str() {
                    Some("status") => json!({"ok": true, "store_id": "s", "revision": 1,
                        "summary": {"session_id": "v"}}),
                    _ => json!({"ok": true, "targets": [{"alias": "lamp", "engine": "openclaw"}]}),
                };
                writeln!(&stream, "{answer}").unwrap();
            }
        });
        let (asked_tx, asked_rx) = mpsc::channel::<String>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            for stream in app.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                // A connection closed with no line: a confirm not sent
                // (its grant taken back after the connect).
                let Ok(asked) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let op = asked["op"].as_str().unwrap_or_default().to_owned();
                asked_tx.send(op.clone()).unwrap();
                if op == "prepare" {
                    release_rx.recv().unwrap();
                    writeln!(
                        &stream,
                        "{}",
                        json!({"ok": true, "id": 3, "prepared_digest": "d"})
                    )
                    .unwrap();
                } else {
                    writeln!(&stream, "{}", json!({"ok": true, "id": 3, "queued": true})).unwrap();
                }
            }
        });
        let tasks = AgentTasks::new(dir.clone());
        let ticket = tasks.ticket("c_aa");
        let starting = {
            let tasks = tasks.clone();
            std::thread::spawn(move || tasks.start(&ticket, "tidy my notes"))
        };
        assert_eq!(asked_rx.recv_timeout(WAIT).unwrap(), "prepare");
        // The owner takes the agent grant back while it is prepared.
        tasks.cut("c_aa");
        release_tx.send(()).unwrap();
        let refused = starting.join().unwrap().unwrap_err();
        assert_eq!(refused.code, ErrorCode::NoGrant);
        assert_eq!(refused.why, TAKEN_BACK);
        assert!(
            asked_rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "a confirm was sent after the grant was taken back"
        );
        // Another computer's task, its grant standing, still starts.
        let other = tasks.ticket("c_bb");
        let starting = {
            let tasks = tasks.clone();
            std::thread::spawn(move || tasks.start(&other, "tidy my notes"))
        };
        assert_eq!(asked_rx.recv_timeout(WAIT).unwrap(), "prepare");
        release_tx.send(()).unwrap();
        assert_eq!(asked_rx.recv_timeout(WAIT).unwrap(), "confirm");
        assert_eq!(starting.join().unwrap().unwrap()["task"], 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A real brain's steps come on the bus with no words (#9211), so the
    /// agent's last words are asked of lamp-tasks when the task ends: its
    /// newest observation's answer is the `task.done`'s `result`, cut to
    /// 4096 bytes on a whole character; with no answer (or no lamp-tasks) the
    /// event has no `result`, as before.
    #[test]
    fn a_finished_tasks_done_carries_the_agents_last_words_from_lamp_tasks() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("agent-answer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = UnixListener::bind(dir.join("app.sock")).unwrap();
        let long = "\u{e9}".repeat(3000);
        let reply = long.clone();
        std::thread::spawn(move || {
            for stream in app.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let Ok(asked) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let answer = match (asked["op"].as_str(), asked["id"].as_u64()) {
                    (Some("get_task"), Some(7)) => json!({"ok": true, "store_id": "s",
                        "observations": [{"id": 1, "state": "working"}, {"id": 2, "state": "idle"}]}),
                    (Some("get_observation"), Some(7)) if asked["observation_id"] == 2 => {
                        json!({"ok": true, "store_id": "s", "data": {"state": "idle", "answer": format!("  {reply}  ")}})
                    }
                    (Some("get_task"), Some(8)) => json!({"ok": true, "store_id": "s",
                        "observations": [{"id": 1, "state": "idle"}]}),
                    (Some("get_observation"), Some(8)) => {
                        json!({"ok": true, "store_id": "s", "data": {"state": "idle", "answer": " "}})
                    }
                    // The Reviewer's repro: lamp-tasks now holds a replaced
                    // store, where task 12 is another computer's.
                    (Some("get_task"), Some(12)) => json!({"ok": true, "store_id": "new",
                        "observations": [{"id": 1, "state": "idle"}]}),
                    (Some("get_observation"), Some(12)) => {
                        json!({"ok": true, "store_id": "new", "data": {"state": "idle", "answer": "ANOTHER COMPUTER'S ANSWER"}})
                    }
                    // A store that changes between the two reads.
                    (Some("get_task"), Some(13)) => json!({"ok": true, "store_id": "s",
                        "observations": [{"id": 1, "state": "idle"}]}),
                    (Some("get_observation"), Some(13)) => {
                        json!({"ok": true, "store_id": "new", "data": {"state": "idle", "answer": "ANOTHER COMPUTER'S ANSWER"}})
                    }
                    _ => json!({"ok": false, "error": "not_on_this_route", "message": "no"}),
                };
                writeln!(&stream, "{answer}").unwrap();
            }
        });
        let tasks = AgentTasks::new(dir.clone());
        tasks.owned("s", 7, "c_aa");
        tasks.owned("s", 8, "c_aa");
        tasks.owned("s", 9, "c_aa");
        let at = "2026-12-01T12:00:00Z";
        let settled = |task: u64, state: &str| {
            json!({"store_id": "s", "run": 1, "tasks": [], "unread": [],
                "settled": [{"task": task, "engine": "openclaw", "state": state, "settled": true, "at_unix_ms": 5}]})
        };
        let told = tasks.told("tasks/status", &settled(7, "idle"), at);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, "c_aa");
        let result = told[0].1["result"].as_str().unwrap();
        assert!(
            result.len() <= RESULT_MOST && result.len() >= RESULT_MOST - 1,
            "{}",
            result.len()
        );
        assert!(
            result.chars().all(|c| c == '\u{e9}'),
            "cut on a whole character, trimmed"
        );
        // Told once.
        assert!(
            tasks
                .told("tasks/status", &settled(7, "idle"), at)
                .is_empty()
        );
        // A blank answer, or one lamp-tasks refuses: no `result`.
        let told = tasks.told("tasks/status", &settled(8, "idle"), at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 8, "state": "finished"})
        );
        let told = tasks.told("tasks/status", &settled(9, "idle"), at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 9, "state": "finished"})
        );
        // A delayed completion of the old store, read after lamp-tasks holds
        // a replaced one (on the first read, or between the two): the answer
        // is another computer's, so none.
        for task in [12, 13] {
            tasks.owned("s", task, "c_aa");
            let told = tasks.told("tasks/status", &settled(task, "idle"), at);
            assert_eq!(
                told[0].1,
                json!({"ev": "task.done", "at": at, "task": task, "state": "finished"})
            );
        }
        // A task that did not finish has no result, even with a reply step seen.
        tasks.owned("s", 11, "c_aa");
        let step = json!({"task": 11, "engine": "openclaw", "n": 1, "at_unix_ms": 1, "kind": "reply",
            "tool": "", "args": "", "result": "half an answer", "store_id": "s"});
        tasks.told("tasks/step", &step, at);
        let told = tasks.told("tasks/status", &settled(11, "failed"), at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 11, "state": "failed"})
        );
        // A task that did not finish is not asked: its words are not an answer.
        tasks.owned("s", 10, "c_aa");
        let told = tasks.told("tasks/status", &settled(10, "failed"), at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 10, "state": "failed"})
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Hermes path end to end at the door: a task starts on the lamp's
    /// own Hermes (lamp-tasks names the engine `hermes`), and when it ends
    /// the agent's last words come from its newest observation's
    /// `data.answer`, as they do for OpenClaw. A later observation with no
    /// answer hides an earlier one's (newest only).
    #[test]
    fn a_hermes_task_starts_and_its_done_carries_the_hermes_answer() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("agent-hermes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (public, app) = (
            UnixListener::bind(dir.join("request.sock")).unwrap(),
            UnixListener::bind(dir.join("app.sock")).unwrap(),
        );
        std::thread::spawn(move || {
            for stream in public.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str() {
                    Some("status") => json!({"ok": true, "store_id": "s", "revision": 1,
                        "summary": {"session_id": "v"}}),
                    _ => json!({"ok": true, "targets": [{"alias": "lamp", "engine": "hermes"}]}),
                };
                writeln!(&stream, "{answer}").unwrap();
            }
        });
        std::thread::spawn(move || {
            for stream in app.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let Ok(asked) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let answer = match (asked["op"].as_str(), asked["id"].as_u64()) {
                    (Some("prepare"), _) => json!({"ok": true, "id": 5, "prepared_digest": "d"}),
                    (Some("confirm"), _) => json!({"ok": true, "id": 5, "queued": true}),
                    (Some("get_task"), Some(5)) => {
                        json!({"ok": true, "store_id": "s",
                        "observations": [{"id": 1, "state": "idle"}]})
                    }
                    (Some("get_observation"), Some(5)) => json!({"ok": true, "store_id": "s",
                        "data": {"state": "idle", "answer": "Teal, from the Hermes notes."}}),
                    (Some("get_task"), Some(6)) => {
                        json!({"ok": true, "store_id": "s",
                        "observations": [{"id": 1, "state": "idle"}, {"id": 2, "state": "idle"}]})
                    }
                    (Some("get_observation"), Some(6)) if asked["observation_id"] == 2 => {
                        json!({"ok": true, "store_id": "s", "data": {"state": "idle", "answer": ""}})
                    }
                    (Some("get_observation"), Some(6)) => {
                        json!({"ok": true, "store_id": "s", "data": {"state": "idle", "answer": "an earlier answer"}})
                    }
                    _ => json!({"ok": false, "error": "not_on_this_route", "message": "no"}),
                };
                writeln!(&stream, "{answer}").unwrap();
            }
        });
        let tasks = AgentTasks::new(dir.clone());
        let started = tasks.start(&tasks.ticket("c_aa"), "What is my favourite colour?");
        assert_eq!(started.unwrap(), json!({"task": 5, "engine": "hermes"}));
        let at = "2026-12-01T12:00:00Z";
        let settled = |task: u64| {
            json!({"store_id": "s", "run": 1, "tasks": [], "unread": [],
                "settled": [{"task": task, "engine": "hermes", "state": "idle", "settled": true, "at_unix_ms": 5}]})
        };
        let told = tasks.told("tasks/status", &settled(5), at);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, "c_aa");
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 5, "state": "finished",
                "result": "Teal, from the Hermes notes."})
        );
        // Newest observation only: a later one with no answer hides the earlier.
        tasks.owned("s", 6, "c_aa");
        let told = tasks.told("tasks/status", &settled(6), at);
        assert_eq!(
            told[0].1,
            json!({"ev": "task.done", "at": at, "task": 6, "state": "finished"})
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lamps_engine_is_read_from_its_own_target() {
        let targets = json!({"ok": true, "targets": [{"alias": "laptop", "engine": "claude"},
            {"alias": "lamp", "engine": "openclaw", "engines": ["openclaw", "hermes"]}]});
        assert_eq!(lamp_engine(&targets).as_deref(), Some("openclaw"));
        let hermes = json!({"targets": [{"alias": "lamp", "engine": "hermes"}]});
        assert_eq!(lamp_engine(&hermes).as_deref(), Some("hermes"));
        assert_eq!(lamp_engine(&json!({"targets": []})), None);
    }

    /// The lamp's own agent is whichever engine is its default: a task starts
    /// on OpenClaw or on Hermes, the answer names the engine truthfully, and
    /// any other default is refused in the lamp's words.
    #[test]
    fn a_task_starts_on_the_lamps_own_engine_openclaw_or_hermes_and_no_other() {
        use std::os::unix::net::UnixListener;
        for (engine, starts) in [("openclaw", true), ("hermes", true), ("claude", false)] {
            let dir =
                std::env::temp_dir().join(format!("agent-engine-{engine}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (public, app) = (
                UnixListener::bind(dir.join("request.sock")).unwrap(),
                UnixListener::bind(dir.join("app.sock")).unwrap(),
            );
            std::thread::spawn(move || {
                for stream in public.incoming().flatten() {
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let asked: Value = serde_json::from_str(&line).unwrap();
                    let answer = match asked["op"].as_str() {
                        Some("status") => json!({"ok": true, "store_id": "s", "revision": 1,
                            "summary": {"session_id": "v"}}),
                        _ => json!({"ok": true, "targets": [{"alias": "lamp", "engine": engine}]}),
                    };
                    writeln!(&stream, "{answer}").unwrap();
                }
            });
            std::thread::spawn(move || {
                for stream in app.incoming().flatten() {
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let Ok(asked) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    let answer = if asked["op"] == "prepare" {
                        json!({"ok": true, "id": 5, "prepared_digest": "d"})
                    } else {
                        json!({"ok": true, "id": 5, "queued": true})
                    };
                    writeln!(&stream, "{answer}").unwrap();
                }
            });
            let tasks = AgentTasks::new(dir.clone());
            let started = tasks.start(&tasks.ticket("c_aa"), "tidy my notes");
            if starts {
                let started = started.unwrap();
                assert_eq!(started, json!({"task": 5, "engine": engine}));
            } else {
                let refused = started.unwrap_err();
                assert_eq!(refused.code, ErrorCode::Refused);
                assert_eq!(refused.why, NOT_AN_AGENT);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn with_lamp_tasks_not_running_a_task_is_refused_as_unreachable() {
        let dir = std::env::temp_dir().join(format!("agent-tasks-{}", std::process::id()));
        let tasks = AgentTasks::new(dir);
        let refused = tasks
            .start(&tasks.ticket("c_aa"), "tidy my notes")
            .unwrap_err();
        assert_eq!(refused.code, ErrorCode::Unavailable);
        assert_eq!(refused.why, UNREACHABLE);
    }
}
