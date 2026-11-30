# Attention host evidence (#9157)

This receipt covers the sources in [source-sha256.json](source-sha256.json),
based on `98697f5b7095a08e07fa9271b7763b22652de48e`. The PR pins the final
commit, Linux CI run and artifact separately. No lamp, camera, microphone,
model inference or person recording was used for these checks.

## Host and reproducibility

Mac 2 is an Intel iMac20,1, Core i7-10700K at 3.80 GHz, 16 logical CPUs,
`x86_64-apple-darwin`. Rust is `1.96.0 (ac68faa20 2026-05-25)`.
Builds used two Cargo jobs and an external SSD target directory. The host
was not reserved or quiesced; competing builder compilations were observed
earlier in the validation window. These are observed component costs, not
isolated worst-case limits.

The standalone check copied only `lampOS/` tracked files and this change's
new files to `/Volumes/LampSSD/sources/fourth/attention-9157/lampOS`.
All 11 Rust source fingerprints matched the worktree. It had no parent
repository, imager script or sibling source. The commands below ran from
that copy unless otherwise stated:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/Volumes/LampSSD/targets/fourth/attention-9157
export CARGO_BUILD_JOBS=2
export TMPDIR=/tmp
cargo fmt --all -- --check
cargo clippy -q -p lamp-eyes -p lamp-msgs -p lamp-voice-eval --all-targets --locked --offline -- -D warnings
cargo test -q -p lamp-eyes -p lamp-msgs -p lamp-voice-eval --locked --offline --no-fail-fast
cargo build -q --workspace --locked --offline
```

All four checks passed. The tests report **1,470 passed, zero failed,
five existing ignores, zero filtered out**. This includes nine attention
projection tests, three message-shape tests, two local-bus integration
tests, the 277-observation numeric replay and the support-exporter omission
regression. Synthetic scenes cover single faces facing/turned and
speaking/silent, two faces facing each other, per-track recognition,
disappearance, age/clock bounds, privacy close/reopen and stale grants.

## Retained limitations and failed attempts

The initial unfiltered native `cargo test --workspace --locked --offline`
stopped at five unchanged `lamp-apps` integration tests that use Linux
peer credentials or `/proc/self/cgroup`:

- `ask::the_peer_is_read_from_the_connection_with_its_start_time_held`
- `ask::a_silent_caller_is_cut_by_the_read_timeout`
- `ask::a_gone_socket_is_a_no`
- `ask::an_answer_from_another_peer_than_lamp_control_is_refused`
- `ask::the_real_yes_asks_lamp_control_one_line_and_reads_one_line`

That target reported 149 passes and five failures. Later workspace targets
were not run by that failed command. The paths are unchanged from the
original `78ba94d5ab` base and the carried base above; this is source evidence
of an inherited host limitation, not an executed old-head counterfactual.
There is no full native workspace test pass claim. Linux CI is required.

Standalone workspace all-target Clippy also failed in unchanged
`crates/update/tests/install.rs:9853`: its `include_str!` refers to the
parent repository's `scripts/imager/build-orangepi-v2.sh`. The affected
crates' standalone all-target lint/tests and workspace build above pass
without that file. Copying the parent into the standalone tree would hide
that portability limitation, so it was not done. Full workspace lint
passed separately in the parent checkout with:

```sh
cargo clippy -q --workspace --all-targets --locked --offline -- -D warnings
```

## Cost boundary

`crates/eyes/examples/attention_cost.rs` uses synthetic judgments and the
actual projection and local bus. It samples 2,000 eligible publications
for each of 1, 2 and 16 faces, both projection/JSON alone and with bus
publication. The simulated cadence advances by 500 ms each time, including
the publisher's rescan/presence work; real wire timestamps remain real.
Receiver draining is outside each sample's timer but inside process CPU
time. No sample payload is retained.

The probe calls `serde_json::to_vec` plus `publish_bytes`; production calls
`publish_json`. It is a component comparison, not the complete camera loop
or an exact measurement of every production allocation. Publisher setup
is timed separately. The initial issue claim targeted under 1 ms added per
look, including publication. The preliminary probe met that for projection
and JSON alone, but its 12.6 ms maximum including the bus missed the full
target. Splitting these boundaries does not turn that miss into a pass.
There is no hard real-time guarantee for synchronous filesystem publication;
the complete probe and device ROW must retain the observed tails.

Run the complete eyes-crate example with:

```sh
cargo build -q --release -p lamp-eyes --example attention_cost --locked --offline
/usr/bin/time -l "$CARGO_TARGET_DIR/release/examples/attention_cost"
```

Use the short `TMPDIR=/tmp` above: the first preliminary invocation used
Darwin's long default temporary directory and failed before any samples
because its Unix socket path exceeded 103 bytes. No result came from that
attempt. A prior thin harness with byte-identical attention/probe sources
and workspace-pinned dependency versions was explicitly posted as
preliminary on the issue; it is not a lamp result.

## Complete eyes-crate result

The optimized example above completed successfully on 1 December 2026 at
01:27 GMT+7. Its aggregate output is [host-cost.jsonl](host-cost.jsonl).
All six rows have 2,000 samples; the byte counts exclude the bus envelope.
Times below are microseconds.

| Faces | Boundary | Bytes | First | Median | p95 | Maximum |
|---|---|---:|---:|---:|---:|---:|
| 1 | Projection + JSON | 91 | 7.765 | 0.394 | 0.457 | 7.765 |
| 1 | Projection + JSON + local bus | 91 | 469.272 | 344.947 | 584.995 | 51771.935 |
| 2 | Projection + JSON | 157 | 5.743 | 0.694 | 0.843 | 42.377 |
| 2 | Projection + JSON + local bus | 157 | 590.806 | 321.348 | 505.565 | 3958.132 |
| 16 | Projection + JSON | 1081 | 9.525 | 5.011 | 7.885 | 58.532 |
| 16 | Projection + JSON + local bus | 1081 | 519.093 | 364.362 | 617.314 | 1269.535 |

Publisher construction took **660.657 microseconds**. `/usr/bin/time -l`
reported **3.32 s elapsed, 0.14 s user CPU, 2.16 s system CPU** and
**2,813,952 bytes maximum RSS**. Its 6,000 messages sent and received match
the 6,000 publication samples; the other 6,000 samples measure projection
only. The process total includes setup, receiver drains and cleanup, so it
is not a measured CPU percentage for a lamp publishing twice a second.

Projection/JSON's maximum was **58.532 microseconds**. Adding the local bus
kept p95 below **0.618 ms** but reached **51.771935 ms** in the one-face row.
The complete added-look path therefore **misses the initial under-1-ms
target**. No rerun replaces that tail, and the device ROW must evaluate it
before activation. This host measurement is not capture-to-world latency
or a measured NPU/off-on CPU result.

The tested host example's SHA-256 is
`26ed21624442e325a54c434c5f763118cb73c469b3a153e27e0caad047ba3648`.
It is an x86_64 macOS measurement binary, not the lamp installation artifact.
The source-only copy's 11 source fingerprints match the committed manifest.

The call graph adds zero inference calls. NPU use, actual off/on CPU,
capture-to-publication timing, world-state propagation and physical
classification accuracy remain unmeasured here. The separate
[ROW procedure](README.md) assigns those to First's authorized session.
