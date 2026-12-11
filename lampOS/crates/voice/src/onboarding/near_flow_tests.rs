//! The near-call step (#1803), with a scripted bus and Unix clock.
use super::near::{
    NEAR_DONE, NEAR_FAILED, SENTENCE_AGAIN, SENTENCE_CLOSER, SENTENCE_DONE, SENTENCE_FAILED,
    SENTENCE_FIRST, SENTENCE_LOUDER, Seen, words_cover,
};
use super::*;
use lamp_msgs::{NameHeard, RoomSound};
use std::cell::Cell;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const S: u64 = 1_000_000;
/// The room's quiet, in dBFS.
const FLOOR: f32 = -60.0;

thread_local! {
    static NOW_MS: Cell<u64> = const { Cell::new(0) };
}
fn clock() -> u64 {
    NOW_MS.with(Cell::get)
}
fn set_clock(ms: u64) {
    NOW_MS.with(|now| now.set(ms));
}

#[test]
fn an_exhausted_legacy_name_part_finishes_before_the_next_prompt_cooldown() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    walk.desired.near_call_prompts = lamp_near_call::MOST_PROMPTS as u8;
    walk.save();
    walk.drain_storage_for_test(S);
    walk.near.retry_after_us = 2 * S;
    walk.near_tick(S, START_QUIET_US, true, true);
    assert!(
        walk.near.writing(),
        "completion must not wait for a new prompt"
    );
    walk.drain_storage_for_test(S);
    assert_eq!(walk.near.named(), Some(Outcome::Failed));
}

fn face() -> Option<Framing> {
    Some(Framing {
        size: 0.2,
        x: 0.0,
        y: 0.0,
    })
}

struct Store {
    path: PathBuf,
    owner: storage::ServiceStorage,
}
impl Store {
    /// Setup already past where they sit and who they are.
    fn new(hook: Option<Box<dyn FnMut(storage::Tag) -> io::Result<()> + Send>>) -> Self {
        let path = std::env::temp_dir().join(format!(
            "onboarding-near-{}",
            crate::process::boot_text(crate::process::new_boot().unwrap())
        ));
        std::fs::create_dir(&path).unwrap();
        let mut progress = Progress::default();
        for step in [Step::WhereYouSit, Step::WhoYouAre] {
            progress.steps.insert(
                step.name().into(),
                Kept {
                    outcome: Outcome::Done,
                    at_unix_s: 1,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: None,
                },
            );
        }
        std::fs::write(
            path.join("progress.json"),
            serde_json::to_vec(&progress).unwrap(),
        )
        .unwrap();
        let paths = Self::paths(&path);
        let owner = match hook {
            Some(hook) => storage::ServiceStorage::start_with_hook(paths, hook).unwrap(),
            None => storage::ServiceStorage::start(paths).unwrap(),
        };
        Self { path, owner }
    }
    fn paths(path: &std::path::Path) -> storage::Paths {
        storage::Paths {
            progress: path.join("progress.json"),
            checkpoint: path.join("privacy-pending.json"),
            mailbox: path.join("progress.json.told"),
            near_call: path.join("near-call.json"),
            room_sounds: path.join("room-sounds.json"),
            room_sounds_group: None,
            noticing_by_default: false,
        }
    }
    /// The whole voice process stopped and started again: its storage
    /// worker too, so the next cycle reads the onboarding file from disk.
    fn restart(&mut self) {
        assert_eq!(
            self.owner.finish(Duration::from_secs(2)).unwrap(),
            storage::StorageShutdown::Finished
        );
        self.owner = storage::ServiceStorage::start(Self::paths(&self.path)).unwrap();
    }
    /// The onboarding file as it is on disk.
    fn on_disk(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.path.join("progress.json")).unwrap()).unwrap()
    }
    fn near_file(&self) -> PathBuf {
        self.path.join("near-call.json")
    }
    fn cycle(&self, now: u64) -> Onboarding {
        let mut walk =
            Onboarding::with_storage(self.path.join("progress.json"), self.owner.client());
        walk.unix_clock = clock;
        walk.set_near_available(true);
        // PARKED (#4080): these tests keep the three-call bar and the
        // sentence part tested; `teaching` is the shipped step.
        walk.near.three_calls = true;
        walk.counted = false;
        walk.drain_storage_for_test(now);
        walk
    }
    /// A cycle of the shipped step: teaching the call (#4080).
    fn teaching(&self, now: u64) -> Onboarding {
        let mut walk = self.cycle(now);
        walk.near.three_calls = false;
        walk
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        if self.owner.finish(Duration::from_secs(2)).ok()
            == Some(storage::StorageShutdown::Finished)
        {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// One scripted try: the prompt's end on both clocks.
struct Prompt {
    token: u64,
    /// What the lamp was asked to say.
    words: String,
    ended_us: u64,
    ended_ms: u64,
}

/// The step offers a prompt; its budget commits; it becomes ready.
fn offer(walk: &mut Onboarding, now: u64) -> u64 {
    // The v2 opportunity start and the invitation reservation are separate
    // durable writes. Drive their acknowledgements without advancing time;
    // neither an uncommitted reservation nor a fixed poll count is readiness.
    for _ in 0..8 {
        walk.drain_storage_for_test(now);
        assert_eq!(
            walk.tick(now, START_QUIET_US, true, false, face(), true),
            None
        );
        if walk.pending().invitations.iter().any(|offer| offer.ready) {
            break;
        }
    }
    let pending = walk.pending();
    let invitation = &pending.invitations[0];
    assert_eq!(invitation.step, lamp_msgs::OnboardingStep::HowYouSound);
    assert!(invitation.ready, "{pending:?}");
    invitation.invitation
}

/// A prompt taken, the skill's note: a sentence prompt is the walk's own
/// line (#3769), marked so; a call prompt is not.
fn take(walk: &mut Onboarding, token: u64, now: u64) -> String {
    let note = walk.take_invitation(token, now).unwrap();
    let own = own_words(&note).is_some();
    let note = note
        .strip_prefix(OWN_MARK)
        .map_or(note.clone(), str::to_owned);
    let sentence = [
        SENTENCE_FIRST,
        SENTENCE_LOUDER,
        SENTENCE_CLOSER,
        SENTENCE_AGAIN,
    ]
    .contains(&note.as_str());
    assert_eq!(own, sentence, "{note}");
    note
}

/// The prompt is played whole; its end is read from the Unix clock then.
fn play(walk: &mut Onboarding, now: u64, unix_ms: u64, turn: u64) -> Prompt {
    play_as(walk, now, unix_ms, turn, Delivery::Whole)
}

/// [`play`], its playback ended as `delivery`.
fn play_as(walk: &mut Onboarding, now: u64, unix_ms: u64, turn: u64, delivery: Delivery) -> Prompt {
    let token = offer(walk, now);
    let words = take(walk, token, now);
    assert!(
        [NEAR_FIRST, NEAR_AGAIN, NEAR_MISSED].contains(&words.as_str()),
        "{words}"
    );
    let boot = BootId::new([3; 16]).unwrap();
    assert!(walk.bind_invitation(token, boot, turn));
    // The lamp spoke the prompt.
    walk.near_seen(Seen::Speaking {
        at_ms: unix_ms - 2_000,
        speaking: true,
    });
    set_clock(unix_ms);
    walk.invitation_finished(boot, turn, delivery, now);
    walk.near_seen(Seen::Speaking {
        at_ms: unix_ms + 20,
        speaking: false,
    });
    Prompt {
        token,
        words,
        ended_us: now,
        ended_ms: unix_ms,
    }
}

/// Mic1's level every 100 ms from the prompt's end through 7 s, 2 dB over
/// the quiet, rising `rise_db` at `peak_ms` after the prompt. As the ears
/// send them: flagged the lamp's own through 0.5 s past the end
/// (`lamp-ears`, `own_tail_ms`).
fn room(walk: &mut Onboarding, prompt: &Prompt, peak_ms: u64, rise_db: f32) {
    for after in (0..=7_000).step_by(100) {
        let level_db = FLOOR + if after == peak_ms { rise_db } else { 2.0 };
        walk.near_seen(Seen::level(
            prompt.ended_ms + after,
            &RoomSound {
                level_db,
                floor_db: Some(FLOOR),
                own_voice: after <= 500,
            },
        ));
    }
}

/// The name, begun `after_ms` after the prompt's end, said final 600 ms on.
fn name(walk: &mut Onboarding, prompt: &Prompt, after_ms: u64, score: f32) {
    walk.near_seen(Seen::hearing(
        prompt.ended_ms + after_ms + 600,
        &NameHeard { score, ago_ms: 600 },
    ));
}

/// The try is judged once 7 s, the wait for a late hearing when nothing
/// was heard ([`super::near::HIT_LATE_MS`]) and the delivery grace have
/// passed.
fn judge(walk: &mut Onboarding, prompt: &Prompt) -> Value {
    let now = prompt.ended_us + 7 * S + super::near::HIT_LATE_MS * 1_000 + 300_000;
    set_clock(prompt.ended_ms + 7_300 + super::near::HIT_LATE_MS);
    walk.tick(now, START_QUIET_US, true, false, face(), true);
    walk.drain_storage_for_test(now);
    walk.take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_near_try")
        .expect("a try was judged")
}

/// One whole try: prompt, call with this rise at 2 s, judged.
fn call(walk: &mut Onboarding, at: u64, rise_db: f32, turn: u64) -> Value {
    let prompt = play(walk, at, 1_760_000_000_000 + at / 1_000, turn);
    room(walk, &prompt, 2_400, rise_db);
    name(walk, &prompt, 2_000, 0.98);
    judge(walk, &prompt)
}

fn outcome(walk: &Onboarding) -> Option<Outcome> {
    walk.kept()
        .steps
        .get(Step::HowYouSound.name())
        .map(|kept| kept.outcome)
}

/// The name part's outcome, with the step not yet decided: its sentence
/// part follows.
fn named(walk: &Onboarding) -> Option<Outcome> {
    assert_eq!(outcome(walk), None, "the step waits for its sentence part");
    walk.near.named()
}

/// Lets the step finish once no prompt is asked again: the notes said.
fn settle(walk: &mut Onboarding, at: u64) -> Vec<String> {
    let mut notes = Vec::new();
    for _ in 0..4 {
        notes.extend(walk.tick(at, START_QUIET_US, true, false, face(), true));
        walk.drain_storage_for_test(at);
    }
    notes
}

/// Nobody in front of the lamp, over two loops (a mailbox read may hold
/// the first).
fn nobody(walk: &mut Onboarding, at: u64) {
    for _ in 0..2 {
        walk.tick(at, START_QUIET_US, true, false, None, true);
        walk.drain_storage_for_test(at);
    }
}

#[test]
fn three_calls_from_the_seat_keep_a_bar_and_only_they_mark_the_step_done() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // The model cannot mark it done.
    let call_done = ToolCall {
        id: "c".into(),
        name: STEP.into(),
        args: json!({"step":"how_you_sound","outcome":"done"}),
    };
    assert!(run(&walk.file, &call_done).0.get("error").is_some());
    assert_eq!(call(&mut walk, 10 * S, 22.4, 1)["accepted"], true);
    assert_eq!(call(&mut walk, 30 * S, 25.0, 2)["accepted"], true);
    assert_eq!(walk.kept().near_call_tries.len(), 2);
    assert_eq!(walk.kept().near_call_prompts, 2);
    // A new voice cycle goes on from the kept prompts and tries.
    drop(walk);
    let mut walk = store.cycle(40 * S);
    assert_eq!(walk.kept().near_call_tries.len(), 2);
    assert_eq!(call(&mut walk, 50 * S, 23.1, 3)["accepted"], true);
    assert_eq!(walk.pending().invitations.len(), 0);
    assert_eq!(outcome(&walk), None, "nothing done before the bar is kept");
    assert_eq!(settle(&mut walk, 60 * S), [NEAR_DONE]);
    assert_eq!(named(&walk), Some(Outcome::Done));
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(store.near_file())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    // Only numbers are kept.
    let kept: Value = serde_json::from_slice(&std::fs::read(store.near_file()).unwrap()).unwrap();
    assert_eq!(kept["tries"].as_array().unwrap().len(), 3);
    assert_eq!(walk.kept().near_call_prompts, 3);
}

#[test]
fn a_hearing_begun_at_six_seconds_counts_and_one_a_millisecond_later_does_not() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    // Its rise is read through 7 s.
    room(&mut walk, &prompt, 6_900, 21.0);
    name(&mut walk, &prompt, 6_000, 0.97);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["rise_db"].as_f64().unwrap() as f32, 21.0);
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 6_900, 21.0);
    name(&mut walk, &prompt, 6_001, 0.97);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false);
    assert_eq!(judged["why"], "the name wasn't heard");
    // Evidence past the collection window is not even buffered.
    let prompt = play(&mut walk, 50 * S, 1_760_000_050_000, 3);
    name(&mut walk, &prompt, 7_500, 0.99);
    assert!(
        walk.near
            .seen()
            .iter()
            .all(|seen| !matches!(seen, Seen::Hearing(..)))
    );
}

/// A line begun `after_ms` after the prompt's end (before it, negative),
/// whose words were the lamp's name alone (#3923, `StepCallHeard`).
fn by_text(walk: &mut Onboarding, prompt: &Prompt, after_ms: i64) -> Option<u64> {
    let began_us = (prompt.ended_us as i64 + after_ms * 1_000) as u64;
    walk.near_text_call(began_us, began_us + 600_000).ok()
}

/// The try judged `after_us` past the prompt's end.
fn judge_at(walk: &mut Onboarding, prompt: &Prompt, after_us: u64) -> Option<Value> {
    let now = prompt.ended_us + after_us;
    set_clock(prompt.ended_ms + after_us / 1_000);
    walk.tick(now, START_QUIET_US, true, false, face(), true);
    walk.drain_storage_for_test(now);
    walk.take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_near_try")
}

/// lamp-29e7, build 8001 (#3923): the detector missed "Lamp" on prompts 1,
/// 3 and 4 while speech to text heard it whole. A line whose words were the
/// name alone counts as the call, its rise read from mic1 as a hearing's,
/// and the try's line says it was heard by text. A sound with no words, or
/// a longer line, never reaches the step as one (the second route tells
/// only the name alone), so with nothing else heard the try is refused.
#[test]
fn a_call_heard_only_by_text_counts_with_its_rise_and_says_so() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 21.0);
    assert_eq!(
        by_text(&mut walk, &prompt, 2_000),
        Some(prompt.ended_ms + 2_000)
    );
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["heard_by"], "text");
    assert!(judged["score"].is_null(), "{judged}");
    assert_eq!(judged["said"], json!([2_000]));
    assert_eq!(judged["rise_db"].as_f64().unwrap() as f32, 21.0);
    assert_eq!(
        walk.kept().near_call_tries,
        [lamp_near_call::Try {
            rise_db: 21.0,
            score: None,
            heard_by: lamp_near_call::HeardBy::Text,
        }]
    );
    // A cough, the TV or "Lamp is broken": nothing told, nothing counted.
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_400, 21.0);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false);
    assert_eq!(judged["why"], "the name wasn't heard");
    // Begun as the prompt ended: the lamp's own tail may be what mic1
    // heard, so it is not measured.
    let prompt = play(&mut walk, 50 * S, 1_760_000_050_000, 3);
    room(&mut walk, &prompt, 300, 21.0);
    by_text(&mut walk, &prompt, 0);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false, "{judged}");
    assert_eq!(walk.kept().near_call_tries.len(), 1);
    // A line given up at a pause and going on is told twice from one
    // start: one line, one call.
    let prompt = play(&mut walk, 60 * S, 1_760_000_060_000, 4);
    room(&mut walk, &prompt, 2_400, 21.0);
    by_text(&mut walk, &prompt, 2_000);
    by_text(&mut walk, &prompt, 2_000);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["said"], json!([2_000]));
    // Outside a try's window the step takes no line.
    assert_eq!(
        walk.near_text_call(80 * S, 80 * S + 600_000),
        Err("no call's try is open")
    );
}

