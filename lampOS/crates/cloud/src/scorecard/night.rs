//! The uploader's night gate: the same admission rule as the lamp's other
//! night runners and the scorecard's collector. In the night window,
//! [`FROM_HOUR`] to [`UNTIL_HOUR`] local, after [`QUIET_FOR`] of quiet
//! looked at every [`LOOK_EVERY`] without a gap: the voice resting and the
//! room quiet (each said within [`STATE_LASTS_MS`]), the voice's privacy
//! lease permitting the microphones (the slide open), nothing heard or
//! said, no touch, pet, gesture, held control or hand on the head, and the
//! clock synchronized. Anything else, a missed look included, starts the
//! quiet again; so does any activity while a pass runs, which then stops
//! before its next send.
//!
//! Pure in [`Quiet`] and [`window`]; [`BusNight`] reads the bus, never
//! publishes.
use std::io;
use std::time::Duration;

use jiff::tz::TimeZone;
use lamp_bus::{Bus, Message, Subscriber};
use lamp_msgs::{
    ControlsState, Hand, MicrophonePrivacy, Room, RoomState, TouchState, Voice, VoiceState,
};

/// The night window's first local hour.
pub const FROM_HOUR: i8 = 3;
/// The hour the night window ends, local.
pub const UNTIL_HOUR: i8 = 6;
/// Quiet needed before a send.
pub const QUIET_FOR: Duration = Duration::from_secs(20 * 60);
/// A state said longer ago than this is not known any more.
pub const STATE_LASTS_MS: u64 = 3_000;
/// How often the gate looks while in the window.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The subscriber's name on the bus.
pub const SUBSCRIBER: &str = "cloud_scorecard";
/// The most messages drained from one event topic at one look.
const MOST_DRAINED: usize = 256;

/// The window's local date when `unix_ms` is in it.
pub fn window(unix_ms: u64, zone: &TimeZone) -> Option<String> {
    let at = jiff::Timestamp::from_millisecond(i64::try_from(unix_ms).ok()?)
        .ok()?
        .to_zoned(zone.clone());
    ((2000..=2099).contains(&at.year()) && (FROM_HOUR..UNTIL_HOUR).contains(&at.hour()))
        .then(|| at.date().to_string())
}

/// Continuous quiet, from looks at wall times.
#[derive(Clone, Debug, Default)]
pub struct Quiet {
    since_ms: Option<u64>,
    last_ms: Option<u64>,
}

impl Quiet {
    /// Starts the quiet again.
    pub fn reset(&mut self) {
        self.since_ms = None;
    }

    /// One look at `now_ms`: whether the lamp is calm now. True once it has
    /// been calm at every look for [`QUIET_FOR`], with no look more than
    /// [`STATE_LASTS_MS`] after the last (a paused process can't count the
    /// time it didn't see) and no clock going back.
    pub fn look(&mut self, calm: bool, now_ms: u64) -> bool {
        let continuous = self
            .last_ms
            .is_none_or(|last| now_ms >= last && now_ms - last <= STATE_LASTS_MS);
        self.last_ms = Some(now_ms);
        if !calm || !continuous {
            self.reset();
            return false;
        }
        let since = *self.since_ms.get_or_insert(now_ms);
        now_ms.saturating_sub(since) >= QUIET_FOR.as_millis() as u64
    }
}

/// A message said within [`STATE_LASTS_MS`] of `now_ms`, by `source`.
fn fresh(message: &Message, source: &str, now_ms: u64) -> bool {
    let header = &message.header;
    header.source == source
        && header.enc == lamp_bus::JSON
        && header.at_unix_ms <= now_ms.saturating_add(lamp_bus::EXPIRY_GRACE_MS)
        && now_ms.saturating_sub(header.at_unix_ms) <= STATE_LASTS_MS
}

