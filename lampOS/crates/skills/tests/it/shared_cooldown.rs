//! A skill's `shared_cooldown` (Posture's, the owner, 30 Nov: "cooldown is
//! now 30m and shared across 5 region"): after any of its triggers runs,
//! none of them runs again within that long, beside each trigger's own
//! `cooldown`. Counted, given back for a line never heard and kept across a
//! restart as a trigger's own cooldown is (`docs/skills.md`,
//! `shared_cooldown`).
use lamp_skills::{Engine, holds, load};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const S: u64 = 1_000_000;
const BOOT: &str = "boot-a";

/// Two triggers on `humans/posture`'s region, `neck` and `trunk`, each with
/// a cooldown of a minute and `for_` (a `for = "..."` line, or none), a
/// `[stop] group` as Posture's, and `top` at the top of the file.
fn regions(dir: &Path, top: &str, for_: &str) -> lamp_skills::Skill {
    let folder = dir.join("regions");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: regions\ndescription: A test.\n---\n",
    )
    .unwrap();
    let trigger = |name: &str| {
        format!(
            "[[trigger]]\nname = \"{name}\"\ntopic = \"humans/posture\"\nfield = \"region\"\n\
             equals = \"{name}\"\n{for_}\ngap = \"2m\"\ncooldown = \"1m\"\n\n"
        )
    };
    fs::write(
        folder.join("skill.toml"),
        format!(
            "{top}\n{}{}\
             [permissions]\ntopics = [\"humans/posture\"]\nlight = true\n\n\
             [stop]\ntool = \"regions_stop\"\ngroup = \"regions\"\nabout = \"Stop the regions.\"\n\n\
             [ask]\npolicy = \"nudge\"\n\n\
             [[do]]\non = \"neck\"\nlight = {{ colour = \"warm\", for = \"5s\" }}\n\n\
             [[do]]\non = \"trunk\"\nlight = {{ colour = \"warm\", for = \"5s\" }}\n",
            trigger("neck"),
            trigger("trunk")
        ),
    )
    .unwrap();
    load(&folder).unwrap()
}

const SHARED: &str = "shared_cooldown = \"30m\"";

/// The region said every 30 s from `from_s` to `to_s`, `region(second)`:
/// each run's second and trigger, with `unheard` the seconds whose run is
/// let go unheard (`Engine::unsaid`), and the holds kept as the program
/// keeps them.
fn feed(
    engine: &mut Engine,
    from_s: u64,
    to_s: u64,
    region: impl Fn(u64) -> &'static str,
    unheard: &[u64],
) -> Vec<(u64, &'static str)> {
    let mut ran = Vec::new();
    for second in (from_s..=to_s).step_by(30) {
        let text = format!(
            r#"{{"window_s":300,"bad_share":1.0,"region":"{}"}}"#,
            region(second)
        );
        for run in engine.observe("humans/posture", second * S, text.as_bytes(), None) {
            if run.calls.is_empty() {
                continue;
            }
            let name = match run.from {
                Some((0, _)) => "neck",
                Some((1, _)) => "trunk",
                other => panic!("a run from {other:?}"),
            };
            ran.push((second, name));
            if unheard.contains(&second) {
                assert_eq!(engine.unsaid(&run.skill, second * S), None);
            }
        }
        engine.keep_holds(second * S);
    }
    ran
}

fn neck_then_trunk(at: u64) -> impl Fn(u64) -> &'static str {
    move |second| if second < at { "neck" } else { "trunk" }
}

/// A slump that moves from the neck to the back within the 30 minutes is
/// one line, not two; without the key, each trigger's own cooldown alone,
/// as before.
#[test]
fn two_triggers_within_the_shared_cooldown_run_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, "")], true);
    assert_eq!(
        feed(&mut engine, 30, 1_500, neck_then_trunk(630), &[]),
        [(30, "neck")]
    );
    let plain = tempfile::tempdir().unwrap();
    let skill = regions(plain.path(), "", "");
    assert_eq!(skill.shared_cooldown_us, 0, "off without the key");
    let mut engine = Engine::new(vec![skill], true);
    let ran = feed(&mut engine, 30, 1_500, neck_then_trunk(630), &[]);
    assert_eq!(
        &ran[..2],
        [(30, "neck"), (90, "neck")],
        "each its own minute"
    );
    assert!(ran.contains(&(630, "trunk")), "the back at once: {ran:?}");
}

/// Past the 30 minutes, any trigger runs again: the same one or another.
#[test]
fn a_trigger_runs_again_once_the_shared_cooldown_is_past() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, "")], true);
    assert_eq!(
        feed(&mut engine, 30, 2_400, neck_then_trunk(1_000), &[]),
        [(30, "neck"), (1_830, "trunk")]
    );
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, "")], true);
    assert_eq!(
        feed(&mut engine, 30, 3_700, |_| "neck", &[]),
        [(30, "neck"), (1_830, "neck"), (3_630, "neck")]
    );
}

