#!/usr/bin/env bash
# Generated files and mocked control only. Retains every fixture and receipt.
set -euo pipefail
umask 077
HERE=$(cd "$(dirname "$0")" && pwd)
SCRIPT=$HERE/setup-walk-trial.sh
TEST_DIR=$(mktemp -d /private/tmp/setup-walk-trial-test.XXXXXX 2>/dev/null || mktemp -d)
printf 'Retained generated kit tests: %s\n' "$TEST_DIR"
trap 'printf "Generated fixtures retained: %s\n" "$TEST_DIR"' EXIT
export SETUP_WALK_TEST_ONLY=1

new_case() {
  CASE=$TEST_DIR/$1
  mkdir -m 700 "$CASE"
  export SETUP_WALK_TEST_ROOT=$CASE
  touch "$CASE/.setup-walk-test-root"
  mkdir -p "$CASE/mock" "$CASE/states" "$CASE/bundle" "$CASE/service" "$CASE/units" \
    "$CASE/opt/lampOS/voice/current" "$CASE/opt/lampOS/eyes/current" "$CASE/opt/lampOS/cloud/current" \
    "$CASE/run/systemd/system/lamp-voice.service.d" "$CASE/run/systemd/system/lamp-eyes.service.d" "$CASE/run/systemd/system/lamp-cloud.service.d" \
    "$CASE/var/lib/lampos-setup" "$CASE/var/lib/lampos-eyes" \
    "$CASE/var/lib/lampOS/voice/onboarding" "$CASE/var/lib/lampos-cloud" "$CASE/etc/lampOS/setup" "$CASE/proc"
  chmod 700 "$CASE/states"
  printf 'done\n' >"$CASE/var/lib/lampos-setup/done"
  printf 'baseline-gallery\n' >"$CASE/var/lib/lampos-eyes/people.json"
  chmod 600 "$CASE/var/lib/lampos-eyes/people.json"
  printf 'baseline-progress\n' >"$CASE/var/lib/lampOS/voice/onboarding/progress.json"
  printf 'baseline-setup\n' >"$CASE/etc/lampOS/setup/language"
  printf 'baseline-cloud-done\n' >"$CASE/var/lib/lampos-cloud/onboarding-done"
  printf 'baseline-cloud-step\n' >"$CASE/var/lib/lampos-cloud/onboarding-step"
  printf 'baseline-rotated\n' >"$CASE/var/lib/lampos-cloud/rotated.json"
  printf 'inactive\n' >"$CASE/service/os-server.service.active"
  printf '0123456789abcdef0123456789abcdef01234567\n' >"$CASE/bundle/BUILD_HEAD"
  for part in voice eyes cloud; do
    printf 'old generated %s\n' "$part" >"$CASE/opt/lampOS/$part/current/lamp-$part"
    printf 'reviewed generated %s\n' "$part" >"$CASE/bundle/lamp-$part"
    chmod 555 "$CASE/bundle/lamp-$part"
    printf 'active\n' >"$CASE/service/lamp-$part.service.active"
    case $part in voice) old_pid=41 ;; eyes) old_pid=42 ;; cloud) old_pid=43 ;; esac
    mkdir "$CASE/proc/$old_pid"
    cp "$CASE/opt/lampOS/$part/current/lamp-$part" "$CASE/proc/$old_pid/exe"
    printf '%s\n' "$old_pid" >"$CASE/service/lamp-$part.service.pid"
    printf '[Service]\nExecStart=/opt/lampOS/%s/current/lamp-%s --unchanged-argument generated\n' \
      "$part" "$part" >"$CASE/units/lamp-$part.service"
    if [[ $part == voice ]]; then
      # Only the public command line, never the provider file's contents.
      command=$(sed -n '/^ExecStart=/p' "$HERE/../deploy/product/lamp-voice.service")
      printf '[Service]\n%s\n' "$command" >"$CASE/units/lamp-$part.service"
      printf '%s\n' "${command#ExecStart=}" >"$CASE/service/lamp-$part.service.exec-argv"
    fi
  done
  (cd "$CASE/bundle"; sha256sum lamp-voice lamp-eyes lamp-cloud) >"$CASE/bundle/SHA256SUMS"
  printf '[Service]\nEnvironment=UNRELATED=preserved\n' >"$CASE/run/systemd/system/lamp-voice.service.d/other.conf"
  cat >"$CASE/mock/systemctl" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
