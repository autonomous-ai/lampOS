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
                let new = script(name, &manifest::sha256_hex(&bytes), None).unwrap();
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
                            script(name, &manifest::sha256_hex(generic.as_bytes()), None).unwrap(),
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
fn linked_helper_and_changed_candidate_are_refused() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    assert!(path(root, "/usr/../bin", true).is_err());
    assert!(path(root, "//usr/local/bin", true).is_err());
    // An old wrapper the updater does not know, or one without its
    // namespace, is the old OS's: carried, never refused.
    put(root, openclaw_install::WRAPPER, b"local program");
    assert!(Helpers::capture(root).is_ok());
    let original = put(root, openclaw_install::WRAPPER, OPEN);
    assert!(Helpers::capture(root).is_ok());
    // A namespace reached through a link is parked, never followed.
    let ns = path(root, "/usr/local/lib/lampos/openclaw-ns", true).unwrap();
    symlink(&original, &ns).unwrap();
    assert!(Helpers::capture(root).is_ok());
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

// Reconstruct the durable on-disk states after each individual operation,
// including a crash while rolling back a previously interrupted switch.
#[test]
fn every_wrapper_cut_restores_twice_then_retries() {
    for &(name, dest) in FILES
        .iter()
        .filter(|(_, path)| path.starts_with("/usr/local/bin/"))
    {
        let (tmp, build) = fixture();
        let root = tmp.path();
        let (profile, namespace) = match name {
            "hermes" => ("skills-true-tasks-true-one-path-true/", "agent-ns"),
            "openclaw" => ("skills-true-tasks-true-one-path-true/", "openclaw-ns"),
            "claude" => ("", "claude-ns"),
            "codex" => ("", "codex-ns"),
            _ => unreachable!(),
        };
        let old = fs::read(format!("tests/fixtures/21233/{profile}{name}.fixture")).unwrap();
        let helper = fs::read(format!(
            "tests/fixtures/21233/skills-true-tasks-true-one-path-true/{namespace}.fixture"
        ))
        .unwrap();
        put(root, &format!("/usr/local/lib/lampos/{namespace}"), &helper);
        let live = put(root, dest, &old);
        let inode = fs::metadata(&live).unwrap().ino();
        let saved = Helpers::capture(root).unwrap();
        let new = script(name, &saved.installed[name], None)
            .unwrap()
            .into_bytes();
        let slot = Slot::new(root, name, dest, false).unwrap();
        let stage = slot.stage();
        let temp = scratch(&stage);
        assert_eq!(
            temp,
            live.with_file_name(format!("..{name}.pai-stage.lamp-update"))
        );

        for cut in 0..=8 {
            match cut {
                0 => (), // No file created yet.
                1 => records::write_whole(&temp, b"", 0o700).unwrap(),
                2 => records::write_whole(&temp, &new[..new.len() / 2], 0o755).unwrap(),
                3 => records::write_whole(&temp, &new, 0o755).unwrap(),
                _ => {
                    records::write_whole(&stage, &new, 0o755).unwrap();
                    if cut >= 5 {
                        publish(&live, &slot.prior).unwrap();
                    }
                    if cut >= 6 {
                        publish(&stage, &live).unwrap();
                    }
                    if cut >= 7 {
                        withdraw(&live).unwrap();
                    }
                    if cut >= 8 {
                        publish(&slot.prior, &live).unwrap();
                    }
                }
            }
            for _ in 0..2 {
                saved.restore(root, &build).unwrap();
                assert_eq!(
                    fs::metadata(&live).unwrap().ino(),
                    inode,
                    "{name} cut {cut}"
                );
                assert_eq!(fs::read(&live).unwrap(), old);
                assert!(!temp.exists() && !stage.exists() && !slot.prior.exists());
            }
            saved.install(root, &build).unwrap();
            assert_eq!(fs::read(&live).unwrap(), new);
            saved.restore(root, &build).unwrap();
        }
    }
}

#[test]
fn partial_launcher_resumes_only_from_signed_bytes_and_reverses() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    let dest = openclaw_install::SKILL_START;
    put(root, "/usr/local/lib/lampos/skill-start", b"old");
    let saved = Helpers::capture(root).unwrap();
    let slot = Slot::new(root, LAUNCHER, dest, true).unwrap();
    let temp = scratch(&slot.stage());
    let source = format!("/opt/pai/tasks/{}/pai-tasks", build.files[0].sha256);
    records::write_whole(&temp, b"candi", 0o755).unwrap();
    assert!(Helpers::capture(root).is_err());
    put(root, &source, b"candi-fake");
    assert!(saved.restore(root, &build).is_err());
    assert_eq!(fs::read(&temp).unwrap(), b"candi");
    put(root, &source, b"candidate");
    saved.install(root, &build).unwrap();
    assert!(!temp.exists());
    assert_eq!(fs::read(&slot.live).unwrap(), b"candidate");
    saved.restore(root, &build).unwrap();
    records::write_whole(&temp, b"ca", 0o755).unwrap();
    saved.restore(root, &build).unwrap();
    saved.verify_restored(root).unwrap();
    assert!(!temp.exists());
}

