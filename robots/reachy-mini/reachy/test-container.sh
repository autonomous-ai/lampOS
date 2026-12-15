#!/bin/bash
# Only in a disposable Debian 13 arm64 container with the repository at /src.
set -euo pipefail
[[ -f /run/.containerenv || -f /.dockerenv ]] || exit 1
[[ ! -d /run/systemd/system && ! -e /etc/lampOS && ! -e /opt/lampOS ]] || exit 1
cd /src/robots/reachy-mini
[[ -f body/main.py && -f body/motion.py && -f robot.toml && -f ROBOT.md ]] || exit 1
mkdir -p /tmp/tools /run/lock /var/lib/lampos-setup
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
root = Path("/etc/lampOS")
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
        dest = Path("/opt/lampOS") / name / "current"
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copy("/bin/true", dest / ("lamp-" + name))
    else:
        (parts / name).unlink(missing_ok=True)
controls = Path("/opt/lampOS/controls/current")
controls.mkdir(parents=True, exist_ok=True)
shutil.copy("/bin/true", controls / "lamp-controls")
for pattern in ("*.service", "*.target", "*.slice", "*.socket"):
    for unit in Path("/src/lampOS/deploy/product").glob(pattern):
        shutil.copy(unit, "/etc/systemd/system")
PY
cat >/tmp/tools/systemctl <<'SH'
#!/bin/bash
echo "$*" >>/tmp/calls
case $1 in
    cat) [[ $2 == reachy-mini-daemon.service ]] ;;
    is-active) [[ $3 != lampos.target && ! -f /tmp/fail &&
        ( $3 == lampos-reachy-privacy.service || -f /etc/lampOS/parts/${3:5:-8} ) ]] ;;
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
cp /bin/true /tmp/tools/lamp-bus
echo fixture >/tmp/key
echo '# preserve' >/etc/asound.conf
printf '[Service]\nExecStart=/bin/true\n' >/etc/systemd/system/reachy-mini-daemon.service
run() { ./install.sh /tmp/tools file:///fixture/ /tmp/key; }
run
if grep -q '^start ' /tmp/calls; then exit 1; fi
touch /var/lib/lampos-setup/done
touch /tmp/wrong-words
if run; then exit 1; fi
if grep -q '^start ' /tmp/calls; then exit 1; fi
rm /tmp/wrong-words
run
cmp robot.toml /etc/lampOS/robot.toml
[[ ! -e /etc/lampOS/parts/agent ]]
cmp ROBOT.md /etc/lampOS/ROBOT.md
grep -qx 'start lampos.target' /tmp/calls
grep -q 'body/main.py' /etc/systemd/system/lamp-body.service.d/reachy.conf
cmp body/motion.py /opt/lampOS/robots/reachy-mini/body/motion.py
for p in voice ears eyes; do
    grep -q '^Requires=lampos-reachy-media.service' "/etc/systemd/system/lamp-$p.service.d/reachy.conf"
done
grep -qx '# preserve' /etc/asound.conf
privacy=/etc/systemd/system/lampos-reachy-privacy.service
grep -qx 'Environment=LAMP_PRIVACY_CONTROLS=no-slide' "$privacy"
grep -qx 'ExecStart=/opt/lampOS/controls/current/lamp-controls serve --enable --bus-root /run/lampos-bus' "$privacy"
for p in voice ears; do
    file=/etc/systemd/system/lamp-$p.service.d/reachy-privacy.conf
    grep -qx 'Requires=lampos-reachy-privacy.service' "$file"
    grep -qx 'Environment=LAMP_PRIVACY_CONTROLS=no-slide' "$file"
    grep -qx 'BindReadOnlyPaths=/opt/lampOS/robots/reachy-mini/asound.conf:/etc/asound.conf' "$file"
done
# Mirror the private bind in a test ALSA config without changing Pollen's file.
printf '</usr/share/alsa/alsa.conf>\n</opt/lampOS/robots/reachy-mini/asound.conf>\n' >/tmp/private-alsa.conf
export ALSA_CONFIG_PATH=/tmp/private-alsa.conf
aplay -L >/tmp/alsa
for pcm in device_micro1 device_micro2 device_speaker; do
    grep -qx "$pcm" /tmp/alsa
done
/usr/bin/systemd-analyze verify /etc/systemd/system/lampos-reachy-media.service "$privacy"
touch /tmp/fail
if run; then exit 1; fi
[[ $(tail -1 /tmp/calls) == 'stop lampos.target' ]]
mkdir -p /tmp/robots/reachy-mini
ln -s /src/lampOS /tmp/lampOS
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
cmp ROBOT.md /etc/lampOS/ROBOT.md
[[ $(ls /etc/lampOS/parts) == voice ]]
touch /etc/lampOS/parts/light
if run; then exit 1; fi
echo 'id="wrong"' >robot.toml
if run; then exit 1; fi
python3 -B reachy/test_media.py
echo 'Reachy installer fixture passed'
