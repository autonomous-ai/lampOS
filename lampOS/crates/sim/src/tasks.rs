//! `lamp-sim run DIR --tasks`: a STAND-IN for lamp-tasks, so a computer's
//! `agent.task` can be tried on the virtual lamp with the real lamp-control
//! (docs/control.md, "A task for the lamp's agent"). No agent runs: each task
//! gets two scripted steps on the virtual bus (`tasks/step`) and then ends
//! (`tasks/status`, settled `idle`), and every word it says is
//! [`STAND_IN`], so nobody takes its answer for OpenClaw's. The real agent
//! runs only on a lamp with `LAMP_TASKS_COMPUTER_TASKS=on` and OpenClaw.
//!
//! It answers lamp-control's requests as lamp-tasks does, on
//! `DIR/tasks/request.sock` (`status`, `targets`) and `DIR/tasks/app.sock`
//! (`prepare`, `confirm`), one JSON line each way.
use lamp_bus::Bus;
use lamp_msgs::{StepKind, TaskSettled, TaskStatus, TaskStep};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the stand-in says in every answer a team sees.
pub const STAND_IN: &str = "stand-in brain on the virtual lamp: no real agent ran";
/// Its store's id, as lamp-tasks names a store.
const STORE: &str = "57a7d1e0000000000000000000000000";
const SESSION: &str = "virtual-lamp";

/// Whether `lamp-sim run` was asked for the stand-in.
pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--tasks")
}

/// Whether `lamp-sim run` was told the REAL lamp-tasks runs beside it (`--tasks-outside`, the container: tools/virtual-lamp/entrypoint.sh starts it on
/// `DIR/tasks/{request,app,voice}.sock`): no stand-in then, but lamp-control is given the same `--tasks-dir`.
pub fn outside(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--tasks-outside")
}

/// Its sockets' folder, which lamp-control is given as `--tasks-dir`.
pub fn folder(lamp: &Path) -> PathBuf {
    lamp.join("tasks")
}

#[derive(Default)]
struct Store {
    revision: u64,
    next: u64,
    prepared: HashMap<u64, (String, String)>,
}

