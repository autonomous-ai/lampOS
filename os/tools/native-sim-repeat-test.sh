#!/usr/bin/env bash
# No devices or installed simulator needed. Wait for the stub log, not a real startup.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat > "$work/sim" <<'SIM'
#!/bin/sh
[ "$PAI_SIM_SPEAKER:$LAMP_SIM_SPEAKER" = silent:silent ] || exit 2
echo '{"body":{"stop":"test"}}' > "$2/body.log"
echo "$LINE"
touch "$READY"
SIM
cat > "$work/sleep" <<'WAIT'
#!/bin/sh
[ "$1" = 12 ] || exit 0
for i in 1 2 3 4 5; do
  [ -f "$READY" ] && exit 0
  /bin/sleep 1
done
exit 1
WAIT
chmod +x "$work/sim" "$work/sleep"
export PATH="$work:$PATH" READY="$work/ready" TMPDIR="$work"
for line in 'lamp-body ended' 'pai-body ended' 'body running'; do
  rm -f "$READY"
  status=0
  LINE="$line" bash "$here/native-sim-repeat.sh" "$work/sim" 1 > "$work/result" || status=$?
  test -f "$READY"
  if [ "$line" = 'body running' ]; then
    test "$status" = 0
    grep -q '0 of 1' "$work/result"
  else
    test "$status" = 1
    grep -q '1 of 1' "$work/result"
  fi
done
echo 'native-sim-repeat: both restart messages and clean control passed'
