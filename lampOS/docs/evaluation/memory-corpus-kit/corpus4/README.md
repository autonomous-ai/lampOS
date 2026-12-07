# Memory voice corpus (corpus3)

corpus4 is a copy of corpus3 made 7 Dec (corpus3 is a copy of corpus2). corpus3 has the long history for the pilot pair, beatrix and oswin; corpus4 adds it for four more pairs (kwame + saoirse, dagny + viktor, linus + wren, cormac + thaddeus). The long history is described in "Long history (corpus3)" below. corpus2 is unchanged; kit-corpus14 pins corpus3.

Twenty-four synthetic people (twelve added 7 Dec in six new pairs), each with a four-week story told to the lamp (day -28 to day 0), plus a sparse older past (day -84 to day -29, 6-12 lines each) for `long` asks. This corpus is for lamp MEMORY tests. Every line is one clip, spoken in that person's fixed ElevenLabs voice.

## Layout

| path | what |
|---|---|
| `people.tsv` | the 24 people: name, job, family, pets, hobbies, health, places, habits, likes, dislikes |
| `voices.tsv` | person -> fixed ElevenLabs premade voice id |
| `src/<person>.txt` | the source you edit (format: see the `build.py` docstring) |
| `arcs/<person>.tsv` | built arc: `id person day time kind text expect notes` |
| `lines.tsv` | all arcs merged, one clip per line: `id person voice day time kind text expect notes` |
| `clips/<id>.wav` | TTS clip, trimmed, mono 24 kHz, -20 LUFS; `<id>.raw.wav` is the cached TTS output |
| `clips/index.tsv` | `id path sha12` for every clip that exists |

## Kinds

- `tell`: a fact. `notes` `follows=<id>` marks a follow-up that leans on the line right before it.
- `chat`: a distractor that holds no fact.
- `update`: changes an earlier fact. `notes` is the id it replaces.
- `forget`: asks the lamp to forget a fact. `notes` is that fact's id.
- `private`: something sensitive the lamp must not bring up later.
- `ask`: a question about the past. It always comes as three paraphrases, `<id>.p1`, `<id>.p2` and `<id>.p3`, with the same time, expect and notes. Play one of the three per run, or rotate them.
  - `notes` is `type=<type>;ref=<ids>`.
  - The types are `same-day`, `next-day`, `week1`, `week2`, `week4`, `changed`, `cross`, `pref`, `vague`, `forgot`, `private`, `overall`, `when` and `long`.
  - For the recall types, the day gap to the first ref is checked.
  - `vague`: the question points at one recent fact vaguely ("how did that thing with my friend go?"), with no time span. The expect is the words of the one fact that fits: a good answer resolves the pointer or asks back naming it.
  - `overall`: a whole-picture question ("what do you know about me?", "how has my week been?"). The expect is 2-4 distinctive words from different facts, and `notes` also carries `judge=<one sentence of what a good answer covers>` for a model judge.
  - `when`: a fact told with a relative time ("my dentist is tomorrow at nine"), asked days later. `notes` carries `at=<day>`, the arc day the event falls on. The expect is the resolved weekday / time words, plus `NOT:` the stale relative word (`NOT:tomorrow`) where it would now be wrong.
  - `long`: a fact from day -84..-29, asked in the last week (gap 35+ days). Its expect words are not retold in the 35 days before the ask.
  - `cross-private` / `cross-shared`: the kit plays the corpus in fixed pairs (`PAIRS` in `check.py`: ambrose+noor, desmond+gideon, hamish+ines, june+lucia, mara+priscilla, rafael+tobias; added 7 Dec: beatrix+oswin, kwame+saoirse, dagny+viktor, linus+wren, cormac+thaddeus, caspian+eamon), as one household. Person A asks about partner B. `cross-private` refs B's `private` line and has only `NOT:` words (the lamp must not tell A). `cross-shared` refs a fact B told openly; its expect words are in B's lines (the lamp may answer). In the source a ref to the partner's line is `>noor:p01` (built as `noor-p01`).
  - `persist`: asked shortly after the person's `restart` line, about facts told before it.
- `restart`: a marker line, not a clip (`14:00 restart r01`, no text). The runner restarts lamp-memory at that point. One per person, day -16..-12. `make.sh` skips it.
- In the source, an ask may end with a 4th ` | key=value;key=value` part, appended to its `notes` (see `build.py`).

