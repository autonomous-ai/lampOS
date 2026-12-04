//! OpenClaw's own settings on the lamp (#6226), as [`crate::hermes_config`]
//! does for Hermes: `openclaw.json` under `OPENCLAW_STATE_DIR`, merged so
//! OpenClaw asks the lamp's DeepSeek through lamp-cloud's loopback
//! forwarder (`lamp_cloud::hermes_llm`, the same one and the same token as
//! Hermes'), never the relay with the lamp's key.
//!
//! What is set, and nothing else:
//! - `models.mode` = `merge`, and `models.providers.lampos`: the forwarder
//!   at `http://127.0.0.1:<port>/v1/deepseek`, OpenAI-compatible chat
//!   (`api: openai-completions`), its key `${LAMP_HERMES_TOKEN}`, which
//!   OpenClaw reads from its environment (the wrapper lamp-update installs
//!   exports it, as Hermes' does), and a loopback address allowed
//!   (`request.allowPrivateNetwork`); its one model the forwarder's
//!   [`MODEL`];
//! - `agents.defaults.model.primary` = `lampos/<model>`;
//! - `agents.defaults.workspace`: the lamp's own work folder
//!   (`runtime::LAMP_PROJECT`), where OpenClaw reads its `AGENTS.md`, the
//!   lamp's guidance, and its tools run, as Hermes works in it;
//! - with [`V1_TOOLS_SWITCH`] on (the product's, #7245): V1's tool grants,
//!   mirrored from the platform's `runtimes/openclaw/service_setup.go`
//!   (lines 136 and 237-250, the design source): `tools.profile` =
//!   `full`; `tools.exec` = `{host: gateway, mode: full}` (V1's
//!   `security: full, ask: off`, written as the one `mode` that means
//!   exactly that in OpenClaw 2026.11.2, `resolveExecPolicyForMode`; see
//!   below for why never `security`/`ask`); `tools.elevated.enabled` =
//!   `true` with `allowFrom.`[`ELEVATED_CHANNEL`] = `["*"]` (V1 keys it by
//!   its messaging channel; a Harness turn comes in on OpenClaw's own
//!   `webchat`), the other channels kept; `agents.defaults.elevatedDefault`
//!   = `full`; `agents.defaults.sandbox.mode` = `off`; and
//!   [`NO_ASK_TOOLS`] in `tools.deny` (#7906), the tools that stop a turn
//!   on a question in the pane (`ask_user`'s choice, `secrets`' masked
//!   prompt, `suggest_task`'s offer), and [`NO_SELF_EDIT_TOOLS`]
//!   (`skill_workshop`, #8108: the agent never writes or patches skills of
//!   its own, so the lamp's skills and make guide are the only ones it
//!   follows), a person's own denies kept. So the
//!   lamp's OpenClaw runs a command headless as V1's did, with no ask
//!   nobody can answer, and no tool it may call waits for a person; its
//!   namespace (`openclaw-ns`) still bounds what it sees;
//! - with it off: `tools.exec.mode` = [`EXEC_MODE`], OpenClaw asking
//!   before a command not allowed already (Hermes' `approvals.mode:
//!   manual`), and V1's values above taken out where they are V1's, so the
//!   file is today's again;
//! - either way `security` and `ask` are never written and always taken
//!   out of `tools.exec`: OpenClaw refuses `mode` beside either (exit 78,
//!   the gateway down), and today's stable lamp-tasks, the rollback
//!   target, inserts `mode = "ask"` into the exec object and removes
//!   nothing else (#7245, Twelve's P1 on #7737). A file with `mode` alone
//!   stays one OpenClaw takes after that writer. (The intermediate V1-tools
//!   build that wrote `security`/`ask` and kept `mode` was never stable; a
//!   rollback to it breaks this shape and every other that keeps V1's
//!   policy, so the stable target wins.);
//! - with [`SKILLS_SWITCH`] on, [`SKILLS_DIR`] in `skills.load.extraDirs`:
//!   OpenClaw reads the lamp's own skills where they are, read-only, never
//!   copied into its state; the dirs a person added there are kept;
//! - `plugins.allow` = [`PLUGINS_ALLOW`] when there is no `allow` list
//!   yet; a list already set (a lamp's from before web search, or a
//!   person's) gets the [`WEB_PLUGINS`] it lacks added, and an empty one
//!   (no limit) is kept; no `deny` is added; with `search`, `searxng` is
//!   added too, and without it taken out unless `plugins.entries.searxng`
//!   still holds a person's own settings;
//! - with `search` (lamp-cloud's search token there,
//!   `lamp_update::openclaw_install::SEARCH_TOKEN`), `web_search` through
//!   lamp-cloud's SearXNG-shaped route: `tools.web.search.provider` =
//!   `searxng`, `plugins.entries.searxng.config.webSearch.baseUrl` =
//!   [`search_base_url`] (the token as `${LAMP_SEARCH_TOKEN}`, which
//!   OpenClaw's wrapper exports, never in this file) and the plugin's
//!   installed folder in `plugins.load.paths`; without it, those values of
//!   ours are taken out and OpenClaw leaves `web_search` out, as before.
//!
//! Every other key is kept as it was, the `gateway` block lamp-update
//! writes above all. The file is read as JSON, the form lamp-update and
//! OpenClaw write; one that isn't (JSON5 comments, trailing commas), or a
//! key of ours that holds something else than what is set, is refused and
//! left as it is, never rewritten. A file already right is not written.
//!
//! A new text is checked by OpenClaw itself before it is renamed into
//! place (#7108; on 15 Nov a merge OpenClaw 2026.11.2 refused took
//! lamp-52e6's gateway down, 78/CONFIG): [`validate`] runs `config
//! validate --json` on the new file beside `openclaw.json`, never the live
//! one, through lamp-update's wrapper ([`VALIDATOR`]) into the running
//! gateway, or with no gateway running in OpenClaw's own namespace, as
//! lamp-update and lamp-setup check theirs (#8060). Refused, the file
//! is left byte for byte and [`write`] fails with OpenClaw's words. With
//! no wrapper there (OpenClaw not installed) the text is written as
//! before.
//!
//! [`write`] must run as OpenClaw's own user (`lampos`), so the file it
//! writes is OpenClaw's and no one else's; never through a link.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

pub use crate::hermes_config::{MODEL, Refused, SKILLS_DIR, TOKEN_ENV};
use crate::hermes_config::{read_or_empty, replace_checked};

/// OpenClaw's wrapper lamp-update installs
/// (`lamp_update::openclaw_install::WRAPPER`), the one way OpenClaw runs
/// on the lamp; [`validate`] runs its own config check through it.
pub const VALIDATOR: &str = "/usr/local/bin/openclaw";
/// The longest OpenClaw's config check runs before it is killed, not a
/// refusal but tried again as a killed check is
/// (`lamp_checked_replace::VALIDATE_WITHIN`, #8225).
pub use lamp_checked_replace::VALIDATE_WITHIN;

/// How OpenClaw's own check of a new text runs (#8060): through
/// `wrapper`, joined to the running gateway's namespaces, while
/// `main_pid` prints the gateway's unit's `MainPID`; else, with no
/// gateway and so no lock to clash with, `own(file)` in OpenClaw's
/// namespace of its own. With no `wrapper` there (OpenClaw not
/// installed) nothing checks it.
pub struct Check {
    /// OpenClaw's wrapper ([`VALIDATOR`] on the lamp).
    pub wrapper: PathBuf,
    /// What prints the gateway's unit's `MainPID`.
    pub main_pid: Vec<String>,
    /// The check of `file` in OpenClaw's namespace of its own.
    pub own: OwnCheck,
}

/// [`Check::own`]: the command that checks a file in OpenClaw's namespace
/// of its own.
pub type OwnCheck = Box<dyn Fn(&str) -> Vec<String>>;

impl Check {
    /// The lamp's: lamp-update's wrapper, its gateway's unit's `MainPID`
    /// and its own-namespace check as lamp-update's `gateway` block and
    /// lamp-setup's reset run it
    /// (`lamp_update::openclaw_install::own_namespace_validate_argv`),
    /// with lamp-tasks' own ids (`lampos`, OpenClaw's).
    pub fn lamp() -> Self {
        let uid = rustix::process::getuid().as_raw().to_string();
        let gid = rustix::process::getgid().as_raw().to_string();
        Check {
            wrapper: VALIDATOR.into(),
            main_pid: lamp_update::openclaw_install::main_pid_argv(),
            own: Box::new(move |file: &str| {
                lamp_update::openclaw_install::own_namespace_validate_argv(&uid, &gid, file)
            }),
        }
    }
}