/// The same "Lamp" heard by the detector and by speech to text is one call,
/// not two hearings. A sure hearing stays the detector's; one under its bar
/// counts by its words. Two separate calls are still two.
#[test]
fn a_call_heard_by_text_and_by_the_detector_is_one_try() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // A hearing at the step's own bar (`near::STEP_CALL_SCORE`, 0.8) or
    // more is the detector's call too (lamp-0c89, 9 Dec).
    for (turn, score, heard_by) in [(1, 0.98, "name"), (2, 0.9, "name")] {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        name(&mut walk, &prompt, 2_000, score);
        by_text(&mut walk, &prompt, 2_200);
        let judged = judge(&mut walk, &prompt);
        assert_eq!(judged["accepted"], true, "{judged}");
        assert_eq!(judged["heard_by"], heard_by, "{judged}");
    }
    let prompt = play(&mut walk, 60 * S, 1_760_000_060_000, 3);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 1_600, 0.98);
    by_text(&mut walk, &prompt, 4_000);
    assert_eq!(
        judge(&mut walk, &prompt)["why"],
        "the name was heard more than once"
    );
}

/// The Reviewer-lead on #4102: a call's line whose end went early
/// (`--early-end-ms`) at 2.6 s and whose real End came at 4.2 s, with the
/// detector's hearing begun at 3.5 s, between the two, and the line's words
/// back after the End. The coordinator gives the step the span to the real
/// End, so the hearing is inside the line: one call. Up to the early end
/// alone, it would have been two.
#[test]
fn a_hearing_between_a_lines_early_end_and_its_real_end_is_inside_the_line() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, ended_ms, accepted) in [(1, 4_200, true), (2, 2_600, false)] {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 3_800, 21.0);
        name(&mut walk, &prompt, 3_500, 0.98);
        let began_us = prompt.ended_us + 2_000_000;
        assert!(
            walk.near_text_call(began_us, prompt.ended_us + ended_ms * 1_000)
                .is_ok()
        );
        let judged = judge(&mut walk, &prompt);
        assert_eq!(judged["accepted"], accepted, "{judged}");
        if accepted {
            assert_eq!(judged["heard_by"], "name", "{judged}");
        } else {
            assert_eq!(judged["why"], "the name was heard more than once");
        }
    }
}

/// A line of the name begun over the prompt's last word is answered early,
/// as a hearing begun there is: offered again, never measured.
#[test]
fn a_call_by_text_begun_over_the_prompt_is_offered_again() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 300, 20.0);
    assert!(by_text(&mut walk, &prompt, -300).is_some());
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false, "{judged}");
    assert_eq!(judged["why"], "answered_early");
    assert_eq!(judged["offered_again"], true);
    assert!(walk.kept().near_call_tries.is_empty());
}

/// A call begun near the window's end has its words back after the usual
/// judgement: the try waits for them, 1.5 s at most.
#[test]
fn a_call_begun_late_has_its_words_waited_for_a_moment() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 6_000, 21.0);
    walk.near_call_line_ended(prompt.ended_us + 5_900_000);
    assert_eq!(judge_at(&mut walk, &prompt, 7_300_000), None);
    assert!(walk.near_waits_for_call());
    by_text(&mut walk, &prompt, 5_900);
    let judged = judge_at(&mut walk, &prompt, 7_400_000).expect("judged once its words are in");
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["heard_by"], "text");
    // Words that never come: judged at the wait's end.
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 6_000, 21.0);
    walk.near_call_line_ended(prompt.ended_us + 5_900_000);
    assert_eq!(judge_at(&mut walk, &prompt, 8_700_000), None);
    let judged = judge_at(&mut walk, &prompt, 8_800_000).expect("judged at the wait's end");
    assert_eq!(judged["why"], "the name wasn't heard");
    // Words back as more than the name: judged at once, no wait added.
    let prompt = play(&mut walk, 50 * S, 1_760_000_050_000, 3);
    room(&mut walk, &prompt, 6_000, 21.0);
    walk.near_call_line_ended(prompt.ended_us + 5_900_000);
    walk.near_call_words_back(prompt.ended_us + 5_900_000);
    // No words wait added; only the wait for a detector's late word.
    let judged = judge_at(
        &mut walk,
        &prompt,
        7_300_000 + super::near::HIT_LATE_MS * 1_000,
    )
    .expect("judged with no wait");
    assert_eq!(judged["why"], "the name wasn't heard");
}

/// A hearing under 0.95 is no call alone, so a try judged as soon as it is
/// heard would refuse a call whose words are on their way: a weak hearing
/// is judged at the window's end as before, and while its line's words are
/// pending the try waits for them, or for the wait's end.
#[test]
fn a_weak_hearing_with_words_pending_waits_for_them() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 22.0);
    name(&mut walk, &prompt, 2_000, 0.9);
    walk.near_call_line_ended(prompt.ended_us + 2_000_000);
    assert_eq!(tick_at(&mut walk, &prompt, 3_300_000, 500_000), None);
    by_text(&mut walk, &prompt, 2_000);
    assert_eq!(tick_at(&mut walk, &prompt, 7_299_999, 500_000), None);
    let judged =
        tick_at(&mut walk, &prompt, 7_300_000, 500_000).expect("judged at the window's end");
    assert_eq!(judged["accepted"], true, "{judged}");
    // At the step's own bar the detector's (`near::STEP_CALL_SCORE`).
    assert_eq!(judged["heard_by"], "name");
    // Words that never come: judged at the wait's end, a hearing under the
    // step's own bar (`near::STEP_CALL_SCORE`) refused.
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_400, 22.0);
    name(&mut walk, &prompt, 2_000, 0.75);
    walk.near_call_line_ended(prompt.ended_us + 2_000_000);
    assert_eq!(tick_at(&mut walk, &prompt, 8_799_999, 500_000), None);
    let judged = tick_at(&mut walk, &prompt, 8_800_000, 500_000).expect("judged at the wait's end");
    assert_eq!(judged["accepted"], false, "{judged}");
    assert!(
        judged["why"].as_str().unwrap().contains("under 0.95"),
        "{judged}"
    );
}

/// Thirteen's finding on #4014: a line's End, which says its words are on
/// their way, comes 0.4 to 1.5 s after its speech, so a weak hearing judged
/// once its rise window is in could be refused before the End came. A 0.92
/// hearing begun about 0.5 s in (0.6 s, clear of the prompt's echo guard),
/// its line's End at 2.4 s and its words at 2.7 s, counts by text.
#[test]
fn a_weak_hearing_whose_line_ends_late_counts_by_text() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 900, 22.0);
    name(&mut walk, &prompt, 600, 0.92);
    // Its rise window and the delivery grace are in at 1.9 s: not judged.
    assert_eq!(tick_at(&mut walk, &prompt, 1_900_000, 500_000), None);
    assert_eq!(tick_at(&mut walk, &prompt, 2_399_999, 500_000), None);
    walk.near_call_line_ended(prompt.ended_us + 600_000);
    assert_eq!(tick_at(&mut walk, &prompt, 2_400_000, 500_000), None);
    by_text(&mut walk, &prompt, 600);
    assert_eq!(tick_at(&mut walk, &prompt, 2_700_000, 500_000), None);
    let judged = tick_at(&mut walk, &prompt, 7_300_000, 500_000).expect("judged");
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["heard_by"], "text");
}

/// Three calls heard only by text make this home's bar.
#[test]
fn three_calls_heard_only_by_text_keep_a_bar() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, rise) in [(1, 22.4), (2, 25.0), (3, 23.1)] {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, rise);
        by_text(&mut walk, &prompt, 2_000);
        assert_eq!(judge(&mut walk, &prompt)["accepted"], true);
    }
    assert_eq!(settle(&mut walk, 90 * S), [NEAR_DONE]);
    assert_eq!(named(&walk), Some(Outcome::Done));
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
}

#[test]
fn the_lamp_speaking_spoils_only_the_half_second_before_to_a_second_after() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // Speaking until 0.4 s before the name began.
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    walk.near_seen(Seen::Speaking {
        at_ms: prompt.ended_ms + 1_000,
        speaking: true,
    });
    walk.near_seen(Seen::Speaking {
        at_ms: prompt.ended_ms + 1_600,
        speaking: false,
    });
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["why"], "the lamp was speaking");
    // Answering 1.1 s after the name began, outside the span: it counts.
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    walk.near_seen(Seen::Speaking {
        at_ms: prompt.ended_ms + 3_100,
        speaking: true,
    });
    walk.near_seen(Seen::Speaking {
        at_ms: prompt.ended_ms + 4_000,
        speaking: false,
    });
    assert_eq!(judge(&mut walk, &prompt)["accepted"], true);
    // The prompt's own tail: a name heard 0.3 s after it ended is the
    // lamp's own (`ECHO_TAIL_MS`), not heard as a call at all.
    let prompt = play(&mut walk, 50 * S, 1_760_000_050_000, 3);
    room(&mut walk, &prompt, 400, 21.0);
    name(&mut walk, &prompt, 300, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
}

/// A name begun `before_ms` before the prompt's end, its final hearing
/// `heard_after_ms` after it.
fn over(walk: &mut Onboarding, prompt: &Prompt, before_ms: u64, heard_after_ms: u64, score: f32) {
    walk.near_seen(Seen::hearing(
        prompt.ended_ms + heard_after_ms,
        &NameHeard {
            score,
            ago_ms: (before_ms + heard_after_ms) as u32,
        },
    ));
}

/// lamp-52e6, 9 Nov, scene B: the lamp's own "Hey Lamp" heard as its name
/// over the prompt's last word. A detector's hearing begun before the
/// prompt's end is the lamp's own voice (`ECHO_TAIL_MS`): never a call, nor
/// a reason to offer the prompt again; the try is judged without it. Its
/// reply is still held.
#[test]
fn a_name_begun_over_the_prompts_last_word_is_not_a_call_nor_offered_again() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, before_ms) in [(1, 237), (2, 478), (3, 500)] {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        // The call's 20 dB inside the ears' own-voice tail, the room's
        // 2 dB after it.
        room(&mut walk, &prompt, 300, 20.0);
        over(&mut walk, &prompt, before_ms, 200, 0.98);
        assert!(walk.near_holds_reply(prompt.ended_us - 100_000, prompt.ended_us + S));
        let judged = judge(&mut walk, &prompt);
        assert_eq!(judged["accepted"], false, "{before_ms}: {judged}");
        assert_eq!(judged["why"], "the name wasn't heard");
        assert_eq!(judged["prompt"], turn);
        assert!(judged.get("offered_again").is_none(), "{judged}");
        assert!(judged.get("rise_db").is_none(), "{judged}");
    }
    assert!(walk.kept().near_call_tries.is_empty());
    // Three prompts spent, none a call: the name part ends.
    assert_eq!(walk.kept().near_call_prompts, 3);
    settle(&mut walk, 70 * S);
    assert_eq!(named(&walk), Some(Outcome::Failed));
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // Begun 501 ms before the end: talking over the prompt, not the call.
    let prompt = play(&mut walk, 80 * S, 1_760_000_080_000, 4);
    room(&mut walk, &prompt, 300, 20.0);
    over(&mut walk, &prompt, 501, 200, 0.98);
    assert!(!walk.near_holds_reply(prompt.ended_us, prompt.ended_us + S));
    assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
    // Begun and over before the end: its final hearing came before it.
    let prompt = play(&mut walk, 100 * S, 1_760_000_100_000, 5);
    room(&mut walk, &prompt, 300, 20.0);
    over(&mut walk, &prompt, 400, 0, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
    assert!(walk.kept().near_call_tries.is_empty());
}

/// The reviewer's probes, with nobody calling: the lamp's own last word heard
/// as its name (begun 0.3 s before the end, final 0.15 s after) and the
/// prompt's echo heard as its name 0.2 s after the end. Neither is a call.
#[test]
fn the_lamps_own_last_word_or_echo_heard_as_its_name_is_not_a_call() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 7_000, 2.0);
    over(&mut walk, &prompt, 300, 150, 0.99);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["why"], "the name wasn't heard", "{judged}");
    assert!(judged.get("offered_again").is_none(), "{judged}");
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 7_000, 2.0);
    name(&mut walk, &prompt, 200, 0.99);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["why"], "the name wasn't heard", "{judged}");
    assert!(walk.kept().near_call_tries.is_empty());
}

/// lamp-52e6, row 10, try 1: the person spoke over the first prompt, so it
/// was not played whole. It is offered again with its own number and spends
/// none of the five, twice in a step at most; a third cut prompt counts.
#[test]
fn a_prompt_spoken_over_is_offered_again_twice_at_most() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let boot = BootId::new([3; 16]).unwrap();
    let cut = |walk: &mut Onboarding, at: u64, turn: u64| {
        let token = offer(walk, at);
        let attempt = walk.pending().invitations[0].attempt;
        take(walk, token, at);
        assert!(walk.bind_invitation(token, boot, turn));
        walk.invitation_finished(boot, turn, Delivery::Cut, at);
        walk.drain_storage_for_test(at);
        let row = walk
            .take_records()
            .into_iter()
            .rfind(|row| row["kind"] == "onboarding_near_try")
            .unwrap();
        (attempt, row["offered_again"].clone())
    };
    assert_eq!(cut(&mut walk, 10 * S, 1), (1, json!(true)));
    assert_eq!(walk.kept().near_call_prompts, 0);
    assert_eq!(cut(&mut walk, 20 * S, 2), (1, json!(true)));
    // Absence doesn't renew them.
    nobody(&mut walk, 20 * S + GONE_US);
    assert_eq!(cut(&mut walk, 60 * S, 3), (1, json!(false)));
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert_eq!(call(&mut walk, 80 * S, 22.0, 4)["prompt"], 2);
}

/// lamp-52e6, 28 Oct 12:10 (#4035): prompt 1 was said through a yield to
/// the lamp's own voice three times, nobody's turn taken over it, and the
/// cut prompts' two re-offers were spent on it. Said with a gap and nothing
/// said in its window, a prompt is offered again as one never said is: none
/// of the budget is spent, and past [`MOST_UNSAID`] the step is left for
/// later, never failed.
#[test]
fn a_prompt_said_with_a_gap_and_no_call_after_it_spends_nothing() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let gapped = |walk: &mut Onboarding, at: u64, turn: u64| {
        let prompt = play_as(
            walk,
            at,
            1_760_000_000_000 + at / 1_000,
            turn,
            Delivery::Gapped,
        );
        // A prompt with a gap waits for no late hearing.
        let row = judge_at(walk, &prompt, 7_300_000).expect("judged");
        assert_eq!(row["why"], "the prompt was played with a gap", "{row}");
        assert_eq!(row["prompt"], 1, "{row}");
        row["offered_again"].clone()
    };
    assert_eq!(gapped(&mut walk, 10 * S, 1), json!(true));
    assert_eq!(gapped(&mut walk, 20 * S, 2), json!(true));
    assert_eq!(walk.kept().near_call_prompts, 0);
    // The cut prompts' own re-offers are still there for a person over one.
    assert_eq!(call(&mut walk, 30 * S, 22.0, 3)["prompt"], 1);
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for turn in 1..=3 {
        gapped(&mut walk, turn * 10 * S, turn);
    }
    settle(&mut walk, 40 * S);
    assert_eq!(outcome(&walk), Some(Outcome::NotAvailable));
    assert_eq!(walk.kept().near_call_prompts, 0);
}

/// lamp-29e7's re-test, 29 Oct 09:36:27: prompt 3 was said through with a
/// gap and no try window opened, so the two calls said after it went to the
/// chat ("answered as a call"), and the model counted them and led a step
/// of its own. A gapped prompt was heard: its window opens, and a call in it
/// is a try like one after a whole prompt.
#[test]
fn a_call_after_a_prompt_said_with_a_gap_is_a_try() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play_as(&mut walk, 10 * S, 1_760_000_010_000, 1, Delivery::Gapped);
    room(&mut walk, &prompt, 2_400, 22.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    let row = judge(&mut walk, &prompt);
    assert_eq!(row["accepted"], true, "{row}");
    assert_eq!(row["prompt"], 1, "{row}");
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert_eq!(walk.desired.near_call_tries.len(), 1);
}

