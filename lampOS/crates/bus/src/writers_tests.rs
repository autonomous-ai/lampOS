//! Writers checked (`Bus::subscribe_from`, `writers.rs`): a listed writer's
//! messages are taken; anyone else's are refused, counted, and never read
//! from the `latest` file; a topic without a list is as it always was.
use crate::{Bus, Declaration, Kind, Namer, Writer, caller::Caller};
use std::{
    os::unix::net::UnixDatagram,
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

const TOPIC: &str = "voice/camera_permit";
const TYPE: &str = "lamp_msgs/CameraPermit";
const VOICE: &[Writer] = &[Writer::new("lamp-voice.service", "root")];
const WAIT: Duration = Duration::from_secs(5);

struct Root(std::path::PathBuf);

impl Root {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "lbw{}-{}",
            process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        Self(root)
    }

    fn bus(&self) -> Bus {
        Bus::new(&self.0).unwrap().rescan_every(Duration::ZERO)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn declaration() -> Declaration {
    Declaration::new(TYPE, 1, Kind::Latest)
        .every(Duration::from_millis(500))
        .lasting(Duration::from_millis(1_500))
}

fn as_unit(uid: u32, unit: &str) -> Caller {
    Caller {
        pid: process::id(),
        uid,
        unit: Some(unit.to_owned()),
    }
}

/// This process named as `unit` run as `uid`, as the kernel would name the
/// voice's or another part's process on a lamp. On Linux only a sender the
/// kernel named as this very process is renamed, so the kernel must have
/// passed its credentials; off Linux the kernel names nobody and the test
/// stands in for it.
fn named_as(uid: u32, unit: &'static str) -> Namer {
    Box::new(move |kernel: Option<&Caller>| {
        let this = if cfg!(target_os = "linux") {
            kernel.is_some_and(|kernel| kernel.pid == process::id())
        } else {
            kernel.is_none()
        };
        this.then(|| as_unit(uid, unit))
    })
}

/// The listed writer's messages are taken, in order, and nothing is
/// refused.
#[test]
fn a_listed_writer_is_taken() {
    let root = Root::new();
    let bus = root.bus();
    let mut eyes = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            named_as(0, "lamp-voice.service"),
        )
        .unwrap();
    assert_eq!(eyes.writers(), Some(VOICE));
    let mut voice = bus
        .publisher_declared(TOPIC, &declaration(), "voice")
        .unwrap();
    for allowed in [true, true, false] {
        voice
            .publish_json(1, &serde_json::json!({ "allowed": allowed }))
            .unwrap();
    }
    for (seq, allowed) in [(1, true), (2, true), (3, false)] {
        let message = eyes.recv(WAIT).unwrap().expect("the voice's message");
        assert_eq!(message.header.seq, seq);
        assert_eq!(message.json().unwrap()["allowed"], allowed);
    }
    assert!(eyes.recv(Duration::ZERO).unwrap().is_none());
    assert_eq!((eyes.refused(), eyes.malformed()), (0, 0));
    assert_eq!(eyes.statistics().datagrams, 3);
}

/// Anyone else's message is refused before it is read and counted: the
/// product's check (this test is not lamp-voice.service run as root; off
/// Linux the kernel names no sender at all), and a part named as another
/// unit, or as the voice's unit run as lampos. The kept file, which any
/// group member can write, is never taken in its place.
#[test]
fn an_unlisted_writer_is_refused_and_counted_and_its_kept_value_never_read() {
    let root = Root::new();
    let bus = root.bus();
    let mut product = bus.subscribe_from(TOPIC, "eyes", TYPE, VOICE).unwrap();
    let mut skills = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            named_as(990, "lamp-skills.service"),
        )
        .unwrap();
    let mut lampos_voice = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            named_as(990, "lamp-voice.service"),
        )
        .unwrap();
    let mut forger = bus
        .publisher_declared(TOPIC, &declaration(), "voice")
        .unwrap();
    for _ in 0..3 {
        assert_eq!(
            forger
                .publish_json(1, &serde_json::json!({ "allowed": true }))
                .unwrap()
                .delivered,
            3
        );
    }
    assert!(root.0.join(TOPIC).join("latest").exists(), "a kept value");
    for subscriber in [&mut product, &mut skills, &mut lampos_voice] {
        assert!(
            subscriber
                .recv(Duration::from_millis(300))
                .unwrap()
                .is_none()
        );
        assert_eq!(subscriber.refused(), 3);
        // Neither as news nor when asked.
        assert!(subscriber.recv(Duration::ZERO).unwrap().is_none());
        assert!(subscriber.latest().unwrap().is_none());
        let read = subscriber.statistics();
        assert_eq!((read.received, read.datagrams), (0, 0));
        assert_eq!(subscriber.malformed(), 0);
    }
}

/// Each datagram is judged by its own sender: the voice's are taken and
/// another's between them refused, the count rising by that one only.
#[test]
fn each_message_is_judged_by_its_own_sender() {
    let root = Root::new();
    let bus = root.bus();
    let turn = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&turn);
    let mut eyes = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            Box::new(move |_| {
                Some(match counted.fetch_add(1, Ordering::Relaxed) {
                    1 => as_unit(990, "lamp-skills.service"),
                    _ => as_unit(0, "lamp-voice.service"),
                })
            }),
        )
        .unwrap();
    let mut voice = bus
        .publisher_declared(TOPIC, &declaration(), "voice")
        .unwrap();
    for value in 1..=3u64 {
        voice.publish_json(1, &value).unwrap();
    }
    let first = eyes.recv(WAIT).unwrap().unwrap();
    let third = eyes.recv(WAIT).unwrap().unwrap();
    assert_eq!(first.parse::<u64>().unwrap(), 1);
    // The refused one shows as a gap, as any message not received does.
    assert_eq!((third.parse::<u64>().unwrap(), third.gap), (3, 1));
    assert_eq!(eyes.refused(), 1);
    assert_eq!(turn.load(Ordering::Relaxed), 3);
}

