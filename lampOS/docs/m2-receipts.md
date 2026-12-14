# Speaker receipts for the Monday two-speaker measurement (#9697)

Only the measurement arm emits these records. Do not ship this commit in
the product. The collector follows the lamp-voice service journal within
one boot and one service invocation. A message beginning with
`m2_receipt ` contains one JSON object. No audio, transcript, name,
embedding or caller identifier is in the record.

## What qualifies as output

1. Start on a fresh `beat` before A. Require consecutive `serial`
   values throughout the trial. Abort on missing coverage, a restart,
   a stale reader or any kind other than `beat` or `accepted`. The
   coordinator offers a beat every 500 ms when active. Use a 1 s
   freshness limit on the lamp's monotonic clock, including at dispatch.
   A late journal line does not restore a missed trigger.
2. Match `session` (provider session) and `request` (owner turn) to A.
   Require `answer: true`. This means provider audio with spoken material
   and a whole chunk past any unspoken lead. It cannot distinguish a
   name answered in a held question's place. Join the worker verdict and
   fallback attribution for the same request before crediting a question.
   Missing or ambiguous attribution, another turn or a replacement answer
   disqualifies the trial.
3. Group by session, request, playback `epoch` and chunk `sequence`.
   Each accepted write covers [`first_sample`, `end_sample`) and adds
   `accepted_frames` to `chunk_accepted`. Require contiguous partial
   writes from zero through 240 frames. The ring's `level` belongs to
   the whole chunk. Count it only once at 240, only if positive. A
   partially written chunk cannot establish output. Reject a missing or
   repeated piece, epoch change, intervening turn or unfinished tail.
4. Use the latest qualifying `end_us` for the five-second target. A
   subsequent output moves the target. A previously observed interruption
   still invalidates it. Never trigger on `voice/playout` alone.
   `at_us` is write completion for an accepted slice. `end_us` is
   `queue_observed_at_us + floor(queued_frames * 1000000 / 24000)`,
   from `expression_out::sounds`. All times are lamp monotonic
   microseconds. This measures ALSA acceptance and projects queue end.
   Keep actual acoustic onset and dispatch separate.

## Loss and shutdown

The coordinator uses a bounded 256-row channel and never waits for space.
A single writer serializes the numbers. A full channel loses a serial
number. A failed writer leaves the feed stale. A reset, discard, gap,
rejection, cancelled tail, stale owner or invalid slice invalidates the
trial. At service shutdown the tail can be lost. Require continuous
coverage through the trial. No receipt changes speaker authority,
provider input or the normal forecast path.
