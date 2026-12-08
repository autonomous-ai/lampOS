# Count the step that paints a changed privacy look

The `the_indicator_follows_a_look_written_while_it_shows` fixture changes
the kept look while its fake ring is showing the mute indication. Previously
it waited for `state.look()` to change while also stepping the ring, then
snapshotted the frame count and demanded another frame on the next step.
The watcher could change after the loop condition but before that step,
painting the new look inside the wait. Off correctly writes black only once,
so the extra step produced no frame and the fixture failed.

For #9748, the fixture snapshots the frame count before each fresh step and
waits for `state.said`, which records the look actually painted by that step.
It then checks the same exact frame count, colour and `privacy_shown()`
predicates against the transition step. The watcher is still asynchronous;
its timing relative to the loop condition no longer chooses the wrong count.

The fixture continues renewing authority and physical observations while
waiting. A passive 100 ms watcher wait can outlast the 50 ms physical
observation and legitimately cause a safety blank; stopping those steps
would therefore be an incorrect fixture repair. The real file watcher,
whole-file rename, 2 ms polling and 200 ms deadline remain in use. The deadline
now bounds the observed paint rather than only the separate look read.

This change is inside `#[cfg(test)]`. The runtime prefix of the module and
all original assertion source are byte-identical. Ring suppression of
duplicate Off writes, privacy guards, source freshness, authority and
production polling are unchanged. Tests use memory-only frame sinks and
temporary files/bus fixtures; no physical lamp, light, microphone, playback
or provider is used. They do not measure optical or device latency.

## Evidence

Historical run 47830320614 reported ten frames against eleven expected for
Off; its log does not retain the watcher's exact scheduling. An independent
source-linked probe uses the real `lamp-ring`, `lamp-turn-owner` and
`lamp-ipc` crates at the base source with a memory-only sink. Forcing Off to
paint during the old wait makes the original frame-count predicate fail
(expected exit 101). This proves the ordering mechanism, not the historical
host schedule or full Voice watcher behavior.

Full-crate verification and exact commands are recorded on the PR. Private
evidence is in `/tmp/tests-indicator-order-audit`: the controlled old-order
failure log, `identity.json`, full-crate test logs and lint results. The
earlier passive-wait probe is retained there as a rejected candidate: its
full-crate test produced the safety blank described above. No failed test
was made green by an unchanged-source retry.
