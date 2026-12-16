use super::*;
use std::time::{Duration, Instant};

struct Environment;
impl Environment {
    fn on() -> Self {
        set_on_for_test(true);
        super::super::set_under_way(true);
        set_state(None);
        with_said(|said| *said = Said::default());
        with_answer_grant(|grant| *grant = AnswerGrant::default());
        Self
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        set_on_for_test(false);
        super::super::set_under_way(false);
        set_state(None);
    }
}

fn current(step: Step) -> StateLines {
    StateLines {
        walk_id: Some(7),
        evidence_generation: 1,
        waits: true,
        ..state_lines(step, 3, 7, None)
    }
}

#[test]
fn exact_order_drops_all_legacy_extras_and_duplicates() {
    let old = [
        Step::Privacy,
        Step::RoomSounds,
        Step::GivingWay,
        Step::FaceExpressions,
        Step::Preferences,
        Step::MakeSkill,
        Step::Touch,
        Step::MakeSkill,
        Step::WhereYouSit,
    ];
    assert_eq!(with_steps(&old), WALK);
    assert_eq!(with_steps(&[]), WALK);
    assert_eq!(with_steps(&WALK), WALK);
}

#[test]
fn approved_lines_are_fixed_and_exact() {
    let cases = [
        (
            SIT_FIRST,
            "Hi! I'm your lamp. Let's get to know each other. Step one, Wi-Fi, is already done. It takes about five minutes. Sit where you usually sit, and look at me.",
        ),
        (SIT_DONE, "There you are. I can see you."),
        (NAME_FIRST, "What should I call you?"),
        (
            FACE_ASK,
            "I'll learn your face so I know you and keep your memories yours.",
        ),
        (
            TOUCH_FIRST,
            "Pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.",
        ),
        (TOUCH_DONE, "Mmm, that feels nice."),
        (
            NEAR_FIRST,
            "Whenever you want me, start with 'Hey Lamp'. Give it a try when I stop talking.",
        ),
        (NEAR_DONE, "That's me! Say 'Hey Lamp' whenever you need me."),
        (
            NEAR_RETRY,
            "Almost! Say 'Hey Lamp' one more time, a little louder.",
        ),
        (
            NEAR_FALLBACK,
            "No worries. Just say 'Hey Lamp' whenever you need me.",
        ),
        (
            TRY_FIRST,
            "Want to see something fun? Say 'Hey Lamp, turn blue.'",
        ),
        (TRY_DONE, "Ta-da! That's a skill. I can learn lots of them."),
        (
            MAKE_FIRST,
            "Now let's make one together. Tell me something you'd like, like 'Hey Lamp, remind me to drink water every 30 minutes.'",
        ),
    ];
    for (note, expected) in cases {
        assert_eq!(super::super::fixed_words(note), Some(expected));
        assert!(!note.chars().any(char::is_control));
        assert!(!note.contains("Step ") || note == SIT_FIRST);
    }
    assert_eq!(done_line(), DONE_STORE);
    assert_eq!(
        super::super::in_language::with_name(&done_line(), Some("Sample")),
        "(Say only this, nothing before or after it: \"All done, Sample! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!\")"
    );
}

#[test]
fn read_back_preserves_approved_words_and_bounds_insertions() {
    let text = read_back("water-check", "Reminds you to drink water.", None).unwrap();
    assert_eq!(
        super::super::fixed_words(&text),
        Some(
            "I made water check: it reminds you to drink water. You can change it any time in the app."
        )
    );
    assert!(
        super::super::fixed_words(&read_back("say \"hi\"", "Says \"hi\".\n", None).unwrap())
            .is_some()
    );
    assert!(read_back("", "Does it", None).is_none());
    assert!(clean(&"é".repeat(1_000), 63).len() <= 63);
    assert_eq!(clean("a\nb\"c", 5), "a b c");
}

#[test]
fn repeated_asks_keep_approved_lines_and_spacing() {
    for step in [
        Step::WhereYouSit,
        Step::Touch,
        Step::TrySkill,
        Step::MakeSkill,
    ] {
        for count in [1, 2, 255] {
            assert!(super::super::fixed_words(coach(step, count).unwrap()).is_some());
        }
    }
    assert_eq!(coach(Step::WhoYouAre, 1), None);
    assert_eq!(reask_gap_us(1), 15_000_000);
    assert_eq!(reask_gap_us(2), 25_000_000);
    assert_eq!(reask_gap_us(3), 40_000_000);
    assert_eq!(reask_gap_us(255), 60_000_000);
    for line in coached_notes() {
        assert!(super::super::fixed_words(line).is_some());
    }
}

