//! Stable 21233 (0fc31b4f00). Compare output, including comments, before a
//! source rename can turn a known installed file into an apparent local edit.
//! The fixture provenance and deliberate exceptions are in docs/updates.md.

use std::{collections::BTreeMap, fs, path::Path, process::Command, sync::OnceLock};

use pai_update::{
    agent_ns::{self, wrapper},
    harness_install, hermes_gateway,
    hermes_install::{self, Shown},
    install, openclaw_install, sdk_tree, tap_install, writer_unit,
};

// Use the installers' final output, including edits applied to the templates.
fn generated(mut check: impl FnMut(&str, &[u8])) {
    for (name, text) in install::PRODUCT {
        check(&format!("product/{name}"), text.as_bytes());
    }
    check("install-harness.sh", harness_install::product::INSTALLER);
    check("install-hermes.sh", hermes_install::INSTALLER);
    for (name, text) in [
        ("exit-note.conf", install::EXIT_NOTE),
        (
            install::TMPFILES_PATH
                .strip_prefix("/etc/tmpfiles.d/")
                .unwrap(),
            install::TMPFILES,
        ),
        (writer_unit::UNIT, writer_unit::TEXT),
        (harness_install::UNIT, harness_install::TEXT),
        (tap_install::START_UNIT, tap_install::START_UNIT_TEXT),
        ("sysstat.conf", install::SYSSTAT_DROPIN),
        ("timesyncd.conf", install::TIMESYNCD),
        ("fast-time.conf", install::FAST_TIME),
        ("dhcpcd.exit-hook", install::LEASE_HOOK),
        ("harness-hook", agent_ns::HOOK_SHIM_TEXT),
        ("hermes-run-env.sh", hermes_install::RUN_ENV_TEXT),
    ] {
        check(name, text.as_bytes());
    }
    for engine in tap_install::ENGINES {
        check(engine.name, engine.wrapper_text.as_bytes());
    }
    for skills in [false, true] {
        for (tasks, one_path) in [(false, false), (true, false), (true, true)] {
            let shown = Shown {
                skills,
                tasks,
                one_path,
            };
            let variant = format!("skills-{skills}-tasks-{tasks}-one-path-{one_path}");
            let mut script = |name: &str, text: String| {
                check(&format!("{variant}/{name}"), text.as_bytes());
            };
            script("hermes", hermes_install::wrapper_for(shown));
            let (path, namespace) = hermes_install::ns_for(shown);
            if one_path {
                assert_eq!(path, wrapper::NS);
                assert_eq!(namespace, wrapper::ns_text(shown));
            } else {
                assert_eq!(path, hermes_install::NS);
                script("hermes-ns", namespace);
            }
            script("hermes-gateway-ns", hermes_gateway::ns_text(shown));
            script(hermes_gateway::UNIT, hermes_gateway::unit_text(shown));
            script("openclaw", openclaw_install::wrapper_text_for(shown));
            script("openclaw-ns", openclaw_install::ns_text(shown));
            script(
                openclaw_install::UNIT,
                openclaw_install::unit_text_for(shown),
            );
            script("agent-ns", wrapper::ns_text(shown));
            script(
                "example-agent",
                wrapper::text_for("example", shown).unwrap(),
            );
            for engine in tap_install::ENGINES {
                script(
                    &format!("{}-ns", engine.name),
                    tap_install::ns_text(engine, shown),
                );
            }
        }
    }
}

const STABLE: &str = "tests/fixtures/21233";

