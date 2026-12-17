# Developer kit v1 · physical-ai-sdk

Build a lamp program on your laptop, see its inputs in Mirror, then run it on
the lamp. This first version brings the bridge, Mirror, the Python library and
`pai`, think fast, think slow, Physical Skills, deploy, a simulated lamp and the generated reference together.

## Think slow speech change · 3 December 2026

Kit-started slow tasks now return text/events without Task news by default,
matching think fast's text-only behavior. The raw `think/slow` request accepts
`"say": true` to permit normal spoken Task news, subject to the lamp's existing
quiet/presence gates; this does not guarantee playback. Library 0.1.48 exposes
that opt-in as `pai.think_slow(task, say=True)` and `pai slow --say`. Working
pose and light behavior are unchanged. Update Tasks and Voice together: an
older Tasks parser refuses text-only admission instead of starting a job that
may speak. Explicit speech requests retain the one-time old-parser fallback.

## Install and connect

Use Python 3.10+ and a virtual environment. The laptop and lamp must share a
trusted network. The bridge starts automatically after setup. Anyone on that
network can use it. The owner can disable SDK access in the app and
restore it there later.

Install the library with the one line in [the start page](README.md#1-set-up),
using its virtual environment setup. In that active environment:

```sh
export ROBOT=lamp-xxxx.local
pai --version
pai doctor
pai mirror
```

Replace `lamp-xxxx` with the physical label. Compare `pai --version` with the
start page’s current version. If the download fails, ask the organiser.
Installation needs internet access or the
organiser's cached wheel and dependencies. Use `import pai`. Install the kit in a separate
environment from any other package providing `pai`.

## What developers can do

| Included in v1 | Use it for |
|---|---|
| Bridge | Discover topics/services, subscribe to JSON data, publish your own topics and call services on the lamp over port 8765. `pai ls` shows the current inventory. |
| Mirror | Open the lamp's browser dashboard: 3D joint view, camera, microphone listening, heard/said captions, topic values, Publish and Call controls. Available streams depend on the lamp and its privacy settings. |
| Python + `pai` | Write reflexes with `pai.listen`; read `pai.latest`; keep your own state with `pai.publish(..., latest=True)`. Event topics do not retain a value. |
| Body and light helpers | `pai.move` and `pai.gesture` wait for body completion by default and report supplied refusal reasons. `pai.light(colour, level)` borrows the ring, released by its context manager or duration. |
| Think fast | Ask the lamp's configured chat model for a short answer. `pai.think_fast(prompt)` returns text; `persona=False` requests a plain model response. It does not speak automatically. |
| Think slow | Give the lamp's agent a task with `pai.think_slow(task, on_step=print)`. It returns text without Task news by default; opt in with `say=True` (0.1.48). It follows the task to its final answer; a lamp as shipped sends no agent steps, so `on_step` sees none there. |
| Physical Skills | New lamp behaviours with two small files and no code: `pai skill check`, `push`, `ls` and `rm` (start page, Part 2). Proactive Skills start themselves when the lamp notices something. They run on a real lamp. |
| Simulated lamp | `pai sim` stands in for a lamp on a laptop without one: topics, services, deploy. Mirror shows what it says and can read it aloud. It has no camera, microphone or Physical Skills. |
| Generated reference | Browse [topic fields and service shapes](reference/). |
| Deploy | Copy a Python file or folder to the lamp, start it, inspect its state/logs, and stop or remove it with `pai`. |

The [tutorials](guide/tutorials/) teach each call, and Part 4 of the [start page](README.md#part-4-build-full-programs)
has complete programs.

## Deploy a program

After testing your `team.py` on the assigned lamp from your laptop:

```sh
pai deploy team.py
pai apps
pai logs team
pai stop team
pai start team
```

Deploy accepts a Python file or a folder whose default entry is `main.py`, up
to 5 MiB. A program can use `pai.connect()` without a host: its `ROBOT` points
to the local lamp. `pai.deployed()` returns its app name from `PAI_APP`.

An exit 0 means **finished** and stops automatic restarts in the current bridge
session. After the bridge saves the finished record, that state survives restart
until `pai start` or another deploy. If saving fails or shutdown interrupts it,
the program may start again. A failure restarts after 1, 2, 4 … up to 30 seconds;
a run of at least 30 seconds resets that delay. Use
`pai deploy team.py --always` only when it should restart even after exit 0.
`pai logs team -f --seconds 10` follows logs for a bounded window;
`pai rm team` stops and removes the deployed program.

## Known limits and checks before use

- **Network and permissions:** mDNS and laptop-to-lamp traffic must work on the
  shared LAN. On macOS, allow Local Network for the terminal/IDE and browser;
  quit and reopen the terminal app after changing its permission.
- **Lamp-side packages:** the tested lamp runs Python 3.11 in isolated mode.
  Deploy does not install laptop dependencies; `numpy`, `requests`, `PIL` and
  `cv2` were absent on that lamp. Use `pai.thumbnail` for small JPEG previews.
- **Motion:** use an awake, standing lamp with space around it. The tested
  base admits about ±22° (250 counts); pitch has little travel and roll is
  fixed. Check that lamp's `body/limits`. A folded first move may be refused
  with “a hand holds it”; ask the organiser, without automatically resending.
  Reuse move names: the body keeps at most 64 sent names until restart.
- **Results and stopping:** raw `body/mood`/`body/gaze` delivery is not completed
  motion. Speech can continue after submission. Ctrl-C stops local waiting,
  not an already-submitted move, speech or remote task. With `say=True`, Task
  news may announce independently; avoid also speaking that answer from the program.
- **Service readiness:** fast and slow need their configured lamp-side services.
  RC2 testing found an intermittent tutorial-04 topic readback failure and an
  unavailable fast socket on that test lamp. Those results are not a claim
  that v1 has passed the release recheck; organisers must verify their chosen
  build. A lamp as shipped sends no think slow steps.
- **Topics:** a client-created event topic leaves the channel list about ten
  seconds after its last publisher leaves. A declared latest topic keeps its
  channel and value after the publisher leaves; this is not durable storage.
- **Simulated lamp:** `pai sim` has no camera, microphone or Physical Skills. Mirror can read the words aloud.
  Programs that sense the room, and Physical Skills, need a real lamp.

Ask the organiser/help desk named on your lamp card for help. Bring the label,
library version, `pai doctor` output and exact error. Clean-laptop installation, venue access and human timing remain checks for the
actual released build; these notes alone do not certify them.

## Stage the full virtual lamp before publishing

Use the renamed OS on main. The release owner creates a draft targeting the
full commit SHA of main with tag `physical-ai-sdk-<version>` from
`sdk/python/pyproject.toml`. Mark a candidate as a pre-release. From that
same checkout, run the following with Python 3.11 or later.

```sh
version=$(python3 -c 'import tomllib; print(tomllib.load(open("sdk/python/pyproject.toml","rb"))["project"]["version"])')
gh workflow run lampos-sim-bundle.yml --ref main -f tag="physical-ai-sdk-$version"
```

Check the workflow summary for the draft SHA and 14 verified assets. Each
platform (macOS arm64 and Linux x64) gets a base, voice and full archive.
Both use one MuJoCo archive. Each archive has a matching `.sha256` file.
If main moved, an upload was partial or a digest failed, keep the draft
private and reconcile the target and existing assets before retrying.
The workflow never overwrites assets. The release owner publishes manually.
After publishing, the release owner moves the sim README's `--from` pin
(`os/crates/sim/README.md`: the command and the fallback note) to the new
bundle, with `os/tools/native-sim.sh`'s fallback tag, which the note describes.

After publication, use fresh signed-out accounts on both platforms. Run the
hackathon page verbatim, including the unpinned command below.

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash
```

In another terminal, run `export ROBOT=127.0.0.1:8765`, then `pai hello`.
Check the selected version and compare the following output with the draft SHA.

```sh
cat "${XDG_CACHE_HOME:-$HOME/.cache}"/lampos-sim/bin/lamp-sim-*/COMMIT
```

Stop the simulator and repeat with `bash -s -- --full` in place of `bash`.
Check that the MuJoCo world, memory and policy start. Record both platforms
on #10936. A cached download or a pinned tag cannot prove public discovery.
