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
cadence is repaired. The hosted Mac trace sums 3.96–4.30 seconds of wait overshoot in an eight-second
window (overlapping deadline corrections mean this is not wall time lost), with snapshot and state-send work at most 0.2 ms per tick. The fake
now sleeps to the same monotonic deadline and checks shutdown before and after
the wait (at most 100 ms requested). It does not replay missed samples. Hosted
qualification of this wait change is pending; product gates and test deadlines
stay unchanged.

The kit job installs its pinned bridge Rust toolchain in a fresh job-local
`RUSTUP_HOME`, which later bridge checks inherit. It does not update or reuse
the runner image's partially installed toolchains. This setup gate is separate
from the showcase assertions.


### Temporary hosted wait diagnostic (#9801)

This diagnostic branch adds an opt-in `host_wait_probe` workflow-dispatch input.
Only the macOS job compiles `_host_wait_probe.c` with its exact Python headers and
uses it for the fake lamp's positive tick waits. Default runs still use Python's
sleep. Deadlines, discarded overdue ticks, sample rates and assertions stay the
same. Nothing changes scheduling policy or sends audio to a device.

The bounded trace separates release-to-native, native sleep overshoot and
interpreter-lock restoration. The native interval includes timer, scheduling
and VM delays; the restoration interval includes both lock waiting and OS
scheduling. Neither identifies a particular cause by itself. CPU deltas and
requested QoS are supporting evidence only. Wait errors are not retried.
The extension changes the wait implementation and adds measurement overhead:
a pass does not establish a repair, and the original symptom must reproduce
before using these intervals to localize it. This branch is diagnostic, not a
proposal to ship a native extension in the kit. No device qualification.
