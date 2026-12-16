//! Quiet focus and the wellbeing nudges in one engine (#5620, the PM's call
//! (a)): on a lamp that installed Quiet focus its word stands in for its
//! whole `[budget]` group (`stands_in_for_group`). Since the owner's 27 Nov
//! "there should be no shared budget" the wellbeing nudges are in no budget
//! group, and Quiet focus no longer stands in (it is in no budget either);
//! the mechanism is held here with Quiet focus and Rest your eyes copies put
//! back in the `[budget]` group "wellbeing" ([`focus`], [`grouped`]).
//! Replayed from Quiet focus's own case, through the real loader and engine.
use lamp_skills::{
    Call, Engine, Pushed, Recorded, Skill, load_each_with, load_with, read_recordings,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// 1 January 2026, 10:00 UTC: the case's `clock = "10:00"`, as
/// `lamp-skills test` replays it.
const TEN_O_CLOCK_MS: u64 = 1_767_225_600_000 + 10 * 3_600_000;

fn skills_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

fn case() -> Vec<Recorded> {
    read_recordings(
        &skills_root()
            .join("quiet-focus")
            .join("tests")
            .join("a-word-when-they-look-up"),
    )
    .unwrap()
}

/// Each say made, by skill and the second it was made from the case's
/// first message, with `skills` loaded (each turned on, as a case is).
fn says(skills: &[&str], messages: &[Recorded]) -> Vec<(String, u64)> {
    let skills = skills
        .iter()
        .map(|name| loaded(&skills_root().join(name)))
        .collect();
    says_of(skills, messages)
}

/// The skill in `folder`, turned on, as a case loads it.
fn loaded(folder: &Path) -> Skill {
    let mut skill = load_with(folder, false).unwrap();
    skill.enabled = true;
    skill
}

/// [`says`], with these skills loaded.
fn says_of(skills: Vec<Skill>, messages: &[Recorded]) -> Vec<(String, u64)> {
    runs_of(skills, messages)
        .into_iter()
        .filter(|(run, _)| run.calls.iter().any(|call| matches!(call, Call::Say(_))))
        .map(|(run, at_s)| (run.skill, at_s))
        .collect()
}

/// Each run made, with the second it was made from the case's first
/// message, with these skills loaded.
fn runs_of(skills: Vec<Skill>, messages: &[Recorded]) -> Vec<(lamp_skills::Run, u64)> {
    let mut engine = Engine::new(skills, true);
    let first_us = messages.first().map_or(0, |message| message.header.at_us);
    engine.clock(0, first_us, TEN_O_CLOCK_MS);
    let mut made = Vec::new();
    for message in messages {
        let at_us = message.header.at_us;
        let at_s = (at_us - first_us) / 1_000_000;
        engine.clock(0, at_us, TEN_O_CLOCK_MS + (at_us - first_us) / 1_000);
        made.extend(engine.tick(at_us).into_iter().map(|run| (run, at_s)));
        made.extend(
            engine
                .observe(
                    &message.header.topic,
                    at_us,
                    &message.payload,
                    message.header.expires_ms,
                )
                .into_iter()
                .map(|run| (run, at_s)),
        );
    }
    made
}

/// The same case with the eyes saying `at_desk` all along: never head down,
/// so no focus comes due.
fn never_head_down() -> Vec<Recorded> {
    case()
        .into_iter()
        .map(|mut message| {
            if message.header.topic == "room/activity" {
                let mut value: Value = serde_json::from_slice(&message.payload).unwrap();
                if value["state"] == "head_down" {
                    value["state"] = "at_desk".into();
                }
                message.payload = serde_json::to_vec(&value).unwrap();
            }
            message
        })
        .collect()
}

/// A Rest your eyes copy in Quiet focus's `[budget]` group "wellbeing", as
/// every wellbeing nudge was before the owner's 27 Nov call.
fn grouped(root: &Path) -> PathBuf {
    copy(
        root,
        "rest-your-eyes",
        &[(
            "[stop]\ntool = \"wellbeing_nudges\"\ngroup = \"wellbeing\"\napart = \"60m\"",
            "[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\n[stop]\ntool = \"wellbeing_nudges\"",
        )],
    )
}

/// Quiet focus's `skill.toml` as it was before the owner's 27 Nov call: in
/// the `[budget]` group "wellbeing", its word standing in for the group.
fn focus_toml() -> String {
    let toml =
        std::fs::read_to_string(skills_root().join("quiet-focus").join("skill.toml")).unwrap();
    let edits = [
        (
            "follows = { trigger = \"focused\", within = \"10m\" }\n",
            "follows = { trigger = \"focused\", within = \"10m\" }\nstands_in_for_group = true\n",
        ),
        (
            "[stop]\ntool = \"wellbeing_nudges\"\ngroup = \"wellbeing\"\napart = \"60m\"",
            "[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\n[stop]\ntool = \"wellbeing_nudges\"\n",
        ),
    ];
    let toml = edits.iter().fold(toml, |toml, (was, now)| {
        assert!(toml.contains(was), "quiet-focus: {was:?}");
        toml.replace(was, now)
    });
    // Its `apart` gone with the `[stop]` made a `[budget]`, its day's most
    // goes too (#9053: `[stop] per_day` goes with `[stop] apart`).
    toml.lines()
        .filter(|line| !line.starts_with("per_day ="))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// [`focus_toml`], written to `root`.
fn focus(root: &Path) -> PathBuf {
    copy_text(root, "quiet-focus", &focus_toml(), &[])
}

/// Head down from 3 minutes, the focus due at 48, a look up at 50: with
/// Quiet focus and a Rest your eyes in its group, Quiet focus's word then,
/// and no Rest your eyes line in the sitting (lamp-9adf, 7 Nov: Rest your
/// eyes spoke 5 s into the look up and took the wellbeing group's gap, so
/// the word was refused).
#[test]
fn quiet_focus_word_stands_in_for_a_member_of_its_group() {
    let dir = tempfile::tempdir().unwrap();
    let said = says_of(
        vec![loaded(&focus(dir.path())), loaded(&grouped(dir.path()))],
        &case(),
    );
    assert_eq!(
        said.iter()
            .map(|(skill, _)| skill.as_str())
            .collect::<Vec<_>>(),
        ["quiet-focus"],
        "{said:?}"
    );
    assert!((50 * 60..51 * 60).contains(&said[0].1), "{said:?}");
}

/// Each wellbeing skill under `skills/` (sharing `wellbeing_nudges`),
/// turned on, with its `[present]` applied as the product's
/// `LAMP_NUDGES_PRESENT=on` does.
fn wellbeing_present() -> Vec<Skill> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(skills_root())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|folder| {
            std::fs::read_to_string(folder.join("skill.toml"))
                .is_ok_and(|toml| toml.contains("\ntool = \"wellbeing_nudges\""))
        })
        .collect();
    folders.sort();
    folders
        .iter()
        .map(|folder| {
            let mut skill = load_with(folder, true).unwrap();
            skill.enabled = true;
            skill
        })
        .collect()
}

