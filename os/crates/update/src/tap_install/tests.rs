use super::*;
use crate::{
    claude_install, codex_install, engines, gemini_install, grok_install, judge::UnitState,
    opencode_install,
};
use std::{cell::RefCell, path::PathBuf};

/// What a round asked systemd, in order: Harness's one-shot started in
/// `asked`, the reloads and units started in `units`.
#[derive(Default)]
struct Fake {
    asked: Vec<&'static str>,
    units: Vec<String>,
}

impl Systemd for Fake {
    fn states(&mut self, _: &[String]) -> Result<Vec<UnitState>, String> {
        Ok(Vec::new())
    }
    fn self_recovery_ready(&mut self) -> Result<(), String> {
        unreachable!()
    }
    fn reload(&mut self) -> Result<(), String> {
        self.units.push("reload".to_owned());
        Ok(())
    }
    fn start_unit(&mut self, unit: &str) -> Result<(), String> {
        self.units.push(format!("start {unit}"));
        Ok(())
    }
    fn restart(&mut self, _: &str) -> Result<(), String> {
        unreachable!()
    }
    fn last_line(&mut self, _: &str) -> Option<String> {
        unreachable!()
    }
    fn harness_unit_properties(&mut self) -> Result<String, String> {
        Ok("Id=lamp-update-harness.service\n\
            LoadState=loaded\n\
            FragmentPath=/etc/systemd/system/lamp-update-harness.service\n\
            DropInPaths=\n\
            UnitFileState=static\n"
            .to_owned())
    }
    fn start_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("start");
        Ok(())
    }
}

/// A lamp: its root with the folders an install writes in, lamp-update's
/// records, memory to spare and OpenClaw's Node.
struct Lamp {
    root: tempfile::TempDir,
}

impl Lamp {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for folder in [
            "var/lib/lampos-update",
            "usr/local/bin",
            "etc/systemd/system",
            "proc",
            "var/lib/pai-openclaw/node/bin",
        ] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        fs::write(
            root.path().join("proc/meminfo"),
            "MemTotal: 6000000 kB\nMemAvailable: 4000000 kB\n",
        )
        .unwrap();
        let lamp = Self { root };
        lamp.node(true);
        lamp
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn records(&self) -> PathBuf {
        self.root().join("var/lib/lampos-update")
    }

    fn at(&self, path: &str) -> PathBuf {
        on(self.root(), path)
    }

    fn node(&self, there: bool) {
        for path in [openclaw_install::NODE, openclaw_install::NPM] {
            if there {
                fs::write(self.at(path), "").unwrap();
            } else {
                let _ = fs::remove_file(self.at(path));
            }
        }
    }
}

/// What the fake `curl` writes for a binary engine: [`GROK`]'s pin.
const GROK_BYTES: &[u8] = b"grok\n";

/// Grok (#10734) with its binary pinned to [`GROK_BYTES`]: the real pin is
/// a 171 MiB file no test fetches. Everything else is Grok's own.
static GROK: Engine = Engine {
    binary: Some(Binary {
        sha256: "766a6033a2ce2b0a42dec23d7cd7959e4f0412b55333b54d123c863dfa49679b",
        bytes: GROK_BYTES.len() as u64,
        ..grok_install::BINARY
    }),
    ..grok_install::ENGINE
};

/// [`ENGINES`] as an install test runs them: Grok as [`GROK`].
fn engines() -> [&'static Engine; 5] {
    ENGINES.map(|engine| {
        if engine.binary.is_some() {
            &GROK
        } else {
            engine
        }
    })
}

/// The step that puts the agent's program there: `npm ci`, or a binary's
/// fetch.
fn step_argv(engine: &Engine) -> Vec<String> {
    match &engine.binary {
        Some(binary) => fetch_argv(engine, binary),
        None => npm_ci_argv(engine),
    }
}

/// A runner as the lamp's: `lampos` there, `df` saying `free` KiB, and
/// `npm ci` putting each pin's `package.json` at `version_of(pin)` (none:
/// npm fails); a binary's `curl` writing [`GROK_BYTES`] (`pinned`), else
/// the given text's bytes (none: curl fails). Every command is kept.
fn runner<'a>(
    lamp: &'a Lamp,
    engine: &'a Engine,
    free: u64,
    ran: &'a RefCell<Vec<Vec<String>>>,
    npm_gives: Option<&'a str>,
) -> impl FnMut(&[String]) -> Result<String, String> + 'a {
    move |argv: &[String]| {
        ran.borrow_mut().push(argv.to_vec());
        match argv[0].as_str() {
            // The test's own ids, so the install's fchown works unprivileged.
            "id" if argv[1] == "-u" => Ok(format!("{}\n", rustix::process::getuid().as_raw())),
            "id" => Ok(format!("{}\n", rustix::process::getgid().as_raw())),
            "df" => Ok(format!(
                "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/root 9 9 {free} 1% /var/lib\n"
            )),
            "chown" => Ok(String::new()),
            "runuser" if engine.binary.is_some() && argv == step_argv(engine) => {
                let Some(given) = npm_gives else {
                    return Err("curl: (22) The requested URL returned error: 404".to_owned());
                };
                let out = &argv[argv.iter().position(|arg| arg == "-o").unwrap() + 1];
                let bytes = if given == "pinned" {
                    GROK_BYTES
                } else {
                    given.as_bytes()
                };
                fs::write(lamp.at(out), bytes).unwrap();
                Ok(String::new())
            }
            "runuser" if argv == npm_ci_argv(engine) => {
                let Some(given) = npm_gives else {
                    return Err("npm ci ended with 1".to_owned());
                };
                fs::create_dir_all(lamp.at(&engine.cache())).unwrap();
                for pin in engine.pins {
                    let version = if given == "pinned" {
                        pin.version
                    } else {
                        given
                    };
                    let folder = lamp.at(&format!("{}/{}", engine.prefix, pin.key));
                    fs::create_dir_all(&folder).unwrap();
                    fs::write(
                        folder.join("package.json"),
                        format!("{{\"version\":\"{version}\"}}"),
                    )
                    .unwrap();
                }
                Ok(String::new())
            }
            _ => Err(format!("unexpected: {argv:?}")),
        }
    }
}

fn quiet() -> impl FnMut(&str) {
    |_: &str| {}
}

fn round(lamp: &Lamp, engine: &Engine, asked: bool, systemd: &mut Fake) -> Option<TapInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        engine,
        asked,
        Shown::default(),
        systemd,
        1_000,
        Ok(if asked {
            Window::Asked
        } else {
            Window::Reached
        }),
        &mut quiet(),
    )
}

fn one_shot(
    lamp: &Lamp,
    engine: &Engine,
    free: u64,
    npm_gives: Option<&str>,
) -> (Option<TapInstall>, Vec<Vec<String>>) {
    let ran = RefCell::new(Vec::new());
    let said = {
        let mut run = runner(lamp, engine, free, &ran, npm_gives);
        install_now(
            lamp.root(),
            &lamp.records(),
            engine,
            &mut run,
            &mut || 2_000,
            &mut quiet(),
        )
        .unwrap()
    };
    (said, ran.into_inner())
}

const PLENTY: u64 = 8 * 1024 * 1024;

/// #9646, #9647: a round with no tap never installs the agent, whatever
/// it finds: it says `absent` and asks nothing; a tap asks the one-shot
/// (its ask written, the record `installing`, the unit started), and the
/// one-shot puts in the pinned tree, its config and its wrapper, recorded
/// `installed` with the pin's version.
#[test]
fn a_tap_installs_and_a_round_alone_never_does() {
    for engine in engines() {
        let lamp = Lamp::new();
        let mut systemd = Fake::default();
        let said = round(&lamp, engine, false, &mut systemd).unwrap();
        assert_eq!(said.install, "absent", "{}", engine.name);
        assert!(systemd.asked.is_empty(), "{:?}", systemd.asked);
        assert!(!lamp.records().join(engine.ask).exists());
        // Again, not asked: nothing written again, nothing started.
        assert_eq!(round(&lamp, engine, false, &mut systemd), None);
        assert!(systemd.asked.is_empty());
        // The one-shot with no ask: nothing.
        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert_eq!(said, None);
        assert!(ran.is_empty(), "{ran:?}");

        // A tap.
        let said = round(&lamp, engine, true, &mut systemd).unwrap();
        assert_eq!(said.install, "installing");
        assert!(systemd.asked.ends_with(&["start"]), "{:?}", systemd.asked);
        assert!(lamp.records().join(engine.ask).exists());
        // Under way: the next round leaves it alone, tap or not.
        assert_eq!(round(&lamp, engine, true, &mut systemd), None);

        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        let said = said.unwrap();
        assert_eq!(
            (said.install.as_str(), said.version.as_deref()),
            ("installed", Some(engine.version))
        );
        assert!(said.check());
        assert!(ran.contains(&step_argv(engine)), "{ran:?}");
        assert!(!lamp.records().join(engine.ask).exists());
        assert!(present(lamp.root(), engine, Shown::default()));
        assert_eq!(
            fs::read_to_string(lamp.at(engine.wrapper)).unwrap(),
            engine.wrapper_text
        );
        // npm's cache freed once npm ci ended.
        assert!(!lamp.at(&engine.cache()).exists());
        // A round after: there, as recorded; nothing asked.
        let starts = systemd.asked.len();
        assert_eq!(round(&lamp, engine, false, &mut systemd), None);
        assert_eq!(systemd.asked.len(), starts);
    }
}

