//! Tells the lamp's body what the lamp is doing: one small datagram, never
//! waited for. A body that is absent, slow or stopped changes nothing here,
//! and nothing comes back.
//!
//! The body is a separate process (`pai-body` in `pai-body`) that owns the
//! servo port. This side only names a mood and a voice level; what moves, how
//! far and whether at all is decided there.
use crate::ring_wire::RingPhase;
use std::{io, os::unix::net::UnixDatagram, path::PathBuf};

/// The body's socket, when the service is to tell one. Unset: nothing is sent.
pub const ENVIRONMENT: &str = "PAI_BODY_MOOD_SOCKET";
/// A change of mood is told at once; an unchanged one this often, so that
/// the voice level arrives and the body knows this side is alive.
const REPEAT_US: u64 = 40_000;

/// Turns in a row the lamp did not answer after which its head stops
/// lifting for what it hears: the talk around it is not for it.
const SETTLE_AFTER: u8 = 2;
/// Turns in a row the lamp did not answer after which the room counts as
/// busy with other people's talk ([`Attention::busy`]).
const BUSY_AFTER: u8 = 3;
/// Quiet after which that is forgotten and the next voice gets its head again.
const FORGET_US: u64 = 30_000_000;

/// Whether what the lamp has been hearing lately was for it. A lamp beside
/// two people talking to each other looks up at the first sentences and then
/// settles; it does not lift its head and look away at every one. The light
/// still shows that it hears, and it still answers when it is spoken to: the
/// answer brings the head back and clears this.
#[derive(Default)]
pub struct Attention {
    /// The turn in progress and whether the lamp has had anything to say in it.
    turn: Option<(u64, bool)>,
    unanswered: u8,
    ended_us: u64,
    /// A turn let through only for the model to judge (a short sound in a
    /// quiet room, [`crate::not_speech::sent_anyway`]): left unanswered it is
    /// not someone else's talk, and does not count toward a busy room.
    uncounted: Option<u64>,
    /// When the room last counted as busy ([`Attention::busy_lately`]).
    busy_at_us: Option<u64>,
}

impl Attention {
    /// Call every tick with the turn that owns the lamp, if any, and whether
    /// an answer to it has arrived.
    pub fn observe(&mut self, turn: Option<(u64, bool)>, now_us: u64) {
        if self.turn.map(|(id, _)| id) != turn.map(|(id, _)| id)
            && let Some((id, answered)) = self.turn
        {
            self.unanswered = if answered {
                0
            } else if self.uncounted == Some(id) {
                self.unanswered
            } else {
                self.unanswered.saturating_add(1)
            };
            self.ended_us = now_us;
        }
        self.turn = turn;
        if turn.is_some_and(|(_, answered)| answered)
            || (turn.is_none() && now_us.saturating_sub(self.ended_us) >= FORGET_US)
        {
            self.unanswered = 0;
        }
        if self.busy() {
            self.busy_at_us = Some(now_us);
        }
    }

    /// The turn `turn` was let through only for the model to judge: if it
    /// ends unanswered it is not counted.
    pub fn not_counted(&mut self, turn: u64) {
        self.uncounted = Some(turn);
    }

    /// The head stays down for listening and thinking.
    pub fn settled(&self) -> bool {
        self.unanswered >= SETTLE_AFTER
    }

    /// People are talking to each other around the lamp: the last three
    /// things it heard went unanswered. Someone who then does speak to it
    /// is not to lose their answer to the next voice in the room.
    pub fn busy(&self) -> bool {
        self.unanswered >= BUSY_AFTER
    }

    /// [`Attention::busy`] now, or at any time in the last 180 s (room_told's
    /// `BUSY_ENDS_AFTER_US`, borrowed, not measured): the lamp's own line
    /// counts as an answer and clears `busy` as soon as it is heard, and 30 s
    /// of quiet forget it, but the room it began in was busy all the same
    /// (the lamp's own line over talk, #2602's design).
    pub fn busy_lately(&self, now_us: u64) -> bool {
        self.busy()
            || self
                .busy_at_us
                .is_some_and(|at| now_us.saturating_sub(at) < crate::room_told::BUSY_ENDS_AFTER_US)
    }
}

pub struct BodyLink {
    socket: UnixDatagram,
    path: PathBuf,
    last: Option<(&'static str, u64)>,
    /// When `{"quiet":true}` was last told, while the lamp keeps still.
    quiet_at: Option<u64>,
}

impl BodyLink {
    pub fn from_environment() -> Option<Self> {
        let path = pai_env::var_os(ENVIRONMENT).filter(|path| !path.is_empty())?;
        Self::to(path.into()).ok()
    }

    pub fn to(path: PathBuf) -> io::Result<Self> {
        let socket = UnixDatagram::unbound()?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            path,
            last: None,
            quiet_at: None,
        })
    }

    /// Whether the lamp keeps still for someone (the care hold,
    /// #7689): told `{"quiet":true}` as often as a mood,
    /// so a body hearing none lets it go as it lets a mood go, and
    /// `{"quiet":false}` once when it ends. A datagram of its own, so a body
    /// built before it drops it and keeps the mood. It says nothing of why,
    /// and goes only to the body's socket. The body lets in root and five
    /// named units there, the PhysicalAI SDK's bridge among them (an app's
    /// program reaches the socket through it, with a mood or a named
    /// gesture); the bridge has no path that sends this one, and only the
    /// voice does.
    pub fn quiet(&mut self, on: bool, now_us: u64) {
        let message: &[u8] = if on {
            if self
                .quiet_at
                .is_some_and(|at| now_us.saturating_sub(at) < REPEAT_US)
            {
                return;
            }
            self.quiet_at = Some(now_us);
            br#"{"quiet":true}"#
        } else if self.quiet_at.take().is_some() {
            br#"{"quiet":false}"#
        } else {
            return;
        };
        let _ = self.socket.send_to(message, &self.path);
    }

    /// `phase` is the phase of the turn that owns the lamp, or none between
    /// turns. `level` is the voice in play, as for the ring's face.
    pub fn tell(&mut self, phase: Option<RingPhase>, level: u8, now_us: u64) {
        let mood = match phase {
            None => "resting",
            Some(RingPhase::Listening) => "listening",
            Some(RingPhase::Waiting) => "thinking",
            Some(RingPhase::Speaking) => "speaking",
        };
        if self
            .last
            .is_some_and(|(told, at)| told == mood && now_us.saturating_sub(at) < REPEAT_US)
        {
            return;
        }
        self.last = Some((mood, now_us));
        let message = format!(r#"{{"mood":"{mood}","level":{level}}}"#);
        // Nobody listening, a full queue, a missing path: all the same here.
        let _ = self.socket.send_to(message.as_bytes(), &self.path);
    }

    /// Ask the body for one gesture by name. Whether it makes it is the
    /// body's to decide: a lamp that is not standing makes none.
    pub fn gesture(&mut self, name: &str) {
        let message = format!(r#"{{"gesture":"{name}"}}"#);
        let _ = self.socket.send_to(message.as_bytes(), &self.path);
    }

    /// The same for a gesture only an energy level above 1 starts (a
    /// [`Cue`] fill, #6893): marked so the body drops it while pai-control
    /// holds it.
    pub fn lively_gesture(&mut self, name: &str) {
        let message = format!(r#"{{"gesture":"{name}","lively":true}}"#);
        let _ = self.socket.send_to(message.as_bytes(), &self.path);
    }
}

/// What of an answer's gesture the body is asked for while the care hold
/// holds (#7689, the first builder's go of 23 Nov): a
/// nod only. A lamp with someone in distress stays still and turned to
/// them: no greeting, laugh, surprise or headshake, and no lively fill.
/// Outside the hold, the gesture as it came.
pub fn care_gesture(
    care_holds: bool,
    cue: Option<(&'static str, bool)>,
) -> Option<(&'static str, bool)> {
    cue.filter(|&(gesture, lively)| !care_holds || (!lively && gesture == "nod"))
}

/// What one answer's gesture came to, decided once: what the body is asked
/// for, and why. No word of the answer is kept, so it can go to the journal.
#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub gesture: Option<(&'static str, bool)>,
    why: &'static str,
    /// The gesture the care hold kept from the body.
    held_back: Option<&'static str>,
}

impl Reply {
    /// The answer's one journal line (goal 3: how many answers get a
    /// gesture, and by which rule).
    pub fn line(&self, turn: u64) -> String {
        let name = self.gesture.map_or("none", |(name, _)| name);
        let was = self
            .held_back
            .map_or(String::new(), |name| format!(", was {name}"));
        format!(
            "pai-voice: reply gesture: turn {turn} {name} ({}{was})",
            self.why
        )
    }
}

/// Whether an answer starts with the characters of a quotation: what follows
/// is somebody else's words, in a story or a quote.
fn starts_quoted(text: &str) -> bool {
    text.trim_start()
        .starts_with(['"', '\u{201c}', '\u{201d}', '\u{ab}', '\u{bb}', '\u{2018}'])
}

/// An answer that begins with the lamp's own "sorry" (English) or "xin lỗi"
/// (Vietnamese) as an apology: `Sorry,`, `Sorry about`, `Sorry for`, `Sorry I`,
/// `Xin lỗi`, `Tôi xin lỗi`. Not a bare `Sorry?` (that is [`cue_for`]'s
/// confused), not a quotation, not "sorry" used as a noun.
fn apologises(opening: &str) -> bool {
    if starts_quoted(opening) {
        return false;
    }
    let lower = opening.trim_start().to_lowercase();
    if let Some(rest) = lower.strip_prefix("sorry") {
        return rest.starts_with(',')
            || ["about", "for", "i", "that", "but", "my", "we", "it", "you"]
                .iter()
                .any(|word| {
                    rest.strip_prefix(' ')
                        .and_then(|after| after.split(|c: char| !c.is_alphabetic()).next())
                        == Some(*word)
                });
    }
    ["xin lỗi", "tôi xin lỗi", "mình xin lỗi", "em xin lỗi"]
        .iter()
        .any(|phrase| {
            lower
                .strip_prefix(phrase)
                .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphabetic()))
        })
}