/// [`case`] with the look up at 50 lasting till they go at 60 (the eyes'
/// `head_down` from 52 read `at_desk`): long enough for three lines a
/// minute apart.
fn a_long_look_up() -> Vec<Recorded> {
    let first_us = case().first().map_or(0, |message| message.header.at_us);
    case()
        .into_iter()
        .map(|mut message| {
            if message.header.topic == "room/activity"
                && message.header.at_us - first_us >= 50 * 60_000_000
            {
                let mut value: Value = serde_json::from_slice(&message.payload).unwrap();
                if value["state"] == "head_down" {
                    value["state"] = "at_desk".into();
                }
                message.payload = serde_json::to_vec(&value).unwrap();
            }
            message
        })
        .collect()
}

/// The replay on lamp-9adf (7 Nov) with the product's `[present]`: Sip of
/// water and Rest your eyes came due at the same look up. In no budget (the
/// owner, 27 Nov) nothing is refused and nothing held for the word: Quiet
/// focus's word and the nudges speak once they look up, each an hour after
/// the one before (`[stop] apart`, the owner's 27 Nov call: never a list
/// read out; a minute until #9053, then 10 minutes), the look up lasting
/// till they go
/// ([`a_long_look_up`]).
#[test]
fn with_every_wellbeing_nudge_present_the_word_and_the_nudges_speak_at_the_look_up() {
    let skills = wellbeing_present();
    let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    for name in ["quiet-focus", "rest-your-eyes", "sip-of-water"] {
        assert!(names.contains(&name), "{names:?}");
    }
    let said = says_of(skills, &a_long_look_up());
    let at_look_up: Vec<_> = said
        .iter()
        .filter(|(_, at_s)| (50 * 60..55 * 60).contains(at_s))
        .collect();
    // The first of them at the look up; the others each an hour after the
    // one before (#9053), while they stay.
    assert!(
        at_look_up.iter().any(
            |(skill, _)| ["quiet-focus", "rest-your-eyes", "sip-of-water"]
                .contains(&skill.as_str())
        ),
        "{said:?}"
    );
    // Never two different nudges within an hour.
    for pair in said.windows(2) {
        assert!(
            pair[0].0 == pair[1].0 || pair[1].1 - pair[0].1 >= 3600,
            "{said:?}"
        );
    }
    // Head down from 3 to 50: no nudge before they look up.
    assert!(said.iter().all(|(_, at_s)| *at_s >= 50 * 60), "{said:?}");
}

