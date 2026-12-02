# The `lm` command line

Install `lm` with the [start guide](README.md), then set `LAMP` to your lamp’s label. Every command accepts `--lamp host[:port]`; `lampctl` is the same command under a longer name.

```sh
export LAMP=lamp-xxxx.local
lm --help
```

**Evidence:** except for `slow` below, fake captures use `lampos-kit 0.1.17`, client `f57c8bf0e6`, 2 December, with its existing test bridge/FakeBody/FakeApps; model/motion/app replies are synthetic, with no app process launched. The `slow` capture uses `lampos-kit 0.1.21`, client `bf2be1ca89`, 3 December, with a test bridge/FakeAgent and fixture progress/answer; no model was called.
`find` injects label resolution and TCP success; `mirror` captures the browser-open request.
Historical read-only excerpts are unchanged from the [holder's capture](https://github.com/autonomous-ai/lampOS/issues/9443#issuecomment-7349422009):
client `452c7aba0c`, product build 17414, bridge `665d03eba7`, Mirror `08f09f9be4`. The holder's tunnel `127.0.0.1:18765` and fake port `58273` are capture addresses; use your assigned lamp's name. Counts, rates, versions and generated words vary.
An [earlier implementation review](https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7351747071) found startup/log handoff defects; this client includes repairs. These positive captures do not independently qualify all failure/race paths or replace that review.

## `find` · Find lamps on this network

Resolves the label name (adding `.local`) and checks its bridge port. **Fake capture.** With no name, uses `--lamp`, `LAMP`, or Avahi's existing cache on Linux. With none available (normally on macOS), it prints a label-name hint and exits 1. `--seconds 4` sets each port attempt's timeout; this is not a network-wide discovery scan.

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

Prints a message as it arrives; `--once` ends after one. **Real lamp; exit 0.** Without `--once`, Ctrl-C ends the stream. `--once` waits at most 5 seconds by default; `--timeout 2` changes the no-message wait. A latest value can be retained; events are not history.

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

```console
$ lm pub demo/hello '{"n":1}'
sent on demo/hello
```

## `call` · Request one service result

Sends one JSON object and prints the response; inspect outcome/error fields. **Fake capture.** For a named `body/mood` gesture/move, prints `sent: true` for dispatch, then waits for the body's completion event before `played`. A drop fails with a reason. `--no-wait` skips the body wait. `--timeout 5` bounds waiting without cancelling an accepted request.

```console
$ lm call body/mood '{"gesture":"nod"}'
sent: true
played nod
```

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

Submits joint offsets in degrees from standing, with a named sequence. **Fake capture.** Order: head pitch (up), roll, yaw (lamp’s right), shoulder, elbow. Start/end at zero; total duration 1.5–10 seconds. This 2.7-second move keeps pitch/roll still and uses yaw ±15° plus shoulder/elbow ±5°. It needs 171 counts of yaw reach. The CLI waits for the body's completion event and prints `played <name>` (`played move` with the default name); drops fail, reach limits warn. `--no-wait` prints dispatch only. A move name is like a file name: reuse it; new frames replace that name, with 64 names kept until body restart.

```console
$ lm move '[[0,0,0,0,0],[0,0,-15,5,-5],[0,0,15,-5,5],[0,0,0,0,0]]' --step-ms 900 --name cli-curious
played cli-curious
```

## `mirror` · Open the lamp’s page

Checks the port, then opens Mirror in your browser. **Fake capture.** Allow the browser’s local-network prompt. This capture proves the printed URL and launch request, not browser rendering.

```console
$ lm mirror
http://127.0.0.1:58273/
```

## `doctor` · Check the connection path

Checks Python/dependencies, address resolution, TCP and the bridge handshake. **Real lamp; exit 0.** A healthy handshake does not test motors, speech or model services. This historical excerpt predates the `lampos-kit 0.1.17` version label and available lamp-version/sleep notes; do not expect identical fields today.

```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lamp 0.1.0
ok    the lamp: 127.0.0.1:18765
ok    the address is 127.0.0.1
ok    127.0.0.1:18765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 14 services
all good: lm ls lists what the lamp has
```

## `deploy` · Put a program on the lamp

Save this as `heartbeat.py`; it prints once a second without moving or speaking.

```python
import time
while True:
    print("Heartbeat", flush=True)
    time.sleep(1)
```

Copies and starts a file, or a folder with `main.py`; `--entry`/`--name` override defaults. Maximum 5 MiB; the supervisor restarts exits. `--timeout` budgets each answer after upload. A reported failed start exits nonzero; inspect `lm apps` and logs for current process state. **Fake capture.**

For the focus-buddy showcase in the integration checkout, run `lm deploy lampOS/dev/showcase/focus-buddy` from the repository root (or `lm deploy dev/showcase/focus-buddy` from inside `lampOS/`).

```console
$ lm deploy heartbeat.py
deployed heartbeat: 1 file, 77 bytes, runs heartbeat.py
started heartbeat; lm logs heartbeat -f shows what it says
```

## `apps` · List deployed programs

Shows name, state (including running age), pid, restarts and last exit. These are fixture values, not observed processes. **Fake capture.**

```console
$ lm apps
name       state        pid   restarts  last exit
heartbeat  running 0 s  4242  0
```

## `logs` · Read app output

Prints up to 200 kept lines and exits; `-f` then follows until Ctrl-C, or `--seconds 1` follows for one second. Older bridges without `apps/logs` support new lines only with `-f`. History/follow race qualification is separate from this positive capture. **Fake capture.**

```console
$ lm logs heartbeat
[bridge] started, pid 4242
Heartbeat
```

## `stop` · Stop an app

Stops the named app and keeps its files. **Fake capture.**

```console
$ lm stop heartbeat
stopped heartbeat
```

## `start` · Start a saved app

Requests another start of the deployed app. A reported failed start exits nonzero; check its current state with `lm apps`. **Fake capture.**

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

## `skill` · Add a skill the voice can call

Checks, pushes, lists and removes a skill folder: `SKILL.md`, `skill.toml` and what they name, at most 512 files and 1 MiB. `check` runs the lamp's `lamp-skills check` on it, with the lamp's own settings, and installs nothing: the packed size, a name or a function another skill there has, every rule a push meets; `push` puts it on while the kit is on, and it stays when the kit goes off; `ls` and `rm` see only the skills the kit pushed, and `ls` says why under its table for one the lamp does not load now (`NAME: not loaded: ...`). Not ready or refused, `check` and `push` say why on stderr (`lm: ...`) and exit 1. With none pushed, `ls` says `no skills pushed from the kit on this lamp: lm skill push puts one there`. The [skills chapter](skills.md) walks two examples. **Host capture:** the real bridge, `lamp-skills` and its manage helper on a laptop (3 Dec), not yet a lamp; `ls` said `0 s ago` there.

```console
$ lm skill check pep-talk
pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk.
$ lm skill push pep-talk
pushed pep-talk 1.0.0 (on)
  it moves the lamp's body; changes the light; speaks and plays sounds
$ lm skill ls
name      version  on   function  pushed
pep-talk  1.0.0    yes  pep_talk  3 min ago
$ lm skill rm pep-talk
removed pep-talk
```

## Output and exit status

Use `--json` for machine-readable output. Exit status is **0** when the CLI reports no error, **1** for a failed operation, **2** for usage and **3** for an unreachable lamp.
Ctrl-C ends local waiting; an already accepted move, speech or task may continue.
For whole programs, start with the [cookbook](https://github.com/autonomous-ai/lampOS/tree/third/kit-examples-9418/lampOS/dev/examples).
