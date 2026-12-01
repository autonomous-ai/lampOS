#!/bin/bash
# Mac (bash 3.2). The Hermes gateway cutover kit for lamp-ee17 (lampOS/crates/update/src/hermes_install/cutover.rs,
# branch twelve/hermes-cutover on #9045): a Hermes pin bump, as the lamp sees one, while Hermes is the lamp's agent and
# its gateway runs; then whether lamp-update-harness staged and verified the new Hermes while the gateway served,
# stopped it only for the swap, issued its start within 5 s of the stop, kept OpenClaw's gateway down and kept the keeper from starting
# it in the gap. README.md beside this file has the whole story.
#
#   KIT_ENV=<env file> KIT_LL=<lamp-lock> ./run.sh [step ...]     KIT_DRY=1 DRY_SCENARIO=pass|keeper|openclaw|slow: the mock
# Steps (default all, in order): lock precheck save seed bump watch check proof putback release.
# seed/proof (#9155's P2): a marker in the old tree's tools/ and installs/ before the bump; after the swap the markers
# are gone, PM's environments were made after the seed (the staged ones) and the gateway's processes map them.
#
# The trigger (bump): the checkout's .git/HEAD, as lampos, set to another commit (its parent, else a fixed made-up one),
# so hermes_install::head() differs from the pin: present() is false, the next serve round asks Hermes's install
# (hermes-ask.json) and starts lamp-update-harness.service, and steps() finds aside_needed() true (head != COMMIT), so
# the pinned Hermes is installed anew into /var/lib/lampos-hermes.new and verified there, then the cutover stops the
# gateway, swaps the folders and starts it. TRIGGER=round
# (default) waits for serve's own next round (every 900 s); TRIGGER=restart restarts lamp-update.service once, whose
# serve runs a round at its start. The one file changed is HEAD; putback writes the saved bytes back when it is still
# the kit's (a failed install put the old Hermes back), and finds the pin there after a good install (a new checkout).
#
# sudo: the password goes on stdin to `sudo -S -p ''` alone, the body as an argument (sh -c '<body>'), stdin then closed.
set -u
K=$(cd "$(dirname "$0")" && pwd); L=$K/logs
STEPS_ALL="lock precheck save seed bump watch check proof putback release"
_WHO=${LOCK_WHO:-}; _SES=${LOCK_SESSION:-}; _LL=${KIT_LL:-}
KIT_ENV=${KIT_ENV:-}; [ -n "$KIT_ENV" ] && [ -f "$KIT_ENV" ] && . "$KIT_ENV"
LAMP=${LAMP:-lamp-ee17}; LAMP_USER=${LAMP_USER:-orangepi}
LL=${_LL:-${KIT_LL:-}}; LOCK_WHO=${_WHO:-twelve}; LOCK_SESSION=${_SES:-hermes-cutover-ee17}
KIT_DRY=${KIT_DRY:-0}; [ "$KIT_DRY" = 0 ] || KIT_DRY=1
TRIGGER=${TRIGGER:-round}; ROUND_WAIT=${ROUND_WAIT:-960}; WATCH_MAX=${WATCH_MAX:-900}; POLL_S=${POLL_S:-5}
mkdir -p "$L"
T(){ echo "$(/bin/date '+%T') $*" | tee -a "$L/times.log"; }
q(){ printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

# ---- the mock (KIT_DRY=1): ssh runs the command here, under mock/bin (sudo, runuser, systemctl, journalctl, curl,
# git stand-ins) with R the fake root; each poll advances the scenario's tick (mock/<scenario>/states.tsv), whose row
# is laid on the fake root, and journalctl hands out mock/<scenario>/journal.jsonl's lines up to that tick.
if [ "$KIT_DRY" = 1 ]; then
  DRY_SCENARIO=${DRY_SCENARIO:-pass}; MOCK=$K/mock; MS=$L/mock-state
  [ -d "$MOCK/$DRY_SCENARIO" ] || { echo "no mock scenario $DRY_SCENARIO"; exit 2; }
  case " $* " in "  "|*" lock "*) rm -rf "$MS"; "$MOCK/setup.sh" "$MOCK/$DRY_SCENARIO" "$MS" || exit 2;; esac
  dryssh(){ local cmd; eval "cmd=\${$#}"; echo "DRY ssh ${cmd%%sh -c*}..." >> "$L/dry-calls.log"
    case "$cmd" in *"# KIT poll"*) "$MOCK/tick.sh" "$MS";; esac
    env PATH="$MOCK/bin:$PATH" R="$MS/root" MOCK_STATE="$MS" sh -c "$cmd"; }
  drylock(){ echo "DRY lamp-lock $*" >> "$L/dry-calls.log"; return 0; }
  SSH=dryssh; LL=drylock; LAMP_HOST=dry.invalid; LAMP_SUDO_PASS=dry; POLL_S=0
