# Goodnight

## Background

A Proactive Skill: leave your desk late at night, and the robot dims its light and lies down to rest.
The trigger's `during` sets its hours: 22:30 to 03:00.

Use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

**A real robot:** leave at night. Simulated lamp: at night, press **They leave** on its page.

Make a folder named `goodnight` with these two files.

`goodnight/SKILL.md`:

```markdown
---
name: goodnight
description: Late in the evening, when the person leaves the desk, the robot dims its light and lies down to rest until morning. It starts itself; nobody calls it.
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
pai skill check goodnight
```

It prints:

```text
goodnight 1.0.0: ready to push. It may use: reads room/presence, voice/state; light, body. Its triggers start it: the voice's model has no function for it.
```

```sh
pai skill push goodnight
```

It prints:

```text
pushed goodnight 1.0.0 (on)
  it moves the robot's body; changes the light
```

To try it, leave your desk after 22:30.

Next → [Plan my evening](06-plan-my-evening.md)
