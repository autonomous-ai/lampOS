use super::*;

#[test]
fn a_unit_is_enabled_by_the_links_its_install_section_asks_for() {
    let text = "[Unit]\nWantedBy=nothing.target\n[Service]\nExecStart=/x\n[Install]\nWantedBy=lampos.target multi-user.target\nRequiredBy = sockets.target\n";
    assert_eq!(
        wants("lamp-a.socket", text).unwrap(),
        [
            "/etc/systemd/system/lampos.target.wants/lamp-a.socket",
            "/etc/systemd/system/multi-user.target.wants/lamp-a.socket",
            "/etc/systemd/system/sockets.target.requires/lamp-a.socket",
        ]
    );
    assert_eq!(
        target("/etc/systemd/system/lampos.target.wants/lamp-a.socket"),
        Some("lampos.target")
    );
    assert_eq!(
        target("/etc/systemd/system/sockets.target.requires/lamp-a.socket"),
        Some("sockets.target")
    );
    // No [Install]: never enabled.
    assert!(
        wants("lamp-a.service", "[Service]\nExecStart=/x\n")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_install_section_a_round_does_not_write_is_refused() {
    for (name, text) in [
        ("lamp-a.service", "[Install]\nAlias=lamp-b.service\n"),
        ("lamp-a.service", "[Install]\nAlso=lamp-b.socket\n"),
        ("lamp-a@.service", "[Install]\nWantedBy=lampos.target\n"),
        ("lamp-a.service", "[Install]\nWantedBy=../x.target\n"),
        ("lamp-a.service", "[Install]\nWantedBy=%i.target\n"),
    ] {
        assert!(wants(name, text).is_err(), "{name}: {text}");
    }
}

#[test]
fn users_and_groups_the_lamp_lacks_are_named_and_root_needs_none() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("etc")).unwrap();
    fs::write(
        root.path().join("etc/passwd"),
        "lampos:x:999:999::/nonexistent:/usr/sbin/nologin\n",
    )
    .unwrap();
    fs::write(
        root.path().join("etc/group"),
        "lampos:x:999:\naudio:x:29:lampos\n",
    )
    .unwrap();
    let have = "[Service]\nUser=lampos\nGroup=lampos\nSupplementaryGroups=audio\n";
    assert!(missing(root.path(), have).is_empty());
    assert!(missing(root.path(), "[Service]\nUser=root\nGroup=root\n").is_empty());
    assert_eq!(
        missing(
            root.path(),
            "[Service]\nUser=lampos-new\nGroup=lampos-new\nSupplementaryGroups=audio video\n"
        ),
        ["user lampos-new", "group lampos-new", "group video"]
    );
}

#[test]
fn a_kept_switch_starts_its_added_long_running_parts_of_the_lamp_lamp_services_first() {
    let part = "[Service]\nType=simple\nExecStart=/x\n[Install]\nWantedBy=lampos.target\n";
    let added: Vec<(String, String)> = [
        ("lamp-mood.service", part),
        // Enabled into the lamp, a long-running part: started, and first.
        ("lamp-services.service", part),
        // A one-shot part of the lamp: started, it would run again.
        (
            "lamp-air-clock.service",
            "[Service]\nType=simple\nType=oneshot\nExecStart=/x\n[Install]\nWantedBy=lampos.target\n",
        ),
        // Wanted by other targets: the waking face, recovery.
        (
            "lamp-waking.service",
            "[Service]\nExecStart=/x\n[Install]\nWantedBy=sysinit.target\n",
        ),
        (
            "lamp-setup-recover.service",
            "[Service]\nExecStart=/x\n[Install]\nWantedBy=multi-user.target\n",
        ),
        // A timed service, a template, a socket of lampos.target and a timer.
        (
            "lamp-records.service",
            "[Service]\nType=oneshot\nExecStart=/x\n",
        ),
        ("lamp-a@.service", "[Service]\nExecStart=/x\n"),
        (
            "lamp-a.socket",
            "[Socket]\nListenStream=/x\n[Install]\nWantedBy=lampos.target\n",
        ),
        (
            "lamp-a.timer",
            "[Timer]\nOnBootSec=1\n[Install]\nWantedBy=lampos.target\n",
        ),
        // A part whose link is not there: not enabled.
        ("lamp-off.service", part),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_owned(), text.to_owned()))
    .collect();
    assert_eq!(
        to_start(&added, |name| name != "lamp-off.service"),
        // #8367: a socket of lampos.target too, so a helper a round adds
        // (the own keys' one) listens before the lamp's next start.
        [
            "lamp-services.service",
            "lamp-mood.service",
            "lamp-a.socket"
        ]
    );
    assert!(to_start(&added, |_| false).is_empty());
}

#[test]
fn renamed_services_start_first_on_the_renamed_target() {
    let names = [
        "pai-body.service",
        "pai-services.service",
        "pai-disabled.service",
    ];
    let added = names.map(|n| (n.to_string(), "[Install]\nWantedBy=pai.target\n".to_owned()));
    assert_eq!(to_start(&added, |n| n != names[2]), [names[1], names[0]]);
}
