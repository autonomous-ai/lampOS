# Pure evidence gate: no subprocess, signal, process discovery, or suite imports.
import hashlib
import json
import math
from pathlib import Path, PurePosixPath
import re
import sys

EXPECTED = {
    "addon-say": [
        "addon-say-test: all passed"
    ],
    "cut-in-keeps": [
        "cut-in-keeps-test: all passed"
    ],
    "desk-kit": [
        "ok   stops: stops at the preflight (exit 6)",
        "ok   stops: the guard was armed with the drop-in",
        "ok   stops: the guard waits one arm and 10 minutes: (2 x 8 + 3) x 60 + 600 s",
        "ok   stops: the guard removes the drop-in only while it is this run's: its token, under the kit's lock",
        "ok   stops: the guard's restart follows only that removal",
        "ok   stops: the guard's command carries no $ for systemd to expand",
        "ok   stops: the put-back stopped the guard",
        "ok   stops: the drop-in is off",
        "ok   die: the kit was killed mid-arm (exit 137)",
        "ok   die: no put-back ran",
        "ok   die: the drop-in is still on",
        "ok   die: but the lamp's guard is armed to take it off",
        "ok   other: refuses (exit 3)",
        "ok   other: no guard was armed, nothing written",
        "ok   one-trial: one scene an arm: (1 x 8 + 3) x 60 + 600 s",
        "desk-kit-test: 0 failed"
    ],
    "full-look-row": [
        "ok   healthy: exits 0",
        "ok   healthy: ten asks",
        "ok   healthy: the pair's medians",
        "ok   healthy: both arms put on",
        "ok   healthy: each ask's two sounds",
        "ok   healthy: the drop-in is off after",
        "ok   healthy: quiet before each eyes change and each ask",
        "ok   healthy: the lamp's guard was armed with each drop-in",
        "ok   healthy: the put-back stopped the guard",
        "ok   loud: no guard was armed",
        "ok   loud: stops (exit 5)",
        "ok   loud: nothing played",
        "ok   loud: the eyes never changed",
        "ok   loud: the eyes never restarted",
        "ok   face: stops at a face (exit 8)",
        "ok   face: two asks played, none with the face",
        "ok   face: the drop-in is off",
        "ok   restore-once: the second restore takes, and the run goes on (exit 0)",
        "ok   restore-once: ten asks",
        "ok   restore-once: the drop-in is off",
        "ok   restore-never: stops (exit 6)",
        "ok   restore-never: nothing played",
        "ok   restore-never: says what to do by hand",
        "ok   die: the script was killed mid-arm (exit 137)",
        "ok   die: no put-back ran",
        "ok   die: the drop-in is still on",
        "ok   die: but the lamp's guard is armed to take it off",
        "ok   scene-fails: stops (exit 7)",
        "ok   scene-fails: no results printed",
        "ok   other-dropin: refuses (exit 3)",
        "ok   other-dropin: touches nothing",
        "full-look-row-test: 0 failed"
    ],
    "stand-in": [
        "ok   1. setup as @USER@ succeeds",
        "ok   1. --dir is the run's own store, not the real one",
        "ok   1. the run's store is empty, 0700 and lamp-tasks' user's",
        "ok   1. the stand-in's HOME is lamp-tasks' user's",
        "ok   1. --harness is the stand-in, --harness-as-person kept",
        "ok   1. the voice's switch on",
        "ok   1. the wrapper runs the fixture with its own HOME",
        "ok   1. both restarted",
        "ok   1. the guard is armed for an hour, before the first daemon-reload",
        "ok   1. the guard puts back as out does: both drop-ins, a reload, both restarted, the folder",
        "ok   1. its command carries no $ for systemd to expand",
        "ok   1. without PLAYED_CLOUD_ENV lamp-cloud is never touched",
        "ok   1. out stops the guard",
        "ok   1. out takes both drop-ins and the folder out",
        "ok   1. the real store's file is byte-for-byte as before",
        "ok   2. an unknown user fails",
        "ok   2. it says the chown failed",
        "ok   2. no drop-in written, nothing restarted",
        "ok   2. no guard armed",
        "ok   3. no --harness fails",
        "ok   3. it says so",
        "ok   3. no drop-in written, nothing restarted",
        "ok   4. a lamp-tasks without --sign-in-by-code fails",
        "ok   4. it says it's older than #2702",
        "ok   4. no drop-in written, nothing restarted",
        "ok   5. with TASKS= a newer one, setup succeeds",
        "ok   5. the drop-in runs it, with its own arguments",
        "ok   6. calendar.sh's setup succeeds",
        "ok   6. the fixture's plan is the one given",
        "ok   6. the run's target is the voice's own alias, on the fixture's machine",
        "ok   6. the run's targets are 0600 and lamp-tasks' user's",
        "ok   6. --targets is the run's",
        "ok   6. the voice's drop-in has LAMP_TASKS_ACCOUNTS=on",
        "ok   7. no --dir fails",
        "ok   7. it says so",
        "ok   7. no drop-in written, nothing restarted",
        "ok   8. PLAYED_GUARD_S sets the guard's wait",
        "ok   9. a PLAYED_GUARD_S that isn't whole seconds fails before any write",
        "ok   10. a restart that fails puts back and stops the guard it armed",
        "ok   11. PLAYED_REMOTE='@TMP@/played stand-in' is refused before anything is armed or written",
        "ok   11. PLAYED_REMOTE='remote' is refused before anything is armed or written",
        "ok   11. PLAYED_REMOTE='/' is refused before anything is armed or written",
        "ok   11. PLAYED_REMOTE='@TMP@/../remote' is refused before anything is armed or written",
        "ok   11. PLAYED_REMOTE='@TMP@/it's' is refused before anything is armed or written",
        "ok   11. a PLAYED_UNITS with a space is refused too",
        "ok   11. a PLAYED_RESTORE with a space is refused too",
        "ok   12. setup on a lamp with no Harness CLI succeeds",
        "ok   12. the drop-in resets ConditionPathExists in [Unit], before its ExecStart swap",
        "ok   12. it keeps the unit's other conditions and needs the stand-in's wrapper, not the real Harness",
        "ok   12. lamp-tasks is restarted, which starts a part that was skipped",
        "ok   12. out removes the drop-in, reloads and restarts, so a lamp with no Harness skips lamp-tasks again",
        "ok   13. a second in, with the first's drop-in in place, succeeds",
        "ok   13. its drop-in still clears the real Harness's condition and keeps the unit's other one",
        "ok   13. it runs the unit's own ExecStart, as the first in did, not the stand-in's",
        "ok   14. a unit with its own copied header line, as lamp-4ace's, succeeds",
        "ok   14. the drop-in has the unit's ExecStart, the stand-in in place of the real Harness",
        "ok   14. it clears the real Harness's condition and keeps the unit's other one",
        "ok   15. with PLAYED_CLOUD_ENV, setup succeeds",
        "ok   15. lamp-cloud's drop-in has the switch",
        "ok   15. the voice's drop-in has both make-skill switches",
        "ok   15. lamp-cloud is restarted with the others",
        "ok   15. the guard puts lamp-cloud's drop-in back and restarts it too",
        "ok   15. out takes lamp-cloud's drop-in out and restarts it, with no PLAYED_CLOUD_ENV of its own",
        "ok   16. a PLAYED_CLOUD_ENV that isn't NAME=VALUE fails",
        "ok   16. it says so",
        "ok   16. no drop-in written, nothing restarted, no guard armed"
    ],
    "stop-lines": [
        "stop-lines-test: all passed"
    ]
}
NAMES = tuple(EXPECTED)
COUNTS = {"addon-say": (0, 9), "cut-in-keeps": (0, 7),
          "desk-kit": (15, 4), "full-look-row": (31, 8),
          "stand-in": (66, 16), "stop-lines": (0, 7)}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def expected_lines(name, user="fixture", fixture_root="/tmp/played-fixture"):
    require(name in EXPECTED, "unknown suite")
    require(re.fullmatch(r"[A-Za-z0-9_.-]+", user) is not None, "invalid fixture user")
    p = PurePosixPath(fixture_root)
    require(p.is_absolute() and str(p) != "/" and ".." not in p.parts
            and re.fullmatch(r"/[A-Za-z0-9_./-]+", fixture_root) is not None,
            "invalid fixture root")
    return [s.replace("@USER@", user).replace("@TMP@", fixture_root)
            for s in EXPECTED[name]]


