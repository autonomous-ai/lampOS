//! What the voice says on the lamp's bus (`docs/bus.md`): what it is doing,
//! what it heard and what it said.
//!
//! The bus never holds a publisher up: a send is non-blocking, and one that
//! nobody takes costs nothing. So this is called from the coordinator's own
//! loop, and nothing here can fail the voice: a bus that cannot be used is
//! said once at start, and after that every error is dropped.
//!
//! Three topics, with the types of `lamp-msgs`:
//!
//! - `voice/state`: resting, listening, thinking or speaking. When it
//!   changes, and once a second so that a subscriber can tell a voice that
//!   is resting from one that has gone.
//! - `voice/heard`: the provider's text of what a person said, in pieces as
//!   it comes, with the number of the turn whose input began last before
//!   it. Between things said the voice says once a second that it is still
//!   there, on this topic and the next.
//! - `voice/said`: the provider's text of what the lamp said, with the
//!   number of the request it answered.
//!
//! A fourth, `room/state` (quiet, busy or not known), comes from the
//! provider worker, which is where the room is judged
//! ([`crate::room_told`]): [`RoomOut`], given the bus's root by a flag,
//! since a worker is started with no environment.
//!
//! The text is what the provider wrote down, which is not always what was
//! said. It stays on this machine: the bus's root is a directory in memory
//! that only the lamp's own programs can enter.
use crate::ring_wire::RingPhase;
use pai_bus::{Bus, Publisher};
use pai_msgs::{
    LineBy, LineSource, LinkFault, Room, RoomState, SaidLine, Speech, TurnVerdict, Voice,
    VoiceDecision, VoiceLink, VoiceRemarked, VoiceState, VoiceTurn,
};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Where the coordinator reads whether to publish. `on` only. The root is
/// the bus's own to say (`PAI_BUS_ROOT`, or `/run/pai-bus`).
pub const ENVIRONMENT: &str = "PAI_BUS";
/// The name the voice publishes under.
pub const SOURCE: &str = "voice";
/// An unchanged state is said again this often.
const REPEAT_US: u64 = 1_000_000;

/// The provider worker's flag for the bus's root, followed by the path.
pub const ROOT_FLAG: &str = "--bus-root";

/// The provider worker's arguments for what the environment says: the
/// bus's root, if the voice publishes at all.
pub fn worker_arguments_from_environment() -> Vec<String> {
    worker_arguments(
        pai_env::var(ENVIRONMENT).ok().as_deref(),
        pai_env::var("PAI_BUS_ROOT").ok().as_deref(),
    )
}

fn worker_arguments(switch: Option<&str>, root: Option<&str>) -> Vec<String> {
    if switch != Some("on") {
        return Vec::new();
    }
    let root = root
        .filter(|root| Path::new(root).is_absolute())
        .unwrap_or("/run/pai-bus");
    vec![ROOT_FLAG.to_owned(), root.to_owned()]
}

/// Take a leading `--bus-root PATH` off a worker's flags.
pub fn take_root(flags: &[String]) -> io::Result<(Option<PathBuf>, &[String])> {
    match flags {
        [flag, root, rest @ ..] if flag == ROOT_FLAG => {
            if !Path::new(root).is_absolute() {
                return Err(io::Error::other("--bus-root must be absolute"));
            }
            Ok((Some(PathBuf::from(root)), rest))
        }
        [flag] if flag == ROOT_FLAG => Err(io::Error::other("--bus-root needs a path")),
        _ => Ok((None, flags)),
    }
}

/// How the room is, from the process that judges it.
pub struct RoomOut {
    room: Publisher,
    last: Option<(crate::room_told::Room, Option<bool>, u64)>,
}

impl RoomOut {
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            room: bus.publisher_declared(RoomState::TOPIC, &RoomState::declaration(), SOURCE)?,
            last: None,
        })
    }

    /// Call every tick: it publishes when the room changes, and once a
    /// second says it again. Said again and not only kept alive: a reader
    /// that acts on a quiet room (`docs/expression.md`) takes a judgement
    /// a few seconds old as no judgement, and the room is judged all the
    /// time whether or not it changes.
    pub fn tell(&mut self, room: crate::room_told::Room, now_us: u64) {
        self.tell_with(room, None, now_us);
    }

    /// [`Self::tell`] with the one-face rule's record of another voice in the
    /// conversation, when something tracks it (`None`: nothing does).
    pub fn tell_with(
        &mut self,
        room: crate::room_told::Room,
        another_voice: Option<bool>,
        now_us: u64,
    ) {
        if self.last.is_some_and(|(told, voice, at)| {
            told == room && voice == another_voice && now_us.saturating_sub(at) < REPEAT_US
        }) {
            return;
        }
        self.last = Some((room, another_voice, now_us));
        let state = match room {
            crate::room_told::Room::Unknown => Room::Unknown,
            crate::room_told::Room::Quiet => Room::Quiet,
            crate::room_told::Room::Busy => Room::Busy,
        };
        crate::bus_out::loud(
            self.room.publish_json(
                now_us,
                &RoomState {
                    state,
                    another_voice,
                },
            ),
            self.room.topic(),
        );
    }
}

/// Each turn's verdict (`voice/turn`, #1155), from the process that
/// reaches it: answered, or its answer held back as not said to the lamp.
/// The Policy's hello counts only turns to the lamp toward its quiet.
pub struct TurnOut {
    turn: Publisher,
}

impl TurnOut {
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            turn: bus.publisher_declared(VoiceTurn::TOPIC, &VoiceTurn::declaration(), SOURCE)?,
        })
    }

    /// Says `request`'s verdict, once, as it is reached. A send that
    /// fails changes nothing for the voice.
    pub fn tell(&mut self, request: u64, verdict: TurnVerdict, now_us: u64) {
        crate::bus_out::loud(
            self.turn
                .publish_json(now_us, &VoiceTurn { request, verdict }),
            self.turn.topic(),
        );
    }
}

/// Each turn's decision (`voice/decision`, #7267): answered with its
/// tools' names, a hand-over's step with its task's number, or held back.
/// Names and numbers only, so it goes whenever the bus is on.
pub struct DecisionOut {
    decision: Publisher,
    /// The newest hand-over's step said, for its turn's end.
    handed: Option<VoiceDecision>,
}

impl DecisionOut {
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            decision: bus.publisher_declared(
                VoiceDecision::TOPIC,
                &VoiceDecision::declaration(),
                SOURCE,
            )?,
            handed: None,
        })
    }

    /// Says `decision`, once ([`keeping_hand_over`]). One its own check
    /// refuses is not sent; a send that fails changes nothing for the voice.
    pub fn tell(&mut self, decision: &VoiceDecision, now_us: u64) {
        let decision = keeping_hand_over(&mut self.handed, decision.clone());
        if decision.check().is_ok() {
            crate::bus_out::loud(
                self.decision.publish_json(now_us, &decision),
                self.decision.topic(),
            );
        }
    }
}

/// Each answered or failed turn's exchange with the model
/// (`voice/exchange`, #9211): on the bus with no words, ever (its calls'
/// names and its stages' times), since any lamp part may subscribe there;
/// its words, for a turn the lamp answered only, handed to `words`:
/// pai-peek's words socket, which takes them only while it is in monitor mode and only for a listener the kernel names pai-peek
/// (`pai_ipc::monitor::send_words`).
pub struct ExchangeOut {
    exchange: Publisher,
    words: Box<dyn FnMut(&pai_msgs::VoiceExchange) + Send>,
}

impl ExchangeOut {
    pub fn on(root: &Path) -> io::Result<Self> {
        Self::with_words(root, |exchange| {
            pai_ipc::monitor::send_words(pai_msgs::VoiceExchange::TOPIC, || {
                serde_json::to_value(exchange).ok()
            });
        })
    }

    /// Its words handed to `words` in place of pai-peek's socket.
    pub fn with_words(
        root: &Path,
        words: impl FnMut(&pai_msgs::VoiceExchange) + Send + 'static,
    ) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            exchange: bus.publisher_declared(
                pai_msgs::VoiceExchange::TOPIC,
                &pai_msgs::VoiceExchange::declaration(),
                SOURCE,
            )?,
            words: Box::new(words),
        })
    }

    /// Says `exchange`: its words to `words` only when the lamp `answered`
    /// the turn and they were kept, then the bus's copy with none. One its
    /// own check refuses is not sent; a send that fails changes nothing
    /// for the voice.
    pub fn tell(&mut self, exchange: pai_msgs::VoiceExchange, answered: bool, now_us: u64) {
        if exchange.check().is_err() {
            return;
        }
        let bare = exchange.clone().without_words();
        if answered && exchange != bare {
            (self.words)(&exchange);
        }
        crate::bus_out::loud(
            self.exchange.publish_json(now_us, &bare),
            self.exchange.topic(),
        );
    }
}

/// The decision to say for `decision`, `handed` the newest hand-over's
/// step said. A turn that handed work over ends as that hand-over, with the
/// turn's tools, time and host added, never as `answered`: the latest
/// decision of a request wins, so its `answered` would hide the hand-over
/// (Seventh's read on #7288).
fn keeping_hand_over(handed: &mut Option<VoiceDecision>, decision: VoiceDecision) -> VoiceDecision {
    match decision.kind {
        pai_msgs::DecisionKind::Handed => {
            *handed = Some(decision.clone());
            decision
        }
        pai_msgs::DecisionKind::Answered => {
            match handed.take_if(|step| step.request == decision.request) {
                Some(step) => VoiceDecision {
                    tools: decision.tools,
                    first_reply_ms: decision.first_reply_ms,
                    host_request: decision.host_request,
                    ..step
                },
                None => decision,
            }
        }
        _ => decision,
    }
}

/// A line held as a remark about the lamp (`voice/remarked`, #4175), for
/// Expression's small glance: its request's number alone.
pub struct RemarkOut {
    remarked: Publisher,
}

impl RemarkOut {
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            remarked: bus.publisher_declared(
                VoiceRemarked::TOPIC,
                &VoiceRemarked::declaration(),
                SOURCE,
            )?,
        })
    }

    /// Says that `request` was held as a remark. A send that fails changes
    /// nothing for the voice.
    pub fn tell(&mut self, request: u64, now_us: u64) {
        crate::bus_out::loud(
            self.remarked
                .publish_json(now_us, &VoiceRemarked { request }),
            self.remarked.topic(),
        );
    }
}

/// Where the coordinator reads whether what the microphone hears goes on
/// the bus. `on` only, and only with [`ENVIRONMENT`] on as well. Its own
/// switch, off unless someone set it: this is the one topic that carries
/// sound, and with it any program of the lamp's group can hear the room.
pub const AUDIO_ENVIRONMENT: &str = "PAI_BUS_AUDIO";
/// The samples of one message: 20 ms at 16 kHz, as the topic promises.
const AUDIO_BLOCK_BYTES: usize = 640;

/// What the microphone hears, for a part of the lamp that listens for
/// itself (`mic1/audio` or `mic2/audio`, `pai_msgs::Audio`): the sound as
/// the voice hears it, after its echo canceller, 16 kHz, one channel,
/// 20 ms to a message. Only what the voice was given: with the microphone
/// closed there is nothing to publish, and nothing is.
pub struct MicOut {
    audio: Publisher,
    held: Vec<u8>,
    sequence: u64,
    alive_at_us: u64,
}

impl MicOut {
    /// The publisher for the microphone called `microphone` (`mic1`,
    /// `mic2`), if both switches say `on` and the bus can be used. A bus
    /// that cannot is said once and the voice goes on without.
    pub fn from_environment(microphone: &str) -> Option<Self> {
        let on = |name| pai_env::var(name).ok().as_deref() == Some("on");
        if !(on(ENVIRONMENT) && on(AUDIO_ENVIRONMENT)) {
            return None;
        }
        match Bus::from_environment().and_then(|bus| Self::on(&bus, microphone)) {
            Ok(out) => Some(out),
            Err(error) => {
                eprintln!("pai-voice: the microphone's sound is not published on the bus: {error}");
                None
            }
        }
    }

    pub fn on(bus: &Bus, microphone: &str) -> io::Result<Self> {
        let topic = pai_msgs::Audio::TOPICS
            .into_iter()
            .find(|topic| topic.strip_suffix("/audio") == Some(microphone))
            .ok_or_else(|| io::Error::other("no audio topic for that microphone"))?;
        Ok(Self {
            audio: bus.publisher_declared(topic, &pai_msgs::Audio::declaration(), SOURCE)?,
            held: Vec::with_capacity(AUDIO_BLOCK_BYTES * 2),
            sequence: 0,
            alive_at_us: 0,
        })
    }

    /// One block the voice was given, 10 ms of it. Every second block
    /// makes a message. Nothing waits for a listener, and a bus that
    /// fails costs the sound of that message and nothing else.
    pub fn block(&mut self, samples: &[i16], now_us: u64) {
        for sample in samples {
            self.held.extend_from_slice(&sample.to_le_bytes());
        }
        while self.held.len() >= AUDIO_BLOCK_BYTES {
            let header = pai_msgs::Audio {
                sample_rate: 16_000,
                channels: 1,
                sample_format: pai_msgs::Audio::S16LE.into(),
                sequence: self.sequence,
            };
            self.sequence += 1;
            if let Ok(payload) = header.block(&self.held[..AUDIO_BLOCK_BYTES]) {
                let _ = self
                    .audio
                    .publish_bytes(now_us, pai_msgs::Audio::ENCODING, &payload);
            }
            self.held.drain(..AUDIO_BLOCK_BYTES);
            self.alive_at_us = now_us;
        }
    }

    /// Call every tick. With the microphone closed nothing is published,
    /// and this is what says the voice is still there.
    pub fn tick(&mut self, now_us: u64) {
        if now_us.saturating_sub(self.alive_at_us) >= 1_000_000 {
            self.alive_at_us = now_us;
            let _ = self.audio.alive();
        }
    }
}

/// The lamp's name, heard in the room's sound by the part that listens
/// for it (`name/heard`, `docs/name.md`): for the rule that decides
/// whether an answer is played (`crate::attention`).
pub struct NameIn {
    heard: pai_bus::Subscriber,
    looked_at_us: Option<u64>,
}

/// The bus is looked at for a hearing this often. A hearing is said a
/// tenth of a second or more after the name began, and it is dated from
/// when it began, so this adds nothing that matters to the rule.
const NAME_LOOK_EVERY_US: u64 = 20_000;

impl NameIn {
    pub fn on(root: &Path) -> io::Result<Self> {
        Self::on_topic(root, pai_msgs::NameHeard::TOPIC)
    }

    /// The same for `topic`: `name/heard`, each hearing when it is over, or
    /// `name/rising`, its first sign as the name is said (#782).
    pub fn on_topic(root: &Path, topic: &str) -> io::Result<Self> {
        Self::on_topic_as(root, topic, SOURCE)
    }

    /// The same as subscriber `name`, for a second reader of a topic
    /// another of the voice's own already reads as `voice`.
    pub fn on_topic_as(root: &Path, topic: &str, name: &str) -> io::Result<Self> {
        let kind = if topic == pai_msgs::StopHeard::TOPIC {
            pai_msgs::StopHeard::TYPE
        } else {
            pai_msgs::NameHeard::TYPE
        };
        Ok(Self {
            heard: Bus::new(root)?.subscribe_typed(topic, name, kind)?,
            looked_at_us: None,
        })
    }

    /// The subscriber, if the bus is switched on and can be used. A bus
    /// that cannot is said once and the voice goes on without.
    pub fn from_environment() -> Option<Self> {
        Self::from_environment_on(pai_msgs::NameHeard::TOPIC)
    }

    /// The same for `topic`.
    pub fn from_environment_on(topic: &str) -> Option<Self> {
        Self::from_environment_as(topic, SOURCE)
    }

    /// The same as subscriber `name`.
    pub fn from_environment_as(topic: &str, name: &str) -> Option<Self> {
        if pai_env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        let root = pai_env::var_os(pai_bus::ROOT_VARIABLE)
            .filter(|root| !root.is_empty())
            .unwrap_or_else(|| pai_bus::DEFAULT_ROOT.into());
        match Self::on_topic_as(Path::new(&root), topic, name) {
            Ok(names) => Some(names),
            Err(error) => {
                eprintln!("pai-voice: the lamp's name is not taken from the bus: {error}");
                None
            }
        }
    }

