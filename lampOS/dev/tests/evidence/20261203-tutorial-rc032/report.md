# Exact tutorial RC2 run, 3 December 2026

Tests ran the nine unchanged Markdown Python blocks at tutorial
`d376bd6c603eead79f155bec6f736379390edcb3` through the holder's localhost tunnel.
The first RC1 attempt stopped at the version guard before acquiring a lock or
running any tutorial: the holder had replaced the bridge. The holder explicitly
reassigned RC2 at 04:37 and reported the lamp standing. No RC1 tutorial run is claimed.

RC2: before/after `/version` both report bridge `984ca4e500`,
lampos-kit0.1.32. A fresh noneditable lamp `/pip/` install used the documented
no-index/find-links/trusted-host/upgrade command with 127.0.0.1:18765 substituted.
Python3.12.10, websockets15.0.1; pip check passes. All eight installed Python files
match integration984ca4e500 (full source identity and hashes in install-identity.json).
The installed bridge binary/product build were not independently attested.

Own lock held **04:38:27.848–04:39:51.875 GMT+7**,84.029seconds, then released.
No extra wake, movement retry, injected presence, deployment, product-setting
change or SSH command. The only explicit speech is the lesson3 single Hello;
its nod and lesson6's small named yaw move are the explicit body requests.
Lesson9 may leave a task record. Lesson4 may leave an advertised tutorial topic.

| Lesson | Program result | Boundary |
|---|---|---|
| 01 | PASS,63.897ms | 145 topics/20 services/closed. Fresh shelf install also passes; browser unavailable. |
| 02 | PASS,148.675ms | Three five-joint samples/latest available. No current Mirror filter/coordinate verification. |
| 03 | PASS,1503.619ms | Spoken reply and sent nod. One voice/line matches requested Hello; zero voice/said messages in observer window. |
| 04 | FAIL,5118.653ms | Timeout with no fresh-readback success output. No retry. Runner stores error class/flags, not a traceback or internal failure location; root cause not established. |
| 05 | NO TRANSITION,60734.159ms | Program exits normally after its window; no arrival/nod success. No person staged and no presence injection. |
| 06 | PASS,2063.035ms | Explicit wait=True, matching tutorial-turn began/over, completion line. |
| 07 | PASS,198.162ms | JPEG4484bytes; mic2 16kHz mono,640PCMbytes. Payload bytes discarded in memory. |
| 08 | FAIL,32.693ms | ServiceError, no-such-socket flag; no answer/speech fallback. |
| 09 | PASS,3296.157ms | One Step line and one nonempty Final. Text discarded; printed lengths76/133 characters including prefixes. |

The wrapper catches program exceptions to continue through all lessons, so its
per-child process exit0 is not operation success. Use each row's status/output;
lesson5's PASS means normal bounded exit, not a successful reflex exercise.
Elapsed values cover exact program execution plus connection cleanup, excluding
child-process startup. Body timings below use the independent observer's host
monotonic receive timestamps; they do not claim synchronized hardware clocks.

## Body, light and speech observation

- The lesson3 nod reports began at+9858.685ms and over at+12936.392ms from
  observer start: **3077.707ms**. These arrive during lessons4/5 because
  the lesson3 raw call only confirms delivery. The later unrelated `called`
  began/over during lesson5 is retained as ambient evidence, not attributed to
  this tutorial. No tutorial5 nod request occurred.
- Lesson6 tutorial-turn began+73654.741ms, over+75679.264ms:
  **2024.523ms**. Its preparation read gives shoulder2624counts
  against reported stand2641, inside the runner's quarter fold-to-stand-distance
  threshold. This is a telemetry check, not eyes on desk clearance.
- Across lesson6 plus its three-second observation tail,69joint samples show
  yaw span2.637degrees, head-pitch span0.879degrees, other joint spans0. The
  broader sampling window is not a trajectory-isolated or independent physical
  motion measurement. Lesson3's observation includes shoulder/elbow movement.
- **84 light/drawn receipts**, all orange,level2,on. No light command is
  part of these programs; this checks observation of the drawn-state stream,
  not a colour-change test or visual brightness.
- One `voice/line` at+2375.590ms: by=skill,source=exact,text equals the requested
  five-character Hello. **No voice/said event observed**. Speech service reports
  spoken, but no person independently heard it. Raw speech text is not stored.

## Limits and reproducibility

Browser inventory failed: native pipe startup and browser access host unavailable.
No screenshots, frames, PCM or heard transcripts were saved. Step/final text was
discarded; only prefixes/lengths remain. No clean-machine/LAN-name/Windows/Linux,
human arrival, physical clearance, independent acoustic/motor or signed-release
qualification. Sensor freshness/identity is not inferred from telemetry.

`probe.py` extracts each page's one Python fence and executes it unchanged in a
fresh child using the installed client. Page/program SHA256s are in receipt.json;
locks use atomic mkdir, own token cleanup and no retries. No current lamp lock
remains. The probe's default RC1 identity would refuse RC2; the actual invocation
explicitly supplies the reassigned identity and output directory:

```sh
EXPECTED_BRIDGE=984ca4e500 EXPECTED_CLIENT=0.1.32 \
TUTORIAL_OUTPUT=<e2e>/tests-tutorial-rc032-1203 \
  <e2e>/tests-tutorial-rc032-1203/.venv/bin/python probe.py
```

Separately, the nine unchanged pages pass31 host tests/6.63s against the fresh
#9493 client95e769fbcbe (0.1.32); metadata in compatibility.json. Lesson6 already
waits; lessons3/5 use raw call delivery replies, not the move helper. The exact
source/API check is described in tutorial VERIFICATION.md. Test and device
library identities remain separate even though both report version0.1.32.

## Holder follow-up, 04:43

Lead message `marwxwrb` independently reports one failure in19 RC2 runs. The
failed attempt entered listen in149ms and the next publication beat the bridge
bus reader; successful attempts waited0.8–1.8s for topic advertisement. The
holder identifies an intermittent bridge ordering/advertisement race, not a
tutorial defect, and assigns a bridge fix with a200-run control for RC3. This
is attributed evidence; Tests did not inspect the holder's raw19-run logs or
rerun the device. Tests' own single failure does not estimate the failure rate.
RC3 remains untested here.
