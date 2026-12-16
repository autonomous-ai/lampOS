use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

const WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::ZERO;
const NAME: &str = "test/work";
const STEM: &str = "pai_msgs/Work";
struct Fixture(Bus);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = format!(
            "/tmp/act{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        fs::create_dir(&root).unwrap();
        Self(Bus::new(root).unwrap())
    }
    fn server(&self) -> io::Result<Server> {
        Server::bind_for_test(
            &self.0,
            NAME,
            STEM,
            "worker",
            &[Writer::new("lamp-test.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("lamp-test.service".into()),
            },
        )
    }
    fn client(&self) -> Client {
        Client::new(&self.0, NAME, STEM, "tester").unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.root()).unwrap();
    }
}

fn start(s: &mut Server, c: &mut Client, call: &str) -> String {
    thread::scope(|scope| {
        let submitted = scope.spawn(|| c.goal(call, &json!({"step":1}), WAIT).unwrap().unwrap());
        let goal = s.recv_goal(WAIT).unwrap().unwrap();
        assert_eq!(goal.caller.unit.as_deref(), Some("lamp-test.service"));
        assert_eq!(goal.call_id, call);
        assert_eq!(goal.body, json!({"step":1}));
        let id = s.accept(goal).unwrap();
        assert_eq!(submitted.join().unwrap(), id);
        id
    })
}

#[test]
fn legacy_action_stems_share_the_native_status_and_result() {
    for (server, client) in [
        ("lamp_msgs/Say", "pai_msgs/Say"),
        ("pai_msgs/TasksRun", "lamp_msgs/TasksRun"),
    ] {
        let f = Fixture::new();
        let mut s = Server::bind_for_test(
            &f.0,
            NAME,
            server,
            "worker",
            &[Writer::new("lamp-test.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("lamp-test.service".into()),
            },
        )
        .unwrap();
        let mut c = Client::new(&f.0, NAME, client, "tester").unwrap();
        let id = start(&mut s, &mut c, "one");
        assert_eq!(c.status().unwrap(), [id.clone()]);
        s.finish(&id, Outcome::Succeeded, &Value::Null).unwrap();
        assert_eq!(c.result(WAIT).unwrap().unwrap().goal_id, id);
    }
}

#[test]
fn single_server_and_refusal_leave_no_work() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    assert!(f.server().is_err());
    let mut c = f.client();
    thread::scope(|scope| {
        let reply = scope.spawn(|| c.goal("one", &Value::Null, WAIT).unwrap());
        let goal = s.recv_goal(WAIT).unwrap().unwrap();
        s.refuse(goal, "busy").unwrap();
        assert_eq!(reply.join().unwrap(), Err("busy".into()));
    });
    assert!(c.status().unwrap().is_empty());
    assert!(c.result(POLL).unwrap().is_none());
    drop(s);
    f.server().unwrap();
}

#[test]
fn feedback_in_order_and_one_result_per_goal() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    let mut c = f.client();
    let id = start(&mut s, &mut c, "one");
    let other = start(&mut s, &mut c, "two");
    assert_ne!(id, other);
    assert_eq!(c.status().unwrap(), [id.clone(), other.clone()]);
    for n in 1..=3 {
        s.feedback(&id, &json!(n)).unwrap();
    }
    s.finish(&id, Outcome::Succeeded, &json!(12)).unwrap();
    assert!(s.feedback(&id, &Value::Null).is_err());
    assert!(s.finish(&id, Outcome::Failed, &Value::Null).is_err());
    for n in 1..=3 {
        let feedback = c.feedback(WAIT).unwrap().unwrap();
        assert_eq!(feedback.goal_id, id);
        assert_eq!(feedback.body, n);
    }
    let result = c.result(WAIT).unwrap().unwrap();
    assert_eq!(result.goal_id, id);
    assert_eq!(result.outcome, Outcome::Succeeded);
    assert_eq!(result.body, 12);
    assert!(c.result(POLL).unwrap().is_none());
    assert_eq!(c.status().unwrap(), std::slice::from_ref(&other));
    s.finish(&other, Outcome::Failed, &Value::Null).unwrap();
    assert_eq!(c.result(WAIT).unwrap().unwrap().outcome, Outcome::Failed);
    assert!(c.status().unwrap().is_empty());
}

#[test]
fn cancellation_waits_for_actual_stop() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    let mut c = f.client();
    let id = start(&mut s, &mut c, "one");
    let watcher = f.client();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| tx.send(c.cancel("stop", &id, WAIT)).unwrap());
        let cancel = s.recv_cancel(WAIT).unwrap().unwrap();
        assert_eq!(cancel.goal_id, id);
        assert_eq!(cancel.caller.uid, 0);
        assert_eq!(watcher.status().unwrap(), std::slice::from_ref(&id));
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(50)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        s.finish(&id, Outcome::Cancelled, &Value::Null).unwrap();
        rx.recv_timeout(WAIT).unwrap().unwrap();
    });
    assert!(c.status().unwrap().is_empty());
    assert_eq!(c.result(WAIT).unwrap().unwrap().outcome, Outcome::Cancelled);
}

