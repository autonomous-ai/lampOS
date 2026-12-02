//! The eyes' side of a full look, for the virtual lamp: the voice asks `{"look_full":ID}` on the eyes' socket
//! (`LAMP_EYES_PERMIT_SOCKET`, crates/voice/src/body_link.rs) and takes the still the eyes keep in
//! `LAMP_EYES_FULL_LOOK_FILE` (the product's `lamp-eyes --full-look-file`) once it carries that ask's id.
//! Here the still is the lamp's own picture (`DIR/sight.jpg`, the MuJoCo head camera or the host's), tagged with the id as
//! `lamp_eyes::full_look::tagged` does. Only a picture the eyes have just made is answered: no fresh `sight.jpg` (the camera
//! is shut, no camera grant) means no still, and the voice says the eye was shut. The permit messages on the same socket are read and dropped.

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The eyes' socket in the lamp's folder.
pub const SOCKET: &str = "eyes.sock";
/// The still's file in the lamp's folder.
pub const STILL: &str = "look.jpg";
/// A picture older than this is not what the lamp sees now (the voice's own bound for a working frame is one second).
const FRESH: Duration = Duration::from_secs(2);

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
    std::thread::Builder::new()
        .name("eyes-full-look".to_owned())
        .spawn(move || {
            let mut got = [0u8; 256];
            while let Ok(length) = socket.recv(&mut got) {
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
    fn the_socket_answers_an_ask_with_a_still_of_its_id() {
        let dir = scratch("socket");
        std::fs::write(dir.join("sight.jpg"), [0xff, 0xd8, 0xff, 0xd9]).unwrap();
        let path = start(&dir).unwrap();
        let client = UnixDatagram::unbound().unwrap();
        client.send_to(br#"{"permit":true}"#, &path).unwrap();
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
