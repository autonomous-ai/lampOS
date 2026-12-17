# Ask and Do

## Background

**Ask** <sub>(service)</sub> for one answer. `pai call` sends a JSON request and prints the reply.
**Do** <sub>(action)</sub> lets a program on the lamp follow a job’s progress and ask it to stop.
Your laptop asks `voice/say` to speak. The lamp runs the action and reports the outcome.

Say an exact line:

```sh
pai call voice/say '{"text":"Hello from my terminal","exact":true}' --json
```

It prints:

```text
{"outcome": "spoken"}
```

With `pai sim`, skip the app and height checks and go straight to the nod command.

On a real lamp, clear the space around it and run `pai doctor` before asking for a nod.
Check the height in the app. Two messages can appear together.

- **Folded** describes the lamp’s current position. The first gesture unfolds it, which can take about 10 seconds.
- **Asked to stand at 30%** describes a saved height. Unfolding leaves that setting in place, so movements may be smaller or skipped.

For this lesson, use 100% height. If the owner prefers a lower setting, leave it alone and
use `pai sim`. Otherwise, ask the lamp by voice to stand up tall and check again before the nod.

```sh
pai call body/mood '{"gesture":"nod"}' --timeout 20
```

It prints:

```text
sent: true
played nod
```

`sent: true`: the bridge sent the request. `played nod`: the nod finished.
Ctrl-C stops the wait, not the nod.

Next → [Publish your own topic](04-your-topic.md)
