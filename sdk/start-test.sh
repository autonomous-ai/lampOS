#!/bin/sh
# Run in a throwaway Ubuntu container with the checkout mounted read-only at /repo.
# Check that discovery prints next steps without starting anything.
set -eu
apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends curl ca-certificates python3 python3-venv >/dev/null 2>&1
cp -r /repo/sdk /tmp/sdk
python3 -m venv /tmp/build
/tmp/build/bin/pip install -q build
/tmp/build/bin/python -m build -q --wheel -o /tmp/wheel /tmp/sdk/python >/dev/null
set -- /tmp/wheel/*.whl
export LAMPOS_KIT="$1" HOME=/tmp/new
mkdir -p "$HOME"
export ROBOT=127.0.0.1:9

# Exercise curl | sh semantics with a local script. No system uv or cached tools.
for run in first second; do
    began=$(date +%s%N)
    timeout 120 sh < /repo/sdk/start.sh > /tmp/start.log 2>&1 || { cat /tmp/start.log; exit 1; }
    took=$((($(date +%s%N) - began) / 1000000))
    echo "$run install completed in $took ms"
    cat /tmp/start.log
    grep -Fxq 'Installing the PhysicalAI CLI... done' /tmp/start.log
    grep -Fxq 'No robot on this network.' /tmp/start.log
    grep -Fxq 'Start a virtual one:' /tmp/start.log
    grep -Fxq '  pai sim --background' /tmp/start.log
    grep -Fxq '  pai mirror' /tmp/start.log
    if grep -Eq 'https?://|127[.]0[.]0[.]1|activate|Python|JavaScript|SDK|Try:' /tmp/start.log; then exit 1; fi
    if [ "$run" = first ]; then
        grep -Fxq 'To use pai in this terminal, first run:' /tmp/start.log
        grep -Fxq '  export PATH="$HOME/.local/bin:$PATH"' /tmp/start.log
        export PATH="$HOME/.local/bin:$PATH"
    else
        if grep -q PATH /tmp/start.log; then exit 1; fi
    fi
    pai --version
    pai sim status --json | grep -Eq '"running": *\[\]'
done

# Running the file from a clone must rebuild that checkout, even with no named wheel.
unset LAMPOS_KIT
sh /tmp/sdk/start.sh lamp-1a2b > /tmp/clone.log 2>&1
diff -u /tmp/start.log /tmp/clone.log
pai --version

# With XDG data outside the default home, find uv and show a usable tool path.
for data in /tmp/x/.local/share /tmp/elsewhere/share; do
    home=$(mktemp -d)
    env -i HOME="$home" XDG_DATA_HOME="$data" PATH=/usr/bin:/bin LAMPOS_KIT="$1" \
        sh /repo/sdk/start.sh > /tmp/xdg.log 2>&1 || { cat /tmp/xdg.log; exit 1; }
    grep -Fxq 'Installing the PhysicalAI CLI... done' /tmp/xdg.log
    hint=$(sed -n 's/^  export PATH=/export PATH=/p' /tmp/xdg.log)
    env -i HOME="$home" PATH=/usr/bin:/bin sh -ec "$hint
pai --version"
done
