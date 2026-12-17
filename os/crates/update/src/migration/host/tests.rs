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
        old.withdraw_boot(root).unwrap();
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
    old.publish_boot(root).unwrap();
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

pub(in crate::migration) fn stock() -> (tempfile::TempDir, State, Manifest) {
    use std::os::unix::fs::PermissionsExt;
    let (tmp, state, build) = fixture();
    let root = tmp.path().canonicalize().unwrap();
    let etc = root.join("etc");
    for name in ["ROBOT.md", "robot.toml"] {
        fs::remove_file(etc.join("pai").join(name)).unwrap();
    }
    fs::remove_dir(etc.join("pai")).unwrap();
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
    (tmp, state, build)
}

/// Exercise the product graph and settings together without the guest helper's
/// pre-created directories. Only systemd operations are simulated.
#[test]
fn stock_graph_copies_installs_and_reverses_without_guest_preparation() {
    use crate::migration::fence::tests::Manager;
    let (tmp, mut state, build) = stock();
    let root = tmp.path().canonicalize().unwrap();
    let etc = root.join("etc");
    stock_hook(&root);
    let shared = root.join("usr/local/lib/pai");
    assert!(!shared.exists());
    let mut manager = Manager::default();
    let baseline = capture(&root, &state).unwrap();
    let mut parents = Parents::capture(&root).unwrap();
    let graph = baseline.graph(&root, build.sequence).unwrap();
    let kept = etc.join("systemd/system/lamp-voice.service.d");
    fs::create_dir(&kept).unwrap();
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
    baseline.install(&root, &build, &mut state).unwrap();
    graph.finish(true, &mut manager).unwrap();
    assert!(root.join("var/lib/pai-setup/done").is_file());
    graph
        .restore_verified(&mut manager, || baseline.restore(&root, &build))
        .unwrap();
    assert!(before().len() > original_dirs.len());
    parents.undo_units(&root, &graph).unwrap();
    parents.undo_units(&root, &graph).unwrap();
    assert_eq!(before(), original_dirs);
    assert!(kept.is_dir());
    parents.undo(&root).unwrap();
    baseline.verify_restored(&root).unwrap();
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
            assert!(new.enabled().unwrap(), "fresh image must remain on");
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
                    receipt.settings.verify_kit(&root).unwrap();
                    let allows = cold.enabled().unwrap();
                    assert_eq!(fs::read_to_string(&cold.flag).unwrap(), if desired {pai_msgs::kit::ON} else {pai_msgs::kit::OFF});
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
                assert!(!root.join("var/lib").join(no).try_exists().unwrap());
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
        baseline.settings.verify_kit(&root).unwrap();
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
