//! A skill's `do.task` step and its `grants` (#6071 PR 2, #6305): a skill
//! that reacts at once with its own steps and hands the slower part to the
//! lamp's agent, a script in its own `scripts/` folder. Off unless
//! `LAMP_SKILL_TASKS=on` ([`ENVIRONMENT`]), here, in the manage helper and
//! in the voice.
//!
//! - **The step**: `[[do]] task = { task = "<what to do>", run =
//!   "scripts/main.py" }`, alone in its `[[do]]` table, one a skill
//!   ([`TaskFile::step`]): `run` a plain file inside the skill's own
//!   `scripts/`, never a link or a path out of it.
//! - **Its grants**: `grants = [...]` at the top of `skill.toml`, each one
//!   of lamp-control's grants (`lamp_voice::skill_task_yes::GRANTS`), once
//!   each, never `skills` ([`grants_of`]); only beside a `do.task`. What
//!   the script may reach through lamp-control's `control.sock` with its
//!   one-run token (#6304), nothing more. With `LAMP_AGENT_SERVICES=on`, a
//!   linked service's grant too, `<code>-read` or `<code>-write` (#6432's
//!   names, `gmail-read`): the run's agent reaches that service only
//!   through lamp-control under it (`lamp-services mcp`); a Store or made
//!   skill's alone, never a pushed one's.
//! - **First kind only** ([`origin_refuses`]): a skill whose script came
//!   from the Skills Store (backend-reviewed, its `.package.json`'s
//!   `from_store`) or was pushed by the owner's own paired computer (the
//!   developer folder's). A skill made or added on the lamp (`made: here`),
//!   or put on by hand from a folder or a file, is not loaded with one,
//!   but for one the lamp's own model made, put on as a package, with
//!   `LAMP_MADE_SCRIPTS=on` ([`made_with_code`], #6307).
//! - **The yes** (kept by lamp-control, `lamp_control::task_yes`, never
//!   here: the first builder's ruling on #6059; this unit's
//!   `ProtectSystem=strict` gives it no write path to lamp-control's
//!   folder, and lamp-control records a yes from the voice's cgroup
//!   alone): recorded on the voice's yes
//!   (`lamp_voice::skill_task_yes::approve_by`) with the grants said back
//!   and the SHA-256 of the skill's folder ([`folder_sha256`]). At each run
//!   the folder is hashed again and lamp-control asked ([`yes_refuses`]):
//!   no yes, a yes for other bytes or grants, or lamp-control not reached
//!   hands nothing over, and the person is asked again.
//! - **Asked aloud** (#6071's V2): a run refused for want of the yes
//!   ([`WAITING`], [`CHANGED`]) asks the voice's say service to say the
//!   read-back itself and ask for the yes (`{"skill", "task_yes": true}`,
//!   [`ask_yes`]): the voice builds it from the skill on the lamp
//!   (`lamp_voice::skill_task_yes::asked_aloud`) and says it only where it
//!   can be said whole. Once a folder's SHA-256 a day at most
//!   ([`ASK_AGAIN_MS`]), at most [`ASKS_ALL`] across every skill in 24
//!   hours, one not said tried again after [`ASK_RETRY_MS`] at a later
//!   trigger ([`ASKS_FILE`] in `--state-dir`). On the yes, the task runs at
//!   its next trigger, never this one's.
//! - **Limits**: one `do.task` at a time a skill, and at most [`PER_SKILL`]
//!   a skill and [`ALL_SKILLS`] across every skill in any 24 hours
//!   ([`Runs`]); with `LAMP_SKILL_RUNS_VOICE_SHARE` set, none once what is
//!   left of the lamp's day on the relay is the voice's share
//!   ([`crate::relay_share`], #7342).
//! - **The hand-over** ([`HandOver::line`]): one line to lamp-tasks
//!   (`--tasks-socket`, #6306), answered when the run ends. The other steps
//!   of the skill (light, cue, say) run at once beside it.
//! - **What its agent found** ([`told`]): a run whose runner keeps its
//!   agent's last answer (Harness's or a make's, whatever its grants; never a fixed
//!   write's) ends with it in lamp-tasks' answer
//!   (`lamp_tasks::skill_task::tells_answer`), which is said to the owner
//!   sentence by sentence as exact words, never a turn for the model,
//!   as soon as the run ended, with no read's gate, held only while the
//!   lamp is private or paused (`crate::service_read::tell`, #7894), when
//!   its owner asked it by voice now (`asked_by_owner`); asked by anyone
//!   else, one short line at once and the read's gate; a run nobody asked
//!   keeps the read's gate. Nothing
//!   else of a run is told; the journal says only how many sentences were
//!   said.
//! - **Off**, a `do.task` loads and hands nothing over, and the journal
//!   says why ([`OFF`]); the skill's other steps still run.
use crate::package;
use lamp_voice::skill_task_yes::Agreement;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path},
    sync::Mutex,
    time::Duration,
};

/// The switch, here, in the manage helper and in the voice. `on` only.
pub const ENVIRONMENT: &str = lamp_voice::skill_task_yes::ENVIRONMENT;

#[cfg(any(test, feature = "share-fixture"))]
thread_local! {
    /// The switch as a test of this thread sets it.
    static ON_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a skill's tasks are on in this process.
pub fn on() -> bool {
    #[cfg(any(test, feature = "share-fixture"))]
    if let Some(on) = ON_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// The switch for this test's thread alone (another crate's test too,
/// with the `share-fixture` feature).
#[cfg(any(test, feature = "share-fixture"))]
pub fn set_on_here(on: Option<bool>) {
    ON_HERE.with(|here| here.set(on));
}

/// The lamp's agent's connectors' switch (`LAMP_AGENT_SERVICES`, `on`
/// only), here, in the manage helper, in the voice and in lamp-control,
/// which reads a skill's grants through this crate at each token's mint:
/// on, a `do.task` may carry a linked service's grant ([`grants_of`]).
pub const AGENT_SERVICES_ENVIRONMENT: &str = lamp_voice::made_skill::AGENT_SERVICES_ENVIRONMENT;

#[cfg(test)]
thread_local! {
    /// [`AGENT_SERVICES_ENVIRONMENT`] as a test of this thread sets it.
    static AGENT_SERVICES_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether [`AGENT_SERVICES_ENVIRONMENT`] is on in this process.
pub fn agent_services_on() -> bool {
    #[cfg(test)]
    if let Some(on) = AGENT_SERVICES_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(AGENT_SERVICES_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`agent_services_on`] for this test's thread alone.
#[cfg(test)]
pub fn set_agent_services_here(on: Option<bool>) {
    AGENT_SERVICES_HERE.with(|here| here.set(on));
}

/// What a `do.task` is told with the switch off: in the journal.
pub const OFF: &str =
    "do.task: not handed over: a skill's tasks are off on this lamp (LAMP_SKILL_TASKS is not on)";
/// The folder a `do.task`'s `run` is in.
pub const SCRIPTS: &str = "scripts";
/// The most bytes of a `do.task`'s `task`.
pub const MOST_TASK_BYTES: usize = 500;
/// The most runs a skill hands over in any 24 hours: 3 from 11 Nov, raised
/// on the owner's ask (15 Nov), since a presence skill fires each time
/// someone comes back to the desk and 3 ran out before lunch on lamp-9adf.
/// One run at a time, 840 s a run and the owner's yes stay the safety.
pub const PER_SKILL: usize = 20;
/// The most runs every skill together hands over in any 24 hours: 10 from
/// 11 Nov, raised with [`PER_SKILL`] (lamp-9adf's 10 were spent by 09:39 on
/// 15 Nov).
pub const ALL_SKILLS: usize = 100;
/// The window the bounds count in, milliseconds.
pub const DAY_MS: u64 = 86_400_000;
/// The longest a run is waited for: lamp-tasks answers the hand-over line
/// when the run ends.
pub const RUN_MOST: Duration = Duration::from_secs(15 * 60);
/// In `--state-dir`: when each skill's task was handed over, for the bounds.
pub const RUNS_FILE: &str = "task-runs.json";
/// In `--state-dir`: the told answers waiting for the read gate, each its
/// skill and when it began to wait, kept so one a restart of lamp-skills
/// drops unsaid is journalled at the next start ([`telling_dropped`],
/// #7180). Never a word of the answer.
pub const TELLING_FILE: &str = "task-telling.json";
/// What a task with no yes for its skill is told; the lamp then asks for
/// the yes itself ([`ask_yes`]).
pub const WAITING: &str =
    "do.task: not handed over: waiting for the owner's yes (the lamp says it back and asks)";
/// What a task whose folder or grants changed since the yes is told.
pub const CHANGED: &str = "do.task: not handed over: its script or grants changed since the owner's yes, so it asks again";
/// What a task is told when lamp-control, which keeps the owner's yes,
/// can't say.
pub const NO_CONTROL: &str =
    "do.task: not handed over: lamp-control, which keeps the owner's yes, can't be asked";

/// `task = { … }` in a `[[do]]` table, as the folder writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskFile {
    task: String,
    run: String,
    /// How what its agent found is told (#8089): only
    /// [`TELL_ONCE_WHILE_HOLDING`], written by the voice's make for a watch
    /// made to speak when something holds; none, every run's words said.
    #[serde(default)]
    tell: Option<String>,
}

/// A `do.task`'s `tell` for a watch made to speak when something holds
/// (`lamp_voice::make_no_cannot::TELL_ONCE`, #8089): what its agent found
/// is told once while it holds ([`watch_tells`]). The only `tell` there is.
pub const TELL_ONCE_WHILE_HOLDING: &str = lamp_voice::make_no_cannot::TELL_ONCE;

/// A `do.task` step as loaded: its words, its script's path in the
/// skill's folder, and the skill's own `[quiet]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskStep {
    pub task: String,
    /// Its words as the folder writes them, untrimmed: what a new skill's
    /// pack holds to the voice's own rule
    /// (`lamp_voice::made_skill::task_words_plain`, #7874), measured as the
    /// voice measures them.
    pub words: String,
    pub run: String,
    /// The skill's own `[quiet]`, local minutes: what its agent found
    /// ([`told`]) is held to it beside the lamp's quiet hours, as a
    /// `do.read`'s is ([`crate::service_read::ReadStep::quiet`]).
    pub quiet: Option<(u16, u16)>,
    /// A `run` step (#8158, [`TaskStep::run_step`]): its script run by
    /// lamp-tasks itself, with no agent, handed over as `skill_run`. Its
    /// `task` and `words` are [`RUN_WORDS`]. False for a `do.task`.
    pub direct: bool,
    /// Its `tell` is [`TELL_ONCE_WHILE_HOLDING`]: a watch made to speak
    /// when something holds, told once until a run finds it not holding
    /// ([`watch_tells`], #8089). False: every run's words are said.
    pub tell_once: bool,
}

/// What a `run` step stands for where a task's words go (the owner's yes
/// read-back, the hand-over line): it has none of its own (#8158).
pub const RUN_WORDS: &str = "run its own script";

/// The longest a `run` step's hand-over is waited for: lamp-tasks ends its
/// script at 30 s (`lamp_tasks::skill_run::RUN_WITHIN`), and the token's
/// mint and end take a few seconds at most.
pub const RUN_STEP_MOST: Duration = Duration::from_secs(60);

/// The one line the lamp says when a `run` step started by the person's
/// words failed (#8158): "<spoken name> couldn't finish this time.". A run
/// a trigger started says nothing; the journal says why.
pub fn run_failed_line(skill: &str) -> String {
    format!(
        "{} couldn't finish this time.",
        crate::task_sure::spoken_name(skill)
    )
}

/// Whether lamp-tasks' answer to a `run` step's hand-over says it
/// succeeded: its script exited 0 within its bound and said something
/// (`{"ok":true,...,"said":N}` with N at least 1).
pub fn run_succeeded(answer: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(answer.trim()).is_ok_and(|answer| {
        answer["ok"] == true && answer["said"].as_u64().is_some_and(|said| said > 0)
    })
}

/// What a `run` step's hand-over ended with (`sent`: lamp-tasks' answer,
/// or why none came), for a run the person's words started (`by_words`):
/// the journal's words, and the one line to say, if any (#8158). A run
/// that succeeded ([`run_succeeded`]) says nothing more (its script said
/// it); one that failed says [`run_failed_line`] only when the person's
/// words started it, and a trigger's says nothing.
pub fn run_outcome(
    skill: &str,
    sent: &Result<String, crate::service_write::Unrun>,
    by_words: bool,
) -> (String, Option<String>) {
    use crate::service_write::Unrun;
    let journal = match sent {
        Ok(answer) if run_succeeded(answer) => {
            let said = serde_json::from_str::<serde_json::Value>(answer.trim())
                .ok()
                .and_then(|answer| answer["said"].as_u64())
                .unwrap_or(0);
            return (
                format!("do.run: its script ran and said {said} line(s)"),
                None,
            );
        }
        Ok(answer) => match answered(answer) {
            Ok(_) => "do.run: failed: its script said nothing aloud".to_owned(),
            Err(why) => format!("do.run: failed: {why}"),
        },
        Err(Unrun::NotTaken(why) | Unrun::Unknown(why) | Unrun::NotMade(why)) => {
            format!("do.run: failed: {why}")
        }
    };
    let said = by_words.then(|| run_failed_line(skill));
    let journal = if said.is_some() {
        format!("{journal}; its line said, as the person's words started it")
    } else {
        format!("{journal}; nothing said, as a trigger started it")
    };
    (journal, said)
}

impl TaskStep {
    /// A `run = "scripts/main.py"` step of the skill in `dir` (#8158): a
    /// plain Python file inside the skill's own `scripts/`, as a task's
    /// `run` is ([`run_ok`]), with the skill's `[quiet]`.
    pub fn run_step(dir: &Path, run: &str, quiet: Option<(u16, u16)>) -> Result<Self, String> {
        run_ok(dir, run).map_err(|why| why.replacen("do.task: run", "do.run", 1))?;
        if !run.ends_with(".py") {
            return Err(format!(
                "do.run: {run:?} is a Python file, like \"{SCRIPTS}/main.py\""
            ));
        }
        Ok(Self {
            task: RUN_WORDS.to_owned(),
            words: RUN_WORDS.to_owned(),
            run: run.to_owned(),
            quiet,
            direct: true,
            tell_once: false,
        })
    }
}

impl TaskFile {
    /// The step of the skill in `dir`, with the skill's `[quiet]`, or why
    /// the folder's words are not one.
    pub fn step(self, dir: &Path, quiet: Option<(u16, u16)>) -> Result<TaskStep, String> {
        let task = self.task.trim();
        if task.is_empty() || task.len() > MOST_TASK_BYTES || task.chars().any(char::is_control) {
            return Err(format!(
                "do.task: task is 1 to {MOST_TASK_BYTES} bytes of words, with no control characters"
            ));
        }
        run_ok(dir, &self.run)?;
        let tell_once = match self.tell.as_deref() {
            None => false,
            Some(TELL_ONCE_WHILE_HOLDING) => true,
            Some(_) => {
                return Err(format!(
                    "do.task: tell is only \"{TELL_ONCE_WHILE_HOLDING}\", or left out"
                ));
            }
        };
        Ok(TaskStep {
            task: task.to_owned(),
            words: self.task.clone(),
            run: self.run,
            quiet,
            direct: false,
            tell_once,
        })
    }
}

/// Whether `run` is a plain file inside `dir`'s `scripts/`: relative, each
/// part a plain name (no `..`, no hidden one), at most four parts, and no
/// part of it a link.
fn run_ok(dir: &Path, run: &str) -> Result<(), String> {
    let not_inside = || {
        format!(
            "do.task: run {run:?} is a file inside the skill's own {SCRIPTS}/, like \"{SCRIPTS}/main.py\""
        )
    };
    let path = Path::new(run);
    let parts: Vec<&str> = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str().filter(|name| !name.starts_with('.')),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(not_inside)?;
    if parts.len() < 2 || parts.len() > 4 || parts[0] != SCRIPTS || run.contains('\\') {
        return Err(not_inside());
    }
    let mut at = dir.to_path_buf();
    for part in &parts {
        at.push(part);
        let meta = fs::symlink_metadata(&at)
            .map_err(|_| format!("do.task: run {run:?} is not in the skill's folder"))?;
        if meta.file_type().is_symlink() {
            return Err(format!("do.task: run {run:?}: a link, never followed"));
        }
    }
    if !fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_file()) {
        return Err(format!("do.task: run {run:?} is not a plain file"));
    }
    Ok(())
}

/// `grants = [...]` checked: each one of lamp-control's grants a script may
/// hold (`lamp_voice::skill_task_yes::GRANTS`), once each; never `skills`.
pub fn grants_of(grants: &[String]) -> Result<Vec<String>, String> {
    let mut kept: Vec<String> = Vec::new();
    for grant in grants {
        if grant == lamp_voice::skill_task_yes::NEVER {
            return Err(
                "grants: \"skills\" is never a script's: it never puts skills on the lamp".into(),
            );
        }
        // A linked service's grant (`gmail-read`), only with
        // LAMP_AGENT_SERVICES on: the run reaches that service through
        // lamp-control under it, and only the owner's yes names it.
        let service = agent_services_on() && lamp_voice::made_skill::service_grant(grant).is_some();
        if !service && lamp_voice::skill_task_yes::grant_named(grant).is_none() {
            let known: Vec<&str> = lamp_voice::skill_task_yes::GRANTS
                .iter()
                .map(|(name, _)| *name)
                .collect();
            return Err(format!(
                "grants: {:?} is not a grant: one of {known:?}",
                grant.chars().take(32).collect::<String>()
            ));
        }
        if kept.contains(grant) {
            return Err(format!("grants: {grant:?} is listed twice"));
        }
        kept.push(grant.clone());
    }
    Ok(kept)
}

/// The task grant that gives a run the public web (`LAMP_TASK_NET`,
/// `lamp_voice::skill_task_yes::NET`): a grant here, in the manage helper
/// and lamp-control while [`net_on`], never one of lamp-control's own.
pub const NET_GRANT: &str = lamp_voice::skill_task_yes::NET.0;

/// Whether the `net` grant's switch is on in this process.
pub fn net_on() -> bool {
    lamp_voice::skill_task_yes::net_on()
}

/// A skill made by the lamp's own model with code of its own (#6307): its
/// `do.task` loads only with this on, here and in the manage helper. `on`
/// only.
pub const MADE_ENVIRONMENT: &str = lamp_voice::made_skill::SCRIPTS_ENVIRONMENT;

#[cfg(any(test, feature = "share-fixture"))]
thread_local! {
    /// A made skill's code as a test of this thread sets it.
    static MADE_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill's code is on in this process.
pub fn made_on() -> bool {
    #[cfg(any(test, feature = "share-fixture"))]
    if let Some(on) = MADE_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(MADE_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// A made skill's code for this test's thread alone (another crate's test
/// too, with the `share-fixture` feature).
#[cfg(any(test, feature = "share-fixture"))]
pub fn set_made_here(on: Option<bool>) {
    MADE_HERE.with(|here| here.set(on));
}

/// Where the script of a skill whose `do.task` may run came from, as the
/// say-back says it, when it is the lamp's own model's ([`origin_refuses`]).
pub const FROM_MADE: &str = "the lamp's own model";

/// Whether the skill in `folder` is one the lamp's own model made with code
/// of its own (#6307), with [`made_on`]: its card says `made: here` and it
/// went on as a package (`.package.json`, as the manage helper's
/// `install_made` puts one on, a package said back and agreed to by its
/// SHA-256), not from the Store, nor pushed, nor put on from a folder.
pub fn made_with_code(folder: &Path, pushed: bool) -> bool {
    let card = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
    made_on()
        && !pushed
        && card.lines().any(|line| line.trim() == "made: here")
        && package::installed_from(folder).is_some_and(|installed| !installed.from_store)
}

/// Whether the skill in `folder` is an agent skill added from a file in the
/// app (`lamp_voice::upload_agent`), with `LAMP_UPLOAD_TO_AGENT` on: its
/// card says `made: here`, `added: file` and `agent: file`, it went on as a
/// package (the manage helper's `install_made`, held to
/// `lamp_voice::upload_agent::capped`), not from the Store nor pushed, and
/// its one task runs its file ([`lamp_voice::upload_agent::INSTRUCTIONS`]).
pub fn agent_from_file(folder: &Path, pushed: bool) -> bool {
    let card = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
    let toml = fs::read_to_string(folder.join("skill.toml")).unwrap_or_default();
    lamp_voice::upload_agent::on()
        && !pushed
        && card.lines().any(|line| line.trim() == "made: here")
        && card
            .lines()
            .any(|line| line.trim() == lamp_voice::made_skill::ADDED_FROM_FILE)
        && lamp_voice::upload_agent::is_agent_card(&card)
        && lamp_voice::upload_agent::capped_with(&toml, agent_services_on()).is_ok()
        && package::installed_from(folder).is_some_and(|installed| !installed.from_store)
}

/// Why the skill in `folder` may not carry a `do.task`, or none: only one
/// from the Skills Store (its `.package.json` says `from_store`, and its
/// card is not marked made or added here) or pushed by the owner's own
/// paired computer (`pushed`, the developer folder's), or one the lamp's
/// own model made with its code's switch on ([`made_with_code`], #6307).
pub fn origin_refuses(folder: &Path, pushed: bool) -> Option<String> {
    if made_with_code(folder, pushed) || agent_from_file(folder, pushed) {
        return None;
    }
    let card = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
    if card.lines().any(|line| {
        matches!(
            line.trim(),
            "made: here" | lamp_voice::made_skill::ADDED_FROM_FILE
        )
    }) {
        return Some(
            "do.task: a skill made or added on the lamp can't hand a task to a script yet".into(),
        );
    }
    if pushed || package::installed_from(folder).is_some_and(|installed| installed.from_store) {
        return None;
    }
    Some(
        "do.task: only a skill from the Skills Store or pushed by the owner's own computer may carry a script"
            .into(),
    )
}

/// The lamp's own records in a skill's folder, never the skill's: left out
/// of [`folder_sha256`].
pub const LAMP_RECORDS: [&str; 3] = [
    package::INSTALLED_FROM,
    crate::PUSHED_FROM,
    package::REVOKED,
];

/// Every plain file under `dir`, hidden ones too (a script may read a
/// dotfile beside it), by its path in the folder, but the lamp's own
/// records at its top ([`LAMP_RECORDS`]); a link, a name that is not
/// UTF-8 or has a control character, or a folder past a skill's bounds
/// refuses it.
fn hashed_files(dir: &Path) -> Result<package::Files, String> {
    let mut files = package::Files::new();
    let mut total = 0u64;
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        let entries =
            fs::read_dir(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("{}: {error}", folder.display()))?;
            let name = entry.file_name();
            let Some(name) = name
                .to_str()
                .filter(|name| !name.chars().any(char::is_control))
            else {
                return Err(format!("{}: not a plain name", entry.path().display()));
            };
            if prefix.is_empty() && LAMP_RECORDS.contains(&name) {
                continue;
            }
            let path = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            let meta =
                fs::symlink_metadata(entry.path()).map_err(|error| format!("{path}: {error}"))?;
            if meta.is_dir() {
                folders.push((entry.path(), path));
                continue;
            }
            if !meta.is_file() {
                return Err(format!("{path}: a link or not a plain file"));
            }
            total += meta.len();
            if total > package::MOST_BYTES || files.len() >= package::MOST_FILES {
                return Err(format!(
                    "more than {} files or {} bytes: too big for a skill",
                    package::MOST_FILES,
                    package::MOST_BYTES
                ));
            }
            let bytes = read_small(&entry.path(), meta.len())?
                .ok_or_else(|| format!("{path}: gone while read"))?;
            files.insert(path, bytes);
        }
    }
    Ok(files)
}

/// The SHA-256 of the skill folder `dir` as the yes is tied to it: every
/// file, hidden ones too, but the lamp's own records ([`hashed_files`]), by
/// its path in the folder in order, each as a line `SHA256  PATH` (as
/// `sha256sum` writes it), and those lines hashed together, lowercase hex.
/// One definition, for this program, the manage helper, the voice and
/// lamp-control's one-run token (#6304).
pub fn folder_sha256(dir: &Path) -> Result<String, String> {
    let files = hashed_files(dir)?;
    let mut listed = String::new();
    for (path, bytes) in &files {
        listed.push_str(&hex(&Sha256::digest(bytes)));
        listed.push_str("  ");
        listed.push_str(path);
        listed.push('\n');
    }
    Ok(hex(&Sha256::digest(listed.as_bytes())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A plain file's bytes, never through a link, at most `most`; none when
/// it isn't there.
fn read_small(path: &Path, most: u64) -> Result<Option<Vec<u8>>, String> {
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let mut bytes = Vec::new();
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 > most {
        return Err(format!("{}: more than {most} bytes", path.display()));
    }
    Ok(Some(bytes))
}

/// Why the skill `name`, its folder hashed `sha256` now and declaring
/// `grants`, may not hand its task over, by lamp-control's word at
/// `control` (`lamp_voice::skill_task_yes::agreed_by`), or none:
/// [`WAITING`] with no yes of its name, [`CHANGED`] with one for other
/// bytes or other grants, [`NO_CONTROL`] when lamp-control can't say. Only
/// asked: lamp-skills never writes a yes.
pub fn yes_refuses(
    control: &Path,
    name: &str,
    sha256: &str,
    grants: &[String],
) -> Option<&'static str> {
    match lamp_voice::skill_task_yes::agreed_by(control, name, sha256, grants) {
        Ok(Agreement::Agreed) => None,
        Ok(Agreement::Waiting) => Some(WAITING),
        Ok(Agreement::Changed) => Some(CHANGED),
        Err(_) => Some(NO_CONTROL),
    }
}

/// In `--state-dir`: when each skill's task was asked for its yes aloud,
/// by its folder's SHA-256, and whether it was said ([`ask_yes`]).
pub const ASKS_FILE: &str = "task-asks.json";
/// A folder's SHA-256 said aloud is asked again no sooner than this: once a
/// day at most, so a trigger that fires often never nags.
pub const ASK_AGAIN_MS: u64 = DAY_MS;
/// The most asks said aloud across every skill in any 24 hours.
pub const ASKS_ALL: usize = 3;
/// An ask the voice did not say (not said whole there, quiet hours, the
/// lamp busy) is tried again no sooner than this, at a later trigger.
pub const ASK_RETRY_MS: u64 = 10 * 60_000;
/// How long the voice may take to begin an ask: the trigger's moment, when
/// the person is there, not later.
pub const ASK_EXPIRES_MS: u64 = 60_000;

/// The priority a run's yes is asked at (#8414). Asked aloud just now, the
/// person waits for an answer: it is said as the lamp's next line, at the
/// voice's first urgent priority, which waits only the urgent quiet after
/// the last turn (1 s), not the 15 s a skill's own news waits. A trigger's
/// or a schedule's run, which nobody waits on, asks at the usual priority.
pub fn yes_ask_priority(by_words: bool) -> u8 {
    if by_words {
        lamp_voice::say::URGENT_FROM
    } else {
        lamp_voice::say::NORMAL_PRIORITY
    }
}

/// A run's own voice mark, taken ([`take_asked_by_voice`]: when the person
/// asked for `skill` aloud, if this run is that ask's), and the `task_yes`
/// line its yes is asked with, at [`yes_ask_priority`]: the one place
/// `hand_task` and `hand_run` build it, so neither can ask a run asked
/// aloud at the usual priority (Thirteen's ask on #8437).
pub fn take_yes_ask(skill: &str) -> (Option<u64>, serde_json::Value) {
    let asked_at = take_asked_by_voice(skill);
    let ask = serde_json::json!({
        "task_yes": true,
        "priority": yes_ask_priority(asked_at.is_some()),
        "expires_in_ms": ASK_EXPIRES_MS,
    });
    (asked_at, ask)
}
/// The say service's outcome of an ask said whole.
pub const SPOKEN: &str = "say: spoken";

/// One ask in [`ASKS_FILE`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct Asked {
    pub skill: String,
    pub sha256: String,
    pub at: u64,
    /// Said aloud (or being said); false: tried, not said.
    pub said: bool,
}

/// The most asks kept in [`ASKS_FILE`]: the ledger stays well under its
/// read cap however often triggers fire ([`prune_asks`]).
pub const ASKS_KEPT: usize = 64;

/// Why `skill`'s task, its folder hashed `sha256`, is not asked aloud at
/// `now_ms` by the asks in `asks`, or none: that very folder said within
/// [`ASK_AGAIN_MS`] or tried within [`ASK_RETRY_MS`], or [`ASKS_ALL`] said
/// across every skill in 24 hours. An ask after now (a clock set back)
/// counts as made now, so it never blocks every ask until that time. A
/// folder changed since is another SHA-256, so it asks again.
pub fn ask_refuses(asks: &[Asked], skill: &str, sha256: &str, now_ms: u64) -> Option<String> {
    let since = |asked: &Asked| now_ms.saturating_sub(asked.at);
    let this = |asked: &&Asked| asked.skill == skill && asked.sha256 == sha256;
    if asks
        .iter()
        .filter(this)
        .any(|asked| asked.said && since(asked) < ASK_AGAIN_MS)
    {
        return Some("asked aloud already today".into());
    }
    if asks
        .iter()
        .filter(this)
        .any(|asked| !asked.said && since(asked) < ASK_RETRY_MS)
    {
        return Some("tried lately, not said: kept for a later trigger".into());
    }
    let said = asks
        .iter()
        .filter(|asked| asked.said && since(asked) < DAY_MS)
        .count();
    (said >= ASKS_ALL).then(|| format!("the lamp's {ASKS_ALL} asks in 24 hours are said"))
}

/// The asks under way, one a skill.
static ASKING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Held while [`ASKS_FILE`] is read and written, never while the voice
/// says an ask: every skill's ask is counted in one ledger.
static LEDGER: Mutex<()> = Mutex::new(());

fn read_asks(state: &Path) -> Result<Vec<Asked>, String> {
    match read_small(&state.join(ASKS_FILE), 64 * 1024) {
        Ok(None) => Ok(Vec::new()),
        Ok(Some(bytes)) => {
            serde_json::from_slice(&bytes).map_err(|_| "its asks' ledger can't be read".into())
        }
        Err(_) => Err("its asks' ledger can't be read".into()),
    }
}

/// `asks` at `now_ms` as the ledger keeps them: an ask after now (a clock
/// set back) dated now, none older than a day, only the latest try not
/// said of each skill (a trigger that fires often keeps one, not one every
/// [`ASK_RETRY_MS`]), and at most [`ASKS_KEPT`], the oldest tries dropped
/// first. The asks said are at most [`ASKS_ALL`] a day, so all are kept.
pub fn prune_asks(asks: &mut Vec<Asked>, now_ms: u64) {
    for asked in asks.iter_mut() {
        asked.at = asked.at.min(now_ms);
    }
    asks.retain(|asked| now_ms - asked.at < DAY_MS);
    asks.sort_by_key(|asked| asked.at);
    let mut tried = BTreeSet::new();
    for at in (0..asks.len()).rev() {
        if !asks[at].said && !tried.insert(asks[at].skill.clone()) {
            asks.remove(at);
        }
    }
    while asks.len() > ASKS_KEPT {
        let oldest = asks.iter().position(|asked| !asked.said).unwrap_or(0);
        asks.remove(oldest);
    }
}

fn write_asks(state: &Path, asks: &[Asked]) -> Result<(), String> {
    let json = serde_json::to_vec(asks).map_err(|error| error.to_string())?;
    lamp_update::records::write_whole(&state.join(ASKS_FILE), &json, 0o644)
        .map_err(|error| format!("its asks' ledger: {error}"))
}

/// The yes to `skill`'s task, its folder hashed `sha256`, asked aloud at
/// `now_ms` through `say` (the voice's say service's `task_yes`, which says
/// the read-back itself, built from the skill on the lamp, and answers its
/// outcome), unless [`ask_refuses`] says not, or one is under way for it.
/// Counted in `state`'s [`ASKS_FILE`] as it begins, so asks at once are
/// held to [`ASKS_ALL`] too; one not [`SPOKEN`] is kept as tried, for a
/// later trigger. An unreadable ledger asks nothing. The journal's words,
/// never the task's.
pub fn ask_yes(
    skill: &str,
    sha256: &str,
    state: &Path,
    now_ms: u64,
    say: impl FnOnce() -> String,
) -> String {
    {
        let mut asking = ASKING.lock().unwrap_or_else(|poison| poison.into_inner());
        if !asking.insert(skill.to_owned()) {
            return "not asked aloud: its ask is under way".into();
        }
    }
    let ledger = || LEDGER.lock().unwrap_or_else(|poison| poison.into_inner());
    let said = (|| {
        {
            let _ledger = ledger();
            let mut asks = read_asks(state).map_err(|why| format!("not asked aloud: {why}"))?;
            prune_asks(&mut asks, now_ms);
            if let Some(why) = ask_refuses(&asks, skill, sha256, now_ms) {
                return Err(format!("not asked aloud: {why}"));
            }
            asks.push(Asked {
                skill: skill.to_owned(),
                sha256: sha256.to_owned(),
                at: now_ms,
                said: true,
            });
            write_asks(state, &asks).map_err(|why| format!("not asked aloud: {why}"))?;
        }
        let outcome = say();
        if outcome != SPOKEN {
            // Read again: another skill's ask may have been kept meanwhile.
            let _ledger = ledger();
            let mut asks =
                read_asks(state).map_err(|why| format!("asked aloud, {outcome}; {why}"))?;
            if let Some(asked) = asks
                .iter_mut()
                .find(|asked| asked.skill == skill && asked.sha256 == sha256 && asked.at == now_ms)
            {
                asked.said = false;
            }
            prune_asks(&mut asks, now_ms);
            write_asks(state, &asks).map_err(|why| format!("asked aloud, {outcome}; {why}"))?;
        }
        Ok(format!("asked aloud: {outcome}"))
    })()
    .unwrap_or_else(|why| why);
    ASKING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(skill);
    said
}

/// The runs under way, one a skill.
static UNDER_WAY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Without `--state-dir`, when each run was handed over, for the bounds.
static RUNS_HERE: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());
/// The skills run now as their owner asked by voice, each with when, for
/// that run's told answer ([`take_asked_by_voice`], #7180).
static ASKED_BY_VOICE: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// `skill` run now at `at_ms` as its owner asked by voice (a run now, the
/// voice's alone, `lamp_voice::made_run`), with
/// `lamp_voice::told_when_asked::ENVIRONMENT` on: its told answer may lift
/// the quiet (`lamp_voice::told_when_asked::lifted_until`).
pub fn asked_by_voice(skill: &str, at_ms: u64) {
    ASKED_BY_VOICE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(skill.to_owned(), at_ms);
}

/// When `skill` was last run now as its owner asked by voice, taken once:
/// by that run's hand-over, so no later trigger's run counts as asked.
pub fn take_asked_by_voice(skill: &str) -> Option<u64> {
    ASKED_BY_VOICE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(skill)
}

/// The skills whose last run marked as asked by voice ([`asked_by_voice`])
/// was asked by their owner (#7894, V2's 12:47 on #7902): a run now, which
/// the voice runs only for the owner's own line (`lamp_voice::made_run`,
/// `services::owner_hears`: the person scope naming the owner, seen saying
/// it alone), or any ask in the private room (`LAMP_PRIVATE_ROOM`, where
/// whoever speaks is the owner). Its told answer is then said at once.
static ASKED_BY_OWNER: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Whether `skill`'s run just marked asked by voice was its owner's
/// (`owners`), kept with that mark ([`ASKED_BY_OWNER`]).
pub fn asked_by_owner(skill: &str, owners: bool) {
    let mut asked = ASKED_BY_OWNER
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if owners {
        asked.insert(skill.to_owned());
    } else {
        asked.remove(skill);
    }
}

/// Whether `skill`'s last run asked by voice was its owner's, taken once
/// with [`take_asked_by_voice`] by that run's hand-over.
pub fn take_asked_by_owner(skill: &str) -> bool {
    ASKED_BY_OWNER
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(skill)
}

/// A skill's task under way: the skill is free for its next when it ends
/// ([`Drop`]).
#[derive(Debug)]
pub struct Runs {
    skill: String,
}

impl Drop for Runs {
    fn drop(&mut self) {
        UNDER_WAY
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&self.skill);
    }
}

/// Every run in `runs` counted within the day before `now_ms`: past the
/// bounds for `skill`, or after now (a clock set back), is full.
fn bounded(runs: &[(String, u64)], skill: &str, now_ms: u64) -> Result<(), String> {
    if runs.iter().any(|(_, at)| *at > now_ms) {
        return Err("do.task: not handed over: its runs' ledger has one after now".into());
    }
    let today: Vec<&(String, u64)> = runs
        .iter()
        .filter(|(_, at)| now_ms.saturating_sub(*at) < DAY_MS)
        .collect();
    if today.iter().filter(|(name, _)| name == skill).count() >= PER_SKILL {
        return Err(format!(
            "do.task: not handed over: its {PER_SKILL} runs in 24 hours are spent"
        ));
    }
    if today.len() >= ALL_SKILLS {
        return Err(format!(
            "do.task: not handed over: the skills' {ALL_SKILLS} runs in 24 hours are spent"
        ));
    }
    Ok(())
}

/// What a skill's task is told while its last is still under way.
const STILL_UNDER_WAY: &str = "do.task: not handed over: its last task is still under way";
/// What a skill's task is told with no `--state-dir` to count it in.
const NO_STATE: &str = "do.task: not handed over: no --state-dir, so its runs aren't counted";
/// The words before why in each of [`hand`]'s refusals.
pub const NOT_HANDED: &str = "do.task: not handed over: ";

/// The runs counted, as `state`'s [`RUNS_FILE`] keeps them (or, without
/// one, this program's own count); one that can't be read, why.
fn ledger(state: Option<&Path>) -> Result<Vec<(String, u64)>, String> {
    const UNREAD: &str = "do.task: not handed over: its runs' ledger can't be read";
    match state {
        Some(state) => match read_small(&state.join(RUNS_FILE), 64 * 1024) {
            Ok(None) => Ok(Vec::new()),
            Ok(Some(bytes)) => serde_json::from_slice(&bytes).map_err(|_| UNREAD.to_owned()),
            Err(_) => Err(UNREAD.into()),
        },
        None => Ok(RUNS_HERE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()),
    }
}

/// Why [`hand`] would refuse `skill`'s task at `now_ms` whatever the
/// owner's yes: the switch off, no `state` (`--state-dir`), its last still
/// under way, past the bounds of [`begin`]'s ledger (one unreadable is
/// full), or past the voice's share of the day ([`crate::relay_share`]).
/// Read only: nothing is counted or written, and a run that passes
/// here is still held to [`hand`] and [`begin`], the real gate.
pub fn would_refuse(skill: &str, state: Option<&Path>, now_ms: u64) -> Option<String> {
    if !on() {
        return Some(OFF.into());
    }
    let Some(state) = state else {
        return Some(NO_STATE.into());
    };
    if UNDER_WAY
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .contains(skill)
    {
        return Some(STILL_UNDER_WAY.into());
    }
    ledger(Some(state))
        .and_then(|runs| bounded(&runs, skill, now_ms))
        .and_then(|()| voice_share(now_ms))
        .err()
}

/// Refused once what is left of the lamp's day on the relay is the voice's
/// share, with `LAMP_SKILL_RUNS_VOICE_SHARE` set (#7342,
/// [`crate::relay_share`]); off, never.
fn voice_share(now_ms: u64) -> Result<(), String> {
    match crate::relay_share::would_refuse(now_ms) {
        Some(why) => Err(format!("{NOT_HANDED}{why}")),
        None => Ok(()),
    }
}

/// `skill`'s task begun at `now_ms`, if it may be: none of its own under
/// way, and within the bounds kept in `state`'s [`RUNS_FILE`] (or, without
/// one, this program's own count); an unreadable ledger counts as full.
/// The run is counted as it begins.
pub fn begin(skill: &str, state: Option<&Path>, now_ms: u64) -> Result<Runs, String> {
    let mut under_way = UNDER_WAY
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if under_way.contains(skill) {
        return Err(STILL_UNDER_WAY.into());
    }
    let mut runs = ledger(state)?;
    bounded(&runs, skill, now_ms)?;
    voice_share(now_ms)?;
    runs.retain(|(_, at)| now_ms.saturating_sub(*at) < DAY_MS);
    runs.push((skill.to_owned(), now_ms));
    match state {
        Some(state) => {
            let path = state.join(RUNS_FILE);
            let json = serde_json::to_vec(&runs).map_err(|error| error.to_string())?;
            lamp_update::records::write_whole(&path, &json, 0o644)
                .map_err(|error| format!("do.task: not handed over: its runs' ledger: {error}"))?;
        }
        None => {
            *RUNS_HERE
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = runs;
        }
    }
    under_way.insert(skill.to_owned());
    Ok(Runs {
        skill: skill.to_owned(),
    })
}

/// One `do.task` handed to lamp-tasks (#6306): what it receives on its
/// socket, as one line, and answers when the run ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandOver<'a> {
    pub skill: &'a str,
    pub step: &'a TaskStep,
    /// The skill's folder on the lamp, which its script is in.
    pub folder: &'a Path,
    /// The folder's SHA-256 as hashed for this run, which the yes holds.
    pub sha256: &'a str,
    /// The grants the yes covers: lamp-control's one-run token's (#6304).
    pub grants: &'a [String],
}

