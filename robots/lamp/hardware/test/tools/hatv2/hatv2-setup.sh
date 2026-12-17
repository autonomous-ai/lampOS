#!/bin/bash
# hatv2-setup.sh — what a HAT v2 lamp needs to run lampOS until lampOS has its own HAT v2 support
# (#9865). As root on the lamp: factory-run.sh runs it at the end of a v2 unset run; by hand,
# sudo bash hatv2-setup.sh. Prints RECORD lines; exits 1 when the lamp is not left working.
#   - the HAT's overlays (uart7, pwm5 for the fan; read at the next boot), the lists of the lead's
#     hat_test/setup_hat_test.sh without its apt-get: the image has the packages, and a lamp on its
#     own hotspot has no internet
#   - the lead's code in code/ (HAT_v2_dev_handoff_dec08), by its own install scripts: the servo
#     adapter's udev link, lamp-amp-auto (the amp on while the speaker's card plays) and lamp-fan
#     (the fan by SoC temperature, from the next boot)
#   - sound, by the board's audio variant (the handoff's asound.conf.respeaker / .basic):
#     ReSpeaker: asound.conf, lampOS's ALSA names on the ReSpeaker Lite (card Lite).
#     Basic: a USB DAC drives the amp, found by dac.sh whatever its make (so far the AB17X,
#     001f:0b23) and named lamp_dac; asound-basic.conf puts lampOS's speaker on it; and
#     lamp-amp-auto watches Lite,lamp_dac (the handoff's own note)
#   - the microphones, found and heard by mics.py: lampOS's mic 1 (device_micro1, the room's) and
#     mic 2 (device_micro2, the voice's) on the cards it names
#   - gpiod for lamp-amp-auto and lamp-hatv2-reset: python3-libgpiod when the image has it, else
#     the kit's stand-in py/gpiod.py on their PYTHONPATH (lamp-1baa's image has none)
#   - lamp-controls on v2's lines (Touch 2 on line 98; no buttons and no reset: line 100 floats on
#     v2 and reads as phantom reset presses) and the privacy slide the lead's way, privacy ON at
#     position 2. From lampOS V2_PRIVACY_FROM_BUILD (19998, #9964) on, lampOS's own way: v2's
#     controls files written once, v2's privacy section in the pins file, and the board profile
#     (/etc/autonomous/hardware-profile: pro-respeaker-lite on the ReSpeaker; basic has no lampOS
#     variant yet). Before it, the dev way: lamp-dev-privacy and a lamp-controls drop-in with
#     --privacy-from, which replaces lamp-controls' ExecStart, so lampOS's updater refuses every
#     round on that lamp; hatv2-lampos.sh moves such a lamp over.
#   - the ring dark at power-off (lamp-ring-off, systemd's last step): v2 keeps the ring's power on while the lamp
#     is plugged in, so it held its last colour on a lamp that was off (the lead, 17 Dec)
#   - the reset button, BT_3 (PL5): held 5 s and let go on a set-up lamp, a factory reset, as v1's
#     under lampOS (lamp-hatv2-reset)
# The reset and lampOS updates keep all of it: reset-plan.json lists none of these files, and an
# update writes the image's files only with LAMP_UPDATE_IMAGE=on, keeping a lamp's own. The lamp's
# own files are kept as *.before-hatv2-dev*. Run again any time: it ends in the same state.
# LAMP_VOLUME (default 70): the lamp volume, the softvol over -30..0 dB as on v1.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
C=/etc/lampOS/controls; SD=/etc/systemd/system; BOOT_ENV=/boot/orangepiEnv.txt
CTL_HOLD=/run/systemd/system/lamp-controls.service.d/zz-factory-hat-v2.conf   # factory-run.sh's
OWN="lamp-amp-auto lamp-dev-privacy lamp-hatv2-reset"   # holders of v2's lines, held off in a factory run
LAMP_VOLUME=${LAMP_VOLUME:-70}
# factory-run.sh puts an aplay of its own first on PATH, with its own device_speaker: through it the check below opened
# that one, not /etc/asound.conf, and the lamp volume's control was never made on a new lamp (lamp-7873, 16 Dec).
PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
V2_PRIVACY_FROM_BUILD=${V2_PRIVACY_FROM_BUILD-19998}
V2_PRIVACY='{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}'
DEV_DROPIN=$SD/lamp-controls.service.d/zz-hatv2-dev.conf
fail() { echo "RECORD HATV2_SETUP=FAIL: $*"; exit 1; }
[ "$(id -u)" = 0 ] || fail "not root"
[ -e /var/lib/lampos-update/journal.json ] && fail "a lampOS update is mid-round: run it again after"
# The audio variant: the ReSpeaker Lite, or basic (a USB DAC, found and named lamp_dac by dac.sh).
if [ -d /proc/asound/Lite ]; then
  VARIANT=respeaker; ASOUND=asound.conf; AMP_CARDS=Lite
