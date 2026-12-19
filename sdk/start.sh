#!/bin/sh
# curl -LsSf https://autonomous.ai/pai | sh
# Install and list nearby robots. Never select one or start a simulator.
set -eu

install_cli() {
    if ! command -v uv >/dev/null 2>&1; then
        if command -v curl >/dev/null 2>&1; then
            installer=$(curl -LsSf https://astral.sh/uv/install.sh) || return 1
        else
            installer=$(wget -qO- https://astral.sh/uv/install.sh) || return 1
        fi
        printf '%s\n' "$installer" | PATH="$given_path" sh || return 1
    fi
    # The installer may use an XDG bin folder instead of ~/.local/bin.
    command -v uv >/dev/null 2>&1 || PATH="${XDG_BIN_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/../bin}:$PATH"
    # Rebuild a checkout even when its version hasn't changed.
    uv tool install --quiet --force ${checkout:+--reinstall-package physical-ai-sdk} --python 3.12 "$kit" || return 1
    bin=$(uv tool dir --bin) || return 1
    bin=$(cd "$bin" && pwd) || return 1
    tools=$(uv tool dir) || return 1
    [ -x "$bin/pai" ] && [ -x "$tools/physical-ai-sdk/bin/python" ]
}

# Keep the call last so a partial download runs nothing.
main() {
    js=
    for arg; do
        if [ "$arg" = --js ]; then js=1; fi
    done
    version=0.1.113rc8
    kit=${PAI_SDK:-${LAMPOS_KIT:-physical-ai-sdk==$version}}  # a wheel or requirement; the older name still works
    given_path=$PATH
    PATH="$HOME/.local/bin:$PATH"
    checkout=
    case $0 in
        start.sh | */start.sh)
            if [ -z "${PAI_SDK:-${LAMPOS_KIT:-}}" ] && [ -f "$0" ]; then
                source=$(cd "$(dirname "$0")" && pwd)/python
                if grep -qx 'name = "physical-ai-sdk"' "$source/pyproject.toml" 2>/dev/null; then
                    kit=$source
                    checkout=1
                fi
            fi
            ;;
    esac
    bold= plain=
    if [ -t 1 ] && [ -z "${NO_COLOR+x}" ]; then
        bold=$(printf '\033[1m')
        plain=$(printf '\033[0m')
    fi
    printf 'Installing the PhysicalAI CLI... '
    if ! install_cli >/dev/null 2>&1; then
        printf '✗ Installation failed.\n  Try: %scurl -LsSf https://autonomous.ai/pai | sh%s\n' "$bold" "$plain" >&2
        return 1
    fi
    printf 'done\n\n'
    # Parse the released CLI's machine output with its own interpreter. Discovery
    # never selects a robot, even when a previous command supplied a label.
    "$tools/physical-ai-sdk/bin/python" -I - "$bin" "$given_path" "$bold" "$plain" <<'PY'
import json
import os
import re
import shlex
import shutil
import subprocess
import sys

_, folder, path, bold, plain = sys.argv
pai = os.path.join(folder, "pai")


def strong(text):
    return bold + text + plain


visible = shutil.which("pai", path=path)
if not visible or not os.path.samefile(visible, pai):
    home = os.path.expanduser("~")
    if folder == os.path.join(home, ".local/bin"):
        command = 'export PATH="$HOME/.local/bin:$PATH"'
    else:
        command = f'export PATH={shlex.quote(folder)}:"$PATH"'
    print(f"To use pai in this terminal, first run:\n  {strong(command)}\n", flush=True)

virtual = "Start a virtual one:"
try:
    result = subprocess.run([pai, "robots", "--json"], stdin=subprocess.DEVNULL,
                            capture_output=True, check=True, timeout=30)
    rows = json.loads(result.stdout)
    if not isinstance(rows, list):
        raise ValueError
    names = [row["name"].removesuffix(".local") for row in rows]
except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError, AttributeError):
    print(f"✗ Could not list robots.\n  Try: {strong('pai robots')}")
else:
    # A bridge with no label may return an address. Never turn arbitrary
    # network text into a command, or print an address in place of a name.
    labels = [name if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9-]{0,62}", name) else None for name in names]
    if not labels:
        print("No robot on this network.")
    else:
        virtual = "No robot? Start a virtual one:"
        target = "lamp-xxxx"
        if len(labels) == 1 and labels[0]:
            target = labels[0]
            print(f"Found {strong(target)} on your network.")
        elif len(labels) == 1:
            print("Found a robot on your network.")
        else:
            print(f"Found {len(labels)} robots on your network:\n")
            for label in labels:
                print(f"  {strong(label or 'Unnamed robot')}")
        print(f"\nConnect to yours (its name is on the label):\n  {strong('pai use ' + target)}")
print(f"\n{virtual}\n  {strong('pai sim --background')}\n  {strong('pai mirror')}")
PY
    if [ -n "$js" ]; then
        node=$(node --version 2>/dev/null) || node=
        major=${node#v}
        if [ "${major%%.*}" -ge 22 ] 2>/dev/null; then
            echo "JavaScript: Node $node is here."
        else
            echo "JavaScript? It needs Node 22 or newer (${node:-no node} here)."
            echo '  To get it in this terminal: curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.41.0/install.sh | bash && . ~/.nvm/nvm.sh && nvm install 22'
        fi
    fi
}

main "$@"
