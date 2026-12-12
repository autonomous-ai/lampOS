//! A skill made by voice (#1685, `lamp_voice::made_skill`), checked by the
//! real `lamp-skills pack`, the checker an install uses (#1698): what passes
//! is packed and kept in a 0700 folder with its SHA-256, at most five;
//! what does more than it declares, or more than a made skill may, is not.
use lamp_skills::package::{self, asked as asked_helper, install_made, install_made_at};
use lamp_voice::made_skill::{
    Asked, GOES_ON_WITHIN, KEPT_MOST, Keeping, Made, goes_on, keep, keep_asked,
};
use sha2::{Digest, Sha256};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const TOML: &str = r#"kind = "installable"
version = "1.0.0"
needs = ["light"]

[permissions]
topics = ["voice/state"]
light = true

[trigger]
topic = "voice/state"
field = "state"
equals = "resting"
cooldown = "12h"
during = { from = "22:00", to = "22:30" }

[ask]
policy = "nudge"

[[do]]
light = { dim = 1 }
"#;

fn card(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: Dims the light a shade at 10 pm.\n---\n\n# Evening dim\n\nAt ten it dims the light a shade.\n"
    )
}

fn answer(toml: &str, name: &str) -> String {
    format!(
        "Here is the skill.\n\n```toml skill.toml\n{toml}```\n\n```markdown SKILL.md\n{}```\n",
        card(name)
    )
}

fn keeping(dir: &Path) -> Keeping {
    Keeping {
        directory: dir.join("made"),
        program: env!("CARGO_BIN_EXE_lamp-skills").into(),
        manage: dir.join("manage.sock"),
        installed: dir.join("skills"),
    }
}

/// Now, as the manage helper reads its clock.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// The voice has just marked the made skill `sha256` to go on, as it does
/// right before it asks the helper.
fn mark(keeping: &Keeping, sha256: &str) {
    goes_on(&keeping.directory, sha256, now_ms()).unwrap();
}

fn tars(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".tar"))
        .collect();
    names.sort();
    names
}

/// The skill passes the cap and the checker: packed, kept in the voice's
/// own 0700 folder by its SHA-256, marked `made: here`, with what it uses.
#[test]
fn a_skill_made_by_voice_is_checked_packed_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let made: Made = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    assert_eq!(
        (made.name.as_str(), made.version.as_str()),
        ("evening-dim", "1.0.0")
    );
    // Said from its skill.toml, not the card's words (#5041).
    assert_eq!(
        made.description,
        "When the lamp goes quiet, between 22:00 and 22:30, it dims the light a step, at most \
         once every 12 hours. It starts on its own, at most 3 times a day, one an hour with the \
         lamp's other nudges, never from 22:00 to 08:00, and rests till morning if ignored twice."
    );
    assert_eq!(made.uses.spoken(), "its light and whether it is talking");
    let bytes = fs::read(&made.package).unwrap();
    let sha: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(made.sha256, sha);
    assert!(
        String::from_utf8_lossy(&bytes).contains("made: here"),
        "the card in the package says it was made here"
    );
    let mode = fs::metadata(&keeping.directory)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(tars(&keeping.directory).len(), 1);
    // Nothing is left beside it, and nothing went into a skills folder.
    let left: Vec<_> = fs::read_dir(&keeping.directory)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with(".making"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // The same hand-over again: the kept one.
    let again = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    assert_eq!(again, made);
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// What the checker refuses is not kept: a step the skill's permissions
/// don't give (a gesture, with only the light), as an install would refuse
/// it. What the cap refuses never reaches the checker, and what can't
/// apply is taken out first.
#[test]
fn a_made_skill_that_does_more_than_it_declares_or_may_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let gesture = TOML.replace(
        "light = { dim = 1 }",
        "light = { dim = 1 }\nbody = { gesture = \"curious\" }",
    );
    let refused = keep(&answer(&gesture, "evening-dim"), false, "s1:8:1", &keeping).unwrap_err();
    assert_eq!(refused.0, lamp_voice::made_skill::NOT_PASSED);
    // The check's own lines come back for a repair (#2813 piece 2).
    assert!(refused.1.is_some_and(|lines| !lines.is_empty()));
    let speaking = TOML.replace("light = true\n", "light = true\nspeak = true\n");
    // Its voice asked with nothing said is taken out before the cap
    // (lamp-74ff, 11 Nov 09:48), never refused: kept, and it never speaks.
    let elsewhere = tempfile::tempdir().unwrap();
    let made = keep(
        &answer(&speaking, "evening-dim"),
        false,
        "s1:9:1",
        &self::keeping(elsewhere.path()),
    )
    .unwrap();
    assert!(!made.uses.speak && made.uses.light);
    assert!(tars(&keeping.directory).is_empty());
    // A say step, its voice asked for (#6062): its exact words. Its pace is
    // set, never refused: on the lamp's resting its window is narrowed to
    // the day's hours, its 12 h cooldown kept. The checker takes it, and
    // it is kept, said plainly with the words quoted.
    let saying = speaking
        .replace(
            "light = { dim = 1 }",
            "light = { dim = 1 }\n\n[[do]]\nsay = { text = \"Good night, sleep well.\" }",
        )
        .replace(
            "from = \"22:00\", to = \"22:30\"",
            "from = \"21:30\", to = \"22:30\"",
        );
    let made = keep(&answer(&saying, "night-word"), false, "s1:10:1", &keeping).unwrap();
    assert!(made.uses.speak && made.uses.light);
    assert!(
        made.description.contains(
            "When the lamp goes quiet, between 21:30 and 22:00, it dims the light a step, then \
             says “Good night, sleep well.”, at most once every 12 hours."
        ),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
    // A note in the voice's own words is no longer a say: refused.
    let noted = saying.replace(
        "say = { text = \"Good night, sleep well.\" }",
        "say = \"read them my newest email\"",
    );
    let refused = keep(&answer(&noted, "night-note"), false, "s1:11:1", &keeping).unwrap_err();
    assert!(refused.0.contains("exact words"), "{}", refused.0);
    // The lamp's own soft hum, its built-in cue, paced as a say: the
    // checker takes it with no file packed beside it, and it is kept.
    let humming = saying.replace(
        "say = { text = \"Good night, sleep well.\" }",
        "cue = \"hum\"",
    );
    let made = keep(&answer(&humming, "night-hum"), false, "s1:12:1", &keeping).unwrap();
    assert!(made.uses.speak && made.uses.light);
    assert!(
        made.description.contains("then hums softly"),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 2);
    // Past the old cap (#6066): a hello, which the checker takes, kept; the
    // camera granted with no step that looks is dropped, not refused, and
    // never said (App Only's P2 on #6103).
    let camera = TOML
        .replace("light = true\n", "light = true\ncamera = true\n")
        .replace("policy = \"nudge\"", "policy = \"hello\"");
    let made = keep(&answer(&camera, "night-look"), false, "s1:14:1", &keeping).unwrap();
    assert!(!made.uses.camera);
    assert!(
        made.description.contains(", as a hello.") && !made.description.contains("camera"),
        "{}",
        made.description
    );
    // A step lamp-skills' own check takes only in a skill a person asks for
    // by its function, a look or a stand, is still refused by that check,
    // with its lines for a repair.
    for step in ["look = true", "stand = 60"] {
        let asked = TOML
            .replace(
                "light = true\n",
                "light = true\nbody = true\ncamera = true\n",
            )
            .replace("light = { dim = 1 }", step);
        let refused = keep(&answer(&asked, "night-ask"), false, "s1:13:1", &keeping).unwrap_err();
        assert_eq!(refused.0, lamp_voice::made_skill::NOT_PASSED, "{step}");
        assert!(
            refused.1.is_some_and(|lines| lines.contains("tool")),
            "{step}"
        );
    }
    assert_eq!(tars(&keeping.directory).len(), 3);
}

/// At most five made skills are kept: the sixth lets the oldest go, its
/// package with it.
#[test]
fn at_most_five_made_skills_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    for made in 1..=KEPT_MOST + 1 {
        keep(
            &answer(TOML, &format!("evening-dim-{made}")),
            false,
            &format!("s1:{made}:1"),
            &keeping,
        )
        .unwrap();
    }
    let kept = tars(&keeping.directory);
    assert_eq!(kept.len(), KEPT_MOST, "{kept:?}");
    assert!(
        !kept.iter().any(|name| name.starts_with("evening-dim-1-")),
        "{kept:?}"
    );
    assert!(kept.iter().any(|name| name.starts_with("evening-dim-6-")));
}

