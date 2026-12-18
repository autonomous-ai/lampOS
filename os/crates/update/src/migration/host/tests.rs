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
    fs::create_dir(root.join("etc/lampOS")).unwrap();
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
fn boot_rules_cannot_recreate_moved_roots_before_or_during_return() {
    use std::os::unix::fs::MetadataExt;
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    let old = capture(root, &state).unwrap();
    let legacy = root.join("etc/tmpfiles.d/lampos.conf");
    let new = root.join("etc/tmpfiles.d/pai.conf");
    let inode = fs::metadata(&legacy).unwrap().ino();
    let roots = ["voice", "light", "consent", "skills-dev"].map(|name| {
        let source = root.join("var/lib/lampOS").join(name);
        let dest = root.join("var/lib/pai").join(name);
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let pin = fs::metadata(&source).unwrap().ino();
        (source, dest, pin)
    });
    let reboot = || {
        for path in [&legacy, &new] {
            if let Ok(rules) = fs::read_to_string(path) {
                for rule in rules.lines() {
                    if let Some(name) = rule.strip_prefix("d /var/lib/") {
                        let dir = name.split_whitespace().next().unwrap();
                        fs::create_dir_all(root.join("var/lib").join(dir)).unwrap();
                    }
                }
            }
        }
        for (source, dest, pin) in &roots {
            assert_ne!(source.exists(), dest.exists());
            let active = if source.exists() { source } else { dest };
            assert_eq!(fs::metadata(active).unwrap().ino(), *pin);
        }
    };
    for _ in 0..2 {
        old.legacy_boot(root, true).unwrap();
        old.legacy_boot(root, true).unwrap();
        assert!(!legacy.exists() && !new.exists());
        old.legacy_boot(root, false).unwrap();
        assert_eq!(fs::metadata(&legacy).unwrap().ino(), inode);
        old.legacy_boot(root, true).unwrap();
        for (source, dest, _) in &roots {
            fs::rename(source, dest).unwrap();
            reboot();
        }
        old.install(root, &build, &mut state).unwrap();
        assert!(!legacy.exists() && !new.exists());
        reboot();
        old.publish_boot(root).unwrap();
        old.publish_boot(root).unwrap();
        assert!(!legacy.exists() && new.exists());
        reboot();
        old.withdraw_profile(root).unwrap();
        old.withdraw_boot(root).unwrap();
        old.withdraw_profile(root).unwrap();
        old.withdraw_boot(root).unwrap();
        assert!(!legacy.exists() && !new.exists());
        for (source, dest, _) in roots.iter().rev() {
            fs::rename(dest, source).unwrap();
            reboot();
        }
        old.restore(root, &build).unwrap();
        reboot();
        assert_eq!(fs::metadata(&legacy).unwrap().ino(), inode);
        old.verify_restored(root).unwrap();
    }
}

#[test]
fn shipped_profile_round_trips_after_settings_and_an_interrupted_reverse() {
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    use std::os::unix::fs::MetadataExt;
    let controls = root.join("etc/pai/controls");
    fs::create_dir_all(&controls).unwrap();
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
    old.publish_boot(root).unwrap();
    old.withdraw_profile(root).unwrap();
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
    // An edited old drop-in is the old OS's: parked as found, never refused.
    capture(root, &state).unwrap();
    assert!(old.restore(root, &build).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "edited");
}

#[test]
fn old_boot_rules_and_drop_ins_are_parked_as_found_and_come_back() {
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    let rules = root.join("etc/tmpfiles.d/lampos.conf");
    let note = root.join("etc/systemd/system/lamp-body.service.d/exit-note.conf");
    let hand = b"# edited by hand\nd /run/lampos-bus 2770 root lampos -\n";
    fs::write(&rules, hand).unwrap();
    fs::write(&note, b"[Service]\n# edited\n").unwrap();
    let old = capture(root, &state).unwrap();
    for _ in 0..2 {
        old.install(root, &build, &mut state).unwrap();
        old.legacy_boot(root, true).unwrap();
    }
    assert!(!rules.exists() && !note.exists());
    for _ in 0..2 {
        old.restore(root, &build).unwrap();
        old.legacy_boot(root, false).unwrap();
    }
    assert_eq!(fs::read(&rules).unwrap(), hand);
    assert_eq!(fs::read(&note).unwrap(), b"[Service]\n# edited\n");
    old.verify_restored(root).unwrap();
    // Absent boot rules: nothing is parked, and nothing comes back.
    fs::remove_file(&rules).unwrap();
    let old = capture(root, &state).unwrap();
    old.install(root, &build, &mut state).unwrap();
    old.legacy_boot(root, true).unwrap();
    old.restore(root, &build).unwrap();
    old.legacy_boot(root, false).unwrap();
    assert!(!rules.exists());
    old.verify_restored(root).unwrap();
}

/// The owner's rule (#9961): the way back does not check the old OS. A
/// restored drop-in or boot rule that differs from the capture is a skip
/// line, never a refusal.
/// tests-9674 on #11515: an old unit's drop-in that no build shipped (the
/// hardware kit's) is parked as found by the switch, so it never loads into
/// the new product through the alias, and comes back on a return.
#[test]
fn an_unshipped_old_drop_in_is_parked_and_comes_back() {
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    let dir = root.join("etc/systemd/system/lamp-body.service.d");
    fs::create_dir_all(&dir).unwrap();
    // The updater's own unit keeps its name in the new OS: its drop-in (the
    // CDN feed) is the new OS's own and stays through both ways.
    let feed_dir = root.join("etc/systemd/system/lamp-update.service.d");
    fs::create_dir_all(&feed_dir).unwrap();
    let feed = feed_dir.join("zz-cdn-feed.conf");
    let feed_text =
        b"[Service]\nExecStart=\nExecStart=/opt/lampOS/update/current/lamp-update --feed cdn\n";
    fs::write(&feed, feed_text).unwrap();
    let kit = dir.join("zz-hw-body-v2.conf");
    let text = b"[Service]\nExecStart=\nExecStart=/usr/local/bin/lamp-body --body v2\n";
    fs::write(&kit, text).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&kit, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&feed_dir, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&feed, fs::Permissions::from_mode(0o644)).unwrap();
    }
    let old = capture(root, &state).unwrap();
    for _ in 0..2 {
        old.install(root, &build, &mut state).unwrap();
    }
    assert!(!kit.exists());
    assert_eq!(fs::read(&feed).unwrap(), feed_text);
    assert_eq!(
        fs::read(dir.join("zz-hw-body-v2.conf.before-pai")).unwrap(),
        text
    );
    for _ in 0..2 {
        old.restore(root, &build).unwrap();
    }
    assert_eq!(fs::read(&kit).unwrap(), text);
    assert_eq!(fs::read(&feed).unwrap(), feed_text);
    assert!(!dir.join("zz-hw-body-v2.conf.before-pai").exists());
    old.verify_restored(root).unwrap();
}

