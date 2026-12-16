//! Codex (OpenAI's Codex CLI) on the lamp, installed only on the app's tap
//! (#9646 part 2; docs/install.md, "Codex and Claude Code on the lamp"):
//! the [`ENGINE`] [`crate::tap_install`] installs. [`SWITCH`] in
//! lamp-update's environment or its carried switch file, `tap` exactly, lets a tap install it; off by
//! default ([`PRODUCT_DEFAULT`]), and never installed by a round on its own.
//!
//! The npm package `@openai/codex` [`VERSION`] and its linux-arm64 build
//! (an npm alias of the same package, carrying the native `codex`) from
//! [`LOCKFILE`], run by `bin/codex.js` under OpenClaw's pinned Node. Its
//! config ([`CONFIG_TEXT`], in its own `CODEX_HOME`) has one provider,
//! the lamp's forwarder on the Responses API (Codex no longer takes
//! `wire_api = "chat"`; the forwarder's `/v1/deepseek/responses` is
//! #9646 part 1), its key named by `env_key` and given only in the
//! environment of its namespace ([`NS`]); Codex's analytics and its update
//! check off. [`WRAPPER`] runs Codex only inside [`NS`], built as Hermes's
//! gateway's namespace ([`crate::tap_install::ns_text`]).
use crate::{
    hermes_install::Turn,
    tap_install::{self, Engine, Pin},
};

/// The switch, in lamp-update's environment or its carried switch file
/// (crate::switches::update_switches): `tap` exactly lets the app's tap
/// install Codex; any other value, or none, is off.
pub const SWITCH: &str = "LAMP_CODEX_ON_LAMP";
/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// Codex's name among the engines, as the app reads it and Harness's id.
pub const NAME: &str = "codex";
/// The pinned version (npm's latest on 7 Dec).
pub const VERSION: &str = "0.174.0";
/// Codex's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/pai-codex";
/// Its npm folder.
pub const PREFIX: &str = "/var/lib/pai-codex/npm";
/// The work root: each spoken turn's fresh folder in it, the one folder of
/// it the namespace shows read-write, for that turn
/// ([`crate::tap_install::Engine::work`]).
pub const WORK: &str = "/var/lib/pai-codex/work";
/// Its `CODEX_HOME`.
pub const HOME: &str = "/var/lib/pai-codex/home";
/// Its config, root's, 0644.
pub const CONFIG: &str = "/var/lib/pai-codex/home/config.toml";
/// The `codex` Harness finds on `lampos`'s login `PATH`.
pub const WRAPPER: &str = "/usr/local/bin/codex";
/// The npm project.
pub const MANIFEST: &str = include_str!("../codex/package.json");
/// Its lockfile (see [`Engine::lockfile`]).
pub const LOCKFILE: &str = include_str!("../codex/package-lock.json");
/// [`LOCKFILE`]'s SHA-256.
pub const LOCKFILE_SHA256: &str =
    "1fca16f95362827b75c09467451b885c6151cff67ab44a795fa73d4b1576a1d1";

/// [`CONFIG`]: the lamp's forwarder as Codex's one provider, with no key.
pub const CONFIG_TEXT: &str = r#"# lampOS: Codex on the lamp's model route (#9646). Written by lamp-update. No key is in it: the forwarder's local
# token is given by /usr/local/lib/pai/codex-ns in PAI_HERMES_TOKEN, named by env_key.
model = "deepseek-flash"
model_provider = "lampos"
check_for_update_on_startup = false

[model_providers.lampos]
name = "lampOS"
base_url = "http://127.0.0.1:7741/v1/deepseek"
wire_api = "responses"
env_key = "PAI_HERMES_TOKEN"

[analytics]
enabled = false
"#;