/// A datagram sent by hand, its header claiming the voice, is refused
/// before it is parsed: the header is the sender's own word.
#[test]
fn a_forged_header_is_refused_before_it_is_parsed() {
    let root = Root::new();
    let bus = root.bus();
    let mut eyes = bus.subscribe_from(TOPIC, "eyes", TYPE, VOICE).unwrap();
    let subs = root.0.join(TOPIC).join("subs");
    let socket = std::fs::read_dir(&subs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "sock"))
        .unwrap();
    let header = serde_json::json!({"topic":TOPIC, "kind":"latest", "enc":"json",
        "type":TYPE, "source":"voice", "boot":"0123456789abcdef", "seq":1, "at_us":1,
        "at_unix_ms":1});
    let forger = UnixDatagram::unbound().unwrap();
    forger
        .send_to(
            format!("{header}\n{{\"allowed\":true}}").as_bytes(),
            &socket,
        )
        .unwrap();
    forger.send_to(b"not a message", &socket).unwrap();
    assert!(eyes.recv(Duration::from_millis(300)).unwrap().is_none());
    assert_eq!((eyes.refused(), eyes.malformed()), (2, 0));
}

/// A topic subscribed without a writer list is as it always was: anyone's
/// message is taken, nothing is refused, and a subscriber that starts late
/// reads the kept value.
#[test]
fn a_topic_without_a_writer_list_is_as_before() {
    let root = Root::new();
    let bus = root.bus();
    let mut open = bus.subscribe_typed(TOPIC, "open", TYPE).unwrap();
    assert_eq!(open.writers(), None);
    let mut anyone = bus
        .publisher_declared(TOPIC, &declaration(), "body")
        .unwrap();
    anyone.publish_json(1, &7u64).unwrap();
    assert_eq!(open.recv(WAIT).unwrap().unwrap().parse::<u64>().unwrap(), 7);
    let mut late = bus.subscribe_typed(TOPIC, "late", TYPE).unwrap();
    let kept = late.recv(Duration::ZERO).unwrap().expect("the kept value");
    assert_eq!(kept.parse::<u64>().unwrap(), 7);
    assert_eq!((open.refused(), late.refused()), (0, 0));
    assert!(late.latest().unwrap().is_some());
}

/// A writer list that names nobody is refused at once, with nothing made.
#[test]
fn a_writer_list_naming_nobody_is_refused() {
    let root = Root::new();
    let Err(error) = root.bus().subscribe_from(TOPIC, "eyes", TYPE, &[]) else {
        panic!("an empty list was taken");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!root.0.join(TOPIC).exists());
}

/// On Linux the kernel names every datagram's sender, the very first
/// included: the socket passes credentials from before its bind.
#[cfg(target_os = "linux")]
#[test]
fn the_kernel_names_each_sender_from_the_first() {
    let root = Root::new();
    let bus = root.bus();
    let named: Arc<std::sync::Mutex<Vec<Option<Caller>>>> = Arc::default();
    let seen = Arc::clone(&named);
    let mut eyes = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            Box::new(move |kernel| {
                seen.lock().unwrap().push(kernel.cloned());
                None
            }),
        )
        .unwrap();
    let mut voice = bus
        .publisher_declared(TOPIC, &declaration(), "voice")
        .unwrap();
    voice.publish_json(1, &1u64).unwrap();
    voice.publish_json(1, &2u64).unwrap();
    assert!(eyes.recv(Duration::from_millis(300)).unwrap().is_none());
    let named = named.lock().unwrap().clone();
    let mine = std::fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|text| crate::caller::unit_of(&text));
    let me = Caller {
        pid: process::id(),
        uid: rustix::process::getuid().as_raw(),
        unit: mine,
    };
    assert_eq!(named, [Some(me.clone()), Some(me)]);
    assert_eq!(eyes.refused(), 2);
}

/// On Linux a datagram longer than any message is consumed whole and is not
/// one, whoever sent it: never a refusal said of nobody, never an error.
#[cfg(target_os = "linux")]
#[test]
fn a_datagram_longer_than_any_message_is_not_one() {
    let root = Root::new();
    let bus = root.bus();
    let mut eyes = bus
        .subscribe_from_naming(
            TOPIC,
            "eyes",
            TYPE,
            VOICE,
            named_as(0, "lamp-voice.service"),
        )
        .unwrap();
    let subs = root.0.join(TOPIC).join("subs");
    let socket = std::fs::read_dir(&subs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "sock"))
        .unwrap();
    let long = vec![b'x'; crate::MOST_BYTES + 100];
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&long, &socket)
        .unwrap();
    let mut voice = bus
        .publisher_declared(TOPIC, &declaration(), "voice")
        .unwrap();
    voice.publish_json(1, &5u64).unwrap();
    let message = eyes.recv(WAIT).unwrap().expect("the voice's, after it");
    assert_eq!(message.parse::<u64>().unwrap(), 5);
    assert_eq!((eyes.malformed(), eyes.refused()), (1, 0));
}
