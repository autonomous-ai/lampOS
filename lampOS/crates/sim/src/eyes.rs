//! The eyes' side of a full look, for the virtual lamp: the voice asks `{"look_full":ID}` on the eyes' socket
//! (`LAMP_EYES_PERMIT_SOCKET`, crates/voice/src/body_link.rs) and takes the still the eyes keep in
//! `LAMP_EYES_FULL_LOOK_FILE` (the product's `lamp-eyes --full-look-file`) once it carries that ask's id.
//! Here the still is the lamp's own picture (`DIR/sight.jpg`, the MuJoCo head camera or the host's), tagged with the id as
//! `lamp_eyes::full_look::tagged` does. Only a picture the eyes have just made is answered: no fresh `sight.jpg` (the camera
//! is shut, no camera grant) means no still, and the voice says the eye was shut. The permit messages on the same socket (`{"camera":true}`
//! every 0.5 s while the microphone is permitted) are what opens the head camera, as the real eyes open while the voice permits ([`permitted`]).

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
/// only the simulated head, and only when `--camera` is on: the host's own webcam is never opened for the voice's listening.
pub fn camera_open(always: bool, on_mark: bool, marked: bool, permitted: bool) -> (bool, bool) {
    let host = always || (on_mark && marked);
    (host || (on_mark && permitted), host)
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

/// Bind the eyes' socket in `dir` and answer asks on a thread for as long as the lamp runs.
pub fn start(dir: &Path) -> io::Result<PathBuf> {
    let path = dir.join(SOCKET);
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path)?;
    let dir = dir.to_owned();
    // A still of an earlier run is not this lamp's: gone at the start, and each one after 15 s (woken every second to look).
    let _ = std::fs::remove_file(dir.join(STILL));
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    std::thread::Builder::new()
        .name("eyes-full-look".to_owned())
        .spawn(move || {
            let mut got = [0u8; 256];
            loop {
                sweep(&dir, SystemTime::now());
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
                if let Some(id) = ask(&got[..length]) {
                    let _ = answer(&dir, id, SystemTime::now());
                }
            }
        })?;
    Ok(path)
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
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_voice_s_permit_opens_the_simulated_head_and_never_the_host_webcam() {
        // (always, on_mark, marked, permitted) -> (head, host)
        assert_eq!(
            camera_open(false, true, false, true),
            (true, false),
            "a permit: the head only"
        );
        assert_eq!(
            camera_open(false, true, true, false),
            (true, true),
            "a client's mark: both"
        );
        assert_eq!(
            camera_open(true, false, false, false),
            (true, true),
            "always: both"
        );
        assert_eq!(
            camera_open(false, false, false, true),
            (false, false),
            "no --camera: a permit opens nothing"
        );
        assert_eq!(
            camera_open(false, true, false, false),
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
        let path = start(&dir).unwrap();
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
