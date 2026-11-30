//! Explicitly requested output has a durable, single-occurrence reservation.
//! It is never inferred from a person id, legacy Set, or a played cue.
use super::{Error, Item, State, bad_time, err};
use crate::{
    protocol::ClosedClaim,
    time::{self, ClockSample, Deadline},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Reserved {
    pub claim: ClosedClaim,
    /// The first later cadence boundary, fixed at reservation, not retry time.
    pub next: Option<Deadline>,
}

pub(super) fn valid_item(item: &Item) -> bool {
    item.origin.as_ref().is_none_or(|origin| origin.valid())
        && item.closed.as_ref().is_none_or(|reserved| {
            item.origin.is_some()
                && item.pending.is_some()
                && reserved.claim.valid()
                && reserved.next.as_ref().is_none_or(|next| {
                    next.check().is_ok()
                        && next.unix_ms > item.deadline.unix_ms
                        && item.deadline.repeat.is_some()
                })
                && (reserved.next.is_some() == item.deadline.repeat.is_some())
        })
}

pub(super) fn receipt(
    state: &State,
    id: u64,
    delivery: u64,
    set_request: &str,
    claim: &ClosedClaim,
) -> Result<Value, Error> {
    let item = state
        .items
        .iter()
        .find(|item| item.id == id)
        .ok_or_else(|| err("invalid_snapshot", "Reserved occurrence is missing."))?;
    if item.delivery != delivery
        || item.request_id != set_request
        || item
            .closed
            .as_ref()
            .is_none_or(|reserved| &reserved.claim != claim)
        || !valid_item(item)
    {
        return Err(err(
            "invalid_snapshot",
            "Reserved occurrence identity differs.",
        ));
    }
    Ok(json!({"id":id,"delivery":delivery,"reserved":true,"claim":claim}))
}

pub(super) fn reserve(
    state: &mut State,
    id: u64,
    delivery: u64,
    set_request: &str,
    claim: &ClosedClaim,
    now: &ClockSample,
) -> Result<Value, Error> {
    if !claim.valid() {
        return Err(err("bad_request", "Invalid closed-output claim."));
    }
    let item = state
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| err("not_found", "No such reminder."))?;
    if item.delivery != delivery
        || item.request_id != set_request
        || item.pending.is_none()
        || item.origin.as_ref().is_none_or(|origin| !origin.valid())
    {
        return Err(err(
            "stale_delivery",
            "No eligible exact requested occurrence.",
        ));
    }
    if let Some(reserved) = &item.closed {
        if &reserved.claim != claim {
            return Err(err(
                "already_reserved",
                "This occurrence is already held for output.",
            ));
        }
    } else {
        item.closed = Some(Reserved {
            claim: claim.clone(),
            next: time::next_ahead(&item.deadline, now).map_err(bad_time)?,
        });
    }
    receipt(state, id, delivery, set_request, claim)
}

/// A reserved but unacknowledged occurrence is never offered again. At the
/// next true cadence boundary only its successor becomes independently due.
/// This records no speech and creates no listened reply or catch-up train.
pub(super) fn advance_held(item: &mut Item, now: &ClockSample) -> Result<bool, Error> {
    let Some(next) = item
        .closed
        .as_ref()
        .and_then(|reserved| reserved.next.as_ref())
    else {
        return Ok(false);
    };
    if time::remaining_ms(next, now)
        .map_err(bad_time)?
        .is_none_or(|left| left > 0)
    {
        return Ok(false);
    }
    item.delivery = item
        .delivery
        .checked_add(1)
        .ok_or_else(|| err("full", "Delivery identifiers are exhausted."))?;
    item.deadline = next.clone();
    item.pending = None;
    item.snooze = None;
    item.closed = None;
    Ok(true)
}
