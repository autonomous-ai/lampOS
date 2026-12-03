# Lamp hackathon · 4 December 2026

**First-release kit:** bridge, Mirror, lampos-kit, laptop programs,
topics/services, moves/light, think fast and think slow, deploy and generated reference,
Physical Skills with no code (`lm skill`), and a simulated lamp (`lm sim`) for a laptop without one.

**Teams:** keep the [one-page quick card](QUICKCARD.md) beside your laptop.
See [v1 release notes](../dev/RELEASE.md) for included features and known limits.

## Organisers · preparation card

**Fill each handout before doors open:** network/password · lamp's `.local` name ·
core kit release/commit · start-guide install command · starter ZIP · help-desk contact.
Lamps: build 17871 or newer (on stable since 3 December 17:30; it carries Physical Skills and think slow).
Library: the version in the start page's install line. Freeze the downloads once both are checked.

- [ ] **Bring our own router.** Put lamps and laptops on the same LAN, with
  guest/client isolation disabled and mDNS allowed. Rehearse laptop → lamp access:
  venue Wi-Fi can isolate devices even on the same network. The release-wheel install and cloud features need
  an internet uplink; prepare cached installation files for a weak venue connection.
- [ ] **Update every assigned lamp and spare to the kit release** using its normal
  update procedure. Record and verify the running version.
- [ ] **Turn on Connect SDK in the app** for each assigned lamp. In v1 this
  existing switch also enables the developer kit; teams need no shell access.
  Confirm the running bridge with Mirror and the connection check below.
  **Organiser fallback only:** if the app path is unavailable, the authorised
  organiser can run `sudo lamp-setup kit on` on the lamp. Use
  `sudo lamp-setup kit check` to inspect the same developer setting; that check alone
  does not prove that the bridge is running.
