use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
fn lamp() -> (tempfile::TempDir, Paths) {
    let root = tempfile::tempdir().unwrap();
    let mut paths = Paths::under(root.path());
    // Model root ownership inside a test user's temporary filesystem.
    paths.owner = rustix::process::geteuid().as_raw();
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(BRIDGE), "unit").unwrap();
    (root, paths)
}
fn assert_unwired(p: &Paths) {
    for unit in READERS {
        let path = p.units.join(format!("{unit}.d/developer-kit.conf"));
        assert_eq!(
            fs::symlink_metadata(&path).unwrap_err().kind(),
            io::ErrorKind::NotFound,
            "{} must be absent, not dangling",
            path.display()
        );
    }
}
#[test]
fn developer_on_off_and_repeated_on_have_one_atomic_choice_and_one_tasks_restart() {
    let (_root, p) = lamp();
    assert!(!p.needs_reconcile());
    p.reconcile().unwrap();
    assert!(!p.enabled().unwrap());
    assert_unwired(&p);
    assert!(!p.needs_reconcile());
    let mut calls = vec![];
    p.change(true, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(fs::read_to_string(&p.flag).unwrap(), ON);
    assert_unwired(&p);
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.as_str() == "restart lamp-tasks.service")
            .count(),
        1
    );
    assert_eq!(calls.last().unwrap(), "restart lamp-bridge.service");
    calls.clear();
    p.change(true, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(calls, ["active lamp-bridge.service"]);
    let agent = p.units.join("lamp-control.service.d/agent.conf");
    fs::create_dir_all(agent.parent().unwrap()).unwrap();
    fs::write(&agent, "local agent").unwrap();
    p.change(false, &mut |args| {
        if args == ["daemon-reload"] {
            assert!(!p.flag.exists());
            assert_unwired(&p);
        }
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert!(!p.enabled().unwrap());
    assert_unwired(&p);
    assert!(!p.needs_reconcile());
    assert!(!agent.exists());
    assert!(calls.contains(&"restart lamp-control.service".into()));
    assert!(!calls.contains(&"stop lamp-control.service".into()));
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.as_str() == "restart lamp-tasks.service")
            .count(),
        1
    );
    calls.clear();
    p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(calls, ["stop lamp-bridge.service"]);
}
#[test]
fn developer_upgrade_uses_existing_connect_sdk_choice_and_removes_old_links() {
    for connect_on in [false, true] {
        let (_root, p) = lamp();
        let control = p.units.join("lamp-control.service.d/developer.conf");
        if connect_on {
            fs::create_dir_all(control.parent().unwrap()).unwrap();
            fs::write(&control, "[Service]\nEnvironment=LAMP_CONTROL=on\n").unwrap();
        }
        seed_old_links(&p);
        assert!(p.needs_reconcile());
        p.reconcile().unwrap();
        assert_unwired(&p);
        assert_eq!(p.flag.exists(), connect_on);
        assert_eq!(p.enabled().unwrap(), connect_on);
        assert_eq!(control.exists(), connect_on);
        assert!(!p.needs_reconcile());
        p.reconcile().unwrap();
        assert_unwired(&p);
    }
}
#[test]
fn developer_failed_enable_closes_every_reader_and_retry_clears_debt() {
    for fault in [
        "daemon-reload",
        "restart lamp-eyes.service",
        "restart lamp-tasks.service",
        "restart lamp-control.service",
        "restart lamp-bridge.service",
    ] {
        let (_root, p) = lamp();
        let mut calls = vec![];
        let result = p.change(true, &mut |args| {
            let call = args.join(" ");
            calls.push(call.clone());
            if call == fault {
                Err("injected".into())
            } else {
                Ok(true)
            }
        });
        assert!(result.is_err(), "{fault}");
        assert!(!p.flag.exists(), "{fault}");
        assert_unwired(&p);
        assert!(p.pending.exists(), "{fault}");
        assert!(calls.contains(&"stop lamp-bridge.service".into()));
        if fault == "restart lamp-tasks.service" {
            assert!(calls.contains(&"stop lamp-tasks.service".into()));
        }
        p.change(false, &mut |_| Ok(true)).unwrap();
        assert!(!p.pending.exists());
    }
}
#[test]
fn developer_foreign_dropin_is_not_replaced_and_never_reports_on() {
    let (_root, p) = lamp();
    let path = p.units.join("lamp-tasks.service.d/developer-kit.conf");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let foreign = "[Service]\nEnvironment=LAMP_TASKS_THINK=on\n";
    fs::write(&path, foreign).unwrap();
    let mut calls = vec![];
    assert!(
        p.change(true, &mut |args| {
            calls.push(args.join(" "));
            Ok(true)
        })
        .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), foreign);
    assert!(!p.flag.exists());
    assert!(calls.contains(&"stop lamp-tasks.service".into()));
    assert!(!calls.contains(&"restart lamp-tasks.service".into()));
    assert!(p.change(false, &mut |_| Ok(true)).is_err());
    assert!(p.pending.exists());
    fs::remove_file(path).unwrap();
    p.change(false, &mut |_| Ok(true)).unwrap();
}
#[test]
fn developer_unlink_failure_never_restarts_a_reader_with_the_door_open() {
    let (_root, p) = lamp();
    fs::create_dir_all(&p.flag).unwrap();
    let mut calls = vec![];
    assert!(
        p.change(false, &mut |a| {
            calls.push(a.join(" "));
            Ok(true)
        })
        .is_err()
    );
    assert!(!calls.contains(&"restart lamp-control.service".into()));
    for unit in RESTART {
        assert!(calls.contains(&format!("stop {unit}")));
    }
    assert!(p.pending.exists());
}
#[test]
fn developer_product_unit_uses_validated_connect_sdk_setting_and_no_provider_key() {
    let bridge = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/product/lamp-bridge.service"
    ));
    assert!(bridge.contains(&format!("ConditionPathExists={FLAG}")));
    assert!(bridge.lines().any(|line| line == "User=lampos"));
    // The skills manage helper admits Bridge only in this product slice.
    assert_eq!(
        bridge
            .lines()
            .filter(|line| line.starts_with("Slice="))
            .collect::<Vec<_>>(),
        ["Slice=lampos-parts.slice"]
    );
    assert!(bridge.contains("ExecCondition=/opt/lampOS/setup/current/lamp-setup kit check"));
    assert!(!bridge.contains("ConditionPathExists=/etc/lampOS/kit/on"));
    assert!(!bridge.contains("Environment=LAMP_BRIDGE="));
    assert!(!bridge.contains("LoadCredential="));
    assert!(bridge.contains("StateDirectory=lampos-bridge\n"));
    assert!(bridge.contains("StateDirectoryMode=0700\n"));
    assert!(bridge.contains("Environment=LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps\n"));
    assert!(crate::install::RESET_PLAN.contains("\"/var/lib/lampos-bridge\""));
    assert!(crate::install::RESET_PLAN.contains("\"/etc/lampOS/kit\""));
}

