//! Claude Code (Anthropic's CLI) on the lamp, installed only on the app's
//! tap (#9647 part 2; docs/install.md, "Codex and Claude Code on the
//! lamp"): the [`ENGINE`] [`crate::tap_install`] installs. [`SWITCH`] in
//! lamp-update's environment or its carried switch file, `tap` exactly, lets a tap install it; off by
//! default ([`PRODUCT_DEFAULT`]), and never installed by a round on its own.
//!
//! The npm package `@anthropic-ai/claude-code` [`VERSION`] and its
//! linux-arm64 build from [`LOCKFILE`]. With no install scripts run, the
//! package's own `bin/claude.exe` stays its placeholder (its postinstall
//! would copy the native binary over it), so [`PROGRAM`] is the
//! native `claude` of the linux-arm64 build itself, only inside its
//! namespace ([`NS`], built as Hermes's gateway's:
//! [`crate::tap_install::ns_text`]). Its model route is in that
//! namespace's environment only: `ANTHROPIC_BASE_URL` the lamp's
//! forwarder (whose `/v1/deepseek/v1/messages` is #9647 part 1) and
//! `ANTHROPIC_AUTH_TOKEN` the forwarder's local token; telemetry, error
//! reports, the auto-updater and all nonessential traffic off; the
//! onboarding done ([`SEED`]), so a first run asks nothing.
use crate::{
    hermes_install::Turn,
    tap_install::{self, Engine, Pin},
};

/// The switch, in lamp-update's environment or its carried switch file
/// (crate::switches::update_switches): `tap` exactly lets the app's tap
/// install Claude Code; any other value, or none, is off.
pub const SWITCH: &str = "LAMP_CLAUDE_ON_LAMP";
/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// Claude Code's name among the engines, as the app reads it and Harness's id.
pub const NAME: &str = "claude";
/// The pinned version (npm's latest on 7 Dec).
pub const VERSION: &str = "2.1.337";
/// Claude Code's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/pai-claude";
/// Its npm folder.
pub const PREFIX: &str = "/var/lib/pai-claude/npm";
/// The work root: each spoken turn's fresh folder in it, the one folder of
/// it the namespace shows read-write, for that turn
/// ([`crate::tap_install::Engine::work`]).
pub const WORK: &str = "/var/lib/pai-claude/work";
/// Its `CLAUDE_CONFIG_DIR`.
pub const HOME: &str = "/var/lib/pai-claude/home";
/// Its state file there, written fresh with [`SEED_TEXT`] into each run's
/// home by the namespace, writable, gone when the run ends.
pub const SEED: &str = "/var/lib/pai-claude/home/.claude.json";
/// The onboarding marked done, so a first run asks nothing.
pub const SEED_TEXT: &str = "{\"hasCompletedOnboarding\":true}\n";
/// The `claude` Harness finds on `lampos`'s login `PATH`.
pub const WRAPPER: &str = "/usr/local/bin/claude";
/// The npm project.
pub const MANIFEST: &str = include_str!("../claude/package.json");
/// Its lockfile (see [`Engine::lockfile`]).
pub const LOCKFILE: &str = include_str!("../claude/package-lock.json");
/// [`LOCKFILE`]'s SHA-256.
pub const LOCKFILE_SHA256: &str =
    "6d9ff31b777f9372d9f4873342486642aa6ffd2c576304fb11e17428d75eca1b";

/// [`NS`], the namespace script [`WRAPPER`] runs
/// ([`crate::tap_install::ns_text`]), root's, 0755.
pub const NS: &str = "/usr/local/lib/pai/claude-ns";
/// [`WRAPPER`]: [`NS`] in its own user, mount and PID namespace, as
/// Hermes's wrapper runs Hermes's, with no skill run's token or socket.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: claude in its own namespace for pai-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (lampOS/docs/install.md, "Codex and Claude Code on the lamp"). Claude Code runs as its
# caller (lampos) only inside /usr/local/lib/pai/claude-ns, its own user, mount and PID namespace, as Hermes's: it sees
# its own folder, pai-tasks' work folder and the skills, reaches the lamp only through skill-start and the sockets
# Hermes's gateway shows, and is given only pai-cloud's forwarder token. It is never run any other way.
unset PAI_CONTROL_TOKEN PAI_CONTROL_SOCKET PAI_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/pai/claude-ns "$@"
"#;
/// The longest a Bash command of Claude Code's may run, in ms: 30 min,
/// over a make's own most (pai-tasks' `skill_make::MOST_WITHIN`,
/// 10 min), so Claude Code never cuts a skill's run or make short itself.
pub const BASH_TIMEOUT_MS: u64 = 30 * 60 * 1000;
/// What [`NS`] runs Claude Code with, after the forwarder's token is
/// given as `ANTHROPIC_AUTH_TOKEN`: the lamp's model route, its own
/// `CLAUDE_CONFIG_DIR`, no telemetry, error reports, auto-updater or
/// nonessential traffic, and [`BASH_TIMEOUT_MS`].
pub const RUN_LINES: &str = "export ANTHROPIC_BASE_URL=http://127.0.0.1:7741/v1/deepseek ANTHROPIC_MODEL=deepseek-flash ANTHROPIC_DEFAULT_HAIKU_MODEL=deepseek-flash CLAUDE_CONFIG_DIR=/var/lib/pai-claude/home DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 BASH_DEFAULT_TIMEOUT_MS=1800000 BASH_MAX_TIMEOUT_MS=1800000\nunset ANTHROPIC_API_KEY\n";
/// Claude Code's native program, run by [`NS`].
pub const PROGRAM: &str =
    "/var/lib/pai-claude/npm/node_modules/@anthropic-ai/claude-code-linux-arm64/claude";