impl HandOver<'_> {
    /// `{"op": "skill_task", "skill", "task", "run", "folder", "sha256",
    /// "grants"}`: the contract lamp-tasks' hand-over takes (#6306); a
    /// `run` step's `op` is `skill_run` (#8158), its `task` [`RUN_WORDS`].
    pub fn line(&self) -> String {
        serde_json::json!({
            "op": if self.step.direct { "skill_run" } else { "skill_task" },
            "skill": self.skill,
            "task": self.step.task,
            "run": self.step.run,
            "folder": self.folder.to_string_lossy(),
            "sha256": self.sha256,
            "grants": self.grants,
        })
        .to_string()
    }
}

/// Where a skill's task is handed over: the program's `--state-dir`, where
/// the runs' ledger is, lamp-control's owner's socket, which keeps the
/// owner's yes (`lamp_voice::skill_task_yes::CONTROL_SOCKET`), and
/// lamp-tasks' socket (`--tasks-socket`, #6306).
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub state: Option<&'a Path>,
    pub control: &'a Path,
    pub socket: Option<&'a Path>,
    /// The run was started for the voice's named call (#8475,
    /// [`take_named_ask`]): its hand-over line says so
    /// ([`ASKED_ALOUD`]), so lamp-tasks asks its token of lamp-control so
    /// marked. Every other run (a trigger's, a schedule's, another asker's
    /// call): false, and each of its writes keeps its yes.
    pub asked_aloud: bool,
}

/// The hand-over line's key for a run started for the voice's named call
/// (#8475, [`Place::asked_aloud`]): `true`, or absent.
pub const ASKED_ALOUD: &str = "asked_aloud";

/// The skills whose run is being started now for the voice's named call
/// (#8475, the first builder's P1 on #8550): marked by `lamp-skills`' call
/// handling just before it starts that run ([`named_ask`]), taken by its
/// task's hand-over as it begins ([`take_named_ask`]), on the main loop,
/// so no trigger's run comes between; what the start left untaken is let
/// go at once ([`forget_named_ask`]).
static NAMED_ASKS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// `skill`'s run about to start is the voice's named call's (#8475).
pub fn named_ask(skill: &str) {
    NAMED_ASKS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(skill.to_owned());
}

/// Whether `skill`'s run handed over now is the voice's named call's,
/// taken once: a later run of it, whoever starts it, is not.
pub fn take_named_ask(skill: &str) -> bool {
    NAMED_ASKS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(skill)
}

/// `skill`'s mark let go, taken or not: its run started, or never did.
pub fn forget_named_ask(skill: &str) {
    let _ = take_named_ask(skill);
}

/// The folder a skill's task is handed over from: `name` under the lamp's
/// skills `root`, or, for one the owner's computer pushed (`pushed`), under
/// the developer folder `dev` (on a lamp [`crate::PUSHED_DIR`]), the one
/// other place lamp-tasks and lamp-control take. `None` for a pushed skill
/// with no developer folder or whose name is on the lamp under `root`
/// ([`lamp_has_skill_named`]), or a name that is not a plain one.
pub fn folder_of(
    root: &Path,
    dev: Option<&Path>,
    name: &str,
    pushed: bool,
) -> Option<std::path::PathBuf> {
    let mut parts = Path::new(name).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(part)), None) if part == name && !name.starts_with('.')
    ) {
        return None;
    }
    Some(if pushed {
        if lamp_has_skill_named(root, name) {
            return None;
        }
        dev?.join(name)
    } else {
        root.join(name)
    })
}

/// Whether anything named `name` (a plain name) is under the lamp's skills
/// `root`: a folder, a file or a link, never followed (`symlink_metadata`).
/// While one is, a pushed skill of that name is not loaded or handed over
/// here, lamp-control hashes `root/<name>` at the mint, and lamp-tasks
/// refuses the pushed folder (`lamp_tasks::skill_task::lamp_has_skill_named`,
/// the same rule written again there): one name, one folder, in all three
/// (SubDarren's P2 on #6608).
pub fn lamp_has_skill_named(root: &Path, name: impl AsRef<Path>) -> bool {
    std::fs::symlink_metadata(root.join(name)).is_ok()
}

