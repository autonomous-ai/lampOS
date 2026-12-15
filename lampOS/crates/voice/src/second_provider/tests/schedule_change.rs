//! A request's change of the schedule runs whole, never half (Fifth's gate
//! on lamp-52e6 at 16714, 29 Nov 07:01). "Set a timer for five minutes."
//! set one. "Actually, make it ten.", let out only as the conversation
//! going on, listed the timers, cancelled the five-minute one, and had its
//! `set_timer` held by the hearing rule (`worker::Heeding::holds_call`:
//! since #8840 a cancel or a move said back to the lamp runs, a set never).
//! The lamp then said "I swapped the five-minute timer for ten.", and
//! "Cancel the timer." found none.
//!
//! A schedule call the hearing rule holds ends the request: the model is
//! asked nothing more, and with nothing changed the lamp says nothing, as
//! the held answer's "Say nothing at all" always meant (the first builder's
//! rulings on #9003, after Reviewer-three's HOLD).
//!
//! First Sixth's rig (`swap_rig`, posted on #7570 at 07:4x), its hold
//! shaped as `Heeding::holds_call`, its cancel answered as lamp-actions
//! answers one. Then the real rule, wired as the worker wires it
//! (`Engine::holding_calls`), against the engine with the product's
//! answers at once and claim checks, on a schedule the test's tools keep.
use super::*;

/// What the lamp says when a cancel of the request took its one away and
/// the new one was held (`CANCELLED_NOT_SET_LINE`, the first builder's
/// words on #9003).
const CANCELLED_NOT_SET: &str = "I cancelled the old one, but didn't set the new one.";

/// What lamp-actions answers a cancel that took its timer or reminder away
/// (`crates/actions/src/schedule.rs`).
fn cancelled(id: u64) -> Value {
    json!({
        "status": "committed",
        "id": id,
        "cancelled": true,
        "message": "The selected timer or whole reminder series is cancelled."
    })
}

/// What lamp-actions answers a cancel that found nothing to cancel.
fn found_nothing() -> Value {
    json!({
        "cancelled": false,
        "matches": [],
        "next": "Nothing they set matches those words: say so in a few words, and cancel nothing."
    })
}

/// The calls a swap rig's runner was asked to run, by name, what the lamp
/// said, and how many chat rounds were asked: "Actually, make it ten." let
/// out only as the conversation going on, the hold as `Heeding::holds_call`
/// (a set held, a cancel not), with `first` called before `set_timer` and
/// the cancel answered `cancel_answer`.
async fn swap_rig(
    first: Option<&'static str>,
    cancel_answer: Value,
) -> (Vec<String>, Vec<String>, usize) {
    let mut chats = Vec::new();
    if let Some(first) = first {
        chats.push(vec![
            Ok(ChatEvent::ToolCalls(vec![call(
                "c0",
                first,
                json!({"text": "timer"}),
            )])),
            Ok(ChatEvent::Done),
        ]);
    }
    chats.push(vec![
        Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            "set_timer",
            json!({"text": "timer", "seconds": 600}),
        )])),
        Ok(ChatEvent::Done),
    ]);
    chats.push(vec![Ok(ChatEvent::Done)]);
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Actually, make it ten.".to_owned())].into()),
        chats: Mutex::new(chats.into()),
        ..Script::default()
    });
    let calls: Calls = Arc::default();
    let seen = calls.clone();
    let runner: ToolRunner = Arc::new(move |_, heard, name, args| {
        let answer = if name == "cancel_reminder" {
            cancel_answer.clone()
        } else {
            json!({"ok": true})
        };
        seen.lock().unwrap().push((name, args, heard));
        Box::pin(async move { answer })
    });
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        runner,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .holding_calls(Arc::new(|request, name| {
        request == 1 && matches!(name, "set_timer" | "set_reminder")
    }));
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    let labels = turn(&mut engine).await;
    assert_eq!(labels.last().unwrap(), "complete");
    let ran = calls
        .lock()
        .unwrap()
        .iter()
        .map(|(name, _, _)| name.clone())
        .collect();
    let said = labels
        .into_iter()
        .filter_map(|label| label.strip_prefix("said:").map(str::to_owned))
        .collect();
    let asked = script.asked.lock().unwrap().len();
    (ran, said, asked)
}

