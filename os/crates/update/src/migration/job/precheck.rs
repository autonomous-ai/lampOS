//! Pre-grant inspection, independent of the signed gate and of any writer.
//! Only the live form may consult the local manager, bus and mount namespace.
use super::*;
use crate::migration::{accounts, host, inventory};

// The models the Programs preflight reads: the build's own. A test sets
// its own list, with bytes it can hold, and none otherwise.
#[cfg(not(test))]
fn preflight(models: &[crate::manifest::Model]) -> Vec<crate::manifest::Model> {
    models.to_vec()
}
#[cfg(test)]
thread_local! {
    pub(in crate::migration) static PREFLIGHT: std::cell::RefCell<Vec<crate::manifest::Model>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
#[cfg(test)]
fn preflight(_: &[crate::manifest::Model]) -> Vec<crate::manifest::Model> {
    PREFLIGHT.with(|models| models.borrow().clone())
}

pub fn precheck(snapshot: Option<&Path>, will_install: impl FnMut(&str)) -> Result<(), String> {
    precheck_with(snapshot, will_install, |_| {})
}

/// [`precheck`], with each store still being written while it was read,
/// only by processes the switch stops, said through `live_writes`, a line
/// each, never as a refusal: the switch seals every store again after
/// stopping them. On the live host the writers are read from `/proc`
/// ([`crate::migration::writers`]) and weighed against the fence the switch
/// itself would hold; a snapshot that changes is refused.
pub fn precheck_with(
    snapshot: Option<&Path>,
    will_install: impl FnMut(&str),
    live_writes: impl FnMut(&str),
) -> Result<(), String> {
    let proc = snapshot.is_none().then_some(Path::new("/proc"));
    precheck_in(snapshot, proc, will_install, live_writes)
}

// `proc`: where the host's processes are read, on the live host only.
fn precheck_in(
    snapshot: Option<&Path>,
    proc: Option<&Path>,
    mut will_install: impl FnMut(&str),
    mut live_writes: impl FnMut(&str),
) -> Result<(), String> {
    let image = snapshot
        .map(fs::canonicalize)
        .transpose()
        .map_err(|_| "cannot open snapshot root")?;
    if image.as_deref() == Some(Path::new("/")) {
        return Err("omit --root to check the live host".into());
    }
    let root = image.as_deref().unwrap_or(Path::new("/"));
    let records = Records::new(root.join(crate::install::RECORDS.trim_start_matches('/')));
    let mut errors = Vec::new();
    let mut planned = std::collections::BTreeSet::new();
    planned.insert(crate::install::TMPFILES_PATH.to_owned());
    match crate::install::models() {
        Ok(models) => {
            // The Programs preflight: every legacy model read as the switch
            // reads it to copy it, so no refusal here means none there.
            errors.extend(host::programs::check_models(root, &preflight(&models)));
            planned.extend(models.into_iter().map(|model| model.path))
        }
        Err(why) => errors.push(why),
    }
    let state = records
        .legacy_state()
        .map_err(|why| errors.push(why.into()))
        .ok();
    if let Err(why) = ready(root, &records) {
        errors.push(why);
    }
    for (name, reason) in [
        (HELD, "migration held for review"),
        (ACTIVE, "migration job in progress"),
        (switch::KEPT, "migration already kept"),
        ("self.json", "updater handover pending"),
        ("journal.json", "ordinary update pending"),
    ] {
        if !absent(&records.folder().join(name)) {
            errors.push(reason.into());
        }
    }
    if !absent(&root.join("etc/systemd/system/pai.target")) {
        errors.push("candidate target already present".into());
    }
    if let Some(state) = &state {
        if state.startup.is_some() {
            errors.push("startup confirmation pending".into());
        }
        if state.systemd_owed {
            errors.push("systemd reload pending".into());
        }
        if !state.settings_writing.is_empty() {
            errors.push("settings write pending".into());
        }
    }
    if !fs::symlink_metadata(root.join("var/lib/lampos-setup/done")).is_ok_and(|m| m.is_file()) {
        errors.push("missing completed setup marker".into());
    }
    for part in crate::install::parts() {
        if part.binary == crate::own::BINARY {
            continue;
        }
        planned.insert(format!("{}current/{}", part.folder, part.binary));
        for (_, names) in crate::install::BESIDE
            .iter()
            .filter(|(binary, _)| *binary == part.binary)
        {
            planned.extend(
                names
                    .iter()
                    .map(|name| format!("{}current/{name}", part.folder)),
            );
        }
        if !absent(&root.join(part.folder.trim_matches('/'))) {
            errors.push(format!("occupied program destination {}", part.folder));
        }
    }
    let baseline = host::check_files(root, state.as_ref(), &mut errors, &mut planned);
    let mut parents = host::Parents::capture(root)
        .map_err(|why| errors.push(why))
        .ok();
    // The graph's fence: what the switch would stop before it seals.
    let mut fence = None;
    if let Some(baseline) = &baseline {
        // The graph needs a nonzero sequence. No work directory or release
        // is opened by this structural check.
        match baseline.graph(root, 1) {
            Ok(graph) => {
                if let Some(plan) = &mut parents
                    && let Err(why) = plan.record_units(root, &graph)
                {
                    errors.push(why);
                }
                planned.extend(graph.installed_files());
                errors.extend(graph.conflicts());
                errors.extend(baseline.check_dropins(&graph).err());
                fence = Some(graph);
            }
            Err(why) => errors.push(why),
        }
    }
    let mut writing = Vec::new();
    // A store still written live is a note only when that fence stops
    // every writer. Without a fence or a host, it is refused as it is.
    let outside = |store: &Path| match (proc, &fence) {
        (Some(proc), Some(graph)) => {
            crate::migration::writers::outside_fence(proc, store, &|unit| graph.stops(unit))
        }
        _ => Some(""),
    };
    errors.extend(
        [
            crate::migration::setting_paths::check_originals(root, records.folder()).err(),
            runtime::check_paths(root).err(),
            accounts::files::Locked::inspect(root).err(),
            inventory::check_store(root, true).err(),
            crate::private_stores::empty_destination(root).err(),
            inventory::preflight_live(
                root,
                &[0; 32],
                crate::private_stores::Live {
                    writing: &mut writing,
                    outside: &outside,
                },
            )
            .err(),
        ]
        .into_iter()
        .flatten(),
    );

    if image.is_none() {
        // Snapshot storage says nothing about free space on the lamp.
        errors.extend(check_space(&records, &Statvfs).err());
        let mut manager = crate::world::Systemctl::default();
        errors.extend(
            [
                own::recovery_ready(root, &mut manager).err(),
                starts::admit(&mut manager).err(),
                mounts::verify(false).err(),
            ]
            .into_iter()
            .flatten(),
        );
        if let Some(baseline) = baseline
            && let Err(why) = baseline
                .originals(root)
                .and_then(|units| host::health::capture(&baseline, &units))
                .and_then(|(running, before)| essentials::candidate(&before, &running))
        {
            errors.push(why);
        }
    }
    // A check that refuses several things says one per line: one each.
    errors = errors
        .iter()
        .flat_map(|message| message.lines().map(str::to_owned))
        .collect();
    // An unknown activation can contain a locally chosen name. It is
    // never part of a report shared with the release team.
    for message in &mut errors {
        if message.starts_with("unknown product activation ") {
            *message = "unknown product activation".into();
        }
    }
    for line in &writing {
        live_writes(line);
    }
    for path in planned {
        if absent(&root.join(path.trim_start_matches('/'))) {
            will_install(&path);
        }
    }
    errors.sort();
    errors.dedup();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} migration checks failed\n- {}",
            errors.len(),
            errors.join("\n- ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, os::unix::fs::MetadataExt, path::PathBuf};

    fn image(root: &Path) -> BTreeMap<PathBuf, (u64, u32, i64, i64)> {
        let mut files = BTreeMap::new();
        let mut dirs = vec![root.to_owned()];
        while let Some(dir) = dirs.pop() {
            for item in fs::read_dir(dir).unwrap() {
                let path = item.unwrap().path();
                let meta = fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    dirs.push(path.clone());
                }
                files.insert(
                    path,
                    (meta.ino(), meta.mode(), meta.ctime(), meta.ctime_nsec()),
                );
            }
        }
        files
    }

    struct Available(u64);

    impl Disk for Available {
        fn free(&self, folder: &Path) -> io::Result<u64> {
            assert!(folder.ends_with("var/lib/lampos-update"));
            Ok(self.0)
        }
    }

    #[test]
    fn one_byte_below_three_gb_refuses_before_creating_any_records() {
        let (tmp, _, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let before = image(&root);
        let disk = Available(2_999_999_999);
        let reason = "migration requires at least 3 GB free";
        assert_eq!(forward_lock(&records, &disk).err().as_deref(), Some(reason));
        assert_eq!(before, image(&root));
    }

    #[test]
    fn exactly_three_gb_admits_a_stock_switch_and_return() {
        use crate::migration::fence::tests::Manager;
        let (tmp, mut state, build) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = forward_lock(&records, &Available(3_000_000_000)).unwrap();
        let baseline = host::capture(&root, &state).unwrap();
        let originals = baseline.originals(&root).unwrap();
        let mut parents = host::Parents::capture(&root).unwrap();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        parents.record_units(&root, &graph).unwrap();
        parents.create(&root).unwrap();
        let mut manager = Manager::default();
        graph.prepare(&originals, 0, &mut manager).unwrap();
        baseline.install(&root, &build, &mut state).unwrap();
        graph.finish(true, &mut manager).unwrap();
        assert!(root.join("var/lib/pai-setup/done").is_file());
        graph
            .restore_verified(&mut manager, || baseline.restore(&root, &build))
            .unwrap();
        parents.undo_units(&root, &graph).unwrap();
        parents.undo(&root).unwrap();
        baseline.verify_restored(&root).unwrap();
        assert_eq!(baseline.originals(&root).unwrap(), originals);
        assert!(root.join("var/lib/lampos-setup/done").is_file());
        assert!(!root.join("var/lib/pai-setup").exists());
    }

    #[test]
    fn stock_and_aged_layouts_accept_both_profile_shapes_without_writes() {
        for (sequence, commit) in [
            (21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261"),
            (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d"),
        ] {
            for aged in [false, true] {
                let (tmp, mut state, _) = host::tests::stock();
                let root = tmp.path().canonicalize().unwrap();
                fs::create_dir(root.join("run")).unwrap();
                state.installed = Some(crate::records::Build {
                    sequence,
                    commit: commit.into(),
                });
                let records = Records::new(root.join("var/lib/lampos-update"));
                records.save_state(&state).unwrap();
                if aged {
                    for name in ["lamp-region.path", "lampos.slice"] {
                        fs::remove_file(root.join("etc/systemd/system").join(name)).unwrap();
                    }
                }
                for missing in [true, false] {
                    if !missing {
                        fs::create_dir_all(root.join("etc/lampOS")).unwrap();
                        for name in ["robot.toml", "ROBOT.md"] {
                            fs::copy(
                                format!("../../deploy/robots/lamp/{name}"),
                                root.join("etc/lampOS").join(name),
                            )
                            .unwrap();
                        }
                    }
                    let before = image(&root);
                    let mut plan = std::collections::BTreeSet::new();
                    precheck(Some(&root), |path| {
                        assert!(plan.insert(path.to_owned()));
                    })
                    .unwrap();
                    for name in ["/etc/pai/robot.toml", "/etc/pai/ROBOT.md"] {
                        assert_eq!(plan.contains(name), missing);
                    }
                    for name in [
                        "/etc/pai/parts/body",
                        "/etc/systemd/system/pai.slice",
                        "/etc/systemd/system/pai-region.path",
                        "/opt/pai/voice/current/pai-voice",
                    ] {
                        assert!(plan.contains(name), "{name}");
                    }
                    assert_eq!(before, image(&root));
                }
            }
        }
    }

    #[test]
    fn each_occupied_marker_is_named_regardless_of_mode() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, state, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        let parts = root.join("etc/pai/parts");
        fs::create_dir_all(&parts).unwrap();
        for mode in [0o600, 0o644] {
            for part in ["body", "voice"] {
                let file = parts.join(part);
                fs::write(&file, b"private marker contents").unwrap();
                fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            }
            let before = image(&root);
            let mut plan = std::collections::BTreeSet::new();
            let failure = precheck(Some(&root), |name| {
                plan.insert(name.to_owned());
            })
            .unwrap_err();
            for part in ["body", "voice"] {
                let name = format!("/etc/pai/parts/{part}");
                assert_eq!(
                    failure.matches(&format!("occupied setting {name}")).count(),
                    1,
                    "{failure}"
                );
                assert!(!plan.contains(&name));
            }
            assert!(plan.contains("/etc/pai/robot.toml"));
            assert!(!failure.contains("private marker contents"));
            assert_eq!(before, image(&root));
        }
    }

    // Both stock 21233 images ship the Voice fault hook. Only its exact
    // bytes pass. Changed bytes are the old OS's, parked as found (#9961).
    #[test]
    fn the_shipped_voice_fault_hook_passes_and_so_do_changed_bytes() {
        let stock = fs::read("tests/fixtures/21233/lamp-fault-keep.conf.fixture").unwrap();
        let mut changed = stock.clone();
        changed.extend_from_slice(b"\n# local\n");
        // A mode other than 0644 is parked too, never refused (the PM's
        // (a), #9961 c7841077557).
        for (bytes, mode, accepted) in [
            (stock, 0o644, true),
            (changed.clone(), 0o644, true),
            (changed, 0o600, true),
        ] {
            let (tmp, state, _) = host::tests::stock();
            let root = tmp.path().canonicalize().unwrap();
            fs::create_dir(root.join("run")).unwrap();
            Records::new(root.join("var/lib/lampos-update"))
                .save_state(&state)
                .unwrap();
            let hook = root.join("etc/systemd/system/lamp-voice.service.d/lamp-fault-keep.conf");
            fs::create_dir_all(hook.parent().unwrap()).unwrap();
            fs::write(&hook, &bytes).unwrap();
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(mode)).unwrap();
            }
            let before = image(&root);
            let result = precheck(Some(&root), |_| {});
            if accepted {
                result.unwrap();
            } else {
                let failure = result.unwrap_err();
                assert!(
                    failure.contains(
                        "unreviewed local systemd override in /etc/systemd/system/lamp-voice.service.d"
                    ),
                    "{failure}"
                );
            }
            assert_eq!(before, image(&root));
        }
    }

    // A link left inside a store names the store, never the link or its target.
    #[test]
    fn lamp_dbdas_leftover_link_in_tasks_is_left_out_and_the_check_passes() {
        let (tmp, state, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        let store = root.join("var/lib/lampos-tasks/store");
        fs::create_dir_all(&store).unwrap();
        std::os::unix::fs::symlink("/opt/lampOS/voice/private-target", store.join(".leftover"))
            .unwrap();
        // lamp-dbda's shape (#9961): a link into the old OS is never the
        // person's data. It is left out, and the check passes (the owner's
        // rule). Read only: nothing on the lamp changes.
        let before = image(&root);
        precheck(Some(&root), |_| {}).unwrap();
        assert_eq!(before, image(&root));
    }

    #[test]
    fn one_check_names_every_refused_store_and_kind() {
        let (tmp, state, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        let tasks = root.join("var/lib/lampos-tasks/store");
        fs::create_dir_all(&tasks).unwrap();
        std::os::unix::fs::symlink("/opt/lampOS/voice/private-target", tasks.join(".leftover"))
            .unwrap();
        std::os::unix::fs::symlink("/var/lib/private-other", tasks.join("private-two")).unwrap();
        let memory = root.join("var/lib/lampos-memory");
        fs::create_dir_all(&memory).unwrap();
        std::os::unix::fs::symlink("elsewhere", memory.join("private-name")).unwrap();
        // The owner's rule (#9961): those links are the old OS's, left out.
        // What still refuses is memories that cannot be read whole.
        let mut deep = memory.join("private-deep");
        for _ in 0..130 {
            deep.push("d");
        }
        fs::create_dir_all(&deep).unwrap();
        let before = image(&root);
        let failure = precheck(Some(&root), |_| {}).unwrap_err();
        let refused = |store: &str| {
            failure
                .lines()
                .filter(|l| l.contains("cannot seal private store (") && l.ends_with(store))
                .count()
        };
        assert_eq!(refused(") in /var/lib/lampos-memory"), 1, "{failure}");
        assert!(
            failure.contains("(entry metadata, Other) in /var/lib/lampos-memory"),
            "{failure}"
        );
        assert_eq!(refused(") in /var/lib/lampos-tasks"), 0, "{failure}");
        for private in [
            "leftover",
            "private-target",
            "private-two",
            "private-other",
            "private-name",
            "private-deep",
            "elsewhere",
        ] {
            assert!(!failure.contains(private), "{failure}");
        }
        assert_eq!(before, image(&root));
    }

    #[test]
    fn a_live_check_says_only_stores_written_by_what_the_switch_stops() {
        use std::os::unix::fs::MetadataExt;
        let (tmp, state, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        let store = root.join("var/lib/lampos-hermes");
        fs::create_dir_all(&store).unwrap();
        fs::write(store.join("state.db"), b"agent").unwrap();
        let owner = fs::metadata(&store).unwrap().uid();
        // The host's processes, as /proc shows them: one writer of the
        // store, in the unit named.
        let procs = tempfile::tempdir().unwrap();
        let writer_in = |unit: &str| {
            let proc = procs.path().join(unit.trim_start_matches('/'));
            let pid = proc.join("42");
            fs::create_dir_all(pid.join("fd")).unwrap();
            fs::write(
                pid.join("status"),
                format!("Uid:\t{owner}\t{owner}\t{owner}\t{owner}\n"),
            )
            .unwrap();
            fs::write(pid.join("cgroup"), format!("0::{unit}\n")).unwrap();
            std::os::unix::fs::symlink("/", pid.join("cwd")).unwrap();
            proc
        };
        let fenced = writer_in("/system.slice/lamp-tasks.service");
        let manager =
            writer_in("/user.slice/user-996.slice/user@996.service/app.slice/harnessd.service");
        let by_hand = writer_in("/system.slice/lamp-by-hand.service");
        let check = |reads: usize, proc: &Path| {
            crate::private_stores::WRITING
                .with(|w| *w.borrow_mut() = vec![("var/lib/lampos-hermes", reads)]);
            let mut said = Vec::new();
            let result = precheck_in(
                Some(&root),
                Some(proc),
                |_| {},
                |line| said.push(line.to_owned()),
            );
            (result, said)
        };
        let clean = check(0, &fenced);
        assert!(clean.1.is_empty(), "{:?}", clean.1);
        let before = image(&root);
        // Only a unit the switch's fence holds writes it: said, not refused.
        let (result, said) = check(crate::private_stores::LIVE_READS, &fenced);
        assert_eq!(result, clean.0, "the same check, with nothing refused");
        assert_eq!(
            said,
            [
                "live writes in /var/lib/lampos-hermes on 3 reads; the switch seals it again after stopping writers"
            ]
        );
        // Settled on its last read: nothing said.
        let (result, said) = check(crate::private_stores::LIVE_READS - 1, &fenced);
        assert_eq!(result, clean.0);
        assert!(said.is_empty(), "{said:?}");
        // Written from a manager or a unit the fence does not hold: a
        // refusal that says what kind, never its name.
        for (proc, who) in [
            (&manager, "the user manager"),
            (&by_hand, "another service"),
        ] {
            let (result, said) = check(crate::private_stores::LIVE_READS, proc);
            let failure = result.unwrap_err();
            assert!(
                failure.contains(&format!(
                    "cannot seal private store (entry changed, Other) in /var/lib/lampos-hermes, written live by {who}, which the switch does not stop"
                )),
                "{failure}"
            );
            assert!(!failure.contains("by-hand") && !failure.contains("harnessd"));
            assert!(said.is_empty(), "{said:?}");
        }
        // A snapshot read with no host to look at refuses it as it is.
        crate::private_stores::WRITING.with(|w| {
            *w.borrow_mut() = vec![("var/lib/lampos-hermes", crate::private_stores::LIVE_READS)]
        });
        let failure = precheck_in(Some(&root), None, |_| {}, |_| {}).unwrap_err();
        assert!(
            failure
                .lines()
                .any(|l| l.ends_with("(entry changed, Other) in /var/lib/lampos-hermes")),
            "{failure}"
        );
        assert_eq!(before, image(&root));
    }

    #[test]
    fn incomplete_profile_does_not_hide_an_occupied_unit() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, state, _) = host::tests::profiled_stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        fs::write(root.join("etc/systemd/system/pai-body.service"), b"foreign").unwrap();
        fs::remove_file(root.join("etc/lampOS/ROBOT.md")).unwrap();
        // The same pass also names each occupied part marker, unreadable
        // to this updater's ordinary read.
        let parts = root.join("etc/pai/parts");
        fs::create_dir_all(&parts).unwrap();
        for part in ["body", "voice"] {
            let file = parts.join(part);
            fs::write(&file, b"private marker contents").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let before = image(&root);
        let failure = precheck(Some(&root), |_| {}).unwrap_err();
        // Half an old pair is no failure (the build's is used); the new
        // side's occupied names still are.
        assert!(!failure.contains("profile pair"), "{failure}");
        for part in ["body", "voice"] {
            let name = format!("occupied setting /etc/pai/parts/{part}");
            assert_eq!(failure.matches(&name).count(), 1, "{failure}");
        }
        assert!(!failure.contains("private marker contents"));
        assert_eq!(
            failure
                .matches("occupied migration destination /etc/systemd/system/pai-body.service")
                .count(),
            1,
            "{failure}"
        );
        assert_eq!(before, image(&root));
    }

    #[test]
    fn collects_independent_failures_without_repair_or_lock_creation() {
        let (tmp, _, _) = host::tests::profiled_stock();
        let root = tmp.path().canonicalize().unwrap();
        let records = root.join("var/lib/lampos-update");
        fs::write(records.join("state.json"), b"bad receipt").unwrap();
        fs::write(records.join("self.json"), b"pending").unwrap();
        fs::write(records.join("journal.json"), b"pending").unwrap();
        for file in [
            "etc/lampOS/ROBOT.md",
            "etc/systemd/system/lamp-voice.service",
            "etc/systemd/system/lamp-body.service",
        ] {
            fs::remove_file(root.join(file)).unwrap();
        }
        let before = image(&root);
        let failure = precheck(Some(&root), |_| {}).unwrap_err();
        for reason in [
            "invalid legacy product receipt",
            "updater handover pending",
            "ordinary update pending",
            "lamp-voice.service",
            "lamp-body.service",
        ] {
            assert!(failure.contains(reason), "{failure}");
        }
        // Half an old robot profile pair is no failure: the build's is used.
        assert!(!failure.contains("profile"), "{failure}");
        assert_eq!(before, image(&root));
        assert!(!failure.contains("bad receipt"));

        fs::remove_file(root.join("etc/lampOS/robot.toml")).unwrap();
        let before = image(&root);
        let mut plan = std::collections::BTreeSet::new();
        let failure = precheck(Some(&root), |name| {
            plan.insert(name.to_owned());
        })
        .unwrap_err();
        assert!(failure.contains("lamp-body.service"), "{failure}");
        assert!(!failure.contains("profile"));
        for name in [
            "/etc/pai/robot.toml",
            "/etc/pai/ROBOT.md",
            "/etc/systemd/system/pai.slice",
        ] {
            assert!(plan.contains(name));
        }
        assert_eq!(before, image(&root));
    }

    /// The real 21233 image's 51 product drop-ins (Builder 3's inventory of the
    /// stock disk and both bench controls, #9961 c7810845686). Each kind
    /// passes with its shipped bytes, and the pinned ones also once one byte
    /// changes: an old drop-in is the old OS's, parked as found (#9961).
    #[test]
    fn real_21233_product_dropins_pass_shipped_or_changed() {
        let dropins = || {
            let mut all: Vec<(String, Vec<u8>)> = crate::install::EXIT_NOTE_UNITS
                .iter()
                .map(|unit| {
                    (
                        format!("{}.d/exit-note.conf", unit.replacen("pai-", "lamp-", 1)),
                        fs::read("tests/fixtures/21233/exit-note.conf.fixture").unwrap(),
                    )
                })
                .collect();
            all.push((
                "lamp-skills-manage@.service.d/store.conf".into(),
                fs::read("tests/fixtures/21233/store.conf.fixture").unwrap(),
            ));
            all.push((
                "lamp-voice.service.d/lamp-fault-keep.conf".into(),
                fs::read("tests/fixtures/21233/lamp-fault-keep.conf.fixture").unwrap(),
            ));
            assert_eq!(all.len(), 51);
            all
        };
        for changed in [
            None,
            Some("lamp-voice.service.d/exit-note.conf"),
            Some("lamp-skills-manage@.service.d/store.conf"),
            Some("lamp-voice.service.d/lamp-fault-keep.conf"),
        ] {
            let (tmp, state, _) = host::tests::stock();
            let root = tmp.path().canonicalize().unwrap();
            fs::create_dir(root.join("run")).unwrap();
            Records::new(root.join("var/lib/lampos-update"))
                .save_state(&state)
                .unwrap();
            let units = root.join("etc/systemd/system");
            for (path, mut bytes) in dropins() {
                if changed == Some(path.as_str()) {
                    bytes.extend_from_slice(b"# local\n");
                }
                fs::create_dir_all(units.join(&path).parent().unwrap()).unwrap();
                fs::write(units.join(&path), bytes).unwrap();
            }
            let before = image(&root);
            let result = precheck(Some(&root), |_| {});
            assert_eq!(before, image(&root));
            // The image's own Voice drop-in is judged by the graph's
            // override check, which is not this module's (Builder 4's half).
            match (changed, result) {
                (Some(path @ "lamp-voice.service.d/lamp-fault-keep.conf"), Err(why)) => {
                    let dir = path.split_once('/').unwrap().0;
                    assert!(why.contains(dir), "{path}: {why}");
                }
                (_, Ok(())) => {}
                (changed, other) => panic!("changed={changed:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn migrate_check_reads_every_legacy_model_as_the_switch_does() {
        let (tmp, mut state, _build) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("run")).unwrap();
        state.installed = Some(crate::records::Build {
            sequence: 21233,
            commit: "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261".into(),
        });
        Records::new(root.join("var/lib/lampos-update"))
            .save_state(&state)
            .unwrap();
        precheck(Some(&root), |_| {}).unwrap();
        let path = "/opt/pai/memory/models/semantic/model.onnx";
        let model = crate::manifest::Model {
            path: path.into(),
            sha256: crate::manifest::sha256_hex(b"model"),
            bytes: 5,
            ..crate::install::models().unwrap().remove(0)
        };
        PREFLIGHT.with(|models| *models.borrow_mut() = vec![model]);
        let legacy = root.join("opt/lampOS/memory/models/semantic/model.onnx");
        let failure = precheck(Some(&root), |_| {}).unwrap_err();
        assert!(
            failure.contains("legacy model /opt/lampOS/memory/models/semantic/model.onnx"),
            "{failure}"
        );
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let store = root.join("opt/lampOS/models");
        fs::create_dir_all(&store).unwrap();
        let entry = store.join(crate::manifest::sha256_hex(b"model"));
        crate::records::write_whole(&entry, b"model", 0o644).unwrap();
        std::os::unix::fs::symlink(
            format!("../../../models/{}", crate::manifest::sha256_hex(b"model")),
            &legacy,
        )
        .unwrap();
        let result = precheck(Some(&root), |_| {});
        PREFLIGHT.with(|models| models.borrow_mut().clear());
        assert!(result.is_ok(), "{result:?}");
    }
}