/// The tester on lamp-29e7, 28 October (#3702): the lamp never said what
/// to say or how many calls it wanted, so a bare "Lamp" four times felt like
/// being asked over and over. The first prompt names the phrase and says it
/// asks a few times; after an accepted call the next prompt is "Got it. Say
/// 'Hey Lamp' once more."; after a call not caught, "I didn't catch that. Say 'Hey Lamp'
/// again, from your seat.", never the first prompt again. A first prompt cut before any try
/// was judged says the first line again.
#[test]
fn each_call_prompt_answers_the_last_try_and_only_the_first_explains() {
    assert!(NEAR_FIRST.contains("start with 'Hey Lamp'"), "{NEAR_FIRST}");
    assert!(
        NEAR_AGAIN.contains("\"Got it. Say 'Hey Lamp' once more.\""),
        "{NEAR_AGAIN}"
    );
    assert!(
        NEAR_MISSED.contains("\"I didn't catch that. Try once more when I stop talking.\""),
        "{NEAR_MISSED}"
    );
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let boot = BootId::new([3; 16]).unwrap();
    // Cut before any try: the first line again.
    let token = offer(&mut walk, 10 * S);
    assert_eq!(take(&mut walk, token, 10 * S), NEAR_FIRST);
    assert!(walk.bind_invitation(token, boot, 1));
    walk.invitation_finished(boot, 1, Delivery::Cut, 10 * S);
    walk.drain_storage_for_test(10 * S);
    let prompt = play(&mut walk, 20 * S, 1_760_000_020_000, 2);
    assert_eq!(
        prompt.words, NEAR_FIRST,
        "the cut first prompt, offered again"
    );
    // Its own last word heard as the name: not caught.
    room(&mut walk, &prompt, 300, 20.0);
    over(&mut walk, &prompt, 300, 200, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
    let prompt = play(&mut walk, 40 * S, 1_760_000_040_000, 3);
    assert_eq!(prompt.words, NEAR_MISSED);
    room(&mut walk, &prompt, 2_400, 22.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["accepted"], true);
    let prompt = play(&mut walk, 60 * S, 1_760_000_060_000, 4);
    assert_eq!(prompt.words, NEAR_AGAIN, "after an accepted call");
    // Nothing called: not caught.
    room(&mut walk, &prompt, 7_000, 2.0);
    assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    let prompt = play(&mut walk, 80 * S, 1_760_000_080_000, 5);
    assert_eq!(prompt.words, NEAR_MISSED, "after a refused try");
}

/// The words of the prompt after this one: offered and taken, not played.
fn next_words(walk: &mut Onboarding, at: u64) -> String {
    let token = offer(walk, at);
    take(walk, token, at)
}

/// The ways a real person gets the call wrong (#3702, the lead's merge
/// condition), each from the step's first prompt, with the line the lamp says
/// next. The walk sees only numbers: which phrase was said reaches it as the
/// name detector's hearing and score. "Hey Lamp" and "Hey, Lamp" are what
/// the detector is trained on (docs/name.md) and are heard at 0.98; a bare
/// "Lamp" is what it misses (#3923), here an unsure 0.80 and no hearing at
/// all. Loudness is mic1's rise over the room's quiet: quiet 4 dB (the
/// office calls on lamp-52e6, row 10, rose 3.9 dB), normal 22 dB (the
/// tests' seat calls, over the near rule's 18 dB default), loud 30 dB. A try
/// does not judge loudness: any heard call is "Got it. Say 'Hey Lamp' once more.", and
/// whether the calls make a bar is decided at the end (16 to 24 dB, spread
/// at most 10 dB).
#[test]
fn every_way_a_person_calls_gets_its_line() {
    // (what was said, the detector's score or none, rise, the next line)
    let cases = [
        ("Hey Lamp, quiet", Some(0.98), 4.0, NEAR_AGAIN),
        ("Hey Lamp, normal", Some(0.98), 22.0, NEAR_AGAIN),
        ("Hey Lamp, loud", Some(0.98), 30.0, NEAR_AGAIN),
        ("Hey, Lamp, quiet", Some(0.98), 4.0, NEAR_AGAIN),
        ("Hey, Lamp, normal", Some(0.98), 22.0, NEAR_AGAIN),
        ("Hey, Lamp, loud", Some(0.98), 30.0, NEAR_AGAIN),
        // At the step's own bar (`near::STEP_CALL_SCORE`, lamp-0c89, 9 Dec):
        // the detector heard the call.
        ("Lamp unsure, quiet", Some(0.80), 4.0, NEAR_AGAIN),
        ("Lamp unsure, normal", Some(0.80), 22.0, NEAR_AGAIN),
        ("Lamp unsure, loud", Some(0.80), 30.0, NEAR_AGAIN),
        ("Lamp less sure", Some(0.79), 22.0, NEAR_MISSED),
        ("Lamp unheard, quiet", None, 4.0, NEAR_MISSED),
        ("Lamp unheard, normal", None, 22.0, NEAR_MISSED),
        ("Lamp unheard, loud", None, 30.0, NEAR_MISSED),
        // A sentence without the name: the room rises, no name is heard.
        ("a sentence instead of the name", None, 22.0, NEAR_MISSED),
    ];
    for (said, score, rise_db, line) in cases {
        let store = Store::new(None);
        let mut walk = store.cycle(S);
        let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
        assert_eq!(prompt.words, NEAR_FIRST, "{said}");
        room(&mut walk, &prompt, 2_400, rise_db);
        if let Some(score) = score {
            name(&mut walk, &prompt, 2_000, score);
        }
        let judged = judge(&mut walk, &prompt);
        assert_eq!(judged["accepted"], line == NEAR_AGAIN, "{said}: {judged}");
        assert_eq!(next_words(&mut walk, 20 * S), line, "{said}: {judged}");
    }
}

/// A call said over the prompt cuts it: the same prompt is offered again
/// with the line it had, the first while no try was judged and "Got it.
/// Say 'Hey Lamp' once more." after an accepted call.
#[test]
fn a_call_over_the_prompt_is_asked_again_with_the_same_line() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let boot = BootId::new([3; 16]).unwrap();
    let cut = |walk: &mut Onboarding, at: u64, turn: u64| {
        let token = offer(walk, at);
        let words = take(walk, token, at);
        assert!(walk.bind_invitation(token, boot, turn));
        walk.invitation_finished(boot, turn, Delivery::Cut, at);
        walk.drain_storage_for_test(at);
        words
    };
    assert_eq!(cut(&mut walk, 10 * S, 1), NEAR_FIRST);
    assert_eq!(call(&mut walk, 20 * S, 22.0, 2)["accepted"], true);
    assert_eq!(cut(&mut walk, 40 * S, 3), NEAR_AGAIN);
    assert_eq!(next_words(&mut walk, 50 * S), NEAR_AGAIN);
}

/// A tick at `after_us` past the prompt's end, the Unix clock with it, and
/// `quiet_us` of quiet: the try judged then, if any.
fn tick_at(walk: &mut Onboarding, prompt: &Prompt, after_us: u64, quiet_us: u64) -> Option<Value> {
    let now = prompt.ended_us + after_us;
    set_clock(prompt.ended_ms + after_us / 1_000);
    walk.tick(now, quiet_us, true, false, face(), true);
    walk.drain_storage_for_test(now);
    walk.take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_near_try")
}

/// The Reviewer-lead's P3 on #4001: a call 1 s into the window was answered
/// about 6 s later, so the person didn't know it had worked. A call heard is
/// judged once its second of rise is in (1.3 s after it began, 0.7 s after
/// its final hearing), and the answer waits only half a second of quiet: the
/// next line is ready 0.7 s after the call was heard, not 5.7 s. A call over
/// the prompt's last word gets the same verdict as before, as soon.
#[test]
fn a_heard_call_is_answered_at_once_not_after_seven_seconds() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_000, 22.0);
    // Begun 1.6 s after the prompt's end, past its echo tail, its final
    // hearing at 2.2 s.
    name(&mut walk, &prompt, 1_600, 0.98);
    let heard_us = prompt.ended_us + 2_200_000;
    assert_eq!(tick_at(&mut walk, &prompt, 2_899_999, 500_000), None);
    let judged = tick_at(&mut walk, &prompt, 2_900_000, 500_000).expect("judged");
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["rise_db"].as_f64().unwrap() as f32, 22.0);
    // Not with less than half a second of quiet: the person may go on.
    let now = prompt.ended_us + 2_900_000;
    walk.tick(now, 499_999, true, false, face(), true);
    walk.drain_storage_for_test(now);
    assert!(walk.pending().invitations.is_empty());
    for _ in 0..2 {
        walk.tick(now, 500_000, true, false, face(), true);
        walk.drain_storage_for_test(now);
    }
    let pending = walk.pending();
    assert!(pending.invitations[0].ready, "{pending:?}");
    let token = pending.invitations[0].invitation;
    assert_eq!(take(&mut walk, token, now), NEAR_AGAIN);
    let latency_us = now - heard_us;
    eprintln!("how_you_sound: the answer is ready {latency_us} us after the call was heard");
    assert!(latency_us <= S, "{latency_us}");
    // Its answer played; its own last word heard as the name is no call:
    // judged at the window's end, a miss.
    let boot = BootId::new([3; 16]).unwrap();
    assert!(walk.bind_invitation(token, boot, 2));
    set_clock(1_760_000_030_000);
    walk.invitation_finished(boot, 2, Delivery::Whole, 30 * S);
    let prompt = Prompt {
        token,
        words: NEAR_AGAIN.into(),
        ended_us: 30 * S,
        ended_ms: 1_760_000_030_000,
    };
    room(&mut walk, &prompt, 300, 20.0);
    over(&mut walk, &prompt, 300, 200, 0.98);
    let late = super::near::HIT_LATE_MS * 1_000;
    assert_eq!(tick_at(&mut walk, &prompt, 7_299_999 + late, 500_000), None);
    let judged = tick_at(&mut walk, &prompt, 7_300_000 + late, 500_000).expect("judged");
    assert_eq!(judged["why"], "the name wasn't heard", "{judged}");
    assert_eq!(next_words(&mut walk, 38 * S), NEAR_MISSED);
}

/// Nothing heard: the try is judged as before, at the window's end, its rise
/// window and the delivery grace (7.3 s), and answered with a miss.
#[test]
fn with_nothing_heard_the_try_is_judged_at_seven_seconds() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 7_000, 2.0);
    // And the wait for a detector's late word (lamp-0c89, 9 Dec 14:20).
    let late = super::near::HIT_LATE_MS * 1_000;
    assert_eq!(
        tick_at(&mut walk, &prompt, 7_299_999 + late, START_QUIET_US),
        None
    );
    let judged = tick_at(&mut walk, &prompt, 7_300_000 + late, START_QUIET_US).expect("judged");
    assert_eq!(judged["why"], "the name wasn't heard", "{judged}");
    assert_eq!(next_words(&mut walk, 20 * S), NEAR_MISSED);
}

/// lamp-0c89, 9 Dec 14:20: the detector's "heard at 0.91" reached the bus in
/// the very second the try was judged unheard. With nothing heard yet, the
/// try waits `near::HIT_LATE_MS` more, and a late hearing in its window is
/// its call.
#[test]
fn a_detector_hit_that_comes_late_is_still_the_call() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 21.0);
    assert_eq!(tick_at(&mut walk, &prompt, 7_300_000, START_QUIET_US), None);
    name(&mut walk, &prompt, 2_000, 0.91);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["heard_by"], "name", "{judged}");
}

/// The Reviewer-lead's P2 on #4001: an accepted call, then the person leaves
/// and comes back, or the step is paused: the next prompt names the phrase
/// and the count again, never "Got it. Say 'Hey Lamp' once more." for a call long past.
#[test]
fn after_an_absence_or_a_pause_the_prompt_names_the_phrase_again() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    assert_eq!(call(&mut walk, 10 * S, 22.0, 1)["accepted"], true);
    nobody(&mut walk, 20 * S + GONE_US);
    assert_eq!(
        next_words(&mut walk, 60 * S),
        NEAR_FIRST,
        "after an absence"
    );
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    assert_eq!(call(&mut walk, 10 * S, 22.0, 1)["accepted"], true);
    // A pause or a mute, as the walk takes it: everything in flight dropped.
    walk.invalidate_near();
    assert_eq!(next_words(&mut walk, 30 * S), NEAR_FIRST, "after a pause");
}

/// An older skill file without `near_missed` answers a miss with the first
/// line, never "Got it. Say 'Hey Lamp' once more." (the Reviewer-lead's P3 on #4001).
#[test]
fn without_a_missed_line_a_miss_says_the_first_line() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let mut definition = (*walk.definition).clone();
    definition.words.near_missed = None;
    walk.definition = std::sync::Arc::new(definition);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 22.0);
    assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    assert_eq!(next_words(&mut walk, 20 * S), NEAR_FIRST);
}

/// The voice holds its reply to the name heard from the prompt's end to 7 s
/// on: with the lamp silent after the name, the call in it is accepted.
/// Before the prompt has played whole, before the name is heard, for what is
/// said after the call ("skip that"), past the window and once the try is
/// judged, nothing is held.
#[test]
fn the_reply_is_held_only_in_the_try_window_and_the_held_call_counts() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    assert!(!walk.near_holds_reply(10 * S, 10 * S));
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    let call = prompt.ended_us + 2 * S;
    assert!(!walk.near_holds_reply(call, call));
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    assert!(!walk.near_holds_reply(call, prompt.ended_us - 1));
    for after in [2 * S, 7 * S] {
        assert!(
            walk.near_holds_reply(call, prompt.ended_us + after),
            "{after}"
        );
    }
    // The detector is sure of speech a moment after the name began.
    assert!(walk.near_holds_reply(call + 500_000, call + S));
    assert!(!walk.near_holds_reply(call + 500_001, call + S));
    assert!(!walk.near_holds_reply(call, prompt.ended_us + 7 * S + 1));
    assert_eq!(judge(&mut walk, &prompt)["accepted"], true);
    assert!(!walk.near_holds_reply(call, prompt.ended_us + 3 * S));
}

/// Without a Controls receipt source privacy is `not_available` (Third on
/// #1802), and this step is offered next rather than waiting on it.
#[test]
fn the_step_follows_privacy_that_is_not_available() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    walk.set_privacy_context(
        privacy::Epoch {
            device_boot: "device-boot".into(),
            clock_id: "clock".into(),
        },
        false,
        None,
        Some("on its base"),
    );
    for _ in 0..3 {
        walk.drain_storage_for_test(S);
        walk.tick(S, START_QUIET_US, true, false, face(), true);
    }
    assert_eq!(walk.kept().steps["privacy"].outcome, Outcome::NotAvailable);
    assert_eq!(walk.led.as_ref().unwrap().step, Step::HowYouSound);
    let pending = walk.pending();
    assert_eq!(
        pending.invitations[0].step,
        lamp_msgs::OnboardingStep::HowYouSound,
        "{pending:?}"
    );
}

#[test]
fn a_clock_jump_or_a_source_restart_spoils_the_try() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    // The Unix clock stepped 5 s while the monotonic one ran 7.3 s.
    let now = prompt.ended_us + 7 * S + 300_000;
    set_clock(prompt.ended_ms + 12_300);
    walk.tick(now, START_QUIET_US, true, false, face(), true);
    let rows = walk.take_records();
    let judged = rows
        .iter()
        .rfind(|row| row["kind"] == "onboarding_near_try")
        .unwrap();
    assert_eq!(judged["why"], "the clock jumped");
    walk.drain_storage_for_test(now);
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_400, 21.0);
    walk.near_seen(Seen::Restart);
    name(&mut walk, &prompt, 2_000, 0.98);
    assert_eq!(judge(&mut walk, &prompt)["why"], "a source began again");
    assert!(walk.kept().near_call_tries.is_empty());
}

