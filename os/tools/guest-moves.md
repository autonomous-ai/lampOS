# One-tree forget and return on #10966

Use a separate isolated, disposable native ARM64 guest for each baseline.
Only use the signed move candidate after S1. Keep the observer's signature,
health and journal checks. The fixture tests the stores directly. It does
not exercise voice or start an update. Never run it against customer data.

Build with `cargo build --locked -p pai-update --example guest-people`
in os/ on the tested source. Stage the executable where both service
accounts can execute it. Work as root in a fresh private evidence directory.
The guest must be a VM with only loopback, hostname m3-trusted-test or
lamp-f3a7, a readable, nonempty regular /opt/pai-bench/receipt.json and
/run/pai-guest-rollback containing "synthetic stores only". If any condition
fails, leave the run unscored. Stop on errors. Keep the key inside the guest.

Start with empty 0700 lampos-memory and lampos-eyes directories owned by
their service users. Use this seed instead of the ordinary sample. Quiesce
memory and eyes writers before each block. Restore their prior active set
before invoking the updater. Set FIX to the absolute fixture binary path.

```sh
set -eu
umask 077
head -c 32 /dev/urandom > proof.key
act() { runuser -u "$(stat -c %U "/var/lib/$1")" -- "$FIX" "$2" </dev/null; }
snap() { "$FIX" "$1" < proof.key > "$2.json"; }
act lampos-memory seed-memory
act lampos-eyes seed-eyes
snap lampos before
```

Run production migration-check and migrate. Confirm committed health.

```sh
snap pai live
act pai-memory forget-memory
act pai-eyes forget-eyes
snap pai forgot
act pai-memory write
snap pai written
```

Before an ordinary update, run production migrate-back using the original
release pin and guest configuration. Confirm old health, reversed receipt,
no held job and only the old target active. With writers quiesced again:

```sh
snap lampos returned
cat before.json live.json forgot.json written.json returned.json | "$FIX" verify
```

Each capture requires both opposite names absent, including dangling links.
The keyed root digest binds both directory inode numbers across the five
stages on the same filesystem. The person digests must match through the
move. Forget leaves zero memories and prints for one person. Only the generation and the service-record forget marker remain in that scope. Only the survivor gains one memory,
and the returned digests must match the post-write values. Share only
counts and keyed digests. Discard the disposable clone after the run.

## Offline interruption matrix

Use a disposable worktree at the move candidate. Apply the fixture and
the matrix from this bench branch, then the test hooks. From the repo root
with the bench branch fetched, run

```sh
set -eu
git cherry-pick 63f8fd4d1b origin/core-loop-m2/move-replay
git apply --check os/tools/guest-move-rows.patch
git apply os/tools/guest-move-rows.patch
cd os
cargo test --locked -p pai-update --example guest-people
cargo test --locked -p pai-update --lib migration::transaction::move_rows:: -- --nocapture
```

Require two passing example tests and five passing library tests, including
the fixture's own negative controls. A filter matching zero tests is no proof.
Record the candidate and bench commits. The 92 rows each use a fresh directory.

| Rows | Cuts |
| ---: | --- |
| 40 | Memory, eyes, Hermes and voice in each direction, before rename, after rename before destination sync, between parent syncs, after source sync and after validation |
| 24 | Two Hermes links in each direction, before and after temp creation, before and after staging sync, after replacement and after final sync. The sync boundaries also bracket the replacement |
| 8 | Forward plan, verified stores, pinned graph, reversing, committed with live writes, restoring, withdrawing and reversed |
| 20 | Before and after each journal decision, including three Verified writes (stores, graph, accounts), failed reversal, committed return and receipt retirement |

Each operation cut must be reached at the specified occurrence. Check that
each store retains its inode under exactly one name, replay recovery, and
verify both original links and the two people's receipts. Committed returns
must preserve the forget and survivor write. Journal rows also compare all
four synthetic account files. These are injected errors around filesystem
operations. They do not prove power-loss durability or count as native guest
results. Never ship the patched worktree.