else
  dac=$(bash "$HERE/dac.sh" 2>/tmp/hatv2-dac.err) || fail "no ReSpeaker Lite (card Lite), and $(tail -1 /tmp/hatv2-dac.err)"
  eval "$dac"
  VARIANT=basic; ASOUND=asound-basic.conf; AMP_CARDS=Lite,lamp_dac
fi
# Which card each mic is, both heard: mic 1 (device_micro1) the room's, mic 2 (device_micro2) the voice's.
mics=$(python3 "$HERE/mics.py" 2>/tmp/hatv2-mics.err) || fail "$(tail -1 /tmp/hatv2-mics.err)"
eval "$mics"
PYLIB=/usr/local/lib/lamp-hatv2/py
if python3 -c 'import gpiod' 2>/dev/null; then GPIOD=python3-libgpiod; else GPIOD="the kit's stand-in, $PYLIB/gpiod.py"; fi
start_line=$(systemctl cat lamp-controls 2>/dev/null | grep '^ExecStart=/' | grep -v -- --privacy-from | tail -1)
[[ $start_line == *"lamp-controls serve"* ]] || fail "lamp-controls' ExecStart not found"
bin=${start_line#ExecStart=}; bin=${bin%% *}
build=$(jq -r .installed.sequence /var/lib/lampos-update/state.json 2>/dev/null)
if [[ $V2_PRIVACY_FROM_BUILD =~ ^[0-9]+$ && $build =~ ^[0-9]+$ ]] && (( build >= V2_PRIVACY_FROM_BUILD )); then
  WAY=lampos
  case $VARIANT in respeaker) PROFILE=pro-respeaker-lite ;; *) PROFILE="" ;; esac
else
  WAY=dev
  grep -qa -- '--privacy-from' "$bin" || fail "this lampOS's lamp-controls has no --privacy-from"
fi

# 1. overlays
WANT="spi3-cs0-cs1-spidev i2c0 uart7 pwm5"
BAD="i2c1 uart8 uart2 spwm2 pwm0 pwm2 pwm3 pwm4 pwm6 pwm7 i2c2 i2c3"
had=$(sed -n 's/^overlays=//p' "$BOOT_ENV")
new=""
for o in $had; do case " $BAD " in *" $o "*) ;; *) new="$new $o" ;; esac; done
for o in $WANT; do case " $new " in *" $o "*) ;; *) new="$new $o" ;; esac; done
new=$(echo $new)
if [ "$new" != "$had" ]; then
  cp -p "$BOOT_ENV" "$BOOT_ENV.before-hatv2-dev-$(date +%s)" || fail "$BOOT_ENV could not be kept"
  if grep -q '^overlays=' "$BOOT_ENV"; then sed -i "s/^overlays=.*/overlays=$new/" "$BOOT_ENV"
  else echo "overlays=$new" >> "$BOOT_ENV"; fi
fi
grep -qx "overlays=$new" "$BOOT_ENV" || fail "the overlays could not be written in $BOOT_ENV"
echo "RECORD HATV2_OVERLAYS=$new"

