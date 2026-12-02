//! The developer kit's skills: `skills/check`, `skills/push`, `skills/list`
//! and `skills/remove` (`lampOS/dev/skills.md`). A skill folder from a
//! laptop goes on the lamp as a skill pushed from the developer kit, which
//! then runs on the lamp on its own, its function offered to the voice's
//! model like any skill's.
//!
//! The bridge never writes the lamp's skills folders. For a check or a push
//! it writes the folder into its own state folder ([`SkillsConfig::stage`]),
//! runs the lamp's own `lamp-skills check` (every check a push meets, in
//! plain words: the package's size, a name or a function a skill on the lamp
//! has) and, for a push, `lamp-skills pack`, both as itself and with exactly
//! the environment the product's `lamp-skills.service` gives the running
//! program (`lamp-skills environment`, read from the unit, so a check holds
//! a skill to the lamp's own switches); stages
//! the package as one file, `<sha256>.tar`; and asks root's skills manage
//! helper on its socket `{"install_kit": SHA256}`. The helper takes the
//! bridge only while the kit is on (its own flag, `/etc/lampOS/kit/on`,
//! never the app's Connect SDK), reads that one file, and puts the
//! skill into the developer folder (`lamp_skills::package::install_kit_at`).
//! `skills/list` and `skills/remove` are the helper's `list_kit` and
//! `remove_kit`. One check or push at a time; what a cut one left in the
//! stage is cleared by the next.
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Component, Path, PathBuf},
    process::Stdio,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// The most files, and bytes in all, of a skill folder: a pushed package's
/// own bounds (`lamp_skills::package::MOST_PUSHED_BYTES`).
pub const MOST_FILES: usize = 512;
pub const MOST_BYTES: usize = 1024 * 1024;
/// How long `lamp-skills check` or `pack` may take.
const PROGRAM_WITHIN: Duration = Duration::from_secs(30);
/// How long the manage helper may take: it waits up to 4 s for its lock,
/// then loads every skill on the lamp beside the new one.
const HELPER_WITHIN: Duration = Duration::from_secs(60);
/// The most bytes of the program's words kept for an answer.
const MOST_SAID: usize = 16 * 1024;

/// Where the skills' tools and the lamp's skills folder are, and the
/// bridge's own stage.
#[derive(Clone, Debug)]
pub struct SkillsConfig {
    /// The lamp's `lamp-skills`, as its product unit runs it.
    pub program: PathBuf,
    /// The bridge's stage for checks and pushes: its state folder's
    /// `skills/` (`lamp_skills::package::KIT_DIR`), which the manage helper
    /// reads a package from.
    pub stage: PathBuf,
    /// The lamp's own skills folder, for `check`'s rule that a push never
    /// takes a name there.
    pub lamp_skills: PathBuf,
    /// The system's units, where the product's `lamp-skills.service` and
    /// its drop-ins are: check and pack run with what they set.
    pub units: PathBuf,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            program: PathBuf::from("/opt/lampOS/skills/current/lamp-skills"),
            stage: PathBuf::from("/var/lib/lampos-bridge/skills"),
            lamp_skills: PathBuf::from("/var/lib/lampOS/skills"),
            units: PathBuf::from("/etc/systemd/system"),
        }
    }
}

/// The environment's say over each of [`SkillsConfig`]'s paths, for a lamp
/// on a desktop: `lamp-skills`, the stage, the lamp's skills folder, the
/// units (a desktop names the repository's `deploy/product`). An absolute
/// path only; no unit sets them.
pub const ENVIRONMENT: [&str; 4] = [
    "LAMP_BRIDGE_SKILLS_PROGRAM",
    "LAMP_BRIDGE_SKILLS_STAGE",
    "LAMP_BRIDGE_LAMP_SKILLS",
    "LAMP_BRIDGE_SKILLS_UNITS",
];

