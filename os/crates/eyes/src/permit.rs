//! Whether the camera may be open: the voice's grant on
//! `voice/camera_permit` (`pai_msgs::CameraPermit`, #10152), yes at least
//! every [`STALE`], and a no closes it at once. A no that asks for a receipt
//! of its close (`close_receipt`, #1802) is kept for the eyes' loop to read
//! ([`Permit::receipts_asked`]).
//!
//! Only the voice service says any of it: the eyes subscribe with the
//! topic's one writer, `lamp-voice.service` run as root
//! ([`pai_msgs::CameraPermit::WRITERS`], `pai_bus::Bus::subscribe_from`).
//! Each datagram's sender is named by the kernel (`SO_PASSCRED` and
//! `SCM_CREDENTIALS`, its pid's cgroup read then, `pai_bus::caller`), and
//! one from anyone else is passed over before a byte of it is read: it never
//! opens, keeps or extends the camera, and asks nothing. Each is counted
//! ([`Permit::refused`]) and each sender said once in the journal, by its
//! unit and uid only. A sender the kernel could not name (off Linux, or one
//! gone before its datagram was read) is refused too. The topic's kept file,
//! which any group member could write, is never read: after the eyes start,
//! the camera opens with the voice's next yes, within 0.5 s.
//!
//! Until #10152 the same grant came as datagrams on the eyes' own
//! `permit.sock`, with the same check (#10556): the topic carries it with
//! the same lifetime, revocation and receipt.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use pai_bus::{Bus, Header, Now, StampClock, Subscriber};
use pai_msgs::CameraPermit;

/// A permission older than this has run out.
pub const STALE: Duration = CameraPermit::LIFESPAN;

/// The one unit the eyes take a grant from, run as root
/// (`deploy/product/lamp-voice.service`; [`CameraPermit::WRITERS`]).
pub const VOICE_UNIT: &str = "lamp-voice.service";

/// The eyes' subscriber's name on `voice/camera_permit`.
pub const SUBSCRIBER: &str = "eyes_permit";

/// How long the permit thread waits on the topic at a time: only how often
/// it brings [`Permit::refused`] up to date while nothing comes.
const WAIT: Duration = Duration::from_millis(500);

/// The eyes' subscription to the camera's grant, from the voice's service
/// alone ([`CameraPermit::WRITERS`]), made as the eyes start so that the
/// voice's publisher finds it at once: [`Permit::hear`] reads it.
pub fn subscribe(bus: &Bus) -> io::Result<Subscriber> {
    bus.subscribe_from(
        CameraPermit::TOPIC,
        SUBSCRIBER,
        CameraPermit::TYPE,
        CameraPermit::WRITERS,
    )
}

/// The receipt asked for, said only once the camera is shut (#1802).
#[derive(Debug)]
pub struct CloseReceipt {
    asked: Option<u64>,
    /// Whether the last stop of the device returned without a fault. True
    /// before any open: nothing is held.
    released: bool,
}

impl Default for CloseReceipt {
    fn default() -> Self {
        Self {
            asked: None,
            released: true,
        }
    }
}

impl CloseReceipt {
    /// A receipt asked for; a newer ask replaces one not yet said.
    pub fn asked(&mut self, close: u64) {
        self.asked = Some(close);
    }

    /// Every stop of the device, with whether it returned without a fault.
    pub fn stopped<E>(&mut self, result: Result<(), E>) {
        self.released = result.is_ok();
    }

    /// The receipt to say now, once, if one is asked and the camera is
    /// shut. With the camera open nothing is said and the ask waits.
    pub fn due(&mut self, shut: bool) -> Option<pai_msgs::CameraClosed> {
        if !shut {
            return None;
        }
        self.asked.take().map(|close| pai_msgs::CameraClosed {
            close,
            released: self.released,
        })
    }
}