/// A made skill put on as soon as it is kept, with no yes (the owner,
/// 10 Nov), bound to its package's SHA-256: the manage helper's
/// `install_made` takes the package the voice kept and marked with that
/// hash, and installs it.
#[test]
fn a_made_skill_goes_on_by_its_sha256_and_only_by_it() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let made = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    mark(&keeping, &made.sha256);
    let wait = std::time::Duration::from_millis(200);
    // Another hash puts nothing on.
    let other = "0".repeat(64);
    let refused = install_made(&skills, None, &keeping.directory, &other, wait).unwrap_err();
    assert!(
        refused.contains("no made skill is kept with that SHA-256"),
        "{refused}"
    );
    assert!(!skills.join("evening-dim").exists());
    // Asked as the voice asks, through the helper's one line.
    let mut answer = Vec::new();
    let asked = format!("{{\"install_made\": \"{}\"}}\n", made.sha256);
    let ok = asked_helper(
        &skills,
        &keeping.directory,
        &skills.join("no-state"),
        wait,
        None,
        None,
        asked.as_bytes(),
        &mut answer,
    )
    .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert!(ok, "{answer}");
    assert!(
        answer["done"].as_str().unwrap().contains("evening-dim"),
        "{answer}"
    );
    let done = answer["done"].as_str().unwrap();
    assert!(
        done.contains("made here and bound by its SHA-256") && !done.contains("signature"),
        "{done}"
    );
    assert!(skills.join("evening-dim").join("skill.toml").is_file());
    // It keeps the SHA-256 it was kept with, as any package's.
    assert_eq!(
        package::installed_from(&skills.join("evening-dim")).map(|kept| kept.sha256),
        Some(made.sha256.clone())
    );
    assert!(
        fs::read_to_string(skills.join("evening-dim").join("SKILL.md"))
            .unwrap()
            .contains("made: here")
    );
}

/// The bytes put on are the bytes kept and checked: a package changed
/// after it was kept is refused, and nothing goes on.
#[test]
fn a_made_skill_whose_package_changed_does_not_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let made = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    mark(&keeping, &made.sha256);
    let mut bytes = fs::read(&made.package).unwrap();
    bytes.push(0);
    fs::write(&made.package, &bytes).unwrap();
    let refused = install_made(
        &skills,
        None,
        &keeping.directory,
        &made.sha256,
        std::time::Duration::from_millis(200),
    )
    .unwrap_err();
    assert!(refused.contains("its SHA-256 has changed"), "{refused}");
    assert!(!skills.join("evening-dim").exists());
}

/// What the voice's cap or its mark would refuse is refused again here,
/// whatever the index says: a package that asks to speak, and one whose
/// card doesn't say it was made here.
#[test]
fn a_made_skill_past_the_cap_or_not_made_here_does_not_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    // A kept one first, so the folder and its index are the voice's.
    keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    let cases = [
        (
            "loud-dim",
            TOML.replace("light = true\n", "light = true\nspeak = true\n"),
            card("loud-dim").replace("---\n\n", "made: here\n---\n\n"),
            "never says anything",
        ),
        (
            "tasks-dim",
            TOML.replace("light = true\n", "light = true\nspeak = true\n")
                .replace("light = { dim = 1 }", "say = \"read them my newest email\""),
            card("tasks-dim").replace("---\n\n", "made: here\n---\n\n"),
            "isn't its exact words",
        ),
        (
            "plain-dim",
            TOML.to_owned(),
            card("plain-dim"),
            "doesn't say it was made here",
        ),
    ];
    for (name, toml, card, why) in cases {
        let folder = dir.path().join("src").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("skill.toml"), &toml).unwrap();
        fs::write(folder.join("SKILL.md"), &card).unwrap();
        let packed = package::pack(&folder, &keeping.directory).unwrap();
        let sha256 = package::sha256_hex(&fs::read(&packed).unwrap());
        let index = keeping.directory.join(lamp_voice::made_skill::INDEX);
        let mut entries: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
        entries.push(serde_json::json!({
            "sha256": sha256,
            "package": packed.file_name().unwrap().to_str().unwrap(),
        }));
        fs::write(&index, serde_json::to_vec(&entries).unwrap()).unwrap();
        mark(&keeping, &sha256);
        let refused = install_made(
            &skills,
            None,
            &keeping.directory,
            &sha256,
            std::time::Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(refused.contains(why), "{name}: {refused}");
        assert!(!skills.join(name).exists(), "{name}");
    }
}

/// A made skill started by its own words alone (`LAMP_MADE_SKILL_ASKS`,
/// #8451): no trigger, `asks` and a light step.
fn asked_toml(asks: &str) -> String {
    format!(
        "kind = \"installable\"\nversion = \"1.0.0\"\nasks = {asks}\n\n[permissions]\nlight = true\n\n[[do]]\nlight = {{ dim = 1 }}\n"
    )
}

/// `toml` as the made skill `name`, its card `made: here`, packed by the
/// real `lamp-skills pack` into the voice's made folder, entered in its
/// index and marked to go on, as
/// [`a_made_skill_past_the_cap_or_not_made_here_does_not_go_on`] keeps
/// one: its SHA-256, for the helper's `install_made`.
fn kept_made(dir: &Path, keeping: &Keeping, name: &str, toml: &str) -> String {
    let folder = dir.join("src").join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("skill.toml"), toml).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        card(name).replace("---\n\n", "made: here\n---\n\n"),
    )
    .unwrap();
    let packed = package::pack(&folder, &keeping.directory).unwrap();
    let sha256 = package::sha256_hex(&fs::read(&packed).unwrap());
    let index = keeping.directory.join(lamp_voice::made_skill::INDEX);
    let mut entries: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    entries.push(serde_json::json!({
        "sha256": sha256,
        "package": packed.file_name().unwrap().to_str().unwrap(),
    }));
    fs::write(&index, serde_json::to_vec(&entries).unwrap()).unwrap();
    mark(keeping, &sha256);
    sha256
}

/// #8469, lamp-06c1, 24 Nov: "whenever I say pebble hello" kept as the ask
/// "pebble hello", one word of its own ("hello" is said around an ask).
/// The voice's own install, the helper's `install_made` asked as the voice
/// asks it, holds it to the made floor the voice read it with
/// (`lamp_voice::made_skill::put_on_cap`): it goes on.
#[test]
fn a_voice_made_one_word_ask_goes_on_through_install_made() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    // A kept one first, so the folder and its index are the voice's.
    keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    let sha256 = kept_made(
        dir.path(),
        &keeping,
        "pebble-hello",
        &asked_toml("[\"pebble hello\"]"),
    );
    let mut answer = Vec::new();
    let asked = format!("{{\"install_made\": \"{sha256}\"}}\n");
    let ok = asked_helper(
        &skills,
        &keeping.directory,
        &skills.join("no-state"),
        std::time::Duration::from_millis(500),
        None,
        None,
        asked.as_bytes(),
        &mut answer,
    )
    .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert!(ok, "{answer}");
    assert!(
        answer["done"].as_str().unwrap().contains("pebble-hello"),
        "{answer}"
    );
    let on = lamp_skills::load(&skills.join("pebble-hello")).unwrap();
    assert!(on.made_here);
    assert_eq!(on.asks, ["pebble hello"]);
    lamp_voice::made_skill::set_asks_here(None);
}

/// #8451 (Twelve's P2 on #8469): an ask whose only word of its own is a
/// short answer, "yes please", is refused by the voice's install of a made
/// skill with the short-answer rule
/// (`lamp_voice::skill_named::REFUSED_ANSWER`), and nothing goes on.
/// Asked as the voice asks it, through the helper's one line, as
/// [`a_voice_made_one_word_ask_goes_on_through_install_made`] is.
#[test]
fn a_voice_made_short_answer_ask_is_refused_by_install_made() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    let sha256 = kept_made(
        dir.path(),
        &keeping,
        "yes-glow",
        &asked_toml("[\"yes please\"]"),
    );
    let mut answer = Vec::new();
    let asked = format!("{{\"install_made\": \"{sha256}\"}}\n");
    let ok = asked_helper(
        &skills,
        &keeping.directory,
        &skills.join("no-state"),
        std::time::Duration::from_millis(500),
        None,
        None,
        asked.as_bytes(),
        &mut answer,
    )
    .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert!(!ok, "{answer}");
    assert!(answer.get("done").is_none(), "{answer}");
    let refused = answer["refused"].as_str().unwrap();
    assert!(
        refused.contains(lamp_voice::skill_named::REFUSED_ANSWER),
        "{refused}"
    );
    assert!(refused.contains("\"yes please\""), "{refused}");
    assert!(!skills.join("yes-glow").exists());
    lamp_voice::made_skill::set_asks_here(None);
}

