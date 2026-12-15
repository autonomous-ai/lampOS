//! lamp-peek's monitor mode as the parts that have words for it see it
//! (#9211): its mode, said on `peek/monitor`, and its words socket, which
//! only lamp-peek may read.
//!
//! The bus is a folder any lamp part can subscribe in (`docs/bus.md`), so a
//! turn's words (`voice/exchange`'s, `tasks/step`'s) never go on it. They go
//! to lamp-peek's own socket, `/run/lampos-peek/words.sock`, gated as the
//! eyes gate their frames for lamp-control (`crates/eyes/src/tap.rs`): by the
//! kernel's naming of the other end (`SO_PEERCRED` and its cgroup,
//! [`crate::caller`]), never its word. The writer hands words over only to
//! a listener the kernel names `lamp-peek.service` run as `lampos`
//! ([`reader_may`]); lamp-peek takes them only from a connector it names
//! `lamp-voice.service` as root or `lamp-tasks.service` as `lampos`
//! ([`writer_may`]). So no app, skill, add-on or lamp-control reads them,
//! and a mode said, or a socket put there, by anything else hands no words
//! to anything but lamp-peek.
//!
//! The mode ([`lamp_msgs::PeekMonitor`] on `peek/monitor`, #10152: once a
//! flag file beside the socket) is said by lamp-peek every 5 s while it runs,
//! and as off when it stops; past 15 s unsaid it is off. A writer reads it
//! (the topic's kept latest, never kept here) before each hand-over, so with
//! monitor mode off nothing even connects. Only the mode is on the bus: a
//! mode said by anything else still hands no words to anything but a
//! listener the kernel names lamp-peek ([`reader_may`]).
//!
//! A writer never waits on lamp-peek: [`send_words`] puts the line in a
//! small queue and a thread of its own connects and writes ([`Handover`]).
use crate::caller::{self, Caller};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

/// lamp-peek's words socket: one JSON line a connection.
pub const WORDS_SOCKET: &str = "/run/lampos-peek/words.sock";
/// The words socket's name in lamp-peek's folder.
pub const WORDS_SOCKET_NAME: &str = "words.sock";
/// The one reader of words.
pub const READER_UNIT: &str = "lamp-peek.service";
/// The most bytes of one line handed over: an exchange's words are at most
/// 2 KB a piece and 36 pieces, a step's 4 KB.
pub const MOST_LINE_BYTES: usize = 128 * 1024;
/// How long a writer may wait on lamp-peek's socket: never longer, so a
/// stuck page cannot hold a turn up.
pub const WRITE_WITHIN: Duration = Duration::from_millis(50);

/// Whether `bus` says monitor mode is on now (`peek/monitor`'s kept latest,
/// unexpired and `on`): read each time, never kept, so words stop with the
/// next hand-over once it is said off or runs out.
pub fn on_in(bus: &lamp_bus::Bus) -> bool {
    lamp_msgs::PeekMonitor::on_in(
        bus.latest(lamp_msgs::PeekMonitor::TOPIC)
            .ok()
            .flatten()
            .as_ref(),
    )
}

/// Whether monitor mode is on now, on the bus the environment names
/// ([`on_in`]); with no bus, never.
pub fn on() -> bool {
    static BUS: OnceLock<Option<lamp_bus::Bus>> = OnceLock::new();
    BUS.get_or_init(|| lamp_bus::Bus::from_environment().ok())
        .as_ref()
        .is_some_and(on_in)
}

/// Whether the kernel named a words socket's listener `lamp-peek.service`
/// run as `lampos` (its uid): the only one handed words.
pub fn reader_may(listener: Option<&Caller>, lampos: Option<u32>) -> bool {
    caller::is_unit_as(listener, lampos, READER_UNIT)
}

/// Whether the kernel named a words socket's connector one that may hand
/// lamp-peek words: `lamp-voice.service` as root, or `lamp-tasks.service`
/// as `lampos`.
pub fn writer_may(connector: Option<&Caller>, lampos: Option<u32>) -> bool {
    connector.is_some_and(|caller| {
        caller.uid == 0 && caller.unit.as_deref() == Some("lamp-voice.service")
    }) || caller::is_unit_as(connector, lampos, "lamp-tasks.service")
}

/// Hands `line` (one JSON object, no line end, at most
/// [`MOST_LINE_BYTES`]) to the listener at `socket`, only if `may` lets in
/// the listener the kernel names, waiting at most [`WRITE_WITHIN`].
/// Whether it went.
pub fn send_at(socket: &Path, line: &[u8], may: impl Fn(Option<&Caller>) -> bool) -> bool {
    if line.len() > MOST_LINE_BYTES || line.contains(&b'\n') {
        return false;
    }
    let Ok(mut stream) = UnixStream::connect(socket) else {
        return false;
    };
    // Before a byte is written.
    if !may(caller::of_stream(&stream).as_ref()) {
        return false;
    }
    let _ = stream.set_write_timeout(Some(WRITE_WITHIN));
    stream
        .write_all(line)
        .and_then(|()| stream.write_all(b"\n"))
        .is_ok()
}