/// The gesture that goes with how an answer begins, as a person's head does:
/// a nod with "yes", a shake with "no", a greeting with "hello", in English
/// or Vietnamese. Most answers begin with none of these and get none.
pub fn cue_for(opening: &str) -> Option<&'static str> {
    let plain: String = opening
        .chars()
        .flat_map(|c| match c {
            '\'' | '\u{2019}' => vec!['\''],
            c if c.is_alphabetic() => c.to_lowercase().collect(),
            _ => vec![' '],
        })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let begins = |phrases: &[&str]| {
        phrases.iter().any(|phrase| {
            let wanted: Vec<&str> = phrase.split(' ').collect();
            words.len() >= wanted.len() && words[..wanted.len()] == wanted[..]
        })
    };
    // The moves kept from V1 on 2026-10-16 (#940, docs/skills.md), each for
    // the way an answer begins. A body without the clip ignores the name,
    // but an opening these now take ("No way!" was a shake) loses its old
    // gesture even there.
    // Surprise first: "no way" is surprise, not a refusal.
    if begins(&["wow", "whoa", "oh wow", "no way", "trời ơi"]) {
        return Some("surprised");
    }
    if begins(&[
        "oh no",
        "i'm sorry",
        "i am sorry",
        "sorry to hear",
        "oh dear",
        "that sounds hard",
        "that sounds tough",
        "tiếc quá",
        "thương quá",
    ]) {
        return Some("caring");
    }
    // A bare "Sorry?", "Pardon?" or "Huh?": the lamp did not catch it (#926).
    if words.len() == 1 && ["sorry", "pardon", "huh"].contains(&words[0]) {
        return Some("confused");
    }
    // "Sorry, ..." is the lamp apologising, not asking again. Only when it
    // starts the answer and the next word is one an apology takes: "Sorry
    // was the only word she knew" and a quoted `"Sorry," said the fox` are a
    // story, not the lamp's own sorry. Until the body has its own sorry move
    // this is the caring one.
    if apologises(opening) {
        return Some("caring");
    }
    if begins(&["hmm", "hm", "ooh", "interesting", "tell me more"]) {
        return Some("curious");
    }
    if begins(&[
        "got it",
        "on it",
        "will do",
        "done",
        "all done",
        "được rồi",
        "xong rồi",
    ]) {
        return Some("acknowledge");
    }
    if begins(&[
        "yay",
        "woohoo",
        "hooray",
        "congratulations",
        "congrats",
        "awesome",
        "that's great",
        "that's fantastic",
        "that's wonderful",
        "that's amazing",
        "that is amazing",
        "that is incredible",
        "how wonderful",
        "fantastic",
        "wonderful",
        "how fun",
        "tuyệt",
        "hay quá",
    ]) {
        return Some("happy");
    }
    if begins(&["good night", "goodnight", "sleep well", "chúc ngủ ngon"]) {
        return Some("sleepy");
    }
    // Said in agreement, though they begin with "no".
    if begins(&[
        "no problem",
        "no worries",
        "no doubt",
        "không sao",
        "không có gì",
        "không có chi",
    ]) {
        return None;
    }
    if begins(&[
        "hi",
        "hello",
        "hey",
        "hiya",
        "howdy",
        "good morning",
        "good afternoon",
        "good evening",
        "morning",
        "chào",
        "xin chào",
        "a lô",
        "alo",
    ]) {
        Some("greeting")
    } else if words.first().is_some_and(|word| {
        ["haha", "hehe", "hihi"]
            .iter()
            .any(|laugh| word.starts_with(laugh))
            || *word == "ha"
    }) {
        Some("laugh")
    } else if begins(&[
        "yes",
        "yeah",
        "yep",
        "yup",
        "sure",
        "absolutely",
        "definitely",
        "exactly",
        "certainly",
        "correct",
        "indeed",
        "okay",
        "ok",
        "of course",
        "that's right",
        "you bet",
        "you got it",
        "ừ",
        "ừm",
        "vâng",
        "dạ",
        "đúng rồi",
        "đúng vậy",
        "chắc chắn",
        "tất nhiên",
        "có chứ",
        "được chứ",
        "được thôi",
    ]) {
        Some("nod")
    } else if begins(&[
        "no",
        "nope",
        "nah",
        "not really",
        "i don't think",
        "i'm afraid not",
        "i'm not",
        "không",
        "chưa",
        "đâu có",
    ]) {
        Some("headshake")
    } else if begins(&[
        "thank you",
        "thanks",
        "aw",
        "aww",
        "oh stop",
        "cảm ơn",
        "cám ơn",
    ]) {
        Some("shy")
    } else {
        None
    }
}

/// The small gestures an energy level above 1 fills an answer with when its
/// opening has none of its own (#6893).
pub const FILLS: [&str; 3] = ["nod", "acknowledge", "curious"];

/// Whether a sentence is the lamp's own plain words: no quotation marks (a
/// quoted question is somebody else's, in a story) and no address or query
/// string (`?` inside a link is not a question).
fn plain_sentence(sentence: &str) -> bool {
    !sentence.contains(['"', '\u{201c}', '\u{201d}', '\u{ab}', '\u{bb}'])
        && !sentence.contains("://")
        && !sentence.contains('=')
}

/// A question the lamp asks: the answer's last sentence, when the answer is
/// over (an opening question is not counted: it often echoes the person). `Bạn có khỏe không?` ends in
/// `?`; a plain `Không.` or `Tôi nói không` does not.
fn asks_a_question(tail: &str, finished: bool) -> bool {
    // An opening question is often an echo of the person's own words ("Nine
    // plus two? Eleven."), so only the answer's last sentence counts.
    if !finished {
        return false;
    }
    let tail = tail.trim_end();
    if !tail.ends_with('?') {
        return false;
    }
    let body = &tail[..tail.len() - 1];
    let mut start = 0;
    let mut chars = body.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?')
            && chars.peek().is_some_and(|(_, next)| next.is_whitespace())
        {
            start = at + c.len_utf8();
        }
    }
    plain_sentence(&tail[start..])
}

