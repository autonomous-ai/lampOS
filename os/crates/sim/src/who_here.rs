//! Who is at the lamp, on `--faces=who`: the eyes' own recogniser (SFace), print store and request socket, on the lamp's picture.
//!
//! This is the one part of `--faces` that keeps anything about a person, so it is the only one that needs its own word. With it, the real
//! voice's `remember_my_face` and `forget_my_face` work as they do on a lamp: the person asks, the lamp takes a few prints of the one face
//! in front of it (128 numbers each, never a picture: no camera frame is written anywhere), and says who it is. Without it nothing is kept.
//! The prints are in `DIR/faces/people.json` (0600), on the developer's own computer, and `pai-sim forget-faces DIR` removes them (and the
//! rest of `DIR/faces`) with one command. The pictures are read from `sight.jpg`, which the camera already keeps and removes as it always has.
use pai_eyes::who::{
    Ask, NEAR_ENOUGH, People, RECOGNISE_EVERY, Refused, Remembered, Taking, ask_of, plain_name,
};
use std::{
    io::{BufRead, BufReader},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The voice's name for the eyes' request socket (`pai-voice`'s `known_faces::ENVIRONMENT`; the simulator does not link the voice).
pub const ENVIRONMENT: &str = "PAI_EYES_WHO_SOCKET";

/// The voice's environment without the eyes' socket, for a run where recognition did not start: told of a socket nothing serves, the voice
/// would offer `remember_my_face`, `forget_my_face` and "who is there" and each would fail.
pub fn not_told(set: &mut Vec<(String, String)>) {
    set.retain(|(name, _)| name != ENVIRONMENT);
}

/// The folder the prints and the socket are in, under the lamp's folder.
pub fn folder(dir: &Path) -> PathBuf {
    dir.join("faces")
}

/// The request socket the voice is told (`PAI_EYES_WHO_SOCKET`); the voice asks it who is known (`{"known":true}`), as on a lamp.
pub fn socket_of(dir: &Path) -> PathBuf {
    folder(dir).join("who.sock")
}

/// `pai-sim forget-faces DIR`: removes every print, name and file `--faces=who` kept. Nothing else of the lamp's folder is touched.
pub fn forget_all(dir: &Path) -> std::io::Result<bool> {
    let folder = folder(dir);
    match std::fs::remove_dir_all(&folder) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// How long a known face is said to be at the lamp after the last match, as the eyes say it.
const KNOWN_FOR: Duration = Duration::from_secs(3);

/// What one look gives the recognition: the faces' heights as shares of the picture's and, only if asked for, the print of the largest.
pub struct Seen<'a> {
    pub heights: &'a [f32],
    pub print: &'a mut dyn FnMut() -> Option<Vec<f32>>,
}

pub struct Recognition {
    people: People,
    listener: UnixListener,
    /// The one known, as the eyes answer `{"known":true}` (`pai_eyes::known_now`), in memory only.
    known: pai_eyes::known_now::KnownNow,
    /// Those subscribed to it (`{"known_subscribe":true}`), sent each change at the next turn, as the eyes send them.
    subscribers: pai_eyes::known_now::Subscribers<UnixStream>,
    taking: Option<(Taking, UnixStream)>,
    here: Option<(String, f32, Instant)>,
    printed_at: Option<Instant>,
}

impl Recognition {
    /// The folder made 0700, the people file opened (made on the first print), the socket bound.
    pub fn open(dir: &Path) -> Result<Recognition, String> {
        use std::os::unix::fs::DirBuilderExt;
        let folder = folder(dir);
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        let people = People::open(folder.join("people.json")).map_err(|e| e.to_string())?;
        let socket = socket_of(dir);
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)
            .map_err(|error| format!("{}: {error}", socket.display()))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        Ok(Recognition {
            people,
            listener,
            known: pai_eyes::known_now::KnownNow::default(),
            subscribers: pai_eyes::known_now::Subscribers::default(),
            taking: None,
            here: None,
            printed_at: None,
        })
    }

    /// Whether a print is wanted from this look (to remember someone, or to say who is there again).
    pub fn wants_print(&self) -> bool {
        self.taking.is_some()
            || self
                .printed_at
                .is_none_or(|at| at.elapsed() >= RECOGNISE_EVERY)
    }

    /// One turn, every tick: the requests that came in, then the look (`None`: no new picture) and whether the camera is open.
    pub fn turn(&mut self, look: Option<Seen<'_>>, camera_open: bool) {
        while let Ok((stream, _)) = self.listener.accept() {
            self.asked(stream);
        }
        if let Some(look) = look {
            self.looked(look);
        } else if let Some((taking, stream)) = self.taking.take() {
            if !camera_open {
                reply(&stream, serde_json::json!({"error": "eyes_shut"}));
            } else if let Some(why) = taking.given_up(pai_ipc::monotonic_us()) {
                reply(&stream, serde_json::json!({"error": why.code()}));
            } else {
                self.taking = Some((taking, stream));
            }
        }
        if self
            .here
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() >= KNOWN_FOR)
        {
            self.here = None;
            self.known.keep(None, None, None);
        }
        self.subscribers.turn(&self.known, Instant::now());
    }

    fn looked(&mut self, look: Seen<'_>) {
        let near = look.heights.iter().filter(|h| **h >= NEAR_ENOUGH).count();
        let print = if near >= 1 && self.wants_print() {
            self.printed_at = Some(Instant::now());
            (look.print)()
        } else {
            None
        };
        if let Some((mut taking, stream)) = self.taking.take() {
            taking.look(look.heights, print.clone());
            let now_us = pai_ipc::monotonic_us();
            if let Some(prints) = taking.taken() {
                let now = unix_now();
                let kept = match taking.one_face {
                    None => self
                        .people
                        .remember(&taking.name, prints, now)
                        .map(Remembered::plain)
                        .map_err(|error| Refused::Store(error.to_string())),
                    Some(replace) if taking.known_only => self.people.remember_one_known_only(
                        &taking.name,
                        prints,
                        now,
                        replace,
                        taking.apart,
                    ),
                    Some(replace) => self.people.remember_one_replacing(
                        &taking.name,
                        prints,
                        now,
                        replace,
                        taking.apart,
                    ),
                };
                reply(&stream, kept_reply(kept));
                self.printed_at = None;
            } else if let Some(why) = taking.given_up(now_us) {
                reply(&stream, serde_json::json!({"error": why.code()}));
            } else {
                self.taking = Some((taking, stream));
            }
        }
        // Who is there: the near face's print against the kept ones, answered to `{"known":true}` as the eyes answer it.
        if near == 1
            && let Some(print) = print
        {
            match self.people.who(&print) {
                Some((name, likeness)) => {
                    let id = self.people.id_of(&name);
                    self.known.keep(Some(&name), id.as_deref(), None);
                    self.here = Some((name, likeness, Instant::now()));
                }
                None => {
                    self.here = None;
                    self.known.keep(None, None, None);
                }
            }
        }
        // Nobody near, or two: a known name already said is held for [`KNOWN_FOR`], then let go, in `turn`.
    }

    /// One request: a line of JSON, answered at once or, for a remember, when the prints are taken.
    fn asked(&mut self, stream: UnixStream) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let mut line = Vec::new();
        if BufReader::new(&stream).take_line(&mut line).is_none() {
            return;
        }
        let ask = ask_of(line.trim_ascii());
        // A subscription, kept and sent the answer at once and each change after, as the eyes do (#10152).
        if ask == Some(Ask::KnownSubscribe) {
            let _ = stream.set_nonblocking(true);
            if let Err(refused) = self.subscribers.add(
                stream,
                pai_eyes::known_now::Of::Voice,
                &self.known,
                Instant::now(),
            ) {
                let _ = refused.set_nonblocking(false);
                reply(&refused, serde_json::json!({"error": "busy"}));
            }
            return;
        }
        let answer = match ask {
            Some(Ask::Who) => Some(match &self.here {
                Some((name, likeness, _)) => serde_json::json!({"who": name, "likeness": likeness}),
                None => serde_json::json!({"who": null}),
            }),
            Some(Ask::List) => Some(serde_json::json!({"people": self.people.names()})),
            // The one known, as the eyes answer the voice (#10152).
            Some(Ask::Known) => serde_json::to_value(self.known.answer(Instant::now())).ok(),
            Some(Ask::Forget(name)) => Some(match self.people.forget(&name) {
                Ok(forgot) if forgot.forgot => {
                    self.here = None;
                    self.known.keep(None, None, None);
                    serde_json::json!({"forgot": name})
                }
                Ok(_) => serde_json::json!({"error": "not_known"}),
                Err(error) => serde_json::json!({"error": error.to_string()}),
            }),
            Some(Ask::Remember(_) | Ask::RememberOne { .. }) if self.taking.is_some() => {
                Some(serde_json::json!({"error": "busy"}))
            }
            Some(Ask::Remember(name)) => self.take(name, None, false, stream.try_clone()),
            Some(Ask::RememberOne {
                name,
                replace,
                apart,
                known_only,
            }) => self.take(name, Some((replace, known_only)), apart, stream.try_clone()),
            // The speaker-bound, photo and visits asks are the product's; the simulator keeps none of them.
            Some(_) | None => Some(serde_json::json!({"error": "not_in_the_simulator"})),
        };
        if let Some(answer) = answer {
            reply(&stream, answer);
        }
    }

    fn take(
        &mut self,
        name: String,
        one_face: Option<(bool, bool)>,
        apart: bool,
        stream: std::io::Result<UnixStream>,
    ) -> Option<serde_json::Value> {
        let (Some(name), Ok(stream)) = (plain_name(&name), stream) else {
            return Some(serde_json::json!({"error": "not_a_name"}));
        };
        let mut taking = Taking::new(name, pai_ipc::monotonic_us());
        taking.one_face = one_face.map(|(replace, _)| replace);
        taking.known_only = one_face.is_some_and(|(_, known_only)| known_only);
        taking.apart = apart;
        self.taking = Some((taking, stream));
        None
    }
}

