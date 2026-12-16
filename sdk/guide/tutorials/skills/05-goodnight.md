# Goodnight

## Background

When you leave late at night, Goodnight requests a low warm light and a rest.
The trigger's `during` sets its hours: 22:30 to 03:00.

Use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

**A real robot:** leave at night. Simulated lamp: at night, press **They leave** on its page.

Make a folder named `goodnight` with these two files.

`goodnight/SKILL.md`:

```markdown
---
name: goodnight
description: When someone leaves the desk late at night, the robot shows a low warm light for one minute and requests rest. It starts itself.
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

Try this between 22:30 and 03:00 in the robot’s local time. Start with someone present.
Leave the desk or open **Make something happen** and press **They leave**.
Check `pai echo room/presence` for `someone: false`. The simulator can take about 20 seconds to report it.

Watch for a warm level 1 light for one minute. If the light was off, it turns **on**
for that minute, then goes off again. The rest request has a separate window ending
at 06:30. The simulator can fold simply because nobody is present, so folding alone
does not prove that the rest request took effect or will last until morning.

Next → [Plan my evening](06-plan-my-evening.md)
