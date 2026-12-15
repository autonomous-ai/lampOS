//! A text from the Autonomous app through `pai-cloud`'s real bus wiring
//! (#1673, `docs/messages.md`): `chat.send` is acked with a run and put on
//! `chat/in`, and what a voice sends back on `chat/out` comes out as V1's
//! `chat.event` data. A voice of the test's own stands in for the lamp's.
use pai_bus::Bus;
use pai_cloud::answer::{Lamp, answer};
use pai_cloud::lamp::{Places, Real, Ring, Texts, Wifi};
use pai_msgs::{ChatIn, ChatOut, ChatPart, MessageOut};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A lamp on its own bus under `/tmp` (a socket's path must be short),
/// texts taken or not.
fn lamp(name: &str, texting: bool) -> (Real, PathBuf) {
    let root = PathBuf::from(format!("/tmp/lct-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bus_root = root.join("bus");
    std::fs::create_dir_all(&bus_root).unwrap();
    let lamp = Real {
        places: Places {
            actions: root.join("call.sock"),
            proc: root.join("proc"),
            sys: root.join("sys"),
            etc: root.join("etc"),
            run: root.join("run"),
        },
        bus: Some(Bus::new(&bus_root).unwrap()),
        device_id: "d-42".into(),
        build: Default::default(),
        wifi: Wifi::default(),
        ring: Ring::default(),
        texts: Texts::on(texting),
        reports: None,
        skills: None,
        changes: None,
        photos: None,
        faces: None,
        schedule: None,
        update_page: false,
        update_checks: Default::default(),
        restart: None,
        make_skill: None,
        share: None,
        services: None,
        control: None,
        consent: None,
        desk_noticing: None,
        privacy_light: None,
        monitor: None,
        devices: None,
        apps: None,
        upload: None,
        attachments: None,
        shutdown: None,
        harness_sign_in: None,
    };
    (lamp, bus_root)
}

/// The `chat.event`s' data the lamp gives within a second, until `enough`.
fn events_until(lamp: &mut Real, enough: usize) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(1);
    let mut events = Vec::new();
    while events.len() < enough && Instant::now() < until {
        events.extend(lamp.chat_events(pai_cloud::chat::now_ms()));
        std::thread::sleep(Duration::from_millis(5));
    }
    events
}

#[test]
fn a_text_goes_on_the_bus_and_its_answer_comes_back_as_v1s_chat_events() {
    let (mut lamp, bus_root) = lamp("answer", true);
    let voice = Bus::new(&bus_root).unwrap();
    let mut heard = voice
        .subscribe_typed(ChatIn::TOPIC, "voice", ChatIn::TYPE)
        .unwrap();
    let mut says = voice
        .publisher_declared(ChatOut::TOPIC, &ChatOut::declaration(), "voice")
        .unwrap();

    let ack = answer(
        &mut lamp,
        "chat.send",
        &json!({"message": "What time is it?", "session_id": "s1"}),
    )
    .unwrap()
    .unwrap();
    let run = ack["run_id"].as_str().unwrap().to_owned();
    assert_eq!(ack["session_id"], "s1");

    let message = heard
        .recv(Duration::from_secs(1))
        .unwrap()
        .expect("the text on chat/in");
    // Meaningful as long as its run waits, and passed over after: a text
    // the app has given up on is never answered (the reviewer on #1713).
    assert_eq!(
        message.header.expires_ms,
        Some(pai_msgs::CHAT_ANSWER_WITHIN.as_millis() as u64)
    );
    let text: ChatIn = message.parse().unwrap();
    assert_eq!(text.run_id, run);
    assert_eq!(text.text, "What time is it?");
    assert!(!text.speak);

    for (part, words) in [
        (ChatPart::Delta, "It's "),
        (ChatPart::Delta, "six."),
        (ChatPart::Final, "It's six."),
    ] {
        says.publish_json(
            pai_ipc::monotonic_us(),
            &ChatOut {
                run_id: Some(run.clone()),
                session_id: Some("s1".into()),
                part,
                text: words.into(),
            },
        )
        .unwrap();
    }
    let events = events_until(&mut lamp, 2);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0]["event"]["type"], "assistant_delta");
    assert_eq!(events[0]["event"]["summary"], "It's six.");
    assert_eq!(events[1]["event"]["type"], "chat_response");
    assert_eq!(events[1]["event"]["state"], "final");
    assert_eq!(events[1]["event"]["detail"]["message"], "It's six.");
    assert_eq!(events[1]["run_id"], run.as_str());
    assert_eq!(events[1]["session_id"], "s1");
}