/// [`NS`], the namespace script [`WRAPPER`] runs
/// ([`crate::tap_install::ns_text`]), root's, 0755.
pub const NS: &str = "/usr/local/lib/pai/codex-ns";
/// [`WRAPPER`]: [`NS`] in its own user, mount and PID namespace, as
/// Hermes's wrapper runs Hermes's, with no skill run's token or socket.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: codex in its own namespace for pai-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (lampOS/docs/install.md, "Codex and Claude Code on the lamp"). Codex runs as its
# caller (lampos) only inside /usr/local/lib/pai/codex-ns, its own user, mount and PID namespace, as Hermes's: it sees
# its own folder, pai-tasks' work folder and the skills, reaches the lamp only through skill-start and the sockets
# Hermes's gateway shows, and is given only pai-cloud's forwarder token. It is never run any other way.
unset PAI_CONTROL_TOKEN PAI_CONTROL_SOCKET PAI_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/pai/codex-ns "$@"
"#;
/// What [`NS`] runs Codex with, after the forwarder's token is given as
/// [`crate::hermes_install::TOKEN_ENV`] (its config's `env_key`): its own
/// `CODEX_HOME` and OpenClaw's Node first on `PATH`.
pub const RUN_LINES: &str = "export CODEX_HOME=/var/lib/pai-codex/home PATH=/var/lib/pai-openclaw/node/bin:$PATH\nunset OPENAI_API_KEY\n";
/// Codex's program, run by [`NS`].
pub const PROGRAM: &str = "/var/lib/pai-openclaw/node/bin/node /var/lib/pai-codex/npm/node_modules/@openai/codex/bin/codex.js";
/// The wrapper before #9646 gave Codex a namespace: still this installer's,
/// so a round has the one-shot write [`WRAPPER_TEXT`] over it. Its bytes
/// are what that build wrote, kept as they were ("with OpenClaw on"
/// included): `tap_install::wrapper_ours` matches byte for byte.
pub const OLD_WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: Codex on the lamp, installed on the app's tap only (#9646; lampOS/docs/install.md, "Codex and Claude Code on
# the lamp"). Written by lamp-update. It runs as its caller (lampos) on the lamp's model route, lamp-cloud's local
# forwarder, given only the forwarder's local token, in its environment; its config names no key.
T=$(cat /var/lib/lampos-cloud/hermes-token 2>/dev/null) && [ -n "$T" ] || {
  echo "codex: no forwarder token at /var/lib/lampos-cloud/hermes-token; lamp-cloud makes it with OpenClaw on" >&2
  exit 1
}
export LAMP_HERMES_TOKEN="$T" CODEX_HOME=/var/lib/lampos-codex/home PATH="/var/lib/lampos-openclaw/node/bin:$PATH"
unset T OPENAI_API_KEY
exec /var/lib/lampos-openclaw/node/bin/node /var/lib/lampos-codex/npm/node_modules/@openai/codex/bin/codex.js "$@"
"#;

/// Codex, as [`crate::tap_install`] installs it.
pub const ENGINE: Engine = Engine {
    name: NAME,
    title: "Codex",
    switch: SWITCH,
    record: "codex-install.json",
    ask: "codex-ask.json",
    lock: "codex.lock",
    place: PLACE,
    prefix: PREFIX,
    home: HOME,
    work: WORK,
    package: "@openai/codex",
    version: VERSION,
    pins: &[
        Pin {
            key: "node_modules/@openai/codex",
            version: VERSION,
            url: "https://registry.npmjs.org/@openai/codex/-/codex-0.174.0.tgz",
            integrity: "sha512-lPOTUPn9688OtXstkfYbllzTrvOjdQQO5n6Z9k6+H6R4G8Yn6ZIJULBlDoDCEmZkQkRhJB0eohT2i7PjjYjxTQ==",
        },
        Pin {
            key: "node_modules/@openai/codex-linux-arm64",
            version: "0.174.0-linux-arm64",
            url: "https://registry.npmjs.org/@openai/codex/-/codex-0.174.0-linux-arm64.tgz",
            integrity: "sha512-CtIXduWiXm0+Nx1W2KAb0dtgs7WFm5acm8Je/eVqLbVqLIqmRCGZh9kMlGo66Uq+55SudhPpwjSTIeFBe/cmzw==",
        },
    ],
    manifest: MANIFEST,
    lockfile: LOCKFILE,
    lockfile_sha256: LOCKFILE_SHA256,
    binary: None,
    wrapper: WRAPPER,
    wrapper_text: WRAPPER_TEXT,
    // Build 21365 changed a comment. Accept its exact bytes during refresh.
    old_wrappers: &[
        OLD_WRAPPER_TEXT,
        include_str!("../tests/fixtures/21233/codex.fixture"),
        include_str!("tap_install/codex-21365.sh"),
    ],
    ns: NS,
    token_env: "PAI_HERMES_TOKEN",
    reads: crate::openclaw_install::NODE_DIR,
    run_lines: RUN_LINES,
    program: PROGRAM,
    guidance: "AGENTS.md",
    config: &[(CONFIG, CONFIG_TEXT)],
    seeds: &[],
    // A floor, not a measure: on a lamp the install took 392 MiB of
    // /var/lib, the switch off freeing all of it (n=1, MEASURE lines of
    // ~/lamp-rows/agent-builder/kit-9646/row-AR-1213d-kai.log, 13 Dec), and
    // npm's cache holds its tarball until npm ci ends.
    needs_free_kb: 2 * 1024 * 1024,
};

/// Its turn in Harness's one-shot, for the watch
/// ([`crate::hermes_schedule::carry_out_turns`]).
pub const TURN: Turn = Turn {
    name: "Codex",
    installing: |records| tap_install::installing(records, &ENGINE),
    stopped: |records, error, now_unix_ms| {
        tap_install::stopped(records, &ENGINE, error, now_unix_ms);
    },
};
