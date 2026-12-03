# Explore in Mirror

## Background

Mirror is the lamp's browser page: a live body view, camera, microphone readings,
topics and service calls. It uses the same bridge as `lm` and Python.

```console
$ lm mirror
http://192.168.1.42:8765/
```

Expected: your lamp's address and a browser opening it. If none opens, copy the address.
Plain `lm sim` shows a setup note. For Mirror, start it with
`lm sim --mirror lampOS/dev/mirror/dist` from the repository root instead, then paste
its `export LAMP=…` line in this terminal. A restarted simulator can use a new port.
To print the address only:

```console
$ lm mirror --no-open
http://192.168.1.42:8765/
```

Find `demo/team` from lesson 4 and click its row to **open to read**. Closed rows do
not request messages. Publish another value from your terminal and watch it change.
Inspect `body/joint_states` and `light/drawn` beside the body and ring views.
Stand the lamp before a gesture or gaze request; do not turn it by hand to test the drawing.

A missing camera image or quiet topic does not by itself mean the connection failed.
Run `lm doctor` to check the terminal's route. On macOS, your browser and terminal each
need Local Network permission; either can work while the other is blocked.

For all flags, see [the command reference](../../cli.md). For message fields, see
[topics and services](../../reference/README.md).

Next → [Part 2: Physical Skills](../skills/01-on-your-lamp.md)
