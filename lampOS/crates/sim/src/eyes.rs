//! The eyes' side of a full look, for the virtual lamp: the voice asks `{"look_full":ID}` on the eyes' socket
//! (`LAMP_EYES_PERMIT_SOCKET`, crates/voice/src/body_link.rs) and takes the still the eyes keep in
//! `LAMP_EYES_FULL_LOOK_FILE` (the product's `lamp-eyes --full-look-file`) once it carries that ask's id.
//! Here the still is the lamp's own picture (`DIR/sight.jpg`, the MuJoCo head camera or the host's), tagged with the id as
//! `lamp_eyes::full_look::tagged` does. Only a picture the eyes have just made is answered: no fresh `sight.jpg` (the camera
//! is shut, no camera grant) means no still, and the voice says the eye was shut. The permit messages on the same socket (`{"camera":true}`
//! every 0.5 s while the microphone is permitted) are what opens the head camera, as the real eyes open while the voice permits ([`permitted`]).
//! The still lives only while the camera is open ([`open`]: the voice's permit, a client's mark or the always switch, as the ring tells it with
//! [`note_host`]): a no, a lapsed permit and the end of the lamp (drop of [`Eyes`]) remove `look.jpg` and its part file, as the real eyes' `forget_all` does.

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The eyes' socket in the lamp's folder.
pub const SOCKET: &str = "eyes.sock";
/// The still's file in the lamp's folder.
pub const STILL: &str = "look.jpg";
/// A picture older than this is not what the lamp sees now (the voice's own bound for a working frame is one second).
const FRESH: Duration = Duration::from_secs(2);
/// How long `look.jpg` stays: the real lamp-eyes removes its still after 15 s, and on a host this one is a copy of a real camera's picture.
const STILL_KEPT: Duration = Duration::from_secs(15);

/// Which cameras are open: `(the simulated head, the host's webcam)`. The always switch or a client's mark opens both; the voice's permit (the eyes' socket) opens
/// only the simulated head, and only when `--camera` is on: the host's own webcam is never opened for the voice's listening. So does a developer kit's
/// subscription to `camera/jpeg` (`kit`, [`kit_wants`]).
pub fn camera_open(
    always: bool,
    on_mark: bool,
    marked: bool,
    permitted: bool,
    kit: bool,
) -> (bool, bool) {
    let host = always || (on_mark && marked);
    (host || (on_mark && (permitted || kit)), host)
}

/// The container names the file the developer kit's bridge writes while a client is subscribed to `camera/jpeg` (`LAMP_BRIDGE_CAMERA_WANTED`).
pub const KIT_WANTED_ENVIRONMENT: &str = "LAMP_SIM_CAMERA_WANTED";
/// A write older than this is a subscription that ended (the bridge writes every 200 ms).
const KIT_WANTED_FOR: Duration = Duration::from_millis(1_500);

/// Whether the kit's file was written a moment ago.
pub fn kit_wants(file: Option<&Path>, now: SystemTime) -> bool {
    file.and_then(|file| {
        std::fs::metadata(file)
            .and_then(|meta| meta.modified())
            .ok()
    })
    .is_some_and(|at| now.duration_since(at).unwrap_or_default() < KIT_WANTED_FOR)
}

/// Removes `look.jpg` when it is older than [`STILL_KEPT`] at `now`.
pub fn sweep(dir: &Path, now: SystemTime) {
    let still = dir.join(STILL);
    let old = std::fs::metadata(&still)
        .and_then(|meta| meta.modified())
        .is_ok_and(|made| now.duration_since(made).unwrap_or_default() > STILL_KEPT);
    if old {
        let _ = std::fs::remove_file(&still);
    }
}

