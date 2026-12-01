//! lamp-world (#9154, the core loop #9152, `docs/world.md`): the senses,
//! merged into one snapshot of the moment, `world/state`. It decides nothing
//! and moves nothing. Every input is read for counts, times and states only:
//! a heard or said line's words are never kept, and no name, face id or
//! picture reaches the snapshot ([`lamp_msgs::WorldState`] has no text).
pub mod attention;
pub mod read;

/// The bus name lamp-world publishes `world/state` and its diagnostics
/// under. The bus takes `[a-z][a-z0-9_]{0,31}` and refuses a `-`:
/// `lamp-world` stopped it at its start (#9161).
pub const PUBLISHER: &str = "lamp_world";
/// The bus name it reads every sense's topic under.
pub const SUBSCRIBER: &str = "world";
/// Every name lamp-world publishes under. A new one is added here, and a
/// test holds each to the bus's own rule (`tests/program.rs`).
pub const PUBLISHERS: [&str; 1] = [PUBLISHER];
/// Every name lamp-world subscribes under, held to the same rule.
pub const SUBSCRIBERS: [&str; 1] = [SUBSCRIBER];

use lamp_msgs::{
    AgentState, Faces, HumanFamiliar, LineBy, LineSource, MicrophonePrivacy, Room, RoomPresence,
    RoomState, SaidLine, ScheduleDue, SlideState, SoundClasses, Speech, SpokeKind, TalkingTo,
    TaskStatus, TurnVerdict, Voice, VoiceMute, VoicePlayout, VoiceState, VoiceTurn, WorldState,
};

/// The voice's follow-on window after the lamp's words
/// (`crates/voice/src/follows_on.rs`, `WITHIN_US`).
pub const WINDOW_US: u64 = 20_000_000;
/// A line begun this soon after a call let out is the call's
/// (`second_provider/worker.rs`, `CALL_CARRIES_FOR`).
pub const CALL_CARRIES_US: u64 = 15_000_000;
/// A person's line heard this recently is talking now.
pub const TALKING_US: u64 = 2_000_000;
/// Voices are counted over this long.
pub const VOICES_US: u64 = 60_000_000;
/// The newest verdict says to whom the talking is for this long.
pub const VERDICT_US: u64 = 30_000_000;
/// Faces, a recognition or a sound score older than this mean nothing.
pub const SEEN_US: u64 = 5_000_000;
/// The slide's reading is published many times a second: older than this,
/// it is not known.
pub const SLIDE_US: u64 = 1_000_000;
/// A held line with no answer this long after it was heard was held back,
/// when the voice says no verdicts of its own (`voice/turn`).
pub const ANSWER_WAIT_US: u64 = 10_000_000;
/// A reminder due this recently makes the lamp's next words a reminder.
pub const DUE_US: u64 = 60_000_000;
/// A hello this recently makes the lamp's next words a greeting.
pub const HELLO_US: u64 = 10_000_000;
/// A speech score this high in a fresh window is someone talking.
pub const SPEECH_SCORE: f32 = 0.6;
/// The voice says its state on each change and once a second
/// (`VoiceState::declaration`): a state not said again in three periods is
/// not known, and a voice last said to be speaking is not speaking still.
pub const VOICE_STATE_US: u64 = 3_000_000;
/// Presence is said once a second and each value lasts this long
/// (`RoomPresence::LASTS`): a reader takes no fresh value as not known.
pub const PRESENCE_US: u64 = 3_000_000;
/// The voice's mute lasts this long (`VoiceMute::declaration`): older, it is
/// not known, and not read as muted.
pub const MUTE_US: u64 = 3_000_000;

