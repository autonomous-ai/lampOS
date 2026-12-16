# Physical Skills on your robot

## Background

Most agents' skills are digital: email, files, the web.
A Physical Skill moves, lights up and speaks in the room.
You write one on your laptop and push it. It runs on the robot, laptop closed or not.

Use a robot or the [full virtual lamp](../../../README.md#1-set-up) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

**A real robot:** turn Connect SDK on. The simulator (`pai sim`, [Set up](../../../README.md#1-set-up))
has no voice: use `pai call skills/call`. The full virtual lamp hears and talks too once you give it a relay key
(its start script says where the key goes).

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

**Skip this step until after lesson 2.** Once you have pushed and tried `pep-talk`, remove it with this command.

```sh
pai skill rm pep-talk
```

It prints:

```text
removed pep-talk
```

Next → [Your first Physical Skill](02-first-skill.md)