/// The newest permission heard, if it has not been taken back.
///
/// A thread of its own waits on the topic and stamps each permission with
/// when the voice gave it ([`given_at`]): not when the eyes got round to it,
/// nor when it reached them. One that queued up while the camera was blocked
/// opening, or in the socket's queue, has aged all that time and cannot
/// renew a permission that has run out.
#[derive(Debug, Default, Clone)]
pub struct Permit {
    last_us: Arc<Mutex<Option<u64>>>,
    at: Arc<Mutex<Option<Instant>>>,
    /// The receipts asked for, newest last, at most [`HEARD`].
    receipts: Arc<Mutex<Vec<u64>>>,
    /// Which hold this is ([`Permit::held`]): one more at each close and at
    /// each permission after one ran out, changed only under `at`'s lock.
    hold: Arc<AtomicU64>,
    /// Datagrams refused for their sender, as the subscriber counted them.
    refused: Arc<AtomicU64>,
    /// Set and signalled at each grant taken ([`Permit::apply`]), from the
    /// topic or the `eyes/permit` service: the loop's sleep
    /// ([`Permit::wait`]) ends at once (`pace`).
    wake: Arc<(Mutex<bool>, Condvar)>,
}

/// Wakes the loop's [`Permit::wait`].
fn ring(wake: &(Mutex<bool>, Condvar)) {
    let (heard, ring) = wake;
    *heard
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    ring.notify_all();
}

/// Receipts asked for kept for the loop at most: an older one is dropped
/// when another comes.
pub const HEARD: usize = 8;

/// When a grant read at `arrived` was given: by its header's stamp, when the
/// header says it is this boot's monotonic clock (the voice's always is), so
/// a grant that waited in a queue has aged all that while and lasts
/// [`STALE`] from its sending, never from its reading; by `arrived` for a
/// header that names no such clock. `None` for one older than this
/// process's clock can say, which has long run out.
pub fn given_at(header: &Header, now: &Now<'_>, arrived: Instant) -> Option<Instant> {
    if header.stamp_clock(now) != StampClock::Monotonic {
        return Some(arrived);
    }
    arrived.checked_sub(Duration::from_micros(
        now.monotonic_us.saturating_sub(header.at_us),
    ))
}

impl Permit {
    /// Hears the grant on `subscriber` from now on, from whoever it takes it
    /// from: [`subscribe`]'s, the voice's service alone, on a lamp; a test's
    /// own. If the topic fails, nothing renews the permission and the camera
    /// closes once it has run out.
    pub fn hear(mut subscriber: Subscriber) -> io::Result<Self> {
        let permit = Permit::default();
        let reader = permit.clone();
        std::thread::Builder::new()
            .name("permit".into())
            .spawn(move || {
                loop {
                    let message = match subscriber.recv(WAIT) {
                        Ok(message) => message,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => {
                            eprintln!(
                                "lamp-eyes: the camera's grant can't be read any more ({error}): nothing renews it, and the camera closes once the last one runs out"
                            );
                            break;
                        }
                    };
                    let arrived = Instant::now();
                    reader.refused.store(subscriber.refused(), Ordering::Relaxed);
                    // Anything but a grant (an expired one, another type, a
                    // payload that does not read as one) says nothing.
                    let Some(message) = message else {
                        continue;
                    };
                    let Ok(grant) = message.parse::<CameraPermit>() else {
                        continue;
                    };
                    reader.apply(grant, &message.header, &subscriber.now(), arrived);
                }
            })?;
        Ok(permit)
    }