#[test]
fn state_questions_are_exact_bounded_utterances() {
    for text in [
        "Which step are we on?",
        "Wait, what were we doing?",
        "Hey Lamp, where are we?",
    ] {
        assert_eq!(state_asked(text), Some(Asked::Which), "{text}");
    }
    assert_eq!(state_asked("How many more?"), Some(Asked::HowMany));
    assert_eq!(state_asked("Is setup done?"), Some(Asked::Done));
    assert_eq!(state_asked("Còn mấy bước?"), Some(Asked::HowMany));
    for text in [
        "How long is this movie?",
        "How many more potatoes do I need?",
        "Is it finished?",
        "Tell me which step changes the colour",
        "Is setup done in Python?",
        "Where are we going for lunch?",
        "Remind me what were we doing yesterday",
    ] {
        assert_eq!(state_asked(text), None, "{text}");
    }
    assert_eq!(
        state_asked(&format!("{}is setup done", " ".repeat(257))),
        None
    );
}

#[test]
fn status_and_impatience_never_speak_counts_or_promised_durations() {
    let _env = Environment::on();
    for language in [
        None,
        Some(Language::Vietnamese),
        Some(Language::Japanese),
        Some(Language::Chinese),
        Some(Language::Korean),
        Some(Language::French),
        Some(Language::Danish),
        Some(Language::Spanish),
    ] {
        let lines = state_lines(Step::Touch, 4, 7, language);
        for line in [&lines.which, &lines.how_many, &lines.done] {
            let words = super::super::own_words(line).unwrap();
            assert!(!words.contains('4') && !words.contains('7'));
            assert!(!words.contains("Almost!"));
        }
    }
    set_state(Some(current(Step::Touch)));
    assert_eq!(
        state_words("Which step are we on?").as_deref(),
        Some("Right now, Touch: pet my head.")
    );
    let spoken = talk_words("This is taking forever", |_| panic!("no state mutation")).unwrap();
    assert_eq!(spoken, "Pet my head.");
    set_state(None);
    assert!(state_words("Is setup done?").is_none());
}

#[test]
fn wake_exercise_does_not_swallow_commands_or_stop() {
    let _env = Environment::on();
    assert!(hey_lamp_first("Hey Lamp!"));
    for text in [
        "Hey Lamp, pause setup",
        "Hey Lamp, stop",
        "Hey Lamp, turn blue",
        "Hey Lamp, what time is it?",
        "Okay, Hey Lamp",
        "Lamp is broken",
    ] {
        assert!(!hey_lamp_first(text), "{text}");
    }
    assert_eq!(
        talk_asked("Hey Lamp, pause setup", false),
        Some(Talk::Pause)
    );
    assert_eq!(talk_asked("Hey Lamp, stop", false), Some(Talk::Pause));
    assert_eq!(talk_asked("Hey Lamp, carry on", true), Some(Talk::CarryOn));
    for text in [
        "What do I do with the potatoes?",
        "Remind me to start over tomorrow",
        "Do I have to water it?",
        "I'm bored of this movie",
        "Tell me how to pause setup in the app",
    ] {
        assert_eq!(talk_asked(text, false), None, "{text}");
    }
}

#[test]
fn redo_needs_a_fresh_confirmation_bound_to_walk_and_step() {
    let _env = Environment::on();
    let posted = std::cell::RefCell::new(Vec::new());
    let post = |line: &Value| posted.borrow_mut().push(line.clone());
    set_state(Some(current(Step::Touch)));
    assert!(talk_words("Can we start over?", post).is_some());
    assert!(posted.borrow().is_empty());
    talk_words("yes", post);
    assert_eq!(
        posted.borrow().as_slice(),
        [json!({"redo":true,"walk_confirmed":true,"walk_id":7,"evidence_generation":1})]
    );
    assert!(talk_words("yes", post).is_none());
    talk_words("start over", post);
    let mut changed = current(Step::Touch);
    changed.walk_id = Some(8);
    set_state(Some(changed));
    assert!(talk_words("yes", post).is_none());
    talk_words("start over", post);
    set_state(Some(current(Step::MakeSkill)));
    assert!(talk_words("yes", post).is_none());
    assert_eq!(posted.borrow().len(), 1);
}