/// The wrapper before #9647 gave Claude Code a namespace: still this
/// installer's, so a round has the one-shot write [`WRAPPER_TEXT`] over it.
/// Its bytes are what that build wrote, kept as they were ("with OpenClaw
/// on" included): `tap_install::wrapper_ours` matches byte for byte.
pub const OLD_WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: Claude Code on the lamp, installed on the app's tap only (#9647; lampOS/docs/install.md, "Codex and Claude
# Code on the lamp"). Written by lamp-update. It runs as its caller (lampos) on the lamp's model route, lamp-cloud's
# local forwarder, given only the forwarder's local token, in its environment; no file it reads names a key.
T=$(cat /var/lib/lampos-cloud/hermes-token 2>/dev/null) && [ -n "$T" ] || {
  echo "claude: no forwarder token at /var/lib/lampos-cloud/hermes-token; lamp-cloud makes it with OpenClaw on" >&2
  exit 1
}
export ANTHROPIC_BASE_URL=http://127.0.0.1:7741/v1/deepseek ANTHROPIC_AUTH_TOKEN="$T" ANTHROPIC_MODEL=deepseek-flash ANTHROPIC_DEFAULT_HAIKU_MODEL=deepseek-flash CLAUDE_CONFIG_DIR=/var/lib/lampos-claude/home DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
unset T ANTHROPIC_API_KEY
exec /var/lib/lampos-claude/npm/node_modules/@anthropic-ai/claude-code-linux-arm64/claude "$@"
"#;

/// Claude Code, as [`crate::tap_install`] installs it.
pub const ENGINE: Engine = Engine {
    name: NAME,
    title: "Claude Code",
    switch: SWITCH,
    record: "claude-install.json",
    ask: "claude-ask.json",
    lock: "claude.lock",
    place: PLACE,
    prefix: PREFIX,
    home: HOME,
    work: WORK,
    package: "@anthropic-ai/claude-code",
    version: VERSION,
    pins: &[
        Pin {
            key: "node_modules/@anthropic-ai/claude-code",
            version: VERSION,
            url: "https://registry.npmjs.org/@anthropic-ai/claude-code/-/claude-code-2.1.337.tgz",
            integrity: "sha512-JuH7xI6IzMtpOGblBFQMN9kAWw9WHT5HV8qkg2ITNAjV/57NdLyGASQAfm01lNDl5tnRcP1DHnB+m+sVmQ4GCw==",
        },
        Pin {
            key: "node_modules/@anthropic-ai/claude-code-linux-arm64",
            version: VERSION,
            url: "https://registry.npmjs.org/@anthropic-ai/claude-code-linux-arm64/-/claude-code-linux-arm64-2.1.337.tgz",
            integrity: "sha512-qsDicYqT3y0KDVh2mIJ0fqRDC/We1cHG9dPAEcL4lf0VqnETKIQT1BBePi0VzP75EbcROI0sZckPNVsDKIn2Mg==",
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
        include_str!("../tests/fixtures/21233/claude.fixture"),
        include_str!("tap_install/claude-21365.sh"),
    ],
    ns: NS,
    token_env: "ANTHROPIC_AUTH_TOKEN",
    reads: "",
    run_lines: RUN_LINES,
    program: PROGRAM,
    guidance: "CLAUDE.md",
    config: &[],
    seeds: &[(SEED, SEED_TEXT)],
    // A floor, not a measure: on a lamp the install took 773 MiB of
    // /var/lib, the linux-arm64 build and its musl twin both, the switch off
    // freeing all of it (n=1, MEASURE lines of
    // ~/lamp-rows/agent-builder/kit-9646/row-AR-1213d-kai.log, 13 Dec).
    needs_free_kb: 2 * 1024 * 1024,
};

/// Its turn in Harness's one-shot, for the watch
/// ([`crate::hermes_schedule::carry_out_turns`]).
pub const TURN: Turn = Turn {
    name: "Claude Code",
    installing: |records| tap_install::installing(records, &ENGINE),
    stopped: |records, error, now_unix_ms| {
        tap_install::stopped(records, &ENGINE, error, now_unix_ms);
    },
};
