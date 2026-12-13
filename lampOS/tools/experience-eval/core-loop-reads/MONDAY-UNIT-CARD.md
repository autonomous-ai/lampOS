# Monday unit test card

Core Loop, 12 December 2026. Planning card for #10349, #10359 and #10354,
requested by the PM for Monday 14 December. **Individual builds pinned; not yet bookable or a PASS.**
The Sunday combined run was deferred by the PM. Reviewer 1 agreed that the
existing binary-comparison put-back covers its temporary overrides, while a
product update and consent migration need their own restoration records.

## Artifact verification, 13 December

The [complete inventory](MONDAY-ARTIFACT-PINS.json) records each downloaded
archive, every executable digest and size, and the changed product unit files
from each source head. I checked the archive sizes and hashes against GitHub,
then hashed every executable and verified its ARM64 ELF header. No binary ran
locally. The two PR builds use their tested merge trees. The manual #10359
build uses the draft head directly. Its TREE matches that commit exactly.
These three builds do not form a combined arm.

### #10349 at `bab73c7f655a99d921a603b433c249893b5bd0ca`

- [Hosted run 49079794277](https://github.com/autonomous-ai/lampOS/actions/runs/49079794277) passed.
- Artifact `16662455816` contains 64 executables.
- Archive SHA-256 `5d36951faa144640303ad977aa77aa68e6600202e58e5b7d335a65828b98551b` (231827820 bytes).
- `SHA256SUMS` SHA-256 `3566646ca1e7c5fe04f2bc542c2d17df13c44793fef925d7cc26e8d22831a7c9`.
- Built tree `131f0689b275636a9a4cdca800374bdec6a72e6f`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-voice` | `621a7bf58c2d992efc185a0dbb0b4cd3b051675ce475f231e367d626e90a4f01` | 47186368 |
| `lamp-bridge` | `c6afebb5c8f965f1beacf111c8a54a5a444147401f201c84c6a2b1ec60d7aeab` | 6991104 |
| `lamp-update` | `2aab4c45d3a42ec96a6efb2528b7469ac1f7548cbc5fe04897293f3cc22bb102` | 9198768 |

### #10354 at `910d070b9650430bbacc7e1eb0ea51889ab9dfff`

- [Hosted run 48948457993](https://github.com/autonomous-ai/lampOS/actions/runs/48948457993) has status success.
- Artifact `16606480908` contains 64 executables.
- Archive SHA-256 `8e1a8e87e0f8de0f557d2168e521b9eb7785a9f88178650a9916c59291331b87` (231445011 bytes).
- `SHA256SUMS` SHA-256 `2a5ebffae441aefb582b9ba3cfff15039592191a666eb05fdfde7439c6b8ef87`.
- Built tree `1a188aafcc28de1d42af677e86845476c8af1e16`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-skills` | `1a1513938d149c1e91d29bf62d762e8ffeed0f8ffed2229cc8592a849ec42c33` | 13216192 |
| `lamp-apps-manage` | `fab999310687c0dc0d743193035a6403fe6a17e9332d6b967f5672f39e347b8e` | 1761136 |
| `lamp-cloud` | `cc254c3a86592ea89ec3efdddf58347861caa3b3ead9a86be65566da364eaa4f` | 16642240 |
| `lamp-bridge` | `062aa00b810e9345bbb48bdc9f2611c25c1f02a4297311f37f38a2a63e5b34fb` | 6954168 |
| `lamp-voice` | `196f61c9815553f36b833e4de9c06066f17198a411bd362611547ae001a3a59d` | 47032464 |
| `lamp-update` | `b7f2d5bedb75bd06dd9243624b6333d2ad6d9a83c35e08bb8d834199be79fa3f` | 9175040 |

### Historical #10359 build at `dd9addbec0aaf630c2eb2216b57ce4627cc78f21`

- [Hosted run 49079703399](https://github.com/autonomous-ai/lampOS/actions/runs/49079703399) passed.
- Artifact `16662112265` contains 64 executables.
- Archive SHA-256 `689c3c733ff394a4d3b4ab3f6ca1b176677b8e55ab1efbd4a6e8adf3c063c709` (231064347 bytes).
- `SHA256SUMS` SHA-256 `27466a38eebc88710fd7444f40e61f9a5cc7f00faefed318129fb6f471874bae`.
- Built tree `fcd4a84c3930b2355f77ccf943b1b098b9be425b`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-update` | `cc137855892c54330464a655400d547647af7e089c9e1c1f3f7d7a3c9f39a557` | 9177832 |
| `lamp-voice` | `5ffec6a17d45939009f4399526e6f0e2077f66ecf4fdb90b72d33977916ae3dd` | 46722208 |
| `lamp-skills` | `31388d53d94cdac679f182fcd099e11a6c1d729d075c88cf37bd3c0228af96da` | 13199784 |
| `lamp-setup` | `6c6267758428d93a6bf8fbe78f000d9472124ad3f80cc31d8511f2d43e2cabaf` | 8651552 |
| `lamp-services` | `49e900c92e69d49eaf9f394bf398432cb15bcbfed1675410d957058fd7a171ef` | 10643096 |

### Gates still open

- #10359 was rebased to `dca16cc48fcfe8da147c3976a7b8cc429e703b92`.
  The archived direct build above passed only on the earlier tree. Never
  stage it for the rebased head. Require a fresh review and green checks.
- [Pipeline's combined build](https://github.com/autonomous-ai/lampOS/issues/10173#issuecomment-7668337997)
  is expected by Monday 08:30 GMT+7. Pin the Monday base, all three heads,
  combined commit and tree, run, ZIP digest, executables and source units
  after download. Stage only the reviewed subset through temporary kit
  overrides. No updater apply, feed change or permanent unit installation.
- The helper records the actual starting release (expected 20165 or 19938),
  sequence, installed and running hashes, settings and service state after
  the night card and release selection. Stop on any mismatch with the
  approved receipt. Recheck immediately before staging.
- The helper's separate 20-minute runner-death drill has a Monday
  07:30–08:00 window. Require its measured result. The empty override
  cannot prove restoration of replaced binaries or consent changes.
  Require a reviewed restoration procedure and recovery evidence covering
  the actual changes below before using them.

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
- The applied-update row stays **NOT RUN**. It needs a separate scoped
  signed update and matching rollback. Neither the hosted checksums nor
  the starting release provides a signed candidate.
- Pin the put-back script and its hash. Restore only the recorded runtime
  overrides, staged binaries, affected services and test-specific consent
  changes. Verify the updater stayed unchanged. Preserve unrelated user
  changes. A whole database copy is not a per-test rollback. Skip any
  migration without isolated fixtures and verified restoration.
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
| 50–70 | #10359 PATH | Check the staged voice and skills executable paths and effective PATH against their pinned units without logging other environment values. Applied update and updater rollback stay NOT RUN | Observe readiness and repeat an ordinary request (about 2 min) |
| 70–85 | #10354 consent | Stage the pinned compatible helper/readers/units; check owner/mode readback and only a separately scoped fixture migration, then grant/use/revoke the test skill's camera permission | App grant and revoke, and the test object (about 3 min) |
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