/// Hands `line` to the listener at `socket` ([`send_at`]) only if `on` says
/// monitor mode is on now ([`on`] for the lamp's own), asked first: off,
/// nothing connects.
pub fn send_when(
    on: &dyn Fn() -> bool,
    socket: &Path,
    line: &[u8],
    may: impl Fn(Option<&Caller>) -> bool,
) -> bool {
    on() && send_at(socket, line, may)
}

/// The line a words socket takes: `{"topic":…,"message":…}`, `message`
/// the whole of what goes on `topic`, its words in it.
pub fn line(topic: &str, message: &serde_json::Value) -> Vec<u8> {
    serde_json::json!({"topic": topic, "message": message})
        .to_string()
        .into_bytes()
}

/// How many lines wait for [`Handover`]'s thread at most; a line past
/// them is dropped, never waited for.
pub const QUEUED: usize = 8;

/// Hands lines to a words socket from a thread of its own, so a caller
/// (the voice's turn, lamp-tasks' steps) never waits on lamp-peek: a hung
/// lamp-peek or a full backlog holds that thread's `connect` and write
/// (at most [`WRITE_WITHIN`]), never the caller's. The caller only puts a
/// line in a queue of [`QUEUED`]; one that finds it full is dropped, and
/// the journal says so once until a line is taken again.
pub struct Handover {
    lines: SyncSender<Vec<u8>>,
    dropping: AtomicBool,
}

impl Handover {
    /// Its thread, `monitor-words`, hands each line to the listener at
    /// `socket` while `on` says monitor mode is on ([`send_when`]), if `may`
    /// lets in the listener the kernel names. Ends when this is dropped.
    pub fn spawn(
        on: impl Fn() -> bool + Send + 'static,
        socket: PathBuf,
        may: impl Fn(Option<&Caller>) -> bool + Send + 'static,
    ) -> std::io::Result<Self> {
        let (lines, queued) = sync_channel::<Vec<u8>>(QUEUED);
        std::thread::Builder::new()
            .name("monitor-words".into())
            .spawn(move || {
                for line in queued {
                    send_when(&on, &socket, &line, &may);
                }
            })?;
        Ok(Self {
            lines,
            dropping: AtomicBool::new(false),
        })
    }

    /// Puts `line` in the queue, never waiting. Whether it was queued.
    pub fn hand(&self, line: Vec<u8>) -> bool {
        match self.lines.try_send(line) {
            Ok(()) => {
                self.dropping.store(false, Ordering::Relaxed);
                true
            }
            Err(_) => {
                if !self.dropping.swap(true, Ordering::Relaxed) {
                    eprintln!(
                        "lamp-ipc: monitor words dropped: lamp-peek is not taking them (queue of {QUEUED} full)"
                    );
                }
                false
            }
        }
    }
}

/// The lamp's own [`Handover`], to [`WORDS_SOCKET`] while monitor mode is
/// on ([`on`]), for a listener the kernel names lamp-peek; made at first use.
fn own_handover() -> Option<&'static Handover> {
    static OWN: OnceLock<Option<Handover>> = OnceLock::new();
    OWN.get_or_init(|| {
        let lampos = caller::uid_named("lampos");
        Handover::spawn(on, PathBuf::from(WORDS_SOCKET), move |listener| {
            reader_may(listener, lampos)
        })
        .ok()
    })
    .as_ref()
}

