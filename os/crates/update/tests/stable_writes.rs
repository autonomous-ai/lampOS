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
    // #10758 hands lamp-cloud the reasoning agents' own model key, each file
    // with its blank fallback, after the fast brain's.
    if name == "product/lamp-cloud.service" {
        expected = String::from_utf8(expected).unwrap().replacen(
            "LoadCredential=own_deepseek.checked:/etc/lampOS/voice/own/deepseek.checked\n",
            concat!(
                "LoadCredential=own_deepseek.checked:/etc/lampOS/voice/own/deepseek.checked\n",
                "# The reasoning agents' own model (#10758, docs/cloud.md), when the app set one: the same files from the keys\n",
                "# helper's /etc/lampOS/voice/agents (beside its own/, never in it), as own_agents_<file>, each with its blank fallback first. The fast brain's above.\n",
                "SetCredential=own_agents_openai_compatible.key:\\n\n",
                "LoadCredential=own_agents_openai_compatible.key:/etc/lampOS/voice/agents/openai_compatible.key\n",
                "SetCredential=own_agents_openai_compatible.url:\\n\n",
                "LoadCredential=own_agents_openai_compatible.url:/etc/lampOS/voice/agents/openai_compatible.url\n",
                "SetCredential=own_agents_openai_compatible.model:\\n\n",
                "LoadCredential=own_agents_openai_compatible.model:/etc/lampOS/voice/agents/openai_compatible.model\n",
                "SetCredential=own_agents_openai_compatible.checked:\\n\n",
                "LoadCredential=own_agents_openai_compatible.checked:/etc/lampOS/voice/agents/openai_compatible.checked\n",
                "SetCredential=own_agents_openrouter.key:\\n\n",
                "LoadCredential=own_agents_openrouter.key:/etc/lampOS/voice/agents/openrouter.key\n",
                "SetCredential=own_agents_openrouter.model:\\n\n",
                "LoadCredential=own_agents_openrouter.model:/etc/lampOS/voice/agents/openrouter.model\n",
                "SetCredential=own_agents_openrouter.checked:\\n\n",
                "LoadCredential=own_agents_openrouter.checked:/etc/lampOS/voice/agents/openrouter.checked\n",
                "SetCredential=own_agents_gemini.key:\\n\n",
                "LoadCredential=own_agents_gemini.key:/etc/lampOS/voice/agents/gemini.key\n",
                "SetCredential=own_agents_gemini.model:\\n\n",
                "LoadCredential=own_agents_gemini.model:/etc/lampOS/voice/agents/gemini.model\n",
                "SetCredential=own_agents_gemini.checked:\\n\n",
                "LoadCredential=own_agents_gemini.checked:/etc/lampOS/voice/agents/gemini.checked\n",
                "SetCredential=own_agents_anthropic.key:\\n\n",
                "LoadCredential=own_agents_anthropic.key:/etc/lampOS/voice/agents/anthropic.key\n",
                "SetCredential=own_agents_anthropic.model:\\n\n",
                "LoadCredential=own_agents_anthropic.model:/etc/lampOS/voice/agents/anthropic.model\n",
                "SetCredential=own_agents_anthropic.checked:\\n\n",
                "LoadCredential=own_agents_anthropic.checked:/etc/lampOS/voice/agents/anthropic.checked\n",
                "SetCredential=own_agents_deepseek.key:\\n\n",
                "LoadCredential=own_agents_deepseek.key:/etc/lampOS/voice/agents/deepseek.key\n",
                "SetCredential=own_agents_deepseek.url:\\n\n",
                "LoadCredential=own_agents_deepseek.url:/etc/lampOS/voice/agents/deepseek.url\n",
                "SetCredential=own_agents_deepseek.checked:\\n\n",
                "LoadCredential=own_agents_deepseek.checked:/etc/lampOS/voice/agents/deepseek.checked\n",
            ),
            1,
        ).into_bytes();
    }
    // #10758: the keys helper also writes the agents' folder beside its own.
    if name == "product/lamp-setup-keys@.service" {
        expected = String::from_utf8(expected).unwrap().replacen(
            "ConfigurationDirectory=lampOS/voice/own\n",
            concat!(
                "ConfigurationDirectory=lampOS/voice/own\n",
                "# The reasoning agents' own model (#10758), beside the voice's folder, never in it.\n",
                "ConfigurationDirectory=lampOS/voice/agents\n",
            ),
            1,
        ).into_bytes();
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