else
  [ -n "${LAMP_HOST:-}" ] || { echo "LAMP_HOST is not set (KIT_ENV=$KIT_ENV)"; exit 2; }
  [ -n "${LAMP_SUDO_PASS:-}" ] || { echo "LAMP_SUDO_PASS is not set (KIT_ENV=$KIT_ENV)"; exit 2; }
  [ -n "$LL" ] || { echo "no KIT_LL (the lamp-lock script): no lamp step without the lock"; exit 2; }
  SSH="ssh -o StrictHostKeyChecking=accept-new -o ConnectTimeout=15 -o ServerAliveInterval=10 -o ServerAliveCountMax=3"
fi
H=$LAMP_USER@$LAMP_HOST

# ---- the lock (the websearch-ee17 kit's LOCKGATE, RENEW and renew loop)
LOCKGATE(){ local now last
  grep -q '^LOCK TAKEN' "$L/lock.txt" 2>/dev/null && [ ! -f "$L/RELEASED" ] || { echo "LOCKGATE: no LOCK TAKEN (or released): no lamp step" >&2; return 1; }
  now=$(/bin/date +%s); last=$(cat "$L/.lockok" 2>/dev/null || echo 0)
  [ $(( now - ${last:-0} )) -lt 30 ] 2>/dev/null && return 0
  $LL $LAMP renew $LOCK_WHO $LOCK_SESSION >/dev/null 2>&1 || { rm -f "$L/.lockok"; echo "LOCKGATE: renew refused: no lamp step" >&2; return 1; }
  echo "$now" > "$L/.lockok"; }
RENEW(){ $LL $LAMP renew $LOCK_WHO $LOCK_SESSION >/dev/null 2>&1 || { rm -f "$L/.lockok"; T "LOCK: not ours ($LAMP $LOCK_WHO $LOCK_SESSION): stop, no ssh"; return 1; }
  /bin/date +%s > "$L/.lockok"; }
SSHR(){ LOCKGATE || return 1; $SSH "$@"; }
# ROOT <body> [arg ...]: the body as root, as an argument; sudo's password the only thing on stdin.
ROOT(){ local body=$1 cmd a; shift; cmd="sudo -S -p '' sh -c $(q "exec </dev/null
$body") kit"; for a in "$@"; do cmd="$cmd $(q "$a")"; done
  printf '%s\n' "$LAMP_SUDO_PASS" | SSHR "$H" "$cmd"; }
released(){ [ -f "$L/RELEASED" ]; }
bumped(){ [ -f "$L/bumped" ]; }
putback_ok(){ grep -q '^PUTBACK OK' "$L/putback.txt" 2>/dev/null; }
RELEASE(){ released && return 0
  # Under an outer kit that holds the same lock (KIT_OUTER_LOCK=1), the lock is the outer kit's to release.
  if [ "${KIT_OUTER_LOCK:-0}" = 1 ]; then T "lock kept for the outer kit (KIT_OUTER_LOCK)"; touch "$L/RELEASED"; return 0; fi
  if bumped && ! putback_ok; then T "WARN: HEAD was bumped and no PUTBACK OK: the lock is kept (./run.sh putback release)"; return 1; fi
  touch "$L/RELEASED"; local p; p=$(cat "$L/renew.pid" 2>/dev/null); [ -n "$p" ] && kill "$p" 2>/dev/null; rm -f "$L/renew.pid"
  grep -q '^LOCK TAKEN' "$L/lock.txt" 2>/dev/null || return 0
  $LL $LAMP release $LOCK_WHO $LOCK_SESSION && T "LOCK RELEASED" || T "WARN: release refused: check $LAMP's lock by hand"; }
