//! A skill's short line for the person's phone, which no text asked for
//! (`messages/out`, `docs/messages.md`, "Unasked texts"): guard mode's
//! "Someone was at your desk at 14:31, for about 2 minutes." With
//! `PAI_MESSAGES=on`, or `PAI_SKILL_MESSAGES=on` ([`ENVIRONMENT`], #1685)
//! which carries these lines and nothing else of the texts', `pai-cloud` takes each piece off the bus and sends
//! it up as V1's `chat.event` with no run, a `task_news` event, as the
//! voice's unasked task news goes (`crate::chat`): the skill's text only,
//! nothing added. The backend keeps it for the owner and pushes it to their
//! phones.
//!
//! Only `pai-skills`' lines are taken ([`SKILLS`], its publisher name):
//! a line another publisher puts on the topic, a test tool, a `pai-bus`
//! publish from a shell or a part that writes it later, never reaches the
//! phone, and the journal names that publisher once.
//!
//! Bounded on the lamp's side as well as the skill's: at most [`PER_HOUR`]
//! pieces are taken in any hour, the backend's own push limit, and a newer
//! one past it is dropped. Pieces keep their order, and one heard again
//! (the same publisher, boot and `seq`) is dropped. While the broker is away at
//! most [`KEPT_OFFLINE`] wait in memory, the oldest dropped first, and go
//! on reconnect; a restart of `pai-cloud` loses them.
//!
//! A named text (older senders, #2562) is sent
//! named only when it can go at once, with the broker there, and the eyes,
//! asked just then on their who socket (`{"tellable_check":[ids]}`,
//! [`still_tellable`], [`Outbox::due_checked`]; #10152: no longer a file),
//! say each one it names still said yes: a text that waited on the bus
//! while a yes was taken back goes unnamed, and so does one the eyes don't
//! answer in time, refuse, or can't be reached for. Held
//! instead, because the broker is away or the send failed or was lost
//! before its ack, it holds its `unnamed` words in place of its text: a held
//! or retried text never names anyone. The journal says so once each time
//! ([`HELD_UNNAMED`], [`NOT_CONFIRMED`]).
use pai_msgs::MessageOut;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::Duration;

/// `pai-skills`' publisher name (`pai-skills`' `publisher_declared(..,
/// "skills")`): anything else on `messages/out` is not a skill's.
pub const SKILLS: &str = "skills";
/// Where `pai-cloud` reads whether skills' lines go up on their own
/// (#1685): with `on`, only these lines, and not texts from the app, their
/// answers or the voice's task news, which stay behind `PAI_MESSAGES`
/// (`crate::chat::ENVIRONMENT`).
pub const ENVIRONMENT: &str = "PAI_SKILL_MESSAGES";

/// Whether the environment carries skills' lines on their own: `on` only.
pub fn on_from_environment() -> bool {
    on_from(pai_env::var(ENVIRONMENT).ok().as_deref())
}

/// Whether `value`, the switch as set or not, carries skills' lines:
/// exactly `on`, nothing else.
pub fn on_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The longest pai-cloud waits for the eyes' word on a named text, as it
/// goes on the broker's loop: connecting, writing and reading together, as
/// pai-skills waits for them. The eyes answer between their camera looks.
pub const TELLABLE_WITHIN: Duration = pai_skills::known::ANSWER_WITHIN;

/// Whether each of `named`, person ids, still said yes to being named, as
/// the eyes at `socket` say now on their who socket
/// (`{"tellable_check":[ids]}`, #2562, #10152), one ask within
/// [`TELLABLE_WITHIN`]; and how they answered, a word for the journal,
/// never a name. No socket, no answer in time, a refusal, eyes too old to
/// know the ask, or anything but their yes: no, and the text goes as its
/// unnamed words.
pub fn still_tellable(socket: Option<&Path>, named: &[String]) -> (bool, &'static str) {
    let Some(socket) = socket else {
        return (false, "not given");
    };
    match pai_skills::known::tellable_now(socket, named, TELLABLE_WITHIN) {
        Ok(yes) => (yes, "answering"),
        Err(how) => (false, how.said()),
    }
}
/// The most other publishers the journal names, once each.
const REFUSED_NAMED: usize = 8;

