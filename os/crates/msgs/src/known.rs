//! The memory's id for a person the eyes know, and the eyes' answer that
//! carries it (#2176, `docs/memory.md` "Each person's own"). One copy,
//! read by the eyes that answer, the voice that keys memory on it, the
//! skills that read the name, and the cloud that checks a yes to being
//! named.
//!
//! With [`ENVIRONMENT`] on, each remembered person keeps one id from the
//! first time they are remembered, through every later remembering and a
//! rename, and the eyes give it beside the name ([`KnownAnswer::id`]). Off,
//! there is the name alone, as before, and memory's id is [`person_id`] of
//! the name.
//!
//! Who is at the lamp is an ask of the eyes, never a file (the PM's
//! ruling on the topic rule, #10152, Queue c7688637392: "`known` does not
//! become a topic. A name does not go in front of every reader. It becomes
//! an ask on the who service"): [`KNOWN_ASK`], answered [`KnownAnswer`], to
//! the voice and the skills alone, and [`tellable_ask`], answered
//! [`TellableAnswer`], a yes or no and no name, to the cloud alone
//! (`pai_eyes::who_callers`). The skills and the cloud ask on the bus
//! ([`WHO_SERVICE`], the skills' waits on [`KNOWN_SERVICE`]); the voice on
//! the eyes' who socket (`pai-eyes --who-socket`, `/run/pai-eyes/who.sock`).

/// How often the eyes ask whose the near face is (`pai-eyes`'
/// `who::RECOGNISE_EVERY`): a print takes a tenth of a second or more on
/// the lamp. Each check rewrites or renews the one known.
pub const RECOGNISE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// The one known and their face count while they are this fresh: two
/// checks of the eyes, so a check late by a slow look never lets a face
/// still in view go (#7146: on lamp-52e6 a face 3.01 s old, still in view,
/// was refused by the voice's own 3 s). One bound for the eyes and the
/// voice, so the two can't drift apart.
pub const FRESH: std::time::Duration = RECOGNISE_EVERY.saturating_mul(2);

/// The ask for the one known at the lamp, one line: a call's body on the
/// bus's [`WHO_SERVICE`], or a line on the eyes' who socket.
pub const KNOWN_ASK: &str = r#"{"known":true}"#;

/// The subscription to the one known on the eyes' who socket, one line: the
/// eyes keep the connection, send [`KnownAnswer`] at once, then a new one
/// at once whenever who is known changes or is renewed, and at least every
/// [`SUBSCRIBE_HEARTBEAT`] (#10152). Taken from the callers that may ask
/// [`KNOWN_ASK`], answered to each as that ask is.
pub const KNOWN_SUBSCRIBE: &str = r#"{"known_subscribe":true}"#;

/// The eyes' who service on the bus (`eyes/who`, a private service,
/// `docs/eyes.md` "Who may ask"; #10152): each who socket line is a call's
/// body there, answered as on the socket, from the callers the eyes take
/// each from, as the kernel names them.
pub const WHO_SERVICE: &str = "eyes/who";
/// [`WHO_SERVICE`]'s type stem: `pai_msgs/EyesWhoRequest` and `...Reply`.
pub const WHO_TYPE: &str = "pai_msgs/EyesWho";
/// The eyes' who service while they record an identity session
/// (`tools/vision-session.sh`, `docs/vision-eval.md`): served in place of
/// [`WHO_SERVICE`], so no part that asks the lamp's own eyes who is known
/// is told a participant's name, as the session's own who socket keeps
/// them from the socket's callers.
pub const EVAL_WHO_SERVICE: &str = "eyes/eval_who";
/// Which of the two the eyes serve: unset is [`WHO_SERVICE`]; the session's
/// drop-in gives [`EVAL_WHO_SERVICE`]; anything else is refused at start.
pub const WHO_SERVICE_ENVIRONMENT: &str = "PAI_EYES_WHO_SERVICE";

/// The eyes' service for the waits for who is known (`eyes/known`, a
/// private service; #10152): [`KNOWN_WAIT`] calls alone, apart from
/// [`WHO_SERVICE`], so a part's asks never wait behind its own wait (the
/// bus gives a process one reply socket for each service). A recording
/// session's eyes do not serve it.
pub const KNOWN_SERVICE: &str = "eyes/known";
/// [`KNOWN_SERVICE`]'s type stem: `pai_msgs/EyesKnownRequest` and `...Reply`.
pub const KNOWN_TYPE: &str = "pai_msgs/EyesKnown";

