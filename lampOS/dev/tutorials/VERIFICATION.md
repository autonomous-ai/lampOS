# Tutorial verification · 2–3 December 2026

This is a verification record, not a release qualification. The pages started
from the supplied `first/kit-tutorials-draft` at `dd4246a6f`. The tutorial branch was rebased onto `lamp-voice` at `22751b0f3f`; all twelve
patches and owned file bytes were preserved. Its `think_slow` uses the
bridge-made `think/slow/events` contract. All tutorial changes remain under `dev/tutorials`.

## 3 December exact programs on RC2

[The metadata-only report](https://github.com/autonomous-ai/lampOS/blob/d4c2928d44d40c88ab9bac34141693fefae8dcb7/lampOS/dev/tests/evidence/20261203-tutorial-rc032/report.md)
and its linked-directory receipt/probe/manifest record all nine unchanged Python
blocks at `d376bd6c603eead79f155bec6f736379390edcb3`. The holder reassigned RC2
after changing the bridge; the initial RC1 identity guard stopped before lock
or tutorial action. RC2 before/after version agrees on bridge984ca4e500 and
client0.1.32. A fresh documented lamp-shelf install via the held localhost tunnel
passes pip check; all eight installed Python files match984ca4e500. The installed
bridge binary/product build is not independently attested.

The own lock was held **04:38:27.848–04:39:51.875 GMT+7**,84.029seconds, and
released. No retry, extra wake, injected presence, deployment, SSH or setting
change. Program timing includes connection cleanup, excludes child startup;
body event times use observer receive timestamps, not synchronized device clocks.

| Lesson | Result and program elapsed |
|---|---|
| 01 | PASS,63.897ms:145 topics/20 services/closed; fresh shelf installation also passes |
| 02 | PASS,148.675ms:three five-joint samples/latest available |
| 03 | PASS for service replies,1503.619ms:spoken and nod sent; later nod began/over3077.707ms apart |
| 04 | FAIL,5118.653ms:Timeout, no fresh-readback success output; later lead reproduction identifies an intermittent bridge race |
| 05 | Normal bounded exit,60734.159ms:No transition in the window; real-person exercise remains unverified |
| 06 | PASS,2063.035ms:named completion printed only after began/over;2024.523ms between those events |
| 07 | PASS,198.162ms:JPEG4484bytes and mic2 16kHz mono/640PCMbytes; bytes discarded |
| 08 | FAIL,32.693ms:ServiceError/no such socket; no answer or fallback |
| 09 | PASS,3296.157ms:one actual Step plus nonempty Final; text discarded |

The lead independently reproduced lesson4's failure once in19 RC2 runs and
identified a bridge ordering/advertisement race (message marwxwrb,04:43). That
is attributed evidence; Tests did not inspect those raw logs or estimate the
failure rate from its own single attempt. The bridge owner is preparing RC3;
no tutorial workaround or RC3 pass is claimed.

Lesson6's current wait=True program now has its own device-run evidence.
Its69 joint samples over execution plus a3second tail span2.637degrees yaw and
0.879degrees head pitch; other joints have zero span. This broader window is not
an isolated trajectory or independent physical verification. Shoulder2624counts
against reported stand2641 meets the runner's telemetry preparation threshold;
physical desk clearance remains unobserved. The delayed lesson3 nod arrived
during lessons4/5; the unrelated called gesture during05 is not a tutorial reflex.

The observer recorded84 light/drawn messages, all orange/level2/on; there is no
light-change command in these programs. One voice/line matches the requested
Hello, but no voice/said event was observed. No person independently heard the
speech. Lesson9's one Step line is76 characters including prefix and its Final
is133; content/meaning/model quality is not qualified. The wrapper catches errors
to finish the batch, so child exit0 does not override each row's failure or the
lesson5 missing-transition outcome.

Browser inventory failed (native pipe/browser host unavailable). Current Mirror
visual steps, human arrival, physical clearance, independent sound/motion,
clean-machine/direct-name access and signed-stack qualification remain open.
No frames, PCM, heard transcripts, screenshots or generated answer/progress text
were saved. Exact page/program hashes and retained probe make the executable
boundary explicit; this is not a complete beginner walkthrough pass.

## 3 December library 0.1.32 compatibility

The exact nine programs at tutorial `d376bd6c603eead79f155bec6f736379390edcb3`
pass all **31 host tests in6.63s**, zero skips, against a fresh noneditable
installation exported from #9493 head
`95e769fbcbe531cfdda04b6ef2fe72f897f3aa1a` (lampos-kit0.1.32). `pip check`
passes. The existing tests cover matching completion after stale body events,
delayed drops, missing completion, no retry/success output on failure, service
request shapes, and cleanup.

Lesson6 already supplies `wait=True` and requires the named `over` result, so
changing the library default to wait requires no program change. Lessons3/5
call the raw `body/mood` service via `lamp.call`, which still returns the
adapter's delivery reply; their `sent` checks do not call the changed
`lamp.move` or new `lamp.gesture` helper. Source inspection confirms that
0.1.32's dropped-move error uses the body's `reason` first, then `why`; the
lesson lets this exception propagate and does not replace it with a success
line. This is host compatibility evidence, not a 0.1.32 device run.

```sh
LAMP_PYTHON_SOURCE=/tmp/tests-9493-032/source/lampOS/dev/python \
  /tmp/tests-9493-032/venv/bin/python -I -m pytest -q -p no:cacheprovider \
  -o junit_family=xunit1 lampOS/dev/tutorials/tests \
  --junitxml=/tmp/tests-9493-032/tutorials.xml
```

## 3 December RC laptop follow-up: wait for the move result

Lesson 6 now calls `lamp.move(..., wait=True, timeout=20)` and checks the named
`over` result before printing completion. The intended boundary is one body
request followed by matching began/over, bounded to20 seconds including
admission/startup. The requested move itself is still two one-second intervals.
No success line is printed on a delayed drop or missing completion; no automatic
retry is introduced. Body-reported completion remains distinct from independent
physical observation. Lesson 7 adds the reported folded-lamp limitation of
`body/gaze`, without making its read-only example stand or move the lamp.

Two regression controls failed against the old program (it returned without
raising on a dropped or silent body; 2 failed/0.15s). With the revised program,
**31 tests pass in6.23s** on the actual lamp-served0.1.28 client whose eight
installed source files match a2b058ec15. The success fixture includes a stale
over event before fresh began/over; delayed-drop and silent-body controls shorten
the deadline to0.2s and verify one request, no output and a closed connection.
The other eight Python programs remain unchanged. The shell/Markdown gates are
included in the existing suite; whitespace passes.

```sh
LAMP_PYTHON_SOURCE=/tmp/tests-rc028/source/lampOS/dev/python \
  /tmp/tests-rc028/venv/bin/python -m pytest -q -p no:cacheprovider \
  -o junit_family=xunit1 lampOS/dev/tutorials/tests \
  --junitxml=/tmp/9445-wait-tests.xml
```

The Mac3 laptop RC report at a2b/0.1.28 says the previous lesson6 program began
and ended in2.0s. It does not execute this new wait=True tutorial revision.
No new physical/device run or precise end-to-end latency claim is made here.

## 3 December team walkthrough wording follow-up

Lesson 6 now explicitly warns that a folded lamp stands before the small move
and that its first move may be dropped. The standing/awake preparation and
no-automatic-resend rule remain. This follows the team-1203 report: the body
journal distinguishes folded-to-standing admission from other dropped moves;
it does not establish that every first move is dropped.

Lesson 9 now shows illustrative progress-text placeholders instead of the
fake fixture's `call`/`reply` event kinds. The prose explains the callback's
text-first/kind-fallback behavior and that the number of lines can vary,
including zero. No fabricated live response is presented as evidence.

All nine Python programs and the test code are unchanged. The existing suite
passed **29 tests in 5.91s** against the local-source 0.1.21 environment from
bf2be1ca8949df3d4abbdbc76407e7fd077d3bb4, including exact program/output patterns,
progress text and fallback checks. This does not attest a newer installed kit.

```sh
LAMP_PYTHON_SOURCE=/tmp/9445-progress-021/source/lampOS/dev/python \
  /tmp/9445-progress-021/venv/bin/python -m pytest -q -p no:cacheprovider \
  -o junit_family=xunit1 lampOS/dev/tutorials/tests \
  --junitxml=/tmp/9445-team-notes-tests.xml
```

No new lamp action was performed for these wording changes.

## 3 December 0.1.21 progress-text display

Lesson 9 now prints a step's `about` text when present, falling back to its
`kind` and then `unknown`. This is the tutorial-only hunk from Builder #4's
progress-display patch; no library files changed here.

A focused regression test supplies two synthetic `progress` events with
`about` text. Before the lesson change, it failed because the program printed
`progress` twice instead of the reported text (1 failed in 0.26s with 0.1.20).
Afterward, the full suite passed **29 tests, zero failures/errors/skips**
(JUnit elapsed 6.759s), using a fresh local-source install of **lampos-kit
0.1.21** exported from `bf2be1ca8949df3d4abbdbc76407e7fd077d3bb4`.
`pip check` passed. The existing exact-program test also checks the fallback
for events without `about`.

```sh
LAMP_PYTHON_SOURCE=/tmp/9445-progress-021/source/lampOS/dev/python \
  /tmp/9445-progress-021/venv/bin/python -m pytest -q -p no:cacheprovider \
  -o junit_family=xunit1 lampOS/dev/tutorials/tests \
  --junitxml=/tmp/9445-progress-021/tests.xml
```

These are host fixture checks, not real-agent progress evidence. No lamp was
accessed for this change. Live step coverage remains **WAIT** pending the
#9465 rollout and a separate check after the reserved 00:30–01:15 lamp slot.
The eight other programs and all expected-output blocks remain unchanged;
the earlier code-identity statements below describe their respective batches.

## 3 December0.1.20 verification and slow-progress wording

[The portable probe/receipt archive](https://github.com/autonomous-ai/lampOS/tree/b48f89f850967f5e0cf109452eeba7835951c2e5/lampOS/dev/tests/evidence/20261203-real-020)
records the next fresh lamp-served install: lampos-kit0.1.20 and
websockets15.0.1. All eight installed package files match integration
`cae700cfc00f9fff3f34276d113986d89cbc76c1`. The exact tutorial suite passed
**28 tests in5.81s**, with xunit1 reporting and no warnings. The unchanged
read-only pages1/2/7 passed in26.434/129.301/542.782ms. Their metadata receipt
has page hashes but no separate before/after bridge identity pair; the bridge
advanced fromcae700 to ca04d9d001 during this batch, so that read-only run is
not independently pinned to either runtime head.

Under the shared lamp lock, the exact lesson9 program returned a nonempty
answer in2.860s on ca04d9d001/0.1.20, with **no on_step callbacks**. A direct
class call returned an answer in2.093s with queued/working state callbacks;
a separate CLI run returned queued/starting/working and its answer in2.285s.
Neither supplies agent step-line coverage. Generated answer text was discarded;
only kinds/states, durations and character counts are retained. Tasks may leave
records; no explicit speech/motion command was sent, and autonomous Task news
or acoustic output was not independently observed.

The lead assigned the step-line producer to Builder#4. The ledger marks that
coverage **WAIT**, preserving earlier missing-step observations. Lesson9 now
states that quick answers may have no progress lines. It describes `on_state`
accurately: lifecycle states such as queued/working, with completion represented
by the returned answer; current0.1.20 does not emit a done state callback.
All nine Python blocks and expected-output blocks are byte-identical to60bd72;
only prose changes. The fake's two step lines are still clearly labelled as
fixture output, not required output from every real task.

Browser automation remains unavailable on this Mac (no native pipe or browser
host). The lead assigned the Mirror preparation/check rows to the Mac3 tester
for00:30–01:15; those results remain pending. No privacy/product setting, SSH,
image/audio retention or live sensor replay was performed by this batch.

## Settled bridge install verification after 23:33

The [metadata-only receipt](evidence/install-readonly-20261202.json) closes the
lamp-served install gap recorded below. The held HTTP/WebSocket tunnel reported
bridge `69146cffe7`, library `lampos-kit 0.1.17` before and after the checks.
Installed package bytes match all eight source files at
`69146cffe7b085a89725d93ea045f0c17084a4bc`; this does not independently attest
the ARM64 binary hash.

- Lesson 1's lamp-served command, with its documented forwarded-address
  substitution, installed into a **fresh Python 3.12 venv** in **0.965s**
  (pip subprocess only; venv creation was a separate2.741s). It used
  `--no-index --find-links http://127.0.0.1:18765/pip/
  --trusted-host 127.0.0.1 --upgrade lampos-kit` and installed the lamp's
  `lampos-kit 0.1.17` plus `websockets 15.0.1`. Both served wheel SHA256 hashes
  were independently checked against the find-links page.
- `pip check`, `import lamp`, `lm --help`, `lampctl --help` and entry-point
  ownership passed. `LAMP=127.0.0.1:18765 lm doctor` exited0 and reported the
  matching0.1.17 library,127 topics and20 services. It also emitted the bounded
  `expression/state` queue-size-one oldest-message-drop notice; that notice is
  retained in the receipt rather than calling stderr empty.
- The exact documented integration-ZIP fallback upgraded the previously tested
  fresh0.1.15 environment to0.1.17; `pip check` passed and all eight installed
  source files match69146cffe7. The fallback kept `websockets 16.1.1`, which
  satisfies the dependency range. Its downloaded ZIP hash is in the receipt.
  This is an upgrade check; the earlier fresh fallback install remains a
  separate0.1.15 receipt.
- With the **actual lamp-installed**0.1.17/websockets15.0.1 environment, the
  complete exact-program suite passed **28 tests in5.77s**, using the exported
  69146cffe7 library fixtures. The command uses `-p no:cacheprovider` and
  `-o junit_family=xunit1`; no warning was reported.
- The unchanged read-only verifier ran the exact current pages1/2/7 through
  the tunnel: connection/inventory **29.125ms**, three joint samples/latest
  **134.717ms**, fresh JPEG/mic metadata **101.028ms**. Output was127 topics,
  20 services, five joints/sample,6921 JPEG bytes, and mic2 16kHz mono/640 PCM
  bytes. Full page hashes and metadata are committed; image/audio bytes were
  discarded in memory.

Reader pages and all nine Python programs are unchanged fromf89f5f3c9c. These
checks used no speech, movement, topic publication, task, deployment, restart,
SSH or privacy change. Venue name discovery, direct LAN access, clean Linux,
complete browser tasks and final signed-stack qualification remain outside
this receipt.

## Lamp-served package migration after the 23:22 rename

Lesson 1 now installs `lampos-kit` from the lamp's `/pip/` endpoint with
`--no-index`, `--trusted-host` and `--upgrade`. The no-lamp fallback uses the
integration-branch ZIP with `--upgrade`. Both commands stay in the learner's
`.venv`; `import lamp`, `lm` and the nine tutorial Python programs are unchanged.
Lesson 6 explains reusing `tutorial-turn` as a stable move name.

- Exported the exact Python source at
  `2450d0167530f89d2266531ece967f5fcba4b345` and installed its `lampos-kit 0.1.15`
  into a fresh Python 3.12 venv under `/tmp/9445 lampos kit/lesson folder`.
  `pip check` passed. This is a fresh local-source install, not the branch-ZIP
  fallback or a clean-machine qualification.
- `LAMP_PYTHON_SOURCE='/tmp/9445 lampos kit/source/lampOS/dev/python'
  .venv/bin/python -m pytest -q -p no:cacheprovider
  /Volumes/LampSSD/tests/9436-kit-tutorials/lampOS/dev/tutorials/tests
  --junitxml=/tmp/9445-lampos-kit-tests-final.xml` passed **28 tests in 5.82s**.
  One pytest reporting warning notes that `record_property` is incompatible with
  the default xunit2 XML format; functional assertions passed. The first,
  sandboxed attempt had 26 setup errors because loopback bind was denied;
  the unsandboxed host rerun passed without changing code.
- The same no-index/find-links/trusted-host/upgrade flags installed the locally
  built 0.1.15 wheel and its websockets dependency through a private loopback
  HTTP wheelhouse into a second fresh venv. `pip check`, `import lamp` and
  `lm`/`lampctl` entry-point ownership passed. This validates the command shape,
  not lamp-bridge's wheel generator or its shipped dependency wheel. Probe and
  metadata: `/tmp/9445-http-install-check.py` and
  `/tmp/9445 lampos kit/http-install.json`; no wheel is committed.
- All four reader shell blocks pass `bash -n`; all nine Python blocks are
  byte-identical to tutorial head `bbff0d3b72`. Whitespace check passes.
- At this earlier check, rollout checks remained open: the held lamp tunnel's
  `http://127.0.0.1:18765/pip/` returned HTTP404. The remote integration head at
  this check, `3649ae31a974bd9252efee827475304403cbdfda`, still declares the old
  `lamp 0.1.0` distribution. The lead was notified; neither the real lamp-served
  install nor the renamed integration fallback is claimed as passing here.

The [lead's 22:53 real-lamp receipt](https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7351113106)
ran the earlier bbff lesson-6 program unchanged: standing V2 build17414,
client836, exit0, eight seconds of telemetry with2.6° yaw span and0° other
joints; turn/return reported. This is attributed evidence for that program and
client, not a new physical run with0.1.15 or the complete Mirror walkthrough.
The historical paragraphs below retain their original check boundaries.

## First-timer corrections after the 22:40 report

Tutorial 6 now requests one **three-degree base-yaw** turn and return, named
`tutorial-turn`; other joints stay at zero. The earlier pitch-only program
reported delivery/began/over on the real lamp but showed no pitch movement
(FT-10/RD-12). That old physical failure remains open evidence, not a pass
transferred to this new example. Three yaw degrees encode as34counts, inside
the40-count default yaw reach described by the body. The page requires a
standing, awake lamp and explains possible start delay and later drops.

- The revised exact Markdown suite passes **28 tests in5.72s**, including the
  native yaw request shape. It ran from a separate learner folder with spaces
  in both its path and the source-checkout path, using the README's exact
  `LAMP_SOURCE` / `LAMP_PYTHON_SOURCE` commands and the existing installed
  Python environment. No new environment or clean-machine install is claimed.
- The read-only runner's quoted absolute path was also invoked from that folder
  with `--help`; all README and lesson shell blocks pass `bash -n`.
- The unchanged new page6 block ran against the MuJoCo simulator source at
  `d9c1e755c636807026bc4954c663d00de9b9a461`, installed Python from that same
  source, loopback only, `--silent`, model credentials removed. It measured
  **2.844degrees yaw span**, **0.139degrees return error**,27joint samples;
  `began` at4ms and `over` at2.004s after the call began. This checks dispatch
  and the two-second trajectory in simulation, not physical latency or motion.
  The simulator exited0 on Ctrl-C. [Metadata receipt](evidence/yaw-sim-20261202.json);
  local probe `/tmp/9445-yaw-sim.py`, raw simulator log `/tmp/9445-yaw-sim.log`.

Reader pages no longer use internal role names, issue numbers or Mac2 setup
instructions. Lesson1 establishes one `lamp-tutorials` folder; verification
stays there and addresses the checkout with an explicit absolute path, so it
uses that same `.venv`. Historical records below retain their original wording
and source boundaries. The new yaw program still needs its own real-lamp run;
prior observed yaw commands had different frames/angles.

## Current camera event-contract correction

Reviewer HOLD [7349991517](https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7349991517)
identified that native bridge `665d03eba7` advertises `camera/jpeg` as an event,
so current clients correctly return no `latest` snapshot. The original fake
camera omitted its kind and concealed this mismatch. The fixture now advertises
camera and microphone as events and continuously emits synthetic messages.
The unchanged page and new silent-camera control failed first (two failures,
one missing-camera control passed). Page 7 now takes one new frame with a
three-second, queue-size-one listener. Silence raises Timeout and closes without
service calls or publications.

Against freshly installed Python `16a9db483ce3feff3c1ecfb80d54e4b8fe84bfc5`, the
complete tutorial suite passes **28 tests in 5.86 s**, including the exact page
and the three-second silent-camera path. Command: the pytest command below with
`LAMP_PYTHON_SOURCE=<16a9 source>/lampOS/dev/python`; XML receipt on Mac 2:
`/tmp/9445-camera-tests.xml`. This is host fixture evidence, not a fresh physical
lamp or browser run. The older page-7 live receipt below has a different program
hash and does not qualify this updated page or current native event semantics.

## Browser-persona wording corrections

The first-timer run recorded FT-7: filtering the newly published topic after the
program exited showed **nothing yet**. Page 4 now describes the advertisement
and uses the program's fresh matching nonce as readback evidence; it no longer
promises an event remains available to a late Mirror subscriber. The code is
unchanged. FT-3 exposed the raw-joint versus Mirror coordinate confusion: page 2
now distinguishes encoder-centred radians from signed degrees relative to
standing, checked against Mirror `08f09f9be4` `src/lamp.ts:13–49` and the current
Python move helper. Page 6 explicitly says a sleeping/constrained body can drop
a delivered move later and directs a stopped attempt to the holder, without a
retry or automatic wake. These are wording corrections, not a new device pass.
Persona evidence: `/Users/autonomous/lamp-tools/lamp-sdk/e2e/BUGS.md` on Mac 2.

## Earlier verification before the camera correction

On Mac 2, macOS, Python 3.12, installed package (not editable/source import):

- The exact current-branch ZIP install line on page 1 ran in a fresh venv,
  followed by `python -m pip check`: **No broken requirements found**. This is
  a fresh environment on an existing Mac, not a clean OS or Linux-machine claim.
- `python -I -m pytest -q -p no:cacheprovider -o junit_family=xunit1
  lampOS/dev/tutorials/tests --junitxml=<new.xml>`: **27 passed in 4.20 s**.
  The nine exact Markdown programs run against the library's existing fake
  bridge/agent. Tests compare displayed output, requests, topic names and
  cleanup. Controls cover muted speech without a nod/retry, missing camera
  without mutation, a fast-model error without speech, kept occupied presence
  without a nod, existing report refusal and ten read-only guard bypass attempts.
- Reflex timing: **0.477 ms**, fake-bridge qualifying publication → real Python
  client → fake mood handler. This is slightly wider than the page's Python
  receipt → outgoing request boundary and meets its 100 ms target in this host
  sample. It is not sensor detection, body actuation, first-use hardware or
  slow-dependency latency evidence.
- All tutorial shell blocks passed `bash -n`; Python blocks were compiled and
  executed, not just parsed. The runner is restricted to pages 1, 2 and 7 and
  denies service/model/motion/publication methods on both public API surfaces.

## Real-lamp reads

The #9436 holder authorization permits read-only checks through the already-held
Mac 2 tunnel. The following exact command ran using the freshly installed current
client, with calls and writes disabled by the runner:

```sh
python -I lampOS/dev/tutorials/verify_readonly.py 127.0.0.1:18765 --report new-readonly-report.json
```

[Metadata-only receipt](evidence/read-only-20261202.json) includes each page hash
and its printed output. Results:

| Page | Result | Host duration |
|---|---|---|
| 1, connection/inventory | 118 topics, 14 services; connection closed | 28.520 ms |
| 2, topics/listen/latest | Three samples, five joint positions each; latest available | 148.767 ms |
| 7, camera/mic metadata | JPEG 5,795 bytes; mic2 16 kHz mono S16LE, 640 PCM bytes | 178.278 ms |

These are elapsed durations for each complete Python block, not acoustic or motor
latencies. Byte counts vary. Frames/PCM were decoded in memory and discarded;
none were printed, saved, played or uploaded. No lamp speech, movement, topic
write, model/agent call, installation, SSH, restart or privacy change was made
for these tutorial checks. The holder's bridge/tunnel were left as found.

## Remaining browser and end-to-end checks

The computer-use browser host and native pipe were unavailable; browser inventory
was empty. Therefore opening/rendering/interacting with Mirror is **not verified
by this record**. HTTP/source inspection cannot substitute for that result.
A reader/holder with a browser should follow this read-only checklist:

1. Open the holder's Mirror URL. Confirm the **connected** label and the Lamp,
   Camera, Topics, Publish and Call a service panels named in page 1.
2. Filter `body/joint_states`; expand the row and verify values update. Do not
   physically reposition the lamp or submit Publish/Call requests.
3. Check the camera pane while keeping Sound **Listen** off. No image/audio
   recording or screenshot containing room data is needed for the receipt.
4. Record the actual browser/version, bridge/Mirror identities, time, outcome and
   any correction needed to follow the page. Reset only the local filter.

All speaking/moving/publishing/model pages were fake-only in this task. A real
agent, body acceptance/appearance, acoustic outcome, live model latency, clean
Linux setup and a novice's under-ten-minute completion remain unverified. Page 9
stays explicit about real-stack qualification. The integration agents' planned
full-guide runs on #9418 must supply these cells; the deadline does not turn
missing evidence into a pass.

## 3 December first-release documentation scope (#9496)

This documentation-only check used the shared `third/core-release-docs` worktree
at `984ca4e5002fe88d0eeeba56aa1b6e42304b0242`, with `lampos-kit` **0.1.32**
imported from that checkout's `lampOS/dev/python/src`. The nine executable
Python blocks are byte-for-byte unchanged from that baseline. Pages 3 and 5
still check raw `sent` replies; page 6 still waits for its named `over` result.
No test fixture or assertion was changed.

The pages now describe the first-release bridge, Mirror and Python helpers,
the organizer's independent kit switch, and its separation from app Connect SDK.
Deployment, the skills framework, simulator and generated reference are marked
COMING LATER. The no-lamp simulator setup route is removed. The added gesture,
temporary-light and `latest=True` explanations were checked against the local
0.1.32 source; they are not additional executed tutorial examples or device
results.

From the repository root, with loopback sockets allowed:

```sh
PYTHONPATH="$PWD/lampOS/dev/python/src" \
  LAMP_PYTHON_SOURCE="$PWD/lampOS/dev/python" \
  /private/tmp/third-sim9459-venv/bin/python -m pytest -q -p no:cacheprovider \
  lampOS/dev/tutorials/tests
```

Result after the reader-page edits: **31 passed in 6.05s**. All nine Python
fences compile, every shell fence in the tutorial directory passes `bash -n`,
and `git diff --check -- lampOS/dev/tutorials` passes. This uses an existing
venv and source import, not a fresh install or lamp-served package check. The
suite executes a local fake bridge/body/agent; it does not call a real model.

The supplied Tests handoff identifies the prior tutorial source as #9445
`091c079603` and retains these device-result boundaries: the exact page-6
`wait=True` program passed on RC2; page 4 had an intermittent bridge race awaiting
RC3; page 8 reported `no-fast-socket` on the tested RC2; page 5 has no verified
natural-arrival run. The separate read-only Mirror report remains scoped to its
own assets, observations and missing heard/said caption events. None of those
reports is a new human or physical qualification from this edit. No device,
browser, install, deployment or real-model run was performed for this validation;
all earlier records above remain historical evidence with their original limits.


## RC3 exact-program run — 3 December 2026, 07:06

Tests ran the exact nine Python blocks at
`be1a00ad28a8a922960fe6399ec5cf7c1e66a974` on bridge `147f2417c3`, using the
lead's tunnel and a fresh GitHub **lampos-kit 0.1.34** wheel. The bridge's built-in
library note is 0.1.33. The lead explicitly authorized 0.1.34 while the newly
documented 0.1.35 wheel was pending; this is not a 0.1.35 install/runtime pass.
The wheel digest matches GitHub, all nine installed Python files match release
source `27b9bbe7180ed688eb29d9fc37e610cfae7ffa97`, and `pip check` passes.

[Canonical receipt, probe and hashed evidence](https://github.com/autonomous-ai/lampOS/blob/2cde42bbddf4b2d87fa32b2f4d52e106267ae99b/lampOS/dev/tests/evidence/20261203-tutorial-rc034/report.md).
Own lock held **07:06:33.265–07:07:53.174 GMT+7**, then released. Two earlier
lock acquisitions stopped before any tutorial/observer while the holder's RC3
install/check lock remained. No tutorial was retried; no SSH or settings change.

All nine programs passed their own checks. Program-plus-cleanup times:
01 47.824ms; 02 186.363ms; 03 1422.317ms; 04 76.908ms; 05 52055.049ms;
06 2073.878ms; 07 628.357ms; 08 1176.257ms; 09 3004.481ms.
The prior RC2 readback timeout and fast missing socket did not reproduce in this
single run. The fast answer was nonempty; slow emitted one Step and one Final.
Generated text was discarded, retaining prefixes/lengths only.

**Delivery is not completed motion:** page 5 observed the real topic's
empty-to-occupied condition without injection and requested a nod, but that nod
began and then dropped during page 6, with no matching over. The runner advanced
only 0.2 seconds after raw delivery, overlapping pending motion; the body supplied
no reason. No human leave/return was staged or independently observed. This is
not nine fully qualified human lessons or a completed physical reflex. Do not
retry a dropped motion automatically. A future sequential physical walkthrough
must let the prior body action finish before advancing; it is not this receipt.

Page 3's nod began/over spans 3079.832ms. Page 6's named move spans 2000.820ms;
66 joint samples cover its program and three-second tail, yaw span 1.494141°,
not proof of physically reaching the requested 3°. Shoulder telemetry met the
standing threshold; desk clearance was unobserved. There were 76 orange/level-2
light/drawn events, no explicit light request. The known Hello matches one
voice/line; an ambient reply is not attributed. No voice/said or independent
hearing check. No task-news line during page 9 and its ten-second tail does not
prove silence outside that window or qualify #9461.

31 host tutorial tests pass in **6.14s** on the same installed 0.1.34 wheel and
matching release fixtures. That gate ran at c7de950f73; the later install-version
prose change preserved every Python block and test. Programs 01–08 match the
RC2 programs; 09 only raises its deadline from 30 to 90 seconds. The current
receipt-summary edits also leave programs/tests unchanged. No new browser,
app-switch lifecycle, clean-OS/LAN-name, Windows/Linux, human timing or signed
release qualification. Camera/PCM/heard transcripts were not retained. All
historical entries above remain evidence only for their original versions.