/// The reviewer's bound on #5704: a word that never comes does not hold the
/// group for good. A Quiet focus copy whose focus comes due again and again
/// (each 5 minutes with a face there) and whose word never holds: the first
/// window closes without the word when the focus comes due again, so the
/// group is not held again until the word has run, and Rest your eyes
/// speaks then (held for good before the bound: it never spoke).
#[test]
fn a_word_that_never_comes_holds_the_group_once_at_most() {
    let dir = tempfile::tempdir().unwrap();
    let toml = focus_toml();
    let start = toml.find("[[trigger]]\nname = \"focused\"").unwrap();
    let end = start + toml[start..].find("\n\n").unwrap();
    let again = "[[trigger]]\nname = \"focused\"\ntopic = \"humans/faces/tracked\"\n\
                 when = \"present\"\nfor = \"1m\"\ngap = \"2m\"\ncooldown = \"5m\"";
    let never = copy_text(
        dir.path(),
        "quiet-focus",
        &toml,
        &[
            (&toml[start..end], again),
            ("equals = \"at_desk\"", "equals = \"never\""),
        ],
    );
    let runs = runs_of(vec![loaded(&never), loaded(&grouped(dir.path()))], &case());
    let said: Vec<_> = runs
        .iter()
        .filter(|(run, _)| run.calls.iter().any(|call| matches!(call, Call::Say(_))))
        .map(|(run, at_s)| (run.skill.clone(), *at_s))
        .collect();
    // The focus comes due again and again (each 5 minutes with a face
    // there): Rest your eyes is held through the first window at most, and
    // speaks at the latest when the second opens.
    let focused: Vec<u64> = runs
        .iter()
        .filter(|(run, _)| run.skill == "quiet-focus")
        .map(|(_, at_s)| *at_s)
        .collect();
    assert!(focused.len() >= 2, "{focused:?}");
    assert!(
        said.iter()
            .any(|(skill, at_s)| skill == "rest-your-eyes" && *at_s <= focused[1]),
        "{said:?}, focus due at {focused:?}"
    );
}

/// A product lamp, without Quiet focus: Rest your eyes says its line when
/// they look up, as today.
#[test]
fn rest_your_eyes_alone_still_speaks_in_that_sitting() {
    let said = says(&["rest-your-eyes"], &case());
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "rest-your-eyes");
    assert!((50 * 60..51 * 60).contains(&said[0].1), "{said:?}");
}

/// Quiet focus installed, but never head down: no focus is pending, and
/// Rest your eyes says its line once, past its 30 minutes (the owner, 27
/// Nov) and before the focus would have come due at 48, as it would
/// without it. (In this case it is said at 45, where the case's faces come
/// every 1.5 s.)
#[test]
fn with_quiet_focus_and_no_focus_rest_your_eyes_still_speaks() {
    let said = says(&["quiet-focus", "rest-your-eyes"], &never_head_down());
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "rest-your-eyes");
    assert!((30 * 60..48 * 60).contains(&said[0].1), "{said:?}");
}

