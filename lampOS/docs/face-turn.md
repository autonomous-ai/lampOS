# Looking toward a caller

With `LAMP_FACE_TURN=on` in voice, eyes and body, a spoken “Hey Lamp” opening on the second voice route can turn a calibrated lamp toward a seated caller. The two side capsules supply a single processed mono signal. The head's pitch comes from the unit's measured pose and its yaw comes from a face in the camera. An off-screen caller can be missed. The switch is off by default.

## What starts a look

The existing simple-call rule publishes its admission time, source session and request number on `voice/call/admitted`. A bounded, nonblocking observer does this independently of the voice verdict and answer. A detector hit alone, a carried line, a tap and a computer call cannot start the gesture. An opening is consumed once. A stop, superseding call or privacy loss can retire it.

The eyes bring one detector look forward to the first qualifying post-admission exposure. Ordinary looks keep their cadence. Only a driver timestamp on the host's monotonic clock at the start of exposure qualifies. The eyes publish the count before selecting a face and supply its centre only for one full, sufficiently large face within the image. Two faces, a clipped face or an empty image supply no yaw. The call-only look publishes geometry without writing a picture or changing who the lamp recognizes.

## Which head movements are possible

An upright, settled lamp may start toward the calibrated pitch. During that motion it can select one visual yaw. If it is already at pitch, yaw may be the first movement. A face near the centre needs no yaw. The body ends acquisition at first settle or after 500 ms. It holds the last successfully commanded heading while the call listens and thinks and yields when the mood moves on.

A folded lamp follows its ordinary voice-driven rise. If Listening acquired a single face, its gaze may finish one correction in Thinking once the lamp stands safely. This carries the standing pitch forward. A correction already made while listening uses up that opportunity. The face must still be visible when the safe correction begins. A stop, competing owner or loss of privacy retires the call. The branch neither chooses a replacement face nor starts a search.

The existing body writer enforces slew limits, reach, hand/load/temperature protection and the final measured envelope. A lease or serial fault cannot revive an unsent goal. A fresh permitted microphone lease and an open camera in the matching generation are checked at the writer. Open cameras renew their 500 ms lease from actual exposures independently of detection. A close invalidates the generation.

## Unit binding

The voice requires `LAMP_SIMPLE_CALL=on` and the observers require the lamp bus. The body reads `LAMP_FACE_TURN_BINDING` once at startup. Its value is the absolute path to a JSON object of at most 16 KiB. Keep measurements with the physical unit and its placement. A missing or mismatched binding disables call-driven motion.

| JSON field | Measured value |
|---|---|
| `unit`, `device`, `standing_pose` | Body unit label, configured servo device path and the exact five configured standing encoder counts in body-pose order. |
| `camera_binding` | Verified USB vendor and product as four lowercase hex digits each, physical port and negotiated size, formatted as `vvvv:pppp@port/widthxheight`. A camera reopen at a different port or size invalidates the measurement. |
| `measured_at`, `calibration_id` | Date and reference identifying the unit's physical calibration. |
| `pitch`, `pitch_bounds`, `yaw_bounds`, `yaw_mapping` | Seated pitch in encoder counts, inclusive calibrated bounds, and signed yaw counts corresponding to an image edge. The body intersects these with live mechanical bounds and its standing yaw limit. |

## How to measure the candidate

Match a request's admission to the eyes' monotonic exposure and ready timestamps, the body's `accepted` and `usable_yaw` journal entries, and its first changed successful pitch/yaw goal (`first_goal_written`). Record first physical movement separately from readback or synchronized observation. Record the independently annotated acoustic call end and first frame containing the correct caller's full face. A goal timestamp alone cannot establish either physical boundary.

The [voice-eval exporter](voice-eval.md) counts messages on the three caller-gaze topics in `left-out.json`. It omits their payloads, including request IDs and face coordinates. Use the synchronized local receipts for the timing measurements.

For #8971, First and Tests pair off/on trials over 3 seats, 2 distances (0.6 and 1.2 m), 2 starting poses, 2 initial face states and 10 repeats. Each arm has 240 planned calls, 120 per starting pose. Report the poses separately. The candidate needs 216/240 within the two-second framing limit. Keep misses, ambiguous faces and timeouts in the planned denominator. [Monday protocol](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7241801677)

| Starting pose | How to measure first motion from admission | Start of the 2 s clock to the caller's full face |
|---|---|---|
| Upright | The first changed pitch or yaw goal must arrive within 200 ms at p95. Check physical movement independently. | Independently marked acoustic call end. |
| Folded | The switch must add no delay to the ordinary rise. Compare matched off/on starts on the same fixture or lamp. Record the first whole-count arm command and first encoder departure for both. | Completion of the natural rise. |

Record the call end, admission, rise onset, rise completion and full-face time on the synchronized row so the original intervals can be reconstructed. Use encoder readback or independent observation for the actual rise. If a rise was already under way at admission, preserve that ordering. The later visual-yaw write measures a different event. The body publishes joint readbacks on `body/joint_states`. The simulator records the first full standing pose at which both measured arms are within their normal arrival tolerance. Use the ordinary rise profile in both arms. Capture to usable body yaw must be at most 100 ms at p95. [Framing clocks](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7249365548) · [Folded A/B ruling](https://github.com/autonomous-ai/lampOS/pull/9006#issuecomment-7249827331)

In the upright simulator the first changed head goal arrived 20.08 ms after admission. From a verified stationary folded start, both switch states gave the first whole-count arm command at 240.08 ms and the first encoder departure at 260.24 ms. Both completed the rise at 4.70016 s. The paired onset difference was 0 ms. With the switch on, the first changed visual yaw was observed 120.08 ms after rise completion. These are single simulator trials. Upright p95, the folded on/off comparison on the lamp and independently labelled framing still require the consented run.

The separate six-speaker, five-bearing #8846 gate retains its original acoustic-call-end clock, 228/240 within 1 s and 76/80 correct fault suppressions. Compare cold starts, repeated calls and slow dependencies. Default-on requires the product owner's decision on the consented lamp evidence. [Frozen framing rubric](https://github.com/autonomous-ai/lampOS/issues/8846#issuecomment-7231538404)