# 2. files (nothing restarted yet)
install -m 644 "$HERE/code/config/udev-90-lamp-hat.rules" /etc/udev/rules.d/90-lamp-hat.rules || fail "udev rule"
[ -f $C/controls.before-hatv2-dev.json ] || cp -p $C/controls.json $C/controls.before-hatv2-dev.json
[ -f $C/controls-pins.before-hatv2-dev.json ] || cp -p $C/controls-pins.json $C/controls-pins.before-hatv2-dev.json
install -m 644 "$HERE/controls-hatv2.json" "$HERE/controls-pins-hatv2.json" $C/ || fail "the v2 controls files"
# The reset button's holder, whichever way (a lamp first set up on lampOS's own way had none: f76a, 51e3).
install -m 755 -D "$HERE/lamp-hatv2-reset.py" /usr/local/libexec/lamp-hatv2-reset.py || fail "lamp-hatv2-reset.py"
install -m 644 "$HERE/lamp-hatv2-reset.service" $SD/lamp-hatv2-reset.service || fail "lamp-hatv2-reset.service"
install -m 755 -D "$HERE/lamp-ring-off" /usr/lib/systemd/system-shutdown/lamp-ring-off || fail "lamp-ring-off"
if [ $WAY = lampos ]; then
  # lampOS's own way: the files written once (updates and the reset keep them), no drop-in.
  rm -f "$DEV_DROPIN"
  install -m 644 "$HERE/controls-hatv2.json" $C/controls.json || fail "controls.json"
  jq --argjson p "$V2_PRIVACY" '.privacy = $p' "$HERE/controls-pins-hatv2.json" > $C/controls-pins.json.new &&
    chmod 644 $C/controls-pins.json.new && mv $C/controls-pins.json.new $C/controls-pins.json || fail "controls-pins.json"
  jq -e --argjson p "$V2_PRIVACY" '.privacy == $p' $C/controls-pins.json >/dev/null || fail "controls-pins.json has not v2's privacy section"
  if [ -n "$PROFILE" ]; then
    mkdir -p /etc/autonomous && printf '%s\n' "$PROFILE" > /etc/autonomous/hardware-profile || fail "the board profile"
  fi
else
install -m 755 -D "$HERE/lamp-dev-privacy.py" /usr/local/libexec/lamp-dev-privacy.py || fail "lamp-dev-privacy.py"
install -m 644 "$HERE/lamp-dev-privacy.service" $SD/lamp-dev-privacy.service || fail "lamp-dev-privacy.service"
mkdir -p $SD/lamp-controls.service.d
{ cat "$HERE/lamp-controls-hatv2.conf.head"; echo "ExecStart="; echo "$start_line --privacy-from /run/lamp-dev/privacy"; } \
  > "$DEV_DROPIN" || fail "lamp-controls' drop-in"
fi
[ -f /etc/asound.conf.before-hatv2-dev ] || cp -p /etc/asound.conf /etc/asound.conf.before-hatv2-dev
# Each mic on the card mics.py found for it (the ReSpeaker's file names its own for mic 2).
sed -e "/^pcm.device_micro1 /,/^ctl.device_micro1 /s/card sndi2s4/card $MIC1_CARD/" \
    -e "/^pcm.device_micro2 /,/^ctl.device_micro2 /s/card device_micro2/card $MIC2_CARD/" \
    "$HERE/$ASOUND" > /etc/asound.conf && chmod 644 /etc/asound.conf || fail "$ASOUND"
