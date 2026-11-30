# Local human attention (#9157)

`LAMP_EYES_ATTENTION=on` in `lamp-eyes`, with `LAMP_BUS=on`, adds
`humans/attention` for the shared world state (#9154). It is off unless set
exactly to `on` and is absent from product units. It projects judgments the
eyes already made; it does not enable a detector, recognizer, mesh, gaze
model, microphone, behavior or extra camera read. Existing switches retain
their meanings. In particular, mouth motion remains unknown when speaking
analysis is off or cannot measure that face.

The optional [world consumer](world.md#optional-attention-evidence-9154-9172)
has its own `LAMP_WORLD_ATTENTION` switch. It reduces this topic to counts
and closed states, preserving unavailable versus observed empty. Both
switches remain off pending their reviews and lamp ROWs.

## Wire contract

The declaration is `lamp_msgs/HumanAttention`, version 1, source `eyes`,
kind `latest`, period 500 ms, lifespan 2 seconds. A synthetic example:

```json
{"observed":true,"faces":[{"id":"f1","facing_lamp":true,"mouth_moving":null,"known":false}]}
```

Only these fields are accepted. There are at most 16 distinct passing
track IDs, canonical `f1` through `f4294967295`. They come from the existing
tracker and are scoped to this publisher's boot. They are not person IDs;
do not join topics or boots using the bare string. An invalid, duplicate
or overfull list becomes unavailable, never a partial room count.

- `observed:true, faces:[]`: a completed detector look found no face.
- `observed:false, faces:[]`: evidence is unavailable, including privacy
  closure, camera loss, unreadable input or a look skipped by the existing
  change detector. A missing or expired message also means unknown.
- `facing_lamp`: the existing per-face head-pose verdict, or `null` when it
  cannot be measured. This is head direction, not gaze or proof of address.
- `mouth_moving`: the existing per-face speaking verdict mapped from
  yes/no/unknown to true/false/null. Unknown is not silence. Motion alone
  does not prove speech, its words, or whom it addresses.
- `known`: a full-bar enrolled recognition match for this same continuously
  present passing track, made less than 2.5 seconds before this capture.
  False includes not checked; the existing recognizer checks one selected
  face, so other faces are not all marked known. No held name, follows link,
  lower-bar rematch or takeover result qualifies. This flag is not identity
  ground truth and must not authorize naming a person.

The consumer must validate declaration, source, boot, shape and freshness,
and handle unavailable/expired as unknown. Each verdict describes its
captured look, not a continuously observed promise between looks. In
particular the 2-second message expiry does not extend the time at which a
known match was checked. The planned world's `talking_to` judgment still
needs its own audio and ambiguity rules; this topic does not decide it.

## Timing, loss and privacy

Positive evidence is published at most twice a second from completed looks.
Loss of a track, positive facing/mouth verdict or known match bypasses that
cadence. Empty and unavailable values are sent once per change; publisher
heartbeats never replay or freshen a payload. Mouth judgment keeps its
existing look cadence, since downsampling its input to 2 Hz would change
its temporal evidence.

Capture time, not completion time, stamps the new payload. A zero, future,
repeated, backwards or at-least-2-second-old capture is unavailable. The
opening camera grant must still be held after the look's slow work; a
close/reopen cannot authorize an old camera's evidence. When attention is
enabled, a replaced grant also retires the old port so fresh evidence can
resume after reopening. Linux stamps the host monotonic clock; hosts without its boot identifier subtract processing
age from the wall-clock expiry. This is an age bound, not a hard deadline
under thread suspension or filesystem stalls.

Privacy loss, camera failure/reconfiguration, unreadable input and a
successful forget clear pending matches. A miss from the full-bar
recognizer, disappearance from a completed look, grant change or 2.5-second
recognition age also clears the corresponding known evidence. A late result
cannot reinstate it under another grant. Publication uses the existing local
bus; a failed write relies on the last value's capture-bound expiry.

No pixels, landmarks, boxes, embeddings, names, persistent identity,
confidence scores, audio or words enter this topic. State is bounded and in
memory; the bus keeps its ordinary latest value. The support exporter counts
the topic among omitted messages and never includes its payload or IDs.
Nothing here sends attention to a cloud service or changes interaction rules.

## Reuse and evidence boundary

Reuse `bus_out::message_observed`, `facing`, `Mouths`, `Ids`, and the existing
recognizer's actual result before identity fallbacks. The existing head-yaw
math also appears in V1 `hal/drivers/tracking/gaze.py`; its thresholds differ
and are not silently imported. lampOS's current facing boundary widens from
60 degrees centrally to 90 at the edge, with a face-width and visible-marks
gate. Existing optional pitch/gaze analysis is separate. No new model,
inference dependency or inference call is added by this switch.

The recorded replay uses 277 numeric observations from the saved
[lamp-52e6 mouth trial](verification/mouth-real-lamp-52e6-20261019/README.md):
119 near-closed, 39 close-control-closed, 119 close-control-reading. The
first two contain only unknown verdicts; the reading set has 34 yes and 85
unknown. Their original boxes produce passing IDs for replay only. These
files contain no recorded pose, track ID or recognition label. Tests verify
projection of these verdicts, not physical classification accuracy.

Single faces facing/turned and speaking/silent, two faces facing each other,
track swaps and stale grants have synthetic state-machine coverage. First's
23:40 ruling on 30 November assigns host coverage to synthetic tracks: no
recordings with people are to be kept. The real pose/two-person scenes and
CPU/NPU/latency measurements belong to First's planned lamp-dbda session at
10:00 on 1 December, with the same two consenting people as #9134's swaps.
Real-lamp cost, capture-to-publication latency and accuracy remain unverified.
Fourth has no lamp; this change stays off pending the assigned readers and
that artifact-pinned device row. The initial added host cost target is under
1 ms per look at 1, 2 and 16 faces. The cost probe separates projection/JSON
from local bus publication, including first and repeated work. Host
projection cost met that target, but the synchronous publication tail did
not; the host receipt preserves that limitation rather than narrowing the
original target after measurement.

The [artifact-pinned ROW procedure](verification/eyes-attention-9157/README.md)
names the scene, timing, privacy and off/on cost checks and receipt fields.
The [host receipt](verification/eyes-attention-9157/host-evidence.md) records
the executed checks and their limits.