#[test]
fn with_nothing_listening_a_text_is_refused_at_once_and_off_it_is_not_here() {
    let (mut lamp, _) = lamp("nobody", true);
    assert_eq!(
        answer(&mut lamp, "chat.send", &json!({"message": "hi"})),
        Err(pai_cloud::chat::NOBODY.to_owned())
    );
    let (mut lamp, _) = lamp_off();
    assert!(!lamp.texting());
    assert_eq!(
        answer(&mut lamp, "chat.send", &json!({"message": "hi"})),
        Err(pai_cloud::wire::not_here("chat.send"))
    );
}

fn lamp_off() -> (Real, PathBuf) {
    lamp("off", false)
}

#[test]
fn task_news_comes_out_with_no_text_asked_first() {
    let (mut lamp, bus_root) = lamp("news", true);
    // The lamp listens from its first look.
    assert!(lamp.chat_events(pai_cloud::chat::now_ms()).is_empty());
    let mut says = Bus::new(&bus_root)
        .unwrap()
        .publisher_declared(ChatOut::TOPIC, &ChatOut::declaration(), "voice")
        .unwrap();
    says.publish_json(
        pai_ipc::monotonic_us(),
        &ChatOut {
            run_id: None,
            session_id: None,
            part: ChatPart::TaskNews,
            text: "Claude Code finished the report.".into(),
        },
    )
    .unwrap();
    let events = events_until(&mut lamp, 1);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["event"]["type"], "task_news");
    assert!(events[0].get("run_id").is_none());
}

/// The skills' lines heard on `messages/out` within a second, given.
fn lines_until(lamp: &mut Real, enough: usize) -> Vec<pai_cloud::unasked::Piece> {
    let until = Instant::now() + Duration::from_secs(1);
    let mut due = Vec::new();
    while due.len() < enough && Instant::now() < until {
        due.extend(lamp.unasked(pai_cloud::chat::now_ms(), true).due);
        std::thread::sleep(Duration::from_millis(5));
    }
    due
}

/// The eyes' who socket at `socket`, a stand-in: `{"tellable_check":[ids]}`
/// answered by whether each id is that of one of the names it is given, as
/// the eyes check them (#10152); the names, to change as the test goes.
fn eyes(socket: &std::path::Path) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    let yes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let names = std::sync::Arc::clone(&yes);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let ask: Value = serde_json::from_str(&line).unwrap_or_default();
            let ids: Vec<String> = ask["tellable_check"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            let tellable = pai_msgs::known::tellable_among(&names.lock().unwrap(), &ids);
            let _ = writeln!(stream, "{}", json!({ "tellable": tellable }));
        }
    });
    yes
}