/// A line never heard gives the shared cooldown back with its own: the
/// next trigger's line comes at its next message, no sooner than 30 s after
/// the unheard try (`UNHEARD_RETRY_US`); heard, it waits the 30 minutes.
#[test]
fn a_line_never_heard_gives_the_shared_cooldown_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, "")], true);
    assert_eq!(
        feed(&mut engine, 30, 1_800, neck_then_trunk(60), &[30]),
        [(30, "neck"), (60, "trunk")]
    );
}

/// Kept across a short restart as a trigger's own cooldown is, beside its
/// kept hold: never sooner than on a lamp that never restarted.
#[test]
fn the_shared_cooldown_is_kept_across_a_restart() {
    let held = "for = \"1m\"";
    let region = |second| if second < 600 { "neck" } else { "trunk" };
    let other = tempfile::tempdir().unwrap();
    let mut never = Engine::new(vec![regions(other.path(), SHARED, held)], true);
    never
        .keep_holds_in(other.path().join(holds::FILE), BOOT.into(), 0)
        .unwrap();
    assert_eq!(
        feed(&mut never, 0, 2_400, region, &[]),
        [(60, "neck"), (1_860, "trunk")]
    );

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(holds::FILE);
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, held)], true);
    engine.keep_holds_in(file.clone(), BOOT.into(), 0).unwrap();
    assert_eq!(feed(&mut engine, 0, 300, region, &[]), [(60, "neck")]);
    drop(engine);
    let mut engine = Engine::new(vec![regions(dir.path(), SHARED, held)], true);
    let read = engine.keep_holds_in(file, BOOT.into(), 320 * S).unwrap();
    assert_eq!(read, 1, "the neck's hold, with its run");
    assert_eq!(
        feed(&mut engine, 330, 2_400, region, &[]),
        [(1_860, "trunk")]
    );
}