/// Serves both sockets until lamp-sim ends; the tasks' news on `bus`.
pub fn serve(folder: &Path, bus: &Bus) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let listen = |name: &str| -> io::Result<UnixListener> {
        let path = folder.join(name);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        Ok(listener)
    };
    let (public, app) = (listen("request.sock")?, listen("app.sock")?);
    let store = Arc::new(Mutex::new(Store {
        next: 1,
        ..Store::default()
    }));
    let steps = Arc::new(Mutex::new(bus.publisher_declared(
        TaskStep::TOPIC,
        &TaskStep::declaration(),
        "tasks",
    )?));
    let status = Arc::new(Mutex::new(bus.publisher_declared(
        TaskStatus::TOPIC,
        &TaskStatus::declaration(),
        "tasks",
    )?));
    loop {
        let mut idle = true;
        for (listener, on_app) in [(&public, false), (&app, true)] {
            if let Ok((stream, _)) = listener.accept() {
                idle = false;
                let (store, steps, status) = (store.clone(), steps.clone(), status.clone());
                std::thread::spawn(move || {
                    let _ = answer(stream, on_app, &store, &steps, &status);
                });
            }
        }
        if idle {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn answer(
    stream: UnixStream,
    on_app: bool,
    store: &Mutex<Store>,
    steps: &Arc<Mutex<lamp_bus::Publisher>>,
    status: &Arc<Mutex<lamp_bus::Publisher>>,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let reply = reply(&request, on_app, store, |task, text| {
        tell(task, text, steps.clone(), status.clone())
    });
    writeln!(&stream, "{reply}")
}

/// One request's answer: lamp-tasks' shapes, its route's rule (prepare and
/// confirm only on the app socket), and `started` called for a confirmed task.
fn reply(
    request: &Value,
    on_app: bool,
    store: &Mutex<Store>,
    started: impl FnOnce(u64, String),
) -> Value {
    let mut store = store.lock().expect("store");
    let refused =
        |code: &str, message: &str| json!({"ok": false, "error": code, "message": message});
    match request["op"].as_str() {
        Some("status") => json!({"ok": true, "store_id": STORE, "revision": store.revision,
            "summary": {"store_id": STORE, "revision": store.revision, "session_id": SESSION, "note": STAND_IN}}),
        Some("targets") => {
            json!({"ok": true, "targets": [{"alias": "lamp", "engine": "openclaw", "note": STAND_IN}]})
        }
        Some("prepare" | "confirm") if !on_app => {
            refused("untrusted", "This operation requires lamp-control's route.")
        }
        Some("prepare") => {
            let Some(text) = request["text"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
            else {
                return refused("bad_text", "Task text or provisioned target is not valid.");
            };
            let id = store.next;
            store.next += 1;
            store.revision += 1;
            let digest = format!("stand-in-{id}");
            store.prepared.insert(id, (digest.clone(), text.to_owned()));
            json!({"ok": true, "id": id, "prepared_digest": digest, "store_id": STORE, "revision": store.revision})
        }
        Some("confirm") => {
            let id = request["id"].as_u64().unwrap_or(0);
            match store.prepared.remove(&id) {
                Some((digest, text)) if request["prepared_digest"] == digest.as_str() => {
                    store.revision += 1;
                    started(id, text);
                    json!({"ok": true, "id": id, "queued": true, "prepared_digest": digest, "store_id": STORE, "revision": store.revision})
                }
                _ => refused(
                    "stale_confirmation",
                    "The exact prepared task needs a fresh spoken confirmation.",
                ),
            }
        }
        _ => refused(
            "not_on_this_route",
            "The stand-in answers lamp-control only.",
        ),
    }
}

/// The task's news, scripted: a call at 1 s, a reply at 2 s, the end at 3 s.
fn tell(
    task: u64,
    text: String,
    steps: Arc<Mutex<lamp_bus::Publisher>>,
    status: Arc<Mutex<lamp_bus::Publisher>>,
) {
    std::thread::spawn(move || {
        let now_ms = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        };
        let asked: String = text.chars().take(80).collect();
        let step = |n: u32, kind: StepKind, tool: &str, args: String, result: String| TaskStep {
            task,
            engine: "openclaw".to_owned(),
            n,
            at_unix_ms: now_ms(),
            kind,
            tool: tool.to_owned(),
            args,
            result,
            ok: Some(true),
            store_id: Some(STORE.to_owned()),
        };
        std::thread::sleep(Duration::from_secs(1));
        let _ = steps.lock().expect("steps").publish_json(
            lamp_ipc::monotonic_us(),
            &step(
                1,
                StepKind::Call,
                "stand_in",
                asked.clone(),
                STAND_IN.to_owned(),
            ),
        );
        std::thread::sleep(Duration::from_secs(1));
        let _ = steps.lock().expect("steps").publish_json(
            lamp_ipc::monotonic_us(),
            &step(
                2,
                StepKind::Reply,
                "",
                String::new(),
                format!("{STAND_IN}. You asked: {asked}"),
            ),
        );
        std::thread::sleep(Duration::from_secs(1));
        let _ = status.lock().expect("status").publish_json(
            lamp_ipc::monotonic_us(),
            &TaskStatus {
                store_id: STORE.to_owned(),
                run: 1,
                tasks: Vec::new(),
                unread: Vec::new(),
                settled: vec![TaskSettled {
                    task,
                    engine: "openclaw".to_owned(),
                    state: lamp_msgs::AgentState::Idle,
                    settled: true,
                    at_unix_ms: now_ms(),
                }],
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stand_in_answers_as_lamp_tasks_and_starts_only_what_was_prepared_on_the_app_socket() {
        let store = Mutex::new(Store {
            next: 1,
            ..Store::default()
        });
        let none = |_: u64, _: String| panic!("nothing starts");
        let status = reply(&json!({"op": "status"}), false, &store, none);
        assert_eq!(status["summary"]["session_id"], SESSION);
        let targets = reply(&json!({"op": "targets"}), false, &store, none);
        assert_eq!(targets["targets"][0]["engine"], "openclaw");
        // Prepare and confirm: the app socket's alone.
        let public = reply(&json!({"op": "prepare", "text": "x"}), false, &store, none);
        assert_eq!(public["ok"], false);
        let prepared = reply(
            &json!({"op": "prepare", "text": "tidy my notes"}),
            true,
            &store,
            none,
        );
        let (id, digest) = (
            prepared["id"].as_u64().unwrap(),
            prepared["prepared_digest"].clone(),
        );
        let wrong = reply(
            &json!({"op": "confirm", "id": id, "prepared_digest": "other"}),
            true,
            &store,
            none,
        );
        assert_eq!(wrong["error"], "stale_confirmation");
        // The wrong digest let it go: prepared again, then confirmed.
        let prepared = reply(
            &json!({"op": "prepare", "text": "tidy my notes"}),
            true,
            &store,
            none,
        );
        let (id, digest2) = (
            prepared["id"].as_u64().unwrap(),
            prepared["prepared_digest"].clone(),
        );
        assert_ne!(digest, digest2);
        let mut started = None;
        let confirmed = reply(
            &json!({"op": "confirm", "id": id, "prepared_digest": digest2}),
            true,
            &store,
            |task, text| started = Some((task, text)),
        );
        assert_eq!(confirmed["ok"], true);
        assert_eq!(started, Some((id, "tidy my notes".to_owned())));
    }
}