    /// When the newest hearing since the last look began, by the clock
    /// `now_us` is of, if there was one. Never waits, and looks at the
    /// bus at most every 20 ms however often it is called.
    pub fn newest(&mut self, now_us: u64) -> Option<u64> {
        self.newest_scored(now_us).map(|(began, _)| began)
    }

    /// The same, with the hearing's score.
    pub fn newest_scored(&mut self, now_us: u64) -> Option<(u64, f32)> {
        if self
            .looked_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < NAME_LOOK_EVERY_US)
        {
            return None;
        }
        self.looked_at_us = Some(now_us);
        let mut newest: Option<(u64, f32)> = None;
        for _ in 0..8 {
            let Ok(Some(message)) = self.heard.recv(std::time::Duration::ZERO) else {
                break;
            };
            // A stop word's hearing (`stop/heard`) is the same score and
            // age as the name's.
            let heard = message
                .parse::<pai_msgs::NameHeard>()
                .map(|heard| (heard.score, heard.ago_ms))
                .or_else(|_| {
                    message
                        .parse::<pai_msgs::StopHeard>()
                        .map(|heard| (heard.score, heard.ago_ms))
                });
            if let Ok((score, ago_ms)) = heard {
                let began = now_us.saturating_sub(u64::from(ago_ms) * 1_000);
                if newest.is_none_or(|(before, _)| began >= before) {
                    newest = Some((began, score));
                }
            }
        }
        newest
    }
}

/// The lamp's head tapped or its button pressed ([`is_tap`]), from `--touch`
/// Controls (`controls/touch`, #711, #9641), for the rule that decides whether an answer is played
/// (`crate::attention`): a tap asks the lamp to listen.
pub struct TapsIn {
    touches: pai_bus::Subscriber,
    /// Where `voice/state` is read: whether the lamp was speaking.
    bus: Bus,
    looked_at_us: Option<u64>,
    /// The newest tap taken: its Controls session and event sequence.
    taken: Option<(String, u64)>,
    /// When this reader last saw the voice speaking.
    speaking_seen_us: Option<u64>,
}

/// A tap let go longer ago than this, by the time it is read, is not taken.
const TAP_FRESH_US: u64 = 2_000_000;

/// A tap whose hand arrived no later than this after the voice was last
/// seen speaking stopped the lamp: two looks at `voice/state`.
const STOPPED_SPEECH_US: u64 = 2 * NAME_LOOK_EVERY_US;

impl TapsIn {
    pub fn on(root: &Path) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        Ok(Self {
            touches: bus.subscribe_typed(
                pai_msgs::TouchEvent::TOPIC,
                SOURCE,
                pai_msgs::TouchEvent::TYPE,
            )?,
            bus,
            looked_at_us: None,
            taken: None,
            speaking_seen_us: None,
        })
    }

    /// When the newest tap since the last look was let go, by
    /// Controls' clock, which is this machine's monotonic clock. Never waits,
    /// and looks at the bus at most every 20 ms however often it is called.
    pub fn newest(&mut self, now_us: u64) -> Option<u64> {
        if self
            .looked_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < NAME_LOOK_EVERY_US)
        {
            return None;
        }
        self.looked_at_us = Some(now_us);
        // Whether the lamp is speaking, each look: a tap whose hand arrived
        // while it was stopped it, and is no call (the reviewer on #1107;
        // the head's "hm?" holds back the same way, `head_cue::may_hum`).
        if self
            .bus
            .latest(VoiceState::TOPIC)
            .ok()
            .flatten()
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<VoiceState>().ok())
            .is_some_and(|voice| voice.state == Voice::Speaking)
        {
            self.speaking_seen_us = Some(now_us);
        }
        let mut newest = None;
        for _ in 0..8 {
            let Ok(Some(message)) = self.touches.recv(std::time::Duration::ZERO) else {
                break;
            };
            if let Some(released) = self.tap(&message, now_us) {
                newest = Some(newest.map_or(released, |before: u64| before.max(released)));
            }
        }
        newest
    }

    fn tap(&mut self, message: &pai_bus::Message, now_us: u64) -> Option<u64> {
        let event = message.parse::<pai_msgs::TouchEvent>().ok()?;
        let released = event.released_us?;
        let identity = (event.session_id.clone(), event.stamp.sequence);
        let fresh = !message.expired
            && message.header.source == "controls"
            && event.check().is_ok()
            && event.enabled
            && is_tap(&event)
            && released <= now_us
            && now_us - released < TAP_FRESH_US
            && self.taken.as_ref() != Some(&identity);
        if fresh
            && self
                .speaking_seen_us
                .is_some_and(|seen| seen.saturating_add(STOPPED_SPEECH_US) >= event.began_us)
        {
            self.taken = Some(identity);
            eprintln!("pai-voice provider: a tap that stopped the lamp's speech is no call");
            return None;
        }
        fresh.then(|| {
            self.taken = Some(identity);
            released
        })
    }
}

/// A tap for [`TapsIn`]: a head Tap, or a press of the primary button let
/// go under its 2 s hold (#9641, the lead): Controls' Tap for the button, a
/// Stop by its own rule. Its holds (the mute from 2 s, the shutdown from 5 s)
/// are Holds and never calls.
fn is_tap(event: &pai_msgs::TouchEvent) -> bool {
    use pai_msgs::{TouchGesture, TouchSource};
    event.gesture == TouchGesture::Tap
        && matches!(event.source, TouchSource::Head | TouchSource::Primary)
}

/// Controls' event for the primary button pressed at `began_us` and let go
/// `held_us` later, for tests: a Tap under 2 s, else the mute's Hold.
#[cfg(test)]
pub(crate) fn test_button_press(
    began_us: u64,
    held_us: u64,
    sequence: u64,
) -> pai_msgs::TouchEvent {
    use pai_msgs::{TouchGesture, TouchIntent, TouchSource};
    let (_, touches) = crate::hand_controls::test_head_touch("boot", began_us);
    let mut press = touches[0].clone();
    press.source = TouchSource::Primary;
    press.name = "primary".into();
    press.began_us = began_us;
    press.observed_us = began_us + held_us;
    press.released_us = Some(press.observed_us);
    press.stamp.at_us = press.observed_us;
    press.stamp.sequence += sequence;
    (press.active_mask, press.active_names) = (0, Vec::new());
    let (gesture, intent) = if held_us < 2_000_000 {
        (TouchGesture::Tap, TouchIntent::Stop)
    } else {
        (TouchGesture::Hold, TouchIntent::SoftwareMute)
    };
    press.gesture = gesture;
    (press.when_speaking, press.when_quiet) = (intent, intent);
    press.when_asleep = Some(intent);
    press.check().unwrap();
    press
}

/// How the room is, as the provider worker last published it
/// (`room/state`, [`RoomOut`]): unknown when nothing was in the last
/// [`ROOM_FRESH_MS`]. `room/state` carries no expiry, and a worker that has
/// stopped (when the second route stands in for Gemini's) leaves its last
/// room kept however old.
pub fn room_now(bus: &Bus) -> crate::room_told::Room {
    room_and_voice_now(bus).0
}

/// [`room_now`] with the tracker's word on another voice in the conversation
/// (`RoomState::another_voice`), aged the same way: `None` when it is old,
/// absent, or the room is unknown.
pub fn room_and_voice_now(bus: &Bus) -> (crate::room_told::Room, Option<bool>) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis().try_into().unwrap_or(u64::MAX));
    bus.latest(RoomState::TOPIC)
        .ok()
        .flatten()
        .filter(|message| !message.expired)
        .and_then(|message| {
            let told = message.parse::<RoomState>().ok()?;
            let room = room_at(told.state, message.header.at_unix_ms, now_ms);
            let voice = told
                .another_voice
                .filter(|_| room != crate::room_told::Room::Unknown);
            Some((room, voice))
        })
        .unwrap_or((crate::room_told::Room::Unknown, None))
}

/// [`RoomOut`] says the room again every second; a value this old says
/// nothing of now.
pub const ROOM_FRESH_MS: u64 = 3_000;

/// A published room stamped `at_ms`, read at `now_ms` (both wall clock).
fn room_at(state: Room, at_ms: u64, now_ms: u64) -> crate::room_told::Room {
    if now_ms.saturating_sub(at_ms) > ROOM_FRESH_MS {
        return crate::room_told::Room::Unknown;
    }
    match state {
        Room::Unknown => crate::room_told::Room::Unknown,
        Room::Quiet => crate::room_told::Room::Quiet,
        Room::Busy => crate::room_told::Room::Busy,
    }
}

/// Whether the eyes see someone turned to the lamp now
/// (`humans/faces/tracked`, `docs/eyes.md`): true when a face in their
/// newest look is, false when that look saw nobody turned to it, nothing
/// when they have said nothing still fresh (not running, the camera closed,
/// the look older than its two seconds).
pub fn someone_turned_to_lamp(bus: &Bus) -> Option<bool> {
    let message = bus.latest(pai_msgs::Faces::TOPIC).ok()??;
    turned_in(&message)
}

fn turned_in(message: &pai_bus::Message) -> Option<bool> {
    if message.expired {
        return None;
    }
    let faces = message.parse::<pai_msgs::Faces>().ok()?;
    Some(faces.faces.iter().any(|face| face.facing == Some(true)))
}

/// Whether the eyes' newest fresh look has someone in view and nobody turned
/// to the lamp: a face seen turned away, none turned to it. A line said to
/// nobody then is people talking to each other (`PAI_NAME_OR_FOLLOW_UP`,
/// `room_told::RoomTold::seen_talking`); with nobody in view it may be one
/// person whose face the eyes don't see.
pub fn someone_in_view_turned_away(bus: &Bus) -> bool {
    let Ok(Some(message)) = bus.latest(pai_msgs::Faces::TOPIC) else {
        return false;
    };
    if message.expired {
        return false;
    }
    message.parse::<pai_msgs::Faces>().is_ok_and(|faces| {
        faces.faces.iter().any(|face| face.facing == Some(false))
            && !faces.faces.iter().any(|face| face.facing == Some(true))
    })
}

/// How many faces the eyes see now (`humans/faces/tracked`), turned to the
/// lamp or not, as people at the lamp (`PAI_FACES_AT_DESK_ONLY`,
/// [`crate::known_faces::people_at_lamp`]): in their newest look, nothing when they have said nothing
/// still fresh, as [`someone_turned_to_lamp`] reads them. Two or more is
/// people together at the lamp: the room is busy at once
/// (`PAI_NAME_OR_FOLLOW_UP`, `room_told::RoomTold::two_people`), and a line
/// cut short is not joined with the next on no other sign
/// (`PAI_JOIN_CUT_WORDS`). The second route reads it once a verdict for
/// both.
pub fn faces_in_view(bus: &Bus) -> Option<usize> {
    let message = bus.latest(pai_msgs::Faces::TOPIC).ok()??;
    if message.expired {
        return None;
    }
    Some(crate::known_faces::people_at_lamp(
        &message.parse::<pai_msgs::Faces>().ok()?,
    ))
}

/// The link to the speech service may be down this long before the voice
/// says anything is the matter. It is down for a second or two each time
/// the voice starts and each time the service renews its session, which
/// is the link working as it should.
pub const LINK_GRACE_US: u64 = 5_000_000;

/// The voice's own report (`diagnostics`): well while it can reach the
/// speech service, or has only just lost it. A voice mic waited for at the
/// latest capture start (#1178) is said in its message, so `pai-health`
/// names it until the next capture start: alone while well, after the
/// link's warning otherwise.
pub fn health(
    link_up: bool,
    down_for_us: u64,
    refusal: Option<crate::provider_worker::Fault>,
    mic_at_start: Option<crate::wire::OpenWaited>,
) -> pai_msgs::Diagnostic {
    use crate::provider_worker::Fault;
    use pai_msgs::{Diagnostic, Level};
    let well = |link: &str| match mic_at_start {
        Some(waited) => Diagnostic::new(Level::Ok, SOURCE, &waited.plain()).with("link", link),
        None => Diagnostic::ok(SOURCE).with("link", link),
    };
    // Refused, not unreachable (#2231): said at once and as it is, so a
    // person knows what the lamp needs rather than that it keeps trying.
    let refused = match refusal {
        _ if link_up => None,
        Some(Fault::Authentication) => Some((
            "the speech service refused this lamp's key: it needs a working key, from setup or the app's own keys",
            "key",
        )),
        Some(Fault::QuotaExceeded) => Some((
            "the speech service refuses this lamp for now (its allowance is used up); it asks again in a few minutes",
            "limited",
        )),
        Some(Fault::RateLimited) => Some((
            "the speech service is busy and turns this lamp away for now; it asks again shortly",
            "limited",
        )),
        _ => None,
    };
    if let Some((message, refused)) = refused {
        let message = match mic_at_start {
            Some(waited) => format!("{message}; {}", waited.plain()),
            None => message.to_owned(),
        };
        return Diagnostic::new(Level::Warn, SOURCE, &message)
            .with("link", "refused")
            .with("refused", refused);
    }
    if link_up {
        well("ready")
    } else if down_for_us < LINK_GRACE_US {
        well("connecting")
    } else {
        let message = "it cannot reach the speech service, and keeps trying";
        let message = match mic_at_start {
            Some(waited) => format!("{message}; {}", waited.plain()),
            None => message.to_owned(),
        };
        Diagnostic::new(Level::Warn, SOURCE, &message)
            .with("link", "down")
            .with("down_for_s", down_for_us / 1_000_000)
    }
}

/// The voice's report with, while `off`, that the light ring faulted past
/// its restarts and stays off this session (#1620): a warning, with the
/// fact `ring` = `off`. The voice goes on; what else is said comes after.
pub fn ring_off(report: pai_msgs::Diagnostic, off: bool) -> pai_msgs::Diagnostic {
    use pai_msgs::{Diagnostic, Level};
    if !off {
        return report;
    }
    let said = "the light ring faulted and stays off until the voice starts again";
    let message = if report.message.is_empty() {
        said.to_owned()
    } else {
        format!("{said}; {}", report.message)
    };
    let level = match report.level {
        Level::Ok => Level::Warn,
        level => level,
    };
    let mut out = Diagnostic::new(level, SOURCE, &message);
    out.values = report.values;
    out.with("ring", "off")
}

/// The voice's report with, while `refused`, that a voice service (speech to text, the chat or speech) refused
/// this lamp's key turn after turn though the link is up (#2231,
/// `coordinator::key_refusals`): a warning, with `refused` = `key`. What
/// was wrong before is said after it.
pub fn chat_key_refused(report: pai_msgs::Diagnostic, refused: bool) -> pai_msgs::Diagnostic {
    use pai_msgs::{Diagnostic, Level};
    if !refused {
        return report;
    }
    let said = "a voice service refused this lamp's key: it needs a working key, from setup or the app's own keys";
    let message = if report.message.is_empty() {
        said.to_owned()
    } else {
        format!("{said}; {}", report.message)
    };
    let level = match report.level {
        Level::Ok => Level::Warn,
        level => level,
    };
    let mut out = Diagnostic::new(level, SOURCE, &message);
    out.values = report.values;
    out.with("refused", "key")
}

/// The voice's report with the linked records it could not save because
/// their outbox was full (the linked-service memory plan, slice 2): a fact,
/// `linked_dropped`, beside it once any went, its level unchanged.
pub fn linked_dropped(report: pai_msgs::Diagnostic, dropped: u64) -> pai_msgs::Diagnostic {
    if dropped == 0 {
        report
    } else {
        report.with("linked_dropped", dropped)
    }
}