/// Decides once per answer, from its first words as they arrive.
#[derive(Default)]
pub struct Cue {
    turn: Option<u64>,
    opening: String,
    decided: bool,
    /// The answer's last 300 characters, for a question.
    tail: String,
    /// The answer already asked the body for a gesture, or for a question's.
    gestured: bool,
    /// The character's energy level (`pai_body::energy`), 0 or 1 for
    /// today: no fill is ever drawn.
    pub level: u8,
    /// The fills' draws (splitmix64).
    seed: u64,
    /// The last fill sent: when, and which.
    filled: Option<(u64, &'static str)>,
}

impl Cue {
    /// Call with each piece of the lamp's own words for a turn. Returns the
    /// gesture for that answer the first time enough of it is known: three
    /// words, or its end.
    pub fn heard(&mut self, turn: u64, text: &str, finished: bool) -> Option<&'static str> {
        if self.turn != Some(turn) {
            self.turn = Some(turn);
            self.opening.clear();
            self.decided = false;
        }
        if self.decided {
            return None;
        }
        if self.opening.len() < 96 {
            self.opening.push_str(text);
        }
        if !finished && self.opening.split_whitespace().count() < 3 && self.opening.len() < 24 {
            return None;
        }
        self.decided = true;
        cue_for(&self.opening)
    }

    /// As [`Cue::heard_lively`], answering when the answer's gesture is
    /// decided, also when it is none: what the body is asked for after the
    /// care hold ([`care_gesture`]) and why. An answer with no gesture from
    /// its opening that turns out to end in a question (its last sentence)
    /// gets one more answer, the curious tilt; one that already
    /// asked for a gesture gets none.
    pub fn decide(
        &mut self,
        turn: u64,
        text: &str,
        finished: bool,
        now_us: u64,
        care_holds: bool,
    ) -> Option<Reply> {
        if self.turn != Some(turn) {
            self.tail.clear();
            self.gestured = false;
        }
        self.tail.push_str(text);
        if let Some((cut, _)) = self.tail.char_indices().rev().nth(299) {
            self.tail.drain(..cut);
        }
        let undecided = self.turn != Some(turn) || !self.decided;
        let cue = self.heard_lively(turn, text, finished, now_us);
        let just_decided = undecided && self.decided;
        if just_decided && cue.is_some() {
            self.gestured = true;
        }
        let asks = self.decided
            && !self.gestured
            && cue.is_none()
            && asks_a_question(&self.tail, finished);
        if asks {
            self.gestured = true;
        }
        if !just_decided && !asks {
            return None;
        }
        let cue = if asks { Some(("curious", false)) } else { cue };
        let gesture = care_gesture(care_holds, cue);
        let held_back = match gesture {
            None => cue.map(|(name, _)| name),
            Some(_) => None,
        };
        let why = match cue {
            Some(_) if held_back.is_some() => "care hold",
            Some(_) if asks => "question",
            Some((_, true)) => "fill",
            Some(_) => "opening",
            None => "no cue",
        };
        Some(Reply {
            gesture,
            why,
            held_back,
        })
    }

    /// Fills drawn from `seed`.
    pub fn seeded(seed: u64) -> Self {
        Self {
            seed,
            ..Self::default()
        }
    }

    /// As [`Cue::heard`], and whether the gesture is a fill: above level 1,
    /// an answer whose opening gives none gets a small one at the level's
    /// share (`pai_body::energy::GESTURE`), never sooner than its gap after
    /// the last fill and never the last fill again. Level 1 is [`Cue::heard`].
    pub fn heard_lively(
        &mut self,
        turn: u64,
        text: &str,
        finished: bool,
        now_us: u64,
    ) -> Option<(&'static str, bool)> {
        let undecided = self.turn != Some(turn) || !self.decided;
        if let Some(gesture) = self.heard(turn, text, finished) {
            return Some((gesture, false));
        }
        if !(undecided && self.decided) {
            return None;
        }
        let rate = pai_body::energy::gesture(self.level);
        if rate.fill <= 0.0 {
            return None;
        }
        let gap_us = u64::from(rate.fill_gap_s) * 1_000_000;
        if self
            .filled
            .is_some_and(|(at, _)| now_us.saturating_sub(at) < gap_us)
        {
            return None;
        }
        let mut draw = || {
            self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        if (draw() >> 11) as f64 / (1u64 << 53) as f64 >= f64::from(rate.fill) {
            return None;
        }
        let last = self.filled.map(|(_, name)| name);
        let choices: Vec<_> = FILLS.iter().filter(|name| Some(**name) != last).collect();
        let fill = *choices[(draw() % choices.len() as u64) as usize];
        self.filled = Some((now_us, fill));
        Some((fill, true))
    }
}

/// Where the eyes hear the camera's grant, when the service is to let a
/// camera look: the product sets `voice/camera_permit`
/// ([`pai_msgs::CameraPermit::TOPIC`]). Unset or empty: nothing is said,
/// the eyes stay shut and the lamp takes no look ([`eyes_named`]). Until
/// #10152 it was the eyes' permit socket's path; a unit from before that
/// still names it, and the grant goes on the topic all the same (said once).
pub const EYES_ENVIRONMENT: &str = "PAI_EYES_PERMIT_SOCKET";

/// Whether this voice is given eyes ([`EYES_ENVIRONMENT`] set): the camera
/// is let open while the microphone is, and a look's picture is taken from
/// the eyes' `camera/image` (`look_topic`, #10152). Without them the lamp
/// takes no look.
pub fn eyes_named() -> bool {
    pai_env::var_os(EYES_ENVIRONMENT).is_some_and(|path| !path.is_empty())
}

/// Said once a process: [`EYES_ENVIRONMENT`] names something other than the
/// topic (a unit from before #10152 names the eyes' permit socket), which is
/// not used.
fn say_old_eyes_setting() {
    static SAID: std::sync::Once = std::sync::Once::new();
    let named = pai_env::var_os(EYES_ENVIRONMENT).unwrap_or_default();
    if named != pai_msgs::CameraPermit::TOPIC {
        SAID.call_once(|| {
            eprintln!(
                "pai-voice: {EYES_ENVIRONMENT} names {named:?}, which is no longer used: the camera's grant is said on {} (#10152)",
                pai_msgs::CameraPermit::TOPIC
            );
        });
    }
}

/// Permission is repeated this often. The eyes close by themselves when it
/// has not come for a second and a half.
const PERMIT_REPEAT_US: u64 = 500_000;

/// A no is said this many times in all, [`NO_AGAIN_AFTER`] apart, so that
/// one lost on a full queue still closes the camera at once and not on the
/// eyes' 1.5 s (the strict-topics study's risk, #10152). Anything said
/// meanwhile stops the rest: a no never comes after a newer yes.
const NO_TIMES: u32 = 3;
const NO_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(10);

/// What a test's eyes link said, and when (`EyesLink::logging`).
#[cfg(test)]
pub(crate) type SaidLog = std::sync::Arc<std::sync::Mutex<Vec<(bool, u64)>>>;
/// Each look a test's eyes link was asked for, by its id (`EyesLink::asking`).
#[cfg(test)]
pub(crate) type AskedLog = std::sync::Arc<std::sync::Mutex<Vec<u64>>>;

/// Tells the lamp's eyes (`pai-eyes`, a separate process that owns the
/// camera) whether they may be open: they may exactly while the microphone
/// is permitted. Yes is repeated; no is said at once, and said again twice
/// 10 ms later unless something newer was said. A voice cycle
/// that ends (a mute, a fault, the service's stop) says no as it goes
/// ([`EyesLink::close`], also on drop), so the camera does not wait out the
/// eyes' 1.5 s on a privacy close (#1802). A service killed outright says
/// nothing more, and the eyes close on that 1.5 s.
///
/// It is said on the bus's `voice/camera_permit` (`pai_msgs::CameraPermit`,
/// #10152), whose one writer the eyes take is this service run as root, as
/// the kernel names each message's sender. Each message is one datagram to
/// the eyes' subscriber, never waited on, as the eyes' permit socket's was.
/// A no is said again twice, 10 ms apart, from a thread of its own
/// ([`NO_TIMES`]), so the caller still never waits.
pub struct EyesLink {
    bus: pai_bus::Bus,
    /// The grant's publisher and what has been said on it, shared with the
    /// thread that says a no again.
    out: std::sync::Arc<std::sync::Mutex<Grants>>,
    last: Option<(bool, u64)>,
    /// A look's keeper (#10152): its still is taken by the voice from
    /// `camera/image`, never asked of the eyes. When the bus could be read
    /// it is told every ask and every yes or no.
    topic: Option<crate::look_topic::TopicLook>,
    /// What a test hears it said, and when (`EyesLink::logging`).
    #[cfg(test)]
    said: Option<SaidLog>,
    /// Each look a test's link was asked for (`EyesLink::asking`).
    #[cfg(test)]
    asked: Option<AskedLog>,
}

/// The grant's publisher and its count of what was said.
#[derive(Default)]
struct Grants {
    /// None while the bus's root could not be used, tried again at each yes
    /// or no.
    publisher: Option<pai_bus::Publisher>,
    /// Said once: the publisher could not be made.
    failed: bool,
    /// Grants said so far: a no's repeat goes only while it is still the
    /// last thing said.
    said: u64,
}

impl Grants {
    /// The publisher, made now if it is not yet: declared, so the eyes hold
    /// it to its type and lifespan, and stamped with this boot's monotonic
    /// clock, which a step of the wall clock does not move.
    fn publisher(&mut self, bus: &pai_bus::Bus) -> Option<&mut pai_bus::Publisher> {
        if self.publisher.is_none() {
            use pai_msgs::CameraPermit;
            match bus.publisher_declared(CameraPermit::TOPIC, &CameraPermit::declaration(), "voice")
            {
                Ok(mut out) => {
                    out.stamp_monotonic_clock();
                    self.publisher = Some(out);
                }
                Err(error) => {
                    if !std::mem::replace(&mut self.failed, true) {
                        eprintln!(
                            "pai-voice: the camera's grant can't be said on {}: {error}; the eyes stay shut until it can",
                            CameraPermit::TOPIC
                        );
                    }
                }
            }
        }
        self.publisher.as_mut()
    }

