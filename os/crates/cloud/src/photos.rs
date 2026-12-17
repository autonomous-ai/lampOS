//! A face from a photo the app sends (`faces.add_photo`, the first builder on
//! #1968, 22:19): pai-cloud's side. The photo comes over the lamp's own
//! account channel (`fa_channel`, which only the lamp's signed-in account
//! may publish to), and is handed to the eyes on pai-cloud's own bus, in
//! parts on their private `eyes/photo` (#10152, `pai_ipc::eyes_who::photo`;
//! until then a file in a folder the two shared), then asked
//! `{"remember":NAME}`. The eyes hold it in memory only, one photo at a
//! time, and keep its face **unconfirmed** until its person says yes at the
//! lamp (`docs/eyes.md`, "A face from a photo"). pai-cloud keeps nothing
//! of it; one left half sent is cancelled, and dropped by the eyes after
//! 10 s whatever comes.
//!
//! Off unless `PAI_PHOTO_FACES=on`, with a bus; `eyes/photo` takes the
//! photo from `pai-cloud.service` alone.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const ENVIRONMENT: &str = "PAI_PHOTO_FACES";
/// pai-cloud's name as it asks on the bus.
pub const SOURCE: &str = "cloud";
/// The largest photo taken, as the eyes take it.
pub const MOST_BYTES: usize = 8 << 20;
/// A name as the eyes keep one, at most.
pub const MOST_NAME_CHARS: usize = 40;
/// The eyes decode, find and print the face, between two of the camera's
/// looks: a few hundred ms on a lamp. Bounded short, since the answer is
/// waited for on the runtime that keeps the broker's connection alive (the
/// reviewer on #1979, 22:56). A photo the eyes take after it is still kept
/// unconfirmed, and the person is asked at the lamp as for any other.
pub const DEADLINE: Duration = Duration::from_secs(2);
/// The most the photo's parts take, all of them, before its remember: each
/// part (at most 36 KiB) is a datagram each way on the bus, and the largest
/// photo is 228 of them. Not measured with parts: the one figure is a small
/// who ask's round trip on a Mac, p50 236 µs (n = 300,
/// `who-bus-round-trip-20261216.txt` in `lampos-rows-11252`), so this is a
/// bound, not an expectation. On the runtime that keeps the broker's
/// connection alive the most an add waits is this, then [`DEADLINE`], then a
/// cancel's 200 ms.
pub const PARTS_WITHIN: Duration = Duration::from_secs(2);
/// A cancel of a photo left half sent is waited for this long at most.
const CANCEL_WITHIN: Duration = Duration::from_millis(200);

/// Whom to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The bus root the eyes are asked on (`eyes/photo`).
    pub who: PathBuf,
}

impl Place {
    /// From the environment and pai-cloud's bus root `who`: `None` unless
    /// the switch is on and there is a bus.
    pub fn from_environment(who: Option<PathBuf>) -> Option<Self> {
        Self::from(|name| pai_env::var(name).ok(), who)
    }

    pub fn from(var: impl Fn(&str) -> Option<String>, who: Option<PathBuf>) -> Option<Self> {
        (var(ENVIRONMENT).as_deref() == Some("on")).then_some(())?;
        Some(Self { who: who? })
    }
}

/// The app's `data`: `name` and `photo` (a JPEG, base64), each checked.
pub fn asked(data: &Value) -> Result<(String, Vec<u8>), String> {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.chars().count() <= MOST_NAME_CHARS)
        .ok_or("name must be a name of at most 40 characters")?;
    let photo = data
        .get("photo")
        .and_then(Value::as_str)
        .filter(|photo| photo.len() <= MOST_BYTES.div_ceil(3) * 4 + 4)
        .ok_or("photo must be a JPEG of at most 8 MiB, base64")?;
    let bytes = STANDARD
        .decode(photo)
        .map_err(|_| "photo must be a JPEG of at most 8 MiB, base64".to_owned())?;
    if bytes.len() > MOST_BYTES || !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err("photo must be a JPEG of at most 8 MiB, base64".to_owned());
    }
    Ok((name.to_owned(), bytes))
}

