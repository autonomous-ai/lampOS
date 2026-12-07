//! Claude Code (Anthropic's CLI) on the lamp, installed only on the app's
//! tap (#9647 part 2; docs/install.md, "Codex and Claude Code on the
//! lamp"): the [`ENGINE`] [`crate::tap_install`] installs. [`SWITCH`] in
//! lamp-update's own unit, `tap` exactly, lets a tap install it; off by
//! default ([`PRODUCT_DEFAULT`]), and never installed by a round on its own.
//!
//! The npm package `@anthropic-ai/claude-code` [`VERSION`] and its
//! linux-arm64 build from [`LOCKFILE`]. With no install scripts run, the
//! package's own `bin/claude.exe` stays its placeholder (its postinstall
//! would copy the native binary over it), so [`WRAPPER_TEXT`] runs the
//! native `claude` of the linux-arm64 build itself. Its model route is in
//! the wrapper's environment only: `ANTHROPIC_BASE_URL` the lamp's
//! forwarder (whose `/v1/deepseek/v1/messages` is #9647 part 1) and
//! `ANTHROPIC_AUTH_TOKEN` the forwarder's local token; telemetry, error
//! reports, the auto-updater and all nonessential traffic off; the
//! onboarding done ([`SEED`]), so a first run asks nothing.
use crate::{
    hermes_install::Turn,
    tap_install::{self, Engine, Pin},
};

/// The switch, in lamp-update's own unit: `tap` exactly lets the app's tap
/// install Claude Code; any other value, or none, is off.
pub const SWITCH: &str = "LAMP_CLAUDE_ON_LAMP";
/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// Claude Code's name among the engines, as the app reads it and Harness's id.
pub const NAME: &str = "claude";
/// The pinned version (npm's latest on 7 Dec).
pub const VERSION: &str = "2.1.337";
/// Claude Code's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/lampos-claude";
/// Its npm folder.
pub const PREFIX: &str = "/var/lib/lampos-claude/npm";
/// Its `CLAUDE_CONFIG_DIR`.
pub const HOME: &str = "/var/lib/lampos-claude/home";
/// Its state file there, written once with [`SEED_TEXT`], `lampos`'s.
pub const SEED: &str = "/var/lib/lampos-claude/home/.claude.json";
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

/// [`WRAPPER`]: reads the forwarder's token, fails closed without it, and
/// runs the native `claude` with the lamp's model route in its environment.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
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
    package: "@anthropic-ai/claude-code",
    version: VERSION,
    pins: [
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
    wrapper: WRAPPER,
    wrapper_text: WRAPPER_TEXT,
    config: &[],
    seeds: &[(SEED, SEED_TEXT)],
    // The linux-arm64 build unpacks to 411 MB (and its musl twin, if npm
    // puts that in too). Not measured on a lamp yet: 2 GiB.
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
