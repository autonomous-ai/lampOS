use super::*;
use std::os::unix::fs::symlink;

fn fixture() -> (tempfile::TempDir, Manifest) {
    let tmp = tempfile::tempdir().unwrap();
    let digest = manifest::sha256_hex(b"candidate");
    let build: Manifest = serde_json::from_value(serde_json::json!({
        "schema":1,"channel":"lamp-voice","sequence":23,"commit":"a".repeat(40),
        "files_url":"https://example.org/","files":[{"name":"pai-tasks","size":9,"sha256":digest}],
        "units":[],"min_updater":17,"rollout_bps":1000
    }))
    .unwrap();
    (tmp, build)
}

fn put(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let out = path(root, name, true).unwrap();
    records::write_whole(&out, bytes, 0o755).unwrap();
    out
}

const OPEN: &[u8] = include_bytes!(
    "../../../../tests/fixtures/21233/skills-true-tasks-true-one-path-true/openclaw.fixture"
);
const NS: &[u8] = include_bytes!(
    "../../../../tests/fixtures/21233/skills-true-tasks-true-one-path-true/openclaw-ns.fixture"
);

#[test]
fn stock_scripts_follow_all_six_shipped_profiles() {
    for skills in [false, true] {
        for (tasks, one_path) in [(false, false), (true, false), (true, true)] {
            let shown = Shown {
                skills,
                tasks,
                one_path,
            };
            let folder =
                format!("tests/fixtures/21233/skills-{skills}-tasks-{tasks}-one-path-{one_path}");
            for &(name, _) in FILES {
                if name == LAUNCHER || (name == "hermes-ns" && one_path) {
                    continue;
                }
                let base = if matches!(
                    name,
                    "codex" | "claude" | "hermes-run-env.sh" | "harness-hook"
                ) {
                    "tests/fixtures/21233"
                } else {
                    &folder
                };
                let bytes = fs::read(format!("{base}/{name}.fixture")).unwrap();
                let new = script(name, &manifest::sha256_hex(&bytes)).unwrap();
                match name {
                    "agent-ns" => assert_eq!(new, wrapper::ns_text(shown)),
                    "hermes" => assert_eq!(new, hermes_install::wrapper_for(shown)),
                    "hermes-ns" => assert_eq!(new, hermes_install::ns_text(skills, tasks)),
                    "openclaw" => assert_eq!(new, openclaw_install::wrapper_text_for(shown)),
                    "openclaw-ns" => assert_eq!(new, openclaw_install::ns_text(shown)),
                    "hermes-gateway-ns" => assert_eq!(new, hermes_gateway::ns_text(shown)),
                    "claude-ns" | "codex-ns" => assert_eq!(
                        new,
                        tap_install::ns_text(
                            tap_install::named(name.trim_end_matches("-ns")).unwrap(),
                            shown
                        )
                    ),
                    "codex" | "claude" => {
                        let generic = fs::read_to_string(format!("{folder}/example-agent.fixture"))
                            .unwrap()
                            .replace("example", name);
                        assert_eq!(
                            script(name, &manifest::sha256_hex(generic.as_bytes())).unwrap(),
                            wrapper::text_for(name, shown).unwrap()
                        );
                        assert_eq!(new, tap_install::named(name).unwrap().wrapper_text);
                    }
                    _ => assert!(!new.is_empty()),
                }
            }
        }
    }
}

#[test]
fn wrapper_cut_after_backup_can_resume_or_reverse_with_the_original_inode() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    let original = put(root, openclaw_install::WRAPPER, OPEN);
    let old_ns = put(root, "/usr/local/lib/lampos/openclaw-ns", NS);
    let inode = fs::metadata(&original).unwrap().ino();
    let saved = Helpers::capture(root).unwrap();
    let saved: Helpers = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    for resume in [false, true] {
        publish(
            &original,
            &original.with_file_name(".openclaw.pai-original"),
        )
        .unwrap();
        if resume {
            for _ in 0..2 {
                saved.install(root, &build).unwrap();
            }
            assert_eq!(
                fs::read_to_string(&original).unwrap(),
                openclaw_install::wrapper_text_for(openclaw_install::shown(true, true))
            );
            assert_eq!(fs::read(&old_ns).unwrap(), NS);
        }
        for _ in 0..2 {
            saved.restore(root, &build).unwrap();
        }
        assert_eq!(fs::read(&original).unwrap(), OPEN);
        assert_eq!(fs::metadata(&original).unwrap().ino(), inode);
    }
}

