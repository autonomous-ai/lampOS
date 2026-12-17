# New names on the lamp

18 December 2026 · [Tiếng Việt](vi/renamed-build_vi.md)

**If you use the lamp, nothing changes.** The lamp works as before and keeps its network name. You don’t need to rename anything.

## If you build for the lamp

Use the new names in new work. `pai` names the software, `robot` names the machine and `lamp` still names the product.

**For one release, every previously published name for a setting, topic, message type, script helper socket setting or agent tool keeps working.** Use this release to update your integrations. If your scripts start services or read files directly, update those commands and paths when you upgrade.

| Example | Previous name | New name |
| --- | --- | --- |
| Voice program | `lamp-voice` | `pai-voice` |
| Voice service | `lamp-voice.service` | `pai-voice.service` |
| Programs | `/opt/lampOS` | `/opt/pai` |
| Configuration | `/etc/lampOS` | `/etc/pai` |
| Stored data | `/var/lib/lampOS` | `/var/lib/pai` |
| Bus setting | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Health topic | `lamp/health` | `robot/health` |
| Health message type | `lamp_msgs/Health` | `pai_msgs/Health` |
| Script helper control socket setting | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Agent tool for the light | `lamp_light` | `robot_light` |

For renamed environment settings, the `PAI_` value wins even when it’s empty. The program reads the `LAMP_` value only if the new name is absent.

In a skill script, call `await Lamp.local()` without a path. The lamp supplies both variable names for the same socket at `/run/pai-control/control.sock`. An explicit `path` overrides both settings. For one release, the old path `/run/lampos-control/control.sock` also points to that same socket inside a private skill run.

If you connect directly to the WebSocket bridge, send `X-PAI-Names: robot` to see the new names. Without that header you see the old names. Each topic appears once per connection.

The updater keeps its names and paths, including `lamp-update` and `/opt/lampOS/update`. Python scripts still use `import lampos`.

During the offline copy, Codex, Claude and OpenClaw keep their relative npm links. The updater checks each chain against its own engine folder and verifies the copied link text, owner and any SELinux label. A different label or any other link attribute stops the switch. Absolute links, loops and paths that leave that folder stop the switch. Other private stores still reject symbolic links.

### Compare a guest before retrying a migration

Use a powered-down synthetic `lamp-f3a7` clone after updater confirmation on
21233 or 21434. On the Linux bench, mount the entire guest root filesystem
read-only without nested mounts. Run from the repository root with Python
3.10+ and SQLite 3.42+ with FTS5. Use private paths outside the guest for the
receipt and a fresh report per cut. Capture before the first attempt. Compare
after recovery and shutdown, before the second attempt on that same clone.

```sh
python3 os/tools/guest_inventory.py capture "$MOUNT" "$RECEIPT"
python3 os/tools/guest_inventory.py compare "$MOUNT" "$RECEIPT" --report "$REPORT"
```

Exit 0 means capture succeeded or all entries matched. Exit 1 means differences,
including extra directories, new receipts or log files. Exit 2 means invalid
or unavailable evidence. Stop on either nonzero exit. Compare file bytes,
link targets, hard-link groups, node types, device numbers, permissions,
owners, groups and extended attributes. Timestamps, inode numbers and block
allocation are outside this comparison. SQLite runs on a disposable copy of
the memory store with its journal or WAL. The tool checks integrity, foreign
keys and FTS5 and compares schema and typed rows for every table, including
search index tables. An index-only difference still needs review. Only share
the aggregate JSON. Private reports contain paths and digests. A matching
inventory alone does not prove the fault occurred or that the retry completed.

### Journal cuts on the bench

After both S1 passes, use only disposable, isolated ARM64 VMs with the signed
bench media above. Never run these faults on a lamp. In `os/tools` run
`python3 guest_cuts.py plan` for 350 cases. Run the 38 power cuts on 21233
first, one per journal boundary. Require executable Hermes and OpenClaw
wrappers, both real store directories and the OpenClaw gateway unit.
Stock 21233 can omit the Hermes gateway. If present, it must also be a
regular file. The boundary event must include `both_agents=true`. This
proves fixture presence only. Gateway readiness is checked separately.
Use this runner only for releases that write Parking and Stopping.
Keep the earlier observer at `98680b0af6` for earlier builds such as 21702.
Parking precedes boot-rule changes. Stopping precedes the writer fence
and store moves. Graph follows the graph seal and precedes the account
seal. From Moving onward, retry requires this release's retired journal
even if the job still reports Stopping. A missing or older retired journal
is allowed only for a scheduled cut on the same baseline. Forward Programs,
Parking and Stopping must match the recorded phase. The early undo outcome
requires Stopping.
Each baseline has 14 forward
and 24 undo publications crossed with five faults. Across both baselines
`python3 guest_cuts.py unsupported` lists 48 excluded cells with no remaining
operation after kept or outcome. Only power cuts apply there. Distinguish
populated and retired Reversed writes. Switch first records scratch ownership. Committed precedes
Switch without ownership, new state and kept. On undo distinguish
republication from reacquisition before skill restoration and Restoring.
A missing write earns no credit. Rust fault tests exercise rename, parent
sync and Hermes link cuts separately from these guest journal rows.