/// The still with the id of the ask it was taken for, as a JPEG comment right after the start of the image (`lamp-look ID`).
pub fn tagged(jpeg: &[u8], id: u64) -> Vec<u8> {
    let text = format!("lamp-look {id}");
    let length = (text.len() + 2) as u16;
    let mut out = Vec::with_capacity(jpeg.len() + text.len() + 4);
    out.extend_from_slice(&jpeg[..2.min(jpeg.len())]);
    out.extend_from_slice(&[0xff, 0xfe]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(jpeg.get(2..).unwrap_or_default());
    out
}

/// When the voice last said the camera may be open (`{"camera":true}`, repeated every 0.5 s while the microphone is permitted), in unix
/// milliseconds; 0 after a `{"camera":false}`. One lamp to a process.
static PERMITTED_AT_MS: AtomicU64 = AtomicU64::new(0);
/// The real eyes close when the permission has not come for a second and a half.
const PERMIT_FOR_MS: u64 = 1_500;
/// When the ring last saw the host camera wanted (a client's mark with `--camera`, or `--camera=always`), in unix milliseconds; 0 when not.
static HOST_AT_MS: AtomicU64 = AtomicU64::new(0);

/// The ring says, every tick, whether the host camera is wanted (the second of [`camera_open`]'s answers): a mark or the always switch keep the still answerable
/// as the voice's permit does.
pub fn note_host(wanted: bool) {
    HOST_AT_MS.store(
        if wanted {
            unix_ms(SystemTime::now()).max(1)
        } else {
            0
        },
        Ordering::Relaxed,
    );
}

/// Whether any permission to see is in force at `now`: the voice's permit or the host camera's mark/always. A still is made and kept only then.
pub fn open(now: SystemTime) -> bool {
    let host = HOST_AT_MS.load(Ordering::Relaxed);
    permitted(now) || (host != 0 && unix_ms(now).saturating_sub(host) < PERMIT_FOR_MS)
}

/// Removes the still and its part file: what the eyes keep goes when the permission goes.
pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(STILL));
    let _ = std::fs::remove_file(dir.join("look.part"));
}

fn unix_ms(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// A `{"camera":true|false}` datagram: what the voice says to the eyes. Anything else is not one.
pub fn permit(message: &[u8]) -> Option<bool> {
    serde_json::from_slice::<serde_json::Value>(message)
        .ok()?
        .get("camera")?
        .as_bool()
}

/// Whether the voice lets the camera be open now, as the real eyes take it: a yes within the last 1.5 s.
pub fn permitted(now: SystemTime) -> bool {
    let at = PERMITTED_AT_MS.load(Ordering::Relaxed);
    at != 0 && unix_ms(now).saturating_sub(at) < PERMIT_FOR_MS
}

/// The id of a `{"look_full":ID[,"side":N]}` datagram; any other message is not an ask.
pub fn ask(message: &[u8]) -> Option<u64> {
    serde_json::from_slice::<serde_json::Value>(message)
        .ok()?
        .get("look_full")?
        .as_u64()
}

/// Answer one ask: the fresh `sight.jpg`, tagged, into `look.jpg` (written whole, then renamed, mode 0600).
pub fn answer(dir: &Path, id: u64, now: SystemTime) -> io::Result<bool> {
    if !open(now) {
        // No permission now (a no, a lapsed permit): the last picture the camera left is not to be copied.
        forget(dir);
        return Ok(false);
    }
    let sight = dir.join("sight.jpg");
    let made = std::fs::metadata(&sight)?.modified()?;
    if now.duration_since(made).unwrap_or_default() > FRESH {
        return Ok(false);
    }
    let picture = std::fs::read(&sight)?;
    if !picture.starts_with(&[0xff, 0xd8]) {
        return Ok(false);
    }
    let still = dir.join(STILL);
    let part = dir.join("look.part");
    let _ = std::fs::remove_file(&part);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&part)?;
    file.write_all(&tagged(&picture, id))?;
    drop(file);
    std::fs::rename(&part, &still)?;
    Ok(true)
}

/// The eyes' thread and socket: while it lives the lamp answers asks; dropping it (the lamp's end) stops the thread and removes the still, its part and the socket.
pub struct Eyes {
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Eyes {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        forget(&self.dir);
        let _ = std::fs::remove_file(self.dir.join(SOCKET));
    }
}