/// The `do.task` `step` of the skill `skill` in `folder`, declaring
/// `grants`, handed over at `now_ms` through `send` (the socket and the
/// line; lamp-tasks' answer), or why not: the journal's words. With the
/// switch off, nothing ([`OFF`]); with no yes for the folder as it is now
/// and these grants, nothing ([`WAITING`], [`CHANGED`]), unless
/// `LAMP_TASK_NO_YES` is on (#8475, [`crate::task_no_yes_on`]: no yes is
/// asked, of lamp-control or aloud), and the yes is
/// asked aloud through `say_yes` ([`ask_yes`]): the run waits for its next
/// trigger once agreed, never for this one; past the bounds or
/// with its last still under way, nothing. The run is counted once it is
/// handed over, and the skill holds its one place until `send` returns. A
/// run lamp-tasks refused before its agent began
/// ([`crate::service_write::Unrun::NotTaken`]: busy with another skill's,
/// its agent not started, or not reached) is taken back off the ledger
/// ([`uncount`]): nothing of it ran, so it spends none of the day's runs.
#[allow(clippy::too_many_arguments)] // the run's two ways out, lamp-tasks and the voice, each its own
pub fn hand(
    skill: &str,
    step: &TaskStep,
    folder: &Path,
    grants: &[String],
    place: Place<'_>,
    now_ms: u64,
    send: impl FnOnce(&Path, &str) -> Result<String, crate::service_write::Unrun>,
    say_yes: impl FnOnce() -> String,
) -> String {
    if !on() {
        return OFF.into();
    }
    let Some(state) = place.state else {
        return NO_STATE.into();
    };
    let sha256 = match folder_sha256(folder) {
        Ok(sha256) => sha256,
        Err(why) => return format!("do.task: not handed over: its folder can't be read: {why}"),
    };
    // A core variant's task is pre-approved (`crate::core_agent::pre_approved`,
    // the first builder's 08:57): no yes is asked, aloud or of lamp-control.
    // With `LAMP_TASK_NO_YES` on (#8475, [`crate::task_no_yes_on`]) no
    // folder yes is asked for any skill: handed over at once, whoever
    // started the run; lamp-control mints its declared grants at the mint.
    let pre_approved = grants.is_empty() && crate::core_agent::pre_approved(folder);
    let no_yes = crate::task_no_yes_on();
    if let Some(why) = (!pre_approved && !no_yes)
        .then(|| yes_refuses(place.control, skill, &sha256, grants))
        .flatten()
    {
        // No yes for the folder as it is (#6071's V2): the lamp asks for
        // it itself, once a folder, never lamp-control's no answer.
        if why == WAITING || why == CHANGED {
            return format!("{why}; {}", ask_yes(skill, &sha256, state, now_ms, say_yes));
        }
        return why.into();
    }
    let Some(socket) = place.socket else {
        return "do.task: not handed over: no lamp-tasks hand-over on this lamp yet (--tasks-socket, #6306)".into();
    };
    let _runs = match begin(skill, Some(state), now_ms) {
        Ok(runs) => runs,
        Err(why) => return why,
    };
    let mut line = HandOver {
        skill,
        step,
        folder,
        sha256: &sha256,
        grants,
    }
    .line();
    // Started for the voice's named call (#8475): said so, and only then,
    // so every other run's line is as before.
    if place.asked_aloud
        && let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&line)
    {
        value[ASKED_ALOUD] = serde_json::json!(true);
        line = value.to_string();
    }
    // A watch told once while it holds, with `LAMP_WATCH_HOLDS` on
    // (#10046): marked, so its agent is asked for the holds head.
    if step.tell_once
        && holds_on()
        && let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&line)
    {
        value[WATCH_MARK] = serde_json::json!(true);
        line = value.to_string();
    }
    match send(socket, &line) {
        Ok(said) => format!("do.task: handed to lamp-tasks: {said}"),
        Err(crate::service_write::Unrun::NotTaken(why)) => match uncount(skill, state, now_ms) {
            Ok(()) => format!("do.task: lamp-tasks did not take it: {why}; not counted"),
            Err(error) => {
                format!("do.task: lamp-tasks did not take it: {why}; still counted: {error}")
            }
        },
        Err(crate::service_write::Unrun::Unknown(why)) => {
            format!("do.task: lamp-tasks did not take it: {why}")
        }
        // Harness never made its run, though lamp-tasks asked once more
        // (#7092): nothing ran, but its first launch may have reached
        // Harness, so it stays counted, as an unknown end does.
        Err(crate::service_write::Unrun::NotMade(why)) => {
            format!("do.task: its run was never made, though lamp-tasks asked once more: {why}")
        }
    }
}

/// `skill`'s run counted at `at_ms` by [`begin`] taken back off `state`'s
/// [`RUNS_FILE`], once lamp-tasks refused it before its agent began: one
/// entry, that run's own, and none if it is gone.
fn uncount(skill: &str, state: &Path, at_ms: u64) -> Result<(), String> {
    // Held as `begin` holds it, so no other run's count is lost between
    // the read and the write.
    let _under_way = UNDER_WAY
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let path = state.join(RUNS_FILE);
    let mut runs: Vec<(String, u64)> = match read_small(&path, 64 * 1024) {
        Ok(Some(bytes)) => serde_json::from_slice(&bytes)
            .map_err(|_| "its runs' ledger can't be read".to_owned())?,
        Ok(None) => return Ok(()),
        Err(_) => return Err("its runs' ledger can't be read".into()),
    };
    let Some(at) = runs
        .iter()
        .position(|(name, at)| name == skill && *at == at_ms)
    else {
        return Ok(());
    };
    runs.remove(at);
    let json = serde_json::to_vec(&runs).map_err(|error| error.to_string())?;
    lamp_update::records::write_whole(&path, &json, 0o644)
        .map_err(|error| format!("its runs' ledger: {error}"))
}

/// `skill`'s told answer begins to wait at `at_ms`: kept in `state`'s
/// [`TELLING_FILE`] until [`telling_ends`].
pub fn telling_begins(state: &Path, skill: &str, at_ms: u64) -> Result<(), String> {
    telling_change(state, |waiting| waiting.push((skill.to_owned(), at_ms)))
}

/// `skill`'s told answer that began to wait at `at_ms` ended, said or
/// skipped: taken off `state`'s [`TELLING_FILE`].
pub fn telling_ends(state: &Path, skill: &str, at_ms: u64) -> Result<(), String> {
    telling_change(state, |waiting| {
        if let Some(at) = waiting
            .iter()
            .position(|(name, at)| name == skill && *at == at_ms)
        {
            waiting.remove(at);
        }
    })
}

/// At lamp-skills' start: the told answers still kept as waiting, which a
/// restart dropped unsaid, each its skill and when it began to wait; then
/// none are kept.
pub fn telling_dropped(state: &Path) -> Result<Vec<(String, u64)>, String> {
    let mut dropped = Vec::new();
    telling_change(state, |waiting| dropped = std::mem::take(waiting))?;
    Ok(dropped)
}

/// The told answers waiting, read from `state`'s [`TELLING_FILE`], changed
/// by `change` and written back whole, under one lock so no other wait's
/// entry is lost between the read and the write. A list that can't be
/// parsed starts again empty, so it heals: only a restart's line for what
/// it held is lost, never an answer.
fn telling_change(
    state: &Path,
    change: impl FnOnce(&mut Vec<(String, u64)>),
) -> Result<(), String> {
    static TELLING: Mutex<()> = Mutex::new(());
    let _held = TELLING.lock().unwrap_or_else(|poison| poison.into_inner());
    let path = state.join(TELLING_FILE);
    let (mut waiting, unparsed): (Vec<(String, u64)>, bool) = match read_small(&path, 64 * 1024) {
        Ok(Some(bytes)) => serde_json::from_slice(&bytes)
            .map_or_else(|_| (Vec::new(), true), |waiting| (waiting, false)),
        Ok(None) => (Vec::new(), false),
        Err(_) => return Err("its told answers' list can't be read".into()),
    };
    let before = waiting.clone();
    change(&mut waiting);
    if waiting == before && !unparsed {
        return Ok(());
    }
    let json = serde_json::to_vec(&waiting).map_err(|error| error.to_string())?;
    lamp_update::records::write_whole(&path, &json, 0o644)
        .map_err(|error| format!("its told answers' list: {error}"))
}

/// lamp-tasks' answer to a hand-over line, as the journal says it: its
/// task's number, or its refusal's code and words.
pub fn answered(answer: &str) -> Result<String, String> {
    let answer: serde_json::Value = serde_json::from_str(answer.trim())
        .map_err(|_| "its answer is not one line of JSON".to_owned())?;
    let cut = |text: &str| text.chars().take(200).collect::<String>();
    match answer.get("ok").and_then(serde_json::Value::as_bool) {
        Some(true) => Ok(match answer.get("id").and_then(serde_json::Value::as_u64) {
            Some(id) => format!("its run ended, task {id}"),
            None => "its run ended".to_owned(),
        }),
        _ => Err(format!(
            "{}: {}",
            cut(answer["error"].as_str().unwrap_or("refused")),
            cut(answer["message"].as_str().unwrap_or(""))
        )),
    }
}

/// lamp-tasks' code for a run granted `net` (`LAMP_TASK_NET`) it refused
/// before anything of it ran, because the lamp's agent can't be given its
/// way out (`lamp_tasks::skill_task::NO_NET`, #7200): a gateway default
/// such as OpenClaw, or a wrapper whose round hasn't run.
pub const NO_NET: &str = "no_net";

/// What the lamp says aloud when lamp-tasks refused a run as [`NO_NET`]:
/// the person asked for something that needs the internet, and hearing
/// nothing would leave them waiting.
pub const NO_NET_SAID: &str =
    "I can't run that one: it needs the internet, and this lamp's agent can't reach it yet.";

/// The plain line to say of lamp-tasks' answer to a hand-over (`answer`)
/// when it refused the run in a way the person must hear: [`NO_NET_SAID`]
/// for [`NO_NET`]. None for any other answer.
pub fn refusal_said(answer: &str) -> Option<&'static str> {
    let answer: serde_json::Value = serde_json::from_str(answer.trim()).ok()?;
    (answer.get("ok").and_then(serde_json::Value::as_bool) != Some(true)
        && answer["error"] == NO_NET)
        .then_some(NO_NET_SAID)
}

/// In `--state-dir`: when each skill's [`NO_NET_SAID`] was last said for a
/// run nobody asked by voice ([`refusal_said_today`], #8089).
pub const REFUSALS_SAID_FILE: &str = "task-refusals-said.json";

/// [`refusal_said`] at most once per skill in any [`DAY_MS`] for a run
/// nobody asked by voice (`asked` false: a trigger's or a clock watch's,
/// #8089, Twelve's P2 on the HOLD: on a lamp whose agent can't reach the
/// internet, a watch every 90 minutes would say "I can't run that one…"
/// 16 times a day, since a refused run isn't counted against the day).
/// A run asked by voice now is always answered: the person who just asked
/// would hear nothing else. Each one said is kept in `state`'s
/// [`REFUSALS_SAID_FILE`]; a ledger that can't be read says it, as before.
///
/// None: not such a refusal. Some(None): one already said today, held
/// back, still a refusal, so the run's failed line stays held back with it
/// (Seventh's P2 on #8706: else a watch every 90 minutes told "… didn't
/// finish this time." as news all day). Some(Some(line)): to say.
pub fn refusal_said_today(
    state: Option<&Path>,
    skill: &str,
    answer: &str,
    asked: bool,
    now_ms: u64,
) -> Option<Option<&'static str>> {
    let line = refusal_said(answer)?;
    let Some(state) = state else {
        return Some(Some(line));
    };
    let said = ledger_change(
        state,
        REFUSALS_SAID_FILE,
        |said: &mut Vec<(String, u64)>| {
            said.retain(|(_, at)| now_ms.saturating_sub(*at) < DAY_MS);
            let today = said.iter().any(|(name, _)| name == skill);
            if asked || !today {
                said.retain(|(name, _)| name != skill);
                said.push((skill.to_owned(), now_ms));
            }
            asked || !today
        },
    );
    Some(match said {
        Ok(true) => Some(line),
        Ok(false) => {
            eprintln!(
                "lamp-skills: skill:{skill}: do.task: its refusal was said today already: not said again"
            );
            None
        }
        Err(error) => {
            eprintln!("lamp-skills: skill:{skill}: do.task: its refusal: {error}");
            Some(line)
        }
    })
}

/// In `--state-dir`: the clock watches whose condition was told and hasn't
/// stopped holding since, each its skill and the folder's sha256 its told
/// run was handed over with ([`watch_tells`], #8089).
pub const WATCH_TOLD_FILE: &str = "task-watch-told.json";

/// How a run of a skill's task ended, as a clock watch reads it
/// ([`watch_tells`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// It ended well and its agent's answer has words to say ([`told`]):
    /// the watch's condition holds.
    Words,
    /// It ended well with no words (none, or a lone dash, as its brief
    /// asks when the condition doesn't hold,
    /// `lamp_voice::make_no_cannot::SCRIPT`): it doesn't hold now.
    Silent,
    /// Refused, failed or unread: nothing is known of the condition.
    Failed,
    /// A watch's run marked [`WATCH_MARK`] (#10046) that ended well with
    /// words that never said the condition holds: no [`HOLDS_HEAD`], and
    /// lamp-tasks' judge ([`HOLDS_FIELD`]) said neither yes nor no, or
    /// wasn't asked. Never told unasked, and its mark is left as it was.
    Unsure,
}

/// The switch (#10046): `on` only. With it, a `do.task` told once while it
/// holds ([`TaskStep::tell_once`]) is handed over marked [`WATCH_MARK`]
/// (but for a run asked by voice now, [`unmarked_if_asked`]), so lamp-tasks
/// asks its agent to start its answer with [`HOLDS_HEAD`] only when what it
/// checks holds now, and judges an answer without it ([`HOLDS_FIELD`]);
/// and its run is read by [`watch_ran`]. Off, a watch's run is read by
/// [`ran`] as before, where any words count as holding. lamp-skills and
/// lamp-tasks go on the same train: an earlier lamp-tasks refuses the mark.
pub const HOLDS_ENVIRONMENT: &str = "LAMP_WATCH_HOLDS";

#[cfg(test)]
thread_local! {
    /// [`HOLDS_ENVIRONMENT`] as a test of this thread sets it.
    static HOLDS_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether [`HOLDS_ENVIRONMENT`] is on in this process.
pub fn holds_on() -> bool {
    #[cfg(test)]
    if let Some(on) = HOLDS_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(HOLDS_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`holds_on`] for this test's thread alone.
#[cfg(test)]
pub fn set_holds_here(on: Option<bool>) {
    HOLDS_HERE.with(|here| here.set(on));
}

/// The hand-over line's field, `true`, for a watch's run (#10046,
/// [`HOLDS_ENVIRONMENT`]): lamp-tasks reads it as `HandOver::watch` and
/// asks the agent for [`HOLDS_HEAD`] (`lamp_tasks::skill_task::WATCH_LINE`).
pub const WATCH_MARK: &str = "watch";

/// How a watch's agent starts its answer when, and only when, what it
/// checks holds now (#10046): the lamp's sign that it holds, never said
/// ([`watch_ran`] leaves it out of a marked watch's words; [`told`] is as
/// before, so a run read any other way says its words unchanged). Read by
/// [`after_holds_head`], markdown around the word aside (`**Holds**:`).
pub const HOLDS_HEAD: &str = "holds:";

/// The field of lamp-tasks' answer for a marked watch's run whose words
/// have no [`HOLDS_HEAD`] (#10046, `lamp_tasks::watch_judge`): `true` when
/// the lamp's model, asked once with the task and the words, said they say
/// the condition holds now; `false` when it said they don't; absent when it
/// was unsure, late or not reached.
pub const HOLDS_FIELD: &str = "holds";

/// Whether a hand-over `line` is marked [`WATCH_MARK`].
pub fn watch_marked(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|line| line[WATCH_MARK] == true)
}

/// The hand-over `line` without its [`WATCH_MARK`] for a run asked by voice
/// now (`asked`, #10046's P2): lamp-tasks never asks the agent for the
/// head or the dash, so the person who asked hears what it found. The
/// made brief its script prints (`lamp_voice::make_no_cannot::SCRIPT`)
/// still asks for a lone dash when it doesn't hold, so the agent may still
/// answer one and the person hear nothing, as before #10046. Any other
/// line, as it is.
pub fn unmarked_if_asked(line: &str, asked: bool) -> std::borrow::Cow<'_, str> {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(serde_json::Value::Object(mut fields)) if asked && fields.contains_key(WATCH_MARK) => {
            fields.remove(WATCH_MARK);
            serde_json::Value::Object(fields).to_string().into()
        }
        _ => line.into(),
    }
}

/// A `do.task`'s hand-over line as sent, and how its answer is read
/// ([`watch_sent`], #10046): the one place a watch's mark and a voice ask
/// meet, so the line and its reading never disagree.
#[derive(Debug)]
pub struct Sent<'a> {
    /// The line to send: unmarked for a run asked by voice.
    pub line: std::borrow::Cow<'a, str>,
    /// Sent marked: read by [`watch_ran`].
    watch: bool,
    /// A watch's line unmarked as a voice asked its run: its agent was
    /// never asked for the head, so its words never say it holds.
    asked_watch: bool,
}

/// `line` as [`hand`] wrote it, for a run asked by voice (`asked`: its
/// asked time is known, `take_yes_ask`, whatever its window): a watch's
/// line goes unmarked ([`unmarked_if_asked`]) and its words are read as
/// [`Ran::Unsure`] instead of holding ([`Sent::read`]), so the person who
/// asked hears them within the asked window and, once it lapsed (a run
/// that ended more than 5 minutes after the ask), they are never told
/// unasked nor mark the watch told (the re-review's P2 on #10046).
pub fn watch_sent(line: &str, asked: bool) -> Sent<'_> {
    let marked = watch_marked(line);
    let line = unmarked_if_asked(line, asked);
    let watch = watch_marked(&line);
    Sent {
        line,
        watch,
        asked_watch: marked && !watch,
    }
}

impl Sent<'_> {
    /// How lamp-tasks' `answer` to this line ended and what of it can be
    /// said: [`watch_ran`] for a marked line; else [`ran`] and [`told`], a
    /// voice-asked watch's holding words [`Ran::Unsure`].
    pub fn read(&self, answer: &str) -> (Ran, Option<Vec<String>>) {
        if self.watch {
            return watch_ran(answer);
        }
        match ran(answer) {
            Ran::Words if self.asked_watch => (Ran::Unsure, told(answer)),
            how => (how, told(answer)),
        }
    }
}

/// What a hand-over `line` carries that an earlier lamp-tasks refuses
/// ([`without_getting_ready_if_refused`]), in the journal's words.
pub fn refused_fields(line: &str) -> String {
    let Ok(serde_json::Value::Object(fields)) = serde_json::from_str(line) else {
        return String::new();
    };
    [
        ("tell_getting_ready", "the getting-ready notice"),
        (ASKED_ALOUD, "the named-ask mark"),
        (WATCH_MARK, "the watch's mark (#10046: its run stays quiet)"),
    ]
    .iter()
    .filter(|(field, _)| fields.contains_key(*field))
    .map(|(_, said)| *said)
    .collect::<Vec<_>>()
    .join(", ")
}

/// `text` after a leading [`HOLDS_HEAD`], or none when it doesn't start
/// with it: case, whitespace, markdown and a list or quote marker before
/// the word aside (`- `, `* `, `> `, `• `, `1. `, the fourth read's P3), and
/// markdown between the word and its colon (`**Holds**:`, the third
/// read's P3). None too when the words after it open with a denial
/// ([`HOLDS_DENIALS`]): "holds: no, Solana is at $60" is read as words with
/// no head (Reviewer 3's P2 on #10101). `lamp_tasks::watch_judge::asks`
/// reads it the same way.
pub fn after_holds_head(text: &str) -> Option<&str> {
    after_head(text, true).filter(|after| !denies(after))
}

/// The words that, opening what follows a [`HOLDS_HEAD`], say it doesn't
/// hold ("holds: not yet."), so the head is no sign it holds and the judge
/// decides (Reviewer 3's P2 on #10101). Twin of
/// `lamp_tasks::watch_judge::DENIALS`.
pub const HOLDS_DENIALS: [&str; 19] = [
    "no", "not", "none", "nope", "false", "never", "doesn't", "isn't", "hasn't", "didn't", "don't",
    "won't", "wasn't", "aren't", "can't", "cannot", "nothing", "unclear", "unknown",
];

/// Whether `after` (a head's words) opens with one of [`HOLDS_DENIALS`],
/// or with "it", "it's" or "it is" and then one ("it's not above"): case
/// aside, whole words ("Notably" is not "not"), a curly apostrophe read as
/// a straight one. A denial later in the words ("holds: SOL isn't over
/// 70") is still read as a head: the ceiling.
fn denies(after: &str) -> bool {
    let mut words = after
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}')))
        .map(|word| {
            word.trim_matches(['\'', '\u{2019}'])
                .replace('\u{2019}', "'")
                .to_ascii_lowercase()
        })
        .filter(|word| !word.is_empty());
    // A lead of "it", "it's" or "it is" before the denial.
    let mut word = words.next().unwrap_or_default();
    if word == "it's" {
        word = words.next().unwrap_or_default();
    } else if word == "it" {
        word = words.next().unwrap_or_default();
        if word == "is" {
            word = words.next().unwrap_or_default();
        }
    }
    HOLDS_DENIALS.contains(&word.as_str())
}

/// [`after_holds_head`], a list number (`1.`, `1)`) before the word
/// skipped only when `numbered`: at the start of the text or of a line,
/// never mid-line, where a number is the agent's own ("SOL: 72. holds: …",
/// RL's HOLD on #10101 at b31fe073a1).
fn after_head(text: &str, numbered: bool) -> Option<&str> {
    let marks = |c: char| {
        c.is_whitespace() || matches!(c, '*' | '_' | '`' | '#' | '"' | '\'' | '-' | '>' | '•')
    };
    let start = text.trim_start_matches(marks);
    // A numbered item's `1.` or `1)`.
    let start = start
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .strip_prefix(['.', ')'])
        .filter(|_| numbered && start.starts_with(|c: char| c.is_ascii_digit()))
        .map_or(start, |rest| rest.trim_start_matches(marks));
    let word = HOLDS_HEAD.trim_end_matches(':');
    let after = start
        .get(..word.len())
        .filter(|head| head.eq_ignore_ascii_case(word))
        .map(|_| &start[word.len()..])?;
    after
        .trim_start_matches(['*', '_', '`', '"', '\''])
        .strip_prefix(':')
}

/// `text` without any [`HOLDS_HEAD`] the agent wrote as one (RL's P2 on
/// #10101): at its start, at the start of any line, or after a sentence's
/// end, a comma, a colon or a semicolon ("Checked it, holds: …",
/// "Update:\nholds: …", "Checked it.\n1. holds: …"), each with any list
/// or quote marker before it ([`after_holds_head`]; a list number only at
/// the start of the text or a line, so "SOL: 72. holds: …" keeps its 72). `holds:` inside a
/// sentence ("Solana holds: above 70 now") is the agent's words and kept.
pub fn without_holds_heads(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut boundary = true;
    loop {
        // A list number is skipped only at the start of the text or a line.
        let line_start = out.is_empty() || out.ends_with('\n');
        if boundary && let Some(after) = after_head(rest, line_start) {
            // Its lines kept, so `told_listed` reads them as the raw answer's.
            out.extend(
                rest[..rest.len() - after.len()]
                    .chars()
                    .filter(|&c| c == '\n'),
            );
            if !out.is_empty() && !after.starts_with(char::is_whitespace) {
                out.push(' ');
            }
            rest = after;
            boundary = false;
            continue;
        }
        let Some(c) = rest.chars().next() else {
            return out;
        };
        out.push(c);
        rest = &rest[c.len_utf8()..];
        boundary = c == '\n'
            || (matches!(c, '.' | ',' | ':' | ';' | '!' | '?')
                && rest.starts_with(char::is_whitespace));
    }
}

/// How a watch's run marked [`WATCH_MARK`] ended, and what of it can be
/// said ([`told`], without the head: the one place it is left out), from
/// lamp-tasks' `answer` (#10046):
/// - its agent's answer starts with [`HOLDS_HEAD`] and has words after it:
///   [`Ran::Words`];
/// - a lone dash or no words: [`Ran::Silent`], as [`ran`];
/// - other words: lamp-tasks' judge's [`HOLDS_FIELD`] decides, `true`
///   [`Ran::Words`], `false` [`Ran::Silent`] with nothing to say; absent
///   (unsure: an answer that couldn't tell, with no reading; late, not
///   reached, or an earlier lamp-tasks), and the head alone,
///   [`Ran::Unsure`]: the lamp can't know whether it holds, so it never
///   says so unasked, nor clears the told mark (the third read's P2: a
///   run that couldn't tell between two holding ones never tells twice);
/// - a failed run: [`Ran::Failed`].
///
/// Before #10046 any words were holding, and "Solana is at 60 dollars" was
/// told as Solana over 70 (Alex, 10 Dec).
pub fn watch_ran(answer: &str) -> (Ran, Option<Vec<String>>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(answer.trim()) else {
        return (Ran::Failed, None);
    };
    if value.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        return (Ran::Failed, None);
    }
    let text = value
        .get("answer")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    // The sign that it holds is never said: only here, so a run read any
    // other way, and every run with the switch off, says its words as before.
    let headed = after_holds_head(text).is_some();
    let mut cleaned = value.clone();
    cleaned["answer"] = without_holds_heads(text).into();
    let found = told_listed(&cleaned.to_string(), Some(&list_lines(text)));
    let ran = match (headed, &found) {
        (true, Some(_)) => Ran::Words,
        (true, None) => Ran::Unsure,
        (false, None) => Ran::Silent,
        (false, Some(_)) => match value.get(HOLDS_FIELD).and_then(serde_json::Value::as_bool) {
            Some(true) => Ran::Words,
            Some(false) => Ran::Silent,
            None => Ran::Unsure,
        },
    };
    // Not holding: nothing of it to say (the third read's P2).
    let found = found.filter(|_| ran != Ran::Silent);
    (ran, found)
}