#[test]
fn foreign_wrapper_linked_helper_and_changed_candidate_are_refused() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    assert!(path(root, "/usr/../bin", true).is_err());
    assert!(path(root, "//usr/local/bin", true).is_err());
    put(root, openclaw_install::WRAPPER, b"local program");
    assert!(Helpers::capture(root).is_err());
    let original = put(root, openclaw_install::WRAPPER, OPEN);
    assert!(Helpers::capture(root).is_err());
    let ns = path(root, "/usr/local/lib/lampos/openclaw-ns", true).unwrap();
    symlink(&original, &ns).unwrap();
    assert!(Helpers::capture(root).is_err());
    fs::remove_file(ns).unwrap();
    put(root, "/usr/local/lib/lampos/openclaw-ns", NS);
    let saved = Helpers::capture(root).unwrap();
    saved.install(root, &build).unwrap();
    fs::write(&original, b"changed").unwrap();
    assert!(saved.restore(root, &build).is_err());
    assert_eq!(fs::read(&original).unwrap(), b"changed");
}

#[test]
fn skill_start_uses_only_the_staged_signed_binary() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    let original = put(root, "/usr/local/lib/lampos/skill-start", b"original");
    let location = format!("/opt/pai/tasks/{}/pai-tasks", build.files[0].sha256);
    let saved = Helpers::capture(root).unwrap();
    put(root, &location, b"wrong");
    assert!(saved.install(root, &build).is_err());
    put(root, &location, b"candidate");
    saved.install(root, &build).unwrap();
    let live = root.join("usr/local/lib/pai/skill-start");
    assert_eq!(fs::read(&live).unwrap(), b"candidate");
    saved.restore(root, &build).unwrap();
    assert!(!live.exists());
    assert_eq!(fs::read(original).unwrap(), b"original");
}

#[test]
fn staged_wrapper_is_reserved_and_only_the_signed_replacement_is_withdrawn() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    let original = put(root, openclaw_install::WRAPPER, OPEN);
    put(root, "/usr/local/lib/lampos/openclaw-ns", NS);
    let saved = Helpers::capture(root).unwrap();
    let stage = put(root, "/usr/local/bin/.openclaw.pai-stage", b"foreign");
    assert!(Helpers::capture(root).is_err());
    assert!(saved.restore(root, &build).is_err());
    assert_eq!(fs::read(&stage).unwrap(), b"foreign");
    fs::write(
        &stage,
        openclaw_install::wrapper_text_for(openclaw_install::shown(true, true)),
    )
    .unwrap();
    saved.restore(root, &build).unwrap();
    assert_eq!(fs::read(original).unwrap(), OPEN);
    assert!(!stage.exists());
}

#[test]
fn gateway_requires_the_stock_wrapper_namespace_and_hook() {
    let (tmp, _) = fixture();
    let root = tmp.path();
    put(root, openclaw_install::WRAPPER, OPEN);
    put(root, "/usr/local/lib/lampos/openclaw-ns", NS);
    assert!(
        !Helpers::capture(root)
            .unwrap()
            .gateway_ready("lamp-openclaw-gateway.service")
    );
    put(
        root,
        "/usr/local/lib/lampos/ns-bin/harness",
        include_bytes!("../../../../tests/fixtures/21233/harness-hook.fixture"),
    );
    let helpers = Helpers::capture(root).unwrap();
    assert!(helpers.gateway_ready("lamp-openclaw-gateway.service"));
    assert!(!helpers.gateway_ready("lamp-hermes-gateway.service"));
}