/// Bind the eyes' socket in `dir` and answer asks on a thread for as long as the returned [`Eyes`] lives.
pub fn start(dir: &Path) -> io::Result<Eyes> {
    let path = dir.join(SOCKET);
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path)?;
    let dir = dir.to_owned();
    // A still of an earlier run is not this lamp's: gone at the start, and each one after 15 s or when the permission is gone (woken five times a second to look).
    forget(&dir);
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    let stop = Arc::new(AtomicBool::new(false));
    let (thread_dir, thread_stop) = (dir.clone(), Arc::clone(&stop));
    let thread = std::thread::Builder::new()
        .name("eyes-full-look".to_owned())
        .spawn(move || {
            let (dir, stop) = (thread_dir, thread_stop);
            let mut got = [0u8; 256];
            while !stop.load(Ordering::Relaxed) {
                let now = SystemTime::now();
                sweep(&dir, now);
                if !open(now) {
                    forget(&dir);
                }
                let length = match socket.recv(&mut got) {
                    Ok(length) => length,
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => break,
                };
                if let Some(yes) = permit(&got[..length]) {
                    PERMITTED_AT_MS.store(
                        if yes { unix_ms(SystemTime::now()) } else { 0 },
                        Ordering::Relaxed,
                    );
                }
                if let Some(id) = ask(&got[..length])
                    && !stop.load(Ordering::Relaxed)
                {
                    let _ = answer(&dir, id, SystemTime::now());
                }
                if !open(SystemTime::now()) {
                    forget(&dir);
                }
            }
        })?;
    Ok(Eyes {
        dir,
        stop,
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `PERMITTED_AT_MS` is the process's one: the tests that set it take turns.
    static PERMIT: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lamp-sim-eyes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_ask_is_read_from_its_json_and_nothing_else_is_one() {
        assert_eq!(ask(br#"{"look_full":42}"#), Some(42));
        assert_eq!(ask(br#"{"look_full":7,"side":3264}"#), Some(7));
        assert_eq!(ask(br#"{"permit":true}"#), None);
        assert_eq!(ask(b"not json"), None);
    }

    #[test]
    fn the_camera_is_open_for_a_second_and_a_half_after_a_yes_and_shut_by_a_no() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(permit(br#"{"camera":true}"#), Some(true));
        assert_eq!(permit(br#"{"camera":false}"#), Some(false));
        assert_eq!(permit(br#"{"look_full":3}"#), None);
        PERMITTED_AT_MS.store(unix_ms(SystemTime::now()), Ordering::Relaxed);
        assert!(permitted(SystemTime::now()));
        assert!(
            !permitted(SystemTime::now() + Duration::from_secs(2)),
            "no yes for 1.5 s: the eyes close"
        );
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        assert!(!permitted(SystemTime::now()), "a no shuts it at once");
    }

    #[test]
    fn the_still_carries_the_ask_s_id_after_the_start_of_the_image() {
        let jpeg = [0xff, 0xd8, 0xff, 0xdb, 0, 2, 0xff, 0xd9];
        let still = tagged(&jpeg, 42);
        assert_eq!(&still[..4], &[0xff, 0xd8, 0xff, 0xfe]);
        assert_eq!(&still[6..6 + 12], b"lamp-look 42");
        assert!(still.ends_with(&jpeg[2..]));
    }

    #[test]
    fn a_fresh_picture_is_answered_and_a_stale_or_missing_one_is_not() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        PERMITTED_AT_MS.store(unix_ms(SystemTime::now()), Ordering::Relaxed);
        let dir = scratch("answer");
        assert!(
            answer(&dir, 1, SystemTime::now()).is_err(),
            "no camera: no picture to answer with"
        );
        std::fs::write(dir.join("sight.jpg"), [0xff, 0xd8, 0xff, 0xd9]).unwrap();
        assert!(answer(&dir, 9, SystemTime::now()).unwrap());
        let still = std::fs::read(dir.join(STILL)).unwrap();
        assert_eq!(&still[6..6 + 11], b"lamp-look 9");
        let later = SystemTime::now() + Duration::from_secs(10);
        std::fs::remove_file(dir.join(STILL)).unwrap();
        assert!(
            !answer(&dir, 10, later).unwrap(),
            "a picture 10 s old is not what the lamp sees"
        );
        assert!(!dir.join(STILL).exists());
        std::fs::write(dir.join("sight.jpg"), b"not a picture").unwrap();
        assert!(!answer(&dir, 11, SystemTime::now()).unwrap());
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_voice_s_permit_opens_the_simulated_head_and_never_the_host_webcam() {
        // (always, on_mark, marked, permitted) -> (head, host)
        assert_eq!(
            camera_open(false, true, false, true, false),
            (true, false),
            "a permit: the head only"
        );
        assert_eq!(
            camera_open(false, true, true, false, false),
            (true, true),
            "a client's mark: both"
        );
        assert_eq!(
            camera_open(true, false, false, false, false),
            (true, true),
            "always: both"
        );
        assert_eq!(
            camera_open(false, false, false, true, false),
            (false, false),
            "no --camera: a permit opens nothing"
        );
        assert_eq!(
            camera_open(false, true, false, false, false),
            (false, false),
            "nobody asks: shut"
        );
    }

    #[test]
    fn a_still_older_than_15_seconds_is_removed_and_a_new_one_is_kept() {
        let dir = scratch("sweep");
        std::fs::write(dir.join(STILL), b"x").unwrap();
        sweep(&dir, SystemTime::now());
        assert!(dir.join(STILL).exists(), "a new still stays");
        sweep(&dir, SystemTime::now() + Duration::from_secs(16));
        assert!(!dir.join(STILL).exists(), "after 15 s it is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_socket_answers_an_ask_with_a_still_of_its_id() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        let dir = scratch("socket");
        std::fs::write(dir.join("sight.jpg"), [0xff, 0xd8, 0xff, 0xd9]).unwrap();
        let eyes = start(&dir).unwrap();
        let path = dir.join(SOCKET);
        let client = UnixDatagram::unbound().unwrap();
        client.send_to(br#"{"camera":true}"#, &path).unwrap();
        client.send_to(br#"{"look_full":77}"#, &path).unwrap();
        let still = dir.join(STILL);
        for _ in 0..100 {
            if still.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = std::fs::read(&still).unwrap();
        assert_eq!(&got[6..6 + 12], b"lamp-look 77");
        drop(eyes);
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn picture(dir: &Path) {
        std::fs::write(dir.join("sight.jpg"), [0xff, 0xd8, 0xff, 0xd9]).unwrap();
    }

    #[test]
    fn a_no_removes_the_still_and_the_last_picture_is_not_copied_again() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        note_host(false);
        let dir = scratch("revoked");
        picture(&dir);
        let eyes = start(&dir).unwrap();
        let path = dir.join(SOCKET);
        let client = UnixDatagram::unbound().unwrap();
        client.send_to(br#"{"camera":true}"#, &path).unwrap();
        client.send_to(br#"{"look_full":1}"#, &path).unwrap();
        for _ in 0..100 {
            if dir.join(STILL).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            dir.join(STILL).exists(),
            "a yes: the first look is answered"
        );
        client.send_to(br#"{"camera":false}"#, &path).unwrap();
        client.send_to(br#"{"look_full":2}"#, &path).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert!(!dir.join(STILL).exists(), "a no: the still is gone");
        assert!(!dir.join("look.part").exists(), "and no part file is left");
        drop(eyes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lapsed_permit_answers_nothing_and_removes_the_still() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        note_host(false);
        let dir = scratch("lapsed");
        picture(&dir);
        PERMITTED_AT_MS.store(unix_ms(SystemTime::now()), Ordering::Relaxed);
        assert!(answer(&dir, 1, SystemTime::now()).unwrap());
        let later = SystemTime::now() + Duration::from_secs(2);
        assert!(
            !answer(&dir, 2, later).unwrap(),
            "no yes for 1.5 s: the eyes are closed, the picture is not copied"
        );
        assert!(!dir.join(STILL).exists(), "and the earlier still goes");
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clients_mark_or_the_always_switch_keeps_the_eyes_open_without_the_voice() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let dir = scratch("host");
        picture(&dir);
        note_host(true);
        assert!(
            answer(&dir, 1, SystemTime::now()).unwrap(),
            "a host camera wanted: open"
        );
        note_host(false);
        assert!(
            !answer(&dir, 2, SystemTime::now()).unwrap(),
            "no mark any more: shut"
        );
        assert!(!dir.join(STILL).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_end_of_the_lamp_removes_the_still_its_part_and_the_socket_at_once() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        note_host(true);
        let dir = scratch("shutdown");
        picture(&dir);
        let eyes = start(&dir).unwrap();
        let client = UnixDatagram::unbound().unwrap();
        client
            .send_to(br#"{"look_full":5}"#, dir.join(SOCKET))
            .unwrap();
        for _ in 0..100 {
            if dir.join(STILL).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(dir.join(STILL).exists());
        std::fs::write(dir.join("look.part"), b"x").unwrap();
        drop(eyes);
        assert!(!dir.join(STILL).exists(), "the still is gone at the end");
        assert!(!dir.join("look.part").exists());
        assert!(!dir.join(SOCKET).exists(), "and the socket");
        note_host(false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_kit_subscription_opens_only_the_simulated_head_and_only_while_it_writes() {
        assert_eq!(
            camera_open(false, true, false, false, true),
            (true, false),
            "never the host's webcam"
        );
        assert_eq!(
            camera_open(false, false, false, false, true),
            (false, false),
            "no --camera, no camera"
        );
        let dir = std::env::temp_dir().join(format!("lamp-kit-wants-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("camera-wanted");
        let _ = std::fs::remove_file(&file);
        assert!(!kit_wants(None, SystemTime::now()));
        assert!(!kit_wants(Some(&file), SystemTime::now()), "never written");
        std::fs::write(&file, b"").unwrap();
        assert!(kit_wants(Some(&file), SystemTime::now()));
        assert!(
            !kit_wants(Some(&file), SystemTime::now() + Duration::from_secs(3)),
            "the writes stopped"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
