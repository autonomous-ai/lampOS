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
#     001f:0b23) and named lamp_dac; asound-basic.conf puts lampOS's speaker on it and the voice's
#     mic on the USB mic (card device_micro2) or, on a lamp without one, the DAC's own input; and
#     lamp-amp-auto watches Lite,lamp_dac (the handoff's own note)
#   - gpiod for lamp-amp-auto and lamp-hatv2-reset: python3-libgpiod when the image has it, else
#     the kit's stand-in py/gpiod.py on their PYTHONPATH (lamp-1baa's image has none)
#   - lamp-controls on v2's lines (Touch 2 on line 98; no buttons and no reset: line 100 floats on
#     v2 and reads as phantom reset presses) and the privacy slide the lead's way, privacy ON at
#     position 2, through lamp-dev-privacy and lamp-controls' --privacy-from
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
fail() { echo "RECORD HATV2_SETUP=FAIL: $*"; exit 1; }
[ "$(id -u)" = 0 ] || fail "not root"
[ -e /var/lib/lampos-update/journal.json ] && fail "a lampOS update is mid-round: run it again after"
# The audio variant: the ReSpeaker Lite, or basic (a USB DAC, found and named lamp_dac by dac.sh).
VOICE_MIC=""
if [ -d /proc/asound/Lite ]; then
  VARIANT=respeaker; ASOUND=asound.conf; AMP_CARDS=Lite
else
  dac=$(bash "$HERE/dac.sh" 2>/tmp/hatv2-dac.err) || fail "no ReSpeaker Lite (card Lite), and $(tail -1 /tmp/hatv2-dac.err)"
  eval "$dac"
  if [ -d /proc/asound/device_micro2 ]; then VOICE_MIC=device_micro2
  elif compgen -G "/proc/asound/lamp_dac/pcm*c" >/dev/null; then VOICE_MIC=lamp_dac
  else fail "basic audio: no mic for the voice (no card device_micro2, and the DAC has no input)"; fi
  VARIANT=basic; ASOUND=asound-basic.conf; AMP_CARDS=Lite,lamp_dac
