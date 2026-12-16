//! Gemini CLI (Google's CLI) on the lamp, installed only on the app's tap
//! (#10676; docs/install.md, "Gemini CLI on the lamp"): the [`ENGINE`]
//! [`crate::tap_install`] installs, as Codex and Claude Code (#9671), but
//! with no switch of its own (the owner's no-new-flags rule, #10584): the
//! person's tap in the app is its one gate (with OpenClaw on, for its
//! Node), and no round installs it on its own ([`PRODUCT_DEFAULT`]).
//!
//! The npm package `@google/gemini-cli` [`VERSION`] (the bundle, entry
//! `bundle/gemini.js`)
//! and the linux-arm64 build of its terminal library
//! (`@lydell/node-pty-linux-arm64`, prebuilt, so no install script is
//! needed) from [`LOCKFILE`], run by `bundle/gemini.js` under OpenClaw's
//! pinned Node, only inside its namespace ([`NS`], built as Hermes's
//! gateway's: [`crate::tap_install::ns_text`]). It signs in through the
//! lamp's forwarder as Codex and Claude Code do, with no personal key (the
//! Lead on #10676; the route is #10688): its namespace reads lamp-cloud's
//! forwarder token before `/var/lib` is hidden and gives it as
//! `GEMINI_API_KEY` ([`crate::tap_install::Engine::token_env`]), and
//! [`RUN_LINES`] points it at the forwarder (`GOOGLE_GEMINI_BASE_URL`),
//! which checks `x-goog-api-key` against that token. Its settings
//! ([`CONFIG_TEXT`]) are its user settings, `~/.gemini/settings.json` in
//! its fresh home, root's text bound read-only: API-key sign-in,
//! compression at 10% of the context, auto-update, its notice, usage
//! statistics and telemetry off. Not system settings: Gemini CLI skips a
//! system settings file not owned by uid 0, and in the namespace's user
//! namespace root's file is not (0.73.0's `core/src/utils/security.ts`),
//! so the sign-in was lost and `gemini -p` exited 41 (#10685's ROW).
use crate::{
    hermes_install::Turn,
    tap_install::{self, Engine, Pin},
};

/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// Gemini CLI's name among the engines, as the app reads it and Harness's id.
pub const NAME: &str = "gemini";
/// The pinned version (npm's latest on 15 Dec, published 8 Dec).
pub const VERSION: &str = "0.73.0";
/// Gemini CLI's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/lampos-gemini";
/// Its npm folder.
pub const PREFIX: &str = "/var/lib/lampos-gemini/npm";
/// The work root: each spoken turn's fresh folder in it, the one folder of
/// it the namespace shows read-write, for that turn
/// ([`crate::tap_install::Engine::work`]).
pub const WORK: &str = "/var/lib/lampos-gemini/work";
/// Its `HOME` (Gemini CLI's own `.gemini` folder made in it each run).
pub const HOME: &str = "/var/lib/lampos-gemini/home";
/// Gemini CLI's own folder in [`HOME`], where it reads its user settings.
pub const SETTINGS_DIR: &str = "/var/lib/lampos-gemini/home/.gemini";
/// Its user settings, in [`SETTINGS_DIR`], root's, 0644.
pub const CONFIG: &str = "/var/lib/lampos-gemini/home/.gemini/settings.json";
/// The `gemini` Harness finds on `lampos`'s login `PATH`.
pub const WRAPPER: &str = "/usr/local/bin/gemini";
/// The npm project.
pub const MANIFEST: &str = include_str!("../gemini/package.json");
/// Its lockfile (see [`Engine::lockfile`]).
pub const LOCKFILE: &str = include_str!("../gemini/package-lock.json");
/// [`LOCKFILE`]'s SHA-256.
pub const LOCKFILE_SHA256: &str =
    "ba90aad9cad5dfa6a6bc667bd55ded0e01a24508d6eb8f471d5992bfee00dbfb";

/// [`CONFIG`]: Gemini CLI's user settings, with no key in them. The
/// API-key sign-in (`security.auth.selectedType`), so the forwarder's
/// token in `GEMINI_API_KEY` is used and no Google login is asked for; and
/// `model.compressionThreshold` 0.1: Gemini CLI takes the model for a
/// Gemini one with about a million tokens of context and compresses the
/// conversation at that fraction of it, about 105K tokens, under the
/// ~128K DeepSeek has behind the forwarder (#10688's review).
pub const CONFIG_TEXT: &str = r#"{
  "general": { "enableAutoUpdate": false, "enableAutoUpdateNotification": false },
  "privacy": { "usageStatisticsEnabled": false },
  "telemetry": { "enabled": false },
  "security": { "auth": { "selectedType": "gemini-api-key" } },
  "model": { "compressionThreshold": 0.1 }
}
"#;