    /// One grant, never waited on: nobody listening, a full queue or a root
    /// that can't be used are all the same here.
    fn say(&mut self, bus: &pai_bus::Bus, grant: &pai_msgs::CameraPermit) {
        self.said += 1;
        if let Some(out) = self.publisher(bus)
            && let Err(error) = out.publish_json(pai_bus::monotonic_us(), grant)
        {
            // The bus says a trouble once, not with every message: a root it
            // can't use, or more subscribers than it sends to, which can
            // keep the eyes from hearing (docs/bus.md, "Writers checked").
            eprintln!("pai-voice: the camera's grant: {error}");
        }
    }
}

impl EyesLink {
    /// The eyes, when [`EYES_ENVIRONMENT`] names them, on the lamp's bus
    /// (`PAI_BUS_ROOT`, else `/run/pai-bus`), with a look's keeper there.
    pub fn from_environment() -> Option<Self> {
        if !eyes_named() {
            return None;
        }
        say_old_eyes_setting();
        let mut link = Self::on(pai_bus::Bus::from_environment().ok()?);
        link.topic = crate::look_topic::TopicLook::from_environment();
        Some(link)
    }

    /// The eyes' grant said on `bus`'s `voice/camera_permit`.
    pub fn on(bus: pai_bus::Bus) -> Self {
        let link = Self {
            bus,
            out: std::sync::Arc::default(),
            last: None,
            topic: None,
            #[cfg(test)]
            said: None,
            #[cfg(test)]
            asked: None,
        };
        link.grants().publisher(&link.bus);
        link
    }

    fn grants(&self) -> std::sync::MutexGuard<'_, Grants> {
        self.out
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One grant to the eyes, never waited on. A plain no is said again
    /// twice, 10 ms apart, on a thread of its own, while nothing newer has
    /// been said ([`NO_TIMES`]).
    fn say(&mut self, grant: pai_msgs::CameraPermit) {
        let said = {
            let mut grants = self.grants();
            grants.say(&self.bus, &grant);
            grants.said
        };
        if grant.allowed || grant.close_receipt.is_some() {
            return;
        }
        let (out, bus) = (std::sync::Arc::clone(&self.out), self.bus.clone());
        let _ = std::thread::Builder::new()
            .name("eyes-no".into())
            .spawn(move || {
                for _ in 1..NO_TIMES {
                    std::thread::sleep(NO_AGAIN_AFTER);
                    let mut grants = out.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if grants.said != said {
                        return;
                    }
                    if let Some(publisher) = grants.publisher(&bus) {
                        crate::bus_out::loud(
                            publisher.publish_json(pai_bus::monotonic_us(), &grant),
                            publisher.topic(),
                        );
                    }
                }
            });
    }

    /// A test's link that also notes each yes or no it says, with the
    /// time it says it on the loop test's clock.
    #[cfg(test)]
    pub(crate) fn logging(mut self, said: SaidLog) -> Self {
        self.said = Some(said);
        self
    }

    /// A test's link that also notes the id of each look it is asked for.
    #[cfg(test)]
    pub(crate) fn asking(mut self, asked: AskedLog) -> Self {
        self.asked = Some(asked);
        self
    }

    pub fn permit(&mut self, allowed: bool, now_us: u64) {
        if self.last.is_some_and(|(told, at)| {
            told == allowed && (!allowed || now_us.saturating_sub(at) < PERMIT_REPEAT_US)
        }) {
            return;
        }
        self.last = Some((allowed, now_us));
        // The look's keeper is told first: a no drops its look and its
        // still before the eyes hear it.
        if let Some(topic) = self.topic.as_ref() {
            topic.permit(allowed);
        }
        self.say(pai_msgs::CameraPermit {
            allowed,
            close_receipt: None,
        });
        #[cfg(test)]
        if let Some(said) = &self.said {
            said.lock()
                .unwrap()
                .push((allowed, crate::scenario_clock::monotonic_us()));
        }
    }

    /// No, now, whatever was said last and when, unless no was the last
    /// thing said: whether it was said now. Never waited on (#1802): the
    /// first datagram goes at once, its two repeats from a thread of their
    /// own.
    pub fn close(&mut self) -> bool {
        if self.last.is_some_and(|(told, _)| !told) {
            return false;
        }
        self.permit(false, 0);
        true
    }

    /// After [`EyesLink::close`]: ask the eyes to say on `eyes/camera_closed`
    /// that the camera is shut for this close, once it is (#1802): a no
    /// again, with the close's token.
    pub fn ask_close_receipt(&mut self, close: u64) {
        self.say(pai_msgs::CameraPermit {
            allowed: false,
            close_receipt: Some(close),
        });
    }

