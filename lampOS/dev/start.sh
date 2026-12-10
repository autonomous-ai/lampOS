#!/bin/sh
# From nothing to a moving lamp in one command, on a Mac or Linux:
#   curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh
# With several lamps around, name yours (from its label):
#   curl -LsSf .../start.sh | sh -s -- lamp-1a2b
# It installs uv if there is none (which brings its own Python: no system Python, no sudo), then the
# lamp kit (lm), then runs `lm hello`: the lamp you name nods once (with no name, nothing moves). The lamp
# needs Connect SDK on in its app. Run as a file from a clone (sh lampOS/dev/start.sh), it installs
# the clone's kit, not the last release. LAMPOS_KIT names another wheel to install.
# Writing JavaScript? Add --js (sh -s -- --js): it says whether Node is new enough. Node is never
# installed here.
set -eu

# All in a function, so a download cut off part way runs nothing.
main() {
    # --js is this script's own flag, not lm hello's.
    js=
    for arg; do
        shift
        if [ "$arg" = --js ]; then js=1; else set -- "$@" "$arg"; fi
    done
    version=0.1.89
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
    # XDG_DATA_HOME makes uv's programs' folder "$XDG_DATA_HOME/../bin": name that same folder plainly,
    # so uv's own hints about PATH read plainly too.
    if [ -z "${XDG_BIN_HOME:-}" ] && [ -n "${XDG_DATA_HOME:-}" ] && mkdir -p "$XDG_DATA_HOME" 2>/dev/null; then
        XDG_BIN_HOME=$(cd "$XDG_DATA_HOME/.." && pwd)/bin
        export XDG_BIN_HOME
    fi
    if ! command -v uv >/dev/null 2>&1; then
        # The installer gets the terminal's own PATH: with the line above it warns of a "shadowed" uv
        # that is only its own folder spelled another way.
        echo "installing uv (https://docs.astral.sh/uv/)..."
        if command -v curl >/dev/null 2>&1; then
            curl -LsSf https://astral.sh/uv/install.sh | PATH="$given_path" sh
        else
            wget -qO- https://astral.sh/uv/install.sh | PATH="$given_path" sh
        fi
    fi
    # Where the installer put it, when that is not ~/.local/bin (XDG_BIN_HOME, XDG_DATA_HOME).
    command -v uv >/dev/null 2>&1 || PATH="${XDG_BIN_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/../bin}:$PATH"
    echo "installing the lamp kit..."
    if [ -n "$checkout" ]; then
        echo "kit $checkout from this checkout"
        # Built again every time: uv would keep the last build of an unchanged version number.
        uv tool install --quiet --force --reinstall-package lampos-kit --python 3.12 "$kit"
    else
        uv tool install --quiet --force --python 3.12 "$kit"
    fi
    bin=$(uv tool dir --bin)
    bin=$(cd "$bin" && pwd) # said without XDG's "share/../bin"
    status=0
    out=$(mktemp -d)
    { "$bin/lm" hello "$@" 2>"$out/errors" || echo "$?" >"$out/status"; } | tee "$out/hello"
    [ ! -f "$out/status" ] || status=$(cat "$out/status")
    lamp=$(sed -n 's/^ *export LAMP=//p' "$out/hello")
    if [ "$status" = 3 ]; then # lm's "can't connect": the install itself worked, so no error line
        printf 'the kit is installed, and no lamp answered (fine if you have none).\n'
        printf '  No lamp? In a second terminal run:\n    curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash\n  It prints a line like\n'
        printf '    export LAMP=127.0.0.1:8765\n'
        printf '  which you paste in this terminal too.\n'
        printf '  Have one? Turn on Connect SDK in its app, then: lm doctor %s\n' "${1:-lamp-xxxx}"
    else
        cat "$out/errors" >&2
    fi
    rm -rf "$out"
    # The JavaScript library needs Node 22: one line when there is none, or when --js asks.
    node=$(node --version 2>/dev/null) || node=
    major=${node#v}
    guide=https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/dev/js/README.md#set-up
    [ -z "$checkout" ] || guide="${source%/python}/js/README.md"
    if [ "${major%%.*}" -ge 22 ] 2>/dev/null; then
        [ -z "$js" ] || echo "JavaScript: Node $node is here. Set up the library: $guide"
    elif [ -z "$node" ] || [ -n "$js" ]; then
        echo "JavaScript? It needs Node 22 or newer (${node:-no node} here). See $guide (Python or ROS only: skip this)."
        # One line, so that nvm is loaded into the terminal it is pasted in and node is found there.
        echo '  To get it in this terminal: curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.41.0/install.sh | bash && . ~/.nvm/nvm.sh && nvm install 22'
    fi
    sdk=https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/sdk/python/README.md#install
    [ -z "$checkout" ] || sdk="${source%/dev/python}/sdk/python/README.md"
    echo "An app that runs on the lamp (lamp app push)? It needs the SDK too: $sdk"
    # A script can't set the terminal's environment: the one line to paste, said last.
    # lm's folder, and uv's (the README's line for Python runs uv), where the terminal has neither.
    add=""
    for dir in "$bin" "$(cd "$(dirname "$(command -v uv)")" && pwd)"; do
        case ":$given_path:$add" in
            *":$dir:"*) ;;
            *) add="$add$dir:" ;;
        esac
    done
    path=""
    [ -z "$add" ] || path=" PATH=\"$add\$PATH\""
    if [ -n "$path$lamp" ]; then
        printf 'paste this first, so lm works in this terminal:\n'
        printf '  export%s%s\n' "$path" "${lamp:+ LAMP=$lamp}"
    fi
    # The kit's own Python, where `import lamp` works (the start page's Parts 3 and 4).
    printf 'for Python (import lamp), this too:\n  . "%s/lampos-kit/bin/activate"\n' "$(uv tool dir)"
    return "$status"
}

main "$@"
