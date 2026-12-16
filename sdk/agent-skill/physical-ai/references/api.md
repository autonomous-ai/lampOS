# Services and actions

Find what is available with `pai ls --services`. On the virtual lamp, try these in order.

```sh
pai call voice/say '{"text":"Hello"}'
pai call actions/tools '{}'
pai call actions/call '{"name":"light_colour","args":{"colour":"cyan"}}'
pai echo light/state --once
```

The bridge advertises `actions/tools` and `actions/call` as services.
Look up the tool by `name` in the returned `tools` list and follow its
`parameters` when provided. Use an object for `args` even if empty.
Only invoke the specific tool the user requested. The simulator implements
the light tools. Other robots may advertise different tools.

In Python, use `pai.call(service, request)`. The result belongs to the service.
For example, `voice/say` returns an `outcome`, while an executive action can
return `{"ok": false, "error": "…"}`. Inspect those fields before reporting success.
See [desk.py](../scripts/desk.py) for a checked action and state readback.

## Motion

A request to `body/mood` with `{"gesture":"nod"}` can return `{"sent":true}`
before the body decides to play it. Use `pai.gesture` for the round trip.
For a raw client, start watching `body/gesture` **before** making the call,
match the gesture, handle `dropped`, and bound the wait. `over` means the
gesture ended. A physical interruption can end it early.

For custom moves, read `body/limits` on that robot first. Use the kit's
`pai.move` and respect the person's control. Never raise priority to
override a refusal. For a temporary light, see [patterns](patterns.md).

Consult the [bridge service reference](https://github.com/autonomous-ai/physical-ai/blob/main/sdk/reference/services.md)
for request fields, response examples and limits. A reference entry alone
does not establish access on a particular robot.
