//! The camera's helper (#2892, Sixth's find on lamp-52e6, 22 Oct 11:11): a
//! voice restart that dropped the camera's permit left the USB camera
//! refusing every open (`DeadlineExceeded` at StreamOn or Controls) until
//! its USB device was re-authorized by hand. The eyes' own reset
//! ([`crate::reopen`], `pai_camera::linux::reset_usb`) needs the device's
//! node under `/dev/bus/usb`, root's (0664), and the eyes run as `pai`,
//! so it is refused there.
//!
//! So a narrow root helper does the one thing: `pai-eyes camera-helper
//! --usb VENDOR:PRODUCT[@TOPOLOGY]`, run by its own unit
//! (`pai-eyes-camera-helper.service`), with the id that unit names. It answers the
//! bus's private call `camera/reauthorize` (`pai_msgs::CameraReauthorize`,
//! #10152: the helper's socket, `camera.sock`, is gone), taking an ask only
//! from pai-eyes' unit as the kernel names the caller ([`bind`]). For each
//! ask it checks that the device at that port is that camera, or,
//! with no port named (#4074: the camera is on `3-1.3.4` on lamp-a63e and
//! lamp-dbda, `3-1.1.4` on lamp-4ace and lamp-52e6), finds the one USB
//! device with those ids on any port and refuses none or two
//! ([`reauthorize_any`]), then
//! writes its `authorized` 0 then 1, as an unplug and a plug would, at most
//! once in [`EVERY_S`], and answers ([`serve_one`]). Whoever asks says
//! nothing it reads: it can't be pointed at another device.
//!
//! The eyes ask it ([`ask`], `--camera-helper on`) from a thread of their own
//! after [`ASK_AFTER`] opens in a row that did not open, then at most once
//! in [`EVERY_S`] while it stays so, take its answer only from the helper's
//! unit, run as root, and say each answer once.

use pai_bus::{
    Bus,
    service::{Client, Server, Writer},
};
use pai_msgs::{CameraReauthorize, CameraReauthorized};
use std::{io, path::Path, time::Duration};

/// The helper re-authorizes the camera at most once in this many seconds,
/// and the eyes ask it no more often.
pub const EVERY_S: u64 = 60;
/// The eyes ask after this many opens in a row that did not open: about
/// 10 s at [`crate::reopen::RETRY`], so the camera is back within #2892's
/// 30 s.
pub const ASK_AFTER: u32 = 3;
/// The eyes wait at most this long for the helper's answer, on their
/// thread for it, never the loop's: none in time is a failed ask, said.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// The helper's name on the bus, as the publisher of its replies.
pub const HELPER_SOURCE: &str = "eyes_camera";
/// The eyes' name on the bus, as the publisher of their asks.
pub const EYES_SOURCE: &str = "eyes";
/// Between `authorized` 0 and 1: the kernel lets the device's interfaces go.
const UNPLUGGED_FOR: Duration = Duration::from_millis(500);

/// What the helper did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Re-authorized, as an unplug and a plug.
    Reauthorized,
    /// Done less than [`EVERY_S`] ago: this many seconds.
    TooSoon(u64),
    /// No device at that port.
    NoDevice,
    /// The device at that port isn't the camera named.
    NotTheCamera,
    /// No port named, and more than one device has the ids: none is touched.
    Several,
}

impl Outcome {
    /// The helper's answer, as the bus carries it.
    pub fn answer(&self) -> CameraReauthorized {
        let no = |why: &str, ago_s| CameraReauthorized {
            reauthorized: false,
            why: Some(why.to_owned()),
            ago_s,
        };
        match self {
            Outcome::Reauthorized => CameraReauthorized {
                reauthorized: true,
                why: None,
                ago_s: None,
            },
            Outcome::TooSoon(ago) => no("too_soon", Some(*ago)),
            Outcome::NoDevice => no("no_device", None),
            Outcome::NotTheCamera => no("not_the_camera", None),
            Outcome::Several => no("several", None),
        }
    }

    /// The helper's one-line answer, as the journal says it.
    pub fn line(&self) -> String {
        said(&self.answer())
    }
}

