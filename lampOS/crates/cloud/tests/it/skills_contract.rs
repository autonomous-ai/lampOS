//! `skills.list` as the app's skills page reads it (#1722, mobile's design
//! and the first builder's 17:21): the reply's fields by name and type, in
//! V1's envelope through JSON as the broker carries it, from the real lamp
//! (`Real`) reading lampOS's own skills folder. The page reads them
//! leniently, so a renamed or retyped field would go blank there with
//! nothing failing: it fails here instead. A field removed, renamed or
//! retyped here is `version` 2. `skills.remove` answers with the same
//! reply, the page as it now is, and its refusals in the same envelope.
use lamp_cloud::answer::answer;
use lamp_cloud::lamp::{Places, Real, Ring, Texts, Wifi};
use lamp_cloud::skills;
use lamp_cloud::wire::{Identity, not_here};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// `value`'s JSON type, as the page takes it.
fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The reply's own fields.
const REPLY: [(&str, &str); 3] = [
    ("version", "number"),
    ("skills", "array"),
    ("left_out", "number"),
];

/// Each skill's fields, and the types each may take.
const SKILL: [(&str, &[&str]); 13] = [
    ("name", &["string"]),
    ("title", &["string"]),
    ("description", &["string"]),
    ("group", &["string"]),
    ("version", &["string", "null"]),
    ("sha256", &["string", "null"]),
    ("can_remove", &["bool"]),
    ("can_turn_off", &["bool"]),
    ("off", &["bool", "null"]),
    ("camera_allowed", &["bool", "null"]),
    ("loads", &["bool"]),
    ("why", &["string", "null"]),
    ("may_use", &["array"]),
];

/// Each of `may_use`'s entries.
const USE: [(&str, &[&str]); 3] = [
    ("name", &["string"]),
    ("says", &["string"]),
    ("privacy", &["string", "null"]),
];

fn real(skills: Option<skills::Places>) -> Real {
    Real {
        places: Places::default(),
        bus: None,
        device_id: "d-42".into(),
        build: Default::default(),
        wifi: Wifi::default(),
        ring: Ring::default(),
        texts: Texts::default(),
        reports: None,
        skills,
        changes: None,
        photos: None,
        faces: None,
        schedule: None,
        update_page: false,
        update_checks: Default::default(),
        restart: None,
        guard: None,
        make_skill: None,
        write_skill: None,
        share: None,
        services: None,
        control: None,
        consent: None,
        desk_noticing: None,
        privacy_light: None,
        monitor: None,
        devices: None,
        apps: None,
        upload: None,
        attachments: None,
        shutdown: None,
        harness_sign_in: None,
    }
}

fn sent(real: &mut Real) -> Value {
    asked(real, "skills.list", &Value::Null)
}

/// `kind` asked with `data`, as the broker carries the answer back.
fn asked(real: &mut Real, kind: &str, data: &Value) -> Value {
    let me = Identity {
        device: "lamp".into(),
        id: "d-42".into(),
        ..Identity::default()
    };
    let result = answer(real, kind, data);
    serde_json::from_str(&me.data("t", kind, &result).to_string()).unwrap()
}

