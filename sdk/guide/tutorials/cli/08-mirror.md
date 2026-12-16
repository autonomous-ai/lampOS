# Explore in Mirror

## Background

Mirror shows the robot live in your browser: body, camera, microphone, topics and services.
It uses the same bridge as `pai` and Python.

```sh
pai mirror
```

It prints:

```text
http://192.168.1.42:8765/
```

On the simulated robot, it shows that one. To print the address without opening a browser:

```sh
pai mirror --no-open
```

It prints:

```text
http://192.168.1.42:8765/
```

Find `demo/team` from lesson 4. Publish a new value and watch it change.
Don't turn the robot by hand to test the body view.
On a Mac, the browser needs Local Network permission too.

All flags: [the command reference](../../cli.md). Message fields: [topics and services](../../../reference/README.md).

Next → [Part 2: Physical Skills](../skills/01-on-your-lamp.md); no robot? [Part 3: Code your robot](../01-connect.md)