/// The eyes' service for a face from the app's photo (`eyes/photo`, a
/// private service; #10152, in place of the shared photo folder and
/// `{"remember":NAME,"photo":FILE}`): pai-cloud sends the photo's bytes in
/// parts, `{"part":{"at":N,"of":TOTAL,"data":BASE64}}` in order from 0, each
/// answered `{"have":BYTES}`, then `{"remember":NAME}`, answered as a
/// remembering from a photo is; `{"cancel":true}` drops a half-sent photo.
/// Taken from `pai-cloud.service` as `pai` alone. One photo at a time,
/// held in the eyes' memory only, until the remember is answered.
pub const PHOTO_SERVICE: &str = "eyes/photo";
/// [`PHOTO_SERVICE`]'s type stem: `pai_msgs/EyesPhotoRequest` and `...Reply`.
pub const PHOTO_TYPE: &str = "pai_msgs/EyesPhoto";
/// The most of a photo's bytes in one part: its base64 (48 KiB) well inside
/// one bus datagram (60,000 bytes).
pub const PHOTO_PART_BYTES: usize = 36 * 1024;
/// The largest photo taken: 8 MiB, as the app may send.
pub const PHOTO_MOST_BYTES: usize = 8 << 20;
/// A half-sent photo is dropped this long after its last part.
pub const PHOTO_HALF_SENT_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// The wait for who is known on [`KNOWN_SERVICE`], the subscription's form on
/// the bus: `{"known_wait":REV}` is answered [`KnownAnswer`] with its
/// [`KnownAnswer::rev`] as soon as the eyes' count of changes and renewals is
/// not `REV` (at once for `null`, or a count the eyes no longer have), and
/// otherwise at the next [`SUBSCRIBE_HEARTBEAT`]. A reader asks again with
/// the count it was given, so it hears each change at the turn of the eyes'
/// loop that made it, as a subscription did. Taken from the callers that may
/// subscribe, each within its share.
pub const KNOWN_WAIT: &str = "known_wait";

/// The longest a reader waits for one [`KNOWN_WAIT`]'s answer: past the
/// eyes' heartbeat, so eyes that stopped read as nobody within it.
pub const WAIT_WITHIN: std::time::Duration =
    SUBSCRIBE_HEARTBEAT.saturating_add(std::time::Duration::from_millis(500));

/// The body of a [`KNOWN_WAIT`] call after `rev` (`None`: the first).
pub fn known_wait(rev: Option<u64>) -> serde_json::Value {
    serde_json::json!({ KNOWN_WAIT: rev })
}

/// The longest the eyes leave a subscriber without an answer: the same
/// answer again, aged, when nothing changed, so a reader tells eyes that
/// are there from eyes that stopped.
pub const SUBSCRIBE_HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(1);

/// How long a subscriber waits for the next answer before it takes the
/// eyes for gone and reads nobody: three heartbeats, for a pass of the
/// eyes' loop slowed by a look.
pub const SUBSCRIBE_SILENT: std::time::Duration = SUBSCRIBE_HEARTBEAT.saturating_mul(3);

/// The most names a yes to being named is checked for at once
/// ([`tellable_ask`]): the eyes keep twenty people.
pub const MOST_TELLABLE: usize = 20;

