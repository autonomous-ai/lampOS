# Eight lamp starters

These are opt-in laptop programs for [#9420](https://github.com/autonomous-ai/lampOS/issues/9420),
using the new `lamp` Python client and the developer-mode bridge on port 8765.
They do not start with the product. Run one example at a time on a lamp whose
holder has enabled the kit. The programs are small enough to change at a hackathon
table; the lamp's existing body, voice and privacy controls still decide outputs.

## Run

Use Python 3.10 or newer in a virtual environment. Install from GitHub: the PyPI
package named `lamp` is a different project.

```sh
python -m pip install 'git+https://github.com/autonomous-ai/lampOS@first/kit-python#subdirectory=lampOS/dev/python'
export LAMP=lamp-xxxx.local
cd lampOS/dev/examples
python new_gesture.py
```

On macOS, the app that launches Python needs **Local Network** access in System
Settings → Privacy & Security → Local Network. A terminal reaching the lamp does
not prove that a background app has permission. See the kit's
[guide](https://github.com/autonomous-ai/lampOS/blob/first/kit-python/lampOS/dev/README.md)
for bridge setup and Mirror. These scripts connect to an already-running bridge;
they do not install, restart or enable anything on the lamp.

| Program | Run from this directory | What to observe |
|---|---|---|
| Sitting-too-long nudge | `python sitting_nudge.py` | After 50 minutes of continuously observed presence, one nod request and “How about a quick stretch?”, then exit. For a labelled short demonstration use `--minutes 0.1`. Presence is a proxy, not a posture measurement. |
| Turn to my face | `python turn_to_face.py` | After three new observations of one nearby track, a modest gaze correction, at most twice a second. No room scan. The body must already permit gaze in its current state. |
| Sound-following light | `python sound_light.py` | Smoothed room loudness changes brightness between levels 1–3, at most four requests a second, preserving colour. This follows loudness, not direction; own voice and an unavailable noise floor do not drive it. |
| Think-fast arrival | `python arrival_greeting.py` | After newly observed absence and three seconds of face-backed presence, generate and say one short greeting, then exit. A late model result or departure before speech submission stays silent. |
| Think slow aloud | `python think_slow_aloud.py 'Give me one useful thought in one short line.'` | Compact progress in the terminal, then a nonempty final answer read aloud once. Requires the Tasks integration in #9419. |
| Record and replay | `python record_replay.py record minute.json`, then `python record_replay.py replay minute.json` | Record a 60-second window of `room/presence` and `body/joint_states`, then publish the payloads at the recorded laptop-relative times to `demo/replay/room/presence` and `demo/replay/body/joint_states`. |
| New gesture from poses | `python new_gesture.py` | One small curious look made from four poses; print the body's began/over/dropped result. No human pose detector is used. |
| Clap toggles light | `python clap_light.py` | A clap-like short sound toggles the existing light setting once; a two-second cooldown suppresses another immediate toggle. A knock or dropped object can also trigger it. |

The nudge and arrival examples ignore the startup snapshot, stop on missing
presence, and reset their dwell when their local queue drops a message. After
the nod reply, the nudge requires another still-present sample with continuous
input before submitting speech. The nudge runs once per explicit invocation;
do not leave another independent nudge running alongside the product's stretch-break skill. Arrival is a simple
presence demonstration, not a replacement for the product's greeting policy.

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
  Both light examples intentionally change the lasting setting. Sound-following
  restores its starting setting on exit only if the connection survives and the
  latest setting still matches its last command. This is best effort, not an
  atomic ownership lease; a killed process or network loss can leave that setting.
  Clap toggling intentionally leaves the new setting in place.
- `body/mood` takes either a named `gesture` or a `move`. A move's frame order is
  **head pitch, head roll, base yaw, shoulder, elbow**. The native socket takes
  **encoder counts**, not degrees or joint-state radians. `new_gesture.py` shows
  small degree poses and calls `lamp.move`, which converts counts and joint signs
  (pitch positive up, yaw to the lamp’s right; 4096 counts per turn).
  Four frames 600 ms apart last 1.8 seconds, with zero first/last frames.
  Each invocation uses a distinct valid name, so an older run cannot complete it.
  The body keeps at most 64 distinct sent move names per process; a later refusal
  is reported, not retried. Native reach, speed, hand and arbitration guards
  apply; see [body moves](../../docs/body.md#moves-from-files).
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

Use client `f7dca162b6` or a later corrected version with `lamp.move` and the
#9433 `think/slow/events` contract. The shared helper subscribes before submitting
one task, matches both `task_id` and `store`, and reads the finished event's
untrusted answer. The starter never reads private `tasks/call` observations.
Loopback tests cover events before the service reply, wrong-store/wrong-task
answers, empty answers, failed/stopped/needs-input/unknown endings, and no speech
on unmatched-completion timeout. Progress prints only bounded n/kind/tool fields.
This replaces the older private-read/store-reset path; a matching bridge and
physical slow-aloud run still need qualification.
