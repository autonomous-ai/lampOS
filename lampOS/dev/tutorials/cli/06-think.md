# Think fast and slow

## Background

Fast thinking asks the lamp's chat model for a short answer. Slow thinking gives its
agent a task and follows it to completion. Both need the lamp's model configuration.

```console
$ lm fast 'Give me one short desk-break tip.' --timeout 30
Stand up and stretch your shoulders.
```

Expected: a text answer; the wording varies. Fast thinking returns text without speaking it.
Add `--no-persona` for a plain model response instead of the lamp's character.

```console
$ lm slow 'Suggest three ways to organise my desk.' --timeout 90
```

Expected: task states such as `queued`, `starting` or `working`, any reported `step N: ...` lines,
then the final answer. Some tasks report no steps. The agent can use tools, and task
notifications may speak; use a task you want it to carry out.

Timeout or Ctrl-C stops this terminal's wait, not the remote task. Work may continue;
do not automatically resubmit it. A missing model or agent produces an error instead.

Next → [Explore in Mirror](07-mirror.md)
