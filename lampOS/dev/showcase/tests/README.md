# Offline showcase tests

CI runs the showcase pytest suites against a loopback fake lamp. Its level and
music-classification streams use separate elapsed-time deadlines, so a slow send
does not turn a 500 ms classification period into every fifth delayed tick.
Missed deadlines are discarded, without catch-up bursts. Real-time program
thresholds and waits stay unchanged.

On a wait failure, the log includes a bounded, payload-free snapshot of the fake's
last eight seconds of completed sends: counts, age, largest gap and send duration.
Those timings describe the fake sender, not delivery to a program's callbacks or
physical sensors. Local injected-delay controls do not qualify hosted runner
behavior; the hosted tests must pass independently.

The bounded failure report also separates tick wait overshoot, room snapshot
work (including its lock), and preceding expression/light/air sends. These
measurements locate delays in the fake source; they do not establish child
callback delivery or fix scheduling. A controlled 150 ms wait overrun every
third tick reproduces insufficient fresh level samples even after classification
cadence is repaired. The hosted Mac trace places 3.96–4.30 seconds of an eight-second window in wait
overshoot, with snapshot and state-send work at most 0.2 ms per tick. The fake
waits to the same monotonic deadline and checks shutdown before and after the
wait (at most 100 ms requested). On macOS, a private one-shot kqueue timer uses
`NOTE_NSECONDS | NOTE_CRITICAL` to request minimal timer coalescing. Other hosts
retain `time.sleep`. One descriptor exists per active wait and closes on success
or error. Missing, erroneous or unexpected events fail the source; there is no
fallback or event replay. Teardown joins the sensor thread with a two-second
limit, closes the bridge, and fails if the thread remains alive or recorded an
error. The timer's requested duration is not a guarantee of host scheduling.

The native diagnostic [run 48064881916, Mac job 147472189341](https://github.com/autonomous-ai/lampOS/actions/runs/48064881916/job/147472189341)
retains five failing dance cases. Across 43 teardown snapshots, the 129 retained
slow native waits have at most 161.123 ms overshoot and at most 1.058 ms between
native return and restored Python execution. Those are retained slow samples,
not a distribution of all waits. The data locates the large delay before native
return; it does not isolate timer coalescing from kernel/VM scheduling.

The timer flag values and meaning come from Apple's
[sys/event.h](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/event.h)
and [kqueue manual](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/man/man2/kqueue.2).
Minimal coalescing is a fixture candidate, not a demonstrated hosted repair.
Qualification still requires the unchanged hosted matrix: at least 60 fresh
level samples and 14 classifications in eight seconds for dance admission,
with all existing behavioral assertions. Local timing comparisons measure
monotonic time immediately before the wait call through return, minus the
requested interval; first use and repeated calls are reported separately.
Product gates and test deadlines stay unchanged.

Local comparison on Intel macOS 26.6.2 / Python 3.12.10 used 40 alternating
50 ms waits per implementation. `sleep` versus the critical timer: first wait
overshoot 7.118 / 0.105 ms, nearest-rank p95 9.809 / 0.107 ms, maximum
10.032 / 0.179 ms. Total process CPU during the waits was 0.802 / 2.518 ms.
Separate eight-second loopback source windows both retained 80 levels and 16
classifications; maximum level gap was 105.8 / 100.3 ms and aggregate measured
wait overshoot 581.7 / 5.1 ms. Close returned after 100.9 / 92.5 ms. The local
machine did not reproduce the hosted 150 ms overshoot; these numbers measure
the local timer choice and do not qualify hosted ARM macOS 15.

Local validation: `python -m pytest -q -p no:cacheprovider
lampOS/dev/showcase/tests` passed 78 cases in 411.98 s before the final
expiration-count correction. After that correction, the focused
`test_fake_lamp.py test_tick_wait.py` invocation passed all 30 cases, including
one wake for a positive accumulated expiration count and unchanged deadline
discard controls. An independent native probe verified a delayed one-shot with
count 20 is accepted once and closes its descriptor. The full suite was not
rerun after that narrow correction; hosted qualification remains pending.

The kit job installs its pinned bridge Rust toolchain in a fresh job-local
`RUSTUP_HOME`, which later bridge checks inherit. It does not update or reuse
the runner image's partially installed toolchains. This setup gate is separate
from the showcase assertions.
