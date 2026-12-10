//! Each ask of a list made by the voice's own make code, as text, on a build
//! host (#10046, the skill-quality OKR): what path made it, what it made and
//! how its tried run went, one JSON line per ask and engine, scored by
//! `tools/make-skill-eval/score.py`.
//!
//! `make_skill_eval --asks ASKS.txt --skills LAMP_SKILLS --unit UNIT
//!  --second SECOND.json [--engines hermes,openclaw] [--only f01,s02]
//!  [--jobs 4] < RELAY.key > OUT.jsonl`
//!
//! - `ASKS.txt`: `id~voice~leg~key_re~words~~mark~EXPECT` lines (kit-9851m's
//!   form); `#` lines are skipped. The words are the ask.
//! - The relay key comes on standard input, one line, and is kept only in a
//!   private folder (0700, the file 0600) for the run, removed at its end.
//!   It is never in an argument, the environment or the output.
//!
//! What is the product's own, and what stands in:
//! - **Real:** the make (`make_skill_local::make_in` by voice, request 1,
//!   the ask as the heard line and as the model's `request`), every product
//!   switch the voice unit `UNIT` sets (its `Environment=` lines, read from
//!   the file), the second route's chat from `SECOND.json` (the product's
//!   `settings/second.json`, its credential this run's key) through the
//!   relay, the route to the agent, the check (`lamp-skills pack` at
//!   `LAMP_SKILLS`) and its repairs, and lamp-tasks' own try judge
//!   (`lamp_tasks::make_try::Tries`: its plan and `judged`).
//! - **Stand-in:** lamp-tasks' sockets (its targets answer names the lamp's
//!   agent `ENGINE`); the agent's make run, answered by one call of the same
//!   relay chat on the rules the voice hands over and lamp-tasks' guide
//!   without its check (no Hermes or OpenClaw, no format.md, sdk.md or
//!   examples, no tools, no check of its own); a try's fence, a plain
//!   `python3` with a `lampos` module that counts `say`s and answers every
//!   other call with `{}` (no lamp-control, no grants held, the host's own
//!   network); lamp-skills' manage socket is absent, so nothing goes on.
use lamp_tasks::make_try::{Launch, Ran, Tries};
use lamp_voice::second_provider::net::{ChatEvent, Message};
use lamp_voice::{made_skill, make_skill_agent, make_skill_local, second_config};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The environment a child reads its run's files from.
const SECOND_ENV: &str = "MAKE_EVAL_SECOND";
const SKILLS_ENV: &str = "MAKE_EVAL_SKILLS";
const WORK_ENV: &str = "MAKE_EVAL_WORK";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--one") {
        one(&args[1..]);
    } else if let Err(why) = all(&args) {
        eprintln!("make_skill_eval: {why}");
        std::process::exit(2);
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|at| args.get(at + 1))
        .map(String::as_str)
}

/// The private folder of a run, removed whole when dropped.
struct Private(PathBuf);

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(text.as_bytes())
}

