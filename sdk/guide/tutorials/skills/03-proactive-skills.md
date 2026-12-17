# Proactive Skills

## Background

A Proactive Skill is a Physical Skill that starts itself when the robot notices something.
This one watches `room/presence`: back at your desk after five minutes away, you get a nod and a warm glow.

Use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

**A real robot:** start at your desk. On the simulated lamp’s page, open **Make something happen** to find the presence controls.
Started with `--no-page` there are no buttons; in another terminal run this, wait 5 minutes, then run it again with `1`:

```bash
"${XDG_CACHE_HOME:-$HOME/.cache}"/lampos-sim/bin/lamp-sim-*/pai-sim people 0 ~/.lampsim/native
```

In the older 0.1.106 bundle the program is named `lamp-sim`.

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

Watch presence in a terminal connected to the robot:

```sh
pai echo room/presence
```

1. Check that `someone` is true. Leave the desk or press **They leave**.
2. **Start the five-minute timer when `someone` first becomes false.** The simulator can take about 20 seconds to register a departure.
3. Stay away for at least five full minutes after that message. Let the voice finish any conversation.
4. Return or press **Someone comes**. Look for `someone: true`, a nod and a warm level 3 light for 20 seconds. A built-in greeting alone does not confirm this skill ran.

Stop the listener with Ctrl-C. After a successful run the 30-minute cooldown prevents an immediate repeat.

Next → [Celebrate](04-celebrate.md)