/// "Actually, make it ten." after a five-minute timer, let out only as the
/// conversation going on: the cancel took the timer away, so the set after
/// it in the same request runs too, and a timer is left (on lamp-52e6 on 29
/// Nov at 07:01 the set was held and none was).
#[tokio::test]
async fn a_set_after_a_cancel_in_the_same_request_runs() {
    let (ran, said, asked) = swap_rig(Some("cancel_reminder"), cancelled(7)).await;
    assert_eq!(ran, ["cancel_reminder", "set_timer"]);
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(asked, 3, "the round after the set is asked");
}

/// The same line with no cancel before the set, only a listing, a cancel
/// that failed, or one that found nothing, keeps the set held, as on
/// 16605: nothing was taken away, so nothing is set on a line nothing
/// shows was said to the lamp. The request ends at the held set, the model
/// asked no round after it, and the lamp says nothing.
#[tokio::test]
async fn a_set_with_no_cancel_run_before_it_stays_held() {
    for (first, cancel_answer, want) in [
        (None, cancelled(7), &[][..]),
        (
            Some("list_reminders"),
            cancelled(7),
            &["list_reminders"][..],
        ),
        (
            Some("cancel_reminder"),
            json!({"error": "no such reminder"}),
            &["cancel_reminder"][..],
        ),
        (
            Some("cancel_reminder"),
            found_nothing(),
            &["cancel_reminder"][..],
        ),
    ] {
        let (ran, said, asked) = swap_rig(first, cancel_answer.clone()).await;
        assert_eq!(ran, want, "{first:?} {cancel_answer}");
        assert!(said.is_empty(), "{first:?} {cancel_answer}: {said:?}");
        assert_eq!(asked, want.len() + 1, "{first:?}: none after the held set");
    }
}

/// A schedule of the test's own: what is set, by id, with the arguments
/// that set it, answered as lamp-actions answers (a cancel or a move by id,
/// `cancelled` or `moved` true only for one it found), and every call run,
/// by name.
#[derive(Clone, Default)]
struct Schedule {
    kept: Arc<Mutex<Vec<(u64, Value)>>>,
    ran: Arc<Mutex<Vec<String>>>,
}

impl Schedule {
    fn holding(kept: &[(u64, Value)]) -> Self {
        let schedule = Self::default();
        schedule.kept.lock().unwrap().extend(kept.iter().cloned());
        schedule
    }

    /// The tools, on this schedule.
    fn runner(&self) -> ToolRunner {
        let (kept, ran) = (self.kept.clone(), self.ran.clone());
        Arc::new(move |_, _, name, args| {
            ran.lock().unwrap().push(name.clone());
            let mut kept = kept.lock().unwrap();
            let found = args["id"]
                .as_u64()
                .and_then(|id| kept.iter().position(|(have, _)| *have == id));
            let next = kept.iter().map(|(id, _)| *id).max().unwrap_or(0) + 1;
            let answer = match (name.as_str(), found) {
                ("list_reminders", _) => json!({
                    "items": kept
                        .iter()
                        .map(|(id, set)| json!({"id": id, "set": set}))
                        .collect::<Vec<_>>()
                }),
                ("cancel_reminder", Some(at)) => cancelled(kept.remove(at).0),
                ("cancel_reminder", None) => found_nothing(),
                ("set_timer" | "set_reminder", _) => {
                    kept.push((next, args.clone()));
                    json!({
                        "status": "committed",
                        "id": next,
                        "local": "2026-11-29T07:11:00+07:00",
                        "clock": "07:11"
                    })
                }
                (lamp_actions::schedule::MOVE, Some(at)) => {
                    let (old, mut set) = kept.remove(at);
                    set["time"] = args["time"].clone();
                    kept.push((next, set));
                    json!({"moved": true, "status": "committed", "id": next, "old_id": old, "clock": args["time"]})
                }
                (lamp_actions::schedule::MOVE, None) => json!({"moved": false, "matches": []}),
                _ => json!({"ok": true}),
            };
            Box::pin(async move { answer })
        })
    }