// Replay the reviewed name map on the historical inputs only. The updater
// switches and recovery slices stay literal. Build all six agent layouts once.
fn expected_files() -> &'static BTreeMap<String, String> {
    static FILES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    FILES.get_or_init(|| {
        let output = Command::new("python3")
            .args([
                "-I",
                "-B",
                "-c",
                r#"
import json, pathlib, runpy, sys
sys.path.insert(0, '../../tools')
tool = runpy.run_path('../../tools/rename-installed.py')
replay = tool['Replay'](json.loads(tool['MAP'].read_bytes()))
root = pathlib.Path(sys.argv[1])
files = {}
def add(key, text):
    if key in files:
        raise ValueError('duplicate fixture ' + key)
    files[key] = text

for path in root.rglob('*.fixture'):
    name = path.relative_to(root).with_suffix('').as_posix()
    folder, _, leaf = name.rpartition('/')
    text = path.read_bytes().decode()
    if folder.startswith('skills-'):
        mapped = True
    elif folder:
        mapped = folder in ('product', 'lamp-4ace', 'lamp-52e6') and not leaf.startswith('lamp-update')
    else:
        mapped = leaf in ('lampos.conf', 'exit-note.conf', 'sysstat.conf',
                          'lamp-skill-start-dir.service', 'codex', 'claude', 'hermes-run-env.sh')
    if name == 'lamp-update-harness.service':
        # Only the helper directory moves in this updater unit.
        text = text.replace('/usr/local/lib/lampos', '/usr/local/lib/pai')
    if not mapped or (folder == 'product' and leaf in replay.retain):
        add(name, text)
    if mapped:
        source = 'os/deploy/' + name if folder else tool['PRODUCT'] + leaf
        target = replay.destination(source).rsplit('/', 1)[1]
        expected = replay.rewrite(source, text)
        if folder.startswith('skills-'):
            # These settings belong to the fixed updater and its launch protocol.
            for key in ('HERMES_SKILLS', 'HERMES_GATEWAY', 'OPENCLAW_SKILLS',
                        'OPENCLAW_GATEWAY', 'OPENCLAW_NPM_CI', 'SKILL_DEFAULT_AGENT'):
                expected = expected.replace('PAI_' + key, 'LAMP_' + key)
        if folder.startswith('skills-') and leaf == 'openclaw':
            # The wrapper checks the gateway unit as an escaped cgroup suffix.
            expected = expected.replace(r'/lamp-openclaw-gateway\.service$',
                                        r'/pai-openclaw-gateway\.service$')
        add(folder + '/' + target if folder else target, expected)
json.dump(files, sys.stdout)
"#,
                STABLE,
            ])
            .output()
            .expect("run the installed-name replay on build 21233");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    })
}

// #11080 and #11125 changed helper logic as well as names. Pin both the
// original and the reviewed installed bytes independently of the live tree.
fn installed_digests(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        // #10529 removes the speaker self-test and stall switches and the
        // adjacent stall comments. Pin both mapped 21233 units and their replacements.
        "product/pai-voice.service" => Some((
            "7cff9d8695d8a959c6e3a5b8a5c5f167e2d946f5297bc3db7f600040dd3c7e68",
            "c75d304cfe1d11d3caf23a239a8fc137dcd40182db6f298bd0269c79e15f2cbf",
        )),
        "lamp-4ace/pai-voice.service" => Some((
            "8fb512a48975ebf68ff943838fe0cd02b1409e0a488b29f8d89e3d011fb04ebe",
            "60c205a151074d59d1ad2e190e4220ee9911cf8f7fb164cfebd18fa810b28931",
        )),
        // #11137 and the FAQ rename change 46 of 84 bundled skill files.
        // #10682 changes only the FAQ when line in that installed bundle.
        // Pin both bundles so another edit, even in a comment, still fails.
        "lamp-product-skills" => Some((
            "84527224bb9cf941003ecd472cf75265aa715719d782857b26376547e1f0378a",
            "5858227ec8df1a60ff29ce166bc35c06aa208ad66aa6164aacf2d6b60d5109f3",
        )),
        // #11176 also updates the connection hint for default-on access.
        // Prefer PAI sockets and tokens, respecting an explicitly empty token.
        "sdk-python/lampos/client.py" => Some((
            "f446ebd9ad0dbe0bf970d17ee3c677d444e576eddf3ce378bc8ea9c515e447f7",
            "14987d80bd70a1f52fb029ea2d6e7556f8a23ba2c533b479209a61a714acc481",
        )),
        // Prefer PAI_LOG.
        "sdk-python/lampos/debug.py" => Some((
            "9f71d4456cfa66af6446902392557e79ba4ea7726ba17a50a84a2f5365b3d948",
            "2a45ebff2e4f7d9918317623abdb2d0c2f6b818db7112d8c460424ee915c7e15",
        )),
        // Prefer PAI_HOME.
        "sdk-python/lampos/keys.py" => Some((
            "03e0ca1cd936142b02a6f61adb70c700561f8eca363bc563f89ed59cf69823a8",
            "7ec1166553eafb32149ca7991a9a8de247aa9b189e6e7efe735eb28e574e9f67",
        )),
        // Subscribe to robot/pause alongside lamp/pause.
        "sdk-python/lampos/push.py" => Some((
            "fc539b0aabe4d4c15cdbda4cdf1d2296189d25b9b1416e88a9119ef5ca437a2d",
            "0f5fa3e077ad3022fb4fc76e3b2fe14d744ca9dfc1043f8f4d23db323cfd973c",
        )),
        // #11079: FakeLamp's `app.took` answers `taken` as the lamp does (only for a turn
        // `trigger()` named, once).
        "sdk-python/lampos/testing.py" => Some((
            "d31cc3e84643974a284de97934d808750bb3f50ac0fd1709f894cddc23b4d04f",
            "bb4586cb09bf8c363d242f63cfb6d379ba2ad5f56af96a2ef7f593a78e93f364",
        )),
        // Prefer PAI account, store and token settings.
        "sdk-python/lampos/store.py" => Some((
            "6ae5028553340b6c6126045ca93816db8742f03ff6dbbe286a8afaf7fd47473d",
            "87323cdbf1e9dc836d6ff95f7f2fd64ac797b37cbcc91704a0a129e2cfa76d15",
        )),
        _ => None,
    }
}

