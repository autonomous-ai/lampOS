# New names on the lamp

18 December 2026 · [Tiếng Việt](vi/renamed-build_vi.md)

**If you use the lamp, nothing changes.** The lamp works as before and keeps its network name. You don’t need to rename anything.

## If you build for the lamp

Use the new names in new work. `pai` names the software, `robot` names the machine and `lamp` still names the product.

In this repository, the `lampOS old names` check (`.github/scripts/old-names.py`) fails a pull request when a file gains one of the old names `LAMP_`, `lamp_msgs/`, `/opt/lampOS`, `/etc/lampOS`, `/run/lampos-`, `/var/lib/lampos-` or `/var/lib/lampOS` beyond those its change removes. Old names may stay only where they are the point: the updater's migration code, the bus's old-to-new table, `pai-env`'s fallback, tests and fixtures, recorded lamp captures and dated history lines in the docs. On `main` it reports how many are left in each area.

**For one release, every previously published name for a setting, topic, message type, script helper socket setting or agent tool keeps working.** Use this release to update your integrations. If your scripts start services or read files directly, update those commands and paths when you upgrade.

| Example | Previous name | New name |
| --- | --- | --- |
| Voice program | `lamp-voice` | `pai-voice` |
| Voice service | `lamp-voice.service` | `pai-voice.service` |
| OpenClaw gateway service | `lamp-openclaw-gateway.service` | `pai-openclaw-gateway.service` |
| Programs | `/opt/lampOS` | `/opt/pai` |
| Configuration | `/etc/lampOS` | `/etc/pai` |
| Stored data | `/var/lib/lampOS` | `/var/lib/pai` |
| Bus setting | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Health topic | `lamp/health` | `robot/health` |
| Health message type | `lamp_msgs/Health` | `pai_msgs/Health` |
| Script helper control socket setting | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Agent tool for the light | `lamp_light` | `robot_light` |

The migration sets permissions on new files and directories even when launched with `umask 077`. New systemd drop-in and product skill directories use `0755`, and their public files use `0644`. Private staging directories use `0700` and private scratch files use `0600`. Existing systemd drop-in directories keep their permissions.

During migration, the updater changes the credential and instruction paths in Voice’s `provider.json` and `second.json` while both generations are stopped. It also translates the expression catalogue and controls pins in `robot.toml`. The reset plan keeps the shared Auto Update flag at its original location. A comment in the Store environment file is left unchanged. It never opens the referenced files. A return translates the current settings back before taking the new inventory, preserving later edits. If the disk fills before this translation, held recovery releases the emergency reserve and retries the translation with writers stopped. It still checks the original seals before reopening the old services.

For renamed environment settings, the `PAI_` value wins even when it’s empty. The program reads the `LAMP_` value only if the new name is absent.

In a skill script, call `await Lamp.local()` without a path. The lamp supplies both variable names for the same socket at `/run/pai-control/control.sock`. An explicit `path` overrides both settings. For one release, the old path `/run/lampos-control/control.sock` also points to that same socket inside a private skill run.

If you connect directly to the WebSocket bridge, send `X-PAI-Names: robot` to see the new names. Without that header you see the old names. Each topic appears once per connection.

The updater keeps its names and paths, including `lamp-update` and `/opt/lampOS/update`. Python scripts still use `import lampos`.

The offline move preserves relative links inside Codex, Claude, OpenClaw,
Hermes and Tasks. The updater checks the complete chain without following
links on disk. An absolute link inside the original Hermes home is rewritten
relative to the moved home. The journal keeps both spellings for undo.
A loop, escape, different owner or SELinux label, or an unsupported link
attribute stops the switch. Other private stores still reject symbolic links.

Only Hermes can contain hard-linked regular files. Every name of the inode
must appear inside the same store. Renaming preserves the inode and all
its names. Verification checks the group membership and bytes. A missing
alias or a link outside the store blocks the operation.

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
`python3 guest_cuts.py plan` for 284 cases. Run the 38 power cuts on 21233
first, one per journal boundary. Require executable Hermes and OpenClaw
wrappers and both gateway unit files before switching. The boundary event
must include `both_agents=true`. Neither gateway has to be running.
Each baseline has 12 forward
and 26 undo publications crossed with four faults. Across both baselines
`python3 guest_cuts.py unsupported` lists 36 excluded cells with no remaining
operation after kept or outcome. Only power cuts apply there. Distinguish
populated and retired Reversed writes. Watch CopyBack, Replacing and Pruning
on rollback after writes. A direct transition to Restoring gives no credit
for those three cuts.

Each baseline also has an `incomplete-old-state-full` row. Stop after
new-state, start undo and fill the disk immediately after the old state
is published. Require an open job. Every injected, recover and retry event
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
2. `recover` boots the same disk. Wait for automatic rollback. Only a
   completed kept switch uses explicit offline reversal. Power down.
3. `audit` boots a separate Linux observer. Mount the original and recovered
   disks read-only at `/mnt/before` and `/mnt/after` with journal replay
   disabled. Preserve the recovered disk snapshot before retrying.
4. `retry` boots the audited working disk with the same signed release.
   The installed updater must admit and complete the switch again. A
   successful retry never clears an inventory difference.