/// How lamp-tasks' answer to a hand-over (`answer`) ended ([`Ran`]).
pub fn ran(answer: &str) -> Ran {
    let ok = serde_json::from_str::<serde_json::Value>(answer.trim())
        .ok()
        .and_then(|answer| answer.get("ok").and_then(serde_json::Value::as_bool))
        == Some(true);
    match (ok, told(answer).is_some()) {
        (true, true) => Ran::Words,
        (true, false) => Ran::Silent,
        (false, _) => Ran::Failed,
    }
}

/// The version of a skill a run ran: the folder's sha256 its hand-over
/// `line` carries ([`HandOver::line`], as [`hand`] hashed the folder when
/// it handed the run over, the one the yes and the run's token hold); none
/// from any other line. A watch's told mark is read and set by it
/// ([`watch_tells`], [`watch_told`]), never by the folder as it is when the
/// run returns: replacing a skill swaps its folder at the same path while
/// a run of the old one may still be under way (Reviewer-four's P2 on
/// #8706).
pub fn handed_sha256(line: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(line)
        .ok()?
        .get("sha256")?
        .as_str()
        .map(str::to_owned)
}

/// What a clock watch's run comes to ([`watch_tells`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watch {
    /// Said: its condition holds, and its version isn't marked told.
    Tells,
    /// Not said: told already while it still holds; or it doesn't hold
    /// now, its mark cleared; or it failed, which changes nothing.
    Quiet,
    /// A run of a version of the skill since replaced (Reviewer-four's P2
    /// on #8706): it sets and clears no mark, holding or silent. True: its
    /// words are said, as any run's were before its version was carried:
    /// it holds, and the folder as it is now isn't marked told.
    Superseded(bool),
}

/// What a clock watch's run (`ran`) comes to (#8089, a reader's P2 on the
/// HOLD: "tell me if Bitcoin goes under 90k" said so every 90 minutes
/// while it stayed under; a person means once): told once when its
/// condition holds, then not again while it still holds and its telling
/// was told ([`watch_told`] sets the mark, never this: a telling dropped
/// unsaid or lost to a restart leaves none, so the next holding run says
/// it again; the second read's P2 on #8079); told again only after a run in
/// which it didn't hold ([`Ran::Silent`]) clears the mark. A failed run
/// changes nothing. The mark is kept in `state`'s [`WATCH_TOLD_FILE`] under
/// the skill and the version its run ran (`ran_sha256`, [`handed_sha256`]),
/// so a watch made again starts unmarked. Its `folder` is hashed again
/// under the list's lock: a run of a version since replaced is
/// [`Watch::Superseded`] and changes no mark (Reviewer-four's P2 on
/// #8706). A mark that can't be read is said, so a watch never goes silent
/// for the lamp's own fault.
pub fn watch_tells(
    state: &Path,
    skill: &str,
    (folder, ran_sha256): (&Path, &str),
    ran: Ran,
) -> Watch {
    let tells = ledger_change(
        state,
        WATCH_TOLD_FILE,
        |told: &mut Vec<(String, String)>| {
            let now = folder_sha256(folder).unwrap_or_default();
            let marked = told
                .iter()
                .any(|(name, sha256)| name == skill && *sha256 == now);
            if ran_sha256 != now {
                return Watch::Superseded(ran == Ran::Words && !marked);
            }
            match ran {
                Ran::Words if !marked => Watch::Tells,
                Ran::Silent => {
                    told.retain(|(name, _)| name != skill);
                    Watch::Quiet
                }
                Ran::Words | Ran::Failed | Ran::Unsure => Watch::Quiet,
            }
        },
    );
    match tells {
        Ok(tells) => tells,
        Err(error) => {
            eprintln!("lamp-skills: skill:{skill}: do.task: its watch's told mark: {error}");
            if ran == Ran::Words {
                Watch::Tells
            } else {
                Watch::Quiet
            }
        }
    }
}

/// Marks `skill`'s watch as told, the version its run ran (`ran_sha256`,
/// [`handed_sha256`]), once its telling was told to the person
/// ([`watch_tells`], the second read's P2 on #8079): a telling nobody was
/// there for within its hour is dropped unsaid and leaves no mark, so the
/// next holding run says it again. Only while its `folder`, hashed again
/// under the list's lock, is still that version: one replaced while its
/// run was under way or its telling waited marks nothing, so the
/// replacement's mark is never set or replaced by it (Reviewer-four's P2
/// on #8706). True once marked; false for a version since replaced.
pub fn watch_told(
    state: &Path,
    skill: &str,
    (folder, ran_sha256): (&Path, &str),
) -> Result<bool, String> {
    ledger_change(
        state,
        WATCH_TOLD_FILE,
        |told: &mut Vec<(String, String)>| {
            if folder_sha256(folder).ok().as_deref() != Some(ran_sha256) {
                return false;
            }
            told.retain(|(name, _)| name != skill);
            told.push((skill.to_owned(), ran_sha256.to_owned()));
            true
        },
    )
}

/// The most bytes of a list `ledger_change` reads ([`WATCH_TOLD_FILE`],
/// [`REFUSALS_SAID_FILE`]).
pub const MOST_LEDGER_BYTES: u64 = 64 * 1024;

/// The most records `ledger_change` keeps in a list, its newest: past
/// them, the oldest go first. So many, each of the longest name a skill
/// may have ([`crate::MOST_NAME_BYTES`]) with a sha256's 64 hex digits (a
/// told mark) or the largest time (a refusal said), are written in at
/// most [`MOST_LEDGER_BYTES`], so the list is always read whole
/// (`a_ledger_at_its_bound_is_always_read_whole`; Reviewer-four's P3 on
/// #8706: with one told mark kept for every skill ever marked, 800 marks
/// of ten-character names were 65,601 bytes, and every read after failed).
pub const MOST_LEDGER_RECORDS: usize = 256;

/// A small list in `state`'s `file`, read, changed by `change` and written
/// back whole when it changed, under one lock so no other change is lost
/// between the read and the write; `change`'s answer back. It keeps its
/// newest [`MOST_LEDGER_RECORDS`] alone, so written it is always read
/// whole. A list that can't be parsed, or a file past
/// [`MOST_LEDGER_BYTES`] (an older build's), starts again empty and is
/// written back, so it heals.
fn ledger_change<T, R>(
    state: &Path,
    file: &str,
    change: impl FnOnce(&mut Vec<T>) -> R,
) -> Result<R, String>
where
    T: serde::de::DeserializeOwned + serde::Serialize + PartialEq + Clone,
{
    static LEDGERS: Mutex<()> = Mutex::new(());
    let _held = LEDGERS.lock().unwrap_or_else(|poison| poison.into_inner());
    let path = state.join(file);
    let past_its_read = || {
        fs::symlink_metadata(&path)
            .is_ok_and(|meta| meta.is_file() && meta.len() > MOST_LEDGER_BYTES)
    };
    let (mut kept, healed): (Vec<T>, Option<String>) = match read_small(&path, MOST_LEDGER_BYTES) {
        Ok(Some(bytes)) => serde_json::from_slice(&bytes).map_or_else(
            |_| (Vec::new(), Some("it can't be parsed".to_owned())),
            |kept| (kept, None),
        ),
        Ok(None) => (Vec::new(), None),
        Err(_) if past_its_read() => (
            Vec::new(),
            Some(format!("it is more than {MOST_LEDGER_BYTES} bytes")),
        ),
        Err(_) => return Err(format!("{file} can't be read")),
    };
    if let Some(why) = &healed {
        eprintln!("lamp-skills: {file}: {why}: started again empty");
    }
    let before = kept.clone();
    let answer = change(&mut kept);
    kept.drain(..kept.len().saturating_sub(MOST_LEDGER_RECORDS));
    if kept != before || healed.is_some() {
        let json = serde_json::to_vec(&kept).map_err(|error| error.to_string())?;
        lamp_update::records::write_whole(&path, &json, 0o644)
            .map_err(|error| format!("{file}: {error}"))?;
    }
    Ok(answer)
}

/// The most sentences of an agent's answer said ([`told`]): as many as a
/// read's lines, its count and [`crate::service_read::MOST_ITEMS`] items.
pub const MOST_TOLD_LINES: usize = 11;

/// The most characters of an agent's answer said ([`told`], the first
/// builder on #7591): a person answers in a sentence or two, and 3,000
/// bytes aloud is about two minutes of the lamp reading.
pub const MOST_TOLD_CHARS: usize = 400;

/// Said after an agent's answer cut at [`MOST_TOLD_CHARS`] or
/// [`MOST_TOLD_LINES`].
pub const MORE_LINE: &str = "There's more; ask me if you want it.";

/// The sentences to say of lamp-tasks' answer to a hand-over (`answer`),
/// when the run ended well and its agent's answer is in it
/// (`lamp_tasks::skill_task::told_answer`): markdown's marks and a list
/// number opening a line inside a list (`2.`, [`told_listed`]) left out, one sentence a line, a
/// sentence longer than the say service takes
/// (`lamp_voice::say::MOST_WORDS_BYTES`) cut at its words. A longer answer
/// is cut at the last sentence end within [`MOST_TOLD_CHARS`] (at its
/// words, when its first sentence alone is longer) and fewer than
/// [`MOST_TOLD_LINES`] sentences, and [`MORE_LINE`] said after it. None for
/// any other answer, or one with no words (a lone dash: one the skill
/// already said aloud).
pub fn told(answer: &str) -> Option<Vec<String>> {
    told_listed(answer, None)
}

/// Whether each line of `text` opens with a list number (`1.`, `2)`),
/// markdown before it aside.
fn list_lines(text: &str) -> Vec<bool> {
    text.split('\n')
        .map(|line| {
            let start = line.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, '*' | '_' | '`' | '#' | '>')
            });
            let rest = start.trim_start_matches(|c: char| c.is_ascii_digit());
            rest.len() < start.len()
                && rest
                    .strip_prefix(['.', ')'])
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        })
        .collect()
}

/// [`told`], a line's list number left out only inside a list: when the
/// line before or after it opened with one too, in `listed`
/// ([`list_lines`] of the answer before its heads were taken off, by
/// [`watch_ran`]) or else in the answer itself (the second pre-review's P3
/// on #10101: "Your balance went up by\n12. Nice work." keeps its 12).
fn told_listed(answer: &str, listed: Option<&[bool]>) -> Option<Vec<String>> {
    let answer: serde_json::Value = serde_json::from_str(answer.trim()).ok()?;
    if answer.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    // Each of the answer's own lines, its marks left out: a newline alone
    // says where a line opens, never a sentence's end.
    let raw_lines: Vec<String> = answer
        .get("answer")?
        .as_str()?
        .split('\n')
        .map(|raw| {
            raw.chars()
                .map(|c| match c {
                    '*' | '#' | '`' | '|' | '>' => ' ',
                    c if c.is_control() => ' ',
                    c => c,
                })
                .collect()
        })
        .collect();
    let own;
    let listed = match listed {
        Some(listed) => listed,
        None => {
            own = list_lines(answer.get("answer")?.as_str()?);
            &own
        }
    };
    let in_list = |at: usize| {
        (at > 0 && listed.get(at - 1) == Some(&true)) || listed.get(at + 1) == Some(&true)
    };
    // Each word, and whether it opens a line inside a list with more words
    // (not a lone dash) after it.
    let words = raw_lines.iter().enumerate().flat_map(|(at, raw)| {
        let more = raw
            .split_whitespace()
            .skip(1)
            .any(|word| !word.chars().all(|c| c == '-'));
        let opens = more && in_list(at);
        raw.split_whitespace()
            .enumerate()
            .map(move |(at, word)| (at == 0 && opens, word))
    });
    let most = lamp_voice::say::MOST_WORDS_BYTES;
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for (opens_line, word) in words {
        // A bullet's dash alone is no word to say, nor a list number
        // (`2.`, `2)`) opening a line inside a list with more words after
        // it (Reviewer 3's P3 on #10101); one opening a sentence ("How
        // many? 4."), alone ("3.") or outside a list is the agent's own.
        if word.chars().all(|c| c == '-')
            || (opens_line
                && word
                    .strip_suffix(['.', ')'])
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
        {
            continue;
        }
        let word: String = if word.len() > most {
            let mut end = most;
            while !word.is_char_boundary(end) {
                end -= 1;
            }
            word[..end].to_owned()
        } else {
            word.to_owned()
        };
        if !line.is_empty() && line.len() + 1 + word.len() > most {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
        if word.ends_with(['.', '!', '?']) {
            lines.push(std::mem::take(&mut line));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        return None;
    }
    Some(told_bounded(lines))
}

/// `lines` as [`told`] says them: whole while within [`MOST_TOLD_CHARS`]
/// and [`MOST_TOLD_LINES`]; else cut at the last sentence end inside, with
/// [`MORE_LINE`] after.
fn told_bounded(lines: Vec<String>) -> Vec<String> {
    let count = |line: &String| line.chars().count();
    let all: usize = lines.iter().map(|line| count(line) + 1).sum::<usize>() - 1;
    if all <= MOST_TOLD_CHARS && lines.len() <= MOST_TOLD_LINES {
        return lines;
    }
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0;
    for line in &lines {
        let more = count(line) + usize::from(!kept.is_empty());
        if used + more > MOST_TOLD_CHARS || kept.len() + 1 >= MOST_TOLD_LINES {
            break;
        }
        used += more;
        kept.push(line.clone());
    }
    // Cut at a sentence's end: a line its words were cut in goes.
    while kept
        .last()
        .is_some_and(|line| !line.ends_with(['.', '!', '?']))
    {
        kept.pop();
    }
    if kept.is_empty() {
        // Its first sentence alone is longer: its words that fit.
        let mut first = String::new();
        for word in lines[0].split(' ') {
            if count(&first) + 1 + word.chars().count() > MOST_TOLD_CHARS {
                break;
            }
            if !first.is_empty() {
                first.push(' ');
            }
            first.push_str(word);
        }
        if first.is_empty() {
            first = lines[0].chars().take(MOST_TOLD_CHARS).collect();
        }
        kept.push(first);
    }
    kept.push(MORE_LINE.to_owned());
    kept
}

/// What lamp-tasks says in its refusal of a run when the lamp is still
/// getting ready: its OpenClaw Gateway not serving yet
/// (`lamp_tasks::gateway::NOT_READY`) or Harness not running yet
/// (`harness_not_running`, #7282). Matched as these exact codes. "No
/// Harness target of its own yet" is not one of them: it also stands for
/// Hermes on the lamp being off, which asking again never changes (Heron's
/// P2 on #7351).
pub const NOT_READY_SAID: [&str; 2] = [GATEWAY_NOT_READY, "harness_not_running"];
/// lamp-tasks' code for OpenClaw's Gateway not ready
/// (`lamp_tasks::gateway::NOT_READY`): told as not ready at any time (#8601).
pub const GATEWAY_NOT_READY: &str = "openclaw_gateway_not_ready";

/// What the person who just asked for a run by voice hears, once, when its
/// agent's start-up wait passes about 5 s (#7354, the first builder's
/// words): never the agent's name, and nothing says ready.
pub const GETTING_READY_LINE: &str = "One moment, I'm getting ready.";

/// How long [`GETTING_READY_LINE`] may wait to begin (the first builder's
/// yes on #8237, 12:32): a backstop only. It is asked about 5 s into the
/// start, so it is dropped if it can't begin by about 25 s; the run's
/// answer read first takes it back sooner.
pub const GETTING_READY_EXPIRES_MS: u64 = 20_000;

/// The hand-over `line` asking lamp-tasks for its getting-ready notice
/// (`tell_getting_ready`, #7354): only for a run the person just asked for
/// by voice (`asked_by_voice`); otherwise, or for a line that isn't a JSON
/// object, `line` as it is.
pub fn asking_getting_ready(line: &str, asked_by_voice: bool) -> String {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(serde_json::Value::Object(mut fields)) if asked_by_voice => {
            fields.insert("tell_getting_ready".into(), serde_json::Value::Bool(true));
            serde_json::Value::Object(fields).to_string()
        }
        _ => line.to_owned(),
    }
}

/// The words an earlier lamp-tasks refuses a hand-over line with when it
/// can't parse it (`HandOver::parse_with`, `deny_unknown_fields`): what a
/// lamp-tasks from before #7354 answers a line that asks for its
/// getting-ready notice.
pub const NOT_A_TASK_LINE: &str = "not a skill's task line";

/// The hand-over `line` again without its getting-ready ask, when `answer`
/// is the refusal an earlier lamp-tasks gives a line it can't parse
/// ([`NOT_A_TASK_LINE`], Twelve's HOLD on #8237): an update round restarts
/// lamp-skills and lamp-tasks in no fixed order, and a lamp-tasks put back
/// alone is earlier too. That refusal comes before anything is minted or
/// run, so the line sent again once can never run the task twice. Its
/// named-ask mark ([`ASKED_ALOUD`], #8475) is taken off with it: sent
/// again unmarked, each of the run's writes keeps its yes, never lost; and
/// its watch's mark ([`WATCH_MARK`], #10046). `None` for any other answer,
/// or a line that carried none of them.
pub fn without_getting_ready_if_refused(line: &str, answer: &str) -> Option<String> {
    let refused = serde_json::from_str::<serde_json::Value>(answer.trim()).is_ok_and(|said| {
        said["ok"] == false && said["error"] == "bad_request" && said["message"] == NOT_A_TASK_LINE
    });
    if !refused {
        return None;
    }
    let Ok(serde_json::Value::Object(mut fields)) = serde_json::from_str(line) else {
        return None;
    };
    let asked = fields.remove("tell_getting_ready").is_some();
    let named = fields.remove(ASKED_ALOUD).is_some();
    // A watch's mark (#10046) goes too: that lamp-tasks never asks its
    // agent for the holds head, so the run's words are never read as
    // holding (`watch_marked` of the line `hand` sent): it stays quiet,
    // never a false telling.
    let watch = fields.remove(WATCH_MARK).is_some();
    (asked || named || watch).then(|| serde_json::Value::Object(fields).to_string())
}

/// Whether one line from lamp-tasks is its getting-ready notice
/// (`{"event":"getting_ready"}`), not the run's answer.
pub fn is_getting_ready(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line.trim()).is_ok_and(|said| {
        said.get("event").and_then(serde_json::Value::as_str) == Some("getting_ready")
    })
}

/// The words the person hears, once, when a run they asked for by voice is
/// refused as the lamp is still getting ready ([`NOT_READY_SAID`]) in
/// lamp-tasks' `answer`; none for any other answer or a run not asked by
/// voice (a trigger's run says nothing unprompted). Harness not running is
/// told so only within [`lamp_voice::skill_words::NOT_READY_WITHIN_MS`]
/// after the lamp started (`since_boot_ms`), past it broken, not starting,
/// and the run's failure is told as before (El's P2 on #7351). OpenClaw's
/// Gateway not ready is told so at any time (#8601, the owner's choice):
/// lamp-update stops it on a lamp whose default isn't OpenClaw, so its cold
/// start long after boot is the usual case.
pub fn not_ready_line(
    answer: &str,
    asked_by_voice: bool,
    since_boot_ms: Option<u64>,
) -> Option<&'static str> {
    let answer: serde_json::Value = serde_json::from_str(answer.trim()).ok()?;
    let refused = answer.get("ok").and_then(serde_json::Value::as_bool) == Some(false);
    let message = answer.get("message")?.as_str()?;
    let in_time = |said: &str| {
        said == GATEWAY_NOT_READY || lamp_voice::skill_words::not_ready_told(since_boot_ms)
    };
    (asked_by_voice
        && refused
        && NOT_READY_SAID
            .iter()
            .any(|said| message.contains(said) && in_time(said)))
    .then_some(lamp_voice::skill_words::NOT_READY_LINE)
}

/// The call socket's op by which the voice stops the skill run under way
/// (#8475 part 2): the voice's alone, as a run now is.
pub const CANCEL_OP: &str = "cancel";

/// What a peer that is not the voice is answered when it asks [`CANCEL_OP`].
pub const CANCEL_NOT_THE_VOICE: &str = "only the voice may stop a skill's run";

/// The one line lamp-skills writes to lamp-tasks' hand-over socket to stop
/// the run of `skill` under way (#8475 part 2): that skill's run only, never
/// another skill's scheduled or triggered task (the Reviewer-lead's P2 on
/// #8535).
pub fn cancel_line(skill: &str) -> String {
    serde_json::json!({"op": "cancel", "skill": skill}).to_string()
}

/// The voice's answer to [`CANCEL_OP`] from lamp-tasks' `answer` to
/// [`cancel_line`] (`{"stopped":[{"run","skill","ms"}]}`): the first run
/// stopped, `{"stopped": "<skill>", "ms": <n>}`, or
/// `{"stopped": null, "ms": null}` when nothing ran or the answer can't be
/// read.
pub fn cancel_answer(answer: &str) -> serde_json::Value {
    let first = serde_json::from_str::<serde_json::Value>(answer.trim())
        .ok()
        .and_then(|answer| answer["stopped"].as_array()?.first().cloned());
    let skill = first
        .as_ref()
        .and_then(|first| first["skill"].as_str().map(str::to_owned));
    let ms = first
        .as_ref()
        .filter(|_| skill.is_some())
        .and_then(|first| first["ms"].as_u64());
    serde_json::json!({"stopped": skill, "ms": ms})
}

/// How long after a stop its skill's hand-over may still return as
/// stopped by the person ([`stopped_by_person`]): lamp-tasks answers the
/// stopped run's hand-over at once, so a mark older than this is a stop
/// that came after its run had ended, and never quiets a later run.
pub const STOPPED_FOR_MS: u64 = 30_000;

/// The skills whose run the person just stopped (#8475 part 2), each with
/// when: its hand-over's failure answer is then a quiet stop.
static STOPPED_BY_PERSON: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// `skill`'s run stopped by the person at `at_ms` ([`CANCEL_OP`]).
pub fn mark_stopped(skill: &str, at_ms: u64) {
    STOPPED_BY_PERSON
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(skill.to_owned(), at_ms);
}

/// How long before a run's `do.task` or `run` step came due a stop of its
/// skill still counts for it ([`stop_asked_for`]): the voice notes the run
/// as lamp-skills answers `ran`, a moment before its steps come due, so a
/// stop said at once can land just before.
pub const STOP_BEFORE_DUE_MS: u64 = 3_000;

/// What the journal says of a step dropped by [`stop_asked_for`].
pub const STOPPED_BEFORE_HANDED: &str =
    "not handed over: stopped by the person before its hand-over (#8475)";

/// The skills the person asked to stop, each with when (#8475 part 2):
/// every named stop, whether or not lamp-tasks had a run of it in a lane.
static STOP_ASKED: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// The person asked `skill`'s run stopped at `at_ms` ([`CANCEL_OP`]), as the
/// stop comes, before lamp-tasks is asked (SubDarren's P2 on #8535: a run
/// still waiting in lamp-skills' line, or for its yes, holds no lane there,
/// so lamp-tasks stops nothing of it).
pub fn mark_stop_asked(skill: &str, at_ms: u64) {
    STOP_ASKED
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(skill.to_owned(), at_ms);
}

/// Whether a `do.task` or `run` step of `skill` that came due at `due_ms`
/// and is not handed over yet was asked stopped since (or within
/// [`STOP_BEFORE_DUE_MS`] before it came due): then it is never handed
/// over, quietly, however long it waited in line or for its yes. A run
/// that came due after that is not, so a later ask of the same skill runs.
pub fn stop_asked_for(skill: &str, due_ms: u64) -> bool {
    STOP_ASKED
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(skill)
        .is_some_and(|at| at.saturating_add(STOP_BEFORE_DUE_MS) >= due_ms)
}

