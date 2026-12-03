//! One bounded JSON request and response per connection. Mutation guards belong
//! to the local caller, never to the language model.
use crate::time::When;
use serde::{Deserialize, Serialize};

pub const MAX_LINE_BYTES: usize = 8192;
pub const MAX_REPLY_BYTES: usize = 8192;
pub const DEFAULT_PAGE_SIZE: u16 = 8;
pub const MAX_PAGE_SIZE: u16 = 8;

/// A compare-and-set guard prevents a timed-out or reordered mutation from
/// being performed twice. Reusing the exact most recent mutation returns its
/// original durable receipt; otherwise the caller must read the current state.
// Saved exactly in the delivery ledger's Ack: a new field needs a `delivery::SCHEMA`
// bump, or an older build refuses the whole ledger instead of setting it aside.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub store_id: String,
    pub revision: u64,
    pub request_id: String,
}

/// Who a voice line is, for whose reminders it hears and may change
/// (Reviewer-three's after-merge P2 on #4527, the first builder's (a)): a
/// reminder set by a person is theirs alone; one set with nobody sure (before
/// this, or by an unknown face or the room) is the room's, heard and changed
/// on every line (the first builder on #4710, 3 Nov 10:09: a guest, or an
/// owner whose face never matches, set one and could not stop it). A request
/// without one, the app's and the due reminder's own reads, sees every item,
/// as before.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Asker {
    /// The line's memory person id (`p-` and 16 hex digits), when its
    /// reads are a person's: `None` is the room's.
    #[serde(default)]
    pub person: Option<String>,
    /// The line is the owner's own.
    #[serde(default)]
    pub owner: bool,
}

impl Asker {
    /// Whether this line hears of, and may change, a reminder `set_by`: a
    /// person's only on their own line, the room's (set by no one) on all.
    pub fn may_see(&self, set_by: Option<&str>) -> bool {
        set_by.is_none_or(|person| self.person.as_deref() == Some(person))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Status {},
    List {
        #[serde(default)]
        after_id: u64,
        #[serde(default = "default_page_size")]
        limit: u16,
        #[serde(default)]
        pending_only: bool,
    },
    /// [`Request::List`] with each item's set time, `set_local` and
    /// `set_day` (the person's call, 30 Oct: "when did I set that
    /// reminder?"). A request of its own, so `List`'s items stay exactly
    /// what the delivery ledger reads strictly; an older build refuses it as
    /// `bad_request`, and the caller lists without it.
    ///
    /// With `asker`, only the items that line may see ([`Asker::may_see`]),
    /// and `not_yet_due`, how many of those are set and not yet due, and
    /// `hidden`, how many it may not see (`pending_only`'s filter kept): for
    /// the room's line (no `person`) only, a count and nothing else of them;
    /// 0 on a person's line.
    ///
    /// Its first page (`after_id` 0, not `pending_only`) also has `said`:
    /// the one-time reminders and timers already said that the line may
    /// see, newest first, from the store's said record (29e7, 2 Nov), as
    /// many as fit. Each item also has `set_unix_ms`, and the reply
    /// `now_unix_ms`, the time it was read at, and `wall_trusted` from that
    /// exact clock sample. An earlier Status reply cannot establish its trust.
    ListSet {
        #[serde(default)]
        after_id: u64,
        #[serde(default = "default_page_size")]
        limit: u16,
        #[serde(default)]
        pending_only: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asker: Option<Asker>,
    },
    Get {
        id: u64,
    },
    /// `person`: who set it, a memory person id; none when nobody is sure.
    Set {
        guard: Guard,
        text: String,
        when: When,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        person: Option<String>,
    },
    /// With `asker`, an item that line may not see is `not_found`.
    Cancel {
        guard: Guard,
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asker: Option<Asker>,
    },
    /// With `asker`, an item that line may not see is `not_found`.
    Snooze {
        guard: Guard,
        id: u64,
        delivery: u64,
        seconds: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asker: Option<Asker>,
    },
    /// Every reminder and timer `person` set, cancelled: their "forget
    /// everything about me", or the app removing them entirely. Their
    /// reminders already said go from the said record too.
    Forget {
        guard: Guard,
        person: String,
    },
    /// Someone answered a line after a reminder said late (29e7, 2 Nov):
    /// each one said late and still waiting for an answer is noticed, and
    /// moves to the said record. Unguarded: noticing twice is noticing once,
    /// and nothing is set, cancelled or said by it. An older build refuses
    /// it as `bad_request`, and its late reminders were never kept.
    Noticed {},
    // Saved exactly in the delivery ledger: a new field needs a `delivery::SCHEMA`
    // bump, or an older build refuses the whole ledger instead of setting it aside.
    Ack {
        guard: Guard,
        id: u64,
        delivery: u64,
    },
    /// Skip a pending repeating occurrence through a fixed, already missed
    /// wall-clock boundary. Advances its original cadence without recording
    /// speech. Retries retain this boundary instead of skipping through the
    /// time of the retry; an older server refuses this operation.
    SkipRepeat {
        guard: Guard,
        id: u64,
        delivery: u64,
        through_unix_ms: u64,
    },
}

const fn default_page_size() -> u16 {
    DEFAULT_PAGE_SIZE
}

impl Request {
    pub fn guard(&self) -> Option<&Guard> {
        match self {
            Self::Set { guard, .. }
            | Self::Cancel { guard, .. }
            | Self::Snooze { guard, .. }
            | Self::Forget { guard, .. }
            | Self::Ack { guard, .. }
            | Self::SkipRepeat { guard, .. } => Some(guard),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Status {} => "status",
            Self::List { .. } => "list",
            Self::ListSet { .. } => "list_set",
            Self::Get { .. } => "get",
            Self::Set { .. } => "set",
            Self::Cancel { .. } => "cancel",
            Self::Snooze { .. } => "snooze",
            Self::Forget { .. } => "forget",
            Self::Noticed {} => "noticed",
            Self::Ack { .. } => "ack",
            Self::SkipRepeat { .. } => "skip_repeat",
        }
    }

    pub fn parse(line: &[u8]) -> Result<Self, &'static str> {
        if line.len() > MAX_LINE_BYTES {
            return Err("too_long");
        }
        serde_json::from_slice(line).map_err(|_| "bad_request")
    }
}

pub fn refusal(code: &str, message: &str) -> serde_json::Value {
    serde_json::json!({"ok": false, "error": code, "message": message})
}
