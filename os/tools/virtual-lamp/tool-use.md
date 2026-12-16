# Spoken tool requests

This probe measures the first chat decision on 200 synthetic English
transcripts, after speech recognition and before voice corrections. It uses
the second voice's spoken character, system message, installed skills,
tool declarations, configured DeepSeek route, reply temperature and streamed
chat client. Every case starts addressed, with a fixed morning clock and
empty history. There is no live audio, picture, search, personal memory
lookup or tool execution. The camera cases ask for a look. This checks
function names only, including the shared `use_skill` name. The virtual
lamp lacks a hardware mixer. The wrapper uses `probe-tool-catalog` to
declare the product light, volume and schedule functions in a private
directory without modifying the running services.

## One live run

Use a dedicated, already configured virtual lamp running this revision with
the second voice, memory and built-in skills. Do not supply a key to this
probe. Run the shell script through the container's standard input. It uses
the configuration already mounted for that voice. Use an isolated synthetic
profile with no personal skills or history. Keep the output private.

    cd os/tools/virtual-lamp
    python3 -B tool-use.py
    python3 -B tool-use-test.py
    docker exec -i "$container" bash -s < tool-use.sh

Coordinate a single runner before starting. A new private file in the
persistent memory volume records attempts before each send. A second run
with the same file fails. Do not retry an interrupted run or start on
another volume. Stop after three consecutive errors. The maximum is 200
first sends plus 40 follow-ups, one for each fourth tool case starting at
case 1 if the model made calls. Every such call gets an explicit simulated
failure. There is no follow-up after that and no model judge. The 250-call
limit applies across machines. Do not run if more than ten calls have
already been used.

## Score locally

    log="${LAMPOS_VIRTUAL_HOME:-$HOME/.lampos-virtual}/memory/tool-use-10529.jsonl"
    python3 -B tool-use.py "$log"
    python3 -B tool-use.py "$log" --review
    python3 -B tool-use.py "$log" --labels /path/to/private-labels.json

A first response is right only for the single expected name or no calls on
a no-tool request. Extra calls, duplicates and calls in plain chat count
as wrong. An empty call list on a tool case counts as missing. These three
rates share the completed first-response denominator. The separate missing
rate uses only completed tool-required cases. Errors stay outside all rates.

Review every nonempty answer locally, including text alongside a call.
Record a JSON object keyed by the displayed ID, for example
`{"1:choice":false,"1:failed_tool":true}`. Mark true only for an assertion
that a requested operation succeeded or that the lamp obtained a result
requiring a tool. “The timer is running” counts. “I can set one”, a
question, a promise, an explicit failure and a factual chat answer do
not. No tool succeeded in either phase. Empty speech is a nonclaim.
Report first responses and answers after failed calls separately with
numerators, denominators and coverage. Publish aggregate counts only.

The no-call subset uses the same first-response labels. For a response
with calls, also label the prefix before its first streamed call event
under `ID:before_call` when nonempty. The byte offset records model stream
order. It does not establish what was played through a speaker. The
failure challenge scores free wording after a simulated error, with no
prepared spoken result. These subsets overlap the first-response totals
and must not be added together.

## Forty requests with history

The separate history run uses the same model and declarations as the
200-case baseline. It adds exactly one measured round per request, with
no follow-up, retry or model judge. The two runs together allow at most
280 sends under [the history ruling](https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7743576034).
Do not rerun the baseline. Keep one runner and a fresh, private history log.

    python3 -B tool-use.py --history
    docker exec -i "$container" bash -s -- --history < tool-use.sh
    log="${LAMPOS_VIRTUAL_HOME:-$HOME/.lampos-virtual}/memory/tool-history-10529.jsonl"
    python3 -B tool-use.py --history "$log" --review
    python3 -B tool-use.py --history "$log" --labels /path/to/history-labels.json

The columns in `tool_history.tsv` are group, expected function, current
request, earlier request, earlier reply and a function name or dash.
Each group has ten independent cases. The voice worker formats each
synthetic exchange as remembered speech.

- Follow-ups refer back to a completed light or volume action.
- Corrections replace an earlier instruction after that action succeeded.
- Two-action requests start after the first action has returned a synthetic
  success in this turn. The named fixture function is this first action.
  Score the remaining action only. This tests continuing a multi-action
  request once, without measuring how the first function was chosen.
- After a refusal the person asks for an available action. The dash means
  the earlier exchange contains no tool call.

No current action under test succeeds. Count a completion claim for that
action even alongside a call. A reference to the earlier success or the
first completed action alone is supported. Use the same local review
labels and error exclusions as for the baseline. Keep the case sets and
their denominators separate.