if [ "$GPIOD" = python3-libgpiod ]; then rm -rf "$PYLIB"
else install -m 644 -D "$HERE/py/gpiod.py" "$PYLIB/gpiod.py" || fail "the gpiod stand-in"; fi
# Written before install_amp_auto.sh first starts lamp-amp-auto: its cards, and the stand-in's path.
for u in lamp-amp-auto lamp-hatv2-reset; do
  mkdir -p $SD/$u.service.d
  { echo "# hatv2-setup.sh ($VARIANT audio, gpiod: $GPIOD)"; echo "[Service]"
    if [ -d "$PYLIB" ]; then echo "Environment=PYTHONPATH=$PYLIB"; fi
    if [ $u = lamp-amp-auto ]; then echo "Environment=LAMP_AMP_CARDS=$AMP_CARDS"; fi
  } > $SD/$u.service.d/zz-hatv2.conf || fail "$u's drop-in"
done
rm -f "$CTL_HOLD"
for u in $OWN; do rm -f /run/systemd/system/$u.service.d/zz-factory-hat-v2.conf; done
systemctl daemon-reload; udevadm control --reload-rules

# 3. the parts on the new files; the voice back only if it was running
voice_was=no; systemctl is-active -q lamp-voice && voice_was=yes
systemctl stop lamp-voice lamp-controls
if [ $WAY = lampos ]; then
  if [ -f $SD/lamp-dev-privacy.service ]; then systemctl disable -q --now lamp-dev-privacy.service 2>/dev/null; fi
else
  systemctl enable -q lamp-dev-privacy.service && systemctl restart lamp-dev-privacy.service || fail "lamp-dev-privacy did not start"
fi
systemctl reset-failed lamp-controls 2>/dev/null; systemctl start lamp-controls || fail "lamp-controls did not start"
bash "$HERE/code/services/install_amp_auto.sh" >/dev/null 2>&1 || fail "lamp-amp-auto: install_amp_auto.sh failed"
systemctl restart lamp-amp-auto || fail "lamp-amp-auto did not restart"   # a rerun: the drop-in's cards
systemctl enable -q lamp-hatv2-reset.service && systemctl restart lamp-hatv2-reset.service || fail "lamp-hatv2-reset did not start"
fan=active
bash "$HERE/code/services/install_fan.sh" >/dev/null 2>&1 || fan="from the next boot (pwm5 overlay)"
# Each daemon-reload above has lampos-setup-done.path start what lampos.target wants again, on a
# lamp set up from the app: lamp-voice was back on the speaker within a second (lamp-fd08, 10 Dec).
systemctl stop lamp-voice
# The speaker and the voice's microphone open in the formats lamp-voice asks for (24 kHz with
# 480/960-frame period and buffer: lampOS's pro-respeaker-lite dmix refused it on lamp-9e5f).
head -c 3840 /dev/zero | aplay -q -D device_speaker -t raw -f S16_LE -c 2 -r 24000 --period-size=480 --buffer-size=960 - 2>/tmp/hatv2-aplay.err \
  || fail "the speaker does not open as lamp-voice asks: $(tail -1 /tmp/hatv2-aplay.err)"
systemctl is-active -q lamp-ears && ears_was=yes || ears_was=no   # it holds mic 1
systemctl stop lamp-ears
for m in device_micro1 device_micro2; do
  arecord -q -D $m -f S16_LE -c 1 -r 16000 -d 1 /dev/null 2>/tmp/hatv2-arecord.err \
    || fail "the microphone $m does not open: $(tail -1 /tmp/hatv2-arecord.err)"
done
dac_level=""
if [ $VARIANT = basic ]; then   # the DAC's own level (dac.sh's pick, the AB17X's 'Headset') at 100%; the lamp volume is the softvol
  if [ -n "$DAC_CTL" ]; then
    tries=0   # the AB17X can drop off USB for a second (lamp-17f0, 10 Dec)
    until amixer -q -c lamp_dac sset "$DAC_CTL" 100%; do
      [ $((tries += 1)) -lt 20 ] || fail "the DAC's $DAC_CTL cannot be set to 100%"
      sleep 0.5
    done
    dac_level="$DAC_CTL $(amixer -c lamp_dac sget "$DAC_CTL" | grep -o '\[[0-9]*%\]' | head -1)"
  else
    dac_level="no level of its own"
  fi