/// The unit's `Environment=KEY=VALUE` lines, quotes taken off.
fn unit_environment(unit: &str) -> Vec<(String, String)> {
    unit.lines()
        .filter_map(|line| line.trim().strip_prefix("Environment="))
        .filter_map(|pair| {
            let pair = pair.trim().trim_matches('"');
            let (key, value) = pair.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

fn all(args: &[String]) -> Result<(), String> {
    let need = |name: &str| flag(args, name).ok_or(format!("{name} is needed"));
    let asks = std::fs::read_to_string(need("--asks")?).map_err(|e| format!("--asks: {e}"))?;
    let skills = std::fs::canonicalize(need("--skills")?).map_err(|e| format!("--skills: {e}"))?;
    let unit = std::fs::read_to_string(need("--unit")?).map_err(|e| format!("--unit: {e}"))?;
    let second: Value = serde_json::from_str(
        &std::fs::read_to_string(need("--second")?).map_err(|e| format!("--second: {e}"))?,
    )
    .map_err(|e| format!("--second: {e}"))?;
    let engines: Vec<String> = flag(args, "--engines")
        .unwrap_or("hermes,openclaw")
        .split(',')
        .map(str::to_owned)
        .collect();
    let only: Vec<&str> = flag(args, "--only")
        .map(|ids| ids.split(',').collect())
        .unwrap_or_default();
    let jobs: usize = flag(args, "--jobs")
        .unwrap_or("4")
        .parse()
        .map_err(|_| "--jobs is a number")?;

    let mut key = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut key)
        .map_err(|e| format!("the key on standard input: {e}"))?;
    let key = key.trim();
    if key.is_empty() {
        return Err("no relay key on standard input".into());
    }

    let private = Private(std::env::temp_dir().join(format!("mse-{}", std::process::id())));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&private.0)
        .map_err(|e| format!("the run's folder: {e}"))?;
    let credential = private.0.join("credential");
    write_private(&credential, key).map_err(|e| format!("the credential: {e}"))?;
    let mut second = second;
    second["llm_credential_file"] = json!(credential);
    let second_path = private.0.join("second.json");
    write_private(&second_path, &second.to_string()).map_err(|e| format!("second.json: {e}"))?;
    let environment = unit_environment(&unit);
    eprintln!(
        "make_skill_eval: {} switch(es) from the unit, model {}, {} job(s)",
        environment.len(),
        second["llm_model"],
        jobs
    );

    let queue: VecDeque<(String, String, String)> = asks
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('~').collect();
            Some((fields.first()?.to_string(), fields.get(4)?.to_string()))
        })
        .filter(|(id, _)| only.is_empty() || only.contains(&id.as_str()))
        .flat_map(|(id, words)| {
            engines
                .iter()
                .map(move |engine| (id.clone(), engine.clone(), words.clone()))
        })
        .collect();
    let total = queue.len();
    let queue = Arc::new(Mutex::new(queue));
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let began = Instant::now();
    let workers: Vec<_> = (0..jobs.max(1))
        .map(|_| {
            let (queue, out, me) = (queue.clone(), out.clone(), me.clone());
            let environment = environment.clone();
            let (second_path, skills, work) =
                (second_path.clone(), skills.clone(), private.0.clone());
            std::thread::spawn(move || {
                loop {
                    let Some((id, engine, words)) = queue.lock().unwrap().pop_front() else {
                        return;
                    };
                    let started = Instant::now();
                    // ponytail: no timeout of the eval's own; the product's
                    // bounds (MAKE_WITHIN, the agent's 10 min) end a make.
                    let ran = Command::new(&me)
                        .args(["--one", &id, &engine, &words])
                        .env_clear()
                        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                        .env("HOME", std::env::var_os("HOME").unwrap_or_default())
                        .env("TMPDIR", std::env::temp_dir())
                        .envs(environment.iter().map(|(k, v)| (k, v)))
                        .env(SECOND_ENV, &second_path)
                        .env(SKILLS_ENV, &skills)
                        .env(WORK_ENV, &work)
                        .stdin(Stdio::null())
                        .output();
                    let line = match ran {
                        Ok(ran) => {
                            let mut line: Value = serde_json::from_slice(&ran.stdout)
                                .unwrap_or_else(|_| json!({"id": id, "engine": engine, "words": words, "crashed": true}));
                            line["exit"] = json!(ran.status.code());
                            line["journal"] = json!(
                                String::from_utf8_lossy(&ran.stderr)
                                    .lines()
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            );
                            line
                        }
                        Err(why) => json!({"id": id, "engine": engine, "words": words, "crashed": why.to_string()}),
                    };
                    let mut line = line;
                    line["secs"] = json!(started.elapsed().as_secs());
                    let mut out = out.lock().unwrap();
                    let _ = writeln!(out, "{line}");
                    let _ = out.flush();
                    eprintln!(
                        "make_skill_eval: {id} {engine} in {} s ({} s since start)",
                        started.elapsed().as_secs(),
                        began.elapsed().as_secs()
                    );
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
    eprintln!(
        "make_skill_eval: {total} make(s) in {} s",
        began.elapsed().as_secs()
    );
    Ok(())
}

/// The relay chat's answer to `rules`, one call: the agent's make run
/// stood in (see the top). With `guide`, lamp-tasks' guide is given before
/// the rules, without its check section (`gateway_guide`: the stand-in
/// runs no check), as the guided make's words order them.
fn stand_in(rules: &str, guide: bool) -> Result<String, String> {
    let words = match guide {
        true => format!(
            "Two files follow: {g}, how to make a lamp skill, and {r}, the skill's form and the \
             person's request. Read {g} first, then {r}, and follow both; {r} wins where they \
             differ. Then answer exactly as {r} says (the fenced blocks, or its one line when the \
             skill can't be made), and nothing else.\n\n{g}:\n\n{guide}\n\n{r}:\n\n{rules}",
            g = lamp_tasks::skill_make::GUIDE_FILE,
            r = lamp_tasks::skill_make::RULES_FILE,
            guide = lamp_tasks::skill_make::gateway_guide(),
        ),
        false => rules.to_owned(),
    };
    let chat = make_skill_local::own_chat()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let mut stream = chat
            .send(&[Message::user(words)])
            .await
            .map_err(|e| e.to_string())?;
        let mut text = String::new();
        while let Some(event) = stream.next().await.map_err(|e| e.to_string())? {
            if let ChatEvent::Text(words) = event {
                text.push_str(&words);
            }
        }
        Ok(text)
    })
}

/// A try's script run by `python3` on the host, the `lampos` module at
/// `stub` (see the top).
struct HostLaunch {
    stub: PathBuf,
}

impl Launch for HostLaunch {
    fn launch(
        &self,
        skill: &Path,
        run: &Path,
        script: &str,
        _grants: &[String],
        within: Duration,
    ) -> Result<Ran, String> {
        let said = run.join("said.txt");
        let mut child = Command::new("python3")
            .arg(skill.join(script))
            .current_dir(run)
            .env("PYTHONPATH", &self.stub)
            .env("MAKE_EVAL_SAID", &said)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("python3: {e}"))?;
        let drained = |reader: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut text = String::new();
                if let Some(mut reader) = reader {
                    let _ = reader.read_to_string(&mut text);
                }
                text
            })
        };
        let stdout = drained(
            child
                .stdout
                .take()
                .map(|r| Box::new(r) as Box<dyn Read + Send>),
        );
        let stderr = drained(
            child
                .stderr
                .take()
                .map(|r| Box::new(r) as Box<dyn Read + Send>),
        );
        let began = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(status);
            }
            if began.elapsed() > within {
                timed_out = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let lines: Vec<String> = std::fs::read_to_string(&said)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        Ok(Ran {
            code: status.and_then(|status| status.code()),
            timed_out,
            stdout: stdout.join().unwrap_or_default(),
            stderr: stderr.join().unwrap_or_default(),
            said: Some(u32::try_from(lines.len()).unwrap_or(u32::MAX)),
            said_first: lines.first().map(|line| line.chars().take(120).collect()),
        })
    }
}