r=$SETUP_WALK_TEST_ROOT
printf '%s\n' "$*" >>"$r/mock-calls"
[[ ${1:-} != --no-block ]] || shift
command=$1; shift
unit=${1:-}
case $command in
  show)
    property=${2#--property=}
    case $property in
      LoadState) printf 'loaded\n' ;;
      NeedDaemonReload)
        [[ ! -f $r/service/$unit.reload-read-error ]] || exit 89
        if [[ -f $r/service/$unit.need-daemon-reload ]]; then
          cat "$r/service/$unit.need-daemon-reload"
        else
          printf 'no\n'
        fi ;;
      ActiveState) cat "$r/service/$unit.active" ;;
      MainPID) cat "$r/service/$unit.pid" ;;
      ExecStart)
        part=${unit#lamp-}; part=${part%.service}
        path=/opt/lampOS/$part/current/lamp-$part
        [[ ! -f $r/bad-exec ]] || path=/unreviewed/lamp-$part
        args='--unchanged-argument generated'
        if [[ $part == eyes ]]; then
          args="$args --people /var/lib/lampos-eyes/people.json --known-file /run/lampos-eyes/known --who-socket /run/lampos-eyes/who.sock"
        fi
        if [[ -f $r/service/$unit.legacy-exec ]]; then
          cat "$r/service/$unit.legacy-exec"
        elif [[ -f $r/service/$unit.exec-argv ]]; then
          printf '{ path=%s ; argv[]=%s ; ignore_errors=no ; }\n' "$path" "$(cat "$r/service/$unit.exec-argv")"
        else
          printf '{ path=%s ; argv[]=%s %s ; ignore_errors=no ; }\n' "$path" "$path" "$args"
        fi ;;
      Environment)
        if [[ $unit == lamp-voice.service ]]; then
          [[ ! -f $r/run/systemd/system/$unit.d/zz-simple-call-1129.conf ]] || printf 'LAMP_SIMPLE_CALL=on '
          printf 'LAMP_ONBOARDING_FILE=/var/lib/lampOS/voice/onboarding/progress.json LAMP_ONBOARDING=on LAMP_CAMERA_FOLLOWS_EYES=on\n'
        elif [[ $unit == lamp-cloud.service ]]; then
          printf 'LAMP_CLOUD=on LAMP_APP_ONBOARDING_DONE=on\n'
        fi ;;
      StateDirectory) [[ $unit != lamp-cloud.service ]] || printf 'lampos-cloud\n' ;;
      EnvironmentFiles) [[ $unit != lamp-cloud.service ]] || printf '/etc/lampOS/skills/store.env (ignore_errors=yes)\n' ;;
      ExecStartPre)
        if [[ $unit == lamp-cloud.service ]]; then
          if [[ -f $r/bad-cloud-hook ]]; then
            printf '{ path=/usr/bin/false ; argv[]=/usr/bin/false ; ignore_errors=yes ; }\n'
          elif [[ -f $r/extra-cloud-hook ]]; then
            printf '{ path=/usr/bin/systemctl ; argv[]=/usr/bin/systemctl stop os-server.service ; ignore_errors=yes ; } { path=/usr/bin/false ; argv[]=/usr/bin/false ; ignore_errors=yes ; }\n'
          else
            printf '{ path=/usr/bin/systemctl ; argv[]=/usr/bin/systemctl stop os-server.service ; ignore_errors=yes ; }\n'
          fi
        fi ;;
      ExecStartPost)
        if [[ $unit == lamp-cloud.service && -f $r/cloud-post-hook ]]; then
          printf '{ path=/usr/bin/false ; argv[]=/usr/bin/false ; ignore_errors=yes ; }\n'
        fi ;;
      ExecStopPost)
        [[ ! -f $r/service/$unit.stop-post ]] || cat "$r/service/$unit.stop-post" ;;
      RootDirectory|RootImage|BindPaths|BindReadOnlyPaths|TemporaryFileSystem|ExecStop) ;;
      *) exit 81 ;;
    esac ;;
  cat)
    cat "$r/units/$unit"
    for f in "$r/etc/systemd/system/$unit.d/"*.conf "$r/run/systemd/system/$unit.d/"*.conf; do
      [[ ! -e $f ]] || cat "$f"
    done ;;
  stop)
    [[ ! -f $r/fail-stop ]] || exit 82
    printf 'inactive\n' >"$r/service/$unit.active" ;;
  start)
    if [[ $unit == lamp-cloud.service && -f $r/fail-cloud-start ]]; then
      mv "$r/fail-cloud-start" "$r/fail-cloud-start-retained"
      printf 'failed\n' >"$r/service/$unit.active"
      exit 87
    fi
    if [[ -f $r/fail-start ]]; then
      mv "$r/fail-start" "$r/fail-start-retained"
      printf 'failed\n' >"$r/service/$unit.active"
      exit 83
    fi
    part=${unit#lamp-}; part=${part%.service}
    source=$r/opt/lampOS/$part/current/lamp-$part
    gate=
    for f in "$r/run/systemd/system/$unit.d/"*.conf; do
      [[ -e $f ]] || continue
      bind=$(sed -n 's/^BindReadOnlyPaths=//p' "$f")
      [[ -z $bind ]] || source=${bind%%:*}
      if grep -qx 'Environment=LAMP_ONBOARDING_WALK_V2=on' "$f"; then gate=LAMP_ONBOARDING_WALK_V2=on; fi
    done
    pid=$(cat "$r/pid-counter" 2>/dev/null || printf 1000); pid=$((pid + 1))
    printf '%s\n' "$pid" >"$r/pid-counter"
    mkdir "$r/proc/$pid"
    /bin/cp "$source" "$r/proc/$pid/exe"
    if [[ $unit == lamp-cloud.service ]]; then
      printf 'LAMP_CLOUD=on\0LAMP_APP_ONBOARDING_DONE=on\0STATE_DIRECTORY=/var/lib/lampos-cloud\0' >"$r/proc/$pid/environ"
    else
      printf '%s\0' "$gate" >"$r/proc/$pid/environ"
    fi
    printf '%s\n' "$pid" >"$r/service/$unit.pid"
    printf 'active\n' >"$r/service/$unit.active" ;;
  daemon-reload) ;;
  *) exit 84 ;;
