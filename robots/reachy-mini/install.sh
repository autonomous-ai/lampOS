#!/bin/bash
# Run on Reachy Mini Wireless. See INSTALL.md for the signed build and setup.
set -euo pipefail
umask 022
die() { echo "Reachy install: $*" >&2; exit 1; }
[[ $EUID == 0 && $# == 3 ]] || die "sudo ./install.sh ARM64_DIR CHANNEL_URL PUBLIC_KEY"
here=$(cd -- "$(dirname -- "$0")" && pwd)
bin=$(realpath -- "$1")
channel=$2
key=$3
profile=$here/robot.toml
home=/opt/pai/robots/reachy-mini
units=/etc/systemd/system
etc=/etc/pai
update=/etc/lampOS/update
daemon=reachy-mini-daemon.service
# The body's SDK, which must be the version of Pollen's daemon it speaks to.
sdk=1.16.0
pollen=/venvs/mini_daemon
[[ $(dpkg --print-architecture) == arm64 && $(cat /etc/debian_version) == 13* ]] ||
    die "expected Debian 13 arm64"
systemctl cat "$daemon" >/dev/null || die "Pollen daemon missing"
exec 9>/run/lock/pai-reachy-install
flock -n 9 || die "another installation is running"
# Never take the camera and microphone from a running pre-rename installation.
if systemctl is-active --quiet lampos.target lamp-voice.service lamp-eyes.service \
    lamp-ears.service lamp-body.service lampos-reachy-media.service lampos-reachy-privacy.service; then
    die "stop the previous lampos.target before reinstalling"
fi
if systemctl is-active --quiet pai.target pai-voice.service pai-eyes.service \
    pai-ears.service pai-body.service pai-reachy-media.service pai-reachy-privacy.service; then
    die "stop pai.target before reinstalling"
fi
[[ -s $key && -x $bin/lamp-update ]] || die "missing public key or updater"
[[ $channel == https://*/ || $channel == file:///*/ ]] || die "expected a channel folder URL"
[[ ! -e $update/key.pub ]] || cmp -s "$key" "$update/key.pub" || die "update key differs"
[[ $(df -Pk /opt | awk 'END {print $4}') -ge 2097152 ]] || die "less than 2 GiB free in /opt"
# Check both the supplied bootstrap and the programs we will actually start.
arm64() {
    [[ -x $1 ]] || die "missing executable $1"
    python3 - "$1" <<'PY'
import sys
with open(sys.argv[1], 'rb') as f:
    h = f.read(20)
if h[:6] != b'\x7fELF\x02\x01' or h[18:] != b'\xb7\x00':
    sys.exit(f'{sys.argv[1]} is not an arm64 ELF')
PY
}
arm64 "$bin/lamp-update"
help=$("$bin/lamp-update" --help)
[[ $help == *--robot* ]] || die "need the robot-aware lamp-update build"

# Validate the Reachy-specific mapping before touching systemd. Lane A is
# authoritative for the full schema and writes the actual profile and markers.
parts=$(python3 - "$profile" "$etc/robot.toml" <<'PY'
import pathlib, sys, tomllib
source, installed = map(pathlib.Path, sys.argv[1:])
words = source.with_name("ROBOT.md")
if not words.is_file() or words.is_symlink() or words.stat().st_size > 4096:
    sys.exit('expected a regular ROBOT.md of at most 4096 bytes')
instructions = words.read_text(encoding='utf-8')
if not instructions.strip() or '\0' in instructions:
    sys.exit('invalid ROBOT.md')
r = tomllib.loads(source.read_text())
if installed.exists() and tomllib.loads(installed.read_text()).get('id') != 'reachy-mini':
    sys.exit('another robot is installed')
if r.get('id') != 'reachy-mini' or not isinstance(r.get('voice'), dict):
    sys.exit('expected Reachy Mini with voice')
if set(r) - set('schema id name limits agent voice ears eyes body'.split()):
    sys.exit('unsupported Reachy part')
if 'eyes' in r and (r['eyes'].get('driver') != 'rpicam' or 'usb' in r['eyes']):
    sys.exit('expected rpicam eyes')
if 'body' in r and r['body'].get('program') != '/opt/pai/robots/reachy-mini/body/main.py':
    sys.exit('unexpected body program')
print(' '.join(p for p in ('voice','ears','eyes','body') if p in r))
PY
)
has() { [[ " $parts " == *" $1 "* ]]; }
# A daemon of another version misreads the SDK's poses: Pollen 1.9.0 under the
# 1.16.0 SDK turned the body 94 degrees with IK errors once the motors were on
# (#10751). Pollen's own updater brings its daemon to a new version.
if has body; then
    # Read-only: the daemon's own package record (its METADATA), never its
    # code. One record, a real folder, its Name reachy-mini and its Version
    # the folder's; anything else is no version (Core Loop's HOLD on #11540).
    pollen_has=$(python3 -I - "$pollen" <<'PY' || echo "unreadable (the check failed)"
import email.parser, glob, os, re, sys
root = sys.argv[1]
sites = glob.glob(os.path.join(root, 'lib', 'python3*', 'site-packages'))
if not sites:
    print(f'not found (no daemon environment at {root})')
    sys.exit()
versions, bad = set(), []
for site in sites:
    for entry in sorted(glob.glob(os.path.join(site, '*.dist-info'))):
        folder = os.path.basename(entry)[:-len('.dist-info')]
        name, _, version = folder.partition('-')
        if re.sub(r'[-_.]+', '-', name).lower() != 'reachy-mini':
            continue
        meta = os.path.join(entry, 'METADATA')
        if os.path.islink(entry) or not os.path.isdir(entry):
            bad.append(f'{folder}: not a package folder')
        elif os.path.islink(meta) or not os.path.isfile(meta) or os.path.getsize(meta) > 1 << 20:
            bad.append(f'{folder}: no METADATA')
        else:
            with open(meta, encoding='utf-8', errors='replace') as f:
                head = email.parser.Parser().parse(f, headersonly=True)
            said = (head.get('Name') or '', (head.get('Version') or '').strip())
            if re.sub(r'[-_.]+', '-', said[0]).lower() != 'reachy-mini':
                bad.append(f'{folder}: its Name is {said[0] or "missing"}')
            elif said[1] != version:
                bad.append(f'{folder}: its Version is {said[1] or "missing"}')
            else:
                versions.add(version)
if bad:
    print('unreadable (' + '; '.join(bad) + ')')
elif len(versions) > 1:
    print('ambiguous (' + ', '.join(sorted(versions)) + ')')
else:
    print(next(iter(versions), 'not found'))
PY
)
    [[ $pollen_has == "$sdk" ]] ||
        die "Pollen's daemon is reachy-mini $pollen_has, the body needs $sdk: update Reachy through Pollen first"
fi
if has eyes; then
    [[ -x /usr/bin/rpicam-vid ]] || die "install rpicam-apps first"
fi
install -d "$home" "$etc" "$update"
if has body; then
    arm64 "$bin/pai-bus"
    [[ -f $here/body/main.py && -f $here/body/motion.py ]] || die "missing Reachy body"
    # Use offline wheels. Never change Pollen's venv.
    python3 -m venv "$home/venv"
    "$home/venv/bin/python" -m pip install --no-index --find-links "$bin/wheels" \
        "reachy-mini==$sdk" numpy scipy
    install -m755 "$bin/pai-bus" "$home/pai-bus"
    install -d "$home/body"
    install -m644 "$here"/body/{main,motion}.py "$home/body/"
fi
if [[ ! -e $update/key.pub ]]; then install -m644 "$key" "$update/key.pub"; fi
install -m644 "$here"/reachy/{media.py,asound.conf} "$home/"
# The media unit also identifies this Pollen-managed host to lamp-update.
install -m644 "$here"/reachy/pai-reachy-{media,privacy}.service "$units/"
deploy=$here/../../os/deploy/robots/reachy-mini
dropin() {
    install -d "$units/$1.d"
    local dest="$units/$1.d/${2:-reachy}.conf"
    cat >"$dest.new"
    mv -f "$dest.new" "$dest"
}
if has body; then
    dropin pai-body.service <"$deploy/body.conf"
else
    printf '[Unit]\nConditionPathExists=%s/parts/body\n' "$etc" | dropin pai-body.service
fi
for part in voice ears eyes; do
    {
        echo '[Unit]'
        echo "ConditionPathExists=$etc/parts/$part"
        echo 'Requires=pai-reachy-media.service'
        echo 'After=pai-reachy-media.service'
        echo '[Service]'
        case $part in
            ears) echo 'ExecStartPre=' ;;
            eyes) echo 'UnsetEnvironment=PAI_EYES_NPU LAMP_EYES_NPU' ;;
        esac
    } | dropin "pai-$part.service"
done
for part in voice ears; do
    dropin "pai-$part.service" reachy-privacy <"$deploy/privacy.conf"
done
# The product pins Name to cores 6 and 7 of the lamp's eight; a Raspberry Pi 5
# has four, and systemd refuses the start (status 216/CPUAFFINITY).
printf '[Service]\nCPUAffinity=\n' | dropin pai-name.service reachy-cpu
# No Lamp serial driver, UVC reset (the eyes' camera helper, resident on the bus since #10152), NPU, setup AP or
# Lamp board peripherals.
for unit in body-port eyes-camera-helper npu setup setup-recover setup-wifi-restore \
    setup-wifi@ controls waking air air-clock expression; do
    printf '[Unit]\nConditionPathExists=!%s/pai-reachy-media.service\n' "$units" | dropin "pai-$unit.service"
done
for socket in setup-wifi; do
    printf '[Unit]\nConditionPathExists=!%s/pai-reachy-media.service\n' "$units" | dropin "pai-$socket.socket"
done
systemctl daemon-reload
"$bin/lamp-update" install --channel-url "$channel" --key-file "$update/key.pub" \
    --setup off --robot "$profile"
cmp "$profile" "$etc/robot.toml"
cmp "$here/ROBOT.md" "$etc/ROBOT.md"
arm64 /opt/pai/controls/current/pai-controls
grep -q -- ' --controls-mute /var/lib/pai/voice/mute/record.json ' "$units/pai-voice.service" ||
    die "voice lacks its persistent mute record"
for part in voice ears eyes body light air controls expression; do
    marker=$etc/parts/$part
    if has "$part"; then
        [[ -f $marker && ! -s $marker ]] || die "missing or bad $part marker"
        [[ -f $units/pai-$part.service ]] || die "missing $part unit"
        if [[ $part != body ]]; then arm64 "/opt/pai/$part/current/pai-$part"; fi
    else
        [[ ! -e $marker ]] || die "unexpected $part marker"
    fi
done
systemctl daemon-reload
if [[ ! -f /var/lib/pai-setup/done ]]; then
    echo "Installed. Complete lampOS provisioning before starting pai.target."
    exit 0
fi
start_robot() {
    systemctl start pai.target || return 1
    systemctl is-active --quiet pai-reachy-privacy.service || return 1
    for part in $parts; do
        systemctl is-active --quiet "pai-$part.service" || return 1
    done
}
if ! start_robot; then
    systemctl stop pai.target
    die "start failed, stopped lampOS to return the devices"
fi
