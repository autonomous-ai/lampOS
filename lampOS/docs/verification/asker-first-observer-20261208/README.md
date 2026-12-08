# Asker-first observer: host checks, 8 Dec 2026

Part of #9680. This receipt covers the Record-only numeric observer in this
commit, based on `3d3a8a46891f83dd68e1f5f20c50f9b47d86c390`. No lamp was
accessed, no audio was played and no model was called for these checks.

## Scope

`LAMP_ASKER_FIRST=record` enables the observer. Source default Off and mode On
create no observer directory or writer, including with an unusable output path.
The existing product unit selects Record; it is unchanged. The legacy `judge`
still supplies the returned decision. Its body and `levels_since`, `level_of`,
`named`, `kept_line` and `first_for` are byte-identical to the base.

Synthetic tests cover exact decision reasons and precedence, parity across
state transitions, invalid and late-enabled baselines, bounded statistics,
ring eviction, saturation and time boundaries. Lifecycle checks cover shared
live/shadow evaluation order, repeated promotion, replacement, rejection,
privacy and capture gaps. Storage checks cover rate/queue bounds, failed and
stalled writers, private modes, symlinks, rotation and shutdown.

The source-derived integration audit found and corrected two lifecycle faults:
a repeated live Wait replaced its own shadow and reused evaluation numbers;
a retained-history rejection bypassed observer closure. Retried promotion is
now idempotent with one monotonic evaluation sequence. The rejection closes
the window and preserves the existing history-loss receipt. This audit is not
an on-device or full coordinator reproduction. A further source-derived probe
showed a terminal shadow reopening when the frame's live clock preceded its
fresh shadow clock across a deadline. One-shot shadow promotion now preserves
terminal and baseline-censored closure; a regression covers both cases.

## Commands and results

Checks ran on macOS with `nice -n 19`, Cargo jobs at most four (two for broader
consumer checks), test threads at most two, and numeric-library thread caps two.
`CARGO_TARGET_DIR=/Volumes/LampSSD/cargo-target/fourth-asker-observer`.
Use `TMPDIR=/tmp`: macOS Unix socket paths have a 103-byte limit, and even
`/private/tmp` produced 107-byte paths in two existing tests.

From `lampOS/`:

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | Pass; subsequent touched-file rustfmt check also passes. |
| `cargo clippy --offline -q -j 4 -p lamp-voice --all-targets --message-format=short -- -D warnings` | Pass after fixing three collapsible-if diagnostics in the added integration. |
| `cargo build --offline -q -j 2 --workspace` | Pass. |
| `cargo test --offline -q -j 4 -p lamp-voice --lib asker_ -- --test-threads=2` | 69 passed with short TMPDIR. The first run had one unrelated long-socket-path failure. |
| `cargo test --offline -q -j 4 -p lamp-voice -- --test-threads=2` | 9,377 passed, three failed, 30 ignored in the library; later targets were not reached. See failures below. |
| `cargo test --offline -q -j 2 -p lamp-voice --lib second_provider::wordless_call::tests -- --test-threads=1` | Six passed with `TMPDIR=/tmp`. |
| `cargo test --offline -q -j 2 -p lamp-voice --lib remember::tests::words_naming_an_app_take_all_its_facts_one_face_or_not -- --exact --test-threads=1` | Still fails with short TMPDIR: two facts removed instead of nine before the memory deadline. |

The full-run failures were:

- `remember::tests::words_naming_an_app_take_all_its_facts_one_face_or_not`:
  expected nine facts removed; got two and `history: not_reached`. It also
  fails alone. Its source is unchanged; the test supplies `FIRST_READ` (300 ms)
  to the memory client. No baseline executable comparison is claimed.
- `second_provider::wordless_call::tests::a_sure_hearing_after_many_unasked_ones_is_still_read`
  and `second_provider::wordless_call::tests::dropping_the_hearings_stops_their_reader`:
  107-byte Unix socket paths. Both pass in the six-test module rerun above.

The full library suite was not rerun to obtain a clean result. The remaining binary, example and integration targets passed: 313 tests, six
ignored, across 16 targets (`cargo test --offline -q -j 2 -p lamp-voice --bins
--examples --test '*' -- --test-threads=2`). These broad runs preceded the final
one-shot shadow-promotion fix; focused observer tests and strict lint are rerun
after that fix. The final source passes 70 focused `asker_` tests, strict
all-target clippy for Voice and six direct consumers (Control, Cloud, Skills,
Update, Memory and Voice Eval), a workspace build and Voice doc tests.

The broader six-consumer test command was stopped for the urgent HAT v2 P1.
Its owned Memory library process received SIGTERM after two unchanged
`days::origin_walk` tests ran for 16 minutes. Earlier target results are
retained, but this consumer gate is incomplete, not a pass. Logs remain under
`/private/tmp/fourth-observer-dependent-*`; final focused gate logs are under
`/private/tmp/fourth-observer-final-*`. ARM64/Linux CI remains required before
readiness; the local failures are not presented as a pass.

## Lamp check, not yet run

On an authorized lamp, record each exact build and effective switch. Compare
the base and candidate builds with Record enabled on both and matched input,
checking first use, repeated
evaluations, full queue, slow/failed disk, privacy and capture discontinuities.
Measure added evaluation time (target p99 below 100 us and maximum below 1 ms),
startup file-creation time and capture-to-decision tails. Startup file creation
is synchronous and is not covered by the nonblocking submission claim.

Verify 0700/0600 private output, no words/audio/images or participant labels,
explicit loss/rotation health, and no observer output with Off or On. Shutdown
waits at most 500 ms for acknowledgement and does not join a stalled writer.
Missing or censored evidence remains unknown. The existing shared session
reader does not expose the private observer directory.

Only later consenting, labeled and held-out trials can estimate a margin.
Record's immediate admission can replace a baseline or cancel the original
reply; these observations are not a complete On counterfactual. This receipt
shows no acoustic improvement, fitted margin or #9660 goal result.

[Observer contract](../../asker-first-observer.md).
