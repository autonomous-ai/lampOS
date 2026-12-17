//! What the kit's programs need on a lamp with no agent and no camera open, for `pai-sim run DIR --kit` on its own (the native bundle). The
//! container does the same in its entrypoint (tools/virtual-lamp/think-standin.mjs, with these words) and never passes `--kit`.
//!
//! - think fast: one fixed line on `DIR/tasks/think.sock`, after the 0.8 s a model takes.
//! - think slow: `DIR/tasks/{request,voice}.sock` keep a task that is queued, starting, working and, after 3 s, answered with one fixed
//!   plan, so the real bridge publishes its own `think/slow/events`. Not with `--tasks` or `--tasks-outside`, which own `request.sock`.
//! - who is there: the bus's `eyes/who`, which the kit's bridge asks (#10152), and `RUN/pai-eyes/who.sock`, which an older bridge's
//!   `robot/socket` reached (this one no longer does), answer as eyes that know nobody (tools/virtual-lamp/who-standin.mjs). Not while
//!   `--faces=who` recognises: this lamp then keeps faces, and the kit's door, which asks no pairing, is not led to them.
//! - the camera: with none asked for, `pai sim`'s still test picture ([`test_card`]), which pai-sim's stand-in eyes say on `camera/image` while
//!   the kit asks for the camera (eyes.rs `Frames::with_card`), so the kit's `camera/jpeg` shows it, and every other reader of the lamp's camera
//!   (pai-control's snapshot and stream, the voice's look) gets it too while the kit watches. The host's camera is not opened.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    os::unix::{
        fs::{DirBuilderExt as _, PermissionsExt as _},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// What `pai sim` answers think fast.
const TEXT: &str = "Time for a short walk.";
/// And think slow: as long as a lamp's plan, so what a program does with it takes as long.
const ANSWER: &str = "Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes with the lamp dimmed warm, and go to bed early.";
/// A lamp's think fast, as recorded; a refusal is at once.
const FAST: Duration = Duration::from_millis(800);
/// `pai sim`'s test picture, read from the kit's own file so that there is one copy.
const SENSES: &str = include_str!("../../../../sdk/python/src/pai/sim_senses.py");
/// The newest tasks kept.
const KEPT: u64 = 64;

/// What think slow answers while the agent is still downloading.
const COMING: &str =
    "The agent is still downloading, so it can't do this yet. Ask again in a few minutes.";

#[derive(Default)]
struct Tasks {
    /// Said in place of the stand-in plan.
    answer: Option<&'static str>,
    revision: u64,
    last: u64,
    /// id → when it was confirmed (`None`: only prepared).
    confirmed: BTreeMap<u64, Option<Instant>>,
}

fn think_fast(line: &str) -> Value {
    let text = |value: &Value, most: usize| value.as_str().is_some_and(|s| s.len() <= most);
    let good = serde_json::from_str::<Value>(line).is_ok_and(|ask| {
        ask.as_object().is_some_and(|map| {
            map.keys()
                .all(|key| ["prompt", "system", "persona"].contains(&key.as_str()))
        }) && text(&ask["prompt"], 8192)
            && !ask["prompt"].as_str().unwrap_or_default().trim().is_empty()
            && (ask["system"].is_null() || text(&ask["system"], 4096))
            && ask.get("persona").is_none_or(Value::is_boolean)
    });
    if good {
        json!({"text": TEXT})
    } else {
        json!({"error": "invalid_request"})
    }
}

/// A task by its age: queued, then starting, then working, then idle with its answer.
fn detail(id: u64, confirmed: Option<Instant>) -> Value {
    let age = confirmed.map(|at| at.elapsed().as_millis());
    let state = match age {
        None => "prepared",
        Some(0..500) => "queued",
        Some(500..1500) => "pending",
        Some(_) => "accepted",
    };
    let observations = match age {
        Some(1500..3000) => json!([{"id": 1, "digest": "working", "state": "working"}]),
        Some(3000..) => json!([{"id": 2, "digest": "answered", "state": "idle"}]),
        _ => json!([]),
    };
    json!({"task": {"id": id, "dispatch": {"state": state}}, "observations": observations})
}

