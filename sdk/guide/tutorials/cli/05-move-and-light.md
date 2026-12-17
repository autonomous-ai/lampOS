# Move and light

## Background

The body plays named gestures and your own moves.
The ring shows the person's saved light. Programs can borrow it for a while.

This lesson uses the lamp profile. Check `pai ls --services` first. Without a compatible arm,
skip the motion step. If the robot has no `body/mood`, `pai move` reports that the lamp
five-joint move is unavailable. Without a ring, skip the light steps. If `light/state`
never appears, the read times out. Use `pai sim` to try both parts.

With `pai sim`, skip the height checks and run the move below.

Before moving a real lamp, clear the space around it, run `pai doctor` and check for
100% height in the app. A folded lamp unfolds on its first move. A saved lower height
still limits the move after it unfolds. See [lesson 3](03-services.md) or use `pai sim`
to leave the owner’s setting alone.

To turn a little and back:

```sh
pai move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]' --step-ms 1000 --name team-turn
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
                  ╱                     base yaw    + turns to the robot's right, − its left (about 22°)
       shoulder  ●                      shoulder    + lifts the lower arm, − lowers it
              ═══╧═══ base              elbow       + lifts the upper arm, − lowers it
```

[Moves and gestures](../../../python/README.md#moves-and-gestures) lists the gestures `body/mood` plays.
Reuse a move's name: new frames replace it. The body keeps only 64 names.

The simulator may start with the light on. The example below starts with it off.
Before changing the saved light colour, record the actual `on` and `colour` values
so you can restore the person's settings.

```sh
pai echo light/state --once --timeout 2 --json
```

It prints:

```text
{"on": false, "colour": "warm", "level": 1}
```

The voice’s tools are the requests it can make. Try one by asking for blue light.

```sh
pai call actions/call '{"name":"light_colour","args":{"colour":"blue"}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is blue now."}}
```

`actions/call` may also print `next` and `say` lines: they are for the voice model.

This also turns the light on. Put back the colour you noted (in place of `warm` below).

```sh
pai call actions/call '{"name":"light_colour","args":{"colour":"warm"}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is warm white now."}}
```

Run this one only if the note said `"on": false`. If it said `"on": true`, skip it and leave the light on:

```sh
pai call actions/call '{"name":"light_off","args":{}}' --json
```

It prints:

```text
{"ok": true, "result": {"result": "My light is off. The faint glow that is left shows I am still listening."}}
```

To borrow the ring, use Python's `pai.light`: it gives the ring back by itself.

Next → [Think fast](06-think-fast.md)
