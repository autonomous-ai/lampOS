//! OpenCode (anomalyco/opencode, formerly sst/opencode) on the lamp,
//! installed only on the app's tap (#10733; docs/install.md, "OpenCode on
//! the lamp"): the [`ENGINE`] [`crate::tap_install`] installs, as Codex and
//! Claude Code (#9671), but with no switch of its own (the owner's
//! no-new-flags rule, #10584): the person's tap in the app is its one gate
//! (with OpenClaw on, for the Node npm runs on), and no round installs it on
//! its own ([`PRODUCT_DEFAULT`]).
//!
//! The npm package `opencode-ai` [`VERSION`] and its glibc linux-arm64
//! build `opencode-linux-arm64` (the Lead on #10733: the lamps are Debian,
//! never the `-musl` one) from [`LOCKFILE`]. With no install scripts run,
//! the package's own `bin/opencode.exe` stays the stub its postinstall
//! would copy the native binary over, so [`PROGRAM`] is the native
//! `opencode` of the linux-arm64 build itself (no Node at run time), only
//! inside its namespace ([`NS`], built as Hermes's gateway's:
//! [`crate::tap_install::ns_text`]). It signs in through the lamp's
//! forwarder with no personal key, on the route Hermes already uses
//! (`/v1/deepseek/chat/completions`, OpenAI Chat Completions; no new
//! route): its config ([`CONFIG_TEXT`]) has one provider, `lamp`, on
//! `@ai-sdk/openai-compatible` (bundled in OpenCode, nothing fetched) with
//! the forwarder as `baseURL` and `apiKey` `{env:LAMP_HERMES_TOKEN}`, the
//! token its namespace reads before `/var/lib` is hidden and gives only in
//! its environment ([`crate::tap_install::Engine::token_env`]). Every call
//! of its own off the lamp is turned off ([`RUN_LINES`], [`CONFIG_TEXT`]).
use crate::{
    hermes_install::{TOKEN_ENV, Turn},
    tap_install::{self, Engine, Pin},
};

/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// OpenCode's name among the engines, as the app reads it and Harness's id.
pub const NAME: &str = "opencode";
/// The pinned version (npm's latest on 15 Dec, published 17 Nov).
pub const VERSION: &str = "1.19.6";
/// OpenCode's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/lampos-opencode";
/// Its npm folder.
pub const PREFIX: &str = "/var/lib/lampos-opencode/npm";
/// The work root: each spoken turn's fresh folder in it, the one folder of
/// it the namespace shows read-write, for that turn
/// ([`crate::tap_install::Engine::work`]).
pub const WORK: &str = "/var/lib/lampos-opencode/work";
/// Its `HOME` (OpenCode's own `.config`, `.local` and `.cache` made in it
/// each run).
pub const HOME: &str = "/var/lib/lampos-opencode/home";
/// Its config, root's, 0644, named by `OPENCODE_CONFIG`.
pub const CONFIG: &str = "/var/lib/lampos-opencode/home/opencode.json";
/// The `opencode` Harness finds on `lampos`'s login `PATH`.
pub const WRAPPER: &str = "/usr/local/bin/opencode";
/// The npm project.
pub const MANIFEST: &str = include_str!("../opencode/package.json");
/// Its lockfile (see [`Engine::lockfile`]).
pub const LOCKFILE: &str = include_str!("../opencode/package-lock.json");
/// [`LOCKFILE`]'s SHA-256.
pub const LOCKFILE_SHA256: &str =
    "59ed1636501123d81823ef89ef4f3d754981c0caa983407163d871e692cfc03e";
/// The agent a skill's run starts as (`opencode run --agent`, lamp-tasks'
/// `pai_agent_gateway::opencode`): every tool denied but the shell, and
/// the shell only for the skill-start launcher.
pub const SKILL_AGENT: &str = "lamp-skill";

/// [`CONFIG`]: the lamp's forwarder as OpenCode's one provider, with no
/// key. `deepseek-flash`, the only model the forwarder asks, at 128K tokens
/// of context (the ~128K DeepSeek has behind the forwarder, #10688's
/// review) and 8K out; no other provider (`enabled_providers`), no update,
/// no share, no LSP or formatter (each may fetch a program), and the
/// `grep` and `glob` tools denied (each downloads ripgrep from GitHub on a
/// lamp with none; the shell's own `grep` and `find` stay), nor its
/// `skill` tool (the same), `webfetch` or `websearch` (no call of the
/// agent's own leaves the lamp but to the forwarder; a skill's run reaches
/// the web only through skill-start's fence). The `lamp-skill` agent
/// ([`SKILL_AGENT`]) may run only the launcher.
pub const CONFIG_TEXT: &str = r#"{
  "$schema": "https://opencode.ai/config.json",
  "autoupdate": false,
  "share": "disabled",
  "lsp": false,
  "formatter": false,
  "enabled_providers": ["lamp"],
  "model": "lamp/deepseek-flash",
  "small_model": "lamp/deepseek-flash",
  "provider": {
    "lamp": {
      "npm": "@ai-sdk/openai-compatible",
      "name": "lampOS",
      "options": { "baseURL": "http://127.0.0.1:7741/v1/deepseek", "apiKey": "{env:LAMP_HERMES_TOKEN}" },
      "models": {
        "deepseek-flash": { "name": "DeepSeek", "tool_call": true, "limit": { "context": 128000, "output": 8192 } }
      }
    }
  },
  "permission": { "grep": "deny", "glob": "deny", "skill": "deny", "webfetch": "deny", "websearch": "deny" },
  "agent": {
    "lamp-skill": {
      "mode": "primary",
      "description": "A lamp skill's run: only the skill-start launcher.",
      "permission": {
        "*": "deny",
        "bash": { "*": "deny", "/usr/local/lib/lampos/skill-start": "allow", "/usr/local/lib/lampos/skill-start *": "allow" }
      }
    }
  }
}
"#;