#[test]
fn unknown_scratch_is_never_consumed_or_overwritten() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    put(root, openclaw_install::WRAPPER, OPEN);
    put(root, "/usr/local/lib/lampos/openclaw-ns", NS);
    let saved = Helpers::capture(root).unwrap();
    let slot = Slot::new(root, "openclaw", openclaw_install::WRAPPER, false).unwrap();
    let stage = slot.stage();
    let temp = scratch(&stage);
    let foreign = put(root, "/usr/local/bin/private", b"#!/bin/sh");
    for case in 0..5 {
        match case {
            0 => records::write_whole(&temp, b"unrelated", 0o755).unwrap(),
            1 => symlink(&foreign, &temp).unwrap(),
            2 => fs::hard_link(&foreign, &temp).unwrap(),
            3 => records::write_whole(&temp, b"#!/bin/sh", 0o777).unwrap(),
            _ => {
                let new = script("openclaw", &saved.installed["openclaw"], None).unwrap();
                records::write_whole(&stage, new.as_bytes(), 0o755).unwrap();
                records::write_whole(&temp, b"#!/bin/sh", 0o755).unwrap();
            }
        }
        let ino = fs::symlink_metadata(&temp).unwrap().ino();
        assert!(Helpers::capture(root).is_err());
        assert!(saved.install(root, &build).is_err());
        assert!(saved.restore(root, &build).is_err());
        assert_eq!(fs::symlink_metadata(&temp).unwrap().ino(), ino);
        assert_eq!(fs::read(&foreign).unwrap(), b"#!/bin/sh");
        assert_eq!(fs::read(&slot.live).unwrap(), OPEN);
        fs::remove_file(&temp).unwrap();
        saved.restore(root, &build).unwrap();
    }
}

// Scripts left by older factory images after their own 21233 round:
// Bench M2's 20540 lamp (#10966) and Core Loop's stock 20876 image.
const FACTORY: [(&str, &str); 4] = [
    (
        "agent-ns",
        "61f39db92c493946329887035a6b9886b4594167f5236311def96285dd819e12",
    ),
    (
        "openclaw-ns",
        "88802648fb23a1726ec88601144289c796316d6567dbc9ec05211959fdcdefad",
    ),
    (
        "agent-ns",
        "f3472ffecd2c8a43799fb468109c2d0c45b849044796dfe08004bc638ddc6291",
    ),
    (
        "openclaw-ns",
        "025b1519323df804ec2543d3a86b30ec008ea9876db182ddddf161bebc5c5002",
    ),
];

#[test]
fn older_factory_scripts_are_recognized_and_any_other_gets_the_builds_own() {
    let own = |name| script(name, &"0".repeat(64), None).unwrap();
    assert_eq!(own("agent-ns"), wrapper::ns_text(shipped()));
    for (name, digest) in FACTORY {
        assert!(known(name, digest), "{name} {digest}");
        assert!(script(name, digest, None).is_ok(), "{name} {digest}");
        let other = if name == "agent-ns" {
            "openclaw-ns"
        } else {
            "agent-ns"
        };
        assert!(!known(other, digest), "{other} {digest}");
        assert_eq!(script(other, digest, None).unwrap(), own(other));
    }
    let changed = format!("0{}", &FACTORY[0].1[1..]);
    assert_eq!(script("agent-ns", &changed, None).unwrap(), own("agent-ns"));
}

// The list comes from os/tools/agent-script-history.py. One line per
// script and digest, a profile a lamp can hold, and every name checked.
#[test]
fn recognized_list_is_one_line_per_digest_with_a_real_profile() {
    let mut seen = std::collections::BTreeSet::new();
    for line in include_str!("scripts.txt").lines() {
        let fields: Vec<_> = line.split(' ').collect();
        let [name, digest, profile] = fields[..] else {
            panic!("{line}")
        };
        assert!(
            FILES.iter().any(|&(n, _)| n == name) && name != LAUNCHER,
            "{line}"
        );
        assert!(
            digest.len() == 64 && manifest::is_lower_hex(digest),
            "{line}"
        );
        let bits = profile.strip_prefix("generic").unwrap_or(profile);
        let from_wrapper = name == "openclaw-ns" && matches!(profile, "01w" | "11w");
        assert!(
            from_wrapper
                || profile == "fixed"
                || matches!(bits, "000" | "010" | "011" | "100" | "110" | "111"),
            "{line}"
        );
        assert!(seen.insert((name, digest)), "{line}");
        let wrapper = from_wrapper.then_some(OPENCLAW_OFF);
        assert!(script(name, digest, wrapper).is_ok(), "{line}");
    }
}

