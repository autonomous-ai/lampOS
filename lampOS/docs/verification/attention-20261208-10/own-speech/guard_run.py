"""Run a lamp-vision-evals script read-only: any write under lamp-vision-evals raises.

    LAMP_VISION_EVALS=... python -I -B guard_run.py SCRIPT [ARGS...]
"""
import builtins
import os
import runpy
import sys

FORBID = os.path.realpath(os.environ["LAMP_VISION_EVALS"])
_open = builtins.open


def _check(path, mode="r"):
    p = os.path.realpath(os.fspath(path)) if isinstance(path, (str, bytes, os.PathLike)) else ""
    if isinstance(p, bytes):
        p = p.decode()
    if p.startswith(FORBID) and any(c in mode for c in "wax+"):
        raise PermissionError(f"guard: refused write to {p}")


def guarded_open(file, mode="r", *a, **k):
    _check(file, mode)
    return _open(file, mode, *a, **k)


builtins.open = guarded_open
import io  # noqa: E402
io.open = guarded_open
_mk = os.makedirs


def guarded_makedirs(name, *a, **k):
    _check(name, "w")
    return _mk(name, *a, **k)


os.makedirs = guarded_makedirs
try:
    import numpy as np
    _save = np.save

    def guarded_save(file, *a, **k):
        _check(file, "w")
        return _save(file, *a, **k)
    np.save = guarded_save
except ImportError:
    pass

script = sys.argv[1]
sys.argv = sys.argv[1:]
runpy.run_path(script, run_name="__main__")