/// The voice's report with the model service refusing the lamp's turns
/// (#4265, turns held while refused): a warning naming the refusal's
/// kinds and how long it has lasted, beside what else is said, so the team
/// hears of it before a person does. `None`, the report as it is.
pub fn model_refusing(
    report: pai_msgs::Diagnostic,
    refusing: Option<&(String, u64)>,
) -> pai_msgs::Diagnostic {
    use pai_msgs::{Diagnostic, Level};
    let Some((kinds, for_us)) = refusing else {
        return report;
    };
    let minutes = for_us / 60_000_000;
    let said = format!(
        "the model service refuses this lamp's turns ({kinds}) for {minutes} min; the lamp says so once and tries again every minute"
    );
    let message = if report.message.is_empty() {
        said
    } else {
        format!("{said}; {}", report.message)
    };
    let level = match report.level {
        Level::Ok => Level::Warn,
        level => level,
    };
    let mut out = Diagnostic::new(level, SOURCE, &message);
    out.values = report.values;
    out.with("model", "refusing")
        .with("refusing", kinds)
        .with("refusing_for_s", for_us / 1_000_000)
}

/// The voice's report with, while `runs` is above 0, that so many runs in a
/// row failed before they heard anything (#1567): a warning, never that it
/// is muted, since it is not, and the count as the fact `could_not_start`.
/// What was wrong before is said after it.
pub fn could_not_start(report: pai_msgs::Diagnostic, runs: u32) -> pai_msgs::Diagnostic {
    use pai_msgs::{Diagnostic, Level};
    if runs == 0 {
        return report;
    }
    let times = if runs == 1 { "time" } else { "times" };
    let said = format!(
        "the voice could not start ({runs} {times} since it last heard anything); trying again"
    );
    let message = if report.message.is_empty() {
        said
    } else {
        format!("{said}; {}", report.message)
    };
    let level = match report.level {
        Level::Ok => Level::Warn,
        level => level,
    };
    let mut out = Diagnostic::new(level, SOURCE, &message);
    out.values = report.values;
    out.with("could_not_start", runs)
}

/// Why the voice waits with no audio open (#1371): between sessions it
/// runs none, and nothing else says how it is, so `pai-health` took a
/// lamp muted by its privacy switch for 2 h 25 min as a voice gone quiet
/// (lamp-06c1, 17 Oct).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// The privacy switch is closed.
    Switch,
    /// The switch has not been read for [`WAIT_UNREADABLE_AFTER_US`], so
    /// the microphones stay closed.
    Unreadable,
    /// Muted by the restart guard after a fault, not by choice (#960).
    RestartGuard,
    /// Asleep: a hand held on the head (#711).
    Asleep,
    /// Muted by the person.
    Muted,
    /// The switch reads open and nothing else holds it: a session is
    /// about to open.
    Opening,
    /// The switch is not read yet: the wait's first looks, before its
    /// worker's first reading.
    Reading,
    /// An audio device went mid-run (#8269): a session waits up to 10 s
    /// for it to come back (`GONE_AT_START`), the microphone closed.
    DeviceGone,
}

/// A switch unread for this long while the voice waits is said to be
/// unreadable: the GPIO wait's own `UNAVAILABLE_WAIT`, and the Controls
/// route's retry. Before it, every wait's first looks would say a fault
/// that is not there (the reviewer and Jarvis on #1376).
pub const WAIT_UNREADABLE_AFTER_US: u64 = 1_000_000;

impl Waiting {
    /// Whether the microphones are held closed: by the switch, a mute, a
    /// hand, the restart guard or a switch that cannot be read. Not while
    /// the switch is first read or has read open, which every start of the
    /// voice passes through, muted or not (the reviewer on #1551). Every
    /// case is named, so a new one must be placed here (Fifth on #1565).
    pub fn closed(self) -> bool {
        match self {
            Self::Switch
            | Self::Muted
            | Self::Asleep
            | Self::RestartGuard
            | Self::Unreadable
            | Self::DeviceGone => true,
            Self::Reading | Self::Opening => false,
        }
    }

    /// From the switch as the wait last read it, whether it has gone
    /// unread for [`WAIT_UNREADABLE_AFTER_US`], whether the software mute
    /// lets the lamp hear, and why it is set. The worst reason first: a
    /// closed switch, or one open but not yet steady (a flap), is the
    /// microphones off whatever the mute says; then a mute nobody chose,
    /// then a switch that cannot be read, which a person's mute must not
    /// hide.
    pub fn of(
        slide: Option<crate::privacy::PrivacyState>,
        unreadable: bool,
        allowed: bool,
        asleep: bool,
        restored: bool,
    ) -> Self {
        use crate::privacy::PrivacyState;
        match slide {
            Some(PrivacyState::Muted | PrivacyState::Stabilizing) => Self::Switch,
            _ if restored => Self::RestartGuard,
            _ if unreadable => Self::Unreadable,
            _ if asleep => Self::Asleep,
            _ if !allowed => Self::Muted,
            Some(PrivacyState::Allowed) => Self::Opening,
            _ => Self::Reading,
        }
    }
}

/// The voice's report while it waits: well, saying the microphones are
/// off and why ([`pai_msgs::MICROPHONES_OFF`]); a warning for a mute
/// nobody chose and a switch that cannot be read. With `owed`, a due
/// reminder waits for them to open, and the report says so ([`OWED`], and
/// `reminder` `owed`), at the same level (#1545).
pub fn waiting_health(waiting: Waiting, owed: bool) -> pai_msgs::Diagnostic {
    use pai_msgs::{Diagnostic, Level, MICROPHONES_OFF};
    let (level, why) = match waiting {
        Waiting::Switch => (Level::Ok, "(the privacy switch)"),
        Waiting::Muted => (Level::Ok, "(muted)"),
        Waiting::Asleep => (Level::Ok, "(asleep: a hand held on the head)"),
        Waiting::RestartGuard => (
            Level::Warn,
            "(muted by the restart guard after a fault, not by choice)",
        ),
        Waiting::Unreadable => (Level::Warn, "until the privacy switch can be read"),
        Waiting::Reading => (Level::Ok, "(reading the privacy switch)"),
        Waiting::DeviceGone => (Level::Warn, DEVICE_GONE_WAITING),
        Waiting::Opening => {
            let opening = Diagnostic::ok(SOURCE).with("link", "connecting");
            return if owed {
                opening.with("reminder", "owed")
            } else {
                opening
            };
        }
    };
    let report = if owed {
        Diagnostic::new(level, SOURCE, &format!("{MICROPHONES_OFF} {why}; {OWED}"))
            .with("reminder", "owed")
    } else {
        Diagnostic::new(level, SOURCE, &format!("{MICROPHONES_OFF} {why}"))
    };
    report.with("link", "closed")
}

/// What the voice's health says while it waits for a device gone mid-run
/// (#8269), and once it is not back in time.
pub const DEVICE_GONE_WAITING: &str =
    "(an audio device went mid-run; waiting up to 10 s for it to come back)";
pub const DEVICE_GONE_NOT_BACK: &str =
    "an audio device went mid-run and is not back after 10 s: the voice ended";

/// What the waiting voice's report adds while a due reminder waits.
pub const OWED: &str = "a reminder is owed, to be said when they open";

/// Memory forgets for the conversation thread and notes: each person whose everything memory has
/// forgotten, asked by the app or by voice. Never waits, and looks at the
/// bus at most every half second however often it is asked.
pub struct ForgotIn {
    forgot: pai_bus::Subscriber,
    looked_at_us: Option<u64>,
}

/// How often the bus is looked at for a forget: rare, and nothing waits on
/// it.
const FORGOT_LOOK_EVERY_US: u64 = 500_000;

impl ForgotIn {
    pub fn on(bus: &Bus) -> io::Result<Self> {
        Ok(Self {
            forgot: bus.subscribe_typed(
                pai_msgs::MemoryForgot::TOPIC,
                SOURCE,
                pai_msgs::MemoryForgot::TYPE,
            )?,
            looked_at_us: None,
        })
    }

    /// The forgets since the last look, at most eight: a person's id, or
    /// `None` for every person's. Only memory's, and only well formed.
    pub fn forgotten(&mut self, now_us: u64) -> Vec<Option<String>> {
        if self
            .looked_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < FORGOT_LOOK_EVERY_US)
        {
            return Vec::new();
        }
        self.looked_at_us = Some(now_us);
        let mut forgotten = Vec::new();
        for _ in 0..8 {
            let Ok(Some(message)) = self.forgot.recv(std::time::Duration::ZERO) else {
                break;
            };
            if message.header.source != "memory" {
                continue;
            }
            if let Ok(forgot) = message.parse::<pai_msgs::MemoryForgot>()
                && forgot.check().is_ok()
            {
                forgotten.push(forgot.person);
            }
        }
        forgotten
    }
}

/// Say a publish's failure once per topic, and once more when that topic
/// is published again (#9961: on lamp-dbda's first move to the new OS the
/// voice's state and health never reached the bus, and every publish was
/// silent). A failing topic costs one line, not one a message.
pub fn loud(published: io::Result<pai_bus::Published>, topic: &str) {
    static FAILING: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let Ok(mut failing) = FAILING.lock() else {
        return;
    };
    match published {
        Ok(_) => {
            if !failing.is_empty() && failing.remove(topic) {
                eprintln!("pai-voice: {topic} is published on the bus again");
            }
        }
        Err(error) => {
            if failing.insert(topic.to_owned()) {
                eprintln!("pai-voice: {topic} is not published on the bus: {error}");
            }
        }
    }
}

/// Set once a run's own `voice/state` is said ([`BusOut`]): the start's
/// stand-in ([`StartingState`]) stops.
static RUN_SAYS_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `voice/state` from the voice's start until a run says it (#9961, the
/// PM's item 4): resting, once a second, on a thread of its own, since a
/// start can block for tens of seconds before any wait or run publishes
/// (lamp-dbda on 22140: the voice up at 16:28:10, its first publisher at
/// 16:28:45, and Expression and Health heard only the old OS's 41 s old
/// state). A wait says it too ([`WaitHealth`]). Stops when a run says the
/// state, or when dropped.
pub struct StartingState {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl StartingState {
    /// With `PAI_BUS=on` and a bus that can be used; else nothing, said.
    pub fn from_environment() -> Option<Self> {
        if pai_env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        match Bus::from_environment().and_then(|bus| Self::on(&bus)) {
            Ok(starting) => Some(starting),
            Err(error) => {
                eprintln!("pai-voice: voice/state is not published while it starts: {error}");
                None
            }
        }
    }

