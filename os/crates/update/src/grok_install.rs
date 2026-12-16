//! Grok (xAI's Grok Build CLI) on the lamp, installed only on the app's tap
//! (#10734; docs/install.md, "Grok on the lamp"): the [`ENGINE`]
//! [`crate::tap_install`] installs, as Gemini CLI (#10676), with no switch
//! of its own (the owner's no-new-flags rule, #10584): the person's tap in
//! the app is its one gate (with OpenClaw on, as for every tap agent), and
//! no round installs it on its own ([`PRODUCT_DEFAULT`]).
//!
//! No npm package: one prebuilt, statically linked linux-aarch64 binary,
//! [`VERSION`], from xAI's own download place ([`BINARY`]). xAI publishes
//! no checksum or signature for it, so this build pins its size and a
//! SHA-256 of our own ([`SHA256`], where and when it was taken said there):
//! any other bytes are taken out and the install fails `pin_mismatch`. It
//! runs only inside its namespace ([`NS`], built as Hermes's gateway's:
//! [`crate::tap_install::ns_text`]) and signs in through the lamp's
//! forwarder as Codex does, with no personal key and no xAI key: its
//! namespace reads lamp-cloud's forwarder token before `/var/lib` is hidden
//! and gives it as `LAMP_HERMES_TOKEN` alone
//! ([`crate::tap_install::Engine::token_env`]), which its config's one
//! model names (`env_key`, [`CONFIG_TEXT`]). It is never put in
//! `XAI_API_KEY`: Grok sends that key to xAI (its global fallback and its
//! model-list fetch), so the namespace unsets it ([`RUN_LINES`]). Through
//! the forwarder the model is DeepSeek's: Grok is the harness only.
use crate::{
    hermes_install::Turn,
    tap_install::{self, Binary, Engine},
};

/// Never on by a product lamp's own default: only a tap installs it.
pub const PRODUCT_DEFAULT: bool = false;
/// Grok's name among the engines, as the app reads it: also its command.
pub const NAME: &str = "grok";
/// The pinned version: Grok Build 1.0.98, built 1 Dec 2026 (the stable
/// channel was at 1.0.112 on 15 Dec, with releases almost daily).
pub const VERSION: &str = "1.0.98";
/// Grok's folder, `lampos`'s, 0700.
pub const PLACE: &str = "/var/lib/lampos-grok";
/// The folder its binary is kept in.
pub const BIN: &str = "/var/lib/lampos-grok/bin";
/// The work root: each spoken turn's fresh folder in it, the one folder of
/// it the namespace shows read-write, for that turn
/// ([`crate::tap_install::Engine::work`]).
pub const WORK: &str = "/var/lib/lampos-grok/work";
/// Its `HOME` and `GROK_HOME` (a fresh tmpfs each run).
pub const HOME: &str = "/var/lib/lampos-grok/home";
/// Its config, root's, 0644.
pub const CONFIG: &str = "/var/lib/lampos-grok/home/config.toml";
/// The `grok` lamp-tasks and Harness find on `lampos`'s login `PATH`.
pub const WRAPPER: &str = "/usr/local/bin/grok";
/// Where the binary is fetched: xAI's own, as its installer
/// (`https://x.ai/cli/install.sh`) fetches it.
pub const URL: &str = "https://x.ai/cli/grok-1.0.98-linux-aarch64";
/// [`URL`]'s SHA-256, our own: no upstream checksum is published (`.sha256`
/// and `.sig` are 404). Taken on the Mac Studio (172.168.20.101) at
/// 2026-12-15T08:24:06Z, from [`URL`] and from its mirror
/// `https://storage.googleapis.com/grok-build-public-artifacts/cli/grok-1.0.98-linux-aarch64`,
/// both the same 179,488,168 bytes (Last-Modified 1 Dec 2026 04:35:42 GMT,
/// the mirror's md5 `ck2nNqmhg0xfxGRvIuWycQ==` as its ETag); the file is
/// kept there in `~/grok-pin`. A new [`VERSION`] needs a new hash taken the
/// same way.
pub const SHA256: &str = "3b8c74a2131245730738765e2a15699f594f067e74cfd4121352062cd4915a20";
/// [`URL`]'s size in bytes.
pub const BYTES: u64 = 179_488_168;
/// The binary as it is kept, 0755: the program [`NS`] runs.
pub const FILE: &str = "/var/lib/lampos-grok/bin/grok-1.0.98-linux-aarch64";
/// The pinned binary ([`crate::tap_install::Binary`]).
pub const BINARY: Binary = Binary {
    url: URL,
    sha256: SHA256,
    bytes: BYTES,
    file: FILE,
};

