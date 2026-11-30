//! Optional, bounded attention evidence. Passing face IDs are validated and
//! discarded; only counts, a same-track conjunction and source cursors remain.
use crate::read::Clock;
use lamp_bus::{Kind, Message};
use lamp_msgs::{AttentionState, HumanAttention, Speech};
use std::time::Duration;

pub const ENVIRONMENT: &str = "LAMP_WORLD_ATTENTION";
pub const LASTS_US: u64 = 2_000_000;
const MOST_BYTES: usize = 4096;

pub fn enabled() -> bool {
    std::env::var(ENVIRONMENT).as_deref() == Ok("on")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    Accepted,
    Refused,
    Late,
    Unreadable,
    Ignored,
}

#[derive(Debug)]
struct Cursor {
    boot: String,
    seq: u64,
    at_us: u64,
}

#[derive(Clone, Copy, Debug)]
struct Seen {
    at_us: u64,
    people: u8,
    known: u8,
    facing: u8,
    facing_mouth: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct View {
    pub state: AttentionState,
    pub people: u8,
    pub known: u8,
    pub facing: u8,
    pub to_lamp: bool,
}

impl View {
    const UNKNOWN: Self = Self {
        state: AttentionState::Unknown,
        people: 0,
        known: 0,
        facing: 0,
        to_lamp: false,
    };
}

#[derive(Debug, Default)]
pub(crate) struct Attention {
    enabled: bool,
    seen: Option<Seen>,
    cursor: Option<Cursor>,
    heard: Option<Cursor>,
    cut_at_us: u64,
    heard_cut_at_us: u64,
}

impl Attention {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn unknown(&mut self, at_us: u64) {
        self.seen = None;
        self.heard_gone(at_us.max(self.cursor.as_ref().map_or(0, |cursor| cursor.at_us)));
    }

    pub fn gone(&mut self, now_us: u64) {
        self.unknown(now_us);
        self.cut_at_us = self.cut_at_us.max(now_us);
    }

    pub fn heard_gone(&mut self, at_us: u64) {
        // Keep a time barrier after clearing the line. A queued earlier
        // event must not supply a new sitting or resurrect an empty line.
        self.heard_cut_at_us = self
            .heard_cut_at_us
            .max(at_us)
            .max(self.heard.as_ref().map_or(0, |heard| heard.at_us));
        self.heard = None;
    }

    fn refuse(&mut self, result: Read, now_us: u64) -> Read {
        // An invalid envelope has no trustworthy capture boundary. Retire
        // through the local read time, never through its claimed timestamp.
        self.unknown(now_us);
        result
    }

    /// The production reader also checks the topic's complete declaration.
    /// Here the envelope, payload and capture deadline are checked even for
    /// direct callers. Bus transport's expiry grace does not extend this look.
    pub fn take(&mut self, message: &Message, clock: Clock<'_>) -> Read {
        if !self.enabled {
            return Read::Ignored;
        }
        let h = &message.header;
        if h.topic != HumanAttention::TOPIC
            || h.type_name.as_deref() != Some(HumanAttention::TYPE)
            || h.source != HumanAttention::SOURCE
            || h.kind != Kind::Latest
            || h.enc != lamp_bus::JSON
            || h.expires_ms != Some(LASTS_US / 1_000)
            || !publisher_boot(&h.boot)
            || h.seq == 0
            || clock.boot.is_none()
            || h.clock.as_deref() != clock.boot
            || h.at_us == 0
            || h.at_us > clock.now_us
        {
            return self.refuse(Read::Refused, clock.now_us);
        }
        if message.expired || clock.now_us - h.at_us >= LASTS_US || h.at_us <= self.cut_at_us {
            return self.refuse(Read::Late, clock.now_us);
        }
        if let Some(old) = &self.cursor {
            if h.at_us <= old.at_us || (h.boot == old.boot && h.seq <= old.seq) {
                return self.refuse(Read::Late, clock.now_us);
            }
            if h.boot != old.boot {
                // No heard line from the old eyes' sitting can supply a
                // new publisher's first facing/mouth observation.
                self.unknown(h.at_us);
            }
        }
        if message.gap > 0 {
            // A skipped observation could have retired the sitting. The
            // complete new capture may supply counts, but not an old line.
            self.heard_gone(h.at_us);
        }
        self.cursor = Some(Cursor {
            boot: h.boot.clone(),
            seq: h.seq,
            at_us: h.at_us,
        });
        if message.payload.len() > MOST_BYTES {
            return self.refuse(Read::Refused, clock.now_us);
        }
        let Ok(value) = message.parse::<HumanAttention>() else {
            return self.refuse(Read::Unreadable, clock.now_us);
        };
        if value.check().is_err() {
            return self.refuse(Read::Refused, clock.now_us);
        }
        if !value.observed {
            self.unknown(h.at_us);
            return Read::Accepted;
        }
        let mut seen = Seen {
            at_us: h.at_us,
            people: 0,
            known: 0,
            facing: 0,
            facing_mouth: false,
        };
        for face in value.faces {
            seen.people += 1;
            seen.known += u8::from(face.known);
            seen.facing += u8::from(face.facing_lamp == Some(true));
            seen.facing_mouth |= face.facing_lamp == Some(true) && face.mouth_moving == Some(true);
        }
        if seen.people == 0 {
            self.heard_gone(h.at_us);
        }
        self.seen = Some(seen);
        Read::Accepted
    }

