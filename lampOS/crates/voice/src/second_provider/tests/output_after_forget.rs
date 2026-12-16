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
    let confirmed = later.iter().flatten().any(|event| matches!(event, Ok(ChatEvent::ToolCalls(calls)) if calls.iter().any(|c| c.name == "forget")));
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
    .announcing(false)
    .for_limit_language(None);
    let labels = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let mut lines = vec![
                crate::spoken_stop::LINE,
                crate::make_skill_local::WONT_MAKE_LINE,
            ];
            for line in lamp_actions::SAID_LINES
                .into_iter()
                .chain([LIMIT_TIMER_DONE, LIMIT_REMINDER_DUE])
                .chain(crate::second_provider::limit_local::time_pieces())
            {
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
            check_startup_lines(&engine, &script, &lines).await;
            for line in lines {
                assert_eq!(speech.try_recv().unwrap(), line);
            }
            if confirmed {
                engine = start_confirmed_forget(engine);
            } else {
                engine.submit(start(1));
            }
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
        .map(|(at, name)| {
            call(
                &format!("c{at}"),
                name,
                if *name == "forget" {
                    json!({"source_id": 7})
                } else {
                    json!({})
                },
            )
        })
        .collect();
    vec![Ok(ChatEvent::ToolCalls(calls)), Ok(ChatEvent::Done)]
}

fn said(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| format!("said:{line}")).collect()
}

#[test]
fn a_forget_reopens_keep_offers_without_a_second_judge() {
    let offer = "Would you like me to remember your preference?";
    let (went, _) = turn_noted_with(
        "Remember that preference, then forget it.",
        calling(&["remember"]),
        vec![calling(&["forget"]), vec![text(offer), Ok(ChatEvent::Done)]],
        |name| match name {
            "remember" => json!({"remembered":true}),
            "forget" => json!({"forgotten":true}),
            _ => unreachable!(),
        },
    );
    assert_eq!(went.ran, 2);
    assert_eq!(went.asked, 3);
    assert_eq!(went.said, said(&[offer]));
}

#[test]
fn words_streamed_after_call_start_cannot_preempt_its_result() {
    for (heard, name, expected, rounds) in [
        ("Make it brighter.", "light_brighter", "Brighter.", 1),
        (
            "Make it cooler.",
            "light_cooler",
            "I'm already as cool as I go.",
            1,
        ),
        (
            "Make it warmer.",
            "light_warmer",
            "I couldn't change it.",
            2,
        ),
    ] {
        let mut first = vec![Ok(ChatEvent::Calling(name.to_owned())), text("All done!")];
        first.extend(calling(&[name]));
        first.insert(first.len() - 1, text("It worked!"));
        let (went, _) = turn_noted_with(
            heard,
            first,
            vec![vec![text("I couldn't change it."), Ok(ChatEvent::Done)]],
            told,
        );
        assert_eq!(went.said, said(&[expected]), "{name}");
        assert_eq!((went.ran, went.asked), (1, rounds));
    }
}