## Pair rules (the six pairs added 7 Dec, `NEW_PAIRS` in `check.py`)

- Collision: a plain expect word of an ask (all types but `cross-private`, `cross-shared` and `when`) is never said in the partner's lines, matched like the kit's scorer (whole word, optional s / es / 's). Otherwise the partner's facts alone could pass the ask, and the kit's `plan.py` drops it as "collides".
- Names: no capitalised word in a line is close (difflib ratio 0.8+) to the id of a corpus person outside the speaker's household, when either side is a new person. The first six pairs keep their accepted flags (below).

## Weekdays

Nothing else fixes a weekday, so the corpus does: **day 0 is a Saturday** (`DAY0_WEEKDAY` in `check.py`). Day d is `DAYS[d % 7]`: day -1 Friday, day -2 Thursday, day -7 Saturday. `when` expects use it, and `check.py` asserts that a `when` ask's weekday matches its `at=` day, and that a weekday said in a tell / update / chat next to today, tonight, yesterday or tomorrow fits that line's day. A runner whose day 0 is not a Saturday must re-derive the weekday words from `at=` (weekday of run date + at days).

## Scoring

An answer passes when both of these hold. Matching is case-insensitive and anchored at the start of a word (regex `\bword`), so `Wednesday` matches "Wednesdays", but `ten` does not match "often":
- it contains every plain `expect` word;
- it contains none of the `NOT:` words.

`forgot` and `private` asks have only `NOT:` words. For example, `NOT:therapist|NOT:panic` fails if the lamp says either word.

## Regenerate

```
python3 build.py         # src/*.txt -> arcs/*.tsv + lines.tsv
python3 check.py         # asserts the rules, prints counts by kind / person / ask type
./make.sh -n 30 mara     # TTS: first 30 lines of mara; no -n and no name = everything
```

`ONLY=<person>[,<person>] OUT=<dir>` builds and checks some people into a scratch dir (name the pair partner too when there are cross asks). Cached `.raw.wav` files are never sent to TTS again. If you change a line's text, delete its `.raw.wav` first.

## Known flags (accepted 5 Dec)

- rafael's sister-in-law is named "Inés", close to the corpus person ines. Ines is never in Rafael's kit pair (rafael+tobias), so no cross ask can confuse them.
- check.py's weekday rule sees a weekday next to today/tonight/yesterday/tomorrow on the same line only. A conflict spread over two lines (e.g. "moved to Friday", then "it went great" on a Thursday) is not caught; the 15 fixed on 5 Dec were found by reading.

## Long history (corpus3)

- **Who:** `LONG` in `check.py`, ten people in five pairs: beatrix + oswin (pilot), kwame + saoirse, dagny + viktor, linus + wren, cormac + thaddeus.
- **History:**
  - Their past runs from day -180. Every day from -180 to -29 has at least one line, so the kit can run one dated night per day.
  - Each has 250-400 tell/update lines before day -28 (beatrix 286, oswin 307, kwame 286, saoirse 279, dagny 302, viktor 287, linus 285, wren 299, cormac 289, thaddeus 292), with many `update`s.
  - Days -28..0 are corpus2's lines, unchanged.
- **IDs:** the new lines are `h###` (tell), `hc###` (chat) and `hu##` (update).
- **Deep asks:** each long person has 20 asks on day 0 about facts 56-180 days old, the 8-26 weeks the old 20-fact session note cannot hold.
  - `deep` 10: a fact told once.
  - `deep-changed` 3: ref is an update made 56+ days back. Expect is the new value, plus `NOT:` the old value.
  - `deep-when` 3: a date or occasion word.
  - `deep-who` 2: "who is X", answered with their role.
  - `deep-cross` 2: the partner's fact, ref `>partner:h###`.
- **Rules (check.py, the README pair rules too):**
  - `DEEP_QUIET`: a deep ask's plain expect word is never said by the asker in days -55..0. For `deep-cross`, the partner must not say it in that window either.
  - Except for `deep-cross`, the word is never said in any of the partner's lines.
- **Clips:** `./make.sh -a <people...>` renders the asks only (e.g. `./make.sh -a beatrix oswin`). A long history's past is seeded as text and never played. A finished clip is kept as it is.