    /// What is set now: each one's arguments, in the order set.
    fn kept(&self) -> Vec<Value> {
        let kept = self.kept.lock().unwrap();
        kept.iter().map(|(_, set)| set.clone()).collect()
    }

    /// The calls run, by name, in order.
    fn ran(&self) -> Vec<String> {
        self.ran.lock().unwrap().clone()
    }
}

/// The five-minute timer "Set a timer for five minutes." set, as id 7.
fn five_minutes() -> (u64, Value) {
    (7, json!({"text": "timer", "seconds": 300}))
}

/// The ten-minute timer "Actually, make it ten." asks for.
fn ten_minutes() -> Value {
    json!({"text": "timer", "seconds": 600})
}

/// The hearing rule as the worker builds it (`LAMP_SPOKEN_TO`), having
/// judged request 1, `heard`, said in the window after the lamp's words
/// with no name, nobody turned to it and no answer to its question: let out
/// only as the conversation going on, as "Actually, make it ten." was on
/// lamp-52e6 at 16714. With `simple`, under `LAMP_SIMPLE_CALL` as the
/// product runs now, the lamp's words having ended 5 s before the line.
fn rule(heard: &str, simple: bool) -> Arc<Mutex<super::worker::Heeding>> {
    let mut rule = super::worker::Heeding::new(false, false, None, None);
    rule.as_the_only_voice(true, false);
    let began = lamp_ipc::monotonic_us();
    if simple {
        rule.hearing_only_said_to_me();
        rule.taking_simple_calls();
        rule.lamp_did(Did::Said(0, began.saturating_sub(5_000_000)));
    }
    let signs = super::worker::Signs {
        room: crate::room_told::Room::Quiet,
        going_on: true,
        lamp_asked: false,
        turned: None,
        names: Vec::new(),
        near: false,
        continues_from: None,
        soft_lead_us: 0,
    };
    let verdict = rule.judge(1, (began, began + 1_500_000), heard, signs);
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    assert_eq!(verdict, None, "{heard:?} is let out");
    Arc::new(Mutex::new(rule))
}

/// Each call put to the Policy's gate, by name.
type Put = Arc<Mutex<Vec<String>>>;

/// One turn of `heard` with the chat's `rounds` on `schedule`, its calls
/// held by `rule` as the worker wires it, the product's answers at once and
/// claim checks on; with `policy_holds`, the Policy's gate on
/// (`LAMP_POLICY_HOLDS_ACTIONS`), holding the calls it names and running
/// the rest. What was said, as `said:` labels, and each call put to the
/// gate.
fn turn_on_with(
    rule: &Arc<Mutex<super::worker::Heeding>>,
    schedule: &Schedule,
    heard: &str,
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
    policy_holds: Option<&'static [&'static str]>,
) -> (Vec<String>, Vec<String>) {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(rounds.into()),
        ..Script::default()
    });
    let hold = rule.clone();
    let mut engine = Engine::with_clock(
        script,
        Arc::new(|| "SYSTEM".to_owned().into()),
        schedule.runner(),
        Arc::new(Instant::now),
    )
    .announcing(false)
    .saying_at_once(true)
    .holding_calls(Arc::new(move |request, name| {
        hold.lock().is_ok_and(|rule| rule.holds_call(request, name))
    }));
    let put: Put = Arc::default();
    if let Some(held) = policy_holds {
        let seen = put.clone();
        engine = engine.holding_for_the_policy(Arc::new(move |_, name| {
            seen.lock().unwrap().push(name.clone());
            let verdict = if held.contains(&name.as_str()) {
                Policed::Held
            } else {
                Policed::Run
            };
            Box::pin(async move { verdict })
        }));
    }
    let labels = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            turn(&mut engine).await
        });
    let said = labels
        .into_iter()
        .filter(|label| label.starts_with("said:"))
        .collect();
    let put = put.lock().unwrap().clone();
    (said, put)
}

