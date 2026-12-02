answer (after 87 tool calls):
## Kit on the MuJoCo sim: results

Most of the kit runs correctly against the sim. There are 4 failures: one is a real sim bug, one is a sim gap, and two are wrong paths or claims in the guides. Everything the sim doesn't cover (think/slow, `lm deploy` and the other app commands, and the other non-sim services) says so clearly with `X failed: not in the sim`, exit 1 from `lm` or `lamp.ServiceError` from Python.

- **Versions:** kit first/kit-integration `cae700cfc0` (lampos-kit 0.1.20, installed from the GitHub zip, the same commit as the fetched branch). Sim third/9435-sim-team5 `6b3a6f9e04`. Ledger `1901a7de35`.
- **Scope:** I stayed on this Mac and only used localhost. Nothing was posted or pushed.
- **Evidence folder:** `/Users/macstudio/harnesses/kit-sim-test-2/evidence/`. Each step has a file `steps/<ID>.txt` with the command, output, exit code and time; JSONL topic captures sit next to them. `RESULTS.md` is the summary, and the sim logs are `0*.txt/log`.

### Setup time and snags
| Item | Result |
|---|---|
| First `uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim` (installs mujoco 3.2.7 and numpy) | 21 s, exit 0 |
| Warm restart until it serves HTTP | 0.25–0.5 s |
| The guide's exact command run from the **kit** checkout (kit's older sim) | Mirror returns 200 after 18.6 s cold; nod returns `played nod` |
| Kit client install from the GitHub zip | 24 s |

Snags:
1. **Mirror returns 404 when the sim is started from the sim branch.** That branch has no `mirror/dist`; the page says "Supply the kit's dev/mirror/dist with --mirror-dir". It works with `--mirror-dir <kit>/lampOS/dev/mirror/dist`. The sim README documents this, but the start guide doesn't.
2. **This Mac's `python3` is 3.9.6.** Following the guide literally (`python3 -m venv`) gives a venv that's too old. I used uv's Python 3.12.
3. **The lamp-served install (`--find-links http://localhost:8765/pip/`) can't work on the sim.** `/pip/` returns 404, so pip finds no `lampos-kit`. You have to use the GitHub line instead.
4. **`lm find` and `lm doctor` make the sim print a full traceback on each run.** They do a bare TCP probe, and the sim logs it as an `InvalidMessage` traceback. This is noise only.
5. **SIGINT didn't stop the sim when it was backgrounded from a script.** That's a shell effect (background jobs ignore SIGINT), not a sim bug; SIGTERM works.

### Results by COVERAGE.md row (sim column)
Paths are relative to `evidence/steps/`.

