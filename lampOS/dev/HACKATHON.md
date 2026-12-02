# Lamp hackathon · 4 December 2026

## Organisers · preparation card

**Fill each handout before doors open:** network/password · lamp's `.local` name ·
kit release/commit · start-guide install command · starter ZIP · help-desk contact.
Take the tested kit version from [#9418](https://github.com/autonomous-ai/lampOS/issues/9418),
then freeze the downloads. This draft does not designate a release.

- [ ] **Bring our own router.** Put lamps and laptops on the same LAN, with
  guest/client isolation disabled and mDNS allowed. Rehearse laptop → lamp access:
  venue Wi-Fi can isolate devices even on the same network. Cloud features need
  an internet uplink.
- [ ] **Update every assigned lamp and spare to the kit release** using its normal
  update procedure. Record and verify the running version.
- [ ] **Enable developer mode — PENDING #9419.** Replace this placeholder with
  the landed enable/start/check procedure before distributing the final card.
  Until then, the first builder's supervised bridge start is preparation only.
- [ ] **Open `http://lamp-xxxx.local:8765`.** Allow the browser's local-network
  prompt. Confirm Mirror shows the assigned lamp and changing joint values.
  Run the team's bounded Python check and small gesture below with clear space
  around an awake, standing lamp. A `sent` reply alone does not prove motion.
- [ ] **Label each lamp and matching card with its `.local` name.** Record its
  table/team. Confirm the physical label before running any program.
- [ ] **Prepare downloads.** Verify each lamp’s `/pip/` shelf and cache the tested wheel/dependencies and kit ZIP. Supply a starter ZIP that
  extracts as `examples/` in the team's folder. Use the start guide’s install line below;
  PyPI’s unrelated `lamp` is not this client. Freeze the tested download for the event. Rehearse on a
  clean laptop and pre-download if installation cannot fit the ten-minute track.
- [ ] **Check optional services.** Test actual results: fast needs `think.sock`,
  slow needs matching bridge/client integration, and `memory/call` is not open
  in this cut. The first track needs no model service.

**Spare plan:** reserve one checked spare and power supply at the help desk.
On failure, stop the team's programs, record the lamp name/symptom, and swap
lamp and card together. Update `LAMP` and the Mirror URL; repeat the connection
check. Keep the failed lamp aside for diagnosis. One active example per lamp;
close programs before reassignment. Do not reset another team's lamp.

---

## Teams · laptop checklist and ten-minute first program

Bring Python **3.10+** (`python3 --version`) and a browser. These commands use a
macOS/Linux terminal. On macOS, allow the terminal/IDE launching Python under
**System Settings → Privacy & Security → Local Network**. Accept the browser's
separate local-network prompt too.

**0–2 minutes:** join the organiser's LAN. Match your lamp's physical label and
card; open `http://lamp-xxxx.local:8765`, replacing the name with yours.

**2–5 minutes:** install `lampos-kit` from your lamp, matching the start guide.
`import lamp` and `lm` are unchanged. Extract the starter ZIP as `examples/`.

```sh
mkdir -p lamp-hackathon
cd lamp-hackathon
python3 -m venv .venv
source .venv/bin/activate
pip install --no-index --find-links http://lamp-xxxx.local:8765/pip/ --trusted-host lamp-xxxx.local --upgrade lampos-kit
export LAMP=lamp-xxxx.local
```

No-lamp preparation fallback (internet required):

```sh
pip install --upgrade 'https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-integration.zip#subdirectory=lampOS/dev/python'
```

Use the sim guide and `LAMP=localhost`; this does not qualify the venue lamp.

**5–7 minutes:** connect and read one value; this program finishes by itself.

```sh
python - <<'PY'
import lamp
with lamp.connect():
    print(lamp.latest("body/joint_states", timeout=2))
PY
```

The read should print a joint-state object with names and positions. `None`
means no sample arrived: ask the organiser before proceeding.

**7–10 minutes:** with the organiser's lamp ready and its movement space clear:

```sh
python examples/new_gesture.py
```

Expect a base turn and small arm sway, then a matching `body/gesture` result.
A refusal or timeout prints a diagnostic; ask the organiser. A folded lamp may
need 5–7 seconds to stand; the recipe waits up to 20 seconds. On the tested
hackathon lamp, the first move from folded is often dropped by the body's
“a hand holds it” give-way rule, even with nobody touching it. Waiting longer
does not override that refusal: ask the organiser to check the body before
rerunning; do not automatically retry or disable the guard.

On that lamp the base turns about ±22° from home (250 encoder counts each way),
the head pitches about 13° up to 1° down from standing, and roll is fixed.
The body refuses yaw beyond 250 counts; `body/limits` does not yet report that
admission cap. These are the observed lamp's limits, not a promise for every
lamp. Reuse the move name like a file name, and run one copy at a time.
Change one small pose value and
explain it to a teammate. The [starter run sheet](https://github.com/autonomous-ai/lampOS/blob/third/kit-examples-9418/lampOS/dev/examples/README.md)
has seven more programs. Ctrl-C ends local waiting; submitted motion, speech or
remote work may continue. Stop programs before changing lamps.

| Symptom | Next step |
|---|---|
| Python: `No route to host` on macOS | Enable Local Network for the app launching Python; retry on the same LAN. Browser/curl access does not prove Python's permission. |
| Slow `pip install` | Check your lamp name and LAN for its `/pip/` wheel shelf; ask for the organiser’s cached kit if unavailable. Stay in the venv. |
| `UnknownTopic` after publishing | Allow the bridge's 2-second rescan, check `lamp.topics()`, then retry the subscription once. Do not repeat an actuator command. |
| Fast unavailable; memory fails | Ask the organiser whether `think.sock` is installed. `memory/call` is not open in this cut. Continue with the first-program track. |
| Blank Mirror | Allow the browser's local-network prompt and reload; then ask the organiser to check the bridge/Mirror and browser graphics support. |
| Which lamp is mine? | Match physical label, card, browser URL and `LAMP`. If they differ, ask the organiser before running anything. |

Preparation draft: final kit version and developer-mode procedure are pending;
venue access, clean-laptop timing and physical walkthrough remain unverified.
