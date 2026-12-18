//! A person's installations before the switch, after it and after a return.
use super::{tests::image, *};

#[test]
fn personal_skills_disabled_choices_and_store_app_survive_switch_and_return() {
    use pai_apps::{install, layout::Layout, state};
    use std::os::unix::fs::symlink;

    let (_tmp, root) = image();
    let base = root.join(BASE);
    let skills = base.join("lampOS/skills");
    let choices = base.join("lampos-skills-state");
    fs::create_dir_all(&skills).unwrap();
    let made = base.join("lampOS/voice/made-skills");
    fs::create_dir_all(&made).unwrap();
    let mut index = Vec::new();
    for name in ["my-happy", "my-nod"] {
        let dir = root.join("drafts").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\nmade: here\ndescription: Do a custom gesture when asked.\n---\n# My gesture\n")).unwrap();
        let gesture = name.strip_prefix("my-").unwrap();
        fs::write(
            dir.join("skill.toml"),
            format!(
                r#"version = "1.0.0"
tool = "my_{gesture}"
needs = ["body"]
[permissions]
body = true
[[do]]
body = {{ gesture = "{gesture}" }}
"#
            ),
        )
        .unwrap();
        let packed = pai_skills::package::pack(&dir, &made).unwrap();
        pai_skills::package::install(&skills, None, &packed).unwrap();
        let installed = pai_skills::package::installed_from(&skills.join(name)).unwrap();
        index.push(serde_json::json!({"name":name,"on":true,"sha256":installed.sha256}));
    }
    fs::write(made.join("made.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    fs::create_dir_all(&choices).unwrap();
    fs::write(choices.join("off"), "my-nod\n").unwrap();

    let old_code = root.join("opt/lampOS/apps");
    let version = old_code.join("demo/1.2.3");
    fs::create_dir_all(version.join("src")).unwrap();
    fs::create_dir_all(root.join("opt/pai")).unwrap();
    fs::write(version.join("src/main.py"), b"pass\n").unwrap();
    fs::write(version.join("entry.env"), b"ENTRY=main\n").unwrap();
    let record = format!(
        r#"{{"version":"1.2.3","grants":[],"net":false,"sha256":"{}"}}"#,
        "a".repeat(64)
    );
    fs::write(version.join("lamp-apps.json"), record).unwrap();
    symlink("1.2.3", old_code.join("demo/current")).unwrap();
    let marks = base.join("lampos-apps-state");
    fs::create_dir_all(&marks).unwrap();
    fs::write(marks.join("demo.stopped"), b"").unwrap();
    let data = base.join("private/lampapp-demo");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("score"), b"17").unwrap();
    symlink("private/lampapp-demo", base.join("lampapp-demo")).unwrap();

    let check = |renamed: bool, score: &[u8]| {
        let (dir, prefs, code, state, app) = if renamed {
            (
                base.join("pai/skills"),
                base.join("pai-skills-state"),
                root.join("opt/pai/apps"),
                base.join("pai-apps-state"),
                "paiapp-demo",
            )
        } else {
            (
                skills.clone(),
                choices.clone(),
                old_code.clone(),
                marks.clone(),
                "lampapp-demo",
            )
        };
        let (loaded, errors) = pai_skills::load_all(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(loaded.len(), 2);
        let made_dir = if renamed {
            base.join("pai/voice/made-skills")
        } else {
            made.clone()
        };
        assert_eq!(
            pai_voice::made_skill::kept_on_names(&made_dir),
            ["my-happy", "my-nod"]
        );
        for skill in &loaded {
            assert!(pai_skills::made_by_ask(skill, &dir.join(&skill.name)));
        }
        let mut engine = pai_skills::Engine::new(loaded, true);
        assert_eq!(engine.keep_off_in(&prefs).unwrap(), ["my-nod"]);
        assert!(engine.run_now("my-happy", 1).is_ok());
        assert!(matches!(engine.run_now("my-nod", 1), Err(e) if e.contains("turned off")));

        let layout = Layout {
            code,
            state,
            ..Layout::under(&root)
        };
        let installed = install::installed_record(&layout, "demo").unwrap();
        assert_eq!(installed.version, "1.2.3");
        assert!(installed.pushed.is_none());
        assert_eq!(installed.sha256, "a".repeat(64));
        assert!(state::has(&layout.state, "demo", state::Mark::Stopped));
        let current = layout.code.join("demo/current");
        assert_eq!(fs::read_link(&current).unwrap(), Path::new("1.2.3"));
        assert_eq!(
            fs::read(current.join("entry.env")).unwrap(),
            b"ENTRY=main\n"
        );
        assert_eq!(fs::read(current.join("src/main.py")).unwrap(), b"pass\n");
        assert_eq!(
            fs::read(base.join("private").join(app).join("score")).unwrap(),
            score
        );
    };
    check(false, b"17");
    prepare(&root, 17, 0).unwrap();
    pin_graph(&root, 17, "graph".into()).unwrap();
    commit(&root, 17).unwrap();
    // Each old name is the move's link to the renamed store (#9961).
    for old in [&skills, &choices, &old_code, &marks, &data] {
        assert!(old.symlink_metadata().unwrap().is_symlink(), "{old:?}");
    }
    check(true, b"17");
    fs::write(base.join("private/paiapp-demo/score"), b"18").unwrap();
    reverse::run(&root, 17, false, |_| Ok(())).unwrap();
    withdraw(&root, 17, Some(|| Ok(()))).unwrap();
    check(false, b"18");
    assert_eq!(fs::read(base.join("lampapp-demo/score")).unwrap(), b"18");
}

#[test]
fn case_one_combined_store_and_preferences() {
    use pai_apps::{install, layout::Layout, state};
    use std::os::unix::fs::symlink;

    let (_tmp, root) = image();
    let base = root.join(BASE);
    let skills = base.join("lampOS/skills");
    let choices = base.join("lampos-skills-state");
    fs::create_dir_all(&skills).unwrap();
    let made = base.join("lampOS/voice/made-skills");
    fs::create_dir_all(&made).unwrap();
    let mut index = Vec::new();
    for name in ["my-happy", "my-nod"] {
        let dir = root.join("drafts").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\nmade: here\ndescription: Do a custom gesture when asked.\n---\n# My gesture\n")).unwrap();
        let gesture = name.strip_prefix("my-").unwrap();
        fs::write(
            dir.join("skill.toml"),
            format!(
                r#"version = "1.0.0"
tool = "my_{gesture}"
needs = ["body"]
[permissions]
body = true
[[do]]
body = {{ gesture = "{gesture}" }}
"#
            ),
        )
        .unwrap();
        let packed = pai_skills::package::pack(&dir, &made).unwrap();
        pai_skills::package::install(&skills, None, &packed).unwrap();
        let installed = pai_skills::package::installed_from(&skills.join(name)).unwrap();
        index.push(serde_json::json!({"name":name,"on":true,"sha256":installed.sha256}));
    }
    fs::write(made.join("made.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    fs::create_dir_all(&choices).unwrap();
    fs::write(choices.join("off"), "my-nod\n").unwrap();

    use pai_controls::mute::MuteRecord;
    use std::os::unix::fs::PermissionsExt;
    let m = base.join("lampOS/voice/mute/record.json");
    fs::remove_file(&m).unwrap();
    fs::set_permissions(m.parent().unwrap(), fs::Permissions::from_mode(0o700)).unwrap();
    let mut mute = MuteRecord::new("before").unwrap();
    assert!(mute.request_sleep(71));
    mute.save(&m).unwrap();
    let levels = base.join("lampos-output-caps");
    fs::create_dir_all(&levels).unwrap();
    pai_actions::kept_volume::write(&levels, 37).unwrap();
    for (name, on) in [("my-happy", true), ("my-nod", true), ("my-nod", false)] {
        pai_skills::package::camera(
            &skills,
            &choices,
            name,
            on,
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    }
    let old_code = root.join("opt/lampOS/apps");
    let version = old_code.join("demo/1.2.3");
    fs::create_dir_all(version.join("src")).unwrap();
    fs::create_dir_all(root.join("opt/pai")).unwrap();
    fs::write(version.join("src/main.py"), b"pass\n").unwrap();
    fs::write(version.join("entry.env"), b"ENTRY=main\n").unwrap();
    let record = format!(
        r#"{{"version":"1.2.3","grants":[],"net":false,"sha256":"{}"}}"#,
        "a".repeat(64)
    );
    fs::write(version.join("lamp-apps.json"), record).unwrap();
    symlink("1.2.3", old_code.join("demo/current")).unwrap();
    let marks = base.join("lampos-apps-state");
    fs::create_dir_all(&marks).unwrap();
    fs::write(marks.join("demo.stopped"), b"").unwrap();
    let data = base.join("private/lampapp-demo");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("score"), b"17").unwrap();
    symlink("private/lampapp-demo", base.join("lampapp-demo")).unwrap();

    let check = |renamed: bool, score: &[u8]| {
        let (dir, prefs, code, state, app) = if renamed {
            (
                base.join("pai/skills"),
                base.join("pai-skills-state"),
                root.join("opt/pai/apps"),
                base.join("pai-apps-state"),
                "paiapp-demo",
            )
        } else {
            (
                skills.clone(),
                choices.clone(),
                old_code.clone(),
                marks.clone(),
                "lampapp-demo",
            )
        };
        let voice = base.join(if renamed { "pai/voice" } else { "lampOS/voice" });
        let level = base.join(if renamed {
            "pai-output-caps"
        } else {
            "lampos-output-caps"
        });
        assert_eq!(pai_actions::kept_volume::read(&level), Some(37));
        for boot in ["before", "next"] {
            let r = MuteRecord::load(&voice.join("mute/record.json"), boot, 100).unwrap();
            assert!(r.muted && r.asleep());
        }
        let grants = pai_skills::read_names(&prefs.join(pai_skills::CAMERA_FILE)).unwrap();
        assert_eq!(grants.into_iter().collect::<Vec<_>>(), ["my-happy"]);
        let (loaded, errors) = pai_skills::load_all(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(loaded.len(), 2);
        let made_dir = if renamed {
            base.join("pai/voice/made-skills")
        } else {
            made.clone()
        };
        assert_eq!(
            pai_voice::made_skill::kept_on_names(&made_dir),
            ["my-happy", "my-nod"]
        );
        for skill in &loaded {
            assert!(pai_skills::made_by_ask(skill, &dir.join(&skill.name)));
        }
        let mut engine = pai_skills::Engine::new(loaded, true);
        assert_eq!(engine.keep_off_in(&prefs).unwrap(), ["my-nod"]);
        assert!(engine.run_now("my-happy", 1).is_ok());
        assert!(matches!(engine.run_now("my-nod", 1), Err(e) if e.contains("turned off")));

        let layout = Layout {
            code,
            state,
            ..Layout::under(&root)
        };
        let installed = install::installed_record(&layout, "demo").unwrap();
        assert_eq!(installed.version, "1.2.3");
        assert!(installed.pushed.is_none());
        assert_eq!(installed.sha256, "a".repeat(64));
        assert!(state::has(&layout.state, "demo", state::Mark::Stopped));
        let current = layout.code.join("demo/current");
        assert_eq!(fs::read_link(&current).unwrap(), Path::new("1.2.3"));
        assert_eq!(
            fs::read(current.join("entry.env")).unwrap(),
            b"ENTRY=main\n"
        );
        assert_eq!(fs::read(current.join("src/main.py")).unwrap(), b"pass\n");
        assert_eq!(
            fs::read(base.join("private").join(app).join("score")).unwrap(),
            score
        );
    };
    check(false, b"17");
    prepare(&root, 17, 0).unwrap();
    pin_graph(&root, 17, "graph".into()).unwrap();
    commit(&root, 17).unwrap();
    // #11523 (train 7.2): a moved store's old name is left as a link to the
    // new one; the link may be the path itself or a folder above it.
    let linked = |p: &Path| {
        p.ancestors()
            .take_while(|a| a.starts_with(&root) && *a != root.as_path())
            .any(|a| a.symlink_metadata().is_ok_and(|m| m.is_symlink()))
    };
    for old in [&skills, &choices, &old_code, &marks, &data] {
        assert!(!old.try_exists().unwrap() || linked(old), "{}", old.display());
    }
    check(true, b"17");
    fs::write(base.join("private/paiapp-demo/score"), b"18").unwrap();
    reverse::run(&root, 17, false, |_| Ok(())).unwrap();
    withdraw(&root, 17, Some(|| Ok(()))).unwrap();
    check(false, b"18");
    assert_eq!(fs::read(base.join("lampapp-demo/score")).unwrap(), b"18");
}