esac
MOCK
  cat >"$CASE/mock/busctl" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
r=$SETUP_WALK_TEST_ROOT
printf 'busctl %s\n' "$*" >>"$r/mock-calls"
[[ $# == 10 && $1 == --system && $2 == --timeout=5s \
  && $3 == call && $4 == org.freedesktop.systemd1 \
  && $6 == org.freedesktop.DBus.Properties && $7 == Get && $8 == ss \
  && $9 == org.freedesktop.systemd1.Service \
  && ( ${10} == ExecStopPostEx || ${10} == ExecStartEx ) ]] || exit 90
case $5 in
  /org/freedesktop/systemd1/unit/lamp_2deyes_2eservice) unit=lamp-eyes.service ;;
  /org/freedesktop/systemd1/unit/lamp_2dcloud_2eservice) unit=lamp-cloud.service ;;
  /org/freedesktop/systemd1/unit/lamp_2dvoice_2eservice) unit=lamp-voice.service ;;
  *) exit 91 ;;
esac
if [[ ${10} == ExecStartEx ]]; then
  [[ $unit == lamp-voice.service ]] || exit 93
  [[ ! -f $r/service/$unit.start-ex-read-error ]] || exit 94
  if [[ -f $r/service/$unit.exec-start-ex ]]; then
    cat "$r/service/$unit.exec-start-ex"
  else
    read -r -a argv <"$r/service/$unit.exec-argv"
    printf 'v a(sasasttttuii) 1 "%s" %s ' "${argv[0]}" "${#argv[@]}"
    printf '"%s" ' "${argv[@]}"
    printf '0 0 0 0 0 41 1 0\n'
  fi
  exit 0
fi
[[ ! -f $r/service/$unit.ex-read-error ]] || exit 92
if [[ -f $r/service/$unit.stop-post-ex ]]; then
  cat "$r/service/$unit.stop-post-ex"
else
  printf 'v a(sasasttttuii) 0\n'
fi
MOCK
  cat >"$CASE/mock/journalctl" <<'MOCK'
#!/usr/bin/env bash
printf 'generated local trial journal; no people or actual recordings\n'
MOCK
  cat >"$CASE/mock/cp" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
