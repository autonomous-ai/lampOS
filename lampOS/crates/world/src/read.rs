//! Reading the senses' topics into a [`World`] (#9154): which topics, how
//! each message is taken, and what a source gone means for the states that
//! only it says.
use crate::World;
use lamp_bus::{Message, Notice, Subscriber, monotonic_us};
use lamp_msgs::{
    Faces, HumanAttention, HumanFamiliar, MicrophonePrivacy, NameHeard, RoomPresence, RoomState,
    SaidLine, ScheduleDue, SoundClasses, Speech, TaskStatus, VoiceArrival, VoiceMute, VoicePlayout,
    VoiceState, VoiceTurn,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// At most this many messages are taken from one topic in one look.
pub const MOST_AT_ONCE: usize = 64;

/// Each topic lamp-world reads, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Attention,
    Faces,
    Familiar,
    Presence,
    Room,
    NameHeard,
    VoiceState,
    Heard,
    Said,
    Line,
    Playout,
    Turn,
    Mute,
    Privacy,
    Tasks,
    Due,
    Arrival,
    Sound,
}

impl Input {
    pub const ALL: [Input; 18] = [
        Input::Attention,
        Input::Faces,
        Input::Familiar,
        Input::Presence,
        Input::Room,
        Input::NameHeard,
        Input::VoiceState,
        Input::Heard,
        Input::Said,
        Input::Line,
        Input::Playout,
        Input::Turn,
        Input::Mute,
        Input::Privacy,
        Input::Tasks,
        Input::Due,
        Input::Arrival,
        Input::Sound,
    ];

    pub fn topic_and_type(self) -> (&'static str, &'static str) {
        match self {
            Input::Attention => (HumanAttention::TOPIC, HumanAttention::TYPE),
            Input::Faces => (Faces::TOPIC, Faces::TYPE),
            Input::Familiar => (HumanFamiliar::TOPIC, HumanFamiliar::TYPE),
            Input::Presence => (RoomPresence::TOPIC, RoomPresence::TYPE),
            Input::Room => (RoomState::TOPIC, RoomState::TYPE),
            Input::NameHeard => (NameHeard::TOPIC, NameHeard::TYPE),
            Input::VoiceState => (VoiceState::TOPIC, VoiceState::TYPE),
            Input::Heard => (Speech::TOPICS[0], Speech::TYPE),
            Input::Said => (Speech::TOPICS[1], Speech::TYPE),
            Input::Line => (SaidLine::TOPIC, SaidLine::TYPE),
            Input::Playout => (VoicePlayout::TOPIC, VoicePlayout::TYPE),
            Input::Turn => (VoiceTurn::TOPIC, VoiceTurn::TYPE),
            Input::Mute => (VoiceMute::TOPIC, VoiceMute::TYPE),
            Input::Privacy => (MicrophonePrivacy::TOPIC, MicrophonePrivacy::TYPE),
            Input::Tasks => (TaskStatus::TOPIC, TaskStatus::TYPE),
            Input::Due => (ScheduleDue::TOPIC, ScheduleDue::TYPE),
            Input::Arrival => (VoiceArrival::TOPIC, VoiceArrival::TYPE),
            Input::Sound => (SoundClasses::TOPIC, SoundClasses::TYPE),
        }
    }
}

/// What lamp-world has read and passed over, for its diagnostic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Messages taken into the moment.
    pub received: u64,
    /// Payloads that were not their topic's type: passed over unread.
    pub unreadable: u64,
    /// Reads that failed.
    pub failing: u64,
    /// Slide or attention evidence whose envelope or contract was refused.
    pub refused: u64,
    /// Evidence whose lease ran out, or whose capture did not advance.
    pub late: u64,
}

/// What a message is judged by as it is read: the lamp's boot, whose
/// monotonic clock a slide reading's lease runs on, and the clocks now.
#[derive(Clone, Copy, Debug)]
pub struct Clock<'a> {
    /// `lamp_bus::kernel_boot_id`, the id the voice's reader checks a lease
    /// by. None where it cannot be read: then no reading of the slide is
    /// taken, and it stays unknown.
    pub boot: Option<&'a str>,
    pub now_us: u64,
    pub now_unix_ms: u64,
}