/// OpenClaw's settings file, in its state folder.
pub const CONFIG_FILE: &str = "openclaw.json";
/// The provider's id in `models.providers`.
pub const PROVIDER: &str = "lampos";
/// The model's context window told to OpenClaw. The forwarder does not say
/// it; DeepSeek's chat models take at least this much.
pub const CONTEXT_WINDOW: u64 = 128_000;
/// The most tokens one answer asks for: DeepSeek chat's default ceiling.
pub const MAX_TOKENS: u64 = 8_192;
/// OpenClaw's exec mode that asks before a command not allowed already.
pub const EXEC_MODE: &str = "ask";
/// OpenClaw's exec mode for V1's `security: full, ask: off`: exactly that
/// policy (`resolveExecPolicyForMode("full")`, OpenClaw 2026.11.2).
pub const EXEC_MODE_V1: &str = "full";
/// The plugins OpenClaw loads on the lamp when no `plugins.allow` is set
/// (#6226, measured on lamp-c0a4): with OpenClaw's default 41 of 69
/// bundled plugins on, a turn stalled 92 s and timed out; with only
/// `openai` and `memory-core` the Gateway was ready in 27-50 s and two
/// Harness turns answered in 43-73 s. `openai` serves the lamp's
/// OpenAI-compatible provider, `memory-core` OpenClaw's own memory, and
/// [`WEB_PLUGINS`] the web; with `search`, `searxng` after them.
pub const PLUGINS_ALLOW: [&str; 3] = ["openai", "memory-core", "web-readability"];
/// The web's plugins, also added to an allow list already set:
/// `web-readability` (bundled) extracts a fetched page's main text for
/// `web_fetch`, as on V1 (no allow list there), with or without search.
/// `searxng` (installed beside OpenClaw), `web_search`'s provider, is
/// added only with `search`: allowed while not loaded, OpenClaw 2026.11.2's
/// `config validate` warns "plugin not found: searxng (stale config
/// entry ignored)". Both load on use, not at the Gateway's start
/// (`activation.onStartup: false`). `browser`, also V1's, is left out: it
/// drives a whole Chromium, heavy on the lamp's memory and start, and
/// `web_fetch` with `web_search` cover reading the web.
pub const WEB_PLUGINS: [&str; 1] = ["web-readability"];
/// The SearXNG plugin's id, its `plugins.entries` key and the provider's.
const SEARXNG: &str = "searxng";
/// lampOS's own plugin, loaded with `search` only (in `plugins.load.paths`
/// and `plugins.allow`, taken out without it): its `before_tool_call` hook
/// blocks an `exec` command that reaches a search engine, a news site or a
/// feed, with a reason that sends the model to `web_search` and
/// `web_fetch`. On lamp-ee17 (29 Nov) OpenClaw answered a news question
/// with about 30 `exec` steps (curl of a news feed, a Python scraper) and
/// no `web_search` call while `web_search` worked. OpenClaw 2026.11.2 has
/// no `exec` command deny list in its config (its allow lists name
/// binaries, and V1's `mode: full` is kept), no network switch for a
/// gateway-hosted `exec`, and no tool description override: a plugin hook
/// is its one way to block such a call.
pub const WEB_POLICY: &str = "lamp-web-policy";
/// [`WEB_POLICY`]'s folder on the lamp, under OpenClaw's state folder,
/// where [`write_web_policy`] puts its files.
pub const WEB_POLICY_DIR: &str = "/var/lib/lampos-openclaw/state/lamp-web-policy";
/// [`WEB_POLICY`]'s files, as [`write_web_policy`] writes them.
pub const WEB_POLICY_FILES: [(&str, &str); 3] = [
    (
        "package.json",
        "{\"name\":\"lamp-web-policy\",\"version\":\"1.0.0\",\"private\":true,\"type\":\"module\",\"openclaw\":{\"extensions\":[\"./index.js\"]}}\n",
    ),
    (
        "openclaw.plugin.json",
        "{\"id\":\"lamp-web-policy\",\"name\":\"Lamp web policy\",\"activation\":{\"onStartup\":true},\"configSchema\":{\"type\":\"object\",\"additionalProperties\":false}}\n",
    ),
    ("index.js", include_str!("openclaw_web_policy.js")),
];

/// [`WEB_POLICY_FILES`] in `dir`, made 0700 when not there, each written
/// only when it differs and never through a link; `true` when one was.
pub fn write_web_policy(dir: &Path) -> io::Result<bool> {
    use std::os::unix::fs::DirBuilderExt;
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.is_dir() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the web policy's folder is not a folder",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        Err(error) => return Err(error),
    }
    let mut written = false;
    for (name, text) in WEB_POLICY_FILES {
        let path = dir.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_file()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the web policy's {name} is not a plain file"),
            ));
        }
        if read_or_empty(&path)? != text {
            crate::hermes_config::replace(&path, text)?;
            written = true;
        }
    }
    Ok(written)
}
/// The switch for the lamp's skills in OpenClaw, as `LAMP_HERMES_SKILLS`
/// for Hermes: on unless `off` ([`skills_on`]).
pub const SKILLS_SWITCH: &str = "LAMP_OPENCLAW_SKILLS";
/// The kill switch for V1's tool grants (#7245): on unless `off`
/// ([`v1_tools_on`]), on in the product's lamp-tasks unit.
pub const V1_TOOLS_SWITCH: &str = "LAMP_OPENCLAW_V1_TOOLS";
/// The channel `tools.elevated.allowFrom` names with V1's tools on:
/// OpenClaw's own internal channel (its `INTERNAL_MESSAGE_CHANNEL`), the
/// one a Harness turn on the gateway comes in on.
pub const ELEVATED_CHANNEL: &str = "webchat";
/// The tools denied with V1's tools on (#7906): each one, when the model
/// calls it, shows a prompt in the OpenClaw pane and waits for a person
/// (OpenClaw 2026.11.2 docs: `tools/ask-user.md`, up to 900 s by default;
/// `tools/secrets.md`, "to remove it, deny it like any other tool";
/// `suggest_task`, "a Gateway-backed TUI shows an equivalent interactive
/// prompt", `gateway/config-tools/tool-policy.md`). Harness then reads the
/// pane as `needs-input`, and the task ends with its kept conversation
/// deleted. Denying them only takes tools away; without `ask_user` the
/// agent goes on with its best judgment, as after OpenClaw's `no_answer`.
pub const NO_ASK_TOOLS: [&str; 3] = ["ask_user", "secrets", "suggest_task"];

/// The tools denied to the lamp's OpenClaw with V1's tools on, beside
/// [`NO_ASK_TOOLS`] (#8108; off, the file is today's again): `skill_workshop`, OpenClaw's own tool that writes and patches
/// the agent's learned skills (`<agentDir>/workshop-skills/`, OpenClaw
/// 2026.11.2 docs: `tools/skill-workshop.md`). On c0a4 it wrote a
/// `lamp-skill-make` skill of its own from the make guide and patched it
/// five times in one afternoon, and a skill run tried to edit it. The
/// lamp's skills and its make guide are the lamp's: the agent follows
/// them and never keeps a changed copy. Denying it also stops the
/// background review that learns skills ("Denying `skill_workshop` ...
/// opts that agent out", `tools/self-learning.md`). Skills it learned
/// before are left where they are.
pub const NO_SELF_EDIT_TOOLS: [&str; 1] = ["skill_workshop"];

/// Whether [`V1_TOOLS_SWITCH`] is on: anything but `off` exactly.
pub fn v1_tools_on(value: Option<&str>) -> bool {
    value != Some("off")
}

/// Whether [`SKILLS_SWITCH`] is on: anything but `off` exactly, the
/// product's default being on.
pub fn skills_on(value: Option<&str>) -> bool {
    value != Some("off")
}

/// The forwarder's base for OpenClaw, on `port`.
pub fn base_url(port: u16) -> String {
    crate::hermes_config::base_url(port)
}

/// lamp-cloud's SearXNG-shaped search route on `port`, the token by
/// reference (the plugin appends `/search?q=…&format=json`).
pub fn search_base_url(port: u16) -> String {
    format!(
        "http://127.0.0.1:{port}/v1/search/${{{}}}",
        lamp_update::openclaw_install::SEARCH_TOKEN_ENV
    )
}

/// The provider block, ours whole.
fn provider(port: u16) -> Value {
    json!({
        "baseUrl": base_url(port),
        "apiKey": format!("${{{TOKEN_ENV}}}"),
        "api": "openai-completions",
        "request": {"allowPrivateNetwork": true},
        "models": [{
            "id": MODEL,
            "name": MODEL,
            "contextWindow": CONTEXT_WINDOW,
            "maxTokens": MAX_TOKENS,
        }],
    })
}

/// The object at `key` in `map`, made when missing or `null`; refused
/// when it holds anything else.
fn object<'a>(
    map: &'a mut Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<&'a mut Map<String, Value>, Refused> {
    let value = map.entry(key).or_insert(Value::Null);
    if value.is_null() {
        *value = Value::Object(Map::new());
    }
    value
        .as_object_mut()
        .ok_or_else(|| Refused(format!("`{path}` is not an object")))
}

fn same_path(left: &str, right: &str) -> bool {
    left.trim_end_matches('/') == right.trim_end_matches('/')
}

/// `key` taken out of `map` when it holds `value`, V1's.
fn take(map: &mut Map<String, Value>, key: &str, value: &Value) {
    if map.get(key) == Some(value) {
        map.remove(key);
    }
}

/// `key` taken out of `map` when it is an empty object.
fn take_empty(map: &mut Map<String, Value>, key: &str) {
    if map
        .get(key)
        .and_then(Value::as_object)
        .is_some_and(Map::is_empty)
    {
        map.remove(key);
    }
}

/// V1's tool grants (`runtimes/openclaw/service_setup.go`, lines 136 and
/// 237-250) in `root`, or with `on` false taken out where they are V1's,
/// with `tools.exec.mode` = [`EXEC_MODE`] as before #7245; `security` and
/// `ask` never written, always taken out.
fn v1_tools(root: &mut Map<String, Value>, on: bool) -> Result<(), Refused> {
    let defaults = object(
        object(root, "agents", "agents")?,
        "defaults",
        "agents.defaults",
    )?;
    if on {
        defaults.insert("elevatedDefault".into(), json!("full"));
        object(defaults, "sandbox", "agents.defaults.sandbox")?.insert("mode".into(), json!("off"));
    } else {
        take(defaults, "elevatedDefault", &json!("full"));
        if let Some(sandbox) = defaults.get_mut("sandbox").and_then(Value::as_object_mut) {
            take(sandbox, "mode", &json!("off"));
        }
        take_empty(defaults, "sandbox");
    }
    let tools = object(root, "tools", "tools")?;
    if on {
        tools.insert("profile".into(), json!("full"));
        let exec = object(tools, "exec", "tools.exec")?;
        // V1's `security: full, ask: off` as its one `mode`: OpenClaw
        // refuses `mode` beside `security` or `ask`, and the stable
        // rollback target inserts `mode` without removing them.
        exec.remove("security");
        exec.remove("ask");
        exec.insert("host".into(), json!("gateway"));
        exec.insert("mode".into(), json!(EXEC_MODE_V1));
        let elevated = object(tools, "elevated", "tools.elevated")?;
        elevated.insert("enabled".into(), json!(true));
        object(elevated, "allowFrom", "tools.elevated.allowFrom")?
            .insert(ELEVATED_CHANNEL.into(), json!(["*"]));
        deny_each(tools, &NO_ASK_TOOLS)?;
        deny_each(tools, &NO_SELF_EDIT_TOOLS)?;
    } else {
        take(tools, "profile", &json!("full"));
        let exec = object(tools, "exec", "tools.exec")?;
        take(exec, "host", &json!("gateway"));
        // Left beside `mode`, they would make the file one OpenClaw refuses.
        exec.remove("security");
        exec.remove("ask");
        exec.insert("mode".into(), json!(EXEC_MODE));
        if let Some(elevated) = tools.get_mut("elevated").and_then(Value::as_object_mut) {
            if let Some(from) = elevated.get_mut("allowFrom").and_then(Value::as_object_mut) {
                take(from, ELEVATED_CHANNEL, &json!(["*"]));
            }
            take_empty(elevated, "allowFrom");
            take(elevated, "enabled", &json!(true));
        }
        take_empty(tools, "elevated");
        if tools.get("deny").is_some_and(|deny| !deny.is_null()) {
            let deny = deny_list(tools)?;
            deny.retain(|name| {
                !NO_ASK_TOOLS
                    .iter()
                    .chain(&NO_SELF_EDIT_TOOLS)
                    .any(|tool| name == tool)
            });
            if deny.is_empty() {
                tools.remove("deny");
            }
        }
    }
    Ok(())
}

