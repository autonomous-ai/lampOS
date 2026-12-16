//! S5 bench assets. No product writes. See agents/README.md.
use pai_update::{
    agent_ns::wrapper,
    hermes_install::{self, Shown},
    migration::inventory,
    openclaw_install, tap_install,
};
use std::{collections::BTreeMap, fs, os::unix::fs::symlink, path::Path};

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn links(root: &Path) -> Result<(), String> {
    let mut failed = Vec::new();
    for (name, target) in [
        ("codex", "@openai/codex/bin/codex.js"),
        ("claude", "@anthropic-ai/claude-code/bin/claude.exe"),
        ("openclaw", "openclaw/openclaw.mjs"),
    ] {
        let old = root.join(name);
        let modules = old.join(format!("var/lib/lampos-{name}/npm/node_modules"));
        put(&modules, target, "synthetic entry");
        fs::create_dir(modules.join(".bin")).unwrap();
        inventory::preflight(&old, &[1; 32])?;
        symlink(format!("../{target}"), modules.join(".bin").join(name)).unwrap();
        if let Err(reason) = inventory::preflight(&old, &[1; 32]) {
            eprintln!("{name} with .bin link: {reason}");
            failed.push(name);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("preflight blocked for {failed:?}"))
    }
}

fn main() -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    match std::env::args().nth(1).as_deref() {
        Some("links") => return links(&root),
        Some("assets") => (),
        _ => return Err("expected links or assets".into()),
    }
    let shown = Shown {
        skills: true,
        tasks: true,
        one_path: true,
    };
    let mut files = BTreeMap::from([
        (wrapper::NS.to_string(), wrapper::ns_text(shown)),
        (
            hermes_install::WRAPPER.to_string(),
            hermes_install::wrapper_for(shown),
        ),
        (
            openclaw_install::WRAPPER.to_string(),
            openclaw_install::wrapper_text_for(shown),
        ),
        (
            openclaw_install::NS.to_string(),
            openclaw_install::ns_text(shown),
        ),
    ]);
    for e in tap_install::ENGINES {
        files.insert(e.wrapper.into(), e.wrapper_text.into());
        files.insert(e.ns.into(), tap_install::ns_text(e, shown));
    }
    let old = root.join("old");
    let stage = root.join("stage");
    put(&old, "var/lib/lampOS/skills/installed", "original-skill");
    let probe = include_str!("agents/probe.py");
    for (path, text) in [
        ("lampos-hermes/.local/bin/hermes", probe),
        ("lampos-openclaw/npm/node_modules/.bin/openclaw", probe),
        ("lampos-openclaw/node/bin/node", probe),
        (
            "lampos-claude/npm/node_modules/@anthropic-ai/claude-code-linux-arm64/claude",
            probe,
        ),
        (
            "lampos-codex/npm/node_modules/@openai/codex/bin/codex.js",
            "guest",
        ),
        ("lampos-cloud/hermes-token", "synthetic"),
        ("lampos-hermes/owner-marker", "hermes"),
        ("lampos-openclaw/owner-marker", "openclaw"),
        ("lampos-claude/home/owner-marker", "claude"),
        ("lampos-codex/home/owner-marker", "codex"),
    ] {
        put(&old.join("var/lib"), path, text);
    }
    // The tap installer recognizes a tree by its lock and installed package versions.
    for engine in tap_install::ENGINES {
        let home = old.join(format!("var/lib/lampos-{}", engine.name));
        fs::create_dir(home.join("work")).unwrap();
        put(&home, "npm/package-lock.json", engine.lockfile);
        for pin in &engine.pins {
            put(
                &home,
                &format!("npm/{}/package.json", pin.key),
                &serde_json::json!({"version":pin.version}).to_string(),
            );
        }
        for (path, text) in engine.config {
            put(
                &home,
                path.strip_prefix(engine.place)
                    .unwrap()
                    .trim_start_matches('/'),
                text,
            );
        }
    }
    let key = [1; 32];
    let plan = inventory::preflight(&old, &key)?;
    for (_, dest) in plan.paths() {
        fs::create_dir_all(stage.join(dest).parent().unwrap()).unwrap();
    }
    plan.duplicate(&old, &stage, &key)?;
    plan.verify(&old, &stage, &key)?;
    for (from, to) in plan.paths() {
        collect(&stage, &stage.join(to), &mut files);
        eprintln!("{from} -> {to} verified");
    }
    // Refresh only the entry points outside the copied tree.
    for engine in tap_install::ENGINES {
        for path in [engine.wrapper, engine.ns] {
            put(&stage, path.trim_start_matches('/'), &files[path]);
        }
        assert!(tap_install::present(&stage, engine, shown));
        eprintln!("{} recognized with copied pins", engine.name);
    }
    println!(
        "{}\nrun({})",
        include_str!("agents/run.py"),
        serde_json::to_string(&files).unwrap()
    );
    Ok(())
}

fn collect(root: &Path, at: &Path, files: &mut BTreeMap<String, String>) {
    if at.is_dir() {
        for child in fs::read_dir(at).unwrap() {
            collect(root, &child.unwrap().path(), files);
        }
    } else {
        files.insert(
            format!("/{}", at.strip_prefix(root).unwrap().display()),
            fs::read_to_string(at).unwrap(),
        );
    }
}