#[test]
fn expired_or_interrupted_confirmation_and_bare_paused_yes_do_nothing() {
    let _env = Environment::on();
    set_state(Some(current(Step::Touch)));
    talk_words("start over", |_| {});
    with_said(|said| {
        if let Some(pending) = &mut said.confirm {
            pending.at = Instant::now() - CONFIRM_FOR;
        }
    });
    assert!(talk_words("yes", |_| panic!("expired")).is_none());
    talk_words("start over", |_| {});
    assert!(talk_words("what is the weather", |_| panic!("not confirmation")).is_none());
    assert!(talk_words("yes", |_| panic!("intervening request")).is_none());
    set_state(Some(StateLines {
        paused: true,
        ..current(Step::Touch)
    }));
    assert!(talk_words("yes", |_| panic!("no offer")).is_none());
}

#[test]
fn idle_setup_accepts_only_a_fresh_explicit_start_and_its_confirmation() {
    let _env = Environment::on();
    super::super::set_under_way(false);
    let idle = StateLines {
        explicit_start_required: true,
        waits: false,
        ..current(Step::WhereYouSit)
    };
    set_state(Some(idle.clone()));
    for words in [
        "yes",
        "carry on",
        "resume",
        "pause setup",
        "skip",
        "what do I do",
        "hello",
    ] {
        assert!(talk_words(words, |_| panic!("idle control cannot start setup")).is_none());
    }
    let posted = std::cell::RefCell::new(Vec::new());
    let post = |row: &Value| posted.borrow_mut().push(row.clone());
    assert!(talk_words("start setup", post).is_some());
    assert!(posted.borrow().is_empty());
    assert_eq!(talk_words("no", post).as_deref(), Some("Okay."));
    assert!(posted.borrow().is_empty());
    assert!(talk_words("yes", post).is_none());
    assert!(talk_words("redo setup", post).is_some());
    assert!(talk_words("yes", post).is_some());
    assert_eq!(
        posted.borrow().as_slice(),
        [json!({
            "redo":true,"walk_confirmed":true,"walk_id":7,"evidence_generation":1
        })]
    );
    assert!(talk_words("yes", post).is_none());

    talk_words("start setup", post);
    set_state(Some(StateLines {
        evidence_generation: 2,
        ..idle.clone()
    }));
    assert!(talk_words("yes", post).is_none());
    talk_words("start setup", post);
    set_state(Some(StateLines {
        explicit_start_required: false,
        ..current(Step::WhereYouSit)
    }));
    assert!(talk_words("yes", post).is_none());
    for unbound in [
        StateLines {
            walk_id: None,
            ..idle.clone()
        },
        StateLines {
            evidence_generation: 0,
            ..idle
        },
    ] {
        set_state(Some(unbound));
        assert!(talk_words("start setup", post).is_none());
    }
    assert_eq!(posted.borrow().len(), 1);
}

#[test]
fn documented_redo_phrase_arms_only_its_current_idle_confirmation() {
    let _env = Environment::on();
    super::super::set_under_way(false);
    set_state(Some(StateLines {
        explicit_start_required: true,
        waits: false,
        ..current(Step::WhereYouSit)
    }));
    let posted = std::cell::RefCell::new(Vec::new());
    let post = |row: &Value| posted.borrow_mut().push(row.clone());
    for words in [
        "don't redo the setup",
        "I didn't ask you to redo the setup",
        "if I say redo the setup later",
    ] {
        assert!(talk_words(words, post).is_none(), "{words}");
        assert!(talk_words("yes", post).is_none());
    }
    assert!(talk_words("Hey Lamp, redo the setup", post).is_some());
    assert!(
        posted.borrow().is_empty(),
        "the request is not confirmation"
    );
    assert!(!super::super::under_way_now());
    assert!(talk_words("yes", post).is_some());
    assert_eq!(
        posted.borrow().as_slice(),
        [json!({
            "redo":true,"walk_confirmed":true,"walk_id":7,"evidence_generation":1
        })]
    );
    assert!(
        talk_words("yes", post).is_none(),
        "confirmation is single use"
    );
    assert!(!super::super::under_way_now(), "the runner owns the start");
}