/// Each of `names` in `tools.deny` once: one there in any case is kept as
/// it is, since OpenClaw matches tool names case-insensitively.
fn deny_each(tools: &mut Map<String, Value>, names: &[&str]) -> Result<(), Refused> {
    let deny = deny_list(tools)?;
    for tool in names {
        if !deny
            .iter()
            .filter_map(Value::as_str)
            .any(|name| name.eq_ignore_ascii_case(tool))
        {
            deny.push(json!(tool));
        }
    }
    Ok(())
}

/// `tools.deny`, made when missing or `null`; refused when it is not a
/// list of tool names.
fn deny_list(tools: &mut Map<String, Value>) -> Result<&mut Vec<Value>, Refused> {
    let deny = tools.entry("deny").or_insert(Value::Null);
    if deny.is_null() {
        *deny = json!([]);
    }
    match deny.as_array_mut() {
        Some(list) if list.iter().all(Value::is_string) => Ok(list),
        _ => Err(Refused("`tools.deny` is not a list of tool names".into())),
    }
}

/// `plugins.allow` ([`PLUGINS_ALLOW`], or the [`WEB_PLUGINS`] an allow
/// list already set lacks, an empty one kept; `searxng` with `search`) and, with `search`,
/// `web_search` through lamp-cloud on `port`; without it, our search
/// values taken out where they are ours, so the file is as before.
fn web(root: &mut Map<String, Value>, port: u16, search: bool) -> Result<(), Refused> {
    let plugins = object(root, "plugins", "plugins")?;
    let allow = plugins.entry("allow").or_insert(Value::Null);
    if allow.is_null() {
        *allow = json!(PLUGINS_ALLOW);
    }
    let allow = allow
        .as_array_mut()
        .ok_or_else(|| Refused("`plugins.allow` is not a list".into()))?;
    if !allow.is_empty() {
        let ours = [SEARXNG, WEB_POLICY];
        for id in WEB_PLUGINS
            .into_iter()
            .chain(ours.into_iter().filter(|_| search))
        {
            if !allow.iter().any(|have| have == id) {
                allow.push(json!(id));
            }
        }
    }

    let dir = json!(lamp_update::openclaw_install::SEARXNG_DIR);
    let url = json!(search_base_url(port));
    let load = object(plugins, "load", "plugins.load")?;
    let paths = load.entry("paths").or_insert(Value::Null);
    if paths.is_null() {
        *paths = json!([]);
    }
    let paths = paths
        .as_array_mut()
        .ok_or_else(|| Refused("`plugins.load.paths` is not a list".into()))?;
    for dir in [dir, json!(WEB_POLICY_DIR)] {
        if search && !paths.contains(&dir) {
            paths.push(dir);
        } else if !search {
            paths.retain(|path| *path != dir);
        }
    }
    if paths.is_empty() {
        load.remove("paths");
    }
    take_empty(plugins, "load");

    let entries = object(plugins, "entries", "plugins.entries")?;
    let entry = object(entries, SEARXNG, "plugins.entries.searxng")?;
    let config = object(entry, "config", "plugins.entries.searxng.config")?;
    let web_search = object(
        config,
        "webSearch",
        "plugins.entries.searxng.config.webSearch",
    )?;
    if search {
        web_search.insert("baseUrl".into(), url);
    } else {
        take(web_search, "baseUrl", &url);
    }
    take_empty(config, "webSearch");
    take_empty(entry, "config");
    take_empty(entries, SEARXNG);
    let theirs = entries.contains_key(SEARXNG);
    take_empty(plugins, "entries");
    // Without search, our `searxng` goes from the allow list, which keeps
    // `web-readability` (added above), so it never becomes the empty "no
    // limit" list; one a person configured the plugin for stays.
    if !search && let Some(allow) = plugins.get_mut("allow").and_then(Value::as_array_mut) {
        allow.retain(|id| id != WEB_POLICY && (theirs || id != SEARXNG));
    }

    let tools = object(root, "tools", "tools")?;
    let tools_web = object(tools, "web", "tools.web")?;
    let tools_search = object(tools_web, "search", "tools.web.search")?;
    if search {
        tools_search.insert("provider".into(), json!(SEARXNG));
    } else {
        take(tools_search, "provider", &json!(SEARXNG));
    }
    take_empty(tools_web, "search");
    take_empty(tools, "web");
    Ok(())
}

/// `openclaw.json`'s text with the lamp's keys merged in, on the
/// forwarder's `port`, with `workspace` the lamp's work folder, the
/// lamp's skills when `skills`, V1's tool grants when `v1` ([`v1_tools`])
/// and `web_search` through lamp-cloud when `search` ([`web`]).
/// The text given back unchanged when nothing changes, so a second merge
/// is idle.
pub fn merge_config(
    text: &str,
    port: u16,
    workspace: &Path,
    skills: bool,
    v1: bool,
    search: bool,
) -> Result<String, Refused> {
    let workspace = workspace
        .to_str()
        .filter(|_| workspace.is_absolute())
        .ok_or_else(|| Refused("the work folder is not a plain absolute path".into()))?;
    let was: Value = if text.trim().is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(text).map_err(|_| Refused("the file is not plain JSON".into()))?
    };
    let mut value = was.clone();
    let root = value
        .as_object_mut()
        .ok_or_else(|| Refused("the file is not an object".into()))?;

    let models = object(root, "models", "models")?;
    models.insert("mode".into(), json!("merge"));
    object(models, "providers", "models.providers")?.insert(PROVIDER.into(), provider(port));

    let agents = object(root, "agents", "agents")?;
    let defaults = object(agents, "defaults", "agents.defaults")?;
    // A model given as one string is OpenClaw's short form for `primary`.
    if defaults.get("model").is_some_and(Value::is_string) {
        defaults.remove("model");
    }
    object(defaults, "model", "agents.defaults.model")?
        .insert("primary".into(), json!(format!("{PROVIDER}/{MODEL}")));
    defaults.insert("workspace".into(), json!(workspace));

    v1_tools(root, v1)?;
    web(root, port, search)?;

    if skills {
        let skills = object(root, "skills", "skills")?;
        let load = object(skills, "load", "skills.load")?;
        let dirs = load.entry("extraDirs").or_insert(Value::Null);
        if dirs.is_null() {
            *dirs = json!([]);
        }
        let dirs = dirs
            .as_array_mut()
            .ok_or_else(|| Refused("`skills.load.extraDirs` is not a list".into()))?;
        if dirs.iter().any(|dir| !dir.is_string()) {
            return Err(Refused(
                "`skills.load.extraDirs` is not a list of paths".into(),
            ));
        }
        if !dirs
            .iter()
            .filter_map(Value::as_str)
            .any(|dir| same_path(dir, SKILLS_DIR))
        {
            dirs.push(json!(SKILLS_DIR));
        }
    }

    if value == was {
        return Ok(text.to_owned());
    }
    let mut out = serde_json::to_string_pretty(&value).expect("a JSON value");
    out.push('\n');
    Ok(out)
}

/// `openclaw.json` under `state_dir` merged ([`merge_config`]); `true`
/// when it was written, `false` when it was right already. Nothing is
/// written when it can't be merged, or when OpenClaw's own check
/// ([`validate`]) refuses it: joined to the running gateway, or with none
/// in OpenClaw's own namespace (#8060). A gateway the check could not join
/// yet, or one that came up under it, is tried again over [`GATEWAY_WAITS`]
/// ([`write_waiting`]), so it can take minutes. Run at every
/// lamp-tasks start, so an existing lamp's file gets V1's tools (or loses
/// them) on its next start or update, its model, workspace and every other
/// key kept; the gateway takes `tools` hot and reads `agents` per turn,
/// with no restart.
pub fn write(
    state_dir: &Path,
    port: u16,
    workspace: &Path,
    skills: bool,
    v1: bool,
    search: bool,
) -> io::Result<bool> {
    write_waiting(
        state_dir,
        port,
        workspace,
        skills,
        v1,
        search,
        &Check::lamp(),
        &GATEWAY_WAITS,
        &mut |line| eprintln!("{line}"),
    )
}

/// [`write`], with OpenClaw's own check run as `check` says.
pub fn write_checked(
    state_dir: &Path,
    port: u16,
    workspace: &Path,
    skills: bool,
    v1: bool,
    search: bool,
    check: &Check,
) -> io::Result<bool> {
    let path = state_dir.join(CONFIG_FILE);
    // Seventh's P2 on #7872: held from the read to the rename, as every
    // writer of this file does, so lamp-update's `gateway` block and this
    // merge never drop each other's.
    fs::create_dir_all(state_dir)?;
    let _held = lamp_checked_replace::hold(state_dir, lamp_checked_replace::LOCK_WITHIN)?;
    // The web policy plugin before a config that loads it, so OpenClaw's
    // check finds it.
    if search {
        write_web_policy(&state_dir.join(WEB_POLICY))?;
    }
    let text = read_or_empty(&path)?;
    let merged = merge_config(&text, port, workspace, skills, v1, search).map_err(|refused| {
        io::Error::other(format!(
            "OpenClaw's {CONFIG_FILE} is not merged: {}",
            refused.0
        ))
    })?;
    if merged == text {
        return Ok(false);
    }
    if check.wrapper.exists() {
        replace_checked(&path, &merged, &mut |file| validate(check, file))?;
    } else {
        eprintln!(
            "[lamp-tasks] OpenClaw's {CONFIG_FILE} written unchecked: no OpenClaw at {}",
            check.wrapper.display()
        );
        replace_checked(&path, &merged, &mut |_| Ok(()))?;
    }
    Ok(true)
}

