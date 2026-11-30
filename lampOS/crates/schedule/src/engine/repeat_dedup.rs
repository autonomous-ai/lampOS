//! A repeated set within a minute reuses a series, never changes its cadence.
use super::Item;
use crate::time::{self, ClockSample, Deadline, Repeat, When};
use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};
use serde_json::{Value, json};

const WITHIN_MS: u64 = 60_000;

/// Optional creation metadata. Older writers leave it out; the existing
/// trusted creation wall time remains the fallback after a reboot or rollback.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Created {
    boot_id: String,
    boot_ms: u64,
}

impl Created {
    pub(super) fn at(now: &ClockSample) -> Self {
        Self {
            boot_id: now.boot_id.clone(),
            boot_ms: now.boot_ms,
        }
    }

    fn valid(&self) -> bool {
        ClockSample {
            unix_ms: 0,
            boot_ms: self.boot_ms,
            boot_id: self.boot_id.clone(),
            wall_trusted: true,
        }
        .check()
        .is_ok()
    }
}

/// Unreadable optional metadata must not hide an otherwise usable reminder.
pub(super) fn read_created<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Created>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Known(Created),
        Other(IgnoredAny),
    }
    Ok(match Saved::deserialize(deserializer)? {
        Saved::Known(created) if created.valid() => Some(created),
        _ => None,
    })
}

fn recent(item: &Item, now: &ClockSample) -> bool {
    let age = match &item.created_boot {
        Some(created) if created.boot_id == now.boot_id => now.boot_ms.checked_sub(created.boot_ms),
        _ if now.wall_trusted => now
            .unix_ms
            .checked_sub(item.created_unix_ms)
            .and_then(|age| u64::try_from(age).ok()),
        _ => None,
    };
    age.is_some_and(|age| age <= WITHIN_MS)
}

/// Dates name occurrences; an interval's time is generated from when it was
/// set. Neither is part of the requested series. Resolve supplies canonical
/// minutes, full-day windows and the effective named zone before this compare.
fn same_schedule(a: Option<&Repeat>, b: Option<&Repeat>) -> bool {
    match (a, b) {
        (
            Some(Repeat::Daily {
                time: a, zone: az, ..
            }),
            Some(Repeat::Daily {
                time: b, zone: bz, ..
            }),
        ) => a == b && az == bz,
        (
            Some(Repeat::Weekly {
                weekday: aw,
                time: a,
                zone: az,
                ..
            }),
            Some(Repeat::Weekly {
                weekday: bw,
                time: b,
                zone: bz,
                ..
            }),
        ) => aw == bw && a == b && az == bz,
        (
            Some(Repeat::Every {
                minutes: a,
                from: af,
                to: at,
                zone: az,
                ..
            }),
            Some(Repeat::Every {
                minutes: b,
                from: bf,
                to: bt,
                zone: bz,
                ..
            }),
        ) => a == b && af == bf && at == bt && az == bz,
        _ => false,
    }
}

pub(super) fn find<'a>(
    items: &'a [Item],
    text: &str,
    person: &Option<String>,
    deadline: &Deadline,
    now: &ClockSample,
    origin: Option<&crate::protocol::ExplicitRequest>,
) -> Option<&'a Item> {
    items.iter().find(|item| {
        item.origin.is_some() == origin.is_some()
            && item.text == text.trim()
            && item.person == *person
            && recent(item, now)
            && same_schedule(item.deadline.repeat.as_ref(), deadline.repeat.as_ref())
    })
}

/// Validate a durable reuse receipt without consulting the current clock or
/// reapplying the minute window. Its original exact request remains replayable.
pub(super) fn matches_request(
    item: &Item,
    text: &str,
    person: &Option<String>,
    when: &When,
) -> bool {
    let Some(repeat) = &item.deadline.repeat else {
        return false;
    };
    let zone = match repeat {
        Repeat::Daily { zone, .. } | Repeat::Weekly { zone, .. } | Repeat::Every { zone, .. } => {
            zone
        }
    };
    let created = ClockSample {
        unix_ms: item.created_unix_ms,
        boot_ms: 0,
        boot_id: "receipt".into(),
        wall_trusted: true,
    };
    item.text == text.trim()
        && item.person == *person
        && time::resolve(when, &created, zone)
            .is_ok_and(|deadline| same_schedule(Some(repeat), deadline.repeat.as_ref()))
}

pub(super) fn response(item: &Item) -> Value {
    let due = item.effective();
    json!({"already_set":true,"id":item.id,"delivery":item.delivery,
        "due_unix_ms":due.unix_ms,"local":due.local})
}
