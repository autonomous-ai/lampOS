"""Run from each pinned timing branch on the same host, one at a time."""
from pathlib import Path
import json
import os
import re
import runpy
import statistics
import subprocess
import tempfile

proof = runpy.run_path(str(Path(__file__).with_name("rebuild-proof.py")))
bins = proof["artifacts"]("build", "lamp-actions", "lamp-schedule", "lamp-memory")
tests = proof["artifacts"]("test", "lamp-voice", "lamp-skills")
edges = set()
timings = {"1": [], "3": [], "stop": [], "10": []}
names = ["answer", "follow", "stop", "reminder"]
failed = {}
runs = 15
print("HEAD", subprocess.check_output(["git","rev-parse","HEAD"], text=True).strip())

def capture(test, case, root, env):
    result = subprocess.run(
        [test, case, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
        cwd=root, env=env, capture_output=True, text=True, timeout=60)
    if result.returncode or "1 passed;" not in result.stdout:
        if case not in failed:
            print("ERROR",case,result.stdout[-750:],result.stderr[-1200:],flush=True)
        failed[case] = failed.get(case, 0) + 1
        raise RuntimeError(case)
    if case.endswith(("::rebuild_conversation", "::stop_latency")):
        edges.update(re.findall(r"FRAMES (\d+) (\d+)",result.stdout))
        for key, ns in re.findall(r'LAT (1|3|stop|10) (\d+)',result.stdout):
            row[key] = int(ns)
    return result.stdout

proof["run"].__globals__["check"] = capture
passed = 0
for i in range(runs):
    row = {}
    with tempfile.TemporaryDirectory(prefix="lp-",dir="/tmp") as tmp:
        root = Path(tmp).resolve()
        try:
            proof["run"](root,bins,tests)
            passed += 1
        except (RuntimeError,subprocess.TimeoutExpired) as err:
            print("control",i,str(err),flush=True)
        try:
            capture(tests["lamp_voice"],proof["MODULE"]+"::stop_latency",root,
                    dict(PATH=os.environ["PATH"],HOME=str(root),TMPDIR=str(root),PROOF_ROOT=str(root)))
        except (RuntimeError,subprocess.TimeoutExpired) as err:
            print("stop",i,str(err),flush=True)
        for key in timings:
            if key in row:
                timings[key].append(row[key])
        print("SAMPLE_NS",i,json.dumps(row),flush=True)
print("EDGES_MS end onset",sorted(edges))
print("CONTROL",passed,"of",runs,"runs passed 15/15",failed)
for name, values in zip(names,timings.values()):
    if values:
        print("MS",name,len(values),statistics.median(values)/1e6,max(values)/1e6)
    else:
        print("MS",name,0,"missing")
if passed != runs or any(len(v)!=runs for v in timings.values()):
    raise SystemExit(1)