/// OpenClaw's own check of the config text in `file`: `config validate
/// --json`, pointed at `file` by `OPENCLAW_CONFIG_PATH` (never the live
/// `openclaw.json`). While the gateway's unit has a `MainPID`, through its
/// wrapper, joined to the running gateway's namespaces as the wrapper's
/// every other call is (never `LAMP_OPENCLAW_GATEWAY`: namespaces of its
/// own are refused by OpenClaw 2026.11.2 while its gateway runs,
/// `GatewayLockNamespaceError`, #7268's ROW FAIL on lamp-52e6). With none
/// (`MainPID` 0), in OpenClaw's namespace of its own (`check.own`, #8060),
/// where no gateway holds the lock: so a config OpenClaw refuses, already
/// in place and keeping its gateway down, can still be replaced by one it
/// takes. Either way a refusal writes nothing. With OpenClaw's own environment
/// (`crate::gateway::APPROVALS_ENV`) and nothing else, killed with its
/// process group past [`VALIDATE_WITHIN`]. `Ok` only on status 0; else
/// what OpenClaw said, on one line and short.
pub fn validate(check: &Check, file: &Path) -> Result<(), String> {
    let file = file
        .to_str()
        .ok_or("OpenClaw's config check: the new file's path is not UTF-8")?;
    let mut env = crate::gateway::APPROVALS_ENV.to_vec();
    env.push(("OPENCLAW_CONFIG_PATH", file));
    let argv = if lamp_update::openclaw_install::gateway_is_running(&check.main_pid) {
        [check.wrapper.to_string_lossy().into_owned()]
            .into_iter()
            .chain(["config", "validate", "--json"].map(str::to_owned))
            .collect::<Vec<_>>()
    } else {
        (check.own)(file)
    };
    lamp_checked_replace::validate(&argv, &env, VALIDATE_WITHIN)
}

// Shared with lamp-update's one-shot (#7868), which can't take lamp-tasks.
// `KILLED`: a check ended by a signal, #7268's FINDING, a check racing the
// gateway's own start when both restart together.
pub use lamp_checked_replace::{
    GATEWAY_WAITS, KILLED, NO_GATEWAY, NODE_NOT_READY, check_did_not_finish, gateway_not_there,
};

/// [`write_checked`] tried again after each of `waits` while OpenClaw's
/// gateway is not there to check the text ([`gateway_not_there`]) or the
/// check was killed before it answered, by a signal ([`KILLED`]) or past
/// [`VALIDATE_WITHIN`] ([`check_did_not_finish`], #8225), each wait said in one
/// line with no value of the file; anything else (written, right already,
/// refused for its text) ends it at once, and past the last wait the
/// refusal is returned.
#[allow(clippy::too_many_arguments)]
pub fn write_waiting(
    state_dir: &Path,
    port: u16,
    workspace: &Path,
    skills: bool,
    v1: bool,
    search: bool,
    check: &Check,
    waits: &[Duration],
    say: &mut dyn FnMut(&str),
) -> io::Result<bool> {
    let mut waits = waits.iter();
    loop {
        match write_checked(state_dir, port, workspace, skills, v1, search, check) {
            Err(error)
                if gateway_not_there(&error.to_string())
                    || check_did_not_finish(&error.to_string()) =>
            {
                let Some(wait) = waits.next() else {
                    return Err(error);
                };
                let why = if gateway_not_there(&error.to_string()) {
                    "wait for its gateway to check them"
                } else {
                    "were not checked, OpenClaw's check was killed before it answered"
                };
                say(&format!(
                    "tasks: OpenClaw's settings {why}; tried again in {} s",
                    wait.as_secs()
                ));
                std::thread::sleep(*wait);
            }
            done => return done,
        }
    }
}

/// The lamp's guidance for OpenClaw: the same words as Hermes'
/// ([`crate::hermes_config::guidance_for`]), with OpenClaw's own name and
/// state folder, and its web rules only with `search` (`web_search`
/// there, [`write`]'s `search`).
pub fn guidance(search: bool) -> String {
    crate::hermes_config::guidance_for("OpenClaw", crate::runtime::OPENCLAW_STATE_DIR, search)
}

