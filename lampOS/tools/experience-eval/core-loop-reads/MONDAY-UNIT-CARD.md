# Monday unit test card

Core Loop, 12 December 2026. Planning card for #10349, #10359 and #10354,
requested by the PM for Monday 14 December. **Artifact pins partly verified; not yet bookable or a PASS.**
The Sunday combined run was deferred by the PM. Reviewer 1 agreed that the
existing binary-comparison put-back covers its temporary overrides, while a
product update and consent migration need their own restoration records.

## Artifact verification, 13 December

The stand-in downloaded both available hosted archives and independently checked
the zip digests, all 64 executable checksums in each archive and ARM64 ELF headers.
The full machine-readable inventory is [MONDAY-ARTIFACT-PINS.json](MONDAY-ARTIFACT-PINS.json).
The inventory also pins the changed source unit files fetched at each draft
head; these are source bytes, not a claim about installed units or generated
overrides. No executable was run. The PR workflows build their test merge with lamp-voice;
the artifact name and run metadata identify the draft head, while `TREE` records
the actual built merge tree. These are separate builds, not a combined unit arm.

| Draft | Exact head | Hosted run / artifact | Result |
|---|---|---|---|
| #10349 | `0c7c7c471a2ff15cf45b8776a79a74213c004d5f` | [48986697166](https://github.com/autonomous-ai/lampOS/actions/runs/48986697166) / `16622228613` | Archive verified; workflow failure |
| #10354 | `910d070b9650430bbacc7e1eb0ea51889ab9dfff` | [48948457993](https://github.com/autonomous-ai/lampOS/actions/runs/48948457993) / `16606480908` | Archive verified; workflow success |
| #10359 | `dd9addbec0aaf630c2eb2216b57ce4627cc78f21` | No workflow run for this head | STOP for this draft: no executable, artifact or manifest pin substituted |

### #10349 downloaded pins

- Archive SHA-256: `472d0d4b62cebd9ed1e3a8fe8bd39ea31751fbb66323c9c69cbe92bee7fa06bd` (231546807 bytes).
- `SHA256SUMS` file SHA-256: `5dab15f1c49ca8963c05b950d91e3e13ac3a62d43cf225f0529d091a6f0fdf67`.
- Built merge tree: `e852bf6780cdbc0a1273ebc2367ae7e91c85c454`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-voice` | `a7a21210cdaabc477bfa0f9cf879c7e564c89a92cee9a2c7c7052e40329fde55` | 46970240 |
| `lamp-bridge` | `67339e9c6ce06ff5e1c60727c9b38b06b17eb58198cc5818218bfcb26b821674` | 6982840 |
| `lamp-update` | `3bdb437f04761bd51aa6144d619209acc3b2e652547de1c6b7f36e0a1e8070a4` | 9203288 |

### #10354 downloaded pins

- Archive SHA-256: `8e1a8e87e0f8de0f557d2168e521b9eb7785a9f88178650a9916c59291331b87` (231445011 bytes).
- `SHA256SUMS` file SHA-256: `2a5ebffae441aefb582b9ba3cfff15039592191a666eb05fdfde7439c6b8ef87`.
- Built merge tree: `1a188aafcc28de1d42af677e86845476c8af1e16`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-apps-manage` | `fab999310687c0dc0d743193035a6403fe6a17e9332d6b967f5672f39e347b8e` | 1761136 |
| `lamp-skills` | `1a1513938d149c1e91d29bf62d762e8ffeed0f8ffed2229cc8592a849ec42c33` | 13216192 |
| `lamp-cloud` | `cc254c3a86592ea89ec3efdddf58347861caa3b3ead9a86be65566da364eaa4f` | 16642240 |
| `lamp-bridge` | `062aa00b810e9345bbb48bdc9f2611c25c1f02a4297311f37f38a2a63e5b34fb` | 6954168 |
| `lamp-voice` | `196f61c9815553f36b833e4de9c06066f17198a411bd362611547ae001a3a59d` | 47032464 |
| `lamp-update` | `b7f2d5bedb75bd06dd9243624b6333d2ad6d9a83c35e08bb8d834199be79fa3f` | 9175040 |

### Gates still open

- **#10349:** the release and build jobs succeeded, but the hosted ARM64 test
  job failed `owner_voice::tests::nothing_but_the_reset_names_the_print`.
  Downloaded binaries do not make that run green.
- **#10354:** hosted ARM64 succeeded; its standalone artifact is pinned above.
- **#10359:** no hosted run exists at the requested head. Per the PM brief,
  stop this draft at that finding; no build is dispatched or substituted here.
- **Signed update manifest:** absent for both PR artifacts. Their only metadata
  files are `SHA256SUMS` and `TREE`; neither is an updater manifest. Their
  publication jobs were skipped. The workflow publishes signed updates only
  for a qualifying push to `lamp-voice`, not a pull request. No signing key is
  read and no unsigned manifest is invented for the applied-update row.
- **Rollback pins:** not available from these draft artifacts. The original
  installed release, signed rollback manifest and scoped consent/override
  restoration must be pinned and checked by the helper against the actual
  starting state. The stand-in has no lamp access in this task. The older
  `back_core10141.zsh` only restores that A/B arm and does not establish the
  updater/consent rollback required here.
- **Combined arm and recovery:** the exact combined source/unit plan and the
  measured recovery receipt remain required below. Individual artifact pins
  do not satisfy those gates.

No Monday device start is requested by this update. The 100-minute plan and
20-minute recovery reserve remain tentative until these gates are filled.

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
