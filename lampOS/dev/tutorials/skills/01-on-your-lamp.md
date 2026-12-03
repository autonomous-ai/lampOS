# Physical Skills on your lamp

## Background

Most agents' skills are digital: email, files, the web. Your lamp is a physical agent: its Physical
Skills move, light up and speak in the room. You write one on your laptop, check and push it from
there, and it runs on the lamp, laptop closed or not.

**A real lamp:** every page in Part 2 needs one, with the kit on (Connect SDK,
[Set up](../../README.md#1-set-up)); the simulated lamp, `lm sim`, doesn't run skills yet.
On it, each command here fails with `no service 'skills/…' on this lamp`. You can still write the files.

See what the voice can call: one function for each Physical Skill a person can ask for.

```sh
lm call skills/tools
```

Expected: `tools:`, one entry per skill, with its `name` (`dance`, `light_scene`, …), what it's for
(`description`) and what it takes (`parameters`). Proactive Skills start themselves, so most
aren't listed.

See the Physical Skills you pushed from your laptop:

```sh
lm skill ls
```

It prints:

```text
no skills pushed from a laptop on this lamp (its own skills aren't listed here): lm skill push puts one there
```

None yet; the next page pushes one.

Run one as the voice would. Stand the lamp fully and clear the space around it, then:

```sh
lm call skills/call '{"name": "dance", "args": {"style": "calm"}}'
```

Expected: `ok: true` and the note the voice would speak from. The answer means the dance started,
not that it ended: the lamp dances on after it.

Later, take off one you pushed (the lamp's own are never removed this way):

```sh
lm skill rm pep-talk
```

It prints:

```text
removed pep-talk
```

With nothing of that name pushed, it says `no skill pep-talk pushed from the developer kit` and exits 1.

The app has no switch to turn off a skill you pushed: to stop one, take it off with `lm skill rm`.

Next → [Your first Physical Skill](02-first-skill.md)