/// The person's words for the eyes' reasons.
pub fn told(answer: &Value) -> Result<Value, String> {
    if let Some(name) = answer["added"].as_str() {
        return Ok(json!({"added": name, "unconfirmed": true}));
    }
    if let Some(name) = answer["remembered"].as_str() {
        return Ok(json!({"remembered": name}));
    }
    Err(match answer["error"].as_str() {
        Some("no_face") => "no face could be found in that photo".to_owned(),
        Some("two_faces") => "that photo has more than one person in it".to_owned(),
        Some("too_far") => "the face in that photo is too small".to_owned(),
        Some("unreadable") => "that photo could not be read".to_owned(),
        Some("known_as") => "the lamp already knows that face by another name".to_owned(),
        Some("not_a_name") => "that name can't be kept".to_owned(),
        Some("full") => "the lamp can't keep another face".to_owned(),
        Some("photos_off") => "the lamp's eyes don't take photos".to_owned(),
        _ => "the lamp's eyes could not take that photo".to_owned(),
    })
}

/// Hands the photo to the eyes in parts on `eyes/photo` and asks them to
/// remember it under `name`: what to tell the app. Nothing of it is kept by
/// pai-cloud.
pub fn add(place: &Place, name: &str, photo: &[u8]) -> Result<Value, String> {
    match send(&place.who, name, photo) {
        Some(answer) => told(&answer),
        None => Err("the lamp's eyes did not answer".to_owned()),
    }
}

/// The photo in parts, each where the last ended, within [`PARTS_WITHIN`],
/// then its remember within [`DEADLINE`]: the eyes' answer, a part they
/// refused included (they drop the photo then), or none when they could not
/// be asked, the photo left half sent then cancelled.
fn send(bus: &Path, name: &str, photo: &[u8]) -> Option<Value> {
    let until = Instant::now() + PARTS_WITHIN;
    let mut at = 0;
    for part in photo.chunks(pai_msgs::known::PHOTO_PART_BYTES) {
        let body = json!({"part": {"at": at, "of": photo.len(), "data": STANDARD.encode(part)}});
        let left = until.saturating_duration_since(Instant::now());
        match pai_ipc::eyes_who::photo(bus, SOURCE, &body, left) {
            Ok(answer) if answer["have"] == json!(at + part.len()) => at += part.len(),
            Ok(answer) => return Some(answer),
            Err(_) => {
                let _ =
                    pai_ipc::eyes_who::photo(bus, SOURCE, &json!({"cancel": true}), CANCEL_WITHIN);
                return None;
            }
        }
    }
    pai_ipc::eyes_who::photo(bus, SOURCE, &json!({"remember": name}), DEADLINE).ok()
}

/// One ask of the eyes on the bus at `bus` (`eyes/who`), answered within
/// `deadline`, or none: no eyes serving it, a refusal of the bus, or no
/// answer in time.
pub(crate) fn ask_eyes(bus: &Path, line: &Value, deadline: Duration) -> Option<Value> {
    pai_ipc::eyes_who::ask(bus, SOURCE, line, deadline).ok()
}

/// One line to the socket at `socket` (memory's) and its answer line.
pub(crate) fn exchange(socket: &Path, line: &Value, deadline: Duration) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(deadline)).ok()?;
    stream.set_write_timeout(Some(deadline)).ok()?;
    writeln!(stream, "{line}").ok()?;
    let mut answer = String::new();
    BufReader::new(stream.try_clone().ok()?)
        .take_line(&mut answer)
        .ok()?;
    serde_json::from_str(answer.trim()).ok()
}

trait TakeLine {
    fn take_line(self, line: &mut String) -> std::io::Result<usize>;
}