#[test]
fn old_state_lines_do_not_silently_acquire_idle_setup_control() {
    let _env = Environment::on();
    let value = serde_json::to_value(current(Step::Touch)).unwrap();
    assert!(value.get("explicit_start_required").is_none());
    let old: StateLines = serde_json::from_value(value).unwrap();
    assert!(!old.explicit_start_required);
    super::super::set_under_way(false);
    set_state(Some(old));
    assert!(talk_words("start over", |_| panic!("no idle control")).is_none());
}

#[test]
fn privacy_change_revokes_pending_setup_confirmation_until_a_new_request() {
    let _env = Environment::on();
    super::super::set_under_way(false);
    set_state(Some(StateLines {
        explicit_start_required: true,
        waits: false,
        ..current(Step::WhereYouSit)
    }));
    let posted = std::cell::RefCell::new(Vec::new());
    let post = |row: &Value| posted.borrow_mut().push(row.clone());
    assert!(talk_words("start setup", post).is_some());
    clear_confirmation();
    assert!(talk_words("yes", post).is_none());
    assert!(posted.borrow().is_empty());
    assert!(talk_words("start setup", post).is_some());
    assert!(talk_words("yes", post).is_some());
    assert_eq!(
        posted.borrow().as_slice(),
        [json!({
            "redo":true,"walk_confirmed":true,"walk_id":7,"evidence_generation":1
        })]
    );
}

#[test]
fn controls_and_confirmations_carry_the_current_walk_generation() {
    let _env = Environment::on();
    let posted = std::cell::RefCell::new(Vec::new());
    let post = |line: &Value| posted.borrow_mut().push(line.clone());
    set_state(Some(current(Step::Touch)));
    talk_words("pause setup", post);
    talk_words("yes", post);
    assert_eq!(
        posted.borrow()[0],
        json!({"walk":"pause","walk_id":7,"evidence_generation":1})
    );
    set_state(Some(StateLines {
        paused: true,
        evidence_generation: 2,
        ..current(Step::Touch)
    }));
    talk_words("carry on", post);
    assert_eq!(
        posted.borrow()[1],
        json!({"walk":"resume","walk_id":7,"evidence_generation":2})
    );
    talk_words("start over", post);
    set_state(Some(StateLines {
        evidence_generation: 3,
        ..current(Step::Touch)
    }));
    assert!(talk_words("yes", |_| panic!("old generation confirm")).is_none());
    set_state(Some(StateLines {
        paused: true,
        evidence_generation: 0,
        ..current(Step::Touch)
    }));
    assert!(talk_words("carry on", |_| panic!("missing generation")).is_none());
    assert_eq!(posted.borrow().len(), 2);
}

