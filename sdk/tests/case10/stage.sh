#!/bin/sh
# On the networked host, supply a new output directory. Transfer only that directory.
set -eu
mkdir "$1"
cp "$(dirname "$0")/probe.sh" "$1/"
cd "$1"
for v in ${VERSIONS:-3 4 6}; do
  uv pip install --no-build --python-platform aarch64-unknown-linux-gnu --python-version 3.11 \
    --target "py$v" "physical-ai-sdk==0.1.113rc$v" 'websockets==16.1.1'
  npm install --prefix "js$v" --ignore-scripts --no-audit --no-fund "@autonomous-ai/physical-ai@0.1.113-rc.$v"
done
npm pack --ignore-scripts --silent node-linux-arm64@22.23.1
tar xf node-linux-arm64-22.23.1.tgz package/bin/node
mv package/bin/node node
rm node-linux-arm64-22.23.1.tgz
file node