/// The switch: `tap` exactly; `on`, `off`, anything else or none is off.
/// Neither is on by the build's own default (unset, no carried file); the
/// product's lamp-update unit and its carried switch file set each `tap`
/// (#9646, #9647, after their ROW; crate::switches has the file's test).
#[test]
fn the_switch_is_tap_exactly_and_off_by_default() {
    use std::ffi::OsStr;
    let root = tempfile::tempdir().unwrap();
    let on = |value: Option<&str>| {
        crate::switches::update_switch_is(root.path(), "PAI_X", value.map(OsStr::new), TAP)
    };
    assert!(on(Some("tap")));
    for value in [None, Some("on"), Some("off"), Some("TAP"), Some("")] {
        assert!(!on(value), "{value:?}");
    }
    const {
        assert!(
            !codex_install::PRODUCT_DEFAULT
                && !claude_install::PRODUCT_DEFAULT
                && !gemini_install::PRODUCT_DEFAULT
                && !grok_install::PRODUCT_DEFAULT
                && !opencode_install::PRODUCT_DEFAULT
        )
    };
    assert_eq!(codex_install::SWITCH, "LAMP_CODEX_ON_LAMP");
    assert_eq!(claude_install::SWITCH, "LAMP_CLAUDE_ON_LAMP");
    // Gemini CLI has no switch (#10676, #10584): always on as far as a
    // switch goes, so the person's tap alone installs it.
    assert_eq!(gemini_install::ENGINE.switch, "");
    // Nor has Grok (#10734).
    assert_eq!(grok_install::ENGINE.switch, "");
    assert_eq!(opencode_install::ENGINE.switch, "");
    assert_eq!(switched_on([false; 5]), [false, false, true, true, true]);
    assert_eq!(
        switched_on([true, false, false, false, false]),
        [true, false, true, true, true]
    );
    // The product's lamp-update unit sets each `tap` exactly once and names
    // it in no other line.
    let unit = include_str!("../../../../deploy/product/lamp-update.service");
    assert!(!unit.contains("GEMINI") && !unit.contains("GROK"));
    assert!(!unit.contains("OPENCODE"));
    for engine in ENGINES.into_iter().filter(|e| !e.switch.is_empty()) {
        let set = format!("Environment={}={TAP}", engine.switch);
        assert_eq!(unit.lines().filter(|line| *line == set).count(), 1, "{set}");
        assert_eq!(
            unit.lines()
                .filter(|line| !line.starts_with('#') && line.contains(engine.switch))
                .count(),
            1,
            "{}",
            engine.switch
        );
    }
}

/// The switch off: anything an install left (its wrapper, its folder) is
/// taken out by the one-shot, asked to remove, and its folder whole with
/// it, so the disk is freed; the record goes too. Nothing there: nothing
/// started, the record and ask taken away.
#[test]
fn the_switch_off_takes_the_agent_out_and_frees_its_folder() {
    for engine in engines() {
        let lamp = Lamp::new();
        let mut systemd = Fake::default();
        round(&lamp, engine, true, &mut systemd);
        one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert!(present(lamp.root(), engine, Shown::default()));

        assert!(after_round_off(
            lamp.root(),
            &lamp.records(),
            engine,
            &mut systemd,
            &mut quiet()
        ));
        assert!(systemd.asked.ends_with(&["start"]));
        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert_eq!(said, None);
        assert!(ran.is_empty(), "{ran:?}");
        assert!(!lamp.at(engine.wrapper).exists());
        assert!(
            !lamp.at(engine.ns).exists(),
            "the namespace script goes too"
        );
        assert!(!lamp.at(engine.place).exists());
        assert!(!lamp.records().join(engine.record).exists());
        assert!(!lamp.records().join(engine.ask).exists());

        // Nothing left: nothing started.
        let starts = systemd.asked.len();
        fs::write(lamp.records().join(engine.record), b"{}").unwrap();
        assert!(!after_round_off(
            lamp.root(),
            &lamp.records(),
            engine,
            &mut systemd,
            &mut quiet()
        ));
        assert_eq!(systemd.asked.len(), starts);
        assert!(!lamp.records().join(engine.record).exists());
    }
}

/// Each failure is recorded with its code, its wrapper never left for
/// Harness to find: no Node of OpenClaw's (`no_node`, before anything is
/// fetched), too little disk, npm ci failing, a package not at its pin.
#[test]
fn a_failed_install_is_recorded_with_its_code_and_leaves_no_wrapper() {
    let engine = &codex_install::ENGINE;
    for (node, free, npm, error) in [
        (false, PLENTY, Some("pinned"), "no_node"),
        (true, 1024, Some("pinned"), "no_space"),
        (true, PLENTY, None, "installer"),
        (true, PLENTY, Some("0.1.0"), "version"),
    ] {
        let lamp = Lamp::new();
        lamp.node(node);
        round(&lamp, engine, true, &mut Fake::default());
        let (said, ran) = one_shot(&lamp, engine, free, npm);
        let said = said.unwrap();
        assert_eq!(
            (said.install.as_str(), said.error.as_deref()),
            ("failed", Some(error))
        );
        assert!(said.check());
        assert!(!lamp.at(engine.wrapper).exists(), "{error}");
        assert_eq!(
            ran.contains(&npm_ci_argv(engine)),
            matches!(error, "installer" | "version"),
            "{error}: {ran:?}"
        );
        // A failure waits for the next tap: a round alone asks nothing.
        let mut systemd = Fake::default();
        assert_eq!(round(&lamp, engine, false, &mut systemd), None);
        assert!(systemd.asked.is_empty());
        // A tap tries again at once.
        assert_eq!(
            round(&lamp, engine, true, &mut systemd).unwrap().install,
            "installing"
        );
    }
    // Too little memory.
    let lamp = Lamp::new();
    fs::write(lamp.at("/proc/meminfo"), "MemAvailable: 1000 kB\n").unwrap();
    round(&lamp, engine, true, &mut Fake::default());
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.error.as_deref(), Some("no_memory"));
}

/// The pins: each lockfile is the one shipped (its SHA-256), wants the
/// package at its version exactly, and gives each pin's tarball and
/// integrity; a lockfile another SHA-256 or another integrity is refused,
/// and an install with it fails `pin_mismatch` before npm runs.
#[test]
fn the_lockfiles_pin_each_package_by_its_integrity() {
    for engine in ENGINES.into_iter().filter(|e| e.binary.is_none()) {
        lockfile_pinned(engine, engine.lockfile, engine.lockfile_sha256).unwrap();
        assert_eq!(
            crate::manifest::sha256_hex(engine.lockfile.as_bytes()),
            engine.lockfile_sha256
        );
        let wants: serde_json::Value = serde_json::from_str(engine.manifest).unwrap();
        assert_eq!(
            wants["dependencies"],
            serde_json::json!({ engine.package: engine.version })
        );
        let other = engine
            .lockfile
            .replacen(engine.pins[1].integrity, "sha512-AAAA", 1);
        let sha = crate::manifest::sha256_hex(other.as_bytes());
        let refused = lockfile_pinned(engine, &other, &sha).unwrap_err();
        assert!(refused.contains(engine.pins[1].key), "{refused}");
        assert!(lockfile_pinned(engine, engine.lockfile, &sha).is_err());

        let lamp = Lamp::new();
        round(&lamp, engine, true, &mut Fake::default());
        let ran = RefCell::new(Vec::new());
        let said = {
            let mut run = runner(&lamp, engine, PLENTY, &ran, Some("pinned"));
            install_with(
                lamp.root(),
                &lamp.records(),
                engine,
                &mut run,
                &mut || 2_000,
                &mut quiet(),
                &sha,
            )
            .unwrap()
            .unwrap()
        };
        assert_eq!(said.error.as_deref(), Some("pin_mismatch"));
        assert!(!ran.borrow().contains(&npm_ci_argv(engine)));
    }
    assert_eq!(codex_install::VERSION, "0.174.0");
    assert_eq!(claude_install::VERSION, "2.1.337");
    assert_eq!(gemini_install::VERSION, "0.73.0");
    assert_eq!(opencode_install::VERSION, "1.19.6");
}