#[test]
fn state_compatibility_defaults_to_no_answer_authority() {
    let old: StateLines =
        serde_json::from_str(r#"{"which":"a","how_many":"b","done":"c"}"#).unwrap();
    assert_eq!(old.walk_id, None);
    assert_eq!(old.answer_opened_unix_ms, None);
    assert!(!old.waits && !old.paused);
    assert_eq!(old.talk, TalkLines::default());
    let encoded = serde_json::to_value(old).unwrap();
    assert!(encoded.get("answer_opened_unix_ms").is_none());
}

#[test]
fn answer_grant_is_twenty_seconds_from_real_interaction_not_publication() {
    let now = Instant::now();
    let mut lines = current(Step::WhoYouAre);
    lines.open_answer_at(10_000);
    let mut grant = AnswerGrant::default();
    grant.observe(Some(&lines), 15_000, now);
    assert!(grant.permits(&lines, now + Duration::from_millis(14_999)));
    assert!(!grant.permits(&lines, now + Duration::from_millis(15_000)));
    grant.observe(Some(&lines), 16_000, now + Duration::from_secs(1));
    assert!(!grant.permits(&lines, now + Duration::from_millis(15_000)));
}

#[test]
fn expired_or_cleared_tokens_never_reopen_after_clock_rollback() {
    let now = Instant::now();
    let mut lines = current(Step::WhoYouAre);
    lines.open_answer_at(10_000);
    let mut grant = AnswerGrant::default();
    grant.observe(Some(&lines), 10_000, now);
    let late = now + Duration::from_secs(30);
    grant.observe(Some(&lines), 11_000, late);
    assert!(!grant.permits(&lines, late));
    grant.observe(None, 11_000, late);
    grant.observe(Some(&lines), 11_000, late);
    assert!(!grant.permits(&lines, late));
    lines.open_answer_at(9_000);
    grant.observe(Some(&lines), 9_000, late);
    assert!(!grant.permits(&lines, late));
    lines.open_answer_at(12_000);
    grant.observe(Some(&lines), 12_000, late);
    assert!(grant.permits(&lines, late));
    let paused = StateLines {
        paused: true,
        ..lines.clone()
    };
    grant.observe(Some(&paused), 12_001, late);
    grant.observe(Some(&lines), 12_002, late);
    assert!(!grant.permits(&lines, late));
}

#[test]
fn missing_stale_future_or_wrong_voice_does_not_grant_answers() {
    let _env = Environment::on();
    set_state(Some(current(Step::WhoYouAre)));
    assert!(!holds_answer(false));
    let now = Instant::now();
    for opened in [None, Some(0), Some(1), Some(50_001)] {
        let mut grant = AnswerGrant::default();
        let lines = StateLines {
            answer_opened_unix_ms: opened,
            ..current(Step::WhoYouAre)
        };
        grant.observe(Some(&lines), 50_000, now);
        assert!(!grant.permits(&lines, now));
    }
    let mut lines = current(Step::WhoYouAre);
    lines.open_answer_at(super::super::unix_ms());
    set_state(Some(lines));
    assert!(holds_answer(false));
    assert!(!holds_answer(true));
    set_on_for_test(false);
    assert!(!holds_answer(false));
}

struct ProgressFile(std::path::PathBuf);
impl ProgressFile {
    fn at(step: Option<Step>) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "walk-v2-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("progress.json");
        let mut steps = serde_json::Map::new();
        for current in WALK {
            if Some(current) == step {
                break;
            }
            steps.insert(current.name().to_owned(), json!({"outcome":"done"}));
        }
        std::fs::write(
            &file,
            json!({"walk_id":7,"walk_v2_evidence_generation":1,"walk_v2_face_target":vec![7u8;32],"steps":steps}).to_string(),
        )
        .unwrap();
        Self(file)
    }
    fn mailbox(&self) -> String {
        std::fs::read_to_string(super::super::mailbox_of(&self.0)).unwrap_or_default()
    }
}
impl Drop for ProgressFile {
    fn drop(&mut self) {
        std::fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
    }
}

#[test]
fn exercise_snapshot_requires_a_current_nonzero_enrolled_target() {
    let _env = Environment::on();
    let file = ProgressFile::at(Some(Step::TrySkill));
    let original: Value = serde_json::from_slice(&std::fs::read(&file.0).unwrap()).unwrap();
    let expected = Exercise {
        walk_id: 7,
        generation: 1,
        face_target: [7; 32],
        step: Step::TrySkill,
    };
    assert_eq!(exercise_now(&file.0, Some(&WALK)), Some(expected));
    for (field, value) in [
        ("walk_id", Value::Null),
        ("walk_id", json!(0)),
        ("walk_v2_evidence_generation", json!(0)),
        ("walk_v2_face_target", Value::Null),
        ("walk_v2_face_target", json!(vec![0u8; 32])),
        ("walk_v2_face_target", json!(vec![7u8; 31])),
        ("walk_v2_face_target", json!(vec![256u16; 32])),
        ("walk_v2_paused", json!(true)),
        ("walk_v2_paused", json!("false")),
    ] {
        let mut changed = original.clone();
        changed[field] = value;
        std::fs::write(&file.0, changed.to_string()).unwrap();
        assert_eq!(exercise_now(&file.0, Some(&WALK)), None, "{field}");
    }
    std::fs::write(&file.0, original.to_string()).unwrap();
    assert_eq!(exercise_now(&file.0, None), None);
    super::super::set_under_way(false);
    assert_eq!(exercise_now(&file.0, Some(&WALK)), None);
    super::super::set_under_way(true);
    set_on_for_test(false);
    assert_eq!(exercise_now(&file.0, Some(&WALK)), None);
}

