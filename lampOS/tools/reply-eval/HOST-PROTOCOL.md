# Host, typed, 18217 · supplementary baseline

> Historical protocol notice, 8 December 2026: the blanket absolute-path
> relocation claim below was incomplete. Enabled service and made-skill routes
> retained hardcoded host paths. This is a source/configuration finding, not
> evidence that private state was reached. The new
> [50-request development protocol](../../docs/evaluation/development-50-20261208.md)
> uses explicitly audited, identical-arm off switches and private state paths,
> with separate limits for the worker's owned IPC namespace and read-only OS
> metadata. It does not retrospectively change earlier captures or scores.
> Its 20 selected master rows are now development-exposed; the original master
> remains 200, but later fixes cannot claim that all 200 remain held out.

This is a separate diagnostic slice, not the two physical lamps or human goal.
The 200-request master denominator stays intact. No held-out wording, criteria,
slot or comparator setting changes. Tests classified the authored items before
this host capture: `data/host-classification.json`, digest
`8ecbd0d208b1eb40f395abce61accdf841163624e0ca924b8557e24da2edf4a8`.

- 167 dialogue items: 120 public requests plus 47 authored dialogue items.
- 13 conditional host-state items: run only against the genuine unavailable
  memory/app/task paths in this isolated host environment. Report separately as
  unavailable-state coverage. No successful fake tool results or durable-state
  claims. This does not replace a later test with real disposable services.
- 20 physical-scene items: leave unrun here; retain their rows in the master.

Build the unchanged voice worker at stable 18217 commit `b0aedfd968`. A capture
adapter starts that binary through its own `process::Worker` API and forwards
the product argument helpers in their original order. A loopback speech-to-text
fixture returns the frozen typed words; synthetic PCM only frames each turn.
Each request is explicitly computer-opened through the worker's `TurnOpened`
input, so the wake gate admits it without changing the frozen words. Wake
detection is outside this diagnostic.
The worker uses its real spoken DeepSeek route, character and tool declarations.
Capture the worker's reply transcript and final/error events; discard generated
PCM without playback. On the synthetic smoke, the approved staging relay
accepted DeepSeek chat but returned HTTP 401 for ElevenLabs. The worker still
emits reply text, its finished marker and generation completion. Score those
text replies only; retain speech failures separately and claim no delivered
audio. The final empty transcript marker terminates the deltas; it does not
replace the accumulated text. Each item has a fresh worker and state directory; context
turns precede its final request in the same session. Keep prelude outcomes and
the first final attempt. A fixture is input transport, never a successful tool.

Do not use `ChatIn` for this baseline. At this stable commit its `Chat::new`
selects `second.json`'s GPT-4.1-mini, independently of the spoken DeepSeek switch.
`Written` also represents the lamp's own note, not the person's spoken turn.

Enable `LAMP_VOICE_LOOPBACK_SERVICES=on` for the local STT fixture. Its credential
is a fixed synthetic string; the relay credential goes only to the approved
staging origin. Retain other unit switches, relocate absolute runtime paths,
and pin remote service addresses to that origin. Record worker, adapter, fixture
and unit hashes plus the effective environment. No microphone, camera, speaker,
body, app or memory-service process starts. Speech recognition, acoustic timing,
and real physical behavior are untested. An adapter failure stops collection
until diagnosed; no scored retry replaces a first attempt.

The comparator uses the existing frozen neutral profile. Bind no gold criteria,
source labels or rubric to either model. Keep captures and the answer mapping
private. Reviewer packets use identical neutral observation wording for shared
text-only conditions and include any relevant actual prelude/tool outcome;
collector, host and relay labels remain outside the packet. Natural identifying
words in replies remain unchanged and must be flagged by judges.

Report completion and quality/preference separately for the 167 dialogue items,
13 unavailable-state items and the full 200-row master. The two original slots
are question assignments, not evidence of two machines. `scope: host_typed`
forces the scorer to report by slot and prevents certification of the spoken
lamp goal. Partial comparator coverage also prevents any blind goal verdict.
The two judges remain Reviewer 1 and Reviewer 3, independently and blind to
source. Their preference result remains an agent proxy. Physical replay and the
people's timed pilot are still required.
