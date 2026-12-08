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
