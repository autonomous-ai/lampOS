#!/bin/sh
# Run from the staged kit directory in an isolated guest. No external host or device writes.
set -eu
export NO_PROXY='*' no_proxy='*' PYTHONDONTWRITEBYTECODE=1
unset ROBOT NODE_OPTIONS NODE_PATH PYTHONOPTIMIZE
port=${1:-8765}
status=0
for v in ${VERSIONS:-3 4 6}; do
  PYTHONPATH="$PWD/py$v" python3 -S - "$v" "$port" <<'PY' || status=1
import sys, pai
from importlib.metadata import version
def check(valid, label):
    if not valid:
        raise RuntimeError("case 10 failed: " + label)

v, port = sys.argv[1:]
check(version("physical-ai-sdk") == "0.1.113rc"+v, "package version")
ns, other, package = ("lamp","robot","lamp_msgs") if v=="3" else ("robot","lamp","pai_msgs")
with pai.connect("127.0.0.1", int(port)) as r:
    topics, services = r.topics(), r.services()
    names = [t["topic"] for t in topics]
    check(len(set(names)) == len(names) and len(set(services)) == len(services), "duplicate topics or services")
    check([t["type"] for t in topics if t["topic"] == ns+"/health"] == [package+"/Health"], "Health spelling or schema")
    check(other+"/health" not in names and ns+"/socket" in services and other+"/socket" not in services, "socket spelling or alternate Health name")
    h = r.latest(ns+"/health", timeout=12)
    check(isinstance(h,dict) and "level" in h, "missing Health report")
    check(isinstance(r.call("apps/list",{}),list), "apps/list response")
    print("PASS Python rc"+v,ns+"/health",package+"/Health",ns+"/socket","apps/list",len(names),len(services))
PY
  "${NODE:-node}" --input-type=module - "$v" "$port" <<'JS' || status=1
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
const [v,port]=process.argv.slice(2);
const root="./js"+v+"/node_modules/@autonomous-ai/physical-ai/";
assert.equal(JSON.parse(readFileSync(root+"package.json")).version,"0.1.113-rc."+v);
const {connect}=await import(root+"src/index.js");
const r=await connect("127.0.0.1",{port:Number(port)});
try {
  const [ns,other]=v==="3"?["lamp","robot"]:["robot","lamp"];
  const names=r.topics().map(t=>t.topic), services=r.services();
  assert.equal(new Set(names).size,names.length);
  assert.equal(new Set(services).size,services.length);
  assert(names.includes(ns+"/health") && !names.includes(other+"/health"));
  assert(services.includes(ns+"/socket") && !services.includes(other+"/socket"));
  assert("level" in await r.latest(ns+"/health",{timeout:12}));
  assert(Array.isArray(await r.call("apps/list",{})));
  console.log("PASS JS rc"+v,ns+"/health",ns+"/socket","apps/list",names.length,services.length);
} finally {r.close();}
JS
done
exit "$status"
