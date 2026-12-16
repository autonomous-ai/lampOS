#!/bin/sh
# Dry runs only. No SSH, system service, servo or camera is needed.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME=$tmp
sh cloud-on.sh --dry-run lamp-4ace ./pai-cloud >"$tmp/cloud"
grep -Fq '/product/pai-cloud.service' "$tmp/cloud"
grep -Fq '/opt/pai/cloud/<sha256>/pai-cloud' "$tmp/cloud"
grep -Fq 'Environment=PAI_CLOUD=on' "$tmp/cloud"
grep -Fq 'Conflicts=os-server.service' "$tmp/cloud"
grep -Fq 'systemctl start pai-cloud' "$tmp/cloud"
grep -Fq 'journalctl -u pai-cloud' "$tmp/cloud"
sed -n 's/^ConditionPathExists=//p' ../product/pai-cloud.service >"$tmp/unit"
sed -n 's/^  checks: //p' "$tmp/cloud" >"$tmp/conditions"
diff -u "$tmp/unit" "$tmp/conditions"
sh cloud-on.sh --dry-run --on-lamp undo >"$tmp/undo"
grep -Fq 'systemctl stop pai-cloud' "$tmp/undo"
grep -Fq '/etc/systemd/system/pai-cloud.service.d/cloud-on.conf' "$tmp/undo"

sh fold-and-start.sh --dry-run >"$tmp/body"
grep -Fq 'systemctl is-active pai-body' "$tmp/body"
grep -Fq '/.local/share/pai-voice/motor-inspect-50e8de4e/pai-body-inspect' "$tmp/body"
grep -Fq 'journalctl -u pai-body' "$tmp/body"
grep -Fq 'ConditionHost=lamp-4ace' pai-body.service
grep -Fq '/pai-body --device' pai-body.service

# Use this test's process for CPU readings and a private journal with one match.
cat >"$tmp/systemctl" <<'SH'
#!/bin/sh
[ "$*" = 'show -p MainPID --value pai-eyes' ] || exit 1
echo "$TEST_PID"
SH
cat >"$tmp/journalctl" <<'SH'
#!/bin/sh
[ "$1 $2" = '-u pai-eyes' ] || exit 1
echo 'pai-eyes: mouth open 0.1'
echo '-- cursor: one'
SH
chmod +x "$tmp/systemctl" "$tmp/journalctl"
if [ -r "/proc/$$/stat" ]; then
    TEST_PID=$$ PATH="$tmp:$PATH" sh eyes-cost.sh 1 1 >"$tmp/eyes"
    grep -Fq 'mesh runs 1 (' "$tmp/eyes"
else
    echo 'Skipping the CPU sample without Linux /proc'
fi
