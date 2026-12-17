#!/usr/bin/env python3
"""Fifth's read-only lamp comparison. Run on the operator's computer, never on the lamp."""

import argparse
import json
import os
import secrets
import subprocess
import sys
from pathlib import Path

import lamp_runtime

HERE = Path(__file__).resolve().parent

# Stream code over stdin. -I -B keeps both imports and bytecode off the lamp's disk.
PROBE = """
import json, sys, types
from pathlib import Path
def module(name, source):
    m = types.ModuleType(name)
    sys.modules[name] = m
    exec(compile(source, name + '.py', 'exec'), m.__dict__)
    return m
key = bytes.fromhex(key_hex)
out = {}
try:
    out['people'] = module('lamp_people', people).capture(Path('/'), phase, key)
except Exception:
    out['people'] = None
try:
    out['runtime'] = module('lamp_runtime', runtime).capture(Path('/'), phase, key, previous, unit_map)
except Exception as exc:
    out['runtime'] = None
    if bench:
        print('runtime unavailable', type(exc).__name__, exc.__traceback__.tb_next.tb_lineno if exc.__traceback__.tb_next else 0)
if bench:
    r = out["runtime"]
    if r:
        print("enabled", len(r["enabled"]), "active", len(r["active"]), "failed", r["failed"],
              "installed", len(r["installed"]), "answered tasks", len(r["tasks"]),
              "wake", r["answered"], "update", r["update"])
    print("runtime captured", bool(r), "people captured", bool(out["people"] and "error" not in out["people"]))
    errors = sys.modules["lamp_runtime"].failures(r, phase) if r else ["runtime unavailable"]
    snap = out["people"]
    errors.extend(sys.modules["lamp_people"].compare(snap, snap) if snap else ["people unavailable"])
    if errors:
        for label in errors:
            print("FAIL", label)
        print("FAIL bench baseline")
        sys.exit(1)
    print("PASS bench baseline")
else:
    print(json.dumps(out))
"""


def payload(phase, key, before, bench=False):
    values = {
        "phase": phase,
        "bench": bench,
        "key_hex": key.hex(),
        "previous": {"next": before.get("next", 1)} if before else None,
        "unit_map": json.loads((HERE / "rename-installed.json").read_bytes())["unit"],
        "runtime": (HERE / "lamp_runtime.py").read_text(),
        "people": (HERE / "lamp_people.py").read_text(),
    }
    return "".join(f"{k} = {v!r}\n" for k, v in values.items()) + PROBE


def sample(args, key, before):
    source = payload(args.phase, key, before)
    command = [
        "ssh",
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oConnectTimeout=10",
        "--",
        args.host,
    ]
    if not args.root:
        command += ["sudo", "-n"]
    result = subprocess.run(
        command + ["python3", "-I", "-B", "-"],
        input=source,
        capture_output=True,
        text=True,
        timeout=120,
        check=True,
    )
    return json.loads(result.stdout)


def check(args):
    import lamp_people

    after = args.phase == "after"
    if after:
        if args.file.stat().st_mode & 0o077:
            raise ValueError("private file required")
        before = json.loads(args.file.read_bytes())
        key = bytes.fromhex(before["key"])
    else:
        before, key = {}, secrets.token_bytes(32)
    current = sample(args, key, before.get("runtime"))
    errors = []
    for part in ("runtime", "people"):
        if not current[part]:
            errors.append(part + " capture incomplete")
    if current["runtime"]:
        r = current["runtime"]
        print(
            f"{args.phase} enabled={len(r['enabled'])} active={len(r['active'])} "
            f"failed={r['failed']} wake_answer={r['answered']} update={r['update']}"
        )
        for engine in lamp_runtime.AGENTS:
            print(
                engine,
                ("answered" if engine in r["tasks"] else "unproven")
                if engine in r["installed"]
                else "not installed",
            )
        errors.extend(lamp_runtime.failures(r, args.phase))
        if after:
            manifest = json.loads((HERE / "rename-installed.json").read_bytes())
            errors.extend(lamp_runtime.compare(before["runtime"], r, manifest))
    if current["people"]:
        errors.extend(
            lamp_people.compare(
                before.get("people", current["people"]), current["people"]
            )
        )
    if errors:
        for error in errors:
            print("FAIL", error)
        return 1
    if not after:
        with os.fdopen(
            os.open(args.file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w"
        ) as f:
            json.dump(dict(current, key=key.hex()), f)
    print("PASS", "comparison" if after else "baseline")
    return 0


def main():
    if sys.argv[1:] == ["--bench-source"]:
        print(payload("before", secrets.token_bytes(32), None, bench=True))
        return 0
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=["before", "after"])
    parser.add_argument("host", help="known SSH host or alias")
    parser.add_argument("file", type=Path, help="private baseline on this computer")
    parser.add_argument(
        "--root", action="store_true", help="already root on the guest, omit sudo"
    )
    try:
        return check(parser.parse_args())
    except Exception as exc:  # noqa: BLE001 - redact failures at the CLI boundary
        # Never echo remote command output, user data, paths or the private key.
        print("FAIL incomplete check", type(exc).__name__)
        return 1


if __name__ == "__main__":
    sys.exit(main())
