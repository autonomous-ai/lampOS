#!/bin/bash
# rest-mode.sh on|off|status: lamp body v2 (lamp-f76a only), the hardware lead's rest mode (15 Dec 2026: "rest mode
# always release servo to reduce heat"). on: lampOS pauses and folds, lamp-body is stopped and held, then torque is off
# on all five servos, read back; an arm that is not folded is never let go, and lamp-body takes it back. off: hands
# off first; lamp-body takes the lamp where it lies and lampOS resumes. A power cycle ends rest mode too.
set -u
D=/opt/hw-first/body-v2; HOLD=/run/hw-body-hold; CONF=/run/systemd/system/lamp-body.service.d/zz-hw-hold.conf
[ "$(id -u)" = 0 ] || { echo "run as root"; exit 2; }
take_back() { rm -f "$HOLD" "$CONF"; systemctl daemon-reload; systemctl reset-failed lamp-body 2>/dev/null; systemctl start lamp-body; "$D/lamp-keeper" resume; }
case "${1:-}" in
on)
  if systemctl -q is-active lamp-body; then
    T=$(date '+%Y-%m-%d %H:%M:%S')
    "$D/lamp-keeper" pause || { echo "REST_MODE=FAIL: lampOS did not take the pause; nothing released"; exit 1; }
    for _ in $(seq 1 25); do
      sleep 1
      journalctl -u lamp-body --since "$T" --no-pager -o cat | grep -q "folded in" && break
    done
  fi
  mkdir -p "${CONF%/*}"; printf '[Unit]\nConditionPathExists=!%s\n' "$HOLD" > "$CONF"; touch "$HOLD"
  systemctl daemon-reload; systemctl stop lamp-body
  if python3 "$D/servo-calibrate.py" release; then echo "REST_MODE=ON: torque off on all five"; exit 0; fi
  take_back; echo "REST_MODE=FAIL: not released; lamp-body took the lamp back"; exit 1 ;;
off) take_back; systemctl is-active lamp-body ;;
status) [ -e "$HOLD" ] && echo "rest mode on" || echo "rest mode off"; echo "lamp-body $(systemctl is-active lamp-body)" ;;
*) echo "usage: $0 on|off|status"; exit 2 ;;
esac
