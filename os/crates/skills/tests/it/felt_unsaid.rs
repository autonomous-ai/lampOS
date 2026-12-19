//! What Mood felt stays on the lamp though the skills' events leave it
//! (#1671): the developer kit's bridge serves `skills/events` to any client,
//! so a skill that reads `mood/state`'s `felt`, in a trigger or a `[[while]]`,
//! never names a trigger there, nor says what held one back or why its watch
//! was reset: "low chance dropped" or "(held by mood/state felt.kind was low)"
//! would tell a laptop that the lamp felt low. What its runs did is the
//! program's to hide (`crates/skills/src/main.rs`, `publish_finished`).
use pai_msgs::SkillStage;
use pai_skills::{Call, Engine, Trigger, load, replayed_calls};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const S: u64 = 1_000_000;
const MIDNIGHT: u64 = 1_767_225_600_000; // 2026-01-01 UTC.

fn feelings_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills/feelings")
}

/// A skill named `felt-test` of `toml` (its `[permissions]` added), in `dir`.
fn skill_of(dir: &Path, toml: &str) -> pai_skills::Skill {
    let folder = dir.join("felt-test");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: felt-test\ndescription: A chance held back.\n---\n",
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        format!(
            "[permissions]\ntopics = [\"mood/state\", \"voice/state\"]\nlight = true\nbody = true\n{toml}"
        ),
    )
    .unwrap();
    load(&folder).unwrap()
}

