#!/bin/bash
# hatv2-lampos.sh — moves a HAT v2 lamp set up the dev way (hatv2-setup.sh on a lampOS before
# V2_PRIVACY_FROM_BUILD, 19998) onto lampOS's own v2 privacy, and lets lampOS update it again.
# The dev way's lamp-controls drop-in (zz-hatv2-dev.conf) replaces lamp-controls' ExecStart, and
# lampOS's updater refuses every round while it is there ("head touch mode has a local override"),
# so such a lamp stays on the build it was made on. Done by hand on lamp-9e5f and lamp-c08a, 14 Dec.
# As root on the lamp, its privacy slide OPEN (position 1) until this ends: sudo bash hatv2-lampos.sh
#   1. keeps the lamp's files in /var/lib/lamp-test/hatv2-lampos-DATE
#   2. removes zz-hatv2-dev.conf, stops and disables lamp-dev-privacy, and writes the board profile
#      (pro-respeaker-lite on the ReSpeaker Lite; none on basic: lampOS has no such variant yet)
#   3. on a build before V2_PRIVACY_FROM_BUILD: restarts lamp-update once (only between rounds)
#      and waits for a build that has it, up to WAIT_MIN (45) minutes. Until then lamp-controls
#      reads the slide v1's way: open reads muted, the microphones closed, but CLOSED READS OPEN.
#      So the slide is read every second, and if it reads open before v2's section is written,
#      the dev way is put back at once (or, on a new build, v2's section written) and it stops.
#   4. writes v2's privacy section into the pins file (on a build that has it already, before step 2
#      takes the dev way off), which updates and the reset keep, and checks the slide reads open.
# A lamp it left asleep (the microphones not allowed, the slide open) wakes when the slide is closed and opened.
# Prints RECORD lines; exit 0 when the lamp is on lampOS's own way, 1 when it stopped (the lamp
# left on the dev way, or on lampOS's own way, as the last RECORD says).
set -uo pipefail
V2_PRIVACY_FROM_BUILD=${V2_PRIVACY_FROM_BUILD:-19998}; WAIT_MIN=${WAIT_MIN:-45}
V2_PRIVACY='{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}'
SD=/etc/systemd/system; C=/etc/lampOS/controls; PINS=$C/controls-pins.json
DEV_DROPIN=$SD/lamp-controls.service.d/zz-hatv2-dev.conf
UPD=/var/lib/lampos-update; PROFILE_FILE=/etc/autonomous/hardware-profile
fail() { echo "RECORD HATV2_LAMPOS=FAIL: $*"; exit 1; }
build() { jq -r .installed.sequence $UPD/state.json 2>/dev/null; }
new_enough() { local b; b=$(build); [[ $b =~ ^[0-9]+$ ]] && (( b >= V2_PRIVACY_FROM_BUILD )); }
slide() {   # open, closed, or what lamp-controls says instead, from the bus
  tail -1 /run/lampos-bus/controls/state/latest 2>/dev/null |
    jq -r '.privacy | if . == null then "none" elif .fault then "fault" elif .muted then "closed" else "open" end' 2>/dev/null
}
mic_permitted() { tail -1 /run/lampos-bus/voice/privacy/latest 2>/dev/null | jq -r .permitted 2>/dev/null; }

write_v2_section() {   # lamp-controls restarted only when the file changed; "quiet": never restarted here
  jq -e --argjson p "$V2_PRIVACY" '.privacy == $p' $PINS >/dev/null 2>&1 && return 0
  cp -p $PINS "$PINS.before-v2-privacy-$(date +%Y%m%d-%H%M%S)" || return 1
  jq --argjson p "$V2_PRIVACY" '.privacy = $p' $PINS > $PINS.new && chmod "$(stat -c %a $PINS)" $PINS.new &&
    mv $PINS.new $PINS || return 1
  jq -e --argjson p "$V2_PRIVACY" '.privacy == $p' $PINS >/dev/null || return 1
  [ "${1:-}" = quiet ] || systemctl restart lamp-controls
}
put_dev_way_back() {
  install -m 644 "$KEEP/zz-hatv2-dev.conf" "$DEV_DROPIN"
  if [ -f "$KEEP/hardware-profile" ]; then cp -p "$KEEP/hardware-profile" $PROFILE_FILE; else rm -f $PROFILE_FILE; fi
  systemctl daemon-reload; systemctl enable -q lamp-dev-privacy; systemctl restart lamp-dev-privacy lamp-controls
}

[ "$(id -u)" = 0 ] || fail "not root"
[ -e $UPD/journal.json ] && fail "a lampOS update is mid-round: run it again after"
systemctl is-active -q factory-run && fail "a factory run is going"
if [ ! -f "$DEV_DROPIN" ]; then
  new_enough || fail "no dev way here ($DEV_DROPIN) and lampOS $(build) is before $V2_PRIVACY_FROM_BUILD: nothing to move"
  write_v2_section || fail "v2's privacy section could not be written into $PINS"
  sleep 5; echo "RECORD HATV2_LAMPOS=PASS (no dev way; lampOS $(build), v2's section in the pins file; the slide reads $(slide))"
  exit 0
