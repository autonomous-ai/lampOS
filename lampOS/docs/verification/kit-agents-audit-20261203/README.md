# Kit agent brief and concepts audit

Source head: `fb1e4d914d086b747f5c325be07fa86220ca893d`, from lamp-voice `c6b575df3a911a648be7646d6c4d48e85762a59a`.
Compared the newcomer fixes in #9590 at `bd1ae3dba8aaa6c9244faf711b27df514113c19a`.
Only `lampOS/dev/AGENTS.md` and `lampOS/dev/concepts.md` change.

The pages now use 0.1.50, put the Mac Python requirement before installation, activate the venv in both terminals, name the defined heartbeat program, state the deployed import limit and speech opt-ins, and show the sim's bundled Mirror. Also corrected bridge-send versus body-completion and deploy-start diagrams against source. No new runtime behavior.

## Checks on Mac 2

Installed the GitHub release wheel in a fresh Python 3.12.10 venv. Import metadata reports lampos-kit 0.1.50 from site-packages, with websockets 16.1.1; no editable install or PYTHONPATH override.

- `python -m pytest -q lampOS/dev/python/tests/test_guide.py lampOS/dev/python/tests/test_think.py lampOS/dev/python/tests/test_lm_0148.py lampOS/dev/python/tests/test_lm_0150.py`: 40 passed in 12.90 s. See [output](tests.txt).
- Extracted unchanged pytest example from AGENTS.md: 1 passed. See [output](agent-test.txt).
- [Probe](probe.py) extracts the page's first program and the CLI's heartbeat program, then runs doctor, the first program, deploy/apps/logs, Mirror HTTP page/model requests, stop and remove against its own sim. [All passed](probe.txt). Browser rendering was not inspected; the bundled page and glTF model were fetched.
- `/bin/sh -n` on shell fences; activated venv resolves Python 3.12.10 and lm 0.1.50.
- [Markdown parser link check](links.mjs): [20 local links/anchors passed](links.txt).
- `git diff --check` passed; neither page contains undefined hello.py or 0.1.46.

Python 3.12 was already installed: did not execute Homebrew installation. No physical lamp, camera, microphone, hardware latency or deployment claim. Only owned child PIDs stopped. Sim exit -15 is its requested SIGTERM after heartbeat was stopped and removed.

The saved probe output has trailing spaces removed; its words and results are unchanged.

## Agent background recipe follow-up

At `7f41b4a70dfccc8079d7b1bfc1fe25ac65fd0ec9`, restored the lead's requested background recipe in AGENTS.md. Concepts keeps its human two-terminal instructions; AGENTS links to the README for people. The [exact extracted recipe](background-recipe.sh) passed on the same released 0.1.50 wheel, including doctor and kill of its own saved child PID. [Output](background-result.txt) records expected wait status 143 after SIGTERM. Shell syntax, all 21 local links/anchors and diff whitespace pass. The previous 41 tests and program/Mirror probes carry unchanged; they were not rerun for this shell-only documentation correction.
