# Publish your own topic

## Background

Add your own topics under a prefix of yours, such as `demo/team`.
`--latest` keeps the last value for late listeners. Without it, a message is a one-time event.

Open Mirror, publish a value, then read it back:

```sh
lm mirror
```

It prints:

```text
http://192.168.1.42:8765/
```

```sh
lm pub demo/team '{"ready":true}' --latest
```

It prints:

```text
sent on demo/team
```

```sh
lm echo demo/team --once --timeout 2 --json
```

It prints:

```text
{"ready": true}
```

Find `demo/team` in Mirror's topic list. On `lm sim`, Mirror is a placeholder: the echo is your check.

For an event, first run `lm echo demo/team_event` in a second terminal. It waits for the topic.
Publish twice: the first publish makes the topic, and the listener may miss it.

```sh
lm pub demo/team_event '{"button":"pressed"}'
```

It prints:

```text
sent on demo/team_event
```

```sh
lm pub demo/team_event '{"button":"pressed"}'
```

It prints:

```text
sent on demo/team_event
```

The listener prints `button: pressed`, then `---`. Ctrl-C stops it.

Next → [Move and light](05-move-and-light.md)