/// [`NS`], the namespace script [`WRAPPER`] runs
/// ([`crate::tap_install::ns_text`]), root's, 0755.
pub const NS: &str = "/usr/local/lib/lampos/opencode-ns";
/// [`WRAPPER`]: [`NS`] in its own user, mount and PID namespace, as
/// Hermes's wrapper runs Hermes's, with no skill run's token or socket.
/// Its second line is lamp-tasks' `direct::FENCED_MARK`, as Codex's and
/// Claude Code's.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: opencode in its own namespace for lamp-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (#10733; os/docs/install.md, "OpenCode on the lamp"). OpenCode runs as its caller
# (lampos) only inside /usr/local/lib/lampos/opencode-ns, its own user, mount and PID namespace, as Hermes's: it sees its
# own folder, lamp-tasks' work folder and the skills, reaches the lamp only through skill-start and the sockets Hermes's
# gateway shows, and is given only lamp-cloud's forwarder token. It is never run any other way.
unset LAMP_CONTROL_TOKEN LAMP_CONTROL_SOCKET LAMP_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/lampos/opencode-ns "$@"
"#;
/// What [`NS`] runs OpenCode with, after the forwarder's token is given as
/// [`TOKEN_ENV`] (its config's `apiKey`): [`CONFIG`] as its one config (no
/// project's own), and no call of its own off the lamp: no update check,
/// no models.dev list, no LSP download, no default plugin, nothing read of
/// Claude Code's or other agents' skill folders, and npm offline (OpenCode
/// installs its plugin package in its config folder at each start, here a
/// fresh home). Its shell's commands bounded at 30 min, as Claude Code's
/// (`claude_install::BASH_TIMEOUT_MS`), past a make's 10, where OpenCode's
/// own default is 2 min. `PWD` is the folder
/// it starts in: OpenCode takes its project folder from `PWD`, not the
/// working folder, and the caller's may be another.
pub const RUN_LINES: &str = "export OPENCODE_CONFIG=/var/lib/lampos-opencode/home/opencode.json OPENCODE_DISABLE_PROJECT_CONFIG=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_LSP_DOWNLOAD=1 OPENCODE_DISABLE_DEFAULT_PLUGINS=1 OPENCODE_DISABLE_CLAUDE_CODE=1 OPENCODE_DISABLE_EXTERNAL_SKILLS=1 OPENCODE_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS=1800000 npm_config_offline=true\nPWD=$(pwd -P) && export PWD || fail \"no folder for opencode\"\nunset OPENAI_API_KEY ANTHROPIC_API_KEY OPENCODE_CONFIG_CONTENT OPENCODE_CONFIG_DIR OPENCODE_PERMISSION\n";
/// OpenCode's native program, run by [`NS`].
pub const PROGRAM: &str =
    "/var/lib/lampos-opencode/npm/node_modules/opencode-linux-arm64/bin/opencode";

/// OpenCode, as [`crate::tap_install`] installs it.
pub const ENGINE: Engine = Engine {
    name: NAME,
    title: "OpenCode",
    // No switch (#10584): a tap alone installs it (tap_install::switched_on).
    switch: "",
    record: "opencode-install.json",
    ask: "opencode-ask.json",
    lock: "opencode.lock",
    place: PLACE,
    prefix: PREFIX,
    home: HOME,
    work: WORK,
    package: "opencode-ai",
    version: VERSION,
    pins: [
        Pin {
            key: "node_modules/opencode-ai",
            version: VERSION,
            url: "https://registry.npmjs.org/opencode-ai/-/opencode-ai-1.19.6.tgz",
            integrity: "sha512-x0yTvlq3Cyhp3z1IhsNlktLa9M/FSbpMWiDlcGljKMTlBKdHM/um/03JedJa71N2yNlHkOvOPI0H4tbyXuuGwA==",
        },
        Pin {
            key: "node_modules/opencode-linux-arm64",
            version: VERSION,
            url: "https://registry.npmjs.org/opencode-linux-arm64/-/opencode-linux-arm64-1.19.6.tgz",
            integrity: "sha512-WnlZe6BgxKMeauniWrfiKNSq2tkz4FGwAdsBMeN5WPwsxURVu6Qm2eQuv1SvmJYGEmNKxyVfX3m1worvcP+c9Q==",
        },
    ],
    manifest: MANIFEST,
    lockfile: LOCKFILE,
    lockfile_sha256: LOCKFILE_SHA256,
    wrapper: WRAPPER,
    wrapper_text: WRAPPER_TEXT,
    old_wrappers: &[],
    ns: NS,
    token_env: TOKEN_ENV,
    reads: "",
    run_lines: RUN_LINES,
    program: PROGRAM,
    // Its global rules file under its `HOME`'s `.config`.
    guidance: ".config/opencode/AGENTS.md",
    config: &[(CONFIG, CONFIG_TEXT)],
    seeds: &[],
    // A floor, not a measure, as Codex's and Claude Code's: the glibc build
    // unpacks to 212,651,141 B (the npm registry's dist.unpackedSize for
    // 1.19.6), and npm's lockfile has no libc field, so its musl twin
    // (unused) may be unpacked beside it; not yet measured on a lamp.
    needs_free_kb: 2 * 1024 * 1024,
};

/// Its turn in Harness's one-shot, for the watch
/// ([`crate::hermes_schedule::carry_out_turns`]).
pub const TURN: Turn = Turn {
    name: "OpenCode",
    installing: |records| tap_install::installing(records, &ENGINE),
    stopped: |records, error, now_unix_ms| {
        tap_install::stopped(records, &ENGINE, error, now_unix_ms);
    },
};
