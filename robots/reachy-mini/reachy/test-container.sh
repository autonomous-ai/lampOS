#!/bin/bash
# Only in a disposable Debian 13 arm64 container with the repository at /src.
set -euo pipefail
[[ -f /run/.containerenv || -f /.dockerenv ]] || exit 1
[[ ! -d /run/systemd/system && ! -e /etc/pai && ! -e /opt/pai && ! -e /etc/lampOS && ! -e /opt/lampOS ]] || exit 1
cd /src/robots/reachy-mini
[[ -f body/main.py && -f body/motion.py && -f robot.toml && -f ROBOT.md ]] || exit 1
mkdir -p /tmp/tools /run/lock /var/lib/pai-setup
export PATH=/tmp/tools:$PATH
# Fixture for the signed install boundary. Use the real product units.
gcc -x c -o /tmp/tools/lamp-update - <<'C'
#include <unistd.h>
int main(int argc, char **argv) {
    argv[0] = "/tmp/tools/channel";
    execv(argv[0], argv);
    return 1;
}
C
cat >/tmp/tools/channel <<'PY'
#!/usr/bin/python3
import shutil, sys, tomllib
from pathlib import Path
if sys.argv[1:] == ["--help"]:
    sys.exit(print("install --robot PATH"))
assert sys.argv[1:9] == ["install", "--channel-url", "file:///fixture/", "--key-file",
                         "/etc/lampOS/update/key.pub", "--setup", "off", "--robot"]
root = Path("/etc/pai")
profile = Path(sys.argv[9])
assert profile.parts[-2:] == ("reachy-mini", "robot.toml")
shutil.copy(profile, root)
shutil.copy(profile.with_name("ROBOT.md"), root)
if Path("/tmp/wrong-words").exists():
    (root / "ROBOT.md").write_text("Unrelated instructions")
parts = root / "parts"
parts.mkdir(exist_ok=True)
for name in ("voice", "eyes", "ears", "body"):
    if name in tomllib.loads(profile.read_text()):
        (parts / name).touch()
        dest = Path("/opt/pai") / name / "current"
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copy("/bin/true", dest / ("pai-" + name))
    else:
        (parts / name).unlink(missing_ok=True)
controls = Path("/opt/pai/controls/current")
controls.mkdir(parents=True, exist_ok=True)
shutil.copy("/bin/true", controls / "pai-controls")
for pattern in ("*.service", "*.target", "*.slice", "*.socket"):
    for unit in Path("/src/os/deploy/product").glob(pattern):
        shutil.copy(unit, "/etc/systemd/system")
PY
cat >/tmp/tools/systemctl <<'SH'
#!/bin/bash
echo "$*" >>/tmp/calls
case $1 in
    cat) [[ $2 == reachy-mini-daemon.service ]] ;;
    is-active)
        if [[ $3 == lampos.target ]]; then [[ -f /tmp/old-active ]]; exit; fi
        [[ $3 != pai.target && ! -f /tmp/fail &&
        ( $3 == pai-reachy-privacy.service || -f /etc/pai/parts/${3:4:-8} ) ]] ;;
    daemon-reload|start|stop) exit 0 ;;
    *) exit 1 ;;
esac
SH
# No SDK downloads, robot motion or camera access in this test.
cat >/tmp/tools/python3 <<'SH'
#!/bin/bash
if [[ $1 == -m && $2 == venv ]]; then
    mkdir -p "$3/bin"
    cp /bin/true "$3/bin/python"
    exit 0