For the 62-pair catalog only, the image journal stays in place. For each
baseline run both `full` and `inodes` at all 32 nonterminal boundaries and
the incomplete-undo row. The guest must observe ENOSPC with the other
resource still available before resuming the updater. Record both counts.
Sample the ordinary target state and check held receipt publication while
pressure is active. Signal the host only after removing the temporary
allocation and syncing the records directory. A cleanup or sync failure
must not produce a completed injection event.
Require recovery, offline comparison and retry on the audited disk for
each of these 132 cases.
The final target sample must explicitly report pending=false. Keep the four held recovery cases separate.
Use a disposable root with at most 16 GiB free for block exhaustion or
at most 65,536 free inodes and at least 128 MiB free for inode exhaustion.

After all pressure runs, check the saved case directories for one baseline
with `python3 guest_pressure_review.py BASELINE PIN SEQUENCE BATCH...`.
Supply each batch parent once. The read-only check requires 69 distinct
disks and nonces per baseline across launches. It checks 66 recovery,
audit and retry sequences, both exhaustion holds across a new boot and
the low-space hold. Missing rows, duplicate cases, changed snapshots,
inventory drift and an unfinished retry fail the check. Use the original
signed envelope hash and sequence. No guest starts during review.

The observer inventories both names of every fixed pair and scans both
DynamicUser prefixes. Every present pair must occur exactly once with the
pinned identity. Both paths of each planned absence must be vacant. A deleted app must have no public
alias on either side, including dangling links.
Only a scrubbed Reversed record can omit the inventory. If Restoring
declares missing parent directories, the next write must pin every parent
before Withdrawing. A separate parent write is unexpected otherwise.

For both `incomplete-old-state-full` and `incomplete-old-state-inodes`,
stop after switch-owned and start undo. At old-state, reserve both terminal
receipt names with empty directories before exhausting blocks or inodes.
This prevents a successful reserve replay from turning the row into an
ordinary abort. Require a retired data journal, the specific publication
failure in the open job, no isolation or automatic retry, and only the
legacy target active while pressure is still applied. Remove and sync
the temporary blockers before reporting `outcome_blocked` to the host.
The next boot must close the job on the same disk. Every injected, recover and retry event
records `product` with `legacy` and `candidate` states and a `pending` flag.
Require only lampos.target active after failure and recovery, only pai.target
before undoing kept and after retry. Both active or both dark fail. Sample
before reboot so a restart cannot conceal failure. Raw byte drift in the main
memory SQLite file alone is diagnostic when all tables, integrity checks
and metadata match.

The observer
watches directory renames, stops its child, syncs the journal directory and
checks the exact release and next record. Graph and account seals distinguish
the three Verified writes. A missed or coalesced event leaves a gap.

Run `python3 guest_matrix.py run CASE PIN OUT DRIVER` on the host. Use
`all` for CASE to stop at the first held row. DRIVER is the bench's local
launcher adapter, outside Git. It receives `STAGE CASE PIN NONCE SEED`.
Set adapter deadlines to cover the updater’s full 3,600-second quiet wait
between Programs and Parking. The coordinator allows 7,800 seconds for
forward and cleanup cuts or retry, 9,600 for cuts that also run undo, and
4,200 for recovery or audit. A timeout never counts as a cut.
For manual ISO preparation, use
`python3 guest_matrix.py seed STAGE CASE PIN NONCE SEED` with a fresh
32-character lowercase hex nonce per clone. Mount SEED read-only at
`/media/seed` and invoke its `check.sh` as root on each boot.

1. `cut` starts a fresh confirmed clone and the production admission and
   switch. On a power row, cut VM power at the matching `boundary` serial
   event. Otherwise the guest uses a temporary allocation on the root disk
   (16 GiB cap, confirm ENOSPC), a read-only invalid memory file overlay,
   or a runtime memory service pre-start failure. No fixture edits a receipt.
   An injection without an observed job failure cannot pass.
   For ordinary explicit undo under block or inode pressure, `outcome_order`
   records reserve deletion and publication of a reversed or held receipt.
   `["release", "held"]` distinguishes a published hold from reserve
   deletion alone. A hold cannot satisfy an ordinary reversal row. A release before
   publication indicates recovery used the reserve. The opposite order means
   normal cleanup. The trace never grants credit. A held or malformed trace
   rules out ordinary reversal even if the next boot reports success. Keep
   both observations and stop before audit or retry. A zero exit remains
   uncovered. A held receipt also blocks explicit return and retry.
