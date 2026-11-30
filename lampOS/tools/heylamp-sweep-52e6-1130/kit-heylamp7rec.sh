#!/usr/bin/env bash
# kit-heylamp7rec.sh (Sixth, 30 Nov): the First builder's heylamp-7 recording on lamp-52e6 (#8907 c7273760380, the
#   setup answers c7274055171): lamp-dbda's 3,200 clips, the same 32 blocks in the same order, played from the Mac
#   speaker and recorded through 52e6's `mic2/audio` (what lamp-name hears, `--microphone mic2`) for the whole session.
#   Leo's night (V2 16:1x): 52e6 is First's from the gate's end; nothing else on it, no cargo on the Mac.
# THE SESSION, as First's README "Playing and recording" says (lampOS/tools/heylamp-play-52e6 at 2ec92b4ca6):
#   lamp-name stopped for the whole session, so nothing wakes and the lamp never speaks over the clips; one recorder of
#   mic2/audio from the bus (a python subscriber, as kit-sweep52e6: 52e6 has no lamp-bus CLI) into /var/tmp/sixth-h7:
#   rec.pcm (the samples, 16 kHz mono s16le) and rec.seq (a line a block: sequence, the bus header's at_us and
#   at_unix_ms); blocks 000-031 played in order with `afplay -v LEVEL` (blocks.tsv: 1.0 even, 0.5 odd) at Mac output
#   VOL; one clock line a block in plays.tsv, dbda's columns `block, level, lamp_mono_ns_before, mac_wall_ns_before,
#   mac_wall_ns_after` and then this kit's `ssh_ms` (the lamp clock read's round trip) and `speaker` (any `piece N
#   handed to the speaker` line in lamp-voice's journal during the block: `yes` marks the block, as First asked).
#   The raw capture is not recorded alongside (no tool for it on the lamp without risk to the run; First: optional).
# FIRST'S ASK c7278656442 (after 52e6 answered clips at 19:37, a reminder opening LAMP_SIMPLE_CALL's 20 s window):
#   a /run drop-in for lamp-voice, LAMP_SECOND_NAME_CARRIES=off and LAMP_CALL_TAKES_NEXT_LINE=off, and lamp-voice
#   restarted, for the session (removed and restarted again in the put-back); a watchdog every 2 s during a block
#   that stops afplay on any of `its answer is played`, `handed to the speaker`, `answered in its place`, `offered to
#   the voice`, and plays that block again after 40 s with none (a row a try in plays.tsv; a block answered 3 times
#   stops the run); and a guard: no reminder or timer due before HARD_END.
# FIRST'S YES (c7275106073), at the end: plays.tsv gets a `person` column (blocks reported to have a person's speech
#   near the lamp; nobody is to be in the room), and session.txt block 000's median speech level (noted, not adjusted).
# GUARDS (before the lamp is touched; LIVE_READ=1 prints them and stops): the shared lock sha; the 32 blocks' sha256 =
#   blocks.tsv's and the play-list folder's SHA256SUMS; SPEAKER_NOTE set (the speaker's place and distance); on the
#   lamp: seq, lamp-name active, lamp-voice active, a mic2/audio publisher, python3, /var/tmp free >= 1 GiB, voice/state
#   resting, no answer played in 2 min, no other kit staged, the voice's speaker line readable in its journal format,
#   and (LIVE_READ) a real 2 s subscribe that gets >= 80 blocks; Mac: volume, no afplay, >= 2 GiB free; HARD_END
#   leaves NEED_MIN. `dry` checks the Mac side (blocks, clock line, plays.tsv format) and touches nothing.
# PUT-BACK (EXIT trap and a lamp-side dead-man at HARD_END - 2 min): the recorder stopped by its recorded pid,
#   lamp-name started and read active with its exe = current; the recording is KEPT (copied to the Mac, sha256 checked
#   on both sides, then removed from the lamp only when they match); the dead-man keeps it on the lamp.
# LAMP TIME: 2.80 h of blocks + ~3 s a block of clock lines and checks ≈ 2 h 52 min; NEED_MIN 180.
set -uo pipefail
MODE=${1:-run} LIVE_READ=${LIVE_READ:-}
ME=$(cd "$(dirname "$0")" && pwd)/$(basename "$0"); HERE=${ME%/*}
LOCK=$HOME/seventh-watch/lamp-lock.sh LAMPN=lamp-52e6 VOL=${VOL:-70} NEED_MIN=${NEED_MIN:-180}
PLAY=$HERE/heylamp7-play BLOCKS=$HERE/heylamp7-play/out/blocks R=/var/tmp/sixth-h7 TOPIC=/run/lampos-bus/mic2/audio
PY=/tmp/sixth-h7-rec.py BACK=/run/sixth-h7-putback.sh DEAD=sixth-h7-deadman
DROP=/run/systemd/system/lamp-voice.service.d/zz-sixth-h7.conf
ANS='its answer is played|handed to the speaker|answered in its place|offered to the voice'
: "${OUT:=$HERE/out-heylamp7rec-$(date +%m%d-%H%M)}"; mkdir -p "$OUT"
log() { echo "$(date +%H:%M:%S) $*" | tee -a "$OUT/log.txt" >&2; }
refuse() { log "REFUSED $*"; exit 1; }
L=${L:-ssh -n -o BatchMode=yes -o ControlMaster=auto -o ControlPath=/tmp/sh7-%C -o ControlPersist=600 orangepi@$LAMPN.local}
on() { $L "sudo -n bash -c $(printf %q "$1")"; }
post() { /opt/homebrew/bin/gh issue comment 8309 -R autonomous-ai/lampOS --body "$1" >/dev/null; }
macns() { python3 -c 'import time; print(time.time_ns())'; }
# The 32 blocks against blocks.tsv (and blocks.tsv against First's SHA256SUMS): prints the count that match.
blocks_ok() { (cd "$PLAY/src" && shasum -a 256 -c SHA256SUMS >/dev/null 2>&1) || { echo 0; return; }
  awk -F'\t' 'NR>1 {print $3"  block-"$1".wav"}' "$PLAY/src/blocks.tsv" | (cd "$BLOCKS" 2>/dev/null && shasum -a 256 -c - 2>/dev/null) | grep -c ': OK$'; }
level_of() { awk -F'\t' -v b="$1" '$1==b {print $2}' "$PLAY/src/blocks.tsv"; }
# First's condition 1 (c7275106073): a person's speech near the lamp marked in plays.tsv. The kit cannot hear a person;
#   a block is marked `yes (reported)` when its number is in $OUT/person.txt (written by Sixth from what V2 or Leo
#   report), else `none reported`. Run at the end and again by hand if a report comes later.
person() { awk -F'\t' -v OFS='\t' 'FILENAME == ARGV[1] {if ($1 ~ /^[0-9]+$/) p[sprintf("%03d", $1)]=1; next}
  FNR==1 {sub(/\tperson$/, ""); print $0, "person"; next} {if ($NF ~ /^(yes \(reported\)|none reported)$/) NF--; print $0, ($1 in p ? "yes (reported)" : "none reported")}' "$2" "$1" >"$1.new" && mv "$1.new" "$1"; }
# First's condition 2: block 000's median speech level, from the copied recording: 20 ms frames above -50 dBFS whose
#   lamp at_unix_ms is between block 000's mac_wall_ns_before and _after (the lamp's and the Mac's wall clocks).
lvl() { python3 - "$1" <<'LV'
import array, math, statistics, sys
d = sys.argv[1]
row = [l.rstrip("\n").split("\t") for l in open(d + "/plays.tsv")][1]
a, b = int(row[3]) // 10**6, int(row[4]) // 10**6
idx = [i for i, l in enumerate(open(d + "/rec.seq")) if a <= int(l.split()[2]) <= b]
db = []
with open(d + "/rec.pcm", "rb") as f:
    for i in idx:
        f.seek(i * 640); s = array.array("h", f.read(640))
        r = math.sqrt(sum(x * x for x in s) / max(len(s), 1)) / 32768
        if r > 0 and 20 * math.log10(r) > -50: db.append(20 * math.log10(r))
db.sort(); q = lambda p: db[int(p * (len(db) - 1))]
print("block 000 median speech level: %.1f dBFS (10-90 %%: %.1f to %.1f), %d of %d frames of 20 ms above -50 dBFS, by the lamp's at_unix_ms within block 000's Mac wall times; lamp-dbda heard level 1.0 at -15.2" % (statistics.median(db), q(.1), q(.9), len(db), len(idx)) if db else "block 000 median speech level: none (no 20 ms frame above -50 dBFS among %d)" % len(idx))
LV
}

if [[ $MODE == dry ]]; then
  n=$(blocks_ok); log "dry: blocks matching blocks.tsv: $n/32"; [[ $n == 32 ]] || refuse "dry: blocks"
  [[ $(level_of 000) == 1.0 && $(level_of 001) == 0.5 && $(level_of 031) == 0.5 ]] || refuse "dry: levels"
  a=$(macns); b=$(macns); (( b > a && a > 1700000000000000000 )) || refuse "dry: the Mac's ns clock"
  printf 'block\tlevel\tlamp_mono_ns_before\tmac_wall_ns_before\tmac_wall_ns_after\tssh_ms\tspeaker\n000\t1.0\t123\t%s\t%s\t40\tno\n' "$a" "$b" >"$OUT/dry-plays.tsv"
  [[ $(awk -F'\t' 'NR==2 {print NF}' "$OUT/dry-plays.tsv") == 7 ]] || refuse "dry: plays.tsv"
  echo 0 >"$OUT/dry-person.txt"; person "$OUT/dry-plays.tsv" "$OUT/dry-person.txt"; person "$OUT/dry-plays.tsv" "$OUT/dry-person.txt"
  [[ $(awk -F'\t' 'NR==1 {print NF, $8} NR==2 {print NF, $8}' "$OUT/dry-plays.tsv" | tr '\n' ' ') == "8 person 8 yes (reported) " ]] || refuse "dry: person marks"
  python3 -c "
import array, math, sys
n = 50; amp = int(32768 * 10 ** (-15 / 20) * math.sqrt(2))
open(sys.argv[1] + '/rec.pcm', 'wb').write(b''.join(array.array('h', [int(amp * math.sin(2 * math.pi * 440 * k / 16000)) for k in range(320)]).tobytes() for _ in range(n)))
open(sys.argv[1] + '/rec.seq', 'w').write(''.join('%d 0 %d\n' % (i, $a // 10**6 + i * 20 - 100) for i in range(n)))
" "$OUT" && awk -F'\t' -v OFS='\t' 'NR==2 {$5 = $4 + 600000000} 1' "$OUT/dry-plays.tsv" >"$OUT/plays.tsv"
  lv=$(lvl "$OUT"); log "dry: $lv"; [[ $lv == "block 000 median speech level: -15.0 dBFS"* ]] || refuse "dry: block 000 level"
  rm -f "$OUT/rec.pcm" "$OUT/rec.seq" "$OUT/plays.tsv"
  ! grep -nE '\b(pkill|killall)\b' "$ME" | grep -v "grep -nE" >&2 || refuse "dry: the kit stops a process by pattern"
  log "DRY: PASS (Mac only: 32 blocks = blocks.tsv, levels, clock line, plays.tsv, person marks, block 000 level, no stop by pattern)"; exit 0
fi

: "${HARD_END:?HARD_END=HH:MM}"; END_S=$(date -j -f %H:%M "$HARD_END" +%s 2>/dev/null) || refuse "HARD_END $HARD_END"
(( END_S > $(date +%s) )) || END_S=$(( END_S + 86400 ))   # past midnight: tomorrow's
[[ $(shasum -a 256 "$LOCK" 2>/dev/null | cut -c1-12) == a55b878c0665 ]] || refuse "shared lock $LOCK is not sha256 a55b878c0665"
RECSRC='import json, os, signal, socket, sys
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
d = sys.argv[1] + "/subs"; name = "%s/sixthh7.%d.0" % (d, os.getpid())
s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
s.bind(name + ".new")
os.chown(name + ".new", -1, os.stat(d).st_gid); os.chmod(name + ".new", 0o660); os.rename(name + ".new", name + ".sock")
pcm = open(sys.argv[2] + ".pcm", "ab"); seq = open(sys.argv[2] + ".seq", "a")
try:
    while True:
        head, _, payload = s.recv(70000).partition(b"\n")
        h = json.loads(head)
        audio, _, samples = payload.partition(b"\n")
        pcm.write(samples); seq.write("%d %d %d\n" % (json.loads(audio)["sequence"], h.get("at_us", 0), h.get("at_unix_ms", 0)))
finally:
    pcm.close(); seq.close(); os.unlink(name + ".sock")'
rec_put() { on "mkdir -p -m 0700 $R && echo $(printf %s "$RECSRC" | base64 | tr -d '\n') | base64 -d >$PY"; }
# rec NAME [SECONDS]: the recorder into $R/NAME.{pcm,seq} (for SECONDS, or until stopped), its pid in $R/NAME.pid.
rec() { local t=${2:+timeout $2}; on "setsid nohup $t python3 $PY $TOPIC $R/$1 >/dev/null 2>&1 </dev/null & echo \$! >$R/$1.pid; sleep 0.5; ls $TOPIC/subs | grep -c sixthh7"; }
alive() { on "p=\$(cat $R/$1.pid 2>/dev/null) && tr '\\0' ' ' </proc/\$p/cmdline 2>/dev/null | grep -qF $PY && echo 1; true"; }
stoprec() { on "for f in $R/*.pid; do [ -f \"\$f\" ] || continue; p=\$(cat \"\$f\"); tr '\\0' ' ' </proc/\$p/cmdline 2>/dev/null | grep -qF $PY && kill \$p; rm -f \"\$f\"; done; sleep 1; ls $TOPIC/subs | grep -c sixthh7; true"; }
# acall NAME ARGS: one call on lamp-actions' socket (as root), its answer line.
CALLSRC='import json, socket, sys
s = socket.socket(socket.AF_UNIX); s.connect("/run/lampos-actions/call.sock"); s.settimeout(5)
s.sendall((json.dumps({"op": "call", "name": sys.argv[1], "args": json.loads(sys.argv[2])}) + "\n").encode())
b = b""
while not b.endswith(b"\n"):
    c = s.recv(65536)
    if not c: break
    b += c
print(b.decode().strip())'
acall() { on "echo $(printf %s "$CALLSRC" | base64 | tr -d '\n') | base64 -d | python3 - $1 $(printf %q "$2")"; }

# ---- guards ----
G_OK=1; guard() { if [[ -n $2 ]]; then log "guard $1: pass ($3)"; else log "guard $1: REFUSE ($3)"; G_OK=; fi; }
n=$(blocks_ok); guard blocks "$([[ $n == 32 ]] && echo 1)" "blocks matching blocks.tsv (First's SHA256SUMS checked): $n/32"
guard speaker-note "$([[ -n ${SPEAKER_NOTE:-} ]] && echo 1)" "speaker place and distance: ${SPEAKER_NOTE:-unset}"
S0=$(on "echo \$(jq -r .installed.sequence /var/lib/lampos-update/state.json) \$(systemctl is-active lamp-name) \$(systemctl is-active lamp-voice)") || refuse "the lamp does not answer"
read -r G_SEQ G_NAME G_VOICE <<<"$S0"
guard seq "$([[ $G_SEQ =~ ^[0-9]+$ ]] && echo 1)" "installed $G_SEQ"
guard lamp-name "$([[ $G_NAME == active ]] && echo 1)" "lamp-name $G_NAME (stopped for the session, started at its end)"
guard voice "$([[ $G_VOICE == active ]] && echo 1)" "lamp-voice $G_VOICE"
INST=$(on "readlink -f /opt/lampOS/name/current/lamp-name")
# The lamp as found, read again twice at the end: seq, lamp-name and lamp-voice active, their drop-ins, no kit files.
FOUND="echo \$(jq -r .installed.sequence /var/lib/lampos-update/state.json) \$(systemctl is-active lamp-name) \$(systemctl is-active lamp-voice) \$(systemctl show -p DropInPaths --value lamp-name lamp-voice | tr '\\n ' ',,') \$(ls -d $R $PY $BACK $DROP 2>/dev/null | wc -l)"
F0=$(on "$FOUND")
guard publisher "$(on "ls $TOPIC/pubs/ 2>/dev/null | grep -q . && echo 1")" "a mic2/audio publisher"
guard python "$(on 'command -v python3 >/dev/null && echo 1')" "python3 on the lamp"
FREE=$(on "df -Pk /var/tmp | awk 'NR==2 {print int(\$4/1024)}'"); guard lamp-disk "$( (( ${FREE:-0} >= 1024 )) && echo 1)" "/var/tmp free ${FREE:-?} MiB (the recording ~330 MiB)"
VS=$(on "tail -n +2 /run/lampos-bus/voice/state/latest 2>/dev/null; true")
guard voice-resting "$([[ $VS == *'"resting"'* ]] && echo 1)" "voice/state latest: ${VS:-none}"
JV=$(on "journalctl -u lamp-voice --since -2h --no-pager -o cat | grep -cE 'request [0-9]+ piece [0-9]+ handed to the speaker'; true")
guard speaker-line "$([[ $JV =~ ^[0-9]+$ ]] && echo 1)" "lamp-voice's journal readable; 'piece N handed to the speaker' lines in 2 h: $JV"
DUE=$(acall list_reminders '{}' | python3 -c 'import json, sys
r = json.load(sys.stdin)["result"]; e = int(sys.argv[1]) * 1000
d = ["%s %s %s" % (i["id"], i["kind"], i["clock"]) for i in r["items"] if i["due_unix_ms"] < e]
print(("; ".join(d) or "none") if r["complete"] else "list incomplete")' "$END_S" 2>/dev/null)
guard no-reminder-due "$([[ $DUE == none ]] && echo 1)" "reminders or timers due before $HARD_END: ${DUE:-unread}"
guard no-talk "$( ! on "journalctl -u lamp-voice --since -2min --no-pager -o cat" | grep -q 'its answer is played' && echo 1)" "no answer played in 2 min"
OTHERS=$(on "ls -d /run/systemd/system/*.d/zzzz-* /run/sixth-* /run/*putback* /run/lamp-name-models-* /var/tmp/sixth-* $PY $DROP 2>/dev/null; true")
guard no-other-kit "$([[ -z $OTHERS ]] && echo 1)" "staging: ${OTHERS:-none}"
MV=$(osascript -e "output volume of (get volume settings)"); guard mac "$([[ $MV =~ ^[0-9]+$ && -z $(pgrep -x afplay) ]] && echo 1)" "Mac volume $MV, no afplay"
MFREE=$(df -Pk "$HERE" | awk 'NR==2 {print int($4/1024)}'); guard mac-disk "$( (( MFREE >= 2048 )) && echo 1)" "Mac free $MFREE MiB"
LEFT=$(( (END_S - 120 - $(date +%s)) / 60 )); guard hard-end "$( (( LEFT >= NEED_MIN )) && echo 1)" "HARD_END $HARD_END leaves $LEFT min before the dead-man (need $NEED_MIN)"
if [[ -n $LIVE_READ ]]; then
  rec_put >/dev/null; b=$(rec live 2); sleep 2.5; got=$(on "wc -l <$R/live.seq 2>/dev/null || echo 0"); left=$(stoprec)
  on "rm -rf $R $PY" >/dev/null
  guard live-record "$([[ $b == 1 ]] && (( got >= 80 )) && [[ $left == 0 ]] && echo 1)" "a 2 s mic2/audio subscribe: bound $b, $got blocks, socket left $left"
  [[ -n $G_OK ]] && log "LIVE-READ: done (guards all pass; its socket and files removed)" || log "LIVE-READ: a guard refused (above)"; exit 0
fi
[[ -n $G_OK ]] || refuse "a guard refused (above)"
KIT12=$(shasum -a 256 "$ME" | cut -c1-12) YES=${YES:-$HERE/HEYLAMP7REC-YES}
[[ $(head -1 "$YES" 2>/dev/null) == "$KIT12" ]] || refuse "no YES for this kit: line 1 of $YES is not $KIT12"

# ---- the lock ----
[[ -z ${LOCKED:-} ]] && LOCKED=1 exec "$LOCK" "$LAMPN" run sixth "heylamp7rec-$$" "heylamp-7: 3,200 clips from the Mac recorded on mic2/audio, lamp-name stopped (#8907)" -- bash "$ME"
QUIET_OWED= VERDICT= T0=$(date +%s)
loan() { on "echo $(printf %q "$(date +%H:%M) sixth: kit-heylamp7rec $*") >>~orangepi/loans.txt" >/dev/null; }
cat >"$OUT/putback.sh" <<PB
#!/bin/bash
# The recorder stopped by its recorded pid; lamp-name started; the recording kept in $R.
for f in $R/*.pid; do [ -f "\$f" ] || continue; p=\$(cat "\$f"); tr '\\0' ' ' </proc/\$p/cmdline 2>/dev/null | grep -qF $PY && kill \$p; rm -f "\$f"; done
if [ -f $DROP ]; then rm -f $DROP; systemctl daemon-reload; systemctl restart lamp-voice; fi
systemctl start lamp-name
for i in \$(seq 1 30); do systemctl is-active -q lamp-name && systemctl is-active -q lamp-voice && break; sleep 1; done
bad=; systemctl is-active -q lamp-name || bad="\$bad name-not-active"
systemctl is-active -q lamp-voice || bad="\$bad voice-not-active"
v=\$(systemctl show -p MainPID --value lamp-voice); tr '\\0' '\\n' </proc/\$v/environ 2>/dev/null | grep -qx LAMP_SECOND_NAME_CARRIES=on || bad="\$bad voice-env"
p=\$(systemctl show -p MainPID --value lamp-name); [ "\$(readlink -f /proc/\$p/exe)" = "$INST" ] || bad="\$bad exe"
[ -z "\$bad" ] || { echo "PUT-BACK FAILED:\$bad"; exit 1; }
[ "\$1" = deadman ] && echo "\$(date +%H:%M) sixth: kit-heylamp7rec put back by the dead-man (recording kept in $R); loan ended" >>~orangepi/loans.txt
[ "\$1" = deadman ] || systemctl stop $DEAD.timer $DEAD.service 2>/dev/null; rm -f $BACK; echo PUTBACK-OK
PB
bash -n "$OUT/putback.sh" || refuse "putback.sh does not parse"
finish() { trap '' INT TERM HUP; trap - EXIT; local res got=
  [[ -n ${AP:-} ]] && kill "$AP" 2>/dev/null
  osascript -e "set volume output volume $MV"
  res=$(on "if [ -f $BACK ]; then bash $BACK kit; else echo 'nothing staged'; fi" 2>&1 | tail -1); log "put-back: $res"
  if on "[ -s $R/rec.pcm ]" >/dev/null 2>&1; then
    on "cd $R && sha256sum rec.pcm rec.seq >REC.SHA256SUMS && chmod 0755 $R && chmod 0644 rec.pcm rec.seq REC.SHA256SUMS" >/dev/null
    if scp -q -o ControlPath=/tmp/sh7-%C "orangepi@$LAMPN.local:$R/rec.pcm" "orangepi@$LAMPN.local:$R/rec.seq" "orangepi@$LAMPN.local:$R/REC.SHA256SUMS" "$OUT/" \
      && (cd "$OUT" && shasum -a 256 -c REC.SHA256SUMS >/dev/null); then
      got=1; on "rm -rf $R $PY" >/dev/null; log "the recording copied to the Mac, sha256 the same on both sides, removed from the lamp"
    else log "THE RECORDING NOT COPIED WHOLE: kept on the lamp in $R"; fi
  else log "no recording on the lamp"; fi
  if [[ -s $OUT/plays.tsv ]]; then person "$OUT/plays.tsv" "$OUT/person.txt"
    echo "person's speech near the lamp: $(awk -F'\t' 'NR>1 && $8 != "none reported" {printf "%s ", $1}' "$OUT/plays.tsv")$(awk -F'\t' 'NR>1 && $8 != "none reported"' "$OUT/plays.tsv" | grep -q . || echo "none reported") (nobody was to be in the room; the kit cannot hear a person itself)" >>"$OUT/session.txt"; fi
  [[ -n $got && -s $OUT/plays.tsv ]] && log "$(lvl "$OUT" | tee -a "$OUT/session.txt")"
  # As found, read twice (a recording kept on the lamp for want of a whole copy shows here as its folder).
  local f1 f2; f1=$(on "$FOUND"); sleep 2; f2=$(on "$FOUND")
  [[ $f1 == "$F0" && $f2 == "$F0" ]] && log "as found, read twice: $f2" || log "NOT AS FOUND: found '$F0', then '$f1', '$f2'"
  log "verdict: ${VERDICT:-done}; recording $([[ -n $got ]] && echo "on the Mac" || echo "kept on the lamp"); lamp min $(( ($(date +%s) - T0 + 30) / 60 ))"
  loan "ended: ${VERDICT:-done}; put-back $res; loan ended"
  [[ -n $QUIET_OWED ]] && post "Sixth: QUIET $LAMPN $(date +%H:%M) (GMT+7): the heylamp-7 recording ended (${VERDICT:-done}); lamp-name started again ($res)."
  sed -i '' '/^nocargo sixth kit-heylamp7rec/d' "$HOME/seventh-watch/cargo-want"; }
trap finish EXIT; trap 'VERDICT="${VERDICT:-STOPPED: TERM}"; exit 143' TERM; trap 'VERDICT="${VERDICT:-STOPPED: INT}"; exit 130' INT; trap 'VERDICT="${VERDICT:-STOPPED: HUP}"; exit 129' HUP
grep -q '^nocargo sixth kit-heylamp7rec' "$HOME/seventh-watch/cargo-want" || { CW=$HOME/seventh-watch/cargo-want; { echo "nocargo sixth kit-heylamp7rec SOUND (Leo's night, $(date +%H:%M) to its end)"; cat "$CW"; } >"$CW.new" && mv "$CW.new" "$CW"; }
DEADS=$(( END_S - 120 - $(date +%s) ))
on "echo $(base64 <"$OUT/putback.sh" | tr -d '\n') | base64 -d > $BACK && chmod 700 $BACK && systemd-run -q --unit $DEAD --on-active=${DEADS}s /bin/bash $BACK deadman" >/dev/null || { VERDICT="STOPPED: the dead-man not armed"; exit 1; }
post "Sixth: PLAYING on $LAMPN $(date +%H:%M) (GMT+7), heylamp-7's recording for the First builder (#8907, about 2 h 52 min): lamp-name stopped (the lamp answers nothing), lamp-dbda's 32 blocks of 3,200 clips played from the Mac speaker at $VOL (afplay -v 1.0 / 0.5), mic2/audio recorded for the whole session. Speaker: $SPEAKER_NOTE. Nothing else on 52e6 until it ends. Hard end $HARD_END; a lamp-side dead-man starts lamp-name again at $HARD_END - 2 min." && QUIET_OWED=1 || { VERDICT="STOPPED: PLAYING not posted"; exit 1; }
loan "heylamp-7 recording, lamp-name stopped, recorder in $R (dead-man $DEAD), Mac clips"
on "systemctl stop lamp-name" || { VERDICT="STOPPED: lamp-name not stopped"; exit 1; }
[[ $(on 'systemctl is-active lamp-name') != active ]] || { VERDICT="STOPPED: lamp-name still active"; exit 1; }
on "mkdir -p ${DROP%/*} && printf '[Service]\\nEnvironment=LAMP_SECOND_NAME_CARRIES=off\\nEnvironment=LAMP_CALL_TAKES_NEXT_LINE=off\\n' >$DROP && systemctl daemon-reload && systemctl restart lamp-voice" >/dev/null || { VERDICT="STOPPED: lamp-voice's drop-in"; exit 1; }
VENV=$(on "for i in \$(seq 1 30); do systemctl is-active -q lamp-voice && ls $TOPIC/pubs/ 2>/dev/null | grep -q . && break; sleep 1; done; v=\$(systemctl show -p MainPID --value lamp-voice); tr '\\0' '\\n' </proc/\$v/environ | grep -E '^LAMP_(SECOND_NAME_CARRIES|CALL_TAKES_NEXT_LINE)=' | sort | tr '\\n' ' '")
log "lamp-voice restarted with the drop-in: $VENV"
[[ $VENV == "LAMP_CALL_TAKES_NEXT_LINE=off LAMP_SECOND_NAME_CARRIES=off " ]] || { VERDICT="STOPPED: lamp-voice's switches not off"; exit 1; }
sleep 5
rec_put >/dev/null && [[ $(rec rec) == 1 ]] || { VERDICT="STOPPED: the recorder did not bind"; exit 1; }
[[ $(on "for i in \$(seq 1 30); do [ \$(wc -l <$R/rec.seq 2>/dev/null || echo 0) -ge 100 ] && echo 1 && break; sleep 1; done") == 1 ]] || { VERDICT="STOPPED: the recorder gets no 100 blocks in 30 s"; exit 1; }
osascript -e "set volume output volume $VOL"
: >"$OUT/person.txt"
printf 'block\tlevel\tlamp_mono_ns_before\tmac_wall_ns_before\tmac_wall_ns_after\tssh_ms\tspeaker\n' >"$OUT/plays.tsv"
{ echo "Mac output volume: $VOL"; echo "speaker: $SPEAKER_NOTE"; echo "lamp: $LAMPN build $G_SEQ"; echo "kit: $(shasum -a 256 "$ME" | cut -c1-12)"; } >"$OUT/session.txt"
for b in $(seq -f %03g 0 31); do
  lv=$(level_of "$b"); [[ -n $lv ]] || { VERDICT="STOPPED: no level for block $b"; exit 1; }
  for try in 1 2 3 4; do
    (( try < 4 )) || { VERDICT="STOPPED: block $b answered 3 times"; exit 1; }
    [[ $(alive rec) == 1 ]] || { VERDICT="STOPPED: the recorder is gone before block $b"; exit 1; }
    m0=$(macns); lm=$(on 'python3 -c "import time; print(time.monotonic_ns())"'); m1=$(macns); ls=$(on 'date +%s')
    [[ $(osascript -e "output volume of (get volume settings)") == "$VOL" ]] || osascript -e "set volume output volume $VOL"
    afplay -v "$lv" "$BLOCKS/block-$b.wav" & AP=$!
    cut=
    while kill -0 "$AP" 2>/dev/null; do
      sleep 2
      n=$(on "journalctl -u lamp-voice --since @$ls --no-pager -o cat | grep -cE '$ANS'; true")
      (( ${n:-0} > 0 )) && { kill "$AP" 2>/dev/null; cut=1; break; }
    done
    wait "$AP"; rc=$?; AP=; m2=$(macns)
    [[ -n $cut || $rc == 0 ]] || { VERDICT="STOPPED: afplay block $b"; exit 1; }
    sleep 3; sp=$(on "journalctl -u lamp-voice --since @$ls --no-pager -o cat | grep -cE '$ANS'; true")
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$b" "$lv" "$lm" "$m1" "$m2" "$(( (m1 - m0) / 1000000 ))" "$([[ ${sp:-0} == 0 ]] && echo no || echo "yes ($sp)${cut:+, stopped, played again}")" >>"$OUT/plays.tsv"
    log "block $b try $try at $lv: $(( (m2 - m1) / 1000000000 )) s, the lamp's answer lines ${sp:-?}${cut:+ (stopped)}"
    [[ ${sp:-0} == 0 ]] && break
    w=0; until (( w >= 40 )) && [[ $(on "journalctl -u lamp-voice --since -40s --no-pager -o cat | grep -cE '$ANS'; true") == 0 ]]; do
      sleep 5; w=$(( w + 5 )); (( w < 600 )) || { VERDICT="STOPPED: no 40 s of quiet after block $b"; exit 1; }; done
  done
done
sleep 3; VERDICT="played: 32 blocks; tries with the lamp's answer lines, played again: $(awk -F'\t' 'NR>1 && $7 != "no"' "$OUT/plays.tsv" | wc -l | tr -d ' ')"
exit 0
