#!/usr/bin/env bash
# launcher-bash32-test.sh: the host launcher under the Bash a Mac ships (3.2), with a stub `docker` and a `uname` that says Darwin
# (sim-2, 1 Dec; the Reviewer-four's P2 on #9127: with `set -u`, an EMPTY array expands as "unbound variable" in Bash 3.2, and on a Mac the
# `user` array is empty). Runs the real tools/virtual-lamp-docker.sh in a bash:3.2 container for the normal launch and the keys path and
# checks what it would have handed to Docker. Needs docker (it pulls the small bash:3.2 image). Exit 0 when both paths held.
set -u
HERE=$(cd "$(dirname "$0")/.." && pwd)                 # .../lampOS/tools
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin" "$T/home"
cat > "$T/bin/docker" <<'S'
#!/bin/sh
case "$1" in info) exit 0;; run) printf 'RUN %s\n' "$*" >> /work/docker.log; case "$*" in *"--entrypoint test "*) exit "${STUB_HAS:-0}";; esac; exit 0;; *) exit 0;; esac
S
printf '#!/bin/sh\necho Darwin\n' > "$T/bin/uname"
chmod +x "$T/bin/docker" "$T/bin/uname"
run() { docker run --rm --user "$(id -u):$(id -g)" -v "$HERE:/lamp:ro" -v "$T:/work" -e HOME=/work/home -e PATH=/work/bin:/usr/local/bin:/usr/bin:/bin ${TZ_IN:+-e TZ=$TZ_IN} ${PH_IN:+-e LAMPOS_PHONON=$PH_IN} ${LP_IN:+-e LAMP_PHONON=$LP_IN} ${SPK_IN:+-e LAMP_SIM_SPEAKER=$SPK_IN} ${HAS_IN:+-e STUB_HAS=$HAS_IN} bash:3.2 bash /lamp/virtual-lamp-docker.sh "$@"; }
fail() { echo "launcher-bash32-test: FAIL: $*" >&2; exit 1; }
v=$(docker run --rm bash:3.2 bash -c 'echo $BASH_VERSION') || fail "no bash:3.2 image"
case "$v" in 3.2*) ;; *) fail "not Bash 3.2: $v";; esac
run >"$T/out1" 2>&1 || fail "normal launch died under Bash $v: $(tail -n 3 "$T/out1")"
grep -q -- '--name lampos-virtual' "$T/docker.log" || fail "normal launch did not reach docker run: $(cat "$T/docker.log" 2>/dev/null)"
grep -q -- '--tmpfs /lamp:rw,mode=0700,uid=1000,gid=1000' "$T/docker.log" || fail "no 0700 tmpfs for uid 1000 on a Mac: $(cat "$T/docker.log")"
grep -q -- '--user' "$T/docker.log" && fail "a Mac launch must not pass --user: $(cat "$T/docker.log")"
grep -q -- '-p 127.0.0.1:8765:8765' "$T/docker.log" || fail "the developer kit's door must be published on loopback by default: $(cat "$T/docker.log")"
: > "$T/docker.log"
run --no-kit >"$T/out1k" 2>&1 || fail "--no-kit launch died: $(tail -n 3 "$T/out1k")"
grep -q -- '-e LAMP_KIT=off' "$T/docker.log" && ! grep -q -- ':8765' "$T/docker.log" && ! grep -q -- '--no-kit' "$T/docker.log" || fail "--no-kit must publish no 8765, set LAMP_KIT=off and not reach the container: $(cat "$T/docker.log")"
# Phonon is on unless asked off: its first start is said once, before its voice is kept; not with it off, not once the model is there.
[ "$(grep -c 'not ready: downloading the voice' "$T/out1")" = 1 ] || fail "the first start must say once that the voice is downloading: $(cat "$T/out1")"
grep -q -- '-e LAMP_PHONON=on' "$T/docker.log" || fail "Phonon must be on unless asked off: $(cat "$T/docker.log")"
mkdir -p "$T/home/.lampos-virtual/phonon/phonon-31m-en" && echo x > "$T/home/.lampos-virtual/phonon/phonon-31m-en/model.q8.gguf"
run >"$T/outp2" 2>&1 || fail "a later launch died: $(tail -n 3 "$T/outp2")"
grep -q 'downloading the voice' "$T/outp2" && fail "with the model kept the line must not be said: $(cat "$T/outp2")"
rm -rf "$T/home/.lampos-virtual/phonon"
: > "$T/docker.log"
run keys set relay >"$T/out2" 2>&1 || fail "keys path died under Bash $v: $(tail -n 3 "$T/out2")"
grep -q -- ' keys set relay' "$T/docker.log" || fail "keys path did not hand 'keys set relay' to docker: $(cat "$T/docker.log")"
grep -q -- 'run --rm -i ' "$T/docker.log" && ! grep -q -- ' -t ' "$T/docker.log" || fail "keys path without a terminal must pass -i and no -t (a piped --stdin key): $(cat "$T/docker.log")"
: > "$T/docker.log"
TZ_IN=Asia/Bangkok run >"$T/out3" 2>&1 || fail "launch with a TZ died: $(tail -n 3 "$T/out3")"
grep -q -- '-e TZ=Asia/Bangkok' "$T/docker.log" || fail "the host's time zone was not handed to the container: $(cat "$T/docker.log")"
: > "$T/docker.log"
TZ_IN='Asia/Bang;kok' run >"$T/out4" 2>&1 || fail "launch with an odd TZ died: $(tail -n 3 "$T/out4")"
grep -q -- '-e TZ=' "$T/docker.log" && fail "an odd time zone name must not be passed: $(cat "$T/docker.log")"
: > "$T/docker.log"
TZ_IN=':Asia/Bangkok' run >"$T/out5" 2>&1 || fail "launch with a :Name TZ died: $(tail -n 3 "$T/out5")"
grep -q -- '-e TZ=Asia/Bangkok' "$T/docker.log" || fail "a TZ with a leading colon must give its name: $(cat "$T/docker.log")"
# A $TZ that is no name falls through to the host's own: a stub readlink says /etc/localtime is Europe/Paris.
printf '#!/bin/sh\necho /usr/share/zoneinfo/Europe/Paris\n' > "$T/bin/readlink"; chmod +x "$T/bin/readlink"
: > "$T/docker.log"
TZ_IN='<+07>-7' run >"$T/out6" 2>&1 || fail "launch with a POSIX TZ died: $(tail -n 3 "$T/out6")"
grep -q -- '-e TZ=Europe/Paris' "$T/docker.log" || fail "a rejected TZ must fall through to /etc/localtime's name: $(cat "$T/docker.log")"
rm -f "$T/bin/readlink"
: > "$T/docker.log"
HAS_IN=1 run >"$T/out7" 2>&1 || fail "a launch with an image without Phonon died: $(tail -n 3 "$T/out7")"
grep -q 'has no Phonon' "$T/out7" && ! grep -q 'downloading the voice' "$T/out7" && grep -q -- '--name lampos-virtual' "$T/docker.log" || fail "an image without Phonon must be said, with no download line, and the lamp still started: $(cat "$T/out7")"
HAS_IN=0 run >"$T/out8" 2>&1 || fail "a launch died: $(tail -n 3 "$T/out8")"
grep -q 'has no Phonon' "$T/out8" && fail "no warning for an image that has Phonon: $(cat "$T/out8")"
off() {  # $1: what asked for it
  grep -q -- '-e LAMP_PHONON=off' "$T/docker.log" && ! grep -q -- '--entrypoint test' "$T/docker.log" && ! grep -q 'downloading the voice' "$T/outo" || fail "$1 must leave Phonon out: $(cat "$T/docker.log" "$T/outo")"
}
: > "$T/docker.log"; PH_IN=off run >"$T/outo" 2>&1 || fail "launch died: $(tail -n 3 "$T/outo")"; off LAMPOS_PHONON=off
: > "$T/docker.log"; LP_IN=off run >"$T/outo" 2>&1 || fail "launch died: $(tail -n 3 "$T/outo")"; off LAMP_PHONON=off
: > "$T/docker.log"; SPK_IN=silent run >"$T/outo" 2>&1 || fail "launch died: $(tail -n 3 "$T/outo")"; off LAMP_SIM_SPEAKER=silent
grep -q -- '-e LAMP_SIM_SPEAKER=silent' "$T/docker.log" || fail "silent must reach the container: $(cat "$T/docker.log")"
echo '[relay]' > "$T/home/.lampos-virtual/keys/voice-keys.toml"
: > "$T/docker.log"; run >"$T/outo" 2>&1 || fail "launch died: $(tail -n 3 "$T/outo")"; off "a relay key (the real voice speaks)"
: > "$T/docker.log"; PH_IN=on run >"$T/outo" 2>&1 || fail "launch died: $(tail -n 3 "$T/outo")"
grep -q -- '-e LAMP_PHONON=on' "$T/docker.log" || fail "asked for, Phonon is on with a key too: $(cat "$T/docker.log")"
echo "launcher-bash32-test: OK (Bash $v, normal launch and keys path)"
