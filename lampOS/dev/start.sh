#!/bin/sh
# From nothing to a moving lamp in one command, on a Mac or Linux:
#   curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh
# With several lamps around, name yours (from its label):
#   curl -LsSf .../start.sh | sh -s -- lamp-1a2b
# It installs uv if there is none (which brings its own Python: no system Python, no sudo), then the
# lamp kit (lm), then runs `lm hello`: your lamp is found on this network and nods once. The lamp
# needs Connect SDK on in its app. LAMPOS_KIT names another wheel to install (CI: the checkout's).
set -eu

# All in a function, so a download cut off part way runs nothing.
main() {
    version=0.1.56
    kit=${LAMPOS_KIT:-https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-$version/lampos_kit-$version-py3-none-any.whl}
    given_path=$PATH
    PATH="$HOME/.local/bin:$PATH"
    if ! command -v uv >/dev/null 2>&1; then
        echo "installing uv (https://docs.astral.sh/uv/)..."
        if command -v curl >/dev/null 2>&1; then
            curl -LsSf https://astral.sh/uv/install.sh | sh
        else
            wget -qO- https://astral.sh/uv/install.sh | sh
        fi
    fi
    echo "installing the lamp kit..."
    uv tool install --quiet --force --python 3.12 "$kit"
    bin=$(uv tool dir --bin)
    status=0
    out=$(mktemp -d)
    { "$bin/lm" hello "$@" 2>"$out/errors" || echo "$?" >"$out/status"; } | tee "$out/hello"
    [ ! -f "$out/status" ] || status=$(cat "$out/status")
    lamp=$(sed -n 's/^ *export LAMP=//p' "$out/hello")
    if [ "$status" = 3 ]; then # lm's "can't connect": the install itself worked, so no error line
        printf 'the kit is installed, and no lamp answered.\n'
        printf '  No lamp? Run lm sim in a second terminal, then paste its export LAMP line here.\n'
        printf '  Have one? Turn on Connect SDK in its app, then: lm doctor %s\n' "${1:-lamp-xxxx}"
    else
        cat "$out/errors" >&2
    fi
    rm -rf "$out"
    # A script can't set the terminal's environment: the one line to paste, said last.
    path=""
    case ":$given_path:" in
        *":$bin:"*) ;;
        *) path=" PATH=\"$bin:\$PATH\"" ;;
    esac
    if [ -n "$path$lamp" ]; then
        printf 'paste this first, so lm works in this terminal:\n'
        printf '  export%s%s\n' "$path" "${lamp:+ LAMP=$lamp}"
    fi
    return "$status"
}

main "$@"