/// What the senses said, kept as times and counts.
#[derive(Debug, Default)]
pub struct World {
    attention: attention::Attention,
    faces: Option<(u64, u8, u8)>,
    familiar: Option<(u64, bool)>,
    /// When presence was said, and since when nobody has been at the lamp.
    presence: Option<(u64, Option<u64>)>,
    room: Option<Room>,
    another_voice_at: Option<u64>,
    /// The voice's state, and when it said it.
    voice: Option<(u64, Voice)>,
    /// When the voice was last gone, or began again: the window it kept
    /// went with it.
    voice_gone_at: Option<u64>,
    words_end_at: Option<u64>,
    words_kind: Option<SpokeKind>,
    called_at: Option<u64>,
    heard_at: Option<u64>,
    line_heard_at: Option<u64>,
    pending: Vec<(u64, u64)>,
    verdict: Option<(u64, TurnVerdict)>,
    turns_said: bool,
    speech_score_at: Option<u64>,
    slide: Option<(u64, SlideState)>,
    /// The voice's mute, and when it said it.
    mute: Option<(u64, bool)>,
    tasks_running: u16,
    due_at: Option<u64>,
    hello_at: Option<u64>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// The attention consumer is explicit, never enabled by a topic alone.
    pub fn with_attention(enabled: bool) -> Self {
        Self {
            attention: attention::Attention::new(enabled),
            ..Self::default()
        }
    }

    pub fn attention_enabled(&self) -> bool {
        self.attention.enabled()
    }

    /// Bound the emitted envelope to the source evidence it contains.
    pub fn output_lifetime(&self, now_us: u64) -> std::time::Duration {
        self.attention
            .remaining(now_us)
            .unwrap_or(WorldState::LASTS)
            .min(WorldState::LASTS)
    }

    /// The faces in view: how many, and how many turned to the lamp.
    pub fn faces(&mut self, faces: &Faces, at_us: u64) {
        let count = |n: usize| u8::try_from(n).unwrap_or(u8::MAX);
        let facing = faces
            .faces
            .iter()
            .filter(|face| face.facing == Some(true))
            .count();
        self.faces = Some((at_us, count(faces.faces.len()), count(facing)));
        // Nobody in view: whoever the eyes recognised has gone, and a face
        // that comes next is someone to recognise again (#9161).
        if faces.faces.is_empty() {
            self.familiar = None;
        }
    }

    /// Whether the eyes recognise the person at the lamp: a level, never who.
    pub fn familiar(&mut self, familiar: &HumanFamiliar, at_us: u64) {
        self.familiar = Some((at_us, familiar.level.is_some()));
    }

    /// Nobody at the lamp for a while clears who was talking to whom.
    pub fn presence(&mut self, presence: &RoomPresence, at_us: u64) {
        let nobody_since = (!presence.someone)
            .then(|| at_us.saturating_sub(u64::from(presence.nobody_s) * 1_000_000));
        self.presence = Some((at_us, nobody_since));
    }

    pub fn room(&mut self, room: &RoomState, at_us: u64) {
        self.room = Some(room.state);
        if room.another_voice == Some(true) {
            self.another_voice_at = Some(at_us);
        }
    }

    /// `room/state`'s source is gone (the bus's `SourceGone`). It says the
    /// room only when it changes: with nobody to say it, the room is not
    /// known (#9161).
    pub fn room_gone(&mut self) {
        self.room = None;
    }

    /// lamp-name heard its name: the call a line may be let out on, and
    /// the start of its 15 s carry.
    pub fn name_heard(&mut self, at_us: u64) {
        self.called_at = Some(at_us);
    }

    pub fn voice_state(&mut self, state: &VoiceState, at_us: u64) {
        let was = self.voice.replace((at_us, state.state));
        if was.is_some_and(|(_, voice)| voice == Voice::Speaking) && state.state != Voice::Speaking
        {
            self.words_end(at_us, None);
        }
    }

    /// The voice is gone (the bus's `SourceGone` on `voice/state`) or began
    /// again (a new publisher's first state), at `at_us`. What it said of
    /// itself is not known, and the window it kept went with it: a voice
    /// begun again keeps none (#9161).
    pub fn voice_gone(&mut self, at_us: u64) {
        self.attention.heard_gone(at_us);
        self.voice_unknown();
        if self.voice_gone_at.is_none_or(|gone| at_us > gone) {
            self.voice_gone_at = Some(at_us);
        }
    }

    /// The voice's state is not known any more. Last said to be speaking,
    /// its words went on until then, and no longer.
    fn voice_unknown(&mut self) {
        if let Some((said_at, Voice::Speaking)) = self.voice.take() {
            self.words_end(said_at, None);
        }
    }

