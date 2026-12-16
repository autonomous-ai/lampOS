# Cheat sheet: drive a lamp from Python or JavaScript

One page, side by side. Install and a first program: [develop.md](develop.md).
Every call, grant and refusal: the SDK READMEs ([Python](../crates/tasks/script-helper/README.md),
[JavaScript](../../sdk/js/README.md)). Angles are degrees, right and up positive.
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

## No lamp? Two ways to try

- `lamp fake` (SDK installed): a fake lamp with every grant, paired at once. Give it its own `LAMPOS_HOME`.
- The virtual desktop lamp: [simulator-lamp.md](simulator-lamp.md).
