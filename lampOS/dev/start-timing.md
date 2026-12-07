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
   `LAMP=lamp-1a2b.local lm echo voice/mute --once` must not say `reason: sleep`. A lamp put to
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
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b 2>&1 |
    while IFS= read -r line; do echo "$(echo "$(date +%s.%N) $began" | awk '{printf "%.1f", $1-$2}') s | $line"; done
```

3. Run the timed command a second time in the same container: the repeat case.

Name the lamp (`-- lamp-1a2b`). With no name, `lm hello` moves nothing when more than one lamp on
the network has Connect SDK on, which is by design.

## Results

### 7 December 2026, kit 0.1.53, our own lamp: found in time, no nod

| run | found | nodded |
|---|---|---|
| first, clean container | 11.1 s | not played |
| again, same container | 1.0 s | not played |

The lamp had been put to sleep (`voice/mute`: `reason: sleep`), so its body dropped the nod (`gesture nod dropped: asleep` in its journal).
`lm` said only `the body gave no reason`. **The goal is not shown yet:** it needs a run with the
lamp awake.
