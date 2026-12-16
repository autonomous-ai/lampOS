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
fn assert_off(p: &Paths) {
    assert_eq!(fs::read_to_string(&p.flag).unwrap(), OFF);
    assert!(!p.enabled().unwrap());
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
fn developer_untouched_product_defaults_on_and_off_survives_a_new_reader() {
    let (root, p) = lamp();
    assert!(p.installed());
    assert!(!p.flag.parent().unwrap().exists());
    assert!(p.enabled().unwrap());
    let mut units = Units::running();
    p.change(true, &mut |args| units.run(args)).unwrap();
    assert_eq!(units.calls, ["active pai-bridge.service"]);
    assert!(!p.flag.exists());

    p.change(false, &mut |args| units.run(args)).unwrap();
    assert!(!units.active[BRIDGE]);
    units.kept("owner disabled the kit");
    let reopened = Paths::under(root.path());
    assert_off(&reopened);
    reopened.change(true, &mut |args| units.run(args)).unwrap();
    assert!(units.active[BRIDGE]);
    assert!(p.enabled().unwrap());
    assert_eq!(fs::read_to_string(&p.flag).unwrap(), ON);
}

#[test]
fn developer_on_off_and_repeated_on_have_one_atomic_choice_and_one_tasks_restart() {
    let (_root, p) = lamp();
    p.write(&p.flag, OFF.as_bytes()).unwrap();
    assert!(!p.needs_reconcile());
    p.reconcile().unwrap();
    assert_off(&p);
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
            .filter(|c| c.as_str() == "restart pai-tasks.service")
            .count(),
        1
    );
    assert_eq!(calls.last().unwrap(), "restart pai-bridge.service");
    calls.clear();
    p.change(true, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(calls, ["active pai-bridge.service"]);
    let agent = p.units.join("pai-control.service.d/agent.conf");
    fs::create_dir_all(agent.parent().unwrap()).unwrap();
    fs::write(&agent, "local agent").unwrap();
    p.change(false, &mut |args| {
        if args == ["daemon-reload"] {
            assert_off(&p);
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
    assert!(calls.contains(&"restart pai-control.service".into()));
    assert!(!calls.contains(&"stop pai-control.service".into()));
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.as_str() == "restart pai-tasks.service")
            .count(),
        1
    );
    calls.clear();
    p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Ok(true)
    })
    .unwrap();
    assert_eq!(calls, ["stop pai-bridge.service"]);
}
#[test]
fn developer_upgrade_uses_existing_connect_sdk_choice_and_removes_old_links() {
    for choice in [None, Some(ON), Some(OFF)] {
        let (_root, p) = lamp();
        assert_eq!(p.flag, p.units.join("pai-control.service.d/developer.conf"));
        if let Some(contents) = choice {
            p.write(&p.flag, contents.as_bytes()).unwrap();
        }
        seed_old_links(&p);
        assert!(p.needs_reconcile());
        p.reconcile().unwrap();
        assert_unwired(&p);
        assert_eq!(p.enabled().unwrap(), choice != Some(OFF));
        if let Some(contents) = choice {
            assert_eq!(fs::read_to_string(&p.flag).unwrap(), contents);
        } else {
            assert!(!p.flag.exists());
        }
        assert!(!p.needs_reconcile());
        p.reconcile().unwrap();
        assert_unwired(&p);
    }
}
#[test]
fn developer_failed_enable_closes_every_reader_and_retry_clears_debt() {
    for fault in [
        "daemon-reload",
        "restart pai-eyes.service",
        "restart pai-tasks.service",
        "restart pai-control.service",
        "restart pai-bridge.service",
    ] {
        let (_root, p) = lamp();
        p.write(&p.flag, OFF.as_bytes()).unwrap();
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
        assert_off(&p);
        assert_unwired(&p);
        assert!(p.pending.exists(), "{fault}");
        assert!(calls.contains(&"stop pai-bridge.service".into()));
        if fault == "restart pai-tasks.service" {
            assert!(calls.contains(&"stop pai-tasks.service".into()));
        }
        p.change(false, &mut |_| Ok(true)).unwrap();
        assert!(!p.pending.exists());
    }
}
#[test]
fn developer_foreign_dropin_is_not_replaced_and_never_reports_on() {
    let (_root, p) = lamp();
    let path = p.units.join("pai-tasks.service.d/developer-kit.conf");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let foreign = "[Service]\nEnvironment=PAI_TASKS_THINK=on\n";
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
    assert_off(&p);
    assert!(calls.contains(&"stop pai-tasks.service".into()));
    assert!(!calls.contains(&"restart pai-tasks.service".into()));
    assert!(p.change(false, &mut |_| Ok(true)).is_err());
    assert!(p.pending.exists());
    fs::remove_file(path).unwrap();
    p.change(false, &mut |_| Ok(true)).unwrap();
}
#[test]
fn developer_write_failure_never_restarts_a_reader_with_the_door_open() {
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
    assert!(!calls.contains(&"restart pai-control.service".into()));
    for unit in RESTART {
        assert!(calls.contains(&format!("stop {unit}")));
    }
    assert!(p.pending.exists());
}
#[test]
fn developer_product_unit_uses_validated_connect_sdk_setting_and_no_provider_key() {
    let bridge = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/product/pai-bridge.service"
    ));
    assert_eq!(
        bridge
            .lines()
            .filter_map(|line| line.strip_prefix("ConditionPathExists="))
            .collect::<Vec<_>>(),
        ["/var/lib/pai-setup/done"]
    );
    assert!(bridge.lines().any(|line| line == "WantedBy=pai.target"));
    assert!(bridge.lines().any(|line| line == "User=pai"));
    // The skills manage helper admits Bridge only in this product slice.
    assert_eq!(
        bridge
            .lines()
            .filter(|line| line.starts_with("Slice="))
            .collect::<Vec<_>>(),
        ["Slice=pai-parts.slice"]
    );
    assert!(bridge.contains("ExecCondition=/opt/pai/setup/current/pai-setup kit check"));
    assert!(!bridge.contains("ConditionPathExists=/etc/pai/kit/on"));
    assert!(!bridge.contains("Environment=PAI_BRIDGE="));
    assert!(!bridge.contains("LoadCredential="));
    assert!(bridge.contains("StateDirectory=pai-bridge\n"));
    assert!(bridge.contains("StateDirectoryMode=0700\n"));
    assert!(bridge.contains("Environment=PAI_BRIDGE_APPS=/var/lib/pai-bridge/apps\n"));
    assert!(crate::install::RESET_PLAN.contains("\"/var/lib/pai-bridge\""));
    assert!(crate::install::RESET_PLAN.contains("\"/etc/pai/kit\""));
}

