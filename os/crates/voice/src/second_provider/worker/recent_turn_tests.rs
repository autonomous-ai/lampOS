use super::*;

#[test]
fn the_next_model_request_contains_the_passage_tail_and_keeps_scope() {
    let _one = crate::provider_worker::tests::one_thread();
    let now = Instant::now();
    let passage = format!(
        "{}The parcel is in the violet drawer.",
        "A synthetic passage. ".repeat(25)
    );
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        thread.forget();
        thread.person(&passage, true, now);
        thread.line_of(51, &passage);
        thread.lamp_for(51, "I have the passage.", now, Some("synthetic-a"));
        thread.line_of(52, "Where is the parcel?");
    }
    let chat = super::super::net::Chat::with(
        "https://relay.example.invalid/v1",
        "synthetic",
        "synthetic",
        Arc::new(Vec::new),
    )
    .unwrap();
    let mut history =
        thread_and_history_in(16_384, None, Some("synthetic-a"), None, false, |_, _, _| {
            (String::new(), None)
        })
        .1;
    history.push(Message::user("Where is the parcel?"));
    let body = chat.wire(&history).2;
    assert_eq!(body["messages"][0]["content"], passage);
    assert_eq!(body["messages"][2]["content"], "Where is the parcel?");
    for scope in [None, Some("synthetic-b")] {
        let other = thread_and_history_in(16_384, None, scope, None, true, |_, _, _| {
            (String::new(), None)
        })
        .1;
        assert!(!chat.wire(&other).2.to_string().contains("violet"));
    }
    crate::thread::THREAD
        .lock()
        .unwrap()
        .close_conversation(now);
    let stopped =
        thread_and_history_in(16_384, None, Some("synthetic-a"), None, false, |_, _, _| {
            (String::new(), None)
        })
        .1;
    assert!(!chat.wire(&stopped).2.to_string().contains("violet"));
    crate::thread::THREAD.lock().unwrap().forget();
}

#[test]
fn recent_turn_assembly_is_bounded_without_io_or_a_model_wait() {
    let _one = crate::provider_worker::tests::one_thread();
    let now = Instant::now();
    let mut thread = crate::thread::Thread::new();
    let text = "Bounded synthetic text. ".repeat(300);
    thread.person(&text, true, now);
    thread.line_of(1, &text);
    thread.lamp_for(1, "I have it.", now, None);
    let mut before = Vec::new();
    let mut after = Vec::new();
    for _ in 0..1000 {
        let started = Instant::now();
        let old = history_told(thread.recent_for(None, now, HISTORY_WITHIN, 12), false);
        std::hint::black_box(serde_json::to_vec(&old).unwrap());
        before.push(started.elapsed().as_nanos());
        let started = Instant::now();
        let new = history_told(
            thread.recent_for_chat(None, now, HISTORY_WITHIN, 12, false),
            false,
        );
        let bytes = serde_json::to_vec(&new).unwrap();
        assert!(bytes.len() < 4500);
        assert!(
            new[0]
                .content
                .as_ref()
                .unwrap()
                .as_str()
                .unwrap()
                .ends_with("[remaining words omitted]")
        );
        std::hint::black_box(bytes);
        after.push(started.elapsed().as_nanos());
    }
    let first = (before[0], after[0]);
    before.sort_unstable();
    after.sort_unstable();
    eprintln!(
        "recent-turn assembly+JSON ns: first {first:?}; old median/p90 {}/{}; new median/p90 {}/{}; n=1000, max 4 KiB; no model/network/audio",
        before[499], before[899], after[499], after[899]
    );
}

/// A person's turn as the second route builds it: the room's lines and
/// the lamp's told (`thread_and_history`), with `summary` as its note.
fn told_to(
    whose: &str,
    summary: (&str, Option<crate::thread::NoteVersion>),
) -> (String, Vec<Message>) {
    thread_and_history_in(
        16_384,
        None,
        Some(whose),
        None,
        crate::thread::RoomTold {
            lines: true,
            lamps: true,
        },
        |_, _, _| (summary.0.to_owned(), summary.1),
    )
}

/// Whether an `Instant` `seconds` back exists: not on a machine up for
/// less than that (a fresh CI machine), where a test built on one is
/// skipped rather than panicking.
fn up_for(seconds: u64) -> bool {
    let up = Instant::now()
        .checked_sub(Duration::from_secs(seconds))
        .is_some();
    if !up {
        eprintln!("skipped: this machine has been up for less than {seconds} s");
    }
    up
}

/// `seconds` before now; a test asks [`up_for`] its oldest first.
fn ago(seconds: u64) -> Instant {
    Instant::now()
        .checked_sub(Duration::from_secs(seconds))
        .expect("the test checked up_for first")
}