r=$SETUP_WALK_TEST_ROOT
last=${!#}
if [[ -f $r/fail-backup && $last == */before/* ]]; then
  mv "$r/fail-backup" "$r/fail-backup-retained"
  exit 85
fi
if [[ -f $r/fail-restore && $last == */.setup-walk-restore-* ]]; then
  mkdir "$last"
  printf 'partial generated restore\n' >"$last/partial"
  mv "$r/fail-restore" "$r/fail-restore-retained"
  exit 86
fi
if [[ -f $r/fail-cloud-restore && $last == */.setup-walk-restore-*-5-* ]]; then
  printf 'partial generated Cloud marker\n' >"$last"
  mv "$r/fail-cloud-restore" "$r/fail-cloud-restore-retained"
  exit 88
fi
exec /bin/cp "$@"
MOCK
  chmod 700 "$CASE/mock/"*
  STATE=$CASE/states/trial
}
run() { PATH="$CASE/mock:$PATH" bash "$SCRIPT" "$@"; }
apply() { run apply --bundle "$CASE/bundle" --state "$STATE" >"$CASE/apply.log" 2>&1; }
restore() { run restore --state "$STATE" >>"$CASE/restore.log" 2>&1; }
voice_argv() {
  printf '%s\n' "$1" >"$CASE/service/lamp-voice.service.exec-argv"
  printf '[Service]\nExecStart=%s\n' "$1" >"$CASE/units/lamp-voice.service"
}
product_exit_note() {
  local unit=$1 path=/opt/lampOS/cloud/current/lamp-cloud
  mkdir -p "$CASE/etc/systemd/system/$unit.d"
  cp "$HERE/../deploy/product/exit-note.conf" "$CASE/etc/systemd/system/$unit.d/exit-note.conf"
  printf '{ path=%s ; argv[]=%s exit-note %s ; ignore_errors=yes ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }\n' \
    "$path" "$path" "$unit" >"$CASE/service/$unit.stop-post"
  printf 'v a(sasasttttuii) 1 "%s" 3 "%s" "exit-note" "%s" 2 "ignore-failure" "privileged" 0 0 0 0 0 0 0\n' \
    "$path" "$path" "$unit" >"$CASE/service/$unit.stop-post-ex"
}
assert_baseline() {
  grep -qx baseline-gallery "$CASE/var/lib/lampos-eyes/people.json"
  grep -qx baseline-progress "$CASE/var/lib/lampOS/voice/onboarding/progress.json"
  grep -qx baseline-setup "$CASE/etc/lampOS/setup/language"
  grep -qx baseline-cloud-done "$CASE/var/lib/lampos-cloud/onboarding-done"
  grep -qx baseline-cloud-step "$CASE/var/lib/lampos-cloud/onboarding-step"
  [[ ! -e $CASE/etc/lampOS/person ]]
  grep -qx 'Environment=UNRELATED=preserved' "$CASE/run/systemd/system/lamp-voice.service.d/other.conf"
  [[ -z $(find "$CASE/run/systemd/system" -name 'zz-setup-walk-*.conf' -print) ]]
}
passed=0
pass() { passed=$((passed + 1)); printf 'PASS %s\n' "$1"; }

new_case round_trip
printf 'inactive\n' >"$CASE/service/lamp-eyes.service.active"
printf 'inactive\n' >"$CASE/service/lamp-cloud.service.active"
apply
[[ -f $STATE/APPLIED && -f $STATE/BACKUP_COMPLETE ]]
grep -qx duplex "$STATE/catalog/lamp-voice.service.turn-taking"
grep -q '^v a(sasasttttuii) 1 ' "$STATE/catalog/lamp-voice.service.exec-start-ex"
stop_line=$(grep -n -- '--no-block stop lamp-eyes.service' "$CASE/mock-calls" | head -1 | cut -d: -f1)
start_line=$(grep -n -- '--no-block start lamp-voice.service' "$CASE/mock-calls" | head -1 | cut -d: -f1)
(( stop_line < start_line ))
[[ $(find "$CASE/run/systemd/system" -name 'zz-setup-walk-*.conf' | wc -l) == 3 ]]
! grep -q '^ExecStart' "$STATE/dropins/"*.conf
! grep -q '^Environment=' "$STATE/dropins/lamp-cloud.service.conf"
cloud_start=$(grep -n -- '--no-block start lamp-cloud.service' "$CASE/mock-calls" | head -1 | cut -d: -f1)
(( cloud_start < start_line ))
printf 'trial-gallery\n' >"$CASE/var/lib/lampos-eyes/people.json"
printf 'trial-progress\n' >"$CASE/var/lib/lampOS/voice/onboarding/progress.json"
printf 'trial-cloud-done\n' >"$CASE/var/lib/lampos-cloud/onboarding-done"
printf 'trial-cloud-step\n' >"$CASE/var/lib/lampos-cloud/onboarding-step"
printf 'trial-rotated\n' >"$CASE/var/lib/lampos-cloud/rotated.json"
mkdir "$CASE/etc/lampOS/person"; printf 'generated anonymous fixture\n' >"$CASE/etc/lampOS/person/name"
restore
assert_baseline
grep -qx trial-gallery "$STATE/posttrial/1/people.json"
grep -qx trial-progress "$STATE/posttrial/2/progress.json"
grep -qx 'generated anonymous fixture' "$STATE/posttrial/3/name"
grep -qx trial-cloud-done "$STATE/posttrial/5"
grep -qx trial-cloud-step "$STATE/posttrial/6"
grep -qx trial-rotated "$CASE/var/lib/lampos-cloud/rotated.json"
[[ $(cat "$CASE/service/lamp-voice.service.active") == active ]]
[[ $(cat "$CASE/service/lamp-eyes.service.active") == inactive ]]
[[ $(cat "$CASE/service/lamp-cloud.service.active") == inactive ]]
retained=$(sha256sum "$STATE/posttrial.SHA256SUMS")
restore
[[ $(sha256sum "$STATE/posttrial.SHA256SUMS") == "$retained" ]]
pass 'round trip, exact prior states, retained data, absent paths and idempotent restore'