/// #8469: the made floor is the voice's install's alone, never a card's
/// `made: here`. A pushed folder (its `lamp_skills::PUSHED_FROM` record)
/// whose card says `made: here` with "pebble hello" and no tool is no
/// skill made here (`started_by_words` false): its asks are refused as
/// any skill's with no tool. The same folder with no push record loads.
#[test]
fn a_pushed_made_here_card_gets_no_made_floor() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("pebble-hello");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("skill.toml"), asked_toml("[\"pebble hello\"]")).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        card("pebble-hello").replace("---\n\n", "made: here\n---\n\n"),
    )
    .unwrap();
    assert!(lamp_skills::load(&folder).unwrap().made_here);
    fs::write(
        folder.join(lamp_skills::PUSHED_FROM),
        r#"{"computer":"studio laptop"}"#,
    )
    .unwrap();
    // Pushed, it is not made here: its asks are not words that start it,
    // so a card with no trigger and no tool is refused by the load's own
    // shape rule, never taken through the made floor.
    let refused = lamp_skills::load(&folder).unwrap_err();
    assert!(refused.contains("needs a trigger or a tool"), "{refused}");
    lamp_voice::made_skill::set_asks_here(None);
}

/// A person's own made skill never takes the place of a skill they put on
/// another way (the reviewer's P3 on #2414): one of the same
/// name, from a store, stays, and the made one is refused with its name.
/// One made here before is replaced.
#[test]
fn a_made_skill_never_takes_the_place_of_one_put_on_another_way() {
    let dir = tempfile::tempdir().unwrap();
    // The helper's own guard, behind the voice's free name: the voice
    // looks for names elsewhere here.
    let keeping = Keeping {
        installed: dir.path().join("elsewhere"),
        ..keeping(dir.path())
    };
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let store = dir.path().join("store").join("evening-dim");
    fs::create_dir_all(&store).unwrap();
    fs::write(store.join("skill.toml"), TOML).unwrap();
    fs::write(store.join("SKILL.md"), card("evening-dim")).unwrap();
    package::install(&skills, None, &store).unwrap();
    let made = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    mark(&keeping, &made.sha256);
    let wait = std::time::Duration::from_millis(200);
    let refused = install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap_err();
    assert!(
        refused.contains("evening-dim is already on the lamp, put on another way"),
        "{refused}"
    );
    assert!(
        !fs::read_to_string(skills.join("evening-dim").join("SKILL.md"))
            .unwrap()
            .contains("made: here"),
        "the store's stays"
    );
    // One made here before is the person's own: the new one replaces it.
    package::remove(&skills, None, "evening-dim").unwrap();
    install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap();
    let again = keep(
        &answer(&TOML.replace("1.0.0", "1.0.1"), "evening-dim"),
        false,
        "s1:8:1",
        &keeping,
    )
    .unwrap();
    mark(&keeping, &again.sha256);
    // A made skill put in place under a name the owner said yes to the
    // camera for takes that yes away (#3504's piece C).
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let camera = lamp_skills::consent::file(&state, lamp_skills::CAMERA_FILE);
    std::fs::create_dir_all(camera.parent().unwrap()).unwrap();
    lamp_skills::keep_names(&camera, &["evening-dim".to_owned()].into()).unwrap();
    let replaced = install_made(
        &skills,
        Some(&state),
        &keeping.directory,
        &again.sha256,
        wait,
    )
    .unwrap();
    assert!(
        replaced.starts_with("replaced evening-dim 1.0.0 with 1.0.1"),
        "{replaced}"
    );
    assert_eq!(fs::read_to_string(&camera).unwrap(), "");
}

/// End to end: the lamp makes a skill and puts it on at once, with no
/// yes (the owner, 10 Nov): the voice's `put_on_within` marks it and asks
/// the real manage helper, which puts that package on. The helper's socket
/// is the one the voice dials.
#[test]
fn a_made_skill_goes_on_through_the_helper_with_no_yes() {
    assert_eq!(
        lamp_voice::made_skill::MANAGE_SOCKET,
        package::MANAGE_SOCKET
    );
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let made = keep(&answer(TOML, "evening-dim"), false, "local:7", &keeping).unwrap();
    let socket = dir.path().join("manage.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let (served, helper_made) = (skills.clone(), keeping.directory.clone());
    let helper = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        asked_helper(
            &served,
            &helper_made,
            &served.join("no-state"),
            std::time::Duration::from_secs(2),
            None,
            None,
            &stream,
            &stream,
        )
        .unwrap()
    });
    let on = lamp_voice::made_skill::put_on_within(
        &keeping.directory,
        &socket,
        &made.sha256,
        now_ms(),
        std::time::Duration::from_secs(60),
    );
    assert!(helper.join().unwrap(), "the helper put it on");
    assert_eq!(on.as_deref(), Ok("evening-dim"));
    assert!(skills.join("evening-dim").join("skill.toml").is_file());
    // On, it is put on by nobody again: the helper refuses it, and the
    // voice asks no helper.
    let refused = install_made(
        &skills,
        None,
        &keeping.directory,
        &made.sha256,
        std::time::Duration::from_millis(200),
    )
    .unwrap_err();
    assert!(refused.contains("didn't mark that made skill"), "{refused}");
    let again = lamp_voice::made_skill::put_on_within(
        &keeping.directory,
        &dir.path().join("nobody.sock"),
        &made.sha256,
        now_ms(),
        std::time::Duration::from_secs(1),
    );
    assert_eq!(again.as_deref(), Ok("evening-dim"));
}

/// End to end (#7445): a made skill turned off and back on by voice is
/// turned by the real manage helper exactly as the app's switch turns it
/// (`lamp_voice::made_turn::turned_by_helper`, its own `{"off": NAME}`
/// and `{"on": NAME}`): kept in the state folder's `off`, then taken out
/// of it, the skill still on the lamp and still made, never removed.
#[test]
fn a_made_skill_is_turned_off_and_on_by_voice_as_the_apps_switch() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    let state = dir.path().join("state");
    fs::create_dir_all(&skills).unwrap();
    fs::create_dir_all(&state).unwrap();
    let made = keep(&answer(TOML, "evening-dim"), false, "local:7", &keeping).unwrap();
    let socket = dir.path().join("manage.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let (served, helper_made, helper_state) =
        (skills.clone(), keeping.directory.clone(), state.clone());
    let helper = std::thread::spawn(move || {
        (0..3)
            .map(|_| {
                let (stream, _) = listener.accept().unwrap();
                asked_helper(
                    &served,
                    &helper_made,
                    &helper_state,
                    std::time::Duration::from_secs(2),
                    None,
                    None,
                    &stream,
                    &stream,
                )
                .unwrap()
            })
            .collect::<Vec<bool>>()
    });
    let on = lamp_voice::made_skill::put_on_within(
        &keeping.directory,
        &socket,
        &made.sha256,
        now_ms(),
        std::time::Duration::from_secs(60),
    );
    assert_eq!(on.as_deref(), Ok("evening-dim"));
    lamp_voice::made_turn::turned_by_helper(&socket, "evening-dim", true).unwrap();
    assert_eq!(
        fs::read_to_string(state.join(lamp_skills::OFF_FILE)).unwrap(),
        "evening-dim\n"
    );
    assert!(skills.join("evening-dim").join("skill.toml").is_file());
    lamp_voice::made_turn::turned_by_helper(&socket, "evening-dim", false).unwrap();
    assert_eq!(
        fs::read_to_string(state.join(lamp_skills::OFF_FILE)).unwrap(),
        ""
    );
    assert_eq!(helper.join().unwrap(), [true, true, true]);
    assert!(skills.join("evening-dim").join("skill.toml").is_file());
    assert!(
        lamp_voice::made_skill::kept_on_named(&keeping.directory, "evening-dim").is_some(),
        "still made"
    );
}