/// The model route: the lamp's forwarder, with the token only in the
/// namespace's environment, never in a file the install writes (Gemini
/// CLI's too, #10676, through the forwarder's route #10688); npm runs as
/// `lampos` with no install scripts, by OpenClaw's Node, bounded as a long
/// step.
#[test]
fn the_agents_run_on_the_forwarder_with_no_key_in_a_file() {
    let base = "http://127.0.0.1:7741/v1/deepseek";
    for engine in ENGINES {
        assert!(
            ns_text(engine, Shown::default()).contains(hermes_install::TOKEN),
            "{}",
            engine.name
        );
        assert!(!engine.wrapper_text.contains("hermes-token"));
        assert!(engine.wrapper_text.starts_with("#!/bin/sh\n"));
        assert!(engine.wrapper_text.ends_with("\"$@\"\n"));
        for (_, text) in engine.config.iter().chain(engine.seeds) {
            assert!(!text.contains("hermes-token"), "{text}");
        }
        let argv = step_argv(engine);
        assert_eq!(argv[..4], ["runuser", "-u", USER, "--"]);
        if engine.binary.is_none() {
            assert!(argv.contains(&"--ignore-scripts".to_owned()));
            assert!(argv.contains(&openclaw_install::NODE.to_owned()));
        }
        assert!(runs_long_step(&argv), "{}", engine.name);
        assert_eq!(install::bound_of(&argv), openclaw_install::LONG_STEP_WITHIN);
    }
    let codex = codex_install::CONFIG_TEXT;
    for line in [
        "model_provider = \"lampos\"",
        &format!("base_url = \"{base}\""),
        "wire_api = \"responses\"",
        "env_key = \"PAI_HERMES_TOKEN\"",
        "check_for_update_on_startup = false",
        "[analytics]\nenabled = false",
    ] {
        assert!(codex.contains(line), "{line}");
    }
    assert!(
        ns_text(&codex_install::ENGINE, Shown::default())
            .contains("\nPAI_HERMES_TOKEN=$T\nexport PAI_HERMES_TOKEN\nunset T\n")
    );
    let claude = ns_text(&claude_install::ENGINE, Shown::default());
    for word in [
        &format!("ANTHROPIC_BASE_URL={base} "),
        "\nANTHROPIC_AUTH_TOKEN=$T\nexport ANTHROPIC_AUTH_TOKEN\nunset T\n",
        "DISABLE_TELEMETRY=1",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
        "DISABLE_AUTOUPDATER=1",
        "\nunset ANTHROPIC_API_KEY\n",
    ] {
        assert!(claude.contains(word), "{word}");
    }
    // Gemini CLI (#10676): signs in through the lamp's forwarder (#10688),
    // its token read as Codex's and Claude Code's and given as
    // GEMINI_API_KEY, the forwarder its base URL; no other Google key. Its
    // user settings (root's, read-only) take the API key, compress at
    // 10% of the context, and turn off auto-update, its notice, usage
    // statistics and telemetry.
    let gemini = ns_text(&gemini_install::ENGINE, Shown::default());
    assert_eq!(gemini_install::ENGINE.token_env, "GEMINI_API_KEY");
    for word in [
        "fail \"no forwarder token at /var/lib/pai-cloud/hermes-token\"",
        "\nGEMINI_API_KEY=$T\nexport GEMINI_API_KEY\nunset T\n",
        &format!("export GOOGLE_GEMINI_BASE_URL={base} "),
        "\nunset GOOGLE_API_KEY GOOGLE_CLOUD_PROJECT GOOGLE_GENAI_USE_VERTEXAI\n",
    ] {
        assert!(gemini.contains(word), "{word}");
    }
    assert!(gemini.contains(" GEMINI_TELEMETRY_ENABLED=false "));
    let settings: serde_json::Value = serde_json::from_str(gemini_install::CONFIG_TEXT).unwrap();
    assert_eq!(
        settings,
        serde_json::json!({
            "general": {"enableAutoUpdate": false, "enableAutoUpdateNotification": false},
            "privacy": {"usageStatisticsEnabled": false},
            "telemetry": {"enabled": false},
            "security": {"auth": {"selectedType": "gemini-api-key"}},
            "model": {"compressionThreshold": 0.1},
        })
    );
    // Every tap agent's namespace reads the token, Gemini CLI's too.
    for engine in ENGINES {
        assert!(
            ns_text(engine, Shown::default())
                .contains("# the forwarder token before /var/lib is hidden, shows ")
        );
    }
    // OpenCode (#10733): the forwarder's chat route (Hermes's, no new one)
    // through its one provider, the token read as Codex's and given as
    // PAI_HERMES_TOKEN, named in its config only as `{env:…}`; its own
    // calls off the lamp turned off.
    let opencode = ns_text(&opencode_install::ENGINE, Shown::default());
    for word in [
        "fail \"no forwarder token at /var/lib/pai-cloud/hermes-token\"",
        "\nPAI_HERMES_TOKEN=$T\nexport PAI_HERMES_TOKEN\nunset T\n",
        &format!("export OPENCODE_CONFIG={} ", opencode_install::CONFIG),
        " OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_LSP_DOWNLOAD=1 OPENCODE_DISABLE_DEFAULT_PLUGINS=1 OPENCODE_DISABLE_CLAUDE_CODE=1 OPENCODE_DISABLE_EXTERNAL_SKILLS=1 OPENCODE_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS=1800000 npm_config_offline=true\n",
        "\nPWD=$(pwd -P) && export PWD || fail \"no folder for opencode\"\n",
        &format!(" {}", opencode_install::PROGRAM),
    ] {
        assert!(opencode.contains(word), "{word}");
    }
    let config: serde_json::Value = serde_json::from_str(opencode_install::CONFIG_TEXT).unwrap();
    assert_eq!(
        config["provider"]["lamp"]["options"],
        serde_json::json!({"baseURL": base, "apiKey": "{env:PAI_HERMES_TOKEN}"})
    );
    assert_eq!(
        config["provider"]["lamp"]["npm"],
        "@ai-sdk/openai-compatible"
    );
    assert_eq!(config["enabled_providers"], serde_json::json!(["lamp"]));
    assert_eq!(config["model"], "lamp/deepseek-flash");
    assert_eq!(config["small_model"], "lamp/deepseek-flash");
    assert_eq!(config["autoupdate"], false);
    assert_eq!(config["share"], "disabled");
    assert_eq!(
        config["permission"],
        serde_json::json!({"grep": "deny", "glob": "deny", "skill": "deny", "webfetch": "deny", "websearch": "deny"})
    );
    // A skill's run may run the launcher alone.
    let skill = &config["agent"][opencode_install::SKILL_AGENT];
    assert_eq!(skill["mode"], "primary");
    assert_eq!(
        skill["permission"],
        serde_json::json!({"*": "deny", "bash": {
            "*": "deny",
            "/usr/local/lib/pai/skill-start": "allow",
            "/usr/local/lib/pai/skill-start *": "allow",
        }})
    );
    // The glibc build's own binary, never the npm stub nor the musl twin.
    assert_eq!(
        opencode_install::ENGINE.pins[1].key,
        "node_modules/opencode-linux-arm64"
    );
    assert!(opencode_install::PROGRAM.ends_with("/node_modules/opencode-linux-arm64/bin/opencode"));
    assert!(!runs_long_step(&["npm".into(), "ci".into()]));
}

