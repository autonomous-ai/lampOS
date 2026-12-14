#!/usr/bin/env bash
# Offline labels and scores for archived expression sessions.
# labels > labels.jsonl
# read LABELS [stretches.tsv] consumes the archived files after scoring.
# off cleans up an old session. Starting a live session is unsupported.
set -euo pipefail

STRETCH=${STRETCH:-180}
STRETCHES=${STRETCHES:-stretches.tsv}
SEEMS_LOG=${SEEMS_LOG:-/var/lib/lampos-eyes/seems.log}
DIR=${DIR:-/run/seems-session}
SYSTEMCTL=${SYSTEMCTL:-systemctl}
DROPINS=${DROPINS:-/run/systemd/system}
MEASURE=${MEASURE:-$(command -v lamp-seems-measure || echo /opt/lampOS/eyes/current/lamp-seems-measure)}
off() {
  "$SYSTEMCTL" stop seems-session-mood.service seems-session-off.timer 2>/dev/null || true
  rm -f "$DROPINS/lamp-eyes.service.d/zz-seems-session.conf" "$DROPINS/lamp-mood.service.d/zz-seems-session.conf"
  rmdir "$DROPINS/lamp-eyes.service.d" "$DROPINS/lamp-mood.service.d" 2>/dev/null || true
  "$SYSTEMCTL" daemon-reload
  "$SYSTEMCTL" restart lamp-eyes.service
  # Mood as it was: running, or stopped as on a lamp without LAMP_MOOD.
  if [ "$(cat "$DIR/mood-was" 2>/dev/null)" = active ]; then
    "$SYSTEMCTL" restart lamp-mood.service
  else
    "$SYSTEMCTL" stop lamp-mood.service
  fi
  rm -f "$SEEMS_LOG"
  rm -rf "$DIR"
  echo "seems-session: off" >&2
}

labels() {
  local name says key now ended stretch status
  : >"$STRETCHES"
  # The list on its own descriptor: the keys are stdin's.
  while IFS='|' read -r -u 3 name says; do
    echo "seems-session: next, for $STRETCH s: $name. Press Space or Enter while you do it (p, n or u for how you feel instead; s next, q stop)." >&2
    now=$(date +%s)
    ended=$((now + STRETCH))
    stretch=$name
    while [ "$(date +%s)" -lt "$ended" ]; do
      key=
      status=0
      IFS= read -rsn1 -t 1 key || status=$?
      # A second with no key; at the input's end, wait out the stretch.
      if [ "$status" -gt 128 ]; then continue; fi
      if [ "$status" -ne 0 ]; then sleep 1; continue; fi
      case "$key" in
        "" | " ") printf '{"t": %s, "says": "%s"}\n' "$(date +%s)" "$says" ;;
        p) printf '{"t": %s, "says": "positive"}\n' "$(date +%s)" ;;
        n) printf '{"t": %s, "says": "negative"}\n' "$(date +%s)" ;;
        u) printf '{"t": %s, "says": "neutral"}\n' "$(date +%s)" ;;
        s) break ;;
        q) printf '%s\t%s\t%s\n' "$stretch" "$now" "$(date +%s)" >>"$STRETCHES"; return 0 ;;
      esac
    done
    printf '%s\t%s\t%s\n' "$stretch" "$now" "$(date +%s)" >>"$STRETCHES"
  done 3<<'LIST'
resting, looking at the lamp|neutral
smiling|positive
a long face, as when tired or low|negative
reading or working at the desk, concentrating|neutral
talking, as to someone at the desk|neutral
LIST
}

read_session() {
  local labels=$1 stretches=${2:-$STRETCHES} readers=fer_plus,blendshapes
  [ ! -e "$DIR/no-fer-plus" ] || readers=blendshapes
  for file in "$labels" "$SEEMS_LOG"; do
    [ -r "$file" ] || { echo "seems-session: cannot read $file" >&2; exit 2; }
  done
  install -d -m 0700 "$DIR"
  cp "$SEEMS_LOG" "$DIR/reads.jsonl"
  python3 -I - "$DIR/reads.jsonl" "$DIR/mood.txt" "$stretches" "$readers" <<'PY'
import json, os, sys
reads_path, mood_path, stretches_path, readers = sys.argv[1:5]
reads = []
for line in open(reads_path, encoding="utf-8", errors="replace"):
    try:
        read = json.loads(line)
    except ValueError:
        continue
    reads.append((read.get("t"), read.get("from", "fer_plus"), read.get("kind")))
moods = []
if os.path.exists(mood_path):
    decoder = json.JSONDecoder()
    for line in open(mood_path, encoding="utf-8", errors="replace"):
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            header, end = decoder.raw_decode(line)
            body, _ = decoder.raw_decode(line[end:].lstrip())
        except ValueError:
            continue
        if isinstance(header.get("at_unix_ms"), (int, float)) and all(
            isinstance(body.get(key), (int, float)) for key in ("energy", "warmth")
        ):
            moods.append((header["at_unix_ms"] / 1000.0, body["energy"], body["warmth"]))
stretches = []
if os.path.exists(stretches_path):
    for row in open(stretches_path, encoding="utf-8").read().splitlines():
        fields = row.split("\t")
        if len(fields) == 3:
            stretches.append((fields[0], float(fields[1]), float(fields[2])))
print("stretch\treader\tpositive\tnegative\tunsure\tmood_smiles\tmood_quiets")
for name, begun, ended in stretches:
    # Mood's smiles and quiets from one state to the next: a smile adds
    # warmth (0.03 at rest) and a quiet takes energy (0.10); the energy
    # coming back after a quiet is neither.
    smiles = quiets = 0
    within = [(energy, warmth) for t, energy, warmth in moods if begun <= t <= ended]
    for (energy_was, warmth_was), (energy, warmth) in zip(within, within[1:]):
        smiles += warmth - warmth_was >= 0.02
        quiets += energy_was - energy >= 0.05
    for reader in readers.split(","):
        kinds = [kind for t, by, kind in reads if by == reader and isinstance(t, (int, float)) and begun <= t <= ended]
        print(f"{name}\t{reader}\t{kinds.count('positive')}\t{kinds.count('negative')}\t{kinds.count('unsure')}\t{smiles}\t{quiets}")
PY
  rm -f "$DIR/reads.jsonl" "$DIR/mood.txt" "$DIR/no-fer-plus"
  # The measure always prints both readers; FER+'s rows are dropped when it
  # didn't run.
  if [ "$readers" = blendshapes ]; then
    "$MEASURE" "$SEEMS_LOG" "$labels" --delete | grep -v '^fer_plus'
  else
    "$MEASURE" "$SEEMS_LOG" "$labels" --delete
  fi
}

case "${1:-}" in
  on) echo "Live expression logging has been retired." >&2; exit 2 ;;
  off) off ;;
  labels) labels ;;
  read) shift; read_session "${1:?seems-session: read LABELS [stretches.tsv]}" "${2:-}" ;;
  *) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 2 ;;
esac
