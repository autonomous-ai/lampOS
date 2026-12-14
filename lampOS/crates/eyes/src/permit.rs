//! Whether the camera may be open: `{"camera":true}` on the permit socket
//! at least every [`STALE`], and `{"camera":false}` closes it at once.
//! Anything else on the socket (a full look's ask, `--full-look`; a close
//! receipt's ask, [`receipt_asked`]) is kept for the eyes' loop to read
//! ([`Permit::heard`]).
//!
//! Only the voice service says any of it: each datagram's sender is named by
//! the kernel (`SO_PASSCRED` and `SCM_CREDENTIALS`, its pid's cgroup read
//! then, `lamp_ipc::caller`), and one from anyone but `lamp-voice.service`
//! run as root ([`sender_may`]) is dropped before a byte of it is read: it
//! never opens, keeps or extends the camera, and asks nothing. Each is
//! counted ([`Permit::refused`]) and each sender said once in the journal,
//! by its unit and uid only. A sender the kernel could not name (off Linux,
//! or one gone before its datagram was read) is refused too.

use std::io;
use std::os::unix::net::UnixDatagram;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lamp_ipc::caller::Caller;

/// A permission older than this has run out.
pub const STALE: Duration = Duration::from_millis(1_500);

/// The one unit the eyes take a datagram from, run as root
/// (`deploy/product/lamp-voice.service`).
pub const VOICE_UNIT: &str = "lamp-voice.service";

/// Whether a sender, as the kernel names it, may say anything on the permit
/// socket: `lamp-voice.service` run as root, both, never one alone (as the
/// who socket's required-face check, `main.rs`). Root in another unit, the
/// parts run as `lampos` (lamp-skills, lamp-cloud, lamp-tasks' agents and
/// the rest), a login shell and a sender the kernel names no unit for may
/// not.
pub fn sender_may(caller: Option<&Caller>) -> bool {
    lamp_ipc::caller::is_unit_as(caller, Some(0), VOICE_UNIT)
}

/// Who may say anything on the socket, from the kernel's naming of each
/// datagram's sender: [`sender_may`] on a lamp; a test's own.
pub type May = Box<dyn Fn(Option<&Caller>) -> bool + Send>;

/// Senders refused that are said in the journal, each once: past this many,
/// a refusal is counted only.
pub const REFUSED_SAID: usize = 16;

/// The journal's line for the first datagram refused from a sender: its
/// unit and uid, and the count so far. Numbers and a unit's name only;
/// nothing of what it sent.
pub fn refused_line(unit: Option<&str>, uid: Option<u32>, refused: u64) -> String {
    let from = match (unit, uid) {
        (_, None) => "a sender the kernel did not name".to_owned(),
        (Some(unit), Some(uid)) => format!("{unit} as uid {uid}"),
        (None, Some(uid)) => format!("no system service as uid {uid}"),
    };
    format!(
        "a permit datagram from {from} refused: only {VOICE_UNIT} as root may grant the camera ({refused} refused so far)"
    )
}

/// What the voice service says about the camera: `Some(true)` it may be
/// open, `Some(false)` it must close now. Anything else says nothing.
pub fn of(datagram: &[u8]) -> Option<bool> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Message {
        camera: bool,
    }
    serde_json::from_slice::<Message>(datagram)
        .ok()
        .map(|message| message.camera)
}

/// The close the voice asks a receipt for (`{"close_receipt":N}`, #1802),
/// sent after its `{"camera":false}`. Anything else says nothing.
pub fn receipt_asked(datagram: &[u8]) -> Option<u64> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ask {
        close_receipt: u64,
    }
    serde_json::from_slice::<Ask>(datagram)
        .ok()
        .map(|ask| ask.close_receipt)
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
    pub fn due(&mut self, shut: bool) -> Option<lamp_msgs::CameraClosed> {
        if !shut {
            return None;
        }
        self.asked.take().map(|close| lamp_msgs::CameraClosed {
            close,
            released: self.released,
        })
    }
}