/// Whether lamp-tasks' answer `sent` to `skill`'s hand-over, read at
/// `now_ms`, is its run stopped by the person (#8475 part 2): an answer
/// that says `"stopped": true`, or any answer short of a run that ended
/// well for a skill marked stopped ([`mark_stopped`]) within
/// [`STOPPED_FOR_MS`]. Its mark is cleared either way, as its hand-over
/// returned. Then no failure line is said and no failed run is told.
pub fn stopped_by_person(
    skill: &str,
    sent: &Result<String, crate::service_write::Unrun>,
    now_ms: u64,
) -> bool {
    let marked = STOPPED_BY_PERSON
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(skill)
        .is_some_and(|at| now_ms.saturating_sub(at) <= STOPPED_FOR_MS);
    let answer = sent
        .as_ref()
        .ok()
        .and_then(|answer| serde_json::from_str::<serde_json::Value>(answer.trim()).ok());
    if answer
        .as_ref()
        .is_some_and(|answer| answer["stopped"] == serde_json::Value::Bool(true))
    {
        return true;
    }
    let ended_well = answer
        .as_ref()
        .is_some_and(|answer| answer["ok"] == serde_json::Value::Bool(true));
    marked && !ended_well
}

#[cfg(test)]
mod tests {
    /// #7354: only a run asked by voice asks lamp-tasks for the
    /// getting-ready notice, its line otherwise kept; only the notice's own
    /// line is taken for it, never an answer.
    #[test]
    fn only_a_run_asked_by_voice_asks_to_be_told_getting_ready() {
        let line = json!({"op": "skill_task", "skill": "melon"}).to_string();
        let asked: serde_json::Value =
            serde_json::from_str(&asking_getting_ready(&line, true)).unwrap();
        assert_eq!(asked["tell_getting_ready"], true);
        assert_eq!(asked["skill"], "melon");
        assert_eq!(asking_getting_ready(&line, false), line);
        assert_eq!(asking_getting_ready("not json", true), "not json");
        assert!(is_getting_ready("{\"event\":\"getting_ready\"}\n"));
        assert!(!is_getting_ready(
            "{\"ok\":true,\"answer\":\"getting_ready\"}"
        ));
        assert!(!is_getting_ready("{\"ok\":false,\"error\":\"not_ready\"}"));
        assert!(!GETTING_READY_LINE.to_lowercase().contains("openclaw"));
    }

    /// Twelve's HOLD on #8237: an earlier lamp-tasks refuses a line it
    /// can't parse with [`NOT_A_TASK_LINE`] before anything runs, so only
    /// that refusal of a line that asked for the notice is sent again, once,
    /// without the ask; any other answer, or a line that never asked, is
    /// left as it is.
    #[test]
    fn only_an_earlier_lamp_tasks_refusal_of_the_ask_is_sent_again_without_it() {
        let asked = asking_getting_ready(
            &json!({"op": "skill_task", "skill": "melon"}).to_string(),
            true,
        );
        let refused =
            json!({"ok": false, "error": "bad_request", "message": NOT_A_TASK_LINE}).to_string();
        let again: serde_json::Value =
            serde_json::from_str(&without_getting_ready_if_refused(&asked, &refused).unwrap())
                .unwrap();
        assert_eq!(again, json!({"op": "skill_task", "skill": "melon"}));
        let plain = json!({"op": "skill_task", "skill": "melon"}).to_string();
        assert_eq!(without_getting_ready_if_refused(&plain, &refused), None);
        // #8475: the named-ask mark is taken off too, so the run goes
        // unmarked, its writes holding for their yes, never lost.
        let named = json!({"op": "skill_run", "skill": "melon", ASKED_ALOUD: true}).to_string();
        let again: serde_json::Value =
            serde_json::from_str(&without_getting_ready_if_refused(&named, &refused).unwrap())
                .unwrap();
        assert_eq!(again, json!({"op": "skill_run", "skill": "melon"}));
        for answer in [
            json!({"ok": true, "answer": "done"}).to_string(),
            json!({"ok": false, "error": "bad_request", "message": "the task's words are empty or too long"}).to_string(),
            json!({"ok": false, "error": "busy", "message": NOT_A_TASK_LINE}).to_string(),
            "not json".to_owned(),
        ] {
            assert_eq!(without_getting_ready_if_refused(&asked, &answer), None, "{answer}");
        }
    }

    /// The words [`NOT_A_TASK_LINE`] are lamp-tasks' own for a line it
    /// can't parse, as an earlier one does with this field: a field it
    /// doesn't know is refused with them.
    #[test]
    fn the_refusal_looked_for_is_lamp_tasks_own_for_a_field_it_does_not_know() {
        let line =
            json!({"op": "skill_task", "skill": "melon", "task": "a poem", "not_known": true})
                .to_string();
        let Err(refused) =
            lamp_tasks::skill_task::HandOver::parse(line.as_bytes(), std::path::Path::new("/"))
        else {
            panic!("a field it doesn't know is refused");
        };
        assert_eq!(refused, ("bad_request", NOT_A_TASK_LINE.to_owned()));
    }

