//! What Mood felt stays on the lamp though the skills' events leave it
//! (#1671): the developer kit's bridge serves `skills/events` to any client,
//! so a trigger that reads `mood/state`'s `felt` is never named in one, as
//! the feelings skill's `glad`, `lively` and `low` are not: "low chance
//! dropped" would tell a laptop that the lamp felt low. Nor is the move such
//! a trigger's run makes: "move low-droop" would say it as plainly.
use pai_msgs::SkillStage;
use pai_skills::{Call, Engine, Trigger, load, unsaid_moves};
use std::{fs, path::Path};

const S: u64 = 1_000_000;

/// The one event a chance held back past its 2 s wait gives, for a trigger
/// named `low` on `mood/state` that tests `test`, while someone talks.
fn dropped_note(test: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("felt-test");
    fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: felt-test\ndescription: A chance held back while someone talks.\n---\n",
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        format!(
            r#"
[permissions]
topics = ["mood/state", "voice/state"]
light = true

[trigger]
name = "low"
topic = "mood/state"
{test}
rearm = "ends"
wait = "2s"

[[while]]
topic = "voice/state"
field = "state"
equals = "resting"

[ask]
policy = "nudge"

[[do]]
light = {{ dim = 1 }}
"#
        ),
    )
    .unwrap();
    let mut engine = Engine::new(vec![load(&folder).unwrap()], true);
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

#[test]
fn a_trigger_on_what_mood_felt_is_never_named_in_its_events() {
    let note = dropped_note("field = \"felt.kind\"\nequals = \"low\"");
    assert!(note.starts_with("trigger chance dropped:"), "{note}");
    assert!(!note.contains("low"), "what the lamp felt leaked: {note}");
    // The same trigger on a field that leaves the lamp keeps its name.
    let note = dropped_note("field = \"energy\"\nbelow = 0.3");
    assert!(note.starts_with("low chance dropped:"), "{note}");
}

#[test]
fn the_feelings_skills_triggers_all_read_what_stays_on_the_lamp() {
    let feelings =
        load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills/feelings")).unwrap();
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
}

/// The feelings skill's move for its trigger `on`, as its `skill.toml` names
/// it, made into the call its run makes.
fn feelings_move(on: &str, name: &str) -> Call {
    let toml = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills/feelings/skill.toml"),
    )
    .unwrap();
    assert!(
        toml.contains(&format!("on = \"{on}\"\nbody = {{ move = \"{name}\" }}")),
        "the feelings skill's {on} no longer makes {name}"
    );
    Call::Move(pai_body::moves::Move {
        name: name.into(),
        step_ms: 20,
        frames: vec![[0; 5]],
    })
}

/// A run's `Done` with the move's name in each place lamp-skills says it:
/// told, not sent, and alone in why the body held it back.
fn done_naming(name: &str) -> String {
    format!(
        "move {name}: told the body; move {name}: not sent, the body said no over for {name} \
         on body/gesture within 3000 ms of its send; light: a perky warmer light"
    )
}

fn assert_move_unsaid(on: &str, name: &str) {
    let said = unsaid_moves(&done_naming(name), &[feelings_move(on, name)]);
    assert!(
        !said.contains(&format!("move {name}")) && !said.contains(&format!(" {name} ")),
        "what the lamp felt leaked: {said}"
    );
    assert_eq!(
        said,
        "move: told the body; move: not sent, the body said no over for it on body/gesture \
         within 3000 ms of its send; light: a perky warmer light"
    );
}

#[test]
fn the_glad_lift_is_never_named_on_skills_events() {
    assert_move_unsaid("glad", "glad-lift");
}

#[test]
fn the_perk_is_never_named_on_skills_events() {
    // `perky`, a longer word, stays as it is.
    assert_move_unsaid("lively", "perk");
}

#[test]
fn the_low_droop_is_never_named_on_skills_events() {
    assert_move_unsaid("low", "low-droop");
}