/// One exchange of `whose` (`None`: the room's) `seconds` back ([`ago`]).
fn said(
    thread: &mut crate::thread::Thread,
    request: u64,
    person: &str,
    seconds: u64,
    whose: Option<&str>,
) {
    let at = ago(seconds);
    thread.person(person, true, at);
    thread.lamp_for(request, &format!("Answer to {person}"), at, whose);
}

/// #11506 (a), lamp-52e6 on 18 Dec: six exchanges heard as the room's,
/// then the owner's face is placed. Their first turn's history carries all
/// six, marked as said in the room, and so does the turn after their own
/// first exchange: "what did I just say?" sees them.
#[test]
fn a_face_placed_after_six_room_exchanges_is_told_them() {
    let _one = crate::provider_worker::tests::one_thread();
    if !up_for(60) {
        return;
    }
    let owner = "synthetic-owner-a";
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        thread.forget();
        for n in 0..6u64 {
            said(
                &mut thread,
                1 + n,
                &format!("Synthetic sum {n}?"),
                60 - n * 10,
                None,
            );
        }
    }
    let rooms = |history: &[Message]| {
        let text = serde_json::to_string(history).unwrap();
        (0..6)
            .filter(|n| text.contains(&format!("{SAID_IN_THE_ROOM} Synthetic sum {n}?")))
            .count()
    };
    let (_, first) = told_to(owner, ("", None));
    assert_eq!(first.len(), 12, "six exchanges, two messages each");
    assert_eq!(rooms(&first), 6);
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        said(&mut thread, 7, "What did I just say?", 0, Some(owner));
    }
    let (_, next) = told_to(owner, ("", None));
    assert_eq!(next.len(), 14);
    assert_eq!(rooms(&next), 6);
    crate::thread::THREAD.lock().unwrap().forget();
}

/// #11506 (b): eleven exchanges, the oldest given to the running note and
/// folded, the note told; then more. Every turn's history carries the
/// last twelve of the last ten minutes word for word, whatever the note
/// holds; one older than ten minutes is not told; the thread text repeats
/// none of them.
#[test]
fn after_a_fold_the_last_twelve_of_ten_minutes_are_told_word_for_word() {
    let _one = crate::provider_worker::tests::one_thread();
    if !up_for(601) {
        return;
    }
    let owner = "synthetic-owner-b";
    let line = |n: u64| format!("Synthetic question {n:02}?");
    let note = "\n\nEarlier in this conversation\nSYNTHETIC-NOTE\n";
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        thread.forget();
        said(&mut thread, 100, &line(0), 601, Some(owner));
        for n in 1..=11u64 {
            said(&mut thread, 100 + n, &line(n), 300 - n * 10, Some(owner));
        }
        let due = thread.summary_due(crate::conversation_summary::KEEP_VERBATIM, Instant::now());
        assert_eq!(due.len(), 1);
        assert!(due[0].exchanges.len() >= 7, "{:?}", due[0].exchanges);
        thread.folded(Some(owner), &due[0].exchanges, (41, 1));
    }
    let check = |from: u64, to: u64| {
        let (text, history) = told_to(owner, (note, Some((41, 1))));
        let told = serde_json::to_string(&history).unwrap();
        assert_eq!(history.len() as u64, (to - from + 1) * 2, "{told}");
        for n in from..=to {
            assert!(told.contains(&line(n)), "{} not in {told}", line(n));
        }
        assert!(!told.contains(&line(0)), "older than ten minutes: {told}");
        assert!(text.contains("SYNTHETIC-NOTE"), "{text}");
        assert!(!text.contains("Synthetic question"), "told twice: {text}");
    };
    check(1, 11);
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        for n in 12..=14u64 {
            said(&mut thread, 100 + n, &line(n), 0, Some(owner));
        }
    }
    check(3, 14);
    crate::thread::THREAD.lock().unwrap().forget();
}

