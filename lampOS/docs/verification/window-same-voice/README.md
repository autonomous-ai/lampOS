# Window same-voice candidate: host evidence

This is a default-off sensor candidate for #9154. No train, merge or lamp
activation is authorized by these host results. The measured dbda A/B after
#9216's pair and the product owner's yes remain required.

- [Behavior and lifetime](../../window-same-voice.md)
- [Synthetic fixture definitions](synthetic-fixture.json)
- [Real inference scores and SHA-256 pins](synthetic-inference.json)
- [Host validation commands and source fingerprints](host-gates.json)

The primary synthetic voices are Daniel and Samantha, local Mac `say` at
185 WPM. One opener plus ten distinct follow-ups for each voice, always
against the fixed opener. Both have 0/10 false differences and 10/10
opposite-voice scores below 0.30. All 22 prints are available. The early,
full and existing TurnDetector cuts agree. This is a new synthetic
expansion, not Fifth's exact waveforms or the new runtime integration.
No unavailable print is counted as a correct same-voice classification.
No person, microphone, lamp, playback or network inference was used.

Deterministic runtime tests separately cover same/other/short prints,
fixed reference and explicit caller replacement, boundaries and unknowns,
kept lines including owned lines, expiry/late tokens, stop/privacy/forget,
product environment forwarding and tool work before the first answer.
The real-bus forget test uses the existing validated memory source.

The cached comparison measurement covers 192-dimensional in-memory
vectors, an uncontended lock and no bus or inference; it is not response
latency on a lamp. Real inference costs run in a separate child, not in
the admission decision. Its added CPU/RSS and overlap/late-result coverage
still need measurement on dbda.

Before the final gate, tests caught an overlapping-timestamp synthetic
fixture, a missing worker environment allowlist entry, and the audit caught
a `Worked` event incorrectly reapplying the prior conversation's deadline.
The fixture, forwarding and lifecycle fixes are recorded in the source;
`host-gates.json` distinguishes earlier attempts from the final runs.
The audit did not substitute the assigned Seventh and Reviewer-three reads.
