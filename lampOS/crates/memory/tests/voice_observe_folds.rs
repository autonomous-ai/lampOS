//! #9399, `LAMP_MEMORY_OBSERVE_FOLDS`: each fold of the running summary
//! sends the folded exchanges of the conversation going on to the
//! observation pass once, and its end only the rest, so a long talk cut by
//! a restart keeps what was observed before it. Nothing is sent twice, a
//! fold of another scope or of a line never journalled (a held or carried
//! one) sends nothing, at most six folds a conversation are sent, and a
//! forget said in the talk closes every job of it unsent, and a talk that
//! lost a line leaves its folds, the next talk's observed (#10058). Through Voice's
//! production Days client against the real socket and store, with a
//! scripted model. One test: the forget count and the model are this
//! process's. All content is synthetic; no provider, credentials, hardware
//! or network are involved.
use lamp_memory::{
    Options, Server,
    days::{DATABASE, Days},
    days_protocol,
    protocol::Answer,
    server::{Memory, Stopper},
};
use lamp_voice::remember::{DaysClient, FORGET, OBSERVE_FOLDS_MOST, forget_called, observe_with};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, DirBuilder},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ANA: &str = "p-0123456789abcdef";
const BEN: &str = "p-fedcba9876543210";
/// A fold's exchanges: 7 waiting at the thread's 12.
const FOLD: u64 = 7;
/// A request never journalled: a held or carried line.
const NOT_JOURNALLED: u64 = 900;

/// The source ids of each job the scripted model was sent.
static SENT: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());

struct Traced {
    store: Days,
    trace: Sender<(Value, Value)>,
}

impl Memory for Traced {
    fn answer(&mut self, line: &[u8], now: u64) -> Answer {
        let answer = days_protocol::answer(&mut self.store, line, now);
        let _ = self.trace.send((
            serde_json::from_slice(line).unwrap(),
            serde_json::from_str(&answer.line).unwrap(),
        ));
        answer
    }
}

struct Fixture {
    root: PathBuf,
    socket: PathBuf,
    now: u64,
    trace: Receiver<(Value, Value)>,
    held: RefCell<VecDeque<(Value, Value)>>,
    stop: Stopper,
    worker: Option<JoinHandle<()>>,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("lamp-mof-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let store = Days::open(
            Options {
                dir: root.join("store"),
                keep_days: 30,
                local: lamp_memory::store::LocalTime::Offset(
                    lamp_voice::local_time::offset_here().unwrap_or(0) / 60,
                ),
            },
            now,
        )
        .unwrap();
        let socket = root.join("m.sock");
        let server = Server::bind(&socket).unwrap();
        let stop = server.stopper();
        let (tx, trace) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut memory = Traced { store, trace: tx };
            server.run(&mut memory, &mut || now, &mut |_| {}).unwrap();
        });
        Self {
            root,
            socket,
            now,
            trace,
            held: RefCell::default(),
            stop,
            worker: Some(worker),
        }
    }

    /// The next request with this op, and the memory's answer; the others
    /// seen on the way are kept for a later call, in order.
    fn next(&self, op: &str) -> (Value, Value) {
        let wanted = |event: &(Value, Value)| event.0["op"] == op;
        let mut held = self.held.borrow_mut();
        if let Some(at) = held.iter().position(wanted) {
            return held.remove(at).unwrap();
        }
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let event = self
                .trace
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .unwrap();
            if wanted(&event) {
                return event;
            }
            held.push_back(event);
        }
    }

    fn count(&self, sql: &str) -> u64 {
        let db = Connection::open_with_flags(
            self.root.join("store").join(DATABASE),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.stop();
        self.worker.take().unwrap().join().unwrap();
        fs::remove_dir_all(&self.root).unwrap();
    }
}

/// `person` says `requests` in one talk, each line written before the next;
/// each request's exchange id.
fn say(
    fixture: &Fixture,
    client: &DaysClient,
    person: &str,
    requests: impl Iterator<Item = u64>,
) -> BTreeMap<u64, u64> {
    let mut ids = BTreeMap::new();
    for request in requests {
        assert!(client.finished_line(
            request,
            fixture.now,
            &format!("synthetic line {request}: a plain remark"),
            "Fine",
            Some(person),
        ));
        let (_, written) = fixture.next("append_linked");
        assert_eq!(written["ok"], true, "{written}");
        ids.insert(request, written["id"].as_u64().unwrap());
    }
    ids
}

fn source_ids(end: &Value) -> Vec<u64> {
    end["source_ids"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_u64)
        .collect()
}

/// The ids of `requests` in `ids`.
fn of(ids: &BTreeMap<u64, u64>, requests: impl Iterator<Item = u64>) -> Vec<u64> {
    requests.map(|request| ids[&request]).collect()
}

