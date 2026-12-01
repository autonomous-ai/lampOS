# Words addressed to the lamp in the conversation window

`LAMP_WINDOW_WORDS=on` adds one optional veto to `LAMP_SIMPLE_CALL`: a line
otherwise admitted by its 20-second window can be held when the chat model
returns `room`. Off by default. This candidate is **train-hold**: the owner
measures and turns voice rules on one at a time. No lamp activation is implied.

Explicit calls and lamp-owned turns keep priority. `lamp`, `unknown`, malformed
output, unavailable configuration, network errors and late answers preserve the
existing admission. A stored verdict only applies to the same request and exact
final transcript; it cannot be carried into another line or bypassed through the
kept-line window path. Call-carry outside the window remains unchanged.

The provider task starts an independent request at end of speech using any words
already available from streaming STT. It never blocks capture. The last forwarded microphone packet's capture timestamp fixes a one-second
deadline, including queue delay since that packet and final-STT delay. This is
a conservative bound before the coordinator's End; a missing/future timestamp
cannot hold. Acoustic end-of-speech and endpoint detection latency still need
lamp measurement.
If the final words differ, the partial verdict is discarded and a new request
may use only the remaining time. No text at end means waiting for final STT
before starting, with the same deadline. No extra second starts at final STT.
The asynchronous turn may wait to that bound before final admission; this is a
latency cost, not proof of first-audio latency on a lamp.

This candidate runs only on the native DeepSeek chat route; a personal-model
override or another chat route leaves it inactive. The request uses the lamp's
configured DeepSeek route and existing streaming
HTTP client, thinking off, no tools, temperature zero, at most 32 output tokens
and 128 response-text bytes. Only a closed JSON verdict is accepted. The prompt
is [in the source](../crates/voice/src/window_words/prompt.txt). It judges the
recipient, not whether words form a question or change subject. Unknown is kept
separate from a clear room verdict.

Conversation context stays in memory: up to 64 lines, 32 KiB total, each at most
4 KiB. It contains recognized speech and complete pieces of the current spoken
request's reply handed to the speaker. Unprompted reply text and incomplete
pieces are unavailable to this context. It carries no identity metadata, gaze or persistent-memory metadata. Held room lines
are retained as context too. Long lines are not truncated into a possible hold.
At most one model task and four exact-text verdict receipts are retained.
A newer request cancels older work; privacy changes, explicit stops and successful
forget invalidate cached and in-flight work. Authority retirement cancels old
work while preserving a completed conversation for its follow-up. Repeated quiet
notifications never extend the original 20-second expiry. Expiry removes context on the
worker's existing idle tick. No content, prompt or model response is logged,
written to disk, published on the bus or sent to any additional provider.
Counts, closed verdicts and elapsed times are diagnostic output.

The offline script experiment is useful evidence, not product qualification:
34/38 failures held with prior reply text unavailable, but 26/38 with synthetic
reconstructed replies; both wrongly hold 0/10 simple scripted follow-ups. Actual
ASR, interrupted speech, genuine subject changes and the actual lamp's timing
remain to be measured. See the PR's pinned arrival receipt for this implementation.

The production-adapter host replay returned valid verdicts within one second for
**37/48** gate lines, would hold **20/38** baseline failures and wrongly held **0/10**
scripted follow-ups (two timed out and retained admission). This does not meet
the 90% target and does not qualify lamp timing. See the
[pinned host receipt](verification/window-words-20261201/README.md).

The [lamp comparison kit](verification/window-words-20261201/lamp-session.md)
uses one pinned build with the switch off/on; First books and runs it.