#[test]
fn invalid_scores_and_levels_are_refused_before_they_reach_a_try() {
    for score in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.01, -0.1] {
        assert_eq!(
            Seen::hearing(10_000, &NameHeard { score, ago_ms: 100 }),
            Seen::Invalid,
            "{score}"
        );
    }
    // An age before the epoch or far longer than a name takes.
    assert_eq!(
        Seen::hearing(
            100,
            &NameHeard {
                score: 0.99,
                ago_ms: 200
            }
        ),
        Seen::Invalid
    );
    assert_eq!(
        Seen::hearing(
            100_000,
            &NameHeard {
                score: 0.99,
                ago_ms: 60_000
            }
        ),
        Seen::Invalid
    );
    for (level_db, floor_db) in [
        (f32::NAN, Some(FLOOR)),
        (f32::INFINITY, Some(FLOOR)),
        (5.0, Some(FLOOR)),
        (-30.0, Some(f32::NAN)),
    ] {
        assert_eq!(
            Seen::level(
                1,
                &RoomSound {
                    level_db,
                    floor_db,
                    own_voice: false
                }
            ),
            Seen::Invalid
        );
    }
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // A valid score under the bar is heard, and the try says so.
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.79);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false);
    assert!(judged["why"].as_str().unwrap().contains("under 0.95"));
    // An invalid message during the try spoils it, whatever else came.
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.99);
    walk.near_seen(Seen::hearing(
        prompt.ended_ms + 2_000,
        &NameHeard {
            score: f32::NAN,
            ago_ms: 10,
        },
    ));
    assert_eq!(judge(&mut walk, &prompt)["why"], "invalid evidence");
    assert!(walk.kept().near_call_tries.is_empty());
}

#[test]
fn persisted_samples_are_validated_on_load() {
    let good = || Progress {
        near_call_prompts: 3,
        near_call_tries: vec![
            lamp_near_call::Try {
                rise_db: 22.4,
                score: Some(0.98),
                heard_by: lamp_near_call::HeardBy::Name,
            };
            3
        ],
        ..Progress::default()
    };
    assert!(good().check().is_ok());
    let mut by_text = good();
    by_text.near_call_tries[1] = lamp_near_call::Try {
        rise_db: 23.0,
        score: None,
        heard_by: lamp_near_call::HeardBy::Text,
    };
    assert!(by_text.check().is_ok());
    let bad: [fn(&mut Progress); 9] = [
        |p| p.near_call_tries[0].rise_db = f32::NAN,
        // No score is only for a call heard by text (#3923), and text has none.
        |p| p.near_call_tries[0].score = None,
        |p| p.near_call_tries[0].heard_by = lamp_near_call::HeardBy::Text,
        |p| p.near_call_tries[0].rise_db = -1.0,
        |p| p.near_call_tries[0].score = Some(1.2),
        |p| p.near_call_tries[0].score = Some(0.9),
        |p| p.near_call_prompts = 6,
        |p| p.near_call_prompts = 2,
        // Done with no sentence and no accepted call (#4080: one call is
        // enough while teaching it).
        |p| {
            p.near_call_tries.clear();
            p.steps.insert(
                Step::HowYouSound.name().into(),
                Kept {
                    outcome: Outcome::Done,
                    at_unix_s: 1,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: None,
                },
            );
        },
    ];
    for (index, spoil) in bad.iter().enumerate() {
        let mut progress = good();
        spoil(&mut progress);
        assert!(progress.check().is_err(), "case {index}");
    }
    // A hand-edited file fails storage's load: nothing runs on it.
    let path = std::env::temp_dir().join(format!(
        "onboarding-near-load-{}",
        crate::process::boot_text(crate::process::new_boot().unwrap())
    ));
    std::fs::create_dir(&path).unwrap();
    std::fs::write(
        path.join("progress.json"),
        br#"{"steps":{},"near_call_prompts":3,"near_call_tries":[{"rise_db":22.0,"score":7.0}]}"#,
    )
    .unwrap();
    let mut owner = storage::ServiceStorage::start(storage::Paths {
        progress: path.join("progress.json"),
        checkpoint: path.join("privacy-pending.json"),
        mailbox: path.join("progress.json.told"),
        near_call: path.join("near-call.json"),
        room_sounds: path.join("room-sounds.json"),
        room_sounds_group: None,
        noticing_by_default: false,
    })
    .unwrap();
    let client = owner.client();
    let until = Instant::now() + Duration::from_secs(5);
    let state = loop {
        let state = client.snapshot().unwrap();
        if !state.busy {
            break state;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(state.failed.is_some() && state.progress.is_none());
    owner.finish(Duration::from_secs(2)).unwrap();
    let _ = std::fs::remove_dir_all(&path);
}

#[test]
fn too_few_calls_or_too_far_apart_keep_no_file_and_the_default() {
    // Nobody answers: three empty prompts can no longer reach three, and an
    // earlier bar is removed.
    let store = Store::new(None);
    std::fs::write(store.near_file(), b"{}").unwrap();
    let mut walk = store.cycle(S);
    for (turn, at) in [(1, 10 * S), (2, 30 * S), (3, 50 * S)] {
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
    }
    // No call tried: the name part says nothing (Seventh's P3 2 on #4192).
    assert!(settle(&mut walk, 70 * S).is_empty());
    assert_eq!(named(&walk), Some(Outcome::Failed));
    assert!(!store.near_file().exists());
    assert_eq!(walk.kept().near_call_prompts, 3);
    assert_eq!(lamp_near_call::read(&store.near_file()), None);
    // Three calls more than 10 dB apart: no bar either.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, rise) in [(1, 18.0), (2, 28.1), (3, 20.0)] {
        assert_eq!(call(&mut walk, turn * 20 * S, rise, turn)["accepted"], true);
    }
    // Calls were tried and refused: the name part's failure waits for the
    // step's end (the Reviewer-lead's P2 on #4269).
    assert!(settle(&mut walk, 80 * S).is_empty());
    assert_eq!(named(&walk), Some(Outcome::Failed));
    assert!(!store.near_file().exists());
}

#[test]
fn five_prompts_at_most() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, heard) in [(1, false), (2, true), (3, false), (4, true), (5, false)] {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        if heard {
            name(&mut walk, &prompt, 2_000, 0.98);
        }
        assert_eq!(judge(&mut walk, &prompt)["accepted"], heard);
    }
    settle(&mut walk, 120 * S);
    assert_eq!(walk.kept().near_call_prompts, 5);
    assert_eq!(walk.kept().near_call_tries.len(), 2);
    assert_eq!(named(&walk), Some(Outcome::Failed));
    assert!(
        walk.pending()
            .invitations
            .iter()
            .all(|invitation| invitation.attempt > 5)
    );
    assert!(!store.near_file().exists());
}

#[test]
fn absence_drops_the_prompt_or_try_and_asks_again_when_someone_is_back() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // Offered, never taken: nobody there for 30 s gives the prompt back.
    offer(&mut walk, 10 * S);
    assert_eq!(walk.desired.near_call_prompts, 1);
    nobody(&mut walk, 41 * S);
    assert!(walk.pending().invitations.is_empty());
    assert_eq!(walk.kept().near_call_prompts, 0);
    // Played, and nobody called: the try is judged without a hearing, and
    // evidence arriving after everyone left is not taken.
    let prompt = play(&mut walk, 50 * S, 1_760_000_050_000, 1);
    set_clock(prompt.ended_ms + 31_000);
    walk.tick(81 * S, START_QUIET_US, true, false, None, true);
    walk.drain_storage_for_test(81 * S);
    assert!(
        walk.take_records().iter().any(
            |row| row["kind"] == "onboarding_near_try" && row["why"] == "the name wasn't heard"
        )
    );
    nobody(&mut walk, 82 * S);
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    assert!(walk.near.seen().is_empty());
    walk.drain_storage_for_test(90 * S);
    assert!(walk.kept().near_call_tries.is_empty());
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert_eq!(outcome(&walk), None);
    // Back: asked again, the next prompt.
    let token = offer(&mut walk, 100 * S);
    assert_eq!(walk.pending().invitations[0].attempt, 2);
    assert_ne!(token, prompt.token);
}

#[test]
fn skip_and_redo_drop_late_evidence_and_keep_any_earlier_bar_on_skip() {
    let store = Store::new(None);
    std::fs::write(store.near_file(), b"earlier").unwrap();
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    report_skip(&walk);
    walk.drain_storage_for_test(11 * S);
    walk.tick(11 * S, START_QUIET_US, true, false, face(), true);
    walk.drain_storage_for_test(12 * S);
    walk.read_us = None;
    walk.drain_storage_for_test(12 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Skipped));
    // Late evidence and a late judgement change nothing.
    room(&mut walk, &prompt, 2_400, 21.0);
    name(&mut walk, &prompt, 2_000, 0.98);
    set_clock(prompt.ended_ms + 7_300);
    walk.tick(
        prompt.ended_us + 8 * S,
        START_QUIET_US,
        true,
        false,
        face(),
        true,
    );
    assert!(walk.kept().near_call_tries.is_empty());
    assert_eq!(std::fs::read(store.near_file()).unwrap(), b"earlier");
    // Redo forgets the walk, its prompts and its generation.
    let generation = walk.near.generation;
    walk.apply_mailbox("{\"redo\":true}\n", 20 * S);
    walk.drain_storage_for_test(20 * S);
    assert!(walk.kept().steps.is_empty());
    assert_eq!(walk.kept().near_call_prompts, 0);
    assert_eq!(walk.near.generation, 0);
    assert_ne!(generation, 0);
}

fn report_skip(walk: &Onboarding) {
    let call = ToolCall {
        id: "s".into(),
        name: STEP.into(),
        args: json!({"step":"how_you_sound","outcome":"skipped"}),
    };
    // The walk says the skip itself (#3769).
    let (answer, ok) = run(&walk.file, &call);
    assert!(ok && answer["ok"] == json!(true), "{answer}");
}

struct Release(Option<mpsc::SyncSender<()>>);
impl Drop for Release {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.try_send(());
        }
    }
}

#[test]
fn a_held_near_call_write_never_holds_the_loop_and_nothing_is_done_before_it() {
    let armed = Arc::new(AtomicBool::new(false));
    let gate = armed.clone();
    let (entered, seen) = mpsc::sync_channel(1);
    let (release, wait) = mpsc::sync_channel(1);
    let store = Store::new(Some(Box::new(move |_| {
        if gate.swap(false, Ordering::SeqCst) {
            let _ = entered.try_send(());
            wait.recv().map_err(io::Error::other)?;
        }
        Ok(())
    })));
    let release = Release(Some(release));
    let mut walk = store.cycle(S);
    for (turn, rise) in [(1, 22.4), (2, 25.0), (3, 23.1)] {
        assert_eq!(call(&mut walk, turn * 20 * S, rise, turn)["accepted"], true);
    }
    // The next submission is the bar's write: hold it on the worker.
    armed.store(true, Ordering::SeqCst);
    walk.read_us = Some(90 * S);
    walk.tick(90 * S, START_QUIET_US, true, false, face(), true);
    assert!(walk.near.writing());
    seen.recv_timeout(Duration::from_secs(2)).unwrap();
    let started = Instant::now();
    for offset in 0..1_000 {
        let now = 90 * S + offset * 1_000;
        walk.near_seen(Seen::Speaking {
            at_ms: 1,
            speaking: false,
        });
        assert_eq!(
            walk.tick(now, START_QUIET_US, true, false, face(), true),
            None
        );
        assert!(walk.pending().invitations.is_empty());
    }
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(outcome(&walk), None);
    assert_eq!(walk.owed, None);
    assert!(!store.near_file().exists());
    drop(release);
    assert_eq!(settle(&mut walk, 100 * S), [NEAR_DONE]);
    assert_eq!(named(&walk), Some(Outcome::Done));
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
}

// The sentence part (#1803, the first builder's ruling (a)).

/// Three accepted calls: the bar is kept and the sentence part begins.
fn past_the_name(walk: &mut Onboarding) {
    for (turn, rise) in [(1, 22.4), (2, 25.0), (3, 23.1)] {
        assert_eq!(call(walk, turn * 20 * S, rise, turn)["accepted"], true);
    }
    assert_eq!(settle(walk, 70 * S), [NEAR_DONE]);
    assert_eq!(named(walk), Some(Outcome::Done));
}

/// A sentence prompt asked and played whole at `at`: its words.
fn ask(walk: &mut Onboarding, at: u64, turn: u64) -> String {
    ask_as(walk, at, turn, Delivery::Whole)
}

/// [`ask`], its playback ended as `delivery`.
fn ask_as(walk: &mut Onboarding, at: u64, turn: u64, delivery: Delivery) -> String {
    let token = offer(walk, at);
    assert!(walk.pending().invitations[0].attempt > 5);
    let words = take(walk, token, at);
    let boot = BootId::new([3; 16]).unwrap();
    assert!(walk.bind_invitation(token, boot, turn));
    walk.invitation_finished(boot, turn, delivery, at);
    words
}

/// lamp-29e7's re-test (#3702): a sentence prompt said through with a gap
/// was heard, so a sentence after it is its try; with none, the prompt is
/// given back and spends nothing.
#[test]
fn a_sentence_after_a_prompt_said_with_a_gap_is_a_try() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    assert_eq!(
        ask_as(&mut walk, 80 * S, 4, Delivery::Gapped),
        SENTENCE_FIRST
    );
    let none = sentence_none(&mut walk, 80 * S);
    assert_eq!(none["why"], "the prompt was played with a gap", "{none}");
    assert_eq!(walk.kept().sentence_prompts, 0);
    assert_eq!(
        ask_as(&mut walk, 100 * S, 5, Delivery::Gapped),
        SENTENCE_FIRST
    );
    let judged = sentence(&mut walk, 100 * S, 3_000, 20.0, Some(9));
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(settle(&mut walk, 120 * S), [SENTENCE_DONE]);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
}

/// lamp-52e6, 30 Oct 08:22 (#3769): the sentence prompt went to the model
/// as a note, the model said its own small talk, and the prompt still
/// counted as played whole. Each sentence prompt is the walk's own line,
/// its exact words said by the route, never the model's. A prompt cut is offered again
/// with the same words and spends nothing; the try window opens only once
/// the prompt is played whole.
#[test]
fn the_sentence_prompts_are_the_walks_own_lines() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, rise) in [(1, 22.4), (2, 25.0), (3, 23.1)] {
        assert_eq!(call(&mut walk, turn * 20 * S, rise, turn)["accepted"], true);
    }
    assert_eq!(settle(&mut walk, 70 * S), [NEAR_DONE]);
    let boot = BootId::new([3; 16]).unwrap();
    // Cut: no window, offered again with the same words, nothing spent.
    let token = offer(&mut walk, 80 * S);
    let note = walk.take_invitation(token, 80 * S).unwrap();
    assert_eq!(note, own_line(SENTENCE_FIRST.into()));
    assert_eq!(
        own_words(&note),
        Some("Now say any sentence to me, the way you'd talk to me.")
    );
    assert!(walk.bind_invitation(token, boot, 4));
    walk.invitation_finished(boot, 4, Delivery::Cut, 80 * S);
    walk.drain_storage_for_test(80 * S);
    assert!(!walk.sentence_window(81 * S));
    let cut = walk
        .take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_sentence_try")
        .unwrap();
    assert_eq!(cut["offered_again"], true, "{cut}");
    assert_eq!(walk.kept().sentence_prompts, 0);
    // Whole: its window opens, and a sentence in it ends the step done.
    let token = offer(&mut walk, 90 * S);
    assert_eq!(
        walk.take_invitation(token, 90 * S).unwrap(),
        own_line(SENTENCE_FIRST.into())
    );
    assert!(!walk.sentence_window(90 * S));
    assert!(walk.bind_invitation(token, boot, 5));
    walk.invitation_finished(boot, 5, Delivery::Whole, 90 * S);
    assert!(walk.sentence_window(91 * S));
    assert_eq!(
        sentence(&mut walk, 90 * S, 3_000, 20.0, Some(9))["accepted"],
        true
    );
    assert_eq!(settle(&mut walk, 110 * S), [SENTENCE_DONE]);
    assert_eq!(walk.kept().sentence_prompts, 1);
}

