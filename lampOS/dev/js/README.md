# lampos-kit for JavaScript

Program a lampOS lamp from JavaScript through the kit's bridge (`ws://<lamp>:8765`), the same door
the Python `lamp` library and `lm` use. Node 22 or newer, or a browser page on your own computer.
It has no dependencies: it uses the platform's own `WebSocket`.

## Set up

You need Node 22 or newer (`node --version`) and `git`. The library is not on npm yet, so
`npm install lampos-kit` finds nothing: fetch its folder from the `lamp-voice` branch and install
that in your project.

```sh
git clone --depth 1 --filter=blob:none --sparse --branch lamp-voice https://github.com/autonomous-ai/lampOS.git lampOS-kit
git -C lampOS-kit sparse-checkout set lampOS/dev/js
mkdir my-lamp && cd my-lamp
npm init -y
npm install ../lampOS-kit/lampOS/dev/js
```

npm links your project to that folder: keep `lampOS-kit`, and `git -C lampOS-kit pull` updates
the library.

Save this as `hello.mjs` in `my-lamp`:

```js
import * as lamp from "lampos-kit";

const l = await lamp.connect();   // the lamp in LAMP
console.log(await l.call("voice/say", { text: "Hello" }));
console.log(await l.call("body/mood", { gesture: "nod" }));
l.close();
```

Turn on **Connect SDK** in the app (open your lamp → `</>`), then run it with the name on your
lamp's label in place of `lamp-1a2b`:

```sh
LAMP=lamp-1a2b.local node hello.mjs
```

Your lamp says "Hello" and nods, and the program prints:

```text
{ outcome: 'spoken' }
{ sent: true }
```

No lamp? With the Python kit [installed](../README.md#1-set-up), run `lm sim` in a second
terminal and use the `LAMP=…` it prints. The simulated lamp answers the same, but nothing speaks
or moves.

## A short tour

```js
import * as lamp from "lampos-kit";

const l = await lamp.connect("lamp-xxxx.local");        // or LAMP=… in the environment
console.log(await l.latest("room/presence"));          // a topic's kept value
console.log(await l.call("voice/say", { text: "Hello" }));
for await (const gesture of l.listen("body/gesture", { seconds: 5 })) console.log(gesture);
l.publish("demo/hello", { text: "hi" });
l.close();
```

## What it gives

The same calls as the Python library, by the same names:

| Call | What |
|---|---|
| `await connect(host?, {port, timeout})` | Connects to the bridge at `host` (`$LAMP` if none); `host` may carry its own port, as `lm sim` prints it. Resolves with a `Lamp` once the bridge has said what it serves. |
| `lamp.topics()`, `lamp.services()` | What this lamp offers now: `[{topic, kind}]` and service names. |
| `await lamp.latest(topic, {timeout: 1})` | A `latest` topic's kept value, or `null`. An `event` topic keeps nothing: `null` at once. |
| `lamp.listen(topic, {seconds, timeout, queueSize: 100})` | The topic's messages, oldest first: `for await (const m of …)`. A `latest` topic gives its kept value first. Close it, `break`, or `await using` it. |
| `lamp.subscribe(topic, fn)` | Calls `fn(message)` for each message; `close()` it to stop. |
| `lamp.publish(topic, msg, {latest: false})` | Puts `msg` on the lamp's bus. `latest: true` keeps the newest for later listeners. |
| `await lamp.call(service, request, {timeout: 30})` | A service's answer. |
| `lamp.close()` | Ends the connection; listeners end, calls under way reject. |

Errors are the Python library's: `LampError`, and under it `NotConnected`, `ServiceError` (the
bridge said the call failed, in its words), `Timeout`, `UnknownService` and `UnknownTopic` (each
naming a near name when there is one). A name no topic can have is a `RangeError` at once.

What each topic holds and each service takes: [the reference](../reference/README.md), the same
catalog the tests here run through. The wire itself: [wire.md](../reference/wire.md).

## Every topic and service by name

`api` has an entry for each topic and service of the reference, for an editor to complete, as the
Python library's `lamp.api` has. Each acts on the connection last made:

```js
await lamp.connect();
const presence = await lamp.api.topics.room_presence.latest();   // typed: {someone, nobody_s, by?}
await lamp.api.services.voice_say.call({ text: "Hello" });
console.log(lamp.api.topics.room_presence.info.summary);           // what the reference says of it
```

`api.js`, `api.d.ts` and `catalog.json` are written by `dev/reference/gen.py` from the same
sources as the reference: each topic's message type comes from the lamp's Rust types. Do not edit
them by hand; `python3.12 dev/reference/gen.py --check` says whether they are current. The
package's version is the Python library's.

## Tests

```sh
LAMP_PYTHON=/path/to/python-with-the-kit node --test test/*.test.js
```

They start `python -m lamp sim --fast` on a free port and run every topic and every service of
the kit's `catalog.json` by name, as the Python library's own tests do, plus the two libraries
talking to each other on one simulated lamp.