fn task(tasks: &Mutex<Tasks>, line: &str) -> Value {
    let bad = json!({"ok": false, "error": "bad_request"});
    let Ok(ask) = serde_json::from_str::<Value>(line) else {
        return bad;
    };
    let Ok(mut tasks) = tasks.lock() else {
        return bad;
    };
    let id = ask["id"].as_u64().unwrap_or(0);
    let known = tasks.confirmed.get(&id).copied();
    let mut reply = match (ask["op"].as_str().unwrap_or_default(), known) {
        ("status", _) => json!({"summary": {"session_id": "stand-in"}}),
        ("targets", _) => json!({"targets": [{"alias": "lamp", "engine": "stand-in"}]}),
        ("list" | "work_list", _) => json!({"tasks": []}),
        ("prepare", _) => {
            tasks.revision += 1;
            tasks.last += 1;
            let new = tasks.last;
            tasks.confirmed.insert(new, None);
            tasks.confirmed.retain(|&kept, _| kept + KEPT > new);
            json!({"id": new, "prepared_digest": format!("stand-in-{new}")})
        }
        ("confirm", Some(at))
            if ask["prepared_digest"].as_str() == Some(&format!("stand-in-{id}")) =>
        {
            tasks.revision += 1;
            tasks
                .confirmed
                .insert(id, at.or_else(|| Some(Instant::now())));
            json!({"id": id, "queued": true})
        }
        ("confirm", _) => return bad,
        ("get_task", Some(at)) => detail(id, at),
        ("get_observation", Some(at))
            if detail(id, at)["observations"][0]["id"] == ask["observation_id"]
                && ask["observation_id"].is_u64() =>
        {
            json!({"id": id, "observation": {"id": 2, "digest": "answered"}, "data": {"state": "idle", "answer": tasks.answer.unwrap_or(ANSWER)}})
        }
        ("get_task" | "get_observation", _) => return json!({"ok": false, "error": "not_found"}),
        _ => {
            return json!({"ok": false, "error": "bad_request", "message": "the virtual lamp has no agent: only a think slow task is stood in for"});
        }
    };
    reply["ok"] = json!(true);
    reply["store_id"] = json!("57a7d1e0000000000000000000000001");
    reply["revision"] = json!(tasks.revision);
    reply
}

/// One JSON line in, one out; a line over `most` bytes is refused.
fn answer(stream: UnixStream, most: u64, say: &dyn Fn(&str) -> Value) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(most + 1)).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let reply = if line.len() as u64 > most {
        json!({"ok": false, "error": "request_too_large"})
    } else {
        say(line.trim_end())
    };
    if reply.get("text").is_some() {
        thread::sleep(FAST);
    }
    writeln!(&stream, "{reply}")
}

fn serve(
    socket: PathBuf,
    most: u64,
    say: impl Fn(&str) -> Value + Send + Sync + 'static,
) -> io::Result<()> {
    match fs::remove_file(&socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    let say = Arc::new(say);
    thread::Builder::new()
        .name("kit stand-in".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let say = Arc::clone(&say);
                // A client that goes away is its own affair.
                thread::spawn(move || drop(answer(stream, most, say.as_ref())));
            }
        })?;
    Ok(())
}

/// Think slow while the agent downloads: every task is answered with [`COMING`].
pub fn tasks_while_coming(folder: &Path) -> io::Result<()> {
    let tasks = Arc::new(Mutex::new(Tasks {
        answer: Some(COMING),
        ..Tasks::default()
    }));
    for name in ["request.sock", "voice.sock"] {
        let tasks = Arc::clone(&tasks);
        serve(folder.join(name), 65536, move |line| task(&tasks, line))?;
    }
    Ok(())
}

/// Think fast, and with `slow` think slow, in `folder` (made private).
pub fn think(folder: &Path, slow: bool) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    serve(folder.join("think.sock"), 16384, think_fast)?;
    if slow {
        let tasks = Arc::new(Mutex::new(Tasks::default()));
        for name in ["request.sock", "voice.sock"] {
            let tasks = Arc::clone(&tasks);
            serve(folder.join(name), 65536, move |line| task(&tasks, line))?;
        }
    }
    Ok(())
}