| Row | Sim result | Evidence |
|---|---|---|
| G1a | PASS with Python 3.12 (system 3.9 is too old) | G1a.txt, G1a-system-python.txt |
| G1b | PASS (GitHub zip); the lamp `/pip/` line fails | G1b.txt, G1b-lamp-pip.txt |
| G1c, G8b, G8d, G8g | Not applicable to the sim | — |
| G2a / G2b | PASS (`localhost ::1`) | G2a.txt, G2b.txt |
| G2c / G6c | PASS: `sent: true`, `played nod`, exit 0, 0.99 s | G2c.txt, G2c-lampflag.txt |
| G2d / G8a | PASS: 21 topics, 20 services. The guide's "lampos-kit here, as on your lamp" line doesn't appear | G2d.txt |
| G3a | PASS | G3a.txt |
| G3b | Not applicable (no hand on the sim) | — |
| G3c / G6b | PASS in Chrome: connected, 3D lamp at 13 Hz, camera 4.8 Hz at 320×240, Topics, Publish and Call panes. Sound says "no sound topic" | G6b-mirror.jpg |
| G3d | PASS: the same 20 services the guide lists | G3d.txt |
| G3e, G3f | PASS (presence works; joints at 13.0 Hz against the guide's ~12) | G3e.txt, G3f.txt |
| G4a | PASS: 6 presence messages, then `{'outcome': 'spoken'}`, 7.6 s | G4a.txt |
| G5a | PASS. The sim always returns the same greeting, whatever the prompt | G5a.txt |
| G5b | UNSUPPORTED-IN-SIM: `lm: think/slow failed: not in the sim`, exit 1 | G5b.txt |
| G5c | PASS: `played move`, 2.49 s. Yaw swings 28.3°, other joints stay still | G5c.txt, G5c-joints.json |
| G6a | PASS with `--mirror-dir` (sim branch) and exactly as written (kit checkout) | 02-sim-launch-mirror.txt, G6a-kitcheckout.log |
| G6d | PASS: a line typed into the sim terminal arrives on `voice/heard` | G6d.txt |
| G8c | PASS: doctor says "doesn't resolve" and prints the fix, exit 3 | G8c.txt |
| G8e | PASS: the "did you mean" hint works, and a new topic is listed after 0.1 s | C-unknown-topic.txt, G8e-rescan.txt |
| T01.1–4 | PASS (Mirror, venv, `pip check`, 21 topics and 20 services) | T01.2.txt, T01.run-01-connect.txt |
| T02.1–3 | PASS | T02.run-02-topics.txt |
| T03.1–3 | PASS (`spoken`, `sent`) | T03.run-03-services.txt |
| T04.1–3 | PASS (fresh nonce read back) | T04.run-04-publish.txt |
| T05.1–3 | PASS: one nod after the empty→occupied change, 35 s | T05.run-05-reflex.txt |
| T06.1–3 | PASS: yaw span 2.9° and back to start (0.000° error), began then over | T06.run-06-move.txt, T06-joints-summary.txt, T06-gesture.txt |
| T07.2 / T07.3 | **FAIL**: JPEG is fine (5759 B), then `RuntimeError: No microphone topic advertised` | T07.run-07-camera-and-mic.txt, T-readonly-report.json |
| T08.1–3 | PASS (fixed greeting, not "Hello"; the page allows other wording) | T08.run-08-think-fast.txt |
| T09.1–3 | UNSUPPORTED-IN-SIM: `lamp.ServiceError: think/slow failed: not in the sim` | T09.run-09-think-slow.txt |
| R1 | PASS: absence, then return, then `spoken` | R1.txt, R1-topics.jsonl |
| R2 | PASS: the light toggles on each scripted clap; the second clap of a pair is ignored during cooldown | R2.txt, R2-topics.jsonl |
| R3 | **FAIL in a long session; PASS on a fresh sim** (yaw 26.4°, 280 face messages) | R3.txt, R3-retest.txt, R3-diag-*.txt |
| R4 | PASS: began then over, 2.78 s; yaw 28°, shoulder and elbow about 10° | R4.txt |
| R5 | PASS: levels 1→3 follow the sound, then level 4 is restored on exit | R5.txt, R5-topics.jsonl |
| R6 | PASS: nod, then "How about a quick stretch?" | R6.txt |
| R7 | UNSUPPORTED-IN-SIM (the message is clear, but it comes as an uncaught traceback) | R7.txt |
| R8 | PASS: 841 recorded over 60 s, 839 replayed onto `demo/replay/*` | R8-record.txt, R8-replay.txt |
| C-find | PASS when given a name or `$LAMP`. **FAIL** for the bare form as cli.md documents it | C-find*.txt |
| C-ls, echo, hz, pub, call, fast, move, mirror, doctor | PASS, and exit codes 0, 1, 2 and 3 all checked | C-*.txt |
| C-slow | UNSUPPORTED-IN-SIM | C-slow.txt |
| C-deploy, apps, logs, start, stop, rm | UNSUPPORTED-IN-SIM: `apps/<x> failed: not in the sim`, exit 1 | C-deploy.txt … C-rm.txt |
| L-connect, topics, services, listen, subscribe, latest, publish, call, think_fast, move, close, closed, protocol, server_info, Listener/Subscription.dropped/close, enter/exit | PASS | L-libcheck.txt |
| L-think_slow, deploy, apps, logs, start_app, stop_app, remove_app | UNSUPPORTED-IN-SIM (ServiceError) | L-libcheck.txt |
| S-voice/say, body/mood, body/gaze, think/fast | PASS | S-gaze.txt, C-call.txt |
| S-think/slow, apps/* (6), actions/*, skills/*, schedule, memory, eyes/who, tasks, lamp/socket | UNSUPPORTED-IN-SIM, all clearly labelled | S-sweep.txt |
| B-camera/jpeg | PASS (4.8 Hz) | G6b-mirror.jpg, T07 run |
| I-showcase | hello-nod, clap-light, little-dance, see-you `--now`, focus-buddy (run locally) PASS. plan-evening UNSUPPORTED. Deploy lifecycle UNSUPPORTED | S1–S6*.txt and .jsonl |
| H-\*, RG\*, other I-\* | Not run | — |

### Failures

1. **R3 turn_to_face breaks after any nod. Cause: sim.**
   - On a fresh sim the head pitch is −30.9° and 286 of 482 face messages contain a face.
   - After two `lm call body/mood '{"gesture":"nod"}'` the pitch stays at −16.7° and 0 of 482 contain a face.
   - So each nod lifts the head about 14° and it never comes back. This looks like the sim's joint-window rule (pitch starts below the window, and any move toward the window is kept). The head camera then can't see the scripted person, so turn_to_face had 0 faces and 0° yaw in the long session.
   - Real lamp: the guide says moves return to standing, and the recorded real-lamp pitch replay showed no pitch movement at all. **The sim doesn't match the real lamp here.**
2. **T07 camera and mic. Cause: sim (or the guide, if this is by design).** Running `.venv/bin/python 07-camera-and-mic.py` gives `JPEG bytes: 5759` and then `RuntimeError: No microphone topic advertised`, exit 1. The tutorials' own read-only checker gives `FAIL 07-camera-and-mic.md`. The sim publishes no `mic1/audio` or `mic2/audio`, yet the tutorial map sends sim users to every page.
3. **`lm find` with no name. Cause: guide.** cli.md says it "Discovers advertised lamp names with mDNS". The code only reads `$LAMP`, the given names, or avahi's cache on Linux. On macOS with no name, `lm find` prints `Lamps answer to their own name…` and exits 1.
4. **focus-buddy card path. Cause: guide.** `lm deploy programs/focus-buddy` gives `lm: no file or folder 'programs/focus-buddy'`, exit 2; the folder is `showcase/focus-buddy`. With the right path it reaches the sim, which answers UNSUPPORTED. Running `main.py` locally and publishing `{"minutes":0.05}` goes focus → break time, with the stretch and the ring light.

### Where the sim and the guides disagree (not counted as failures)
- **Over-reach moves are dropped, not clamped.** The guide says "the body keeps each joint within its reach". On the sim, a move past a joint's reach is dropped whole (`the body dropped move: move exceeds joint reach`, exit 1), and `lm` first prints "it goes only as far as it reaches", which contradicts the drop.
- **Kit and sim disagree on which way head pitch is out of range.** On a fresh sim the kit warns `head_pitch is at 27.9° up now, outside its reach (1.3° down to 13.2° up)`, but the sim README says pitch starts *below* its window. Either the kit or the sim has the sign wrong.
- **think/fast always returns the same line.** It answers "Hello! It's good to see you at the desk." to every prompt, so see-you's goodbye comes out as a hello.
- **Long-running recipes show a traceback when stopped.** Ctrl-C on R2, R3, R5 and the showcase loops prints a `KeyboardInterrupt` traceback. R7 and T09 show their "not in the sim" message as an uncaught traceback.
- **Unknown gestures fail clearly.** `{"gesture":"moonwalk"}` gives `the body dropped moonwalk: gesture not in the sim`, exit 1, as the sim README says.

The sim is stopped, the browser tab is closed, and the worktrees are still in the project folder.
