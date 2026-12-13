# Call services

## Background

A service takes a JSON request and returns an answer.
`lm call` sends the request and prints the answer.

Say an exact line:

```sh
lm call voice/say '{"text":"Hello from my terminal","exact":true}' --json
```

It prints:

```text
{"outcome": "spoken"}
```

Stand the lamp fully (100% in the app) and clear the space around it. Then ask for a nod:

```sh
lm call body/mood '{"gesture":"nod"}' --timeout 20
```

It prints:

```text
sent: true
played nod
```

`sent: true`: the bridge sent the request. `played nod`: the nod finished.
The first gesture stands the lamp up first: about 10 s.
Ctrl-C stops the wait, not the nod.

Next → [Publish your own topic](04-your-topic.md)