/// A line ended 4 s after the prompt, its words back, and the try judged.
fn sentence(
    walk: &mut Onboarding,
    at: u64,
    speech_ms: u64,
    rise_db: f32,
    words: Option<usize>,
) -> Value {
    walk.sentence_line(speech_ms, Some(rise_db), at + 4 * S);
    if let Some(words) = words {
        walk.sentence_words(words);
    }
    for now in [at + 5 * S, at + 18 * S + 1] {
        walk.tick(now, START_QUIET_US, true, false, face(), true);
        walk.drain_storage_for_test(now);
    }
    walk.take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_sentence_try")
        .expect("a sentence try was judged")
}

#[test]
fn a_sentence_said_close_with_its_words_covering_it_ends_the_step_done_and_keeps_none_of_it() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    assert_eq!(ask(&mut walk, 80 * S, 4), SENTENCE_FIRST);
    // Its window holds no name try: the near-call gate stays shut, even for
    // a sentence that begins with the lamp's name, so the line goes on to its
    // words and its answer is held as the sentence's.
    assert!(walk.sentence_window(80 * S) && walk.sentence_window(95 * S));
    walk.near_seen(Seen::hearing(
        clock() + 1_600,
        &NameHeard {
            score: 0.98,
            ago_ms: 600,
        },
    ));
    assert!(!walk.sentence_window(95 * S + 1) && !walk.near_holds_reply(81 * S, 81 * S));
    let judged = sentence(&mut walk, 80 * S, 3_000, 20.0, Some(9));
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["words"], 9);
    assert_eq!(settle(&mut walk, 100 * S), [SENTENCE_DONE]);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert_eq!(walk.kept().sentence_prompts, 1);
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
    // Only counts are kept: the file has no field for the sentence.
    let kept: Value =
        serde_json::from_slice(&std::fs::read(store.path.join("progress.json")).unwrap()).unwrap();
    let mut fields: Vec<&String> = kept.as_object().unwrap().keys().collect();
    fields.sort();
    assert_eq!(
        fields,
        [
            "near_call_prompts",
            "near_call_tries",
            "order",
            "privacy_discard_pending",
            "privacy_invitation_tries",
            "sentence_prompts",
            "steps",
            "walk_id"
        ]
    );
}

#[test]
fn too_quiet_is_coached_a_little_louder_once_and_a_fragment_a_little_closer() {
    // Not said close: a line from farther off in a quiet room (up to 15.1
    // dB, under the calls' 22.4 less 3 and the 18 dB rule), "louder", then a
    // good sentence is done.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    ask(&mut walk, 80 * S, 4);
    let judged = sentence(&mut walk, 80 * S, 3_000, 15.1, Some(9));
    assert_eq!(
        (judged["accepted"].clone(), judged["short"].clone()),
        (json!(false), json!("level"))
    );
    assert_eq!(outcome(&walk), None);
    assert_eq!(ask(&mut walk, 110 * S, 5), SENTENCE_LOUDER);
    assert_eq!(
        sentence(&mut walk, 110 * S, 2_500, 20.0, Some(6))["accepted"],
        true
    );
    assert_eq!(settle(&mut walk, 130 * S), [SENTENCE_DONE]);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    // A fragment: one word for 4 s of speech, "closer", then failed with
    // the one coaching spent; the name part's bar stands.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    ask(&mut walk, 80 * S, 4);
    assert_eq!(
        sentence(&mut walk, 80 * S, 4_000, 20.0, Some(1))["short"],
        "coverage"
    );
    assert_eq!(ask(&mut walk, 110 * S, 5), SENTENCE_CLOSER);
    // Words that never came back fall short the same way.
    assert_eq!(
        sentence(&mut walk, 110 * S, 4_000, 20.0, None)["short"],
        "coverage"
    );
    assert_eq!(settle(&mut walk, 140 * S), [SENTENCE_FAILED]);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
    assert!(walk.pending().invitations.is_empty());
    assert_eq!(walk.kept().sentence_prompts, 2);
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
}

/// lamp-52e6, row 10, in an office: the calls from the seat rose 3.9 dB
/// over the room's loud quiet, and a normal sentence (8 words in 1.95 s)
/// fell short of the 18 dB rule. The bar is the person's own calls less
/// 3 dB, never under 3 dB: their sentence passes there, a far, quiet line
/// does not.
#[test]
fn in_a_loud_room_the_sentence_is_judged_against_the_persons_own_calls() {
    for (rise_db, accepted) in [(4.2, true), (3.0, true), (2.9, false)] {
        let store = Store::new(None);
        let mut walk = store.cycle(S);
        for (turn, rise) in [(1, 3.9), (2, 5.2), (3, 4.4)] {
            assert_eq!(call(&mut walk, turn * 20 * S, rise, turn)["accepted"], true);
        }
        assert_eq!(settle(&mut walk, 70 * S), [NEAR_DONE]);
        ask(&mut walk, 80 * S, 4);
        let judged = sentence(&mut walk, 80 * S, 1_950, rise_db, Some(8));
        assert_eq!(judged["accepted"], accepted, "{judged}");
        assert_eq!(judged["bar_db"].as_f64().unwrap() as f32, 3.0);
        if !accepted {
            assert_eq!(judged["short"], "level");
        }
    }
    // No line's rise known (no bus): never said close.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    ask(&mut walk, 80 * S, 4);
    walk.sentence_line(3_000, None, 84 * S);
    walk.sentence_words(9);
    walk.tick(85 * S, START_QUIET_US, true, false, face(), true);
    let judged = walk
        .take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_sentence_try")
        .unwrap();
    assert_eq!(judged["short"], "level");
    assert_eq!(judged["bar_db"].as_f64().unwrap() as f32, 18.0);
}

#[test]
fn the_step_is_the_sentences_whatever_the_name_part_came_to() {
    // Nobody called: no bar, and the sentence part still runs and decides.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for (turn, at) in [(1, 10 * S), (2, 30 * S), (3, 50 * S)] {
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        judge(&mut walk, &prompt);
    }
    // The name part says nothing mid-step (Seventh's P3 2 on #4192).
    assert!(settle(&mut walk, 70 * S).is_empty());
    assert_eq!(named(&walk), Some(Outcome::Failed));
    ask(&mut walk, 80 * S, 4);
    // Nothing said in the window: "louder".
    let judged = sentence_none(&mut walk, 80 * S);
    assert_eq!(judged["short"], "level");
    ask(&mut walk, 110 * S, 5);
    assert_eq!(
        sentence(&mut walk, 110 * S, 2_000, 20.0, Some(5))["accepted"],
        true
    );
    // Done by its sentence, the step still says the call wasn't learned
    // (the Reviewer-lead's P2 on #4269).
    assert_eq!(settle(&mut walk, 130 * S), [SENTENCE_DONE, NEAR_FAILED]);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert!(!store.near_file().exists());
    // A kept "done" needs its sentence asked.
    let mut progress = walk.kept().clone();
    assert!(progress.check().is_ok());
    progress.sentence_prompts = 0;
    assert!(progress.check().is_err());
    progress.sentence_prompts = 3;
    assert!(progress.check().is_err());
}

/// lamp-52e6, 27 October (#3504): the person at the seat answered every
/// name prompt as the lamp finished, and lamp-name heard "Lamp" four times
/// at 0.98 to 1.00. None could be measured (three over the prompt's last
/// word, one in its tail; the fifth prompt's call was missed), so the name
/// part made no bar. The sentence was then held to the near rule's 18 dB
/// call bar, which a sentence from the seat (9.2 dB on this lamp) never
/// reaches, and the whole step failed. Now each try says why in its record
/// (the journal line), with every name heard as ms from the prompt's end,
/// and with no call accepted the sentence's bar is 6 dB: the seat's
/// sentence passes, after an "okay" with no words that does not spend the
/// try. Twice as far, or the lamp's own voice (no rise), it is still short.
/// Since #5563 a third call heard and refused ends the name part: the
/// fourth and fifth prompts are never asked.
#[test]
fn calls_answered_at_the_prompts_end_leave_no_bar_and_the_seats_sentence_still_passes() {
    for (rise_db, accepted) in [(Some(9.2), true), (Some(4.5), false), (None, false)] {
        let store = Store::new(None);
        let mut walk = store.cycle(S);
        let mut whys = Vec::new();
        for (turn, at, score, early) in [
            (1, 10 * S, 0.98, true),
            (2, 30 * S, 1.0, true),
            (3, 50 * S, 0.99, true),
        ] {
            let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
            room(&mut walk, &prompt, 7_000, 2.0);
            if early {
                over(&mut walk, &prompt, 300, 150, score);
            } else {
                name(&mut walk, &prompt, 300, score);
            }
            let judged = judge(&mut walk, &prompt);
            assert_eq!(judged["accepted"], false, "{judged}");
            let heard = &judged["heard"][0];
            assert_eq!(
                heard[0].as_i64(),
                Some(if early { -300 } else { 300 }),
                "{judged}"
            );
            assert!((heard[1].as_f64().unwrap() as f32 - score).abs() < 1e-6);
            whys.push(judged["why"].as_str().unwrap().to_owned());
        }
        assert_eq!(
            whys,
            [
                "the name wasn't heard",
                "the name wasn't heard",
                "the name wasn't heard",
            ]
        );
        assert_eq!(walk.kept().near_call_prompts, 3);
        assert!(settle(&mut walk, 110 * S).is_empty());
        assert!(!store.near_file().exists());
        ask(&mut walk, 120 * S, 6);
        // "Okay": a line whose words came back none does not close the try.
        walk.sentence_line(600, Some(9.0), 122 * S);
        walk.sentence_words(0);
        walk.tick(123 * S, START_QUIET_US, true, false, face(), true);
        assert!(
            !walk
                .take_records()
                .iter()
                .any(|row| row["kind"] == "onboarding_sentence_try")
        );
        // Then the sentence: 6 words in 2 s.
        walk.sentence_line(2_000, rise_db, 124 * S);
        walk.sentence_words(6);
        walk.tick(125 * S, START_QUIET_US, true, false, face(), true);
        let judged = walk
            .take_records()
            .into_iter()
            .rfind(|row| row["kind"] == "onboarding_sentence_try")
            .expect("judged");
        assert_eq!(judged["accepted"], accepted, "{judged}");
        assert_eq!(judged["bar_db"].as_f64().unwrap() as f32, 6.0);
        if accepted {
            assert_eq!(settle(&mut walk, 130 * S), [SENTENCE_DONE, NEAR_FAILED]);
            assert_eq!(outcome(&walk), Some(Outcome::Done));
        } else {
            assert_eq!(judged["short"], "level");
        }
    }
}

/// The window and the words' wait pass with no line.
fn sentence_none(walk: &mut Onboarding, at: u64) -> Value {
    walk.tick(at + 18 * S - 1, START_QUIET_US, true, false, face(), true);
    assert!(
        !walk
            .take_records()
            .iter()
            .any(|row| row["kind"] == "onboarding_sentence_try"),
        "judged before the window and the wait passed"
    );
    walk.tick(at + 18 * S, START_QUIET_US, true, false, face(), true);
    walk.drain_storage_for_test(at + 18 * S);
    walk.take_records()
        .into_iter()
        .rfind(|row| row["kind"] == "onboarding_sentence_try")
        .expect("judged")
}

#[test]
fn late_lines_skip_redo_and_a_new_cycle_in_the_sentence_part() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    ask(&mut walk, 80 * S, 4);
    // A line ending past the window is not the sentence.
    walk.sentence_line(3_000, Some(20.0), 96 * S);
    walk.sentence_words(9);
    assert_eq!(sentence_none(&mut walk, 80 * S)["short"], "level");
    // A new voice cycle keeps the prompt spent and the bar is kept again;
    // what fell short is not known, so the next prompt only asks again.
    drop(walk);
    let mut walk = store.cycle(100 * S);
    assert_eq!(settle(&mut walk, 100 * S), [NEAR_DONE]);
    let token = offer(&mut walk, 110 * S);
    assert_eq!(take(&mut walk, token, 110 * S), SENTENCE_AGAIN);
    // Heard (its first audio played) and never judged: with both prompts
    // spent the step fails. One never heard is owed again (#3754).
    let boot = BootId::new([3; 16]).unwrap();
    assert!(walk.bind_invitation(token, boot, 5));
    walk.invitation_sounded(boot, 5);
    walk.drain_storage_for_test(110 * S);
    drop(walk);
    let mut walk = store.cycle(120 * S);
    assert_eq!(settle(&mut walk, 120 * S), [NEAR_DONE, SENTENCE_FAILED]);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
    // Redo forgets the sentence's prompts too.
    walk.apply_mailbox("{\"redo\":true}\n", 130 * S);
    walk.drain_storage_for_test(130 * S);
    assert_eq!(walk.kept().sentence_prompts, 0);
    // A skip in the sentence part ends the step skipped; its late line and
    // words change nothing.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    past_the_name(&mut walk);
    ask(&mut walk, 80 * S, 4);
    report_skip(&walk);
    walk.read_us = None;
    walk.drain_storage_for_test(81 * S);
    walk.tick(81 * S, START_QUIET_US, true, false, face(), true);
    walk.drain_storage_for_test(81 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Skipped));
    assert!(!walk.sentence_window(82 * S));
    walk.sentence_line(3_000, Some(20.0), 82 * S);
    walk.sentence_words(9);
    walk.tick(99 * S, START_QUIET_US, true, false, face(), true);
    assert!(
        !walk
            .take_records()
            .iter()
            .any(|row| row["kind"] == "onboarding_sentence_try")
    );
    assert_eq!(outcome(&walk), Some(Outcome::Skipped));
    assert_eq!(lamp_near_call::read(&store.near_file()), Some(19.4));
}

/// Seventh's P2 on #4192: a silent first walk leaves the name part failed in
/// this process, so a `later` re-offer of how_you_sound went straight to the
/// sentence. Offered again, it begins with the call part, with nothing of
/// the first walk's prompts, tries or answers.
#[test]
fn a_later_re_offer_of_how_you_sound_begins_with_the_call_part() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // Three silent prompts: the two left could never make three calls.
    for turn in 1..=3 {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    }
    // Nothing was called, so the name part ends saying nothing.
    let mut said = settle(&mut walk, 120 * S);
    assert_eq!(named(&walk), Some(Outcome::Failed));
    said.extend(settle(&mut walk, 121 * S));
    assert!(said.is_empty(), "{said:?}");
    // Its sentence part met with silence too: the step was left for later.
    walk.desired.steps.insert(
        Step::HowYouSound.name().into(),
        Kept {
            outcome: Outcome::Later,
            at_unix_s: 1,
            framing: None,
            offered_at_unix_s: None,
            later_offers: 0,
            ended_at_unix_ms: None,
        },
    );
    walk.begin_later_offer(Step::HowYouSound);
    assert_eq!(walk.desired.steps["how_you_sound"].later_offers, 1);
    assert_eq!(walk.near.named(), None);
    assert_eq!(walk.desired.near_call_prompts, 0);
    assert!(walk.desired.near_call_tries.is_empty());
    walk.desired.steps.remove(Step::HowYouSound.name());
    let first = play(&mut walk, 200 * S, 1_760_000_200_000, 6);
    assert!(
        first.words.contains("start with 'Hey Lamp'"),
        "{}",
        first.words
    );
    assert!(!first.words.contains("sentence"), "{}", first.words);
}

