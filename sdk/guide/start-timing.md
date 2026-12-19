# Timing the PhysicalAI CLI installer

Measure from pressing Enter on the [install command](../../README.md#set-up-your-robot)
to the last line, `pai mirror`. The installer lists nearby robots. It never selects
one, starts the simulator or asks the robot to move. Repeat in the same home
directory to measure a warm install. [The Ubuntu check](../start-test.sh)
allows 120 seconds for each run.

## 17 December 2026 · macOS with the released 0.1.113rc4 CLI

| Run | Install reported done | Last line |
|---|---:|---:|
| Clean home | 9.433 s | 22.829 s |
| Same home, second run | 0.308 s | 1.524 s |

These are single runs with no robots detected. The timer used a monotonic clock
from launching `curl | sh` to reading each output line. The script was served
over loopback from the working tree, so the public redirect and its network
latency are excluded. The first home had no uv, installed PhysicalAI SDK or cached packages.
Both runs used the system PATH and included the PATH hint.

The Ubuntu 24.04 container check took 6.557 s and 1.685 s with a locally built
0.1.113rc5 wheel. Those figures time the script from local stdin through exit,
excluding the wheel build and download of the installer.

## Historical measurements on real lamps

Earlier installers accepted a lamp name and requested a nod. The results below
measure that earlier behavior. They include motion and use a different endpoint.

The old test used a clean Ubuntu 24.04 container with host networking, curl,
iproute2 and libnss-mdns. The tester verified the lamp was awake, passed its
label to the installer and timestamped the output from launch to `found` and
`it nodded.` The second run reused the same container.

### 9 December 2026, PhysicalAI SDK 0.1.87, our own lamp awake: 6.8 s, with the released PhysicalAI SDK

The same steps on our own lamp (the 8 December lamp), with the PhysicalAI SDK version the start script pinned that day, 0.1.87,
not the earlier pin. The lamp was awake (`muted: false`) and nobody was in the room for the 10 minutes
before the run (`room/presence` every 20 s: `someone: false`). SDK access was turned on for the run and off
after, and the bridge was `inactive` before and after. One `ubuntu:24.04` container, clean as above, run
twice; the lamp named on the command line.

| run | found | nodded |
|---|---|---|
| first, clean | 4.6 s | 6.8 s |
| again, warm | 0.8 s | 3.0 s |

The goal is 120 s: it holds, by more than ten times. One container and one run each, not three, on
one network and one computer.

The figures are read from the run's own stamped output, kept in
[tutorials/evidence/start-timing-0.1.87-20261209.txt](tutorials/evidence/start-timing-0.1.87-20261209.txt)
(the lamp's name replaced). Its `== start` and `== end` stamps are one clock and its idle and run stamps another, seven hours apart (Vietnam time and UTC); the seconds in the tables are the script's own, not read from either clock.

### 9 December 2026, PhysicalAI SDK 0.1.58, a second team lamp: 8.7 s on a clean computer

The same steps on another lamp of ours, on the same network, awake (`voice/mute` said `muted: false`;
diagnostics passed for 111 topics and 24 services). Its owner enabled SDK access in the app
before the run and disabled it afterward. Neither action was timed. The CLI did not print the lamp's build and we did not
use SSH to check it, so we cannot tell whether it was a test build. PhysicalAI SDK 0.1.58, the
start script's pin on `lamp-voice` at the time. One `ubuntu:24.04` container, clean as above, run
twice; the lamp named on the command line.

| run | found | nodded |
|---|---|---|
| first, clean | 5.6 s | 8.7 s |
| again, warm | 0.9 s | 4.1 s |

The goal is 120 s: it holds on both lamps, by more than ten times. One container and one run each,
not three: a second lamp, not a second set of runs.

The figures are read from the run's own stamped output, kept in
[tutorials/evidence/start-timing-second-lamp-20261209.txt](tutorials/evidence/start-timing-second-lamp-20261209.txt)
(the lamp's name and address replaced).

### 8 December 2026, PhysicalAI SDK 0.1.56, our own lamp awake: 12 s on one lamp

- **Clean:** a new `ubuntu:24.04` container each time (not a VM), with a new empty home: no uv, no
  Python, no uv or pip cache, nothing of the PhysicalAI SDK's. `curl`, `ca-certificates`, `ip` and `.local`
  lookup were put in first, not timed. Everything else came over the network inside the timed part.
- **Clock:** starts as the one command is run; each output line is stamped. The lamp's first move
  falls between `found` and `it nodded.`, so it moved between 9 and 12.2 s on a clean computer.
- **PhysicalAI SDK:** 0.1.56, the start script's pin on `lamp-voice` at the time.

Three containers, each with the command run twice.

| container | run | found | nodded |
|---|---|---|---|
| 1 | first, clean | 9.0 s | 12.1 s |
| 2 | first, clean | 8.9 s | 12.1 s |
| 3 | first, clean | 9.1 s | 12.2 s |
| 1 | again, warm | 0.7 s | 3.9 s |
| 2 | again, warm | 0.7 s | 3.8 s |
| 3 | again, warm | 0.8 s | 3.9 s |

The goal is 120 s. The timing excludes enabling SDK access before the first run and disabling it afterward.
"Nodded" is the lamp's own report of the gesture; no one timed the motion by eye. One lamp, one
network and one computer; a second lamp is above.

### 7 December 2026, PhysicalAI SDK 0.1.53, our own lamp: found in time, no nod

| run | found | nodded |
|---|---|---|
| first, clean container | 11.1 s | not played |
| again, same container | 1.0 s | not played |

The lamp had been put to sleep (`voice/mute`: `reason: sleep`), so its body dropped the nod (`gesture nod dropped: asleep` in its journal).
The CLI said only `the body gave no reason`. That run did not show the goal: it needed the lamp awake.
