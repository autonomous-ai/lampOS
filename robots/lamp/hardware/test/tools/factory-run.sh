#!/usr/bin/env bash
# factory-run.sh — one lamp's whole factory run, on the lamp itself, with no
# one at a console: started by factory-lamp.sh (systemd-run), it says every
# step on the lamp's speaker and keeps its results on the lamp, so the Mac
# can leave for the next lamp at once.
#
#   factory-run.sh unset ID      lamp not set up: checks (r2, 4b, 4e–4g; 4i
#                                the card, judged at the end), the
#                                servos calibrated when any is new or
#                                replaced (servo-calibrate.py, spoken; the
#                                reset button ends it, every press recorded),
#                                head onto its stop (head-nudge.py), step 1
#                                (the arm stand), every input in one window
#                                (input-check.py: head pads, button, reset,
#                                privacy), step 3 (the key), 4d (--gaze),
#                                4h the arm stress test (servo-stress.py,
#                                SERVO_STRESS_MIN minutes, default 25, or 5
#                                with BODY_V2=yes; 0 records it as not run,
#                                never a pass; BODY_V2=yes: lamp body v2's
#                                lower and high stands)
#   factory-run.sh selftest ID   lamp set up from the app: step 4 (4c4), the
#                                ring judged within 4 s, not checked allowed
#                                only for touch_by_hand and storage (#3530);
#                                4i the card; with RESET=yes a
#                                passed lamp is reset for packing, after its
#                                record is written, as steps.sh resets it
#   factory-run.sh note ID K=V…  set keys in the record (used before a reset)
#
# On the lamp, in /var/lib/lamp-test (outside the reset's wipe list, so it
# survives the 5 s reset):
#   factory.env         the record: KEY=value, every result of every run
#   factory-run.log     everything the steps printed
#   history/            every run's own copy: its record, its part of the log and
#                       the files its steps wrote (the next run writes over those)
#   factory-run.status  RUNNING <step> | PASS <mode> | FAIL <mode>: <why>
#
# The ring: a colour drawn within 4 s passes (the hardware lead, 27 Oct);
# when lamp-selftest fails only the ring (it allows 1 s), ring-check.py
# decides it.
#
# The main board is HAT v1 or HAT v2, read at the start (input-check.py
# --detect, recorded as HAT=); on v2 the prompts play on its speaker (the
# ReSpeaker Lite, or the basic variant's USB DAC)
# for this run only, the inputs are v2's lines, and the pins file is left as
# it is (lampOS reads v1's), but for its privacy section: v2's is recorded
# (PRIVACY_MAP) and written from V2_PRIVACY_FROM_BUILD on (PRIVACY_PINS).
# A passed v2 unset run ends with hatv2/hatv2-setup.sh (HATV2_*): what the
# lamp needs to run lampOS until lampOS has v2 support (#9865).
#
# Needs in /home/orangepi: steps.sh, factory-voice.py, head-nudge.py,
# input-check.py, ring-check.py, servo-calibrate.py, servo-stress.py,
# device-tests.sh, hatv2/; the prompts in /var/lib/lamp-test/prompts.
# Each unset and selftest run, pass or fail, ends by sending the record to the
# Device Tests API (device-tests.sh; the key in /run/lamp-test, never kept).
# As root.
set -uo pipefail