#[test]
fn developer_already_off_failed_stray_bridge_stop_keeps_retry_debt() {
    let (_root, p) = lamp();
    assert!(!p.flag.exists() && !p.pending.exists());
    let mut calls = vec![];
    let result = p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Err("stop failed".into())
    });
    assert!(result.is_err());
    assert_eq!(calls, ["stop lamp-bridge.service"]);
    assert!(!p.flag.exists());
    assert!(p.pending.exists());
    p.change(false, &mut |_| Ok(true)).unwrap();
    assert!(!p.pending.exists());
    assert!(!p.flag.exists());
}

#[test]
fn developer_retry_restores_only_readers_the_transition_stopped() {
    use std::collections::BTreeMap;
    for retry_on in [false, true] {
        let (_root, p) = lamp();
        let mut active = BTreeMap::from([
            ("lamp-eyes.service".to_owned(), false),
            ("lamp-tasks.service".to_owned(), true),
            ("lamp-control.service".to_owned(), true),
            (BRIDGE.to_owned(), false),
        ]);
        let mut apply = |on, fail_tasks: bool| {
            p.change(on, &mut |args| match args {
                ["active", unit] => Ok(active[*unit]),
                ["stop", unit] => {
                    active.insert((*unit).into(), false);
                    Ok(true)
                }
                ["restart" | "try-restart", unit] => {
                    if *unit == "lamp-tasks.service" && fail_tasks {
                        active.insert((*unit).into(), false);
                        return Err("failed restart left the reader stopped".into());
                    }
                    if args[0] == "restart" || active[*unit] {
                        active.insert((*unit).into(), true);
                    }
                    Ok(true)
                }
                ["daemon-reload"] => Ok(true),
                _ => panic!("unexpected {args:?}"),
            })
        };
        apply(true, false).unwrap();
        assert!(apply(false, true).is_err());
        assert!(p.pending.exists());
        assert!(!p.enabled().unwrap());
        apply(retry_on, false).unwrap();
        assert!(!p.pending.exists());
        assert!(active["lamp-tasks.service"], "retry On={retry_on}");
        assert!(
            !active["lamp-eyes.service"],
            "unrelated inactive reader revived"
        );
        assert_eq!(active[BRIDGE], retry_on);
        assert_eq!(p.enabled().unwrap(), retry_on);
    }
}

