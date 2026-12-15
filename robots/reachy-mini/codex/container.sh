#!/bin/sh
# ARM64 fixture for the lamp-agent-gateway integration test. No host mounts.
set -eu
here=$(CDPATH='' cd -- "$(dirname "$0")" && pwd)
update=$here/../../../lampOS/crates/update
runtime=podman
if ! command -v podman >/dev/null; then runtime=docker; fi
limit=$(sed -n 's/^MemoryMax=//p' "$here/limits.conf")
test "$limit" = 768M
grep -qx 'MemorySwapMax=0' "$here/limits.conf"
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
cp "$here/turn.sh" "$here/model.mjs" "$tmp/"
cd "$tmp"
python3 - "$update" <<'PY'
from pathlib import Path
import base64, hashlib, json, re, subprocess, sys

root = Path(sys.argv[1])
pins = json.loads((root/'codex/package-lock.json').read_text())['packages']
for dest, suffix in [('codex', ''), ('arm', '-linux-arm64')]:
    package = pins['node_modules/@openai/codex'+suffix]
    path = Path(dest+'.tgz')
    subprocess.run(['curl','-fsSL','--max-time','100','--retry','1',package['resolved'],'-o',path], check=True)
    digest = base64.b64encode(hashlib.sha512(path.read_bytes()).digest()).decode()
    if 'sha512-'+digest != package['integrity']:
        sys.exit('incorrect package digest')
source = (root/'src/openclaw_install.rs').read_text()
def pin(key):
    return re.search(r'pub const '+key+r': &str =\s*"([^"]+)"', source)[1]
subprocess.run(['curl','-fsSL','--max-time','100','--retry','1',pin('NODE_URL'),'-o','node.tgz'], check=True)
if hashlib.sha256(Path('node.tgz').read_bytes()).hexdigest() != pin('NODE_SHA256'):
    sys.exit('incorrect Node digest')
config = (root/'src/codex_install.rs').read_text().split('pub const CONFIG_TEXT: &str = r#"',1)[1].split('"#;',1)[0]
Path('config.toml').write_text(config)
PY
COPYFILE_DISABLE=1 tar --no-xattrs -cf - node.tgz arm.tgz codex.tgz model.mjs turn.sh config.toml |
    "$runtime" run --rm -i --platform linux/arm64 --network none --memory "$limit" --memory-swap "$limit" \
        docker.io/library/debian:13-slim sh -ec 'mkdir /fixture; cd /fixture; tar xf -; exec timeout 240 sh turn.sh "$@"' fixture "$@"
