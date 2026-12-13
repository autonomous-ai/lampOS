# Monday unit test card

Core Loop, 12 December 2026. Planning card for #10349, #10359 and #10354,
requested by the PM for Monday 14 December. **Individual builds pinned; not yet bookable or a PASS.**
The Sunday combined run was deferred by the PM. Reviewer 1 agreed that the
existing binary-comparison put-back covers its temporary overrides, while a
product update and consent migration need their own restoration records.

## Monday 09:00 decision, GMT+7

Core Loop posts the decision on #10173. The PM asks for a person only
after READY. Until then the helper's 07:30 drill is the only booked work
on this card. Stop the drill by 07:50 with ten minutes for handback.
Attach its measured result and the 08:30 build receipt separately.
Keep each missing item visible even if another check already failed.

| Row | Evidence needed before READY | Current decision |
|---|---|---|
| All three | Combined verification below, approved baseline, reviewed stage and undo hashes, successful timed interruption recovery for the exact changes, both reviewers and helper sign-off | Waiting for Monday build and device evidence |
| #10349 | Effective voice and bridge unit diff including mounts, pre-starts and directory undo. Test-only skill, memory and reminder IDs with scoped cleanup | Unavailable. Binary and environment overrides cannot install these directives |
| #10359 | Isolated skills-manage@ request queue and controlled instance plus voice. No pending real request can be consumed | Unavailable. No isolated instance or reviewed undo yet |
| #10354 | Private old and new trees, explicit pre-start target and isolation of all readers and writers, including skills-manage@ | Unavailable. Only the ordinary-user host fixture has run |

Report each unavailable row with the missing evidence and next owner.
The applied updater remains outside READY. A successful archive check or
empty-override recovery alone leaves the three device rows unavailable.

## Artifact verification, 13 December

The [complete inventory](MONDAY-ARTIFACT-PINS.json) records each downloaded
archive, every executable digest and size, and the changed product unit files
from each source head. I checked the archive sizes and hashes against GitHub,
then hashed every executable and verified its ARM64 ELF header. No binary ran
locally. All three PR workflows built their test merge trees.
For #10359 the merge tree matches the rebased draft tree exactly.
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

### #10359 at `dca16cc48fcfe8da147c3976a7b8cc429e703b92`