fi
amixer -q -c allwinnerhdmi cset name='Speaker Playback Volume' "$LAMP_VOLUME,$LAMP_VOLUME" && alsactl store \
  || fail "the lamp volume cannot be set to $LAMP_VOLUME"
[ $ears_was = yes ] && systemctl start lamp-ears
since=$(date '+%F %T')
[ $voice_was = yes ] && { systemctl reset-failed lamp-voice 2>/dev/null; systemctl start lamp-voice; }
sleep 30

# 4. checks
bad=""
parts="lamp-controls lamp-amp-auto lamp-hatv2-reset"; [ $WAY = dev ] && parts="lamp-dev-privacy $parts"
for u in $parts; do systemctl is-active -q $u || bad="$bad $u"; done
[ -z "$bad" ] || fail "not running:$bad"
grep -q 'lamp-amp-auto' <(grep -E 'gpio-37 ' /sys/kernel/debug/gpio) || fail "line 37 (the amp's mute) is not lamp-amp-auto's"
journalctl -u lamp-controls --since "$since" --no-pager -o cat | grep -qi 'reset pressed' && fail "lamp-controls reads reset presses"
if [ $voice_was = yes ]; then
  systemctl is-active -q lamp-voice || fail "lamp-voice is not running"
  [ "$(systemctl show -p NRestarts --value lamp-voice)" = 0 ] || fail "lamp-voice restarted: $(journalctl -u lamp-voice --since "$since" --no-pager -o cat | grep -iE 'ALSA|exited' | tail -1)"
fi
if [ $WAY = lampos ]; then
  privacy=$(tail -1 /run/lampos-bus/controls/state/latest 2>/dev/null |
    jq -r '.privacy | if . == null then "" elif .fault then "fault " + (.fault|tostring) elif .muted then "closed" else "open" end' 2>/dev/null)
else
  privacy=$(cat /run/lamp-dev/privacy 2>/dev/null)
fi
[[ $privacy == open || $privacy == closed ]] || fail "the privacy slide reads '${privacy:-nothing}'"
echo "RECORD HATV2_AUDIO=$VARIANT (asound: $ASOUND; lamp-amp-auto on $AMP_CARDS${dac_level:+; DAC $DAC_NAME $DAC_USBID, $dac_level})"
echo "RECORD HATV2_MICS=mic 1 (room): $MIC1; mic 2 (voice): $MIC2"
echo "RECORD HATV2_GPIOD=$GPIOD"
echo "RECORD HATV2_PRIVACY_NOW=$privacy (closed = privacy ON, slide position 2)"
if [ $WAY = lampos ]; then
  echo "RECORD HATV2_PRIVACY_WAY=lampOS's own (lampOS $build: v2's section in the pins file; profile ${PROFILE:-none, basic has no lampOS variant yet})"
else
  echo "RECORD HATV2_PRIVACY_WAY=dev (lampOS $build is before $V2_PRIVACY_FROM_BUILD: --privacy-from; lampOS updates are refused until hatv2-lampos.sh)"
fi
echo "RECORD HATV2_FAN=$fan"
grep -q 'lamp-hatv2-reset' <(grep -E 'gpio-357 ' /sys/kernel/debug/gpio) || fail "BT_3 (chip 1 line 5) is not lamp-hatv2-reset's"
echo "RECORD HATV2_RESET=BT_3 held 5 s and let go (lamp-hatv2-reset; a lamp not set up resets nothing)"
echo "RECORD HATV2_RING_OFF=installed (the ring goes dark as the lamp powers off; some LEDs can light again without a pull-down on the data line)"
echo "RECORD HATV2_VOLUME=$(amixer -c allwinnerhdmi cget name='Speaker Playback Volume' | sed -n 's/.*: values=\([0-9]*\).*/\1/p')"
echo "RECORD HATV2_SETUP=PASS (lampOS $(jq -r .installed.sequence /var/lib/lampos-update/state.json 2>/dev/null))"