/// The most pieces taken in any hour: the backend pushes at most 6 a lamp
/// an hour (#1722), and guard mode sends at most one every 10 minutes.
pub const PER_HOUR: usize = 6;
/// The most pieces kept while the broker is away.
pub const KEPT_OFFLINE: usize = 4;
/// An hour, in ms.
const HOUR_MS: u64 = 3_600_000;
/// The journal's line when a named text is held as its unnamed words.
pub const HELD_UNNAMED: &str = "a named text held as unnamed: the broker was away";
/// The journal's line when a named text goes as its unnamed words because
/// a publish of pai-cloud's own was still not acknowledged as it was
/// handed to the client: the client may hold it behind that one (a broker's
/// receive maximum) past the eyes' word, so it never waits there named
/// (#2562, the reviewer's correction read on #2769).
pub const UNACKED_AHEAD: &str =
    "a named text sent unnamed: an earlier send was still unacknowledged";
/// The journal's line when a named text goes as its unnamed words because
/// the eyes no longer say, or can't be read to say, each one named said yes.
pub const NOT_CONFIRMED: &str =
    "a named text sent as unnamed: the eyes did not confirm each yes as it went";

/// One piece to send: the skill it came from, for the journal, and the
/// `chat.event`'s `data`, made once when it was taken, so a piece sent
/// again after a reconnect keeps its event's `id` and `time`, which the
/// backend reads as the news' own id.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub skill: String,
    pub data: Value,
    /// A named text's words with no name (`MessageOut::unnamed`): put in
    /// `data` in place of the text when the piece is held (#2562).
    pub unnamed: Option<String>,
    /// Who it names, as person ids (`MessageOut::named`), checked with the
    /// eyes as it goes ([`still_tellable`]).
    pub named: Vec<String>,
}

impl Piece {
    /// Held: a named piece's text becomes its unnamed words, its event's
    /// `id` and `time` kept. Whether it named anyone. Also as it is handed
    /// to the client behind a publish of pai-cloud's not yet acknowledged
    /// ([`UNACKED_AHEAD`]).
    pub fn hold(&mut self) -> bool {
        let Some(unnamed) = self.unnamed.take() else {
            return false;
        };
        self.named.clear();
        crate::chat::retell(&mut self.data, &unnamed);
        true
    }
}

/// What was heard on `messages/out`: the pieces to send now, and the
/// journal's lines about those not sent.
#[derive(Debug, Default)]
pub struct Heard {
    pub due: Vec<Piece>,
    pub lines: Vec<String>,
}

/// What became of a piece heard on `messages/out`.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    Kept,
    /// Not `pai-skills`' ([`SKILLS`]): the publisher's name the first
    /// time it is refused, for the journal, and `None` after.
    NotSkills(Option<String>),
    /// Heard before: the same publisher and boot, a `seq` not past its
    /// last.
    Again,
    /// Past [`PER_HOUR`].
    OverTheCap,
    /// Not a skill's short line.
    Invalid,
}

/// The pieces waiting to go, and what bounds them.
#[derive(Debug, Default)]
pub struct Outbox {
    waiting: VecDeque<Piece>,
    /// When each piece in the last hour was taken, in ms.
    taken_ms: VecDeque<u64>,
    /// Each publisher's last `seq`, by its name and boot.
    last: HashMap<(String, String), u64>,
    /// Other publishers refused and named in the journal, at most
    /// [`REFUSED_NAMED`].
    refused: HashSet<String>,
    /// Pieces the broker has acknowledged since the start.
    sent: u64,
    /// A named piece was held as unnamed since the journal last said so.
    held_named: bool,
    /// A named piece went unnamed, a yes not confirmed, since last said.
    not_confirmed: bool,
}