/// [`guidance`] in `folder`'s `AGENTS.md`, as
/// [`crate::hermes_config::write_guidance`] writes Hermes'.
pub fn write_guidance(folder: &Path, search: bool) -> io::Result<bool> {
    crate::hermes_config::write_guidance_text(folder, &guidance(search))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const WORKSPACE: &str = "/var/lib/lampos-tasks/harnesses/lamp-tasks/lamp";

    /// What lamp-update writes at install: the Gateway block only.
    const INSTALLED: &str = r#"{
  "gateway": {
    "mode": "local",
    "bind": "loopback",
    "port": 18789,
    "auth": {"mode": "token", "token": "kept-gateway-token"}
  }
}
"#;

    /// What lamp-tasks wrote from [`INSTALLED`] before #7245 (bda127adf1).
    const TODAY_INSTALLED: &str = include_str!("openclaw_config_today.json");

    fn merged(text: &str, skills: bool) -> Value {
        serde_json::from_str(
            &merge_config(text, 7741, Path::new(WORKSPACE), skills, true, false).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn the_lamp_provider_is_set_and_the_gateway_is_kept() {
        let value = merged(INSTALLED, true);
        let installed: Value = serde_json::from_str(INSTALLED).unwrap();
        assert_eq!(value["gateway"], installed["gateway"]);
        assert_eq!(value["models"]["mode"], "merge");
        assert_eq!(
            value["models"]["providers"]["lampos"],
            json!({
                "baseUrl": "http://127.0.0.1:7741/v1/deepseek",
                "apiKey": "${LAMP_HERMES_TOKEN}",
                "api": "openai-completions",
                "request": {"allowPrivateNetwork": true},
                "models": [{"id": "deepseek-flash", "name": "deepseek-flash",
                    "contextWindow": 128000, "maxTokens": 8192}],
            })
        );
        assert_eq!(
            value["agents"]["defaults"]["model"]["primary"],
            "lampos/deepseek-flash"
        );
        assert_eq!(value["agents"]["defaults"]["workspace"], WORKSPACE);
        assert_eq!(
            value["tools"],
            json!({
                "profile": "full",
                "exec": {"host": "gateway", "mode": "full"},
                "elevated": {"enabled": true, "allowFrom": {"webchat": ["*"]}},
                "deny": ["ask_user", "secrets", "suggest_task", "skill_workshop"],
            })
        );
        assert_eq!(value["agents"]["defaults"]["elevatedDefault"], "full");
        assert_eq!(
            value["agents"]["defaults"]["sandbox"],
            json!({"mode": "off"})
        );
        assert_eq!(
            value["skills"]["load"]["extraDirs"],
            json!(["/var/lib/lampOS/skills"])
        );
        assert_eq!(
            value["plugins"],
            json!({"allow": ["openai", "memory-core", "web-readability"]})
        );
    }

    /// #6226, lamp-c0a4: a fresh file gets exactly the three plugins; an
    /// allow list already set (a lamp's from before web search, or a
    /// person's) gets `web-readability` added and keeps every id it had,
    /// `searxng` and `lamp-web-policy` too with search on, with no deny
    /// added; an empty one (no limit) is kept; the models and agents merge
    /// is the same either way.
    #[test]
    fn the_plugins_allowed_get_the_webs_and_lose_none() {
        let fresh = merged("", true);
        assert_eq!(
            fresh["plugins"],
            json!({"allow": ["openai", "memory-core", "web-readability"]})
        );
        let before = merged(r#"{"plugins": {"allow": ["openai", "memory-core"]}}"#, true);
        assert_eq!(
            before["plugins"], fresh["plugins"],
            "an existing lamp's list"
        );
        let own: Value = serde_json::from_str(&searched(
            r#"{"plugins": {"allow": ["telegram", "searxng"], "entries": {"x": {"enabled": true}}}}"#,
            true,
        ))
        .unwrap();
        assert_eq!(
            own["plugins"]["allow"],
            json!(["telegram", "searxng", "web-readability", "lamp-web-policy"])
        );
        assert_eq!(own["plugins"]["entries"]["x"], json!({"enabled": true}));
        let empty = merged(r#"{"plugins": {"allow": []}}"#, true);
        assert_eq!(
            empty["plugins"],
            json!({"allow": []}),
            "a person's empty list"
        );
        for value in [&own, &empty] {
            assert_eq!(value["models"], fresh["models"]);
            assert_eq!(value["agents"], fresh["agents"]);
        }
        assert!(
            merge_config(
                "{\"plugins\": []}",
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false
            )
            .is_err()
        );
        assert!(
            merge_config(
                r#"{"plugins": {"allow": "x"}}"#,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false
            )
            .is_err()
        );
    }

    fn searched(text: &str, search: bool) -> String {
        merge_config(text, 7741, Path::new(WORKSPACE), true, true, search).unwrap()
    }

    /// Web search: with lamp-cloud's search token there, `web_search`
    /// through its SearXNG-shaped route, the token only by reference, the
    /// plugin loaded from where `npm ci` put it; a merge again idle.
    #[test]
    fn web_search_goes_through_lamp_cloud_with_the_search_token() {
        for text in ["", INSTALLED, TODAY_INSTALLED] {
            let on = searched(text, true);
            let value: Value = serde_json::from_str(&on).unwrap();
            assert_eq!(
                value["tools"]["web"],
                json!({"search": {"provider": "searxng"}})
            );
            assert_eq!(
                value["plugins"]["entries"],
                json!({"searxng": {"config": {"webSearch": {
                    "baseUrl": "http://127.0.0.1:7741/v1/search/${LAMP_SEARCH_TOKEN}"}}}})
            );
            assert_eq!(
                value["plugins"]["load"],
                json!({"paths": [
                    "/var/lib/lampos-openclaw/npm/node_modules/@openclaw/searxng-plugin",
                    "/var/lib/lampos-openclaw/state/lamp-web-policy"
                ]})
            );
            assert_eq!(
                value["plugins"]["allow"],
                json!([
                    "openai",
                    "memory-core",
                    "web-readability",
                    "searxng",
                    "lamp-web-policy"
                ])
            );
            assert_eq!(searched(&on, true), on, "a second merge is idle");
            // The gateway, the model and V1's tools are as without search.
            let off: Value = serde_json::from_str(&searched(text, false)).unwrap();
            for key in ["gateway", "models", "agents", "skills"] {
                assert_eq!(value[key], off[key], "{key}");
            }
            assert_eq!(value["tools"]["exec"], off["tools"]["exec"]);
        }
    }

    /// With search, lampOS's web policy plugin is written beside the
    /// config, before the config that loads it, once; without search it is
    /// not written, and the config names it nowhere (above: off after on
    /// is off).
    #[test]
    fn with_search_the_web_policy_plugin_is_written_and_loaded() {
        let state = tempfile::tempdir().unwrap();
        let dir = state.path().join(WEB_POLICY);
        // No OpenClaw to check the text (a Mac with OpenClaw installed has
        // one at `VALIDATOR`, which can't run the lamp's check).
        let unchecked = joined(&state.path().join("no-openclaw"));
        let write = |search| {
            write_checked(
                state.path(),
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                search,
                &unchecked,
            )
            .unwrap()
        };
        write(false);
        assert!(!dir.exists(), "search off: no plugin written");
        let off = fs::read_to_string(state.path().join(CONFIG_FILE)).unwrap();
        assert!(!off.contains(WEB_POLICY));
        write(true);
        for (name, text) in WEB_POLICY_FILES {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), text, "{name}");
        }
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(!write_web_policy(&dir).unwrap(), "unchanged");
        fs::write(dir.join("index.js"), "changed\n").unwrap();
        assert!(write_web_policy(&dir).unwrap(), "written over");
        // Never through a link.
        let elsewhere = tempfile::tempdir().unwrap();
        let linked = state.path().join("linked");
        std::os::unix::fs::symlink(elsewhere.path(), &linked).unwrap();
        assert!(write_web_policy(&linked).is_err());
        assert!(fs::read_dir(elsewhere.path()).unwrap().next().is_none());
        // The hook blocks `exec` web lookups and sends the model to
        // `web_search` and `web_fetch`.
        let index = WEB_POLICY_FILES[2].1;
        for words in [
            "api.on(\"before_tool_call\"",
            "event.toolName === \"exec\"",
            "block: true",
            "look things up with web_search, then web_fetch",
        ] {
            assert!(index.contains(words), "{words:?}");
        }
        assert!(WEB_POLICY_FILES[1].1.contains("\"id\":\"lamp-web-policy\""));
    }

    /// The web policy's `webLookup`, run by node over a table: a URL to a
    /// search engine, news site, weather site or feed is blocked; a file,
    /// a module path or a folder that only shares a word with one is not.
    /// Without node on PATH it is skipped on a Mac, never on CI.
    #[test]
    fn web_policy_blocks_only_urls_to_search_and_news_hosts() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let blocked = [
            "curl -s https://www.google.com/search?q=x",
            "wget https://news.ycombinator.com",
            "curl https://weather.com/weather/today/l/Hanoi",
            "curl 'https://html.duckduckgo.com/html/?q=x'",
            "python3 -c \"import requests; requests.get('https://www.bing.com/search?q=a')\"",
            "curl -s https://news.google.com/rss?hl=en",
            "curl -s https://feeds.bbci.co.uk/news/rss.xml",
            "curl -s http://rss.cnn.com/rss/edition.rss",
            "curl https://vnexpress.net/rss/tin-moi-nhat.rss",
            "curl -s 'https://api.coingecko.com/api/v3/simple/price?ids=bitcoin'",
            "curl wttr.in/Hanoi",
            "curl -s https://example.org/search?q=news",
            "curl -s https://example.org/feed",
            "curl -s 'https://example.org/blog?format=rss'",
            "python3 scrape.py https://www.reuters.com/world/",
        ];
        let allowed = [
            "python3 weather.py",
            "python3 cnn.onnx",
            "python3 cnn.py --epochs 3",
            "go get google.golang.org/grpc",
            "cat data/feed.json",
            "ls /feeds",
            "git status",
            "git log --oneline -5",
            "git clone https://github.com/example/weather-app.git",
            "pip install requests beautifulsoup4",
            "pip install google-cloud-storage",
            "echo hello",
        ];
        let Ok(node) = which_node() else {
            // GitHub-hosted runners (pull requests) have node; a runner
            // without it (the Studio's VM) skips rather than fails.
            eprintln!("skipped: no node on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join("index.mjs");
        fs::write(&plugin, WEB_POLICY_FILES[2].1).unwrap();
        // The commands come on stdin as JSON; one `true` or `false` each
        // goes out.
        let script = "const { webLookup } = await import(process.argv[1]);\
            let text = ''; for await (const chunk of process.stdin) text += chunk;\
            console.log(JSON.stringify(JSON.parse(text).map(webLookup)));";
        let commands: Vec<&str> = blocked.iter().chain(&allowed).copied().collect();
        let mut child = Command::new(node)
            .args(["--input-type=module", "-e", script])
            .arg(format!("file://{}", plugin.display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(serde_json::to_string(&commands).unwrap().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "node: {:?}", out.status);
        let got: Vec<bool> = serde_json::from_slice(&out.stdout).unwrap();
        let wrong: Vec<_> = commands
            .iter()
            .zip(&got)
            .enumerate()
            .filter(|(i, (_, lookup))| **lookup != (*i < blocked.len()))
            .map(|(_, (command, lookup))| format!("{command:?} lookup={lookup}"))
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    fn which_node() -> Result<PathBuf, ()> {
        let path = std::env::var_os("PATH").ok_or(())?;
        std::env::split_paths(&path)
            .map(|dir| dir.join("node"))
            .find(|node| node.is_file())
            .ok_or(())
    }

    /// No search token: no search config, as before web search (OpenClaw
    /// leaves `web_search` out), and a file written with it goes back to
    /// that; a person's own load paths, plugin settings and provider stay.
    #[test]
    fn without_the_search_token_there_is_no_search_config() {
        for text in ["", INSTALLED] {
            let off = searched(text, false);
            let value: Value = serde_json::from_str(&off).unwrap();
            assert_eq!(value["tools"].get("web"), None);
            assert_eq!(
                value["plugins"],
                json!({"allow": ["openai", "memory-core", "web-readability"]})
            );
            assert_eq!(searched(&searched(text, true), false), off);
        }
        // Allowed by an earlier write with search, `searxng` goes with the
        // token; a person who configured the plugin keeps it allowed.
        let before = r#"{"plugins": {"allow": ["openai", "searxng"]}}"#;
        let value: Value = serde_json::from_str(&searched(before, false)).unwrap();
        assert_eq!(
            value["plugins"]["allow"],
            json!(["openai", "web-readability"])
        );
        let configured =
            r#"{"plugins": {"allow": ["searxng"], "entries": {"searxng": {"enabled": true}}}}"#;
        let value: Value = serde_json::from_str(&searched(configured, false)).unwrap();
        assert_eq!(
            value["plugins"]["allow"],
            json!(["searxng", "web-readability"])
        );
        // Search off, `searxng` is never added, a person's settings or not.
        let unlisted =
            r#"{"plugins": {"allow": ["telegram"], "entries": {"searxng": {"enabled": true}}}}"#;
        let value: Value = serde_json::from_str(&searched(unlisted, false)).unwrap();
        assert_eq!(
            value["plugins"]["allow"],
            json!(["telegram", "web-readability"])
        );
        let theirs = r#"{"plugins": {"load": {"paths": ["/opt/mine"]},
            "entries": {"searxng": {"enabled": true, "config": {"webSearch": {"baseUrl": "https://search.example"}}}}},
            "tools": {"web": {"search": {"provider": "brave"}, "fetch": {"enabled": true}}}}"#;
        let theirs_off: Value = serde_json::from_str(&searched(theirs, false)).unwrap();
        assert_eq!(theirs_off["tools"]["web"]["search"]["provider"], "brave");
        assert_eq!(
            theirs_off["plugins"]["entries"]["searxng"]["config"]["webSearch"]["baseUrl"],
            "https://search.example"
        );
        assert_eq!(
            theirs_off["plugins"]["load"],
            json!({"paths": ["/opt/mine"]})
        );
        // Search on writes ours over theirs; off again takes only ours out.
        let value: Value = serde_json::from_str(&searched(&searched(theirs, true), false)).unwrap();
        assert_eq!(value["plugins"]["load"], json!({"paths": ["/opt/mine"]}));
        assert_eq!(
            value["plugins"]["entries"]["searxng"],
            json!({"enabled": true})
        );
        assert_eq!(value["tools"]["web"], json!({"fetch": {"enabled": true}}));
    }

    /// #7245: V1's tool grants (`runtimes/openclaw/service_setup.go`,
    /// lines 136 and 237-250) on an existing lamp's file, the one written
    /// before: today's `exec.mode: ask` becomes V1's `full`, the model,
    /// workspace, gateway and a person's own keys stay.
    #[test]
    fn an_existing_lamps_file_gets_v1s_tools_and_keeps_its_keys() {
        let before =
            merge_config(INSTALLED, 7741, Path::new(WORKSPACE), true, false, false).unwrap();
        let mut old: Value = serde_json::from_str(&before).unwrap();
        old["tools"]["exec"]["askFallback"] = json!("deny");
        old["tools"]["elevated"] = json!({"allowFrom": {"telegram": ["42"]}});
        old["agents"]["defaults"]["sandbox"] = json!({"mode": "all", "scope": "agent"});
        let value = merged(&old.to_string(), true);
        assert_eq!(value["gateway"], old["gateway"]);
        assert_eq!(value["models"], old["models"]);
        assert_eq!(
            value["agents"]["defaults"]["model"],
            old["agents"]["defaults"]["model"]
        );
        assert_eq!(value["agents"]["defaults"]["workspace"], WORKSPACE);
        assert_eq!(
            value["tools"]["exec"],
            json!({"host": "gateway", "mode": "full", "askFallback": "deny"})
        );
        assert_eq!(
            value["tools"]["elevated"],
            json!({"enabled": true, "allowFrom": {"telegram": ["42"], "webchat": ["*"]}})
        );
        assert_eq!(
            value["agents"]["defaults"]["sandbox"],
            json!({"mode": "off", "scope": "agent"})
        );
        assert!(v1_tools_on(None) && v1_tools_on(Some("on")) && v1_tools_on(Some("x")));
        assert!(!v1_tools_on(Some("off")));
    }

    /// #7245's kill switch: off writes today's file byte for byte (the
    /// text before #7245, its `tools` only `exec.mode: ask`), and turns a
    /// file written with V1's tools back into that one.
    #[test]
    fn with_the_v1_tools_switch_off_the_file_is_todays() {
        let off = |text: &str| {
            merge_config(text, 7741, Path::new(WORKSPACE), true, false, false).unwrap()
        };
        assert_eq!(off(INSTALLED), TODAY_INSTALLED);
        let on = merge_config(INSTALLED, 7741, Path::new(WORKSPACE), true, true, false).unwrap();
        assert_ne!(on, TODAY_INSTALLED);
        assert_eq!(off(&on), TODAY_INSTALLED);
        assert_eq!(
            off(""),
            off(&merge_config("", 7741, Path::new(WORKSPACE), true, true, false).unwrap())
        );
    }

    /// OpenClaw 2026.11.2's own check of one exec object
    /// (`addExecPolicyModeConflictIssue`): `mode` beside `security` or
    /// `ask` is refused, and the gateway exits 78.
    fn openclaw_takes(exec: &Value) -> bool {
        exec.get("mode").is_none() || (exec.get("security").is_none() && exec.get("ask").is_none())
    }

    /// Today's stable lamp-tasks' writer of `tools.exec`, the rollback
    /// target (`openclaw_config.rs` on lamp-voice, 14202): it inserts
    /// `mode = "ask"` and removes nothing else.
    fn stable_writer(exec: &mut Map<String, Value>) {
        exec.insert("mode".into(), json!("ask"));
    }

    /// #7245, Twelve's P1 on #7737: a rollback to stable from either
    /// switch's file, or from an older one with `security`/`ask` in it,
    /// leaves a file OpenClaw takes: ours never has `security` or `ask`,
    /// and V1's policy is the one `mode` that means it.
    #[test]
    fn a_rollback_to_stables_writer_leaves_a_file_openclaw_takes() {
        let mut old: Value = serde_json::from_str(INSTALLED).unwrap();
        old["tools"]["exec"] = json!({"host": "gateway", "security": "full", "ask": "off"});
        let old = serde_json::to_string(&old).unwrap();
        for v1 in [true, false] {
            for text in [INSTALLED, "", old.as_str()] {
                let merged =
                    merge_config(text, 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
                let mut value: Value = serde_json::from_str(&merged).unwrap();
                assert!(openclaw_takes(&value["tools"]["exec"]), "{v1}: {merged}");
                let exec = value["tools"]["exec"].as_object_mut().unwrap();
                assert!(
                    !exec.contains_key("security") && !exec.contains_key("ask"),
                    "{v1}"
                );
                stable_writer(exec);
                assert!(openclaw_takes(&value["tools"]["exec"]), "{v1}: rolled back");
            }
        }
        let exec = |v1| {
            let merged = merge_config("", 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
            serde_json::from_str::<Value>(&merged).unwrap()["tools"]["exec"].clone()
        };
        assert_eq!(exec(true), json!({"host": "gateway", "mode": EXEC_MODE_V1}));
        assert_eq!(exec(false), json!({"mode": EXEC_MODE}));
    }

    /// #7906: with V1's tools on, the tools that wait for a person in the
    /// pane are denied, a person's own denies (any case) kept and nothing
    /// doubled; off takes ours out and keeps theirs; a deny that is not a
    /// list of names is refused.
    #[test]
    fn the_tools_that_wait_for_a_person_are_denied_with_v1s_tools() {
        let deny = |text: &str, v1| {
            let merged = merge_config(text, 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
            serde_json::from_str::<Value>(&merged).unwrap()["tools"]
                .get("deny")
                .cloned()
        };
        assert_eq!(
            deny("", true),
            Some(json!([
                "ask_user",
                "secrets",
                "suggest_task",
                "skill_workshop"
            ]))
        );
        assert_eq!(deny("", false), None);
        let own = r#"{"tools": {"deny": ["browser", "ASK_USER"]}}"#;
        assert_eq!(
            deny(own, true),
            Some(json!([
                "browser",
                "ASK_USER",
                "secrets",
                "suggest_task",
                "skill_workshop"
            ]))
        );
        let on = merge_config(own, 7741, Path::new(WORKSPACE), true, true, false).unwrap();
        assert_eq!(deny(&on, false), Some(json!(["browser", "ASK_USER"])));
        let ours = merge_config("", 7741, Path::new(WORKSPACE), true, true, false).unwrap();
        assert_eq!(deny(&ours, false), None, "an empty deny is taken out");
        for text in [
            r#"{"tools": {"deny": "secrets"}}"#,
            r#"{"tools": {"deny": [1]}}"#,
        ] {
            for v1 in [true, false] {
                assert!(
                    merge_config(text, 7741, Path::new(WORKSPACE), true, v1, false).is_err(),
                    "{text} {v1}"
                );
            }
        }
    }

    /// #8108: with V1's tools on (the product's default) the lamp's agent
    /// never writes or patches skills of its own: `skill_workshop` is
    /// denied once, a person's deny of it in any case kept as theirs, a
    /// merge again idle; V1's tools off takes ours out with the others.
    #[test]
    fn the_lamps_agent_cannot_write_or_patch_skills_of_its_own() {
        let merged = |text: &str, skills, v1| {
            let merged = merge_config(text, 7741, Path::new(WORKSPACE), skills, v1, false).unwrap();
            let again =
                merge_config(&merged, 7741, Path::new(WORKSPACE), skills, v1, false).unwrap();
            assert_eq!(again, merged, "a second merge is idle");
            merged
        };
        let denied = |text: &str, name: &str| {
            serde_json::from_str::<Value>(text).unwrap()["tools"]["deny"]
                .as_array()
                .map_or(0, |deny| deny.iter().filter(|tool| *tool == name).count())
        };
        for skills in [true, false] {
            for text in ["", INSTALLED] {
                let on = merged(text, skills, true);
                assert_eq!(denied(&on, "skill_workshop"), 1, "{skills} {on}");
                let off = merged(&on, skills, false);
                assert_eq!(denied(&off, "skill_workshop"), 0, "{skills} {off}");
            }
        }
        let theirs = merged(r#"{"tools": {"deny": ["Skill_Workshop"]}}"#, true, true);
        assert_eq!(denied(&theirs, "skill_workshop"), 0, "{theirs}");
        assert_eq!(denied(&theirs, "Skill_Workshop"), 1, "{theirs}");
    }

    /// `INSTALLED` with its `tools.exec` set to `exec`.
    fn with_exec(exec: Value) -> String {
        let mut old: Value = serde_json::from_str(INSTALLED).unwrap();
        old["tools"]["exec"] = exec;
        serde_json::to_string(&old).unwrap()
    }

    fn exec_of(text: &str, v1: bool) -> Value {
        let merged = merge_config(text, 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
        serde_json::from_str::<Value>(&merged).unwrap()["tools"]["exec"].clone()
    }

    /// The `tools.exec` either switch writes, with `askFallback` a key of
    /// a person's that is kept.
    fn ours(v1: bool) -> Value {
        if v1 {
            json!({"host": "gateway", "mode": EXEC_MODE_V1, "askFallback": "deny"})
        } else {
            json!({"mode": EXEC_MODE, "askFallback": "deny"})
        }
    }

    /// #7859: an older build's `security` + `ask`, no `mode`: after the
    /// update the file has `mode` alone, every other exec key kept.
    #[test]
    fn an_old_security_and_ask_become_mode_alone() {
        let old = with_exec(json!({"security": "full", "ask": "off", "askFallback": "deny"}));
        for v1 in [true, false] {
            let exec = exec_of(&old, v1);
            assert_eq!(exec, ours(v1), "{v1}");
            assert!(openclaw_takes(&exec), "{v1}");
        }
    }

    /// #7859, lamp-c0a4: `mode` already beside a stale `security` + `ask`,
    /// the file OpenClaw refuses (exit 78), is repaired to `mode` alone.
    #[test]
    fn a_mode_beside_security_and_ask_is_repaired() {
        for mode in [EXEC_MODE, EXEC_MODE_V1] {
            let broken = with_exec(
                json!({"security": "full", "ask": "off", "mode": mode, "askFallback": "deny"}),
            );
            for v1 in [true, false] {
                let exec = exec_of(&broken, v1);
                assert_eq!(exec, ours(v1), "{mode} {v1}");
                assert!(openclaw_takes(&exec), "{mode} {v1}");
            }
        }
    }

    /// #7859: a file already migrated (`mode` alone) is given back byte for
    /// byte, so it is never written again.
    #[test]
    fn an_already_migrated_file_is_unchanged() {
        for v1 in [true, false] {
            let once =
                merge_config(INSTALLED, 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
            assert_eq!(
                merge_config(&once, 7741, Path::new(WORKSPACE), true, v1, false).unwrap(),
                once,
                "{v1}"
            );
        }
    }

    /// #7859: a fresh file, empty or `{}`, gets `mode` alone.
    #[test]
    fn a_fresh_file_gets_mode_alone() {
        for text in ["", "{}"] {
            assert_eq!(
                exec_of(text, true),
                json!({"host": "gateway", "mode": EXEC_MODE_V1})
            );
            assert_eq!(exec_of(text, false), json!({"mode": EXEC_MODE}));
        }
    }

    #[test]
    fn merging_twice_changes_nothing() {
        for v1 in [true, false] {
            for text in [INSTALLED, "", "{}"] {
                let once = merge_config(text, 7741, Path::new(WORKSPACE), true, v1, false).unwrap();
                assert_eq!(
                    merge_config(&once, 7741, Path::new(WORKSPACE), true, v1, false).unwrap(),
                    once
                );
            }
        }
    }

    #[test]
    fn other_keys_providers_and_skills_dirs_are_kept() {
        let text = r#"{
  "models": {"providers": {"mine": {"baseUrl": "https://example.invalid"}}},
  "agents": {"defaults": {"model": {"primary": "mine/x", "fallbacks": ["mine/y"]},
             "skipBootstrap": true}, "list": [{"id": "main"}]},
  "tools": {"exec": {"askFallback": "deny"}},
  "skills": {"load": {"extraDirs": ["~/my-skills", "/var/lib/lampOS/skills/"], "watch": false},
             "entries": {"a": {"enabled": false}}},
  "channels": {"telegram": {"enabled": false}}
}"#;
        let value = merged(text, true);
        assert_eq!(
            value["models"]["providers"]["mine"]["baseUrl"],
            "https://example.invalid"
        );
        assert_eq!(
            value["agents"]["defaults"]["model"]["fallbacks"],
            json!(["mine/y"])
        );
        assert_eq!(value["agents"]["defaults"]["skipBootstrap"], true);
        assert_eq!(value["agents"]["list"], json!([{"id": "main"}]));
        assert_eq!(value["tools"]["exec"]["askFallback"], "deny");
        assert_eq!(
            value["skills"]["load"]["extraDirs"],
            json!(["~/my-skills", "/var/lib/lampOS/skills/"]),
            "already there in another spelling"
        );
        assert_eq!(value["skills"]["load"]["watch"], false);
        assert_eq!(value["skills"]["entries"]["a"]["enabled"], false);
        assert_eq!(value["channels"]["telegram"]["enabled"], false);
        // A short-form model string becomes the lamp's primary.
        let short = merged(r#"{"agents": {"defaults": {"model": "mine/x"}}}"#, true);
        assert_eq!(
            short["agents"]["defaults"]["model"],
            json!({"primary": "lampos/deepseek-flash"})
        );
    }

    #[test]
    fn with_the_skills_switch_off_no_skills_dir_is_added() {
        let value = merged(INSTALLED, false);
        assert_eq!(value.get("skills"), None);
        assert!(skills_on(None) && skills_on(Some("on")) && !skills_on(Some("off")));
    }

    #[test]
    fn what_cannot_be_merged_safely_is_refused() {
        for text in [
            "// a comment\n{}",
            "{\"a\": 1,}",
            "[]",
            "{\"models\": []}",
            "{\"models\": {\"providers\": \"x\"}}",
            "{\"agents\": {\"defaults\": 1}}",
            "{\"tools\": {\"exec\": true}}",
            "{\"tools\": {\"elevated\": []}}",
            "{\"tools\": {\"elevated\": {\"allowFrom\": 1}}}",
            "{\"agents\": {\"defaults\": {\"sandbox\": \"x\"}}}",
            "{\"skills\": {\"load\": {\"extraDirs\": \"/a\"}}}",
            "{\"skills\": {\"load\": {\"extraDirs\": [1]}}}",
            "{\"plugins\": true}",
        ] {
            assert!(
                merge_config(text, 7741, Path::new(WORKSPACE), true, true, false).is_err(),
                "{text:?}"
            );
        }
        assert!(merge_config("{}", 7741, Path::new("relative"), true, true, false).is_err());
    }

    #[test]
    fn the_file_is_written_0600_once_and_a_refused_one_is_left() {
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join(CONFIG_FILE);
        fs::write(&path, INSTALLED).unwrap();
        assert!(write(state.path(), 7741, Path::new(WORKSPACE), true, true, false).unwrap());
        assert!(!write(state.path(), 7741, Path::new(WORKSPACE), true, true, false).unwrap());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("kept-gateway-token"));
        assert!(!text.contains("AUTONOMOUS_API_KEY") && !text.contains("campaign-api"));
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        fs::write(&path, "{\"models\": []}").unwrap();
        assert!(write(state.path(), 7741, Path::new(WORKSPACE), true, true, false).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"models\": []}");
    }

    #[test]
    fn a_linked_file_is_refused() {
        let state = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join(CONFIG_FILE);
        fs::write(&target, "{}").unwrap();
        std::os::unix::fs::symlink(&target, state.path().join(CONFIG_FILE)).unwrap();
        assert!(write(state.path(), 7741, Path::new(WORKSPACE), true, true, false).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "{}");
    }

    #[test]
    fn the_guidance_is_hermes_words_with_openclaws_name_and_state() {
        let text = guidance(true);
        assert!(text.contains("You are OpenClaw, running on the lamp itself"));
        assert!(text.contains("`/var/lib/lampos-openclaw/state` or anywhere else"));
        assert_eq!(
            text.replace("OpenClaw", "Hermes")
                .replace("/var/lib/lampos-openclaw/state", "~/.hermes"),
            crate::hermes_config::guidance()
        );
        let folder = tempfile::tempdir().unwrap();
        assert!(write_guidance(folder.path(), true).unwrap());
        assert!(!write_guidance(folder.path(), true).unwrap());
        assert_eq!(
            fs::read_to_string(folder.path().join("AGENTS.md")).unwrap(),
            text
        );
    }

    /// #7108: the new text is checked by OpenClaw's own `config validate`,
    /// through its wrapper, on a file beside `openclaw.json`, never the
    /// live one: refused, `write` fails with OpenClaw's words and the old
    /// file stays byte for byte with nothing left beside it; taken, the new
    /// text is in place. With no wrapper there it is written as before.
    /// The check joins the running gateway's namespaces, as the wrapper's
    /// every other call does (#7268's ROW FAIL on lamp-52e6: run with
    /// `LAMP_OPENCLAW_GATEWAY=on`, the wrapper gave it namespaces of its
    /// own and OpenClaw 2026.11.2 refused with `GatewayLockNamespaceError`
    /// whatever the text): never that switch, OpenClaw's own environment.
    /// A `MainPID` the wrapper finds no gateway behind (one stopping or
    /// just started) fails closed, and so does the write.
    #[test]
    fn a_text_openclaws_own_validate_refuses_never_lands() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        fs::write(&path, INSTALLED).unwrap();
        // A stand-in wrapper, as lamp-update's: `LAMP_OPENCLAW_GATEWAY`
        // set gives the call namespaces of its own, which OpenClaw refuses
        // while its gateway runs; unset, the call joins the gateway's
        // (`running` there) or fails closed with none. Joined, its `config
        // validate` keeps a copy of the file it was pointed at and answers
        // with the verdict file's status.
        let verdict = dir.path().join("verdict");
        let checked = dir.path().join("checked");
        let running = dir.path().join("running");
        let wrapper = dir.path().join("openclaw");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n[ \"$*\" = \"config validate --json\" ] && [ \"$OPENCLAW_CONFIG_PATH\" != {live} ] && [ \"$HOME\" = /var/lib/lampos-openclaw ] && [ \"$OPENCLAW_STATE_DIR\" = /var/lib/lampos-openclaw/state ] || exit 2\n[ -z \"${{LAMP_OPENCLAW_GATEWAY+set}}\" ] || {{ echo 'GatewayLockNamespaceError: cannot verify Gateway ownership from this namespace'; exit 1; }}\n[ -e {running} ] || {{ echo 'openclaw: its gateway (lamp-openclaw-gateway.service) is not running in its own namespaces; nothing runs without it'; exit 1; }}\ncp \"$OPENCLAW_CONFIG_PATH\" {checked}\necho 'models.providers.lampos: Unrecognized key'\nexit \"$(cat {verdict})\"\n",
                live = path.display(),
                running = running.display(),
                checked = checked.display(),
                verdict = verdict.display()
            ),
        )
        .unwrap();
        fs::write(&running, "").unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        let write = |validator: &Path| {
            write_checked(
                &state,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false,
                &joined(validator),
            )
        };

        fs::write(&verdict, "1").unwrap();
        let error = write(&wrapper).unwrap_err().to_string();
        assert!(error.contains("Unrecognized key"), "{error}");
        assert!(error.contains("status 1"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
        let given = fs::read_to_string(&checked).unwrap();
        assert!(given.contains("kept-gateway-token") && given != INSTALLED);

        fs::write(&verdict, "0").unwrap();
        assert!(write(&wrapper).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), given);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);

        fs::write(&path, INSTALLED).unwrap();
        fs::remove_file(&running).unwrap();
        let error = write(&wrapper).unwrap_err().to_string();
        assert!(error.contains("is not running"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);

        assert!(write(&dir.path().join("none")).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), given);
    }

    /// A [`Check`] through the stand-in `wrapper`, the gateway's unit
    /// naming a `MainPID` (its `own` never run).
    fn joined(wrapper: &Path) -> Check {
        Check {
            wrapper: wrapper.into(),
            main_pid: vec!["echo".into(), "4242".into()],
            own: Box::new(|_: &str| vec!["false".into()]),
        }
    }

    /// A stand-in script at `path`, 0755.
    fn script(path: &Path, text: &str) {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A [`Check`] under `dir`: the gateway's unit's `MainPID` read from
    /// `dir/pid`; the stand-in wrapper (`dir/openclaw`) joins the gateway,
    /// failing closed with none, and logs `joined`; OpenClaw in its own
    /// namespace (`dir/own`, given the new file) logs `own`. Either
    /// refuses a text with `"ask"` in it, as OpenClaw 2026.11.2 refuses
    /// `mode` beside `ask` (78, the gateway down), and else answers with
    /// `dir/verdict`'s status. Neither is ever given the live file.
    fn standing_in(dir: &Path, live: &Path) -> Check {
        let check = |name: &str, file: &str| {
            format!(
                "[ \"{file}\" != {live} ] && [ -f \"{file}\" ] || exit 2\necho {name} >> {log}\n! grep -q '\"ask\"' \"{file}\" || {{ echo 'tools.exec: mode beside ask'; exit 1; }}\nexit \"$(cat {verdict})\"\n",
                live = live.display(),
                log = dir.join("log").display(),
                verdict = dir.join("verdict").display(),
            )
        };
        script(
            &dir.join("openclaw"),
            &format!(
                "#!/bin/sh\n[ \"$*\" = \"config validate --json\" ] || exit 2\n[ \"$(cat {pid})\" != 0 ] || {{ echo 'openclaw: its gateway (lamp-openclaw-gateway.service) is not running in its own namespaces; nothing runs without it'; exit 1; }}\n{}",
                check("joined", "$OPENCLAW_CONFIG_PATH"),
                pid = dir.join("pid").display(),
            ),
        );
        script(
            &dir.join("own"),
            &format!("#!/bin/sh\n{}", check("own", "$1")),
        );
        fs::write(dir.join("verdict"), "0").unwrap();
        let own = dir.join("own").to_string_lossy().into_owned();
        Check {
            wrapper: dir.join("openclaw"),
            main_pid: vec!["cat".into(), dir.join("pid").to_string_lossy().into_owned()],
            own: Box::new(move |file: &str| vec![own.clone(), file.to_owned()]),
        }
    }

    /// What the stand-ins of [`standing_in`] logged since the last call.
    fn logged(dir: &Path) -> String {
        let log = dir.join("log");
        let said = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(&log);
        said
    }

    /// #8060: with no gateway running (its unit's `MainPID` is 0) the
    /// check runs in OpenClaw's namespace of its own, where no gateway
    /// holds the lock, never failing closed for want of a gateway; with
    /// one running it still joins it through the wrapper. Either way the
    /// text is checked, on the new file, never the live one.
    #[test]
    fn with_no_gateway_running_the_check_runs_in_openclaws_own_namespace() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        let check = standing_in(dir.path(), &path);
        let write = || {
            write_checked(
                &state,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false,
                &check,
            )
        };

        fs::write(&path, INSTALLED).unwrap();
        fs::write(dir.path().join("pid"), "0\n").unwrap();
        assert!(write().unwrap());
        assert_eq!(logged(dir.path()), "own\n");
        assert_ne!(fs::read_to_string(&path).unwrap(), INSTALLED);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);

        fs::write(&path, INSTALLED).unwrap();
        fs::write(dir.path().join("pid"), "4242\n").unwrap();
        assert!(write().unwrap());
        assert_eq!(logged(dir.path()), "joined\n");
        assert_ne!(fs::read_to_string(&path).unwrap(), INSTALLED);

        // Refused in its own namespace: nothing written there either.
        fs::write(&path, INSTALLED).unwrap();
        fs::write(dir.path().join("pid"), "0\n").unwrap();
        fs::write(dir.path().join("verdict"), "1").unwrap();
        let error = write().unwrap_err().to_string();
        assert!(error.contains("status 1"), "{error}");
        assert_eq!(logged(dir.path()), "own\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    }

    /// #8060: a config OpenClaw refuses already in `openclaw.json` keeps
    /// its gateway down (Restart=on-failure, then "Start request repeated
    /// too quickly"), so no gateway runs to join. lamp-tasks' next write
    /// still heals it: the merged text, which OpenClaw takes, is checked
    /// in OpenClaw's own namespace and replaces the refused file. A merged
    /// text OpenClaw refuses writes nothing.
    #[test]
    fn a_refused_file_in_place_is_healed_through_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        let check = standing_in(dir.path(), &path);
        fs::write(dir.path().join("pid"), "0\n").unwrap();
        let refused = with_exec(json!({"host": "gateway", "mode": "ask", "ask": "off"}));
        let write = || {
            write_checked(
                &state,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false,
                &check,
            )
        };

        fs::write(&path, &refused).unwrap();
        assert!(write().unwrap());
        assert_eq!(logged(dir.path()), "own\n");
        let healed = fs::read_to_string(&path).unwrap();
        assert!(!healed.contains("\"ask\""), "{healed}");
        assert!(healed.contains("kept-gateway-token"), "{healed}");
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);

        fs::write(&path, &refused).unwrap();
        fs::write(dir.path().join("verdict"), "1").unwrap();
        assert!(write().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), refused);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    }

    /// Whether `folder`'s lock (an exclusive `flock` on the folder) is held
    /// by another writer just now.
    fn folder_lock_held(folder: &Path) -> bool {
        use rustix::fs::{FlockOperation, Mode, OFlags};
        let dir = rustix::fs::open(
            folder,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap();
        match rustix::fs::flock(&dir, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => false,
            Err(rustix::io::Errno::WOULDBLOCK) => true,
            Err(error) => panic!("flock: {error}"),
        }
    }

    /// Seventh's P2 on #7872: `openclaw.json` has two read-merge-check-rename
    /// writers (this one and lamp-update's `gateway` block), and a rename
    /// landing inside the other's check drops the other's block. So the
    /// state folder's lock is held from before the read until after the
    /// rename, through OpenClaw's own check (seconds), and let go after.
    #[test]
    fn the_state_folders_lock_is_held_from_the_read_through_the_check_to_the_rename() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        fs::write(state.join(CONFIG_FILE), INSTALLED).unwrap();
        let inside = dir.path().join("inside");
        let release = dir.path().join("release");
        let wrapper = dir.path().join("openclaw");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n: > {inside}\nwhile [ ! -e {release} ]; do :; done\nexit 0\n",
                inside = inside.display(),
                release = release.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        let writing = std::thread::spawn({
            let (state, wrapper) = (state.clone(), wrapper.clone());
            move || {
                write_checked(
                    &state,
                    7741,
                    Path::new(WORKSPACE),
                    true,
                    true,
                    false,
                    &joined(&wrapper),
                )
            }
        });
        let began = std::time::Instant::now();
        while !inside.exists() {
            assert!(began.elapsed() < Duration::from_secs(30), "no check ran");
            std::thread::sleep(Duration::from_millis(10));
        }
        let held = folder_lock_held(&state);
        fs::write(&release, "").unwrap();
        assert!(writing.join().unwrap().unwrap());
        assert!(held, "the state folder was not locked through the check");
        assert!(!folder_lock_held(&state), "the lock outlived the write");
    }

    /// #7268's HOLD at 950bb215dd: lamp-tasks can start with OpenClaw's
    /// gateway (at a boot, or an update that restarts both), and the
    /// wrapper fails closed while it finds no gateway behind a `MainPID`.
    /// So the write is tried again while the wrapper finds none, after
    /// each of a bounded list of waits: nothing is written before the
    /// gateway is there, then the text lands through the check. Past the
    /// last wait it fails as before; a text OpenClaw refuses is never
    /// tried again.
    #[test]
    fn a_write_waits_for_the_gateway_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        let verdict = dir.path().join("verdict");
        let running = dir.path().join("running");
        let wrapper = dir.path().join("openclaw");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n[ -e {running} ] || {{ echo 'openclaw: its gateway (lamp-openclaw-gateway.service) is not running in its own namespaces; nothing runs without it'; exit 1; }}\necho 'models.providers.lampos: Unrecognized key'\nexit \"$(cat {verdict})\"\n",
                running = running.display(),
                verdict = verdict.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&verdict, "0").unwrap();
        let waits = [Duration::from_millis(1); 3];
        let write = |say: &mut dyn FnMut(&str)| {
            write_waiting(
                &state,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false,
                &joined(&wrapper),
                &waits,
                say,
            )
        };

        // No gateway at the start: nothing written, a try pending; the
        // gateway comes up during the second wait, and the text lands.
        fs::write(&path, INSTALLED).unwrap();
        let mut said = Vec::new();
        let written = write(&mut |line| {
            assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
            assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
            said.push(line.to_owned());
            if said.len() == 2 {
                fs::write(&running, "").unwrap();
            }
        });
        assert!(written.unwrap());
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains("gateway"), "{said:?}");
        assert_ne!(fs::read_to_string(&path).unwrap(), INSTALLED);

        // Never a gateway: tried once and after each wait, then refused.
        fs::remove_file(&running).unwrap();
        fs::write(&path, INSTALLED).unwrap();
        let mut tries = 0;
        let error = write(&mut |_| tries += 1).unwrap_err().to_string();
        assert_eq!(tries, waits.len());
        assert!(error.contains("is not running"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);

        // A text refused with the gateway there is not tried again.
        fs::write(&running, "").unwrap();
        fs::write(&verdict, "1").unwrap();
        let mut tries = 0;
        let error = write(&mut |_| tries += 1).unwrap_err().to_string();
        assert_eq!(tries, 0);
        assert!(error.contains("Unrecognized key"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
    }

    /// Seventh's P1 on #8064: a gateway that came up between `MainPID` 0
    /// and the check in OpenClaw's own namespace makes OpenClaw say
    /// `GatewayLockNamespaceError`. That is not a refusal of the text: it
    /// is tried again, and the text lands after one wait.
    #[test]
    fn a_gateway_that_came_up_under_the_check_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        let came = dir.path().join("came");
        let wrapper = dir.path().join("openclaw");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n[ -e {came} ] && {{ rm {came}; echo 'GatewayLockNamespaceError: gateway already running'; exit 1; }}\nexit 0\n",
                came = came.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&path, INSTALLED).unwrap();
        fs::write(&came, "").unwrap();
        let mut said = Vec::new();
        let written = write_waiting(
            &state,
            7741,
            Path::new(WORKSPACE),
            true,
            true,
            false,
            &joined(&wrapper),
            &[Duration::from_millis(1); 3],
            &mut |line| {
                assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
                said.push(line.to_owned());
            },
        );
        assert!(written.unwrap());
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("wait for its gateway"), "{said:?}");
        assert_ne!(fs::read_to_string(&path).unwrap(), INSTALLED);
    }

    /// #7268's FINDING on b958d31455 (lamp-52e6, lamp-tasks and the gateway
    /// restarted together): the check raced the gateway's own start and was
    /// killed, "status killed", with no verdict from OpenClaw. A killed check
    /// is tried again over the same bounded waits, each said with no value;
    /// a text OpenClaw refuses still is not.
    #[test]
    fn a_killed_check_is_tried_again_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let path = state.join(CONFIG_FILE);
        let verdict = dir.path().join("verdict");
        let killed = dir.path().join("killed");
        let wrapper = dir.path().join("openclaw");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n[ -e {killed} ] && kill -9 $$\necho 'models.providers.lampos: Unrecognized key'\nexit \"$(cat {verdict})\"\n",
                killed = killed.display(),
                verdict = verdict.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&verdict, "0").unwrap();
        let waits = [Duration::from_millis(1); 3];
        let write = |say: &mut dyn FnMut(&str)| {
            write_waiting(
                &state,
                7741,
                Path::new(WORKSPACE),
                true,
                true,
                false,
                &joined(&wrapper),
                &waits,
                say,
            )
        };

        // Killed once, then a good check: written on the retry.
        fs::write(&path, INSTALLED).unwrap();
        fs::write(&killed, "").unwrap();
        let mut said = Vec::new();
        let written = write(&mut |line| {
            assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
            said.push(line.to_owned());
            fs::remove_file(&killed).unwrap();
        });
        assert!(written.unwrap());
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("tried again in"), "{said:?}");
        assert!(!said[0].contains("kept-gateway-token"), "{said:?}");
        assert_ne!(fs::read_to_string(&path).unwrap(), INSTALLED);

        // Killed every time: bounded, not written, a clear final line.
        fs::write(&path, INSTALLED).unwrap();
        fs::write(&killed, "").unwrap();
        let mut tries = 0;
        let error = write(&mut |_| tries += 1).unwrap_err().to_string();
        assert_eq!(tries, waits.len());
        assert!(error.contains("status killed"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);

        // A text refusal is never tried again.
        fs::remove_file(&killed).unwrap();
        fs::write(&verdict, "1").unwrap();
        let mut tries = 0;
        let error = write(&mut |_| tries += 1).unwrap_err().to_string();
        assert_eq!(tries, 0);
        assert!(error.contains("Unrecognized key"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), INSTALLED);
    }
}