/// The record's states as the app is told them, with the switch `tap`:
/// none or `absent` `not_installed` (`waiting` with a tap pending),
/// `installing` (`frozen` while the watch holds a freeze), `installed`
/// with its version, `failed` with a reason the app knows or `failed`; a
/// record that does not read is `failed`. Off, the agent is not said from
/// its record: Harness's `installed` stays, anything else is `off`.
#[test]
fn the_record_states_are_said_as_openclaws() {
    let lamp = Lamp::new();
    let records = lamp.records();
    let engine = &claude_install::ENGINE;
    let told = |records: &Path, frozen: bool, pending: bool| {
        engines::tap(
            engines::tap_record(records, engine).as_ref(),
            frozen,
            pending,
        )
    };
    assert_eq!(told(&records, false, false).state, "not_installed");
    assert_eq!(told(&records, false, true).state, "waiting");
    for (text, frozen, state, reason) in [
        (
            r#"{"install":"absent","revision":1,"at_unix_ms":3}"#,
            false,
            "not_installed",
            None,
        ),
        (
            r#"{"install":"installing","revision":1,"at_unix_ms":3}"#,
            false,
            "installing",
            None,
        ),
        (
            r#"{"install":"installing","revision":1,"at_unix_ms":3}"#,
            true,
            "frozen",
            None,
        ),
        (
            r#"{"install":"installed","revision":2,"at_unix_ms":3,"version":"2.1.337"}"#,
            false,
            "installed",
            None,
        ),
        (
            r#"{"install":"failed","revision":2,"at_unix_ms":3,"error":"no_space"}"#,
            false,
            "failed",
            Some("no_space"),
        ),
        (
            r#"{"install":"failed","revision":2,"at_unix_ms":3,"error":"no_node"}"#,
            false,
            "failed",
            Some("failed"),
        ),
        ("not json", false, "failed", Some("failed")),
    ] {
        fs::write(records.join(engine.record), text).unwrap();
        let said = told(&records, frozen, false);
        assert_eq!(
            (said.state.as_str(), said.reason.as_deref()),
            (state, reason),
            "{text}"
        );
        assert!(said.check(), "{said:?}");
    }
    fs::write(
        records.join(engine.record),
        r#"{"install":"installed","revision":2,"at_unix_ms":3,"version":"2.1.337"}"#,
    )
    .unwrap();
    assert_eq!(
        told(&records, false, false).version.as_deref(),
        Some("2.1.337")
    );
    for error in TapInstall::ERRORS {
        assert!(failed(1, error).check(), "{error}");
    }
    assert!(!failed(1, "made_up").check());

    // Off: not said from the record; Harness's look is.
    let off = engines::Engines::default();
    assert!(!off.read(&records).contains_key("claude"));
    let mut on = engines::Engines::default();
    on.taps[1].on = true;
    assert_eq!(on.read(&records)["claude"].state, "installed");
}

/// One install in the one-shot at a time, by its turn: a tap while
/// Hermes's, OpenClaw's or the other tap agent's install is under way
/// waits (its tap kept), and one of these under way holds Hermes's and
/// OpenClaw's asks.
#[test]
fn a_tap_waits_its_turn_behind_another_install() {
    let lamp = Lamp::new();
    let records = lamp.records();
    let mut systemd = Fake::default();
    let codex = &codex_install::ENGINE;
    let claude = &claude_install::ENGINE;
    assert_eq!(
        round(&lamp, codex, true, &mut systemd).unwrap().install,
        "installing"
    );
    assert!(any_under_way(&records, 1_000));
    let starts = systemd.asked.len();
    assert_eq!(round(&lamp, claude, true, &mut systemd), None);
    assert_eq!(systemd.asked.len(), starts);
    assert!(!records.join(claude.ask).exists());
    // Taken as stuck past STUCK_AFTER: no longer holds.
    assert!(!any_under_way(
        &records,
        1_000 + STUCK_AFTER.as_millis() as u64
    ));
    // The watch's turns: Codex's under way is the one stopped first.
    assert!(any_installing(&records));
    stopped(&records, codex, "privacy_lost", 5);
    let said = record(&records, codex).unwrap();
    assert_eq!(said.error.as_deref(), Some("privacy_lost"));
    assert!(!records.join(codex.ask).exists());
    assert!(!any_installing(&records));
    assert_eq!(
        named("claude").map(|engine| engine.title),
        Some("Claude Code")
    );
    assert_eq!(
        named("gemini").map(|engine| engine.title),
        Some("Gemini CLI")
    );
    assert_eq!(named("grok").map(|engine| engine.title), Some("Grok"));
    assert_eq!(
        named("opencode").map(|engine| engine.title),
        Some("OpenCode")
    );
    assert!(named("hermes").is_none());
}

/// RL's P2 on #9671: the switch off takes out only what this installer
/// wrote: a wrapper that is not its text byte for byte (Harness's own
/// `claude`, or the one agent namespace's) is never touched, with or
/// without the agent's folder there; this installer's own is.
#[test]
fn the_switch_off_never_takes_out_a_wrapper_it_did_not_write() {
    let engine = &claude_install::ENGINE;
    let foreign = "#!/bin/sh\n# Harness's own claude\nexec /usr/bin/claude \"$@\"\n";
    let lamp = Lamp::new();
    let mut systemd = Fake::default();
    fs::write(lamp.at(engine.wrapper), foreign).unwrap();
    // Nothing of this installer's: nothing started, the wrapper kept.
    assert!(!after_round_off(
        lamp.root(),
        &lamp.records(),
        engine,
        &mut systemd,
        &mut quiet()
    ));
    assert!(systemd.asked.is_empty());
    // Its folder there too: the folder goes, the foreign wrapper stays.
    fs::create_dir_all(lamp.at(engine.home)).unwrap();
    assert!(after_round_off(
        lamp.root(),
        &lamp.records(),
        engine,
        &mut systemd,
        &mut quiet()
    ));
    one_shot(&lamp, engine, PLENTY, Some("pinned"));
    assert!(!lamp.at(engine.place).exists());
    assert_eq!(
        fs::read_to_string(lamp.at(engine.wrapper)).unwrap(),
        foreign
    );
    // A round after: nothing left of its own, nothing started again.
    let starts = systemd.asked.len();
    assert!(!after_round_off(
        lamp.root(),
        &lamp.records(),
        engine,
        &mut systemd,
        &mut quiet()
    ));
    assert_eq!(systemd.asked.len(), starts);
    // A failed try leaves a foreign wrapper too.
    lamp.node(false);
    round(&lamp, engine, true, &mut systemd);
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.error.as_deref(), Some("foreign_wrapper"));
    assert_eq!(
        fs::read_to_string(lamp.at(engine.wrapper)).unwrap(),
        foreign
    );
}

/// RL's P3 on #9671: root never writes through a link `lampos` planted in
/// the agent's folder: a linked `home` fails the install with nothing
/// written where it points; a linked file is replaced by the install's
/// own, its target left as it was.
#[test]
fn a_link_planted_in_the_agents_folder_is_never_followed() {
    let engine = &codex_install::ENGINE;
    let lamp = Lamp::new();
    let elsewhere = lamp.at("/etc/elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(lamp.at(engine.place)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, lamp.at(engine.home)).unwrap();
    round(&lamp, engine, true, &mut Fake::default());
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.error.as_deref(), Some("installer"));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert!(!lamp.at(engine.wrapper).exists());

    // A link at a file's name: replaced, its target untouched.
    fs::remove_file(lamp.at(engine.home)).unwrap();
    let target = elsewhere.join("shadow");
    fs::write(&target, "root's own\n").unwrap();
    fs::create_dir_all(lamp.at(engine.prefix)).unwrap();
    let manifest = lamp.at(&engine.manifest_at());
    std::os::unix::fs::symlink(&target, &manifest).unwrap();
    round(&lamp, engine, true, &mut Fake::default());
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.install, "installed");
    assert_eq!(fs::read_to_string(&target).unwrap(), "root's own\n");
    assert!(fs::symlink_metadata(&manifest).unwrap().is_file());
    assert_eq!(fs::read_to_string(&manifest).unwrap(), engine.manifest);
}

/// RL's P3 on #9671: with the switch on, a tap never writes over a wrapper
/// this installer did not write (Harness's own, the agent namespace's):
/// the install fails `foreign_wrapper` before anything runs, the file
/// byte for byte as it was.
#[test]
fn a_tap_never_writes_over_a_foreign_wrapper() {
    for engine in engines() {
        let lamp = Lamp::new();
        let foreign = format!("#!/bin/sh\n# Harness's own {}\n", engine.name);
        fs::write(lamp.at(engine.wrapper), &foreign).unwrap();
        round(&lamp, engine, true, &mut Fake::default());
        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        let said = said.unwrap();
        assert_eq!(
            (said.install.as_str(), said.error.as_deref()),
            ("failed", Some("foreign_wrapper"))
        );
        assert!(said.check());
        assert!(ran.is_empty(), "{ran:?}");
        assert_eq!(
            fs::read_to_string(lamp.at(engine.wrapper)).unwrap(),
            foreign
        );
        assert!(!lamp.at(engine.place).exists());
    }
}

