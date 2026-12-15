//! Who may ask the body for a mood, a gesture or a move, by the kernel's
//! word and not the payload's (goal 9, the `body/request` topic and the mood
//! socket). A datagram names its sender to the kernel (`SO_PASSCRED`): the
//! process and the user. The unit is read from that process's cgroup.
//!
//! - A sender the body cannot name is dropped and counted, never let through.
//! - What a sender may ask depends on its unit: a mood or a named gesture
//!   from the voice, control, skills, addons or root; a whole move from skills
//!   and control only.
//! - How much a request may claim (its priority, `replace`) is the unit's
//!   ceiling, not what the payload says; a claim above it is clamped.
//! - The unit lookup keys its cache by the process id AND its start time, so a
//!   process id the kernel gave to another process is looked up again.

use lamp_msgs::Priority;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// The part of the lamp that sent, as its cgroup names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Voice,
    Control,
    Skills,
    Addons,
}

impl Unit {
    fn of(name: &str) -> Option<Self> {
        match name {
            "lamp-voice.service" => Some(Self::Voice),
            "lamp-control.service" => Some(Self::Control),
            "lamp-skills.service" => Some(Self::Skills),
            "lamp-addons.service" => Some(Self::Addons),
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
    /// The sender's unit could not be read, or is none of the four.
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

/// Who the kernel says sent a datagram: its process and user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Peer {
    pub pid: u32,
    pub uid: u32,
}

/// What the body reads of a process to name its unit.
pub(super) trait Processes {
    /// The process's start time in clock ticks since boot, if it is there.
    fn started(&self, pid: u32) -> Option<u64>;
    /// The process's cgroup text.
    fn cgroup(&self, pid: u32) -> Option<String>;
}

/// `/proc`.
pub(super) struct Proc;

impl Processes for Proc {
    fn started(&self, pid: u32) -> Option<u64> {
        start_of(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
    }

    fn cgroup(&self, pid: u32) -> Option<String> {
        std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()
    }
}

/// Field 22 of `/proc/<pid>/stat`: the process's start time. The command
/// name is in parentheses and may hold spaces and parentheses, so the fields
/// are counted from the last `)`.
fn start_of(stat: &str) -> Option<u64> {
    let after = &stat[stat.rfind(')')? + 1..];
    after.split_whitespace().nth(19)?.parse().ok()
}

/// Most processes whose unit is kept at once.
const MOST_KEPT: usize = 64;

/// The body's rules for who may ask, with its cache and its count.
pub(super) struct Judge<P: Processes = Proc> {
    processes: P,
    lampos: Option<u32>,
    own: Option<u32>,
    /// Whether this platform names no sender at all (a laptop): with
    /// `own`, an unnamed sender is then the developer's own.
    cannot_name: bool,
    kept: HashMap<(u32, u64), Option<Unit>>,
    refused: [u64; 4],
    clamped: u64,
    began: Option<Instant>,
}

/// How often the count of refusals is said.
const SAY_EVERY: Duration = Duration::from_secs(60);

impl Judge<Proc> {
    /// `own`: the developer's own user, accepted (`--accept-own-user`, the
    /// virtual lamp only: see [`own_user_allowed`]).
    pub fn new(lampos: Option<u32>, own: Option<u32>) -> Self {
        Self::with(Proc, lampos, own, !cfg!(target_os = "linux"))
    }
}

impl<P: Processes> Judge<P> {
    pub fn with(processes: P, lampos: Option<u32>, own: Option<u32>, cannot_name: bool) -> Self {
        Self {
            processes,
            lampos,
            own,
            cannot_name,
            kept: HashMap::new(),
            refused: [0; 4],
            clamped: 0,
            began: None,
        }
    }

    fn unit(&mut self, pid: u32) -> Option<Unit> {
        // Read the start time first and every time: a process id the
        // kernel has given to another process names another unit.
        let started = self.processes.started(pid)?;
        if let Some(unit) = self.kept.get(&(pid, started)) {
            return *unit;
        }
        let unit = self
            .processes
            .cgroup(pid)
            .and_then(|text| lamp_ipc::caller::unit_of(&text))
            .and_then(|name| Unit::of(&name));
        // The process may have gone and its id been taken between the two
        // reads: kept only if it is still the same one.
        if self.processes.started(pid) != Some(started) {
            return None;
        }
        if self.kept.len() >= MOST_KEPT {
            self.kept.clear();
        }
        self.kept.insert((pid, started), unit);
        unit
    }

    /// Whether a request of this kind from this sender is let in, and as
    /// whom. A refusal is counted here.
    pub fn allow(&mut self, peer: Option<Peer>, kind: Kind) -> Result<Who, Refusal> {
        let verdict = self.who(peer).and_then(|who| match (who, kind) {
            (Who::Root | Who::Part(Unit::Voice | Unit::Addons), Kind::Move) => Err(Refusal::Kind),
            _ => Ok(who),
        });
        if let Err(refusal) = verdict {
            self.refused[refusal as usize] += 1;
            self.began.get_or_insert_with(Instant::now);
        }
        verdict
    }

    fn who(&mut self, peer: Option<Peer>) -> Result<Who, Refusal> {
        let Some(peer) = peer else {
            // A laptop's datagram names nobody: under the developer's own
            // flag, that is the developer. On a lamp it is nothing.
            return if self.cannot_name && self.own.is_some() {
                Ok(Who::Own)
            } else {
                Err(Refusal::Unnamed)
            };
        };
        if peer.uid == 0 {
            return Ok(Who::Root);
        }
        if self.own == Some(peer.uid) {
            return Ok(Who::Own);
        }
        if self.lampos != Some(peer.uid) {
            return Err(Refusal::User);
        }
        self.unit(peer.pid).map(Who::Part).ok_or(Refusal::NoUnit)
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
            Who::Part(Unit::Skills | Unit::Control) => Ceiling {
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
            "lamp-body: requests turned away in the last minute: {}",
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