/// Reads one line, up to a small bound.
trait TakeLine {
    fn take_line(self, into: &mut Vec<u8>) -> Option<()>;
}

impl<R: BufRead + std::io::Read> TakeLine for R {
    fn take_line(self, into: &mut Vec<u8>) -> Option<()> {
        let mut limited = self.take(4096);
        limited
            .read_until(b'\n', into)
            .ok()
            .filter(|n| *n > 0)
            .map(|_| ())
    }
}

fn reply(mut stream: &UnixStream, value: serde_json::Value) {
    use std::io::Write;
    let _ = writeln!(stream, "{value}");
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The eyes' reply for a remembering, in the words the voice reads.
fn kept_reply(kept: Result<Remembered, Refused>) -> serde_json::Value {
    match kept {
        Ok(kept) => kept.answer(false),
        Err(Refused::KnownAs(known)) => serde_json::json!({"error": "known_as", "known_as": known}),
        Err(Refused::NearTo(near)) => serde_json::json!({"error": "near_to", "near_to": near}),
        Err(Refused::NotLikeThem) => serde_json::json!({"error": "not_like_them"}),
        Err(Refused::NotAName) => serde_json::json!({"error": "not_a_name"}),
        Err(Refused::Store(error)) => serde_json::json!({"error": error}),
        Err(Refused::NotKnown) => serde_json::json!({"error": "not_known"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;

    /// A synthetic print (no face, no picture): 128 numbers from a seed, of length one as a recogniser's are.
    fn print_of(seed: f32) -> Vec<f32> {
        let raw: Vec<f32> = (0..128).map(|i| ((i as f32 + 1.0) * seed).sin()).collect();
        let length = raw.iter().map(|v| v * v).sum::<f32>().sqrt();
        raw.iter().map(|v| v / length).collect()
    }

    fn lamp(name: &str) -> PathBuf {
        let dir = crate::test_root().join(format!("lsm-who-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Asks over the real socket on a thread; the recognition's turns run here until the answer is in.
    fn ask(recognition: &mut Recognition, dir: &Path, line: &str, seed: f32) -> String {
        let (socket, line) = (socket_of(dir), line.to_owned());
        let client = std::thread::spawn(move || {
            let mut stream = UnixStream::connect(socket).unwrap();
            writeln!(stream, "{line}").unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        });
        let mut give = move || Some(print_of(seed));
        // The test does not wait the two seconds between recognitions.
        recognition.printed_at = None;
        for _ in 0..400 {
            recognition.turn(
                Some(Seen {
                    heights: &[0.3],
                    print: &mut give,
                }),
                true,
            );
            if client.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        client.join().unwrap().trim().to_owned()
    }

    #[test]
    fn a_face_asked_to_be_remembered_is_known_again_and_forgotten_on_one_command() {
        let dir = lamp("round");
        let mut recognition = Recognition::open(&dir).unwrap();
        let said = ask(&mut recognition, &dir, r#"{"remember":"Ada"}"#, 0.37);
        assert!(said.contains(r#""remembered":"Ada""#), "{said}");
        let who: serde_json::Value =
            serde_json::from_str(&ask(&mut recognition, &dir, r#"{"who":true}"#, 0.37)).unwrap();
        assert_eq!(who["who"], "Ada");
        assert!(who["likeness"].as_f64().unwrap() > 0.99);
        // Asked as the voice asks it, never written to a file (#10152).
        let known = pai_msgs::known::known_answer(&ask(
            &mut recognition,
            &dir,
            pai_msgs::known::KNOWN_ASK,
            0.37,
        ))
        .expect("an answer");
        assert_eq!(known.name.as_deref(), Some("Ada"));
        assert!(!folder(&dir).join("known").exists());
        // Subscribed as the voice subscribes: the answer at once.
        let mut subscribed = UnixStream::connect(socket_of(&dir)).unwrap();
        writeln!(subscribed, "{}", pai_msgs::known::KNOWN_SUBSCRIBE).unwrap();
        subscribed
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        recognition.turn(None, true);
        let mut pushed = std::io::BufReader::new(subscribed);
        let mut next = || {
            let mut line = String::new();
            std::io::BufRead::read_line(&mut pushed, &mut line).unwrap();
            pai_msgs::known::known_answer(&line).expect("an answer")
        };
        assert_eq!(next().name.as_deref(), Some("Ada"));
        // Somebody else's print is nobody, and so pushed at that turn.
        assert_eq!(
            ask(&mut recognition, &dir, r#"{"who":true}"#, 2.9),
            r#"{"who":null}"#
        );
        assert!((0..50).any(|_| next().name.is_none()), "the let-go pushed");
        assert_eq!(
            ask(&mut recognition, &dir, r#"{"list":true}"#, 2.9),
            r#"{"people":["Ada"]}"#
        );
        // Kept on this computer only, owner-only, and numbers only: nothing in the folder is a picture.
        let people = folder(&dir).join("people.json");
        assert_eq!(
            std::fs::metadata(&people).unwrap().permissions().mode() & 0o777,
            0o600
        );
        for entry in std::fs::read_dir(folder(&dir)).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().to_lowercase();
            assert!(!name.ends_with(".jpg") && !name.ends_with(".png"), "{name}");
        }
        drop(recognition);
        assert!(forget_all(&dir).unwrap());
        assert!(!folder(&dir).exists());
        assert!(!forget_all(&dir).unwrap());
    }

    #[test]
    fn a_name_that_is_not_one_and_a_busy_lamp_are_refused_and_the_products_other_asks_are_not_here()
    {
        let dir = lamp("refused");
        let mut recognition = Recognition::open(&dir).unwrap();
        assert!(
            ask(&mut recognition, &dir, r#"{"remember":"1234!!"}"#, 0.5).contains("not_a_name")
        );
        assert!(
            ask(&mut recognition, &dir, r#"{"photo_here":true}"#, 0.5)
                .contains("not_in_the_simulator")
        );
        assert!(ask(&mut recognition, &dir, r#"{"forget":"Nobody"}"#, 0.5).contains("not_known"));
    }

    #[test]
    fn a_voice_whose_recognition_did_not_start_is_not_told_of_a_socket() {
        let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let mut set = vec![
            pair("PAI_BUS", "on"),
            pair(ENVIRONMENT, "/d/faces/who.sock"),
            pair("PAI_SAY", "on"),
        ];
        not_told(&mut set);
        assert_eq!(set, vec![pair("PAI_BUS", "on"), pair("PAI_SAY", "on")]);
    }

    #[test]
    fn with_no_picture_a_remembering_ends_with_the_eyes_shut() {
        let dir = lamp("shut");
        let mut recognition = Recognition::open(&dir).unwrap();
        let socket = socket_of(&dir);
        let client = std::thread::spawn(move || {
            let mut stream = UnixStream::connect(socket).unwrap();
            writeln!(stream, r#"{{"remember":"Ada"}}"#).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        });
        for _ in 0..400 {
            recognition.turn(None, false);
            if client.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(client.join().unwrap().contains("eyes_shut"));
    }
}
