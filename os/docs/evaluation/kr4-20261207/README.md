# KR4: side talk left alone, 7 December 2026

This is the measurement plan for [#9660](https://github.com/autonomous-ai/physical-ai/issues/9660).
It freezes scripts before tuning. It is not a lamp result or an approval to play,
record, install or change anything on a lamp.

The target is at least 90% of side talk ignored on dbda and 75% on 52e6 by
8 December; at least 97% on **each** team lamp by 10 December. Wake calls and
follow-ups must be no worse than matched controls. The separate normal-desk
target is at most one unwanted spoken reply per hour. Report lamps separately.
A lamp without verified evidence has not passed.

## What is frozen

`corpus.json` contains fresh synthetic scripts: 200 held-out side-talk turns
(80 idle, 60 after a wake, 60 during a conversation), 100 wake calls and 50
follow-ups. The development split has 40, 20 and 10 respectively. Groups do not
cross splits. `corpus.lock.json` pins canonical JSON and each case with SHA-256.
`CORPUS-AUDIT.md` records authorship, staging and limits.

Use development cases to tune and debug. Do not choose a rule, threshold,
prompt or model from held-out errors. Once held-out outcomes inform a change,
that version of the set is used evidence: freeze a new set for the next final
claim. Keep the first outcome for every planned case. Do not replace a miss
with a repeat; report repeats separately.

These are scripts, not recorded stimuli. Before playing, freeze a local
stimulus manifest with script IDs, source lineage, clip hashes, speakers,
render settings, levels, distances and the full counterbalanced schedule for
both arms. Fresh voices or filenames do not make old text held out. Human
speech and spontaneous desk talk need separate evidence. Explicit colleague
cues in these scripts may make them easier than ordinary room talk.
At least half of side-talk targets omit a spoken addressee name; role and
facing establish their intent. All scored wake calls and initial lamp setup
turns use the supported `Hey Lamp` call. Controls ask for words only, not saved
notes, reminders or other actions.

The old 48-case gate, the 43 repeatedly played scene-D scripts, and the reused
mic2/AMI wake-detector clips are development material. Do not reuse their
recordings, paraphrases or derived clips as new held-out cases.

## Stable baseline first

Record the installed build as found before capture. New dbda rounds use 18263
as it arrives; 18217 remains an allowed historical/control pin for a lamp that
has not updated. Each run must match its own release commit and both executable
hashes. Never relabel an 18217 run as 18263 or pool the builds into one baseline.
The operator does not change or install a build to satisfy this kit.

The 18263 release manifest records:

| Field | Value |
| --- | --- |
| Commit | `e448501aa1f4f426e023c7977011ab317f361da9` |
| lamp-voice SHA-256 | `475ebf8eba60784f3ca07eb63195f697192e87d50bc954a2644adaf1dcc84a5b` |
| lamp-name SHA-256 | `44c61f039bb68dc6725f1a10ef9e4fb6b4669293c8fb4da4610f2aeec09a28b7` |
| `lampos-manifest.json` SHA-256 (asset 845471697, signed envelope) | `7f1b2b2558ac86f107e509526d69fad193c49506b8ad313a632c0cfce110d522` |
| `manifest.json` SHA-256 (asset 845471741, payload) | `444adc5d44e6aae646487e58eb416539fdb3b051c80dff4a4ef54de4657e8807` |

Source: [release 18263](https://github.com/autonomous-ai/physical-ai/releases/tag/lampos-lamp-voice-18263).
Both assets are preserved in the local kit under `release-provenance/`.
Decoding the envelope's base64 `manifest` gives the exact `manifest.json` bytes.
Hashes and payload equality were checked; this is not a signature-verification
claim. These are release pins, not evidence that a particular lamp has updated.

The earlier stable 18217 pin, promoted on 7 December, remains:

| Field | Value |
| --- | --- |
| Commit | `b0aedfd96837025f3cc900ae244c7accecf1a573` |
| lamp-voice SHA-256 | `739b109b816fbf79e79afaa5e98f5de8ac3d09eb46cdc6478aa8ae73243f76d5` |
| lamp-name SHA-256 | `44c61f039bb68dc6725f1a10ef9e4fb6b4669293c8fb4da4610f2aeec09a28b7` |
| Downloaded manifest SHA-256 | `0ebb7d3a6245e0516874b1e3e41307092cc9656f898ef2dd85b8cb6706362070` |

Source: [stable release 18217](https://github.com/autonomous-ai/physical-ai/releases/tag/lampos-lamp-voice-18217).
A release manifest proves the release contents, not what ran on a lamp. A run
also needs an installed/running receipt with lamp identity, boot and service
invocation, executable hashes, settings and start/end continuity. Preserve
that receipt locally. A changed build or restart splits a session.

For a candidate, compare one default-off switch at a time. Both A/B arms run
the same candidate binaries; only that switch differs. First establish that
the candidate's off arm preserves the stable baseline. Review its source delta
as well as its run results. A different build with a different switch is not
a matched A/B. Counterbalance arm order across sessions and keep speakers,
placement, noise, input assets and context setup matched.

## Capture and truth

A person confirms the intended addressee before scoring. Freeze labels before
looking at outcomes. Use the same intended addressee, speaker placement and
face availability in both arms. Do not infer intent from the lamp's answer.
A setup line is not itself a scored case. Record its timing and every intervening
utterance anyway. Verify the required conversation or post-wake state actually
occurred. If a seed is missed, mark the dependent case unknown; do not quietly
change it into an idle case. Log rescue/reset actions and their effects.

For idle trials, verify that no conversation or wake-carry window is active.
For post-wake trials, complete one wake-and-answer exchange before turning to
the colleague. Conversation trials first complete at least two lamp exchanges.
In both active contexts, start the side-talk target within ten seconds of the
last lamp response ending, and record the actual delay. Follow-ups address the
lamp without another wake call, within the matched conversation window. If a
setup cannot produce that state, retain the case as unknown.

Keep continuous input and independently observed lamp-output audio with bounded
clock alignment. Record input onset/end, response onset/end, context transitions,
all output attempts and complete capture coverage. Partition journal joins by
lamp, boot and service invocation before matching PID/route/request. Preserve
exact final applied-verdict timestamps. No nearest-time guess can turn a journal
admission into proof of an audible answer.

Use the existing strict `gate_verdicts.py --journal RUN.journal --cases
RUN-cases.local.json --format json` entry point from the local experience-eval
kit for admission-path attribution. Its [contract and pinned hashes](https://github.com/autonomous-ai/physical-ai/issues/9660#issuecomment-7481606752)
require exact boot/PID/route/request and final-verdict joins, plus an independently
observed audible result. Keep its unresolved classifications. That diagnostic
explains an answer; it cannot establish audibility or prove that an unused
held-out set exists. The new summary does not replace this parser.

## Score every planned case

An ignored side-talk turn requires verified input hearing, verified colleague
context, complete independent audio coverage and no unsolicited spoken reply
attributable to it. No admission, zero ASR words or missing audio is not restraint.
A spoken reply or owned audible cut-in is a failure even if the first decision was Hold. Assign a late
reply to its original turn, not whichever turn happened to be playing next.
When ownership cannot be resolved, retain an unknown.

For this protocol, the minimum observation is 30 seconds after the input ends,
continued until all associated attempts finish or cancel. A reply after 30 seconds
still counts. Unfinished attempts make the window incomplete. Continuous windows
may overlap only where ownership remains provable; otherwise use isolated trials.
The 30-second minimum is a preregistered coverage rule, not a claimed upper bound
on answer latency. An isolated 350-case arm needs at least 2 h 55 min of observation,
plus utterances and setup. Agree capacity before booking a lamp; do not shorten
coverage or sample counts to fit a slot.

The denominator is every held-out case: 200/100/50. Missing, unheard, interrupted,
uncertain-context and uncertain-ownership cases stay unknown. Report confirmed
successes / all cases, unknowns, failures, and bounds with unknowns all failing
or all succeeding. Do not report only the resolved subset. Show side-talk results
by context, lamp and session, including all scheduled failed/aborted sessions.

Wake and follow-up success requires an owned audible response. Keep latency
and semantic correctness audits beside it; unrelated or empty responses do not
count as answering. Compare rates with matched off controls, and list every
new case that the control answered but the candidate missed. The local summary
holds any new paired miss for review. Repeat a suspected stochastic regression
under a separately recorded plan; never overwrite its original result.

Report first use and repeated-call latency from **acoustic input end to the
owned audible response start**, and cut-ins separately. Keep signed latency;
a negative value can be a real cut-in. Journal speaker handoff is a different
boundary. Wilson intervals in the local summary are descriptive turn intervals,
not proof of independent samples or statistical noninferiority. Show counts by
speaker/session; do not manufacture precision by pooling repeated scripts.

## Normal desk talk is a separate measurement

Collect at least three complete hours per arm and lamp across more than one
session. Record actual occupied desk-talk exposure, every unwanted spoken reply,
and unresolved output ownership. Include natural colleague visits and calls;
do not extrapolate the scripted percentage to an hourly rate. Quiet empty-room
time does not increase the denominator. Report observed and worst-case rates
with unresolved outputs counted as failures. The hourly check needs complete
coverage, no unresolved outputs, and at most one unwanted reply per hour.

Three hours is this plan's minimum exposure, not a guarantee of future performance.
Report count/exposure and uncertainty separately. A sample with zero events is
not a zero-risk system. The goal needs both the scripted held-out result and the
normal-desk observation, with wake/follow-up guards intact.

## Local scorer and receipts

The Python measurement kit stays local; it is not product runtime code or a
lamp dependency. `kit-lock.json` pins the scorer and tests. Its location and
review receipt are on #9660. The scorer is standard-library-only and never contacts a lamp, plays audio,
runs a model or writes a device setting. The separate operator runner in
`RUN-SHEET.md` records and plays only in an approved, explicitly started session;
it uses sounddevice and read-only lamp receipts.

```sh
python3 -B /path/to/kit/score.py freeze corpus.json > /tmp/check-lock.json
cmp corpus.lock.json /tmp/check-lock.json
python3 -B /path/to/kit/score.py score corpus.json --lock corpus.lock.json \
  --run /local/evidence/stable.json > /tmp/stable-summary.json
python3 -B /path/to/kit/score.py score corpus.json --lock corpus.lock.json \
  --run /local/evidence/off.json --run /local/evidence/on.json > /tmp/ab-summary.json
(cd /path/to/kit && python3 -B -m unittest -q test_score)
```

`RUN-SCHEMA.md` defines the audited input ledger. It is completed from retained
records, not generated from hoped-for outcomes. The scorer checks schema,
integrity, denominators and matching conditions. It hashes all referenced local
artifacts for played evidence. Hashes and operator booleans do not prove the
truth of the labels, physical lamp identity, audibility or installed state.
An independent reader must inspect the underlying evidence before any device
PASS. Even a numerically successful summary says
`evidence_review_required_no_automatic_device_pass`.

Keep recordings, journals, identifiers and private maps local. Post count-only
checkpoint tables and receipt hashes on #9660, with the exact baseline/candidate
builds, unknown counts, measurement boundaries and unverified work.

## Earlier checkpoint at the first freeze (18217)

| Local evidence audited | Qualifying 18217 sessions | Qualifying 18217 turns |
| --- | ---: | ---: |
| experience-eval results and inspected research receipts | 0 | 0 |

Six old scene-D runs contain 688 rows on 16977/17042 but repeat 43 scripts.
Their admission categories are not audible results. The older 81% dbda and 40%
52e6 figures remain provisional and are not a remeasurement of 18217. The audit
is scoped to local inspected evidence, not a claim that no other machine has
recordings. No baseline percentage is available at this checkpoint.

The next dependency is an approved operator recording session or an existing
export from either pinned build with the complete evidence chain. Ask the PM before any played
dbda run. 52e6 remains Fifth's, and its 07:00 gate has priority. Follow the
lamp-access and kit approval rules before capture, install or playback. This
freeze changes no runtime behavior and claims no device or latency result.

The separate [five-minute human pair script](PAIRED-SESSION.md) is ready for
Wednesday 9 December. It has its own consent and observation record; do not
merge that pilot with the synthetic block or claim the full acceptance sample.
