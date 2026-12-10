#!/bin/bash
# HAT v2, basic audio variant: find the USB DAC that drives the amp, on every run, whatever its make.
# factory-run.sh and hatv2-setup.sh call it (as root) on a v2 board without the ReSpeaker Lite.
#
# The DAC is the one USB sound card that can play and is neither a camera (a video interface on the
# same USB device) nor the voice mic (lampOS's device_micro1/2, the Jieli 4c4a:4155). Seen so far: the
# AB17X (001f:0b23) on lamp-1baa, lamp-b841 and lamp-879b, 10 Dec 2026. It writes
# /etc/udev/rules.d/90-lamp-hat-dac.rules for that card's USB id, so it is card lamp_dac now and after
# each boot (on "change", as lampOS's own 99-lamp-device.rules names its cards), and waits until the
# renamed card answers. Its hardware level is its first control with a playback volume (the AB17X's
# 'Headset'), or none.
#
# Prints, for eval: DAC_USBID, DAC_NAME, DAC_CTL (empty when it has no level of its own).
# Exit 1: no DAC, more than one, or the card did not come up as lamp_dac; the reason on stderr.
set -u
RULE=/etc/udev/rules.d/90-lamp-hat-dac.rules

cards() {   # every USB sound card: "card-number id usb-id playback video"
  local c n dev pb vid
  for c in /proc/asound/card[0-9]*; do
    [[ -e $c/usbid ]] || continue
    n=${c##*card}; dev=$(readlink -f "/sys/class/sound/card$n/device"); dev=${dev%/*}
    pb=no; compgen -G "$c/pcm*p" >/dev/null && pb=yes
    vid=no; grep -qx 0e "$dev"/*/bInterfaceClass 2>/dev/null && vid=yes
    echo "$n $(cat "$c/id") $(cat "$c/usbid") $pb $vid"
  done
}
all=$(cards)
dac=$(awk '$4 == "yes" && $5 == "no" && $2 != "device_micro1" && $2 != "device_micro2" && $3 != "4c4a:4155" && $2 != "Lite"' <<<"$all")
listed=$(awk '{printf " %s %s%s%s", $2, $3, ($4 == "yes" ? " plays" : ""), ($5 == "yes" ? " (camera)" : "")}' <<<"$all")
case $(grep -c . <<<"$dac") in
  0) echo "no USB DAC: no USB sound card that plays, other than a camera or the voice mic; USB sound cards:${listed:- none}" >&2; exit 1 ;;
  1) ;;
  *) echo "more than one USB card that could be the DAC:${listed}" >&2; exit 1 ;;
esac
read -r n id usbid _ <<<"$dac"
vp=${usbid%:*}; pp=${usbid#*:}
dev=$(readlink -f "/sys/class/sound/card$n/device"); dev=${dev%/*}
want="SUBSYSTEM==\"sound\", KERNEL==\"card*\", ACTION==\"change\", ATTRS{idVendor}==\"$vp\", ATTRS{idProduct}==\"$pp\", ATTR{id}=\"lamp_dac\""
if [[ "$(grep -v '^#' "$RULE" 2>/dev/null)" != "$want" ]]; then
  { echo "# Written by the factory kit's hatv2/dac.sh: the HAT v2 basic variant's USB DAC as card lamp_dac."
    echo "# $(cat "$dev/product" 2>/dev/null || echo "USB audio") ($usbid), found $(date '+%F %T')."
    echo "$want"; } > "$RULE" || { echo "cannot write $RULE" >&2; exit 1; }
fi
if [[ $id != lamp_dac ]]; then
  udevadm control --reload; udevadm trigger --action=change --subsystem-match=sound; udevadm settle -t 10
fi
# A card just renamed can be out of reach for a moment (lamp-879b, 10 Dec): up to 10 s.
ok=no
for _ in $(seq 1 20); do
  [[ -e /proc/asound/lamp_dac ]] && amixer -c lamp_dac info >/dev/null 2>&1 && { ok=yes; break; }
  sleep 0.5
done
[[ $ok == yes ]] || { echo "the USB DAC ($usbid, card $id) did not come up as card lamp_dac ($RULE)" >&2; exit 1; }
ctl=$(amixer -c lamp_dac scontents 2>/dev/null | awk -F"'" '/^Simple mixer control/ {name = $2} /Capabilities:.*pvolume/ && name != "" {print name; exit}')
printf 'DAC_USBID=%q\nDAC_NAME=%q\nDAC_CTL=%q\n' "$usbid" "$(cat "$dev/product" 2>/dev/null || echo "USB audio")" "$ctl"