// The lamp's own OpenClaw wrapper, as the 12-16 Nov builds wrote it (one
// path off) and as later builds wrote it with one path on.
const OPENCLAW_OFF: &str = "666d31c1f1ef45b8da20c153cac266def6d10f202dfeba54062f7d5d7c28b7be";
const OPENCLAW_ON: &str = "8a81fcaac5db327cbdc07dfd06b79ee3c4b183e984d9149a725e597067c5d226";
// The OpenClaw namespaces of the 12-16 Nov builds, with skills on or off,
// whose text is the same with one path on and off.
const UNSURE: [(&str, bool); 8] = [
    (
        "42a55e3033cacb07ff3c52b68cd8c1c72147ec862dcb575a8b9f574e132c94bd",
        true,
    ),
    (
        "7c6774053f5bc3ae8076c3895d5f7d0b83ba240eee0844a5dd7919044214594f",
        true,
    ),
    (
        "8853d41e355bb9d0fd5050d858d44d64961fc4b66c6fa755bce849a2bf432337",
        false,
    ),
    (
        "8e3b47746c03a9f65d957bd26f019c3cb7e9d6594c55576f9becbf5661bfce5c",
        false,
    ),
    (
        "90c202892f18550c68704536346021613403eb8e119d5b46babaad7bec0f9928",
        false,
    ),
    (
        "ce642ea9159f99973a34877db8d7f3927bc5f27991cf5a90bb8d52b42cae966d",
        false,
    ),
    (
        "e3352270a48f999f408a089e3b33d67f49d7367cbe8496d80c6c153aed7d17fc",
        true,
    ),
    (
        "ebf9640ceeadffa4a44f45b0482d7bd247d190590270370037be150b2b9d4123",
        true,
    ),
];

#[test]
fn openclaw_namespace_takes_one_path_from_the_lamps_own_wrapper() {
    let listed = include_str!("scripts.txt")
        .lines()
        .filter(|line| line.ends_with('w'))
        .count();
    assert_eq!(listed, UNSURE.len());
    for (digest, skills) in UNSURE {
        let shown = |one_path| Shown {
            skills,
            tasks: true,
            one_path,
        };
        let off = script("openclaw-ns", digest, Some(OPENCLAW_OFF)).unwrap();
        let on = script("openclaw-ns", digest, Some(OPENCLAW_ON)).unwrap();
        assert_eq!(off, openclaw_install::ns_text(shown(false)), "{digest}");
        assert_eq!(on, openclaw_install::ns_text(shown(true)), "{digest}");
        // Why the wrapper is needed: today's text differs between the two.
        assert_ne!(off, on, "{digest}");
        // The wrapper the migration writes beside it agrees.
        assert_eq!(
            script("openclaw", OPENCLAW_OFF, None).unwrap(),
            openclaw_install::wrapper_text_for(Shown {
                skills: false,
                tasks: false,
                one_path: false
            })
        );
        // No wrapper, or one the list does not know: the build's one path.
        for wrapper in [None, Some(&"0".repeat(64)[..]), Some(digest)] {
            assert_eq!(
                script("openclaw-ns", digest, wrapper).unwrap(),
                openclaw_install::ns_text(shown(shipped().one_path))
            );
        }
    }
    // Every other line ignores the wrapper.
    let sure = "88802648fb23a1726ec88601144289c796316d6567dbc9ec05211959fdcdefad";
    assert_eq!(
        script("openclaw-ns", sure, None),
        script("openclaw-ns", sure, Some(OPENCLAW_OFF))
    );
}

// Generated at 616f50c1ce (13 Nov): its OpenClaw install wrote this
// namespace (tasks on) beside its own wrapper, with one path off.
const NOV_WRAPPER: &[u8] =
    include_bytes!("../../../../tests/fixtures/agent-scripts-616f50c1ce/openclaw.fixture");
const NOV_NS: &[u8] =
    include_bytes!("../../../../tests/fixtures/agent-scripts-616f50c1ce/openclaw-ns.fixture");