/// Seventh's P3 2 on #4192: a how_you_sound met with silence throughout
/// said the name part's failure ("I couldn't learn how you call me... redo
/// the setup") and then "we'll try that one later". With no call tried the
/// name part says nothing, and the step ends `later` with that one line.
#[test]
fn a_silent_how_you_sound_ends_later_with_one_line_and_no_failure() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    for turn in 1..=3 {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    }
    let mut said = settle(&mut walk, 70 * S);
    said.extend(settle(&mut walk, 71 * S));
    assert_eq!(named(&walk), Some(Outcome::Failed));
    for (at, turn) in [(80 * S, 4), (110 * S, 5)] {
        ask(&mut walk, at, turn);
        assert_eq!(sentence_none(&mut walk, at)["short"], "level");
    }
    said.extend(settle(&mut walk, 140 * S));
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert_eq!(said, [walk.definition.later_line()]);
}

/// Seventh's P3 3 on #4192: a call caught only by speech to text is a try,
/// as a hearing is. Refused, with nothing else heard and a silent sentence
/// part, the step was tried and ends `failed`, not `later`.
#[test]
fn a_refused_call_heard_only_as_text_then_silence_ends_failed() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    // Begun as the prompt ended: not measured, but someone called.
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 300, 21.0);
    assert!(by_text(&mut walk, &prompt, 0).is_some());
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false, "{judged}");
    assert_eq!(judged["heard"], json!([]), "{judged}");
    for turn in 2..=3 {
        let at = turn * 20 * S;
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 21.0);
        assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    }
    let mut said = settle(&mut walk, 70 * S);
    said.extend(settle(&mut walk, 71 * S));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(named(&walk), Some(Outcome::Failed));
    for (at, turn) in [(80 * S, 4), (110 * S, 5)] {
        ask(&mut walk, at, turn);
        sentence_none(&mut walk, at);
    }
    // At the step's end: the sentence's line, then the call's.
    assert_eq!(settle(&mut walk, 140 * S), [SENTENCE_FAILED, NEAR_FAILED]);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
}

/// An unspaced Japanese or Chinese sentence is counted by its characters, so
/// one said at a natural pace covers its speech as a spaced one does (#4866:
/// a natural Japanese sentence was refused twice for coverage). A bare "yes"
/// against the same speech is still a fragment, and English and Korean are
/// counted by their spaces as before.
#[test]
fn an_unspaced_japanese_or_chinese_sentence_covers_its_speech() {
    let covers =
        |said: &str, speech_ms| words_cover(crate::wait_words::words_in(said) as u64, speech_ms);
    for said in [
        "鍵は玄関の青い引き出しに入れてあります。",
        "钥匙放在门口那个蓝色的抽屉里了。",
        "열쇠는 현관 파란 서랍에 넣어 뒀어요.",
        "I left the keys in the blue drawer by the door.",
    ] {
        assert!(covers(said, 2_600), "{said:?}");
    }
    for said in ["はい。", "好的。", "네.", "Okay, sure."] {
        assert!(!covers(said, 2_600), "{said:?}");
    }
}

/// A prompt offered and handed to the model, whose turn never reached the
/// speaker: what lamp-06c1 saw on 30 Oct (#3754), prompt 2 handed over and
/// `say: dropped (runtime_failed)` as the whole voice exited.
fn hand_over(walk: &mut Onboarding, at: u64, turn: u64) -> u64 {
    let token = offer(walk, at);
    let attempt = walk.pending().invitations[0].attempt;
    take(walk, token, at);
    assert!(walk.bind_invitation(token, BootId::new([3; 16]).unwrap(), turn));
    walk.drain_storage_for_test(at);
    attempt
}

/// lamp-06c1, 30 Oct 04:42 (#3754): the voice exited between prompt 2's
/// offer and its first audio, and the next voice found it counted, so the
/// name part asked prompt 3 with one try made and failed a prompt early.
/// A prompt counts only once its invitation was heard: after a whole
/// restart before then, the count is where it was and the same prompt is
/// asked again. The sentence part's prompts are kept the same way.
#[test]
fn a_restart_before_a_prompts_first_audio_leaves_that_prompt_owed() {
    let mut store = Store::new(None);
    let mut walk = store.cycle(S);
    assert_eq!(call(&mut walk, 10 * S, 22.4, 1)["accepted"], true);
    assert_eq!(hand_over(&mut walk, 30 * S, 2), 2);
    // Committed before it was published, as before, and marked unheard.
    assert_eq!(walk.kept().near_call_prompts, 2);
    assert_eq!(store.on_disk()["near_call_unheard"], 2);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(40 * S);
    walk.drain_storage_for_test(40 * S);
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert_eq!(walk.kept().near_call_tries.len(), 1);
    assert_eq!(store.on_disk()["near_call_prompts"], 1);
    assert!(store.on_disk().get("near_call_unheard").is_none());
    // Asked again with its own number, and a try in it counts.
    assert_eq!(call(&mut walk, 50 * S, 25.0, 3)["prompt"], 2);
    assert_eq!(walk.kept().near_call_prompts, 2);
    assert_eq!(walk.kept().near_call_tries.len(), 2);
    // The sentence part: its first prompt handed over, never heard.
    assert_eq!(call(&mut walk, 70 * S, 23.1, 4)["accepted"], true);
    assert_eq!(settle(&mut walk, 90 * S), [NEAR_DONE]);
    assert_eq!(hand_over(&mut walk, 100 * S, 5), 6);
    assert_eq!(walk.kept().sentence_prompts, 1);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(110 * S);
    // Given back as the voice started; the step offers it again at once.
    assert_eq!(settle(&mut walk, 110 * S), [NEAR_DONE]);
    let token = offer(&mut walk, 120 * S);
    assert_eq!(walk.pending().invitations[0].attempt, 6);
    assert_eq!(walk.kept().sentence_prompts, 1);
    assert_eq!(take(&mut walk, token, 120 * S), SENTENCE_FIRST);
}

/// An invitation that itself stops the voice (Fourth's P2 on #4446) must
/// not loop: a prompt is given back at most once per part per setup/redo,
/// so the second restart before first audio on the same prompt leaves it
/// counted, as before #3754, and the step still ends. Both parts; a
/// `redo_step` makes a give-back available again.
#[test]
fn a_second_restart_before_first_audio_counts_the_prompt() {
    let mut store = Store::new(None);
    let mut walk = store.cycle(S);
    // The name part's first prompt, handed over and never heard, twice.
    assert_eq!(hand_over(&mut walk, 10 * S, 1), 1);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(20 * S);
    walk.drain_storage_for_test(20 * S);
    assert_eq!(walk.kept().near_call_prompts, 0);
    assert_eq!(store.on_disk()["near_call_given_back"], true);
    assert_eq!(hand_over(&mut walk, 30 * S, 2), 1);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(40 * S);
    walk.drain_storage_for_test(40 * S);
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert!(store.on_disk().get("near_call_unheard").is_none());
    offer(&mut walk, 50 * S);
    assert_eq!(walk.pending().invitations[0].attempt, 2);
    // A redo of the step: the once-only marks go with its counts.
    walk.apply_mailbox("{\"redo_step\":\"how_you_sound\"}\n", 60 * S);
    walk.drain_storage_for_test(60 * S);
    assert!(store.on_disk().get("near_call_given_back").is_none());
    assert_eq!(walk.kept().near_call_prompts, 0);
    assert_eq!(hand_over(&mut walk, 70 * S, 3), 1);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(80 * S);
    walk.drain_storage_for_test(80 * S);
    assert_eq!(walk.kept().near_call_prompts, 0);
}

/// [`a_second_restart_before_first_audio_counts_the_prompt`], for the
/// sentence part: its once-only mark is its own.
#[test]
fn a_second_restart_before_a_sentence_prompts_first_audio_counts_it() {
    let mut store = Store::new(None);
    let mut walk = store.cycle(S);
    for (at, turn) in [(10 * S, 1), (30 * S, 2), (50 * S, 3)] {
        assert_eq!(call(&mut walk, at, 23.1, turn)["accepted"], true);
    }
    assert_eq!(settle(&mut walk, 70 * S), [NEAR_DONE]);
    let first = hand_over(&mut walk, 80 * S, 4);
    assert_eq!(walk.kept().sentence_prompts, 1);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(90 * S);
    walk.drain_storage_for_test(90 * S);
    assert_eq!(walk.kept().sentence_prompts, 0);
    assert_eq!(store.on_disk()["sentence_given_back"], true);
    assert!(store.on_disk().get("near_call_given_back").is_none());
    assert_eq!(settle(&mut walk, 90 * S), [NEAR_DONE]);
    assert_eq!(hand_over(&mut walk, 100 * S, 5), first);
    drop(walk);
    store.restart();
    let mut walk = store.cycle(110 * S);
    walk.drain_storage_for_test(110 * S);
    assert_eq!(walk.kept().sentence_prompts, 1);
}

/// A prompt whose first audio played was heard: it counts, and stays
/// counted across a whole restart, whether its turn ended or not.
#[test]
fn a_prompt_whose_first_audio_played_stays_counted_across_a_restart() {
    let mut store = Store::new(None);
    let mut walk = store.cycle(S);
    let boot = BootId::new([3; 16]).unwrap();
    // Its first audio reached the speaker; the voice stopped mid-prompt.
    assert_eq!(hand_over(&mut walk, 10 * S, 1), 1);
    walk.invitation_sounded(boot, 1);
    walk.drain_storage_for_test(10 * S);
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert!(store.on_disk().get("near_call_unheard").is_none());
    drop(walk);
    store.restart();
    let mut walk = store.cycle(20 * S);
    walk.drain_storage_for_test(20 * S);
    assert_eq!(walk.kept().near_call_prompts, 1);
    // Only the bound turn's audio counts its prompt: another's does not.
    assert_eq!(hand_over(&mut walk, 30 * S, 2), 2);
    walk.invitation_sounded(boot, 7);
    walk.drain_storage_for_test(30 * S);
    assert_eq!(store.on_disk()["near_call_unheard"], 2);
    // Played whole, and the voice stopped before its try was judged: heard,
    // so still counted.
    set_clock(1_760_000_031_000);
    walk.invitation_finished(boot, 2, Delivery::Whole, 31 * S);
    walk.drain_storage_for_test(31 * S);
    assert!(store.on_disk().get("near_call_unheard").is_none());
    drop(walk);
    store.restart();
    let mut walk = store.cycle(70 * S);
    walk.drain_storage_for_test(70 * S);
    assert_eq!(walk.kept().near_call_prompts, 2);
    offer(&mut walk, 80 * S);
    assert_eq!(walk.pending().invitations[0].attempt, 3);
}

/// lamp-3e83 (#5563): a call's line with more than the name went to the
/// chat as a turn, and the chat's first round had not begun in time, so the
/// lamp said its thoughts were slow. That try is the provider's, not the
/// person's: its prompt is given back, none of the five is spent, and the
/// next prompt is not "I didn't catch that".
#[test]
fn a_try_whose_line_the_slow_provider_answered_is_not_a_miss() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 2_400, 21.0);
    walk.near_provider_slow(prompt.ended_us + 2 * S);
    // A line the slow provider answered waits for no late hearing.
    let judged = judge_at(&mut walk, &prompt, 7_300_000).expect("judged");
    assert_eq!(judged["accepted"], false, "{judged}");
    assert_eq!(judged["why"], "the provider was slow", "{judged}");
    assert_eq!(walk.kept().near_call_prompts, 0);
    assert_eq!(next_words(&mut walk, 20 * S), NEAR_FIRST);
    // A down line for a line begun after the try's window changes nothing.
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 7_000, 2.0);
    walk.near_provider_slow(prompt.ended_us + 8 * S);
    assert_eq!(judge(&mut walk, &prompt)["why"], "the name wasn't heard");
    assert_eq!(walk.kept().near_call_prompts, 1);
}

/// lamp-3e83 (#5563): the lamp heard "Hey Lamp" and still asked for it
/// again, more than five tries in all. A call heard surely but refused
/// (answered over the prompt's last word, the lamp speaking, no level) is
/// asked for again twice at most: a third ends the name part.
#[test]
fn a_heard_call_is_asked_for_again_twice_at_most() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    assert_eq!(call(&mut walk, 10 * S, 22.0, 1)["accepted"], true);
    for (turn, at) in [(2, 30 * S), (3, 50 * S), (4, 70 * S)] {
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 20.0);
        name(&mut walk, &prompt, 2_000, 0.98);
        name(&mut walk, &prompt, 4_000, 0.98);
        assert_eq!(
            judge(&mut walk, &prompt)["why"],
            "the name was heard more than once"
        );
    }
    settle(&mut walk, 90 * S);
    assert_eq!(named(&walk), Some(Outcome::Failed));
    assert!(
        walk.pending()
            .invitations
            .iter()
            .all(|invitation| invitation.attempt > lamp_near_call::MOST_PROMPTS as u64),
        "no call prompt after the third heard call refused"
    );
}

/// #4080: one accepted call ends the step, its line said, with no second
/// call asked, no bar and no sentence.
#[test]
fn one_accepted_call_ends_how_you_sound() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    assert_eq!(call(&mut walk, 10 * S, 22.4, 1)["accepted"], true);
    let notes = settle(&mut walk, 20 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert_eq!(notes, [NEAR_DONE]);
    assert_eq!(walk.pending().invitations.len(), 0);
    assert_eq!(walk.kept().near_call_prompts, 1);
}

/// #4080: a missed call gets exactly one reminder, then the walk moves on.
#[test]
fn a_missed_call_gets_one_remind_then_the_walk_moves_on() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    let miss = |walk: &mut Onboarding, at: u64, turn: u64| {
        let prompt = play(walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(walk, &prompt, 2_400, 22.0);
        // Heard, but not surely: a try, refused.
        name(walk, &prompt, 2_000, 0.3);
        let judged = judge(walk, &prompt);
        assert_eq!(judged["accepted"], false, "{judged}");
        prompt.words
    };
    assert_eq!(miss(&mut walk, 10 * S, 1), NEAR_FIRST);
    assert_eq!(miss(&mut walk, 30 * S, 2), NEAR_MISSED);
    let notes = settle(&mut walk, 50 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
    assert_eq!(notes, [NEAR_FAILED]);
    assert_eq!(walk.pending().invitations.len(), 0);
    assert_eq!(walk.kept().near_call_prompts, 2);
}

/// #4080, the lead's rule: no call heard gets one reminder, then the step
/// fails with its "redo the setup later" line and the walk moves on.
#[test]
fn no_call_heard_is_reminded_once_then_fails_and_the_walk_moves_on() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    let silent = |walk: &mut Onboarding, at: u64, turn: u64| {
        let prompt = play(walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(walk, &prompt, 2_400, 2.0);
        let judged = judge(walk, &prompt);
        assert_eq!(judged["accepted"], false, "{judged}");
        prompt.words
    };
    assert_eq!(silent(&mut walk, 10 * S, 1), NEAR_FIRST);
    assert_eq!(silent(&mut walk, 30 * S, 2), NEAR_MISSED);
    let notes = settle(&mut walk, 50 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
    assert_eq!(notes, [NEAR_FAILED]);
    assert_eq!(walk.pending().invitations.len(), 0);
}

/// [`room`] with the room's quiet not known (the ears reopened their
/// capture, lamp-0c89, 11 Dec).
fn room_no_floor(walk: &mut Onboarding, prompt: &Prompt, peak_ms: u64, rise_db: f32) {
    for after in (0..=7_000).step_by(100) {
        let level_db = FLOOR + if after == peak_ms { rise_db } else { 2.0 };
        walk.near_seen(Seen::level(
            prompt.ended_ms + after,
            &RoomSound {
                level_db,
                floor_db: None,
                own_voice: after <= 500,
            },
        ));
    }
}

/// lamp-0c89, 11 Dec: the name heard at 0.95 and more, every try refused
/// as the room's level not known. A quiet known before the try's history,
/// kept by the step, is the quiet of a level with none.
#[test]
fn a_quiet_known_before_the_tries_history_measures_its_call() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    let at = 10 * S;
    let ended_ms = 1_760_000_000_000 + at / 1_000;
    // Ten seconds before the prompt's end: well before its history.
    walk.near_seen(Seen::level(
        ended_ms - 10_000,
        &RoomSound {
            level_db: FLOOR + 1.0,
            floor_db: Some(FLOOR),
            own_voice: false,
        },
    ));
    let prompt = play(&mut walk, at, ended_ms, 1);
    room_no_floor(&mut walk, &prompt, 2_400, 22.4);
    name(&mut walk, &prompt, 2_000, 0.98);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
    assert_eq!(judged["rise_db"], json!(22.4_f32), "{judged}");
}

/// With no quiet known at all the try's record says which levels it held,
/// and the failed step tells the app why, in one word.
#[test]
fn no_quiet_known_is_recorded_with_its_levels_and_told_to_the_app() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    walk.desired.walk_id = Some(1);
    let miss = |walk: &mut Onboarding, at: u64, turn: u64| {
        let prompt = play(walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room_no_floor(walk, &prompt, 2_400, 22.0);
        name(walk, &prompt, 2_000, 0.98);
        let judged = judge(walk, &prompt);
        assert_eq!(judged["accepted"], false, "{judged}");
        judged
    };
    let judged = miss(&mut walk, 10 * S, 1);
    assert_eq!(judged["why"], "the room's level wasn't known", "{judged}");
    // 2.0..=3.0 s after the prompt: eleven, none the lamp's own, none
    // with the quiet known.
    assert_eq!(judged["levels_in_window"], 11, "{judged}");
    assert_eq!(judged["levels_own_voice"], 0, "{judged}");
    assert_eq!(judged["levels_no_floor"], 11, "{judged}");
    assert!(judged["levels_held"].as_u64().unwrap() >= 11, "{judged}");
    miss(&mut walk, 30 * S, 2);
    settle(&mut walk, 50 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Failed));
    let ended = walk.pending().steps_ended;
    let sound = ended
        .iter()
        .find(|end| end.step == Step::HowYouSound.name())
        .expect("told");
    assert_eq!(sound.outcome, "failed");
    assert_eq!(sound.why.as_deref(), Some("room_level_unknown"));
}

