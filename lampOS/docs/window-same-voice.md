# Opening voice in the follow-up window

`LAMP_WINDOW_SAME_VOICE=on` is an experimental, default-off addition to
`LAMP_SIMPLE_CALL` on the only second route, with the existing
`LAMP_ATTENTION` path and a configured `LAMP_SAME_VOICE_MODEL`. Inside its
existing 20-second
renewing window, a line is held only when its local same-voice cosine
against the opening caller is strictly below `DIFFERENT_BELOW` (0.30).
A score of 0.30, a higher score, or an unavailable score keeps admission.
Explicit detector calls, taps, computer calls and lamp-owned turns retain
priority. Words in a transcript do not establish a name call. Kept lines
use the same hold, including while a 15-second call carry is active.
Outside the window this switch changes no admission decision.

The reference is the explicit opening caller, never a rolling average of
admitted follow-ups. A new explicit call replaces it, including replacing
it with unknown if that caller has no print. Lamp-owned speech, privacy
changes, validated memory-forget events and declines remove it. A received
`Did::Stopped` removes it immediately for a spoken stop and before the next
line for a hand/head stop; expiry can remove it earlier. A hand/head stop
first supplies `WentQuiet`, shortening the speech deadline without confusing
ordinary turn completion with a stop. The existing simple-call follow-up deadline
still applies, now without a known opening voice. A late print may fill
only its own still-live opening token. Reused request numbers cannot
resurrect a prior window's print.

## Lifetime and failure behavior

The local `lamp-same-voice` child and configured `LAMP_SAME_VOICE_MODEL`
make prints asynchronously. This separate, conversation-only cache never
feeds enrollment, memory, services, identity confirmation, a bus or a
network request. PCM and embeddings cross only the existing local child
pipes; neither is written to a file or sent off the device by this feature.
The product's unrelated services/enrollment behavior is unchanged.

Before a call verdict, at most one bounded clip is held in memory; it is
not printed outside a conversation. A rejected room line discards that
clip. Once a conversation opens, retain at most four line prints plus the
fixed opening reference. Each print uses at most `ASKED_AT` samples:
0.3 seconds of pre-roll and 1.5 seconds of speech at 16 kHz. Short lines,
lines beginning over the lamp's voice or wait cue, missing/busy/loading
models, failed inference and invalid prints are unknown and cannot hold.
There is no inference wait at admission. Thus a quick follow-up before
the opening print is ready remains answered.

Every actual speech-end update advances expiry to that end plus 20 seconds;
a cut can shorten it. Expiry is checked before every read and input, and
on the existing worker's 2 ms nominal idle tick. Prints are unusable after
the deadline, even if scheduling delays reclamation until the next tick.
A provisional caller with no answer has at most 20 seconds of retention.
Expiry clears clips, entries, the reference and pending-token eligibility;
late child replies are discarded. It does not restart an expired reference
if later speech opens another window. The local model can remain warm.
Memory-forget events use the existing
validated, bounded subscriber (at most eight per look, 500 ms cadence);
any accepted forget clears this anonymous conversation cache. No person
identifier is retained by the feature.

## Measurement and release gate

The host target is less than 1 ms for the added cached comparison, first
and repeated, with no waiting for inference. Cold/busy/failing inference
must preserve admission. Host rule tests use deterministic printer stand-ins;
these establish lifecycle and admission behavior, not recognition accuracy.
The required recognition check compares ten distinct synthetic follow-ups
per evaluation voice against that voice's opening line. False differences
must be 0/10 for each voice. Report the inference engine, model and fixture
SHA-256s, runtime cut, scores, unavailable cases and alternating-voice holds.
Synthetic inference is not a measurement through the lamp microphone.

This PR may be pushed and read but must not enter a train. It needs the
interleaved dbda A/B after #9216's pair, with bad moments/hour, same-person
false holds, print coverage and latency measured, then the product owner's
explicit yes. No switch is installed or enabled by this change. Test
one-person follow-ups, two alternating voices, short/no-print lines,
explicit calls, overlap, privacy, stops, expiry and the off path. A/B and
put-back are performed only by the authorized lamp holder.

## Synthetic inference receipt (1 December 2026)

[Scores and artifact pins](verification/window-same-voice/synthetic-inference.json)
and [fixture definitions](verification/window-same-voice/synthetic-fixture.json)
record real local tract/CAM++ inference using the gate voices at rate 185.
Each voice has one opener and ten distinct follow-ups; comparisons always
use the fixed opener. This is a newly rendered expansion, not Fifth's exact
waveforms and not a timed conversation or the new integration itself.

| Voice | Own false different | Opposite-voice below 0.30 | Missing prints |
|---|---|---|---|
| Daniel | 0/10 | 10/10 | 0/11 |
| Samantha | 0/10 | 10/10 | 0/11 |

These counts hold for fixed early cuts, full utterances and the existing
TurnDetector example. Fixed early input is 300 ms zero pre-roll plus the
first 1,500 ms of rendered audio. Early same-voice minima are 0.5393 and
0.6051; opposite-voice maxima are 0.1861 and 0.2656. The TurnDetector's
closest selected score is 0.2798, 0.0202 below the threshold; four-decimal
pair output does not create a threshold ambiguity here. All 22 clips
produced prints; no-print behavior is covered by integration tests, not
this acoustic denominator. The legacy detector example accepts 1.5 s total
clip length, whereas this feature requires 1.5 s excluding pre-roll.

On this Intel Mac, early model load took 1,801 ms; 22 per-print inference
times were 72–141 ms (median 93.5 ms). Those costs run in the local child,
not the synchronous admission comparison. This candidate uses a separate
child/cache from existing services printing, so extra CPU/RSS and coverage
under contention must be measured on dbda; no lamp cost is claimed.

Reproduction: render each JSON fixture with `/usr/bin/say -v VOICE -r 185
-o FILE --file-format=WAVE --data-format=LEI16@16000 TEXT`. Run the existing
`lamp-same-voice pairs MODEL LIST.tsv` for full and fixed early clips;
LIST is `ordinal<TAB>path`. The runtime-cut check uses the existing
`same_voice_pairs MODEL INDEX.tsv --end-silence-ms 600 --pairs` example,
with `path<TAB>synthetic-voice` rows. Its detector adds the documented
600 ms lead and 2.5 s tail. Compare each opener to its own ten follow-ups
and the opposite voice's ten; count strictly below 0.30. Pin the model,
executables, source and generated clips as in the receipt. The local
orchestration script's SHA is recorded; it was not added to the Rust-only
repository. Generated audio was temporary and removed; no embeddings were
saved. Hardware, speaker playback, a real person and cloud inference were
not used.