#[test]
fn exercise_receipts_cannot_mix_target_walk_generation_or_step_snapshots() {
    let _env = Environment::on();
    let file = ProgressFile::at(Some(Step::TrySkill));
    let first = exercise_now(&file.0, Some(&WALK)).unwrap();
    let state = current(Step::TrySkill);
    let line =
        json!({"step":TRY_SKILL,"walk_id":7,"evidence_generation":1,"face_target":vec![7u8;32]});
    assert!(first.matches_state(&state));
    assert!(first.accepts(&line));
    for (field, value) in [
        ("walk_id", json!(8)),
        ("evidence_generation", json!(2)),
        ("step", json!(MAKE_SKILL)),
        ("face_target", json!(vec![8u8; 32])),
        ("face_target", Value::Null),
    ] {
        let mut forged = line.clone();
        forged[field] = value;
        assert!(!first.accepts(&forged), "{field}");
    }
    let mut replaced: Value = serde_json::from_slice(&std::fs::read(&file.0).unwrap()).unwrap();
    replaced["walk_id"] = json!(8);
    replaced["walk_v2_evidence_generation"] = json!(2);
    replaced["walk_v2_face_target"] = json!(vec![8u8; 32]);
    replaced["steps"][TRY_SKILL] = json!({"outcome":"done"});
    std::fs::write(&file.0, replaced.to_string()).unwrap();
    let second = exercise_now(&file.0, Some(&WALK)).unwrap();
    assert_eq!(second.step, Step::MakeSkill);
    assert_eq!(
        (second.walk_id, second.generation, second.face_target),
        (8, 2, [8; 32])
    );
    assert!(!second.matches_state(&state));
    assert!(!second.accepts(&line));
    assert!(!same_face_target(&line, None));
    assert!(!same_face_target(
        &json!({"face_target":vec![0u8;32]}),
        Some([0; 32])
    ));
}

#[test]
fn immediate_evidence_is_only_active_heard_current_step_success() {
    let _env = Environment::on();
    let file = ProgressFile::at(Some(Step::TrySkill));
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        false,
        &mut json!({"ok":true}),
    );
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":false}),
    );
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":true,"error":"no"}),
    );
    assert!(file.mailbox().is_empty());
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":true}),
    );
    assert!(file.mailbox().contains("\"step\":\"try_skill\""));
    let before = file.mailbox();
    super::super::set_under_way(false);
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":true}),
    );
    assert_eq!(file.mailbox(), before);
    super::super::set_under_way(true);
    let other = ProgressFile::at(Some(Step::MakeSkill));
    tool_ran(
        &other.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":true}),
    );
    assert!(other.mailbox().is_empty());
}

#[test]
fn immediate_plain_make_is_read_back_but_all_blocked_explanations_survive() {
    let _env = Environment::on();
    let file = ProgressFile::at(Some(Step::MakeSkill));
    let mut made =
        json!({"made":"water-check","on":true,"description":"Reminds you.","next":"made"});
    tool_ran(
        &file.0,
        Some(&WALK),
        crate::made_skill::MAKE,
        true,
        &mut made,
    );
    assert_eq!(made["next"], MAKE_READ_BACK_NEXT);
    let before = file.mailbox();
    for extra in [
        json!({"approve_id":"id"}),
        json!({"needs_link":["calendar"]}),
        json!({"writes_wait_for_yes":true}),
        json!({"code_waits_for_yes":true}),
        json!({"task_waits_for_yes":true}),
        json!({"task":false}),
        json!({"approved":false}),
        json!({"approved":true}),
        json!({"error":"refused"}),
        json!({"on":false}),
    ] {
        let mut told =
            json!({"made":"water-check","on":true,"next":"Required explanation and approval ask."});
        told.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let original = told.clone();
        tool_ran(
            &file.0,
            Some(&WALK),
            crate::made_skill::MAKE,
            true,
            &mut told,
        );
        assert_eq!(told, original);
        assert_eq!(file.mailbox(), before);
    }
}

#[test]
fn no_evidence_writes_after_setup_or_from_oversized_progress() {
    let _env = Environment::on();
    let file = ProgressFile::at(None);
    let mut made = json!({"made":"water-check","on":true,"next":"made"});
    tool_ran(
        &file.0,
        Some(&WALK),
        crate::made_skill::MAKE,
        true,
        &mut made,
    );
    tool_ran(
        &file.0,
        Some(&WALK),
        "light_colour",
        true,
        &mut json!({"ok":true}),
    );
    assert!(file.mailbox().is_empty());
    assert_eq!(made["next"], "made");
    std::fs::write(&file.0, vec![b' '; 16 * 1024 + 1]).unwrap();
    assert_eq!(exercise_now(&file.0, Some(&WALK)), None);
}

