# The `lm` command line

Install `lm` with the [start guide](https://github.com/autonomous-ai/lampOS/blob/first/kit-python/lampOS/dev/README.md), then set `LAMP` to your lamp’s label. Every command accepts `--lamp host[:port]`; `lampctl` is the same command under a longer name.

```sh
export LAMP=lamp-xxxx.local
lm --help
```

**Evidence:** fake captures use client `836d95399`, 2 December, with the existing
test bridge; model/motion/app replies are synthetic and no app process is launched. `find` uses
an injected mDNS result; `mirror` captures the browser-open request.
Real read-only excerpts come from the [holder's capture](https://github.com/autonomous-ai/lampOS/issues/9443#issuecomment-7349422009):
client `452c7aba0c`, product build 17414, bridge `665d03eba7`, Mirror `08f09f9be4`.
The holder’s tunnel `127.0.0.1:18765` and fake port `54528` are capture addresses; use your assigned lamp’s name. Counts, rates, versions and generated words vary.

## `find` · Find lamps on this network

Discovers advertised lamp names with mDNS; it does not choose your assigned lamp. **Fake capture.** Use `--seconds 4` to listen longer. Match the physical label; an isolated network may return no lamps.

```console
$ lm find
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

Sends one JSON object and prints the response. Inspect the outcome/error payload even on exit 0: raw call success means a protocol reply, not application success. **Fake capture.** `sent: true` means dispatch, not completed motion. Use `--timeout 5` to bound waiting; a local timeout does not cancel an accepted request.

```console
$ lm call body/mood '{"gesture":"nod"}'
sent: true
```

## `fast` · Ask the voice model

Returns one short model answer without a separate laptop key. **Fake capture.** Requires a working `think/fast` service and `think.sock`. `--system` sets its role; `--timeout` bounds waiting. This captured answer is a fixture.

```console
$ lm fast 'Give me one useful thought.'
A tiny stretch can change your afternoon.
```

## `slow` · Follow an agent task

Prints compact progress, then the finished answer. **Fake capture.** The client matches task ID and store on `think/slow/events`. `--timeout 600` is the default. An uncertain handover or timeout is not a reason to submit the task again. The holder’s bridge `665d03eba7` still has a slow stub; real completion needs the integrated #9433 bridge.

```console
$ lm slow 'Give me one useful thought.'
step 1: reply
Take a short walk, then return to one small task.
```

## `move` · Play your own poses

Submits joint offsets in degrees from standing, with a named sequence. **Fake capture.** Order: head pitch (up), roll, yaw (lamp’s right), shoulder, elbow. Start/end at zero; total duration 1.5–10 seconds. This 2.7-second move keeps pitch/roll still and uses yaw ±15° plus shoulder/elbow ±5°. It needs 171 counts of yaw reach. The CLI prints dispatch only; body guards can still decline it.

```console
$ lm move '[[0,0,0,0,0],[0,0,-15,5,-5],[0,0,15,-5,5],[0,0,0,0,0]]' --step-ms 900 --name cli-curious
sent: true
```

## `mirror` · Open the lamp’s page

Checks the port, then opens Mirror in your browser. **Fake capture.** Allow the browser’s local-network prompt. This capture proves the printed URL and launch request, not browser rendering.

```console
$ lm mirror
http://127.0.0.1:54528/
```

## `doctor` · Check the connection path

Checks Python/dependencies, address resolution, TCP and the bridge handshake. **Real lamp; exit 0.** A healthy handshake does not test motors, speech or model services. On failure, follow the printed fix; macOS terminal and browser permissions are separate.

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

Copies and starts a file, or a folder with `main.py`; `--entry`/`--name` override defaults. Maximum 5 MiB; the app supervisor restarts exits. Requires installed app services. **Fake capture.**

```console
$ lm deploy heartbeat.py
deployed heartbeat: 1 file, 77 bytes, runs heartbeat.py
started heartbeat; lm logs heartbeat -f shows what it says
```

## `apps` · List deployed programs

Shows app state and process information. These rows are fixture values, not observed processes. **Fake capture.**

```console
$ lm apps
name       state    pid   started               restarts  last_exit
heartbeat  running  4242  2026-12-02T22:00:00Z  0
```

## `logs` · Watch new app output

`--seconds` bounds waiting (default 3); `-f` follows until Ctrl-C. Past lines are not replayed. **Fake capture.**

```console
$ lm logs heartbeat --seconds 1
Heartbeat
```

## `stop` · Stop an app

Stops the named app and keeps its files. **Fake capture.**

```console
$ lm stop heartbeat
stopped heartbeat
```

## `start` · Start a saved app

Starts the named deployed app again. **Fake capture.**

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

Checks, pushes, lists and removes a skill folder: `SKILL.md`, `skill.toml` and what they name, at most 512 files and 1 MiB. `check` runs the lamp's `lamp-skills check` on it and installs nothing; `push` puts it on, in developer mode, and it stays when developer mode goes off; `ls` and `rm` see only the skills the kit pushed. Not ready or refused, `check` and `push` say why on stderr (`lm: ...`) and exit 1. With none pushed, `ls` says `no skills pushed from the kit on this lamp: lm skill push puts one there`. The [skills chapter](skills.md) walks two examples. **Not a capture:** the check's line is `lamp-skills check` run on the kit's `pep-talk`; the rest shows the bridge's answers as `lm` prints them.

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

Use `--json` for machine-readable output. Exit status is **0** when the CLI reports no error,
**1** for a failed operation, **2** for usage and **3** for an unreachable lamp.
Ctrl-C ends local waiting; an already accepted move, speech or task may continue.
For whole programs, start with the [cookbook](https://github.com/autonomous-ai/lampOS/tree/third/kit-examples-9418/lampOS/dev/examples).
