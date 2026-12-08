# Simulator duration tests

The loopback timing test uses the suite's existing `STALL` allowance on every
wall-clock upper bound: two seconds on hosted macOS, zero elsewhere. Lower
bounds and simulated durations are unchanged. This accommodates runner scheduling;
it does not establish device latency or excuse incorrect simulated motion time.

A separate virtual-clock test exercises the actual body playback and speech
handlers without threads or sockets. It requires exact folded stand plus gesture,
subsequent standing gesture, frame-count move and speech durations, their began/over
ordering, and fast-mode zero simulated duration. Missing or doubled waits fail
these checks independently of host scheduling.

The kit's bridge checks install the pinned Rust toolchain in a fresh job-local
`RUSTUP_HOME`. Later steps inherit that path, avoiding partially installed
runner-image components. A toolchain installation failure is separate from
simulator-duration qualification.
