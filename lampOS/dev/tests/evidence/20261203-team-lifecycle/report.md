# Hackathon-team agent on the real lamp, 3 Dec 02:11–02:38

Saved by the first builder from the agent's final message. The lamp ran bridge `e4a901b15d` and served `lampos-kit` 0.1.23 at both the start and the end.

**Four programs.** Each ran from the laptop, was deployed, then went through `apps`, `logs`, `stop`, `start` and `rm`. Every lifecycle step exited 0, and nothing was left deployed.

- **p1 think-slow-shown:** asks the agent a question, breathes the light by state, glances as steps arrive, says the answer, then looks up.
  - From the laptop, the final move was dropped ("a hand holds it").
  - Deployed, it fully worked.
- **p2 moth:** looks left and right, decodes each JPEG in memory (`jpegdc.py`, pure Python, block averages), and leans toward the brighter side.
  - The −25° yaw version was refused by the body's 250-count `--reach`. `body/limits` advertises about ±42°.
  - Deployed, it fully worked. Decoding took 34.6 ms a frame on the lamp.
- **p3 sleepy:** sighs and dozes when nobody's there, startles at a sudden sound, wakes on a face or voice.
  - The sigh played. One deployed run was dropped ("a hand holds it").
  - The startle and wake paths weren't exercised.
- **p4 curtain-call:** a 25 s show that counts faces, dims the light, dances, bows and speaks two lines.
  - From the laptop, the rise was dropped.
  - Deployed, it fully worked.
  - think fast answered "no such socket", so the program used a written line.

**Bugs:**
1. **Hidden yaw reach:** `body/limits` says about ±42°, but the body admits only about ±22° (250 counts), so the kit can't warn before sending.
2. **Drops misdiagnosed:** the body publishes no `why`, so the kit guesses "64 names" when the real reason is "a hand holds it".
3. **`lm logs -f --seconds N` never ends** (cli.py ~779).
4. **A false reach warning on every move:** it says the head is out of reach while the head is at rest.
5. **Known:** "a hand holds it" drops (the body's give-way rule fires about every 5 s on this lamp), and think fast's "no such socket".
6. **Suspected:** task news re-announces finished agent tasks after presence returns.

**Confusions and missing pieces:**
1. **Deployed programs restart even after exit 0,** so one-shot programs repeat forever. Teams need restart-on-failure plus `LAMP_APP`.
2. **No image library on the lamp,** so teams need `lamp.thumbnail()`.
3. **Lighting is hard:** teams need a `lamp.light()` helper and the list of colours.
4. **Real motion ranges aren't stated anywhere.**
5. **Default move names collide** (`main`).
6. **`think_slow` returns only the text,** with no task id.
7. **A folded lamp's first move drops,** and drops carry no reason.
8. **The guide drifts from the lamp:** topic counts, versions shown in examples, no `lm --version`, the tutorial 09 sample, and a HACKATHON.md typo.

**Where it went (first builder, 02:40):**
- the library builder: bugs 3 and 4, and helpers 2, 3, 5 and 6, plus `lm --version` and `lamp.deployed()`;
- the bridge builder: the restart policy and `LAMP_APP`, the reach in `body/limits`, and the drop reason;
- Builder #3: guide drift;
- Tests: tutorials 06 and 09.