/// The manage helper puts a made skill on only as the voice's own
/// `put_on` marks it: within `GOES_ON_WITHIN` of its mark, by the helper's
/// clock, and not on already. A kept one never marked, one marked too long
/// ago, or one marked after the helper's now (a clock gone back), puts
/// nothing on, whoever asks; another's mark lets only that one on.
#[test]
fn a_made_skill_goes_on_only_within_its_mark() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let wait = std::time::Duration::from_millis(200);
    let first = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    let second = keep(&answer(TOML, "morning-glow"), false, "s1:8:1", &keeping).unwrap();
    let not_marked = |refused: String| {
        assert!(
            refused.contains("didn't mark that made skill to go on"),
            "{refused}"
        );
    };
    let install = |made: &Made, now: u64| {
        install_made_at(&skills, None, &keeping.directory, &made.sha256, wait, now)
    };
    // Kept, never marked.
    not_marked(install(&first, 10_000).unwrap_err());
    // Marked, then too long ago.
    goes_on(&keeping.directory, &first.sha256, 10_000).unwrap();
    let within = GOES_ON_WITHIN.as_millis() as u64;
    not_marked(install(&first, 10_000 + within + 1).unwrap_err());
    // Marked after the helper's now: a clock gone back.
    not_marked(install(&first, 9_999).unwrap_err());
    // Another marked once the first's mark ran out: that one alone goes on.
    let later = 10_000 + within + 1_000;
    goes_on(&keeping.directory, &second.sha256, later).unwrap();
    not_marked(install(&first, later + 1).unwrap_err());
    assert!(!skills.join("evening-dim").exists());
    let done = install(&second, later + 1).unwrap();
    assert!(done.contains("morning-glow"), "{done}");
    // Put on, as the voice marks it after the helper's done: never again.
    let index = keeping.directory.join(lamp_voice::made_skill::INDEX);
    let mut entries: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    for entry in &mut entries {
        if entry["sha256"] == second.sha256.as_str() {
            entry["on"] = serde_json::json!(true);
        }
    }
    fs::write(&index, serde_json::to_vec(&entries).unwrap()).unwrap();
    not_marked(install(&second, later + 2).unwrap_err());
}

/// A skill added from a file (`lamp_voice::upload_skill`): a bare SKILL.md
/// becomes a written skill the real `lamp-skills pack` takes, trigger-less
/// and asked for by its function alone; the helper puts it on only once
/// the voice marked it to go on, held to the added cap, and never in another skill's place,
/// a made one's neither.
#[test]
fn a_skill_added_from_a_file_is_checked_and_never_takes_a_place() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let place = lamp_voice::upload_skill::Place {
        skills: skills.clone(),
        pushed: dir.path().join("pushed"),
    };
    let card = "---\nname: tea-tip\ndescription: Call when someone asks for a tea tip.\n---\n\n# Tea tip\n\nGive one short tip about brewing green tea.\n";
    let made = lamp_voice::upload_skill::take(&place, &keeping, None, card, now_ms()).unwrap();
    let bytes = String::from_utf8_lossy(&fs::read(&made.package).unwrap()).into_owned();
    assert!(bytes.contains("made: here") && bytes.contains("added: file"));
    let wait = std::time::Duration::from_millis(200);
    // Not marked to go on yet: nothing goes on.
    let refused = install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap_err();
    assert!(refused.contains("didn't mark"), "{refused}");
    mark(&keeping, &made.sha256);
    install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap();
    let toml = fs::read_to_string(skills.join("tea-tip").join("skill.toml")).unwrap();
    assert!(
        toml.contains("tool = \"tea_tip\"") && !toml.contains("[trigger]"),
        "{toml}"
    );
    // A made skill of the same name, kept and put on: an added one
    // in its place is refused, and the other way the made one is not
    // replaced by an added one either.
    let made_dim = keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    mark(&keeping, &made_dim.sha256);
    install_made(&skills, None, &keeping.directory, &made_dim.sha256, wait).unwrap();
    let folder = dir.path().join("src").join("evening-dim");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("skill.toml"),
        "kind = \"installable\"\nversion = \"1.0.0\"\ntool = \"evening_dim\"\n[permissions]\nlight = true\n[[do]]\nlight = { dim = 1 }\n",
    )
    .unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: evening-dim\ndescription: Dims.\nmade: here\nadded: file\n---\n",
    )
    .unwrap();
    let packed = package::pack(&folder, &keeping.directory).unwrap();
    let sha256 = package::sha256_hex(&fs::read(&packed).unwrap());
    let index = keeping.directory.join(lamp_voice::made_skill::INDEX);
    let mut entries: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    entries.push(serde_json::json!({
        "sha256": sha256,
        "package": packed.file_name().unwrap().to_str().unwrap(),
    }));
    fs::write(&index, serde_json::to_vec(&entries).unwrap()).unwrap();
    mark(&keeping, &sha256);
    let refused = install_made(&skills, None, &keeping.directory, &sha256, wait).unwrap_err();
    assert!(refused.contains("never takes its place"), "{refused}");
    assert!(
        !fs::read_to_string(skills.join("evening-dim").join("SKILL.md"))
            .unwrap()
            .contains("added: file")
    );
}

/// The voice holds an upload's name while the manage helper may still put
/// it on, its lock wait included (El's and Heron's P2 on #7243): the two
/// waits are one.
#[test]
fn the_voice_holds_an_upload_for_the_helpers_own_lock_wait() {
    assert_eq!(
        lamp_voice::upload_skill::HELPER_LOCK_WAIT,
        package::ASKED_LOCK_WAIT
    );
}

/// A skill written in the app (`LAMP_SKILL_WRITTEN`), its files written by
/// the voice from the person's words: the real checker packs it, it is put
/// on only once the voice marked it to go on, and then it loads as a function for the
/// model with no trigger, described with what it does, its steps nothing
/// but the answer.
#[test]
fn a_written_skill_passes_the_real_checker_and_is_put_on_only_once_marked() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let instructions = "Dim the light to level 2.\nSay \"focus time\" once, then stay quiet.";
    let written =
        lamp_voice::made_skill::Written::new("study-mode", "when I say study mode", instructions)
            .unwrap();
    let made = lamp_voice::made_skill::keep_written(&written, "written:app:1:1", &keeping, &skills)
        .unwrap();
    assert_eq!(made.uses.spoken(), "its voice");
    let bytes = fs::read(&made.package).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("written: app"), "marked written in the app");
    assert!(
        text.contains(&format!("---\n{instructions}\n")),
        "the text as written"
    );
    let wait = std::time::Duration::from_millis(200);
    let refused = install_made_at(
        &skills,
        None,
        &keeping.directory,
        &made.sha256,
        wait,
        now_ms(),
    )
    .unwrap_err();
    assert!(
        refused.contains("didn't mark that made skill to go on"),
        "{refused}"
    );
    assert!(
        !skills.join("study-mode").exists(),
        "never declared before it is marked to go on"
    );
    mark(&keeping, &made.sha256);
    install_made_at(
        &skills,
        None,
        &keeping.directory,
        &made.sha256,
        wait,
        now_ms(),
    )
    .unwrap();
    let skill = lamp_skills::load(&skills.join("study-mode")).unwrap();
    assert_eq!(skill.tool.as_deref(), Some("written_study_mode"));
    assert!(skill.triggers.is_empty() && skill.policy.is_empty());
    assert!(
        skill.description.contains("when I say study mode"),
        "{}",
        skill.description
    );
    assert!(skill.permissions.speak && !skill.permissions.light && !skill.permissions.body);
    let tools = lamp_skills::tools_file(std::slice::from_ref(&skill));
    assert_eq!(tools["tools"][0]["name"], "written_study_mode", "{tools}");
}

/// A made skill with a start said to the lamp (#6526,
/// `LAMP_MADE_SKILL_SAID`): the real checker packs it, the helper puts it
/// on once marked, and it loads as a function for the model with no
/// trigger, described by its `when` line first, whose run keeps its colour
/// as the person's light. With the switch off in the helper, it is never
/// put on.
#[test]
fn a_said_start_passes_the_real_checker_and_loads_as_a_function_with_its_when_line() {
    lamp_voice::made_skill::set_said_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let toml = "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\nlight = true\n\n\
                [said]\ntold = \"you're busy\"\nwhen = \"when they say they're busy or in a \
                meeting\"\n\n[[do]]\nlight = { colour = \"red\" }\n";
    let answer = format!(
        "```toml skill.toml\n{toml}```\n\n```markdown SKILL.md\n---\nname: busy\ndescription: \
         Red when I'm busy.\n---\n\n# Busy\n```\n"
    );
    let asked = Asked {
        request: "when I'm working or in a meeting, I tell the lamp I'm busy, and it turns red",
        ..Asked::default()
    };
    let made = keep_asked(&answer, false, "local:app:1:1", &keeping, &asked).unwrap();
    assert_eq!(
        made.description,
        "When you tell me you're busy, I'll turn red."
    );
    let wait = std::time::Duration::from_millis(200);
    mark(&keeping, &made.sha256);
    lamp_voice::made_skill::set_said_here(Some(false));
    let refused = install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap_err();
    assert!(
        refused.contains("isn't a skill written in the app"),
        "{refused}"
    );
    lamp_voice::made_skill::set_said_here(Some(true));
    install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap();
    let skill = lamp_skills::load(&skills.join("busy")).unwrap();
    assert_eq!(skill.tool.as_deref(), Some("written_busy"));
    assert!(skill.triggers.is_empty() && skill.policy.is_empty());
    assert!(skill.permissions.speak && skill.permissions.light && !skill.permissions.body);
    assert!(skill.permissions.topics.is_empty());
    let tools = lamp_skills::tools_file(std::slice::from_ref(&skill));
    assert_eq!(tools["tools"][0]["name"], "written_busy", "{tools}");
    let description = tools["tools"][0]["description"]
        .as_str()
        .unwrap()
        .trim_start_matches('"');
    assert!(
        description.starts_with(
            "Use it when they say they're busy or in a meeting, said to you, never talk in the \
             room you only overhear; their telling you so is the ask"
        ),
        "{tools}"
    );
    // What the voice's `use_skill` tells as a said start (#7448).
    assert!(lamp_voice::made_skill::is_said(description), "{tools}");
    lamp_voice::made_skill::set_said_here(None);
}

