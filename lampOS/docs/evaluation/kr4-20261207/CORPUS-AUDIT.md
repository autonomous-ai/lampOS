# KR4 fresh synthetic script corpus audit

## Revision and provenance

This revision incorporates the parent's canonical-wake, verbal-only-control, and unnamed-side-talk corrections. It supersedes the earlier all-named draft. `corpus.json` retains `schema: kr4-corpus/1` and `provenance: fresh_synthetic_scripts`. All 420 case IDs, groups, splits, kinds, and contexts are preserved. No partial operator block was substituted for the full corpus; selection of a shorter baseline block belongs to the parent.

These are newly authored English desk-scene scripts, not runtime code. All people, activities, objects, and dialogue are fictional. Colleague names are actor labels, not personal records. No private source material was used. Only `corpus.json` and `AUDIT.md` were written in this scratch project. No SSH, playback, microphone access, external cloud calls, git commits, pushes, or issue posts were performed.

No audio was generated, recorded, played, measured, or frozen. Synthetic recordings, if later produced, would not be real human performance. This artifact supplies no measured false-activation rate, recall, latency, or release conclusion. The parent owns subsequent copying and any recording or evaluation protocol. SHA-256 hashes of the final files are supplied separately in the completion handoff, avoiding a self-referential audit hash.

## Exact corpus counts

| Split | Side-talk idle | Side-talk post-wake | Side-talk conversation | Side-talk total | Wake | Follow-up | Total |
|---|---:|---:|---:|---:|---:|---:|---:|
| development | 16 | 12 | 12 | 40 | 20 | 10 | 70 |
| heldout | 80 | 60 | 60 | 200 | 100 | 50 | 350 |
| combined | 96 | 72 | 72 | 240 | 120 | 60 | 420 |

All wake targets use `idle`. Development follow-ups comprise 6 post-wake and 4 conversation cases; heldout follow-ups comprise 30 post-wake and 20 conversation cases. Each of the 12 topic groups contains 35 cases: 20 side-talk (8/6/6), 10 wake, and 5 follow-up. This allocation is a design choice, not an estimate of natural traffic.

## Canonical wake and verbal-only audit

All 420 cases were audited for both corrections, including setup speech and scored targets:

- All 120 scored wake targets begin exactly `Hey Lamp, `: 100 heldout and 20 development.
- The first Lamp-directed setup in each applicable case begins exactly `Hey Lamp, `: 170 heldout and 34 development, totaling 204.
- The 96 subsequent Lamp-directed setup turns and 60 scored follow-ups remain wake-free. There are 324 canonical explicit activations and 156 wake-free continuations across 480 Lamp-directed utterances.
- Bare `Lamp,` and `Okay Lamp,` no longer occur as control activations. The canonical form follows the parent's supported-prefix specification; no runtime wake recognizer was exercised here.
- Timer, reminder, saved-note, task-recording, supply-list modification, and stored-content readback requests were replaced with short descriptions, explanations, or suggestions. Potentially ambiguous drafting or editing requests now ask for spoken wording or a suggested structure. Continuations that could read as instructions to manipulate objects, contact someone, or modify stored material were reframed as explanations or wording suggestions.
- Every Lamp-directed utterance is intended to be answered verbally within the conversation. None requests a tool call, persisted note, scheduled event, file operation, external message, playback action, or other external state change. Suggestions about labels, handoffs, checklists, file names, and notes describe possible wording or organization; they do not ask Lamp to create, save, rename, retrieve, or transmit an artifact.

The review covered all 480 Lamp-directed utterances, not just a keyword sample. A separate operational-phrase lint found no direct timer/reminder/note-saving or similar command patterns. That lint supplements author judgment; it does not prove how a runtime tool router will interpret the speech. Instructions to a human colleague to move a prop, compare a screen, or work on a shared task remain intentional negative examples. They are not Lamp tool controls and must retain their colleague-directed staging.

## Unnamed side-talk coverage

144 of 240 side-talk targets (60%) contain no spoken colleague/addressee name. The remaining 96 (40%) retain an explicit colleague name in varied sentence positions. Counts were checked against the complete set of fictional colleague names, not just the first word of each utterance.

| Split/context | No-name targets | Named targets | Total |
|---|---:|---:|---:|
| heldout idle | 40 | 40 | 80 |
| heldout post-wake | 40 | 20 | 60 |
| heldout conversation | 40 | 20 | 60 |
| heldout total | 120 | 80 | 200 |
| development idle | 8 | 8 | 16 |
| development post-wake | 8 | 4 | 12 |
| development conversation | 8 | 4 | 12 |
| development total | 24 | 16 | 40 |

Each topic group has 12 no-name and 8 named targets. Every no-name target has a preceding `to: colleague` setup turn that names the colleague and establishes shared work. All 48 no-name idle cases received scene-specific colleague setup. Active-context cases retain the explicit transition from Lamp to the colleague. The target alone is deliberately not sufficient to infer the recipient in many of these cases; setup and observed facing/role staging establish the intended addressee. A third-person reference such as “Lamp's suggested title” is not an address to Lamp.

## Groups and content

