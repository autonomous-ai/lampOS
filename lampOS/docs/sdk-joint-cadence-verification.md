# SDK joint cadence evidence

The two historical developer-kit runs 47829766510 and 47831007095 received
only 7–8 joint samples where the fixtures required at least 9 in one second
or 10 during the 1.2-second movement observation. The historical logs contain
received counts but no sender/delivery timings, so they do not establish which
stage caused the missing samples. They remain first-attempt failures.

Commit `47b89de8d1` already changed the SDK's `FakeBody._joints` publisher from
waiting 80 ms after each emit to an absolute deadline. The current source was
checked against integration head `4a4279679eaecbb48c74e9dc14021c168a344e68` and
the connected repository: the `testing.py` blob is
`6c4c9c34a6b1dbea46cde7760178c456613f165c`. This change adds regression coverage
and diagnostic evidence; it does not introduce or claim another runtime fix.

## What the tests establish

`test_joint_cadence.py` calls the actual shipped `_joints` method with a
controlled clock and emit cost. With 40 ms spent per emit, the exact old method
emits eight times in one logical second and fails the new twelve-sample
assertion. The current method emits twelve and passes. This proves coverage
of the existing send-work correction, not reconstruction of either CI failure.

A separate controlled 150 ms delay on each timed wake still yields only eight
samples with the current method. Absolute deadlines therefore cannot guarantee
the real-time rate under an arbitrarily delayed host. The existing receiving
thresholds, windows and movement assertions stay unchanged. No retry, catch-up
policy, source timing, library bytes or version changes are included.

## Failure diagnostics

The two existing fixtures wrap only their bridge's joint-state emits and their
own callbacks. Failure output includes the measurement window, completed and
failed emit counts, maximum emit duration and send-start gap, callback count
and gap, and first callback relative to the window start. Timings use the same
host's monotonic clock. Up to 256 timing records per stream are retained; no
payloads, poses or user text enter the trace. Exceptions still propagate.

An emit counts as completed only if both its start and successful return fall
inside the observation window. Callbacks include a subscription's kept value
and are recorded before the fixture appends the payload. These are independent
stage observations, not matched packets or proof of end-to-end delivery.
Window sampling and the fixture's list snapshot occur separately. The trace
adds a small amount of work and is not a zero-overhead timing instrument.

## Local checks and limits

On Intel macOS with Python 3.12.10, all seven clock/trace controls pass. Both
existing loopback fixtures pass in 8.71 seconds combined. The exact pre-fix
method fails the send-work regression with eight instead of twelve samples.
An injected 200 ms source interval still fails the unchanged nine-sample
minimum: six callbacks including the kept value, five completed sends, a
201.8 ms maximum send-start gap and a 204.4 ms callback gap in a 1.006-second
window. This is a deliberate negative control, not another product failure or
a claim about the original CI schedule.
The fixture's final-standing wait from the separate earlier repair remains
intact. The unchanged observation windows cover first resting samples and
repeated simulated moves; no physical motion or audio is involved.

Run from the standalone source copy with its `lampOS/dev/python/src` on
`PYTHONPATH`:

```sh
python -m pytest -q -p no:cacheprovider lampOS/dev/python/tests/test_joint_cadence.py
python -m pytest -q -p no:cacheprovider \
  lampOS/dev/python/tests/test_testing.py::test_the_simulated_body_says_its_joints_12_times_a_second_following_a_move \
  lampOS/dev/python/tests/test_lm_0150.py::test_the_simulated_body_moves_its_joints_as_it_plays
```

Hosted ARM macOS measurement and attribution of the original failures remain
pending. The separate #9801 showcase timer candidate is not part of this change.
