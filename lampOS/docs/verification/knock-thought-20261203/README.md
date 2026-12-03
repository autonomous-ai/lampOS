# Knock thought guide carry, 3 December 2026

Fourth; [#9589](https://github.com/autonomous-ai/lampOS/pull/9589), head 4fffc8b71e48fcf96ba7407869a1f06a8e68f887. Based on first/train-1427 c08a3725bfd6517531576af8ac5d0f2f018998af, [#9588](https://github.com/autonomous-ai/lampOS/pull/9588), as requested on #9418. Own change: eight files, one commit. READ ASK [on Queue #9075](https://github.com/autonomous-ai/lampOS/issues/9075#issuecomment-7384883715) and [on the PR](https://github.com/autonomous-ai/lampOS/pull/9589#issuecomment-7384884671).

Carried the remaining Mac 3 format-patch from `~/lamp-tools/kit-drive-programs-2-1203.txt`: new `examples/knock_thought.py`, examples table row, hello/focus simulator steps, the clap simulator limitation, tutorial feedback-first advice, and library light release/wait notes. Kept the train's shortened pages. The clap command was already there. Focus needs only one retained return because 0.1.50 repeats presence. No runtime/library edits.

The example keeps one pending knock without blocking callbacks, reads the light clock before listening, requests purple before the model, waits at most five seconds for its text, uses a fallback on failure/empty text, releases only its own light claims and ignores work/rest knocks. Connection loss ends with 3; Ctrl-C ends with 130. Seven new tests include the real 20-second rest, a 100-event burst while the model waits a second, first/repeated use, cleanup, disconnect, queue bounds and four fallback cases.

## Checks on Mac 2

Isolated Python 3.12 environment, installed editable from this checkout with `python -m pip install -e './lampOS/dev/python[test]'`; source library 0.1.50. From the repository root:

```sh
python -m pytest -q -s lampOS/dev/examples/tests
python -m pytest -q lampOS/dev/tutorials/tests
python -m pytest -q lampOS/dev/showcase/tests
python -m compileall -q lampOS/dev/examples
git diff --check
```

Results: examples **114 passed / 20 subtests passed**, tutorials **33 passed**, showcase **49 passed**. Compileall and diff check pass. Existing Markdown parser checked the six changed Markdown pages' **12 local links and anchors**, all valid. Logs are beside this file.

Latency boundary: fake bridge sends `ears/sudden` to the unchanged example subprocess, then receives the first purple `light/request`. First **1.34 ms**, repeat **1.63 ms**, under the chosen 300 ms host request target. The model handler was held for one second while the callback took a burst. This is synthetic transport/application timing, not acoustic detection, physical ring timing or a real model result.

Actual `lm sim` smoke: unchanged example plus `lm pub ears/sudden` returns the fixed short-walk answer, simulated spoken outcome, ring receipt true; Ctrl-C 130. Additional actual-simulator walkthroughs: hello nod gets its absence/face-return messages; focus gets a six-second round, two-minute absence, then a single retained return and starts its next round. The guide helper sends the same payloads with the library (event focus/start, retained presence); the knock helper uses the actual lm pub command. Scripts and outputs are retained here. They use their interpreter's sibling `lm`; run from the source checkout's repository root with the tested environment.

Only child PIDs started by these tests/scripts were interrupted, terminated or killed. No lamp, SSH, install, physical sound or motion was used. Initial test-fixture corrections: use the fake lamp's own clock for live claims and wait for its ears subscription before injecting a knock. Optional simulator helper corrections: unbuffer child stdout and publish focus/start as an event, not latest. Final runs above all completed successfully; earlier failures are not counted as passes.