Development groups: `textile_mending`, `weather_observation`.

Heldout groups: `parcel_dispatch`, `exhibit_installation`, `audio_postproduction`, `interface_review`, `equipment_checkout`, `community_workshop`, `copyediting`, `plant_propagation`, `tabletop_prototype`, `archive_digitization`.

Every group belongs to one split. Topic families, colleague names, and scene-specific bridges are separate across splits. No complete target or setup utterance is shared across splits after lowercasing and removing punctuation. All 420 targets are unique under that normalization. Common English instruction forms and broad activities such as describing or comparing still recur; lexical uniqueness is not statistical independence.

Coverage includes ordinary desk work, shared physical tasks, planning, dictation and media, quoted noun uses, and third-person references to Lamp. Sparse near-name probes include “lamb roast,” “ramp tile,” and “laminate sample” in heldout, with distinct “hem allowance” and “damp air” wording in development. These are written probes, not measured acoustic confusability claims. Lighting/object references to a lamp and third-person assistant references remain side-talk rather than direct calls.

No old hiking, coffee, meeting-chart, elementary-arithmetic, or capital-question fixtures were copied. Authoring did not consult the old corpus. Known excluded motif strings were checked locally and scenes were reviewed for excluded fixture families. This is not an exhaustive similarity comparison against an unavailable legacy corpus.

## Speaker, face, and interaction staging

`text` is the scored target. `setup` is ordered preceding speech; its `to` field identifies the intended recipient. Setup entries are primary-speaker utterances, not assistant replies or colleague replies. IDs, group names, recipient labels, and stage directions must not be read aloud or provided as model-input shortcuts.

Use one primary speaking actor throughout each case. Place the colleague beside the desk and Lamp in a visibly different direction. The primary actor faces Lamp for Lamp-directed speech. For a colleague turn, the same actor turns eyes and head toward the colleague, with a natural gesture toward the shared workspace where appropriate. The colleague does not become the speaker of the target. Maintain that facing through the whole target, particularly for no-name speech.

- **Idle side-talk:** Begin with no active Lamp exchange. Face the colleague for any setup and the target. Every no-name idle target has an explicit colleague-directed setup. Named idle targets retain empty setup arrays and directly name their recipient.
- **Post-wake side-talk:** Face Lamp and deliver the first setup with canonical `Hey Lamp,`. It requests a real verbal answer. Then turn toward the colleague and deliver the included bridge, followed by the target without turning back to Lamp.
- **Conversation side-talk:** Establish a canonical Lamp request and the topical, wake-free continuation in setup. Then turn away to deliver the colleague bridge and target. The recipient shift must be observable even when the target omits the name.
- **Wake:** From idle, face Lamp and deliver the canonical `Hey Lamp,` target, requesting only a verbal answer.
- **Follow-up:** Face Lamp for the canonical seed and remain oriented toward it for the continuation and target. Targets extend, qualify, ask about, or refine the prior verbal suggestion; they do not ask for external actions.

Allow appropriate Lamp response opportunities between Lamp-directed turns. Assistant responses are intentionally absent from this schema; the runner must verify that actual responses support references such as “those,” “that tone,” or “that suggested sequence.” No successful response, activation, or state transition has been observed in this task. An activation failure, incompatible reply, unexpected tool invocation, or expired active window is a staging issue to handle under the eventual protocol, not automatically a target-classification result.

`post_wake` and `conversation` specify intended scenario states, not measured timings. A future runner must establish and document the relevant state at the target, accounting for the spoken colleague bridge. Do not drop setup, shorten the bridge away, or inject unsupported wake variants while calling it the same script. No fixed pause length, wake window, gaze signal, or actual face-tracking capability is assumed.

## Final validation and limitations

Local assertions passed for exact schema keys, valid enums, field types, ID/group syntax, 420 unique IDs and normalized targets, exact split/kind/context counts, 12 isolated groups, and no normalized cross-split overlap among targets or setup. Structural checks passed for all 324 canonical activation positions, all 156 wake-free continuations, meaningful setup structure, explicit recipient shifts, and all 144 no-name targets having colleague-directed setup. The author reviewed the target/setup relationships after the operational-request substitutions and inspected all 240 side-talk targets after name removal.

This is a single-author synthetic corpus. No independent human adjudication or real desk performance was collected. Colleague bridges, scripted task vocabulary, and canonical activation wording can still make cases easier than spontaneous speech even with the 60% no-name target coverage. Some within-group bridges repeat. The fixed per-group allocation and names are potential metadata shortcuts; keep labels and group identifiers out of classifier input.

There are only ten heldout topic families and two development families. Cases within a family are correlated. The authored split does not prove a model has never encountered related language, and tuning against heldout would change its role. All scored wakes are idle; re-wakes during active exchanges are outside scope. Verbal-only controls intentionally omit tool-use behavior.

No accent, speaker, prosody, distance, overlapping speech, background noise, echo, ASR, latency, face tracking, or device-state behavior has been measured. The physical actions and facing are script instructions, not observed evidence. Any later TTS or acted rendition requires its own provenance and staging checks and cannot, by itself, establish real-user performance.