#[test]
fn vanished_client_does_not_block_the_next_goal() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    let id = start(&mut s, &mut f.client(), "one");
    s.feedback(&id, &json!(1)).unwrap();
    s.finish(&id, Outcome::Succeeded, &Value::Null).unwrap();
    let mut c = f.client();
    let next = start(&mut s, &mut c, "two");
    assert!(
        s.finish(
            &next,
            Outcome::Succeeded,
            &json!("x".repeat(crate::MOST_BYTES))
        )
        .is_err()
    );
    s.finish(&next, Outcome::Succeeded, &Value::Null).unwrap();
    assert_eq!(c.result(WAIT).unwrap().unwrap().goal_id, next);
    assert!(c.result(POLL).unwrap().is_none());
}

#[test]
fn private_goal_keeps_words_out_of_public_status_and_result() {
    let f = Fixture::new();
    let mut s = Server::bind_private_for_test(
        &f.0,
        NAME,
        STEM,
        "worker",
        &[Writer::new("lamp-test.service", "root")],
        Caller {
            pid: 1,
            uid: 0,
            unit: Some("lamp-test.service".into()),
        },
    )
    .unwrap();
    let mut c = Client::new_private(&f.0, NAME, STEM, "tester").unwrap();
    let id = thread::scope(|scope| {
        let submitted = scope.spawn(|| {
            c.goal("one", &json!("synthetic words"), WAIT)
                .unwrap()
                .unwrap()
        });
        let goal = s.recv_goal(WAIT).unwrap().unwrap();
        assert_eq!(goal.body, "synthetic words");
        let id = s.accept(goal).unwrap();
        assert_eq!(submitted.join().unwrap(), id);
        id
    });
    assert!(!id.contains("synthetic"));
    assert_eq!(c.status().unwrap(), std::slice::from_ref(&id));
    s.finish(&id, Outcome::Succeeded, &Value::Null).unwrap();
    let result = c.result(WAIT).unwrap().unwrap();
    assert_eq!(result.goal_id, id);
    assert!(result.body.is_null());
}

#[test]
fn cancel_checks_unit_and_uid_and_refusal_keeps_work_active() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    let mut c = f.client();
    let id = start(&mut s, &mut c, "one");
    let original = s.active[&id].owner.clone();
    for (call, unit, uid) in [
        ("other", "other.service", 0),
        ("user", "lamp-test.service", 1),
        ("busy", "lamp-test.service", 0),
    ] {
        s.active.get_mut(&id).unwrap().owner = Caller {
            pid: 2,
            uid,
            unit: Some(unit.into()),
        };
        thread::scope(|scope| {
            let cancelled = scope.spawn(|| c.cancel(call, &id, WAIT));
            let request = s.recv_cancel(WAIT).unwrap();
            if call == "busy" {
                assert!(request.is_some());
                s.refuse_cancel(&id, "still_running").unwrap();
            } else {
                assert!(request.is_none());
            }
            let error = cancelled.join().unwrap().unwrap_err();
            assert_ne!(error.kind(), io::ErrorKind::TimedOut);
        });
        assert_eq!(c.status().unwrap(), std::slice::from_ref(&id));
        assert!(c.result(POLL).unwrap().is_none());
    }
    s.active.get_mut(&id).unwrap().owner = original;
    s.finish(&id, Outcome::Succeeded, &Value::Null).unwrap();
}

#[test]
fn a_replayed_goal_gets_the_original_id_without_new_work() {
    let f = Fixture::new();
    let mut s = f.server().unwrap();
    let mut c = f.client();
    let id = start(&mut s, &mut c, "once");
    thread::scope(|scope| {
        let retry = scope.spawn(|| c.goal("once", &json!({"step":1}), WAIT).unwrap().unwrap());
        assert!(s.recv_goal(WAIT).unwrap().is_none());
        assert_eq!(retry.join().unwrap(), id);
    });
    assert_eq!(c.status().unwrap(), std::slice::from_ref(&id));
    s.finish(&id, Outcome::Succeeded, &Value::Null).unwrap();
    assert_eq!(c.result(WAIT).unwrap().unwrap().goal_id, id);
    assert!(c.result(POLL).unwrap().is_none());
}

#[test]
fn undiscoverable_actions_are_rejected_before_opening_either_service() {
    let f = Fixture::new();
    let allowed = &[Writer::new("lamp-test.service", "root")];
    for (name, stem) in [
        ("ping", "pai_msgs/Ping"),
        (NAME, "pai_msgs/"),
        (NAME, "other/Ping"),
        (NAME, "pai_msgs/nested/Ping"),
        (NAME, "pai_msgs/ABCDEFGHIJKLMNOPQRST"),
    ] {
        for error in [
            Server::bind(&f.0, name, stem, "worker", allowed).err(),
            Server::bind_private(&f.0, name, stem, "worker", allowed).err(),
            Client::new(&f.0, name, stem, "tester").err(),
            Client::new_private(&f.0, name, stem, "tester").err(),
        ] {
            assert_eq!(
                error.map(|e| e.kind()),
                Some(io::ErrorKind::InvalidInput),
                "{name} {stem}"
            );
        }
        assert!(!f.0.root().join(name).exists());
    }
    let _server = Server::bind(
        &f.0,
        "demo/nested/ping",
        "pai_msgs/Ping",
        "worker",
        allowed,
    )
    .unwrap();
    let _client = Client::new(&f.0, "demo/nested/ping", "pai_msgs/Ping", "tester").unwrap();
    assert!(
        f.0.declaration("demo/nested/ping/cancel/request")
            .unwrap()
            .is_some()
    );
}
