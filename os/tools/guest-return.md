# Return checks for #10966

Bench only. Use disposable isolated ARM64 guests with the synthetic marker
and hostname checked by guest-people. Both tools require the bench VM
check (`systemd-detect-virt --vm --quiet`), only loopback, a nonempty
regular `/opt/pai-bench/receipt.json` and the synthetic marker
`/run/pai-guest-rollback` readable by the fixture user on each boot.
Only the original test host and the 21615 stock guest identity are accepted.
Keep the observer's health checks and external signature verification. These fixtures never install a build,
edit updater receipts or sign a grant. Run each leg on separate fresh clones
of both baselines. Keep all evidence private except counts and keyed digests.

## Ordinary update and return

For each of A (kept migration), B (changed SKILL.md and product pai-health.service Description), C (higher
sequence reissuing A), mount only its public export at /opt/pai-bench/build.
Use production migration-check and migrate for A and the ordinary updater
for B and C. Wait for the existing health observer to pass each build.
Supply the independent envelope SHA-256 from the signer. In the guest,
capture each stage before moving to the next, changing A to B then C.

```sh
umask 077
python3 guest_return.py capture /opt/pai-bench/build "$PIN" > A.json
```

On the host use the three independently verified public exports and the
signer's envelope SHA-256 values. Never take these pins from guest captures.
Each export needs lampos-manifest.json and lamp-product-skills.

```sh
python3 guest_return.py update A.json "$A_EXPORT" "$A_PIN" \
  B.json "$B_EXPORT" "$B_PIN" C.json "$C_EXPORT" "$C_PIN"
```

The command checks every capture against its export before comparing
stages, including the sequence and commit, envelope hash, Health unit hash
and every skill digest. Calling the Python compare function alone only checks
relationships among captures. Keep independent signature verification.
It requires exact predecessor receipts, B and C grant pins, the same
migration sequence, enabled product units and pai.target wants, the same A and C
manifest payload, and one changed document on B. Every bundled skill
must match its installed bytes and the updater's recorded ownership hash.
Each capture requires pai.target alone and a running, enabled Health service
wanted by that target. Capture fresh evidence on all three builds. Each active
product unit and each OK health part must remain so at the next step.
As in the S1 check, an OK heartbeat counts through 5,000 ms inclusive.
The selftest age measures time since its last run, so its reported level
counts regardless of age. The containing report still has to be fresh.
The checker rejects duplicate names, missing ages and inconsistent levels.
Use fresh v2 captures for every stage. A previously failing part may recover. A missing report invalidates the
capture. Only names of healthy parts are saved, never diagnostic text.
The check covers signed product units, generated gateways, the skill start
unit, pai.target, pai-setup-done.path, pai-region.path, pai.slice,
pai-parts.slice and pai-voice.slice. Both list queries name pai.slice
explicitly. Older captures lack this coverage and are rejected. Recapture
all three stages with this version. Keep the observer’s separate service and pre-migration checks.
The installed health unit must match its signed product hash in all three
captures. Only its Description may change. The migration fence must be absent.
A missing hash is a failure. Never supply it manually. Compare the
independent per-person and runtime snapshots as well. A successful
comparison alone cannot establish service health or signature validity.

For the earlier skills-only exports (21612–21614), the ordinary updater
advances installed without replacing previous. Run
the same command with `skills-only` in place of `update` for this diagnostic.
It requires an unchanged health unit and unchanged previous throughout.
It cannot satisfy the service switch check. Both modes report sequence,
envelope hash, installed health unit hash and installed skill hash per stage.

## Forget and restore after writes

Build `cargo build --locked -p pai-update --example guest-people` on the
guest build source, with the example and its pai-eyes and pai-memory dev
dependencies. Only score forget on a build carrying #11190, and reversal
on a build carrying #11216. Run the fixture with the memory and eyes
writers stopped during each store operation. Restore their prior active
set before invoking the updater. Use pristine 0700 store directories owned
by the respective service users and no existing gallery. On a dedicated
21615 clone, substitute this seed for sample.py and its matching personal
data observer. Keep the stock setup and updater checks. Do not run both
seed routines. The ordinary update clone uses the standard seed unchanged. Never replace a
gallery. Discard the clone on any error. Run actions as the numeric owner
of the corresponding directory, for example from the bench folder as root.

```sh
set -eu
umask 077
head -c 32 /dev/urandom > proof.key
act() { runuser -u "$(stat -c %U "/var/lib/$1")" -- "$PWD/guest-people" "$2" </dev/null; }
snap() { ./guest-people "$1" < proof.key > "$2.json"; }
act lampos-memory seed-memory
act lampos-eyes seed-eyes
snap lampos before
```

Keep the same private key throughout. Run production migration-check and
migrate. Verify A is healthy, then quiesce writers again.

```sh
snap pai live
snap lampos kept
act pai-memory forget-memory
act pai-eyes forget-eyes
snap pai forgot
snap lampos backup
act pai-memory write
snap pai written
snap lampos retained
```

Resume writers and run the production updater's
`migrate-back --release-sha256 "$A_PIN"` with its original guest configuration
on A, before any ordinary update. Check the reversed receipt, absence of
active and held jobs, the old target active alone and old service health.
Quiesce writers for `snap lampos restored`. On the host run

```sh
python3 guest_return.py people before.json live.json kept.json forgot.json backup.json written.json retained.json restored.json
```

For the independent restore leg omit both forget actions and their two
snapshots, check before, live and kept agree, then run
`python3 guest_return.py restore live.json written.json retained.json restored.json`.
The retained copy must lack the new write before reversal. After reversal
the survivor has two memories, one print and the exact post-write digest.
The combined leg also requires zero memories and zero prints for the
forgotten person on both sides, and an unchanged survivor through forget.
This exercises the stores directly. It does not prove the voice UI.
