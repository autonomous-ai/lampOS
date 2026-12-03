# The `lm` command line

Install `lm` with the [start guide](README.md), then set `LAMP` to your lamp’s label. Every command accepts `--lamp host[:port]`; `lampctl` is the same command under a longer name.

```sh
export LAMP=lamp-xxxx.local
lm --help
```

If a connection fails, check `LAMP` and run `lm doctor` with the same address.
For `lm sim`, keep its terminal open and copy its current `export LAMP=…` line;
restarting it can change the port. If a chosen port is busy, omit `--port`.

**Evidence:** except for `mirror`, `move` and `slow` below, fake captures use `lampos-kit 0.1.17`, client `f57c8bf0e6`, 2 December, with its existing test bridge/FakeBody/FakeApps; model/motion/app replies are synthetic, with no app process launched. The `slow` capture uses `lampos-kit 0.1.21`, client `bf2be1ca89`, 3 December, with a test bridge/FakeAgent and fixture progress/answer; no model was called.
The `move` capture and local `--version` output use `lampos-kit 0.1.28`, client `cec4185b14`, 3 December; the move uses its test bridge/FakeBody and does not move a lamp.
`find` injects label resolution and TCP success. The `mirror` capture uses kit 0.1.28 (`cec4185b14`), with successful address resolution/port reach injected and the browser-open request captured; no browser or lamp was contacted.
Historical read-only excerpts come from the [holder's capture](https://github.com/autonomous-ai/lampOS/issues/9443#issuecomment-7349422009):
client `452c7aba0c`, product build 17414, bridge `665d03eba7`, Mirror `08f09f9be4`. The `doctor` topic/service counts below are replaced by labelled placeholders; other captured fields are unchanged. The holder's tunnel `127.0.0.1:18765` is a capture address; use your assigned lamp's name. The Mirror example IP `192.168.1.42` is illustrative, matching the start guide; use the IP your own `lm mirror` prints. Counts, rates, versions and generated words vary.
An [earlier implementation review](https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7351747071) found startup/log handoff defects; this client includes repairs. These positive captures do not independently qualify all failure/race paths or replace that review.

## `--version` · Check your installed kit

Prints the local client version without connecting to a lamp. This capture is
from kit 0.1.28; use `lm doctor` to compare it with the lamp's library.

```console
$ lm --version
lm 0.1.28 (lampos-kit)
```

## `find` · Find lamps on this network

Resolves the label name (adding `.local`) and checks its bridge port. **Fake capture.** With no name, uses `--lamp`, `LAMP`, or Avahi's existing cache on Linux. With none available (normally on macOS), it prints a label-name hint and exits 1. `--seconds 4` gives each supplied lamp one shared budget across name lookups and all candidate addresses; each connection attempt gets only the remaining time. An in-flight OS lookup cannot be interrupted and may overrun that budget. This is not a network-wide discovery scan.

```console
$ lm find lamp-1a2b
lamp-1a2b.local  127.0.0.1
```

## `ls` · See what is available

Lists topics with their advertised types, and service names. **Real lamp; topic-list excerpt.** Use `--topics` or `--services` to narrow the list. Advertisement does not prove a service can complete a request.

```console
$ lm ls
topics:
  account/state             lamp_msgs/AccountState
  air/state                 lamp_msgs/AirState
```

## `echo` · Read a topic

Prints a message as it arrives; `--once` ends after one. **Real lamp; exit 0.** Without `--once`, Ctrl-C ends the stream. `--once` waits at most 5 seconds by default; `--timeout 2` changes the no-message wait. A latest value can be retained; events are not history. `light/state` below is the person's base setting. Use `lm echo light/drawn --once` for the light the ring reports drawing, which can differ while a temporary claim or animation is active.

```console
$ lm echo light/state --once
on: true
colour: orange
level: 2
---
```

## `hz` · Measure the arrival rate

Counts messages received by this client, not source-clock timestamps. **Real lamp; excerpt.** Holder capture ended with exit 142, not a completed bounded run. Add `--seconds 3` for a bounded run; `--window` chooses the message window. Rate and scheduling vary between runs.

```console
$ lm hz body/joint_states
average rate: 11.77 a second (window: 13)
average rate: 12.14 a second (window: 26)
average rate: 12.26 a second (window: 38)
```

## `pub` · Publish one JSON message

Sends a message on your own topic. **Fake capture.** New topics appear after the two-second rescan. Sent is not confirmed publication; known refusals fail. Native-invalid names fail before sending.

Both `pub` and `call` check JSON before connecting. Quote the whole value, use double
quotes inside it, and use finite numbers or `null`; `NaN` and `Infinity` are not JSON.

```console
$ lm pub demo/hello '{"n":1}'
sent on demo/hello
```

## `call` · Request one service result

Sends one JSON object and prints the response; inspect outcome/error fields. **Fake capture.** For a named `body/mood` gesture/move, prints `sent: true` for dispatch, then waits for the body's completion event before `played`. A drop fails with a diagnostic; see the [folded-start note](#move--play-your-own-poses) before asking for a gesture. `--no-wait` skips the body wait. `--timeout 5` bounds waiting without cancelling an accepted request.

```console
$ lm call body/mood '{"gesture":"nod"}'
sent: true
played nod
```

For `body/gaze`, stand the lamp first. On the release-candidate lamp a gaze
request while folded returns `sent: true` but causes no movement. That reply
confirms dispatch; it does not stand the lamp or confirm a visible gaze change.

## `fast` · Ask the voice model

Returns one short model answer without a separate laptop key. **Fake capture.** Requires a working `think/fast` service and `think.sock`. `--system` sets its role; `--timeout` bounds waiting. This captured answer is a fixture.

```console
$ lm fast 'Give me one useful thought.'
A tiny stretch can change your afternoon.
```

## `slow` · Follow an agent task

Prints observed `queued`, `starting` and `working` state changes, then the finished answer. After a state arrives, every 10 seconds without a state change it repeats that state with elapsed seconds since the handover reply. The client matches task ID and store on `think/slow/events`. Kit 0.1.21 also prints the agent's progress text when supplied by the bridge (#9465), or the kind/tool for other steps. Progress is sampled, not a complete tool-call history; older/disabled Tasks may supply no steps. `--timeout 600` is the default. An uncertain handover or timeout is not a reason to submit the task again. The historical holder's bridge `665d03eba7` had a slow stub; this fake capture does not qualify integrated completion.

**Fake capture, kit 0.1.21:** the fixture holds `working` for just over 10 seconds before finishing.

```console
$ lm slow 'Give me one useful thought.'
queued
starting
working
step 1: Considering one small task
step 2: reply
working, 10 s
Take a short walk, then return to one small task.
```

## `move` · Play your own poses

Submits joint offsets in degrees from standing, with a named sequence. **Fake capture, kit 0.1.28.** Order: head pitch (up), roll, yaw (lamp’s right), shoulder, elbow. Start/end at zero; total duration 1.5–10 seconds. This 2.7-second move keeps pitch/roll still and uses yaw ±15° plus shoulder/elbow ±5°. It needs 171 counts of yaw reach. The CLI waits for the body's completion event and prints `played <name>` (`played move` with the default name); drops fail. With kit 0.1.28, a reach warning appears only when a frame drives a joint past its advertised reach; an out-of-range rest pose alone no longer triggers it. A warned completion adds `, each joint as far as it reaches`. The body still enforces its own limits. `--no-wait` prints dispatch only. A move name is like a file name: reuse it; new frames replace that name, with 64 names kept until body restart.

On the tested hackathon lamp the base turns about ±22° from home (250 encoder counts each way), head pitch is about 13° up to 1° down from standing, and roll is fixed. The body refuses yaw beyond 250 counts; `body/limits` does not yet show that admission cap. Other lamps may have different limits.

A folded lamp may need 5–7 seconds to stand. On the tested lamp its first move is often dropped by the body's “a hand holds it” give-way rule, even with nobody touching it. The client diagnostic may omit that full reason. Ask the organiser to check the body before rerunning; do not automatically retry or disable the guard. A longer timeout does not override a refusal.

```console
$ lm move '[[0,0,0,0,0],[0,0,-15,5,-5],[0,0,15,-5,5],[0,0,0,0,0]]' --step-ms 900
played move
```

## `mirror` · Open the lamp’s page

Resolves the lamp's `.local` name, checks the port, then prints and opens its IP URL. **Injected capture, kit 0.1.28.** This matches the [start guide](README.md); the example IP below is illustrative. Allow the browser’s local-network prompt. This capture checks URL formatting and the browser-open request, not network reachability or browser rendering.

```console
$ lm mirror
http://192.168.1.42:8765/
```

## `forward` · Reach the lamp through this computer

In a terminal allowed macOS Local Network access, run:

```sh
lm forward lamp-1a2b.local
```

Keep it running. Copy its printed `export LAMP=127.0.0.1:<port>` into the terminal
where Python cannot reach the lamp directly. Use that address for Mirror too.
`--port 18765` chooses the local port; otherwise a free port is used. Without a target,
`forward` uses `--lamp` or `LAMP`. It listens only on this computer’s loopback address.
Ctrl-C closes the listener. Available in library 0.1.40; this is a local TCP forward,
not a change to the lamp or its permissions.

## `doctor` · Check the connection path

Checks Python/dependencies, address resolution, TCP and the bridge handshake. **Historical real-lamp excerpt; exit 0, with topic/service counts shown as placeholders.** Counts vary as running programs add topics such as `demo/*` and `tutorial/*`; use `lm ls` to see the current set. A healthy handshake does not test motors, speech or model services. This historical excerpt predates the `lampos-kit 0.1.17` version label and available lamp-version/sleep notes; do not expect identical fields today.

```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lamp 0.1.0
ok    the lamp: 127.0.0.1:18765
ok    the address is 127.0.0.1
ok    127.0.0.1:18765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, <topic count> topics, <service count> services
all good: lm ls lists what the lamp has
```

With library 0.1.40, also inspect the bridge’s advertised capabilities:

```sh
lm doctor --features
```

It lists feature names and notes missing capabilities the guide relies on. Older bridges
may report features unknown. These notes alone do not fail the check; advertised features
are not proof that a physical action works.

## `sim` · A simulated lamp, with no lamp

Runs a simulated lamp on this computer until Ctrl-C and prints the line that points `lm` and
your programs at it. Run it in one terminal, paste its line in another:

```sh
lm sim                                   # prints: export LAMP=127.0.0.1:51234
export LAMP=127.0.0.1:51234              # in a second terminal: the line it printed
lm doctor
lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'    # a clap, for a program listening
```

It has the lamp's topics and services with made-up answers, and `lm deploy` works on it; nothing
moves or speaks. `--port` fixes its port. `--mirror lampOS/dev/mirror/dist` (from the repository)
makes `lm mirror` open Mirror on it. More in [Concepts](concepts.md#real-lamp-and-simulated-lamp-lm-sim).

## `deploy` · Put a program on the lamp

Save this as `heartbeat.py`; it prints once a second without moving or speaking.

```python
import time

import lamp


def main():
    while True:
        print("Heartbeat", flush=True)
        time.sleep(1)


lamp.run(main)  # Ctrl-C ends it quietly; lm stop ends it on the lamp
```

Copies and starts a file, or a folder with `main.py`; `--entry`/`--name` override defaults. Maximum 5 MiB. `--timeout` budgets each answer after upload. A reported failed start exits nonzero; inspect `lm apps` and logs for current process state. **Fake capture.**

With the restart policy in bridge `bc96d910ed` (#9447), a program that ends
with exit 0 is **finished** and stops automatic restarts in the current bridge
session. Once the bridge saves its finished record, that state survives restart
until `lm start` or redeploy. If saving fails or shutdown interrupts it, the
program may start again. One that fails (a nonzero exit code or a crash)
starts again after 1 second, then 2, 4, and so on up to 30 seconds. A run of
at least 30 seconds resets that backoff to 1 second. Older bridges may restart
successful exits too; this policy requires the updated bridge.

For a program that should restart even after exit 0, use
`lm deploy heartbeat.py --always`. The release library supports this flag;
the historical kit 0.1.28 captures below predate it.
The launcher sets `LAMP_APP` to the deployed program's name; in Python,
`lamp.deployed()` returns it.

If it crashes, run `lm logs NAME` to see the error and `lm stop NAME` to stop
the restarts. Fix the file, then deploy it again. Deploying the same name replaces
the previous program. In `lm sim`, a redeploy or stop/start discards the previous
run's pending restart delay. An endless loop also ends with `lm stop NAME`.
If you interrupt a deploy, start, stop or removal, check `lm apps` before retrying:
Ctrl-C stops your wait, and the lamp may still finish the request.

For the focus-buddy showcase in the integration checkout, run `lm deploy lampOS/dev/showcase/focus-buddy` from the repository root (or `lm deploy dev/showcase/focus-buddy` from inside `lampOS/`).

```console
$ lm deploy heartbeat.py
deployed heartbeat: 1 file, 77 bytes, runs heartbeat.py
started heartbeat; lm logs heartbeat -f shows what it says
```

## `apps` · List deployed programs

Shows name, state (including running age), pid, restarts and last exit. With the updated bridge, state is `starting`, `running`, `restarting`, `stopping`, `finished` or `stopped`. These are fixture values, not observed processes. **Fake capture.**

```console
$ lm apps
name       state        pid   restarts  last exit
heartbeat  running 0 s  4242  0
```

## `logs` · Read app output

Prints up to 200 kept lines and exits; `-f` then follows until Ctrl-C.
Long lines are split into chunks of at most 16 KiB before decoding, on the lamp
and in `lm sim`. Only the latest 200 lines or chunks remain; reduce noisy output
or follow with `lm logs NAME -f > app.log` while reproducing a problem.
`lm logs heartbeat -f --seconds 1` sets a one-second follow/reconnect budget;
`--seconds 1` without `-f` also enables bounded following. This is not a total
command deadline: initial connection has its own budget, and fetching history
from `apps/logs` has an independent default 30-second timeout. Startup/history
can overrun the follow budget; if it has already elapsed, no lines may print.
Earlier kits could ignore `--seconds` when combined with `-f`; the historical
0.1.28 behavior includes the follow budget. Older bridges without `apps/logs`
support new lines only with `-f`. History/follow race qualification is separate
from this positive capture. **Fake capture.**

```console
$ lm logs heartbeat
[bridge] started, pid 4242
Heartbeat
```

For a one-shot app that finishes successfully on bridge `bc96d910ed`, the
bridge adds these two log lines. This is expected text checked against the
bridge source, not another live capture:

```text
[bridge] exited with code 0
[bridge] finished (exit 0): not started again until apps/start
```

These lines describe the app ending; an unbounded `lm logs NAME -f` continues
following until Ctrl-C. Use `--seconds N` for a follow/reconnect budget;
startup and history retrieval may take longer, as described above.

## `stop` · Stop an app

Stops the named app and keeps its files. **Fake capture.**
If the reply still says `stopping` or `running`, the command exits 1 and asks you
to check `lm apps` and `lm logs NAME`; it does not report the app as stopped.

```console
$ lm stop heartbeat
stopped heartbeat
```

## `start` · Start a saved app

Starts a stopped or finished app again. A reported failed start exits nonzero; check its current state with `lm apps`. **Fake capture.**

```console
$ lm start heartbeat
started heartbeat
```

## `rm` · Remove an app

Stops the named app and removes its files. **Fake capture.**

```console
$ lm rm heartbeat
removed heartbeat
```

## `skill` · Put a Physical Skill on the lamp

Checks, pushes, lists and removes a Physical Skill: a folder with `SKILL.md`, `skill.toml` and what they name, at most 512 files and 1 MiB. `check` runs the lamp's own `lamp-skills check` on it, with the lamp's own settings, and puts nothing on the lamp; `push` puts it on while the kit is on, and it stays when the kit goes off; `ls` and `rm` see only the skills the kit pushed, and `ls` says why, under its table, for one the lamp doesn't load now. Not ready or refused, `check` and `push` say why (`lm: ...`) and exit 1. It needs a real lamp: `lm sim` doesn't run skills yet. [Part 2](tutorials/skills/01-on-your-lamp.md) walks six. **Host capture, kit 0.1.41:** the real bridge, `lamp-skills` and its manage helper on a laptop, 3 December; not a lamp.

```console
$ lm skill check pep-talk
pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk.
$ lm skill push pep-talk
pushed pep-talk 1.0.0 (on)
  it moves the lamp's body; changes the light; speaks and plays sounds
$ lm skill ls
name      version  on   function  pushed
pep-talk  1.0.0    yes  pep_talk  9 s ago
$ lm skill rm pep-talk
removed pep-talk
```

## Output and exit status

Use `--json` for machine-readable **JSON Lines**: one JSON document per line,
not one document for the whole command. A successful waiting `lm call body/mood`
with a gesture prints two documents: the dispatch reply, then the matching body
completion event. Parse each line separately; `--no-wait` skips the completion
wait and its second document.

Exit status is **0** when the CLI reports no error, **1** for a failed operation,
**2** for usage, **3** for an unreachable lamp, and **130** when Ctrl-C interrupts
an unfinished one-shot command such as `call`, `move`, `slow` or `echo --once`.
Ctrl-C ends continuous `echo`, `hz` and following `logs` streams with **0**;
following logs includes `logs --seconds N`, with or without `-f`.
Multi-target `find` returns process exit **0** when at least one lamp is found,
even if other targets fail. With `--json`, inspect each result: a failed target
can carry `"exit": 3` while the overall process exits 0.
Ctrl-C ends local waiting; an already accepted move, speech or task may continue.
For the Python helpers `lamp.light`, `lamp.thumbnail` and `lamp.deployed`, see [concepts](concepts.md#python-helpers).
For whole programs, start with the [cookbook](https://github.com/autonomous-ai/lampOS/tree/first/kit-integration/lampOS/dev/examples).
