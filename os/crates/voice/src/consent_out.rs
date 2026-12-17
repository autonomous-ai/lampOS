//! The lamp's yeses said on the bus (`consent/state`,
//! `pai_msgs::ConsentState`, the owner's topic rule): the voice is the one
//! always-running process that writes the consent folder
//! (`pai_msgs::consent::FOLDER`), so it says each consent there as
//! `pai_msgs::consent::allowed` reads it, at once on a change and every
//! second, each message good for three. Its readers (the eyes, pai-ears,
//! pai-seen and pai-skills) take it from this service alone and never
//! read the folder.
//!
//! Root's one-shot helper (`pai-setup change`, the app's `consent.set`)
//! writes the same folder, holding it as the voice does
//! (`pai_msgs::consent::hold`), and asks nothing of the voice. So the voice
//! watches the folder itself: on Linux an inotify watch wakes this thread at
//! once on any change to a file in it, whoever made it (a write, a rename
//! into place, a removal, a mode change), and the folder is read again then
//! and before each second's message. Off Linux, or while the folder is not
//! there to watch, it is read every [`POLL`]. Reading it is three files of
//! at most 4 KiB, a few microseconds.
//!
//! A change is said [`TIMES`] times, [`AGAIN_AFTER`] apart, so one lost on a
//! full queue is not waited out for a second. Nothing is ever waited on: a
//! send is one datagram to each reader. A voice that stops says nothing
//! more, and every reader takes every consent for no once the last message
//! runs out, within 3 s.
use pai_msgs::ConsentState;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A change is said this many times in all, [`AGAIN_AFTER`] apart.
pub const TIMES: u32 = 3;
/// Between the sayings of one change.
pub const AGAIN_AFTER: Duration = Duration::from_millis(10);
/// The folder read again this often with no watch on it.
pub const POLL: Duration = Duration::from_millis(100);
/// The longest the thread waits at a time, so a stop is seen soon.
const STOP_WAIT: Duration = Duration::from_millis(250);

/// The thread that says `consent/state`, stopped when dropped.
pub struct ConsentOut {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ConsentOut {
    /// With `PAI_BUS=on` (the product's), the consent folder said on the
    /// lamp's bus (`PAI_BUS_ROOT`, else `/run/pai-bus`) with the voice's
    /// own `PAI_NOTICING_BY_DEFAULT`. Without the bus nothing is said, and
    /// every reader takes every consent for no.
    pub fn from_environment() -> Option<Self> {
        if pai_env::var(crate::bus_out::ENVIRONMENT).as_deref() != Ok("on") {
            return None;
        }
        let started = pai_bus::Bus::from_environment().and_then(|bus| {
            Self::start(
                bus,
                PathBuf::from(pai_msgs::consent::FOLDER),
                pai_msgs::consent::noticing_by_default(),
            )
        });
        match started {
            Ok(out) => Some(out),
            Err(error) => {
                eprintln!(
                    "pai-voice: the lamp's yeses can't be said on {}: {error}; every reader takes them for no",
                    ConsentState::TOPIC
                );
                None
            }
        }
    }