2. `recover` boots the same disk. Wait for automatic rollback. Only a
   completed kept switch uses explicit offline reversal. Power down.
   On timeout, report only fixed labels from the last 32 journal entries
   for the recovery unit on this boot. They can span multiple attempts.
   For a failed start, labels describe the component group, blocking or
   queued start, and timeout or exit. Detail labels reflect words in the
   error only. They cannot establish service state or identify one attempt.
   Missing logs and diagnostic errors leave the row failed. Never export
   messages, service names or private records.
3. `audit` boots a separate Linux observer. Mount the original and recovered
   disks read-only at `/mnt/before` and `/mnt/after` with journal replay
   disabled. Preserve the recovered disk snapshot before retrying.
4. `retry` boots the audited working disk with the same signed release.
   The installed updater must admit and complete the switch again. A
   successful retry never clears an inventory difference.

When both target names report active, the observer records both answers
and queries each canonical ID separately. Only a candidate result can pass
with both names active. Both IDs must be `pai.target` and the installed
`lampos.target` symlink must point directly to `pai.target`.

Each baseline adds `cleanup-kept-power` immediately after its 38 power
boundaries. Stop with `migration-kept.json` published and the
`.migration-reserve` directory still present. Create a Schedule reminder
before cutting power. Run only `cut` and `recover` on the same disk. A new
boot must remove the reserve within 180 seconds, preserve the receipt,
installed build and reminder, and keep only pai.target active. Reject active,
held or reversed job records. Never request explicit undo on this row.

The extra `held-reacquired-idle` row per baseline repeats the unreadable
database fault with Voice enabled but inactive. Verify both the initial
service state and the captured activation lists before injecting the fault.
Enabled Voice must appear in the start intent and be absent from the
pre-switch live set.

Eight of the twelve `held` cases run **cut only**. Each baseline exercises an unreadable
live database, a source changed after Restoring sealing and insufficient
journal space (about 6 MiB available, below the 8 MiB journal minimum).
Inject unreadable and low-space faults when scratch ownership is reacquired after
the fence is armed, with both memory services inactive and the transaction
still Committed. A preflight refusal does not count.
A synthetic people row is inserted before switching and deleted on the live
side. After failure the old path must be absent and the live store must lack
the row. Compare the live memory tree byte for byte with the fault snapshot. Require only lampos.target active, both
memory services stopped and lamp-memory.service named with a reason and
`automatic_retry=false` in both `migration-held.json` and `migration-health`
(exit 1). The `parts` evidence requires active lamp-voice.service, lamp-expression.service and
lamp-body.service. The light ring runs inside Voice. Within three seconds,
require two fresh `light/state` samples from the same ring publisher with
increasing sequence and `at_us`, while the three service PIDs remain stable,
even when the light is intentionally off. Both samples must use one of the
ten colours in `Light::COLOURS` and an integer level from 1 to 5.
Relay only `boundary`, `held` and the host attestation. Keep the
reason and private receipt local. Preserve the disk without a retry boot.

The four `held-reacquired-blocks` and `held-reacquired-inodes` rows across
both baselines run `cut` then `recover` only. After switching, set a synthetic
Schedule reminder for noon UTC tomorrow (trusted clock required).
If Schedule reports an untrusted clock, the guest emits an uncovered row
with reason `schedule-clock-untrusted` before setting the reminder or
injecting pressure. Missing or malformed clock evidence also fails. Stop
when the job reacquires scratch ownership, before restoring skills. Check 48 MiB and 256 reserve inodes. Require ENOSPC separately for
blocks (at most 16 GiB free) and inodes (at most 65,536 free inodes and at
least 128 MiB available). Read the matching held receipt **before** releasing
the filler. Require both Memory and Schedule held. Reboot the same disk,
require a different boot ID and compare the combined digest of the live memory
tree, the reminder and the receipt. Recheck service and forgotten-person
evidence. Never retry migration. Keep the original receipt inside the guest.

Relay only complete `PAI-CUT ` JSON lines to stdout. After shutdown append
one such line with `event=host`, `case`, `nonce`, `envelope_sha256`, `stage`,
`offline=true` and `disk` (stable SHA-256 of the unique working clone ID).
For cut include booleans `fresh` and `power_cut`. For audit include `snapshot`
and for retry `before_boot`, both SHA-256 of the same raw recovered disk.
The adapter must check VM exits and serial identity. Keep stderr private.
Exit 1 holds on drift even after retry. Exit 2 means incomplete evidence.
No guest result follows from seed generation or simulator tests.
