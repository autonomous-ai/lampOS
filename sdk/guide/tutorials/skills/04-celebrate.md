# Celebrate

## Background

Say "I did it!" and the robot cheers with you:
a happy move, a bright light and one joyful line.

Use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

Make a folder named `celebrate` with these two files.

`celebrate/SKILL.md`:

```markdown
---
name: celebrate
description: Call when the person tells you they did something they're proud of ("I did it!", "I finished it", "we won"). The robot cheers with a happy move and a bright light, and you cheer them on yourself, in one short joyful line, in this same turn.
when: When the person says they did something they're proud of. Only then.
---

# Celebrate
```

`celebrate/skill.toml`:

```toml
version = "1.0.0"
tool = "celebrate"           # asked: the voice calls it when you say you did it
needs = ["voice", "body", "light"]

[permissions]
speak = true
body = true
light = true

[[do]]
body = { gesture = "happy" }

[[do]]
light = { colour = "yellow", level = 5, for = "20s" }

[[do]]
say = "Cheer them on in one short, joyful line about what they just did. Then stop, with no question."
```

Check and push it:

```sh
pai skill check celebrate
```

It prints:

```text
celebrate 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function celebrate.
```

```sh
pai skill push celebrate
```

It prints:

```text
pushed celebrate 1.0.0 (on)
  it moves the robot's body; changes the light; speaks and plays sounds
```

As in [lesson 2](02-first-skill.md), check `pai call skills/tools` until `celebrate` appears.

**A real robot:** Say **"Hey Lamp, I did it!"**

**Full virtual lamp:** run the function directly.

```sh
pai call skills/call '{"name":"celebrate"}'
```

Look for `ok: true`, the happy move and the light. Without a relay key the simulator returns a prompt instead of speaking.

Then try the gesture `excited`, or a colour: `warm`, `green`, `blue`, `purple`, `orange`, `pink`.

Next → [Goodnight](05-goodnight.md)
