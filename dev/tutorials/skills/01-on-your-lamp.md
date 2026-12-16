# Physical Skills on your robot

## Background

Most agents' skills are digital: email, files, the web.
A Physical Skill moves, lights up and speaks in the room.
You write one on your laptop and push it. It runs on the robot, laptop closed or not.

**A real robot:** turn Connect SDK on. The [simulated robot](../../README.md#1-set-up)
has no voice: use `pai call skills/call`.

List the skills the voice can call, each with its `name`, `description` and `parameters`:

```sh
pai call skills/tools
```

List the skills you pushed:

```sh
pai skill ls
```

It prints:

```text
no skills pushed from a laptop on this robot (its own skills aren't listed here): pai skill push puts one there
```

Run one as the voice would. Stand the robot fully and clear the space around it first:

```sh
pai call skills/call '{"name": "dance", "args": {"style": "calm"}}'
```

It answers `ok: true` as the dance starts, not when it ends.

Later, to stop a skill you pushed, remove it. The app has no switch for it.

```sh
pai skill rm pep-talk
```

It prints:

```text
removed pep-talk
```

Next → [Your first Physical Skill](02-first-skill.md)
