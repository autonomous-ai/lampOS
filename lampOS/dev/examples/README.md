# Make the lamp yours

A hello when you return. A light you can clap on. A curious look you made yourself.
Pick a recipe, run it, then change one thing. These eight small Python programs
use the same `lamp` calls you can use in your own project.

These are **laptop programs for the first-release core kit**: bridge, Mirror,
lampos-kit 0.1.36 and fast/slow thinking. Deploy also ships in v1; these recipes
run on your laptop. The generated reference also ships in v1. The skills framework and simulator
are **coming later**.

## Before you start

Use an awake lamp with room to move. Turn on **Connect SDK** in the app;
in v1 it also enables the kit. The organiser can use `sudo lamp-setup kit on`
on the lamp only as a fallback. Run one
recipe at a time. Python **3.10+** is required. Install the first-release **lampos-kit 0.1.36** wheel from GitHub
with the command below.
`import lamp` and `lm` are unchanged. The PyPI package named `lamp` is
unrelated. From your checkout's root:

```sh
python3 -m venv .venv
source .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.36/lampos_kit-0.1.36-py3-none-any.whl
export LAMP=lamp-xxxx.local
cd lampOS/dev/examples
```

If the release wheel is not published yet, ask the organiser; do not install an
unrelated package. Replace the lamp name with its physical label. On macOS, enable **Local Network**
for the terminal/IDE under System Settings → Privacy & Security, and accept the
browser's separate prompt. Run `lm mirror` to open Mirror at the lamp's IP URL. The
[kit guide](https://github.com/autonomous-ai/lampOS/blob/first/kit-integration/lampOS/dev/README.md)
covers setup; these programs connect to a running bridge and install nothing
on the lamp. Without a lamp, prepare Python and read the recipes, then use an
assigned lamp or the organiser's spare. The simulator is coming later.

In a second terminal, activate the same venv and set the same `LAMP` to watch a
recipe's topic with `lm echo`. Ctrl-C ends an echo; `--once` stops after one
message, but can still wait if the topic is silent. `lm ls` shows what this lamp
actually advertises. Fast and slow recipes need the model services; start with
clap, gaze or a custom gesture if those are unavailable.

## 1 · Welcome back

**What it does:** says one short hello after you leave and return to the desk.

**Run it:** `python arrival_greeting.py`. Leave view, then return for at least
three seconds; expect one generated greeting and an exit. Starting it while
already present does not greet you. Requires working `think/fast`.

**How it works:**
- `room/presence` must show absence, then three seconds of new face-backed presence.
- `think/fast` makes a short line while the program keeps watching the room.
- Immediately before submitting `voice/say`, it checks the latest observed presence and answer age.
- After submission it does not monitor presence or cancel playback; speech may continue after you leave.

**Try changing:** make the prompt a tiny welcome-back haiku. Or replace the
spoken greeting with a `body/mood` nod, keeping the same fresh-presence checks.
Watch the trigger with `lm echo room/presence`.

## 2 · Clap for light

**What it does:** toggles the light when it hears a clap-like short sound.

**Run it:** `python clap_light.py`. Clap once and watch the light switch; wait
at least two seconds before trying again. A knock can trigger it too.

**How it works:**
- `ears/sudden` supplies transient duration, age, peak and room noise-floor values.
- A short, recent, loud rise qualifies; the two-second cooldown limits repeats.
- It reads `light/state` and publishes `light/command`, keeping colour and level.

**Try changing:** lengthen the cooldown for a busy table. Turn on to a favourite
brightness instead of toggling. Inspect actual detections with `lm echo ears/sudden`.

## 3 · Look this way

**What it does:** gently follows one nearby face rather than scanning the room.

**Run it:** stand the lamp first, then run `python turn_to_face.py`. A folded
lamp can answer `body/gaze` with `sent: true` without moving. Face the lamp and
shift slightly left or right; expect a modest gaze adjustment once three new observations agree.

**How it works:**
- `humans/faces/tracked` provides track IDs, box coordinates and confidence.
- One stable, nearby track passes a deadband and an at-most-two-per-second limit.
- `body/gaze` requests the correction; loss or exit clears the target while connected.

**Try changing:** widen the centre deadband for a calmer companion. Raise the
minimum face-box height so only someone closer can attract its attention.
Use `lm echo humans/faces/tracked` to see the boxes behind the movement.

## 4 · Give it a curious look

**What it does:** plays a small custom gesture built from four poses.

**Run it:** `python new_gesture.py`. Expect a base turn with a small arm sway over 2.7 seconds,
plus about 5–7 seconds to stand if folded; allow up to 20 seconds for `over`.
A folded lamp's first move is often dropped on the tested hackathon lamp by
the body's “a hand holds it” give-way rule, even with nobody touching it.
A refusal prints one clear diagnostic and exits nonzero, without a traceback;
SDK 0.1.32 includes the body's reason when the body supplies one. Ask the organiser
to check the body before rerunning. Do not automatically retry or disable the guard.

**How it works:**
- `POSES` keeps pitch/roll at zero, turns yaw ±15°, and offsets shoulder/elbow ±5°.
- `lamp.move` converts units/signs and submits the sequence through `body/mood`.
- `lamp.move(..., wait=True, timeout=20)` waits for the body, including standing up.
- Names are like file names: reuse `kit-curious`; run only one copy at a time.

**Try changing:** mirror the yaw offsets, or slow the frames a little.
Keep first/last poses zero and the total duration between 1.5 and 10 seconds.
The 20-second wait includes standing up and the gesture; do not start another copy while waiting.
On the tested hackathon lamp the base turns about ±22° from home (250 encoder
counts each way), the head pitches about 13° up to 1° down from standing, and
roll is fixed. The body refuses yaw beyond 250 counts. RC2 `body/limits` reports
each joint's `reach: {low, high}` in counts; check the assigned lamp's values.
This recipe keeps pitch/roll still and needs 171 counts of yaw reach; another lamp may have tighter limits.
For comparison, request the lamp's built-in nod with
`lamp.gesture("nod")` inside a connection, or
`lm call body/mood '{"gesture":"nod"}'`. Both wait for completion in 0.1.32;
a raw `lamp.call("body/mood", ...)` still reports delivery only.

## 5 · Light that listens

**What it does:** lets the room's loudness gently brighten the light.

**Run it:** `python sound_light.py`. Speak softly, then a little louder; expect
smoothed brightness changes between levels 1–3, with the original colour.

**How it works:**
- `ears/level` supplies dBFS loudness and noise floor; the lamp's own voice is ignored.
- About 300 ms of smoothing and a four-per-second cap avoid a flickery response.
- `light/command` changes the setting; another writer's change ends this demo.

**Try changing:** soften the loudness-to-brightness curve. Increase smoothing for
a slower response. Watch `lm echo ears/level`; values are not sound-pressure levels.

## 6 · A little stretch reminder

**What it does:** nudges you once after a long, continuously observed desk session.

**Run it:** `python sitting_nudge.py --minutes 0.1` for a **six-second demo**;
stay in view and expect one nod request and “How about a quick stretch?”. Use
`python sitting_nudge.py` for the actual 50-minute threshold.

**How it works:**
- New `room/presence` samples accumulate dwell; absence, gaps or local drops reset it.
- `body/mood` requests a nod, then presence and continuity are checked again.
- Only then does `voice/say` submit one invitation. It may continue after presence changes;
  the program does not cancel speech already submitted.

**Try changing:** choose your own interval with `--minutes`, or rewrite the
invitation. Presence is a proxy, not a posture measurement. Do not run another
independent nudge alongside an enabled product stretch reminder.

## 7 · Give it a task, hear the answer

**What it does:** follows one agent task and submits its final short answer for speech.
The lamp's task-news path may also announce the task; this recipe does not suppress
that separate announcement or guarantee only one spoken answer.

**Run it:** `python think_slow_aloud.py 'Give me one useful thought in one short line.'`.
Expect terminal progress when the agent reports it, then an explicit speech request
for a nonempty answer. Requires the first-release slow-task bridge, configured agent
and 0.1.32 client. An empty answer submits no speech from this recipe; task news
may still announce separately.

**How it works:**
- `lamp.think_slow` subscribes to `think/slow/events` before calling `think/slow`.
- The client matches task ID and store, follows compact steps, and waits for completion.
- Only a nonempty, bounded final answer reaches this recipe's `voice/say`; failure submits none.
- Presence is not checked by this recipe, and task-news speech is independent of its request.

**Try changing:** ask for a one-line explanation of something on your project.
For a terminal-only version, use `lm slow 'Give me one useful thought in one short line.'`.
Agent answers are untrusted text; the example reads them, never executes them.

## 8 · Replay a minute

**What it does:** records topic payloads for a minute and replays their timing
on separate demo topics.

**Run it:** `python record_replay.py record minute.json`, then
`python record_replay.py replay minute.json`. Each phase lasts about a minute.
Watch `demo/replay/room/presence` in Mirror; the replay does not move the lamp.
Use a fresh filename for each recording.

**How it works:**
- It records `room/presence` and `body/joint_states` using laptop receipt times.
- The bounded JSON file is validated in full, including every prefixed destination.
- Replay publishes once at 1× under `demo/replay/`, including any silent tail.

**Try changing:** record one selected JSON topic, for example
`python record_replay.py record light-minute.json light/state`. After its demo
topic appears, use `lm echo demo/replay/light/state` to watch a replay. Discovery
can take the bridge's two-second rescan; start watching and replay the file again
if you missed its beginning. Keep private recordings local.

## The actual fields and units

- `room/presence`: `someone`, `nobody_s`, optional `by`. It has a three-second
  lifespan; lack of a message is unknown, not absence. `nobody_s` is not sitting time.
- `humans/faces/tracked`: `faces`, each with track `id`, fractional box
  `xmin/ymin/xmax/ymax` and `confidence`. Track IDs are not people's identities.
  Gaze receives `{face: {x, y, size, turned}}`, with x/y in −1…1, right/down
  positive. `turned: 0` does not reinterpret face yaw as landmark displacement.
- `ears/level`: `level_db`, optional `floor_db`, `own_voice`. Values are dBFS,
  not sound-pressure levels. `ears/sudden`: `short`, `loud_ms`, `ago_ms`,
  `peak_db`, `floor_db`; this is a transient detector, not a clap classifier.
- `light/state` and `light/command`: `on`, `colour`, integer `level` 1–5.
  `light/state` is the person's base setting; `light/drawn` reports what the ring
  draws, including temporary light over that base. Use `lm echo light/drawn --once`
  to check the visible ring.
  Both light examples intentionally change the lasting setting. Sound-following
  restores its starting setting on exit only if the connection survives and the
  latest setting still matches its last command. This is best effort, not an
  atomic ownership lease; a killed process or network loss can leave that setting.
  Clap toggling intentionally leaves the new setting in place. For a temporary light
  in your own program, use `lamp.light("blue", 3, seconds=2)` inside a connection;
  it releases its claim without changing the lasting setting.
- `body/mood` takes either a named `gesture` or a `move`. A move's frame order is
  **head pitch, head roll, base yaw, shoulder, elbow**. The native socket takes
  **encoder counts**, not degrees or joint-state radians. `new_gesture.py` shows
  small degree poses and calls `lamp.move`, which converts counts and joint signs
  (pitch positive up, yaw to the lamp’s right; 4096 counts per turn).
  Four frames 900 ms apart last 2.7 seconds, with zero first/last frames.
  The fixed `kit-curious` name reuses one of the body's 64 move slots, including
  when you edit its frames. Names are like file names, not request IDs. Run only
  one copy at a time. The shared client's `wait=True, timeout=20` subscribes
  before submitting and waits for the body's result, including a folded start.
  It matches the name; the protocol has no request ID, so overlapping or delayed
  same-name feedback cannot be reliably attributed. Do not retry a timeout while
  the previous gesture may still be running.
  In 0.1.32, waiting is the default; `wait=False` reports submission only.
  Refusals are reported with the body's reason when supplied, not retried.
  Native reach, speed, hand and arbitration guards apply; see [body moves](../../docs/body.md#moves-from-files).
- `voice/say` uses `exact: true` and `quiet: true` for a literal line, with a
  five-second admission expiry. The examples check its terminal `outcome`.
  Model answers must fit the voice service's 900 UTF-8 byte limit and contain no
  control characters; ask for a short single line. Invalid/empty answers are not spoken.

A `body/mood` or `body/gaze` reply of `sent: true` means that a datagram was sent,
not that motion played. The custom gesture additionally watches `body/gesture`;
an `over` event reports the body's lifecycle, not an independent physical
measurement. `voice/say` returns `spoken` after playback, not at first audio.

Ctrl-C ends local waiting. It does **not** promise to cancel an already-submitted
say, move or remote task; the current bridge/client do not provide that cancellation
contract. The arrival worker may take up to its five-second request timeout to
finish teardown. The short stream timeouts end the face and sound demos when
input stops. Nothing automatically reconnects or replays actuator requests.

## Recording format

The recorder writes a fresh file and refuses to overwrite one. Optional topic
arguments after the filename select 1–8 JSON topics. Their final prefixed names
must satisfy the native 96-byte topic limit, 32-byte lowercase tokens starting
with a letter, and the reserved-token rules. Unreplayable names are rejected
before opening a recording or publishing any replay row. Keep private recordings
local. The file is a JSON object with `seconds: 60` and `messages`, each
`[receipt_seconds, original_topic, payload]`. It includes startup retained values
if delivered, then callback receipts during the window; it is not historical
bus capture. The bounded file holds at most 1 MiB and 10,000 messages. A detected
local drop, size limit, invalid payload or disconnect fails the recording and
leaves an empty, unreplayable file. A file/disk error may also leave an incomplete
file; replay validates the entire file before publishing any message.

Replay is one pass at 1×, including any silent tail of the minute. It always
prefixes destination topics with `demo/replay/`; it never publishes captured
sensor values onto live sensor or actuator topics. Subscribe with Mirror or
`lamp.listen` to those demo topics to observe it. Source clocks, publisher IDs,
expiry and upstream loss are not available through this payload-only API and
are not reconstructed. A full recording window does not mean lossless capture.

## Verify

The examples reuse the Python package's existing fake Foxglove bridge; there is
no second transport implementation here. In a checkout containing both pieces:

```sh
python -m pip install './lampOS/dev/python[test]'
python -m pytest -q lampOS/dev/examples/tests
python -m compileall -q lampOS/dev/examples
```

When the Python package is in a separate checkout, install that package and set
`LAMP_PYTHON_SOURCE=/absolute/path/to/its/lampOS/dev/python` for the tests. Local
socket tests bind loopback only. They cover initialization, dropped messages,
refused output, model completion after departure, bounded recording/replay,
custom-move units and service/publication payloads. Fake-clock unit tests label
shortened thresholds; they do not claim a 50-minute lamp observation.

Dispatch target: under 100 ms from a qualifying input arriving at the laptop to
its outgoing request, excluding intentional dwell, model time and actuator time.
The loopback test measures the slightly wider boundary from fake-bridge publish
to its service handler, including client transport, on first and repeated face
updates. Sound smoothing adds roughly 300 ms; the native transient detector
already observes about 300 ms before publishing a clap-like event. Hardware
measurements must separately record input → first visible/audible output.

**Not yet shown:** eight examples running on a physical lamp; cold/warm/slow
model and end-to-end actuator latency; physical gesture appearance; robustness
of clap discrimination; full source freshness or lossless replay. The corrected
bridge must filter expired retained payloads before lamp qualification. Source
tests cannot establish these results.

The first-release track uses lampos-kit 0.1.36 with `lamp.move` and the
`think/slow/events` contract. Earlier source tests used client `f7dca162b6`;
that is historical evidence, not the version to install for this track. The shared helper subscribes before submitting
one task, matches both `task_id` and `store`, and reads the finished event's
untrusted answer. The starter never reads private `tasks/call` observations.
Loopback tests cover events before the service reply, wrong-store/wrong-task
answers, empty answers, failed/stopped/needs-input/unknown endings, and no speech
on unmatched-completion timeout. Progress prints only bounded n/kind/tool fields.
This replaces the older private-read/store-reset path; a matching bridge and
physical slow-aloud run still need qualification.

## Ideas · ten things to make next

These are project ideas, not additional implemented starters.

1. **Quiet welcome:** use fresh presence to request one small nod instead of speech.
2. **Focus timer:** a laptop timer ends with one `voice/say` invitation when you are present.
3. **Noise diary:** chart `ears/level` locally and discover your room's quietest hour.
4. **Two-clap switch:** recognize a bounded pair of `ears/sudden` events before changing the light.
5. **Gesture sketchbook:** save small pose sequences, preview one with `lamp.move`, and compare their character.
6. **A warmer break:** offer a brief light change at a chosen break time, preserving the user's setting.
7. **One-line quiz:** use `think/fast` to generate one question and `voice/say` to read it.
8. **Weather thought:** ask `think/slow` for one short weather summary and speak only a completed answer.
9. **Presence timeline:** record `room/presence` receipts and visualize local gaps as unknown time.
10. **Replay dashboard:** display `demo/replay/*` payloads beside live values without driving actuators.