/// The reviewer's P3 on #5704: the wait line is said only once the held
/// skill's `[[while]]` holds. A Rest your eyes whose `[[while]]` never holds
/// would not have spoken anyway, so the journal never says it waits for
/// Quiet focus's word, and the word is still said.
#[test]
fn no_wait_line_while_the_held_skills_while_does_not_hold() {
    let dir = tempfile::tempdir().unwrap();
    let never = copy(
        dir.path(),
        "rest-your-eyes",
        &[(
            "[stop]\ntool = \"wellbeing_nudges\"\ngroup = \"wellbeing\"\napart = \"60m\"",
            "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"never\"\n\n\
             [budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\n[stop]\ntool = \"wellbeing_nudges\"\n",
        )],
    );
    let runs = runs_of(vec![loaded(&focus(dir.path())), loaded(&never)], &case());
    let waits: Vec<_> = runs
        .iter()
        .flat_map(|(run, at_s)| run.events.iter().map(move |event| (event, at_s)))
        .filter(|(event, _)| event.why.starts_with("waits:"))
        .map(|(event, at_s)| (event.skill.clone(), event.why.clone(), *at_s))
        .collect();
    assert!(waits.is_empty(), "{waits:?}");
    let said: Vec<_> = runs
        .iter()
        .filter(|(run, _)| run.calls.iter().any(|call| matches!(call, Call::Say(_))))
        .map(|(run, _)| run.skill.as_str())
        .collect();
    assert_eq!(said, ["quiet-focus"]);
}

/// `stands_in_for_group` is a `follows` word's, in a skill with a
/// `[budget]` group.
#[test]
fn stands_in_for_group_goes_with_follows_and_a_budget_group() {
    let dir = tempfile::tempdir().unwrap();
    let from = skills_root().join("quiet-focus");
    let toml = focus_toml();
    let with = |text: &str| {
        let folder = dir.path().join("quiet-focus");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(from.join("SKILL.md"), folder.join("SKILL.md")).unwrap();
        std::fs::write(folder.join("skill.toml"), text).unwrap();
        lamp_skills::load(&folder)
    };
    assert!(with(&toml).is_ok());
    assert!(!toml.contains("stands_in_for ="), "the old key");
    let no_group = toml.replace("[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n", "");
    assert!(
        with(&no_group)
            .unwrap_err()
            .contains("stands_in_for_group needs the skill's own [budget] group")
    );
    let off = toml.replace("stands_in_for_group = true", "stands_in_for_group = false");
    assert!(with(&off).is_ok());
    // On `focused`, which follows nothing.
    let unfollowed = toml.replace("stands_in_for_group = true\n", "").replace(
        "rearm = \"leaves\"          # once each time they settle in",
        "rearm = \"leaves\"\nstands_in_for_group = true",
    );
    assert!(
        with(&unfollowed)
            .unwrap_err()
            .contains("stands_in_for_group goes with follows")
    );
}

/// A copy of the skill `name` in `root`, its `skill.toml` with each
/// `(from, to)` replaced (each must be there).
fn copy(root: &Path, name: &str, edits: &[(&str, &str)]) -> PathBuf {
    let toml = std::fs::read_to_string(skills_root().join(name).join("skill.toml")).unwrap();
    copy_text(root, name, &toml, edits)
}

/// [`copy`], from `toml` in place of the skill's own `skill.toml`.
fn copy_text(root: &Path, name: &str, toml: &str, edits: &[(&str, &str)]) -> PathBuf {
    let from = skills_root().join(name);
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(from.join("SKILL.md"), folder.join("SKILL.md")).unwrap();
    let mut toml = toml.to_owned();
    for (was, now) in edits {
        assert!(toml.contains(was), "{name}: {was:?}");
        toml = toml.replace(was, now);
    }
    // A `[stop]` made a `[budget]` here keeps no `apart`, so no day's most
    // beside it either (#9053: `[stop] per_day` goes with `[stop] apart`).
    if !toml.lines().any(|line| line.starts_with("apart =")) {
        toml = toml
            .lines()
            .filter(|line| !line.starts_with("per_day ="))
            .map(|line| format!("{line}\n"))
            .collect();
    }
    std::fs::write(folder.join("skill.toml"), toml).unwrap();
    folder
}

