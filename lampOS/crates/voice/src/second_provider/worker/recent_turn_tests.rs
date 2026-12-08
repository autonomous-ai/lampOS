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
    let mut history = thread_and_history_in(
        16_384,
        None,
        Some("synthetic-a"),
        None,
        false,
        true,
        |_, _, _| (String::new(), None),
    )
    .1;
    history.push(Message::user("Where is the parcel?"));
    let body = chat.wire(&history).2;
    assert_eq!(body["messages"][0]["content"], passage);
    assert_eq!(body["messages"][2]["content"], "Where is the parcel?");
    for scope in [None, Some("synthetic-b")] {
        let other = thread_and_history_in(16_384, None, scope, None, true, true, |_, _, _| {
            (String::new(), None)
        })
        .1;
        assert!(!chat.wire(&other).2.to_string().contains("violet"));
    }
    crate::thread::THREAD
        .lock()
        .unwrap()
        .close_conversation(now);
    let stopped = thread_and_history_in(
        16_384,
        None,
        Some("synthetic-a"),
        None,
        false,
        true,
        |_, _, _| (String::new(), None),
    )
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
        let old = history_told(
            thread.recent_for(None, now, HISTORY_WITHIN, 12),
            false,
            false,
        );
        std::hint::black_box(serde_json::to_vec(&old).unwrap());
        before.push(started.elapsed().as_nanos());
        let started = Instant::now();
        let new = history_told(
            thread.recent_for_chat(None, now, HISTORY_WITHIN, 12, None, false),
            false,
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