fi
exec /usr/bin/python3 "$@"
SH
chmod +x /tmp/tools/{python3,systemctl,channel}
cp /bin/true /usr/bin/rpicam-vid
cp /bin/true /tmp/tools/pai-bus
echo fixture >/tmp/key
echo '# preserve' >/etc/asound.conf
printf '[Service]\nExecStart=/bin/true\n' >/etc/systemd/system/reachy-mini-daemon.service
run() { ./install.sh /tmp/tools file:///fixture/ /tmp/key; }
# Pollen's daemon must be the body's SDK version, read from one real package
# record (Core Loop's HOLD on #11540): each case is refused before any change.
site=/venvs/mini_daemon/lib/python3.12/site-packages
record() {
    rm -rf /venvs/mini_daemon; mkdir -p "$site/reachy_mini-$1.dist-info"
    printf 'Metadata-Version: 2.1\nName: %s\nVersion: %s\n' "${3:-reachy-mini}" "$2" \
        >"$site/reachy_mini-$1.dist-info/METADATA"
}
refused() {
    if run 2>/tmp/refused; then exit 1; fi
    grep -qF "Pollen's daemon is reachy-mini $1, the body needs 1.16.0: update Reachy through Pollen first" /tmp/refused
    [[ ! -e /etc/pai && ! -e /opt/pai ]]
}
rm -rf /venvs/mini_daemon
refused "not found (no daemon environment at /venvs/mini_daemon)"
record 1.9.0 1.9.0; refused 1.9.0
record 1.16.0 1.9.0; refused "unreadable (reachy_mini-1.16.0: its Version is 1.9.0)"
record 1.16.0 1.16.0 other-thing; refused "unreadable (reachy_mini-1.16.0: its Name is other-thing)"
rm -rf /venvs/mini_daemon; mkdir -p "$site"; touch "$site/reachy_mini-1.16.0.dist-info"
refused "unreadable (reachy_mini-1.16.0: not a package folder)"
rm -rf /venvs/mini_daemon; mkdir -p "$site/reachy_mini-1.16.0.dist-info"
refused "unreadable (reachy_mini-1.16.0: no METADATA)"
record 1.9.0 1.9.0; mkdir -p "$site/reachy_mini-1.16.0.dist-info"
printf 'Metadata-Version: 2.1\nName: reachy_mini\nVersion: 1.16.0\n' >"$site/reachy_mini-1.16.0.dist-info/METADATA"
refused "ambiguous (1.16.0, 1.9.0)"
# The real record's shape (pip writes Name as published, reachy_mini or reachy-mini).
record 1.16.0 1.16.0 reachy_mini
touch /tmp/old-active
if run; then exit 1; fi
[[ ! -e /etc/pai && ! -e /opt/pai ]]
rm /tmp/old-active
run
if grep -q '^start ' /tmp/calls; then exit 1; fi
touch /var/lib/pai-setup/done
touch /tmp/wrong-words
if run; then exit 1; fi
if grep -q '^start ' /tmp/calls; then exit 1; fi
rm /tmp/wrong-words
run
cmp robot.toml /etc/pai/robot.toml
cmp /tmp/key /etc/lampOS/update/key.pub
[[ ! -e /etc/pai/update/key.pub && ! -e /opt/lampOS/robots ]]
[[ -x /opt/pai/robots/reachy-mini/pai-bus ]]
cmp body/main.py /opt/pai/robots/reachy-mini/body/main.py
[[ ! -e /etc/pai/parts/agent ]]
cmp ROBOT.md /etc/pai/ROBOT.md
grep -qx 'start pai.target' /tmp/calls
grep -Fxq 'ExecStart=/opt/pai/robots/reachy-mini/venv/bin/python /opt/pai/robots/reachy-mini/body/main.py' /etc/systemd/system/pai-body.service.d/reachy.conf
cmp body/motion.py /opt/pai/robots/reachy-mini/body/motion.py
for p in voice ears eyes; do
    grep -Fxq "ConditionPathExists=/etc/pai/parts/$p" "/etc/systemd/system/pai-$p.service.d/reachy.conf"
    grep -q '^Requires=pai-reachy-media.service' "/etc/systemd/system/pai-$p.service.d/reachy.conf"
done
grep -qx '# preserve' /etc/asound.conf
grep -qx 'CPUAffinity=' /etc/systemd/system/pai-name.service.d/reachy-cpu.conf
privacy=/etc/systemd/system/pai-reachy-privacy.service
grep -qx 'Environment=PAI_PRIVACY_CONTROLS=no-slide' "$privacy"
grep -qx 'ExecStart=/opt/pai/controls/current/pai-controls serve --enable --bus-root /run/pai-bus' "$privacy"
grep -qx 'CPUSchedulingPolicy=rr' "$privacy"
grep -qx 'CPUSchedulingPriority=30' "$privacy"
for p in voice ears; do
    file=/etc/systemd/system/pai-$p.service.d/reachy-privacy.conf
    grep -qx 'Requires=pai-reachy-privacy.service' "$file"
    grep -qx 'Environment=PAI_PRIVACY_CONTROLS=no-slide' "$file"
    grep -qx 'BindReadOnlyPaths=/opt/pai/robots/reachy-mini/asound.conf:/etc/asound.conf' "$file"
done
# Mirror the private bind in a test ALSA config without changing Pollen's file.
printf '</usr/share/alsa/alsa.conf>\n</opt/pai/robots/reachy-mini/asound.conf>\n' >/tmp/private-alsa.conf
export ALSA_CONFIG_PATH=/tmp/private-alsa.conf
aplay -L >/tmp/alsa
for pcm in device_micro1 device_micro2 device_speaker; do
    grep -qx "$pcm" /tmp/alsa
done
# Voice renders 24 kHz into a 16 kHz-only card: the speaker must convert.
grep -qx 'pcm.device_speaker { type plug slave.pcm "pai_playback" }' /opt/pai/robots/reachy-mini/asound.conf
/usr/bin/systemd-analyze verify /etc/systemd/system/pai-reachy-media.service "$privacy"
touch /tmp/fail
if run; then exit 1; fi
[[ $(tail -1 /tmp/calls) == 'stop pai.target' ]]
mkdir -p /tmp/robots/reachy-mini
ln -s /src/os /tmp/os
cp -R install.sh reachy /tmp/robots/reachy-mini/
cd /tmp/robots/reachy-mini
printf 'id="reachy-mini"\nname="Reachy"\n[voice]\n[agent]\ndefault="codex"\n' >robot.toml
mv /tmp/fail /tmp/recovered
before=$(grep -c '^daemon-reload' /tmp/calls)
if run; then exit 1; fi
printf '  \n' >ROBOT.md
if run; then exit 1; fi
[[ $(grep -c '^daemon-reload' /tmp/calls) == "$before" ]]
printf 'Voice only.\n' >ROBOT.md
run
cmp ROBOT.md /etc/pai/ROBOT.md
[[ $(ls /etc/pai/parts) == voice ]]
touch /etc/pai/parts/light
if run; then exit 1; fi
echo 'id="wrong"' >robot.toml
if run; then exit 1; fi
python3 -B reachy/test_media.py
echo 'Reachy installer fixture passed'
