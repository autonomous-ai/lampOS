# Development capture interface — pending exact-kit read

This is the new `reply-development` profile, for #9711 only. The cleared #9715
artifact does not accept this corpus. Use the new archive only after its Tests
read; no command below has been run against a lamp by Fourth.

The supplied input/references/92 clips are frozen. Each arm has three ordered
blocks of 12, ten original development items plus two synthetic warmth probes.
Use the same block order, build binding and assets for A and B. The first attempt
per arm/ID remains evidence. Never substitute a held-out request or replay a miss.

`KIT` is the fresh new-kit extraction. Check its archive hash and run
`shasum -a 256 -c SHA256SUMS.development` inside it before use. `PY` is the approved Python 3.12
venv, `MODEL` the pinned faster-whisper-base.en directory. The PM supplies the
approved `LAMP_SSH`, numeric `MIC`, private new `RUN`, `RIG`, `SLOT_URL`, trusted
`MACHINE_ID_SHA256`, and a retained read-only `FOUND_RECEIPT` in the existing
shared runner's receipt format. Actual build binding is made once before arm A:

```sh
"$PY" -B "$KIT/development_build.py" --receipt "$FOUND_RECEIPT" --machine-id-sha256 "$MACHINE_ID_SHA256" --out "$BUILD_BINDING"
```

That command is offline. Its output must be a new file. It pins the declared
installed sequence/commit, measured voice/name binary digests and physical lamp
identity, with the source receipt hash. It does not verify a release signature.
Both arms must use this same file; never regenerate it between A and B to accept
a changed build. Runtime before/after receipts must match it, and running binary
bytes must equal installed bytes. The original baseline profile gates remain.

The PM's existing read-only preflight can create FOUND_RECEIPT using the shared
`run_baseline.receipt(host)` function; preserve the source file. No dummy binding
from host tests is supplied or usable as an actual run receipt.

Plan a block without touching a device:

```sh
"$PY" -B "$KIT/run_baseline.py" dry-run --profile reply-development --corpus "$KIT/development-inputs/input.json" --lock "$KIT/development-inputs/input.lock.json" --sub-block "$BLOCK" --arm "$ARM" --build-binding "$BUILD_BINDING"
```

Omit build-binding for an explicitly unbound dry plan only. Actual capture needs
it, explicit agent mode, and one new output folder per block/arm:

```sh
nice -n 10 "$PY" -B "$KIT/bounded_run.py" run --profile reply-development --operator agent --decoder-model "$MODEL" --corpus "$KIT/development-inputs/input.json" --lock "$KIT/development-inputs/input.lock.json" --assets "$KIT/development-assets" --sub-block "$BLOCK" --arm "$ARM" --build-binding "$BUILD_BINDING" --lamp lamp-dbda --host "$LAMP_SSH" --mic "$MIC" --rig "$RIG" --out "$RUN" --approved-slot "$SLOT_URL"
```

`ARM` is A or B; `BLOCK` is 1, 2 or 3. The same recorded preflight, missing-proof
refusal and owned cleanup apply. No fake terminal or human consent flag. The rig
keeps human measurements unmeasured. The arm is only an operator label: this
runner does not install the instruction file, restore configuration or prove
which instruction was active. Builder #3's overlay/restore receipts supply that
evidence. Voice restarts between arms are distinct invocation receipts; changed
identity during a block invalidates that block's continuity.

The raw journal is retained for Builder #3 to join and calculate first-text p50
and p90 with explicit boundaries. This runner does not turn first audio into
first text, rate correctness/warmth, or implement Fast. Builder #3 owns those
contracts and the ROW report. Every receipt stays agent-diagnostic-capture/1,
profile reply-development, purpose development_ab, context_verified:false and
eligible_for_goal:false, with arm/build-binding/expected-pin fields.

Bounds remain 50 minutes per application and 55 minutes per supervisor, with
10/3/3-second cumulative cleanup. These are maxima, not a claim that six blocks
fit 04:15–06:15. The outer PM runbook must enforce the earlier 06:15 slot stop on
its own supervisor PID, preserve partial evidence and leave unfinished IDs unrun.
It must not start another block beyond the approved slot or relax evidence gates.
