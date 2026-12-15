# Tutorial refusal fixture clock

The first attempt of developer-kit run 47976484404 failed on the hosted Mac:
`test_move_does_not_report_success_or_retry_without_completion[dropped]`
expected `ServiceError` but received `Timeout` after its injected 200 ms move
deadline. Its exact checkout was `f173ab4eaf187f7b29be67a748612adbd90ce949`.
The fake body publishes its refusal on a separate thread after a 50 ms sleep.
The old fixture races that publication and delivery against its short deadline.
The original log does not locate which thread or transport stage was delayed.
The historical first attempt remains a failure, regardless of later reruns.

The refusal case now substitutes a paused clock only for the SDK's `time`
reference, only during that call to `lamp.move`, and only on the calling thread.
The standard library clock, fake body, WebSocket transport and SDK background
threads keep real time. The actual tutorial program, SDK move implementation,
refusal delivery and original assertions still run. The injected timeout is
still 0.2 seconds, but the refusal case's logical clock does not advance while
it waits for the expected event. An absent event fails the fixture at the next
owner-thread clock check once five real seconds have elapsed. This guard is a
fixture failure, not a longer product deadline or a latency claim.

A scoped patch restores the SDK's time reference on success or exception.
The silent case keeps its original real 200 ms timeout. Both cases still require
no success output, exactly one `body/mood` request, and a closed connection.
No SDK runtime, version, tutorial program, expected exception or assertion is
changed. This test covers refusal handling; it does not qualify real-world
refusal latency.

## Validation

On Intel macOS with Python 3.12.10:

- The full tutorial suite and two clock controls pass: 36 tests, zero skips.
- Injecting a 350 ms fake-body delay reproduces the old fixture's `Timeout`
  failure. The new fixture passes the same refusal case with that delay;
  this delayed case is also retained in the tutorial suite.
- Suppressing the refusal fails with the real-time fixture guard; it cannot
  silently pass or wait indefinitely at the SDK's clock checkpoints.
- Replacing the refusal with success still fails the unchanged expected-error
  assertion. The probe checks that the SDK time reference is restored after
  both expected and unexpected outcomes.
- Clock controls verify that background threads see real elapsed time and an
  absent refusal reaches the guard. The original assertions and timeout
  assignment are retained; SDK source and version are unchanged.

Run from the repository root with the library's dependencies installed:

```sh
PYTHONPATH=lampOS/dev/python/src python -m pytest -q -p no:cacheprovider \
  lampOS/dev/tutorials/tests
```

Hosted gates and an independent source read remain separate. References: #9748
and the original [failed job](https://github.com/autonomous-ai/lampOS/actions/runs/47976484404/job/147175006179).