/// The eyes' answer to [`KNOWN_ASK`]: what their `known` file and its
/// siblings beside it said, as one answer read at once (#10152). Each age
/// is how long ago the eyes wrote or renewed that part, as they answered:
/// a reader keeps its own bounds on it ([`FRESH`]; the voice's 8 s
/// `known_lately`). The eyes keep their own state only; nothing here is
/// kept on disk.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownAnswer {
    /// The name of the one known at the lamp, `None` when nobody is (the
    /// old `known` file's first line). Held unsure, it is `None` and the
    /// name is in [`Self::unsure`] instead, so no reader of the name sees
    /// the one held.
    #[serde(default)]
    pub name: Option<String>,
    /// Their memory id (`PAI_MEMORY_STABLE_ID=on` in the eyes), with the
    /// name only.
    #[serde(default)]
    pub id: Option<String>,
    /// Their face's passing id (`humans/faces/tracked`'s `f3`) while
    /// speaking is judged, with the name only (the old `known-face`).
    #[serde(default)]
    pub face: Option<String>,
    /// The name is kept by a hold, not matched (`PAI_FACE_STICKY`; the
    /// old `known-held` mark, fresh).
    #[serde(default)]
    pub held: bool,
    /// The one known held unsure, with no print read as theirs since a gap
    /// (`PAI_FACE_KNOWN_UNSURE`, #5738; the old `known-unsure`): to the
    /// voice alone.
    #[serde(default)]
    pub unsure: Option<KnownUnsure>,
    /// The required-face v2 recognition record (the old
    /// `known-required-face-v2`), to the voice alone, for its required-face
    /// walk; the eyes give none since their required-face trial was removed.
    #[serde(default)]
    pub v2: Option<KnownV2>,
    /// How long ago the name was written or renewed, with the name only.
    #[serde(default)]
    pub age_ms: Option<u64>,
    /// When who is known last changed (the name, id, face, hold or the one
    /// held unsure, not a renewal), in µs on the host's monotonic clock
    /// (`pai_ipc::monotonic_us`): so a subscriber can say how late it heard
    /// a change, numbers only. To the voice alone.
    #[serde(default)]
    pub changed_us: Option<u64>,
    /// Counts each change of the names of those who said yes to being
    /// named (the old `tellable` file's modified time, #4493): a change is
    /// a change of who said yes, never the names themselves. Every answer
    /// has it, so an error line is never read as nobody known.
    pub names_rev: u64,
    /// The eyes' count of changes and renewals of who is known as they
    /// answered a [`KNOWN_WAIT`], for the next wait; none on any other ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<u64>,
}

/// [`KnownAnswer::unsure`]: the one held unsure, and how long ago the hold
/// was renewed.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownUnsure {
    pub name: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub face: Option<String>,
    pub age_ms: u64,
}

/// [`KnownAnswer::v2`]: the record, and how long ago the eyes last wrote it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownV2 {
    pub observation: crate::required_face::KnownObservation,
    pub age_ms: u64,
}

impl KnownAnswer {
    /// The answer as the skills are given it: the name, its id and its age
    /// alone, as they read the known answer (#10152): never the face, the
    /// hold, the one held unsure or the v2 record.
    pub fn for_skills(self) -> Self {
        Self {
            name: self.name,
            id: self.id,
            age_ms: self.age_ms,
            names_rev: self.names_rev,
            rev: self.rev,
            ..Self::default()
        }
    }
}