#[test]
fn a_13_nov_openclaw_switches_with_its_wrappers_one_path_and_returns() {
    assert_eq!(manifest::sha256_hex(NOV_WRAPPER), OPENCLAW_OFF);
    assert_eq!(manifest::sha256_hex(NOV_NS), UNSURE[3].0);
    let (tmp, build) = fixture();
    let root = tmp.path();
    let old_ns = put(root, "/usr/local/lib/lampos/openclaw-ns", NOV_NS);
    // Without its wrapper it is carried with the build's one path.
    assert!(Helpers::capture(root).is_ok());
    let wrapper = put(root, openclaw_install::WRAPPER, NOV_WRAPPER);
    let saved = Helpers::capture(root).unwrap();
    saved.install(root, &build).unwrap();
    let off = Shown {
        skills: false,
        tasks: true,
        one_path: false,
    };
    let new_ns = path(root, openclaw_install::NS, false).unwrap();
    assert_eq!(
        fs::read_to_string(&new_ns).unwrap(),
        openclaw_install::ns_text(off)
    );
    assert_eq!(
        fs::read_to_string(&wrapper).unwrap(),
        openclaw_install::wrapper_text_for(Shown {
            skills: false,
            tasks: false,
            one_path: false
        })
    );
    for _ in 0..2 {
        saved.restore(root, &build).unwrap();
    }
    assert_eq!(fs::read(&wrapper).unwrap(), NOV_WRAPPER);
    assert_eq!(fs::read(&old_ns).unwrap(), NOV_NS);
    assert!(!new_ns.exists());
}

// An old script this updater does not know is the old OS's: the switch
// writes the build's own, and a return puts the old bytes back.
#[test]
fn an_unknown_old_script_switches_to_the_builds_own_and_returns_byte_for_byte() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    let hand = b"#!/bin/sh\n# edited by hand\nexec true\n";
    let old = put(root, "/usr/local/lib/lampos/agent-ns", hand);
    let saved = Helpers::capture(root).unwrap();
    for _ in 0..2 {
        saved.install(root, &build).unwrap();
    }
    assert_eq!(
        fs::read(root.join(wrapper::NS.trim_start_matches('/'))).unwrap(),
        wrapper::ns_text(shipped()).as_bytes()
    );
    for _ in 0..2 {
        saved.restore(root, &build).unwrap();
    }
    assert_eq!(fs::read(&old).unwrap(), hand);
    assert!(!root.join(wrapper::NS.trim_start_matches('/')).exists());
}

#[test]
fn an_odd_old_entry_point_is_parked_never_followed_and_the_builds_own_written() {
    let (tmp, build) = fixture();
    let root = tmp.path();
    // A shared wrapper that is a link: renamed aside as it is, never read.
    let target = root.join("elsewhere");
    fs::write(&target, b"theirs").unwrap();
    let codex = path(root, codex_install::WRAPPER, true).unwrap();
    symlink(&target, &codex).unwrap();
    // A namespace with another mode, and one with a second name.
    let ns = put(
        root,
        "/usr/local/lib/lampos/agent-ns",
        b"#!/bin/sh\nexec true\n",
    );
    fs::set_permissions(&ns, fs::Permissions::from_mode(0o775)).unwrap();
    let claude = put(root, "/usr/local/lib/lampos/claude-ns", b"#!/bin/sh\n");
    fs::hard_link(&claude, root.join("twice")).unwrap();
    let saved = Helpers::capture(root).unwrap();
    for _ in 0..2 {
        saved.install(root, &build).unwrap();
    }
    let parked = codex.with_file_name(".codex.pai-original");
    assert_eq!(fs::read_link(&parked).unwrap(), target);
    assert_eq!(
        fs::read(&codex).unwrap(),
        script("codex", ODD, None).unwrap().as_bytes()
    );
    assert_eq!(
        fs::read(root.join(wrapper::NS.trim_start_matches('/'))).unwrap(),
        wrapper::ns_text(shipped()).as_bytes()
    );
    assert!(
        root.join(claude_install::NS.trim_start_matches('/'))
            .exists()
    );
    assert_eq!(fs::read(&target).unwrap(), b"theirs");
    for _ in 0..2 {
        saved.restore(root, &build).unwrap();
    }
    // Each comes back as it was, the link a link.
    assert_eq!(fs::read_link(&codex).unwrap(), target);
    assert!(!parked.exists());
    assert_eq!(
        fs::metadata(&ns).unwrap().permissions().mode() & 0o7777,
        0o775
    );
    assert_eq!(fs::metadata(&claude).unwrap().nlink(), 2);
    assert!(!root.join(wrapper::NS.trim_start_matches('/')).exists());
    assert!(
        !root
            .join(claude_install::NS.trim_start_matches('/'))
            .exists()
    );
}