fn context() -> EvidenceContext {
    EvidenceContext {
        walk_id: 7,
        request: 11,
        step: Step::MakeSkill,
        active: true,
        current: true,
        heard: true,
    }
}
fn initial() -> MakeReply<'static> {
    MakeReply::Original { request: 11 }
}
fn simple() -> Value {
    json!({"made":"water-check","on":true,"description":"Reminds you."})
}

#[test]
fn make_completion_retries_same_payload_until_ack_then_deduplicates() {
    let c = context();
    let mut make = MakeEvidence::begin(c).unwrap();
    assert_eq!(make.observe(c, initial(), &simple()), MakeUpdate::Ready);
    assert_eq!(make.ready(c), make.ready(c));
    assert!(make.acknowledge(c));
    assert!(make.ready(c).is_none());
    assert_eq!(make.observe(c, initial(), &simple()), MakeUpdate::Duplicate);
    assert!(!make.acknowledge(c));
}

#[test]
fn long_make_requires_original_request_and_current_walk() {
    let c = context();
    let mut make = MakeEvidence::begin(c).unwrap();
    let later = EvidenceContext {
        request: 17,
        heard: false,
        ..c
    };
    assert_eq!(
        make.observe(later, MakeReply::Long { request: 99 }, &simple()),
        MakeUpdate::Stale
    );
    assert_eq!(
        make.observe(later, MakeReply::Long { request: 11 }, &simple()),
        MakeUpdate::Ready
    );
    assert!(make.ready(later).is_some());
}

#[test]
fn code_and_write_approvals_match_the_original_wait_and_preserve_explanations() {
    let c = context();
    for code in [false, true] {
        let mut make = MakeEvidence::begin(c).unwrap();
        let first = if code {
            json!({"made":"water-check","on":false,"code_waits_for_yes":true,"approve_id":"bound"})
        } else {
            json!({"made":"water-check","on":true,"writes_wait_for_yes":true,"approve_id":"bound"})
        };
        assert_eq!(make.observe(c, initial(), &first), MakeUpdate::Waiting);
        let approval = EvidenceContext { request: 12, ..c };
        assert_eq!(
            make.observe(
                approval,
                MakeReply::Approval {
                    approve_id: "other"
                },
                &json!({"approved":true})
            ),
            MakeUpdate::Stale
        );
        let result = if code {
            json!({"on":"water-check","task":true,"next":"Code approved."})
        } else {
            json!({"approved":true,"next":"Writes approved."})
        };
        let unchanged = result.clone();
        assert_eq!(
            make.observe(
                approval,
                MakeReply::Approval {
                    approve_id: "bound"
                },
                &result
            ),
            MakeUpdate::Ready
        );
        assert_eq!(result, unchanged);
        assert!(make.ready(approval).is_some());
    }
}

#[test]
fn arbitrary_on_response_or_unkept_code_task_cannot_complete() {
    let c = context();
    let mut make = MakeEvidence::begin(c).unwrap();
    assert_eq!(
        make.observe(
            c,
            MakeReply::Approval {
                approve_id: "unbound"
            },
            &json!({"on":"water-check","task":true})
        ),
        MakeUpdate::Stale
    );
    make.observe(
        c,
        initial(),
        &json!({"made":"water-check","on":false,"approve_id":"bound","code_waits_for_yes":true}),
    );
    assert_eq!(
        make.observe(
            EvidenceContext { request: 12, ..c },
            MakeReply::Approval {
                approve_id: "bound"
            },
            &json!({"on":"water-check","task":false})
        ),
        MakeUpdate::Waiting
    );
    assert!(make.ready(c).is_none());
}

#[test]
fn absent_link_fields_in_an_approval_do_not_clear_existing_dependencies() {
    let c = context();
    let mut make = MakeEvidence::begin(c).unwrap();
    make.observe(
        c,
        initial(),
        &json!({"made":"water-check","on":true,"approve_id":"bound","needs_link":["calendar"]}),
    );
    assert_eq!(
        make.observe(
            EvidenceContext { request: 12, ..c },
            MakeReply::Approval {
                approve_id: "bound"
            },
            &json!({"approved":true})
        ),
        MakeUpdate::Waiting
    );
    assert!(!make.dependencies_satisfied(c, 99));
    assert!(make.ready(c).is_none());
    assert!(make.dependencies_satisfied(c, 11));
    assert!(make.ready(c).is_some());
}