/// A call not heard fails the step as `not_heard`; a step done says no why.
#[test]
fn a_step_failed_unheard_says_not_heard_and_a_done_one_nothing() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    walk.desired.walk_id = Some(1);
    for (at, turn) in [(10 * S, 1), (30 * S, 2)] {
        let prompt = play(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        room(&mut walk, &prompt, 2_400, 2.0);
        judge(&mut walk, &prompt);
    }
    settle(&mut walk, 50 * S);
    let ended = walk.pending().steps_ended;
    let sound = ended
        .iter()
        .find(|end| end.step == Step::HowYouSound.name())
        .expect("told");
    assert_eq!(
        (sound.outcome.as_str(), sound.why.as_deref()),
        ("failed", Some("not_heard"))
    );
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    walk.desired.walk_id = Some(1);
    call(&mut walk, 10 * S, 22.4, 1);
    settle(&mut walk, 20 * S);
    let ended = walk.pending().steps_ended;
    let sound = ended
        .iter()
        .find(|end| end.step == Step::HowYouSound.name())
        .expect("told");
    assert_eq!(
        (sound.outcome.as_str(), sound.why.as_deref()),
        ("done", None)
    );
}

/// #4080: a skip asked for in the step ends it, said, and the walk moves on.
#[test]
fn a_skip_while_teaching_the_call_moves_the_walk_on() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    offer(&mut walk, 10 * S);
    report_skip(&walk);
    let notes = settle(&mut walk, 20 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Skipped));
    assert_eq!(notes, [HOW_YOU_SOUND_SKIPPED]);
    assert_eq!(walk.pending().invitations.len(), 0);
}

/// The Reviewer-lead's P2 on #5809: on the shipped order "how you sound"
/// is the last step, so its skip says its own line and then the walk's
/// closing line, never the skip alone.
#[test]
fn a_skip_of_the_last_step_still_ends_with_the_closing_line() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    walk.definition =
        Arc::new(skill::parse(include_str!("../../../../skills/onboarding/skill.toml")).unwrap());
    assert_eq!(walk.definition.order.last(), Some(&Step::HowYouSound));
    walk.finish(Step::Touch, Outcome::Done, None, S);
    walk.drain_storage_for_test(S);
    offer(&mut walk, 10 * S);
    report_skip(&walk);
    let notes = settle(&mut walk, 20 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Skipped));
    assert_eq!(notes, [HOW_YOU_SOUND_SKIPPED, skill::PREFERENCES_DONE]);
}

/// The walk on the shipped order, past touch: "how you sound" is its last
/// step, taught as shipped.
fn shipped_last(store: &Store) -> Onboarding {
    let mut walk = store.teaching(S);
    walk.definition =
        Arc::new(skill::parse(include_str!("../../../../skills/onboarding/skill.toml")).unwrap());
    assert_eq!(walk.definition.order.last(), Some(&Step::HowYouSound));
    walk.finish(Step::Touch, Outcome::Done, None, S);
    walk.drain_storage_for_test(S);
    walk.owed = None;
    walk.owed_after = None;
    walk
}

/// lamp-52e6, 9 Nov: a walk ending on "how you sound" done says its line,
/// then the walk's closing, with the owner's name when it knows it.
#[test]
fn a_walk_ending_on_how_you_sound_done_says_the_closing_after_its_line() {
    for (owner, closing) in [
        (None, skill::PREFERENCES_DONE.to_owned()),
        (
            Some("Walter"),
            in_language::with_name(skill::PREFERENCES_DONE, Some("Walter")),
        ),
    ] {
        let store = Store::new(None);
        let mut walk = shipped_last(&store);
        walk.desired.owner = owner.map(str::to_owned);
        assert_eq!(call(&mut walk, 10 * S, 22.4, 1)["accepted"], true);
        let mut notes = settle(&mut walk, 20 * S);
        notes.extend(settle(&mut walk, 30 * S));
        assert_eq!(outcome(&walk), Some(Outcome::Done));
        assert_eq!(notes, [NEAR_DONE.to_owned(), closing], "{owner:?}");
    }
}

/// The Reviewer-lead on #5809: with "how you sound" not available, the
/// walk's last offered step is touch, and its end says the closing.
#[test]
fn a_walk_without_how_you_sound_ends_with_the_closing_after_touch() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    walk.definition =
        Arc::new(skill::parse(include_str!("../../../../skills/onboarding/skill.toml")).unwrap());
    walk.set_near_available(false);
    walk.desired.owner = Some("Walter".into());
    walk.finish(Step::Touch, Outcome::Done, None, S);
    walk.drain_storage_for_test(S);
    let mut notes = settle(&mut walk, 10 * S);
    notes.extend(settle(&mut walk, 20 * S));
    assert_eq!(
        notes.last().map(String::as_str),
        Some(in_language::with_name(skill::PREFERENCES_DONE, Some("Walter")).as_str()),
        "{notes:?}"
    );
    assert_eq!(
        notes
            .iter()
            .filter(|note| note.contains("All done"))
            .count(),
        1,
        "{notes:?}"
    );
}

/// lamp-52e6, 9 Nov, scene B (a): the lamp's own "Hey Lamp" heard 1.1 s
/// after its prompt, at 0.96, with nobody speaking, is no call; a call
/// begun past the echo tail, at 2.5 s, is judged on its score.
#[test]
fn a_name_heard_in_the_prompts_echo_tail_is_never_a_call() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play(&mut walk, 10 * S, 1_760_000_010_000, 1);
    room(&mut walk, &prompt, 1_400, 22.0);
    name(&mut walk, &prompt, 1_100, 0.96);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false, "{judged}");
    let prompt = play(&mut walk, 30 * S, 1_760_000_030_000, 2);
    room(&mut walk, &prompt, 2_800, 22.0);
    name(&mut walk, &prompt, 2_500, 0.96);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], true, "{judged}");
}

/// lamp-52e6, 9 Nov, scene B (b): the lamp's own "Hey Lamp" heard over its
/// prompt, which played with a gap, is not a reason to play it again: the
/// next prompt is the miss's, never the same one offered again.
#[test]
fn the_lamps_own_name_over_a_gapped_prompt_does_not_replay_it() {
    let store = Store::new(None);
    let mut walk = store.cycle(S);
    let prompt = play_as(&mut walk, 10 * S, 1_760_000_010_000, 1, Delivery::Gapped);
    room(&mut walk, &prompt, 7_000, 2.0);
    over(&mut walk, &prompt, 300, 200, 0.997);
    let judged = judge(&mut walk, &prompt);
    assert_eq!(judged["accepted"], false, "{judged}");
    assert!(judged.get("offered_again").is_none(), "{judged}");
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert_eq!(next_words(&mut walk, 20 * S), NEAR_MISSED);
}

/// [`play`] for Call Lamp in the walk Lamp leads by voice: any line.
fn play_v2(walk: &mut Onboarding, now: u64, unix_ms: u64, turn: u64) -> Prompt {
    play_v2_as(walk, now, unix_ms, turn, Delivery::Whole)
}

fn play_v2_as(
    walk: &mut Onboarding,
    now: u64,
    unix_ms: u64,
    turn: u64,
    delivery: Delivery,
) -> Prompt {
    let token = offer(walk, now);
    let words = walk.take_invitation(token, now).unwrap();
    let boot = BootId::new([3; 16]).unwrap();
    assert!(walk.bind_invitation(token, boot, turn));
    walk.near_seen(Seen::Speaking {
        at_ms: unix_ms - 2_000,
        speaking: true,
    });
    set_clock(unix_ms);
    walk.invitation_finished(boot, turn, delivery, now);
    walk.near_seen(Seen::Speaking {
        at_ms: unix_ms + 20,
        speaking: false,
    });
    Prompt {
        token,
        words,
        ended_us: now,
        ended_ms: unix_ms,
    }
}

fn v2_cycle(store: &Store, now: u64) -> Onboarding {
    set_clock(1_760_000_000_000 + now / 1_000);
    // Configure v2 before the first storage load, as production does, so
    // migration creates the durable generation required by confirmed redo.
    let mut walk = Onboarding::with_storage(store.path.join("progress.json"), store.owner.client());
    walk.unix_clock = clock;
    walk.set_near_available(true);
    walk.counted = false;
    walk.set_walk_v2();
    walk.drain_storage_for_test(now);
    v2_prerequisites(&mut walk, now);
    walk
}

fn v2_prerequisites(walk: &mut Onboarding, now: u64) {
    // This isolated near-call fixture starts after required-face success. A
    // legacy who-you-are outcome alone is intentionally reopened by migration.
    walk.desired.walk_v2_name_decided = true;
    walk.desired.walk_v2_face_receipt = Some(BootId::new([77; 16]).unwrap());
    for step in [Step::WhereYouSit, Step::WhoYouAre, Step::Touch] {
        walk.desired
            .steps
            .entry(step.name().into())
            .or_insert(Kept {
                outcome: Outcome::Done,
                at_unix_s: 1,
                framing: None,
                offered_at_unix_s: None,
                later_offers: 0,
                ended_at_unix_ms: None,
            });
    }
    walk.save();
    walk.drain_storage_for_test(now);
    for at in [now, now + 2 * S, now + 4 * S] {
        settle(walk, at);
    }
}

fn v2_call(walk: &mut Onboarding, prompt: &Prompt, after_us: u64) -> Result<u64, &'static str> {
    let ended_us = prompt.ended_us + after_us + 400_000;
    set_clock(prompt.ended_ms + (after_us + 400_000) / 1_000);
    walk.near_text_call(prompt.ended_us + after_us, ended_us)
}

fn has_v2_line(notes: &[String], line: &str) -> bool {
    notes
        .iter()
        .any(|note| note.strip_prefix(OWN_MARK).unwrap_or(note) == line)
}