impl SkillsConfig {
    /// The product's paths, each replaced by its [`ENVIRONMENT`] variable
    /// when that is an absolute path.
    pub fn from_environment(environment: impl Fn(&str) -> Option<String>) -> Self {
        let mut config = Self::default();
        let [program, stage, lamp_skills, units] = ENVIRONMENT.map(|variable| {
            environment(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        });
        if let Some(program) = program {
            config.program = program;
        }
        if let Some(stage) = stage {
            config.stage = stage;
        }
        if let Some(lamp_skills) = lamp_skills {
            config.lamp_skills = lamp_skills;
        }
        if let Some(units) = units {
            config.units = units;
        }
        config
    }
}

/// What the product's `lamp-skills.service` gives the running program, as
/// the lamp's own `lamp-skills environment` reads it from the unit and its
/// drop-ins: every name and value.
type Environment = Vec<(String, String)>;

/// One check or push at a time: each clears the stage first.
fn changing() -> &'static tokio::sync::Mutex<()> {
    static CHANGING: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    CHANGING.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// A skill's name, as the lamp takes one: 1 to 64 lowercase letters,
/// digits and hyphens.
fn name_ok(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A file's place in the folder: a relative path of plain, visible parts.
fn path_ok(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.contains('\0')
        && !path.contains('\\')
        && Path::new(path).components().all(|part| match part {
            Component::Normal(part) => !part.to_string_lossy().starts_with('.'),
            _ => false,
        })
}

/// A skill folder's files: each relative path and its bytes.
type Files = Vec<(String, Vec<u8>)>;

/// The request's skill: its name and each file's bytes, or why not.
fn folder_of(request: &Map<String, Value>) -> Result<(String, Files), String> {
    use base64::Engine as _;
    let name = request
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| name_ok(name))
        .ok_or("name is the skill's: 1 to 64 lowercase letters, digits and hyphens")?
        .to_owned();
    let Some(Value::Object(given)) = request.get("files") else {
        return Err("files is an object of relative path to base64".into());
    };
    if given.len() > MOST_FILES {
        return Err(format!("a skill is at most {MOST_FILES} files"));
    }
    let mut files = Vec::new();
    let mut total = 0usize;
    for (path, data) in given {
        if !path_ok(path) {
            return Err(format!(
                "{path:?} is not a relative path of plain, visible parts"
            ));
        }
        let data = data
            .as_str()
            .ok_or_else(|| format!("{path}: base64, please"))?;
        // A base64 text is a third longer than its bytes: refused unread.
        if data.len() / 4 * 3 > MOST_BYTES + 3 {
            return Err(format!("the files are over {MOST_BYTES} bytes"));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| format!("{path}: not base64"))?;
        total += bytes.len();
        if total > MOST_BYTES {
            return Err(format!("the files are over {MOST_BYTES} bytes"));
        }
        files.push((path.clone(), bytes));
    }
    for needed in ["skill.toml", "SKILL.md"] {
        if !files.iter().any(|(path, _)| path == needed) {
            return Err(format!(
                "a skill's folder holds {needed}: this one has none"
            ));
        }
    }
    Ok((name, files))
}

/// The stage cleared, and the folder written into a fresh place in it:
/// that place, and the skill's folder in it.
fn written(
    stage: &Path,
    name: &str,
    files: &[(String, Vec<u8>)],
) -> io::Result<(PathBuf, PathBuf)> {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(stage)?;
    clear(stage);
    let work = stage.join(format!(
        "work-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new().mode(0o700).create(&work)?;
    let folder = work.join(name);
    fs::create_dir(&folder)?;
    for (path, bytes) in files {
        let file = folder.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, bytes)?;
    }
    Ok((work, folder))
}

/// Everything in the stage taken away: only this bridge's own transient
/// files are ever there, and a cut check or push may have left some.
fn clear(stage: &Path) {
    for entry in fs::read_dir(stage).into_iter().flatten().flatten() {
        let path = entry.path();
        let gone = match entry.file_type() {
            Ok(kind) if kind.is_dir() => fs::remove_dir_all(&path),
            _ => fs::remove_file(&path),
        };
        if let Err(error) = gone {
            eprintln!(
                "lamp-bridge: skills: {} not cleared: {error}",
                path.display()
            );
        }
    }
}

/// What a run of the lamp's `lamp-skills` said: its exit code, its
/// standard output, and its words (the standard output, then the standard
/// error), bounded.
struct Said {
    code: Option<i32>,
    out: String,
    words: String,
}

/// The lamp's `lamp-skills` run with `arguments`; with `environment`, with
/// exactly it and the bridge's `PATH`, nothing else of the bridge's own.
async fn run(
    program: &Path,
    arguments: &[&std::ffi::OsStr],
    environment: Option<&Environment>,
) -> Result<Said, String> {
    let mut command = tokio::process::Command::new(program);
    if let Some(environment) = environment {
        command.env_clear();
        if let Some(path) = std::env::var_os("PATH") {
            command.env("PATH", path);
        }
        command.envs(environment.iter().map(|(name, value)| (name, value)));
    }
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let child = command
        .spawn()
        .map_err(|error| format!("{}: {error}", program.display()))?;
    let output = tokio::time::timeout(PROGRAM_WITHIN, child.wait_with_output())
        .await
        .map_err(|_| {
            format!(
                "{} took over {} s",
                program.display(),
                PROGRAM_WITHIN.as_secs()
            )
        })?
        .map_err(|error| format!("{}: {error}", program.display()))?;
    let out = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let mut words = out.clone();
    let errors = String::from_utf8_lossy(&output.stderr);
    let errors = errors.trim();
    if !errors.is_empty() {
        if !words.is_empty() {
            words.push('\n');
        }
        words.push_str(errors);
    }
    if words.len() > MOST_SAID {
        let mut cut = MOST_SAID;
        while !words.is_char_boundary(cut) {
            cut -= 1;
        }
        words.truncate(cut);
    }
    Ok(Said {
        code: output.status.code(),
        out,
        words,
    })
}

/// `lamp-skills environment --units <the units>`: what the product's
/// `lamp-skills.service` gives the running program. `Err` with no such
/// unit, or the program not run as asked: a check is never made with the
/// bridge's own environment instead.
async fn product_environment(config: &SkillsConfig) -> Result<Environment, String> {
    let said = run(
        &config.program,
        &[
            "environment".as_ref(),
            "--units".as_ref(),
            config.units.as_os_str(),
        ],
        None,
    )
    .await?;
    if said.code != Some(0) {
        return Err(format!(
            "lamp-skills environment did not run as asked: {}",
            said.words
        ));
    }
    match serde_json::from_str(&said.out) {
        Ok(Value::Object(set)) => set
            .into_iter()
            .map(|(name, value)| match value {
                Value::String(value) => Ok((name, value)),
                other => Err(format!("lamp-skills environment gave {name} as {other}")),
            })
            .collect(),
        _ => Err(format!("lamp-skills environment said {}", said.out)),
    }
}

/// The program's words of the staged `folder` said of the skill `name`:
/// the bridge's own paths are no part of the answer.
fn of_the_skill(words: &str, folder: &Path, name: &str) -> String {
    words
        .replace(&folder.display().to_string(), name)
        .replace("lamp-skills: ", "")
}

/// `skills/check`: the folder held to every check a push meets on this lamp
/// (`lamp-skills check`), nothing installed. `{"ok": true, "said"}` when it
/// is ready to push, `{"ok": false, "error"}` with why not.
pub async fn check(config: &SkillsConfig, request: &Map<String, Value>) -> Result<Value, String> {
    let (name, files) = match folder_of(request) {
        Ok(folder) => folder,
        Err(why) => return Ok(json!({"ok": false, "error": why})),
    };
    let _one = changing().lock().await;
    let environment = product_environment(config).await?;
    let (work, folder) = staged(config, &name, files).await?;
    let checked = checked(config, &environment, &folder, &name).await;
    let _ = fs::remove_dir_all(&work);
    Ok(match checked? {
        Ok(said) => json!({"ok": true, "said": said}),
        Err(why) => json!({"ok": false, "error": why}),
    })
}

/// The folder written into the stage, off the runtime's thread.
async fn staged(
    config: &SkillsConfig,
    name: &str,
    files: Vec<(String, Vec<u8>)>,
) -> Result<(PathBuf, PathBuf), String> {
    let stage = config.stage.clone();
    let name = name.to_owned();
    tokio::task::spawn_blocking(move || written(&stage, &name, &files))
        .await
        .map_err(|_| "the skill's files could not be written".to_owned())?
        .map_err(|error| format!("{}: {error}", config.stage.display()))
}

/// `lamp-skills check --dir <the lamp's skills> FOLDER`, with the product
/// unit's `environment` (its developer folder among it): `Ok(Ok(said))`
/// ready, `Ok(Err(why))` not ready, `Err` the program not run as asked.
async fn checked(
    config: &SkillsConfig,
    environment: &Environment,
    folder: &Path,
    name: &str,
) -> Result<Result<String, String>, String> {
    let said = run(
        &config.program,
        &[
            "check".as_ref(),
            "--dir".as_ref(),
            config.lamp_skills.as_os_str(),
            folder.as_os_str(),
        ],
        Some(environment),
    )
    .await?;
    let words = of_the_skill(&said.words, folder, name);
    match said.code {
        Some(0) => Ok(Ok(words)),
        Some(1) => Ok(Err(words)),
        _ => Err(format!("lamp-skills check did not run as asked: {words}")),
    }
}

/// `skills/push`: checked, packed, staged and asked of the manage helper.
/// `{"ok": true, "skill": {name, version, sha256, on, held, asks, shown}}`,
/// or `{"ok": false, "error"}` with why it is not on.
pub async fn push(
    config: &SkillsConfig,
    helper: &Path,
    request: &Map<String, Value>,
) -> Result<Value, String> {
    let (name, files) = match folder_of(request) {
        Ok(folder) => folder,
        Err(why) => return Ok(json!({"ok": false, "error": why})),
    };
    let _one = changing().lock().await;
    let environment = product_environment(config).await?;
    let (work, folder) = staged(config, &name, files).await?;
    let pushed = pushed(config, &environment, helper, &work, &folder, &name).await;
    // Whatever came of it: the package was read once by the helper, and
    // nothing of the push stays in the stage.
    let stage = config.stage.clone();
    let _ = tokio::task::spawn_blocking(move || clear(&stage)).await;
    pushed
}

async fn pushed(
    config: &SkillsConfig,
    environment: &Environment,
    helper: &Path,
    work: &Path,
    folder: &Path,
    name: &str,
) -> Result<Value, String> {
    if let Err(why) = checked(config, environment, folder, name).await? {
        return Ok(json!({"ok": false, "error": why}));
    }
    let out = work.join("out");
    let packed = run(
        &config.program,
        &[
            "pack".as_ref(),
            "--out".as_ref(),
            out.as_os_str(),
            folder.as_os_str(),
        ],
        Some(environment),
    )
    .await?;
    if packed.code != Some(0) {
        return Ok(json!({"ok": false, "error": of_the_skill(&packed.words, folder, name)}));
    }
    let (sha256, package) = {
        let (out, stage) = (out.clone(), config.stage.clone());
        tokio::task::spawn_blocking(move || -> io::Result<(String, PathBuf)> {
            let tar = fs::read_dir(&out)?
                .flatten()
                .map(|entry| entry.path())
                .find(|path| path.extension().is_some_and(|extension| extension == "tar"))
                .ok_or_else(|| io::Error::other("lamp-skills pack wrote no package"))?;
            let bytes = fs::read(&tar)?;
            let sha256 = hex(&Sha256::digest(&bytes));
            // Whole or not at all, under the name the helper is asked for.
            let package = stage.join(format!("{sha256}.tar"));
            let part = stage.join(format!(".{sha256}.tar.part"));
            fs::write(&part, &bytes)?;
            fs::rename(&part, &package)?;
            Ok((sha256, package))
        })
        .await
        .map_err(|_| "the package could not be staged".to_owned())?
        .map_err(|error| format!("{}: {error}", config.stage.display()))?
    };
    let answer = ask(helper, &json!({ "install_kit": sha256 })).await;
    let _ = fs::remove_file(&package);
    match answer? {
        Ok(skill) => Ok(json!({"ok": true, "skill": skill})),
        Err(why) => Ok(json!({"ok": false, "error": why})),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One request to the manage helper and its one answer: `Ok(Ok(done))`,
/// `Ok(Err(refused))`, or `Err` with no answer (no socket, none in time).
async fn ask(helper: &Path, request: &Value) -> Result<Result<Value, String>, String> {
    let answer = crate::services::one_line(helper, request, HELPER_WITHIN).await?;
    if let Some(done) = answer.get("done") {
        return Ok(Ok(done.clone()));
    }
    match answer.get("refused").and_then(Value::as_str) {
        Some(why) => Ok(Err(why.to_owned())),
        None => Err(format!("the skills' manage helper answered {answer}")),
    }
}

/// `skills/list`: the skills the kit pushed, each `{name, version, tool,
/// sha256, on, loads, pushed_at, pushed_at_unix_ms}`.
pub async fn list(helper: &Path) -> Result<Value, String> {
    Ok(match ask(helper, &json!({"list_kit": {}})).await? {
        Ok(skills) => json!({"ok": true, "skills": skills}),
        Err(why) => json!({"ok": false, "error": why}),
    })
}

/// `skills/remove {"name"}`: a skill the kit pushed taken off the lamp.
pub async fn remove(helper: &Path, request: &Map<String, Value>) -> Result<Value, String> {
    let Some(name) = request
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| name_ok(name))
    else {
        return Ok(json!({
            "ok": false,
            "error": "name is the skill's: 1 to 64 lowercase letters, digits and hyphens",
        }));
    };
    Ok(match ask(helper, &json!({ "remove_kit": name })).await? {
        Ok(said) => json!({"ok": true, "said": said}),
        Err(why) => json!({"ok": false, "error": why}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::{fs::PermissionsExt, net::UnixListener},
        sync::{Arc, Mutex},
        thread,
    };

    /// A stand-in for the lamp's `lamp-skills`: `environment` gives the
    /// units folder's `environment.json`, as the real one gives what the
    /// product's unit sets; `check` and `pack` refuse anything of the
    /// bridge's own environment (its `HOME`), and a script's mail grant
    /// (`gmail.txt`) unless `LAMP_AGENT_SERVICES` is on, as the real one
    /// does; `check` says the folder is ready unless it holds `refuse.txt`;
    /// `pack` writes a small package.
    const FAKE: &str = r#"#!/bin/sh
case "$1" in
environment)
  cat "$3/environment.json"
  ;;
check)
  folder="$4"
  name=$(basename "$folder")
  if [ -n "$HOME" ]; then
    echo "$folder: not ready: the bridge's own environment came with it"
    exit 1
  fi
  if [ -e "$folder/gmail.txt" ] && [ "$LAMP_AGENT_SERVICES" != on ]; then
    echo "$folder: not ready: grants: \"gmail-read\" is not a grant"
    exit 1
  fi
  if [ -e "$folder/refuse.txt" ]; then
    echo "$folder: not ready: it asks too much"
    exit 1
  fi
  echo "$name 1.0.0: ready to push. It may use: speak."
  ;;
pack)
  out="$3"; folder="$4"; name=$(basename "$folder")
  if [ -n "$HOME" ] || { [ -e "$folder/gmail.txt" ] && [ "$LAMP_AGENT_SERVICES" != on ]; }; then
    echo "not packed: grants: \"gmail-read\" is not a grant"
    exit 1
  fi
  mkdir -p "$out"
  printf 'package of %s' "$name" > "$out/$name-1.0.0.tar"
  echo "packed $out/$name-1.0.0.tar"
  ;;
*) echo "usage" >&2; exit 2 ;;
esac
"#;

    /// A folder of a test's own, deleted after it.
    struct Dir(PathBuf);
    impl Dir {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Lamp {
        dir: Dir,
        config: SkillsConfig,
        helper: PathBuf,
    }

    fn lamp() -> Lamp {
        static MADE: AtomicU64 = AtomicU64::new(0);
        // Short paths: a Unix socket's path is at most about 100 bytes.
        let dir = Dir(PathBuf::from(format!(
            "/tmp/bsk-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        )));
        let _ = fs::remove_dir_all(dir.path());
        fs::create_dir_all(dir.path()).unwrap();
        let program = dir.path().join("lamp-skills");
        fs::write(&program, FAKE).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        // The product unit's environment, as the stand-in gives it: none.
        let units = dir.path().join("units");
        fs::create_dir_all(&units).unwrap();
        fs::write(units.join("environment.json"), "{}").unwrap();
        let config = SkillsConfig {
            program,
            stage: dir.path().join("stage"),
            lamp_skills: dir.path().join("skills"),
            units,
        };
        let helper = dir.path().join("manage.sock");
        Lamp {
            dir,
            config,
            helper,
        }
    }

    /// Each line the helper was asked, with the package it named as staged
    /// then, if any.
    type Asked = Arc<Mutex<Vec<(Value, Option<Vec<u8>>)>>>;

    /// A stand-in for root's manage helper: each connection's one line
    /// kept, with whether the package it names was staged then, and
    /// `answer` given back.
    fn helper(lamp: &Lamp, answer: Value) -> Asked {
        let listener = UnixListener::bind(&lamp.helper).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        let stage = lamp.config.stage.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                let staged = request["install_kit"]
                    .as_str()
                    .and_then(|sha| fs::read(stage.join(format!("{sha}.tar"))).ok());
                kept.lock().unwrap().push((request, staged));
                writeln!(stream, "{answer}").unwrap();
            }
        });
        asked
    }

    fn files(pairs: &[(&str, &str)]) -> Value {
        Value::Object(
            pairs
                .iter()
                .map(|(path, text)| {
                    (
                        (*path).to_owned(),
                        json!(base64::engine::general_purpose::STANDARD.encode(text)),
                    )
                })
                .collect(),
        )
    }

    fn request(name: &str, pairs: &[(&str, &str)]) -> Map<String, Value> {
        let Value::Object(request) = json!({"name": name, "files": files(pairs)}) else {
            unreachable!()
        };
        request
    }

    const SKILL: [(&str, &str); 2] = [("skill.toml", "tool = \"wave\"\n"), ("SKILL.md", "---\n")];

    fn left_in(stage: &Path) -> Vec<String> {
        fs::read_dir(stage)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_product_paths_unless_the_environment_names_absolute_others() {
        let product = SkillsConfig::from_environment(|_| None);
        assert_eq!(
            product.program,
            Path::new("/opt/lampOS/skills/current/lamp-skills")
        );
        assert_eq!(product.stage, Path::new("/var/lib/lampos-bridge/skills"));
        assert_eq!(product.lamp_skills, Path::new("/var/lib/lampOS/skills"));
        assert_eq!(product.units, Path::new("/etc/systemd/system"));
        let moved = SkillsConfig::from_environment(|variable| match variable {
            "LAMP_BRIDGE_SKILLS_PROGRAM" => Some("/tmp/bin/lamp-skills".into()),
            "LAMP_BRIDGE_SKILLS_STAGE" => Some("relative/stage".into()),
            "LAMP_BRIDGE_LAMP_SKILLS" => Some("/tmp/skills".into()),
            "LAMP_BRIDGE_SKILLS_UNITS" => Some("/tmp/units".into()),
            _ => None,
        });
        assert_eq!(moved.program, Path::new("/tmp/bin/lamp-skills"));
        assert_eq!(moved.stage, product.stage, "a relative path is not taken");
        assert_eq!(moved.lamp_skills, Path::new("/tmp/skills"));
        assert_eq!(moved.units, Path::new("/tmp/units"));
    }

    #[tokio::test]
    async fn check_and_push_run_with_the_product_units_environment_and_nothing_else() {
        let lamp = lamp();
        // What the lamp's lamp-skills reads from the product's unit (the
        // stand-in's file): the linked services on, as the product has them.
        let units = lamp.dir.path().join("units");
        fs::create_dir_all(&units).unwrap();
        fs::write(
            units.join("environment.json"),
            r#"{"LAMP_AGENT_SERVICES": "on"}"#,
        )
        .unwrap();
        let config = SkillsConfig::from_environment(|variable| {
            let at = |name: &str| Some(lamp.dir.path().join(name).display().to_string());
            match variable {
                "LAMP_BRIDGE_SKILLS_PROGRAM" => at("lamp-skills"),
                "LAMP_BRIDGE_SKILLS_STAGE" => at("stage"),
                "LAMP_BRIDGE_LAMP_SKILLS" => at("skills"),
                "LAMP_BRIDGE_SKILLS_UNITS" => at("units"),
                _ => None,
            }
        });
        // A skill whose script reads the owner's mail: the product takes it.
        let mut mail = SKILL.to_vec();
        mail.push(("gmail.txt", "x"));
        let ready = check(&config, &request("mail-brief", &mail)).await.unwrap();
        assert_eq!(
            ready,
            json!({"ok": true, "said": "mail-brief 1.0.0: ready to push. It may use: speak."})
        );
        let done = json!({"name": "mail-brief", "version": "1.0.0", "on": true});
        let asked = helper(&lamp, json!({ "done": done }));
        let answer = push(&config, &lamp.helper, &request("mail-brief", &mail))
            .await
            .unwrap();
        assert_eq!(answer, json!({"ok": true, "skill": done}));
        assert_eq!(asked.lock().unwrap().len(), 1, "packed and asked");
        // With no product unit to read, no check at all: never one with the
        // bridge's own environment instead.
        fs::remove_file(units.join("environment.json")).unwrap();
        let failed = check(&config, &request("mail-brief", &mail)).await;
        assert!(
            failed
                .as_ref()
                .is_err_and(|why| why.starts_with("lamp-skills environment did not run as asked")),
            "{failed:?}"
        );
    }

    #[tokio::test]
    async fn a_check_says_the_lamps_words_of_the_skill_never_the_stages_path() {
        let lamp = lamp();
        let ready = check(&lamp.config, &request("desk-wave", &SKILL))
            .await
            .unwrap();
        assert_eq!(
            ready,
            json!({"ok": true, "said": "desk-wave 1.0.0: ready to push. It may use: speak."})
        );
        let mut refused = SKILL.to_vec();
        refused.push(("refuse.txt", "x"));
        let not = check(&lamp.config, &request("desk-wave", &refused))
            .await
            .unwrap();
        assert_eq!(
            not,
            json!({"ok": false, "error": "desk-wave: not ready: it asks too much"})
        );
        assert_eq!(left_in(&lamp.config.stage), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_push_stages_one_package_asks_the_helper_by_its_hash_and_clears_the_stage() {
        let lamp = lamp();
        let done = json!({"name": "desk-wave", "version": "1.0.0", "on": true});
        let asked = helper(&lamp, json!({ "done": done }));
        let answer = push(&lamp.config, &lamp.helper, &request("desk-wave", &SKILL))
            .await
            .unwrap();
        assert_eq!(answer, json!({"ok": true, "skill": done}));
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        let package = b"package of desk-wave";
        let sha = hex(&Sha256::digest(package));
        assert_eq!(asked[0].0, json!({ "install_kit": sha }));
        // The helper found the package staged under that name as it was asked.
        assert_eq!(asked[0].1.as_deref(), Some(&package[..]));
        assert_eq!(left_in(&lamp.config.stage), Vec::<String>::new());
        // The stage is the bridge's own: 0700.
        let mode = fs::metadata(&lamp.config.stage)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[tokio::test]
    async fn a_refused_push_says_why_and_one_not_ready_never_reaches_the_helper() {
        let lamp = lamp();
        let asked = helper(
            &lamp,
            json!({"refused": "not installed: dance is a core skill"}),
        );
        let answer = push(&lamp.config, &lamp.helper, &request("dance", &SKILL))
            .await
            .unwrap();
        assert_eq!(
            answer,
            json!({"ok": false, "error": "not installed: dance is a core skill"})
        );
        let mut refused = SKILL.to_vec();
        refused.push(("refuse.txt", "x"));
        let answer = push(&lamp.config, &lamp.helper, &request("desk-wave", &refused))
            .await
            .unwrap();
        assert_eq!(answer["ok"], false);
        assert_eq!(asked.lock().unwrap().len(), 1, "only the first was asked");
        assert_eq!(left_in(&lamp.config.stage), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_push_with_no_helper_fails_the_call() {
        let lamp = lamp();
        let failed = push(&lamp.config, &lamp.helper, &request("desk-wave", &SKILL)).await;
        assert!(failed.is_err(), "{failed:?}");
        assert_eq!(left_in(&lamp.config.stage), Vec::<String>::new());
    }

    #[tokio::test]
    async fn what_is_no_skill_folder_is_refused_before_anything_is_written() {
        let lamp = lamp();
        let cases = [
            (request("Desk", &SKILL), "name is the skill's"),
            (request("desk", &[("skill.toml", "")]), "holds SKILL.md"),
            (
                request(
                    "desk",
                    &[("skill.toml", ""), ("SKILL.md", ""), ("../x", "")],
                ),
                "not a relative path",
            ),
            (
                request(
                    "desk",
                    &[("skill.toml", ""), ("SKILL.md", ""), (".hidden", "")],
                ),
                "not a relative path",
            ),
            (
                request(
                    "desk",
                    &[("skill.toml", ""), ("SKILL.md", ""), ("/etc/x", "")],
                ),
                "not a relative path",
            ),
        ];
        for (asked, said) in cases {
            let answer = check(&lamp.config, &asked).await.unwrap();
            assert_eq!(answer["ok"], false);
            assert!(answer["error"].as_str().unwrap().contains(said), "{answer}");
        }
        let big = "x".repeat(MOST_BYTES + 1);
        let answer = check(
            &lamp.config,
            &request("desk", &[("skill.toml", ""), ("SKILL.md", &big)]),
        )
        .await
        .unwrap();
        assert!(
            answer["error"].as_str().unwrap().contains("over"),
            "{answer}"
        );
        assert!(!lamp.config.stage.exists(), "nothing was written");
    }

    #[tokio::test]
    async fn list_and_remove_are_the_helpers_kit_requests() {
        let lamp = lamp();
        let listed = json!([{"name": "desk-wave", "on": true}]);
        let asked = helper(&lamp, json!({ "done": listed }));
        assert_eq!(
            list(&lamp.helper).await.unwrap(),
            json!({"ok": true, "skills": listed})
        );
        let Value::Object(named) = json!({"name": "desk-wave"}) else {
            unreachable!()
        };
        let removed = remove(&lamp.helper, &named).await.unwrap();
        assert_eq!(removed["ok"], true);
        let Value::Object(bad) = json!({"name": "../x"}) else {
            unreachable!()
        };
        assert_eq!(remove(&lamp.helper, &bad).await.unwrap()["ok"], false);
        let asked: Vec<Value> = asked
            .lock()
            .unwrap()
            .iter()
            .map(|(line, _)| line.clone())
            .collect();
        assert_eq!(
            asked,
            [json!({"list_kit": {}}), json!({"remove_kit": "desk-wave"})]
        );
        drop(lamp.dir);
    }
}