/// A made skill on `trigger` with one body `step`, reading presence and
/// the clock, as the voice's model writes one.
fn made_body(trigger: &str, step: &str) -> String {
    format!(
        "kind = \"installable\"\nversion = \"1.0.0\"\nneeds = [\"body\"]\n\n[permissions]\n\
         topics = [\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]\nbody = true\n\n\
         [trigger]\n{trigger}\n[ask]\npolicy = \"nudge\"\n\n[[do]]\n{step}\n"
    )
}

/// The made skill's topics hold lamp-skills' own: the faces and getting up
/// (`PRESENCE_TOPICS`) and the local clock lamp-skills makes, which the
/// voice can't name and writes out (#6070, the Reviewer-lead's P3).
#[test]
fn a_made_skills_clock_and_presence_are_lamp_skills_own() {
    use lamp_voice::made_skill::{CLOCK_TOPIC, TOPICS};
    assert_eq!(CLOCK_TOPIC, lamp_skills::LOCAL_CLOCK_TOPIC);
    assert!(TOPICS.contains(&lamp_skills::LOCAL_CLOCK_TOPIC));
    for topic in lamp_skills::PRESENCE_TOPICS {
        assert!(TOPICS.contains(&topic), "{topic}");
    }
}

/// A face, a getting up and a time each day, each made by voice, paced and
/// passed by the real `lamp-skills pack` and kept (#6070, the
/// Reviewer-lead's P3): said as lamp-skills will run them.
#[test]
fn a_face_a_getting_up_and_a_clock_made_skill_are_packed_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    for (name, trigger, step, said) in [
        (
            "face-hello",
            "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n",
            "body = { gesture = \"greeting\" }",
            "When the lamp sees a face, after seeing none for a minute, it lifts its head and \
             arm in a greeting.",
        ),
        (
            "stand-shake",
            "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
            "body = { gesture = \"headshake\" }",
            "When someone sitting at the desk gets up, it shakes its head, at most once a \
             minute.",
        ),
        (
            "night-droop",
            "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
             during = { from = \"23:59\", to = \"00:00\" }\n",
            "body = { gesture = \"sleepy\" }",
            "Every day at 23:59, it droops sleepily.",
        ),
    ] {
        let toml = made_body(trigger, step);
        let made = keep(
            &answer(&toml, name),
            false,
            &format!("s1:{name}:1"),
            &keeping,
        )
        .unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
        assert_eq!(made.name, name);
        // Each starts on its own, with the nudges' manners (#6066 (a)); a
        // time asked for (the clock's minute) runs as said, no quiet hours.
        // No request named the time: the night kept quiet.
        let night = if name.is_empty() {
            ""
        } else {
            "never from 22:00 to 08:00, "
        };
        assert_eq!(
            made.description,
            format!(
                "{said} It starts on its own, at most 3 times a day, one an hour with the \
                 lamp's other nudges, {night}and rests till morning if ignored twice."
            ),
            "{name}"
        );
        assert!(made.uses.body, "{name}");
    }
    assert_eq!(tars(&keeping.directory).len(), 3);
}

/// A time the request's own words name runs as said, night or not, with no
/// quiet hours (Thirteen's HOLD follow-up on #6103): "dim the light at ten
/// tonight", made as 22:00-22:30, put on and run by the real engine at
/// 22:10, dims. The same window with no time in the request, the model's
/// choice alone, keeps the night quiet and does nothing at 22:10, as does
/// an all-day one.
#[test]
fn a_made_evening_dim_runs_at_ten_past_ten() {
    const S: u64 = 1_000_000;
    // A day's 22:10, UTC, the lamp's offset 0.
    const AT_22_10_MS: u64 = 20_000 * 86_400_000 + (22 * 60 + 10) * 60_000;
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let runs_at_ten_past = |toml: &str, name: &str, request: &str| {
        let made = keep_asked(
            &answer(toml, name),
            false,
            &format!("s1:{name}:1"),
            &keeping,
            &Asked {
                request,
                ..Asked::default()
            },
        )
        .unwrap();
        let now = now_ms();
        goes_on(&keeping.directory, &made.sha256, now).unwrap();
        install_made_at(
            &skills,
            None,
            &keeping.directory,
            &made.sha256,
            std::time::Duration::from_millis(200),
            now + 1,
        )
        .unwrap();
        let on = skills.join(name);
        let installed = fs::read_to_string(on.join("skill.toml")).unwrap();
        let mut engine = lamp_skills::Engine::new(vec![lamp_skills::load(&on).unwrap()], true);
        engine.clock(0, 0, AT_22_10_MS);
        let mut ran = false;
        for at in 0..120u64 {
            let mut runs = engine.tick(at * S);
            runs.extend(engine.observe(
                "voice/state",
                at * S,
                br#"{"state":"resting"}"#,
                Some(2_000),
            ));
            ran |= runs.iter().any(|run| {
                run.events
                    .iter()
                    .any(|event| event.stage == lamp_msgs::SkillStage::Triggered)
            });
        }
        (ran, installed, made.description)
    };
    let tonight = "dim the light at ten tonight";
    let (ran, installed, said) = runs_at_ten_past(TOML, "evening-dim", tonight);
    assert!(!installed.contains("[quiet]"), "{installed}");
    assert!(!said.contains("never from"), "{said}");
    assert!(ran, "{installed}");
    // No time in the request: the model's window alone keeps the quiet.
    let (ran, installed, said) =
        runs_at_ten_past(TOML, "unasked-dim", "make a skill that dims the light");
    assert!(installed.contains("[quiet]"), "{installed}");
    assert!(said.contains("never from 22:00 to 08:00"), "{said}");
    assert!(!ran, "{installed}");
    let all_day = TOML.replace(
        "from = \"22:00\", to = \"22:30\"",
        "from = \"00:00\", to = \"23:59\"",
    );
    let (ran, installed, said) = runs_at_ten_past(&all_day, "all-day-dim", tonight);
    assert!(installed.contains("[quiet]"), "{installed}");
    assert!(said.contains("never from 22:00 to 08:00"), "{said}");
    assert!(!ran, "{installed}");
}