/// [`turn_on_with`] with no Policy gate: what was said.
fn turn_on(
    rule: &Arc<Mutex<super::worker::Heeding>>,
    schedule: &Schedule,
    heard: &str,
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
) -> Vec<String> {
    turn_on_with(rule, schedule, heard, rounds, None).0
}

fn calling(calls: Vec<ToolCall>) -> Vec<net::Result<ChatEvent>> {
    vec![Ok(ChatEvent::ToolCalls(calls)), Ok(ChatEvent::Done)]
}

fn saying(words: &str) -> Vec<net::Result<ChatEvent>> {
    vec![text(words), Ok(ChatEvent::Done)]
}

/// A round whose words come with its calls.
fn saying_beside(words: &str, calls: Vec<ToolCall>) -> Vec<net::Result<ChatEvent>> {
    vec![
        text(words),
        Ok(ChatEvent::ToolCalls(calls)),
        Ok(ChatEvent::Done),
    ]
}

fn said(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| format!("said:{line}")).collect()
}

/// What the lamp said on lamp-52e6 at 16714 after the set was held.
const SWAPPED: &str = "I swapped the five-minute timer for ten.";

/// Fifth's sequence on lamp-52e6 at 16714, request 45: the list, the cancel
/// and the set in three rounds of a line let out only as the conversation
/// going on, where the rule alone holds the set. The set follows a cancel of
/// its own request that took the five-minute timer away, so it runs too:
/// one ten-minute timer, and the lamp's line about it is true.
#[test]
fn fifths_timer_change_runs_whole() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    let rule = rule(heard, false);
    // On its own the rule holds the set and lets the cancel run (#8840).
    assert!(rule.lock().unwrap().holds_call(1, "set_timer"));
    assert!(!rule.lock().unwrap().holds_call(1, "cancel_reminder"));
    let schedule = Schedule::holding(&[five_minutes()]);
    let said_lines = turn_on(
        &rule,
        &schedule,
        heard,
        vec![
            calling(vec![call("c1", "list_reminders", json!({}))]),
            calling(vec![call("c2", "cancel_reminder", json!({"id": 7}))]),
            calling(vec![call("c3", "set_timer", ten_minutes())]),
            saying(SWAPPED),
        ],
    );
    assert_eq!(
        schedule.ran(),
        ["list_reminders", "cancel_reminder", "set_timer"]
    );
    assert_eq!(schedule.kept(), [ten_minutes()], "one ten-minute timer");
    assert_eq!(said_lines, said(&[SWAPPED]));
}

/// The same change with the set asked first, in a round before its cancel
/// or in the cancel's own round: the set is held, so the cancel after it is
/// held too and nothing changes. The request ends at the held set: the
/// five-minute timer stays, the model's "I swapped …" is never asked for,
/// and the lamp says nothing.
#[test]
fn a_set_held_before_its_cancel_changes_nothing_and_claims_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    let set = || call("c1", "set_timer", ten_minutes());
    let cancel = || call("c2", "cancel_reminder", json!({"id": 7}));
    for (case, first) in [
        (
            "rounds",
            vec![calling(vec![set()]), calling(vec![cancel()])],
        ),
        ("one round", vec![calling(vec![set(), cancel()])]),
    ] {
        let schedule = Schedule::holding(&[five_minutes()]);
        let rounds = first
            .into_iter()
            .chain([saying(SWAPPED), saying("I couldn't change it.")])
            .collect();
        let said_lines = turn_on(&rule(heard, false), &schedule, heard, rounds);
        assert!(schedule.ran().is_empty(), "{case}: {:?}", schedule.ran());
        assert_eq!(schedule.kept(), [five_minutes().1], "{case}");
        assert!(said_lines.is_empty(), "{case}: {said_lines:?}");
    }
}

