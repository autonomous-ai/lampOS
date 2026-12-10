//! `lamp-sim run DIR --agent`: the lamp's real agent on the virtual lamp, as
//! the container's `--full` image runs it: the model forwarder, OpenClaw's
//! gateway and lamp-tasks (built with `sim-paths`), on the developer's relay
//! key. Without the key, or without a part, the stand-in answers (tasks.rs).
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
/// The forwarder's and the gateway's loopback ports, as lamp-tasks and the
/// product's settings name them.
const PORTS: [u16; 2] = [7741, 18789];
/// The product's own OpenClaw settings: the model provider is taken from it.
const PRODUCT: &str = include_str!("../../tasks/src/openclaw_config_today.json");
const TARGETS: &str = r#"{"version":1,"targets":{"lamp":{"machine_id":"0123456789abcdef0123456789abcdef","project":"~/harnesses/lamp-tasks/lamp","engine":"openclaw"}}}"#;
/// lamp-tasks insists on a Harness program: this one is signed in to nothing.
const HARNESS: &str = "#!/bin/sh\necho '{\"signedIn\":false}'\n";

/// Whether `lamp-sim run` was asked for the real agent.
pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--agent")
}

/// Everything the three parts need, checked before anything starts.
pub struct Plan {
    forwarder: PathBuf,
    tasks: PathBuf,
    openclaw: PathBuf,
    path: OsString,
    key: String,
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

/// The plan, or why the real agent cannot run, in words that carry no key.
pub fn plan(bin: &Path, environment: &dyn Fn(&str) -> Option<OsString>) -> Result<Plan, String> {
    let file = crate::keys::path_from(environment);
    let keys = crate::keys::load(environment, file.as_deref()).map_err(|e| e.to_string())?;
    let key = keys
        .relay
        .as_ref()
        .ok_or("no relay key (lamp-sim keys set relay)")?
        .expose()
        .to_owned();
    let part = |name: &str| {
        let path = bin.join(name);
        path.is_file()
            .then_some(path)
            .ok_or_else(|| format!("{name} is not beside lamp-sim"))
    };
    let (forwarder, tasks) = (part("lamp-forwarder")?, part("lamp-tasks")?);
    let packages = packages(environment).ok_or("no home folder")?;
    let openclaw = packages.join("node_modules/.bin/openclaw");
    if !openclaw.is_file() {
        return Err(format!("OpenClaw is not in {}", packages.display()));
    }
    // A Node of its own beside the packages, else the computer's.
    let mut path = packages.join("node/bin").into_os_string();
    path.push(":");
    path.push(environment("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()));
    for port in PORTS {
        std::net::TcpListener::bind(("127.0.0.1", port))
            .map_err(|_| format!("port {port} is taken (your own OpenClaw?)"))?;
    }
    Ok(Plan {
        forwarder,
        tasks,
        openclaw,
        path,
        key,
    })
}

/// OpenClaw's settings here, written at every start.
fn settings(token: &str, workspace: &Path) -> Value {
    let mut config: Value = serde_json::from_str(PRODUCT).expect("the product's settings");
    config["agents"]["defaults"]["workspace"] = json!(workspace);
    config["gateway"]["auth"]["token"] = json!(token);
    config["tools"] = json!({"allow": TOOLS, "elevated": {"enabled": false}});
    if let Some(root) = config.as_object_mut() {
        root.remove("skills");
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
    /// Starts the three; lamp-tasks serves `tasks_folder` for lamp-control.
    pub fn start(self, dir: &Path, tasks_folder: &Path, bus_root: &Path) -> io::Result<Vec<Child>> {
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
        private_file(
            &state.join("openclaw.json"),
            0o600,
            &format!("{:#}\n", settings(&token, &workspace)),
        )?;
        private_file(&home.join("targets.json"), 0o600, TARGETS)?;
        private_file(&home.join("harness"), 0o700, HARNESS)?;

        let mut children = Vec::new();
        let mut forwarder = part(
            &self.forwarder,
            "read -r LAMP_RELAY_KEY; export LAMP_RELAY_KEY; ",
            &self.path,
            &home.join("forwarder.log"),
        )?;
        let mut forwarder = forwarder
            .arg("--state")
            .arg(&cloud)
            .stdin(Stdio::piped())
            .spawn()?;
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
        children.push(
            part(&self.openclaw, "", &self.path, &home.join("openclaw.log"))?
                .args(["gateway", "run"])
                .current_dir(&state)
                .env("HOME", &oc_home)
                .env("OPENCLAW_STATE_DIR", &state)
                .env("OPENCLAW_NO_AUTO_UPDATE", "1")
                .env("LAMP_HERMES_TOKEN", local)
                .spawn()?,
        );

        let mut tasks = part(&self.tasks, "", &self.path, &home.join("tasks.log"))?;
        tasks.env("HOME", &tasks_home);
        tasks.env("LAMP_SIM_OPENCLAW_TOKEN", &token_file);
        // The product unit's switches, less skills' run steps and V1's tools.
        for switch in [
            "LAMP_TASKS_STEPS",
            "LAMP_HARNESS_HOLD_UPDATES",
            "LAMP_OPENCLAW_ON_LAMP",
            "LAMP_TASKS_ONE_SESSION",
            "LAMP_TASKS_KEPT_SESSION",
            "LAMP_TASKS_OPENCLAW_DIRECT",
            "LAMP_TASKS_COMPUTER_TASKS",
        ] {
            tasks.env(switch, "on");
        }
        tasks.env("LAMP_SKILL_TASKS", "off");
        tasks.env("LAMP_TASKS_COMPUTER_CALLER", "same-user");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_has_no_command_file_or_browser_tool() {
        let config = settings("t", Path::new("/w"));
        assert_eq!(
            config["tools"],
            json!({"allow": TOOLS, "elevated": {"enabled": false}})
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
    fn no_key_says_how_to_set_one() {
        let none = |name: &str| (name == "HOME").then(|| OsString::from("/nonexistent"));
        let why = plan(Path::new("/nonexistent"), &none).err().unwrap();
        assert_eq!(why, "no relay key (lamp-sim keys set relay)");
    }
}
