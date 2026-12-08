#!/bin/sh
# From nothing to a moving lamp in one command, on a Mac or Linux:
#   curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh
# With several lamps around, name yours (from its label):
#   curl -LsSf .../start.sh | sh -s -- lamp-1a2b
# It installs uv if there is none (which brings its own Python: no system Python, no sudo), then the
# lamp kit (lm), then runs `lm hello`: your lamp is found on this network and nods once. The lamp
# needs Connect SDK on in its app. Run as a file from a clone (sh lampOS/dev/start.sh), it installs
# the clone's kit, not the last release. LAMPOS_KIT names another wheel to install.
set -eu

# All in a function, so a download cut off part way runs nothing.
main() {
    version=0.1.56
    kit=${LAMPOS_KIT:-https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-$version/lampos_kit-$version-py3-none-any.whl}
    given_path=$PATH
    PATH="$HOME/.local/bin:$PATH"
    # Piped from curl, $0 is the shell's name, whatever folder it runs in: the release.
    checkout=
    case $0 in
        start.sh | */start.sh)
            if [ -z "${LAMPOS_KIT:-}" ] && [ -f "$0" ]; then
                source=$(cd "$(dirname "$0")" && pwd)/python
                if grep -qx 'name = "lampos-kit"' "$source/pyproject.toml" 2>/dev/null; then
                    kit=$source
                    checkout=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$source/pyproject.toml")
                fi
            fi
            ;;
    esac
    if ! command -v uv >/dev/null 2>&1; then
        echo "installing uv (https://docs.astral.sh/uv/)..."
        if command -v curl >/dev/null 2>&1; then
            curl -LsSf https://astral.sh/uv/install.sh | sh
        else
            wget -qO- https://astral.sh/uv/install.sh | sh
        fi
    fi
    echo "installing the lamp kit..."
    if [ -n "$checkout" ]; then
        echo "kit $checkout from this checkout"
        # Built again every time: uv would keep the last build of an unchanged version number.
        uv tool install --quiet --force --reinstall-package lampos-kit --python 3.12 "$kit"
    else
        uv tool install --quiet --force --python 3.12 "$kit"
    fi
    bin=$(uv tool dir --bin)
    status=0
    "$bin/lm" hello "$@" || status=$?
    case ":$given_path:" in
        *":$bin:"*) ;;
        *) printf 'for lm in this terminal:\n  export PATH="%s:$PATH"\n' "$bin" ;;
    esac
    return "$status"
}

main "$@"
