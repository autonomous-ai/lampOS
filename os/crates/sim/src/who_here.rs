//! Who is at the lamp, on `--faces=who`: the eyes' own recogniser (SFace), print store and who service, on the lamp's picture. The voice
//! asks it on the run's bus as it asks the eyes on a lamp (#10152): `eyes/who` for each ask, `eyes/known` for its waits on who is known.
//! Both are private services that take the developer's own processes (`pai_bus::Writer::same_user`; on a Mac, where no kernel names a
//! caller, by the caller's reply socket, `docs/bus.md` "On a developer's machine").
//!
//! This is the one part of `--faces` that keeps anything about a person, so it is the only one that needs its own word. With it, the real
//! voice's `remember_my_face` and `forget_my_face` work as they do on a lamp: the person asks, the lamp takes a few prints of the one face
//! in front of it (128 numbers each, never a picture: no camera frame is written anywhere), and says who it is. Without it nothing is kept.
//! The prints are in `DIR/faces/people.json` (0600), on the developer's own computer, and `pai-sim forget-faces DIR` removes them (and the
//! rest of `DIR/faces`) with one command. The pictures are read from `sight.jpg`, which the camera already keeps and removes as it always has.
use pai_bus::{
    Bus, Writer,
    service::{Request, Server},
};
use pai_eyes::who::{
    Ask, NEAR_ENOUGH, People, RECOGNISE_EVERY, Refused, Remembered, Taking, ask_of, plain_name,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The voice's word that it has eyes to ask (`pai-voice`'s `known_faces::ENVIRONMENT`; the simulator does not link the voice): its
/// presence turns the face asks on, and its value, the old socket's path, is no longer read (#10152).
pub const ENVIRONMENT: &str = "PAI_EYES_WHO_SOCKET";

/// The voice's environment without the eyes, for a run where recognition did not start: told of eyes nothing serves, the voice would
/// offer `remember_my_face`, `forget_my_face` and "who is there" and each would fail.
pub fn not_told(set: &mut Vec<(String, String)>) {
    set.retain(|(name, _)| name != ENVIRONMENT);
}

/// The folder the prints are in, under the lamp's folder.
pub fn folder(dir: &Path) -> PathBuf {
    dir.join("faces")
}

/// What the voice is told in [`ENVIRONMENT`]: the old socket's path, which nothing serves; the voice asks the run's bus.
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

/// The most calls taken from each service in a turn, as the eyes take them.
const MOST_CALLS: usize = 16;

pub struct Recognition {
    people: People,
    /// `eyes/who`: each ask, as on a lamp.
    asks: Server,
    /// `eyes/known`: the voice's waits for who is known.
    waits: Server,
    /// The one known, as the eyes answer `{"known":true}` (`pai_eyes::known_now`), in memory only.
    known: pai_eyes::known_now::KnownNow,
    /// The waits held (`{"known_wait":REV}`), each answered at a change or the heartbeat, as the eyes answer them.
    waiters: pai_eyes::known_now::Waiters<Request>,
    taking: Option<(Taking, Request)>,
    here: Option<(String, f32, Instant)>,
    printed_at: Option<Instant>,
}

