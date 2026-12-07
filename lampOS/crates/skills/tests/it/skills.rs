//! Every skill folder in `lampOS/skills/` against its own recordings, the
//! loader's refusals, and the program on a real bus with the body's and the
//! actions part's sockets stood in for.
use lamp_bus::Bus;
use lamp_msgs::{
    BodyGesture, Faces, GestureState, Hand, Light, LightPattern, LightRequest, PatternKind,
    Priority, SkillEvent, SkillStage, Speech, VoiceState,
};
use lamp_skills::{
    Admission, BODY_STEP_US, CLIP_GAP_US, Call, Engine, Permissions, SkillKind, clip_us, load,
    load_all, read_recordings, run_tests, run_tests_at, tools_file,
};
use std::{
    ffi::OsStr,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::{UnixDatagram, UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// How often the program looks at its folder for a change.
const RELOAD: Duration = Duration::from_secs(2);
/// One pass of the program's main loop, which waits at most 250 ms and then
/// takes in every topic, the ring's words and its watches. A check that
/// nothing came waits this long: what the program would wrongly send comes
/// in the pass that took in its cause (#1806). It bounds how soon, and is no
/// proof of absence: a wrong message later than this, as on a loaded
/// runner, passes the check (the reviewer's P3 on #2328).
const ONE_PASS: Duration = Duration::from_millis(300);

/// The program's clock as a test drives it (`--clock-control`,
/// `docs/skills.md`): the host's, and what this test skipped of it. The
/// program's own waits are on it: a skill's `for`, a clip's length, a pose
/// said again, the Policy's 2.5 s, the reload. A skip stands in for a wait
/// the test would sit through; anything after it runs at the host's pace.
/// [`Clock::host`] is the lamp's own instead: no flag, and each skip a real
/// wait, so a few tests still run the waits a lamp runs.
#[derive(Clone)]
pub(super) struct Clock {
    /// The control socket; none on the host's clock.
    socket: Option<PathBuf>,
    skipped_us: Arc<AtomicU64>,
}

impl Clock {
    /// The clock of a program whose control socket is in `root`.
    pub(super) fn at(root: &Path) -> Self {
        Self {
            socket: Some(root.join("clock.sock")),
            skipped_us: Arc::default(),
        }
    }

    /// The host's clock, as on a lamp: the program is given no flag.
    fn host() -> Self {
        Self {
            socket: None,
            skipped_us: Arc::default(),
        }
    }

    /// The flag that hands it to the program, if any.
    pub(super) fn args(&self) -> Vec<&OsStr> {
        self.socket
            .iter()
            .flat_map(|socket| ["--clock-control".as_ref(), socket.as_os_str()])
            .collect()
    }

    /// Now, on the program's clock.
    fn now(&self) -> Instant {
        Instant::now() + Duration::from_micros(self.skipped_us.load(Ordering::SeqCst))
    }

    /// Skips the program's clock `by`, once it has taken in what was
    /// published before.
    pub(super) fn skip(&self, by: Duration) {
        self.skip_after(by, || {});
    }

    /// As [`Clock::skip`], with `between` run once a stand-in's time has
    /// skipped and before the program's has.
    fn skip_after(&self, by: Duration, between: impl FnOnce()) {
        let Some(stream) = self.sent(by, between) else {
            return;
        };
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        assert!(line.contains("now_us"), "{line}");
    }

    /// As [`Clock::skip`], for the skip the program is to end on: it can end
    /// before its answer is whole, or written at all, so the answer is read
    /// and not judged; whether it ended is the test's to check. Answered
    /// whole, 25 of 200 runs of such a test failed beside fourteen busy
    /// processes on a Mac, with `{"` and the stream's end (#1569 row 44).
    fn skip_ending(&self, by: Duration) {
        if let Some(stream) = self.sent(by, || {}) {
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
        }
    }

    /// The skip sent, `between` run first: the stream its answer comes on,
    /// or none on the host's clock, where `by` is slept.
    fn sent(&self, by: Duration, between: impl FnOnce()) -> Option<UnixStream> {
        let Some(socket) = &self.socket else {
            std::thread::sleep(by);
            between();
            return None;
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        let stream = loop {
            match UnixStream::connect(socket) {
                Ok(stream) => break stream,
                Err(error) => {
                    assert!(Instant::now() < deadline, "no clock control: {error}");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        let us = u64::try_from(by.as_micros()).unwrap();
        // Ahead here first: a stand-in that reads it is never behind what
        // the program does once it has skipped.
        self.skipped_us.fetch_add(us, Ordering::SeqCst);
        between();
        writeln!(&stream, r#"{{"skip_us":{us}}}"#).unwrap();
        // A program stuck before its loop fails the test, with why.
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        Some(stream)
    }

    /// Skips the program's clock to `at`, if it is not there yet.
    fn skip_to(&self, at: Instant) {
        self.skip(at.saturating_duration_since(self.now()));
    }

    /// Waits for the program to be up and to have looked at its folder once:
    /// a skip of nothing, which its loop answers; on the host's clock, the
    /// 300 ms it takes.
    fn started(&self) {
        self.skip(if self.socket.is_some() {
            Duration::ZERO
        } else {
            Duration::from_millis(300)
        });
    }
}

fn skills_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of Welcome back in `dir`, with one line of its `skill.toml` changed.
fn welcome_back_with(dir: &Path, from: &str, to: &str) -> PathBuf {
    let skill = dir.join("welcome-back");
    copy(&skills_root().join("welcome-back"), &skill);
    let toml = fs::read_to_string(skill.join("skill.toml")).unwrap();
    assert!(toml.contains(from), "{from}");
    fs::write(skill.join("skill.toml"), toml.replace(from, to)).unwrap();
    skill
}

#[test]
fn every_skill_folder_passes_its_own_recorded_tests() {
    let mut skills = 0;
    for entry in fs::read_dir(skills_root()).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // Every folder loads; a case with no recording yet is not run.
        load(&entry.path()).unwrap_or_else(|why| panic!("{}: {why}", entry.path().display()));
        let (passed, _unrecorded) = run_tests(&entry.path())
            .unwrap_or_else(|why| panic!("{}: {why}", entry.path().display()));
        skills += passed;
    }
    assert!(skills >= 1);
}

#[test]
fn a_recorded_case_fails_when_the_skill_no_longer_does_what_it_expects() {
    let dir = tempfile::tempdir().unwrap();
    // Without the cooldown the lamp greets again at 1,400 s, which the
    // recording says it must not.
    let skill = welcome_back_with(dir.path(), "cooldown = \"20m\"", "cooldown = \"0s\"");
    let why = run_tests(&skill).unwrap_err();
    assert!(why.contains("back-after-ten-minutes"), "{why}");
    // A red light where warm was recorded.
    let skill = welcome_back_with(&dir.path().join("red"), "needs", "needs");
    fs::write(skill.join("lights/warm_glow.toml"), "colour = \"red\"\n").unwrap();
    let why = run_tests(&skill).unwrap_err();
    assert!(why.contains("call 2 is not \"light\""), "{why}");
}

#[test]
fn without_the_skip_nothing_the_skill_starts_is_done() {
    let skill = load(&skills_root().join("welcome-back")).unwrap();
    let mut engine = Engine::new(vec![skill], false);
    let case = skills_root().join("welcome-back/tests/back-after-ten-minutes");
    let mut runs = Vec::new();
    for message in read_recordings(&case).unwrap() {
        runs.extend(engine.observe(
            &message.header.topic,
            message.header.at_us,
            &message.payload,
            message.header.expires_ms,
        ));
    }
    // Each arrival after five minutes away, refused. A refusal does not
    // start the cooldown, so the one at 1,400 s is asked too.
    assert_eq!(runs.len(), 3);
    for run in runs {
        assert!(run.calls.is_empty());
        let stages: Vec<_> = run.events.iter().map(|event| event.stage).collect();
        assert_eq!(
            stages,
            [
                SkillStage::Triggered,
                SkillStage::Asked,
                SkillStage::Answered
            ]
        );
        assert_eq!(run.events[2].allowed, Some(false));
        run.events.iter().for_each(|event| event.check().unwrap());
    }
}

#[test]
fn the_loader_refuses_what_it_cannot_do() {
    let dir = tempfile::tempdir().unwrap();
    for (from, to, why) in [
        ("when = \"appears\"", "when = \"stays\"", "only \"appears\""),
        (
            "topic = \"humans/faces/tracked\"",
            "topic = \"air/state\"",
            "a field and one of",
        ),
        (
            "absent_for = \"5m\"",
            "absent_for = \"five minutes\"",
            "not a duration",
        ),
        (
            "cooldown = \"20m\"",
            "cooldown = \"20m\"\nsound = \"chime\"",
            "unknown field",
        ),
        ("look_at = \"face\"", "gesture = \"dance\"", "not one of"),
        ("[ask]", "[later]", "unknown field"),
        (
            "[ask]",
            "[[do]]\nsay = \"And again.\"\n[ask]",
            "one say or sound a skill",
        ),
        // Words the voice keeps (#939): only what it keeps, only `from`,
        // and still one say a skill.
        (
            "say = { note = \"They are back at their desk. Say only a hello and their name if you know it, in one short line: nothing else.\", expires = \"60s\" }",
            "say = { from = \"calendar\" }",
            "say.from is \"schedule\" or \"tasks\", not \"calendar\"",
        ),
        (
            "say = { note = \"They are back at their desk. Say only a hello and their name if you know it, in one short line: nothing else.\", expires = \"60s\" }",
            "say = { from = \"schedule\", note = \"x\" }",
            "a say table has from and nothing else",
        ),
        // A say that is neither, told in plain words (Fourth on #1033).
        (
            "say = { note = \"They are back at their desk. Say only a hello and their name if you know it, in one short line: nothing else.\", expires = \"60s\" }",
            "say = 5",
            "say is a note in words, or { from = \"schedule\" } or { from = \"tasks\" }",
        ),
        (
            "[ask]",
            "[[do]]\nsay = { from = \"tasks\" }\n[ask]",
            "one say or sound a skill",
        ),
    ] {
        let skill = welcome_back_with(&dir.path().join(why.replace(' ', "_")), from, to);
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    let skill = welcome_back_with(&dir.path().join("light"), "needs", "needs");
    fs::write(skill.join("lights/warm_glow.toml"), "colour = \"gold\"\n").unwrap();
    assert!(load(&skill).unwrap_err().contains("not one of"));
    let skill = welcome_back_with(&dir.path().join("run"), "needs", "needs");
    fs::write(skill.join("run.py"), "").unwrap();
    assert!(load(&skill).unwrap_err().contains("run.py"));
    let skill = dir.path().join("renamed/hello");
    copy(&skills_root().join("welcome-back"), &skill);
    assert!(load(&skill).unwrap_err().contains("folder"));
}

/// A copy of the repository's skill `name` in `dir`, with `from` in its
/// `skill.toml` changed to `to`.
fn repo_skill_with(dir: &Path, name: &str, from: &str, to: &str) -> PathBuf {
    let skill = dir.join(name);
    copy(&skills_root().join(name), &skill);
    let toml = fs::read_to_string(skill.join("skill.toml")).unwrap();
    assert!(toml.contains(from), "{name}: {from}");
    fs::write(skill.join("skill.toml"), toml.replacen(from, to, 1)).unwrap();
    skill
}

/// Head pat wiggle's move (#3997, #4133): passes the body's own check, turns
/// the base alone, at most half the farthest and fastest a move may, in
/// 3.075 s, three quick swings and a softer sway, eased in and out, played
/// as each pet ends and still going as head pat's line begins.
#[test]
fn head_pat_wiggle_is_small_quick_and_the_bases_alone() {
    use lamp_body::moves::{FARTHEST, FASTEST, check, read};
    let skill = skills_root().join("head-pat-wiggle");
    assert_eq!(load(&skill).unwrap().kind, SkillKind::Core);
    let wiggle = read(&skill.join("moves/pat-wiggle.json")).unwrap();
    // The body's own check, as lamp-skills makes it at load and the body
    // again on the mood socket.
    check(&wiggle).unwrap();
    // The base (yaw, joint 2) alone: the head stays still under the hand.
    for frame in &wiggle.frames {
        assert_eq!(
            [frame[0], frame[1], frame[3], frame[4]],
            [0; 4],
            "{frame:?}"
        );
    }
    // At most half the farthest a move may turn the base, and half its speed.
    let yaw: Vec<i16> = wiggle.frames.iter().map(|frame| frame[2]).collect();
    let farthest = yaw.iter().map(|count| count.unsigned_abs()).max().unwrap();
    assert!(farthest * 2 <= FARTHEST[2].unsigned_abs(), "{farthest}");
    let step = f32::from(wiggle.step_ms) / 1_000.0;
    let fastest = yaw
        .windows(2)
        .map(|pair| f32::from(pair[1] - pair[0]).abs() / step)
        .fold(0.0, f32::max);
    assert!(fastest * 2.0 <= FASTEST[2], "{fastest}");
    // About 3 s: the line's first sound comes about 2.5 s after the pet
    // (the lamp check, #4133), so the wiggle is still going as it begins.
    let lasts_ms = (wiggle.frames.len() - 1) * usize::from(wiggle.step_ms);
    assert_eq!(lasts_ms, 3_075);
    // Three quick swings (left, right, left), then a softer sway right and
    // left, eased in and out: small first and last steps.
    let turns = yaw
        .windows(2)
        .filter(|pair| pair[0] != 0 && pair[1] != 0 && pair[0].signum() != pair[1].signum())
        .count();
    assert_eq!(turns, 3, "{yaw:?}");
    for edge in [yaw[1], yaw[yaw.len() - 2]] {
        assert!(edge.unsigned_abs() * 4 <= farthest, "{yaw:?}");
    }
}

/// Head pat's response is chosen in its `skill.toml` (#3997, #4133): its
/// seven lines, one picked each run, said as written; or, by editing that
/// file alone, a purr with light. A list of lines is 2 to 16 different ones.
#[test]
fn head_pats_response_is_chosen_in_its_file() {
    let lines = [
        "Mm, that's nice.",
        "Oh, I like that.",
        "Hehe, that tickles.",
        "Aw, thank you.",
        "That feels good.",
        "Mmm. More of that, please.",
        "Oh, hello to you too.",
    ];
    let toml = fs::read_to_string(skills_root().join("head-pat/skill.toml")).unwrap();
    assert_eq!(
        load(&skills_root().join("head-pat")).unwrap().kind,
        SkillKind::Core
    );
    let say = &toml[toml.find("[[do]]\nsay").unwrap()..toml.find("# A non-word").unwrap()];
    // Its own steps in a skill that runs at each pet, with no gate.
    let runs_of = |permissions: &str, steps: &str| {
        let dir = tempfile::tempdir().unwrap();
        let skill = dir.path().join("head-pat");
        fs::create_dir_all(&skill).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: head-pat\ndescription: A pet.\n---\n",
        )
        .unwrap();
        fs::write(
            skill.join("skill.toml"),
            format!(
                "[permissions]\ntopics = [\"controls/pet\"]\n{permissions}\n\
                 [trigger]\ntopic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n\
                 [ask]\npolicy = \"nudge\"\n{steps}"
            ),
        )
        .unwrap();
        let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
        let mut runs = Vec::new();
        for pet in 0..200u64 {
            let at = 1_000_000 + pet * 1_234_567;
            for (ended, at) in [(false, at), (true, at + 500_000)] {
                let payload = format!("{{\"ended\":{ended}}}");
                runs.extend(engine.observe("controls/pet", at, payload.as_bytes(), Some(500)));
            }
        }
        runs
    };
    let runs = runs_of("speak = true", say);
    assert_eq!(runs.len(), 200);
    let mut said = std::collections::BTreeSet::new();
    for run in &runs {
        let [Call::Words(words)] = run.calls.as_slice() else {
            panic!("{:?}", run.calls);
        };
        assert!(words.exact && words.priority == 8 && words.expires_ms == 3_000);
        assert!(lines.contains(&words.words.as_str()), "{words:?}");
        said.insert(words.words.clone());
    }
    assert_eq!(said.len(), lines.len());
    // The purr with light, from the file's own commented step.
    let purr = &toml[toml.find("# [[do]]\n# cue").unwrap()..];
    let purr: String = purr
        .lines()
        .map(|line| line.trim_start_matches("# "))
        .collect::<Vec<_>>()
        .join("\n");
    let runs = runs_of("speak = true\nlight = true", &purr);
    assert!(runs[0].calls.iter().any(|call| matches!(call, Call::Cue)));
    assert!(
        runs[0]
            .calls
            .iter()
            .any(|call| matches!(call, Call::Light { .. }))
    );
    // A list is 2 to 16 different lines.
    let dir = tempfile::tempdir().unwrap();
    let from = &toml[toml.find("text = [").unwrap()..=toml.find("], priority").unwrap()];
    let many: Vec<String> = (0..17).map(|n| format!("\"Line {n}.\"")).collect();
    for (case, to, why) in [
        (
            "one",
            "text = [\"Mm.\"]".to_owned(),
            "2 to 16 different lines",
        ),
        (
            "same",
            "text = [\"Mm.\", \"Mm.\"]".to_owned(),
            "2 to 16 different lines",
        ),
        (
            "empty",
            "text = [\"Mm.\", \" \"]".to_owned(),
            "1 to 900 bytes",
        ),
        (
            "many",
            format!("text = [{}]", many.join(", ")),
            "2 to 16 different lines",
        ),
    ] {
        let skill = repo_skill_with(&dir.path().join(case), "head-pat", from, &to);
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{case}: {error}");
    }
}

/// The owner, 19 Oct: core skills are always on the lamp, as a phone's own
/// apps; the rest are installed. Desk tutor and its marks wait for the full
/// look in the product. The four wellbeing nudges are core since 25 Oct
/// (the owner: "do all of them"), Sit back since #5208, and the FAQ since
/// #5790. Every one says its version.
#[test]
fn every_skill_folder_says_its_kind_and_version() {
    let skills: Vec<_> = lamp_skills::load_each(&skills_root())
        .into_iter()
        .map(|(folder, skill)| skill.unwrap_or_else(|why| panic!("{}: {why}", folder.display())))
        .collect();
    let named = |kind| -> Vec<&str> {
        skills
            .iter()
            .filter(|skill| skill.kind == kind)
            .map(|skill| skill.name.as_str())
            .collect()
    };
    assert_eq!(
        named(SkillKind::Core),
        [
            "bedtime-morning",
            "comfort-break",
            "dance",
            "dusty-air",
            "faq",
            "feelings",
            "head-pat",
            "head-pat-wiggle",
            "laugh-glance",
            "light-out",
            "light-scenes",
            "light-show",
            "music-sway",
            "night-sleep",
            "not-feeling-well",
            "onboarding",
            "point-light",
            "pose",
            "posture",
            "prepare-unplug",
            "reminders",
            "rest-your-eyes",
            "seen-celebrate",
            "seen-drink",
            "seen-eat",
            "seen-tired",
            "sip-of-water",
            "sit-back",
            "smoky-air",
            "stand-up",
            "startle",
            "stretch-break",
            "stuffy-air",
            "task-news",
            "watch-you-leave",
            "welcome-back",
            "wind-down"
        ]
    );
    assert_eq!(
        named(SkillKind::Installable),
        [
            "desk-tutor",
            "desk-tutor-marks",
            "guard-mode",
            "look-for-things",
            "meal-check",
            "morning-agenda",
            "morning-mail",
            "quiet-focus",
            "tomorrows-plan",
            "who-was-here"
        ]
    );
    // Meal check is 1.0.1 for its `[present.budget]` (#5207), and 1.1.0 for
    // its `[[while]]` on humans/doing (#6543), so the Store's package reaches
    // a lamp that has the one before. Task news is 1.1.0 for its
    // `checking`, `failed_not_started` and `start_unsure` words (#8170),
    // and 1.2.0 for its still-working beats' words. Meal check is 1.2.0
    // and Quiet focus 1.1.0 for the owner's 27 Nov drops (no daily most,
    // budget, rest, hours or others-in-view rule).
    for skill in &skills {
        let version = match skill.name.as_str() {
            "meal-check" | "task-news" => "1.2.0",
            "quiet-focus" => "1.1.0",
            _ => "1.0.0",
        };
        assert_eq!(skill.version.as_deref(), Some(version), "{}", skill.name);
    }
    assert_eq!(
        skills
            .iter()
            .filter(|skill| !skill.enabled)
            .map(|skill| skill.name.as_str())
            .collect::<Vec<_>>(),
        ["comfort-break"],
        "every existing scene and skill retains its enabled default; Comfort break is on only by its [present] (#5207); Bedtime and Morning is on since #5753; the seen reactions are on, silent without the owner's seen_more yes (#6543)"
    );
}

#[test]
fn disabled_skills_enter_neither_tools_nor_body_metadata() {
    let dir = tempfile::tempdir().unwrap();
    // Comfort break, disabled by its own file (on only by its `[present]`).
    let core = load(&skills_root().join("comfort-break")).unwrap();
    assert!(!core.enabled);
    let disabled = load(&skill_with(
        dir.path(),
        "disabled-body",
        "enabled = false\ntool = \"disabled_stretch\"\n[permissions]\nbody = true\n[[do]]\nbody = { gesture = \"stretching\" }\n",
    ))
    .unwrap();
    let quiet = load(&skill_with(
        dir.path(),
        "quiet-tool",
        "tool = \"quiet_note\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Answer briefly.\"\n",
    ))
    .unwrap();
    let moving = load(&skill_with(
        dir.path(),
        "moving-tool",
        "tool = \"small_stretch\"\n[permissions]\nbody = true\n[[do]]\nbody = { gesture = \"stretching\" }\n",
    ))
    .unwrap();
    // Passing the full inventory directly must not advertise disabled
    // tools or include their body grant in the text-origin restriction.
    let mut inventory = vec![core, disabled];
    assert_eq!(tools_file(&inventory), serde_json::json!({"tools":[]}));
    inventory.push(quiet);
    assert_eq!(
        tools_file(&inventory),
        serde_json::json!({"tools":[{"name":"quiet_note","description":"A test."}]}),
        "a catalogue with no enabled body tool keeps its original shape"
    );
    inventory.push(moving);
    assert_eq!(
        tools_file(&inventory),
        serde_json::json!({
            "tools":[
                {"name":"quiet_note","description":"A test."},
                {"name":"small_stretch","description":"A test."}
            ],
            "body":["small_stretch"]
        }),
        "the enabled body tool remains identified for text refusal"
    );
}

/// `kind` is core or installable, installable when it says none; a version
/// is three whole numbers.
#[test]
fn a_skills_kind_and_version_are_read_and_checked() {
    let dir = tempfile::tempdir().unwrap();
    let with = |name: &str, line: &str| {
        skill_with(
            dir.path(),
            name,
            &format!("{line}\n{}", AT_ONCE.trim_start()),
        )
    };
    assert_eq!(
        load(&with("plain", "")).unwrap().kind,
        SkillKind::Installable
    );
    assert_eq!(
        load(&with("own", "kind = \"core\"")).unwrap().kind,
        SkillKind::Core
    );
    assert_eq!(
        load(&with(
            "theirs",
            "kind = \"installable\"\nversion = \"2.13.0\""
        ))
        .unwrap()
        .version
        .as_deref(),
        Some("2.13.0")
    );
    let error = load(&with("app", "kind = \"app\"")).unwrap_err();
    assert!(
        error.contains("\"core\", \"installable\" or \"addon\""),
        "{error}"
    );
    for version in ["1.0", "1.0.0.0", "01.0.0", "1.0.0-beta", "v1.0.0", ""] {
        let error = load(&with("versioned", &format!("version = {version:?}"))).unwrap_err();
        assert!(error.contains("MAJOR.MINOR.PATCH"), "{version}: {error}");
    }
}

/// Least privilege: a skill reads and does only what its `[permissions]`
/// lists; one that reads or does more is not loaded, and why says what it
/// lacks.
#[test]
fn a_skill_reads_and_does_only_what_its_permissions_declare() {
    let dir = tempfile::tempdir().unwrap();
    for (skill, from, to, why) in [
        (
            "welcome-back",
            "topics = [\"humans/faces/tracked\", \"voice/state\"]",
            "topics = [\"humans/faces/tracked\"]",
            "not permitted: a [[while]] reads voice/state, and voice/state is not in [permissions] topics",
        ),
        (
            "welcome-back",
            "topics = [\"humans/faces/tracked\", \"voice/state\"]",
            "topics = [\"voice/state\"]",
            "not permitted: a trigger reads humans/faces/tracked",
        ),
        (
            "welcome-back",
            "speak = true\n",
            "",
            "not permitted: say needs speak = true in [permissions]",
        ),
        (
            "welcome-back",
            "light = true\n",
            "",
            "not permitted: light needs light = true in [permissions]",
        ),
        (
            "welcome-back",
            "body = true\n",
            "",
            "not permitted: body.gaze needs body = true in [permissions]",
        ),
        // A look at a face reads the faces, whatever starts the skill.
        (
            "reminders",
            "topics = [\"schedule/due\", \"humans/faces/tracked\", \"voice/state\"]",
            "topics = [\"schedule/due\", \"voice/state\"]",
            "not permitted: a look at a face reads humans/faces/tracked",
        ),
        // What was heard is a person's words: [again] needs them declared.
        (
            "dance",
            "topics = [\"voice/heard\"]",
            "topics = []",
            "not permitted: [again] reads voice/heard",
        ),
        (
            "dance",
            "body = true\n",
            "",
            "not permitted: body.gesture needs body = true",
        ),
        (
            "stuffy-air",
            "light = true\n",
            "",
            "not permitted: light needs light = true",
        ),
        (
            "task-news",
            "speak = true\n",
            "",
            "not permitted: say needs speak = true",
        ),
        // The camera's picture for the model: `camera`, its own grant.
        (
            "desk-tutor",
            "camera = true\n",
            "",
            "not permitted: look needs camera = true",
        ),
        // Presence alone is not the picture: format 1's `look` still gives
        // it (`a_format_1_look_still_gives_the_picture_and_camera_is_its_own_grant`).
        (
            "desk-tutor",
            "camera = true\n",
            "camera = true\npicture = true\n",
            "unknown field `picture`",
        ),
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"Voice/State\"]",
            "\"Voice/State\" is not a topic",
        ),
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"voice/state\"]",
            "[permissions] topics lists one twice",
        ),
        // An agent's steps carry its words: never a skill's to read (#7267).
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"tasks/step\"]",
            "[permissions] topics: tasks/step is never a skill's to read",
        ),
        // A turn's decision names the tools it called: the same (#7267).
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"voice/decision\"]",
            "[permissions] topics: voice/decision is never a skill's to read",
        ),
        // A turn's exchange with the model: the same (#9211).
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"voice/exchange\"]",
            "[permissions] topics: voice/exchange is never a skill's to read",
        ),
        // What the lamp did, and why, is told on lamp/did and read by the
        // voice's keeper alone (#7757): a skill that read it would be
        // triggered by its own runs.
        (
            "welcome-back",
            "\"voice/state\"]",
            "\"voice/state\", \"lamp/did\"]",
            "[permissions] topics: lamp/did is never a skill's to read",
        ),
        (
            "welcome-back",
            "speak = true\n",
            "speak = true\nactions = [\"Volume-Up\"]\n",
            "\"Volume-Up\" is not a function",
        ),
    ] {
        let folder = dir
            .path()
            .join(why.replace([' ', '/', '[', ']', '"', '`'], "_"));
        let copied = repo_skill_with(&folder, skill, from, to);
        let error = load(&copied).unwrap_err();
        assert!(error.contains(why), "{skill}: {to}: {error}");
    }
    // No table at all: it may do nothing, so a skill that does anything is
    // refused, its first read first.
    let skill = skill_with(dir.path(), "none", "[permissions]\n");
    fs::write(skill.join("skill.toml"), AT_ONCE).unwrap();
    let error = load(&skill).unwrap_err();
    assert!(error.contains("not permitted: a trigger reads"), "{error}");
    // Declaring more than it reads is allowed; the program subscribes only
    // to what it reads.
    let skill = repo_skill_with(
        &dir.path().join("more"),
        "welcome-back",
        "\"voice/state\"]",
        "\"voice/state\", \"air/state\"]",
    );
    let engine = Engine::new(vec![load(&skill).unwrap()], true);
    assert_eq!(engine.topics(), ["humans/faces/tracked", "voice/state"]);
}

/// A skill's read of a linked service (#5288): the skill's only step, from
/// a trigger, its service listed as a read and its voice granted; never a
/// write, never another service, never with a tool or another step.
#[test]
fn a_read_step_reads_only_what_its_permissions_list() {
    let dir = tempfile::tempdir().unwrap();
    let read = |name: &str, permissions: &str, rest: &str, step: &str| {
        let toml = format!(
            "{rest}[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
             [ask]\npolicy = \"nudge\"\n[permissions]\ntopics = [\"voice/state\"]\n{permissions}\
             [[do]]\n{step}\n"
        );
        load(&skill_with(dir.path(), name, &toml))
    };
    const CALENDAR: &str =
        "read = { service = \"google_calendar\", what = \"events\", day = \"tomorrow\" }";
    const GRANT: &str = "speak = true\nservices = { google_calendar = \"read\" }\n";
    let skill = read("evening-calendar", GRANT, "", CALENDAR).unwrap();
    assert_eq!(
        skill
            .permissions
            .services
            .get("google_calendar")
            .map(String::as_str),
        Some("read")
    );
    let step = lamp_skills::service_read::ReadStep {
        service: "google_calendar".into(),
        what: "events".into(),
        day: Some("tomorrow".into()),
        args: serde_json::Map::new(),
        quiet: None,
        order_read_as_none: false,
    };
    let call = Call::ServiceRead(Box::new(step));
    assert_eq!(skill.permissions.refuses(&call), None);
    assert_eq!(
        call.named(),
        (
            "read",
            serde_json::json!({"service": "google_calendar", "what": "events", "day": "tomorrow"})
        )
    );
    // Any linked service with a fixed read: a Drive list. Notion is an MCP
    // service since #5308, read only through its tools, so not a skill's.
    assert!(
        read(
            "notion-plans",
            "speak = true\nservices = { notion = \"read\" }\n",
            "",
            "read = { service = \"notion\", what = \"search\", query = \"plans\" }",
        )
        .is_err()
    );
    read(
        "drive-files",
        "speak = true\nservices = { google_drive = \"read\" }\n",
        "",
        "read = { service = \"google_drive\", what = \"files\", count = 3 }",
    )
    .unwrap();
    for (name, permissions, rest, step, why) in [
        (
            "no-grant",
            "speak = true\n",
            "",
            CALENDAR,
            "read of google_calendar needs services = { google_calendar = \"read\" }",
        ),
        (
            "no-voice",
            "services = { google_calendar = \"read\" }\n",
            "",
            CALENDAR,
            "read needs speak = true",
        ),
        (
            "other-service",
            "speak = true\nservices = { gmail = \"read\" }\n",
            "",
            CALENDAR,
            "read of google_calendar needs",
        ),
        (
            "a-write",
            "speak = true\nservices = { google_calendar = \"write\" }\n",
            "",
            CALENDAR,
            // A write is #6066's, and only with its switch on.
            "a skill's writes are off on this lamp (LAMP_SKILL_WRITES is not on)",
        ),
        (
            "send-only",
            "speak = true\nservices = { \"gmail-app\" = \"read\" }\n",
            "",
            "read = { service = \"gmail-app\", what = \"recent\" }",
            "\"gmail-app\" only sends mail, so it has nothing to read",
        ),
        (
            "drive-text",
            "speak = true\nservices = { google_drive = \"read\" }\n",
            "",
            "read = { service = \"google_drive\", what = \"text\", id = \"f\" }",
            "gives a whole text, which a made skill never reads",
        ),
        (
            "with-light",
            GRANT,
            "",
            &format!("{CALENDAR}\nlight = {{ colour = \"warm\" }}"),
            "read is its skill's only step",
        ),
        (
            "with-tool",
            GRANT,
            "tool = \"evening_calendar\"\n",
            CALENDAR,
            "read is its skill's only step",
        ),
        (
            "a-message",
            "speak = true\nservices = { gmail = \"read\" }\n",
            "",
            "read = { service = \"gmail\", what = \"message\" }",
            "gives a whole text, which a made skill never reads",
        ),
    ] {
        let error = read(name, permissions, rest, step).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
    }
}

/// A made skill's read (#5288) on `room/presence someone = true for 1s`,
/// no cooldown, held each second (lamp-9adf, 5 Nov: four lines a second
/// for each such skill, 912 a minute): once made, its chance is dropped
/// with one journal line while its read is under way and till its local
/// midnight, never said triggered nor asked of the Policy; the next day it
/// comes due again.
#[test]
fn a_read_that_came_due_says_one_line_however_long_its_trigger_holds() {
    let dir = tempfile::tempdir().unwrap();
    let toml = "[trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                for = \"1s\"\n[ask]\npolicy = \"nudge\"\n[permissions]\n\
                topics = [\"room/presence\"]\nspeak = true\n\
                services = { google_calendar = \"read\" }\n[[do]]\n\
                read = { service = \"google_calendar\", what = \"events\", day = \"tomorrow\" }\n";
    let skill = || load(&skill_with(dir.path(), "evening-calendar", toml)).unwrap();
    // 10:00 UTC on a day, the local time UTC.
    const MORNING_MS: u64 = 1_762_336_800_000;
    const SECOND: u64 = 1_000_000;
    const DAY: u64 = 86_400 * SECOND;
    let at = |engine: &mut Engine, at_us: u64, someone: bool| {
        let payload = format!("{{\"someone\":{someone}}}");
        let runs = engine.observe("room/presence", at_us, payload.as_bytes(), None);
        let mut lines: Vec<String> = runs
            .iter()
            .flat_map(|run| &run.events)
            .map(|event| format!("{} {:?}: {}", event.skill, event.stage, event.why))
            .collect();
        lines.extend(engine.take_dropped());
        (runs, lines)
    };
    let held = |engine: &mut Engine, from_s: u64, ticks: u64| {
        let mut lines = Vec::new();
        for second in from_s..from_s + ticks {
            let (runs, said) = at(engine, second * SECOND, true);
            assert!(
                runs.iter()
                    .all(|run| run.calls.is_empty() && run.ask.is_none()),
                "at {second} s: {runs:?}"
            );
            lines.extend(said);
        }
        lines
    };
    // The ask skipped: made at its first second held.
    let mut engine = Engine::new(vec![skill()], true);
    engine.clock(0, 0, MORNING_MS);
    at(&mut engine, 0, true);
    let (runs, lines) = at(&mut engine, SECOND, true);
    assert!(
        matches!(runs[0].calls.as_slice(), [Call::ServiceRead(_)]),
        "{runs:?}"
    );
    assert_eq!(lines.len(), 3, "{lines:?}");
    // Its gate waits: 600 ticks, one line.
    assert_eq!(
        held(&mut engine, 2, 600),
        ["evening-calendar not run: its read is still under way"]
    );
    // Done (read, skipped or stopped): the same hold says nothing more.
    engine.done("evening-calendar");
    assert!(held(&mut engine, 602, 600).is_empty());
    // Gone and back the same day: one line for the new hold.
    at(&mut engine, 1_202 * SECOND, false);
    assert_eq!(
        held(&mut engine, 1_203, 600),
        ["evening-calendar not run: its read came due once today already"]
    );
    // The next local day it comes due again.
    let (runs, _) = at(&mut engine, DAY, true);
    assert!(
        matches!(runs[0].calls.as_slice(), [Call::ServiceRead(_)]),
        "{runs:?}"
    );
    // Asked of the Policy: asked until its yes is made, then never while
    // its read could not run.
    let mut engine = Engine::new(vec![skill()], false).asking_the_policy();
    engine.clock(0, 0, MORNING_MS);
    at(&mut engine, 0, true);
    let (runs, _) = at(&mut engine, SECOND, true);
    assert!(runs[0].ask.is_some(), "{runs:?}");
    // A no, or no answer, leaves the read to come due again.
    let (runs, _) = at(&mut engine, 2 * SECOND, true);
    assert!(runs[0].ask.is_some(), "{runs:?}");
    engine.made("evening-calendar", 2 * SECOND);
    assert_eq!(
        held(&mut engine, 3, 600),
        ["evening-calendar not run: its read is still under way"]
    );
    // A skill mended may try again today; the program's own once a day
    // still says whether it reads.
    engine.done("evening-calendar");
    let mut mended = skill();
    mended.description = "Mended.".into();
    engine.replace(vec![mended]);
    let (runs, _) = at(&mut engine, 604 * SECOND, true);
    assert!(runs[0].ask.is_some(), "{runs:?}");
}

/// The camera's picture is its own grant, `camera` (#3822's gap 1, the
/// helper's decision on #3504, 27 Oct): `look` is presence and face
/// position only, as the protocol's. A format 1 skill that said `look = true`
/// for the picture still loads and runs, and is said as the camera's
/// picture, never as presence; an add-on may ask neither.
#[test]
fn a_format_1_look_still_gives_the_picture_and_camera_is_its_own_grant() {
    let dir = tempfile::tempdir().unwrap();
    // The three repo skills that hand the model the picture ask `camera`.
    for name in ["desk-tutor", "point-light", "look-for-things"] {
        let skill = load(&skills_root().join(name)).unwrap();
        assert!(skill.permissions.camera, "{name}");
        assert!(
            !skill.permissions.look,
            "{name}: presence is not what it reads"
        );
        assert!(skill.permissions.said().contains("camera"), "{name}");
        assert_eq!(skill.permissions.refuses(&Call::Look), None, "{name}");
    }
    // Written before `camera`: `look = true` still gives the picture.
    let older = repo_skill_with(
        &dir.path().join("older"),
        "desk-tutor",
        "camera = true\n",
        "look = true\n",
    );
    let skill = load(&older).unwrap();
    assert!(skill.permissions.look && !skill.permissions.camera);
    assert!(skill.permissions.sees_picture());
    assert_eq!(skill.permissions.refuses(&Call::Look), None);
    assert!(skill.permissions.said().contains("camera"));
    assert!(!skill.permissions.said().contains("look"));
    // Neither: no picture, and the refusal names the grant to ask.
    let none = Permissions::default();
    assert!(
        none.refuses(&Call::Look)
            .unwrap()
            .contains("needs camera = true")
    );
    assert!(!none.sees_picture());
}

/// Format 2 (#3822's gap 7): `look` is the protocol's presence alone. It
/// gives the presence topics without `topics` naming them, and never the
/// picture, which is `camera`'s only. A format this lamp doesn't read is
/// refused by name.
#[test]
fn in_format_2_look_is_presence_alone_and_camera_the_only_picture() {
    let dir = tempfile::tempdir().unwrap();
    let presence = "format = 2\n[permissions]\nlook = true\nlight = true\n\
                    [trigger]\ntopic = \"humans/faces/tracked\"\nwhen = \"appears\"\n\
                    [ask]\npolicy = \"nudge\"\n[[do]]\nlight = { colour = \"warm\", level = 2, for = \"20s\" }\n";
    let skill = load(&skill_with(dir.path(), "presence", presence)).unwrap();
    assert!(skill.permissions.format_2 && skill.permissions.look);
    assert!(!skill.permissions.sees_picture());
    assert_eq!(
        skill.permissions.refuses_reading("humans/faces/tracked"),
        None
    );
    assert_eq!(skill.permissions.refuses_reading("room/stood_up"), None);
    assert!(skill.permissions.refuses_reading("voice/heard").is_some());
    assert!(skill.permissions.said().contains("look"));
    assert!(!skill.permissions.said().contains("camera"));
    assert!(
        skill
            .permissions
            .refuses(&Call::Look)
            .unwrap()
            .contains("needs camera = true")
    );
    let engine = Engine::new(vec![skill], true);
    assert_eq!(engine.topics(), ["humans/faces/tracked"]);
    // The same in format 1 reads no presence: its topic is not listed.
    let older = presence.replace("format = 2\n", "");
    let error = load(&skill_with(&dir.path().join("older"), "presence", &older)).unwrap_err();
    assert!(
        error.contains("humans/faces/tracked is not in [permissions] topics"),
        "{error}"
    );
    // Format 2's picture: desk-tutor with `look` and no `camera` is refused,
    // with `camera` it loads.
    let tutor = |from: &str, to: &str| {
        let copy = repo_skill_with(
            &dir.path().join(to.replace([' ', '\n', '='], "_")),
            "desk-tutor",
            from,
            to,
        );
        let text = fs::read_to_string(copy.join("skill.toml")).unwrap();
        fs::write(copy.join("skill.toml"), format!("format = 2\n{text}")).unwrap();
        load(&copy)
    };
    let error = tutor("camera = true\n", "look = true\n").unwrap_err();
    assert!(error.contains("look needs camera = true"), "{error}");
    assert!(
        tutor("camera = true\n", "camera = true\n")
            .unwrap()
            .permissions
            .sees_picture()
    );
    // A format it doesn't read.
    let error = load(&skill_with(
        &dir.path().join("newer"),
        "presence",
        &presence.replace("format = 2", "format = 3"),
    ))
    .unwrap_err();
    assert!(
        error.contains("format 3 is not one this lamp reads (1 or 2)"),
        "{error}"
    );
}

/// A skill that has the voice say the person's reminder or the news of
/// their work reads those words, so it declares their topic: a skill
/// started by the air could otherwise say the person's reminders at its own
/// moment (the reviewer on #1698, 08:39). It reads them through the voice,
/// so the program does not listen to the topic for it.
#[test]
fn a_say_of_the_persons_reminder_or_task_news_reads_its_topic() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |topics: &str, from: &str| {
        format!(
            "[permissions]\ntopics = [{topics}]\nspeak = true\n\
             [trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [ask]\npolicy = \"reminder\"\n\
             [[do]]\nsay = {{ from = \"{from}\" }}\n"
        )
    };
    for (from, topic) in [("schedule", "schedule/due"), ("tasks", "tasks/status")] {
        let skill = skill_with(
            &dir.path().join(from),
            "stuffy-says",
            &toml("\"air/state\"", from),
        );
        let error = load(&skill).unwrap_err();
        assert_eq!(
            error,
            format!(
                "not permitted: a say from {from} reads {topic}, and {topic} is not in [permissions] topics"
            )
        );
        let skill = skill_with(
            &dir.path().join(format!("{from}-declared")),
            "stuffy-says",
            &toml(&format!("\"air/state\", \"{topic}\""), from),
        );
        let engine = Engine::new(vec![load(&skill).unwrap()], true);
        assert_eq!(engine.topics(), ["air/state"]);
    }
    // Reminders and Task news say those words, and declare them.
    for name in ["reminders", "task-news"] {
        load(&skills_root().join(name)).unwrap();
    }
}

/// A function the model calls is one skill's. The reviewer's probe on
/// #1698 (08:39): an installable `a-dance` with `tool = "dance"`, first by
/// folder, took core Dance's function from the model without a word. Core
/// skills take their tools' names first, then the installable ones by
/// folder, and a skill whose tool's name is taken is not loaded, with why.
#[test]
fn a_tool_is_one_skills_a_core_skills_first() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    copy(&skills_root().join("dance"), &skills.join("dance"));
    let installable = |name: &str, tool: &str| {
        skill_with(
            &skills,
            name,
            &format!(
                "tool = \"{tool}\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Say you will.\"\n"
            ),
        )
    };
    installable("a-dance", "dance");
    installable("b-wiggle", "wiggle");
    installable("c-wiggle", "wiggle");
    let (loaded, errors) = load_all(&skills);
    let names: Vec<&str> = loaded.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["b-wiggle", "dance"]);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(
        errors[0].ends_with(
            "a-dance: its tool \"dance\" is the core skill dance's: a function the model calls is one skill's, \
             a core skill's first"
        ),
        "{errors:?}"
    );
    assert!(
        errors[1].ends_with("c-wiggle: its tool \"wiggle\" is the installable skill b-wiggle's: a function the model calls is one skill's, a core skill's first"),
        "{errors:?}"
    );
    let tools = tools_file(&loaded);
    let dance: Vec<&serde_json::Value> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|tool| tool["name"] == "dance")
        .collect();
    assert_eq!(dance.len(), 1);
    assert!(
        dance[0]["description"]
            .as_str()
            .unwrap()
            .starts_with("When someone asks the lamp to dance"),
        "{tools}"
    );
    let mut engine = Engine::new(loaded, true);
    assert_eq!(
        engine
            .tool("dance", &serde_json::Value::Null, 0)
            .unwrap()
            .skill,
        "dance"
    );
    // The list says so too, as the program loads them.
    let listed = lamp_skills::package::list(&skills).unwrap();
    let line = listed
        .lines()
        .find(|line| line.starts_with("a-dance "))
        .unwrap();
    assert!(
        line.contains("not loaded: its tool \"dance\" is the core skill dance's"),
        "{listed}"
    );
    // Disabled core inventory still reserves its name ahead of the
    // alphabetically earlier installable copy, without exposing a tool.
    let path = skills.join("dance/skill.toml");
    fs::write(
        &path,
        format!("enabled = false\n{}", fs::read_to_string(&path).unwrap()),
    )
    .unwrap();
    let (live, errors) = load_all(&skills);
    assert_eq!(
        live.iter()
            .map(|skill| skill.name.as_str())
            .collect::<Vec<_>>(),
        ["b-wiggle"]
    );
    assert_eq!(errors.len(), 2);
    let inventory = lamp_skills::load_each(&skills);
    assert!(inventory.iter().any(|(_, result)| {
        result
            .as_ref()
            .is_ok_and(|skill| skill.name == "dance" && !skill.enabled)
    }));
    assert_eq!(tools_file(&live)["tools"].as_array().unwrap().len(), 1);
}

/// The tools file is one file whatever order the skills come in: the
/// product's install lists its skills in its own order, the program loads
/// them by folder, and with Pose on the two gave dance, prepare_to_unplug,
/// set_pose and dance, set_pose, prepare_to_unplug (#4135). Its tools and
/// its `body` and `core` lists are in the tools' names' order.
#[test]
fn the_tools_file_is_in_name_order_whatever_order_the_skills_come_in() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    for name in ["dance", "pose", "prepare-unplug"] {
        copy(&skills_root().join(name), &skills.join(name));
    }
    skill_with(
        &skills,
        "a-wave",
        "tool = \"wave\"\n[permissions]\nbody = true\nspeak = true\n[[do]]\nsay = \"Say you will.\"\n",
    );
    let (loaded, errors) = load_all(&skills);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(loaded.len(), 4);
    let mut reversed = loaded.clone();
    reversed.reverse();
    let file = tools_file(&loaded);
    assert_eq!(file, tools_file(&reversed));
    let names = |key: &str| -> Vec<String> {
        file[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                item.get("name")
                    .unwrap_or(item)
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    };
    let tools = names("tools");
    let mut sorted = tools.clone();
    sorted.sort();
    assert_eq!(tools, sorted, "{file}");
    assert!(tools.contains(&"set_pose".to_owned()), "{file}");
    for key in ["body", "core"] {
        let listed = names(key);
        let mut sorted = listed.clone();
        sorted.sort();
        assert_eq!(listed, sorted, "{key}: {file}");
    }
}

/// The gate itself, as the program asks it where each call leaves: the
/// body, the light, the voice and the look each need their permission, and
/// the actions part's functions are the light's with `light`, any other only
/// by name.
#[test]
fn the_permissions_refuse_every_call_and_action_they_do_not_give() {
    let none = Permissions::default();
    let calls = [
        (Call::Gaze { face: None }, "body"),
        (Call::Gesture("nod".into()), "body"),
        (
            Call::Mood {
                mood: "reading".into(),
                lasting_us: 1_000_000,
                toward: None,
                until_spoken: false,
            },
            "body",
        ),
        (
            Call::Light {
                colour: "warm".into(),
                level: None,
                lasting: None,
                pattern: None,
                keep: false,
                until_ends: false,
                no_brighter: false,
            },
            "light",
        ),
        (
            Call::Dim {
                steps: 1,
                until_ends: false,
            },
            "light",
        ),
        (
            Call::Show {
                name: "calm".into(),
                frames: Vec::new(),
            },
            "light",
        ),
        (Call::Say("Hello.".into()), "speak"),
        (
            Call::Words(lamp_skills::Words {
                words: "Hello.".into(),
                exact: true,
                priority: 8,
                expires_ms: 3_600_000,
                question: false,
                may_end_unsaid: false,
                count: None,
            }),
            "speak",
        ),
        (Call::Cue, "speak"),
        (Call::SayFrom(lamp_skills::Source::Tasks, Some(3)), "speak"),
        (
            Call::Sound {
                name: "ding".into(),
                path: "/x/ding.wav".into(),
            },
            "speak",
        ),
        (Call::Look, "camera"),
        (
            Call::Rest(lamp_skills::routine::Rest {
                op: lamp_msgs::ExpressionRestOp::Rest,
                resettle: None,
                during: Some(lamp_skills::daily::Window::parse("22:00", "06:00").unwrap()),
            }),
            "body",
        ),
        (
            Call::Rest(lamp_skills::routine::Rest {
                op: lamp_msgs::ExpressionRestOp::Wake,
                resettle: None,
                during: None,
            }),
            "body",
        ),
        (
            Call::Rest(lamp_skills::routine::Rest {
                op: lamp_msgs::ExpressionRestOp::Cancel,
                resettle: None,
                during: None,
            }),
            "body",
        ),
    ];
    for (call, key) in &calls {
        let why = none.refuses(call).unwrap();
        assert!(why.contains(&format!("needs {key} = true")), "{why}");
        let given = Permissions {
            speak: *key == "speak",
            light: *key == "light",
            body: *key == "body",
            camera: *key == "camera",
            ..Permissions::default()
        };
        assert_eq!(given.refuses(call), None, "{call:?}");
        // Only that one: every other key's calls are still refused.
        for (other, other_key) in &calls {
            if other_key != key {
                assert!(given.refuses(other).is_some(), "{key} gave {other:?}");
            }
        }
    }
    assert_eq!(none.refuses(&Call::AfterSay), None);
    assert_eq!(none.refuses(&Call::Ends), None);
    assert!(none.refuses_reading("voice/state").is_some());
    let lit = Permissions {
        light: true,
        topics: vec!["voice/state".into()],
        ..Permissions::default()
    };
    assert_eq!(lit.refuses_reading("voice/state"), None);
    assert!(lit.refuses_reading("voice/heard").is_some());
    for name in lamp_skills::LIGHT_ACTIONS {
        assert!(none.refuses_action(name).unwrap().contains("light = true"));
        assert_eq!(lit.refuses_action(name), None);
    }
    assert!(
        lit.refuses_action("volume_up")
            .unwrap()
            .contains("not in [permissions] actions")
    );
    let named = Permissions {
        actions: vec!["volume_up".into()],
        ..Permissions::default()
    };
    assert_eq!(named.refuses_action("volume_up"), None);
    assert!(named.refuses_action("light_colour").is_some());
    assert_eq!(none.said(), "nothing");
    assert_eq!(lit.said(), "reads voice/state; light");
    assert!(
        none.refuses_output_limits()
            .unwrap()
            .contains("output_limits = true")
    );
    assert!(
        lit.refuses_output_limits().is_some(),
        "light is not a cap grant"
    );
    let capped = Permissions {
        output_limits: true,
        ..Permissions::default()
    };
    assert_eq!(capped.refuses_output_limits(), None);
    assert_eq!(capped.said(), "output_limits");
    for (call, _) in &calls {
        assert!(
            capped.refuses(call).is_some(),
            "a cap grant allowed {call:?}"
        );
    }
    assert!(capped.refuses_action("caps_put").is_some());
}

#[test]
fn routines_need_each_output_grant_and_their_implicit_voice_read() {
    let dir = tempfile::tempdir().unwrap();
    let text = r#"
enabled = false
[trigger]
topic = "fixture/routine"
field = "ready"
equals = true
[ask]
policy = "nudge"
[permissions]
topics = ["fixture/routine", "voice/state"]
speak = true
body = true
output_limits = true
[limits]
during = { from = "22:00", to = "06:00" }
volume_raw_max = 35
[[do]]
rest = { op = "wake" }
cue = "hum"
"#;
    let folder = skill_with(dir.path(), "routine-check", text);
    let skill = load(&folder).unwrap();
    assert!(!skill.enabled);
    assert_eq!(
        skill.reads(),
        [
            ("fixture/routine".into(), "a trigger"),
            ("voice/state".into(), "a routine's quiet gate")
        ]
    );
    for (from, to, why) in [
        ("speak = true", "speak = false", "needs speak = true"),
        ("body = true", "body = false", "needs body = true"),
        (
            "output_limits = true",
            "output_limits = false",
            "needs output_limits = true",
        ),
        (
            "topics = [\"fixture/routine\", \"voice/state\"]",
            "topics = [\"fixture/routine\"]",
            "a routine's quiet gate reads voice/state",
        ),
        (
            "output_limits = true",
            "output_limits = true\noutputs = true",
            "unknown field `outputs`",
        ),
    ] {
        fs::write(folder.join("skill.toml"), text.replacen(from, to, 1)).unwrap();
        let error = load(&folder).unwrap_err();
        assert!(error.contains(why), "{from}: {error}");
    }
    let loaded = text.replace("enabled = false", "enabled = true");
    fs::write(folder.join("skill.toml"), loaded).unwrap();
    let engine = Engine::new(vec![load(&folder).unwrap()], true);
    assert_eq!(engine.topics(), ["fixture/routine", "voice/state"]);
}

/// A WAV of `frames` frames of a steady `level`, as `spec` says.
fn wav(path: &Path, spec: hound::WavSpec, frames: usize, level: i16) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for _ in 0..frames * usize::from(spec.channels) {
        writer.write_sample(level).unwrap();
    }
    writer.finalize().unwrap();
}

/// What the voice plays: 16-bit mono at 24 kHz.
const MONO: hound::WavSpec = hound::WavSpec {
    channels: 1,
    sample_rate: 24_000,
    bits_per_sample: 16,
    sample_format: hound::SampleFormat::Int,
};

/// A short chime, under the voice.
fn chime(path: &Path) {
    wav(path, MONO, 4_800, 1_000);
}

/// A skill that chimes when someone appears.
const CHIMES: &str = r#"
[trigger]
topic = "humans/faces/tracked"
when = "appears"
[ask]
policy = "hello"
[[do]]
light = { colour = "warm" }
sound = "ding"
"#;

#[test]
fn a_short_sound_loads_and_a_long_loud_or_other_one_is_refused_with_why() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "chime", CHIMES);
    let ding = skill.join("sounds/ding.wav");
    assert_eq!(
        load(&skill).unwrap_err(),
        "sounds/ding.wav: not found",
        "no file yet"
    );
    chime(&ding);
    load(&skill).unwrap();
    for (made, why) in [
        (
            (MONO, 24_000 * 3 + 1, 1_000),
            "not 1 to 72000 frames (3 s at most)",
        ),
        (
            (
                hound::WavSpec {
                    channels: 2,
                    ..MONO
                },
                4_800,
                1_000,
            ),
            "not 16-bit mono PCM at 24000 Hz",
        ),
        (
            (
                hound::WavSpec {
                    sample_rate: 48_000,
                    ..MONO
                },
                4_800,
                1_000,
            ),
            "not 16-bit mono PCM at 24000 Hz",
        ),
        ((MONO, 4_800, 1_100), "louder than -30 dBFS RMS over 10 ms"),
        ((MONO, 4_800, 9_000), "a peak past -12 dBFS"),
    ] {
        let ((spec, frames, level), path) = (made, &ding);
        fs::remove_file(path).unwrap();
        wav(path, spec, frames, level);
        assert_eq!(load(&skill).unwrap_err(), format!("sounds/ding.wav: {why}"));
    }
    fs::remove_file(&ding).unwrap();
    fs::write(&ding, "RIFF, but not").unwrap();
    assert_eq!(load(&skill).unwrap_err(), "sounds/ding.wav: not a WAV file");
    fs::remove_file(&ding).unwrap();
    fs::create_dir(&ding).unwrap();
    assert_eq!(
        load(&skill).unwrap_err(),
        "sounds/ding.wav: not a regular file"
    );
    fs::remove_dir(&ding).unwrap();
    let elsewhere = dir.path().join("elsewhere.wav");
    chime(&elsewhere);
    std::os::unix::fs::symlink(&elsewhere, &ding).unwrap();
    assert_eq!(
        load(&skill).unwrap_err(),
        "sounds/ding.wav: not a regular file"
    );
    fs::remove_file(&ding).unwrap();
    fs::write(&ding, vec![0_u8; 44 + 2 * 72_000 + 4_096 + 1]).unwrap();
    assert!(
        load(&skill)
            .unwrap_err()
            .starts_with("sounds/ding.wav: more than")
    );
    // A name that is no file name, a say beside it, and a tool.
    fs::remove_file(&ding).unwrap();
    chime(&ding);
    for (from, to, why) in [
        (
            r#"sound = "ding""#,
            r#"sound = "../ding""#,
            "not a file name in sounds/",
        ),
        (
            r#"sound = "ding""#,
            "sound = \"ding\"\nsay = \"Hello.\"",
            "one say or sound a skill",
        ),
        (
            "[trigger]",
            "tool = \"chime\"\n[trigger]",
            "sound, in a skill with a tool",
        ),
    ] {
        fs::write(skill.join("skill.toml"), granted(&CHIMES.replace(from, to))).unwrap();
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What the program did with one face.
struct Seen {
    events: Vec<SkillEvent>,
    looked: Option<String>,
    /// Each call to the actions part, in order.
    lights: Vec<String>,
    /// When each call to the actions part was answered.
    lit_at: Vec<Instant>,
    /// When the voice wrote each of its answers.
    answered_at: Vec<Instant>,
    /// What the voice was asked to say.
    asked: Option<String>,
    /// What the body's mood socket was told, for a skill that holds a pose.
    moods: Vec<String>,
    /// What was asked on `light/request`, with the ring standing in.
    requests: Vec<LightRequest>,
}

/// How the program is to light (#940).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ring {
    /// Without `LAMP_LIGHT_REQUESTS`: through the actions part.
    Off,
    /// With it, and a ring that takes `light/request`.
    Asked,
    /// With it, and nothing that takes `light/request`.
    Deaf,
}

/// What happens after the faces.
enum After {
    /// Nothing.
    Nothing,
    /// Nobody in view 300 ms after the faces: before it, the light as
    /// someone else set it, if one is given.
    Leaves(Option<Light>),
    /// The skill's folder removed once the first call to the actions part
    /// is answered, and the reload waited for.
    Removed,
    /// Release the voice's answer only after this many busy refusals have
    /// been observed, so a waiting run does not depend on reply timing.
    VoiceAfterBusyRefusals(usize),
}

/// A hello that greets at once, with the light and the say of Welcome back.
const AT_ONCE: &str = r#"
[trigger]
topic = "humans/faces/tracked"
when = "appears"
near = 0.14
[ask]
policy = "hello"
[[do]]
body = { look_at = "face" }
light = { colour = "warm" }
say = "Greet them."
"#;

/// The program on a bus of its own, its skills folder empty until a hello
/// that greets at once is put in it. The light shows blue at 3. One face is
/// published, and the voice's say service answers with `answers`, a line
/// each, 200 ms apart.
fn the_program(skip: bool, answers: &'static [&'static str]) -> Seen {
    the_program_with(AT_ONCE, skip, answers, 3, 1, if skip { 4 } else { 3 })
}

/// The same with this skill, the light blue at `level`, `faces` lists with a
/// face 50 ms apart, until `wanted` events have come. The actions part
/// keeps a light as the real one does, and says it on `light/state`.
fn the_program_with(
    skill: &str,
    skip: bool,
    answers: &'static [&'static str],
    level: u8,
    faces: usize,
    wanted: usize,
) -> Seen {
    the_program_on(skill, skip, answers, level, faces, wanted, Ring::Off)
}

/// The same, lighting as `lighting` says.
fn the_program_on(
    skill: &str,
    skip: bool,
    answers: &'static [&'static str],
    level: u8,
    faces: usize,
    wanted: usize,
    lighting: Ring,
) -> Seen {
    the_program_timed(
        skill,
        skip,
        answers,
        level,
        faces,
        wanted,
        (lighting, After::Nothing),
        false,
    )
}

/// The same, and then, with `then`, nobody in view 300 ms after the faces:
/// before it, the light as someone else set it, if one is given.
fn the_program_then(
    skill: &str,
    skip: bool,
    answers: &'static [&'static str],
    level: u8,
    faces: usize,
    wanted: usize,
    then: Option<Option<Light>>,
) -> Seen {
    the_program_timed(
        skill,
        skip,
        answers,
        level,
        faces,
        wanted,
        (Ring::Off, then.map_or(After::Nothing, After::Leaves)),
        false,
    )
}

/// The program, lighting as `lighting` says and then as `then` says, with
/// `on_the_host` on the lamp's own clock, not a test's.
#[allow(clippy::too_many_arguments)]
fn the_program_timed(
    skill: &str,
    skip: bool,
    answers: &'static [&'static str],
    level: u8,
    faces: usize,
    wanted: usize,
    (lighting, then): (Ring, After),
    on_the_host: bool,
) -> Seen {
    // Skipping the ask, a hello is still asked of the Policy (the first
    // builder, 30 Oct), and none stands in here: these runs show what a run
    // does once allowed, so their skill asks another question, which
    // `skip` allows at once.
    let skill = &if skip {
        skill.replace("policy = \"hello\"", "policy = \"unprompted\"")
    } else {
        skill.to_owned()
    };
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sk")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let gaze = UnixDatagram::bind(root.join("gaze.sock")).unwrap();
    // The body is told to look before the run's done, so by then it is in
    // the socket.
    gaze.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mood = UnixDatagram::bind(root.join("mood.sock")).unwrap();
    mood.set_read_timeout(Some(Duration::from_millis(1_500)))
        .unwrap();
    let clock = if on_the_host {
        Clock::host()
    } else {
        Clock::at(root)
    };
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let (called, lights) = mpsc::channel();
    let ring = bus.clone();
    std::thread::spawn(move || {
        let mut shown = ring
            .publisher_declared("light/state", &Light::declaration(), "ring")
            .unwrap();
        let mut light = Light::new(true, "blue", level).unwrap();
        for stream in actions.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let call: serde_json::Value = serde_json::from_str(&line).unwrap();
            match call["name"].as_str().unwrap() {
                "light_colour" => {
                    light.on = true;
                    light.colour = call["args"]["colour"].as_str().unwrap().into();
                }
                "light_dimmer" => light.level = light.level.saturating_sub(1).max(1),
                "light_brighter" => light.level = (light.level + 1).min(5),
                "light_off" => light.on = false,
                _ => {}
            }
            shown.publish_json(1, &light).unwrap();
            (&stream)
                .write_all(b"{\"ok\":true,\"result\":{}}\n")
                .unwrap();
            let _ = called.send((line, Instant::now()));
        }
    });
    let voice = UnixListener::bind(root.join("say.sock")).unwrap();
    let (heard, asked) = mpsc::channel();
    let (wrote, written) = mpsc::channel();
    let release_after = match &then {
        After::VoiceAfterBusyRefusals(count) => Some(*count),
        _ => None,
    };
    let (mut release_voice, mut voice_release) = if release_after.is_some() {
        let (release, wait) = mpsc::channel::<()>();
        (Some(release), Some(wait))
    } else {
        (None, None)
    };
    std::thread::spawn(move || {
        for stream in voice.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let _ = heard.send(line);
            if let Some(wait) = voice_release.take()
                && wait.recv_timeout(Duration::from_secs(10)).is_err()
            {
                return;
            }
            for answer in answers {
                if release_after.is_none() {
                    std::thread::sleep(Duration::from_millis(200));
                }
                (&stream)
                    .write_all(format!("{answer}\n").as_bytes())
                    .unwrap();
                let _ = wrote.send(Instant::now());
            }
            if release_after.is_some() {
                return;
            }
        }
    });
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    // The tests' stand-in for lamp-voice's cgroup: their calls are the voice's.
    command.env("LAMP_SKILLS_ANY_ASKER", "on");
    command.args([
        "--dir".as_ref(),
        root.join("skills").as_os_str(),
        "--bus-root".as_ref(),
        root.join("bus").as_os_str(),
        "--gaze-socket".as_ref(),
        root.join("gaze.sock").as_os_str(),
        "--mood-socket".as_ref(),
        root.join("mood.sock").as_os_str(),
        "--actions-socket".as_ref(),
        root.join("actions.sock").as_os_str(),
        "--say-socket".as_ref(),
        root.join("say.sock").as_os_str(),
    ]);
    command.args(clock.args());
    command.env_remove("LAMP_SKILLS_ASK");
    if skip {
        command.env("LAMP_SKILLS_ASK", "skip");
    }
    command.env_remove("LAMP_LIGHT_REQUESTS");
    if lighting != Ring::Off {
        command.env("LAMP_LIGHT_REQUESTS", "on");
        command.args(["--boot-id", "boot-test"]);
    }
    let mut requests =
        (lighting == Ring::Asked).then(|| bus.subscribe(LightRequest::TOPIC, "ring").unwrap());
    // Its sound first, then the skill. On a clock the test moves, put in
    // after the start and found by the reload. On the host's clock, there
    // before the start and loaded at once: the reload would cost `RELOAD`,
    // two real seconds (#1128).
    let put_in = || {
        if skill.contains("sound = \"ding\"") {
            chime(&root.join("skills/hello/sounds/ding.wav"));
        }
        skill_with(&root.join("skills"), "hello", skill);
    };
    if on_the_host {
        put_in();
    }
    let _running = Running(command.spawn().unwrap());
    clock.started();
    if !on_the_host {
        put_in();
        clock.skip(RELOAD);
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while bus.subscribers(Faces::TOPIC).unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the skill was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    // The light as shown just before the face, fresh.
    bus.publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap()
        .publish_json(1, &Light::new(true, "blue", level).unwrap())
        .unwrap();
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    for _ in 0..faces {
        eyes.publish_json(
            1,
            &serde_json::json!({"faces": [{"id": "a1", "xmin": 0.25, "ymin": 0.25,
                "xmax": 0.75, "ymax": 0.5, "confidence": 0.9}]}),
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut first = None;
    if let After::Removed = then {
        first = Some(
            lights
                .recv_timeout(Duration::from_secs(5))
                .expect("no call to the actions part before the removal"),
        );
        fs::remove_dir_all(root.join("skills/hello")).unwrap();
        clock.skip(RELOAD);
    }
    if let After::Leaves(changed) = then {
        std::thread::sleep(Duration::from_millis(300));
        if let Some(light) = changed {
            bus.publisher_declared("light/state", &Light::declaration(), "ring")
                .unwrap()
                .publish_json(1, &light)
                .unwrap();
        }
        eyes.publish_json(1, &serde_json::json!({ "faces": [] }))
            .unwrap();
    }
    // A held pose is said when the say begins and then every second of its
    // `for`: a second on at a time, each pose waited for, until a second
    // brings none.
    let mut buffer = [0u8; 512];
    let mut moods = Vec::new();
    while skill.contains("mood =")
        && let Ok(length) = mood.recv(&mut buffer)
    {
        moods.push(String::from_utf8_lossy(&buffer[..length]).into_owned());
        mood.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        clock.skip(Duration::from_secs(1));
    }
    let mut seen = Vec::new();
    let mut busy_refusals = 0;
    while seen.len() < wanted && Instant::now() < deadline {
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event = message.parse::<SkillEvent>().unwrap();
            if event.why == "not made: its last run is still under way" {
                busy_refusals += 1;
            }
            seen.push(event);
            if release_after == Some(busy_refusals)
                && let Some(release) = release_voice.take()
            {
                release
                    .send(())
                    .expect("voice reply watchdog expired before both refusals");
            }
        }
    }
    assert!(
        release_voice.is_none(),
        "voice reply not released before the fixture deadline: {busy_refusals} busy refusals; {seen:?}"
    );
    let looked = gaze
        .recv(&mut buffer)
        .ok()
        .map(|length| String::from_utf8_lossy(&buffer[..length]).into_owned());
    // And then nothing more.
    while skill.contains("mood =")
        && let Ok(length) = mood.recv(&mut buffer)
    {
        moods.push(String::from_utf8_lossy(&buffer[..length]).into_owned());
    }
    let (lights, lit_at) = first.into_iter().chain(lights.try_iter()).unzip();
    let mut asked_of_the_ring = Vec::new();
    while let Some(Ok(Some(message))) = requests.as_mut().map(|ring| ring.recv(Duration::ZERO)) {
        asked_of_the_ring.push(message.parse().unwrap());
    }
    Seen {
        events: seen,
        looked,
        lights,
        lit_at,
        answered_at: written.try_iter().collect(),
        asked: asked.try_recv().ok(),
        moods,
        requests: asked_of_the_ring,
    }
}

/// A light that dims a step while it greets.
const DIMS: &str = r#"
[trigger]
topic = "humans/faces/tracked"
when = "appears"
[ask]
policy = "hello"
[[do]]
light = { dim = 1 }
say = "Greet them."
"#;

#[test]
fn a_dim_at_the_lowest_level_changes_nothing_and_is_given_back_as_nothing() {
    let seen = the_program_with(
        DIMS,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        1,
        1,
        4,
    );
    let done = &seen.events[3].why;
    assert!(
        done.contains("light given back to on blue at 1: it already was"),
        "{done}"
    );
    assert_eq!(seen.lights.len(), 1, "{:?}", seen.lights);
    // At 3 the dim is given back with one step brighter.
    let seen = the_program_with(
        DIMS,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
    );
    assert!(
        seen.lights[1].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
    assert_eq!(seen.lights.len(), 2, "{:?}", seen.lights);
}

#[test]
fn a_level_is_stepped_to_from_the_level_shown_and_given_back() {
    let to_five = AT_ONCE.replace(
        "light = { colour = \"warm\" }",
        "light = { colour = \"warm\", level = 5 }",
    );
    let seen = the_program_with(
        &to_five,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
    );
    let names: Vec<String> = seen
        .lights
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["name"].to_string())
        .collect();
    // Blue at 3: warm, two steps up to 5, then blue and two steps down to 3.
    assert_eq!(
        names,
        [
            "\"light_colour\"",
            "\"light_brighter\"",
            "\"light_brighter\"",
            "\"light_colour\"",
            "\"light_dimmer\"",
            "\"light_dimmer\""
        ],
        "{:?}",
        seen.lights
    );
    let done = &seen.events[3].why;
    assert!(
        done.contains("light warm: done, to level 5: done, done"),
        "{done}"
    );
    assert!(
        done.contains("light given back to on blue at 3: done, done, done"),
        "{done}"
    );
}

/// #940: with the switch, the light is asked of the ring from the skill
/// and given back by asking with a time already passed; the actions part,
/// which keeps the person's light, is never called.
#[test]
fn with_the_switch_a_skills_light_is_asked_of_the_ring_and_the_persons_never_touched() {
    let to_five = AT_ONCE.replace(
        "light = { colour = \"warm\" }",
        "light = { colour = \"warm\", level = 5 }",
    );
    let words = &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#];
    let seen = the_program_on(&to_five, true, words, 3, 1, 4, Ring::Asked);
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = &seen.events[3].why;
    assert!(
        done.contains("light warm: asked of the ring at level 5"),
        "{done}"
    );
    assert!(
        done.contains("say: spoken; light given back: asked again with a time already passed"),
        "{done}"
    );
    assert_eq!(seen.requests.len(), 2, "{:?}", seen.requests);
    let (asked, back) = (&seen.requests[0], &seen.requests[1]);
    assert_eq!(
        (
            asked.claim.source.as_str(),
            asked.claim.priority,
            asked.claim.clock_id.as_str()
        ),
        ("skill:hello", Priority::Skill, "boot-test")
    );
    assert_eq!(asked.light, Light::new(true, "warm", 5).unwrap());
    assert_eq!(back.light, asked.light);
    let now = lamp_ipc::monotonic_us();
    assert!(!back.claim.holds_at("boot-test", now), "{back:?}");
    assert!(asked.claim.until_us > back.claim.until_us);

    // Without a level, the level the light has; a dim steps down from it.
    let seen = the_program_on(AT_ONCE, true, words, 3, 1, 4, Ring::Asked);
    assert_eq!(seen.requests[0].light, Light::new(true, "warm", 3).unwrap());
    let seen = the_program_on(DIMS, true, words, 3, 1, 4, Ring::Asked);
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    assert_eq!(seen.requests[0].light, Light::new(true, "blue", 2).unwrap());
}

/// With the switch but no ring that takes requests, the light is left as it
/// is, and the run says why.
#[test]
fn with_the_switch_and_nothing_to_take_it_the_light_is_left_and_the_run_says_why() {
    let words = &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#];
    let seen = the_program_on(AT_ONCE, true, words, 3, 1, 4, Ring::Deaf);
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = &seen.events[3].why;
    assert!(
        done.contains("light warm: left alone, since nothing takes light/request (the ring needs LAMP_LIGHT_REQUESTS=on)"),
        "{done}"
    );
    assert!(!done.contains("given back"), "{done}");
    assert!(done.contains("say: spoken"), "{done}");
}

#[test]
fn a_dim_until_it_ends_stays_past_the_says_outcome_until_the_trigger_ends() {
    let until = DIMS.replace("{ dim = 1 }", "{ dim = 1, until = \"ends\" }");
    // The words take a while: two lines between the beginning and the end.
    // Nobody is in view before they end: the dim is given back after both.
    let seen = the_program_then(
        &until,
        true,
        &[
            r#"{"event":"begun","at_us":5}"#,
            r#"{"event":"speaking"}"#,
            r#"{"event":"speaking"}"#,
            r#"{"outcome":"spoken"}"#,
        ],
        3,
        1,
        4,
        Some(None),
    );
    assert_eq!(seen.lights.len(), 2, "{:?}", seen.lights);
    assert!(seen.lights[0].contains("light_dimmer"), "{:?}", seen.lights);
    assert!(
        seen.lights[1].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
    let outcome = *seen.answered_at.last().unwrap();
    assert!(seen.lit_at[0] < outcome && outcome < seen.lit_at[1]);
    let done = &seen.events[3].why;
    assert!(
        done.contains(
            "say: spoken; held until its trigger ended; light given back to on blue at 3: done"
        ),
        "{done}"
    );
}

#[test]
fn a_skill_runs_once_at_a_time_and_says_so_when_it_cannot() {
    // Present and no cooldown: every list with a face triggers it, while the
    // first say still waits on the voice.
    let present = AT_ONCE.replace("when = \"appears\"", "when = \"present\"");
    let seen = the_program_with(
        &present,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        3,
        12,
    );
    let refused = seen
        .events
        .iter()
        .filter(|event| event.why == "not made: its last run is still under way")
        .count();
    assert_eq!(refused, 2, "{:?}", seen.events);
}

fn stages(events: &[SkillEvent]) -> Vec<SkillStage> {
    events.iter().map(|event| event.stage).collect()
}

#[test]
fn the_program_looks_and_lights_with_the_words_and_gives_the_light_back() {
    let seen = the_program(
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
    );
    assert_eq!(
        stages(&seen.events),
        [
            SkillStage::Triggered,
            SkillStage::Asked,
            SkillStage::Answered,
            SkillStage::Done
        ]
    );
    assert_eq!(seen.events[2].allowed, Some(true));
    let done = &seen.events[3].why;
    assert!(done.contains("look at the face: told the body"), "{done}");
    assert!(done.contains("light warm: done"), "{done}");
    assert!(done.contains("say: spoken"), "{done}");
    assert!(done.contains("light given back to on blue at 3"), "{done}");
    assert_eq!(
        seen.asked.as_deref(),
        Some(
            "{\"expires_in_ms\":30000,\"note\":\"Greet them.\",\"priority\":5,\"skill\":\"hello\"}\n"
        )
    );
    assert_eq!(
        seen.looked.as_deref(),
        Some(r#"{"face":{"size":0.25,"turned":0.0,"x":0.0,"y":-0.25}}"#)
    );
    assert_eq!(
        seen.lights,
        [
            "{\"args\":{\"colour\":\"warm\"},\"name\":\"light_colour\",\"op\":\"call\"}\n",
            "{\"args\":{\"colour\":\"blue\"},\"name\":\"light_colour\",\"op\":\"call\"}\n"
        ]
    );
}

/// A skill whose words the voice keeps (#939, (c)): the reminder due.
const FROM_SCHEDULE: &str = r#"
[trigger]
topic = "humans/faces/tracked"
when = "appears"
[ask]
policy = "hello"
[[do]]
light = { colour = "warm" }
say = { from = "schedule" }
"#;

/// #939, (c): `say = { from = "schedule" }` asks the voice for what it
/// keeps, at a reminder's priority, with no words of the skill's own; the
/// light comes with its `begun` and is given back, as for a note.
#[test]
fn a_say_from_the_voices_own_asks_for_it_by_source_and_moves_with_it() {
    let seen = the_program_with(
        FROM_SCHEDULE,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
    );
    assert_eq!(
        seen.asked.as_deref(),
        Some(
            "{\"expires_in_ms\":30000,\"from\":\"schedule\",\"priority\":8,\"skill\":\"hello\"}\n"
        )
    );
    let done = &seen.events[3].why;
    assert!(done.contains("light warm: done"), "{done}");
    assert!(done.contains("say: spoken"), "{done}");
    assert!(done.contains("light given back to on blue at 3"), "{done}");
}

/// #938: the sound is asked of the voice's say service by its absolute
/// path, the light comes with its `begun`, and what the voice says of it is
/// in the run's `done`.
#[test]
fn a_sound_is_asked_of_the_voice_and_its_refusal_is_said_in_the_event() {
    let seen = the_program_with(
        CHIMES,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
    );
    let asked: serde_json::Value = serde_json::from_str(seen.asked.as_deref().unwrap()).unwrap();
    assert_eq!(asked["skill"], "hello");
    assert_eq!(asked["priority"], 5);
    let path = asked["sound"].as_str().unwrap();
    assert!(
        path.starts_with('/') && path.ends_with("/skills/hello/sounds/ding.wav"),
        "{path}"
    );
    assert!(asked.get("note").is_none());
    let done = &seen.events[3].why;
    assert!(done.contains("light warm: done"), "{done}");
    assert!(done.contains("sound: spoken"), "{done}");
    assert!(done.contains("light given back to on blue at 3"), "{done}");
    let refused = the_program_with(
        CHIMES,
        true,
        &[r#"{"outcome":"refused","why":"the lamp is speaking"}"#],
        3,
        1,
        4,
    );
    assert_eq!(
        refused.events[3].why,
        "sound: refused (the lamp is speaking)"
    );
    assert_eq!(refused.lights.len(), 0, "nothing made with a sound refused");
}

/// A skill's reminder (#6066): its run asks the actions part for what is set
/// before it sets anything, and with a list it can't read sets nothing.
const REMINDS: &str = r#"
[trigger]
topic = "humans/faces/tracked"
when = "appears"
[ask]
policy = "hello"
[[do]]
remind = { at = "22:00", words = "Time to drink some water." }
[permissions]
topics = ["humans/faces/tracked"]
actions = ["set_reminder"]
"#;

#[test]
fn a_remind_step_is_made_through_the_actions_part() {
    let seen = the_program_with(REMINDS, true, &[], 3, 1, 4);
    assert_eq!(stages(&seen.events).last(), Some(&SkillStage::Done));
    let done = &seen.events[3].why;
    assert!(
        done.contains("remind at 22:00: not set, what is set could not be read"),
        "{done}"
    );
    assert_eq!(seen.lights.len(), 1, "{:?}", seen.lights);
    let asked: serde_json::Value = serde_json::from_str(&seen.lights[0]).unwrap();
    assert_eq!(asked["name"], "list_reminders");
    assert!(asked.get("caller").is_none());
    assert!(seen.asked.is_none(), "a remind says nothing itself");
}

#[test]
fn a_say_never_begun_moves_nothing_and_changes_no_light() {
    let seen = the_program(true, &[r#"{"outcome":"expired"}"#]);
    assert_eq!(stages(&seen.events).last(), Some(&SkillStage::Done));
    let done = &seen.events[3].why;
    assert_eq!(done, "say: expired");
    assert!(seen.asked.is_some());
    assert_eq!((seen.looked, seen.lights.len()), (None, 0));
}

#[test]
fn the_program_does_nothing_without_the_skip() {
    let seen = the_program(false, &[]);
    assert_eq!(
        stages(&seen.events),
        [
            SkillStage::Triggered,
            SkillStage::Asked,
            SkillStage::Answered
        ]
    );
    assert_eq!(seen.events[2].allowed, Some(false));
    assert_eq!(
        (seen.looked, seen.lights.len(), seen.asked),
        (None, 0, None)
    );
}

/// Everything the tests' own skills read and use, for the tests of other
/// things than permissions: a skill without `[permissions]` may do nothing.
const GRANTED: &str = "\n[permissions]\n\
                       topics = [\"air/indoor\", \"memory/rules\", \"air/state\", \"humans/faces/tracked\", \"schedule/due\", \
                       \"tasks/status\", \"voice/heard\", \"voice/state\"]\n\
                       speak = true\nlight = true\nbody = true\nlook = true\n";

/// `toml` with [`GRANTED`], unless it says its own `[permissions]`.
fn granted(toml: &str) -> String {
    if toml.contains("[permissions]") {
        toml.to_owned()
    } else {
        format!("{toml}{GRANTED}")
    }
}

/// A skill folder named `name` in `dir` with this `skill.toml`, given
/// everything it uses unless it says its own `[permissions]`.
fn skill_with(dir: &Path, name: &str, toml: &str) -> PathBuf {
    let skill = dir.join(name);
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: A test.\n---\n"),
    )
    .unwrap();
    fs::write(skill.join("skill.toml"), granted(toml)).unwrap();
    skill
}

const FACE: &str =
    r#"{"faces":[{"id":"a","xmin":0.25,"ymin":0.25,"xmax":0.75,"ymax":0.5,"confidence":0.9}]}"#;
const NOBODY: &str = r#"{"faces":[]}"#;

/// Stretch break as the skill creator wrote it (#947), its condition with
/// the field named.
const STRETCH: &str = r#"
needs = ["eyes", "body", "light"]
[trigger]
topic = "humans/faces/tracked"
when = "present"
for = "50m"
gap = "2m"
rearm = "leaves"
cooldown = "90m"
[[while]]
topic = "voice/state"
field = "state"
equals = "resting"
[ask]
policy = "nudge"
[[do]]
body = { look_at = "face" }
[[do]]
body = { gesture = "stretching" }
[[do]]
light = { colour = "warm", level = 2, for = "4s" }
"#;

/// Messages as (seconds, topic, payload); the seconds of each run and its calls.
fn runs_at(skill: &Path, messages: &[(u64, &str, &str)]) -> Vec<(u64, Vec<Call>)> {
    let mut engine = Engine::new(vec![load(skill).unwrap()], true);
    let mut runs = Vec::new();
    for (at, topic, payload) in messages {
        for run in engine.observe(topic, at * 1_000_000, payload.as_bytes(), None) {
            runs.push((*at, run.calls));
        }
    }
    runs
}

/// #7442, the Reviewer-lead's P2 on #7450: a skill that would fire on a
/// face's `looking` sees it only with the face-expressions yes, as the
/// program hands it the faces (`Faces::for_skills`).
#[test]
fn a_skill_sees_where_a_face_looks_only_with_the_expressions_yes() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(
        dir.path(),
        "gaze",
        "[trigger]\ntopic = \"humans/faces/tracked\"\neach = \"faces\"\nkey = \"id\"\n\
         field = \"looking\"\nequals = false\nwhen = \"appears\"\n\
         [ask]\npolicy = \"news\"\n[[do]]\nbody = { gesture = \"nod\" }\n",
    );
    let yes = dir.path().join("face-expressions.json");
    let away = r#"{"faces":[{"id":"a","xmin":0.25,"ymin":0.25,"xmax":0.75,"ymax":0.5,"confidence":0.9,"pitch":0.6,"looking":false}]}"#;
    let toward = away.replace("false", "true");
    // Looking at the lamp first, then away: what was there at the start is
    // not news.
    let seen = |yes: &Path| {
        let [first, then] = [toward.as_bytes(), away.as_bytes()]
            .map(|payload| Faces::for_skills(Faces::TOPIC, payload, yes, false).into_owned());
        let text = |payload: &[u8]| String::from_utf8(payload.to_vec()).unwrap();
        runs_at(
            &skill,
            &[
                (0, Faces::TOPIC, &text(&first)),
                (1, Faces::TOPIC, &text(&then)),
            ],
        )
    };
    assert!(seen(&yes).is_empty(), "no yes, no looking");
    fs::write(&yes, r#"{"version":1,"face_expressions":"yes"}"#).unwrap();
    assert_eq!(seen(&yes).len(), 1, "with the yes, looking");
}

/// Someone at the desk each minute from `from` to `to` seconds, gone for
/// 30 s after each of `away`.
fn sitting(from: u64, to: u64, away: &[u64]) -> Vec<(u64, &'static str, &'static str)> {
    let mut messages = Vec::new();
    for at in (from..=to).step_by(60) {
        messages.push((at, Faces::TOPIC, FACE));
        if away.contains(&at) {
            messages.push((at + 30, Faces::TOPIC, NOBODY));
        }
    }
    messages
}

/// #3709: a yawn in the sitting brings Stretch break forward, from 50
/// minutes to 30, with `LAMP_YAWN_SOONER=on`; still once a sitting. Off,
/// or with no yawn, it is as before.
#[test]
fn a_yawn_in_the_sitting_brings_the_stretch_forward_once() {
    let dir = tempfile::tempdir().unwrap();
    // Its sooner's topic is read only as its permissions allow.
    let reading =
        |topics: &str| format!("\n[permissions]\ntopics = [{topics}]\nlight = true\nbody = true\n");
    let with = |toml: &str| {
        format!(
            "{toml}{}",
            reading(r#""humans/faces/tracked", "voice/state", "room/activity""#)
        )
    };
    let sooner_line = "rearm = \"leaves\"\nsooner = { topic = \"room/activity\", field = \"yawns\", above = 0, for = \"30m\" }\n";
    let skill = skill_with(
        dir.path(),
        "stretch-break",
        &with(&STRETCH.replace("rearm = \"leaves\"\n", sooner_line)),
    );
    let unread = format!(
        "{}{}",
        STRETCH.replace("rearm = \"leaves\"\n", sooner_line),
        reading(r#""humans/faces/tracked", "voice/state""#)
    );
    let error = load(&skill_with(
        &dir.path().join("unread"),
        "stretch-break",
        &unread,
    ))
    .unwrap_err();
    assert!(
        error.contains("a trigger's sooner reads room/activity"),
        "{error}"
    );
    let at_desk = |yawns: u32| {
        format!(
            r#"{{"state":"at_desk","for_s":60,"sitting_s":600,"baseline":true,"yawns":{yawns}}}"#
        )
    };
    let (none, one) = (at_desk(0), at_desk(1));
    let runs = |sooner: bool, yawned: &str| {
        let mut messages = vec![(0, "voice/state", r#"{"state":"resting"}"#)];
        messages.extend(sitting(0, 3300, &[]));
        messages.push((600, "room/activity", yawned));
        messages.sort_by_key(|message| message.0);
        let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
        if sooner {
            engine = engine.sooner();
        }
        let mut at = Vec::new();
        for (when, topic, payload) in &messages {
            if !engine
                .observe(topic, when * 1_000_000, payload.as_bytes(), None)
                .is_empty()
            {
                at.push(*when);
            }
        }
        at
    };
    assert_eq!(runs(true, &one), [1800], "brought forward, once");
    assert_eq!(runs(true, &none), [3000], "no yawn: as before");
    assert_eq!(runs(false, &one), [3000], "the switch off: as before");
    // Its line and its for are checked when it loads.
    for (sooner, why) in [
        (
            r#"sooner = { topic = "room/activity", field = "yawns", above = 0, for = "50m" }"#,
            "shorter than the trigger's for",
        ),
        (
            r#"sooner = { topic = "room/activity", field = "yawns", for = "30m" }"#,
            "missing field `above`",
        ),
    ] {
        let toml = with(&STRETCH.replace(
            "rearm = \"leaves\"\n",
            &format!("rearm = \"leaves\"\n{sooner}\n"),
        ));
        let error = load(&skill_with(&dir.path().join("bad"), "stretch-break", &toml)).unwrap_err();
        assert!(error.contains(why), "{sooner}: {error}");
    }
    let toml = with(
        &STRETCH
            .replace("for = \"50m\"\n", "")
            .replace("rearm = \"leaves\"\n", sooner_line),
    );
    let error = load(&skill_with(
        &dir.path().join("no-for"),
        "stretch-break",
        &toml,
    ))
    .unwrap_err();
    assert!(error.contains("give the trigger a for"), "{error}");
}

/// #6543: a trigger's `sooner` may be a list. Each entry alone brings the
/// stretch to its own `for`; with both holding, the shortest wins, whatever
/// the order. One table in a list is the table alone, and each entry is
/// checked when it loads as a single one is.
#[test]
fn a_list_of_sooners_brings_the_trigger_to_the_shortest_holding() {
    let dir = tempfile::tempdir().unwrap();
    let reading =
        |topics: &str| format!("\n[permissions]\ntopics = [{topics}]\nlight = true\nbody = true\n");
    let all = r#""humans/faces/tracked", "voice/state", "room/activity", "humans/doing_more""#;
    let with_sooner = |sooner: &str, topics: &str| {
        format!(
            "{}{}",
            STRETCH.replace(
                "rearm = \"leaves\"\n",
                &format!("rearm = \"leaves\"\nsooner = {sooner}\n")
            ),
            reading(topics)
        )
    };
    let yawn = r#"{ topic = "room/activity", field = "yawns", above = 0, for = "30m" }"#;
    let tired = r#"{ topic = "humans/doing_more", field = "tired_seen", above = 0, for = "40m" }"#;
    // The longer first: the shortest holding wins, not the first.
    let list = format!("[{tired}, {yawn}]");
    let skill = skill_with(
        &dir.path().join("list"),
        "stretch-break",
        &with_sooner(&list, all),
    );
    let runs = |skill: &Path, yawned: bool, tired_seen: bool| {
        let mut messages: Vec<(u64, &str, String)> =
            vec![(0, "voice/state", r#"{"state":"resting"}"#.into())];
        messages.extend(
            sitting(0, 3300, &[])
                .into_iter()
                .map(|(at, topic, payload)| (at, topic, payload.to_string())),
        );
        messages.push((
            600,
            "room/activity",
            format!(
                r#"{{"state":"at_desk","for_s":60,"sitting_s":600,"baseline":true,"yawns":{}}}"#,
                u32::from(yawned)
            ),
        ));
        messages.push((
            600,
            "humans/doing_more",
            format!(r#"{{"tired_seen":{}}}"#, u32::from(tired_seen)),
        ));
        messages.sort_by_key(|message| message.0);
        let mut engine = Engine::new(vec![load(skill).unwrap()], true).sooner();
        let _yes = seen_more_yes(&mut engine, &["stretch-break"]);
        let mut at = Vec::new();
        for (when, topic, payload) in &messages {
            if !engine
                .observe(topic, when * 1_000_000, payload.as_bytes(), None)
                .is_empty()
            {
                at.push(*when);
            }
        }
        at
    };
    assert_eq!(runs(&skill, false, false), [3000], "neither: its own for");
    assert_eq!(
        runs(&skill, true, false),
        [1800],
        "a yawn alone: 30 minutes"
    );
    assert_eq!(runs(&skill, false, true), [2400], "tired alone: 40 minutes");
    assert_eq!(runs(&skill, true, true), [1800], "both: the shortest");
    // One table in a list is the table alone.
    let single = skill_with(
        &dir.path().join("single"),
        "stretch-break",
        &with_sooner(yawn, all),
    );
    let one = skill_with(
        &dir.path().join("one"),
        "stretch-break",
        &with_sooner(&format!("[{yawn}]"), all),
    );
    assert_eq!(
        load(&single).unwrap().triggers,
        load(&one).unwrap().triggers
    );
    for (yawned, tired_seen) in [(false, false), (true, false), (false, true)] {
        assert_eq!(
            runs(&single, yawned, tired_seen),
            runs(&one, yawned, tired_seen)
        );
    }
    // Each entry is checked when it loads.
    for (sooner, topics, why) in [
        (
            format!(
                r#"[{yawn}, {{ topic = "humans/doing_more", field = "tired_seen", above = 0, for = "50m" }}]"#
            ),
            all,
            "shorter than the trigger's for",
        ),
        (
            format!(
                r#"[{yawn}, {{ topic = "humans/doing_more", field = "tired_seen", for = "40m" }}]"#
            ),
            all,
            "missing field `above`",
        ),
        ("[]".to_owned(), all, "not an empty list"),
        (
            list.clone(),
            r#""humans/faces/tracked", "voice/state", "room/activity""#,
            "a trigger's sooner reads humans/doing_more",
        ),
    ] {
        let error = load(&skill_with(
            &dir.path().join("bad"),
            "stretch-break",
            &with_sooner(&sooner, topics),
        ))
        .unwrap_err();
        assert!(error.contains(why), "{sooner}: {error}");
    }
}

/// #6543: a `[[while]]`'s `sooner` lowers its own `above` while another
/// topic's field is past a line, the lowest of those holding; off, or none
/// holding, its own `above`. The journal says it once as it is lowered and
/// once as it goes back, and the loader refuses a sooner on anything but an
/// `above` without `for`, one not lower, an unpermitted topic, an empty list.
#[test]
fn a_whiles_sooner_lowers_its_own_above_to_the_lowest_holding() {
    let dir = tempfile::tempdir().unwrap();
    let all = r#""room/activity", "humans/doing_more""#;
    let with = |condition: &str, topics: &str| {
        format!(
            "needs = [\"light\"]\ntool = \"break_now\"\n[[while]]\ntopic = \"room/activity\"\n\
             field = \"sitting_s\"\n{condition}\n[[do]]\nlight = {{ colour = \"warm\" }}\n\
             [permissions]\ntopics = [{topics}]\nlight = true\n"
        )
    };
    let drank =
        r#"{ topic = "humans/doing_more", field = "drank_seen", above = 1, above_to = 3599 }"#;
    let ate = r#"{ topic = "humans/doing_more", field = "ate_seen", above = 0, above_to = 5399 }"#;
    // The higher first: the lowest holding wins, not the first.
    let condition = format!("above = 7199\nsooner = [{ate}, {drank}]");
    let skill = load(&skill_with(
        &dir.path().join("list"),
        "comfort",
        &with(&condition, all),
    ))
    .unwrap();
    let runs = |on: bool, sitting_s: u32, drank_seen: u32, ate_seen: u32| {
        let engine = Engine::new(vec![skill.clone()], true);
        let mut engine = if on { engine.sooner() } else { engine };
        let _yes = seen_more_yes(&mut engine, &["comfort"]);
        engine.observe(
            "humans/doing_more",
            1_000_000,
            format!(r#"{{"drank_seen":{drank_seen},"ate_seen":{ate_seen}}}"#).as_bytes(),
            None,
        );
        engine.observe(
            "room/activity",
            2_000_000,
            format!(r#"{{"sitting_s":{sitting_s}}}"#).as_bytes(),
            None,
        );
        engine
            .tool("break_now", &serde_json::json!({}), 3_000_000)
            .is_ok()
    };
    assert!(!runs(true, 4000, 0, 0), "none holding: its own 7199");
    assert!(runs(true, 7200, 0, 0), "past its own above");
    assert!(runs(true, 4000, 2, 0), "two drinks: lowered to 3599");
    assert!(!runs(true, 3500, 2, 0), "lowered, not gone");
    assert!(!runs(true, 4000, 1, 0), "one drink is not above 1");
    assert!(runs(true, 5400, 0, 1), "a meal alone: 5399");
    assert!(!runs(true, 4000, 0, 1), "a meal alone: 5399");
    assert!(runs(true, 4000, 2, 1), "both: the lowest");
    assert!(!runs(false, 4000, 2, 1), "switch off: its own above");
    assert!(runs(false, 7200, 2, 1), "switch off: its own above");

    // The journal: once lowered, nothing on the same, once back.
    let mut engine = Engine::new(vec![skill.clone()], true).sooner();
    let _yes = seen_more_yes(&mut engine, &["comfort"]);
    engine.observe("room/activity", 0, br#"{"sitting_s":100}"#, None);
    assert!(engine.take_dropped().is_empty());
    engine.observe("humans/doing_more", 1_000_000, br#"{"drank_seen":2}"#, None);
    assert_eq!(
        engine.take_dropped(),
        [
            "comfort while room/activity sitting_s above 7199 lowered to 3599 \
             (sooner humans/doing_more drank_seen above 1)"
        ]
    );
    engine.observe("room/activity", 2_000_000, br#"{"sitting_s":200}"#, None);
    engine.observe("humans/doing_more", 3_000_000, br#"{"drank_seen":3}"#, None);
    engine.tick(4_000_000);
    assert!(engine.take_dropped().is_empty(), "said once");
    engine.observe("humans/doing_more", 5_000_000, br#"{"drank_seen":0}"#, None);
    assert_eq!(
        engine.take_dropped(),
        ["comfort while room/activity sitting_s above 7199 again, from 3599: no sooner holds"]
    );
    // A value that runs out lets it go back too, on a tick.
    engine.observe(
        "humans/doing_more",
        6_000_000,
        br#"{"drank_seen":2,"ate_seen":1}"#,
        Some(10_000),
    );
    assert_eq!(engine.take_dropped().len(), 1);
    engine.tick(17_000_000);
    assert_eq!(
        engine.take_dropped(),
        ["comfort while room/activity sitting_s above 7199 again, from 3599: no sooner holds"]
    );
    // Off: no line.
    let mut off = Engine::new(vec![skill.clone()], true);
    let _off_yes = seen_more_yes(&mut off, &["comfort"]);
    off.observe("humans/doing_more", 1_000_000, br#"{"drank_seen":2}"#, None);
    assert!(off.take_dropped().is_empty());

    // One table is a list of that one table.
    let single = load(&skill_with(
        &dir.path().join("single"),
        "comfort",
        &with(&format!("above = 7199\nsooner = {drank}"), all),
    ))
    .unwrap();
    let one = load(&skill_with(
        &dir.path().join("one"),
        "comfort",
        &with(&format!("above = 7199\nsooner = [{drank}]"), all),
    ))
    .unwrap();
    let allowed = |skill: &lamp_skills::Skill, drank_seen: u32| {
        let mut engine = Engine::new(vec![skill.clone()], true).sooner();
        let _yes = seen_more_yes(&mut engine, &["comfort"]);
        engine.observe(
            "humans/doing_more",
            0,
            format!(r#"{{"drank_seen":{drank_seen}}}"#).as_bytes(),
            None,
        );
        engine.observe("room/activity", 0, br#"{"sitting_s":4000}"#, None);
        engine.tool("break_now", &serde_json::json!({}), 1).is_ok()
    };
    for drank_seen in [0, 2] {
        assert_eq!(allowed(&single, drank_seen), allowed(&one, drank_seen));
    }
    assert!(allowed(&one, 2) && !allowed(&one, 0));

    // Refused when it loads.
    for (condition, topics, why) in [
        (
            format!("equals = 7199\nsooner = {drank}"),
            all,
            "give it an above",
        ),
        (
            format!("below = 7199\nsooner = {drank}"),
            all,
            "give it an above",
        ),
        (
            format!("above = 7199\nfor = \"1m\"\nsooner = {drank}"),
            all,
            "not with its for",
        ),
        (
            format!("above = 3599\nsooner = {drank}"),
            all,
            "below the [[while]]'s above",
        ),
        (
            format!("above = 3000\nsooner = {drank}"),
            all,
            "below the [[while]]'s above",
        ),
        (
            "above = 7199\nsooner = []".to_owned(),
            all,
            "not an empty list",
        ),
        (
            "above = 7199\nsooner = { topic = \"humans/doing_more\", field = \"drank_seen\", above = 1 }"
                .to_owned(),
            all,
            "missing field `above_to`",
        ),
        (
            "above = 7199\nsooner = { topic = \"humans/doing_more\", field = \"drank_seen\", above = 1, above_to = 3599, equals = 2 }"
                .to_owned(),
            all,
            "unknown field `equals`",
        ),
        (
            condition.clone(),
            r#""room/activity""#,
            "a [[while]]'s sooner reads humans/doing_more",
        ),
    ] {
        let error = load(&skill_with(
            &dir.path().join("bad"),
            "comfort",
            &with(&condition, topics),
        ))
        .unwrap_err();
        assert!(error.contains(why), "{condition}: {error}");
    }
}

/// #6543: Stretch break's `[[while]]` on `humans/doing` waits for 30
/// minutes of no stretch seen. Its yawn sooner is dropped (#9053, the
/// owner, 30 Nov: "drop it", yawns seen while they talked): with lamp-seen
/// saying nothing seen, a yawn no longer brings the stretch forward, it
/// comes at its own 50 minutes; a stretch seen at 26 minutes holds it past
/// the sitting's end at 55.
#[test]
fn a_yawn_no_longer_brings_the_stretch_forward() {
    let skill = load(&skills_root().join("stretch-break")).unwrap();
    let yawned = r#"{"state":"at_desk","for_s":60,"sitting_s":600,"baseline":true,"yawns":1}"#;
    let runs = |stretched_at: Option<u64>| {
        let mut messages: Vec<(u64, &str, String)> =
            vec![(0, "voice/state", r#"{"state":"resting"}"#.into())];
        // lamp-seen's word first at each 30 s, before the faces of that second.
        for at in (0..=3300).step_by(30) {
            let stretch = stretched_at.filter(|seen| at >= *seen);
            let break_s = stretch.map_or(at, |seen| at - seen);
            messages.push((
                at,
                "humans/doing",
                format!(
                    r#"{{"drank_s_ago":{at},"ate_s_ago":{at},"break_s_ago":{break_s},"last":"{}","confidence":0.9}}"#,
                    if stretch.is_some() { "break" } else { "none" }
                ),
            ));
        }
        messages.extend(
            sitting(0, 3300, &[])
                .into_iter()
                .map(|(at, topic, payload)| (at, topic, payload.to_string())),
        );
        messages.push((600, "room/activity", yawned.into()));
        messages.sort_by_key(|message| message.0);
        let mut engine = Engine::new(vec![skill.clone()], true).sooner();
        let mut at = Vec::new();
        for (when, topic, payload) in &messages {
            let lasting = (*topic == "humans/doing").then_some(90_000);
            // A run that makes its calls, not a chance let go.
            if engine
                .observe(topic, when * 1_000_000, payload.as_bytes(), lasting)
                .iter()
                .any(|run| !run.calls.is_empty())
            {
                at.push(*when);
            }
        }
        at
    };
    assert_eq!(runs(None), [3000], "nothing seen: its own 50 minutes");
    // A stretch seen at 26 minutes holds it at 50 (24 minutes of no
    // stretch), through the rest of this sitting: 29 minutes at its end at
    // 55, short of the 30.
    assert_eq!(
        runs(Some(1560)),
        Vec::<u64>::new(),
        "a stretch seen at 26 minutes"
    );
}

/// #940 item 3: a light file's pattern is loaded into its call, its kind's
/// period when it names none and a low of 1; a kind the ring does not play,
/// a pattern without the light's level, a low at the level or a period out
/// of bounds are refused when the skill loads.
#[test]
fn a_light_files_pattern_is_loaded_and_held_to_its_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let with_light = |name: &str, light: &str| {
        let skill = skill_with(
            dir.path(),
            name,
            &STRETCH.replace(
                r#"light = { colour = "warm", level = 2, for = "4s" }"#,
                r#"light = "glow""#,
            ),
        );
        fs::create_dir_all(skill.join("lights")).unwrap();
        fs::write(skill.join("lights/glow.toml"), light).unwrap();
        skill
    };
    let skill = with_light(
        "calm",
        "colour = \"warm\"\nlevel = 3\nfor = \"4s\"\npattern = { kind = \"breathe\" }\n",
    );
    let mut messages = vec![(0, "voice/state", r#"{"state":"resting"}"#)];
    messages.extend(sitting(0, 3300, &[600, 1800]));
    messages.sort_by_key(|message| message.0);
    let runs = runs_at(&skill, &messages);
    assert_eq!(
        runs[0].1[2],
        Call::Light {
            colour: "warm".into(),
            level: Some(3),
            lasting: Some("4s".into()),
            pattern: Some(LightPattern {
                kind: PatternKind::Breathe,
                period_ms: LightPattern::BREATHE_DEFAULT_MS,
                low: 1,
            }),
            keep: false,
            until_ends: false,
            no_brighter: false,
        }
    );
    let candle = with_light(
        "fire",
        "colour = \"orange\"\nlevel = 4\npattern = { kind = \"candle\", period = \"2s\" }\n",
    );
    load(&candle).unwrap();
    for (name, light, why) in [
        (
            "blinks",
            "colour = \"warm\"\nlevel = 3\npattern = { kind = \"blink\" }\n",
            "not breathe, candle or pulse",
        ),
        (
            "levelless",
            "colour = \"warm\"\npattern = { kind = \"breathe\" }\n",
            "needs the light's level",
        ),
        (
            "flat",
            "colour = \"warm\"\nlevel = 3\npattern = { kind = \"breathe\", low = 3 }\n",
            "under the light's level",
        ),
        (
            "low-candle",
            "colour = \"warm\"\nlevel = 4\npattern = { kind = \"candle\", low = 2 }\n",
            "only a breath takes low",
        ),
        (
            "dim-candle",
            "colour = \"warm\"\nlevel = 2\npattern = { kind = \"candle\" }\n",
            "a candle flickers at level 3 and up",
        ),
        (
            "anxious",
            "colour = \"warm\"\nlevel = 3\npattern = { kind = \"breathe\", period = \"3s\" }\n",
            "4000 to 12000 ms",
        ),
    ] {
        let error = load(&with_light(name, light)).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
    }
}

#[test]
fn present_for_a_while_through_short_dropouts_once_a_sitting_and_only_while_resting() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stretch-break", STRETCH);
    let resting = (0, "voice/state", r#"{"state":"resting"}"#);
    let mut messages = vec![resting];
    messages.extend(sitting(0, 3300, &[600, 1800]));
    // They leave for five minutes and sit 55 minutes more: within the
    // cooldown, nothing.
    messages.push((3400, Faces::TOPIC, NOBODY));
    messages.extend(sitting(3700, 7000, &[]));
    messages.sort_by_key(|message| message.0);
    let runs = runs_at(&skill, &messages);
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].0, 3000);
    assert_eq!(
        runs[0].1,
        [
            Call::Gaze {
                face: Some((0.0, -0.25, 0.25))
            },
            Call::Gesture("stretching".into()),
            Call::Light {
                colour: "warm".into(),
                level: Some(2),
                lasting: Some("4s".into()),
                pattern: None,
                keep: false,
                until_ends: false,
                no_brighter: false,
            }
        ]
    );
    // Talking at the fiftieth minute: its chance this sitting is gone, and
    // the next sitting, with no cooldown begun, has its own.
    let mut talking = messages.clone();
    talking.push((2950, "voice/state", r#"{"state":"speaking"}"#));
    talking.push((3100, "voice/state", r#"{"state":"resting"}"#));
    talking.sort_by_key(|message| message.0);
    let runs = runs_at(&skill, &talking);
    assert_eq!(runs.iter().map(|run| run.0).collect::<Vec<_>>(), [6700]);
    // A dropout longer than the gap begins the sitting again: 50 minutes
    // from 1,320 s is past the end.
    let mut broken: Vec<_> = sitting(0, 3300, &[])
        .into_iter()
        .filter(|message| !(1000..1300).contains(&message.0))
        .collect();
    broken.push(resting);
    broken.push((1001, Faces::TOPIC, NOBODY));
    broken.sort_by_key(|message| message.0);
    assert!(runs_at(&skill, &broken).is_empty());
}

/// #1021's rule for every skill, Stretch break's case: someone talking
/// when the moment comes, and the lamp acts once the talk ends, within the
/// same sitting and its `wait`, instead of spending its chance.
#[test]
fn a_chance_held_back_by_a_talk_waits_for_its_end_within_the_wait() {
    let dir = tempfile::tempdir().unwrap();
    let waiting = STRETCH.replace("cooldown = \"90m\"", "cooldown = \"90m\"\nwait = \"10m\"");
    let skill = skill_with(dir.path(), "stretch-break", &waiting);
    let mut messages = vec![(0, "voice/state", r#"{"state":"resting"}"#)];
    messages.extend(sitting(0, 4000, &[]));
    // Talking from before the fiftieth minute to 3,100 s: it stretches at
    // the first face after the talk, once.
    let mut talking = messages.clone();
    talking.push((2950, "voice/state", r#"{"state":"speaking"}"#));
    talking.push((3100, "voice/state", r#"{"state":"resting"}"#));
    talking.sort_by_key(|message| message.0);
    let runs = runs_at(&skill, &talking);
    assert_eq!(runs.iter().map(|run| run.0).collect::<Vec<_>>(), [3120]);
    // A talk that outlasts the wait (from 3,000 s, ten minutes, to 3,600 s):
    // the chance is spent, as without one, and the journal's one line
    // saying so is all that runs (#2861).
    let mut long = messages.clone();
    long.push((2950, "voice/state", r#"{"state":"speaking"}"#));
    long.push((3700, "voice/state", r#"{"state":"resting"}"#));
    long.sort_by_key(|message| message.0);
    let runs = runs_at(&skill, &long);
    assert!(runs.len() == 1 && runs[0].1.is_empty(), "{runs:?}");
    // They leave during the talk, longer than the gap: the sitting and its
    // chance are over, and the next sitting has 50 minutes of its own.
    let mut gone: Vec<_> = talking
        .iter()
        .copied()
        .filter(|message| !(message.1 == Faces::TOPIC && (3000..3300).contains(&message.0)))
        .collect();
    gone.push((3001, Faces::TOPIC, NOBODY));
    gone.sort_by_key(|message| message.0);
    assert!(
        runs_at(&skill, &gone).is_empty(),
        "{:?}",
        runs_at(&skill, &gone)
    );
    // Without `wait`, as before: the chance is spent.
    let plain = skill_with(&dir.path().join("plain"), "stretch-break", STRETCH);
    assert!(runs_at(&plain, &talking).is_empty());
    // `wait` needs a chance to keep, and is bounded.
    for (toml, why) in [
        (
            waiting.replace("rearm = \"leaves\"\n", ""),
            "wait goes with rearm",
        ),
        (
            waiting.replace("wait = \"10m\"", "wait = \"2h\""),
            "at most 1h",
        ),
    ] {
        let error = load(&skill_with(&dir.path().join("bad"), "stretch-break", &toml)).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn a_field_above_a_line_for_a_while_once_a_spell_and_only_with_someone_there() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(
        dir.path(),
        "stuffy-air",
        r#"
needs = ["air", "eyes", "light"]
[trigger]
topic = "air/state"
field = "co2_ppm"
above = 1200
for = "10m"
rearm = "ends"
cooldown = "1h"
[[while]]
topic = "humans/faces/tracked"
present = true
[ask]
policy = "nudge"
[[do]]
light = { dim = 1, until = "ends" }
"#,
    );
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    let low = r#"{"co2_ppm":800,"feel":"fresh"}"#;
    let mut messages = Vec::new();
    for at in (0..=1500).step_by(60) {
        messages.push((at, Faces::TOPIC, FACE));
        messages.push((at, "air/state", high));
    }
    let runs = runs_at(&skill, &messages);
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].0, 600);
    assert_eq!(
        runs[0].1,
        [Call::Dim {
            steps: 1,
            until_ends: true
        }]
    );
    // Nobody at the desk: nothing.
    let alone: Vec<_> = messages
        .iter()
        .filter(|message| message.1 != Faces::TOPIC)
        .copied()
        .collect();
    assert!(runs_at(&skill, &alone).is_empty());
    // A rise of five minutes: nothing.
    let mut short = Vec::new();
    for at in (0..=1500).step_by(60) {
        short.push((at, Faces::TOPIC, FACE));
        short.push((at, "air/state", if at < 300 { high } else { low }));
    }
    assert!(runs_at(&skill, &short).is_empty());
}

#[test]
fn an_expired_face_is_not_looked_at_and_the_other_steps_still_run() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(
        dir.path(),
        "stuffy-look",
        r#"
[trigger]
topic = "air/state"
field = "co2_ppm"
above = 1200
for = "10m"
rearm = "ends"
[ask]
policy = "nudge"
[[do]]
body = { look_at = "face" }
light = { dim = 1 }
"#,
    );
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    let mut messages: Vec<_> = (0..=600)
        .step_by(60)
        .map(|at| (at, "air/state", high))
        .collect();
    // A face seen once, at the start: its two seconds are long over at 600 s.
    messages.insert(0, (0, Faces::TOPIC, FACE));
    let dim = Call::Dim {
        steps: 1,
        until_ends: false,
    };
    assert_eq!(runs_at(&skill, &messages), [(600, vec![dim.clone()])]);
    // The same face seen at 600 s, just before the air: looked at.
    messages.insert(messages.len() - 1, (600, Faces::TOPIC, FACE));
    let gaze = Call::Gaze {
        face: Some((0.0, -0.25, 0.25)),
    };
    assert_eq!(runs_at(&skill, &messages), [(600, vec![gaze, dim])]);
}

#[test]
fn a_look_at_a_face_subscribes_to_the_faces_whatever_the_trigger() {
    let dir = tempfile::tempdir().unwrap();
    let skill = |name: &str, step: &str| {
        let toml = format!(
            "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [ask]\npolicy = \"nudge\"\n[[do]]\n{step}\n"
        );
        load(&skill_with(dir.path(), name, &toml)).unwrap()
    };
    let looks = Engine::new(vec![skill("looks", "body = { look_at = \"face\" }")], true);
    assert_eq!(looks.topics(), ["air/state", Faces::TOPIC]);
    let dims = Engine::new(vec![skill("dims", "light = { dim = 1 }")], true);
    assert_eq!(dims.topics(), ["air/state"]);
}

/// Air above the line, with a condition that someone has been at the desk
/// for 30 s.
fn sat_for_thirty(dir: &Path, name: &str, condition: &str) -> PathBuf {
    skill_with(
        dir,
        name,
        &format!(
            "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [[while]]\n{condition}\nfor = \"30s\"\n\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n"
        ),
    )
}

#[test]
fn a_timed_condition_begins_again_after_its_value_expired() {
    let dir = tempfile::tempdir().unwrap();
    let skill = sat_for_thirty(
        dir.path(),
        "sat",
        "topic = \"humans/faces/tracked\"\npresent = true",
    );
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    // A face at 0 s, its list lasting 2 s, then nothing until 31 s: the 29 s
    // between are not 30 s of someone there.
    let gap = [
        (0, Faces::TOPIC, FACE),
        (31, Faces::TOPIC, FACE),
        (31, "air/state", high),
    ];
    assert!(runs_at(&skill, &gap).is_empty());
    // A face every second for 31 s is.
    let mut held: Vec<_> = (0..=31).map(|at| (at, Faces::TOPIC, FACE)).collect();
    held.push((31, "air/state", high));
    assert_eq!(runs_at(&skill, &held).len(), 1);
}

#[test]
fn a_not_equals_condition_holds_while_the_field_is_anything_else_for_its_time() {
    let dir = tempfile::tempdir().unwrap();
    let skill = sat_for_thirty(
        dir.path(),
        "unspoken",
        "topic = \"voice/state\"\nfield = \"state\"\nnot_equals = \"speaking\"",
    );
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    let state = |text: &str| format!("{{\"state\":\"{text}\"}}");
    let (speaking, listening, resting) = (state("speaking"), state("listening"), state("resting"));
    // The lamp spoke at 0 s; then the room's talk and rest, never the lamp,
    // for 31 s: 30 s without speaking.
    let mut quiet: Vec<(u64, &str, &str)> = vec![(0, "voice/state", speaking.as_str())];
    quiet.extend((1..=31).map(|at| {
        let value = if at % 3 == 0 {
            listening.as_str()
        } else {
            resting.as_str()
        };
        (at, "voice/state", value)
    }));
    quiet.push((31, "air/state", high));
    assert_eq!(runs_at(&skill, &quiet).len(), 1);
    // The same, but the lamp speaking again at 10 s: 21 s is not 30 s.
    let mut spoke: Vec<(u64, &str, &str)> = quiet.clone();
    spoke[10] = (10, "voice/state", speaking.as_str());
    assert!(runs_at(&skill, &spoke).is_empty());
    // not_equals stands alone: with equals it is refused.
    let both = skill_with(
        dir.path(),
        "both",
        "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
         [[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\nnot_equals = \"speaking\"\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nlight = { dim = 1 }\n",
    );
    assert!(load(&both).unwrap_err().contains("not_equals"));
}

/// #1677: `unknown = "holds"` holds while its topic has said nothing yet
/// (a lamp without the rules), never on a value that says otherwise, and
/// not on one that has run out; left out, a silent topic holds nothing.
#[test]
fn an_unknown_holds_condition_holds_only_while_its_topic_has_said_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |unknown: &str| {
        format!(
            "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [[while]]\ntopic = \"memory/rules\"\nfield = \"keep_light_on\"\nnot_equals = true\n{unknown}\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n"
        )
    };
    let holds = skill_with(dir.path(), "holds", &toml("unknown = \"holds\"\n"));
    let plain = skill_with(dir.path(), "plain", &toml(""));
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    // Nothing on memory/rules: only the skill asked to hold runs.
    assert_eq!(runs_at(&holds, &[(1, "air/state", high)]).len(), 1);
    assert!(runs_at(&plain, &[(1, "air/state", high)]).is_empty());
    // Asked to keep the light on: neither runs; not asked: both do.
    for (rules, runs) in [
        (r#"{"keep_light_on":true}"#, 0),
        (r#"{"keep_light_on":false}"#, 1),
    ] {
        for skill in [&holds, &plain] {
            let messages = [(0, "memory/rules", rules), (1, "air/state", high)];
            assert_eq!(runs_at(skill, &messages).len(), runs, "{rules}");
        }
    }
    // A value that has run out is not "said nothing": it holds no more.
    let mut engine = Engine::new(vec![load(&holds).unwrap()], true);
    engine.observe(
        "memory/rules",
        0,
        br#"{"keep_light_on":false}"#,
        Some(1_000),
    );
    assert!(
        engine
            .observe("air/state", 5_000_000, high.as_bytes(), None)
            .is_empty()
    );
    // With for or present it is refused, and anything but "holds" is.
    for (extra, why) in [
        (
            "unknown = \"holds\"\nfor = \"10s\"\n",
            "without for or present",
        ),
        ("unknown = \"always\"\n", "unknown is \"holds\""),
    ] {
        let bad = skill_with(dir.path(), "bad", &toml(extra));
        assert!(load(&bad).unwrap_err().contains(why), "{extra}");
    }
}

/// #6543: `unknown = "holds_stale"` holds while its topic has said nothing
/// and on a value that has run out; a fresh value is judged on itself, and
/// after running out a fresh one begins its `for` from that value, not
/// from the old one's. `"holds"` still stays closed on a value that ran out.
#[test]
fn an_unknown_holds_stale_condition_holds_on_a_topic_never_said_or_run_out() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |extra: &str| {
        format!(
            "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [[while]]\ntopic = \"memory/rules\"\nfield = \"keep_light_on\"\nnot_equals = true\n{extra}\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n"
        )
    };
    let stale = skill_with(dir.path(), "stale", &toml("unknown = \"holds_stale\"\n"));
    let timed = skill_with(
        dir.path(),
        "timed",
        &toml("unknown = \"holds_stale\"\nfor = \"10s\"\n"),
    );
    let holds = skill_with(dir.path(), "holds", &toml("unknown = \"holds\"\n"));
    let high = r#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    let on = br#"{"keep_light_on":true}"#;
    let off = br#"{"keep_light_on":false}"#;
    // (skill, the rules said as (at s, value, lasting ms), when the air
    // asks, whether it runs.)
    type Said<'a> = &'a [(u64, &'a [u8], Option<u64>)];
    let cases: [(&Path, Said, u64, bool, &str); 10] = [
        (&stale, &[], 1, true, "never said"),
        (&timed, &[], 1, true, "never said, with for"),
        (&stale, &[(0, on, None)], 1, false, "fresh, holding not"),
        (&stale, &[(0, off, None)], 1, true, "fresh, holding"),
        (&stale, &[(0, on, Some(1_000))], 5, true, "ran out"),
        (&holds, &[(0, off, Some(1_000))], 5, false, "holds, ran out"),
        (
            &stale,
            &[(0, off, Some(1_000)), (10, on, None)],
            12,
            false,
            "fresh again, holding not",
        ),
        (
            &stale,
            &[(0, on, Some(1_000)), (10, off, None)],
            12,
            true,
            "fresh again, holding",
        ),
        // The old value began the clock at 0 s: 12 s would be long enough
        // by it, but the clock begins again at the new value's 10 s.
        (
            &timed,
            &[(0, off, Some(1_000)), (10, off, None)],
            12,
            false,
            "fresh again, for not yet",
        ),
        (
            &timed,
            &[(0, off, Some(1_000)), (10, off, None)],
            21,
            true,
            "fresh again, for since the new value",
        ),
    ];
    for (skill, said, asked, runs, why) in cases {
        let mut engine = Engine::new(vec![load(skill).unwrap()], true);
        for (at, value, lasting) in said {
            engine.observe("memory/rules", at * 1_000_000, value, *lasting);
        }
        let ran = !engine
            .observe("air/state", asked * 1_000_000, high.as_bytes(), None)
            .is_empty();
        assert_eq!(ran, runs, "{why}");
    }
    // With present it is refused.
    let bad = skill_with(
        dir.path(),
        "bad",
        "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
         [[while]]\ntopic = \"humans/faces/tracked\"\npresent = true\nunknown = \"holds_stale\"\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nlight = { dim = 1 }\n",
    );
    assert!(load(&bad).unwrap_err().contains("without present"));
}

/// #1672: `through` goes with a field's `equals` and a `for`, `broken_by`
/// with `through`, `through` never lists the value it equals, and
/// `broken_by` names only words heard, the name heard, a push and a touch.
/// #3504: a comfort break waits while anyone else is in view. A
/// `[[while]]` on `humans/faces/tracked` with `faces_at_most`, 1 to 8,
/// alone; anywhere else, or with a field or a presence test, refused.
#[test]
fn faces_at_most_loads_on_the_faces_alone_and_is_refused_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |test: &str| {
        format!(
            "[trigger]\ntopic = \"humans/faces/tracked\"\nfor = \"1m\"\n\
             [[while]]\n{test}\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n\
             [permissions]\ntopics = [\"humans/faces/tracked\", \"voice/state\"]\n\
             light = true\n"
        )
    };
    load(&skill_with(
        dir.path(),
        "fine",
        &toml("topic = \"humans/faces/tracked\"\nfaces_at_most = 1\nfor = \"1m\"\n"),
    ))
    .unwrap();
    for test in [
        "topic = \"voice/state\"\nfaces_at_most = 1\n",
        "topic = \"humans/faces/tracked\"\nfaces_at_most = 0\n",
        "topic = \"humans/faces/tracked\"\nfaces_at_most = 9\n",
        "topic = \"humans/faces/tracked\"\nfaces_at_most = 1\npresent = true\n",
        "topic = \"humans/faces/tracked\"\nfaces_at_most = 1\nfield = \"faces\"\nequals = 1\n",
    ] {
        let error = load(&skill_with(dir.path(), "bad", &toml(test))).unwrap_err();
        assert!(
            error.contains("faces_at_most, 1 to 8, is known only on humans/faces/tracked, alone"),
            "{test}: {error}"
        );
    }
}

/// #3504: what a comfort break says, what the model is told of it and the
/// name its stop words carry never name a place or a need: only "a short
/// break", whoever might be listening.
#[test]
fn a_comfort_break_never_names_the_bathroom() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/comfort-break");
    let skill = load(&folder).unwrap();
    let markdown = fs::read_to_string(folder.join("SKILL.md")).unwrap();
    let toml: toml::Value =
        toml::from_str(&fs::read_to_string(folder.join("skill.toml")).unwrap()).unwrap();
    let mut told = vec![skill.name.clone(), markdown];
    // Its steps, and those its `[present]` gives with LAMP_NUDGES_PRESENT=on (#5207).
    for step in toml["do"]
        .as_array()
        .unwrap()
        .iter()
        .chain(toml["present"]["do"].as_array().unwrap())
    {
        if let Some(say) = step.get("say").and_then(toml::Value::as_str) {
            told.push(say.to_owned());
        }
    }
    told.push(toml["stop"]["about"].as_str().unwrap().to_owned());
    for text in &told {
        let lower = text.to_lowercase();
        for word in [
            "bathroom", "toilet", "restroom", "washroom", "lavatory", "loo", "pee", "wc",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{word} in {text:?}"
            );
        }
    }
    assert_eq!(skill.kind, SkillKind::Core);
}

/// A meal check (#3504) asks one open question: it names no food or dish
/// in its question, its `SKILL.md` or its `[stop]`, tells the voice to
/// suggest no food, menu or place, and
/// it reads no picture (its topics are the faces, the voice's state and the
/// eyes' activity; no `look`).
#[test]
fn a_meal_check_names_no_food_and_takes_no_picture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/meal-check");
    let skill = load(&folder).unwrap();
    let markdown = fs::read_to_string(folder.join("SKILL.md")).unwrap();
    let toml: toml::Value =
        toml::from_str(&fs::read_to_string(folder.join("skill.toml")).unwrap()).unwrap();
    let mut told = vec![markdown];
    let steps = toml["do"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    for step in steps {
        let say = step["say"].as_str().unwrap();
        // The voice words the question: it is told to suggest none.
        assert!(
            say.contains("suggest no food, no menu and no place"),
            "{say}"
        );
        told.push(say.to_owned());
        assert!(step.get("look").is_none(), "{step:?}");
    }
    told.push(toml["stop"]["about"].as_str().unwrap().to_owned());
    for text in &told {
        let lower = text.to_lowercase();
        for word in [
            "recipe",
            "salad",
            "sandwich",
            "pizza",
            "rice",
            "noodles",
            "soup",
            "snack",
            "order",
            "delivery",
            "restaurant",
            "cook",
            "calories",
            "diet",
            "hungry",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{word} in {text:?}"
            );
        }
    }
    // `humans/doing` (#6543) is lamp-seen's timers, never a picture: a meal
    // seen only holds the question.
    assert_eq!(
        toml["permissions"]["topics"].as_array().unwrap(),
        &[
            "humans/faces/tracked",
            "voice/state",
            "room/activity",
            "humans/doing"
        ]
        .map(|topic| toml::Value::String(topic.to_owned()))
    );
    assert_eq!(skill.kind, SkillKind::Installable);
}

/// #3694: a trigger `follows` another of its skill's triggers by name, for 10
/// s to 1 h after that one ran, once each time it holds, on the whole topic.
/// Naming none of the others, itself, no rearm, a `within` past those bounds,
/// or an `each`, `once_per_day`, `unless_heard` or `yields_to` beside it, is
/// refused.
#[test]
fn follows_names_another_trigger_of_the_skill_and_is_refused_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |second: &str| {
        format!(
            "[[trigger]]\nname = \"leaned_in\"\ntopic = \"room/activity\"\nfield = \"state\"\n\
             equals = \"leaning_in\"\nfor = \"10m\"\nrearm = \"leaves\"\n\
             [[trigger]]\nname = \"sat_well\"\ntopic = \"room/activity\"\nfield = \"state\"\n\
             equals = \"at_desk\"\nfor = \"1m\"\n{second}\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n\
             [permissions]\ntopics = [\"room/activity\"]\nlight = true\n"
        )
    };
    load(&skill_with(
        dir.path(),
        "fine",
        &toml("rearm = \"leaves\"\nfollows = { trigger = \"leaned_in\", within = \"15m\" }\n"),
    ))
    .unwrap();
    for (second, why) in [
        (
            "rearm = \"leaves\"\nfollows = { trigger = \"slump\", within = \"15m\" }\n",
            "names none of the skill's other triggers",
        ),
        (
            "rearm = \"leaves\"\nfollows = { trigger = \"sat_well\", within = \"15m\" }\n",
            "names none of the skill's other triggers",
        ),
        (
            "follows = { trigger = \"leaned_in\", within = \"15m\" }\n",
            "follows goes with rearm",
        ),
        (
            "rearm = \"leaves\"\nfollows = { trigger = \"leaned_in\", within = \"5s\" }\n",
            "follows.within is 10s to 1h",
        ),
        (
            "rearm = \"leaves\"\nfollows = { trigger = \"leaned_in\", within = \"2h\" }\n",
            "follows.within is 10s to 1h",
        ),
        (
            "rearm = \"leaves\"\neach = \"faces\"\nkey = \"id\"\nfollows = { trigger = \"leaned_in\", within = \"15m\" }\n",
            "follows goes with rearm",
        ),
        (
            "rearm = \"leaves\"\nonce_per_day = true\nduring = { from = \"08:00\", to = \"20:00\" }\nfollows = { trigger = \"leaned_in\", within = \"15m\" }\n",
            "follows goes with rearm",
        ),
        (
            "rearm = \"leaves\"\nunless_heard = true\nduring = { from = \"08:00\", to = \"20:00\" }\nfollows = { trigger = \"leaned_in\", within = \"15m\" }\n",
            "follows goes with rearm",
        ),
        (
            "when = \"appears\"\nyields_to = { skill = \"bedtime-morning\", trigger = \"morning\" }\nfollows = { trigger = \"leaned_in\", within = \"15m\" }\n",
            "follows goes with rearm",
        ),
    ] {
        let error = load(&skill_with(dir.path(), "bad", &toml(second))).unwrap_err();
        assert!(error.contains(why), "{second}: {error}");
    }
}

/// #3694: what Sit back says, what the model is told of it and its stop
/// words never speak of a body or looks: only a good moment to sit back.
/// It reads only the eyes' word on the person at the desk, the faces and the
/// voice's state: no picture (no `look`).
#[test]
fn sit_back_says_nothing_of_a_body_and_takes_no_picture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/sit-back");
    let skill = load(&folder).unwrap();
    let markdown = fs::read_to_string(folder.join("SKILL.md")).unwrap();
    let toml: toml::Value =
        toml::from_str(&fs::read_to_string(folder.join("skill.toml")).unwrap()).unwrap();
    let steps = toml["do"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    let mut told = vec![markdown];
    for step in steps {
        let say = step["say"].as_str().unwrap();
        // The voice words it: it is told to say nothing of a body or looks.
        assert!(
            say.contains("Nothing about their body or looks")
                || say.contains("nothing about their body"),
            "{say}"
        );
        assert!(step.get("look").is_none(), "{step:?}");
        told.push(say.to_owned());
    }
    told.push(toml["stop"]["about"].as_str().unwrap().to_owned());
    for text in &told {
        let lower = text.to_lowercase();
        for word in [
            "posture",
            "slouch",
            "slouching",
            "slumped",
            "hunched",
            "hunch",
            "spine",
            "weight",
            "fat",
            "belly",
            "shape",
            "ugly",
            "lazy",
            "straighten",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{word} in {text:?}"
            );
        }
    }
    // The eyes' leaning in alone: the cloud's posture reading
    // (`humans/posture`) is Posture's, never Sit back's (the owner's call of
    // 23 Nov, "split them").
    assert_eq!(
        toml["permissions"]["topics"].as_array().unwrap(),
        &["room/activity", "humans/faces/tracked", "voice/state"]
            .map(|topic| toml::Value::String(topic.to_owned()))
    );
    // In no budget and with no rest (the owner, 27 Nov): another wellbeing
    // skill's run never holds it back, and words unnoticed never rest it.
    assert_eq!(skill.budget, None);
    assert_eq!(skill.rest, None);
    // Core, in the product, since its played check with a person (#5208).
    assert_eq!(skill.kind, SkillKind::Core);
}

/// Posture (#6543, the owner's call of 23 Nov: split from Sit back): V1's
/// posture reminder from the cloud's posture reading alone, one trigger a
/// region `humans/posture` names, each its own line with one concrete fix,
/// and lamp-seen's minute full (`window_s` past 59, two checks) and at
/// least 0.6 bad (`above` 0.5999, as `above` is strict: both checks). It
/// reads no picture and no leaning in; its lines give no number and name no
/// condition. The owner's calls of 27 Nov (#8377): a 15m cooldown for
/// each region alone ("neck slump and back slump is two different thing"),
/// no `[budget]` and so never the wellbeing group's hour, said with others
/// in view and at night; still stopped as a wellbeing nudge by its own
/// kind, through its `[stop] group`. The faces topic only for its turn
/// to the face (`look_at = "face"` reads it).
#[test]
fn posture_reads_the_posture_alone_and_names_a_region_never_a_condition() {
    let folder = skills_root().join("posture");
    let skill = load(&folder).unwrap();
    let toml: toml::Value =
        toml::from_str(&fs::read_to_string(folder.join("skill.toml")).unwrap()).unwrap();
    assert_eq!(
        toml["permissions"]["topics"].as_array().unwrap(),
        &["humans/posture", "humans/faces/tracked", "voice/state"]
            .map(|topic| toml::Value::String(topic.to_owned()))
    );
    let triggers = toml["trigger"].as_array().unwrap();
    let regions: Vec<&str> = triggers
        .iter()
        .map(|trigger| {
            assert_eq!(trigger["topic"].as_str(), Some("humans/posture"));
            assert_eq!(trigger["field"].as_str(), Some("region"));
            assert!(trigger.get("rearm").is_none(), "{trigger:?}");
            assert_eq!(trigger["cooldown"].as_str(), Some("15m"));
            trigger["equals"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        regions,
        ["neck", "trunk", "upper_arm", "lower_arm", "general"]
    );
    let whiles = toml["while"].as_array().unwrap();
    let on_posture = |field: &str| {
        whiles
            .iter()
            .find(|cond| {
                cond["topic"].as_str() == Some("humans/posture")
                    && cond["field"].as_str() == Some(field)
            })
            .and_then(|cond| {
                cond["above"]
                    .as_float()
                    .or(cond["above"].as_integer().map(|n| n as f64))
            })
    };
    assert_eq!(on_posture("bad_share"), Some(0.5999));
    assert_eq!(on_posture("window_s"), Some(59.0));
    assert!(
        whiles
            .iter()
            .all(|cond| cond.get("faces_at_most").is_none()),
        "said with others in view: {whiles:?}"
    );
    let not_speaking = whiles
        .iter()
        .find(|cond| cond.get("not_equals").and_then(toml::Value::as_str) == Some("speaking"))
        .unwrap();
    assert_eq!(not_speaking["for"].as_str(), Some("10s"));
    assert!(toml.get("quiet").is_none(), "at any hour");
    assert!(
        toml.get("present").is_none(),
        "no wellbeing hour with the switch either"
    );
    let steps = toml["do"].as_array().unwrap();
    assert_eq!(steps.len(), 5);
    for step in steps {
        let say = step["say"].as_str().unwrap();
        assert!(say.contains("never a number"), "{say}");
        assert!(say.contains("name no condition or illness"), "{say}");
        assert!(say.contains("never mention a camera"), "{say}");
        assert!(step.get("look").is_none(), "{step:?}");
        let lower = say.to_lowercase();
        for word in [
            "slouch", "hunched", "disease", "syndrome", "spine", "posture",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{word} in {say:?}"
            );
        }
    }
    assert_eq!(skill.budget, None, "no hour of any group");
    assert!(toml.get("budget").is_none());
    assert_eq!(skill.stop.as_ref().unwrap().tool, "wellbeing_nudges");
    assert_eq!(
        skill.stop.as_ref().unwrap().group.as_deref(),
        Some("wellbeing")
    );
    assert_eq!(
        skill.stop.as_ref().unwrap().kind.as_deref(),
        Some("posture")
    );
    assert_eq!(skill.most_a_day, None);
    assert!(skill.rest.is_none());
    assert_eq!(skill.kind, SkillKind::Core);
}

/// Quiet focus: one warm word when they look up after 45 minutes head down,
/// never while still head down: its one step is the `looked_up` word's,
/// which `follows` the silent `focused` trigger. The voice is told to ask
/// nothing and suggest nothing, and to say nothing of a body or looks: what
/// it is told, and its description, name no break, no stretch and no body.
/// It reads no picture and nothing heard. It has no function of its own: it
/// is in the wellbeing group, so "stop the nudges" (`wellbeing_nudges`)
/// stops it too.
#[test]
fn quiet_focus_says_nothing_of_a_body_or_a_break_and_takes_no_picture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/quiet-focus");
    let skill = load(&folder).unwrap();
    let markdown = fs::read_to_string(folder.join("SKILL.md")).unwrap();
    let description = markdown
        .lines()
        .find_map(|line| line.strip_prefix("description: "))
        .unwrap()
        .to_owned();
    let toml: toml::Value =
        toml::from_str(&fs::read_to_string(folder.join("skill.toml")).unwrap()).unwrap();
    let steps = toml["do"].as_array().unwrap();
    assert_eq!(steps.len(), 1);
    // The word is the look up's alone, and it follows the focus.
    assert_eq!(steps[0]["on"].as_str(), Some("looked_up"));
    let triggers = toml["trigger"].as_array().unwrap();
    assert_eq!(triggers.len(), 2);
    assert_eq!(triggers[0]["name"].as_str(), Some("focused"));
    assert_eq!(triggers[0]["equals"].as_str(), Some("head_down"));
    assert_eq!(triggers[1]["name"].as_str(), Some("looked_up"));
    assert_eq!(triggers[1]["equals"].as_str(), Some("at_desk"));
    assert_eq!(triggers[1]["follows"]["trigger"].as_str(), Some("focused"));
    let say = steps[0]["say"].as_str().unwrap();
    assert!(
        say.contains("ask nothing of them and suggest nothing to do"),
        "{say}"
    );
    assert!(
        say.contains("say nothing about their body or looks"),
        "{say}"
    );
    assert!(steps[0].get("look").is_none(), "{:?}", steps[0]);
    for text in [say, description.as_str()] {
        let lower = text.to_lowercase();
        for word in [
            "break", "stretch", "stand", "rest", "water", "drink", "eyes", "neck", "back",
            "posture", "spine", "slouch", "tired", "should", "lecture", "lazy",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{word} in {text:?}"
            );
        }
    }
    assert_eq!(
        toml["permissions"]["topics"].as_array().unwrap(),
        &["room/activity", "humans/faces/tracked", "voice/state"]
            .map(|topic| toml::Value::String(topic.to_owned()))
    );
    assert!(toml["permissions"].get("camera").is_none());
    assert!(toml["permissions"].get("look").is_none());
    // No function of its own, so a session's count is unchanged: only the
    // wellbeing nudges' one `wellbeing_nudges`, shared by its `[stop]
    // group`; no budget, rest or daily most (the owner, 27 Nov), an hour
    // apart from the other wellbeing lines (#9053).
    assert!(skill.tool.is_none());
    assert_eq!(
        skill.stop.as_ref().map(|stop| stop.tool.as_str()),
        Some("wellbeing_nudges")
    );
    assert_eq!(
        skill.stop.as_ref().and_then(|stop| stop.group.as_deref()),
        Some("wellbeing")
    );
    assert_eq!(
        skill.stop.as_ref().map(|stop| stop.apart_us),
        Some(3_600_000_000)
    );
    assert_eq!(skill.budget, None);
    assert!(skill.rest.is_none());
    assert_eq!(skill.most_a_day, None);
    assert_eq!(skill.kind, SkillKind::Installable);
}

#[test]
fn through_and_broken_by_are_refused_where_they_mean_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |test: &str| {
        format!(
            "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
             [[while]]\ntopic = \"voice/state\"\nfield = \"state\"\n{test}\
             [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ dim = 1 }}\n\
             [permissions]\ntopics = [\"air/state\", \"voice/state\", \"voice/heard\", \"body/hand\"]\n\
             light = true\n"
        )
    };
    let fine = "equals = \"resting\"\nfor = \"15m\"\nthrough = [\"listening\"]\n\
                broken_by = [\"voice/heard\", \"body/hand\"]\n";
    load(&skill_with(dir.path(), "fine", &toml(fine))).unwrap();
    // What breaks its clock is read, so its permissions name it.
    let unread = skill_with(
        dir.path(),
        "unread",
        &toml(fine).replace(", \"body/hand\"]\nlight", "]\nlight"),
    );
    assert!(
        load(&unread)
            .unwrap_err()
            .contains("a [[while]]'s broken_by reads body/hand")
    );
    for (test, why) in [
        (
            "equals = \"resting\"\nthrough = [\"listening\"]\n",
            "through goes with a field's equals and a for",
        ),
        (
            "not_equals = \"speaking\"\nfor = \"15m\"\nthrough = [\"listening\"]\n",
            "through goes with a field's equals and a for",
        ),
        (
            "equals = \"resting\"\nfor = \"15m\"\nthrough = []\n",
            "through lists at least one value",
        ),
        (
            "equals = \"resting\"\nfor = \"15m\"\nthrough = [\"listening\", \"resting\"]\n",
            "through lists values other than the one it equals",
        ),
        (
            "equals = \"resting\"\nfor = \"15m\"\nbroken_by = [\"voice/heard\"]\n",
            "broken_by goes with through",
        ),
        (
            "equals = \"resting\"\nfor = \"15m\"\nthrough = [\"listening\"]\nbroken_by = [\"ears/classes\"]\n",
            "broken_by takes [\"voice/heard\", \"name/heard\", \"body/hand\", \"controls/touch\"], not \"ears/classes\"",
        ),
    ] {
        let bad = skill_with(dir.path(), "bad", &toml(test));
        let error = load(&bad).unwrap_err();
        assert!(error.contains(why), "{test}: {error}");
    }
    assert_eq!(
        lamp_skills::BROKEN_BY,
        [
            lamp_msgs::Speech::TOPICS[0],
            lamp_msgs::NameHeard::TOPIC,
            lamp_msgs::Hand::TOPIC,
            lamp_msgs::TouchEvent::TOPIC
        ]
    );
}

#[test]
fn a_condition_changed_by_a_reload_begins_again() {
    let dir = tempfile::tempdir().unwrap();
    let speaking = sat_for_thirty(
        dir.path(),
        "talk",
        "topic = \"voice/state\"\nfield = \"state\"\nequals = \"speaking\"",
    );
    let mut engine = Engine::new(vec![load(&speaking).unwrap()], true);
    let state = |word: &str| format!(r#"{{"state":"{word}"}}"#);
    let high = br#"{"co2_ppm":1300,"feel":"stuffy"}"#;
    // Speaking from 0 s: the same condition, reloaded, keeps its time.
    engine.observe("voice/state", 0, state("speaking").as_bytes(), None);
    engine.replace(vec![load(&speaking).unwrap()]);
    assert_eq!(engine.observe("air/state", 31_000_000, high, None).len(), 1);
    // The same slot edited to resting: its first resting sample at 40 s
    // does not inherit 0 s.
    let mut engine = Engine::new(vec![load(&speaking).unwrap()], true);
    engine.observe("voice/state", 0, state("speaking").as_bytes(), None);
    let resting = sat_for_thirty(
        &dir.path().join("edited"),
        "talk",
        "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"",
    );
    engine.replace(vec![load(&resting).unwrap()]);
    engine.observe("voice/state", 40_000_000, state("resting").as_bytes(), None);
    assert!(
        engine
            .observe("air/state", 41_000_000, high, None)
            .is_empty()
    );
    assert_eq!(engine.observe("air/state", 71_000_000, high, None).len(), 1);
}

#[test]
fn a_folder_beginning_with_a_dot_is_passed_over() {
    let dir = tempfile::tempdir().unwrap();
    skill_with(dir.path(), ".draft", "not toml at all");
    welcome_back_with(dir.path(), "needs", "needs");
    let (skills, errors) = load_all(dir.path());
    assert_eq!(skills.len(), 1);
    assert!(errors.is_empty(), "{errors:?}");
}

/// A skill folder copied from a Mac (`tar` without `COPYFILE_DISABLE=1`)
/// has a binary `._NAME` beside each file, and `lamp-skills test` failed on
/// them on lamp-4ace (2026-10-16): they are passed over, and the skill loads
/// and passes as before.
#[test]
fn a_macs_appledouble_files_are_passed_over() {
    let dir = tempfile::tempdir().unwrap();
    let skill = welcome_back_with(dir.path(), "cooldown = \"20m\"", "cooldown = \"20m\"");
    let clean = run_tests(&skill).unwrap();
    let binary = [0u8, 5, 22, 7, 0, 2, 0, 0, 0xff, 0xfe, 0x80];
    let mut beside = Vec::new();
    let mut folders = vec![skill.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path.clone());
            }
            let name = format!("._{}", entry.file_name().to_string_lossy());
            beside.push(folder.join(name));
        }
    }
    for path in &beside {
        fs::write(path, binary).unwrap();
    }
    assert!(
        beside
            .iter()
            .any(|path| path.to_string_lossy().ends_with(".jsonl"))
    );
    load(&skill).unwrap();
    assert_eq!(run_tests(&skill).unwrap(), clean);
}

/// Desk tutor's shape (#941): started by its tool alone, it lights the
/// page and has the voice take its full look.
const TUTOR: &str = r#"
needs = ["eyes", "voice", "light"]
tool = "check_my_work"
[[do]]
light = { colour = "white", for = "1s" }
look = true
say = "Tutor: a hint or a question, never the answer."
"#;

#[test]
fn a_reading_pose_is_held_on_the_mood_socket_for_its_for_and_then_let_go() {
    let reading = AT_ONCE.replace(
        "body = { look_at = \"face\" }",
        "body = { mood = \"reading\", for = \"1500ms\" }",
    );
    // On the lamp's own clock, as a lamp runs it: the pose said again on
    // the host's seconds. 1.5 s, the shortest `for` that is still said
    // again: one second on, and half a second short of the next.
    let seen = the_program_timed(
        &reading,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
        (Ring::Off, After::Nothing),
        true,
    );
    // Told at once when the say begins, then every second while it lasts:
    // two in all for 1.5 s, and then nothing, so the body comes back.
    assert_eq!(
        seen.moods,
        vec![r#"{"level":0,"mood":"reading"}"#; 2],
        "{:?}",
        seen.events
    );
}

/// A reading pose's definition, checked with no program and no clock: the
/// mood must be one the body knows, with its `for`, of at most 2 minutes.
/// Apart from the test above, which runs one at a time in the realtime
/// group (#1806).
#[test]
fn a_reading_pose_needs_a_known_mood_and_a_for_of_at_most_two_minutes() {
    let dir = tempfile::tempdir().unwrap();
    for (step, why) in [
        ("body = { mood = \"dance\", for = \"3s\" }", "not one of"),
        ("body = { mood = \"reading\" }", "goes with its for"),
        ("body = { mood = \"reading\", for = \"3m\" }", "at most 2m"),
    ] {
        let toml = AT_ONCE.replace("body = { look_at = \"face\" }", step);
        let error = load(&skill_with(&dir.path().join("bad"), "hello", &toml)).unwrap_err();
        assert!(error.contains(why), "{step}: {error}");
    }
}

/// A case of a skill a person starts (#941, Desk tutor): `[[call_tool]]`
/// makes the model's call at its time, after the messages recorded before
/// it, its conditions judged on them.
#[test]
fn a_case_calls_the_skills_tool_at_its_time_and_needs_no_recording_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let toml = TUTOR.replace(
        "[[do]]",
        "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n[[do]]",
    );
    let skill = skill_with(dir.path(), "tutor", &toml);
    let case = skill.join("tests/asked");
    fs::create_dir_all(&case).unwrap();
    // voice/state: resting at 0, speaking at 10 s.
    let header = |seq: u64, at: u64| {
        format!(
            r#"{{"header":{{"topic":"voice/state","kind":"latest","enc":"json","type":"lamp_msgs/VoiceState","source":"test","boot":"b","seq":{seq},"at_us":{at},"at_unix_ms":{}}},"payload_b64":"{}"}}"#,
            1_792_000_000_000 + at / 1_000,
            if seq == 1 {
                "eyJzdGF0ZSI6InJlc3RpbmcifQ=="
            } else {
                "eyJzdGF0ZSI6InNwZWFraW5nIn0="
            }
        )
    };
    fs::write(
        case.join("voice_state.jsonl"),
        format!(
            "{}\n{}\n{}\n",
            r#"{"topic":"voice/state","declaration":{"type":"lamp_msgs/VoiceState","version":1,"kind":"latest"}}"#,
            header(1, 0),
            header(2, 10_000_000)
        ),
    )
    .unwrap();
    let expect = |text: &str| fs::write(case.join("expect.toml"), text).unwrap();
    // Called at 5 s, while resting: its steps, at 5 s.
    expect(
        r#"
[[call_tool]]
name = "check_my_work"
at = "5s"
[[expect]]
at = "5s"
call = "look"
[[expect]]
at = "5s"
call = "light"
args = { colour = "white" }
[[expect]]
call = "say"
"#,
    );
    assert_eq!(run_tests(&skill).unwrap(), (1, 0));
    // Called at 12 s, after the lamp began speaking at 10 s: refused, nothing.
    expect("none = true\n[[call_tool]]\nname = \"check_my_work\"\nat = \"12s\"\n");
    assert_eq!(run_tests(&skill).unwrap(), (1, 0));
    // The same, expecting its steps, fails: the call came after the message.
    expect("[[call_tool]]\nname = \"check_my_work\"\nat = \"12s\"\n[[expect]]\ncall = \"look\"\n");
    assert!(run_tests(&skill).unwrap_err().contains("made 0 calls"));
    // A case that is only a call needs no recording, when nothing holds it back.
    let plain = skill_with(&dir.path().join("plain"), "tutor", TUTOR);
    let only = plain.join("tests/only");
    fs::create_dir_all(&only).unwrap();
    fs::write(
        only.join("expect.toml"),
        "[[call_tool]]\nname = \"check_my_work\"\nat = \"1s\"\n[[expect]]\ncall = \"look\"\n[[expect]]\ncall = \"light\"\n[[expect]]\ncall = \"say\"\n",
    )
    .unwrap();
    assert_eq!(run_tests(&plain).unwrap(), (1, 0));
    // A name that is not the skill's tool fails the case, not passes it.
    fs::write(
        only.join("expect.toml"),
        "none = true\n[[call_tool]]\nname = \"check_my_wrok\"\nat = \"1s\"\n",
    )
    .unwrap();
    let why = run_tests(&plain).unwrap_err();
    assert!(
        why.contains("this skill's tool is \"check_my_work\""),
        "{why}"
    );
}

#[test]
fn a_tool_needs_no_trigger_and_a_look_needs_a_tool() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(dir.path(), "tutor", TUTOR)).unwrap();
    assert_eq!(skill.tool.as_deref(), Some("check_my_work"));
    assert!(skill.triggers.is_empty());
    for (toml, why) in [
        (TUTOR.replace("check_my_work", "Check My Work"), "tool \""),
        (TUTOR.replace("tool = \"check_my_work\"", ""), "a trigger or a tool"),
        (
            TUTOR.replace(
                "tool = \"check_my_work\"",
                "tool = \"check_my_work\"\n[trigger]\ntopic = \"humans/faces/tracked\"\n[ask]\npolicy = \"nudge\"",
            ),
            "started by its tool alone",
        ),
        // What the voice keeps is never said from the model's call: a tool's
        // run would drop it without a word (Fourth on #1033).
        (
            TUTOR.replace(
                "say = \"Tutor: a hint or a question, never the answer.\"",
                "say = { from = \"schedule\" }",
            ),
            "say.from, in a skill with a tool",
        ),
    ] {
        let error = load(&skill_with(&dir.path().join("bad"), "tutor", &toml)).unwrap_err();
        assert!(error.contains(why), "{toml}: {error}");
    }
}

#[test]
fn a_tools_call_runs_only_while_its_conditions_hold_on_values_that_last() {
    let dir = tempfile::tempdir().unwrap();
    let toml = TUTOR.replace(
        "[[do]]",
        "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\nfor = \"30s\"\n[[do]]",
    );
    let mut engine = Engine::new(
        vec![load(&skill_with(dir.path(), "tutor", &toml)).unwrap()],
        false,
    );
    let s = 1_000_000;
    let resting = br#"{"state":"resting"}"#;
    // Never seen.
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 0)
            .is_err()
    );
    engine.observe("voice/state", 0, resting, None);
    // Not yet for its 30 s, then it has.
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 10 * s)
            .is_err()
    );
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 31 * s)
            .is_ok()
    );
    // False.
    engine.observe("voice/state", 40 * s, br#"{"state":"speaking"}"#, None);
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 41 * s)
            .is_err()
    );
    // A value lasting 60 s: held 30 s within it, then expired.
    engine.observe("voice/state", 100 * s, resting, Some(60_000));
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 131 * s)
            .is_ok()
    );
    assert!(
        engine
            .tool("check_my_work", &serde_json::Value::Null, 161 * s)
            .is_err()
    );
}

#[test]
fn an_expired_queued_call_is_never_committed() {
    // The caller gave up while the call waited in the queue: the loop
    // cannot commit it after, and a committed call cannot be given up.
    let late = Admission::default();
    assert!(late.cancel());
    assert!(!late.commit());
    let taken = Admission::default();
    assert!(taken.commit());
    assert!(!taken.cancel());
}

/// The owner, 19 Oct: installable skills go on and off a running lamp.
/// Desk tutor, packed for the Store and installed beside Dance, a core
/// skill, reaches the voice's functions at the program's next look at its
/// folder, and goes again when removed; the program is never restarted,
/// and Dance can't be removed.
#[test]
fn an_installable_skill_goes_on_and_off_a_running_lamp_with_nothing_restarted() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("si")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let skills = root.join("skills");
    copy(&skills_root().join("dance"), &skills.join("dance"));
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let mut running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                skills.as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
            ])
            .args(clock.args())
            .spawn()
            .unwrap(),
    );
    clock.started();
    let functions = || -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // Written whole (renamed into place) or removed.
            match fs::read_to_string(tools.join("tools.json")) {
                Ok(text) => {
                    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
                    return file["tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|tool| tool["name"].as_str().unwrap().to_owned())
                        .collect();
                }
                Err(_) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Err(error) => panic!("no tools file: {error}"),
            }
        }
    };
    let settled = |wanted: &[&str]| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let now = functions();
            if now == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "{now:?}, not {wanted:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    settled(&["dance"]);
    let command = |args: &[&OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args(args)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let source = root.join("src/desk-tutor");
    copy(&skills_root().join("desk-tutor"), &source);
    let (code, said, _) = command(&[
        "pack".as_ref(),
        "--out".as_ref(),
        root.as_os_str(),
        source.as_os_str(),
    ]);
    assert_eq!(code, Some(0));
    let package = root.join("desk-tutor-1.0.0.tar");
    assert_eq!(said.trim(), format!("packed {}", package.display()));
    let (code, said, error) = command(&[
        "install".as_ref(),
        "--dir".as_ref(),
        skills.as_os_str(),
        package.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "{error}");
    assert!(said.starts_with("installed desk-tutor 1.0.0"), "{said}");
    clock.skip(RELOAD);
    // In name order: Desk tutor's, then Dance's.
    settled(&["check_my_work", "dance"]);
    let (code, listed, _) = command(&["list".as_ref(), "--dir".as_ref(), skills.as_os_str()]);
    assert_eq!(code, Some(0));
    let mut lines: Vec<&str> = listed.lines().collect();
    // Last, what the skills give the model, against a session's room.
    let functions = lines.pop().unwrap_or_default();
    assert!(
        functions.starts_with(
            "The skills here give the model 2 functions (check_my_work, dance). A session takes 32"
        ),
        "{listed}"
    );
    assert!(said.contains(functions), "{said}");
    let listed: Vec<Vec<&str>> = lines
        .iter()
        .map(|line| line.split_whitespace().take(3).collect())
        .collect();
    assert_eq!(
        listed,
        [
            ["NAME", "KIND", "VERSION"],
            ["dance", "core", "1.0.0"],
            ["desk-tutor", "installable", "1.0.0"]
        ]
    );
    // A core skill stays, and says why.
    let (code, said, error) = command(&[
        "remove".as_ref(),
        "--dir".as_ref(),
        skills.as_os_str(),
        "dance".as_ref(),
    ]);
    assert_eq!((code, said.as_str()), (Some(1), ""));
    assert_eq!(
        error.trim(),
        "lamp-skills: dance is a core skill: it comes with the lamp and can't be removed"
    );
    let (code, said, error) = command(&[
        "remove".as_ref(),
        "--dir".as_ref(),
        skills.as_os_str(),
        "desk-tutor".as_ref(),
    ]);
    assert_eq!(code, Some(0), "{error}");
    assert!(said.starts_with("removed desk-tutor"), "{said}");
    clock.skip(RELOAD);
    settled(&["dance"]);
    // The same program throughout.
    assert!(running.0.try_wait().unwrap().is_none());
    let (code, _, error) = command(&["install".as_ref()]);
    assert_eq!(code, Some(2));
    assert!(error.contains("lamp-skills install [--dir DIR]"), "{error}");
}

#[test]
fn a_declared_tool_is_in_the_tools_file_and_a_call_runs_the_skills_steps() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("st")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut ring = bus
        .publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap();
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let (called, lights) = mpsc::channel();
    // The actions part, saying the colour it shows as the real one does.
    let shown = bus.clone();
    std::thread::spawn(move || {
        let mut shown = shown
            .publisher_declared("light/state", &Light::declaration(), "ring")
            .unwrap();
        for stream in actions.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let call: serde_json::Value = serde_json::from_str(&line).unwrap();
            if let Some(colour) = call["args"]["colour"].as_str() {
                shown
                    .publish_json(1, &Light::new(true, colour, 3).unwrap())
                    .unwrap();
            }
            // Counted before it is answered, as in
            // `a_held_dim_asked_of_the_policy`: the runs' `done` follow the
            // answers, and the calls are read after them (Tests' P3 on
            // #4703).
            let _ = called.send(line);
            (&stream)
                .write_all(b"{\"ok\":true,\"result\":{}}\n")
                .unwrap();
        }
    });
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--actions-socket".as_ref(),
                root.join("actions.sock").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--state-dir".as_ref(),
                camera_yes(root, &["tutor"]).as_os_str(),
            ])
            .args(clock.args())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("call.sock").exists() {
        assert!(Instant::now() < deadline, "no call.sock");
        std::thread::sleep(Duration::from_millis(50));
    }
    // No skill with a tool: no tools file.
    clock.started();
    assert!(!tools.join("tools.json").exists());
    skill_with(&root.join("skills"), "tutor", TUTOR);
    clock.skip(RELOAD);
    let file = loop {
        if let Ok(text) = fs::read_to_string(tools.join("tools.json")) {
            break serde_json::from_str::<serde_json::Value>(&text).unwrap();
        }
        assert!(Instant::now() < deadline, "no tools file");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        file,
        // A skill that asks for the body is named beside the tools: a text
        // never runs it (#1673).
        serde_json::json!({"tools":[{"name":"check_my_work","description":"A test."}],
            "body":["check_my_work"]})
    );
    // The voice's call, as it asks the actions part.
    let call = |name: &str| {
        let stream = std::os::unix::net::UnixStream::connect(tools.join("call.sock")).unwrap();
        writeln!(&stream, r#"{{"op":"call","name":"{name}","args":{{}}}}"#).unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    };
    // The light as shown just before the call, fresh.
    ring.publish_json(1, &Light::new(true, "blue", 3).unwrap())
        .unwrap();
    let asked = Instant::now();
    let answer = call("check_my_work");
    assert!(
        asked.elapsed() < Duration::from_millis(500),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(answer["ok"], true, "{answer}");
    let next = answer["result"]["next"].as_str().unwrap();
    assert!(
        next.starts_with("Say only \"Let me take a look.\""),
        "{next}"
    );
    assert!(next.ends_with("never the answer."), "{next}");
    // And the voice takes the look itself, whatever the model says (#941).
    assert_eq!(answer["result"]["look"], true, "{answer}");
    // Again while the page is still lit, as a student asks once more after
    // fixing a line (#941): told to look again, and the light left as it is.
    let again = call("check_my_work");
    assert_eq!(again["ok"], true, "{again}");
    assert_eq!(again["result"]["next"], answer["result"]["next"]);
    assert_eq!(call("nobody_has_this")["ok"], false);
    // The page's light lasts its `for`, a second.
    clock.skip(Duration::from_secs(1));
    let mut seen = Vec::new();
    while seen
        .iter()
        .filter(|event: &&SkillEvent| event.stage == SkillStage::Done)
        .count()
        < 2
        && Instant::now() < deadline
    {
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            seen.push(message.parse().unwrap());
        }
    }
    assert_eq!(
        stages(&seen),
        [
            SkillStage::Triggered,
            SkillStage::Triggered,
            SkillStage::Done,
            SkillStage::Done
        ]
    );
    assert!(seen[2].why.contains("still under way"), "{seen:?}");
    let lights: Vec<String> = lights.try_iter().collect();
    // The page lit once, and after its second given back: nothing made for
    // the second call.
    assert_eq!(lights.len(), 2, "{lights:?}");
    assert!(
        lights[0].contains("\"light_colour\"") && lights[0].contains("white"),
        "{lights:?}"
    );
    assert!(lights[1].contains("blue"), "{lights:?}");
}

/// Cancels only during explicit fixture teardown. A scoped worker is joined
/// before the child outside the scope is dropped, including on unwind.
struct CancelActionReply(Arc<AtomicBool>);

impl Drop for CancelActionReply {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ActionReplyStage {
    Listening,
    PartialRequest,
    RequestRead,
    AckWriteFailed {
        kind: io::ErrorKind,
        raw_os_error: Option<i32>,
    },
}

/// Witnesses for the two lifecycle controls, unused by the tool-call cohort.
struct ActionReplyWatch {
    stages: mpsc::SyncSender<ActionReplyStage>,
    release_ack: Option<mpsc::Receiver<()>>,
}

/// One Actions request and its complete ACK. None means explicit teardown,
/// never an I/O error. Separate absolute accept and exchange budgets keep
/// partial requests and writes from renewing the wait indefinitely.
fn one_action_reply(
    listener: UnixListener,
    cancelled: &AtomicBool,
    watch: Option<ActionReplyWatch>,
) -> io::Result<Option<serde_json::Value>> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    const SLICE: Duration = Duration::from_millis(20);
    const ACK: &[u8] = b"{\"ok\":true,\"result\":{}}\n";
    let remaining = |deadline: Instant| {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "Actions mock deadline"))
    };
    let record = |stage| -> io::Result<()> {
        if let Some(watch) = &watch {
            watch.stages.try_send(stage).map_err(io::Error::other)?;
        }
        Ok(())
    };
    listener.set_nonblocking(true)?;
    record(ActionReplyStage::Listening)?;
    // Longer than the unchanged 10 s registry wait; neither call waits here.
    let accept_by = Instant::now() + Duration::from_secs(20);
    let mut stream = loop {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let left = remaining(accept_by)?;
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                lamp_ipc::readable(&listener, left.min(SLICE))?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    };
    remaining(accept_by)?;
    stream.set_nonblocking(false)?;
    let exchange_by = Instant::now() + Duration::from_secs(2);
    let mut line = Vec::new();
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(None);
        }
        stream.set_read_timeout(Some(remaining(exchange_by)?.min(SLICE)))?;
        let mut bytes = [0; 1_024];
        let n = match stream.read(&mut bytes) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Actions mock request ended before its newline",
                ));
            }
            Ok(n) => n,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        remaining(exchange_by)?;
        let first = line.is_empty();
        line.extend_from_slice(&bytes[..n]);
        if line.len() > 8_192 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Actions mock request too large",
            ));
        }
        if line.contains(&b'\n') {
            break;
        }
        if first {
            record(ActionReplyStage::PartialRequest)?;
        }
    }
    let request = serde_json::from_slice(&line)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    // Configure before the control may close the peer. The ACK's absolute
    // budget is enforced around nonblocking writes and bounded POLLOUT waits.
    stream.set_nonblocking(true)?;
    record(ActionReplyStage::RequestRead)?;
    if let Some(release) = watch.as_ref().and_then(|watch| watch.release_ack.as_ref()) {
        loop {
            if cancelled.load(Ordering::SeqCst) {
                return Ok(None);
            }
            match release.recv_timeout(remaining(exchange_by)?.min(SLICE)) {
                Ok(()) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(error) => return Err(io::Error::other(error)),
            }
        }
    }
    let mut written = 0;
    while written < ACK.len() {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(None);
        }
        remaining(exchange_by)?;
        match stream.write(&ACK[written..]) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::WriteZero, "Actions mock ACK")),
            Ok(n) => written += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let timeout = Timespec::try_from(remaining(exchange_by)?.min(SLICE))
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
                let mut ready = [PollFd::new(&stream, PollFlags::OUT)];
                match poll(&mut ready, Some(&timeout)) {
                    Ok(_) | Err(rustix::io::Errno::INTR) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) => {
                record(ActionReplyStage::AckWriteFailed {
                    kind: error.kind(),
                    raw_os_error: error.raw_os_error(),
                })?;
                return Err(error);
            }
        }
        remaining(exchange_by)?;
    }
    Ok(Some(request))
}

#[test]
fn the_one_action_reply_reports_an_ack_write_error() {
    let dir = tempfile::Builder::new()
        .prefix("ak")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("actions.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let (stages, observed) = mpsc::sync_channel(4);
    let (release, release_ack) = mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let _cancel = CancelActionReply(Arc::clone(&cancelled));
        let worker = scope.spawn(move || {
            one_action_reply(
                listener,
                &cancelled,
                Some(ActionReplyWatch {
                    stages,
                    release_ack: Some(release_ack),
                }),
            )
        });
        let mut caller = UnixStream::connect(&socket).unwrap();
        caller
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        caller
            .write_all(
                b"{\"op\":\"call\",\"name\":\"light_colour\",\"args\":{\"colour\":\"white\"}}\n",
            )
            .unwrap();
        assert_eq!(
            observed.recv_timeout(Duration::from_secs(2)).unwrap(),
            ActionReplyStage::Listening
        );
        // The whole request was read; close the peer before allowing the ACK.
        loop {
            match observed.recv_timeout(Duration::from_secs(2)).unwrap() {
                ActionReplyStage::RequestRead => break,
                ActionReplyStage::PartialRequest => {}
                stage => panic!("unexpected stage: {stage:?}"),
            }
        }
        drop(caller);
        release.send(()).unwrap();
        let error = worker.join().expect("Actions worker panicked").unwrap_err();
        assert_eq!(
            observed
                .try_recv()
                .expect("no actual ACK write failure witnessed"),
            ActionReplyStage::AckWriteFailed {
                kind: error.kind(),
                raw_os_error: error.raw_os_error(),
            }
        );
        assert!(
            matches!(
                error.kind(),
                io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
            ),
            "{error}"
        );
    });
}

#[test]
fn the_one_action_reply_joins_on_unwind_before_connect_and_during_a_partial_request() {
    for partial in [false, true] {
        let dir = tempfile::Builder::new()
            .prefix("au")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("actions.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (stages, observed) = mpsc::sync_channel(4);
        let (finished, outcome) = mpsc::sync_channel(1);
        // Kept outside the unwinding scope: EOF must not stand in for cancel.
        let mut caller = None;
        let mut unwinding_at = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            std::thread::scope(|scope| {
                let _cancel = CancelActionReply(Arc::clone(&cancelled));
                scope.spawn(move || {
                    let result = one_action_reply(
                        listener,
                        &cancelled,
                        Some(ActionReplyWatch {
                            stages,
                            release_ack: None,
                        }),
                    );
                    finished.send(result).unwrap();
                });
                assert_eq!(
                    observed.recv_timeout(Duration::from_secs(2)).unwrap(),
                    ActionReplyStage::Listening
                );
                if partial {
                    let mut stream = UnixStream::connect(&socket).unwrap();
                    stream
                        .set_write_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    stream.write_all(b"{\"op\":").unwrap();
                    caller = Some(stream);
                    assert_eq!(
                        observed.recv_timeout(Duration::from_secs(2)).unwrap(),
                        ActionReplyStage::PartialRequest
                    );
                }
                unwinding_at = Some(Instant::now());
                panic!("deliberate Actions fixture unwind");
            });
        }));
        let panic = result.expect_err("the fixture must unwind");
        assert_eq!(
            panic.downcast_ref::<&str>(),
            Some(&"deliberate Actions fixture unwind")
        );
        // Returning from scope proves the worker joined; the result proves
        // explicit cancellation, rather than timeout, EOF or a hidden panic.
        assert_eq!(outcome.try_recv().unwrap().unwrap(), None);
        assert!(
            unwinding_at.unwrap().elapsed() < Duration::from_secs(2),
            "partial={partial}: cleanup exceeded its bound"
        );
        drop(caller);
    }
}

/// A skill whose tool only makes things: nothing to tell the model, so a
/// call while its run is under way is still refused.
#[test]
fn a_repeat_call_with_only_made_steps_is_refused_while_its_run_is_under_way() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("st")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut ring = bus
        .publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap();
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let tools = root.join("tools");
    // This child outlives the scope's worker, even if an assertion unwinds.
    let mut running: Option<Running> = None;
    let cancelled = Arc::new(AtomicBool::new(false));
    std::thread::scope(|scope| {
        let _cancel = CancelActionReply(Arc::clone(&cancelled));
        let worker = scope.spawn(move || one_action_reply(actions, &cancelled, None));
        running = Some(Running(
            Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
                .env("LAMP_SKILLS_ANY_ASKER", "on")
                .args([
                    "--dir".as_ref(),
                    root.join("skills").as_os_str(),
                    "--bus-root".as_ref(),
                    root.join("bus").as_os_str(),
                    "--actions-socket".as_ref(),
                    root.join("actions.sock").as_os_str(),
                    "--tools-dir".as_ref(),
                    tools.as_os_str(),
                ])
                .spawn()
                .unwrap(),
        ));
        skill_with(
            &root.join("skills"),
            "glow",
            &TUTOR
                .replace("check_my_work", "glow")
                .replace("look = true\n", "")
                .replace(
                    "say = \"Tutor: a hint or a question, never the answer.\"\n",
                    "",
                )
                .replace("for = \"1s\"", "for = \"3s\""),
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !tools.join("tools.json").exists() {
            assert!(Instant::now() < deadline, "no tools file");
            std::thread::sleep(Duration::from_millis(50));
        }
        let call = || {
            let stream = std::os::unix::net::UnixStream::connect(tools.join("call.sock")).unwrap();
            writeln!(&stream, r#"{{"op":"call","name":"glow","args":{{}}}}"#).unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            serde_json::from_str::<serde_json::Value>(&line).unwrap()
        };
        ring.publish_json(1, &Light::new(true, "blue", 3).unwrap())
            .unwrap();
        let first = call();
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["result"]["next"], "Done.");
        // A tool without a look asks the voice for none.
        assert!(first["result"].get("look").is_none(), "{first}");
        let again = call();
        assert_eq!(again["ok"], false, "{again}");
        assert_eq!(again["error"], "I'm still doing that.");
        // No wait was added before or between those calls. Join the initial
        // exchange after both assertions, before Running can close its peer.
        let made = worker
            .join()
            .expect("Actions worker panicked")
            .expect("Actions exchange failed")
            .expect("Actions exchange cancelled before teardown");
        assert_eq!(
            made,
            serde_json::json!({"op":"call", "name":"light_colour", "args":{"colour":"white"}})
        );
    });
    drop(running);
}

/// A repeat call while the run's light is still on holds its pose again,
/// so each look comes with the head down over the page (#1051, Ten's P2):
/// a 3 s pose, a call, 5 s later another, and the pose is said again.
#[test]
fn a_repeat_tool_call_holds_the_runs_pose_again_and_only_that() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sm")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut ring = bus
        .publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap();
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let (called, lights) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in actions.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            // Kept before it is answered: a call answered was seen.
            let _ = called.send(line);
            (&stream)
                .write_all(b"{\"ok\":true,\"result\":{}}\n")
                .unwrap();
        }
    });
    let mood = UnixDatagram::bind(root.join("mood.sock")).unwrap();
    mood.set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--mood-socket".as_ref(),
                root.join("mood.sock").as_os_str(),
                "--actions-socket".as_ref(),
                root.join("actions.sock").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--state-dir".as_ref(),
                camera_yes(root, &["tutor"]).as_os_str(),
            ])
            .args(clock.args())
            .spawn()
            .unwrap(),
    );
    skill_with(
        &root.join("skills"),
        "tutor",
        &TUTOR.replace(
            "light = { colour = \"white\", for = \"1s\" }",
            "light = { colour = \"white\", for = \"10s\" }\nbody = { mood = \"reading\", for = \"3s\" }",
        ),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("tools.json").exists() {
        assert!(Instant::now() < deadline, "no tools file");
        std::thread::sleep(Duration::from_millis(50));
    }
    let call = || {
        let stream = std::os::unix::net::UnixStream::connect(tools.join("call.sock")).unwrap();
        writeln!(
            &stream,
            r#"{{"op":"call","name":"check_my_work","args":{{}}}}"#
        )
        .unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    };
    // Poses said over `window` of the program's clock, from now: a second
    // on at a time, what it says in it waited for. The pose is said by a
    // thread of its own, which a loaded runner can run later than the
    // second's 200 ms (#1569 row 69): with fewer than `due` said, the rest
    // are waited for, up to 2 s each.
    let poses = |window: Duration, due: usize| {
        let until = clock.now() + window;
        let mut buffer = [0u8; 256];
        let mut count = 0;
        while clock.now() < until {
            clock.skip_to((clock.now() + Duration::from_secs(1)).min(until));
            if let Ok(length) = mood.recv(&mut buffer) {
                assert_eq!(&buffer[..length], br#"{"level":0,"mood":"reading"}"#);
                count += 1;
            }
        }
        mood.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        while count < due {
            let Ok(length) = mood.recv(&mut buffer) else {
                break;
            };
            assert_eq!(&buffer[..length], br#"{"level":0,"mood":"reading"}"#);
            count += 1;
        }
        mood.set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        count
    };
    ring.publish_json(1, &Light::new(true, "blue", 3).unwrap())
        .unwrap();
    // Whether the pose was already said when the call was answered.
    let posed = || {
        mood.set_nonblocking(true).unwrap();
        let mut buffer = [0u8; 256];
        let said = mood.recv(&mut buffer).is_ok();
        mood.set_nonblocking(false).unwrap();
        said
    };
    assert_eq!(call()["ok"], true);
    // The head sent down and the page lit before the answer (#1146): the
    // voice asks the eyes as the answer's first audio plays, with the head
    // already moving, so the eyes wait for it to settle over the page.
    assert!(posed(), "the pose came after the answer");
    let lit = lights.try_recv().expect("the light came after the answer");
    assert!(lit.contains("white"), "{lit}");
    let first = 1 + poses(Duration::from_millis(3_500), 2);
    // Let go: nothing said between the pose's end and the second call.
    let quiet = poses(Duration::from_millis(1_500), 0);
    let again = call();
    assert_eq!(again["ok"], true, "{again}");
    assert!(posed(), "the pose again came after the answer");
    let second = 1 + poses(Duration::from_millis(3_500), 2);
    assert_eq!((first, quiet, second), (3, 0, 3));
    // The light was made once, taken above: the second call made only the
    // pose.
    let lights: Vec<String> = lights.try_iter().collect();
    assert!(lights.is_empty(), "{lights:?}");
}

/// A hello on every face that appears after a second without one.
fn hello_after_a_second() -> String {
    AT_ONCE
        .replace("light = { colour = \"warm\" }\n", "")
        .replace("near = 0.14", "absent_for = \"1s\"")
}

/// The program with `LAMP_SKILLS_ASK=policy` on a bus of its own in `root`,
/// once its hello is loaded, and the voice's say service stood in for: each
/// line it is asked to say, and when.
fn asking_the_policy_in(
    root: &Path,
    clock: &Clock,
) -> (Running, Bus, mpsc::Receiver<(String, Instant)>) {
    asking_the_policy_with(root, clock, &hello_after_a_second())
}

/// [`asking_the_policy_in`] with this hello.
fn asking_the_policy_with(
    root: &Path,
    clock: &Clock,
    hello: &str,
) -> (Running, Bus, mpsc::Receiver<(String, Instant)>) {
    asking_with(root, clock, hello, "policy")
}

/// [`asking_the_policy_with`] with `LAMP_SKILLS_ASK` as `ask` says, and the
/// eyes' known file at `known` in `root` (none there unless a test puts it).
fn asking_with(
    root: &Path,
    clock: &Clock,
    hello: &str,
    ask: &str,
) -> (Running, Bus, mpsc::Receiver<(String, Instant)>) {
    asking_with_env(root, clock, hello, ask, &[])
}

/// [`asking_with`], with these variables set for the program too.
fn asking_with_env(
    root: &Path,
    clock: &Clock,
    hello: &str,
    ask: &str,
    envs: &[(&str, &str)],
) -> (Running, Bus, mpsc::Receiver<(String, Instant)>) {
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let voice = UnixListener::bind(root.join("say.sock")).unwrap();
    let (heard, asked) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in voice.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let _ = heard.send((line, Instant::now()));
            (&stream).write_all(b"{\"outcome\":\"spoken\"}\n").unwrap();
        }
    });
    // On the host's clock the hello is there before the start, so it loads
    // at once: found by the reload it would cost `RELOAD`, two real seconds
    // (#1128). On a clock the test moves it is put in after, as before.
    let on_the_host = clock.socket.is_none();
    if on_the_host {
        skill_with(&root.join("skills"), "hello", hello);
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    // The tests' stand-in for lamp-voice's cgroup: their calls are the voice's.
    command.env("LAMP_SKILLS_ANY_ASKER", "on");
    command
        .args([
            "--dir".as_ref(),
            root.join("skills").as_os_str(),
            "--bus-root".as_ref(),
            root.join("bus").as_os_str(),
            "--gaze-socket".as_ref(),
            root.join("gaze.sock").as_os_str(),
            "--say-socket".as_ref(),
            root.join("say.sock").as_os_str(),
            "--actions-socket".as_ref(),
            root.join("actions.sock").as_os_str(),
        ])
        .args(clock.args())
        .env("LAMP_SKILLS_ASK", ask)
        .env("LAMP_SKILLS_KNOWN_FILE", root.join("known"))
        .envs(envs.iter().copied());
    let running = Running(command.spawn().unwrap());
    clock.started();
    if !on_the_host {
        skill_with(&root.join("skills"), "hello", hello);
        clock.skip(RELOAD);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while bus.subscribers(Faces::TOPIC).unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the skill was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    (running, bus, asked)
}

/// Nobody for a little over a second of the program's clock, then a face,
/// and `leave`: gone again at once. When the face was published: just
/// before, for a lower bound (the program may ask before the publish
/// returns), and just after, for an upper one.
fn a_face_appears(
    eyes: &mut lamp_bus::Publisher,
    clock: &Clock,
    leave: bool,
) -> (Instant, Instant) {
    eyes.publish_json(1, &serde_json::json!({"faces": []}))
        .unwrap();
    clock.skip(Duration::from_millis(1_300));
    let before = Instant::now();
    eyes.publish_json(1, &serde_json::from_str::<serde_json::Value>(FACE).unwrap())
        .unwrap();
    let after = Instant::now();
    if leave {
        eyes.publish_json(1, &serde_json::json!({"faces": []}))
            .unwrap();
    }
    (before, after)
}

/// The next `answered` event, within `deadline`.
fn next_answer(events: &mut lamp_bus::Subscriber, deadline: Instant) -> SkillEvent {
    while Instant::now() < deadline {
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event: SkillEvent = message.parse().unwrap();
            if event.stage == SkillStage::Answered {
                return event;
            }
        }
    }
    panic!("no answer in time");
}

/// With `LAMP_SKILLS_ASK=policy` a skill asks on `skills/ask` (#958's
/// `SkillAsk`) and acts only on a `say_now` not in shadow that names its
/// ask while its trigger still holds: a hello with its minutes away and
/// seconds there (after an answer to another ask, passed over), then a
/// `wait`, a `say_now` in shadow, one without `shadow`, one too late and
/// one after the face has gone, each left undone.
#[test]
fn asking_the_policy_a_skill_acts_only_on_a_say_now_that_names_its_ask() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sp")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    // The Policy stood in for, an ask at a time: its choice, `shadow`,
    // how long it takes, and whether it first answers another ask.
    let script: [(&str, Option<bool>, u64, bool); 6] = [
        ("say_now", Some(false), 0, true),
        ("wait", Some(false), 0, false),
        ("say_now", Some(true), 0, false),
        ("say_now", None, 0, false),
        ("say_now", Some(false), 2_800, false),
        ("say_now", Some(false), 300, false),
    ];
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let (questions, put) = mpsc::channel::<serde_json::Value>();
    let clock = Clock::at(root);
    let (policy, takes) = (bus.clone(), clock.clone());
    // The last face leaves at once: told once its leave is published, so
    // the stand-in's skip takes the leave in before the answer comes.
    let (gone, left) = mpsc::channel::<()>();
    let mut asks = policy.subscribe("skills/ask", "policy").unwrap();
    std::thread::spawn(move || {
        let mut decisions = policy
            .publisher_declared(
                "policy/decisions",
                &lamp_msgs::Decision::declaration(),
                "policy",
            )
            .unwrap();
        for (cycle, (choice, shadow, takes_ms, other_first)) in script.into_iter().enumerate() {
            let message = loop {
                if let Ok(Some(message)) = asks.recv(Duration::from_millis(100)) {
                    break message;
                }
            };
            let ask: serde_json::Value = serde_json::from_slice(&message.payload).unwrap();
            let _ = questions.send(ask.clone());
            let number = ask["ask"].as_u64().unwrap();
            let mut decision = serde_json::json!({"about": "hello", "choice": choice,
                "probability": 0.9, "answers": {}, "by": "rule", "took_ms": 3});
            if let Some(shadow) = shadow {
                decision["shadow"] = shadow.into();
            }
            if other_first {
                decision["ask"] = (number + 1).into();
                decisions.publish_json(1, &decision).unwrap();
            }
            if cycle == 5 {
                left.recv().unwrap();
            }
            // Its time is on the program's clock.
            if takes_ms > 0 {
                takes.skip(Duration::from_millis(takes_ms));
            }
            decision["ask"] = number.into();
            decisions.publish_json(1, &decision).unwrap();
        }
    });
    let (_running, bus, said) = asking_the_policy_in(root, &clock);
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut answered = Vec::new();
    let mut face_to_say = None;
    for cycle in 0..script.len() {
        let (_, face_at) = a_face_appears(&mut eyes, &clock, cycle == 5);
        if cycle == 5 {
            gone.send(()).unwrap();
        }
        answered.push(next_answer(&mut events, deadline));
        if cycle == 0 {
            let (_, said_at) = said.recv_timeout(Duration::from_secs(2)).unwrap();
            face_to_say = Some(said_at - face_at);
        }
    }
    let face_to_say = face_to_say.unwrap();
    println!("face published to say asked, the Policy answering at once: {face_to_say:?}");
    // The Policy's own time is nothing here: what is left is the bus and
    // the program, well under its old 250 ms wait.
    assert!(face_to_say < Duration::from_millis(100), "{face_to_say:?}");
    let put: Vec<serde_json::Value> = put.try_iter().collect();
    assert_eq!(put.len(), script.len(), "{put:?}");
    assert_eq!(put[0]["skill"], "hello");
    assert_eq!(put[0]["act"], "hello");
    assert!(put[0]["away_min"].is_u64() && put[0]["there_s"].is_u64());
    let numbers: Vec<u64> = put.iter().map(|ask| ask["ask"].as_u64().unwrap()).collect();
    assert!(numbers[0] > 0 && numbers.windows(2).all(|pair| pair[0] < pair[1]));
    let allowed: Vec<Option<bool>> = answered.iter().map(|event| event.allowed).collect();
    assert_eq!(
        allowed,
        [
            Some(true),
            Some(false),
            Some(false),
            Some(false),
            Some(false),
            Some(false)
        ],
        "{answered:?}"
    );
    assert!(answered[1].why.contains("wait"), "{answered:?}");
    assert!(answered[2].why.contains("in shadow"), "{answered:?}");
    assert!(answered[3].why.contains("in shadow"), "{answered:?}");
    assert!(answered[4].why.contains("did not answer"), "{answered:?}");
    assert!(answered[5].why.contains("no longer holds"), "{answered:?}");
    // Only the first say_now was said, the late one passed over too.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(said.try_iter().count(), 0);
}

/// The first builder, 30 Oct, on the launch testers' findings: with
/// `LAMP_SKILLS_ASK=skip` a hello (`[ask] policy = "hello"`) is still asked
/// of the Policy on `skills/ask`, for whom it is by the memory's id of the
/// known face (never the name), and acts only on its `say_now`: a `wait`
/// leaves it undone, as does no answer.
#[test]
fn skipping_the_ask_a_hello_is_still_asked_of_the_policy() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sh")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut asks = bus.subscribe("skills/ask", "policy").unwrap();
    let mut decisions = bus
        .publisher_declared(
            "policy/decisions",
            &lamp_msgs::Decision::declaration(),
            "policy",
        )
        .unwrap();
    let clock = Clock::at(root);
    let (_running, bus, said) = asking_with(root, &clock, &hello_after_a_second(), "skip");
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    // A known face at the lamp, as the eyes write it.
    fs::write(root.join("known"), "Alpha\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut answered = Vec::new();
    let mut put = Vec::new();
    for (cycle, choice) in ["say_now", "wait", ""].into_iter().enumerate() {
        a_face_appears(&mut eyes, &clock, false);
        let ask = next_ask(&mut asks, Duration::from_secs(5)).expect("a hello is asked");
        if !choice.is_empty() {
            let decision = serde_json::json!({"about": "hello", "choice": choice,
                "probability": 0.9, "answers": {}, "by": "rule", "took_ms": 3,
                "shadow": false, "ask": ask["ask"]});
            decisions.publish_json(1, &decision).unwrap();
        } else {
            // Unanswered: past the program's 2.5 s wait.
            clock.skip(Duration::from_millis(2_800));
        }
        put.push(ask);
        answered.push(next_answer(&mut events, deadline));
        if cycle == 0 {
            said.recv_timeout(Duration::from_secs(2))
                .expect("the say_now said the hello");
        }
    }
    assert_eq!(
        (put[0]["skill"].as_str(), put[0]["act"].as_str()),
        (Some("hello"), Some("hello"))
    );
    assert_eq!(
        put[0]["person"].as_str(),
        Some(lamp_msgs::known::person_id("Alpha").as_str()),
        "{put:?}"
    );
    assert!(
        !put[0].to_string().contains("Alpha"),
        "never the name: {put:?}"
    );
    let allowed: Vec<Option<bool>> = answered.iter().map(|event| event.allowed).collect();
    assert_eq!(
        allowed,
        [Some(true), Some(false), Some(false)],
        "{answered:?}"
    );
    assert!(answered[1].why.contains("wait"), "{answered:?}");
    assert!(answered[2].why.contains("did not answer"), "{answered:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(said.try_iter().count(), 0, "only the say_now was said");
}

/// With `LAMP_SKILLS_ASK=skip`, a skill whose `[ask]` is not the hello acts
/// at once, as before: nothing is asked on `skills/ask`, though the Policy
/// listens there.
#[test]
fn skipping_the_ask_any_other_skill_acts_at_once() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("so")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut asks = bus.subscribe("skills/ask", "policy").unwrap();
    let clock = Clock::at(root);
    let skill = hello_after_a_second().replace("policy = \"hello\"", "policy = \"unprompted\"");
    assert!(skill.contains("policy = \"unprompted\""));
    let (_running, bus, said) = asking_with(root, &clock, &skill, "skip");
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    a_face_appears(&mut eyes, &clock, false);
    let answer = next_answer(&mut events, Instant::now() + Duration::from_secs(10));
    assert_eq!(answer.allowed, Some(true), "{answer:?}");
    assert!(answer.why.contains("skipped"), "{answer:?}");
    said.recv_timeout(Duration::from_secs(2))
        .expect("said without asking");
    assert_eq!(next_ask(&mut asks, Duration::from_millis(300)), None);
}

/// The next ask on `skills/ask`, within `wait`.
fn next_ask(asks: &mut lamp_bus::Subscriber, wait: Duration) -> Option<serde_json::Value> {
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if let Some(message) = asks.recv(Duration::from_millis(50)).unwrap() {
            return Some(serde_json::from_slice(&message.payload).unwrap());
        }
    }
    None
}

/// #1685, the program: with the Policy asked, a hello with `[rest]` that
/// nobody noticed (the face still there, not turned to the lamp, not moved,
/// past its while) rests once a `say_now` made it, and the next face is not
/// asked about; one the Policy said `wait` to made nothing, so the next face
/// is.
#[test]
fn asking_the_policy_a_hello_made_and_not_noticed_rests() {
    for (choice, asked_again) in [("say_now", false), ("wait", true)] {
        // Short: a socket's whole path has to fit in 103 bytes.
        let dir = tempfile::Builder::new()
            .prefix("sr")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
        let mut asks = bus.subscribe("skills/ask", "policy").unwrap();
        let mut decisions = bus
            .publisher_declared(
                "policy/decisions",
                &lamp_msgs::Decision::declaration(),
                "policy",
            )
            .unwrap();
        let clock = Clock::at(root);
        let hello = format!(
            "{}[rest]\nafter_ignored = 1\nwithin = \"10s\"\n",
            hello_after_a_second()
        );
        let (_running, bus, said) = asking_the_policy_with(root, &clock, &hello);
        let mut eyes = bus
            .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
            .unwrap();
        let face: serde_json::Value = serde_json::from_str(FACE).unwrap();
        a_face_appears(&mut eyes, &clock, false);
        let ask = next_ask(&mut asks, Duration::from_secs(5)).expect("the face asked about");
        decisions
            .publish_json(
                1,
                &serde_json::json!({"ask": ask["ask"], "about": "hello", "choice": choice,
                    "shadow": false, "probability": 0.9, "answers": {}, "by": "rule",
                    "took_ms": 3}),
            )
            .unwrap();
        let answer = next_answer(&mut events, Instant::now() + Duration::from_secs(5));
        assert_eq!(answer.allowed, Some(choice == "say_now"), "{answer:?}");
        if choice == "say_now" {
            said.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        eyes.publish_json(1, &face).unwrap();
        clock.skip(Duration::from_secs(11));
        a_face_appears(&mut eyes, &clock, false);
        assert_eq!(
            next_ask(&mut asks, Duration::from_secs(1)).is_some(),
            asked_again,
            "{choice}"
        );
    }
}

/// On the lamp's own clock, without `--clock-control`: a Policy that
/// answers only once it has been given up is given up at its 2.5 s, not
/// before, and its late `say_now` is passed over.
#[test]
fn asking_the_policy_on_the_hosts_clock_gives_up_after_its_wait() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sh")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut asks = bus.subscribe("skills/ask", "policy").unwrap();
    let policy = bus.clone();
    // The give-up seen: the Policy's late answer is sent then, not on a
    // wait of its own.
    let (given_up, late) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut decisions = policy
            .publisher_declared(
                "policy/decisions",
                &lamp_msgs::Decision::declaration(),
                "policy",
            )
            .unwrap();
        let message = loop {
            if let Ok(Some(message)) = asks.recv(Duration::from_millis(100)) {
                break message;
            }
        };
        let ask: serde_json::Value = serde_json::from_slice(&message.payload).unwrap();
        if late.recv().is_err() {
            return;
        }
        decisions
            .publish_json(
                1,
                &serde_json::json!({"about": "hello", "choice": "say_now", "shadow": false,
                    "probability": 0.9, "answers": {}, "by": "rule", "took_ms": 3,
                    "ask": ask["ask"]}),
            )
            .unwrap();
    });
    let clock = Clock::host();
    let (_running, bus, said) = asking_the_policy_in(root, &clock);
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    let (face_at, _) = a_face_appears(&mut eyes, &clock, false);
    let answer = next_answer(&mut events, Instant::now() + Duration::from_secs(10));
    let waited = face_at.elapsed();
    assert_eq!(answer.allowed, Some(false), "{answer:?}");
    assert!(answer.why.contains("did not answer"), "{answer:?}");
    assert!(waited >= Duration::from_millis(2_500), "{waited:?}");
    // The late say_now, sent now and naming the given-up ask, is passed
    // over: no answer to it within 400 ms of the host's clock, and nothing
    // said. Were it acted on, it would be answered and said at once.
    given_up.send(()).unwrap();
    let window = Instant::now() + Duration::from_millis(400);
    while Instant::now() < window {
        if let Some(message) = events.recv(Duration::from_millis(50)).unwrap() {
            let event: SkillEvent = message.parse().unwrap();
            assert!(event.stage != SkillStage::Answered, "{event:?}");
        }
    }
    assert_eq!(said.try_iter().count(), 0);
}

/// With nobody on `skills/ask` (the Policy down, or without `--gate`) the
/// run is refused at once, not after the Policy's 2.5 s.
#[test]
fn asking_the_policy_with_nobody_to_answer_is_no_at_once() {
    let dir = tempfile::Builder::new()
        .prefix("sn")
        .tempdir_in("/tmp")
        .unwrap();
    let clock = Clock::at(dir.path());
    let (_running, bus, said) = asking_the_policy_in(dir.path(), &clock);
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut eyes = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    let (_, face_at) = a_face_appears(&mut eyes, &clock, false);
    let answer = next_answer(&mut events, Instant::now() + Duration::from_secs(5));
    assert!(face_at.elapsed() < Duration::from_secs(1), "{answer:?}");
    assert_eq!(answer.allowed, Some(false));
    assert!(answer.why.contains("nobody is subscribed"), "{answer:?}");
    assert_eq!(said.try_iter().count(), 0);
}

/// A skill that dims until its trigger ends, the light blue at 3 and the
/// actions part stood in for, its ask out to the Policy; with `moved`, the
/// skill reloaded meanwhile with its trigger moved to another topic that
/// also holds. Then the Policy says `say_now`, and, after a while, the old
/// trigger stops holding. Its answer, the `done` if any (within 3 s, or
/// 300 ms where none is expected), and the
/// actions part's calls.
fn a_held_dim_asked_of_the_policy(moved: bool) -> (SkillEvent, Option<SkillEvent>, Vec<String>) {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sr")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut asks = bus.subscribe("skills/ask", "policy").unwrap();
    // The actions part stood in for: each call, the light it shows said.
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let (called, calls) = mpsc::channel::<String>();
    let ring = bus.clone();
    std::thread::spawn(move || {
        let mut shown = ring
            .publisher_declared("light/state", &Light::declaration(), "ring")
            .unwrap();
        let mut light = Light::new(true, "blue", 3).unwrap();
        for stream in actions.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            if line.contains("light_dimmer") {
                light.level -= 1;
            } else if line.contains("light_brighter") {
                light.level += 1;
            }
            shown.publish_json(1, &light).unwrap();
            // Counted before it is answered: the run's `done` follows the
            // answer to its give-back, so a call counted after the answer
            // could come after the test had read the calls (1 of 2 on a
            // pull request's ARM64 run on 31 Oct).
            let _ = called.send(line);
            (&stream)
                .write_all(b"{\"ok\":true,\"result\":{}}\n")
                .unwrap();
        }
    });
    // The Policy stood in for: the ask is told, and answered `say_now`
    // once the test says so.
    let (asked, put) = mpsc::channel::<u64>();
    let (answer, go) = mpsc::channel::<()>();
    let policy = bus.clone();
    std::thread::spawn(move || {
        let mut decisions = policy
            .publisher_declared(
                "policy/decisions",
                &lamp_msgs::Decision::declaration(),
                "policy",
            )
            .unwrap();
        let message = loop {
            if let Ok(Some(message)) = asks.recv(Duration::from_millis(100)) {
                break message;
            }
        };
        let ask: serde_json::Value = serde_json::from_slice(&message.payload).unwrap();
        asked.send(ask["ask"].as_u64().unwrap()).unwrap();
        go.recv().unwrap();
        decisions
            .publish_json(
                1,
                &serde_json::json!({"about": "unprompted", "choice": "say_now",
                    "shadow": false, "probability": 0.9, "answers": {}, "by": "rule",
                    "took_ms": 3, "ask": ask["ask"]}),
            )
            .unwrap();
    });
    let clock = Clock::at(root);
    let (_running, bus, _said) = asking_the_policy_in(root, &clock);
    let air = lamp_bus::Declaration::new("test/Air", 1, lamp_bus::Kind::Latest);
    let mut state = bus.publisher_declared("air/state", &air, "air").unwrap();
    let mut indoor = bus.publisher_declared("air/indoor", &air, "air").unwrap();
    let stuffy = "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\ncooldown = \"10m\"\n\
        [ask]\npolicy = \"nudge\"\n[[do]]\nlight = { dim = 1, until = \"ends\" }\n";
    let skills = root.join("skills");
    skill_with(&skills, "stuffy", stuffy);
    clock.skip(RELOAD);
    let loaded = |topic: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while bus.subscribers(topic).unwrap().is_empty() {
            assert!(Instant::now() < deadline, "{topic} was never subscribed");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    loaded("air/state");
    // The light as shown just before the trigger, fresh.
    bus.publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap()
        .publish_json(1, &Light::new(true, "blue", 3).unwrap())
        .unwrap();
    let high = serde_json::json!({"co2_ppm": 1300});
    state.publish_json(1, &high).unwrap();
    put.recv_timeout(Duration::from_secs(10)).unwrap();
    if moved {
        // Its trigger moved to air/indoor, which holds too.
        skill_with(
            &skills,
            "stuffy",
            &stuffy.replace("air/state", "air/indoor"),
        );
        clock.skip(RELOAD);
        loaded("air/indoor");
        indoor.publish_json(1, &high).unwrap();
    }
    // What was published taken in, within the ask's 2.5 s.
    clock.skip(Duration::ZERO);
    answer.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let answered = next_answer(&mut events, deadline);
    // The dim made, if it is, before the trigger stops holding.
    let dimmed = calls.recv_timeout(Duration::from_millis(if moved { 300 } else { 5_000 }));
    state
        .publish_json(1, &serde_json::json!({"co2_ppm": 900}))
        .unwrap();
    clock.skip(Duration::ZERO);
    let mut done = None;
    let until = Instant::now() + Duration::from_millis(if moved { 300 } else { 3_000 });
    while done.is_none() && Instant::now() < until {
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event: SkillEvent = message.parse().unwrap();
            if event.stage == SkillStage::Done && event.skill == "stuffy" {
                done = Some(event);
            }
        }
    }
    let made = dimmed.into_iter().chain(calls.try_iter()).collect();
    (answered, done, made)
}

/// A dim held until its trigger ends, its ask out to the Policy, and the
/// skill reloaded with its trigger moved to another topic that also holds
/// (#1309's post-merge P3): the reload ends the hold before the run began,
/// so the Policy's `say_now` then does nothing, rather than dim a light
/// whose end would never come.
#[test]
fn a_say_now_after_a_reload_moved_a_held_trigger_does_nothing() {
    let (answered, done, calls) = a_held_dim_asked_of_the_policy(true);
    assert_eq!(answered.skill, "stuffy", "{answered:?}");
    assert_eq!(answered.allowed, Some(false), "{answered:?}");
    assert!(answered.why.contains("no longer holds"), "{answered:?}");
    assert!(done.is_none(), "{done:?}");
    assert!(calls.is_empty(), "{calls:?}");
}

/// Its control (Fourth on #1319): with no reload, the same `say_now` dims
/// the light, and the dim is given back when the trigger stops holding.
#[test]
fn a_say_now_with_its_trigger_still_held_dims_until_it_ends() {
    let (answered, done, calls) = a_held_dim_asked_of_the_policy(false);
    assert_eq!(answered.allowed, Some(true), "{answered:?}");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("light_dimmer"), "{calls:?}");
    assert!(calls[1].contains("light_brighter"), "{calls:?}");
    let done = done.expect("no done after the trigger ended");
    assert!(
        done.why.contains("held until its trigger ended"),
        "{}",
        done.why
    );
}

/// A skill that is not a hello asks the act its `[ask] policy` names, news,
/// a reminder or anything else as unprompted, without a hello's minutes and
/// seconds.
#[test]
fn asking_the_policy_a_skill_that_is_not_a_hello_asks_its_act() {
    let dir = tempfile::tempdir().unwrap();
    for (policy, act) in [
        ("news", "news"),
        ("reminder", "reminder"),
        ("nudge", "unprompted"),
    ] {
        let toml =
            hello_after_a_second().replace("policy = \"hello\"", &format!("policy = \"{policy}\""));
        let skill = skill_with(dir.path(), policy, &toml);
        let mut engine = Engine::new(vec![load(&skill).unwrap()], false).asking_the_policy();
        assert!(
            engine
                .observe(Faces::TOPIC, 0, NOBODY.as_bytes(), None)
                .is_empty()
        );
        let runs = engine.observe(Faces::TOPIC, 2_000_000, FACE.as_bytes(), None);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            runs[0].ask,
            Some(serde_json::json!({"skill": policy, "act": act}))
        );
    }
}

#[test]
fn a_skills_own_move_loads_as_the_body_takes_it_and_a_bad_one_is_refused_with_why() {
    let toml = AT_ONCE.replace(
        "body = { look_at = \"face\" }",
        "body = { move = \"sway\" }",
    );
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "hello", &toml);
    fs::create_dir(skill.join("moves")).unwrap();
    fs::write(skill.join("moves/sway.json"), sway("sway", 60)).unwrap();
    let runs = runs_at(
        &skill,
        &[(0, Faces::TOPIC, NOBODY), (1, Faces::TOPIC, FACE)],
    );
    let calls = &runs[0].1;
    let Some(Call::Move(clip)) = calls.first() else {
        panic!("{runs:?}");
    };
    assert_eq!(clip.name, "sway");
    assert_eq!(clip.frames.len(), 41);
    assert_eq!(
        calls[0].named(),
        ("body.move", serde_json::json!({ "move": "sway" }))
    );
    // What the program sends the mood socket is a move the body plays.
    let datagram = serde_json::json!({ "move": clip }).to_string();
    let played = lamp_body::moves::Sent::default()
        .take(datagram.as_bytes())
        .unwrap()
        .unwrap();
    assert_eq!((played.name, played.frames), ("sway", &clip.frames[..]));
    // What the body would refuse is refused here, and why.
    for (text, why) in [
        (sway("sway", 201), "farther than 200"),
        (
            sway("sway", 60).replace("\"step_ms\":50", "\"step_ms\":20"),
            "not from 40 to 1000",
        ),
        (
            sway("sway", 60).replace("\"step_ms\":50", "\"step_ms\":300"),
            "not 1500 to 10000",
        ),
        (
            sway("sway", 60).replace("\"step_ms\"", "\"speed\":2,\"step_ms\""),
            "not a move",
        ),
        (sway("nod", 60), "names \"nod\", not \"sway\""),
    ] {
        fs::write(skill.join("moves/sway.json"), &text).unwrap();
        let error = load(&skill).unwrap_err();
        assert!(
            error.contains("moves/sway.json") && error.contains(why),
            "{why}: {error}"
        );
    }
    // Looked at before it is read: too long, or not a regular file (a pipe
    // there would stall every skill's load).
    let long = sway("sway", 60).replace(
        "\"step_ms\"",
        &format!("{}\"step_ms\"", " ".repeat(300 * 1024)),
    );
    fs::write(skill.join("moves/sway.json"), long).unwrap();
    assert!(
        load(&skill)
            .unwrap_err()
            .contains("longer than 262144 bytes")
    );
    fs::remove_file(skill.join("moves/sway.json")).unwrap();
    fs::create_dir(skill.join("moves/sway.json")).unwrap();
    assert!(
        load(&skill)
            .unwrap_err()
            .contains("moves/sway.json: not a file")
    );
    // A move in the body's own name, and a file that is not there.
    fs::write(skill.join("moves/nod.json"), sway("nod", 60)).unwrap();
    for (step, why) in [
        (
            "body = { move = \"nod\" }",
            "one of the body's own gestures",
        ),
        ("body = { move = \"gone\" }", "moves/gone.json"),
        ("body = { move = \"../sway\" }", "not a file name in moves/"),
    ] {
        let toml = AT_ONCE.replace("body = { look_at = \"face\" }", step);
        fs::write(skill.join("skill.toml"), granted(&toml)).unwrap();
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{step}: {error}");
    }
}

/// A 2 s move of the head and back, 50 ms a step: the body's file format.
fn sway(name: &str, peak: i16) -> String {
    let mut frames = vec![[0i16; 5]];
    for step in 1..40i16 {
        let share = if step <= 20 { step } else { 40 - step };
        frames.push([0, peak * share / 20, 0, 0, 0]);
    }
    frames.push([0; 5]);
    serde_json::json!({ "name": name, "step_ms": 50, "frames": frames }).to_string()
}

/// Dance's shape (#999): a tool with a choice and a flag, its clip after the
/// model's line.
const JIG: &str = r#"
needs = ["voice", "body", "light"]
tool = "jig"
[choice]
name = "style"
about = "The mood."
one_of = ["calm", "jazz"]
[flag]
name = "long"
about = "Twice."
[[do]]
say = "Say you will."
[[do]]
after = "say"
light = { colour = "warm" }
[[do]]
body = { gesture = { calm = ["dance_chill", "dance_waltz"], jazz = ["dance_jazz"] }, again_if = "long" }
"#;

#[test]
fn a_tools_choice_and_flag_are_told_to_the_model_and_checked_on_a_call() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(dir.path(), "jig", JIG)).unwrap();
    assert_eq!(
        tools_file(std::slice::from_ref(&skill)),
        serde_json::json!({"tools": [{
            "name": "jig",
            "description": "A test.",
            "parameters": {"type": "object", "properties": {
                "style": {"type": "string", "enum": ["calm", "jazz"], "description": "The mood."},
                "long": {"type": "boolean", "description": "Twice."},
            }},
        }], "body": ["jig"]})
    );
    let mut engine = Engine::new(vec![skill], false);
    let mut gestures = |args: serde_json::Value| -> Vec<String> {
        engine
            .tool("jig", &args, 7)
            .unwrap()
            .calls
            .into_iter()
            .filter_map(|call| match call {
                Call::Gesture(name) => Some(name),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        gestures(serde_json::json!({"style": "jazz"})),
        ["dance_jazz"]
    );
    assert_eq!(
        gestures(serde_json::json!({"style": "jazz", "long": true})),
        ["dance_jazz", "dance_jazz"]
    );
    assert!(
        ["dance_chill", "dance_waltz"]
            .contains(&gestures(serde_json::json!({"style": "calm"}))[0].as_str())
    );
    // None given: any of the three.
    assert_eq!(gestures(serde_json::Value::Null).len(), 1);
    let calls = engine.tool("jig", &serde_json::json!({}), 7).unwrap().calls;
    assert_eq!(calls[0], Call::Say("Say you will.".into()));
    assert_eq!(calls[1], Call::AfterSay);
    for (args, why) in [
        (serde_json::json!({"style": "hype"}), "one of"),
        (serde_json::json!({"long": "yes"}), "true or false"),
        (serde_json::json!({"tempo": 3}), "not an argument"),
        (serde_json::json!([1]), "an object"),
    ] {
        let error = engine.tool("jig", &args, 7).unwrap_err();
        assert!(error.contains(why), "{args}: {error}");
    }
}

#[test]
fn the_loader_refuses_a_clip_it_does_not_have_and_arguments_it_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    for (from, to, why) in [
        (
            "\"dance_jazz\"]",
            "\"moonwalk\"]",
            "not one of the body's clips",
        ),
        (
            "\"dance_jazz\"]",
            "\"idle\"]",
            "not one of the body's clips",
        ),
        (", jazz = [\"dance_jazz\"]", "", "for each of"),
        (
            "again_if = \"long\"",
            "again_if = \"twice\"",
            "names the skill's flag",
        ),
        ("after = \"say\"", "after = \"look\"", "only \"say\""),
        ("name = \"long\"", "name = \"style\"", "different names"),
        (
            "one_of = [\"calm\", \"jazz\"]",
            "one_of = []",
            "one_of is 1 to 16",
        ),
        (
            "tool = \"jig\"",
            "[trigger]\ntopic = \"humans/faces/tracked\"\n[ask]\npolicy = \"x\"",
            "argument of the skill's tool",
        ),
    ] {
        assert!(JIG.contains(from), "{from}");
        let toml = JIG.replace(from, to);
        let error = load(&skill_with(
            &dir.path().join(why.replace([' ', '"', '\''], "_")),
            "jig",
            &toml,
        ))
        .unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    // Every V1 dance, and the six gestures, are the body's.
    for clip in [
        "dance_chill",
        "dance_groove",
        "dance_hype",
        "dance_waltz",
        "dance_jazz",
        "nod",
        "stretching",
    ] {
        assert!(lamp_skills::gesture_known(clip), "{clip}");
    }
}

/// The clip a short test plays: the body's nod, about 3 s.
const NODS: &str = r#"
tool = "nods"
[flag]
name = "long"
about = "Twice."
[[do]]
say = "Say you will."
[[do]]
after = "say"
light = { colour = "warm" }
[[do]]
body = { gesture = "nod", again_if = "long" }
"#;

/// The body's rule for a gesture on its mood socket
/// (`crates/body/src/body.rs`, `run_body`): at each step it reads what came
/// since the step before, once, takes a gesture only while none plays, and
/// lets a clip go at the first step that reaches its length, after that
/// step's read. A gesture that comes while one plays is dropped.
#[derive(Default)]
struct StandInBody {
    /// Since when the clip plays, its length and name.
    playing: Option<(u64, u64, String)>,
}

/// What the stand-in body says on `body/gesture` of the clips it takes.
#[derive(Clone, Copy, PartialEq)]
enum Says {
    /// `began`, then `over` when it has played, or at once when a hand
    /// pushes it (`body/hand`), as lamp-body does.
    BeganOver,
    /// `dropped`, and plays nothing: paused, or a hand holds it.
    Dropped,
    /// `began`, and nothing when it ends: a body without the topic.
    NoOver,
    /// `began`, then, a step later, `dropped`: ended for a higher ask
    /// (#1239, `ended: by conversation`), as lamp-body says it (#1230).
    EndedBy,
    /// `dropped` as [`Says::Dropped`], naming the asker, why and who holds
    /// the body, as lamp-body says it under `--arbitration on` (#940).
    Busy,
    /// As [`Says::BeganOver`], with another skill's `nod` said dropped
    /// first, which is not the run's.
    AnothersFirst,
    /// As [`Says::BeganOver`] for the first, and [`Says::Busy`] for the
    /// second: the run's last clip dropped.
    LastBusy,
}

impl StandInBody {
    /// One step at `now_us`, with the gesture read in it: whether it was
    /// taken (and so began), and the clip that ended in it, if one did.
    fn step(&mut self, now_us: u64, gesture: Option<&str>) -> (Option<bool>, Option<String>) {
        let taken = gesture.map(|name| {
            let free = self.playing.is_none();
            if free {
                self.playing = Some((now_us, clip_us(name).unwrap(), name.to_owned()));
            }
            free
        });
        let mut ended = None;
        if let Some((since, length, name)) = &self.playing
            && now_us - since >= *length
        {
            ended = Some(name.clone());
            self.playing = None;
        }
        (taken, ended)
    }

    /// Steps every `BODY_STEP_US` on `mood`, as the body does, until the
    /// socket is gone, on the program's `clock`, saying on `bus`'s
    /// `body/gesture` what `says`: each clip begun, and when, on `played`;
    /// each gesture taken (or, with [`Says::Dropped`], said dropped) on
    /// `took`; each dropped as another played on `dropped`.
    fn run(
        mood: UnixDatagram,
        bus: &Bus,
        says: Says,
        clock: Clock,
        took: mpsc::Sender<Instant>,
        played: mpsc::Sender<(Instant, String)>,
        dropped: mpsc::Sender<(Instant, String)>,
    ) {
        mood.set_nonblocking(true).unwrap();
        let mut gestures = bus
            .publisher_declared(BodyGesture::TOPIC, &BodyGesture::declaration(), "body")
            .unwrap();
        let bus = bus.clone();
        std::thread::spawn(move || {
            let mut body = Self::default();
            let began = clock.now();
            let mut next = Instant::now();
            let mut buffer = [0u8; 512];
            // Each gesture said, with whose it was and who holds the body
            // for a drop told under arbitration.
            let mut say = |name: &str, state, told: Option<(Option<String>, &str)>| {
                let (source, by) = told.unzip();
                let _ = gestures.publish_json(
                    1,
                    &BodyGesture {
                        name: name.to_owned(),
                        state,
                        source: source.flatten(),
                        why: by.map(|_| "dropped: busy, skill".to_owned()),
                        by: by.map(str::to_owned),
                        mark: None,
                    },
                );
            };
            let mut heard = 0;
            loop {
                let mut asked = None;
                loop {
                    match mood.recv(&mut buffer) {
                        Ok(length) => {
                            asked = Some(String::from_utf8_lossy(&buffer[..length]).into_owned());
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => return,
                    }
                }
                let now = clock.now();
                let ask = asked
                    .as_deref()
                    .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap());
                let name = ask
                    .as_ref()
                    .map(|ask| ask["gesture"].as_str().unwrap().to_owned());
                let source = ask
                    .as_ref()
                    .and_then(|ask| ask["source"].as_str().map(str::to_owned));
                heard += usize::from(name.is_some());
                let busy = says == Says::Busy || (says == Says::LastBusy && heard == 2);
                let now_us = u64::try_from((now - began).as_micros()).unwrap();
                if says == Says::Dropped || busy {
                    if let Some(name) = name {
                        let told = busy.then_some((source, "skill:stretch-break"));
                        say(&name, GestureState::Dropped, told);
                        let _ = took.send(now);
                    }
                } else {
                    if says == Says::AnothersFirst
                        && let Some(name) = &name
                    {
                        let other = Some((Some("skill:other".to_owned()), "skill:nods"));
                        say(name, GestureState::Dropped, other);
                    }
                    // A hand on it: the clip is let go, and said over.
                    let pushed = bus
                        .latest(Hand::TOPIC)
                        .ok()
                        .flatten()
                        .and_then(|message| message.parse::<Hand>().ok())
                        .is_some_and(|hand| hand.pushed);
                    let began_over =
                        matches!(says, Says::BeganOver | Says::AnothersFirst | Says::LastBusy);
                    if pushed
                        && began_over
                        && let Some((_, _, name)) = body.playing.take()
                    {
                        say(&name, GestureState::Over, None);
                    }
                    if says == Says::EndedBy
                        && let Some((since, _, playing)) = &body.playing
                        && now_us > *since
                    {
                        say(playing, GestureState::Dropped, None);
                        body.playing = None;
                    }
                    let (taken, ended) = body.step(now_us, name.as_deref());
                    match (taken, asked, name) {
                        (Some(true), Some(text), Some(name)) => {
                            say(&name, GestureState::Began, None);
                            let _ = took.send(now);
                            if played.send((now, text)).is_err() {
                                return;
                            }
                        }
                        (Some(false), Some(text), _) => {
                            let _ = dropped.send((now, text));
                        }
                        _ => {}
                    }
                    if let Some(name) = ended
                        && began_over
                    {
                        say(&name, GestureState::Over, None);
                    }
                }
                next += Duration::from_micros(BODY_STEP_US);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        });
    }
}

#[test]
fn the_body_drops_a_clip_sent_at_the_first_ones_length_and_takes_one_sent_a_few_steps_later() {
    // A long dance sends a second clip after the first (#999). In time of
    // the body's own steps, at every phase of them against the sends.
    for name in [
        "nod",
        "dance_chill",
        "dance_waltz",
        "dance_groove",
        "dance_hype",
        "dance_jazz",
    ] {
        let length = clip_us(name).unwrap();
        for phase_us in (0..BODY_STEP_US).step_by(1_000) {
            let taken = |second_us: u64| -> Vec<bool> {
                let mut body = StandInBody::default();
                let sends = [0, second_us];
                let mut sent = 0;
                let mut taken = Vec::new();
                let mut now_us = phase_us;
                while now_us < 3 * length {
                    let mut asked = None;
                    while sent < sends.len() && sends[sent] <= now_us {
                        asked = Some(name);
                        sent += 1;
                    }
                    taken.extend(body.step(now_us, asked).0);
                    now_us += BODY_STEP_US;
                }
                taken
            };
            // The clip's length after the first, as it was sent before: dropped.
            assert_eq!(taken(length), [true, false], "{name} at {phase_us}");
            // Sooner, while it plays: dropped too.
            assert_eq!(taken(length - BODY_STEP_US), [true, false]);
            // The program's: taken.
            assert_eq!(
                taken(length + CLIP_GAP_US),
                [true, true],
                "{name} at {phase_us}"
            );
        }
    }
}

/// How the model's line ends in [`the_dance`].
#[derive(Clone, Copy, PartialEq)]
enum Line {
    /// Spoken from 200 to 700 ms after the call, then `resting`.
    Said,
    /// Spoken for 30 ms, then thinking for 1.5 s while it plays, then
    /// `resting`.
    Thinking,
    /// Spoken from 200 to 700 ms, and cut: the person spoke over it, so
    /// the voice listens.
    Cut,
}

/// What the program did with one call of `nods` with `long`, against a
/// stand-in body that drops a gesture sent while one plays and says on
/// `body/gesture` what `says`: with `push`, a hand pushes the body 1 s into
/// the first nod. When the voice stopped, each gesture the body began and
/// when, the actions part's calls, the run's done event, and how many
/// gestures reached the body. No gesture is dropped for another playing.
fn the_dance(
    push: bool,
    ending: Line,
) -> (Instant, Vec<(Instant, String)>, Vec<String>, SkillEvent) {
    let (stopped, played, lights, done, _) = the_dance_saying(push, ending, Says::BeganOver);
    (stopped, played, lights, done)
}

fn the_dance_saying(
    push: bool,
    ending: Line,
    says: Says,
) -> (
    Instant,
    Vec<(Instant, String)>,
    Vec<String>,
    SkillEvent,
    usize,
) {
    the_dance_asking(push, ending, says, false)
}

/// The same, with `LAMP_BODY_REQUESTS=on` when `body_requests` (#940).
fn the_dance_asking(
    push: bool,
    ending: Line,
    says: Says,
    body_requests: bool,
) -> (
    Instant,
    Vec<(Instant, String)>,
    Vec<String>,
    SkillEvent,
    usize,
) {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("dn")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    skill_with(&root.join("skills"), "nods", NODS);
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
    let (called, lights) = mpsc::channel();
    let ring = bus.clone();
    std::thread::spawn(move || {
        let mut shown = ring
            .publisher_declared("light/state", &Light::declaration(), "ring")
            .unwrap();
        let mut light = Light::new(true, "blue", 3).unwrap();
        for stream in actions.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let call: serde_json::Value = serde_json::from_str(&line).unwrap();
            if call["name"] == "light_colour" {
                light.colour = call["args"]["colour"].as_str().unwrap().into();
            }
            shown.publish_json(1, &light).unwrap();
            (&stream)
                .write_all(b"{\"ok\":true,\"result\":{}}\n")
                .unwrap();
            let _ = called.send(line);
        }
    });
    let mood = UnixDatagram::bind(root.join("mood.sock")).unwrap();
    let (moved, gestures) = mpsc::channel();
    let (lost, dropped) = mpsc::channel();
    let clock = Clock::at(root);
    let (took, taken) = mpsc::channel();
    StandInBody::run(mood, &bus, says, clock.clone(), took, moved, lost);
    let tools = root.join("tools");
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    // The tests' stand-in for lamp-voice's cgroup: their calls are the voice's.
    command.env("LAMP_SKILLS_ANY_ASKER", "on");
    command
        .args([
            "--dir".as_ref(),
            root.join("skills").as_os_str(),
            "--bus-root".as_ref(),
            root.join("bus").as_os_str(),
            "--actions-socket".as_ref(),
            root.join("actions.sock").as_os_str(),
            "--mood-socket".as_ref(),
            root.join("mood.sock").as_os_str(),
            "--tools-dir".as_ref(),
            tools.as_os_str(),
        ])
        .args(clock.args())
        .env_remove("LAMP_BODY_REQUESTS");
    if body_requests {
        command.env("LAMP_BODY_REQUESTS", "on");
    }
    let _running = Running(command.spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(20);
    while !tools.join("tools.json").exists() {
        assert!(Instant::now() < deadline, "no tools file");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut voice = bus
        .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
        .unwrap();
    let mut hand = bus
        .publisher_declared(Hand::TOPIC, &Hand::declaration(), "body")
        .unwrap();
    hand.publish_json(1, &serde_json::json!({"pushed": false, "since_us": 0}))
        .unwrap();
    voice
        .publish_json(1, &serde_json::json!({"state": "thinking"}))
        .unwrap();
    bus.publisher_declared("light/state", &Light::declaration(), "ring")
        .unwrap()
        .publish_json(1, &Light::new(true, "blue", 3).unwrap())
        .unwrap();
    let stream = std::os::unix::net::UnixStream::connect(tools.join("call.sock")).unwrap();
    writeln!(
        &stream,
        r#"{{"op":"call","name":"nods","args":{{"long":true}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    assert!(line.contains("Say you will."), "{line}");
    // At once: the program takes the voice's latest state when it looks
    // (`said_lately`), so `speaking` said before it begins to wait is seen
    // all the same (#1806).
    voice
        .publish_json(1, &serde_json::json!({"state": "speaking"}))
        .unwrap();
    if ending == Line::Thinking {
        // As lamp-06c1 did on 2026-10-16: speaking for a moment, then
        // thinking while the line still plays.
        std::thread::sleep(Duration::from_millis(30));
        voice
            .publish_json(1, &serde_json::json!({"state": "thinking"}))
            .unwrap();
        clock.skip(Duration::from_millis(1_500));
        // The program looks at the voice every 20 ms.
        std::thread::sleep(Duration::from_millis(100));
    } else {
        std::thread::sleep(Duration::from_millis(500));
    }
    // Nothing moves or lights while the lamp speaks its line.
    assert!(gestures.try_recv().is_err());
    assert!(lights.try_recv().is_err());
    // A line said to its end leaves the voice resting (lamp-06c1's asks 8,
    // 14 and 16); one spoken over, listening.
    let after = if ending == Line::Cut {
        "listening"
    } else {
        "resting"
    };
    voice
        .publish_json(1, &serde_json::json!({ "state": after }))
        .unwrap();
    let stopped = clock.now();
    let nod = Duration::from_micros(clip_us("nod").unwrap());
    let gap = Duration::from_micros(CLIP_GAP_US);
    let mut played = Vec::new();
    let mut reached = 0;
    if ending != Line::Cut {
        // Sent at the line's end, and taken (or said dropped) at once.
        taken.recv_timeout(Duration::from_secs(5)).unwrap();
        reached += 1;
        if !matches!(says, Says::Dropped | Says::Busy) {
            played.push(gestures.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        if push {
            clock.skip_to(stopped + Duration::from_secs(1));
            hand.publish_json(1, &serde_json::json!({"pushed": true, "since_us": 5}))
                .unwrap();
        } else if says == Says::NoOver {
            // The clip ends and nothing says so: past its length, the gap
            // and the 3 s the program waits for `over`.
            clock.skip_to(played[0].0 + nod + gap + Duration::from_millis(3_100));
        } else if matches!(says, Says::BeganOver | Says::AnothersFirst | Says::LastBusy) {
            // Nothing more is sent while the clip plays.
            std::thread::sleep(Duration::from_millis(300));
            assert!(taken.try_recv().is_err());
            // It ends at its length: the body says `over`, and the program
            // sends the next, which the body takes.
            clock.skip_to(played[0].0 + nod);
            let second = taken.recv_timeout(Duration::from_secs(5)).unwrap();
            reached += 1;
            if says == Says::LastBusy {
                // Said dropped as it came: the run ends at its length.
                clock.skip_to(second + nod + gap);
            } else {
                played.push(gestures.recv_timeout(Duration::from_secs(5)).unwrap());
                // The run is done once that one has played too.
                clock.skip_to(played[1].0 + nod + gap);
            }
        }
    }
    let done = loop {
        assert!(Instant::now() < deadline, "the run never ended");
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event: SkillEvent = message.parse().unwrap();
            if event.stage == SkillStage::Done {
                break event;
            }
        }
    };
    // The body steps on a little after the run: a gesture it dropped is
    // seen.
    std::thread::sleep(Duration::from_millis(3 * BODY_STEP_US / 1_000));
    let dropped: Vec<_> = dropped.try_iter().collect();
    assert!(dropped.is_empty(), "dropped {dropped:?}; {}", done.why);
    played.extend(gestures.try_iter());
    reached += taken.try_iter().count();
    (stopped, played, lights.try_iter().collect(), done, reached)
}

#[test]
fn a_dance_waits_for_the_line_plays_twice_and_gives_the_light_back_at_its_end() {
    let (stopped, gestures, lights, done) = the_dance(false, Line::Said);
    let nod = Duration::from_micros(clip_us("nod").unwrap());
    // Both taken by a body that drops a gesture sent while one plays.
    assert_eq!(gestures.len(), 2, "{gestures:?}; {}", done.why);
    assert!(
        gestures
            .iter()
            .all(|(_, text)| text == r#"{"gesture":"nod"}"#)
    );
    // The first within 300 ms of the line's end (#999's target); the second
    // once the body said the first was over, at its length.
    let first = gestures[0].0 - stopped;
    assert!(first < Duration::from_millis(300), "{first:?}");
    let between = gestures[1].0 - gestures[0].0;
    assert!(
        between >= nod && between < nod + Duration::from_millis(300),
        "{between:?}"
    );
    assert!(lights[0].contains("warm"), "{lights:?}");
    assert!(lights.last().unwrap().contains("blue"), "{lights:?}");
    assert!(
        done.why.contains("light given back to on blue at 3"),
        "{}",
        done.why
    );
}

#[test]
fn a_clip_the_body_said_dropped_is_followed_by_nothing() {
    // `body/gesture` said `dropped` for the first: nothing more is sent.
    let (_, played, _, done, reached) = the_dance_saying(false, Line::Said, Says::Dropped);
    assert!(played.is_empty(), "{played:?}");
    assert_eq!(reached, 1, "{}", done.why);
    assert!(
        done.why.contains(
            "gesture nod: not sent, the body dropped nod (body/gesture), so nothing more is sent"
        ),
        "{}",
        done.why
    );
}

/// #940: under arbitration the body names whose a drop was, why and who
/// holds the body; the run says so. The next three tests are the same
/// dance's other cases, one each so that each runs beside the others
/// (#1806: together they took 4.4 s).
#[test]
fn a_clip_dropped_for_another_skill_says_why_and_who_holds_the_body() {
    let (_, played, _, done, reached) = the_dance_asking(false, Line::Said, Says::Busy, true);
    assert!(played.is_empty(), "{played:?}");
    assert_eq!(reached, 1, "{}", done.why);
    assert!(
        done.why.contains(
            "gesture nod: not sent, the body dropped nod (dropped: busy, skill, held by \
             skill:stretch-break), so nothing more is sent"
        ),
        "{}",
        done.why
    );
}

/// #940: the run's last clip has no next to wait on it: its drop is said at
/// the run's end.
#[test]
fn a_last_clip_dropped_for_another_skill_is_said_at_the_runs_end() {
    let (_, played, _, done, reached) = the_dance_asking(false, Line::Said, Says::LastBusy, true);
    assert_eq!((played.len(), reached), (1, 2), "{}", done.why);
    assert!(
        done.why
            .contains("the body dropped nod (dropped: busy, skill, held by skill:stretch-break)"),
        "{}",
        done.why
    );
}

/// Without the skill's switch (and so on a product lamp, the body's off
/// too), the run says nothing new of a last clip dropped (the reviewer on
/// #1473).
#[test]
fn without_body_requests_a_last_clip_dropped_is_not_said() {
    let (_, played, _, done, _) = the_dance_asking(false, Line::Said, Says::LastBusy, false);
    assert_eq!(played.len(), 1, "{}", done.why);
    assert!(!done.why.contains("the body dropped"), "{}", done.why);
}

/// #940: another skill's nod dropped is not this run's: both are played.
#[test]
fn another_skills_dropped_clip_is_not_the_runs_own() {
    let (_, played, _, done, reached) =
        the_dance_asking(false, Line::Said, Says::AnothersFirst, true);
    assert_eq!((played.len(), reached), (2, 2), "{}", done.why);
    assert!(!done.why.contains("dropped"), "{}", done.why);
}

#[test]
fn a_clip_ended_for_a_higher_ask_is_followed_by_nothing() {
    // The first began, then the body ended it for the conversation's
    // gesture and said `dropped` (`ended: by conversation`): no second.
    let (_, played, _, done, reached) = the_dance_saying(false, Line::Said, Says::EndedBy);
    assert_eq!(played.len(), 1, "{played:?}");
    assert_eq!(reached, 1, "{}", done.why);
    assert!(
        done.why.contains(
            "gesture nod: not sent, the body dropped nod (body/gesture), so nothing more is sent"
        ),
        "{}",
        done.why
    );
}

#[test]
fn with_no_over_from_the_body_the_second_clip_is_not_sent() {
    // The first played, and `body/gesture` never said it was over: past its
    // length and 3 s more, the second is not sent, and `done` says why.
    let (_, played, _, done, reached) = the_dance_saying(false, Line::Said, Says::NoOver);
    assert_eq!(played.len(), 1, "{played:?}");
    assert_eq!(reached, 1, "{}", done.why);
    assert!(
        done.why.contains(
            "gesture nod: not sent, the body said no over for nod on body/gesture within"
        ),
        "{}",
        done.why
    );
}

/// #940's skills half: with `LAMP_BODY_REQUESTS=on`, each gesture a skill
/// sends says who asks, `skill:<name>` at `skill`, as a body with
/// `--arbitration on` weighs it. Without it, as before (the test above).
#[test]
fn with_body_requests_each_gesture_a_skill_sends_says_who_asks() {
    let (_, gestures, _, done, _) = the_dance_asking(false, Line::Said, Says::BeganOver, true);
    assert_eq!(gestures.len(), 2, "{gestures:?}; {}", done.why);
    for (_, text) in &gestures {
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(text).unwrap(),
            serde_json::json!({"gesture": "nod", "source": "skill:nods", "priority": "skill"}),
        );
    }
}

#[test]
fn a_hand_on_the_body_ends_the_dance_and_the_clip_is_not_sent_again() {
    // The body lets the clip go under the hand and says it `over`: the
    // second is not sent all the same.
    let (_, gestures, lights, done, reached) = the_dance_saying(true, Line::Said, Says::BeganOver);
    assert_eq!(gestures.len(), 1, "{gestures:?}; {}", done.why);
    assert_eq!(reached, 1, "{}", done.why);
    assert!(
        done.why
            .contains("gesture nod: not sent, the body was pushed"),
        "{}",
        done.why
    );
    assert!(lights.last().unwrap().contains("blue"), "{lights:?}");
}

#[test]
fn thinking_after_a_moment_of_speaking_is_still_the_line() {
    // Nothing moves in the 1.5 s of thinking (checked in `the_dance`); the
    // clip comes when the turn ends.
    let (stopped, gestures, _, done) = the_dance(false, Line::Thinking);
    let first = gestures[0].0 - stopped;
    assert!(
        first < Duration::from_millis(300),
        "{first:?}; {}",
        done.why
    );
}

#[test]
fn a_line_the_person_spoke_over_is_not_followed_by_the_dance() {
    // The voice went from speaking to listening: the lamp stops and
    // listens. No clip, no glow, and so no light to give back.
    let (_, gestures, lights, done) = the_dance(false, Line::Cut);
    assert!(gestures.is_empty(), "{gestures:?}; {}", done.why);
    assert!(lights.is_empty(), "{lights:?}; {}", done.why);
    assert!(
        done.why.contains(
            "the line was cut (the voice went from speaking to listening): nothing after it is made"
        ),
        "{}",
        done.why
    );
}

/// Dance's `[again]` (#999), on a tool with a short clip.
const AGAIN: &str = r#"
tool = "jig"
[again]
within = "45s"
if_heard = ["Dance", "again", "one more"]
told = "You just danced."
[[do]]
body = { gesture = "acknowledge" }
"#;

/// The same tool without `[again]`.
const NO_AGAIN: &str = r#"
tool = "jig"
[[do]]
body = { gesture = "acknowledge" }
"#;

/// #8475 (the first builder's P3 on #8550): a call refused after the
/// engine marked its tool run (the named-ask gate in lamp-skills'
/// `tool_call`) is taken back, its last run's time as it was, so an
/// `[again]` skill's next named ask runs, never told its again line; a
/// tool that had run before keeps that run's time.
#[test]
fn a_refused_calls_run_is_taken_back_for_again() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(dir.path(), "jig", AGAIN)).unwrap();
    let mut engine = Engine::new(vec![skill], false);
    let null = serde_json::Value::Null;
    assert_eq!(engine.tool_ran_at("jig"), None);
    assert!(engine.tool("jig", &null, 1_000_000).is_ok());
    engine.tool_not_run("jig", None);
    assert_eq!(engine.tool_ran_at("jig"), None);
    assert!(
        engine.tool("jig", &null, 2_000_000).is_ok(),
        "not told its again line"
    );
    let before = engine.tool_ran_at("jig");
    assert_eq!(before, Some(2_000_000));
    assert!(engine.tool("jig", &null, 60_000_000).is_ok());
    engine.tool_not_run("jig", before);
    assert_eq!(engine.tool_ran_at("jig"), Some(2_000_000));
}

#[test]
fn the_loader_refuses_an_again_it_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    for (from, to, why) in [
        (
            "tool = \"jig\"",
            "[trigger]\ntopic = \"humans/faces/tracked\"\n[ask]\npolicy = \"x\"",
            "a skill with one",
        ),
        ("within = \"45s\"", "within = \"soon\"", "not a duration"),
        (
            "if_heard = [\"Dance\", \"again\", \"one more\"]",
            "if_heard = []",
            "at least one word",
        ),
        ("\"one more\"", "\" \"", "none of them empty"),
        ("told = \"You just danced.\"", "told = \"\"", "told is"),
        ("told = ", "said = ", "unknown field"),
    ] {
        assert!(AGAIN.contains(from), "{from}");
        let error = load(&skill_with(
            &dir.path().join(why.replace([' ', '"', '\''], "_")),
            "jig",
            &AGAIN.replace(from, to),
        ))
        .unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    // Without told, a general one.
    let skill = load(&skill_with(
        &dir.path().join("plain"),
        "jig",
        &AGAIN.replace("told = \"You just danced.\"\n", ""),
    ))
    .unwrap();
    let mut engine = Engine::new(vec![skill], false);
    assert!(engine.tool("jig", &serde_json::Value::Null, 0).is_ok());
    let why = engine.tool("jig", &serde_json::Value::Null, 1).unwrap_err();
    assert!(why.contains("you just did this"), "{why}");
    // Dance's own: 45 s.
    let dance = load(&skills_root().join("dance")).unwrap();
    let mut engine = Engine::new(vec![dance], false);
    assert_eq!(engine.topics(), ["voice/heard"]);
    let mut dance = |at_us: u64| engine.tool("dance", &serde_json::Value::Null, at_us);
    assert!(dance(0).is_ok());
    let why = dance(28_000_000).unwrap_err();
    assert!(why.starts_with("You just danced."), "{why}");
    assert!(dance(44_999_999).is_err());
    assert!(dance(45_000_000).is_ok());
    // Its entries are whole words: "guidance" asks for nothing, "dancing"
    // does (Seventh, #1012).
    let heard = |text: &str| serde_json::json!({"text": text, "finished": true}).to_string();
    let null = serde_json::Value::Null;
    engine.observe(
        "voice/heard",
        46_000_000,
        heard("Can you give me some guidance?").as_bytes(),
        None,
    );
    assert!(engine.tool("dance", &null, 47_000_000).is_err());
    engine.observe(
        "voice/heard",
        48_000_000,
        heard("I'm against that.").as_bytes(),
        None,
    );
    assert!(engine.tool("dance", &null, 49_000_000).is_err());
    engine.observe(
        "voice/heard",
        50_000_000,
        heard("Keep dancing!").as_bytes(),
        None,
    );
    assert!(engine.tool("dance", &null, 51_000_000).is_ok());
    // What counts began after the last run began (the reviewer, 01:56):
    // the ask's own words, finished after its call, unlock nothing.
    let piece = |text: &str, finished: bool| {
        serde_json::json!({"text": text, "finished": finished}).to_string()
    };
    const S: u64 = 1_000_000;
    let hear = |engine: &mut Engine, at_us: u64, text: &str, finished: bool| {
        engine.observe("voice/heard", at_us, piece(text, finished).as_bytes(), None);
    };
    // After the while: "Lamp, dance", the call, " for me." 300 ms on, and a
    // call 15 s on with nothing new heard: refused.
    hear(&mut engine, 100 * S, "Lamp, dance", false);
    assert!(engine.tool("dance", &null, 100 * S + 100_000).is_ok());
    hear(&mut engine, 100 * S + 400_000, " for me.", true);
    assert!(engine.tool("dance", &null, 115 * S + 100_000).is_err());
    // "Lamp, show me a dance", never finished, the call, then "¿Qué?" 15 s
    // later, joined to it: refused.
    hear(&mut engine, 200 * S, "Lamp, show me a", false);
    hear(&mut engine, 200 * S + 300_000, " dance", false);
    assert!(engine.tool("dance", &null, 200 * S + 500_000).is_ok());
    hear(&mut engine, 215 * S, " ¿Qué?", true);
    assert!(engine.tool("dance", &null, 216 * S).is_err());
    // A fresh "dance again" after the run: it runs.
    hear(&mut engine, 220 * S, "Dance again", false);
    hear(&mut engine, 220 * S + 300_000, "!", true);
    assert!(engine.tool("dance", &null, 221 * S).is_ok());
}

#[test]
fn within_its_while_a_tool_runs_again_only_when_what_was_heard_asks_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(dir.path(), "jig", AGAIN)).unwrap();
    let mut engine = Engine::new(vec![skill], false);
    assert_eq!(engine.topics(), ["voice/heard"]);
    const S: u64 = 1_000_000;
    let call = |engine: &mut Engine, at_us: u64| {
        engine
            .tool("jig", &serde_json::Value::Null, at_us)
            .map(|run| run.calls)
    };
    let hear = |engine: &mut Engine, at_us: u64, text: &str, finished: bool| {
        let speech = serde_json::json!({"text": text, "finished": finished});
        assert!(
            engine
                .observe("voice/heard", at_us, speech.to_string().as_bytes(), None)
                .is_empty()
        );
    };
    // Heard before the first run: it counts for none after it.
    hear(&mut engine, S, "dance", true);
    assert_eq!(
        call(&mut engine, 2 * S).unwrap(),
        [Call::Gesture("acknowledge".into())]
    );
    // Nothing heard since: refused, with the model's words.
    assert_eq!(call(&mut engine, 3 * S).unwrap_err(), "You just danced.");
    // A noise heard as a question: refused.
    hear(&mut engine, 20 * S, "¿Qué?", true);
    assert_eq!(call(&mut engine, 30 * S).unwrap_err(), "You just danced.");
    // Words still coming count, in any case.
    hear(&mut engine, 31 * S, "DANCE AGA", false);
    assert!(call(&mut engine, 32 * S).is_ok());
    // That ran: the while begins again from it, and what was heard before
    // it no longer counts, nor does its end, heard after it: it began
    // before the run.
    assert!(call(&mut engine, 33 * S).is_err());
    hear(&mut engine, 34 * S, "IN!", true);
    assert!(call(&mut engine, 35 * S).is_err());
    hear(&mut engine, 40 * S, "One more!", true);
    assert!(call(&mut engine, 41 * S).is_ok());
    // The newest heard is what counts: "again", then a noise.
    hear(&mut engine, 42 * S, "again", true);
    hear(&mut engine, 43 * S, "hm", false);
    assert!(call(&mut engine, 44 * S).is_err());
    // After the while, anything: 45 s from when the last run began.
    assert!(call(&mut engine, 86 * S - 1).is_err());
    assert!(call(&mut engine, 86 * S).is_ok());
    // After the while, a run. Then a request heard in pieces, joined as
    // the voice joins them: "Lamp, do it again," and then " please.", the
    // last piece finishing it.
    assert!(call(&mut engine, 200 * S).is_ok());
    hear(&mut engine, 201 * S, "Lamp, do it again,", false);
    hear(&mut engine, 201 * S + 300_000, " please.", true);
    assert!(call(&mut engine, 202 * S).is_ok());
    // "one" and then " more": the phrase across two pieces.
    hear(&mut engine, 203 * S, "Can I have one", false);
    hear(&mut engine, 203 * S + 400_000, " more?", true);
    assert!(call(&mut engine, 204 * S).is_ok());
    // A piece after a finished one begins another: "again" said, then a
    // noise, is the noise.
    hear(&mut engine, 205 * S, "again", true);
    hear(&mut engine, 206 * S, "¿Qué?", true);
    assert!(call(&mut engine, 207 * S).is_err());
    // A piece left unfinished for more than 20 s is not joined to the next.
    hear(&mut engine, 208 * S, "Do it again", false);
    assert!(call(&mut engine, 210 * S).is_ok());
    hear(&mut engine, 211 * S, "one", false);
    hear(&mut engine, 232 * S, " more", true);
    assert!(call(&mut engine, 233 * S).is_err());
    // Whole words: "dance" is not in "guidance", nor "again" in "against".
    hear(&mut engine, 234 * S, "Can you give me some guidance?", true);
    assert!(call(&mut engine, 235 * S).is_err());
    hear(&mut engine, 236 * S, "I'm against that.", true);
    assert!(call(&mut engine, 237 * S).is_err());
    hear(&mut engine, 238 * S, "Dance, again!", true);
    assert!(call(&mut engine, 239 * S).is_ok());
    // A tool without [again] does not listen to what was heard.
    let plain = load(&skill_with(&dir.path().join("plain"), "jig", NO_AGAIN)).unwrap();
    let mut engine = Engine::new(vec![plain], false);
    assert!(engine.topics().is_empty());
    assert!(call(&mut engine, 0).is_ok());
    assert!(call(&mut engine, 1).is_ok());
}

/// `[again]` in the program, with a while short enough to wait out.
const AGAIN_SHORT: &str = r#"
tool = "jig"
still = "I'm still dancing."
[again]
within = "6s"
if_heard = ["dance", "again", "one more"]
told = "You just danced."
[[do]]
body = { gesture = "acknowledge" }
"#;

#[test]
fn the_program_dances_again_on_dance_again_but_not_on_a_noise() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    skill_with(&root.join("skills"), "jig", AGAIN_SHORT);
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mood = UnixDatagram::bind(root.join("mood.sock")).unwrap();
    let (moved, gestures) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 512];
        while let Ok(length) = mood.recv(&mut buffer) {
            let _ = moved.send(String::from_utf8_lossy(&buffer[..length]).into_owned());
        }
    });
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--mood-socket".as_ref(),
                root.join("mood.sock").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
            ])
            .args(clock.args())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    while !tools.join("tools.json").exists()
        || bus.subscribers(Speech::TOPICS[0]).unwrap().is_empty()
    {
        assert!(Instant::now() < deadline, "not loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut hear = |text: &str, finished: bool| {
        let asked = heard
            .publish_json(1, &serde_json::json!({"text": text, "finished": finished}))
            .unwrap();
        assert_eq!(asked.delivered, 1, "the words reached lamp-skills");
    };
    let call = || {
        let stream = std::os::unix::net::UnixStream::connect(tools.join("call.sock")).unwrap();
        writeln!(&stream, r#"{{"op":"call","name":"jig","args":{{}}}}"#).unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    };
    let gesture = || gestures.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut done = || {
        loop {
            assert!(Instant::now() < deadline, "the run never ended");
            if let Some(message) = events.recv(Duration::from_millis(100)).unwrap()
                && message.parse::<SkillEvent>().unwrap().stage == SkillStage::Done
            {
                break;
            }
        }
    };
    // A run is done once its clip has played, from when it was sent.
    let clip = Duration::from_micros(clip_us("acknowledge").unwrap());
    let played = clip + Duration::from_micros(CLIP_GAP_US);
    // The dance.
    let answer = call();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(gesture(), r#"{"gesture":"acknowledge"}"#);
    clock.skip(played);
    done();
    // A noise heard as "¿Qué?", and the model calls again: refused with the
    // model's words, and nothing moves.
    hear("¿Qué?", true);
    let answer = call();
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["error"], "You just danced.");
    assert!(gestures.recv_timeout(Duration::from_millis(300)).is_err());
    // "Dance again!", still coming: it dances.
    hear("Dance again!", false);
    let again = clock.now();
    let answer = call();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(gesture(), r#"{"gesture":"acknowledge"}"#);
    let sent = clock.now();
    // "One more!" 1 s into it, while it plays: refused with the model's
    // words, nothing more moves, and it is no run.
    assert!(clip > Duration::from_millis(1_500), "{clip:?}");
    clock.skip_to(again + Duration::from_secs(1));
    hear("One more!", true);
    let answer = call();
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["error"], "I'm still dancing.");
    clock.skip_to(sent + played);
    done();
    assert!(gestures.recv_timeout(Duration::from_millis(300)).is_err());
    // A noise after it: the while is still the dance's, from `again`, not
    // from the call refused 1 s later.
    hear("¿Qué?", true);
    // After the while, with only the noise heard since: it dances.
    clock.skip_to(again + Duration::from_millis(6_300));
    let answer = call();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(gesture(), r#"{"gesture":"acknowledge"}"#);
}

/// A dim held while someone is in view, given back when they go (#1021).
const DIM_WHILE: &str = r#"
[trigger]
topic = "humans/faces/tracked"
rearm = "leaves"
[ask]
policy = "nudge"
[[do]]
light = { dim = 1, until = "ends" }
"#;

#[test]
fn a_dim_until_it_ends_is_held_and_given_back_when_the_trigger_ends() {
    let seen = the_program_then(DIM_WHILE, true, &[], 3, 1, 4, Some(None));
    let done = &seen.events[3];
    assert_eq!(done.stage, SkillStage::Done, "{:?}", seen.events);
    assert!(
        done.why.contains("held until its trigger ended")
            && done.why.contains("light given back to on blue at 3"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 2, "{:?}", seen.lights);
    assert!(seen.lights[0].contains("light_dimmer"), "{:?}", seen.lights);
    assert!(
        seen.lights[1].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
}

/// With the ring asked (#1132), a dim held until its trigger ends is asked
/// of the ring, kept while it holds, and given back the same way.
#[test]
fn a_dim_until_it_ends_asked_of_the_ring_is_given_back_when_the_trigger_ends() {
    let seen = the_program_timed(
        DIM_WHILE,
        true,
        &[],
        3,
        1,
        4,
        (Ring::Asked, After::Leaves(None)),
        false,
    );
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = &seen.events[3].why;
    assert!(done.contains("held until its trigger ended"), "{done}");
    assert!(seen.requests.len() >= 2, "{:?}", seen.requests);
    let (asked, back) = (&seen.requests[0], seen.requests.last().unwrap());
    assert_eq!(asked.light, Light::new(true, "blue", 2).unwrap());
    assert!(
        !back.claim.holds_at("boot-test", lamp_ipc::monotonic_us()),
        "{back:?}"
    );
}

/// The light going out while someone is in view (#1677's step, on a trigger
/// a test can hold), given back when they go.
const OUT_WHILE: &str = r#"
[trigger]
topic = "humans/faces/tracked"
rearm = "leaves"
[ask]
policy = "light"
[[do]]
light = { out = true, over = "30s", until = "ends" }
"#;

/// #1677: the light going out is asked of the ring as the light shown, off,
/// with its fade, renewed with it while it holds, and given back when the
/// trigger ends; the person's light is never touched.
#[test]
fn the_light_going_out_is_asked_of_the_ring_with_its_fade_and_given_back_when_the_trigger_ends() {
    let seen = the_program_timed(
        OUT_WHILE,
        true,
        &[],
        3,
        1,
        4,
        (Ring::Asked, After::Leaves(None)),
        false,
    );
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = &seen.events[3].why;
    assert!(
        done.contains("light out: asked of the ring, faded into over 30000 ms")
            && done.contains("held until its trigger ended")
            && done.contains("light given back"),
        "{done}"
    );
    assert!(seen.requests.len() >= 2, "{:?}", seen.requests);
    let (asked, back) = (&seen.requests[0], seen.requests.last().unwrap());
    assert_eq!(asked.light, Light::new(false, "blue", 3).unwrap());
    assert_eq!((asked.fade_ms, asked.pattern), (Some(30_000), None));
    assert!(asked.check().is_ok(), "{asked:?}");
    assert_eq!(back.light, asked.light);
    assert!(
        !back.claim.holds_at("boot-test", lamp_ipc::monotonic_us()),
        "{back:?}"
    );
}

/// #1677: without the ring's switch the light is left alone, never turned
/// off as the person's own, and the run says why.
#[test]
fn without_the_ring_the_light_is_never_put_out() {
    let seen = the_program_then(OUT_WHILE, true, &[], 3, 1, 4, Some(None));
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = seen
        .events
        .iter()
        .find(|event| event.stage == SkillStage::Done)
        .expect("done");
    assert!(
        done.why.contains(
            "light out: left alone, since only the ring puts it out (LAMP_LIGHT_REQUESTS=on)"
        ),
        "{}",
        done.why
    );
    assert!(!done.why.contains("held until"), "{}", done.why);
}

/// #1677: `out` is its own light step: only with `over` (1 to 60 s) and
/// `until`; `over` only with it; it is named as a test names it.
#[test]
fn the_light_going_out_is_loaded_with_its_fade_and_refused_with_anything_else() {
    let dir = tempfile::tempdir().unwrap();
    let with = |name: &str, light: &str| {
        skill_with(
            dir.path(),
            name,
            &OUT_WHILE.replace(
                r#"light = { out = true, over = "30s", until = "ends" }"#,
                &format!("light = {light}"),
            ),
        )
    };
    let skill = load(&with(
        "out",
        r#"{ out = true, over = "30s", until = "ends" }"#,
    ))
    .unwrap();
    let out = Call::Out {
        over_ms: Some(30_000),
        until_ends: true,
    };
    assert!(out.held_until_ends());
    assert_eq!(
        out.named(),
        (
            "light",
            serde_json::json!({"out": true, "over_ms": 30000, "until": "ends"})
        )
    );
    let quick = Call::Out {
        over_ms: None,
        until_ends: false,
    };
    assert!(!quick.held_until_ends());
    assert_eq!(quick.named().1, serde_json::json!({"out": true}));
    assert_eq!(skill.triggers.len(), 1);
    load(&with("quick", "{ out = true }")).unwrap();
    load(&with("second", r#"{ out = true, over = "1s" }"#)).unwrap();
    load(&with("minute", r#"{ out = true, over = "60s" }"#)).unwrap();
    for (name, light, why) in [
        (
            "short",
            r#"{ out = true, over = "999ms" }"#,
            "from 1 s to 60 s",
        ),
        (
            "long",
            r#"{ out = true, over = "61s" }"#,
            "from 1 s to 60 s",
        ),
        (
            "coloured",
            r#"{ out = true, colour = "warm" }"#,
            "out takes no colour",
        ),
        ("dimmed", "{ out = true, dim = 1 }", "out takes no colour"),
        (
            "levelled",
            "{ out = true, level = 2 }",
            "out takes no colour",
        ),
        (
            "lasting",
            r#"{ out = true, for = "4s" }"#,
            "out takes no colour",
        ),
        ("false", "{ out = false }", "out is true or left out"),
        (
            "slow-dim",
            r#"{ dim = 1, over = "30s" }"#,
            "over goes with out = true",
        ),
        (
            "slow-colour",
            r#"{ colour = "warm", over = "30s" }"#,
            "over goes with out = true",
        ),
    ] {
        let refused = load(&with(name, light)).unwrap_err();
        assert!(refused.contains(why), "{name}: {refused}");
    }
}

/// lamp-9adf, 11 Nov 17:0x: "blink the light green twice when I arrive" was
/// made as an `out` step with a colour and a pattern, refused on every
/// repair. The making model's brief (`make_skill_local::BLINK`) now says a
/// blink or a flash is one colour step with a soft pulse: that step loads,
/// and a blink pattern or an `out` with a colour is still refused.
#[test]
fn a_blink_asked_of_a_made_skill_is_a_pulse_and_never_an_out_with_a_colour() {
    let dir = tempfile::tempdir().unwrap();
    let with = |name: &str, light: &str| {
        skill_with(
            dir.path(),
            name,
            &OUT_WHILE.replace(
                r#"light = { out = true, over = "30s", until = "ends" }"#,
                &format!("light = {light}"),
            ),
        )
    };
    load(&with(
        "pulse",
        r#"{ colour = "green", level = 3, for = "5s", pattern = { kind = "pulse" } }"#,
    ))
    .unwrap();
    for (name, light, why) in [
        (
            "out-green",
            r#"{ out = true, colour = "green", pattern = { kind = "pulse" } }"#,
            "out takes no colour",
        ),
        (
            "blink",
            r#"{ colour = "green", level = 3, for = "5s", pattern = { kind = "blink" } }"#,
            "no blink, flash or rainbow",
        ),
        (
            "faint",
            r#"{ colour = "green", level = 1, for = "5s", pattern = { kind = "pulse" } }"#,
            "a pulse is seen at level 2 and up",
        ),
    ] {
        let refused = load(&with(name, light)).unwrap_err();
        assert!(refused.contains(why), "{name}: {refused}");
    }
}

#[test]
fn a_light_someone_changed_while_it_was_held_is_left_as_it_is() {
    let theirs = Light::new(true, "red", 5).unwrap();
    let seen = the_program_then(DIM_WHILE, true, &[], 3, 1, 4, Some(Some(theirs)));
    let done = &seen.events[3];
    assert!(
        done.why
            .contains("changed meanwhile or not known, so left as it is"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 1, "{:?}", seen.lights);
}

/// A dim held while someone is in view, its skill's folder removed while
/// they are still there: the reload gives the light back and the run is
/// done (#1066's P3).
#[test]
fn a_dim_held_until_it_ends_is_given_back_when_its_skill_is_removed() {
    let seen = the_program_timed(
        DIM_WHILE,
        true,
        &[],
        3,
        1,
        4,
        (Ring::Off, After::Removed),
        false,
    );
    let done = &seen.events[3];
    assert_eq!(done.stage, SkillStage::Done, "{:?}", seen.events);
    assert!(
        done.why.contains("held until its trigger ended")
            && done.why.contains("light given back to on blue at 3"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 2, "{:?}", seen.lights);
    assert!(seen.lights[0].contains("light_dimmer"), "{:?}", seen.lights);
    assert!(
        seen.lights[1].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
}

/// #1681: a pale breath held while someone is in view (Not feeling well's
/// light, on a trigger a test can hold), given back when they go.
const BREATH_WHILE: &str = r#"
[trigger]
topic = "humans/faces/tracked"
rearm = "leaves"
[ask]
policy = "nudge"
[[do]]
light = { colour = "white", level = 2, pattern = { kind = "breathe", period = "10s", low = 1 }, until = "ends" }
"#;

/// #1681: the pale breath is asked of the ring with its pattern, renewed
/// while the trigger holds, and given back when it ends; the person's light
/// is never touched.
#[test]
fn a_breath_until_it_ends_is_asked_of_the_ring_and_given_back_when_the_trigger_ends() {
    let seen = the_program_timed(
        BREATH_WHILE,
        true,
        &[],
        3,
        1,
        4,
        (Ring::Asked, After::Leaves(None)),
        false,
    );
    assert!(seen.lights.is_empty(), "{:?}", seen.lights);
    let done = &seen.events[3].why;
    assert!(
        done.contains(
            "light white: asked of the ring at level 2, breathing every 10000 ms down to 1"
        ) && done.contains("held until its trigger ended")
            && done.contains("light given back"),
        "{done}"
    );
    assert!(seen.requests.len() >= 2, "{:?}", seen.requests);
    let (asked, back) = (&seen.requests[0], seen.requests.last().unwrap());
    assert_eq!(asked.light, Light::new(true, "white", 2).unwrap());
    assert_eq!(
        asked.pattern,
        Some(LightPattern {
            kind: PatternKind::Breathe,
            period_ms: 10_000,
            low: 1,
        })
    );
    assert!(asked.check().is_ok(), "{asked:?}");
    assert_eq!(back.light, asked.light);
    assert!(
        !back.claim.holds_at("boot-test", lamp_ipc::monotonic_us()),
        "{back:?}"
    );
}

/// #1681: without the ring the breath is the actions part's steady pale
/// light, held until the trigger ends and then given back.
#[test]
fn a_breath_until_it_ends_without_the_ring_is_held_steady_and_given_back() {
    let seen = the_program_then(BREATH_WHILE, true, &[], 3, 1, 4, Some(None));
    let done = &seen.events[3];
    assert_eq!(done.stage, SkillStage::Done, "{:?}", seen.events);
    assert!(
        done.why.contains("steady: its pattern needs the ring's")
            && done.why.contains("held until its trigger ended")
            && done.why.contains("light given back to on blue at 3"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 4, "{:?}", seen.lights);
    assert!(seen.lights[0].contains("\"white\""), "{:?}", seen.lights);
    assert!(seen.lights[1].contains("light_dimmer"), "{:?}", seen.lights);
    assert!(seen.lights[2].contains("\"blue\""), "{:?}", seen.lights);
    assert!(
        seen.lights[3].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
}

/// #1681: a light the person changed while the breath was held is theirs.
#[test]
fn a_light_changed_while_a_breath_was_held_is_left_as_it_is() {
    let theirs = Light::new(true, "red", 5).unwrap();
    let seen = the_program_then(BREATH_WHILE, true, &[], 3, 1, 4, Some(Some(theirs)));
    let done = &seen.events[3];
    assert!(
        done.why
            .contains("changed meanwhile or not known, so left as it is"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 2, "{:?}", seen.lights);
}

/// #1681: the breath held, its skill's folder removed while the trigger
/// still holds: the reload gives the light back and the run is done.
#[test]
fn a_breath_held_until_it_ends_is_given_back_when_its_skill_is_removed() {
    let seen = the_program_timed(
        BREATH_WHILE,
        true,
        &[],
        3,
        1,
        4,
        (Ring::Off, After::Removed),
        false,
    );
    let done = &seen.events[3];
    assert_eq!(done.stage, SkillStage::Done, "{:?}", seen.events);
    assert!(
        done.why.contains("held until its trigger ended")
            && done.why.contains("light given back to on blue at 3"),
        "{}",
        done.why
    );
    assert_eq!(seen.lights.len(), 4, "{:?}", seen.lights);
    assert!(seen.lights[2].contains("\"blue\""), "{:?}", seen.lights);
    assert!(
        seen.lights[3].contains("light_brighter"),
        "{:?}",
        seen.lights
    );
}

/// #1681: a colour takes `until = "ends"`, held and named so; never with a
/// `for` of its own or `keep`.
#[test]
fn a_colour_until_it_ends_is_loaded_and_refused_with_a_for_or_keep() {
    let dir = tempfile::tempdir().unwrap();
    let line = r#"light = { colour = "white", level = 2, pattern = { kind = "breathe", period = "10s", low = 1 }, until = "ends" }"#;
    let with = |name: &str, light: &str| {
        skill_with(
            dir.path(),
            name,
            &BREATH_WHILE.replace(line, &format!("light = {light}")),
        )
    };
    let skill = load(&with(
        "breath",
        r#"{ colour = "white", level = 2, pattern = { kind = "breathe", period = "10s", low = 1 }, until = "ends" }"#,
    ))
    .unwrap();
    assert_eq!(skill.triggers.len(), 1);
    let held = Call::Light {
        colour: "white".into(),
        level: Some(2),
        lasting: None,
        pattern: None,
        keep: false,
        until_ends: true,
        no_brighter: false,
    };
    assert!(held.held_until_ends());
    assert_eq!(
        held.named(),
        (
            "light",
            serde_json::json!({"colour": "white", "level": 2, "until": "ends"})
        )
    );
    load(&with("steady", r#"{ colour = "white", until = "ends" }"#)).unwrap();
    for (name, light) in [
        (
            "lasting",
            r#"{ colour = "white", for = "4s", until = "ends" }"#,
        ),
        (
            "kept",
            r#"{ colour = "white", keep = true, until = "ends" }"#,
        ),
    ] {
        let refused = load(&with(name, light)).unwrap_err();
        assert!(
            refused.contains("with a colour takes no for and no keep"),
            "{name}: {refused}"
        );
    }
}

/// Stuffy air's trigger and quiet hours, as #1021 asks, with no condition.
const STUFFY: &str = r#"
[trigger]
topic = "air/state"
field = "co2_ppm"
above = 1200
for = "10m"
gap = "1m"
rearm = { below = 1000, for = "10m" }
[quiet]
from = "22:00"
to = "08:00"
[ask]
policy = "nudge"
[[do]]
body = { gesture = "sleepy" }
light = { dim = 1, until = "ends" }
"#;

/// CO2 each minute from `from` up to `to` minutes, as (minute, ppm).
fn co2(from: u64, to: u64, ppm: u32) -> Vec<(u64, u32)> {
    (from..to).map(|minute| (minute, ppm)).collect()
}

/// The minute of each run of `skill` and its calls, the engine told it is
/// `clock` (minutes since local midnight) at the first message, if given.
fn stuffy_runs(skill: &Path, air: &[(u64, u32)], clock: Option<u64>) -> Vec<(u64, Vec<Call>)> {
    let mut engine = Engine::new(vec![load(skill).unwrap()], true);
    if let Some(clock) = clock {
        engine.clock(0, 0, clock * 60_000);
    }
    let mut runs = Vec::new();
    for (minute, ppm) in air {
        let payload = format!(r#"{{"co2_ppm":{ppm}}}"#);
        for run in engine.observe("air/state", minute * 60_000_000, payload.as_bytes(), None) {
            runs.push((*minute, run.calls));
        }
    }
    runs
}

#[test]
fn a_rearm_line_waits_for_the_field_to_stay_past_it_for_a_while() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stuffy", STUFFY);
    let droop = vec![
        Call::Gesture("sleepy".into()),
        Call::Dim {
            steps: 1,
            until_ends: true,
        },
    ];
    // A spell, 9 minutes under 1,000, a spell: once, as the line was not
    // held for 10 minutes. The end of the spell that ran gives back what it
    // held; the spell that did not has nothing to give back.
    let mut air = co2(0, 30, 1300);
    air.extend(co2(30, 39, 900));
    air.extend(co2(39, 70, 1300));
    air.extend(co2(70, 80, 900));
    let runs = stuffy_runs(&skill, &air, Some(600));
    assert_eq!(runs, [(10, droop.clone()), (30, vec![Call::Ends])]);
    // Ten minutes under 1,000: the next spell has its own.
    let mut air = co2(0, 30, 1300);
    air.extend(co2(30, 41, 900));
    air.extend(co2(41, 70, 1300));
    air.extend(co2(70, 72, 900));
    let runs = stuffy_runs(&skill, &air, Some(600));
    let minutes: Vec<u64> = runs.iter().map(|run| run.0).collect();
    assert_eq!(minutes, [10, 30, 51, 70], "{runs:?}");
    assert_eq!(runs[2].1, droop);
}

#[test]
fn quiet_hours_keep_a_skill_still_and_so_does_a_time_of_day_not_known() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stuffy", STUFFY);
    let air = co2(0, 30, 1300);
    // From 21:55, the tenth minute is 22:05: nothing, and nothing to end.
    let mut ending = air.clone();
    ending.extend(co2(30, 35, 800));
    assert!(stuffy_runs(&skill, &ending, Some(21 * 60 + 55)).is_empty());
    // From 07:55, 08:05 is past the night.
    assert_eq!(stuffy_runs(&skill, &air, Some(7 * 60 + 55)).len(), 1);
    // Past midnight, from 01:00: nothing.
    assert!(stuffy_runs(&skill, &air, Some(60)).is_empty());
    // Stuffy from 23:00 to 10:00: the chance that came at 23:10 is kept
    // through the night, and the lamp droops once, at 08:00.
    let mut night = co2(0, 660, 1300);
    night.extend(co2(660, 670, 800));
    let runs = stuffy_runs(&skill, &night, Some(23 * 60));
    let minutes: Vec<u64> = runs.iter().map(|run| run.0).collect();
    assert_eq!(minutes, [9 * 60, 660], "{runs:?}");
    assert_eq!(runs[1].1, [Call::Ends]);
    // An `appears` chance in the quiet hours is spent, not kept until 08:00.
    let appears = skill_with(
        dir.path(),
        "appears",
        "[trigger]\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\n\
         when = \"appears\"\n[quiet]\nfrom = \"22:00\"\nto = \"08:00\"\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nbody = { gesture = \"sleepy\" }\n",
    );
    assert!(stuffy_runs(&appears, &co2(0, 660, 1300), Some(23 * 60)).is_empty());
    // The time of day not known: never.
    assert!(stuffy_runs(&skill, &air, None).is_empty());
    // A skill without quiet hours needs no clock.
    let always = skill_with(
        dir.path(),
        "always",
        &STUFFY.replace("[quiet]\nfrom = \"22:00\"\nto = \"08:00\"\n", ""),
    );
    assert_eq!(stuffy_runs(&always, &air, None).len(), 1);
}

#[test]
fn the_loader_refuses_a_rearm_line_quiet_hours_or_an_end_it_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    let triggered = STUFFY.split("[[do]]").next().unwrap();
    for (from, to, why) in [
        (
            "rearm = { below = 1000, for = \"10m\" }",
            "rearm = { below = 1000, above = 1300 }",
            "one line",
        ),
        (
            "rearm = { below = 1000, for = \"10m\" }",
            "rearm = \"never\"",
            "\"leaves\", \"ends\" or",
        ),
        ("from = \"22:00\"", "from = \"10pm\"", "not a time of day"),
        ("to = \"08:00\"", "to = \"24:00\"", "not a time of day"),
        ("to = \"08:00\"", "to = \"22:00\"", "different times"),
        (triggered, "tool = \"droop\"\n", "the end of a trigger"),
        // A trigger and a tool: the tool's run would never be told its end.
        (
            triggered,
            &format!("tool = \"droop\"\n{triggered}"),
            "in a skill with one and no tool",
        ),
    ] {
        assert!(STUFFY.contains(from), "{from}");
        let skill = skill_with(
            &dir.path().join(why.replace([' ', '"', ','], "_")),
            "stuffy",
            &STUFFY.replace(from, to),
        );
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    // A rearm line needs a trigger with a field.
    let skill = skill_with(
        &dir.path().join("faces"),
        "faces",
        &DIM_WHILE.replace("rearm = \"leaves\"", "rearm = { below = 1 }"),
    );
    assert!(load(&skill).unwrap_err().contains("one line"));
}

const MINUTE: u64 = 60_000_000;

#[test]
fn a_held_run_ends_when_its_trigger_value_expires_or_its_topic_goes_silent() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stuffy", STUFFY);
    let high = br#"{"co2_ppm":1300}"#;
    for (expires_ms, ends_after) in [(Some(120_000), 2), (None, 15)] {
        let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
        engine.clock(0, 0, 600 * 60_000);
        let mut ran = 0;
        for minute in 0..30 {
            ran += engine
                .observe("air/state", minute * MINUTE, high, expires_ms)
                .len();
        }
        assert_eq!(ran, 1);
        // The last reading at minute 29: still held a minute before its end.
        assert!(engine.tick((29 + ends_after - 1) * MINUTE).is_empty());
        let ended = engine.tick((29 + ends_after) * MINUTE);
        assert_eq!(ended.len(), 1, "{expires_ms:?}");
        assert_eq!(ended[0].calls, [Call::Ends]);
        // Once.
        assert!(engine.tick((29 + ends_after + 5) * MINUTE).is_empty());
    }
}

/// A reload ends a held run whose skill is gone, whose trigger is gone or
/// moved to another topic, or that no longer holds until its trigger ends,
/// once; a skill reloaded with the same trigger keeps its hold (#1066's P3).
#[test]
fn a_reload_ends_a_held_run_whose_skill_or_trigger_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stuffy", STUFFY);
    let high = br#"{"co2_ppm":1300}"#;
    let held = || {
        let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
        engine.clock(0, 0, 600 * 60_000);
        let ran: usize = (0..30)
            .map(|minute| {
                engine
                    .observe("air/state", minute * MINUTE, high, None)
                    .len()
            })
            .sum();
        assert_eq!(ran, 1);
        engine
    };
    // The same skill again, and one edited with the same trigger: kept.
    let mut engine = held();
    assert!(engine.replace(vec![load(&skill).unwrap()]).is_empty());
    let louder = skill_with(
        &dir.path().join("louder"),
        "stuffy",
        &STUFFY.replace("dim = 1,", "dim = 2,"),
    );
    assert!(engine.replace(vec![load(&louder).unwrap()]).is_empty());
    // Its own end still comes.
    assert_eq!(engine.tick(44 * MINUTE)[0].calls, [Call::Ends]);
    let elsewhere = skill_with(
        &dir.path().join("elsewhere"),
        "stuffy",
        &STUFFY.replace("air/state", "air/indoor"),
    );
    let no_end = skill_with(
        &dir.path().join("no-end"),
        "stuffy",
        &STUFFY.replace(", until = \"ends\"", ""),
    );
    for after in [
        vec![],
        vec![load(&elsewhere).unwrap()],
        vec![load(&no_end).unwrap()],
    ] {
        let mut engine = held();
        let ended = engine.replace(after);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].skill, "stuffy");
        assert_eq!(ended[0].calls, [Call::Ends]);
        // Once: no second end from the reload or from the time after it.
        assert!(engine.replace(vec![]).is_empty());
        assert!(engine.tick(60 * MINUTE).is_empty());
    }
}

/// Task news (#1021) with `LAMP_SKILLS_ASK` not set, as the program answers
/// with neither the skip nor the Policy's gate (#958): each done is asked
/// about on its own, and nothing is done.
#[test]
fn task_news_the_policy_declines_does_nothing_and_asks_once_a_task() {
    let skill = load(&skills_root().join("task-news")).unwrap();
    let mut engine = Engine::new(vec![skill], false);
    let case = skills_root().join("task-news/tests/two-done-in-a-row");
    let mut runs = Vec::new();
    for message in read_recordings(&case).unwrap() {
        runs.extend(engine.observe(
            &message.header.topic,
            message.header.at_us,
            &message.payload,
            message.header.expires_ms,
        ));
    }
    // Tasks 4, 5, 6 and 8: four asks, four refusals, no call.
    assert_eq!(runs.len(), 4);
    for run in &runs {
        assert!(run.calls.is_empty());
        assert!(run.queue);
        assert_eq!(
            stages(&run.events),
            [
                SkillStage::Triggered,
                SkillStage::Asked,
                SkillStage::Answered
            ]
        );
        assert_eq!(run.events[1].why, "policy news");
        assert_eq!(run.events[2].allowed, Some(false));
        run.events.iter().for_each(|event| event.check().unwrap());
    }
    assert!(
        runs[0].events[0]
            .why
            .contains("task 4 of settled on tasks/status"),
        "{}",
        runs[0].events[0].why
    );
}

/// A list's items, each on its own, and steps by the trigger that fired.
const BY_ITEM: &str = r#"
[[trigger]]
name = "done"
topic = "tasks/status"
each = "tasks"
key = "task"
field = "state"
equals = "idle"
when = "appears"
[[trigger]]
name = "failed"
topic = "tasks/status"
each = "tasks"
key = "task"
field = "state"
equals = "failed"
when = "appears"
[ask]
policy = "news"
[[do]]
body = { gesture = "nod" }
[[do]]
on = "done"
say = { from = "tasks" }
[[do]]
on = "failed"
light = { dim = 1 }
say = "It failed."
"#;

/// A `tasks/status` with these tasks and states.
fn tasks(list: &[(u64, &str)]) -> String {
    let tasks: Vec<String> = list
        .iter()
        .map(|(task, state)| format!(r#"{{"task":{task},"engine":"claude","state":"{state}"}}"#))
        .collect();
    format!(r#"{{"tasks":[{}]}}"#, tasks.join(","))
}

#[test]
fn each_item_of_a_list_on_its_own_and_steps_by_the_trigger_that_fired() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "news", BY_ITEM);
    let (a, b, c, d, e) = (
        tasks(&[(1, "idle"), (2, "working")]),
        tasks(&[(1, "idle"), (2, "working"), (3, "working")]),
        tasks(&[(2, "idle"), (3, "failed")]),
        tasks(&[(2, "idle")]),
        tasks(&[(2, "working"), (3, "idle")]),
    );
    let runs = runs_at(
        &skill,
        &[
            (0, "tasks/status", &a),
            (10, "tasks/status", &b),
            (20, "tasks/status", &c),
            (30, "tasks/status", &d),
            (40, "tasks/status", &e),
            (50, "tasks/status", &d),
        ],
    );
    let nod = Call::Gesture("nod".into());
    // A say from what the voice keeps names the item's task (#1237).
    let done = |task| {
        vec![
            nod.clone(),
            Call::SayFrom(lamp_skills::Source::Tasks, Some(task)),
        ]
    };
    let failed = vec![
        nod.clone(),
        Call::Dim {
            steps: 1,
            until_ends: false,
        },
        Call::Say("It failed.".into()),
    ];
    // Task 1, idle at the start, is not news. At 20 s task 2 is done and
    // task 3 failed: two runs. At 40 s task 3, failed before and absent at
    // 30 s, is idle: done. At 50 s task 2 is idle again after working.
    assert_eq!(
        runs,
        [(20, done(2)), (20, failed), (40, done(3)), (50, done(2))]
    );
}

/// `tasks/status` with these tasks in its `settled` list (#1048).
fn settled(list: &[(u64, &str)]) -> String {
    let settled: Vec<String> = list
        .iter()
        .map(|(task, state)| {
            format!(
                r#"{{"task":{task},"engine":"claude","state":"{state}","settled":true,"at_unix_ms":1}}"#
            )
        })
        .collect();
    format!(r#"{{"tasks":[],"settled":[{}]}}"#, settled.join(","))
}

/// fourth on #1042: every item of #1048's `settled` is first seen already
/// settled, so an item new to the list counts; what is there at the first
/// message since the start, or since a reload, does not.
#[test]
fn each_item_of_a_list_comes_or_turns_and_a_restart_or_reload_is_not_news() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(
        dir.path(),
        "news",
        &BY_ITEM.replace("each = \"tasks\"", "each = \"settled\""),
    ))
    .unwrap();
    let mut engine = Engine::new(vec![skill.clone()], true);
    let mut at = 0;
    let mut send = |engine: &mut Engine, payload: &str| -> Vec<String> {
        at += 1_000_000;
        engine
            .observe("tasks/status", at, payload.as_bytes(), None)
            .into_iter()
            .map(|run| run.events[0].why.clone())
            .collect()
    };
    let none: Vec<String> = Vec::new();
    // The start: tasks 1 and 2 already settled are not news.
    assert_eq!(
        send(&mut engine, &settled(&[(1, "idle"), (2, "failed")])),
        none
    );
    assert_eq!(
        send(&mut engine, &settled(&[(1, "idle"), (2, "failed")])),
        none
    );
    // Task 3 comes in done, once; task 4 as needs_input is neither.
    let three = send(
        &mut engine,
        &settled(&[(1, "idle"), (2, "failed"), (3, "idle"), (4, "needs_input")]),
    );
    assert_eq!(three, ["task 3 of settled on tasks/status came to hold"]);
    assert_eq!(
        send(&mut engine, &settled(&[(3, "idle"), (4, "needs_input")])),
        none
    );
    // Task 4 turns to failed in the list: news.
    assert_eq!(
        send(&mut engine, &settled(&[(3, "idle"), (4, "failed")])).len(),
        1
    );
    // Task 3 leaves and comes back: news again.
    assert_eq!(send(&mut engine, &settled(&[(4, "failed")])), none);
    assert_eq!(
        send(&mut engine, &settled(&[(3, "idle"), (4, "failed")])).len(),
        1
    );
    // A reload: what was there at the reload (3, 4) is not news; the next
    // message is the next change, so task 5 in it is told (the reviewer on
    // #1042: a reload lost the next task's news), and so is 6 after it.
    engine.replace(vec![skill.clone()]);
    assert_eq!(
        send(
            &mut engine,
            &settled(&[(3, "idle"), (4, "failed"), (5, "idle")])
        ),
        ["task 5 of settled on tasks/status came to hold"]
    );
    assert_eq!(
        send(&mut engine, &settled(&[(5, "idle"), (6, "idle")])),
        ["task 6 of settled on tasks/status came to hold"]
    );
    // No list at all is an empty one.
    assert_eq!(send(&mut engine, r#"{"tasks":[]}"#), none);
    assert_eq!(send(&mut engine, &settled(&[(6, "idle")])).len(), 1);
    // A skill new at a reload, its topic kept already: what is there is not
    // news, and the next change is.
    let mut fresh = Engine::new(Vec::new(), true);
    assert_eq!(send(&mut fresh, &settled(&[(7, "idle")])), none);
    fresh.replace(vec![skill]);
    assert_eq!(
        send(&mut fresh, &settled(&[(7, "idle"), (8, "idle")])),
        ["task 8 of settled on tasks/status came to hold"]
    );
}

/// #1237: an item's `from = "tasks"` ask names its task, and a
/// `from = "schedule"` ask never does, since the voice refuses `task` on it.
#[test]
fn an_items_tasks_ask_names_its_task_and_a_schedule_ask_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let says = |from: &str| {
        let skill = load(&skill_with(
            &dir.path().join(from),
            "news",
            &BY_ITEM
                .replace("each = \"tasks\"", "each = \"settled\"")
                .replace(
                    "say = { from = \"tasks\" }",
                    &format!("say = {{ from = \"{from}\" }}"),
                ),
        ))
        .unwrap();
        let mut engine = Engine::new(vec![skill], true);
        engine.observe("tasks/status", 1, settled(&[]).as_bytes(), None);
        engine
            .observe("tasks/status", 2, settled(&[(7, "idle")]).as_bytes(), None)
            .into_iter()
            .flat_map(|run| run.calls)
            .filter(|call| matches!(call, Call::SayFrom(..)))
            .map(|call| call.named())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        says("tasks"),
        [("say", serde_json::json!({ "from": "tasks", "task": 7 }))]
    );
    assert_eq!(
        says("schedule"),
        [("say", serde_json::json!({ "from": "schedule" }))]
    );
}

/// The reviewer on #1042: item runs go in the items' order, by number when
/// the key is one, across the skill's triggers. Task 9 done and task 10
/// failed in one message are 9's run, then 10's; "10" sorted as text came
/// first.
#[test]
fn item_runs_go_by_the_items_number_across_triggers() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(
        dir.path(),
        "news",
        &BY_ITEM.replace("each = \"tasks\"", "each = \"settled\""),
    ))
    .unwrap();
    let froms = |first: &[(u64, &str)], then: &[(u64, &str)]| {
        let mut engine = Engine::new(vec![skill.clone()], true);
        engine.observe("tasks/status", 1, settled(first).as_bytes(), None);
        engine
            .observe("tasks/status", 2, settled(then).as_bytes(), None)
            .into_iter()
            .map(|run| {
                let said = run
                    .calls
                    .iter()
                    .any(|call| matches!(call, Call::Say(note) if note == "It failed."));
                (run.from.unwrap().1.unwrap(), said)
            })
            .collect::<Vec<_>>()
    };
    let nine = |failed: bool| ("9".to_owned(), failed);
    let ten = |failed: bool| ("10".to_owned(), failed);
    // 9 done, 10 failed: the done trigger's and the failed trigger's runs.
    assert_eq!(
        froms(&[], &[(9, "idle"), (10, "failed")]),
        [nine(false), ten(true)]
    );
    // 9 failed, 10 done: by number, not by trigger.
    assert_eq!(
        froms(&[], &[(9, "failed"), (10, "idle")]),
        [nine(true), ten(false)]
    );
    // Both done, from one trigger: 9 before 10, and before 100.
    let both = froms(&[], &[(9, "idle"), (10, "idle"), (100, "idle")]);
    let names: Vec<&str> = both.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["9", "10", "100"]);
}

/// With the Policy asked, an item's run asks as news, and its answer starts
/// it only while that item is still in the list and holds.
#[test]
fn an_items_run_asked_of_the_policy_goes_ahead_only_while_its_item_holds() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(dir.path(), "news", BY_ITEM)).unwrap();
    let mut engine = Engine::new(vec![skill], false).asking_the_policy();
    let status = |engine: &mut Engine, at_us: u64, list: &[(u64, &str)]| {
        engine.observe("tasks/status", at_us, tasks(list).as_bytes(), None)
    };
    assert!(status(&mut engine, 1, &[(1, "working"), (2, "working")]).is_empty());
    let runs = status(&mut engine, 2, &[(1, "idle"), (2, "working")]);
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert!(run.queue);
    assert_eq!(run.from, Some((0, Some("1".into()))));
    assert_eq!(
        run.ask.as_ref().unwrap(),
        &serde_json::json!({ "skill": "news", "act": "news" })
    );
    let done = vec![
        Call::Gesture("nod".into()),
        // Made again from the run's item: it still names task 1 (#1237).
        Call::SayFrom(lamp_skills::Source::Tasks, Some(1)),
    ];
    assert_eq!(engine.still(run, 3), Some(done));
    // Task 1 working again, or gone: nothing is done.
    status(&mut engine, 4, &[(1, "working"), (2, "working")]);
    assert_eq!(engine.still(run, 5), None);
    status(&mut engine, 6, &[(2, "idle")]);
    assert_eq!(engine.still(run, 7), None);
}

#[test]
fn the_loader_refuses_an_item_trigger_or_a_step_it_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    for (index, (from, to, why)) in [
        (
            "equals = \"idle\"\nwhen = \"appears\"",
            "equals = \"idle\"\nwhen = \"present\"",
            "each goes with",
        ),
        (
            "equals = \"idle\"\nwhen = \"appears\"",
            "equals = \"idle\"\nwhen = \"appears\"\ncooldown = \"1m\"",
            "each goes with",
        ),
        ("key = \"task\"\n", "", "each names a list"),
        (
            "name = \"failed\"",
            "name = \"done\"",
            "two triggers have one name",
        ),
        (
            "on = \"failed\"",
            "on = \"later\"",
            "names none of the skill's triggers",
        ),
        (
            "on = \"done\"\n",
            "on = \"done\"\nafter = \"say\"\n",
            "in a skill whose steps name their trigger",
        ),
        (
            "say = \"It failed.\"",
            "say = \"It failed.\"\n[[do]]\non = \"failed\"\nsay = \"Again.\"",
            "one say or sound a skill",
        ),
        (
            "body = { gesture = \"nod\" }",
            "say = \"Hello.\"",
            "one say or sound a skill",
        ),
        // Neither quiet hours nor a held dim on an item's run (the
        // reviewer on #1042, 09:56).
        (
            "[ask]",
            "[quiet]\nfrom = \"22:00\"\nto = \"08:00\"\n[ask]",
            "[quiet] in a skill with an each trigger",
        ),
        (
            "light = { dim = 1 }",
            "light = { dim = 1, until = \"ends\" }",
            "until = \"ends\" in a skill with an each trigger",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(BY_ITEM.contains(from), "{from}");
        let skill = skill_with(
            &dir.path().join(index.to_string()),
            "news",
            &BY_ITEM.replacen(from, to, 1),
        );
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    // One say for each trigger's run, as written.
    load(&skill_with(dir.path(), "news", BY_ITEM)).unwrap();
}

/// The program with an item skill on `tasks/status`'s list `each`, done on
/// `idle`, while the voice takes 600 ms over each say. Each value of
/// `values` is published, then waited after for its ms. Until `wanted` done
/// events: their whys, and each say asked, when.
fn the_program_with_items(
    each: &str,
    values: &[(String, u64)],
    wanted: usize,
) -> (Vec<String>, Vec<(Instant, String)>) {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sk")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let voice = UnixListener::bind(root.join("say.sock")).unwrap();
    let (heard, asked) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in voice.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let _ = heard.send((Instant::now(), line));
            for answer in [r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#] {
                std::thread::sleep(Duration::from_millis(300));
                let _ = (&stream).write_all(format!("{answer}\n").as_bytes());
            }
        }
    });
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    // The tests' stand-in for lamp-voice's cgroup: their calls are the voice's.
    command.env("LAMP_SKILLS_ANY_ASKER", "on");
    command.args([
        "--dir".as_ref(),
        root.join("skills").as_os_str(),
        "--bus-root".as_ref(),
        root.join("bus").as_os_str(),
        "--say-socket".as_ref(),
        root.join("say.sock").as_os_str(),
    ]);
    command.env("LAMP_SKILLS_ASK", "skip");
    let _running = Running(command.spawn().unwrap());
    skill_with(
        &root.join("skills"),
        "news",
        &format!(
            "[trigger]\ntopic = \"tasks/status\"\neach = \"{each}\"\nkey = \"task\"\n\
             field = \"state\"\nequals = \"idle\"\nwhen = \"appears\"\n\
             [ask]\npolicy = \"news\"\n[[do]]\nsay = {{ from = \"tasks\" }}\n"
        ),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while bus.subscribers("tasks/status").unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the skill was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut status = bus
        .publisher_declared(
            lamp_msgs::TaskStatus::TOPIC,
            &lamp_msgs::TaskStatus::declaration(),
            "tasks",
        )
        .unwrap();
    for (list, wait_ms) in values {
        let value: serde_json::Value = serde_json::from_str(list).unwrap();
        status.publish_json(1, &value).unwrap();
        std::thread::sleep(Duration::from_millis(*wait_ms));
    }
    let mut done = Vec::new();
    while done.len() < wanted && Instant::now() < deadline {
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event = message.parse::<SkillEvent>().unwrap();
            if event.stage == SkillStage::Done {
                done.push(event.why);
            }
        }
    }
    (done, asked.try_iter().collect())
}

/// The program with two tasks done in one message while the voice takes
/// 600 ms over each say: both are said, one after the other, neither let go.
#[test]
fn the_program_says_each_items_news_in_turn() {
    let (done, says) = the_program_with_items(
        "tasks",
        &[
            (tasks(&[(1, "working"), (2, "working")]), 100),
            (tasks(&[(1, "idle"), (2, "idle")]), 100),
        ],
        2,
    );
    assert_eq!(done, ["say: spoken", "say: spoken"]);
    assert_eq!(says.len(), 2, "{says:?}");
    assert!(
        says.iter()
            .all(|(_, line)| line.contains("\"from\":\"tasks\""))
    );
    // Each ask names its own task, in the tasks' order (#1237).
    assert!(says[0].1.contains("\"task\":1"), "{says:?}");
    assert!(says[1].1.contains("\"task\":2"), "{says:?}");
    // The second is asked only once the first was spoken.
    assert!(says[1].0 - says[0].0 >= Duration::from_millis(600));
}

/// The reviewer on #1042 (07:25): tasks 4, 5 and 6 settle in one message;
/// 5 leaves `settled` while 4's news is said. When 4's run is done, 5's is
/// let go, said so, and 6's still starts: the queue is not left waiting.
#[test]
fn a_queued_run_whose_item_left_is_let_go_and_the_next_still_starts() {
    let (done, says) = the_program_with_items(
        "settled",
        &[
            (settled(&[]), 100),
            (settled(&[(4, "idle"), (5, "idle"), (6, "idle")]), 200),
            (settled(&[(4, "idle"), (6, "idle")]), 100),
        ],
        3,
    );
    assert_eq!(
        done,
        [
            "say: spoken",
            "not made: its item no longer holds as its turn came",
            "say: spoken"
        ]
    );
    assert_eq!(says.len(), 2, "{says:?}");
    assert!(says[0].1.contains("\"task\":4"), "{says:?}");
    assert!(says[1].1.contains("\"task\":6"), "{says:?}");
    assert!(says[1].0 - says[0].0 >= Duration::from_millis(600));
}

/// How often Stuffy air droops from `unix_ms`, its clock told in `local`
/// (#1384). A droop's end, when the air clears, is not counted.
fn stuffy_droops_in(
    skill: &Path,
    air: &[(u64, u32)],
    local: &lamp_local_time::LocalTime,
    unix_ms: u64,
) -> usize {
    let mut engine = Engine::new(vec![load(skill).unwrap()], true);
    engine.clock_in(local, 0, unix_ms);
    air.iter()
        .map(|(minute, ppm)| {
            let payload = format!(r#"{{"co2_ppm":{ppm}}}"#);
            engine
                .observe("air/state", minute * 60_000_000, payload.as_bytes(), None)
                .iter()
                .filter(|run| run.calls.contains(&Call::Gesture("sleepy".into())))
                .count()
        })
        .sum()
}

/// #1384: a lamp in New York keeps its quiet hours (22:00 to 08:00) at the
/// same clock hours across 1 Nov 2026, when its clocks go back an hour. A
/// fixed offset from the day of setup (-240) starts the skill an hour early
/// all winter; the zone does not.
#[test]
fn quiet_hours_keep_their_clock_hours_across_summer_time_in_the_lamps_zone() {
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(dir.path(), "stuffy", STUFFY);
    // Stuffy for half an hour, then clear: its tenth minute is 25 minutes
    // after the start, and it has cleared before 08:00 from 07:15.
    let mut air = co2(0, 30, 1300);
    air.extend(co2(30, 35, 800));
    let new_york = lamp_local_time::LocalTime::zone("America/New_York").unwrap();
    let setup_day = lamp_local_time::LocalTime::Offset(-240);
    // 31 Oct, 07:15 summer time (11:15 UTC): quiet either way.
    const SUMMER_0715: u64 = 1_793_445_300_000;
    assert_eq!(stuffy_droops_in(&skill, &air, &new_york, SUMMER_0715), 0);
    assert_eq!(stuffy_droops_in(&skill, &air, &setup_day, SUMMER_0715), 0);
    // 2 Nov, 07:15 winter time (12:15 UTC): still quiet in the zone, but
    // 08:15 by the fixed offset, so it would droop an hour early.
    const WINTER_0715: u64 = 1_793_621_700_000;
    assert_eq!(stuffy_droops_in(&skill, &air, &new_york, WINTER_0715), 0);
    assert_eq!(stuffy_droops_in(&skill, &air, &setup_day, WINTER_0715), 1);
    // 2 Nov, 08:15 winter time (13:15 UTC): past the night.
    const WINTER_0815: u64 = 1_793_625_300_000;
    assert_eq!(stuffy_droops_in(&skill, &air, &new_york, WINTER_0815), 1);
}

/// `lamp-skills` with `args`: its exit code and what it said, if it ended
/// within 5 s. One that starts serving instead is ended and fails the test.
fn refused(args: &[&str]) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
        .env("LAMP_SKILLS_ANY_ASKER", "on")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("lamp-skills {args:?} started instead of refusing");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// #1391's start path (the reviewer and Nine): the zone flags are refused
/// before anything starts when they can't stand, as memory refuses them.
#[test]
fn the_zone_flags_are_refused_before_the_start_when_they_cannot_stand() {
    for (args, said) in [
        (
            &["--zone", "system", "--utc-offset-minutes", "420"][..],
            "--zone and --utc-offset-minutes are one or the other",
        ),
        (
            &["--zone", "Not/A_Zone"][..],
            "time zone Not/A_Zone is unknown",
        ),
        (
            &["--zone", "system", "--zone", "Asia/Tokyo"][..],
            "--zone is given once",
        ),
        (
            &["--utc-offset-minutes", "420", "--utc-offset-minutes", "0"][..],
            "--utc-offset-minutes is given once",
        ),
        (
            &["--zone", ""][..],
            "--zone is system or a time zone's name",
        ),
        (
            &["--utc-offset-minutes", "900"][..],
            "--utc-offset-minutes is a whole number from -720 to 840",
        ),
    ] {
        let (code, stderr) = refused(args);
        assert_eq!(code, Some(2), "{args:?}: {stderr}");
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

/// The tools' folder looked after under a running lamp-skills (lamp-4ace,
/// 19 Oct 04:33: systemd removed it with the actions part's at each of
/// actions' restarts). Its socket gone from a folder still there: at the
/// next look the socket and the file are made again, and a call on the new
/// socket is answered. The folder itself gone, here under a parent it
/// cannot write, as `/run` is to it on a lamp: it ends, not zero, with a
/// line, so that systemd makes the folder again as it starts it (the
/// reviewer and the first builder on #1656).
#[test]
fn the_tools_socket_lost_is_made_again_and_the_folder_gone_ends_lamp_skills() {
    use std::os::unix::fs::PermissionsExt;
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("st")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    skill_with(&root.join("skills"), "tutor", TUTOR);
    let run = root.join("run");
    fs::create_dir(&run).unwrap();
    let tools = run.join("tools");
    let clock = Clock::at(root);
    let mut child = Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
        .env("LAMP_SKILLS_ANY_ASKER", "on")
        .args([
            "--dir".as_ref(),
            root.join("skills").as_os_str(),
            "--bus-root".as_ref(),
            root.join("bus").as_os_str(),
            "--tools-dir".as_ref(),
            tools.as_os_str(),
        ])
        .args(clock.args())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let made = |name: &str| {
        while !tools.join(name).exists() {
            assert!(Instant::now() < deadline, "no {name}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    made("call.sock");
    clock.started();
    made("tools.json");
    let file = fs::read_to_string(tools.join("tools.json")).unwrap();
    // The socket lost, the folder still there.
    fs::remove_file(tools.join("call.sock")).unwrap();
    fs::remove_file(tools.join("tools.json")).unwrap();
    clock.skip(RELOAD);
    made("call.sock");
    made("tools.json");
    assert_eq!(fs::read_to_string(tools.join("tools.json")).unwrap(), file);
    let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
    writeln!(
        &stream,
        r#"{{"op":"call","name":"nobody_has_this","args":{{}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["ok"], false, "{answer}");
    // The folder gone, under a parent it cannot write.
    fs::remove_dir_all(&tools).unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o555)).unwrap();
    // It ends on this skip, and may before its answer is written.
    clock.skip_ending(RELOAD);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("lamp-skills went on with its folder gone");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!status.success(), "{status}");
    let mut said = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut said).unwrap();
    assert!(said.contains("is gone; ending"), "{said}");
    assert!(!tools.exists(), "not made again by lamp-skills");
}

/// #6543: `humans/doing_more` reaches a skill only with the owner's
/// seen_more yes for it, kept by name beside the off file: without it no
/// trigger on it holds and no `[[while]]` reads it (it reads as a topic that
/// has said nothing yet); with it, both do; a yes taken back holds from the
/// next read of the file, and a yes kept holds across a restart. Another
/// skill's yes gives nothing, and a skill that doesn't name the topic is as
/// before.
#[test]
fn humans_doing_more_reaches_a_skill_only_with_the_owners_seen_more_yes() {
    let dir = tempfile::tempdir().unwrap();
    let reads = "[permissions]\ntopics = [\"humans/doing_more\"]\nlight = true\n";
    let tired = "topic = \"humans/doing_more\"\nfield = \"tired_seen\"\nabove = 0\n";
    let resting = load(&skill_with(
        dir.path(),
        "rest-now",
        &format!(
            "needs = [\"light\"]\ntool = \"rest_now\"\n[[while]]\n{tired}\
             [[do]]\nlight = {{ colour = \"warm\" }}\n{reads}"
        ),
    ))
    .unwrap();
    let noticing = load(&skill_with(
        dir.path(),
        "tired-glow",
        &format!(
            "[trigger]\n{tired}[ask]\npolicy = \"nudge\"\n[[do]]\n\
             light = {{ colour = \"warm\" }}\n{reads}"
        ),
    ))
    .unwrap();
    let plain = load(&skill_with(
        dir.path(),
        "sitting-glow",
        "needs = [\"light\"]\ntool = \"sitting_glow\"\n[[while]]\ntopic = \"room/activity\"\n\
         field = \"sitting_s\"\nabove = 0\n[[do]]\nlight = { colour = \"warm\" }\n\
         [permissions]\ntopics = [\"room/activity\"]\nlight = true\n",
    ))
    .unwrap();
    let skills = vec![resting, noticing, plain];
    let state = tempfile::tempdir().unwrap();
    let kept = state.path().join(lamp_skills::SEEN_MORE_FILE);
    let keep = |names: &[&str]| {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        lamp_skills::keep_names(&kept, &names).unwrap();
    };
    const S: u64 = 1_000_000;
    let mut at = 0;
    let mut tired_now = |engine: &mut Engine, seen: u32| {
        at += S;
        let runs = engine.observe(
            "humans/doing_more",
            at,
            format!(r#"{{"tired_seen":{seen}}}"#).as_bytes(),
            None,
        );
        let glowed = runs.iter().any(|run| run.skill == "tired-glow");
        let rested = engine
            .tool("rest_now", &serde_json::json!({}), at + 1)
            .is_ok();
        (glowed, rested)
    };

    // Another skill's yes only: nothing from it.
    keep(&["someone-else"]);
    let mut engine = Engine::new(skills.clone(), true);
    engine.keep_off_in(state.path()).unwrap();
    engine.observe("room/activity", 0, br#"{"sitting_s":60}"#, None);
    assert!(!engine.hears_more("rest-now"));
    assert_eq!(tired_now(&mut engine, 0), (false, false));
    assert_eq!(tired_now(&mut engine, 1), (false, false), "no yes: refused");
    assert!(
        engine
            .tool("sitting_glow", &serde_json::json!({}), 10 * S)
            .is_ok(),
        "a skill that doesn't name it is as before"
    );
    assert!(engine.reread_seen_more().is_none(), "unchanged");

    // The yes given: read again, both hear it. The tools file is the same.
    let tools = lamp_skills::tools_file(engine.skills());
    keep(&["rest-now", "tired-glow"]);
    assert_eq!(engine.reread_seen_more().map(|ends| ends.len()), Some(0));
    assert_eq!(lamp_skills::tools_file(engine.skills()), tools);
    assert!(engine.hears_more("rest-now") && engine.hears_more("tired-glow"));
    assert_eq!(tired_now(&mut engine, 0), (false, false));
    assert_eq!(tired_now(&mut engine, 1), (true, true), "with the yes");

    // Taken back: nothing from the next read on, the while too.
    keep(&[]);
    assert!(engine.reread_seen_more().is_some());
    assert!(
        engine
            .tool("rest_now", &serde_json::json!({}), 20 * S)
            .is_err(),
        "the value it had is no longer its"
    );
    assert_eq!(tired_now(&mut engine, 0), (false, false));
    assert_eq!(tired_now(&mut engine, 1), (false, false), "taken back");

    // Kept across a restart.
    keep(&["rest-now"]);
    let mut started = Engine::new(skills, true);
    started.keep_off_in(state.path()).unwrap();
    assert!(started.hears_more("rest-now") && !started.hears_more("tired-glow"));
    assert_eq!(tired_now(&mut started, 1), (false, true));
}

/// The owner's seen_more yes to `names` kept in a state folder of its own,
/// as the app's `skills.seen_more` keeps it (#6543), and read by `engine`:
/// the folder, to be kept while the engine runs.
pub(crate) fn seen_more_yes(engine: &mut Engine, names: &[&str]) -> tempfile::TempDir {
    let state = tempfile::tempdir().unwrap();
    let names = names.iter().map(|name| (*name).to_owned()).collect();
    lamp_skills::keep_names(&state.path().join(lamp_skills::SEEN_MORE_FILE), &names).unwrap();
    engine.keep_off_in(state.path()).unwrap();
    state
}

/// A state folder in `root` with the owner's yes to `names`' camera kept,
/// as the app's `skills.camera` keeps it (#3504's piece C): its path, for
/// `--state-dir`, so a tool that hands the model the picture gets it.
fn camera_yes(root: &Path, names: &[&str]) -> PathBuf {
    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    let names = names.iter().map(|name| (*name).to_owned()).collect();
    lamp_skills::keep_names(&state.join(lamp_skills::CAMERA_FILE), &names).unwrap();
    state
}

/// A program on a bus of its own whose skills a test calls by their tools,
/// with the body's mood socket, the actions part (which says each colour on
/// `light/state` at 3, as the real one shows it) and the voice's state
/// stood in for, on a clock the test skips (#1679).
struct ToolProgram {
    _dir: tempfile::TempDir,
    tools: PathBuf,
    clock: Clock,
    mood: UnixDatagram,
    /// Each call to the actions part, in order.
    lights: mpsc::Receiver<String>,
    voice: lamp_bus::Publisher,
    /// The voice's `voice/heard` publisher: one voice boot until
    /// [`ToolProgram::restart_voice`].
    heard: std::sync::Mutex<Option<lamp_bus::Publisher>>,
    _running: Running,
    /// The body's gaze socket, bound as lamp-body binds it with a measured
    /// `--gaze`; `None` for a body whose gaze is not measured (#5766's P2).
    _gaze: Option<UnixDatagram>,
}

impl ToolProgram {
    /// The voice says what it heard: `text`, finished. A search ends on
    /// words heard, not on the voice merely listening (#1871).
    fn heard(&self, text: &str) {
        self.heard_in(text, None);
    }

    /// `text` heard on `voice/heard` as part of turn `request`.
    fn heard_in(&self, text: &str, request: Option<u64>) {
        let mut heard = self.heard.lock().unwrap();
        heard
            .get_or_insert_with(|| {
                // Looks for new subscribers at every line: a publisher looks
                // at most every 200 ms, so words said within that of a
                // search's or a show's own subscriber would be lost to it.
                Bus::new(self._dir.path().join("bus"))
                    .unwrap()
                    .rescan_every(Duration::ZERO)
                    .publisher_declared(
                        lamp_msgs::Speech::TOPICS[0],
                        &lamp_msgs::Speech::declaration(),
                        "voice",
                    )
                    .unwrap()
            })
            .publish_json(
                1,
                &lamp_msgs::Speech {
                    text: text.into(),
                    finished: true,
                    locale: None,
                    request,
                },
            )
            .unwrap();
    }

    /// With the skill `name` of `toml` and its `shows/`, the light shown
    /// blue at 3, ready for a call.
    fn with(name: &str, toml: &str, shows: &[(&str, &str)]) -> Self {
        Self::with_env(name, toml, shows, &[])
    }

    /// As [`ToolProgram::with`], the program run with `env` set.
    fn with_env(name: &str, toml: &str, shows: &[(&str, &str)], env: &[(&str, &str)]) -> Self {
        Self::start(name, toml, shows, env, true)
    }

    /// As [`ToolProgram::with`], beside a body with no measured gaze: its
    /// gaze socket is not listened on, as lamp-body runs without `--gaze`.
    fn without_gaze(name: &str, toml: &str) -> Self {
        Self::start(name, toml, &[], &[], false)
    }

    fn start(
        name: &str,
        toml: &str,
        shows: &[(&str, &str)],
        env: &[(&str, &str)],
        measured_gaze: bool,
    ) -> Self {
        // Short: a socket's whole path has to fit in 103 bytes.
        let dir = tempfile::Builder::new()
            .prefix("tp")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path().to_owned();
        fs::create_dir(root.join("skills")).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let actions = UnixListener::bind(root.join("actions.sock")).unwrap();
        let (called, lights) = mpsc::channel();
        let shown = bus.clone();
        std::thread::spawn(move || {
            let mut shown = shown
                .publisher_declared("light/state", &Light::declaration(), "ring")
                .unwrap();
            for stream in actions.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let call: serde_json::Value = serde_json::from_str(&line).unwrap();
                if let Some(colour) = call["args"]["colour"].as_str() {
                    shown
                        .publish_json(1, &Light::new(true, colour, 3).unwrap())
                        .unwrap();
                }
                // Kept before it is answered: a call answered was seen.
                let _ = called.send(line);
                (&stream)
                    .write_all(b"{\"ok\":true,\"result\":{}}\n")
                    .unwrap();
            }
        });
        let mut ring = bus
            .publisher_declared("light/state", &Light::declaration(), "ring")
            .unwrap();
        ring.publish_json(1, &Light::new(true, "blue", 3).unwrap())
            .unwrap();
        let voice = bus
            .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
            .unwrap();
        let mood = UnixDatagram::bind(root.join("mood.sock")).unwrap();
        mood.set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let gaze = measured_gaze.then(|| UnixDatagram::bind(root.join("gaze.sock")).unwrap());
        let tools = root.join("tools");
        let clock = Clock::at(&root);
        let running = Running(
            Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
                .env("LAMP_SKILLS_ANY_ASKER", "on")
                .args([
                    "--dir".as_ref(),
                    root.join("skills").as_os_str(),
                    "--bus-root".as_ref(),
                    root.join("bus").as_os_str(),
                    "--mood-socket".as_ref(),
                    root.join("mood.sock").as_os_str(),
                    "--gaze-socket".as_ref(),
                    root.join("gaze.sock").as_os_str(),
                    "--actions-socket".as_ref(),
                    root.join("actions.sock").as_os_str(),
                    "--tools-dir".as_ref(),
                    tools.as_os_str(),
                    "--state-dir".as_ref(),
                    camera_yes(&root, &[name]).as_os_str(),
                ])
                .args(clock.args())
                .envs(env.iter().copied())
                .spawn()
                .unwrap(),
        );
        let skill = skill_with(&root.join("skills"), name, toml);
        if !shows.is_empty() {
            fs::create_dir(skill.join("shows")).unwrap();
            for (show, text) in shows {
                fs::write(skill.join("shows").join(format!("{show}.toml")), text).unwrap();
            }
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while !tools.join("tools.json").exists() {
            assert!(Instant::now() < deadline, "no tools file");
            std::thread::sleep(Duration::from_millis(50));
        }
        Self {
            _dir: dir,
            tools,
            clock,
            mood,
            lights,
            voice,
            heard: std::sync::Mutex::new(None),
            _running: running,
            _gaze: gaze,
        }
    }

    /// The voice starts again: its next `voice/heard` is another boot, and
    /// it numbers its turns from 1 again.
    fn restart_voice(&self) {
        self.heard.lock().unwrap().take();
    }

    /// The model's call of `name` with `args`, as the voice makes it.
    fn call(&self, name: &str, args: &str) -> serde_json::Value {
        let stream = UnixStream::connect(self.tools.join("call.sock")).unwrap();
        writeln!(&stream, r#"{{"op":"call","name":"{name}","args":{args}}}"#).unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    }

    /// What the mood socket was told over `window` of the program's clock,
    /// a second on at a time, each second's said waited for.
    fn poses(&self, window: Duration) -> Vec<String> {
        let until = self.clock.now() + window;
        let mut said = self.said();
        while self.clock.now() < until {
            self.clock
                .skip_to((self.clock.now() + Duration::from_secs(1)).min(until));
            said.extend(self.said());
        }
        said
    }

    /// What the mood socket holds, once the program's threads have had a
    /// moment to say what is due.
    fn said(&self) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(100));
        self.mood.set_nonblocking(true).unwrap();
        let mut buffer = [0u8; 256];
        let mut said = Vec::new();
        while let Ok(length) = self.mood.recv(&mut buffer) {
            said.push(String::from_utf8_lossy(&buffer[..length]).into_owned());
        }
        self.mood.set_nonblocking(false).unwrap();
        said
    }

    /// The colours the actions part was asked for since the last look,
    /// waiting up to five seconds for `least` of them.
    fn colours(&self, least: usize) -> Vec<String> {
        self.colours_within(least, Duration::from_secs(5))
    }

    /// The same, waiting at most `within`.
    fn colours_within(&self, least: usize, within: Duration) -> Vec<String> {
        let colour = |line: String| {
            let call: serde_json::Value = serde_json::from_str(&line).ok()?;
            call["args"]["colour"].as_str().map(str::to_owned)
        };
        let deadline = Instant::now() + within;
        let mut colours = Vec::new();
        while colours.len() < least && Instant::now() < deadline {
            if let Ok(line) = self.lights.recv_timeout(Duration::from_millis(50)) {
                colours.extend(colour(line));
            }
        }
        // And whatever else came with them.
        std::thread::sleep(Duration::from_millis(100));
        colours.extend(self.lights.try_iter().filter_map(colour));
        colours
    }
}

/// Two scenes, the first with the reading pose (#1679).
const SCENES: &str = r#"
tool = "light_scene"
[choice]
name = "scene"
about = "The scene."
one_of = ["reading", "relax"]
[[do]]
say = "Say it is set."
[[do]]
if_choice = ["reading"]
body = { mood = "reading", for = "5s" }
light = { colour = "white", keep = true }
[[do]]
if_choice = ["relax"]
light = { colour = "warm", keep = true }
"#;

/// #1679: a scene's light is the person's, kept: set through the actions
/// part and never given back at the run's end. Another scene asked while
/// the first's pose is held sets its light at once and lets the pose go,
/// so the head comes back up rather than staying down over the desk.
#[test]
fn a_scene_keeps_the_persons_light_and_the_next_scene_lets_the_pose_go() {
    let program = ToolProgram::with("scenes", SCENES, &[]);
    let reading = program.call("light_scene", r#"{"scene":"reading"}"#);
    assert_eq!(reading["ok"], true, "{reading}");
    assert_eq!(reading["result"]["next"], "Say it is set.");
    assert_eq!(program.colours(1), ["white"]);
    let held = program.poses(Duration::from_secs(2));
    assert!(
        held.len() >= 2
            && held
                .iter()
                .all(|pose| pose == r#"{"level":0,"mood":"reading"}"#),
        "{held:?}"
    );
    let relax = program.call("light_scene", r#"{"scene":"relax"}"#);
    assert_eq!(relax["ok"], true, "{relax}");
    // The kept light is made after the hold is let go: once it is seen,
    // what the hold said before that is all there is of it.
    assert_eq!(program.colours(1), ["warm"]);
    let _before = program.said();
    // The pose let go: nothing more said, though its five seconds last.
    assert_eq!(program.poses(Duration::from_secs(5)), Vec::<String>::new());
    // Past the run's end, nothing given back: the warm light stays theirs.
    program.clock.skip(Duration::from_secs(2));
    assert_eq!(program.colours(0), Vec::<String>::new());
}

/// The review on #1730: a pose held again by a call while its run was under
/// way lasts its own `for`, past the run's end. A scene asked after the run
/// ended, with no pose of its own, still lets that hold go.
#[test]
fn a_scene_after_the_run_ended_still_lets_a_pose_held_again_go() {
    let program = ToolProgram::with("scenes-after", SCENES, &[]);
    assert_eq!(
        program.call("light_scene", r#"{"scene":"reading"}"#)["ok"],
        true
    );
    assert_eq!(program.colours(1), ["white"]);
    let _ = program.poses(Duration::from_secs(2));
    // Again at 2 s, under way: its pose held again, for 5 s from now.
    assert_eq!(
        program.call("light_scene", r#"{"scene":"reading"}"#)["ok"],
        true
    );
    let _ = program.colours(1);
    // Past the first run's end (5 s), inside the second hold (7 s).
    let held = program.poses(Duration::from_millis(3_800));
    assert!(!held.is_empty(), "the hold said again: {held:?}");
    assert_eq!(
        program.call("light_scene", r#"{"scene":"relax"}"#)["ok"],
        true
    );
    assert_eq!(program.colours(1), ["warm"]);
    let _before = program.said();
    assert_eq!(program.poses(Duration::from_secs(3)), Vec::<String>::new());
}

/// #1679: a call again that turns the pose toward another place takes the
/// place of the hold under way: from then on only the turned pose is said,
/// never the two in turn.
#[test]
fn a_turned_pose_takes_the_place_of_the_one_held() {
    let point = r#"
tool = "point_light"
[choice]
name = "toward"
about = "Where."
one_of = ["ahead", "left"]
default = "ahead"
[[do]]
body = { mood = "reading", for = "10s" }
say = "Say whether you can see it."
[[do]]
if_choice = ["left"]
body = { mood = "reading", for = "10s", toward = -0.5 }
"#;
    let program = ToolProgram::with("point", point, &[]);
    assert_eq!(program.call("point_light", "{}")["ok"], true);
    let plain = r#"{"level":0,"mood":"reading"}"#;
    let turned = r#"{"level":0,"mood":"reading","toward":-0.5}"#;
    let before = program.poses(Duration::from_secs(2));
    assert!(
        before.len() >= 2 && before.iter().all(|pose| pose == plain),
        "{before:?}"
    );
    assert_eq!(
        program.call("point_light", r#"{"toward":"left"}"#)["ok"],
        true
    );
    let after = program.poses(Duration::from_secs(4));
    // The call again says each of its poses once (the plain one first),
    // then only the turned one is held.
    let held: Vec<&String> = after.iter().skip_while(|pose| *pose != turned).collect();
    assert!(
        held.len() >= 4 && held.iter().all(|pose| *pose == turned),
        "{after:?}"
    );
}

/// #5766's P2: a body with no measured gaze (a factory lamp's, no `--gaze`)
/// cannot turn its reading pose toward a place. A call that asks the turn
/// is refused, visibly: the model is told the lamp can't turn to it and to
/// ask the person to move the thing in front of the lamp, and no turned
/// pose is asked of the body. The first, plain look still runs.
#[test]
fn a_turn_toward_a_place_is_refused_aloud_by_a_body_with_no_gaze() {
    let point = r#"
tool = "point_light"
[choice]
name = "toward"
about = "Where."
one_of = ["ahead", "left"]
default = "ahead"
[[do]]
body = { mood = "reading", for = "10s" }
say = "Say whether you can see it."
[[do]]
if_choice = ["left"]
body = { mood = "reading", for = "10s", toward = -0.5 }
"#;
    let program = ToolProgram::without_gaze("point", point);
    assert_eq!(program.call("point_light", "{}")["ok"], true);
    let turned = r#"{"level":0,"mood":"reading","toward":-0.5}"#;
    let left = program.call("point_light", r#"{"toward":"left"}"#);
    assert_eq!(left["ok"], false, "{left}");
    assert_eq!(left["error"], lamp_skills::CANNOT_TURN, "{left}");
    let after = program.poses(Duration::from_secs(2));
    assert!(after.iter().all(|pose| pose != turned), "{after:?}");
}

/// #6834: a customer lamp's body was down (stopped at every start, then
/// not standing), every gesture was dropped, and the voice still told its
/// owner it was dancing. A call whose skill would move the body while the
/// lamp's health says the body is down, or the body says it does not
/// stand this run, is refused: the model is told it can't move and why,
/// and no gesture is asked of the body. A body that is up still moves.
/// A call so refused is no run: its `[again]` while has not begun, so the
/// dance asked once the body is up is not "You just danced." (#8640's row
/// on lamp 16345); the dance that did run starts it.
#[test]
fn a_gesture_is_refused_aloud_while_the_body_is_down() {
    let jive = r#"
tool = "jive"
[permissions]
body = true
topics = ["voice/heard"]
[again]
within = "45s"
if_heard = ["again"]
told = "You just danced."
[[do]]
body = { gesture = "nod" }
"#;
    let program = ToolProgram::with("jive", jive, &[]);
    let bus = Bus::new(program._dir.path().join("bus")).unwrap();
    let mut health = bus
        .publisher_declared(
            lamp_msgs::Health::TOPIC,
            &lamp_msgs::Health::declaration(),
            "health",
        )
        .unwrap();
    let mut limits = bus
        .publisher_declared(
            lamp_msgs::BodyLimits::TOPIC,
            &lamp_msgs::BodyLimits::declaration(),
            "body",
        )
        .unwrap();
    let body = |level, message: &str| lamp_msgs::Health {
        level,
        message: format!("body: {message}"),
        items: vec![lamp_msgs::HealthItem {
            name: "body".into(),
            level,
            message: message.into(),
            age_ms: 0,
        }],
        missing: Vec::new(),
        quiet_ms: 0,
    };
    let stands = |stands| lamp_msgs::BodyLimits {
        joints: Vec::new(),
        speed: 50.0,
        acceleration: 400.0,
        force: None,
        heat_stop: 69,
        stands,
        app_reach: false,
    };
    let ask = "My arm is not folded all the way down. Please fold it gently down, and I will start by myself.";
    let refused = |program: &ToolProgram| {
        let answer = program.call("jive", "{}");
        assert_eq!(answer["ok"], false, "{answer}");
        let error = answer["error"].as_str().unwrap_or_default().to_owned();
        assert!(error.starts_with(lamp_skills::CANNOT_MOVE), "{answer}");
        assert!(program.said().iter().all(|said| !said.contains("nod")));
        error
    };
    // Let go and asking for a hand: refused, with what it asks.
    health
        .publish_json(1, &body(lamp_msgs::Level::Error, ask))
        .unwrap();
    limits.publish_json(1, &stands(true)).unwrap();
    assert!(refused(&program).contains(ask));
    // Up, but not standing this run: refused.
    health
        .publish_json(2, &body(lamp_msgs::Level::Ok, ""))
        .unwrap();
    limits.publish_json(2, &stands(false)).unwrap();
    refused(&program);
    // Up and standing: it moves, within 45 s of the refusals.
    limits.publish_json(3, &stands(true)).unwrap();
    let answer = program.call("jive", "{}");
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(program.said().iter().any(|said| said.contains("nod")));
    // The dance that ran is the one the while counts from: once its run
    // is over (no `over` comes, so it gives up on the clip), 20 s on, a
    // call is refused as just danced.
    program.clock.skip(Duration::from_secs(20));
    let deadline = Instant::now() + Duration::from_secs(10);
    let again = loop {
        let answer = program.call("jive", "{}");
        if answer["error"] != "I'm still doing that." || Instant::now() > deadline {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(again["error"], "You just danced.", "{again}");
}

/// #4135: a `stand` step is a percent of the lamp's own stand, 1 to 100,
/// in a skill its tool alone starts, and needs `body`. Out of range or
/// without the grant, the skill is refused as it loads.
#[test]
fn a_stand_step_is_a_percent_its_tool_asks_with_the_body_grant() {
    let dir = tempfile::tempdir().unwrap();
    let with = |name: &str, step: &str, body: bool| {
        load(&skill_with(
            dir.path(),
            name,
            &format!("tool = \"{name}\"\n[permissions]\nbody = {body}\n[[do]]\n{step}\n"),
        ))
    };
    let skill = with("lower", "stand = 60", true).unwrap();
    let mut engine = Engine::new(vec![skill], false);
    assert_eq!(
        engine
            .tool("lower", &serde_json::json!({}), 1)
            .unwrap()
            .calls,
        [Call::Stand(60)]
    );
    assert_eq!(
        Call::Stand(60).named(),
        ("body.stand", serde_json::json!({"share": 60}))
    );
    for (name, share) in [("zero", 0), ("past", 101), ("far", 300)] {
        let why = with(name, &format!("stand = {share}"), true).unwrap_err();
        assert!(
            why.contains(&format!(
                "stand = {share}: a percent of the lamp's own stand, 1 to 100"
            )),
            "{why}"
        );
    }
    let why = with("ungranted", "stand = 60", false).unwrap_err();
    assert!(
        why.contains("not permitted") && why.contains("body"),
        "{why}"
    );
    // A trigger's run is the lamp's own: a kept stand is only a person's.
    let why = load(&skill_with(
        dir.path(),
        "unasked",
        "[permissions]\nbody = true\ntopics = [\"voice/state\"]\n\
         [trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nstand = 60\n",
    ))
    .unwrap_err();
    assert!(why.contains("tool alone"), "{why}");
}

/// #4135: the Pose skill's tool, `set_pose`, with its three heights, each
/// a stand of its own: normal 100, lower 60, sit 30.
#[test]
fn the_pose_skill_asks_a_stand_for_each_of_its_three_choices() {
    let pose = load(&skills_root().join("pose")).unwrap();
    let tools = tools_file(std::slice::from_ref(&pose));
    assert_eq!(tools["body"], serde_json::json!(["set_pose"]));
    let tool = &tools["tools"][0];
    assert_eq!(tool["name"], "set_pose");
    assert_eq!(
        tool["parameters"]["properties"]["pose"]["enum"],
        serde_json::json!(["normal", "lower", "sit"])
    );
    let description = tool["description"].as_str().unwrap();
    assert!(
        description.contains("This is as tall as I stand."),
        "{description}"
    );
    let mut engine = Engine::new(vec![pose], false);
    for (choice, share) in [("normal", 100), ("lower", 60), ("sit", 30)] {
        let calls = engine
            .tool("set_pose", &serde_json::json!({ "pose": choice }), 1)
            .unwrap()
            .calls;
        let stands: Vec<_> = calls
            .iter()
            .filter(|call| matches!(call, Call::Stand(_)))
            .collect();
        assert_eq!(stands, [&Call::Stand(share)], "{choice}");
    }
}

/// #4135: with `LAMP_BODY_POSE_ASK=on`, a call publishes one stand on
/// `body/stand_asked`, as `skills`; off, nothing is published and the run
/// says the stand was not acted on.
#[test]
fn a_stand_is_published_only_with_the_pose_ask_switch_on() {
    let skill = "tool = \"set_pose\"\n[permissions]\nbody = true\nspeak = true\n\
                 [choice]\nname = \"pose\"\nabout = \"How tall.\"\none_of = [\"lower\"]\n\
                 [[do]]\nsay = \"Say it.\"\n[[do]]\nif_choice = [\"lower\"]\nstand = 60\n";
    let stand = |program: &ToolProgram| {
        Bus::new(program._dir.path().join("bus"))
            .unwrap()
            .latest(lamp_msgs::StandAsked::TOPIC)
            .unwrap()
    };
    let on = ToolProgram::with_env("pose", skill, &[], &[("LAMP_BODY_POSE_ASK", "on")]);
    assert_eq!(on.call("set_pose", r#"{"pose":"lower"}"#)["ok"], true);
    let deadline = Instant::now() + Duration::from_secs(5);
    let kept = loop {
        if let Some(kept) = stand(&on) {
            break kept;
        }
        assert!(Instant::now() < deadline, "no stand published");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(kept.header.source, "skills");
    assert_eq!(
        kept.parse::<lamp_msgs::StandAsked>().unwrap(),
        lamp_msgs::StandAsked { share: 60 }
    );

    let off = ToolProgram::with_env("pose", skill, &[], &[("LAMP_BODY_POSE_ASK", "off")]);
    let mut events = Bus::new(off._dir.path().join("bus"))
        .unwrap()
        .subscribe(SkillEvent::TOPIC, "test")
        .unwrap();
    assert_eq!(off.call("set_pose", r#"{"pose":"lower"}"#)["ok"], true);
    let deadline = Instant::now() + Duration::from_secs(5);
    let done = loop {
        assert!(Instant::now() < deadline, "no done");
        if let Ok(Some(message)) = events.recv(Duration::from_millis(100)) {
            let event: SkillEvent = message.parse().unwrap();
            if event.stage == SkillStage::Done {
                break event;
            }
        }
    };
    assert!(
        done.why
            .contains("stand 60%: not acted on, LAMP_BODY_POSE_ASK is not on"),
        "{}",
        done.why
    );
    assert!(stand(&off).is_none());
}

/// A short show for the program's tests: three frames of two seconds.
const SHORT_SHOW: &str = r#"
[[light]]
colour = "purple"
level = 3
for = "2s"
[[light]]
colour = "pink"
level = 3
for = "2s"
[[light]]
colour = "green"
level = 3
for = "2s"
"#;

/// #1679: a light show plays its frames in turn, each its while, and gives
/// the light back after; someone speaking (words heard, #5744) stops it
/// within a fifth of a second, and the light is given back then.
#[test]
fn a_light_show_plays_its_frames_in_turn_and_stops_when_someone_speaks() {
    let show = r#"
tool = "light_show"
[[do]]
say = "Say the show is starting."
[[do]]
after = "say"
show = "short"
"#;
    let mut program = ToolProgram::with("show", show, &[("short", SHORT_SHOW)]);
    assert_eq!(program.call("light_show", "{}")["ok"], true);
    // No voice state said: the steps after the line go on at once.
    assert_eq!(program.colours(1), ["purple"]);
    program.clock.skip(Duration::from_millis(2_100));
    assert_eq!(program.colours(1), ["pink"]);
    program.clock.skip(Duration::from_millis(2_100));
    assert_eq!(program.colours(1), ["green"]);
    program.clock.skip(Duration::from_millis(2_100));
    // Given back as it was: blue.
    assert_eq!(program.colours(1), ["blue"]);
    // Again, and someone speaks during its first frame: the next frame is
    // never shown, and the light is given back at once.
    assert_eq!(program.call("light_show", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["purple"]);
    program
        .voice
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Listening,
            },
        )
        .unwrap();
    program.heard("wait");
    program.clock.skip(Duration::from_millis(400));
    // Within a fifth of a second of the program's clock, well before the
    // frame's two seconds end: a look at the frame's end alone is too late.
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
    program.clock.skip(Duration::from_secs(5));
    assert_eq!(program.colours(0), Vec::<String>::new());
}

/// A light show asked in turn 23, with the voice listening to a line of
/// turn `turn` during its first frame, `words` heard in it: the run's done
/// event, and the colours asked for in the 600 ms after the line.
fn show_over_a_line(words: &str, turn: u64) -> (Vec<String>, SkillEvent) {
    let show = r#"
tool = "light_show"
[[do]]
show = "short"
"#;
    let mut program = ToolProgram::with("show", show, &[("short", SHORT_SHOW)]);
    let bus = Bus::new(program._dir.path().join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    // Read by the program's loop before the call: no wait is needed.
    program.heard_in("lamp, a party light show", Some(23));
    assert_eq!(program.call("light_show", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["purple"]);
    program
        .voice
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Listening,
            },
        )
        .unwrap();
    program.heard_in(words, Some(turn));
    program.clock.skip(Duration::from_millis(400));
    let after = program.colours_within(1, Duration::from_millis(600));
    let deadline = Instant::now() + Duration::from_secs(10);
    let done = loop {
        assert!(Instant::now() < deadline, "the run never ended");
        program.clock.skip(Duration::from_millis(500));
        if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
            let event: SkillEvent = message.parse().unwrap();
            if event.stage == SkillStage::Done {
                break event;
            }
        }
    };
    (after, done)
}

/// #5744, Fifth's row-5744e S2 on lamp-52e6: request 24, a line of room
/// sound with 0 words, set the voice listening, and the show stopped in its
/// third frame. The voice listening alone no longer stops a show: it plays
/// all its frames and says so.
#[test]
fn a_line_with_no_words_does_not_stop_a_light_show() {
    let (after, done) = show_over_a_line("", 24);
    // Nothing given back in the frame the line came in.
    assert_eq!(after, Vec::<String>::new(), "{}", done.why);
    assert!(
        done.why.contains("show short: 3 frames shown"),
        "{}",
        done.why
    );
    assert!(!done.why.contains("stopped"), "{}", done.why);
}

/// Words of a later turn than the one that asked still stop a show in the
/// frame they come in, and the light is given back then.
#[test]
fn a_later_turns_words_stop_a_light_show() {
    let (after, done) = show_over_a_line("stop", 24);
    assert_eq!(after, ["blue"], "{}", done.why);
    assert!(
        done.why
            .contains("show short: stopped in frame 1 of 3, someone spoke to the lamp"),
        "{}",
        done.why
    );
}

/// Thirteen's HOLD on #7061: on Live the last pieces of the line that
/// asked for the show can come after the call. Words of the asking turn do
/// not stop it, as they do not end a search: the program reads what was
/// heard before a show's call too, so the asking turn is known.
#[test]
fn the_asking_turns_late_words_do_not_stop_a_light_show() {
    let (after, done) = show_over_a_line("light show please", 23);
    assert_eq!(after, Vec::<String>::new(), "{}", done.why);
    assert!(
        done.why.contains("show short: 3 frames shown"),
        "{}",
        done.why
    );
}

/// A show after the model's line, as light-show has it (#5745).
const SHOW_AFTER_SAY: &str = r#"
tool = "light_show"
[[do]]
say = "Say the show is starting."
[[do]]
after = "say"
show = "short"
"#;

/// How the model's line after a call is cut in the #5745 cases, as
/// lamp-52e6's request 30 was at 13:48:35: the voice speaking, then
/// listening 590 ms in, on a sound before it has any words.
#[derive(Clone, Copy, PartialEq)]
enum AfterCut {
    /// Nothing heard; the voice says the line again 4 s later, to its end.
    SaidAgain,
    /// A finished "stop" heard after the cut.
    Words,
    /// Nothing at all for 6 s.
    Nothing,
    /// The line said again, and "no, not that" heard before its end.
    WordsWhileSaidAgain,
    StaleWhileSaidAgain,
    MalformedStateWhileSaidAgain,
    ThinkingWhileSaidAgain,
    SpeakingTimeoutWhileSaidAgain,
    MalformedWordsWhileSaidAgain,
    MalformedWordsAtResting,
}

impl ToolProgram {
    /// The voice now `state`.
    fn voice_is(&mut self, state: lamp_msgs::Voice) {
        self.voice.publish_json(1, &VoiceState { state }).unwrap();
        // The program looks at the voice every 20 ms.
        std::thread::sleep(Duration::from_millis(100));
    }

    /// The call of `tool`, asked in turn 30, with its line cut as `how`:
    /// the colours asked for after it, and the run's done event.
    fn cut_after(&mut self, tool: &str, how: AfterCut) -> (Vec<String>, SkillEvent) {
        use lamp_msgs::Voice::{Listening, Resting, Speaking};
        let bus = Bus::new(self._dir.path().join("bus")).unwrap();
        let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
        self.heard_in("lamp, can you do it", Some(30));
        self.voice_is(Listening);
        assert_eq!(self.call(tool, "{}")["ok"], true);
        self.voice_is(Speaking);
        self.clock.skip(Duration::from_millis(590));
        self.voice_is(Listening);
        // The sound's turn: nothing heard in it.
        self.heard_in("", Some(31));
        match how {
            AfterCut::Words => self.heard_in("stop", Some(31)),
            AfterCut::Nothing => {
                // Said once a second, as the voice says its state.
                for _ in 0..7 {
                    self.clock.skip(Duration::from_secs(1));
                    self.voice_is(Listening);
                }
            }
            AfterCut::SaidAgain
            | AfterCut::WordsWhileSaidAgain
            | AfterCut::StaleWhileSaidAgain
            | AfterCut::MalformedStateWhileSaidAgain
            | AfterCut::ThinkingWhileSaidAgain
            | AfterCut::SpeakingTimeoutWhileSaidAgain
            | AfterCut::MalformedWordsWhileSaidAgain
            | AfterCut::MalformedWordsAtResting => {
                self.clock.skip(Duration::from_secs(2));
                self.voice_is(Listening);
                self.clock.skip(Duration::from_secs(2));
                self.voice_is(Speaking);
                // Nothing is made while the line is said again.
                assert_eq!(
                    self.colours_within(0, Duration::from_millis(300)),
                    Vec::<String>::new()
                );
                if how == AfterCut::WordsWhileSaidAgain {
                    self.heard_in("no, not that", Some(32));
                }
                match how {
                    AfterCut::StaleWhileSaidAgain => {
                        // said_lately uses real wall time, not this fixture's
                        // clock: no heartbeat and no Resting for over 3 s.
                        std::thread::sleep(Duration::from_millis(3_200));
                    }
                    AfterCut::MalformedStateWhileSaidAgain => {
                        self.voice
                            .publish_json(1, &serde_json::json!({"state": "unknown"}))
                            .unwrap();
                    }
                    AfterCut::ThinkingWhileSaidAgain => {
                        self.voice_is(lamp_msgs::Voice::Thinking);
                        self.clock.skip(Duration::from_secs(5));
                    }
                    AfterCut::SpeakingTimeoutWhileSaidAgain => {
                        // The retained Speaking heartbeat is still fresh in
                        // real time; only the line's fake deadline passes.
                        self.clock.skip(Duration::from_secs(181));
                    }
                    AfterCut::MalformedWordsWhileSaidAgain | AfterCut::MalformedWordsAtResting => {
                        // Valid bus envelope, invalid Speech payload. This
                        // is a parse failure, not a Subscriber I/O error.
                        self.heard
                            .lock()
                            .unwrap()
                            .as_mut()
                            .unwrap()
                            .publish_json(1, &serde_json::json!({"text": 17, "finished": true}))
                            .unwrap();
                        if how == AfterCut::MalformedWordsWhileSaidAgain {
                            self.clock.skip(Duration::from_millis(100));
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        // In the boundary case there is no intentional wait
                        // between malformed words and the terminal state.
                        self.voice_is(Resting);
                    }
                    _ => {
                        self.clock.skip(Duration::from_millis(1_200));
                        self.voice_is(Resting);
                    }
                }
            }
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let done = loop {
            assert!(Instant::now() < deadline, "the run never ended");
            self.clock.skip(Duration::from_millis(500));
            if let Some(message) = events.recv(Duration::from_millis(100)).unwrap() {
                let event: SkillEvent = message.parse().unwrap();
                if event.stage == SkillStage::Done {
                    break event;
                }
            }
        };
        (self.colours_within(0, Duration::ZERO), done)
    }
}

/// #5745, lamp-52e6 at 13:48:35: a sound with no words cut the light
/// show's line 590 ms in, and the voice said the line again 4 s later. The
/// show is played when that line ends.
#[test]
fn a_say_cut_by_a_sound_with_no_words_is_said_again_and_its_after_steps_are_made() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::SaidAgain);
    assert_eq!(
        colours.first().map(String::as_str),
        Some("purple"),
        "{}",
        done.why
    );
    assert!(
        done.why
            .contains("a cut with no words: the line was said again, then made"),
        "{}",
        done.why
    );
}

/// A person who speaks over the line still cancels what comes after it.
#[test]
fn a_say_cut_by_words_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::Words);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

/// A cut that neither words nor the line said again follow within 6 s is
/// dropped, as before.
#[test]
fn a_cut_that_never_settles_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::Nothing);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

/// Words that come while the line is said again (late speech-to-text)
/// still cancel what comes after it.
#[test]
fn words_heard_after_the_line_is_said_again_still_cancel() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::WordsWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

/// Host-only cancellation timing; excludes setup and the heartbeat TTL.
#[test]
#[ignore = "manual host latency diagnostic"]
fn resumed_say_unknown_state_first_and_repeated_cancellation_latency() {
    use lamp_msgs::Voice::{Listening, Speaking};
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let bus = Bus::new(program._dir.path().join("bus")).unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "latency").unwrap();
    for label in ["first", "repeated"] {
        program.heard_in("lamp, can you do it", Some(30));
        program.voice_is(Listening);
        assert_eq!(program.call("light_show", "{}")["ok"], true);
        program.voice_is(Speaking);
        program.clock.skip(Duration::from_millis(590));
        program.voice_is(Listening);
        program.heard_in("", Some(31));
        program.clock.skip(Duration::from_secs(2));
        program.voice_is(Listening);
        program.clock.skip(Duration::from_secs(2));
        program.voice_is(Speaking);
        let began = Instant::now();
        program
            .voice
            .publish_json(1, &serde_json::json!({"state": "unknown"}))
            .unwrap();
        let done = loop {
            assert!(began.elapsed() < Duration::from_secs(2), "no cancellation");
            if let Some(message) = events.recv(Duration::from_millis(20)).unwrap() {
                let event: SkillEvent = message.parse().unwrap();
                if event.stage == SkillStage::Done {
                    break event;
                }
            }
        };
        let elapsed = began.elapsed();
        eprintln!("resumed cancellation {label}: {} us", elapsed.as_micros());
        assert!(
            done.why.contains("nothing after it is made"),
            "{}",
            done.why
        );
        assert!(program.colours_within(0, Duration::ZERO).is_empty());
        assert!(elapsed < Duration::from_millis(250), "{label}: {elapsed:?}");
    }
}

#[test]
fn a_resumed_say_with_a_stale_heartbeat_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::StaleWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

#[test]
fn a_resumed_say_with_malformed_state_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::MalformedStateWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

#[test]
fn a_resumed_say_still_thinking_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::ThinkingWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

#[test]
fn a_resumed_say_still_speaking_at_timeout_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::SpeakingTimeoutWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

#[test]
fn a_resumed_say_with_malformed_words_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::MalformedWordsWhileSaidAgain);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

#[test]
fn a_resumed_say_with_malformed_words_at_resting_makes_nothing_after_it() {
    let mut program = ToolProgram::with("show", SHOW_AFTER_SAY, &[("short", SHORT_SHOW)]);
    let (colours, done) = program.cut_after("light_show", AfterCut::MalformedWordsAtResting);
    assert!(colours.is_empty(), "{colours:?}; {}", done.why);
    assert!(
        done.why.contains("nothing after it is made"),
        "{}",
        done.why
    );
}

/// Dance has the same `after = "say"`: a sound with no words over "let's
/// dance" still ends in its warm glow and dance, through its own folder.
#[test]
fn a_dance_cut_by_a_sound_with_no_words_still_dances() {
    let dance = fs::read_to_string(skills_root().join("dance/skill.toml")).unwrap();
    let mut program = ToolProgram::with("dance", &dance, &[]);
    let (colours, done) = program.cut_after("dance", AfterCut::SaidAgain);
    assert_eq!(
        colours.first().map(String::as_str),
        Some("warm"),
        "{}",
        done.why
    );
}

/// #1679: the loader holds the new steps to what they are for: a kept
/// light and a show only in a skill a person starts by its tool; a kept
/// light steady and for good; a turn only of the reading pose, across the
/// picture; a step for some choices only of the skill's own values, and no
/// say in one; a show's frames within their counts and whiles; a choice's
/// default one of its values.
#[test]
fn the_loader_holds_kept_lights_shows_turns_and_choices_to_their_rules() {
    let dir = tempfile::tempdir().unwrap();
    const TOOL: &str =
        "tool = \"t\"\n[choice]\nname = \"c\"\nabout = \"C.\"\none_of = [\"a\", \"b\"]\n";
    const TRIGGERED: &str = "[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n[ask]\npolicy = \"hello\"\n";
    for (number, (toml, why)) in [
        (
            format!("{TRIGGERED}[[do]]\nlight = {{ colour = \"warm\", keep = true }}\n"),
            "only a light a person asked for",
        ),
        (
            format!("{TOOL}[[do]]\nlight = {{ colour = \"warm\", keep = true, for = \"5s\" }}\n"),
            "no for and no pattern",
        ),
        (
            format!("{TOOL}[[do]]\nlight = {{ dim = 1, keep = true }}\n"),
            "keep goes with a colour",
        ),
        (
            format!("{TOOL}[[do]]\nbody = {{ toward = 0.5 }}\n"),
            "goes with mood = \"reading\"",
        ),
        (
            format!("{TOOL}[[do]]\nbody = {{ mood = \"reading\", for = \"5s\", toward = 1.5 }}\n"),
            "-1 to 1",
        ),
        (
            format!("{TOOL}[[do]]\nif_choice = [\"z\"]\nlight = {{ colour = \"warm\" }}\n"),
            "values of the choice",
        ),
        (
            format!("{TOOL}[[do]]\nif_choice = [\"a\", \"a\"]\nlight = {{ colour = \"warm\" }}\n"),
            "each once",
        ),
        (
            format!("{TOOL}[[do]]\nif_choice = [\"a\"]\nsay = \"Hi.\"\n"),
            "body, light, show or stand",
        ),
        (
            format!("{TOOL}[[do]]\nif_choice = [\"a\"]\ncue = \"hum\"\n"),
            "body, light, show or stand",
        ),
        (
            format!("{TOOL}[[do]]\nif_choice = [\"a\"]\nrest = {{ op = \"wake\" }}\n"),
            "body, light, show or stand",
        ),
        (
            "tool = \"t\"\n[[do]]\nif_choice = [\"a\"]\nlight = { colour = \"warm\" }\n".into(),
            "needs a [choice]",
        ),
        (
            format!("{TRIGGERED}[[do]]\nshow = \"short\"\n"),
            "only when a person asks",
        ),
        (
            "tool = \"t\"\n[[do]]\nlight = { colour = \"warm\", keep = true }\n[[do]]\nlight = { colour = \"blue\", level = 3, for = \"5s\" }\n".into(),
            "goes with no light given back",
        ),
        (
            "tool = \"t\"\n[choice]\nname = \"c\"\nabout = \"C.\"\none_of = [\"a\"]\ndefault = \"z\"\n[[do]]\nsay = \"Hi.\"\n".into(),
            "its default",
        ),
        // #1669 (e): a choice read from the trigger's field is a trigger's
        // alone, with no tool and no default.
        (
            "tool = \"t\"\n[choice]\nname = \"c\"\nabout = \"C.\"\none_of = [\"a\"]\nfield = \"side\"\n[[do]]\nsay = \"Hi.\"\n".into(),
            "a trigger's",
        ),
        // With a trigger too: the tool alone refuses it (the reviewer on #2012).
        (
            format!("tool = \"t\"\n{TRIGGERED}[choice]\nname = \"c\"\nabout = \"C.\"\none_of = [\"a\"]\nfield = \"side\"\n[[do]]\nif_choice = [\"a\"]\nlight = {{ colour = \"warm\" }}\n"),
            "a trigger's",
        ),
        (
            format!("{TRIGGERED}[choice]\nname = \"c\"\nabout = \"C.\"\none_of = [\"a\"]\nfield = \"side\"\ndefault = \"a\"\n[[do]]\nif_choice = [\"a\"]\nlight = {{ colour = \"warm\" }}\n"),
            "no default",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let error = load(&skill_with(dir.path(), &format!("bad{number}"), &toml)).unwrap_err();
        assert!(error.contains(why), "{toml}: {error}");
    }
    // A show's frames: 2 to 30, each 2 s to 20 s, a minute at most, the
    // ring's patterns only.
    let frame = |colour: &str, lasting: &str| {
        format!("[[light]]\ncolour = \"{colour}\"\nlevel = 3\nfor = \"{lasting}\"\n")
    };
    for (number, (show, why)) in [
        (frame("pink", "2s"), "2 to 30"),
        (frame("pink", "2s") + &frame("pink", "1s"), "2s to 20s"),
        (frame("pink", "20s").repeat(4), "a minute at most"),
        (frame("pink", "2s") + &frame("magenta", "2s"), "is not one of"),
        (
            frame("pink", "4s")
                + "[[light]]\ncolour = \"pink\"\nlevel = 3\nfor = \"4s\"\npattern = { kind = \"strobe\" }\n",
            "no blink, flash or rainbow",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let skill = skill_with(
            dir.path(),
            &format!("show{number}"),
            "tool = \"t\"\n[[do]]\nshow = \"short\"\n",
        );
        fs::create_dir_all(skill.join("shows")).unwrap();
        fs::write(skill.join("shows/short.toml"), show).unwrap();
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
    let skill = skill_with(
        dir.path(),
        "good",
        "tool = \"t\"\n[[do]]\nshow = \"short\"\n",
    );
    fs::create_dir_all(skill.join("shows")).unwrap();
    fs::write(skill.join("shows/short.toml"), SHORT_SHOW).unwrap();
    load(&skill).unwrap();
}

/// #1679: a step for some choices is made only in a call that chose one of
/// them, and a choice's default stands for a call that gives none.
#[test]
fn a_step_for_some_choices_is_made_only_for_them_and_the_default_stands_in() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&skill_with(
        dir.path(),
        "scenes",
        &SCENES.replace(
            "one_of = [\"reading\", \"relax\"]",
            "one_of = [\"reading\", \"relax\"]\ndefault = \"relax\"",
        ),
    ))
    .unwrap();
    let mut engine = Engine::new(vec![skill], true);
    let calls =
        |engine: &mut Engine, args: serde_json::Value| -> Vec<(&'static str, serde_json::Value)> {
            engine
                .tool("light_scene", &args, 1_000_000)
                .unwrap()
                .calls
                .iter()
                .map(Call::named)
                .collect()
        };
    let reading = calls(&mut engine, serde_json::json!({"scene": "reading"}));
    assert_eq!(
        reading.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["say", "body.mood", "light"]
    );
    assert_eq!(reading[2].1["colour"], "white");
    assert_eq!(reading[2].1["keep"], true);
    for args in [serde_json::json!({"scene": "relax"}), serde_json::json!({})] {
        let relax = calls(&mut engine, args);
        assert_eq!(
            relax.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["say", "light"]
        );
        assert_eq!(relax[1].1["colour"], "warm");
    }
}

/// A search of three looks (#1685), the desk first.
const SEARCH: &str = r#"
tool = "look_for"
[choice]
name = "place"
about = "Where."
one_of = ["desk", "left", "right"]
default = "desk"
[search]
looks = 3
give_up = "Say kindly you can't see it from here."
[[do]]
body = { mood = "reading", for = "10s" }
light = { colour = "white", for = "10s" }
look = true
say = "Say what you see."
[[do]]
if_choice = ["left"]
body = { mood = "reading", for = "10s", toward = -0.5 }
[[do]]
if_choice = ["right"]
body = { mood = "reading", for = "10s", toward = 0.5 }
"#;

/// The search of three looks, with a `found` the model calls once it sees
/// the thing (#1871).
fn search_with_found() -> String {
    SEARCH
        .replace(
            r#"one_of = ["desk", "left", "right"]"#,
            r#"one_of = ["desk", "left", "right", "found"]"#,
        )
        .replace(
            "give_up = \"Say kindly you can't see it from here.\"\n",
            "give_up = \"Say kindly you can't see it from here.\"\nfound = \"Say where it is.\"\n",
        )
}

/// #1871: the model says it found the thing by calling with `found`. Nothing
/// is looked at again, nothing moves, no look is counted and the light stays:
/// the head stays held on the place it was seen, and the model is told what
/// to say. A look after it is still one of the search's looks.
#[test]
fn a_search_told_found_keeps_its_pose_and_takes_no_look() {
    let program = ToolProgram::with("look", &search_with_found(), &[]);
    let left = r#"{"level":0,"mood":"reading","toward":-0.5}"#;
    let right = r#"{"level":0,"mood":"reading","toward":0.5}"#;
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(program.call("look_for", r#"{"place":"left"}"#)["ok"], true);
    assert!(program.said().iter().any(|pose| pose == left));
    let found = program.call("look_for", r#"{"place":"found"}"#);
    assert_eq!(found["ok"], true, "{found}");
    assert_eq!(found["result"]["next"], "Say where it is.", "{found}");
    assert!(found["result"].get("look").is_none(), "{found}");
    // Still on the left, still lit: nothing given back.
    let held = program.poses(Duration::from_secs(2));
    assert!(
        !held.is_empty() && held.iter().all(|pose| pose == left),
        "{held:?}"
    );
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        Vec::<String>::new()
    );
    // `found` took none of the three looks: the third is still there.
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    assert!(program.said().iter().any(|pose| pose == right));
    let fourth = program.call("look_for", r#"{"place":"left"}"#);
    assert_eq!(fourth["error"], "Say kindly you can't see it from here.");
}

/// The reviewer-lead on #2262 (P2): `found` with no look held is refused,
/// before the search's first look and after someone speaking ended it, so
/// the lamp never says it is looking at a thing it is not.
#[test]
fn a_found_with_no_look_held_is_refused() {
    let program = ToolProgram::with("look", &search_with_found(), &[]);
    let first = program.call("look_for", r#"{"place":"found"}"#);
    assert_eq!(first["ok"], false, "{first}");
    assert_eq!(first["error"], lamp_skills::FOUND_BEFORE_A_LOOK);
    assert!(program.poses(Duration::from_secs(1)).is_empty());
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    program.heard("stop");
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
    let after = program.call("look_for", r#"{"place":"found"}"#);
    assert_eq!(after["ok"], false, "{after}");
    assert_eq!(after["error"], lamp_skills::FOUND_BEFORE_A_LOOK);
}

/// #1871: `found` is told only of a call with the choice `found`, in a
/// search that has one, and a skill says it only with `found` in its
/// choice's `one_of` and in a few words.
#[test]
fn a_searchs_found_is_held_to_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let with = load(&skill_with(dir.path(), "look", &search_with_found())).unwrap();
    let found = serde_json::json!({"place": "found"});
    let left = serde_json::json!({"place": "left"});
    assert_eq!(with.search_found(&found), Some("Say where it is."));
    assert_eq!(with.search_found(&left), None);
    assert_eq!(with.search_found(&serde_json::json!({})), None);
    // The recorded tests' path never takes `found` as a look (#2262, P3 2).
    let mut engine = Engine::new(vec![with.clone()], true);
    assert_eq!(
        engine.tool("look_for", &found, 1_000_000).err().as_deref(),
        Some(lamp_skills::FOUND_BEFORE_A_LOOK)
    );
    let without = load(&skill_with(dir.path(), "plain", SEARCH)).unwrap();
    assert_eq!(without.search_found(&found), None);
    for (number, (from, to, why)) in [
        (
            r#"one_of = ["desk", "left", "right", "found"]"#,
            r#"one_of = ["desk", "left", "right"]"#,
            "one_of names it",
        ),
        (
            "found = \"Say where it is.\"",
            "found = \" \"",
            "at most 256 bytes",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let toml = search_with_found().replace(from, to);
        assert_ne!(toml, search_with_found(), "{from}");
        let error = load(&skill_with(dir.path(), &format!("badfound{number}"), &toml)).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
}

/// #1685: a search's first look is at the desk when the call names no
/// place, each look after it where it is asked, and none past its looks:
/// the model is told to give up kindly and nothing more moves. (A first
/// look that names a place is made there: below, after someone speaks.)
#[test]
fn a_search_looks_at_the_desk_first_then_where_asked_and_no_more_than_its_looks() {
    let program = ToolProgram::with("look", SEARCH, &[]);
    let plain = r#"{"level":0,"mood":"reading"}"#;
    let left = r#"{"level":0,"mood":"reading","toward":-0.5}"#;
    let right = r#"{"level":0,"mood":"reading","toward":0.5}"#;
    // No place named: the desk.
    let first = program.call("look_for", "{}");
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["result"]["look"], true, "{first}");
    assert_eq!(program.colours(1), ["white"]);
    let desk = program.poses(Duration::from_secs(1));
    assert!(
        !desk.is_empty() && desk.iter().all(|pose| pose == plain),
        "{desk:?}"
    );
    assert_eq!(program.call("look_for", r#"{"place":"left"}"#)["ok"], true);
    assert!(program.said().iter().any(|pose| pose == left));
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    assert!(program.said().iter().any(|pose| pose == right));
    // The fourth look is past its three: refused, the model told to give
    // up, and the head left where it was, on the right.
    let fourth = program.call("look_for", r#"{"place":"left"}"#);
    assert_eq!(fourth["ok"], false, "{fourth}");
    assert_eq!(fourth["error"], "Say kindly you can't see it from here.");
    let after = program.poses(Duration::from_secs(2));
    assert!(
        !after.is_empty() && after.iter().all(|pose| pose == right),
        "{after:?}"
    );
    // The light was made once, by the first look.
    assert_eq!(program.colours(0), Vec::<String>::new());
}

/// #3504's piece C, through the running program: a skill that is not core
/// runs only while the owner's yes to its camera is kept, read at each
/// call. Without it the whole call is refused in words the model can say:
/// no pose, no light, no look counted (a `found` after it is still before
/// a look), and no note of a picture. Taken back mid-search, the next call
/// is refused the same way and the head stays where it was, nothing
/// restarted; given again, the one after looks.
#[test]
fn a_skills_picture_waits_for_the_owners_yes_read_at_each_call() {
    picture_waits_for_the_yes(&search_with_found());
}

/// The same in format 2 (#3822's gap 7), where `camera` is the only
/// picture: a search granted `camera` waits for the owner's yes alike.
#[test]
fn a_format_2_skills_picture_waits_for_the_owners_yes_read_at_each_call() {
    picture_waits_for_the_yes(&format!(
        "format = 2\n{}\n[permissions]\nspeak = true\nlight = true\nbody = true\ncamera = true\n",
        search_with_found()
    ));
}

/// Format 2's `look` is presence alone (#3822's gap 7): a skill granted
/// only it hands the model no picture, so its function runs with no yes
/// to the camera kept, and never asks one.
#[test]
fn a_format_2_presence_skill_needs_no_camera_yes() {
    let toml = "format = 2\ntool = \"glow\"\n[[do]]\nlight = { colour = \"white\", for = \"1s\" }\n\
                [permissions]\nlook = true\nlight = true\n";
    let program = ToolProgram::with("glow", toml, &[]);
    let camera = program
        ._dir
        .path()
        .join("state")
        .join(lamp_skills::CAMERA_FILE);
    lamp_skills::keep_names(&camera, &Default::default()).unwrap();
    let skill = load(&program._dir.path().join("skills").join("glow")).unwrap();
    assert!(skill.permissions.look && !skill.permissions.sees_picture());
    assert!(!skill.looks());
    let answer = program.call("glow", "{}");
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(answer["result"].get("look").is_none(), "{answer}");
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(fs::read_to_string(&camera).unwrap(), "");
}

/// A search whose `toml` hands the model the picture: refused whole without
/// the owner's yes, looking with it, refused again once it is taken back.
fn picture_waits_for_the_yes(toml: &str) {
    let program = ToolProgram::with("look", toml, &[]);
    let camera = program
        ._dir
        .path()
        .join("state")
        .join(lamp_skills::CAMERA_FILE);
    let desk = r#"{"level":0,"mood":"reading"}"#;
    let refused = |answer: serde_json::Value| {
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(answer["error"], lamp_skills::CAMERA_NOT_ALLOWED, "{answer}");
    };
    lamp_skills::keep_names(&camera, &Default::default()).unwrap();
    refused(program.call("look_for", "{}"));
    assert_eq!(program.poses(Duration::from_secs(1)), Vec::<String>::new());
    assert_eq!(
        program.colours_within(1, Duration::from_millis(500)),
        Vec::<String>::new()
    );
    let found = program.call("look_for", r#"{"place":"found"}"#);
    assert_eq!(found["error"], lamp_skills::FOUND_BEFORE_A_LOOK, "{found}");

    lamp_skills::keep_names(&camera, &["look".to_owned()].into()).unwrap();
    let first = program.call("look_for", "{}");
    assert_eq!(first["result"]["look"], true, "{first}");
    assert_eq!(program.colours(1), ["white"]);
    lamp_skills::keep_names(&camera, &Default::default()).unwrap();
    refused(program.call("look_for", r#"{"place":"right"}"#));
    let held = program.poses(Duration::from_secs(1));
    assert!(
        !held.is_empty() && held.iter().all(|pose| pose == desk),
        "{held:?}"
    );
    lamp_skills::keep_names(&camera, &["look".to_owned()].into()).unwrap();
    let again = program.call("look_for", r#"{"place":"left"}"#);
    assert_eq!(again["result"]["look"], true, "{again}");
}

/// #1685: someone speaking ends a search within a fifth of a second: its
/// pose let go, so the head comes back up, and the light given back. The
/// next ask is a new search, its first look where it is asked: "try the
/// left" mid-search looks to the left, not at the desk again (the peer
/// read on #1766).
#[test]
fn someone_speaking_ends_a_search_its_pose_and_its_light() {
    let mut program = ToolProgram::with("look", SEARCH, &[]);
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    let held = program.poses(Duration::from_secs(1));
    assert!(!held.is_empty(), "{held:?}");
    program
        .voice
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Listening,
            },
        )
        .unwrap();
    program.heard("try the left");
    program.clock.skip(Duration::from_millis(300));
    // Given back well before the search's ten seconds.
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
    let _before = program.said();
    assert_eq!(program.poses(Duration::from_secs(3)), Vec::<String>::new());
    // The voice resting again, "try the left": a new search, on the left.
    program
        .voice
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Resting,
            },
        )
        .unwrap();
    // The ended run said done to the program's loop meanwhile.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(program.call("look_for", r#"{"place":"left"}"#)["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    // Its steps' poses in order, the turned one last, which the body
    // keeps: never the desk alone.
    let again = program.said();
    assert_eq!(
        again.last().map(String::as_str),
        Some(r#"{"level":0,"mood":"reading","toward":-0.5}"#),
        "{again:?}"
    );
}

/// #1871 (Fifth's row 3 on lamp-52e6): a line of office noise, the voice
/// listening and 0 words heard, ended a search after its first look. Now
/// only words end it: the voice listening to a line with none goes on, the
/// pose held and the light kept; words then end it as before.
#[test]
fn a_line_with_no_words_does_not_end_a_search() {
    let mut program = ToolProgram::with("look", SEARCH, &[]);
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    let held = program.poses(Duration::from_secs(1));
    assert!(!held.is_empty(), "{held:?}");
    program
        .voice
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Listening,
            },
        )
        .unwrap();
    program.heard("");
    program.heard(" ... ");
    program.clock.skip(Duration::from_millis(300));
    // Still looking: no light given back, and the pose still said.
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        Vec::<String>::new()
    );
    assert!(!program.poses(Duration::from_secs(1)).is_empty());
    // Words end it.
    program.heard("stop");
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
}

/// lamp-c0a4 (#1871, 21 Oct): the voice started again during a search's
/// life, numbering its turns from 1, while lamp-skills ran on. A person's
/// words of that new boot end the search, though their turn number is
/// lower than the one that asked.
#[test]
fn words_after_the_voice_starts_again_end_a_search() {
    let program = ToolProgram::with("look", SEARCH, &[]);
    program.heard_in("lamp, can you look for my keys", Some(7));
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert!(!program.poses(Duration::from_secs(1)).is_empty());
    program.restart_voice();
    program.heard_in("never mind", Some(1));
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
}

/// The reviewer on #2179: on Live the last pieces of the line that asked
/// for the search can be published after the call. Words of the asking turn
/// do not end the search; words of a later turn do.
#[test]
fn the_asking_lines_late_words_do_not_end_its_search() {
    let program = ToolProgram::with("look", SEARCH, &[]);
    program.heard_in("lamp, can you look", Some(4));
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    let held = program.poses(Duration::from_secs(1));
    assert!(!held.is_empty(), "{held:?}");
    program.heard_in("lamp, can you look for my keys?", Some(4));
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        Vec::<String>::new()
    );
    assert!(!program.poses(Duration::from_secs(1)).is_empty());
    program.heard_in("found them", Some(5));
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
}

/// #1685: the lamp paused ends a search as someone speaking does: its pose
/// let go within a fifth of a second and its light given back, well before
/// its ten seconds (the peer read on #1766).
#[test]
fn a_pause_ends_a_search_its_pose_and_its_light() {
    let program = ToolProgram::with("look", SEARCH, &[]);
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    let held = program.poses(Duration::from_secs(1));
    assert!(!held.is_empty(), "{held:?}");
    let bus = Bus::new(program._dir.path().join("bus")).unwrap();
    let mut pause = bus
        .publisher_declared(
            lamp_msgs::Pause::TOPIC,
            &lamp_msgs::Pause::declaration(),
            "voice",
        )
        .unwrap();
    pause
        .publish_json(1, &lamp_msgs::Pause { paused: true })
        .unwrap();
    program.clock.skip(Duration::from_millis(300));
    assert_eq!(
        program.colours_within(1, Duration::from_millis(600)),
        ["blue"]
    );
    let _before = program.said();
    assert_eq!(program.poses(Duration::from_secs(3)), Vec::<String>::new());
}

/// #1685: a search's looks as the loader holds them: in a skill a person
/// starts by its tool, with a look and a choice with a default; a few looks
/// and words to give up with. Its next look's arguments: as asked, the
/// default first when none is named, then none.
#[test]
fn a_search_is_held_to_its_rules_and_its_looks_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let search = load(&skill_with(dir.path(), "look", SEARCH)).unwrap();
    let left = serde_json::json!({"place": "left"});
    // A place named is looked at, even first; none named, the desk.
    assert_eq!(search.search_look(&left, 0).unwrap(), left);
    assert_eq!(
        search.search_look(&serde_json::json!({}), 0).unwrap(),
        serde_json::json!({"place": "desk"})
    );
    assert_eq!(search.search_look(&left, 1).unwrap(), left);
    assert_eq!(search.search_look(&left, 2).unwrap(), left);
    assert_eq!(
        search.search_look(&left, 3).unwrap_err(),
        "Say kindly you can't see it from here."
    );
    // Its poses end when someone speaks; another skill's do not.
    let poses = |skill: &lamp_skills::Skill| -> Vec<serde_json::Value> {
        let mut engine = Engine::new(vec![skill.clone()], true);
        engine
            .tool(skill.tool.as_deref().unwrap(), &left, 1_000_000)
            .unwrap()
            .calls
            .iter()
            .map(Call::named)
            .filter(|(name, _)| *name == "body.mood")
            .map(|(_, args)| args)
            .collect()
    };
    assert!(
        poses(&search)
            .iter()
            .all(|args| args["until_spoken"] == true)
    );
    let point = load(&skill_with(
        dir.path(),
        "point",
        &SEARCH.replace(
            "[search]\nlooks = 3\ngive_up = \"Say kindly you can't see it from here.\"\n",
            "",
        ),
    ))
    .unwrap();
    assert!(
        poses(&point)
            .iter()
            .all(|args| args.get("until_spoken").is_none())
    );
    assert_eq!(point.search_look(&left, 9).unwrap(), left);
    for (number, (from, to, why)) in [
        ("tool = \"look_for\"", "tool = \"look_for\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n[ask]\npolicy = \"hello\"", "started by its tool alone"),
        ("look = true\n", "", "with look = true"),
        ("default = \"desk\"\n", "", "with a default"),
        ("looks = 3", "looks = 0", "1 to 8"),
        ("looks = 3", "looks = 9", "1 to 8"),
        ("give_up = \"Say kindly you can't see it from here.\"", "give_up = \" \"", "at most 256 bytes"),
    ]
    .into_iter()
    .enumerate()
    {
        let toml = SEARCH.replace(from, to);
        assert_ne!(toml, SEARCH, "{from}");
        let error = load(&skill_with(dir.path(), &format!("bad{number}"), &toml)).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
}

/// #2823: a search's note and walk on the second voice route are its
/// skill's file's, as the tools file gives them to the voice: look-for-
/// things' places in its order, and where each look's turn says it looked.
/// A walk is held to its choice's places, each once, with a note and words
/// for each of its places and its default.
#[test]
fn a_searchs_note_and_walk_are_its_files_and_go_in_the_tools_file() {
    let look = load(&skills_root().join("look-for-things")).unwrap();
    let file = tools_file(std::slice::from_ref(&look));
    let search = &file["searches"]["look_for"];
    assert_eq!(
        search["walk"],
        serde_json::json!(["left", "right", "far_left", "far_right", "desk"])
    );
    assert_eq!(search["default"], "desk");
    assert_eq!(search["looked"]["far_left"], "far to the left");
    assert_eq!(search["looked"]["desk"], "at the desk");
    assert!(
        search["note"]
            .as_str()
            .unwrap()
            .starts_with("Not found yet? Call look_for with the next place")
    );
    // A search with no note gives the voice nothing to read.
    let dir = tempfile::tempdir().unwrap();
    let plain = load(&skill_with(dir.path(), "plain", SEARCH)).unwrap();
    assert!(
        tools_file(std::slice::from_ref(&plain))
            .get("searches")
            .is_none()
    );
    let walked = SEARCH.replace(
        "give_up = \"Say kindly you can't see it from here.\"\n",
        "give_up = \"Say kindly you can't see it from here.\"\nnote = \"Look on.\"\nwalk = [\"left\", \"right\"]\nlooked = { desk = \"at the desk\", left = \"to the left\", right = \"to the right\" }\n",
    );
    load(&skill_with(dir.path(), "walked", &walked)).unwrap();
    for (number, (from, to, why)) in [
        ("note = \"Look on.\"\n", "", "a note with it"),
        (
            "note = \"Look on.\"",
            "note = \" \"",
            "note is what the model is told",
        ),
        (
            "[\"left\", \"right\"]",
            "[\"left\", \"left\"]",
            "each place once",
        ),
        (
            "[\"left\", \"right\"]",
            "[\"left\", \"up\"]",
            "each place once",
        ),
        ("desk = \"at the desk\", ", "", "its walk and its default"),
        (
            "right = \"to the right\"",
            "right = \"\"",
            "looked says a place",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let toml = walked.replace(from, to);
        assert_ne!(toml, walked, "{from}");
        let error = load(&skill_with(dir.path(), &format!("walk{number}"), &toml)).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
}

/// #1685: a look made late in a search holds its pose past the run's own
/// end; someone speaking then still lets it go within a fifth of a second,
/// by the pose's own look at the voice.
#[test]
fn a_searchs_pose_held_past_its_run_still_ends_when_someone_speaks() {
    a_searchs_pose_held_past_its_run_ends(false);
}

/// The same with the lamp paused (the peer read on #1766).
#[test]
fn a_searchs_pose_held_past_its_run_still_ends_when_the_lamp_is_paused() {
    a_searchs_pose_held_past_its_run_ends(true);
}

fn a_searchs_pose_held_past_its_run_ends(paused: bool) {
    // The windows whose poses are not counted are skipped at once and read
    // after, not stepped a second at a time with a read each (#1806): the
    // desk's eight seconds only put the second look late, and a hold that
    // was not let go would show in a skip of three seconds as in steps. The
    // held window is stepped, a pose a second as the lamp sends them.
    let skipped = |program: &ToolProgram, window: Duration| {
        program.clock.skip(window);
        program.said()
    };
    let mut program = ToolProgram::with("look", SEARCH, &[]);
    let right = r#"{"level":0,"mood":"reading","toward":0.5}"#;
    assert_eq!(program.call("look_for", "{}")["ok"], true);
    assert_eq!(program.colours(1), ["white"]);
    let _desk = skipped(&program, Duration::from_secs(8));
    assert_eq!(program.call("look_for", r#"{"place":"right"}"#)["ok"], true);
    // The run's ten seconds end: its light given back, the right still held.
    let held = program.poses(Duration::from_secs(3));
    assert_eq!(program.colours(1), ["blue"]);
    assert!(
        held.iter().filter(|pose| *pose == right).count() >= 2,
        "{held:?}"
    );
    if paused {
        let bus = Bus::new(program._dir.path().join("bus")).unwrap();
        bus.publisher_declared(
            lamp_msgs::Pause::TOPIC,
            &lamp_msgs::Pause::declaration(),
            "voice",
        )
        .unwrap()
        .publish_json(1, &lamp_msgs::Pause { paused: true })
        .unwrap();
    } else {
        program
            .voice
            .publish_json(
                1,
                &VoiceState {
                    state: lamp_msgs::Voice::Listening,
                },
            )
            .unwrap();
        program.heard("found them");
    }
    program.clock.skip(Duration::from_millis(300));
    let _before = program.said();
    assert_eq!(
        skipped(&program, Duration::from_secs(3)),
        Vec::<String>::new()
    );
}

/// The first tier of #1684's design as a trigger: PM2.5 up at least 100
/// within 3 minutes, to above 150, both for 30 s through a 10 s gap; once a
/// spell, again only after 10 minutes under 150, and `cooldown` (30 minutes
/// in the design) when given.
fn smoky(dir: &Path, name: &str, cooldown: &str) -> PathBuf {
    skill_with(
        dir,
        name,
        &format!(
            r#"
needs = ["air", "voice"]
[trigger]
topic = "air/state"
field = "pm2_5"
above = 150
rise = {{ by = 100, within = "3m" }}
for = "30s"
gap = "10s"
rearm = {{ below = 150, for = "10m" }}
{cooldown}
[ask]
policy = "nudge"
[[do]]
say = {{ text = "The air near me just got smoky. If something's burning, please check it.", priority = 8, expires = "2m" }}
"#
        ),
    )
}

/// A reading of `air/state` every 5 s from `from` up to `to` seconds, its
/// PM2.5 what `pm` gives at each second: a number, or `None` for a reading
/// the sensor does not know (`null`, as `lamp-air` sends it).
fn air_from(
    from: u64,
    to: u64,
    pm: impl Fn(u64) -> Option<f64>,
) -> Vec<(u64, &'static str, String)> {
    (from..to)
        .step_by(5)
        .map(|at| {
            let pm = pm(at).map_or("null".to_owned(), |pm| pm.to_string());
            (
                at,
                "air/state",
                format!(r#"{{"pm2_5":{pm},"feel":"fine"}}"#),
            )
        })
        .collect()
}

/// The seconds at which `skill` ran on `readings`.
fn air_runs(skill: &Path, readings: &[(u64, &'static str, String)]) -> Vec<u64> {
    let messages: Vec<(u64, &str, &str)> = readings
        .iter()
        .map(|(at, topic, payload)| (*at, *topic, payload.as_str()))
        .collect();
    runs_at(skill, &messages)
        .into_iter()
        .map(|(at, _)| at)
        .collect()
}

/// #1684 (a): a rise holds where a level alone can't tell smoke from a
/// city's air. A sharp rise speaks once, after its hold; a slow climb to the
/// same level never; noise around the level and a short puff never.
#[test]
fn a_rise_fires_on_a_sharp_climb_and_never_on_a_slow_one_or_noise() {
    let dir = tempfile::tempdir().unwrap();
    let skill = smoky(dir.path(), "smoky-air", "cooldown = \"30m\"");
    // 80 for 5 minutes, then 400: the rise holds from 300 s, and its 30 s
    // hold is over at 330 s. Once, though it stays smoky for 15 minutes.
    let sharp = air_from(0, 1_200, |at| Some(if at < 300 { 80.0 } else { 400.0 }));
    assert_eq!(air_runs(&skill, &sharp), [330]);
    // The design's first lamp case: 80, then up to 400 within 90 s. It
    // passes 180 (100 over 80) at 330 s, and its hold ends at 360 s.
    let ramp = air_from(0, 900, |at| {
        Some(match at {
            ..300 => 80.0,
            300..390 => 80.0 + 320.0 * (at - 300) as f64 / 90.0,
            _ => 400.0,
        })
    });
    assert_eq!(air_runs(&skill, &ramp), [360]);
    // The design's slow case: 80 to 300 over 30 minutes is 22 in any 3
    // minutes. It passes the level and stays there, and nothing is said.
    let slow = air_from(0, 3_600, |at| {
        Some(80.0 + 220.0 * (at.min(1_800)) as f64 / 1_800.0)
    });
    assert!(air_runs(&skill, &slow).is_empty());
    // Haze already above the level, noisy by 40 between readings: no rise.
    let noisy = air_from(0, 3_600, |at| {
        Some(if at % 10 == 0 { 130.0 } else { 170.0 })
    });
    assert!(air_runs(&skill, &noisy).is_empty());
    // A match struck by the base: 300 for 15 s in an office's 100, three
    // times 5 minutes apart. Each rises past both lines, none for 30 s.
    let puffs = air_from(0, 1_200, |at| {
        Some(if at >= 300 && at % 300 < 15 {
            300.0
        } else {
            100.0
        })
    });
    assert!(air_runs(&skill, &puffs).is_empty());
    // A rise of 100 that stays under the level, 40 to 140: no smoke.
    let under = air_from(0, 900, |at| Some(if at < 300 { 40.0 } else { 140.0 }));
    assert!(air_runs(&skill, &under).is_empty());
}

/// #1684 (a): a rise needs readings in the while before it. A sensor that
/// was silent, or knew no PM2.5, for longer than the while gives nothing to
/// compare its first readings with, so coming back high is no rise; a gap
/// shorter than the while still is one.
#[test]
fn a_rise_after_a_gap_in_readings_or_a_dropout_is_not_one() {
    let dir = tempfile::tempdir().unwrap();
    let skill = smoky(dir.path(), "smoky-air", "cooldown = \"30m\"");
    // 80, then nothing for 5 minutes, then 400 for 10.
    let mut silent = air_from(0, 300, |_| Some(80.0));
    silent.extend(air_from(600, 1_200, |_| Some(400.0)));
    assert!(air_runs(&skill, &silent).is_empty());
    // 80, then 5 minutes of readings with no PM2.5 (null), then 400.
    let unknown = air_from(0, 1_200, |at| match at {
        ..300 => Some(80.0),
        300..600 => None,
        _ => Some(400.0),
    });
    assert!(air_runs(&skill, &unknown).is_empty());
    // A reading with no PM2.5 in the middle of a rise is passed over, and
    // neither breaks its hold nor counts as one: the rise at 300 s still
    // speaks at 330 s, its hold counted through the dropouts.
    let dropouts = air_from(0, 900, |at| match at {
        ..300 => Some(80.0),
        310 | 320 => None,
        _ => Some(400.0),
    });
    assert_eq!(air_runs(&skill, &dropouts), [330]);
    // Silent for a minute, under the 3-minute while: 80 is still in it,
    // and the rise is a rise.
    let mut short = air_from(0, 300, |_| Some(80.0));
    short.extend(air_from(360, 900, |_| Some(400.0)));
    assert_eq!(air_runs(&skill, &short), [390]);
}

/// #1684 (a): once a spell. A second rise before the field has stayed under
/// 150 for 10 minutes is not spoken, however sharp; one after is, unless
/// the cooldown still holds.
#[test]
fn a_rise_rearms_only_after_its_line_and_its_cooldown() {
    let dir = tempfile::tempdir().unwrap();
    let pm = |at: u64| {
        Some(match at {
            ..300 => 80.0,
            300..600 => 400.0,
            // 5 minutes under 150: not enough.
            600..900 => 100.0,
            900..1_000 => 400.0,
            // 11 minutes and more under 150: armed again at 1,600 s.
            1_000..1_700 => 100.0,
            _ => 400.0,
        })
    };
    let readings = air_from(0, 2_400, pm);
    let without = smoky(dir.path(), "smoky-air", "");
    assert_eq!(air_runs(&without, &readings), [330, 1_730]);
    // The design's 30 minutes from the first: the third rise is in them.
    let cooled = smoky(
        &dir.path().join("cooled"),
        "smoky-air",
        "cooldown = \"30m\"",
    );
    assert_eq!(air_runs(&cooled, &readings), [330]);
    // The rise at 1,700 s, held back by the cooldown, is spent as one that
    // ran: the line is waited for again, and the next rise after it speaks.
    let later = air_from(0, 3_000, |at| match at {
        ..1_800 => pm(at),
        1_800..2_500 => Some(100.0),
        _ => Some(400.0),
    });
    assert_eq!(air_runs(&cooled, &later), [330, 2_530]);
}

/// #1684 (a): the readings a rise compares with begin again at a reload,
/// and the Policy's late answer finds the rise as its newest reading had it.
#[test]
fn a_rise_begins_again_at_a_reload_and_is_asked_again_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let skill = smoky(dir.path(), "smoky-air", "cooldown = \"30m\"");
    let air = |pm: f64| format!(r#"{{"pm2_5":{pm},"feel":"fine"}}"#);
    let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
    for at in (0..300).step_by(5) {
        assert!(
            engine
                .observe("air/state", at * 1_000_000, air(80.0).as_bytes(), None)
                .is_empty()
        );
    }
    assert!(engine.replace(vec![load(&skill).unwrap()]).is_empty());
    for at in (300..900).step_by(5) {
        let runs = engine.observe("air/state", at * 1_000_000, air(400.0).as_bytes(), None);
        assert!(runs.is_empty(), "at {at} s: {runs:?}");
    }
    let mut engine = Engine::new(vec![load(&skill).unwrap()], false).asking_the_policy();
    let mut asked = None;
    for at in (0..335).step_by(5) {
        let pm = if at < 300 { 80.0 } else { 400.0 };
        asked = asked.or(engine
            .observe("air/state", at * 1_000_000, air(pm).as_bytes(), None)
            .pop());
    }
    let run = asked.expect("asked at 330 s");
    assert!(run.ask.is_some());
    assert!(engine.still(&run, 331_000_000).is_some());
    // Three minutes of 400 later the rise is over, though the level holds:
    // an answer that came only then would say nothing.
    for at in (335..520).step_by(5) {
        engine.observe("air/state", at * 1_000_000, air(400.0).as_bytes(), None);
    }
    assert_eq!(engine.still(&run, 520_000_000), None);
}

/// #1684 (b) and (c): a say written as a table is the skill's own words as
/// written (`text`) or a note (`note`), at a priority up to 8 and spent after
/// its `expires`; what it can't be is refused with why.
#[test]
fn a_say_table_is_exact_words_or_a_note_at_its_priority() {
    let dir = tempfile::tempdir().unwrap();
    let skill = smoky(dir.path(), "smoky-air", "");
    let mut engine = Engine::new(vec![load(&skill).unwrap()], true);
    let mut calls = Vec::new();
    for at in (0..335).step_by(5) {
        let pm = if at < 300 { 80 } else { 400 };
        let payload = format!(r#"{{"pm2_5":{pm}}}"#);
        for run in engine.observe("air/state", at * 1_000_000, payload.as_bytes(), None) {
            calls.extend(run.calls);
        }
    }
    assert_eq!(calls.len(), 1, "{calls:?}");
    let (name, args) = calls[0].named();
    assert_eq!(name, "say");
    assert_eq!(
        args,
        serde_json::json!({
            "text": "The air near me just got smoky. If something's burning, please check it.",
            "priority": 8,
            "expires_ms": 120_000,
        })
    );
    // A note at its own priority, and the defaults: 5 and 30 s.
    let note = skill_with(
        dir.path(),
        "noted",
        "[trigger]\ntopic = \"humans/faces/tracked\"\nwhen = \"appears\"\n[ask]\npolicy = \"hello\"\n\
         [[do]]\nsay = { note = \"Greet them.\" }\n",
    );
    let runs = runs_at(&note, &[(0, Faces::TOPIC, NOBODY), (5, Faces::TOPIC, FACE)]);
    assert_eq!(
        runs[0].1[0].named().1,
        serde_json::json!({"note": "Greet them.", "priority": 5, "expires_ms": 30_000})
    );
    for (say, why) in [
        (
            "{ text = \"Smoke.\", priority = 9 }",
            "0 to 8: 9 is the voice's own",
        ),
        ("{ text = \"Smoke.\", priority = -1 }", "0 to 8"),
        (
            "{ text = \"Smoke.\", note = \"Smoke.\" }",
            "one of text or note",
        ),
        ("{ priority = 8 }", "one of text or note"),
        (
            "{ text = \"Smoke.\", loud = true }",
            "say.loud is not known",
        ),
        ("{ text = \"\" }", "1 to 900 bytes"),
        ("{ text = \"Smoke.\\nFire.\" }", "no control characters"),
        ("{ text = 5 }", "1 to 900 bytes"),
        ("{ text = \"Smoke.\", expires = \"500ms\" }", "1s to 1h"),
        ("{ text = \"Smoke.\", expires = \"2h\" }", "1s to 1h"),
        ("{ text = \"Smoke.\", expires = 120 }", "a duration"),
        (
            "{ from = \"schedule\", priority = 9 }",
            "from and nothing else",
        ),
    ] {
        let skill = skill_with(
            dir.path(),
            "refused",
            &format!(
                "[trigger]\ntopic = \"humans/faces/tracked\"\n[ask]\npolicy = \"hello\"\n[[do]]\nsay = {say}\n"
            ),
        );
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{say}: {error}");
    }
    let long = format!("{{ text = \"{}\" }}", "a".repeat(901));
    let skill = skill_with(
        dir.path(),
        "refused",
        &format!(
            "[trigger]\ntopic = \"humans/faces/tracked\"\n[ask]\npolicy = \"hello\"\n[[do]]\nsay = {long}\n"
        ),
    );
    assert!(load(&skill).unwrap_err().contains("1 to 900 bytes"));
    // A tool's say is the note for the model's answer, in its own turn.
    let tool = skill_with(
        dir.path(),
        "refused",
        "tool = \"smoke\"\n[[do]]\nsay = { text = \"Smoke.\" }\n",
    );
    assert!(load(&tool).unwrap_err().contains("in a skill with a tool"));
}

/// #1684 (a): what a rise can't be is refused with why.
#[test]
fn the_loader_refuses_a_rise_it_cannot_judge() {
    let dir = tempfile::tempdir().unwrap();
    for (trigger, why) in [
        ("rise = { by = 100, within = \"3m\" }", "rise is of a field"),
        (
            "field = \"pm2_5\"\nequals = 5\nrise = { by = 100, within = \"3m\" }",
            "not with equals, below or each",
        ),
        (
            "field = \"pm2_5\"\nbelow = 5\nrise = { by = 100, within = \"3m\" }",
            "not with equals, below or each",
        ),
        (
            "field = \"pm2_5\"\nrise = { by = 0, within = \"3m\" }",
            "above 0",
        ),
        (
            "field = \"pm2_5\"\nrise = { by = -5, within = \"3m\" }",
            "above 0",
        ),
        (
            "field = \"pm2_5\"\nrise = { by = 100, within = \"500ms\" }",
            "1s to 1h",
        ),
        (
            "field = \"pm2_5\"\nrise = { by = 100, within = \"2h\" }",
            "1s to 1h",
        ),
        (
            "field = \"pm2_5\"\nrise = { by = 100, within = \"3 min\" }",
            "not a duration",
        ),
        ("field = \"pm2_5\"\nrise = { by = 100 }", "missing field"),
        (
            "field = \"pm2_5\"\nrise = { by = 100, within = \"3m\", from = 80 }",
            "unknown field",
        ),
    ] {
        let skill = skill_with(
            dir.path(),
            "risen",
            &format!(
                "[trigger]\ntopic = \"air/state\"\n{trigger}\n[ask]\npolicy = \"nudge\"\n[[do]]\nsay = \"Smoke.\"\n"
            ),
        );
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{trigger}: {error}");
    }
    // A rise alone, with no level of its own, holds on any number.
    let skill = skill_with(
        dir.path(),
        "risen",
        "[trigger]\ntopic = \"air/state\"\nfield = \"pm2_5\"\nrise = { by = 50, within = \"1m\" }\n\
         [ask]\npolicy = \"nudge\"\n[[do]]\nsay = \"Smoke.\"\n",
    );
    let readings = air_from(0, 300, |at| Some(if at < 120 { 10.0 } else { 70.0 }));
    assert_eq!(air_runs(&skill, &readings)[0], 120);
}

/// #1684 (b): exact words reach the voice's say service as they are written,
/// as its `text`, byte for byte, with the say's priority and expiry; and
/// what is made with them comes with its `begun`, as for a note.
#[test]
fn exact_words_reach_the_voice_unchanged_at_their_priority() {
    const WORDS: &str = "The air near me just got smoky. If something's burning, please check it. \
                         \u{201c}PM2.5\u{201d} 400 \u{b5}g/m\u{b3} \\ \"quoted\"";
    let skill = format!(
        "[trigger]\ntopic = \"humans/faces/tracked\"\nwhen = \"appears\"\n[ask]\npolicy = \"hello\"\n\
         [[do]]\nlight = {{ colour = \"warm\" }}\nsay = {{ text = '''{WORDS}''', priority = 8, expires = \"2m\" }}\n"
    );
    let seen = the_program_with(
        &skill,
        true,
        &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
        3,
        1,
        4,
    );
    let asked: serde_json::Value = serde_json::from_str(seen.asked.as_deref().unwrap()).unwrap();
    assert_eq!(asked["text"].as_str(), Some(WORDS));
    assert_eq!(asked["priority"], 8);
    assert_eq!(asked["expires_in_ms"], 120_000);
    assert_eq!(asked["skill"], "hello");
    assert!(asked.get("note").is_none(), "{asked}");
    // #5999: a made skill's words are no fixed line: they stay a `text` the
    // voice says through its turn, translated and kept in the thread, never
    // its exact path.
    assert!(asked.get("exact").is_none(), "{asked}");
    let done = &seen.events[3].why;
    assert!(done.contains("light warm: done"), "{done}");
    assert!(done.contains("say: spoken"), "{done}");
    assert!(done.contains("light given back to on blue at 3"), "{done}");
}

/// #5999: the skills' word-for-word lines (Smoky air's, Dusty air's and each
/// of Head pat's) reach the voice as its exact words (`exact: true`), which
/// the voice takes as a line said as written, never a chat turn the model
/// may decline or reword; and each is one of the voice's fixed lines, so it
/// is said in the owner's language and kept in the thread as the lamp's.
#[test]
fn the_skills_word_for_word_lines_reach_the_voice_as_exact_fixed_lines() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let (mut exact_asks, mut fixed_lines) = (0, 0);
    for name in ["smoky-air", "dusty-air", "head-pat"] {
        let file: toml::Table =
            toml::from_str(&fs::read_to_string(root.join(name).join("skill.toml")).unwrap())
                .unwrap();
        let say = file["do"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|step| step.get("say"))
            .and_then(toml::Value::as_table)
            .unwrap_or_else(|| panic!("{name} says a table"))
            .clone();
        let lines: Vec<String> = match &say["text"] {
            toml::Value::String(line) => vec![line.clone()],
            toml::Value::Array(lines) => lines
                .iter()
                .map(|line| line.as_str().unwrap().to_owned())
                .collect(),
            other => panic!("{name}: {other:?}"),
        };
        let quoted: Vec<String> = lines.iter().map(|line| format!("'''{line}'''")).collect();
        let mut table = match quoted.as_slice() {
            [one] => format!("text = {one}"),
            many => format!("text = [{}]", many.join(", ")),
        };
        if let Some(priority) = say.get("priority").and_then(toml::Value::as_integer) {
            table.push_str(&format!(", priority = {priority}"));
        }
        if let Some(expires) = say.get("expires").and_then(toml::Value::as_str) {
            table.push_str(&format!(", expires = \"{expires}\""));
        }
        let skill = format!(
            "[trigger]\ntopic = \"humans/faces/tracked\"\nwhen = \"appears\"\n[ask]\npolicy = \"hello\"\n\
             [[do]]\nsay = {{ {table} }}\n"
        );
        let seen = the_program_with(
            &skill,
            true,
            &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
            3,
            1,
            4,
        );
        let wire = seen
            .asked
            .unwrap_or_else(|| panic!("{name}: nothing asked"));
        let asked: serde_json::Value = serde_json::from_str(&wire).unwrap();
        let text = asked["text"].as_str().unwrap_or_default();
        assert!(lines.iter().any(|line| line == text), "{name}: {asked}");
        assert!(asked.get("note").is_none(), "{name}: {asked}");
        // It still waits for the room's quiet its priority buys, as a say.
        assert_eq!(asked["quiet"], true, "{name}: {asked}");
        // The voice's own reading of the ask: the exact path, no chat turn.
        let request = lamp_voice::say::parse_from(&wire, lamp_voice::say::Caller::Other).unwrap();
        if asked["exact"] == true
            && request.words == lamp_voice::say::Words::Exact(text.into())
            && request.quiet
            && request.words.turn().is_none()
        {
            exact_asks += 1;
        }
        fixed_lines += lines
            .iter()
            .filter(|line| lamp_voice::language::is_fixed(line))
            .count();
    }
    assert_eq!((exact_asks, fixed_lines), (3, 9));
}

/// A nudge started by a stuffy room, as the nudges' limits are tested with
/// (#1685): `top` is the limits, `trigger` added to the trigger.
fn nudge_skill(dir: &Path, name: &str, top: &str, trigger: &str) -> lamp_skills::Skill {
    load(&skill_with(
        dir,
        name,
        &format!(
            "{top}\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n{trigger}\n[ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ colour = \"warm\", for = \"5s\" }}\n"
        ),
    ))
    .unwrap()
}

/// Once each stuffy spell: a chance had is spent until the air is good
/// again for ten minutes, as Stuffy air's.
const ONCE: &str = "rearm = { below = 1000, for = \"10m\" }";

/// The skills a stuffy-room reading at `at_ms` starts.
fn stuffy(engine: &mut Engine, at_ms: u64) -> Vec<String> {
    engine
        .observe("air/indoor", at_ms * 1_000, br#"{"co2":1200}"#, None)
        .into_iter()
        .filter(|run| !run.calls.is_empty())
        .map(|run| run.skill)
        .collect()
}

/// #1685: `most_a_day` lets a skill start itself that many times a local
/// day, counted from the local date with the time known: after midnight it
/// may again.
#[test]
fn most_a_day_lets_a_skill_start_itself_that_often_a_local_day() {
    let dir = tempfile::tempdir().unwrap();
    let skill = nudge_skill(dir.path(), "sip", "most_a_day = 2", "");
    assert_eq!(skill.most_a_day, Some(2));
    let mut engine = Engine::new(vec![skill], true);
    // 23:59:57 local (UTC+7) at 0 s.
    engine.clock(420, 0, 1_792_429_197_000);
    let runs: Vec<usize> = (0..6)
        .map(|at| stuffy(&mut engine, at * 1_000).len())
        .collect();
    // 23:59:57 and :58, not :59; 00:00:00 and :01 again, not :02.
    assert_eq!(runs, [1, 1, 0, 1, 1, 0]);
}

/// #1685: `[active]` lets a skill start itself only between its hours. A
/// chance outside them is kept, as in the quiet hours, and taken at the
/// trigger's first message once they begin; with the local time not known,
/// never.
#[test]
fn an_active_window_starts_a_skill_only_between_its_hours() {
    let dir = tempfile::tempdir().unwrap();
    let skill = || {
        nudge_skill(
            dir.path(),
            "sip",
            "[active]\nfrom = \"10:00\"\nto = \"17:00\"",
            ONCE,
        )
    };
    // 09:59:58 local at 0 s.
    let mut engine = Engine::new(vec![skill()], true);
    engine.clock(0, 0, 1_792_403_998_000);
    let runs: Vec<usize> = (0..4)
        .map(|at| stuffy(&mut engine, at * 1_000).len())
        .collect();
    assert_eq!(runs, [0, 0, 1, 0]);
    // 16:59:59 local at 0 s: none at 17:00 on.
    let mut evening = Engine::new(vec![skill()], true);
    evening.clock(0, 0, 1_792_429_199_000);
    let runs: Vec<usize> = (1..4)
        .map(|at| stuffy(&mut evening, at * 1_000).len())
        .collect();
    assert_eq!(runs, [0, 0, 0]);
    let mut unknown = Engine::new(vec![skill()], true);
    assert!((0..4).all(|at| stuffy(&mut unknown, at * 1_000).is_empty()));
}

/// #1685: a `[budget]` is shared by its group: its runs an hour between
/// them, the smallest `per_hour` a member names. The second's chance is
/// kept, and taken once the hour since the first has passed. A skill in no
/// group is not held back.
#[test]
fn a_shared_budget_gives_its_group_its_runs_an_hour_between_them() {
    let dir = tempfile::tempdir().unwrap();
    let first = nudge_skill(
        dir.path(),
        "sip",
        "[budget]\ngroup = \"nudges\"\nper_hour = 1",
        ONCE,
    );
    let second = nudge_skill(
        dir.path(),
        "eyes",
        "[budget]\ngroup = \"nudges\"\nper_hour = 2",
        ONCE,
    );
    assert_eq!(second.budget, Some(("nudges".to_owned(), 2)));
    let alone = nudge_skill(dir.path(), "other", "", ONCE);
    let mut engine = Engine::new(vec![first, second, alone], true);
    assert_eq!(stuffy(&mut engine, 0), ["sip", "other"]);
    assert!(stuffy(&mut engine, 1_800_000).is_empty());
    assert!(stuffy(&mut engine, 3_599_999).is_empty());
    assert_eq!(stuffy(&mut engine, 3_600_000), ["eyes"]);
    // Two an hour between two that both say two.
    let two = |name: &str| {
        nudge_skill(
            dir.path(),
            name,
            "[budget]\ngroup = \"breaks\"\nper_hour = 2",
            ONCE,
        )
    };
    let mut engine = Engine::new(vec![two("a"), two("b"), two("c")], true);
    assert_eq!(stuffy(&mut engine, 0), ["a", "b"]);
    assert!(stuffy(&mut engine, 60_000).is_empty());
}

/// Quiet focus's shape: a trigger no step names makes nothing, so it takes
/// none of its group's hour and is not held back by it; the word that
/// `follows` it is the nudge, counted and held back as one. A word after a
/// trigger that has steps (Sit back's warm word) is still not counted
/// (`sit-back`'s cases).
#[test]
fn a_silent_trigger_spends_no_hour_and_the_word_after_it_is_the_nudge() {
    let dir = tempfile::tempdir().unwrap();
    let focus = || {
        load(&skill_with(
            dir.path(),
            "focus",
            "[budget]\ngroup = \"nudges\"\nper_hour = 1\n\
             [[trigger]]\nname = \"mark\"\ntopic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1000\nrearm = \"ends\"\n\
             [[trigger]]\nname = \"word\"\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
             rearm = \"ends\"\nfollows = { trigger = \"mark\", within = \"10m\" }\n\
             [ask]\npolicy = \"nudge\"\n[[do]]\non = \"word\"\nlight = { colour = \"warm\", for = \"5s\" }\n",
        ))
        .unwrap()
    };
    let sip = || {
        nudge_skill(
            dir.path(),
            "sip",
            "[budget]\ngroup = \"nudges\"\nper_hour = 1",
            ONCE,
        )
    };
    let mark = |engine: &mut Engine, at_ms: u64| {
        engine.observe("air/state", at_ms * 1_000, br#"{"co2_ppm":1200}"#, None)
    };
    let word = |engine: &mut Engine, at_ms: u64| -> Vec<String> {
        engine
            .observe(
                "voice/state",
                at_ms * 1_000,
                br#"{"state":"resting"}"#,
                None,
            )
            .into_iter()
            .filter(|run| !run.calls.is_empty())
            .map(|run| run.skill)
            .collect()
    };
    // The silent mark runs, making nothing, and Sip still has the hour;
    // then the word is held back by Sip's hour.
    let mut engine = Engine::new(vec![focus(), sip()], true);
    let marked = mark(&mut engine, 0);
    assert!(marked.iter().all(|run| run.calls.is_empty()), "{marked:?}");
    assert_eq!(stuffy(&mut engine, 1_000), ["sip"]);
    assert!(word(&mut engine, 2_000).is_empty());
    // The word spends the hour: Sip waits for it.
    let mut engine = Engine::new(vec![focus(), sip()], true);
    mark(&mut engine, 0);
    assert_eq!(word(&mut engine, 1_000), ["focus"]);
    assert!(stuffy(&mut engine, 2_000).is_empty());
}

/// A face at the desk, a fifth of the picture wide, its box from `left`
/// and `top` and `tall` of the picture, turned to the lamp or not.
fn desk_face(left: f32, top: f32, tall: f32, facing: bool) -> String {
    format!(
        r#"{{"faces":[{{"id":"a","xmin":{left},"ymin":{top},"xmax":{},"ymax":{},"confidence":0.9,"facing":{facing}}}]}}"#,
        left + 0.2,
        top + tall
    )
}

/// The face as the run began: centred across, its centre 0.4 down, 0.2
/// tall.
fn seated(facing: bool) -> String {
    desk_face(0.4, 0.3, 0.2, facing)
}

fn faces(engine: &mut Engine, at_ms: u64, faces: &str) {
    engine.observe(
        "humans/faces/tracked",
        at_ms * 1_000,
        faces.as_bytes(),
        None,
    );
}

fn heard(engine: &mut Engine, at_ms: u64, text: &str) {
    engine.observe(
        "voice/heard",
        at_ms * 1_000,
        format!(r#"{{"text":"{text}","finished":true}}"#).as_bytes(),
        None,
    );
}

/// A resting nudge every 20 s, its while 10 s, resting after `after`
/// unnoticed.
fn resting_skill(dir: &Path, after: u32) -> lamp_skills::Skill {
    nudge_skill(
        dir,
        "sip",
        &format!("[rest]\nafter_ignored = {after}\nwithin = \"10s\""),
        "cooldown = \"20s\"",
    )
}

/// #1685: `[rest]`. A run nobody noticed in its while (no face turned to
/// the lamp, the face not moved, nothing heard, someone still in view)
/// counts; after `after_ignored` of them in a row the skill rests until the
/// next local 06:00, or 12 h with the local time not known.
#[test]
fn a_skill_rests_until_the_morning_after_runs_nobody_noticed() {
    let dir = tempfile::tempdir().unwrap();
    // 20:59:28 local (UTC+7) at 0 s, so the second run's while ends at
    // 21:00:00 local, nine hours before the morning.
    for (clock, rests_s) in [
        (None, 32 + 12 * 3_600),
        (Some(1_792_418_368_000), 32 + 9 * 3_600),
    ] {
        let mut engine = Engine::new(vec![resting_skill(dir.path(), 2)], true);
        if let Some(unix_ms) = clock {
            engine.clock(420, 0, unix_ms);
        }
        assert!(engine.topics().contains(&"humans/faces/tracked".to_owned()));
        assert!(engine.topics().contains(&"voice/heard".to_owned()));
        for (at, ran) in [(0, 1), (21, 1), (42, 0)] {
            faces(&mut engine, at * 1_000, &seated(false));
            assert_eq!(stuffy(&mut engine, at * 1_000).len(), ran, "at {at} s");
            // Shifting a little, and nothing that is words.
            faces(
                &mut engine,
                (at + 5) * 1_000,
                &desk_face(0.45, 0.3, 0.22, false),
            );
            heard(&mut engine, (at + 6) * 1_000, " ");
            faces(&mut engine, (at + 11) * 1_000, &seated(false));
        }
        assert_eq!(
            engine.resting_until("sip", 42_000_000),
            Some(rests_s * 1_000_000)
        );
        assert!(stuffy(&mut engine, rests_s * 1_000 - 1).is_empty());
        assert_eq!(stuffy(&mut engine, rests_s * 1_000).len(), 1, "the morning");
        assert_eq!(engine.resting_until("sip", rests_s * 1_000_000), None);
    }
    // One unnoticed is not two.
    let mut engine = Engine::new(vec![resting_skill(dir.path(), 2)], true);
    faces(&mut engine, 0, &seated(false));
    stuffy(&mut engine, 0);
    engine.tick(11_000_000);
    assert_eq!(engine.resting_until("sip", 11_000_000), None);
}

/// #1685: with the Policy asked, a run is watched for once it is made (its
/// answer `say_now`, the program telling [`Engine::made`]): a run it said no
/// to showed nothing, so is not one nobody noticed. The day's most and the
/// budget count it when asked, as the cooldown does.
#[test]
fn with_the_policy_asked_only_a_run_made_can_be_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(vec![resting_skill(dir.path(), 1)], false).asking_the_policy();
    faces(&mut engine, 0, &seated(false));
    let asked = engine.observe("air/indoor", 0, br#"{"co2":1200}"#, None);
    assert!(asked.iter().all(|run| run.ask.is_some()), "{asked:?}");
    engine.tick(11_000_000);
    assert_eq!(engine.resting_until("sip", 11_000_000), None, "said no");
    faces(&mut engine, 21_000, &seated(false));
    assert_eq!(
        engine
            .observe("air/indoor", 21_000_000, br#"{"co2":1200}"#, None)
            .len(),
        1
    );
    engine.made("sip", 22_000_000);
    engine.tick(31_500_000);
    assert_eq!(engine.resting_until("sip", 31_500_000), None, "its while");
    engine.tick(32_001_000);
    assert!(engine.resting_until("sip", 32_001_000).is_some(), "made");
    let mut engine = Engine::new(
        vec![nudge_skill(dir.path(), "once", "most_a_day = 1", "")],
        false,
    )
    .asking_the_policy();
    assert_eq!(
        engine
            .observe("air/indoor", 0, br#"{"co2":1200}"#, None)
            .len(),
        1
    );
    assert!(
        engine
            .observe("air/indoor", 1_000_000, br#"{"co2":1200}"#, None)
            .is_empty()
    );
}

/// #1685: a run is noticed, and the count of runs nobody noticed begins
/// again, by a face turned to the lamp, the face moved across or down,
/// nearer or farther, a word, or nobody left in view as its while ends:
/// each alone keeps a skill resting after one from resting; nothing of it
/// rests it.
#[test]
fn a_run_noticed_by_a_look_a_move_a_word_or_leaving_is_not_ignored() {
    let dir = tempfile::tempdir().unwrap();
    for how in [
        "nothing", "turned", "across", "down", "nearer", "farther", "a word", "gone",
    ] {
        let mut engine = Engine::new(vec![resting_skill(dir.path(), 1)], true);
        faces(&mut engine, 0, &seated(false));
        assert_eq!(stuffy(&mut engine, 0).len(), 1, "{how}");
        faces(&mut engine, 4_000, &seated(false));
        match how {
            "turned" => faces(&mut engine, 5_000, &seated(true)),
            "across" => faces(&mut engine, 5_000, &desk_face(0.6, 0.3, 0.2, false)),
            "down" => faces(&mut engine, 5_000, &desk_face(0.4, 0.5, 0.2, false)),
            "nearer" => faces(&mut engine, 5_000, &desk_face(0.4, 0.25, 0.3, false)),
            "farther" => faces(&mut engine, 5_000, &desk_face(0.4, 0.35, 0.14, false)),
            "a word" => heard(&mut engine, 5_000, "not now"),
            "gone" => faces(&mut engine, 9_000, NOBODY),
            _ => {}
        }
        // After its while, nothing counts: someone turning to it then.
        engine.tick(10_001_000);
        faces(&mut engine, 10_500, &seated(true));
        assert_eq!(
            engine.resting_until("sip", 11_000_000).is_some(),
            how == "nothing",
            "{how}"
        );
    }
    // Turned to it after the while: still ignored.
    let mut engine = Engine::new(vec![resting_skill(dir.path(), 1)], true);
    faces(&mut engine, 0, &seated(false));
    stuffy(&mut engine, 0);
    faces(&mut engine, 10_500, &seated(true));
    assert!(engine.resting_until("sip", 11_000_000).is_some());
}

/// #1685: the limits are held to what they are for: each on what a skill
/// starts itself, a group a plain name, the counts and whiles in bounds.
#[test]
fn the_nudge_limits_are_held_to_their_rules() {
    let dir = tempfile::tempdir().unwrap();
    let trigger = "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n";
    let each = "[trigger]\ntopic = \"tasks/status\"\neach = \"settled\"\nkey = \"task\"\nfield = \"state\"\nequals = \"idle\"\nwhen = \"appears\"\n[ask]\npolicy = \"nudge\"\n";
    let step = "[[do]]\nlight = { colour = \"warm\", for = \"5s\" }\n";
    for (number, (limit, head, why)) in [
        (
            "tool = \"t\"\nmost_a_day = 2\n",
            "",
            "in a skill with a trigger",
        ),
        (
            "tool = \"t\"\n[active]\nfrom = \"10:00\"\nto = \"17:00\"\n",
            "",
            "in a skill with a trigger",
        ),
        (
            "[budget]\ngroup = \"nudges\"\nper_hour = 1\n",
            each,
            "not an each trigger",
        ),
        ("[rest]\nafter_ignored = 2\n", each, "not an each trigger"),
        ("most_a_day = 0\n", trigger, "most_a_day is 1 to 24"),
        ("most_a_day = 25\n", trigger, "most_a_day is 1 to 24"),
        (
            "[active]\nfrom = \"10:00\"\nto = \"10:00\"\n",
            trigger,
            "different times",
        ),
        (
            "[active]\nfrom = \"25:00\"\nto = \"10:00\"\n",
            trigger,
            "not a time of day",
        ),
        (
            "[budget]\ngroup = \"Nudges\"\nper_hour = 1\n",
            trigger,
            "lowercase letters",
        ),
        (
            "[budget]\ngroup = \"my_nudges\"\nper_hour = 1\n",
            trigger,
            "lowercase letters",
        ),
        (
            "[budget]\ngroup = \"nudges\"\nper_hour = 0\n",
            trigger,
            "per_hour is 1 to 6",
        ),
        (
            "[budget]\ngroup = \"nudges\"\nper_hour = 7\n",
            trigger,
            "per_hour is 1 to 6",
        ),
        (
            "[rest]\nafter_ignored = 0\n",
            trigger,
            "after_ignored is 1 to 5",
        ),
        (
            "[rest]\nafter_ignored = 6\n",
            trigger,
            "after_ignored is 1 to 5",
        ),
        (
            "[rest]\nafter_ignored = 2\nwithin = \"9s\"\n",
            trigger,
            "within is 10s to 5m",
        ),
        (
            "[rest]\nafter_ignored = 2\nwithin = \"6m\"\n",
            trigger,
            "within is 10s to 5m",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let error = load(&skill_with(
            dir.path(),
            &format!("bad{number}"),
            &format!("{limit}{head}{step}"),
        ))
        .unwrap_err();
        assert!(error.contains(why), "{limit}: {error}");
    }
    let good = nudge_skill(
        dir.path(),
        "good",
        "most_a_day = 24\n[active]\nfrom = \"22:00\"\nto = \"06:00\"\n[budget]\ngroup = \"wellbeing-2\"\nper_hour = 6\n[rest]\nafter_ignored = 5",
        "",
    );
    assert_eq!(good.most_a_day, Some(24));
    assert_eq!(good.budget, Some(("wellbeing-2".to_owned(), 6)));
    assert_eq!(
        good.rest,
        Some(lamp_skills::Rest {
            after_ignored: 5,
            within_us: lamp_skills::NOTICED_WITHIN_US
        })
    );
    let edges = nudge_skill(
        dir.path(),
        "edges",
        "most_a_day = 1\n[budget]\ngroup = \"a\"\nper_hour = 1\n[rest]\nafter_ignored = 1\nwithin = \"5m\"",
        "",
    );
    assert_eq!(edges.rest.map(|rest| rest.within_us), Some(300_000_000));
}

/// A stuffy-room nudge with a `[stop]` function, `stuffy_nudges` (#1685).
fn stoppable(dir: &Path) -> PathBuf {
    skill_with(
        dir,
        "sip",
        "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n\
         [stop]\ntool = \"stuffy_nudges\"\nabout = \"When someone asks you to stop the stuffy-room nudges, for today or for good, or to have them again.\"\n\
         [[do]]\nlight = { colour = \"warm\", for = \"5s\" }\n",
    )
}

/// Whether a stuffy-room reading at `at_s` starts the nudge.
fn nudges(engine: &mut Engine, at_s: u64) -> bool {
    engine
        .observe("air/indoor", at_s * 1_000_000, br#"{"co2":1200}"#, None)
        .iter()
        .any(|run| !run.calls.is_empty())
}

/// What the model is told of `how`, called at `at_s`.
fn stop(engine: &mut Engine, how: &str, at_s: u64) -> Result<String, String> {
    engine
        .tool(
            "stuffy_nudges",
            &serde_json::json!({ "how": how }),
            at_s * 1_000_000,
        )
        .map(|run| {
            lamp_skills::told(&run.calls)["next"]
                .as_str()
                .unwrap()
                .to_owned()
        })
}

/// The tools file's `core` names a core skill's `[stop]` function, shared
/// with an installable skill or not, and `stay_plugged_in` with the core
/// unplug skill, so the voice's `use_skill` lines keep them whole past
/// their bound; an installable skill's own `[stop]` is not named.
#[test]
fn the_tools_files_core_names_a_core_skills_stop_and_stay_plugged_in() {
    let dir = tempfile::tempdir().unwrap();
    let installable = load(&stoppable(dir.path())).unwrap();
    assert_eq!(installable.kind, SkillKind::Installable);
    let meal = load(&skills_root().join("meal-check")).unwrap();
    let sip = load(&skills_root().join("sip-of-water")).unwrap();
    let unplug = load(&skills_root().join("prepare-unplug")).unwrap();
    let tools = tools_file(&[installable, meal, sip, unplug]);
    assert_eq!(
        tools["core"],
        serde_json::json!(["prepare_to_unplug", "stay_plugged_in", "wellbeing_nudges"]),
        "{tools}"
    );
}

/// #5747: lamp-52e6 heard "Lamp, I'm unplugging you now." twice and the
/// model answered in words, no call: the line said only "will unplug". The
/// line the model is given names the present tense and the call comes
/// first, and still keeps out a quoted or example sentence.
#[test]
fn the_unplug_line_names_the_present_tense_and_the_call_before_words() {
    let unplug = load(&skills_root().join("prepare-unplug")).unwrap();
    let tools = tools_file(&[unplug]);
    let line = tools["tools"][0]["description"].as_str().unwrap();
    assert_eq!(tools["tools"][0]["name"], "prepare_to_unplug", "{tools}");
    for wanted in [
        "I'm unplugging you now",
        "I'm going to unplug you",
        "I'll unplug you",
        "turning you off",
        "before saying anything else",
        "quoted/example unplug sentence",
    ] {
        assert!(line.contains(wanted), "{wanted}: {line}");
    }
}

/// #1685: a skill's `[stop]` is one function for the model, its choice
/// `how`: `snooze` until the next local morning, `off` until it is asked
/// for again, `on` to have it again. It stops only what the skill starts
/// itself, and says so to the model in words to pass on.
#[test]
fn a_skills_stop_snoozes_it_until_the_morning_or_turns_it_off_until_asked() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&stoppable(dir.path())).unwrap();
    let tools = tools_file(std::slice::from_ref(&skill));
    assert_eq!(tools["tools"][0]["name"], "stuffy_nudges");
    assert_eq!(
        tools["tools"][0]["parameters"]["properties"]["how"]["enum"],
        serde_json::json!(["snooze", "off", "on"])
    );
    // 20:00 local (UTC+7) at 0 s: the morning is ten hours on.
    let mut engine = Engine::new(vec![skill.clone()], true);
    engine.clock(420, 0, 1_792_414_800_000);
    assert!(nudges(&mut engine, 0));
    let told = stop(&mut engine, "snooze", 1).unwrap();
    assert!(told.contains("tomorrow morning"), "{told}");
    assert!(!nudges(&mut engine, 2));
    assert!(!nudges(&mut engine, 10 * 3_600 - 1));
    assert!(nudges(&mut engine, 10 * 3_600));
    let told = stop(&mut engine, "off", 10 * 3_600 + 1).unwrap();
    assert!(told.contains("ask"), "{told}");
    assert!(!nudges(&mut engine, 40 * 3_600));
    let told = stop(&mut engine, "on", 40 * 3_600 + 1).unwrap();
    assert!(told.contains("again"), "{told}");
    assert!(nudges(&mut engine, 40 * 3_600 + 2));
    // A snooze lifted by `on`; 12 h with the local time not known.
    let mut engine = Engine::new(vec![skill], true);
    stop(&mut engine, "snooze", 0).unwrap();
    assert!(!nudges(&mut engine, 12 * 3_600 - 1));
    assert!(nudges(&mut engine, 12 * 3_600));
    stop(&mut engine, "snooze", 12 * 3_600 + 1).unwrap();
    stop(&mut engine, "on", 12 * 3_600 + 2).unwrap();
    assert!(nudges(&mut engine, 12 * 3_600 + 3));
    // Asked wrongly: told how, and nothing changed.
    for args in [
        serde_json::json!({}),
        serde_json::json!({ "how": "later" }),
        serde_json::json!({ "how": "off", "for": "a week" }),
        serde_json::json!("off"),
    ] {
        let refused = engine.tool("stuffy_nudges", &args, 0).unwrap_err();
        assert!(refused.contains("snooze, off or on"), "{refused}");
    }
    assert!(nudges(&mut engine, 12 * 3_600 + 4));
}

/// #1685: a `[stop]` is one function a skill, in its tools file beside the
/// skill's own, so a session's 32 count it once; `lamp-skills list` counts
/// it. Its name is one skill's, as a tool's is. It is held to its rules:
/// only in a skill with a trigger, not with `each`, a function's name not
/// the skill's own tool, and an `about` that says when to call it.
#[test]
fn a_skills_stop_is_one_function_held_to_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    stoppable(dir.path());
    // Another skill's by the same name, later in folder order.
    skill_with(
        dir.path(),
        "zz-other",
        "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n\
         [stop]\ntool = \"stuffy_nudges\"\nabout = \"Another.\"\n[[do]]\nlight = { colour = \"warm\" }\n",
    );
    let (loaded, errors) = load_all(dir.path());
    assert_eq!(loaded.len(), 1);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("is the installable skill sip's")),
        "{errors:?}"
    );
    let tools = tools_file(&loaded);
    assert_eq!(tools["tools"].as_array().unwrap().len(), 1, "{tools}");
    assert!(
        tools["tools"][0]["description"]
            .as_str()
            .unwrap()
            .starts_with("When someone asks you to stop")
    );
    fs::remove_dir_all(dir.path().join("zz-other")).unwrap();
    let listed = Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
        .env("LAMP_SKILLS_ANY_ASKER", "on")
        .args(["list".as_ref(), "--dir".as_ref(), dir.path().as_os_str()])
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains("The skills here give the model 1 function (stuffy_nudges)."),
        "{listed}"
    );
    let trigger = "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n";
    let each = "[trigger]\ntopic = \"tasks/status\"\neach = \"settled\"\nkey = \"task\"\nfield = \"state\"\nequals = \"idle\"\nwhen = \"appears\"\n[ask]\npolicy = \"nudge\"\n";
    let step = "[[do]]\nlight = { colour = \"warm\" }\n";
    let stop =
        |tool: &str, about: &str| format!("[stop]\ntool = \"{tool}\"\nabout = \"{about}\"\n");
    let refused = tempfile::tempdir().unwrap();
    for (number, (head, stop, why)) in [
        (
            "tool = \"stuffy\"\n",
            stop("stuffy_nudges", "When."),
            "in a skill with a trigger",
        ),
        (each, stop("news_off", "When."), "not an each trigger"),
        (trigger, stop("Stuffy", "When."), "a lowercase letter"),
        (trigger, stop("9_lives", "When."), "a lowercase letter"),
        (
            "tool = \"stuffy\"\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n",
            stop("stuffy", "When."),
            "not the skill's tool",
        ),
        (trigger, stop("stuffy_nudges", " "), "about is 1 to 512 bytes"),
        (
            trigger,
            stop("stuffy_nudges", &"a".repeat(513)),
            "about is 1 to 512 bytes",
        ),
        (
            trigger,
            stop("stuffy_nudges", "When.\\tNow."),
            "no control characters",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let error = load(&skill_with(
            refused.path(),
            &format!("bad{number}"),
            &format!("{head}{stop}{step}"),
        ))
        .unwrap_err();
        assert!(error.contains(why), "{stop}: {error}");
    }
    let most = load(&skill_with(
        refused.path(),
        "longest",
        &format!("{trigger}{}{step}", stop("stuffy_nudges", &"a".repeat(512))),
    ))
    .unwrap();
    assert_eq!(most.stop.map(|stop| stop.about.len()), Some(512));
}

/// #1685: `off` is kept in the part's state folder (`--state-dir`) as one
/// line, the skill's name, and nothing else: a new engine reading it has the
/// skill off, and `on` takes the line away. A snooze is never written, so a
/// new engine has forgotten it. A line that is not a name is passed over.
#[test]
fn off_is_kept_as_one_line_a_skill_and_a_snooze_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let skill = load(&stoppable(dir.path())).unwrap();
    let off = state.path().join(lamp_skills::OFF_FILE);
    let mut engine = Engine::new(vec![skill.clone()], true);
    assert!(engine.keep_off_in(state.path()).unwrap().is_empty());
    stop(&mut engine, "snooze", 0).unwrap();
    assert!(!off.exists());
    let told = stop(&mut engine, "off", 1).unwrap();
    assert!(!told.contains("restarts"), "{told}");
    assert_eq!(fs::read_to_string(&off).unwrap(), "sip\n");
    // Written beside it and moved over it: nothing left beside it.
    assert!(!state.path().join("off.new").exists());
    // The program again, on the same folder.
    let mut again = Engine::new(vec![skill.clone()], true);
    assert_eq!(again.keep_off_in(state.path()).unwrap(), ["sip"]);
    assert!(again.stopped("sip", 0));
    assert!(!nudges(&mut again, 13 * 3_600));
    stop(&mut again, "on", 13 * 3_600 + 1).unwrap();
    assert_eq!(fs::read_to_string(&off).unwrap(), "");
    assert!(nudges(&mut again, 13 * 3_600 + 2));
    // A snooze, then the program again: it is forgotten.
    stop(&mut again, "snooze", 13 * 3_600 + 3).unwrap();
    assert!(again.stopped("sip", (13 * 3_600 + 4) * 1_000_000));
    let mut after = Engine::new(vec![skill.clone()], true);
    after.keep_off_in(state.path()).unwrap();
    assert!(!after.stopped("sip", 0));
    assert!(nudges(&mut after, 0));
    // A line that is not a name passed over; one of a skill not loaded kept.
    fs::write(&off, "sip\nNot a name\n\nother-skill\n").unwrap();
    let mut read = Engine::new(vec![skill.clone()], true);
    assert_eq!(
        read.keep_off_in(state.path()).unwrap(),
        ["other-skill", "sip"]
    );
    // Kept nowhere: off until the program stops, and the model told so.
    let mut nowhere = Engine::new(vec![skill], true);
    let told = stop(&mut nowhere, "off", 0).unwrap();
    assert!(told.contains("only until the lamp restarts"), "{told}");
    assert!(!nudges(&mut nowhere, 1));
}

/// The skills turned off as earlier builds kept them (`docs/updates.md`,
/// "Every part's saved data, one version ahead",
/// `tests/fixtures/stores/README.md`): a new engine reading each has the
/// same skills off. The folder is `/var/lib`, so a restart in the same boot
/// and one after a reboot read the same bytes: both are this read.
#[test]
fn each_kept_off_file_keeps_its_skills_off() {
    let kept: [(&str, &str); 1] = [(
        "2026-10-22",
        include_str!("../fixtures/stores/off-2026-10-22"),
    )];
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&stoppable(dir.path())).unwrap();
    for (day, text) in kept {
        let state = tempfile::tempdir().unwrap();
        fs::write(state.path().join(lamp_skills::OFF_FILE), text).unwrap();
        let mut engine = Engine::new(vec![skill.clone()], true);
        assert_eq!(engine.keep_off_in(state.path()).unwrap(), ["sip"], "{day}");
        assert!(engine.stopped("sip", 0), "{day}");
        assert!(!nudges(&mut engine, 13 * 3_600), "{day}");
    }
}

/// Writes the off file as this build keeps it, with `sip` turned off by
/// voice, to `LAMP_SKILLS_OFF_FIXTURE`, for the kept stores.
#[test]
#[ignore = "writes a fixture"]
fn write_an_off_fixture() {
    let target = std::env::var_os("LAMP_SKILLS_OFF_FIXTURE").expect("LAMP_SKILLS_OFF_FIXTURE");
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(vec![load(&stoppable(dir.path())).unwrap()], true);
    engine.keep_off_in(state.path()).unwrap();
    stop(&mut engine, "off", 1).unwrap();
    fs::copy(state.path().join(lamp_skills::OFF_FILE), target).unwrap();
}

/// The program on the host's clock with the skills in `root/skills` and
/// its state in `root/state`, on a bus and a tools folder of its own for
/// `start`, its trigger's topic subscribed to.
fn stop_program(root: &Path, start: u32) -> (Running, Bus, PathBuf) {
    let bus = Bus::new(root.join(format!("bus{start}"))).unwrap();
    let tools = root.join(format!("tools{start}"));
    let running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join(format!("bus{start}")).as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--state-dir".as_ref(),
                root.join("state").as_os_str(),
                "--actions-socket".as_ref(),
                root.join("actions.sock").as_os_str(),
            ])
            .env("LAMP_SKILLS_ASK", "skip")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("tools.json").exists() || bus.subscribers("air/indoor").unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the skill was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    (running, bus, tools)
}

/// The model's call of the `[stop]` function with `how`, as the voice
/// makes it.
fn call_stop(tools: &Path, how: &str) -> serde_json::Value {
    let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
    writeln!(
        &stream,
        r#"{{"op":"call","name":"stuffy_nudges","args":{{"how":"{how}"}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

/// The air part and the skills' events, on one program's bus: one
/// publisher a start, so each reading is newer than the last.
struct Air {
    indoor: lamp_bus::Publisher,
    events: lamp_bus::Subscriber,
}

impl Air {
    fn on(bus: &Bus) -> Self {
        let air = lamp_bus::Declaration::new("test/Air", 1, lamp_bus::Kind::Latest);
        Self {
            indoor: bus.publisher_declared("air/indoor", &air, "air").unwrap(),
            events: bus.subscribe(SkillEvent::TOPIC, "test").unwrap(),
        }
    }

    /// Whether a stuffy-room reading starts the nudge within `wait`: its
    /// trigger's run, not the model's call of `[stop]`.
    fn nudged_within(&mut self, wait: Duration) -> bool {
        self.indoor
            .publish_json(1, &serde_json::json!({ "co2": 1200 }))
            .unwrap();
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            if let Some(message) = self.events.recv(Duration::from_millis(50)).unwrap() {
                let event: SkillEvent = message.parse().unwrap();
                if event.skill == "sip"
                    && event.stage == SkillStage::Triggered
                    && event.why.contains("air/indoor")
                {
                    return true;
                }
            }
        }
        false
    }
}

/// #1685, the program: a skill a person turned off is off again after a
/// restart, read from `--state-dir`, until they turn it on.
#[test]
fn the_program_keeps_a_skill_off_across_a_restart() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("so")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    fs::create_dir(root.join("state")).unwrap();
    stoppable(&root.join("skills"));
    let (running, bus, tools) = stop_program(root, 1);
    let mut air = Air::on(&bus);
    let told = call_stop(&tools, "off");
    assert!(
        told["result"]["next"]
            .as_str()
            .unwrap()
            .contains("until they ask"),
        "{told}"
    );
    assert!(!air.nudged_within(Duration::from_millis(800)));
    drop(running);
    assert_eq!(fs::read_to_string(root.join("state/off")).unwrap(), "sip\n");
    let (_running, bus, tools) = stop_program(root, 2);
    let mut air = Air::on(&bus);
    assert!(
        !air.nudged_within(Duration::from_millis(800)),
        "off after the restart"
    );
    let told = call_stop(&tools, "on");
    assert!(
        told["result"]["next"].as_str().unwrap().contains("again"),
        "{told}"
    );
    assert!(air.nudged_within(Duration::from_secs(3)), "on again");
    assert_eq!(fs::read_to_string(root.join("state/off")).unwrap(), "");
}

/// #1685, the program: a snooze is kept only beside the holds in the
/// runtime folder, through a short restart on the same boot ("A hold kept
/// across a restart"); a start with another runtime folder, as after a
/// reboot, forgets it, and the skill nudges again. Nothing was written to
/// state.
#[test]
fn the_program_forgets_a_snooze_at_a_restart() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("sn")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("skills")).unwrap();
    fs::create_dir(root.join("state")).unwrap();
    stoppable(&root.join("skills"));
    let (running, bus, tools) = stop_program(root, 1);
    let mut air = Air::on(&bus);
    let told = call_stop(&tools, "snooze");
    assert!(
        told["result"]["next"]
            .as_str()
            .unwrap()
            .contains("tomorrow morning"),
        "{told}"
    );
    assert!(!air.nudged_within(Duration::from_millis(800)));
    drop(running);
    assert!(!root.join("state/off").exists());
    let (_running, bus, _tools) = stop_program(root, 2);
    let mut air = Air::on(&bus);
    assert!(
        air.nudged_within(Duration::from_secs(3)),
        "the snooze forgotten"
    );
}

/// Guard mode's words for the model (#2827): with `LAMP_GUARD_WORDS_V2`
/// on, `keep_watch` is described off first, a return said in "keep an eye"
/// words among the offs; off, its description and choice are its
/// `SKILL.md`'s and `skill.toml`'s byte for byte. Only guard mode's tool
/// changes, and the new words stay inside the provider's bounds.
#[test]
fn guard_modes_new_words_come_only_with_their_switch() {
    let guard = load(&skills_root().join("guard-mode")).unwrap();
    let other = load(&skills_root().join("who-was-here")).unwrap();
    let skills = [guard, other];
    let find = |file: &serde_json::Value, name: &str| {
        file["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .cloned()
            .unwrap()
    };
    let old = lamp_skills::tools_file_with(&skills, false, false);
    assert_eq!(
        old,
        lamp_skills::tools_file_with_requested_audio(&skills, false)
    );
    let tool = find(&old, "keep_watch");
    let skill_md = fs::read_to_string(skills_root().join("guard-mode/SKILL.md")).unwrap();
    let described = skill_md
        .lines()
        .find_map(|line| line.strip_prefix("description: "))
        .unwrap();
    assert_eq!(tool["description"], described);
    assert_eq!(
        tool["parameters"]["properties"]["turn"]["description"],
        "on: the person at the lamp asked you out loud to keep an eye on things while they're out; off: they asked you to stop, or said they're back"
    );

    let new = lamp_skills::tools_file_with(&skills, false, true);
    let tool = find(&new, "keep_watch");
    assert_eq!(
        tool["description"],
        lamp_skills::watch::WORDS_V2_DESCRIPTION
    );
    assert_eq!(
        tool["parameters"]["properties"]["turn"]["description"],
        lamp_skills::watch::WORDS_V2_TURN
    );
    assert_eq!(
        tool["parameters"]["properties"]["turn"]["enum"],
        serde_json::json!(["on", "off"])
    );
    assert!(lamp_skills::watch::WORDS_V2_DESCRIPTION.starts_with(
        "Keeps an eye on the desk while the person is out and texts them once if someone comes to it. Call keep_watch with turn off"
    ));
    assert!(
        lamp_skills::watch::WORDS_V2_DESCRIPTION
            .contains("\"I'm back, you can stop keeping an eye on things\"")
    );
    assert!(lamp_skills::watch::WORDS_V2_TURN.starts_with("off: "));
    // A visitor who asks is told of the person who's out (#1685's played
    // row, 7 Nov 15:36), with the new words and the old.
    let visitor = "Asked about it by someone else, say it's on while the person who turned it on is out, never \"while you're out\".";
    assert!(lamp_skills::watch::WORDS_V2_DESCRIPTION.ends_with(visitor));
    assert!(
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../skills/guard-mode/SKILL.md"
        ))
        .unwrap()
        .contains(visitor)
    );
    assert!(lamp_skills::watch::WORDS_V2_DESCRIPTION.len() <= 1_024);
    assert!(lamp_skills::watch::WORDS_V2_TURN.len() <= 256);
    // Every other tool is as it was.
    let others = |file: &serde_json::Value| {
        file["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|tool| tool["name"] != "keep_watch")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(!others(&old).is_empty());
    assert_eq!(others(&old), others(&new));
    assert_eq!(
        old["tools"].as_array().unwrap().len(),
        new["tools"].as_array().unwrap().len()
    );

    assert!(lamp_skills::watch::words_v2(Some("on")));
    for value in [None, Some(""), Some("off"), Some("1"), Some("ON")] {
        assert!(!lamp_skills::watch::words_v2(value));
    }
    assert_eq!(lamp_skills::watch::WORDS_ENVIRONMENT, "LAMP_GUARD_WORDS_V2");
}

/// Guard mode is a watch (#1685): turned on only by its tool, never by a
/// trigger; its tool's choice is on and off; its mark is faint and steady;
/// and it may text, know a face from one it does not know and show its
/// mark only as its permissions say.
#[test]
fn a_watch_is_turned_only_by_its_tool_and_holds_to_its_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load(&skills_root().join("guard-mode")).unwrap();
    let watch = loaded.watch.as_ref().unwrap();
    assert_eq!(watch.every_us, 600_000_000);
    assert_eq!(watch.asked_within_us, 30_000_000);
    assert_eq!(watch.most_us, 12 * 3_600_000_000);
    assert!(
        watch
            .if_heard
            .contains(&vec!["keep".to_owned(), "an".into(), "eye".into()])
    );
    assert_eq!(loaded.tool.as_deref(), Some("keep_watch"));
    assert!(loaded.triggers.is_empty());
    for (from, to, why) in [
        (
            "tool = \"keep_watch\"",
            "tool = \"keep_watch\"\n[trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true",
            "never on its own",
        ),
        (
            "one_of = [\"on\", \"off\"]",
            "one_of = [\"on\", \"off\", \"later\"]",
            "exactly \"on\" and \"off\"",
        ),
        (
            "one_of = [\"on\", \"off\"]",
            "one_of = [\"on\", \"off\"]\ndefault = \"on\"",
            "with no default",
        ),
        ("messages = true\n", "", "needs messages = true"),
        ("known_faces = true\n", "", "needs known_faces = true"),
        ("light = true\n", "", "needs light = true"),
        (
            "\"voice/heard\", ",
            "",
            "a watch reads voice/heard, and voice/heard is not in [permissions] topics",
        ),
        (
            "\"voice/privacy\"",
            "\"lamp/pause\"",
            "a watch reads voice/privacy",
        ),
        ("level = 1 }", "level = 3 }", "a faint light"),
        (
            "level = 1 }",
            "level = 2, pattern = { kind = \"breathe\" } }",
            "a faint light",
        ),
        ("every = \"10m\"", "every = \"10s\"", "every is 1m to 24h"),
        (
            "asked_within = \"30s\"",
            "asked_within = \"10m\"",
            "asked_within is 5s to 2m",
        ),
        (
            "every = \"10m\"",
            "every = \"10m\"\npicture = true",
            "unknown field `picture`",
        ),
        ("most = \"12h\"", "most = \"30m\"", "most is 1h to 24h"),
        ("most = \"12h\"", "most = \"25h\"", "most is 1h to 24h"),
        ("most = \"12h\"", "", "missing field `most`"),
        (
            "if_heard = [",
            "if_heard = [\"\", ",
            "if_heard is 1 to 16 entries",
        ),
        (
            "if_heard = [",
            "if_heard = [] #",
            "if_heard is 1 to 16 entries",
        ),
        (
            "[watch]\nevery",
            "[[do]]\nlight = { colour = \"blue\" }\n\n[watch]\nevery",
            "a watch has no [[do]]",
        ),
    ] {
        let folder: String = why
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let skill = repo_skill_with(&dir.path().join(folder), "guard-mode", from, to);
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
    // What it may do, in words.
    assert_eq!(
        loaded.permissions.said(),
        "reads room/presence, humans/faces/tracked, voice/heard, voice/privacy, ears/classes, voice/state; speak, light, body, messages, known faces"
    );
    // Its tool, with its choice, for the model.
    let file = tools_file(std::slice::from_ref(&loaded));
    assert_eq!(file["tools"][0]["name"], "keep_watch");
    assert_eq!(
        file["tools"][0]["parameters"]["properties"]["turn"]["enum"],
        serde_json::json!(["on", "off"])
    );
}

/// The ring's word that guard mode's `mark` still shows, as a ring says it
/// after each renewal (about every 10 s): said once a test has skipped the
/// program's clock past 30 s, which would otherwise leave the mark
/// unconfirmed (Third's privacy read on #1963), and taken in before what
/// comes next.
/// The light requests read so far give the old claim back and then ask for
/// it anew: one that holds at `now` comes after one that doesn't. A renewal
/// read before the give-back takes neither place (the reviewer's P3 on
/// #2328).
fn given_back_and_asked(asked: &[LightRequest], now: u64) -> bool {
    asked
        .iter()
        .position(|asked| !asked.claim.holds_at("boot-test", now))
        .is_some_and(|back| {
            asked[back + 1..]
                .iter()
                .any(|asked| asked.claim.holds_at("boot-test", now))
        })
}

/// A watch's actual state transition, bounded independently of unrelated events.
/// Clock skips acknowledge their own work before the main loop reads the ring.
fn watch_said(events: &mut lamp_bus::Subscriber, why: &str, boundary: &str) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        let Some(message) = events
            .recv(until.saturating_duration_since(Instant::now()))
            .unwrap()
        else {
            break;
        };
        let event: SkillEvent = message.parse().unwrap();
        if event.skill == "guard-mode" && event.stage == SkillStage::Done && event.why == why {
            return;
        }
    }
    panic!("guard mode did not say {why:?} at {boundary}");
}

fn still_shows(
    reached: &mut lamp_bus::Publisher,
    mark: &LightRequest,
    events: &mut lamp_bus::Subscriber,
    boundary: &str,
) {
    reached
        .publish_json(
            1,
            &lamp_msgs::LightReached {
                source: mark.claim.source.clone(),
                light: mark.light.clone(),
            },
        )
        .unwrap();
    watch_said(events, "its mark shows: counting visits", boundary);
}

/// The 120 s and 600 s skips exceed the mark's 30 s confirmation window.
/// Observe that transition before refreshing, so the ring's new word must
/// produce a new shown event even if the loop has not yet looked since the skip.
fn shows_again_after_expiry(
    reached: &mut lamp_bus::Publisher,
    mark: &LightRequest,
    events: &mut lamp_bus::Subscriber,
) {
    watch_said(
        events,
        lamp_skills::watch::UNCONFIRMED,
        "expiry before refresh",
    );
    still_shows(reached, mark, events, "refresh after expiry");
}

/// Guard mode through the program, on a bus of its own (#1685): a call
/// with nothing heard at the lamp is refused; asked out loud, its faint mark
/// is asked of the ring, a visit gives one text on `messages/out`, and the
/// face of the person who asked, back in the eyes' known file, ends it and
/// gives the mark back, with no text, and "I'm off guard" said aloud
/// through the voice's say service (#2562).
#[test]
fn guard_mode_texts_a_visit_on_messages_out_and_ends_on_the_askers_face() {
    use lamp_msgs::{LightReached, MessageOut, RoomPresence};
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("gm")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    copy(
        &skills_root().join("guard-mode"),
        &root.join("skills/guard-mode"),
    );
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut requests = bus.subscribe(LightRequest::TOPIC, "ring").unwrap();
    let mut texts = bus.subscribe(MessageOut::TOPIC, "phone").unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut presence = bus
        .publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")
        .unwrap();
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut reached = bus
        .publisher_declared(LightReached::TOPIC, &LightReached::declaration(), "ring")
        .unwrap();
    let known = root.join("known");
    let tools = root.join("tools");
    // The voice's say service: each ask, said at once.
    let voice = UnixListener::bind(root.join("say.sock")).unwrap();
    let (heard_said, said_aloud) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in voice.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let _ = heard_said.send(line);
            let _ = (&stream).write_all(b"{\"event\":\"begun\"}\n{\"outcome\":\"said\"}\n");
        }
    });
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--known-file".as_ref(),
                known.as_os_str(),
                "--say-socket".as_ref(),
                root.join("say.sock").as_os_str(),
                "--boot-id".as_ref(),
                OsStr::new("boot-test"),
            ])
            .args(clock.args())
            .env("LAMP_LIGHT_REQUESTS", "on")
            .env_remove("LAMP_SKILLS_ASK")
            .spawn()
            .unwrap(),
    );
    // Its words come on the bus, so it hears them only once it listens to
    // them: a publisher sends to the listeners there when it looks, and words
    // said before that were refused as not asked out loud (#1569 row 60).
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("call.sock").exists()
        || bus.subscribers(RoomPresence::TOPIC).unwrap().is_empty()
        || bus.subscribers(Speech::TOPICS[0]).unwrap().is_empty()
    {
        assert!(Instant::now() < deadline, "guard mode was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let call = |turn: &str| {
        let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
        writeln!(
            &stream,
            r#"{{"op":"call","name":"keep_watch","args":{{"turn":"{turn}"}}}}"#
        )
        .unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    };
    let say = |presence: &mut lamp_bus::Publisher, someone: bool| {
        presence
            .publish_json(
                1,
                &RoomPresence {
                    someone,
                    nobody_s: if someone { 0 } else { 20 },
                    by: someone.then_some(lamp_msgs::SeenBy::Voice),
                },
            )
            .unwrap();
        // Taken in before the clock moves on.
        clock.skip(Duration::ZERO);
    };
    let next = |subscriber: &mut lamp_bus::Subscriber, within: Duration| {
        let until = Instant::now() + within;
        loop {
            if let Some(message) = subscriber.recv(Duration::from_millis(50)).unwrap() {
                break Some(message);
            }
            if Instant::now() >= until {
                break None;
            }
        }
    };
    // Asked by a text: nothing heard at the lamp, refused, no mark.
    let refused = call("on");
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("out loud"),
        "{refused}"
    );
    assert!(next(&mut requests, Duration::from_millis(300)).is_none());
    // A, whose face the eyes know, asks out loud.
    fs::write(&known, "known-a\n").unwrap();
    let asked = heard
        .publish_json(
            1,
            &Speech {
                text: "Lamp, keep an eye on things while I'm out".into(),
                finished: true,
                locale: None,
                request: None,
            },
        )
        .unwrap();
    assert_eq!(asked.delivered, 1, "the words reached lamp-skills");
    let on = call("on");
    assert_eq!(on["ok"], true, "{on}");
    assert!(
        on["result"]["next"]
            .as_str()
            .unwrap()
            .contains("keep an eye on things"),
        "{on}"
    );
    let mark: LightRequest = next(&mut requests, Duration::from_secs(5))
        .expect("the mark")
        .parse()
        .unwrap();
    assert_eq!(mark.light, Light::new(true, "blue", 1).unwrap());
    assert_eq!(
        (mark.claim.source.as_str(), mark.claim.priority),
        ("skill:guard-mode", Priority::Skill)
    );
    // The ring says the mark shows: the watch counts from here.
    reached
        .publish_json(
            1,
            &LightReached {
                source: mark.claim.source.clone(),
                light: mark.light.clone(),
            },
        )
        .unwrap();
    watch_said(
        &mut events,
        "its mark shows: counting visits",
        "initial or re-asked mark",
    );
    // A leaves; someone comes and stays two minutes, then goes.
    fs::remove_file(&known).unwrap();
    say(&mut presence, true);
    say(&mut presence, false);
    say(&mut presence, true);
    clock.skip(Duration::from_secs(120));
    shows_again_after_expiry(&mut reached, &mark, &mut events);
    say(&mut presence, true);
    say(&mut presence, false);
    let text: MessageOut = next(&mut texts, Duration::from_secs(5))
        .expect("a text")
        .parse()
        .unwrap();
    assert_eq!(text.from, "skill:guard-mode");
    assert!(
        text.text.ends_with(", for about 2 minutes.")
            && text.text.starts_with("Someone was at your desk"),
        "{text:?}"
    );
    assert!(!text.text.contains("known-a"));
    // A back, known again: the watch ends, its mark given back.
    say(&mut presence, true);
    fs::write(&known, "known-a\n").unwrap();
    let mut back = None;
    let until = Instant::now() + Duration::from_secs(10);
    while back.is_none() && Instant::now() < until {
        let Some(message) = next(&mut requests, Duration::from_secs(1)) else {
            continue;
        };
        let asked: LightRequest = message.parse().unwrap();
        if !asked.claim.holds_at("boot-test", lamp_ipc::monotonic_us()) {
            back = Some(asked);
        }
    }
    assert!(back.is_some(), "the mark was not given back");
    // "I'm off guard", aloud, as written (#2562).
    let aloud: serde_json::Value =
        serde_json::from_str(&said_aloud.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
    assert_eq!(aloud["text"], "I'm off guard.", "{aloud}");
    assert_eq!(aloud["skill"], "guard-mode", "{aloud}");
    // No text for the person who asked coming back.
    say(&mut presence, false);
    assert!(next(&mut texts, Duration::from_millis(500)).is_none());
    // A call to stop now says it wasn't on.
    let off = call("off");
    assert_eq!(off["ok"], true, "{off}");
    assert!(
        off["result"]["next"].as_str().unwrap().contains("weren't"),
        "{off}"
    );
}

/// #2562, the program: the owner's app's `{"op":"guard"}` on the call
/// socket. Without `LAMP_GUARD_FROM_APP=on` it is refused, and from a peer
/// that is not lamp-cloud's unit (the owner's app's link) it is refused as
/// not the owner's; a tool's call can't name the app's kinds. From the
/// app's link (here any peer, `LAMP_SKILLS_ANY_ASKER=on`), it goes on with
/// no voice, its mark asked of the ring; and the privacy switch closed
/// turns it off, the mark given back, with one text and no more.
#[test]
fn guard_mode_from_the_app_is_the_owners_alone_and_the_switch_closed_ends_it() {
    use lamp_msgs::{LightReached, MessageOut, MicrophonePrivacy, RoomPresence};
    for (switch, any_peer) in [(false, true), (true, false), (true, true)] {
        let dir = tempfile::Builder::new()
            .prefix("ga")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path();
        copy(
            &skills_root().join("guard-mode"),
            &root.join("skills/guard-mode"),
        );
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut requests = bus.subscribe(LightRequest::TOPIC, "ring").unwrap();
        let mut texts = bus.subscribe(MessageOut::TOPIC, "phone").unwrap();
        let mut reached = bus
            .publisher_declared(LightReached::TOPIC, &LightReached::declaration(), "ring")
            .unwrap();
        let mut privacy = bus
            .publisher_declared(
                MicrophonePrivacy::TOPIC,
                &MicrophonePrivacy::declaration(),
                "voice",
            )
            .unwrap();
        let tools = root.join("tools");
        let clock = Clock::at(root);
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
        // The tests' stand-in for lamp-voice's cgroup: their calls are the voice's.
        command.env("LAMP_SKILLS_ANY_ASKER", "on");
        command
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--boot-id".as_ref(),
                OsStr::new("boot-test"),
            ])
            .args(clock.args())
            .env("LAMP_LIGHT_REQUESTS", "on")
            .env_remove("LAMP_SKILLS_ASK")
            .env_remove("LAMP_GUARD_FROM_APP")
            .env_remove("LAMP_SKILLS_ANY_ASKER");
        if switch {
            command.env("LAMP_GUARD_FROM_APP", "on");
        }
        if any_peer {
            command.env("LAMP_SKILLS_ANY_ASKER", "on");
        }
        let _running = Running(command.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(10);
        while !tools.join("call.sock").exists()
            || bus.subscribers(RoomPresence::TOPIC).unwrap().is_empty()
        {
            assert!(Instant::now() < deadline, "guard mode was never loaded");
            std::thread::sleep(Duration::from_millis(50));
        }
        let ask = |line: &str| {
            let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
            writeln!(&stream, "{line}").unwrap();
            let mut answer = String::new();
            BufReader::new(&stream).read_line(&mut answer).unwrap();
            serde_json::from_str::<serde_json::Value>(&answer).unwrap()
        };
        let next = |subscriber: &mut lamp_bus::Subscriber, within: Duration| {
            let until = Instant::now() + within;
            loop {
                if let Some(message) = subscriber.recv(Duration::from_millis(50)).unwrap() {
                    break Some(message);
                }
                if Instant::now() >= until {
                    break None;
                }
            }
        };
        // The app's op as lamp-cloud writes it: when it stops waiting, on
        // the host's shared clock, `within` from now.
        let guard = |turn: &str, within: Duration| {
            serde_json::json!({
                "op": "guard",
                "turn": turn,
                "deadline_us": lamp_ipc::monotonic_us() + within.as_micros() as u64,
            })
            .to_string()
        };
        let wait = lamp_skills::watch::FROM_APP_WAIT;
        // A tool's call never names the app's kinds.
        let named = ask(r#"{"op":"call","name":"guard.on","args":{}}"#);
        assert_eq!(named["ok"], false, "{named}");
        if switch && any_peer {
            // The reviewer's P2 on #2688. An op from a lamp-cloud that says
            // no deadline, and one past its deadline, are let go: guard
            // stays off, no mark asked of the ring.
            let unstamped = ask(r#"{"op":"guard","turn":"on"}"#);
            assert_eq!(unstamped["ok"], false, "{unstamped}");
            assert!(
                unstamped["error"].as_str().unwrap().contains("deadline_us"),
                "{unstamped}"
            );
            let late = serde_json::json!({
                "op": "guard",
                "turn": "on",
                "deadline_us": lamp_ipc::monotonic_us() - 1,
            });
            let late = ask(&late.to_string());
            assert_eq!(late["ok"], false, "{late}");
            assert!(
                late["error"]
                    .as_str()
                    .unwrap()
                    .contains("behind another call, past the app's 2 s"),
                "{late}"
            );
            // A slow voice call holds the socket, which answers one
            // connection at a time, past the app's op's deadline: the op,
            // read after it, is let go, and lamp-cloud tells the app
            // nothing was turned (its answer is not `ok`).
            let slow = UnixStream::connect(tools.join("call.sock")).unwrap();
            write!(&slow, r#"{{"op":"call","name":"#).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            let behind = ask(&guard("on", Duration::from_millis(400)));
            assert_eq!(behind["ok"], false, "{behind}");
            assert!(
                behind["error"].as_str().unwrap().contains("let go"),
                "{behind}"
            );
            drop(slow);
            assert!(next(&mut requests, Duration::from_millis(300)).is_none());
            // Not on: off says it was off.
            let off = ask(&guard("off", wait));
            assert_eq!(off["result"]["guard"], "off", "{off}");
            assert!(next(&mut requests, Duration::from_millis(300)).is_none());
        }
        let on = ask(&guard("on", wait));
        if !switch {
            assert_eq!(on["ok"], false, "{on}");
            assert!(
                on["error"]
                    .as_str()
                    .unwrap()
                    .contains("LAMP_GUARD_FROM_APP"),
                "{on}"
            );
            assert!(next(&mut requests, Duration::from_millis(300)).is_none());
            continue;
        }
        if !any_peer {
            // Not lamp-cloud's unit: not the owner's app.
            assert_eq!(on["ok"], false, "{on}");
            assert_eq!(on["error"], lamp_skills::watch::NOT_THE_APP, "{on}");
            assert!(next(&mut requests, Duration::from_millis(300)).is_none());
            continue;
        }
        assert_eq!(on["ok"], true, "{on}");
        assert_eq!(on["result"]["guard"], "on", "{on}");
        let mark: LightRequest = next(&mut requests, Duration::from_secs(5))
            .expect("the mark")
            .parse()
            .unwrap();
        assert_eq!(mark.light, Light::new(true, "blue", 1).unwrap());
        reached
            .publish_json(
                1,
                &LightReached {
                    source: mark.claim.source.clone(),
                    light: mark.light.clone(),
                },
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let bad = ask(&guard("maybe", wait));
        assert_eq!(bad["ok"], false, "{bad}");
        // The switch closed: off, the mark given back, one text.
        privacy
            .publish_json(1, &serde_json::json!({"physical_muted": true}))
            .unwrap();
        let text: MessageOut = next(&mut texts, Duration::from_secs(5))
            .expect("a text")
            .parse()
            .unwrap();
        assert_eq!(text.text, lamp_skills::watch::Words::built_in().blind);
        let mut back = false;
        let until = Instant::now() + Duration::from_secs(5);
        while !back && Instant::now() < until {
            if let Some(message) = next(&mut requests, Duration::from_millis(500)) {
                let asked: LightRequest = message.parse().unwrap();
                back = !asked.claim.holds_at("boot-test", lamp_ipc::monotonic_us());
            }
        }
        assert!(back, "the mark was not given back");
        // Still closed, a second later: no second text, and not on again.
        privacy
            .publish_json(1, &serde_json::json!({"physical_muted": true}))
            .unwrap();
        assert!(next(&mut texts, Duration::from_millis(1_500)).is_none());
        let closed = ask(&guard("on", wait));
        assert_eq!(closed["ok"], false, "{closed}");
        assert_eq!(
            closed["error"],
            lamp_skills::watch::Words::built_in().closed,
            "{closed}"
        );
        let off = ask(&guard("off", wait));
        assert_eq!(off["result"]["guard"], "off", "{off}");
    }
}

/// The eyes' `room/activity`, as they say it while someone sits at the desk.
fn activity(engine: &mut Engine, at_ms: u64, state: &str) {
    activity_with(engine, at_ms, state, true);
}

/// The same, with or without the sitting's baseline in.
fn activity_with(engine: &mut Engine, at_ms: u64, state: &str, baseline: bool) {
    engine.observe(
        "room/activity",
        at_ms * 1_000,
        format!(r#"{{"state":"{state}","for_s":0,"sitting_s":600,"baseline":{baseline}}}"#)
            .as_bytes(),
        Some(3_000),
    );
}

/// The reviewer's P3 on #1938: a run begun before the sitting's baseline
/// was in (`at_desk`, `baseline` false) is not noticed by the baseline
/// coming in and saying `head_down`: the person did nothing. Standing up
/// still notices it.
#[test]
fn a_baseline_coming_in_mid_run_is_no_noticing() {
    let dir = tempfile::tempdir().unwrap();
    for (stood, noticed) in [(false, false), (true, true)] {
        let mut engine = Engine::new(vec![resting_skill(dir.path(), 1)], true);
        faces(&mut engine, 0, &seated(false));
        activity_with(&mut engine, 0, "at_desk", false);
        assert_eq!(stuffy(&mut engine, 0).len(), 1);
        activity_with(&mut engine, 3_000, "head_down", true);
        if stood {
            engine.observe("room/stood_up", 5_000_000, br#"{"sitting_s":600}"#, None);
        }
        engine.tick(10_001_000);
        assert_eq!(
            engine.resting_until("sip", 11_000_000).is_none(),
            noticed,
            "stood up: {stood}"
        );
    }
}

/// #1685, the eyes' word (#1678): a run is noticed by the person standing up
/// and leaving (`room/stood_up`), or by any change in what `room/activity`
/// says they are doing from what it said as the run began (looking up from
/// the page, leaning in), and `away` is gone; the same activity all through,
/// someone still and turned away, is not noticed, and a skill resting after
/// one rests. These topics are the program's own reading for a `[rest]`.
#[test]
fn a_run_is_noticed_by_the_eyes_activity_changing_or_a_stand_up() {
    let dir = tempfile::tempdir().unwrap();
    let topics = Engine::new(vec![resting_skill(dir.path(), 1)], true).topics();
    assert!(topics.contains(&"room/activity".to_owned()), "{topics:?}");
    assert!(topics.contains(&"room/stood_up".to_owned()), "{topics:?}");
    for (how, after, noticed) in [
        ("the same", None, false),
        ("looked up", Some("at_desk"), true),
        ("leaned in", Some("leaning_in"), true),
        ("away", Some("away"), true),
        ("stood up", None, true),
    ] {
        let mut engine = Engine::new(vec![resting_skill(dir.path(), 1)], true);
        faces(&mut engine, 0, &seated(false));
        activity(&mut engine, 0, "head_down");
        assert_eq!(stuffy(&mut engine, 0).len(), 1, "{how}");
        activity(&mut engine, 3_000, "head_down");
        match (how, after) {
            ("stood up", _) => {
                engine.observe("room/stood_up", 5_000_000, br#"{"sitting_s":600}"#, None);
            }
            (_, Some(state)) => activity(&mut engine, 5_000, state),
            _ => activity(&mut engine, 5_000, "head_down"),
        }
        // After its while, nothing counts: looking up then.
        engine.tick(10_001_000);
        activity(&mut engine, 10_500, "at_desk");
        assert_eq!(
            engine.resting_until("sip", 11_000_000).is_none(),
            noticed,
            "{how}"
        );
    }
}

/// The peer read's P2 on #1807, the program: guard mode counts only while
/// the ring shows its mark. Before the ring first says it shows, a visit
/// is not counted (reviewer-two on #1937). Told the mark is outranked by another program's
/// light (Light out's, as the desk empties), the program gives the mark back
/// and asks for it again with a new claim; until the ring says it is shown
/// again (`light/reached`), a visit is not counted and nothing is texted;
/// shown, the next visit is.
#[test]
fn guard_mode_counts_only_while_its_mark_shows_and_asks_for_it_again() {
    use lamp_msgs::{LightOutranked, LightReached, MessageOut, RoomPresence};
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("gs")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    copy(
        &skills_root().join("guard-mode"),
        &root.join("skills/guard-mode"),
    );
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut requests = bus.subscribe(LightRequest::TOPIC, "ring").unwrap();
    let mut texts = bus.subscribe(MessageOut::TOPIC, "phone").unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut presence = bus
        .publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")
        .unwrap();
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut outranked = bus
        .publisher_declared(
            LightOutranked::TOPIC,
            &LightOutranked::declaration(),
            "ring",
        )
        .unwrap();
    let mut reached = bus
        .publisher_declared(LightReached::TOPIC, &LightReached::declaration(), "ring")
        .unwrap();
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--boot-id".as_ref(),
                OsStr::new("boot-test"),
            ])
            .args(clock.args())
            .env("LAMP_LIGHT_REQUESTS", "on")
            .env_remove("LAMP_SKILLS_ASK")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("call.sock").exists()
        || bus.subscribers(RoomPresence::TOPIC).unwrap().is_empty()
        || bus.subscribers(Speech::TOPICS[0]).unwrap().is_empty()
    {
        assert!(Instant::now() < deadline, "guard mode was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let next = |subscriber: &mut lamp_bus::Subscriber, within: Duration| {
        let until = Instant::now() + within;
        loop {
            if let Some(message) = subscriber.recv(Duration::from_millis(50)).unwrap() {
                break Some(message);
            }
            if Instant::now() >= until {
                break None;
            }
        }
    };
    let say = |presence: &mut lamp_bus::Publisher, someone: bool| {
        presence
            .publish_json(
                1,
                &RoomPresence {
                    someone,
                    nobody_s: if someone { 0 } else { 20 },
                    by: someone.then_some(lamp_msgs::SeenBy::Voice),
                },
            )
            .unwrap();
        clock.skip(Duration::ZERO);
    };
    // A visit: they leave, someone comes for two minutes and goes.
    let visit = |presence: &mut lamp_bus::Publisher| {
        say(presence, false);
        say(presence, true);
        clock.skip(Duration::from_secs(120));
        say(presence, true);
        say(presence, false);
    };
    let asked = heard
        .publish_json(
            1,
            &Speech {
                text: "Lamp, keep an eye on things while I'm out".into(),
                finished: true,
                locale: None,
                request: None,
            },
        )
        .unwrap();
    assert_eq!(asked.delivered, 1, "the words reached lamp-skills");
    // Taken in before the call: the skip's answer says so.
    clock.skip(Duration::ZERO);
    let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
    writeln!(
        &stream,
        r#"{{"op":"call","name":"keep_watch","args":{{"turn":"on"}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    assert!(line.contains(r#""ok":true"#), "{line}");
    let mark: LightRequest = next(&mut requests, Duration::from_secs(5))
        .expect("the mark")
        .parse()
        .unwrap();
    let source = mark.claim.source.clone();
    assert_eq!(source, "skill:guard-mode");
    // A visit while the ring goes on saying the mark shows.
    let shown_visit = |presence: &mut lamp_bus::Publisher,
                       reached: &mut lamp_bus::Publisher,
                       events: &mut lamp_bus::Subscriber| {
        say(presence, false);
        say(presence, true);
        clock.skip(Duration::from_secs(120));
        shows_again_after_expiry(reached, &mark, events);
        say(presence, true);
        say(presence, false);
    };
    // The ring has not said yet that the mark shows (reviewer-two on
    // #1937): a visit is not counted.
    visit(&mut presence);
    assert!(next(&mut texts, ONE_PASS).is_none());
    // The old claim's renewals while the clock went on: not the test's.
    while next(&mut requests, Duration::from_millis(300)).is_some() {}
    // Another program's light over it: given back, and asked for anew.
    outranked
        .publish_json(
            1,
            &LightOutranked {
                source: source.clone(),
                by: "skill:light-out".into(),
            },
        )
        .unwrap();
    // Read until both have come, not until 2 s of quiet.
    let until = Instant::now() + Duration::from_secs(5);
    let mut asked = Vec::new();
    while !given_back_and_asked(&asked, lamp_ipc::monotonic_us())
        && let Some(message) = next(
            &mut requests,
            until.saturating_duration_since(Instant::now()),
        )
    {
        asked.push(message.parse::<LightRequest>().unwrap());
    }
    assert!(
        given_back_and_asked(&asked, lamp_ipc::monotonic_us())
            && asked.last().is_some_and(|last| last.light == mark.light),
        "given back and asked again: {asked:?}"
    );
    // Not yet said shown again: a visit is not counted.
    visit(&mut presence);
    assert!(next(&mut texts, ONE_PASS).is_none());
    // Shown: the next visit is.
    reached
        .publish_json(
            1,
            &LightReached {
                source,
                light: mark.light.clone(),
            },
        )
        .unwrap();
    watch_said(
        &mut events,
        "its mark shows: counting visits",
        "initial or re-asked mark",
    );
    clock.skip(Duration::from_secs(600));
    shows_again_after_expiry(&mut reached, &mark, &mut events);
    shown_visit(&mut presence, &mut reached, &mut events);
    let text: MessageOut = next(&mut texts, Duration::from_secs(5))
        .expect("a text once the mark shows")
        .parse()
        .unwrap();
    assert!(text.text.ends_with(", for about 2 minutes."), "{text:?}");
}

/// The first builder's ruling on #1937, the program: the person's own light
/// over guard mode's mark ("turn the light off" on the way out) is never
/// asked over. The watch pauses: no new claim, no visit counted, and one
/// text, "I've paused watching while your light is off." Their light going
/// on again alone does not resume it. Asked again in words, it goes on: its
/// mark given back and asked for anew, and counting once the ring shows it.
#[test]
fn guard_mode_pauses_under_the_persons_light_until_they_ask_again() {
    use lamp_msgs::{LightOutranked, LightReached, MessageOut, RoomPresence};
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("gp")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    copy(
        &skills_root().join("guard-mode"),
        &root.join("skills/guard-mode"),
    );
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut requests = bus.subscribe(LightRequest::TOPIC, "ring").unwrap();
    let mut texts = bus.subscribe(MessageOut::TOPIC, "phone").unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut presence = bus
        .publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")
        .unwrap();
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut outranked = bus
        .publisher_declared(
            LightOutranked::TOPIC,
            &LightOutranked::declaration(),
            "ring",
        )
        .unwrap();
    let mut reached = bus
        .publisher_declared(LightReached::TOPIC, &LightReached::declaration(), "ring")
        .unwrap();
    let mut state = bus
        .publisher_declared(Light::TOPICS[1], &Light::declaration(), "actions")
        .unwrap();
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--boot-id".as_ref(),
                OsStr::new("boot-test"),
            ])
            .args(clock.args())
            .env("LAMP_LIGHT_REQUESTS", "on")
            .env_remove("LAMP_SKILLS_ASK")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("call.sock").exists()
        || bus.subscribers(RoomPresence::TOPIC).unwrap().is_empty()
        || bus.subscribers(Speech::TOPICS[0]).unwrap().is_empty()
    {
        assert!(Instant::now() < deadline, "guard mode was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let next = |subscriber: &mut lamp_bus::Subscriber, within: Duration| {
        let until = Instant::now() + within;
        loop {
            if let Some(message) = subscriber.recv(Duration::from_millis(50)).unwrap() {
                break Some(message);
            }
            if Instant::now() >= until {
                break None;
            }
        }
    };
    let say = |presence: &mut lamp_bus::Publisher, someone: bool| {
        presence
            .publish_json(
                1,
                &RoomPresence {
                    someone,
                    nobody_s: if someone { 0 } else { 20 },
                    by: someone.then_some(lamp_msgs::SeenBy::Voice),
                },
            )
            .unwrap();
        clock.skip(Duration::ZERO);
    };
    // A visit: they leave, someone comes for two minutes and goes.
    let visit = |presence: &mut lamp_bus::Publisher| {
        say(presence, false);
        say(presence, true);
        clock.skip(Duration::from_secs(120));
        say(presence, true);
        say(presence, false);
    };
    let speak = |heard: &mut lamp_bus::Publisher| {
        let asked = heard
            .publish_json(
                1,
                &Speech {
                    text: "Lamp, keep an eye on things while I'm out".into(),
                    finished: true,
                    locale: None,
                    request: None,
                },
            )
            .unwrap();
        assert_eq!(asked.delivered, 1, "the words reached lamp-skills");
        // Taken in before the call: the skip's answer says so.
        clock.skip(Duration::ZERO);
    };
    let turn_on = || {
        let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
        writeln!(
            &stream,
            r#"{{"op":"call","name":"keep_watch","args":{{"turn":"on"}}}}"#
        )
        .unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        line
    };
    speak(&mut heard);
    assert!(turn_on().contains(r#""ok":true"#));
    let mark: LightRequest = next(&mut requests, Duration::from_secs(5))
        .expect("the mark")
        .parse()
        .unwrap();
    let source = mark.claim.source.clone();
    // A visit while the ring goes on saying the mark shows.
    let shown_visit = |presence: &mut lamp_bus::Publisher,
                       reached: &mut lamp_bus::Publisher,
                       events: &mut lamp_bus::Subscriber| {
        say(presence, false);
        say(presence, true);
        clock.skip(Duration::from_secs(120));
        shows_again_after_expiry(reached, &mark, events);
        say(presence, true);
        say(presence, false);
    };
    // The person's own light over it: no new claim, paused, one line.
    outranked
        .publish_json(
            1,
            &LightOutranked {
                source: source.clone(),
                by: LightOutranked::PERSON.into(),
            },
        )
        .unwrap();
    let paused: MessageOut = next(&mut texts, Duration::from_secs(3))
        .expect("the pause's line")
        .parse()
        .unwrap();
    assert_eq!(paused.text, "I've paused watching while your light is off.");
    assert!(
        next(&mut requests, ONE_PASS).is_none(),
        "no claim over the person's light"
    );
    // Paused: a visit is not counted.
    visit(&mut presence);
    assert!(next(&mut texts, ONE_PASS).is_none());
    // Their light on again, unasked: still paused, no claim, no counting.
    state
        .publish_json(1, &Light::new(true, "white", 5).unwrap())
        .unwrap();
    // Keep the original 500 ms allowance after light-on as a no-text
    // observation, before the next visit and its separate ONE_PASS check.
    assert!(
        next(&mut texts, Duration::from_millis(500)).is_none(),
        "light on alone must leave watching paused"
    );
    clock.skip(Duration::from_secs(600));
    visit(&mut presence);
    assert!(next(&mut texts, ONE_PASS).is_none());
    let since: Vec<LightRequest> = std::iter::from_fn(|| next(&mut requests, Duration::ZERO))
        .map(|message| message.parse().unwrap())
        .collect();
    // Only the old claim's renewals: nothing given back, so no new claim.
    let now = lamp_ipc::monotonic_us();
    assert!(
        since
            .iter()
            .all(|asked| asked.claim.holds_at("boot-test", now) && asked.light == mark.light),
        "no claim over the person's light: {since:?}"
    );
    // Asked again in words: the mark asked for anew, counting once shown.
    speak(&mut heard);
    let again = turn_on();
    assert!(again.contains("again"), "{again}");
    // Read until both have come, not until 2 s of quiet.
    let until = Instant::now() + Duration::from_secs(5);
    let mut asked = Vec::new();
    while !given_back_and_asked(&asked, lamp_ipc::monotonic_us())
        && let Some(message) = next(
            &mut requests,
            until.saturating_duration_since(Instant::now()),
        )
    {
        asked.push(message.parse::<LightRequest>().unwrap());
    }
    assert!(
        given_back_and_asked(&asked, lamp_ipc::monotonic_us()),
        "given back and asked anew: {asked:?}"
    );
    reached
        .publish_json(
            1,
            &LightReached {
                source,
                light: mark.light.clone(),
            },
        )
        .unwrap();
    watch_said(
        &mut events,
        "its mark shows: counting visits",
        "initial or re-asked mark",
    );
    clock.skip(Duration::from_secs(600));
    shows_again_after_expiry(&mut reached, &mark, &mut events);
    shown_visit(&mut presence, &mut reached, &mut events);
    let text: MessageOut = next(&mut texts, Duration::from_secs(5))
        .expect("a text once asked again and shown")
        .parse()
        .unwrap();
    assert!(text.text.ends_with(", for about 2 minutes."), "{text:?}");
}

/// Third's privacy read on #1963, the program: on a lamp the ring says
/// guard mode's mark shows again after each renewal. When it goes quiet
/// (the ring worker stopped, or it forgot the claim) and no
/// `light/outranked` comes, the program goes on renewing the mark, and once
/// the ring's last word is 30 s old it takes the mark as hidden:
/// `skills/events` says so, and a visit is not counted or texted. The
/// ring's next word counts again.
#[test]
fn guard_mode_counts_nothing_once_the_ring_has_not_confirmed_its_mark_for_30_s() {
    use lamp_msgs::{LightReached, MessageOut, RoomPresence};
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("gq")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    copy(
        &skills_root().join("guard-mode"),
        &root.join("skills/guard-mode"),
    );
    let bus = Bus::new(root.join("bus")).unwrap();
    let mut requests = bus.subscribe(LightRequest::TOPIC, "ring").unwrap();
    let mut texts = bus.subscribe(MessageOut::TOPIC, "phone").unwrap();
    let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
    let mut presence = bus
        .publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")
        .unwrap();
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut reached = bus
        .publisher_declared(LightReached::TOPIC, &LightReached::declaration(), "ring")
        .unwrap();
    let tools = root.join("tools");
    let clock = Clock::at(root);
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                root.join("skills").as_os_str(),
                "--bus-root".as_ref(),
                root.join("bus").as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--boot-id".as_ref(),
                OsStr::new("boot-test"),
            ])
            .args(clock.args())
            .env("LAMP_LIGHT_REQUESTS", "on")
            .env_remove("LAMP_SKILLS_ASK")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("call.sock").exists()
        || bus.subscribers(RoomPresence::TOPIC).unwrap().is_empty()
        || bus.subscribers(Speech::TOPICS[0]).unwrap().is_empty()
    {
        assert!(Instant::now() < deadline, "guard mode was never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let next = |subscriber: &mut lamp_bus::Subscriber, within: Duration| {
        let until = Instant::now() + within;
        loop {
            if let Some(message) = subscriber.recv(Duration::from_millis(50)).unwrap() {
                break Some(message);
            }
            if Instant::now() >= until {
                break None;
            }
        }
    };
    let say = |presence: &mut lamp_bus::Publisher, someone: bool| {
        presence
            .publish_json(
                1,
                &RoomPresence {
                    someone,
                    nobody_s: if someone { 0 } else { 20 },
                    by: someone.then_some(lamp_msgs::SeenBy::Voice),
                },
            )
            .unwrap();
        clock.skip(Duration::ZERO);
    };
    let asked = heard
        .publish_json(
            1,
            &Speech {
                text: "Lamp, keep an eye on things while I'm out".into(),
                finished: true,
                locale: None,
                request: None,
            },
        )
        .unwrap();
    assert_eq!(asked.delivered, 1, "the words reached lamp-skills");
    // Taken in before the call: the skip's answer says so.
    clock.skip(Duration::ZERO);
    let stream = UnixStream::connect(tools.join("call.sock")).unwrap();
    writeln!(
        &stream,
        r#"{{"op":"call","name":"keep_watch","args":{{"turn":"on"}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    assert!(line.contains(r#""ok":true"#), "{line}");
    let mark: LightRequest = next(&mut requests, Duration::from_secs(5))
        .expect("the mark")
        .parse()
        .unwrap();
    // Shown, and the desk empty: keeping watch.
    still_shows(&mut reached, &mark, &mut events, "initial mark");
    say(&mut presence, false);
    // The ring goes quiet: 31 s of the mark's renewals, each asked of the
    // ring on the same claim, and no word that it shows.
    // Keep the original 500 ms quiet observation and check every request.
    // A publication does not acknowledge the renewal worker's next wait.
    let mut renewals = 0;
    for _ in 0..3 {
        clock.skip(Duration::from_secs(10));
        while let Some(message) = next(&mut requests, Duration::from_millis(500)) {
            let asked: LightRequest = message.parse().unwrap();
            assert!(
                asked.light == mark.light
                    && asked.claim.holds_at("boot-test", lamp_ipc::monotonic_us()),
                "a renewal: {asked:?}"
            );
            renewals += 1;
        }
    }
    assert!(renewals >= 3, "renewed {renewals} times");
    clock.skip(Duration::from_secs(1));
    let said = std::iter::from_fn(|| next(&mut events, Duration::from_secs(2)))
        .map(|message| message.parse::<SkillEvent>().unwrap().why)
        .find(|why| why == "its mark has not been confirmed for 30 s: no visit counted");
    assert!(said.is_some(), "the mark unconfirmed, said");
    // A visit now: not counted, nothing texted.
    say(&mut presence, true);
    say(&mut presence, false);
    assert!(next(&mut texts, ONE_PASS).is_none());
    // The ring's word again: the next visit is counted.
    still_shows(&mut reached, &mark, &mut events, "mark after unconfirmed");
    say(&mut presence, true);
    say(&mut presence, false);
    let text: MessageOut = next(&mut texts, Duration::from_secs(5))
        .expect("a text once the ring says the mark shows again")
        .parse()
        .unwrap();
    assert!(text.text.ends_with(", for under a minute."), "{text:?}");
}

/// A haze at the desk, for the other member of a group: `air/state`'s
/// PM2.5 above 100.
fn hazy_skill(dir: &Path, name: &str, top: &str) -> lamp_skills::Skill {
    load(&skill_with(
        dir,
        name,
        &format!(
            "{top}\n[trigger]\ntopic = \"air/state\"\nfield = \"pm2_5\"\nabove = 100\ncooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ colour = \"warm\", for = \"5s\" }}\n"
        ),
    ))
    .unwrap()
}

/// The skills a hazy reading at `at_ms` starts.
fn hazy(engine: &mut Engine, at_ms: u64) -> Vec<String> {
    engine
        .observe("air/state", at_ms * 1_000, br#"{"pm2_5":150}"#, None)
        .into_iter()
        .filter(|run| !run.calls.is_empty())
        .map(|run| run.skill)
        .collect()
}

/// #1685: a group's hour goes first to the member that has waited for it
/// longest and still waits, not to the first in folder order; one that has
/// stopped waiting (held back for it no more within
/// `BUDGET_WAIT_LIVE_US`) holds nobody back.
#[test]
fn a_groups_hour_goes_to_the_member_waiting_longest_while_it_waits() {
    let dir = tempfile::tempdir().unwrap();
    let group = "[budget]\ngroup = \"g\"\nper_hour = 1";
    let skills = || {
        vec![
            nudge_skill(dir.path(), "a", group, "cooldown = \"1h\""),
            hazy_skill(dir.path(), "b", group),
        ]
    };
    let minute = 60_000;
    let mut engine = Engine::new(skills(), true);
    assert_eq!(stuffy(&mut engine, 0), ["a"]);
    // B waits from minute 10, and still at 59.
    assert!(hazy(&mut engine, 10 * minute).is_empty());
    assert!(hazy(&mut engine, 59 * minute).is_empty());
    // At 60 the hour is free and A is due again, first in order: B goes.
    assert!(stuffy(&mut engine, 60 * minute).is_empty());
    assert_eq!(hazy(&mut engine, 60 * minute), ["b"]);
    // A waited from 60: its at 120.
    assert_eq!(stuffy(&mut engine, 120 * minute), ["a"]);
    // B held back at 10, then its air cleared: nothing waits at 60.
    let mut engine = Engine::new(skills(), true);
    assert_eq!(stuffy(&mut engine, 0), ["a"]);
    assert!(hazy(&mut engine, 10 * minute).is_empty());
    assert_eq!(stuffy(&mut engine, 60 * minute), ["a"]);
}

/// The owner, 27 Nov at lamp-06c1: "drop all the max-per-day", "drop all
/// the other in view, no need", "drop all the share budget, there should be
/// no shared budget", "drop all the quiet hour 8-22 or anything, user can
/// work late". The eight wellbeing nudges in the product, Posture's too
/// (#8377), with `LAMP_NUDGES_PRESENT` on and off alike: no budget, no daily most, no
/// rest after ignored nudges, no quiet hours or hours (Wind down keeps its
/// 22:00 to 23:00 window), no "nobody else in view", and the lamp's own
/// last words 10 s back, not 30. Their one `wellbeing_nudges` is shared by
/// their `[stop] group`, with A meal check's and Quiet focus's.
#[test]
fn the_wellbeing_nudges_have_no_budget_cap_hours_or_others_in_view() {
    let names = [
        "comfort-break",
        // Posture too (#8377): in the wellbeing `[stop] group`, no budget.
        "posture",
        "rest-your-eyes",
        "sip-of-water",
        "sit-back",
        "stand-up",
        "stretch-break",
        "wind-down",
    ];
    for name in names {
        for present in [true, false] {
            let skill = lamp_skills::load_with(&skills_root().join(name), present).unwrap();
            assert_eq!(skill.budget, None, "{name} {present}");
            assert_eq!(skill.most_a_day, None, "{name} {present}");
            assert_eq!(skill.rest, None, "{name} {present}");
            if name != "stretch-break" {
                let stop = skill.stop.as_ref().unwrap();
                assert_eq!(stop.tool, "wellbeing_nudges", "{name}");
                assert_eq!(stop.group.as_deref(), Some("wellbeing"), "{name}");
            }
        }
        let file = fs::read_to_string(skills_root().join(name).join("skill.toml")).unwrap();
        let toml: toml::Value = toml::from_str(&file).unwrap();
        for table in [&toml, toml.get("present").unwrap_or(&toml)] {
            for key in ["quiet", "budget", "rest", "most_a_day"] {
                assert!(table.get(key).is_none(), "{name}: {key}");
            }
            assert_eq!(
                table.get("active").is_some(),
                name == "wind-down" && std::ptr::eq(table, &toml),
                "{name}: active"
            );
        }
        // Read the rules only, never a comment: Posture's (#8377) names
        // `faces_at_most` to say it has none.
        let rules: String = file
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!rules.contains("faces_at_most"), "{name}");
        assert!(!rules.contains("for = \"30s\""), "{name}");
    }
    // Every wellbeing skill loads beside the others: the nudges' `[stop]
    // group` shares the function with A meal check's and Quiet focus's
    // `[budget]` group of the same name.
    let (loaded, errors) = load_all(&skills_root());
    // (A comfort break is off in its own file, on by its `[present]`.)
    for name in [
        "meal-check",
        "quiet-focus",
        "sip-of-water",
        "sit-back",
        "wind-down",
    ] {
        assert!(
            loaded.iter().any(|skill| skill.name == name),
            "{name}: {errors:?}"
        );
    }
    let tools = tools_file(&loaded);
    let shared = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|tool| tool["name"] == "wellbeing_nudges")
        .count();
    assert_eq!(shared, 1, "{tools}");
}

/// The owner, 27 Nov: "there should be no shared budget". Two wellbeing
/// nudges due within minutes of each other both speak, with
/// `LAMP_NUDGES_PRESENT` on and off: Rest your eyes and A sip of water, both
/// due at 30 minutes, both speak, and Stretch break at 50, Stand up at 70.
/// The owner, 27 Nov (rule 8, never a machine reading out a list): two
/// different wellbeing nudges never start within a minute of each other
/// (`[stop] apart`), so the second due at 30 waits that minute and comes
/// then, not dropped; an hour since #9053 (the owner, 30 Nov), each in
/// turn by who has waited longest.
#[test]
fn two_wellbeing_nudges_within_minutes_both_speak() {
    for present in [true, false] {
        let skills: Vec<lamp_skills::Skill> = [
            "rest-your-eyes",
            "sip-of-water",
            "stretch-break",
            "stand-up",
        ]
        .iter()
        .map(|name| lamp_skills::load_with(&skills_root().join(name), present).unwrap())
        .collect();
        let mut engine = Engine::new(skills, true);
        // 10:00 local at 0 s.
        engine.clock(0, 0, 36_000_000);
        engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
        let mut nudged: Vec<(u64, String)> = Vec::new();
        for second in 0..=215 * 60u64 {
            let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
            let faces = format!(
                r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
                left + 0.3
            );
            for run in engine.observe(
                "humans/faces/tracked",
                second * 1_000_000,
                faces.as_bytes(),
                None,
            ) {
                if run.calls.iter().any(|call| matches!(call, Call::Say(_))) {
                    nudged.push((second, run.skill));
                }
            }
        }
        // Never two nudges within an hour, the same skill's included
        // (#9053, the owner's 17:55 call on 30 Nov: at most 1 an hour,
        // shared by all of them; Seventh's P2 on #9062).
        for pair in nudged.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= 3600, "{present}: {nudged:?}");
        }
        // Each skill's first: with the switch, A sip of water comes again
        // while they stay, but never within the hour.
        let mut first: Vec<(u64, &str)> = Vec::new();
        for (second, skill) in &nudged {
            if !first.iter().any(|(_, seen)| seen == skill) {
                first.push((*second, skill.as_str()));
            }
        }
        first.sort();
        let names: Vec<&str> = first.iter().map(|(_, skill)| *skill).collect();
        assert_eq!(
            names,
            [
                "rest-your-eyes",
                "sip-of-water",
                "stretch-break",
                "stand-up"
            ],
            "{present}: {nudged:?}"
        );
        // Both due at 30: the first then, the second an hour later, held
        // that gap and no longer (#9053; 10 minutes, a minute before); the
        // stretch (due at 50) and the stand (at 70) each an hour after.
        assert!((30 * 60..30 * 60 + 5).contains(&first[0].0), "{nudged:?}");
        for pair in first.windows(2) {
            assert!(
                (pair[0].0 + 3600..pair[0].0 + 3605).contains(&pair[1].0),
                "{present}: {nudged:?}"
            );
        }
    }
}

/// The owner, 27 Nov: "the sip of water, make it 30m cooldown". With
/// `LAMP_NUDGES_PRESENT=on`, as the product runs, A sip of water comes at 30
/// minutes at the desk, not at 29, and again an hour later, not sooner: its
/// cooldown held to the wellbeing lines' hour, which holds the same skill
/// too (#9053, the owner's 17:55 call on 30 Nov; Seventh's P2 on #9062),
/// with the eyes' `sitting_s` and lamp-seen's `drank_s_ago` (no drink seen)
/// counting the same sitting.
#[test]
fn with_the_switch_a_sip_comes_at_30_minutes_and_again_an_hour_later() {
    let sip = lamp_skills::load_with(&skills_root().join("sip-of-water"), true).unwrap();
    let mut engine = Engine::new(vec![sip], true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut said = Vec::new();
    for second in 0..=100 * 60u64 {
        let now = second * 1_000_000;
        let mut runs = Vec::new();
        if second % 30 == 0 {
            let doing = format!(
                r#"{{"drank_s_ago":{second},"ate_s_ago":{second},"break_s_ago":{second},"last":"none","confidence":0.9}}"#
            );
            runs.extend(engine.observe("humans/doing", now, doing.as_bytes(), Some(90_000)));
            let activity = format!(r#"{{"state":"at_desk","baseline":true,"sitting_s":{second}}}"#);
            runs.extend(engine.observe("room/activity", now, activity.as_bytes(), None));
        }
        let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        runs.extend(engine.observe("humans/faces/tracked", now, faces.as_bytes(), None));
        if runs
            .iter()
            .any(|run| run.calls.iter().any(|call| matches!(call, Call::Say(_))))
        {
            said.push(second);
        }
    }
    assert_eq!(said.len(), 2, "{said:?}");
    assert!((30 * 60..31 * 60).contains(&said[0]), "{said:?}");
    let again = said[1] - said[0];
    assert!((60 * 60..61 * 60).contains(&again), "{said:?}");
}

/// The Reviewer-lead's P2 on #8868: Rest your eyes, in no budget since the
/// owner's 27 Nov call, lets its 30-minute line go unsaid (the voice busy):
/// its cooldown is given back and its chance kept, so the line comes at the
/// trigger's next message, and again after that one is heard, while they
/// stay; not only after they leave. Heard at 30, the next waits its 45
/// minutes, held to the wellbeing lines' hour (#9053), to 90. (In place of the budget's
/// `with_the_switch_an_unsaid_nudge_gives_its_place_in_the_hour_back`.)
#[test]
fn with_the_switch_an_unsaid_nudge_gives_its_cooldown_back_and_comes_again_while_they_stay() {
    for unheard in [true, false] {
        let skill = lamp_skills::load_with(&skills_root().join("rest-your-eyes"), true).unwrap();
        let mut engine = Engine::new(vec![skill], true);
        // 10:00 local at 0 s.
        engine.clock(0, 0, 36_000_000);
        let mut runs: Vec<u64> = Vec::new();
        for second in 0..=100 * 60u64 {
            let now = second * 1_000_000;
            engine.observe("voice/state", now, br#"{"state":"resting"}"#, None);
            let activity = format!(r#"{{"state":"at_desk","baseline":true,"sitting_s":{second}}}"#);
            engine.observe("room/activity", now, activity.as_bytes(), None);
            for run in engine.observe(
                "humans/faces/tracked",
                now,
                br#"{"faces":[{"id":"a1","xmin":0.3,"ymin":0.2,"xmax":0.6,"ymax":0.6,"confidence":0.9}]}"#,
                None,
            ) {
                if run
                    .calls
                    .iter()
                    .any(|call| matches!(call, Call::Say(_) | Call::Words(_)))
                {
                    runs.push(second / 60);
                    if unheard && runs.len() == 1 {
                        assert_eq!(engine.unsaid(&run.skill, now), None);
                    }
                }
            }
        }
        // Its 45 minutes held to the wellbeing lines' hour from the line
        // heard, its own included (#9053, Seventh's P2 on #9062).
        if unheard {
            assert_eq!(runs.len(), 3, "{runs:?}");
            assert_eq!(runs[0], 30, "{runs:?}");
            assert!((30..=31).contains(&runs[1]), "{runs:?}");
            assert!((90..=91).contains(&runs[2]), "{runs:?}");
        } else {
            assert_eq!(runs, [30, 90], "heard, it waits the hour");
        }
    }
}

/// The Reviewer-lead's HOLD on #8868, the owner's call (27 Nov, ~17:15:
/// "Retry no sooner than 30 s"): a lamp whose voice refuses each say from 30
/// minutes for another reason than the slide or a mute (#9053: those let it
/// pass), so each line is never heard and keeps its chance, but Rest your
/// eyes turns to them again no sooner than 30 s after each try, never at
/// every face message.
#[test]
fn an_unheard_nudge_retries_no_sooner_than_30_s() {
    let skill = lamp_skills::load_with(&skills_root().join("rest-your-eyes"), true).unwrap();
    let mut engine = Engine::new(vec![skill], true);
    engine.clock(0, 0, 36_000_000);
    let mut tries: Vec<u64> = Vec::new();
    for second in 0..=35 * 60u64 {
        let now = second * 1_000_000;
        engine.observe("voice/state", now, br#"{"state":"resting"}"#, None);
        for run in engine.observe(
            "humans/faces/tracked",
            now,
            br#"{"faces":[{"id":"a1","xmin":0.3,"ymin":0.2,"xmax":0.6,"ymax":0.6,"confidence":0.9}]}"#,
            None,
        ) {
            if run.calls.iter().any(|call| matches!(call, Call::Say(_))) {
                tries.push(second);
                // The say refused for another reason (the voice busy, not
                // the slide or a mute, #9053): never heard.
                engine.unsaid(&run.skill, now);
            }
        }
    }
    assert_eq!(tries.first(), Some(&(30 * 60)), "{tries:?}");
    // Five minutes muted: tried again, each 30 s at the soonest.
    assert!(tries.len() >= 5, "{tries:?}");
    for pair in tries.windows(2) {
        assert!(pair[1] - pair[0] >= 30, "{tries:?}");
        assert!(pair[1] - pair[0] <= 31, "{tries:?}");
    }
}

/// Twelve's HOLD on #8868 (rule 8, a living thing, not a machine): a lamp
/// muted at 30 minutes, with Rest your eyes and A sip of water due
/// together there and Stretch break at 50. Each line is never heard and
/// keeps its chance, with no cap on its tries (the owner: "No limit"), but
/// two different nudges' tries are never within the gap of each other (a
/// minute, the owner's; an hour since #9053), so they never fire in a
/// burst; each has its turn, the one that waited longest first, and one
/// nudge's own tries are 30 s apart at the soonest.
#[test]
fn unheard_nudges_due_together_retry_a_minute_apart_and_each_retries() {
    let skills: Vec<lamp_skills::Skill> = ["rest-your-eyes", "sip-of-water", "stretch-break"]
        .iter()
        .map(|name| lamp_skills::load_with(&skills_root().join(name), true).unwrap())
        .collect();
    let mut engine = Engine::new(skills, true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut tries: Vec<(u64, String)> = Vec::new();
    for second in 0..=215 * 60u64 {
        let now = second * 1_000_000;
        let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        for run in engine.observe("humans/faces/tracked", now, faces.as_bytes(), None) {
            if run.calls.iter().any(|call| matches!(call, Call::Say(_))) {
                tries.push((second, run.skill.clone()));
                // The say refused for another reason (the voice busy, not
                // the slide or a mute, #9053): never heard.
                engine.unsaid(&run.skill, now);
            }
        }
    }
    // Never two different nudges' tries within an hour (#9053).
    for (at, (second, skill)) in tries.iter().enumerate() {
        for (other_second, other) in &tries[at + 1..] {
            if other != skill {
                assert!(other_second - second >= 3600, "{tries:?}");
            }
        }
    }
    // One nudge's own tries: 30 s apart at the soonest.
    for name in ["rest-your-eyes", "sip-of-water", "stretch-break"] {
        let mine: Vec<u64> = tries
            .iter()
            .filter(|(_, skill)| skill == name)
            .map(|(second, _)| *second)
            .collect();
        // Each has its turn while they sit, unheard.
        assert!(!mine.is_empty(), "{name}: {tries:?}");
        for pair in mine.windows(2) {
            assert!(pair[1] - pair[0] >= 30, "{name}: {tries:?}");
        }
    }
    let first = |name: &str| tries.iter().find(|(_, skill)| skill == name).unwrap().0;
    assert!(
        (30 * 60..30 * 60 + 5).contains(&first("rest-your-eyes")),
        "{tries:?}"
    );
    assert!(
        (90 * 60..90 * 60 + 5).contains(&first("sip-of-water")),
        "{tries:?}"
    );
}

/// The Reviewer-lead's P3 on #8868: a `[stop] group` member with no `apart`
/// of its own (Posture, once #8377 lands: no nudge) is never held a minute
/// by another member's, nor holds one. A sip of water with its `apart`
/// taken out, due at 30 with Rest your eyes, speaks at 30 beside it.
#[test]
fn a_group_member_with_no_apart_of_its_own_is_never_held_a_minute() {
    let dir = tempfile::tempdir().unwrap();
    let sip = dir.path().join("sip-of-water");
    copy(&skills_root().join("sip-of-water"), &sip);
    // Its `per_day` goes too: it goes only with an `apart` (#9053).
    let toml: String = fs::read_to_string(sip.join("skill.toml"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("apart =") && !line.starts_with("per_day ="))
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(sip.join("skill.toml"), toml).unwrap();
    let skills = vec![
        lamp_skills::load_with(&skills_root().join("rest-your-eyes"), true).unwrap(),
        lamp_skills::load_with(&sip, true).unwrap(),
    ];
    assert_eq!(skills[1].stop.as_ref().map(|stop| stop.apart_us), Some(0));
    let mut engine = Engine::new(skills, true);
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut first: Vec<(u64, String)> = Vec::new();
    for second in 0..=33 * 60u64 {
        let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        for run in engine.observe(
            "humans/faces/tracked",
            second * 1_000_000,
            faces.as_bytes(),
            None,
        ) {
            if run.calls.iter().any(|call| matches!(call, Call::Say(_)))
                && !first.iter().any(|(_, seen)| *seen == run.skill)
            {
                first.push((second, run.skill));
            }
        }
    }
    assert_eq!(first.len(), 2, "{first:?}");
    // Both at 30, whichever went first: neither waits the minute.
    for (second, _) in &first {
        assert!((30 * 60..30 * 60 + 5).contains(second), "{first:?}");
    }
}

/// Every wellbeing line, whichever kind (#9053: the boss, 30 Nov, "the lamp
/// speaks too much"; the owner, 30 Nov, "yes both please": one an hour and
/// at most 6 a day), each kind on its own timers as before. Stuffy air is
/// outside it (the owner's call).
const WELLBEING_APART: [&str; 14] = [
    "comfort-break",
    "meal-check",
    "posture",
    "quiet-focus",
    "rest-your-eyes",
    "seen-celebrate",
    "seen-drink",
    "seen-eat",
    "seen-tired",
    "sip-of-water",
    "sit-back",
    "stand-up",
    "stretch-break",
    "wind-down",
];

/// #9053: the ten skills of the wellbeing `[stop]` name `[stop] apart =
/// "60m"` and `per_day = 6`, and the seen reactions, outside it, join the
/// same gap by `[apart] group = "wellbeing"`: one mark, an hour, and one
/// day's 6, for all fourteen. Stuffy air is in neither.
#[test]
fn every_wellbeing_line_shares_one_hour_gap_and_six_a_day() {
    for name in WELLBEING_APART {
        for present in [true, false] {
            let skill = lamp_skills::load_with(&skills_root().join(name), present).unwrap();
            assert_eq!(
                skill.apart,
                Some(("wellbeing".to_owned(), 60 * 60_000_000)),
                "{name}"
            );
            assert_eq!(skill.apart_per_day, Some(6), "{name}");
        }
    }
    let air = load(&skills_root().join("stuffy-air")).unwrap();
    assert_eq!((air.apart, air.apart_per_day), (None, None));
}

/// `[apart]` (#9053) is refused where it means nothing or twice: beside a
/// `[budget]`, beside a `[stop] apart`, with a bad group or outside 1 s to
/// 1 h.
#[test]
fn apart_is_refused_beside_a_budget_a_stop_apart_or_out_of_range() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("air-note");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: air-note\ndescription: A test.\n---\n",
    )
    .unwrap();
    let with = |more: &str| {
        fs::write(
            folder.join("skill.toml"),
            format!(
                "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n\
                 [ask]\npolicy = \"nudge\"\n[[do]]\nlight = {{ colour = \"warm\", for = \"5s\" }}\n\
                 [permissions]\ntopics = [\"air/indoor\"]\nlight = true\n{more}"
            ),
        )
        .unwrap();
        load(&folder)
    };
    let skill = with("[apart]\ngroup = \"wellbeing\"\nfor = \"10m\"\n").unwrap();
    assert_eq!(skill.apart, Some(("wellbeing".to_owned(), 600_000_000)));
    assert_eq!(with("").unwrap().apart, None);
    for (more, why) in [
        (
            "[apart]\ngroup = \"wellbeing\"\nfor = \"10m\"\n[budget]\ngroup = \"air\"\nper_hour = 2\n",
            "[apart] is for a skill in no [budget] group",
        ),
        (
            "[apart]\ngroup = \"wellbeing\"\nfor = \"10m\"\n\
             [stop]\ntool = \"air_notes\"\nabout = \"Stop the air notes.\"\ngroup = \"air\"\napart = \"1m\"\n",
            "[apart] or [stop] apart, not both",
        ),
        (
            "[apart]\ngroup = \"Well being\"\nfor = \"10m\"\n",
            "[apart] group \"Well being\": lowercase letters, digits and hyphens",
        ),
        (
            "[apart]\ngroup = \"wellbeing\"\nfor = \"2h\"\n",
            "[apart] for is 1s to 1h",
        ),
        (
            "[apart]\ngroup = \"wellbeing\"\nfor = \"0s\"\n",
            "[apart] for is 1s to 1h",
        ),
    ] {
        let error = with(more).unwrap_err();
        assert!(error.contains(why), "{more}: {error}");
    }
}

/// Faces at the desk every second from 0 to `minutes`, the voice resting,
/// lamp-seen's sitting and its drink `drank_at_s` (none before it): each
/// skill that said a line, at its second. With `posture_from_s`, a neck
/// bad over the whole window from then, each 30 s.
fn wellbeing_sitting(
    skills: Vec<lamp_skills::Skill>,
    minutes: u64,
    drank_at_s: u64,
    posture_from_s: Option<u64>,
) -> Vec<(u64, String)> {
    let mut engine = Engine::new(skills, true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut said = Vec::new();
    for second in 0..=minutes * 60 {
        let now = second * 1_000_000;
        let mut runs = Vec::new();
        if second % 30 == 0 {
            let since = second.saturating_sub(drank_at_s);
            let doing = format!(
                r#"{{"drank_s_ago":{since},"ate_s_ago":{second},"break_s_ago":{second},"last":"none","confidence":0.9}}"#
            );
            runs.extend(engine.observe("humans/doing", now, doing.as_bytes(), Some(90_000)));
            let activity = format!(r#"{{"state":"at_desk","baseline":true,"sitting_s":{second}}}"#);
            runs.extend(engine.observe("room/activity", now, activity.as_bytes(), None));
            if posture_from_s.is_some_and(|from| second >= from) {
                runs.extend(engine.observe(
                    "humans/posture",
                    now,
                    br#"{"window_s":60,"bad_share":1.0,"region":"neck"}"#,
                    Some(90_000),
                ));
            }
        }
        let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        runs.extend(engine.observe("humans/faces/tracked", now, faces.as_bytes(), None));
        for run in runs {
            if run.calls.iter().any(|call| matches!(call, Call::Say(_))) {
                said.push((second, run.skill));
            }
        }
    }
    said
}

/// #9053: two different wellbeing kinds due 3 minutes apart, Rest your eyes
/// at 30 minutes and A sip of water at 33 (a drink seen at 3 minutes): the
/// sip waits until an hour after the eyes' line, and comes then, not
/// dropped; the eyes, due again at 75, wait behind it. Nothing else in the
/// 104 minutes.
#[test]
fn two_wellbeing_kinds_due_3_minutes_apart_come_an_hour_apart() {
    let skills = ["rest-your-eyes", "sip-of-water"]
        .map(|name| lamp_skills::load_with(&skills_root().join(name), true).unwrap())
        .to_vec();
    let said = wellbeing_sitting(skills, 104, 180, None);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[0].1, "rest-your-eyes", "{said:?}");
    assert!((30 * 60..30 * 60 + 5).contains(&said[0].0), "{said:?}");
    assert_eq!(said[1].1, "sip-of-water", "{said:?}");
    assert!(
        (said[0].0 + 3600..said[0].0 + 3605).contains(&said[1].0),
        "{said:?}"
    );
}

/// #9053: a posture line and a sip of water due together at 30 minutes:
/// one then, the other an hour later, whichever went first.
#[test]
fn a_posture_line_and_a_sip_due_together_come_an_hour_apart() {
    let skills = ["posture", "sip-of-water"]
        .map(|name| lamp_skills::load_with(&skills_root().join(name), true).unwrap())
        .to_vec();
    let said = wellbeing_sitting(skills, 104, 0, Some(30 * 60));
    assert_eq!(said.len(), 2, "{said:?}");
    assert_ne!(said[0].1, said[1].1, "{said:?}");
    assert!((30 * 60..30 * 60 + 5).contains(&said[0].0), "{said:?}");
    assert!(
        (said[0].0 + 3600..said[0].0 + 3605).contains(&said[1].0),
        "{said:?}"
    );
}

/// Rest your eyes at the desk from 0 to `minutes`, faces each second and
/// the voice's state each second as `voice` says at that second; each
/// second its line was tried, refused (never heard) when `refused` says.
fn eyes_through_a_talk(
    minutes: u64,
    voice: impl Fn(u64) -> &'static str,
    refused: impl Fn(u64) -> bool,
) -> Vec<u64> {
    let skill = lamp_skills::load_with(&skills_root().join("rest-your-eyes"), true).unwrap();
    let mut engine = Engine::new(vec![skill], true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    let mut tries = Vec::new();
    for second in 0..=minutes * 60 {
        let now = second * 1_000_000;
        let state = format!(r#"{{"state":"{}"}}"#, voice(second));
        engine.observe("voice/state", now, state.as_bytes(), None);
        for run in engine.observe(
            "humans/faces/tracked",
            now,
            br#"{"faces":[{"id":"a1","xmin":0.3,"ymin":0.2,"xmax":0.6,"ymax":0.6,"confidence":0.9}]}"#,
            None,
        ) {
            if run.calls.iter().any(|call| matches!(call, Call::Say(_))) {
                tries.push(second);
                if refused(second) {
                    engine.unsaid(&run.skill, now);
                }
            }
        }
    }
    tries
}

/// #9053 (our person, 30 Nov: none within a minute after talk): Rest your
/// eyes, due at 30 minutes while they talk with the lamp from 29:00 to
/// 30:30, is held until a minute after the talk ends, not 5 s after it.
#[test]
fn a_wellbeing_line_waits_a_minute_after_talk() {
    let tries = eyes_through_a_talk(
        35,
        |second| match second {
            1_740..1_800 => "listening",
            1_800..1_820 => "thinking",
            1_820..1_830 => "speaking",
            _ => "resting",
        },
        |_| false,
    );
    assert_eq!(tries.len(), 1, "{tries:?}");
    assert!((1_830 + 60..1_830 + 65).contains(&tries[0]), "{tries:?}");
}

/// #9053 (our person, 30 Nov: no retry in talk): Rest your eyes, said at
/// 30 minutes and never heard as they begin to talk with the lamp, is not
/// tried again in the talk's pauses (10 and 20 s, longer than the voice's
/// own 5 s of rest), only a minute after the talk ends at 33:00. Outside
/// a talk, an unheard line still tries again after 30 s
/// (`an_unheard_nudge_retries_no_sooner_than_30_s`).
#[test]
fn an_unheard_wellbeing_line_is_not_tried_again_in_the_talk() {
    let tries = eyes_through_a_talk(
        36,
        |second| match second {
            1_801..1_840 | 1_920..1_950 => "listening",
            1_850..1_860 | 1_950..1_960 => "thinking",
            1_860..1_900 | 1_960..1_980 => "speaking",
            _ => "resting",
        },
        |second| second == 1_800,
    );
    assert_eq!(tries.first(), Some(&1_800), "{tries:?}");
    assert_eq!(tries.len(), 2, "{tries:?}");
    assert!((1_980 + 60..1_980 + 65).contains(&tries[1]), "{tries:?}");
}

/// #9053 (the owner's call at 17:55 on 30 Nov, the first builder on #9053:
/// at most 1 wellbeing line an hour and 6 a day, shared by all of them;
/// Seventh's P2 on #9062): two hours at the desk with the switch, A sip of
/// water and Rest your eyes due at 30 minutes, the sip again each 30, and
/// Sit back due at 41 (leaned in from 40 to the end, so no warm word):
/// at most 2 lines, the first at 30, and none within an hour of another,
/// the same skill's included.
#[test]
fn two_hours_at_the_desk_give_at_most_two_wellbeing_lines_an_hour_apart() {
    let skills: Vec<lamp_skills::Skill> = ["sip-of-water", "rest-your-eyes", "sit-back"]
        .iter()
        .map(|name| lamp_skills::load_with(&skills_root().join(name), true).unwrap())
        .collect();
    let mut engine = Engine::new(skills, true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut said: Vec<(u64, String)> = Vec::new();
    for second in 0..=120 * 60u64 {
        let now = second * 1_000_000;
        let left = if (second / 30) % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        let state = if second >= 40 * 60 {
            "leaning_in"
        } else {
            "at_desk"
        };
        let activity = format!(r#"{{"state":"{state}","baseline":true,"sitting_s":{second}}}"#);
        let mut runs = engine.observe("humans/faces/tracked", now, faces.as_bytes(), None);
        runs.extend(engine.observe("room/activity", now, activity.as_bytes(), None));
        for run in runs {
            if run
                .calls
                .iter()
                .any(|call| matches!(call, Call::Say(_) | Call::Words(_)))
            {
                said.push((second, run.skill));
            }
        }
    }
    assert!(!said.is_empty() && said.len() <= 2, "{said:?}");
    assert!((30 * 60..30 * 60 + 5).contains(&said[0].0), "{said:?}");
    for pair in said.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= 3600, "{said:?}");
    }
}

/// Thirteen's P2-1 on #9062: Sit back's warm word (a `follows` word, never
/// counted) never heard does not free Sit back from the wellbeing lines'
/// hour. Its nudge at 3 minutes heard; sat back at 12, its thanks at 13
/// let go unheard and its retry heard; leaned in again from 35, past its
/// 30-minute cooldown: no line until the hour from 3 is over, at 63.
#[test]
fn an_unheard_thanks_does_not_free_sit_back_from_the_hour() {
    let skill = lamp_skills::load_with(&skills_root().join("sit-back"), true).unwrap();
    let mut engine = Engine::new(vec![skill], true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    let mut lines: Vec<u64> = Vec::new();
    for second in 0..=80 * 60u64 {
        let now = second * 1_000_000;
        let state = if (120..720).contains(&second) || second >= 35 * 60 {
            "leaning_in"
        } else {
            "at_desk"
        };
        engine.observe("voice/state", now, br#"{"state":"resting"}"#, None);
        engine.observe(
            "humans/faces/tracked",
            now,
            br#"{"faces":[{"id":"a1","xmin":0.3,"ymin":0.2,"xmax":0.6,"ymax":0.6,"confidence":0.9}]}"#,
            None,
        );
        let activity = format!(r#"{{"state":"{state}","baseline":true,"sitting_s":{second}}}"#);
        for run in engine.observe("room/activity", now, activity.as_bytes(), None) {
            if run
                .calls
                .iter()
                .any(|call| matches!(call, Call::Say(_) | Call::Words(_)))
            {
                lines.push(second / 60);
                // The second line, the thanks, is never heard.
                if lines.len() == 2 {
                    engine.unsaid(&run.skill, now);
                }
            }
        }
    }
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], 3, "{lines:?}");
    assert!(
        (13..=14).contains(&lines[1]) && (13..=14).contains(&lines[2]),
        "{lines:?}"
    );
    assert!((63..=64).contains(&lines[3]), "{lines:?}");
}

/// #5207, Fourteen's and Thirteen's P2 on #5237: Sit back's warm word (a
/// `follows` run, which spends no hour) said nothing; the leaned-in nudge
/// before it was heard and keeps its place in the hour and its gap. Only
/// the run that spent the hour, while it is the skill's latest, is given
/// back; a tool's run clears it too.
#[test]
fn with_the_switch_an_unsaid_word_after_a_heard_nudge_gives_nothing_back() {
    let skill = lamp_skills::load_with(&skills_root().join("sit-back"), true).unwrap();
    let mut engine = Engine::new(vec![skill], true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    let mut runs: Vec<(u64, String)> = Vec::new();
    let mut given_back = Vec::new();
    for second in 0..=40 * 60u64 {
        let now = second * 1_000_000;
        // Two minutes at the desk, leaned in from 2 to 12 minutes (the
        // word at 3 since the owner's 27 Nov minute), then sat back.
        let state = if (120..720).contains(&second) {
            "leaning_in"
        } else {
            "at_desk"
        };
        engine.observe("voice/state", now, br#"{"state":"resting"}"#, None);
        engine.observe(
            "humans/faces/tracked",
            now,
            br#"{"faces":[{"id":"a1","xmin":0.3,"ymin":0.2,"xmax":0.6,"ymax":0.6,"confidence":0.9}]}"#,
            None,
        );
        let activity = format!(r#"{{"state":"{state}","baseline":true,"sitting_s":{second}}}"#);
        for run in engine.observe("room/activity", now, activity.as_bytes(), None) {
            if run
                .calls
                .iter()
                .any(|call| matches!(call, Call::Say(_) | Call::Words(_)))
            {
                runs.push((second / 60, run.skill.clone()));
                // The first (the leaned-in nudge) was heard; the second
                // (the warm word) expired unsaid.
                if runs.len() == 2 {
                    given_back.push(engine.unsaid(&run.skill, now));
                }
            }
        }
    }
    // The unheard warm word keeps its chance (a trigger held a `for`, the
    // Reviewer-lead's P2 on #8868) and comes again while they sit back; the
    // heard nudge is not run again.
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert_eq!(runs[0], (3, "sit-back".to_owned()), "{runs:?}");
    // Again no sooner than 30 s after the unheard try (the owner, 27 Nov).
    assert!(runs[2].0 - runs[1].0 <= 1, "{runs:?}");
    assert_eq!(
        given_back,
        [None],
        "the heard nudge keeps its place: {runs:?}"
    );
}

/// #5207: `say.question` (the hello's one question) goes with a note in a
/// skill given `who`; with exact words, without `who`, or not a boolean,
/// the skill is refused.
#[test]
fn a_says_question_needs_a_note_and_who() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |permissions: &str, say: &str| {
        format!(
            "[permissions]\ntopics = [\"humans/faces/tracked\"]\nspeak = true\n{permissions}\n[trigger]\ntopic = \"humans/faces/tracked\"\nwhen = \"appears\"\n\n[ask]\npolicy = \"hello\"\n\n[[do]]\nsay = {say}\n"
        )
    };
    let fine = skill_with(
        dir.path(),
        "fine",
        &toml(
            "who = true",
            r#"{ note = "Greet them, ask what's first.", question = true }"#,
        ),
    );
    load(&fine).unwrap();
    for (name, permissions, say, why) in [
        (
            "no-who",
            "",
            r#"{ note = "Ask.", question = true }"#,
            "only in a skill given who",
        ),
        (
            "exact",
            "who = true",
            r#"{ text = "What's first?", question = true }"#,
            "goes with a note",
        ),
        (
            "word",
            "who = true",
            r#"{ note = "Ask.", question = "yes" }"#,
            "true or false",
        ),
    ] {
        let skill = skill_with(dir.path(), name, &toml(permissions, say));
        let error = load(&skill).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
    }
}

/// #6543: `say.may_end_unsaid` goes with a note only, as true or false;
/// exact words or a word are refused. No shipped skill opts in, so no lamp
/// says otherwise than before.
#[test]
fn a_says_may_end_unsaid_needs_a_note_and_no_shipped_skill_has_it() {
    let dir = tempfile::tempdir().unwrap();
    let toml = |say: &str| {
        format!(
            "[permissions]\ntopics = [\"room/presence\"]\nspeak = true\n[trigger]\ntopic = \"room/presence\"\nfield = \"present\"\nequals = true\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nsay = {say}\n"
        )
    };
    for (name, say) in [
        (
            "fine",
            r#"{ note = "Ask if they want water.", may_end_unsaid = true }"#,
        ),
        (
            "off",
            r#"{ note = "Ask if they want water.", may_end_unsaid = false }"#,
        ),
        (
            "lines",
            r#"{ note = ["Ask.", "Offer."], may_end_unsaid = true }"#,
        ),
    ] {
        load(&skill_with(dir.path(), name, &toml(say))).unwrap();
    }
    for (name, say, why) in [
        (
            "exact",
            r#"{ text = "Water?", may_end_unsaid = true }"#,
            "goes with a note",
        ),
        (
            "word",
            r#"{ note = "Ask.", may_end_unsaid = "yes" }"#,
            "true or false",
        ),
    ] {
        let error = load(&skill_with(dir.path(), name, &toml(say))).unwrap_err();
        assert!(error.contains(why), "{name}: {error}");
    }
    for entry in fs::read_dir(skills_root()).unwrap().flatten() {
        let Ok(file) = fs::read_to_string(entry.path().join("skill.toml")) else {
            continue;
        };
        assert!(
            !file.contains("may_end_unsaid"),
            "{} opts in to may_end_unsaid",
            entry.path().display()
        );
    }
}

/// The wellbeing nudges through a five-hour sitting from 10:00, in no
/// budget (the owner, 27 Nov): each when it comes due, but one wellbeing
/// line an hour (#9053), the one that waited longest first, Wind down
/// outside its hour. Their one `wellbeing_nudges`, shared by their `[stop]
/// group` and A meal check's `[budget]` group of the same name, stops the
/// one that came last, or with `all` every one of them, A meal check's too.
#[test]
fn the_wellbeing_nudges_each_come_when_due_and_share_one_stop() {
    let names = [
        "meal-check",
        "rest-your-eyes",
        "sip-of-water",
        "stand-up",
        "stretch-break",
        "wind-down",
    ];
    let skills: Vec<lamp_skills::Skill> = names
        .iter()
        .map(|name| load(&skills_root().join(name)).unwrap())
        .collect();
    let (loaded, errors) = load_all(&skills_root());
    assert!(
        loaded.iter().any(|skill| skill.name == "meal-check")
            && loaded.iter().any(|skill| skill.name == "sip-of-water"),
        "{errors:?}"
    );
    for skill in &skills {
        assert!(skill.permissions.speak, "{}", skill.name);
        if skill.name == "meal-check" {
            continue;
        }
        assert_eq!(skill.budget, None, "{}", skill.name);
        if skill.name != "stretch-break" {
            assert!(skill.most_a_day.is_none() && skill.rest.is_none());
            assert_eq!(skill.stop.as_ref().unwrap().tool, "wellbeing_nudges");
        }
    }
    let tools = tools_file(&skills);
    let functions: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(functions, ["wellbeing_nudges"], "{tools}");
    assert_eq!(
        tools["tools"][0]["parameters"]["properties"]["all"]["type"],
        "boolean"
    );
    let mut engine = Engine::new(skills, true);
    // 10:00 local at 0 s.
    engine.clock(0, 0, 36_000_000);
    engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    let mut nudged = Vec::new();
    for half in 0..=600u64 {
        let left = if half % 2 == 0 { 0.3 } else { 0.5 };
        let faces = format!(
            r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
            left + 0.3
        );
        for run in engine.observe(
            "humans/faces/tracked",
            half * 30_000_000,
            faces.as_bytes(),
            None,
        ) {
            if !run.calls.is_empty() {
                assert_eq!(
                    run.calls
                        .iter()
                        .filter(|call| matches!(call, Call::Say(_)))
                        .count(),
                    1,
                    "{run:?}"
                );
                nudged.push((half / 2, run.skill));
            }
        }
    }
    let nudged: Vec<(u64, &str)> = nudged
        .iter()
        .map(|(minute, skill)| (*minute, skill.as_str()))
        .collect();
    assert_eq!(
        nudged,
        [
            (30, "rest-your-eyes"),
            // An hour after Rest your eyes, due at 30 too (`[stop] apart`,
            // #9053, the owner, 30 Nov: one wellbeing line an hour).
            (90, "sip-of-water"),
            // Due at 50 and 70, each an hour after the last, in turn.
            (150, "stretch-break"),
            (210, "stand-up"),
            // Due again at 75, it waited behind them.
            (270, "rest-your-eyes")
        ]
    );
    // "Not today": the one that came last of the four.
    let told = |run: lamp_skills::Run| {
        lamp_skills::told(&run.calls)["next"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let at = 301 * 60_000_000;
    let snoozed = engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "snooze"}),
            at,
        )
        .unwrap();
    // By its kind, never "the rest your eyes nudges", said back on
    // lamp-06c1 as "the water nudges and the rest" (#7473), and only it.
    let snoozed = told(snoozed);
    assert!(
        snoozed.contains("none of the eyes nudges until tomorrow morning"),
        "{snoozed}"
    );
    assert!(
        snoozed.contains("Only those: every other nudge is as it was"),
        "{snoozed}"
    );
    assert!(engine.stopped("rest-your-eyes", at) && !engine.stopped("sip-of-water", at));
    // All of them, and on again.
    let all = engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "snooze", "all": true}),
            at,
        )
        .unwrap();
    let all = told(all);
    assert!(all.contains("none of the wellbeing nudges"), "{all}");
    assert!(!all.contains("Only those"), "{all}");
    assert!(
        [
            "meal-check",
            "rest-your-eyes",
            "sip-of-water",
            "stand-up",
            "stretch-break",
            "wind-down"
        ]
        .iter()
        .all(|skill| engine.stopped(skill, at))
    );
    // Stretch break shares the stop since the owner's 27 Nov gap apart.
    for args in [
        serde_json::json!({"how": "on", "all": "yes"}),
        serde_json::json!({"how": "on", "which": "stand-up"}),
    ] {
        assert!(
            engine.tool("wellbeing_nudges", &args, at).is_err(),
            "{args}"
        );
    }
    engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "on", "all": true}),
            at,
        )
        .unwrap();
    assert!(!engine.stopped("sip-of-water", at));
}

/// Faces at the desk every 30 s from `from` up to `to` minutes, nobody
/// there between `to` and `back`, then at the desk again up to `end`: the
/// runs that did something, by their minute and skill.
fn sat_and_nudged(
    engine: &mut Engine,
    from: u64,
    to: u64,
    back: u64,
    end: u64,
) -> Vec<(u64, String)> {
    let mut nudged = Vec::new();
    for half in from * 2..=end * 2 {
        let minute = half / 2;
        let faces = if minute >= to && minute < back {
            r#"{"faces":[]}"#.to_owned()
        } else {
            let left = if half % 2 == 0 { 0.3 } else { 0.5 };
            format!(
                r#"{{"faces":[{{"id":"a1","xmin":{left},"ymin":0.2,"xmax":{},"ymax":0.6,"confidence":0.9}}]}}"#,
                left + 0.3
            )
        };
        for run in engine.observe(
            "humans/faces/tracked",
            half * 30_000_000,
            faces.as_bytes(),
            None,
        ) {
            if !run.calls.is_empty() {
                nudged.push((minute, run.skill));
            }
        }
    }
    nudged
}

/// c6972988862: "I just had water", for a person whose drinks the eyes
/// can't see. A sip of water's `[stop.done]` gives the wellbeing group's
/// one `wellbeing_nudges` a fourth way, `just_drank`, with what it means;
/// the other wellbeing skills declare none.
#[test]
fn wellbeing_nudges_takes_just_drank_for_the_water_nudge_alone() {
    let names = [
        "comfort-break",
        "meal-check",
        "posture",
        "quiet-focus",
        "rest-your-eyes",
        "sip-of-water",
        "sit-back",
        "stand-up",
        "wind-down",
    ];
    let skills: Vec<lamp_skills::Skill> = names
        .iter()
        .map(|name| load(&skills_root().join(name)).unwrap())
        .collect();
    for skill in &skills {
        let done = skill.stop.as_ref().unwrap().done.as_ref();
        if skill.name == "sip-of-water" {
            let done = done.unwrap();
            assert_eq!(done.how, "just_drank");
            assert_eq!(done.for_us, 30 * 60_000_000);
        } else {
            assert!(done.is_none(), "{}", skill.name);
        }
    }
    let tools = tools_file(&skills);
    let how = &tools["tools"][0]["parameters"]["properties"]["how"];
    assert_eq!(tools["tools"][0]["name"], "wellbeing_nudges");
    assert_eq!(
        how["enum"],
        serde_json::json!(["snooze", "off", "on", "just_drank"])
    );
    assert!(
        how["description"]
            .as_str()
            .unwrap()
            .ends_with("; just_drank: they say they already had a drink (water, tea, anything), not a question or plan (\"not yet\", \"later\"): no water nudge for 30 minutes, the others as before"),
        "{how}"
    );
    // With LAMP_USE_SKILL_SUMMARY on the model sees the shared `when`
    // first, so it names a drink too (the reviewer's P2 on #7753), in every
    // wellbeing skill alike, whichever is first in folder order.
    let summary = lamp_skills::tools_file_summary(&skills, false, false, true);
    let when = summary["when"]["wellbeing_nudges"].as_str().unwrap();
    assert!(when.contains("or told they just had a drink"), "{when}");
    for skill in &skills {
        assert_eq!(
            skill.stop.as_ref().unwrap().when.as_deref(),
            Some(when),
            "{}",
            skill.name
        );
    }
    // A `[stop.done]` is checked as it loads.
    for (done, error) in [
        (
            "how = \"snooze\"\nfor = \"30m\"\nabout = \"x\"",
            "[stop.done] how",
        ),
        (
            "how = \"Drank\"\nfor = \"30m\"\nabout = \"x\"",
            "[stop.done] how",
        ),
        (
            "how = \"9drank\"\nfor = \"30m\"\nabout = \"x\"",
            "[stop.done] how",
        ),
        (
            "how = \"drank\"\nfor = \"10s\"\nabout = \"x\"",
            "[stop.done] for is 1m to 6h",
        ),
        (
            "how = \"drank\"\nfor = \"7h\"\nabout = \"x\"",
            "[stop.done] for is 1m to 6h",
        ),
        (
            "how = \"drank\"\nfor = \"30m\"\nabout = \" \"",
            "[stop.done] about",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let folder = skill_with(
            dir.path(),
            "sip",
            &format!(
                "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n\
                 [stop]\ntool = \"stuffy_nudges\"\nabout = \"When asked.\"\n[stop.done]\n{done}\n\
                 [[do]]\nlight = {{ colour = \"warm\", for = \"5s\" }}\n"
            ),
        );
        let refused = load(&folder).unwrap_err().to_string();
        assert!(refused.contains(error), "{done}: {refused}");
    }
}

/// c6972988862: after "I just had water", a sip of water starts nothing
/// itself for 30 minutes, then may: a chance that came meanwhile is kept
/// and comes when the rest ends (the reviewer's P2 on #7753), not spent
/// for the sitting. Rest your eyes and the rest are as before, with or
/// without `all`, and a longer snooze is kept, and spends as a snooze.
#[test]
fn just_drank_rests_the_water_nudge_30_minutes_and_no_other() {
    let skills = |names: &[&str]| -> Vec<lamp_skills::Skill> {
        names
            .iter()
            .map(|name| load(&skills_root().join(name)).unwrap())
            .collect()
    };
    let resting = |engine: &mut Engine| {
        engine.clock(0, 0, 36_000_000);
        engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
    };
    // A sitting from 10:00, "I just had water" at 10 minutes: no sip at 30,
    // its chance kept until the rest ends at 40, when it comes; away at 45,
    // back at 50, and the next sitting's 30 minutes, at 80, are past its
    // 30-minute cooldown (the owner, 27 Nov) but within the wellbeing lines'
    // hour from 40, its own included (#9053), so it comes again at 100.
    let mut engine = Engine::new(skills(&["sip-of-water"]), true);
    resting(&mut engine);
    let mut nudged = sat_and_nudged(&mut engine, 0, 10, 10, 10);
    let at = 10 * 60_000_000;
    let told = engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "just_drank"}),
            at,
        )
        .unwrap();
    assert!(
        lamp_skills::told(&told.calls)["next"]
            .as_str()
            .unwrap()
            .contains("no sip of water nudge for the next 30 minutes"),
        "{told:?}"
    );
    assert!(engine.stopped("sip-of-water", at + 30 * 60_000_000 - 1));
    assert!(!engine.stopped("sip-of-water", at + 30 * 60_000_000));
    nudged.extend(sat_and_nudged(&mut engine, 10, 45, 50, 120));
    assert_eq!(
        nudged,
        [
            (40, "sip-of-water".to_owned()),
            (100, "sip-of-water".to_owned())
        ]
    );

    // With the other wellbeing nudges, "I just had water" a minute into
    // the sitting: only the water nudge rests, with `all` too, and its
    // chance at 30 minutes is kept past the rest's end at 31, not spent
    // for the sitting (before #7753's fix, no sip in the whole 100
    // minutes): Rest your eyes came at 30, so the sip comes at 90, an hour
    // after it (#9053, the owner, 30 Nov: one wellbeing line an hour), and
    // Stand up (due at 70) and the eyes again (75) wait behind it.
    let mut engine = Engine::new(
        skills(&["rest-your-eyes", "sip-of-water", "stand-up", "wind-down"]),
        true,
    );
    resting(&mut engine);
    engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "just_drank", "all": true}),
            60_000_000,
        )
        .unwrap();
    assert!(engine.stopped("sip-of-water", 60_000_000));
    for other in ["rest-your-eyes", "stand-up", "wind-down"] {
        assert!(!engine.stopped(other, 60_000_000), "{other}");
    }
    let nudged = sat_and_nudged(&mut engine, 0, 100, 100, 100);
    assert_eq!(
        nudged,
        [
            (30, "rest-your-eyes".to_owned()),
            (90, "sip-of-water".to_owned())
        ]
    );

    // A snooze until tomorrow morning is not shortened to 30 minutes.
    let mut engine = Engine::new(skills(&["rest-your-eyes", "sip-of-water"]), true);
    resting(&mut engine);
    engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "snooze", "all": true}),
            0,
        )
        .unwrap();
    engine
        .tool(
            "wellbeing_nudges",
            &serde_json::json!({"how": "just_drank"}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("sip-of-water", 31 * 60_000_000));
}

/// #1685: a `[stop]` may be shared only by skills of one `[budget]` group;
/// one of another group, or a skill's own `tool` by the name, is refused as
/// any taken name is.
#[test]
fn a_shared_stop_is_one_groups_only() {
    let dir = tempfile::tempdir().unwrap();
    let stopped = |name: &str, group: &str| {
        skill_with(
            dir.path(),
            name,
            &format!(
                "[budget]\ngroup = \"{group}\"\nper_hour = 1\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
            ),
        );
    };
    stopped("a", "g");
    stopped("b", "g");
    stopped("c", "other");
    let (loaded, errors) = load_all(dir.path());
    let names: Vec<&str> = loaded.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert!(
        errors.iter().any(|error| error
            .contains("a `[stop]` is shared only by the skills of one `[budget]` group")),
        "{errors:?}"
    );
    // Alone, a [stop] takes no `all`.
    let mut engine = Engine::new(vec![loaded[0].clone()], true);
    assert!(
        engine
            .tool("nudges", &serde_json::json!({"how": "off", "all": true}), 0)
            .is_err()
    );
    // Shared, none of them yet: every one.
    let mut engine = Engine::new(loaded, true);
    engine
        .tool("nudges", &serde_json::json!({"how": "off"}), 0)
        .unwrap();
    assert!(engine.stopped("a", 0) && engine.stopped("b", 0));
}

/// #6543: three skills of one group sharing `nudges`, `drink` and `eat`
/// declaring a `[stop] kind`, `tired` named by its name.
fn kinded_stops(dir: &Path) -> Vec<lamp_skills::Skill> {
    for (name, kind) in [("drink", "drinks"), ("eat", "meals"), ("tired", "")] {
        let kind = if kind.is_empty() {
            String::new()
        } else {
            format!("kind = \"{kind}\"\n")
        };
        skill_with(
            dir,
            name,
            &format!(
                "[budget]\ngroup = \"g\"\nper_hour = 1\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\n{kind}[[do]]\nlight = {{ colour = \"warm\" }}\n"
            ),
        );
    }
    let (loaded, errors) = load_all(dir);
    assert!(errors.is_empty(), "{errors:?}");
    loaded
}

/// #8377: a `[stop] group` named as a `[budget]` group shares that group's
/// function from a skill in no `[budget]` (Posture's, in the wellbeing
/// nudges' stop but not their hour): one function, a kind stops its skill
/// alone, and `all` every one. Beside a `[budget]` it is still refused.
#[test]
fn a_stop_group_shares_a_budget_groups_function_from_a_skill_in_no_budget() {
    let dir = tempfile::tempdir().unwrap();
    let trigger = "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n";
    skill_with(
        dir.path(),
        "water",
        &format!(
            "{trigger}[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\nkind = \"water\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
        ),
    );
    skill_with(
        dir.path(),
        "pose",
        &format!(
            "{trigger}[stop]\ntool = \"nudges\"\nabout = \"When.\"\ngroup = \"wellbeing\"\nkind = \"pose\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
        ),
    );
    let apart = tempfile::tempdir().unwrap();
    let own = skill_with(
        apart.path(),
        "own",
        &format!(
            "{trigger}[budget]\ngroup = \"own\"\nper_hour = 4\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\ngroup = \"wellbeing\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
        ),
    );
    let refused = load(&own).unwrap_err();
    assert!(
        refused.contains("[stop] group is for a skill in no [budget] group"),
        "{refused}"
    );
    let (loaded, errors) = load_all(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let tools = tools_file(&loaded);
    assert_eq!(tools["tools"].as_array().unwrap().len(), 1, "{tools}");
    assert_eq!(
        tools["tools"][0]["parameters"]["properties"]["kind"]["enum"],
        serde_json::json!(["pose", "water"]),
        "{tools}"
    );
    let mut engine = Engine::new(loaded, true);
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "pose"}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("pose", 0) && !engine.stopped("water", 0));
    engine
        .tool("nudges", &serde_json::json!({"how": "off", "all": true}), 0)
        .unwrap();
    assert!(engine.stopped("water", 0));
}

/// #7473 on #7401's `[stop] group`: skills in no `[budget]` sharing a stop
/// by its `group` take a kind too, and a kind stops only its skills. (The
/// seen reactions' `seen_remarks` declares no kind, so it offers none.)
#[test]
fn a_stop_groups_kind_stops_only_that_kind() {
    let dir = tempfile::tempdir().unwrap();
    for (name, kind) in [("drink", "drinks"), ("eat", "meals")] {
        skill_with(
            dir.path(),
            name,
            &format!(
                "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"remarks\"\nabout = \"When.\"\ngroup = \"r\"\nkind = \"{kind}\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
            ),
        );
    }
    let (loaded, errors) = load_all(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let tools = tools_file(&loaded);
    assert_eq!(
        tools["tools"][0]["parameters"]["properties"]["kind"]["enum"],
        serde_json::json!(["drinks", "meals"]),
        "{tools}"
    );
    let mut engine = Engine::new(loaded, true);
    engine
        .tool(
            "remarks",
            &serde_json::json!({"how": "off", "kind": "drinks"}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("drink", 0) && !engine.stopped("eat", 0));
}

/// #6543: a shared stop named with a kind stops only the skills of that
/// kind (its `[stop] kind`, or its name), and puts only them on again; with
/// no kind it is as before, every one of them before any ran; a kind none
/// of them is changes nothing, and the model is told the kinds there are.
/// The tools file offers the kinds, and without any declared it is as
/// before.
#[test]
fn a_shared_stop_named_with_a_kind_stops_only_that_kind() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = kinded_stops(dir.path());
    let tools = tools_file(&loaded);
    let kind = &tools["tools"][0]["parameters"]["properties"]["kind"];
    assert_eq!(
        kind["enum"],
        serde_json::json!(["drinks", "meals", "tired"]),
        "{tools}"
    );
    assert_eq!(tools["tools"].as_array().unwrap().len(), 1, "{tools}");
    // #7473: with a kind offered, the `about` and the kind lead the model to
    // name it ("stop the water nudge"), and `all` is for "the nudges".
    assert_eq!(
        tools["tools"][0]["description"],
        format!("When. {}", lamp_skills::STOP_KIND_LEAD),
        "{tools}"
    );
    let words = kind["description"].as_str().unwrap();
    assert!(words.contains("whenever they name a kind"), "{words}");
    let all = tools["tools"][0]["parameters"]["properties"]["all"]["description"]
        .as_str()
        .unwrap();
    assert!(all.contains("'the nudges', plural"), "{all}");
    assert!(all.contains("'that one'"), "{all}");
    let told = |run: lamp_skills::Run| {
        lamp_skills::told(&run.calls)["next"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut engine = Engine::new(loaded.clone(), true);
    let off = engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "drinks"}),
            0,
        )
        .unwrap();
    let off = told(off);
    assert!(off.contains("none of the drinks nudges"), "{off}");
    assert!(off.contains("Only those"), "{off}");
    assert!(engine.stopped("drink", 0));
    assert!(!engine.stopped("eat", 0) && !engine.stopped("tired", 0));
    // By its name, its case and spacing not told apart.
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "snooze", "kind": " Tired "}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("tired", 0) && !engine.stopped("eat", 0));
    // A kind none of them is: nothing changes, and the kinds are told.
    let unknown = engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "naps"}),
            0,
        )
        .unwrap_err();
    assert!(unknown.contains("Nothing changed"), "{unknown}");
    assert!(unknown.contains("drinks, meals, tired"), "{unknown}");
    assert!(!engine.stopped("eat", 0));
    // An empty kind: refused, nothing changes (the voice read on #7473).
    let empty = engine
        .tool("nudges", &serde_json::json!({"how": "off", "kind": " "}), 0)
        .unwrap_err();
    assert!(empty.contains("the kind is empty"), "{empty}");
    assert!(empty.contains("drinks, meals, tired"), "{empty}");
    assert!(!engine.stopped("eat", 0));
    // Not a word: refused as before.
    assert!(
        engine
            .tool("nudges", &serde_json::json!({"how": "off", "kind": 3}), 0)
            .is_err()
    );
    // #7473: a list of kinds (the voice reading "the water and eye
    // nudges"): each one's skills, named back exactly, the others as they
    // were.
    let mut both = Engine::new(loaded.clone(), true);
    let off = both
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": ["drinks", "meals"]}),
            0,
        )
        .unwrap();
    let off = told(off);
    assert!(off.contains("none of the drinks and meals nudges"), "{off}");
    assert!(off.contains("Only those"), "{off}");
    assert!(both.stopped("drink", 0) && both.stopped("eat", 0) && !both.stopped("tired", 0));
    // A list with a kind none of them is (a stale one): it is left out,
    // the rest stopped and named; with none of them known, nothing changes.
    let unknown = both
        .tool(
            "nudges",
            &serde_json::json!({"how": "snooze", "kind": ["naps", "fish"]}),
            0,
        )
        .unwrap_err();
    assert!(unknown.contains("none of these is \"naps\""), "{unknown}");
    assert!(!both.stopped("tired", 0));
    let snoozed = both
        .tool(
            "nudges",
            &serde_json::json!({"how": "snooze", "kind": ["tired", "naps"]}),
            0,
        )
        .unwrap();
    let snoozed = told(snoozed);
    assert!(snoozed.contains("none of the tired nudges"), "{snoozed}");
    assert!(!snoozed.contains("naps"), "{snoozed}");
    assert!(both.stopped("tired", 0));
    // An empty list, or one with a word missing or not a word: refused.
    for kind in [
        serde_json::json!([]),
        serde_json::json!(["drinks", " "]),
        serde_json::json!(["drinks", 3]),
    ] {
        assert!(
            both.tool("nudges", &serde_json::json!({"how": "on", "kind": kind}), 0)
                .is_err(),
            "{kind}"
        );
    }
    assert!(both.stopped("drink", 0));
    // On again by kind: only that one.
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "meals"}),
            0,
        )
        .unwrap();
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "on", "kind": "drinks"}),
            0,
        )
        .unwrap();
    assert!(!engine.stopped("drink", 0) && engine.stopped("eat", 0));
    // No kind, none of them run yet: every one, as before.
    let mut engine = Engine::new(loaded.clone(), true);
    engine
        .tool("nudges", &serde_json::json!({"how": "off"}), 0)
        .unwrap();
    assert!(
        ["drink", "eat", "tired"]
            .iter()
            .all(|skill| engine.stopped(skill, 0))
    );
    // Alone, a [stop] takes no kind.
    let mut engine = Engine::new(vec![loaded[0].clone()], true);
    assert!(
        engine
            .tool(
                "nudges",
                &serde_json::json!({"how": "off", "kind": "drinks"}),
                0
            )
            .is_err()
    );
    // No kind declared: the tools file has none, as before.
    let other = tempfile::tempdir().unwrap();
    for name in ["a", "b"] {
        skill_with(
            other.path(),
            name,
            "[budget]\ngroup = \"g\"\nper_hour = 1\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\n[[do]]\nlight = { colour = \"warm\" }\n",
        );
    }
    let (plain, _) = load_all(other.path());
    let tools = tools_file(&plain);
    assert!(
        tools["tools"][0]["parameters"]["properties"]
            .get("kind")
            .is_none(),
        "{tools}"
    );
    // ...and its `about` is the skill's own, byte for byte.
    assert_eq!(tools["tools"][0]["description"], "When.", "{tools}");
    // A kind that is not a word of its shape is refused at load.
    let bad = tempfile::tempdir().unwrap();
    let skill = skill_with(
        bad.path(),
        "bad",
        "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\nkind = \"Drinks!\"\n[[do]]\nlight = { colour = \"warm\" }\n",
    );
    assert!(load(&skill).unwrap_err().contains("[stop] kind"));
    for kind in ["a--b", "drinks-", "-drinks"] {
        let skill = skill_with(
            bad.path(),
            "bad",
            &format!(
                "[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\nkind = \"{kind}\"\n[[do]]\nlight = {{ colour = \"warm\" }}\n"
            ),
        );
        assert!(load(&skill).unwrap_err().contains("[stop] kind"), "{kind}");
    }
}

/// The reviewer on #7473: a shared stop none of whose skills declares a
/// kind refuses a `kind` key, as before #6543 ("Say how"), and changes
/// nothing.
#[test]
fn a_shared_stop_with_no_kind_declared_refuses_a_kind() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b"] {
        skill_with(
            dir.path(),
            name,
            "[budget]\ngroup = \"g\"\nper_hour = 1\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\n[[do]]\nlight = { colour = \"warm\" }\n",
        );
    }
    let (loaded, errors) = load_all(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let mut engine = Engine::new(loaded, true);
    let refused = engine
        .tool("nudges", &serde_json::json!({"how": "off", "kind": "a"}), 0)
        .unwrap_err();
    assert!(refused.contains("Say how"), "{refused}");
    assert!(!engine.stopped("a", 0) && !engine.stopped("b", 0));
}

/// The reviewer on #7473: a kind that is one sharing skill's declared kind
/// and another's name stops only the one of that declared kind; a skill's
/// name is matched only when no declared kind is it.
#[test]
fn a_kind_matches_declared_kinds_before_names() {
    let dir = tempfile::tempdir().unwrap();
    for (name, kind) in [("water", "kind = \"drink\"\n"), ("drink", ""), ("eat", "")] {
        skill_with(
            dir.path(),
            name,
            &format!(
                "[budget]\ngroup = \"g\"\nper_hour = 1\n[trigger]\ntopic = \"air/indoor\"\nfield = \"co2\"\nabove = 1000\n[ask]\npolicy = \"nudge\"\n[stop]\ntool = \"nudges\"\nabout = \"When.\"\n{kind}[[do]]\nlight = {{ colour = \"warm\" }}\n"
            ),
        );
    }
    let (loaded, errors) = load_all(dir.path());
    assert!(errors.is_empty(), "{errors:?}");
    let mut engine = Engine::new(loaded, true);
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "drink"}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("water", 0));
    assert!(!engine.stopped("drink", 0) && !engine.stopped("eat", 0));
    // A name no declared kind is: that skill, by its name.
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "eat"}),
            0,
        )
        .unwrap();
    assert!(engine.stopped("eat", 0) && !engine.stopped("drink", 0));
}

/// #6543: a kind turned off is kept in the same off file, one line by the
/// skill's name, and is off still when the skills are loaded again; the
/// others are not.
#[test]
fn a_kind_turned_off_is_kept_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let loaded = kinded_stops(dir.path());
    let mut engine = Engine::new(loaded.clone(), true);
    engine.keep_off_in(state.path()).unwrap();
    engine
        .tool(
            "nudges",
            &serde_json::json!({"how": "off", "kind": "drinks"}),
            0,
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(state.path().join("off")).unwrap(),
        "drink\n"
    );
    drop(engine);
    let mut started = Engine::new(loaded, true);
    assert_eq!(started.keep_off_in(state.path()).unwrap(), ["drink"]);
    assert!(started.stopped("drink", 0) && !started.stopped("eat", 0));
    started
        .tool(
            "nudges",
            &serde_json::json!({"how": "on", "kind": "drinks"}),
            0,
        )
        .unwrap();
    assert_eq!(fs::read_to_string(state.path().join("off")).unwrap(), "");
}

/// Who was here (#1685), with its record of the last hour.
const WHO: &str = r#"
tool = "who_was_here"
[permissions]
topics = ["room/presence"]
speak = true
[history]
topic = "room/presence"
within = "1h"
[[do]]
say = "Say who was here."
"#;

/// #1685: a `[history]` skill listens to `room/presence`, and its call's
/// note is followed by the record of the room: a visit with its length and
/// how long ago, and with the local time known, its time of day too. Not in
/// a triggered skill, of another topic, past a day, or without the topic in
/// its permissions.
#[test]
fn a_history_is_told_to_the_call_from_room_presence_and_held_to_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let who = load(&skill_with(dir.path(), "who", WHO)).unwrap();
    let mut engine = Engine::new(vec![who], true);
    assert_eq!(engine.topics(), ["room/presence"]);
    let presence = |engine: &mut Engine, at_s: u64, someone: bool, nobody_s: u32| {
        engine.observe(
            "room/presence",
            at_s * 1_000_000,
            format!(r#"{{"someone":{someone},"nobody_s":{nobody_s}}}"#).as_bytes(),
            Some(3_000),
        );
    };
    // A visit from 60 s, its last face at 179 s, said gone at 200 s; then
    // someone again from 600 s.
    for at in (0..=620).step_by(2) {
        let (someone, nobody_s) = match at {
            60..=198 => (true, 0),
            600.. => (true, 0),
            _ if at < 60 => (false, at as u32),
            _ => (false, at as u32 - 179),
        };
        presence(&mut engine, at, someone, nobody_s);
    }
    let note = |engine: &mut Engine| -> String {
        let calls = engine
            .tool("who_was_here", &serde_json::json!({}), 620_000_000)
            .unwrap()
            .calls;
        match &calls[..] {
            [Call::Say(note)] => note.clone(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        note(&mut engine),
        "Say who was here.\n\nThe lamp's record of the room over the last 1 h, times only, from \
         its eyes and ears: it never knows who anyone was, and keeps no picture.\
         \n- someone was at the lamp for 1 min, 9 min ago\
         \n- someone has been at the lamp for under a minute, since under a minute ago, and still is"
    );
    // At 12:00:00 local when the clock read 620 s: the visit began at 11:50.
    engine.clock(60, 620_000_000, 1_792_407_600_000);
    assert!(
        note(&mut engine).contains("\n- someone was at the lamp for 1 min, at 11:50, 9 min ago"),
        "{}",
        note(&mut engine)
    );
    // Then nothing for half a minute: the spell going on ends where it was
    // last known, and the stretch unseen is said.
    presence(&mut engine, 650, false, 30);
    let calls = engine
        .tool("who_was_here", &serde_json::json!({}), 650_000_000)
        .unwrap()
        .calls;
    let [Call::Say(after)] = &calls[..] else {
        panic!("{calls:?}");
    };
    assert!(
        after.contains("\n- someone was at the lamp for under a minute, at 11:59")
            && after.contains("\n- it could not see or hear the room for under a minute, at 12:00")
            && !after.contains("still is"),
        "{after}"
    );
    for (number, (from, to, why)) in [
        (
            "tool = \"who_was_here\"",
            "tool = \"who_was_here\"\n[trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true\n[ask]\npolicy = \"hello\"",
            "started by its tool alone",
        ),
        ("topic = \"room/presence\"\nwithin", "topic = \"voice/heard\"\nwithin", "times only"),
        ("within = \"1h\"", "within = \"25h\"", "1m to 24h"),
        ("within = \"1h\"", "within = \"30s\"", "1m to 24h"),
        ("topics = [\"room/presence\"]", "topics = []", "not permitted"),
    ]
    .into_iter()
    .enumerate()
    {
        let toml = WHO.replace(from, to);
        assert_ne!(toml, WHO, "{from}");
        let error = load(&skill_with(dir.path(), &format!("bad{number}"), &toml)).unwrap_err();
        assert!(error.contains(why), "{to}: {error}");
    }
}

/// #1685's mark (`LAMP_WHO_WAS_HERE_KNOWN`; Third's privacy read and the
/// first builder's (a), 20 Oct on #1997): with the eyes' known file given, a
/// spell the eyes knew the face in is told as "someone the lamp knows",
/// never the name, and only to a skill whose permissions say
/// `known_faces = true`; any other `[history]` skill is told "someone".
/// Without the file, nothing of the eyes is read.
#[test]
fn who_was_here_marks_someone_the_lamp_knows_only_with_known_faces_and_never_names_them() {
    let dir = tempfile::tempdir().unwrap();
    let marked = WHO.replace("speak = true", "speak = true\nknown_faces = true");
    let eyes = tempfile::tempdir().unwrap();
    let known = eyes.path().join("known");
    std::fs::write(&known, "Alpha\n").unwrap();
    let note = |toml: &str, mark: bool| -> String {
        let who = load(&skill_with(dir.path(), "who", toml)).unwrap();
        let mut engine = Engine::new(vec![who], true);
        if mark {
            engine = engine.marking_known(known.clone());
        }
        for at in (0..=60).step_by(2) {
            engine.observe(
                "room/presence",
                at * 1_000_000,
                br#"{"someone":true,"nobody_s":0,"by":"face"}"#,
                Some(3_000),
            );
        }
        let calls = engine
            .tool("who_was_here", &serde_json::json!({}), 61_000_000)
            .unwrap()
            .calls;
        match &calls[..] {
            [Call::Say(note)] => note.clone(),
            other => panic!("{other:?}"),
        }
    };
    let told = note(&marked, true);
    assert!(
        told.contains("\n- someone the lamp knows has been at the lamp for 1 min"),
        "{told}"
    );
    assert!(!told.contains("Alpha"), "never the name: {told}");
    // A `[history]` skill without known_faces: someone, the words as before.
    let unpermitted = note(WHO, true);
    assert!(
        unpermitted.contains("\n- someone has been at the lamp for 1 min")
            && !unpermitted.contains("the lamp knows")
            && !unpermitted.contains("Alpha"),
        "{unpermitted}"
    );
    // The switch off: the same.
    assert_eq!(note(&marked, false), unpermitted);
}

/// The peer read on #2022: with the Policy asked, Watch you leave's run is
/// made only if the trigger's newest message still chooses a side when the
/// answer comes; one from the middle meanwhile makes nothing.
#[test]
fn watch_you_leave_asked_of_the_policy_goes_ahead_only_while_a_side_is_chosen() {
    let left = br#"{"sitting_s":900,"side":"left"}"#;
    let middle = br#"{"sitting_s":900}"#;
    for (between, made) in [(None, true), (Some(middle), false)] {
        let mut engine = Engine::new(
            vec![load(&skills_root().join("watch-you-leave")).unwrap()],
            false,
        )
        .asking_the_policy();
        // 10:00, outside its quiet hours.
        engine.clock(0, 0, 600 * 60_000);
        engine.observe("voice/state", 1, br#"{"state":"resting"}"#, None);
        let asked = engine.observe("room/stood_up", 2, left, Some(5_000));
        assert_eq!(asked.len(), 1);
        if let Some(message) = between {
            engine.observe("room/stood_up", 3, message, Some(5_000));
        }
        let moved: Option<Vec<String>> = engine.still(&asked[0], 4).map(|calls| {
            calls
                .iter()
                .map(|call| match call {
                    Call::Move(clip) => clip.name.clone(),
                    other => format!("{other:?}"),
                })
                .collect()
        });
        assert_eq!(
            moved,
            made.then(|| vec!["watch-left".to_owned()]),
            "a middle message in between: {}",
            between.is_some()
        );
    }
}

/// A current onboarding invitation is not old task news: restart may deliver
/// it once, and the runner still decides whether its exact token is current.
#[test]
fn onboarding_pending_snapshot_is_asked_once_and_retry_is_an_explicit_edge() {
    let skill = load(&skills_root().join("onboarding")).unwrap();
    let message = |id, ready| {
        serde_json::json!({"invitations":[{
            "invitation":id,"generation":7,"attempt":2,"step":"privacy","ready":ready
        }]})
        .to_string()
    };
    let mut engine = Engine::new(vec![skill.clone()], true);
    let send = |engine: &mut Engine, at, text: String| {
        engine
            .observe(
                lamp_msgs::OnboardingPending::TOPIC,
                at,
                text.as_bytes(),
                None,
            )
            .into_iter()
            .flat_map(|run| run.calls)
            .collect::<Vec<_>>()
    };
    let expected = vec![Call::SayFrom(lamp_skills::Source::Onboarding, Some(81))];
    assert_eq!(send(&mut engine, 1, message(81, true)), expected);
    assert!(send(&mut engine, 2, message(81, true)).is_empty());
    assert!(send(&mut engine, 2, "{\"invitations\":[{}]}".into()).is_empty());
    assert!(send(&mut engine, 2, message(81, true)).is_empty());
    // Reload with the same pending token is not another request.
    engine.replace(vec![skill.clone()]);
    assert!(send(&mut engine, 3, message(81, true)).is_empty());
    // A refusal is retried only when the runner publishes another ready edge.
    assert!(send(&mut engine, 4, message(81, false)).is_empty());
    assert_eq!(send(&mut engine, 5, message(81, true)), expected);
    assert!(send(&mut engine, 6, message(81, true)).is_empty());
    // The restarted skill has no run in progress; its pending snapshot is read.
    let mut restarted = Engine::new(vec![skill], true);
    assert_eq!(send(&mut restarted, 7, message(81, true)), expected);
    assert!(send(&mut restarted, 8, message(81, true)).is_empty());
    assert_eq!(
        send(&mut restarted, 9, message(82, true)),
        vec![Call::SayFrom(lamp_skills::Source::Onboarding, Some(82))]
    );
    // A step a newer voice names is still asked: the say service decides
    // (the reviewer on #1964).
    assert_eq!(
        send(
            &mut restarted,
            10,
            message(83, true).replace("privacy", "giving_way")
        ),
        vec![Call::SayFrom(lamp_skills::Source::Onboarding, Some(83))]
    );
}

#[test]
fn onboarding_refuses_wrong_kind_wrong_trigger_and_unbounded_pending_identity() {
    let dir = tempfile::tempdir().unwrap();
    for (i, from, to) in [
        (0, "kind = \"core\"", "kind = \"installable\""),
        (1, "key = \"invitation\"", "key = \"generation\""),
        (2, "field = \"ready\"", "field = \"other\""),
    ] {
        let folder = repo_skill_with(&dir.path().join(i.to_string()), "onboarding", from, to);
        assert!(load(&folder).unwrap_err().contains("core onboarding"));
    }
    let renamed = dir.path().join("other-core");
    copy(&skills_root().join("onboarding"), &renamed);
    let front = fs::read_to_string(renamed.join("SKILL.md")).unwrap();
    fs::write(
        renamed.join("SKILL.md"),
        front.replace("name: onboarding", "name: other-core"),
    )
    .unwrap();
    // The grant is declared, not known by name: a renamed copy that keeps
    // it is the same skill; one without it gets nothing.
    assert!(load(&renamed).is_ok());
    let manifest = fs::read_to_string(renamed.join("skill.toml")).unwrap();
    fs::write(
        renamed.join("skill.toml"),
        manifest.replace("core = [\"onboarding\"]\n", ""),
    )
    .unwrap();
    assert!(load(&renamed).unwrap_err().contains("core onboarding"));
    let skill = load(&skills_root().join("onboarding")).unwrap();
    for bad in [
        serde_json::json!({"invitations":[{"invitation":0,"generation":1,"attempt":1,"step":"privacy","ready":true}]}),
        serde_json::json!({"invitations":[
            {"invitation":1,"generation":1,"attempt":1,"step":"privacy","ready":true},
            {"invitation":2,"generation":1,"attempt":1,"step":"privacy","ready":true}]}),
    ] {
        let mut engine = Engine::new(vec![skill.clone()], true);
        assert!(
            engine
                .observe(
                    lamp_msgs::OnboardingPending::TOPIC,
                    1,
                    bad.to_string().as_bytes(),
                    None
                )
                .is_empty()
        );
    }
}

#[test]
fn onboarding_request_names_invitation_and_has_no_extra_tool_or_authority() {
    let skill = load(&skills_root().join("onboarding")).unwrap();
    assert!(skill.tool.is_none());
    assert_eq!(skill.kind, SkillKind::Core);
    assert_eq!(
        skill.permissions.topics,
        [lamp_msgs::OnboardingPending::TOPIC]
    );
    assert!(skill.permissions.speak);
    assert!(
        !skill.permissions.body
            && !skill.permissions.light
            && !skill.permissions.look
            && !skill.permissions.camera
    );
    assert!(skill.permissions.actions.is_empty());
    let call = Call::SayFrom(lamp_skills::Source::Onboarding, Some(81));
    assert_eq!(
        call.named(),
        (
            "say",
            serde_json::json!({"from":"onboarding","invitation":81})
        )
    );
}

/// #1669, Jarvis on #1920: a dotted `rise` field and a dotted `each` list
/// and `key` read inside objects, as a trigger's field does; an empty step
/// is refused at load.
#[test]
fn a_rise_and_an_each_read_a_dotted_path_and_an_empty_step_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let rising = skill_with(
        dir.path(),
        "rising",
        r#"
[trigger]
topic = "air/state"
field = "levels.pm2_5"
rise = { by = 100, within = "1m" }
[ask]
policy = "nudge"
[[do]]
body = { gesture = "nod" }
"#,
    );
    let quiet = r#"{"levels":{"pm2_5":80}}"#;
    let music = r#"{"levels":{"pm2_5":400}}"#;
    let runs: Vec<u64> = runs_at(
        &rising,
        &[
            (0, "air/state", quiet),
            (5, "air/state", quiet),
            (10, "air/state", music),
        ],
    )
    .into_iter()
    .map(|(at, _)| at)
    .collect();
    assert_eq!(runs, [10], "80 to 400 inside levels is a rise");
    let items = skill_with(
        dir.path(),
        "items",
        r#"
[trigger]
topic = "tasks/status"
each = "status.tasks"
key = "meta.task"
field = "state"
equals = "idle"
when = "appears"
[ask]
policy = "news"
[[do]]
body = { gesture = "nod" }
"#,
    );
    let list = |state: &str| {
        format!(r#"{{"status":{{"tasks":[{{"meta":{{"task":1}},"state":"{state}"}}]}}}}"#)
    };
    let (working, idle) = (list("working"), list("idle"));
    let runs: Vec<u64> = runs_at(
        &items,
        &[(0, "tasks/status", &working), (10, "tasks/status", &idle)],
    )
    .into_iter()
    .map(|(at, _)| at)
    .collect();
    assert_eq!(runs, [10], "task 1 under status.tasks turned idle");
    // With the Policy asked, its answer finds the item under the same path.
    let mut engine = Engine::new(vec![load(&items).unwrap()], false).asking_the_policy();
    assert!(
        engine
            .observe("tasks/status", 1, working.as_bytes(), None)
            .is_empty()
    );
    let asked = engine.observe("tasks/status", 2, idle.as_bytes(), None);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        engine.still(&asked[0], 3),
        Some(vec![Call::Gesture("nod".into())]),
        "still idle under status.tasks"
    );
    for (number, field) in ["scores.", ".music", "scores..music"]
        .into_iter()
        .enumerate()
    {
        let error = load(&skill_with(
            dir.path(),
            &format!("typo{number}"),
            &format!(
                "[trigger]\ntopic = \"air/state\"\nfield = \"{field}\"\nabove = 0.5\n[ask]\npolicy = \"nudge\"\n[[do]]\nbody = {{ gesture = \"nod\" }}\n"
            ),
        ))
        .unwrap_err();
        assert!(error.contains("none of them empty"), "{field}: {error}");
    }
}

/// #1997 (`LAMP_WHO_WAS_HERE_NAMES`, the lead's yes): with names on, a visit
/// by someone the eyes' `tellable` lists is told with their name, only to a
/// skill with `known_faces = true`; once they're out of `tellable` (a no, a
/// forget) the same visit is someone the lamp knows; with names off it
/// never is named; a yes given after a visit doesn't name it.
#[test]
fn who_was_here_names_only_who_said_yes_and_only_to_a_skill_with_known_faces() {
    let dir = tempfile::tempdir().unwrap();
    let marked = WHO.replace("speak = true", "speak = true\nknown_faces = true");
    let eyes = tempfile::tempdir().unwrap();
    let known = eyes.path().join("known");
    let tellable = eyes.path().join("tellable");
    std::fs::write(&known, "Alpha\n").unwrap();
    std::fs::write(&tellable, "Alpha\n").unwrap();
    let engine = |toml: &str, naming: bool| -> Engine {
        let who = load(&skill_with(dir.path(), "who", toml)).unwrap();
        let mut engine = Engine::new(vec![who], true).marking_known(known.clone());
        if naming {
            engine = engine.naming_who_said_yes();
        }
        for at in (0..=60).step_by(2) {
            engine.observe(
                "room/presence",
                at * 1_000_000,
                br#"{"someone":true,"nobody_s":0,"by":"face"}"#,
                Some(3_000),
            );
        }
        engine
    };
    let note = |engine: &mut Engine| -> String {
        let calls = engine
            .tool("who_was_here", &serde_json::json!({}), 61_000_000)
            .unwrap()
            .calls;
        match &calls[..] {
            [Call::Say(note)] => note.clone(),
            other => panic!("{other:?}"),
        }
    };
    let mut named = engine(&marked, true);
    let told = note(&mut named);
    assert!(
        told.contains("\n- Alpha has been at the lamp for 1 min"),
        "{told}"
    );
    // Without known_faces, or with names off: never the name.
    assert!(!note(&mut engine(WHO, true)).contains("Alpha"));
    let off = note(&mut engine(&marked, false));
    assert!(
        off.contains("\n- someone the lamp knows has been at the lamp for 1 min")
            && !off.contains("Alpha"),
        "{off}"
    );
    // A no (out of tellable): the same visit is someone the lamp knows.
    std::fs::remove_file(&tellable).unwrap();
    let after = note(&mut named);
    assert!(
        after.contains("\n- someone the lamp knows has been at the lamp for 1 min")
            && !after.contains("Alpha"),
        "{after}"
    );
    // A yes given after the visit doesn't name it: the name is kept only if
    // it was in tellable when the visit was seen.
    let mut earlier = engine(&marked, true);
    std::fs::write(&tellable, "Alpha\n").unwrap();
    let later = note(&mut earlier);
    assert!(
        later.contains("\n- someone the lamp knows has been at the lamp for 1 min")
            && !later.contains("Alpha"),
        "{later}"
    );
}

#[test]
fn daily_rise_revalidation_keeps_window_and_reload_fences() {
    use std::os::unix::fs::PermissionsExt;

    const MORNING: u64 = 1_767_225_600_000 + 6 * 3_600_000;
    for boundary in ["rise ended", "window ended", "reloaded"] {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = skill_with(
            dir.path(),
            "daily-rise",
            r#"
[permissions]
topics = ["air/state", "clock/local"]
speak = true
[trigger]
name = "morning"
topic = "air/state"
field = "pm2_5"
rise = { by = 100, within = "3s" }
during = { from = "06:00", to = "06:01" }
once_per_day = true
[ask]
policy = "nudge"
[[do]]
say = { text = "Please check the room.", priority = 8, expires = "2m" }
"#,
        );
        let skill = load(&path).unwrap();
        let journal = dir.path().join("daily.json");
        let mut engine = Engine::new(vec![skill.clone()], false)
            .asking_the_policy()
            .with_daily_journal(crate::journal(&journal));
        engine.clock(0, 0, MORNING);
        assert!(
            engine
                .observe("air/state", 0, br#"{"pm2_5":20}"#, None)
                .is_empty()
        );
        let run = engine
            .observe("air/state", 1_000_000, br#"{"pm2_5":200}"#, None)
            .pop()
            .expect("the rise asks once within its daily window");
        assert!(run.ask.is_some());
        let calls = engine.still(&run, 2_000_000).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0].named().1,
            serde_json::json!({"text":"Please check the room.", "priority":8, "expires_ms":120_000})
        );
        match boundary {
            "rise ended" => {
                engine.observe("air/state", 5_000_000, br#"{"pm2_5":200}"#, None);
                assert!(engine.still(&run, 5_000_000).is_none());
            }
            "window ended" => {
                engine.clock(0, 2_000_000, MORNING + 60_000);
                assert!(engine.still(&run, 2_000_000).is_none());
            }
            "reloaded" => {
                engine.replace(vec![skill.clone()]);
                for (at, reading) in [(2, 200), (3, 20), (4, 200)] {
                    // Only the journal's line that the held watch reset.
                    assert!(
                        engine
                            .observe(
                                "air/state",
                                at * 1_000_000,
                                format!(r#"{{"pm2_5":{reading}}}"#).as_bytes(),
                                None,
                            )
                            .iter()
                            .all(|run| run.calls.is_empty() && run.ask.is_none()),
                        "reload resets readings but cannot refund the day's claim"
                    );
                }
                // A fresh rise on the next day is valid. The earlier
                // pending answer must still fail on its old generation.
                engine.clock(0, 5_000_000, MORNING + 86_400_000 - 60_000);
                engine.observe("air/state", 5_000_000, br#"{"pm2_5":20}"#, None);
                engine.clock(0, 6_000_000, MORNING + 86_400_000);
                engine.observe("air/state", 6_000_000, br#"{"pm2_5":20}"#, None);
                let fresh = engine
                    .observe("air/state", 7_000_000, br#"{"pm2_5":200}"#, None)
                    .pop()
                    .unwrap();
                assert!(engine.still(&fresh, 7_000_000).is_some());
                assert!(engine.still(&run, 7_000_000).is_none());
            }
            _ => unreachable!(),
        }
        drop(engine);
        // Losing the pending answer never restores its durable chance,
        // even when a new process sees a fresh rise in the same window.
        let mut restarted =
            Engine::new(vec![skill], true).with_daily_journal(crate::journal(&journal));
        restarted.clock(0, 0, MORNING);
        restarted.observe("air/state", 0, br#"{"pm2_5":20}"#, None);
        assert!(
            restarted
                .observe("air/state", 1_000_000, br#"{"pm2_5":200}"#, None)
                .is_empty(),
            "{boundary} cannot replay the consumed daily chance"
        );
    }
}

/// A scheduled held dim ends on lost clock trust. Its daily chance stays
/// consumed across reload and restart, using this branch's existing dim owner.
#[test]
fn daily_held_dim_keeps_clock_reload_and_restart_fences() {
    use std::os::unix::fs::PermissionsExt;

    const MORNING: u64 = 1_767_225_600_000 + 6 * 3_600_000;
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let daily = load(&skill_with(
        dir.path(),
        "daily-dim",
        r#"
[permissions]
topics = ["air/indoor", "clock/local"]
light = true
[trigger]
name = "morning"
topic = "air/indoor"
field = "co2"
above = 1000
rearm = "ends"
during = { from = "06:00", to = "09:00" }
once_per_day = true
[ask]
policy = "nudge"
[[do]]
light = { dim = 1, until = "ends" }
"#,
    ))
    .unwrap();
    let journal = dir.path().join("daily.json");
    let mut engine =
        Engine::new(vec![daily.clone()], true).with_daily_journal(crate::journal(&journal));
    let local = lamp_local_time::LocalTime::Offset(0);
    engine.clock_in_with_trust(&local, 0, MORNING, false);
    assert!(
        engine
            .observe("air/indoor", 0, br#"{"co2":1200}"#, None)
            .is_empty(),
        "an untrusted clock cannot consume or start the daily chance"
    );
    engine.clock_in_with_trust(&local, 1, MORNING, true);
    let run = engine
        .observe("air/indoor", 1, br#"{"co2":1200}"#, None)
        .pop()
        .expect("clock refusal must not consume the daily claim");
    assert_eq!(run.skill, "daily-dim");
    assert!(run.calls.iter().any(Call::held_until_ends));
    assert!(engine.still(&run, 1).is_some());

    engine.clock_in_with_trust(&local, 2, MORNING, false);
    // The held watch's reset is said in the journal; the end is its own run.
    let (said, ended): (Vec<lamp_skills::Run>, Vec<lamp_skills::Run>) = engine
        .tick(2)
        .into_iter()
        .partition(|run| run.calls.is_empty());
    assert_eq!(
        said.iter()
            .flat_map(|run| &run.events)
            .map(|event| event.why.as_str())
            .collect::<Vec<_>>(),
        ["morning watch reset after 0 s: no trusted local moment"]
    );
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].skill, "daily-dim");
    assert!(matches!(ended[0].calls.as_slice(), [Call::Ends]));
    assert!(engine.still(&run, 2).is_none());
    assert!(engine.replace(vec![daily.clone()]).is_empty());
    engine.clock_in_with_trust(&local, 3, MORNING, true);
    assert!(engine.still(&run, 3).is_none());
    assert!(
        engine
            .observe("air/indoor", 3, br#"{"co2":1200}"#, None)
            .is_empty()
    );
    drop(engine);

    let mut restarted = Engine::new(vec![daily], true).with_daily_journal(crate::journal(&journal));
    restarted.clock(0, 0, MORNING);
    assert!(
        restarted
            .observe("air/indoor", 0, br#"{"co2":1200}"#, None)
            .is_empty(),
        "the claim survives restart"
    );
    restarted.clock(0, 1_000, MORNING + 86_400_000);
    // Only the journal's line: the watch held at 0 stopped holding.
    let said = restarted.observe("air/indoor", 1_000, br#"{"co2":800}"#, None);
    assert!(said.iter().all(|run| run.calls.is_empty()));
    assert_eq!(
        said.iter()
            .flat_map(|run| &run.events)
            .map(|event| event.why.as_str())
            .collect::<Vec<_>>(),
        ["morning watch reset after 0 s: stopped holding: air/indoor co2 no longer above 1000"]
    );
    let runs = restarted.observe("air/indoor", 2_000, br#"{"co2":1200}"#, None);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].skill, "daily-dim");
    assert!(runs[0].calls.iter().any(Call::held_until_ends));
}

#[test]
fn exact_say_and_routine_cue_share_one_speech_slot() {
    let dir = tempfile::tempdir().unwrap();
    for form in ["text", "note"] {
        let definition = format!(
            "[trigger]\ntopic = \"humans/faces/tracked\"\npresent = false\n\
             [ask]\npolicy = \"nudge\"\n[[do]]\nrest = {{ op = \"wake\" }}\n\
             say = {{ {form} = \"Good morning.\", priority = 8, expires = \"1h\" }}\n"
        );
        let path = skill_with(dir.path(), "routine-words", &definition);
        let loaded = load(&path).unwrap();
        assert!(loaded.is_routine());
        let mut engine = Engine::new(vec![loaded], true);
        engine.observe("voice/state", 0, br#"{"state":"resting"}"#, None);
        let calls: Vec<_> = engine
            .observe(Faces::TOPIC, 0, NOBODY.as_bytes(), None)
            .into_iter()
            .flat_map(|run| run.calls)
            .collect();
        assert!(calls.iter().any(|call| matches!(call, Call::Rest(_))));
        assert!(calls.iter().any(|call| matches!(call, Call::Words(_))));
        let path = skill_with(
            dir.path(),
            "routine-words",
            &format!("{definition}\n[[do]]\ncue = \"hum\"\n"),
        );
        let why = load(&path).unwrap_err();
        assert!(why.contains("one say or sound a skill"), "{form}: {why}");
    }
}

#[test]
fn unplug_is_only_an_explicit_single_step_and_admission_is_never_readiness() {
    let dir = tempfile::tempdir().unwrap();
    let valid = include_str!("../../../../skills/prepare-unplug/skill.toml");
    let skill = load(&skill_with(dir.path(), "prepare-unplug", valid)).unwrap();
    assert!(skill.triggers.is_empty());
    // "Never mind" is declared with the skill, latch or not (#2069 P3 1),
    // and moves the body, so never for a text from the app.
    let tools = tools_file(std::slice::from_ref(&skill));
    assert_eq!(tools["tools"][1]["name"], "stay_plugged_in");
    assert_eq!(
        tools["body"],
        serde_json::json!(["prepare_to_unplug", "stay_plugged_in"])
    );
    let mut engine = Engine::new(vec![skill], true);
    let run = engine
        .tool("prepare_to_unplug", &serde_json::json!({}), 1)
        .unwrap();
    assert_eq!(run.calls, [Call::PrepareUnplug]);
    assert_eq!(lamp_skills::told(&run.calls)["ready"], false);
    for (name, text) in [
        (
            "false",
            valid.replace("prepare_unplug = true", "prepare_unplug = false"),
        ),
        (
            "no-tool",
            valid.replace("tool = \"prepare_to_unplug\"\n", ""),
        ),
        ("speech", format!("{valid}say = \"Safe to unplug now\"\n")),
        (
            "movement",
            format!("{valid}[[do]]\nbody = {{ gesture = \"nod\" }}\n"),
        ),
        (
            "automatic",
            format!("{valid}\n[trigger]\ntopic = \"voice/state\"\nwhen = \"appears\"\n"),
        ),
    ] {
        assert!(
            load(&skill_with(dir.path(), "prepare-unplug", &text)).is_err(),
            "{name}"
        );
    }
}

#[test]
fn unplug_operation_is_the_core_grant_not_the_skill_name() {
    let dir = tempfile::tempdir().unwrap();
    let valid = include_str!("../../../../skills/prepare-unplug/skill.toml");
    let ungranted = valid.replace("core = [\"prepare_unplug\"]\n", "");
    assert_ne!(ungranted, valid);
    for name in ["desk-rest", "prepare-unplug"] {
        let why = load(&skill_with(&dir.path().join(name), name, &ungranted)).unwrap_err();
        assert!(
            why.contains("belongs only to a core skill granted core = [\"prepare_unplug\"]"),
            "{why}"
        );
    }
    // A core skill declaring the grant gets it, whatever its name.
    let renamed = load(&skill_with(&dir.path().join("granted"), "desk-rest", valid)).unwrap();
    assert!(renamed.prepares_unplug());
    for wrong in [
        "[\"prepare_unplug\", \"prepare_unplug\"]",
        "[\"everything\"]",
    ] {
        let text = valid.replace("[\"prepare_unplug\"]", wrong);
        let why = load(&skill_with(
            &dir.path().join("wrong"),
            "prepare-unplug",
            &text,
        ))
        .unwrap_err();
        assert!(why.contains("[permissions] core"), "{why}");
    }
}

/// The startle (#2822): its move is its own `[startle]`, only with the
/// `startle` grant, held to Expression's check, and it is Expression's
/// reflex, so the skill has no trigger, tool or steps of its own.
#[test]
fn the_startle_is_its_granted_skills_move_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let skill = load(&repo_skill_with(
        dir.path(),
        "startle",
        "version",
        "version",
    ))
    .unwrap();
    assert!(skill.tool.is_none());
    for (case, from, to, why) in [
        (
            "no-grant",
            "core = [\"startle\"]",
            "",
            "[startle] belongs only",
        ),
        ("no-move", "\n[startle]\n", "\n[unknown]\n", "skill.toml"),
        (
            "moves-the-body",
            "shoulder = 0.0",
            "shoulder = 0.1",
            "head clip",
        ),
        (
            "an-ask",
            "\n[startle]\n",
            "\n[ask]\npolicy = \"nudge\"\n\n[startle]\n",
            "Expression's reflex",
        ),
    ] {
        let error = load(&repo_skill_with(
            &dir.path().join(case),
            "startle",
            from,
            to,
        ))
        .unwrap_err();
        assert!(error.contains(why), "{case}: {error}");
    }
}

/// #940's first move: prepare-unplug's words are its own `[unplug]`, only
/// with the `prepare_unplug` grant, and each line words as a say's are. A
/// file from before `[unplug]` says the built-in words, for one release,
/// and the journal says so (the first builder's P2 on #2632).
#[test]
fn unplug_words_are_the_granted_skills_own() {
    let dir = tempfile::tempdir().unwrap();
    let valid = include_str!("../../../../skills/prepare-unplug/skill.toml");
    let skill = load(&skill_with(dir.path(), "prepare-unplug", valid)).unwrap();
    assert_eq!(
        skill.unplug.as_ref().unwrap().ready,
        "My arm is folded. You can unplug me now."
    );
    // The grant without its words.
    let start = valid.find("[unplug]").unwrap();
    let end = start + valid[start..].find("\n\n").unwrap() + 2;
    let wordless = format!("{}{}", &valid[..start], &valid[end..]);
    let older = load(&skill_with(
        &dir.path().join("wordless"),
        "prepare-unplug",
        &wordless,
    ))
    .unwrap();
    assert_eq!(older.unplug, None);
    let (words, said) = lamp_skills::unplug_words(&[older, skill.clone()]);
    assert_eq!(
        words["prepare-unplug"],
        lamp_skills::UnplugLines::built_in()
    );
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("for this release only"), "{said:?}");
    // Words without the grant, in a skill with no fold.
    let ungranted = valid
        .replace("core = [\"prepare_unplug\"]\n", "")
        .replace("body = { prepare_unplug = true }", "say = \"Resting.\"");
    assert_ne!(ungranted, valid);
    let why = load(&skill_with(
        &dir.path().join("ungranted"),
        "desk-rest",
        &ungranted,
    ))
    .unwrap_err();
    assert!(why.contains("only with that grant"), "{why}");
    // A line that isn't words.
    let check = "check = \"I can't get up by myself; I need to be checked.\"";
    for bad in [
        "\"\"".to_owned(),
        "\"a\\u0007b\"".to_owned(),
        format!("\"{}\"", "x".repeat(901)),
    ] {
        let text = valid.replace(check, &format!("check = {bad}"));
        assert_ne!(text, valid);
        let why = load(&skill_with(
            &dir.path().join("bad"),
            "prepare-unplug",
            &text,
        ))
        .unwrap_err();
        assert!(why.contains("[unplug] check is words"), "{why}");
    }
}

/// #940's second move: guard mode's words are its own `[watch.words]`. A
/// copy from before them, which a lamp keeps since guard mode is
/// installable, says the built-in ones for one release, marked so
/// lamp-skills' journal says so.
#[test]
fn a_watch_from_before_its_words_says_the_built_in_ones_for_one_release() {
    let dir = tempfile::tempdir().unwrap();
    let toml = include_str!("../../../../skills/guard-mode/skill.toml");
    let own = load(&skill_with(dir.path(), "guard-mode", toml)).unwrap();
    let own = own.watch.unwrap();
    assert!(!own.built_in_words);
    assert_eq!(own.words, lamp_skills::watch::Words::built_in());
    let older = &toml[..toml.find("\n# What it says (#940)").unwrap()];
    let older = load(&skill_with(&dir.path().join("older"), "guard-mode", older)).unwrap();
    let older = older.watch.unwrap();
    assert!(older.built_in_words);
    assert_eq!(older.words, lamp_skills::watch::Words::built_in());
}

/// #940's third move: who was here's words are its own `[history.words]`.
/// A copy from before them, which a lamp keeps since who was here is
/// installable, says the built-in ones for one release, marked so
/// lamp-skills' journal says so; a line with a slot not its own is refused.
#[test]
fn a_history_from_before_its_words_says_the_built_in_ones_for_one_release() {
    let dir = tempfile::tempdir().unwrap();
    let toml = include_str!("../../../../skills/who-was-here/skill.toml");
    let own = load(&skill_with(dir.path(), "who-was-here", toml)).unwrap();
    let own = own.history.unwrap();
    assert!(!own.built_in_words);
    assert_eq!(own.words, lamp_skills::visits::Words::built_in());
    let older = &toml[..toml.find("\n# What it says (#940)").unwrap()];
    let older = load(&skill_with(
        &dir.path().join("older"),
        "who-was-here",
        older,
    ))
    .unwrap();
    let older = older.history.unwrap();
    assert!(older.built_in_words);
    assert_eq!(older.words, lamp_skills::visits::Words::built_in());
    let bad = toml.replace("someone = \"someone\"", "someone = \"{who}\"");
    assert_ne!(bad, toml);
    let why = load(&skill_with(&dir.path().join("bad"), "who-was-here", &bad)).unwrap_err();
    assert!(
        why.contains("[history.words] someone has the slots"),
        "{why}"
    );
}

/// #940's next move: Task news' and Reminders' words are their own
/// `[news.words]` and `[reminder.words]`, which the voice reads from the
/// installed file. lamp-skills holds them to the voice's own check: a copy
/// from before them still loads (the voice says its built-in words, for
/// one release), a line with a slot not its own is refused, and so is the
/// table in a skill whose say is not from its source.
#[test]
fn news_and_reminder_words_are_checked_as_the_voice_reads_them() {
    let dir = tempfile::tempdir().unwrap();
    for (name, toml, section, line, broken, from) in [
        (
            "task-news",
            include_str!("../../../../skills/task-news/skill.toml"),
            "news",
            "two = \"two\"",
            "two = \"{who}\"",
            "say = { from = \"tasks\" }",
        ),
        (
            "reminders",
            include_str!("../../../../skills/reminders/skill.toml"),
            "reminder",
            "day = \"about {count} day\"",
            "day = \"about one day\"",
            "say = { from = \"schedule\" }",
        ),
    ] {
        load(&skill_with(&dir.path().join("own"), name, toml)).unwrap();
        let older = &toml[..toml.find("\n# What it says (#940)").unwrap()];
        load(&skill_with(&dir.path().join("older"), name, older)).unwrap();
        let bad = toml.replace(line, broken);
        assert_ne!(bad, toml);
        let why = load(&skill_with(&dir.path().join("bad"), name, &bad)).unwrap_err();
        assert!(why.contains(&format!("[{section}.words] ")), "{why}");
        // The same words in a skill whose say is a note of its own.
        let noted = toml.replace(from, "say = \"Tell them.\"");
        assert_ne!(noted, toml);
        let why = load(&skill_with(&dir.path().join("noted"), name, &noted)).unwrap_err();
        assert!(
            why.contains(&format!("[{section}] is the words of a say")),
            "{why}"
        );
    }
}

#[test]
fn an_installable_or_addon_declaring_a_core_grant_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, grant) in [
        ("installable", "onboarding"),
        ("addon", "prepare_unplug"),
        ("installable", "prepare_unplug"),
    ] {
        let text = format!(
            "kind = \"{kind}\"\nversion = \"1.0.0\"\n\n[permissions]\nspeak = true\ncore = [\"{grant}\"]\n\n[[do]]\nsay = \"Hi.\"\n"
        );
        let source = skill_with(&dir.path().join(kind).join(grant), "greeter", &text);
        let why = load(&source).unwrap_err();
        assert!(
            why.contains("requires kind = core") && why.contains(kind),
            "{why}"
        );
        let installed = dir.path().join("installed");
        fs::create_dir_all(&installed).unwrap();
        assert!(lamp_skills::package::install(&installed, None, &source).is_err());
        assert!(!installed.join("greeter").exists());
    }
}

#[test]
fn no_skill_may_take_the_reserved_never_mind_tool() {
    let dir = tempfile::tempdir().unwrap();
    let why = load(&skill_with(
        dir.path(),
        "desk-rest",
        "tool = \"stay_plugged_in\"\n\n[[do]]\nsay = \"Hi.\"\n",
    ))
    .unwrap_err();
    assert!(why.contains("reserved"), "{why}");
}

#[test]
fn unplug_requires_core_kind_and_each_declared_permission() {
    let dir = tempfile::tempdir().unwrap();
    let valid = include_str!("../../../../skills/prepare-unplug/skill.toml");
    let root = dir.path().join("source");
    for kind in ["installable", ""] {
        let text = if kind.is_empty() {
            valid.replace("kind = \"core\"\n", "")
        } else {
            valid.replace("kind = \"core\"", "kind = \"installable\"")
        };
        let why = load(&skill_with(&root, "prepare-unplug", &text)).unwrap_err();
        assert!(why.contains("requires kind = core"), "{why}");
    }
    for permission in ["body", "speak"] {
        let text = valid.replace(
            &format!("{permission} = true"),
            &format!("{permission} = false"),
        );
        let why = load(&skill_with(&root, "prepare-unplug", &text)).unwrap_err();
        assert!(why.contains("not permitted"), "{why}");
    }
    for topic in lamp_skills::unplug::READ_TOPICS {
        let text = valid.replace(topic, "unused/state");
        let why = load(&skill_with(&root, "prepare-unplug", &text)).unwrap_err();
        assert!(
            why.contains(topic) && why.contains("not permitted"),
            "{why}"
        );
    }
    let source = skill_with(&root, "prepare-unplug", valid);
    let installed = dir.path().join("installed");
    fs::create_dir(&installed).unwrap();
    let why = lamp_skills::package::install(&installed, None, &source).unwrap_err();
    assert!(why.contains("core"), "{why}");
    copy(&source, &installed.join("prepare-unplug"));
    assert!(
        lamp_skills::package::remove(&installed, None, "prepare-unplug")
            .unwrap_err()
            .contains("core")
    );
    assert!(installed.join("prepare-unplug/skill.toml").exists());
}

#[test]
fn unplug_core_is_installed_but_hidden_and_uncallable_with_switch_off() {
    use lamp_body::unplug::Request;
    let dir = tempfile::Builder::new()
        .prefix("uo")
        .tempdir_in("/tmp")
        .unwrap();
    let skills = dir.path().join("skills");
    copy(
        &skills_root().join("prepare-unplug"),
        &skills.join("prepare-unplug"),
    );
    // An ordinary core tool leaves a catalog file; an empty catalog is
    // deliberately removed by the runtime rather than written as [].
    copy(&skills_root().join("dance"), &skills.join("dance"));
    let root = dir.path().join("bus");
    let bus = Bus::new(&root).unwrap();
    let tools = dir.path().join("tools");
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                skills.as_os_str(),
                "--bus-root".as_ref(),
                root.as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
            ])
            .env_remove("LAMP_UNPLUG")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while !tools.join("tools.json").exists() || !tools.join("call.sock").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    let catalog: serde_json::Value =
        serde_json::from_slice(&fs::read(tools.join("tools.json")).unwrap()).unwrap();
    let names: Vec<_> = catalog["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["dance"]);
    let mut caller = UnixStream::connect(tools.join("call.sock")).unwrap();
    caller
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    writeln!(
        caller,
        "{}",
        serde_json::json!({"op":"call","name":"prepare_to_unplug","args":{}})
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(caller).read_line(&mut line).unwrap();
    let answer: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["ok"], false, "{answer}");
    assert!(bus.latest(Request::TOPIC).unwrap().is_none());
}

#[test]
fn unplug_tool_returns_before_folding_and_says_ready_only_after_render_receipt() {
    use lamp_body::unplug::{Phase, Request, State};
    use lamp_bus::Kind;
    use serde_json::{Value, json};
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    copy(
        &skills_root().join("prepare-unplug"),
        &skills.join("prepare-unplug"),
    );
    let root = dir.path().join("bus");
    let bus = Bus::new(&root).unwrap();
    let tools = dir.path().join("tools");
    let say_socket = dir.path().join("say.sock");
    let say = UnixListener::bind(&say_socket).unwrap();
    say.set_nonblocking(true).unwrap();
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                skills.as_os_str(),
                "--bus-root".as_ref(),
                root.as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--say-socket".as_ref(),
                say_socket.as_os_str(),
            ])
            .env("LAMP_UNPLUG", "on")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if tools.join("tools.json").exists() && tools.join("call.sock").exists() {
            break;
        }
        assert!(Instant::now() < deadline, "skill never became available");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut caller = UnixStream::connect(tools.join("call.sock")).unwrap();
    caller
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let admitted = Instant::now();
    writeln!(
        caller,
        "{}",
        json!({"op":"call","name":"prepare_to_unplug","args":{}})
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(caller).read_line(&mut line).unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["ok"], true, "{response}");
    assert_eq!(response["result"]["ready"], false);
    eprintln!("unplug tool admission on host: {:?}", admitted.elapsed());
    let request = loop {
        if let Some(message) = bus.latest(Request::TOPIC).unwrap() {
            break message.parse::<Request>().unwrap();
        }
        assert!(Instant::now() < deadline, "no body request");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(say.accept().is_err(), "readiness spoken at admission");
    let mut body = bus
        .publisher_declared(State::TOPIC, &State::declaration(), "body")
        .unwrap();
    let mut expression = bus
        .publisher(
            lamp_skills::unplug::EXPRESSION_TOPIC,
            Kind::Latest,
            "expression",
        )
        .unwrap();
    expression.expires_after(Some(Duration::from_millis(500)));
    let mut ring = bus
        .publisher(lamp_skills::unplug::RING_TOPIC, Kind::Latest, "ring")
        .unwrap();
    ring.expires_after(Some(Duration::from_millis(500)));
    let state = State {
        request: request.request.clone(),
        phase: Phase::Ready,
        why: String::new(),
    };
    let asleep = json!({"request":request.request,"asleep":true});
    // A published plan without a rendered frame must not become speech.
    for _ in 0..5 {
        let now = lamp_ipc::monotonic_us();
        body.publish_json(now, &state).unwrap();
        expression.publish_json(now, &asleep).unwrap();
        assert!(
            say.accept().is_err(),
            "readiness spoken without a ring receipt"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut connection = loop {
        let now = lamp_ipc::monotonic_us();
        body.publish_json(now, &state).unwrap();
        expression.publish_json(now, &asleep).unwrap();
        ring.publish_json(now, &asleep).unwrap();
        if let Ok((stream, _)) = say.accept() {
            break stream;
        }
        assert!(
            Instant::now() < deadline,
            "no readiness request after physical and rendered proof"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    // macOS carries O_NONBLOCK from the listener; wait for the client's line.
    connection.set_nonblocking(false).unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&connection).read_line(&mut line).unwrap();
    let ready: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(ready["unplug_request"], request.request);
    assert_eq!(ready["expires_in_ms"], 500);
    assert_eq!(ready["text"], "My arm is folded. You can unplug me now.");
    writeln!(connection, "{}", json!({"outcome":"spoken"})).unwrap();
    assert_eq!(
        bus.latest(Request::TOPIC)
            .unwrap()
            .unwrap()
            .parse::<Request>()
            .unwrap(),
        request
    );
}

/// What the product's `prepare-unplug` asks before it turns the lamp off,
/// as its `skill.toml` words it (#5774's P2).
const ASK_OFF: &str = "Shall I turn myself off now";
/// What it says when an update holds the turn-off (#5763's call (a), point
/// 5; #5777's P2: it stands up and asks to be told again).
const UPDATING: &str = "ask me again once it's done";
/// The change helper's refusal while an update installs.
const INSTALLING: &str = "an update is being installed: try again once it is done";

/// A lamp-skills with `LAMP_UNPLUG=on` and a turn-off socket (the product's
/// setup change helper, #5763's P1), driven to a confirmed fold: a running
/// lamp, its storage still written, must never say "You can unplug me now".
/// The helper answers each line with the next of `answers` (the last again
/// after them). `heard`, when given, is a line the person says that many ms
/// after the lamp asks whether to turn off (past the echo tail at 1.5 s, or
/// inside it). With `busy`, the room is busy throughout. Runs `for_s`
/// seconds; returns what the helper was asked, every say asked, and whether
/// the fold was cancelled (the lamp stood up).
fn unplug_with_turn_off(
    answers: &[serde_json::Value],
    heard: Option<(&str, u64)>,
    busy: bool,
    for_s: u64,
) -> (Vec<String>, Vec<serde_json::Value>, bool) {
    use lamp_body::unplug::{Phase, Request, State};
    use lamp_bus::Kind;
    use serde_json::{Value, json};
    let dir = tempfile::Builder::new()
        .prefix("uf")
        .tempdir_in("/tmp")
        .unwrap();
    let skills = dir.path().join("skills");
    copy(
        &skills_root().join("prepare-unplug"),
        &skills.join("prepare-unplug"),
    );
    let root = dir.path().join("bus");
    let bus = Bus::new(&root).unwrap();
    let tools = dir.path().join("tools");
    let say_socket = dir.path().join("say.sock");
    let say = UnixListener::bind(&say_socket).unwrap();
    say.set_nonblocking(true).unwrap();
    let off_socket = dir.path().join("change.sock");
    let helper = UnixListener::bind(&off_socket).unwrap();
    helper.set_nonblocking(true).unwrap();
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .args([
                "--dir".as_ref(),
                skills.as_os_str(),
                "--bus-root".as_ref(),
                root.as_os_str(),
                "--tools-dir".as_ref(),
                tools.as_os_str(),
                "--say-socket".as_ref(),
                say_socket.as_os_str(),
            ])
            .env("LAMP_UNPLUG", "on")
            .env(lamp_skills::unplug::OFF_SOCKET_ENVIRONMENT, &off_socket)
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tools.join("tools.json").exists() || !tools.join("call.sock").exists() {
        assert!(Instant::now() < deadline, "skill never became available");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut voice = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut room = bus
        .publisher_declared(
            lamp_msgs::RoomState::TOPIC,
            &lamp_msgs::RoomState::declaration(),
            "voice",
        )
        .unwrap();
    if busy {
        room.publish_json(
            lamp_ipc::monotonic_us(),
            &lamp_msgs::RoomState {
                state: lamp_msgs::Room::Busy,
                another_voice: None,
            },
        )
        .unwrap();
    }
    let mut caller = UnixStream::connect(tools.join("call.sock")).unwrap();
    caller
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    writeln!(
        caller,
        "{}",
        json!({"op":"call","name":"prepare_to_unplug","args":{}})
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(caller).read_line(&mut line).unwrap();
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["ok"], true, "{response}");
    let request = loop {
        if let Some(message) = bus.latest(Request::TOPIC).unwrap() {
            break message.parse::<Request>().unwrap();
        }
        assert!(Instant::now() < deadline, "no body request");
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut body = bus
        .publisher_declared(State::TOPIC, &State::declaration(), "body")
        .unwrap();
    let mut expression = bus
        .publisher(
            lamp_skills::unplug::EXPRESSION_TOPIC,
            Kind::Latest,
            "expression",
        )
        .unwrap();
    expression.expires_after(Some(Duration::from_millis(500)));
    let mut ring = bus
        .publisher(lamp_skills::unplug::RING_TOPIC, Kind::Latest, "ring")
        .unwrap();
    ring.expires_after(Some(Duration::from_millis(500)));
    let state = State {
        request: request.request.clone(),
        phase: Phase::Ready,
        why: String::new(),
    };
    let asleep = json!({"request":request.request,"asleep":true});
    let (mut asked, mut said) = (Vec::new(), Vec::new());
    let mut answers = answers.iter();
    let mut answer = answers.next().unwrap().clone();
    let mut heard_at = None;
    // Every say asked and every helper line, answered, for `for_s` s of proof.
    let until = Instant::now() + Duration::from_secs(for_s);
    while Instant::now() < until {
        let now = lamp_ipc::monotonic_us();
        // The body keeps its proof until a cancel stands it up.
        if bus
            .latest(lamp_body::unplug::CANCEL_TOPIC)
            .unwrap()
            .is_none()
        {
            body.publish_json(now, &state).unwrap();
            expression.publish_json(now, &asleep).unwrap();
            ring.publish_json(now, &asleep).unwrap();
        }
        if let Ok((stream, _)) = helper.accept() {
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            asked.push(line.trim().to_owned());
            writeln!(&stream, "{answer}").unwrap();
            if let Some(next) = answers.next() {
                answer = next.clone();
            }
        }
        if let Ok((stream, _)) = say.accept() {
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let ask: Value = serde_json::from_str(&line).unwrap();
            // #5777 (lamp-52e6, 10 Nov 12:43): the chat model refused the
            // ask as a note ("it isn't mine to say") and the stay note was
            // dropped as user_interrupted. Every line is the voice's exact
            // words, never a note the model may decline or reword.
            assert_eq!(ask["exact"], true, "{ask}");
            assert!(ask.get("note").is_none(), "{ask}");
            if let Some((_, after_ms)) = heard
                && ask["text"]
                    .as_str()
                    .is_some_and(|text| text.contains(ASK_OFF))
            {
                heard_at = Some(Instant::now() + Duration::from_millis(after_ms));
            }
            said.push(ask);
            // Begun, then spoken, as the voice answers: a stay cancels at its begun.
            writeln!(&stream, "{}", json!({"event":"begun"})).unwrap();
            writeln!(&stream, "{}", json!({"outcome":"spoken"})).unwrap();
        }
        if let (Some(at), Some((text, _))) = (heard_at, heard)
            && Instant::now() >= at
        {
            heard_at = None;
            voice
                .publish_json(
                    lamp_ipc::monotonic_us(),
                    &Speech {
                        text: text.into(),
                        finished: true,
                        locale: None,
                        request: None,
                    },
                )
                .unwrap();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let stood = bus
        .latest(lamp_body::unplug::CANCEL_TOPIC)
        .unwrap()
        .is_some();
    (asked, said, stood)
}

/// Each say's note, or its text, in order.
fn notes(said: &[serde_json::Value]) -> Vec<String> {
    said.iter()
        .map(|ask| {
            ask["note"]
                .as_str()
                .or(ask["text"].as_str())
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

/// #5774's P2: a confirmed fold turns the lamp off only after it asked and
/// heard a spoken yes, the lamp's one yes (`first_stand::is_yes`). The ask
/// is said before the runner, which says the last words itself.
#[test]
fn a_lamp_with_a_turn_off_socket_turns_off_at_the_fold_only_after_a_spoken_yes() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[serde_json::json!({"done":{"shutting_down":true}})],
        Some(("yes", 1_700)),
        false,
        5,
    );
    let notes = notes(&said);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains(ASK_OFF), "{notes:?}");
    assert!(notes.iter().all(|note| !note.contains("unplug me now")));
    assert_eq!(asked, [r#"{"shutdown":"lamp"}"#], "said: {notes:?}");
    assert!(!stood);
}

/// #5774's P2: a false fold (a TV's "I'm unplugging you", "I'm unplugging
/// the kettle") that hears no yes never powers off: it says it will stay
/// and stands up, as a "never mind" does.
#[test]
fn a_fold_that_hears_no_yes_stands_up_and_never_turns_off() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[serde_json::json!({"done":{"shutting_down":true}})],
        Some(("no, the kettle", 1_700)),
        false,
        5,
    );
    let notes = notes(&said);
    assert!(asked.is_empty(), "asked {asked:?}, said {notes:?}");
    // Said as written in the skill's file, word for word (#5777).
    assert_eq!(
        notes,
        [
            "My arm is folded. Shall I turn myself off now? Say yes, and I will.",
            "Okay, I'll stay."
        ]
    );
    assert_eq!(said[1]["priority"], 8, "{said:?}");
    assert!(stood, "{notes:?}");
}

/// Refused, the lamp says not to unplug it yet and stands up as after
/// "never mind": nothing kept holds it folded.
#[test]
fn a_refused_turn_off_says_not_to_unplug_yet_and_never_says_unplug_me_now() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[serde_json::json!({"refused":"the change helper is busy"})],
        Some(("yes, go ahead", 1_700)),
        false,
        5,
    );
    assert_eq!(asked, [r#"{"shutdown":"lamp"}"#]);
    let notes = notes(&said);
    assert!(notes.iter().all(|note| !note.contains("unplug me now")));
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].contains("please don't unplug me yet"), "{notes:?}");
    // lamp-52e6, build 11913: the kept request held it folded until a reboot.
    assert!(
        stood,
        "a turn-off not taken left the fold latched: {notes:?}"
    );
}

/// #5777's P2: an update holds the turn-off, and an install round restarts
/// lamp-skills, so no wait for it may live in lamp-skills (one did: after
/// "keep me plugged in" a restart left the lamp folded, never off and never
/// up). Refused for an update, the lamp says it can't turn off yet, stands
/// up at once and asks to be told again: nothing is left waiting, so a
/// restart mid-update leaves nothing undone. The helper is asked once.
#[test]
fn a_turn_off_held_by_an_update_stands_up_at_once_and_asks_to_be_told_again() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[
            serde_json::json!({"refused": INSTALLING}),
            serde_json::json!({"done":{"shutting_down":true}}),
        ],
        Some(("yes", 1_700)),
        false,
        6,
    );
    let notes = notes(&said);
    assert_eq!(asked, [r#"{"shutdown":"lamp"}"#], "said: {notes:?}");
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].contains(UPDATING), "{notes:?}");
    assert!(stood, "the fold was left latched: {notes:?}");
}

/// #5777's P3: a yes in a busy room (`room/state`) is not taken: the lamp
/// stays and stands up, never off.
#[test]
fn a_yes_in_a_busy_room_stands_up_and_never_turns_off() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[serde_json::json!({"done":{"shutting_down":true}})],
        Some(("yes", 1_700)),
        true,
        5,
    );
    let notes = notes(&said);
    assert!(asked.is_empty(), "asked {asked:?}, said {notes:?}");
    assert!(notes[1].contains("Okay, I'll stay"), "{notes:?}");
    assert!(stood);
}

/// #5777's P3: a yes heard inside the ask's echo tail (1.5 s) is the lamp's
/// own, never taken; with no other line in the 30 s wait the lamp stays and
/// stands up.
#[test]
fn a_yes_in_the_echo_tail_is_not_taken_and_the_wait_ends_standing_up() {
    let (asked, said, stood) = unplug_with_turn_off(
        &[serde_json::json!({"done":{"shutting_down":true}})],
        Some(("yes", 500)),
        false,
        34,
    );
    let notes = notes(&said);
    assert!(asked.is_empty(), "asked {asked:?}, said {notes:?}");
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].contains("Okay, I'll stay"), "{notes:?}");
    assert!(stood);
}

#[test]
fn onboarding_consent_clauses_cannot_be_removed_when_loading_or_packaging() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("onboarding");
    copy(&skills_root().join("onboarding"), &folder);
    let shipped = fs::read_to_string(folder.join("skill.toml")).unwrap();
    let edit = |text: &str, step: &str, mode: &str, from: &str, to: &str| {
        let header = format!("[onboarding.steps.{step}]\n");
        let (before, section) = text.split_once(&header).unwrap();
        let key = format!("{mode} = ");
        let (before_note, note_and_rest) = section.split_once(&key).unwrap();
        let (note, rest) = note_and_rest.split_once('\n').unwrap();
        assert!(note.contains(from));
        format!(
            "{before}{header}{before_note}{key}{}\n{rest}",
            note.replace(from, to)
        )
    };
    for (step, clause) in [
        (
            "who_you_are",
            "only after a clear yes call remember_my_face",
        ),
        ("room_sounds", "done only after a clear yes"),
        ("face_expressions", "done only after a clear yes"),
    ] {
        for mode in ["first", "reoffer"] {
            for replacement in ["", "a yes is not needed"] {
                let text = edit(&shipped, step, mode, clause, replacement);
                fs::write(folder.join("skill.toml"), text).unwrap();
                assert!(load(&folder).is_err(), "loaded {step}/{mode}/{replacement}");
                let error =
                    lamp_skills::package::pack(&folder, &dir.path().join("bad")).unwrap_err();
                assert!(error.contains("clear-yes consent clause"), "{error}");
            }
        }
    }
    fs::write(folder.join("skill.toml"), shipped).unwrap();
    assert!(load(&folder).is_ok());
    // Core skills ship with the product: after valid data passes loading,
    // packaging still refuses them for that existing, separate reason.
    let error = lamp_skills::package::pack(&folder, &dir.path().join("good")).unwrap_err();
    assert!(error.contains("is a core skill"), "{error}");
}

#[test]
fn onboarding_data_is_required_and_checked_before_a_skill_loads() {
    let dir = tempfile::tempdir().unwrap();
    for (i, from, to) in [
        (
            0,
            "order = [\"where_you_sit\",",
            "order = [\"who_you_are\",",
        ),
        (1, "reoffer_after_s = 86400", "reoffer_after_s = 0"),
        (2, "after_answers = 1", "after_answers = 9"),
        (3, "{location}", "{wrong}"),
        (4, "{name}", "{name}{name}"),
    ] {
        let folder = repo_skill_with(&dir.path().join(i.to_string()), "onboarding", from, to);
        assert!(
            load(&folder).is_err(),
            "accepted invalid onboarding data {i}"
        );
        assert!(
            lamp_skills::package::pack(&folder, &dir.path().join(format!("bad-{i}"))).is_err(),
            "packaged invalid onboarding data {i}"
        );
    }
    let missing = dir.path().join("missing/onboarding");
    copy(&skills_root().join("onboarding"), &missing);
    let manifest = fs::read_to_string(missing.join("skill.toml")).unwrap();
    let without = manifest
        .split("# The walk reads this checked data once")
        .next()
        .unwrap();
    fs::write(missing.join("skill.toml"), without).unwrap();
    assert!(
        load(&missing)
            .unwrap_err()
            .contains("requires [onboarding]")
    );
    let oversized = dir.path().join("oversized/onboarding");
    copy(&skills_root().join("onboarding"), &oversized);
    fs::write(
        oversized.join("skill.toml"),
        format!("{manifest}\n#{}", "x".repeat(65_536)),
    )
    .unwrap();
    assert!(load(&oversized).is_err());
    assert!(load(&skills_root().join("onboarding")).is_ok());
}

/// #2602: a nudge's due chance that a gate drops or holds back says one
/// journal line naming the gate, once while its trigger holds: its
/// cooldown, the quiet hours, its active hours, its day's most, its
/// group's hour, a snooze, off, and a rearm line not yet passed.
#[test]
fn a_dropped_chance_says_its_gate_once() {
    let dir = tempfile::tempdir().unwrap();
    for (top, trigger, ran, line) in [
        (
            "",
            "cooldown = \"20m\"",
            [1, 0, 0],
            "cooling not run: in its cooldown, 20 min left",
        ),
        (
            "[quiet]\nfrom = \"22:00\"\nto = \"08:00\"",
            "",
            [0, 0, 0],
            "quiet not run: quiet hours",
        ),
        (
            "[active]\nfrom = \"10:00\"\nto = \"17:00\"",
            "",
            [0, 0, 0],
            "active not run: outside its active hours",
        ),
        (
            "most_a_day = 1",
            "",
            [1, 0, 0],
            "most not run: its 1 a day already run",
        ),
    ] {
        let name = line.split(' ').next().unwrap();
        let mut engine = Engine::new(vec![nudge_skill(dir.path(), name, top, trigger)], true);
        let runs: Vec<usize> = (0..3)
            .map(|at| stuffy(&mut engine, at * 1_000).len())
            .collect();
        assert_eq!(runs, ran, "{name}");
        assert_eq!(engine.take_dropped(), [line], "{name}");
    }
    // Its group's hour, spent by the first, which the hour then holds back
    // too.
    let budget = |name: &str| {
        nudge_skill(
            dir.path(),
            name,
            "[budget]\ngroup = \"nudges\"\nper_hour = 1",
            "",
        )
    };
    let mut engine = Engine::new(vec![budget("first"), budget("second")], true);
    assert_eq!(stuffy(&mut engine, 0), ["first"]);
    assert!(stuffy(&mut engine, 1_000).is_empty());
    assert_eq!(
        engine.take_dropped(),
        [
            "second not run: its nudges group's hour is spent",
            "first not run: its nudges group's hour is spent"
        ]
    );
    // A snooze, then off, in one spell: each said once.
    let mut engine = Engine::new(
        vec![load(&stoppable(&dir.path().join("stop"))).unwrap()],
        true,
    );
    stop(&mut engine, "snooze", 0).unwrap();
    assert!(!nudges(&mut engine, 1));
    assert!(!nudges(&mut engine, 2));
    stop(&mut engine, "off", 3).unwrap();
    assert!(!nudges(&mut engine, 4));
    assert!(!nudges(&mut engine, 5));
    assert_eq!(
        engine.take_dropped(),
        ["sip not run: snoozed, 720 min left", "sip not run: off"]
    );
    // Back over the line too soon: not rearmed.
    let mut engine = Engine::new(vec![nudge_skill(dir.path(), "air", "", ONCE)], true);
    assert_eq!(stuffy(&mut engine, 0), ["air"]);
    engine.observe("air/indoor", 1_000_000, br#"{"co2":900}"#, None);
    assert!(stuffy(&mut engine, 2_000).is_empty());
    assert!(stuffy(&mut engine, 3_000).is_empty());
    assert_eq!(
        engine.take_dropped(),
        ["air not run: not rearmed: co2 below 1000 for 600 s first"]
    );
    // A list's item that comes while its while does not hold.
    let news = skill_with(
        dir.path(),
        "news",
        &BY_ITEM.replace(
            "[ask]",
            "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n[ask]",
        ),
    );
    let mut engine = Engine::new(vec![load(&news).unwrap()], true);
    engine.observe("voice/state", 0, br#"{"state":"speaking"}"#, None);
    for (at, list) in [
        (1, [(1, "idle"), (2, "working")]),
        (2, [(1, "idle"), (2, "idle")]),
    ] {
        let payload = tasks(&list);
        assert!(
            engine
                .observe("tasks/status", at * 1_000_000, payload.as_bytes(), None)
                .is_empty()
        );
    }
    assert_eq!(
        engine.take_dropped(),
        ["news not run: an item came, but its while did not hold: voice/state state resting"]
    );
}

/// #2602's P3s: a nudge resting after runs nobody noticed, a `[budget]`
/// member another of its group waits ahead of (said though the same hold
/// said its group's hour was spent: each reason is its own gate), and a
/// `[[while]]` that holds a chance back with no `wait`, each say one line.
#[test]
fn resting_a_budget_queue_and_a_while_without_a_wait_say_why_not_run() {
    let dir = tempfile::tempdir().unwrap();
    // Two runs nobody noticed: the third chance finds it resting.
    let mut engine = Engine::new(vec![resting_skill(dir.path(), 2)], true);
    for (at, ran) in [(0, 1), (21, 1), (42, 0)] {
        faces(&mut engine, at * 1_000, &seated(false));
        assert_eq!(stuffy(&mut engine, at * 1_000).len(), ran, "at {at} s");
        faces(
            &mut engine,
            (at + 5) * 1_000,
            &desk_face(0.45, 0.3, 0.22, false),
        );
        faces(&mut engine, (at + 11) * 1_000, &seated(false));
    }
    assert!(
        engine
            .take_dropped()
            .contains(&"sip not run: resting after runs nobody noticed, 720 min left".to_owned())
    );
    // The hour is first's at 0 s; second waits from 0 s, first from 1 s,
    // so when the hour frees, first is behind second.
    let budget = |name: &str| {
        nudge_skill(
            dir.path(),
            name,
            "[budget]\ngroup = \"nudges\"\nper_hour = 1",
            "",
        )
    };
    let mut engine = Engine::new(vec![budget("first"), budget("second")], true);
    assert_eq!(stuffy(&mut engine, 0), ["first"]);
    for at in (1..3_600).step_by(30) {
        assert!(stuffy(&mut engine, at * 1_000).is_empty(), "at {at} s");
    }
    assert_eq!(stuffy(&mut engine, 3_601_000), ["second"]);
    assert_eq!(
        engine.take_dropped(),
        [
            "second not run: its nudges group's hour is spent",
            "first not run: its nudges group's hour is spent",
            "first not run: another nudges skill waits first",
        ]
    );
    // A while with no `wait`: the chance is spent, and says why.
    let mut engine = Engine::new(
        vec![nudge_skill(
            dir.path(),
            "hush",
            "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"",
            "",
        )],
        true,
    );
    engine.observe("voice/state", 0, br#"{"state":"speaking"}"#, None);
    assert!(stuffy(&mut engine, 1_000).is_empty());
    assert_eq!(
        engine.take_dropped(),
        ["hush not run: its while did not hold: voice/state state resting"]
    );
}

// The core skill offers a chance to Voice; a Schedule count is not a delivery
// receipt. These tests keep that trigger boundary separate from the runner's
// existing requirement that Voice begin the say before the body moves.
mod reminder_pending {
    use super::*;
    use lamp_msgs::{ClockStamp, ScheduleDue, ScheduleNotice};

    fn report(pending: u32, ready: bool, enabled: bool) -> ScheduleDue {
        ScheduleDue {
            stamp: ClockStamp {
                clock_id: "schedule".into(),
                at_us: 0,
                sequence: 1,
            },
            store_id: "0123456789abcdef0123456789abcdef".into(),
            revision: 3,
            enabled,
            ready,
            pending,
            waiting_for_clock: 0,
            oldest: (pending > 0 && ready && enabled).then_some(ScheduleNotice {
                id: 188,
                delivery: 1,
                due_unix_ms: 1_792_130_400_000,
                late_by_ms: None,
                late: false,
            }),
        }
    }

    fn send_due(
        engine: &mut Engine,
        at_us: u64,
        mut due: ScheduleDue,
        expires_ms: u64,
    ) -> Vec<lamp_skills::Run> {
        due.stamp.at_us = at_us;
        due.stamp.sequence = at_us + 1;
        due.check().unwrap();
        engine.observe(
            ScheduleDue::TOPIC,
            at_us,
            &serde_json::to_vec(&due).unwrap(),
            Some(expires_ms),
        )
    }

    fn heartbeat_due(
        engine: &mut Engine,
        second: u64,
        due: ScheduleDue,
        voice: &str,
    ) -> Vec<lamp_skills::Run> {
        let at_us = second * 1_000_000;
        assert!(
            engine
                .observe(Faces::TOPIC, at_us, FACE.as_bytes(), Some(3_000))
                .is_empty()
        );
        assert!(
            engine
                .observe(
                    "voice/state",
                    at_us,
                    &serde_json::to_vec(&serde_json::json!({ "state": voice })).unwrap(),
                    Some(3_000),
                )
                .is_empty()
        );
        send_due(engine, at_us, due, 3_000)
    }

    fn heartbeat(
        engine: &mut Engine,
        second: u64,
        pending: u32,
        ready: bool,
        enabled: bool,
        voice: &str,
    ) -> Vec<lamp_skills::Run> {
        heartbeat_due(engine, second, report(pending, ready, enabled), voice)
    }

    fn one_chance(runs: Vec<lamp_skills::Run>) {
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert!(!runs[0].queue, "ordinary triggers do not queue more runs");
        assert_eq!(
            runs[0].calls.iter().map(Call::named).collect::<Vec<_>>(),
            [
                (
                    "body.gaze",
                    serde_json::json!({"look_at":"face","x":0.0,"y":-0.25,"size":0.25}),
                ),
                ("say", serde_json::json!({"from":"schedule"})),
            ]
        );
    }

    #[test]
    fn unchanged_held_reminder_has_one_chance_across_sixty_heartbeats() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        let mut chances = Vec::new();
        // This bus metadata can remain positive for a held occurrence. Its
        // unchanged heartbeats are not sixty new delivery opportunities.
        for second in 0..60 {
            chances.extend(heartbeat(&mut engine, second, 1, true, true, "resting"));
        }
        one_chance(chances);
    }

    #[test]
    fn core_reminders_can_request_again_after_talk_with_pending_still_positive() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        assert!(heartbeat(&mut engine, 0, 0, true, true, "resting").is_empty());
        one_chance(heartbeat(&mut engine, 1, 1, true, true, "resting"));

        // The original chance has already been taken. Heartbeats stay one
        // second apart throughout a talk longer than a source ask's 20 s
        // lifetime, so neither an absent count nor stale source rearms it.
        for second in 2..=30 {
            let voice = match second {
                2..=10 => "listening",
                11..=20 => "thinking",
                _ => "speaking",
            };
            assert!(heartbeat(&mut engine, second, 1, true, true, voice).is_empty());
        }

        // An older held occurrence can keep this same oldest/count positive
        // when a later one becomes due. Held state and actual offers are not
        // on this bus: only Voice's durable consumer may choose a delivery.
        // The skill must offer another chance without requiring pending=0.
        one_chance(heartbeat(&mut engine, 31, 1, true, true, "resting"));
        assert!(heartbeat(&mut engine, 32, 1, true, true, "resting").is_empty());
        one_chance(heartbeat(&mut engine, 33, 2, true, true, "resting"));
        assert!(heartbeat(&mut engine, 34, 2, true, true, "resting").is_empty());
        assert!(heartbeat(&mut engine, 35, 0, true, true, "resting").is_empty());
    }

    #[test]
    fn core_reminders_keep_readiness_and_enablement_gates_on_repeated_chances() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        assert!(heartbeat(&mut engine, 0, 0, true, true, "resting").is_empty());
        assert!(heartbeat(&mut engine, 1, 1, false, true, "resting").is_empty());
        one_chance(heartbeat(&mut engine, 2, 1, true, true, "resting"));
        assert!(heartbeat(&mut engine, 3, 1, true, false, "resting").is_empty());
        one_chance(heartbeat(&mut engine, 4, 1, true, true, "resting"));
        assert!(heartbeat(&mut engine, 5, 0, true, true, "resting").is_empty());
        assert!(heartbeat(&mut engine, 6, 1, true, true, "listening").is_empty());
        one_chance(heartbeat(&mut engine, 7, 1, true, true, "resting"));
    }

    #[test]
    fn core_reminders_coalesce_queue_changes_and_ignore_renewal_metadata() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        let mut due = report(1, true, true);
        one_chance(heartbeat_due(&mut engine, 0, due.clone(), "resting"));
        due.oldest.as_mut().unwrap().id = 9_007_199_254_740_992;
        one_chance(heartbeat_due(&mut engine, 1, due.clone(), "resting"));
        // Adjacent integer identities must not collapse through f64.
        due.oldest.as_mut().unwrap().id += 1;
        one_chance(heartbeat_due(&mut engine, 2, due.clone(), "resting"));
        due.oldest.as_mut().unwrap().delivery = 2;
        one_chance(heartbeat_due(&mut engine, 3, due.clone(), "resting"));
        due.store_id = "fedcba9876543210fedcba9876543210".into();
        one_chance(heartbeat_due(&mut engine, 4, due.clone(), "resting"));
        due.pending = 2;
        one_chance(heartbeat_due(&mut engine, 5, due.clone(), "resting"));
        // Several selected fields change in the same publication: one chance.
        due.pending = 3;
        due.store_id = "00112233445566778899aabbccddeeff".into();
        due.oldest.as_mut().unwrap().id = 189;
        due.oldest.as_mut().unwrap().delivery = 3;
        one_chance(heartbeat_due(&mut engine, 6, due.clone(), "resting"));
        due.pending = 1;
        one_chance(heartbeat_due(&mut engine, 7, due.clone(), "resting"));
        for second in 8..68 {
            due.revision += 1;
            let oldest = due.oldest.as_mut().unwrap();
            oldest.late = true;
            oldest.late_by_ms = Some(second * 1_000);
            // The helper also renews the stamp and sequence each time.
            assert!(heartbeat_due(&mut engine, second, due.clone(), "resting").is_empty());
        }
    }

    #[test]
    fn core_reminders_notice_a_brief_talk_between_schedule_heartbeats() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
        for (at_us, state) in [(100_000, "listening"), (200_000, "resting")] {
            assert!(
                engine
                    .observe(
                        "voice/state",
                        at_us,
                        &serde_json::to_vec(&serde_json::json!({"state":state})).unwrap(),
                        Some(3_000),
                    )
                    .is_empty()
            );
        }
        one_chance(heartbeat(&mut engine, 1, 1, true, true, "resting"));
        assert!(heartbeat(&mut engine, 2, 1, true, true, "resting").is_empty());
    }

    #[test]
    fn core_reminders_rearm_after_source_or_condition_expiry() {
        for tick in [false, true] {
            let mut engine =
                Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
            one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
            // Keep Schedule fresh while the resting observation expires.
            for second in 1..3 {
                assert!(
                    send_due(
                        &mut engine,
                        second * 1_000_000,
                        report(1, true, true),
                        3_000
                    )
                    .is_empty()
                );
            }
            if tick {
                assert!(engine.tick(3_000_000).is_empty());
                assert!(send_due(&mut engine, 3_000_000, report(1, true, true), 3_000).is_empty());
            }
            // With no tick, renewal itself must notice the old condition's
            // exact expiry before replacing it with a fresh resting value.
            one_chance(heartbeat(&mut engine, 3, 1, true, true, "resting"));
            assert!(heartbeat(&mut engine, 4, 1, true, true, "resting").is_empty());
            if tick {
                assert!(engine.tick(7_000_000).is_empty());
            }
            one_chance(heartbeat(&mut engine, 7, 1, true, true, "resting"));
            // A zero-lifetime publication cannot create a chance.
            assert!(send_due(&mut engine, 8_000_000, report(2, true, true), 0).is_empty());
            one_chance(heartbeat(&mut engine, 9, 2, true, true, "resting"));
            assert!(heartbeat(&mut engine, 10, 2, true, true, "resting").is_empty());
        }
    }

    #[test]
    fn core_reminders_keep_the_change_snapshot_across_unchanged_reload() {
        let skill = || load(&skills_root().join("reminders")).unwrap();
        let mut engine = Engine::new(vec![skill()], true);
        one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
        for second in 1..60 {
            assert!(engine.replace(vec![skill()]).is_empty());
            assert!(heartbeat(&mut engine, second, 1, true, true, "resting").is_empty());
        }
        let mut changed = skill();
        changed.triggers[0].changes.push("revision".into());
        assert!(engine.replace(vec![changed]).is_empty());
        one_chance(heartbeat(&mut engine, 60, 1, true, true, "resting"));
        assert!(heartbeat(&mut engine, 61, 1, true, true, "resting").is_empty());
    }

    #[test]
    fn invalid_selected_values_do_not_replace_or_rearm_a_reminder_snapshot() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
        let original = serde_json::to_value(report(1, true, true)).unwrap();
        let mut absent = original.clone();
        absent.as_object_mut().unwrap().remove("store_id");
        let mut object = original.clone();
        object["store_id"] = serde_json::json!({"id":"unavailable"});
        let mut array = original.clone();
        array["store_id"] = serde_json::json!(["unavailable"]);
        let mut oversized = original.clone();
        oversized["store_id"] = serde_json::json!("s".repeat(257));
        for (index, value) in [absent, object, array, oversized].into_iter().enumerate() {
            let at_us = (index as u64 + 1) * 200_000;
            assert!(
                engine
                    .observe(
                        ScheduleDue::TOPIC,
                        at_us,
                        &serde_json::to_vec(&value).unwrap(),
                        Some(3_000)
                    )
                    .is_empty()
            );
            assert!(
                send_due(&mut engine, at_us + 100_000, report(1, true, true), 3_000).is_empty()
            );
        }
        assert!(heartbeat(&mut engine, 1, 1, true, true, "resting").is_empty());
    }

    #[test]
    fn invalid_selected_trigger_values_do_not_rearm_a_reminder_snapshot() {
        for (label, replacement) in [
            ("missing", None),
            ("object", Some(serde_json::json!({"invalid": true}))),
            ("array", Some(serde_json::json!([1]))),
            ("oversized", Some(serde_json::json!("p".repeat(257)))),
        ] {
            let mut engine =
                Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
            one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
            let mut malformed = serde_json::to_value(report(1, true, true)).unwrap();
            if let Some(value) = replacement {
                malformed["pending"] = value;
            } else {
                malformed.as_object_mut().unwrap().remove("pending");
            }
            assert!(
                engine
                    .observe(
                        ScheduleDue::TOPIC,
                        100_000,
                        &serde_json::to_vec(&malformed).unwrap(),
                        Some(3_000),
                    )
                    .is_empty(),
                "{label} selected predicate produced a chance"
            );
            assert!(
                send_due(&mut engine, 200_000, report(1, true, true), 3_000).is_empty(),
                "{label} selected predicate rearmed unchanged valid pending work"
            );
        }
    }

    #[test]
    fn a_valid_empty_schedule_rearms_after_an_invalid_selected_trigger_value() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
        let mut malformed = serde_json::to_value(report(1, true, true)).unwrap();
        malformed.as_object_mut().unwrap().remove("pending");
        assert!(
            engine
                .observe(
                    ScheduleDue::TOPIC,
                    100_000,
                    &serde_json::to_vec(&malformed).unwrap(),
                    Some(3_000),
                )
                .is_empty()
        );
        let empty = report(0, true, true);
        assert!(empty.oldest.is_none());
        // A real zero is a false trigger, even though no oldest paths exist.
        assert!(send_due(&mut engine, 200_000, empty, 3_000).is_empty());
        one_chance(send_due(&mut engine, 300_000, report(1, true, true), 3_000));
        assert!(send_due(&mut engine, 400_000, report(1, true, true), 3_000).is_empty());
    }

    #[test]
    fn a_talk_rearms_even_while_a_selected_trigger_value_is_invalid() {
        let mut engine = Engine::new(vec![load(&skills_root().join("reminders")).unwrap()], true);
        one_chance(heartbeat(&mut engine, 0, 1, true, true, "resting"));
        let mut malformed = serde_json::to_value(report(1, true, true)).unwrap();
        malformed["pending"] = serde_json::json!({"invalid": true});
        assert!(
            engine
                .observe(
                    ScheduleDue::TOPIC,
                    100_000,
                    &serde_json::to_vec(&malformed).unwrap(),
                    Some(3_000),
                )
                .is_empty()
        );
        for (at_us, state) in [(200_000, "listening"), (300_000, "resting")] {
            assert!(
                engine
                    .observe(
                        "voice/state",
                        at_us,
                        &serde_json::to_vec(&serde_json::json!({"state": state})).unwrap(),
                        Some(3_000),
                    )
                    .is_empty()
            );
        }
        // The invalid trigger cannot erase the independently observed talk.
        assert!(
            engine
                .observe(
                    ScheduleDue::TOPIC,
                    400_000,
                    &serde_json::to_vec(&malformed).unwrap(),
                    Some(3_000),
                )
                .is_empty()
        );
        one_chance(send_due(&mut engine, 500_000, report(1, true, true), 3_000));
        assert!(send_due(&mut engine, 600_000, report(1, true, true), 3_000).is_empty());
    }

    #[test]
    fn invalid_selected_choice_values_do_not_rearm_a_changes_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = skill_with(
            dir.path(),
            "changing-choice",
            r#"
[trigger]
topic = "air/indoor"
field = "reading"
above = 0.5
when = "changes"
changes = ["reading", "choice"]
[choice]
name = "choice"
about = "The observed choice."
one_of = ["left", "right"]
field = "choice"
[ask]
policy = "moment"
[[do]]
light = { colour = "warm" }
"#,
        );
        let observe = |engine: &mut Engine, at_us: u64, value: &serde_json::Value| {
            engine.observe(
                "air/indoor",
                at_us,
                &serde_json::to_vec(value).unwrap(),
                Some(3_000),
            )
        };
        for (label, replacement) in [
            ("missing", None),
            ("object", Some(serde_json::json!({"invalid": true}))),
            ("array", Some(serde_json::json!(["left"]))),
            ("oversized", Some(serde_json::json!("l".repeat(257)))),
        ] {
            let mut engine = Engine::new(vec![load(&path).unwrap()], true);
            let valid = serde_json::json!({"reading": 1, "choice": "left"});
            assert_eq!(observe(&mut engine, 0, &valid).len(), 1);
            let mut malformed = valid.clone();
            if let Some(value) = replacement {
                malformed["choice"] = value;
            } else {
                malformed.as_object_mut().unwrap().remove("choice");
            }
            assert!(observe(&mut engine, 100_000, &malformed).is_empty());
            assert!(
                observe(&mut engine, 200_000, &valid).is_empty(),
                "{label} selected choice rearmed an unchanged valid snapshot"
            );
            // A valid false predicate still rearms, even without a choice.
            assert!(observe(&mut engine, 300_000, &serde_json::json!({"reading": 0})).is_empty());
            assert_eq!(observe(&mut engine, 400_000, &valid).len(), 1);
            assert!(observe(&mut engine, 500_000, &valid).is_empty());
            // A valid scalar outside the allowed choices really ends eligibility.
            assert!(
                observe(
                    &mut engine,
                    600_000,
                    &serde_json::json!({"reading": 1, "choice": "elsewhere"}),
                )
                .is_empty()
            );
            assert_eq!(observe(&mut engine, 700_000, &valid).len(), 1);
        }
    }

    fn changes_with_while_path(
        dir: &Path,
        selected: &str,
        condition_topic: &str,
        condition_field: &str,
        mode: &str,
    ) -> Result<lamp_skills::Skill, String> {
        let selection = if mode == "changes" {
            format!("changes = [\"{selected}\"]\n")
        } else {
            String::new()
        };
        let path = skill_with(
            dir,
            "changes-while-path",
            &format!(
                r#"
[trigger]
topic = "air/indoor"
field = "reading"
above = 0.5
when = "{mode}"
{selection}
[[while]]
topic = "{condition_topic}"
field = "{condition_field}"
above = 0.5
for = "1s"
[ask]
policy = "moment"
[[do]]
light = {{ colour = "warm" }}
"#,
            ),
        );
        load(&path)
    }

    #[test]
    fn a_changes_trigger_refuses_selected_while_path_overlap() {
        let dir = tempfile::tempdir().unwrap();
        for (selected, condition) in [
            ("count", "count"),
            ("counts", "counts.pending"),
            ("counts.pending", "counts"),
        ] {
            let result =
                changes_with_while_path(dir.path(), selected, "air/indoor", condition, "changes");
            let error = result.expect_err("a selected/while path overlap must not load");
            assert!(error.contains("overlaps a while field"), "{error}");
        }
    }

    #[test]
    fn a_changes_trigger_keeps_independent_while_paths() {
        let dir = tempfile::tempdir().unwrap();
        for (selected, topic, condition) in [
            ("count", "air/state", "count"),
            ("counts.pending", "air/indoor", "counts.ready"),
            ("count", "air/indoor", "counter"),
            ("counter", "air/indoor", "count"),
        ] {
            changes_with_while_path(dir.path(), selected, topic, condition, "changes").unwrap();
        }
        // This restriction belongs only to the new Changes mode.
        for mode in ["present", "appears"] {
            changes_with_while_path(dir.path(), "count", "air/indoor", "count", mode).unwrap();
        }
        // The product's ready/enabled guards share its trigger topic but
        // are independent of the selected pending/identity fields.
        load(&skills_root().join("reminders")).unwrap();
    }

    #[test]
    fn a_changes_trigger_keeps_face_count_as_a_fresh_eligibility_guard() {
        let dir = tempfile::tempdir().unwrap();
        let path = skill_with(
            dir.path(),
            "changes-face-count",
            r#"
[trigger]
topic = "humans/faces/tracked"
field = "reading"
above = 0
when = "changes"
changes = ["reading"]
[[while]]
topic = "humans/faces/tracked"
faces_at_most = 1
[ask]
policy = "moment"
[[do]]
light = { colour = "warm" }
"#,
        );
        // Faces accepts additive scalar fields. The same-topic face guard
        // has no selected scalar path to overlap with this tuple.
        let mut one: serde_json::Value = serde_json::from_str(FACE).unwrap();
        one["reading"] = serde_json::json!(1);
        let mut two = one.clone();
        let mut second = one["faces"][0].clone();
        second["id"] = serde_json::json!("b");
        two["faces"].as_array_mut().unwrap().push(second);
        let mut invalid = one.clone();
        invalid["faces"][0]["confidence"] = serde_json::json!(2);
        let mut engine = Engine::new(vec![load(&path).unwrap()], true);
        let observe = |engine: &mut Engine, at, value: &serde_json::Value, expires| {
            engine.observe(
                lamp_msgs::Faces::TOPIC,
                at,
                &serde_json::to_vec(value).unwrap(),
                Some(expires),
            )
        };
        let first = observe(&mut engine, 0, &one, 100);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].calls[0].named().0, "light");
        assert!(observe(&mut engine, 1_000, &one, 100).is_empty());
        assert!(observe(&mut engine, 2_000, &two, 100).is_empty());
        assert_eq!(observe(&mut engine, 3_000, &one, 100).len(), 1);
        assert!(observe(&mut engine, 4_000, &one, 100).is_empty());
        assert!(observe(&mut engine, 5_000, &invalid, 100).is_empty());
        assert_eq!(observe(&mut engine, 6_000, &one, 100).len(), 1);
        assert!(observe(&mut engine, 7_000, &one, 100).is_empty());
        // An already-expired publication never grants a chance. Expiring
        // cached data also cannot emit an action on a timer alone.
        assert!(observe(&mut engine, 8_000, &one, 0).is_empty());
        assert!(engine.tick(9_000).is_empty());
        assert_eq!(observe(&mut engine, 10_000, &one, 1).len(), 1);
        assert!(engine.tick(11_000).is_empty());
        assert_eq!(observe(&mut engine, 12_000, &one, 100).len(), 1);
        assert!(observe(&mut engine, 13_000, &one, 100).is_empty());
    }

    #[test]
    fn existing_trigger_modes_keep_their_heartbeat_behavior() {
        for (mode, expected) in [
            (lamp_skills::When::Appears, 1),
            (lamp_skills::When::Present, 3),
        ] {
            let mut skill = load(&skills_root().join("reminders")).unwrap();
            skill.triggers[0].when = mode;
            skill.triggers[0].changes.clear();
            let mut engine = Engine::new(vec![skill], true);
            let mut chances = Vec::new();
            for second in 0..3 {
                chances.extend(heartbeat(&mut engine, second, 1, true, true, "resting"));
            }
            assert_eq!(chances.len(), expected, "{mode:?}");
        }
    }

    #[test]
    fn a_changes_trigger_reads_a_bounded_tuple_on_another_topic() {
        let dir = tempfile::tempdir().unwrap();
        let path = skill_with(
            dir.path(),
            "changing",
            r#"
[trigger]
topic = "air/indoor"
field = "reading"
above = 0.5
when = "changes"
changes = ["source", "reading"]
[[while]]
topic = "voice/state"
field = "state"
equals = "resting"
[ask]
policy = "moment"
[[do]]
light = { colour = "warm" }
"#,
        );
        let mut engine = Engine::new(vec![load(&path).unwrap()], true);
        assert!(
            engine
                .observe("voice/state", 0, br#"{"state":"resting"}"#, Some(1_000))
                .is_empty()
        );
        let observed = |engine: &mut Engine, at_us: u64, reading: u64, source: &str| {
            engine.observe(
                "air/indoor",
                at_us,
                &serde_json::to_vec(&serde_json::json!({"reading":reading,"source":source}))
                    .unwrap(),
                Some(1_000),
            )
        };
        let source = "s".repeat(256);
        let first = observed(&mut engine, 1, 1, &source);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].calls[0].named().0, "light");
        assert!(observed(&mut engine, 2, 1, &source).is_empty());
        assert!(observed(&mut engine, 3, 1, &"s".repeat(257)).is_empty());
        assert!(observed(&mut engine, 4, 1, &source).is_empty());
        assert_eq!(observed(&mut engine, 5, 2, &source).len(), 1);
        assert_eq!(observed(&mut engine, 6, 2, "other").len(), 1);
        assert!(observed(&mut engine, 7, 0, "other").is_empty());
        assert_eq!(observed(&mut engine, 8, 2, "other").len(), 1);
    }

    #[test]
    fn a_schedule_ask_only_moves_when_voice_begins_it() {
        // The executable fixture triggers on faces so it can isolate the
        // runner's source-say handshake from Schedule and delivery policy.
        let skill = FROM_SCHEDULE.replace(
            "light = { colour = \"warm\" }",
            "body = { look_at = \"face\" }\nlight = { colour = \"warm\" }",
        );
        let expired = the_program_with(&skill, true, &[r#"{"outcome":"expired"}"#], 3, 1, 4);
        assert_eq!(expired.events.len(), 4);
        assert_eq!(expired.events[3].why, "say: expired");
        assert_eq!((expired.looked, expired.lights.len()), (None, 0));
        let ask: serde_json::Value =
            serde_json::from_str(expired.asked.as_deref().unwrap()).unwrap();
        assert_eq!(ask["from"], "schedule");
        assert_eq!(ask["priority"], 8);
        assert!(ask.get("note").is_none());

        let begun = the_program_with(
            &skill,
            true,
            &[r#"{"event":"begun","at_us":5}"#, r#"{"outcome":"spoken"}"#],
            3,
            1,
            4,
        );
        assert_eq!(begun.events.len(), 4);
        assert_eq!(
            begun.looked.as_deref(),
            Some(r#"{"face":{"size":0.25,"turned":0.0,"x":0.0,"y":-0.25}}"#)
        );
        assert_eq!(begun.lights.len(), 2, "one light change and its return");
        assert!(begun.events[3].why.contains("say: spoken"));
    }

    #[test]
    fn repeated_schedule_chances_keep_one_waiting_runner_and_no_look() {
        // A held-only Schedule can leave a wildcard ask waiting until Voice
        // expires it. Repeated trigger chances while that run waits must not
        // queue more executions or move the body without a begun response.
        let skill = FROM_SCHEDULE
            .replace("when = \"appears\"", "when = \"present\"")
            .replace(
                "light = { colour = \"warm\" }",
                "body = { look_at = \"face\" }\nlight = { colour = \"warm\" }",
            );
        // Voice cannot answer until the fixture has observed both busy
        // refusals. Scheduling delays cannot turn the last chance into a
        // second execution. Voice's own test separately pins the 20 s cap.
        let seen = the_program_timed(
            &skill,
            true,
            &[r#"{"outcome":"expired"}"#],
            3,
            3,
            12,
            (Ring::Off, After::VoiceAfterBusyRefusals(2)),
            false,
        );
        assert_eq!(seen.events.len(), 12, "{:?}", seen.events);
        assert_eq!(
            seen.events
                .iter()
                .filter(|event| event.why == "say: expired")
                .count(),
            1,
            "{:?}",
            seen.events
        );
        assert_eq!(
            seen.events
                .iter()
                .filter(|event| event.why == "not made: its last run is still under way")
                .count(),
            2,
            "{:?}",
            seen.events
        );
        assert!(seen.asked.is_some());
        let expired = seen
            .events
            .iter()
            .position(|event| event.why == "say: expired")
            .unwrap();
        assert!(
            seen.events
                .iter()
                .enumerate()
                .filter(|(_, event)| event.why == "not made: its last run is still under way")
                .all(|(index, _)| index < expired),
            "expiry preceded a busy refusal: {:?}",
            seen.events
        );
        assert_eq!((seen.looked, seen.lights.len()), (None, 0));
    }
}

/// The `when` lines (#6218, `LAMP_USE_SKILL_SUMMARY`): off, the tools file
/// is as before, with no `when`; on, it maps exactly the tools that have
/// one, a skill's, the wellbeing skills' `[stop]` function's and
/// `stay_plugged_in`'s.
#[test]
fn the_when_lines_come_only_with_the_summary_switch() {
    use lamp_skills::{WHEN_MOST_BYTES, tools_file_summary, tools_file_with, unplug};
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    // A comfort break ships off and `load_all` leaves it out; the water
    // skill is on, so its `[stop]` function is told.
    for name in ["dance", "faq", "pose", "prepare-unplug", "sip-of-water"] {
        copy(&skills_root().join(name), &skills.join(name));
    }
    skill_with(
        &skills,
        "a-wave",
        "tool = \"wave\"\n[permissions]\nbody = true\nspeak = true\n[[do]]\nsay = \"Say you will.\"\n",
    );
    let (loaded, errors) = load_all(&skills);
    assert!(errors.is_empty(), "{errors:?}");
    let off = tools_file_summary(&loaded, false, false, false);
    assert_eq!(off, tools_file_with(&loaded, false, false));
    assert!(off.get("when").is_none(), "{off}");
    let on = tools_file_summary(&loaded, false, false, true);
    let mut without = on.clone();
    without.as_object_mut().unwrap().remove("when");
    assert_eq!(without, off, "on adds the when lines only");
    let when = on["when"].as_object().unwrap();
    let names: Vec<&str> = when.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "dance",
            "lamp_help",
            "prepare_to_unplug",
            "set_pose",
            unplug::STAY_TOOL,
            "wellbeing_nudges"
        ],
        "every tool with a when, and not wave"
    );
    assert_eq!(when[unplug::STAY_TOOL], unplug::STAY_WHEN);
    for (tool, line) in when {
        let line = line.as_str().unwrap();
        assert!(
            !line.is_empty() && line.len() <= WHEN_MOST_BYTES,
            "{tool}: {line}"
        );
    }
    // A skill with no when loads as before, and adds no when.
    let wave = loaded.iter().find(|skill| skill.name == "a-wave").unwrap();
    assert_eq!(wave.when, None);
    let alone = tools_file_summary(std::slice::from_ref(wave), false, false, true);
    assert!(alone.get("when").is_none(), "{alone}");
}

/// Every product skill's `when` and every `[stop]` `when` is at most
/// [`lamp_skills::WHEN_MOST_BYTES`], and the wellbeing skills say the same.
#[test]
fn every_when_in_the_repo_is_within_its_bound() {
    // Every skill, a disabled one too (a comfort break ships off).
    let loaded: Vec<lamp_skills::Skill> = lamp_skills::load_each(&skills_root())
        .into_iter()
        .map(|(folder, skill)| skill.unwrap_or_else(|why| panic!("{}: {why}", folder.display())))
        .collect();
    let mut stops = std::collections::BTreeSet::new();
    for skill in &loaded {
        let stop = skill.stop.as_ref().and_then(|stop| stop.when.as_deref());
        for line in skill.when.iter().map(String::as_str).chain(stop) {
            assert!(
                line.len() <= lamp_skills::WHEN_MOST_BYTES,
                "{}: {line}",
                skill.name
            );
        }
        if let Some(stop) = &skill.stop
            && stop.tool == "wellbeing_nudges"
        {
            stops.insert(stop.when.clone());
        }
    }
    // Each of the ten wellbeing skills loaded (Posture since #8377, Stretch
    // break in the shared stop since the owner's 27 Nov minute apart), and
    // all say one when.
    assert_eq!(
        loaded
            .iter()
            .filter(|skill| skill
                .stop
                .as_ref()
                .is_some_and(|stop| stop.tool == "wellbeing_nudges"))
            .count(),
        10
    );
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert!(stops.iter().all(Option::is_some));
}

/// A `when` over [`lamp_skills::WHEN_MOST_BYTES`] is left out at load, in
/// `SKILL.md` or in `[stop]`, and the skill loads as without one (Twelve's
/// P3 on #6521: never a refusal, so the switch off changes nothing); one
/// at the bound is kept.
#[test]
fn a_when_over_its_bound_is_left_out() {
    let most = lamp_skills::WHEN_MOST_BYTES;
    let dir = tempfile::tempdir().unwrap();
    let skill = skill_with(
        dir.path(),
        "a-wave",
        "tool = \"wave\"\n[permissions]\nbody = true\nspeak = true\n[[do]]\nsay = \"Say you will.\"\n",
    );
    let front = |when: &str| {
        fs::write(
            skill.join("SKILL.md"),
            format!("---\nname: a-wave\ndescription: A test.\nwhen: {when}\n---\n"),
        )
        .unwrap();
        load(&skill)
    };
    assert_eq!(
        front(&"w".repeat(most)).unwrap().when,
        Some("w".repeat(most))
    );
    assert_eq!(front(&"w".repeat(most + 1)).unwrap().when, None);

    let folder = dir.path().join("comfort-break");
    copy(&skills_root().join("comfort-break"), &folder);
    let toml = fs::read_to_string(folder.join("skill.toml")).unwrap();
    let from = toml
        .lines()
        .find(|line| line.starts_with("when = \"When asked to snooze"))
        .unwrap()
        .to_owned();
    fs::write(
        folder.join("skill.toml"),
        toml.replace(&from, &format!("when = \"{}\"", "w".repeat(most + 1))),
    )
    .unwrap();
    let stop = load(&folder).unwrap().stop.unwrap();
    assert_eq!(stop.tool, "wellbeing_nudges");
    assert_eq!(stop.when, None);
}

/// Music sway's trigger is `lively` (#6893): at level 1 its recorded cases
/// pass as written; at level 5 its cooldown is 6 minutes and it keeps no
/// rearm, so a second piece 7 minutes on sways again and 20 minutes of one
/// playlist sway at 0:20, 6:20, 12:20 and 18:20. Those level-5 cases fail at
/// level 1, which keeps the 30 minutes and the rearm.
#[test]
fn music_sway_follows_the_energy_level_and_level_one_is_as_written() {
    use base64::Engine as _;
    let skill = skills_root().join("music-sway");
    let written = run_tests_at(&skill, 1).unwrap();
    assert_eq!(written, run_tests(&skill).unwrap());
    assert!(written.0 >= 14, "{written:?}");
    let dir = tempfile::tempdir().unwrap();
    let lively = dir.path().join("music-sway");
    copy(&skill, &lively);
    let second = lively.join("tests/a-second-piece-within-half-an-hour-gets-nothing/expect.toml");
    let expect = fs::read_to_string(&second).unwrap();
    fs::write(
        &second,
        format!("{expect}\n[[expect]]\nat = \"440s\"\nwithin = \"1s\"\ncall = \"body.move\"\nargs = {{ move = \"sway\" }}\n"),
    )
    .unwrap();
    // One playlist, 20 minutes at 0.85, the voice resting.
    let case = lively.join("tests/twenty-minutes-of-one-playlist");
    fs::create_dir_all(&case).unwrap();
    let from = skill.join("tests/a-second-piece-within-half-an-hour-gets-nothing");
    fs::copy(
        from.join("voice_state.jsonl"),
        case.join("voice_state.jsonl"),
    )
    .unwrap();
    let recorded = fs::read_to_string(from.join("ears_classes.jsonl")).unwrap();
    let mut lines = vec![recorded.lines().next().unwrap().to_owned()];
    for seq in 1..=2_400u64 {
        let at_us = (seq - 1) * 500_000 + 1;
        let payload = serde_json::json!({
            "status": "scored",
            "model_id": "yamnet-qai-v0.59.0",
            "window": {"start_us": at_us.saturating_sub(966_000), "end_us": at_us, "completed_us": at_us + 3_000, "capture_epoch": 1},
            "scores": {"speech": 0.1, "music": 0.85, "laughter": 0.0},
            "own_voice": "unknown",
        });
        lines.push(
            serde_json::json!({
                "header": {"topic": "ears/classes", "kind": "latest", "enc": "json", "type": "lamp_msgs/SoundClasses", "source": "ears", "boot": "5e1f0a7c3b9d2e41", "seq": seq, "at_us": at_us, "at_unix_ms": 1_792_400_000_000u64 + at_us / 1_000, "expires_ms": 1500},
                "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload.to_string()),
            })
            .to_string(),
        );
    }
    fs::write(case.join("ears_classes.jsonl"), lines.join("\n") + "\n").unwrap();
    let sways: String = ["20s", "380s", "740s", "1100s"]
        .iter()
        .map(|at| format!("[[expect]]\nat = \"{at}\"\nwithin = \"1s\"\ncall = \"body.move\"\nargs = {{ move = \"sway\" }}\n\n"))
        .collect();
    fs::write(
        case.join("expect.toml"),
        format!("clock = \"10:00\"\n\n{sways}"),
    )
    .unwrap();
    assert_eq!(
        run_tests_at(&lively, 5).unwrap(),
        (written.0 + 1, written.1)
    );
    let why = run_tests_at(&lively, 1).unwrap_err();
    assert!(why.contains("a-second-piece-within-half-an-hour"), "{why}");
    fs::remove_file(second).unwrap();
    fs::remove_dir_all(lively.join("tests/a-second-piece-within-half-an-hour-gets-nothing"))
        .unwrap();
    let why = run_tests_at(&lively, 1).unwrap_err();
    assert!(
        why.contains("twenty-minutes-of-one-playlist") && why.contains("made 1 calls, 4 expected"),
        "{why}"
    );
}

/// The Reviewer-lead's HOLD on #8377 (06c1, 27 Nov 15:49: a posture line
/// let go unsaid, `no_audio_answer`): Posture's line never heard gives its
/// cooldown back and keeps its chance, so it comes at the next
/// `humans/posture` (every 30 s) while the window stays bad, not only once
/// it has come good. Heard, the next waits its 15 minutes, held to the
/// wellbeing lines' hour, its own included (#9053, Seventh's P2 on #9062):
/// none in these 20 minutes.
#[test]
fn an_unsaid_posture_line_comes_again_at_the_next_reading_while_still_bad() {
    for unheard in [true, false] {
        let skill = lamp_skills::load(&skills_root().join("posture")).unwrap();
        let mut engine = Engine::new(vec![skill], true);
        // 10:00 local at 0 s.
        engine.clock(0, 0, 36_000_000);
        let mut runs: Vec<u64> = Vec::new();
        for second in 0..=20 * 60u64 {
            let now = second * 1_000_000;
            engine.observe("voice/state", now, br#"{"state":"resting"}"#, None);
            if second == 0 || second % 30 != 0 {
                continue;
            }
            for run in engine.observe(
                "humans/posture",
                now,
                br#"{"window_s":60,"bad_share":1.0,"region":"neck"}"#,
                None,
            ) {
                if run
                    .calls
                    .iter()
                    .any(|call| matches!(call, Call::Say(_) | Call::Words(_)))
                {
                    runs.push(second);
                    if unheard && runs.len() == 1 {
                        assert_eq!(engine.unsaid(&run.skill, now), None);
                    }
                }
            }
        }
        if unheard {
            assert_eq!(runs, [30, 60], "let go at 30 s, said at 60 s");
        } else {
            assert_eq!(runs, [30], "heard, it waits the hour");
        }
    }
}

/// `LAMP_REMINDER_WAITS_FOR_POLICY` (the first builder, 1 Dec 2026): a
/// reminder the person set (`[ask] policy = "reminder"`) that the Policy
/// answers `wait` (someone talking) is kept and asked again 2 s on the
/// program's clock later, and said on the Policy's `say_now` then. Without
/// the switch a `wait` leaves it undone, and it is not asked again.
#[test]
fn with_the_switch_a_reminder_the_policy_holds_is_asked_again_and_said_on_its_say_now() {
    for on in [true, false] {
        // Short: a socket's whole path has to fit in 103 bytes.
        let dir = tempfile::Builder::new()
            .prefix("rw")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
        let clock = Clock::at(root);
        let (questions, put) = mpsc::channel::<serde_json::Value>();
        let policy = bus.clone();
        let mut asks = policy.subscribe("skills/ask", "policy").unwrap();
        // The Policy stood in for: `wait` to the first ask, `say_now` to any
        // after it.
        std::thread::spawn(move || {
            let mut decisions = policy
                .publisher_declared(
                    "policy/decisions",
                    &lamp_msgs::Decision::declaration(),
                    "policy",
                )
                .unwrap();
            // Counted by the asks answered, not by the waits for one.
            let mut answered = 0;
            loop {
                let Ok(Some(message)) = asks.recv(Duration::from_millis(100)) else {
                    continue;
                };
                let ask: serde_json::Value = serde_json::from_slice(&message.payload).unwrap();
                let _ = questions.send(ask.clone());
                let choice = if answered == 0 { "wait" } else { "say_now" };
                answered += 1;
                let decision = serde_json::json!({"about": "moment", "choice": choice,
                    "probability": 0.9, "answers": {}, "by": "rule", "took_ms": 3,
                    "shadow": false, "ask": ask["ask"]});
                if decisions.publish_json(1, &decision).is_err() {
                    break;
                }
            }
        });
        let reminder =
            hello_after_a_second().replace("policy = \"hello\"", "policy = \"reminder\"");
        let envs: &[(&str, &str)] = if on {
            &[("LAMP_REMINDER_WAITS_FOR_POLICY", "on")]
        } else {
            &[]
        };
        let (_running, bus, said) = asking_with_env(root, &clock, &reminder, "policy", envs);
        let mut eyes = bus
            .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        a_face_appears(&mut eyes, &clock, false);
        let held = next_answer(&mut events, deadline);
        assert_eq!(held.allowed, Some(false), "{on}: {held:?}");
        assert_eq!(held.why.contains("asked again"), on, "{on}: {held:?}");
        // The program's clock past the 2 s, the face kept in view all the
        // while, a fresh look every 300 ms: a gap of a second or more would
        // be a new appearance, and its trigger would ask anew, switch or not
        // (the ARM64 run of 3b143798db, Reviewer-three).
        for _ in 0..7 {
            clock.skip(Duration::from_millis(300));
            eyes.publish_json(1, &serde_json::from_str::<serde_json::Value>(FACE).unwrap())
                .unwrap();
        }
        if on {
            let granted = next_answer(&mut events, deadline);
            assert_eq!(granted.allowed, Some(true), "{granted:?}");
            said.recv_timeout(Duration::from_secs(5))
                .expect("the reminder said on the Policy's say_now");
        } else {
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(
                said.try_iter().count(),
                0,
                "nothing said without the switch"
            );
        }
        let put: Vec<serde_json::Value> = put.try_iter().collect();
        assert!(put.iter().all(|ask| ask["act"] == "reminder"), "{put:?}");
        assert_eq!(put.len(), if on { 2 } else { 1 }, "{on}: {put:?}");
    }
}

/// Real skills process and bus; Policy replies and the voice socket are scripted.
/// Advancing three quiet seconds here does not test Policy's quiet detector.
mod reminder_retry_during_turn {
    use super::*;
    use lamp_msgs::{ClockStamp, ScheduleDue, ScheduleNotice};

    struct Fixture {
        _running: Running,
        _dir: tempfile::TempDir,
        clock: Clock,
        schedule: lamp_bus::Publisher,
        voice: lamp_bus::Publisher,
        decisions: lamp_bus::Publisher,
        asks: lamp_bus::Subscriber,
        events: lamp_bus::Subscriber,
        say: UnixListener,
        sequence: u64,
    }

    impl Fixture {
        fn new(on: bool) -> Self {
            let dir = tempfile::Builder::new()
                .prefix("rwt")
                .tempdir_in("/tmp")
                .unwrap();
            let root = dir.path();
            fs::create_dir(root.join("skills")).unwrap();
            let bus = Bus::new(root.join("bus")).unwrap();
            let asks = bus.subscribe("skills/ask", "policy").unwrap();
            let events = bus.subscribe(SkillEvent::TOPIC, "test").unwrap();
            let decisions = bus
                .publisher_declared(
                    "policy/decisions",
                    &lamp_msgs::Decision::declaration(),
                    "policy",
                )
                .unwrap();
            let schedule = bus
                .publisher_declared(ScheduleDue::TOPIC, &ScheduleDue::declaration(), "schedule")
                .unwrap();
            let voice = bus
                .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
                .unwrap();
            let say = UnixListener::bind(root.join("say.sock")).unwrap();
            say.set_nonblocking(true).unwrap();
            let clock = Clock::at(root);
            let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
            command
                .args([
                    "--dir".as_ref(),
                    root.join("skills").as_os_str(),
                    "--bus-root".as_ref(),
                    root.join("bus").as_os_str(),
                    "--say-socket".as_ref(),
                    root.join("say.sock").as_os_str(),
                ])
                .args(clock.args())
                .env("LAMP_SKILLS_ANY_ASKER", "on")
                .env("LAMP_SKILLS_ASK", "policy")
                .env(
                    "LAMP_REMINDER_WAITS_FOR_POLICY",
                    if on { "on" } else { "off" },
                );
            let running = Running(command.spawn().unwrap());
            clock.started();
            let text = fs::read_to_string(skills_root().join("reminders/skill.toml"))
                .unwrap()
                .replace("body = { look_at = \"face\" }\n", "");
            skill_with(&root.join("skills"), "reminders", &text);
            clock.skip(RELOAD);
            let until = Instant::now() + Duration::from_secs(10);
            while bus.subscribers("voice/state").unwrap().is_empty() {
                assert!(Instant::now() < until, "voice while was not loaded");
                std::thread::sleep(Duration::from_millis(20));
            }
            Self {
                _running: running,
                _dir: dir,
                clock,
                schedule,
                voice,
                decisions,
                asks,
                events,
                say,
                sequence: 0,
            }
        }
        fn due(&mut self, pending: u32, enabled: bool) {
            self.sequence += 1;
            let due = ScheduleDue {
                stamp: ClockStamp {
                    clock_id: "schedule".into(),
                    at_us: self.sequence,
                    sequence: self.sequence,
                },
                store_id: "0123456789abcdef0123456789abcdef".into(),
                revision: 3,
                enabled,
                ready: true,
                pending,
                waiting_for_clock: 0,
                oldest: (pending > 0 && enabled).then_some(ScheduleNotice {
                    id: 188,
                    delivery: 1,
                    due_unix_ms: 1_792_130_400_000,
                    late_by_ms: None,
                    late: false,
                }),
            };
            due.check().unwrap();
            self.schedule.publish_json(1, &due).unwrap();
        }
        fn voice(&mut self, state: &str) {
            self.voice
                .publish_json(1, &serde_json::json!({"state":state}))
                .unwrap();
        }
        fn next_ask(&mut self) -> serde_json::Value {
            let message = self
                .asks
                .recv(Duration::from_secs(5))
                .unwrap()
                .expect("held reminder must retry despite the voice while");
            let ask: serde_json::Value = message.json().unwrap();
            assert_eq!(ask["act"], "reminder");
            ask
        }
        fn answer(&mut self, ask: &serde_json::Value, choice: &str) -> SkillEvent {
            self.decisions.publish_json(1, &serde_json::json!({"about":"moment","choice":choice,"probability":0.9,"answers":{},"by":"rule","took_ms":3,"shadow":false,"ask":ask["ask"]})).unwrap();
            next_answer(&mut self.events, Instant::now() + Duration::from_secs(5))
        }
        fn advance(&mut self, state: &str, steps: usize) {
            for _ in 0..steps {
                self.voice(state);
                self.due(1, true);
                self.clock.skip(Duration::from_millis(300));
            }
        }
        fn no_say(&self) {
            assert!(
                matches!(self.say.accept(), Err(e) if e.kind() == io::ErrorKind::WouldBlock),
                "no say is allowed before a usable grant"
            );
        }
        fn first_wait(&mut self) -> serde_json::Value {
            self.voice("resting");
            self.due(0, true);
            self.clock.skip(Duration::ZERO);
            self.due(1, true);
            let ask = self.next_ask();
            self.voice("listening");
            self.clock.skip(Duration::ZERO);
            assert_eq!(self.answer(&ask, "wait").allowed, Some(false));
            ask
        }
    }

    #[test]
    fn a_held_reminder_retries_through_ten_seconds_of_talk_and_waits_for_a_quiet_grant() {
        for on in [true, false] {
            let mut f = Fixture::new(on);
            let first = f.first_wait();
            // Feed actual emitted ask IDs to the production hold reducer at
            // controlled logical times. This is not Watch or coordinator I/O.
            let mut holds = lamp_voice::reminder_waits::Holds::default();
            if on {
                holds.asked(
                    first["ask"].as_u64().unwrap(),
                    first["act"].as_str().unwrap(),
                );
                holds.decided(first["ask"].as_u64(), "wait", 0);
            }
            // Five retry periods, 10.5 controlled seconds. Fresh due heartbeats retain
            // the same pending/oldest tuple; voice stays non-resting.
            for index in 0..5 {
                f.advance(
                    if index < 2 {
                        "listening"
                    } else if index < 4 {
                        "thinking"
                    } else {
                        "speaking"
                    },
                    7,
                );
                let at_us = (index + 1) * 2_100_000;
                if on {
                    assert!(holds.holds(at_us), "hold lapsed before its renewal");
                    let ask = f.next_ask();
                    holds.asked(ask["ask"].as_u64().unwrap(), ask["act"].as_str().unwrap());
                    holds.decided(ask["ask"].as_u64(), "wait", at_us);
                    assert_eq!(holds.held_since(at_us), Some(0));
                    // Only the first wait publishes Answered. Later holds are
                    // intentionally quiet; synchronize their receipt instead.
                    f.decisions.publish_json(1, &serde_json::json!({"about":"moment","choice":"wait","probability":0.9,"answers":{},"by":"rule","took_ms":3,"shadow":false,"ask":ask["ask"]})).unwrap();
                    f.clock.skip(Duration::ZERO);
                } else {
                    assert!(!holds.holds(at_us));
                    assert!(
                        f.asks.recv(ONE_PASS).unwrap().is_none(),
                        "off must not retry"
                    );
                }
                f.no_say();
            }
            if on {
                assert_eq!(holds.held_since(10_500_000), Some(0));
                // Resting rearms the shipped schedule trigger and replaces the
                // old held ask. Hold this fresh ask, then the retry at 2.1 s.
                // The first retry after three quiet seconds is at 4.2 s here;
                // this scripted Policy does not measure its real quiet detector.
                f.voice("resting");
                f.due(1, true);
                f.clock.skip(Duration::ZERO);
                let ask = f.next_ask();
                f.no_say();
                assert_eq!(f.answer(&ask, "wait").allowed, Some(false));
                f.advance("resting", 7);
                let ask = f.next_ask();
                f.no_say();
                f.decisions.publish_json(1, &serde_json::json!({"about":"moment","choice":"wait","probability":0.9,"answers":{},"by":"rule","took_ms":3,"shadow":false,"ask":ask["ask"]})).unwrap();
                f.clock.skip(Duration::ZERO);
                f.advance("resting", 7);
                let ask = f.next_ask();
                f.no_say();
                assert_eq!(f.answer(&ask, "say_now").allowed, Some(true));
                let until = Instant::now() + Duration::from_secs(5);
                let (stream, _) = loop {
                    match f.say.accept() {
                        Ok(pair) => break pair,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < until, "granted reminder was not said");
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(e) => panic!("{e}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert!(!line.is_empty());
                (&stream).write_all(b"{\"outcome\":\"spoken\"}\n").unwrap();
            }
        }
    }

    #[test]
    fn a_retry_grant_cannot_execute_after_cancellation_disable_or_while_voice_is_busy() {
        for blocked in ["cancelled", "disabled", "busy"] {
            let mut f = Fixture::new(true);
            f.first_wait();
            f.advance("speaking", 7);
            let ask = f.next_ask();
            match blocked {
                "cancelled" => {
                    f.due(0, true);
                    f.voice("resting");
                }
                "disabled" => {
                    f.due(1, false);
                    f.voice("resting");
                }
                "busy" => {
                    f.due(1, true);
                    f.voice("speaking");
                }
                _ => unreachable!(),
            }
            f.clock.skip(Duration::ZERO);
            f.decisions.publish_json(1, &serde_json::json!({"about":"moment","choice":"say_now","probability":0.9,"answers":{},"by":"rule","took_ms":3,"shadow":false,"ask":ask["ask"]})).unwrap();
            f.clock.skip(Duration::ZERO);
            std::thread::sleep(ONE_PASS);
            f.no_say();
        }
    }
}