/// The `[Service]` lines of each product unit (`deploy/product/*.service`),
/// by file name, comments and blank lines left out.
fn product_services() -> Vec<(String, Vec<String>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut units = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_none_or(|extension| extension != "service")
        {
            continue;
        }
        let mut inside = false;
        let mut lines = Vec::new();
        for line in fs::read_to_string(&path).unwrap().lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[Service]";
            } else if inside && !line.is_empty() && !line.starts_with('#') {
                lines.push(line.to_owned());
            }
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        units.push((name, lines));
    }
    units.sort();
    units
}

/// Every value `key=` sets in `lines`, each list split into its words.
fn values<'a>(lines: &'a [String], key: &str) -> Vec<&'a str> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .flat_map(str::split_whitespace)
        .collect()
}

/// A unit's path as systemd takes it: no `-` or `+` before it, and the
/// specifiers the product's units use for folders filled in.
fn system_path(path: &str) -> String {
    path.trim_start_matches(['-', '+'])
        .replace("%S", "/var/lib")
        .replace("%t", "/run")
        .replace("%E", "/etc")
        .trim_end_matches('/')
        .to_owned()
}

/// What the bridge runs, a program anyone on the lamp's network deploys
/// included, runs as `lampos`, as pai-cloud, pai-control, pai-tasks and
/// other parts do (#9418). So nothing another part keeps is in its view:
/// every other product unit's `StateDirectory=`, `ConfigurationDirectory=`,
/// private `RuntimeDirectory=` (no access for others), credentials (the
/// files `LoadCredential=` reads and systemd's folder for them),
/// `ReadWritePaths=` and `EnvironmentFile=`, the folders the tmpfiles make
/// private, all the factory reset wipes and the agents' homes and keys are
/// each under one of the bridge's `InaccessiblePaths=-…`, but what the
/// bridge itself uses (`kept`) and the system's own folders (`whole`). Read
/// from every unit file, so a new part's state is held to it too.
#[test]
fn the_bridge_reaches_no_other_parts_state_config_or_credentials() {
    // What the bridge itself uses, and all under it, with why.
    let kept = [
        (
            "/run/pai-bus",
            "the bus: every topic it serves, every publish",
        ),
        (
            crate::UPDATE_BUS_ROOT,
            "the same bus through its backing directory",
        ),
        (
            "/run/pai-tasks",
            "pai-tasks' sockets: tasks/call, think/fast and think/slow",
        ),
        ("/run/pai-actions", "actions/call and actions/tools"),
        ("/run/pai-skills", "skills/call and skills/tools"),
        (
            "/run/pai-skills-manage",
            "skills/push, list and remove: root's skills helper takes the kit's three requests alone, while the kit is on",
        ),
        ("/run/pai-say", "voice/say"),
        ("/run/pai-schedule", "schedule/call"),
        ("/run/pai-body", "body/mood and body/gaze"),
        ("/run/pai-eyes", "eyes/who"),
        (
            "/run/pai-eyes-image",
            "camera/jpeg: the eyes' newest camera/image frame, read while a client subscribes, the kit is on, the lamp is not private and the ring shows its mark (#10152, c7719145864 ruling 2)",
        ),
        (
            "/etc/systemd/system",
            "the units, any user's to read: its condition reads the Connect SDK setting there",
        ),
        (
            "/var/lib/pai/skills",
            "the lamp's skills, read only: a skill pushed from the kit is checked against them",
        ),
        (
            "/var/lib/pai/skills-dev",
            "the skills pushed before, read only, for the same check",
        ),
        (
            "/opt/pai",
            "the lamp's programs, root's and read only: the bridge's own and pai-setup's",
        ),
        ("/usr/local/libexec", "programs, root's and read only"),
        (
            "/run/resolvconf",
            "the resolver's settings, for a deployed program to look up a name",
        ),
    ];
    // Folders other parts may write that hold the whole system, not one
    // part's state: only each itself; anything a unit names under one is held.
    let whole = ["/etc", "/run", "/tmp", "/var/lib/pai"];

    let units = product_services();
    let bridge = &units.iter().find(|(name, _)| name == BRIDGE).unwrap().1;
    let hidden: Vec<String> = values(bridge, "InaccessiblePaths")
        .into_iter()
        .map(|path| {
            assert!(
                path.starts_with('-'),
                "InaccessiblePaths={path}: write -{path}, so a lamp without it still starts the bridge"
            );
            system_path(path)
        })
        .collect();
    let own: Vec<String> = values(bridge, "StateDirectory")
        .into_iter()
        .map(|folder| format!("/var/lib/{folder}"))
        .collect();

    let mut private: Vec<(String, String)> = vec![
        ("/var/lib/lampos-memory".into(), "retained memory".into()),
        (
            "/var/lib/lampos-eyes".into(),
            "retained face gallery".into(),
        ),
    ];
    for (name, lines) in &units {
        if name == BRIDGE {
            continue;
        }
        let dynamic = lines.iter().any(|line| line == "DynamicUser=yes");
        for folder in values(lines, "StateDirectory") {
            let root = if dynamic {
                "/var/lib/private"
            } else {
                "/var/lib"
            };
            private.push((format!("{root}/{folder}"), format!("{name}'s state")));
        }
        for folder in values(lines, "ConfigurationDirectory") {
            private.push((format!("/etc/{folder}"), format!("{name}'s settings")));
        }
        let mode = values(lines, "RuntimeDirectoryMode")
            .last()
            .map_or(0o755, |mode| u32::from_str_radix(mode, 8).unwrap());
        if mode & 0o007 == 0 {
            for folder in values(lines, "RuntimeDirectory") {
                private.push((format!("/run/{folder}"), format!("{name}'s {mode:04o}")));
            }
        }
        let mut credentials = false;
        for key in ["LoadCredential", "LoadCredentialEncrypted"] {
            for value in values(lines, key) {
                credentials = true;
                // `ID:PATH`; a PATH that is not absolute names a credential, not a file.
                if let Some((_, path)) = value.split_once(':')
                    && path.starts_with('/')
                {
                    private.push((path.to_owned(), format!("{name}'s {key}=")));
                }
            }
        }
        for key in [
            "SetCredential",
            "SetCredentialEncrypted",
            "ImportCredential",
        ] {
            credentials |= !values(lines, key).is_empty();
        }
        if credentials {
            let folder = format!("/run/credentials/{name}");
            private.push((folder, format!("{name}'s credentials")));
        }
        for key in ["ReadWritePaths", "EnvironmentFile"] {
            for value in values(lines, key) {
                private.push((system_path(value), format!("{name}'s {key}=")));
            }
        }
    }
    let tmpfiles = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product/pai.conf");
    let tmpfiles = fs::read_to_string(tmpfiles).unwrap();
    // The bridge needs both names only while pai-bus links to the updater's bus.
    let bus_link = format!("L /run/pai-bus - - - - {}", crate::UPDATE_BUS_ROOT);
    assert!(
        tmpfiles
            .lines()
            .any(|line| line.split_whitespace().eq(bus_link.split_whitespace())),
        "check the bridge's bus access when the pai-bus link changes"
    );
    for line in tmpfiles.lines() {
        if let ["d", path, mode, ..] = line.split_whitespace().collect::<Vec<_>>()[..]
            && u32::from_str_radix(mode, 8).is_ok_and(|mode| mode & 0o007 == 0)
        {
            private.push((path.to_owned(), format!("pai.conf's {mode}")));
        }
    }
    // Each socket unit's door (root's helpers: restart, Wi-Fi, own keys,
    // settings, apps, skills; the camera's): none is the kit's to call.
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_none_or(|extension| extension != "socket")
        {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for line in fs::read_to_string(&path).unwrap().lines() {
            for key in [
                "ListenStream=",
                "ListenDatagram=",
                "ListenSequentialPacket=",
            ] {
                if let Some(door) = line.strip_prefix(key).filter(|door| door.starts_with('/')) {
                    private.push((door.to_owned(), format!("{name}'s door")));
                }
            }
        }
    }
    let plan: serde_json::Value = serde_json::from_str(crate::install::RESET_PLAN).unwrap();
    for path in plan["wipe"].as_array().unwrap() {
        private.push((path.as_str().unwrap().to_owned(), "the reset's".into()));
    }
    for path in [
        crate::openclaw_install::PLACE,
        crate::hermes_install::PLACE,
        crate::hermes_gateway::KEY_DIR,
        crate::agent_ns::wrapper::HOMES,
    ] {
        private.push((path.to_owned(), "an agent's home or key".into()));
    }

    let under =
        |path: &str, folder: &str| path == folder || path.starts_with(&format!("{folder}/"));
    let open: Vec<String> = private
        .iter()
        .filter(|(path, _)| {
            !own.iter().any(|own| under(path, own))
                && !whole.contains(&path.as_str())
                && !kept.iter().any(|(kept, _)| under(path, kept))
                && !hidden.iter().any(|hidden| under(path, hidden))
        })
        .map(|(path, why)| format!("{path} ({why})"))
        .collect();
    assert!(
        open.is_empty(),
        "{BRIDGE} can reach another part's state: add InaccessiblePaths=-PATH for each\n{}",
        open.join("\n")
    );
    for (path, why) in kept {
        assert!(
            !hidden
                .iter()
                .any(|hidden| under(path, hidden) || under(hidden, path)),
            "{path} is hidden from the bridge, which uses it: {why}"
        );
    }
    // Read, not given: a walk that found nothing would pass on nothing.
    for known in [
        "/var/lib/pai-cloud",
        "/var/lib/pai-control",
        "/var/lib/pai-tasks",
        "/run/credentials/pai-cloud.service",
        "/etc/pai/setup/backend.json",
        "/run/pai-photos",
        "/run/pai-keeper-restart/restart.sock",
        "/run/pai-setup-wifi/wifi.sock",
        "/run/pai-setup-keys/keys.sock",
        "/run/pai-setup-change/change.sock",
        "/run/pai-apps-manage/manage.sock",
        "/run/pai-skills-manage/manage.sock",
    ] {
        assert!(private.iter().any(|(path, _)| path == known), "{known}");
    }
    assert!(private.len() > 100, "{}", private.len());
}