    /// One full look (#836), whose still comes marked with `id`: the
    /// voice's own keeper takes the first `camera/image` frame after the
    /// head settles (`look_topic`, #10152). The eyes are never asked for a
    /// still. A side asked (#941) is not made: the frame is the camera's
    /// own size, and the journal says so.
    pub fn look_full(&mut self, id: u64, side: Option<u32>) {
        if let Some(side) = side {
            eprintln!(
                "pai-voice: a look at {side} across is asked; a look's picture from camera/image is the camera's own size"
            );
        }
        if let Some(topic) = self.topic.as_ref() {
            topic.ask(id);
        }
        #[cfg(test)]
        if let Some(asked) = &self.asked {
            asked.lock().unwrap().push(id);
        }
    }
}

impl Drop for EyesLink {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7689 (b): the care hold tells the body `{"quiet":true}` as often as
    /// a mood and `{"quiet":false}` once as it ends; with no hold, nothing.
    /// The datagram is that and nothing more: no word of why.
    #[test]
    fn the_care_hold_tells_the_body_quiet_and_its_end_once() {
        let path = std::env::temp_dir().join(format!("lamp-body-quiet-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let body = UnixDatagram::bind(&path).unwrap();
        body.set_nonblocking(true).unwrap();
        let mut link = BodyLink::to(path.clone()).unwrap();
        link.quiet(false, 0);
        assert!(told(&body).is_empty(), "no hold, nothing told");
        link.quiet(true, 1_000);
        link.quiet(true, 1_000 + REPEAT_US / 2);
        link.quiet(true, 1_000 + REPEAT_US);
        assert_eq!(told(&body), [r#"{"quiet":true}"#; 2]);
        link.quiet(false, 2 * REPEAT_US);
        link.quiet(false, 3 * REPEAT_US);
        assert_eq!(told(&body), [r#"{"quiet":false}"#]);
        let _ = std::fs::remove_file(&path);
    }

    /// #7689 (the first builder's go, 23 Nov): during the care hold an
    /// answer's gesture is a nod or nothing. No greeting, laugh, surprise
    /// or headshake, and no lively fill; outside it every gesture goes as
    /// before.
    #[test]
    fn during_the_care_hold_an_answer_only_nods() {
        let mut cue = Cue::seeded(7);
        for (turn, line, said) in [
            (1, "Yes, I'm here with you.", Some("nod")),
            (2, "Hello there!", None),
            (3, "Haha, good one.", None),
            (4, "No, not today.", None),
            (5, "Xin chào!", None),
        ] {
            let heard = cue.heard_lively(turn, line, true, 1_000_000 * turn);
            assert_eq!(
                care_gesture(true, heard).map(|(gesture, _)| gesture),
                said,
                "{line}"
            );
            assert_eq!(care_gesture(false, heard), heard, "{line}");
            assert!(heard.is_some(), "{line} has a gesture outside the hold");
        }
        for gesture in ["nod", "happy", "greeting"] {
            assert_eq!(
                care_gesture(true, Some((gesture, true))),
                None,
                "lively {gesture}"
            );
            assert_eq!(
                care_gesture(false, Some((gesture, true))),
                Some((gesture, true))
            );
        }
        assert_eq!(care_gesture(true, None), None);
    }

    /// A bus of a test's own under `/tmp` (a socket's path must be short),
    /// and the eyes' subscriber on it, taking every grant as the eyes take
    /// the voice's.
    fn eyes_bus(name: &str) -> (PathBuf, pai_bus::Bus, pai_bus::Subscriber) {
        let root = PathBuf::from(format!("/tmp/lvel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root)
            .unwrap()
            .rescan_every(std::time::Duration::ZERO);
        let eyes = bus
            .subscribe_typed(
                pai_msgs::CameraPermit::TOPIC,
                "eyes",
                pai_msgs::CameraPermit::TYPE,
            )
            .unwrap();
        (root, bus, eyes)
    }

    /// Every datagram a socket has been sent so far.
    fn told(socket: &UnixDatagram) -> Vec<String> {
        let mut datagram = [0u8; 64];
        let mut told = Vec::new();
        while let Ok(length) = socket.recv(&mut datagram) {
            told.push(String::from_utf8_lossy(&datagram[..length]).into_owned());
        }
        told
    }

    /// Every grant the eyes have been told so far, as `(allowed,
    /// close_receipt)`.
    fn granted(eyes: &mut pai_bus::Subscriber) -> Vec<(bool, Option<u64>)> {
        let mut told = Vec::new();
        while let Some(message) = eyes.recv(std::time::Duration::ZERO).unwrap() {
            let grant: pai_msgs::CameraPermit = message.parse().unwrap();
            told.push((grant.allowed, grant.close_receipt));
        }
        told
    }

    const YES: (bool, Option<u64>) = (true, None);
    const NO: (bool, Option<u64>) = (false, None);

    /// Every grant told once a no's repeats have had their time.
    fn settled(eyes: &mut pai_bus::Subscriber) -> Vec<(bool, Option<u64>)> {
        std::thread::sleep(NO_AGAIN_AFTER * (NO_TIMES + 3));
        granted(eyes)
    }

    /// `told` with a no's repeats folded into the no they repeat.
    fn folded(mut told: Vec<(bool, Option<u64>)>) -> Vec<(bool, Option<u64>)> {
        told.dedup_by(|this, before| *this == NO && *before == NO);
        told
    }

    #[test]
    fn a_closing_cycle_tells_the_eyes_no_at_once_and_only_once() {
        let (root, bus, mut eyes) = eyes_bus("close");
        let mut link = EyesLink::on(bus.clone());
        link.permit(true, 0);
        let started = std::time::Instant::now();
        // Just after a yes: a close does not wait for a repeat to fall due.
        assert!(link.close());
        // A close that waited for a repeat to fall due would take
        // PERMIT_REPEAT_US; the bound is that, not 50 ms, which a loaded
        // macOS runner can miss on a send that never waits.
        assert!(started.elapsed() < std::time::Duration::from_micros(PERMIT_REPEAT_US));
        assert_eq!(settled(&mut eyes), [YES, NO, NO, NO]);
        // No is said once: a second close and a drop after it add nothing.
        assert!(!link.close());
        drop(link);
        assert!(settled(&mut eyes).is_empty());
        // A cycle that ends while permitted (a mute's early return, a fault)
        // says no as it goes, its repeats outliving the link.
        let mut link = EyesLink::on(bus);
        link.permit(true, 0);
        drop(link);
        assert_eq!(settled(&mut eyes), [YES, NO, NO, NO]);
        drop(eyes);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_close_with_no_eyes_listening_neither_waits_nor_fails() {
        let root = PathBuf::from(format!("/tmp/lvel-absent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut link = EyesLink::on(pai_bus::Bus::new(&root).unwrap());
        link.permit(true, 0);
        let started = std::time::Instant::now();
        assert!(link.close());
        drop(link);
        // The send never blocks; the bound only has to catch a close that
        // waited for a repeat (PERMIT_REPEAT_US), not a loaded runner.
        assert!(started.elapsed() < std::time::Duration::from_micros(PERMIT_REPEAT_US));
        // Nor does a root that can't be used: nothing is said, nothing fails.
        let mut link = EyesLink::on(pai_bus::Bus::new("/dev/null/lvel").unwrap());
        link.permit(true, 0);
        assert!(link.close());
        link.ask_close_receipt(1);
        drop(link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_close_receipt_is_asked_for_after_the_no_in_one_exact_message() {
        let (root, bus, mut eyes) = eyes_bus("receipt");
        let mut link = EyesLink::on(bus);
        link.permit(true, 0);
        assert!(link.close());
        link.ask_close_receipt(42);
        // The receipt's ask is newer than the no: no repeat comes after it.
        assert_eq!(folded(settled(&mut eyes)), [YES, NO, (false, Some(42))]);
        drop(link);
        assert!(settled(&mut eyes).is_empty());
        drop(eyes);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A no is said three times, 10 ms apart, so one lost on a full queue is
    /// still heard at once; the caller never waits for the repeats; and a
    /// yes said meanwhile stops them, so no no ever follows a newer yes.
    #[test]
    fn a_no_is_said_three_times_10_ms_apart_and_a_newer_yes_stops_the_rest() {
        let (root, bus, mut eyes) = eyes_bus("thrice");
        let mut link = EyesLink::on(bus);
        link.permit(true, 1);
        let started = std::time::Instant::now();
        link.permit(false, 2);
        assert!(
            started.elapsed() < NO_AGAIN_AFTER,
            "the caller waited for a repeat"
        );
        let mut stamps = Vec::new();
        let waited = std::time::Instant::now();
        while stamps.len() < 4 && waited.elapsed() < std::time::Duration::from_secs(2) {
            if let Some(message) = eyes.recv(std::time::Duration::from_millis(100)).unwrap() {
                let grant: pai_msgs::CameraPermit = message.parse().unwrap();
                stamps.push((grant.allowed, message.header.at_us));
            }
        }
        let told: Vec<bool> = stamps.iter().map(|(allowed, _)| *allowed).collect();
        assert_eq!(told, [true, false, false, false]);
        for pair in stamps[1..].windows(2) {
            assert!(
                pair[1].1.saturating_sub(pair[0].1) >= 9_000,
                "repeats 10 ms apart: {stamps:?}"
            );
        }
        // A yes at once after a no: whatever repeat went first, none comes
        // after the yes.
        link.permit(true, 3);
        link.permit(false, 4);
        link.permit(true, 5);
        let told = settled(&mut eyes);
        assert_eq!(folded(told.clone()), [YES, NO, YES], "{told:?}");
        drop((link, eyes));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The grant goes on `voice/camera_permit` as the voice's, declared as
    /// its type with its 1.5 s lifespan, and stamped with this boot's
    /// monotonic clock where the bus knows the boot, so a step of the wall
    /// clock neither ages nor freshens it.
    #[test]
    fn the_grant_is_declared_and_said_as_the_voices() {
        use pai_msgs::CameraPermit;
        let (root, bus, mut eyes) = eyes_bus("declared");
        let mut link = EyesLink::on(bus.clone());
        assert_eq!(
            bus.declaration(CameraPermit::TOPIC).unwrap(),
            Some(CameraPermit::declaration())
        );
        link.permit(true, 0);
        let message = eyes
            .recv(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let header = &message.header;
        assert_eq!(header.source, "voice");
        assert_eq!(header.type_name.as_deref(), Some(CameraPermit::TYPE));
        assert_eq!(header.expires_ms, Some(1_500));
        assert_eq!(header.clock.as_deref(), bus.this_boot());
        assert!(!message.expired);
        drop(link);
        drop(eyes);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    /// A full look is never asked of the eyes (#10152), with the bus or
    /// without, a side asked or not; the keeper takes the ask and every yes
    /// or no, and the eyes still hear the yes and no.
    fn a_look_from_the_topic_never_asks_the_eyes_and_the_keeper_hears_the_camera() {
        use pai_msgs::ImageRef;
        let root = std::path::PathBuf::from(format!("/tmp/lt-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (still, image) = (root.join("look.jpg"), root.join("camera.jpg"));
        let bus = pai_bus::Bus::new(root.join("bus"))
            .unwrap()
            .rescan_every(std::time::Duration::ZERO);
        let mut eyes = bus
            .subscribe_typed(
                pai_msgs::CameraPermit::TOPIC,
                "eyes",
                pai_msgs::CameraPermit::TYPE,
            )
            .unwrap();
        let mut out = bus
            .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), "eyes")
            .unwrap();
        let mut link = EyesLink::on(bus.clone());
        link.topic = Some(
            crate::look_topic::TopicLook::start(
                pai_bus::Bus::new(root.join("bus")).unwrap(),
                still.clone(),
                image.clone(),
            )
            .unwrap(),
        );
        link.permit(true, 1);
        assert_eq!(granted(&mut eyes), [YES]);
        link.look_full(21, Some(2_048));
        // A frame as the eyes say it: 1280 by 960, its header only.
        let mut frame = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0x03, 0xc0, 0x05, 0x00];
        frame.extend_from_slice(&[1, 1, 0x11, 0, 0xff, 0xda, 0, 2, 0xff, 0xd9]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let id = || {
            std::fs::read(&still)
                .ok()
                .and_then(|jpeg| crate::sight::still_id(&jpeg))
        };
        while id() != Some(21) && std::time::Instant::now() < deadline {
            std::fs::write(&image, &frame).unwrap();
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64();
            let said = ImageRef {
                path: image.to_string_lossy().into_owned(),
                width: 1280,
                height: 960,
                encoding: "jpeg".into(),
                stamp,
            };
            out.publish_json(pai_ipc::monotonic_us(), &said).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(id(), Some(21));
        // Nothing was asked of the eyes.
        assert!(granted(&mut eyes).is_empty());
        // A no: the still is gone before the eyes hear it.
        assert!(link.close());
        assert!(!still.exists());
        assert_eq!(settled(&mut eyes), [NO, NO, NO]);
        // With no keeper, still nothing asked of the eyes, a side asked or not.
        let mut alone = EyesLink::on(bus);
        alone.look_full(22, None);
        alone.look_full(u64::MAX, Some(4_096));
        assert!(granted(&mut eyes).is_empty());
        drop((link, alone, eyes));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_turn_let_through_only_to_be_judged_does_not_make_the_room_busy() {
        let mut room = Attention::default();
        let mut now = 0;
        let mut turn = |room: &mut Attention, id: u64, answered: bool, judged_only: bool| {
            room.observe(Some((id, false)), now);
            if judged_only {
                room.not_counted(id);
            }
            room.observe(Some((id, answered)), now + 1);
            now += 1_000_000;
            room.observe(None, now);
        };
        // Short sounds, each left alone by the model: never busy.
        for id in 1..=5 {
            turn(&mut room, id, false, true);
        }
        assert!(!room.busy());
        // Three things said and not answered are someone else's talk.
        for id in 6..=8 {
            turn(&mut room, id, false, false);
        }
        assert!(room.busy());
        // A short sound in between neither adds to it nor clears it.
        turn(&mut room, 9, false, true);
        assert!(room.busy());
        // An answer clears it.
        turn(&mut room, 10, true, false);
        assert!(!room.busy());
    }

    #[test]
    fn a_gesture_goes_with_how_an_answer_begins_and_most_answers_get_none() {
        for (opening, gesture) in [
            ("Yes, it is.", Some("nod")),
            ("Yeah! That one.", Some("nod")),
            ("Of course I can.", Some("nod")),
            ("Okay.", Some("nod")),
            ("That\u{2019}s right, seven.", Some("nod")),
            ("No, not today.", Some("headshake")),
            ("Nope.", Some("headshake")),
            ("I don't think so.", Some("headshake")),
            ("I'm not a toaster, I'm a lamp!", Some("headshake")),
            ("Hello there!", Some("greeting")),
            ("Good morning! How are you?", Some("greeting")),
            ("Haha, good one.", Some("laugh")),
            ("Thank you, that's kind.", Some("shy")),
            ("No problem at all.", None),
            ("Now that is a question.", None),
            ("Nothing much.", None),
            ("His name is Tom.", None),
            ("Seven days in a week.", None),
            ("Sorry, I missed that.", Some("caring")),
            ("Chào bạn! Hôm nay thế nào?", Some("greeting")),
            ("Xin chào!", Some("greeting")),
            ("Ừ, đúng đó.", Some("nod")),
            ("Dạ, mình nghe đây.", Some("nod")),
            ("Đúng rồi, bảy ngày.", Some("nod")),
            ("Có chứ!", Some("nod")),
            ("Không, hôm nay thì không.", Some("headshake")),
            ("Chưa, mình chưa biết.", Some("headshake")),
            ("Không sao đâu.", None),
            ("Không có gì!", None),
            ("Có lẽ là thứ Ba.", None),
            ("Hihi, vui ghê.", Some("laugh")),
            ("Cảm ơn bạn nha.", Some("shy")),
            ("Mình khỏe, còn bạn?", None),
            ("Wow, that's a big one.", Some("surprised")),
            ("No way! Really?", Some("surprised")),
            ("Oh no, I'm sorry to hear that.", Some("caring")),
            ("I'm sorry, that sounds hard.", Some("caring")),
            ("Sorry?", Some("confused")),
            ("Sorry about that, it is Tuesday.", Some("caring")),
            ("Sorry for the wait.", Some("caring")),
            ("Sorry I am late.", Some("caring")),
            (
                "Xin l\u{1ed7}i, m\u{1ec1}nh nghe kh\u{f4}ng r\u{f5}.",
                Some("caring"),
            ),
            ("T\u{f4}i xin l\u{1ed7}i nh\u{e9}.", Some("caring")),
            ("Sorry was the only word she knew.", None),
            ("\"Sorry,\" said the fox.", None),
            ("\u{201c}Sorry, I can't,\u{201d} she said.", None),
            ("He said sorry and left.", None),
            ("Sorryness is not a word.", None),
            ("\"Xin l\u{1ed7}i,\" c\u{f4} \u{1ea5}y n\u{f3}i.", None),
            ("Huh?", Some("confused")),
            ("Hmm, let me think.", Some("curious")),
            ("Got it, two minutes.", Some("acknowledge")),
            ("Done! The light is warmer.", Some("acknowledge")),
            ("Yay, that's wonderful!", Some("happy")),
            ("Congratulations on the new job!", Some("happy")),
            ("That's fantastic! I'm so happy for you.", Some("happy")),
            ("That is incredible, well done.", Some("happy")),
            ("That's a hard one.", None),
            ("Good night, sleep well.", Some("sleepy")),
            ("Trời ơi, thật hả?", Some("surprised")),
            ("Được rồi, hai phút nhé.", Some("acknowledge")),
            ("Chúc ngủ ngon nha.", Some("sleepy")),
            ("Doneness matters for steak.", None),
            ("", None),
        ] {
            assert_eq!(cue_for(opening), gesture, "{opening:?}");
        }
    }

    #[test]
    fn the_cue_is_decided_once_an_answer_from_its_first_words() {
        let mut cue = Cue::default();
        // Words arrive in pieces; one word is not yet enough to know.
        assert_eq!(cue.heard(4, "Yes", false), None);
        assert_eq!(cue.heard(4, ", it", false), None);
        assert_eq!(cue.heard(4, " is the", false), Some("nod"));
        assert_eq!(cue.heard(4, " seventh. No, wait.", true), None);
        // A short answer is known at its end.
        assert_eq!(cue.heard(5, "Nope.", true), Some("headshake"));
        // The next answer starts afresh, and most get nothing.
        assert_eq!(cue.heard(6, "Seven days in a week,", false), None);
        assert_eq!(cue.heard(6, " yes.", true), None);
        let mut cue = Cue::default();
        assert_eq!(
            cue.heard(1, "Hello there, friend!", false),
            Some("greeting")
        );
    }

    /// `count` answers with no gesture of their own, `apart_s` seconds
    /// apart, at `level`: the fills they got, by answer.
    fn fills(level: u8, count: u64, apart_s: u64) -> Vec<(u64, &'static str)> {
        let mut cue = Cue::seeded(7);
        cue.level = level;
        (0..count)
            .filter_map(|turn| {
                let at = turn * apart_s * 1_000_000;
                cue.heard_lively(turn, "Seven days in a week, yes.", true, at)
                    .map(|(gesture, fill)| {
                        assert!(fill);
                        (at, gesture)
                    })
            })
            .collect()
    }

    /// Level 1 (and 0, nothing said) fills nothing: the voice as today.
    /// Level 5 fills every answer with none (#8153), never within 8 s of
    /// the last fill and never the same twice in a row; a matched cue is
    /// still sent at every level, and is no fill.
    #[test]
    fn an_answer_with_no_gesture_is_filled_only_above_level_one() {
        for level in [0, 1] {
            assert!(fills(level, 1_000, 30).is_empty(), "level {level}");
        }
        let spaced = fills(5, 1_000, 30);
        assert_eq!(spaced.len(), 1_000);
        let close = fills(5, 1_000, 5);
        // Every other answer 5 s apart: the 8 s gap skips the next.
        assert_eq!(close.len(), 500);
        for pair in close.windows(2).chain(spaced.windows(2)) {
            assert!(pair[1].0 - pair[0].0 >= 8_000_000, "{pair:?}");
            assert_ne!(pair[1].1, pair[0].1, "{pair:?}");
        }
        let half = fills(3, 1_000, 30).len();
        assert!((450..=550).contains(&half), "{half} of 1000");
        assert!(fills(2, 1_000, 30).len() < fills(3, 1_000, 30).len());
        for level in 1..=5 {
            let mut cue = Cue::seeded(7);
            cue.level = level;
            assert_eq!(
                cue.heard_lively(1, "Yes, it is.", true, 0),
                Some(("nod", false))
            );
            // Decided once: the rest of the answer gets nothing more.
            assert_eq!(cue.heard_lively(1, " More.", true, 0), None);
        }
    }

    #[test]
    fn each_answer_is_decided_once_for_the_journal_also_when_it_gets_no_gesture() {
        let mut cue = super::Cue::default();
        assert_eq!(cue.decide(1, "Yes", false, 0, false), None);
        let nod = cue.decide(1, ", I can", false, 0, false).unwrap();
        assert_eq!(nod.gesture, Some(("nod", false)));
        assert_eq!(
            nod.line(1),
            "pai-voice: reply gesture: turn 1 nod (opening)"
        );
        assert_eq!(cue.decide(1, " do that.", true, 0, false), None);

        let none = cue.decide(2, "The kettle is on.", true, 0, false).unwrap();
        assert_eq!(none.gesture, None);
        assert_eq!(
            none.line(2),
            "pai-voice: reply gesture: turn 2 none (no cue)"
        );

        let held = cue.decide(3, "Hello to you.", true, 0, true).unwrap();
        assert_eq!(held.gesture, None);
        assert_eq!(
            held.line(3),
            "pai-voice: reply gesture: turn 3 none (care hold, was greeting)"
        );
    }

    /// The answer's pieces through `Cue::decide`: the journal line of each
    /// answer it speaks of, as text.
    fn journal_of(pieces: &[(&str, bool)], care_holds: bool) -> Vec<String> {
        let mut cue = super::Cue::default();
        let turn = 7;
        pieces
            .iter()
            .filter_map(|&(text, finished)| cue.decide(turn, text, finished, 0, care_holds))
            .map(|reply| reply.line(turn))
            .collect()
    }

    #[test]
    fn an_answer_that_asks_a_question_gets_the_curious_tilt_once() {
        let curious = "pai-voice: reply gesture: turn 7 curious (question)";
        // An opening question that is the whole answer, when it ends.
        assert_eq!(
            journal_of(&[("What do you ", false), ("mean?", true)], false),
            ["pai-voice: reply gesture: turn 7 none (no cue)", curious]
        );
        // Its last, when the answer ends.
        assert_eq!(
            journal_of(
                &[
                    ("The kettle is on and the tea is in the cup. ", false),
                    ("Would you like a biscuit?", true),
                ],
                false
            ),
            ["pai-voice: reply gesture: turn 7 none (no cue)", curious]
        );
        // The whole answer in one piece: one line, the question's.
        assert_eq!(
            journal_of(&[("Which app do you mean?", true)], false),
            [curious]
        );
        // Vietnamese: a question ends in `?` ("khong?" is not a no).
        assert_eq!(
            journal_of(
                &[("B\u{1ea1}n c\u{f3} kh\u{1ecf}e kh\u{f4}ng?", true)],
                false
            ),
            [curious]
        );
        // Care hold: only a nod, so the tilt is held back and told.
        assert_eq!(
            journal_of(&[("Are you sure?", true)], true),
            ["pai-voice: reply gesture: turn 7 none (care hold, was curious)"]
        );
    }

    #[test]
    fn what_only_looks_like_a_question_gets_no_tilt() {
        let none = ["pai-voice: reply gesture: turn 7 none (no cue)"];
        for (what, text) in [
            (
                "a quoted question in a story",
                "\"Where are you?\" he asked the owl.",
            ),
            (
                "a quoted question at its end",
                "The owl asked, \"Who are you?\"",
            ),
            (
                "a curly-quoted question",
                "\u{201c}Is it late?\u{201d} she said, and sat down.",
            ),
            (
                "an opening question that echoes the person, then an answer",
                "Nine plus two? Eleven.",
            ),
            (
                "an opening question, then more words",
                "Really? Tell me more about it.",
            ),
            (
                "a question in the middle",
                "The sun came up. Why? Nobody knows. It was warm.",
            ),
            (
                "a link with a query",
                "Open https://example.test/page?a=1 and read it.",
            ),
            ("a plain statement", "The kettle is on."),
            (
                "a plain Vietnamese no, not opening",
                "T\u{f4}i n\u{f3}i kh\u{f4}ng.",
            ),
            (
                "a statement ending in khong",
                "B\u{1ea1}n th\u{ed}ch n\u{f3} kh\u{f4}ng",
            ),
        ] {
            assert_eq!(journal_of(&[(text, true)], false), none, "{what}: {text}");
        }
        // A plain no stays the shake, and asks for no tilt after it.
        assert_eq!(
            journal_of(&[("Kh\u{f4}ng.", true)], false),
            ["pai-voice: reply gesture: turn 7 headshake (opening)"]
        );
        // An answer whose opening already has a gesture gets no second one.
        assert_eq!(
            journal_of(&[("Yes, of course. Anything else?", true)], false),
            ["pai-voice: reply gesture: turn 7 nod (opening)"]
        );
        // A new answer is judged on its own.
        let mut cue = super::Cue::default();
        assert!(
            cue.decide(1, "Yes, sure. Anything else?", true, 0, false)
                .is_some()
        );
        let second = cue.decide(2, "Anything else?", true, 0, false).unwrap();
        assert_eq!(second.gesture, Some(("curious", false)));
    }

    #[test]
    fn a_gesture_is_asked_of_the_body_in_exactly_this_text() {
        let path = std::env::temp_dir().join(format!("lamp-body-gesture-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let body = UnixDatagram::bind(&path).unwrap();
        body.set_nonblocking(true).unwrap();
        let mut link = BodyLink::to(path.clone()).unwrap();
        link.gesture("nod");
        let mut datagram = [0u8; 64];
        let length = body.recv(&mut datagram).unwrap();
        assert_eq!(&datagram[..length], br#"{"gesture":"nod"}"#);
        link.lively_gesture("curious");
        let length = body.recv(&mut datagram).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            &datagram[..length],
            br#"{"gesture":"curious","lively":true}"#
        );
    }

    #[test]
    fn the_eyes_are_told_yes_twice_a_second_and_no_once_at_once() {
        let (root, bus, mut eyes) = eyes_bus("twice");
        let mut link = EyesLink::on(bus);
        // Every 10 ms for a second and a quarter while permitted, then not.
        for step in 0..125u64 {
            link.permit(true, step * 10_000);
        }
        for step in 125..200u64 {
            link.permit(false, step * 10_000);
        }
        link.permit(true, 2_000_000);
        let told = settled(&mut eyes);
        drop((link, eyes));
        std::fs::remove_dir_all(&root).unwrap();
        // The yes after the no stops its repeats (one may have gone first).
        assert_eq!(folded(told), vec![YES, YES, YES, NO, YES]);
    }

    /// One turn: heard, thought about, perhaps answered, then over.
    fn turn(attention: &mut Attention, now: &mut u64, id: u64, answered: bool) {
        for step in 0..3 {
            *now += 500_000;
            attention.observe(Some((id, answered && step == 2)), *now);
        }
        *now += 500_000;
        attention.observe(None, *now);
    }

    #[test]
    fn the_head_settles_after_two_turns_it_did_not_answer_and_comes_back_for_one_it_does() {
        let mut attention = Attention::default();
        let mut now = 0;
        assert!(!attention.settled());
        turn(&mut attention, &mut now, 1, false);
        assert!(!attention.settled(), "one sentence is not a conversation");
        turn(&mut attention, &mut now, 2, false);
        assert!(attention.settled());
        // Spoken to: the answer arrives and the head is free again at once,
        // while that turn is still in progress.
        attention.observe(Some((3, false)), now + 1);
        assert!(attention.settled());
        attention.observe(Some((3, true)), now + 2);
        assert!(!attention.settled());
        turn(&mut attention, &mut now, 3, true);
        assert!(!attention.settled());
        // One turn replacing another before any answer counts each of them.
        attention.observe(Some((4, false)), now + 3);
        attention.observe(Some((5, false)), now + 4);
        attention.observe(None, now + 5);
        assert!(attention.settled());
    }

    #[test]
    fn a_room_is_busy_after_three_things_unanswered_until_the_lamp_answers_or_it_goes_quiet() {
        let mut room = Attention::default();
        let mut now = 0;
        turn(&mut room, &mut now, 1, false);
        turn(&mut room, &mut now, 2, false);
        assert!(!room.busy(), "a person who paused twice is not a busy room");
        turn(&mut room, &mut now, 3, false);
        assert!(room.busy());
        // The question put to the lamp in that room: busy while it waits
        // for its own answer, and not once the answer has begun.
        room.observe(Some((4, false)), now + 1);
        assert!(room.busy());
        room.observe(Some((4, true)), now + 2);
        assert!(!room.busy());
        turn(&mut room, &mut now, 4, true);
        turn(&mut room, &mut now, 5, false);
        assert!(!room.busy());
        // Left alone for half a minute, it is no longer busy either.
        turn(&mut room, &mut now, 6, false);
        turn(&mut room, &mut now, 7, false);
        assert!(room.busy());
        room.observe(None, now + FORGET_US);
        assert!(!room.busy());
    }

    #[test]
    fn a_room_busy_lately_stays_so_for_three_minutes_after_it_was_last_busy() {
        let mut room = Attention::default();
        let mut now = 0;
        assert!(!room.busy_lately(now));
        for id in 1..=3 {
            turn(&mut room, &mut now, id, false);
        }
        assert!(room.busy() && room.busy_lately(now));
        let busy_at = now;
        // The lamp's own line is heard: an answer, so no longer busy now.
        room.observe(Some((4, true)), busy_at + 1);
        assert!(!room.busy());
        assert!(room.busy_lately(busy_at + 30_000_000));
        assert!(!room.busy_lately(busy_at + 181_000_000));
    }

    #[test]
    fn half_a_minute_of_quiet_gives_the_next_voice_the_head_again() {
        let mut attention = Attention::default();
        for id in 1..=3 {
            attention.observe(Some((id, false)), id * 1_000_000);
            attention.observe(None, id * 1_000_000 + 500_000);
        }
        assert!(attention.settled());
        attention.observe(None, 3_500_000 + FORGET_US - 1);
        assert!(attention.settled());
        attention.observe(None, 3_500_000 + FORGET_US);
        assert!(!attention.settled());
        // A long turn is not quiet.
        let mut attention = Attention::default();
        attention.observe(Some((1, false)), 0);
        attention.observe(None, 1);
        attention.observe(Some((2, false)), 2);
        attention.observe(Some((2, false)), 2 + 2 * FORGET_US);
        attention.observe(None, 3 + 2 * FORGET_US);
        assert!(attention.settled());
    }
    use std::sync::atomic::{AtomicU32, Ordering};

    fn listener() -> (UnixDatagram, PathBuf) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "lamp-body-{}-{}.sock",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let socket = UnixDatagram::bind(&path).unwrap();
        socket.set_nonblocking(true).unwrap();
        (socket, path)
    }

    fn received(socket: &UnixDatagram) -> Vec<String> {
        let mut messages = Vec::new();
        let mut bytes = [0u8; 128];
        while let Ok(length) = socket.recv(&mut bytes) {
            messages.push(String::from_utf8(bytes[..length].to_vec()).unwrap());
        }
        messages
    }

    #[test]
    fn each_mood_is_told_at_once_and_an_unchanged_one_only_now_and_then() {
        let (socket, path) = listener();
        let mut link = BodyLink::to(path.clone()).unwrap();
        link.tell(None, 0, 1_000);
        link.tell(Some(RingPhase::Listening), 90, 1_001);
        // The same mood again within the interval: not repeated.
        link.tell(Some(RingPhase::Listening), 200, 20_000);
        link.tell(Some(RingPhase::Listening), 210, 41_001);
        link.tell(Some(RingPhase::Waiting), 0, 41_002);
        link.tell(Some(RingPhase::Speaking), 255, 41_003);
        assert_eq!(
            received(&socket),
            [
                r#"{"mood":"resting","level":0}"#,
                r#"{"mood":"listening","level":90}"#,
                r#"{"mood":"listening","level":210}"#,
                r#"{"mood":"thinking","level":0}"#,
                r#"{"mood":"speaking","level":255}"#,
            ]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_body_that_is_not_there_changes_nothing() {
        let (socket, path) = listener();
        drop(socket);
        std::fs::remove_file(&path).unwrap();
        let mut link = BodyLink::to(path).unwrap();
        for at in 0..100 {
            link.tell(Some(RingPhase::Speaking), 255, 1 + at * 50_000);
        }
    }
}
