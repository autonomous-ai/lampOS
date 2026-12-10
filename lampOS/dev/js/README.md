# lampos-kit for JavaScript

Program a lampOS lamp from JavaScript through the kit's bridge (`ws://<lamp>:8765`), the same door
the Python `lamp` library and `lm` use. Node 22 or newer, or a browser page on your own computer.
It has no dependencies: it uses the platform's own `WebSocket`.

## Set up

**No lamp?** With the Python kit
[installed](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/dev/README.md#1-set-up),
run `lm sim --background` and use the `export LAMP=…` line it prints, here and below; `lm sim stop`
ends it. (The released kit has no `--background` yet: run `lm sim` in a second terminal.) It answers
as a lamp does and writes what the lamp would do, in the background into the file it names;
`lm mirror`, with the same `LAMP`, opens its page in your browser. Is `lm sim` on another computer
you reach over `ssh`? From yours, run `ssh -L 8765:127.0.0.1:8765 you@that-computer` (the port
`lm sim` printed, both times) and open `http://127.0.0.1:8765/`.

You need Node 22 or newer (`node --version`) and `git`.

**No Node 22?** [nvm](https://github.com/nvm-sh/nvm) installs it without `sudo` (or take it from
[nodejs.org](https://nodejs.org/en/download)). Ubuntu 24.04's own `apt` package is Node 18, too
old. Node 22.0 to 22.11 works but prints an `ExperimentalWarning` about JSON modules on each run;
22.12 and newer don't.

```sh
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.41.0/install.sh | bash
. ~/.nvm/nvm.sh && nvm install 22
```

Run both in the terminal you will use: the second line is what makes `node` found there.

**The library** is going on npm as `lampos-kit`. Once it is there, `npm install lampos-kit` in your
project is all you need. Until then (the command finds nothing), you install its folder from a
clone of this repository. **Have one already**, as from the
[start page](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/dev/README.md#1-set-up)? Use it, whatever its branch, and skip these two lines. Else
they fetch only the developer folders:

```sh
git clone --depth 1 --filter=blob:none --sparse -b lamp-voice https://github.com/autonomous-ai/lampOS
git -C lampOS sparse-checkout set lampOS/dev lampOS/sdk lampOS/docs/vi
```

Then make your project beside the clone (in the folder that holds `lampOS`: after the start page's
`cd lampOS`, that is `cd ..`):

```sh
mkdir my-lamp && cd my-lamp
npm init -y
npm install ../lampOS/lampOS/dev/js
```

npm links your project to that folder: keep the clone, and `git -C ../lampOS pull` updates the
library.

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

**In a new terminal**, before `node` or `lm`:

```sh
export PATH="$HOME/.local/bin:$PATH"   # lm
. ~/.nvm/nvm.sh                        # node, if nvm installed it
export LAMP=lamp-1a2b.local            # or the line lm sim printed
```

## A short tour

```js
import * as lamp from "lampos-kit";

const l = await lamp.connect("lamp-xxxx.local");        // or LAMP=… in the environment
console.log(await l.latest("room/presence"));          // a topic's kept value
console.log(await l.call("voice/say", { text: "Hello" }));
console.log(await l.call("actions/call", { name: "light_colour", args: { colour: "blue" } }));  // the light
for await (const gesture of l.listen("body/gesture", { seconds: 5 })) console.log(gesture);
l.publish("demo/hello", { text: "hi" });
l.close();
```

## Act when something changes

`listen` gives every message, not only the changes. The lamp says some `latest` topics again and
again with nothing new in them, so that you can tell they are still true: `room/presence` comes at
least once a second. To act on a change, keep the field you care about and compare:

```js
import * as lamp from "lampos-kit";

const l = await lamp.connect();
let was;
for await (const { someone } of lamp.api.topics.room_presence.listen()) {   // typed in TypeScript
  if (was === false && someone) console.log(await l.call("body/mood", { gesture: "nod" }));
  was = someone;
}
```

It nods once each time somebody comes back, until you stop it with Ctrl-C. On `lm sim`, play the
person from a second terminal (with the same `LAMP=…`):

```sh
lm pub room/presence '{"someone": false, "nobody_s": 90}'
lm pub room/presence '{"someone": true, "nobody_s": 0}'
```

## In a browser page

The same library runs in a page on your own computer, with no build step. Save this as
`page.html` in `my-lamp`, with your lamp's name (on `lm sim`, its `127.0.0.1:8765`):

```html
<!doctype html>
<meta charset="utf-8">
<button id="hi">Say hi</button>
<p id="who">…</p>
<script type="module">
  import * as lamp from "./node_modules/lampos-kit/src/index.js";

  const l = await lamp.connect("lamp-1a2b.local");
  document.querySelector("#hi").onclick = () => l.call("voice/say", { text: "Hi" });
  for await (const { someone } of l.listen("room/presence")) {
    document.querySelector("#who").textContent = someone ? "Someone is there" : "Nobody";
  }
</script>
```

Serve the folder, since a page opened as a file cannot load modules, then open
`http://127.0.0.1:8000/page.html` in a current Chrome, Safari or Firefox:

```sh
python3 -m http.server 8000 --bind 127.0.0.1
```

It needs no password or CORS setup because the page is on your computer: the lamp takes a browser
page served from `localhost` (or `127.0.0.1`), and its own pages, and answers any other site with
403. Keep your page on `http://`: one served over `https://` may not open the lamp's `ws://`.

## TypeScript

The types come with the library. Node 22.18 or newer runs a `.mts` file as it is. Save this as
`hello.mts` in `my-lamp`, and run `node hello.mts`:

```ts
import * as lamp from "lampos-kit";

const l = await lamp.connect();
const presence = await lamp.api.topics.room_presence.latest();   // typed: {someone, nobody_s, by?}
console.log(presence?.someone);
l.close();
```

Node only strips the types. To check them (`@types/node` is what lets your own script use `process`
and `node:` imports):

```sh
npm install -D typescript@5 @types/node@22
npx tsc --noEmit --strict --module nodenext --target es2022 --lib es2022,dom,esnext.disposable hello.mts
```

In TypeScript, `lamp.api` knows each message's type. `l.listen("room/presence")` takes any topic,
so it gives `unknown` unless you say the type: `l.listen<{ someone: boolean }>("room/presence")`.

### A typed browser page

No bundler: an import map tells the browser where `lampos-kit` is, and `tsc` makes the script. In
`my-lamp`, save this as `page.html`:

```html
<!doctype html>
<meta charset="utf-8">
<button id="hi">Say hi</button>
<p id="who">…</p>
<script type="importmap">{ "imports": { "lampos-kit": "./node_modules/lampos-kit/src/index.js" } }</script>
<script type="module" src="page.js"></script>
```

and this as `page.ts`, with your lamp's name:

```ts
import * as lamp from "lampos-kit";

await lamp.connect("lamp-1a2b.local");
document.querySelector<HTMLButtonElement>("#hi")!.onclick = () => lamp.api.services.voice_say.call({ text: "Hi" });
for await (const { someone } of lamp.api.topics.room_presence.listen()) {
  document.querySelector("#who")!.textContent = someone ? "Someone is there" : "Nobody";
}
```

Compile it (again after each change), then serve the folder as in
[the browser page above](#in-a-browser-page):

```sh
npx -p typescript@5 tsc --strict --target es2022 --module es2022 --moduleResolution bundler --lib es2022,dom,esnext.disposable page.ts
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
| `lamp.close()` | Ends the connection; listeners end (their `for await` just finishes), calls under way reject. |

Errors are the Python library's: `LampError`, and under it `NotConnected`, `ServiceError` (the
bridge said the call failed, in its words), `Timeout`, `UnknownService` and `UnknownTopic` (each
naming a near name when there is one). A name no topic can have is a `RangeError` at once.

To stop after a while, call `close()` from a timer. Loops just finish; a call still waiting rejects with
`NotConnected`, which names the service and shows your line, so catch it where you stop:

```js
import * as lamp from "lampos-kit";

const l = await lamp.connect();
setTimeout(() => l.close(), 10_000);   // stop after 10 seconds
try {
  await l.call("voice/say", { text: "Wave at me" });
  for await (const gesture of l.listen("body/gesture")) console.log(gesture);
} catch (error) {
  if (!(error instanceof lamp.NotConnected)) throw error;
  console.log(error.message);
}
```

What each topic holds and each service takes: [the reference](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/dev/reference/README.md), the same
catalog the tests here run through. The wire itself: [wire.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/dev/reference/wire.md).

## Every topic and service by name

`api` has an entry for each topic and service of the reference, for an editor to complete, as the
Python library's `lamp.api` has. Each acts on the connection last made:

```js
import * as lamp from "lampos-kit";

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
