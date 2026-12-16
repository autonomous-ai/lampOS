use super::*;
use crate::{
    install,
    records::{self, Build},
};
use std::os::unix::fs::symlink;
const OLD: &str = "tests/fixtures/21233";
pub(in crate::migration) fn fixture() -> (tempfile::TempDir, State, Manifest) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let put = |path: &str, bytes: &[u8]| {
        let file = helpers::path(root, path, true).unwrap();
        records::write_whole(&file, bytes, 0o644).unwrap();
    };
    let units = root.join("etc/systemd/system");
    for line in include_str!("../original-units.txt").lines() {
        let name = line.split_ascii_whitespace().next().unwrap();
        put(
            &format!("/etc/systemd/system/{name}"),
            &fs::read(format!("{OLD}/product/{name}.fixture")).unwrap(),
        );
    }
    fs::create_dir(units.join("multi-user.target.wants")).unwrap();
    symlink(
        "../lampos.target",
        units.join("multi-user.target.wants/lampos.target"),
    )
    .unwrap();
    put("/var/lib/lampos-setup/done", b"done");
    put(
        "/etc/tmpfiles.d/lampos.conf",
        &fs::read(format!("{OLD}/lampos.conf.fixture")).unwrap(),
    );
    put(
        "/etc/systemd/system/lamp-control.service.d/developer.conf",
        b"[Service]\nEnvironment=LAMP_CONTROL=on\n",
    );
    put(
        "/etc/systemd/system/lamp-body.service.d/exit-note.conf",
        &fs::read(format!("{OLD}/exit-note.conf.fixture")).unwrap(),
    );
    for folder in ["lampOS", "pai"] {
        for name in ["robot.toml", "ROBOT.md"] {
            put(
                &format!("/etc/{folder}/{name}"),
                &fs::read(format!("../../deploy/robots/lamp/{name}")).unwrap(),
            );
        }
    }
    let state = State {
        installed: Some(Build {
            sequence: 21233,
            commit: "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261".into(),
        }),
        ..State::default()
    };
    let mut build: Manifest = serde_json::from_value(serde_json::json!({
        "schema":1,"channel":"lamp-voice","sequence":22000,"commit":"a".repeat(40),
        "files_url":"https://example.org/","files":[],"units":[],"min_updater":17,"rollout_bps":1000
    }))
    .unwrap();
    build.settings = install::product_settings();
    build.reset_plan = Some(Box::new(install::reset_plan_setting()));
    (tmp, state, build)
}

#[test]
fn shipped_profile_round_trips_after_settings_and_an_interrupted_reverse() {
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    use std::os::unix::fs::MetadataExt;
    let controls = root.join("etc/pai/controls");
    fs::create_dir(&controls).unwrap();
    let kept = fs::metadata(&controls).unwrap().ino();
    let created = ["etc/pai/parts", "etc/systemd/system/pai-body.service.d"];
    let old = capture(root, &state).unwrap();
    let old: Baseline = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
    old.graph(root, build.sequence).unwrap();
    old.restore(root, &build).unwrap();
    for _ in 0..2 {
        old.install(root, &build, &mut state).unwrap();
    }
    assert_eq!(
        fs::read_to_string(root.join("etc/systemd/system/pai-control.service.d/developer.conf"))
            .unwrap(),
        pai_msgs::kit::ON
    );
    assert!(created.iter().all(|dir| root.join(dir).is_dir()));
    assert!(!root.join("etc/tmpfiles.d/lampos.conf").exists());
    fs::remove_file(root.join("etc/tmpfiles.d/pai.conf")).unwrap();
    for _ in 0..2 {
        old.restore(root, &build).unwrap();
        old.verify_restored(root).unwrap();
        assert_eq!(fs::metadata(&controls).unwrap().ino(), kept);
        assert!(
            created
                .iter()
                .all(|dir| !root.join(dir).try_exists().unwrap())
        );
    }
    assert_eq!(
        fs::read(root.join("etc/tmpfiles.d/lampos.conf")).unwrap(),
        old.rules
    );
    old.install(root, &build, &mut state).unwrap();
    assert!(created.iter().all(|dir| root.join(dir).is_dir()));
    old.restore(root, &build).unwrap();
    old.verify_restored(root).unwrap();
}

#[test]
fn edited_defaults_and_incomplete_candidates_do_not_replace_boot_rules() {
    let (tmp, mut state, mut build) = fixture();
    let root = tmp.path();
    let old = capture(root, &state).unwrap();
    build.settings.clear();
    assert!(old.install(root, &build, &mut state).is_err());
    old.verify_restored(root).unwrap();
    let file = root.join("etc/systemd/system/lamp-control.service.d/developer.conf");
    fs::write(&file, "edited").unwrap();
    assert!(capture(root, &state).is_err());
    assert!(old.restore(root, &build).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "edited");
}

#[test]
fn both_release_gateway_profiles_match_the_pinned_variants() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("etc/systemd/system");
    fs::create_dir_all(&dir).unwrap();
    for (tasks, one) in [(false, false), (true, false), (true, true)] {
        for name in [
            "lamp-hermes-gateway.service",
            "lamp-openclaw-gateway.service",
        ] {
            fs::copy(
                format!("{OLD}/skills-true-tasks-{tasks}-one-path-{one}/{name}.fixture"),
                dir.join(name),
            )
            .unwrap();
        }
        fs::copy(
            format!("{OLD}/lamp-skill-start-dir.service.fixture"),
            dir.join("lamp-skill-start-dir.service"),
        )
        .unwrap();
        let v = generated::inspect(tmp.path(), &mut Units::new(), &mut vec![]).unwrap();
        assert_eq!(v.len(), 3);
        let units = v.iter().map(|v| v.unit()).collect::<Vec<_>>();
        catalog::graph(
            tmp.path(),
            22000,
            &["multi-user.target.wants/lamp-hermes-gateway.service".into()],
            &units,
        )
        .unwrap();
    }
}

#[test]
fn unrequested_control_and_occupied_staging_are_refused_before_capture() {
    let (tmp, state, _) = fixture();
    let root = tmp.path();
    for name in [
        "/etc/systemd/system/pai-control.service.d/agent.conf",
        "/etc/tmpfiles.d/pai.conf.pai-stage",
    ] {
        let file = helpers::path(root, name, true).unwrap();
        records::write_whole(&file, b"foreign", 0o644).unwrap();
        assert!(capture(root, &state).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"foreign");
        fs::remove_file(file).unwrap();
    }
}
