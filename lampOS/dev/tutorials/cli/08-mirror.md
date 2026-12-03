# Explore in Mirror

## Background

Mirror is the lamp's browser page: a live body view, camera, microphone readings,
topics and service calls. It uses the same bridge as `lm` and Python.

```sh
lm mirror
```

It prints:

```text
http://192.168.1.42:8765/
```

Expected: your lamp's address and a browser opening it. If none opens, copy the address.
`lm sim` shows a placeholder page: Mirror comes with a real lamp. To print the address only:

```sh
lm mirror --no-open
```

It prints:

```text
http://192.168.1.42:8765/
```

Find `demo/team` from lesson 4, publish another value from your terminal, and watch it
change. Inspect `body/joint_states` and `light/drawn` beside the body and ring views.
Stand the lamp before a gesture or gaze request; do not turn it by hand to test the drawing.

A missing camera image or quiet topic does not by itself mean the connection failed.
Run `lm doctor` to check the terminal's route. On macOS, your browser and terminal each
need Local Network permission; either can work while the other is blocked.

For all flags, see [the command reference](../../cli.md). For message fields, see
[topics and services](../../reference/README.md).

Next → [Part 2: Physical Skills](../skills/01-on-your-lamp.md)
