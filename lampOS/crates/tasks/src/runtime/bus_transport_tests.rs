use super::*;

const WAIT: Duration = Duration::from_secs(3);

fn voice() -> service::Caller {
    service::Caller {
        pid: std::process::id(),
        uid: 0,
        unit: Some(VOICE.into()),
    }
}

#[test]
fn private_calls_retry_once_and_goal_tracks_question_then_confirmed_stop() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let bus = Bus::new(dir.path()).unwrap();
    let server = service::Server::bind_private_for_test(
        &bus,
        "tasks/status",
        &stem("status"),
        "tasks",
        &writers("status"),
        voice(),
    )
    .unwrap();
    let run = action::Server::bind_private_for_test(
        &bus,
        "tasks/run",
        "lamp_msgs/TasksRun",
        "tasks",
        &writers("confirm"),
        voice(),
    )
    .unwrap();
    let mut bridge = Bridge {
        services: vec![Endpoint {
            op: "status",
            server,
        }],
        run,
        watch: true,
        port: None,
        calls: vec![],
        confirmations: vec![],
        active: BTreeMap::new(),
        answers: VecDeque::new(),
    };
    let current = Mutex::new(Report {
        actions: BTreeMap::from([(3, ("question", Some(9))), (4, ("answered", Some(10)))]),
        updated: Instant::now(),
        summary: json!({"store_id":"store","revision":2}),
        requests: 0,
        cli_busy: false,
        status: None,
        reads: None,
        set_up: None,
        watched: vec![],
        prompts: BTreeMap::new(),
    });
    let (owner, rx) = mpsc::sync_channel(1);
    let client = thread::spawn(move || {
        let mut status =
            service::Client::new_private(&bus, "tasks/status", &stem("status"), "voice").unwrap();
        for _ in 0..2 {
            assert_eq!(
                status.call("read", &json!({}), WAIT).unwrap()["session_id"],
                "private-session"
            );
        }
        let mut action =
            action::Client::new_private(&bus, "tasks/run", "lamp_msgs/TasksRun", "voice").unwrap();
        let goal = json!({"op":"confirm","id":3,"guard":{"store_id":"store","revision":1,"request_id":"confirm"},"prepared_digest":"digest","session_id":"private-session"});
        let key = action.goal("start", &goal, WAIT).unwrap().unwrap();
        let feedback = action.feedback(WAIT).unwrap().unwrap();
        assert_eq!(feedback.goal_id, key);
        assert_eq!(
            feedback.body,
            json!({"id":3,"state":"question","observation_id":9,"changes":null,"working_s":null})
        );
        assert!(action.cancel("first", &key, WAIT).is_err());
        assert!(action.status().unwrap().contains(&key));
        action.cancel("again", &key, WAIT).unwrap();
        let result = action.result(WAIT).unwrap().unwrap();
        assert_eq!(result.goal_id, key);
        assert!(matches!(result.outcome, Outcome::Cancelled));
        assert!(!action.status().unwrap().contains(&key));
        assert!(action.result(Duration::from_millis(20)).unwrap().is_none());
        let mut next = goal;
        next["id"] = json!(4);
        next["guard"]["request_id"] = json!("second");
        let key = action.goal("second", &next, WAIT).unwrap().unwrap();
        let result = action.result(WAIT).unwrap().unwrap();
        assert_eq!(result.goal_id, key);
        assert_eq!(result.outcome, Outcome::Succeeded);
        assert_eq!(
            result.body,
            json!({"id":4,"state":"answered","observation_id":10,"changes":null,"working_s":null})
        );
    });
    let mut operations = Vec::new();
    while !client.is_finished() {
        bridge.tick(&owner, &current);
        if let Ok(work) = rx.try_recv() {
            operations.push(work.request.name());
            let reply = match work.request {
                Request::Status {} => json!({"ok":true,"session_id":"private-session"}),
                Request::Confirm { id, .. } => {
                    assert_eq!(work.route, Route::Voice);
                    json!({"ok":true,"id":id})
                }
                Request::Stop { id: 3, .. } => {
                    assert_eq!(work.route, Route::Voice);
                    if operations.len() == 3 {
                        json!({"stop":"unconfirmed"})
                    } else {
                        json!({"stop":"stopped"})
                    }
                }
                other => panic!("unexpected {}", other.name()),
            };
            work.response.send(Ok(reply)).unwrap();
        }
        thread::sleep(Duration::from_millis(2));
    }
    client.join().unwrap();
    assert_eq!(operations, ["status", "confirm", "stop", "stop", "confirm"]);
    assert!(bridge.active.is_empty());
}

#[test]
fn all_endpoints_bind_beside_the_existing_status_publisher() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let bus = Bus::new(dir.path()).unwrap();
    let _out = bus
        .publisher_declared(TaskStatus::TOPIC, &TaskStatus::declaration(), "tasks")
        .unwrap();
    let bridge = Bridge::bind(&bus, true, true, None).unwrap();
    assert_eq!(
        bridge.services.len(),
        READS.len() + VOICE_OPS.len() + APP.len()
    );
    assert!(Bridge::bind(&bus, true, true, None).is_err());
    drop(bridge);
    let without_app = Bridge::bind(&bus, false, true, None).unwrap();
    assert_eq!(without_app.services.len(), READS.len() + VOICE_OPS.len());
}
