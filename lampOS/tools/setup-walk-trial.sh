#!/usr/bin/env bash
# Operator-only, local Linux trial. Never contacts a lamp or installs a unit.
set -euo pipefail
umask 077
export LC_ALL=C

fail() { printf 'setup-walk-trial: %s\n' "$*" >&2; exit 1; }
usage() {
  printf '%s\n' 'usage: setup-walk-trial.sh apply --bundle ABS --state NEW_ABS' \
    '       setup-walk-trial.sh restore --state ABS' >&2
  exit 2
}
[[ $# -gt 0 ]] || usage
ACTION=$1; shift
STATE= BUNDLE=
while [[ $# -gt 0 ]]; do
  case $1 in
    --state) [[ $# -ge 2 && -z $STATE ]] || usage; STATE=$2; shift 2 ;;
    --bundle) [[ $# -ge 2 && -z $BUNDLE ]] || usage; BUNDLE=$2; shift 2 ;;
    *) usage ;;
  esac
done
[[ $ACTION == apply || $ACTION == restore ]] || usage
[[ -n $STATE ]] || usage
[[ $ACTION != apply || -n $BUNDLE ]] || usage
[[ $ACTION != restore || -z $BUNDLE ]] || usage

absolute() {
  [[ $1 == /* && $1 != / && $1 != */ && $1 != *[!a-zA-Z0-9_./-]* \
    && $1 != *//* && $1 != */../* && $1 != */./* && $1 != */.. && $1 != */. ]] \
    || fail 'paths must be absolute, normalized and contain only letters, digits, / . _ -'
}
absolute "$STATE"
[[ -z $BUNDLE ]] || absolute "$BUNDLE"

# Tests must supply a private fake filesystem and its own mock. This mode can
# never fall through to the host's systemctl, /proc, /run, /etc or /var.
FS_ROOT=
TEST_ONLY=${SETUP_WALK_TEST_ONLY:-0}
if [[ $TEST_ONLY == 1 ]]; then
  FS_ROOT=${SETUP_WALK_TEST_ROOT:-}
  absolute "$FS_ROOT"
  [[ -f $FS_ROOT/.setup-walk-test-root && $STATE == "$FS_ROOT/"* \
    && ( -z $BUNDLE || $BUNDLE == "$FS_ROOT/"* ) ]] || fail 'invalid fake root'
  SYSTEMCTL=$FS_ROOT/mock/systemctl
  [[ -x $SYSTEMCTL && ! -L $SYSTEMCTL ]] || fail 'mock systemctl required'
  BUSCTL=$FS_ROOT/mock/busctl
  [[ -x $BUSCTL && ! -L $BUSCTL ]] || fail 'mock busctl required'
  JOURNALCTL=$FS_ROOT/mock/journalctl
else
  [[ $(uname -s) == Linux && $(id -u) == 0 ]] || fail 'run locally as root on Linux'
  export PATH=/usr/sbin:/usr/bin:/sbin:/bin
  SYSTEMCTL=$(command -v systemctl) || fail 'systemctl required'
  BUSCTL=$(command -v busctl) || fail 'busctl required'
  JOURNALCTL=$(command -v journalctl) || fail 'journalctl required'
  command -v flock >/dev/null || fail 'flock required'
fi
device() { printf '%s%s' "$FS_ROOT" "$1"; }
sha() { sha256sum "$1" | awk '{print $1}'; }
stat_value() {
  if [[ $TEST_ONLY == 1 && $(uname -s) != Linux ]]; then
    case $1 in uid) stat -f %u "$2" ;; mode) stat -f %Lp "$2" ;; dev) stat -f %d "$2" ;; esac
  else
    case $1 in uid) stat -c %u "$2" ;; mode) stat -c %a "$2" ;; dev) stat -c %d "$2" ;; esac
  fi
}
no_links() {
  local part=$1
  while [[ $part != / ]]; do
    [[ ! -L $part ]] || fail "symlink refused: $part"
    part=${part%/*}; [[ -n $part ]] || part=/
  done
}
private_dir() {
  no_links "$1"
  [[ -d $1 && $(stat_value uid "$1") == "$(id -u)" && $(stat_value mode "$1") == 700 ]] \
    || fail "owned 0700 directory required: $1"
}
flush() { [[ $TEST_ONLY == 1 ]] || sync -f "$1"; }
mark() { printf '%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >"$STATE/$1"; flush "$STATE"; }
sys() {
  printf '%s systemctl' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >>"$STATE/commands.log"
  printf ' %s' "$@" >>"$STATE/commands.log"; printf '\n' >>"$STATE/commands.log"
  "$SYSTEMCTL" "$@"
}
show() { sys show "$1" --property="$2" --value; }
exec_property() {
  local path=${1//-/_2d} property=$2
  path=/org/freedesktop/systemd1/unit/${path//./_2e}
  printf '%s busctl Properties.Get %s %s (timeout 5s)\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$path" "$property" >>"$STATE/commands.log"
  # The call form honors --timeout on systemd 252; get-property does not.
  "$BUSCTL" --system --timeout=5s call org.freedesktop.systemd1 \
    "$path" org.freedesktop.DBus.Properties Get ss \
    org.freedesktop.systemd1.Service "$property"
}
voice_turn_taking() {
  local value=$1 expected=$2 legacy=$3 disk=$4 count i token argv policy= seen=0
  local -a fields args
  # Deliberately accept only the product's plain literal argv representation.
  # Quoting, escaping, whitespace within arguments, extra commands and flags
  # need separate review; never infer option boundaries from systemctl's join.
  [[ $value != *$'\n'* && $value != *$'\r'* ]] || return 1
  read -r -a fields <<<"$value"
  [[ ${#fields[@]} -ge 14 && $value == "${fields[*]}" \
    && ${fields[0]} == v && ${fields[1]} == 'a(sasasttttuii)' \
    && ${fields[2]} == 1 && ${fields[3]} == "\"$expected\"" \
    && ${fields[4]} =~ ^[1-9][0-9]{0,2}$ ]] || return 1
  count=${fields[4]}
  (( count <= 128 && ${#fields[@]} == count + 13 )) || return 1
  for ((i=0; i<count; i++)); do
    token=${fields[i+5]}
    [[ $token =~ ^\"[-a-zA-Z0-9_./:@{},\$+=]+\"$ ]] || return 1
    token=${token#\"}; token=${token%\"}
    # An arbitrary environment expansion could inject more options at launch.
    # The product session path is the only reviewed substitution here.
    [[ $token != *'$'* || $token == '/var/lib/lampOS/voice/sessions/${INVOCATION_ID}' ]] || return 1
    args[i]=$token
  done
  [[ ${args[0]} == "$expected" && ${args[1]:-} == serve \
    && ${fields[count+5]} == 0 ]] || return 1
  for ((i=count+6; i<count+11; i++)); do
    [[ ${fields[i]} =~ ^[0-9]+$ ]] || return 1
  done
  [[ ${fields[count+11]} =~ ^-?[0-9]+$ && ${fields[count+12]} =~ ^-?[0-9]+$ ]] || return 1
  argv=${args[*]}
  [[ $disk == "ExecStart=$argv" \
    && $legacy == "{ path=$expected ; argv[]=$argv ; ignore_errors=no ;"*' }' ]] || return 1
  for ((i=1; i<count; i++)); do
    case ${args[i]} in
      --turn-taking)
        seen=$((seen + 1))
        (( seen == 1 && i + 1 < count )) || return 1
        policy=${args[i+1]}
        [[ $policy == duplex || $policy == v1-baseline ]] || return 1 ;;
      --turn-taking=*|--) return 1 ;;
    esac
  done
  [[ $seen == 1 ]] || return 1
  printf '%s\n' "$policy"
}
UNITS=(lamp-eyes.service lamp-cloud.service lamp-voice.service)
ROOTS=(/var/lib/lampos-setup /var/lib/lampos-eyes /var/lib/lampOS/voice/onboarding /etc/lampOS/person /etc/lampOS/setup /var/lib/lampos-cloud/onboarding-done /var/lib/lampos-cloud/onboarding-step)
binary_path() {
  case $1 in lamp-voice.service) printf /opt/lampOS/voice/current/lamp-voice ;;
    lamp-eyes.service) printf /opt/lampOS/eyes/current/lamp-eyes ;;
    lamp-cloud.service) printf /opt/lampOS/cloud/current/lamp-cloud ;; esac
}
legacy_inactive() {
  local state load
  if state=$(show os-server.service ActiveState); then
    [[ $state == inactive ]] || fail 'legacy os-server must already be inactive'
  else
    load=$(show os-server.service LoadState) || true
    [[ $load == not-found ]] || fail 'cannot establish legacy os-server is absent'
  fi
}
own_dropin() { device "/run/systemd/system/$1.d/zz-setup-walk-$RUN_ID.conf"; }
stop_unit() {
  local unit=$1 n state
  sys --no-block stop "$unit"
  for ((n=0; n<30; n++)); do
    state=$(show "$unit" ActiveState)
    [[ $state != inactive ]] || return 0
    [[ $state == active || $state == activating || $state == deactivating || $state == failed ]] \
      || fail "unknown state while stopping $unit"
    sleep 1
  done
  fail "stop not confirmed within 30 seconds: $unit"
}
start_unit() {
  local unit=$1 expected=$2 n state pid observed
  [[ $unit != lamp-cloud.service ]] || legacy_inactive
  sys --no-block start "$unit"
  for ((n=0; n<30; n++)); do
    state=$(show "$unit" ActiveState)
    if [[ $state == active ]]; then
      pid=$(show "$unit" MainPID)
      [[ $pid =~ ^[1-9][0-9]*$ ]] || fail "no main process: $unit"
      observed=$(sha "$(device "/proc/$pid/exe")")
      [[ $observed == "$expected" ]] || fail "running binary SHA mismatch: $unit"
      if [[ $ACTION == apply ]]; then
        if [[ $unit == lamp-cloud.service ]]; then
          tr '\0' '\n' <"$(device "/proc/$pid/environ")" | grep -x 'LAMP_CLOUD=on' >/dev/null \
            || fail 'cloud gate absent in running Cloud'
          tr '\0' '\n' <"$(device "/proc/$pid/environ")" | grep -x 'LAMP_APP_ONBOARDING_DONE=on' >/dev/null \
            || fail 'app onboarding gate absent in running Cloud'
          tr '\0' '\n' <"$(device "/proc/$pid/environ")" | grep -x 'STATE_DIRECTORY=/var/lib/lampos-cloud' >/dev/null \
            || fail 'unexpected running Cloud state directory'
        else
          tr '\0' '\n' <"$(device "/proc/$pid/environ")" | grep -x 'LAMP_ONBOARDING_WALK_V2=on' >/dev/null \
            || fail "walk gate absent in running $unit"
        fi
      fi
      printf '%s %s %s\n' "$unit" "$pid" "$observed" >>"$STATE/running-pins.log"
      return 0
    fi
    [[ $state == activating || $state == inactive ]] || fail "start failed: $unit"
    sleep 1
  done
  fail "start not confirmed within 30 seconds: $unit"
}
restore_active_states() {
  local unit
  for unit in "${UNITS[@]}"; do
    if [[ $(cat "$STATE/catalog/$unit.active") == active ]]; then
      start_unit "$unit" "$(cat "$STATE/catalog/$unit.sha")"
    else
      stop_unit "$unit"
    fi
  done
}
seal_tree() {
  local root=$1 out=$2 file
  (
    cd "$root"
    while IFS= read -r -d '' file; do sha256sum "$file"; done < <(find . -type f -print0)
  ) >"$out"
}
tree_safe() {
  [[ -z $(find "$1" ! -type f ! -type d ! -type l -print -quit) ]] \
    || fail 'state contains a special file; manual backup required'
}
keep_journal() {
  local file
  file=$(mktemp "$STATE/posttrial/journal-$(date -u +%Y%m%dT%H%M%SZ)-$$.XXXXXX")
  if ! "$JOURNALCTL" --no-pager -o short-iso-precise --since "@$(cat "$STATE/start-unix-s")" \
    -u lamp-voice.service -u lamp-eyes.service -u lamp-cloud.service >"$file" 2>"$file.stderr"; then
    printf 'journal unavailable; partial output retained\n' >"$file.unavailable"
  fi
}

if [[ $ACTION == apply ]]; then
  for path in "${ROOTS[@]}"; do
    live=$(device "$path")
    [[ $STATE != "$live" && $STATE != "$live/"* ]] || fail 'retention state must be outside all backup roots'
  done
  [[ ! -e $STATE && ! -L $STATE ]] || fail 'state directory must be new; use restore for an existing trial'
  private_dir "${STATE%/*}"
  no_links "$BUNDLE"
  [[ -d $BUNDLE ]] || fail 'bundle directory missing'
  mode=$(stat_value mode "$BUNDLE")
  [[ $(stat_value uid "$BUNDLE") == "$(id -u)" ]] && (( (8#$mode & 8#022) == 0 )) \
    || fail 'bundle directory must be root-owned and not writable by group/others'
  mkdir -m 700 "$STATE"
else
  private_dir "$STATE"
fi
exec 9>"$STATE/operation.lock"
[[ $TEST_ONLY == 1 ]] || flock -n 9 || fail 'another kit operation owns the state lock'

exit_cleanup() {
  local code=$?
  trap - EXIT INT TERM
  if [[ $code != 0 ]]; then
    printf 'setup-walk-trial: failed; all evidence retained at %s\n' "$STATE" >&2
    if [[ $ACTION == apply && -f $STATE/PREPARED ]]; then
      [[ $TEST_ONLY == 1 ]] || flock -u 9
      if bash "$STATE/kit.sh" restore --state "$STATE"; then
        printf 'setup-walk-trial: prior service/state configuration restored\n' >&2
      else
        printf 'setup-walk-trial: restore incomplete; rerun: bash %s/kit.sh restore --state %s\n' "$STATE" "$STATE" >&2
      fi
    fi
  fi
  exit "$code"
}
trap exit_cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if [[ $ACTION == apply ]]; then
  mkdir -m 700 "$STATE/catalog" "$STATE/bundle" "$STATE/before" "$STATE/dropins" "$STATE/posttrial"
  cp "$0" "$STATE/kit.sh"; chmod 500 "$STATE/kit.sh"
  sha "$STATE/kit.sh" >"$STATE/kit.sha256"
  printf '%s\n' "${ROOTS[@]}" >"$STATE/state-roots.txt"
  for file in BUILD_HEAD SHA256SUMS lamp-voice lamp-eyes lamp-cloud; do
    [[ -f $BUNDLE/$file && ! -L $BUNDLE/$file ]] || fail "bundle file missing or linked: $file"
    [[ $(stat_value uid "$BUNDLE/$file") == "$(id -u)" ]] || fail 'bundle files must belong to the operator root'
    mode=$(stat_value mode "$BUNDLE/$file")
    (( (8#$mode & 8#022) == 0 )) || fail 'bundle files must not be writable by group/others'
    cp -p "$BUNDLE/$file" "$STATE/bundle/$file"
  done
  head=$(cat "$STATE/bundle/BUILD_HEAD")
  [[ $head =~ ^[a-f0-9]{40}$ ]] || fail 'BUILD_HEAD must contain the exact reviewed 40-hex commit'
  count=0; voice_seen=0; eyes_seen=0; cloud_seen=0
  while read -r digest file extra; do
    [[ $digest =~ ^[a-f0-9]{64}$ && -z ${extra:-} ]] || fail 'invalid supplied SHA256SUMS'
    case $file in
      lamp-voice) [[ $voice_seen == 0 ]] || fail 'duplicate binary pin'; voice_seen=1 ;;
      lamp-eyes) [[ $eyes_seen == 0 ]] || fail 'duplicate binary pin'; eyes_seen=1 ;;
      lamp-cloud) [[ $cloud_seen == 0 ]] || fail 'duplicate binary pin'; cloud_seen=1 ;;
      *) fail 'SHA256SUMS must pin only lamp-voice, lamp-eyes and lamp-cloud' ;;
    esac
    [[ $(sha "$STATE/bundle/$file") == "$digest" ]] || fail "bundle SHA mismatch: $file"
    chmod 555 "$STATE/bundle/$file"
    count=$((count + 1))
  done <"$STATE/bundle/SHA256SUMS"
  [[ $count == 3 ]] || fail 'exactly three binary pins required'
  RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)-$$-$RANDOM"
  printf '%s\n' "$RUN_ID" >"$STATE/run-id"
  date +%s >"$STATE/start-unix-s"
  for unit in "${UNITS[@]}"; do
    [[ $(show "$unit" LoadState) == loaded ]] || fail "unit not loaded: $unit"
    reload=$(show "$unit" NeedDaemonReload) || fail "cannot read NeedDaemonReload: $unit"
    printf '%s\n' "$reload" >"$STATE/catalog/$unit.need-daemon-reload"
    [[ $reload == no ]] || fail "unit requires reload or reload state is unknown: $unit"
    active=$(show "$unit" ActiveState)
    [[ $active == active || $active == inactive ]] || fail "unit must be stably active or inactive: $unit"
    printf '%s\n' "$active" >"$STATE/catalog/$unit.active"
    sys cat "$unit" >"$STATE/catalog/$unit.cat"
    exec_start=$(show "$unit" ExecStart)
    expected=$(binary_path "$unit")
    [[ $exec_start == "{ path=$expected ; argv[]=$expected "* && $exec_start != *'}'*'{'* ]] \
      || fail "unreviewed ExecStart layout: $unit"
    printf '%s\n' "$exec_start" >"$STATE/catalog/$unit.exec"
    for property in RootDirectory RootImage BindPaths BindReadOnlyPaths TemporaryFileSystem ExecStartPost ExecStop; do
      [[ -z $(show "$unit" "$property") ]] || fail "unreviewed $property: $unit"
    done
    post=$(show "$unit" ExecStopPost)
    printf '%s\n' "$post" >"$STATE/catalog/$unit.stop-post"
    # systemctl omits empty Exec arrays, even with --all. Read the typed
    # property so unavailable evidence cannot look like a known empty hook.
    exec_property "$unit" ExecStopPostEx >"$STATE/catalog/$unit.stop-post-ex" \
      || fail "cannot read ExecStopPostEx: $unit"
    post_ex=$(cat "$STATE/catalog/$unit.stop-post-ex")
    post_lines=$(sed -n '/^[[:space:]]*ExecStopPost[[:space:]]*=/p' "$STATE/catalog/$unit.cat")
    if [[ -n $post ]]; then
      # ExecStopPost omits +. Verify the full loaded flag set as well as the
      # exact product directive; disk text alone cannot prove loaded privileges.
      [[ $post_lines == 'ExecStopPost=-+/opt/lampOS/cloud/current/lamp-cloud exit-note %n' \
        && $post == "{ path=/opt/lampOS/cloud/current/lamp-cloud ; argv[]=/opt/lampOS/cloud/current/lamp-cloud exit-note $unit ; ignore_errors=yes ;"*' }' \
        && $post != *'}'*'{'* ]] || fail "unreviewed ExecStopPost: $unit"
      expected_ex='v a(sasasttttuii) 1 "/opt/lampOS/cloud/current/lamp-cloud" 3 "/opt/lampOS/cloud/current/lamp-cloud" "exit-note" '"\"$unit\""' 2 "ignore-failure" "privileged"'
      [[ $post_ex == "$expected_ex "* ]] || fail "unreviewed ExecStopPost: $unit"
      post_status=${post_ex#"$expected_ex "}
      # Only four timestamps, PID, exit code and status may follow the one
      # command's exact path, three arguments and complete two-flag set.
      [[ $post_status =~ ^[0-9]+\ [0-9]+\ [0-9]+\ [0-9]+\ [0-9]+\ -?[0-9]+\ -?[0-9]+$ ]] \
        || fail "unreviewed ExecStopPost: $unit"
    else
      [[ -z $post_lines && $post_ex == 'v a(sasasttttuii) 0' ]] \
        || fail "unreviewed ExecStopPost: $unit"
    fi
    pre=$(show "$unit" ExecStartPre)
    if [[ -n $pre ]]; then
      [[ $unit == lamp-cloud.service \
        && $pre == '{ path=/usr/bin/systemctl ; argv[]=/usr/bin/systemctl stop os-server.service ; ignore_errors=yes ;'* \
        && $pre != *'}'*'{'* ]] || fail "unreviewed ExecStartPre: $unit"
    fi
    env=$(show "$unit" Environment)
    printf '%s\n' "$env" >"$STATE/catalog/$unit.environment"
    [[ $env != *LAMP_ONBOARDING_WALK_V2=* || " $env " == *' LAMP_ONBOARDING_WALK_V2=off '* ]] \
      || fail 'walk gate must be absent or explicitly off before trial'
    if [[ $unit == lamp-voice.service ]]; then
      # Proved person controls need retained playback history. VadOnly cannot
      # supply it; a trial with absent or ambiguous policy would strand setup.
      exec_property "$unit" ExecStartEx >"$STATE/catalog/$unit.exec-start-ex" \
        || fail 'cannot read Voice ExecStartEx'
      start_lines=$(sed -n '/^[[:space:]]*ExecStart[[:space:]]*=/p' "$STATE/catalog/$unit.cat")
      policy=$(voice_turn_taking "$(cat "$STATE/catalog/$unit.exec-start-ex")" "$expected" "$exec_start" "$start_lines") \
        || fail 'Voice requires one matching loaded and disk --turn-taking duplex or v1-baseline'
      printf '%s\n' "$policy" >"$STATE/catalog/$unit.turn-taking"
      [[ " $env " == *' LAMP_ONBOARDING_FILE=/var/lib/lampOS/voice/onboarding/progress.json '* \
        && " $env " == *' LAMP_ONBOARDING=on '* \
        && " $env " == *' LAMP_CAMERA_FOLLOWS_EYES=on '* ]] || fail 'unreviewed Voice state/gates'
      [[ -z $(show "$unit" EnvironmentFiles) ]] || fail 'Voice EnvironmentFile needs separate review'
    elif [[ $unit == lamp-eyes.service ]]; then
      [[ " $exec_start " == *' --people /var/lib/lampos-eyes/people.json '* \
        && " $exec_start " == *' --known-file /run/lampos-eyes/known '* \
        && " $exec_start " == *' --who-socket /run/lampos-eyes/who.sock '* ]] || fail 'unreviewed Eyes state paths'
      files=$(show "$unit" EnvironmentFiles)
      [[ -z $files || $files == '/run/lampos-seen/eyes-visits.env (ignore_errors=yes)' ]] \
        || fail 'Eyes EnvironmentFile needs separate review'
    else
      [[ " $env " == *' LAMP_CLOUD=on '* && " $env " == *' LAMP_APP_ONBOARDING_DONE=on '* \
        && $(show "$unit" StateDirectory) == lampos-cloud ]] || fail 'unreviewed Cloud state/gates'
      files=$(show "$unit" EnvironmentFiles)
      [[ -z $files || $files == '/etc/lampOS/skills/store.env (ignore_errors=yes)' ]] \
        || fail 'Cloud EnvironmentFile needs separate review'
    fi
    sha "$(device "$expected")" >"$STATE/catalog/$unit.sha"
    if [[ $active == active ]]; then
      pid=$(show "$unit" MainPID)
      [[ $pid =~ ^[1-9][0-9]*$ ]] || fail 'active service has no main process'
      [[ $(sha "$(device "/proc/$pid/exe")") == "$(cat "$STATE/catalog/$unit.sha")" ]] \
        || fail 'running and installed baseline binaries differ'
      printf '%s\n' "$pid" >"$STATE/catalog/$unit.original-pid"
    fi
    drop=$(own_dropin "$unit")
    no_links "$drop"
    [[ ! -e $drop ]] || fail 'trial drop-in name collision'
  done
  # Cloud's existing product pre-hook must never stop a running legacy service.
  legacy_inactive
  [[ -f $(device /var/lib/lampos-setup/done) ]] || fail 'existing completed product setup required'
  total=0
  for path in "${ROOTS[@]}"; do
    live=$(device "$path"); no_links "$live"
    [[ $(stat_value dev "${live%/*}") == "$(stat_value dev "$STATE")" ]] \
      || fail 'state and restore destinations must share a filesystem'
    if [[ -e $live ]]; then
      case $path in
        /var/lib/lampos-cloud/onboarding-done|/var/lib/lampos-cloud/onboarding-step)
          [[ -f $live ]] || fail 'expected Cloud onboarding state file' ;;
        *) [[ -d $live ]] || fail 'expected state directory' ;;
      esac
      tree_safe "$live"
      size=$(du -sk "$live" | awk '{print $1}'); total=$((total + size))
    fi
  done
  free=$(df -Pk "$STATE" | awk 'END {print $4}')
  (( free >= total * 3 + 262144 )) || fail 'insufficient space for retained backup/restore and 256 MiB reserve'
  mark PREPARED
  # Quiesce all three writers before the authoritative copies. No gate, binding or
  # restart is attempted unless every complete baseline copy is retained.
  stop_unit lamp-voice.service
  stop_unit lamp-cloud.service
  stop_unit lamp-eyes.service
  for ((i=0; i<${#ROOTS[@]}; i++)); do
    live=$(device "${ROOTS[$i]}")
    no_links "$live"
    if [[ -e $live ]]; then
      tree_safe "$live"
      cp -a "$live" "$STATE/before/$i"
      printf 'present\n' >"$STATE/before/$i.presence"
    else
      printf 'absent\n' >"$STATE/before/$i.presence"
    fi
  done
  seal_tree "$STATE/before" "$STATE/before.SHA256SUMS"
  flush "$STATE"
  mark BACKUP_COMPLETE
  for unit in "${UNITS[@]}"; do
    binary=${unit%.service}
    {
      printf '[Service]\n'
      [[ $unit == lamp-cloud.service ]] || printf 'Environment=LAMP_ONBOARDING_WALK_V2=on\n'
      printf 'BindReadOnlyPaths=%s:%s\n' "$STATE/bundle/$binary" "$(binary_path "$unit")"
    } >"$STATE/dropins/$unit.conf"
    drop=$(own_dropin "$unit"); mkdir -p "${drop%/*}"
    (set -C; cat "$STATE/dropins/$unit.conf" >"$drop")
    chmod 644 "$drop"
  done
  flush "$(device /run/systemd/system)"
  sys daemon-reload
  for unit in "${UNITS[@]}"; do start_unit "$unit" "$(sha "$STATE/bundle/${unit%.service}")"; done
  mark APPLIED
  printf 'Trial enabled from supplied head %s. Restore: bash %s/kit.sh restore --state %s\n' "$head" "$STATE" "$STATE"
else
  [[ -f $STATE/PREPARED && -f $STATE/kit.sha256 ]] || fail 'incomplete/unknown trial state'
  [[ $(sha "$STATE/kit.sh") == "$(cat "$STATE/kit.sha256")" ]] || fail 'retained kit changed'
  [[ $(sha "$0") == "$(cat "$STATE/kit.sha256")" ]] || fail 'restore must use the exact retained kit version'
  RUN_ID=$(cat "$STATE/run-id")
  [[ $RUN_ID =~ ^[0-9]{8}T[0-9]{6}Z-[0-9]+-[0-9]+$ ]] || fail 'invalid retained trial ID'
  if [[ -f $STATE/RESTORED ]]; then
    printf 'Already restored; retained evidence unchanged: %s\n' "$STATE"
    exit 0
  fi
  mkdir -p "$STATE/restore-attempts"
  ATTEMPT=$(mktemp -d "$STATE/restore-attempts/attempt.XXXXXX")
  keep_journal
  stop_unit lamp-voice.service
  stop_unit lamp-cloud.service
  stop_unit lamp-eyes.service
  keep_journal
  if [[ ! -f $STATE/restore-state-complete && -f $STATE/BACKUP_COMPLETE ]]; then
    (cd "$STATE/before"; sha256sum -c "$STATE/before.SHA256SUMS" >"$ATTEMPT/before-verified.log")
    for ((i=0; i<${#ROOTS[@]}; i++)); do
      live=$(device "${ROOTS[$i]}"); no_links "$live"
      archived=$STATE/posttrial/$i
      [[ ! -f $STATE/restored-$i ]] || continue
      if [[ ! -e $archived && ! -f $STATE/posttrial/$i.absent ]]; then
        if [[ -e $live ]]; then mv "$live" "$archived"; else printf 'absent\n' >"$STATE/posttrial/$i.absent"; fi
        flush "$STATE"
      fi
      if [[ $(cat "$STATE/before/$i.presence") == present ]]; then
        if [[ -e $live ]]; then
          diff -qr "$STATE/before/$i" "$live" >"$ATTEMPT/restore-check-$i.log" \
            || fail 'restore destination changed; preserved without overwrite'
        else
          if [[ -f $STATE/restore-stage-$i.path ]]; then
            previous=$(cat "$STATE/restore-stage-$i.path")
            [[ $previous == "${live%/*}/.setup-walk-restore-$RUN_ID-$i-"* ]] || fail 'invalid retained staging path'
            no_links "$previous"
            if [[ -e $previous ]]; then
              mv "$previous" "$STATE/posttrial/partial-${previous##*/}"
            fi
          fi
          staged="${live%/*}/.setup-walk-restore-$RUN_ID-$i-$$-$RANDOM"
          [[ ! -e $staged && ! -L $staged ]] || fail 'restore staging collision'
          printf '%s\n' "$staged" >"$STATE/restore-stage-$i.path"; flush "$STATE"
          printf '%s\n' "$staged" >>"$STATE/staging-history.log"
          cp -a "$STATE/before/$i" "$staged"
          flush "$staged"
          mv "$staged" "$live"
        fi
      else
        [[ ! -e $live ]] || fail 'initially absent destination reappeared during restore'
      fi
      mark "restored-$i"
    done
    seal_tree "$STATE/posttrial" "$STATE/posttrial.SHA256SUMS"
    mark restore-state-complete
  fi
  mkdir -p "$STATE/removed-dropins"
  for unit in "${UNITS[@]}"; do
    drop=$(own_dropin "$unit"); no_links "$drop"
    if [[ -e $drop ]]; then
      [[ -f $STATE/dropins/$unit.conf && -f $drop ]] || fail 'own drop-in metadata missing'
      bytes=$(wc -c <"$drop" | tr -d '[:space:]')
      expected_bytes=$(wc -c <"$STATE/dropins/$unit.conf" | tr -d '[:space:]')
      # An interrupted exclusive write may leave an exact prefix. Preserve
      # that owned partial too; an unrelated edit is never removed.
      (( bytes <= expected_bytes )) || fail 'own drop-in was changed; retained without overwrite'
      head -c "$bytes" "$STATE/dropins/$unit.conf" >"$ATTEMPT/$unit.owned-prefix"
      cmp -s "$drop" "$ATTEMPT/$unit.owned-prefix" \
        || fail 'own drop-in was changed; retained without overwrite'
      [[ ! -e $STATE/removed-dropins/$unit.conf ]] || fail 'conflicting retained drop-in'
      mv "$drop" "$STATE/removed-dropins/$unit.conf"
    fi
  done
  sys daemon-reload
  for unit in "${UNITS[@]}"; do
    sys cat "$unit" >"$ATTEMPT/$unit.restored-cat"
    cmp -s "$STATE/catalog/$unit.cat" "$ATTEMPT/$unit.restored-cat" \
      || fail 'other service configuration changed; services left stopped'
    [[ $(sha "$(device "$(binary_path "$unit")")") == "$(cat "$STATE/catalog/$unit.sha")" ]] \
      || fail 'installed build changed; services left stopped'
  done
  legacy_inactive
  restore_active_states
  seal_tree "$STATE/posttrial" "$ATTEMPT/posttrial.SHA256SUMS"
  mark RESTORED
  printf 'Prior services and setup/Eyes/Cloud-onboarding state restored. All trial state retained at %s\n' "$STATE"
fi