/// What the bridge runs is held to limits, the bridge with it (#9418): 1 GiB
/// of memory, 512 tasks and two cores together. OOMPolicy=continue keeps
/// survivors running. Unix and IP sockets only, and the kernel's modules, control
/// groups, clock and realtime out of reach. Each deployed program runs in
/// namespaces of its own (`--app-namespaces`). Not set: a system-call
/// filter (one could break what a developer's Python does), and
/// `ProtectKernelTunables=`, as in the agents' units whose programs the lamp
/// starts the same way (on some kernels its mounts over `/proc` keep a user
/// namespace from mounting a `/proc` of its own).
#[test]
fn the_bridge_and_what_it_runs_are_held_to_limits() {
    let units = product_services();
    let bridge = &units.iter().find(|(name, _)| name == BRIDGE).unwrap().1;
    for set in [
        "ExecStart=/opt/pai/bridge/current/pai-bridge --app-namespaces",
        "MemoryMax=1G",
        "OOMPolicy=continue",
        "TasksMax=512",
        "CPUQuota=200%",
        "RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6",
        "ProtectKernelModules=yes",
        "ProtectControlGroups=yes",
        "LockPersonality=yes",
        "RestrictRealtime=yes",
        "ProtectClock=yes",
        "NoNewPrivileges=yes",
        "ProtectSystem=strict",
        "ProtectHome=yes",
        "PrivateTmp=yes",
    ] {
        let key = &set[..=set.find('=').unwrap()];
        let found: Vec<&str> = bridge
            .iter()
            .map(String::as_str)
            .filter(|line| line.starts_with(key))
            .collect();
        assert_eq!(found, [set], "{key} once");
    }
    // RestrictSUIDSGID= would refuse the set-group-ID bit pai-bus gives each
    // topic folder it makes, so no client's new topic could be made.
    for unset in [
        "SystemCallFilter=",
        "RestrictSUIDSGID=",
        "ProtectKernelTunables=",
        "ProtectKernelLogs=",
        "ProtectProc=",
        "RestrictNamespaces=",
    ] {
        assert!(
            !bridge.iter().any(|line| line.starts_with(unset)),
            "{unset}"
        );
    }
}

