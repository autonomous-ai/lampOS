---
name: hello-skill
description: Say one short hello from the desk when the person asks the lamp to say hello from its pushed skill. A small skill to try pushing a skill from a computer with the lampos SDK. Never speaks on its own.
---

# Hello skill

The smallest skill a computer can push to its own lamp with the lampos SDK:
one short spoken hello when the person asks for it. It asks only for `speak`,
so the pairing needs the `skills` grant and the `speak` grant.

Skill push works on customer lamps from stable 11091 on (11450 today), with a
yes at the lamp; on 11048 and older every skill op is refused, "skill push is
not on this lamp". You can also try it against the fake lamp (`lamp fake`,
with its own `LAMPOS_HOME`).

Try it, then take it off:

```sh
lamp skill push os/crates/tasks/script-helper/tests/fixtures/hello-skill
lamp skill list
lamp skill remove hello-skill
```
