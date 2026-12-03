# Move and light

## Background

The body plays named gestures or your own frames. The ring has a saved light setting;
temporary feedback can override it. Movement and light requests can be refused or overridden.

Stand the lamp fully (100% in the app) and clear its surroundings. Lesson 3's `body/mood`
call plays `nod`; `body/limits` lists available gestures and joint reach.
Try a small turn and return:

```console
$ lm move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]' --step-ms 1000 --name team-turn
played team-turn
```

Each frame is degrees from standing: **head pitch, head roll, base yaw, shoulder, elbow**.
The base reaches about ±22°; head pitch is limited, and roll is fixed. Reuse `team-turn`
like a filename: new frames replace it. The body has room for 64 custom move names.
A refusal gives a reason; do not loop or retry automatically, especially after unfolding.

Change the saved light colour:

```console
$ lm call actions/call '{"name":"light_colour","args":{"colour":"blue"}}' --json
{"ok": true, "result": {"result": "My light is blue now."}}
```

Expected: `ok: true`; wording varies if already blue, and some lamps add response fields.
This changes the person's base setting, not a temporary flash. Inspect `light/drawn` in
Mirror for the visible ring; `light/state` describes the base setting. Restore the colour
with the app when finished. For a temporary light, use Python's `lamp.light` helper.

Next → [Think fast and slow](06-think.md)