/// Every [`Shown`] the namespace can be written for: the skills and tasks
/// switches (the one run path is never the tap's).
fn every_shown() -> Vec<Shown> {
    let mut all = Vec::new();
    for skills in [false, true] {
        for tasks in [false, true] {
            all.push(Shown {
                skills,
                tasks,
                one_path: false,
            });
        }
    }
    all
}

/// #9646 #9647: each of [`ns_edits`] is found exactly once in Hermes's
/// gateway's starting text, whatever the switches, as Hermes's gateway's
/// own [`hermes_gateway::NS_EDITS`].
#[test]
fn each_namespace_edit_is_found_exactly_once() {
    for engine in ENGINES {
        for shown in every_shown() {
            let mut text = hermes_gateway::base_text(shown);
            for (from, to) in ns_edits(engine) {
                assert_eq!(
                    text.matches(&from).count(),
                    1,
                    "{} {shown:?}: {from}",
                    engine.name
                );
                text = text.replacen(&from, &to, 1);
            }
        }
    }
}

/// #9646 #9647: the wrapper runs only the agent's namespace, in the lines
/// pai-tasks' content check reads (#9947), and the namespace is as strong
/// as Hermes's gateway's: the token read before `/var/lib` is hidden, no
/// skill run's token or socket, the skill-start folder shown read-only and
/// the launcher on `PATH`, `/run` read-only, the agent's home its `HOME`.
#[test]
fn the_wrapper_execs_only_the_agents_namespace() {
    for engine in ENGINES {
        let name = engine.name;
        let lines: Vec<&str> = engine.wrapper_text.lines().collect();
        assert_eq!(lines[0], "#!/bin/sh");
        assert_eq!(
            lines[1],
            format!(
                "# lampOS: {name} in its own namespace for pai-tasks' direct runs (#9646 #9647). Written by lamp-update."
            )
        );
        assert!(lines.contains(&"unset PAI_CONTROL_TOKEN PAI_CONTROL_SOCKET PAI_NS_NET"));
        let last = format!(
            "exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/pai/{name}-ns \"$@\"\n"
        );
        assert!(
            engine.wrapper_text.ends_with(&format!("\n{last}")),
            "{name}"
        );
        assert_eq!(engine.ns, format!("/usr/local/lib/pai/{name}-ns"));
        // The same namespace flags as Hermes's own wrapper.
        assert!(hermes_install::WRAPPER_TEXT.contains(
            "exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private /usr/local/lib/pai/hermes-ns \"$@\"\n"
        ));
        for shown in every_shown() {
            let text = ns_text(engine, shown);
            let at = |needle: &str| {
                text.find(needle)
                    .unwrap_or_else(|| panic!("{name} {shown:?}: no {needle}"))
            };
            assert!(text.starts_with(&format!("#!/bin/sh\n# lampOS: {name}-ns, ")));
            assert!(text.lines().any(|line| line == "Q=/run/pai-skill-start"));
            assert!(text.contains(&format!(
                "\nH={} W=/var/lib/pai-tasks/harnesses/pai-tasks ",
                engine.place
            )));
            assert!(at("cat /var/lib/pai-cloud/hermes-token") < at("none /var/lib ||"));
            assert!(
                at(
                    "unset HERMES_YOLO_MODE PAI_NS_HOME PAI_NS_NET PAI_NS_EGRESS PAI_CONTROL_TOKEN PAI_CONTROL_SOCKET\n"
                ) < at("none /run ||")
            );
            assert!(
                at("mount --move \"$S/q\" \"$Q\" && ro \"$Q\"")
                    < at("remount,bind,ro,nosuid,nodev,noexec /run ||")
            );
            assert!(
                at("ln -s /usr/local/lib/pai/skill-start /run/pai-gateway-bin/skill-start")
                    < at("remount,bind,ro,nosuid,nodev,noexec /run ||")
            );
            assert!(text.contains(&format!("HOME={}\n", engine.home)));
            assert!(text.contains("\nPATH=/run/pai-gateway-bin:$PATH\nexport PATH\n"));
            assert!(text.ends_with(&format!(
                "exec /usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {} \"$@\"\n",
                engine.program
            )));
            assert!(!text.contains(hermes_gateway::RUN_LINE));
            assert!(!text.contains("hermes-ns: "));
            assert!(!text.contains("PAI_NS_HOME%/home"), "no make home");
            assert!(!text.contains("/var/lib/pai-hermes "));
        }
    }
    // Codex's Node shown read-only; Claude Code's native program needs none.
    let codex = ns_text(&codex_install::ENGINE, Shown::default());
    assert!(codex.contains("\nN=/var/lib/pai-openclaw/node\n"));
    assert!(codex.contains("mount --move \"$S/n\" \"$N\" && ro \"$N\""));
    assert!(ns_text(&claude_install::ENGINE, Shown::default()).contains("\nN=\n"));
    // Gemini CLI's bundled script runs on the same Node, shown read-only.
    let gemini = ns_text(&gemini_install::ENGINE, Shown::default());
    assert!(gemini.contains("\nN=/var/lib/pai-openclaw/node\n"));
    assert!(gemini.contains("mount --move \"$S/n\" \"$N\" && ro \"$N\""));
    // Claude Code's Bash commands bounded past a make's ten minutes.
    let claude = ns_text(&claude_install::ENGINE, Shown::default());
    assert!(claude.contains(" BASH_DEFAULT_TIMEOUT_MS=1800000 BASH_MAX_TIMEOUT_MS=1800000\n"));
    assert!(claude.contains(&format!(
        "BASH_MAX_TIMEOUT_MS={}\n",
        claude_install::BASH_TIMEOUT_MS
    )));
}

/// #9646 #9647: pai-skills' socket folder and pai-control's socket are
/// shown by the same switches as in Hermes's gateway's namespace: on,
/// shown; off, not.
#[test]
fn the_lamps_sockets_are_shown_by_hermes_gateways_switches() {
    for engine in ENGINES {
        for shown in every_shown() {
            let text = ns_text(engine, shown);
            let gateway = hermes_gateway::ns_text(shown);
            for (on, needle) in [
                (shown.skills, " C=/run/pai-skills "),
                (shown.tasks, " L=/run/pai-control/control.sock "),
            ] {
                assert_eq!(
                    text.contains(needle),
                    on,
                    "{} {shown:?}: {needle}",
                    engine.name
                );
                assert_eq!(gateway.contains(needle), on);
            }
        }
    }
}