/// An answer as one line: the same keys in the same order as the helper's
/// socket answered before the bus (#10152), so the journal reads as it did.
pub fn said(answer: &CameraReauthorized) -> String {
    serde_json::to_string(answer).unwrap_or_else(|_| r#"{"reauthorized":false}"#.to_owned())
}

/// The answer to an ask the helper could not carry out (an error writing
/// sysfs or its time), as the socket's helper said it.
pub fn failed() -> CameraReauthorized {
    CameraReauthorized {
        reauthorized: false,
        why: Some("error".to_owned()),
        ago_s: None,
    }
}

/// Whether `topology` is a USB port's name and nothing else: digits, `-`
/// and `.`, as `--usb` takes it, so no path is made of it.
pub fn plain_port(topology: &str) -> bool {
    !topology.is_empty()
        && topology.len() <= 64
        && topology
            .bytes()
            .all(|byte| byte.is_ascii_digit() || b"-.".contains(&byte))
        && !topology.contains("..")
}

/// Re-authorizes the USB device at `topology` under `devices`
/// (`/sys/bus/usb/devices`) if it is `vendor:product`, at most once in
/// [`EVERY_S`] by the time kept in `stamp` (`now_s`, seconds since the
/// epoch). The stamp is written before the device is touched, so a helper
/// that dies half way still waits its minute.
pub fn reauthorize_at(
    devices: &Path,
    topology: &str,
    vendor: u16,
    product: u16,
    stamp: &Path,
    now_s: u64,
) -> io::Result<Outcome> {
    if !plain_port(topology) {
        return Err(io::Error::other("not a USB port's name"));
    }
    if let Some(last) = std::fs::read_to_string(stamp)
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        && now_s.saturating_sub(last) < EVERY_S
        && last <= now_s
    {
        return Ok(Outcome::TooSoon(now_s - last));
    }
    let device = devices.join(topology);
    let id = |name: &str| {
        std::fs::read_to_string(device.join(name))
            .ok()
            .and_then(|text| u16::from_str_radix(text.trim(), 16).ok())
    };
    let (Some(found_vendor), Some(found_product)) = (id("idVendor"), id("idProduct")) else {
        return Ok(Outcome::NoDevice);
    };
    if (found_vendor, found_product) != (vendor, product) {
        return Ok(Outcome::NotTheCamera);
    }
    std::fs::write(stamp, now_s.to_string())?;
    let authorized = device.join("authorized");
    std::fs::write(&authorized, "0")?;
    std::thread::sleep(UNPLUGGED_FOR);
    // Plugged back in once more if the first write fails, so a camera is
    // never left unplugged until the next ask (the first builder's P3 on
    // #2921); the first error is the one said.
    if let Err(first) = std::fs::write(&authorized, "1") {
        std::thread::sleep(UNPLUGGED_FOR);
        std::fs::write(&authorized, "1").map_err(|_| first)?;
    }
    Ok(Outcome::Reauthorized)
}

/// Re-authorizes the one USB device under `devices` with `vendor:product`,
/// on whichever port it is (#4074), as [`reauthorize_at`] does at a named
/// one. Only USB devices' own entries are looked at (a port's name, as
/// [`plain_port`] takes it: not a root hub's `usbN`, not an interface's
/// `3-1.1.4:1.0`); none is [`Outcome::NoDevice`], two or more
/// [`Outcome::Several`], each touching nothing. The same rule as the eyes'
/// own open by ids (`pai_camera::linux::find`).
pub fn reauthorize_any(
    devices: &Path,
    vendor: u16,
    product: u16,
    stamp: &Path,
    now_s: u64,
) -> io::Result<Outcome> {
    let id = |device: &Path, name: &str| {
        std::fs::read_to_string(device.join(name))
            .ok()
            .and_then(|text| u16::from_str_radix(text.trim(), 16).ok())
    };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(devices)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if plain_port(&name)
            && id(&entry.path(), "idVendor") == Some(vendor)
            && id(&entry.path(), "idProduct") == Some(product)
        {
            found.push(name);
        }
    }
    match found.as_slice() {
        [] => Ok(Outcome::NoDevice),
        [port] => reauthorize_at(devices, port, vendor, product, stamp, now_s),
        _ => Ok(Outcome::Several),
    }
}

