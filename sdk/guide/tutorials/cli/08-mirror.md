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

A printed URL confirms the address. Check that a browser window opened and the page
loaded. In a terminal without a desktop, print the address without trying to open a browser:

```sh
pai mirror --no-open
```

It prints:

```text
http://192.168.1.42:8765/
```

Open the printed URL in a browser that can reach the robot. A loopback address
such as `127.0.0.1` works on the simulator’s computer. Open **Topics** and find `demo/team` from lesson 4,
publish a new value and check that it changes on the page to verify the live connection.
Don't turn the robot by hand to test the body view.
On a Mac, the browser needs Local Network permission too.

To show someone what your robot did, [record and share a clip](../../share-a-clip.md).

All flags: [the command reference](../../cli.md). Message fields: [topics and services](../../../reference/README.md).

See [Find your way around Mirror](../mirror-rooms.md) for the room gallery, Live inputs and pane controls.

On the simulator, try [Your first moment](../your-first-moment.md) to make the lamp respond to a focus round with Python.

Next → [What your robot senses](09-senses.md)