/// Hands the lamp's own lamp-peek `message` (made only if monitor mode is on
/// now, [`on`]), the whole of what goes on `topic` with its words, through
/// [`Handover`]'s queue: never waits. Whether it was queued; the mode is read
/// again, and the listener checked ([`reader_may`]), on the handover's
/// thread.
pub fn send_words(topic: &str, message: impl FnOnce() -> Option<serde_json::Value>) -> bool {
    if !on() {
        return false;
    }
    let Some(message) = message() else {
        return false;
    };
    own_handover().is_some_and(|handover| handover.hand(line(topic, &message)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::net::UnixListener;

    fn folder(name: &str) -> std::path::PathBuf {
        // Short enough for a socket's path, which a Mac's own temporary
        // folder is not.
        let dir = std::path::PathBuf::from(format!("/tmp/lipm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// #10152: the mode is `peek/monitor`, read each time: said on, it is on;
    /// said off, or never said, it is off at once.
    #[test]
    fn the_mode_is_read_from_the_bus_each_time() {
        let dir = folder("mode");
        let bus = lamp_bus::Bus::new(dir.join("bus")).unwrap();
        assert!(!on_in(&bus));
        let mut out = bus
            .publisher_declared(
                lamp_msgs::PeekMonitor::TOPIC,
                &lamp_msgs::PeekMonitor::declaration(),
                "peek",
            )
            .unwrap();
        let mut say = |on: bool| {
            out.publish_json(1, &lamp_msgs::PeekMonitor { on }).unwrap();
        };
        say(true);
        assert!(on_in(&bus));
        say(false);
        assert!(!on_in(&bus));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A listener the kernel does not name lamp-peek is handed nothing:
    /// this test's own process is not `lamp-peek.service`.
    #[test]
    fn a_listener_that_is_not_lamp_peek_is_handed_no_words() {
        let dir = folder("reader");
        let path = dir.join(WORDS_SOCKET_NAME);
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        assert!(!send_at(&path, b"{\"sent\":\"words\"}", |listener| {
            reader_may(listener, Some(0))
        }));
        // Connected, then let go with nothing written.
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(false).unwrap();
        let mut got = String::new();
        stream.read_to_string(&mut got).unwrap();
        assert_eq!(got, "");
        // One `may` lets in: one line, ended.
        assert!(send_at(&path, b"{\"sent\":\"words\"}", |_| true));
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(false).unwrap();
        let mut got = String::new();
        stream.read_to_string(&mut got).unwrap();
        assert_eq!(got, "{\"sent\":\"words\"}\n");
        // Never a second line, nor past the bound.
        assert!(!send_at(&path, b"a\nb", |_| true));
        assert!(!send_at(&path, &vec![b'a'; MOST_LINE_BYTES + 1], |_| true));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #9211: the mode is read for every hand-over, so monitor mode ended
    /// between two (mid-turn) stops the next: nothing connects.
    #[test]
    fn the_mode_ended_stops_the_next_hand_over() {
        let dir = folder("midturn");
        let path = dir.join(WORDS_SOCKET_NAME);
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mode = std::sync::Arc::new(AtomicBool::new(true));
        let on = {
            let mode = mode.clone();
            move || mode.load(Ordering::Acquire)
        };
        let first = line("voice/exchange", &serde_json::json!({"request": 1}));
        assert!(send_when(&on, &path, &first, |_| true));
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(false).unwrap();
        let mut got = String::new();
        stream.read_to_string(&mut got).unwrap();
        assert!(got.ends_with('\n'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&got).unwrap(),
            serde_json::json!({"topic": "voice/exchange", "message": {"request": 1}})
        );
        mode.store(false, Ordering::Release);
        assert!(!send_when(&on, &path, &first, |_| true));
        assert!(
            listener.accept().is_err(),
            "connected with monitor mode off"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A caller never waits on lamp-peek: with nobody listening, or with
    /// the handover's thread stuck on a hung listener, each hand returns at
    /// once; past the queue a line is dropped, not waited for.
    #[test]
    fn a_hand_over_never_waits_on_lamp_peek() {
        let dir = folder("stuck");
        let path = dir.join(WORDS_SOCKET_NAME);
        // Nobody listening: queued at once, the thread finds no socket.
        let nobody = Handover::spawn(|| true, path.clone(), |_| true).unwrap();
        let began = std::time::Instant::now();
        for _ in 0..QUEUED {
            nobody.hand(b"{}".to_vec());
        }
        assert!(began.elapsed() < Duration::from_millis(100));
        // A listener that hangs the thread (here: its check takes 2 s).
        let _listener = UnixListener::bind(&path).unwrap();
        let stuck = Handover::spawn(
            || true,
            path.clone(),
            |_| {
                std::thread::sleep(Duration::from_secs(2));
                false
            },
        )
        .unwrap();
        let began = std::time::Instant::now();
        let queued = (0..100).filter(|_| stuck.hand(b"{}".to_vec())).count();
        assert!(
            began.elapsed() < Duration::from_millis(100),
            "{:?}",
            began.elapsed()
        );
        assert!(queued <= QUEUED + 1, "{queued}");
        assert!(queued >= QUEUED, "{queued}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Only lamp-peek reads, and only the voice and lamp-tasks write, each
    /// as its own user, by unit.
    #[test]
    fn only_lamp_peek_reads_and_only_the_voice_and_lamp_tasks_write() {
        let named = |uid, unit: &str| Caller {
            pid: 7,
            uid,
            unit: Some(unit.into()),
        };
        let lampos = Some(1_001);
        assert!(reader_may(Some(&named(1_001, READER_UNIT)), lampos));
        for other in [
            named(1_001, "lamp-control.service"),
            named(1_001, "lamp-skills.service"),
            named(1_001, "lamp-tasks.service"),
            named(0, READER_UNIT),
        ] {
            assert!(!reader_may(Some(&other), lampos), "{other:?}");
        }
        assert!(!reader_may(None, lampos));
        assert!(writer_may(Some(&named(0, "lamp-voice.service")), lampos));
        assert!(writer_may(
            Some(&named(1_001, "lamp-tasks.service")),
            lampos
        ));
        for other in [
            named(1_001, "lamp-voice.service"),
            named(1_001, "lamp-control.service"),
            named(1_001, READER_UNIT),
            named(0, "lamp-skills.service"),
        ] {
            assert!(!writer_may(Some(&other), lampos), "{other:?}");
        }
        assert!(!writer_may(None, lampos));
    }
}
