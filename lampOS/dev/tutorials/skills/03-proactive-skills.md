# Proactive Skills

## Background

A Proactive Skill is a Physical Skill that starts itself when the lamp notices something: a
`[[trigger]]` on a topic, not only when you ask. This one listens to `room/presence` (Part 1's
[topics](../cli/02-topics.md)): back at your desk after five minutes away, it welcomes you back.

**A real lamp:** every page in Part 2 needs one, with the kit on; the simulated lamp, `lm sim`, doesn't run skills yet.

Make a folder named `back-at-desk` with these two files.

`back-at-desk/SKILL.md`:

```markdown
---
name: back-at-desk
description: When someone comes back to the desk after five minutes or more away, the lamp gives a small nod and a warm glow. It starts itself; nobody calls it.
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

How it starts itself: each part in turn, or nothing happens.

```text
  room/presence ──▶ [[trigger]]   someone appears after 5 minutes or more away,
                      │           at most once in 30 minutes (cooldown)
                      ▼
                    [[while]]     voice/state is resting: nobody is talking with the lamp
                      │
                      ▼
                    [ask]         the lamp may still hold back what it starts itself
                      │
                      ▼
                    [[do]]        a nod and a warm glow, all at once
```

Check and push it:

```sh
lm skill check back-at-desk
```

It prints:

```text
back-at-desk 1.0.0: ready to push. It may use: reads room/presence, voice/state; light, body. Its triggers start it: the voice's model has no function for it.
```

```sh
lm skill push back-at-desk
```

It prints:

```text
pushed back-at-desk 1.0.0 (on)
  it moves the lamp's body; changes the light
```

Watch what it listens to, then leave your desk for five minutes and come back:

```sh
lm echo room/presence
```

You'll see `someone: false` with `nobody_s` counting up while you're away, then `someone: true`
as you sit down, and the lamp nods and glows warm. Back again within half an hour: nothing, that's
the `cooldown`. Someone already there when you push it isn't welcomed; it waits for an arrival.
It says nothing: the lamp's own Welcome back says hello, and two hellos would be one too many.

Next → [Celebrate](04-celebrate.md)
