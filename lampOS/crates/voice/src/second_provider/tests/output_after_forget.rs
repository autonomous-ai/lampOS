//! A forget starts a fresh tool and answer context.
use super::*;

/// What lamp-actions tells the voice of each call here, as its socket
/// answers (`lamp_actions::Outcome::line_for`): a done
/// change with `"next"` and `"say"`, a refusal, an "already", and anyone
/// else's call.
fn told(name: &str) -> Value {
    let short = |result: &str, say: &str| json!({"result": result, "next": crate::second_provider::probe::tools::SHORT_NEXT, "say": say});
    match name {
        "light_brighter" => short("My light is a step brighter.", "Brighter."),
        "light_dimmer" => short("My light is a step dimmer.", "Dimmer."),
        "volume_down" => short("My volume is now 50 out of 100; it was 70.", "Quieter."),
        "light_warmer" => {
            json!({"error": "I asked for it but could not confirm my light changed."})
        }
        "light_colour" => json!({"result": "My light is already orange."}),
        // An "already" from today's lamp-actions: marked, with its own words
        // (the first builder on #4710, 17:35).
        "light_cooler" => {
            json!({"result": "My light is already as cool as it goes.", "already": true, "next": "Nothing changed: it already was so.", "say": "I'm already as cool as I go."})
        }
        // lamp-actions' schedule, committed (`schedule.rs`'s answer).
        "set_timer" => {
            json!({"status": "committed", "id": 1, "due_unix_ms": 1_792_454_700_000_u64, "local": "2026-10-31T07:52:00+07:00", "clock": "07:52"})
        }
        _ => json!({"ok": true}),
    }
}

/// One turn as it went.
#[derive(Debug, PartialEq)]
struct Went {
    /// What was said, as `said:` labels.
    said: Vec<String>,
    /// The chat rounds asked.
    asked: usize,
    /// The calls run.
    ran: usize,
}

fn turn_noted_with(
    heard: &str,
    first: Vec<net::Result<ChatEvent>>,
    later: Vec<Vec<net::Result<ChatEvent>>>,
    answer_for: fn(&str) -> Value,
) -> (Went, Vec<String>) {
    let (speech_ready, mut speech) = mpsc::unbounded_channel();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(std::iter::once(first).chain(later).collect()),
        speech_ready: Some(speech_ready),
        ..Script::default()
    });
    let ran: Calls = Arc::default();
    let seen = ran.clone();
    let tools: ToolRunner = Arc::new(move |_, heard, name, args| {
        let answer = answer_for(&name);
        seen.lock().unwrap().push((name, args, heard));
        Box::pin(async move { answer })
    });
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false);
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
    let said: Vec<String> = labels
        .into_iter()
        .filter(|label| label.starts_with("said:"))
        .collect();
    // Every synthesized piece has exactly one transcript label.
    let mut voiced = Vec::new();
    while let Ok(line) = speech.try_recv() {
        voiced.push(format!("said:{line}"));
    }
    voiced.sort();
    let mut labelled: Vec<String> = said
        .iter()
        .map(|line| format!("said:{}", line.trim_start_matches("said:").trim()))
        .collect();
    labelled.sort();
    assert_eq!(voiced, labelled);
    let asked = script.asked.lock().unwrap();
    let notes: Vec<String> = asked
        .iter()
        .flatten()
        .filter_map(|message| {
            message
                .content
                .as_ref()
                .and_then(|content| content.as_str())
        })
        .filter(|content| content.starts_with("(For you to know"))
        .map(str::to_owned)
        .collect();
    let went = Went {
        said,
        asked: asked.len(),
        ran: ran.lock().unwrap().len(),
    };
    (went, notes)
}

fn calling(names: &[&str]) -> Vec<net::Result<ChatEvent>> {
    let calls = names
        .iter()
        .enumerate()
        .map(|(at, name)| call(&format!("c{at}"), name, json!({})))
        .collect();
    vec![Ok(ChatEvent::ToolCalls(calls)), Ok(ChatEvent::Done)]
}

fn said(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| format!("said:{line}")).collect()
}

#[test]
fn a_forget_reopens_keep_offers_and_checks_new_unbacked_claims() {
    assert!(crate::remember::offers_a_keep(
        "Would you like me to remember your preference?"
    ));
    assert!(crate::remember::claims_a_keep("I've remembered that.", true) == Some(true));
    assert!(
        crate::remember::claims_a_keep("I've saved that timer for five minutes.", true)
            == Some(true)
    );
    for (prior, reply, later, expected_rounds, expected_said) in [
        (
            "remember",
            "Would you like me to remember your preference?",
            None,
            3,
            "Would you like me to remember your preference?",
        ),
        (
            "remember",
            "I've remembered that.",
            Some("I have not kept anything new."),
            4,
            "I have not kept anything new.",
        ),
        (
            "set_timer",
            "I've saved that timer for five minutes.",
            None,
            3,
            "I've saved that timer for five minutes.",
        ),
    ] {
        let mut following = vec![calling(&["forget"]), vec![text(reply), Ok(ChatEvent::Done)]];
        if let Some(later) = later {
            following.push(vec![text(later), Ok(ChatEvent::Done)]);
        }
        let (went, _) = turn_noted_with(
            "Remember that preference, set a timer, then forget the preference.",
            calling(&[prior]),
            following,
            |name| match name {
                "remember" => json!({"remembered": true}),
                "forget" => json!({"forgotten": true}),
                _ => told(name),
            },
        );
        assert_eq!(went.asked, expected_rounds, "{prior}: {went:?}");
        assert_eq!(went.ran, 2, "{went:?}");
        assert_eq!(went.said, said(&[expected_said]), "{prior}: {went:?}");
    }
}

#[test]
fn a_forget_gives_the_fresh_context_its_own_keep_claim_correction() {
    let mut first = vec![text("I've remembered that.")];
    first.extend(calling(&["forget"]));
    let (went, _) = turn_noted_with(
        "Forget that preference.",
        first,
        vec![
            vec![text("I've remembered that."), Ok(ChatEvent::Done)],
            vec![text("I have not kept anything new."), Ok(ChatEvent::Done)],
        ],
        |_| json!({"forgotten": true}),
    );
    assert_eq!(went.asked, 3, "{went:?}");
    assert_eq!(went.ran, 1, "{went:?}");
    assert_eq!(went.said, said(&["I have not kept anything new."]));
}