    /// Only a fresh, nonempty line from the voice can support the visual
    /// conjunction. Speech's existing publisher may lack a clock stamp;
    /// both its wall and local monotonic ages must then be fresh. No words
    /// or request/person IDs are retained.
    pub fn hear(&mut self, speech: &Speech, message: &Message, clock: Clock<'_>) -> Read {
        if !self.enabled {
            return Read::Ignored;
        }
        let h = &message.header;
        if h.topic != Speech::TOPICS[0]
            || h.type_name.as_deref() != Some(Speech::TYPE)
            || h.source != "voice"
            || h.kind != Kind::Event
            || h.enc != lamp_bus::JSON
            || !publisher_boot(&h.boot)
            || h.seq == 0
            || h.at_us == 0
            || h.at_us > clock.now_us
            || h.clock
                .as_deref()
                .is_some_and(|boot| Some(boot) != clock.boot)
        {
            self.heard_gone(clock.now_us);
            return Read::Refused;
        }
        if h.at_us <= self.heard_cut_at_us {
            return Read::Late;
        }
        if message.expired
            || clock.now_us - h.at_us >= LASTS_US
            || (h.clock.is_none()
                && (h.at_unix_ms > clock.now_unix_ms
                    || clock.now_unix_ms - h.at_unix_ms >= LASTS_US / 1_000))
        {
            self.heard_gone(clock.now_us);
            return Read::Late;
        }
        if self
            .heard
            .as_ref()
            .is_some_and(|old| h.at_us <= old.at_us || (h.boot == old.boot && h.seq <= old.seq))
        {
            // A repeated line does not renew its age or erase a newer one.
            return Read::Late;
        }
        if speech.text.chars().any(char::is_alphanumeric) {
            self.heard = Some(Cursor {
                boot: h.boot.clone(),
                seq: h.seq,
                at_us: h.at_us,
            });
        } else {
            self.heard_gone(h.at_us);
        }
        Read::Accepted
    }

    fn fresh(&self, now_us: u64) -> Option<Seen> {
        self.seen
            .filter(|seen| now_us >= seen.at_us && now_us - seen.at_us < LASTS_US)
    }

    pub fn view(&self, now_us: u64) -> Option<View> {
        if !self.enabled {
            return None;
        }
        Some(self.fresh(now_us).map_or(View::UNKNOWN, |seen| View {
            state: AttentionState::Observed,
            people: seen.people,
            known: seen.known,
            facing: seen.facing,
            to_lamp:
                seen.facing_mouth
                    && self.heard.as_ref().is_some_and(|heard| {
                        now_us >= heard.at_us && now_us - heard.at_us < LASTS_US
                    }),
        }))
    }

    /// A derived snapshot may not outlive either piece of evidence for its
    /// address judgment, even if world stops before publishing Unknown.
    pub fn remaining(&self, now_us: u64) -> Option<Duration> {
        let seen = self.fresh(now_us)?;
        let mut remaining = LASTS_US - (now_us - seen.at_us);
        if self.view(now_us).is_some_and(|view| view.to_lamp)
            && let Some(heard) = &self.heard
        {
            remaining = remaining.min(LASTS_US - (now_us - heard.at_us));
        }
        Some(Duration::from_micros(remaining))
    }
}

fn publisher_boot(boot: &str) -> bool {
    boot.len() == 16 && boot.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests;