/// The newest permission heard, if it has not been taken back.
///
/// A thread of its own waits on the socket and stamps each permission when it
/// arrives. A permission is as old as when it came, not as when the eyes got
/// round to it: one that queued up while the camera was blocked opening has
/// aged all that time and cannot renew a permission that has run out.
#[derive(Debug, Default)]
pub struct Permit {
    at: Arc<Mutex<Option<Instant>>>,
    /// Datagrams that are not a permission, newest last, at most [`HEARD`].
    others: Arc<Mutex<Vec<Vec<u8>>>>,
    /// Which hold this is ([`Permit::held`]): one more at each close and at
    /// each permission after one ran out, changed only under `at`'s lock.
    hold: Arc<AtomicU64>,
    /// Datagrams dropped for their sender ([`sender_may`]).
    refused: Arc<AtomicU64>,
}

/// Datagrams other than a permission kept for the loop at most: an older
/// one is dropped when another comes.
pub const HEARD: usize = 8;

impl Permit {
    /// Hears the socket from now on, from `lamp-voice.service` run as root
    /// only ([`sender_may`]). If the socket fails, nothing renews the
    /// permission and the camera closes once it has run out.
    pub fn listen(socket: UnixDatagram) -> io::Result<Self> {
        Self::listen_allowing(socket, Box::new(sender_may))
    }

    /// Hears the socket from now on, from the senders `may` lets in: every
    /// other datagram is dropped, counted and its sender said once.
    pub fn listen_allowing(socket: UnixDatagram, may: May) -> io::Result<Self> {
        socket.set_nonblocking(false)?;
        // Before the first datagram: from here each one comes with its
        // sender's credentials, which no unprivileged sender can forge.
        lamp_ipc::caller::pass_credentials(&socket)?;
        let permit = Permit::default();
        let at = Arc::clone(&permit.at);
        let others = Arc::clone(&permit.others);
        let hold = Arc::clone(&permit.hold);
        let refused = Arc::clone(&permit.refused);
        std::thread::Builder::new()
            .name("permit".into())
            .spawn(move || {
                let mut datagram = [0u8; 64];
                // The senders refused that the journal has said, by unit and uid.
                let mut said: Vec<(Option<String>, Option<u32>)> = Vec::new();
                loop {
                    let (length, caller) =
                        match lamp_ipc::caller::recv_with_caller(&socket, &mut datagram) {
                            Ok(received) => received,
                            // Longer than any message here: read whole and dropped.
                            Err(error) if error.kind() == io::ErrorKind::InvalidData => continue,
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        };
                    if !may(caller.as_ref()) {
                        let count = refused.fetch_add(1, Ordering::Relaxed) + 1;
                        let sender = (
                            caller.as_ref().and_then(|caller| caller.unit.clone()),
                            caller.as_ref().map(|caller| caller.uid),
                        );
                        if said.len() < REFUSED_SAID && !said.contains(&sender) {
                            eprintln!(
                                "lamp-eyes: {}",
                                refused_line(sender.0.as_deref(), sender.1, count)
                            );
                            said.push(sender);
                        }
                        continue;
                    }
                    let heard = match of(&datagram[..length]) {
                        Some(true) => Some(Instant::now()),
                        Some(false) => None,
                        None => {
                            let mut others = others
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            if others.len() >= HEARD {
                                others.remove(0);
                            }
                            others.push(datagram[..length].to_vec());
                            continue;
                        }
                    };
                    let mut at = at.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if heard.is_none() || at.is_none_or(|at| at.elapsed() >= STALE) {
                        hold.fetch_add(1, Ordering::Relaxed);
                    }
                    *at = heard;
                }
            })?;
        Ok(permit)
    }

