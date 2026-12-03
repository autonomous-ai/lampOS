# Call services

## Background

A service accepts a JSON request and returns an answer. What that answer proves depends
on the service: dispatch, spoken words and completed movement are different outcomes.

Say an exact line:

```sh
lm call voice/say '{"text":"Hello from my terminal","exact":true}' --json
```

It prints:

```text
{"outcome": "spoken"}
```

Expected: `spoken` after speech. If the lamp is muted or refuses the line, the command
reports that outcome and fails. A timeout does not prove the line was never spoken.

Stand the lamp fully (100% in the app), clear space around it, then ask for a nod:

```sh
lm call body/mood '{"gesture":"nod"}' --timeout 20
```

It prints:

```text
sent: true
played nod
```

`sent: true` means dispatched. `played nod` means the body reported completion.
A folded, held or busy lamp may drop the request instead; read the reason and do not
retry automatically. Ctrl-C stops waiting; work already accepted can continue.

Next → [Publish your own topic](04-your-topic.md)
