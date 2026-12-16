//! Skills pushed from the developer kit (pai-bridge, `docs/skills.md`,
//! "Skills pushed from the developer kit"): the manage helper's kit
//! requests, taken only from the bridge (or any peer in a test) and only in
//! while the kit is on; the loader's kit rule, every check but the grant limit;
//! and `pai-skills check`'s rules, held by the kit's two examples.
use pai_skills::{
    PUSHED_FROM, Pushed, load_each_with,
    package::{
        self, Asker, KIT_OFF, MOST_PUSHED_BYTES, NOT_THE_KITS, Pushes, kit_check, kit_check_in,
        pack, sha256_hex,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

struct Lamp {
    dir: tempfile::TempDir,
    skills: PathBuf,
    dev: PathBuf,
    kit: PathBuf,
    state: PathBuf,
    push: PathBuf,
}

fn lamp() -> Lamp {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| {
        let path = dir.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    };
    let (skills, dev, kit, state, push) = (
        at("skills"),
        at("skills-dev"),
        at("kit"),
        at("state"),
        at("push"),
    );
    Lamp {
        dir,
        skills,
        dev,
        kit,
        state,
        push,
    }
}

/// A skill folder named `name` in `dir` with exactly this `skill.toml`.
fn skill(dir: &Path, name: &str, toml: &str) -> PathBuf {
    let folder = dir.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: A test.\n---\n"),
    )
    .unwrap();
    fs::write(folder.join("skill.toml"), toml).unwrap();
    folder
}

/// `toml` packed as `name` 1.0.0 and staged by the bridge as
/// `<sha256>.tar`: its SHA-256.
fn staged(lamp: &Lamp, name: &str, toml: &str) -> String {
    let source = lamp.dir.path().join("src");
    let _ = fs::remove_dir_all(&source);
    skill(&source, name, &format!("version = \"1.0.0\"\n{toml}"));
    let out = lamp.dir.path().join("out");
    let _ = fs::remove_dir_all(&out);
    let bytes = fs::read(pack(&source.join(name), &out).unwrap()).unwrap();
    let sha = sha256_hex(&bytes);
    fs::write(lamp.kit.join(format!("{sha}.tar")), &bytes).unwrap();
    sha
}

/// One line asked of the manage helper by `asker`, with the kit's folder
/// given only while `kit_on`.
fn ask(lamp: &Lamp, line: &str, asker: Asker, kit_on: bool) -> serde_json::Value {
    let mut answer = Vec::new();
    package::asked(
        &lamp.skills,
        &lamp.skills.join("no-made"),
        &lamp.state,
        Duration::from_secs(2),
        None,
        Some(Pushes {
            dev: &lamp.dev,
            push: &lamp.push,
            asker,
            key_file: &lamp.dir.path().join("store-key.pub"),
            kit: kit_on.then_some(lamp.kit.as_path()),
        }),
        format!("{line}\n").as_bytes(),
        &mut answer,
    )
    .unwrap();
    serde_json::from_slice(&answer).unwrap()
}

fn install(lamp: &Lamp, sha: &str) -> serde_json::Value {
    ask(
        lamp,
        &format!("{{\"install_kit\": \"{sha}\"}}"),
        Asker::Bridge,
        true,
    )
}

/// A tool that asks what a computer's push may never ask: messages, a
/// watch's grant beyond the protocol's.
const TEXTS: &str = "tool = \"desk_texts\"\n[permissions]\nspeak = true\nmessages = true\n[[do]]\nsay = \"Say you will.\"\n";
/// A trigger on every sound class heard: a topic past a push's.
const KNOCK: &str = "[[trigger]]\ntopic = \"ears/classes\"\nfield = \"class\"\nequals = \"knock\"\n[ask]\npolicy = \"unprompted\"\n[permissions]\ntopics = [\"ears/classes\"]\nspeak = true\n[[do]]\nsay = \"Say hello.\"\n";
/// A look at the camera's picture.
const LOOK: &str = "tool = \"desk_look\"\n[permissions]\nspeak = true\ncamera = true\n[[do]]\nlook = true\nsay = \"Say what you see.\"\n";

fn loaded(lamp: &Lamp, name: &str) -> Result<pai_skills::Skill, String> {
    let none = BTreeSet::new();
    load_each_with(
        &lamp.skills,
        Some(Pushed {
            dir: &lamp.dev,
            picture_yes: &none,
        }),
    )
    .into_iter()
    .find(|(folder, _)| folder.ends_with(name))
    .map(|(_, skill)| skill)
    .expect("the folder is there")
}

#[test]
fn a_kit_push_goes_on_with_what_it_asks_and_is_listed_and_removed() {
    let lamp = lamp();
    for (name, toml) in [("desk-texts", TEXTS), ("knock-hello", KNOCK)] {
        let sha = staged(&lamp, name, toml);
        let done = install(&lamp, &sha);
        assert_eq!(done["done"]["name"], name, "{done}");
        assert_eq!(done["done"]["on"], true, "{done}");
        assert_eq!(done["done"]["sha256"], sha);
        let from: serde_json::Value =
            serde_json::from_slice(&fs::read(lamp.dev.join(name).join(PUSHED_FROM)).unwrap())
                .unwrap();
        assert_eq!(from["computer"], "developer kit");
        assert_eq!(from["client"], "kit");
        // Loaded as the running program loads it: the grant limit lifted.
        let skill = loaded(&lamp, name).unwrap();
        assert_eq!(skill.pushed_by.as_deref(), Some("developer kit"));
    }
    // A computer's push asking the same is still held to the protocol's.
    let computer = skill(
        &lamp.dev,
        "desk-mac",
        &TEXTS.replace("desk_texts", "desk_mac"),
    );
    fs::write(
        computer.join(PUSHED_FROM),
        r#"{"computer":"studio","client":"c_1","sha256":"","at_unix_ms":0}"#,
    )
    .unwrap();
    assert_eq!(
        loaded(&lamp, "desk-mac").unwrap_err(),
        "a pushed skill may not ask messages: only the protocol's grants"
    );
    let listed = ask(&lamp, r#"{"list_kit": {}}"#, Asker::Bridge, true);
    let names: Vec<&str> = listed["done"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| skill["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["desk-texts", "knock-hello"], "{listed}");
    assert_eq!(listed["done"][0]["tool"], "desk_texts");
    assert_eq!(listed["done"][0]["on"], true);
    let removed = ask(
        &lamp,
        r#"{"remove_kit": "desk-texts"}"#,
        Asker::Bridge,
        true,
    );
    assert!(
        removed["done"]
            .as_str()
            .unwrap()
            .starts_with("removed desk-texts"),
        "{removed}"
    );
    assert!(!lamp.dev.join("desk-texts").exists());
    // Never a computer's.
    let refused = ask(&lamp, r#"{"remove_kit": "desk-mac"}"#, Asker::Bridge, true);
    assert!(
        refused["refused"]
            .as_str()
            .unwrap()
            .contains("not the developer kit"),
        "{refused}"
    );
    assert!(lamp.dev.join("desk-mac").exists());
}

#[test]
fn the_kit_asks_only_while_the_kit_is_on_and_only_its_own() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-texts", TEXTS);
    let line = format!("{{\"install_kit\": \"{sha}\"}}");
    assert_eq!(ask(&lamp, &line, Asker::Bridge, false)["refused"], KIT_OFF);
    assert!(!lamp.dev.join("desk-texts").exists());
    for other in [Asker::App, Asker::Voice, Asker::Control] {
        assert_eq!(ask(&lamp, &line, other, true)["refused"], NOT_THE_KITS);
    }
    // The bridge asks for nothing else, the kit on or not.
    for asked in [
        r#"{"off": "dance"}"#,
        r#"{"remove": "dance"}"#,
        r#"{"list_pushed_by": "c_1"}"#,
    ] {
        assert_eq!(
            ask(&lamp, asked, Asker::Bridge, true)["refused"],
            NOT_THE_KITS
        );
    }
    assert!(install(&lamp, &sha)["done"].is_object());
}

#[test]
fn the_bridge_is_given_the_kits_folder_only_while_the_kit_is_on() {
    let kit = Path::new("/var/lib/pai-bridge/skills");
    assert_eq!(package::kit_folder(Asker::Bridge, true, kit), Ok(Some(kit)));
    assert_eq!(package::kit_folder(Asker::Bridge, false, kit), Err(KIT_OFF));
    assert_eq!(package::kit_folder(Asker::Any, true, kit), Ok(Some(kit)));
    assert_eq!(package::kit_folder(Asker::Any, false, kit), Ok(None));
    for other in [Asker::App, Asker::Voice, Asker::Control] {
        for on in [true, false] {
            assert_eq!(
                package::kit_folder(other, on, kit),
                Ok(None),
                "{other:?} {on}"
            );
        }
    }
}

#[test]
fn the_kit_is_on_exactly_while_the_apps_connect_sdk_is_on() {
    use std::{
        io::Write,
        os::unix::fs::{MetadataExt, PermissionsExt},
        process::Stdio,
    };
    let lamp = lamp();
    // A lamp's /etc under a root of the test's own: pai-control's
    // Connect SDK drop-in in its folders as a lamp has them.
    let root = lamp.dir.path().join("root");
    let at = |product: &str| root.join(product.trim_start_matches('/'));
    let connect_sdk = at(pai_msgs::kit::FLAG);
    fs::create_dir_all(connect_sdk.parent().unwrap()).unwrap();
    for folder in [
        at("/etc/systemd/system"),
        at("/etc/systemd/system/pai-control.service.d"),
    ] {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let me = fs::metadata(&root).unwrap().uid();
    // The manage helper's answer to the bridge's list, as root's gives it.
    let listed = || -> serde_json::Value {
        let mut helper = Command::new(env!("CARGO_BIN_EXE_pai-skills"))
            .env_clear()
            .env(package::ANY_ASKER, "on")
            .env("PAI_BUS_ROOT", lamp.dir.path().join("bus"))
            .arg("asked")
            .arg("--dir")
            .arg(&lamp.skills)
            .arg("--state-dir")
            .arg(&lamp.state)
            .arg("--key-file")
            .arg(lamp.dir.path().join("store-key.pub"))
            .arg("--push-dir")
            .arg(&lamp.push)
            .arg("--dev-dir")
            .arg(&lamp.dev)
            .arg("--kit-dir")
            .arg(&lamp.kit)
            .arg("--kit-flag")
            .arg(&connect_sdk)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        helper
            .stdin
            .take()
            .unwrap()
            .write_all(b"{\"list_kit\": {}}\n")
            .unwrap();
        serde_json::from_slice(&helper.wait_with_output().unwrap().stdout).unwrap()
    };
    let (off, on) = (
        serde_json::json!({ "refused": KIT_OFF }),
        serde_json::json!({ "done": [] }),
    );
    // No app action is needed after setup. An explicit Off closes the helper.
    assert_eq!(listed(), on);
    fs::write(&connect_sdk, pai_msgs::kit::OFF).unwrap();
    fs::set_permissions(&connect_sdk, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(listed(), off);
    assert!(!pai_msgs::kit::read(&connect_sdk, me).unwrap());
    // Connect SDK on, as the app's switch writes it: the kit is on.
    fs::write(&connect_sdk, pai_msgs::kit::ON).unwrap();
    fs::set_permissions(&connect_sdk, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(listed(), on);
    // Both commands read the same last health as the running service.
    let needs_air = format!("needs = [\"air\", \"voice\"]\n{TEXTS}");
    let sha = staged(&lamp, "desk-texts", &needs_air);
    assert!(install(&lamp, &sha).get("done").is_some());
    skill(
        &lamp.skills,
        "air-check",
        &needs_air.replace("desk_texts", "air_check"),
    );
    let bus = pai_bus::Bus::new(lamp.dir.path().join("bus")).unwrap();
    let cli = |flags: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_pai-skills"))
            .env("PAI_BUS_ROOT", bus.root())
            .arg("list")
            .args(flags)
            .arg("--dir")
            .arg(&lamp.skills)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(listed()["done"][0]["on"], true);
    assert!(!cli(&[]).contains("not loaded"));
    let mut health = bus
        .publisher_declared(
            pai_msgs::Health::TOPIC,
            &pai_msgs::Health::declaration(),
            "health",
        )
        .unwrap();
    health
        .publish_json(
            1,
            &pai_msgs::Health {
                level: pai_msgs::Level::Ok,
                message: String::new(),
                items: vec![pai_msgs::HealthItem {
                    name: "air".into(),
                    level: pai_msgs::Level::Ok,
                    message: "not fitted: no air sensor has answered since start".into(),
                    age_ms: 0,
                }],
                missing: Vec::new(),
                quiet_ms: 0,
            },
        )
        .unwrap();
    let result = listed();
    assert_eq!(result["done"][0]["on"], false);
    assert_eq!(result["done"][0]["loads"], "needs air");
    assert!(cli(&[]).contains("not loaded: needs air"));
    let refusals: serde_json::Value = serde_json::from_str(&cli(&["--refusals"])).unwrap();
    assert_eq!(refusals["air-check"]["missing_part"], "air");
    // Anything else there is no switch: one another could write, or other words.
    fs::set_permissions(&connect_sdk, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(listed(), off);
    fs::set_permissions(&connect_sdk, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(&connect_sdk, "[Service]\nEnvironment=PAI_CONTROL=off\n").unwrap();
    assert_eq!(listed(), off);
    // A factory reset clears the choice and restores the default.
    fs::remove_file(&connect_sdk).unwrap();
    assert_eq!(listed()["done"][0]["on"], false);
    assert_eq!(listed()["done"][0]["loads"], "needs air");
}

#[test]
fn a_kit_push_never_takes_a_lamp_skills_or_a_computers_name_and_replaces_its_own() {
    let lamp = lamp();
    skill(
        &lamp.skills,
        "dance",
        "kind = \"core\"\ntool = \"dance\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Dance.\"\n",
    );
    let sha = staged(&lamp, "dance", &TEXTS.replace("desk_texts", "my_dance"));
    let refused = install(&lamp, &sha);
    assert_eq!(
        refused["refused"],
        "not installed: dance is a core skill, which comes with the lamp: a pushed skill never takes its place, so give yours another name"
    );
    // A tool a lamp skill has is refused as a load refuses it.
    let sha = staged(&lamp, "other-dance", &TEXTS.replace("desk_texts", "dance"));
    assert!(install(&lamp, &sha)["refused"].is_string());
    // A computer's push of the name stays.
    let computer = skill(
        &lamp.dev,
        "desk-wave",
        &TEXTS.replace("desk_texts", "desk_wave"),
    );
    fs::write(
        computer.join(PUSHED_FROM),
        r#"{"computer":"studio","client":"c_1","sha256":"","at_unix_ms":0}"#,
    )
    .unwrap();
    let sha = staged(
        &lamp,
        "desk-wave",
        &TEXTS.replace("desk_texts", "desk_wave"),
    );
    let refused = install(&lamp, &sha);
    assert!(
        refused["refused"]
            .as_str()
            .unwrap()
            .contains("the computer studio pushed"),
        "{refused}"
    );
    // The kit's own push of a name is replaced by its next.
    let first = staged(&lamp, "desk-texts", TEXTS);
    assert_eq!(install(&lamp, &first)["done"]["sha256"], first);
    let second = staged(
        &lamp,
        "desk-texts",
        &TEXTS.replace("Say you will.", "Say you'll do it."),
    );
    assert_ne!(first, second);
    assert_eq!(install(&lamp, &second)["done"]["sha256"], second);
    let toml = fs::read_to_string(lamp.dev.join("desk-texts/skill.toml")).unwrap();
    assert!(toml.contains("you'll do it"), "{toml}");
}

#[test]
fn the_kit_turned_on_is_the_yes_to_a_kit_skills_picture_and_its_remove_takes_it_back() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-look", LOOK);
    let done = install(&lamp, &sha);
    assert_eq!(done["done"]["on"], true, "{done}");
    assert!(done["done"]["held"].is_null(), "{done}");
    assert!(
        done["done"]["asks"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("camera"))
    );
    // Kept as the app's yes is, read at each call, and for the app's page.
    let camera = fs::read_to_string(lamp.state.join(pai_skills::CAMERA_FILE)).unwrap();
    assert!(camera.lines().any(|line| line == "desk-look"), "{camera}");
    assert!(package::picture_yes(&lamp.dev).contains("desk-look"));
    // Never held off as a computer's push of the picture is.
    assert!(loaded(&lamp, "desk-look").unwrap().enabled);
    // The app's remove takes a kit skill off the developer folder, and its yes.
    let removed = ask(&lamp, r#"{"remove": "desk-look"}"#, Asker::App, false);
    assert!(removed["done"].is_string(), "{removed}");
    assert!(!lamp.dev.join("desk-look").exists());
    let camera = fs::read_to_string(lamp.state.join(pai_skills::CAMERA_FILE)).unwrap();
    assert!(!camera.lines().any(|line| line == "desk-look"), "{camera}");
}

/// Tests' P2 on #9515: a kit skill's remove takes its yeses back before its
/// folder, under the skills folder's lock. That lock held past the
/// helper's wait, nothing is removed and it says so, the yeses and the
/// folder kept for the same remove again; asked again, all three go.
#[test]
fn a_kit_remove_takes_its_yeses_back_first_and_a_held_lamp_removes_nothing() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-look", LOOK);
    assert_eq!(install(&lamp, &sha)["done"]["on"], true);
    package::seen_more(
        &lamp.skills,
        &lamp.state,
        "desk-look",
        true,
        Duration::from_secs(2),
    )
    .unwrap();
    let named = |file: &str| {
        fs::read_to_string(lamp.state.join(file))
            .unwrap_or_default()
            .lines()
            .any(|line| line == "desk-look")
    };
    assert!(named(pai_skills::CAMERA_FILE) && named(pai_skills::SEEN_MORE_FILE));
    for (line, asker) in [
        (r#"{"remove_kit": "desk-look"}"#, Asker::Bridge),
        (r#"{"remove": "desk-look"}"#, Asker::App),
    ] {
        // Another run holds the skills folder for longer than the wait.
        let held = fs::File::open(&lamp.skills).unwrap();
        held.lock().unwrap();
        let refused = ask(&lamp, line, asker, asker == Asker::Bridge);
        assert_eq!(refused["refused"], package::BUSY, "{line}: {refused}");
        assert!(lamp.dev.join("desk-look").exists(), "{line}");
        assert!(named(pai_skills::CAMERA_FILE), "{line}");
        assert!(named(pai_skills::SEEN_MORE_FILE), "{line}");
        drop(held);
    }
    // The lock given back, the same remove takes both yeses, then the folder.
    let removed = ask(&lamp, r#"{"remove_kit": "desk-look"}"#, Asker::Bridge, true);
    assert!(
        removed["done"]
            .as_str()
            .is_some_and(|said| said.starts_with("removed desk-look")),
        "{removed}"
    );
    assert!(!lamp.dev.join("desk-look").exists());
    assert!(!named(pai_skills::CAMERA_FILE));
    assert!(!named(pai_skills::SEEN_MORE_FILE));
}

/// #9521, the other way: a kit push never takes the name of a skill the
/// Store put on, nor its camera yes. Refused, nothing is put in the
/// developer folder.
#[test]
fn a_kit_push_never_takes_a_store_skills_name() {
    let lamp = lamp();
    let store = skill(
        &lamp.skills,
        "desk-look",
        "version = \"1.0.0\"\n[permissions]\ncamera = true\n",
    );
    let record = serde_json::json!({
        "sha256": "a".repeat(64),
        "manifest": {"format": 1, "name": "desk-look", "version": "1.0.0", "files": []},
        "from_store": true,
    });
    fs::write(store.join(package::INSTALLED_FROM), record.to_string()).unwrap();
    let sha = staged(&lamp, "desk-look", LOOK);
    let refused = install(&lamp, &sha);
    assert_eq!(
        refused["refused"],
        "not installed: desk-look is a skill from the Skills Store: a pushed skill never takes \
         its place, so give yours another name",
        "{refused}"
    );
    assert!(!lamp.dev.join("desk-look").exists());
    assert!(!package::picture_yes(&lamp.dev).contains("desk-look"));
}

/// #9521: a kit remove and a kit push of the same name, run at once, never
/// leave the owner's camera yes behind with no kit skill: the remove holds
/// the developer folder, then the skills folder, across the yes taken back
/// and the folder removed, and the push holds them in that order across the
/// folder put in and the yes kept. Whatever the order they ran in, the yes
/// is kept exactly when the kit skill is there.
#[test]
fn a_kit_remove_racing_a_push_never_leaves_the_yes_behind() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-look", LOOK);
    let wait = Duration::from_secs(10);
    let named = || {
        fs::read_to_string(lamp.state.join(pai_skills::CAMERA_FILE))
            .unwrap_or_default()
            .lines()
            .any(|line| line == "desk-look")
    };
    for _ in 0..20 {
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let (lamp, sha) = (&lamp, &sha);
                scope.spawn(move || {
                    if thread % 2 == 0 {
                        let now = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap()
                            .as_millis() as u64;
                        let _ = package::install_kit_at(
                            &lamp.skills,
                            &lamp.dev,
                            &lamp.kit,
                            &lamp.state,
                            sha,
                            wait,
                            now,
                        );
                    } else {
                        let _ = package::remove_kit_at(
                            &lamp.skills,
                            &lamp.dev,
                            &lamp.state,
                            "desk-look",
                            wait,
                        );
                    }
                });
            }
        });
        assert_eq!(
            named(),
            lamp.dev.join("desk-look").exists(),
            "the camera yes and the kit skill disagree"
        );
    }
}

#[test]
fn only_a_fresh_whole_unsigned_package_is_put_on() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-texts", TEXTS);
    let path = lamp.kit.join(format!("{sha}.tar"));
    // Staged two minutes ago: never put on later.
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(120))
        .unwrap();
    let stale = install(&lamp, &sha);
    assert!(
        stale["refused"]
            .as_str()
            .unwrap()
            .contains("not staged within"),
        "{stale}"
    );
    // Other bytes under the name.
    fs::write(&path, b"not the package").unwrap();
    let changed = install(&lamp, &sha);
    assert!(
        changed["refused"].as_str().unwrap().contains("SHA-256"),
        "{changed}"
    );
    // None staged, or no hash at all.
    let missing = install(&lamp, &"0".repeat(64));
    assert!(
        missing["refused"]
            .as_str()
            .unwrap()
            .contains("staged no such package"),
        "{missing}"
    );
    assert!(install(&lamp, "../x")["refused"].is_string());
    assert!(!lamp.dev.join("desk-texts").exists());
}

#[test]
fn check_holds_every_rule_of_a_kit_push_but_the_grant_limit() {
    let lamp = lamp();
    let made = |name: &str, toml: &str| skill(&lamp.dir.path().join("checked"), name, toml);
    let ready = kit_check(
        &lamp.skills,
        &made("desk-texts", &format!("version = \"1.0.0\"\n{TEXTS}")),
    )
    .unwrap();
    assert_eq!(ready.name, "desk-texts");
    let said = package::kit_said(&ready);
    assert!(
        said.starts_with("desk-texts 1.0.0: ready to push."),
        "{said}"
    );
    assert!(said.contains("as its function desk_texts"), "{said}");
    let no_version = kit_check(&lamp.skills, &made("no-version", TEXTS)).unwrap_err();
    assert!(no_version.contains("says no version"), "{no_version}");
    let core = kit_check(
        &lamp.skills,
        &made(
            "my-core",
            &format!("version = \"1.0.0\"\nkind = \"core\"\n{TEXTS}"),
        ),
    )
    .unwrap_err();
    assert!(core.contains("installable"), "{core}");
    let typo = kit_check(
        &lamp.skills,
        &made("typo", "version = \"1.0.0\"\ntol = \"x\"\n"),
    )
    .unwrap_err();
    assert!(typo.contains("tol"), "{typo}");
    skill(
        &lamp.skills,
        "dance",
        "kind = \"core\"\ntool = \"dance\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Dance.\"\n",
    );
    let taken = kit_check(
        &lamp.skills,
        &made("dance", &format!("version = \"1.0.0\"\n{TEXTS}")),
    )
    .unwrap_err();
    assert!(taken.contains("never takes its place"), "{taken}");
    // Nothing was installed or packed.
    assert_eq!(fs::read_dir(&lamp.dev).unwrap().count(), 0);
}

#[test]
fn the_guides_skills_are_ready_to_push() {
    let examples =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sdk/guide/tutorials/skills");
    let lamp = lamp();
    let fast = kit_check(&lamp.skills, &examples.join("pep-talk")).unwrap();
    assert_eq!(fast.tool.as_deref(), Some("pep_talk"));
    assert!(fast.task_step().is_none());
    // The Proactive Skills: no function, a trigger on room/presence.
    for name in ["back-at-desk", "goodnight"] {
        let proactive = kit_check(&lamp.skills, &examples.join(name)).unwrap();
        assert_eq!(proactive.tool, None, "{name}");
        assert_eq!(proactive.triggers.len(), 1, "{name}");
        assert_eq!(proactive.triggers[0].topic, "room/presence", "{name}");
    }
    let cheer = kit_check(&lamp.skills, &examples.join("celebrate")).unwrap();
    assert_eq!(cheer.tool.as_deref(), Some("celebrate"));
    let slow = kit_check(&lamp.skills, &examples.join("evening-plan")).unwrap();
    assert_eq!(slow.tool.as_deref(), Some("evening_plan"));
    let step = slow.task_step().expect("a task for the lamp's agent");
    assert_eq!(step.run, "scripts/main.py");
    assert!(slow.grants.is_empty());
}

#[test]
fn the_guides_skills_pushed_load_as_the_running_program_loads_them() {
    let examples =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sdk/guide/tutorials/skills");
    let lamp = lamp();
    for name in [
        "pep-talk",
        "back-at-desk",
        "celebrate",
        "goodnight",
        "evening-plan",
    ] {
        let out = lamp.dir.path().join("out");
        let _ = fs::remove_dir_all(&out);
        let bytes = fs::read(pack(&examples.join(name), &out).unwrap()).unwrap();
        let sha = sha256_hex(&bytes);
        fs::write(lamp.kit.join(format!("{sha}.tar")), &bytes).unwrap();
        let done = install(&lamp, &sha);
        assert_eq!(done["done"]["name"], name, "{done}");
        assert_eq!(done["done"]["on"], true, "{done}");
    }
    let fast = loaded(&lamp, "pep-talk").unwrap();
    assert_eq!(fast.tool.as_deref(), Some("pep_talk"));
    for name in ["back-at-desk", "celebrate", "goodnight"] {
        assert!(loaded(&lamp, name).unwrap().enabled, "{name}");
    }
    // The developer folder's, as a computer's push: its script is carried.
    let slow = loaded(&lamp, "evening-plan").unwrap();
    assert_eq!(slow.pushed_by.as_deref(), Some("developer kit"));
    let step = slow.task_step().expect("a task for the lamp's agent");
    assert_eq!(step.run, "scripts/main.py");
}

#[test]
fn a_folder_that_packs_past_the_helpers_limit_is_neither_ready_nor_put_on() {
    let lamp = lamp();
    // Files within 1 MiB in all, as lm and the bridge take them, whose
    // package is past it: each file in it takes a header and is padded.
    let folder = skill(
        &lamp.dir.path().join("src"),
        "desk-notes",
        "version = \"1.0.0\"\ntool = \"desk_notes\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Say one note.\"\n",
    );
    fs::create_dir_all(folder.join("notes")).unwrap();
    for at in 0..300 {
        fs::write(folder.join(format!("notes/{at:03}.txt")), "n".repeat(3_300)).unwrap();
    }
    let files: u64 = fs::read_dir(folder.join("notes"))
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    assert!(files < MOST_PUSHED_BYTES, "{files}");
    let not = kit_check(&lamp.skills, &folder).unwrap_err();
    let bytes = fs::read(pack(&folder, &lamp.dir.path().join("out")).unwrap()).unwrap();
    assert_eq!(
        not,
        format!(
            "packed, it is {} bytes, over the {MOST_PUSHED_BYTES} a push from the kit may be: make its folder smaller",
            bytes.len()
        )
    );
    // The helper holds the same package to the same limit, in the same words.
    let sha = sha256_hex(&bytes);
    fs::write(lamp.kit.join(format!("{sha}.tar")), &bytes).unwrap();
    let refused = install(&lamp, &sha);
    assert_eq!(
        refused["refused"],
        format!("not installed: {not}"),
        "{refused}"
    );
    assert!(!lamp.dev.join("desk-notes").exists());
}

/// [`KNOCK`] with a `[stop]` function named `stop`.
fn knock_stopped_by(stop: &str) -> String {
    format!(
        "{KNOCK}[stop]\ntool = \"{stop}\"\nabout = \"When the person asks the lamp to stop saying hello at a knock.\"\n"
    )
}

#[test]
fn a_kit_push_never_takes_a_function_a_skill_on_the_lamp_has() {
    // Earlier by name than the one there, it would take the function from
    // it as the running program loads them; later, it would not load.
    for (first, then) in [("zeta-texts", "alpha-knock"), ("alpha-texts", "zeta-knock")] {
        let lamp = lamp();
        let sha = staged(&lamp, first, TEXTS);
        assert_eq!(install(&lamp, &sha)["done"]["on"], true);
        let sha = staged(&lamp, then, &knock_stopped_by("desk_texts"));
        let refused = install(&lamp, &sha);
        let why = refused["refused"].as_str().unwrap_or_default();
        assert!(
            why.starts_with(&format!(
                "not installed: its tool \"desk_texts\" is the installable skill {first}'s: \
                 a function the model calls is one skill's"
            )),
            "{refused}"
        );
        assert!(!lamp.dev.join(then).exists());
        // The skill there still loads, its function its own.
        let there = loaded(&lamp, first).unwrap();
        assert_eq!(there.tool.as_deref(), Some("desk_texts"));
        // A check with the developer folder says the same, nothing put on.
        let source = lamp.dir.path().join("src").join(then);
        let checked = kit_check_in(&lamp.skills, Some(&lamp.dev), &source).unwrap_err();
        assert_eq!(format!("not installed: {checked}"), why);
        // Its own name and function, it goes on.
        let sha = staged(&lamp, then, &knock_stopped_by("knock_quiet"));
        assert_eq!(install(&lamp, &sha)["done"]["on"], true);
        assert!(kit_check_in(&lamp.skills, Some(&lamp.dev), &source).is_ok());
    }
}

#[test]
fn a_kit_push_replaces_its_own_and_its_function_with_it() {
    let lamp = lamp();
    let sha = staged(&lamp, "desk-texts", TEXTS);
    assert_eq!(install(&lamp, &sha)["done"]["on"], true);
    // The same skill again, a new version: its function is its own.
    let sha = staged(
        &lamp,
        "desk-texts",
        &TEXTS.replace("Say you will.", "Say you will, now."),
    );
    assert_eq!(install(&lamp, &sha)["done"]["on"], true);
    assert_eq!(
        loaded(&lamp, "desk-texts").unwrap().tool.as_deref(),
        Some("desk_texts")
    );
}

#[test]
fn the_kits_list_says_what_the_running_program_loads() {
    let lamp = lamp();
    let sha = staged(&lamp, "zeta-texts", TEXTS);
    assert_eq!(install(&lamp, &sha)["done"]["on"], true);
    // A paired computer's push put on after it with its function: earlier
    // by name, the running program gives the function to the computer's.
    let computer = skill(
        &lamp.dev,
        "alpha-mac",
        "version = \"1.0.0\"\ntool = \"desk_texts\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Say you will.\"\n",
    );
    fs::write(
        computer.join(PUSHED_FROM),
        r#"{"computer":"studio","client":"c_1","sha256":"","at_unix_ms":0}"#,
    )
    .unwrap();
    assert!(loaded(&lamp, "alpha-mac").is_ok());
    let why = loaded(&lamp, "zeta-texts").unwrap_err();
    let listed = ask(&lamp, r#"{"list_kit": {}}"#, Asker::Bridge, true);
    let kit = &listed["done"][0];
    assert_eq!(kit["name"], "zeta-texts", "{listed}");
    assert_eq!(kit["on"], false, "{listed}");
    assert_eq!(kit["loads"], why.as_str(), "{listed}");
    assert!(why.contains("alpha-mac"), "{why}");
    // What it is, though it does not load now.
    assert_eq!(kit["version"], "1.0.0");
    assert_eq!(kit["tool"], "desk_texts");
}

#[test]
fn check_with_the_product_units_environment_holds_a_skill_as_the_running_program() {
    let program = env!("CARGO_BIN_EXE_pai-skills");
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let said = Command::new(program)
        .env_clear()
        .arg("environment")
        .arg("--units")
        .arg(&product)
        .output()
        .unwrap();
    assert!(said.status.success(), "{said:?}");
    let environment: BTreeMap<String, String> = serde_json::from_slice(&said.stdout).unwrap();
    assert_eq!(environment["PAI_AGENT_SERVICES"], "on");
    // A task skill whose script reads the owner's mail: the product's
    // pai-skills takes it, with its linked services on.
    let lamp = lamp();
    let folder = skill(
        &lamp.dir.path().join("src"),
        "mail-brief",
        "version = \"1.0.0\"\ntool = \"mail_brief\"\nasks = [\"brief my mail\"]\ngrants = [\"gmail-read\"]\n\
         [permissions]\nspeak = true\n[[do]]\ntask = { task = \"Tell my new mail in a line\", run = \"scripts/main.py\" }\n",
    );
    fs::create_dir_all(folder.join("scripts")).unwrap();
    fs::write(folder.join("scripts/main.py"), "print('mail')\n").unwrap();
    let check = |environment: &BTreeMap<String, String>| {
        let mut command = Command::new(program);
        command
            .env_clear()
            .envs(environment)
            .arg("check")
            .arg("--dir")
            .arg(&lamp.skills)
            .arg("--dev-dir")
            .arg(&lamp.dev)
            .arg(&folder);
        command.output().unwrap()
    };
    let bare = check(&BTreeMap::new());
    assert_eq!(bare.status.code(), Some(1), "{bare:?}");
    assert!(
        String::from_utf8_lossy(&bare.stdout).contains("\"gmail-read\" is not a grant"),
        "{bare:?}"
    );
    let product_said = check(&environment);
    assert!(product_said.status.success(), "{product_said:?}");
    assert!(
        String::from_utf8_lossy(&product_said.stdout).contains("mail-brief 1.0.0: ready to push"),
        "{product_said:?}"
    );
}