    /// A person's line, heard as it comes and when it is finished. Only its
    /// time and its request number are kept: never its words.
    pub fn heard(&mut self, speech: &Speech, at_us: u64) {
        self.heard_at = Some(at_us);
        if speech.finished && speech.text.chars().any(char::is_alphanumeric) {
            self.line_heard_at = Some(at_us);
            if let Some(request) = speech.request {
                self.pending.retain(|(_, pending)| *pending != request);
                self.pending.push((at_us, request));
                if self.pending.len() > 16 {
                    self.pending.remove(0);
                }
            }
        }
    }

    /// The lamp answered `request`: said to the lamp, when the voice says
    /// no verdicts of its own.
    pub fn said(&mut self, speech: &Speech, at_us: u64) {
        if let Some(request) = speech.request {
            let before = self.pending.len();
            self.pending.retain(|(_, pending)| *pending != request);
            if self.pending.len() < before && !self.turns_said {
                self.verdict = Some((at_us, TurnVerdict::Answered));
            }
        }
    }

    /// The voice's verdict on a turn (`voice/turn`): the truth, when said.
    pub fn turn(&mut self, turn: &VoiceTurn, at_us: u64) {
        self.turns_said = true;
        self.pending.retain(|(_, pending)| *pending != turn.request);
        self.verdict = Some((at_us, turn.verdict));
    }

    /// A line the lamp says (`voice/line`): a reply when it has played to
    /// its end or been cut, any other line as it begins.
    pub fn line(&mut self, line: &SaidLine, at_us: u64) {
        let kind = if line.by == LineBy::Lamp
            && line.source == LineSource::Reply
            && line.request.is_some()
        {
            SpokeKind::Answer
        } else if line.by == LineBy::Lamp && self.within(self.hello_at, HELLO_US, at_us) {
            SpokeKind::Greeting
        } else if line.request.is_none() && self.within(self.due_at, DUE_US, at_us) {
            SpokeKind::Reminder
        } else {
            SpokeKind::Other
        };
        self.words_kind = Some(kind);
        if line.source == LineSource::Reply {
            self.words_end(at_us, Some(kind));
        }
    }

    /// The lamp's sound playing: its words last at least this long.
    pub fn playout(&mut self, _playout: &VoicePlayout, at_us: u64) {
        self.words_end(at_us, None);
    }

    pub fn mute(&mut self, mute: &VoiceMute, at_us: u64) {
        self.mute = Some((at_us, mute.muted));
    }

    /// The slide as the voice reads it, from a reading already checked as
    /// the voice checks it ([`read::feed`]). A closed or unknown slide is
    /// never taken as open, and an older reading never replaces a newer one.
    pub fn privacy(&mut self, privacy: &MicrophonePrivacy, at_us: u64) {
        if self.slide.is_some_and(|(newest, _)| at_us < newest) {
            return;
        }
        let state = match privacy.physical_muted {
            Some(true) => SlideState::Closed,
            Some(false) => SlideState::Open,
            None if privacy.no_slide && privacy.permitted => SlideState::Open,
            None => SlideState::Unknown,
        };
        self.slide = Some((at_us, state));
    }

    pub fn tasks(&mut self, status: &TaskStatus) {
        let running = status
            .tasks
            .iter()
            .filter(|task| {
                matches!(
                    task.state,
                    AgentState::Working | AgentState::Starting | AgentState::Installing
                )
            })
            .count();
        self.tasks_running = u16::try_from(running).unwrap_or(u16::MAX);
    }

    /// A reminder or timer waiting to be said.
    pub fn due(&mut self, due: &ScheduleDue, at_us: u64) {
        if due.pending > 0 {
            self.due_at = Some(at_us);
        }
    }

    /// The voice's hello on someone's arrival.
    pub fn arrival(&mut self, at_us: u64) {
        self.hello_at = Some(at_us);
    }

    /// The ears' speech score in a fresh window: someone talking.
    pub fn sound(&mut self, sound: &SoundClasses, at_us: u64) {
        if let SoundClasses::Scored { scores, .. } = sound
            && scores.speech >= SPEECH_SCORE
        {
            self.speech_score_at = Some(at_us);
        }
    }