/// #9646 #9647: the install writes the namespace script beside the
/// wrapper, for the switches the tap's round asked with, and the agent's
/// work folder, its home, is there (`lampos`'s, 0700).
#[test]
fn the_install_writes_the_namespace_and_the_work_folder() {
    use std::os::unix::fs::PermissionsExt;
    for engine in engines() {
        let lamp = Lamp::new();
        let shown = Shown {
            skills: true,
            tasks: true,
            one_path: false,
        };
        let mut systemd = Fake::default();
        after_round(
            lamp.root(),
            &lamp.records(),
            engine,
            true,
            shown,
            &mut systemd,
            1_000,
            Ok(Window::Asked),
            &mut quiet(),
        );
        one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert!(present(lamp.root(), engine, shown));
        assert!(!present(lamp.root(), engine, Shown::default()));
        assert_eq!(
            fs::read_to_string(lamp.at(engine.ns)).unwrap(),
            ns_text(engine, shown)
        );
        assert_eq!(
            fs::metadata(lamp.at(engine.ns))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        let home = fs::metadata(lamp.at(engine.home)).unwrap();
        assert!(home.is_dir());
        assert_eq!(home.permissions().mode() & 0o777, 0o700);
        // The work root (#9671 P3-1), lampos's, 0700, beside the home.
        let work = fs::metadata(lamp.at(engine.work)).unwrap();
        assert!(work.is_dir());
        assert_eq!(work.permissions().mode() & 0o777, 0o700);
        assert_eq!(engine.work, format!("{}/work", engine.place));
        // Without it the agent is not present: the next round asks again.
        fs::remove_dir(lamp.at(engine.work)).unwrap();
        assert!(!present(lamp.root(), engine, shown));
    }
}

/// These hashes are from the two WRAPPER_TEXT literals at 6b7e209d35.
/// A changed path in a comment must neither strand a tap nor authorize edits.
#[test]
fn a_21365_tap_refreshes_to_the_current_wrapper_but_an_edited_wrapper_stays_foreign() {
    for (engine, shipped, stable, digest) in [
        (
            &codex_install::ENGINE,
            include_str!("codex-21365.sh"),
            include_str!("../../tests/fixtures/21233/codex.fixture"),
            "d41c315e8dd724c937c1e0f4a732d48fe4dd6883fa51a86cad39c5726e81d0c9",
        ),
        (
            &claude_install::ENGINE,
            include_str!("claude-21365.sh"),
            include_str!("../../tests/fixtures/21233/claude.fixture"),
            "9464123257c23efea350c4a22b34b3f0af219560c20fe90f96624fd3bc5e69d2",
        ),
    ] {
        assert_eq!(crate::manifest::sha256_hex(shipped.as_bytes()), digest);
        let lamp = Lamp::new();
        let mut systemd = Fake::default();
        round(&lamp, engine, true, &mut systemd);
        one_shot(&lamp, engine, PLENTY, Some("pinned"));
        let path = lamp.at(engine.wrapper);
        for previous in [stable, shipped] {
            fs::write(&path, previous).unwrap();
            assert!(wrapper_ours(lamp.root(), engine));
            assert!(!present(lamp.root(), engine, Shown::default()));

            let said = round(&lamp, engine, false, &mut systemd).unwrap();
            assert_eq!(said.install, "installing");
            let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
            assert_eq!(said.unwrap().install, "installed");
            assert!(!ran.contains(&npm_ci_argv(engine)));
            assert_eq!(fs::read_to_string(&path).unwrap(), engine.wrapper_text);
            assert!(wrapper_ours(lamp.root(), engine));
            assert!(present(lamp.root(), engine, Shown::default()));
        }

        let edited = shipped.replace("os/docs/install.md", "local/docs/install.md");
        fs::write(&path, &edited).unwrap();
        assert!(!wrapper_ours(lamp.root(), engine));
        round(&lamp, engine, true, &mut systemd);
        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert_eq!(said.unwrap().error.as_deref(), Some("foreign_wrapper"));
        assert!(ran.is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    }
}

/// #9646 #9647: an install of before the namespace (its plain wrapper, no
/// namespace script) is this installer's: the next round, with no tap,
/// asks the one-shot again, which writes the entry points alone (no npm
/// ci), and the round after finds it present.
#[test]
fn a_plain_old_wrapper_is_replaced_on_the_next_round() {
    // Gemini CLI (#10676) came with its namespace: no earlier wrapper.
    assert!(gemini_install::ENGINE.old_wrappers.is_empty());
    assert!(grok_install::ENGINE.old_wrappers.is_empty());
    // OpenCode (#10733) came with its namespace: no earlier wrapper.
    assert!(opencode_install::ENGINE.old_wrappers.is_empty());
    for engine in ENGINES.into_iter().filter(|e| !e.old_wrappers.is_empty()) {
        let lamp = Lamp::new();
        let mut systemd = Fake::default();
        round(&lamp, engine, true, &mut systemd);
        one_shot(&lamp, engine, PLENTY, Some("pinned"));
        fs::write(lamp.at(engine.wrapper), engine.old_wrappers[0]).unwrap();
        fs::remove_file(lamp.at(engine.ns)).unwrap();
        assert!(!present(lamp.root(), engine, Shown::default()));
        assert!(wrapper_ours(lamp.root(), engine));

        let said = round(&lamp, engine, false, &mut systemd).unwrap();
        assert_eq!(said.install, "installing", "{}", engine.name);
        assert!(lamp.records().join(engine.ask).exists());
        let (said, ran) = one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert_eq!(said.unwrap().install, "installed");
        assert!(!ran.contains(&npm_ci_argv(engine)), "{ran:?}");
        assert_eq!(
            fs::read_to_string(lamp.at(engine.wrapper)).unwrap(),
            engine.wrapper_text
        );
        assert!(present(lamp.root(), engine, Shown::default()));
        assert_eq!(round(&lamp, engine, false, &mut systemd), None);

        // A foreign wrapper is never asked for again.
        fs::write(lamp.at(engine.wrapper), "#!/bin/sh\n# Harness's own\n").unwrap();
        let asked = systemd.asked.len();
        round(&lamp, engine, false, &mut systemd);
        assert_eq!(systemd.asked.len(), asked);
    }
}

/// #9646 #9647: on a lamp with only a tap's agent, a round keeps
/// pai-tasks' skill-start folder made at each boot by its own unit
/// (written, enabled, started while the folder is missing); with no agent
/// of the tap's left, the unit is taken out and the folder left.
#[test]
fn the_skill_start_folder_is_kept_on_a_tap_only_lamp() {
    let engine = &codex_install::ENGINE;
    let lamp = Lamp::new();
    let mut systemd = Fake::default();
    // Nothing installed: no unit.
    round(&lamp, engine, false, &mut systemd);
    assert!(
        !lamp
            .at("/etc/systemd/system/pai-skill-start-dir.service")
            .exists()
    );
    round(&lamp, engine, true, &mut systemd);
    one_shot(&lamp, engine, PLENTY, Some("pinned"));
    systemd.units.clear();
    round(&lamp, engine, false, &mut systemd);
    assert_eq!(
        fs::read_to_string(lamp.at("/etc/systemd/system/pai-skill-start-dir.service")).unwrap(),
        START_UNIT_TEXT
    );
    assert_eq!(
        fs::read_link(lamp.at(START_WANTS)).unwrap(),
        Path::new("/etc/systemd/system/pai-skill-start-dir.service")
    );
    assert_eq!(
        systemd.units,
        ["reload", "start pai-skill-start-dir.service"]
    );
    for line in [
        "RuntimeDirectory=pai-skill-start",
        "RuntimeDirectoryMode=0755",
        "RuntimeDirectoryPreserve=yes",
        "User=pai",
        "WantedBy=multi-user.target",
        "Before=pai-tasks.service",
    ] {
        assert!(START_UNIT_TEXT.lines().any(|l| l == line), "{line}");
    }
    assert_eq!(format!("/run/{}", "pai-skill-start"), START_DIR);
    // The folder there: nothing reloaded or started.
    fs::create_dir_all(lamp.at(START_DIR)).unwrap();
    systemd.units.clear();
    round(&lamp, engine, false, &mut systemd);
    assert!(systemd.units.is_empty(), "{:?}", systemd.units);
    // Off: kept while the agent is there, taken out once it is gone.
    after_round_off(
        lamp.root(),
        &lamp.records(),
        engine,
        &mut systemd,
        &mut quiet(),
    );
    assert!(lamp.at(START_WANTS).symlink_metadata().is_ok());
    one_shot(&lamp, engine, PLENTY, Some("pinned"));
    after_round_off(
        lamp.root(),
        &lamp.records(),
        engine,
        &mut systemd,
        &mut quiet(),
    );
    assert!(lamp.at(START_WANTS).symlink_metadata().is_err());
    assert!(
        !lamp
            .at("/etc/systemd/system/pai-skill-start-dir.service")
            .exists()
    );
    assert!(
        lamp.at(START_DIR).is_dir(),
        "the folder left until the next boot"
    );
}

/// RL's P3-1 on #9671: nothing a turn, a make or a skill's run writes is
/// loaded by a later turn. The agent's folder and pai-tasks' work folder
/// are made read-only after the one folder the agent starts in is bound
/// read-write; its home is a fresh tmpfs each run, its config written from
/// the script's own text and bound read-only before the agent runs, its
/// seeds written for it to change in that run alone.
#[test]
fn the_agents_config_is_pinned_read_only_and_its_home_fresh() {
    for engine in ENGINES {
        for shown in every_shown() {
            let text = ns_text(engine, shown);
            let at = |needle: &str| {
                text.find(needle)
                    .unwrap_or_else(|| panic!("{} {shown:?}: no {needle}", engine.name))
            };
            assert_eq!(text.matches(PIN_LINES).count(), 1);
            let bound = at("mount --bind \"$E\" \"$E\"");
            assert!(
                bound < at("ro \"$H\"\n") && bound < at("if [ -n \"$W\" ]; then ro \"$W\"; fi")
            );
            // The agent's folder and the work folder shown before they are pinned.
            assert!(at("mount --move \"$S/h\" \"$H\"") < bound);
            let fresh = format!(
                "mount -t tmpfs -o size=256m,mode=0700,nosuid,nodev none {} ",
                engine.home
            );
            assert!(at(&fresh) > at("ro \"$H\"\n"));
            for (path, file) in engine.config {
                let written = format!(
                    "cat > {path} <<'{TEXT_END}' || fail \"no {path}\"\n{file}{TEXT_END}\n"
                );
                let pinned = format!(
                    "mount --bind {path} {path} && ro {path} || fail \"{path} not read-only\"\n"
                );
                assert!(at(&fresh) < at(&written) && at(&written) < at(&pinned));
                assert!(at(&pinned) < at("unshare --user --map-user"));
                assert!(file.ends_with('\n') && !file.contains(TEXT_END));
            }
            for (path, file) in engine.seeds {
                let written = format!(
                    "cat > {path} <<'{TEXT_END}' || fail \"no {path}\"\n{file}{TEXT_END}\n"
                );
                assert!(at(&fresh) < at(&written));
                assert!(
                    !text.contains(&format!("mount --bind {path} {path}")),
                    "a seed stays the agent's"
                );
                assert!(file.ends_with('\n') && !file.contains(TEXT_END));
            }
            // All before /run is read-only and the agent runs.
            assert!(at(&fresh) < at("remount,bind,ro,nosuid,nodev,noexec /run ||"));
        }
    }
    // Codex's config is root's text, pinned; Claude Code's onboarding seed.
    assert_eq!(
        codex_install::ENGINE.config,
        &[(codex_install::CONFIG, codex_install::CONFIG_TEXT)]
    );
    assert_eq!(
        claude_install::ENGINE.seeds,
        &[(claude_install::SEED, claude_install::SEED_TEXT)]
    );
    // OpenCode's config is root's text, pinned, in its home.
    assert_eq!(
        opencode_install::ENGINE.config,
        &[(opencode_install::CONFIG, opencode_install::CONFIG_TEXT)]
    );
    assert_eq!(
        opencode_install::CONFIG,
        format!("{}/opencode.json", opencode_install::HOME)
    );
    // Gemini CLI's user settings are root's text, pinned, in its home.
    assert_eq!(
        gemini_install::ENGINE.config,
        &[(gemini_install::CONFIG, gemini_install::CONFIG_TEXT)]
    );
}

/// #10685's ROW: Gemini CLI 0.73.0 skips a system settings file not owned
/// by uid 0 (`core/src/utils/security.ts`), and in the namespace's user
/// namespace root's file is not, so the API-key sign-in was lost and
/// `gemini -p` exited 41. Its settings are its user settings,
/// `$HOME/.gemini/settings.json`, that folder made in the fresh home before
/// they are written, and no `GEMINI_CLI_SYSTEM_SETTINGS_PATH` is given.
#[test]
fn gemini_reads_its_settings_from_its_home() {
    assert_eq!(
        gemini_install::CONFIG,
        format!("{}/.gemini/settings.json", gemini_install::HOME)
    );
    assert_eq!(
        gemini_install::CONFIG,
        format!("{}/settings.json", gemini_install::SETTINGS_DIR)
    );
    assert!(!gemini_install::RUN_LINES.contains("GEMINI_CLI_SYSTEM_SETTINGS_PATH"));
    let text = ns_text(&gemini_install::ENGINE, Shown::default());
    assert!(!text.contains("GEMINI_CLI_SYSTEM_SETTINGS_PATH"));
    let made = format!(
        "mkdir -p {home}/.gemini || fail \"no {home}/.gemini\"\n",
        home = gemini_install::HOME
    );
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    // Made in the fresh tmpfs home, not the lamp's own folder under it.
    let fresh = format!(
        "mount -t tmpfs -o size=256m,mode=0700,nosuid,nodev none {} ",
        gemini_install::HOME
    );
    assert!(at(&fresh) < at(&made));
    assert!(at(&made) < at(&format!("cat > {} <<", gemini_install::CONFIG)));
    // Codex's config is in its home itself: no folder made for it.
    assert!(
        !ns_text(&codex_install::ENGINE, Shown::default())
            .contains("mkdir -p /var/lib/pai-codex/home")
    );
}

/// RL's P3-1 on #9671: the folder the agent starts in is shown read-write
/// only when its parent, after `pwd -P` (no link, no `..`), is exactly the
/// work root (a turn), pai-tasks' work folder (a `skill-*` run) or its
/// `lamp` (a `make-*`): never the work root, the home, the work folder or
/// `lamp` themselves, nor a folder deeper, nor one reached by a link.
#[test]
fn only_the_folder_a_turn_starts_in_is_writable() {
    let case = PIN_LINES
        .lines()
        .find(|line| line.starts_with("case "))
        .unwrap();
    let base = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(base.path()).unwrap();
    let (h, w) = (base.join("agent"), base.join("tasks"));
    for folder in [
        "agent/work/t1/deeper",
        "agent/home",
        "tasks/skill-1",
        "tasks/lamp/make-1",
        "tasks/lamp/make-",
        "tasks/lamp/other",
        "tasks/other",
    ] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    std::os::unix::fs::symlink(base.join("tasks/lamp"), h.join("work/link")).unwrap();
    std::os::unix::fs::symlink(base.join("agent/home"), w.join("skill-link")).unwrap();
    let writable = |from: &str| {
        let out = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("D=$(pwd -P) || exit 1\n{case}\nprintf %s \"$E\""))
            .env("H", &h)
            .env("W", &w)
            .current_dir(base.join(from))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    for (from, yes) in [
        ("agent/work/t1", true),
        ("tasks/skill-1", true),
        ("tasks/lamp/make-1", true),
        // pai-tasks' one make folder, named `make-` alone (#9947).
        ("tasks/lamp/make-", true),
        ("agent/work", false),
        ("agent/work/t1/deeper", false),
        ("agent/home", false),
        ("agent", false),
        ("tasks", false),
        ("tasks/lamp", false),
        ("tasks/lamp/other", false),
        ("tasks/other", false),
        // A link: its real folder decides, never its name.
        ("agent/work/link", false),
        ("tasks/skill-link", false),
        ("tasks/lamp/make-1/../make-1", true),
    ] {
        let got = writable(from);
        let real = fs::canonicalize(base.join(from)).unwrap();
        if yes {
            assert_eq!(Path::new(&got), real, "{from}");
        } else {
            assert_eq!(got, "", "{from}");
        }
    }
    // No work folder there: a run's name alone is never enough.
    let out = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("D=/skill-1\nW=\n{case}\nprintf %s \"$E\""))
        .env("H", &h)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "");
}