new_case bad_pin
chmod 600 "$CASE/bundle/lamp-eyes"
printf 'changed\n' >>"$CASE/bundle/lamp-eyes"
if apply; then exit 1; fi
[[ ! -e $CASE/mock-calls ]]
pass 'incorrect supplied SHA fails before service mutation'

new_case bad_exec
touch "$CASE/bad-exec"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'unreviewed ExecStart fails before stop or binding'

new_case backup_failure
touch "$CASE/fail-backup"
if apply; then exit 1; fi
[[ ! -e $STATE/BACKUP_COMPLETE && -e $STATE/RESTORED ]]
assert_baseline
[[ $(cat "$CASE/service/lamp-voice.service.active") == active ]]
[[ $(cat "$CASE/service/lamp-eyes.service.active") == active ]]
pass 'backup failure restores prior activity without enabling the trial'

new_case start_failure
touch "$CASE/fail-start"
if apply; then exit 1; fi
[[ ! -e $STATE/APPLIED && -e $STATE/RESTORED ]]
assert_baseline
pass 'failed reviewed start automatically restores and retains the attempt'

new_case partial_restore
apply
printf 'trial-gallery\n' >"$CASE/var/lib/lampos-eyes/people.json"
touch "$CASE/fail-restore"
if restore; then exit 1; fi
[[ ! -f $STATE/RESTORED ]]
restore
assert_baseline
[[ -n $(find "$STATE/posttrial" -path '*/partial' -type f -print) ]]
grep -qx trial-gallery "$STATE/posttrial/1/people.json"
pass 'interrupted copy resumes without overwriting or deleting retained partial state'

new_case changed_dropin
apply
drop=$(find "$CASE/run/systemd/system/lamp-voice.service.d" -name 'zz-setup-walk-*.conf')
printf 'unrelated edit\n' >>"$drop"
if restore; then exit 1; fi
[[ -f $drop && ! -f $STATE/RESTORED ]]
grep -q 'unrelated edit' "$drop"
pass 'changed owned drop-in is preserved and requires operator reconciliation'

new_case symlink_state
ln -s "$CASE/var/lib/lampos-eyes" "$STATE"
if apply; then exit 1; fi
[[ ! -e $CASE/mock-calls ]]
pass 'symlink state destination refused without a service call'

new_case nested_state
STATE=$CASE/var/lib/lampOS/voice/onboarding/retention
if apply; then exit 1; fi
[[ ! -e $CASE/mock-calls && ! -e $STATE ]]
grep -qx baseline-progress "$CASE/var/lib/lampOS/voice/onboarding/progress.json"
pass 'nested retention cannot recursively copy or move its own backup'

new_case partial_dropin
apply
drop=$(find "$CASE/run/systemd/system/lamp-voice.service.d" -name 'zz-setup-walk-*.conf')
printf '[Service]\nEnvironment=' >"$drop"
restore
assert_baseline
grep -qx 'Environment=' "$STATE/removed-dropins/lamp-voice.service.conf"
pass 'interrupted exclusive drop-in write is retained and restored'

new_case running_mismatch
printf 'different running build\n' >"$CASE/proc/41/exe"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'running versus installed baseline mismatch refuses before mutation'

new_case missing_cloud_pin
cp "$CASE/bundle/SHA256SUMS" "$CASE/original-SHA256SUMS"
sed '/lamp-cloud/d' "$CASE/original-SHA256SUMS" >"$CASE/bundle/SHA256SUMS"
if apply; then exit 1; fi
[[ ! -e $CASE/mock-calls ]]
pass 'all three components require explicit source-bundle pins'

new_case cloud_start_failure
touch "$CASE/fail-cloud-start"
if apply; then exit 1; fi
[[ ! -e $STATE/APPLIED && -e $STATE/RESTORED ]]
assert_baseline
[[ $(cat "$CASE/service/lamp-cloud.service.active") == active ]]
pass 'Cloud startup failure restores all three components and their setup state'

new_case cloud_marker_restore_failure
apply
printf 'trial-cloud-done\n' >"$CASE/var/lib/lampos-cloud/onboarding-done"
touch "$CASE/fail-cloud-restore"
if restore; then exit 1; fi
restore
assert_baseline
grep -qx trial-cloud-done "$STATE/posttrial/5"
[[ -n $(find "$STATE/posttrial" -type f -name 'partial-*' -print) ]]
pass 'interrupted regular-file restoration retains Cloud markers and partial data'

