# How a lamp program fits together

Start with the [developer guide](README.md). Use this page to understand what a
request does and what its answer proves.

## One bridge, several ways in

Python, `lm` and browser Mirror connect to the lamp's bridge. By default,
`lamp.connect("lamp-xxxx.local")` reaches `ws://lamp-xxxx.local:8765`; substitute
your lamp's name. Connecting proves the bridge is reachable, not that every
sensor, model or actuator is ready. Discover available names with
`lamp.topics()` and `lamp.services()`.

## Topics tell; services answer requests

A [topic](reference/topics.md) carries messages to listeners. For example,
`lamp.listen("room/presence")` yields presence reports. Publishing affects the
lamp only when a program reads and acts on that topic.

A [service](reference/services.md) accepts a request and returns its defined
reply. `lamp.call("body/mood", {"gesture": "nod"})` returning `sent: true`
confirms dispatch, not movement. Speech likewise has outcomes such as `spoken`,
`dropped`, `refused` and `muted`; read the result.

## Kept values are not event history

A `latest` topic keeps its newest value for later listeners. An `event` topic
keeps no history: subscribe before the event. Unknown topic kind gives no
retention guarantee.

`lamp.publish("my/state", {"ready": True}, latest=True)` publishes retained
state. Omit `latest=True` for an event. A client-created latest topic and its
value remain after its publishers disconnect. A client-created event topic
disappears from the bridge about 10 seconds after its last publisher leaves,
unless another bus publisher keeps it present. This is topic discovery cleanup, not ten seconds of replay.

## A received value is not proof of freshness

Latest means newest retained, not necessarily recent. Python returns payloads
without source-age or upstream-loss metadata. A listener's `.dropped` counts
only its own queue losses. Treat uncertain presence as unknown, not absent.

## Motion and refusal

`lamp.move(...)` and `lamp.gesture("nod")` wait for `body/gesture` by default.
Completion reports what the body said, not an independent physical measurement.
`wait=False` returns dispatch alone.

The body enforces movement limits and may refuse because it is asleep, busy
or yielding to a hand. A longer timeout cannot override refusal. Do not
retry motion automatically or bypass guards. Reuse move names; changed frames
replace that name's move.

## Python helpers

`lamp.light("warm", 3)` requests a temporary ring light. Its `Glow` releases
with `.release()` or at the end of a `with` block. `shown` is `True` when the
ring confirms it, `False` when outranked, or `None` when unconfirmed.
`light/drawn` reports the drawn light, including temporary claims;
`light/state` is the person's base setting.

`lamp.thumbnail(frame)` makes a small greyscale image from JPEG data.
`lamp.deployed()` returns the app name provided by the launcher, or `None`.

## Body, senses and brains

A reflex is your code reacting to a topic. [Think fast](think-fast.md) asks the
chat model for words; returning text does not speak it.
[Think slow](think-slow.md) hands a task to the agent and follows its work.
Neither name guarantees latency. Keep immediate feedback independent of slow
work. An agent's answer is its report, not verified success.

## Stopping and unknown states

Ctrl-C or a timeout ends your wait; work already sent may continue on the lamp.
Closing a connection does not cancel an accepted agent task. A failed, stopped
or `needs_input` task is not success. If tracking is lost, the outcome is
unknown: check before submitting again.

## Real lamp and simulated lamp

The [simulator](sim/README.md), coming later, accepts the same client protocol. It exercises
program flow with synthetic inputs; it cannot establish real sensing, physical
clearance or device timing.

## Laptop program or lamp app?

Laptop programs run locally; deployment copies program files to run on the
lamp. Check `lm apps` for state and use `lm stop` to stop an app. By default,
exit 0 becomes `finished`. That survives bridge restarts only after its record
is saved; a failed or interrupted save can allow another run. Nonzero exits
restart with backoff. Start or redeploy to run a finished app again.
See the [CLI guide](cli.md).