    pub fn on(bus: &Bus) -> io::Result<Self> {
        use std::sync::atomic::Ordering;
        let mut state =
            bus.publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), SOURCE)?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("voice-starting".into())
            .spawn(move || {
                // Said once at least, at once; then each second until a
                // run says it.
                loop {
                    crate::bus_out::loud(
                        state.publish_json(
                            pai_ipc::monotonic_us(),
                            &VoiceState {
                                state: Voice::Resting,
                            },
                        ),
                        state.topic(),
                    );
                    for _ in 0..10 {
                        if stopped.load(Ordering::Acquire) || RUN_SAYS_STATE.load(Ordering::Acquire)
                        {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for StartingState {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The voice's health while it waits (#1371), as a running voice says it:
/// a little more often than once a second, and at once when why changes.
pub struct WaitHealth {
    health: Publisher,
    /// `voice/state` while it waits: resting, said with each report, so a
    /// voice waiting out a mute, the privacy switch or the restart guard is
    /// never a voice that has not started (#9961: Expression waited for
    /// fresh voice timing through dbda's whole move). None if the topic
    /// could not be declared, said once.
    state: Option<Publisher>,
    reported: Option<(u64, Waiting, bool)>,
}

impl WaitHealth {
    /// With `PAI_BUS=on` and a bus that can be used; else nothing, as
    /// [`BusOut::from_environment`].
    pub fn from_environment() -> Option<Self> {
        if pai_env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        match Bus::from_environment().and_then(|bus| Self::on(&bus)) {
            Ok(health) => Some(health),
            Err(error) => {
                eprintln!("pai-voice: the voice's health is not published while it waits: {error}");
                None
            }
        }
    }

    pub fn on(bus: &Bus) -> io::Result<Self> {
        let state = bus
            .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), SOURCE)
            .map_err(|error| {
                eprintln!("pai-voice: voice/state is not published while it waits: {error}");
            })
            .ok();
        Ok(Self {
            health: bus.publisher_declared(
                pai_msgs::Diagnostic::TOPIC,
                &pai_msgs::Diagnostic::declaration(),
                SOURCE,
            )?,
            state,
            reported: None,
        })
    }

    /// Resting, as a voice with its microphones closed is.
    fn say_resting(&mut self, now_us: u64) {
        if let Some(state) = &mut self.state {
            crate::bus_out::loud(
                state.publish_json(
                    now_us,
                    &VoiceState {
                        state: Voice::Resting,
                    },
                ),
                state.topic(),
            );
        }
    }

    /// At a run's start, before any worker opens, while runs before it
    /// could not start (#1567): said at once, so a lamp whose voice keeps
    /// failing before it hears shows the count each time it tries, not only
    /// in a good run's first report (the reviewer on #1592).
    pub fn report_could_not_start(&mut self, now_us: u64, runs: u32) {
        let trying = pai_msgs::Diagnostic::ok(SOURCE).with("link", "connecting");
        crate::bus_out::loud(
            self.health
                .publish_json(now_us, &could_not_start(trying, runs)),
            self.health.topic(),
        );
        self.reported = None;
        self.say_resting(now_us);
    }

    /// Call on every look of the wait, with whether a due reminder is owed
    /// ([`waiting_health`]): at once when either changes.
    pub fn report(&mut self, now_us: u64, waiting: Waiting, owed: bool) {
        if self.reported.is_some_and(|(at, said, was_owed)| {
            said == waiting && was_owed == owed && now_us.saturating_sub(at) < 950_000
        }) {
            return;
        }
        self.reported = Some((now_us, waiting, owed));
        crate::bus_out::loud(
            self.health
                .publish_json(now_us, &waiting_health(waiting, owed)),
            self.health.topic(),
        );
        self.say_resting(now_us);
    }
}

/// The link as `voice/link` says it: unavailable only once it has been
/// down for [`LINK_GRACE_US`], so a session renewing itself is not the
/// lamp going offline. A refusal (#2231) is said at once with its kind;
/// any other fault's kind is not known here, so it is said as a failed
/// connection.
pub fn link_state(
    link_up: bool,
    down_for_us: u64,
    refusal: Option<crate::provider_worker::Fault>,
) -> VoiceLink {
    use crate::provider_worker::Fault;
    if link_up {
        return VoiceLink::ready();
    }
    match refusal {
        Some(Fault::Authentication) => VoiceLink::unavailable(LinkFault::Authentication),
        Some(Fault::QuotaExceeded | Fault::RateLimited) => {
            VoiceLink::unavailable(LinkFault::Limited)
        }
        _ if down_for_us < LINK_GRACE_US => VoiceLink::ready(),
        _ => VoiceLink::unavailable(LinkFault::Transport),
    }
}

/// How long a reply's last piece may stand with no reply playing before it
/// is told as cut.
pub const REPLY_STALE_US: u64 = 3_000_000;

/// What `voice/state` says of the phase of the turn that owns the lamp, or
/// of none between turns ([`BusOut::state`]). The talk a skill's say waits
/// out is read from the same (`say::Talk`, #8773), as pai-skills reads the
/// topic (#9062).
pub fn voice_of(phase: Option<RingPhase>) -> Voice {
    match phase {
        None => Voice::Resting,
        Some(RingPhase::Listening) => Voice::Listening,
        Some(RingPhase::Waiting) => Voice::Thinking,
        Some(RingPhase::Speaking) => Voice::Speaking,
    }
}

pub struct BusOut {
    onboarding: Option<Publisher>,
    last_onboarding: Option<(pai_msgs::OnboardingPending, u64)>,
    state: Publisher,
    heard: Publisher,
    said: Publisher,
    /// `voice/line` (#4209): each line the lamp says, once.
    line: Publisher,
    /// The reply whose pieces are being gathered into its line, and the
    /// words so far.
    replying: Option<(u64, String, u64)>,
    /// Whether the owner was alone in view for every piece of `replying`
    /// ([`crate::said_scope`]).
    reply_alone: bool,
    /// Keep the agent’s exact spacing on the assembled line.
    reply_verbatim: bool,
    /// When the latest input began, for the owner scope: the owner's face
    /// must have been seen speaking since ([`crate::said_scope`]).
    input_at: Option<(u64, std::time::Instant)>,
    /// How that is told; replaced in tests.
    owner_alone: fn(Option<std::time::Instant>) -> bool,
    health: Publisher,
    /// `voice/link`: the signal a watcher of the lamp's reachability uses
    /// (#830, `robot/online`), published whenever the bus is on.
    link: Option<Publisher>,
    last: Option<(Voice, u64)>,
    /// When the voice last said how it is, and since when its link to the
    /// speech service has been down.
    reported_at_us: Option<u64>,
    down_since_us: Option<u64>,
    /// The turn whose input began last, if one has: what is heard is told
    /// as that turn's.
    heard_in: Option<u64>,
    /// The answer whose words have begun to be said, and one that opened
    /// with a function's name, whose words are none of the lamp's.
    said_in: Option<u64>,
    unsaid: Option<u64>,
    calls: crate::not_speech::CallsLeftOut,
    /// Runs in a row that failed before they heard anything (#1567), said
    /// in the health until this run hears.
    could_not_start: u32,
    /// The light ring faulted and stays off this session (#1620).
    ring_off: bool,
    chat_key_refused: bool,
    /// The model service refusing turns: its kinds and for how long (#4265).
    model_refusing: Option<(String, u64)>,
    /// Since when a session has waited for a device gone mid-run (#8269).
    device_gone_since_us: Option<u64>,
}

/// A session that ends while it still waits for a device gone mid-run, past
/// its bound (#8269), says why before it goes: the run ends as before (exit
/// 1, the restart guard's mute), and its last report names the device, not
/// a fault nobody can read. Every way out of the session drops this.
impl Drop for BusOut {
    fn drop(&mut self) {
        let now_us = pai_ipc::monotonic_us();
        if self.device_gone_since_us.is_some_and(|since| {
            now_us.saturating_sub(since) >= crate::open_at_start::GONE_AT_START.as_micros() as u64
        }) {
            let report =
                pai_msgs::Diagnostic::new(pai_msgs::Level::Error, SOURCE, DEVICE_GONE_NOT_BACK)
                    .with("link", "closed");
            crate::bus_out::loud(
                self.health.publish_json(now_us, &report),
                self.health.topic(),
            );
        }
    }
}

impl BusOut {
    /// The publishers, if the environment says `on` and the bus can be
    /// used. A bus that cannot is said once and the voice goes on without.
    pub fn from_environment() -> Option<Self> {
        if pai_env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        match Bus::from_environment().and_then(|bus| {
            // What the owner scope of a reply reads, kept in this process.
            crate::said_scope::keep(bus.clone());
            Self::on(&bus)?.with_link(&bus)?.with_onboarding(
                &bus,
                pai_env::var(crate::onboarding::ENVIRONMENT).ok().as_deref() == Some("on"),
            )
        }) {
            Ok(out) => Some(out),
            Err(error) => {
                eprintln!("pai-voice: nothing is published on the bus: {error}");
                None
            }
        }
    }

    pub fn on(bus: &Bus) -> io::Result<Self> {
        let [heard, said] = Speech::TOPICS;
        Ok(Self {
            onboarding: None,
            last_onboarding: None,
            state: bus.publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), SOURCE)?,
            heard: bus.publisher_declared(heard, &Speech::declaration(), SOURCE)?,
            said: bus.publisher_declared(said, &Speech::declaration(), SOURCE)?,
            line: bus.publisher_declared(SaidLine::TOPIC, &SaidLine::declaration(), SOURCE)?,
            replying: None,
            reply_alone: false,
            reply_verbatim: false,
            input_at: None,
            owner_alone: crate::said_scope::owner_alone_now,
            health: bus.publisher_declared(
                pai_msgs::Diagnostic::TOPIC,
                &pai_msgs::Diagnostic::declaration(),
                SOURCE,
            )?,
            link: None,
            last: None,
            reported_at_us: None,
            down_since_us: None,
            heard_in: None,
            said_in: None,
            unsaid: None,
            calls: crate::not_speech::CallsLeftOut::new(),
            could_not_start: 0,
            ring_off: false,
            chat_key_refused: false,
            model_refusing: None,
            device_gone_since_us: None,
        })
    }

    /// Only enabled onboarding publishes invitation identities. This carries no
    /// sensor data and never grants microphone or camera authority.
    pub fn with_onboarding(mut self, bus: &Bus, enabled: bool) -> io::Result<Self> {
        if enabled {
            self.onboarding = Some(bus.publisher_declared(
                pai_msgs::OnboardingPending::TOPIC,
                &pai_msgs::OnboardingPending::declaration(),
                SOURCE,
            )?);
        }
        Ok(self)
    }

    pub fn onboarding_pending(&mut self, value: &pai_msgs::OnboardingPending, now_us: u64) {
        let Some(out) = self.onboarding.as_mut() else {
            return;
        };
        if value.check().is_err()
            || self
                .last_onboarding
                .as_ref()
                .is_some_and(|(old, at)| old == value && now_us.saturating_sub(*at) < 500_000)
        {
            return;
        }
        // Failed publication is retried on the next pass, never counted as an
        // invitation delivered to the person or consumed by the core skill.
        if out.publish_json(now_us, value).is_ok() {
            self.last_onboarding = Some((value.clone(), now_us));
        }
    }

    /// The service began to take in the person's words for turn `request`.
    pub fn input_started(&mut self, request: u64) {
        self.heard_in = Some(request);
        self.input_at = Some((request, std::time::Instant::now()));
    }

    /// Publishes `voice/link` as well.
    pub fn with_link(mut self, bus: &Bus) -> io::Result<Self> {
        self.link =
            Some(bus.publisher_declared(VoiceLink::TOPIC, &VoiceLink::declaration(), SOURCE)?);
        Ok(self)
    }

    /// The phase of the turn that owns the lamp, or none between turns.
    /// Call every tick: it publishes on a change and once a second.
    pub fn state(&mut self, phase: Option<RingPhase>, now_us: u64) {
        let state = voice_of(phase);
        if self
            .last
            .is_some_and(|(told, at)| told == state && now_us.saturating_sub(at) < REPEAT_US)
        {
            return;
        }
        self.last = Some((state, now_us));
        crate::bus_out::loud(
            self.state.publish_json(now_us, &VoiceState { state }),
            self.state.topic(),
        );
        RUN_SAYS_STATE.store(true, std::sync::atomic::Ordering::Release);
        // The two streams are silent between things said, for longer than
        // the bus's lease: without this their subscribers are told, each
        // time, that the voice has gone. On lamp-4ace on 2026-10-14 they
        // were, before and after every sentence.
        let _ = self.heard.alive();
        let _ = self.said.alive();
        // And the line stream, silent between lines the same way (run14b,
        // 75c9, 10 Nov: "no publisher is alive" around every line).
        let _ = self.line.alive();
    }

    /// The report said now, whatever was said last (#2231, the reviewer on
    /// #2459): a run that ends on a refusal says why before it leaves, even
    /// within the 950 ms after its last report.
    pub fn report_now(
        &mut self,
        link_up: bool,
        refusal: Option<crate::provider_worker::Fault>,
        now_us: u64,
        mic_at_start: Option<crate::wire::OpenWaited>,
    ) {
        self.reported_at_us = None;
        self.report(link_up, refusal, now_us, mic_at_start);
    }

    /// Whether the voice can reach the speech service now. Call every
    /// tick: how the voice is, is said a little more often than once a
    /// second, for the lamp's health.
    pub fn report(
        &mut self,
        link_up: bool,
        refusal: Option<crate::provider_worker::Fault>,
        now_us: u64,
        mic_at_start: Option<crate::wire::OpenWaited>,
    ) {
        if link_up {
            self.down_since_us = None;
        } else {
            self.down_since_us.get_or_insert(now_us);
        }
        if self
            .reported_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < 950_000)
        {
            return;
        }
        self.reported_at_us = Some(now_us);
        let down_for = self
            .down_since_us
            .map_or(0, |since| now_us.saturating_sub(since));
        let report = ring_off(
            could_not_start(
                model_refusing(
                    chat_key_refused(
                        health(link_up, down_for, refusal, mic_at_start),
                        self.chat_key_refused,
                    ),
                    self.model_refusing.as_ref(),
                ),
                self.could_not_start,
            ),
            self.ring_off,
        );
        let report = linked_dropped(report, crate::service_records::linked::dropped());
        // A device gone mid-run is the report while it is waited for (#8269).
        let report = if self.device_gone_since_us.is_some() {
            waiting_health(Waiting::DeviceGone, false)
        } else {
            report
        };
        crate::bus_out::loud(
            self.health.publish_json(now_us, &report),
            self.health.topic(),
        );
        if let Some(link) = &mut self.link {
            crate::bus_out::loud(
                link.publish_json(now_us, &link_state(link_up, down_for, refusal)),
                link.topic(),
            );
        }
    }

    /// Since when the session has waited for an audio device gone mid-run,
    /// if it does (#8269): while it does the report says so, a warning, at
    /// once when it begins and when it ends.
    pub fn set_device_gone(&mut self, since_us: Option<u64>) {
        if self.device_gone_since_us.is_some() != since_us.is_some() {
            self.reported_at_us = None;
        }
        self.device_gone_since_us = since_us;
    }

    /// Whether the light ring stays off this session (#1620): said with
    /// each report while it does.
    pub fn set_ring_off(&mut self, off: bool) {
        self.ring_off = off;
    }

    /// Whether a voice service refuses this lamp's key turn after turn
    /// (#2231): said with each report while it does.
    pub fn set_chat_key_refused(&mut self, refused: bool) {
        self.chat_key_refused = refused;
    }

    /// The model service refusing this lamp's turns, said with each report
    /// while it does (#4265).
    pub fn set_model_refusing(&mut self, refusing: Option<(String, u64)>) {
        self.model_refusing = refusing;
    }

    /// How many runs in a row failed before they heard anything, as the
    /// hand controls keep it (#1567): said with each report while above 0.
    /// When the input of `request` began, if it is the latest input and its
    /// reply has not been told yet.
    fn input_for(&self, request: u64) -> Option<std::time::Instant> {
        self.input_at
            .filter(|(held, _)| *held == request)
            .map(|(_, at)| at)
    }

    /// Tests: how the owner alone in view is told.
    #[cfg(test)]
    fn with_owner_alone(mut self, told: fn(Option<std::time::Instant>) -> bool) -> Self {
        self.owner_alone = told;
        self
    }

    pub fn set_could_not_start(&mut self, runs: u32) {
        self.could_not_start = runs;
    }

    /// A piece of the provider's text of what a person said, with the turn
    /// it was heard in: the one whose input began last
    /// ([`Self::input_started`]), if one has. The service does not say which
    /// turn its text of what was heard is of; a piece it writes only after
    /// the next turn's input began is taken as that next turn's. The
    /// Policy's decision about the words carries the number, and the lamp's
    /// actions are paired with it (`crate::policy_holds`).
    pub fn heard(&mut self, text: &str, finished: bool, now_us: u64) {
        crate::bus_out::loud(
            self.heard
                .publish_json(now_us, &speech(self.heard_in, text, finished)),
            self.heard.topic(),
        );
    }

    /// A piece of the provider's text of the lamp's answer to `request`.
    /// A function's name written where it should have been called is never
    /// said: an answer that opens with one has none of its words published,
    /// as the thread keeps none of them, and a piece that is a whole call
    /// (`not_for_me{}`) is left out wherever it comes (lamp-4ace,
    /// 2026-10-16 17:12).
    pub fn said(&mut self, request: u64, text: &str, finished: bool, now_us: u64) {
        self.said_from(request, text, finished, now_us, false);
    }

    /// Agent words are authoritative, including literal function names.
    /// Privacy still applies to every piece.
    pub(crate) fn said_from(
        &mut self,
        request: u64,
        text: &str,
        finished: bool,
        now_us: u64,
        from_agent: bool,
    ) {
        if !from_agent {
            if self.unsaid == Some(request) {
                return;
            }
            let opening = self.said_in != Some(request);
            if opening && crate::not_speech::names_a_function(text) {
                self.unsaid = Some(request);
                return;
            }
            if !self.calls.keeps(request, text) {
                return;
            }
        }
        self.said_in = Some(request);
        crate::bus_out::loud(
            self.said
                .publish_json(now_us, &speech(Some(request), text, finished)),
            self.said.topic(),
        );
        // The line it makes: told when it has played ([`Self::reply_ended`]),
        // or, cut, when the next reply begins or it goes stale (#4209).
        if self
            .replying
            .as_ref()
            .is_some_and(|(held, _, _)| *held != request)
        {
            self.flush_reply(true, now_us);
        }
        // Asked at every piece: a person walking in mid-reply takes the
        // scope from the whole line.
        let alone = (self.owner_alone)(self.input_for(request));
        let opening_line = self.replying.is_none();
        self.reply_alone = alone && (opening_line || self.reply_alone);
        self.reply_verbatim = from_agent;
        let held = self
            .replying
            .get_or_insert_with(|| (request, String::new(), now_us));
        held.1.push_str(text);
        held.2 = now_us;
        let _ = finished;
    }

    /// The reply to `request` has played out: told as its line, `cut` if
    /// it was talked over or stopped before its end (its words are then
    /// what the model wrote, not what was heard).
    pub fn reply_ended(&mut self, request: u64, cut: bool, now_us: u64) {
        if self
            .replying
            .as_ref()
            .is_some_and(|(held, _, _)| *held == request)
        {
            self.flush_reply(cut, now_us);
        }
    }

    /// A reply that never ended cleanly (cancelled): told cut once no piece
    /// has come for [`REPLY_STALE_US`] and none is playing.
    pub fn settle(&mut self, replying: bool, now_us: u64) {
        if !replying
            && self
                .replying
                .as_ref()
                .is_some_and(|(_, _, last)| now_us.saturating_sub(*last) >= REPLY_STALE_US)
        {
            self.flush_reply(true, now_us);
        }
    }

    /// The reply being gathered, told as the line it is, if it has words.
    fn flush_reply(&mut self, cut: bool, now_us: u64) {
        let Some((request, words, _)) = self.replying.take() else {
            return;
        };
        let words = if self.reply_verbatim {
            words.as_str()
        } else {
            words.trim()
        };
        if words.is_empty() {
            return;
        }
        // Asked once more as the line goes out, on every way it does (its
        // end, the next reply, stale, a played line): someone who walked in
        // during the audio's tail takes the scope from it.
        self.reply_alone = self.reply_alone && (self.owner_alone)(self.input_for(request));
        // That input is spent with its reply: a later reply to the same
        // request (a model turn after a tool's answer, no new input) has none
        // of its own, so none of the scope.
        if self.input_at.is_some_and(|(held, _)| held == request) {
            self.input_at = None;
        }
        let line = SaidLine {
            text: words.to_owned(),
            by: LineBy::Lamp,
            source: LineSource::Reply,
            app: None,
            request: Some(request),
            cut,
            scope: self.reply_alone.then_some(pai_msgs::LineScope::Owner),
        };
        crate::bus_out::loud(self.line.publish_json(now_us, &line), self.line.topic());
    }

    /// A line played without the model: a computer's or a skill's exact
    /// words, a cached phrase, a recording (#4209). `app` is the computer's
    /// or the skill's name. Told as it begins to play; an empty one is none.
    pub fn line_played(
        &mut self,
        text: &str,
        by: LineBy,
        source: LineSource,
        app: Option<&str>,
        now_us: u64,
    ) {
        self.flush_reply(true, now_us);
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let line = SaidLine {
            text: text.to_owned(),
            by,
            source,
            app: app.map(str::to_owned),
            request: None,
            cut: false,
            scope: None,
        };
        crate::bus_out::loud(self.line.publish_json(now_us, &line), self.line.topic());
    }
}

fn speech(request: Option<u64>, text: &str, finished: bool) -> Speech {
    Speech {
        text: text.to_owned(),
        finished,
        locale: None,
        request,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// #7267, Seventh's read on #7288: a turn that handed work over ends
    /// as that hand-over (its tools and time added), so the latest decision
    /// of its request still shows it; another request's answer is as it is.
    #[test]
    fn a_turn_that_handed_work_over_ends_as_its_hand_over() {
        use pai_msgs::HandStage;
        let mut handed = None;
        let prepared = VoiceDecision::handed(8, 4, Some("openclaw"), HandStage::Prepared);
        assert_eq!(keeping_hand_over(&mut handed, prepared.clone()), prepared);
        let answered = VoiceDecision {
            first_reply_ms: Some(900),
            ..VoiceDecision::answered(8, ["start_agent_task"])
        };
        let ended = keeping_hand_over(&mut handed, answered);
        assert_eq!(
            ended,
            VoiceDecision {
                tools: vec!["start_agent_task".into()],
                first_reply_ms: Some(900),
                ..prepared
            }
        );
        ended.check().unwrap();
        // Started by the yes in request 9: its turn ends as started.
        let started = VoiceDecision::handed(9, 4, Some("openclaw"), HandStage::Started);
        keeping_hand_over(&mut handed, started.clone());
        assert_eq!(
            keeping_hand_over(&mut handed, VoiceDecision::answered(9, [])),
            started
        );
        // A later turn with no hand-over is answered.
        let weather = VoiceDecision::answered(10, ["weather"]);
        assert_eq!(keeping_hand_over(&mut handed, weather.clone()), weather);
    }

    /// #9211: a turn's exchange goes on the bus with no words, ever; its
    /// words go to pai-peek's words socket only for a turn the lamp
    /// answered and only while pai-peek is in monitor mode (`peek/monitor`):
    /// a held line's never, even in it, and the mode ended mid-turn stops
    /// the next hand-over.
    #[test]
    fn an_exchange_is_on_the_bus_without_words_and_its_words_go_only_to_peek() {
        use pai_ipc::monitor::{WORDS_SOCKET_NAME, line, send_when};
        use pai_msgs::{ExchangeCall, ExchangeWords, VoiceExchange};
        use std::io::Read;
        let (bus, root) = bus("exchange");
        let peek = root.join("peek");
        std::fs::create_dir_all(&peek).unwrap();
        let socket = peek.join(WORDS_SOCKET_NAME);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mode = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (looked, sent_to) = (mode.clone(), socket.clone());
        let mut out = ExchangeOut::with_words(&root, move |exchange| {
            let message = serde_json::to_value(exchange).unwrap();
            send_when(
                &|| looked.load(std::sync::atomic::Ordering::Acquire),
                &sent_to,
                &line(VoiceExchange::TOPIC, &message),
                |_| true,
            );
        })
        .unwrap();
        let mut watch = bus
            .subscribe_typed(VoiceExchange::TOPIC, "watch", VoiceExchange::TYPE)
            .unwrap();
        let exchange = VoiceExchange {
            request: 3,
            calls: vec![ExchangeCall {
                name: "weather".into(),
                args: Some(ExchangeWords::of("{\"city\":\"Hanoi\"}")),
                result: Some(ExchangeWords::of("Clear and warm")),
            }],
            words_ms: Some(300),
            cue_ms: None,
            chat_first_ms: Some(900),
            first_answer_audio_ms: Some(1_400),
            sent: Some(ExchangeWords::of("What is the weather in Hanoi?")),
            reply: Some(ExchangeWords::of("Clear and warm in Hanoi.")),
        };
        let on_the_bus = |watch: &mut pai_bus::Subscriber, request: u64| {
            let message = watch
                .recv(Duration::from_millis(500))
                .unwrap()
                .expect("on the bus");
            let text = String::from_utf8(message.payload.clone()).unwrap();
            for word in ["Hanoi", "Clear", "sent", "reply", "args", "result", "text"] {
                assert!(!text.contains(word), "{word} in {text}");
            }
            let said = message.parse::<VoiceExchange>().unwrap();
            assert_eq!(said.request, request);
            said
        };
        let handed = |listener: &std::os::unix::net::UnixListener| {
            let (mut stream, _) = listener.accept().ok()?;
            stream.set_nonblocking(false).unwrap();
            let mut text = String::new();
            stream.read_to_string(&mut text).unwrap();
            Some(serde_json::from_str::<serde_json::Value>(&text).unwrap())
        };
        // Answered, in monitor mode: the words to pai-peek alone.
        out.tell(exchange.clone(), true, 1);
        assert_eq!(on_the_bus(&mut watch, 3), exchange.clone().without_words());
        let got = handed(&listener).expect("handed to pai-peek");
        assert_eq!(got["topic"], "voice/exchange");
        assert_eq!(got["message"]["reply"]["text"], "Clear and warm in Hanoi.");
        assert_eq!(
            got["message"]["calls"][0]["result"]["text"],
            "Clear and warm"
        );
        // Held (not answered), still in monitor mode: no words anywhere.
        out.tell(
            VoiceExchange {
                request: 4,
                ..exchange.clone()
            },
            false,
            2,
        );
        on_the_bus(&mut watch, 4);
        assert!(handed(&listener).is_none(), "a held line's words went out");
        // Monitor mode ended mid-turn: the next answered turn hands nothing.
        mode.store(false, std::sync::atomic::Ordering::Release);
        out.tell(
            VoiceExchange {
                request: 5,
                ..exchange.clone()
            },
            true,
            3,
        );
        on_the_bus(&mut watch, 5);
        assert!(handed(&listener).is_none(), "words went with the flag gone");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A root short enough for a socket's path, which the system's own
    /// temporary directory on a Mac is not.
    fn bus(name: &str) -> (Bus, std::path::PathBuf) {
        let root = std::path::PathBuf::from(format!("/tmp/lvb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        (Bus::new(&root).unwrap(), root)
    }

    /// Memory's forgets reach the voice: a person's id, or
    /// none for every person; only memory's and only well formed; and the
    /// bus is looked at at most every half second.
    #[test]
    fn memorys_forgets_are_read_from_memory_only_at_most_twice_a_second() {
        let (bus, root) = bus("forgot");
        let mut forgot = ForgotIn::on(&bus).unwrap();
        let mut memory = bus
            .publisher_declared(
                pai_msgs::MemoryForgot::TOPIC,
                &pai_msgs::MemoryForgot::declaration(),
                "memory",
            )
            .unwrap();
        let mut other = bus
            .publisher_declared(
                pai_msgs::MemoryForgot::TOPIC,
                &pai_msgs::MemoryForgot::declaration(),
                "eyes",
            )
            .unwrap();
        let person = pai_msgs::known::person_id("Jim");
        let told = |person: Option<&str>| pai_msgs::MemoryForgot {
            person: person.map(str::to_owned),
        };
        memory.publish_json(1, &told(Some(&person))).unwrap();
        other.publish_json(2, &told(Some(&person))).unwrap();
        memory.publish_json(3, &told(Some("NOT AN ID"))).unwrap();
        memory.publish_json(4, &told(None)).unwrap();
        assert_eq!(forgot.forgotten(1_000_000), [Some(person.clone()), None]);
        memory.publish_json(5, &told(Some(&person))).unwrap();
        assert!(forgot.forgotten(1_400_000).is_empty());
        assert_eq!(forgot.forgotten(1_500_000), [Some(person)]);
        let _ = std::fs::remove_dir_all(root);
    }
    const WAIT: Duration = Duration::from_millis(500);

    /// #2231: a refusal is said at once and as it is, the key's and the
    /// quota's apart, on `voice/link` too, and not once the link is up.
    #[test]
    fn a_refused_key_or_quota_is_said_as_it_is_and_at_once() {
        use crate::provider_worker::Fault;
        let key = health(false, 0, Some(Fault::Authentication), None);
        assert_eq!(key.level, pai_msgs::Level::Warn);
        assert!(
            key.message.contains("refused this lamp's key"),
            "{}",
            key.message
        );
        assert!(!key.message.contains("cannot reach"), "{}", key.message);
        assert_eq!(
            link_state(false, 0, Some(Fault::Authentication)),
            VoiceLink::unavailable(LinkFault::Authentication)
        );
        let quota = health(false, 0, Some(Fault::QuotaExceeded), None);
        assert!(
            quota.message.contains("allowance is used up"),
            "{}",
            quota.message
        );
        // A 429 is said as busy, not as a spent quota (the reviewer-lead on #2459).
        let busy = health(false, 0, Some(Fault::RateLimited), None);
        assert!(busy.message.contains("busy"), "{}", busy.message);
        assert!(!busy.message.contains("allowance"), "{}", busy.message);
        assert_eq!(
            link_state(false, 0, Some(Fault::RateLimited)),
            VoiceLink::unavailable(LinkFault::Limited)
        );
        // Any other fault is the link down, after its grace, as before.
        let other = health(false, LINK_GRACE_US, Some(Fault::Transport), None);
        assert!(other.message.contains("cannot reach"), "{}", other.message);
        assert_eq!(
            link_state(false, 0, Some(Fault::Transport)),
            VoiceLink::ready()
        );
        // A link up again is well, whatever was refused before.
        assert_eq!(
            health(true, 0, Some(Fault::Authentication), None).level,
            pai_msgs::Level::Ok
        );
    }

    /// #4265: the model service refusing is a warning beside the rest,
    /// with its kinds and minutes, and nothing while it answers.
    #[test]
    fn the_model_service_refusing_is_said_with_its_kinds_and_minutes() {
        let well = health(true, 0, None, None);
        assert_eq!(model_refusing(well.clone(), None), well);
        let refusing = model_refusing(well, Some(&("quota".to_owned(), 600_000_000)));
        assert_eq!(refusing.level, pai_msgs::Level::Warn);
        assert!(
            refusing
                .message
                .starts_with("the model service refuses this lamp's turns (quota) for 10 min"),
            "{}",
            refusing.message
        );
        let has = |key: &str, value: &str| {
            refusing
                .values
                .iter()
                .any(|fact| fact.key == key && fact.value == value)
        };
        assert!(has("model", "refusing") && has("refusing", "quota"));
        assert!(has("refusing_for_s", "600"));
        assert!(has("link", "ready"), "what else is said stays");
    }

    /// #2231 (the lead on #1711): a key a voice service refuses turn after
    /// turn is said while the link is up, beside what else is said.
    #[test]
    fn a_chat_key_refused_turn_after_turn_is_said_while_the_link_is_up() {
        let well = health(true, 0, None, None);
        assert_eq!(chat_key_refused(well.clone(), false), well);
        let refused = chat_key_refused(well, true);
        assert_eq!(refused.level, pai_msgs::Level::Warn);
        assert!(
            refused
                .message
                .starts_with("a voice service refused this lamp's key"),
            "{}",
            refused.message
        );
        let has = |key: &str, value: &str| {
            refused
                .values
                .iter()
                .any(|fact| fact.key == key && fact.value == value)
        };
        assert!(has("refused", "key") && has("link", "ready"));
        // Said first, with what else was the matter after it.
        let down = chat_key_refused(health(false, LINK_GRACE_US, None, None), true);
        assert!(
            down.message
                .starts_with("a voice service refused this lamp's key")
                && down
                    .message
                    .ends_with("cannot reach the speech service, and keeps trying"),
            "{}",
            down.message
        );
    }

    /// Linked records dropped from their full outbox are a fact in the
    /// voice's health, `linked_dropped`, and change nothing else; none
    /// dropped, the report is as it was.
    #[test]
    fn linked_records_dropped_are_a_fact_in_the_health() {
        let well = health(true, 0, None, None);
        assert_eq!(linked_dropped(well.clone(), 0), well);
        let dropped = linked_dropped(well.clone(), 3);
        assert_eq!(dropped.level, well.level);
        assert_eq!(dropped.message, well.message);
        assert!(
            dropped
                .values
                .iter()
                .any(|fact| fact.key == "linked_dropped" && fact.value == "3")
        );
    }

    /// A kept room older than `ROOM_FRESH_MS` is no room: the worker that
    /// published it may have stopped (Third on #1032).
    #[test]
    fn a_kept_room_says_nothing_once_it_is_older_than_three_seconds() {
        use crate::room_told::Room as Told;
        let now = 100_000;
        assert_eq!(room_at(Room::Busy, now - 1_000, now), Told::Busy);
        assert_eq!(room_at(Room::Quiet, now - ROOM_FRESH_MS, now), Told::Quiet);
        assert_eq!(room_at(Room::Busy, now - 10_000, now), Told::Unknown);
        assert_eq!(room_at(Room::Unknown, now, now), Told::Unknown);
        // A clock stepped back reads as fresh, not as never.
        assert_eq!(room_at(Room::Busy, now + 500, now), Told::Busy);
    }

    /// #1371: the voice waiting on a closed privacy switch says so as a
    /// well voice with its microphones off; why it waits is read switch
    /// first.
    #[test]
    fn a_waiting_voice_says_why_its_microphones_are_off() {
        use crate::privacy::PrivacyState::*;
        // (slide, unreadable, allowed, asleep, restored)
        let of = Waiting::of;
        assert_eq!(of(Some(Muted), false, true, false, false), Waiting::Switch);
        assert_eq!(of(Some(Muted), true, false, true, true), Waiting::Switch);
        // A flap: open, not yet steady, is still the switch.
        assert_eq!(
            of(Some(Stabilizing), false, true, false, false),
            Waiting::Switch
        );
        assert_eq!(
            of(Some(Allowed), false, false, false, true),
            Waiting::RestartGuard
        );
        assert_eq!(
            of(Some(Allowed), false, false, true, false),
            Waiting::Asleep
        );
        assert_eq!(of(None, false, false, false, false), Waiting::Muted);
        // Unread past the grace: said, even beside a person's mute.
        assert_eq!(
            of(Some(Unavailable), true, true, false, false),
            Waiting::Unreadable
        );
        assert_eq!(
            of(Some(Unavailable), true, false, true, false),
            Waiting::Unreadable
        );
        // Not read yet: no fault.
        assert_eq!(
            of(Some(Unavailable), false, true, false, false),
            Waiting::Reading
        );
        assert_eq!(of(None, false, true, false, false), Waiting::Reading);
        assert_eq!(
            of(Some(Allowed), false, true, false, false),
            Waiting::Opening
        );
        assert_eq!(
            waiting_health(Waiting::Reading, false).level,
            pai_msgs::Level::Ok
        );
        let switch = waiting_health(Waiting::Switch, false);
        assert_eq!(switch.level, pai_msgs::Level::Ok);
        assert_eq!(
            switch.message,
            "the microphones are off (the privacy switch)"
        );
        assert!(switch.message.starts_with(pai_msgs::MICROPHONES_OFF));
        assert_eq!(
            waiting_health(Waiting::RestartGuard, false).level,
            pai_msgs::Level::Warn
        );
        assert_eq!(
            waiting_health(Waiting::Unreadable, false).level,
            pai_msgs::Level::Warn
        );
        assert!(waiting_health(Waiting::Opening, false).message.is_empty());
        // #8269: a device gone mid-run is a warning, said with the wait.
        let gone = waiting_health(Waiting::DeviceGone, false);
        assert_eq!(gone.level, pai_msgs::Level::Warn);
        assert_eq!(
            gone.message,
            "the microphones are off (an audio device went mid-run; waiting up to 10 s for it to come back)"
        );
        // #1545: a due reminder waiting is said beside why, at the same
        // level, and marked; the opening report carries the mark only.
        let owed = waiting_health(Waiting::Muted, true);
        assert_eq!(owed.level, pai_msgs::Level::Ok);
        assert_eq!(
            owed.message,
            "the microphones are off (muted); a reminder is owed, to be said when they open"
        );
        let unread = waiting_health(Waiting::Unreadable, true);
        assert_eq!(unread.level, pai_msgs::Level::Warn);
        assert!(unread.message.ends_with(OWED));
        let opening = waiting_health(Waiting::Opening, true);
        assert!(opening.message.is_empty());
        let marked = |report: &pai_msgs::Diagnostic| {
            report
                .values
                .iter()
                .any(|fact| fact.key == "reminder" && fact.value == "owed")
        };
        assert!(marked(&owed) && marked(&unread) && marked(&opening));
        assert!(!marked(&waiting_health(Waiting::Muted, false)));
        // Owed is counted only while the microphones are held closed (the
        // reviewer on #1551).
        for closed in [
            Waiting::Switch,
            Waiting::Muted,
            Waiting::Asleep,
            Waiting::RestartGuard,
            Waiting::Unreadable,
        ] {
            assert!(closed.closed(), "{closed:?}");
        }
        assert!(!Waiting::Reading.closed() && !Waiting::Opening.closed());
    }

    /// #9961 (lamp-dbda on 22140: 35 s from the voice's start to its first
    /// publisher): `voice/state` is said from the start, resting, and goes
    /// on once a second until the start's stand-in is dropped.
    #[test]
    fn the_voice_says_its_state_from_its_start() {
        let (bus, root) = bus("starting");
        let mut hears = bus
            .subscribe_typed(VoiceState::TOPIC, "expression", VoiceState::TYPE)
            .unwrap();
        let starting = StartingState::on(&bus).unwrap();
        let said = hears.recv(WAIT).unwrap().unwrap();
        assert_eq!(said.parse::<VoiceState>().unwrap().state, Voice::Resting);
        drop(starting);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The same in a wait: a voice waiting out a mute, the privacy switch or
    /// the restart guard says it is resting with each report.
    #[test]
    fn a_waiting_voice_says_its_state_with_its_health() {
        let (bus, root) = bus("waitstate");
        let mut hears = bus
            .subscribe_typed(VoiceState::TOPIC, "expression", VoiceState::TYPE)
            .unwrap();
        let mut health = WaitHealth::on(&bus).unwrap();
        health.report(5, Waiting::Reading, false);
        let said = hears.recv(WAIT).unwrap().unwrap();
        assert_eq!(said.parse::<VoiceState>().unwrap().state, Voice::Resting);
        let _ = std::fs::remove_dir_all(root);
    }

    /// #1567 (the reviewer on #1592): the count is said on the bus as each
    /// run starts, as pai-health reads it.
    #[test]
    fn a_run_starting_after_runs_that_could_not_start_says_the_count() {
        let (bus, root) = bus("start");
        let mut hears = bus
            .subscribe_typed(
                pai_msgs::Diagnostic::TOPIC,
                "test",
                pai_msgs::Diagnostic::TYPE,
            )
            .unwrap();
        let mut health = WaitHealth::on(&bus).unwrap();
        health.report_could_not_start(5, 2);
        let said = hears
            .recv(WAIT)
            .unwrap()
            .unwrap()
            .parse::<pai_msgs::Diagnostic>()
            .unwrap();
        assert_eq!(said.level, pai_msgs::Level::Warn);
        assert!(
            said.message
                .starts_with("the voice could not start (2 times")
        );
        assert!(
            said.values
                .iter()
                .any(|fact| fact.key == "could_not_start" && fact.value == "2")
        );
        assert!(
            said.values
                .iter()
                .any(|fact| fact.key == "link" && fact.value == "connecting")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// #1567: runs that could not start are said as a warning beside what
    /// else is wrong, never as a mute, and not at all once one has heard.
    #[test]
    fn a_ring_off_for_good_is_a_warning_with_its_fact_and_the_rest_after() {
        use pai_msgs::Level;
        let well = health(true, 0, None, None);
        assert_eq!(ring_off(well.clone(), false), well);
        let off = ring_off(well, true);
        assert_eq!(off.level, Level::Warn);
        assert_eq!(
            off.message,
            "the light ring faulted and stays off until the voice starts again"
        );
        let fact = |report: &pai_msgs::Diagnostic, key: &str| {
            report
                .values
                .iter()
                .find(|fact| fact.key == key)
                .map(|fact| fact.value.clone())
        };
        assert_eq!(fact(&off, "ring").as_deref(), Some("off"));
        assert_eq!(fact(&off, "link").as_deref(), Some("ready"));
        let down = ring_off(
            could_not_start(health(false, LINK_GRACE_US, None, None), 1),
            true,
        );
        assert_eq!(down.level, Level::Warn);
        assert!(down.message.starts_with(
            "the light ring faulted and stays off until the voice starts again; the voice could not start"
        ));
    }

    #[test]
    fn runs_that_could_not_start_are_a_warning_never_a_mute() {
        use pai_msgs::Level;
        let well = health(true, 0, None, None);
        assert_eq!(could_not_start(well.clone(), 0), well);
        let once = could_not_start(well.clone(), 1);
        assert_eq!(once.level, Level::Warn);
        assert_eq!(
            once.message,
            "the voice could not start (1 time since it last heard anything); trying again"
        );
        assert!(
            once.values
                .iter()
                .any(|fact| fact.key == "link" && fact.value == "ready")
        );
        assert!(
            once.values
                .iter()
                .any(|fact| fact.key == "could_not_start" && fact.value == "1")
        );
        assert!(!once.message.contains("muted"));
        let down = could_not_start(health(false, LINK_GRACE_US, None, None), 3);
        assert_eq!(down.level, Level::Warn);
        assert!(
            down.message
                .starts_with("the voice could not start (3 times")
        );
        assert!(
            down.message
                .ends_with("it cannot reach the speech service, and keeps trying")
        );
    }

    /// #1545: a reminder coming due, or said, in the wait is told at once,
    /// not a second later.
    #[test]
    fn a_reminder_owed_in_the_wait_is_said_at_once() {
        let (bus, root) = bus("owed");
        let mut health = WaitHealth::on(&bus).unwrap();
        health.report(0, Waiting::Switch, false);
        let first = health.reported;
        health.report(2_000, Waiting::Switch, true);
        assert_ne!(health.reported, first);
        assert_eq!(health.reported, Some((2_000, Waiting::Switch, true)));
        health.report(4_000, Waiting::Switch, true);
        assert_eq!(health.reported, Some((2_000, Waiting::Switch, true)));
        health.report(6_000, Waiting::Switch, false);
        assert_eq!(health.reported, Some((6_000, Waiting::Switch, false)));
        let _ = std::fs::remove_dir_all(root);
    }

    /// #1371: an hour in the privacy wait, looked at every 2 ms, is said
    /// on `diagnostics` at least once a second throughout, so `pai-health`
    /// (stale after 5 s) never takes it for a voice gone quiet; and a new
    /// reason is said at once.
    #[test]
    fn an_hour_in_the_privacy_wait_never_goes_quiet() {
        let (bus, root) = bus("wait");
        let mut health = WaitHealth::on(&bus).unwrap();
        let mut said = Vec::new();
        let hour_us = 3_600_000_000;
        let mut now = 0;
        while now <= hour_us {
            let before = health.reported;
            health.report(now, Waiting::Switch, false);
            if health.reported != before {
                said.push(now);
            }
            now += 2_000;
        }
        assert!(said.windows(2).all(|pair| pair[1] - pair[0] <= 1_000_000));
        assert!(hour_us - said.last().unwrap() <= 1_000_000);
        assert!(said.len() > 3_600);
        // On the bus, as `pai-health` reads it: the switch once, then, the
        // switch opened, an empty report at once, not a second later.
        let mut hears = bus
            .subscribe_typed(
                pai_msgs::Diagnostic::TOPIC,
                "test",
                pai_msgs::Diagnostic::TYPE,
            )
            .unwrap();
        let mut health = WaitHealth::on(&bus).unwrap();
        health.report(0, Waiting::Switch, false);
        health.report(2_000, Waiting::Switch, false);
        health.report(4_000, Waiting::Opening, false);
        let mut heard = Vec::new();
        while let Some(message) = hears.recv(Duration::from_millis(50)).unwrap() {
            heard.push(message.parse::<pai_msgs::Diagnostic>().unwrap().message);
        }
        assert_eq!(heard, ["the microphones are off (the privacy switch)", ""]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_link_is_unavailable_only_after_its_grace() {
        assert_eq!(link_state(true, 0, None), VoiceLink::ready());
        assert_eq!(
            link_state(false, LINK_GRACE_US - 1, None),
            VoiceLink::ready()
        );
        let down = link_state(false, LINK_GRACE_US, None);
        assert_eq!(down, VoiceLink::unavailable(LinkFault::Transport));
        assert!(down.check().is_ok());
        let (bus, root) = bus("link");
        let mut on = BusOut::on(&bus).unwrap().with_link(&bus).unwrap();
        on.report(false, None, 0, None);
        on.report(false, None, LINK_GRACE_US + 1_000_000, None);
        let latest = bus.latest(VoiceLink::TOPIC).unwrap().unwrap();
        assert_eq!(
            latest.parse::<VoiceLink>().unwrap(),
            VoiceLink::unavailable(LinkFault::Transport)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn onboarding_is_opt_in_and_retries_publish_only_valid_bounded_identity() {
        use pai_msgs::{OnboardingInvitation, OnboardingPending, OnboardingStep};
        let (bus, root) = bus("onboard");
        let mut pending = OnboardingPending {
            invitations: vec![OnboardingInvitation {
                invitation: 7,
                generation: 2,
                attempt: 1,
                step: OnboardingStep::Privacy,
                ready: true,
            }],
            walk: true,
            ..Default::default()
        };
        let mut off = BusOut::on(&bus)
            .unwrap()
            .with_onboarding(&bus, false)
            .unwrap();
        off.onboarding_pending(&pending, 10);
        assert!(bus.latest(OnboardingPending::TOPIC).unwrap().is_none());
        let mut on = BusOut::on(&bus)
            .unwrap()
            .with_onboarding(&bus, true)
            .unwrap();
        on.onboarding_pending(&pending, 10);
        let first = bus.latest(OnboardingPending::TOPIC).unwrap().unwrap();
        assert_eq!(first.parse::<OnboardingPending>().unwrap(), pending);
        on.onboarding_pending(&pending, 11);
        assert_eq!(
            bus.latest(OnboardingPending::TOPIC)
                .unwrap()
                .unwrap()
                .header
                .seq,
            first.header.seq
        );
        pending.invitations[0].ready = false;
        on.onboarding_pending(&pending, 12);
        let stopped = bus.latest(OnboardingPending::TOPIC).unwrap().unwrap();
        assert!(stopped.header.seq > first.header.seq);
        pending.invitations[0].invitation = 0;
        on.onboarding_pending(&pending, 13);
        assert_eq!(
            bus.latest(OnboardingPending::TOPIC)
                .unwrap()
                .unwrap()
                .header
                .seq,
            stopped.header.seq
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_state_is_published_when_it_changes_and_once_a_second() {
        let (bus, root) = bus("state");
        let mut out = BusOut::on(&bus).unwrap();
        let mut watch = bus
            .subscribe_typed(VoiceState::TOPIC, "watch", VoiceState::TYPE)
            .unwrap();
        // Subscription has bound and named the socket; first publication
        // scans for it synchronously, before the later rescan interval.
        let mut said = Vec::new();
        for (phase, at_us) in [
            (None, 0),
            (None, 500_000),
            (Some(RingPhase::Listening), 600_000),
            (Some(RingPhase::Listening), 900_000),
            (Some(RingPhase::Waiting), 1_000_000),
            (Some(RingPhase::Speaking), 1_100_000),
            (Some(RingPhase::Speaking), 2_099_999),
            (Some(RingPhase::Speaking), 2_100_000),
        ] {
            out.state(phase, at_us);
            while let Some(message) = watch.recv(Duration::from_millis(30)).unwrap() {
                said.push((message.parse::<VoiceState>().unwrap().state, at_us));
            }
        }
        assert_eq!(
            said,
            [
                (Voice::Resting, 0),
                (Voice::Listening, 600_000),
                (Voice::Thinking, 1_000_000),
                (Voice::Speaking, 1_100_000),
                (Voice::Speaking, 2_100_000),
            ]
        );
        // Whoever starts late reads how things stand.
        let latest = bus.latest(VoiceState::TOPIC).unwrap().unwrap();
        assert_eq!(latest.parse::<VoiceState>().unwrap().state, Voice::Speaking);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn someone_is_turned_to_the_lamp_only_when_the_eyes_newest_fresh_look_says_so() {
        use pai_msgs::{Face, Faces};
        let (bus, root) = bus("faces");
        // No eyes: nothing known.
        assert_eq!(someone_turned_to_lamp(&bus), None);
        let mut eyes = bus
            .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
            .unwrap();
        eyes.expires_after(Some(Duration::from_millis(300)));
        let face = |facing: Option<bool>| Face {
            pitch: None,
            looking: None,
            speaking: None,
            id: "f1".into(),
            xmin: 0.4,
            ymin: 0.3,
            xmax: 0.6,
            ymax: 0.6,
            confidence: 1.0,
            yaw: facing.map(|_| 0.1),
            facing,
            follows: None,
        };
        let say = |eyes: &mut pai_bus::Publisher, faces: Vec<Face>| {
            eyes.publish_json(pai_ipc::monotonic_us(), &Faces { faces })
                .unwrap();
        };
        say(&mut eyes, vec![]);
        assert_eq!(someone_turned_to_lamp(&bus), Some(false));
        say(&mut eyes, vec![face(Some(false)), face(None)]);
        assert_eq!(someone_turned_to_lamp(&bus), Some(false));
        say(&mut eyes, vec![face(None), face(Some(true))]);
        assert_eq!(someone_turned_to_lamp(&bus), Some(true));
        // A look older than its life says nothing.
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(someone_turned_to_lamp(&bus), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// `PAI_NAME_OR_FOLLOW_UP` and `PAI_JOIN_CUT_WORDS`: the faces in the
    /// eyes' newest fresh look, turned to the lamp or not, are counted; none
    /// fresh, none known.
    #[test]
    fn the_faces_in_view_are_counted_only_from_the_eyes_newest_fresh_look() {
        use pai_msgs::{Face, Faces};
        let (bus, root) = bus("faces-counted");
        assert_eq!(faces_in_view(&bus), None);
        let mut eyes = bus
            .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
            .unwrap();
        eyes.expires_after(Some(Duration::from_millis(300)));
        let face = |id: &str, facing: Option<bool>| Face {
            pitch: None,
            looking: None,
            speaking: None,
            id: id.into(),
            xmin: 0.4,
            ymin: 0.3,
            xmax: 0.6,
            ymax: 0.6,
            confidence: 1.0,
            yaw: facing.map(|_| 0.1),
            facing,
            follows: None,
        };
        let say = |eyes: &mut pai_bus::Publisher, faces: Vec<Face>| {
            eyes.publish_json(pai_ipc::monotonic_us(), &Faces { faces })
                .unwrap();
        };
        say(&mut eyes, vec![]);
        assert_eq!(faces_in_view(&bus), Some(0));
        say(&mut eyes, vec![face("f1", Some(true))]);
        assert_eq!(faces_in_view(&bus), Some(1));
        say(
            &mut eyes,
            vec![face("f1", Some(true)), face("f2", Some(false))],
        );
        assert_eq!(faces_in_view(&bus), Some(2));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(faces_in_view(&bus), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_voice_is_well_while_it_can_reach_the_service_or_has_only_just_lost_it() {
        use pai_msgs::{Diagnostic, Level};
        let facts = |report: &Diagnostic| -> Vec<(String, String)> {
            report
                .values
                .iter()
                .map(|fact| (fact.key.clone(), fact.value.clone()))
                .collect()
        };
        let up = health(true, 0, None, None);
        assert_eq!(
            (up.level, up.name.as_str(), up.message.as_str()),
            (Level::Ok, "voice", "")
        );
        assert_eq!(facts(&up), [("link".to_string(), "ready".to_string())]);
        // Down for a moment, as at every start and every renewal: still well.
        let renewing = health(false, LINK_GRACE_US - 1, None, None);
        assert_eq!(renewing.level, Level::Ok);
        assert_eq!(
            facts(&renewing),
            [("link".to_string(), "connecting".to_string())]
        );
        // Down for longer: said, with for how long.
        let down = health(false, 42_500_000, None, None);
        assert_eq!(
            (down.level, down.message.as_str()),
            (
                Level::Warn,
                "it cannot reach the speech service, and keeps trying"
            )
        );
        assert_eq!(
            facts(&down),
            [
                ("link".to_string(), "down".to_string()),
                ("down_for_s".to_string(), "42".to_string())
            ]
        );
        // A voice mic waited for at start (#1178): the message while well,
        // and after the warning's, so `pai-health` names it either way.
        let waited = Some(crate::wire::OpenWaited {
            gone: true,
            waited_ms: 4_300,
            opened_on_try: 18,
        });
        let noted = health(true, 0, None, waited);
        assert_eq!(
            (noted.level, noted.message.as_str()),
            (
                Level::Ok,
                "the voice mic was off USB for 4.3 s at start; opened on try 18"
            )
        );
        let down = health(false, 42_500_000, None, waited);
        assert_eq!(
            (down.level, down.message.as_str()),
            (
                Level::Warn,
                "it cannot reach the speech service, and keeps trying; the voice mic was off USB for 4.3 s at start; opened on try 18"
            )
        );
        assert_eq!(facts(&down).len(), 2, "link and down_for_s, as before");
        // On the bus: a little more often than once a second, and the
        // time the link has been down is counted from when it went.
        let (bus, root) = bus("health");
        let mut hears = bus
            .subscribe_typed(Diagnostic::TOPIC, "test", Diagnostic::TYPE)
            .unwrap();
        let mut out = BusOut::on(&bus).unwrap();
        // Nine seconds of ticks, 2 ms apart: up for one, then down.
        for tick in 0..4_500u64 {
            out.report(tick < 500, None, tick * 2_000, None);
        }
        let mut said = Vec::new();
        while let Some(message) = hears.recv(Duration::from_millis(50)).unwrap() {
            said.push(message.parse::<Diagnostic>().unwrap());
        }
        assert_eq!(said.len(), 10, "{said:?}");
        assert_eq!(said[0].level, Level::Ok);
        assert_eq!(facts(&said[1])[0].1, "ready");
        assert_eq!(facts(&said[2])[0].1, "connecting");
        assert_eq!(said[5].level, Level::Ok);
        assert_eq!(said[7].level, Level::Warn);
        assert_eq!(
            facts(&said[9])[1],
            ("down_for_s".to_string(), "7".to_string())
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_hearing_of_the_name_is_taken_from_the_bus_dated_from_when_it_began() {
        use pai_msgs::NameHeard;
        let (bus, root) = bus("name");
        let mut names = NameIn::on(&root).unwrap();
        // Nothing heard: nothing, at once.
        assert_eq!(names.newest(5_000_000), None);
        let mut says = bus
            .publisher_declared(NameHeard::TOPIC, &NameHeard::declaration(), "name")
            .unwrap();
        let heard = |score, ago_ms| NameHeard { score, ago_ms };
        says.publish_json(1, &heard(0.95, 400)).unwrap();
        let since = std::time::Instant::now();
        let mut now = 9_000_000;
        let began = loop {
            now += NAME_LOOK_EVERY_US;
            if let Some(began) = names.newest(now) {
                break began;
            }
            assert!(since.elapsed() < WAIT * 4);
            std::thread::sleep(Duration::from_millis(2));
        };
        // 400 ms before it was taken up.
        assert_eq!(began, now - 400_000);
        // Two that came together: the one that began latest.
        says.publish_json(2, &heard(0.91, 900)).unwrap();
        says.publish_json(3, &heard(0.99, 100)).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        // Asked again within 20 ms of the last look: the bus is not
        // looked at, and nothing is lost by that.
        assert_eq!(names.newest(now + NAME_LOOK_EVERY_US - 1), None);
        assert_eq!(names.newest_scored(20_000_000), Some((19_900_000, 0.99)));
        assert_eq!(names.newest(21_000_000), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_head_tap_is_taken_from_the_bus_once_while_fresh_and_nothing_else_is() {
        // #711: only Controls' head Tap asks the lamp to listen.
        use pai_msgs::{TouchEvent, TouchGesture, TouchIntent};
        let (bus, root) = bus("taps");
        let mut taps = TapsIn::on(&root).unwrap();
        assert_eq!(taps.newest(5_000_000), None);
        let mut says = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        let now = pai_ipc::monotonic_us();
        let (_, touches) = crate::hand_controls::test_head_touch("boot", now - 400_000);
        let touch = touches[0].clone();
        let mut tap = touch.clone();
        tap.gesture = TouchGesture::Tap;
        (tap.when_speaking, tap.when_quiet) = (TouchIntent::Attend, TouchIntent::Attend);
        tap.when_asleep = Some(TouchIntent::Wake);
        tap.released_us = Some(tap.began_us + 200_000);
        tap.observed_us = tap.began_us + 350_000;
        tap.stamp.at_us = tap.observed_us;
        tap.stamp.sequence += 1;
        (tap.active_mask, tap.active_names) = (0, Vec::new());
        tap.check().unwrap();
        // A touch alone is not a tap; the tap is taken, dated by its release.
        says.publish_json(1, &touch).unwrap();
        says.publish_json(2, &tap).unwrap();
        let since = std::time::Instant::now();
        let mut look = now;
        let tapped = loop {
            look += NAME_LOOK_EVERY_US;
            if let Some(tapped) = taps.newest(look) {
                break tapped;
            }
            assert!(since.elapsed() < WAIT * 4);
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(tapped, tap.released_us.unwrap());
        // The same tap again is not taken twice.
        says.publish_json(3, &tap).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(taps.newest(look + NAME_LOOK_EVERY_US), None);
        // A tap read more than two seconds after it was let go is not taken.
        let mut old = tap.clone();
        old.stamp.sequence += 1;
        says.publish_json(4, &old).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let late = tap.released_us.unwrap() + TAP_FRESH_US;
        assert_eq!(taps.newest(late.max(look + 2 * NAME_LOOK_EVERY_US)), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #9641 (the lead): a short press of the primary button is a tap, taken
    /// once while fresh; its 2 s hold (the mute) is not, and neither is a
    /// press whose hand came while the lamp was speaking (it stopped it).
    #[test]
    fn a_button_press_is_a_tap_and_its_hold_is_not() {
        use pai_msgs::TouchEvent;
        let (bus, root) = bus("button");
        let mut taps = TapsIn::on(&root).unwrap();
        let mut says = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        let mut voice = bus
            .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), SOURCE)
            .unwrap();
        let now = pai_ipc::monotonic_us();
        let look_until = |taps: &mut TapsIn, from: u64, until: u64| {
            let mut look = from;
            let mut taken = None;
            while look < until && taken.is_none() {
                look += NAME_LOOK_EVERY_US;
                taken = taps.newest(look);
                std::thread::sleep(Duration::from_millis(2));
            }
            taken
        };
        // A 2.5 s hold, let go 100 ms ago: the mute, no call.
        let hold = test_button_press(now - 2_600_000, 2_500_000, 1);
        says.publish_json(1, &hold).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(look_until(&mut taps, now, now + 200_000), None);
        // A 150 ms press, let go 50 ms ago: a tap, dated by its release.
        let press = test_button_press(now - 200_000, 150_000, 2);
        says.publish_json(2, &press).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            look_until(&mut taps, now + 200_000, now + 400_000),
            press.released_us
        );
        // The same press again is not taken twice.
        says.publish_json(3, &press).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(look_until(&mut taps, now + 400_000, now + 500_000), None);
        // Pressed while the lamp spoke: it stopped it, and is no call.
        voice
            .publish_json(
                1,
                &VoiceState {
                    state: Voice::Speaking,
                },
            )
            .unwrap();
        assert_eq!(look_until(&mut taps, now + 500_000, now + 600_000), None);
        let stopping = test_button_press(now + 600_000, 150_000, 3);
        says.publish_json(4, &stopping).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(look_until(&mut taps, now + 800_000, now + 1_000_000), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The reviewer on #1107: a head tap whose hand arrived while the lamp
    /// was speaking stopped it, and is no call, so the thump or a
    /// colleague's line in the next two seconds is not taken as said to the
    /// lamp. One whose hand came once the lamp was quiet still is a call.
    #[test]
    fn a_head_tap_that_stopped_the_lamps_speech_is_no_call() {
        use pai_msgs::{TouchEvent, TouchGesture, TouchIntent};
        let (bus, root) = bus("tap-stop");
        let mut taps = TapsIn::on(&root).unwrap();
        let mut voice = bus
            .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), SOURCE)
            .unwrap();
        let mut says = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        let now = pai_ipc::monotonic_us();
        let tap_from = |began: u64, sequence: u64| {
            let (_, touches) = crate::hand_controls::test_head_touch("boot", began);
            let mut tap = touches[0].clone();
            tap.gesture = TouchGesture::Tap;
            (tap.when_speaking, tap.when_quiet) = (TouchIntent::Attend, TouchIntent::Attend);
            tap.when_asleep = Some(TouchIntent::Wake);
            tap.released_us = Some(tap.began_us + 200_000);
            tap.observed_us = tap.began_us + 350_000;
            tap.stamp.at_us = tap.observed_us;
            tap.stamp.sequence += sequence;
            (tap.active_mask, tap.active_names) = (0, Vec::new());
            tap.check().unwrap();
            tap
        };
        let look_until = |taps: &mut TapsIn, from: u64, until: u64| {
            let mut look = from;
            let mut taken = None;
            while look < until && taken.is_none() {
                look += NAME_LOOK_EVERY_US;
                taken = taps.newest(look);
                std::thread::sleep(Duration::from_millis(2));
            }
            taken
        };
        // Speaking when the hand arrives: the tap is no call.
        voice
            .publish_json(
                1,
                &VoiceState {
                    state: Voice::Speaking,
                },
            )
            .unwrap();
        assert_eq!(look_until(&mut taps, now - 600_000, now - 500_000), None);
        says.publish_json(1, &tap_from(now - 450_000, 1)).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(look_until(&mut taps, now, now + 200_000), None);
        // Quiet, a tap a second later is a call.
        voice
            .publish_json(
                2,
                &VoiceState {
                    state: Voice::Listening,
                },
            )
            .unwrap();
        let later = tap_from(now + 1_000_000, 2);
        says.publish_json(2, &later).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            look_until(&mut taps, now + 1_300_000, now + 1_600_000),
            later.released_us
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_the_microphone_hears_goes_out_twenty_milliseconds_to_a_message() {
        use pai_msgs::Audio;
        let (bus, root) = bus("mic");
        let mut hears = bus
            .subscribe_typed("mic2/audio", "test", Audio::TYPE)
            .unwrap();
        let mut out = MicOut::on(&bus, "mic2").unwrap();
        assert_eq!(
            bus.declaration("mic2/audio").unwrap(),
            Some(Audio::declaration())
        );
        // Five blocks of 10 ms, each a ramp of its own: two messages, and
        // half of a third kept for the next block.
        for block in 0..5i16 {
            let samples: Vec<i16> = (0..160).map(|n| block * 1_000 + n - 80).collect();
            out.block(&samples, 10_000 * u64::from(block as u16));
        }
        for expected in 0..2u64 {
            let message = hears.recv(WAIT).unwrap().expect("a message");
            assert_eq!(message.header.enc, Audio::ENCODING);
            assert_eq!(message.header.source, "voice");
            let (header, samples) = Audio::split(&message.payload).unwrap();
            assert_eq!(
                header,
                Audio {
                    sample_rate: 16_000,
                    channels: 1,
                    sample_format: "S16LE".into(),
                    sequence: expected,
                }
            );
            assert_eq!(samples.len(), 640);
            // The samples as they were, low byte first, in order.
            let first = i16::from_le_bytes([samples[0], samples[1]]);
            let last = i16::from_le_bytes([samples[638], samples[639]]);
            let block = expected as i16 * 2;
            assert_eq!(
                (first, last),
                (block * 1_000 - 80, (block + 1) * 1_000 + 79)
            );
        }
        assert!(hears.recv(Duration::from_millis(50)).unwrap().is_none());
        out.block(&[7; 160], 60_000);
        let third = hears.recv(WAIT).unwrap().expect("the third");
        assert_eq!(Audio::split(&third.payload).unwrap().0.sequence, 2);
        // A microphone the bus has no topic for is refused, and with the
        // bus gone nothing fails.
        assert!(MicOut::on(&bus, "mic3").is_err());
        std::fs::remove_dir_all(root).unwrap();
        out.block(&[0; 320], 80_000);
        out.tick(2_000_000);
    }

    #[test]
    fn what_was_heard_and_what_was_said_go_to_their_own_topics() {
        let (bus, root) = bus("speech");
        let mut out = BusOut::on(&bus).unwrap();
        let mut heard = bus
            .subscribe_typed("voice/heard", "h", Speech::TYPE)
            .unwrap();
        let mut said = bus
            .subscribe_typed("voice/said", "s", Speech::TYPE)
            .unwrap();
        // Before any turn's input began, then in turn 7's, then in 8's.
        out.heard("Hm.", true, 1);
        out.input_started(7);
        out.heard("How do I take my coffee?", true, 2);
        out.said(7, "Black.", false, 3);
        out.input_started(8);
        out.heard("Thanks.", true, 4);
        let before: Speech = heard.recv(WAIT).unwrap().unwrap().parse().unwrap();
        assert_eq!((before.text.as_str(), before.request), ("Hm.", None));
        let person: Speech = heard.recv(WAIT).unwrap().unwrap().parse().unwrap();
        assert_eq!(
            (person.text.as_str(), person.finished, person.request),
            ("How do I take my coffee?", true, Some(7))
        );
        let next: Speech = heard.recv(WAIT).unwrap().unwrap().parse().unwrap();
        assert_eq!((next.text.as_str(), next.request), ("Thanks.", Some(8)));
        let lamp: Speech = said.recv(WAIT).unwrap().unwrap().parse().unwrap();
        assert_eq!(
            (lamp.text.as_str(), lamp.finished, lamp.request),
            ("Black.", false, Some(7))
        );
        assert!(heard.recv(Duration::from_millis(30)).unwrap().is_none());
        assert!(said.recv(Duration::from_millis(30)).unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A function call written as words is never on `voice/said`: an answer
    /// opening with a name has none of its words published, a later call
    /// is left out in however many pieces it came, and the next answer
    /// publishes again (lamp-4ace, 2026-10-16 17:12; Second on #1139).
    #[test]
    fn a_function_call_written_as_words_is_never_published_as_said() {
        let (bus, root) = bus("calls");
        let mut out = BusOut::on(&bus).unwrap();
        let mut said = bus
            .subscribe_typed("voice/said", "s", Speech::TYPE)
            .unwrap();
        out.said(1, "not_for_me", false, 1);
        out.said(1, " Sure.", true, 2);
        out.said(2, "Yes?", false, 3);
        out.said(2, " not_for", false, 4);
        out.said(2, "_me{}", false, 5);
        out.said(2, " Noon.", true, 6);
        let mut texts = Vec::new();
        while let Some(message) = said.recv(Duration::from_millis(100)).unwrap() {
            let speech: Speech = message.parse().unwrap();
            texts.push((speech.request, speech.text));
        }
        assert_eq!(
            texts,
            [(Some(2), "Yes?".to_owned()), (Some(2), " Noon.".to_owned())]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn agent_words_keep_literal_function_names_in_pieces_and_in_the_line() {
        let (bus, root) = bus("agent-calls");
        let mut out = BusOut::on(&bus).unwrap();
        let mut said = bus
            .subscribe_typed("voice/said", "s", Speech::TYPE)
            .unwrap();
        let mut lines = bus
            .subscribe_typed("voice/line", "l", pai_msgs::SaidLine::TYPE)
            .unwrap();
        let pieces = [" snake_case is valid.", " not_for_me{}", " Done. "];
        for (i, piece) in pieces.iter().enumerate() {
            out.said_from(1, piece, i + 1 == pieces.len(), i as u64 + 1, true);
        }
        out.reply_ended(1, false, 4);
        for piece in pieces {
            let msg: Speech = said
                .recv(Duration::from_millis(100))
                .unwrap()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(msg.text, piece);
        }
        let line: pai_msgs::SaidLine = lines
            .recv(Duration::from_millis(100))
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(line.text, pieces.concat());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Every line the lamp says is one `voice/line`, once (#4209): a reply
    /// when its words are whole, in the pieces' order and without a
    /// function's name written as words; a reply cut short is told when the
    /// next one begins; a person's words are never on it.
    #[test]
    fn a_reply_is_one_line_when_whole_and_never_a_persons_words() {
        let (bus, root) = bus("line-reply");
        let mut out = BusOut::on(&bus).unwrap();
        let mut lines = bus
            .subscribe_typed("voice/line", "l", pai_msgs::SaidLine::TYPE)
            .unwrap();
        out.input_started(1);
        out.heard("What is my name?", true, 1);
        out.said(1, "Your name", false, 2);
        out.said(1, " is Sam.", true, 3);
        out.reply_ended(1, false, 3);
        // Cut short: told cut when the next answer begins.
        out.said(2, "It is", false, 4);
        out.said(3, "Yes?", false, 5);
        out.said(3, " not_for", false, 6);
        out.said(3, "_me{}", false, 7);
        out.said(3, " Noon.", true, 8);
        out.reply_ended(3, true, 9);
        // Never played and never ended: cut once stale, not before.
        out.said(4, "Gone.", true, 10);
        out.settle(false, 11);
        out.settle(true, 10 + REPLY_STALE_US);
        out.settle(false, 10 + REPLY_STALE_US);
        let mut got = Vec::new();
        while let Some(message) = lines.recv(Duration::from_millis(100)).unwrap() {
            let line: pai_msgs::SaidLine = message.parse().unwrap();
            got.push((
                line.text,
                line.by,
                line.source,
                line.app,
                line.request,
                line.cut,
            ));
        }
        use pai_msgs::{LineBy::Lamp, LineSource::Reply};
        assert_eq!(
            got,
            [
                (
                    "Your name is Sam.".to_owned(),
                    Lamp,
                    Reply,
                    None,
                    Some(1),
                    false
                ),
                ("It is".to_owned(), Lamp, Reply, None, Some(2), true),
                ("Yes? Noon.".to_owned(), Lamp, Reply, None, Some(3), true),
                ("Gone.".to_owned(), Lamp, Reply, None, Some(4), true),
            ]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A line the voice plays without the model (a computer's or a skill's
    /// exact words, a cached phrase, a recording) is told with who had it
    /// said (#4209).
    #[test]
    fn a_line_played_without_the_model_is_told_with_who_had_it_said() {
        use pai_msgs::{LineBy, LineSource};
        let (bus, root) = bus("line-played");
        let mut out = BusOut::on(&bus).unwrap();
        let mut lines = bus
            .subscribe_typed("voice/line", "l", pai_msgs::SaidLine::TYPE)
            .unwrap();
        out.line_played(
            "Build passed.",
            LineBy::Computer,
            LineSource::Exact,
            Some("desk-wave"),
            1,
        );
        out.line_played(
            "Time to stand up.",
            LineBy::Skill,
            LineSource::Exact,
            Some("stand-up"),
            2,
        );
        out.line_played(
            "Going to sleep now.",
            LineBy::Lamp,
            LineSource::Cached,
            None,
            3,
        );
        out.line_played("", LineBy::Lamp, LineSource::Cached, None, 4);
        let mut got = Vec::new();
        while let Some(message) = lines.recv(Duration::from_millis(100)).unwrap() {
            let line: pai_msgs::SaidLine = message.parse().unwrap();
            got.push((
                line.text,
                line.by,
                line.source,
                line.app,
                line.request,
                line.cut,
            ));
        }
        assert_eq!(
            got,
            [
                (
                    "Build passed.".to_owned(),
                    LineBy::Computer,
                    LineSource::Exact,
                    Some("desk-wave".to_owned()),
                    None,
                    false
                ),
                (
                    "Time to stand up.".to_owned(),
                    LineBy::Skill,
                    LineSource::Exact,
                    Some("stand-up".to_owned()),
                    None,
                    false
                ),
                (
                    "Going to sleep now.".to_owned(),
                    LineBy::Lamp,
                    LineSource::Cached,
                    None,
                    None,
                    false
                ),
            ],
            "an empty line is none"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_silent_stream_is_not_taken_for_a_voice_that_has_gone() {
        let root = std::path::PathBuf::from(format!("/tmp/lvb-alive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(&root).unwrap().lease(Duration::from_millis(300));
        let mut out = BusOut::on(&bus).unwrap();
        let mut heard = bus
            .subscribe_typed("voice/heard", "h", Speech::TYPE)
            .unwrap();
        let mut line = bus
            .subscribe_typed("voice/line", "l", pai_msgs::SaidLine::TYPE)
            .unwrap();
        // Nothing is said for four leases, and the state is told as it
        // would be once a second on a lamp, here every 100 ms.
        for tick in 0..12u64 {
            out.state(None, tick * REPEAT_US);
            std::thread::sleep(Duration::from_millis(100));
            assert!(heard.recv(Duration::from_millis(1)).unwrap().is_none());
            assert!(!heard.source_gone(), "tick {tick}");
            assert!(line.recv(Duration::from_millis(1)).unwrap().is_none());
            assert!(!line.source_gone(), "line, tick {tick}");
        }
        // Without it, the lease runs out.
        std::thread::sleep(Duration::from_millis(700));
        let _ = heard.recv(Duration::from_millis(1)).unwrap();
        assert!(heard.source_gone());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_room_is_published_when_it_changes_and_every_second_and_the_worker_is_given_the_root_by_a_flag()
     {
        use crate::room_told::Room as Judged;
        let (bus, root) = bus("room");
        let mut out = RoomOut::on(&root).unwrap();
        let mut watch = bus
            .subscribe_typed(RoomState::TOPIC, "watch", RoomState::TYPE)
            .unwrap();
        let mut seen = Vec::new();
        for (room, at_us) in [
            (Judged::Unknown, 0),
            // Within the second: not said again.
            (Judged::Unknown, 900_000),
            // A change, at once.
            (Judged::Busy, 950_000),
            (Judged::Busy, 1_900_000),
            // A second on with no change: said again, for a reader that
            // takes an old judgement as none.
            (Judged::Busy, 1_950_000),
            (Judged::Quiet, 2_000_000),
        ] {
            out.tell(room, at_us);
            while let Some(message) = watch.recv(Duration::from_millis(30)).unwrap() {
                seen.push(message.parse::<RoomState>().unwrap().state);
            }
        }
        assert_eq!(seen, [Room::Unknown, Room::Busy, Room::Busy, Room::Quiet]);
        std::fs::remove_dir_all(root).unwrap();

        assert!(worker_arguments(None, None).is_empty());
        assert!(worker_arguments(Some("yes"), Some("/x")).is_empty());
        assert_eq!(
            worker_arguments(Some("on"), None),
            [ROOT_FLAG, "/run/pai-bus"]
        );
        assert_eq!(
            worker_arguments(Some("on"), Some("relative")),
            [ROOT_FLAG, "/run/pai-bus"]
        );
        assert_eq!(
            worker_arguments(Some("on"), Some("/tmp/b")),
            [ROOT_FLAG, "/tmp/b"]
        );
        let flags = [ROOT_FLAG.to_owned(), "/tmp/b".to_owned(), "rest".to_owned()];
        let (taken, rest) = take_root(&flags).unwrap();
        assert_eq!((taken, rest), (Some(PathBuf::from("/tmp/b")), &flags[2..]));
        let (taken, rest) = take_root(&flags[2..]).unwrap();
        assert_eq!((taken, rest), (None, &flags[2..]));
        assert!(take_root(&[ROOT_FLAG.to_owned()]).is_err());
        assert!(take_root(&[ROOT_FLAG.to_owned(), "relative".to_owned()]).is_err());
    }

    #[test]
    fn with_nobody_listening_and_with_the_bus_gone_nothing_fails() {
        let (bus, root) = bus("gone");
        let mut out = BusOut::on(&bus).unwrap();
        out.state(None, 0);
        out.heard("anyone?", true, 1);
        std::fs::remove_dir_all(&root).unwrap();
        out.state(Some(RingPhase::Speaking), 2);
        out.said(1, "still talking", true, 3);
    }

    /// A reply is the owner's only if the owner was alone in view at every
    /// piece (#6081): a person walking in mid-reply takes it from the line.
    #[test]
    fn a_reply_is_the_owners_only_if_the_owner_was_alone_at_every_piece() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static ALONE: AtomicBool = AtomicBool::new(true);
        let (bus, root) = bus("line-scope");
        // The gate here has the input of the reply's own request or none:
        // none is no scope, as with the real one.
        let mut out = BusOut::on(&bus)
            .unwrap()
            .with_owner_alone(|input| input.is_some() && ALONE.load(Ordering::SeqCst));
        let mut lines = bus
            .subscribe_typed("voice/line", "l", pai_msgs::SaidLine::TYPE)
            .unwrap();
        out.input_started(1);
        out.said(1, "Your mail", false, 1);
        out.said(1, " is here.", true, 2);
        out.reply_ended(1, false, 2);
        out.input_started(2);
        out.said(2, "Your mail", false, 3);
        ALONE.store(false, Ordering::SeqCst);
        out.said(2, " is here.", true, 4);
        ALONE.store(true, Ordering::SeqCst);
        out.reply_ended(2, false, 4);
        out.input_started(3);
        out.said(3, "Hello.", true, 5);
        out.reply_ended(3, false, 5);
        // Alone through every piece, but someone walks in during the tail.
        out.input_started(4);
        out.said(4, "Done.", true, 6);
        ALONE.store(false, Ordering::SeqCst);
        out.reply_ended(4, false, 6);
        ALONE.store(true, Ordering::SeqCst);
        // A reply whose request had no input noted: no scope.
        out.said(5, "From nowhere.", true, 7);
        out.reply_ended(5, false, 7);
        // A second reply to the same request (a model turn after a tool's
        // answer) has no input of its own: the first had the scope, not it.
        out.input_started(6);
        out.said(6, "One.", true, 8);
        out.reply_ended(6, false, 8);
        out.said(6, " Two.", true, 9);
        out.reply_ended(6, false, 9);
        let mut got = Vec::new();
        while let Some(message) = lines.recv(Duration::from_millis(100)).unwrap() {
            let line: pai_msgs::SaidLine = message.parse().unwrap();
            got.push((line.request, line.scope));
        }
        assert_eq!(
            got,
            vec![
                (Some(1), Some(pai_msgs::LineScope::Owner)),
                (Some(2), None),
                (Some(3), Some(pai_msgs::LineScope::Owner)),
                (Some(4), None),
                (Some(5), None),
                (Some(6), Some(pai_msgs::LineScope::Owner)),
                (Some(6), None),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Bug (1) on lamp-dbda's move (#9961): the new voice publishes on
    /// `/run/pai-bus`, a link to the old OS's `/run/lampos-bus`, which a
    /// live 21233 left: its latest values, its `pubs/` entries, a socket
    /// nobody is bound to in `subs/`, `lamp_msgs` declarations, the root
    /// 2770. Subscribers through the link must hear the new voice's state,
    /// health and timing, fresh.
    #[test]
    fn through_a_link_to_an_old_os_bus_the_voice_is_heard_fresh() {
        use crate::expression_out::ExpressionOut;
        use std::os::unix::fs::PermissionsExt;
        // Under /tmp as this file's `bus()` is: a socket under macOS's
        // temp folder would pass the 104-byte Unix socket path limit.
        let base = std::path::PathBuf::from(format!("/tmp/lvb-moved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let old = base.join("lampos-bus");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o2770)).unwrap();
        // The live 21233: its voice publishes, Health and Expression listen.
        {
            let live = Bus::new(&old).unwrap();
            let _health = live
                .subscribe_typed(
                    pai_msgs::Diagnostic::TOPIC,
                    "health",
                    pai_msgs::Diagnostic::TYPE,
                )
                .unwrap();
            let _expression = live
                .subscribe_typed(VoiceState::TOPIC, "expression", VoiceState::TYPE)
                .unwrap();
            let mut old_voice = BusOut::on(&live).unwrap();
            let mut old_timing = ExpressionOut::on(&live, "boot", "voice-old").unwrap();
            let now = pai_ipc::monotonic_us();
            old_voice.state(Some(RingPhase::Listening), now);
            old_voice.report(true, None, now, None);
            for phase in [RingPhase::Listening, RingPhase::Waiting] {
                old_timing.tick(crate::expression_out::tests::seen(
                    now,
                    Some(1),
                    Some(phase),
                ));
            }
            // Killed by the switch's stop: no Drop ran for these.
            std::mem::forget(old_voice);
            std::mem::forget(old_timing);
        }
        // A socket file nobody is bound to, as a killed listener leaves.
        drop(
            std::os::unix::net::UnixDatagram::bind(old.join("diagnostics/subs/health.999.sock"))
                .unwrap(),
        );
        // The old OS's own declarations, by its name for the types.
        for (topic, line) in [
            (
                "voice/state",
                r#"{"type":"lamp_msgs/VoiceState","version":1,"kind":"latest","period_ms":1000}"#,
            ),
            (
                "voice/timing",
                r#"{"type":"lamp_msgs/VoiceTiming","version":1,"kind":"latest","period_ms":100,"lifespan_ms":500}"#,
            ),
            (
                "diagnostics",
                r#"{"type":"lamp_msgs/Diagnostic","version":1,"kind":"event","period_ms":1000}"#,
            ),
        ] {
            if old.join(topic).is_dir() {
                std::fs::write(old.join(topic).join("declaration"), format!("{line}\n")).unwrap();
            }
        }
        let link = base.join("pai-bus");
        std::os::unix::fs::symlink(&old, &link).unwrap();
        // The new OS, through the link.
        let bus = Bus::new(&link).unwrap();
        let mut health = bus
            .subscribe_typed(
                pai_msgs::Diagnostic::TOPIC,
                "health",
                pai_msgs::Diagnostic::TYPE,
            )
            .unwrap();
        let mut states = bus
            .subscribe_typed(VoiceState::TOPIC, "expression", VoiceState::TYPE)
            .unwrap();
        let mut timing = bus
            .subscribe_typed(
                pai_msgs::VoiceTiming::TOPIC,
                "expression",
                pai_msgs::VoiceTiming::TYPE,
            )
            .unwrap();
        let mut progress = bus
            .subscribe_typed(
                pai_msgs::VoiceProgress::TOPIC,
                "expression",
                pai_msgs::VoiceProgress::TYPE,
            )
            .unwrap();
        let mut voice = BusOut::on(&bus).unwrap();
        let mut said_timing = ExpressionOut::on(&bus, "boot", "voice-new").unwrap();
        let start = pai_ipc::monotonic_us();
        let (mut state_heard, mut health_heard, mut timing_heard) = (0, 0, 0);
        for step in 0..12u64 {
            let now = pai_ipc::monotonic_us();
            voice.state(
                Some(if step % 2 == 0 {
                    RingPhase::Listening
                } else {
                    RingPhase::Speaking
                }),
                now,
            );
            voice.report(true, None, now + step * 1_000_000, None);
            let phase = [
                RingPhase::Listening,
                RingPhase::Waiting,
                RingPhase::Speaking,
            ][step as usize % 3];
            said_timing.tick(crate::expression_out::tests::seen(
                now,
                Some(2 + step),
                Some(phase),
            ));
            let fresh = |m: &pai_bus::Message| m.header.at_us >= start || m.header.seq > 0;
            while let Some(m) = states.recv(Duration::from_millis(20)).unwrap() {
                state_heard += usize::from(fresh(&m));
            }
            while let Some(m) = health.recv(Duration::from_millis(20)).unwrap() {
                health_heard += usize::from(m.header.source == SOURCE);
            }
            for sub in [&mut timing, &mut progress] {
                while let Some(_m) = sub.recv(Duration::from_millis(20)).unwrap() {
                    timing_heard += 1;
                }
            }
        }
        let _ = std::fs::remove_dir_all(&base);
        assert!(state_heard > 0, "no fresh voice/state through the link");
        assert!(health_heard > 0, "no voice diagnostics through the link");
        assert!(
            timing_heard > 0,
            "no voice timing or progress through the link"
        );
    }
}
