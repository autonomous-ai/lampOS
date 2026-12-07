use super::*;
use crate::{claude_install, codex_install, engines, judge::UnitState};
use std::{cell::RefCell, path::PathBuf};

/// What a round asked systemd, in order.
#[derive(Default)]
struct Fake {
    asked: Vec<&'static str>,
}

impl Systemd for Fake {
    fn states(&mut self, _: &[String]) -> Result<Vec<UnitState>, String> {
        Ok(Vec::new())
    }
    fn self_recovery_ready(&mut self) -> Result<(), String> {
        unreachable!()
    }
    fn reload(&mut self) -> Result<(), String> {
        self.asked.push("reload");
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
            "var/lib/lampos-openclaw/node/bin",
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

/// A runner as the lamp's: `lampos` there, `df` saying `free` KiB, and
/// `npm ci` putting each pin's `package.json` at `version_of(pin)` (none:
/// npm fails). Every command is kept.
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
            "runuser" if argv == npm_ci_argv(engine) => {
                let Some(given) = npm_gives else {
                    return Err("npm ci ended with 1".to_owned());
                };
                fs::create_dir_all(lamp.at(&engine.cache())).unwrap();
                for pin in &engine.pins {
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
    for engine in ENGINES {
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
        assert!(ran.contains(&npm_ci_argv(engine)), "{ran:?}");
        assert!(!lamp.records().join(engine.ask).exists());
        assert!(present(lamp.root(), engine));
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
/// Neither is on by a product lamp's default.
#[test]
fn the_switch_is_tap_exactly_and_off_by_default() {
    assert!(switch_on(Some("tap")));
    for value in [None, Some("on"), Some("off"), Some("TAP"), Some("")] {
        assert!(!switch_on(value), "{value:?}");
    }
    const { assert!(!codex_install::PRODUCT_DEFAULT && !claude_install::PRODUCT_DEFAULT) };
    assert_eq!(codex_install::SWITCH, "LAMP_CODEX_ON_LAMP");
    assert_eq!(claude_install::SWITCH, "LAMP_CLAUDE_ON_LAMP");
    // No product unit turns either on: lamp-update's names each off.
    let unit = include_str!("../../../../deploy/product/lamp-update.service");
    for engine in ENGINES {
        assert!(
            unit.lines()
                .any(|line| line == format!("Environment={}=off", engine.switch)),
            "{}",
            engine.switch
        );
        assert!(!unit.contains(&format!("{}={TAP}", engine.switch)));
    }
}

/// The switch off: anything an install left (its wrapper, its folder) is
/// taken out by the one-shot, asked to remove, and its folder whole with
/// it, so the disk is freed; the record goes too. Nothing there: nothing
/// started, the record and ask taken away.
#[test]
fn the_switch_off_takes_the_agent_out_and_frees_its_folder() {
    for engine in ENGINES {
        let lamp = Lamp::new();
        let mut systemd = Fake::default();
        round(&lamp, engine, true, &mut systemd);
        one_shot(&lamp, engine, PLENTY, Some("pinned"));
        assert!(present(lamp.root(), engine));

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
    for engine in ENGINES {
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
}

/// The model route: the lamp's forwarder, with the token only in the
/// wrapper's environment, never in a file the install writes; npm runs as
/// `lampos` with no install scripts, by OpenClaw's Node, bounded as a long
/// step.
#[test]
fn the_agents_run_on_the_forwarder_with_no_key_in_a_file() {
    let base = "http://127.0.0.1:7741/v1/deepseek";
    for engine in ENGINES {
        assert!(engine.wrapper_text.contains(hermes_install::TOKEN));
        assert!(engine.wrapper_text.starts_with("#!/bin/sh\n"));
        assert!(engine.wrapper_text.ends_with("\"$@\"\n"));
        for (_, text) in engine.config.iter().chain(engine.seeds) {
            assert!(!text.contains("hermes-token"), "{text}");
        }
        let argv = npm_ci_argv(engine);
        assert_eq!(argv[..4], ["runuser", "-u", USER, "--"]);
        assert!(argv.contains(&"--ignore-scripts".to_owned()));
        assert!(argv.contains(&openclaw_install::NODE.to_owned()));
        assert!(runs_long_step(&argv));
        assert_eq!(install::bound_of(&argv), openclaw_install::LONG_STEP_WITHIN);
    }
    let codex = codex_install::CONFIG_TEXT;
    for line in [
        "model_provider = \"lampos\"",
        &format!("base_url = \"{base}\""),
        "wire_api = \"responses\"",
        "env_key = \"LAMP_HERMES_TOKEN\"",
        "check_for_update_on_startup = false",
        "[analytics]\nenabled = false",
    ] {
        assert!(codex.contains(line), "{line}");
    }
    assert!(codex_install::WRAPPER_TEXT.contains("export LAMP_HERMES_TOKEN=\"$T\""));
    let claude = claude_install::WRAPPER_TEXT;
    for word in [
        &format!("ANTHROPIC_BASE_URL={base} "),
        "ANTHROPIC_AUTH_TOKEN=\"$T\"",
        "DISABLE_TELEMETRY=1",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
        "DISABLE_AUTOUPDATER=1",
        "unset T ANTHROPIC_API_KEY",
    ] {
        assert!(claude.contains(word), "{word}");
    }
    assert!(!runs_long_step(&["npm".into(), "ci".into()]));
}

/// The record's states as the app is told them, with the switch `tap`:
/// none or `absent` `not_installed` (`waiting` with a tap pending),
/// `installing` (`frozen` while the watch holds a freeze), `installed`
/// with its version, `failed` with a reason the app knows or `failed`; a
/// record that does not read is `failed`. Off, the agent is left to
/// Harness's own word, as any engine.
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
    for engine in ENGINES {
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