#[test]
fn v2_first_product_call_after_prompt_end_completes_without_calibrating() {
    let store = Store::new(None);
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    let prompt = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    assert_eq!(
        prompt.words.strip_prefix(OWN_MARK),
        Some(walk_v2::NEAR_FIRST)
    );
    // A level's own-voice tail is not product-call attribution. Neither a
    // measured rise nor a detector hit is needed after the whole prompt.
    walk.near_seen(Seen::level(
        prompt.ended_ms + 100,
        &RoomSound {
            level_db: FLOOR,
            floor_db: Some(FLOOR),
            own_voice: true,
        },
    ));
    assert!(v2_call(&mut walk, &prompt, 100_000).is_ok());
    assert!(walk.desired.walk_v2_call_accepted);
    assert!(!walk.committed.walk_v2_call_accepted);
    assert_eq!(outcome(&walk), None);
    assert!(v2_call(&mut walk, &prompt, 100_000).is_err(), "replay");
    let notes = settle(&mut walk, 21 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert!(has_v2_line(&notes, walk_v2::NEAR_DONE), "{notes:?}");
    assert!(walk.kept().walk_v2_call_accepted);
    assert!(walk.kept().near_call_tries.is_empty());
    assert_eq!(walk.kept().sentence_prompts, 0);
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
    assert!(!walk.near.writing());
}

#[test]
fn v2_three_complete_misses_finish_later_without_resetting_the_budget() {
    let store = Store::new(None);
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    for turn in 1..=3 {
        let at = turn * 20 * S;
        let prompt = play_v2(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        let expected = if turn == 1 {
            walk_v2::NEAR_FIRST
        } else {
            walk_v2::NEAR_RETRY
        };
        assert_eq!(prompt.words.strip_prefix(OWN_MARK), Some(expected));
        // Even a sure detector and a loud measured rise cannot pass v2.
        room(&mut walk, &prompt, 2_400, 24.0);
        name(&mut walk, &prompt, 2_000, 1.0);
        let row = judge(&mut walk, &prompt);
        assert_eq!(row["accepted"], false);
        assert_eq!(row["completed_window"], true);
    }
    let notes = settle(&mut walk, 70 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert!(has_v2_line(&notes, walk_v2::NEAR_FALLBACK), "{notes:?}");
    assert_eq!(walk.kept().near_call_prompts, 3);
    assert!(!walk.kept().walk_v2_call_accepted);
    assert!(walk.kept().near_call_tries.is_empty());
    assert_eq!(walk.kept().sentence_prompts, 0);
    for at in [80 * S, 120 * S, 300 * S] {
        walk.tick(at, START_QUIET_US, true, false, face(), true);
        walk.drain_storage_for_test(at);
        assert!(
            walk.pending()
                .invitations
                .iter()
                .all(|i| i.step != lamp_msgs::OnboardingStep::HowYouSound)
        );
    }
    assert_eq!(walk.kept().near_call_prompts, 3);
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
}

#[test]
fn v2_rejects_early_outside_and_overlapping_source_lines() {
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    let prompt = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    set_clock(prompt.ended_ms + 500);
    assert!(
        walk.near_text_call(prompt.ended_us - 1, prompt.ended_us + 400_000)
            .is_err()
    );
    assert!(
        walk.near_text_call(prompt.ended_us + 200_000, prompt.ended_us + 100_000)
            .is_err()
    );
    assert!(v2_call(&mut walk, &prompt, 6 * S).is_err());
    walk.near_seen(Seen::Speaking {
        at_ms: prompt.ended_ms + 150,
        speaking: true,
    });
    assert!(v2_call(&mut walk, &prompt, 100_000).is_err());
    assert!(!walk.desired.walk_v2_call_accepted);
    walk.invalidate_near();
    assert!(v2_call(&mut walk, &prompt, 100_000).is_err());
    assert!(walk.desired.near_call_tries.is_empty());
}

#[test]
fn v2_bare_name_and_commands_are_not_strict_product_call_evidence() {
    struct Switch;
    impl Drop for Switch {
        fn drop(&mut self) {
            walk_v2::set_on_for_test(false);
        }
    }
    walk_v2::set_on_for_test(true);
    let _switch = Switch;
    assert!(walk_v2::hey_lamp_first("Hey Lamp"));
    for text in ["Lamp", "Hey Lamp stop", "Hey Lamp pause", "the lamp", ""] {
        assert!(!walk_v2::hey_lamp_first(text), "{text}");
    }
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    let prompt = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    name(&mut walk, &prompt, 2_000, 1.0);
    assert_eq!(judge(&mut walk, &prompt)["accepted"], false);
    assert!(!walk.desired.walk_v2_call_accepted);
}

#[test]
fn v2_pause_revokes_the_old_window_without_touching_calibration() {
    let store = Store::new(None);
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    let old = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    walk.tick(20 * S + 200_000, 0, false, true, face(), true);
    assert!(v2_call(&mut walk, &old, 100_000).is_err());
    walk.drain_storage_for_test(21 * S);
    assert!(!walk.kept().walk_v2_call_accepted);
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
    // A resumed v2 ask again observes the app's announcement lead time.
    for at in [30 * S, 32 * S, 34 * S] {
        walk.tick(at, START_QUIET_US, true, false, face(), true);
        walk.drain_storage_for_test(at);
    }
    let fresh = play_v2(&mut walk, 40 * S, 1_760_000_040_000, 2);
    assert!(v2_call(&mut walk, &old, 100_000).is_err());
    assert!(v2_call(&mut walk, &fresh, 100_000).is_ok());
    settle(&mut walk, 41 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
}

#[test]
fn v2_miss_budget_and_old_calibration_survive_restart() {
    let mut store = Store::new(None);
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    for turn in 1..=2 {
        let at = turn * 20 * S;
        let prompt = play_v2(&mut walk, at, 1_760_000_000_000 + at / 1_000, turn);
        walk.near_judge(prompt.ended_us + 7 * S + 300_000);
        walk.drain_storage_for_test(prompt.ended_us + 8 * S);
    }
    assert_eq!(walk.kept().near_call_prompts, 2);
    drop(walk);
    store.restart();
    let mut walk = v2_cycle(&store, 100 * S);
    let prompt = play_v2(&mut walk, 120 * S, 1_760_000_120_000, 3);
    assert_eq!(
        prompt.words.strip_prefix(OWN_MARK),
        Some(walk_v2::NEAR_RETRY)
    );
    assert!(
        walk.near_text_call(20 * S + 100_000, 20 * S + 500_000)
            .is_err()
    );
    judge(&mut walk, &prompt);
    settle(&mut walk, 130 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert_eq!(walk.kept().near_call_prompts, 3);
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
}

#[test]
fn v2_accepted_progress_restores_without_another_call_or_bar_write() {
    let mut store = Store::new(None);
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    let prompt = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    assert!(v2_call(&mut walk, &prompt, 100_000).is_ok());
    walk.drain_storage_for_test(21 * S);
    assert!(walk.kept().walk_v2_call_accepted);
    assert_eq!(outcome(&walk), None);
    drop(walk);
    store.restart();
    let mut walk = v2_cycle(&store, 100 * S);
    // The resumed owner's first pass at each new time may only submit its
    // asynchronous mailbox read. Poll the settled owner again without opening
    // another read interval; no new call or invitation is supplied here.
    settle(&mut walk, 104 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert_eq!(walk.kept().near_call_prompts, 1);
    assert!(walk.kept().near_call_tries.is_empty());
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
}

#[test]
fn v2_incomplete_playback_retries_across_restart_without_spending_a_window() {
    for delivery in [Delivery::Cut, Delivery::Gapped, Delivery::Unsaid] {
        let mut store = Store::new(None);
        std::fs::write(store.near_file(), b"existing calibration").unwrap();
        let mut walk = v2_cycle(&store, S);
        let prompt = play_v2_as(&mut walk, 20 * S, 1_760_000_020_000, 1, delivery);
        assert!(v2_call(&mut walk, &prompt, 100_000).is_err());
        walk.drain_storage_for_test(21 * S);
        assert_eq!(walk.kept().near_call_prompts, 0);
        assert!(walk.kept().near_call_given_back);
        let row = walk
            .take_records()
            .into_iter()
            .find(|r| r["kind"] == "onboarding_near_try")
            .unwrap();
        assert_eq!(row["completed_window"], false);
        assert_eq!(row["offered_again"], true);
        drop(walk);
        store.restart();
        let mut walk = v2_cycle(&store, 100 * S);
        play_v2_as(&mut walk, 120 * S, 1_760_000_120_000, 2, delivery);
        walk.drain_storage_for_test(120 * S);
        assert_eq!(walk.kept().near_call_prompts, 0);
        assert_eq!(walk.kept().near_call_unheard, 0);
        settle(&mut walk, 121 * S);
        assert_eq!(outcome(&walk), None);
        // At the retry boundary the replacement may already be reserved;
        // that unheard reservation is not a spent listening window.
        assert_eq!(walk.kept().near_call_prompts, walk.kept().near_call_unheard);
        assert!(walk.kept().near_call_prompts <= 1);
        assert!(!walk.kept().walk_v2_call_accepted);
        assert_eq!(
            std::fs::read(store.near_file()).unwrap(),
            b"existing calibration"
        );
    }
}

#[test]
fn v2_success_waits_for_its_progress_ack_without_blocking_the_loop() {
    let armed = Arc::new(AtomicBool::new(false));
    let gate = armed.clone();
    let (entered, seen) = mpsc::sync_channel(1);
    let (release, wait) = mpsc::sync_channel(1);
    let store = Store::new(Some(Box::new(move |_| {
        if gate.swap(false, Ordering::SeqCst) {
            let _ = entered.try_send(());
            wait.recv().map_err(io::Error::other)?;
        }
        Ok(())
    })));
    let release = Release(Some(release));
    std::fs::write(store.near_file(), b"existing calibration").unwrap();
    let mut walk = v2_cycle(&store, S);
    let prompt = play_v2(&mut walk, 20 * S, 1_760_000_020_000, 1);
    walk.drain_storage_for_test(prompt.ended_us + 50_000);
    armed.store(true, Ordering::SeqCst);
    assert!(v2_call(&mut walk, &prompt, 100_000).is_ok());
    walk.tick(21 * S, START_QUIET_US, true, false, face(), true);
    seen.recv_timeout(Duration::from_secs(2)).unwrap();
    let started = Instant::now();
    for offset in 0..100 {
        walk.tick(
            21 * S + offset * 1_000,
            START_QUIET_US,
            true,
            false,
            face(),
            true,
        );
    }
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(outcome(&walk), None);
    assert!(!walk.committed.walk_v2_call_accepted);
    assert!(walk.owed.is_none());
    assert_eq!(
        std::fs::read(store.near_file()).unwrap(),
        b"existing calibration"
    );
    drop(release);
    let notes = settle(&mut walk, 22 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert!(has_v2_line(&notes, walk_v2::NEAR_DONE), "{notes:?}");
}

#[test]
fn switch_off_keeps_legacy_detector_call_behavior() {
    let store = Store::new(None);
    let mut walk = store.teaching(S);
    let prompt = play(&mut walk, 20 * S, 1_760_000_020_000, 1);
    room(&mut walk, &prompt, 2_400, 24.0);
    name(&mut walk, &prompt, 2_000, 1.0);
    assert_eq!(judge(&mut walk, &prompt)["accepted"], true);
    settle(&mut walk, 30 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Done));
    assert!(!walk.kept().walk_v2_call_accepted);
    assert_eq!(walk.kept().near_call_tries.len(), 1);
}

/// Mobile run 22: repeated dropped own asks must not mark Call Lamp unavailable.
#[test]
fn run_22_unsaid_call_prompts_retry_six_times_then_the_opportunity_expires() {
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    let started = walk.desired.walk_v2_call_started_unix_ms;
    assert_ne!(started, 0);
    for turn in 1..=6 {
        let at = (10 + turn * 6) * S;
        play_v2_as(
            &mut walk,
            at,
            1_760_000_000_000 + at / 1_000,
            turn,
            Delivery::Unsaid,
        );
        walk.drain_storage_for_test(at);
        assert_eq!(walk.kept().near_call_prompts, 0, "returned try {turn}");
        assert_eq!(walk.kept().near_call_unheard, 0);
        let tries: Vec<_> = walk
            .take_records()
            .into_iter()
            .filter(|row| row["kind"] == "onboarding_near_try")
            .collect();
        assert!(!tries.is_empty());
        assert!(tries.iter().all(|row| row["completed_window"] == false));
        settle(&mut walk, at + S);
        assert_eq!(outcome(&walk), None, "unsaid {turn}");
        assert!(!walk.kept().walk_v2_call_accepted);
        assert_eq!(walk.kept().near_call_prompts, walk.kept().near_call_unheard);
        assert!(walk.kept().near_call_prompts <= 1);
    }
    set_clock(started + 179_999);
    walk.near_tick(179 * S, START_QUIET_US, true, true);
    assert_eq!(outcome(&walk), None);
    set_clock(started + 180_000);
    walk.near_tick(181 * S, START_QUIET_US, true, true);
    settle(&mut walk, 182 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert!(!walk.kept().walk_v2_call_accepted);
}

#[test]
fn call_opportunity_survives_restart_and_clock_regression_never_means_success() {
    for back in [false, true] {
        let mut store = Store::new(None);
        let mut walk = v2_cycle(&store, S);
        let start = walk.desired.walk_v2_call_started_unix_ms;
        walk.drain_storage_for_test(6 * S);
        drop(walk);
        store.restart();
        let mut walk = v2_cycle(&store, 100 * S);
        assert_eq!(walk.desired.walk_v2_call_started_unix_ms, start);
        set_clock(if back { start - 1 } else { start + 180_000 });
        walk.near_tick(101 * S, START_QUIET_US, true, true);
        settle(&mut walk, 102 * S);
        assert_eq!(outcome(&walk), Some(Outcome::Later));
        assert!(!walk.kept().walk_v2_call_accepted);
    }
}

#[test]
fn unavailable_call_source_waits_for_the_bound_without_not_available() {
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    walk.set_near_available(false);
    assert!(walk.step_available(Step::HowYouSound));
    walk.near_tick(10 * S, START_QUIET_US, true, true);
    assert_eq!(outcome(&walk), None);
    let start = walk.desired.walk_v2_call_started_unix_ms;
    set_clock(start + 180_000);
    walk.near_tick(181 * S, START_QUIET_US, true, true);
    settle(&mut walk, 182 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert!(!walk.kept().walk_v2_call_accepted);
}

#[test]
fn confirmed_full_redo_gets_a_fresh_call_opportunity_in_the_same_process() {
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    let old_start = walk.near.v2_started_us.expect("first opportunity");
    let redo_at = old_start + 200 * S;
    set_clock(1_760_000_000_000 + redo_at / 1_000);
    let redo = json!({"redo":true,"walk_confirmed":true,
        "walk_id":walk.committed.walk_id,
        "evidence_generation":walk.committed.walk_v2_evidence_generation});
    walk.apply_mailbox(&redo.to_string(), redo_at);
    walk.drain_storage_for_test(redo_at);
    assert!(walk.start_gate.explicitly_started, "confirmed redo applied");
    assert_eq!(walk.near.v2_started_us, None);
    assert_eq!(walk.kept().walk_v2_call_started_unix_ms, 0);

    // This fixture supplies the already-tested seat/name/face/touch outcomes;
    // the real mailbox redo above must give Call Lamp a new opportunity.
    v2_prerequisites(&mut walk, redo_at);
    let fresh_start = walk.near.v2_started_us.expect("new opportunity");
    assert!(fresh_start >= redo_at);
    let token = offer(&mut walk, redo_at + 5 * S);
    assert!(walk.take_invitation(token, redo_at + 5 * S).is_some());
    assert_eq!(outcome(&walk), None);
    let started_ms = walk.kept().walk_v2_call_started_unix_ms;
    set_clock(started_ms + 179_999);
    settle(&mut walk, fresh_start + 179 * S);
    assert_eq!(outcome(&walk), None);
    set_clock(started_ms + 180_000);
    settle(&mut walk, fresh_start + 180 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert!(!walk.kept().walk_v2_call_accepted);
}

#[test]
fn pause_and_storage_fence_keep_the_call_deadline_with_a_stalled_wall_clock() {
    let store = Store::new(None);
    let mut walk = v2_cycle(&store, S);
    let started_us = walk.near.v2_started_us.expect("opportunity started");
    let started_ms = walk.kept().walk_v2_call_started_unix_ms;
    walk.tick(10 * S, 0, false, true, face(), true);
    walk.drain_storage_for_test(10 * S);
    assert_eq!(walk.near.v2_started_us, Some(started_us));
    assert_eq!(walk.kept().walk_v2_call_started_unix_ms, started_ms);
    walk.fence_storage();
    walk.drain_storage_for_test(11 * S);
    assert_eq!(walk.near.v2_started_us, Some(started_us));
    assert_eq!(walk.kept().walk_v2_call_started_unix_ms, started_ms);
    set_clock(started_ms);
    settle(&mut walk, started_us + 180 * S);
    assert_eq!(outcome(&walk), Some(Outcome::Later));
    assert!(!walk.kept().walk_v2_call_accepted);
}

#[test]
fn restart_returns_a_second_unheard_reservation_only_when_v2_is_currently_on() {
    for enabled in [false, true] {
        let mut store = Store::new(None);
        std::fs::write(store.near_file(), b"existing calibration").unwrap();
        let mut walk = v2_cycle(&store, S);
        assert_ne!(walk.desired.walk_v2_call_started_unix_ms, 0);
        walk.desired.near_call_prompts = 1;
        walk.desired.near_call_unheard = 1;
        walk.desired.near_call_given_back = true;
        walk.save();
        walk.drain_storage_for_test(6 * S);
        drop(walk);
        store.restart();

        // Inspect the load acknowledgement before ticking can reserve a
        // replacement. Persisted v2 fields alone cannot enable v2 behavior.
        let mut resumed =
            Onboarding::with_storage(store.path.join("progress.json"), store.owner.client());
        resumed.unix_clock = clock;
        if enabled {
            resumed.set_walk_v2();
        }
        resumed.drain_storage_for_test(100 * S);
        assert_eq!(resumed.kept().near_call_prompts, u8::from(!enabled));
        assert_eq!(resumed.kept().near_call_unheard, 0);
        assert!(resumed.kept().near_call_given_back);
        assert_ne!(resumed.kept().walk_v2_call_started_unix_ms, 0);
        assert_eq!(
            std::fs::read(store.near_file()).unwrap(),
            b"existing calibration"
        );
    }
}

#[test]
fn fresh_zero_wall_clock_ends_incomplete_and_restart_cannot_renew_the_opportunity() {
    for restarted_wall in [0, 1_760_000_100_000] {
        let mut store = Store::new(None);
        std::fs::write(store.near_file(), b"existing calibration").unwrap();
        for (now, wall) in [(S, 0), (100 * S, restarted_wall)] {
            set_clock(wall);
            let mut walk =
                Onboarding::with_storage(store.path.join("progress.json"), store.owner.client());
            walk.unix_clock = clock;
            walk.set_near_available(true);
            walk.set_walk_v2();
            walk.drain_storage_for_test(now);
            v2_prerequisites(&mut walk, now);
            assert_eq!(outcome(&walk), Some(Outcome::Later));
            assert_eq!(walk.kept().walk_v2_call_started_unix_ms, 0);
            assert_eq!(walk.kept().near_call_prompts, 0);
            assert!(!walk.kept().walk_v2_call_accepted);
            assert!(walk.pending().invitations.is_empty());
            assert_eq!(
                std::fs::read(store.near_file()).unwrap(),
                b"existing calibration"
            );
            drop(walk);
            store.restart();
        }
    }
}
