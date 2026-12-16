# PhysicalAI for JavaScript

Connect to your robot from Node.js 22 or newer, TypeScript or a browser. The kit uses
the built-in WebSocket client and has no runtime dependencies.

The examples use a desk lamp. Your robot may have different parts. Start by asking
its bridge which topics you can listen to and which services you can call.

## Set up

Start in an empty project directory. Use **one** of these install commands.

If you have the **release file**, put the downloaded tarball in this directory.
Install it with the following command.

```sh
npm install ./autonomous-ai-physical-ai-0.1.113-rc.3.tgz
```

Once the release candidate is on **npm**, you can install it by name.

```sh
npm install @autonomous-ai/physical-ai@0.1.113-rc.3
```

For a **local checkout**, replace `/path/to/physical-ai` in
`npm install /path/to/physical-ai/sdk/js` with the repository path.

**With a robot**, put your computer on the same trusted network. The bridge
starts automatically after setup. Anyone on that network can control the robot.
Use the name on its label in place of the example address.

```sh
export ROBOT=lamp-1a2b.local
```

**With the simulator**, follow [Set up](../README.md#1-set-up) to install
`physical-ai-sdk` for Python. Run `pai sim` in that environment. In a second
terminal, activate the same environment and copy the simulator’s `export ROBOT=…`
line. The rc3 packages above need it. Run `pai doctor` to check the connection.
Use `pai mirror` to see the simulated lamp.

**Local checkout (rc4).** With both kits from the checkout and `pai` on your path,
Node uses the only local simulator on macOS or Linux if you have no `ROBOT` or saved choice.
Mirror shows the words from `pai say` and offers **Read aloud** in supported browsers.

## Your first program

Save this as `hello.mjs` beside `node_modules` and run `node hello.mjs`.
Run each Node example below in a separate file in the same directory.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  console.log(robot.topics());
  console.log(robot.services());
  if (robot.services().includes("voice/say")) {
    console.log(await robot.call("voice/say", { text: "Hello" }));
  }
} finally {
  robot.close();
}
```

A speaking lamp says “Hello” and returns `{ outcome: "spoken" }`. A robot
without that service still lists what it can do.

## A short tour

Save as `tour.mjs` and run `node tour.mjs`. On the simulated lamp, look for
presence and the start and end of a nod. The listener stops after five seconds.
To override `ROBOT`, pass a host to `pai.connect()`, for example
`pai.connect("127.0.0.1:8765")`. The default port is 8765.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  console.log(await robot.latest("room/presence"));
  await robot.call("body/mood", { gesture: "nod" });
  robot.publish("demo/tour", { text: "hi" });
  // The light: colour, level 1 to 5, for how long. await using / release() gives the ring back;
  // light/drawn is what the ring shows now (light/state is its base setting).
  const glow = await robot.light("blue", 3, 5);
  await glow.release();
  for await (const gesture of robot.listen("body/gesture", { seconds: 5 })) {
    console.log(gesture);
  }
} finally {
  robot.close();
}
```

## Act when something changes

Your robot may publish the same value repeatedly. To nod once when someone
returns, compare the new presence reading with the previous one. Save as
`reflex.mjs` and run `node reflex.mjs`. It waits silently for a change.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
let was;
try {
  for await (const { someone } of pai.api.topics.room_presence.listen()) {
    if (was === false && someone) await robot.call("body/mood", { gesture: "nod" });
    was = someone;
  }
} finally {
  robot.close();
}
```

With the simulator running, send these two readings from another terminal
with the same Python environment and `ROBOT` address. Look for one nod in
the simulator terminal after the second reading. Stop the listener with Ctrl-C.

```sh
pai pub room/presence '{"someone": false, "nobody_s": 90}'
pai pub room/presence '{"someone": true, "nobody_s": 0}'
```

## In a browser page

Browsers need an explicit host. Save the following as `page.html` beside
`node_modules`. Replace `lamp-1a2b.local`
with your robot’s address or just the host and port from `pai sim`, such as
`127.0.0.1:8765`.

```html
<!doctype html>
<meta charset="utf-8">
<button id="hi">Say hi</button>
<p id="who">…</p>
<script type="module">
  import * as pai from "./node_modules/@autonomous-ai/physical-ai/src/index.js";
  const robot = await pai.connect("lamp-1a2b.local");
  document.querySelector("#hi").onclick = () => robot.call("voice/say", { text: "Hi" });
  for await (const { someone } of robot.listen("room/presence")) {
    document.querySelector("#who").textContent = someone ? "Someone is there" : "Nobody";
  }
</script>
```

Serve this folder locally with `python3 -m http.server 8000 --bind 127.0.0.1`
and open `http://127.0.0.1:8000/page.html`. Check the presence text and click
**Say hi**. The simulator should log `says: Hi`. The lamp accepts pages from
localhost, 127.0.0.1 and its own origin. Other origins get a 403 response.
An HTTPS page may block connections to a `ws://` bridge.