/// The `lampos` module a try's script imports on the host.
const LAMPOS_STUB: &str = r#"import os


class _Any:
    def __getattr__(self, name):
        return _Any()

    def __call__(self, *args, **kwargs):
        async def answer():
            return {}

        return answer()


class Lamp(_Any):
    @classmethod
    async def local(cls, *args, **kwargs):
        return cls()

    async def say(self, text, *args, **kwargs):
        with open(os.environ["MAKE_EVAL_SAID"], "a") as said:
            said.write(" ".join(str(text).split()) + "\n")

    async def close(self):
        return None
"#;

/// lamp-tasks stood in at `dir`: its targets name `engine`; a make run is
/// [`stand_in`]; a try is lamp-tasks' own [`Tries`] on [`HostLaunch`].
/// Every line it was sent and what it answered is kept in `log`.
fn tasks_stand_in(dir: &Path, engine: &str, tries: Arc<Tries>, log: Arc<Mutex<Vec<Value>>>) {
    for name in ["request.sock", make_skill_agent::MAKE_SOCKET_NAME] {
        let listener = UnixListener::bind(dir.join(name)).expect("a stand-in socket");
        let (engine, tries, log) = (engine.to_owned(), tries.clone(), log.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                let asked: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                let op = asked["op"].as_str().unwrap_or_default().to_owned();
                let answer = match op.as_str() {
                    "targets" => {
                        json!({"ok": true, "targets": [{"alias": "lamp", "engine": engine}]})
                    }
                    "skill_make" => {
                        let _ = writeln!(stream, "{}", json!({"ok": true, "started": true}));
                        let rules = asked["rules"].as_str().unwrap_or_default();
                        match stand_in(rules, asked["guide"] == true) {
                            Ok(text) => json!({"ok": true, "answer": text}),
                            Err(why) => json!({"ok": false, "error": "run_failed", "message": why}),
                        }
                    }
                    "make_try" => tries.answer(line.as_bytes()),
                    _ => json!({"ok": false, "error": "bad_request"}),
                };
                let kept = match op.as_str() {
                    "skill_make" => json!({
                        "op": op,
                        "guide": asked["guide"],
                        "one_path": asked["one_path"],
                        "engine": asked["engine"],
                        "rules_bytes": asked["rules"].as_str().map_or(0, str::len),
                        "answer": answer,
                    }),
                    "make_try" => json!({"op": op, "name": asked["name"], "answer": answer}),
                    _ => json!({"op": op}),
                };
                log.lock().unwrap().push(kept);
                let _ = writeln!(stream, "{answer}");
            }
        });
    }
}