impl<'a> Clock<'a> {
    /// The lamp's clocks, read now.
    pub fn now(boot: Option<&'a str>) -> Self {
        Self {
            boot,
            now_us: monotonic_us(),
            now_unix_ms: unix_ms(),
        }
    }
}

/// The wall clock, in ms since 1970.
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Takes one message on `input`'s topic into `world`. A payload that is
/// not its type is counted and passed over: nothing of it is said, as it
/// may hold what was heard.
pub fn feed(
    world: &mut World,
    input: Input,
    message: &Message,
    clock: Clock<'_>,
    counts: &mut Counts,
) {
    let at = message.header.at_us;
    // The first state of a voice begun again: the one before it is gone,
    // with the window it kept.
    if message.publisher_restarted && input == Input::VoiceState {
        world.voice_gone(if world.attention_enabled() {
            at.min(clock.now_us)
        } else {
            at
        });
    }
    let read = match input {
        Input::Attention => {
            count_attention(world.attention.take(message, clock), counts);
            return;
        }
        Input::Privacy => return slide(world, message, clock, counts),
        Input::Faces => message.parse::<Faces>().map(|v| world.faces(&v, at)),
        Input::Familiar => message
            .parse::<HumanFamiliar>()
            .map(|v| world.familiar(&v, at)),
        Input::Presence => message
            .parse::<RoomPresence>()
            .map(|v| world.presence(&v, at)),
        Input::Room => message.parse::<RoomState>().map(|v| world.room(&v, at)),
        Input::NameHeard => message.parse::<NameHeard>().map(|_| world.name_heard(at)),
        Input::VoiceState => message
            .parse::<VoiceState>()
            .map(|v| world.voice_state(&v, at)),
        Input::Heard if world.attention_enabled() => {
            let Ok(speech) = message.parse::<Speech>() else {
                world.attention.heard_gone(clock.now_us);
                counts.unreadable += 1;
                return;
            };
            let result = world.attention.hear(&speech, message, clock);
            if result == crate::attention::Read::Accepted {
                world.heard(&speech, at);
            }
            count_attention(result, counts);
            return;
        }
        Input::Heard => message.parse::<Speech>().map(|v| world.heard(&v, at)),
        Input::Said => message.parse::<Speech>().map(|v| world.said(&v, at)),
        Input::Line => message.parse::<SaidLine>().map(|v| world.line(&v, at)),
        Input::Playout => message
            .parse::<VoicePlayout>()
            .map(|v| world.playout(&v, at)),
        Input::Turn => message.parse::<VoiceTurn>().map(|v| world.turn(&v, at)),
        Input::Mute => message.parse::<VoiceMute>().map(|v| world.mute(&v, at)),
        Input::Tasks => message.parse::<TaskStatus>().map(|v| world.tasks(&v)),
        Input::Due => message.parse::<ScheduleDue>().map(|v| world.due(&v, at)),
        Input::Arrival => message.parse::<VoiceArrival>().map(|_| world.arrival(at)),
        Input::Sound => message.parse::<SoundClasses>().map(|v| world.sound(&v, at)),
    };
    match read {
        Ok(()) => counts.received += 1,
        Err(_) => counts.unreadable += 1,
    }
}

fn count_attention(result: crate::attention::Read, counts: &mut Counts) {
    match result {
        crate::attention::Read::Accepted => counts.received += 1,
        crate::attention::Read::Refused => counts.refused += 1,
        crate::attention::Read::Late => counts.late += 1,
        crate::attention::Read::Unreadable => counts.unreadable += 1,
        crate::attention::Read::Ignored => {}
    }
}