fn who_answer(line: &str) -> Value {
    let Ok(ask) = serde_json::from_str::<Value>(line) else {
        return json!({"error": "not_json"});
    };
    if ask["who"] == true {
        json!({"who": null})
    } else if ask["list"] == true {
        json!({"people": []})
    } else {
        json!({"error": "the virtual lamp keeps no faces"})
    }
}

/// `eyes/who` for the kit: eyes that know nobody, on the run's bus (the developer's own processes, `pai_bus::Writer::same_user`) and
/// in the kit's own run folder.
pub fn who(run: &Path, bus_root: &Path) -> io::Result<()> {
    who_on_bus(bus_root)?;
    serve(run.join("pai-eyes/who.sock"), 4096, who_answer)
}

/// `eyes/who` on `bus_root` alone, eyes that know nobody, on a thread of its own until the bus ends. `pai-sim kit-who BUS` runs it
/// for the virtual lamp, whose entrypoint starts the kit's bridge itself.
pub fn who_on_bus(bus_root: &Path) -> io::Result<thread::JoinHandle<()>> {
    let bus = pai_bus::Bus::new(bus_root)?;
    let mut eyes = pai_bus::service::Server::bind_private(
        &bus,
        pai_msgs::known::WHO_SERVICE,
        pai_msgs::known::WHO_TYPE,
        "eyes",
        &[pai_bus::Writer::same_user()],
    )?;
    thread::Builder::new()
        .name("kit eyes/who".into())
        .spawn(move || {
            while let Ok(call) = eyes.recv(Duration::from_secs(1)) {
                let Some(call) = call else { continue };
                let answer = who_answer(&call.body.to_string());
                let _ = eyes.reply(call, Ok(answer));
                eyes.forget_kept();
            }
        })
}

/// The test picture's bytes: `CARD` in `sim_senses.py`, base64 in quoted pieces.
fn card() -> Option<Vec<u8>> {
    let (_, from) = SENSES.split_once("\nCARD = (")?;
    let (body, _) = from.split_once("\n)")?;
    let mut bytes = Vec::new();
    let (mut bits, mut have) = (0u32, 0u32);
    for c in body.split('"').skip(1).step_by(2).flat_map(str::bytes) {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(six);
        have += 6;
        if have >= 8 {
            have -= 8;
            bytes.push((bits >> have) as u8);
        }
    }
    Some(bytes)
}

