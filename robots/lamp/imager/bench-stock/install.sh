#!/bin/bash
# Run from a trusted read-only seed in an ARM64 image builder, with a fresh
# writable 20876 root partition clone as the third virtio disk.
set -euo pipefail
cd /media/seed
systemd-detect-virt --vm --quiet
test "$(uname -m)" = aarch64
test ! -e /sys/fs/selinux/enforce
test "$(findmnt -no OPTIONS /media/seed | cut -d, -f1)" = ro
sha256sum --quiet -c stock.sha256
read -r seq commit updater < identity
test "$seq" = 21233 || test "$seq" = 21434
test "$(blkid -s TYPE -o value /dev/vdc)" = ext4
root=$(mktemp -d)
mount /dev/vdc "$root"
trap 'umount "$root"; rmdir "$root"' EXIT
grep -qx 'VERSION_CODENAME=bookworm' "$root/etc/os-release"
chroot "$root" /lib/systemd/systemd --version | grep '^systemd 252 '
test ! -e "$root/var/lib/lampos-setup/done"
cmp key.pub "$root/etc/lampOS/update/key.pub"
check_clean() {
    for file in var/lib/lampos-tasks/.harness/{auth,connections} \
                var/lib/lampos-setup/done etc/lampOS/body/lamp.env; do
        test ! -e "$root/$file"
        test ! -L "$root/$file"
    done
}
check_clean
python3 - "$root" <<'PY'
import json, sys
from pathlib import Path
state = json.loads((Path(sys.argv[1]) / 'var/lib/lampos-update/state.json').read_bytes())
if state['installed']['sequence'] != 20876:
    raise SystemExit('expected the stock 20876 image')
PY
# The signed files_url remains authoritative. Use the builder's resolver
# only in the private mount namespace. Never copy a host credential.
unshare --mount --fork bash -eu -o pipefail -s "$root" <<'INNER'
mount --make-rprivate /
root=$1
mount -t proc proc "$root/proc"
mount --rbind /sys "$root/sys"
mount --rbind /dev "$root/dev"
mount -t tmpfs tmpfs "$root/run"
mkdir "$root/run/stock"
mount --bind /media/seed "$root/run/stock"
mount -o remount,bind,ro "$root/run/stock"
install -m755 /media/seed/lamp-update "$root/run/updater"
mkdir -p "$root/run/systemd/resolve"
for file in resolv.conf stub-resolv.conf; do
    cp -L /run/systemd/resolve/resolv.conf "$root/run/systemd/resolve/$file"
done
if test ! -L "$root/etc/resolv.conf"; then
    mount --bind "$root/run/systemd/resolve/resolv.conf" "$root/etc/resolv.conf"
fi
# 20876 already includes the link that imager phase 4b creates after install.
# A second install seeing it would request a live user manager in the chroot.
# Keep the launcher itself, its store and its installation record intact.
link="$root/usr/local/bin/harness"
saved="$link.bench-before-install"
test "$(readlink "$link")" = /var/lib/lampos-tasks/.local/bin/harness
test ! -e "$saved" && test ! -L "$saved" || exit 1
inode=$(stat -c %i "$link")
mv -T "$link" "$saved"
restore_launcher() {
    test ! -e "$link" && test ! -L "$link" || exit 1
    mv -T "$saved" "$link"
    test "$(stat -c %i "$link")" = "$inode"
}
trap restore_launcher EXIT
chroot "$root" /run/updater install --setup on --channel lamp-voice \
    --channel-url file:///run/stock/ --key-file /etc/lampOS/update/key.pub
trap - EXIT
restore_launcher
cd "$root"
mkdir .pivot-old
pivot_root . .pivot-old
umount -l /.pivot-old
rmdir /.pivot-old
cd /
exec /opt/lampOS/update/current/lamp-update agents-preinstall
INNER
check_clean
for unit in lamp-setup.service lampos-setup-done.path lamp-update.service; do
    test -L "$root/etc/systemd/system/multi-user.target.wants/$unit"
done
for file in etc/lampOS/setup/{serve,reset-plan}.json opt/lampOS/setup/current/lamp-setup \
            etc/systemd/system/lamp-openclaw-gateway.service; do
    chroot "$root" test -f "/$file"
done
chroot "$root" sha256sum /opt/lampOS/update/current/lamp-update | grep "^$updater "
for name in harness hermes openclaw; do
    chroot "$root" test -x "/usr/local/bin/$name"
done
python3 - "$root" "$seq" "$commit" <<'PY'
import json, sys
from pathlib import Path
records = Path(sys.argv[1]) / 'var/lib/lampos-update'
state = json.loads((records / 'state.json').read_bytes())
if state['installed'] != dict(sequence=int(sys.argv[2]), commit=sys.argv[3]) or state.get('systemd_owed'):
    raise SystemExit('wrong stock installation')
for name in ('harness', 'hermes', 'openclaw'):
    if json.loads((records / (name+'-install.json')).read_bytes())['install'] != 'installed':
        raise SystemExit(name+' incomplete')
print('stock verified',sys.argv[2],sys.argv[3], '3 agents')
PY
sync