/// [`NS`], the namespace script [`WRAPPER`] runs
/// ([`crate::tap_install::ns_text`]), root's, 0755.
pub const NS: &str = "/usr/local/lib/lampos/gemini-ns";
/// [`WRAPPER`]: [`NS`] in its own user, mount and PID namespace, as
/// Hermes's wrapper runs Hermes's, with no skill run's token or socket.
/// Its second line is lamp-tasks' `direct::FENCED_MARK`, as Codex's and
/// Claude Code's.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: gemini in its own namespace for lamp-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (#10676; os/docs/install.md, "Gemini CLI on the lamp"). Gemini CLI runs as its
# caller (lampos) only inside /usr/local/lib/lampos/gemini-ns, its own user, mount and PID namespace, as Hermes's: it sees
# its own folder, lamp-tasks' work folder and the skills, and reaches the lamp only through skill-start and the sockets
# Hermes's gateway shows. It signs in through the lamp's forwarder (#10688) with the token its namespace gives it.
unset LAMP_CONTROL_TOKEN LAMP_CONTROL_SOCKET LAMP_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/lampos/gemini-ns "$@"
"#;
/// What [`NS`] runs Gemini CLI with: the lamp's forwarder as its API
/// (#10688), telemetry off, and OpenClaw's Node first on `PATH`; no
/// other Google key or project. [`CONFIG`] is read from its home, so no
/// `GEMINI_CLI_SYSTEM_SETTINGS_PATH`.
pub const RUN_LINES: &str = "export GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:7741/v1/deepseek GEMINI_TELEMETRY_ENABLED=false PATH=/var/lib/lampos-openclaw/node/bin:$PATH\nunset GOOGLE_API_KEY GOOGLE_CLOUD_PROJECT GOOGLE_GENAI_USE_VERTEXAI\n";
/// Gemini CLI's program, run by [`NS`].
pub const PROGRAM: &str = "/var/lib/lampos-openclaw/node/bin/node /var/lib/lampos-gemini/npm/node_modules/@google/gemini-cli/bundle/gemini.js";

/// Gemini CLI, as [`crate::tap_install`] installs it.
pub const ENGINE: Engine = Engine {
    name: NAME,
    title: "Gemini CLI",
    // No switch (#10584): a tap alone installs it (tap_install::switched_on).
    switch: "",
    record: "gemini-install.json",
    ask: "gemini-ask.json",
    lock: "gemini.lock",
    place: PLACE,
    prefix: PREFIX,
    home: HOME,
    work: WORK,
    package: "@google/gemini-cli",
    version: VERSION,
    pins: &[
        Pin {
            key: "node_modules/@google/gemini-cli",
            version: VERSION,
            url: "https://registry.npmjs.org/@google/gemini-cli/-/gemini-cli-0.73.0.tgz",
            integrity: "sha512-g5hKCU8IxLlS8PTDfyd91jkEO9t5hM64jgaHqit0EILvb5XPpamR271DTwF8I1eWsJ1z189DeM9kd0hiCGCtCQ==",
        },
        Pin {
            key: "node_modules/@lydell/node-pty-linux-arm64",
            version: "1.1.0",
            url: "https://registry.npmjs.org/@lydell/node-pty-linux-arm64/-/node-pty-linux-arm64-1.1.0.tgz",
            integrity: "sha512-yyDBmalCfHpLiQMT2zyLcqL2Fay4Xy7rIs8GH4dqKLnEviMvPGOK7LADVkKAsbsyXBSISL3Lt1m1MtxhPH6ckg==",
        },
    ],
    manifest: MANIFEST,
    lockfile: LOCKFILE,
    lockfile_sha256: LOCKFILE_SHA256,
    binary: None,
    wrapper: WRAPPER,
    wrapper_text: WRAPPER_TEXT,
    old_wrappers: &[],
    ns: NS,
    token_env: "GEMINI_API_KEY",
    reads: crate::openclaw_install::NODE_DIR,
    run_lines: RUN_LINES,
    program: PROGRAM,
    // Its user-level context file, in the `.gemini` folder its config makes.
    guidance: ".gemini/GEMINI.md",
    config: &[(CONFIG, CONFIG_TEXT)],
    seeds: &[],
    // A floor, not a measure, as Codex's and Claude Code's: the package
    // unpacks to 98,895,589 B (94 MiB; the npm registry's dist.unpackedSize
    // for 0.73.0); not yet measured on a lamp (#10676).
    needs_free_kb: 2 * 1024 * 1024,
};

/// Its turn in Harness's one-shot, for the watch
/// ([`crate::hermes_schedule::carry_out_turns`]).
pub const TURN: Turn = Turn {
    name: "Gemini CLI",
    installing: |records| tap_install::installing(records, &ENGINE),
    stopped: |records, error, now_unix_ms| {
        tap_install::stopped(records, &ENGINE, error, now_unix_ms);
    },
};
