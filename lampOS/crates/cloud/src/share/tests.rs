use super::*;
use crate::skills::tests::{places, skill};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

const MADE: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\nbody = true";

thread_local! {
    /// The seam `packed_bytes` reads (#8629): set, the package `pack` wrote
    /// is gone before it is read back.
    pub(super) static TAR_GONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A Store on a local port that answers one request with `status` and
/// `body`, and hands back the request as it came: its first line, its
/// headers and its body.
fn store(status: u16, body: &'static str) -> (Store, mpsc::Receiver<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut read = Vec::new();
        let mut buf = [0u8; 65_536];
        let (head, length) = loop {
            let n = stream.read(&mut buf).unwrap();
            read.extend_from_slice(&buf[..n]);
            if let Some(end) = read.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&read[..end]).into_owned();
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        key.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                read.drain(..end + 4);
                break (head, length);
            }
        };
        while read.len() < length {
            let n = stream.read(&mut buf).unwrap();
            read.extend_from_slice(&buf[..n]);
        }
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        tx.send((head, read)).unwrap();
    });
    (
        Store {
            base,
            key: "k-secret".into(),
        },
        rx,
    )
}

/// The SHA-256 a preview of `name` gives, as the app sends it with Send.
fn previewed(places: &crate::skills::Places, name: &str, at: &str) -> String {
    let nowhere = Store {
        base: "http://127.0.0.1:9".into(),
        key: "k-secret".into(),
    };
    share(
        &nowhere,
        places,
        &json!({"name": name, "preview": true}),
        &scratch(at),
        "en",
    )
    .unwrap()["preview"]["sha256"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(format!("/tmp/lcsh-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_store_is_the_hosts_root_and_never_shows_its_key() {
    let account = |base: &str| Account {
        llm_base_url: base.into(),
        ..Default::default()
    };
    // A lamp's base, as setup keeps it: the routes sit at its host's root.
    let store = Store::of(&account("https://api.test/api/v1/ai/v1"), " k ").unwrap();
    assert_eq!(
        store.url("publish"),
        "https://api.test/api/v1/skills/publish"
    );
    assert_eq!(
        Store::of(&account("http://127.0.0.1:8080/api/v1/ai/v1/"), "k")
            .unwrap()
            .url("mine"),
        "http://127.0.0.1:8080/api/v1/skills/mine"
    );
    assert_eq!(Store::of(&account("not a url"), "k"), None);
    assert_eq!(store.key, "k");
    assert!(!format!("{store:?}").contains('k') || !format!("{store:?}").contains("\"k\""));
    assert!(format!("{store:?}").contains("<hidden>"));
    assert_eq!(Store::of(&account(""), "k"), None);
    assert_eq!(Store::of(&account("https://api.test/v1"), " "), None);
}

#[test]
fn an_author_is_a_first_name_on_one_line_or_none() {
    assert_eq!(author(&json!({})), Ok(None));
    assert_eq!(author(&json!({"author": "  "})), Ok(None));
    assert_eq!(author(&json!({"author": " Lan "})), Ok(Some("Lan".into())));
    assert_eq!(
        author(&json!({"author": "x".repeat(32)})),
        Ok(Some("x".repeat(32)))
    );
    for bad in [json!("x".repeat(33)), json!("Lan\nNguyen"), json!(7)] {
        assert_eq!(author(&json!({ "author": bad })), Err(BAD_AUTHOR.into()));
    }
}

#[test]
fn only_a_made_skill_that_is_on_can_be_shared() {
    let places = places("share-which");
    skill(&places, "water", "Water", "made: here\n", MADE);
    skill(&places, "tutor", "Desk tutor", "", MADE);
    skill(
        &places,
        "dance",
        "Dance",
        "",
        "kind = \"core\"\nversion = \"1.0.0\"\n[permissions]\nbody = true",
    );
    assert_eq!(
        made_here_and_on(&places, "water"),
        Ok(places.folder.join("water"))
    );
    assert_eq!(
        made_here_and_on(&places, "tutor"),
        Err(NOT_MADE_HERE.into())
    );
    assert_eq!(
        made_here_and_on(&places, "dance"),
        Err(NOT_MADE_HERE.into())
    );
    assert_eq!(
        made_here_and_on(&places, "nobody"),
        Err(crate::skills::NOT_A_NAME.into())
    );
    fs::write(&places.off, "water\n").unwrap();
    assert_eq!(made_here_and_on(&places, "water"), Err(NOT_ON.into()));
}

#[test]
fn the_package_is_the_skills_own_files_and_not_made_here_on_another_lamp() {
    let places = places("share-pack");
    skill(
        &places,
        "water",
        "Water",
        "made: here\nmade_by: app\n",
        MADE,
    );
    fs::write(places.folder.join("water/.package.json"), "{}").unwrap();
    let scratch = scratch("pack");
    let (file_name, tar) = pack(&places.folder.join("water"), &scratch).unwrap();
    assert_eq!(file_name, "water-1.0.0.tar");
    let at = scratch.join("read.tar");
    fs::write(&at, &tar).unwrap();
    let package = lamp_skills::package::read_package(&at).unwrap();
    fs::remove_file(&at).unwrap();
    assert_eq!(package.manifest.name, "water");
    assert_eq!(package.signature, None);
    let files: Vec<&String> = package.files.keys().collect();
    assert_eq!(files, ["SKILL.md", "skill.toml"]);
    let card = String::from_utf8(package.files["SKILL.md"].clone()).unwrap();
    assert!(!card.contains("made:"), "{card}");
    assert!(!card.contains("made_by"), "{card}");
    assert!(card.contains("name: water"), "{card}");
    // Nothing is left behind, and the lamp's own folder is untouched.
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
    assert!(
        fs::read_to_string(places.folder.join("water/SKILL.md"))
            .unwrap()
            .contains("made: here")
    );
}

#[test]
fn the_multipart_body_carries_the_file_and_the_author_when_given() {
    let (boundary, body) = multipart("water-1.0.0.tar", b"TAR", Some("Lan"), None, None);
    let text = String::from_utf8(body).unwrap();
    assert!(text.starts_with(&format!("--{boundary}\r\n")));
    assert!(text.contains("name=\"file\"; filename=\"water-1.0.0.tar\"\r\nContent-Type: application/x-tar\r\n\r\nTAR\r\n"));
    assert!(text.contains("name=\"author\"\r\n\r\nLan\r\n"));
    assert!(text.ends_with(&format!("--{boundary}--\r\n")));
    let (_, body) = multipart("w.tar", b"TAR", None, None, None);
    let text = String::from_utf8(body).unwrap();
    assert!(!text.contains("author") && !text.contains("made_with"));
    // A pushed skill says it was made with the SDK, beside the author.
    let (boundary, body) = multipart("w.tar", b"TAR", Some("Lan"), Some("sdk"), None);
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains("name=\"made_with\"\r\n\r\nsdk\r\n"));
    assert!(text.contains("name=\"author\"\r\n\r\nLan\r\n"));
    assert!(text.ends_with(&format!("--{boundary}--\r\n")));
}

#[test]
fn share_uploads_the_package_with_the_lamps_key_and_reads_back_pending() {
    let places = places("share-up");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let (store, seen) = store(
        201,
        r#"{"status":1,"data":{"id":"s1","name":"water","version":"1.0.0","review_status":"pending","owner":"x"}}"#,
    );
    let sent = share(
        &store,
        &places,
        &json!({"name": "water", "author": "Lan", "sha256": previewed(&places, "water", "up-seen")}),
        &scratch("up"),
        "en",
    )
    .unwrap();
    assert_eq!(
        sent,
        json!({"sent": {"id": "s1", "name": "water", "version": "1.0.0", "review_status": "pending"}})
    );
    let (head, body) = seen.recv().unwrap();
    assert!(
        head.starts_with("POST /api/v1/skills/publish HTTP/1.1"),
        "{head}"
    );
    let head = head.to_lowercase();
    assert!(head.contains("authorization: bearer k-secret"), "{head}");
    assert!(
        head.contains("content-type: multipart/form-data; boundary="),
        "{head}"
    );
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("filename=\"water-1.0.0.tar\""));
    assert!(body.contains("name=\"author\"\r\n\r\nLan\r\n"));
}

#[test]
fn the_stores_refusals_are_passed_on_in_plain_words_never_the_key() {
    assert_eq!(
        reason(401, b"{\"error\":\"bad key k-secret\"}"),
        UNKNOWN_LAMP
    );
    assert_eq!(
        reason(
            409,
            br#"{"status":0,"message":"Request failed","error_code":"skill_name_reserved","error_message":"that name is a built-in skill's"}"#
        ),
        "the Skills Store said: that name is a built-in skill's"
    );
    assert_eq!(
        reason(
            409,
            br#"{"status":0,"message":"Request failed","error_code":"skill_name_taken"}"#
        ),
        "the Skills Store said: skill_name_taken"
    );
    assert_eq!(
        reason(429, br#"{"error":"5 a day from one lamp"}"#),
        "the Skills Store said: 5 a day from one lamp"
    );
    assert_eq!(reason(400, b"not json"), "the Skills Store said no (400)");

    let places = places("share-no");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let (taken, _) = store(
        409,
        r#"{"status":0,"message":"Request failed","error_code":"skill_name_taken"}"#,
    );
    assert_eq!(
        share(
            &taken,
            &places,
            &json!({"name": "water", "sha256": previewed(&places, "water", "no-seen")}),
            &scratch("no"),
            "en"
        ),
        Err("the Skills Store said: skill_name_taken".into())
    );
    // A refusal the Store gives with a 200 and "status": 0 is one too.
    let (full, _) = store(
        200,
        r#"{"status":0,"message":"Request failed","error_message":"3 are waiting already"}"#,
    );
    assert_eq!(
        share(
            &full,
            &places,
            &json!({"name": "water", "sha256": previewed(&places, "water", "no2-seen")}),
            &scratch("no2"),
            "en"
        ),
        Err("the Skills Store said: 3 are waiting already".into())
    );
}

#[test]
fn shared_reads_mine_and_keeps_only_the_apps_fields() {
    let (store, seen) = store(
        200,
        r#"{"status":1,"data":{"data":[{"id":"s2","name":"a","version":"1.0.0","review_status":"rejected","review_note":"it names a person","owner_id":"o"},{"id":"s1","name":"b","review_status":"approved"},{"name":"no id"}],"total":3}}"#,
    );
    assert_eq!(
        shared(&store).unwrap(),
        json!({"shares": [
            {"id": "s2", "name": "a", "version": "1.0.0", "review_status": "rejected", "review_note": "it names a person"},
            {"id": "s1", "name": "b", "version": "", "review_status": "approved"},
        ]})
    );
    let (head, _) = seen.recv().unwrap();
    assert!(
        head.starts_with("GET /api/v1/skills/mine?limit=100 HTTP/1.1"),
        "{head}"
    );
    assert_eq!(
        rows(&json!([{"id": 3, "name": "c", "review_status": "pending"}]))[0]["id"],
        "3"
    );
}

#[test]
fn unshare_deletes_that_id_and_refuses_one_that_isnt() {
    let (store, seen) = store(200, r#"{"status":1,"data":null}"#);
    assert_eq!(
        unshare(&store, &json!({"id": "s-1_a"})),
        Ok(json!({"unshared": "s-1_a"}))
    );
    let (head, _) = seen.recv().unwrap();
    assert!(
        head.starts_with("DELETE /api/v1/skills/s-1_a HTTP/1.1"),
        "{head}"
    );
    for bad in [
        json!({}),
        json!({"id": ""}),
        json!({"id": "../mine"}),
        json!({"id": "x".repeat(65)}),
    ] {
        assert_eq!(unshare(&store, &bad), Err(BAD_ID.into()));
    }
}

#[test]
fn a_preview_shows_the_text_that_would_leave_and_sends_nothing() {
    let places = places("share-preview");
    skill(&places, "water", "Water", "made: here\n", MADE);
    // No Store at all: a preview never reaches one.
    let store = Store {
        base: "http://127.0.0.1:9".into(),
        key: "k-secret".into(),
    };
    let answer = share(
        &store,
        &places,
        &json!({"name": "water", "preview": true}),
        &scratch("preview"),
        "en",
    )
    .unwrap();
    let files = answer["preview"]["files"].as_array().unwrap();
    assert_eq!(answer["preview"]["name"], "water");
    let card = files
        .iter()
        .find(|file| file["path"] == "SKILL.md")
        .unwrap();
    assert!(!card["text"].as_str().unwrap().contains("made: here"));
    assert!(files.iter().any(|file| file["path"] == "skill.toml"));
    assert!(
        files
            .iter()
            .all(|file| !file["path"].as_str().unwrap().starts_with('.'))
    );
    assert_eq!(answer["preview"]["sha256"].as_str().unwrap().len(), 64);
}

/// The Reviewer-lead's P2 on #4948: the lamp sends only the bytes the owner
/// saw. A send with no SHA-256, or with the one of a skill since changed,
/// sends nothing; the same files give the same SHA-256 again.
#[test]
fn a_share_sends_only_the_package_its_preview_showed() {
    let places = places("share-seen");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let first = previewed(&places, "water", "seen-1");
    assert_eq!(first, previewed(&places, "water", "seen-2"));
    let (store, sent) = store(
        201,
        r#"{"status":1,"data":{"id":"s1","name":"water","version":"1.0.0","review_status":"pending"}}"#,
    );
    assert_eq!(
        share(
            &store,
            &places,
            &json!({"name": "water"}),
            &scratch("seen-none"),
            "en"
        ),
        Err(NOT_SEEN.into())
    );
    // Made again between the preview and Send: another package.
    let folder = places.folder.join("water");
    let toml = fs::read_to_string(folder.join("skill.toml")).unwrap();
    fs::write(folder.join("skill.toml"), format!("{toml}\n# changed\n")).unwrap();
    assert_eq!(
        share(
            &store,
            &places,
            &json!({"name": "water", "sha256": first}),
            &scratch("seen-stale"),
            "en"
        ),
        Err(CHANGED.into())
    );
    assert!(sent.try_recv().is_err(), "nothing was sent");
    let now = previewed(&places, "water", "seen-3");
    assert!(
        share(
            &store,
            &places,
            &json!({"name": "water", "sha256": now}),
            &scratch("seen-ok"),
            "en"
        )
        .unwrap()
        .get("sent")
        .is_some()
    );
}

/// Mobile's P2 on #4965: the skill made again while its preview is read.
/// The files shown and the SHA-256 come from one copy, so they describe the
/// same bytes, and a send of the skill as it is now is refused.
#[test]
fn a_preview_shows_and_hashes_one_copy_even_when_the_skill_changes_meanwhile() {
    let places = places("share-snapshot");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let folder = places.folder.join("water");
    let toml = fs::read_to_string(folder.join("skill.toml")).unwrap();
    let before = previewed(&places, "water", "snapshot-before");
    let (packed, files) = seen(&folder, &scratch("snapshot-seen"), || {
        fs::write(folder.join("skill.toml"), format!("{toml}\n# made again\n")).unwrap();
    })
    .unwrap();
    let sha256 = packed.unwrap();
    // Both from the copy taken before the change.
    assert_eq!(sha256, before);
    let shown = files
        .iter()
        .find(|file| file["path"] == "skill.toml")
        .and_then(|file| file["text"].as_str())
        .unwrap()
        .to_owned();
    assert_eq!(shown, toml);
    // The skill now is another package: a send of what was seen is refused.
    let (store, sent) = store(
        201,
        r#"{"status":1,"data":{"id":"s1","name":"water","version":"1.0.0","review_status":"pending"}}"#,
    );
    assert_eq!(
        share(
            &store,
            &places,
            &json!({"name": "water", "sha256": sha256}),
            &scratch("snapshot-send"),
            "en"
        ),
        Err(CHANGED.into())
    );
    assert!(sent.try_recv().is_err(), "nothing was sent");
}

#[test]
fn a_sent_answer_with_no_id_is_unread_not_sent() {
    let places = places("share-unread");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let (store, _) = store(201, r#"{"status":1,"data":{"name":"water"}}"#);
    assert_eq!(
        share(
            &store,
            &places,
            &json!({"name": "water", "sha256": previewed(&places, "water", "unread-seen")}),
            &scratch("unread"),
            "en"
        ),
        Err(UNREAD.into())
    );
}

/// A skill pushed from a computer, in the pushed folder beside the lamp's
/// own (`skills-dev`), with its `.pushed.json`.
fn pushed(places: &crate::skills::Places, name: &str, toml: &str) -> std::path::PathBuf {
    let dev = places.folder.with_file_name("skills-dev");
    fs::create_dir_all(&dev).unwrap();
    skill(
        &crate::skills::Places {
            folder: dev.clone(),
            ..places.clone()
        },
        name,
        "Wave",
        "",
        toml,
    );
    fs::write(
        dev.join(name).join(".pushed.json"),
        r#"{"computer":"laptop","client":"c_1","sha256":"ab","at_unix_ms":1}"#,
    )
    .unwrap();
    dev.join(name)
}

#[test]
fn a_pushed_skill_that_is_on_can_be_shared_and_a_held_or_off_one_cannot() {
    let places = places("share-pushed");
    let wave = pushed(&places, "wave", MADE);
    assert_eq!(shareable(&places, "wave"), Ok(wave.clone()));
    // Off: the owner turned it off.
    fs::write(&places.off, "wave\n").unwrap();
    assert_eq!(shareable(&places, "wave"), Err(NOT_ON.into()));
    fs::remove_file(&places.off).unwrap();
    // A skill that sees the picture is held until the owner says yes to it.
    let seen = pushed(
        &places,
        "watch",
        "format = 2\nkind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\nbody = true\ncamera = true",
    );
    assert_eq!(shareable(&places, "watch"), Err(PUSHED_HELD.into()));
    fs::write(
        places.folder.with_file_name("skills-dev").join(".yes.json"),
        r#"[{"name":"watch","client":"c_1","sha256":"ab"}]"#,
    )
    .unwrap();
    assert_eq!(shareable(&places, "watch"), Ok(seen));
    // The page's row and Share agree: Share takes exactly the pushed rows
    // that load, are on, and are not held for the picture.
    for row in crate::skills::pushed_rows(&places, crate::skills::read_off(&places.off).as_ref()) {
        assert_eq!(
            shareable(&places, &row.name).is_ok(),
            row.loads && row.off == Some(false) && row.camera_allowed != Some(false),
            "{}",
            row.name
        );
    }
    // A skill that is not in either folder is refused as before, and the
    // lamp's own installed skills still are.
    assert_eq!(
        shareable(&places, "nobody"),
        Err(crate::skills::NOT_A_NAME.into())
    );
    skill(&places, "tutor", "Desk tutor", "", MADE);
    assert_eq!(shareable(&places, "tutor"), Err(NOT_MADE_HERE.into()));
    // A name that is no skill's name never reaches a path.
    assert!(shareable(&places, "../skills").is_err());
    // A pushed folder that is a link to a folder elsewhere is no pushed
    // skill: nothing outside `skills-dev` is ever packed.
    let outside = places.folder.with_file_name("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::copy(wave.join("SKILL.md"), outside.join("SKILL.md")).unwrap();
    fs::copy(wave.join("skill.toml"), outside.join("skill.toml")).unwrap();
    fs::copy(wave.join(".pushed.json"), outside.join(".pushed.json")).unwrap();
    std::os::unix::fs::symlink(
        &outside,
        places.folder.with_file_name("skills-dev").join("linked"),
    )
    .unwrap();
    assert_eq!(
        shareable(&places, "linked"),
        Err(crate::skills::NOT_A_NAME.into())
    );
}

#[test]
fn a_pushed_skill_goes_with_made_with_sdk_and_a_made_one_does_not() {
    let places = places("share-made-with");
    pushed(&places, "wave", MADE);
    skill(&places, "water", "Water", "made: here\n", MADE);
    for (name, field) in [("wave", true), ("water", false)] {
        let (store, seen) = store(
            201,
            r#"{"status":1,"data":{"id":"s1","name":"x","version":"1.0.0","review_status":"pending","owner":"x"}}"#,
        );
        share(
            &store,
            &places,
            &json!({"name": name, "sha256": previewed(&places, name, "mw-seen")}),
            &scratch("mw"),
            "en",
        )
        .unwrap();
        let (_, body) = seen.recv().unwrap();
        let body = String::from_utf8_lossy(&body);
        assert_eq!(
            body.contains("name=\"made_with\"\r\n\r\nsdk\r\n"),
            field,
            "{name}"
        );
        // Whatever the skill's folder holds as dot files never travels.
        assert!(!body.contains(".pushed.json") && !body.contains(".yes.json"));
    }
}

// ---- who can see a shared skill (#5209) ----

/// [`store`] under a name a test's own `store` variable can't hide.
fn stored(status: u16, body: &'static str) -> (Store, mpsc::Receiver<(String, Vec<u8>)>) {
    store(status, body)
}

/// A Store nothing is ever sent to: a request that reached it would fail as
/// unreachable, so a test that gets a different answer proves nothing left.
fn nowhere() -> Store {
    Store {
        base: "http://127.0.0.1:9".into(),
        key: "k-secret".into(),
    }
}

#[test]
fn a_mode_is_one_of_the_three_exactly_or_none_or_refused() {
    assert_eq!(visibility(&json!({})), Ok(None));
    assert_eq!(visibility(&json!({"visibility": null})), Ok(None));
    for mode in ["public", "unlisted", "private"] {
        assert_eq!(visibility(&json!({"visibility": mode})), Ok(Some(mode)));
    }
    for bad in [
        json!("Private"),
        json!("PUBLIC"),
        json!(" private"),
        json!("secret"),
        json!(""),
        json!(1),
        json!(true),
        json!(["private"]),
    ] {
        assert_eq!(
            visibility(&json!({"visibility": bad})),
            Err(BAD_VISIBILITY.into()),
            "{bad}"
        );
    }
}

#[test]
fn the_multipart_body_carries_a_mode_only_when_one_is_named() {
    let (boundary, body) = multipart("w.tar", b"TAR", None, None, Some("private"));
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains("name=\"visibility\"\r\n\r\nprivate\r\n"));
    assert!(text.ends_with(&format!("--{boundary}--\r\n")));
    for none in [
        multipart("w.tar", b"TAR", None, None, None).1,
        multipart("w.tar", b"TAR", Some("Lan"), Some("sdk"), None).1,
    ] {
        assert!(!String::from_utf8(none).unwrap().contains("visibility"));
    }
}

#[test]
fn a_preview_says_the_mode_and_the_lamps_line_for_it_and_sends_nothing() {
    let places = places("share-vis-preview");
    skill(&places, "water", "Water", "made: here\n", MADE);
    // No mode named: none said, none picked for the owner.
    let preview = share(
        &nowhere(),
        &places,
        &json!({"name": "water", "preview": true}),
        &scratch("vis-none"),
        "ko",
    )
    .unwrap();
    assert_eq!(preview["preview"]["visibility"], Value::Null);
    assert!(preview["preview"].get("visibility_note").is_none());
    // Each mode named: the mode, and the line in the owner's language.
    for (mode, language) in [("private", "en"), ("unlisted", "vi"), ("public", "ja")] {
        let preview = share(
            &nowhere(),
            &places,
            &json!({"name": "water", "preview": true, "visibility": mode}),
            &scratch("vis-named"),
            language,
        )
        .unwrap();
        assert_eq!(preview["preview"]["visibility"], mode);
        assert_eq!(
            preview["preview"]["visibility_note"],
            visibility_note(mode, language)
        );
        assert!(preview["preview"]["sha256"].as_str().unwrap().len() == 64);
    }
    // A mode that is none of the three is refused on a preview too.
    assert_eq!(
        share(
            &nowhere(),
            &places,
            &json!({"name": "water", "preview": true, "visibility": "secret"}),
            &scratch("vis-bad-preview"),
            "en",
        ),
        Err(BAD_VISIBILITY.into())
    );
}

#[test]
fn every_mode_has_a_line_in_every_language_and_english_for_any_other() {
    let mut seen = std::collections::HashSet::new();
    for language in ["en", "vi", "ja", "zh", "ko", "fr", "da", "es"] {
        for mode in VISIBILITIES {
            let line = visibility_note(mode, language);
            assert!(!line.trim().is_empty(), "{language} {mode}");
            assert!(seen.insert(line), "{language} {mode} repeats a line");
            if language != "en" {
                assert_ne!(line, visibility_note(mode, "en"), "{language} {mode}");
            }
        }
    }
    assert_eq!(seen.len(), 24);
    for other in ["", "de", "EN", "ja_JP", "en_GB"] {
        for mode in VISIBILITIES {
            assert_eq!(visibility_note(mode, other), visibility_note(mode, "en"));
        }
    }
    // Where the skill goes, that it is checked and who can see it, in
    // English; private never says it stays on the lamp.
    let private = visibility_note("private", "en");
    assert!(private.contains("goes to the Store") && private.contains("checked"));
    assert!(private.contains("only you"));
    assert!(visibility_note("unlisted", "en").contains("anyone with its link"));
    assert!(visibility_note("public", "en").contains("everyone"));
}

#[test]
fn a_send_names_the_mode_only_when_one_was_named_and_passes_the_stores_words_on() {
    let places = places("share-vis-send");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let seen_sha = previewed(&places, "water", "vis-send-seen");

    // A mode named: it is uploaded, and the Store's line comes back with it
    // (beside the skill, as `data` carries it).
    let (store, seen) = stored(
        201,
        r#"{"status":1,"data":{"skill":{"id":"s1","name":"water","version":"1.0.0","review_status":"pending"},"visibility":"private","visibility_note":"Private: it goes to the Store."}}"#,
    );
    let sent = share(
        &store,
        &places,
        &json!({"name": "water", "sha256": seen_sha, "visibility": "private"}),
        &scratch("vis-send"),
        "en",
    )
    .unwrap();
    assert_eq!(sent["sent"]["visibility"], "private");
    assert_eq!(
        sent["sent"]["visibility_note"],
        "Private: it goes to the Store."
    );
    let (_, body) = seen.recv().unwrap();
    assert!(String::from_utf8_lossy(&body).contains("name=\"visibility\"\r\n\r\nprivate\r\n"));

    // The Store's words inside the skill are taken the same way.
    let (store, _) = stored(
        201,
        r#"{"status":1,"data":{"id":"s1","name":"water","version":"1.0.0","review_status":"pending","visibility":"unlisted","visibility_note":"Unlisted: by link."}}"#,
    );
    let sent = share(
        &store,
        &places,
        &json!({"name": "water", "sha256": previewed(&places, "water", "vis-send-seen2"), "visibility": "unlisted"}),
        &scratch("vis-send2"),
        "en",
    )
    .unwrap();
    assert_eq!(sent["sent"]["visibility"], "unlisted");
    assert_eq!(sent["sent"]["visibility_note"], "Unlisted: by link.");

    // No mode named: no field goes, so a new version keeps the owner's mode
    // at the Store, and nothing is said that the Store did not say.
    let (store, seen) = stored(
        201,
        r#"{"status":1,"data":{"id":"s1","name":"water","version":"1.0.1","review_status":"pending"}}"#,
    );
    let sent = share(
        &store,
        &places,
        &json!({"name": "water", "sha256": previewed(&places, "water", "vis-send-seen3")}),
        &scratch("vis-send3"),
        "en",
    )
    .unwrap();
    assert!(sent["sent"].get("visibility").is_none());
    assert!(sent["sent"].get("visibility_note").is_none());
    let (_, body) = seen.recv().unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("visibility"));

    // A mode that is none of the three never reaches the Store.
    assert_eq!(
        share(
            &nowhere(),
            &places,
            &json!({"name": "water", "sha256": previewed(&places, "water", "vis-send-seen4"), "visibility": "Private"}),
            &scratch("vis-send4"),
            "en",
        ),
        Err(BAD_VISIBILITY.into())
    );
}

#[test]
fn a_mode_is_changed_later_with_a_put_and_the_stores_refusals_are_told() {
    let (store, seen) = stored(
        200,
        r#"{"status":1,"data":{"id":"s1","visibility":"private","visibility_note":"Private: only you."}}"#,
    );
    assert_eq!(
        set_visibility(&store, &json!({"id": "s1", "visibility": "private"})),
        Ok(
            json!({"visibility": {"id": "s1", "visibility": "private", "visibility_note": "Private: only you."}})
        )
    );
    let (head, body) = seen.recv().unwrap();
    assert!(
        head.starts_with("PUT /api/v1/skills/s1/visibility HTTP/1.1"),
        "{head}"
    );
    let head = head.to_lowercase();
    assert!(head.contains("authorization: bearer k-secret"), "{head}");
    assert!(head.contains("content-type: application/json"), "{head}");
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"visibility": "private"})
    );

    // The Store says nothing of the mode: the one asked for is told.
    let (store, _) = stored(200, r#"{"status":1,"data":null}"#);
    assert_eq!(
        set_visibility(&store, &json!({"id": "s-1_a", "visibility": "unlisted"})),
        Ok(json!({"visibility": {"id": "s-1_a", "visibility": "unlisted"}}))
    );

    // Someone else's skill, or none: the Store's word, plainly.
    let (store, _) = stored(
        404,
        r#"{"status":0,"message":"Request failed","error_code":"skill_not_found"}"#,
    );
    assert_eq!(
        set_visibility(&store, &json!({"id": "gone", "visibility": "public"})),
        Err("the Skills Store said: skill_not_found".into())
    );

    // A bad id, no mode or a bad one: refused before anything is sent.
    for (bad, why) in [
        (json!({"visibility": "private"}), BAD_ID),
        (json!({"id": "../x", "visibility": "private"}), BAD_ID),
        (json!({"id": "s1"}), NO_VISIBILITY),
        (json!({"id": "s1", "visibility": null}), NO_VISIBILITY),
        (json!({"id": "s1", "visibility": "secret"}), BAD_VISIBILITY),
    ] {
        assert_eq!(set_visibility(&nowhere(), &bad), Err(why.into()), "{bad}");
    }
}

#[test]
fn shared_keeps_the_stores_mode_and_line_when_it_says_them_and_drops_none() {
    let (store, _) = stored(
        200,
        r#"{"status":1,"data":{"data":[{"id":"s2","name":"a","version":"1.0.0","review_status":"approved","visibility":"private","visibility_note":"Private: only you.","owner_id":"o"},{"id":"s1","name":"b","review_status":"approved"}],"total":2}}"#,
    );
    let shares = shared(&store).unwrap();
    assert_eq!(shares["shares"][0]["visibility"], "private");
    assert_eq!(shares["shares"][0]["visibility_note"], "Private: only you.");
    assert!(shares["shares"][0].get("owner_id").is_none());
    assert!(shares["shares"][1].get("visibility").is_none());
    assert!(shares["shares"][1].get("visibility_note").is_none());
}

#[test]
fn the_share_kinds_are_the_four_and_visibility_is_the_one_that_says_the_field_is_taken() {
    assert_eq!(
        KINDS,
        [
            "skills.share",
            "skills.shared",
            "skills.unshare",
            "skills.visibility"
        ]
    );
}

/// #8610, El's P2.2 and the first builder's call 2 on #8688: a skill made
/// with code and kept before #8651 that a trigger starts and whose code
/// would speak still runs, but its preview and its send are refused in the
/// owner's plain line, never the agent's repair text; the same skill
/// told-only previews.
#[test]
fn a_kept_trigger_skill_that_would_speak_is_refused_in_a_plain_line() {
    lamp_skills::task::set_made_here(Some(true));
    let places = places("share-told-only");
    let timed = |name: &str, grants: &str| {
        let dir = places.folder.join(name);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: Today's news.\nmade: here\n---\n\n# News\n\nMore.\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("skill.toml"),
            format!(
                "version = \"1.0.0\"\ngrants = {grants}\n[trigger]\n\
                 topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
                 [ask]\npolicy = \"nudge\"\n[permissions]\ntopics = [\"voice/state\"]\n\
                 [[do]]\ntask = {{ task = \"Sum up today's news\", run = \"scripts/main.py\" }}\n"
            ),
        )
        .unwrap();
        fs::write(dir.join("scripts/main.py"), "print('news')\n").unwrap();
        // Kept by the manage helper as a made package, not from the Store.
        fs::write(
            dir.join(lamp_skills::package::INSTALLED_FROM),
            serde_json::to_vec(&lamp_skills::package::Installed {
                sha256: "ab".repeat(32),
                manifest: lamp_skills::package::Manifest {
                    format: lamp_skills::package::FORMAT,
                    name: name.into(),
                    version: "1.0.0".into(),
                    files: Vec::new(),
                },
                from_store: false,
            })
            .unwrap(),
        )
        .unwrap();
        dir
    };
    let speaks = timed("speaks", r#"["speak"]"#);
    timed("told", r#"["volume"]"#);
    let (store, sent) = store(201, r#"{"status":1,"data":{"id":"s1"}}"#);
    for (at, data) in [
        ("preview", json!({"name": "speaks", "preview": true})),
        ("send", json!({"name": "speaks", "sha256": "ab".repeat(32)})),
    ] {
        let refused = share(
            &store,
            &places,
            &data,
            &scratch(&format!("told-{at}")),
            "en",
        );
        assert_eq!(refused, Err(SPEAKS_ON_ITS_OWN.into()), "{at}");
        // In Vietnamese for a Vietnamese owner (El's P3 on #8688).
        let refused = share(
            &store,
            &places,
            &data,
            &scratch(&format!("told-{at}-vi")),
            "vi",
        );
        assert_eq!(refused, Err(SPEAKS_ON_ITS_OWN_VI.into()), "{at} vi");
    }
    assert!(sent.try_recv().is_err(), "nothing was sent");
    // The repair text stays the agent's, from `lamp-skills pack` itself.
    let why = lamp_skills::package::pack(&speaks, &scratch("told-agent").join("out")).unwrap_err();
    assert!(
        why.contains(lamp_voice::made_skill::TOLD_ONLY_SHAPE),
        "{why}"
    );
    assert_eq!(previewed(&places, "told", "told-ok").len(), 64);
    lamp_skills::task::set_made_here(None);
}

/// #8629 (the owner on lamp-9adf: a voice-made skill's files read "not
/// packed: skill.toml needs a trigger or a tool"): a preview answers from
/// the files as they are, so a made skill started only by its own words
/// (`asks`, no trigger, no tool) previews its files; the Store's pack
/// check is not the preview's. Its package can't be made, so the preview
/// says why in `pack_refused` with no `sha256`, and a send still refuses.
#[test]
fn a_preview_of_a_made_skill_started_by_its_words_shows_its_files_and_the_send_still_refuses() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let places = places("share-asks");
    let dir = places.folder.join("brief");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        "---\nname: brief\ndescription: Counts the day's briefs.\nmade: here\n---\n\n# Daily brief count\n",
    )
    .unwrap();
    let toml = "kind = \"installable\"\nversion = \"1.0.0\"\nasks = [\"daily brief count\"]\n\
                [permissions]\nlight = true\n[[do]]\nlight = { colour = \"warm\" }\n";
    fs::write(dir.join("skill.toml"), toml).unwrap();
    let preview = share(
        &nowhere(),
        &places,
        &json!({"name": "brief", "preview": true}),
        &scratch("asks-preview"),
        "en",
    )
    .unwrap();
    let files = preview["preview"]["files"].as_array().unwrap();
    assert_eq!(
        files
            .iter()
            .map(|file| file["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["SKILL.md", "skill.toml"]
    );
    assert_eq!(files[1]["text"], toml);
    assert!(!files[0]["text"].as_str().unwrap().contains("made: here"));
    assert_eq!(preview["preview"]["sha256"], Value::Null);
    assert!(
        preview["preview"]["pack_refused"]
            .as_str()
            .unwrap()
            .contains("needs a trigger or a tool"),
        "{preview}"
    );
    // A send is the Store's packing: still refused, and nothing sent.
    let (store, sent) = store(201, r#"{"status":1,"data":{"id":"s1"}}"#);
    let refused = share(
        &store,
        &places,
        &json!({"name": "brief", "sha256": "ab".repeat(32)}),
        &scratch("asks-send"),
        "en",
    )
    .unwrap_err();
    assert!(refused.starts_with("not packed:"), "{refused}");
    assert!(sent.try_recv().is_err(), "nothing was sent");
    lamp_voice::made_skill::set_asks_here(None);
}

/// The Reviewer-lead on #8670 (27 Nov): a package the packer wrote that
/// can't be read back is an error of its own, as the send's read of it is,
/// never the packer's refusal: the preview fails, with no `pack_refused`.
#[test]
fn a_preview_whose_package_cant_be_read_back_fails_and_is_never_pack_refused() {
    let places = places("share-tar-gone");
    skill(&places, "water", "Water", "made: here\n", MADE);
    let preview = |at: &str| {
        share(
            &nowhere(),
            &places,
            &json!({"name": "water", "preview": true}),
            &scratch(at),
            "en",
        )
    };
    TAR_GONE.with(|gone| gone.set(true));
    let gone = preview("tar-gone");
    TAR_GONE.with(|gone| gone.set(false));
    let Err(why) = gone else {
        panic!("a preview whose package wasn't read back answered: {gone:?}");
    };
    assert!(why.starts_with("the package: "), "{why}");
    // Read back, the same skill's preview names its package.
    assert_eq!(
        preview("tar-read").unwrap()["preview"]["sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
}

/// A made skill started only by its own words, as #8629's (no trigger, no
/// tool): the packer refuses its copy, which is made here no more.
const ASKS_ONLY: &str = "kind = \"installable\"\nversion = \"1.0.0\"\nasks = [\"daily brief count\"]\n\
                         [permissions]\nlight = true\n[[do]]\nlight = { colour = \"warm\" }\n";

/// Twelve's P3 on #8670 (27 Nov): `pack_refused` follows the asker's
/// language as the told-only line does: a Vietnamese ask reads why in
/// Vietnamese; an English one, or one in any other language, the packer's
/// line as before. The files and `"sha256": null` either way.
#[test]
fn a_preview_says_pack_refused_in_vietnamese_for_vi_and_the_packers_line_otherwise() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let places = places("share-asks-vi");
    let dir = places.folder.join("brief");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        "---\nname: brief\ndescription: Counts the day's briefs.\nmade: here\n---\n\n# Daily brief count\n",
    )
    .unwrap();
    fs::write(dir.join("skill.toml"), ASKS_ONLY).unwrap();
    let preview = |language: &str| {
        share(
            &nowhere(),
            &places,
            &json!({"name": "brief", "preview": true}),
            &scratch(&format!("asks-{language}")),
            language,
        )
        .unwrap()["preview"]
            .clone()
    };
    let vi = preview("vi");
    assert_eq!(
        vi["pack_refused"],
        "chưa đóng gói được: skill.toml cần một trigger hoặc một tool, và ít nhất một [[do]]",
        "{vi}"
    );
    assert_eq!(vi["sha256"], Value::Null);
    assert_eq!(vi["files"].as_array().unwrap().len(), 2);
    for language in ["en", "ja", "fr", "da", "es", "xx"] {
        let other = preview(language);
        assert_eq!(
            other["pack_refused"],
            "not packed: skill.toml needs a trigger or a tool, and at least one [[do]]",
            "{language}"
        );
        assert_eq!(other["sha256"], Value::Null);
    }
    lamp_voice::made_skill::set_asks_here(None);
}

/// A skill folder `name` under `root`, made here, with `toml` and the files
/// `more` beside it.
fn made(root: &Path, name: &str, toml: &str, more: &[(&str, &str)]) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: What {name} does.\nmade: here\n---\n\n# {name}\n"),
    )
    .unwrap();
    fs::write(dir.join("skill.toml"), toml).unwrap();
    for (path, text) in more {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

/// Every refusal the packer (`lamp_skills::package::pack`) gives a
/// preview's copy (#8629), as the line given, the English it must be and
/// its Vietnamese. The packer's own line wherever a folder makes it; else
/// the line as `package.rs` words it, with a path or a system error made
/// up where it names one. `at` keeps each caller's folders apart.
fn refusals(at: &str) -> Vec<(String, &'static str, &'static str)> {
    let root = scratch(at);
    let packable = |name: &str| {
        format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\ntool = \"{}\"\n[permissions]\nbody = true\n\
             [[do]]\nbody = {{ gesture = \"stretching\" }}\n",
            name.replace('-', "_")
        )
    };
    let refused_with = |dir: PathBuf, copied: &dyn Fn(&Path)| {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let scratch = scratch(&format!("{at}-{name}"));
        let copy = scratch
            .join(format!("lamp-seen-{}", std::process::id()))
            .join("skill")
            .join(&name);
        let (packed, _) = seen(&dir, &scratch, || copied(&copy)).unwrap();
        packed.unwrap_err()
    };
    let refused = |dir: PathBuf| refused_with(dir, &|_| {});
    let made_by_words = made(&root, "brief", ASKS_ONLY, &[]);
    let words_and_trigger = made(
        &root,
        "brief-timed",
        "kind = \"installable\"\nversion = \"1.0.0\"\nasks = [\"daily brief count\"]\n\
         [trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
         [ask]\npolicy = \"nudge\"\n[permissions]\ntopics = [\"voice/state\"]\nlight = true\n\
         [[do]]\nlight = { colour = \"warm\" }\n",
        &[],
    );
    let read_ordered = made(
        &root,
        "latest-files",
        "version = \"1.0.0\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\n\
         equals = \"resting\"\n[ask]\npolicy = \"nudge\"\n[permissions]\n\
         topics = [\"voice/state\"]\nspeak = true\nservices = { google_drive = \"read\" }\n\
         [[do]]\nread = { service = \"google_drive\", what = \"files\", \
         query = \"order by modifiedTime desc\", count = 3 }\n",
        &[],
    );
    let air = |say: &str| {
        format!(
            "[permissions]\ntopics = [\"air/state\"]\nspeak = true\n[ask]\npolicy = \"moment\"\n\
             [trigger]\ntopic = \"air/state\"\nfield = \"pm2_5\"\nabove = 1\n[[do]]\nsay = {say}\n"
        )
    };
    let count_said = made(&root, "air-said", &air(r#""It is {pm2_5}.""#), &[]);
    let braces = made(
        &root,
        "air-braces",
        &air(r#"{ note = "Take {a short break}." }"#),
        &[],
    );
    let long_task = made(
        &root,
        "photo-booth",
        &format!(
            "version = \"1.0.0\"\ngrants = [\"camera\", \"light\"]\ntool = \"photo_booth\"\n\
             [permissions]\nlight = true\nspeak = true\n[[do]]\nlight = {{ colour = \"warm\" }}\n\
             [[do]]\nsay = \"Say cheese.\"\n[[do]]\ntask = {{ task = \"{}\", run = \"scripts/main.py\" }}\n",
            "é".repeat(121)
        ),
        &[("scripts/main.py", "print('cheese')\n")],
    );
    let core = made(
        &root,
        "core-one",
        &packable("core-one").replace("installable", "core"),
        &[],
    );
    let unversioned = made(
        &root,
        "unversioned",
        &packable("unversioned").replace("version = \"1.0.0\"\n", ""),
        &[],
    );
    let with_run_py = made(
        &root,
        "with-run-py",
        &packable("with-run-py"),
        &[("run.py", "print('hi')\n")],
    );
    let spaced = made(
        &root,
        "spaced",
        &packable("spaced"),
        &[("my notes.md", "notes\n")],
    );
    let linked = made(&root, "linked", &packable("linked"), &[]);
    let crowded = made(&root, "crowded", &packable("crowded"), &[]);
    for n in 0..lamp_skills::package::MOST_FILES {
        fs::write(crowded.join(format!("f{n}.md")), "x").unwrap();
    }
    vec![
        (
            refused(made_by_words),
            "not packed: skill.toml needs a trigger or a tool, and at least one [[do]]",
            "chưa đóng gói được: skill.toml cần một trigger hoặc một tool, và ít nhất một [[do]]",
        ),
        (
            refused(words_and_trigger),
            "not packed: asks are the phrases that call the skill's tool with nothing: a skill with a tool and no choice or flag",
            "chưa đóng gói được: asks là những câu gọi tool của kỹ năng mà không kèm gì: chỉ dành cho kỹ năng có tool, không có choice hay flag",
        ),
        (
            refused(read_ordered),
            "not packed: read: query is only words to search for, never an order or \"latest\": files and mail come newest first, so leave query out to read the latest",
            "chưa đóng gói được: read: query chỉ là những từ để tìm, không bao giờ là một yêu cầu sắp xếp hay \"latest\": tệp và thư luôn đến theo thứ tự mới nhất trước, nên hãy bỏ query để đọc những mục mới nhất",
        ),
        (
            refused(count_said),
            "not packed: a {field} is filled in a note only: say = { note = \"... {field} ...\" }",
            "chưa đóng gói được: một {field} chỉ được điền trong note: say = { note = \"... {field} ...\" }",
        ),
        (
            refused(braces),
            "not packed: a note's braces are one {field} that every trigger running it tests as a number with above, below or rise; any other brace is said as written",
            "chưa đóng gói được: dấu ngoặc nhọn trong note chỉ là một {field} mà mọi trigger chạy nó đều kiểm tra như một số bằng above, below hoặc rise; mọi dấu ngoặc nhọn khác được nói nguyên văn",
        ),
        (
            refused(long_task),
            "not packed: a task's words: one plain sentence of at most 120 characters, read back whole to the owner for their yes",
            "chưa đóng gói được: lời của một task: một câu đơn giản, tối đa 120 ký tự, được đọc lại trọn vẹn cho chủ đèn để họ đồng ý",
        ),
        (
            refused(core),
            "not packed: core-one is a core skill: it comes with the lamp (lamp-update install), never as a package",
            "chưa đóng gói được: core-one là kỹ năng lõi: nó đi kèm với đèn (lamp-update install), không bao giờ là một gói",
        ),
        (
            refused(unversioned),
            "not packed: unversioned's skill.toml says no version: a package carries one, as version = \"1.0.0\"",
            "chưa đóng gói được: skill.toml của unversioned không ghi phiên bản: một gói phải có phiên bản, như version = \"1.0.0\"",
        ),
        // The loader's own reason, kept: its words are the loader's.
        (
            refused(with_run_py),
            "not packed: run.py is not run yet: a skill with one is not loaded",
            "chưa đóng gói được: run.py is not run yet: a skill with one is not loaded",
        ),
        (
            "not packed: skill.toml: Permission denied (os error 13)".to_owned(),
            "not packed: skill.toml: Permission denied (os error 13)",
            "chưa đóng gói được: skill.toml: Permission denied (os error 13)",
        ),
        (
            "/tmp/lamp-seen-1/skill/water/caf\u{fffd}.md: a name that is not UTF-8".to_owned(),
            "/tmp/lamp-seen-1/skill/water/caf\u{fffd}.md: a name that is not UTF-8",
            "/tmp/lamp-seen-1/skill/water/caf\u{fffd}.md: tên không phải UTF-8",
        ),
        (
            refused_with(linked, &|copy| {
                std::os::unix::fs::symlink("SKILL.md", copy.join("link.md")).unwrap()
            }),
            "link.md: a link: a skill is plain files and folders",
            "link.md: là một liên kết: kỹ năng chỉ gồm tệp và thư mục thường",
        ),
        (
            refused(spaced),
            "\"my notes.md\": a skill's paths are at most 4 parts of letters, digits, -, _ and ., none beginning with a dot",
            "\"my notes.md\": đường dẫn trong kỹ năng có tối đa 4 phần, gồm chữ cái, chữ số, -, _ và ., không phần nào bắt đầu bằng dấu chấm",
        ),
        (
            "fifo: not a plain file".to_owned(),
            "fifo: not a plain file",
            "fifo: không phải tệp thường",
        ),
        (
            "SKILL.md: changed while it was read: not the file its folder listed".to_owned(),
            "SKILL.md: changed while it was read: not the file its folder listed",
            "SKILL.md: đã thay đổi trong lúc đọc: không còn là tệp mà thư mục của nó đã liệt kê",
        ),
        (
            refused(crowded),
            "more than 512 files or 16777216 bytes: too big for a skill",
            "hơn 512 tệp hoặc 16777216 byte: quá lớn cho một kỹ năng",
        ),
        // The reader's reason after it, kept.
        (
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: packed, then not read back: not a tar: unexpected end of file".to_owned(),
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: packed, then not read back: not a tar: unexpected end of file",
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: đã đóng gói, rồi không đọc lại được: not a tar: unexpected end of file",
        ),
        // Kept too when it ends as a path's line does (`read_package`'s
        // own "not a plain file"): the read back is told first.
        (
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: packed, then not read back: not a plain file".to_owned(),
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: packed, then not read back: not a plain file",
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: đã đóng gói, rồi không đọc lại được: not a plain file",
        ),
        // A path and the system's error, or the system's error alone: no
        // words of the packer's, so the same in every language.
        (
            "/tmp/lamp-seen-1/skill/water: Permission denied (os error 13)".to_owned(),
            "/tmp/lamp-seen-1/skill/water: Permission denied (os error 13)",
            "/tmp/lamp-seen-1/skill/water: Permission denied (os error 13)",
        ),
        (
            "SKILL.md: Permission denied (os error 13)".to_owned(),
            "SKILL.md: Permission denied (os error 13)",
            "SKILL.md: Permission denied (os error 13)",
        ),
        (
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: No space left on device (os error 28)".to_owned(),
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: No space left on device (os error 28)",
            "/tmp/lamp-seen-1/out/water-1.0.0.tar: No space left on device (os error 28)",
        ),
        (
            "No space left on device (os error 28)".to_owned(),
            "No space left on device (os error 28)",
            "No space left on device (os error 28)",
        ),
    ]
}

/// Twelve's P3 on #8670 (27 Nov): every refusal the packer gives a
/// preview's copy is said in Vietnamese for `vi`, with what it names (a
/// skill's name, a path, the loader's or the system's own words) kept as
/// the packer said it; for any other language, as the packer said it.
#[test]
fn every_pack_refusal_is_in_vietnamese_for_vi_with_what_it_names_kept() {
    let mut wrong = Vec::new();
    for (line, english, vietnamese) in refusals("refusals-said") {
        if line != english {
            wrong.push(format!("the packer said {line:?}, not {english:?}"));
        }
        let said = pack_refused_in(line.clone(), "vi");
        if said != vietnamese {
            wrong.push(format!("vi: {said:?}, not {vietnamese:?}"));
        }
        for language in ["en", "ja", "zh", "ko", "fr", "da", "es", "xx"] {
            let said = pack_refused_in(line.clone(), language);
            if said != line {
                wrong.push(format!("{language}: {said:?}, not {line:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each Vietnamese refusal names what its English names, as many times
/// (`{}`), and each is met by one of the packer's refusals above.
#[test]
fn each_vietnamese_pack_refusal_keeps_what_its_english_names_and_is_met() {
    let met = refusals("refusals-met");
    for (english, vietnamese) in PACK_REFUSED_VI {
        assert_eq!(
            english.matches("{}").count(),
            vietnamese.matches("{}").count(),
            "{english}"
        );
        assert!(
            met.iter()
                .any(|(line, _, _)| reworded(line, english, vietnamese).is_some()),
            "no refusal meets {english:?}"
        );
    }
}