impl<R: std::io::Read> TakeLine for BufReader<R> {
    fn take_line(self, line: &mut String) -> std::io::Result<usize> {
        let mut bounded = BufReader::new(std::io::Read::take(self, 4096));
        bounded.read_line(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

    #[test]
    fn it_is_off_unless_switched_on_with_a_bus() {
        let env = |on: &'static str| {
            move |name: &str| match name {
                ENVIRONMENT => Some(on.to_owned()),
                _ => None,
            }
        };
        let bus = || Some(PathBuf::from("/run/pai-bus"));
        assert_eq!(
            Place::from(env("on"), bus()),
            Some(Place {
                who: "/run/pai-bus".into()
            })
        );
        assert_eq!(Place::from(env("on"), None), None);
        assert_eq!(Place::from(env("off"), bus()), None);
        assert_eq!(Place::from(|_| None, bus()), None);
    }

    #[test]
    fn the_apps_photo_is_a_name_and_a_jpeg_checked() {
        let photo = STANDARD.encode(JPEG);
        let (name, bytes) = asked(&json!({"name": " Lan ", "photo": photo})).unwrap();
        assert_eq!((name.as_str(), bytes.as_slice()), ("Lan", JPEG));
        for wrong in [
            json!({"photo": photo}),
            json!({"name": "", "photo": photo}),
            json!({"name": "x".repeat(41), "photo": photo}),
            json!({"name": "Lan"}),
            json!({"name": "Lan", "photo": "not base64!"}),
            json!({"name": "Lan", "photo": STANDARD.encode(b"GIF89a")}),
            json!({"name": "Lan", "photo": STANDARD.encode(vec![0xFF; MOST_BYTES + 1])}),
        ] {
            assert!(asked(&wrong).is_err(), "{wrong}");
        }
    }

    /// The photo goes to the eyes on `eyes/photo` in parts, each where the
    /// last ended, then its remember; nobody answering is said, and a part
    /// the eyes refuse is their answer.
    #[test]
    fn the_photo_goes_to_the_eyes_in_parts_then_its_remember() {
        use pai_msgs::known::PHOTO_PART_BYTES;
        let who = pai_ipc::eyes_who::test_root();
        let photo: Vec<u8> = [0xFF, 0xD8]
            .into_iter()
            .chain((0..PHOTO_PART_BYTES * 2).map(|n| n as u8))
            .collect();
        let parts = photo.chunks(PHOTO_PART_BYTES).count();
        let (took, taken) = std::sync::mpsc::channel();
        let mut held = Vec::new();
        let eyes = pai_ipc::eyes_who::fake_photo_eyes_by(
            &who,
            "pai-cloud.service",
            parts + 1,
            move |asked| {
                if let Some(part) = asked.get("part") {
                    assert_eq!(part["at"], held.len());
                    held.extend(STANDARD.decode(part["data"].as_str().unwrap()).unwrap());
                    return Some(json!({"have": held.len()}));
                }
                took.send((asked.clone(), std::mem::take(&mut held)))
                    .unwrap();
                Some(json!({"added": asked["remember"], "unconfirmed": true}))
            },
        );
        let place = Place { who: who.clone() };
        assert_eq!(
            add(&place, "Lan", &photo),
            Ok(json!({"added": "Lan", "unconfirmed": true}))
        );
        assert_eq!(eyes.join().unwrap().len(), parts + 1);
        let (asked, bytes) = taken.recv().unwrap();
        assert_eq!(asked, json!({"remember": "Lan"}));
        assert_eq!(bytes, photo);
        // A part refused: the eyes' answer, said plainly.
        let eyes = pai_ipc::eyes_who::fake_photo_eyes_by(&who, "pai-cloud.service", 1, |_| {
            Some(json!({"error": "too_large"}))
        });
        assert_eq!(
            add(&place, "Lan", &photo),
            Err("the lamp's eyes could not take that photo".to_owned())
        );
        eyes.join().unwrap();
        // With nobody answering.
        let gone = Place {
            who: who.join("gone"),
        };
        assert_eq!(
            add(&gone, "Lan", &photo),
            Err("the lamp's eyes did not answer".to_owned())
        );
        let _ = std::fs::remove_dir_all(who);
    }

    #[test]
    fn the_eyes_reasons_are_said_plainly() {
        assert_eq!(
            told(&json!({"remembered": "Lan"})).unwrap(),
            json!({"remembered": "Lan"})
        );
        assert_eq!(
            told(&json!({"error": "two_faces"})).unwrap_err(),
            "that photo has more than one person in it"
        );
        assert!(told(&json!({"error": "new_reason"})).is_err());
    }
}