    /// `folder` said on `bus`, a missing file read as `by_default`
    /// (`pai_msgs::consent::read_or`), from a thread of its own.
    pub fn start(bus: pai_bus::Bus, folder: PathBuf, by_default: bool) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("consent-out".into())
            .spawn({
                let stop = Arc::clone(&stop);
                move || run(&bus, &folder, by_default, &stop)
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for ConsentOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The publisher, made when first needed and again after it could not be.
#[derive(Default)]
struct Out {
    publisher: Option<pai_bus::Publisher>,
    /// Said once: it could not be made, or a send failed.
    told: bool,
}

impl Out {
    fn say(&mut self, bus: &pai_bus::Bus, state: &ConsentState) {
        if self.publisher.is_none() {
            match bus.publisher_declared(
                ConsentState::TOPIC,
                &ConsentState::declaration(),
                crate::bus_out::SOURCE,
            ) {
                Ok(mut publisher) => {
                    // Stamped on this boot's monotonic clock, which a step
                    // of the wall clock does not move: a reader ages each
                    // message from when it was said.
                    publisher.stamp_monotonic_clock();
                    self.publisher = Some(publisher);
                }
                Err(error) => {
                    if !std::mem::replace(&mut self.told, true) {
                        eprintln!(
                            "pai-voice: the lamp's yeses can't be said on {}: {error}; tried again each second",
                            ConsentState::TOPIC
                        );
                    }
                    return;
                }
            }
        }
        if let Some(publisher) = self.publisher.as_mut()
            && let Err(error) = publisher.publish_json(pai_bus::monotonic_us(), state)
            && !std::mem::replace(&mut self.told, true)
        {
            eprintln!(
                "pai-voice: the lamp's yeses on {}: {error}",
                ConsentState::TOPIC
            );
        }
    }
}

fn run(bus: &pai_bus::Bus, folder: &Path, by_default: bool, stop: &AtomicBool) {
    let mut out = Out::default();
    let mut watch = Watch::new(folder);
    let mut said: Option<ConsentState> = None;
    // Sayings of the last change still owed.
    let mut again = 0;
    let mut due = Instant::now();
    let mut look = true;
    while !stop.load(Ordering::Acquire) {
        if look || Instant::now() >= due {
            let now = ConsentState::read(folder, by_default);
            if said.as_ref() != Some(&now) {
                said = Some(now);
                again = TIMES;
                due = Instant::now();
            }
        }
        if Instant::now() >= due
            && let Some(state) = &said
        {
            out.say(bus, state);
            again = u32::saturating_sub(again, 1);
            due = Instant::now()
                + if again > 0 {
                    AGAIN_AFTER
                } else {
                    ConsentState::EVERY
                };
        }
        look = watch.wait(due.saturating_duration_since(Instant::now()).min(STOP_WAIT));
    }
}

/// A watch on the consent folder: Linux's inotify, which wakes the thread
/// at once on any change to a file in it.
#[cfg(target_os = "linux")]
struct Watch {
    folder: PathBuf,
    fd: Option<rustix::fd::OwnedFd>,
    tried: Instant,
}

#[cfg(target_os = "linux")]
impl Watch {
    fn new(folder: &Path) -> Self {
        let mut watch = Self {
            folder: folder.to_path_buf(),
            fd: None,
            tried: Instant::now(),
        };
        watch.add();
        watch
    }

    /// The watch made again: none while the folder is not there.
    fn add(&mut self) {
        use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
        self.tried = Instant::now();
        self.fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)
            .and_then(|fd| {
                inotify::add_watch(
                    &fd,
                    &self.folder,
                    WatchFlags::CLOSE_WRITE
                        | WatchFlags::MODIFY
                        | WatchFlags::ATTRIB
                        | WatchFlags::CREATE
                        | WatchFlags::DELETE
                        | WatchFlags::MOVED_FROM
                        | WatchFlags::MOVED_TO
                        | WatchFlags::DELETE_SELF
                        | WatchFlags::MOVE_SELF
                        | WatchFlags::ONLYDIR,
                )
                .map(|_| fd)
            })
            .ok();
    }

    /// Waits at most `most` for a change: whether the folder may have
    /// changed (an event came, or there is no watch and [`POLL`] passed).
    fn wait(&mut self, most: Duration) -> bool {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        use rustix::fs::inotify::{ReadFlags, Reader};
        let (Some(fd), Ok(timeout)) = (self.fd.as_ref(), Timespec::try_from(most)) else {
            std::thread::sleep(most.min(POLL));
            if self.fd.is_none() && self.tried.elapsed() >= Duration::from_secs(1) {
                self.add();
            }
            return true;
        };
        let lost = {
            let mut fds = [PollFd::new(fd, PollFlags::IN)];
            match poll(&mut fds, Some(&timeout)) {
                Ok(0) => return false,
                Ok(_) => {
                    let mut buffer = [std::mem::MaybeUninit::<u8>::uninit(); 1024];
                    let mut events = Reader::new(fd, &mut buffer);
                    let mut lost = false;
                    while let Ok(event) = events.next() {
                        lost |= event.events().intersects(
                            ReadFlags::IGNORED
                                | ReadFlags::DELETE_SELF
                                | ReadFlags::MOVE_SELF
                                | ReadFlags::UNMOUNT,
                        );
                    }
                    lost
                }
                Err(error) => error != rustix::io::Errno::INTR,
            }
        };
        // The folder gone, moved or unmounted, or the watch broken: made
        // again at the next wait that has none, and read every POLL till then.
        if lost {
            self.fd = None;
        }
        true
    }
}

/// Off Linux (a developer's computer) there is no watch: the folder is read
/// every [`POLL`].
#[cfg(not(target_os = "linux"))]
struct Watch;

#[cfg(not(target_os = "linux"))]
impl Watch {
    fn new(_: &Path) -> Self {
        Self
    }

    fn wait(&mut self, most: Duration) -> bool {
        std::thread::sleep(most.min(POLL));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::consent;

    struct Room {
        root: PathBuf,
        folder: PathBuf,
        bus: pai_bus::Bus,
    }

    impl Room {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("cs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let folder = root.join("consent");
            std::fs::create_dir_all(&folder).unwrap();
            let bus = pai_bus::Bus::new(root.join("bus"))
                .unwrap()
                .boot_id(Some("consent-test"));
            Self { root, folder, bus }
        }

        fn listen(&self) -> pai_bus::Subscriber {
            self.bus
                .subscribe_typed(ConsentState::TOPIC, "test", ConsentState::TYPE)
                .unwrap()
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// The first message whose `key` is `allowed`, within `within`, and how
    /// long it took.
    fn until(
        listen: &mut pai_bus::Subscriber,
        key: &str,
        allowed: bool,
        within: Duration,
    ) -> Option<(ConsentState, Duration)> {
        let began = Instant::now();
        while began.elapsed() < within {
            if let Some(message) = listen.recv(Duration::from_millis(20)).unwrap() {
                let state: ConsentState = message.parse().unwrap();
                state.check().unwrap();
                if state.allowed(key) == allowed {
                    return Some((state, began.elapsed()));
                }
            }
        }
        None
    }

    fn unix_s() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    /// The voice says what the folder holds at once, a change by either
    /// writer within 200 ms (the voice's own spoken yes, through its
    /// storage; root's helper's app yes and its off, through the same
    /// `consent::Held` calls `pai-setup change` makes), and the same again
    /// every second while nothing changes.
    #[test]
    fn a_change_by_either_writer_is_said_at_once_and_every_second_after() {
        let room = Room::new("writers");
        let mut listen = room.listen();
        let out = ConsentOut::start(room.bus.clone(), room.folder.clone(), false).unwrap();
        let (first, _) = until(
            &mut listen,
            consent::FACE_EXPRESSIONS,
            false,
            Duration::from_secs(2),
        )
        .expect("said at start");
        assert!(first.face_expressions.gone && !first.room_sounds.allowed);
        // The voice's own writer: a spoken yes to face expressions.
        let face = consent::file_in(&room.folder, consent::FACE_EXPRESSIONS).unwrap();
        crate::onboarding::storage::keep_yes(&face, consent::FACE_EXPRESSIONS, unix_s(), None)
            .unwrap();
        let (state, took) = until(
            &mut listen,
            consent::FACE_EXPRESSIONS,
            true,
            Duration::from_secs(2),
        )
        .expect("the voice's yes");
        assert!(took < Duration::from_millis(200), "{took:?}");
        assert_eq!(
            state.face_expressions.by.as_deref(),
            Some(consent::BY_VOICE)
        );
        // Root's helper: the app's yes to seen activity, then its off,
        // holding the folder as `pai-setup change` does.
        let held = consent::hold(&room.folder).unwrap();
        held.keep_yes(consent::SEEN_ACTIVITY, unix_s(), consent::BY_APP)
            .unwrap();
        drop(held);
        let (state, took) = until(
            &mut listen,
            consent::SEEN_ACTIVITY,
            true,
            Duration::from_secs(2),
        )
        .expect("the app's yes");
        assert!(took < Duration::from_millis(200), "{took:?}");
        assert_eq!(state.seen_activity.by.as_deref(), Some(consent::BY_APP));
        assert!(state.face_expressions.allowed, "the voice's yes stands");
        let held = consent::hold(&room.folder).unwrap();
        held.take_back(consent::SEEN_ACTIVITY).unwrap();
        drop(held);
        let (state, took) = until(
            &mut listen,
            consent::SEEN_ACTIVITY,
            false,
            Duration::from_secs(2),
        )
        .expect("the app's off");
        assert!(took < Duration::from_millis(200), "{took:?}");
        assert!(state.seen_activity.gone);
        // Nothing changes: the same, about once a second.
        while listen.recv(Duration::from_millis(50)).unwrap().is_some() {}
        let began = Instant::now();
        let mut said = Vec::new();
        while began.elapsed() < Duration::from_millis(2_500) {
            if let Some(message) = listen.recv(Duration::from_millis(50)).unwrap() {
                said.push(message.parse::<ConsentState>().unwrap());
            }
        }
        assert!((2..=3).contains(&said.len()), "{}", said.len());
        assert!(said.iter().all(|again| *again == state));
        drop(out);
    }

    /// A change is said three times, 10 ms apart; a message is declared good
    /// for 3 s and stamped on the monotonic clock.
    #[test]
    fn a_change_is_said_three_times_and_each_lasts_three_seconds() {
        let room = Room::new("times");
        let mut listen = room.listen();
        let _out = ConsentOut::start(room.bus.clone(), room.folder.clone(), false).unwrap();
        until(
            &mut listen,
            consent::ROOM_SOUNDS,
            false,
            Duration::from_secs(2),
        )
        .unwrap();
        while listen.recv(Duration::from_millis(30)).unwrap().is_some() {}
        let held = consent::hold(&room.folder).unwrap();
        held.keep_yes(consent::ROOM_SOUNDS, unix_s(), consent::BY_APP)
            .unwrap();
        drop(held);
        let mut yes = 0;
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(400) {
            if let Some(message) = listen.recv(Duration::from_millis(20)).unwrap() {
                assert_eq!(message.header.expires_ms, Some(3_000));
                assert!(message.header.clock.is_some());
                yes += usize::from(
                    message
                        .parse::<ConsentState>()
                        .unwrap()
                        .allowed(consent::ROOM_SOUNDS),
                );
            }
        }
        assert_eq!(yes, TIMES as usize);
        assert_eq!(
            room.bus.declaration(ConsentState::TOPIC).unwrap(),
            Some(ConsentState::declaration())
        );
    }

    /// The default's yes (#7767) as the voice reads it: no file is a yes
    /// only with the switch on and the old nos kept; a kept no stays no.
    #[test]
    fn the_default_is_the_voices_own_reading() {
        let room = Room::new("default");
        let mut listen = room.listen();
        let _out = ConsentOut::start(room.bus.clone(), room.folder.clone(), true).unwrap();
        until(
            &mut listen,
            consent::SEEN_ACTIVITY,
            false,
            Duration::from_secs(2),
        )
        .unwrap();
        std::fs::write(room.folder.join(consent::OLD_NOS_DONE), b"").unwrap();
        let (state, _) = until(
            &mut listen,
            consent::SEEN_ACTIVITY,
            true,
            Duration::from_secs(2),
        )
        .expect("the default's yes");
        assert!(state.seen_activity.kept().by_default);
        let held = consent::hold(&room.folder).unwrap();
        held.keep_no(consent::SEEN_ACTIVITY, unix_s(), consent::BY_VOICE)
            .unwrap();
        drop(held);
        let (state, _) = until(
            &mut listen,
            consent::SEEN_ACTIVITY,
            false,
            Duration::from_secs(2),
        )
        .expect("a kept no");
        assert!(state.seen_activity.no && !state.seen_activity.gone);
    }

    /// The end-to-end time of a no, from the writer's change to a reader's
    /// gate (`pai_msgs::ConsentFollow`, as the eyes, pai-ears, pai-seen
    /// and pai-skills hold it): within 1 s, as a stopped voice is no
    /// within 3 s.
    #[test]
    fn a_no_reaches_a_reader_within_a_second_and_a_stopped_voice_within_three() {
        let room = Room::new("end");
        let reader = pai_msgs::ConsentFollow::hear(room.listen()).unwrap();
        let out = ConsentOut::start(room.bus.clone(), room.folder.clone(), false).unwrap();
        let wait_for = |allowed: bool, within: Duration| {
            let began = Instant::now();
            while reader.allowed(consent::FACE_EXPRESSIONS) != allowed {
                assert!(began.elapsed() < within, "{allowed} not followed");
                std::thread::sleep(Duration::from_millis(1));
            }
            began.elapsed()
        };
        let face = consent::file_in(&room.folder, consent::FACE_EXPRESSIONS).unwrap();
        crate::onboarding::storage::keep_yes(&face, consent::FACE_EXPRESSIONS, unix_s(), None)
            .unwrap();
        let yes = wait_for(true, Duration::from_secs(2));
        let held = consent::hold(&room.folder).unwrap();
        held.take_back(consent::FACE_EXPRESSIONS).unwrap();
        drop(held);
        let no = wait_for(false, Duration::from_secs(1));
        eprintln!("consent end to end: a yes in {yes:?}, a no in {no:?}");
        assert!(no < Duration::from_millis(500), "{no:?}");
        // The voice stops while the yes stands: every reader says no within
        // 3 s of its last message.
        crate::onboarding::storage::keep_yes(&face, consent::FACE_EXPRESSIONS, unix_s(), None)
            .unwrap();
        wait_for(true, Duration::from_secs(2));
        drop(out);
        let gone = wait_for(false, Duration::from_millis(3_500));
        eprintln!("consent end to end: the voice stopped, no in {gone:?}");
        assert!(gone <= Duration::from_millis(3_200), "{gone:?}");
    }
}
