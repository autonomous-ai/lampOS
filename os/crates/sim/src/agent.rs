//! `lamp-sim run DIR --agent`: the lamp's real agent on the virtual lamp, as
//! the container's `--full` image runs it: the model forwarder, OpenClaw's
//! gateway and lamp-tasks (built with `sim-paths`), on the developer's relay
//! key. Without the key, or without a part, the stand-in answers (tasks.rs).
//!
//! With --kit the agent uses lamp-mcp on this simulator’s loopback bridge.
//!
//! There is no container here: the agent runs as the developer. So its
//! built-in tools are an ALLOW list ([`TOOLS`]) with no command, file or
//! browser tool, and the key reaches the forwarder alone, on its standard
//! input: never an argument, a file, a log or another part's environment.
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The tools the agent has here; everything else OpenClaw offers is refused.
pub const TOOLS: [&str; 4] = ["bundle-mcp", "web_search", "web_fetch", "session_status"];
/// No host uploads, skill removal or volume changes for a simulated agent.
const DENIED: [&str; 3] = [
    "lamp__lamp_upload_sound",
    "lamp__lamp_skill_remove",
    "lamp__lamp_volume",
];
/// The forwarder's and the gateway's loopback ports, as lamp-tasks and the
/// product's settings name them. Taken (another virtual lamp, your own
/// OpenClaw), this lamp takes free ones and tells every part.
const PORTS: [u16; 2] = [7741, 18789];
/// The product's own OpenClaw settings: the model provider is taken from it.
const PRODUCT: &str = include_str!("../../tasks/src/openclaw_config_today.json");
const TARGETS: &str = r#"{"version":1,"targets":{"lamp":{"machine_id":"0123456789abcdef0123456789abcdef","project":"~/harnesses/lamp-tasks/lamp","engine":"openclaw"}}}"#;
/// The app'"'"'s choice of the lamp'"'"'s default engine, as lamp-tasks keeps it (`tasks/src/runtime.rs`, `ENGINE_DEFAULT_FILE`). The
/// product'"'"'s first engine for a new home is Hermes, and the sim runs only OpenClaw'"'"'s gateway, so its own lamp-tasks is told, as the
/// app would, that OpenClaw is the default. Written at every start into the store folder, as the `--dir` below names it.
const ENGINE_DEFAULT: (&str, &str) = (
    "engine-default.json",
    r#"{"version":1,"engine":"openclaw"}"#,
);
/// lamp-tasks insists on a Harness program: this one is signed in to nothing.
const HARNESS: &str = "#!/bin/sh\necho '{\"signedIn\":false}'\n";

/// What the agent reads about the lamp's tools, in its work folder.
const LAMP_GUIDE: &str = "
## The lamp (lamp-mcp: the lamp's body here)
You are the lamp's brain; the lamp's body is reached through the MCP tools of the `lamp` server:
- To say something out loud, call `lamp__lamp_say` with the words. There is no speech provider for the `tts` tool: never use it.
- Use `lamp__lamp_light` for the ring or `lamp__lamp_gesture` for a named gesture.
- Report an unavailable tool honestly. Never retry an action in a loop.
- Do small, natural things, only what the task asks: never move, light up or speak on your own.
";

/// Whether `lamp-sim run` was asked for the real agent.
pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--agent")
}

/// Everything the three parts need, checked before anything starts.
pub struct Plan {
    forwarder: PathBuf,
    tasks: PathBuf,
    openclaw: PathBuf,
    /// The venv's `bin` that has `pai` and `lamp-mcp`, when there is one.
    lamp_tools: Option<PathBuf>,
    path: OsString,
    key: String,
    /// The forwarder's and the gateway's ports here ([`PORTS`] when free).
    ports: [u16; 2],
    /// `relay.url`'s DeepSeek base, when the developer gave one: the forwarder sends the key there, not to the company relay.
    relay_base: Option<String>,
    /// The mark native-sim.sh keeps (its fetcher's pid) while OpenClaw is still downloading.
    coming: Option<PathBuf>,
}

/// Where OpenClaw's package tree is: `LAMP_SIM_AGENT_DIR`, else
/// `$XDG_CACHE_HOME` or `$HOME/.cache`, under `lampos-sim/agent`.
fn packages(environment: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |name: &str| {
        environment(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("LAMP_SIM_AGENT_DIR").or_else(|| {
        let cache =
            absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".cache")));
        cache.map(|cache| cache.join("lampos-sim/agent"))
    })
}

