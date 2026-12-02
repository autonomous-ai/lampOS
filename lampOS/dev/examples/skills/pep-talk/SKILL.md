---
name: pep-talk
description: Call when the person asks for a pep talk, some encouragement or a boost before something hard ("give me a pep talk", "cheer me on", "I need a boost"). The lamp nods and warms its light, and you give the pep talk yourself, in your own words, in this same turn. Only when asked.
when: When the person asks for a pep talk, encouragement or a boost. Only when asked, never on your own.
---

# Pep talk

A **think fast** skill, from the kit's guide ([Add a skill](../../../skills.md)).
Asked for a pep talk, the lamp nods, warms its light for half a minute, and
the voice's own model gives the pep talk in the lamp's own character, in the
same turn: about a second, no agent and no program of yours running.

- **How it starts:** its function, `pep_talk`, which the voice's model calls
  when what the person said asks for it. This file's `description` says when.
- **What it does:** a nod, a warm light, and one note the model speaks from.
- **What it may use:** the body, the light and the voice (`[permissions]`).
