# How a lamp program fits together

A lamp has a body, senses and brains. Your program joins them through topics
and services. Start with the [first program](https://github.com/autonomous-ai/lampOS/blob/836d95399/lampOS/dev/README.md), then use this page
when deciding what to listen to, what to ask for and what an answer proves.

## Body, senses and brains

The body moves; the senses describe the room. A **reflex** is your code
reacting to a topic. **Think fast** asks the voice's chat model for an answer;
**think slow** gives the lamp's agent a task that can take several steps.

For example, a reflex can notice a change on `room/presence`.
`lamp.think_fast("Write a short welcome")` returns words, while
`lamp.think_slow("Check tomorrow's weather", on_step=print)` follows an agent's
work. Asking for a nod uses `lamp.call("body/mood", {"gesture": "nod"})`.

These are separate effects: returned words do not speak themselves or move the
body. Fast and slow depend on the lamp's configured model and agent; their
names are not latency guarantees. Keep an immediate reaction independent of a
slow answer. A slow-task timeout stops your wait, not the task on the lamp.

## One bridge, several ways in

Native lamp programs exchange topics on the lamp's bus. The bridge exposes
those topics and service calls over the network. Mirror is the browser view;
the Python `lamp` library and the `lm` command are other ways to reach it.

```mermaid
flowchart LR
    native["Native lamp programs: body, senses, brains"]
    bus["Lamp bus"]
    bridge["Bridge :8765"]
    mirror["Mirror in your browser"]
    python["Python lamp library"]
    lm["lm command"]
    native <-->|topics| bus
    bus <--> bridge
    bridge <-->|service calls| native
    mirror <--> bridge
    python <--> bridge
    lm --> python
```

For example, `lm mirror` opens Mirror, and `lamp.connect("lamp-1a2b.local")`
connects Python to the same lamp's bridge. Substitute your lamp's name.
The default connection is `ws://<lamp>:8765`, using `foxglove.websocket.v1`.

Reaching the bridge proves a connection, not that every sensor, model or
actuator is ready. Mirror's drawing is an observation aid, not proof that a
requested physical movement completed.

## Topics tell; services answer requests

A **topic** carries messages for listeners: `room/presence` describes presence,
and `body/joint_states` describes the joints. A **service** takes a request and
returns an answer. Discover what this lamp advertises with `lamp.topics()` and
`lamp.services()`; the available set can differ between lamps.

For example, `lamp.listen("room/presence")` yields payloads as they arrive.
`lamp.call("voice/say", {"text": "Hello"})` requests speech and returns its
outcome. `lamp.publish("my/topic", {"n": 1})` sends your own message onto the bus.

Publishing has an effect only if a program reads and acts on that message.
A service reply means what that service defines: for `body/mood`,
`{"sent": true}` confirms dispatch, not physical movement. Body refusal can
appear on `body/gesture`; speech can report `dropped`, `refused` or `muted`
instead of `spoken`. Read the outcome before claiming success.

## Kept values are not event history

The bridge's channel metadata has `lamp_kind`: `latest`, `event`, or unknown.
A `latest` topic keeps its newest value for a new listener. An `event` topic
has no retained history: subscribe before the event you want to observe.

For example, `lamp.latest("room/presence")` returns a kept payload, or `None`
if none arrives within its wait. `lamp.latest("voice/heard")` returns `None`
for that event topic. A later listener must not hear an old utterance again.

The Python client replays its cached value only for a declared `latest` topic.
If the kind is unknown or omitted, it does not seed a listener from its cache;
`latest()` waits for the first arriving message within its timeout, or returns
`None`. An unadvertised topic can raise `UnknownTopic`. Unknown kind does not
mean known retention, and none of these calls retrieves event history.

## A received value is not proof of freshness

“Latest” means the newest value retained, not necessarily a fresh observation.
The Python listening and latest-value APIs return payloads, without the bus's
source-age or upstream-loss metadata.

For example, `{"someone": false, "nobody_s": 60}` on `room/presence` describes
what the producer reported. `nobody_s` is how long nobody had been there when
it reported, not the age of this message. Receiving that retained value now
does not prove the room is empty now.

A listener's `.dropped` counts unread messages discarded from its own bounded
queue; it does not count losses upstream. Watching arrivals and using a local
timeout can detect silence, but cannot establish source freshness. When the
observation is uncertain, treat presence as unknown rather than absent.

## Real lamp and simulated lamp

The [MuJoCo simulator](https://github.com/autonomous-ai/lampOS/blob/4eb3401b94/lampOS/dev/sim/README.md) exposes the same protocol and topic
names, so the same client program can target a simulated lamp. From the kit
checkout, with Python 3.10 or newer, start it with:

```sh
uv run --project lampOS/dev/sim lamp-kit-sim
```

Open <http://localhost:8765> for Mirror. In a second terminal, connect your
program with `lamp.connect("localhost")`. For example, a presence reflex can
consume the scripted desk occupant, and a move can be viewed in the simulated
body. Type a line in the simulator terminal to publish it on `voice/heard`.

The room, presence and sounds are synthetic. Speech prints and uses system
speech when available; `--silent` makes it print-only. Think fast returns a
fixed greeting unless `LAMP_SIM_OPENAI_KEY` explicitly enables model requests.
Think slow is unsupported and returns `not in the sim`, even though it is
listed as a service. The sim exercises program flow, not real sensing,
physical clearance or device timing; its geometry and physical parameters
include estimates. See the simulator guide for rendering requirements.

## Laptop program or lamp app?

`python hello.py` runs your program on your laptop, with a network connection
to the lamp. Close the laptop program and its work stops; the lamp's own body,
senses and voice keep running.

`lm deploy heartbeat.py` copies a program to the lamp's app service and starts it.
A folder deploys with `main.py` by default; `--entry` chooses another file.
Inside an app, `lamp.connect()` uses the lamp-local target provided by the
launcher. Deployment copies program files, not your laptop's virtual environment.

The app supervisor is designed to restart an exited program, so a one-shot
script can run repeatedly. Use `lm stop heartbeat` to stop it while keeping its
files; `lm rm heartbeat` stops and removes it. Watch new output with `lm logs heartbeat -f`; logs are events, not a stored history. These commands require the kit's
app services. See the [CLI reference](cli.md) for captured examples: the client
has been exercised against fake services; lamp-side deployment and supervision
still await the integrated-kit run.
