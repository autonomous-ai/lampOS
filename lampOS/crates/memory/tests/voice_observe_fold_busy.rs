//! #10063, `LAMP_MEMORY_OBSERVE_FOLDS`: a fold handed to an observation pass
//! with two jobs already waiting is closed with nothing kept, and its
//! exchanges are not counted as observed, so the conversation's end sends
//! them with the rest. Before, they were marked observed before the hand-on
//! and never observed at all. Through Voice's production Days client against
//! the real socket and store, with a scripted model that holds its first job.
//! One test: the model is this process's. All content is synthetic; no
//! provider, credentials, hardware or network are involved.
use lamp_memory::{
    Options, Server,
    days::{DATABASE, Days},
    days_protocol,
    protocol::Answer,
    server::{Memory, Stopper},
};
use lamp_voice::remember::{DaysClient, observe_with};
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
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ANA: &str = "p-0123456789abcdef";
/// A fold's exchanges.
const FOLD: u64 = 7;

/// The source ids of each job the scripted model was sent.
static SENT: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());
/// The scripted model answers once this is set; until then it holds the
/// job it was given, and the observation thread with it.
static RELEASED: AtomicBool = AtomicBool::new(false);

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
        let root = std::env::temp_dir().join(format!("lamp-mofb-{}", std::process::id()));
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

fn source_ids(end: &Value) -> Vec<u64> {
    end["source_ids"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_u64)
        .collect()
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

/// Waits until the scripted model was sent `jobs` jobs.
fn sent(jobs: usize) {
    let until = Instant::now() + Duration::from_secs(10);
    while SENT.lock().unwrap().len() < jobs {
        assert!(Instant::now() < until, "{:?}", SENT.lock().unwrap());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_fold_closed_with_the_pass_busy_is_observed_at_the_end() {
    observe_with(Box::new(|input: &Value| {
        SENT.lock().unwrap().push(source_ids(input));
        while !RELEASED.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }));
    let fixture = Fixture::new();
    let client = DaysClient::new(fixture.socket.clone()).unwrap();

    // Ana's talk: four folds' worth and three more.
    let talk = 4 * FOLD + 3;
    let mut ids = BTreeMap::new();
    for request in 1..=talk {
        assert!(client.finished_line(
            request,
            fixture.now,
            &format!("synthetic line {request}: a plain remark"),
            "Fine",
            Some(ANA),
        ));
        let (_, written) = fixture.next("append_linked");
        assert_eq!(written["ok"], true, "{written}");
        ids.insert(request, written["id"].as_u64().unwrap());
    }
    let fold = |n: u64| (n * FOLD + 1)..=((n + 1) * FOLD);
    let of = |requests: &mut dyn Iterator<Item = u64>| -> Vec<u64> {
        requests.map(|request| ids[&request]).collect()
    };

    // The first fold: the model has it, and holds it.
    assert!(client.folded(Some(ANA), fold(0).collect()));
    let mut ends = vec![fixture.next("conversation_end")];
    sent(1);
    // The next two wait: the queue of two is full.
    for n in 1..=2 {
        assert!(client.folded(Some(ANA), fold(n).collect()));
        ends.push(fixture.next("conversation_end"));
    }
    // The fourth finds the pass busy: closed with nothing kept, at once.
    assert!(client.folded(Some(ANA), fold(3).collect()));
    let busy = fixture.next("conversation_end");
    assert_eq!(source_ids(&busy.0), of(&mut fold(3)));
    assert_eq!(closed(&fixture, &busy), json!([]));

    // The model answers the three it was given, in order.
    RELEASED.store(true, Ordering::Release);
    for (n, end) in ends.iter().enumerate() {
        assert_eq!(source_ids(&end.0), of(&mut fold(n as u64)), "fold {n}");
        assert_eq!(closed(&fixture, end), json!([]));
    }
    sent(3);

    // The end sends the busy fold's exchanges with the rest.
    assert!(client.end_conversation());
    let end = fixture.next("conversation_end");
    assert_eq!(
        source_ids(&end.0),
        of(&mut fold(3).chain(4 * FOLD + 1..=talk)),
        "the busy fold's exchanges go at the end"
    );
    assert_eq!(closed(&fixture, &end), json!([]));
    let sent = SENT.lock().unwrap().clone();
    assert_eq!(sent.len(), 4, "{sent:?}");
    let named: BTreeSet<u64> = sent.concat().into_iter().collect();
    assert_eq!(named.len(), talk as usize, "each exchange once: {sent:?}");
    assert_eq!(named, ids.values().copied().collect());
    assert_eq!(
        fixture.count("SELECT count(*) FROM jobs WHERE state='pending'"),
        0
    );
}