fi
[ "$(cat /run/lamp-dev/privacy 2>/dev/null)" = open ] || fail "the privacy slide does not read open: open it (position 1) and run again"
# Any other drop-in the updater refuses is not this script's to take away.
others=$(for u in lamp-controls lamp-voice lamp-expression lamp-body; do
  for f in $SD/$u.service.d/*.conf /run/systemd/system/$u.service.d/*.conf; do
    [ -f "$f" ] && [ "$f" != "$DEV_DROPIN" ] && grep -q -E '^ExecStart=|^EnvironmentFile=|^PassEnvironment=|^UnsetEnvironment=|^Environment=$|^Environment=.*(LAMP_HEAD_TOUCH|LAMP_BUS_ROOT|LAMP_PRIVACY_CONTROLS)' "$f" && echo "$f"
  done; done)
[ -z "$others" ] || fail "lampOS's updater would still refuse on: $(echo $others)"

# 1. keep
KEEP=/var/lib/lamp-test/hatv2-lampos-$(date +%Y%m%d-%H%M%S); mkdir -p "$KEEP"
cp -a $C "$KEEP/controls" && cp -p "$DEV_DROPIN" "$KEEP/" && cp -p $UPD/state.json "$KEEP/" || fail "the lamp's files could not be kept"
[ -f $PROFILE_FILE ] && cp -p $PROFILE_FILE "$KEEP/"
echo "RECORD HATV2_LAMPOS_KEPT=$KEEP"
from=$(build)

# 2. the dev way off, the profile on
[ -n "$(lsusb -d 2886:0019 2>/dev/null)" ] && profile=pro-respeaker-lite || profile=""
# A build that reads v2's section gets it before the dev way goes: read v1's way even for a few seconds,
# the open slide looks closed and the lamp goes to sleep until the slide is moved (lamp-5291, 15 Dec).
if new_enough; then write_v2_section quiet || fail "v2's privacy section could not be written into $PINS: nothing else changed"; fi
rm -f "$DEV_DROPIN"; systemctl disable -q --now lamp-dev-privacy
[ -n "$profile" ] && { mkdir -p /etc/autonomous; printf '%s\n' "$profile" > $PROFILE_FILE; }
systemctl daemon-reload; systemctl restart lamp-controls; sleep 5

# 3. the update, the slide read every second until v2's section is in
if ! new_enough; then
  if [ "$(slide)" = open ]; then put_dev_way_back; fail "the slide read open on v1's way at once (PL9 high): the dev way is back"; fi
  start=$(wc -l < $UPD/log.jsonl)
  [ -e $UPD/journal.json ] || systemctl restart lamp-update
  echo "RECORD HATV2_LAMPOS_UPDATE=lamp-update restarted $(date +%T) on lampOS $from; keep the slide open"
  end=$(( $(date +%s) + WAIT_MIN * 60 ))
  until new_enough && [ ! -e $UPD/journal.json ]; do
    if [ "$(slide)" = open ]; then
      if new_enough; then write_v2_section; echo "RECORD HATV2_LAMPOS_SLIDE=read open mid-way; v2's section written at once"; break; fi
      put_dev_way_back; fail "the slide read open on v1's way (moved to privacy ON?) before the new build: the dev way is back"
    fi
    refused=$(tail -n +$((start + 1)) $UPD/log.jsonl | jq -r 'select(.event == "refused") | .line' 2>/dev/null | tail -1)
    if [ -n "$refused" ] && ! new_enough; then put_dev_way_back; fail "lampOS's updater: $refused (the dev way is back)"; fi
    offered=$(tail -n +$((start + 1)) $UPD/log.jsonl | jq -r 'select(.event == "up-to-date") | .sequence' 2>/dev/null | tail -1)
    if [[ $offered =~ ^[0-9]+$ ]] && (( offered < V2_PRIVACY_FROM_BUILD )); then
      put_dev_way_back; fail "this lamp's channel offers no build from $V2_PRIVACY_FROM_BUILD (up to date at $offered): the dev way is back"
    fi
    if (( $(date +%s) > end )); then
      new_enough || { put_dev_way_back; fail "no build from $V2_PRIVACY_FROM_BUILD in $WAIT_MIN min (still $(build)): the dev way is back"; }
    fi
    sleep 1
  done
fi

# 4. v2's section
write_v2_section || fail "v2's privacy section could not be written into $PINS: lamp-controls reads v1's way, open is muted"
sleep 6
now=$(slide); mic=$(mic_permitted)
echo "RECORD HATV2_LAMPOS_BUILD=$from -> $(build)"
echo "RECORD HATV2_LAMPOS_PROFILE=${profile:-none (basic: lampOS has no such variant yet)}"
[ "$now" = open ] || fail "on lampOS's own way, but the open slide reads '$now'"
echo "RECORD HATV2_LAMPOS=PASS (lampOS $(build), v2's section in the pins file; slide open, microphones allowed: $mic)"