## TypeScript

The package includes declarations. Save this as `hello.mts`. Node 22.18
or newer can run it with `node hello.mts`.

```ts
import * as pai from "@autonomous-ai/physical-ai";

const robot: pai.Robot = await pai.connect();
try {
  const presence = await pai.api.topics.room_presence.latest();
  console.log(presence?.someone);
} finally {
  robot.close();
}
```

Node strips types. To check them, run the TypeScript compiler.

```sh
npm install -D typescript@5 @types/node@22
npx tsc --noEmit --strict --module nodenext --target es2022 --lib es2022,dom,esnext.disposable hello.mts
```

### A typed browser page

Copy `page.html` to `typed.html`. Replace its entire module script with these two
scripts. Keep the button and paragraph in place.

```html
<script type="importmap">
  { "imports": { "@autonomous-ai/physical-ai": "./node_modules/@autonomous-ai/physical-ai/src/index.js" } }
</script>
<script type="module" src="page.js"></script>
```

Save this as `page.ts` and substitute your robot’s address.

```ts
import * as pai from "@autonomous-ai/physical-ai";

await pai.connect("lamp-1a2b.local");
document.querySelector<HTMLButtonElement>("#hi")!.onclick = () => pai.api.services.voice_say.call({ text: "Hi" });
for await (const { someone } of pai.api.topics.room_presence.listen()) {
  document.querySelector("#who")!.textContent = someone ? "Someone is there" : "Nobody";
}
```

Compile it after each change, [serve the folder locally](#in-a-browser-page)
and open `http://127.0.0.1:8000/typed.html`. Try **Say hi** again.

```sh
npx tsc --strict --target es2022 --module es2022 --moduleResolution bundler --lib es2022,dom,esnext.disposable page.ts
```

## What it gives

| Call | Result |
|---|---|
| `await pai.connect(host?, { port, timeout })` | A `Robot` once the bridge reports what it serves. Node reads `ROBOT`. The rc4 checkout then tries your saved robot and a single local simulator. Browsers need a host. |
| `pai.theRobot()` | The most recently connected robot. Throws `NotConnected` if there is no current connection. |
| `robot.topics()`, `robot.services()` | Topic names and kinds, and a list of service names. |
| `await robot.latest(topic, { timeout: 1 })` | The newest retained value, or `null` for an event. |
| `robot.listen(topic, { seconds, timeout, queueSize: 100 })` | An async iterator. A retained value comes first. Break out of the loop or close the iterator to stop. |
| `robot.subscribe(topic, fn)` | A subscription that calls `fn(message)` for each message until you close it. |
| `robot.publish(topic, msg, { latest: false })` | Publishes to your own topic. Set `latest: true` to retain the value for future listeners. |
| `await robot.call(service, request, { timeout: 30 })` | The service’s response. |
| `robot.close()` | Ends listeners and rejects pending calls. |

The base error is `RobotError`. Its subclasses are `NotConnected`, `ServiceError`,
`Timeout`, `UnknownService` and `UnknownTopic`. An invalid topic name raises
`RangeError`. A closed connection ends a listening loop. If you close it
during a call, handle `NotConnected`. Save as `close.mjs` and run `node close.mjs`.
It exits after ten seconds. Without a gesture it can finish silently.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
setTimeout(() => robot.close(), 10_000);
try {
  await robot.call("voice/say", { text: "Wave at me" });
  for await (const gesture of robot.listen("body/gesture")) console.log(gesture);
} catch (error) {
  if (!(error instanceof pai.NotConnected)) throw error;
  console.log(error.message);
}
```

## Every topic and service by name

`pai.api` gives editors a typed entry for every topic and service in the
[reference](../reference/README.md).
These entries use the connection returned by `pai.theRobot()`. Check
`robot.services()` to see which services your robot offers. Save as `api.mjs`
and run `node api.mjs` to print presence, its description and the speech result.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  console.log(await pai.api.topics.room_presence.latest());
  console.log(pai.api.topics.room_presence.info.summary);
  console.log(await pai.api.services.voice_say.call({ text: "Hello" }));
} finally {
  robot.close();
}
```

The [wire protocol](../reference/wire.md)
is available through `@autonomous-ai/physical-ai/wire`. The reference generator
writes `api.js`, `api.d.ts` and `catalog.json` from the same sources as the Python kit.

## Tests

From `sdk/js` in a source checkout, run `npm test` using a Python environment with the matching
kit installed. Set `PAI_PYTHON` to its interpreter if it is not `python3`.
The suite starts `python -m pai sim --fast` on a free port, checks the catalog,
and tests messages between Python and JavaScript.
