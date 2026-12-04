---
name: room-humidity
description: When the air at the desk has been more humid than 65 % or drier than 35 % for five minutes, the lamp says so once, in one short line of its own words; never at night, never while someone talks to it, and at most once in 30 minutes. Installed off: the sensor reads the lamp's own heat.
---
# Room humidity

When the relative humidity at the desk has been above 65 %, or below 35 %,
for five minutes (V1's lines and hold, #9608), the lamp says, in its own
words, one short, casual sentence that the air has turned humid, or dry,
with at most one practical suggestion, and no numbers, units or sensor
names.

It says it once a spell, and at most once in 30 minutes: again only after
the air has stayed under 60 % after humid, or over 40 % after dry for five
minutes. Only in the daytime (08:00 to 22:00, the lamp's local time), and
never while someone is talking to the lamp: if the moment comes then, it
waits up to ten minutes for a quiet moment, and otherwise lets it go. Only
the words: no light and no move.

**Installed off** (`install::PRODUCT_SKILLS_OFF`): the lamp's air sensor
sits inside its base and reads the lamp's own heat (its warmth lowers the
humidity it reads, `docs/air.md`), so on any lamp today it would speak of
the lamp, not the room. It comes on once the sensor reads the room (#9608).

If asked about it: "When the air here stays humid or dry for a few minutes,
I'll mention it once."