/// One ask made in this process: `--one ID ENGINE WORDS`; its JSON line on
/// standard output, the make's journal on standard error.
fn one(args: &[String]) {
    let (id, engine, words) = (&args[0], &args[1], &args[2]);
    let var = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let config = second_config::load_from_path(&var(SECOND_ENV))
        .and_then(|config| config.with_environment(|name| std::env::var_os(name)))
        .expect("the second route's file");
    make_skill_local::set_config(config);

    // Short: a socket's path holds 103 bytes.
    let work = var(WORK_ENV).join(format!("{id}-{engine}"));
    let tasks = work.join("t");
    let made = work.join("made");
    let stub = work.join("py");
    for dir in [&tasks, &made, &stub.join("lampos")] {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .expect("the ask's folder");
    }
    std::fs::write(stub.join("lampos").join("__init__.py"), LAMPOS_STUB).expect("the stub");
    let log = Arc::new(Mutex::new(Vec::new()));
    let tries = Arc::new(Tries {
        work: work.clone(),
        launch: Box::new(HostLaunch { stub }),
        busy: Default::default(),
    });
    tasks_stand_in(&tasks, engine, tries, log.clone());
    make_skill_agent::set_tasks_dir(tasks);

    let keeping = made_skill::Keeping {
        directory: made.clone(),
        program: var(SKILLS_ENV),
        manage: work.join("manage.sock"),
        installed: work.join("installed"),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    let told = make_skill_local::with_heard_kept(Some(words.clone()), || {
        make_skill_local::make_in(1, words, &keeping, make_skill_local::own_chat, now)
    });

    // The last skill kept, as the index names it, and its package's files.
    let index: Value = std::fs::read_to_string(made.join(made_skill::INDEX))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let entry = index
        .as_array()
        .or_else(|| index["made"].as_array())
        .and_then(|entries| entries.last().cloned())
        .unwrap_or(Value::Null);
    let mut files = BTreeMap::new();
    if let Some(package) = entry["package"].as_str() {
        let open = work.join("package");
        let _ = std::fs::create_dir_all(&open);
        let _ = Command::new("tar")
            .arg("-xf")
            .arg(made.join(package))
            .arg("-C")
            .arg(&open)
            .status();
        let mut folders = vec![open.clone()];
        while let Some(folder) = folders.pop() {
            for item in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = item.path();
                if path.is_dir() {
                    folders.push(path);
                } else if let Ok(text) = std::fs::read_to_string(&path) {
                    let name = path.strip_prefix(&open).unwrap_or(&path);
                    files.insert(name.display().to_string(), text);
                }
            }
        }
    }
    let log = log.lock().unwrap().clone();
    println!(
        "{}",
        json!({
            "id": id,
            "engine": engine,
            "words": words,
            "told": told,
            "made": entry,
            "files": files,
            "tasks": log,
        })
    );
}