// #9961 (train 7.2) deliberately adds these lines to every namespace script
// the build writes for the product: the old name of each folder the
// namespace shows, as the move leaves it on the lamp. Allow only this exact
// change, once, before comparing with 21233.
const OLD_NAMES: &str = concat!(
    "# A moved folder's old name, a link on the lamp (#9961), is shown here too: launchers name it as text.\n",
    "for n in \"$H\" \"$W\"; do on=${n#/var/lib/}; on=${on%%/*}; case $on in pai-?*) [ -L \"/var/lib/lampos-${on#pai-}\" ] || ln -s \"$on\" \"/var/lib/lampos-${on#pai-}\" || fail \"old name of $n not shown\" ;; esac; done; unset n on\n",
    "if [ -n \"$K\" ]; then mkdir /var/lib/lampOS && ln -s ../pai/skills /var/lib/lampOS/skills || fail \"old name of $K not shown\"; fi\n",
);

// `text` with each `(old, new)` made, each `old` found exactly once.
fn once(name: &str, text: &str, edits: &[(&str, &str)]) -> String {
    let mut text = text.to_owned();
    for (old, new) in edits {
        assert_eq!(text.matches(old).count(), 1, "{name}: {old:?}");
        text = text.replacen(old, new, 1);
    }
    text
}

