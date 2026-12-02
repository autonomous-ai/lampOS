use super::*;
fn lamp() -> (tempfile::TempDir, Paths) {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::under(root.path());
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(BRIDGE), "unit").unwrap();
    (root, paths)
}
#[test]
fn developer_on_off_and_repeated_on_have_one_atomic_choice_and_one_tasks_restart() {
    let (_root, p) = lamp();
    p.reconcile().unwrap();
    assert!(!p.enabled().unwrap());
    let mut calls = vec![];
    p.change(true, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(fs::read_to_string(&p.control).unwrap(), ON);
    for unit in READERS {
        assert_eq!(
            fs::read_to_string(p.units.join(format!("{unit}.d/developer-kit.conf"))).unwrap(),
            ON
        );
    }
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
    assert!(calls.is_empty());
    fs::write(p.control.with_file_name("agent.conf"), "local agent").unwrap();
    p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert!(!p.enabled().unwrap());
    assert!(!p.control.with_file_name("agent.conf").exists());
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
fn developer_upgrade_follows_existing_on_and_off_and_does_not_recreate_off() {
    let (_root, p) = lamp();
    p.write(&p.control, LEGACY.as_bytes()).unwrap();
    p.reconcile().unwrap();
    assert_eq!(fs::read(&p.control).unwrap(), ON.as_bytes());
    p.remove(&p.control).unwrap();
    p.reconcile().unwrap();
    assert!(!p.control.exists());
    // A reboot/reset reads dangling links as absent, not three stale yeses.
    for unit in READERS {
        assert!(
            !p.units
                .join(format!("{unit}.d/developer-kit.conf"))
                .exists()
        );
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
        assert!(!p.control.exists(), "{fault}");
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
    assert!(!p.control.exists());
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
    fs::create_dir_all(&p.control).unwrap();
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
fn developer_product_unit_has_exact_launch_gate_and_no_provider_key() {
    let bridge = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/product/lamp-bridge.service"
    ));
    assert!(bridge.contains("ExecCondition=/usr/bin/test ${LAMP_BRIDGE} = on"));
    assert!(
        bridge.contains(
            "ConditionPathExists=/etc/systemd/system/lamp-control.service.d/developer.conf"
        )
    );
    assert!(!bridge.contains("Environment=LAMP_BRIDGE=on"));
    assert!(!bridge.contains("LoadCredential="));
    assert!(bridge.contains("StateDirectory=lampos-bridge\n"));
    assert!(bridge.contains("StateDirectoryMode=0700\n"));
    assert!(bridge.contains("Environment=LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps\n"));
    assert!(crate::install::RESET_PLAN.contains("\"/var/lib/lampos-bridge\""));
    assert!(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/product/lamp-eyes.service"
        ))
        .contains("Environment=LAMP_EYES_CAMERA_IMAGE=off")
    );
}

#[test]
fn developer_already_off_failed_stray_bridge_stop_keeps_retry_debt() {
    let (_root, p) = lamp();
    assert!(!p.control.exists() && !p.pending.exists());
    let mut calls = vec![];
    let result = p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Err("stop failed".into())
    });
    assert!(result.is_err());
    assert_eq!(calls, ["stop lamp-bridge.service"]);
    assert!(!p.control.exists());
    assert!(p.pending.exists());
    p.change(false, &mut |_| Ok(true)).unwrap();
    assert!(!p.pending.exists());
    assert!(!p.control.exists());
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
        let p = Paths::under(Path::new(&root));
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
    assert!(!p.control.exists());
    assert!(!p.pending.exists());
}
