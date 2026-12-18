//! Who may ask the body for a mood, a gesture or a move, by the kernel's
//! word and not the payload's (goal 9, the `body/request` topic and the mood
//! socket). A datagram names its sender to the kernel (`SO_PASSCRED`): the
//! process and the user; the bus names the unit from that process's cgroup
//! (`pai_bus::caller::Caller`), the one way the lamp names a sender.
//!
//! - A sender the body cannot name is dropped and counted, never let through.
//! - What a sender may ask depends on its unit: a mood or a named gesture
//!   from the voice, control, skills, addons, the PhysicalAI SDK's bridge or root;
//!   a whole move from skills, control and the bridge only.
//! - How much a request may claim (its priority, `replace`) is the unit's
//!   ceiling, not what the payload says; a claim above it is clamped.

use pai_bus::caller::Caller;
use pai_msgs::Priority;
use std::time::{Duration, Instant};

/// The part of the lamp that sent, as its cgroup names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Voice,
    Control,
    Skills,
    Addons,
    /// The PhysicalAI SDK's bridge (`body/mood` for an app): the PhysicalAI SDK is fully
    /// open in developer mode, so a whole move and a stamped request pass.
    Bridge,
}

impl Unit {
    fn of(name: &str) -> Option<Self> {
        match name {
            "pai-voice.service" => Some(Self::Voice),
            "pai-control.service" => Some(Self::Control),
            "pai-skills.service" => Some(Self::Skills),
            "pai-addons.service" => Some(Self::Addons),
            "pai-bridge.service" => Some(Self::Bridge),
            _ => None,
        }
    }
}

/// Who was named, once it has been allowed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Who {
    Root,
    Part(Unit),
    /// The developer's own user, under `--accept-own-user` (the virtual lamp).
    Own,
}

/// What a request is: it decides who may send it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A mood, a quiet, or a gesture named.
    Plain,
    /// A move sent whole, with its frames.
    Move,
}

impl Kind {
    /// A datagram's kind: a JSON object with a `move` key is a move, any
    /// other datagram is plain (and left to the parser to refuse if it is
    /// nothing).
    pub fn of(datagram: &[u8]) -> Self {
        match serde_json::from_slice::<serde_json::Value>(datagram) {
            Ok(serde_json::Value::Object(fields)) if fields.contains_key("move") => Self::Move,
            _ => Self::Plain,
        }
    }
}

/// Why a request was refused, for the count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// No sender came with it (no credentials, or a kept value).
    Unnamed,
    /// The sender's unit could not be read, or is none of the five.
    NoUnit,
    /// A user the body does not serve.
    User,
    /// A unit or user that may not send this kind of request.
    Kind,
}

impl Refusal {
    const ALL: [Self; 4] = [Self::Unnamed, Self::NoUnit, Self::User, Self::Kind];

    pub fn text(self) -> &'static str {
        match self {
            Self::Unnamed => "no sender named",
            Self::NoUnit => "sender's unit unknown",
            Self::User => "sender's user not served",
            Self::Kind => "kind not allowed for the sender",
        }
    }
}

/// The most a request may claim, from who sent it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ceiling {
    pub priority: Priority,
    pub replace: bool,
}

/// The body's rules for who may ask, with its count.
pub(super) struct Judge {
    lampos: Option<u32>,
    /// The user the body itself runs as, when it is not root: on a lamp
    /// whose parts all run as one login user (two older lamp models) that user
    /// is the parts', and they are judged by their unit as `pai` is.
    body_user: Option<u32>,
    own: Option<u32>,
    /// Whether this platform names no sender at all (a laptop): with
    /// `own`, an unnamed sender is then the developer's own.
    cannot_name: bool,
    refused: [u64; 4],
    clamped: u64,
    began: Option<Instant>,
}

/// How often the count of refusals is said.
const SAY_EVERY: Duration = Duration::from_secs(60);

impl Judge {
    /// `own`: the developer's own user, accepted (`--accept-own-user`, the
    /// virtual lamp only: see [`own_user_allowed`]).
    pub fn new(lampos: Option<u32>, own: Option<u32>) -> Self {
        Self::with(lampos, own, !cfg!(target_os = "linux"))
    }

    /// The body's own user (its effective uid), as one more user whose parts
    /// are judged by their unit. Root is never added: root is let in as root.
    pub fn serving_body_user(mut self, euid: u32) -> Self {
        self.body_user = Some(euid).filter(|uid| *uid != 0);
        self
    }

    pub fn with(lampos: Option<u32>, own: Option<u32>, cannot_name: bool) -> Self {
        Self {
            lampos,
            body_user: None,
            own,
            cannot_name,
            refused: [0; 4],
            clamped: 0,
            began: None,
        }
    }

