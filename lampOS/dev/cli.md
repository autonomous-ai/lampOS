# The `lm` command line

Use `lm` to inspect the lamp and try one call before writing a program.
Install the client with the [start guide](https://github.com/autonomous-ai/lampOS/blob/first/kit-python/lampOS/dev/README.md),
then set `LAMP` to your lamp's labelled name. Every command also accepts
`--lamp host[:port]`; `lampctl` is the same command under a longer name.

```sh
export LAMP=lamp-xxxx.local
lm --help
```

**Evidence:** client `452c7aba0c`, 2 December. Fake transcripts use the existing
test bridge; their model replies and motion results are synthetic. `find` uses
an injected mDNS result; `mirror` captures the browser-open request.
Real read-only excerpts come from the [holder's capture](https://github.com/autonomous-ai/lampOS/issues/9443#issuecomment-7349422009):
product build 17414, bridge `665d03eba7`, Mirror `08f09f9be4`.
The holder's tunnel `127.0.0.1:18765` and fake port `51258` are capture addresses,
not connection settings for your laptop. Use your assigned lamp's name.
Counts, rates, versions and generated words vary.

## `find` · Find lamps on this network

Discovers advertised lamp names with mDNS; it does not choose your assigned lamp. **Fake capture.**

```console
$ lm find
lamp-1a2b.local  127.0.0.1
```

Use `--seconds 4` to listen longer. Match the physical label; an isolated network may return no lamps.

## `ls` · See what is available

Lists topics and services with their advertised types. **Real lamp; topic-list excerpt.**

```console
$ lm ls
topics:
  account/state             lamp_msgs/AccountState
  air/state                 lamp_msgs/AirState
```

Use `--topics` or `--services` to narrow the list. Advertisement does not prove a service can complete a request.

## `echo` · Read a topic

Prints a message as it arrives; `--once` ends after one. **Real lamp; exit 0.**

```console
$ lm echo light/state --once
on: true
colour: orange
level: 2
---
```

Without `--once`, Ctrl-C ends the stream. `--once` waits at most 5 seconds by default; `--timeout 2` changes the no-message wait. A latest value can be retained; events are not history.

## `hz` · Measure the arrival rate

Counts messages received by this client, not source-clock timestamps. **Real lamp; excerpt.** Holder capture ended with exit 142, not a completed bounded run.

```console
$ lm hz body/joint_states
average rate: 11.77 a second (window: 13)
average rate: 12.14 a second (window: 26)
average rate: 12.26 a second (window: 38)
```

Add `--seconds 3` for a bounded run; `--window` chooses the message window. Rate and scheduling vary between runs.

## `pub` · Publish one JSON message

Sends a message on your own topic. **Fake capture.**

```console
$ lm pub demo/hello '{"n":1}'
published on demo/hello
```

A new topic may take the bridge’s two-second rescan to appear. This client’s “published” text reports a queued send, not bridge acceptance or a consumer action; #9427 tracks the correction.

## `call` · Request one service result

Sends one JSON object and prints the response. **Fake capture.**

```console
$ lm call body/mood '{"gesture":"nod"}'
sent: true
```

`sent: true` means dispatch, not completed motion. Use `--timeout 5` to bound waiting; a local timeout does not cancel an accepted request.

## `fast` · Ask the voice model

Returns one short model answer without a separate laptop key. **Fake capture.**

```console
$ lm fast 'Give me one useful thought.'
A tiny stretch can change your afternoon.
```

Requires a working `think/fast` service and `think.sock`. `--system` sets its role; `--timeout` bounds waiting. This captured answer is a fixture.

## `slow` · Follow an agent task

Prints compact progress, then the finished answer. **Fake capture.**

```console
$ lm slow 'Give me one useful thought.'
step 1: reply
Take a short walk, then return to one small task.
```

The client matches task ID and store on `think/slow/events`. `--timeout 600` is the default. An uncertain handover or timeout is not a reason to submit the task again.

## `move` · Play your own poses

Submits joint offsets in degrees from standing, with a named sequence. **Fake capture.**

```console
$ lm move '[[0,0,0,0,0],[4,0,-3,0,0],[2,0,3,0,0],[0,0,0,0,0]]' --step-ms 600 --name cli-curious
sent: true
```

Order: head pitch (up), roll, yaw (lamp’s right), shoulder, elbow. Start/end at zero; total duration 1.5–10 seconds. The CLI prints dispatch only; body guards can still decline the move.

## `mirror` · Open the lamp’s page

Checks the port, then opens Mirror in your browser. **Fake capture.**

```console
$ lm mirror
http://127.0.0.1:51258/
```

Allow the browser’s local-network prompt. This capture proves the printed URL and launch request, not browser rendering.

## `doctor` · Check the connection path

Checks Python/dependencies, address resolution, TCP and the bridge handshake. **Real lamp; exit 0.**

```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lamp 0.1.0
ok    the lamp: 127.0.0.1:18765
ok    the address is 127.0.0.1
ok    127.0.0.1:18765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 14 services
all good: lm ls lists what the lamp has
```

A healthy handshake does not test motors, speech or model services. On failure, follow the printed fix; macOS terminal and browser permissions are separate.

## Deploy and manage apps · pending implementation

`deploy`, `apps`, `logs`, `start`, `stop` and `rm` are being added in #9418.
They are not commands in the client used for these captures. Their examples and
observed outputs will be added from the published implementation before the
end-to-end guide run; do not infer flags or a deployment procedure from this page.

## Output and exit status

Use `--json` for machine-readable output. Exit status is **0** for success,
**1** for a failed operation, **2** for usage and **3** for an unreachable lamp.
Ctrl-C ends local waiting; an already accepted move, speech or task may continue.
For whole programs, start with the [cookbook](https://github.com/autonomous-ai/lampOS/tree/third/kit-examples-9418/lampOS/dev/examples).
