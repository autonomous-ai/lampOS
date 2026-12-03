# Which ideas work on the simulator

Head `fef54c8055dadce500cd8ac5a078f4ecb02ecc35`, branch fourth/kit-ideas-sim, from lamp-voice `d921dfb15a0e98cb073cf7081178ba61c99c9a2a`.
Only ideas.md changes: a two-sentence legend and tags on 12, 14, 15, 16, 17 and 18. Removing those additions reproduces the base file byte for byte.

## All 20 ideas checked

| Idea | Tag | Why |
|---|---|---|
| 1 Magic 8-ball | No | Physical Skills are not served by lm sim. |
| 2 Lamp charades | No | Physical Skills are not served by lm sim. |
| 3 Bedtime story | No | Physical Skills are not served by lm sim. |
| 4 Breathe with me | No | Physical Skills are not served by lm sim. |
| 5 Blush | No | Physical Skills are not served by lm sim. |
| 6 Party light | No | Physical Skill trigger and ears/classes are unavailable. |
| 7 Applause meter | No | Requires ears/level; sound_light.py listens to it. |
| 8 Rubber duck | No | Requires level/quiet detection on ears/level. Clap-light's sudden-only fallback does not implement this idea's pauses. |
| 9 Hide and seek | No | Requires humans/faces/tracked. The starter reflex uses presence instead, but the idea explicitly requires a face. |
| 10 Red light, green light | No | Requires face tracking; turn_to_face.py also calls body/gaze, not served by lm sim. |
| 11 Boop | No | Requires body/hand. The hello-nod starter's presence trigger is not a push/release signal. |
| 12 Puppet show | Yes | Body moves and gesture events; new_gesture.py completed its linked curious look. Keyboard input is local. |
| 13 Terminal portrait | No | camera/jpeg is absent. |
| 14 Lunch fortune | Yes | Released 0.1.51 adds room/stood_up. Published a departure into the linked See you program's ordinary event path, without --now; it returned spoken and completed. |
| 15 Knock for courage | Yes | The linked clap-light program handled two published ears/sudden events with ears/level absent. Fast text, ring and speech calls passed. |
| 16 Trivia night | Yes | Same knock input, fast text, ring and speech; nod and headshake completed. Canned model text is not a generated trivia question: the legend explicitly qualifies made-up brain answers. |
| 17 Weather window | Yes | Presence is available; plan-evening.py with its weather task streamed steps, returned the fixed sunny answer, spoke and completed. Yellow light receipt passed. No live weather claim. |
| 18 Build light | Yes | Deployed a small stdlib urllib.request probe to lm sim. A local HTTP fixture returned fail/pass; both red/green receipts and moves completed, and logs recorded both. No external CI credentials used. |
| 19 Your day in one line | No | Requires room/activity. Focus buddy tolerates its absence via presence, but the named activity stream for this idea is missing. |
| 20 Lamp telephone | No | controls/pet is absent; two sim processes would not provide that sense. |

Read the linked code/tutorials and inspect the wheel's cli.py/testing.py. The wheel advertises 16 topics and 12 services (see exact inventory in the probe output); its actions/tools/actions/call only support light functions, not Physical Skills. Missing-input subscriptions refuse before any stimulus is added.

## Executed on Mac 2

Fresh Python 3.12 venv with the GitHub release wheel lampos_kit-0.1.51-py3-none-any.whl, no editable install/PYTHONPATH override. [Probe](probe.py), [output](probe.txt), [deployed HTTP fixture program](build_light.py), [See you subscription-readiness wrapper](see_you_ready.py).

`python probe.py` passed on ordinary lm sim (no --fast). The readiness wrapper only prints after lamp.listen has returned its listener, then executes unchanged See you code, avoiding a lost injected event. No physical motion/sensing/audio, real brain answer or external weather/CI result is claimed. Only owned child PIDs stopped; deployed build probe stopped and removed before sim shutdown.

The first inventory assertion expected the old branch's topic list and correctly failed on the new room/stood_up entry; [original output](initial-inventory.txt) is retained. Inspected released 0.1.51 source, added the departure probe and tag, then reran to success. Saved output has trailing whitespace removed only.

`python -m pytest -q lampOS/dev/python/tests/test_guide.py::test_the_ideas_page_is_linked_once_and_names_only_what_the_lamp_has`: [1 passed](guide-test.txt). [Link parser](links.mjs): [22 local links/anchors pass](links.txt). `git diff --check` passes. Original-wording equality and exact six-tag list checked separately.