#[test]
fn a_restored_old_os_file_that_differs_is_not_checked() {
    let (tmp, mut state, build) = fixture();
    let root = tmp.path();
    let old = capture(root, &state).unwrap();
    old.install(root, &build, &mut state).unwrap();
    old.restore(root, &build).unwrap();
    old.verify_restored(root).unwrap();
    fs::write(
        root.join("etc/tmpfiles.d/lampos.conf"),
        b"# changed after the return\n",
    )
    .unwrap();
    let unit = root.join("etc/systemd/system/lamp-control.service.d/developer.conf");
    fs::write(&unit, "changed").unwrap();
    old.verify_restored(root).unwrap();
    old.verify_settings(root).unwrap();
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

// Only tests of an existing, device-owned profile opt into this pair.
pub(in crate::migration) fn profiled_stock() -> (tempfile::TempDir, State, Manifest) {
    let stock = stock();
    for name in ["robot.toml", "ROBOT.md"] {
        records::write_whole(
            &stock.0.path().join("etc/lampOS").join(name),
            &fs::read(format!("../../deploy/robots/lamp/{name}")).unwrap(),
            0o644,
        )
        .unwrap();
    }
    stock
}

pub(in crate::migration) fn stock() -> (tempfile::TempDir, State, Manifest) {
    use std::os::unix::fs::PermissionsExt;
    let (tmp, state, build) = fixture();
    let root = tmp.path().canonicalize().unwrap();
    let etc = root.join("etc");
    assert!(!etc.join("pai").exists());
    assert!(!etc.join("lampOS/robot.toml").exists());
    assert!(!etc.join("lampOS/ROBOT.md").exists());
    for name in [
        "opt/pai",
        "usr/local/lib",
        "var/lib/lampos-update",
        "var/lib/lampos-skills-state",
        "var/lib/lampOS/skills",
    ] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    fs::write(etc.join("nsswitch.conf"), "passwd: files\ngroup: files\n").unwrap();
    for (name, bytes) in [
        (
            "passwd",
            "lampos:x:996:990::/nonexistent:/bin/false\nlampos-memory:x:995:991::/nonexistent:/bin/false\n",
        ),
        (
            "group",
            "lampos:x:990:lampos-memory\nlampos-memory:x:991:\n",
        ),
        (
            "shadow",
            "lampos:!:21100::::::\nlampos-memory:*:21100::::::\n",
        ),
        ("gshadow", "lampos:!::lampos-memory\nlampos-memory:!::\n"),
    ] {
        fs::write(etc.join(name), bytes).unwrap();
        fs::set_permissions(etc.join(name), fs::Permissions::from_mode(0o600)).unwrap();
    }
    image_dropins(&root);
    (tmp, state, build)
}

/// Every systemd drop-in the image lays down on a 21233 lamp, with bytes
/// the image catalog lists for that path. A check that refuses one of them
/// refuses every old lamp.
fn image_dropins(root: &Path) {
    let units = "etc/systemd/system";
    let mut files = vec![(
        format!("{units}/lamp-voice.service.d/lamp-fault-keep.conf"),
        fs::read("tests/fixtures/21233/lamp-fault-keep.conf.fixture").unwrap(),
    )];
    // The product install's own drop-ins on the same disks: an exit note on
    // every exit-noted unit's old alias and the Store setting.
    // 21233's own bytes, which name the old paths, not today's EXIT_NOTE.
    let note = fs::read("tests/fixtures/21233/exit-note.conf.fixture").unwrap();
    for unit in install::EXIT_NOTE_UNITS {
        let name = format!(
            "{units}/{}.d/exit-note.conf",
            unit.replacen("pai-", "lamp-", 1)
        );
        fs::create_dir_all(root.join(&name).parent().unwrap()).unwrap();
        records::write_whole(&root.join(&name), &note, 0o644).unwrap();
    }
    let store = fs::read("tests/fixtures/21233/store.conf.fixture").unwrap();
    assert_eq!(
        crate::manifest::sha256_hex(&store),
        "4fb0b8e2d396c1498a411fe2e3056e520b96ac44f33046ea4ae0253d86595cca"
    );
    let name = format!("{units}/lamp-skills-manage@.service.d/store.conf");
    fs::create_dir_all(root.join(&name).parent().unwrap()).unwrap();
    records::write_whole(&root.join(&name), &store, 0o644).unwrap();
    if let Some(lamp) = crate::repo_file::path("robots/lamp") {
        for name in [
            "logrotate.service.d/zz-lamp-ramlog.conf",
            "orangepi-ramlog.service.d/zz-lamp-journal-keep.conf",
        ] {
            let name = format!("{units}/{name}");
            files.push((
                name.clone(),
                fs::read(lamp.join("rootfs").join(&name)).unwrap(),
            ));
        }
    }
    let shipped = crate::image::shipped_from(crate::image::SHIPPED).unwrap();
    for (name, bytes) in files {
        let sha = crate::manifest::sha256_hex(&bytes);
        assert!(
            shipped.values().any(|paths| paths
                .get(&format!("/{name}"))
                .is_some_and(|s| s.contains(&sha))),
            "{name} is not an image file"
        );
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        records::write_whole(&file, &bytes, 0o644).unwrap();
    }
}

/// Exercise the product graph and settings together without the guest helper's
/// pre-created directories. Only systemd operations are simulated.
#[test]
fn stock_graph_copies_installs_and_reverses_without_guest_preparation() {
    stock_round_trip(true);
}

#[test]
fn stock_round_trip_under_private_mask() {
    // umask is process-wide. Never change it in the shared test process.
    const CHILD: &str = "PAI_TEST_PRIVATE_MIGRATION_MASK";
    if std::env::var_os(CHILD).is_some() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let private = tmp.path().join("private");
        std::fs::create_dir(&private).unwrap();
        let public = private.join("skills/product");
        crate::records::create_folders(&public, 0o755).unwrap();
        for (dir, mode) in [
            (private.as_path(), 0o700),
            (public.parent().unwrap(), 0o755),
            (&public, 0o755),
        ] {
            assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, mode);
        }
        for on in [true, false] {
            stock_round_trip(on);
        }
        return;
    }
    let result = std::process::Command::new("/bin/sh")
        .args(["-c", r#"umask 077; exec "$@""#, "migration-test"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "migration::host::tests::stock_round_trip_under_private_mask",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success() && report.contains("1 passed"),
        "{report} {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn stock_round_trip(on: bool) {
    image_round_trip(on, false);
}

#[test]
fn only_vacant_factory_slots_can_be_added() {
    let (tmp, state, _) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join("etc/systemd/system");
    let path = dir.join("lamp-region.path");
    let wants = dir.join("multi-user.target.wants/lamp-region.path");
    let full = capture(&root, &state).unwrap();
    let units = full.originals(&root).unwrap();
    let mut prior = serde_json::to_value(&full).unwrap();
    assert!(prior.get("add_region_watch").is_none());
    assert_eq!(
        prior["inventory"]["lamp-region.path"],
        manifest::sha256_hex(units["lamp-region.path"].as_bytes())
    );
    prior["inventory"] = manifest::sha256_hex(&serde_json::to_vec(&units).unwrap()).into();
    let prior: Baseline = serde_json::from_value(prior).unwrap();
    assert_eq!(prior.originals(&root).unwrap(), units);
    fs::remove_file(&path).unwrap();
    assert!(full.originals(&root).is_err());
    let partial = capture(&root, &state).unwrap();
    assert!(partial.add_region_watch);
    symlink("../lamp-region.path", &wants).unwrap();
    assert!(capture(&root, &state).is_err());
    fs::remove_file(wants).unwrap();
    symlink("missing", &path).unwrap();
    assert!(capture(&root, &state).is_err());
    fs::remove_file(&path).unwrap();
    fs::copy(format!("{OLD}/product/lamp-region.path.fixture"), &path).unwrap();
    assert!(partial.originals(&root).is_err());
    fs::remove_file(dir.join("lampos.slice")).unwrap();
    assert!(!capture(&root, &state).unwrap().add_region_watch);
    fs::remove_file(dir.join("lamp-voice.service")).unwrap();
    assert!(capture(&root, &state).is_err());
}

#[test]
fn sealed_unit_changes_refuse_before_stopping_the_product() {
    use crate::migration::fence::tests::Manager;
    let (tmp, state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join("etc/systemd/system");
    let baseline = capture(&root, &state).unwrap();
    let units = baseline.originals(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    let mut manager = Manager::default();
    let link = dir.join("multi-user.target.wants/lamp-region.path");
    symlink("../lamp-region.path", &link).unwrap();
    assert!(
        graph
            .preflight(&units)
            .unwrap_err()
            .contains("activation changed")
    );
    fs::remove_file(link).unwrap();
    let wrong = dir.join("multi-user.target.wants/lamp-voice.service");
    symlink("../lamp-voice.service", &wrong).unwrap();
    assert!(baseline.clone().refresh_unpublished(&root).is_err());
    fs::remove_file(wrong).unwrap();
    let file = dir.join("lamp-body-port.service");
    let changed = format!("{}# different\n", units["lamp-body-port.service"]);
    fs::write(&file, &changed).unwrap();
    assert!(graph.prepare(&units, 0, &mut manager).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), changed);
    assert!(!dir.join("pai.slice").exists());
    // The folder holds only the image's unchanged exit note: prepare wrote
    // nothing there.
    let port = dir.join("lamp-body-port.service.d");
    let names: Vec<_> = fs::read_dir(&port)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["exit-note.conf"]);
    assert_eq!(
        fs::read(port.join("exit-note.conf")).unwrap(),
        fs::read("tests/fixtures/21233/exit-note.conf.fixture").unwrap()
    );
    assert!(capture(&root, &state).is_ok());
}

#[test]
fn older_factory_image_gets_the_new_watch_only_while_switched() {
    image_round_trip(true, true);
}

fn image_round_trip(on: bool, older: bool) {
    image_round_trip_with(on, older, None, false);
}

/// 20540 and 20876 stepped up to 21233 keep a disabled
/// `lamp-hermes-gateway.service` with neither `hermes-gateway-ns` nor
/// `hermes-run-env.sh` (Bench M2, #9961). Both pinned texts switch and
/// return, and the unit comes back byte for byte.
#[test]
fn a_disabled_leftover_hermes_gateway_switches_and_returns() {
    for profile in [
        "skills-true-tasks-false-one-path-false",
        "skills-true-tasks-true-one-path-false",
    ] {
        image_round_trip_with(true, false, Some(profile), false);
    }
}

/// Harness at boot as 21233's install set it up (lamp-dbda, #9961): the
/// account lingers and its manager's `HOME` is the Tasks store. Both follow
/// the account and the store, the updater's record says so, the manager is
/// held with the product, and a return puts the legacy bytes back.
#[test]
fn harness_at_boot_follows_the_account_and_store_both_ways() {
    image_round_trip_with(true, false, None, true);
}

/// The same leftover, enabled without its live entry points, did not run
/// on the old OS either: it is carried, never refused, and the new OS's
/// first round installs what its agent asks for.
#[test]
fn an_enabled_gateway_without_its_entry_points_is_carried() {
    let (tmp, state, _) = stock();
    let root = tmp.path().canonicalize().unwrap();
    stock_hook(&root);
    let check = |root: &Path| {
        let mut errors = Vec::new();
        precheck::check_files(root, Some(&state), &mut errors, &mut Default::default());
        errors.contains(&"gateway lacks approved entry points".to_owned())
    };
    capture(&root, &state).unwrap();
    assert!(!check(&root));
    let dir = root.join("etc/systemd/system");
    fs::copy(
        format!("{OLD}/skills-true-tasks-false-one-path-false/lamp-hermes-gateway.service.fixture"),
        dir.join("lamp-hermes-gateway.service"),
    )
    .unwrap();
    let carried = capture(&root, &state).unwrap();
    assert_eq!(carried.variants, [generated::Variant::Hermes(false)]);
    assert!(!check(&root));
    std::os::unix::fs::symlink(
        "../lamp-hermes-gateway.service",
        dir.join("multi-user.target.wants/lamp-hermes-gateway.service"),
    )
    .unwrap();
    let carried = capture(&root, &state).unwrap();
    assert_eq!(carried.variants, [generated::Variant::Hermes(false)]);
    assert!(!check(&root));
}

fn image_round_trip_with(on: bool, older: bool, leftover: Option<&str>, boot: bool) {
    use crate::migration::fence::tests::Manager;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (tmp, mut state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let etc = root.join("etc");
    let dir = etc.join("systemd/system");
    let watch = dir.join("lamp-region.path");
    let slice = dir.join("lampos.slice");
    let link = dir.join("multi-user.target.wants/pai-region.path");
    if older {
        for unit in ["lamp-body-port.service", "lamp-setup-change.socket"] {
            fs::copy(
                format!("tests/fixtures/17946/product/{unit}.fixture"),
                dir.join(unit),
            )
            .unwrap();
        }
        fs::remove_file(&watch).unwrap();
        fs::remove_file(&slice).unwrap();
        // 9980 ended immediately before the MemoryMin comment.
        let voice = dir.join("lampos-voice.slice");
        let bytes = fs::read_to_string(&voice).unwrap();
        fs::write(voice, bytes.split_once("# The voice's memory").unwrap().0).unwrap();
    }
    let control = etc.join("systemd/system/pai-control.service.d");
    assert!(!control.exists());
    if !on {
        fs::remove_file(etc.join("systemd/system/lamp-control.service.d/developer.conf")).unwrap();
    }
    stock_hook(&root);
    // Jade (22140, #9961): the image's drop-ins the move carries as stores.
    // Moved with the stores, never parked by Settings as an old drop-in.
    let carried = [
        (
            "lamp-cmedia-speaker.service.d/zz-factory-speaker.conf",
            "pai-cmedia-speaker.service.d/zz-factory-speaker.conf",
        ),
        (
            "lamp-cmedia-speaker.service.d/zzz-loudness-boost.conf",
            "pai-cmedia-speaker.service.d/zzz-loudness-boost.conf",
        ),
        (
            "lamp-peek.service.d/monitor.conf",
            "pai-peek.service.d/monitor.conf",
        ),
    ];
    for (old, _) in carried {
        fs::create_dir_all(dir.join(old).parent().unwrap()).unwrap();
        fs::write(dir.join(old), format!("[Service]\n# {old}\n")).unwrap();
    }
    let gateway = dir.join("lamp-hermes-gateway.service");
    let leftover = leftover.map(|profile| {
        let bytes = fs::read(format!(
            "{OLD}/{profile}/lamp-hermes-gateway.service.fixture"
        ))
        .unwrap();
        fs::write(&gateway, &bytes).unwrap();
        bytes
    });
    let shared = root.join("usr/local/lib/pai");
    assert!(!shared.exists());
    // 21233's harness_at_boot_with, byte for byte.
    let home = dir.join("user@996.service.d/lamp-home.conf");
    let linger = root.join("var/lib/systemd/linger");
    let record = root.join("var/lib/lampos-update/harness-at-boot");
    let legacy_home = "[Service]\nEnvironment=HOME=/var/lib/lampos-tasks\n";
    let legacy_record = "lampos /var/lib/lampos-tasks\n";
    if boot {
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::write(&home, legacy_home).unwrap();
        fs::create_dir_all(&linger).unwrap();
        fs::write(linger.join("lampos"), "").unwrap();
        fs::create_dir_all(record.parent().unwrap()).unwrap();
        fs::write(&record, legacy_record).unwrap();
    }
    let mut manager = Manager::default();
    let baseline = capture(&root, &state).unwrap();
    let baseline: Baseline =
        serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
    for (old, _) in carried {
        assert!(!baseline.settings.parks(old), "{old} moves as a store");
    }
    assert_eq!(baseline.independent().contains("lamp-region.path"), !older);
    let mut parents = Parents::capture(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    // The image's Voice fault hook already made this folder.
    let kept = etc.join("systemd/system/lamp-voice.service.d");
    assert!(kept.join("lamp-fault-keep.conf").is_file());
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o700)).unwrap();
    let before = || {
        graph
            .unit_dirs()
            .into_iter()
            .filter(|dir| root.join(&dir[1..]).is_dir())
            .collect::<Vec<_>>()
    };
    let original_dirs = before();
    parents.record_units(&root, &graph).unwrap();
    let units = baseline.originals(&root).unwrap();
    parents.create(&root).unwrap();
    graph.prepare(&units, 0, &mut manager).unwrap();
    let mode = |path: &Path| fs::symlink_metadata(path).unwrap().mode() & 0o7777;
    assert_eq!(mode(&control), 0o755);
    assert_eq!(mode(&kept), 0o700);
    assert_eq!(mode(&etc.join("pai/setup")), 0o755);
    assert_eq!(mode(&root.join("var/lib/pai-setup")), 0o700);
    baseline.install(&root, &build, &mut state).unwrap();
    for (old, new) in carried {
        assert_eq!(
            fs::read_to_string(dir.join(new)).unwrap(),
            format!("[Service]\n# {old}\n")
        );
        assert!(!dir.join(old).exists(), "{old}");
        assert!(!dir.join(format!("{old}.before-pai")).exists(), "{old}");
    }
    assert_eq!(mode(&control.join("developer.conf")), 0o644);
    assert_eq!(crate::developer::Paths::under(&root).enabled().unwrap(), on);
    graph
        .finish_with(true, &mut manager, || baseline.publish_boot(&root))
        .unwrap();
    baseline.check_return_controls(&root).unwrap();
    if boot {
        assert!(manager.stops.iter().any(|u| u == "user@996.service"));
        assert_eq!(
            fs::read_to_string(&home).unwrap(),
            "[Service]\nEnvironment=HOME=/var/lib/pai-tasks\n"
        );
        assert!(linger.join("pai").is_file() && !linger.join("lampos").exists());
        assert_eq!(
            fs::read_to_string(&record).unwrap(),
            "pai /var/lib/pai-tasks\n"
        );
        assert_eq!(
            fs::read_dir(home.parent().unwrap()).unwrap().count(),
            1,
            "only the HOME drop-in stays after the fence"
        );
        assert_eq!(
            helpers::boot::lingering_manager(&root).unwrap().as_deref(),
            Some("user@996.service")
        );
    }
    if leftover.is_some() {
        // Carried under its new name and never enabled.
        assert!(dir.join("pai-hermes-gateway.service").is_file());
        assert!(
            !dir.join("multi-user.target.wants/pai-hermes-gateway.service")
                .exists()
        );
    }
    assert!(root.join("etc/pai/robot.toml").is_file());
    assert!(root.join("etc/pai/ROBOT.md").is_file());
    assert!(dir.join("pai.slice").is_file());
    assert!(dir.join("pai-region.path").is_file());
    assert_eq!(fs::read_link(&watch).unwrap(), Path::new("pai-region.path"));
    assert_eq!(slice.is_file(), !older);
    assert_eq!(link.is_symlink(), older);
    if older {
        assert_eq!(
            fs::read_link(&link).unwrap(),
            Path::new("../pai-region.path")
        );
    }
    let graph = baseline.graph(&root, build.sequence).unwrap();
    assert!(root.join("var/lib/pai-setup/done").is_file());
    graph
        .restore_with_runtime(
            &mut manager,
            || Ok(()),
            Some(&mut || {
                baseline.withdraw_profile(&root)?;
                baseline.withdraw_boot(&root)
            }),
            || baseline.restore(&root, &build),
        )
        .unwrap();
    assert!(before().len() > original_dirs.len());
    parents.undo_units(&root, &graph).unwrap();
    parents.undo_units(&root, &graph).unwrap();
    assert_eq!(before(), original_dirs);
    assert!(kept.is_dir());
    parents.undo(&root).unwrap();
    for (old, new) in carried {
        assert_eq!(
            fs::read_to_string(dir.join(old)).unwrap(),
            format!("[Service]\n# {old}\n")
        );
        assert!(!dir.join(new).exists(), "{new}");
    }
    baseline.verify_restored(&root).unwrap();
    assert_eq!(baseline.originals(&root).unwrap(), units);
    for file in [link, dir.join("pai.slice"), dir.join("pai-region.path")] {
        assert_eq!(
            fs::symlink_metadata(file).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
    for file in [watch, slice] {
        assert_eq!(fs::symlink_metadata(file).is_ok(), !older);
    }
    assert!(!etc.join("lampOS/robot.toml").exists());
    assert!(!etc.join("lampOS/ROBOT.md").exists());
    if boot {
        assert_eq!(fs::read_to_string(&home).unwrap(), legacy_home);
        assert!(linger.join("lampos").is_file() && !linger.join("pai").exists());
        assert_eq!(fs::read_to_string(&record).unwrap(), legacy_record);
        assert_eq!(fs::read_dir(home.parent().unwrap()).unwrap().count(), 1);
    }
    if let Some(bytes) = &leftover {
        assert_eq!(&fs::read(&gateway).unwrap(), bytes);
        assert!(!dir.join("pai-hermes-gateway.service").exists());
    }
    assert!(!root.join("var/lib/pai-setup").exists());
    assert!(!etc.join("pai").exists());
    assert!(!shared.exists());
    // The same disk can admit and stage the hook again.
    let retry = capture(&root, &state).unwrap();
    retry.helpers.install(&root, &build).unwrap();
    assert!(shared.join("ns-bin/harness").is_file());
    retry.restore(&root, &build).unwrap();
    retry.verify_restored(&root).unwrap();
    assert!(!shared.exists());
}

fn stock_hook(root: &Path) {
    let hook = helpers::path(root, "/usr/local/lib/lampos/ns-bin/harness", true).unwrap();
    records::write_whole(
        &hook,
        include_bytes!("../../../tests/fixtures/21233/harness-hook.fixture"),
        0o755,
    )
    .unwrap();
}

#[test]
fn cut_before_hook_publication_removes_only_a_new_empty_namespace() {
    use std::os::unix::fs::MetadataExt;
    for (existing, foreign) in [(false, false), (true, false), (true, true), (false, true)] {
        let (tmp, state, build) = stock();
        let root = tmp.path();
        stock_hook(root);
        let bin = root.join("usr/local/lib/pai/ns-bin");
        if existing {
            fs::create_dir_all(&bin).unwrap();
        }
        let saved = capture(root, &state).unwrap();
        let saved: Baseline = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        helpers::path(root, crate::agent_ns::HOOK_SHIM, true).unwrap();
        let ino = fs::metadata(&bin).unwrap().ino();
        if foreign {
            fs::write(bin.join("other"), b"untouched").unwrap();
        }
        saved.restore(root, &build).unwrap();
        saved.verify_restored(root).unwrap();
        assert_eq!(bin.exists(), existing || foreign);
        if existing || foreign {
            assert_eq!(ino, fs::metadata(&bin).unwrap().ino());
        } else {
            assert!(!bin.parent().unwrap().exists());
        }
        if foreign {
            assert_eq!(fs::read(bin.join("other")).unwrap(), b"untouched");
        }
    }
}

#[test]
fn capture_covers_product_wants_even_without_enablement_links() {
    fn wanted<'a>(
        texts: impl Iterator<Item = &'a str>,
        prefix: &str,
    ) -> std::collections::BTreeSet<String> {
        texts
            .flat_map(str::lines)
            .filter_map(|line| line.strip_prefix("Wants="))
            .flat_map(str::split_ascii_whitespace)
            .filter_map(|unit| unit.strip_prefix(prefix))
            .map(|suffix| format!("lamp-{suffix}"))
            .collect()
    }
    let expected = WANTED.map(str::to_owned).into_iter().collect();
    let (tmp, _, _) = fixture();
    let originals = catalog::originals(tmp.path()).unwrap();
    assert_eq!(
        wanted(originals.values().map(String::as_str), "lamp-"),
        expected
    );
    assert_eq!(
        wanted(install::PRODUCT.iter().map(|(_, text)| *text), "pai-"),
        expected
    );
}

#[test]
fn tasks_link_and_absolute_launcher_follow_live_store_both_ways() {
    launcher_return(true);
}

#[test]
fn launcher_cut_before_activation_reopens_the_private_receipt() {
    launcher_return(false);
}

fn launcher_return(invoked: bool) {
    use crate::migration::fence::tests::Manager;
    let (tmp, mut state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let old = "/var/lib/lampos-tasks/.local/bin/harness";
    let new = "/var/lib/pai-tasks/.local/bin/harness";
    let path = |name: &str| root.join(&name[1..]);
    let text = "#!/bin/sh\nexport ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data\nexec /var/lib/lampos-tasks/.harness/runtime/bin/grid \"$@\"\n";
    let public = helpers::path(&root, install::HARNESS, true).unwrap();
    symlink(old, &public).unwrap();
    fs::create_dir_all(path(old).parent().unwrap()).unwrap();
    records::write_whole(&path(old), text.as_bytes(), 0o755).unwrap();
    let mut baseline = capture(&root, &state).unwrap();
    let mut parents = Parents::capture(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    parents.record_units(&root, &graph).unwrap();
    parents.create(&root).unwrap();
    let mut manager = Manager::default();
    graph
        .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
        .unwrap();
    baseline.install(&root, &build, &mut state).unwrap();
    baseline.save_launcher(&root).unwrap();
    let receipt = serde_json::to_vec(&baseline).unwrap();
    let result = graph.finish_with(true, &mut manager, || {
        baseline.publish_boot(&root)?;
        baseline.launcher(&root, true)?;
        if invoked { Ok(()) } else { Err("cut".into()) }
    });
    if invoked {
        result.unwrap();
    } else {
        assert_eq!(result.unwrap_err(), "cut");
    }
    let baseline: Baseline = serde_json::from_slice(&receipt).unwrap();
    assert_eq!(fs::read_link(&public).unwrap(), Path::new(new));
    let live = text.replace("lampos-tasks", "pai-tasks");
    assert_eq!(fs::read_to_string(path(new)).unwrap(), live);
    if invoked {
        fs::write(path(new), format!("{live}# updated\n")).unwrap();
        fs::write(root.join("var/lib/pai-tasks/later"), b"live").unwrap();
    }
    graph
        .restore_inner(
            &mut manager,
            || baseline.restore(&root, &build),
            Some(&mut || {
                baseline.withdraw_profile(&root)?;
                baseline.withdraw_boot(&root)?;
                baseline.launcher(&root, false)?;
                baseline.launcher(&root, false)
            }),
        )
        .unwrap();
    assert_eq!(fs::read_link(public).unwrap(), Path::new(old));
    assert_eq!(fs::read_to_string(path(old)).unwrap(), text);
    if invoked {
        assert_eq!(
            fs::read(root.join("var/lib/lampos-tasks/later")).unwrap(),
            b"live"
        );
    }
    assert!(!path(new).exists());
}

#[test]
fn launcher_return_after_short_write_or_sync_leaves_no_candidate() {
    use crate::harness_install::launcher::MOVE_NEXT;
    let (tmp, state, _) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let old = "/var/lib/lampos-tasks/.local/bin/harness";
    let new = root.join("var/lib/pai-tasks/.local/bin/harness");
    symlink(old, helpers::path(&root, install::HARNESS, true).unwrap()).unwrap();
    let mut baseline = capture(&root, &state).unwrap();
    let dir = new.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    let scratch = dir.join(MOVE_NEXT);
    let installer = dir.join(".harness.lampos-pin");
    let original = b"exec /var/lib/lampos-tasks/bin/grid\n";
    let candidate = b"exec /var/lib/pai-tasks/bin/grid\n";
    fs::write(&installer, b"prior").unwrap();
    fs::write(&new, original).unwrap();
    fs::write(&scratch, b"prior").unwrap();
    assert!(baseline.save_launcher(&root).is_err());
    assert_eq!(fs::read(&scratch).unwrap(), b"prior");
    fs::remove_file(&scratch).unwrap();
    baseline.save_launcher(&root).unwrap();
    let receipt = serde_json::to_vec(&baseline).unwrap();
    for cut in [0, 18, candidate.len()] {
        let mut f = fs::File::create(&scratch).unwrap();
        std::io::Write::write_all(&mut f, &candidate[..cut]).unwrap();
        f.sync_all().unwrap();
        drop(f);
        for _ in 0..2 {
            let recovered: Baseline = serde_json::from_slice(&receipt).unwrap();
            recovered.launcher(&root, false).unwrap();
            assert_eq!(fs::read(&new).unwrap(), original);
            assert_eq!(fs::read(&installer).unwrap(), b"prior");
            assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
        }
    }
    fs::write(&scratch, b"unrelated").unwrap();
    assert!(baseline.launcher(&root, false).is_err());
    assert_eq!(fs::read(&scratch).unwrap(), b"unrelated");
}

// A Kept boot can enable a gateway after graph publication. The signed
// guests had a late absolute wants link outside the graph's numbered slots.
#[test]
fn explicit_return_withdraws_late_units_links_and_programs_but_keeps_live_writes() {
    use crate::migration::fence::tests::Manager;
    use std::path::PathBuf;
    fn inventory(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut result = BTreeMap::new();
        let mut stack = vec![
            root.join("etc/systemd/system"),
            root.join("opt"),
            root.join("usr/local/lib"),
        ];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if path == root.join("etc/systemd/system/.lampos-units-22000") {
                    continue;
                }
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    stack.push(path);
                    continue;
                }
                let bytes = if kind.is_symlink() {
                    fs::read_link(&path)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec()
                } else {
                    fs::read(&path).unwrap()
                };
                result.insert(path, bytes);
            }
        }
        result
    }
    let (tmp, mut state, mut build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let (_payload, _, files, manifest) = programs::tests::fixture();
    build.files = manifest.files;
    fs::create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
    // Indexed but initially disabled. Maintenance adds only its link.
    let units = root.join("etc/systemd/system");
    fs::copy(
        format!("{OLD}/lamp-skill-start-dir.service.fixture"),
        units.join("lamp-skill-start-dir.service"),
    )
    .unwrap();
    use std::os::unix::fs::MetadataExt;
    let legacy = include_bytes!("../../../tests/fixtures/21233/sysstat.conf.fixture");
    let paths = install::SYSSTAT_DROPINS.map(|name| helpers::path(&root, name, true).unwrap());
    let marker = root.join("etc/lampOS/sysstat-on");
    fs::write(&marker, b"enabled").unwrap();
    let inodes = paths.each_ref().map(|p| {
        records::write_whole(p, legacy, 0o644).unwrap();
        fs::metadata(p).unwrap().ino()
    });
    let old = inventory(&root);
    let baseline = capture(&root, &state).unwrap();
    let mut parents = Parents::capture(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    let mut manager = Manager::default();
    parents.record_units(&root, &graph).unwrap();
    programs::stage(&root, &build, &files).unwrap();
    parents.create(&root).unwrap();
    graph
        .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
        .unwrap();
    baseline.install(&root, &build, &mut state).unwrap();
    graph
        .finish_with(true, &mut manager, || baseline.publish_boot(&root))
        .unwrap();
    baseline.check_return_controls(&root).unwrap();
    assert!(root.join("etc/pai/robot.toml").is_file());
    assert!(root.join("etc/pai/ROBOT.md").is_file());
    assert_eq!(
        fs::read(root.join("etc/pai/sysstat-on")).unwrap(),
        b"enabled"
    );
    // Model a Kept boot. Region writes only when the bytes differ.
    for p in &paths {
        if fs::read(p).unwrap() != install::SYSSTAT_DROPIN.as_bytes() {
            records::write_whole(p, install::SYSSTAT_DROPIN.as_bytes(), 0o644).unwrap();
        }
    }
    for variant in [
        generated::Variant::OpenClaw,
        generated::Variant::Hermes(true),
        generated::Variant::Start,
    ] {
        let (_, name, text) = variant.unit();
        let unit = units.join(name);
        if variant != generated::Variant::Start {
            records::write_whole(&unit, text.as_bytes(), 0o644).unwrap();
        }
        symlink(
            format!("/etc/systemd/system/{name}"),
            units.join("multi-user.target.wants").join(name),
        )
        .unwrap();
        if variant == generated::Variant::OpenClaw {
            fs::remove_file(unit).unwrap();
        }
    }
    fs::write(root.join("var/lib/pai-memory/choice"), b"new choice").unwrap();
    crate::writer_unit::write(&root).unwrap();
    let writer = units.join(crate::writer_unit::UNIT);
    let original = fs::read(&writer).unwrap();
    fs::write(&writer, b"edited").unwrap();
    assert!(graph.pending_units().is_err());
    fs::write(&writer, original).unwrap();
    graph.pending_units().unwrap();
    assert!(writer.is_file());
    let receipt = serde_json::to_vec(&baseline).unwrap();
    let baseline: Baseline = serde_json::from_slice(&receipt).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    graph
        .restore_with_runtime(
            &mut manager,
            || Ok(()),
            Some(&mut || {
                baseline.withdraw_profile(&root)?;
                baseline.withdraw_boot(&root)
            }),
            || baseline.restore(&root, &build),
        )
        .unwrap();
    programs::restore(&root, &build).unwrap();
    parents.undo_units(&root, &graph).unwrap();
    parents.undo(&root).unwrap();
    assert_eq!(
        fs::read(root.join("var/lib/lampos-memory/choice")).unwrap(),
        b"new choice"
    );
    assert!(units.join(".lampos-units-22000/entries.json").is_file());
    assert!(
        root.join("var/lib/lampos-update/rename-data.json")
            .is_file()
    );
    assert_eq!(fs::read(&marker).unwrap(), b"enabled");
    assert!(!root.join("etc/pai/sysstat-on").exists());
    assert!(crate::migration::updater_only(&root));
    for (p, ino) in paths.iter().zip(inodes) {
        assert_eq!(
            fs::read_to_string(p).unwrap(),
            std::str::from_utf8(legacy).unwrap()
        );
        assert_eq!(fs::metadata(p).unwrap().ino(), ino);
    }
    let after = inventory(&root);
    let extra: Vec<_> = after.keys().filter(|p| !old.contains_key(*p)).collect();
    assert!(extra.is_empty(), "candidate leftovers: {extra:?}");
    assert_eq!(old, after);
    baseline.verify_restored(&root).unwrap();
}

#[test]
fn sysstat_conditions_are_independent_and_reject_foreign_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let paths = install::SYSSTAT_DROPINS.map(|name| helpers::path(root, name, true).unwrap());
    let legacy = include_bytes!("../../../tests/fixtures/21233/sysstat.conf.fixture");
    assert_eq!(sysstat(root).unwrap(), [false, false]);
    for (index, p) in paths.iter().enumerate() {
        records::write_whole(p, legacy, 0o644).unwrap();
        assert_eq!(sysstat(root).unwrap(), [index == 0, index == 1]);
        records::write_whole(p, b"[Unit]\nConditionPathExists=/foreign\n", 0o644).unwrap();
        assert!(sysstat(root).is_err());
        fs::remove_file(p).unwrap();
        symlink("/foreign", p).unwrap();
        assert!(sysstat(root).is_err());
        fs::remove_file(p).unwrap();
    }
}

fn check_layout(layout: &str, on: bool, older: bool) {
    use crate::migration::fence::tests::Manager;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (tmp, mut state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let etc = root.join("etc");
    let dir = etc.join("systemd/system");
    let watch = dir.join("lamp-region.path");
    let slice = dir.join("lampos.slice");
    let link = dir.join("multi-user.target.wants/pai-region.path");
    if layout=="21434" {
        state.installed=Some(Build{sequence:21434,commit:"64f4a6417b372f9798561444a19a1a70c3ed590d".into()});
    }
    let path=std::path::PathBuf::from(std::env::var("CASE4_ROOT").unwrap()).join(layout).join("etc/systemd/system");
    let mut input=Vec::new();
    for entry in fs::read_dir(path).unwrap() {
        let file=entry.unwrap();
        let bytes=fs::read(file.path()).unwrap();
        let target=dir.join(file.file_name());
        fs::write(&target,&bytes).unwrap();
        input.push((target,bytes));
    }
    if older { fs::remove_file(&watch).unwrap();fs::remove_file(&slice).unwrap(); }
    assert_eq!(input.len(),if older {59} else {61});
    let control = etc.join("systemd/system/pai-control.service.d");
    assert!(!control.exists());
    if !on {
        fs::remove_file(etc.join("systemd/system/lamp-control.service.d/developer.conf")).unwrap();
    }
    stock_hook(&root);
    let shared = root.join("usr/local/lib/pai");
    assert!(!shared.exists());
    let mut manager = Manager::default();
    let baseline = capture(&root, &state).unwrap();
    let baseline: Baseline =
        serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
    assert_eq!(baseline.independent().contains("lamp-region.path"), !older);
    let mut parents = Parents::capture(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    let kept = etc.join("systemd/system/lamp-voice.service.d");
    fs::create_dir_all(&kept).unwrap();
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o700)).unwrap();
    let before = || {
        graph
            .unit_dirs()
            .into_iter()
            .filter(|dir| root.join(&dir[1..]).is_dir())
            .collect::<Vec<_>>()
    };
    let original_dirs = before();
    parents.record_units(&root, &graph).unwrap();
    let units = baseline.originals(&root).unwrap();
    parents.create(&root).unwrap();
    graph.prepare(&units, 0, &mut manager).unwrap();
    let mode = |path: &Path| fs::symlink_metadata(path).unwrap().mode() & 0o7777;
    assert_eq!(mode(&control), 0o755);
    assert_eq!(mode(&kept), 0o700);
    assert_eq!(mode(&etc.join("pai/setup")), 0o755);
    assert_eq!(mode(&root.join("var/lib/pai-setup")), 0o700);
    baseline.install(&root, &build, &mut state).unwrap();
    assert_eq!(mode(&control.join("developer.conf")), 0o644);
    assert_eq!(crate::developer::Paths::under(&root).enabled().unwrap(), on);
    assert!(!etc.join("pai/robot.toml").exists());
    graph.finish_with(true,&mut manager,||baseline.publish_boot(&root)).unwrap();
    baseline.check_return_controls(&root).unwrap();
    let robot=pai_robot_file::RobotFile::read(&etc.join("pai/robot.toml")).unwrap();
    for part in robot.parts(){assert!(etc.join("pai/parts").join(part.as_str()).is_file());}
    let facts=fs::read_to_string("../../deploy/robots/lamp/robot.toml").unwrap();
    assert_eq!(fs::read_to_string(etc.join("pai/robot.toml")).unwrap(),facts.replace("/etc/lampOS/","/etc/pai/"));
    assert_eq!(fs::read(etc.join("pai/ROBOT.md")).unwrap(),fs::read("../../deploy/robots/lamp/ROBOT.md").unwrap());
    assert!(dir.join("pai.slice").is_file());
    assert!(dir.join("pai-region.path").is_file());
    assert_eq!(fs::read_link(&watch).unwrap(), Path::new("pai-region.path"));
    assert_eq!(slice.is_file(), !older);
    assert_eq!(link.is_symlink(), older);
    if older {
        assert_eq!(
            fs::read_link(&link).unwrap(),
            Path::new("../pai-region.path")
        );
    }
    let graph = baseline.graph(&root, build.sequence).unwrap();
    assert!(root.join("var/lib/pai-setup/done").is_file());
    graph
        .restore_with_runtime(&mut manager,||Ok(()),Some(&mut || {baseline.withdraw_profile(&root)?;baseline.withdraw_boot(&root)}),||baseline.restore(&root,&build))
        .unwrap();
    assert!(before().len() > original_dirs.len());
    parents.undo_units(&root, &graph).unwrap();
    parents.undo_units(&root, &graph).unwrap();
    assert_eq!(before(), original_dirs);
    assert!(kept.is_dir());
    parents.undo(&root).unwrap();
    baseline.verify_restored(&root).unwrap();
    assert_eq!(baseline.originals(&root).unwrap(), units);
    for file in [link, dir.join("pai.slice"), dir.join("pai-region.path")] {
        assert_eq!(
            fs::symlink_metadata(file).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
    for file in [watch, slice] {
        assert_eq!(fs::symlink_metadata(file).is_ok(), !older);
    }
    assert!(!root.join("var/lib/pai-setup").exists());
    assert!(!etc.join("pai").exists());
    for name in ["robot.toml","ROBOT.md"]{assert!(!etc.join("lampOS").join(name).try_exists().unwrap());}
    assert!(!shared.exists());
    // The same disk can admit and stage the hook again.
    let retry = capture(&root, &state).unwrap();
    retry.helpers.install(&root, &build).unwrap();
    assert!(shared.join("ns-bin/harness").is_file());
    retry.restore(&root, &build).unwrap();
    retry.verify_restored(&root).unwrap();
    assert!(!shared.exists());
    for (path,bytes) in input {assert_eq!(fs::read(path).unwrap(),bytes);}
}
#[test]
fn case_four_21233(){check_layout("21233",true,false);}
#[test]
fn case_four_21434(){check_layout("21434",true,false);}
#[test]
fn case_four_20508_step(){check_layout("20508-step",true,false);}
#[test]
fn case_four_20975(){check_layout("20975",true,false);}
#[test]
fn case_four_9980_step(){check_layout("9980-step",true,true);}
#[test]
fn case_four_partial_proxy(){check_layout("partial-proxy",true,true);}

#[test]
fn case_four_original_20508_units(){check_layout("20508",true,false);}

#[test]
fn case4_profile_matrix() {
    for layout in ["21233","21434","partial-proxy","20508-step"] {
        for kind in ["neither","toml","md","both","invalid"] {
            let (tmp, mut state, _) = profiled_stock();
            let root = tmp.path().canonicalize().unwrap();
            let dir = root.join("etc/systemd/system");
            if layout=="21434" {
                state.installed = Some(Build{sequence:21434,commit:"64f4a6417b372f9798561444a19a1a70c3ed590d".into()});
            }
            let source=std::path::PathBuf::from(std::env::var_os("CASE4_ROOT").unwrap()).join(layout).join("etc/systemd/system");
            for item in fs::read_dir(source).unwrap(){
                let file=item.unwrap();
                fs::write(dir.join(file.file_name()),fs::read(file.path()).unwrap()).unwrap();
            }
            if layout=="partial-proxy" {
                for unit in ["lampos.slice","lamp-region.path"] {fs::remove_file(dir.join(unit)).unwrap();}
            }
            stock_hook(&root);
            let old=root.join("etc/lampOS");
            assert!(!old.join("parts").exists() && !root.join("etc/pai").exists());
            if matches!(kind,"neither"|"toml"){fs::remove_file(old.join("ROBOT.md")).unwrap();}
            if matches!(kind,"neither"|"md"){fs::remove_file(old.join("robot.toml")).unwrap();}
            if kind=="invalid"{fs::write(old.join("robot.toml"),"[invalid").unwrap();}
            let before:Vec<_>=["robot.toml","ROBOT.md"].iter().map(|n|fs::read(old.join(n)).ok()).collect();
            let status=capture(&root,&state).map(|_|"accepted").unwrap_or_else(|why|{eprintln!("reason {why}");"refused"});
            eprintln!("matrix {layout} {kind} {status}");
            // Owner's rule (#11515): an old pair the new OS can't use is
            // left as found and the build's pair is used; no kind refuses.
            assert_eq!(status,"accepted");
            if matches!(kind,"toml"|"md"|"invalid"){
                let after:Vec<_>=["robot.toml","ROBOT.md"].iter().map(|n|fs::read(old.join(n)).ok()).collect();
                assert_eq!(before,after,"{layout} {kind}: old pair not left as found");
            }
        }
    }
}


mod release21233 {
    use std::{
        fs,
        io::{self, Read},
        os::unix::fs::MetadataExt,
        path::Path,
    };

    pub const FLAG: &str = "/etc/systemd/system/lamp-control.service.d/developer.conf";
    pub const ON: &str = "[Service]\nEnvironment=LAMP_CONTROL=on\n";

    /// The live gate. Missing, unreadable or untrusted flags are always Off.
    pub fn on() -> bool {
        read(Path::new(FLAG), 0).unwrap_or(false)
    }

    /// Validate a flag in an installation root. Live callers use uid 0; the owner
    /// argument allows synthetic filesystem tests without privileged chown calls.
    pub fn read(flag: &Path, owner: u32) -> io::Result<bool> {
        let fd = match rustix::fs::open(
            flag,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::NOFOLLOW
                | rustix::fs::OFlags::NONBLOCK
                | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let file = fs::File::from(fd);
        let meta = file.metadata()?;
        if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o7777 != 0o644 {
            return Err(io::Error::other(
                "kit flag must be a root-owned regular file with mode 0644",
            ));
        }
        check_folder(flag, owner)?;
        let mut bytes = Vec::new();
        file.take(ON.len() as u64 + 1).read_to_end(&mut bytes)?;
        if bytes != ON.as_bytes() {
            return Err(io::Error::other("kit flag has unknown content"));
        }
        Ok(true)
    }

    /// The lampos service account must be able to traverse the developer drop-in directory and
    /// its systemd configuration parent. Do not open an existing closed folder.
    pub fn check_folder(flag: &Path, owner: u32) -> io::Result<()> {
        let folder = flag
            .parent()
            .ok_or_else(|| io::Error::other("kit flag has no parent"))?;
        let meta = fs::symlink_metadata(folder)?;
        if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o7777 != 0o755 {
            return Err(io::Error::other(
                "kit folder must be root-owned with mode 0755",
            ));
        }
        let parent = folder
            .parent()
            .ok_or_else(|| io::Error::other("kit folder has no parent"))?;
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir()
            || meta.uid() != owner
            || meta.mode() & 0o022 != 0
            || meta.mode() & 0o001 == 0
        {
            return Err(io::Error::other(
                "kit configuration parent must be root-owned, non-writable and traversable by other users",
            ));
        }
        Ok(())
    }

    fn remove(path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        if let Some(parent) = path.parent() {
            fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    }
    fn follow_dropin(
        path: &Path,
        on: bool,
        text: &str,
        write: impl FnOnce(&[u8]) -> io::Result<()>,
    ) -> io::Result<bool> {
        if on {
            if fs::read(path).ok().as_deref() == Some(text.as_bytes()) {
                return Ok(false);
            }
            write(text.as_bytes())?;
            return Ok(true);
        }
        if fs::symlink_metadata(path).is_err() {
            return Ok(false);
        }
        remove(path)?;
        Ok(true)
    }
    pub(super) fn write_choice(path: &Path, on: bool) {
        follow_dropin(path, on, ON, |bytes| {
            crate::records::write_whole(path, bytes, 0o644)
        })
        .unwrap();
    }
}

mod release21434 {
    use std::{
        fs,
        io::{self, Read},
        os::unix::fs::MetadataExt,
        path::Path,
    };

    pub const FLAG: &str = "/etc/systemd/system/lamp-control.service.d/developer.conf";
    pub const ON: &str = "[Service]\nEnvironment=LAMP_CONTROL=on\n";

    /// The live gate. Missing, unreadable or untrusted flags are always Off.
    pub fn on() -> bool {
        read(Path::new(FLAG), 0).unwrap_or(false)
    }

    /// Validate a flag in an installation root. Live callers use uid 0; the owner
    /// argument allows synthetic filesystem tests without privileged chown calls.
    pub fn read(flag: &Path, owner: u32) -> io::Result<bool> {
        let fd = match rustix::fs::open(
            flag,
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::NOFOLLOW
                | rustix::fs::OFlags::NONBLOCK
                | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let file = fs::File::from(fd);
        let meta = file.metadata()?;
        if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o7777 != 0o644 {
            return Err(io::Error::other(
                "kit flag must be a root-owned regular file with mode 0644",
            ));
        }
        check_folder(flag, owner)?;
        let mut bytes = Vec::new();
        file.take(ON.len() as u64 + 1).read_to_end(&mut bytes)?;
        if bytes != ON.as_bytes() {
            return Err(io::Error::other("kit flag has unknown content"));
        }
        Ok(true)
    }

    /// The lampos service account must be able to traverse the developer drop-in directory and
    /// its systemd configuration parent. Do not open an existing closed folder.
    pub fn check_folder(flag: &Path, owner: u32) -> io::Result<()> {
        let folder = flag
            .parent()
            .ok_or_else(|| io::Error::other("kit flag has no parent"))?;
        let meta = fs::symlink_metadata(folder)?;
        if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o7777 != 0o755 {
            return Err(io::Error::other(
                "kit folder must be root-owned with mode 0755",
            ));
        }
        let parent = folder
            .parent()
            .ok_or_else(|| io::Error::other("kit folder has no parent"))?;
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir()
            || meta.uid() != owner
            || meta.mode() & 0o022 != 0
            || meta.mode() & 0o001 == 0
        {
            return Err(io::Error::other(
                "kit configuration parent must be root-owned, non-writable and traversable by other users",
            ));
        }
        Ok(())
    }

    fn remove(path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        if let Some(parent) = path.parent() {
            fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    }
    fn follow_dropin(
        path: &Path,
        on: bool,
        text: &str,
        write: impl FnOnce(&[u8]) -> io::Result<()>,
    ) -> io::Result<bool> {
        if on {
            if fs::read(path).ok().as_deref() == Some(text.as_bytes()) {
                return Ok(false);
            }
            write(text.as_bytes())?;
            return Ok(true);
        }
        if fs::symlink_metadata(path).is_err() {
            return Ok(false);
        }
        remove(path)?;
        Ok(true)
    }
    pub(super) fn write_choice(path: &Path, on: bool) {
        follow_dropin(path, on, ON, |bytes| {
            crate::records::write_whole(path, bytes, 0o644)
        })
        .unwrap();
    }
}
#[test]
fn case_one_train_bridge() {
    use std::os::unix::fs::MetadataExt;
    let mut bad = Vec::new();
    for (sequence, commit) in [
        (21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261"),
        (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d"),
    ] {
        for desired in [false, true] {
            let (tmp, mut state, build) = fixture();
            state.installed = Some(Build {
                sequence,
                commit: commit.into(),
            });
            let root = tmp.path().canonicalize().unwrap();
            let owner = fs::metadata(&root).unwrap().uid();
            let old = root.join("etc/systemd/system/lamp-control.service.d/developer.conf");
            let legacy = || {
                if sequence == 21233 {
                    release21233::read(&old, owner).unwrap()
                } else {
                    release21434::read(&old, owner).unwrap()
                }
            };
            let write = |on| {
                if sequence == 21233 {
                    release21233::write_choice(&old, on)
                } else {
                    release21434::write_choice(&old, on)
                }
            };
            fs::remove_file(&old).unwrap();
            write(true);
            assert!(legacy());
            if !desired {
                write(false);
            }
            assert_eq!(legacy(), desired);
            assert_eq!(old.exists(), desired);
            let new = crate::developer::Paths::under(&root);
            assert!(new.enabled().unwrap(), "missing new flag defaults on");
            let unit = include_str!("../../../../../deploy/product/pai-bridge.service");
            assert!(
                unit.lines()
                    .any(|s| s == "ExecCondition=/opt/pai/setup/current/pai-setup kit check")
            );
            assert!(
                unit.lines()
                    .any(|s| s == "ConditionPathExists=/var/lib/pai-setup/done")
            );
            for retry in 0..2 {
                let base = capture(&root, &state).unwrap();
                let bytes = serde_json::to_vec(&base).unwrap();
                let mut next = state.clone();
                for pass in 0..2 {
                    let receipt: Baseline = serde_json::from_slice(&bytes).unwrap();
                    receipt.install(&root, &build, &mut next).unwrap();
                    if pass == 1 {
                        receipt.publish_boot(&root).unwrap();
                    }
                    let cold = crate::developer::Paths::under(&root);
                    receipt.settings.controls_match(&root, true).unwrap();
                    let allows = cold.enabled().unwrap();
                    assert_eq!(fs::read_to_string(&cold.flag).ok().as_deref(), Some(if desired { pai_msgs::kit::ON } else { pai_msgs::kit::OFF }));
                    assert_eq!(allows, pai_msgs::kit::read(&cold.flag, owner).unwrap());
                    assert!(!cold.pending.exists());
                    println!(
                        "release={sequence} desired={desired} retry={retry} install={pass} candidate_flag={} kit_check={allows}",
                        cold.flag.exists()
                    );
                    if allows != desired {
                        bad.push((sequence, desired, retry, pass));
                    }
                }
                base.withdraw_profile(&root).unwrap();
                base.withdraw_boot(&root).unwrap();
                for _ in 0..2 {
                    let receipt: Baseline = serde_json::from_slice(&bytes).unwrap();
                    receipt.restore(&root, &build).unwrap();
                    receipt.verify_restored(&root).unwrap();
                    assert_eq!(legacy(), desired);
                    assert!(!new.flag.exists());
                }
            }
        }
    }
    assert!(bad.is_empty(), "wrong kit gate {bad:?}");
}

#[test]
fn case_one_graph_settings() {
    use crate::migration::fence::tests::Manager;
    let mut bad = Vec::new();
    for (sequence, commit) in [
        (21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261"),
        (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d"),
    ] {
        let (tmp, mut state, build) = stock();
        state.installed = Some(Build {
            sequence,
            commit: commit.into(),
        });
        let root = tmp.path().canonicalize().unwrap();
        let flag = root.join("etc/systemd/system/lamp-control.service.d/developer.conf");
        use std::os::unix::fs::MetadataExt;
        let owner = fs::metadata(&root).unwrap().uid();
        let legacy = || {
            if sequence == 21233 {
                release21233::read(&flag, owner).unwrap()
            } else {
                release21434::read(&flag, owner).unwrap()
            }
        };
        let write = |on| {
            if sequence == 21233 {
                release21233::write_choice(&flag, on)
            } else {
                release21434::write_choice(&flag, on)
            }
        };
        fs::remove_file(&flag).unwrap();
        write(true);
        assert!(legacy());
        write(false);
        assert!(!legacy());

        let new = crate::developer::Paths::under(&root);
        let record =
            br#"{"version":1,"clock_id":"boot-a","muted":true,"through_us":71,"reason":"sleep"}"#;
        let rows = [
            (
                "lampOS/voice/mute/record.json",
                "pai/voice/mute/record.json",
                record.as_slice(),
            ),
            (
                "lampos-output-caps/kept-volume",
                "pai-output-caps/kept-volume",
                b"37\n",
            ),
            (
                "lampos-skills-state/camera",
                "pai-skills-state/camera",
                b"from-the-store\n",
            ),
        ];
        for (old, _, data) in rows {
            let file = root.join("var/lib").join(old);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            records::write_whole(&file, data, 0o600).unwrap();
        }
        let check = |forward: bool| {
            assert!(!new.pending.exists());
            if !forward {
                assert!(!legacy());
            }
            for (old, new, data) in rows {
                let (yes, no) = if forward { (new, old) } else { (old, new) };
                assert_eq!(fs::read(root.join("var/lib").join(yes)).unwrap(), data);
                let left = root.join("var/lib").join(no);
                // #11523: forward leaves the old name as a link to the new one.
                // The link may be the file or a folder above it.
                let linked = forward
                    && fs::canonicalize(&left).is_ok_and(|real| {
                        real == fs::canonicalize(root.join("var/lib").join(yes)).unwrap()
                    });
                assert!(linked || left.symlink_metadata().is_err(), "{}", left.display());
            }
        };
        check(false);
        let mut manager = Manager::default();
        let baseline = capture(&root, &state).unwrap();
        let mut parents = Parents::capture(&root).unwrap();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        parents.record_units(&root, &graph).unwrap();
        let units = baseline.originals(&root).unwrap();
        parents.create(&root).unwrap();
        let legacy_rules = root.join("etc/tmpfiles.d/lampos.conf");
        let new_rules = root.join("etc/tmpfiles.d/pai.conf");
        baseline.legacy_boot(&root, true).unwrap();
        assert!(!legacy_rules.exists() && !new_rules.exists());
        check(false);
        graph.prepare(&units, 0, &mut manager).unwrap();
        check(true);
        baseline.install(&root, &build, &mut state).unwrap();
        assert!(!legacy_rules.exists() && !new_rules.exists());
        graph
            .finish_with(true, &mut manager, || {
                baseline.publish_boot(&root)?;
                check(true);
                Ok(())
            })
            .unwrap();
        assert!(new_rules.exists() && !legacy_rules.exists());
        check(true);
        let done = root.join("var/lib/pai-setup/done").is_file();
        baseline.settings.controls_match(&root, true).unwrap();
        let kit = crate::developer::Paths::under(&root).enabled().unwrap();
        let service =
            fs::read_to_string(root.join("etc/systemd/system/pai-bridge.service")).unwrap();
        assert!(
            service
                .lines()
                .any(|s| s == "ConditionPathExists=/var/lib/pai-setup/done")
        );
        assert!(
            service
                .lines()
                .any(|s| s == "ExecCondition=/opt/pai/setup/current/pai-setup kit check")
        );
        assert!(done);
        println!(
            "release={sequence} moved done={done} kit_check={kit} candidate_flag={}",
            new.flag.exists()
        );
        if done && kit {
            bad.push(sequence);
        }
        let mut prepare = || {
            baseline.withdraw_profile(&root)?;
            baseline.withdraw_boot(&root)?;
            assert!(!legacy_rules.exists() && !new_rules.exists());
            check(true);
            Ok(())
        };
        graph
            .restore_with_runtime(
                &mut manager,
                || Ok(()),
                Some(&mut prepare),
                || {
                    assert!(!legacy_rules.exists() && !new_rules.exists());
                    baseline.restore(&root, &build)?;
                    check(false);
                    Ok(())
                },
            )
            .unwrap();
        parents.undo_units(&root, &graph).unwrap();
        parents.undo(&root).unwrap();
        baseline.verify_restored(&root).unwrap();
        assert!(legacy_rules.exists() && !new_rules.exists());
        check(false);
    }
    assert!(bad.is_empty(), "Bridge eligible after legacy Off {bad:?}");
}