GUARD(){ if bumped && ! putback_ok && ! released; then T "exit with HEAD bumped and no PUTBACK OK: putback now"
    if RENEW; then ( step_putback ); else T "WARN: lock lost: run ./run.sh putback release once it is ours again"; fi; fi
  RELEASE; return 0; }
trap 'rc=$?; trap - EXIT; trap "" INT TERM; GUARD; exit $rc' EXIT; trap 'exit 130' INT TERM

# ---- lamp bodies (sh, as root; R is the fake root in the mock, empty on a lamp)
read -r -d '' COMMON <<'EOF'
R=${R:-}; P=$R/var/lib/lampos-hermes; CK=$P/.hermes/hermes-agent; RD=$R/var/lib/lampos-update
st(){ s=$(systemctl show -p ActiveState --value -- "$1" 2>/dev/null); echo "${s:-unread}"; }
rec(){ python3 -I -c 'import json,sys
try: j=json.load(open(sys.argv[1])); print(j.get("install","?"), j.get("error") or "-", j.get("commit") or "-")
except Exception: print("none - -")' "$1"; }
EOF
read -r -d '' PRE_BODY <<'EOF'
echo "PRE default $(python3 -I -c 'import json,os,socket,sys
p=sys.argv[1]
try:
    if os.path.isfile(p):  # the kit mock only: on a lamp this is lamp-tasks socket
        r=open(p).read()
    else:
        s=socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(p)
        s.sendall(b"{\"op\":\"app_engine_default_state\"}\n"); r=s.makefile().readline()
    j=json.loads(r); print((j.get("default") or "none") if j.get("ok") is True else "refused")
except Exception:
    # The app route takes only lamp-cloud (lampos in its cgroup): from here the lamp engine is read from
    # request.sock targets instead (the lamp alias), the agent the lamp runs now.
    try:
        q=os.path.join(os.path.dirname(p),"request.sock")
        s=socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(q)
        s.sendall(b"{\"op\":\"targets\"}\n"); j=json.loads(s.makefile().readline())
        e=[t.get("engine") for t in j.get("targets") or [] if isinstance(t,dict) and t.get("alias")=="lamp"]
        print(e[0] if e and e[0] else "unread")
    except Exception: print("unread")' "$R/run/lampos-tasks/app.sock")"
echo "PRE gw $(st lamp-hermes-gateway.service)"
echo "PRE oc $(st lamp-openclaw-gateway.service)"
echo "PRE oneshot $(st lamp-update-harness.service)"
echo "PRE tasks $(st lamp-tasks.service)"
pid=$(systemctl show -p MainPID --value -- lamp-update.service 2>/dev/null)
for b in "$R/opt/lampOS/update/current/lamp-update" "$R/proc/${pid:-0}/exe"; do
  n=$(grep -c -a -F ' and verified: ' "$b" 2>/dev/null); echo "PRE bin ${n:-0} $b"; done
echo "PRE head $(cat "$CK/.git/HEAD" 2>/dev/null | head -1)"
echo "PRE rec $(rec "$RD/hermes-install.json")"
echo "PRE ocrec $(rec "$RD/openclaw-install.json")"
echo "PRE ask $([ -e "$RD/hermes-ask.json" ] && echo yes || echo no)"
echo "PRE old $([ -e "$R/var/lib/lampos-hermes.old" ] && echo yes || echo no)"
echo "PRE new $([ -e "$R/var/lib/lampos-hermes.new" ] && echo yes || echo no)"
echo "PRE harness $([ -e "$R/usr/local/bin/harness" ] && echo yes || echo no)"
echo "PRE free_kb $(df -Pk "$R/var/lib" | awk 'NR==2{print $4}')"
echo "PRE avail_kb $(awk '/^MemAvailable:/{print $2}' "$R/proc/meminfo")"
EOF
read -r -d '' SAVE_BODY <<'EOF'
echo "SAVE head $(cat "$CK/.git/HEAD" 2>/dev/null | head -1)"
echo "SAVE pin $(rec "$RD/hermes-install.json" | awk '{print $3}')"
echo "SAVE old $([ -e "$R/var/lib/lampos-hermes.old" ] && echo yes || echo no)"
echo "SAVE owner $(stat -c %U:%G "$CK/.git/HEAD" 2>/dev/null || stat -f %Su:%Sg "$CK/.git/HEAD")"
echo "SAVE parent $(runuser -u lampos -- git -C "$CK" rev-parse --verify -q 'HEAD^' 2>/dev/null)"
echo "SAVE cursor $(journalctl -n 1 --show-cursor -o cat --no-pager 2>/dev/null | sed -n 's/^-- cursor: //p')"
EOF
# HEADSET <value> <expect>: HEAD written as lampos (a temp file, then a rename), only while it holds <expect>.
read -r -d '' HEADSET_BODY <<'EOF'
cur=$(cat "$CK/.git/HEAD" 2>/dev/null | head -1)
[ "$cur" = "$2" ] || { echo "HEADSET REFUSED: HEAD is '$cur', not '$2'"; exit 3; }
runuser -u lampos -- sh -c 'printf "%s\n" "$1" > "$2/HEAD.kit" && mv -f "$2/HEAD.kit" "$2/HEAD"' kit "$1" "$CK/.git" || { echo "HEADSET FAILED"; exit 3; }
echo "HEADSET $(cat "$CK/.git/HEAD" | head -1)"
EOF
read -r -d '' RESTART_BODY <<'EOF'
systemctl restart lamp-update.service && echo "RESTARTED lamp-update.service: its serve runs a round at its start"
EOF
# POLL <cursor>: the record, the ask, the three units, then the journal after <cursor> (JSON, with its new cursor).
read -r -d '' POLL_BODY <<'EOF'
# KIT poll
echo "POLL rec $(rec "$RD/hermes-install.json") ask $([ -e "$RD/hermes-ask.json" ] && echo yes || echo no) gw $(st lamp-hermes-gateway.service) oc $(st lamp-openclaw-gateway.service) oneshot $(st lamp-update-harness.service)"
journalctl --after-cursor "$1" -u lamp-update-harness -u lamp-hermes-gateway -u lamp-update -u lamp-openclaw-gateway -o json --no-pager --show-cursor 2>/dev/null
EOF
read -r -d '' FINAL_BODY <<'EOF'
echo "FINAL gw $(st lamp-hermes-gateway.service)"
echo "FINAL oc $(st lamp-openclaw-gateway.service)"
echo "FINAL health $(curl -s -o /dev/null -m 5 -w '%{http_code}' http://127.0.0.1:8642/health 2>/dev/null || echo none)"
echo "FINAL old $([ -e "$R/var/lib/lampos-hermes.old" ] && echo yes || echo no)"
echo "FINAL head $(cat "$CK/.git/HEAD" 2>/dev/null | head -1)"
echo "FINAL rec $(rec "$RD/hermes-install.json")"
echo "FINAL ask $([ -e "$RD/hermes-ask.json" ] && echo yes || echo no)"
EOF
read -r -d '' SEED_BODY <<'EOF'
H=$P/.hermes; n=0
for d in tools installs; do [ -d "$H/$d" ] && [ ! -L "$H/$d" ] && : > "$H/$d/.row-old-pin" && n=$((n+1)); done
echo "SEED at $(date +%s) markers $n"
for e in "$H"/installs/*/environments/*; do [ -d "$e" ] && echo "SEED env $(stat -c %Y "$e") ${e#$H/}"; done
EOF
read -r -d '' PROOF_BODY <<'EOF'
H=$P/.hermes
for d in tools installs; do echo "PROOF marker $d $([ -e "$H/$d/.row-old-pin" ] && echo present || echo gone)"; done
for e in "$H"/installs/*/environments/*; do [ -d "$e" ] && echo "PROOF env $(stat -c %Y "$e") ${e#$H/}"; done
cg=$(systemctl show -p ControlGroup --value -- lamp-hermes-gateway.service 2>/dev/null)
for p in $(cat "/sys/fs/cgroup$cg/cgroup.procs" 2>/dev/null); do
  x=$(readlink "/proc/$p/exe" 2>/dev/null); case "$x" in *python*) ;; *) continue;; esac
  echo "PROOF proc $p exe $x"
  grep -o '[^ ]*/installs/[^/]*/environments/[^/]*' "/proc/$p/maps" 2>/dev/null | sort -u | sed "s/^/PROOF maps $p /"
done
echo "PROOF gw $(st lamp-hermes-gateway.service)"
EOF
read -r -d '' BUSY_BODY <<'EOF'
r=$(rec "$RD/hermes-install.json" | awk '{print $1}'); o=$(st lamp-update-harness.service)
if [ -e "$RD/hermes-ask.json" ] || [ "$r" = installing ] || [ "$o" = active ] || [ "$o" = activating ]; then
  echo "BUSY rec=$r oneshot=$o ask=$([ -e "$RD/hermes-ask.json" ] && echo yes || echo no)"; else echo "IDLE rec=$r oneshot=$o"; fi
echo "STATE old $([ -e "$R/var/lib/lampos-hermes.old" ] && echo yes || echo no) place $([ -d "$P" ] && echo dir || echo none) head $(cat "$CK/.git/HEAD" 2>/dev/null | head -1) gw $(st lamp-hermes-gateway.service)"
EOF
val(){ sed -n "s/^$1 //p" "$2" | head -1; }

# ---- the steps
step_lock(){ rm -f "$L/.lockok" "$L/RELEASED"
  $LL $LAMP try $LOCK_WHO $LOCK_SESSION "Hermes gateway cutover kit" > "$L/lock.try.txt" 2>&1; local rc=$?
  if [ $rc != 0 ]; then T "LOCK NOT TAKEN (try exit $rc): no ssh. $(tail -2 "$L/lock.try.txt")"; touch "$L/RELEASED"; exit 1; fi
  echo "LOCK TAKEN $(/bin/date +%T)" > "$L/lock.txt"
  ( while [ ! -f "$L/RELEASED" ]; do
      $LL $LAMP renew $LOCK_WHO $LOCK_SESSION >/dev/null 2>&1 && echo "$(/bin/date +%T) renewed" >> "$L/renew.log" || echo "$(/bin/date +%T) RENEW FAILED" >> "$L/renew.log"
      sleep 60; done ) >/dev/null 2>&1 &
  echo $! > "$L/renew.pid"; T "LOCK TAKEN; renew loop pid $(cat "$L/renew.pid")"; /bin/date +%s > "$L/.lockok"; }
step_precheck(){ local f=$L/precheck.txt why= v i
  # lamp-tasks' app socket may be busy right after a played task: the default is read again, up to 4 times.
  for i in 1 2 3 4; do ROOT "$COMMON
$PRE_BODY" > "$f" 2>&1; [ "$(val "PRE default" "$f")" != unread ] && break; [ $i = 4 ] || { T "precheck: the default unread, again in 15 s"; sleep 15; }; done
  sed 's/^/  /' "$f"
  v=$(val "PRE default" "$f"); [ "$v" = hermes ] || why="$why the default agent is '${v:-unread}', not hermes;"
  v=$(val "PRE gw" "$f"); [ "$v" = active ] || why="$why lamp-hermes-gateway is '$v', not active;"
  v=$(val "PRE oc" "$f"); case "$v" in inactive|failed) ;; *) why="$why lamp-openclaw-gateway is '$v', not inactive;";; esac
  v=$(val "PRE tasks" "$f"); [ "$v" = active ] || why="$why lamp-tasks is '$v', not active (no merge to wait for);"
  v=$(val "PRE oneshot" "$f"); case "$v" in inactive|failed) ;; *) why="$why lamp-update-harness is '$v' (a one-shot under way);";; esac
  grep '^PRE bin ' "$f" | awk '$3 < 1 {exit 1}' || why="$why a lamp-update without the staged cutover's text (\"and verified\");"
  [ "$(grep -c '^PRE bin ' "$f")" = 2 ] || why="$why the binaries unread;"
  set -- $(val "PRE rec" "$f"); [ "${1:-}" = installed ] || why="$why hermes-install.json says '${1:-none}', not installed;"
  [ -n "${3:-}" ] && [ "${3:-}" = "$(val "PRE head" "$f")" ] || why="$why HEAD '$(val "PRE head" "$f")' is not the recorded pin '${3:-}';"
  set -- $(val "PRE ocrec" "$f"); [ "${1:-}" != installing ] || why="$why OpenClaw's install is under way;"
  [ "$(val "PRE ask" "$f")" = no ] || why="$why a hermes-ask.json is there already;"
  [ "$(val "PRE old" "$f")" = no ] || why="$why /var/lib/lampos-hermes.old is there already;"
  [ "$(val "PRE new" "$f")" = no ] || why="$why /var/lib/lampos-hermes.new is there already;"
  [ "$(val "PRE harness" "$f")" = yes ] || why="$why no Harness (the round would not start the one-shot);"
  v=$(val "PRE free_kb" "$f"); [ "${v:-0}" -ge 4194304 ] 2>/dev/null || why="$why ${v:-?} KiB free in /var/lib, under the 4 GiB the install needs;"
  v=$(val "PRE avail_kb" "$f"); [ "${v:-0}" -ge 1048576 ] 2>/dev/null || why="$why ${v:-?} KiB MemAvailable, under the 1 GiB it needs;"
  if [ -n "$why" ]; then echo "VERDICT VOID: precheck:$why nothing changed" | tee "$L/verdict.txt"; RELEASE; exit 0; fi
  T "precheck OK"; }