    // One order for both transports. A queued yes cannot undo a newer no.
    // Each grant taken wakes the loop's sleep at once ([`Permit::wait`]),
    // from the topic and the `eyes/permit` service alike.
    pub(crate) fn apply(
        &self,
        grant: CameraPermit,
        header: &Header,
        now: &Now<'_>,
        arrived: Instant,
    ) -> bool {
        let stamp = if header.stamp_clock(now) == StampClock::Monotonic {
            header.at_us
        } else {
            now.monotonic_us
        };
        let given = given_at(header, now, arrived);
        let mut last = self.last_us.lock().unwrap_or_else(|p| p.into_inner());
        if grant.allowed
            && (last.is_some_and(|v| stamp <= v) || given.is_none_or(|at| at.elapsed() >= STALE))
        {
            return false;
        }
        *last = Some(last.map_or(stamp, |v| v.max(stamp)));
        let mut at = self.at.lock().unwrap_or_else(|p| p.into_inner());
        if !grant.allowed || at.is_none_or(|at| at.elapsed() >= STALE) {
            self.hold.fetch_add(1, Ordering::Relaxed);
        }
        *at = if grant.allowed { given } else { None };
        if let Some(close) = grant.close_receipt {
            let mut receipts = self.receipts.lock().unwrap_or_else(|p| p.into_inner());
            if receipts.len() >= HEARD {
                receipts.remove(0);
            }
            receipts.push(close);
        }
        ring(&self.wake);
        true
    }