/// 1 minute to 24 hours, and only in a skill with a trigger, as
/// `most_a_day` is.
#[test]
fn the_shared_cooldown_is_bounded() {
    for (top, ok) in [
        ("shared_cooldown = \"1m\"", true),
        ("shared_cooldown = \"24h\"", true),
        ("shared_cooldown = \"59s\"", false),
        ("shared_cooldown = \"25h\"", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("regions");
        regions(dir.path(), "", "");
        let toml = fs::read_to_string(folder.join("skill.toml")).unwrap();
        fs::write(folder.join("skill.toml"), format!("{top}\n{toml}")).unwrap();
        assert_eq!(
            load(&folder).is_ok(),
            ok,
            "{top}: {:?}",
            load(&folder).err()
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("told");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: told\ndescription: A test.\n---\n",
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        "shared_cooldown = \"30m\"\ntool = \"told\"\n\n[permissions]\nspeak = true\n\n[[do]]\nsay = \"Say hi.\"\n",
    )
    .unwrap();
    let why = load(&folder).unwrap_err();
    assert!(why.contains("shared_cooldown"), "{why}");
}

/// 08:00 UTC on 1 Jan 2026, at the engine's clock's zero.
const MORNING_MS: u64 = 1_767_225_600_000 + 8 * 3_600_000;

/// How a run's line ends: heard, or let go unheard by the voice
/// (`Engine::unsaid`) or as an unsent write (`Engine::unwritten`).
#[derive(Clone, Copy, PartialEq)]
enum Ends {
    Heard,
    Unsaid,
    Unwritten,
}

/// Three triggers under a 30-minute `shared_cooldown`: `morning`, the
/// day's first neck line before noon, said in place of `neck`'s
/// (`instead_of`), then `neck` and `trunk`. The neck at 30 s, the trunk
/// from 60 s on, with the morning line ending as `ends`: each run's second
/// and trigger.
fn morning_instead_of_neck(ends: Ends) -> Vec<(u64, &'static str)> {
    instead_of_neck(false, ends)
}

/// As [`morning_instead_of_neck`], with `two`: a second daily trigger,
/// `early`, on the upper arm and also `instead_of = "neck"`, the upper arm
/// said at 60 s and the trunk from 90 s on.
fn instead_of_neck(two: bool, ends: Ends) -> Vec<(u64, &'static str)> {
    let dir = tempfile::tempdir().unwrap();
    // The daily journal keeps to a private folder.
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let folder = dir.path().join("regions");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: regions\ndescription: A test.\n---\n",
    )
    .unwrap();
    let trigger = |name: &str, equals: &str, more: &str| {
        format!(
            "[[trigger]]\nname = \"{name}\"\ntopic = \"humans/posture\"\nfield = \"region\"\n\
             equals = \"{equals}\"\ngap = \"2m\"\ncooldown = \"1m\"\n{more}\n"
        )
    };
    fs::write(
        folder.join("skill.toml"),
        format!(
            "{SHARED}\n{}{}{}{}\
             [permissions]\ntopics = [\"humans/posture\"]\nlight = true\nspeak = true\n\n\
             [stop]\ntool = \"regions_stop\"\ngroup = \"regions\"\nabout = \"Stop the regions.\"\n\n\
             [ask]\npolicy = \"nudge\"\n\n\
             [[do]]\non = \"morning\"\nsay = {{ note = \"Say good morning and mind the neck.\", expires = \"60s\" }}\n\n\
             {}\
             [[do]]\non = \"neck\"\nlight = {{ colour = \"warm\", for = \"5s\" }}\n\n\
             [[do]]\non = \"trunk\"\nlight = {{ colour = \"warm\", for = \"5s\" }}\n",
            trigger(
                "morning",
                "neck",
                "during = { from = \"05:00\", to = \"12:00\" }\nonce_per_day = true\ninstead_of = \"neck\"\n"
            ),
            if two {
                trigger(
                    "early",
                    "upper_arm",
                    "during = { from = \"05:00\", to = \"12:00\" }\nonce_per_day = true\ninstead_of = \"neck\"\n",
                )
            } else {
                String::new()
            },
            trigger("neck", "neck", ""),
            trigger("trunk", "trunk", ""),
            if two {
                "[[do]]\non = \"early\"\nsay = { note = \"Say good morning and mind the arm.\", expires = \"60s\" }\n\n"
            } else {
                ""
            },
        ),
    )
    .unwrap();
    let skill = load(&folder).unwrap();
    let mut engine = Engine::new(vec![skill], true)
        .with_daily_journal(crate::journal(dir.path().join("daily.json")));
    let mut ran = Vec::new();
    for second in (30..=1_800).step_by(30) {
        // Told the time at each message, as a lamp's clock is kept.
        engine.clock(0, second * S, MORNING_MS + second * 1_000);
        let region = match second {
            30 => "neck",
            60 if two => "upper_arm",
            _ => "trunk",
        };
        let text = format!(r#"{{"window_s":300,"bad_share":1.0,"region":"{region}"}}"#);
        for run in engine.observe("humans/posture", second * S, text.as_bytes(), None) {
            if run.calls.is_empty() {
                continue;
            }
            let names: &[&'static str] = if two {
                &["morning", "early", "neck", "trunk"]
            } else {
                &["morning", "neck", "trunk"]
            };
            let name = match run.from {
                Some((at, _)) => names[at],
                other => panic!("a run from {other:?}"),
            };
            ran.push((second, name));
            if name == "morning" || name == "early" {
                match ends {
                    Ends::Heard => {}
                    Ends::Unsaid => assert_eq!(engine.unsaid(&run.skill, second * S), None),
                    Ends::Unwritten => assert!(engine.unwritten(&run.skill)),
                }
            }
        }
        engine.keep_holds(second * S);
    }
    ran
}

/// A morning line said in place of another trigger's (`instead_of`) and
/// never heard (`Engine::unsaid`) gives the shared cooldown back: the mark
/// it left on the trigger it replaced is no run of that trigger's, so an
/// unrelated trigger runs 30 s later (Reviewer-four on #9061).
#[test]
fn an_unsaid_instead_of_run_gives_the_shared_cooldown_back() {
    assert_eq!(
        morning_instead_of_neck(Ends::Unsaid),
        [(30, "morning"), (60, "trunk")]
    );
}

/// As above, given back as an unsent write (`Engine::unwritten`).
#[test]
fn an_unwritten_instead_of_run_gives_the_shared_cooldown_back() {
    assert_eq!(
        morning_instead_of_neck(Ends::Unwritten),
        [(30, "morning"), (60, "trunk")]
    );
}

/// Heard, the morning line holds every trigger the 30 minutes.
#[test]
fn a_heard_instead_of_run_holds_the_shared_cooldown() {
    assert_eq!(morning_instead_of_neck(Ends::Heard), [(30, "morning")]);
}

/// Two daily lines in a row, each said in place of the neck's and each
/// given back (`Engine::unsaid`): the second mark keeps the first given
/// back, so the trunk runs 30 s after the second (Reviewer-four on #9061,
/// on 0a3b8d2025).
#[test]
fn two_unsaid_instead_of_runs_in_a_row_give_the_shared_cooldown_back() {
    assert_eq!(
        instead_of_neck(true, Ends::Unsaid),
        [(30, "morning"), (60, "early"), (90, "trunk")]
    );
}

/// As above, both given back as unsent writes (`Engine::unwritten`).
#[test]
fn two_unwritten_instead_of_runs_in_a_row_give_the_shared_cooldown_back() {
    assert_eq!(
        instead_of_neck(true, Ends::Unwritten),
        [(30, "morning"), (60, "early"), (90, "trunk")]
    );
}

/// Heard, the first holds the second daily line and the trunk the 30
/// minutes.
#[test]
fn a_heard_instead_of_run_holds_a_second_daily_line() {
    assert_eq!(instead_of_neck(true, Ends::Heard), [(30, "morning")]);
}
