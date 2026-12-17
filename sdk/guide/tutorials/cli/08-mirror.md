# Explore in Mirror

## Background

Mirror shows the robot live in your browser: body, camera, microphone, topics and services.
It uses the same bridge as `pai` and Python. This example uses the simulator on port 8765.

Keep your existing Mirror tab or open one with the following command.

```sh
pai mirror
```

It prints:

```text
Opening Mirror for your virtual lamp... done

If your browser didn't open, go to:
  http://127.0.0.1:8765/
```

Your address may differ. If the page didn't load, open the link yourself.
To see the address without launching a browser, use `--no-open`.

```sh
pai mirror --no-open
```

It prints:

```text
Open Mirror in your browser:
  http://127.0.0.1:8765/
```

When you redirect output, `pai mirror --no-open` writes just the URL.
Open the printed URL in a browser that can reach the robot. A loopback address
such as `127.0.0.1` works on the simulator’s computer. Find `demo/team` from lesson 4,
publish a new value and check that it changes on the page to verify the live connection.
Don't turn the robot by hand to test the body view.
On a Mac, the browser needs Local Network permission too.

All flags: [the command reference](../../cli.md). Message fields: [topics and services](../../../reference/README.md).

Next → [What your robot senses](09-senses.md)
