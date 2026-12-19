# Reachy Mini body

The Reachy Mini profile sets `[body].program` to
`/opt/pai/robots/reachy-mini/body/main.py`. Run it in the robot's Python
3.11+ environment instead of the serial body process. Install
NumPy, SciPy and `reachy-mini==1.16.0`. Put the
`pai-bus` binary on the service PATH. The service needs the local Pollen
daemon, the pai user's bus access and the runtime directory
`/run/pai-body`. Use a simple service with restart on failure and no
notify watchdog. Provisioning owns camera and audio handover. The program
uses local motion only, with media disabled.

| Input | Behavior |
| --- | --- |
| `voice/state` | Lean in to listen, tilt to think, add small beats to speech. Rest after 2.5 s without a fresh state. |
| `name/heard` | Raise the head and antennas for 450 ms. |
| `humans/faces/tracked` | Keep one passing id, initially the largest confident face. Ease home after 1.2 s without a face. |
| `mood/state` | Energy scales the expression. A fresh sleep indication settles the robot and interrupts playback. |
| `/run/pai-body/mood.sock` | Read named skill and SDK requests such as `{"gesture":"nod"}`. Report began, over or dropped on `body/gesture`. |

Four local `pai-bus tap` subscribers keep working during motion. No developer
bridge is needed. The body checks the name shape. Only named gestures are
accepted. Pre-cache [Pollen's recordings](https://huggingface.co/datasets/pollen-robotics/reachy-mini-emotions-library)
in the service user's Hugging Face cache. Without the cache, ordinary poses
and the `nod` used by `pai hello` still work. With no library, the head
pitches four degrees and returns, taking 0.35 s each way. A rejected
recording never triggers this fallback. Busy, unknown and over-speed requests are dropped. The v1
rotation check uses a 20 ms window and an 800°/s ceiling. Recorded gestures
start with a 0.8 s approach and play silently. Ordinary poses use a minimum
100 ms interpolation. Check physical direction, clearance and latency on
hardware before rollout.

## Test from the repository root

Use a Python 3.11+ virtual environment. Tests use a fake motion client and a
temporary bus. The integration test skips if `pai-bus` is missing.

```sh
python -m pip install numpy scipy
(cd os && cargo build --locked -p pai-bus --bin pai-bus)
export PATH="$PWD/os/target/debug:$PATH"
python -m unittest discover -s robots/reachy-mini/body -v
```