impl Outbox {
    /// Takes `out`, from `source`'s `boot` as `seq`, at `now_ms`, its
    /// event made by `event`.
    pub fn take(
        &mut self,
        (source, boot, seq): (&str, &str, u64),
        out: &MessageOut,
        now_ms: u64,
        event: impl FnOnce(&str) -> Value,
    ) -> Taken {
        if source != SKILLS {
            let first =
                self.refused.len() < REFUSED_NAMED && self.refused.insert(source.to_owned());
            return Taken::NotSkills(first.then(|| name_of(source)));
        }
        if out.check().is_err() {
            return Taken::Invalid;
        }
        let key = (source.to_owned(), boot.to_owned());
        if self.last.get(&key).is_some_and(|last| seq <= *last) {
            return Taken::Again;
        }
        self.last.insert(key, seq);
        while self
            .taken_ms
            .front()
            .is_some_and(|at| now_ms.saturating_sub(*at) >= HOUR_MS)
        {
            self.taken_ms.pop_front();
        }
        if self.taken_ms.len() >= PER_HOUR {
            return Taken::OverTheCap;
        }
        self.taken_ms.push_back(now_ms);
        self.waiting.push_back(Piece {
            skill: skill_of(&out.from),
            data: event(&out.text),
            unnamed: out.unnamed.clone(),
            named: out.named.clone(),
        });
        self.trim();
        Taken::Kept
    }

    /// The pieces to send now, oldest first, none named (#2562): with
    /// nobody to confirm a yes, a named piece goes as its unnamed words.
    pub fn due(&mut self) -> Vec<Piece> {
        self.due_checked(|_| false)
    }

    /// The pieces to send now, oldest first: a named one as it is only if
    /// `still` says each one it names still said yes, asked now, as it goes
    /// ([`still_tellable`]); else as its unnamed words.
    pub fn due_checked(&mut self, still: impl Fn(&[String]) -> bool) -> Vec<Piece> {
        let mut due: Vec<Piece> = self.waiting.drain(..).collect();
        for piece in &mut due {
            if piece.unnamed.is_some() && !still(&piece.named) {
                self.not_confirmed |= piece.hold();
            }
        }
        due
    }

    /// Pieces not sent, or lost before the broker's ack, waiting again
    /// before any newer, in their order: held, so with no name (#2562).
    pub fn owe(&mut self, pieces: Vec<Piece>) {
        for mut piece in pieces.into_iter().rev() {
            self.held_named |= piece.hold();
            self.waiting.push_front(piece);
        }
        self.trim();
    }

    /// The broker is away: every piece waiting is held, a named one as its
    /// unnamed words (#2562).
    pub fn hold(&mut self) {
        for piece in &mut self.waiting {
            self.held_named |= piece.hold();
        }
    }

    /// [`HELD_UNNAMED`] and [`NOT_CONFIRMED`], once each, if a named piece
    /// was held, or went unnamed, since last asked.
    pub fn held_lines(&mut self) -> Vec<&'static str> {
        let held = std::mem::take(&mut self.held_named).then_some(HELD_UNNAMED);
        let unconfirmed = std::mem::take(&mut self.not_confirmed).then_some(NOT_CONFIRMED);
        held.into_iter().chain(unconfirmed).collect()
    }

    /// A piece the broker acknowledged: how many have been since the start.
    pub fn sent(&mut self) -> u64 {
        self.sent += 1;
        self.sent
    }

    /// The pieces waiting.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    fn trim(&mut self) {
        while self.waiting.len() > KEPT_OFFLINE {
            self.waiting.pop_front();
        }
    }
}

/// The skill a piece's `from` names, for the journal: `skill:` taken off,
/// and only a name's letters, digits, `-` and `_`, at most 64.
pub fn skill_of(from: &str) -> String {
    name_of(from.strip_prefix("skill:").unwrap_or(from))
}

/// Only a name's letters, digits, `-` and `_`, at most 64.
fn name_of(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect()
}

/// The journal's line for a piece sent: the skill and the count, never its
/// text.
pub fn sent_line(skill: &str, count: u64) -> String {
    format!("a text from the skill {skill} went to the phone ({count} since the start)")
}