fn difference(name: &str, actual: &[u8]) -> Option<String> {
    let stripped;
    let actual = match std::str::from_utf8(actual) {
        Ok(text) if name.ends_with("-ns") && text.matches(OLD_NAMES).count() == 1 => {
            stripped = text.replacen(OLD_NAMES, "", 1);
            stripped.as_bytes()
        }
        _ => actual,
    };
    let text = expected_files()
        .get(name)
        .unwrap_or_else(|| panic!("unexpected installed file {name}"));
    if let Some((original, installed)) = installed_digests(name) {
        use pai_update::manifest::sha256_hex;
        assert_eq!(
            sha256_hex(text.as_bytes()),
            original,
            "{name}: changed 21233 fixture"
        );
        let digest = sha256_hex(actual);
        return (digest != installed)
            .then(|| format!("{name}: expected reviewed bytes {installed}, installed {digest}"));
    }
    // Exact compatibility edits applied after the installed-name replay.
    let mut expected = match name {
        // #9961 (the Lead's rule): the old agent folder's name is one link to
        // the new folder, never a link to a socket that may not be there.
        "pai.conf" => {
            let old = "L+ /run/lampos-agent/agent.sock - - - - /run/pai-agent/agent.sock\n";
            assert!(text.contains(old), "{name}: old agent socket link missing");
            text.replacen(
                old,
                concat!(
                    "# The old name points at the new folder (#9961): never dangling, the socket shows through it only while it is on.\n",
                    "L+ /run/lampos-agent - - - - /run/pai-agent\n",
                ),
                1,
            )
        }
        "product/pai-app@.service" | "product/pai-app-net@.service" => text.replacen(
            "BindReadOnlyPaths=/run/pai-apps\n",
            concat!(
                "BindReadOnlyPaths=/run/pai-apps\n",
                "# Older installed helpers use the old variable or the fixed path directly.\n",
                "BindReadOnlyPaths=/run/pai-apps:/run/lampos-apps\n",
            ),
            1,
        ),
        // #11108 adds one file alias after the private control socket is restored.
        name if name.contains("-tasks-true-") && name.ends_with("-ns") => {
            let restore = "if [ -n \"$L\" ]; then mkdir -p \"${L%/*}\" && touch \"$L\" && mount --move \"$S/l\" \"$L\" && ro \"$L\" || fail \"$L not shown\"; fi\n";
            let alias = "if [ -n \"$L\" ]; then mkdir /run/lampos-control && ln -s \"$L\" /run/lampos-control/control.sock || fail \"legacy control socket\"; fi\n";
            assert!(text.contains(restore), "{name}: control socket restore missing");
            text.replacen(restore, &format!("{restore}{alias}"), 1)
        }
        // #11176 keeps the setup check and removes the opt-in file condition.
        "product/pai-bridge.service" => text
            .replacen(
                "# Connect SDK is the kit switch; the organiser CLI writes the same setting.\n",
                "# After setup the kit is on unless the owner disables it in the app or CLI.\n",
                1,
            )
            .replacen(
                "ConditionPathExists=/etc/systemd/system/pai-control.service.d/developer.conf\n",
                "",
                1,
            )
            .replacen("runs as lampos", "runs as pai", 2)
            .replacen(
                "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
                concat!(
                    "# The updater still uses the old roots. The bridge runs from /opt/pai.\n",
                    "InaccessiblePaths=-/etc/lampOS -/opt/lampOS -/var/lib/lampOS -/var/lib/lampos-skills-state\n",
                    "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
                ),
                1,
            )
            .replacen(
                "InaccessiblePaths=-/var/lib/pai-journal ",
                "InaccessiblePaths=-/var/lib/lamp-journal -/var/lib/pai-journal ",
                1,
            ),
        // #11176 documents the new default.
        "product/pai-control.service" => text.replacen(
            concat!(
                "# installed and enabled on every lamp, and off unless the owner's developer setting in the app writes\n",
                "#   [Service]\n",
                "#   Environment=PAI_CONTROL=on\n",
                "# as a drop-in and restarts it. Off, the network door closes; product local sockets stay up.\n",
            ),
            concat!(
                "# After setup the LAN listener defaults on. The owner's Connect SDK choice or pai-setup kit off\n",
                "# closes it via the shared drop-in and restart. Local sockets stay up. Clients here still pair.\n",
            ),
            1,
        ),
        // #11176 documents the new default.
        "sdk-python/lampos/errors.py" => text.replacen(
            "    \"off\": \"Developer access is off on this lamp: the owner turns it on in the app. For `pose`, the lamp's NPU service is off (its LAMP_NPU switch).\",\n",
            "    \"off\": \"Check whether the owner disabled Connect SDK. For `pose`, check the lamp's NPU service.\",\n",
            1,
        ),
        "product/pai-peek.service" => text.replacen("$$LAMP_PEEK", "$${PAI_PEEK-$$LAMP_PEEK}", 1),
        "product/pai-schedule.service" => {
            text.replacen("--zone ${PAI_ZONE}", "--zone environment", 1)
        }
        // The eyes' visits follow the owner's opt-in on seen/opt_in, deliberately
        // (docs/seen.md, "The opt-in on the bus"): pai-eyes no longer loads
        // pai-seen's visits file or passes `--visits`, and pai-seen no longer
        // keeps the file, nor the runtime folder that held only it. Each exact
        // edit is found once.
        "product/pai-eyes.service" => once(
            name,
            text,
            &[
                (
                    "# pai-seen reads the camera from camera/image (#10152). Its unit keeps\n\
                     # eyes-visits.env (`pai-seen visits`), which sets PAI_EYES_VISITS=--visits on:\n\
                     # humans/familiar, the level of the one at the lamp with no name, face or picture (PAI_BUS=on above; the first\n\
                     # builder's yes on #6543). \"-\": no file, no visits.\n\
                     Environment=PAI_EYES_VISITS=\n\
                     EnvironmentFile=-/run/pai-seen/eyes-visits.env\n",
                    "# Visits (humans/familiar, the level of the one at the lamp with no name, face or picture) are counted only while\n\
                     # pai-seen says on seen/opt_in that the owner's opt-in stands, taken from pai-seen.service alone (#10152; eyes.md).\n",
                ),
                (
                    " --photo-dir /run/pai-photos $PAI_EYES_VISITS\n",
                    " --photo-dir /run/pai-photos\n",
                ),
            ],
        ),
        "product/pai-seen.service" => once(
            name,
            text,
            &[
                (
                    "# After the voice (its say socket says the opt-in back), and before the eyes, so the visits file\n\
                     # below is there when the eyes start and read it.\n",
                    "# After the voice (its say socket says the opt-in back), and before the eyes, so seen/opt_in, whose yes the\n\
                     # eyes count visits by, is said as they start.\n",
                ),
                (
                    "# The eyes' visits file (eyes-visits.env, read by pai-eyes.service), kept at every start.\n\
                     ExecStartPre=/opt/pai/seen/current/pai-seen visits --folder /run/pai-seen\n",
                    "",
                ),
                (
                    "# besides the eyes that does.\n",
                    "# besides the eyes that does. Whether the opt-in stands is said on seen/opt_in (docs/seen.md), which the eyes\n\
                     # take from this unit alone; it replaced the eyes' visits file this unit kept, so it has no runtime folder.\n",
                ),
                (
                    "# Its own state, private and writable (the said-back record), and the eyes' visits file, kept\n\
                     # across its own stop and restart.\n\
                     StateDirectory=pai-seen\n\
                     StateDirectoryMode=0700\n\
                     RuntimeDirectory=pai-seen\n\
                     RuntimeDirectoryMode=0700\n\
                     RuntimeDirectoryPreserve=yes\n",
                    "# Its own state, private and writable (the said-back record).\n\
                     StateDirectory=pai-seen\n\
                     StateDirectoryMode=0700\n",
                ),
            ],
        ),
        // #10971 deliberately synchronized the title across the three schema copies.
        "sdk-python/lampos/skill-format.schema.json" => text.replacen(
            r#""title": "lampOS skill.toml, format 1""#,
            r#""title": "PhysicalAI skill.toml, format 1""#,
            1,
        ),
        _ => text.clone(),
    };
    // #10797 deliberately turns the eyes' gaze on in the product: pai-eyes and
    // pai-npu add `,gaze` to PAI_EYES_NPU, each with its comment. Keep the
    // original fixtures and allow only this exact change.
    let gaze = match name {
        "product/pai-eyes.service" => Some(
            "# `,gaze`: the largest face's gaze from its mesh and the NPU's gaze model, said as `looking` on\n\
             # humans/faces/tracked (docs/eyes.md, \"Whether a face looks at the lamp\"); the mesh alone until the model is fetched.\n",
        ),
        "product/pai-npu.service" => Some(
            "# `,gaze`: the gaze model (ETH-XGaze ResNet-18), from the Store's gaze/ folder: whether a face looks at the lamp.\n",
        ),
        _ => None,
    };
    if let Some(comment) = gaze {
        expected = expected.replacen(
            "Environment=PAI_EYES_NPU=on,mesh,print,asd\n",
            &format!("{comment}Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze\n"),
            1,
        );
    }
    // The consent topic deliberately moves pai-seen's and pai-eyes' yes onto
    // `consent/state`: pai-seen's unit drops `--opt-in-folder` and both units'
    // comments say where the yes comes from. Keep the original fixtures and allow
    // only these exact changes.
    if name == "product/pai-seen.service" {
        expected = expected
            .replacen(
                "# The owner's yes, /var/lib/pai/consent/seen-activity.json, only read here, as a member of lampos\n\
                 # (the folder is root:lampos 0750, the file 0640 root:lampos, written by the voice and the app's root\n\
                 # path; any forget removes it). pai-seen never writes the consent folder: under ProtectSystem=strict\n\
                 # it can't. Its \"said once\" record goes in its own state folder below.\n",
                "# The owner's yes comes on consent/state, from the voice's service alone (pai_msgs::ConsentState, seen.md):\n\
                 # pai-seen neither reads nor writes /var/lib/pai/consent, the voice's and root's helper's own store\n\
                 # (under ProtectSystem=strict it can't write it). Its \"said once\" record goes in its own state folder below.\n",
                1,
            )
            .replacen(
                " --opt-in-folder /var/lib/pai/consent --state-folder",
                " --state-folder",
                1,
            );
    }
    if name == "product/pai-eyes.service" {
        expected = expected.replacen(
            "# lamp's kept yes, for everyone it sees, in /var/lib/pai/consent/face-expressions.json (privacy-switch.md). The mesh\n",
            "# lamp's yes, for everyone it sees, on consent/state, taken from the voice's service alone (privacy-switch.md). The mesh\n",
            1,
        );
    }
    // Root's helper no longer restarts pai-ears after the app's room sounds
    // yes: its unit's two comments say so, exactly.
    if name == "product/pai-setup-change@.service" {
        expected = once(
            name,
            &expected,
            &[
                (
                    "# holding the same lock. The owner's two yeses from the app (#5500): written or removed, and after a\n\
                     # new room sounds yes pai-ears restarted once no update is at work. The app's restart and shutdown too (#2193, #3697):\n",
                    "# holding the same lock. The owner's two yeses from the app (#5500): written or removed; nothing restarts, the parts\n\
                     # follow them on consent/state, said by pai-voice (#11414). The app's restart and shutdown too (#2193, #3697):\n",
                ),
                (
                    "# and after a new room sounds yes pai-ears' try-restart under the same lock; the privacy light's look\n",
                    "# which pai-voice says on consent/state (#11414); the privacy light's look\n",
                ),
            ],
        );
    }
    // And each reader of a yes is kept out of the consent folder, which it
    // no longer reads: one line after a hide the unit had.
    let hidden = "# The consent folder is the voice's and root's helper's own: this part takes its yes on consent/state (#11414).\n\
                  InaccessiblePaths=-/var/lib/pai/consent\n";
    let after = [
        ("pai-eyes.service", "InaccessiblePaths=-/run/pai-apps\n"),
        (
            "pai-ears.service",
            "InaccessiblePaths=-/run/pai-eyes-image\n",
        ),
        (
            "pai-seen.service",
            "InaccessiblePaths=-/run/pai-eyes -%S/pai-eyes -/run/pai-eyes-kept -/run/pai-photos -/var/lib/pai-control\n",
        ),
        (
            "pai-skills.service",
            "InaccessiblePaths=-/run/pai-eyes-image\n",
        ),
    ];
    // The product's units only: a lamp's own folder (lamp-4ace, lamp-52e6)
    // keeps its units as they were.
    if let Some((_, line)) = after
        .iter()
        .find(|(unit, _)| name.strip_prefix("product/") == Some(*unit))
    {
        assert_eq!(expected.matches(line).count(), 1, "{name}: {line}");
        expected = expected.replacen(line, &format!("{line}{hidden}"), 1);
    }
    let expected = expected.into_bytes();
    (actual != expected).then(|| {
        let offset = actual
            .iter()
            .zip(&expected)
            .position(|(a, b)| a != b)
            .unwrap_or(actual.len().min(expected.len()));
        format!(
            "{name} differs from build 21233 at byte {offset}, check the installed bytes before changing the fixture"
        )
    })
}