/// The test picture's bytes, for pai-sim's stand-in eyes (eyes.rs `start`): with `--kit` and no camera asked for (no `--camera`,
/// `--camera=always` or MuJoCo head camera; with `--page`, while no page holds a camera), they say it on `camera/image` as their own frame
/// while the kit asks for the camera, and remove it the moment it stops asking. It is then the simulated lamp's camera picture for every
/// reader of `camera/image`, pai-control's snapshot and stream and the voice's look as much as the kit's `camera/jpeg`, while the kit
/// watches; the lamp's own picture file (`DIR/sight.jpg`) stays unwritten, as with its camera off.
pub fn test_card() -> io::Result<Vec<u8>> {
    card().ok_or_else(|| io::Error::other("the test picture is not readable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(socket: &Path, line: &str) -> Value {
        let mut stream = UnixStream::connect(socket).unwrap();
        writeln!(stream, "{line}").unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        serde_json::from_str(&reply).unwrap()
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lsk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn think_fast_answers_after_a_models_time_and_refuses_at_once() {
        let dir = folder("fast");
        think(&dir, false).unwrap();
        let socket = dir.join("think.sock");
        let began = Instant::now();
        assert_eq!(ask(&socket, r#"{"prompt":"hi"}"#), json!({"text": TEXT}));
        assert!(began.elapsed() >= FAST);
        assert_eq!(
            ask(&socket, r#"{"prompt":" "}"#),
            json!({"error": "invalid_request"})
        );
        assert!(!dir.join("request.sock").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_think_slow_task_is_answered_after_three_seconds() {
        let dir = folder("slow");
        think(&dir, true).unwrap();
        let (public, trusted) = (dir.join("request.sock"), dir.join("voice.sock"));
        assert_eq!(ask(&public, r#"{"op":"status"}"#)["ok"], true);
        let made = ask(&public, r#"{"op":"prepare"}"#);
        let id = made["id"].as_u64().unwrap();
        let digest = made["prepared_digest"].as_str().unwrap();
        let confirm = format!(r#"{{"op":"confirm","id":{id},"prepared_digest":"{digest}"}}"#);
        assert_eq!(ask(&trusted, &confirm)["queued"], true);
        let get = format!(r#"{{"op":"get_task","id":{id}}}"#);
        assert_eq!(ask(&public, &get)["task"]["dispatch"]["state"], "queued");
        thread::sleep(Duration::from_millis(3100));
        assert_eq!(ask(&public, &get)["observations"][0]["state"], "idle");
        let observed = format!(r#"{{"op":"get_observation","id":{id},"observation_id":2}}"#);
        assert_eq!(ask(&public, &observed)["data"]["answer"], ANSWER);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_eyes_stand_in_knows_nobody_and_keeps_nothing() {
        let run = folder("who");
        fs::create_dir_all(run.join("pai-eyes")).unwrap();
        // Short: a socket's whole path on a Mac.
        let bus_root = std::env::temp_dir().join(format!("lsk{}", std::process::id()));
        let _ = fs::remove_dir_all(&bus_root);
        who(&run, &bus_root).unwrap();
        let socket = run.join("pai-eyes/who.sock");
        assert_eq!(ask(&socket, r#"{"who":true}"#), json!({"who": null}));
        assert_eq!(ask(&socket, r#"{"list":true}"#), json!({"people": []}));
        let refused = ask(&socket, r#"{"remember":"A"}"#);
        assert_eq!(refused["error"], "the virtual lamp keeps no faces");
        // On the bus, as the kit's bridge asks (#10152).
        let on_bus = |body: Value| {
            pai_ipc::eyes_who::ask(&bus_root, "bridge", &body, Duration::from_secs(5)).unwrap()
        };
        assert_eq!(on_bus(json!({"list": true})), json!({"people": []}));
        assert_eq!(on_bus(json!({"who": true})), json!({"who": null}));
        let _ = fs::remove_dir_all(&bus_root);
        // `pai-sim kit-who BUS`, the virtual lamp's: the bus alone.
        let alone = std::env::temp_dir().join(format!("lsw{}", std::process::id()));
        let _ = fs::remove_dir_all(&alone);
        who_on_bus(&alone).unwrap();
        let asked = pai_ipc::eyes_who::ask(
            &alone,
            "bridge",
            &json!({"who": true}),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(asked, json!({"who": null}));
        let _ = fs::remove_dir_all(&alone);
        let container = include_str!("../../../tools/virtual-lamp/who-standin.mjs");
        assert!(container.contains(refused["error"].as_str().unwrap()));
        fs::remove_dir_all(&run).unwrap();
    }

    #[test]
    fn the_words_are_the_containers_stand_ins() {
        let container = include_str!("../../../tools/virtual-lamp/think-standin.mjs");
        assert!(container.contains(TEXT));
        let joined = container.replace("'\n  + '", "");
        assert!(joined.contains(ANSWER));
    }

    /// The card is a frame every reader of `camera/image` takes: a whole JPEG with its size in a baseline frame
    /// header (pai-control takes only a sequential one, as a camera's), small enough for any.
    #[test]
    fn the_test_card_is_a_whole_baseline_jpeg_with_its_size() {
        let card = test_card().unwrap();
        assert!(card.starts_with(&[0xff, 0xd8]) && card.ends_with(&[0xff, 0xd9]));
        assert!(card.len() < 64 * 1024);
        assert_eq!(pai_eyes::camera_image::jpeg_size(&card), Some((320, 240)));
        // The frame header's marker, as pai-control reads it (`camera_topic::sequential`): SOF0 or SOF1.
        let mut at = 2usize;
        let marker = loop {
            let &[0xff, marker, high, low] = &card[at..at + 4] else {
                panic!("not a segment at {at}");
            };
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                break marker;
            }
            assert_ne!(marker, 0xda, "no frame header before the scan");
            at += 2 + usize::from(u16::from_be_bytes([high, low]));
        };
        assert!(matches!(marker, 0xc0 | 0xc1), "{marker:x}");
    }
}