step_save(){ local f=$L/saved.txt
  ROOT "$COMMON
$SAVE_BODY" > "$f" 2>&1; sed 's/^/  /' "$f"
  [ -n "$(val "SAVE head" "$f")" ] && [ -n "$(val "SAVE cursor" "$f")" ] || { T "STOP: HEAD or the journal cursor unread (logs/saved.txt)"; exit 1; }
  [ "$(val "SAVE head" "$f")" = "$(val "SAVE pin" "$f")" ] || { T "STOP: HEAD is not the pin"; exit 1; }
  val "SAVE cursor" "$f" > "$L/cursor"; T "saved: HEAD $(val "SAVE head" "$f"), .old $(val "SAVE old" "$f"), owner $(val "SAVE owner" "$f")"; }
step_bump(){ local f=$L/saved.txt head new
  head=$(val "SAVE head" "$f"); [ -n "$head" ] || { T "STOP: nothing saved (save first)"; exit 1; }
  new=$(val "SAVE parent" "$f"); case "$new" in ????????????????????????????????????????) ;; *) new=0123456789abcdef0123456789abcdef01234567;; esac
  [ "$new" != "$head" ] || { T "STOP: no other commit to bump to"; exit 1; }
  echo "$new" > "$L/bumped.head"; touch "$L/bumped"   # before the body: a body cut midway is still put back
  ROOT "$COMMON
