//! Stable 21233 (0fc31b4f00). Compare output, including comments, before a
//! source rename can turn a known installed file into an apparent local edit.
//! The fixture provenance and deliberate exceptions are in docs/updates.md.

use std::{fs, path::Path};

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
        ("lampos.conf", install::TMPFILES),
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

fn compare(name: &str, actual: &[u8]) {
    let path = Path::new(STABLE).join(format!("{name}.fixture"));
    let mut expected = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // #10529 (#11329) drops the LAMP_MEMORY_HITS_PLACES_20 line and its comment
    // from the product unit only; #9774 (#11489) drops LAMP_MEMORY_ABOUT_ME_NARROW
    // and rewords the about-me comment; #10529 g5 (#11513) drops
    // LAMP_MEMORY_OVERALL_SPAN and its comment; #10529 g8 (#11530) drops
    // LAMP_MEMORY_NOTE_ABOUT_MOST; #10529 g7 (#11528) drops
    // LAMP_MEMORY_NOTICED_IN_RANK. Pin the 21233 fixture and the reviewed bytes.
    if name == "product/lamp-voice.service" {
        use pai_update::manifest::sha256_hex;
        assert_eq!(
            sha256_hex(&expected),
            "d4519477c60bb637a0bb1ccef6b85466463502282c4e6d4b7621aad026c84df8",
            "{name}: changed 21233 fixture"
        );
        let digest = sha256_hex(actual);
        assert_eq!(
            digest, "823949fb889339fad0e17e3d5a4191ed23f4509aac07e2b880658552ce516644",
            "{name}: expected the reviewed bytes, installed {digest}"
        );
        return;
    }
    // #10529 g7 (#11528) rewords the meaning-search comment (a fused recall
    // keeps fusion's order). Pin the 21233 fixture and the reviewed bytes.
    if name == "product/lamp-memory.service" {
        use pai_update::manifest::sha256_hex;
        assert_eq!(
            sha256_hex(&expected),
            "80339cdf4ee90f1cb43c0f461e6d86c2c95ef27dd8be642e7e415112462f2877",
            "{name}: changed 21233 fixture"
        );
        let digest = sha256_hex(actual);
        assert_eq!(
            digest, "972634abb61c8edba5fafdbd44e926c4324d09dc02e646869ac66b9dbc1a6e2a",
            "{name}: expected the reviewed bytes, installed {digest}"
        );
        return;
    }
    // #10971 deliberately synchronized the title across the three schema copies.
    // Keep the original fixture and allow only this exact change.
    if name == "sdk-python/lampos/skill-format.schema.json" {
        expected = String::from_utf8(expected)
            .unwrap()
            .replacen(
                r#""title": "lampOS skill.toml, format 1""#,
                r#""title": "PhysicalAI skill.toml, format 1""#,
                1,
            )
            .into_bytes();
    }
    if actual != expected {
        let offset = actual
            .iter()
            .zip(&expected)
            .position(|(a, b)| a != b)
            .unwrap_or(actual.len().min(expected.len()));
        panic!(
            "{name} differs from build 21233 at byte {offset}, check the installed bytes before changing the fixture"
        );
    }
}

#[test]
fn the_installer_and_generated_scripts_keep_their_shipped_bytes() {
    assert_eq!(install::PRODUCT.len(), 65);
    generated(compare);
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
