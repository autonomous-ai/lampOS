# Gate admission-verdict scorer

`gate_verdicts.py` reads an existing count-only pai-voice journal (`lamp-voice` in exports from before the
rename). It implements
[Fourth’s classification contract](https://github.com/autonomous-ai/physical-ai/issues/9154#issuecomment-7300757204)
and performs no device access, audio capture, model calls or utterance
reconstruction. The operator selects the gate group; the scorer does not infer
that two people were present.

## Journal-only report

```sh
cd ~/lamp-tools/experience-eval
python3 -B gate_verdicts.py --journal results/two-person-gate.journal --format json > results/two-person-verdicts.json
python3 -B gate_verdicts.py --journal results/two-person-gate.journal --format table
```

Each request becomes a **local ordinal**, with word counts, timestamps, the
logged verdict (`held`, `answered`, `mixed`, `unknown`) and closed reason codes.
Answered means the logged admission, not proof that audio was audible. Canonical
answer-attribution categories remain `unresolved` without a case/audible join.
No request, process, boot, person IDs, raw reason strings or utterances leave the
report. Fixed reason literals are recognized internally and exported as codes.

For a group inside a longer export, add `--start` and `--end` (Unix seconds or
ISO 8601 with explicit timezone). Selection is `[start,end)` on the journal’s
clock, using the first heard-count event or first verdict when no heard event
exists. All verdict history of a selected request remains intact.
`--nonempty` selects only rows with exactly one positive word-count observation;
excluded rows are counted. By default zero-word and verdict-only rows stay
visible. Neither option establishes fixture-case identity.

## Fixture-case classification

With locally verified case-to-attempt and audible-result evidence:

```sh
python3 -B gate_verdicts.py --journal results/two-person-gate.journal --cases results/two-person-cases.local.json --format json > results/two-person-categories.json
python3 -B gate_verdicts.py --journal results/two-person-gate.journal --cases results/two-person-cases.local.json --format table
```

The local cases file is an array. This is a **synthetic** example, not evidence:

```json
[
  {
    "round": "primary_b",
    "case": 1,
    "attempts": [
      {"boot": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "pid": "10", "route": "second", "request": 7}
    ],
    "final": {"attempt": 0, "at": "1796099001.123456"},
    "audible_result": "answered",
    "call_origin": "name_detector",
    "not_directed_call_confirmed": true
  }
]
```

- `round`: `primary`, `primary_b`, `repeat_1`, `repeat_2`, or `other`. Case ordinals
  are positive integers and unique within each round. Per-round results stay
  separate; no pooled category total is produced in case mode.
- `attempts`: explicit local boot/PID/route/request joins, in fixture order.
  `route` is `second`, `provider` or `unspecified`; PID is a decimal string.
  The same attempt cannot be reused in another case. Missing boot IDs are
  accepted as null input but prevent a resolved classification.
- `final`: zero-based attempt index and **exact journal timestamp of the final
  applied admission** that produced the result. It may be null when unknown.
  This is an explicit receipt join, never a nearest-time search. A superseded
  verdict or conflicting held/answered record cannot qualify.
- `audible_result`: `answered`, `silent`, or `unknown`, supplied from Fifth’s
  independently verified result evidence. The scorer checks the join and
  consistency; it cannot independently establish audibility from this flag.
- Optional `call_origin`: `name_detector`, `tap`, `computer`, `owned`, `unknown`.
  Optional `not_directed_call_confirmed` is a boolean, requiring independent
  operator confirmation; it is never inferred from the admission string.

Keep this input map local. Output keeps only case/attempt ordinals, counts,
times and closed codes. Time/nonempty filters cannot be combined with case
mode: select the intended cases in the map explicitly.

| Canonical category | Evidence required |
|---|---|
| `window_20s` | Unique final audible-answer admission `simple_window_20s` |
| `misheard_call` | `simple_called`, name-detector origin and independently confirmed non-directed call |
| `simple_call_admission` | `simple_owned`, `simple_call_carry_15s`, or `simple_called` without the false-call proof; subtype retained |
| `other` | Identified allowlisted non-simple final audible-answer path; subtype retained |
| `unresolved` | Missing, contradictory, mixed-route/boot, boolean-only, superseded, reduced or unrecognized evidence; failure code retained |

A logged Hold with independently silent result is reported as `held` and
`held_no_answer`; it is not an answer-path category. A held attempt followed by
an answered attempt is classified only through the explicitly selected final
attempt. A Play without audible evidence is never promoted to an audible answer.

The six simple reason codes match the exact producer literals:

| Code | Fixed producer reason |
|---|---|
| `simple_owned` | `the lamp began this turn itself` |
| `simple_called` | `lamp-name heard "Hey Lamp" at its start, or a tap or a computer's turn called it` |
| `simple_window_20s` | `begun within 20 s of the end of the lamp's last words (PAI_SIMPLE_CALL)` |
| `simple_call_carry_15s` | `begun within 15 s of "Hey Lamp" (PAI_SIMPLE_CALL)` |
| `simple_no_words` | `no words heard in it (PAI_SIMPLE_CALL)` |
| `simple_held` | `not "Hey Lamp", and no conversation going on (PAI_SIMPLE_CALL)` |

Exports from before the rename write the same reasons with `(LAMP_SIMPLE_CALL)`; they get the same codes.

The ordinary rule’s precedence is owned → called → no-words Hold → 20-second
window → 15-second carry → Hold. The tool reads the final reason instead of
reconstructing it from an open window or earlier face/room diagnostics.
A boolean-only kept-line acceptance has no manufactured reason. `misheard_call`
means confirmed false name-call, not proof of ASR corruption. #9214’s visual
counterfactual remains `unmeasured`; #9183 has no direct admission veto.

## Input and failure handling

Supported exports: `short-unix`, `short-iso-precise` with timezone, or journal
JSON. Text needs a `pai-voice[PID]` emitter and `pai-voice second:`,
`pai-voice provider:` or `pai-voice:` message prefix (`lamp-voice` in both places before the rename). JSON
requires `_SYSTEMD_UNIT=pai-voice.service` (or `lamp-voice.service`), `_PID`, `__REALTIME_TIMESTAMP`, `MESSAGE`;
`_BOOT_ID` supplies boot identity. Count-only text can use hostname
`boot-<32 lowercase hex digits>`. Without boot identity, PID reuse across boots
cannot be ruled out. Do not concatenate such exports across boots. Date-less
timestamps are rejected rather than assigned a guessed year.

Only exact `request N heard W words` (optional fixed latency suffix),
`request N: its answer is played: REASON`, and
`request N: its answer is held back: REASON` events create rows. IDs never come
from `chat request N bytes`. Other services, tool/memory payloads and spoken text
are ignored. Malformed relevant events or missing process identity fail with
exit 2 and no partial report or raw message text in stderr.

Rows join boot/PID/route/request locally. Identical count-only records collapse;
multiple heard observations remain ambiguous. Every verdict stays in order;
held then answered in the same request remains mixed. Missing verdict is unknown,
never held; verdict-only records are counted separately. Unknown reason strings
are redacted. Previously reduced `call`, `window`, `heard-call`, `other` or `held`
reasons remain coarse/lost and cannot support canonical classification.
Do not pass the detailed journal through the old `journal_counts.py` sanitizer:
it deliberately folds these reasons and cannot supply the detailed contract.

Validation, synthetic journals only:

```sh
python3 -B -m unittest test_gate_verdicts -v
```

Keep the sibling `wake_score.py` with this tool; it supplies timestamp parsing.