def check_log(name, text, user="fixture", fixture_root="/tmp/played-fixture"):
    # Exact ordered outer transcript: duplication, omission, a replaced label,
    # unexpected diagnostics, skips and outer FAIL lines all reject.
    require(text.endswith("\n"), name + ": incomplete final line")
    require("\r" not in text and "\0" not in text, name + ": control bytes")
    actual = text.splitlines()
    require(actual == expected_lines(name, user, fixture_root),
            name + ": outer transcript differs from the frozen contract")
    return COUNTS[name]


def regular(path):
    require(path.is_file() and not path.is_symlink(), "missing/nonregular " + str(path))
    return path


def strict_json(text):
    def pairs(rows):
        result = {}
        for key, value in rows:
            require(key not in result, "duplicate JSON key: " + key)
            result[key] = value
        return result
    return json.loads(text, object_pairs_hook=pairs)


def verify(directory, revision, run_id, attempt):
    root = Path(directory)
    require(re.fullmatch(r"[0-9a-f]{40}", revision) is not None, "invalid expected revision")
    receipt = strict_json(regular(root / "execution.json").read_text())
    require(set(receipt) == {'schema', 'revision', 'run_id', 'run_attempt',
            'execution_policy', 'platform', 'source_unchanged', 'suites',
            'source_before', 'source_after', 'runner_inputs', 'parent_revision'}, "receipt fields")
    require(type(receipt["schema"]) is int and receipt["schema"] == 1, "receipt schema")
    here = Path(__file__).resolve().parent
    source = strict_json((here / 'played_ci_sources.json').read_text())
    expected_hashes = {row['path']: row['sha256'] for row in source['files']}
    require(len(expected_hashes) == 18, "source closure")
    require(receipt['source_before'] == receipt['source_after'] == expected_hashes, "source hashes")
    require(receipt['parent_revision'] == '17c00fededd953b6a6c30b031db6cbc1baf5a92e', "parent revision")
    inputs = ('played_shell_ci.py', 'played_ci_gate.py', 'played_ci_policy.py',
              'played_ci_sources.json', 'mocked_controls_ci.py', 'played_ci_native_probe.py')
    require(receipt['runner_inputs'] == {n: hashlib.sha256(regular(here / n).read_bytes()).hexdigest()
                                       for n in inputs}, "runner input hashes")
    require(receipt['runner_inputs']['mocked_controls_ci.py'] ==
            '47e17e09f6df2a0b5707df6808d28cab0735119079eb959ea7f30ec60199baf0', "reviewed parent hash")
    require(receipt["revision"] == revision and receipt["run_id"] == run_id
            and receipt["run_attempt"] == attempt, "stale/mixed execution receipt")
    require(receipt["execution_policy"] == "played-linux-v1", "execution policy")
    require(receipt["platform"] == "linux", "Linux evidence required")
    require(receipt["source_unchanged"] is True, "source changed")
    require(regular(root / "deny.log").read_bytes() == b"", "deny canary fired")
    records = receipt["suites"]
    require(isinstance(records, list) and len(records) == len(NAMES), "six records required")
    require([r["name"] for r in records] == list(NAMES), "missing/reordered/duplicate suite")
    result = []
    for name, record in zip(NAMES, records):
        require(set(record) == {'name', 'exit_code', 'executed', 'timed_out', 'cleanup_ok',
                'elapsed_s', 'nice', 'pools', 'log_sha256', 'fixture_user', 'fixture_root'}, "suite fields")
        require(regular(root / (name + '.deny.log')).read_bytes() == b'', name + ': deny canary fired')
        process_rows = [strict_json(line) for line in regular(root / (name + '.process.log')).read_text().splitlines()]
        query = ['-f', 'user-data-dir=/tmp/played-desk-kit/desk-kit-face-chrome']
        expected_calls = [{'tool': tool, 'args': query, 'exit': 1}
                          for tool in ['pgrep', 'pkill', 'pgrep', 'pgrep', 'pkill']] if name == 'desk-kit' else []
        require(process_rows == expected_calls and all(type(row['exit']) is int for row in process_rows),
                name + ': process policy receipt')
        expected_root = r'/tmp/played-stand-in/tmp\.[A-Za-z0-9]+' if name == 'stand-in' else re.escape('/tmp/played-' + name)
        require(isinstance(record['fixture_root'], str) and re.fullmatch(expected_root, record['fixture_root']) is not None,
                name + ': fixture root outside isolated namespace')
        require(type(record["exit_code"]) is int and record["exit_code"] == 0, name + ": suite exit")
        require(record["executed"] is True and record["timed_out"] is False
                and record["cleanup_ok"] is True, name + ": execution/cleanup incomplete")
        require(type(record["elapsed_s"]) in (int, float)
                and math.isfinite(record["elapsed_s"]) and 0 < record["elapsed_s"] <= 180,
                name + ": invalid duration")
        require(type(record["nice"]) is int and record["nice"] == 19
                and type(record["pools"]) is int and record["pools"] == 2,
                name + ": resource policy")
        data = regular(root / (name + ".log")).read_bytes()
        require(record["log_sha256"] == hashlib.sha256(data).hexdigest(), name + ": log hash")
        # The stand-in suite expands its current username and mktemp root in labels.
        count, scenarios = check_log(name, data.decode("utf-8"), record["fixture_user"], record["fixture_root"])
        result.append({"suite": name, "assertion_rows": count,
                       "source_scenario_groups": scenarios, "exit_code": 0})
    return result


