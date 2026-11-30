# Cheat sheet: drive a lamp from Python or JavaScript

One page, side by side. Install and a first program: [develop.md](develop.md).
Every call, grant and refusal: the SDK READMEs ([Python](../sdk/python/README.md),
[JavaScript](../sdk/js/README.md)). Angles are degrees, right and up positive.
The lamp is the person's: a refusal (`no_grant`, `rate`, `busy`, `private`,
`quiet_hours`...) is normal, so catch it.

| to | Python (`from lampos import Lamp`, in `async def`) | JavaScript (`import { Lamp } from 'lampos'`, ES module) |
|---|---|---|
| connect | `async with await Lamp.connect() as lamp:` | `const lamp = await Lamp.connect();` ... `await lamp.close();` |
| stay until it closes | `await lamp.wait_closed()` | `await lamp.closed();` |
| see what you may do | `lamp.grants`, `lamp.limits` | `lamp.grants`, `lamp.limits` |
| read state | `await lamp.get("presence", "lamp")` | `await lamp.get('presence', 'lamp')` |
| listen for an event | `await lamp.on("person.arrived", handler)` | `await lamp.on('person.arrived', handler)` |
| hear a phrase (8+ letters) | `await lamp.on("phrase.heard", h, phrases=["good night lamp"])` | `await lamp.on('phrase.heard', h, { phrases: ['good night lamp'] })` |
| speak | `await lamp.say("Hello", wait=True)` | `await lamp.say('Hello', { wait: true })` |
| light, a colour | `await lamp.light("warm", 3, 5000)` (colour, level 1-5, ms) | `await lamp.light('warm', 3, 5000)` |
| light, pixel by pixel | `await lamp.ring(pixels, for_ms=5000)` (`lamp.ring_pixels` colours) | `await lamp.ring(pixels, { forMs: 5000 })` |
| a gesture | `await lamp.gesture("nod", wait=True)` | `await lamp.gesture('nod', { wait: true })` |
| a feeling | `await lamp.express("glad", 0.5)` | `await lamp.express('glad', 0.5)` |
| hold the body | `async with lamp.lease("body"):` | `await lamp.withLease(['body'], async () => { ... })` |
| turn the head | `await lamp.look(yaw=20, pitch=5, wait=True)` (under a lease) | `await lamp.look({ yaw: 20, pitch: 5 }, { wait: true })` |
| a move of your own | `await lamp.move_poses([{"pitch": 3}, {"yaw": -3}], wait=True)` | `await lamp.movePoses([{ pitch: 3 }, { yaw: -3 }], { wait: true })` |
| stop everything of yours | `await lamp.stop()` | `await lamp.stop()` |

Gestures: `nod`, `headshake`, `greeting`, `laugh`, `shy`, `curious`, `happy`,
`surprised`, `sleepy`, `excited`... (full list in the READMEs). Feelings:
`glad`, `lively`, `low`. Light colours: `yellow`, `red`, `green`, `blue`,
`cyan`, `purple`, `orange`, `pink`, `white`, `warm`.

## Refusals

```python
from lampos.errors import LampError
try:
    await lamp.say("Hello")
except LampError as refused:      # refused.code, e.g. "no_grant", "rate" (refused.retry_ms)
    print("not now:", refused)
```

```js
import { LampError } from 'lampos';
try { await lamp.say('Hello'); }
catch (refused) { if (refused instanceof LampError) console.log('not now:', refused.message); else throw refused; }
```

## No lamp? Ways to try

- `lamp fake` (SDK installed): a fake lamp with every grant, paired at once. Give it its own `LAMPOS_HOME`.
- The virtual desktop lamp, the real lamp's door and body on a simulated one ([simulator-lamp.md](simulator-lamp.md)):
  - **Linux, from a checkout:** `tools/virtual-lamp.sh` builds the lamp's parts once (about 25 minutes the first time, cached after), then starts the lamp, its 3D page and the try-it panel and prints one page address. Needs Rust, Node 20+ and `git lfs pull` for the 3D model.
  - **Mac or Linux, in a container:** `tools/virtual-lamp-docker.sh` (Docker Desktop on a Mac). It publishes the lamp's door on `127.0.0.1:7731` and the page on `127.0.0.1:8737`, and writes a pairing for programs on this computer into `~/.lampos-virtual`: `export LAMPOS_HOME=~/.lampos-virtual/sdk`, then run any call above, or lamp-mcp. No camera or microphone in the container.
  - Both scripts are on `lamp-voice`; [simulator-lamp.md](simulator-lamp.md) has the by-hand start if you need it.

## OpenClaw as the brain

OpenClaw drives the lamp through lamp-mcp (35 tools on a pairing with every grant). Pair as a plain word, `lamp pair CODE --pin PIN --name openclaw` (letters, digits, `_` and `-`, 32 at most, else the lamp writes "a name the door doesn't write"), then add `mcp.servers.lamp` to `openclaw.json` with `lamp-mcp --home <the pairing's folder>`. Every step, with a 7-step demo on the virtual lamp: `docs/openclaw-quickstart.md` (PR #9110, not on `lamp-voice` yet: no link until it lands). OpenClaw names the tools `lamp__lamp_say`, `lamp__lamp_light`, `lamp__lamp_gesture`, `lamp__lamp_look`: the calls in the table above, as tools.