- [Hosted run 49084277813](https://github.com/autonomous-ai/lampOS/actions/runs/49084277813) passed after artifact verification. [Reviewer 1 cleared the rebase](https://github.com/autonomous-ai/lampOS/pull/10359#issuecomment-7668771251).
- Artifact `16663519699` contains 64 executables.
- Archive SHA-256 `bed4fcae308202dbde1a243e84fc0b66f4859a802a637f7237f5a69509ca0f12` (231776941 bytes).
- `SHA256SUMS` SHA-256 `63aa9142b0af66b9cc60784c810d0aaa451475a6e5896756bfc885a46e8494b1`.
- Built tree `0fe0e5da7e4ca730ae3484c19c7087c4bc106975`.

| Executable | SHA-256 | Bytes |
|---|---|---:|
| `lamp-update` | `6462814e92ceff9faef6d56fda2b482847b6d333ccbf71bba162f1ad7ec0d161` | 9203432 |
| `lamp-voice` | `f6470a119e8891f8d6c9788bd783f84d020921cd1f0b8e8bf0100d703cb7bf5d` | 47170280 |
| `lamp-skills` | `a5e81cd9b393819b01586b65a61c97bc0cad6ab84cb7a3a4a0317167937c20f5` | 13192432 |
| `lamp-setup` | `f91df1d28a13464da31cb3b528b2009ec0b68cc24d30452b4b881a44e84b5894` | 8647000 |
| `lamp-services` | `1f531a0d643c78e925d22cf1fb191e5d25d3c0c96ade013f8b7ec686b93de77e` | 10643384 |

### Gates still open

- [Pipeline's combined build](https://github.com/autonomous-ai/lampOS/issues/10173#issuecomment-7668337997)
  is expected by Monday 08:30 GMT+7. Pin the Monday base, all three heads,
  combined commit and tree, run, ZIP digest, executables and source units
  after download. Stage only the reviewed subset through temporary kit
  overrides. No updater apply, feed change or permanent unit installation.
- The helper records the actual starting release,
  sequence, installed and running hashes, settings and service state after
  the night card and release selection. Stop on any mismatch with the
  approved receipt. Recheck immediately before staging.
- The helper's separate 20-minute [runner-death drill](https://github.com/autonomous-ai/lampOS/blob/052f2faa23945ccda5b28241c41b777521572828/lampOS/tools/experience-eval/kit-9199/RUNNER-DEATH-DRILL.md)
  [passed file review](https://github.com/autonomous-ai/lampOS/issues/10173#issuecomment-7668965150) and has a Monday
  07:30–08:00 window. Require its measured result. The empty override
  cannot prove restoration of replaced binaries or consent changes.
  Require a reviewed restoration procedure and recovery evidence covering
  the actual changes below before using them.

No Monday device start is requested by this update. The 100-minute plan and
20-minute recovery reserve remain tentative until these gates are filled.

## Combined build check on the host

From the repository root, fetch Pipeline's announced base and combined
commit. Check the successful ARM64 run's head, run ID, artifact ID, size
and GitHub ZIP digest against Pipeline's receipt. Download that exact ZIP
privately. Use full commit IDs and the 64 hexadecimal digest characters.

```sh
python3 -B lampOS/tools/experience-eval/core-loop-reads/verify_monday_build.py \
  "$BASE" "$COMBINED" "$ZIP_SHA256" "$ZIP_PATH"
```

The check replays the three pinned diffs in a temporary Git index and
requires the entire resulting tree to match the combined commit and ZIP
TREE. It verifies each executable's checksum and ARM64 header without
extracting or running it. Compare the printed binary and unit hashes with
Pipeline's receipt, then record the run and artifact IDs alongside them.
The expected file lists come from the individual inventories. Stop on a
conflict, a changed list or a hash mismatch and review the difference.
The output is build evidence only. It always leaves booking disabled.

## Standalone consent fixture on the build host

Run this control as the ordinary build user with a trusted native build
of #10354. Use the digest from that build's receipt. The script SHA-256
is `165db75f2e9ce42dbfafab7d8866f9c3c133515f6912e752d993cfa89ad2a1ff`.

```sh
python3 -B lampOS/tools/experience-eval/core-loop-reads/check_consent_fixture.py \
  "$NATIVE_SKILLS" "$NATIVE_SKILLS_SHA256"
```

The script takes no state directory argument. It creates a private temporary
parent, seeds camera and seen_more with distinct synthetic names and runs
`consent-move` twice with an explicit fixture state path and umask 022.
The second invocation sees an added name in each old file. Require the
first copied decisions to stay unchanged, including inode and modification
time. Check the caller owns the 0755 directory and both 0644 regular files.
Each invocation has a ten-second timeout. Timings cover process launch
through exit, excluding verification. Require `fixture_removed=true`.

This control does not start services, install a skill or exercise the app.
It cannot qualify root ownership, the privileged service pre-start, live
reader isolation or recovery after interruption. Those checks remain open.

## Restoration requirements by row

The reviewed kit writes ExecStart and Environment overrides. Those alone
cannot exercise the following unit changes. Keep each row **NOT RUN** until
the exact additional directives, restoration steps and test data for it
are pinned and reviewed. Do not start partial staging to discover gaps.

| Row | Before changing services | Required readback after restoration |
|---|---|---|
| Voice and bridge | Record the original unit fragments, executable identities, active states and directory metadata. Cover the bridge exclusions, voice mount restrictions and all three privileged pre-starts. Refuse existing directory metadata that the pre-starts would change without a scoped undo. | Remove only the test overrides, reload units, restore the original processes and check mount restrictions, directory ownership/modes, executable hashes, controls and input readiness against the receipt. Retain any newly populated directory for investigation. |
| Root PATH | Check root voice and a controlled skills-manage@ instance. The ordinary skills service runs as lampos. Record only PATH equality and executable identity, never the whole environment. | Require the test instance gone and the original unit configuration and PATH restored. No updater invocation or persistent unit writes. |
| Consent | Use a private fixture parent for both the old state and its sibling lampos-skills-consent. The privileged consent-move step must explicitly address the fixture. Verify isolation for the helper, skills and cloud readers before a grant. A failure of the optional pre-start can leave the service active, so check the copy independently. | Revoke the test grant, confirm both readers agree, detach fixture bindings and restore service identities. Compare the original consent files and metadata with the private receipt. Never replace live records with fixture data. |

After interruption, any missing proof keeps the lock held. The helper's
empty-override measurement does not cover these extra operations.

## Person's script and observations

The helper reads each cue only after its stage passes. Use the same cues
on the found build and the candidate. Start with two ordinary calls
("Hey Lamp, what time is it?"). Score each for accepted input, correct
local minute and first word. Repeat after recovery and at final handback.

1. **Voice and bridge.** With the person's permission, show a plain
   single-colour card and ask "What colour is this card?" Check against
   the physical card. Request a temporary skill that says "blue", then
   invoke it twice. Ask to remember a synthetic test colour and recall
   it. Set a test reminder for one minute and check it fires once.
   Require one attributable record per write and no unrelated change.
   Stop before any write lacking a scoped undo. Verify cleanup before
   repeating on the other build.
2. **PATH.** While the person repeats the two ordinary calls, verify
   both root processes have exactly `/usr/sbin:/usr/bin:/sbin:/bin`.
   Check the instance handled only the fixture request. A missing
   process sample leaves that check unverified.
3. **Consent.** Confirm the fixture skill cannot use the camera before
   grant. Grant in the app, show the card, verify one permitted use,
   revoke, then require denial on retry. Stop on any unexpected access.
   The cloud unit can stop `os-server.service` before starting. Require
   its found inactive state and exclusion of competing starts, or skip
   this row. Verify it is still inactive at handback.

Use fresh fixture identifiers per arm. Report only row number, outcome
code, counts and milliseconds alongside build and recovery evidence.
If a person withdraws, end the tests and restore immediately.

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
| 30–50 | #10349 voice unit | Check all three privileged pre-starts, mount restrictions, writable folders and readiness. Time first and repeated calls, a camera look, harmless made skill, identified memory write and reminder | Prepared requests and neutral object (about 6 min) |
| 50–70 | #10359 PATH | Check root voice and skills-manage@ against their pinned units. Applied update and updater rollback stay NOT RUN | Observe readiness and repeat an ordinary request (about 2 min) |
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
