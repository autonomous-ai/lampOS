# Any language: the bridge's wire

Use the [JavaScript kit](../js/README.md) or [Python kit](../python/README.md) to let the library
handle the connection. To see the WebSocket messages directly, run the standalone
[hello.mjs](../examples/hello.mjs) with Node 22 or newer. It needs no npm packages.

From the repository’s `sdk/` directory, set `ROBOT` to your robot’s address
or use the `export ROBOT=…` line printed by `pai sim`. Here the simulator uses port 8765.

```sh
export ROBOT=127.0.0.1:8765
node examples/hello.mjs
```

The simulator prints these results. The lists are shortened.

```text
topics: account/state actions/coverage … body/gesture body/joint_states …
services: actions/call actions/tools … voice/say
room/presence: {"someone":true,"nobody_s":0,"by":"face"}
voice/say: {"outcome":"spoken"}
body/mood: {"sent":true}
body/gesture: {"name":"nod","state":"began"}
body/gesture: {"name":"nod","state":"over"}
demo/hello: {"text":"hi","from":"node"}
```

`room/presence` prints once for each message, so more lines of it come while the program runs.

## Connect

Open `ws://<robot>:8765` (the virtual lamp: `ws://127.0.0.1:8765`) and ask for the subprotocol `foxglove.websocket.v1`. It is
[Foxglove's WebSocket protocol](https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md),
so a Foxglove client library for your language works too. The bridge starts after setup.
Anyone on the robot's network can connect without a password or approval.
Use a trusted network. Owners can disable access with **Connect SDK** in the app.

There are two kinds of message. **Text** is a JSON object with an `op`. **Binary** starts with
one byte that says what it is; every integer in it is little-endian.

## What the bridge tells you first

Three text messages, in this order:

```json
{"op": "serverInfo", "name": "pai-bridge", "capabilities": ["clientPublish", "services"],
 "supportedEncodings": ["json"], "metadata": {}, "sessionId": "1"}
{"op": "advertise", "channels": [
  {"id": 1, "topic": "room/presence", "encoding": "json",
   "schemaName": "pai_msgs/RoomPresence", "schemaEncoding": "jsonschema", "schema": "{}",
   "lamp_kind": "latest"}]}
{"op": "advertiseServices", "services": [{"id": 6, "name": "voice/say", "type": "voice/say"}]}
```

`advertise` lists the topics, `advertiseServices` the services (each with more fields than
shown, which you can ignore). Keep each name's `id`: ids
differ from lamp to lamp and from one connection to the next, so never write one into a program.
Later the bridge sends `advertise` again for each new topic, and
`{"op": "unadvertise", "channelIds": [28]}` for one that went. A name in only one of the two
lists is only that: `body/gesture` is a topic, so a call to it fails with no such service.

`lamp_kind` is the lamp's own addition: a `latest` topic keeps its newest message for a new
listener, an `event` topic doesn't (`unknown`: nobody declared it).

## Listen to a topic

Pick a subscription id of your own (any number, used once: it is yours, apart from the bridge's
channel ids) and send, with the topic's `id` from `advertise` as `channelId`:

```json
{"op": "subscribe", "subscriptions": [{"id": 1, "channelId": 1}]}
```

Each message then comes as binary. A `latest` topic sends the one it kept at once.

| Bytes | What |
|---|---|
| 1 | `1` |
| 4 | your subscription id |
| 8 | when, in nanoseconds since 1970 (64 bits: a BigInt in JavaScript) |
| the rest | the message, JSON |

So the JSON starts at byte 13.

Stop with `{"op": "unsubscribe", "subscriptionIds": [1]}`. What each topic's message holds:
[topics.md](topics.md).

## Call a service

Pick a call id of your own and send binary:

| Bytes | What |
|---|---|
| 1 | `2` |
| 4 | the service's id |
| 4 | your call id |
| 4 | `4`, the length of the next field |
| 4 | `json` |
| the rest | the request, a JSON object |

The answer comes back the same way with `3` as its first byte, and the response where the
request was: read the length at byte 9, and the JSON starts that many bytes after byte 13. A
slow call holds up nothing: tell answers apart by call id. An answer takes a lamp's time:
`voice/say` answers when the words are spoken, seconds later. When the bridge can't carry the
call (no such service, a request that is not JSON), text comes instead:

```json
{"op": "serviceCallFailure", "serviceId": 6, "callId": 1, "message": "there is no such service"}
```

What each service takes and answers: [services.md](services.md).

## Speak, nod

```text
voice/say  {"text": "Hello"}    ->  {"outcome": "spoken"}
body/mood  {"gesture": "nod"}   ->  {"sent": true}
```

A gesture is asked of the service `body/mood`; there is no service `body/gesture`. Its answer
comes at once and only says the body took the ask. What became of it comes on the topic
`body/gesture`, an `event`, so subscribe to it before you call:

```json
{"name": "nod", "state": "began"}
{"name": "nod", "state": "over"}
```

`over`: it played. `dropped` in place of `began`: it didn't, and `why` says why. The body's own
gestures (`idle` and others) come on the same topic: go by `name`. The gestures by name:
[the Python library's list](../python/README.md#moves-and-gestures).

## Publish your own topic

Pick a channel id of your own (yours again: it may be a number the bridge uses for a channel of
its own) and say what you'll publish, once. `schemaName` must be there; any name does:

```json
{"op": "advertise", "channels": [
  {"id": 1, "topic": "demo/hello", "encoding": "json", "schemaName": "json", "lamp_kind": "latest"}]}
```

Leave `lamp_kind` out for an `event` topic. Then each message is binary:

| Bytes | What |
|---|---|
| 1 | `1` |
| 4 | your channel id |
| the rest | the message, JSON |

The bridge lists your topic to everyone, you included, at its first message, not at your
`advertise`, and under an id of its own: to hear your own topic, wait for that `advertise` and
subscribe with its `id`, not your channel id. A listener that subscribes after an `event`
message has missed it. Stop with `{"op": "unadvertise", "channelIds": [1]}`. An `event` topic
nobody publishes any more goes from the list about 10 seconds later, when the bridge sends its
`unadvertise`; a `latest` topic stays, with its value, after its program has gone.

## When something is wrong

The bridge says why in a text message; it doesn't close the connection:

```json
{"op": "status", "level": 2, "message": "there is no channel 99"}
```

Level `1` is a warning, `2` an error. Print them while you build.

## Limits

- One client: 192 subscriptions, 128 topics of its own, 16 calls under way at once.
- Only `json`. Parameters, time, assets and the connection graph are not served.
- The bridge pings every 20 seconds; WebSocket libraries answer by themselves.
- From a web page: only the lamp's own pages and pages on your own computer (`localhost`) may connect.
- A client too slow to read loses messages of `event` topics, and is warned once in a `status`.
