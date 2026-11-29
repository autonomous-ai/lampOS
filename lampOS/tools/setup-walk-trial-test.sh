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
        printf '{ path=%s ; argv[]=%s %s ; ignore_errors=no ; }\n' "$path" "$path" "$args" ;;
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
product_exit_note() {
  local unit=$1 path=/opt/lampOS/cloud/current/lamp-cloud
  mkdir -p "$CASE/etc/systemd/system/$unit.d"
  cp "$HERE/../deploy/product/exit-note.conf" "$CASE/etc/systemd/system/$unit.d/exit-note.conf"
  printf '{ path=%s ; argv[]=%s exit-note %s ; ignore_errors=yes ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }\n' \
    "$path" "$path" "$unit" >"$CASE/service/$unit.stop-post"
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
done
grep -qx 'Environment=LAMP_SIMPLE_CALL=on' "$CASE/run/systemd/system/lamp-voice.service.d/zz-simple-call-1129.conf"
pass 'product exit-note hooks on all three services and simple-call drop-in survive apply and restore'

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
    if apply; then exit 1; fi
    grep -qx "setup-walk-trial: unreviewed ExecStopPost: $unit" "$CASE/apply.log"
    ! grep -qE -- '--no-block (start|stop)' "$CASE/mock-calls"
    [[ ! -e $STATE/PREPARED && ! -e $STATE/BACKUP_COMPLETE ]]
    assert_baseline
    pass "$unit rejects $variant before stopping a service"
  done
done

printf 'PASS: %s generated cases; no real systemctl, network, installation or device used.\n' "$passed"