/// A reading of the slide is taken only as the voice's own reader takes it
/// (`privacy_bus::LeaseReader`): `MicrophonePrivacy::from_message` on this
/// boot's clock, now. That refuses an unsound lease, one of another boot,
/// and a message whose header and lease disagree (#9161). A refused or late
/// reading stays out of the moment, so the slide stays unknown.
fn slide(world: &mut World, message: &Message, clock: Clock<'_>, counts: &mut Counts) {
    if message.parse::<MicrophonePrivacy>().is_err() {
        counts.unreadable += 1;
        return;
    }
    let Some(boot) = clock.boot else {
        counts.refused += 1;
        return;
    };
    match MicrophonePrivacy::from_message(message, boot, clock.now_us, clock.now_unix_ms) {
        Ok(privacy) => {
            world.privacy(&privacy, message.header.at_us);
            counts.received += 1;
        }
        Err(_) => {
            // Sound as it was sent, and only read after its lease ran out.
            let header = &message.header;
            let late =
                MicrophonePrivacy::from_message(message, boot, header.at_us, header.at_unix_ms)
                    .is_ok_and(|privacy| {
                        clock.now_us >= privacy.expires_at_us
                            || header.expired_at(clock.now_unix_ms)
                    });
            if late {
                counts.late += 1;
            } else {
                counts.refused += 1;
            }
        }
    }
}

/// `input`'s source is gone now. The states said only when they change,
/// whose publishers say they are alive between changes, are not known
/// without them; the rest are events, or run out by their own age.
fn gone(world: &mut World, input: Input, now_us: u64) {
    match input {
        Input::Attention => world.attention.gone(now_us),
        Input::Heard => world.attention.heard_gone(now_us),
        Input::VoiceState => world.voice_gone(now_us),
        Input::Room => world.room_gone(),
        _ => {}
    }
}

/// Takes what is waiting on every topic, without waiting, and what the bus
/// says of each topic's source. True if anything was read.
pub fn look(
    world: &mut World,
    ears: &mut [(Input, Subscriber)],
    boot: Option<&str>,
    counts: &mut Counts,
) -> bool {
    let mut any = false;
    for (input, subscriber) in ears.iter_mut() {
        let input = *input;
        // Of the slide's readings waiting, the newest is the truth: each
        // is whole, as the voice's own reader takes them.
        let mut newest_slide = None;
        let mut attention_taken = 0;
        for _ in 0..MOST_AT_ONCE {
            match subscriber.recv(Duration::ZERO) {
                Ok(Some(message)) => {
                    any = true;
                    if input == Input::Privacy {
                        newest_slide = Some(message);
                    } else if input == Input::Attention {
                        attention_taken += 1;
                        // Every value may retire heard context, even if a
                        // later positive is waiting in this same drain.
                        // Nothing is published until look returns, so only
                        // the final coherent state can reach world/state.
                        let clock = Clock::now(boot);
                        if subscriber.declaration() != Some(&HumanAttention::declaration()) {
                            world.attention.unknown(clock.now_us);
                            counts.refused += 1;
                        } else {
                            feed(world, input, &message, clock, counts);
                        }
                    } else {
                        feed(world, input, &message, Clock::now(boot), counts);
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    counts.failing += 1;
                    if input == Input::Attention {
                        world.attention.unknown(monotonic_us());
                    }
                    break;
                }
            }
        }
        if let Some(message) = newest_slide {
            feed(world, input, &message, Clock::now(boot), counts);
        }
        if attention_taken == MOST_AT_ONCE {
            // An exhausted drain cannot establish the final observation.
            // It retires through local time, including queued older speech.
            world.attention.unknown(monotonic_us());
            counts.refused += 1;
        }
        // Gone now, by the bus's latest word on the source: a gone and a
        // back noticed together are a source that began again, whose new
        // messages were just taken.
        let gone_now = subscriber
            .notices()
            .into_iter()
            .rev()
            .find(|notice| matches!(notice, Notice::SourceGone | Notice::SourceBack))
            == Some(Notice::SourceGone);
        if gone_now {
            gone(world, input, monotonic_us());
        }
    }
    any
}