Each baseline adds `cleanup-kept-power` immediately after its 38 power
boundaries. Stop with `migration-kept.json` published and the
`.migration-reserve` directory still present. Create a Schedule reminder
before cutting power. Run only `cut` and `recover` on the same disk. A new
boot must remove the reserve within 180 seconds, preserve the receipt,
installed build and reminder, and keep only pai.target active. Reject active,
held or reversed job records. Never request explicit undo on this row.

The extra `held-republished-idle` row per baseline repeats the unreadable
database fault with Voice enabled but inactive. Verify both the initial
service state and the captured activation lists before injecting the fault.

Eight of the twelve `held` cases run **cut only**. Each baseline exercises an unreadable
live database, a source changed after CopyBack sealing and insufficient
copy-back space (about 6 MiB available, below the 8 MiB journal minimum).
Inject unreadable and low-space faults on the first journal open after
the fence is armed, with both memory services inactive and the transaction
still Committed. A preflight refusal does not count.
A synthetic people row is inserted before switching and deleted on the live
side. After failure the fenced old copy must still contain it and the live
copy must lack it. Compare every file in both memory trees byte for byte
against the fault-time snapshots. Require only lampos.target active, both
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

The four `held-copyback-blocks` and `held-copyback-inodes` rows across
both baselines run `cut` then `recover` only. After switching, set a synthetic
Schedule reminder for noon UTC tomorrow (trusted clock required). Stop
after the first slot has copied and the second has started, before the final
slot. Check 48 MiB and 256 reserve inodes. Require ENOSPC separately for
blocks (at most 16 GiB free) and inodes (at most 65,536 free inodes and at
least 128 MiB available). Read the matching held receipt **before** releasing
the filler. Require both Memory and Schedule held. Reboot the same disk,
require a different boot ID and compare the combined digest of both memory
trees, the reminder and the receipt. Recheck service and forgotten-person
evidence. Never retry migration. Keep the original receipt inside the guest.

Relay only complete `PAI-CUT ` JSON lines to stdout. After shutdown append
one such line with `event=host`, `case`, `nonce`, `envelope_sha256`, `stage`,
`offline=true` and `disk` (stable SHA-256 of the unique working clone ID).
For cut include booleans `fresh` and `power_cut`. For audit include `snapshot`
and for retry `before_boot`, both SHA-256 of the same raw recovered disk.
The adapter must check VM exits and serial identity. Keep stderr private.
Exit 1 holds on drift even after retry. Exit 2 means incomplete evidence.
No guest result follows from seed generation or simulator tests.

## First switch on an installed lamp

The owner's Auto update decides when the migration starts. With Auto update
off, the updater waits for the owner's Update now. Until the switch, the old
product's cloud still answers the app. It marks the ask at
`/var/lib/lampos-cloud/update-now` and says `update/check` with its old
message name, which the bus maps to the new one. The updater takes an ask
only with that mark, at most 5 s old, and each mark once. It then records the
ask for that signed release only, in `migration-asked.json`. The job it starts
honors the ask for at most 3 hours, and a later try needs a new tap. While it
waits, the updater says the build on `update/status` as `not-quiet` with "Auto
update is off: the new build waits for the owner's Update now", so the app
offers Update now as it does for any other build.

The updater's migration job owns the lock and authorization. Its host adapter
accepts the reviewed 21233 and 21434 lamp profiles after setup. It records the
enabled units and exact versions of installed gateway units and helper scripts.
An edited unit, an unknown wrapper or an occupied destination stops the switch.
It never runs an agent installer.

With writers stopped, the job checks signed binaries and their companion files,
preserves the old boot rules and wrappers, and translates the two Control
drop-ins to the new variable and socket names. The updater's own unit, release
selection and recovery files stay in place. Device health requires the real
product units and a fresh health report. An explicit SDK Off can leave the
bridge inactive. On systemd 252, a skipped Bridge can report
`ConditionResult=no` with `Result=exec-condition`. The job accepts this
pair only for a verified Off setting with no pending change, a dead,
inactive Bridge, no main process and zero restarts. For each gateway enabled before the switch, the job
checks the new activation link, exact unit, running process and local endpoint.
Hermes must return HTTP 200 on its health endpoint and OpenClaw must accept
a loopback connection on port 18789. Disabled gateways need not run.

Recovery uses the saved baseline under the same lock. It withdraws the staged
programs, restores the old settings and wrappers, then checks the original
unit inventory and activation links. A changed file stops automatic recovery
for inspection. Do not edit a receipt or clear a barrier by hand.

Before copying programs, the job reserves a private directory for the signed
build and records the device and inode of each empty file. Rollback checks
the remaining entries before removing them. It can resume after another cut.
A retry copies the programs again and checks them against the manifest.
For settings and launchers the job removes a temporary file only at a
reserved path with the expected owner, permissions and byte prefix. It
removes a settings directory only if it was absent before the switch and
is empty. Unknown entries or replaced program files require inspection.

Before moving stores in either direction, the job installs the barrier,
stops activation sources and lists loaded services. It stops running and
transitioning instances of the reviewed templates under both sets of names,
including apps and accepted skill requests. It checks each instance's
identity, state and both process IDs, then lists services again. Unknown
active product instances, missing evidence or a late writer leave the
barrier in place. Errors omit instance names.
