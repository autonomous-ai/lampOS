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
        // #10529 moves the voice rules and core skills into code. Pin the
        // mapped 21233 originals and the reviewed rebuild outputs separately.
        "sdk-python/lampos/skill-format.schema.json" => Some((
            "9b7da564b75e6745658111726aee6b801f0a8431f42104c1832a09591e13c5cd",
            "f4dbc0795e93c7ee844c2e4ec45dd1cbe4df4b8dc4fc27faa808ef78f725b1cd",
        )),
        "lamp-4ace/pai-voice.service" => Some((
            "8fb512a48975ebf68ff943838fe0cd02b1409e0a488b29f8d89e3d011fb04ebe",
            "819cd70bf83ff4607b26bbc3cc59148de956b90414f03cab6622faa4bc5d1c8c",
        )),
        "product/pai-actions.service" => Some((
            "6e680acdbf38ab313139f60e7cc0c88bea51c25b050c7c72c5ccc049478ab5dc",
            "a79faa3852d2990aefcaba5a265a7ff8cbac324ef3b334ad974949c505ef1645",
        )),
        "product/pai-body.service" => Some((
            "30702fce15eb61073e619e9135de521ef2eb9c7e82c04ed2b251e219d8d8d73d",
            "3af00e83641f979e0646c9eebedb03748b47a14432213b11d8c08339c792363b",
        )),
        "product/pai-cloud.service" => Some((
            "5bda57c15022d0d8127bb74bb277ce3e1dfad0fc98b0f7b7087f46e7f96e866c",
            "405c28cab4b99ed58b14967a8d89ed1e15bbb8d11967e724161b9d85337e8a8e",
        )),
        "product/pai-controls.service" => Some((
            "70ef69217a0a47127799487dc0921ae8045b0850b7de72591491f777471a7127",
            "52d39d2989447202e976cab8856c3c4b63f933f589b60ebcded3c111afca9d58",
        )),
        "product/pai-setup-reset.service" => Some((
            "deaec2a10e74971cb3576aaf42355e1e0f178036324143788d8af8a787cc0faa",
            "a4be927532be38d6e779ccf2ce6d09b746977cb13050ecb179830545b9b42950",
        )),
        "product/pai-skills-manage@.service" => Some((
            "2db06d2395e44b84050ef7aba8e9ea7690bffffabedf6dceb54e07263e02e29c",
            "a44450ddc11421cc3d201fbbafd3c21346452f12ef012dc94132145a5d0e828e",
        )),
        "product/pai-skills.service" => Some((
            "2585c6d10978bcfba318296a2a9db21086e13b0d0d13367b68e60f764d583613",
            "46c4c0ff7aff436ea35835c696f45ae29accc1f634e1199823c728fd9af3a967",
        )),
        "product/pai-voice.service" => Some((
            "7cff9d8695d8a959c6e3a5b8a5c5f167e2d946f5297bc3db7f600040dd3c7e68",
            "3ea858383e1001e2214cd57fbf79d039b05bf70243c10c562abcac85e40cbe7c",
        )),
        "pai.conf" => Some((
            "6ae21dd9f62113adc56bb1ec936634fe92b00692e8c38dcdd533e8ad0f757b49",
            "5a79f261252a006c2790c6054a7e08cb6cd583b333d16eb02150f4f001ebda0d",
        )),
        // Eight new definitions and the revised FAQ bring the bundle to 100 files.
        // Pin both bundles so another edit, even in a comment, still fails.
        "lamp-product-skills" => Some((
            "84527224bb9cf941003ecd472cf75265aa715719d782857b26376547e1f0378a",
            "510bf5021380efa147672c22939d95b8aeef09ba258f33a670add52d6f6e2c0f",
        )),
        // Prefer PAI sockets and tokens, respecting an explicitly empty token.
        "sdk-python/lampos/client.py" => Some((
            "f446ebd9ad0dbe0bf970d17ee3c677d444e576eddf3ce378bc8ea9c515e447f7",
            "9a8e61f962999d4aeae5e4587cf427c15b7720a7c4c9fe7153e9d1a45d19a135",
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
        // Prefer PAI account, store and token settings.
        "sdk-python/lampos/store.py" => Some((
            "6ae5028553340b6c6126045ca93816db8742f03ff6dbbe286a8afaf7fd47473d",
            "87323cdbf1e9dc836d6ff95f7f2fd64ac797b37cbcc91704a0a129e2cfa76d15",
        )),
        _ => None,
    }
}

fn difference(name: &str, actual: &[u8]) -> Option<String> {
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
    let expected = match name {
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
        "product/pai-bridge.service" => text.replacen(
            "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
            concat!(
                "# The updater still uses the old roots. The bridge runs from /opt/pai.\n",
                "InaccessiblePaths=-/etc/lampOS -/opt/lampOS -/var/lib/lampOS -/var/lib/lampos-skills-state\n",
                "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
            ),
            1,
        ),
        "product/pai-peek.service" => text.replacen("$$LAMP_PEEK", "$${PAI_PEEK-$$LAMP_PEEK}", 1),
        "product/pai-schedule.service" => {
            text.replacen("--zone ${PAI_ZONE}", "--zone environment", 1)
        }
        "product/pai-eyes.service" => text
            .replacen(
                "Environment=PAI_EYES_VISITS=\n",
                "# Leave both keys unset here. An empty new key would override a legacy file.\n",
                1,
            )
            .replacen("$PAI_EYES_VISITS", "--visits environment", 1),
        _ => text.clone(),
    }
    .into_bytes();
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