/// The agent's model goes where the voice's does: the company relay, or `relay.url`'s DeepSeek base when the developer names another
/// (the forwarder then sends the key there). A bad address is said, not worked around: the key would go to it.
fn relay_base_of(url: Option<&str>) -> Result<Option<String>, String> {
    match url {
        None => Ok(None),
        Some(url) if crate::real_voice::service_url_ok(url) => {
            Ok(Some(crate::real_voice::relay_deepseek(url)))
        }
        Some(_) => Err(
            "relay.url must be an https:// address with a host and no ? # or @ (your relay key is sent there)"
                .to_owned(),
        ),
    }
}

/// The plan, or why the real agent cannot run, in words that carry no key.
pub fn plan(bin: &Path, environment: &dyn Fn(&str) -> Option<OsString>) -> Result<Plan, String> {
    let file = crate::keys::path_from(environment);
    let keys = crate::keys::load(environment, file.as_deref()).map_err(|e| e.to_string())?;
    let key = keys
        .relay
        .as_ref()
        .ok_or("no relay key (put LAMP_RELAY_KEY=... in .env)")?
        .expose()
        .to_owned();
    let relay_base = relay_base_of(keys.relay_url.as_ref().map(|url| url.expose().trim()))?;
    let part = |name: &str| {
        let path = bin.join(name);
        path.is_file()
            .then_some(path)
            .ok_or_else(|| format!("{name} is not beside lamp-sim"))
    };
    let (forwarder, tasks) = (part("lamp-forwarder")?, part("lamp-tasks")?);
    let packages = packages(environment).ok_or("no home folder")?;
    let openclaw = packages.join("node_modules/.bin/openclaw");
    let coming = Some(packages.with_file_name("agent.fetching")).filter(|mark| mark.is_file());
    if !openclaw.is_file() && coming.is_none() {
        return Err(format!("OpenClaw is not in {}", packages.display()));
    }
    let lamp_tools = Some(packages.join("venv/bin")).filter(|venv| {
        coming.is_some() || (venv.join("pai").is_file() && venv.join("lamp-mcp").is_file())
    });
    // A Node of its own beside the packages, else the computer's.
    let mut path = packages.join("node/bin").into_os_string();
    path.push(":");
    path.push(environment("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()));
    let ports = free_ports(PORTS).map_err(|e| format!("no free loopback port: {e}"))?;
    Ok(Plan {
        forwarder,
        tasks,
        openclaw,
        lamp_tools,
        path,
        key,
        ports,
        relay_base,
        coming,
    })
}

/// Each of `usual` if nothing listens there, else one the computer gives. All are held until both are chosen, so they differ.
fn free_ports(usual: [u16; 2]) -> io::Result<[u16; 2]> {
    let bind = |port: u16| {
        std::net::TcpListener::bind(("127.0.0.1", port))
            .or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
    };
    let held = [bind(usual[0])?, bind(usual[1])?];
    Ok([held[0].local_addr()?.port(), held[1].local_addr()?.port()])
}

/// A shell's wait for the download's mark to go, or its fetcher to end.
const AWAIT: &str = "while [ -f \"$COMING\" ] && kill -0 \"$(cat \"$COMING\")\" 2>/dev/null && kill -0 \"$OWNER\" 2>/dev/null; do sleep 2; done; ";

/// OpenClaw's settings here, written at every start.
fn settings(
    ports: [u16; 2],
    token: &str,
    workspace: &Path,
    lamp_mcp: Option<(&Path, u16)>,
) -> Value {
    // The product's settings name the forwarder by its usual port.
    let product = PRODUCT.replace(
        &format!("127.0.0.1:{}/", PORTS[0]),
        &format!("127.0.0.1:{}/", ports[0]),
    );
    let mut config: Value = serde_json::from_str(&product).expect("the product's settings");
    config["gateway"]["port"] = json!(ports[1]);
    config["agents"]["defaults"]["workspace"] = json!(workspace);
    config["gateway"]["auth"]["token"] = json!(token);
    config["tools"] = json!({"allow": TOOLS, "deny": DENIED, "elevated": {"enabled": false}});
    if let Some(root) = config.as_object_mut() {
        root.remove("skills");
    }
    if let Some((program, port)) = lamp_mcp {
        // A minute idle and a session's lamp-mcp ends: the door takes few
        // connections at a time (as the container's entrypoint sets it).
        config["mcp"] = json!({"sessionIdleTtlMs": 60_000,
            "servers": {"lamp": {"command": program, "args": ["--robot", format!("127.0.0.1:{port}"), "--allow-actions"]}}});
        config["tools"]["toolSearch"] = json!({"enabled": false});
    }
    config
}

fn private_folder(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

fn private_file(path: &Path, mode: u32, text: &str) -> io::Result<()> {
    let _ = fs::remove_file(path);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?
        .write_all(text.as_bytes())
}

/// A part under a shell that stops it when lamp-sim ends, even killed, in a
/// process group of its own, with nothing of lamp-sim's environment.
/// `before` runs in that shell first.
fn part(program: &Path, before: &str, path: &OsString, log: &Path) -> io::Result<Command> {
    use std::os::unix::process::CommandExt as _;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(log)?;
    let mut command = crate::keys::command("sh");
    command
        .env_clear()
        .env("PATH", path)
        .env("OWNER", std::process::id().to_string())
        .arg("-c")
        .arg(format!(
            "{before}\"$@\" & F=$!; unset LAMP_RELAY_KEY; \
             while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do sleep 1; done; \
             kill $F 2>/dev/null; wait $F 2>/dev/null"
        ))
        .arg("lamp-part")
        .arg(program)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0);
    Ok(command)
}

impl Plan {
    /// The download's mark, while OpenClaw is not in yet.
    pub fn coming(&self) -> Option<PathBuf> {
        self.coming.clone()
    }

    /// Starts the three; lamp-tasks serves `tasks_folder` for lamp-control.
    pub fn start(
        self,
        dir: &Path,
        tasks_folder: &Path,
        bus_root: &Path,
        boot_id: &str,
        kit_port: Option<u16>,
    ) -> io::Result<Vec<Child>> {
        let home = dir.join("agent");
        let [cloud, state, oc_home, tasks_home, store] =
            ["cloud", "state", "openclaw-home", "tasks-home", "store"].map(|name| home.join(name));
        for folder in [&home, &cloud, &state, &oc_home, &tasks_home, &store] {
            private_folder(folder)?;
        }
        private_folder(tasks_folder)?;
        let mut random = [0_u8; 24];
        getrandom::fill(&mut random).map_err(|e| io::Error::other(e.to_string()))?;
        let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let token_file = home.join("gateway-token");
        private_file(&token_file, 0o600, &token)?;
        let workspace = tasks_home.join("harnesses/lamp-tasks/lamp");
        let program = self.lamp_tools.as_ref().map(|venv| venv.join("lamp-mcp"));
        let lamp_mcp = program.as_deref().zip(kit_port);
        let guide = workspace.join("AGENTS.md");
        if lamp_mcp.is_some() || guide.exists() {
            private_folder(&workspace)?;
            let mut text = fs::read_to_string(&guide).unwrap_or_default();
            // Replace only our own block, including one left by the paired server.
            if let Some(begin) = text.find("\n## The lamp (lamp-mcp: the lamp's body here)") {
                let last = "never move, light up or speak on your own.\n";
                if let Some(end) = text[begin..].find(last) {
                    text.replace_range(begin..begin + end + last.len(), "");
                }
            }
            if lamp_mcp.is_some() {
                text.push_str(LAMP_GUIDE);
            }
            private_file(&guide, 0o600, &text)?;
        }
        private_file(
            &state.join("openclaw.json"),
            0o600,
            &format!("{:#}\n", settings(self.ports, &token, &workspace, lamp_mcp)),
        )?;
        private_file(&home.join("targets.json"), 0o600, TARGETS)?;
        private_file(&home.join("harness"), 0o700, HARNESS)?;
        private_file(&store.join(ENGINE_DEFAULT.0), 0o600, ENGINE_DEFAULT.1)?;

        let mut children = Vec::new();
        let mut forwarder = part(
            &self.forwarder,
            "read -r LAMP_RELAY_KEY; export LAMP_RELAY_KEY; ",
            &self.path,
            &home.join("forwarder.log"),
        )?;
        let [forwarder_port, gateway_port] = self.ports.map(|port| port.to_string());
        let forwarder = forwarder.arg("--state").arg(&cloud);
        forwarder.arg("--port").arg(&forwarder_port);
        if let Some(base) = &self.relay_base {
            forwarder.arg("--relay-base").arg(base);
        }
        let mut forwarder = forwarder.stdin(Stdio::piped()).spawn()?;
        if let Some(mut stdin) = forwarder.stdin.take() {
            writeln!(stdin, "{}", self.key)?;
        }
        children.push(forwarder);

        // The forwarder makes its local token at its first start.
        let local = cloud.join("hermes-token");
        let until = Instant::now() + Duration::from_secs(10);
        let local = loop {
            match fs::read_to_string(&local) {
                Ok(text) if !text.trim().is_empty() => break text.trim().to_owned(),
                _ if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
                _ => return Err(io::Error::other("the model forwarder did not start")),
            }
        };
        let mut openclaw = part(
            &self.openclaw,
            if self.coming.is_some() { AWAIT } else { "" },
            &self.path,
            &home.join("openclaw.log"),
        )?;
        if let Some(mark) = &self.coming {
            openclaw.env("COMING", mark);
            eprintln!(
                "lamp-sim: --agent: the agent is still downloading (about 900 MB); the lamp talks meanwhile, and says here when the agent is in"
            );
        }
        children.push(
            openclaw
                .args(["gateway", "run", "--port", &gateway_port])
                .current_dir(&state)
                .env("HOME", &oc_home)
                .env("OPENCLAW_STATE_DIR", &state)
                .env("OPENCLAW_NO_AUTO_UPDATE", "1")
                .env("LAMP_HERMES_TOKEN", local)
                .spawn()?,
        );

        // While the agent downloads, a stand-in has these sockets (kit_stand_ins.rs); lamp-tasks takes them once it is in.
        let take = format!("{AWAIT}rm -f \"$TASKS\"/request.sock \"$TASKS\"/voice.sock; ");
        let mut tasks = part(
            &self.tasks,
            if self.coming.is_some() { &take } else { "" },
            &self.path,
            &home.join("tasks.log"),
        )?;
        if let Some(mark) = &self.coming {
            tasks.env("COMING", mark).env("TASKS", tasks_folder);
        }
        tasks.env("HOME", &tasks_home);
        tasks.env("LAMP_SIM_OPENCLAW_TOKEN", &token_file);
        tasks.env("LAMP_SIM_FORWARDER_PORT", &forwarder_port);
        tasks.env("LAMP_SIM_OPENCLAW_PORT", &gateway_port);
        // The product unit's switches, less skills' run steps, V1's tools and computer tasks (the stub Harness is signed out, so
        // none could start: left off, not left to depend on the stub).
        for switch in [
            "LAMP_HARNESS_HOLD_UPDATES",
            "LAMP_OPENCLAW_ON_LAMP",
            "LAMP_TASKS_ONE_SESSION",
            "LAMP_TASKS_KEPT_SESSION",
            "LAMP_TASKS_OPENCLAW_DIRECT",
        ] {
            tasks.env(switch, "on");
        }
        tasks.args([
            "serve",
            "--enable",
            "--progress",
            "--engines-from-machines",
            "--targets-from-machines",
            "claude",
            "--set-up-later",
            "--sign-in-by-code",
        ]);
        // A Mac has no /proc boot id for lamp-tasks to read: the lamp's own.
        tasks.arg("--boot-id").arg(boot_id);
        for (flag, path) in [
            ("--bus-root", bus_root.to_owned()),
            ("--socket", tasks_folder.join("request.sock")),
            ("--app-socket", tasks_folder.join("app.sock")),
            ("--voice-socket", tasks_folder.join("voice.sock")),
            ("--dir", store),
            ("--targets", home.join("targets.json")),
            ("--harness", home.join("harness")),
        ] {
            tasks.arg(flag).arg(path);
        }
        children.push(tasks.spawn()?);
        Ok(children)
    }
}

/// Ends each part's process group, and forgets them.
pub fn stop(parts: &mut Vec<Child>) {
    for child in parts.iter_mut() {
        if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
        }
        let _ = child.wait();
    }
    parts.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_has_no_command_file_or_browser_tool() {
        let config = settings(PORTS, "t", Path::new("/w"), None);
        assert_eq!(
            config["tools"],
            json!({"allow": TOOLS, "deny": ["lamp__lamp_upload_sound","lamp__lamp_skill_remove","lamp__lamp_volume"], "elevated": {"enabled": false}})
        );
        for refused in [
            "exec", "process", "read", "write", "edit", "browser", "group:fs",
        ] {
            assert!(!TOOLS.contains(&refused), "{refused}");
        }
        assert_eq!(config.get("skills"), None);
        assert_eq!(config["agents"]["defaults"]["workspace"], "/w");
        assert_eq!(config["gateway"]["bind"], "loopback");
    }

    #[test]
    fn a_taken_port_is_replaced_and_every_setting_follows() {
        let theirs = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let taken = theirs.local_addr().unwrap().port();
        let [first, second] = free_ports([taken, taken]).unwrap();
        assert!(first != taken && second != taken && first != second);
        let config = settings([40001, 40002], "t", Path::new("/w"), None);
        assert_eq!(config["gateway"]["port"], 40002);
        let text = config.to_string();
        assert!(text.contains("127.0.0.1:40001/") && !text.contains(":7741"));
    }

    #[test]
    fn lamp_tools_add_one_server_and_no_other_tool() {
        let config = settings(PORTS, "t", Path::new("/w"), Some((Path::new("/m"), 9123)));
        assert_eq!(config["tools"]["allow"], json!(TOOLS));
        assert_eq!(
            config["mcp"]["servers"],
            json!({"lamp": {"command": "/m", "args": ["--robot", "127.0.0.1:9123", "--allow-actions"]}})
        );
    }

    #[test]
    fn the_forwarder_follows_relay_url_and_a_bad_address_is_said() {
        assert_eq!(relay_base_of(None), Ok(None));
        assert_eq!(
            relay_base_of(Some("https://relay.example.invalid/team/ai/")),
            Ok(Some(
                "https://relay.example.invalid/team/ai/v1/deepseek".to_owned()
            ))
        );
        assert_eq!(
            relay_base_of(Some("https://relay.example.invalid/other")),
            Ok(Some(
                "https://relay.example.invalid/other/deepseek".to_owned()
            ))
        );
        for bad in [
            "http://relay.example.invalid/ai",
            "https://x.invalid/a?b",
            "https://u@x.invalid",
        ] {
            assert!(
                relay_base_of(Some(bad))
                    .unwrap_err()
                    .contains("relay.url must be"),
                "{bad}"
            );
        }
    }

    #[test]
    fn no_key_says_how_to_set_one() {
        let none = |name: &str| (name == "HOME").then(|| OsString::from("/nonexistent"));
        let why = plan(Path::new("/nonexistent"), &none).err().unwrap();
        assert_eq!(why, "no relay key (put LAMP_RELAY_KEY=... in .env)");
    }

    /// A new home, signed out: lamp-tasks starts with no app choice kept, no look at Harness's engines (`reported` none) and the
    /// product's order, Hermes first, as `lamp_side` builds it. The sim's own gateway is OpenClaw's alone.
    #[test]
    fn a_fresh_signed_out_home_makes_openclaw_the_lamps_task_engine() {
        use pai_tasks::harness::EngineKind;
        use pai_tasks::runtime::{
            ENGINE_DEFAULT_FILE, lamp_default, lamp_order, lamp_side, read_engine_default,
        };
        let home = crate::test_root().join(format!("lsm-agent-engine-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let store = home.join("store");
        fs::create_dir_all(&store).unwrap();
        let fresh = |store: &Path| {
            let side = lamp_side(Some(home.clone())).unwrap();
            assert_eq!(side.reported(), None, "signed out: no look at Harness yet");
            // lamp-tasks at start: the app's choice, read from the file in `--dir`.
            if let Some(chosen) = read_engine_default(&store.join(ENGINE_DEFAULT_FILE)) {
                *side.app.lock().unwrap() = Some(chosen);
            }
            side
        };
        // Without the file the product's order wins: Hermes, which the sim does not run.
        let bare = fresh(&store);
        assert_eq!(lamp_default(&bare), Some(EngineKind::Hermes));
        // With what the sim writes, OpenClaw is the default and first of the order, with Hermes still on the list.
        assert_eq!(ENGINE_DEFAULT.0, ENGINE_DEFAULT_FILE);
        private_file(&store.join(ENGINE_DEFAULT.0), 0o600, ENGINE_DEFAULT.1).unwrap();
        let side = fresh(&store);
        assert_eq!(lamp_default(&side), Some(EngineKind::Openclaw));
        assert_eq!(lamp_order(&side).first(), Some(&EngineKind::Openclaw));
        fs::remove_dir_all(&home).unwrap();
    }
}
