answer (after 53 tool calls):
On release candidate 0.1.28, every earlier failure about moves now passes: `lm move`, tutorial 06 and the cookbook's `new_gesture.py`. Both my programs run well with `lamp.light()` and `lamp.thumbnail()`. Two things still fail here: pip by name, because the start page's Local Network step had no app I could allow on this laptop, and think fast, which isn't running on the lamp.

I did everything in a fresh folder, `round2/`, with a fresh venv (Python 3.12.16), following the start page at a2b058ec15. The lamp moved, spoke or lit only between 03:25:01 and 03:32:34, one program at a time. I never ran deploy/rm/stop/start, saved no camera frames, and posted and pushed nothing.

## The Local Network step
I couldn't do it. My shell doesn't run from an app: it runs under `tmux`, which was started by the background system process (launchd), so no app in the chain fits "Terminal, VS Code, Cursor". Quitting whatever hosts the session would also end the session. The step is BLOCKED for me, not disproved.

Without it, pip by name in the fresh venv fails exactly as the page now warns: five "[Errno 65] No route to host" retries, then "No matching distribution found for lampos-kit". Apple's own `curl` and `/usr/bin/python3` still reach the lamp from the same shell. So I installed through my localhost relay again: 0.1.28 went in cleanly.

## Earlier FAILs, now
| Earlier FAIL | Now | Output |
|---|---|---|
| pip with macOS Python 3.9 | **Fixed in the guide** | The new `python3 --version` check shows 3.9.6, and the page says to get 3.12 |
| pip by name (uv Python 3.12) | **Still FAIL** | Same "No route to host" / "No matching distribution" |
| `lm find lamp-dbda` | **Still FAIL** (exit 3), better message | "…out of reach: No route to host", plus the right fix line |
| `lm find` with no name | **Fixed in the docs** | Still exit 1 with the name hint; cli.md now says that's what it does |
| `lm doctor` by name | **Still FAIL** (exit 3), better | It now notes "looking it up took 5.0 s" and suggests `LAMP=<the lamp's IP>` and Mirror by IP. Through the relay it passes: 131 topics, 20 services, versions match, "your lamp is folded" |
| Mirror by name | **`lm mirror` still FAIL here** (exit 3) | "can't reach the lamp's bridge at lamp-dbda.local:8765: [Errno 65] No route to host". When Python can reach the lamp, it does print the IP address (`http://<the lamp's IP>:8765/`); I checked that by faking the reach step. Through the relay it prints `http://127.0.0.1:18765/` |
| `lm fast` / tutorial 08 | **Still FAIL** | "think/fast failed: no such socket", exit 1. Think fast isn't running on the lamp |
| `lm move` (start page example) | **PASS** | "played move"; the base turned about +12° and −13° |
| Tutorial 06 (passed before, rerun as asked) | **PASS** | The move began and ended in 2.0 s |
| Cookbook `new_gesture.py` | **PASS, twice** | `{'name': 'kit-curious', 'state': 'over'}` both runs, reusing the fixed name |

**My two programs**, now with no Pillow:
- **ponder.py:** PASS, twice. Think fast was down, so it fell back to think slow, which answered in 2.9 s and 3.3 s. The ring went cyan and back to orange, and the glance aside, the spoken answer and the nod all completed.
- **sunflower.py:** PASS on the final run. It stands the lamp up first, the ring held warm for 49 s without flicker, then went back to orange. `lamp.thumbnail()` takes 10 ms per frame at about 1.65 frames/s.
  - With the default threshold it stayed idle: the room's brightest spot is too faint. I ran it at `--contrast 50 --deadband 0.1`, where it sent 3 turn requests.
  - The two runs before that flickered. That was my bug: I had tied the light to turning instead of to seeing a spot.
  - I had no torch, so I didn't see a big visible turn.

## New bugs
1. **`lm mirror` refuses whenever Python can't reach the lamp,** even though the browser could open Mirror. That's exactly the macOS case the start page warns about. Its error also lacks the Local Network fix line that `find` and `doctor` print. It should print the IP address with a note instead of exiting 3.
2. **light/state hides `lamp.light()`.** During a cyan hold, light/drawn showed cyan and light/reached fired every 4 s, but light/state stayed orange the whole time. Anyone watching light/state, as my observer did, thinks the light never changed. Nothing in the guide says to read light/drawn.
3. **body/gaze answers `{'sent': True}` on a folded lamp and does nothing,** with no word back. The library docs say "the body looks there while it may". A camera program has to stand the lamp first; sunflower now does it with one small named move.
4. **`lm find <the lamp's IP>` prints "<the lamp's IP> is <the lamp's IP>".** Cosmetic.
5. **The 5 s lookup by name is still there.** The lamp answers the IPv4 lookup in 0.01 s but never the IPv6 one, so a full lookup takes 5.01 s. `curl` without `-4` stalls 5 s, and pip and Chrome pay it too; `lm`'s IPv4-first lookup avoids it.
6. **Smaller ones:**
   - expression/state constantly reports "364 inputs rejected"; the count didn't change during my requests.
   - voice/state stayed "resting" while the lamp spoke.
   - Docs: the lamp now has 131 topics; the start page says 118.

## Top 5 remaining confusions, with one-line fixes
1. **The Local Network step assumes a GUI app.** Add: "If Python runs under tmux, SSH, a background job or an agent, no app appears; run from Terminal.app instead, or use the organiser's forwarded `LAMP=127.0.0.1:PORT`."
2. **"Quit it and open it again" versus "open a new terminal".** The start page says a new tab isn't enough, but Troubleshooting item 3 and the `lm find`/`lm doctor` fix lines say open a new terminal. Use the start page's wording everywhere.
3. **Which topic shows the light.** Add "light/drawn shows the ring; light/state is the base setting" to the `lamp.light` row of the start page table.
4. **Moves and gaze on a folded lamp.**
   - Tutorial 06 still prints "datagram sent; observe the body" while the library now has `wait=True`; use `wait=True` in the tutorial.
   - The gaze docs should say gaze does nothing until the lamp is standing.
5. **Stale links and examples remain:**
   - examples/README.md line 26 still links `first/kit-python`.
   - HACKATHON.md line 104 and cli.md line 224 still link `third/kit-examples-9418`.
   - cli.md's `lm mirror` example shows `http://127.0.0.1:58273/` while the start page shows the IP.

   Point all three links at `first/kit-integration` and make the two Mirror examples agree.

Everything is in `/Users/macstudio/harnesses/kit-laptop-test-2/round2/`:
- `evidence/STEPS.md`: the full round-2 table
- `evidence/steps.log` and `evidence/out/<step>.txt`
- `evidence/LOCAL-NETWORK-ROUND2.md`
- `evidence/window-observer*.log`
- `programs/ponder.py` and `programs/sunflower.py`

The relay is stopped.
