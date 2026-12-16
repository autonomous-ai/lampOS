# Guide parity: the test on a real lamp

The goal: 100% of the guide's programs act the same on the virtual lamp as on a real one. The real
lamp is the team's own; one lamp, not every lamp.

## What is measured

The number is **rows that match, out of 28**, from `python run.py --virtual HOST:8765` against the
running container, with the real recordings in `real/`. A row matches by the rule in `compare.py` (see [README.md](README.md)). A row with no real
recording does not count as a match. `KNOWN` (pai sim's known gaps) applies only to an pai sim run; on the container every row must match.

## The dataset

The 28 programs of [dev](../../../sdk/README.md), as listed in `programs.py`. Their senses are
scripted (`scenarios.py`), the same on both lamps. The 6 Physical Skills pages are not in it. No
model is trained on or tuned to these rows; the think fast and think slow rows call the lamp's models.

## Steps

1. Write down the lamp's build, the switches that differ from the stable build, the commit of this
   folder and the kit's version.
2. Take the lamp lock, so nothing else drives the lamp. Switch Connect SDK on
   (`sudo /opt/pai/setup/current/pai-setup kit on`).
3. Write down the room: who is in front of the lamp, how far, and how loud it is. The senses are
   scripted, but the lamp's own behaviour can still move it or change its light.
4. Write down the volume.
5. Record: `python run.py --lamp HOST:8765`
6. Record again: `python run.py --lamp HOST:8765 --real /tmp/second`
7. Check the volume is as it was (the light is put back by `run.py`). Switch Connect SDK off again
   (`sudo /opt/pai/setup/current/pai-setup kit off`) and give the lock back.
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

A real lamp that someone asked by voice to sit lower (`body/stand_asked`, share under 100) plays every
move low and a move cannot raise it. `run.py` records nothing then and says why; it is the choice of
the lamp's person, who ends it by saying "back to normal".

A real lamp turns its base to look at a person in the room. Before each row `run.py` waits up to 60 s
for the base to be back at rest, and records nothing for a row where it stays turned.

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

Two jobs say how many rows match, in their log and summary. `lampOS guide parity (container)` runs
the programs on the container: the goal's number. A pull request that touches the guide's programs,
the kit, the container or this test builds the image from its own tree; the nightly run takes the
image the virtual lamp image's nightly published. `lampOS guide parity` runs them on `pai sim`, in
minutes: `pai sim`'s count, not the goal's. The container job runs with `--strict`: a row that differs fails it. The `pai sim` job does not (`KNOWN`).

## What may differ in time

- A gap between two actions: 0.5 s or 20 %, whichever is larger.
- A move's step (`step_ms`, a beat a program measured): 20 ms or 2 %, whichever is larger.
- `p4-focus-buddy` also by 1 s: it looks at the room once a second and the scripted senses tick once a
  second beside it, so which look sees a message is chance. Two runs of one virtual lamp differed so.
- `p4-turn-to-face` also by 0.5 s: it sends a gaze at most every 0.5 s (and the scripted face is seen every 0.1 s),
  so the gaze before the face settles lands 0.1 to 0.6 s ahead of the clearing one, by where the throttle's beat
  fell. Not a body timing. The gap, from `runs/p4-turn-to-face/` (its README lists each source): `pai sim` 3 of 3 at
  0.2 to 0.3 s; the container 1 of 5 differed, at 0.6 s (CI job run 48266744113), and 4 of 5 matched: three runs with
  `tick=0.5` at 0.1 to 0.2 s, and CI job run 48276192050 (its gap not kept); a lamp 0.1 s (`real/p4-turn-to-face.json`).

- A CLI page's real gap may be longer by 0.15 s for each `pai` command in it (`LINK_S` in `compare.py`): a command reaches a
  real lamp over a network and a container on the same computer without one. Never the other way. The numbers it rests on,
  with their files: `runs/link-cost/README.md`.

## What it can and cannot show

- One row is 3.6 points of the number. Each row is run once for the number, twice to see if it is
  steady; that does not find a difference that shows up rarely.
- It compares what a program asks of the lamp and where the lamp is left. It does not show that the
  lamp's own senses work: nobody's face, voice or clap is in it.
- A model's words are compared by length and script, not by meaning.
- The light's level is not compared, and nothing is judged by eye or by ear.
- One lamp, one room. Another unit or build can differ.

## Results

8 December 2026, 28 programs recorded on one lamp (build 18407), five of them again the same day
with the lamp standing and its base at rest. The container had no model key.

| virtual side | match |
|---|---|
| `lamp-voice` at `5b1b06abb3` (no `lamp-actions`: it cannot change its light for a program) | 0 of 28 |
| the same with `lamp-actions`, not yet on `lamp-voice` | 21 of 28 |

The seven that differ in the second row:

- `py03`, `cli03`: the nod comes sooner after the line is said than on the real lamp.
- `p4-see-you`: the line comes 0.8 s sooner.
- `py07`: the program exits 1 on the virtual side.
- `p4-hello-nod`, `p4-plan-evening`, `p4-focus-buddy`: the real lamp's `light/request` is not sent
  (the image has no `lamp-expression`).

The current container runs both `pai-actions` and `pai-expression`
([simulator-lamp.md](../../docs/simulator-lamp.md)); the 28 programs were not measured again on it.

## Repeat just the camera and microphone lesson

For #11159 use the renamed test build with the kit installed and `ROBOT`
set to the booked bridge. Complete steps 1–4 first. Wait for someone at the
desk, clear the arm's reach and confirm full height with camera and microphone
enabled. Leave a mute, closed slide or lower height untouched.

From this folder, choose a new directory outside the checkout and run once:

    python capture_py07.py --locked-clear-standing "$HOME/py07-$(date +%Y%m%d-%H%M%S)"

This runs step 5 and step 6 for `py07` in separate temporary directories.
Each run stands the lamp and returns the light. The helper checks mute,
privacy, volume and light and compares the two sanitized rows. Check the
lamp and release the lock even on failure. Only use a steady pair.
Review `first/py07.json` and `second/py07.json` before copying one into
`real/` and running step 9. The program can exit successfully without
microphone samples. A matching pair alone does not prove audio arrived.
