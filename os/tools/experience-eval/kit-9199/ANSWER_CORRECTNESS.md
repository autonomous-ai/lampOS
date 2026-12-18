# Local answer correctness

Issue #9199 adds an optional empty-room night check to the scene kit. The operator
must ensure nobody is in the room throughout capture. It is not a real-use
recorder. The program refuses daytime starts, missing empty-room confirmation,
missing explicit microphone selection, and real-use mode before contacting the lamp.

Prepare/check without opening a microphone:

```sh
.venv-answer/bin/python -I answer_capture.py --check
.venv-answer/bin/python -B -m unittest -v test_answer_judge test_answer_capture test_recording test_score
```

The local model is already downloaded under `models/faster-whisper-base.en`;
its source revision and checksums are in `repairs/answer-correctness-20261201/model-manifest.json`.
Runtime uses local-files-only and offline environment settings. Dependencies are
pinned in `answer-requirements.txt`. No transcription service or cloud judge is used.
The implementation uses [sounddevice's timestamped input callback](https://python-sounddevice.readthedocs.io/en/latest/api/streams.html)
and [faster-whisper's local CPU decoder](https://github.com/SYSTRAN/faster-whisper).

For an authorized first run, at night with the room kept empty, select the input
index with `.venv-answer/bin/python -m sounddevice`, then run:

```sh
./run.sh --label correctness-first-night --no-day-zone --judge-answers --empty-room --mic-device INPUT_INDEX
```

This command opens the microphone and invokes the existing device runner; it has
not been executed during development. `--no-day-zone` preserves the shipped
nighttime behavior. Keep the room inaccessible to people during the run; Ctrl-C
aborts and clears the recording. The software cannot establish room occupancy.

Samples stay in bounded process memory (90 minutes / 172.8 MB at 16 kHz mono
PCM16). Microphone startup completes before the warmup; transcription runs only
after playback and device restoration, so decoding cannot stretch C's follow-up
window. The capture callback only copies one block and records its ADC timestamp;
there is no inference, network or file I/O in the callback. Input discontinuity,
clock jumps and exhausted capture capacity invalidate correctness coverage.

### Microphone clock mapping (1 Dec 2026 repair)

The recorder requests **320 frames / 20 ms** per callback at 16 kHz. The prior
`blocksize=0` produced 15-frame callbacks on the tested iMac (about 1,067 per
second). A 20 ms block reduces the requested callback rate to 50 per second;
it can add host buffering, so this is not an acoustic latency improvement claim.
Readiness still requires a successfully captured block within five seconds.
Calibration has no deliberate sleep; the target is readiness within 200 ms on
this Mac, still awaiting a live check of the revised recorder.

Before starting capture, five bracketed `stream.time` reads in the main thread
calibrate PortAudio time to `time.monotonic()`. At least three reads must have
half-spans at most 5 ms. The median offset and every retained read's deviation
plus half-span must fit 5 ms. The anchor stays fixed; it is checked again after
each recorded utterance and at stop, before any answer scoring. No PortAudio
API is called from inside its callback.

Each callback pairs a wall-clock read with monotonic reads before and after it.
ADC timestamps map through the calibrated monotonic anchor and this paired wall
offset. Python callback delivery delay therefore does not move the samples'
timestamps. Gradual wall-clock slewing is tracked by each new wall/monotonic
pair; an abrupt offset step is not silently re-anchored. The **20 ms capture
clock budget remains unchanged**: calibration drift plus its read bounds and
the largest callback wall-pair bound must fit it; adjacent wall-offset changes
include both paired-read bounds and stream uncertainty. Invalid/nonfinite
timestamps, large wall/stream steps and the existing ADC discontinuity checks
still invalidate capture. The separate SSH clock limit remains 100 ms.

New answer results include `answer_correctness.capture_clock`: the fixed method
and budget, block size, validity, calibration/callback counts, largest measured
mapping and paired-read bounds, wall steps/slew and callback delivery delay.
Only numbers and fixed labels are retained. The existing extraction margin
continues to reserve 20 ms for capture timing, in addition to its 250 ms guard
and SSH uncertainty. These checks are a bounded clock-mapping policy, not
independent acoustic timestamp calibration. Stream mapping is verified at the
listed checkpoints, not continuously by a background worker. The optional
acoustic diagnostic retains its strict sample-continuity checks and existing
unqualified status; wall slewing can make a slice fail those checks.

Evidence supplied by the lead: `~/lamp-research/capture-clock-probe-1201/probe-2322.json`,
SHA-256 `1dd9f757afa00e5aca7dbc335dd8ffc2b29c9a34e3344726adc574031e227cf1`.
The intended 60-second probe stopped at its 50,000-callback cap after **47.129 s**.
All three `say` events completed. It recorded no status flags and no callback
offset deviations above 20 ms; maximum absolute deviation was **1.333 ms**,
maximum ADC gap **2.704 ms**, and the largest independent stream-read half-span
was **0.0551 ms**. Wall-minus-monotonic drift reached **1.297 ms**. This run did
not reproduce the capture failure or prove its cause. Callback scheduling delay
under the full evaluator workload remains the working hypothesis; the revised
recorder still requires the lead's loaded smoke and night run.

Offline checks for this repair:

```sh
.venv-answer/bin/python -B -m unittest -v test_capture_clock test_answer_capture test_recording test_clock_sync test_interleave test_core_loop_interleave test_new_arm_interleave test_cpu_recording test_diagnostics test_acoustic_host
```

The injected-delay regression keeps ADC timestamps unchanged under 50 ms of
callback delay; actual wall and stream steps still fail closed. It is synthetic
evidence, not an observed before/after latency result. The implementation uses
[PortAudio's shared timestamp time base](https://portaudio.com/docs/v19-doxydocs/structPaStreamCallbackTimeInfo.html)
and [sounddevice's stream clock](https://python-sounddevice.readthedocs.io/en/0.5.3/api/streams.html#sounddevice.Stream.time).

Audio and transcript content is never written to results, logs or temporary files.
The optional decoder is a local worker with core dumps disabled. It receives one
bounded PCM clip via a pipe, returns only fixed verdicts/counts/times, and exits
after scoring. The recorder is stopped and its buffers overwritten on normal
completion and exceptions. OS memory management is outside this application.

Attribution uses the corrected scorer's process epoch and first request. A clip
must have complete microphone coverage and must not intersect a synthetic prompt,
another request's speaker pieces, or an unverified reminder context. Such clips
stay unknown. Journal speaker handoff is not acoustic onset: the 250 ms margins
are conservative extraction guards, not measured hardware accuracy. No microphone
latency value is claimed by this stage.

The deterministic judge checks complete answer forms against synthetic truths in
`scenes.py`; it does not search for a correct word anywhere in a response. Unknown
language, low ASR confidence, contradictions and unsupported semantic forms are
not silently passed. A/B/C have explicit truths. E0/E4 need verified reminder
context, E1 requires the room-talk scene, and E5 requires human truth; missing
context stays unknown. This deliberately does not claim universal semantic judging.

The first night must qualify real microphone coverage and the lamp's voice. Offline
synthetic file tests exercise decoding and judging only; they do not establish
acoustic accuracy. Saved answer rows carry `qualification: first_night_required`.

New played-run journals also use a closed count/time grammar. Unexpected log
messages and SSH diagnostics are counted as unmatched and never retained; even
recognized verdict explanations and memory-scope diagnostics become fixed codes.
The follower stops before restoration and decoding. This intentionally supplies
no inferred implicit-diagnostic coverage for the headline score.

Clock uncertainty is the initial half round trip plus the final half round trip,
observed start/end offset drift, and 1 ms rounding allowance. It is saved with the
play metadata and propagated into request ownership and extraction margins.
Capture is refused for an unverified or >100 ms initial clock estimate, and is
invalidated for >100 ms end drift or end error. Microphone capture stops at 07:00.
A single deadline bounds decoder pipe writes and reads, including partial replies;
a stalled worker is terminated and the in-memory capture is cleared.

## Hourly score and alternating blocks

For the 1 December architecture gate, see [ARCHITECTURE_EVAL.md](ARCHITECTURE_EVAL.md).
Its strict quality/local-latency rules and explicit inconclusive state take
precedence over the older point-estimate keep rules below. Two pairs in one
night do not supply independent population 95% intervals.

`bad_moments.py` reports all eight hill-climb rows, with observed counts,
deduplicated known counts, and unresolved assessments. One categorical bad moment
per utterance is assigned once, in the documented row priority. A late answer
(first sound more than 5.0 s after the question ends) is one such moment; the full
seconds past 1.5 s are reported apart as late_seconds_past_1_5 and never add to
the total (#9784): 2.49 s gives zero, 2.50 s one. Exposure is
the measured scene-play phase, including its gaps; warmup, preparation and
post-run decoding are excluded. Overlap seen only in warmup is diagnostic and
must not enter an exposure it precedes.

Missing reminder association, false-wake truth and required-repeat observations
remain unknown. Approximate implicit diagnostics cannot fill them. A closed
`measured_bad_moments` contract is documented in the module for future verified
observations; coverage must never be asserted without evidence. The full rate stays unavailable until applicable measurements are complete.
The 100x comparison additionally requires qualified answer correctness. Zero-event arms require more exposure; no
infinite improvement is invented. Direct-answer rate loss over five percentage
points or A/C/E p50 growth over 0.2 s blocks keeping a configuration.

```sh
python3 -B interleave.py                       # plan only; no device or microphone
python3 -B interleave.py --pairs 2 --execute --empty-room --mic-device INPUT_INDEX
```

The second command performs baseline/new/baseline/new blocks in one empty-room
night, remeasuring the installed baseline each time. The new arm uses
`../core-loop-ab-1201/lamp-core-loop.sh arm R`. Both use the same scene order,
voices, pauses and installed wake model, with no daytime-zone override. Baseline
is **not** the integration script's arm A. It removes only that script's named
runtime overrides, returns to installed programs, and preserves the integration
binaries and evidence. Verification refuses additional runtime voice/policy/skills
or wake overrides; it does not silently delete somebody else's configuration.
Every block is verified before playback, and a failure ends the session. The
final transition returns to the installed baseline. This path was verified with
mocked transitions only, never executed on the lamp.

Comparison JSON and a text table are saved under a unique `results/interleaved-*`
name. Each row appears beside both arms' counts and exposure, followed by the
ratio and one-line verdict. Partial sessions retain their completed blocks and
cannot claim success. First-night qualification and authoritative coverage for
the remaining rows are still required before a 100x result can be established.

## Separate diagnostic blocks (#9199, 1 December)

For tonight, after choosing the input index and qualifying first-night capture:

```sh
cd ~/lamp-tools/experience-eval
python3 -B interleave.py --pairs 2 --execute --empty-room --mic-device INPUT_INDEX --diagnostic-blocks
```

`INPUT_INDEX` must be replaced by the operator's PortAudio input index; it is not
guessed. To inspect the plan without contacting the lamp or opening a microphone:

```sh
python3 -B interleave.py --pairs 2 --diagnostic-blocks
python3 -B diagnostics.py
```

The flag adds a separate diagnostic process after each unchanged A–E run, while
the same arm is still active. It writes `results/diagnostics-ab-*.json`, `.txt`,
`.journal` and a fixed-operation `.log`. It does not open a microphone. The
existing scene prompts, timings and scores are unchanged. Each diagnostic has
its own exposure denominator; those minutes and counts never silently enter
the A–E headline rate. A failed diagnostic ends the interleave and restores the
installed baseline; completed scene evidence and partial diagnostic evidence
are kept.

The no-call block starts after a 25-second separation, plays 120 seconds of the
existing synthetic hiking dialogue without the lamp's name, then observes five
seconds of tail. Every accepted `pai-name: heard its name` event emitted inside
that exposure is a false detector wake. Candidates, suppressed detections,
stop-word events and summary counters are excluded. Acceptance proves a local
detector/publication attempt, not bus delivery or voice admission. Events within
clock uncertainty of a boundary stay unknown. A follower disconnect, service
restart or clock failure invalidates zero-event coverage.

The repeat block uses the first five A calls, with the same voice for each call
and its repeats. It issues a repeat when that attempt has no attributable
speaker handoff by **eight seconds after Mac playback ends**, capped at two
repeats per original call. All actual issued repeats and exhausted calls are
counted. A held verdict does not count as an answer; audio from an earlier
request cannot answer the later attempt. There is no ASR in this decision path.
Speaker handoff is an onset proxy, not an acoustic measurement. Near-boundary
timing, missing attribution or timely speech discovered after the decision stay
unknown, without erasing a repeat the driver already issued. Final clock
uncertainty is re-applied to those frozen decisions. Repeat polling is bounded
to 100 ms; actual command dispatch/playback latency awaits the first live run.

The reminder block creates one eight-second timer, plays 20 seconds of room
talk, then observes at least 15 seconds of pause and continues through the
125-second missing-turn deadline plus two seconds of capture margin. It stores only the returned numeric
identity and due time, and cancels only that exact newly committed timer. The
driver refuses to start with pre-existing pending items. Each played utterance
is checkpointed as times, word count and completion status; no words are saved.

**Reminder timing uses #9207 when its evidence is present.** The follower reads
journald JSON and retains only validated messages plus timestamp, process ID and
boot ID. It joins the new schedule due and voice turn records on
`(boot, store, id, delivery, due_unix_ms)`, with attempts kept distinct. The due
grammar at `de022871a396a49e148feb1ee935e49df79b87de` uses `found_unix_ms`
and `why=new|next|start`; the earlier `published_unix_ms` grammar remains unknown.
Repeated `start` lines for the same due time are one occurrence. A `next` line
advances a held repeat to another due time under the same ID and delivery.
Each turn belongs to the latest due record found at or before its start, using
its end when start is `none`. Equal-time conflicts remain unknown. The store ID survives
a reboot; it is not used as a substitute for boot identity. Old journals without
this provenance remain unknown. Legacy consumer debug lines can coexist with
new timing lines but never provide timing proof. Malformed timing records become
fixed invalid markers, so dropping their words cannot fabricate a missed reminder.
Other voice records retain only a fixed continuity observation and metadata;
unusable timestamps invalidate capture completeness, including on offline rescore.

Every settled attempt contributes its first-audio-to-settlement interval to the
overlap check. `said` supplies delivery timing; `rung`, `replaced` and `dropped`
do not mean the reminder's words were delivered. A replaced or dropped attempt
followed by a same-key `said` retry can resolve the occurrence; earlier overlap
is retained. Duplicate identical records count once; conflicting records,
unmatched identities, changed boot/store and uncertain boundaries stay unknown.
A legacy too-late drop lacks the store key and cannot be silently attached.

The main scene D records the timer's returned numeric identity and the end of
its final synthetic room line, without changing its prompts or waits. This
explicit room-talk end defines its pause, as the dedicated block records its
own pause. The scorer compares speech start to the later of that pause and the
reminder's due time (bad when more than 10 seconds late), and checks interval
overlap against every synthetic playback. Definite lateness remains a known bad
moment even when overlap is uncertain; the unresolved part still lacks coverage.
These are speaker/settlement proxies, not measured acoustic sample boundaries.
Both paths use the same pure scorer. New result files retain `reminder_context`
for reproducible offline rescoring; they never attach a nearby generic speech
piece to a reminder.

A due line with no settled turn is pending until the bounded observation is
complete. The bound is **first found time + 120 seconds + 5 seconds margin**.
Repeated startup observations do not reset it. Startup-only history and an
occurrence superseded by a repeat cannot prove a miss by voice continuity alone.
The 120-second Policy hold comes from
`77ca969ffb:lampOS/crates/voice/src/reminder_waits.rs`,
`POLICY_WAITS_AT_MOST_US = 120_000_000`; `for_skill_held` applies it before
admission at the next quiet second. The five seconds is an explicit evaluation
margin, not another product constant. This is the agreed missed-reminder scoring
budget, not proof that every word must acoustically complete within that time.

A miss needs complete journal observation and same-boot/same-process continuity
through the deadline, including clock uncertainty. Before/after read-only probes
compare `MainPID` and `ExecMainStartTimestampMonotonic`; a restarted process
cannot qualify by reusing a PID. They also verify the running voice hash and
local Git ancestry from #9207's timing commit, so an older voice cannot turn a
missing log format into a miss. Integration voice additionally requires the
matching build receipt and installed base. Missing metadata, probe failures,
unknown source ancestry, or a window past capture end leaves the miss unknown.
A fully observed no-turn occurrence becomes `missed: true`, one bad moment,
without fabricated speech or latency values. Settled non-said attempts retain
their retry/hold uncertainty if no successful delivery follows.

The row closes automatically on fully matched evidence; the missed-turn case
also requires the continuity proof. No manual “instrumented” switch is used.
Older runs remain unknown, and matched diagnostic exposures do not confer
coverage on the separate A–E run. First's Track P controls installation on both
arms; these local changes do not install or restart anything.

These additions do not by themselves qualify a full eight-row rate or a 100x
comparison. Existing answer-correctness qualification and unmatched scene
opportunities still apply. Local validation uses mocked clocks, playback,
journals and transitions; no live lamp, microphone or Mac playback was used.

## Build equality gate for tonight

The interleave command above is unchanged. Execution now requires a local
`../core-loop-ab-1201/build-manifest.json` receipt. A missing or invalid receipt
refuses playback; plan mode does not read it or contact the lamp.

The build owner writes this receipt from the completed ARM64 artifact directory
and its clean source checkout, before installing the artifacts on dbda:

```sh
python3 -B build_guard.py \
  --source /path/to/clean/first-core-loop-int-1201-checkout \
  --binaries /path/to/completed/arm64-artifacts \
  --base-sequence 17097 \
  --base-commit f6d4899940435e7ead323399007c79089d54d39d
```

The artifact directory must directly contain `pai-voice`, `pai-policy`,
`pai-skills` and `pai-world` from the same completed integration build. This
command hashes those files locally and records the source HEAD; it does not
build, install, or contact the lamp. The owner attests that these are the
artifacts of that checkout, not stale files in a target directory. It checks
the branch, a clean working tree, and Git ancestry from both `77ca969ffb` and
the declared base commit. It refuses to overwrite an existing receipt. For a
later promotion, supply its exact sequence and full commit with the rebuilt
integration artifacts and a new receipt; a sequence number alone is insufficient.

Before each arm transition, the guard reads dbda's `state.json` **installed**
entry (never its previous/refused entries). Its sequence must be at least 17097
and both sequence and commit must equal the receipt's base. It also hashes all
four staged integration binaries. After the arm transition and before playback,
it hashes each running executable via `/proc/PID/exe` and verifies its source
path. Arm R requires all four integration binaries; baseline requires installed
voice/policy/skills, and allows world to be absent or inactive. A running baseline
world must also be the installed binary. PID changes during a probe are refused.

The gate repeats before the separate diagnostics and after each arm's block.
The first verified receipt is pinned for the whole session, so a promotion or
integration replacement cannot silently change the matched pair halfway through.
Results retain `build_checks` (including failed checks) and each completed
block's `builds.installed` and `builds.integration`, with full commits, base,
expected hashes and observed running hashes. Failure prints a fixed
`REFUSE mixed or unverified build` line with its reason and both sequence values.
No playback starts after refusal. A failure before the first transition does
not alter the lamp; a failure after a transition still restores baseline.
The scene runner owns its own timer cleanup. The parent never reuses an older
scene watermark when that runner refuses before preparation; if the runner is
forcibly killed, timer cleanup is unverified rather than inferred from stale state.
On a child timeout or interruption, the parent first sends SIGINT to its process
group and allows up to 300 seconds for the runner's bounded cleanup calls. Only
then does it force termination and report `child_cleanup_unverified`.
Probe errors retain the installed identity and hash observations collected before
the error, with a fixed refusal code and no raw exception text.

The gate is a sampled integrity check, not an update lock. An update that starts
and rolls back wholly between probes is outside its observation. Live timing and
permissions remain unverified; validation uses mocked lamp responses only.

### Optional PR voice arm after the core-loop run

Omitting `--new-arm-receipt` preserves the existing core-loop arm R command and
its four-binary build guard. The pre-change kit sources and hashes are frozen in
`repairs/new-voice-arm-20261201/frozen-kit/` and `frozen-manifest.json`.

An explicit `--new-arm-receipt receipts/9216.json` selects one PR's ARM64
`pai-voice` artifact against the plain installed product. Its receipt pins the
repository, PR number, artifact ID, head commit, installed base sequence/commit,
binary SHA-256 and named switches. The first supported experiments are exactly
`PAI_ENDPOINT_CALLED_QUESTION=on`, or the pair `PAI_WORLD=on` and
`PAI_VOICE_WORLD_CONTEXT=on`. Other switch combinations fail closed.

Prepare a receipt locally from the downloaded/extracted ARM64 artifact, its
GitHub artifact metadata, and `gh pr view` metadata containing `number` and
`headRefOid`:

```sh
python3 -B make_voice_arm_receipt.py \
  --binary artifacts/9216/pai-voice \
  --artifact-json artifacts/9216/artifact.json \
  --pr-json artifacts/9216/pr.json \
  --base-sequence BASE_SEQUENCE --base-commit FULL_BASE_COMMIT \
  --switch PAI_ENDPOINT_CALLED_QUESTION=on --output receipts/9216.json
```

The writer checks repository metadata, unexpired artifact identity, matching PR
and artifact head, local base ancestry, ELF64 little-endian AArch64 format, and
the extracted binary hash. It never overwrites a receipt. Downloaded metadata
and extracted artifacts remain provenance evidence supplied by the operator;
this is not a cryptographic build attestation. No fetch, staging, SSH, playback
or device change occurs in the writer or plan mode.

The operator stages that exact binary at
`/var/lib/pai-eval-voice/<binary-sha256>/pai-voice` before the live run. The
new arm does not download or install artifacts. Its execution command adds only
the receipt flag to the existing paired command:

```sh
python3 -B interleave.py --pairs 2 --execute --empty-room \
  --mic-device INPUT_INDEX --diagnostic-blocks \
  --new-arm-receipt receipts/9216.json
```

The new guard requires the installed build to equal the recorded base and pins
the receipt for the session. It checks the staged artifact and running voice
hash, installed companion hashes, named process switches, and runtime override
ownership before playback and diagnostics, after each block, and after final
restoration. A foreign runtime override refuses the run. Only the session's own
voice/world drop-ins may be removed. Final restoration returns voice to its
installed executable and restores the initial installed world's active state;
failed restoration makes the result failed and its comparison undefined.
Installed and candidate identities, exact switches, and guard results are saved
in the comparison JSON. The installed voice's arguments and credential
specifiers are preserved when substituting the candidate executable.

World/context mode additionally requires an installed world unit and binary;
it does not synthesize a service or borrow the integration's world binary. The
current source inventory lacks a product world unit, so that later experiment
may remain unavailable until the product provides one. The new voice path also
has no independent reminder-continuity capability proof yet: exact matched
#9207 reminder events can still score, but no-turn misses remain unknown on
that path. This does not alter the existing core-loop arm's continuity proof.
All local validation uses mocked lamps. Live startup compatibility, playback
latency, and end-to-end restoration are unverified until the operator's run.

## Installed-build R0/R pair (#9199, 2 December)

`--installed-pair` compares the loop switches on **one installed release**.
It is a separate mode from `--core-loop-pair` (staged integration binaries) and
`--new-arm-receipt` (the voice-artifact experiment, including #9216). Those modes
are mutually exclusive. The original integration base guard remains unchanged;
an installed/integration base mismatch is still a refusal in integration mode.

The installed release must contain the complete reviewed R0/R implementation,
including the installed world service. Merely accepting an environment variable
does not prove a binary implements it. The artifact owner therefore supplies an
explicit capability receipt binding the release sequence, full commit and all
four ARM64 binary hashes to `core-loop-r0-r/1`. This is an operator attestation,
not a cryptographic build attestation or a substitute for reviewing/testing the
release. Do not attest an older build merely because its switches can be set.
With the exact downloaded release artifacts in a local directory:

```sh
.venv-answer/bin/python -B installed_pair.py \
  --binaries artifacts/installed-loop \
  --sequence RELEASE_SEQUENCE --commit FULL_RELEASE_COMMIT \
  --attest-reviewed-r0-r --output receipts/installed-loop.json

# Local plan only; no receipt read, SSH, playback or device changes.
.venv-answer/bin/python -B interleave.py --pairs 2 --installed-pair \
  --installed-pair-receipt receipts/installed-loop.json

# Only the operator's authorized, empty-room night run contacts the lamp.
.venv-answer/bin/python -B interleave.py --pairs 2 --installed-pair \
  --installed-pair-receipt receipts/installed-loop.json \
  --execute --empty-room --mic-device INPUT_INDEX
```

The writer checks ELF64 little-endian AArch64 format, four hashes and build
identity, requires the explicit attestation flag and never overwrites its output.
No binaries are staged or installed by this mode. A missing/mismatched receipt,
missing world service, foreign runtime override or unverified process refuses
before playback.

The environment-only drop-ins reproduce the pinned kit's R0/R contract with the
new-OS switch names. The historical show script requires the voice's ask-policy
field (`LAMP_VOICE_ASK_POLICY` when it was pinned); it stays in these receipts as
`PAI_VOICE_ASK_POLICY` for compatibility with that contract. Voice builds
after the #10173 observer removal ignore it. A matching environment field
cannot establish that a policy comparison ran.

| Unit / setting | R0 | R |
|---|---|---|
| voice: `PAI_HEARD_CALL_TAKES_NEXT_LINE` | off | on |
| voice: `PAI_VOICE_WORLD_CONTEXT`, `PAI_VOICE_ASK_POLICY`, `PAI_VOICE_GOALS` | off | on |
| voice, policy, skills: `PAI_REMINDER_WAITS_FOR_POLICY` | off | on |
| skills: `PAI_SKILLS_ASK` | skip | policy |
| world: `PAI_WORLD` / service | off / stopped | on / restarted |
| voice: `PAI_SECOND_PREPARED` | off | off |
| voice: `PAI_SIMPLE_CALL` | on | on |
| policy: `--gate-by-rule` | absent | absent |

The last three rows are fixed controls from the kit, not additional R switches.
`PAI_ENDPOINT_CALLED_QUESTION` is preserved and pinned as a covariate. Initial
unset values are recorded as unset; arm values above must be explicit. The
controller never changes ExecStart, permanent configuration or release files.
It uses token-owned `zzzz-eval-installed-loop.conf` files under each of the four
units' `/run/systemd/system/*.service.d/` directories. It verifies canonical
contents before replacing/removing them and refuses another session's files.

The pinned `lamp-core-loop.sh` (SHA-256
`c62258cd50e46ff73625090aa53b4d2b211b2da50696e575a7a1b4d32fb784cf`)
remains unchanged; only its `show` operation is used in this mode. It was pinned before
the rename: a new-OS lamp runs `pai-*` units, so this mode needs a new show script
and pin there. Each show is
bracketed by complete snapshots, including PID/start time and running executable
hash. The host checks explicit process switches against the table. The installed
sequence/commit and all four hashes must equal the receipt; initial pai-name
hash, resolved paths, boot identity and permanent unit configuration are also
pinned. Stopped world's installed hash is still checked. Loaded and pending
foreign runtime overrides, shared drop-ins, symlinks and daemon-reload drift
refuse the run. No raw environment or command lines enter the result.

Unlike the older sampled integration guard, this mode holds the updater's real
`/var/lib/lampos-update/lock` with exclusive nonblocking flock for the session.
An update already in progress refuses preflight; the cooperating updater cannot
apply a release during the pair. This does not exclude unrelated root changes,
which are checked at observations. The foreground controller restores before
releasing the lock on normal completion, EOF, handled signals or its night
deadline. SIGKILL, host/device loss and power loss cannot guarantee restoration;
unverified cleanup fails the result rather than claiming success.

After daemon reload, the controller restarts policy and skills, restarts world
for R or stops it for R0, then restarts voice. Each command has a 25-second bound;
there is no added fixed sleep. Active processes are identity evidence, not proof
of listening readiness: the existing runner's readiness warmup still applies.
Before transition, before playback/diagnostics and after each block, the parent
rechecks identity, configuration, ownership and switches. Every scene uses the
fixed answer capture and `--expected-loop off|on` timing guard.

Restoration removes only this session's canonical files and restores the initial
installed configuration and initial world active/inactive state. It is independent
of the local receipt file remaining available. No mutation means no restart on
cleanup. The controller is closed even after a failed initial observation.
Results retain `builds.installed_pair`, receipt/controller/show hashes,
`build_checks`, explicit loop labels, restoration evidence, and separate
`measurement_failure` / `restoration_failure` fields. Unverified restoration
makes the comparison undefined.

Validation is offline with synthetic process/filesystem/systemctl responses.
Actual target permissions, service startup, callback timing and end-to-end
restoration still require the operator's smoke run on the attested installed
release. The prior successful scene-A smoke validates the capture fix, not this
new installed-pair controller.

## Optional host acoustic diagnostic (#9284)

See [ACOUSTIC_HOST.md](ACOUSTIC_HOST.md) for the opt-in `--acoustic-python`
command and bounded stopped-buffer analysis. Its column is labelled “acoustic,
host-qualified, not room-validated”; the proxy headline and existing guards stay
unchanged. No room acoustic measurement has been performed by this integration.
