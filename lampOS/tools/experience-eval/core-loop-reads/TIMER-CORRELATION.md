# Timer fixture correlation

13 December 2026, Core Loop, #10173. Design for the next recovery component;
not implemented or armed. The existing kit continues to hold an unresolved
creation receipt as incomplete. This note changes no experiment or runner pin.

## Current path

Scene D in `kit-9199/run.py` creates a relative timer as a fixture before
playing its room-talk lines. That setup calls Actions `set_timer`; the
measured scene then observes the reminder during talk. The fixture is not
created by a spoken request. Whether the scene must also cover the Actions
setup path is a measurement-scope decision for the PM before a new kit seal.

Source checked: kit `2247daa6d7` and product `be66b6f4e9`.

- `lamp/call.sh::create` persists its random operation key before Actions,
  and saves ID, delivery, due time and store identity after a verified reply.
  Its operation key is not sent to Actions or Schedule.
- `actions::schedule::guard` generates Schedule's request ID internally.
  The Actions envelope accepts only `op`, `name`, `args` and `caller`.
- Schedule already records the Set request ID on each active item.
  `Status.last_receipt` exposes the most recent mutation's request ID,
  operation and response. It is one receipt, not an operation history.
- Schedule admits a mutation only at the guard's store identity and exact
  revision, except for an exact replay of its most recent committed request.
  The kit does not resend a create during recovery.

Consequently a lost Actions response leaves the kit without a shared
identifier. A timer's label, due time, nearby ID or latest store receipt
alone does not establish that it belongs to this operation. The existing
lost-response control correctly retains pending evidence.

## Recommended fixture path

Use Schedule's existing guarded Set directly for this explicitly prepared
fixture. Preserve `When::After`, the sealed duration and label, and room
ownership. Keep the voice's ordinary tool calls on Actions. Implement the
fixture worker in Rust, using Schedule's typed request/client contracts;
keep the current manager ownership, generation closure and recovery-lock
ordering. This avoids adding a product protocol just for fixture setup.

Before its sole Set transmission, persist and sync a numeric intent:
schema, generation, random request ID, store ID and expected revision. The
manager-owned worker alone sends the request. A client timeout never starts
another worker or another Set. Preflight requires the readback metadata
used below on the exact installed Schedule build.

Recovery reads only, under the closed generation and shared recovery lock:

1. Read the same store. A matching Set `last_receipt` can supply the exact
   committed item identity; validate its response and read the item again.
2. Otherwise enumerate all active items in bounded pages (128 items at
   most, eight per page), comparing the stored request ID. Read identity
   and revision around the entire enumeration. Changed revision means an
   incomplete snapshot; retry only within the recovery budget.
3. One match supplies the candidate identity. Check ID, delivery, due time
   and request ID again before the existing guarded cancellation. More
   than one match, missing metadata, a changed delivery or a replaced store
   stays incomplete. Later user edits remain as found.
4. No match in a complete stable snapshot can establish absence only when
   the same store's revision is greater than the saved Set guard revision.
   The original request can then no longer commit at that guard. An exact
   replay receipt represents an already completed mutation, not a new Set.
   Revision equal to the saved guard, a partial page, or an outstanding
   creator with an unrecorded guard remains incomplete. No Set is sent to
   resolve this uncertainty.

The revision rule relies on a fixed store identity, monotonic revision and
one recorded request per operation. It is not permission to infer ownership
from all IDs above a starting maximum. Recovery must first establish that
the manager-owned creator has ended or is fenced by the closed generation;
its service and receipt checks remain part of the complete contract.

## If Actions setup coverage is required

Keep the existing path and add a separate, reviewed durable operation
record in Actions: caller correlation key, the exact backend guard saved
before transmission, and numeric completion/readback. Merely passing a
caller key through to Schedule helps find a committed item, but does not
give the kit the backend revision needed for the absence proof above.
Such a change needs its own ownership, bounded retention, query semantics,
version-compatibility tests and product release. It is larger than this
fixture-only path and remains a proposal here.

## Required controls and evidence

Test with the real Schedule engine/store and an isolated fake manager:
normal create; reply loss after commit; creator exit before send and after
send; unrelated later mutation replacing `last_receipt`; active-item paging;
duplicate key; user snooze; natural delivery/ack; missing fields; changed
store; snapshot revision change; equal-revision absence; and idempotent
cleanup. In each negative case check both the retained receipt and that
unrelated items are unchanged. Assert that recovery sends no Set.

After component review, seal the exact Rust artifact, kit and runner,
then perform the authorized device drill. Observe runner exit through
complete service/readiness, speaker and timer recovery. This design supplies
no device timing and does not establish the 15-minute recovery bound.