    /// Datagrams dropped so far for their sender ([`sender_may`]).
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The datagrams heard since the last call that were not a permission,
    /// oldest first.
    pub fn heard(&self) -> Vec<Vec<u8>> {
        std::mem::take(
            &mut *self
                .others
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    /// Whether the camera may be open now.
    pub fn holds(&self) -> bool {
        self.at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some_and(|at| at.elapsed() < STALE)
    }

    /// The hold the camera may be open under now, or `None`: another once
    /// it was taken back or ran out, though it is given again. A photo yes
    /// waits only within one (`photo::PendingYes`, #2856).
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

    /// How long the camera takes to open in these tests, unless said.
    const OPENING: Duration = Duration::from_millis(100);

    /// The eyes hearing a voice the test lets in, whoever the kernel names.
    fn heard_from_anyone(eyes: UnixDatagram) -> Permit {
        Permit::listen_allowing(eyes, Box::new(|_| true)).unwrap()
    }

    fn permitted() -> (Permit, UnixDatagram) {
        let (voice, eyes) = UnixDatagram::pair().unwrap();
        let permit = heard_from_anyone(eyes);
        voice.send(br#"{"camera":true}"#).unwrap();
        let waited = Instant::now();
        while !permit.holds() {
            assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
            std::thread::sleep(Duration::from_millis(1));
        }
        (permit, voice)
    }

    /// A photo yes waits within one hold (#2856): a renewal keeps it; a
    /// close, though the permission comes again, or one run out, is another.
    #[test]
    fn each_close_and_each_permission_after_one_ran_out_is_another_hold() {
        let (permit, voice) = permitted();
        let first = permit.held().unwrap();
        let heard = |permit: &Permit, wanted: bool| {
            let waited = Instant::now();
            while permit.held().is_some() != wanted {
                assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        voice.send(br#"{"camera":true}"#).unwrap();
        std::thread::sleep(OPENING);
        assert_eq!(permit.held(), Some(first));
        voice.send(br#"{"camera":false}"#).unwrap();
        heard(&permit, false);
        voice.send(br#"{"camera":true}"#).unwrap();
        heard(&permit, true);
        let second = permit.held().unwrap();
        assert_ne!(second, first);
        *permit.at.lock().unwrap() = Instant::now().checked_sub(Duration::from_millis(1_600));
        assert_eq!(permit.held(), None);
        voice.send(br#"{"camera":true}"#).unwrap();
        heard(&permit, true);
        assert_ne!(permit.held(), Some(second));
    }

    #[test]
    fn a_permission_taken_back_during_the_open_closes_the_camera() {
        let (permit, voice) = permitted();
        // The camera is opening; meanwhile the voice service says no.
        voice.send(br#"{"camera":false}"#).unwrap();
        std::thread::sleep(OPENING);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_permission_run_out_during_the_open_closes_the_camera() {
        let (permit, _voice) = permitted();
        // An open of 1.6 s outlives a permission of 1.5 s.
        *permit.at.lock().unwrap() = Instant::now().checked_sub(Duration::from_millis(1_600));
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_renewal_sent_early_in_a_long_open_has_run_out_when_it_returns() {
        let (permit, voice) = permitted();
        // About 40 ms into an open of 1.6 s comes the last renewal: the voice
        // service then stops. When the open returns, that renewal is over
        // 1.5 s old, however late the eyes read it.
        std::thread::sleep(Duration::from_millis(40));
        voice.send(br#"{"camera":true}"#).unwrap();
        std::thread::sleep(Duration::from_millis(1_600));
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed);
    }

    #[test]
    fn a_permission_that_still_holds_keeps_the_camera_open() {
        let (permit, voice) = permitted();
        voice.send(br#"{"camera":true}"#).unwrap();
        std::thread::sleep(OPENING);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), Some("port"));
        assert!(!closed);
    }

    #[test]
    fn what_is_not_a_permission_is_kept_for_the_loop_and_changes_nothing() {
        let (permit, voice) = permitted();
        voice.send(br#"{"look_full":7}"#).unwrap();
        voice.send(br#"{"camera":true}"#).unwrap();
        let waited = Instant::now();
        let mut heard = Vec::new();
        while heard.is_empty() {
            assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
            std::thread::sleep(Duration::from_millis(1));
            heard = permit.heard();
        }
        assert_eq!(heard, [br#"{"look_full":7}"#.to_vec()]);
        assert!(permit.holds());
        assert!(permit.heard().is_empty());
        // At most HEARD are kept, the newest.
        for id in 0..HEARD + 3 {
            voice
                .send(format!(r#"{{"look_full":{id}}}"#).as_bytes())
                .unwrap();
        }
        voice.send(br#"{"camera":false}"#).unwrap();
        while permit.holds() {
            assert!(waited.elapsed() < Duration::from_secs(2), "never closed");
            std::thread::sleep(Duration::from_millis(1));
        }
        let heard = permit.heard();
        assert_eq!(heard.len(), HEARD);
        assert_eq!(
            heard[HEARD - 1],
            format!(r#"{{"look_full":{}}}"#, HEARD + 2).into_bytes()
        );
    }

    fn caller(pid: u32, uid: u32, unit: Option<&str>) -> Caller {
        Caller {
            pid,
            uid,
            unit: unit.map(str::to_owned),
        }
    }

    /// Waits a moment for the permit thread to have read what was sent.
    fn read_by(permit: &Permit, refused: u64) {
        let waited = Instant::now();
        while permit.refused() < refused {
            assert!(waited.elapsed() < Duration::from_secs(1), "never read");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    /// The product's check: this test is not lamp-voice.service run as root
    /// (off Linux the kernel names no sender at all), so nothing it sends is
    /// taken. The camera stays closed and nothing is kept for the loop.
    #[test]
    fn a_datagram_from_anyone_but_the_voice_service_is_refused_and_the_camera_stays_closed() {
        let (sender, eyes) = UnixDatagram::pair().unwrap();
        let permit = Permit::listen(eyes).unwrap();
        sender.send(br#"{"camera":true}"#).unwrap();
        read_by(&permit, 1);
        assert!(!permit.holds());
        assert_eq!(permit.held(), None);
        let mut closed = false;
        assert_eq!(permit.opened("port", |_| closed = true), None);
        assert!(closed, "a camera opened meanwhile is shut at once");
        // Neither a renewal nor an ask is taken.
        for refused in [
            &br#"{"camera":true}"#[..],
            br#"{"close_receipt":7}"#,
            br#"{"look_full":7}"#,
            br#"{"camera":false}"#,
        ] {
            sender.send(refused).unwrap();
        }
        read_by(&permit, 5);
        assert!(!permit.holds());
        assert!(permit.heard().is_empty());
        assert_eq!(permit.refused(), 5);
    }

    /// The unit and the user, both, as the kernel names them; nobody it
    /// cannot name.
    #[test]
    fn only_the_voice_service_as_root_may_say_anything() {
        // lamp-voice.service's own cgroup on a product lamp (its
        // Slice=lampos-voice.slice), and a worker's sub-cgroup of it.
        for cgroup in [
            "0::/lampos.slice/lampos-voice.slice/lamp-voice.service\n",
            "0::/system.slice/lamp-voice.service\n",
            "0::/lampos.slice/lampos-voice.slice/lamp-voice.service/worker\n",
        ] {
            let unit = lamp_ipc::caller::unit_of(cgroup);
            assert!(
                sender_may(Some(&caller(812, 0, unit.as_deref()))),
                "{cgroup}"
            );
        }
        let voice = Some(VOICE_UNIT);
        assert!(!sender_may(Some(&caller(812, 990, voice))), "as lampos");
        assert!(!sender_may(Some(&caller(
            812,
            0,
            Some("lamp-skills.service")
        ))));
        assert!(!sender_may(Some(&caller(
            812,
            990,
            Some("lamp-cloud.service")
        ))));
        assert!(!sender_may(Some(&caller(812, 0, None))), "root in no unit");
        // A login user's own unit of that name, and a transient one.
        let users = lamp_ipc::caller::unit_of(
            "0::/user.slice/user-0.slice/user@0.service/app.slice/lamp-voice.service\n",
        );
        assert!(!sender_may(Some(&caller(812, 0, users.as_deref()))));
        assert!(!sender_may(Some(&caller(
            812,
            990,
            Some("run-u42.service")
        ))));
        // pid 0, uid 0: no sender the kernel named.
        assert!(!sender_may(Some(&caller(0, 0, None))));
        assert!(!sender_may(None), "off Linux, or the sender gone");
    }

    #[test]
    fn a_refusal_is_said_by_unit_and_uid_only() {
        assert_eq!(
            refused_line(Some("lamp-skills.service"), Some(990), 1),
            "a permit datagram from lamp-skills.service as uid 990 refused: only lamp-voice.service as root may grant the camera (1 refused so far)"
        );
        assert_eq!(
            refused_line(None, Some(0), 3),
            "a permit datagram from no system service as uid 0 refused: only lamp-voice.service as root may grant the camera (3 refused so far)"
        );
        assert_eq!(
            refused_line(None, None, 4),
            "a permit datagram from a sender the kernel did not name refused: only lamp-voice.service as root may grant the camera (4 refused so far)"
        );
    }

    /// The check is given the sender the kernel names: this process, its
    /// uid and its unit, from the credentials the kernel attached.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_check_is_given_the_sender_the_kernel_names() {
        let (sender, eyes) = UnixDatagram::pair().unwrap();
        let named: Arc<Mutex<Vec<Option<Caller>>>> = Arc::default();
        let seen = Arc::clone(&named);
        let permit = Permit::listen_allowing(
            eyes,
            Box::new(move |caller| {
                seen.lock().unwrap().push(caller.cloned());
                true
            }),
        )
        .unwrap();
        sender.send(br#"{"camera":true}"#).unwrap();
        let waited = Instant::now();
        while !permit.holds() {
            assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
            std::thread::sleep(Duration::from_millis(1));
        }
        let named = named.lock().unwrap().clone();
        let mine = std::fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|text| lamp_ipc::caller::unit_of(&text));
        assert_eq!(
            named,
            [Some(caller(
                std::process::id(),
                rustix::process::getuid().as_raw(),
                mine.as_deref()
            ))]
        );
    }

    /// With the unit resolved for the sender's pid by a resolver of the
    /// test's own (on a lamp, its cgroup), the voice's grants are taken as
    /// they always were; the same sender named as another unit, or as the
    /// voice's unit run as lampos, is refused and the camera stays closed.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_voice_service_s_grants_are_taken_and_another_unit_s_refused() {
        let me = std::process::id();
        // The test's resolver: this process is the unit it names, as `uid`.
        let resolved = |unit: &'static str, uid: u32| -> May {
            Box::new(move |caller: Option<&Caller>| {
                sender_may(
                    caller
                        .filter(|caller| caller.pid == me)
                        .map(|caller| Caller {
                            pid: caller.pid,
                            uid,
                            unit: lamp_ipc::caller::unit_of(&format!(
                                "0::/lampos.slice/lampos-voice.slice/{unit}\n"
                            )),
                        })
                        .as_ref(),
                )
            })
        };
        let (voice, eyes) = UnixDatagram::pair().unwrap();
        let permit = Permit::listen_allowing(eyes, resolved(VOICE_UNIT, 0)).unwrap();
        voice.send(br#"{"camera":true}"#).unwrap();
        voice.send(br#"{"close_receipt":7}"#).unwrap();
        let waited = Instant::now();
        let mut heard = Vec::new();
        while !permit.holds() || heard.is_empty() {
            assert!(waited.elapsed() < Duration::from_secs(1), "never heard");
            std::thread::sleep(Duration::from_millis(1));
            heard.extend(permit.heard());
        }
        assert_eq!(heard, [br#"{"close_receipt":7}"#.to_vec()]);
        voice.send(br#"{"camera":false}"#).unwrap();
        while permit.holds() {
            assert!(waited.elapsed() < Duration::from_secs(2), "never closed");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(permit.refused(), 0);
        for (unit, uid) in [("lamp-skills.service", 0), (VOICE_UNIT, 990)] {
            let (other, eyes) = UnixDatagram::pair().unwrap();
            let permit = Permit::listen_allowing(eyes, resolved(unit, uid)).unwrap();
            other.send(br#"{"camera":true}"#).unwrap();
            read_by(&permit, 1);
            assert!(!permit.holds(), "{unit} as {uid}");
            assert!(permit.heard().is_empty());
        }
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
            Some(lamp_msgs::CameraClosed {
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
            Some(lamp_msgs::CameraClosed {
                close: 9,
                released: false
            })
        );
    }

    #[test]
    fn a_receipt_is_asked_in_one_exact_object_and_is_not_a_permission() {
        assert_eq!(receipt_asked(br#"{"close_receipt":7}"#), Some(7));
        assert_eq!(of(br#"{"close_receipt":7}"#), None);
        let largest = format!(r#"{{"close_receipt":{}}}"#, u64::MAX);
        assert!(largest.len() < 64, "fits the permit thread's read");
        assert_eq!(receipt_asked(largest.as_bytes()), Some(u64::MAX));
        for ignored in [
            &br#"{"close_receipt":-1}"#[..],
            br#"{"close_receipt":7,"camera":false}"#,
            br#"{"camera":false}"#,
            b"",
        ] {
            assert_eq!(receipt_asked(ignored), None);
        }
    }

    #[test]
    fn a_permission_is_one_exact_object_and_anything_else_says_nothing() {
        assert_eq!(of(br#"{"camera":true}"#), Some(true));
        assert_eq!(of(br#"{"camera":false}"#), Some(false));
        for ignored in [
            &br#"{"camera":1}"#[..],
            br#"{"camera":true,"save":true}"#,
            br#"{"mood":"listening","level":3}"#,
            b"true",
            b"",
        ] {
            assert_eq!(of(ignored), None);
        }
    }
}
