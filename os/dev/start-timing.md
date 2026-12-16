# Timing `start.sh` to a nod on a real lamp

The setup goal (#9674): one command on a clean computer, and the lamp moves in 120 s or less, with
no account step on the computer and no Docker in the developer's way. [`start-test.sh`](start-test.sh)
checks this in CI against the simulated lamp; this is the same on a real one. (The phone app's
sign-in belongs to the lamp's own setup, before this.)

## What is timed

From pressing Enter on the one command to, in its output:

| point | line | meaning |
|---|---|---|
| found | `found lamp-1a2b.local` | the kit is installed and has reached the lamp; the nod is asked next |
| nodded | `it nodded.` | the lamp says the nod has played |

The first move is between the two, so `nodded` is its upper bound.

## Steps

1. One lamp, awake, on the computer's network, with **Connect SDK** on in its app (on the lamp
   itself: `sudo lamp-setup kit on`; `kit off` after). **Check it is awake first:**
   `ROBOT=lamp-1a2b.local pai echo voice/mute --once` must not say `reason: sleep`. A lamp put to
   sleep is woken by a tap on its head, or by unmuting it in its app. Nothing published from the
   kit wakes it: the voice takes a tap only from the lamp's own controls, and its body takes
   `voice/mute` only from the voice.
2. A clean computer: here, a throwaway Ubuntu 24.04 container on the host's network. Docker only
   makes the machine clean; a developer does not need it. What a desktop already has is put in
   first and not timed: `curl`, `ip` and `.local` name lookup.

```sh
docker run --rm -it --network host -v /run/avahi-daemon/socket:/run/avahi-daemon/socket ubuntu:24.04 bash
# inside: not timed
apt-get update -qq && apt-get install -y -qq --no-install-recommends curl ca-certificates iproute2 libnss-mdns
export HOME=/tmp/new && mkdir -p $HOME    # no uv, no Python, nothing of the kit's
# timed, each output line stamped with the seconds since Enter
began=$(date +%s.%N)
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/dev/start.sh | sh -s -- lamp-1a2b 2>&1 |
    while IFS= read -r line; do echo "$(echo "$(date +%s.%N) $began" | awk '{printf "%.1f", $1-$2}') s | $line"; done
```

3. Run the timed command a second time in the same container: the repeat case.

Name the lamp (`-- lamp-1a2b`). With no name, `pai hello` moves nothing (kit 0.1.89 and older nodded a lamp
when it was the only one with Connect SDK on), which is by design.

## Results

### 9 December 2026, kit 0.1.87, our own lamp awake: 6.8 s, with the released kit

The same steps on our own lamp (the 8 December lamp), with the kit the start script pinned that day, 0.1.87,
not the earlier pin. The lamp was awake (`muted: false`) and nobody was in the room for the 10 minutes
before the run (`room/presence` every 20 s: `someone: false`). The kit was turned on for the run and off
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

### 9 December 2026, kit 0.1.58, a second team lamp: 8.7 s on a clean computer

The same steps on another lamp of ours, on the same network, awake (`voice/mute` said `muted: false`;
`pai doctor`: all good, 111 topics and 24 services). Its owner turned **Connect SDK** on in the app
before the run and off after; neither is timed. The lamp's build was not read (no ssh, and neither
`pai doctor` nor `pai` prints it), so this does not say whether it was a test build. Kit 0.1.58, the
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

### 8 December 2026, kit 0.1.56, our own lamp awake: 12 s on one lamp

- **Clean:** a new `ubuntu:24.04` container each time (not a VM), with a new empty home: no uv, no
  Python, no uv or pip cache, nothing of the kit's. `curl`, `ca-certificates`, `ip` and `.local`
  lookup were put in first, not timed. Everything else came over the network inside the timed part.
- **Clock:** starts as the one command is run; each output line is stamped. The lamp's first move
  falls between `found` and `it nodded.`, so it moved between 9 and 12.2 s on a clean computer.
- **Kit:** 0.1.56, the start script's pin on `lamp-voice` at the time.

Three containers, each with the command run twice.

| container | run | found | nodded |
|---|---|---|---|
| 1 | first, clean | 9.0 s | 12.1 s |
| 2 | first, clean | 8.9 s | 12.1 s |
| 3 | first, clean | 9.1 s | 12.2 s |
| 1 | again, warm | 0.7 s | 3.9 s |
| 2 | again, warm | 0.7 s | 3.8 s |
| 3 | again, warm | 0.8 s | 3.9 s |

The goal is 120 s. Connect SDK was turned on before the first run and off after; neither is timed.
"Nodded" is the lamp's own report of the gesture; no one timed the motion by eye. One lamp, one
network and one computer; a second lamp is above.

### 7 December 2026, kit 0.1.53, our own lamp: found in time, no nod

| run | found | nodded |
|---|---|---|
| first, clean container | 11.1 s | not played |
| again, same container | 1.0 s | not played |

The lamp had been put to sleep (`voice/mute`: `reason: sleep`), so its body dropped the nod (`gesture nod dropped: asleep` in its journal).
`pai` said only `the body gave no reason`. That run did not show the goal: it needed the lamp awake.