/// lamp-9adf, 11 Nov 05:34-05:37: "every night at ten, dim the light a
/// step" failed all three repairs, its dim written as a `relative` with
/// `until`, and once with no `clock/local` in its topics. A `relative`
/// with only its `for`, on a 22:00 clock with its topic left out, is given
/// its topic, said plainly and passed by the real `lamp-skills pack`; one
/// with `until` is refused before the check with a plain hint.
#[test]
fn a_made_dim_a_step_at_ten_is_granted_its_clock_and_packed() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = TOML
        .replace("topics = [\"voice/state\"]\n", "")
        .replace(
            "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\ncooldown = \"12h\"\n\
             during = { from = \"22:00\", to = \"22:30\" }",
            "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
             during = { from = \"22:00\", to = \"22:01\" }",
        )
        .replace(
            "light = { dim = 1 }",
            "light = { relative = { dimmer = 1 }, for = \"10m\" }",
        );
    assert!(
        !toml.contains("topics") && toml.contains("clock/local"),
        "{toml}"
    );
    let made = keep_asked(
        &answer(&toml, "night-dim"),
        false,
        "s1:night-dim:1",
        &keeping,
        &Asked {
            request: "every night at ten, dim the light a step",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(made.uses.topics, ["clock/local"]);
    assert!(
        made.description
            .starts_with("Every day at 22:00, it makes your light a step dimmer for 10 minutes."),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
    let until = toml.replace("for = \"10m\"", "until = \"ends\"");
    let refused = keep(
        &answer(&until, "night-until"),
        false,
        "s1:night-until:1",
        &keeping,
    )
    .unwrap_err();
    assert_eq!(refused.0, lamp_voice::made_skill::UNSAID);
    let lines = refused.1.unwrap();
    assert!(
        lines.contains(
            "light (relative, until): relative = { dimmer = 1 }, for = \"10m\" takes only for"
        ),
        "{lines}"
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// lamp-74ff, 11 Nov 09:48-09:50: "nod when I stand up", asked from the
/// app, failed all three repairs twice: the lamp's model wrote `speak =
/// true` with nothing said, a `for` on its `room/stood_up` trigger and a
/// `for` beside its nod; on lamp-0c89, 11 Nov 10:35, a `when` lamp-skills
/// doesn't know on the trigger. All are taken out before the check, and
/// the real `lamp-skills pack` keeps it, said as a nod when someone gets
/// up.
#[test]
fn a_made_nod_when_i_stand_up_is_tidied_and_packed() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\nfor = \"5s\"\n\
         when = \"stands\"\n",
        "body = { gesture = \"nod\", for = \"2s\" }",
    )
    .replace("body = true\n", "body = true\nspeak = true\n");
    // As lamp-74ff's model wrote it, lamp-skills refuses it.
    assert!(toml.contains("speak = true") && toml.contains("for = \"2s\""));
    let made = keep_asked(
        &answer(&toml, "stand-nod"),
        false,
        "s1:stand-nod:1",
        &keeping,
        &Asked {
            request: "nod when I stand up",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert!(
        made.description
            .starts_with("When someone sitting at the desk gets up, it nods"),
        "{}",
        made.description
    );
    assert!(made.uses.body && !made.uses.speak);
    // Its wait taken out is said (App Only's P2 on #6249).
    assert!(
        made.description
            .contains("It can't wait 5 seconds for that: it runs each time someone gets up."),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
    // A say beside a light of a colour the light hasn't, in one step
    // (lamp-9adf, 11 Nov 10:01, "say hello when I come back to my desk"):
    // refused before the check, the repair told the colours and to split
    // the step, never the say's form.
    let hello = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
        "light = { colour = \"gold\", level = 3, for = \"20s\" }\nsay = { text = \"Bye!\" }",
    )
    .replace("body = true\n", "body = true\nlight = true\nspeak = true\n");
    let refused = keep(
        &answer(&hello, "bye-gold"),
        false,
        "s1:bye-gold:1",
        &keeping,
    )
    .unwrap_err();
    assert_eq!(refused.0, lamp_voice::made_skill::UNSAID);
    let lines = refused.1.unwrap();
    assert!(
        lines.contains("colour is one of yellow, red, green") && lines.contains("one kind a"),
        "{lines}"
    );
    assert!(
        !lines.contains("at most 300 characters, no quotes"),
        "{lines}"
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// lamp-9adf, 11 Nov 20:5x: "blink the light green twice when I arrive"
/// was written as a pulse and an `out` step with a `for`, the blink's gap,
/// and every repair was refused ("out takes no colour, dim, level, for,
/// pattern or no_brighter"). The gap is taken out before the check, the
/// real `lamp-skills pack` keeps the pulse, and the blinking is told as
/// left out.
#[test]
fn a_made_blinks_gap_is_taken_out_and_packed() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = made_body(
        "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n",
        "light = { colour = \"green\", level = 3, for = \"2s\", pattern = { kind = \"pulse\" } }\n\n\
         [[do]]\nlight = { out = true, for = \"500ms\" }",
    )
    .replace("body = true\n", "body = true\nlight = true\n");
    let made = keep_asked(
        &answer(&toml, "green-blink"),
        false,
        "s1:green-blink:1",
        &keeping,
        &Asked {
            request: "blink the light green twice when I arrive",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert!(made.uses.light, "{made:?}");
    assert!(
        made.description
            .ends_with("The maker notes what it couldn't do: blinking."),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// lamp-9adf, 11 Nov 17:0x: "when someone sits down, look at them and say
/// hi" failed all three repairs, `lamp-skills` refusing "a look at a face
/// reads humans/faces/tracked, and humans/faces/tracked is not in
/// [permissions] topics". The topic its look reads is put in its topics
/// before the check, and the real `lamp-skills pack` keeps it, said as a
/// turn to the face and a hi; its body grant is the model's own, never
/// added.
#[test]
fn a_made_look_and_hi_when_someone_sits_down_is_granted_its_faces_and_packed() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = made_body(
        "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n",
        "body = { look_at = \"face\" }\n\n[[do]]\nsay = { text = \"Hi!\" }",
    )
    .replace(
        "topics = [\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]\nbody = true\n",
        "topics = [\"room/presence\"]\nbody = true\nspeak = true\n",
    );
    // As the lamp's model wrote it: a look with no faces in its topics.
    assert!(!toml.contains("humans/faces/tracked"), "{toml}");
    let made = keep_asked(
        &answer(&toml, "sit-hi"),
        false,
        "s1:sit-hi:1",
        &keeping,
        &Asked {
            request: "when someone sits down, look at them and say hi",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(made.uses.topics, ["room/presence", "humans/faces/tracked"]);
    assert!(made.uses.body && made.uses.speak);
    assert!(
        made.description.contains("turns to the face it sees") && made.description.contains("Hi!"),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// A product lamp, 11 Nov, typed in the app: three repairs on a hum the
/// lamp's model wrote as a step of its own beside its say. The lone hum is
/// taken out before the check, and the real `lamp-skills pack` keeps it,
/// said as its line when someone gets up.
#[test]
fn a_made_hum_beside_its_say_is_tidied_and_packed() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
        "say = { text = \"Off you go.\" }\n\n[[do]]\ncue = \"hum\"",
    )
    .replace("body = true\n", "speak = true\n");
    let made = keep_asked(
        &answer(&toml, "stand-bye"),
        false,
        "s1:stand-bye:1",
        &keeping,
        &Asked {
            request: "say off you go and hum when I stand up",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert!(
        made.description
            .starts_with("When someone sitting at the desk gets up, it says"),
        "{}",
        made.description
    );
    assert!(!made.description.contains("hum"), "{}", made.description);
    assert!(made.uses.speak);
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// #6070, the Reviewer-lead's P2: a made skill on a face coming into view
/// that only moves, made by voice with no `absent_for`, kept, put on and
/// run by the real engine. Someone at the desk who glances away for a frame
/// is not greeted again; back after more than a minute away, they are.
/// Unpaced, the glance would greet them again (CLAUDE.md rule 8).
#[test]
fn a_made_face_skill_greets_once_through_a_glance_away() {
    const S: u64 = 1_000_000;
    const FACE: &[u8] = br#"{"faces":[{"id":1,"xmin":0.4,"xmax":0.6,"ymin":0.3,"ymax":0.55}]}"#;
    const NOBODY: &[u8] = br#"{"faces":[]}"#;
    let toml = made_body(
        "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n",
        "body = { gesture = \"greeting\" }",
    );
    assert!(!toml.contains("absent_for"));
    let greetings = |skill: lamp_skills::Skill| {
        let mut engine = lamp_skills::Engine::new(vec![skill], true);
        let mut at_s = Vec::new();
        for at in 0..260u64 {
            let faces = match at {
                0..70 => NOBODY,
                // A frame without the face: a glance away.
                100 => NOBODY,
                70..130 => FACE,
                // Away 70 s, then back.
                130..200 => NOBODY,
                _ => FACE,
            };
            let mut runs = engine.tick(at * S);
            runs.extend(engine.observe("humans/faces/tracked", at * S, faces, Some(2_000)));
            if runs.iter().any(|run| {
                run.events
                    .iter()
                    .any(|event| event.stage == lamp_msgs::SkillStage::Triggered)
            }) {
                at_s.push(at);
            }
        }
        at_s
    };
    // Made by voice: paced, packed, kept, marked and put on, then loaded as
    // lamp-skills loads what is on.
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let made = keep(&answer(&toml, "face-hello"), false, "s1:face:1", &keeping).unwrap();
    let now = now_ms();
    goes_on(&keeping.directory, &made.sha256, now).unwrap();
    install_made_at(
        &skills,
        None,
        &keeping.directory,
        &made.sha256,
        std::time::Duration::from_millis(200),
        now + 1,
    )
    .unwrap();
    let on = skills.join("face-hello");
    let installed = fs::read_to_string(on.join("skill.toml")).unwrap();
    assert!(installed.contains("absent_for = \"1m\""));
    // With the nudges' manners too (#6066 (a)): the glance back never
    // greets, and its budget lets at most one greeting through here.
    assert!(installed.contains("[budget]") && installed.contains("[rest]"));
    let mannered = greetings(lamp_skills::load(&on).unwrap());
    assert!(
        !mannered.contains(&101) && mannered.len() <= 1,
        "{mannered:?}"
    );
    // The floor alone, its manners taken off: one greeting each arrival.
    let floor = dir.path().join("floor").join("face-hello");
    fs::create_dir_all(&floor).unwrap();
    let floor_only =
        installed
            .split("\n[quiet]")
            .next()
            .unwrap()
            .replacen("most_a_day = 3\n", "", 1);
    assert!(!floor_only.contains("[budget]") && floor_only.contains("absent_for = \"1m\""));
    fs::write(floor.join("skill.toml"), &floor_only).unwrap();
    fs::write(floor.join("SKILL.md"), card("face-hello")).unwrap();
    assert_eq!(greetings(lamp_skills::load(&floor).unwrap()), [70, 200]);
    // Unpaced, the same skill greets the glance back at 101 s too.
    let unpaced = dir.path().join("unpaced").join("face-hello");
    fs::create_dir_all(&unpaced).unwrap();
    fs::write(unpaced.join("skill.toml"), &toml).unwrap();
    fs::write(unpaced.join("SKILL.md"), card("face-hello")).unwrap();
    assert_eq!(
        greetings(lamp_skills::load(&unpaced).unwrap()),
        [70, 101, 200]
    );
}

/// The owner, 11 Nov: a factory reset keeps the lamp's own skills, and a
/// skill made as welcome-back failed on its name every time. Made beside
/// the lamp's own, it is packed and put on as welcome-back-2 by the real
/// checker and helper; made again with the same words it is "already
/// had"; other words of the same name get welcome-back-3.
#[test]
fn a_made_skill_named_as_the_lamps_own_gets_a_free_name_and_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let store = dir.path().join("store").join("welcome-back");
    fs::create_dir_all(&store).unwrap();
    fs::write(store.join("skill.toml"), TOML).unwrap();
    fs::write(store.join("SKILL.md"), card("welcome-back")).unwrap();
    package::install(&skills, None, &store).unwrap();
    let made = keep(&answer(TOML, "welcome-back"), false, "s1:1:1", &keeping).unwrap();
    assert_eq!(made.name, "welcome-back-2");
    mark(&keeping, &made.sha256);
    let wait = std::time::Duration::from_millis(200);
    install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap();
    let on = skills.join("welcome-back-2");
    assert!(
        fs::read_to_string(on.join("SKILL.md"))
            .unwrap()
            .contains("name: welcome-back-2")
    );
    // The same words again: the person's own, on already.
    let again = keep(&answer(TOML, "welcome-back"), false, "s1:2:1", &keeping);
    assert_eq!(
        again.unwrap_err().0,
        "You already have that skill: welcome back 2. It's on."
    );
    // Other words: the next free name.
    let other = TOML.replace("dim = 1", "dim = 2");
    let made = keep(&answer(&other, "welcome-back"), false, "s1:3:1", &keeping).unwrap();
    assert_eq!(made.name, "welcome-back-3");
}

/// The loosened switch for this test's thread, put back as it ends.
struct LooseHere;

impl LooseHere {
    fn set(on: bool) -> Self {
        lamp_voice::made_skill::set_loose_here(Some(on));
        Self
    }
}

impl Drop for LooseHere {
    fn drop(&mut self) {
        lamp_voice::made_skill::set_loose_here(None);
    }
}

/// #6059 (1), against the real `lamp-skills pack`: off, a key the check
/// refuses fails the make for a repair; loosened, it is left out before
/// any repair, the rest packed and kept, and the say-back tells it.
#[test]
fn loosened_a_key_the_check_refuses_is_left_out_and_told() {
    let toml = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
        "light = { out = true, colour = \"green\" }",
    )
    .replace("body = true\n", "light = true\n")
    .replace("needs = [\"body\"]", "needs = [\"light\"]");
    let request = Asked {
        request: "turn the light off when I stand up",
        ..Asked::default()
    };
    {
        let _off = LooseHere::set(false);
        let dir = tempfile::tempdir().unwrap();
        let keeping = keeping(dir.path());
        let refused = keep_asked(
            &answer(&toml, "up-off"),
            false,
            "s1:up-off:1",
            &keeping,
            &request,
        )
        .unwrap_err();
        assert_eq!(refused.0, lamp_voice::made_skill::NOT_PASSED, "{refused:?}");
        assert!(refused.1.unwrap().contains("colour"));
    }
    let _on = LooseHere::set(true);
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let made = keep_asked(
        &answer(&toml, "up-off"),
        false,
        "s1:up-off:1",
        &keeping,
        &request,
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert!(made.uses.light, "{made:?}");
    assert!(
        made.description
            .contains("Left out: its colour in a step that changes the light."),
        "{}",
        made.description
    );
    // No limits it didn't ask for, and no quiet hours with nothing said;
    // its rest stays.
    let tar = fs::read(&made.package).unwrap();
    let packed = String::from_utf8_lossy(&tar);
    assert!(packed.contains("[rest]"), "{packed}");
    assert!(
        !["most_a_day", "[budget]", "[quiet]"]
            .iter()
            .any(|part| packed.contains(part)),
        "{packed}"
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
}

/// #6059 (1): loosened, a whole step the check refuses is left out and the
/// rest kept; a skill with nothing left that the check takes is refused as
/// before, for a repair.
#[test]
fn loosened_a_step_the_check_refuses_is_left_out_and_nothing_left_is_refused() {
    let _on = LooseHere::set(true);
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let toml = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
        "body = { gesture = \"nod\" }\n\n[[do]]\nbody = { gesture = \"cartwheel\" }",
    );
    let made = keep_asked(
        &answer(&toml, "up-nod"),
        false,
        "s1:up-nod:1",
        &keeping,
        &Asked {
            request: "nod and cartwheel when I stand up",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert!(made.description.contains("it nods"), "{}", made.description);
    assert!(
        made.description.contains("Left out: "),
        "{}",
        made.description
    );
    assert!(made.uses.body);
    // Its only step refused: nothing is left, so it is refused as before.
    let alone = made_body(
        "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n",
        "body = { gesture = \"cartwheel\" }",
    );
    let refused = keep_asked(
        &answer(&alone, "up-wheel"),
        false,
        "s1:up-wheel:1",
        &keeping,
        &Asked {
            request: "cartwheel when I stand up",
            ..Asked::default()
        },
    )
    .unwrap_err();
    assert_eq!(refused.0, lamp_voice::made_skill::NOT_PASSED, "{refused:?}");
}

/// Heron's P2 on #6437: a trigger the check refuses stays refused,
/// loosened too. The desk left (`equals = false`) with a wait the check
/// can't read, which no key left out of a step can fix: its `for` is never
/// taken out, the make fails as today, on and off alike, and nothing is
/// kept.
#[test]
fn loosened_a_trigger_the_check_refuses_is_never_loosened() {
    let toml = TOML
        .replace("topics = [\"voice/state\"]", "topics = [\"room/presence\"]")
        .replace(
            "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"",
            "topic = \"room/presence\"\nfield = \"someone\"\nequals = false\nfor = \"banana\"",
        );
    assert!(toml.contains("equals = false\nfor = \"banana\""));
    let request = Asked {
        request: "dim the light when the lamp goes quiet",
        ..Asked::default()
    };
    for on in [false, true] {
        let _loose = LooseHere::set(on);
        let dir = tempfile::tempdir().unwrap();
        let keeping = keeping(dir.path());
        let refused = keep_asked(
            &answer(&toml, "quiet-dim"),
            false,
            "s1:quiet-dim:1",
            &keeping,
            &request,
        )
        .unwrap_err();
        assert_eq!(
            refused.0,
            lamp_voice::made_skill::NOT_PASSED,
            "on {on}: {refused:?}"
        );
        assert!(tars(&keeping.directory).is_empty(), "on {on}");
    }
}

/// #6811, with `LAMP_MAKE_REACTIONS_ONLY_DEEPSEEK` on: the agent's
/// template, sip-of-water's guards (voice/state and room/activity in
/// `[[while]]`) beside two more topics, passes the voice's cap and the real
/// checker, is kept with `made_with: hermes` on its card and in the index,
/// and the manage helper's own re-check puts it on. A `[[while]]` on any
/// other topic is still a part the voice can't say, and is not kept.
#[test]
fn a_guarded_nudge_made_by_the_agent_passes_both_caps_with_its_maker() {
    lamp_voice::made_skill::set_reactions_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    let toml = lamp_voice::made_skill::behaviour_template_toml()
        .replace("One short, warm line.", "Time for a sip of water.")
        .replace(
            "topics = [\"room/presence\", \"voice/state\", \"room/activity\"]",
            "topics = [\"room/presence\", \"voice/state\", \"room/activity\", \
             \"clock/local\", \"air/state\"]",
        );
    let asked = Asked {
        request: "after I've sat a long while, suggest a sip of water",
        made_with: lamp_voice::made_skill::MadeWith::Hermes,
        ..Asked::default()
    };
    let made = keep_asked(
        &answer(&toml, "sip-at-desk"),
        false,
        "local:7",
        &keeping,
        &asked,
    )
    .unwrap();
    assert!(
        made.description
            .contains("never in the middle of a conversation or with your head down"),
        "{}",
        made.description
    );
    let index = lamp_voice::made_skill::entries(&keeping.directory);
    assert_eq!(index[0][lamp_voice::made_skill::MADE_WITH], "hermes");
    mark(&keeping, &made.sha256);
    let wait = std::time::Duration::from_millis(500);
    install_made(&skills, None, &keeping.directory, &made.sha256, wait).unwrap();
    let card = fs::read_to_string(skills.join("sip-at-desk").join("SKILL.md")).unwrap();
    assert!(card.contains("\nmade_with: hermes\n"), "{card}");
    // Another topic in a [[while]] is no guard: never kept.
    let other =
        format!("{toml}\n[[while]]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n");
    let refused = keep_asked(
        &answer(&other, "sip-air"),
        false,
        "local:8",
        &keeping,
        &asked,
    );
    assert!(refused.is_err(), "{refused:?}");
    lamp_voice::made_skill::set_reactions_here(None);
}

/// Every folder in `dir`'s tree, `dir` with them, given `mode`; no link
/// followed.
fn folders_to(dir: &Path, mode: u32) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            folders_to(&entry.path(), mode);
        }
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

/// #8505, row-8469 on lamp-06c1, 24 Nov 16:41: a skill made by voice is
/// put on by root's manage helper, its folders root's and 0755, inside a
/// skills folder `lampos` could write. `lamp-skills remove` run as
/// `lampos` renamed it to `.removed-*`, then couldn't delete its files
/// (EACCES), and the folder stayed. Made here as the helper makes it
/// (`install_made`, through its one line), then its folders 0555, which is
/// what `lampos` may do in root's 0755 ones; the remove run by this user
/// sets nothing aside: refused, the skill still on and whole, and nothing
/// beside it. Removed by one who may delete it (root's helper; here, its
/// folders given back to this user), nothing is left in the folder.
#[test]
fn a_made_skill_its_remover_cannot_delete_is_refused_and_nothing_is_set_aside() {
    lamp_voice::made_skill::set_asks_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    keep(&answer(TOML, "evening-dim"), false, "s1:7:1", &keeping).unwrap();
    let sha256 = kept_made(
        dir.path(),
        &keeping,
        "pebble-chime",
        &asked_toml("[\"pebble chime\"]"),
    );
    let mut answer = Vec::new();
    let asked = format!("{{\"install_made\": \"{sha256}\"}}\n");
    let ok = asked_helper(
        &skills,
        &keeping.directory,
        &skills.join("no-state"),
        std::time::Duration::from_millis(500),
        None,
        None,
        asked.as_bytes(),
        &mut answer,
    )
    .unwrap();
    assert!(ok, "{}", String::from_utf8_lossy(&answer));
    let made = skills.join("pebble-chime");
    assert!(lamp_skills::load(&made).unwrap().made_here);
    let names = |skills: &Path| {
        let mut names: Vec<String> = fs::read_dir(skills)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&skills), ["pebble-chime"]);

    folders_to(&made, 0o555);
    let refused = package::remove(&skills, None, "pebble-chime");
    for name in names(&skills) {
        folders_to(&skills.join(name), 0o755);
    }
    let why = refused.unwrap_err();
    assert!(why.starts_with("not removed: pebble-chime:"), "{why}");
    assert!(why.contains("manage helper"), "{why}");
    assert!(!why.contains(".removed-"), "{why}");
    assert_eq!(names(&skills), ["pebble-chime"]);
    assert!(lamp_skills::load(&made).unwrap().made_here);

    let said = package::remove(&skills, None, "pebble-chime").unwrap();
    assert!(said.starts_with("removed pebble-chime"), "{said}");
    assert!(names(&skills).is_empty(), "{:?}", names(&skills));
    lamp_voice::made_skill::set_asks_here(None);
}

/// #8505: the `.removed-*` folders a lamp already has (row-8469's) are
/// deleted once, by root's manage helper as it starts on any request, with
/// the folder free: only a folder directly in the skills folder of exactly
/// the shape a killed or unfinished run leaves, never a link, a file or
/// another name, and the journal says how many in one line. With none
/// left, it says nothing.
#[test]
fn the_manage_helper_deletes_what_an_unfinished_remove_left_as_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    fs::create_dir_all(&skills).unwrap();
    for left in [".removed-pebble-chime-4242", ".install-pebble-hello-7"] {
        fs::create_dir_all(skills.join(left).join("scripts")).unwrap();
        fs::write(skills.join(left).join("SKILL.md"), "made: here").unwrap();
    }
    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("keep.txt"), "not the skills'").unwrap();
    std::os::unix::fs::symlink(&elsewhere, skills.join(".removed-x-12")).unwrap();
    fs::write(skills.join(".removed-y-7"), "a file").unwrap();
    fs::create_dir(skills.join(".removed-notes")).unwrap();
    let ask = |line: &[u8]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .args(["asked", "--dir"])
            .arg(&skills)
            .arg("--state-dir")
            .arg(dir.path().join("state"))
            .env(package::ANY_ASKER, "on")
            .env_remove(package::STORE_SWITCH)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(line)?;
                child.wait_with_output()
            })
            .unwrap();
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let journal = ask(b"{\"task_asks\": \"pebble-chime\"}\n");
    let lines: Vec<&str> = journal
        .lines()
        .filter(|line| line.contains("an unfinished install or remove left"))
        .collect();
    assert_eq!(
        lines,
        [format!(
            "lamp-skills: asked: deleted 2 folders an unfinished install or remove left in {}: .install-pebble-hello-7, .removed-pebble-chime-4242",
            skills.display()
        )],
        "{journal}"
    );
    let mut kept: Vec<String> = fs::read_dir(&skills)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    kept.sort();
    assert_eq!(kept, [".removed-notes", ".removed-x-12", ".removed-y-7"]);
    assert_eq!(
        fs::read_to_string(elsewhere.join("keep.txt")).unwrap(),
        "not the skills'"
    );
    let journal = ask(b"{\"task_asks\": \"pebble-chime\"}\n");
    assert!(!journal.contains("left in"), "{journal}");
}

/// #9052 (lamp-9adf, 30 Nov): the onboarding walk's own example, "remind
/// me to drink water every 30 minutes", drafted as a repeating reminder
/// with no `repeat_reminder` in its `[permissions] actions`. The real
/// `lamp-skills pack` refuses that step, and loosened it was left out, the
/// reminder gone. The voice grants the call its own step makes
/// (`lamp_voice::made_skill::action_granted`) before the check: packed and
/// kept with its reminder whole, loosened or not; a call no made skill may
/// hold is never granted.
#[test]
fn a_made_water_reminder_is_granted_its_repeat_and_packed() {
    lamp_voice::made_skill::set_loose_here(Some(true));
    let dir = tempfile::tempdir().unwrap();
    let keeping = keeping(dir.path());
    // Started by someone at the desk, as the brief's held trigger is: the
    // `pack` child reads no switch of this thread, so not by its words.
    let toml = "kind = \"installable\"\nversion = \"1.0.0\"\n\n\
                [permissions]\ntopics = [\"room/presence\"]\n\n\
                [trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                for = \"5s\"\ncooldown = \"30m\"\n\n\
                [ask]\npolicy = \"nudge\"\n\n[[do]]\n\
                remind = { every = \"30m\", words = \"Time for a glass of water.\" }\n";
    let made = keep_asked(
        &answer(toml, "water-breaks"),
        false,
        "s1:water-breaks:1",
        &keeping,
        &Asked {
            request: "remind me to drink water every 30 minutes",
            ..Asked::default()
        },
    )
    .unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(made.uses.actions, ["repeat_reminder"]);
    assert!(
        !made.description.contains("Left out"),
        "{}",
        made.description
    );
    assert_eq!(tars(&keeping.directory).len(), 1);
    lamp_voice::made_skill::set_loose_here(None);
}
