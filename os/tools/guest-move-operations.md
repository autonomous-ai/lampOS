# Move operations on disposable guests

This supplements #11241. Keep its journal, recovery, audit, retry and health
rows. The operation runner checks a specific syscall and recovery of the
people fixture. It cannot award a full migration pass. Use only isolated,
loopback-only, synthetic lamp-f3a7 ARM64 VMs after S1 on the signed move
candidate. Use separate 21233 and 21434 calibrations. No customer disks,
debugger attachments, production switches for testing, or changes to the
signed executable. GDB launches only the normal updater command on the clone.

Use the host adapter from guest_matrix.py, with the same cut and recover
arguments and PAI-CUT host receipts. The adapter must accept the new case
names and choose the corresponding frozen image. Require native hardware
virtualization and Python-enabled GDB in the guest. Confirm the debugger
works on a throwaway row before starting a batch. A timeout, absent syscall,
process death, unexpected stop, unsupported debugger, or simulation gives
no coverage. Keep serial output private. Export only the plan and receipts.

## Prepare the images

1. Follow Quiet's quiet/guest-moves at 63f8fd4d1b, os/tools/guest-moves.md.
   Install its locked example as /opt/pai-bench/guest-people. Use the private
   directory /opt/pai-bench/people (0700) for proof.key and the JSON captures.
   Keep the key, files and guest receipt on the cloned disk. Freeze writers
   around each capture. Include stock Hermes with absolute internal links
   and OpenClaw. Keep the existing candidate pin and synthetic guest checks.
2. Seed both people and capture before.json. On 21233 only, run
   `python3 -B guest_move_gdb.py` once before the switch. It checks the two
   stock agents and records the envelope digest in the guest. Preserve a
   clean stopped clone for every forward case. Exclude /run markers from
   the frozen disk. Each check.sh creates its own markers.
3. On a sibling, use production admission and migrate. Check committed
   health, capture live.json, forget the first person, capture forgot.json,
   write a new memory for the other person and capture written.json.
   Run `python3 -B guest_move_gdb.py` on this committed clone to obtain
   plan.json. Keep a stopped copy at this point for every back case.
   A zero link count leaves the link requirement open. Never credit an
   unrelated link, path or changed layout. Use a fresh clone for every row.

## Run and inspect

From os/tools on the host, set PIN to the full signed envelope digest
and DRIVER to the absolute VM adapter path. For the first run only, add
`--only 21233-forward-store-0-rename-before` for a 21233 plan. Use a new
output directory each time.

```sh
python3 -B guest_move_matrix.py run plan.json "$PIN" "$DRIVER" results
```

The plan binds the sequence, release hash and ordered store and link layout.
The index is the journal index even on the reverse path. Both edges are
required for renameat2 with NOREPLACE, destination and source fsync (distinct
descriptors even for the same directory), symlinkat, link staging fsync,
renameat and link publication fsync. Link edits occur under the legacy name.
Journal rows bracket the rename of the staged data decision, including all
three Verified writes. The after edge precedes directory sync. Keep #11241's
durable journal rows separately. Its abort route covers Reversing.

The host must cut VM power during the stopped boundary within 90 seconds,
then boot the same disk for automatic recovery. Never replace that with a
process kill. Require a different boot ID, original installed state, only
the legacy target active, no pending job and unchanged before evidence for
a forward cut. For back cuts require Quiet's five captures to verify the
forget and survivor write. Compare requested.json with both receipts for
every row. Missing receipts, shape changes, mixed pins, or a stopped run
leave the affected rows unscored. Retain both the failing row and the
original plan when isolating a failure. Run the separate offline inventory
and retry checks before any gate claim.

## Inventory and rebuilt parents

Use #11241 at c11006f588 for the 62 fixed pairs on candidate 46d035c019.
The image journal stays at `/var/lib/lamp-journal`. A second root at
`/var/lib/pai-journal` fails the check. For build 21651 keep fce40a3838
and its 63 pairs. Calibrate again when changing catalogs.

The observer checks the fixed move pairs and any private app directories
independently of the receipt. Both sides of every planned absence must be
missing. On a candidate that changes the catalog, reconcile it with
crates/update/src/private_stores.rs before claiming any results. A sibling
clone with different rows cannot supply the plan for this one.

A missing legacy parent adds its staging directory sync, a second Restoring
publication with the pinned parent identities, the parent rename and both
parent syncs. When all parents already exist, expect one Restoring write.
During recovery compare the keyed digest of the original device and inode
pairs, public app aliases and absolute Hermes links with a fresh scan under
the old names. Check both public app prefixes even when the private app
directory is gone. A source alias may briefly dangle during its rename
until the updater finishes both parent syncs and reconciles the alias. Any
remaining temporary link, replacement inode or new store name fails the row.
This narrow check does not replace the separate content audit.

The recovery receipt also records active candidate slices twice on the
recovery boot, before and after checking people and stores. Compare the two
lists in `recover.json` with the immediate rollback observation on #10966
(c7784894423). An empty list means none were active. A null sample means
the observation was unavailable. A slice alone does not establish that a
product service is running. Investigate persistent slices separately.

## Same-boot S1 rollback diagnostic

For #10966 on the disposable guest only, use the normal synthetic guest
marker and run `python3 -B guest_move_matrix.py slices` as root before the
switch. Capture stdout privately on the host as before.json. If S1 reverses
automatically, repeat on that same guest before reboot as after.json.
Both reads require unified cgroups, an empty systemd job list and matching
observations two seconds apart. Retry an unsettled or incomplete read
without modifying any unit. On the host run

```sh
python3 -B guest_move_matrix.py compare-slices before.json after.json
```

Compare only captures from the same clone. The command rejects different
boot IDs or installed baselines and prints the changed slices. Each member
list includes descendant services, so a PID can appear in both parent and
child lists. Null means the cgroup was absent, [] means present but empty.
Keep numeric PIDs private. Report the slice names, activity and member
counts. This diagnostic complements the separate reboot observations.

## Review saved operation receipts

Keep the original full calibration plan for each baseline separately. Compare
its sequence and envelope digest with the independently signed release.
On the host, supply that plan and the independent pin, then one or more
disjoint results directories from the same calibration.

```sh
python3 -B guest_move_review.py plan.json "$PIN" smoke-results remaining-results
```

Do not use a single row's requested.json as the full plan. The review
rechecks each event pair and rejects repeated cases, nonces or disks across
batches. A partial set reports the first missing row and exits 1. A complete
set covers only the supplied operation plan. Verify the host's power-loss
record separately. This command cannot authenticate the host or prove that
a calibration covered the intended layout.