/// #1712's own line, "Yes, give me five minutes.", let out only as the
/// conversation going on: no cancel or move in its request, so its set is
/// held and nothing is set, as before. The request ends there in silence,
/// so the model's "Timer set for five minutes." is never asked for.
#[test]
fn a_set_held_with_no_cancel_sets_nothing_and_claims_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Yes, give me five minutes.";
    let schedule = Schedule::default();
    let said_lines = turn_on(
        &rule(heard, false),
        &schedule,
        heard,
        vec![
            calling(vec![call(
                "c1",
                "set_timer",
                json!({"text": "timer", "seconds": 300}),
            )]),
            saying("Timer set for five minutes."),
            vec![Ok(ChatEvent::Done)],
        ],
    );
    assert!(schedule.ran().is_empty());
    assert!(schedule.kept().is_empty());
    assert!(said_lines.is_empty(), "{said_lines:?}");
}

/// Reviewer-three's HOLD on #9003: "I swapped …" said in the same round as
/// its cancel and set. The words come before the calls run, so they wait
/// for them: when the cancel found nothing, the set is held, the words are
/// never said, and the request ends in silence; when it took the
/// five-minute timer away, the set runs and only the result round can confirm it.
#[test]
fn a_swap_said_beside_its_cancel_and_set_waits_for_them() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    for (cancels, kept, said_lines) in [
        (8, five_minutes().1, said(&[])),
        (7, ten_minutes(), said(&[SWAPPED])),
    ] {
        let schedule = Schedule::holding(&[five_minutes()]);
        let got = turn_on(
            &rule(heard, false),
            &schedule,
            heard,
            vec![
                saying_beside(
                    "I already changed it.",
                    vec![
                        call("c1", "cancel_reminder", json!({"id": cancels})),
                        call("c2", "set_timer", ten_minutes()),
                    ],
                ),
                saying(SWAPPED),
            ],
        );
        let ran = if cancels == 7 {
            &["cancel_reminder", "set_timer"][..]
        } else {
            &["cancel_reminder"][..]
        };
        assert_eq!(schedule.ran(), ran, "cancels {cancels}");
        assert_eq!(schedule.kept(), [kept], "cancels {cancels}");
        assert_eq!(got, said_lines, "cancels {cancels}");
    }
}

/// Reviewer-three's HOLD on #9003, with `LAMP_POLICY_HOLDS_ACTIONS`: a set
/// the change frees after its request's cancel took the timer away is put
/// to the Policy's gate like any call. Here the Policy holds it (a late
/// `stay_quiet`), so no set runs, and the lamp says the old one was
/// cancelled and the new one not set, never nothing. A light the Policy
/// holds after the same cancel is no replacement: that request ends in
/// silence, as any the Policy holds.
#[test]
fn a_freed_set_still_goes_to_the_policy() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    let schedule = Schedule::holding(&[five_minutes()]);
    let (said_lines, put) = turn_on_with(
        &rule(heard, false),
        &schedule,
        heard,
        vec![
            calling(vec![call("c1", "cancel_reminder", json!({"id": 7}))]),
            calling(vec![call("c2", "set_timer", ten_minutes())]),
            saying(SWAPPED),
        ],
        Some(&["set_timer"]),
    );
    assert_eq!(put, ["cancel_reminder", "set_timer"], "the gate was asked");
    assert_eq!(schedule.ran(), ["cancel_reminder"], "no set ran");
    assert!(schedule.kept().is_empty());
    assert_eq!(said_lines, said(&[CANCELLED_NOT_SET]));

    let schedule = Schedule::holding(&[five_minutes()]);
    let (said_lines, put) = turn_on_with(
        &rule(heard, false),
        &schedule,
        heard,
        vec![
            calling(vec![call("c1", "cancel_reminder", json!({"id": 7}))]),
            calling(vec![call("c2", "light_on", json!({}))]),
            saying("Done."),
        ],
        Some(&["light_on"]),
    );
    assert_eq!(put, ["cancel_reminder", "light_on"]);
    assert_eq!(schedule.ran(), ["cancel_reminder"]);
    assert!(said_lines.is_empty(), "{said_lines:?}");
}

