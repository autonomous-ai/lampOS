# Goodnight

## Background

A Proactive Skill for the end of the day: when you leave your desk late at night, the lamp dims its
light and lies down to rest. The trigger's `during` keeps it to those hours, 22:30 to 03:00.

**A real lamp:** every page in Part 2 needs one, with the kit on; the simulated lamp, `lm sim`, doesn't run skills yet.

Make a folder named `goodnight` with these two files.

`goodnight/SKILL.md`:

```markdown
---
name: goodnight
description: Late in the evening, when the person leaves the desk, the lamp dims its light and lies down to rest until morning. It starts itself; nobody calls it.
---

# Goodnight
```

`goodnight/skill.toml`:

```toml
version = "1.0.0"
needs = ["eyes", "body", "light"]

[permissions]
topics = ["room/presence", "voice/state"]   # a rest waits for the voice to be quiet
body = true
light = true

[[trigger]]
topic = "room/presence"
field = "someone"
equals = false
when = "appears"            # you leave: nobody, where there was someone
during = { from = "22:30", to = "03:00" }
cooldown = "1h"

[ask]
policy = "unprompted"

[[do]]
light = { colour = "warm", level = 1, for = "1m" }

[[do]]
rest = { op = "rest", during = { from = "22:30", to = "06:30" } }
```

Check and push it:

```sh
lm skill check goodnight
```

It prints:

```text
goodnight 1.0.0: ready to push. It may use: reads room/presence, voice/state; light, body. Its triggers start it: the voice's model has no function for it.
```

```sh
lm skill push goodnight
```

It prints:

```text
pushed goodnight 1.0.0 (on)
  it moves the lamp's body; changes the light
```

After 22:30, leave your desk. When the lamp sees nobody there, you'll see its light go down to a
dim warm glow for a minute while it lies down to rest. Before 22:30, leaving does nothing.

Next → [Plan my evening](06-plan-my-evening.md)