new_case cloud_markers_absent
mv "$CASE/var/lib/lampos-cloud/onboarding-done" "$CASE/seed-cloud-done"
mv "$CASE/var/lib/lampos-cloud/onboarding-step" "$CASE/seed-cloud-step"
apply
printf 'trial-cloud-done\n' >"$CASE/var/lib/lampos-cloud/onboarding-done"
printf 'trial-cloud-step\n' >"$CASE/var/lib/lampos-cloud/onboarding-step"
restore
[[ ! -e $CASE/var/lib/lampos-cloud/onboarding-done && ! -e $CASE/var/lib/lampos-cloud/onboarding-step ]]
grep -qx trial-cloud-done "$STATE/posttrial/5"
grep -qx trial-cloud-step "$STATE/posttrial/6"
grep -qx baseline-rotated "$CASE/var/lib/lampos-cloud/rotated.json"
pass 'initially absent Cloud markers remain absent after retained restore'

new_case active_legacy
printf 'active\n' >"$CASE/service/os-server.service.active"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'Cloud pre-hook cannot be used to stop an active legacy service'

new_case unknown_cloud_hook
touch "$CASE/bad-cloud-hook"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'only the existing known Cloud pre-hook is accepted'

new_case extra_cloud_hook
touch "$CASE/extra-cloud-hook"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'a second pre-hook is refused regardless of its separator'

new_case cloud_post_hook
touch "$CASE/cloud-post-hook"
if apply; then exit 1; fi
! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
pass 'an unknown startup post-hook is refused before any service changes'

new_case product_exit_notes_and_simple_call
for unit in lamp-eyes.service lamp-cloud.service lamp-voice.service; do product_exit_note "$unit"; done
printf '[Service]\nEnvironment=LAMP_SIMPLE_CALL=on\n' >"$CASE/run/systemd/system/lamp-voice.service.d/zz-simple-call-1129.conf"
apply
[[ -f $STATE/APPLIED ]]
grep -q '^LAMP_SIMPLE_CALL=on ' "$STATE/catalog/lamp-voice.service.environment"
restore
assert_baseline
for unit in lamp-eyes.service lamp-cloud.service lamp-voice.service; do
  cmp "$HERE/../deploy/product/exit-note.conf" "$CASE/etc/systemd/system/$unit.d/exit-note.conf"
  cmp "$CASE/service/$unit.stop-post-ex" "$STATE/catalog/$unit.stop-post-ex"
  grep -qx no "$STATE/catalog/$unit.need-daemon-reload"
done
grep -qx 'Environment=LAMP_SIMPLE_CALL=on' "$CASE/run/systemd/system/lamp-voice.service.d/zz-simple-call-1129.conf"
pass 'product exit-note hooks on all three services and simple-call drop-in survive apply and restore'

new_case v1_baseline_policy
argv=$(cat "$CASE/service/lamp-voice.service.exec-argv")
voice_argv "${argv/--turn-taking duplex/--turn-taking v1-baseline}"
apply
grep -qx v1-baseline "$STATE/catalog/lamp-voice.service.turn-taking"
restore
assert_baseline
pass 'explicit v1-baseline policy supports apply and restore without changing ExecStart'

