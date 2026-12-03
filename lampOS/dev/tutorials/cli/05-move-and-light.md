# Move and light

## Background

The body plays named gestures or your own frames. The ring has a saved light setting;
temporary feedback can override it. Movement and light requests can be refused or overridden.

Stand the lamp fully (100% in the app) and clear its surroundings. Lesson 3's `body/mood`
call plays `nod`; `body/limits` gives each joint's reach, in servo counts, and
[Moves and gestures](../../python/README.md#moves-and-gestures) names the gestures.
Try a small turn and return:

```sh
lm move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]' --step-ms 1000 --name team-turn
```

It prints:

```text
played team-turn
```

Each frame is five joints' degrees from standing:

```text
  [ head pitch, head roll, base yaw, shoulder, elbow ]

              elbow ●─────────● head    head pitch  + looks up (about 13°), − down (about 1°)
                   ╱                    head roll   fixed
                  ╱                     base yaw    + turns to the lamp's right, − its left (about 22°)
       shoulder  ●                      shoulder    + lifts the lower arm, − lowers it
              ═══╧═══ base              elbow       + lifts the upper arm, − lowers it
```

Reuse `team-turn` like a filename: new frames replace it. The body has room for 64 custom move
names. A refusal gives a reason; do not loop or retry automatically, especially after unfolding.

Change the saved light colour. It is the person's own setting, so note it first:

```sh
lm echo light/state --once --timeout 2 --json
```

It prints:

```text
{"on": false, "colour": "warm", "level": 1}
```

```sh
lm call actions/call '{"name":"light_colour","args":{"colour":"blue"}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is blue now."}}
```

Expected: `ok: true`; wording varies if already blue, and some lamps add response fields.
This changes the person's base setting, not a temporary flash, and turns the light on if it
was off. Inspect `light/drawn` in Mirror for the visible ring; `light/state` describes the
base setting. When finished, put back what you noted: its colour (in place of `warm` below),
then `light_off` only if it was off.

```sh
lm call actions/call '{"name":"light_colour","args":{"colour":"warm"}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is warm white now."}}
```

```sh
lm call actions/call '{"name":"light_off","args":{}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is off. The faint glow that is left shows I am still listening."}}
```

For a temporary light, use Python's `lamp.light` helper: it gives the ring back by itself.

Next → [Think fast](06-think-fast.md)