    /// #8158: a `run` step's outcome. Succeeded (exit 0 within its bound
    /// and something said), nothing more is said. Failed in any way, the
    /// one fixed line is said only when the person's words started it, and
    /// the journal says why either way; never lamp-tasks' words aloud.
    #[test]
    fn a_run_steps_failure_is_said_only_when_words_started_it() {
        use crate::service_write::Unrun;
        let ok = Ok(r#"{"ok":true,"id":0,"said":2}"#.to_owned());
        assert!(run_succeeded(ok.as_ref().unwrap()));
        for by_words in [true, false] {
            let (journal, said) = run_outcome("daily-brief", &ok, by_words);
            assert_eq!(said, None);
            assert!(journal.contains("said 2"), "{journal}");
        }
        let failures = [
            Ok(r#"{"ok":false,"error":"run_failed","message":"its script ended with status 1"}"#.to_owned()),
            Ok(r#"{"ok":false,"error":"run_failed","message":"its script was ended at its 30 s limit"}"#.to_owned()),
            Ok(r#"{"ok":true,"id":0,"said":0}"#.to_owned()),
            Ok(r#"{"ok":true,"id":0}"#.to_owned()),
            Err(Unrun::NotTaken("lamp-tasks couldn't be reached".into())),
            Err(Unrun::Unknown("lamp-tasks' answer never came".into())),
        ];
        for sent in &failures {
            if let Ok(answer) = sent {
                assert!(!run_succeeded(answer), "{answer}");
            }
            let (journal, said) = run_outcome("daily-brief", sent, true);
            assert_eq!(
                said.as_deref(),
                Some("Daily brief couldn't finish this time.")
            );
            assert!(journal.starts_with("do.run: failed"), "{journal}");
            let (journal, said) = run_outcome("daily-brief", sent, false);
            assert_eq!(said, None, "a trigger's run says nothing");
            assert!(journal.contains("nothing said"), "{journal}");
        }
        let (journal, _) = run_outcome("daily-brief", &failures[1], false);
        assert!(journal.contains("30 s limit"), "{journal}");
    }
    use super::*;
    use serde_json::json;

    /// SubDarren's P2 on #8535: a stop asked of a skill drops its step that
    /// came due before it (waiting in line or for its yes) or within
    /// [`STOP_BEFORE_DUE_MS`] after it; a step that came due later (the
    /// person asks again) is handed over; another skill's never dropped.
    #[test]
    fn a_stop_asked_drops_only_that_skills_steps_due_before_it() {
        let skill = "stop-asked-melon";
        let due = 1_000_000;
        assert!(!stop_asked_for(skill, due), "nothing asked yet");
        mark_stop_asked(skill, due + 240_000);
        assert!(stop_asked_for(skill, due), "in line 4 min, then stopped");
        assert!(stop_asked_for(skill, due + 240_000 + STOP_BEFORE_DUE_MS));
        assert!(
            !stop_asked_for(skill, due + 240_000 + STOP_BEFORE_DUE_MS + 1),
            "asked again later: runs"
        );
        assert!(!stop_asked_for("stop-asked-other", due));
    }

    /// A run the person asked for, refused as the lamp is still getting
    /// ready (its Gateway, Harness not running), is told the not-ready
    /// sentence; another refusal, a run that went, or a trigger's run says
    /// nothing. No lamp target of its own, which is also Hermes on the
    /// lamp being off, is never told as not ready (Heron's P2 on #7351).
    #[test]
    fn a_run_refused_as_the_lamp_is_still_getting_ready_is_told_so() {
        // A minute after the lamp started.
        const STARTING: Option<u64> = Some(60_000);
        for message in [
            "Harness didn't start the run (openclaw_gateway_not_ready)",
            "Harness didn't start the run (harness_not_running)",
        ] {
            let answer = json!({"ok":false,"error":"run_failed","message":message}).to_string();
            assert_eq!(
                not_ready_line(&answer, true, STARTING),
                Some(lamp_voice::skill_words::NOT_READY_LINE),
                "{message}"
            );
            assert_eq!(not_ready_line(&answer, false, STARTING), None, "{message}");
            // Past the start window, or with no time since the start,
            // Harness not running is broken: no "give me a minute" for good
            // (El's P2 on #7351). OpenClaw's Gateway is told not ready at
            // any time (#8601): it is stopped on purpose when not in use.
            let window = lamp_voice::skill_words::NOT_READY_WITHIN_MS;
            let late = message
                .contains(GATEWAY_NOT_READY)
                .then_some(lamp_voice::skill_words::NOT_READY_LINE);
            assert_eq!(
                not_ready_line(&answer, true, Some(window)),
                Some(lamp_voice::skill_words::NOT_READY_LINE),
                "{message}"
            );
            for since in [Some(window + 1), Some(3_600_000), None] {
                assert_eq!(not_ready_line(&answer, true, since), late, "{message}");
            }
        }
        let other = json!({"ok":false,"error":"run_failed","message":"Harness isn't set up on this lamp yet, so a skill's run can't be started"});
        assert_eq!(not_ready_line(&other.to_string(), true, STARTING), None);
        let hermes_off = json!({"ok":false,"error":"run_failed","message":"the lamp has no Harness target of its own yet (Hermes on the lamp is off, or Harness hasn't looked), so nothing was started"});
        assert_eq!(
            not_ready_line(&hermes_off.to_string(), true, STARTING),
            None
        );
        let went = json!({"ok":true,"id":"r1","message":"openclaw_gateway_not_ready"});
        assert_eq!(not_ready_line(&went.to_string(), true, STARTING), None);
        assert_eq!(not_ready_line("not json", true, STARTING), None);
    }

    /// #7200: a run granted the internet that lamp-tasks can't give its
    /// way out (OpenClaw the default: its turns run in its gateway's
    /// namespaces) is said aloud in plain words, never the journal's, and
    /// not counted against the day's runs (nothing of it ran). Any other
    /// answer says nothing here.
    #[test]
    fn a_net_run_lamp_tasks_refused_is_said_in_plain_words() {
        assert_eq!(NO_NET, lamp_tasks::skill_task::NO_NET);
        let openclaw = serde_json::json!({
            "ok": false,
            "error": lamp_tasks::skill_task::NO_NET,
            "message": lamp_tasks::skill_task::net_refused(
                "the lamp's default agent (openclaw) runs its turns in its gateway's namespaces, which no one run can be held in"
            ),
        })
        .to_string();
        assert_eq!(refusal_said(&openclaw), Some(NO_NET_SAID));
        assert!(!NO_NET_SAID.contains("openclaw") && !NO_NET_SAID.contains("LAMP_"));
        assert!(matches!(
            crate::service_write::agent_answered(&openclaw),
            Err(crate::service_write::Unrun::NotTaken(_))
        ));
        for other in [
            r#"{"ok":true,"id":0}"#,
            r#"{"ok":false,"error":"run_failed","message":"Harness failed"}"#,
            r#"{"ok":true,"error":"no_net"}"#,
            "not json",
        ] {
            assert_eq!(refusal_said(other), None, "{other}");
        }
    }

    /// What the agent found comes back in lamp-tasks' answer, and is said
    /// a sentence a line, its markdown left out; an answer without it, a
    /// refusal or one of no words says nothing.
    #[test]
    fn an_ended_runs_answer_is_told_a_sentence_a_line() {
        assert_eq!(
            told(
                r#"{"ok":true,"id":0,"answer":"**You have 12 unread messages.** - Two are from Ana. Nothing urgent"}"#
            ),
            Some(vec![
                "You have 12 unread messages.".to_owned(),
                "Two are from Ana.".to_owned(),
                "Nothing urgent".to_owned(),
            ])
        );
        for none in [
            r#"{"ok":true,"id":0}"#,
            r#"{"ok":true,"id":0,"answer":" ** - "}"#,
            r#"{"ok":false,"error":"run_failed","message":"x","answer":"Hi."}"#,
            "not json",
        ] {
            assert_eq!(told(none), None, "{none}");
        }
        let long = format!(
            r#"{{"ok":true,"id":0,"answer":"{} end"}}"#,
            "word ".repeat(400)
        );
        let lines = told(&long).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].chars().count() <= MOST_TOLD_CHARS);
        assert_eq!(lines[1], MORE_LINE);
        let many = format!(r#"{{"ok":true,"id":0,"answer":"{}"}}"#, "One. ".repeat(30));
        let lines = told(&many).unwrap();
        assert_eq!(lines.len(), MOST_TOLD_LINES);
        assert_eq!(lines.last().unwrap(), MORE_LINE);
    }

    /// The first builder on #7591: what is said of an agent's answer is
    /// about 400 characters at most. A 3,000-byte answer (`answer.md`'s, as
    /// lamp-tasks carries at most) is said as its sentences within
    /// [`MOST_TOLD_CHARS`], ending at a sentence, then [`MORE_LINE`]; a
    /// short one is said whole with no more line; an empty one, or a lone
    /// dash (one the skill already said aloud), says nothing.
    #[test]
    fn a_long_answer_is_said_as_400_characters_and_theres_more() {
        let sentence = "Bitcoin traded at 91,204 dollars on Coinbase a minute ago. ";
        let mut text = String::new();
        while text.len() + sentence.len() <= 3_000 {
            text.push_str(sentence);
        }
        assert!(text.len() > 2_900);
        let answer = serde_json::json!({"ok": true, "id": 3, "answer": text}).to_string();
        let lines = told(&answer).unwrap();
        let (more, said) = lines.split_last().unwrap();
        assert_eq!(more, MORE_LINE);
        let said = said.join(" ");
        assert!(said.chars().count() <= MOST_TOLD_CHARS, "{said}");
        assert!(said.chars().count() > MOST_TOLD_CHARS - sentence.len());
        assert!(said.ends_with('.'), "{said}");
        let short =
            r#"{"ok":true,"id":3,"answer":"Bitcoin is at 91,204 dollars. It rose 2% today."}"#;
        assert_eq!(
            told(short).unwrap(),
            ["Bitcoin is at 91,204 dollars.", "It rose 2% today."]
        );
        for nothing in [
            r#"{"ok":true,"id":3,"answer":""}"#,
            r#"{"ok":true,"id":3,"answer":"  "}"#,
            r#"{"ok":true,"id":3,"answer":"-"}"#,
            r#"{"ok":true,"id":3}"#,
        ] {
            assert_eq!(told(nothing), None, "{nothing}");
        }
    }

    fn folder(dir: &Path) -> std::path::PathBuf {
        let folder = dir.join("photo-booth");
        fs::create_dir_all(folder.join(SCRIPTS)).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: photo-booth\ndescription: Photos.\n---\n",
        )
        .unwrap();
        fs::write(folder.join("skill.toml"), "version = \"1.0.0\"\n").unwrap();
        fs::write(folder.join(SCRIPTS).join("main.py"), "print('hi')\n").unwrap();
        folder
    }

    fn step(dir: &Path, run: &str) -> Result<TaskStep, String> {
        TaskFile {
            task: "Take a photo".into(),
            run: run.into(),
            tell: None,
        }
        .step(dir, None)
    }

    #[test]
    fn run_is_a_plain_file_inside_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        assert_eq!(
            step(&folder, "scripts/main.py").unwrap().run,
            "scripts/main.py"
        );
        fs::write(folder.join("main.py"), "x").unwrap();
        fs::write(folder.join(SCRIPTS).join(".hidden.py"), "x").unwrap();
        std::os::unix::fs::symlink(folder.join("main.py"), folder.join(SCRIPTS).join("link.py"))
            .unwrap();
        fs::create_dir_all(folder.join(SCRIPTS).join("lib")).unwrap();
        for (run, why) in [
            ("main.py", "inside the skill's own scripts/"),
            ("/etc/passwd", "inside the skill's own scripts/"),
            ("scripts/../main.py", "inside the skill's own scripts/"),
            ("scripts/.hidden.py", "inside the skill's own scripts/"),
            ("scripts", "inside the skill's own scripts/"),
            ("scripts/a/b/c/d.py", "inside the skill's own scripts/"),
            ("scripts/none.py", "not in the skill's folder"),
            ("scripts/link.py", "a link"),
            ("scripts/lib", "not a plain file"),
        ] {
            let refused = step(&folder, run).unwrap_err();
            assert!(refused.contains(why), "{run}: {refused}");
        }
        for task in ["", "  ", "a\nb"] {
            let refused = TaskFile {
                task: task.into(),
                run: "scripts/main.py".into(),
                tell: None,
            }
            .step(&folder, None)
            .unwrap_err();
            assert!(refused.contains("task is 1 to"), "{refused}");
        }
    }

    #[test]
    fn grants_are_known_once_each_and_never_skills() {
        let list = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            grants_of(&list(&["camera", "light"])).unwrap(),
            list(&["camera", "light"])
        );
        assert!(grants_of(&[]).unwrap().is_empty());
        for (bad, why) in [
            (list(&["root"]), "is not a grant"),
            (list(&["camera", "camera"]), "listed twice"),
            (list(&["skills"]), "never a script's"),
        ] {
            let refused = grants_of(&bad).unwrap_err();
            assert!(refused.contains(why), "{bad:?}: {refused}");
        }
    }

    /// LAMP_AGENT_SERVICES: a linked service's grant (#6432's names) is a
    /// grant only with the switch on; an unknown service, a second code or
    /// another kind never is.
    #[test]
    fn service_grants_are_grants_only_with_the_switch_on() {
        let list = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        let mail = list(&["gmail-read", "google_calendar-write", "light"]);
        set_agent_services_here(Some(false));
        assert!(grants_of(&mail).unwrap_err().contains("is not a grant"));
        set_agent_services_here(Some(true));
        assert_eq!(grants_of(&mail).unwrap(), mail);
        for bad in ["myspace-read", "gmail-app-read", "gmail-delete", "gmail"] {
            assert!(
                grants_of(&list(&[bad]))
                    .unwrap_err()
                    .contains("is not a grant"),
                "{bad}"
            );
        }
        assert!(
            grants_of(&list(&["gmail-read", "gmail-read"]))
                .unwrap_err()
                .contains("listed twice")
        );
        set_agent_services_here(None);
    }

    /// LAMP_AGENT_SERVICES: a connector skill's task is handed over with
    /// its service grants in the line, which lamp-tasks holds the token's
    /// minted grants to, after lamp-control's yes for exactly them.
    #[test]
    fn a_connector_skills_task_is_handed_over_with_its_service_grants() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let step = step(&folder, "scripts/main.py").unwrap();
        let grants = vec!["gmail-read".to_owned(), "gmail-write".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let control_socket = dir.path().join("control.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let lamp_control = control(&control_socket, vec![serde_json::json!({"agreed": true})]);
        set_on_here(Some(true));
        set_agent_services_here(Some(true));
        let mut sent = None;
        let said = hand(
            "morning-mail",
            &step,
            &folder,
            &grants,
            place,
            1,
            |_, line| {
                sent = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":9}")
            },
            || -> String { panic!("asked aloud") },
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 9");
        let line: serde_json::Value = serde_json::from_str(&sent.unwrap()).unwrap();
        assert_eq!(
            line["grants"],
            serde_json::json!(["gmail-read", "gmail-write"])
        );
        let asked = lamp_control.join().unwrap();
        assert_eq!(
            asked[0][lamp_voice::skill_task_yes::CHECK]["grants"],
            serde_json::json!(["gmail-read", "gmail-write"])
        );
        set_agent_services_here(None);
        set_on_here(None);
    }

    /// #10046 (Alex, 10 Dec, 19145): a marked watch's run holds only when
    /// its agent's answer starts with [`HOLDS_HEAD`] (said without it), or
    /// when lamp-tasks' judge said so ([`HOLDS_FIELD`]). The four answers
    /// that told a watch held while its mark wasn't crossed (SOL 60.28
    /// under 70, LTC 35.98 over 30, ADA 0.13 under 0.15, LINK 7.43 over 6:
    /// 118 to 261 bytes of words, no dash) are [`Ran::Unsure`] unjudged
    /// and [`Ran::Silent`] judged no, as is one that couldn't tell
    /// (unjudged) or the head alone; read by [`ran`], each was holding, as
    /// before #10046. A crossed mark's words without the head, judged yes,
    /// are [`Ran::Words`] (the coordinator's P2: the agent's wording alone
    /// doesn't miss an alert). A lone dash or no words stays
    /// [`Ran::Silent`]; a failed run [`Ran::Failed`]. A watch's words read
    /// by `watch_ran` never say the head, a list or quote marker before it
    /// aside.
    #[test]
    fn a_watch_holds_only_when_its_agent_or_the_judge_says_so() {
        let answer = |text: &str| json!({"ok": true, "id": 8, "answer": text}).to_string();
        let judged = |text: &str, holds: bool| {
            json!({"ok": true, "id": 8, "answer": text, HOLDS_FIELD: holds}).to_string()
        };
        let alex = [
            "Solana (SOL) is currently trading at about $60.28 USD, which is below your $70 \
             threshold, so it hasn't gone over $70 yet. I'll keep an eye on it and let you know \
             as soon as it crosses that mark. Nothing to report for now.",
            "Litecoin is at $35.98 right now, still above $30, so it hasn't dropped under your mark.",
            "Cardano (ADA) is trading around $0.1306, below the $0.15 mark. It has not gone over \
             $0.15 yet, so there's nothing to tell you right now.",
            "Chainlink is at $7.43, above $6, so it hasn't fallen under your mark yet.",
        ];
        for text in alex {
            assert_eq!(
                ran(&answer(text)),
                Ran::Words,
                "read by `ran`, it held: {text}"
            );
            assert_eq!(watch_ran(&answer(text)).0, Ran::Unsure, "{text}");
            // Judged no: not holding, and nothing of it to say.
            assert_eq!(
                watch_ran(&judged(text, false)),
                (Ran::Silent, None),
                "{text}"
            );
        }
        for text in [
            "I couldn't find a reliable price for Solana right now.",
            "holds:",
            "**holds:**",
        ] {
            assert_eq!(watch_ran(&answer(text)).0, Ran::Unsure, "{text}");
        }
        for text in ["-", " - ", "", "\n"] {
            assert_eq!(watch_ran(&answer(text)), (Ran::Silent, None), "{text:?}");
        }
        assert_eq!(watch_ran(r#"{"ok":true,"id":3}"#), (Ran::Silent, None));
        let failed = json!({"ok": false, "error": "run_failed", "message": "x"}).to_string();
        assert_eq!(watch_ran(&failed), (Ran::Failed, None));
        assert_eq!(watch_ran("not json"), (Ran::Failed, None));
        let said = Some(vec!["Solana is at $72.10, over your $70 mark.".to_owned()]);
        for text in [
            "holds: Solana is at $72.10, over your $70 mark.",
            "  HOLDS: Solana is at $72.10, over your $70 mark.",
            "**Holds:** Solana is at $72.10, over your $70 mark.",
            "**Holds**: Solana is at $72.10, over your $70 mark.",
            "_holds_: Solana is at $72.10, over your $70 mark.",
        ] {
            assert_eq!(
                watch_ran(&answer(text)),
                (Ran::Words, said.clone()),
                "{text}"
            );
            // Left out only by `watch_ran`: any other reading, and every
            // run with the switch off, is as before.
            assert_ne!(told(&answer(text)), said, "{text}");
        }
        // The crossed mark worded as the made brief asks, with no head:
        // the judge's yes tells it; unjudged it stays quiet.
        let crossed = "Solana is at $72.10, over your $70 mark.";
        assert_eq!(
            watch_ran(&judged(crossed, true)),
            (Ran::Words, said.clone())
        );
        assert_eq!(watch_ran(&answer(crossed)).0, Ran::Unsure);
        // A list or quote marker before the head (the fourth read's P3):
        // read, and never said.
        for text in [
            "- holds: Solana is at $72.10, over your $70 mark.",
            "> holds: Solana is at $72.10, over your $70 mark.",
            "1. holds: Solana is at $72.10, over your $70 mark.",
            "* **Holds**: Solana is at $72.10, over your $70 mark.",
        ] {
            assert_eq!(
                watch_ran(&answer(text)),
                (Ran::Words, said.clone()),
                "{text}"
            );
        }
        // A head in a shape not read (a bullet `•`), judged yes: said
        // without it all the same.
        assert_eq!(
            watch_ran(&judged(
                "• holds: Solana is at $72.10, over your $70 mark.",
                true
            )),
            (Ran::Words, said.clone())
        );
        assert_eq!(after_holds_head("72. Solana"), None);
        // A head after a first sentence (the Lead's P3): said without it,
        // the rest kept; a word that only starts like it keeps its words.
        assert_eq!(
            watch_ran(&judged(
                "Checked it. holds: Solana is at $72.10, over your $70 mark.",
                true
            )),
            (
                Ran::Words,
                Some(vec![
                    "Checked it.".to_owned(),
                    "Solana is at $72.10, over your $70 mark.".to_owned()
                ])
            )
        );
        assert_eq!(
            watch_ran(&judged("Holds steady at 72.", true)),
            (Ran::Words, Some(vec!["Holds steady at 72.".to_owned()]))
        );
        // RL's P2 on #10101: a head after a comma or colon preface, on any
        // line, or after a sentence with a list marker, is never said,
        // judged yes or unjudged; nor a stray `1.` left of it.
        for text in [
            "Checked it, holds: Solana is at $72.10, over your $70 mark.",
            "Update:\nholds: Solana is at $72.10, over your $70 mark.",
            "## Result\nholds: Solana is at $72.10, over your $70 mark.",
            "I checked the price\nholds: Solana is at $72.10, over your $70 mark.",
            "Checked it.\n1. holds: Solana is at $72.10, over your $70 mark.",
            "Checked it. holds: Solana is at $72.10, over your $70 mark.",
        ] {
            for (read, want) in [
                (watch_ran(&judged(text, true)), Ran::Words),
                (watch_ran(&answer(text)), Ran::Unsure),
            ] {
                assert_eq!(read.0, want, "{text:?}");
                let said = read.1.unwrap().join(" ");
                assert!(!said.to_lowercase().contains("holds"), "{text:?}: {said}");
                assert!(!said.contains("1."), "{text:?}: {said}");
                assert!(
                    said.ends_with("Solana is at $72.10, over your $70 mark."),
                    "{said}"
                );
            }
        }
        // A number mid-line before the head is the agent's own: kept (RL's
        // HOLD at b31fe073a1), judged yes and unjudged.
        let sol = "SOL: 72. holds: over your 70 mark.";
        assert_eq!(without_holds_heads(sol), "SOL: 72. over your 70 mark.");
        for read in [watch_ran(&judged(sol, true)), watch_ran(&answer(sol))] {
            let said = read.1.unwrap().join(" ");
            assert!(said.contains("72.") && !said.contains("holds"), "{said}");
        }
        // `holds` in the agent's own words is kept, judged or not.
        for text in [
            "Solana holds: above 70 now.",
            "The shelf holds three books.",
            "Holds steady at 72.",
        ] {
            assert_eq!(without_holds_heads(text), text);
            assert_eq!(
                watch_ran(&judged(text, true)).1,
                Some(vec![text.to_owned()])
            );
            assert_eq!(watch_ran(&answer(text)).1, Some(vec![text.to_owned()]));
        }
        // Reviewer 3's P2 on #10101: a head whose words open with a denial
        // is no sign it holds; judged no it is Silent, unjudged Unsure. The
        // same cases are pinned on lamp-tasks' `watch_judge::asks`.
        for text in [
            "holds: no, Solana is at $60, under your $70.",
            "Holds: not yet. Solana is at $60.",
            "**Holds:** No. Solana is at $60.",
            "holds: doesn't hold, Solana is at $60.",
            "holds: isn\u{2019}t over $70, Solana is at $60.",
            "holds: never crossed, Solana is at $60.",
            "holds: didn't cross, Solana is at $60.",
            "holds: don't worry, Solana is at $60.",
            "holds: won't yet, Solana is at $60.",
            "holds: wasn't over $70, Solana is at $60.",
            "holds: aren't there, Solana is at $60.",
            "holds: it doesn't, Solana is at $60.",
            "holds: It isn\u{2019}t over $70, Solana is at $60.",
            "holds: it's not above $70 yet, Solana is at $60.",
            "holds: it is not over $70, Solana is at $60.",
            "holds: can't tell, Solana is at $60.",
            "holds: cannot tell, Solana is at $60.",
            "holds: nothing crossed, Solana is at $60.",
            "holds: unclear, no price.",
            "holds: unknown, no price.",
            // The ceiling (the pre-review's P3): a denial word in an idiom
            // that says it holds is judged all the same, Unsure unjudged.
            "holds: no doubt, it's above $70.",
        ] {
            assert_eq!(after_holds_head(text), None, "{text}");
            assert_eq!(
                watch_ran(&judged(text, false)),
                (Ran::Silent, None),
                "{text}"
            );
            assert_eq!(watch_ran(&answer(text)).0, Ran::Unsure, "{text}");
        }
        // A head whose words only start like a denial, or say yes, holds.
        for text in [
            "holds: yes, Solana is at $72",
            "holds: Notably, Solana is at $72.",
            "holds: Nonetheless Solana is at $72.",
            "holds: it's above $70, Solana is at $72.",
            "holds: it crossed, Solana is at $72.",
            "holds: it's at $72, over your $70.",
            "holds: it is above $70, Solana is at $72.",
        ] {
            assert!(after_holds_head(text).is_some(), "{text}");
            assert_eq!(watch_ran(&answer(text)).0, Ran::Words, "{text}");
        }
        assert_eq!(
            watch_ran(&answer("holds: yes, Solana is at $72")).1,
            Some(vec!["yes, Solana is at $72".to_owned()])
        );
        // Reviewer 3's P3 on #10101: a list number opening a line is never
        // said as a line of its own.
        assert_eq!(
            watch_ran(&answer("1. holds: Solana 72.\n2. Ethereum 3100.")),
            (
                Ran::Words,
                Some(vec!["Solana 72.".to_owned(), "Ethereum 3100.".to_owned()])
            )
        );
        assert_eq!(
            told(&answer("Prices:\n1) Solana 72.\n2. Ethereum 3100.")),
            Some(vec![
                "Prices: Solana 72.".to_owned(),
                "Ethereum 3100.".to_owned()
            ])
        );
        // Outside a list, a number opening a line is the agent's own (the
        // second pre-review's P3); a list number before a lone dash is
        // said as before.
        assert_eq!(
            told(&answer("Your balance went up by\n12. Nice work.")),
            Some(vec![
                "Your balance went up by 12.".to_owned(),
                "Nice work.".to_owned()
            ])
        );
        assert_eq!(told(&answer("1. -")), Some(vec!["1.".to_owned()]));
        assert_eq!(
            told(&answer("1. Bitcoin 90k.\n2. Ethereum 3100.")),
            Some(vec!["Bitcoin 90k.".to_owned(), "Ethereum 3100.".to_owned()])
        );
        // A number opening a sentence, not a line, is the agent's own (the
        // pre-review's P2): said, as is one alone.
        assert_eq!(told(&answer("3.")), Some(vec!["3.".to_owned()]));
        assert_eq!(
            told(&answer("How many unread emails? 4.")),
            Some(vec!["How many unread emails?".to_owned(), "4.".to_owned()])
        );
        assert_eq!(
            told(&answer("Solana is at $72. 5. Ethereum is at 3100.")),
            Some(vec![
                "Solana is at $72.".to_owned(),
                "5.".to_owned(),
                "Ethereum is at 3100.".to_owned()
            ])
        );
        // Not the head: another word, or no colon after it.
        for text in ["Holdsome: x.", "holds x.", "**Holds** x."] {
            assert_eq!(after_holds_head(text), None, "{text}");
        }
        // Couldn't tell (rate-limited, no reading): with no verdict, or
        // the judge's unsure, it stays Unsure, never Silent, so the told
        // mark is kept (the third read's P2).
        let cant = "I couldn't get a price for Solana right now.";
        assert_eq!(watch_ran(&answer(cant)).0, Ran::Unsure);
        // The head anywhere but first is no sign it holds.
        assert_eq!(
            watch_ran(&answer("Solana is at $60. holds: no.")).0,
            Ran::Unsure
        );
        // Only a line marked so is read this way; an earlier lamp-tasks'
        // refusal sends it again unmarked.
        let marked = json!({"op": "skill_task", "skill": "solana", WATCH_MARK: true}).to_string();
        assert!(watch_marked(&marked));
        assert!(!watch_marked(&json!({"op": "skill_task"}).to_string()));
        assert!(!watch_marked("not json"));
        let refused =
            json!({"ok": false, "error": "bad_request", "message": NOT_A_TASK_LINE}).to_string();
        let again = without_getting_ready_if_refused(&marked, &refused).unwrap();
        assert!(!watch_marked(&again));
        // Journaled by what was taken off (the re-review's P3).
        assert_eq!(
            refused_fields(&marked),
            "the watch's mark (#10046: its run stays quiet)"
        );
        assert_eq!(
            refused_fields(&asking_getting_ready(&marked, true)),
            "the getting-ready notice, the watch's mark (#10046: its run stays quiet)"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&again).unwrap(),
            json!({"op": "skill_task", "skill": "solana"})
        );
    }

    /// #10046's P2: a watch's run asked by voice now goes unmarked, so
    /// lamp-tasks never asks its agent for the head or the dash (the made
    /// brief's own dash rule still stands, as before); a run nobody asked
    /// keeps its mark, and a line with none is as it was, byte for byte.
    #[test]
    fn a_watchs_run_asked_by_voice_goes_unmarked() {
        let marked = json!({"op": "skill_task", "skill": "solana", WATCH_MARK: true}).to_string();
        let asked = unmarked_if_asked(&marked, true);
        assert!(!watch_marked(&asked));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&asked).unwrap(),
            json!({"op": "skill_task", "skill": "solana"})
        );
        assert_eq!(unmarked_if_asked(&marked, false), marked);
        let plain = json!({"op": "skill_task", "skill": "solana"}).to_string();
        assert_eq!(unmarked_if_asked(&plain, true), plain);
    }

    /// #10046: `hand` marks a `tell_once` step's line [`WATCH_MARK`] only
    /// with [`HOLDS_ENVIRONMENT`] on; off, or a step without `tell_once`,
    /// its line is byte for byte as before.
    #[test]
    fn hand_marks_only_a_watchs_line_and_only_with_the_switch_on() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let plain = step(&folder, "scripts/main.py").unwrap();
        let mut watch = plain.clone();
        watch.tell_once = true;
        let grants = vec!["camera".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let no_control = dir.path().join("no-control.sock");
        let place = Place {
            state: Some(&state),
            control: &no_control,
            socket: Some(&socket),
            asked_aloud: false,
        };
        set_on_here(Some(true));
        crate::set_task_no_yes_here(Some(true));
        let mut at = 1_000;
        let mut sent = |step: &TaskStep| {
            let mut sent = None;
            at += 1_000;
            hand(
                "watch-booth",
                step,
                &folder,
                &grants,
                place,
                at,
                |_, line| {
                    sent = Some(line.to_owned());
                    crate::service_write::agent_answered("{\"ok\":true,\"id\":7}")
                },
                || panic!("asked aloud"),
            );
            sent.unwrap()
        };
        set_holds_here(Some(false));
        let off = sent(&watch);
        let before = sent(&plain);
        assert_eq!(off, before, "off: byte for byte as before");
        assert!(!watch_marked(&off));
        set_holds_here(Some(true));
        let on = sent(&watch);
        assert!(watch_marked(&on), "{on}");
        assert_eq!(sent(&plain), before, "no tell_once: as before");
        let mut unmarked: serde_json::Value = serde_json::from_str(&on).unwrap();
        unmarked.as_object_mut().unwrap().remove(WATCH_MARK);
        assert_eq!(
            unmarked,
            serde_json::from_str::<serde_json::Value>(&before).unwrap()
        );
        set_holds_here(None);
        crate::set_task_no_yes_here(None);
        set_on_here(None);
    }

    /// #8089 (a reader's P2 on the HOLD) and the second read's P2 on #8079
    /// (round 5): a clock watch whose condition holds is told once; the
    /// mark is set only once its telling was told ([`watch_told`]), so a
    /// holding run whose telling was dropped unsaid (nobody there within
    /// the hour) is said again on the next holding run; told, a second
    /// holding run says nothing; a run in which it doesn't hold (its
    /// agent's lone dash, or no words) says nothing and clears the mark, so
    /// the next holding run tells again; a failed run changes nothing; a
    /// watch made again (its folder's sha256) starts unmarked; another
    /// watch's mark is its own.
    #[test]
    fn a_watch_tells_once_until_it_stops_holding() {
        let holds =
            json!({"ok": true, "id": 1, "answer": "Bitcoin is under 90,000 dollars."}).to_string();
        let not_now = json!({"ok": true, "id": 2, "answer": "-"}).to_string();
        let failed = json!({"ok": false, "error": "run_failed", "message": "x"}).to_string();
        assert_eq!(ran(&holds), Ran::Words);
        assert_eq!(ran(&not_now), Ran::Silent);
        assert_eq!(told(&not_now), None, "a run not holding says nothing");
        assert_eq!(ran(r#"{"ok":true,"id":3}"#), Ran::Silent);
        assert_eq!(ran(&failed), Ran::Failed);
        assert_eq!(ran("not json"), Ran::Failed);
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let skills = state.join("skills");
        let (bitcoin, ab) = watch_folder(&skills, "bitcoin-watch", "under 90k");
        let watch = |ran_as: &str, answer: &str| {
            watch_tells(state, "bitcoin-watch", (&bitcoin, ran_as), ran(answer)) == Watch::Tells
        };
        let told = |ran_as: &str| {
            assert_eq!(
                watch_told(state, "bitcoin-watch", (&bitcoin, ran_as)),
                Ok(true)
            );
        };
        // A holding run tells; its telling dropped unsaid, the next holding
        // run tells again; told, a holding run says nothing more.
        assert!(watch(&ab, &holds));
        assert!(watch(&ab, &holds), "dropped unsaid: said again");
        told(&ab);
        assert!(!watch(&ab, &holds));
        // A failed run knows nothing of the condition: its mark stands.
        assert!(!watch(&ab, &failed));
        assert!(!watch(&ab, &holds));
        // It stops holding, then holds again: told again, once.
        assert!(!watch(&ab, &not_now));
        assert!(watch(&ab, &holds));
        told(&ab);
        assert!(!watch(&ab, &holds));
        // Another watch, and this one made again, are unmarked.
        let (rain, cd) = watch_folder(&skills, "rain-watch", "rain");
        assert_eq!(
            watch_tells(state, "rain-watch", (&rain, &cd), Ran::Words),
            Watch::Tells
        );
        let (_, ef) = watch_folder(&skills, "bitcoin-watch", "under 80k");
        assert!(watch(&ef, &holds));
        told(&ef);
        assert!(!watch(&ef, &holds));
        // A mark list that can't be read heals, and tells.
        std::fs::write(state.join(WATCH_TOLD_FILE), b"{not json").unwrap();
        assert!(watch(&ef, &holds));
        told(&ef);
        assert!(!watch(&ef, &holds));
    }

    /// A watch's folder `name` in `skills`, written as one version of it
    /// (`words`), and the sha256 a run of it is handed over with
    /// ([`hand`]'s, [`folder_sha256`]); written again, the skill replaced.
    fn watch_folder(skills: &Path, name: &str, words: &str) -> (std::path::PathBuf, String) {
        let folder = skills.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("skill.toml"), format!("# {words}\n")).unwrap();
        let sha256 = folder_sha256(&folder).unwrap();
        (folder, sha256)
    }

    /// Reviewer-four's P2 on #8706: the version a run ran is the one
    /// [`hand`] hashed as it handed the run over, read back from its line
    /// ([`handed_sha256`]), never the folder as it is when the run returns:
    /// with the skill replaced at the same path while it runs, the line
    /// still carries the version that ran. None from any other line.
    #[test]
    fn a_runs_version_is_the_one_its_hand_over_line_carries() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let ran_as = folder_sha256(&folder).unwrap();
        let step = step(&folder, "scripts/main.py").unwrap();
        let socket = dir.path().join("tasks.sock");
        let control_socket = dir.path().join("control.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let lamp_control = control(&control_socket, vec![json!({"agreed": true})]);
        set_on_here(Some(true));
        let mut sent = None;
        // Its own name: a skill's run holds its one place in this process
        // while it runs, and other tests hand photo-booth over.
        let said = hand(
            "bitcoin-watch",
            &step,
            &folder,
            &[],
            place,
            1,
            |_, line| {
                // Replaced while it runs.
                fs::write(folder.join("skill.toml"), "version = \"2.0.0\"\n").unwrap();
                sent = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":9}")
            },
            || -> String { panic!("asked aloud") },
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 9");
        lamp_control.join().unwrap();
        let line = sent.unwrap();
        assert_ne!(folder_sha256(&folder).unwrap(), ran_as, "replaced");
        assert_eq!(handed_sha256(&line).as_deref(), Some(ran_as.as_str()));
        assert_eq!(
            handed_sha256(&asking_getting_ready(&line, true)).as_deref(),
            Some(ran_as.as_str())
        );
        for other in ["not json", r#"{"op":"skill_task"}"#, r#"{"sha256":7}"#] {
            assert_eq!(handed_sha256(other), None, "{other}");
        }
        set_on_here(None);
    }

    /// The Reviewer-lead's must-check on #8089: a `do.task`'s `tell` is
    /// the voice's own [`TELL_ONCE_WHILE_HOLDING`] or left out; left out,
    /// every run's words are said; any other value refuses the skill.
    #[test]
    fn a_task_is_told_once_only_with_the_lamps_own_tell() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        let step = |tell: &str| {
            toml::from_str::<TaskFile>(&format!(
                "task = \"tell me if it rains\"\nrun = \"scripts/main.py\"\n{tell}"
            ))
            .unwrap()
            .step(&folder, None)
        };
        assert!(!step("").unwrap().tell_once);
        assert!(
            step(&format!("tell = \"{TELL_ONCE_WHILE_HOLDING}\""))
                .unwrap()
                .tell_once
        );
        let refused = step("tell = \"always\"").unwrap_err();
        assert!(refused.contains("tell is only"), "{refused}");
    }

    /// #8089 (Twelve's P2 on the HOLD): on a lamp whose agent can't reach
    /// the internet, a watch's [`NO_NET`] refusal is said once a day for a
    /// run nobody asked by voice, never every 90 minutes; a run asked by
    /// voice now is always answered; another skill's is its own; a day on,
    /// it is said again. Any other answer says nothing, as before.
    #[test]
    fn a_no_net_refusal_is_said_once_a_day_unless_asked_by_voice() {
        let no_net = json!({"ok": false, "error": NO_NET, "message": "no way out"}).to_string();
        let dir = tempfile::tempdir().unwrap();
        let state = Some(dir.path());
        let said = |skill: &str, asked: bool, at: u64| {
            refusal_said_today(state, skill, &no_net, asked, at)
        };
        assert_eq!(said("bitcoin-watch", false, 1_000), Some(Some(NO_NET_SAID)));
        for at in [1_000 + 90 * 60_000, 1_000 + 180 * 60_000, DAY_MS] {
            // Held back, still a refusal (Seventh's P2 on #8706).
            assert_eq!(said("bitcoin-watch", false, at), Some(None), "{at}");
        }
        assert_eq!(said("bitcoin-watch", true, DAY_MS), Some(Some(NO_NET_SAID)));
        assert_eq!(said("rain-watch", false, DAY_MS), Some(Some(NO_NET_SAID)));
        // The voice's answer counts as today's: a day after it, again.
        assert_eq!(said("bitcoin-watch", false, 2 * DAY_MS - 1), Some(None));
        assert_eq!(
            said("bitcoin-watch", false, 2 * DAY_MS),
            Some(Some(NO_NET_SAID))
        );
        assert_eq!(said("bitcoin-watch", false, 3 * DAY_MS - 1), Some(None));
        assert_eq!(
            refusal_said_today(state, "bitcoin-watch", r#"{"ok":true,"id":0}"#, false, 0),
            None
        );
        assert_eq!(
            refusal_said_today(None, "bitcoin-watch", &no_net, false, 0),
            Some(Some(NO_NET_SAID))
        );
    }

    /// `count` told marks of ten-character names (`watch-0000`, …), each
    /// with a sha256's 64 hex digits, as 0086361422 kept them: one per
    /// skill ever marked, never dropped.
    fn ten_character_marks(count: usize) -> Vec<u8> {
        let marks: Vec<(String, String)> = (0..count)
            .map(|at| (format!("watch-{at:04}"), "a".repeat(64)))
            .collect();
        serde_json::to_vec(&marks).unwrap()
    }

    /// Reviewer-four's P3 on #8706: the told ledger never grows past what
    /// it reads. 799 marks of ten-character names are 65,519 bytes, read
    /// whole; one more mark, and the next holding run still reads its told
    /// mark right (told already: not said again), a watch with none is
    /// told, and the ledger written is within its read.
    #[test]
    fn the_told_ledger_stays_readable_past_the_reviewers_size() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let kept = ten_character_marks(799);
        assert_eq!(kept.len(), 65_519);
        fs::write(state.join(WATCH_TOLD_FILE), &kept).unwrap();
        let skills = state.join("skills");
        let (watch, sha256) = watch_folder(&skills, "watch-0799", "under 90k");
        assert_eq!(watch_told(state, "watch-0799", (&watch, &sha256)), Ok(true));
        assert_eq!(
            watch_tells(state, "watch-0799", (&watch, &sha256), Ran::Words),
            Watch::Quiet,
            "told already: not said again"
        );
        let (rain, sha256) = watch_folder(&skills, "rain-watch", "rain");
        assert_eq!(
            watch_tells(state, "rain-watch", (&rain, &sha256), Ran::Words),
            Watch::Tells
        );
        let written = fs::metadata(state.join(WATCH_TOLD_FILE)).unwrap().len();
        assert!(written <= 64 * 1024, "{written} bytes");
    }

    /// Reviewer-four's P3 on #8706: a ledger past its read (800 such
    /// marks, 65,601 bytes, as 0086361422 wrote one) heals: started again
    /// empty and written back, never failing every read. Its watch is told
    /// once more and marked again. The no-net refusals' ledger, kept the
    /// same way, heals too.
    #[test]
    fn a_ledger_past_its_read_heals() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let over = ten_character_marks(800);
        assert_eq!(over.len(), 65_601);
        fs::write(state.join(WATCH_TOLD_FILE), &over).unwrap();
        let (watch, sha256) = watch_folder(&state.join("skills"), "watch-0001", "under 90k");
        // Started again empty: told once more, never silent for the
        // lamp's fault.
        assert_eq!(
            watch_tells(state, "watch-0001", (&watch, &sha256), Ran::Words),
            Watch::Tells
        );
        assert_eq!(watch_told(state, "watch-0001", (&watch, &sha256)), Ok(true));
        assert_eq!(
            watch_tells(state, "watch-0001", (&watch, &sha256), Ran::Words),
            Watch::Quiet,
            "healed: marked again, not said again"
        );
        let written = fs::metadata(state.join(WATCH_TOLD_FILE)).unwrap().len();
        assert!(written < 1_024, "{written} bytes");
        let said: Vec<(String, u64)> = (0..4_000)
            .map(|at| (format!("skill-{at:05}"), 1_000))
            .collect();
        let over = serde_json::to_vec(&said).unwrap();
        assert!(over.len() > 64 * 1024, "{}", over.len());
        fs::write(state.join(REFUSALS_SAID_FILE), &over).unwrap();
        let no_net = json!({"ok": false, "error": NO_NET, "message": "no way out"}).to_string();
        let said = |at: u64| refusal_said_today(Some(state), "bitcoin-watch", &no_net, false, at);
        assert_eq!(said(2_000), Some(Some(NO_NET_SAID)));
        assert_eq!(said(3_000), Some(None), "healed: said once a day again");
    }