- [ ] **Before handing out a lamp, set it to stand at full height (100%) in the app.**
  Fifth’s lamp-52e6 run (#9495) refused moves and nods at 60% with “not standing”;
  they played at 100%.
- [ ] **Run `lm mirror` from a connected laptop.** It opens the lamp's IP
  URL; allow the browser's local-network prompt. Confirm Mirror shows the assigned
  lamp and changing joint values.
  Run the team's bounded Python check and small gesture below with clear space
  around an awake, standing lamp. A `sent` reply alone does not prove motion.
- [ ] **Label each lamp and matching card with its `.local` name.** Record its
  table/team. Confirm the physical label before running any program.
- [ ] **Prepare downloads.** Use the release wheel named by the start page’s install step
  and verify the installation before distributing the card.
  Cache that exact wheel, its dependencies and the starter ZIP. Supply the starter
  ZIP as `examples/` in the team's folder. Use that one install line;
  PyPI's unrelated `lamp` is not this client. Rehearse on a clean laptop and
  pre-download if installation cannot fit the ten-minute track.
- [ ] **Check fast and slow availability.** Test actual fast and slow answers with the core bridge/client.
  Fast needs the configured `think.sock`; slow needs the configured agent and a
  final answer, not just a task ID. A quick slow task need not emit progress.
  `memory/call` is not part of this track. The first program needs no model service.

**Spare plan:** reserve one checked spare and power supply at the help desk.
On failure, stop the team's programs, record the lamp name/symptom, and swap
lamp and card together. Update `LAMP` and the Mirror URL; repeat the connection
check. Keep the failed lamp aside for diagnosis. One active example per lamp;
close programs before reassignment. Do not reset another team's lamp.

## Tonight's lamp · reported RC1 developer run, 3 December

Motion and rates below are the lead's reported observations from the release-candidate
lamp, not guarantees for every lamp or a fresh measurement by this guide's author.
The program row reflects the first-release scope; the gesture list can vary by build.

| Item | What to plan for |
| --- | --- |
| Programs | Run on the team laptop with Python 3.10+ and lampos-kit. Deploy is included; lamp-side Python and packages differ from the laptop (see release notes). Use `lamp.thumbnail(jpeg)` for a small camera thumbnail without image packages. |
| Named gestures | `nod`, `headshake`, `greeting`, `laugh`, `shy` and `stretching` (`lamp.GESTURES`). This build's `body/limits` names no gestures; `lamp.gesture` refuses any other name at once and lists these. |
| Motion reach | Base about ±22° from home (250 counts); head pitch about 13° up to 1° down from standing. Stand the lamp before gaze; a folded gaze request can return `sent: true` without moving. |
| Observed topic rates | `body/joint_states`: 12.5/s; `camera/jpeg`: 1.67/s; `ears/level`: 10/s. These are observed rates, not minimum delivery guarantees. |
| Unavailable topic | `ears/body` is off/not advertised on this lamp. Do not depend on it for the first-program track; inspect `lm ls` for the current topic set. |
| Ring observation | `light/drawn` reports what the ring draws; `light/state` is the person's base setting. |

Use one set of [starter programs](../dev/examples/):
`lampOS/dev/examples/` in the repository, packaged as `examples/`
in the handout ZIP. These are the same programs, not a second examples collection.

---

## Teams · laptop checklist and ten-minute first program

Bring Python **3.10+** (`python3 --version`) and a browser. These commands use a
macOS/Linux terminal. On macOS, allow the terminal/IDE launching Python under
**System Settings → Privacy & Security → Local Network**. Accept the browser's
separate local-network prompt too.

**0–2 minutes:** join the organiser's LAN. Match your lamp's physical label and
card.

**2–5 minutes:** make a working folder, then install the library with the one line
in [the start page](../dev/README.md#1-set-up), using its virtual environment setup.
Keep that environment active. Extract the starter ZIP as `examples/` in your
working folder. The library imports as `lamp`; its command is `lm`.

```sh
export LAMP=lamp-xxxx.local
lm --version
lm mirror
```

It prints:

```text
lm 0.1.46 (lampos-kit)
http://192.168.1.42:8765/
```

Check the version against the start page’s install line. If the
download fails or the version differs, ask the organiser.
`lm mirror` opens Mirror by the lamp's address: a browser may not find a `.local` name.
Without a lamp, run `lm sim` in a second terminal and use the `export LAMP=…` line it prints.
Parts 1 and 3 of the [start page](../dev/README.md#1-set-up) work on it, and so does the connection check below:
it serves the joints, topics and services, but nothing moves, speaks, sees or hears.
On it you play the room yourself ([how](../dev/concepts.md#real-lamp-and-simulated-lamp-lm-sim)),
and it plays moves a lamp refuses: keep to the reach below.
Part 2 (Physical Skills) and programs that need the camera or microphone need a lamp with Connect SDK on.

**5–7 minutes:** connect and read one value; this program finishes by itself.

```sh
python - <<'PY'
import lamp
with lamp.connect():
    print(lamp.latest("body/joint_states", timeout=2))
PY
```

It prints:

```text
{'name': ['base_yaw', 'shoulder', 'elbow', 'head_roll', 'head_pitch'], 'position': [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393], 'velocity': [0.0, 0.0, 0.0, 0.0, 0.0], 'effort': [0.028, 0.0, 0.0, 0.028, 0.036], 'commanded': [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393]}
```

Your numbers differ. `None` means no sample arrived: ask the organiser before proceeding.

**7–10 minutes:** with the organiser's lamp ready and its movement space clear:

```sh
python examples/new_gesture.py
```

It prints:

```text
Waiting for the body; a folded lamp stands up first.
{'name': 'kit-curious', 'state': 'over'}
```

On a lamp, the base turns and the arm sways a little before the second line.
A refusal or timeout prints a diagnostic; ask the organiser. A folded lamp may
need 5–7 seconds to stand; the recipe waits up to 20 seconds. On the tested
hackathon lamp, the first move from folded is often dropped by the body's
“a hand holds it” give-way rule, even with nobody touching it. Waiting longer
does not override that refusal: ask the organiser to check the body before
rerunning; do not automatically retry or disable the guard.

On that lamp the base turns about ±22° from home (250 encoder counts each way),
the head pitches about 13° up to 1° down from standing, and roll is fixed.
The body refuses yaw beyond 250 counts. This build's `body/limits` gives each joint's
`min` and `max` in counts, not a move's reach: the base's are about ±42°, wider than a move may go.
These are the observed lamp's limits, not a promise for every lamp. Reuse the move name like a file name, and run one copy at a time.
Change one small pose value and
explain it to a teammate. Part 4 of the [start page](../dev/README.md#part-4-build-full-programs)
has ten more, simple to advanced. `lamp.move` waits by default and reports the
body's refusal reason; `lamp.gesture("nod")` also waits. For temporary colour use
`lamp.light("blue", 3, seconds=2)` inside a connection; `light/drawn` shows the
ring, while `light/state` is the lasting setting. For your own topic,
`lamp.publish("demo/score", {"points": 1}, latest=True)` keeps its newest value
for later listeners. Tutorials 01–09 teach the core calls without requiring a deploy step.
To run a finished program on the lamp, follow [Deploy in v1](../dev/RELEASE.md#deploy-a-program).

Ctrl-C ends local waiting; submitted motion, speech or
remote work may continue. Stop programs before changing lamps.

| Symptom | Next step |
|---|---|
| Python: `No route to host` on macOS | Enable Local Network for the app launching Python; retry on the same LAN. Browser/curl access does not prove Python's permission. Under tmux, SSH or an IDE agent, run `lm forward` in a terminal that reaches the lamp and use the `export LAMP=…` line it prints. |
| `lm skill`: `no service 'skills/…'` | On `lm sim` that is expected: Physical Skills need a lamp with Connect SDK on. On a lamp, ask the organiser to check its build. |
| Slow `pip install` | Check internet access to the GitHub release download; ask the organiser for the cached release wheel and dependencies. Stay in the venv. |
| `UnknownTopic` after publishing | Allow the bridge's 2-second rescan, check `lamp.topics()`, then retry the subscription once. Do not repeat an actuator command. |
| Fast unavailable; memory fails | Ask the organiser whether `think.sock` is installed. `memory/call` is not open in this cut. Continue with the first-program track. |
| Blank Mirror | Allow the browser's local-network prompt and reload; then ask the organiser to check the bridge/Mirror and browser graphics support. |
| Which lamp is mine? | Match physical label, card, browser URL and `LAMP`. If they differ, ask the organiser before running anything. |

Preparation draft: freeze the final kit version and downloads before distribution.
The kit switch procedure is defined above; venue access, clean-laptop timing and
the event walkthrough still need organiser qualification.