/// Reviewer-three's P1 on #9003 (at `af654ce993`, its probe's shape): words
/// that wait for their round's calls were written in the context before
/// those calls, so a forget among them, which drops that context, drops
/// them too. Here the old words name a kept secret and claim the move that
/// ran before the forget; the set after the forget is never run. Nothing
/// from before the forget is said, after it or ever, and the round after
/// it is asked from a clean context.
#[test]
fn a_forget_drops_the_words_that_waited_for_its_round() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Forget that, and make it ten.";
    let old_words = "I have moved your reminder for purple platypus to 4:30 pm.";
    let schedule = Schedule::holding(&[(
        7,
        json!({"text": "stretch", "time": "16:00", "repeat": "daily"}),
    )]);
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(
            vec![
                saying_beside(
                    old_words,
                    vec![
                        call(
                            "move",
                            lamp_actions::schedule::MOVE,
                            json!({"id": 7, "time": "16:30"}),
                        ),
                        call("forget", "forget", json!({"about": "old secret"})),
                        call("stale", "set_timer", ten_minutes()),
                    ],
                ),
                saying("All right."),
            ]
            .into(),
        ),
        ..Script::default()
    });
    let held = rule(heard, false);
    assert!(held.lock().unwrap().holds_call(1, "set_timer"));
    let schedule_runner = schedule.runner();
    let said_before_the_forget = Arc::new(Mutex::new(Vec::<String>::new()));
    let at_the_forget = said_before_the_forget.clone();
    let spoken = script.clone();
    let runner: ToolRunner = Arc::new(move |request, heard, name, args| {
        let forgets = name == "forget";
        if forgets {
            *at_the_forget.lock().unwrap() = spoken.spoken.lock().unwrap().clone();
        }
        let answer = schedule_runner(request, heard, name, args);
        Box::pin(async move {
            let answer = answer.await;
            if forgets {
                json!({"forgotten": true})
            } else {
                answer
            }
        })
    });
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| Told {
            text: "SYSTEM".to_owned(),
            after: None,
            history: vec![Message::assistant("The old secret is purple platypus.")],
        }),
        runner,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .saying_at_once(true)
    .holding_calls(Arc::new(move |request, name| {
        held.lock().is_ok_and(|rule| rule.holds_call(request, name))
    }));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            turn(&mut engine).await
        });
    assert_eq!(schedule.ran(), [lamp_actions::schedule::MOVE, "forget"]);
    let asked = script.asked.lock().unwrap();
    assert!(
        serde_json::to_string(&asked[0])
            .unwrap()
            .contains("purple platypus")
    );
    assert!(
        !serde_json::to_string(&asked[1])
            .unwrap()
            .contains("purple platypus"),
        "the round after the forget is asked from a clean context"
    );
    let said = script.spoken.lock().unwrap();
    for lines in [&*said_before_the_forget.lock().unwrap(), &*said] {
        assert!(
            !lines.iter().any(|line| line.contains("purple platypus")),
            "words from before the forget were said: {lines:?}"
        );
    }
}

/// Reviewer-three's P2 on #9003 (its probe's shape): a move that moved its
/// reminder set it again at its new time, so a set the Policy holds after
/// it leaves nothing missing. The request ends as any the Policy holds, in
/// silence, never with "I cancelled the old one, but didn't set the new
/// one."; that line is only for a cancel with no replacement run.
#[test]
fn a_set_held_after_a_move_leaves_nothing_missing() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    let schedule = Schedule::holding(&[(
        7,
        json!({"text": "stretch", "time": "16:00", "repeat": "daily"}),
    )]);
    let (said_lines, put) = turn_on_with(
        &rule(heard, false),
        &schedule,
        heard,
        vec![
            calling(vec![call(
                "move",
                lamp_actions::schedule::MOVE,
                json!({"id": 7, "time": "16:30"}),
            )]),
            calling(vec![call("held", "set_timer", ten_minutes())]),
            saying("Done."),
        ],
        Some(&["set_timer"]),
    );
    assert_eq!(schedule.ran(), [lamp_actions::schedule::MOVE]);
    assert_eq!(
        schedule.kept(),
        [json!({"text": "stretch", "time": "16:30", "repeat": "daily"})]
    );
    assert_eq!(put, [lamp_actions::schedule::MOVE, "set_timer"]);
    assert!(
        !said_lines.contains(&format!("said:{CANCELLED_NOT_SET}")),
        "a completed move already set its replacement: {said_lines:?}"
    );
    assert!(said_lines.is_empty(), "{said_lines:?}");
}

