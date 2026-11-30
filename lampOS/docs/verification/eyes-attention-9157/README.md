# Attention ROW procedure (#9157)

This is a procedure, not a result. Fourth has no lamp. First assigned the
pose/two-person scenes and CPU/NPU/latency measurements to the planned
lamp-dbda session at 10:00 GMT+7 on 1 December 2026, with the same two
consenting people as #9134's seat swaps. Host scene coverage is synthetic;
no recordings containing a person are kept. The earlier numeric mouth
observations are supplemental projection evidence only.

## Pin the artifact and baseline

First, as the authorized lamp holder, uses the PR's exact-head green ARM64
artifact and records its run URL, tested tree/head, archive SHA-256 and
`lamp-eyes` binary SHA-256. Compare those to the artifact manifest before
the row. Record the lamp's currently installed build and effective switches.
The source files are independently fingerprinted in `source-sha256.json`;
the PR records which artifact contains that source. No locally unrecorded
rebuild stands in for the pinned artifact.

Keep the existing detector, recognizer, mouth/mesh and look-on-change
configuration identical between off and on. Record their effective values,
camera mode, scene duration and process placement. The attention switch must
not add an inference model or silently enable mouth/gaze analysis. If a
prerequisite is off or cannot measure a face, record unknown and leave that
accuracy cell unmeasured. First's device procedure governs installation and
put-back; this document authorizes no device action by Fourth.

Observe the local topic in memory, reduce it immediately to anonymous scene
counts and relative latency distributions, and discard individual samples.
Do not retain frames, audio, landmarks, boxes, embeddings, names, persistent
identifiers, raw topic payloads or person-level tracks. The public receipt
uses scene labels and counts only. A and B below are consenting test roles,
not recorded identities. Use existing consenting enrollment; any enrollment
or destructive forget case needs its separately agreed disposable record.

## Scene checks

Run each stationary scene twice for 30 seconds after its settling period,
first with `LAMP_EYES_ATTENTION` off, then on. Include a fresh eyes process
and repeated use in the authorized row. Off must have no attention publisher
from that process. A leftover value from an older publisher must expire and
must not become a new process's evidence.

1. Empty desk. An actual detector look gives observed-empty. A closed camera
   or unavailable/skipped look gives unknown. Neither state is heartbeated
   into a fresh observation. Missing/expired also means unknown to the world.
2. One person facing the lamp, first silent and then speaking; then visibly
   turned away, silent and speaking. Record operator-labelled face presence,
   head direction and mouth motion separately. Count true/false/unknown and
   errors for each. Mouth motion does not establish speech or address, and a
   clearly turned face with insufficient marks must remain unknown rather
   than an invented negative. Do not drop unknowns from the denominator.
3. Two people facing each other. Alternate the speaker, then have one turn
   toward the lamp while the other continues talking. Repeat with their
   positions exchanged. Inspect per-track attribution in memory: one face's
   mouth/facing/known verdict must not be copied to the other. Report each
   scene's correct, wrong and unknown counts, not an aggregate that hides a
   failing scene. This is evidence for #9154, not proof of `talking_to` alone.
4. During #9134's seat swaps, inspect attention too: a full-bar result may
   mark only its own continuously present passing track known. A miss,
   missing track, camera generation change or forget drops the evidence;
   held names and follows links do not transfer it. `known:false` includes
   an unchecked face. A fresh match belongs to its own capture and may be
   remembered by this projection for less than 2.5 seconds at later capture.
5. With First's approved fault method, privacy-close/reopen during a slow
   look, camera restart/reconfiguration and unreadable input. No result
   from the old camera grant may appear as available after reopening. The
   close/failure clears before a potentially blocking camera stop. A stalled
   process can delay that clear, but cannot extend an old capture's 2-second
   lifespan. Tick/presence refresh must not advance the payload sequence.

The implementation preserves the existing pose/mouth classifier; these cells
measure its limits rather than assume accuracy from the unit tests. Record
misses, unknowns and track swaps honestly. Any wrong-track known attribution,
private field, refreshed stale capture or obsolete-grant result is a HOLD.
Unexpected user-visible behavior is also a HOLD. Stop the attention trial
and restore its previous off setting; do not retune thresholds during a
comparison and call the changed run the same row.

## Cost and latency

For empty, one-face and two-face workloads, compare three matched off/on
intervals of at least 60 seconds, with the same other workload. Include
first use and warmed repetition. Read process CPU user/system time over a
monotonic elapsed interval and report the delta as CPU seconds and percentage
of one core. Capture the same existing inference call counts/time and the
board's available NPU utilization/time counters in both arms. The source
adds zero model calls; that is not a measured NPU result. If the board exposes
no trustworthy counter, mark NPU cost unmeasured and leave that acceptance
item open. Record temperature/frequency/throttling and competing workload so
a quieter run cannot masquerade as a speed improvement.

Timing boundaries, measured on the same monotonic clock:

- Captured frame to successful attention publication, with first, median,
  p95, maximum and count. Successful available values must be younger than
  2 seconds at publication; late/future/zero/repeated captures are unknown.
- Completed detector/mouth/recognition result through projection and
  encoding, then separately including local publication. The initial host
  target is under 1 ms added per look for up to 16 faces, including the bus;
  the host synchronous publication tail missed it. Report the actual
  device distributions for both boundaries, including maxima, and retain
  that open cost/latency limitation until the holder evaluates the result.
- Evidence loss/privacy observation to unavailable publication, plus the
  world's observation of that loss. Positive values use 500 ms slots;
  loss bypasses that throttle. Measure the actual delay, including slow
  dependencies, instead of calling an interval a measured latency.
- Capture to the world's derived facing/talking-to state, if #9154's exact
  paired artifact is present. Otherwise mark this end-to-end cell unrun.

Keep capture age distinct from publication cadence. A receiver may retain an
observation only until its capture-bound expiry and must validate source,
publisher boot, declaration and shape. A track string alone is not a join
key across topics, processes or boots.

## Receipt

Post the head/artifact/config pins, scene/repetition counts, true/false/unknown
and wrong-track totals, first/repeated latency distributions with boundaries,
off/on CPU and NPU measurements, thermal conditions, faults/unrun cells,
put-back result and First's verdict. Retain only these aggregates. State that
the change remains off unless the designated owner explicitly enables it
after the required reads and ROW. No source-only check is a device pass.

The [host receipt](host-evidence.md) records synthetic coverage, commands,
component cost boundaries and inherited native/portability limitations.