for variant in absent vad_only unknown missing_value duplicate conflicting equals_form option_terminator argument_expansion specifier_expansion disk_mismatch disk_missing disk_duplicate disk_reset; do
  new_case "voice-policy-$variant"
  argv=$(cat "$CASE/service/lamp-voice.service.exec-argv")
  case $variant in
    absent) argv=${argv/ --turn-taking duplex/} ;;
    vad_only) argv=${argv/--turn-taking duplex/--turn-taking vad-only} ;;
    unknown) argv=${argv/--turn-taking duplex/--turn-taking future-policy} ;;
    missing_value) argv=${argv/ --turn-taking duplex/}; argv="$argv --turn-taking" ;;
    duplicate) argv="$argv --turn-taking duplex" ;;
    conflicting) argv="$argv --turn-taking v1-baseline" ;;
    equals_form) argv=${argv/--turn-taking duplex/--turn-taking=duplex} ;;
    option_terminator) argv=${argv/--turn-taking duplex/-- --turn-taking duplex} ;;
    argument_expansion) argv="$argv "'$UNREVIEWED_VOICE_ARGUMENTS' ;;
    specifier_expansion) argv="$argv %X" ;;
  esac
  voice_argv "$argv"
  case $variant in
    disk_mismatch) printf '[Service]\nExecStart=%s\n' "${argv/--turn-taking duplex/--turn-taking v1-baseline}" >"$CASE/units/lamp-voice.service" ;;
    disk_missing) printf '[Service]\nExecStart=%s\n' "${argv/ --turn-taking duplex/}" >"$CASE/units/lamp-voice.service" ;;
    disk_duplicate) printf 'ExecStart=%s\n' "$argv" >>"$CASE/units/lamp-voice.service" ;;
    disk_reset) printf 'ExecStart=\n' >>"$CASE/units/lamp-voice.service" ;;
  esac
  if apply; then exit 1; fi
  grep -qx 'setup-walk-trial: Voice requires one matching loaded and disk --turn-taking duplex or v1-baseline' "$CASE/apply.log"
  ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
  [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
  assert_baseline
  pass "Voice rejects $variant policy before stopping or preparing the trial"
done

for variant in unavailable empty wrong_signature absent_command extra_command wrong_path wrong_argv0 flags wrong_argc quoted_space escaped_word newline bad_status legacy_mismatch typed_mismatch; do
  new_case "voice-exec-start-ex-$variant"
  effective=$CASE/service/lamp-voice.service.exec-start-ex
  value=$("$CASE/mock/busctl" --system --timeout=5s call org.freedesktop.systemd1 \
    /org/freedesktop/systemd1/unit/lamp_2dvoice_2eservice org.freedesktop.DBus.Properties Get ss \
    org.freedesktop.systemd1.Service ExecStartEx)
  read -r -a fields <<<"$value"
  argc=${fields[4]}
  case $variant in
    unavailable) touch "$CASE/service/lamp-voice.service.start-ex-read-error" ;;
    empty) value= ;;
    wrong_signature) value=${value/a\(sasasttttuii\)/a\(sasbttttuii\)} ;;
    absent_command) value='v a(sasasttttuii) 0' ;;
    extra_command) value=${value/\) 1 /\) 2 } ;;
    wrong_path) value=${value/\/opt\/lampOS\/voice\/current\/lamp-voice/\/unreviewed\/lamp-voice} ;;
    wrong_argv0) value=${value/\" $argc \"\/opt\/lampOS\/voice\/current\/lamp-voice\"/\" $argc \"\/unreviewed\/lamp-voice\"} ;;
    flags) value=${value/0 0 0 0 0 41 1 0/1 \"privileged\" 0 0 0 0 41 1 0} ;;
    wrong_argc) value=${value/\" $argc \"/\" $((argc + 1)) \"} ;;
    quoted_space) value=${value/\"--turn-taking\" \"duplex\"/\"--turn-taking duplex\"}; value=${value/\" $argc \"/\" $((argc - 1)) \"} ;;
    escaped_word) value=${value/\"--turn-taking\"/\"--turn-tak\\x69ng\"} ;;
    newline) value="$value"$'\n''unavailable' ;;
    bad_status) value=${value% *}; value="$value unknown" ;;
    legacy_mismatch)
      argv=$(cat "$CASE/service/lamp-voice.service.exec-argv")
      printf '{ path=/opt/lampOS/voice/current/lamp-voice ; argv[]=%s ; ignore_errors=no ; }\n' \
        "${argv/--turn-taking duplex/--turn-taking v1-baseline}" >"$CASE/service/lamp-voice.service.legacy-exec" ;;
    typed_mismatch) value=${value/\"duplex\"/\"v1-baseline\"} ;;
  esac
  printf '%s\n' "$value" >"$effective"
  if apply; then exit 1; fi
  grep -q '^setup-walk-trial: \(Voice requires one matching loaded and disk --turn-taking duplex or v1-baseline\|cannot read Voice ExecStartEx\)$' "$CASE/apply.log"
  ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
  [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
  assert_baseline
  pass "Voice rejects $variant typed command evidence before stopping or preparing the trial"
done

for unit in lamp-eyes.service lamp-cloud.service lamp-voice.service; do
  for variant in wrong_path wrong_unit extra_argument not_ignored extra_hook_space extra_hook_newline missing_privilege raw_reset unloaded_hook missing_source; do
    new_case "${unit%.service}-$variant"
    product_exit_note "$unit"
    hook=$CASE/etc/systemd/system/$unit.d/exit-note.conf
    effective=$CASE/service/$unit.stop-post
    post=$(cat "$effective")
    case $variant in
      wrong_path) post=${post/\/opt\/lampOS\/cloud\/current\/lamp-cloud/\/unreviewed\/lamp-cloud} ;;
      wrong_unit) post=${post/exit-note $unit/exit-note lamp-name.service} ;;
      extra_argument) post=${post/exit-note $unit/exit-note $unit extra} ;;
      not_ignored) post=${post/ignore_errors=yes/ignore_errors=no} ;;
      extra_hook_space) post="$post { path=/usr/bin/false ; argv[]=/usr/bin/false ; ignore_errors=yes ; }" ;;
      extra_hook_newline) post="$post"$'\n''{ path=/usr/bin/false ; argv[]=/usr/bin/false ; ignore_errors=yes ; }' ;;
      missing_privilege) printf '[Service]\nExecStopPost=-/opt/lampOS/cloud/current/lamp-cloud exit-note %%n\n' >"$hook" ;;
      raw_reset) printf 'ExecStopPost=\nExecStopPost=-+/opt/lampOS/cloud/current/lamp-cloud exit-note %%n\n' >>"$hook" ;;
      unloaded_hook) post= ;;
      missing_source) mv "$hook" "$CASE/retained-exit-note.conf" ;;
    esac
    printf '%s\n' "$post" >"$effective"
    # Refusal must happen before this operator kit can quiesce any service.
    if apply; then exit 1; fi
    grep -qx "setup-walk-trial: unreviewed ExecStopPost: $unit" "$CASE/apply.log"
    ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
    [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
    assert_baseline
    pass "$unit rejects $variant before stopping a service"
  done
done

for unit in lamp-eyes.service lamp-cloud.service lamp-voice.service; do
  for variant in stale_privilege missing_ignore extra_flag wrong_ex_path wrong_ex_unit extra_ex_argument extra_ex_command wrong_signature empty_ex wrong_count bad_status legacy_empty; do
    new_case "${unit%.service}-$variant"
    product_exit_note "$unit"
    effective=$CASE/service/$unit.stop-post-ex
    post=$(cat "$effective")
    case $variant in
      # The original review case: disk and legacy view are still approved,
      # but the loaded complete flags do not contain the privileged bit.
      stale_privilege) post=${post/2 \"ignore-failure\" \"privileged\"/1 \"ignore-failure\"} ;;
      missing_ignore) post=${post/2 \"ignore-failure\" \"privileged\"/1 \"privileged\"} ;;
      extra_flag) post=${post/2 \"ignore-failure\" \"privileged\"/3 \"ignore-failure\" \"privileged\" \"no-env-expand\"} ;;
      wrong_ex_path) post=${post/\/opt\/lampOS\/cloud\/current\/lamp-cloud/\/unreviewed\/lamp-cloud} ;;
      wrong_ex_unit) post=${post/\"$unit\"/\"lamp-name.service\"} ;;
      extra_ex_argument) post=${post/ 3 / 4 }; post=${post/\"$unit\"/\"$unit\" \"extra\"} ;;
      extra_ex_command) post=${post/\) 1 /\) 2 }; post="$post ${post#* 2 }" ;;
      wrong_signature) post=${post/a\(sasasttttuii\)/a\(sasbttttuii\)} ;;
      empty_ex) post= ;;
      wrong_count) post=${post/\) 1 /\) 0 } ;;
      bad_status) post=${post% *}; post="$post unknown" ;;
      legacy_empty) : >"$CASE/service/$unit.stop-post" ;;
    esac
    printf '%s\n' "$post" >"$effective"
    if apply; then exit 1; fi
    grep -qx "setup-walk-trial: unreviewed ExecStopPost: $unit" "$CASE/apply.log"
    ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
    [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
    assert_baseline
    pass "$unit rejects $variant in loaded complete hook evidence before stopping"
  done
  for variant in reload_needed reload_unknown reload_empty reload_read_error ex_read_error empty_unavailable_ex; do
    new_case "${unit%.service}-$variant"
    # These have no hook: unknown evidence must not masquerade as an empty one.
    case $variant in
      reload_needed) printf 'yes\n' >"$CASE/service/$unit.need-daemon-reload" ;;
      reload_unknown) printf 'unknown\n' >"$CASE/service/$unit.need-daemon-reload" ;;
      reload_empty) : >"$CASE/service/$unit.need-daemon-reload" ;;
      reload_read_error) touch "$CASE/service/$unit.reload-read-error" ;;
      ex_read_error) touch "$CASE/service/$unit.ex-read-error" ;;
      empty_unavailable_ex) : >"$CASE/service/$unit.stop-post-ex" ;;
    esac
    if apply; then exit 1; fi
    grep -q '^setup-walk-trial: \(unit requires reload or reload state is unknown\|cannot read NeedDaemonReload\|cannot read ExecStopPostEx\|unreviewed ExecStopPost\):' "$CASE/apply.log"
    ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
    [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
    assert_baseline
    pass "$unit refuses $variant before stopping even without a hook"
  done
done

printf 'PASS: %s generated cases; no real systemctl, network, installation or device used.\n' "$passed"
