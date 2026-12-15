# Duplex sentence detection

`lamp-voice serve --turn-taking duplex` sets the policy in
`voice/src/sentence.rs`. Both the product unit and the keeper profile use it.
The simulator and product both use the duplex 600 ms silence fallback
without passing `--end-silence-ms`.
Directed replay can still measure separate endpoint profiles.

The second worker publishes Ready and its initial provider link before
rendering the stop and cancellation clips. Neither render gates listening.

The worker still records whether another person spoke in the conversation
for privacy checks. Only tests keep the per-line room and speaker history
used to join separate utterances.

When desk noticing is configured, “stop watching me” goes to the desk
consent tool path even during or just after an answer. A bare “stop”
still interrupts speech.

- Capture, admission and the wake-name reader compare adjacent source stamps.
  A skipped sequence, backwards time or interval over 50 ms breaks history.
  The live input lease is strictly under 100 ms. The microphone publisher
  drops any half packet across a gap. Recovery waits for a started reference.
- The detector keeps one continuous suffix of up to 160 ten-millisecond
  blocks. It includes a 300 ms base, up to 300 ms extra for a quiet opening
  and 200 ms before detected speech within that same buffer. A pause or
  missing evidence limits extension. A new request never replays audio from
  a cut or unanswered request.  Pre-roll begins after the last closed utterance.
  A name alone is its own turn. The next request inherits no words, audio
  or start time. Admission uses 15 seconds from an unanswered call or
  20 seconds from the last audible reply.
- PlaybackMask compares capture with the render reference. Matched playback
  becomes silence before recognition, preserving timing. Overlapping speech
  passes through. Unknown evidence cannot extend history. Confirmation uses
  the admitted line without matching or removing transcript words.
- After 200 ms of quiet the detector can ask Smart Turn Fast. With at least
  500 ms of speech a confident result can close at 400 ms. The fallback is
  600 ms. Uncertain and incomplete results share one 1,200 ms deadline from
  the start of quiet. Speech resets the pause. Introductions, fillers and
  unfinished words add no wait. Bare-call context belongs to call admission.

Host tests in `sentence`, `coordinator::tests::endpoint_session` and
`coordinator::tests::duplex` exercise these boundaries. Timings are measured
in capture blocks. Room echo, accents and device latency need separate trials.

A name-only event blocks skill write confirmation for that turn even if the transcript is in another language. A later explicit answer can still confirm.