/// The eyes' answer line to [`KNOWN_ASK`], if it is one: an error line (old
/// eyes that do not know the ask, a refusal) or anything else is `None`,
/// never an answer of nobody known.
pub fn known_answer(line: &str) -> Option<KnownAnswer> {
    let value: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if value.get("error").is_some() {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// The ask whether each of `named`, [`person_id`]s, is still someone who
/// said yes to being named (#2562), one line: `{"tellable_check":[ids]}`.
pub fn tellable_ask(named: &[String]) -> String {
    serde_json::json!({ "tellable_check": named }).to_string()
}

/// The eyes' answer to [`tellable_ask`]: a yes or no, and no name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TellableAnswer {
    pub tellable: bool,
}

/// The eyes' answer line to [`tellable_ask`]: `true` only for a yes; an
/// error line, a refusal or anything else is no, so a name is never said
/// that can't be checked.
pub fn tellable_answer(line: &str) -> bool {
    serde_json::from_str::<TellableAnswer>(line.trim()).is_ok_and(|answer| answer.tellable)
}

/// Whether each of `named`, [`person_id`]s, is the id of one of `names`,
/// the names of those who said yes (the eyes' check of [`tellable_ask`]).
/// No ids, or more than [`MOST_TELLABLE`]: not, so a name is never said
/// that can't be checked.
pub fn tellable_among(names: &[String], named: &[String]) -> bool {
    if named.is_empty() || named.len() > MOST_TELLABLE {
        return false;
    }
    let yes: Vec<String> = names.iter().map(|name| person_id(name)).collect();
    named.iter().all(|id| yes.contains(id))
}

/// Where the stable id is switched on, for the eyes and the voice alike.
/// `on` only.
pub const ENVIRONMENT: &str = "PAI_MEMORY_STABLE_ID";

/// Whether the stable id is on.
pub fn stable_ids() -> bool {
    pai_env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// The memory's person id for a name: `p-` and the first 16 hex digits of
/// SHA-256 of the trimmed, lower-cased name. It fits the memory's
/// `[a-z0-9_-]{1,32}`, and no name is ever in a path or a log line. With
/// the stable id, the id a person is first given, and the id of anyone
/// remembered before it was on, so nobody's memory moves.
pub fn person_id(name: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(name.trim().to_lowercase().as_bytes());
    digest[..8]
        .iter()
        .fold(String::from("p-"), |id, byte| id + &format!("{byte:02x}"))
}

/// The `speakers` row a guest's room line carries (#8639, the voice's
/// `PAI_MEMORY_GUEST_MARKED`): judged at the line's end, the known
/// person's own face in the eyes' looks through the line and a face not
/// theirs seen speaking it (the voice's `second_provider::guest_seen`).
/// Never a [`person_id`] ([`is_person_id`] refuses it), so it never mixes
/// with a known speaker, and `forget_said` never takes it.
pub const GUEST_SPEAKER: &str = "guest";

/// The `category` of an exchange that is the lamp's news of what became of
/// work the person handed to their agent (#10672): said only, its `heard`
/// empty. The voice sends it on `append_linked`; the memory's night reads
/// such a line in a known person's own scope (pai-memory's
/// `nightly::NIGHT_READS`), given only its tasks' asks and how each ended,
/// never the line.
pub const AGENT_TASK: &str = "agent_task";

/// Whether `id` is one the eyes give: [`person_id`]'s shape, or it with a
/// `-` and up to three digits, given when that id is already another's.
pub fn is_person_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("p-") else {
        return false;
    };
    let (hex, suffix) = rest.split_at_checked(16).unwrap_or((rest, ""));
    hex.len() == 16
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && (suffix.is_empty()
            || suffix.strip_prefix('-').is_some_and(|digits| {
                (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
            }))
}

/// `base`, or, when another already has it, `base` with the lowest `-N`
/// (from 2) nobody has: two people never share one id.
pub fn unique_id(base: &str, taken: &[&str]) -> String {
    if !taken.contains(&base) {
        return base.to_owned();
    }
    (2..1000)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken.contains(&id.as_str()))
        .unwrap_or_else(|| base.to_owned())
}

/// One known person's text, the name and the id on the line after it when
/// there is one: the form the eyes' `known` file had, kept by the voice as
/// the mark a change of whom the eyes name is read by
/// (`known_faces::KnownMark`, #2807).
pub fn known_text(name: &str, id: Option<&str>) -> String {
    match id {
        Some(id) => format!("{name}\n{id}"),
        None => name.to_owned(),
    }
}

/// The name and, when there is one, the id in [`known_text`]'s form: the
/// first line is the name, trimmed; a second line, if any, must be an id
/// ([`is_person_id`]), else nothing is read. No name, or a third line, is
/// nothing.
pub fn read_known(text: &str) -> Option<(&str, Option<&str>)> {
    let mut lines = text.trim_end().lines();
    let name = lines.next()?.trim();
    let id = match lines.next() {
        None => None,
        Some(line) => {
            let id = line.trim();
            if !is_person_id(id) {
                return None;
            }
            Some(id)
        }
    };
    (!name.is_empty() && lines.next().is_none()).then_some((name, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2562: a named text is sent named only while every one named is
    /// still among those who said yes; none, too many, or one taken back:
    /// not.
    #[test]
    fn tellable_is_every_one_named_now_and_nothing_unverifiable() {
        let names = vec!["Minh".to_owned(), "Lan".to_owned()];
        let ids = [person_id("Minh"), person_id("Lan")];
        assert!(tellable_among(&names, &ids));
        assert!(tellable_among(&names, &ids[..1]));
        assert!(!tellable_among(&names, &[]), "nobody named");
        assert!(!tellable_among(&[], &ids), "nobody said yes");
        assert!(!tellable_among(&names[..1], &ids), "one took it back");
        let many = vec![person_id("Minh"); MOST_TELLABLE + 1];
        assert!(!tellable_among(&names, &many), "past the bound");
        assert_eq!(
            tellable_ask(&ids[..1]),
            format!(r#"{{"tellable_check":["{}"]}}"#, ids[0])
        );
        assert!(tellable_answer(r#"{"tellable":true}"#));
        assert!(!tellable_answer(r#"{"tellable":false}"#));
        assert!(!tellable_answer(r#"{"error":"authority"}"#));
        assert!(!tellable_answer(r#"{"error":"not_understood"}"#));
        assert!(!tellable_answer(""));
    }

    /// An answer is one with its names' count; an error line from old eyes
    /// or a refusal is no answer, never nobody known; a field the reader
    /// does not know is passed over (docs/updates.md).
    #[test]
    fn a_known_answer_is_one_and_an_error_is_none() {
        let line = r#"{"name":"Minh","id":null,"face":"f3","held":false,"unsure":null,"v2":null,"age_ms":120,"names_rev":2}"#;
        let answer = known_answer(line).expect("an answer");
        assert_eq!(answer.name.as_deref(), Some("Minh"));
        assert_eq!(answer.face.as_deref(), Some("f3"));
        assert_eq!((answer.age_ms, answer.names_rev), (Some(120), 2));
        assert_eq!(
            known_answer(&serde_json::to_string(&answer).unwrap()),
            Some(answer.clone())
        );
        let nobody = known_answer(r#"{"names_rev":0}"#).expect("nobody known");
        assert_eq!(nobody, KnownAnswer::default());
        assert!(known_answer(r#"{"names_rev":1,"later":true}"#).is_some());
        for not in [
            r#"{"error":"not_understood"}"#,
            r#"{"error":"authority"}"#,
            r#"{"name":"Minh"}"#,
            r#"{"who":"Minh"}"#,
            "",
            "null",
        ] {
            assert_eq!(known_answer(not), None, "{not}");
        }
        let skills = answer.for_skills();
        assert_eq!(skills.face, None);
        assert_eq!(skills.name.as_deref(), Some("Minh"));
    }

    #[test]
    fn a_person_id_is_their_name_hashed_as_the_voice_and_cloud_always_made_it() {
        // SHA-256 of "minh" begins be9688998f085098.
        assert_eq!(person_id("Minh"), "p-be9688998f085098");
        assert_eq!(person_id("Lan"), "p-094a367b026246fb");
        assert_eq!(person_id(" MINH "), person_id("minh"));
        assert!(is_person_id(&person_id("Nguyễn Văn A")));
    }

    #[test]
    fn only_the_ids_the_eyes_give_are_ids() {
        assert!(is_person_id("p-be9688998f085098"));
        assert!(is_person_id("p-be9688998f085098-2"));
        assert!(is_person_id("p-be9688998f085098-999"));
        for not in [
            "",
            "p-",
            "be9688998f085098",
            "p-be9688998f08509",
            "p-BE9688998F085098",
            "p-be9688998f085098-",
            "p-be9688998f085098-1000",
            "p-be9688998f085098x",
            "p-../../etc/passwd00",
            "r-be9688998f085098",
        ] {
            assert!(!is_person_id(not), "{not}");
        }
    }

    #[test]
    fn two_people_never_share_one_id() {
        let minh = person_id("Minh");
        assert_eq!(unique_id(&minh, &[]), minh);
        assert_eq!(unique_id(&minh, &["p-0000000000000000"]), minh);
        assert_eq!(unique_id(&minh, &[&minh]), format!("{minh}-2"));
        let two = format!("{minh}-2");
        assert_eq!(unique_id(&minh, &[&minh, &two]), format!("{minh}-3"));
        assert!(is_person_id(&unique_id(&minh, &[&minh])));
    }

    #[test]
    fn the_known_text_is_the_name_alone_or_the_name_then_the_id() {
        let id = person_id("Minh");
        assert_eq!(known_text("Sam", None), "Sam");
        assert_eq!(known_text("Sam", Some(&id)), format!("Sam\n{id}"));
        assert_eq!(read_known("Sam\n"), Some(("Sam", None)));
        assert_eq!(
            read_known(&format!("Sam\n{id}\n")),
            Some(("Sam", Some(id.as_str())))
        );
        assert_eq!(read_known("Nguyễn Văn A\n"), Some(("Nguyễn Văn A", None)));
        assert_eq!(read_known("\n"), None);
        assert_eq!(
            read_known("Sam\nBeta\n"),
            None,
            "a second name is not an id"
        );
        assert_eq!(
            read_known(&format!("Sam\n{id}\n{id}\n")),
            None,
            "three lines"
        );
        assert_eq!(read_known(&format!("\n{id}\n")), None, "no name");
    }
}