MODE=${1:-}; ID=${2:-}
DIR=/var/lib/lamp-test; HOME_DIR=/home/orangepi
REC=$DIR/factory.env; LOG=$DIR/factory-run.log; STATUS=$DIR/factory-run.status
GAZE=${GAZE:-755,555}; NUDGE_TARGET=${NUDGE_TARGET:-2010}
PINS=/etc/lampOS/controls/controls-pins.json; ENV_FILE=/etc/lampOS/body/lamp.env
# The first lampOS build whose lamp-controls takes HAT v2's privacy section
# (PL9 HIGH muted, below): 19998 (#9964). Empty: recorded, never written.
V2_PRIVACY_FROM_BUILD=${V2_PRIVACY_FROM_BUILD-19998}
export V2_PRIVACY_FROM_BUILD   # hatv2-setup.sh reads it too
[[ $MODE == unset || $MODE == selftest || $MODE == note ]] && [[ $ID =~ ^[0-9a-f]{4}$ ]] || { sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
mkdir -p "$DIR"
exec >>"$LOG" 2>&1
cd "$HOME_DIR" || exit 2

say() { echo "[$(date '+%F %T')] factory-run: $*"; }
status() { echo "$*" > "$STATUS"; say "status: $*"; }
speak() { [[ -f $DIR/prompts/$1.wav ]] && aplay -q -D device_speaker "$DIR/prompts/$1.wav" 2>/dev/null; }
# The lamp says which one it is, "Lamp, 9, 5, 1, 3", before and after its calibration (kyle-aus 16 Dec: ten lamps on one
# bench). Joined here from one prompt a character, the silence round each cut short; a prompt missing: nothing is said.
speak_id() {
  python3 - "$DIR/prompts" "$ID" 2>/dev/null <<'PY' && speak lamp_id
import array, sys, wave
folder, lamp = sys.argv[1:]; out = array.array("h"); rate = 24000
for part in ["lamp", *lamp]:
    with wave.open(f"{folder}/factory_id_{part}.wav") as w:
        rate = w.getframerate(); pcm = array.array("h", w.readframes(w.getnframes()))
    loud = [i for i, v in enumerate(pcm) if abs(v) > 300] or [0]
    pad = rate // 50
    out += pcm[max(0, loud[0] - pad):loud[-1] + pad]; out.extend([0] * (rate // 8))
with wave.open(f"{folder}/lamp_id.wav", "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate); w.writeframes(out.tobytes())
PY
}
# Set KEY=value lines in the record, replacing a key already there.
rec() {
  local kv key
  touch "$REC"
  for kv in "$@"; do
    key=${kv%%=*}
    grep -v "^$key=" "$REC" > "$REC.new"; echo "$kv" >> "$REC.new"; mv "$REC.new" "$REC"
  done
  chmod 0644 "$REC"
}
fail() { rec "RESULT_${MODE^^}=FAIL: $*" "RESULT_${MODE^^}_AT=$(date '+%F %T %z')"; status "FAIL $MODE: $*"; speak factory_failed; exit 1; }
# steps.sh under factory-voice: spoken, and each question answered after "Starting in five seconds".
steps() { python3 "$HOME_DIR/factory-voice.py" --auto "$@" </dev/null; }
# 4i, the card (kyle-aus, 17 Dec): lamp-1dd6's card held the image with 97 files
# wrong (its eyes' and ears' models, lamp-phonon, two voice models, 92 system
# files) and passed this run, whose camera check (4b) does not start the eyes.
# card_start runs `dpkg --verify` in the background at idle priority (16 s on
# lamp-3595); card_check fails the run on a file Debian's packages own outside
# /etc that no longer matches its checksum (settings under /etc and the
# image's missing *.dpkg-dist files are the image's own, the same on every
# lamp), on a lampOS model that did not match its pinned SHA256 this boot, or
# on the eyes or the ears failed. A check that could not run fails too.
CARD_VERIFY=$DIR/card-verify.txt; CARD_PID=""
card_start() {
  ( ionice -c3 nice -n 19 dpkg --verify > "$CARD_VERIFY" 2>/dev/null; echo "rc=$?" >> "$CARD_VERIFY" ) &
  CARD_PID=$!
}
card_check() {
  local pin failed bad u
  status "RUNNING 4i the card"
  pin=$(journalctl -b --no-pager -o cat 2>/dev/null | grep -E "does not match the pinned SHA256|invalid_model" | sort -u | head -3)
  [[ -z $pin ]] || fail "the card (4i): a lampOS model does not match its pinned SHA256: ${pin//$'\n'/; }"
  failed=""; for u in lamp-eyes lamp-ears pai-eyes pai-ears; do systemctl is-failed -q "$u" 2>/dev/null && failed="$failed $u"; done
  [[ -z $failed ]] || fail "the card (4i):$failed failed (journalctl -u for why)"
  [[ -n $CARD_PID ]] && wait "$CARD_PID"
  [[ $(tail -1 "$CARD_VERIFY" 2>/dev/null) == rc=0 ]] || fail "the card (4i): dpkg --verify did not run ($(tail -1 "$CARD_VERIFY" 2>/dev/null))"
  bad=$(awk '$1 != "missing" && $NF ~ /^\/(usr|bin|sbin|lib)\// {print $NF}' "$CARD_VERIFY" | head -5)
  [[ -z $bad ]] || fail "the card (4i): system files do not match their packages: ${bad//$'\n'/ }"
  rec "CARD_4I=PASS models, eyes, ears and system files as installed"
}

if [[ $MODE == note ]]; then
  shift 2; rec "$@"; say "noted: $*"; exit 0
fi

rec "LAMP_ID=$ID" "HOSTNAME=$(hostname)" \
    "BUILD=$(jq -r .installed.sequence /var/lib/lampos-update/state.json)" \
    "BUILD_COMMIT=$(jq -r .installed.commit /var/lib/lampos-update/state.json)" \
    "STEPS_SHA=$(sha256sum "$HOME_DIR/steps.sh" | cut -c1-64)"
say "start $MODE on $(hostname), lamp $ID"
[[ $(hostname) == "lamp-$ID" ]] || fail "this lamp is $(hostname), not lamp-$ID"
# Each network interface's MAC address, kept with the record (kyle-aus 30 Nov:
# the team traces a lamp by its MAC as well as its name).
for n in wlan0 end0 eth0; do
  [[ -r /sys/class/net/$n/address ]] && rec "MAC_${n^^}=$(cat /sys/class/net/$n/address)"
done
# The record goes to the Device Tests API when the run ends, however it ends.
began_run=$(date +%s); reported=""; log_from=$(wc -l < "$LOG")
report() {
  [[ -n $reported ]] && return; reported=yes
  local overall=fail out
  case $(sed -n "s/^RESULT_${MODE^^}=//p" "$REC") in
    PASS) overall=pass ;;
    "PARTLY TESTED"*) overall=partial ;;
  esac
  if [[ -f $HOME_DIR/device-tests.sh ]]; then
    out=$(bash "$HOME_DIR/device-tests.sh" "$MODE" "$overall" "$began_run" 2>&1)
    say "$out"; [[ $out == DEVICE_TESTS_SENT=* ]] && rec "$(tail -1 <<<"$out")"
  else
    rec "DEVICE_TESTS_SENT=no (no $HOME_DIR/device-tests.sh)"
  fi
  keep_run "$overall"
}
# This run's own copy on the lamp (kyle-aus, 10 Dec): the next run writes over
# the record. results.py brings it to the bench Mac.
keep_run() {
  local f to; to=$DIR/history/$(date -d "@$began_run" +%Y%m%d-%H%M%S)-$MODE-$1
  mkdir -p "$to" && cp -p "$REC" "$to/" && echo "$began_run" > "$to/began" || { say "WARN this run is not kept in $to"; return; }
  tail -n +"$((log_from + 1))" "$LOG" > "$to/factory-run.log"
  for f in input-check.out servo-stress.log cal-touch.json; do
    [[ -f $DIR/$f ]] && (( $(stat -c %Y "$DIR/$f") >= began_run )) && cp -p "$DIR/$f" "$to/"
  done
  sync
}
trap report EXIT

if [[ $MODE == selftest ]]; then
  status "RUNNING 4c4 self-test"
  [[ -e /var/lib/lampos-setup/done ]] || fail "not set up from the app: step 4 runs on a set-up lamp"
  card_start
  began=$(date +%s)
  # steps.sh's reset question is answered no: this decides the ring and
  # resets the lamp itself, the way steps.sh would.
  steps --decline-reset -- ./steps.sh --unit-id "$ID" --write --from 4
  latest=$(ls -t /var/lib/lampOS/selftest/*.json 2>/dev/null | grep -v latest | head -1)
  [[ -n $latest && $(stat -c %Y "$latest") -ge $began ]] || fail "step 4 did not run the self-test (see the log)"
  parts() { jq -r --arg v "$1" '[.. | objects | select(.verdict? == $v and (.part // "") != "" and .part != "selftest") | .part] | join(",")' "$latest"; }
  failed=$(parts fail); unchecked=$(parts not_checked)
  rec "SELFTEST_FAILED=${failed:-none}" "SELFTEST_NOT_CHECKED=${unchecked:-none}" "SELFTEST_RECORD=$latest"
  # The ring: the hardware lead accepts a colour drawn within 4 s (#3530,
  # 27 Oct); lamp-selftest allows 1 s. When it is the only failed part,
  # ring-check.py decides it.
  if [[ $failed == ring ]]; then
    status "RUNNING ring within 4 s"
    out=$(python3 "$HOME_DIR/ring-check.py" 2>&1); rc=$?; echo "$out"
    mapfile -t ring < <(sed -n 's/^RECORD //p' <<<"$out"); rec "${ring[@]}"
    [[ $rc == 0 ]] && failed="" || fail "ring: $(sed -n 's/^RECORD RING=//p' <<<"$out")"
  fi
  [[ -z $failed ]] || fail "self-test failed: $failed"
  # Not checked counts as a pass only for the parts #3530 allows (no person
  # touched in its own window: input-check.py recorded the inputs; the
  # kernel's log rotated). Any other part not checked (head_move while the
  # lamp listens or a joint is warm, the speaker, the camera) is run again,
  # never reset and packed (hw-agent2nd on gray, 27 Oct).
  allowed=",${ALLOWED_NOT_CHECKED:-touch_by_hand,storage},"
  other=""; IFS=, read -ra seen_parts <<<"$unchecked"
  for part in ${seen_parts[@]+"${seen_parts[@]}"}; do [[ $allowed == *",$part,"* ]] || other="${other:+$other,}$part"; done
  [[ -z $other ]] || fail "not checked: $other (only ${ALLOWED_NOT_CHECKED:-touch_by_hand,storage} may be): let the lamp rest and run step 4 again"
  card_check
  rec "FACTORY_4C4=PASS" "RESULT_SELFTEST=PASS" "RESULT_SELFTEST_AT=$(date '+%F %T %z')"
  if [[ ${RESET:-no} != yes ]]; then
    status "PASS selftest (not reset: RESET=yes resets it for packing)"; exit 0
  fi
  # As steps.sh resets after a passed step 4: the lamp stopped first and each
  # part waited on (a part writing as it stops wrote back into what the reset
  # had just emptied, lamp-29e7 on 26 Oct), the path unit first, then
  # lamp-setup's reset-now in a unit of its own, which reboots into setup.
  status "RUNNING reset"
  listed=$(systemctl show -p ConsistsOf --value lampos.target) || fail "the lamp's parts could not be read to stop them before the reset"
  read -ra lamp_parts <<<"$listed"
  systemctl stop lampos-setup-done.path && systemctl stop lampos.target ${lamp_parts[@]+"${lamp_parts[@]}"} \
    || fail "the lamp could not be stopped before the reset"
  rec "RESET=started $(date '+%F %T %z')"
  report                                     # while the lamp is still online
  status "PASS selftest, resetting"
  speak factory_resetting
  systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot \
    /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable \
    || fail "could not start the reset: hold the button 5 s"
  exit 0
fi

# unset
status "RUNNING checks"
# The voice holds the C-Media speaker (device_speaker), so every prompt failed
# "Device or resource busy" while it ran (build 10824 runs it unset, lamp-9224
# 9 Nov): it is stopped for the run and started again at the end, pass or fail.
voice_on=no; input_pid=""
# Called again after the speaker step: restarting lamp-cmedia-speaker brings
# the voice back within seconds (lamp-9224, 9 Nov).
quiet_voice() { systemctl is-active -q lamp-voice && { voice_on=yes; systemctl stop lamp-voice; }; }
quiet_voice
amp_pid=""                                  # HAT v2: the amp's holder
V2_OWN=(); v2_setup_done=no                 # HAT v2: the lamp's own holders of v2's lines
# lamp-body leaves all five servos holding when it is stopped, by design: the
# person at the pads fought the motors (lamp-fd08, 10 Dec), and a base held
# after a failed run went from 38 to 53 C in 2 min (lamp-1dd6, 9 Dec).
release_servos() {
  local out
  [[ $(systemctl is-active lamp-body) =~ ^(inactive|failed)$ ]] || return 0
  out=$(timeout 15 python3 "$HOME_DIR/servo-calibrate.py" release 2>&1) && rec "SERVO_RELEASED=yes" || rec "SERVO_RELEASED=NO: $(tail -1 <<<"$out")"
  say "$out"
}
cleanup() {
  [[ -n $input_pid ]] && { kill -INT "$input_pid" 2>/dev/null; wait "$input_pid" 2>/dev/null; }
  release_servos
  # the holder sets line 37 high (amp muted) as it ends
  [[ -n $amp_pid ]] && { kill "$amp_pid" 2>/dev/null; wait "$amp_pid" 2>/dev/null; }
  # HAT v2, a run that ended before hatv2-setup.sh let them go: the lamp's own
  # holders of v2's lines back, the amp's after the run's holder let line 37 go.
  if [[ ${#V2_OWN[@]} -gt 0 && $v2_setup_done != yes ]]; then
    for u in "${V2_OWN[@]}"; do rm -f "/run/systemd/system/$u.service.d/zz-factory-hat-v2.conf"; done
    systemctl daemon-reload; systemctl start "${V2_OWN[@]}" 2>/dev/null
  fi
  # HAT v2: lamp-controls stays held off (CTL_HOLD below) and is NOT started
  # again. It reads v2's floating line 100 as v1's reset button (phantom reset
  # presses: a wipe once setup is done, #9865); it comes back with a reboot,
  # or on v2's lines when a passed run ends with hatv2-setup.sh (below).
  [[ $voice_on == yes ]] && systemctl start lamp-voice
  report                                     # this trap replaces report's own
}
trap cleanup EXIT
speak factory_run_start
# SET_UP_OK=yes: a lamp set up from the app before its factory steps
# (lamp-ee17): steps.sh stops what holds the touch lines itself; lamp-body,
# failing without lamp.env, is stopped so the servo port is free.
if [[ -e /var/lib/lampos-setup/done ]]; then
  [[ ${SET_UP_OK:-} == yes ]] || fail "already set up: the unset run is for a lamp before the app setup (SET_UP_OK=yes runs it anyway)"
  systemctl stop lamp-body; systemctl reset-failed lamp-body 2>/dev/null
  release_servos
  rec "SET_UP_BEFORE_STEPS=yes"
fi
grep -q ^country_code /etc/hostapd/hostapd.conf && fail "old image (country_code in hostapd.conf)"
# The camera by its ids on any USB port: the product's eyes take it so since
# #4074 (lamp-dbda, a63e and cb94 have it on 3-1.3.4, the rest on 3-1.1.4).
cam=""; for d in /sys/bus/usb/devices/*; do
  [[ $(cat "$d/idVendor" 2>/dev/null):$(cat "$d/idProduct" 2>/dev/null) == 01da:5875 ]] && { cam=${d##*/}; break; }
done
# /home/orangepi/NO_CAMERA_OK: test the rest of a lamp whose camera is out.
# A check left out is never a pass (the PM, 12 Dec: lamp-a180's run passed with
# no camera and counted for three days): the run ends PARTLY TESTED (below).
not_tested=()
if [[ -n $cam ]]; then rec "CAMERA_4B=PASS $cam 01da:5875"
elif [[ -e /home/orangepi/NO_CAMERA_OK ]]; then rec "CAMERA_4B=FAIL no camera, rest tested anyway"; say "WARN no camera (4b): testing the rest"
  not_tested+=("the camera (4b): none on USB, NO_CAMERA_OK")
else fail "no camera 01da:5875 on any USB port (4b)"; fi
# The stable feed: its CDN mirror (#6256 F2) or the GitHub release it mirrors
systemctl cat lamp-update | grep -Eq 'cdn\.autonomous\.ai/lampos/stable/|releases/download/lampos-stable/' && rec "UPDATE_CHANNEL_4F=PASS the stable feed" || fail "lamp-update is not on the stable feed (4f)"
r=""; for u in bootstrap os-server hal; do systemctl is-active -q $u && r="$r $u"; done
[[ -z $r ]] && rec "V1_UNITS_4G=PASS none running" || fail "V1 units running:$r (4g)"
card_start

# The main board (kyle-aus 7 Dec): HAT v1, or HAT v2 (PCB_Lamp_Main_v2,
# robots/lamp/hardware/hat-v2), told by v2's slide switch end PL4
# (input-check.py --detect; HAT=v1|v2 sets it). input-check.py and
# servo-calibrate.py read the inputs on its lines. v2 has no C-Media speaker
# (a ReSpeaker Lite, or a USB DAC on the HAT) and lampOS has no v2 audio yet:
# the speaker step below plays this run's prompts on the ReSpeaker Lite or the
# basic variant's USB DAC (the
# one before it, factory_run_start, is silent on v2).
# A lamp set up by hatv2-setup.sh before (a rerun): its own holders of v2's
# lines (37: lamp-amp-auto; PL9 and PL4: lamp-dev-privacy; PL5: lamp-hatv2-reset)
# are held off for the run, before the board is read (--detect reads PL4 and
# PL5), as lamp-controls is below; hatv2-setup.sh lets them go on a pass,
# cleanup on a fail. Only such a lamp has these units.
V2_OWN=()
for u in lamp-amp-auto lamp-dev-privacy lamp-hatv2-reset; do
  systemctl cat "$u.service" >/dev/null 2>&1 || continue
  hold=/run/systemd/system/$u.service.d/zz-factory-hat-v2.conf
  mkdir -p "${hold%/*}"
  printf '%s\n' "# factory-run.sh (HAT v2): held off for the run" "[Unit]" "ConditionPathExists=/run/lamp-test/hat-v2-controls-never" >"$hold"
  V2_OWN+=("$u")
done
if (( ${#V2_OWN[@]} )); then
  systemctl daemon-reload
  systemctl stop "${V2_OWN[@]}" || fail "HAT v2: ${V2_OWN[*]} did not stop: they hold v2's lines"
  rec "V2_OWN_HELD=${V2_OWN[*]} (a lamp set up for v2 before: held off for the run)"
fi
out=$(python3 "$HOME_DIR/input-check.py" --detect 2>&1); rc=$?; echo "$out"
HAT=$(sed -n 's/^HAT=\(v[12]\) .*/\1/p' <<<"$out" | head -1)
[[ $rc == 0 && -n $HAT ]] || fail "the main board is neither v1 nor v2: $(tail -1 <<<"$out") (HAT=v1|v2 sets it)"
export HAT
rec "$(grep -m1 '^HAT=' <<<"$out")"

# The speaker's hardware level, kept across boots (100%, kyle-aus 23 Nov, for
# the new mass-production speaker, which is quieter than the old one: lamp-321f
# was right at 100% here plus lamp volume 100; it was 75% from 3 Nov), and
# set first, before the inputs (4 Nov), so a run that fails on an input still
# leaves the level set. lamp-cmedia-speaker pins the C-Media "Speaker" at step 9 at every boot, so
# alsactl store cannot hold a level. A drop-in replaces that pin with
# SPEAKER_LEVEL and keeps the unit's other ExecStart lines (the first PCM
# open that makes the softvol control). Delete the drop-in for the default.
status "RUNNING speaker level"
SPEAKER_LEVEL=${SPEAKER_LEVEL:-100%}
# The lamp volume (the softvol over -30..0 dB, 0-100) at the top too, kept by
# alsactl store; LAMP_VOLUME=70 for a lamp with the old, louder speaker.
LAMP_VOLUME=${LAMP_VOLUME:-100}
if [[ $HAT == v1 ]]; then
  SPK_UNIT=lamp-cmedia-speaker.service
  SPK_DROPIN=/etc/systemd/system/$SPK_UNIT.d/zz-factory-speaker.conf
  systemctl cat "$SPK_UNIT" >/dev/null 2>&1 || fail "no $SPK_UNIT: the speaker level cannot be kept"
  mkdir -p "${SPK_DROPIN%/*}"
  # At boot the unit can run before udev names the card device_cmedia
  # ("Invalid card number", lamp-b626 3 Nov: the level stayed at the card's
  # power-on 46%), so it waits up to 15 s for the name first.
  { echo "# factory-run.sh: the speaker at $SPEAKER_LEVEL at every boot instead of the unit's pin"
    echo "[Service]"
    echo 'ExecStartPre=/bin/sh -c "for i in $(seq 30); do [ -e /proc/asound/device_cmedia ] && exit 0; sleep 0.5; done; exit 0"'
    echo "ExecStart="
    echo "ExecStart=/usr/bin/amixer -q -c device_cmedia sset Speaker $SPEAKER_LEVEL"
    systemctl cat "$SPK_UNIT" | grep '^ExecStart=' | grep -v -e amixer -e '^ExecStart=$'
  } >"$SPK_DROPIN"
  systemctl daemon-reload
  systemctl restart "$SPK_UNIT" || fail "$SPK_UNIT failed with the speaker at $SPEAKER_LEVEL"
  spk=$(amixer -c device_cmedia sget Speaker | grep -o '\[[0-9]*%\]' | head -1 | tr -d '[]')
  [[ -n $spk ]] || fail "the speaker level cannot be read after setting $SPEAKER_LEVEL"
  rec "SPEAKER_LEVEL=$spk (asked $SPEAKER_LEVEL, $SPK_DROPIN)"
  amixer -q -c allwinnerhdmi cset name="Speaker Playback Volume" "$LAMP_VOLUME,$LAMP_VOLUME" \
    || fail "the lamp volume cannot be set to $LAMP_VOLUME"
  alsactl store 2>/dev/null
  vol=$(amixer -c allwinnerhdmi cget name="Speaker Playback Volume" | sed -n 's/.*: values=\([0-9]*\).*/\1/p')
  rec "LAMP_VOLUME=$vol (asked $LAMP_VOLUME, alsactl store)"
else
  # HAT v2 plays its prompts the way hat-v2/docs/03 (3.2, 3.3) does: the
  # ReSpeaker Lite (card Lite, 16 kHz, no mixer of its own) through the
  # softvol "HAT Volume" at LAMP_VOLUME, and the TPA3138 amp unmuted while a
  # prompt plays (MUTE_AMP, gpiochip0 line 37, low; high again after 2 s of
  # quiet). Only this run's aplay sees it: an aplay first on PATH gives it a
  # HOME whose .asoundrc replaces device_speaker; lampOS's /etc/asound.conf is
  # not touched. lamp-controls holds line 37 as a v1 pad on v2, so it is
  # held off for the rest of this boot (cleanup above).
  # The basic variant (the handoff's asound.conf.basic) has a USB DAC in the
  # ReSpeaker's place, driving the same amp. hatv2/dac.sh finds it on every run,
  # whatever its make (the one USB card that plays and is not the camera or the
  # voice mic; so far the AB17X, 001f:0b23), and names it lamp_dac. The prompts
  # play there, through a softvol on the HDMI card at LAMP_VOLUME as lampOS's
  # speaker will (asound-basic.conf), the DAC's own level (if it has one) at
  # 100%, and the amp unmuted while lamp_dac plays.
  V2_AUDIO=$DIR/hat-v2-audio
  mkdir -p "$V2_AUDIO/bin"
  if [[ -e /proc/asound/Lite ]]; then
    V2_VARIANT=respeaker; AMP_CARD=Lite
    cat >"$V2_AUDIO/.asoundrc" <<'EOF'
# factory-run.sh (HAT v2): device_speaker on the ReSpeaker Lite, as hat-v2/code/config/asound.conf.respeaker
pcm.!device_speaker { type plug slave.pcm "hat_softvol" }
pcm.hat_softvol {
    type softvol
    slave.pcm "hw:CARD=Lite,DEV=0"
    control { name "HAT Volume" card Lite }
    min_dB -45.0
    max_dB 0.0
    resolution 101
}
ctl.!device_speaker { type hw card Lite }
EOF
  else
    dac=$(bash "$HOME_DIR/hatv2/dac.sh" 2>"$V2_AUDIO/dac.err") \
      || fail "HAT v2: no ReSpeaker Lite (card Lite), and $(tail -1 "$V2_AUDIO/dac.err")"
    eval "$dac"
    V2_VARIANT=basic; AMP_CARD=lamp_dac
    cat >"$V2_AUDIO/.asoundrc" <<'EOF'
# factory-run.sh (HAT v2, basic): device_speaker on the USB DAC, as hatv2/asound-basic.conf
pcm.!device_speaker {
    type softvol
    slave.pcm { type plug slave.pcm "hw:CARD=lamp_dac,DEV=0" }
    control { name "Speaker Playback Volume" card allwinnerhdmi }
    min_dB -30.0
    max_dB 0.0
    resolution 101
}
ctl.!device_speaker { type hw card allwinnerhdmi }
EOF
  fi
  rec "HAT_V2_AUDIO=$V2_VARIANT (card $AMP_CARD$([[ $AMP_CARD == lamp_dac ]] && echo ", $DAC_NAME $DAC_USBID"))"
  printf '#!/bin/sh\nHOME=%s exec /usr/bin/aplay "$@"\n' "$V2_AUDIO" >"$V2_AUDIO/bin/aplay"
  chmod 0755 "$V2_AUDIO/bin/aplay"
  export PATH=$V2_AUDIO/bin:$PATH
  # Held off until the next boot, not only stopped: lamp-voice Wants it, and
  # input-check.py and servo-calibrate.py start again what they stopped. A
  # runtime drop-in whose condition never holds makes every start a no-op;
  # /run is emptied at boot.
  CTL_HOLD=/run/systemd/system/lamp-controls.service.d/zz-factory-hat-v2.conf
  mkdir -p "${CTL_HOLD%/*}"
  printf '%s\n' "# factory-run.sh (HAT v2): lamp-controls reads v1's lines, v2's floating line 100 as reset (#9865)" \
    "# held off until the next boot" "[Unit]" "ConditionPathExists=/run/lamp-test/hat-v2-controls-never" >"$CTL_HOLD"
  systemctl daemon-reload
  if systemctl is-active -q lamp-controls; then
    systemctl stop lamp-controls || fail "HAT v2: lamp-controls did not stop: it holds line 37 (the amp's mute)"
  fi
  systemctl start lamp-controls 2>/dev/null
  systemctl is-active -q lamp-controls && fail "HAT v2: lamp-controls could not be held off ($CTL_HOLD)"
  rec "CONTROLS=held off until the next boot (HAT v2: lampOS reads v1's lines, line 100 as reset; #9865)"
  # The holder says READY once line 37 is its own (muted); its error, if any, goes to amp.err.
  rm -f "$V2_AUDIO/amp.ready" "$V2_AUDIO/amp.err"
  AMP_CARD=$AMP_CARD READY=$V2_AUDIO/amp.ready python3 - 2>"$V2_AUDIO/amp.err" <<'EOF' &
import fcntl, glob, os, signal, struct, sys, time
def iowr(nr, size): return (3 << 30) | (size << 16) | (0xB4 << 8) | nr
req = bytearray(592)                         # struct gpio_v2_line_request
struct.pack_into("<I", req, 0, 37)           # offsets[0]: MUTE_AMP (PB5)
req[256:271] = b"factory-run-amp"            # consumer
struct.pack_into("<Q", req, 288, 1 << 3)     # config.flags: OUTPUT
struct.pack_into("<I", req, 296, 1)          # config.num_attrs
struct.pack_into("<I", req, 320, 2)          # attrs[0]: OUTPUT_VALUES
struct.pack_into("<Q", req, 328, 1)          #   1: muted
struct.pack_into("<Q", req, 336, 1)          #   mask
struct.pack_into("<I", req, 560, 1)          # num_lines
for _ in range(50):
    try:
        chip = os.open("/dev/gpiochip0", os.O_RDWR)
        try:
            fcntl.ioctl(chip, iowr(0x07, 592), req)
        finally:
            os.close(chip)
        break
    except OSError:
        time.sleep(0.1)
else:
    sys.exit("factory-run: line 37 (MUTE_AMP) stays busy: the prompts stay muted")
fd = struct.unpack_from("<i", req, 588)[0]
def mute(m): fcntl.ioctl(fd, iowr(0x0F, 16), bytearray(struct.pack("<QQ", m, 1)))
open(os.environ["READY"], "w").close()       # line 37 held, muted: the prompts can play
def end(*_):
    mute(1)
    os._exit(0)
signal.signal(signal.SIGTERM, end)
signal.signal(signal.SIGINT, end)
muted, last = 1, 0.0
while True:
    playing = False
    for path in glob.glob("/proc/asound/%s/pcm*p/sub*/status" % os.environ["AMP_CARD"]):
        try:
            with open(path) as f:
                s = f.read()
        except OSError:
            continue
        playing = playing or any(w in s for w in ("RUNNING", "PREPARED", "DRAINING"))
    now = time.monotonic()
    if playing:
        last = now
        if muted:
            mute(0)
            muted = 0
    elif not muted and now - last > 2.0:
        mute(1)
        muted = 1
    time.sleep(0.02)
EOF
  amp_pid=$!
  for _ in $(seq 80); do                     # the holder tries for 5 s
    [[ -e $V2_AUDIO/amp.ready ]] && break
    kill -0 "$amp_pid" 2>/dev/null || break
    sleep 0.1
  done
  if [[ ! -e $V2_AUDIO/amp.ready ]]; then
    kill "$amp_pid" 2>/dev/null; wait "$amp_pid" 2>/dev/null; amp_pid=""
    why=$(tail -1 "$V2_AUDIO/amp.err" 2>/dev/null)
    fail "HAT v2: the amp's mute (line 37) could not be held, the prompts would be silent: ${why:-the holder was not ready in 8 s}"
  fi
  # The softvol control comes with the first open: a second of silence, then the level.
  # A card just renamed by udev (basic: lamp_dac) can refuse its first open
  # for a moment (lamp-1baa, 10 Dec; the same open worked by hand after): 5 tries.
  opened=no
  for _ in 1 2 3 4 5; do
    aplay -q -D device_speaker -t raw -f S16_LE -r 16000 -c 2 -d 1 /dev/zero 2>"$V2_AUDIO/open.err" && { opened=yes; break; }
    sleep 1
  done
  [[ $opened == yes ]] || fail "the HAT v2 speaker ($V2_VARIANT, card $AMP_CARD) cannot be opened: $(tail -1 "$V2_AUDIO/open.err")"
  if [[ $V2_VARIANT == respeaker ]]; then
    amixer -q -c Lite sset HAT "$LAMP_VOLUME%" || fail "the HAT v2 speaker cannot be set to $LAMP_VOLUME%"
    spk=$(amixer -c Lite sget HAT | grep -o '\[[0-9]*%\]' | head -1 | tr -d '[]')
    rec "SPEAKER_LEVEL=$spk (HAT v2: ReSpeaker Lite, softvol HAT Volume, this run only)" "LAMP_VOLUME=not set (HAT v2: lampOS has no v2 audio)"
  else
    # dac.sh waited for the renamed card to answer (lamp-879b, 10 Dec: no
    # control found 1 s after the rename) and picked its playback level, if any.
    if [[ -n $DAC_CTL ]]; then
      # The AB17X can drop off USB for a second as the amp is first unmuted
      # (lamp-17f0, 10 Dec): up to 10 s for it to come back, and the drop recorded.
      tries=0
      until amixer -q -c lamp_dac sset "$DAC_CTL" 100%; do
        (( ++tries < 20 )) || fail "HAT v2: the DAC's $DAC_CTL cannot be set to 100%"
        sleep 0.5
      done
      (( tries == 0 )) || rec "DAC_DROPPED=yes: card lamp_dac gone as its level was set, back after $tries tries (0.5 s apart)"
      lvl="$(amixer -c lamp_dac sget "$DAC_CTL" | grep -o '\[[0-9]*%\]' | head -1 | tr -d '[]') (HAT v2 basic: the DAC's $DAC_CTL)"
    else
      lvl="none (HAT v2 basic: the DAC has no level of its own)"
    fi
    amixer -q -c allwinnerhdmi cset name="Speaker Playback Volume" "$LAMP_VOLUME,$LAMP_VOLUME" \
      || fail "the lamp volume cannot be set to $LAMP_VOLUME"
    vol=$(amixer -c allwinnerhdmi cget name="Speaker Playback Volume" | sed -n 's/.*: values=\([0-9]*\).*/\1/p')
    rec "SPEAKER_LEVEL=$lvl" "LAMP_VOLUME=$vol (asked $LAMP_VOLUME, softvol on the HDMI card)"
  fi
fi
sleep 5; quiet_voice
# HAT v2: which card each mic is, and that both hear, before anything moves
# (hatv2/mics.py); hatv2-setup.sh writes the mapping at the end of a passed run.
if [[ $HAT == v2 ]]; then
  status "RUNNING mics"
  mics=$(python3 "$HOME_DIR/hatv2/mics.py" 2>"$V2_AUDIO/mics.err") || fail "HAT v2: $(tail -1 "$V2_AUDIO/mics.err")"
  eval "$mics"
  rec "MIC_1=$MIC1" "MIC_2=$MIC2"
fi
speak factory_checks_done

# Servo calibration, spoken (kyle-aus 6 Nov, a replaced servo on lamp-a0ae):
# a servo still at the factory limits 0-4095 (new or replaced) is calibrated
# here, before the inputs are read, so moving the joints by hand cannot open
# the touch window. CALIBRATE=yes calibrates a calibrated lamp again. A new
# calibration moves lamp.env aside so the stand is measured afresh.
status "RUNNING servo check"
systemctl stop lamp-body 2>/dev/null; systemctl reset-failed lamp-body 2>/dev/null
release_servos
out=$(python3 "$HOME_DIR/servo-calibrate.py" check 2>&1); rc=$?; echo "$out"
mapfile -t sv < <(sed -n 's/^RECORD //p' <<<"$out"); rec "${sv[@]}"
[[ $rc == 0 || $rc == 3 ]] || fail "servo check: $(tail -1 <<<"$out")"
touch_args=()
if [[ $rc == 3 || ${CALIBRATE:-no} == yes ]]; then
  rm -f "$DIR/cal-touch.json"
  end_press="the reset button"; [[ $HAT == v2 ]] && end_press="BT_3"
  status "RUNNING servo calibration (press $end_press when done, ${CAL_SECONDS:-300} s at most)"
  speak_id
  out=$(python3 "$HOME_DIR/servo-calibrate.py" run "${CAL_SECONDS:-300}" 2>&1); rc=$?; echo "$out"
  speak_id
  mapfile -t cal < <(sed -n 's/^RECORD //p' <<<"$out"); rec "${cal[@]}"
  [[ $rc == 0 ]] || fail "servo calibration: $(sed -n 's/^RECORD SERVO_CAL=FAIL //p' <<<"$out")"
  [[ -f $ENV_FILE ]] && mv "$ENV_FILE" "$ENV_FILE.before-cal-$(date +%Y%m%d%H%M%S)"
  # The pads and buttons pressed while calibrating are the input test's
  # touches (kyle-aus 10 Nov): input-check.py then reads only its quiet window.
  [[ -s $DIR/cal-touch.json ]] && touch_args=(--touch-from "$DIR/cal-touch.json")
  sleep 10                                   # the arm folded down, as asked
else
  speak_id
  speak factory_cal_ok
  # A rerun soon after a calibration (a stand that stopped, the accel-50
  # rerun) keeps the touches made while calibrating: nothing pressed twice.
  [[ -n $(find "$DIR/cal-touch.json" -mmin -120 -size +0 2>/dev/null) ]] &&
    touch_args=(--touch-from "$DIR/cal-touch.json")
fi

# 4c2 beside 4c1 (kyle-aus 4 Nov, ~70 s a lamp): the inputs are read while
# the arm stands, so the person touches the pads and presses the buttons
# during the stand. input-check.py's touch window opens at the first touch
# (it waits up to 300 s), so nobody races the arm. INPUTS_WITH_STAND=no reads
# them after the stand, as before. A run that fails first stops it with
# SIGINT, so its finally starts lamp-controls and the voice again.
INPUT_OUT=$DIR/input-check.out
if [[ ${INPUTS_WITH_STAND:-yes} == yes ]]; then
  python3 "$HOME_DIR/input-check.py" ${touch_args[@]+"${touch_args[@]}"} >"$INPUT_OUT" 2>&1 & input_pid=$!
  # waited for by cleanup (EXIT): the unit ending kills what is left, its finally included
  say "4c2 inputs read beside the arm stand: touch the pads and press the buttons now"
fi

if ! grep -q ^BODY_POSES= "$ENV_FILE" 2>/dev/null; then
  # The speaker step's daemon-reload has systemd try lamp-body again, which
  # then waits to restart ("activating", lamp-dbd1 4 Nov) and holds step 1
  # off the servo port: stopped again here.
  systemctl stop lamp-body 2>/dev/null; systemctl reset-failed lamp-body 2>/dev/null
  status "RUNNING head rest"
  speak factory_head_rest
  rest_read() { setpriv --reuid lampos --regid lampos --init-groups -- /opt/lampOS/body/current/lamp-body-measure \
    --device /dev/ttyACM0 --unit-id "$ID" --lock-directory /run/lampos-locks/motor 2>&1 | grep -v ^BODY_POSES; }
  out=$(rest_read); echo "$out"
  if grep -q 'a head off its stop' <<<"$out"; then
    say "the head is off its stop: nudging it toward $NUDGE_TARGET"
    python3 "$HOME_DIR/head-nudge.py" --target "$NUDGE_TARGET"
    out=$(rest_read); echo "$out"
    grep -q 'a head off its stop' <<<"$out" && { speak factory_head_off; fail "the head rests off its stop after the nudge: press it down by hand"; }
  fi
  grep -q '^lamp-body-measure: ' <<<"$out" && fail "the rest read refused: $(grep '^lamp-body-measure:' <<<"$out" | head -1)"
  rec "HEAD_REST=$(grep -o 'pitch [0-9]*;' <<<"$out" | head -1 | tr -d ';')"

  status "RUNNING 4c1 arm stand"
  steps -- ./steps.sh --unit-id "$ID" --write --to 1 || fail "step 1 (the arm stand) stopped"
fi
grep -q ^BODY_POSES= "$ENV_FILE" || fail "step 1 wrote no lamp.env"
rec "$(grep ^BODY_POSES= "$ENV_FILE")" "FACTORY_4C1=PASS"

status "RUNNING 4c2 inputs"
if [[ -n $input_pid ]]; then
  wait "$input_pid"; rc=$?; input_pid=""; out=$(cat "$INPUT_OUT")
else
  out=$(python3 "$HOME_DIR/input-check.py" ${touch_args[@]+"${touch_args[@]}"} 2>&1); rc=$?
fi
echo "$out"
mapfile -t inputs < <(sed -n 's/^RECORD //p' <<<"$out")
rec "${inputs[@]}"
# Only touches that passed are kept for a rerun: lamp-17f0 got new pads (10 Dec),
# and its old ones' failed touches would have failed it again.
[[ $rc == 0 ]] || { rm -f "$DIR/cal-touch.json"; fail "inputs: $(sed -n 's/^RECORD INPUTS=//p' <<<"$out")"; }
rec "FACTORY_4C2=PASS"

# HAT v2's privacy slide (the hardware lead 9 Dec, read on lamp-9e5f): privacy
# ON is the slide's position 2, PL9 high and PL4 low (hat-v2/pinmap.md). lampOS
# reads the slide from the pins file's privacy section. Before 19998 it takes
# only v1's, chip 1 line 9 LOW muted (any other section fails the whole pins
# file), so it reads the v2 slide backwards; from 19998 (#9964) it takes the
# section as written. v2's section, PL9 HIGH muted (a lost contact or a slide
# between positions reads muted too), is recorded on every v2 lamp, and
# written into the lamp's own pins file, which updates and the reset keep,
# from V2_PRIVACY_FROM_BUILD on. lamp-controls is held off for this boot on
# v2 (above) and reads it at the next one.
if [[ $HAT == v2 ]]; then
  V2_PRIVACY='{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}'
  rec "PRIVACY_MAP=v2: privacy ON = slide position 2 (PL9 high, PL4 low): $V2_PRIVACY"
  build=$(sed -n 's/^BUILD=//p' "$REC")
  if [[ $V2_PRIVACY_FROM_BUILD =~ ^[0-9]+$ && $build =~ ^[0-9]+$ ]] && (( build >= V2_PRIVACY_FROM_BUILD )); then
    keep=$PINS.before-v2-privacy-$(date +%Y%m%d-%H%M%S)
    cp -p "$PINS" "$keep" || fail "the pins file could not be kept before the v2 privacy section"
    { jq --argjson p "$V2_PRIVACY" '.privacy = $p' "$PINS" >"$PINS.new" &&
      chmod "$(stat -c %a "$PINS")" "$PINS.new" && mv "$PINS.new" "$PINS"; } ||
      fail "the v2 privacy section could not be written into $PINS"
    jq -e --argjson p "$V2_PRIVACY" '.privacy == $p' "$PINS" >/dev/null ||
      fail "$PINS does not hold the v2 privacy section after writing it"
    rec "PRIVACY_PINS=written (lampOS $build, V2_PRIVACY_FROM_BUILD=$V2_PRIVACY_FROM_BUILD; the old file kept as $keep)"
  else
    rec "PRIVACY_PINS=not written: lampOS $build takes v1's section only, and reads this slide backwards (V2_PRIVACY_FROM_BUILD=${V2_PRIVACY_FROM_BUILD:-unset})"
  fi
fi

status "RUNNING 4c3 update key"
speak factory_key_next
steps -- ./steps.sh --unit-id "$ID" --write --from 3 --to 3 || fail "step 3 (the update key) stopped"
rec "FACTORY_4C3=PASS"

status "RUNNING 4d gaze"
speak factory_gaze
grep -q -- --gaze "$ENV_FILE" || { cp -p "$ENV_FILE" "$ENV_FILE.before-4d" && sed -i "s/^\(BODY_POSES=\".*\)\"\$/\1 --gaze $GAZE\"/" "$ENV_FILE"; }
grep -q -- "--gaze $GAZE" "$ENV_FILE" || fail "4d: --gaze $GAZE is not in lamp.env"
[[ $HAT == v2 ]] ||   # v2: the pins file is left as it is (input-check.py)
  jq -e '(.head_pads | length) >= 2 and (.head_rest | length) == (.head_pads | length)' "$PINS" >/dev/null || fail "the pins file has no head pads"
rec "$(grep ^BODY_POSES= "$ENV_FILE")" "FACTORY_4D=PASS $GAZE"

# 4h the arm stress test (kyle-aus 30 Nov): the arm stands, swings its base and
# folds for SERVO_STRESS_MIN minutes on the measured poses, so a servo that
# overheats, slips or sags shows here, not at a customer (lamp-74ff's elbow
# jumped under load on 27 Nov; lamp-a786's shoulder reached 60 C at rest after
# 16 min on 30 Nov, while lamp-dbda passed 25 min at 46 C). lamp-body is
# stopped: the test owns the servo port. SERVO_STRESS_MIN=0 skips it, recorded
# as not run, and the run ends PARTLY TESTED, never PASS.
# Lamp body v2 (kyle-aus, 18 Dec): its elbow (servo 3) carries almost no load
# on the v2 stands, so 5 min is its full stress; body v1 keeps 25.
[[ ${BODY_V2:-no} == yes ]] && STRESS_FULL=5 || STRESS_FULL=25
SERVO_STRESS_MIN=${SERVO_STRESS_MIN:-$STRESS_FULL}
if [[ $SERVO_STRESS_MIN == 0 ]]; then
  rec "SERVO_STRESS=NOT RUN (SERVO_STRESS_MIN=0)"
  not_tested+=("the arm stress (4h): SERVO_STRESS_MIN=0")
else
  status "RUNNING 4h servo stress ($SERVO_STRESS_MIN min${BODY_V2:+, BODY_V2=$BODY_V2})"
  # Lamp body v2 (kyle-aus, 14 Dec, lamp-f76a): BODY_V2=yes stresses the lower
  # and high stands (servo-stress.py says how); lamp.env keeps the measured
  # stand, which lamp-body runs.
  export BODY_V2=${BODY_V2:-no}
  speak factory_servo_stress
  [[ -f $HOME_DIR/servo-stress.py ]] || fail "no $HOME_DIR/servo-stress.py: copy the kit again (4h)"
  systemctl stop lamp-body 2>/dev/null; systemctl reset-failed lamp-body 2>/dev/null
  out=$(python3 "$HOME_DIR/servo-stress.py" "$SERVO_STRESS_MIN" 2>&1); rc=$?; echo "$out"
  mapfile -t ss < <(sed -n 's/^RECORD //p' <<<"$out"); rec "${ss[@]}"
  [[ $rc == 0 ]] || { speak factory_servo_stress_fail; fail "servo stress: $(sed -n 's/^RECORD SERVO_STRESS=//p' <<<"$out")"; }
  rec "FACTORY_4H=PASS"
  # A shorter run says the arm moves well, not that it stays cool: the run ends PARTLY TESTED.
  (( SERVO_STRESS_MIN >= STRESS_FULL )) || not_tested+=("the full $STRESS_FULL min arm stress (4h): SERVO_STRESS_MIN=$SERVO_STRESS_MIN, passed")
  speak factory_servo_stress_pass
fi

# lamp-body on the new lamp.env (gaze included): a run resumed after a failed
# step, or a lamp that booted without lamp.env, left it stopped (ff83, 8dbe,
# 0b32, a0ae on 4 Nov).
systemctl reset-failed lamp-body 2>/dev/null; systemctl restart lamp-body
for _ in $(seq 20); do systemctl is-active -q lamp-body && break; sleep 0.5; done
systemctl is-active -q lamp-body || fail "lamp-body did not start on the new lamp.env"

# HAT v2: lampOS has no v2 support yet (#9865), so a passed v2 lamp is left
# what it needs to run lampOS (hatv2/hatv2-setup.sh: the overlays, the amp,
# the fan, the sound on the ReSpeaker Lite or the USB DAC, the inputs on v2's lines and the
# privacy slide the lead's way), which the reset and lampOS updates keep. It
# runs after the last prompt, since the voice holds the speaker once it runs, and
# the run's amp holder lets line 37 go to lamp-amp-auto first.
spoke_done=no
if [[ $HAT == v2 ]]; then
  if (( ${#not_tested[@]} )); then speak factory_failed; else speak factory_all_done; fi
  spoke_done=yes
  status "RUNNING v2 lampOS setup"
  [[ -f $HOME_DIR/hatv2/hatv2-setup.sh ]] || fail "no $HOME_DIR/hatv2/hatv2-setup.sh: copy the kit again"
  [[ -n $amp_pid ]] && { kill "$amp_pid" 2>/dev/null; wait "$amp_pid" 2>/dev/null; amp_pid=""; }
  out=$(LAMP_VOLUME=$LAMP_VOLUME bash "$HOME_DIR/hatv2/hatv2-setup.sh" 2>&1); rc=$?; echo "$out"
  mapfile -t hs < <(sed -n 's/^RECORD //p' <<<"$out"); rec "${hs[@]}"
  [[ $rc == 0 ]] || fail "HAT v2 lampOS setup: $(sed -n 's/^RECORD HATV2_SETUP=FAIL: //p' <<<"$out")"
  v2_setup_done=yes
fi
card_check

# A run that left a check out ends PARTLY TESTED: the record says which, the
# Device Tests API gets it as partial, and the status starts with FAIL, so every
# follower stops on it and nothing resets or ships the lamp as passed.
if (( ${#not_tested[@]} )); then
  why=$(printf '%s; ' "${not_tested[@]}"); why=${why%; }
  rec "RESULT_UNSET=PARTLY TESTED: not tested: $why; every other step passed" "RESULT_UNSET_AT=$(date '+%F %T %z')"
  status "FAIL unset: partly tested, not tested: $why"
  [[ $spoke_done == yes ]] || speak factory_failed
  exit 1
fi
rec "RESULT_UNSET=PASS" "RESULT_UNSET_AT=$(date '+%F %T %z')"
status "PASS unset"
[[ $spoke_done == yes ]] || speak factory_all_done