/// The helper's call on `bus`, a private one, taking asks only from
/// `callers`: pai-eyes' unit as `pai` in the product
/// ([`CameraReauthorize::CALLERS`]); anyone else is answered `not allowed`
/// by the bus, as the kernel names the caller, and nothing is done.
pub fn bind(bus: &Bus, callers: &[Writer]) -> io::Result<Server> {
    Server::bind_private(
        bus,
        CameraReauthorize::NAME,
        CameraReauthorize::STEM,
        HELPER_SOURCE,
        callers,
    )
}

/// The helper's side of one ask, if one comes within `wait`: `act` does the
/// one thing (re-authorizes, or says why not) and its answer goes back to
/// the eyes. The ask's body is never read. A refused, expired or malformed
/// ask is the bus's, answered there or dropped, and does nothing here.
/// Whether an ask was answered.
pub fn serve_one(
    server: &mut Server,
    wait: Duration,
    act: &mut dyn FnMut() -> CameraReauthorized,
) -> io::Result<bool> {
    let Some(call) = server.recv(wait)? else {
        return Ok(false);
    };
    let answer = act();
    let body = serde_json::to_value(&answer).map_err(io::Error::other)?;
    server.reply(call, Ok(body))?;
    Ok(true)
}

/// Serves `server` until the process ends, each ask as [`serve_one`]. A
/// failed receive is said once (`say`) and tried again, never the end.
pub fn serve(
    server: &mut Server,
    act: &mut dyn FnMut() -> CameraReauthorized,
    say: &mut dyn FnMut(&str),
) -> ! {
    let mut said = false;
    loop {
        match serve_one(server, Duration::from_secs(60), act) {
            Ok(_) => said = false,
            Err(error) => {
                if !said {
                    say(&format!(
                        "an ask could not be received: {error}; trying again"
                    ));
                    said = true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// The eyes' ask on `bus`: one private call to `camera/reauthorize`, with
/// nothing in it, the answer taken only from the helper's unit as root
/// ([`CameraReauthorize::SERVER`]) and only from a service socket root owns,
/// within [`ANSWER_WITHIN`]. The answer's line, or why there is none: no
/// helper on the bus is `NotConnected` at once, none in time `TimedOut`.
pub fn ask(bus: &Bus) -> io::Result<String> {
    let mut client = Client::new_private_from(
        bus,
        CameraReauthorize::NAME,
        CameraReauthorize::STEM,
        EYES_SOURCE,
        CameraReauthorize::SERVER,
    )?;
    ask_with(&mut client, ANSWER_WITHIN)
}

/// [`ask`] on a caller already made, within `limit`. Each ask has its own
/// id, so the helper never takes it for a retry of the last one and answers
/// it afresh.
pub fn ask_with(client: &mut Client, limit: Duration) -> io::Result<String> {
    let id = format!("reauthorize_{}", pai_bus::monotonic_us());
    let body = client.call(&id, &serde_json::json!({}), limit)?;
    let answer: CameraReauthorized = serde_json::from_value(body)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(said(&answer))
}

/// When the eyes ask: after the [`ASK_AFTER`]th open in a row that did not
/// open, then at most once in [`EVERY_S`] (by `last_s`, seconds since any
/// fixed start, of the last ask) while they go on failing.
pub fn ask_now(failed: u32, last_s: Option<u64>, now_s: u64) -> bool {
    failed >= ASK_AFTER && last_s.is_none_or(|last| now_s.saturating_sub(last) >= EVERY_S)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyes-helper-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A port in a fake `/sys/bus/usb/devices` with the camera's ids.
    fn camera_at(devices: &Path, port: &str, vendor: &str, product: &str) {
        let device = devices.join(port);
        std::fs::create_dir_all(&device).unwrap();
        std::fs::write(device.join("idVendor"), format!("{vendor}\n")).unwrap();
        std::fs::write(device.join("idProduct"), format!("{product}\n")).unwrap();
        std::fs::write(device.join("authorized"), "1\n").unwrap();
    }

    /// #2892: the helper re-authorizes only the camera named, at its port,
    /// at most once a minute, and nothing else.
    #[test]
    fn the_helper_reauthorizes_only_the_named_camera_once_a_minute() {
        let dir = folder("once");
        let devices = dir.join("devices");
        camera_at(&devices, "3-1.1.4", "01da", "5875");
        camera_at(&devices, "3-1.2", "046d", "0825");
        let stamp = dir.join("last");
        let at = |port: &str, now| reauthorize_at(&devices, port, 0x01da, 0x5875, &stamp, now);
        // Another device at the port named: left alone.
        assert_eq!(at("3-1.2", 1_000).unwrap(), Outcome::NotTheCamera);
        assert!(!stamp.exists());
        // Nothing at the port.
        assert_eq!(at("3-1.3", 1_000).unwrap(), Outcome::NoDevice);
        // The camera: 0 then 1, the time kept.
        assert_eq!(at("3-1.1.4", 1_000).unwrap(), Outcome::Reauthorized);
        let authorized = std::fs::read_to_string(devices.join("3-1.1.4/authorized")).unwrap();
        assert_eq!(authorized, "1");
        assert_eq!(std::fs::read_to_string(&stamp).unwrap(), "1000");
        // Not again within the minute, said with how long ago.
        std::fs::write(devices.join("3-1.1.4/authorized"), "untouched").unwrap();
        assert_eq!(at("3-1.1.4", 1_059).unwrap(), Outcome::TooSoon(59));
        assert_eq!(
            std::fs::read_to_string(devices.join("3-1.1.4/authorized")).unwrap(),
            "untouched"
        );
        assert_eq!(at("3-1.1.4", 1_060).unwrap(), Outcome::Reauthorized);
        // A clock set back is no reason to wait.
        assert_eq!(at("3-1.1.4", 10).unwrap(), Outcome::Reauthorized);
        // No path made of the port.
        for port in ["", "../3-1.1.4", "3-1.1.4/..", "3-1/../../x", "a-1"] {
            assert!(at(port, 5_000).is_err(), "{port:?}");
        }
        assert_eq!(
            Outcome::TooSoon(12).line(),
            r#"{"reauthorized":false,"why":"too_soon","ago_s":12}"#
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #3504: a helper started for one port never touches the camera at
    /// another, with the same ids or not: the port is its unit's, and
    /// nothing at that port is no device, not a camera found elsewhere.
    #[test]
    fn the_helper_acts_only_at_the_port_it_was_started_with() {
        let dir = folder("port");
        let devices = dir.join("devices");
        camera_at(&devices, "3-1.3.4", "01da", "5875");
        camera_at(&devices, "3-1.2", "046d", "0825");
        let stamp = dir.join("last");
        let at = |now| reauthorize_at(&devices, "3-1.1.4", 0x01da, 0x5875, &stamp, now);
        assert_eq!(at(1_000).unwrap(), Outcome::NoDevice);
        assert!(!stamp.exists());
        for other in ["3-1.3.4", "3-1.2"] {
            assert_eq!(
                std::fs::read_to_string(devices.join(other).join("authorized")).unwrap(),
                "1\n",
                "{other}"
            );
        }
        // Once the camera is at its own port, that one only.
        camera_at(&devices, "3-1.1.4", "01da", "5875");
        assert_eq!(at(1_000).unwrap(), Outcome::Reauthorized);
        assert_eq!(
            std::fs::read_to_string(devices.join("3-1.3.4/authorized")).unwrap(),
            "1\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #4074: with no port named, the one camera with the ids is
    /// re-authorized on whichever port it is; none, two, or only another
    /// device's ids touch nothing; a root hub and an interface are never
    /// taken for it; the minute still holds.
    #[test]
    fn with_no_port_named_the_one_camera_is_found_on_any_port() {
        let dir = folder("any");
        let devices = dir.join("devices");
        std::fs::create_dir_all(&devices).unwrap();
        let stamp = dir.join("last");
        let any = |now| reauthorize_any(&devices, 0x01da, 0x5875, &stamp, now);
        let authorized =
            |port: &str| std::fs::read_to_string(devices.join(port).join("authorized")).unwrap();
        // None.
        assert_eq!(any(1_000).unwrap(), Outcome::NoDevice);
        // Only another device's ids; a root hub and an interface with the
        // camera's ids are not devices on a port.
        camera_at(&devices, "3-1.2", "046d", "0825");
        camera_at(&devices, "usb3", "01da", "5875");
        camera_at(&devices, "3-1.3.4:1.0", "01da", "5875");
        assert_eq!(any(1_000).unwrap(), Outcome::NoDevice);
        assert!(!stamp.exists());
        // One, on lamp-a63e's and lamp-dbda's port: that one, and only it.
        camera_at(&devices, "3-1.3.4", "01da", "5875");
        assert_eq!(any(1_000).unwrap(), Outcome::Reauthorized);
        assert_eq!(authorized("3-1.3.4"), "1");
        assert_eq!(std::fs::read_to_string(&stamp).unwrap(), "1000");
        for other in ["3-1.2", "usb3", "3-1.3.4:1.0"] {
            assert_eq!(authorized(other), "1\n", "{other}");
        }
        assert_eq!(any(1_030).unwrap(), Outcome::TooSoon(30));
        // Two with the ids: neither is touched.
        camera_at(&devices, "3-1.1.4", "01da", "5875");
        std::fs::write(devices.join("3-1.3.4/authorized"), "untouched").unwrap();
        assert_eq!(any(2_000).unwrap(), Outcome::Several);
        assert_eq!(authorized("3-1.3.4"), "untouched");
        assert_eq!(authorized("3-1.1.4"), "1\n");
        assert_eq!(std::fs::read_to_string(&stamp).unwrap(), "1000");
        assert_eq!(
            Outcome::Several.line(),
            r#"{"reauthorized":false,"why":"several"}"#
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The eyes ask after the third open that did not open, about 10 s, then
    /// at most once a minute while it stays so.
    #[test]
    fn the_eyes_ask_after_three_failed_opens_then_once_a_minute() {
        assert!(!ask_now(1, None, 0));
        assert!(!ask_now(2, None, 0));
        assert!(ask_now(3, None, 0));
        assert!(!ask_now(4, Some(100), 159));
        assert!(ask_now(9, Some(100), 160));
        // About 10 s at the retry's 5 s: within #2892's 30 s.
        assert!(
            u64::from(ASK_AFTER - 1) * crate::reopen::RETRY.as_secs() <= 10,
            "asked within 10 s of the first failure"
        );
    }

    /// In tests both ends are root's units, as the kernel would name them on
    /// a lamp (`pai` has no uid on a Mac): the eyes' and the helper's.
    const EYES: &[Writer] = &[Writer::new("pai-eyes.service", "root")];
    const HELPER: &[Writer] = &[Writer::new("pai-eyes-camera-helper.service", "root")];

    fn caller(unit: &str, uid: u32) -> pai_bus::caller::Caller {
        pai_bus::caller::Caller {
            pid: 1,
            uid,
            unit: Some(unit.into()),
        }
    }

    /// A bus of the test's own under /tmp (its sockets' paths stay short),
    /// removed after.
    struct Root(std::path::PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let root = Path::new("/tmp").join(format!("lch{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            Self(root)
        }

        fn bus(&self) -> Bus {
            Bus::new(&self.0).unwrap().rescan_every(Duration::ZERO)
        }

        /// The helper's call, every ask named as `asker`'s in the kernel's
        /// place, taking asks from the eyes alone.
        fn helper(&self, asker: pai_bus::caller::Caller) -> Server {
            Server::bind_private_for_test(
                &self.bus(),
                CameraReauthorize::NAME,
                CameraReauthorize::STEM,
                HELPER_SOURCE,
                EYES,
                asker,
            )
            .unwrap()
        }

        /// The eyes' caller, each answer named as the helper's in the
        /// kernel's place.
        fn eyes(&self) -> Client {
            Client::new_private_from_naming(
                &self.bus(),
                CameraReauthorize::NAME,
                CameraReauthorize::STEM,
                EYES_SOURCE,
                HELPER,
                Box::new(|_| Some(caller("pai-eyes-camera-helper.service", 0))),
            )
            .unwrap()
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// #10152: the eyes ask on the bus's `camera/reauthorize`, with nothing
    /// in the ask, and say the helper's answer as the socket's line was;
    /// each ask is answered afresh, never as a retry of the one before.
    #[test]
    fn the_eyes_ask_on_the_bus_and_say_the_helpers_line() {
        let root = Root::new("ask");
        let mut helper = root.helper(caller("pai-eyes.service", 0));
        let served = std::thread::spawn(move || {
            let mut answers = vec![Outcome::Reauthorized, Outcome::TooSoon(12)].into_iter();
            let mut acted = 0;
            while acted < 2 {
                let mut act = || {
                    acted += 1;
                    answers.next().unwrap().answer()
                };
                serve_one(&mut helper, Duration::from_secs(5), &mut act).unwrap();
            }
            acted
        });
        let mut eyes = root.eyes();
        assert_eq!(
            ask_with(&mut eyes, ANSWER_WITHIN).unwrap(),
            r#"{"reauthorized":true}"#
        );
        assert_eq!(
            ask_with(&mut eyes, ANSWER_WITHIN).unwrap(),
            r#"{"reauthorized":false,"why":"too_soon","ago_s":12}"#
        );
        assert_eq!(served.join().unwrap(), 2, "each ask acted on once");
        assert_eq!(said(&failed()), r#"{"reauthorized":false,"why":"error"}"#);
    }

    /// #10152's caller rule: only pai-eyes' unit, as its own user, may ask.
    /// Any other unit, or the eyes' unit as another user, is refused by the
    /// bus (`not allowed`, PermissionDenied at the asker) and the camera is
    /// never touched.
    #[test]
    fn only_the_eyes_may_ask_and_anyone_else_is_refused_with_nothing_done() {
        for (n, asker) in [
            caller("pai-skills.service", 0),
            caller("pai-control.service", 0),
            caller("pai-eyes.service", 12_345),
        ]
        .into_iter()
        .enumerate()
        {
            let root = Root::new(&format!("refused{n}"));
            let mut helper = root.helper(asker.clone());
            let served = std::thread::spawn(move || {
                let mut acted = 0;
                let mut act = || {
                    acted += 1;
                    Outcome::Reauthorized.answer()
                };
                let answered = serve_one(&mut helper, Duration::from_secs(5), &mut act).unwrap();
                (answered, acted)
            });
            let mut eyes = root.eyes();
            let error = ask_with(&mut eyes, ANSWER_WITHIN).unwrap_err();
            assert_eq!(
                error.kind(),
                io::ErrorKind::PermissionDenied,
                "{asker:?}: {error}"
            );
            assert_eq!(served.join().unwrap(), (false, 0), "{asker:?}");
        }
    }

    /// Fail-closed: with no helper on the bus the ask fails at once
    /// (`NotConnected`), and with one that does not answer in time it fails
    /// at its deadline (`TimedOut`); either is said by the eyes, which go on.
    #[test]
    fn an_ask_with_no_helper_or_no_answer_in_time_fails_and_the_eyes_go_on() {
        let root = Root::new("none");
        let mut eyes = root.eyes();
        let started = std::time::Instant::now();
        let error = ask_with(&mut eyes, ANSWER_WITHIN).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotConnected, "{error}");
        assert!(started.elapsed() < Duration::from_secs(1));
        // A helper there that never answers: the ask ends at its deadline.
        let _helper = root.helper(caller("pai-eyes.service", 0));
        let limit = Duration::from_millis(300);
        let started = std::time::Instant::now();
        let error = ask_with(&mut eyes, limit).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        let took = started.elapsed();
        assert!(
            took >= limit && took < limit + Duration::from_secs(1),
            "{took:?}"
        );
    }
}
