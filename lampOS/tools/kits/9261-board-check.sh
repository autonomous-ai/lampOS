#!/bin/bash
# Run on lamp-dbda under its board lease, after 1374 (17233) is installed.
# sudo bash 9261-board-check.sh install ./lamp-voice "$(date -d '2026-12-01 11:00 UTC' +%s)"
# sudo bash 9261-board-check.sh collect >9261-row.txt
# sudo bash 9261-board-check.sh restore
# The third install argument is the absolute UTC restore deadline, in Unix seconds.
# Only the voice service sees the candidate. The timed restore survives SSH loss.
set -euo pipefail
export LC_ALL=C
umask 077
unit=lamp-voice.service
work=/run/lamp-voice-9261
drop=/run/systemd/system/lamp-voice.service.d/92-9261-mic2.conf
timer=lamp-voice-9261-restore
current=/opt/lampOS/voice/current/lamp-voice
candidate=f2945046a4fa21a50606afb2a4311c3123671bdf8f18f8a977cb7151208773cc
stable=c190b746e4c560e4d78e7deea3040cd1fe662c77171919db432ce20799521982
die() { echo "$*" >&2; exit 1; }
prop() { systemctl show "$unit" -p "$1" --value; }
sha() { sha256sum -- "$1" | cut -d ' ' -f1; }
confirm_voice() {
    local pid
    systemctl is-active --quiet "$unit" &&
        pid=$(prop MainPID) && [[ $pid =~ ^[1-9][0-9]*$ ]] &&
        [[ $(sha "/proc/$pid/exe") == "$1" ]]
}
voice_status() {
    python3 - "$(prop MainPID)" <<'PY'
import json, os, pathlib, re, sys
pid = int(sys.argv[1])
args = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
mic2 = any(a == b"--microphone" and b == b"mic2" for a, b in zip(args, args[1:]))
mic2 |= any(a == b"--microphone-device" and b == b"plug:device_micro2" for a, b in zip(args, args[1:]))
pending, capture = [pid], set()
while pending:
    proc = pathlib.Path("/proc") / str(pending.pop())
    try:
        pending.extend(map(int, (proc / "task" / proc.name / "children").read_text().split()))
        for fd in (proc / "fd").iterdir():
            try:
                target = os.readlink(fd)
                if re.fullmatch(r"/dev/snd/pcmC\d+D\d+c", target):
                    capture.add(target)
            except FileNotFoundError:
                pass
    except (FileNotFoundError, ProcessLookupError):
        continue
try:
    mute = json.loads(pathlib.Path("/var/lib/lampOS/voice/mute/record.json").read_text())["muted"]
except (OSError, ValueError, KeyError):
    mute = None
print(json.dumps(dict(voice_pid=pid, mic2_configured=mic2, capture_devices=sorted(capture), software_muted=mute)))
if not mic2:
    sys.exit("live voice argv does not select mic2")
PY
}
restore() {
    if [[ -e $drop ]]; then
        cmp -s "$work/override" "$drop" || die "Unrecognized drop-in. Inspect $drop"
        rm -- "$drop"
        systemctl daemon-reload
        systemctl reset-failed "$unit"
        systemctl restart "$unit"
    elif ! confirm_voice "$(sha "$current")"; then
        # A previous restore may have stopped just after removing its drop-in.
        [[ -s $work/stable.path ]] || die "No saved restore record"
        systemctl daemon-reload
        systemctl reset-failed "$unit"
        systemctl restart "$unit"
    fi
    confirm_voice "$(sha "$current")" || die "Running executable differs from current stable"
    printf 'restored path=%s sha256=%s\n' "$(readlink -f "$current")" "$(sha "$current")"
    systemctl stop "$timer.timer" || true
    local status
    for _ in {1..15}; do
        status=$(voice_status) || return 1
        if [[ $status == *'"software_muted": true'* || $status == *'"capture_devices": ["/dev/snd/'* ]]; then
            printf '%s\n' "$status"
            return 0
        fi
        sleep 1
    done
    printf '%s\n' "$status"
    echo "Stable voice is running. Capture FD unobserved. Check the physical mute position and mic2 health" >&2
}
install_candidate() {
    local binary=$1 end=$2 now invocation deadline path
    [[ $(hostname -s) == lamp-dbda ]] || die "This kit is for lamp-dbda"
    [[ ! -e $drop && ! -e $work/invocation ]] || die "A run already exists. Inspect $work"
    if systemctl is-active --quiet "$timer.timer"; then die "Rollback timer already active"; fi
    [[ ! -e /var/lib/lampos-update/journal.json ]] || die "An update is in progress"
    [[ $end =~ ^[0-9]{10}$ ]] || die "Supply the slot end as Unix seconds"
    now=$(date +%s)
    (( end > now && end - now <= 3600 )) || die "Start within one hour of the restore deadline"
    [[ $(sha "$binary") == "$candidate" && $(sha "$current") == "$stable" ]] || die "Candidate or stable voice digest mismatch"
    python3 -c 'import json; assert json.load(open("/var/lib/lampos-update/state.json"))["installed"]["sequence"] == 17233, "dbda must have build 17233"'
    confirm_voice "$stable" || die "Stable voice must already be running"
    voice_status
    path=$(readlink -f "$current")
    [[ $path =~ ^/opt/lampOS/voice/[a-zA-Z0-9._/-]+/lamp-voice$ ]] || die "Unexpected stable target $path"
    printf '%s\n' "$path" > "$work/stable.path"
    printf '%s\n' "$stable" > "$work/stable.sha256"
    install -m 0755 -- "$binary" "$work/lamp-voice"
    [[ $(sha "$work/lamp-voice") == "$candidate" ]] || die "Staged binary digest mismatch"
    install -m 0700 -- "$0" "$work/kit.sh"
    printf '[Service]\nBindReadOnlyPaths=%s:%s\n' "$work/lamp-voice" "$path" > "$work/override"
    deadline=$(date -u -d "@$end" '+%Y-%m-%d %H:%M:%S UTC')
    systemd-run --quiet --unit="$timer" --on-calendar="$deadline" --timer-property=AccuracySec=1s /bin/bash "$work/kit.sh" restore
    systemctl is-active --quiet "$timer.timer" || die "Rollback timer inactive"
    trap 'trap - ERR; restore' ERR
    mkdir -p -- "${drop%/*}"
    install -m 0644 -- "$work/override" "$drop"
    systemctl daemon-reload
    systemctl restart "$unit"
    confirm_voice "$candidate"
    invocation=$(prop InvocationID)
    [[ $invocation =~ ^[0-9a-f]{32}$ ]]
    printf '%s\n' "$invocation" > "$work/invocation"
    sleep 3
    confirm_voice "$candidate" && [[ $(prop InvocationID) == "$invocation" ]] || { restore; die "Voice restarted during startup"; }
    voice_status
    trap - ERR
    printf 'trial=%s baseline=%s rollback=%s\n' "$invocation" "$path" "$deadline"
}
collect() {
    local id sessions
    id=$(cat "$work/invocation")
    [[ $id =~ ^[0-9a-f]{32}$ ]] || die "Missing trial invocation"
    sessions=/var/lib/lampOS/voice/sessions/$id
    [[ $(sha "$work/lamp-voice") == "$candidate" ]] || die "Wrong turn-times executable"
    local evidence
    evidence=$(mktemp -d "$work/collect.XXXXXX")
    if [[ -d $sessions ]]; then
        "$work/lamp-voice" turn-times "$sessions" > "$evidence/turns"
    else
        echo "No session directory for $id. Reporting journal coverage only" >&2
        : > "$evidence/turns"
    fi
    journalctl --no-pager -o short-monotonic "_SYSTEMD_INVOCATION_ID=$id" --grep='mic2 source clock:|request [0-9]+ first answer audio [0-9]+ ms after the words were heard' > "$evidence/journal" || [[ $? == 1 ]]
    python3 - "$evidence" "$id" <<'PY'
import collections, json, math, pathlib, re, statistics, sys
root = pathlib.Path(sys.argv[1])
print("voice_invocation", sys.argv[2])
cost = re.compile(r"mic2 source clock: (\d+) reads, (\d+) blocks, (\d+) link queries, (\d+) qualified cursors, (\d+) stamped blocks, (\d+) query CPU ns, (\d+) total read CPU ns")
audio = re.compile(r"request (\d+) first answer audio (\d+) ms after the words were heard")
counts = [0]*7
first = collections.defaultdict(set)
for line in (root / "journal").read_text().splitlines():
    stamp = re.match(r"^\s*(\[\s*[0-9.]+\])", line)
    at = stamp[1] if stamp else ""
    if match := cost.search(line):
        print(at, match[0])
        counts = [a + int(b) for a, b in zip(counts, match.groups())]
    if match := audio.search(line):
        print(at, match[0])
        first[int(match[1])].add(int(match[2]))
reads, blocks, queries, qualified, stamped, qcpu, rcpu = counts
print(json.dumps(dict(reads=reads, blocks=blocks, queries=queries, qualified=qualified, stamped=stamped,
    coverage_pct=100*stamped/blocks if blocks else None, query_cpu_ns_per_query=qcpu/queries if queries else None,
    query_cpu_ns_per_block=qcpu/blocks if blocks else None, read_cpu_ns_per_block=rcpu/blocks if blocks else None)))
rows = []
for line in (root / "turns").read_text().splitlines():
    row = json.loads(line)
    if "turn" not in row:
        continue
    times = first[row["turn"]]
    result = dict(turn=row["turn"], source_to_first_write_ms=row["source_to_first_write_ms"],
                  decision_to_write_ms=row["first_sound_ms"], logged_first_audio_ms=next(iter(times)) if len(times)==1 else None)
    rows.append(result)
    print(json.dumps(result))
def quantiles(values):
    return [statistics.median(values), sorted(values)[math.ceil(.9*len(values))-1]] if values else None
for label, sample in (("all", rows), ("paired", [r for r in rows if r["source_to_first_write_ms"] is not None and r["logged_first_audio_ms"] is not None])):
    ranges = [r["source_to_first_write_ms"] for r in sample if r["source_to_first_write_ms"] is not None]
    logged = [r["logged_first_audio_ms"] for r in sample if r["logged_first_audio_ms"] is not None]
    print(json.dumps(dict(sample=label, turns=len(sample), answered=sum(r["decision_to_write_ms"] is not None for r in sample),
        source_timed=len(ranges), logged_audio_n=len(logged), lower_p50_p90_ms=quantiles([v[0] for v in ranges]),
        upper_p50_p90_ms=quantiles([v[1] for v in ranges]), logged_audio_p50_p90_ms=quantiles(logged))))
PY
    if [[ -e $drop ]] && { ! confirm_voice "$candidate" || [[ $(prop InvocationID) != "$id" ]]; }; then
        bash "$work/kit.sh" restore
        die "Trial voice changed invocation. Restored stable. Counts above cover only the recorded invocation"
    fi
}
[[ $(id -u) == 0 ]] || die "Run under the board operator's service-management privileges"
install -d -m 0700 "$work"
if [[ ${1:-} != collect ]]; then
    exec 9>"$work/operation.lock"
    flock -w 30 9 || die "Another kit operation is running"
fi
case "${1:-}" in
    install) [[ $# == 3 ]] || die "install CANDIDATE END_UNIX_SECONDS"; install_candidate "$2" "$3" ;;
    collect) [[ $# == 1 ]] || die "collect takes no arguments"; collect ;;
    restore) [[ $# == 1 && -s $work/stable.path ]] || die "No saved trial"; restore ;;
    *) die "Use install, collect or restore" ;;
esac