/// #2562: guard mode's named text off the bus goes named only while the
/// broker is there to take it and the eyes, asked on their who socket as it
/// goes (#10152), still say each one named said yes. A yes taken back while the text
/// waited on the bus, before pai-cloud first read it, sends it unnamed even
/// connected; one that comes while the broker is away is held, and goes
/// later unnamed. The journal says each once.
#[test]
fn a_named_text_goes_named_only_while_its_yes_stands_as_it_goes() {
    let (mut lamp, bus_root) = lamp("unasked-named", true);
    let socket = bus_root.with_file_name("who.sock");
    let yes = eyes(&socket);
    *yes.lock().unwrap() = vec!["Minh".to_owned()];
    lamp.texts = Texts::on(true).checking_names_at(Some(socket.clone()));
    assert!(lamp.unasked(pai_cloud::chat::now_ms(), true).due.is_empty());
    let skills = Bus::new(&bus_root).unwrap();
    let mut texts = skills
        .publisher_declared(MessageOut::TOPIC, &MessageOut::declaration(), "skills")
        .unwrap();
    let named = "Minh came in at 18:10 and was here for about 2 minutes.";
    let unnamed =
        "Someone you've introduced me to came in at 18:10 and was here for about 2 minutes.";
    let out = MessageOut {
        from: "skill:guard-mode".into(),
        text: named.into(),
        unnamed: Some(unnamed.into()),
        named: vec![pai_msgs::known::person_id("Minh")],
    };
    let said = |event: &Value| {
        (
            event["summary"].as_str().unwrap().to_owned(),
            event["detail"]["message"].as_str().unwrap().to_owned(),
        )
    };
    // The yes stands: named.
    texts.publish_json(pai_ipc::monotonic_us(), &out).unwrap();
    let due = lines_until(&mut lamp, 1);
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(said(&due[0].data["event"]), (named.into(), named.into()));
    // Published with the yes; taken back before pai-cloud reads it off
    // the bus; then read, connected: unnamed, summary and detail both.
    texts.publish_json(pai_ipc::monotonic_us(), &out).unwrap();
    *yes.lock().unwrap() = vec!["Lan".to_owned()];
    let until = Instant::now() + Duration::from_secs(1);
    let mut heard = pai_cloud::unasked::Heard::default();
    while heard.due.is_empty() && Instant::now() < until {
        heard = lamp.unasked(pai_cloud::chat::now_ms(), true);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(heard.due.len(), 1, "{:?}", heard.due);
    let event = &heard.due[0].data["event"];
    assert_eq!(said(event), (unnamed.into(), unnamed.into()));
    assert!(!event.to_string().contains("Minh"), "{event}");
    assert_eq!(heard.lines, [pai_cloud::unasked::NOT_CONFIRMED]);
    // The broker away, the yes back: held, and later sent unnamed.
    *yes.lock().unwrap() = vec!["Minh".to_owned()];
    texts.publish_json(pai_ipc::monotonic_us(), &out).unwrap();
    let until = Instant::now() + Duration::from_secs(1);
    let mut lines = Vec::new();
    while lines.is_empty() && Instant::now() < until {
        let heard = lamp.unasked(pai_cloud::chat::now_ms(), false);
        assert!(heard.due.is_empty());
        lines = heard.lines;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(lines, [pai_cloud::unasked::HELD_UNNAMED]);
    let heard = lamp.unasked(pai_cloud::chat::now_ms(), true);
    assert!(heard.lines.is_empty(), "said once: {:?}", heard.lines);
    assert_eq!(heard.due.len(), 1, "{:?}", heard.due);
    assert_eq!(
        said(&heard.due[0].data["event"]),
        (unnamed.into(), unnamed.into())
    );
    // No who socket for pai-cloud: never named.
    lamp.texts = Texts::on(true);
    lamp.unasked(pai_cloud::chat::now_ms(), true);
    texts.publish_json(pai_ipc::monotonic_us(), &out).unwrap();
    let due = lines_until(&mut lamp, 1);
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(
        said(&due[0].data["event"]),
        (unnamed.into(), unnamed.into())
    );
}

/// A skill's line on `messages/out`, as `pai-skills` publishes it, comes
/// off the bus as a `task_news` event with no run and the text whole;
/// without texts taken, none is.
#[test]
fn a_skills_line_on_messages_out_comes_off_the_bus_as_task_news() {
    for texting in [true, false] {
        let name = if texting { "unasked" } else { "unasked-off" };
        let (mut lamp, bus_root) = lamp(name, texting);
        // Listening first, as from the start.
        assert!(lamp.unasked(pai_cloud::chat::now_ms(), true).due.is_empty());
        let skills = Bus::new(&bus_root).unwrap();
        let mut texts = skills
            .publisher_declared(MessageOut::TOPIC, &MessageOut::declaration(), "skills")
            .unwrap();
        let text = "Someone was at your desk at 14:31, for about 2 minutes.";
        texts
            .publish_json(
                pai_ipc::monotonic_us(),
                &MessageOut {
                    from: "skill:guard-mode".into(),
                    text: text.into(),
                    unnamed: None,
                    named: Vec::new(),
                },
            )
            .unwrap();
        if !texting {
            // Without texts taken it never listens on `messages/out`, so
            // nothing can come: one look, not a second of them (#1806).
            assert!(
                skills
                    .subscribers(MessageOut::TOPIC)
                    .unwrap()
                    .iter()
                    .all(|listener| !listener.socket.starts_with("cloud")),
            );
            let due = lamp.unasked(pai_cloud::chat::now_ms(), true).due;
            assert!(due.is_empty(), "{due:?}");
            continue;
        }
        let due = lines_until(&mut lamp, 1);
        assert_eq!(due.len(), 1, "{due:?}");
        assert_eq!(due[0].skill, "guard-mode");
        let data = &due[0].data;
        assert!(data.get("run_id").is_none());
        assert_eq!(data["event"]["type"], "task_news");
        assert_eq!(data["event"]["summary"], text);
        assert_eq!(data["event"]["detail"]["message"], text);
        assert!(data["event"]["id"].as_str().unwrap().starts_with("evt-"));
        assert!(data["event"]["time"].is_string());
    }
}

/// A line another publisher puts on `messages/out` (a `pai-bus` publish
/// from a shell, a test tool) is not sent, and the journal names the
/// publisher once, never the text; `pai-skills`' line after it is.
#[test]
fn a_line_from_another_publisher_on_messages_out_is_not_sent() {
    let (mut lamp, bus_root) = lamp("unasked-elsewhere", true);
    assert!(lamp.unasked(pai_cloud::chat::now_ms(), true).due.is_empty());
    let bus = Bus::new(&bus_root).unwrap();
    let line = |text: &str| MessageOut {
        from: "skill:guard-mode".into(),
        text: text.into(),
        unnamed: None,
        named: Vec::new(),
    };
    let mut shell = bus
        .publisher_declared(
            MessageOut::TOPIC,
            &MessageOut::declaration(),
            "lamp_bus_cli",
        )
        .unwrap();
    for _ in 0..2 {
        shell
            .publish_json(pai_ipc::monotonic_us(), &line("Someone was at your desk."))
            .unwrap();
    }
    // The skill's line after them, on the same socket: once it is due, the
    // shell's two have been read before it, not a second of quiet (#1806).
    let mut skills = bus
        .publisher_declared(MessageOut::TOPIC, &MessageOut::declaration(), "skills")
        .unwrap();
    skills
        .publish_json(pai_ipc::monotonic_us(), &line("From the skill."))
        .unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let mut journal = Vec::new();
    let mut due = Vec::new();
    while due.is_empty() {
        assert!(Instant::now() < until, "the skill's line never came");
        let heard = lamp.unasked(pai_cloud::chat::now_ms(), true);
        journal.extend(heard.lines);
        due.extend(heard.due);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(journal.len(), 1, "{journal:?}");
    assert!(journal[0].contains("lamp_bus_cli"), "{journal:?}");
    assert!(!journal[0].contains("desk"), "{journal:?}");
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(due[0].data["event"]["detail"]["message"], "From the skill.");
}

/// A lamp carrying skills' lines only (`PAI_SKILL_MESSAGES=on`,
/// `PAI_MESSAGES` unset, #1685).
fn lamp_skill_lines_only(name: &str) -> (Real, PathBuf) {
    let (mut lamp, bus_root) = lamp(name, false);
    lamp.texts = Texts::on(false).carrying_skill_lines(true);
    (lamp, bus_root)
}

/// #1685: with skills' lines carried and texts not taken, `pai-skills`'
/// line on `messages/out` comes off the bus as with `PAI_MESSAGES=on`, a
/// `task_news` event with no run, and another publisher's is still not
/// sent, the journal naming it once.
#[test]
fn with_only_skills_lines_carried_a_skills_line_comes_off_the_bus_and_no_other() {
    let (mut lamp, bus_root) = lamp_skill_lines_only("skill-lines");
    assert!(!lamp.texting());
    assert!(lamp.skill_lines());
    // Listening first, as from the start.
    assert!(lamp.unasked(pai_cloud::chat::now_ms(), true).due.is_empty());
    let bus = Bus::new(&bus_root).unwrap();
    let line = |text: &str| MessageOut {
        from: "skill:guard-mode".into(),
        text: text.into(),
        unnamed: None,
        named: Vec::new(),
    };
    let mut shell = bus
        .publisher_declared(
            MessageOut::TOPIC,
            &MessageOut::declaration(),
            "lamp_bus_cli",
        )
        .unwrap();
    shell
        .publish_json(pai_ipc::monotonic_us(), &line("Someone was at your desk."))
        .unwrap();
    let mut skills = bus
        .publisher_declared(MessageOut::TOPIC, &MessageOut::declaration(), "skills")
        .unwrap();
    let text = "Someone was at your desk at 14:31, for about 2 minutes.";
    skills
        .publish_json(pai_ipc::monotonic_us(), &line(text))
        .unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let mut journal = Vec::new();
    let mut due = Vec::new();
    while due.is_empty() {
        assert!(Instant::now() < until, "the skill's line never came");
        let heard = lamp.unasked(pai_cloud::chat::now_ms(), true);
        journal.extend(heard.lines);
        due.extend(heard.due);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(journal.len(), 1, "{journal:?}");
    assert!(journal[0].contains("lamp_bus_cli"), "{journal:?}");
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(due[0].skill, "guard-mode");
    let data = &due[0].data;
    assert!(data.get("run_id").is_none());
    assert_eq!(data["event"]["type"], "task_news");
    assert_eq!(data["event"]["summary"], text);
    assert_eq!(data["event"]["detail"]["message"], text);
}

/// #1685: with skills' lines carried and texts not taken, nothing else of
/// the texts' is: `chat.send` is refused as a kind this lamp lacks and
/// nothing goes onto `chat/in`; the voice's task news on `chat/out` is not
/// listened for, so none comes out.
#[test]
fn with_only_skills_lines_carried_no_text_goes_in_and_no_voice_news_comes_out() {
    let (mut lamp, bus_root) = lamp_skill_lines_only("skill-lines-only");
    let voice = Bus::new(&bus_root).unwrap();
    let mut heard = voice
        .subscribe_typed(ChatIn::TOPIC, "voice", ChatIn::TYPE)
        .unwrap();
    assert_eq!(
        answer(&mut lamp, "chat.send", &json!({"message": "hi"})),
        Err(pai_cloud::wire::not_here("chat.send"))
    );
    assert!(
        heard.recv(Duration::from_millis(100)).unwrap().is_none(),
        "nothing on chat/in"
    );
    // A look as the session's tick would take, then the voice's news.
    assert!(lamp.chat_events(pai_cloud::chat::now_ms()).is_empty());
    let mut says = voice
        .publisher_declared(ChatOut::TOPIC, &ChatOut::declaration(), "voice")
        .unwrap();
    says.publish_json(
        pai_ipc::monotonic_us(),
        &ChatOut {
            run_id: None,
            session_id: None,
            part: ChatPart::TaskNews,
            text: "Claude Code finished the report.".into(),
        },
    )
    .unwrap();
    let events = events_until(&mut lamp, 1);
    assert!(events.is_empty(), "{events:?}");
    assert!(
        voice
            .subscribers(ChatOut::TOPIC)
            .unwrap()
            .iter()
            .all(|listener| !listener.socket.starts_with("cloud")),
        "pai-cloud never listens on chat/out"
    );
}