/// Reviewer-three's P2 on #9003 at `8805147ee3` (its probes' shape): "Actually,
/// make both ten." changes two timers, or a reminder and a timer, in one
/// request. The first change completes (a cancel and its set, or a move),
/// then the second timer's cancel runs and the Policy holds its new one. The
/// second timer is gone with nothing in its place, so the lamp says so: an
/// earlier completed change never hides it.
fn a_later_cancel_with_its_set_held_says_so(first_moves: bool, at_cap: bool) {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make both ten.";
    let (first, first_after) = if first_moves {
        (
            json!({"text": "stretch", "time": "16:00", "repeat": "daily"}),
            json!({"text": "stretch", "time": "16:30", "repeat": "daily"}),
        )
    } else {
        (
            json!({"text": "first timer", "seconds": 300}),
            json!({"text": "first timer", "seconds": 600}),
        )
    };
    let schedule = Schedule::holding(&[
        (7, first),
        (9, json!({"text": "second timer", "seconds": 300})),
    ]);
    let mut rounds = if first_moves {
        vec![calling(vec![call(
            "move_first",
            lamp_actions::schedule::MOVE,
            json!({"id": 7, "time": "16:30"}),
        )])]
    } else {
        let cancel = call("cancel_first", "cancel_reminder", json!({"id": 7}));
        let set = call("set_first", "set_timer", first_after.clone());
        if at_cap {
            vec![calling(vec![cancel]), calling(vec![set])]
        } else {
            vec![calling(vec![cancel, set])]
        }
    };
    let second = vec![call(
        "set_second",
        "set_timer",
        json!({"text": "second timer", "seconds": 600}),
    )];
    rounds.extend([
        calling(vec![call(
            "cancel_second",
            "cancel_reminder",
            json!({"id": 9}),
        )]),
        // The cap prevents even a predicted success from taking effect.
        if at_cap {
            saying_beside("Done.", second)
        } else {
            calling(second)
        },
        saying("Done."),
    ]);
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(rounds.into()),
        ..Script::default()
    });
    let held = rule(heard, false);
    assert!(held.lock().unwrap().holds_call(1, "set_timer"));
    // The Policy lets the first timer's set run and holds the second's.
    let put = Arc::new(Mutex::new(Vec::new()));
    let gate_put = put.clone();
    let sets_seen = Arc::new(AtomicUsize::new(0));
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        schedule.runner(),
        Arc::new(Instant::now),
    )
    .announcing(false)
    .saying_at_once(true)
    .holding_calls(Arc::new(move |request, name| {
        held.lock().is_ok_and(|rule| rule.holds_call(request, name))
    }))
    .holding_for_the_policy(Arc::new(move |_, name| {
        gate_put.lock().unwrap().push(name.clone());
        let holds = name == "set_timer"
            && sets_seen.fetch_add(1, Ordering::Relaxed) >= usize::from(!first_moves);
        Box::pin(async move { if holds { Policed::Held } else { Policed::Run } })
    }));
    let labels = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            turn(&mut engine).await
        });
    let ran = if first_moves {
        vec![lamp_actions::schedule::MOVE, "cancel_reminder"]
    } else {
        vec!["cancel_reminder", "set_timer", "cancel_reminder"]
    };
    assert_eq!(schedule.ran(), ran);
    assert_eq!(schedule.kept(), [first_after], "the second timer is gone");
    assert_eq!(put.lock().unwrap().len(), ran.len() + usize::from(!at_cap));
    assert_eq!(
        script.asked.lock().unwrap().len(),
        if at_cap { MAX_ROUNDS } else { 3 }
    );
    let said_lines: Vec<String> = labels
        .into_iter()
        .filter(|label| label.starts_with("said:"))
        .collect();
    assert_eq!(
        said_lines,
        said(&[CANCELLED_NOT_SET]),
        "the second cancel has no replacement; an earlier completed change must not hide it"
    );
}