/// The job of a `conversation_end` the observation pass closes next: its
/// `tidy_apply`, with the observations given.
fn closed(fixture: &Fixture, end: &(Value, Value)) -> Value {
    let job = &end.1["input"]["job"];
    assert!(job.is_string(), "{end:?}");
    let (apply, answer) = fixture.next("tidy_apply");
    assert_eq!(&apply["job"], job);
    assert_eq!(answer["ok"], true, "{answer}");
    apply["observations"].clone()
}

#[test]
fn each_fold_is_observed_once_and_the_end_sends_only_the_rest() {
    observe_with(Box::new(|input: &Value| {
        SENT.lock().unwrap().push(source_ids(input));
        None
    }));
    let fixture = Fixture::new();
    let client = DaysClient::new(fixture.socket.clone()).unwrap();

    // Ana's long talk: eight folds' worth and five more.
    let talk = 8 * FOLD + 5;
    let ids = say(&fixture, &client, ANA, 1..=talk);
    let fold = |n: u64| (n * FOLD + 1)..=((n + 1) * FOLD);
    let mut ended = Vec::new();
    for n in 0..8 {
        // With a line never journalled in it: it is left out.
        assert!(client.folded(Some(ANA), fold(n).chain([NOT_JOURNALLED]).collect()));
        // The first fold again: nothing sent twice.
        if n == 1 {
            assert!(client.folded(Some(ANA), fold(0).collect()));
        }
        // The room's fold, or Ben's: not this conversation's.
        if n == 2 {
            assert!(client.folded(None, fold(2).collect()));
            assert!(client.folded(Some(BEN), fold(2).collect()));
        }
        if n < OBSERVE_FOLDS_MOST as u64 {
            let end = fixture.next("conversation_end");
            assert_eq!(end.0["person"], ANA);
            assert_eq!(source_ids(&end.0), of(&ids, fold(n)), "fold {n}");
            assert_eq!(closed(&fixture, &end), json!([]));
            ended.push(end.0["conversation"].clone());
        }
    }
    // The seventh and eighth folds are past the most: the end sends them
    // with the rest, and only those.
    assert!(client.end_conversation());
    let end = fixture.next("conversation_end");
    let rest = (OBSERVE_FOLDS_MOST as u64 * FOLD + 1)..=talk;
    assert_eq!(source_ids(&end.0), of(&ids, rest));
    assert_eq!(closed(&fixture, &end), json!([]));
    ended.push(end.0["conversation"].clone());
    assert_eq!(
        ended
            .iter()
            .map(|c| c.to_string())
            .collect::<BTreeSet<_>>()
            .len(),
        ended.len(),
        "{ended:?}"
    );
    let sent = SENT.lock().unwrap().clone();
    assert_eq!(sent.len(), OBSERVE_FOLDS_MOST + 1, "{sent:?}");
    let named: BTreeSet<u64> = sent.concat().into_iter().collect();
    assert_eq!(named.len(), talk as usize, "each exchange once: {sent:?}");
    assert_eq!(named, ids.values().copied().collect());

    // Ben's talk with a forget said in it: the fold's job and the end's are
    // closed unsent.
    SENT.lock().unwrap().clear();
    let ids = say(&fixture, &client, BEN, 101..=110);
    assert!(forget_called(999, FORGET));
    assert!(client.folded(Some(BEN), (101..=107).collect()));
    let end = fixture.next("conversation_end");
    assert_eq!(source_ids(&end.0), of(&ids, 101..=107));
    assert_eq!(closed(&fixture, &end), json!([]));
    assert!(client.end_conversation());
    let end = fixture.next("conversation_end");
    assert_eq!(source_ids(&end.0), of(&ids, 108..=110));
    assert_eq!(closed(&fixture, &end), json!([]));
    assert!(SENT.lock().unwrap().is_empty());
    assert_eq!(
        fixture.count("SELECT count(*) FROM jobs WHERE state='pending'"),
        0
    );

    // #10058: Ana's next talk loses a line (too long to journal): its fold
    // is left and its end tidies nothing. Ben's talk after it is observed
    // as before; one loss used to leave every fold until a restart.
    let ids = say(&fixture, &client, ANA, 201..=203);
    assert!(!client.finished_line(
        204,
        fixture.now,
        &"synthetic ".repeat(6_001),
        "Fine",
        Some(ANA)
    ));
    assert!(client.folded(Some(ANA), (201..=203).collect()));
    let lost = of(&ids, 201..=203);
    let ids = say(&fixture, &client, BEN, 301..=303);
    assert!(client.folded(Some(BEN), (301..=302).collect()));
    let end = fixture.next("conversation_end");
    assert_eq!(end.0["person"], BEN);
    assert_eq!(source_ids(&end.0), of(&ids, 301..=302));
    assert_eq!(closed(&fixture, &end), json!([]));
    assert!(client.end_conversation());
    let end = fixture.next("conversation_end");
    assert_eq!(source_ids(&end.0), of(&ids, 303..=303));
    assert_eq!(closed(&fixture, &end), json!([]));
    let sent = SENT.lock().unwrap().concat();
    assert_eq!(sent, of(&ids, 301..=303), "none of Ana's: {lost:?}");
}