    /// Sleeps up to `most`, or until a grant is taken (a permission given or
    /// taken back, or a receipt asked; [`Permit::apply`]): whether one was.
    /// One taken since the last wait ends this one at once.
    pub fn wait(&self, most: Duration) -> bool {
        let (heard, ring) = &*self.wake;
        let mut heard = heard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !*heard {
            heard = ring
                .wait_timeout_while(heard, most, |heard| !*heard)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        std::mem::replace(&mut *heard, false)
    }

    /// Datagrams refused so far for their sender (not the voice's service).
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The receipts asked for since the last call, oldest first.
    pub fn receipts_asked(&self) -> Vec<u64> {
        std::mem::take(
            &mut *self
                .receipts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    /// How long the permission holds from now, or `None` with none: the
    /// loop sleeps no longer, so one that runs out (the voice gone) closes
    /// the camera on time.
    pub fn remaining(&self) -> Option<Duration> {
        self.at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .and_then(|at| STALE.checked_sub(at.elapsed()))
    }

    /// Whether the camera may be open now.
    pub fn holds(&self) -> bool {
        self.at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some_and(|at| at.elapsed() < STALE)
    }

    /// The hold the camera may be open under now, or `None`: another once
    /// it was taken back or ran out, though it is given again.
    pub fn held(&self) -> Option<u64> {
        let at = self
            .at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        at.is_some_and(|at| at.elapsed() < STALE)
            .then(|| self.hold.load(Ordering::Relaxed))
    }

    /// A camera that has just opened, kept only if the permission still
    /// holds: an open can take longer than a permission lasts, and one taken
    /// back meanwhile closes the camera before any frame is read.
    pub fn opened<P>(&self, port: P, close: impl FnOnce(P)) -> Option<P> {
        if self.holds() {
            Some(port)
        } else {
            close(port);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::caller::Caller;
    use pai_bus::{Bus, Namer, Publisher};

    /// How long the camera takes to open in these tests, unless said.
    const OPENING: Duration = Duration::from_millis(100);

    /// A bus of the test's own, removed after.
    struct Root(std::path::PathBuf);

    impl Root {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "lep{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            Self(root)
        }

        fn bus(&self) -> Bus {
            Bus::new(&self.0).unwrap().rescan_every(Duration::ZERO)
        }

        /// A publisher of the grant, as the voice's (`EyesLink`).
        fn voice(&self) -> Publisher {
            let mut voice = self
                .bus()
                .publisher_declared(CameraPermit::TOPIC, &CameraPermit::declaration(), "voice")
                .unwrap();
            assert!(voice.stamp_monotonic_clock() || cfg!(not(target_os = "linux")));
            voice
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn say(voice: &mut Publisher, allowed: bool, close_receipt: Option<u64>) {
        say_at(voice, allowed, close_receipt, pai_bus::monotonic_us());
    }

    /// A grant stamped as given at `at_us` on this boot's monotonic clock.
    fn say_at(voice: &mut Publisher, allowed: bool, close_receipt: Option<u64>, at_us: u64) {
        voice
            .publish_json(
                at_us,
                &CameraPermit {
                    allowed,
                    close_receipt,
                },
            )
            .unwrap();
    }

    /// This process named as `unit` run as `uid`, as the kernel names the
    /// voice's process on a lamp: on Linux only a sender the kernel named as
    /// this very process; off Linux, where the kernel names nobody, the test
    /// stands in for it.
    fn named_as(uid: u32, unit: &'static str) -> Namer {
        Box::new(move |kernel: Option<&Caller>| {
            let this = if cfg!(target_os = "linux") {
                kernel.is_some_and(|kernel| kernel.pid == std::process::id())
            } else {
                kernel.is_none()
            };
            this.then(|| Caller {
                pid: std::process::id(),
                uid,
                unit: Some(unit.to_owned()),
            })
        })
    }

    /// The eyes hearing the topic from the units in `CameraPermit::WRITERS`,
    /// this test's process named as `unit` run as `uid`.
    fn eyes_hearing(root: &Root, uid: u32, unit: &'static str) -> Permit {
        let subscriber = root
            .bus()
            .subscribe_from_naming(
                CameraPermit::TOPIC,
                SUBSCRIBER,
                CameraPermit::TYPE,
                CameraPermit::WRITERS,
                named_as(uid, unit),
            )
            .unwrap();
        Permit::hear(subscriber).unwrap()
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let waited = Instant::now();
        while !done() {
            assert!(waited.elapsed() < Duration::from_secs(2), "never {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn permitted(root: &Root) -> (Permit, Publisher) {
        let permit = eyes_hearing(root, 0, VOICE_UNIT);
        let mut voice = root.voice();
        say(&mut voice, true, None);
        until("heard", || permit.holds());
        (permit, voice)
    }

    /// The loop's sleep (`pace`) ends the moment the voice takes the camera
    /// back, not at its end: a 10 s sleep ends within the second this test
    /// allows (about 20 ms on the Mac), with the permission already gone. With nothing heard it
    /// sleeps its whole time and says so.
    #[test]
    fn the_loops_sleep_ends_when_the_voice_takes_the_camera_back() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        // The grant itself woke a wait; nothing since.
        let _ = permit.wait(Duration::ZERO);
        let began = Instant::now();
        assert!(!permit.wait(Duration::from_millis(30)));
        assert!(began.elapsed() >= Duration::from_millis(30));
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            say(&mut voice, false, None);
            voice
        });
        let began = Instant::now();
        assert!(permit.wait(Duration::from_secs(10)));
        assert!(
            began.elapsed() < Duration::from_millis(1_000),
            "{:?}",
            began.elapsed()
        );
        assert!(!permit.holds());
        drop(sender.join().unwrap());
    }

    /// A datagram heard before the wait ends the next wait at once.
    #[test]
    fn a_word_heard_between_waits_ends_the_next_at_once() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        say(&mut voice, false, Some(3));
        let waited = Instant::now();
        while permit.receipts_asked().is_empty() {
            assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
            std::thread::sleep(Duration::from_millis(1));
        }
        let began = Instant::now();
        assert!(permit.wait(Duration::from_secs(10)));
        assert!(began.elapsed() < Duration::from_millis(100));
    }

    /// Renewing a permission keeps its hold. Closing it or letting it expire ends that hold.
    #[test]
    fn each_close_and_each_permission_after_one_ran_out_is_another_hold() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        let first = permit.held().unwrap();
        say(&mut voice, true, None);
        std::thread::sleep(OPENING);
        assert_eq!(permit.held(), Some(first));
        say(&mut voice, false, None);
        until("closed", || permit.held().is_none());
        say(&mut voice, true, None);
        until("heard", || permit.held().is_some());
        let second = permit.held().unwrap();
        assert_ne!(second, first);
        *permit.at.lock().unwrap() = Instant::now().checked_sub(Duration::from_millis(1_600));
        assert_eq!(permit.held(), None);
        say(&mut voice, true, None);
        until("heard", || permit.held().is_some());
        assert_ne!(permit.held(), Some(second));
        assert_eq!(permit.refused(), 0);
    }

    /// A yes lasts 1.5 s from when the voice gave it, by its stamp, not from
    /// when the eyes read it: one read 1.4 s after it was given, still inside
    /// its lifespan, is taken (a new hold), and has run out 0.1 s later. Read
    /// as fresh, it would have held the camera up to 2.9 s after it was given.
    #[test]
    fn a_grant_is_as_old_as_its_stamp_not_its_reading() {
        let root = Root::new();
        let permit = eyes_hearing(&root, 0, VOICE_UNIT);
        let mut voice = root.voice();
        if root.bus().this_boot().is_none() {
            return; // no boot id here: no stamp on this clock to age by.
        }
        let given = pai_bus::monotonic_us().saturating_sub(1_400_000);
        say_at(&mut voice, true, None, given);
        until("taken", || permit.hold.load(Ordering::Relaxed) == 1);
        assert_eq!(permit.refused(), 0);
        std::thread::sleep(Duration::from_millis(250));
        assert!(!permit.holds(), "a yes given 1.65 s ago still holds");
        assert_eq!(permit.held(), None);
        // A yes given now holds, as always, as another hold.
        say(&mut voice, true, None);
        until("held", || permit.holds());
        assert_eq!(permit.held(), Some(2));
    }

    /// The stamp is what ages a grant only when it is this boot's monotonic
    /// clock; a header that says no clock (an older voice, a tool) is aged
    /// from its reading, as before.
    #[test]
    fn a_grant_with_no_monotonic_stamp_is_aged_from_its_reading() {
        let header = |clock: Option<&str>| Header {
            topic: CameraPermit::TOPIC.into(),
            kind: pai_bus::Kind::Latest,
            enc: pai_bus::JSON.into(),
            type_name: Some(CameraPermit::TYPE.into()),
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 1_000_000,
            at_unix_ms: 1,
            expires_ms: Some(1_500),
            clock: clock.map(str::to_owned),
        };
        let now = Now {
            unix_ms: 2,
            monotonic_us: 2_400_000,
            boot_id: Some("this-boot"),
        };
        let arrived = Instant::now();
        assert_eq!(given_at(&header(None), &now, arrived), Some(arrived));
        assert_eq!(
            given_at(&header(Some("this-boot")), &now, arrived),
            arrived.checked_sub(Duration::from_millis(1_400))
        );
    }

    #[test]
    fn a_permission_taken_back_during_the_open_closes_the_camera() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        // The camera is opening; meanwhile the voice service says no.
        say(&mut voice, false, None);
        std::thread::sleep(OPENING);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_permission_run_out_during_the_open_closes_the_camera() {
        let root = Root::new();
        let (permit, _voice) = permitted(&root);
        // An open of 1.6 s outlives a permission of 1.5 s.
        *permit.at.lock().unwrap() = Instant::now().checked_sub(Duration::from_millis(1_600));
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_renewal_sent_early_in_a_long_open_has_run_out_when_it_returns() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        // About 40 ms into an open of 1.6 s comes the last renewal: the voice
        // service then stops. When the open returns, that renewal is over
        // 1.5 s old, however late the eyes read it.
        std::thread::sleep(Duration::from_millis(40));
        say(&mut voice, true, None);
        std::thread::sleep(Duration::from_millis(1_600));
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_permission_that_still_holds_keeps_the_camera_open() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        say(&mut voice, true, None);
        std::thread::sleep(OPENING);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), Some("port"));
        assert!(!closed);
    }

    /// A no that asks for a receipt closes the camera and keeps the ask for
    /// the loop, at most [`HEARD`] of them, the newest.
    #[test]
    fn a_no_asking_a_receipt_closes_and_keeps_the_ask_for_the_loop() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        assert!(permit.receipts_asked().is_empty());
        say(&mut voice, false, Some(7));
        until("asked", || !permit.receipts.lock().unwrap().is_empty());
        assert!(!permit.holds());
        assert_eq!(permit.receipts_asked(), [7]);
        assert!(permit.receipts_asked().is_empty());
        for close in 0..HEARD as u64 + 3 {
            say(&mut voice, false, Some(close));
        }
        until("all asked", || {
            permit.receipts.lock().unwrap().last() == Some(&(HEARD as u64 + 2))
        });
        let asked = permit.receipts_asked();
        assert_eq!(asked.len(), HEARD);
        assert_eq!(asked[0], 3);
    }

