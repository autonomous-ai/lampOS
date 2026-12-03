# Any language: the bridge's wire

Python has the library. Any other language talks to the lamp's bridge itself: one WebSocket,
JSON messages. This page is all of it. A whole program: [hello.mjs](../examples/hello.mjs), in
Node with no packages. Use your lamp's name, or the `export LAMP=…` line `lm sim` prints:

```sh
export LAMP=lamp-1a2b.local
node examples/hello.mjs
```

It prints:

```text
topics: air/state body/gesture body/joint_states …
services: actions/call actions/tools … voice/say
room/presence: {"someone":true,"nobody_s":0,"by":"face"}
voice/say: {"outcome":"spoken"}
demo/hello: {"text":"hi","from":"node"}
```

## Connect

Open `ws://<lamp>:8765` and ask for the subprotocol `foxglove.websocket.v1`. It is
[Foxglove's WebSocket protocol](https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md),
so a Foxglove client library for your language works too. No password: the lamp takes whoever
is on its Wi-Fi once **Connect SDK** is on.

There are two kinds of message. **Text** is a JSON object with an `op`. **Binary** starts with
one byte that says what it is; every integer in it is little-endian.

## What the bridge tells you first

Three text messages, in this order:

```json
{"op": "serverInfo", "name": "lamp-bridge", "capabilities": ["clientPublish", "services"],
 "supportedEncodings": ["json"], "metadata": {}, "sessionId": "1"}
{"op": "advertise", "channels": [
  {"id": 1, "topic": "room/presence", "encoding": "json",
   "schemaName": "lamp_msgs/RoomPresence", "schemaEncoding": "jsonschema", "schema": "{}",
   "lamp_kind": "latest"}]}
{"op": "advertiseServices", "services": [{"id": 6, "name": "voice/say", "type": "voice/say"}]}
```

`advertise` lists the topics, `advertiseServices` the services (each with more fields than
shown, which you can ignore). Keep each name's `id`: ids
differ from lamp to lamp and from one connection to the next, so never write one into a program.
Later the bridge sends `advertise` again for each new topic, and
`{"op": "unadvertise", "channelIds": [28]}` for one that went.

`lamp_kind` is the lamp's own addition: a `latest` topic keeps its newest message for a new
listener, an `event` topic doesn't (`unknown`: nobody declared it).

## Listen to a topic

Pick a subscription id of your own and send:

```json
{"op": "subscribe", "subscriptions": [{"id": 1, "channelId": 1}]}
```

Each message then comes as binary. A `latest` topic sends the one it kept at once.

| Bytes | What |
|---|---|
| 1 | `1` |
| 4 | your subscription id |
| 8 | when, in nanoseconds since 1970 |
| the rest | the message, JSON |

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
request was. A slow call holds up nothing: tell answers apart by call id. When the bridge can't
carry the call, text comes instead:

```json
{"op": "serviceCallFailure", "serviceId": 6, "callId": 1, "message": "there is no such service"}
```

What each service takes and answers: [services.md](services.md).

## Publish your own topic

Pick a channel id of your own and say what you'll publish, once:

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

The bridge lists your topic to everyone, you included, at its first message. A listener that
subscribes after an `event` message has missed it. Stop with
`{"op": "unadvertise", "channelIds": [1]}`; a topic nobody publishes any more goes from the list.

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