#[test]
fn stale_cut_wrong_step_walk_or_cancelled_make_never_emits() {
    let c = context();
    for invalid in [
        EvidenceContext { active: false, ..c },
        EvidenceContext {
            current: false,
            ..c
        },
        EvidenceContext { walk_id: 8, ..c },
        EvidenceContext {
            step: Step::Touch,
            ..c
        },
        EvidenceContext { request: 0, ..c },
    ] {
        let mut make = MakeEvidence::begin(c).unwrap();
        assert_eq!(
            make.observe(invalid, initial(), &simple()),
            MakeUpdate::Stale
        );
        assert!(make.ready(invalid).is_none());
    }
    assert!(MakeEvidence::begin(EvidenceContext { heard: false, ..c }).is_none());
    let mut make = MakeEvidence::begin(c).unwrap();
    make.observe(c, initial(), &simple());
    make.invalidate();
    assert!(make.ready(c).is_none());
    assert!(!make.acknowledge(c));
}

#[test]
fn explicit_name_decline_moves_anonymously_but_no_is_still_correction() {
    let _env = Environment::on();
    set_state(Some(StateLines {
        name_pending: true,
        ..current(Step::WhoYouAre)
    }));
    for text in [
        "skip",
        "later",
        "I would rather not say",
        "Hey Lamp, no name",
    ] {
        let mut posted = None;
        assert_eq!(
            talk_words(text, |line| posted = Some(line.clone())),
            Some(String::new())
        );
        assert_eq!(
            posted,
            Some(json!({"walk":"name_declined","walk_id":7,"evidence_generation":1}))
        );
    }
    for text in [
        "no",
        "No, call me Sample",
        "Remind me later",
        "My name is Skip Jones",
    ] {
        assert!(
            talk_words(text, |_| panic!("not a name decline")).is_none(),
            "{text}"
        );
    }
    set_state(Some(current(Step::WhoYouAre)));
    assert!(talk_words("skip", |_| panic!("face cannot be skipped")).is_some());
    set_state(Some(StateLines {
        name_pending: true,
        walk_id: None,
        ..current(Step::WhoYouAre)
    }));
    assert!(talk_words("no name", |_| panic!("no current walk")).is_none());
}

#[test]
fn approval_errors_and_malformed_ids_are_not_success_but_real_retry_can_finish() {
    let c = context();
    let mut make = MakeEvidence::begin(c).unwrap();
    make.observe(
        c,
        initial(),
        &json!({"made":"water-check","on":true,"approve_id":"bound","writes_wait_for_yes":true}),
    );
    let later = EvidenceContext { request: 12, ..c };
    assert_eq!(
        make.observe(
            later,
            MakeReply::Approval {
                approve_id: "bound"
            },
            &json!({"error":"not approved"})
        ),
        MakeUpdate::Waiting
    );
    assert!(make.ready(later).is_none());
    assert_eq!(
        make.observe(
            later,
            MakeReply::Approval {
                approve_id: "bound"
            },
            &json!({"approved":true})
        ),
        MakeUpdate::Ready
    );
    for id in [Value::Null, json!(42)] {
        let mut make = MakeEvidence::begin(c).unwrap();
        assert_eq!(
            make.observe(
                c,
                initial(),
                &json!({"made":"water-check","on":true,"approve_id":id})
            ),
            MakeUpdate::Waiting
        );
        assert!(make.ready(c).is_none());
    }
}

#[test]
fn robot_call_name_is_taught_after_translation_and_used_for_practice() {
    let _env = Environment::on();
    crate::call_name::reachy();
    for language in [None, Some(crate::language::Language::Vietnamese)] {
        let prompt = super::super::in_language::said(NEAR_FIRST.to_owned(), language);
        assert!(prompt.contains("Hey Reachy Mini"));
        assert!(!prompt.contains("Hey Lamp"));
        assert_eq!(model_turn_misses(Step::HowYouSound, &prompt, None), None);
    }
    assert!(hey_lamp_first("Hey Reachy Mini!"));
    assert!(!hey_lamp_first("Hey Lamp!"));
    assert!(!hey_lamp_first("Hey Reachy Mini, pause"));
    assert_eq!(
        command_words("Hi Reachy Mini, please pause").as_deref(),
        Some("pause")
    );
}