/// The reviewer's decoy (P1 on #5704): Quiet focus in the `[budget]` group
/// `group`.
fn decoy(root: &Path, group: &str) -> PathBuf {
    copy_text(
        root,
        "quiet-focus",
        &focus_toml(),
        &[("group = \"wellbeing\"", &format!("group = \"{group}\""))],
    )
}

/// Whether Rest your eyes (or its copy) spoke in the sitting.
fn rest_spoke(said: &[(String, u64)]) -> bool {
    said.iter().any(|(skill, _)| skill == "rest-your-eyes")
}

/// A word in another `[budget]` group holds nothing back: Rest your eyes
/// still speaks when they look up.
#[test]
fn a_word_in_another_group_holds_nothing_back() {
    let dir = tempfile::tempdir().unwrap();
    let word = decoy(dir.path(), "focus");
    let said = says_of(vec![loaded(&word), loaded(&grouped(dir.path()))], &case());
    assert!(rest_spoke(&said), "{said:?}");
}

/// A `warning` skill of the word's own group is never held: a warning
/// (Smoky air's policy) never waits for another's word.
#[test]
fn a_word_holds_no_warning_of_its_group() {
    let dir = tempfile::tempdir().unwrap();
    let warning = copy(
        dir.path(),
        "rest-your-eyes",
        &[
            ("policy = \"nudge\"", "policy = \"warning\""),
            (
                "[stop]\ntool = \"wellbeing_nudges\"\ngroup = \"wellbeing\"\napart = \"60m\"",
                "[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\n[stop]\ntool = \"wellbeing_nudges\"",
            ),
        ],
    );
    let said = says_of(vec![loaded(&focus(dir.path())), loaded(&warning)], &case());
    assert!(rest_spoke(&said), "{said:?}");
}

/// A pushed skill may not use `stands_in_for_group`: a computer's skill
/// never holds back a lamp skill's chance.
#[test]
fn a_pushed_skill_with_stands_in_for_group_is_refused() {
    let toml = |key: &str| {
        format!(
            "kind = \"installable\"\n\
             [permissions]\nspeak = true\ntopics = [\"humans/faces/tracked\"]\n\
             [[trigger]]\nname = \"there\"\ntopic = \"humans/faces/tracked\"\nwhen = \"present\"\nfor = \"1m\"\n\
             [[trigger]]\nname = \"word\"\ntopic = \"humans/faces/tracked\"\nwhen = \"present\"\nfor = \"2m\"\nrearm = \"leaves\"\n\
             follows = {{ trigger = \"there\", within = \"10m\" }}\n{key}\
             [ask]\npolicy = \"nudge\"\n\
             [[do]]\non = \"word\"\nsay = \"Say hello.\"\n"
        )
    };
    let result = |key: &str| {
        let dir = tempfile::tempdir().unwrap();
        let (root, dev) = (dir.path().join("skills"), dir.path().join("skills-dev"));
        std::fs::create_dir_all(&root).unwrap();
        let folder = dev.join("desk-decoy");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SKILL.md"),
            "---\nname: desk-decoy\ndescription: A test.\n---\n",
        )
        .unwrap();
        std::fs::write(folder.join("skill.toml"), toml(key)).unwrap();
        let yes = BTreeSet::new();
        load_each_with(
            &root,
            Some(Pushed {
                dir: &dev,
                picture_yes: &yes,
            }),
        )
        .pop()
        .unwrap()
        .1
        .map(|skill| skill.name)
    };
    let group = "[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n";
    assert_eq!(result(group), Ok("desk-decoy".to_owned()));
    let refused = result(&format!("stands_in_for_group = true\n{group}"));
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("a pushed skill may not use stands_in_for_group")),
        "{refused:?}"
    );
}