    /// Whether a request of this kind from this sender is let in, and as
    /// whom. A refusal is counted here.
    pub fn allow(&mut self, caller: Option<&Caller>, kind: Kind) -> Result<Who, Refusal> {
        let verdict = self.who(caller).and_then(|who| match (who, kind) {
            (Who::Root | Who::Part(Unit::Voice | Unit::Addons), Kind::Move) => Err(Refusal::Kind),
            _ => Ok(who),
        });
        if let Err(refusal) = verdict {
            self.refused[refusal as usize] += 1;
            self.began.get_or_insert_with(Instant::now);
        }
        verdict
    }

    fn who(&mut self, caller: Option<&Caller>) -> Result<Who, Refusal> {
        let Some(caller) = caller else {
            // A laptop's datagram names nobody: under the developer's own
            // flag, that is the developer. On a lamp it is nothing.
            return if self.cannot_name && self.own.is_some() {
                Ok(Who::Own)
            } else {
                Err(Refusal::Unnamed)
            };
        };
        if caller.uid == 0 {
            return Ok(Who::Root);
        }
        if self.own == Some(caller.uid) {
            return Ok(Who::Own);
        }
        if self.lampos != Some(caller.uid) && self.body_user != Some(caller.uid) {
            return Err(Refusal::User);
        }
        // The bus read the unit from the sender's cgroup when it received
        // the datagram; none (the process gone, or in no system service) or
        // another service is not one of the five. The same holds for a lamp's
        // parts that run as the body's own user.
        caller
            .unit
            .as_deref()
            .and_then(Unit::of)
            .map(Who::Part)
            .ok_or(Refusal::NoUnit)
    }

    /// The most a request from `who` may claim.
    pub fn ceiling(who: Who) -> Ceiling {
        match who {
            Who::Part(Unit::Addons) => Ceiling {
                priority: Priority::Idle,
                replace: false,
            },
            // As today's effective level: a request with no priority is the
            // conversation's, and skills and control may claim it. What they
            // claim above it (safety, person) is the body's and the person's.
            Who::Part(Unit::Skills | Unit::Control | Unit::Bridge) => Ceiling {
                priority: Priority::Conversation,
                replace: true,
            },
            Who::Part(Unit::Voice) | Who::Root => Ceiling {
                priority: Priority::Conversation,
                replace: false,
            },
            // The developer's own program stands for every part at once.
            Who::Own => Ceiling {
                priority: Priority::Conversation,
                replace: true,
            },
        }
    }

    /// A request's claim held to `who`'s ceiling: the priority it gets, the
    /// `replace` it gets, and whether either was lowered.
    pub fn clamp(&mut self, who: Who, priority: Priority, replace: bool) -> (Priority, bool, bool) {
        let ceiling = Self::ceiling(who);
        let (got, replace_got) = (priority.min(ceiling.priority), replace && ceiling.replace);
        let lowered = got != priority || replace_got != replace;
        if lowered {
            self.clamped += 1;
            self.began.get_or_insert_with(Instant::now);
        }
        (got, replace_got, lowered)
    }

    /// The refusals and clamps since the last line, as one line, when a
    /// minute has gone since the first one: never a payload, only numbers.
    pub fn said(&mut self, now: Instant) -> Option<String> {
        let total: u64 = self.refused.iter().sum::<u64>() + self.clamped;
        let began = self.began.filter(|_| total > 0)?;
        if now.saturating_duration_since(began) < SAY_EVERY {
            return None;
        }
        let mut parts: Vec<String> = Refusal::ALL
            .iter()
            .filter(|refusal| self.refused[**refusal as usize] > 0)
            .map(|refusal| format!("{} {}", self.refused[*refusal as usize], refusal.text()))
            .collect();
        if self.clamped > 0 {
            parts.push(format!(
                "{} claims lowered to the sender's ceiling",
                self.clamped
            ));
        }
        self.refused = [0; 4];
        self.clamped = 0;
        self.began = None;
        Some(format!(
            "pai-body: requests turned away in the last minute: {}",
            parts.join(", ")
        ))
    }

    #[cfg(test)]
    pub fn refused(&self, refusal: Refusal) -> u64 {
        self.refused[refusal as usize]
    }
}

/// Whether `--accept-own-user` may be honoured by a body running as `euid`.
/// It is for the developer's virtual lamp: the product's body runs as root or
/// as the lamp's own user, and there it is refused, so no unit file or flag
/// can turn the check off on a lamp.
pub(super) fn own_user_allowed(euid: u32, lampos: Option<u32>) -> Result<u32, &'static str> {
    if euid == 0 {
        Err("--accept-own-user is refused for root")
    } else if lampos == Some(euid) {
        Err("--accept-own-user is refused for the lamp's own user")
    } else {
        Ok(euid)
    }
}

#[cfg(test)]
#[path = "senders/tests.rs"]
mod tests;
