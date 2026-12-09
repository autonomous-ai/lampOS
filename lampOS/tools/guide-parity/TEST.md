# Guide parity: the test on a real lamp

The goal: 100% of the guide's programs act the same on the virtual lamp as on a real one. The real
lamp is the team's own; one lamp, not every lamp.

## What is measured

The number is **rows that match, out of 28**, from `python run.py --virtual HOST:8765` against the
running container, with the real recordings in `real/`. A row matches by the rule in `compare.py` (see [README.md](README.md)). A row with no real
recording does not count as a match. A row named in `KNOWN` does not count either.

## The dataset

The 28 programs of [lampOS/dev](../../dev/README.md), as listed in `programs.py`. Their senses are
scripted (`scenarios.py`), the same on both lamps. The 6 Physical Skills pages are not in it. No
model is trained on or tuned to these rows; the think fast and think slow rows call the lamp's models.

## Steps

1. Write down the lamp's build, the switches that differ from the stable build, the commit of this
   folder and the kit's version.
2. Take the lamp lock, so nothing else drives the lamp. Switch Connect SDK on
   (`sudo /opt/lampOS/setup/current/lamp-setup kit on`).
3. Write down the room: who is in front of the lamp, how far, and how loud it is. The senses are
   scripted, but the lamp's own behaviour can still move it or change its light.
4. Write down the volume.
5. Record: `python run.py --lamp HOST:8765`
6. Record again: `python run.py --lamp HOST:8765 --real /tmp/second`
7. Check the volume is as it was (the light is put back by `run.py`). Switch Connect SDK off again
   (`sudo /opt/lampOS/setup/current/lamp-setup kit off`) and give the lock back.
8. Rows that differ between the two real recordings are not steady and are named:

       python -c 'import json, pathlib, compare
       for a in sorted(pathlib.Path("real").glob("*.json")):
           b = pathlib.Path("/tmp/second", a.name)
           found = compare.compare(json.loads(b.read_text()), json.loads(a.read_text()))
           print(a.stem, found[:3] or "steady")'

   (In its messages "virtual" is the second recording.)
9. Compare: start the container (`../virtual-lamp-docker.sh --body mujoco --camera=always`), then
   `python run.py --virtual 127.0.0.1:8765`
10. Before committing `real/`, read the recordings: no heard speech, pictures or sound from the room
    is in them.

## The start of each row

`run.py` sets the light to warm and stands the lamp at its home pose before every program, on both
lamps: so recording a real lamp moves it before every row too. Start the container with `--camera=always`: without it its camera opens only for a paired
computer's camera mark, which the developer kit's door does not set, and `py07` gets no picture.

A container image built before the virtual lamp rested at the recorded lamp's fold rests 6 to 10
degrees lower.

The real lamp was recorded with people present in its room. `run.py --virtual` puts one person in
the container's room before each program (`virtual-lamp-docker.sh sim people 1`, with
`LAMPOS_VIRTUAL_NAME` as the container was started): both lamps fold 90 s after talk unless
`room/presence` says someone is there. Who is in the room, and what they do, stays a difference
between the two.

## The end of each row

On both sides the end pose is read once no joint has moved more than 0.01 rad (about 0.6 degrees) for
2 s, and after 30 s as it is then (`run.py`, `still`). A pose the lamp holds still for 2 s is read as
the end, also one it leaves later: a real lamp keeps its head raised for some seconds after a talk.

## The number in CI

CI's job runs `run.py` against `lm sim`, and its log and summary say how many rows match. That is
`lm sim`'s count, not the goal's: the goal's is measured against the container, as above. On the day
all 28 match, `--strict` goes on by default.

## What may differ in time

- A gap between two actions: 0.5 s or 20 %, whichever is larger.
- A move's step (`step_ms`, a beat a program measured): 20 ms or 2 %, whichever is larger.
- `p4-focus-buddy` also by 1 s: it looks at the room once a second and the scripted senses tick once a
  second beside it, so which look sees a message is chance. Two runs of one virtual lamp differed so.
- `p4-turn-to-face` also by 0.5 s: it sends a gaze at most every 0.5 s (and the scripted face is seen every 0.1 s),
  so the gaze before the face settles lands 0.1 to 0.6 s ahead of the clearing one, by where the throttle's beat
  fell. Not a body timing. The gap, from `runs/p4-turn-to-face/` (its README lists each source): `lm sim` 3 of 3 at
  0.2 to 0.3 s; the container 1 of 5 differed, at 0.6 s (CI job run 48266744113), and 4 of 5 matched: three runs with
  `tick=0.5` at 0.1 to 0.2 s, and CI job run 48276192050 (its gap not kept); a lamp 0.1 s (`real/p4-turn-to-face.json`).

## What it can and cannot show

- One row is 3.6 points of the number. Each row is run once for the number, twice to see if it is
  steady; that does not find a difference that shows up rarely.
- It compares what a program asks of the lamp and where the lamp is left. It does not show that the
  lamp's own senses work: nobody's face, voice or clap is in it.
- A model's words are compared by length and script, not by meaning.
- The light's level is not compared, and nothing is judged by eye or by ear.
- One lamp, one room. Another unit or build can differ.

## Results

8 December 2026: the 28 programs recorded once on one lamp (build 18407). No number below is the
goal's: the virtual images are candidates that are not on `lamp-voice`, none had a model key, and
the recordings were made before the end pose was read once still.

| virtual side | silent programs (21) | speaking or think (7) |
|---|---|---|
| `lamp-voice` + `lamp-actions` | 16 | 1 |
| candidate with the kit's camera, no `lamp-expression` | 16 | not run |
| the same with `lamp-expression`, two runs | 18 and 18 | not run |

The two runs of the last row agree on every program; the three that differ are the same in both
(`py08`, `cli06`: no model key; `py05`: the lamp's recording was read before its pose was still).
Without `lamp-actions` the container cannot change its light for a program at all.