$HEADSET_BODY" "$new" "$head" > "$L/bump.txt" 2>&1; cat "$L/bump.txt"
  grep -q "^HEADSET $new" "$L/bump.txt" || { T "STOP at bump (logs/bump.txt)"; exit 3; }
  T "BUMP: HEAD $head -> $new: present() false, aside_needed() true"
  case "$TRIGGER" in
    round) T "TRIGGER round: serve's next round asks the install (up to ${ROUND_WAIT}s)";;
    restart) ROOT "$RESTART_BODY" | tee -a "$L/bump.txt"; T "TRIGGER restart";;
    *) T "STOP: TRIGGER is round or restart"; exit 2;;
  esac; }
POLL(){ local out cur; cur=$(cat "$L/cursor")
  out=$(ROOT "$COMMON
$POLL_BODY" "$cur") || return 1
  printf '%s\n' "$out" | grep '^{' >> "$L/journal.jsonl"
  printf '%s\n' "$out" | sed -n 's/^-- cursor: //p' | tail -1 | grep . > "$L/cursor.new" && mv "$L/cursor.new" "$L/cursor"
  printf '%s\n' "$out" | grep '^POLL ' | sed "s/^POLL /$(/bin/date +%s) /" | tee -a "$L/samples.txt" | tail -1; }
# watch: until the round asks (ROUND_WAIT), then until the record leaves installing (WATCH_MAX); then on until the
# ask is gone and the one-shot ended: the record says installed inside steps(), before the cutover's start.
step_watch(){ local t0 t1= now s rec ask oneshot phase=asked
  [ -s "$L/cursor" ] || { T "STOP: no journal cursor (save first)"; exit 1; }
  t0=$(/bin/date +%s)
  while :; do RENEW || exit 1; s=$(POLL) || { T "WARN: a poll failed"; sleep 5; continue; }
    now=$(/bin/date +%s); set -- $s; rec=$3 ask=$7 oneshot=${13}
    echo "  +$((now - t0))s $phase: rec $rec ask $ask gw $9 oc ${11} oneshot $oneshot"
    case $phase in
      asked) if [ "$rec" = installing ] || [ "$ask" = yes ]; then phase=install; t1=$now; T "the round asked Hermes's install"
             elif [ $((now - t0)) -ge "$ROUND_WAIT" ]; then echo "VERDICT VOID: no round asked Hermes's install in ${ROUND_WAIT}s" | tee "$L/verdict.txt"; return 0; fi;;
      install) if [ "$rec" != installing ] && [ "$ask" = no ] && [ "$oneshot" != active ] && [ "$oneshot" != activating ]; then
               T "the install ended: $rec after $((now - t1))s"; POLL >/dev/null; break
             elif [ $((now - t1)) -ge "$WATCH_MAX" ]; then echo "VERDICT INCOMPLETE: still installing after ${WATCH_MAX}s (./run.sh watch check putback release)" | tee "$L/verdict.txt"; return 0; fi;;
    esac; sleep "$POLL_S"; done; }