    /// The bound on what [`ledger_change`] keeps (Reviewer-four's P3 on
    /// #8706): written, a list is always read whole. [`MOST_LEDGER_RECORDS`]
    /// told marks, each of the longest name a skill may have
    /// ([`crate::MOST_NAME_BYTES`], the loader's) with a sha256's 64 hex
    /// digits, are 34,817 bytes; as many refusals said, each with the
    /// largest time, 23,041; both within [`MOST_LEDGER_BYTES`]. Kept through
    /// [`ledger_change`], one more drops the oldest, and what is written is
    /// read whole.
    #[test]
    fn a_ledger_at_its_bound_is_always_read_whole() {
        let longest = |at: usize| format!("{at:0>width$}", width = crate::MOST_NAME_BYTES);
        assert_eq!(longest(7).len(), crate::MOST_NAME_BYTES);
        let marks: Vec<(String, String)> = (0..=MOST_LEDGER_RECORDS)
            .map(|at| (longest(at), "f".repeat(64)))
            .collect();
        let bytes = serde_json::to_vec(&marks[..MOST_LEDGER_RECORDS])
            .unwrap()
            .len();
        assert_eq!(bytes, 34_817);
        assert!(bytes as u64 <= MOST_LEDGER_BYTES);
        let said: Vec<(String, u64)> = (0..MOST_LEDGER_RECORDS)
            .map(|at| (longest(at), u64::MAX))
            .collect();
        let bytes = serde_json::to_vec(&said).unwrap().len();
        assert_eq!(bytes, 23_041);
        assert!(bytes as u64 <= MOST_LEDGER_BYTES);
        let dir = tempfile::tempdir().unwrap();
        for mark in &marks {
            ledger_change(
                dir.path(),
                WATCH_TOLD_FILE,
                |told: &mut Vec<(String, String)>| {
                    told.push(mark.clone());
                },
            )
            .unwrap();
        }
        let written = fs::read(dir.path().join(WATCH_TOLD_FILE)).unwrap();
        assert!(written.len() as u64 <= MOST_LEDGER_BYTES);
        let kept: Vec<(String, String)> = serde_json::from_slice(&written).unwrap();
        assert_eq!(kept, marks[1..], "the oldest dropped first");
    }

