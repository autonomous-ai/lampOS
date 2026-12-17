# Publish your own topic

## Background

Add your own topics under a prefix of yours, such as `demo/team`.
`--latest` keeps the last value for late listeners. Without it, a message is a one-time event.

Open Mirror, publish a value, then read it back:

```sh
pai mirror
```

It prints:

```text
http://192.168.1.42:8765/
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

In Mirror, open **Inspector** and find `demo/team` under **Topics**.

For an event, open another client terminal. If `pai sim` is running, leave its terminal
alone. Activate the same environment, set `ROBOT` to the same address and run
`pai echo demo/team_event`. Leave it waiting for the topic. Return to the first client terminal.
Publish twice: the first publish makes the topic, and the listener may miss it.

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