step_check(){ [ -s "$L/samples.txt" ] || { T "STOP: no samples (watch first)"; exit 1; }
  grep -q '^VERDICT \(VOID\|INCOMPLETE\)' "$L/verdict.txt" 2>/dev/null && { cat "$L/verdict.txt"; return 0; }
  ROOT "$COMMON
$FINAL_BODY" > "$L/final.txt" 2>&1; sed 's/^/  /' "$L/final.txt"
  python3 -I "$K/check.py" "$L/journal.jsonl" "$L/samples.txt" "$L/final.txt" | tee "$L/verdict.txt"; }
step_seed(){ ROOT "$COMMON
$SEED_BODY" > "$L/seed.txt" 2>&1; sed 's/^/  /' "$L/seed.txt"
  grep -q '^SEED at ' "$L/seed.txt" || { T "STOP: no seed (logs/seed.txt)"; exit 1; }; }
step_proof(){ local at f=$L/proof.txt
  ROOT "$COMMON
$PROOF_BODY" > "$f" 2>&1; sed 's/^/  /' "$f"
  at=$(sed -n 's/^SEED at \([0-9]*\).*/\1/p' "$L/seed.txt" 2>/dev/null)
  [ -n "$at" ] || { echo "PROOF VOID: no seed time" | tee -a "$L/verdict.txt"; return 0; }
  if grep -q '^PROOF marker .* present' "$f"; then echo "PROOF FAIL: the old pin's tools/ or installs/ is in place" | tee -a "$L/verdict.txt"
  elif ! awk -v at="$at" '$2=="env" && $3>at {n++} $2=="env" && $3<=at {o++} END {exit !(n>0 && o==0)}' "$f"; then
    echo "PROOF FAIL: an environment in place is not newer than the seed (not the staged one)" | tee -a "$L/verdict.txt"
  elif ! grep -q '^PROOF maps ' "$f"; then echo "PROOF FAIL: no gateway process maps an environment" | tee -a "$L/verdict.txt"
  else echo "PROOF PASS: markers gone, every environment made after the seed ($at), the gateway maps $(grep '^PROOF maps ' "$f" | awk '{print $4}' | sort -u | tr '\n' ' ')" | tee -a "$L/verdict.txt"; fi; }
