# Optional acoustic diagnostic (#9284)

> **Qualification hold — 2026-12-01 19:02 +07.** The old detector pinned below has
> a confirmed delayed-echo false answer: 2161.75 ms for no new answer in a frozen
> reviewer control. See #9283 comment 7310195749. Its historical fixture table is
> not current field qualification. Do not use this pin for KR3 or architecture
> acceptance. Replacement 3290b1c37 is under independent re-read; it has not been
> installed in this host kit. Keep the existing proxy headline. The diagnostic
> output now carries this hold explicitly; prior host fixture checks do not
> resolve the known detector failure.

The existing scorecard headline and `latency_s` remain the playback-process-end
to journal speaker-handoff proxy. This opt-in adds a separate column labelled
**acoustic, qualification held (delayed-echo false positive), not room-validated**. It cannot qualify the architecture
gates or KR3 headline. No pinned lamp script, switch guard or restoration rule changes.

The detector and capture/report adapter are copied unchanged from draft #9283,
commit a58b31ce2fb37ed1cc12c0776f09ea5ba6349715. See ACOUSTIC_UPSTREAM.md for
fixture limits: 184/192 positive mixtures measured, 0/192 echo-only controls
accepted, and worst quiet interval error 460 ms. Those errors are not a room
confidence interval or a guaranteed field error bound. No live room result exists.

## Operator command

The existing command works unchanged without the diagnostic. To opt in during the
already authorized empty-room night run, use the isolated numerical environment:

```sh
cd ~/lamp-tools/experience-eval
python3 -B interleave.py --pairs 2 --core-loop-pair --diagnostic-blocks \
  --acoustic-python ~/lamp-research/tests-8907-independent-20261201/venv/bin/python \
  --execute --empty-room --mic-device INPUT_INDEX
```

Omit `--execute` for a plan with no device, microphone, rendering or dependency I/O.
The chosen environment has NumPy 2.5.5 and SciPy 1.18.1; its eight detector/protocol
tests pass here. Builder #2's full synthetic qualification used NumPy 2.4.6/SciPy
1.18.0. That qualification was not rerun with synthesized speech here. The live
capture/answer-judge environment has no SciPy and is unchanged. Dependency checks
run before any arm transition. If unavailable, the opt-in execution refuses.

The automatic interleave text includes the separate per-turn and per-arm table,
with signed overlaps, measured/unknown/excluded counts, and descriptive p50/p90.
To print the acoustic table alone from saved numeric results:

```sh
python3 acoustic_report.py results/interleaved-SESSION.json > interleave-acoustic.tsv
```

That standalone upstream formatter does not print the qualification banner: keep
this label with the table: **acoustic, qualification held (delayed-echo false positive), not room-validated**. No
population 95% CI is inferred from turns in one night. Historical reports have
blank acoustic cells. There is no retained microphone waveform to reconstruct.

## Integration and limits

Playback adds only a RAM reference to the synthetic text, actual voice and measured
play interval; no rendering, detection or network I/O is added to input handling.
The target is zero additional blocking I/O during scene playback. Correctness
judging and acoustic analysis both run after capture stops and restoration.
A separate process re-renders the known synthetic ask and analyzes a bounded mic
slice. Worker waits are capped at 45 seconds per turn within a 300-second scheduling
budget per block, plus payload/setup and bounded cleanup overhead. A timeout
kills the worker process group. Remaining turns become unknown. Detector failures
are fixed count labels, not exception text. This can add about five minutes plus setup/cleanup overhead of
post-capture time per block; it does not lengthen recorded scene windows.

Windows require healthy full-phase journal capture and clock mapping, one direct
owned request, one answer verdict, unique play/request identities and a unique raw first-answer-audio emit and piece 1 completion. Repeated raw
start/heard/first-audio lifecycles are refused (exact duplicate observations are
deduplicated). The producer numbers its first piece 1, and emits the piece log
after its packet loop; the separate first-answer-audio event anchors the search. Competing request intervals begin at their raw first-audio event; missing onset
evidence widens exclusion to observed input time, or an unknown earlier start if
input evidence is also missing. Piece completion is never treated as onset.
Other plays, request audio, controls, schedule or action activity
in the analysis region exclude a turn. The window selects only the search region;
both reported boundaries still come from mic samples. A/B/C are eligible. E remains
unknown because the preceding reminder phase leaves other sound sources unverified.
B's bare call is unscored; only its distinct scored question can be measured.
A preserved voice-origin reminder offer or turn makes all subsequent windows
unknown for that run, including A/B/C. Absence of a sanitized control message
is not proof of acoustic silence; real room/source validation remains pending.

The upstream slice adapter requires half-sample continuity, stricter than the
existing recorder's 20 ms check. A capture gap or a short/nonmatching reference
stays unknown. Selection may therefore bias accepted latency distributions:
coverage must accompany quantiles. Room silence and source exclusivity still need
validation during an authorized run; software attribution is not room validation.

Real PCM travels only through RAM and a local worker pipe. Only the synthetic
reference is rendered to a temporary file. Worker core dumps are disabled; the worker clears
its PCM bytearrays on completion and process termination releases its other arrays.
The existing recorder clear remains in the runner's finally path. Synthetic text,
voice, mic samples and references do not enter the retained acoustic result.

Mocked host tests cover refusal, attribution, clock/PID conflicts, cleanup ordering,
bounded timeout handling, unchanged proxy/gates and snapshot forwarding. The real
DSP is also exercised through the binary worker protocol using numeric synthetic
signals with rendering mocked. No microphone, Mac speaker playback, lamp SSH,
install or promote was performed for this integration.