    /// The moment, as of `now_us` on the lamp's monotonic clock, with the
    /// lamp's quiet hours told. `seq` and `at_ms` are the caller's.
    pub fn snapshot(&mut self, now_us: u64, quiet_hours: bool) -> WorldState {
        self.held_back_unanswered(now_us);
        if self
            .voice
            .is_some_and(|(at, _)| now_us.saturating_sub(at) > VOICE_STATE_US)
        {
            self.voice_unknown();
        }
        let fresh = |at: u64, within: u64| now_us.saturating_sub(at) <= within;
        let (mut people_in_view, mut facing_lamp) = match self.faces {
            Some((at, people, facing)) if fresh(at, SEEN_US) => (people, facing),
            _ => (0, 0),
        };
        // Of the faces in view now: a recognition with nobody in view is of
        // someone gone (#9161).
        let mut known_in_view = match self.familiar {
            Some((at, true)) if fresh(at, SEEN_US) => 1u8.min(people_in_view),
            _ => 0,
        };
        let someone_talking = self.heard_at.is_some_and(|at| fresh(at, TALKING_US))
            || self.speech_score_at.is_some_and(|at| fresh(at, TALKING_US));
        let another_voice = self.another_voice_at.is_some_and(|at| fresh(at, VOICES_US));
        let voices_recent = if another_voice {
            2
        } else if self.line_heard_at.is_some_and(|at| fresh(at, VOICES_US)) {
            1
        } else {
            0
        };
        let nobody_long = match self.presence {
            Some((at, Some(since))) if fresh(at, PRESENCE_US) => {
                now_us.saturating_sub(since) > CALL_CARRIES_US
            }
            _ => false,
        };
        let mut talking_to = match self.verdict {
            Some((at, verdict)) if fresh(at, VERDICT_US) && !nobody_long => match verdict {
                TurnVerdict::Answered => TalkingTo::Lamp,
                TurnVerdict::HeldBack if people_in_view >= 2 || another_voice => {
                    TalkingTo::EachOther
                }
                TurnVerdict::HeldBack => TalkingTo::Unknown,
            },
            _ => TalkingTo::Unknown,
        };
        let attention = self.attention.view(now_us).map(|view| {
            people_in_view = view.people;
            known_in_view = view.known;
            facing_lamp = view.facing;
            talking_to = if view.to_lamp {
                TalkingTo::Lamp
            } else {
                TalkingTo::Unknown
            };
            view.state
        });
        let voice = self.voice.map(|(_, voice)| voice);
        let speaking = voice == Some(Voice::Speaking);
        // The window runs from the lamp's newest words, unless the voice
        // that kept it has gone since.
        let window_from = self
            .words_end_at
            .filter(|end| self.voice_gone_at.is_none_or(|gone| *end > gone));
        let window_left_us = if speaking {
            WINDOW_US
        } else {
            window_from.map_or(0, |end| {
                WINDOW_US.saturating_sub(now_us.saturating_sub(end))
            })
        };
        let call_carries = self.called_at.is_some_and(|at| fresh(at, CALL_CARRIES_US));
        let in_turn = matches!(
            voice,
            Some(Voice::Listening | Voice::Thinking | Voice::Speaking)
        );
        let (lamp_last_spoke_ms_ago, lamp_last_spoke_kind) = match self.words_end_at {
            Some(end) => (
                Some(if speaking {
                    0
                } else {
                    now_us.saturating_sub(end) / 1_000
                }),
                Some(self.words_kind.unwrap_or(SpokeKind::Other)),
            ),
            None if speaking => (Some(0), Some(self.words_kind.unwrap_or(SpokeKind::Other))),
            None => (None, None),
        };
        let privacy = match self.slide {
            Some((at, state)) if fresh(at, SLIDE_US) => state,
            _ => SlideState::Unknown,
        };
        let window_left_ms = u32::try_from(window_left_us / 1_000).unwrap_or(u32::MAX);
        WorldState {
            attention,
            people_in_view,
            known_in_view,
            facing_lamp,
            someone_talking,
            talking_to,
            voices_recent,
            lamp_last_spoke_ms_ago,
            lamp_last_spoke_kind,
            conversation_open: in_turn || window_left_ms > 0 || call_carries,
            window_left_ms,
            tasks_running: self.tasks_running,
            privacy,
            muted: matches!(self.mute, Some((at, true)) if fresh(at, MUTE_US)),
            quiet_hours,
            room: self.room.unwrap_or(Room::Unknown),
            at_ms: now_us / 1_000,
            seq: 1,
        }
    }

