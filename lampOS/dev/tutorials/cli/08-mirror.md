# Explore in Mirror

## Background

Mirror shows the lamp live in your browser: body, camera, microphone, topics and services.
It uses the same bridge as `lm` and Python.

```sh
lm mirror
```

It prints:

```text
http://192.168.1.42:8765/
```

On `lm sim`, it shows the simulated lamp. To print the address without opening a browser:

```sh
lm mirror --no-open
```

It prints:

```text
http://192.168.1.42:8765/
```

Find `demo/team` from lesson 4. Publish a new value and watch it change.
Don't turn the lamp by hand to test the body view.
On a Mac, the browser needs Local Network permission too.

All flags: [the command reference](../../cli.md). Message fields: [topics and services](../../reference/README.md).

Next → [Part 2: Physical Skills](../skills/01-on-your-lamp.md); no lamp? [Part 3: Code your lamp](../01-connect.md)
