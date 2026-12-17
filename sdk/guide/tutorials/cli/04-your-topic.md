# Publish your own topic

## Background

Add your own topics under a prefix of yours, such as `demo/team`.
`--latest` keeps the last value for late listeners. Without it, a message is a one-time event.

Keep your Mirror tab open or use the command below to open it. This example
uses the local simulator on port 8765.

```sh
pai mirror
```

It prints:

```text
Opening Mirror for your virtual lamp... done

If your browser didn't open, go to:
  http://127.0.0.1:8765/
```

```sh
pai pub demo/team '{"ready":true}' --latest
```

It prints:

```text
sent on demo/team
```

```sh
pai echo demo/team --once --timeout 2 --json
```

It prints:

```text
{"ready": true}
```

Find `demo/team` in Mirror's topic list.

For an event, open another client terminal. If `pai sim` is running, leave its terminal
alone. Activate the same environment, use the same robot or simulator and run
`pai echo demo/team_event`. Leave it waiting for the topic. Return to the first client terminal.
If the listener suggests `demo/team`, keep the name `demo/team_event` and leave
the listener running. The first publish creates the topic. You may see a warning
that nobody listened yet. Publish again so the listener catches the event.

```sh
pai pub demo/team_event '{"button":"pressed"}'
```

It prints:

```text
sent on demo/team_event
```

```sh
pai pub demo/team_event '{"button":"pressed"}'
```

It prints:

```text
sent on demo/team_event
```

The listener prints `button: pressed`, then `---`. Ctrl-C stops it.

Next → [Move and light](05-move-and-light.md)