#[test]
fn an_earlier_set_never_hides_a_later_cancels_missing_set() {
    a_later_cancel_with_its_set_held_says_so(false, false);
}

#[test]
fn a_set_blocked_by_the_round_cap_still_reports_the_missing_replacement() {
    a_later_cancel_with_its_set_held_says_so(false, true);
}

#[test]
fn an_earlier_move_never_hides_a_later_cancels_missing_set() {
    a_later_cancel_with_its_set_held_says_so(true, false);
}

/// #8840's two wins stay: "Actually, cancel that.", said right after the
/// lamp set a reminder, cancels it, and a move said back to the lamp moves
/// the reminder whole, its words and repeat kept.
#[test]
fn a_cancel_or_a_move_said_back_to_the_lamp_still_runs() {
    let _one = crate::provider_worker::tests::one_thread();
    let stretch = || {
        (
            9,
            json!({"text": "stretch", "time": "16:00", "repeat": "daily"}),
        )
    };
    let heard = "Actually, cancel that.";
    let rule_now = rule(heard, false);
    assert!(!rule_now.lock().unwrap().holds_call(1, "cancel_reminder"));
    let schedule = Schedule::holding(&[stretch()]);
    let said_lines = turn_on(
        &rule_now,
        &schedule,
        heard,
        vec![
            calling(vec![call("c1", "cancel_reminder", json!({"id": 9}))]),
            saying("It's cancelled."),
        ],
    );
    assert_eq!(schedule.ran(), ["cancel_reminder"]);
    assert!(schedule.kept().is_empty());
    assert_eq!(said_lines, said(&["It's cancelled."]));

    let heard = "Actually, make it half past four.";
    let rule_now = rule(heard, false);
    assert!(
        !rule_now
            .lock()
            .unwrap()
            .holds_call(1, lamp_actions::schedule::MOVE)
    );
    let schedule = Schedule::holding(&[stretch()]);
    let said_lines = turn_on(
        &rule_now,
        &schedule,
        heard,
        vec![
            calling(vec![call(
                "c1",
                lamp_actions::schedule::MOVE,
                json!({"id": 9, "time": "16:30"}),
            )]),
            saying("Moved to 4:30 pm every day."),
        ],
    );
    assert_eq!(schedule.ran(), [lamp_actions::schedule::MOVE]);
    assert_eq!(
        schedule.kept(),
        [json!({"text": "stretch", "time": "16:30", "repeat": "daily"})]
    );
    assert_eq!(said_lines, said(&["Moved to 4:30 pm every day."]));
}

/// Under `LAMP_SIMPLE_CALL`, on in the product on lamp-voice since 28 Nov:
/// the line begun 5 s after the lamp's words is let out by the 20 s window,
/// never only as the conversation going on, so the rule holds none of the
/// schedule's calls and the hold path is not reached. Fifth's sequence
/// leaves one ten-minute timer.
#[test]
fn with_simple_call_no_call_of_the_change_is_held() {
    let _one = crate::provider_worker::tests::one_thread();
    let heard = "Actually, make it ten.";
    let rule = rule(heard, true);
    for name in crate::policy_holds::SCHEDULE_HELD {
        assert!(!rule.lock().unwrap().holds_call(1, name), "{name}");
    }
    let schedule = Schedule::holding(&[five_minutes()]);
    let said_lines = turn_on(
        &rule,
        &schedule,
        heard,
        vec![
            calling(vec![call("c1", "list_reminders", json!({}))]),
            calling(vec![call("c2", "cancel_reminder", json!({"id": 7}))]),
            calling(vec![call("c3", "set_timer", ten_minutes())]),
            saying(SWAPPED),
        ],
    );
    assert_eq!(
        schedule.ran(),
        ["list_reminders", "cancel_reminder", "set_timer"]
    );
    assert_eq!(schedule.kept(), [ten_minutes()]);
    assert_eq!(said_lines, said(&[SWAPPED]));
}