/// #11506 (c): a room's line of an earlier conversation (a quiet past
/// 45 s before the talk going on) stays out of the person's history; the
/// room's line of the talk going on is told. Another person's exchange, or
/// a room's line kept for another person by the one-face rule, ends the
/// talk too: the room's line before it, and the kept line with its calls,
/// stay out.
#[test]
fn a_room_line_of_an_earlier_conversation_stays_out() {
    let _one = crate::provider_worker::tests::one_thread();
    if !up_for(200) {
        return;
    }
    let owner = "synthetic-owner-c";
    let told = || serde_json::to_string(&told_to(owner, ("", None)).1).unwrap();
    {
        let mut thread = crate::thread::THREAD.lock().unwrap();
        thread.forget();
        said(&mut thread, 1, "Synthetic earlier room line?", 200, None);
        said(&mut thread, 2, "Synthetic room line now?", 20, None);
        said(&mut thread, 3, "Synthetic own line?", 10, Some(owner));
    }
    let gap = told();
    assert!(!gap.contains("earlier room line"), "{gap}");
    assert!(
        gap.contains(&format!("{SAID_IN_THE_ROOM} Synthetic room line now?")),
        "{gap}"
    );
    assert!(gap.contains("Synthetic own line?"), "{gap}");
    for other in [false, true] {
        {
            let mut thread = crate::thread::THREAD.lock().unwrap();
            thread.forget();
            said(&mut thread, 1, "Synthetic room before another?", 30, None);
            if other {
                said(
                    &mut thread,
                    2,
                    "Synthetic other person line?",
                    20,
                    Some("synthetic-other"),
                );
            } else {
                // The one-face rule kept the line for the other person.
                thread.kept_for(2, "synthetic-other");
                said(&mut thread, 2, "Synthetic other person line?", 20, None);
                thread.called(2, "remember", &serde_json::json!({"fact": "door code"}));
            }
            said(&mut thread, 3, "Synthetic own line?", 10, Some(owner));
        }
        let ended = told();
        assert!(!ended.contains("room before another"), "{ended}");
        assert!(!ended.contains("other person line"), "{ended}");
        assert!(!ended.contains("door code"), "{ended}");
        assert!(ended.contains("Synthetic own line?"), "{ended}");
    }
    crate::thread::THREAD.lock().unwrap().forget();
}

/// #11506, the history's bytes: twelve exchanges with every field past its
/// cap (the newest line kept whole up to 4 KiB, a written note and eight
/// kept calls each), and twelve of plain talk at the 300 and 400 byte line
/// caps. A turn told a note is sent the same history as one told none, so
/// the history's bound is the twelve's, as on main; it is not counted in
/// `told_budget` (the note and the thread text are). Before #11506 a fold
/// of seven left the newest five: the difference is what a noted turn now
/// carries more.
#[test]
fn the_history_at_every_cap_is_the_same_with_a_note_and_bounded() {
    let _one = crate::provider_worker::tests::one_thread();
    if !up_for(100) {
        return;
    }
    let owner = "synthetic-owner-w";
    let json = |history: &[Message]| serde_json::to_vec(history).unwrap().len();
    let both = crate::thread::RoomTold {
        lines: true,
        lamps: true,
    };
    let mut sizes = Vec::new();
    for full in [true, false] {
        let (five, twelve) = {
            let mut thread = crate::thread::THREAD.lock().unwrap();
            thread.forget();
            for n in 0..12u64 {
                let at = ago(100 - n * 5);
                let request = n + 1;
                if full {
                    let long = "a".repeat(5_000);
                    thread.written_for(request, &long, Some(owner));
                    thread.person(&long, true, at);
                    thread.line_of(request, &long);
                    for call in 0..8 {
                        thread.called(
                            request,
                            &format!("{}{call}", "n".repeat(63)),
                            &serde_json::json!({ "a": "a".repeat(240) }),
                        );
                    }
                    thread.lamp_for(request, &long, at, Some(owner));
                } else {
                    thread.person(&"b".repeat(300), true, at);
                    thread.lamp_for(request, &"c".repeat(400), at, Some(owner));
                }
            }
            let now = Instant::now();
            let told = |most| {
                json(&history_told(
                    thread.recent_for_chat(Some(owner), now, HISTORY_WITHIN, most, both),
                    false,
                ))
            };
            (told(5), told(HISTORY_EXCHANGES))
        };
        let note = format!(
            "{}{}\n",
            crate::conversation_summary::HEADING,
            "a".repeat(crate::conversation_summary::MAX_BYTES)
        );
        let (_, plain) = told_to(owner, ("", None));
        let (summary, noted) = told_to(owner, (&note, Some((1, 1))));
        assert_eq!(noted, plain, "a note never changes the history");
        // Each exchange: the person's words and the lamp's, and, at every
        // cap, its written note, the calls and their eight results.
        assert_eq!(plain.len(), HISTORY_EXCHANGES * if full { 12 } else { 2 });
        assert!(summary.len() <= note.len(), "{}", summary.len());
        eprintln!(
            "#11506 history JSON bytes, {}: twelve {twelve}, newest five {five}, note told {}",
            if full { "every cap" } else { "plain talk" },
            summary.len()
        );
        sizes.push((five, twelve, summary.len()));
    }
    // The figures in the PR and docs/conversation-thread.md.
    assert_eq!(sizes, [(29_150, 64_577, 6_685), (3_816, 9_157, 6_685)]);
    crate::thread::THREAD.lock().unwrap().forget();
}