impl Recognition {
    /// The folder made 0700, the people file opened (made on the first print), `eyes/who` and `eyes/known` bound on the bus at
    /// `bus_root`.
    pub fn open(dir: &Path, bus_root: &Path) -> Result<Recognition, String> {
        use std::os::unix::fs::DirBuilderExt;
        let folder = folder(dir);
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        let people = People::open(folder.join("people.json")).map_err(|e| e.to_string())?;
        let bus = Bus::new(bus_root).map_err(|error| format!("{}: {error}", bus_root.display()))?;
        let bind = |service, type_name| {
            Server::bind_private(&bus, service, type_name, "eyes", &[Writer::same_user()])
                .map_err(|error| format!("{service} on {}: {error}", bus_root.display()))
        };
        Ok(Recognition {
            people,
            asks: bind(pai_msgs::known::WHO_SERVICE, pai_msgs::known::WHO_TYPE)?,
            waits: bind(pai_msgs::known::KNOWN_SERVICE, pai_msgs::known::KNOWN_TYPE)?,
            known: pai_eyes::known_now::KnownNow::default(),
            waiters: pai_eyes::known_now::Waiters::default(),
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

    /// One turn, every tick: the calls that came in, then the look (`None`: no new picture) and whether the camera is open.
    pub fn turn(&mut self, look: Option<Seen<'_>>, camera_open: bool) {
        for _ in 0..MOST_CALLS {
            let Ok(Some(call)) = self.asks.recv(Duration::ZERO) else {
                break;
            };
            self.asked(call);
        }
        for _ in 0..MOST_CALLS {
            let Ok(Some(call)) = self.waits.recv(Duration::ZERO) else {
                break;
            };
            self.wait(call);
        }
        if let Some(look) = look {
            self.looked(look);
        } else if let Some((taking, call)) = self.taking.take() {
            if !camera_open {
                reply(
                    &mut self.asks,
                    call,
                    serde_json::json!({"error": "eyes_shut"}),
                );
            } else if let Some(why) = taking.given_up(pai_ipc::monotonic_us()) {
                reply(
                    &mut self.asks,
                    call,
                    serde_json::json!({"error": why.code()}),
                );
            } else {
                self.taking = Some((taking, call));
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
        let waits = &mut self.waits;
        self.waiters
            .turn(&self.known, Instant::now(), &mut |call, said| {
                reply(waits, call, answered(&said));
            });
        // No answer is given again: who is known may have changed since.
        self.asks.forget_kept();
        self.waits.forget_kept();
    }

    /// A wait for who is known (`{"known_wait":REV}`), held as the eyes hold it; anything else on `eyes/known` is not understood.
    fn wait(&mut self, call: Request) {
        let ask = serde_json::to_vec(&call.body)
            .ok()
            .and_then(|line| ask_of(&line));
        let Some(Ask::KnownWait(after)) = ask else {
            reply(
                &mut self.waits,
                call,
                serde_json::json!({"error": "not_understood"}),
            );
            return;
        };
        let waits = &mut self.waits;
        if let Err(call) = self.waiters.add(
            call,
            pai_eyes::known_now::Of::Voice,
            after,
            &self.known,
            Instant::now(),
            &mut |call, said| reply(waits, call, answered(&said)),
        ) {
            reply(&mut self.waits, call, serde_json::json!({"error": "busy"}));
        }
    }

    fn looked(&mut self, look: Seen<'_>) {
        let near = look.heights.iter().filter(|h| **h >= NEAR_ENOUGH).count();
        let print = if near >= 1 && self.wants_print() {
            self.printed_at = Some(Instant::now());
            (look.print)()
        } else {
            None
        };
        if let Some((mut taking, call)) = self.taking.take() {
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
                reply(&mut self.asks, call, kept_reply(kept));
                self.printed_at = None;
            } else if let Some(why) = taking.given_up(now_us) {
                reply(
                    &mut self.asks,
                    call,
                    serde_json::json!({"error": why.code()}),
                );
            } else {
                self.taking = Some((taking, call));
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

    /// One call on `eyes/who`: its body as a line of the old socket, answered at once or, for a remember, when the prints are taken.
    fn asked(&mut self, call: Request) {
        let ask = serde_json::to_vec(&call.body)
            .ok()
            .and_then(|line| ask_of(&line));
        let answer = match ask {
            Some(Ask::Who) => match &self.here {
                Some((name, likeness, _)) => serde_json::json!({"who": name, "likeness": likeness}),
                None => serde_json::json!({"who": null}),
            },
            Some(Ask::List) => serde_json::json!({"people": self.people.names()}),
            // The one known, as the eyes answer the voice (#10152).
            Some(Ask::Known) => answered(&self.known.answer(Instant::now())),
            Some(Ask::Forget(name)) => match self.people.forget(&name) {
                Ok(forgot) if forgot.forgot => {
                    self.here = None;
                    self.known.keep(None, None, None);
                    serde_json::json!({"forgot": name})
                }
                Ok(_) => serde_json::json!({"error": "not_known"}),
                Err(error) => serde_json::json!({"error": error.to_string()}),
            },
            Some(Ask::Remember(_) | Ask::RememberOne { .. }) if self.taking.is_some() => {
                serde_json::json!({"error": "busy"})
            }
            Some(Ask::Remember(name)) => return self.take(name, None, false, call),
            Some(Ask::RememberOne {
                name,
                replace,
                apart,
                known_only,
            }) => return self.take(name, Some((replace, known_only)), apart, call),
            // The waits are `eyes/known`'s, as on a lamp.
            Some(Ask::KnownWait(_)) => serde_json::json!({"error": "not_understood"}),
            // The speaker-bound, photo and visits asks are the product's; the simulator keeps none of them.
            Some(_) | None => serde_json::json!({"error": "not_in_the_simulator"}),
        };
        reply(&mut self.asks, call, answer);
    }

    fn take(&mut self, name: String, one_face: Option<(bool, bool)>, apart: bool, call: Request) {
        let Some(name) = plain_name(&name) else {
            reply(
                &mut self.asks,
                call,
                serde_json::json!({"error": "not_a_name"}),
            );
            return;
        };
        let mut taking = Taking::new(name, pai_ipc::monotonic_us());
        taking.one_face = one_face.map(|(replace, _)| replace);
        taking.known_only = one_face.is_some_and(|(_, known_only)| known_only);
        taking.apart = apart;
        self.taking = Some((taking, call));
    }
}

/// `value` as the reply to `call`; a caller gone changes nothing here.
fn reply(service: &mut Server, call: Request, value: serde_json::Value) {
    let _ = service.reply(call, Ok(value));
}

/// A wait's answer as the voice reads it.
fn answered(said: &pai_msgs::known::KnownAnswer) -> serde_json::Value {
    serde_json::to_value(said).unwrap_or_else(|_| serde_json::json!({"error": "not_understood"}))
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
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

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

    /// A bus root of the test's own, short enough for a socket's whole path on a Mac.
    fn bus_root() -> PathBuf {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "lsw{}_{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    /// The recognition's turns run here, the look giving the print of `seed`, until `asked` (on its own thread) is done.
    fn turned<T>(recognition: &mut Recognition, seed: f32, asked: std::thread::JoinHandle<T>) -> T {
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
            if asked.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        asked.join().unwrap()
    }

    /// Asks as the voice asks, on the bus's `eyes/who` (`pai_ipc::eyes_who::ask`), the recognition's turns running here.
    fn ask(recognition: &mut Recognition, root: &Path, line: &str, seed: f32) -> String {
        let (root, body) = (
            root.to_owned(),
            serde_json::from_str::<serde_json::Value>(line).unwrap(),
        );
        let client = std::thread::spawn(move || {
            pai_ipc::eyes_who::ask(&root, "voice", &body, Duration::from_secs(5)).map_or_else(
                |error| format!("error {error}"),
                |answer| answer.to_string(),
            )
        });
        turned(recognition, seed, client)
    }

    /// On every computer the simulator runs on, a Mac too (where the bus takes the developer's own process by its reply socket,
    /// `pai_bus::service::GUESSES_SAME_USER_CALLERS`): the voice's asks and its wait on who is known reach the stand-in, so the voice
    /// knows a face remembered there.
    #[test]
    fn a_face_asked_to_be_remembered_is_known_again_and_forgotten_on_one_command() {
        let (dir, root) = (lamp("round"), bus_root());
        let mut recognition = Recognition::open(&dir, &root).unwrap();
        let said = ask(&mut recognition, &root, r#"{"remember":"Ada"}"#, 0.37);
        assert!(said.contains(r#""remembered":"Ada""#), "{said}");
        let who: serde_json::Value =
            serde_json::from_str(&ask(&mut recognition, &root, r#"{"who":true}"#, 0.37)).unwrap();
        assert_eq!(who["who"], "Ada");
        assert!(who["likeness"].as_f64().unwrap() > 0.99);
        // Asked as the voice asks it, never written to a file (#10152).
        let known = pai_msgs::known::known_answer(&ask(
            &mut recognition,
            &root,
            pai_msgs::known::KNOWN_ASK,
            0.37,
        ))
        .expect("an answer");
        assert_eq!(known.name.as_deref(), Some("Ada"));
        assert!(!folder(&dir).join("known").exists());
        // Waited for as the voice waits (`eyes/known`): the answer at once for a first wait.
        let waiting = root.clone();
        let first = turned(
            &mut recognition,
            0.37,
            std::thread::spawn(move || {
                pai_ipc::eyes_who::wait(&waiting, "voice", None, Duration::from_secs(5)).unwrap()
            }),
        );
        let first = pai_msgs::known::known_answer(&first.to_string()).expect("an answer");
        assert_eq!(first.name.as_deref(), Some("Ada"));
        // Somebody else's print is nobody, and the next wait hears the let-go.
        assert_eq!(
            ask(&mut recognition, &root, r#"{"who":true}"#, 2.9),
            r#"{"who":null}"#
        );
        let waiting = root.clone();
        let rev = first.rev;
        let next = turned(
            &mut recognition,
            2.9,
            std::thread::spawn(move || {
                pai_ipc::eyes_who::wait(&waiting, "voice", rev, Duration::from_secs(5)).unwrap()
            }),
        );
        assert!(
            pai_msgs::known::known_answer(&next.to_string())
                .expect("an answer")
                .name
                .is_none(),
            "{next}"
        );
        assert_eq!(
            ask(&mut recognition, &root, r#"{"list":true}"#, 2.9),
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
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_name_that_is_not_one_and_a_busy_lamp_are_refused_and_the_products_other_asks_are_not_here()
    {
        let (dir, root) = (lamp("refused"), bus_root());
        let mut recognition = Recognition::open(&dir, &root).unwrap();
        assert!(
            ask(&mut recognition, &root, r#"{"remember":"1234!!"}"#, 0.5).contains("not_a_name")
        );
        assert!(
            ask(&mut recognition, &root, r#"{"photo_here":true}"#, 0.5)
                .contains("not_in_the_simulator")
        );
        assert!(ask(&mut recognition, &root, r#"{"forget":"Nobody"}"#, 0.5).contains("not_known"));
        // A wait is `eyes/known`'s alone, as on a lamp.
        assert!(
            ask(&mut recognition, &root, r#"{"known_wait":null}"#, 0.5).contains("not_understood")
        );
        let _ = std::fs::remove_dir_all(root);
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
        let (dir, root) = (lamp("shut"), bus_root());
        let mut recognition = Recognition::open(&dir, &root).unwrap();
        let asking = root.clone();
        let client = std::thread::spawn(move || {
            pai_ipc::eyes_who::ask(
                &asking,
                "voice",
                &serde_json::json!({"remember": "Ada"}),
                Duration::from_secs(5),
            )
            .map_or_else(
                |error| format!("error {error}"),
                |answer| answer.to_string(),
            )
        });
        for _ in 0..400 {
            recognition.turn(None, false);
            if client.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(client.join().unwrap().contains("eyes_shut"));
        let _ = std::fs::remove_dir_all(root);
    }
}
