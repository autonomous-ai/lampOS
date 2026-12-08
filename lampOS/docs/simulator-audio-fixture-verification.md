# Simulator page-audio fixture verification

For #9748, 8 December 2026, based on `4a4279679`. The frozen census contains
three simulator microphone/page-audio failed runs: 47853954074, 47942247684 and
48048502516. The page test received one sound block instead of two. The separate
late-subscriber test returned no message from its one `recv(80 ms)` call.
The logs do not establish a shared cause or the actual enqueue/tick chronology.

## Controlled route and production boundary

The page routing fixture now sends its original single frame containing two
640-byte sound blocks through an actual private Unix stream, the shared ingress
handler, actual Feed, shared microphone tick and a real typed bus subscriber.
Readiness follows socket bind/chmod, speaker subscription and connection acceptance.
A bounded acknowledgment confirms both admissions before logical time advances.
The original count, format, socket mode and speaker-output assertions are retained.
An additional distinct-block route checks ordering and complete payloads.

The same logical clock supplies ingress timestamps, freshness checks and publisher
subscriber discovery. Ticks at 0/20 ms must each deliver one datagram, with no drops
or removals, contiguous audio and bus sequences, and exactly two received messages.
Each receive completes before the next tick. The frame is never resent. Speaker
input is exactly one zero block and one nonzero block through the actual typed bus
and shared forwarding handler. After both are processed, connection EOF permits
checking the complete output: exactly one nonzero frame, without repeated sends.

Production uses the extracted bind, ingress, publisher, tick and speaker-forwarding
functions with the same real `Instant::now` calls and no admission observer work.
Its accept, retry, receive and sleep loops remain. The tick samples freshness before
consumption and scheduling time after publication/error logging. The existing bus
constructor already delegates to the same cadence-clock constructor with
`Instant::now`; no bus implementation changes.

The 200 ms inclusive freshness limit, ten-block oldest-drop queue, 20 ms period,
2 ms subscriber discovery interval, page's 200 ms ahead cap and strict reset at
`now > due + 120 ms` are unchanged. No deadline is extended and no missed input is
replaced or retried. Short stalls can still produce catch-up iterations.

One scoped ingress worker belongs to each controlled route. Socket reads/writes
and channel receives use three-second liveness watchdogs; normal write-half closure
ends ingress and releases its source before joining. Logical time, rather than
these real watchdogs, determines audio freshness. The fixture starts no permanent
simulator workers and exercises no native capture or playback.

## Retained checks and negative routes

All 40 original assertion macro invocations remain (compared after whitespace
normalization); additional assertions verify payloads, sequences and transport
outcomes. The earlier candidate's unrelated queue/stream test rewrites and page
capacity assertion change were not adopted. The original real stream test and
`a_reader_that_subscribes_after_the_start_has_a_block_within_80_ms` are byte-identical.
They still call production `start` and retain their original predicates/timeouts.
Their permanent workers end with the test process; local validation invokes each
in its own process, without retries or ignored tests.

Negative routes use the same socket ingress and tick: consumption at 190/210 ms
must yield the first sound then silence; consumption starting at 201 ms must yield
only silence. These distinguish stale discard from transport loss. Other focused
checks retain queue overflow and source release, and add exact 200 ms versus
200 ms + 1 ns freshness, the strict cadence-reset edge, separate pre/post-publication
time samples, and a late subscriber discovered at the next logical 20 ms tick.

An earlier exact-source witness reproduces one sound under the 190/210 ms schedule.
That demonstrates the old fixture's scheduling dependency, not the actual CI cause.
Its original two-block expectation fails under that schedule without transport loss.

## Local validation

On macOS with Rust 1.96.0, all commands ran from `lampOS/`, with Cargo jobs
limited to four, numeric thread pools to two, nice 19 and an SSD target directory:

```sh
cargo test --locked --offline -q -p lamp-sim --lib --no-run
cargo fmt -p lamp-sim --check
cargo clippy --locked --offline -q -p lamp-sim --all-targets --message-format=short -- -D warnings
cargo test --locked --offline -q -p lamp-sim --lib page_audio:: -- --test-threads=2
cargo test --locked --offline -q -p lamp-sim --lib mic_feed:: -- --test-threads=2 \
  --skip a_reader_that_subscribes_after_the_start_has_a_block_within_80_ms \
  --skip the_stream_runs_from_the_start_at_20_ms_with_silence_then_a_sources_sound
cargo test --locked --offline -q -p lamp-sim --lib \
  mic_feed::tests::a_reader_that_subscribes_after_the_start_has_a_block_within_80_ms \
  -- --exact --test-threads=1
cargo test --locked --offline -q -p lamp-sim --lib \
  mic_feed::tests::the_stream_runs_from_the_start_at_20_ms_with_silence_then_a_sources_sound \
  -- --exact --test-threads=1
```

Compile, formatting and strict clippy passed. The selected runs passed 8 page
cases, 8 other microphone cases, the one-shot 80 ms case and the real stream
case: 18 total, no failures or ignored cases. The two explicit exclusions from
the grouped command were both run separately, once, to isolate their permanent
workers. Their whole-test durations (0.60/0.59 s) include setup and are not
measurements of subscriber latency.

Two independent mutations in a separate source-only copy failed as expected:
removing freshness rejection breaks the 190/210 ms socket route; removing zero
suppression breaks the original speaker-output assertion. Both exit 101 at an
assertion, not during compilation. The integrated repository sources were not
mutated for those controls. `git diff --check` also passed.

## Verification limits

Evidence, commands and results are retained under `/tmp/tests-sim-routing-fixture`.
The full simulator crate is compiled locally; selected synthetic module tests run
without selecting native audio, device or external-process integration tests.
Formatting and strict clippy cover the simulator package. Hosted Linux/ARM64 gates
and an independent source read remain separate from local evidence.

Logical success is not host latency qualification. Real datagram receive intervals
can be longer than logical tick intervals; those observations are not presented as
20 ms wall-clock delivery. The unchanged 80 ms gate may still fail on a starved host
and must remain visible. No physical lamp, microphone capture, playback, provider
call, deployed behavior or end-to-end latency has been qualified here. Historical
first-attempt failures remain counted.
