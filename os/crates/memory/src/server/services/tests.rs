use super::*;
use crate::{Options, days::Days, forgot::ForgotOut, store::LocalTime};
use lamp_bus::service::{Caller, Client};
use lamp_msgs::MemoryForgot;
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    thread,
};

const PERSON: &str = "p-0123456789abcdef";
const NOW: u64 = 1_791_892_800_000;
const WAIT: Duration = Duration::from_secs(5);

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn socket(path: &Path, body: Value) -> Value {
    let mut stream = UnixStream::connect(path).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    writeln!(stream, "{body}").unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    serde_json::from_str(&reply).unwrap()
}

fn client(bus: &Bus, op: Operation) -> Client {
    let (name, ty, _) = op.descriptor();
    if op == Operation::Forget {
        Client::new(bus, name, ty, "voice").unwrap()
    } else {
        Client::new_private(bus, name, ty, "voice").unwrap()
    }
}

#[test]
fn each_unit_has_only_its_own_operations() {
    let person = json!({"op":"forget_person","person":PERSON});
    let facts = json!({"op":"forget_app_facts","source":"app:gym-coach"});
    for (writer, input, allowed) in [
        (CLOUD, &person, true),
        (CLOUD, &facts, false),
        (CONTROL, &facts, true),
        (CONTROL, &person, false),
    ] {
        assert_eq!(
            Operation::Forget
                .line(Some(writer.unit), input.clone())
                .is_ok(),
            allowed
        );
        for op in [Operation::Remember, Operation::Recall] {
            assert!(op.line(Some(writer.unit), json!({})).is_err());
        }
        assert!(
            Operation::Forget
                .line(Some(writer.unit), json!({"op":"forget_all"}))
                .is_err()
        );
    }
    for bad in [
        json!({"op":"forget_person","person":"everyone"}),
        json!({"op":"forget_person","person":PERSON,"also":true}),
    ] {
        assert!(Operation::Forget.line(Some(CLOUD.unit), bad).is_err());
    }
    assert!(
        Operation::Forget
            .line(
                Some(CONTROL.unit),
                json!({"op":"forget_app_facts","source":"computer:dev-1"})
            )
            .is_err()
    );
    assert!(Operation::Forget.line(None, person).is_err());
    assert_eq!(
        Operation::Forget
            .result(r#"{"ok":true,"removed":1,"exchanges_token":13}"#)
            .unwrap(),
        json!({"ok":true,"removed":1})
    );
}

// The same bus, server loop, SQLite Days and socket protocol used in the
// application. Only the kernel's unit name is supplied on a non-systemd host.
#[test]
fn writes_replay_once_and_both_transports_invalidate_recall() {
    let root = PathBuf::from(format!("/tmp/lms{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let scratch = Scratch(root);
    let path = scratch.0.join("m");
    let narrow = scratch.0.join("f");
    let bus_root = scratch.0.join("b");
    let bus = Bus::new(&bus_root).unwrap();
    let mut forgot = bus
        .subscribe_typed(MemoryForgot::TOPIC, "observer", MemoryForgot::TYPE)
        .unwrap();
    let mut server = Server::bind(&path)
        .unwrap()
        .forget_socket(&narrow, rustix::process::getegid().as_raw())
        .unwrap()
        .telling_forgets(ForgotOut::on(&bus_root).unwrap());
    server
        .bind_with(|op| {
            let (name, ty, allowed) = op.descriptor();
            let caller = Caller {
                pid: std::process::id(),
                uid: 0,
                unit: Some(VOICE.unit.into()),
            };
            if op == Operation::Forget {
                service::Server::bind_for_test(&bus, name, ty, "memory", allowed, caller)
            } else {
                service::Server::bind_private_for_test(&bus, name, ty, "memory", allowed, caller)
            }
        })
        .unwrap();
    let mut receipts = bus.subscribe("memory/remember/done", "watch").unwrap();
    let mut replies = bus.subscribe("memory/recall/reply", "watch").unwrap();
    let stop = server.stopper();
    let options = Options {
        dir: scratch.0.join("store"),
        keep_days: 30,
        local: LocalTime::Offset(0),
    };
    let worker = thread::spawn(move || {
        let mut store = Days::open(options, NOW).unwrap();
        let mut logs = Vec::new();
        server
            .run(&mut store, &mut || NOW, &mut |line| {
                logs.push(line.to_owned())
            })
            .unwrap();
        logs
    });
    let mut remember = client(&bus, Operation::Remember);
    let mut recall = client(&bus, Operation::Recall);
    let mut forget = client(&bus, Operation::Forget);
    let keep = json!({"person":PERSON,"text":"private apricot","at_unix_ms":NOW});
    let read = json!({"person":PERSON,"query":"private"});
    assert_eq!(
        remember.call("", &keep, WAIT).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    let first = remember.call("keep1", &keep, WAIT).unwrap();
    let receipt = receipts
        .recv(WAIT)
        .unwrap()
        .unwrap()
        .parse::<Value>()
        .unwrap();
    assert_eq!(receipt["status"], "ok");
    for word in [PERSON, "private apricot", "keep1"] {
        assert!(!receipt.to_string().contains(word));
    }
    assert!(first["id"].is_u64());
    assert_eq!(remember.call("keep1", &keep, WAIT).unwrap(), first);
    assert!(
        recall
            .call("wrong", &json!({"op":"forget_all","person":PERSON}), WAIT)
            .is_err()
    );
    assert!(
        forget
            .call(
                "wrong",
                &json!({"op":"remember","text":"other","at_unix_ms":NOW}),
                WAIT
            )
            .is_err()
    );
    let entries = recall.call("read1", &read, WAIT).unwrap();
    assert_eq!(entries["entries"].as_array().unwrap().len(), 1);
    assert!(entries.to_string().contains("private apricot"));
    assert!(replies.recv(Duration::from_millis(50)).unwrap().is_none());
    assert_eq!(
        recall
            .call(
                "other",
                &json!({"person":"p-1111111111111111","query":"private"}),
                WAIT
            )
            .unwrap()["entries"],
        json!([])
    );
    let erase = json!({"op":"forget_all","person":PERSON});
    let removed = forget.call("erase1", &erase, WAIT).unwrap();
    assert_eq!(removed["removed"], 1);
    assert!(forgot.recv(WAIT).unwrap().is_some());
    assert_eq!(
        recall.call("read1", &read, WAIT).unwrap()["entries"],
        json!([])
    );
    // A retry after a forget must neither restore the old entry nor remove
    // a new one. Both cached write receipts survive a socket transaction.
    assert_eq!(remember.call("keep1", &keep, WAIT).unwrap(), first);
    assert_eq!(
        socket(
            &path,
            json!({"op":"recall","person":PERSON,"query":"private"})
        )["entries"],
        json!([])
    );
    assert_eq!(
        socket(
            &path,
            json!({"op":"remember","person":PERSON,"text":"private cedar","at_unix_ms":NOW})
        )["ok"],
        true
    );
    assert_eq!(forget.call("erase1", &erase, WAIT).unwrap(), removed);
    assert!(forgot.recv(Duration::from_millis(50)).unwrap().is_none());
    assert!(
        recall
            .call("read2", &read, WAIT)
            .unwrap()
            .to_string()
            .contains("private cedar")
    );
    assert_eq!(socket(&path, erase)["removed"], 1);
    assert_eq!(
        recall.call("read2", &read, WAIT).unwrap()["entries"],
        json!([])
    );
    assert_eq!(remember.call("keep2", &keep, WAIT).unwrap()["ok"], true);
    assert!(
        recall
            .call("read3", &read, WAIT)
            .unwrap()
            .to_string()
            .contains("private apricot")
    );
    assert_eq!(
        socket(&narrow, json!({"op":"forget_person","person":PERSON}))["ok"],
        true
    );
    assert_eq!(
        recall.call("read3", &read, WAIT).unwrap()["entries"],
        json!([])
    );
    stop.stop();
    assert!(!worker.join().unwrap().join("\n").contains("private"));
}