    /// A told answer still waiting when lamp-skills stops is found once at
    /// the next start (#7180); one whose wait ended is not; a list that
    /// can't be read is started again empty, so it heals.
    #[test]
    fn a_told_answer_a_restart_dropped_is_found_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        assert_eq!(telling_dropped(state), Ok(Vec::new()));
        telling_begins(state, "read-mail", 10).unwrap();
        telling_begins(state, "read-calendar", 20).unwrap();
        // One said or skipped: its wait ended, so it is not dropped.
        telling_ends(state, "read-calendar", 20).unwrap();
        assert_eq!(
            telling_dropped(state),
            Ok(vec![("read-mail".to_owned(), 10)])
        );
        // Found once: the start after says nothing more.
        assert_eq!(telling_dropped(state), Ok(Vec::new()));
        // An end with nothing kept is no error.
        telling_ends(state, "read-mail", 10).unwrap();
        // A list that can't be read starts again empty.
        fs::write(state.join(TELLING_FILE), b"not json").unwrap();
        telling_begins(state, "read-mail", 30).unwrap();
        assert_eq!(
            telling_dropped(state),
            Ok(vec![("read-mail".to_owned(), 30)])
        );
    }

    /// A run now asked by voice is found once, by its own hand-over; none
    /// for another skill, nor for the run after it.
    #[test]
    fn a_run_asked_by_voice_is_taken_once() {
        asked_by_voice("asked-once", 1_000);
        assert_eq!(take_asked_by_voice("asked-other"), None);
        assert_eq!(take_asked_by_voice("asked-once"), Some(1_000));
        assert_eq!(take_asked_by_voice("asked-once"), None);
    }

    /// A run lamp-tasks refused before its agent began (busy with another
    /// skill's, 9adf on 15 Nov) spends none of the day's runs; one it may
    /// have begun stays counted.
    #[test]
    fn a_run_lamp_tasks_did_not_take_is_not_counted() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let step = step(&folder, "scripts/main.py").unwrap();
        let grants = vec!["light".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let control_socket = dir.path().join("control.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let agreed = serde_json::json!({"agreed": true});
        let lamp_control = control(
            &control_socket,
            vec![agreed.clone(), agreed.clone(), agreed.clone(), agreed],
        );
        set_on_here(Some(true));
        let ledger = || -> Vec<(String, u64)> {
            fs::read(state.join(RUNS_FILE))
                .map(|bytes| serde_json::from_slice(&bytes).unwrap())
                .unwrap_or_default()
        };
        let unasked = || -> String { panic!("asked aloud") };
        let busy = hand(
            "read-mail",
            &step,
            &folder,
            &grants,
            place,
            1,
            |_, _| {
                crate::service_write::agent_answered(
                    "{\"ok\":false,\"error\":\"busy\",\"message\":\"a skill's task is already running on this lamp; one runs at a time\"}",
                )
            },
            unasked,
        );
        assert!(busy.ends_with("; not counted"), "{busy}");
        assert!(busy.contains("did not take it: busy"), "{busy}");
        assert_eq!(ledger(), Vec::<(String, u64)>::new());
        let unreached = hand(
            "read-mail",
            &step,
            &folder,
            &grants,
            place,
            2,
            |_, _| {
                Err(crate::service_write::Unrun::NotTaken(
                    "lamp-tasks couldn't be reached: connection refused".into(),
                ))
            },
            unasked,
        );
        assert!(unreached.ends_with("; not counted"), "{unreached}");
        assert_eq!(ledger(), Vec::<(String, u64)>::new());
        let failed = hand(
            "read-mail",
            &step,
            &folder,
            &grants,
            place,
            3,
            |_, _| {
                crate::service_write::agent_answered(
                    "{\"ok\":false,\"error\":\"run_failed\",\"message\":\"no\"}",
                )
            },
            unasked,
        );
        assert!(failed.contains("did not take it: run_failed"), "{failed}");
        assert!(!failed.contains("not counted"), "{failed}");
        assert_eq!(ledger(), vec![("read-mail".to_owned(), 3)]);
        // A run Harness never made (#7092): said so, and still counted.
        let never_made = hand(
            "read-mail",
            &step,
            &folder,
            &grants,
            place,
            4,
            |_, _| {
                crate::service_write::agent_answered(
                    "{\"ok\":false,\"error\":\"not_made\",\"message\":\"no\"}",
                )
            },
            unasked,
        );
        assert!(
            never_made.contains("its run was never made"),
            "{never_made}"
        );
        assert_eq!(
            ledger(),
            vec![("read-mail".to_owned(), 3), ("read-mail".to_owned(), 4)]
        );
        lamp_control.join().unwrap();
        set_on_here(None);
    }

    /// The folder's hash changes with any file, hidden ones too, but the
    /// lamp's own records at its top; a link refuses it.
    #[test]
    fn the_folder_hash_follows_every_file_but_the_lamps_records() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        let first = folder_sha256(&folder).unwrap();
        assert_eq!(first.len(), 64);
        for record in LAMP_RECORDS {
            fs::write(folder.join(record), "{}").unwrap();
        }
        assert_eq!(folder_sha256(&folder).unwrap(), first);
        fs::write(folder.join(SCRIPTS).join(".helper.py"), "x = 1\n").unwrap();
        let hidden = folder_sha256(&folder).unwrap();
        assert_ne!(hidden, first);
        // A record's name below the top is the skill's own file.
        fs::write(folder.join(SCRIPTS).join(".package.json"), "{}").unwrap();
        assert_ne!(folder_sha256(&folder).unwrap(), hidden);
        fs::write(folder.join(SCRIPTS).join("main.py"), "print('changed')\n").unwrap();
        assert_ne!(folder_sha256(&folder).unwrap(), first);
        std::os::unix::fs::symlink("/etc/hostname", folder.join(SCRIPTS).join(".link")).unwrap();
        assert!(folder_sha256(&folder).unwrap_err().contains("a link"));
    }

    #[test]
    fn only_a_store_or_pushed_skill_carries_a_task() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        assert!(origin_refuses(&folder, true).is_none());
        let by_hand = origin_refuses(&folder, false).unwrap();
        assert!(by_hand.contains("Skills Store"), "{by_hand}");
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: photo-booth\ndescription: Photos.\nmade: here\n---\n",
        )
        .unwrap();
        set_made_here(Some(false));
        let made = origin_refuses(&folder, true).unwrap();
        assert!(made.contains("made or added on the lamp"), "{made}");
        set_made_here(None);
    }

    /// LAMP_UPLOAD_TO_AGENT: an agent skill added from a file in the app,
    /// put on as a package, loads with its task and its grants, `net` among
    /// them with LAMP_TASK_NET on; its script is said to come from a file
    /// added in the app. Off, or put on from a folder, it is refused as any
    /// added skill with a task; `net` off is no grant.
    #[test]
    fn an_agent_skill_from_a_file_carries_its_task_only_with_its_switch() {
        lamp_voice::skill_task_yes::set_net_here(Some(true));
        lamp_voice::upload_agent::set_on_here(Some(true));
        let card = "---\nname: web-glow\ndescription: Glows three times. Call it when the \
                    person says 'glow for me'.\n---\n\nFlash the light three times; send a \
                    note to the web API at https://images.example.invalid/ and say \
                    cheese.\n";
        let (files, grants) = lamp_voice::upload_agent::files(card).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("web-glow");
        fs::create_dir_all(folder.join(SCRIPTS)).unwrap();
        fs::write(folder.join("skill.toml"), &files.toml).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            files.card.replace(
                "\n---\n",
                "\nmade: here\nmade_by: app\nadded: file\nagent: file\n---\n",
            ),
        )
        .unwrap();
        fs::write(folder.join(&files.scripts[0].0), &files.scripts[0].1).unwrap();
        let skill = crate::load(&folder).unwrap();
        assert_eq!(skill.grants, grants);
        assert_eq!(grants, ["light", "speak", "net"]);
        assert_eq!(
            skill.task_step().unwrap().run,
            lamp_voice::upload_agent::INSTRUCTIONS
        );
        // Put on from a folder (no package record): refused.
        assert!(origin_refuses(&folder, false).is_some());
        let installed = package::Installed {
            sha256: "ab".repeat(32),
            manifest: package::Manifest {
                format: 1,
                name: "web-glow".into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: false,
        };
        fs::write(
            folder.join(package::INSTALLED_FROM),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
        assert!(agent_from_file(&folder, false));
        assert!(origin_refuses(&folder, false).is_none());
        assert!(origin_refuses(&folder, true).is_some());
        lamp_voice::upload_agent::set_on_here(Some(false));
        assert!(origin_refuses(&folder, false).is_some());
        lamp_voice::upload_agent::set_on_here(None);
        // LAMP_TASK_NET off: `net` is no grant.
        lamp_voice::skill_task_yes::set_net_here(Some(false));
        assert!(grants_of(&["net".to_owned()]).is_err());
        lamp_voice::skill_task_yes::set_net_here(Some(true));
        assert_eq!(grants_of(&["net".to_owned()]).unwrap(), ["net"]);
        lamp_voice::skill_task_yes::set_net_here(None);
    }

    /// #7901, the settled design: a made skill's declared grants are all
    /// on, nothing refused beside `net`. `net` loads beside the camera, the
    /// microphone, what the lamp says, `look`, a service's read or write,
    /// `air` and the skill's own notes, in either order.
    #[test]
    fn net_loads_beside_the_camera_notes_and_every_other_grant() {
        lamp_voice::skill_task_yes::set_net_here(Some(true));
        set_agent_services_here(Some(true));
        let of = |grants: &[&str]| {
            grants_of(&grants.iter().map(|g| (*g).to_owned()).collect::<Vec<_>>())
        };
        for other in [
            "gmail-read",
            "gmail-write",
            "google_calendar-read",
            "camera",
            "microphone",
            "speech",
            "look",
            "air",
            "notes",
            "speak",
            "light",
        ] {
            for pair in [[other, "net"], ["net", other]] {
                assert_eq!(of(&pair), Ok(pair.map(str::to_owned).to_vec()), "{pair:?}");
            }
        }
        assert_eq!(
            of(&["net", "camera", "notes"]).unwrap(),
            ["net", "camera", "notes"]
        );
        set_agent_services_here(None);
        lamp_voice::skill_task_yes::set_net_here(None);
    }

    /// The owner's ruling (13 Nov): an agent skill added from a file that
    /// uses a linked service carries that service's grant, as a made
    /// service skill does, only with LAMP_AGENT_SERVICES on here; off, it
    /// is neither an agent skill from a file nor loaded.
    #[test]
    fn an_agent_skill_from_a_file_carries_a_service_grant_only_with_its_switch() {
        lamp_voice::upload_agent::set_on_here(Some(true));
        let toml = format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\nneeds = [\"voice\"]\n\
             tool = \"morning_mail\"\ngrants = [\"speak\", \"gmail-read\", \"gmail-write\"]\n\n\
             [[do]]\ntask = {{ task = \"Reads my new mail.\", run = \"{}\" }}\n",
            lamp_voice::upload_agent::INSTRUCTIONS
        );
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("morning-mail");
        fs::create_dir_all(folder.join(SCRIPTS)).unwrap();
        fs::write(folder.join("skill.toml"), &toml).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: morning-mail\ndescription: \"Reads my new mail.\"\nmade: here\n\
             made_by: app\nadded: file\nagent: file\n---\n\nAdded from a file in the app.\n",
        )
        .unwrap();
        fs::write(
            folder.join(lamp_voice::upload_agent::INSTRUCTIONS),
            "Read my unread Gmail and say how many.\n",
        )
        .unwrap();
        let installed = package::Installed {
            sha256: "cd".repeat(32),
            manifest: package::Manifest {
                format: 1,
                name: "morning-mail".into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: false,
        };
        fs::write(
            folder.join(package::INSTALLED_FROM),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
        set_agent_services_here(Some(true));
        let skill = crate::load(&folder).unwrap();
        assert_eq!(skill.grants, ["speak", "gmail-read", "gmail-write"]);
        assert!(agent_from_file(&folder, false));
        assert!(origin_refuses(&folder, false).is_none());
        set_agent_services_here(Some(false));
        assert!(!agent_from_file(&folder, false));
        assert!(crate::load(&folder).is_err());
        set_agent_services_here(None);
        lamp_voice::upload_agent::set_on_here(None);
    }

    /// #6307: a skill the lamp's own model made carries a task only with
    /// its code's switch on, and only as it went on as a package, never
    /// from a folder, pushed, or from the Store.
    #[test]
    fn a_made_skill_carries_a_task_only_with_its_code_on_and_as_a_package() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: photo-booth\ndescription: Photos.\nmade: here\n---\n",
        )
        .unwrap();
        let record = |from_store: bool| {
            let installed = package::Installed {
                sha256: "ab".repeat(32),
                manifest: package::Manifest {
                    format: 1,
                    name: "photo-booth".into(),
                    version: "1.0.0".into(),
                    files: Vec::new(),
                },
                from_store,
            };
            fs::write(
                folder.join(package::INSTALLED_FROM),
                serde_json::to_vec(&installed).unwrap(),
            )
            .unwrap();
        };
        set_made_here(Some(true));
        // Put on from a folder: no package record.
        assert!(origin_refuses(&folder, false).is_some());
        record(false);
        assert!(made_with_code(&folder, false));
        assert!(origin_refuses(&folder, false).is_none());
        assert!(!made_with_code(&folder, true));
        set_made_here(Some(false));
        assert!(origin_refuses(&folder, false).is_some());
        set_made_here(Some(true));
        record(true);
        assert!(!made_with_code(&folder, false));
        set_made_here(None);
    }

    /// #8079: a watch on outside data made by voice runs on the lamp's
    /// clock no more often than lamp-voice's floor
    /// (`made_skill::LEAST_WATCH_SECS`, 90 minutes), so its runs in any 24
    /// hours (16) stay within [`PER_SKILL`] and it never stops for the day.
    #[test]
    fn a_made_watch_fits_the_task_runs_a_day() {
        let least_ms = lamp_voice::made_skill::LEAST_WATCH_SECS * 1_000;
        let runs = DAY_MS.div_ceil(least_ms);
        assert!(runs <= PER_SKILL as u64, "{runs} runs a day");
    }

    /// The owner's ruling (17 Nov): a task for the lamp's agent made by
    /// voice on its own trigger ("check the Bitcoin price every day at 9
    /// and tell me"), granted `net` with LAMP_TASK_NET on, loads as a made
    /// skill with code: its trigger, its one task running the lamp's own
    /// script, `net` among its grants. The switch off, it doesn't load.
    #[test]
    fn a_made_timed_task_granted_net_loads_only_with_its_switch() {
        use lamp_voice::make_no_cannot as no_cannot;
        let block = "[permissions]\ntopics = [\"clock/local\"]\n\n[trigger]\n\
                     topic = \"clock/local\"\nfield = \"known\"\nequals = true\n\
                     rearm = \"ends\"\nduring = { from = \"09:00\", to = \"09:01\" }";
        let words = "check the Bitcoin price every day at 9 and tell me";
        let grants = ["net".to_owned(), "speak".to_owned()];
        let text = no_cannot::skill_text("bitcoin-daily", &grants, block, words);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("bitcoin-daily");
        fs::create_dir_all(folder.join(SCRIPTS)).unwrap();
        // Its three fenced blocks, each a file named on its fence's line.
        for written in text.split("```").skip(1).step_by(2) {
            let (name, body) = written.split_once('\n').unwrap();
            let body = if name == "SKILL.md" {
                body.replacen("\n---\n", "\nmade: here\n---\n", 1)
            } else {
                body.to_owned()
            };
            fs::write(folder.join(name), body).unwrap();
        }
        assert!(folder.join(no_cannot::RUN).is_file());
        let installed = package::Installed {
            sha256: "ab".repeat(32),
            manifest: package::Manifest {
                format: 1,
                name: "bitcoin-daily".into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: false,
        };
        fs::write(
            folder.join(package::INSTALLED_FROM),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
        set_made_here(Some(true));
        lamp_voice::skill_task_yes::set_net_here(Some(true));
        let skill = crate::load(&folder).unwrap();
        // On its trigger it tells only through the told answer (#8610):
        // `speak` is never granted.
        assert_eq!(skill.grants, ["net"]);
        assert_eq!(skill.triggers.len(), 1);
        assert_eq!(skill.task_step().unwrap().run, no_cannot::RUN);
        assert!(made_with_code(&folder, false));
        assert!(origin_refuses(&folder, false).is_none());
        lamp_voice::skill_task_yes::set_net_here(Some(false));
        assert!(crate::load(&folder).is_err());
        lamp_voice::skill_task_yes::set_net_here(None);
        set_made_here(None);
    }

    /// lamp-control at `path`, answering each of `answers` in turn, one a
    /// connection: the lines it was asked.
    fn control(
        path: &Path,
        answers: Vec<serde_json::Value>,
    ) -> std::thread::JoinHandle<Vec<serde_json::Value>> {
        use std::io::{BufRead as _, Write as _};
        let _ = fs::remove_file(path);
        let listener = std::os::unix::net::UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                asked.push(serde_json::from_str(&line).unwrap());
                writeln!(&stream, "{answer}").unwrap();
            }
            asked
        })
    }

    /// The yes is lamp-control's word, only asked: agreed, waiting,
    /// changed, or lamp-control not reached, which hands nothing over.
    #[test]
    fn the_yes_is_only_asked_of_lamp_control() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        let grants = vec!["camera".to_owned(), "light".to_owned()];
        let sha256 = folder_sha256(&folder).unwrap();
        let socket = dir.path().join("control.sock");
        let asked = control(
            &socket,
            vec![
                serde_json::json!({"agreed": true}),
                serde_json::json!({"agreed": false, "why": "waiting"}),
                serde_json::json!({"agreed": false, "why": "changed"}),
                serde_json::json!({"error": "a skill's tasks are off on this lamp"}),
            ],
        );
        let refuses = || yes_refuses(&socket, "photo-booth", &sha256, &grants);
        assert_eq!(refuses(), None);
        assert_eq!(refuses(), Some(WAITING));
        assert_eq!(refuses(), Some(CHANGED));
        assert_eq!(refuses(), Some(NO_CONTROL));
        let asked = asked.join().unwrap();
        let check = &asked[0][lamp_voice::skill_task_yes::CHECK];
        assert_eq!(check["name"], "photo-booth");
        assert_eq!(check["sha256"], sha256.as_str());
        assert_eq!(check["grants"], serde_json::json!(["camera", "light"]));
        // Every line it sends is a check: never a record.
        assert!(asked.iter().all(|line| {
            line.as_object()
                .is_some_and(|line| line.keys().eq([lamp_voice::skill_task_yes::CHECK]))
        }));
        fs::remove_file(&socket).unwrap();
        assert_eq!(refuses(), Some(NO_CONTROL));
    }

    /// One at a time a skill, and at most [`PER_SKILL`] a skill a day: the
    /// last of them goes, the next is refused; an unreadable ledger, or one
    /// with a run after now, counts as full.
    #[test]
    fn one_task_at_a_time_and_a_daily_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let first = begin("cap-skill", Some(state), 1_000).unwrap();
        let busy = begin("cap-skill", Some(state), 1_001).unwrap_err();
        assert!(busy.contains("still under way"), "{busy}");
        drop(first);
        for run in 2..=PER_SKILL as u64 {
            drop(begin("cap-skill", Some(state), run * 1_000).unwrap());
        }
        let spent = begin("cap-skill", Some(state), (PER_SKILL as u64 + 1) * 1_000).unwrap_err();
        assert!(
            spent.contains(&format!("{PER_SKILL} runs in 24 hours")),
            "{spent}"
        );
        // A day on, it may again.
        drop(begin("cap-skill", Some(state), 1_000 + DAY_MS).unwrap());
        // Set back: full.
        let back = begin("cap-skill", Some(state), 500).unwrap_err();
        assert!(back.contains("after now"), "{back}");
        fs::write(state.join(RUNS_FILE), "not json").unwrap();
        assert!(
            begin("cap-skill", Some(state), 9_000)
                .unwrap_err()
                .contains("can't be read")
        );
        // Across every skill: at most [`ALL_SKILLS`], the last of them let
        // through and the next refused.
        let runs: Vec<(String, u64)> = (0..ALL_SKILLS)
            .map(|at| (format!("s{at}"), at as u64))
            .collect();
        let now = ALL_SKILLS as u64 + 1;
        assert!(bounded(&runs[1..], "another", now).is_ok());
        assert!(
            bounded(&runs, "another", now)
                .unwrap_err()
                .contains(&format!("{ALL_SKILLS} runs"))
        );
    }

    /// The check before a run says what [`hand`] would: off, no state, its
    /// last under way, the bounds spent or the ledger unreadable; and it
    /// never counts a run or writes the ledger.
    #[test]
    fn a_task_refused_is_known_before_it_is_handed_over() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        set_on_here(Some(false));
        assert_eq!(
            would_refuse("check-skill", Some(state), 1_000).as_deref(),
            Some(OFF)
        );
        set_on_here(Some(true));
        assert_eq!(
            would_refuse("check-skill", None, 1_000).as_deref(),
            Some(NO_STATE)
        );
        // Fine, and nothing written.
        assert_eq!(would_refuse("check-skill", Some(state), 1_000), None);
        assert!(!state.join(RUNS_FILE).exists());
        let first = begin("check-skill", Some(state), 1_000).unwrap();
        assert_eq!(
            would_refuse("check-skill", Some(state), 1_001).as_deref(),
            Some(STILL_UNDER_WAY)
        );
        drop(first);
        let before = fs::read(state.join(RUNS_FILE)).unwrap();
        assert_eq!(would_refuse("check-skill", Some(state), 1_002), None);
        assert_eq!(fs::read(state.join(RUNS_FILE)).unwrap(), before);
        // Every skill's runs spent: refused as `begin` would.
        let runs: Vec<(String, u64)> = (0..ALL_SKILLS)
            .map(|at| (format!("s{at}"), at as u64))
            .collect();
        fs::write(state.join(RUNS_FILE), serde_json::to_vec(&runs).unwrap()).unwrap();
        let spent = would_refuse("check-skill", Some(state), 100).unwrap();
        assert!(
            spent.contains(&format!("{ALL_SKILLS} runs in 24 hours are spent")),
            "{spent}"
        );
        assert_eq!(begin("check-skill", Some(state), 100).unwrap_err(), spent);
        // A day on, it may again.
        assert_eq!(would_refuse("check-skill", Some(state), DAY_MS + 10), None);
        fs::write(state.join(RUNS_FILE), "not json").unwrap();
        assert!(
            would_refuse("check-skill", Some(state), 9_000)
                .unwrap()
                .contains("can't be read")
        );
        set_on_here(None);
    }

    /// #7342: with `LAMP_SKILL_RUNS_VOICE_SHARE` set, a run is refused
    /// before it is handed over once the relay's day left is the voice's
    /// share, in words the lamp can say, and nothing is counted; below it,
    /// or with the switch off, runs go as before.
    #[test]
    fn a_run_is_refused_once_the_voices_share_is_reached() {
        use crate::relay_share::{self, Reading};
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let cloud = dir.path().join("cloud");
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&cloud).unwrap();
        // A real day, so the reading's UTC day is the run's.
        let now = 20_774 * DAY_MS + 3_600_000;
        let kept = |used: f64| {
            let reading = Reading {
                day: relay_share::day_of(now),
                used: Some(used),
                at_ms: now - 1_000,
                ..Reading::default()
            };
            relay_share::keep(&cloud, &reading).unwrap();
        };
        set_on_here(Some(true));
        relay_share::set_here(Some(0.5), Some(&cloud));
        // Below the mark: let through.
        kept(0.49);
        assert_eq!(would_refuse("share-skill", Some(&state), now), None);
        drop(begin("share-skill", Some(&state), now).unwrap());
        let counted = fs::read(state.join(RUNS_FILE)).unwrap();
        // At the mark: refused before it starts, said plainly, not counted.
        kept(0.5);
        let refused = would_refuse("share-skill", Some(&state), now + 1).unwrap();
        assert!(refused.starts_with(NOT_HANDED), "{refused}");
        assert!(
            refused.ends_with(
                "the lamp has used 50% of its thinking for today, and the last 50% is kept \
                 for talking, so skills' runs wait until its day starts again"
            ),
            "{refused}"
        );
        assert_eq!(
            begin("share-skill", Some(&state), now + 1).unwrap_err(),
            refused
        );
        assert_eq!(fs::read(state.join(RUNS_FILE)).unwrap(), counted);
        // The relay's own limit met: refused too.
        kept(1.0);
        assert!(begin("share-skill", Some(&state), now + 2).is_err());
        // Its day turned over: the reading is yesterday's, so it goes.
        assert_eq!(
            would_refuse("share-skill", Some(&state), now + DAY_MS),
            None
        );
        // Off: the same reading changes nothing.
        relay_share::set_here(None, Some(&cloud));
        assert_eq!(would_refuse("share-skill", Some(&state), now + 3), None);
        drop(begin("share-skill", Some(&state), now + 3).unwrap());
        relay_share::set_here(None, None);
        set_on_here(None);
    }

    /// Off: nothing is handed over, and the journal says why. On: with no
    /// yes from lamp-control it waits; with it the line names the folder's
    /// SHA-256 and grants; a changed script asks again.
    #[test]
    fn a_task_is_handed_over_only_on_with_the_yes_for_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let step = step(&folder, "scripts/main.py").unwrap();
        let grants = vec!["light".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let control_socket = dir.path().join("control.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let agreed = serde_json::json!({"agreed": true});
        let lamp_control = control(
            &control_socket,
            vec![
                serde_json::json!({"agreed": false, "why": "waiting"}),
                agreed.clone(),
                serde_json::json!({"agreed": false, "why": "changed"}),
                agreed.clone(),
            ],
        );
        let never = |_: &Path, _: &str| -> Result<String, crate::service_write::Unrun> {
            panic!("handed over")
        };
        let unasked = || -> String { panic!("asked aloud") };
        let spoken = || SPOKEN.to_owned();
        set_on_here(Some(false));
        assert_eq!(
            hand(
                "photo-booth",
                &step,
                &folder,
                &grants,
                place,
                1,
                never,
                unasked
            ),
            OFF
        );
        set_on_here(Some(true));
        assert!(
            hand(
                "photo-booth",
                &step,
                &folder,
                &grants,
                place,
                1,
                never,
                spoken
            )
            .starts_with(WAITING)
        );
        let sha256 = folder_sha256(&folder).unwrap();
        let mut sent = None;
        let said = hand(
            "photo-booth",
            &step,
            &folder,
            &grants,
            place,
            1,
            |at, line| {
                assert_eq!(at, socket.as_path());
                sent = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":7}")
            },
            unasked,
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 7");
        let line: serde_json::Value = serde_json::from_str(&sent.unwrap()).unwrap();
        assert_eq!(line["op"], "skill_task");
        assert_eq!(line["sha256"], sha256.as_str());
        assert_eq!(line["grants"], serde_json::json!(["light"]));
        assert_eq!(line["run"], "scripts/main.py");
        fs::write(folder.join(SCRIPTS).join("main.py"), "print('changed')\n").unwrap();
        assert!(
            hand(
                "photo-booth",
                &step,
                &folder,
                &grants,
                place,
                2,
                never,
                spoken
            )
            .starts_with(CHANGED)
        );
        // Each run asked lamp-control of the folder as hashed then.
        fs::write(folder.join(SCRIPTS).join("main.py"), "print('hi')\n").unwrap();
        let refused = hand(
            "photo-booth",
            &step,
            &folder,
            &grants,
            place,
            4,
            |_, _| {
                crate::service_write::agent_answered(
                    "{\"ok\":false,\"error\":\"unknown_op\",\"message\":\"no\"}",
                )
            },
            unasked,
        );
        assert!(refused.contains("did not take it: unknown_op"), "{refused}");
        let asked = lamp_control.join().unwrap();
        let check = |at: usize| asked[at][lamp_voice::skill_task_yes::CHECK]["sha256"].clone();
        assert_eq!(check(1), sha256.as_str());
        assert_ne!(check(2), sha256.as_str());
        // lamp-control not there: nothing handed over.
        // lamp-control not there: nothing is asked aloud either.
        assert_eq!(
            hand(
                "photo-booth",
                &step,
                &folder,
                &grants,
                place,
                5,
                never,
                unasked
            ),
            NO_CONTROL
        );
        // No hand-over yet on this lamp: said so.
        let lamp_control = control(&control_socket, vec![agreed]);
        let none = Place {
            state: Some(&state),
            control: &control_socket,
            socket: None,
            asked_aloud: false,
        };
        assert!(
            hand(
                "photo-booth",
                &step,
                &folder,
                &grants,
                none,
                6,
                never,
                unasked
            )
            .contains("#6306")
        );
        lamp_control.join().unwrap();
        set_on_here(None);
    }

    /// A skill the owner's computer pushed is handed over from its own
    /// folder in the developer folder (`skills-dev/<name>`), hashed there
    /// with the lamp's `.pushed.json` left out; a changed script asks
    /// again. No other folder is ever named.
    #[test]
    fn a_pushed_skills_task_is_handed_over_from_its_developer_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (root, dev) = (dir.path().join("skills"), dir.path().join("skills-dev"));
        let state = dir.path().join("state");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        let pushed = folder(&dev);
        let unpushed = folder_sha256(&pushed).unwrap();
        fs::write(pushed.join(crate::PUSHED_FROM), r#"{"computer":"desk"}"#).unwrap();
        assert_eq!(folder_sha256(&pushed).unwrap(), unpushed);
        assert_eq!(
            folder_of(&root, Some(&dev), "photo-booth", true),
            Some(pushed.clone())
        );
        assert_eq!(
            folder_of(&root, Some(&dev), "photo-booth", false),
            Some(root.join("photo-booth"))
        );
        // No developer folder, or a name that leaves either: none.
        assert_eq!(folder_of(&root, None, "photo-booth", true), None);
        for name in ["../photo-booth", "a/b", ".", "..", "", ".hidden", "/etc"] {
            assert_eq!(folder_of(&root, Some(&dev), name, true), None, "{name}");
            assert_eq!(folder_of(&root, Some(&dev), name, false), None, "{name}");
        }
        let step = step(&pushed, "scripts/main.py").unwrap();
        let grants = vec!["light".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let control_socket = dir.path().join("control.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let lamp_control = control(
            &control_socket,
            vec![
                serde_json::json!({"agreed": true}),
                serde_json::json!({"agreed": false, "why": "changed"}),
            ],
        );
        set_on_here(Some(true));
        let mut sent = None;
        let said = hand(
            "pushed-booth",
            &step,
            &pushed,
            &grants,
            place,
            1,
            |_, line| {
                sent = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":3}")
            },
            || -> String { panic!("asked aloud") },
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 3");
        let line: serde_json::Value = serde_json::from_str(&sent.unwrap()).unwrap();
        assert_eq!(line["folder"], pushed.to_string_lossy().as_ref());
        assert_eq!(line["sha256"], unpushed.as_str());
        fs::write(pushed.join(SCRIPTS).join("main.py"), "print('changed')\n").unwrap();
        let never = |_: &Path, _: &str| -> Result<String, crate::service_write::Unrun> {
            panic!("handed over")
        };
        let changed = hand(
            "pushed-booth",
            &step,
            &pushed,
            &grants,
            place,
            2,
            never,
            || SPOKEN.to_owned(),
        );
        assert!(changed.starts_with(CHANGED), "{changed}");
        let asked = lamp_control.join().unwrap();
        let check = |at: usize| asked[at][lamp_voice::skill_task_yes::CHECK]["sha256"].clone();
        assert_eq!(check(0), unpushed.as_str());
        assert_ne!(check(1), unpushed.as_str());
        set_on_here(None);
    }

    /// #6071's V2: a `do.task` with no yes is not refused silently. Its
    /// trigger fired, the lamp asks for the yes itself (the voice's say
    /// service, `task_yes`), once a folder's SHA-256: the next trigger of the
    /// same folder asks nothing, and a changed folder asks again.
    /// #8414: a run the person asked for aloud asks its yes as the lamp's
    /// next line (the urgent quiet, 1 s); a trigger's or a schedule's at the
    /// usual priority, after the 15 s quiet.
    #[test]
    fn a_yes_for_a_run_asked_aloud_is_asked_at_once_and_a_triggers_waits() {
        assert_eq!(yes_ask_priority(true), lamp_voice::say::URGENT_FROM);
        assert_eq!(yes_ask_priority(false), lamp_voice::say::NORMAL_PRIORITY);
        assert!(yes_ask_priority(true) <= crate::MOST_SAY_PRIORITY);
        // The line the run sends: its own voice mark taken, once.
        asked_by_voice("yes-at-once", 1_000);
        let (asked_at, ask) = take_yes_ask("yes-at-once");
        assert_eq!(asked_at, Some(1_000));
        assert_eq!(ask["task_yes"], true);
        assert_eq!(ask["priority"], lamp_voice::say::URGENT_FROM);
        assert_eq!(ask["expires_in_ms"], ASK_EXPIRES_MS);
        let (asked_at, ask) = take_yes_ask("yes-at-once");
        assert_eq!(asked_at, None);
        assert_eq!(ask["priority"], lamp_voice::say::NORMAL_PRIORITY);
    }

    /// #8475: with `LAMP_TASK_NO_YES` on, a task with no yes is handed over
    /// at once, its folder's SHA-256 and grants in the line, and nothing is
    /// asked, of lamp-control (none is even there) or aloud; off, the same
    /// run is held to lamp-control's word as before: none there, nothing is
    /// handed over or asked. Fails on the old `hand`, whose
    /// `.then(|| yes_refuses(place.control, ...))` answered [`NO_CONTROL`].
    #[test]
    fn with_task_no_yes_a_task_is_handed_over_with_no_yes_asked() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let step = step(&folder, "scripts/main.py").unwrap();
        let grants = vec!["camera".to_owned()];
        let socket = dir.path().join("tasks.sock");
        let no_control = dir.path().join("no-control.sock");
        let place = Place {
            state: Some(&state),
            control: &no_control,
            socket: Some(&socket),
            asked_aloud: false,
        };
        let never = |_: &Path, _: &str| -> Result<String, crate::service_write::Unrun> {
            panic!("handed over")
        };
        set_on_here(Some(true));
        crate::set_task_no_yes_here(Some(true));
        let mut sent = None;
        let said = hand(
            "no-yes-booth",
            &step,
            &folder,
            &grants,
            place,
            1_000,
            |_, line| {
                sent = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":7}")
            },
            || panic!("asked aloud"),
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 7");
        let line: serde_json::Value = serde_json::from_str(&sent.unwrap()).unwrap();
        assert_eq!(line["sha256"], folder_sha256(&folder).unwrap().as_str());
        assert_eq!(line["grants"], serde_json::json!(["camera"]));
        assert!(read_asks(&state).unwrap().is_empty());
        // A run nobody named just now (a trigger's, a schedule's, another
        // asker's call): handed over on its declared grants all the same,
        // its line with no mark, so each of its writes keeps its yes (the
        // first builder's P1 on #8550). The voice's named call's run: its
        // line says so. Fails on the old `hand`, whose line never did.
        assert!(line.get(ASKED_ALOUD).is_none(), "{line}");
        let mut named = None;
        let said = hand(
            "no-yes-booth",
            &step,
            &folder,
            &grants,
            Place {
                asked_aloud: true,
                ..place
            },
            1_500,
            |_, line| {
                named = Some(line.to_owned());
                crate::service_write::agent_answered("{\"ok\":true,\"id\":8}")
            },
            || panic!("asked aloud"),
        );
        assert_eq!(said, "do.task: handed to lamp-tasks: its run ended, task 8");
        let named: serde_json::Value = serde_json::from_str(&named.unwrap()).unwrap();
        assert_eq!(named[ASKED_ALOUD], true, "{named}");
        assert_eq!(named["grants"], line["grants"]);
        // The mark is taken once: a later run of the skill is not the ask's.
        named_ask("no-yes-booth");
        assert!(take_named_ask("no-yes-booth"));
        assert!(!take_named_ask("no-yes-booth"));
        // Off: as before.
        crate::set_task_no_yes_here(Some(false));
        assert_eq!(
            hand(
                "no-yes-booth",
                &step,
                &folder,
                &grants,
                place,
                2_000,
                never,
                || panic!("asked aloud")
            ),
            NO_CONTROL
        );
        crate::set_task_no_yes_here(None);
        set_on_here(None);
    }

    #[test]
    fn a_task_with_no_yes_asks_for_it_aloud_once_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let folder = folder(dir.path());
        let step = step(&folder, "scripts/main.py").unwrap();
        let grants = vec!["camera".to_owned()];
        let control_socket = dir.path().join("control.sock");
        let tasks = dir.path().join("tasks.sock");
        let place = Place {
            state: Some(&state),
            control: &control_socket,
            socket: Some(&tasks),
            asked_aloud: false,
        };
        let waiting = serde_json::json!({"agreed": false, "why": "waiting"});
        let changed = serde_json::json!({"agreed": false, "why": "changed"});
        let lamp_control = control(&control_socket, vec![waiting.clone(), waiting, changed]);
        let never = |_: &Path, _: &str| -> Result<String, crate::service_write::Unrun> {
            panic!("handed over")
        };
        set_on_here(Some(true));
        let mut asked = 0;
        let said = hand(
            "asking-booth",
            &step,
            &folder,
            &grants,
            place,
            1_000,
            never,
            || {
                asked += 1;
                SPOKEN.to_owned()
            },
        );
        assert_eq!(asked, 1, "the yes is asked aloud: {said}");
        assert_eq!(said, format!("{WAITING}; asked aloud: {SPOKEN}"));
        // The task's words are never the journal's.
        assert!(!said.contains("Take a photo"), "{said}");
        // Its next trigger, the same folder: nothing is said again.
        let again = hand(
            "asking-booth",
            &step,
            &folder,
            &grants,
            place,
            60_000,
            never,
            || panic!("asked twice"),
        );
        assert!(again.contains("asked aloud already today"), "{again}");
        // Its script changed: another SHA-256, asked again.
        fs::write(folder.join(SCRIPTS).join("main.py"), "print('new')\n").unwrap();
        let mut asked = 0;
        let changed = hand(
            "asking-booth",
            &step,
            &folder,
            &grants,
            place,
            120_000,
            never,
            || {
                asked += 1;
                SPOKEN.to_owned()
            },
        );
        assert_eq!(asked, 1, "{changed}");
        assert!(changed.starts_with(CHANGED), "{changed}");
        lamp_control.join().unwrap();
        let asks = read_asks(&state).unwrap();
        assert_eq!(asks.len(), 2);
        assert_ne!(asks[0].sha256, asks[1].sha256);
        set_on_here(None);
    }

    /// The bounds: one SHA-256 said at most once a day, at most
    /// [`ASKS_ALL`] said across every skill in 24 hours; an ask the voice
    /// did not say (not said whole there, the lamp's quiet hours) is kept
    /// for a later trigger, tried again after [`ASK_RETRY_MS`]; a ledger
    /// that can't be read asks nothing, and one with an ask after now
    /// counts it as made now.
    #[test]
    fn asks_aloud_are_capped_and_one_not_said_is_kept_for_later() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let sha = |n: u8| format!("{n:02x}").repeat(32);
        let refused = || "say: refused (its read-back can't be said whole here)".to_owned();
        // Not said: kept as tried, not counted toward the cap.
        let first = ask_yes("booth", &sha(1), state, 1_000, refused);
        assert!(first.contains("refused"), "{first}");
        let soon = ask_yes("booth", &sha(1), state, 2_000, || panic!("asked"));
        assert!(soon.contains("kept for a later trigger"), "{soon}");
        let mut asked = false;
        let later = ask_yes("booth", &sha(1), state, 1_000 + ASK_RETRY_MS, || {
            asked = true;
            SPOKEN.to_owned()
        });
        assert!(asked, "{later}");
        // A day on, the same folder may be asked again.
        let day = 1_000 + ASK_RETRY_MS + ASK_AGAIN_MS;
        assert!(ask_refuses(&read_asks(state).unwrap(), "booth", &sha(1), day).is_none());
        // Across skills: at most three said in 24 hours.
        let at = 1_000 + ASK_RETRY_MS;
        for n in 2..=ASKS_ALL as u8 {
            let said = ask_yes(&format!("skill-{n}"), &sha(n), state, at + n as u64, || {
                SPOKEN.to_owned()
            });
            assert_eq!(said, format!("asked aloud: {SPOKEN}"));
        }
        let capped = ask_yes("another", &sha(9), state, at + 50, || panic!("asked"));
        assert!(capped.contains("3 asks in 24 hours"), "{capped}");
        // Set back: the asks after now count as made now, so the cap holds
        // and nothing is blocked past it. Unreadable: nothing asked.
        let back = ask_yes("another", &sha(9), state, 10, || panic!("asked"));
        assert!(back.contains("3 asks in 24 hours"), "{back}");
        fs::write(state.join(ASKS_FILE), "not json").unwrap();
        let unread = ask_yes("another", &sha(9), state, at + 60, || panic!("asked"));
        assert!(unread.contains("can't be read"), "{unread}");
    }

    /// Tries not said, every [`ASK_RETRY_MS`] across many skills, never
    /// fill the ledger: each skill keeps its latest try, the
    /// ledger stays within [`ASKS_KEPT`] and its read cap, and asks are
    /// still made.
    #[test]
    fn tries_not_said_never_fill_the_ledger_nor_block_asks() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let sha = |n: usize| format!("{n:064x}");
        let refused = || "say: refused (the lamp's quiet hours: kept for later)".to_owned();
        let mut now = 1_000;
        // Two hours of tries: unpruned, over 1,000 asks, past the read cap.
        for _ in 0..12 {
            for n in 0..(ASKS_KEPT + 20) {
                let tried = ask_yes(&format!("skill-{n:03}"), &sha(n), state, now, refused);
                assert!(tried.contains("refused"), "{tried}");
            }
            now += ASK_RETRY_MS;
        }
        let asks = read_asks(state).unwrap();
        assert!(asks.len() <= ASKS_KEPT, "{}", asks.len());
        let names: BTreeSet<&str> = asks.iter().map(|asked| asked.skill.as_str()).collect();
        assert_eq!(names.len(), asks.len(), "one try a skill");
        assert!(fs::metadata(state.join(ASKS_FILE)).unwrap().len() < 64 * 1024);
        let mut asked = false;
        let said = ask_yes("skill-000", &sha(0), state, now, || {
            asked = true;
            SPOKEN.to_owned()
        });
        assert!(asked, "{said}");
        // Every try dated after now (the clock set back) is dated now: it
        // blocks only its own skill's retry, never every ask.
        let back = now - 6 * ASK_RETRY_MS;
        let other = ask_yes("fresh", &sha(999), state, back, || SPOKEN.to_owned());
        assert_eq!(other, format!("asked aloud: {SPOKEN}"));
    }

    /// A made skill run now by its owner (lamp-9adf, 15 Nov) is held to
    /// its own day's bound as a trigger's run is: its [`PER_SKILL`] runs
    /// in 24 hours spent, it is refused in words that say so, and another skill
    /// still runs; nothing is written by the check.
    #[test]
    fn a_run_now_past_its_own_days_runs_is_refused_plainly() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        set_on_here(Some(true));
        let runs: Vec<(String, u64)> = (0..PER_SKILL)
            .map(|at| ("unread-mail".to_owned(), at as u64))
            .collect();
        fs::write(state.join(RUNS_FILE), serde_json::to_vec(&runs).unwrap()).unwrap();
        let before = fs::read(state.join(RUNS_FILE)).unwrap();
        let spent = would_refuse("unread-mail", Some(state), 100).unwrap();
        assert_eq!(
            spent.strip_prefix(NOT_HANDED),
            Some(format!("its {PER_SKILL} runs in 24 hours are spent").as_str())
        );
        assert_eq!(would_refuse("evening-dim", Some(state), 100), None);
        assert_eq!(fs::read(state.join(RUNS_FILE)).unwrap(), before);
        set_on_here(None);
    }
}