step_putback(){ local f=$L/saved.txt head new b i
  bumped || { T "putback: HEAD not bumped by this run"; return 0; }
  head=$(val "SAVE head" "$f"); new=$(cat "$L/bumped.head")
  for i in 1 2 3 4 5 6; do b=$(ROOT "$COMMON
$BUSY_BODY"); echo "$b" | sed 's/^/  /'; echo "$b" | grep -q '^IDLE' && break
    [ $i = 6 ] && { echo "PUTBACK WAIT: an install is under way: nothing touched (./run.sh putback release later)" | tee "$L/putback.txt"; exit 1; }
    RENEW || exit 1; sleep $((POLL_S * 6)); done
  set -- $(echo "$b" | grep '^STATE'); # STATE old X place Y head Z gw W
  if [ "$3" = yes ]; then echo "PUTBACK NOT OK: /var/lib/lampos-hermes.old is there (a failed install kept it aside): put back by hand" | tee "$L/putback.txt"; exit 1; fi
  if [ "$7" = "$new" ]; then ROOT "$COMMON
$HEADSET_BODY" "$head" "$new" | tee "$L/putback.run.txt"
    grep -q "^HEADSET $head" "$L/putback.run.txt" || { echo "PUTBACK NOT OK: HEAD not written back" | tee "$L/putback.txt"; exit 1; }
  elif [ "$7" != "$head" ]; then echo "PUTBACK NOT OK: HEAD is '$7', neither the saved '$head' nor the kit's '$new'" | tee "$L/putback.txt"; exit 1; fi
  for i in 1 2 3 4 5 6 7; do b=$(ROOT "$COMMON
$BUSY_BODY" | grep '^STATE'); set -- $b; [ "$9" = active ] && break; [ $i = 7 ] && break; sleep $((POLL_S * 2)); done
  if [ "$9" = active ]; then echo "PUTBACK OK: HEAD $7 (the pin), no .old, lamp-hermes-gateway active" | tee "$L/putback.txt"
  else echo "PUTBACK NOT OK: HEAD $7, lamp-hermes-gateway '$9' a minute on (the keeper starts it every 10 s)" | tee "$L/putback.txt"; exit 1; fi
  rm -f "$L/bumped"; }
step_release(){ RELEASE || exit 1; }

STEPS=${*:-$STEPS_ALL}
case " $STEPS " in *" lock "*) rm -f "$L"/{times.log,dry-calls.log,verdict.txt,precheck.txt,saved.txt,seed.txt,proof.txt,bump.txt,bumped.head,cursor,journal.jsonl,samples.txt,final.txt,putback.txt,putback.run.txt,renew.log};; esac
for st in $STEPS; do
  case " $STEPS_ALL " in *" $st "*) ;; *) echo "no step '$st' (steps: $STEPS_ALL)"; exit 2;; esac
  [ "$st" = lock ] && bumped && { T "REFUSED: an earlier run's HEAD bump may be on the lamp (logs/bumped): ./run.sh putback release first"; exit 1; }
  [ "$st" = lock ] || [ "$st" = release ] || RENEW || exit 1
  T "step $st"; "step_$st"
done
[ -f "$L/verdict.txt" ] && grep '^VERDICT' "$L/verdict.txt" | tail -1
