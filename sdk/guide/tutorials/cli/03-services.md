# Call services

## Background

A service takes a JSON request and returns an answer.
`pai call` sends the request and prints the answer.

Say an exact line:

```sh
pai call voice/say '{"text":"Hello from my terminal","exact":true}' --json
```

It prints:

```text
{"outcome": "spoken"}
```

Stand the robot fully (100% in the app) and clear the space around it. Then ask for a nod:

```sh
pai call body/mood '{"gesture":"nod"}' --timeout 20
```

It prints:

```text
sent: true
played nod
```

`sent: true`: the bridge sent the request. `played nod`: the nod finished.
The first gesture stands the robot up first: about 10 s.
Ctrl-C stops the wait, not the nod.

Next → [Publish your own topic](04-your-topic.md)