/// The one event a chance held back past its 2 s wait gives, for a trigger
/// named `low` on `mood/state` that tests `test`, held by `condition`, a
/// `[[while]]` that does not hold while Mood feels low and someone talks.
fn dropped_note(test: &str, condition: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_of(
        dir.path(),
        &format!(
            "[trigger]\nname = \"low\"\ntopic = \"mood/state\"\n{test}\nrearm = \"ends\"\nwait = \"2s\"\n\n[[while]]\n{condition}\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nlight = {{ dim = 1 }}\n"
        ),
    );
    let mut engine = Engine::new(vec![skill], true);
    assert!(
        engine
            .observe("voice/state", 0, br#"{"state":"listening"}"#, Some(10_000))
            .is_empty()
    );
    let felt = br#"{"energy":0.2,"warmth":0.6,"felt":{"kind":"low","until_us":9}}"#;
    let mut notes = Vec::new();
    for at in 1..=4 {
        for run in engine.observe("mood/state", at * S, felt, Some(2_500)) {
            for event in run.events {
                assert_eq!(event.stage, SkillStage::Answered, "{}", event.why);
                notes.push(event.why);
            }
        }
    }
    assert_eq!(notes.len(), 1, "one chance dropped: {notes:?}");
    notes.remove(0)
}

const TALKING: &str = "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"";

#[test]
fn a_trigger_on_what_mood_felt_is_never_named_in_its_events() {
    let note = dropped_note("field = \"felt.kind\"\nequals = \"low\"", TALKING);
    assert!(note.starts_with("trigger chance dropped:"), "{note}");
    assert!(note.ends_with(" (held by a condition)"), "{note}");
    assert!(!note.contains("low"), "what the lamp felt leaked: {note}");
    // The same trigger on a field that leaves the lamp keeps its name, and
    // says what held it.
    let note = dropped_note("field = \"energy\"\nbelow = 0.3", TALKING);
    assert!(note.starts_with("low chance dropped:"), "{note}");
    assert!(
        note.ends_with(" (held by voice/state state was listening)"),
        "{note}"
    );
}

#[test]
fn a_skill_whose_while_reads_what_mood_felt_hides_its_names_too() {
    let condition = "topic = \"mood/state\"\nfield = \"felt.kind\"\nequals = \"glad\"";
    let note = dropped_note("field = \"energy\"\nbelow = 0.3", condition);
    assert!(note.starts_with("trigger chance dropped:"), "{note}");
    assert!(note.ends_with(" (held by a condition)"), "{note}");
    assert!(
        !note.contains("felt") && !note.contains("low"),
        "what the lamp felt leaked: {note}"
    );
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_of(
        dir.path(),
        &format!(
            "[trigger]\nname = \"low\"\ntopic = \"mood/state\"\nfield = \"energy\"\nbelow = 0.3\n\n[[while]]\n{condition}\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nlight = {{ dim = 1 }}\n"
        ),
    );
    assert!(!skill.triggers[0].reads_what_stays_on_the_lamp());
    assert!(skill.reads_what_stays_on_the_lamp());
}

/// A `sooner` reads its own topic: one on what Mood felt, a trigger's or a
/// `[[while]]`'s, hides the skill's names as its own test would.
#[test]
fn a_sooner_on_what_mood_felt_hides_the_skill_too() {
    let dir = tempfile::tempdir().unwrap();
    let trigger = |sooner: &str| {
        format!(
            "[trigger]\nname = \"rested\"\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\nfor = \"10m\"\nrearm = \"ends\"\n{sooner}\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nlight = {{ dim = 1 }}\n"
        )
    };
    let felt =
        "sooner = { topic = \"mood/state\", field = \"felt.until_us\", above = 0, for = \"5m\" }";
    let energy =
        "sooner = { topic = \"mood/state\", field = \"energy\", above = 0.8, for = \"5m\" }";
    let skill = skill_of(&dir.path().join("a"), &trigger(felt));
    assert!(skill.triggers[0].reads_what_stays_on_the_lamp());
    assert!(skill.reads_what_stays_on_the_lamp());
    let skill = skill_of(&dir.path().join("b"), &trigger(energy));
    assert!(!skill.reads_what_stays_on_the_lamp());
    let condition = |field: &str| {
        format!(
            "[trigger]\nname = \"low\"\ntopic = \"mood/state\"\nfield = \"energy\"\nbelow = 0.3\n\n[[while]]\ntopic = \"voice/state\"\nfield = \"quiet_s\"\nabove = 60\nsooner = {{ topic = \"mood/state\", field = \"{field}\", above = 0, above_to = 30 }}\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nlight = {{ dim = 1 }}\n"
        )
    };
    let skill = skill_of(&dir.path().join("c"), &condition("felt.until_us"));
    assert!(!skill.triggers[0].reads_what_stays_on_the_lamp());
    assert!(skill.reads_what_stays_on_the_lamp());
    let skill = skill_of(&dir.path().join("d"), &condition("warmth"));
    assert!(!skill.reads_what_stays_on_the_lamp());
}

#[test]
fn a_daily_watch_on_what_mood_felt_says_no_why_when_reset() {
    let dir = tempfile::tempdir().unwrap();
    // The daily journal is kept only in a private folder.
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let skill = skill_of(
        dir.path(),
        "[[trigger]]\nname = \"low\"\ntopic = \"mood/state\"\nfield = \"felt.kind\"\nequals = \"low\"\nfor = \"15m\"\nrearm = \"ends\"\nonce_per_day = true\nduring = { from = \"23:00\", to = \"06:00\" }\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\non = \"low\"\nlight = { dim = 1 }\n",
    );
    let mut engine = Engine::new(vec![skill], true)
        .with_daily_journal(crate::journal(dir.path().join("daily.json")));
    let mut lines = Vec::new();
    let mut seen = |engine: &mut Engine, second: u64, kind: &str| {
        let now = second * S;
        engine.clock(0, now, MIDNIGHT + (23 * 60 + 10 + second / 60) * 60_000);
        let felt =
            format!(r#"{{"energy":0.2,"warmth":0.6,"felt":{{"kind":"{kind}","until_us":9}}}}"#);
        for run in engine.observe("mood/state", now, felt.as_bytes(), Some(2_500)) {
            lines.extend(run.events.into_iter().map(|event| event.why));
        }
    };
    for second in 0..=400 {
        seen(&mut engine, second, "low");
    }
    for second in 401..=403 {
        seen(&mut engine, second, "glad");
    }
    let resets: Vec<_> = lines
        .iter()
        .filter(|line| line.contains("watch reset"))
        .collect();
    assert_eq!(
        resets,
        ["trigger watch reset after 400 s: what it reads stays on the lamp"],
        "{lines:?}"
    );
}

#[test]
fn the_feelings_skill_reads_what_stays_on_the_lamp_and_its_runs_name_their_moves() {
    let feelings = load(&feelings_dir()).unwrap();
    let names: Vec<_> = feelings
        .triggers
        .iter()
        .map(|trigger| trigger.name.as_deref())
        .collect();
    assert_eq!(names, [Some("glad"), Some("lively"), Some("low")]);
    assert!(
        feelings
            .triggers
            .iter()
            .all(Trigger::reads_what_stays_on_the_lamp)
    );
    assert!(feelings.reads_what_stays_on_the_lamp());
    // What each feeling's own run makes, as its recorded case replays it:
    // a named move, which the program sends as `pai_skills::UNNAMED`.
    for (case, named) in [
        ("glad-lifts-and-breathes-warm", "glad-lift"),
        ("lively-perks-and-breathes-quicker", "perk"),
        ("low-droops-and-dims", "low-droop"),
    ] {
        let calls = replayed_calls(&feelings_dir(), case).unwrap();
        assert!(
            calls
                .iter()
                .any(|call| matches!(call, Call::Move(clip) if clip.name == named)),
            "{case}: {calls:?}"
        );
    }
}