def selftest():
    tests = 0
    for name in NAMES:
        text = "\n".join(expected_lines(name)) + "\n"
        check_log(name, text)
        tests += 1
        mutations = ["", text.rstrip("\n"), text + text, text + "FAIL injected\n",
                     text + "SKIP injected\n", text.replace("passed", "failed") if "passed" in text
                     else text.replace("ok   ", "FAIL ", 1),
                     text.replace("\n", "\r\n"), text + "unexpected diagnostic\n"]
        for bad in mutations:
            try:
                check_log(name, bad)
            except ValueError:
                tests += 1
            else:
                raise ValueError("accepted corrupt transcript for " + name)
        if name in ("desk-kit", "full-look-row", "stand-in"):
            lines = text.splitlines()
            for changed in (lines[1:], [lines[1], lines[0]] + lines[2:],
                            [lines[0]] + lines[:-1]):
                try:
                    check_log(name, "\n".join(changed) + "\n")
                except ValueError:
                    tests += 1
                else:
                    raise ValueError("accepted omitted/reordered/duplicated assertion")
    print("pure log-parser controls:", tests, "passed; no suites launched")


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["--selftest"]:
            selftest()
        else:
            require(len(sys.argv) == 5, "usage: gate.py DIR REVISION RUN_ID RUN_ATTEMPT")
            print(json.dumps(verify(*sys.argv[1:]), indent=2))
    except (ValueError, KeyError, TypeError, OSError) as exc:
        sys.exit("played evidence gate: " + str(exc))