fi
PYLIB=/usr/local/lib/lamp-hatv2/py
if python3 -c 'import gpiod' 2>/dev/null; then GPIOD=python3-libgpiod; else GPIOD="the kit's stand-in, $PYLIB/gpiod.py"; fi
start_line=$(systemctl cat lamp-controls 2>/dev/null | grep '^ExecStart=/' | grep -v -- --privacy-from | tail -1)
[[ $start_line == *"lamp-controls serve"* ]] || fail "lamp-controls' ExecStart not found"
bin=${start_line#ExecStart=}; bin=${bin%% *}
grep -qa -- '--privacy-from' "$bin" || fail "this lampOS's lamp-controls has no --privacy-from"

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
install -m 755 -D "$HERE/lamp-dev-privacy.py" /usr/local/libexec/lamp-dev-privacy.py || fail "lamp-dev-privacy.py"
install -m 644 "$HERE/lamp-dev-privacy.service" $SD/lamp-dev-privacy.service || fail "lamp-dev-privacy.service"
install -m 755 -D "$HERE/lamp-hatv2-reset.py" /usr/local/libexec/lamp-hatv2-reset.py || fail "lamp-hatv2-reset.py"
install -m 644 "$HERE/lamp-hatv2-reset.service" $SD/lamp-hatv2-reset.service || fail "lamp-hatv2-reset.service"
mkdir -p $SD/lamp-controls.service.d
{ cat "$HERE/lamp-controls-hatv2.conf.head"; echo "ExecStart="; echo "$start_line --privacy-from /run/lamp-dev/privacy"; } \
  > $SD/lamp-controls.service.d/zz-hatv2-dev.conf || fail "lamp-controls' drop-in"
[ -f /etc/asound.conf.before-hatv2-dev ] || cp -p /etc/asound.conf /etc/asound.conf.before-hatv2-dev
if [ -n "$VOICE_MIC" ]; then   # basic: the voice's mic (device_micro2) on the card found above
  sed "s/card device_micro2/card $VOICE_MIC/" "$HERE/$ASOUND" > /etc/asound.conf && chmod 644 /etc/asound.conf || fail "$ASOUND"
else
  install -m 644 "$HERE/$ASOUND" /etc/asound.conf || fail "$ASOUND"
fi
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
systemctl enable -q lamp-dev-privacy.service && systemctl restart lamp-dev-privacy.service || fail "lamp-dev-privacy did not start"
systemctl reset-failed lamp-controls 2>/dev/null; systemctl start lamp-controls || fail "lamp-controls did not start"
bash "$HERE/code/services/install_amp_auto.sh" >/dev/null 2>&1 || fail "lamp-amp-auto: install_amp_auto.sh failed"
systemctl restart lamp-amp-auto || fail "lamp-amp-auto did not restart"   # a rerun: the drop-in's cards
systemctl enable -q lamp-hatv2-reset.service && systemctl restart lamp-hatv2-reset.service || fail "lamp-hatv2-reset did not start"
fan=active
bash "$HERE/code/services/install_fan.sh" >/dev/null 2>&1 || fan="from the next boot (pwm5 overlay)"
# The speaker and the voice's microphone open in the formats lamp-voice asks for (24 kHz with
# 480/960-frame period and buffer: lampOS's pro-respeaker-lite dmix refused it on lamp-9e5f).
head -c 3840 /dev/zero | aplay -q -D device_speaker -t raw -f S16_LE -c 2 -r 24000 --period-size=480 --buffer-size=960 - 2>/tmp/hatv2-aplay.err \
  || fail "the speaker does not open as lamp-voice asks: $(tail -1 /tmp/hatv2-aplay.err)"
arecord -q -D device_micro2 -f S16_LE -c 1 -r 16000 -d 1 /dev/null 2>/tmp/hatv2-arecord.err \
  || fail "the voice's microphone does not open: $(tail -1 /tmp/hatv2-arecord.err)"
dac_level=""
if [ $VARIANT = basic ]; then   # the DAC's own level (dac.sh's pick, the AB17X's 'Headset') at 100%; the lamp volume is the softvol
  if [ -n "$DAC_CTL" ]; then
    amixer -q -c lamp_dac sset "$DAC_CTL" 100% || fail "the DAC's $DAC_CTL cannot be set to 100%"
    dac_level="$DAC_CTL $(amixer -c lamp_dac sget "$DAC_CTL" | grep -o '\[[0-9]*%\]' | head -1)"
  else
    dac_level="no level of its own"
  fi
fi
amixer -q -c allwinnerhdmi cset name='Speaker Playback Volume' "$LAMP_VOLUME,$LAMP_VOLUME" && alsactl store \
  || fail "the lamp volume cannot be set to $LAMP_VOLUME"
systemctl is-active -q lamp-ears && systemctl restart lamp-ears
since=$(date '+%F %T')
[ $voice_was = yes ] && { systemctl reset-failed lamp-voice 2>/dev/null; systemctl start lamp-voice; }
sleep 30

# 4. checks
bad=""
for u in lamp-dev-privacy lamp-controls lamp-amp-auto lamp-hatv2-reset; do systemctl is-active -q $u || bad="$bad $u"; done
[ -z "$bad" ] || fail "not running:$bad"
grep -q 'lamp-amp-auto' <(grep -E 'gpio-37 ' /sys/kernel/debug/gpio) || fail "line 37 (the amp's mute) is not lamp-amp-auto's"
journalctl -u lamp-controls --since "$since" --no-pager -o cat | grep -qi 'reset pressed' && fail "lamp-controls reads reset presses"
if [ $voice_was = yes ]; then
  systemctl is-active -q lamp-voice || fail "lamp-voice is not running"
  [ "$(systemctl show -p NRestarts --value lamp-voice)" = 0 ] || fail "lamp-voice restarted: $(journalctl -u lamp-voice --since "$since" --no-pager -o cat | grep -iE 'ALSA|exited' | tail -1)"
fi
privacy=$(cat /run/lamp-dev/privacy 2>/dev/null)
[[ $privacy == open || $privacy == closed ]] || fail "the privacy slide reads '${privacy:-nothing}'"
echo "RECORD HATV2_AUDIO=$VARIANT (asound: $ASOUND; lamp-amp-auto on $AMP_CARDS${dac_level:+; DAC $DAC_NAME $DAC_USBID, $dac_level; voice mic $VOICE_MIC})"
echo "RECORD HATV2_GPIOD=$GPIOD"
echo "RECORD HATV2_PRIVACY_NOW=$privacy (closed = privacy ON, slide position 2)"
echo "RECORD HATV2_FAN=$fan"
grep -q 'lamp-hatv2-reset' <(grep -E 'gpio-357 ' /sys/kernel/debug/gpio) || fail "BT_3 (chip 1 line 5) is not lamp-hatv2-reset's"
echo "RECORD HATV2_RESET=BT_3 held 5 s and let go (lamp-hatv2-reset; a lamp not set up resets nothing)"
echo "RECORD HATV2_VOLUME=$(amixer -c allwinnerhdmi cget name='Speaker Playback Volume' | sed -n 's/.*: values=\([0-9]*\).*/\1/p')"
echo "RECORD HATV2_SETUP=PASS (lampOS $(jq -r .installed.sequence /var/lib/lampos-update/state.json 2>/dev/null))"