    /// Whether `at` is set and within `span` before `now_us`.
    fn within(&self, at: Option<u64>, span: u64, now_us: u64) -> bool {
        at.is_some_and(|at| now_us.saturating_sub(at) <= span)
    }

    /// The lamp's words reached at least `at_us`; a kind, if one is told.
    fn words_end(&mut self, at_us: u64, kind: Option<SpokeKind>) {
        if self.words_end_at.is_none_or(|end| at_us >= end) {
            self.words_end_at = Some(at_us);
        }
        if let Some(kind) = kind {
            self.words_kind = Some(kind);
        }
    }

    /// With no verdicts from the voice, a finished line still unanswered
    /// after [`ANSWER_WAIT_US`] was held back.
    fn held_back_unanswered(&mut self, now_us: u64) {
        if self.turns_said {
            return;
        }
        if let Some(&(at, _)) = self
            .pending
            .iter()
            .rev()
            .find(|(at, _)| now_us.saturating_sub(*at) > ANSWER_WAIT_US)
        {
            self.pending
                .retain(|(pending_at, _)| now_us.saturating_sub(*pending_at) <= ANSWER_WAIT_US);
            if self.verdict.is_none_or(|(verdict_at, _)| verdict_at < at) {
                self.verdict = Some((at, TurnVerdict::HeldBack));
            }
        }
    }
}

/// A snapshot is said at least this often, changed or not.
pub const HEARTBEAT_US: u64 = 1_000_000;

/// When a snapshot is said: at once when the moment changes, and once a
/// second when it doesn't. Each one said is numbered from 1.
#[derive(Debug, Default)]
pub struct Cadence {
    last: Option<(WorldState, u64)>,
    valid_until_us: u64,
    seq: u64,
}

impl Cadence {
    /// `snapshot`, numbered, if it is to be said at `now_us`; else nothing.
    pub fn take(&mut self, snapshot: WorldState, now_us: u64) -> Option<WorldState> {
        self.take_for(snapshot, now_us, WorldState::LASTS)
    }

    /// Renew unchanged counts before a short output lease expires, only
    /// when newer input evidence actually extends that lease. The 50 ms
    /// margin matches the program's idle poll, not a scheduling guarantee.
    pub fn take_for(
        &mut self,
        mut snapshot: WorldState,
        now_us: u64,
        lasting: std::time::Duration,
    ) -> Option<WorldState> {
        let valid_until =
            now_us.saturating_add(u64::try_from(lasting.as_micros()).unwrap_or(u64::MAX));
        let due = self.last.as_ref().is_none_or(|(last, at)| {
            !same(last, &snapshot)
                || now_us.saturating_sub(*at) >= HEARTBEAT_US
                || (valid_until > self.valid_until_us
                    && now_us.saturating_add(50_000) >= self.valid_until_us)
        });
        if !due {
            return None;
        }
        self.seq += 1;
        snapshot.seq = self.seq;
        self.last = Some((snapshot, now_us));
        self.valid_until_us = valid_until;
        Some(snapshot)
    }
}

/// Two snapshots say the same moment: everything but when and which.
pub fn same(a: &WorldState, b: &WorldState) -> bool {
    WorldState {
        at_ms: 0,
        seq: 1,
        lamp_last_spoke_ms_ago: a.lamp_last_spoke_ms_ago.map(|_| 0),
        window_left_ms: u32::from(a.window_left_ms > 0),
        ..*a
    } == WorldState {
        at_ms: 0,
        seq: 1,
        lamp_last_spoke_ms_ago: b.lamp_last_spoke_ms_ago.map(|_| 0),
        window_left_ms: u32::from(b.window_left_ms > 0),
        ..*b
    }
}

#[cfg(test)]
mod tests;
