# Publish your own topic

## Background

Your program can add topics to the same bus. Use your own prefix, such as `demo/team`,
and choose retained state (`--latest`) or a one-time event (the default).

Open Mirror, then publish a value. On the simulator, start it with
`lm sim --mirror lampOS/dev/mirror/dist` from the repository root first; plain `lm sim`
serves a setup note. Keep the printed `LAMP` address in this terminal.

```console
$ lm mirror
http://192.168.1.42:8765/
$ lm pub demo/team '{"ready":true}' --latest
sent on demo/team
$ lm echo demo/team --once --timeout 2 --json
{"ready": true}
```

Mirror's URL uses your lamp's address. Find `demo/team` in its topic list, click its
row to **open to read**, and watch `ready`. Publish `{"ready":false}` with `--latest`
to the same topic to update it.
`sent on` confirms transmission; the echo or Mirror checks what a listener receives.

For an event, start `lm echo demo/team_event` in a second connected terminal first, then
publish twice: the first makes the topic, and a listener may miss it.

```console
$ lm pub demo/team_event '{"button":"pressed"}'
sent on demo/team_event
$ lm pub demo/team_event '{"button":"pressed"}'
sent on demo/team_event
```

Expected in the listener: `button: pressed`, then `---`. Stop it with Ctrl-C.
A client-created event topic leaves the list about 10 seconds after its last publisher
leaves. A latest topic keeps its value after the publisher leaves; it is not disk storage.

Next → [Move and light](05-move-and-light.md)
