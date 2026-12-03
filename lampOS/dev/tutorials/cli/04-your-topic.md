# Publish your own topic

## Background

Your program can add topics to the same bus. Use your own prefix, such as `demo/team`,
and choose retained state (`--latest`) or a one-time event (the default).

Open Mirror, then publish a value:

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

Mirror's URL uses your lamp's address. Find `demo/team` in its topic list and watch
`ready`. Publish `{"ready":false}` to the same topic to update it.
`lm sim` shows a placeholder page with no topic list: there, the echo is your check.
`sent on` confirms transmission; the echo or Mirror checks what a listener receives.

For an event, start `lm echo demo/team_event` in a second connected terminal first, then
publish twice: the first makes the topic, and a listener may miss it. Until then the listener
says `no topic 'demo/team_event' on this lamp yet, waiting for it`, and the first publish
also notes `demo/team_event is new: nobody listened to it yet`. Both are expected.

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

Expected in the listener: `button: pressed`, then `---`. Stop it with Ctrl-C.
A client-created event topic leaves the list about 10 seconds after its last publisher
leaves. A latest topic keeps its value after the publisher leaves; it is not disk storage.

Next → [Move and light](05-move-and-light.md)