/// The journal's line for a piece not sent, and why: never its text.
pub fn dropped_line(skill: &str, taken: &Taken) -> Option<String> {
    let why = match taken {
        Taken::Kept | Taken::Again | Taken::NotSkills(None) => return None,
        Taken::NotSkills(Some(source)) => {
            return Some(format!(
                "a text on messages/out from the publisher {source} wasn't sent to the phone: \
                 only pai-skills' are, and later ones from it aren't journalled"
            ));
        }
        Taken::OverTheCap => format!("more than {PER_HOUR} in an hour"),
        Taken::Invalid => "not a short line".to_owned(),
    };
    Some(format!(
        "a text from the skill {skill} wasn't sent to the phone: {why}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn guard(text: &str) -> MessageOut {
        MessageOut {
            from: "skill:guard-mode".into(),
            text: text.into(),
            unnamed: None,
            named: Vec::new(),
        }
    }

    fn event(text: &str) -> Value {
        json!({"event": {"type": "task_news", "id": "evt-1", "summary": text, "detail": {"message": text}}})
    }

    const NAMED: &str = "Minh came in at 18:10 and was here for about 2 minutes.";
    const UNNAMED: &str =
        "Someone you've introduced me to came in at 18:10 and was here for about 2 minutes.";

    fn named() -> MessageOut {
        MessageOut {
            unnamed: Some(UNNAMED.into()),
            named: vec![pai_msgs::known::person_id("Minh")],
            ..guard(NAMED)
        }
    }

    fn message(piece: &Piece) -> (&Value, &Value) {
        (
            &piece.data["event"]["summary"],
            &piece.data["event"]["detail"]["message"],
        )
    }

    /// #2562: a named text taken with the broker there goes at once, named,
    /// only while each yes is confirmed as it goes; unconfirmed, or held
    /// while the broker is away, or owed after a failed or lost send, it is
    /// its unnamed words, its event's id kept, and the journal says so once.
    #[test]
    fn a_named_text_goes_named_only_at_once_and_is_held_unnamed() {
        let mut outbox = Outbox::default();
        assert_eq!(
            outbox.take(("skills", "b1", 1), &named(), 0, event),
            Taken::Kept
        );
        let due = outbox.due_checked(|ids| ids == [pai_msgs::known::person_id("Minh")]);
        assert_eq!(message(&due[0]), (&json!(NAMED), &json!(NAMED)));
        assert!(outbox.held_lines().is_empty());
        // Lost before its ack: again, with no name.
        outbox.owe(due);
        assert_eq!(outbox.held_lines(), [HELD_UNNAMED]);
        assert!(outbox.held_lines().is_empty(), "once");
        let again = outbox.due_checked(|_| true);
        assert_eq!(message(&again[0]), (&json!(UNNAMED), &json!(UNNAMED)));
        assert_eq!(again[0].data["event"]["id"], "evt-1");
        assert_eq!((&again[0].unnamed, again[0].named.len()), (&None, 0));
        // Taken while the broker is away: held unnamed, sent so later.
        assert_eq!(
            outbox.take(("skills", "b1", 2), &named(), 1, event),
            Taken::Kept
        );
        assert_eq!(
            outbox.take(("skills", "b1", 3), &guard("Someone was here."), 2, event),
            Taken::Kept
        );
        outbox.hold();
        assert_eq!(outbox.held_lines(), [HELD_UNNAMED]);
        let later = outbox.due_checked(|_| true);
        assert_eq!(message(&later[0]), (&json!(UNNAMED), &json!(UNNAMED)));
        assert_eq!(
            later[1].data["event"]["detail"]["message"],
            "Someone was here."
        );
        // A yes no longer confirmed as it goes: unnamed, said once; and
        // `due` alone never names.
        for checked in [true, false] {
            outbox.take(
                ("skills", "b1", 4 + u64::from(!checked)),
                &named(),
                3,
                event,
            );
            let due = if checked {
                outbox.due_checked(|_| false)
            } else {
                outbox.due()
            };
            assert_eq!(message(&due[0]), (&json!(UNNAMED), &json!(UNNAMED)));
            assert_eq!(outbox.held_lines(), [NOT_CONFIRMED]);
        }
        // Nothing named held: no line.
        outbox.take(("skills", "b1", 9), &guard("Someone was here."), 3, event);
        outbox.hold();
        assert!(outbox.held_lines().is_empty());
    }

    fn take(outbox: &mut Outbox, seq: u64, text: &str, now_ms: u64) -> Taken {
        outbox.take(("skills", "b1", seq), &guard(text), now_ms, event)
    }

    #[test]
    fn pieces_keep_their_order_and_one_heard_again_is_dropped() {
        let mut outbox = Outbox::default();
        assert_eq!(take(&mut outbox, 1, "one", 0), Taken::Kept);
        assert_eq!(take(&mut outbox, 2, "two", 1), Taken::Kept);
        assert_eq!(take(&mut outbox, 2, "two", 2), Taken::Again);
        assert_eq!(take(&mut outbox, 1, "one", 3), Taken::Again);
        // A publisher begun again counts from 1 again.
        assert_eq!(
            outbox.take(("skills", "b2", 1), &guard("three"), 4, event),
            Taken::Kept
        );
        let due = outbox.due();
        let texts: Vec<_> = due
            .iter()
            .map(|piece| piece.data["event"]["detail"]["message"].clone())
            .collect();
        assert_eq!(texts, ["one", "two", "three"]);
        assert!(due.iter().all(|piece| piece.skill == "guard-mode"));
        assert!(outbox.due().is_empty());
        assert_eq!(
            take(&mut outbox, 9, "", 5),
            Taken::Invalid,
            "not a short line"
        );
    }

    #[test]
    fn only_lamp_skills_lines_are_taken_and_another_publisher_is_named_once() {
        let mut outbox = Outbox::default();
        let shell = |outbox: &mut Outbox, seq| {
            outbox.take(("lamp_bus_cli", "b9", seq), &guard("hello"), 0, event)
        };
        let first = shell(&mut outbox, 1);
        assert_eq!(first, Taken::NotSkills(Some("lamp_bus_cli".into())));
        assert_eq!(shell(&mut outbox, 2), Taken::NotSkills(None));
        let line = dropped_line("guard-mode", &first).unwrap();
        assert!(
            line.contains("lamp_bus_cli") && !line.contains("hello"),
            "{line}"
        );
        assert_eq!(dropped_line("guard-mode", &Taken::NotSkills(None)), None);
        // Only so many publishers are named.
        for n in 0..20 {
            let name = format!("tool_{n}");
            let taken = outbox.take((&name, "b1", 1), &guard("hello"), 0, event);
            assert_eq!(
                matches!(taken, Taken::NotSkills(Some(_))),
                n < REFUSED_NAMED - 1,
                "{name}"
            );
        }
        assert_eq!(outbox.waiting(), 0);
        assert_eq!(take(&mut outbox, 1, "one", 0), Taken::Kept);
    }

    #[test]
    fn at_most_six_are_taken_in_any_hour() {
        let mut outbox = Outbox::default();
        let minute = 60_000;
        for n in 0..PER_HOUR as u64 {
            assert_eq!(take(&mut outbox, n + 1, "visit", n * minute), Taken::Kept);
        }
        assert_eq!(
            take(&mut outbox, 7, "visit", 10 * minute),
            Taken::OverTheCap
        );
        assert_eq!(
            take(&mut outbox, 8, "visit", HOUR_MS - 1),
            Taken::OverTheCap
        );
        // An hour after the first, one more.
        assert_eq!(take(&mut outbox, 9, "visit", HOUR_MS), Taken::Kept);
        assert_eq!(
            take(&mut outbox, 10, "visit", HOUR_MS + 1),
            Taken::OverTheCap
        );
    }

    #[test]
    fn while_offline_the_newest_few_wait_in_order_and_owed_go_first() {
        let mut outbox = Outbox::default();
        for n in 1..=5 {
            take(&mut outbox, n, &format!("visit {n}"), n * 1_000);
        }
        assert_eq!(outbox.waiting(), KEPT_OFFLINE);
        let due = outbox.due();
        assert_eq!(due[0].data["event"]["detail"]["message"], "visit 2");
        // Lost before the ack: back before a newer one, as they were.
        take(&mut outbox, 6, "visit 6", 6_000);
        outbox.owe(due.clone());
        let again = outbox.due();
        assert_eq!(&again[..KEPT_OFFLINE - 1], &due[1..]);
        assert_eq!(
            again.last().unwrap().data["event"]["detail"]["message"],
            "visit 6"
        );
    }

    #[test]
    fn the_journals_lines_name_the_skill_and_never_the_text() {
        assert_eq!(
            sent_line("guard-mode", 3),
            "a text from the skill guard-mode went to the phone (3 since the start)"
        );
        let over = dropped_line("guard-mode", &Taken::OverTheCap).unwrap();
        assert!(over.contains("guard-mode") && over.contains("6 in an hour"));
        assert_eq!(dropped_line("guard-mode", &Taken::Kept), None);
        assert_eq!(dropped_line("guard-mode", &Taken::Again), None);
    }

    /// #1685: only exactly `on` carries skills' lines on their own.
    #[test]
    fn only_on_carries_skills_lines() {
        assert!(on_from(Some("on")));
        for value in [
            None,
            Some(""),
            Some("ON"),
            Some("On"),
            Some("1"),
            Some("true"),
            Some(" on"),
            Some("on "),
            Some("off"),
        ] {
            assert!(!on_from(value), "{value:?}");
        }
        assert_eq!(ENVIRONMENT, "PAI_SKILL_MESSAGES");
    }

    /// A stand-in for the eyes' who socket: each ask's line kept, and
    /// answered `answer(line)`; `None`, nothing said.
    fn eyes(
        answer: impl Fn(&str) -> Option<String> + Send + 'static,
    ) -> (
        tempfile::TempDir,
        std::path::PathBuf,
        std::sync::mpsc::Receiver<String>,
    ) {
        use std::io::{BufRead, BufReader, Write};
        // Short: a socket's whole path has to fit in 103 bytes.
        let dir = tempfile::Builder::new()
            .prefix("ey")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("who.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let (heard, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                let _ = heard.send(line.trim().to_owned());
                match answer(line.trim()) {
                    Some(reply) => {
                        let _ = writeln!(stream, "{reply}");
                    }
                    None => held.push(stream),
                }
            }
        });
        (dir, socket, asked)
    }

    /// #10152: a named text's yes is asked of the eyes' who socket, by the
    /// ids it names, one ask, never a name: their yes goes named; their no,
    /// a refusal, eyes too old to know the ask, no answer within the bound,
    /// no eyes or no socket given: unnamed.
    #[test]
    fn a_named_texts_yes_is_asked_of_the_eyes_and_anything_but_a_yes_is_no() {
        let ids = vec![
            pai_msgs::known::person_id("Minh"),
            pai_msgs::known::person_id("Lan"),
        ];
        let reply = std::sync::Arc::new(std::sync::Mutex::new(Some(
            r#"{"tellable":true}"#.to_owned(),
        )));
        let replied = std::sync::Arc::clone(&reply);
        let (_dir, socket, asked) = eyes(move |_| replied.lock().unwrap().clone());
        assert_eq!(still_tellable(Some(&socket), &ids), (true, "answering"));
        assert_eq!(
            asked.try_recv().unwrap(),
            pai_msgs::known::tellable_ask(&ids),
            "one ask, by id"
        );
        for (answer, how) in [
            (Some(r#"{"tellable":false}"#), "answering"),
            (
                Some(r#"{"error":"authority"}"#),
                "refusing the ask or too old to know it",
            ),
            (
                Some(r#"{"error":"not_understood"}"#),
                "refusing the ask or too old to know it",
            ),
            (Some("{}"), "refusing the ask or too old to know it"),
        ] {
            *reply.lock().unwrap() = answer.map(str::to_owned);
            assert_eq!(
                still_tellable(Some(&socket), &ids),
                (false, how),
                "{answer:?}"
            );
        }
        *reply.lock().unwrap() = None;
        let began = std::time::Instant::now();
        assert_eq!(still_tellable(Some(&socket), &ids), (false, "late"));
        assert!(began.elapsed() < TELLABLE_WITHIN + Duration::from_millis(500));
        let gone = socket.with_file_name("gone.sock");
        assert_eq!(still_tellable(Some(&gone), &ids), (false, "not reached"));
        assert_eq!(still_tellable(None, &ids), (false, "not given"));
        // Nothing an id: no, and nothing asked.
        while asked.try_recv().is_ok() {}
        *reply.lock().unwrap() = Some(r#"{"tellable":true}"#.to_owned());
        assert!(!still_tellable(Some(&socket), &["Minh".to_owned()]).0);
        assert!(!still_tellable(Some(&socket), &[]).0);
        assert!(asked.try_recv().is_err());
        // Through the outbox: the yes names, the no goes unnamed.
        let mut outbox = Outbox::default();
        for (seq, yes, words) in [(1, true, NAMED), (2, false, UNNAMED)] {
            *reply.lock().unwrap() = Some(json!({ "tellable": yes }).to_string());
            outbox.take(("skills", "b1", seq), &named(), seq, event);
            let due = outbox.due_checked(|named| still_tellable(Some(&socket), named).0);
            assert_eq!(due.len(), 1);
            assert_eq!(message(&due[0]), (&json!(words), &json!(words)), "{yes}");
        }
    }
}
