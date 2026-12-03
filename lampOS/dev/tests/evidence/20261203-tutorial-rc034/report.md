# Exact tutorial RC3 run, 3 December 2026

Tests executed the nine exact Markdown Python blocks at tutorial
`be1a00ad28a8a922960fe6399ec5cf7c1e66a974`, using the lead's existing localhost
tunnel to dbda. The batch held its own shared lamp lock from
**07:06:33.265 to 07:07:53.174 GMT+7** (79.911 seconds), then closed connections
and released only its own lock. The first two acquisition attempts stopped at
the holder's RC3-install lock before any tutorial/observer; `preflight.json`
records them. No tutorial was retried.

Before/after and between-lesson `/version` checks report bridge **147f2417c3**,
bridge version 0.1.0, built-in library note0.1.33. The actual laptop client is
**lampos-kit 0.1.34**, Python 3.12.10, websockets 16.1.1. The lead explicitly
assigned this combination while the newly documented 0.1.35 release was pending.
This is not a0.1.35 install/runtime receipt or an installed binary/product-build
attestation.

## Installation and source identity

A fresh venv installed the single GitHub release wheel:

```sh
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.34/lampos_kit-0.1.34-py3-none-any.whl
```

`pip check` passes. The installed distribution's direct-URL SHA256 equals the
GitHub asset digest `d8e73c7e9db3dce22f3c77b04da2bc7e4b2427e456324346d6dfe8df5b619ae5`.
All nine installed Python files match release source
`27b9bbe7180ed688eb29d9fc37e610cfae7ffa97`. An initial comparison against the
assigned bridge source found that it carries the older0.1.33 library; the
per-file differences are retained in install-identity.json rather than claimed
as a matching source. The package/source match is against the release's own
commit. No lamp-shelf or branch-archive installation was used.

The same installed wheel passes31 tutorial tests in 6.14 s with its matching
release fixtures (JUnit6.130 s), zero failures/errors/skips. An earlier host pass
used the older bridge-source fixtures; both are labelled in compatibility.json.
The host gate ran at c7de950f73; the later be1a00ad28 install-version prose change
was checked to preserve all nine Python programs and tests. Programs01–08 are
also byte-identical to the earlier RC2 batch;09 only changes timeout 30→90.
Page/program hashes and program-comparison.json establish these boundaries.

## Exact program results

| Lesson | Result | Program plus cleanup |
|---|---|---:|
| 01 | PASS: connected,184 topics/20 services, closed | 47.824 ms |
| 02 | PASS: three five-joint samples and latest available | 186.363 ms |
| 03 | PASS at service boundary: spoken reply and nod sent | 1422.317 ms |
| 04 | PASS: fresh matching nonce read back; unique tutorial topic | 76.908 ms |
| 05 | PASS at delivery boundary: empty→occupied condition satisfied after ignoring startup; one nod requested. That nod subsequently dropped; see below. | 52055.049 ms |
| 06 | PASS: named tutorial-turn completion reported | 2073.878 ms |
| 07 | PASS: JPEG 18226 bytes; mic2,16000 Hz,mono,640 PCMbytes; payloads discarded | 628.357 ms |
| 08 | PASS: nonempty fast-model answer; text discarded, printed length 14 including prefix | 1176.257 ms |
| 09 | PASS: one Step and one Final, printed lengths 43/117 including prefixes; text discarded | 3004.481 ms |

These are nine successful **program checks**, not nine fully qualified human
lessons. The wrapper catches exceptions, so its process exit is not the verdict;
use each row's status/output. All nine child stderr lengths are zero. The batch
made no presence injection, extra wake, automatic retry, deployment, product
setting change or SSH command. Models received only the exact tutorial prompts.
No human leave/return was staged or independently observed: lesson 05 establishes
the real topic's reported transition, not a person's identity or actual arrival.
No receive-to-dispatch reflex latency was measured.

The former RC2 lesson 04 timeout and lesson 08 missing socket did not reproduce
in this single run. This does not establish a failure rate, repeated-run
reliability, a one-second latency guarantee or final release qualification.
Separate CLI/weather workflows were not executed.

## Body, light and speech observations

Observer timestamps are host monotonic receive times, not synchronized hardware
execution timestamps. The observer stays for3 seconds after 03/06 and10 seconds
after 09. Joint spans cover a program and its observation tail, not an isolated
trajectory or independent view of physical motion.

- Lesson 03's nod reports began at+2772.596 ms and over at+5852.428 ms:
  **3079.832 ms**. Its over arrives during lesson 04 because the raw service call
  checks delivery, not completion.
- Lesson 05's nod begins at+58549.694 ms and is **dropped** at+59007.424 ms,
  during the start of lesson 06. There is no matching over for that nod. The
  runner waited only 0.2 s after the delivery-only lesson 05; the next move overlaps
  the pending nod. The dropped event supplies no reason, so the exact cause is
  not established. Do not count this as a completed reflex nod. No retry was
  attempted. Future sequential physical walkthroughs need to wait for the prior
  body's completion before advancing; that would be a new run, not this receipt.
- Lesson 06's tutorial-turn began+59030.127 ms and over+61030.947 ms:
  **2000.820 ms**. Shoulder2624 counts versus reported stand 2641 meets the runner's
  quarter fold-to-stand-distance prerequisite. Desk clearance was not observed.
  Its66 joint samples span **1.494141 degrees yaw** and0.703125 degrees pitch;
  other joint spans are0. These observations do not establish that the body
  physically reached the requested3 degrees.
- An unrelated idle gesture during05 is retained as ambient evidence, not
  attributed to the reflex program.
- **76 light/drawn receipts**, all orange/level2/on. No explicit light command
  was part of these programs; this is observation, not a colour-change test.
- Two voice/line metadata events: one ambient lamp/reply during01 (33 characters,
  no text retained), and one skill/exact line during03 matching the requested
  five-character Hello. **No voice/said event** was observed. There is no
  independent human acoustic check. No task-news line was observed during09 or
  its 10-second tail; that does not prove silence beyond this window or that
  #9461/device gates passed.

## Limits and reproduction

The existing Mac uses the holder's tunnel, not fresh LAN/mDNS permission setup.
No new browser/Mirror, human arrival, physical clearance, independent motor or
hearing, clean-OS, Windows/Linux, app-switch lifecycle or signed-release
qualification. Camera frames, PCM, heard transcripts and generated answer/step
text were not saved. Only metadata, prefixes/lengths and the known-Hello equality
check remain. No lock or live observer from this batch remains.

The retained probe extracts each exact Python fence and executes it unchanged
in a fresh child. It checks source identity, bridge identity and the assigned
window, uses atomic lock acquisition/own-token cleanup and a540-second budget.
Lesson 09 retains its 90-second deadline; the child watchdog permits 110 seconds.
The installed client and pending documented install version remain separate.

```sh
<e2e>/tests-tutorial-rc034-1203/.venv/bin/python -u probe.py
```

Raw receipt, installation identity, host compatibility, program comparison,
preflight record, probe and this report are hashed in manifest.json. The
summarizer is included to reproduce the body durations and metadata counts.