/// `from`'s files and folders copied into `to`.
fn copied(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copied(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn fields_of(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn the_skills_page_reads_the_agreed_reply_and_its_refusal() {
    // Off: the refusal the page hides its Skills row on.
    let off = sent(&mut real(None));
    assert_eq!(
        (&off["type"], &off["kind"], &off["status"]),
        (&json!("data"), &json!("skills.list"), &json!("failure"))
    );
    assert_eq!(off["error"], "not on this lamp: skills.list");
    assert_eq!(off["error"], not_here("skills.list"));
    assert!(off.get("data").is_none());

    // On, over lampOS's own skills, read in place.
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let root = PathBuf::from(format!("/tmp/lcsc-{}", std::process::id()));
    let mut real = real(Some(skills::Places {
        folder,
        off: root.join("off"),
        manage: root.join("m.sock"),
        store: false,
        addons: false,
        seen_more: false,
        desk_noticing: root.join("seen-activity.json"),
        link: None,
        lacked: Default::default(),
    }));
    let started = Instant::now();
    let on = sent(&mut real);
    let took = started.elapsed();
    assert_eq!(
        (&on["type"], &on["kind"], &on["status"]),
        (&json!("data"), &json!("skills.list"), &json!("success")),
        "{on}"
    );
    let reply = &on["data"];
    let mut agreed: Vec<&str> = REPLY.iter().map(|(field, _)| *field).collect();
    agreed.sort();
    let mut got = fields_of(reply);
    got.sort();
    assert_eq!(got, agreed);
    for (field, kind) in REPLY {
        assert_eq!(kind_of(&reply[field]), kind, "{field}");
    }
    assert_eq!(reply["version"], skills::VERSION);
    let rows = reply["skills"].as_array().unwrap();
    assert!(rows.len() >= 6, "{reply}");
    for row in rows {
        let mut agreed: Vec<&str> = SKILL.iter().map(|(field, _)| *field).collect();
        agreed.sort();
        let mut got = fields_of(row);
        got.sort();
        assert_eq!(got, agreed, "{row}");
        for (field, kinds) in SKILL {
            assert!(kinds.contains(&kind_of(&row[field])), "{field}: {row}");
        }
        assert!(
            ["core", "installed", "made_here"].contains(&row["group"].as_str().unwrap()),
            "{row}"
        );
        assert_eq!(row["can_remove"], row["group"] != "core", "{row}");
        for used in row["may_use"].as_array().unwrap() {
            let mut agreed: Vec<&str> = USE.iter().map(|(field, _)| *field).collect();
            agreed.sort();
            let mut got = fields_of(used);
            got.sort();
            assert_eq!(got, agreed, "{used}");
            for (field, kinds) in USE {
                assert!(kinds.contains(&kind_of(&used[field])), "{field}: {used}");
            }
        }
    }
    // The product's core skills, as the page shows them.
    let dance = rows.iter().find(|row| row["name"] == "dance").unwrap();
    assert_eq!(
        (&dance["title"], &dance["group"], &dance["loads"]),
        (&json!("Dance"), &json!("core"), &json!(true))
    );
    let tutor = rows.iter().find(|row| row["name"] == "desk-tutor").unwrap();
    assert_eq!(
        (&tutor["group"], &tutor["can_remove"]),
        (&json!("installed"), &json!(true))
    );
    assert!(
        tutor["may_use"].as_array().unwrap().contains(&json!({
            "name": "camera",
            "says": "uses the camera when it runs",
            "privacy": "the privacy switch stops it",
        })),
        "{tutor}"
    );
    // Core rows first, then the installed ones.
    let groups: Vec<&str> = rows
        .iter()
        .map(|row| row["group"].as_str().unwrap())
        .collect();
    let mut sorted = groups.clone();
    sorted.sort_by_key(|group| {
        ["core", "installed", "made_here"]
            .iter()
            .position(|g| g == group)
    });
    assert_eq!(groups, sorted);
    eprintln!(
        "skills.list over {} skills took {} ms on this machine",
        rows.len(),
        took.as_millis()
    );
}

#[test]
fn removing_answers_the_page_as_it_now_is_and_refuses_in_the_envelope() {
    // Off: refused as every kind this lamp lacks.
    let off = asked(
        &mut real(None),
        "skills.remove",
        &json!({"name": "desk-tutor"}),
    );
    assert_eq!(
        (&off["type"], &off["kind"], &off["status"]),
        (&json!("data"), &json!("skills.remove"), &json!("failure"))
    );
    assert_eq!(off["error"], "not on this lamp: skills.remove");
    assert_eq!(off["error"], not_here("skills.remove"));
    assert!(off.get("data").is_none());

    // On, over a copy of lampOS's own skills.
    let root = PathBuf::from(format!("/tmp/lcsr-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let folder = root.join("skills");
    copied(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills"),
        &folder,
    );
    // The manage helper on a real socket on a short path, each connection
    // answered by `lamp-skills asked`'s own code, as systemd hands it one.
    let manage = root.join("m.sock");
    let listener = UnixListener::bind(&manage).unwrap();
    let served = folder.clone();
    let state = root.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = lamp_skills::package::asked(
                &served,
                &served.join("no-made"),
                &state,
                lamp_skills::package::ASKED_LOCK_WAIT,
                None,
                None,
                &stream,
                &stream,
            );
        }
    });
    let mut real = real(Some(skills::Places {
        folder: folder.clone(),
        off: root.join("off"),
        manage,
        store: false,
        addons: false,
        seen_more: false,
        desk_noticing: root.join("seen-activity.json"),
        link: None,
        lacked: Default::default(),
    }));
    let before = sent(&mut real)["data"]["skills"].as_array().unwrap().len();

    let core = asked(&mut real, "skills.remove", &json!({"name": "dance"}));
    assert_eq!(
        (&core["kind"], &core["status"], &core["error"]),
        (
            &json!("skills.remove"),
            &json!("failure"),
            &json!("dance is a core skill: it comes with the lamp, so it can't be removed")
        )
    );
    let trick = asked(&mut real, "skills.remove", &json!({"name": "../skills"}));
    assert_eq!(trick["error"], skills::NOT_A_NAME);
    assert!(folder.join("dance").exists());

    // The owner's yes to its camera, through the same helper, answered
    // with the page as it now is (#3504's piece C).
    let camera_of = |reply: &Value| {
        reply["data"]["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == "desk-tutor")
            .unwrap()["camera_allowed"]
            .clone()
    };
    assert_eq!(camera_of(&sent(&mut real)), json!(false));
    let yes = json!({"name": "desk-tutor", "allow": true});
    let camera = asked(&mut real, "skills.camera", &yes);
    assert_eq!(camera["status"], "success", "{camera}");
    assert_eq!(camera_of(&camera), json!(true));
    // The reply also says what was kept for that name (#4099)...
    assert_eq!(
        camera["data"]["camera"],
        json!({"name": "desk-tutor", "allowed": true})
    );
    // ...on the lamp or not yet: a yes before its install reads back, as
    // does its taking back, and neither has a row on the page.
    let ahead = json!({"name": "store-camera-skill", "allow": true});
    let given = asked(&mut real, "skills.camera", &ahead);
    assert_eq!(given["status"], "success", "{given}");
    assert_eq!(
        given["data"]["camera"],
        json!({"name": "store-camera-skill", "allowed": true})
    );
    let rows = given["data"]["skills"].as_array().unwrap();
    assert!(rows.iter().all(|row| row["name"] != "store-camera-skill"));
    let back = json!({"name": "store-camera-skill", "allow": false});
    let taken = asked(&mut real, "skills.camera", &back);
    assert_eq!(
        taken["data"]["camera"],
        json!({"name": "store-camera-skill", "allowed": false})
    );
    // A refusal keeps nothing and says no `camera`: V1's failure.
    let bad = asked(
        &mut real,
        "skills.camera",
        &json!({"name": "desk-tutor", "allow": "yes"}),
    );
    assert_eq!(bad["status"], "failure", "{bad}");
    assert_eq!(bad["error"], "allow must be true or false");
    assert!(
        bad.get("data")
            .is_none_or(|data| data.get("camera").is_none())
    );

    let removed = asked(&mut real, "skills.remove", &json!({"name": "desk-tutor"}));
    assert_eq!(
        (&removed["type"], &removed["kind"], &removed["status"]),
        (&json!("data"), &json!("skills.remove"), &json!("success")),
        "{removed}"
    );
    // The same reply as `skills.list`, field for field, without the skill.
    let reply = &removed["data"];
    let mut agreed: Vec<&str> = REPLY.iter().map(|(field, _)| *field).collect();
    agreed.sort();
    let mut got = fields_of(reply);
    got.sort();
    assert_eq!(got, agreed);
    assert_eq!(reply["version"], skills::VERSION);
    assert_eq!(reply, &sent(&mut real)["data"]);
    let rows = reply["skills"].as_array().unwrap();
    assert_eq!(rows.len(), before - 1);
    for row in rows {
        for (field, kinds) in SKILL {
            assert!(kinds.contains(&kind_of(&row[field])), "{field}: {row}");
        }
    }
    assert!(rows.iter().all(|row| row["name"] != "desk-tutor"));
    assert!(!folder.join("desk-tutor").exists());
    let again = asked(&mut real, "skills.remove", &json!({"name": "desk-tutor"}));
    assert_eq!(again["error"], "no skill desk-tutor on this lamp");
    let _ = fs::remove_dir_all(&root);
}

/// A skill put on from a package is listed with the package's `sha256`
/// beside its `version`, the two the Store's catalogue names (#2801), so
/// the app can tell it is the package the Store lists; the next version's
/// package replaces both. A core skill, and one put on from a folder, say
/// null.
#[test]
fn a_skill_from_a_package_is_listed_with_its_sha256_and_version() {
    use lamp_skills::package::{install, pack, sha256_hex};
    let root = PathBuf::from(format!("/tmp/lcsh-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let folder = root.join("skills");
    let ours = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    copied(&ours, &folder);
    let mut real = real(Some(skills::Places {
        folder: folder.clone(),
        off: root.join("off"),
        manage: root.join("m.sock"),
        store: false,
        addons: false,
        seen_more: false,
        desk_noticing: root.join("seen-activity.json"),
        link: None,
        lacked: Default::default(),
    }));
    let rows = |real: &mut Real| sent(real)["data"]["skills"].as_array().unwrap().clone();
    let tutor = |real: &mut Real| {
        rows(real)
            .into_iter()
            .find(|row| row["name"] == "desk-tutor")
            .unwrap()
    };
    // Copied in as folders: none says a package.
    assert!(rows(&mut real).iter().all(|row| row["sha256"].is_null()));

    // Put on from its package, as the manage helper puts one on.
    let first = pack(&folder.join("desk-tutor"), &root.join("one")).unwrap();
    install(&folder, None, &first).unwrap();
    let row = tutor(&mut real);
    assert_eq!(
        (&row["version"], &row["sha256"]),
        (
            &json!("1.0.0"),
            &json!(sha256_hex(&fs::read(&first).unwrap()))
        ),
        "{row}"
    );
    assert!(
        rows(&mut real)
            .iter()
            .filter(|row| row["name"] != "desk-tutor")
            .all(|row| row["sha256"].is_null())
    );

    // Its next version replaces it, with that package's sha256.
    let source = root.join("two").join("desk-tutor");
    copied(&ours.join("desk-tutor"), &source);
    let toml = fs::read_to_string(source.join("skill.toml")).unwrap();
    fs::write(
        source.join("skill.toml"),
        toml.replacen("version = \"1.0.0\"", "version = \"1.1.0\"", 1),
    )
    .unwrap();
    let next = pack(&source, &root.join("two")).unwrap();
    install(&folder, None, &next).unwrap();
    let row = tutor(&mut real);
    assert_eq!(
        (&row["version"], &row["sha256"]),
        (
            &json!("1.1.0"),
            &json!(sha256_hex(&fs::read(&next).unwrap()))
        ),
        "{row}"
    );

    // Put on again from a folder: no package, so none.
    install(&folder, None, &source).unwrap();
    assert!(tutor(&mut real)["sha256"].is_null());
    let _ = fs::remove_dir_all(&root);
}

/// #6543: the owner's seen_more yes copies the camera's. With
/// `LAMP_SEEN_MORE_DOINGS` off in lamp-cloud's unit the page is as before:
/// no row carries `seen_more_allowed`, `can` doesn't name
/// `skills.seen_more` and it is not answered. On, only the rows that name
/// `humans/doing_more` carry it, false until the owner says yes through
/// the manage helper, and the reply says what was kept; the rows are
/// otherwise the same bytes as with the switch off.
#[test]
fn the_seen_more_yes_is_on_the_page_only_with_its_switch_and_set_as_the_camera() {
    let root = PathBuf::from(format!("/tmp/lcsm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let folder = root.join("skills");
    copied(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills"),
        &folder,
    );
    let tired = folder.join("tired-glow");
    fs::create_dir_all(&tired).unwrap();
    fs::write(
        tired.join("SKILL.md"),
        "---\nname: tired-glow\ndescription: A warm light when you look tired.\n---\n",
    )
    .unwrap();
    fs::write(
        tired.join("skill.toml"),
        "[trigger]\ntopic = \"humans/doing_more\"\nfield = \"tired_seen\"\nabove = 0\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nlight = { colour = \"warm\" }\n\
         [permissions]\ntopics = [\"humans/doing_more\"]\nlight = true\n",
    )
    .unwrap();
    let manage = root.join("m.sock");
    let listener = UnixListener::bind(&manage).unwrap();
    let served = folder.clone();
    // The state folder one down, so the yeses' folder beside it is this test's own.
    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = lamp_skills::package::asked(
                &served,
                &served.join("no-made"),
                &state,
                lamp_skills::package::ASKED_LOCK_WAIT,
                None,
                None,
                &stream,
                &stream,
            );
        }
    });
    let places = |seen_more: bool| skills::Places {
        folder: folder.clone(),
        off: root.join("state").join("off"),
        manage: manage.clone(),
        store: false,
        addons: false,
        seen_more,
        desk_noticing: root.join("seen-activity.json"),
        link: None,
        lacked: Default::default(),
    };
    let mut off = real(Some(places(false)));
    let mut on = real(Some(places(true)));
    let rows = |page: &Value| page["data"]["skills"].as_array().unwrap().clone();
    let allowed = |page: &Value| {
        rows(page)
            .into_iter()
            .find(|row| row["name"] == "tired-glow")
            .unwrap()
            .get("seen_more_allowed")
            .cloned()
    };
    let without_field = |page: &Value| {
        let mut rows = rows(page);
        for row in &mut rows {
            row.as_object_mut().unwrap().remove("seen_more_allowed");
        }
        serde_json::to_string(&rows).unwrap()
    };

    // Off: as before.
    let listed = sent(&mut off);
    assert!(
        !listed.to_string().contains("seen_more_allowed"),
        "{listed}"
    );
    let can = lamp_cloud::answer::can(&off);
    assert!(can.contains(&"skills.camera") && !can.contains(&"skills.seen_more"));
    let refused = asked(
        &mut off,
        "skills.seen_more",
        &json!({"name": "tired-glow", "allow": true}),
    );
    assert_eq!(refused["error"], not_here("skills.seen_more"));
    assert!(!lamp_skills::consent::file(&root.join("state"), lamp_skills::SEEN_MORE_FILE).exists());

    // On: the one row that names the topic says no yes yet.
    let can_on = lamp_cloud::answer::can(&on);
    assert!(can_on.contains(&"skills.seen_more"));
    assert_eq!(
        can_on
            .iter()
            .filter(|kind| **kind != "skills.seen_more")
            .collect::<Vec<_>>(),
        can.iter().collect::<Vec<_>>(),
        "only the one kind more"
    );
    let page = sent(&mut on);
    assert_eq!(allowed(&page), Some(json!(false)));
    // The rows that carry it are those whose `[permissions] topics` name
    // `humans/doing_more`: tired-glow and the shipped skills that do (the
    // seen reactions, #7401), read from the folder the page lists, each
    // false with no yes given.
    let mut naming: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .filter(|entry| {
            let Ok(text) = fs::read_to_string(entry.path().join("skill.toml")) else {
                return false;
            };
            let table: toml::Table = text.parse().unwrap();
            table
                .get("permissions")
                .and_then(|permissions| permissions.get("topics"))
                .and_then(|topics| topics.as_array())
                .is_some_and(|topics| {
                    topics
                        .iter()
                        .any(|topic| topic.as_str() == Some("humans/doing_more"))
                })
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    naming.sort();
    assert!(naming.iter().any(|name| name == "tired-glow"), "{naming:?}");
    let mut carrying: Vec<String> = rows(&page)
        .iter()
        .filter(|row| row.get("seen_more_allowed").is_some())
        .map(|row| {
            assert_eq!(row["seen_more_allowed"], json!(false), "{row}");
            row["name"].as_str().unwrap().to_string()
        })
        .collect();
    carrying.sort();
    assert_eq!(carrying, naming, "only the rows that name the topic");
    assert_eq!(without_field(&page), without_field(&listed));

    // The yes given and taken back, as the camera's.
    let given = asked(
        &mut on,
        "skills.seen_more",
        &json!({"name": "tired-glow", "allow": true}),
    );
    assert_eq!(given["status"], "success", "{given}");
    assert_eq!(allowed(&given), Some(json!(true)));
    assert_eq!(
        given["data"]["seen_more"],
        json!({"name": "tired-glow", "allowed": true})
    );
    assert_eq!(
        fs::read_to_string(lamp_skills::consent::file(
            &root.join("state"),
            lamp_skills::SEEN_MORE_FILE
        ))
        .unwrap(),
        "tired-glow\n"
    );
    // The switch off, the page is still as before with the yes kept.
    let still = sent(&mut off);
    assert!(!still.to_string().contains("seen_more_allowed"));
    assert_eq!(without_field(&still), without_field(&listed));
    let back = asked(
        &mut on,
        "skills.seen_more",
        &json!({"name": "tired-glow", "allow": false}),
    );
    assert_eq!(allowed(&back), Some(json!(false)));
    assert_eq!(
        back["data"]["seen_more"],
        json!({"name": "tired-glow", "allowed": false})
    );
    let bad = asked(
        &mut on,
        "skills.seen_more",
        &json!({"name": "tired-glow", "allow": "yes"}),
    );
    assert_eq!(bad["error"], "allow must be true or false");

    // The owner's desk-noticing yes covers the four seen reactions (the
    // owner's call, 23 Nov on #7668): allowed while it stands, with no
    // seen_more line, as lamp-skills gives them the topic; tired-glow still
    // needs its own; taken back, the four are not allowed again.
    let four = lamp_skills::SEEN_PRODUCT;
    let allowed_of = |page: &Value, name: &str| {
        rows(page)
            .into_iter()
            .find(|row| row["name"] == name)
            .unwrap()
            .get("seen_more_allowed")
            .cloned()
    };
    let page = sent(&mut on);
    for name in four {
        assert_eq!(allowed_of(&page, name), Some(json!(false)), "{name}");
    }
    fs::write(
        root.join("seen-activity.json"),
        lamp_msgs::consent::bytes(lamp_msgs::consent::SEEN_ACTIVITY, 1, "app"),
    )
    .unwrap();
    let page = sent(&mut on);
    for name in four {
        assert_eq!(allowed_of(&page, name), Some(json!(true)), "{name}");
    }
    assert_eq!(
        allowed(&page),
        Some(json!(false)),
        "tired-glow needs its own"
    );
    assert!(
        !sent(&mut off).to_string().contains("seen_more_allowed"),
        "the switch off, as before"
    );
    fs::remove_file(root.join("seen-activity.json")).unwrap();
    let page = sent(&mut on);
    for name in four {
        assert_eq!(allowed_of(&page, name), Some(json!(false)), "{name}");
    }
    let _ = fs::remove_dir_all(&root);
}