    /// The product's check: this test is not lamp-voice.service run as root
    /// (off Linux the kernel names no sender at all), so nothing it says is
    /// taken: the camera stays closed and nothing is asked. A kept value it
    /// wrote is never read in place of a datagram.
    #[test]
    fn a_grant_from_anyone_but_the_voice_service_is_refused_and_the_camera_stays_closed() {
        let root = Root::new();
        let permit = Permit::hear(subscribe(&root.bus()).unwrap()).unwrap();
        let mut forger = root.voice();
        say(&mut forger, true, None);
        until("refused", || permit.refused() >= 1);
        assert!(root.0.join(CameraPermit::TOPIC).join("latest").exists());
        std::thread::sleep(Duration::from_millis(50));
        assert!(!permit.holds());
        assert_eq!(permit.held(), None);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed, "a camera opened meanwhile is shut at once");
        // Neither a renewal nor an ask is taken.
        say(&mut forger, true, None);
        say(&mut forger, false, Some(7));
        say(&mut forger, true, None);
        until("refused", || permit.refused() >= 4);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!permit.holds());
        assert!(permit.receipts_asked().is_empty());
        assert_eq!(permit.refused(), 4);
    }

    /// The unit and the user, both, as the kernel names them: the voice's
    /// service as root is taken; another unit as root, or the voice's unit as
    /// lampos, is refused and the camera stays closed.
    #[test]
    fn the_voice_service_s_grants_are_taken_and_another_unit_s_refused() {
        let root = Root::new();
        let (permit, mut voice) = permitted(&root);
        say(&mut voice, false, Some(7));
        until("closed", || !permit.holds());
        assert_eq!(permit.receipts_asked(), [7]);
        assert_eq!(permit.refused(), 0);
        for (uid, unit) in [(0, "lamp-skills.service"), (990, VOICE_UNIT)] {
            let root = Root::new();
            let permit = eyes_hearing(&root, uid, unit);
            let mut other = root.voice();
            say(&mut other, true, None);
            say(&mut other, false, Some(9));
            until("refused", || permit.refused() >= 2);
            std::thread::sleep(Duration::from_millis(20));
            assert!(!permit.holds(), "{unit} as {uid}");
            assert!(permit.receipts_asked().is_empty());
        }
    }

    /// While the lamp is private the voice says no (a mute's close, with its
    /// receipt asked): the camera stays closed, another part's yes in the
    /// meantime opens nothing, nor does the time passing, and only the
    /// voice's next yes opens it again.
    #[test]
    fn while_private_only_the_voices_next_yes_opens_the_camera() {
        let root = Root::new();
        // Which sender the kernel names, in turn: the voice's service as
        // root, or, while `other` is set, lamp-skills as root.
        let other = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let naming = Arc::clone(&other);
        let voice_named = named_as(0, VOICE_UNIT);
        let subscriber = root
            .bus()
            .subscribe_from_naming(
                CameraPermit::TOPIC,
                SUBSCRIBER,
                CameraPermit::TYPE,
                CameraPermit::WRITERS,
                Box::new(move |kernel| {
                    let mut named = voice_named(kernel);
                    if naming.load(Ordering::SeqCst)
                        && let Some(named) = named.as_mut()
                    {
                        named.unit = Some("lamp-skills.service".into());
                    }
                    named
                }),
            )
            .unwrap();
        let permit = Permit::hear(subscriber).unwrap();
        let mut voice = root.voice();
        say(&mut voice, true, None);
        until("opened", || permit.holds());
        // Private: the voice says no at once and asks for the receipt.
        say(&mut voice, false, Some(3));
        until("closed", || !permit.holds());
        assert_eq!(permit.receipts_asked(), [3]);
        other.store(true, Ordering::SeqCst);
        let mut skills = root.voice();
        for _ in 0..3 {
            say(&mut skills, true, None);
        }
        until("refused", || permit.refused() >= 3);
        other.store(false, Ordering::SeqCst);
        std::thread::sleep(OPENING);
        assert!(!permit.holds());
        assert_eq!(permit.held(), None);
        // The time passing opens nothing either: only a yes does.
        *permit.at.lock().unwrap() = None;
        assert!(!permit.holds());
        say(&mut voice, true, None);
        until("opened again", || permit.holds());
        assert_eq!(permit.refused(), 3);
    }

    /// The grant's latency over the topic, from the voice's publish to the
    /// eyes' permit changing (a yes: it holds; a no: it does not), `N` pairs
    /// (`LAMP_GRANT_BENCH_N`, 500 unless set) after one to warm up: p50, p95
    /// and the most, in microseconds. The publisher reads `subs/` with every
    /// message, as the voice's does at its two a second, and the eyes'
    /// subscriber checks each sender as a lamp's does (on Linux the kernel's
    /// credentials and the sender's cgroup are read for each). A bench, run by
    /// hand or by the lamp kit:
    /// `cargo test -p pai-eyes --lib -- --ignored --exact permit::tests::grant_latency --nocapture`.
    #[test]
    #[ignore = "a bench: run by hand or by the lamp kit"]
    fn grant_latency() {
        let pairs: usize = std::env::var("LAMP_GRANT_BENCH_N")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(500);
        let root = Root::new();
        let permit = eyes_hearing(&root, 0, VOICE_UNIT);
        let mut voice = root.voice();
        let (mut yes, mut no) = (Vec::new(), Vec::new());
        let acted = |wanted: bool, from: Instant| {
            while permit.holds() != wanted {
                assert!(from.elapsed() < Duration::from_secs(2), "never acted");
                std::hint::spin_loop();
            }
            from.elapsed()
        };
        for pair in 0..=pairs {
            let from = Instant::now();
            say(&mut voice, true, None);
            let took_yes = acted(true, from);
            let from = Instant::now();
            say(&mut voice, false, None);
            let took_no = acted(false, from);
            if pair > 0 {
                yes.push(took_yes);
                no.push(took_no);
            }
        }
        assert_eq!(permit.refused(), 0);
        let said = |taken: &mut Vec<Duration>| {
            taken.sort();
            let at = |share: f64| {
                taken[((taken.len() as f64 * share) as usize).min(taken.len() - 1)].as_micros()
            };
            format!(
                "p50={} p95={} max={}",
                at(0.50),
                at(0.95),
                taken.last().unwrap().as_micros()
            )
        };
        println!(
            "grant_latency transport=topic n={pairs} yes_us {} no_us {}",
            said(&mut yes),
            said(&mut no)
        );
    }

    #[test]
    fn a_receipt_is_said_once_only_after_the_camera_is_shut_and_says_a_failed_stop() {
        let mut receipt = CloseReceipt::default();
        assert_eq!(receipt.due(true), None, "nothing asked");
        receipt.asked(7);
        // Asked while the camera is still open: nothing yet, the ask waits.
        assert_eq!(receipt.due(false), None);
        receipt.stopped::<()>(Ok(()));
        assert_eq!(
            receipt.due(true),
            Some(pai_msgs::CameraClosed {
                close: 7,
                released: true
            })
        );
        assert_eq!(receipt.due(true), None, "said once");
        // A stop that faulted may leave the device held: said so.
        receipt.stopped(Err("STREAMOFF"));
        receipt.asked(8);
        receipt.asked(9);
        assert_eq!(
            receipt.due(true),
            Some(pai_msgs::CameraClosed {
                close: 9,
                released: false
            })
        );
    }
}