fn compare(name: &str, actual: &[u8]) {
    if let Some(message) = difference(name, actual) {
        panic!("{message}");
    }
}

#[test]
fn the_installer_and_generated_scripts_keep_their_shipped_bytes() {
    // Both original updater slices survive alongside the renamed product ones.
    assert_eq!(install::PRODUCT.len(), 67);
    let mut errors = Vec::new();
    generated(|name, actual| {
        if let Some(message) = difference(name, actual) {
            errors.push(message);
        }
    });
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn the_published_units_and_installed_skills_keep_their_shipped_bytes() {
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("lamp-update"), "update").unwrap();
    let os = Path::new("../..");
    let build = pai_update::publish::make(
        out.path(),
        &os.join("deploy"),
        &os.join("../skills"),
        "lamp-voice",
        7,
        &"c".repeat(40),
        "https://channel.test/build-7/",
        None,
        Vec::new(),
    )
    .unwrap();
    for unit in &build.units {
        compare(
            &format!("{}/{}", unit.lamp, unit.on_lamp()),
            &fs::read(out.path().join(unit.file_name())).unwrap(),
        );
    }
    assert_eq!(build.units.len(), 83);
    compare(
        "lamp-product-skills",
        &fs::read(out.path().join(pai_update::product_skills::BUNDLE)).unwrap(),
    );
}

#[test]
fn the_staged_python_tree_keeps_its_paths_and_bytes() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("usr/local/lib/lampos/sdk-python");
    fs::create_dir_all(dir.parent().unwrap()).unwrap();
    sdk_tree::write(root.path()).unwrap();
    assert!(sdk_tree::present(root.path()));
    assert_eq!(sdk_tree::FILES.len(), 69);
    for (name, _) in sdk_tree::FILES {
        compare(
            &format!("sdk-python/{name}"),
            &fs::read(dir.join(name)).unwrap(),
        );
    }
}
