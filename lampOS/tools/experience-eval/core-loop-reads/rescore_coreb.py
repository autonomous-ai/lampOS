# Run from the kit folder of core-loop/kit-heldby-p3: python3 -B -I rescore_coreb.py ORIGINAL_BLOCKS. Copies the blocks
# to a scratch folder, rescores each block there from its journal with this kit, runs ab_report on the copy, and prints
# numbers only. The original folder is never written.
import collections, json, os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import reporting
src = sys.argv[1]
dst = tempfile.mkdtemp(prefix="coreb-rescore-")
shutil.copytree(src, dst, dirs_exist_ok=True)
for name in ("ab-report.json",):
    p = os.path.join(dst, name)
    if os.path.exists(p):
        os.remove(p)   # the copy's, so this read writes its own
inc = collections.Counter()
for base in reporting.saved_bases(dst):
    r = reporting.rescore(base)
    if r.get("status") not in ("scored", "checkpoint_rescored"):
        print("not rescored", os.path.basename(str(base)), r.get("status"), r.get("reason")); continue
    original = json.load(open(str(base) + ".json"))
    original["lines"] = r["lines"]
    json.dump(original, open(str(base) + ".json", "w"))
    arm = "B" if "-B" in base.name else "A"
    for l in r["lines"]:
        if l.get("in_the_calls_request"):
            inc[(arm, l["scene"], l.get("role"), l["outcome"])] += 1
        if l.get("outcome") == "unknown":
            inc[(arm, l["scene"], l.get("role"), "still unknown")] += 1
out = subprocess.run([sys.executable, "-B", "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "ab_report.py"), dst],
                     capture_output=True, text=True)
for line in out.stdout.splitlines():
    if line.startswith(("goal #10173", "paired per line")):
        print(line)
for k in sorted(inc, key=str):
    print("lines", *k, inc[k])
print("copy", dst)