/// [`CONFIG`]: one model, the lamp's forwarder's existing Chat Completions
/// route (`/v1/deepseek/chat/completions`, Bearer, the one Hermes uses),
/// its key named by `env_key` (the token is given only in the namespace's
/// environment, never in this file); auto-update and telemetry off.
/// DeepSeek's context behind the forwarder is about 128K tokens, so Grok
/// compacts by that rather than its 200K default for an unknown model.
///
/// The rest of Grok's own calls would go to another path or ask for another
/// model, and the forwarder refuses both (Kai 15 Dec, #10768: one 401 on
/// "another path", two 400 "only the model deepseek-flash"). So, each key
/// being in Grok 1.0.98's embedded config reference under the table shown:
/// - `[features]` off: `remote_fetch`, `model_list_refresh` (model-catalog
///   fetches), `title_refresh`, `turn_summary`, `session_recap`, `image_gen`;
/// - `[ui]` off: `prompt_suggestions`;
/// - `[models]` named `lamp`: `session_summary`, `prompt_suggestion`,
///   `image_description`, `web_search` (each defaults to an xAI model).
///
/// Which of these made the three refused requests is proven only by a ROW.
pub const CONFIG_TEXT: &str = r#"# lampOS: Grok on the lamp's model route (#10734). Written by lamp-update. No key is in it: the forwarder's local
# token is given by /usr/local/lib/lampos/grok-ns in LAMP_HERMES_TOKEN, named by env_key.
[models]
default = "lamp"
session_summary = "lamp"
prompt_suggestion = "lamp"
image_description = "lamp"
web_search = "lamp"

[model.lamp]
model = "deepseek-flash"
name = "DeepSeek (the lamp's forwarder)"
base_url = "http://127.0.0.1:7741/v1/deepseek"
api_backend = "chat_completions"
env_key = "LAMP_HERMES_TOKEN"
context_window = 128000

[cli]
auto_update = false

[features]
telemetry = false
remote_fetch = false
model_list_refresh = false
title_refresh = false
turn_summary = false
session_recap = false
image_gen = false

[ui]
prompt_suggestions = false
"#;

/// [`NS`], the namespace script [`WRAPPER`] runs
/// ([`crate::tap_install::ns_text`]), root's, 0755.
pub const NS: &str = "/usr/local/lib/lampos/grok-ns";
/// [`WRAPPER`]: [`NS`] in its own user, mount and PID namespace, as
/// Hermes's wrapper runs Hermes's, with no skill run's token or socket.
/// Its second line is lamp-tasks' `direct::FENCED_MARK`, as Codex's,
/// Claude Code's and Gemini CLI's.
pub const WRAPPER_TEXT: &str = r#"#!/bin/sh
# lampOS: grok in its own namespace for lamp-tasks' direct runs (#9646 #9647). Written by lamp-update.
# Installed on the app's tap only (#10734; os/docs/install.md, "Grok on the lamp"). Grok runs as its caller (lampos)
# only inside /usr/local/lib/lampos/grok-ns, its own user, mount and PID namespace, as Hermes's: it sees its own folder,
# lamp-tasks' work folder and the skills, and reaches the lamp only through skill-start and the sockets Hermes's gateway
# shows. It signs in through the lamp's forwarder with the token its namespace gives it, never an xAI key.
unset LAMP_CONTROL_TOKEN LAMP_CONTROL_SOCKET LAMP_NS_NET
exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/lampos/grok-ns "$@"
"#;
/// What [`NS`] runs Grok with: [`HOME`] as `GROK_HOME` (so [`CONFIG`] is
/// its config), telemetry, auto-update and its cross-session memory off,
/// and no xAI key: `XAI_API_KEY` (and its old name `GROK_CODE_XAI_API_KEY`)
/// unset, as Grok would send it to xAI.
pub const RUN_LINES: &str = "export GROK_HOME=/var/lib/lampos-grok/home GROK_TELEMETRY_ENABLED=false GROK_DISABLE_AUTOUPDATER=1 GROK_MEMORY=0\nunset XAI_API_KEY GROK_CODE_XAI_API_KEY\n";

/// Grok, as [`crate::tap_install`] installs it.
pub const ENGINE: Engine = Engine {
    name: NAME,
    title: "Grok",
    // No switch (#10584): a tap alone installs it (tap_install::switched_on).
    switch: "",
    record: "grok-install.json",
    ask: "grok-ask.json",
    lock: "grok.lock",
    place: PLACE,
    prefix: BIN,
    home: HOME,
    work: WORK,
    // A binary, not npm: no package, pins or lockfile.
    package: "",
    version: VERSION,
    pins: &[],
    manifest: "",
    lockfile: "",
    lockfile_sha256: "",
    binary: Some(BINARY),
    wrapper: WRAPPER,
    wrapper_text: WRAPPER_TEXT,
    old_wrappers: &[],
    ns: NS,
    token_env: crate::hermes_install::TOKEN_ENV,
    // A static binary: no Node or other folder shown.
    reads: "",
    run_lines: RUN_LINES,
    program: FILE,
    // Read from its `GROK_HOME`, as Codex's `AGENTS.md` from its `CODEX_HOME`.
    guidance: "AGENTS.md",
    config: &[(CONFIG, CONFIG_TEXT)],
    seeds: &[],
    // A floor, not a measure, as the other tap agents': the binary is
    // 179,488,168 B (171 MiB), fetched beside its kept name before the
    // rename; not yet measured on a lamp (#10734).
    needs_free_kb: 2 * 1024 * 1024,
};

/// Its turn in Harness's one-shot, for the watch
/// ([`crate::hermes_schedule::carry_out_turns`]).
pub const TURN: Turn = Turn {
    name: "Grok",
    installing: |records| tap_install::installing(records, &ENGINE),
    stopped: |records, error, now_unix_ms| {
        tap_install::stopped(records, &ENGINE, error, now_unix_ms);
    },
};
