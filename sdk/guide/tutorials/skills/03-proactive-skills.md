# Proactive Skills

## Background

A Proactive Skill is a Physical Skill that starts itself when the robot notices something.
This one watches `room/presence`: back at your desk after five minutes away, you get a nod and a warm glow.

Use a robot or the [full virtual lamp](../../../README.md#1-set-up) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

**A real robot:** just leave. Full virtual lamp with its page: press **They leave**, wait 5 minutes, **Someone comes**.
Started with `--no-page` there are no buttons; in another terminal run this, wait 5 minutes, then run it again with `1`:

```bash
"${XDG_CACHE_HOME:-$HOME/.cache}"/lampos-sim/bin/lamp-sim-*/lamp-sim people 0 ~/.lampsim/native
```

Make a folder named `back-at-desk` with these two files.

`back-at-desk/SKILL.md`:

```markdown
---
name: back-at-desk
description: When someone comes back to the desk after five minutes or more away, the robot gives a small nod and a warm glow. It starts itself; nobody calls it.
---

# Back at your desk
```

`back-at-desk/skill.toml`:

```toml
version = "1.0.0"
needs = ["eyes", "body", "light"]

[permissions]               # what it may read and use
topics = ["room/presence", "voice/state"]
body = true
light = true

[[trigger]]                 # how it starts: a topic, not the voice
topic = "room/presence"
field = "someone"
equals = true
when = "appears"            # someone, where there was nobody
absent_for = "5m"           # after five minutes or more away
cooldown = "30m"            # at most once in half an hour

[[while]]                   # never in the middle of a conversation
topic = "voice/state"
field = "state"
equals = "resting"

[ask]                       # the lamp may hold back what it starts itself
policy = "unprompted"

[[do]]
body = { gesture = "nod" }

[[do]]
light = { colour = "warm", level = 3, for = "20s" }
```

It starts only if each part passes, in turn:

```text
  room/presence ──▶ [[trigger]]   someone appears after 5 minutes or more away,
                      │           at most once in 30 minutes (cooldown)
                      ▼
                    [[while]]     voice/state is resting: nobody is talking with the robot
                      │
                      ▼
                    [ask]         the robot may still hold back what it starts itself
                      │
                      ▼
                    [[do]]        a nod and a warm glow, all at once
```

Check and push it:

```sh
pai skill check back-at-desk
```

It prints:

```text
back-at-desk 1.0.0: ready to push. It may use: reads room/presence, voice/state; light, body. Its triggers start it: the voice's model has no function for it.
```

```sh
pai skill push back-at-desk
```

It prints:

```text
pushed back-at-desk 1.0.0 (on)
  it moves the robot's body; changes the light
```

Watch presence, then leave your desk for five minutes and come back:

```sh
pai echo room/presence
```

Back again within 30 minutes, nothing happens: that's the `cooldown`.

Next → [Celebrate](04-celebrate.md)