#[test]
fn developer_process_cut_during_already_off_stop_keeps_debt() {
    const CHILD_ROOT: &str = "LAMP_TEST_DEVELOPER_CUT_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let mut p = Paths::under(Path::new(&root));
        p.owner = rustix::process::geteuid().as_raw();
        let _ = p.change(false, &mut |args| {
            assert_eq!(args, ["stop", BRIDGE]);
            std::process::exit(99);
        });
        panic!("stop callback was not entered");
    }
    let (root, p) = lamp();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "developer::tests::developer_process_cut_during_already_off_stop_keeps_debt",
        ])
        .env(CHILD_ROOT, root.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(99));
    assert!(p.pending.exists());
    p.change(false, &mut |args| Ok(args[0] != "active"))
        .unwrap();
    assert!(!p.pending.exists());
}

#[test]
fn developer_state_query_failure_makes_no_service_or_owner_change() {
    let (_root, p) = lamp();
    let result = p.change(true, &mut |args| {
        assert_eq!(args[0], "active");
        Err("state unavailable".into())
    });
    assert!(result.is_err());
    assert!(!p.flag.exists());
    assert!(!p.pending.exists());
}

#[test]
fn developer_already_off_cleans_old_dangling_wiring_before_reload() {
    let (_root, p) = lamp();
    // The previous installer left all three links with no owner choice/debt.
    seed_old_links(&p);
    assert!(!p.enabled().unwrap());
    assert!(!p.pending.exists());
    let mut calls = vec![];
    p.change(false, &mut |args| {
        if args == ["daemon-reload"] {
            assert_unwired(&p);
            assert!(p.pending.exists());
        }
        calls.push(args.join(" "));
        Ok(false)
    })
    .unwrap();
    assert_unwired(&p);
    assert!(!p.flag.exists());
    assert!(!p.pending.exists());
    assert!(calls.contains(&"daemon-reload".into()));
    assert!(calls.contains(&"try-restart lamp-eyes.service".into()));
    assert!(calls.contains(&"try-restart lamp-tasks.service".into()));
}

#[test]
fn developer_setting_commit_cuts_recover_connect_sdk_and_kit_closed() {
    for committed in [false, true] {
        let (_root, p) = lamp();
        p.keep_debt(&Debt {
            restore: vec!["lamp-tasks.service".into()],
        })
        .unwrap();
        if committed {
            p.write(&p.flag, ON.as_bytes()).unwrap();
        }
        let mut calls = vec![];
        p.change(false, &mut |args| {
            if args == ["daemon-reload"] {
                assert!(!p.enabled().unwrap());
                assert_unwired(&p);
            }
            calls.push(args.join(" "));
            Ok(false)
        })
        .unwrap();
        assert_unwired(&p);
        assert!(!p.flag.exists());
        assert!(!p.pending.exists());
        assert!(!p.flag.exists());
        assert!(calls.contains(&"restart lamp-tasks.service".into()));
        assert!(calls.contains(&"try-restart lamp-eyes.service".into()));
        assert!(calls.contains(&"restart lamp-control.service".into()));
    }
}