#[test]
fn developer_already_off_failed_stray_bridge_stop_keeps_retry_debt() {
    let (_root, p) = lamp();
    p.write(&p.flag, OFF.as_bytes()).unwrap();
    assert!(!p.pending.exists());
    let mut calls = vec![];
    let result = p.change(false, &mut |args| {
        calls.push(args.join(" "));
        Err("stop failed".into())
    });
    assert!(result.is_err());
    assert_eq!(calls, ["stop pai-bridge.service"]);
    assert_off(&p);
    assert!(p.pending.exists());
    p.change(false, &mut |_| Ok(true)).unwrap();
    assert!(!p.pending.exists());
    assert_off(&p);
}

#[test]
fn developer_retry_restores_only_readers_the_transition_stopped() {
    use std::collections::BTreeMap;
    for retry_on in [false, true] {
        let (_root, p) = lamp();
        let mut active = BTreeMap::from([
            ("pai-eyes.service".to_owned(), false),
            ("pai-tasks.service".to_owned(), true),
            ("pai-control.service".to_owned(), true),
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
                    if *unit == "pai-tasks.service" && fail_tasks {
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
        assert!(active["pai-tasks.service"], "retry On={retry_on}");
        assert!(
            !active["pai-eyes.service"],
            "unrelated inactive reader revived"
        );
        assert_eq!(active[BRIDGE], retry_on);
        assert_eq!(p.enabled().unwrap(), retry_on);
    }
}

#[test]
fn developer_process_cut_during_already_off_stop_keeps_debt() {
    const CHILD_ROOT: &str = "PAI_TEST_DEVELOPER_CUT_ROOT";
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
    p.write(&p.flag, OFF.as_bytes()).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "developer::tests::developer_process_cut_during_already_off_stop_keeps_debt",
        ])
        .env(CHILD_ROOT, root.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(99));
    assert_off(&p);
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
fn developer_default_on_cleans_old_dangling_wiring_before_reload_on_disable() {
    let (_root, p) = lamp();
    // The previous installer left all three links with no owner choice/debt.
    seed_old_links(&p);
    assert!(p.enabled().unwrap());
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
    assert_off(&p);
    assert!(!p.pending.exists());
    assert!(calls.contains(&"daemon-reload".into()));
    assert!(calls.contains(&"try-restart pai-eyes.service".into()));
    assert!(calls.contains(&"try-restart pai-tasks.service".into()));
}

#[test]
fn developer_setting_commit_cuts_recover_connect_sdk_and_kit_closed() {
    for committed in [false, true] {
        let (_root, p) = lamp();
        p.keep_debt(&Debt {
            restore: vec!["pai-tasks.service".into()],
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
        assert_off(&p);
        assert!(!p.pending.exists());
        assert!(calls.contains(&"restart pai-tasks.service".into()));
        assert!(calls.contains(&"try-restart pai-eyes.service".into()));
        assert!(calls.contains(&"restart pai-control.service".into()));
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
        assert_off(&p);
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
    assert!(p.enabled().unwrap());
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
        assert!(paths.enabled().unwrap());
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
    assert_eq!(calls.first().unwrap(), "active pai-bridge.service");
    assert_eq!(calls.last().unwrap(), "restart pai-bridge.service");
    assert!(paths.enabled().unwrap());
    assert!(!paths.pending.exists());
}

/// Each unit's active state and every call, as the updater's systemd answers.
#[derive(Default)]
struct Units {
    active: std::collections::BTreeMap<String, bool>,
    calls: Vec<String>,
    /// Calls refused once each; a refused restart leaves its unit stopped.
    refuse: Vec<String>,
}
impl Units {
    fn running() -> Self {
        Self {
            active: [BRIDGE, "pai-eyes.service", "pai-tasks.service", CONTROL]
                .map(|unit| (unit.to_owned(), true))
                .into(),
            ..Self::default()
        }
    }
    fn run(&mut self, args: &[&str]) -> Result<bool, String> {
        let call = args.join(" ");
        self.calls.push(call.clone());
        if let Some(at) = self.refuse.iter().position(|refused| *refused == call) {
            self.refuse.remove(at);
            if let ["restart", unit] = args {
                self.active.insert((*unit).to_owned(), false);
            }
            return Err(format!("{call} refused"));
        }
        match args {
            ["active", unit] => Ok(self.active[*unit]),
            ["stop" | "restart", unit] => {
                self.active.insert((*unit).to_owned(), args[0] == "restart");
                Ok(true)
            }
            ["try-restart", _] | ["daemon-reload"] => Ok(true),
            _ => panic!("unexpected {args:?}"),
        }
    }
    /// Eyes, Tasks and Control run, and none was ever stopped (#9438).
    fn kept(&self, why: &str) {
        for unit in ["pai-eyes.service", "pai-tasks.service", CONTROL] {
            assert!(self.active[unit], "{why}: {unit} {:?}", self.calls);
            let stop = format!("stop {unit}");
            assert!(!self.calls.contains(&stop), "{why}: {:?}", self.calls);
        }
    }
}

#[test]
fn developer_update_closure_closes_only_the_kit_and_restarts_control_without_its_door() {
    let (_root, p) = lamp();
    let agent = p.flag.with_file_name("agent.conf");
    p.write(&p.flag, ON.as_bytes()).unwrap();
    p.write(&agent, b"old agent setting").unwrap();
    p.write(&p.pending, b"kept recovery record").unwrap();
    let mut units = Units::running();
    p.close_for_update(false, &mut |args| {
        if args == ["restart", CONTROL] {
            // Control must see an explicit Off and no agent when it starts.
            assert_off(&p);
            assert!(!agent.exists());
            assert_eq!(units.calls.last().unwrap(), "daemon-reload");
        }
        units.run(args)
    })
    .unwrap();
    assert_eq!(
        units.calls,
        [
            "stop pai-bridge.service",
            "daemon-reload",
            "restart pai-control.service"
        ]
    );
    assert!(!units.active[BRIDGE]);
    units.kept("closure");
    assert_off(&p);
    assert!(!agent.exists());
    assert_eq!(fs::read(&p.pending).unwrap(), b"kept recovery record");
}

#[test]
fn developer_update_closure_stops_control_only_when_its_door_cannot_be_confirmed_closed() {
    for fault in [
        "daemon-reload",
        "flag stays",
        "restart pai-control.service",
        "stop pai-bridge.service",
    ] {
        let (_root, p) = lamp();
        if fault == "flag stays" {
            // A folder there cannot be replaced with an Off flag.
            fs::create_dir_all(&p.flag).unwrap();
        } else {
            p.write(&p.flag, ON.as_bytes()).unwrap();
        }
        let mut units = Units::running();
        units.refuse.push(fault.into());
        let error = p
            .close_for_update(false, &mut |args| units.run(args))
            .unwrap_err();
        assert!(!error.is_empty(), "{fault}");
        // Every step is still attempted; Control keeps running only closed.
        let closed = fault == "stop pai-bridge.service";
        assert_eq!(units.active[BRIDGE], closed, "{fault}");
        assert_eq!(units.active[CONTROL], closed, "{fault}: {:?}", units.calls);
        let stopped = units.calls.contains(&format!("stop {CONTROL}"));
        assert_eq!(stopped, !closed, "{fault}: {:?}", units.calls);
        for unit in RESTART {
            assert!(units.active[unit], "{fault}");
            assert!(!units.calls.iter().any(|call| call.ends_with(unit)));
        }
    }
}

#[test]
fn developer_update_closure_restarts_control_unless_this_round_restarted_it_closed() {
    // The flag is Off already, which proves nothing about Control.
    for closed in [false, true] {
        let (_root, p) = lamp();
        p.write(&p.flag, OFF.as_bytes()).unwrap();
        let mut units = Units::running();
        p.close_for_update(closed, &mut |args| units.run(args))
            .unwrap();
        let mut expected = vec!["stop pai-bridge.service"];
        if !closed {
            expected.extend(["daemon-reload", "restart pai-control.service"]);
        }
        assert_eq!(units.calls, expected, "closed {closed}");
        units.kept(&format!("closed {closed}"));
    }
}

/// Builder #4 on #9438: change(false) closes both choices, then Control's
/// restart and its stop fail, so Control runs on with the door it read at
/// its start. The next round, even one that fails before the rollback,
/// restarts it closed, and its local sockets stay.
#[test]
fn developer_control_left_holding_its_old_door_is_restarted_closed_by_the_next_round() {
    use std::cell::{Cell, RefCell};
    for next in ["recovers", "fails before the rollback"] {
        let (_root, p) = lamp();
        let agent = p.flag.with_file_name("agent.conf");
        p.write(&p.flag, ON.as_bytes()).unwrap();
        p.write(&agent, b"old agent setting").unwrap();
        p.write(&p.pending, br#"{"restore":[]}"#).unwrap();
        // Control as it runs: up, and holding what it read at its start.
        let (up, door) = (Cell::new(true), Cell::new(true));
        // First systemd can neither restart nor stop Control; then a
        // reader's state cannot be read.
        let (jammed, unreadable) = (Cell::new(true), Cell::new(false));
        let calls = RefCell::new(Vec::new());
        let mut run = |args: &[&str]| -> Result<bool, String> {
            calls.borrow_mut().push(args.join(" "));
            match args {
                ["restart" | "stop", CONTROL] if jammed.get() => Err("job refused".into()),
                ["restart", CONTROL] => {
                    up.set(true);
                    door.set(p.enabled().unwrap() || agent.exists());
                    Ok(true)
                }
                ["stop", CONTROL] => {
                    up.set(false);
                    Ok(true)
                }
                ["active", CONTROL] => Ok(up.get()),
                ["active", _] if unreadable.get() => Err("state unavailable".into()),
                _ => Ok(true),
            }
        };
        let (_, closure) = p.recover_for_update(&mut run).unwrap_err();
        assert!(
            closure.is_err(),
            "{next}: the closure says it is incomplete"
        );
        assert_off(&p);
        assert!(!agent.exists() && p.pending.exists());
        assert!(up.get() && door.get(), "{next}: the shape to recover from");
        jammed.set(false);
        unreadable.set(next == "fails before the rollback");
        calls.borrow_mut().clear();
        let recovered = p.recover_for_update(&mut run);
        assert_eq!(recovered.is_ok(), next == "recovers", "{next}");
        let calls = calls.borrow();
        let reload = calls.iter().position(|call| call == "daemon-reload");
        let restart = calls
            .iter()
            .position(|call| *call == format!("restart {CONTROL}"));
        assert!(reload < restart && reload.is_some(), "{next}: {calls:?}");
        assert!(up.get() && !door.get(), "{next}: {calls:?}");
        assert!(!calls.contains(&format!("stop {CONTROL}")), "{next}");
    }
}

#[test]
fn developer_failed_recovery_round_after_round_leaves_eyes_tasks_and_control_running() {
    for fault in ["foreign link", "tasks restart", "unreadable record"] {
        let (_root, p) = lamp();
        p.write(&p.flag, ON.as_bytes()).unwrap();
        p.write(&p.pending, br#"{"restore":[]}"#).unwrap();
        let foreign = p.old_link(BRIDGE);
        if fault == "foreign link" {
            fs::create_dir_all(foreign.parent().unwrap()).unwrap();
            fs::write(&foreign, "foreign").unwrap();
        } else if fault == "unreadable record" {
            fs::remove_file(&p.pending).unwrap();
            fs::create_dir(&p.pending).unwrap();
        }
        let mut units = Units::running();
        for round in 1..=3 {
            if fault == "tasks restart" {
                units.refuse.push("restart pai-tasks.service".into());
            }
            units.calls.clear();
            let (_, closure) = p
                .recover_for_update(&mut |args| units.run(args))
                .unwrap_err();
            closure.unwrap();
            let why = format!("{fault}, round {round}");
            units.kept(&why);
            // One restart of Control a round, the rollback's or the closure's.
            let restart = format!("restart {CONTROL}");
            let restarts = units.calls.iter().filter(|call| **call == restart);
            assert_eq!(restarts.count(), 1, "{why}: {:?}", units.calls);
            assert!(!units.active[BRIDGE]);
            assert_off(&p);
            assert!(p.pending.exists());
        }
        if fault == "foreign link" {
            fs::remove_file(&foreign).unwrap();
        } else if fault == "unreadable record" {
            fs::remove_dir(&p.pending).unwrap();
            p.write(&p.pending, br#"{"restore":[]}"#).unwrap();
        }
        units.calls.clear();
        p.recover_for_update(&mut |args| units.run(args)).unwrap();
        units.kept(&format!("{fault}, recovered"));
        assert_off(&p);
        assert!(!units.active[BRIDGE] && !p.pending.exists());
    }
}

/// Control restarted closed, then the change failed (its record could not be
/// removed) and the rollback's refused restart stopped Control. Its last
/// action was no restart that succeeded, so the closure starts it again.
#[test]
fn developer_control_a_failed_rollback_stopped_is_restarted_by_the_closure() {
    let (_root, p) = lamp();
    p.write(&p.flag, ON.as_bytes()).unwrap();
    p.write(&p.pending, br#"{"restore":[]}"#).unwrap();
    let mut units = Units::running();
    let mut restarts = 0;
    let (_, closure) = p
        .recover_for_update(&mut |args| {
            if args == ["restart", CONTROL] {
                restarts += 1;
                if restarts == 1 {
                    fs::remove_file(&p.pending).unwrap();
                    fs::create_dir(&p.pending).unwrap();
                } else if restarts == 2 {
                    units.refuse.push(args.join(" "));
                }
            }
            units.run(args)
        })
        .unwrap_err();
    closure.unwrap();
    assert_eq!(restarts, 3, "{:?}", units.calls);
    assert!(units.active[CONTROL], "{:?}", units.calls);
    assert!(units.active["pai-eyes.service"] && units.active["pai-tasks.service"]);
}

/// Builder #4's reproducer on #9438 (control-closure-probe), through the
/// round's entry point: two refused restarts and one refused stop of
/// Control must not leave the old open Control behind a closure that says Ok.
#[test]
fn developer_control_still_open_after_refused_restart_and_stop_is_retried() {
    let (_root, p) = lamp();
    p.write(&p.flag, ON.as_bytes()).unwrap();
    p.write(&p.pending, br#"{"restore":[]}"#).unwrap();
    let mut open = true;
    let mut restart_refusals = 2;
    let mut stop_refusals = 1;
    let mut calls = Vec::new();
    let mut act = |args: &[&str]| -> Result<bool, String> {
        calls.push(args.join(" "));
        match args {
            ["restart", CONTROL] if restart_refusals > 0 => {
                restart_refusals -= 1;
                Err("restart refused before stopping the old process".into())
            }
            ["stop", CONTROL] if stop_refusals > 0 => {
                stop_refusals -= 1;
                Err("stop refused; old process still running".into())
            }
            ["restart", CONTROL] => {
                open = p.enabled().unwrap();
                Ok(true)
            }
            ["stop", CONTROL] => {
                open = false;
                Ok(true)
            }
            ["active", _] => Ok(true),
            _ => Ok(true),
        }
    };
    let (_, closure) = p.recover_for_update(&mut act).unwrap_err();
    closure.unwrap();
    assert!(
        !open,
        "closure reported success but old Control remains open: {calls:?}"
    );
}

#[test]
fn developer_invalid_recovery_record_restores_both_readers_and_is_cleared() {
    for record in [
        "invalid debt",
        r#"{"restore":["pai-voice.service"]}"#,
        r#"{"restore":[],"more":1}"#,
    ] {
        for on in [false, true] {
            let (_root, p) = lamp();
            p.write(&p.pending, record.as_bytes()).unwrap();
            // The failed change that left it had stopped both readers.
            let mut units = Units::running();
            for unit in RESTART {
                units.active.insert(unit.into(), false);
            }
            p.change(on, &mut |args| {
                if args == ["daemon-reload"] {
                    let kept: Debt =
                        serde_json::from_slice(&fs::read(&p.pending).unwrap()).unwrap();
                    assert_eq!(kept.restore, RESTART, "rewritten before any restart");
                }
                units.run(args)
            })
            .unwrap();
            let why = format!("{record}, on {on}");
            assert!(!p.pending.exists(), "{why}");
            units.kept(&why);
            for unit in RESTART {
                assert!(units.calls.contains(&format!("restart {unit}")), "{why}");
            }
            assert_eq!(units.active[BRIDGE], on, "{why}");
            assert_eq!(p.enabled().unwrap(), on, "{why}");
        }
    }
}
