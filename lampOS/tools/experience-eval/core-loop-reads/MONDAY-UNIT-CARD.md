# Monday unit test card

Core Loop, 12 December 2026. Planning card for #10349, #10359 and #10354,
requested by the PM for Monday 14 December. **Not a runnable kit or a PASS.**
The Sunday combined run was deferred by the PM. Reviewer 1 agreed that the
existing binary-comparison put-back covers its temporary overrides, while a
product update and consent migration need their own restoration records.

## Booking and person

Reserve **100 minutes with a person in the room**, plus **20 minutes of
recovery reserve** before the next lamp user. The person needs about
**15–20 minutes of active participation**, spread across the session:
confirm the starting privacy controls, speak the prepared test requests,
show one neutral test object, approve/revoke the test skill's camera use in
the app, and confirm the final controls and ordinary response. They remain
nearby during service changes and the restore drill. A fresh setup, Wi-Fi
change, reset or forget-everything is outside this card; presence in the
room does not add those operations to it. No reboot or journald restart.

The person may leave mute/privacy closed. In that case spoken/camera rows
are recorded as not run; software does not open them. The runner records
codes, counts and timing only. No room speech, images or personal content
is included in repository results.

## Start conditions

Before booking this as runnable, the card must name:

- The exact combined source head, successful ARM64 artifact, binary hashes,
  unit/drop-in hashes and complete changed-path/restart list. Each draft
  has its head read after the latest edits. The #10349 shared-folder
  pre-start change is included.
- A pinned update manifest and existing verification key, with the entire
  planned update showing that the excluded files and services are unchanged.
  A no-op/current-build round or `--apply off` is reported only as that;
  neither substitutes for the applied-update row. If the manifest cannot
  meet the scope, stage 2 stays not run until a separate scoped card exists.
- The exact put-back script and its hash, covering persistent update state
  through the updater's own rollback, all card-owned runtime overrides,
  staged binaries and test-specific consent changes. Preserve the starting
  updater state and unrelated user changes. A copy of a whole memory or
  schedule database is not a per-test rollback.
- The prepared harmless test skill, its stable identifier/package hash,
  the memory test's removable identifier, and the reminder identifier.
  Cleanup uses only those identifiers. Existing consent records are not
  treated as test data. A migration test uses a separately recorded fixture
  or a full explicitly scoped state transition; it does not guess ownership.
- A detached runner, shared lamp lock, a lamp-side watchdog following that
  runner, and a measured end-to-end recovery interval of at most 900 s from
  runner exit to verified original executable/settings and readiness.
  Polling and service startup are included. The old 900 s stale threshold
  alone does not supply that measurement.

## Order and time budget

| Minutes | Row | Agent observation | Person's part |
|---|---|---|---|
| 0–10 | Found state | Lock, installed/executing hashes, unit states, privacy/mute codes, updater state, pending schedule conflicts, available space; stage hashes | Confirm controls and an ordinary response (about 2 min) |
| 10–30 | Put-back drill | Install the exact watchdog and restoration; end the detached runner; measure through original-state readback and actual input readiness; compare first and repeated recovery | Stay nearby; one ordinary response after recovery (about 2 min) |
| 30–50 | #10349 voice unit | Stage the named runtime unit directives; check both privileged `ExecStartPre` steps succeeded in `systemctl status lamp-voice`, writable folders, service startup/readiness and first/repeated action timings; perform calls, a camera look, harmless made skill, identified memory write and reminder | Prepared requests and neutral object (about 6 min) |
| 50–70 | #10359 PATH | Apply the already-reviewed scoped update; record executable paths, unit environment, one real update result and original-state rollback result | Observe readiness and repeat an ordinary request (about 2 min) |
| 70–85 | #10354 consent | Stage the pinned compatible helper/readers/units; check migration and owner/mode readback, then grant/use/revoke the test skill's camera permission | App grant and revoke, and the test object (about 3 min) |
| 85–100 | Final restore | Remove only test-created skill/memory/reminder records, restore the card-owned changes, check found hashes/settings, zero test overrides, inactive watchdog, found updater state; release lock after verification | Confirm controls and ordinary response (about 2 min) |
| 100–120 | Reserve | Restore/investigate only; no new row | Stay until verified handback or explicit handoff |

A failed stage goes directly to restoration; later stages are not attempted.
An elapsed budget is a failed/not-run row, not permission to overrun the next
slot. Monday's #10141 paired comparison is a separate booking after this
card's complete put-back, with its own drill and fixed arm/scene definition.

## Evidence and acceptance

For each stage report the head, binary/unit hashes, row codes, counts,
first-use/repeated latency and full recovery timing. Time speech from the
scripted input's end to first audible response; time readiness from service
restart request to the actual ready signal and accepted input. Compare with
the found build using the same requests. Provisional regression target:
no additional failed request, no more than 100 ms added median or 250 ms
added p90 response latency in these samples. Small samples are descriptive;
this card does not replace the core-loop goal's paired evaluation.

The recovery requirement is **verified original state and readiness within
900 seconds after runner exit**, not merely a timer firing or a successful
`systemctl restart`. Record a slower/failed recovery as FAIL and keep the
run unavailable. Repeat with a slow but bounded dependency in an isolated
local drill; only the authorized lamp drill supplies device evidence.

The first-boot/reset behavior, setup/Wi-Fi helpers and ownership transfer are
not covered here. State them as not tested. A full release verdict needs
separate explicitly scoped rows for those paths. Reviewers 1 and 3 read the
final pinned executable card before the device run.
