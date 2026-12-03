# Physical Skills on your lamp

## Background

Most agents' skills are digital: email, files, the web.
A Physical Skill moves, lights up and speaks in the room.
You write one on your laptop and push it. It runs on the lamp, laptop closed or not.

**A real lamp:** Part 2 needs one, with Connect SDK on ([Set up](../../README.md#1-set-up)).
The simulated lamp, `lm sim`, doesn't run skills yet.

List the skills the voice can call, each with its `name`, `description` and `parameters`:

```sh
lm call skills/tools
```

List the skills you pushed:

```sh
lm skill ls
```

It prints:

```text
no skills pushed from a laptop on this lamp (its own skills aren't listed here): lm skill push puts one there
```

Run one as the voice would. Stand the lamp fully and clear the space around it first:

```sh
lm call skills/call '{"name": "dance", "args": {"style": "calm"}}'
```

It answers `ok: true` as the dance starts, not when it ends.

Later, to stop a skill you pushed, remove it. The app has no switch for it.

```sh
lm skill rm pep-talk
```

It prints:

```text
removed pep-talk
```

Next → [Your first Physical Skill](02-first-skill.md)
