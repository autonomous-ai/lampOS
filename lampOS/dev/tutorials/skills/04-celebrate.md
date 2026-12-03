# Celebrate

## Background

Say "I did it!" and the lamp cheers with you: a happy move, a bright light and one joyful line.
Like the pep talk, it's a Physical Skill the voice calls, its steps all at once.

**A real lamp:** every page in Part 2 needs one, with the kit on; the simulated lamp, `lm sim`, doesn't run skills yet.

Make a folder named `celebrate` with these two files.

`celebrate/SKILL.md`:

```markdown
---
name: celebrate
description: Call when the person tells you they did something they're proud of ("I did it!", "I finished it", "we won"). The lamp cheers with a happy move and a bright light, and you cheer them on yourself, in one short joyful line, in this same turn.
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
lm skill check celebrate
```

It prints:

```text
celebrate 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function celebrate.
```

```sh
lm skill push celebrate
```

It prints:

```text
pushed celebrate 1.0.0 (on)
  it moves the lamp's body; changes the light; speaks and plays sounds
```

Say **"Hey Lamp, I did it!"** You'll see a happy little move and a bright yellow light for 20
seconds, and hear one joyful line. Try `excited` for the gesture, or another colour: `warm`,
`green`, `blue`, `purple`, `orange`, `pink`.

Next → [Goodnight](05-goodnight.md)