#[test]
fn developer_off_preserves_foreign_wiring_and_cleans_every_owned_link() {
    for kind in ["file", "directory", "symlink"] {
        let (_root, p) = lamp();
        seed_old_links(&p);
        let path = p.units.join(format!("{BRIDGE}.d/developer-kit.conf"));
        fs::remove_file(&path).unwrap();
        match kind {
            "file" => fs::write(&path, "foreign").unwrap(),
            "directory" => fs::create_dir(&path).unwrap(),
            "symlink" => symlink("foreign.conf", &path).unwrap(),
            _ => unreachable!(),
        }
        assert!(p.needs_reconcile());
        assert!(p.reconcile().is_err());
        // Even a conflict at the first reader must not strand later links.
        for unit in &READERS[1..] {
            assert!(p.reader_absent(unit));
        }
        assert!(p.change(false, &mut |_| Ok(false)).is_err());
        assert!(p.pending.exists());
        assert!(!p.flag.exists());
        match kind {
            "file" => assert_eq!(fs::read_to_string(&path).unwrap(), "foreign"),
            "directory" => assert!(path.is_dir()),
            "symlink" => assert_eq!(fs::read_link(&path).unwrap(), Path::new("foreign.conf")),
            _ => unreachable!(),
        }
        if kind == "directory" {
            fs::remove_dir(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        p.change(false, &mut |_| Ok(false)).unwrap();
        assert_unwired(&p);
        assert!(!p.pending.exists());
    }
}

fn seed_old_links(p: &Paths) {
    for unit in READERS {
        let path = p.old_link(unit);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(OLD_TARGET, path).unwrap();
    }
}

#[test]
fn developer_flag_validation_fails_closed_for_owner_mode_type_content_and_folder() {
    let (_root, p) = lamp();
    assert_eq!(Paths::under(Path::new("/")).owner, 0);
    assert!(!p.enabled().unwrap());
    p.write(&p.flag, ON.as_bytes()).unwrap();
    assert!(p.enabled().unwrap());
    assert_eq!(fs::metadata(&p.flag).unwrap().mode() & 0o7777, 0o644);
    let mut foreign_owner = p.clone();
    foreign_owner.owner = p.owner + 1;
    assert!(foreign_owner.enabled().is_err());
    for mode in [0o600, 0o666, 0o664, 0o4644] {
        fs::set_permissions(&p.flag, fs::Permissions::from_mode(mode)).unwrap();
        assert!(p.enabled().is_err(), "{mode:o}");
    }
    fs::set_permissions(&p.flag, fs::Permissions::from_mode(0o644)).unwrap();
    for bytes in ["", "off\n", "on\nextra", "on"] {
        fs::write(&p.flag, bytes).unwrap();
        assert!(p.enabled().is_err());
    }
    fs::write(&p.flag, ON).unwrap();
    fs::set_permissions(p.flag.parent().unwrap(), fs::Permissions::from_mode(0o777)).unwrap();
    assert!(p.enabled().is_err());
    fs::set_permissions(p.flag.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
    let target = p.flag.with_file_name("other");
    fs::rename(&p.flag, &target).unwrap();
    symlink(&target, &p.flag).unwrap();
    assert!(p.enabled().is_err());
    fs::remove_file(&p.flag).unwrap();
    fs::create_dir(&p.flag).unwrap();
    assert!(p.enabled().is_err());
}

#[test]
fn developer_non_directory_dropin_parent_is_preserved_without_kit_reconcile_debt() {
    for unit in READERS {
        let (_root, paths) = lamp();
        let foreign = paths.units.join(format!("{unit}.d"));
        fs::write(&foreign, "unrelated local file").unwrap();
        assert!(!paths.needs_reconcile());
        paths.reconcile().unwrap();
        assert_eq!(fs::read_to_string(foreign).unwrap(), "unrelated local file");
        assert!(!paths.enabled().unwrap());
    }
}

#[test]
fn connect_sdk_already_on_but_bridge_stopped_is_reconciled_by_an_on_request() {
    let (_root, paths) = lamp();
    paths.write(&paths.flag, ON.as_bytes()).unwrap();
    let mut calls = Vec::new();
    paths
        .change(true, &mut |args| {
            calls.push(args.join(" "));
            Ok(args != ["active", BRIDGE])
        })
        .unwrap();
    assert_eq!(calls.first().unwrap(), "active lamp-bridge.service");
    assert_eq!(calls.last().unwrap(), "restart lamp-bridge.service");
    assert!(paths.enabled().unwrap());
    assert!(!paths.pending.exists());
}

#[test]
fn developer_update_closure_attempts_every_stop_and_preserves_recovery_debt() {
    let (_root, p) = lamp();
    p.write(&p.flag, ON.as_bytes()).unwrap();
    p.write(&p.flag.with_file_name("agent.conf"), b"old agent setting")
        .unwrap();
    p.write(&p.pending, b"unreadable recovery record").unwrap();
    let mut stopped = Vec::new();
    let error = p
        .close_for_update(&mut |unit| {
            stopped.push(unit.to_owned());
            if unit == BRIDGE {
                Err("bridge stop failed".into())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
    assert_eq!(error, "bridge stop failed");
    assert_eq!(
        stopped,
        [BRIDGE, "lamp-eyes.service", "lamp-tasks.service", CONTROL]
    );
    assert!(!p.flag.exists());
    assert!(!p.flag.with_file_name("agent.conf").exists());
    assert_eq!(fs::read(&p.pending).unwrap(), b"unreadable recovery record");
}