/// The bus's side of the gate: what the voice, the room, the privacy lease
/// and the controls say now, and whether anything happened since the last
/// look.
pub struct BusNight {
    bus: Bus,
    events: Vec<Subscriber>,
}

impl BusNight {
    pub fn new(bus: Bus) -> io::Result<Self> {
        let topics = [
            ("voice/heard", lamp_msgs::Speech::TYPE),
            ("voice/said", lamp_msgs::Speech::TYPE),
            (
                lamp_msgs::ControlGesture::TOPIC,
                lamp_msgs::ControlGesture::TYPE,
            ),
            (lamp_msgs::TouchEvent::TOPIC, lamp_msgs::TouchEvent::TYPE),
            (lamp_msgs::HeadPet::TOPIC, lamp_msgs::HeadPet::TYPE),
        ];
        let mut events = Vec::new();
        for (topic, type_name) in topics {
            events.push(bus.subscribe_typed(topic, SUBSCRIBER, type_name)?);
        }
        Ok(Self { bus, events })
    }

    /// Something happened since the last look: an event on any watched
    /// topic, one lost, or one that can't be read. Drains them all.
    fn stirred(&mut self) -> bool {
        let mut stirred = false;
        for events in &mut self.events {
            let before = events.statistics().gaps;
            for _ in 0..MOST_DRAINED {
                match events.recv(Duration::ZERO) {
                    Ok(Some(_)) => stirred = true,
                    Ok(None) => break,
                    Err(_) => {
                        stirred = true;
                        break;
                    }
                }
            }
            stirred |= events.statistics().gaps != before;
        }
        stirred
    }

    fn latest(&self, topic: &str) -> Option<Message> {
        self.bus.latest(topic).ok().flatten()
    }

    /// Whether the lamp is calm at `now_ms`, wall ms.
    pub fn calm(&mut self, now_ms: u64) -> bool {
        // Drained first, whatever else holds, so old events never count later.
        let stirred = self.stirred();
        let resting = self.latest(VoiceState::TOPIC).is_some_and(|message| {
            fresh(&message, "voice", now_ms)
                && message
                    .parse::<VoiceState>()
                    .is_ok_and(|voice| voice.state == Voice::Resting)
        });
        let quiet_room = self.latest(RoomState::TOPIC).is_some_and(|message| {
            fresh(&message, "voice", now_ms)
                && message
                    .parse::<RoomState>()
                    .is_ok_and(|room| room.state == Room::Quiet)
        });
        let open = self
            .latest(MicrophonePrivacy::TOPIC)
            .is_some_and(|message| {
                fresh(&message, "voice", now_ms)
                    && message
                        .parse::<MicrophonePrivacy>()
                        .is_ok_and(|lease| lease.check().is_ok() && lease.permitted)
            });
        // These say nothing on some lamps; when they say something, it is idle.
        let hand_off = self.latest(Hand::TOPIC).is_none_or(|message| {
            message.parse::<Hand>().is_ok_and(|hand| !hand.pushed)
                || now_ms.saturating_sub(message.header.at_unix_ms) > STATE_LASTS_MS
        });
        let controls_idle = self.latest(ControlsState::TOPIC).is_none_or(|message| {
            now_ms.saturating_sub(message.header.at_unix_ms) > STATE_LASTS_MS
                || message.parse::<ControlsState>().is_ok_and(|state| {
                    !state.head_active
                        && state.buttons.iter().all(|button| !button.pressed)
                        && state.base_held_us.is_none_or(|held| held == 0)
                })
        });
        let touch_idle = self.latest(TouchState::TOPIC).is_none_or(|message| {
            now_ms.saturating_sub(message.header.at_unix_ms) > STATE_LASTS_MS
                || message.parse::<TouchState>().is_ok_and(|state| {
                    !state.enabled
                        || state
                            .sources
                            .iter()
                            .all(|source| source.active != Some(true))
                })
        });
        !stirred && resting && quiet_room && open && hand_off && controls_idle && touch_idle
    }
}