#[test]
fn robot_guidance_in_fresh_homes_only_with_installed_files() {
    for (engine, name) in [
        (&codex_install::ENGINE, "AGENTS.md"),
        (&claude_install::ENGINE, "CLAUDE.md"),
        (&gemini_install::ENGINE, ".gemini/GEMINI.md"),
        (&grok_install::ENGINE, "AGENTS.md"),
        (&opencode_install::ENGINE, ".config/opencode/AGENTS.md"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir(&home).unwrap();
        let file = home.join(name);
        let script = format!(
            "mount() {{ :; }}\nro() {{ echo \"$1\"; }}\n{}",
            fresh_home_lines(engine)
        )
        .replace(engine.home, home.to_str().unwrap())
        .replace(
            "/etc/pai/ROBOT.md",
            dir.path().join("ROBOT.md").to_str().unwrap(),
        )
        .replace("-f /etc/pai", &format!("-f {}", dir.path().display()));
        let run = || {
            let output = std::process::Command::new("/bin/sh")
                .args(["-ec", &script])
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        run();
        assert!(!file.exists());
        fs::write(dir.path().join("robot.toml"), "id='robot'").unwrap();
        run();
        assert!(!file.exists());
        let words = "I am 小灯. See robot.toml. $(exit 1)\n";
        fs::write(dir.path().join("ROBOT.md"), words).unwrap();
        assert!(run().lines().any(|line| Path::new(line) == file));
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            format!("{words}\n{ROBOT_POINTER}\n")
        );
    }
}

/// #10676: adding Gemini CLI leaves Codex's and Claude Code's namespace
/// scripts byte for byte as on the frozen rename before it, under every `Shown`:
/// SHA-256 of the eight texts joined, on the frozen rename at 073eb1a21f.
#[test]
fn codex_and_claude_namespaces_are_unchanged_by_gemini() {
    for (engine, sha) in [
        (
            &codex_install::ENGINE,
            "99910e8aab3c94e6155cf7985c8435229639d541fcbcffca67c8c6dd980cfba9",
        ),
        (
            &claude_install::ENGINE,
            "2ee36cb484449e81a6c170ede14462760e416d15d5e1d5fbe0802d922bdc7e64",
        ),
    ] {
        let mut all = String::new();
        for bits in 0..8u8 {
            let shown = Shown {
                skills: bits & 1 != 0,
                tasks: bits & 2 != 0,
                one_path: bits & 4 != 0,
            };
            all += &ns_text(engine, shown);
        }
        assert_eq!(
            crate::manifest::sha256_hex(all.as_bytes()),
            sha,
            "{}",
            engine.name
        );
    }
}

/// #10734: Grok is one prebuilt binary, pinned by our own SHA-256 and size
/// (xAI publishes no checksum): fetched by `curl` as `pai` beside its
/// kept name, kept 0755 only when both match, with no Node needed; other
/// bytes, of its size or not, are taken out and the install fails
/// `pin_mismatch` with no wrapper; a failed fetch is `installer`.
#[test]
fn grok_is_kept_only_with_its_pinned_sha256() {
    use std::os::unix::fs::PermissionsExt;
    // The real pin: xAI's 1.0.98 linux-aarch64 binary, hashed on the Mac
    // Studio on 15 Dec (grok_install::SHA256).
    let binary = grok_install::ENGINE.binary.as_ref().unwrap();
    assert_eq!(binary.url, "https://x.ai/cli/grok-1.0.98-linux-aarch64");
    assert_eq!(
        binary.sha256,
        "3b8c74a2131245730738765e2a15699f594f067e74cfd4121352062cd4915a20"
    );
    assert_eq!(binary.bytes, 179_488_168);
    assert_eq!(grok_install::ENGINE.program, binary.file);
    assert!(
        binary
            .file
            .starts_with(&format!("{}/", grok_install::ENGINE.prefix))
    );
    assert_eq!(grok_install::VERSION, "1.0.98");
    let argv = fetch_argv(&grok_install::ENGINE, binary);
    assert_eq!(argv[..4], ["runuser", "-u", "pai", "--"]);
    for word in ["curl", "-q", "=https", "179488168", binary.url] {
        assert!(argv.iter().any(|arg| arg == word), "{word}: {argv:?}");
    }
    assert!(runs_long_step(&argv));

    let engine = &GROK;
    let file = engine.binary.as_ref().unwrap().file;
    let partial = engine.binary.as_ref().unwrap().partial();
    // Pinned bytes, with no Node of OpenClaw's: installed.
    let lamp = Lamp::new();
    lamp.node(false);
    round(&lamp, engine, true, &mut Fake::default());
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(fs::read(lamp.at(file)).unwrap(), GROK_BYTES);
    assert_eq!(
        fs::metadata(lamp.at(file)).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert!(!lamp.at(&partial).exists());
    assert!(present(lamp.root(), engine, Shown::default()));
    // A version bump frees the old binary: anything else in its folder goes.
    let old = format!("{}/grok-1.0.97-linux-aarch64", engine.prefix);
    fs::write(lamp.at(&old), b"old").unwrap();
    fs::remove_file(lamp.at(file)).unwrap();
    round(&lamp, engine, true, &mut Fake::default());
    let said = one_shot(&lamp, engine, PLENTY, Some("pinned")).0.unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert!(!lamp.at(&old).exists());
    assert_eq!(fs::read(lamp.at(file)).unwrap(), GROK_BYTES);
    // The same file one byte short is not there: asked again.
    fs::write(lamp.at(file), &GROK_BYTES[1..]).unwrap();
    assert!(!present(lamp.root(), engine, Shown::default()));

    for (gives, error) in [
        // Its size, other bytes.
        (Some("grox\n"), "pin_mismatch"),
        // Another size.
        (Some("grok build\n"), "pin_mismatch"),
        // Not fetched.
        (None, "installer"),
    ] {
        let lamp = Lamp::new();
        round(&lamp, engine, true, &mut Fake::default());
        let (said, ran) = one_shot(&lamp, engine, PLENTY, gives);
        let said = said.unwrap();
        assert_eq!(said.error.as_deref(), Some(error), "{gives:?}");
        assert!(ran.contains(&step_argv(engine)));
        assert!(!lamp.at(file).exists(), "{gives:?}");
        assert!(!lamp.at(&partial).exists(), "{gives:?}");
        assert!(!lamp.at(engine.wrapper).exists());
        assert!(!lamp.at(engine.ns).exists());
    }
}

/// Kai 15 Dec (#10768): the forwarder refused a request to another path and
/// two chats for a model other than `deepseek-flash`. Each key below is in
/// Grok 1.0.98's embedded config reference under exactly this table (a key
/// elsewhere is ignored by Grok), so a misplaced one fails here.
#[test]
fn grok_config_keys_sit_in_the_tables_grok_reads() {
    let mut at = String::new();
    let mut found = Vec::new();
    for line in grok_install::CONFIG_TEXT.lines() {
        let line = line.trim();
        if let Some(table) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            at = table.to_owned();
        } else if let Some((key, value)) = line.split_once(" = ")
            && !line.starts_with('#')
        {
            found.push((at.clone(), key.to_owned(), value.to_owned()));
        }
    }
    let has = |table: &str, key: &str, value: &str| {
        found
            .iter()
            .any(|(t, k, v)| (t, k, v) == (&table.to_owned(), &key.to_owned(), &value.to_owned()))
    };
    for key in [
        "remote_fetch",
        "model_list_refresh",
        "title_refresh",
        "turn_summary",
        "session_recap",
        "image_gen",
    ] {
        assert!(has("features", key, "false"), "[features] {key}");
    }
    assert!(has("ui", "prompt_suggestions", "false"));
    for key in [
        "session_summary",
        "prompt_suggestion",
        "image_description",
        "web_search",
    ] {
        assert!(has("models", key, "\"lamp\""), "[models] {key}");
    }
    assert!(has("model.lamp", "model", "\"deepseek-flash\""));
}

/// #10734 (the Lead's ruling): Grok signs in through the lamp's forwarder
/// on its existing Chat Completions route, with the forwarder token given
/// only in its namespace's environment as `PAI_HERMES_TOKEN`, named by its
/// one model's `env_key`; never in `XAI_API_KEY` (Grok sends that to xAI),
/// which is unset, nor in its config. Telemetry and auto-update off, its
/// config in `GROK_HOME`, no Node shown.
#[test]
fn grok_signs_in_through_the_forwarder_never_with_an_xai_key() {
    let engine = &grok_install::ENGINE;
    assert_eq!(engine.token_env, "PAI_HERMES_TOKEN");
    let config = grok_install::CONFIG_TEXT;
    for line in [
        "[models]\ndefault = \"lamp\"\n",
        "[model.lamp]\n",
        "base_url = \"http://127.0.0.1:7741/v1/deepseek\"\n",
        "api_backend = \"chat_completions\"\n",
        "env_key = \"PAI_HERMES_TOKEN\"\n",
        "[cli]\nauto_update = false\n",
        "[features]\ntelemetry = false\n",
    ] {
        assert!(config.contains(line), "{line}");
    }
    assert!(!config.contains("api_key ="));
    assert!(!config.contains("XAI"));
    assert_eq!(
        engine.config,
        &[(grok_install::CONFIG, grok_install::CONFIG_TEXT)]
    );
    assert_eq!(
        grok_install::CONFIG,
        format!("{}/config.toml", grok_install::HOME)
    );
    for shown in every_shown() {
        let text = ns_text(engine, shown);
        for word in [
            "fail \"no forwarder token at /var/lib/pai-cloud/hermes-token\"",
            "\nPAI_HERMES_TOKEN=$T\nexport PAI_HERMES_TOKEN\nunset T\n",
            "\nexport GROK_HOME=/var/lib/pai-grok/home GROK_TELEMETRY_ENABLED=false GROK_DISABLE_AUTOUPDATER=1 GROK_MEMORY=0\n",
            "\nunset XAI_API_KEY GROK_CODE_XAI_API_KEY\n",
            "\nN=\n",
        ] {
            assert!(text.contains(word), "{shown:?}: {word}");
        }
        assert!(!text.contains("XAI_API_KEY="), "{shown:?}");
        // Unset after the token is given and right before Grok runs.
        assert!(
            text.find("unset XAI_API_KEY").unwrap() > text.find("export PAI_HERMES_TOKEN").unwrap()
        );
    }
    assert!(!engine.wrapper_text.contains("XAI_API_KEY"));
}
