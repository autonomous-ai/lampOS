#!/bin/bash
# Run on lamp-dbda under its board lease, after 1374 (17233) is installed.
# sudo bash 9261-board-check.sh install ./lamp-voice "$(date -d '2026-12-01 12:00 UTC' +%s)"
# sudo bash 9261-board-check.sh collect >9261-row.txt
# sudo bash 9261-board-check.sh restore
# The third install argument is the absolute UTC restore deadline, in Unix seconds.
# Only the voice service sees the candidate. The timed restore survives SSH loss.
set -euo pipefail
export LC_ALL=C
umask 077
unit=lamp-voice.service
work=/run/lamp-voice-9261-rerun
stage=/var/lib/lamp-voice-9261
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
    python3 - "$(prop MainPID)" "$(prop ExecMainStartTimestampMonotonic)" <<'PY'
import json, os, pathlib, re, stat, sys, time
pid = int(sys.argv[1])
args = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
mic2 = any(a == b"--microphone" and b == b"mic2" for a, b in zip(args, args[1:]))
mic2 |= any(a == b"--microphone-device" and b == b"plug:device_micro2" for a, b in zip(args, args[1:]))
pending, capture, seen = [pid], set(), set()
while pending:
    child = pending.pop()
    if child in seen:
        continue
    seen.add(child)
    proc = pathlib.Path("/proc") / str(child)
    try:
        for children in (proc / "task").glob("*/children"):
            try:
                pending.extend(map(int, children.read_text().split()))
            except (FileNotFoundError, ProcessLookupError):
                continue
        for fd in (proc / "fd").iterdir():
            try:
                target = os.readlink(fd)
                if re.fullmatch(r"/dev/snd/pcmC\d+D\d+c", target):
                    capture.add(target)
            except FileNotFoundError:
                pass
    except (FileNotFoundError, ProcessLookupError):
        continue
# The retained bus packet is one JSON header, a newline, then the JSON payload.
def live_mute():
    try:
        fd = os.open("/run/lampos-bus/voice/mute/latest", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as stream:
            if not stat.S_ISREG(os.fstat(fd).st_mode):
                return None, None, "invalid_packet"
            packet = stream.read(60_001)
        if len(packet) > 60_000:
            return None, None, "invalid_packet"
        raw_header, payload = packet.split(b"\n", 1)
        h, value = json.loads(raw_header), json.loads(payload)["muted"]
        if (h["topic"] != "voice/mute" or h["kind"] != "latest" or h["enc"] != "json"
                or h["type"] != "lamp_msgs/VoiceMute" or h["source"] != "voice"
                or not re.fullmatch(r"[0-9a-f]{16}", h["boot"]) or h["seq"] < 1
                or not isinstance(value, bool)):
            return None, None, "invalid_packet"
        at = h["at_us"]
        age = time.monotonic_ns() // 1000 - at
        start = int(sys.argv[2])
        if not 0 < start <= at:
            return None, None, "outside_service_invocation"
        if h.get("clock") is not None:
            if h["clock"] != pathlib.Path("/proc/sys/kernel/random/boot_id").read_text().strip():
                return None, None, "different_boot"
        elif not 0 <= time.time_ns() // 1_000_000 - h["at_unix_ms"] < 3_000:
            return None, None, "stale"
        if not 0 <= age < 1_000 * min(3_000, h["expires_ms"]):
            return None, None, "stale"
        return value, age // 1000, "fresh"
    except OSError:
        return None, None, "unavailable"
    except (ValueError, KeyError, TypeError):
        return None, None, "invalid_packet"

mute, age, observation = live_mute()
print(json.dumps(dict(voice_pid=pid, mic2_configured=mic2, capture_devices=sorted(capture),
                      software_muted=mute, voice_mute_age_ms=age, voice_mute_observation=observation)))
if not mic2:
    sys.exit("live voice argv does not select mic2")
PY
}
# Recovered read gaps are journal lines. Their causes are in the voice metadata
# ring. The existing stalls-capture files measure capture work/gaps of >=50 ms.
capture_health() {
    python3 - "$1" "$work" "$2" "$3" <<'HEALTH_PY'
"""Capture health for one boot. Persist counts and timings only."""
import collections
import json
import math
import os
import pathlib
import re
import selectors
import statistics
import subprocess
import sys
import tempfile
import time

SAMPLES = pathlib.Path("/var/lib/lampOS/voice/sessions")
STALLS = pathlib.Path("/run/lampos-voice")
GAP = re.compile(r"the microphone stalled (\d+) ms; (\d+) late frames dropped")
COST = re.compile(r"mic2 source clock: \d+ reads, (\d+) blocks, \d+ link queries, \d+ qualified cursors, (\d+) stamped blocks, (\d+) query CPU ns, (\d+) total read CPU ns")
CPU = re.compile(r"capture: thread CPU ([\d.]+) % on CPU \S+ over the last (\d+) s,")
REASONS = ("PartialTimeout", "XRun", "ReadBudgetExceeded", "ReferenceBacklog")
def mono():
    return time.monotonic_ns() // 1000

def save(path, value):
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as f:
        json.dump(value, f)
        f.write("\n")
    os.replace(f.name, path)

def distribution(values):
    if not values:
        return None
    values = sorted(values)
    return dict(n=len(values), total=sum(values), p50=statistics.median(values),
                p90=values[math.ceil(.9 * len(values)) - 1], maximum=values[-1])

def capture_process_cpu(main_pid):
    # The process is the current service's capture worker, including its threads.
    # This lifetime can be shorter or longer than the comparison window.
    hz = os.sysconf("SC_CLK_TCK")
    for thread in pathlib.Path(f"/proc/{main_pid}/task").glob("*"):
        try:
            children = (thread/"children").read_text().split()
        except FileNotFoundError:
            continue
        for pid in children:
            proc = pathlib.Path("/proc")/pid
            try:
                args = (proc/"cmdline").read_bytes().split(b"\0")
                if args[1:3] != [b"worker", b"capture"]:
                    continue
                fields = (proc/"stat").read_text().rsplit(")", 1)[1].split()
                cpu = (int(fields[11]) + int(fields[12])) / hz
                wall = time.clock_gettime(time.CLOCK_BOOTTIME) - int(fields[19])/hz
                if wall > 0:
                    return dict(pid=int(pid), cpu_seconds=cpu, wall_seconds=wall, cpu_pct=100*cpu/wall)
            except (FileNotFoundError, ProcessLookupError):
                continue
    return None

class Health:
    def __init__(self, start):
        self.start = start
        self.ids = set()
        self.journal_n = 0
        self.reasons = collections.Counter()
        self.gaps = []
        self.late = []
        self.blocks = self.stamped = self.qcpu = self.rcpu = self.cost_reports = 0
        self.cpu_seconds = self.cpu_wall = 0
        self.positions = {}
        self.events = {}
        self.stalls = {}
        self.meta_seen = set()
        self.stall_file_seen = False

    def journal(self, row, end):
        at = int(row["__MONOTONIC_TIMESTAMP"])
        if not self.start <= at < end:
            return
        self.journal_n += 1
        instance = row.get("_SYSTEMD_INVOCATION_ID", "")
        if re.fullmatch(r"[0-9a-f]{32}", instance):
            self.ids.add(instance)
        msg = row.get("MESSAGE", "")
        if not isinstance(msg, str):
            return
        if gap := GAP.search(msg):
            self.gaps.append(int(gap[1]))
            self.late.append(int(gap[2]))
        if cost := COST.search(msg):
            self.cost_reports += 1
            blocks, stamped, qcpu, rcpu = map(int, cost.groups())
            self.blocks += blocks
            self.stamped += stamped
            self.qcpu += qcpu
            self.rcpu += rcpu
        if cpu := CPU.search(msg):
            self.cpu_seconds += float(cpu[1]) * int(cpu[2]) / 100
            self.cpu_wall += int(cpu[2])
        # Count fault reports, excluding model/transcript text containing a reason word.
        for reason in REASONS:
            if re.search(r"(?:Discontinuity\(|ResetRequired\(|reference |capture: |capture fault: )"
                         + reason + r"\b", msg, re.I):
                self.reasons[reason] += 1

    def read(self, path, accept, needles):
        # Complete newline-terminated records only. The metadata ring truncates and
        # reuses inodes. On rotation, rescanning is safe because events have identities.
        with path.open("rb") as f:
            stat = os.fstat(f.fileno())
            inode, offset, marker = self.positions.get(path, (None, 0, b""))
            if inode == stat.st_ino and offset and stat.st_size >= offset:
                f.seek(offset - len(marker))
                if f.read(len(marker)) != marker:
                    f.seek(0)
            while line := f.readline():
                if not line.endswith(b"\n"):
                    f.seek(-len(line), 1)
                    break
                if any(key in line for key in needles):
                    accept(json.loads(line))
            pos = f.tell()
            f.seek(max(0, pos-64))
            self.positions[path] = (stat.st_ino, pos, f.read(min(64,pos)))

    def files(self, end):
        for session in self.ids:
            def event(row):
                detail = row.get("details") or {}
                if row.get("kind") == "capture_gap_closed":
                    reason, at = detail.get("reason"), detail.get("closed_at_us")
                elif row.get("kind") == "reference_fault" and row.get("worker") == "capture":
                    reason, at = detail.get("reason"), detail.get("at_us")
                    if reason == "reference_backlog":
                        reason = "ReferenceBacklog"
                else:
                    return
                if isinstance(at, int) and self.start <= at and (end is None or at < end) and reason in REASONS:
                    self.events[session, at, reason] = reason
            for path in (SAMPLES/session/"metadata").glob("events-*.jsonl"):
                self.read(path, event, (b'"capture_gap_closed"', b'"reference_fault"'))
                self.meta_seen.add(session)
        def stall(row):
            at, kind = row.get("at_us"), row.get("kind")
            if row.get("role") == "capture" and kind in ("gap","work") and self.start <= at and (end is None or at < end):
                self.stalls[row["pid"], at, kind] = row["ms"]
        for path in STALLS.glob("stalls-capture*.log"):
            try:
                self.read(path, stall, (b'"capture"',))
                self.stall_file_seen = True
            except FileNotFoundError:
                pass  # A live rotation renamed this file. Read it on the next pass.

    def report(self, end):
        events = collections.Counter(self.events.values())
        return dict(start_monotonic_us=self.start, end_monotonic_us=end, elapsed_wall_s=(end-self.start)/1e6,
            journal_rows=self.journal_n, sessions=sorted(self.ids), metadata_sessions=sorted(self.meta_seen),
            journal_fault_lines={r:self.reasons[r] for r in REASONS},
            metadata_fault_events={r:events[r] for r in REASONS},
            read_gap_count=len(self.gaps), read_gap_wall_ms=distribution(self.gaps),
            gaps_dropping_late_frames=sum(x>0 for x in self.late), late_frames_dropped=sum(self.late),
            capture_stall_files_seen=self.stall_file_seen,
            slow_capture_pass_wall_ms=distribution([v for (_,_,k),v in self.stalls.items() if k=="work"]),
            slow_interpass_gap_wall_ms=distribution([v for (_,_,k),v in self.stalls.items() if k=="gap"]),
            capture_stage_cpu_pct=100*self.cpu_seconds/self.cpu_wall if self.cpu_wall else None,
            capture_stage_reported_seconds=self.cpu_wall, source_counter_reports=self.cost_reports,
            source_blocks=self.blocks, source_stamps=self.stamped,
            source_coverage_pct=100*self.stamped/self.blocks if self.blocks else None,
            query_cpu_ns_per_block=self.qcpu/self.blocks if self.blocks else None,
            read_cpu_ns_per_block=self.rcpu/self.blocks if self.blocks else None)

def abort(before, trial):
    for src in ("journal_fault_lines", "metadata_fault_events"):
        for r in ("PartialTimeout","XRun"):
            if trial[src][r] > before[src][r]:
                return f"{r}: {trial[src][r]} > baseline {before[src][r]} ({src})"
    if trial["elapsed_wall_s"] >= 600 and trial["source_stamps"] == 0:
        return "ten minutes elapsed with zero reported source stamps"
    return None

def main(mode, root, invocation, main_pid):
    args = ["journalctl","--quiet","--no-pager","-b","-u","lamp-voice.service","-o","json",
            "--output-fields=MESSAGE,_SYSTEMD_INVOCATION_ID"]
    if mode == "baseline":
        end = mono()
        health = Health(max(0,end-3600_000_000))
        health.ids.add(invocation)
        since = int(time.time() - (end-health.start)/1e6)-1
        with subprocess.Popen(args+[f"--since=@{since}"],stdout=subprocess.PIPE) as journal:
            for line in journal.stdout:
                health.journal(json.loads(line),end)
            if journal.wait():
                raise RuntimeError("baseline journal read failed")
        health.files(end)
        before = health.report(end)
        before["capture_worker_lifetime_at_sample"] = capture_process_cpu(main_pid)
        if not health.journal_n:
            raise RuntimeError("no baseline journal records")
        save(root/"before.json", before)
        return
    before = json.loads((root/"before.json").read_text())
    start = int((root/"trial-start-us").read_text())
    pid = main_pid
    if not pid.isdecimal():
        raise ValueError("invalid trial pid")
    health = Health(start)
    health.ids.add(invocation)
    scoped = args + [f"_SYSTEMD_INVOCATION_ID={invocation}"]
    # Drain existing entries before testing the ten-minute deadline, then follow
    # exactly after the last entry. Early stamps/faults must survive guard startup.
    cursor = None
    with subprocess.Popen(scoped,stdout=subprocess.PIPE) as history:
        for line in history.stdout:
            row = json.loads(line)
            if row.get("_SYSTEMD_INVOCATION_ID") == invocation:
                health.journal(row,mono()+1)
                cursor = row["__CURSOR"]
        if history.wait():
            raise RuntimeError("trial journal history unavailable")
    watch = scoped + ["--follow","--no-tail"]
    if cursor:
        watch.append("--after-cursor=" + cursor)
    with subprocess.Popen(watch,stdout=subprocess.PIPE,bufsize=0) as journal:
        try:
            buf = b""
            with selectors.DefaultSelector() as selector:
                selector.register(journal.stdout,selectors.EVENT_READ)
                next_sample = mono()
                cpu_sample, next_cpu = None, 0
                while True:
                    ready = selector.select(max(0,(next_sample-mono())/1e6))
                    if ready:
                        batch = os.read(journal.stdout.fileno(),65536)
                        if not batch:
                            raise RuntimeError("trial journal follower ended")
                        *lines, buf = (buf+batch).split(b"\n")
                        for line in lines:
                            row = json.loads(line)
                            if row.get("_SYSTEMD_INVOCATION_ID") == invocation:
                                health.journal(row, mono()+1)
                    end = mono()
                    if end < next_sample:
                        continue
                    next_sample = end + 1_000_000
                    stopping = root/"restore-start-us"
                    if stopping.exists():
                        end = min(end,int(stopping.read_text()))
                    # Ongoing writes can arrive between the clock read and the file read.
                    # Consume them on this pass before advancing the file position.
                    health.files(end if stopping.exists() else None)
                    report = health.report(end)
                    if end >= next_cpu or stopping.exists():
                        cpu_sample = capture_process_cpu(pid) or cpu_sample
                        next_cpu = end + 15_000_000
                    report["capture_worker_lifetime_at_sample"] = cpu_sample
                    reason = abort(before, report)
                    if end - start > 15_000_000 and not health.meta_seen:
                        reason = reason or "trial metadata unavailable for capture fault monitoring"
                    if reason:
                        report["abort_reason"] = reason
                    save(root/"trial.json",report)
                    if reason:
                        print(reason,flush=True)
                        sys.exit(1)
                    if stopping.exists():
                        return
                    if not (pathlib.Path("/proc")/pid).exists():
                        raise RuntimeError("trial voice exited")
        finally:
            journal.terminate()

if __name__ == "__main__":
    main(sys.argv[1],pathlib.Path(sys.argv[2]),sys.argv[3],sys.argv[4])
HEALTH_PY
}
mono_us() { python3 -c 'import time; print(time.monotonic_ns() // 1000)'; }
restore() {
    if [[ -s $work/trial-start-us && ! -e $work/restore-start-us ]]; then
        mono_us > "$work/restore.tmp"
        mv -- "$work/restore.tmp" "$work/restore-start-us"
    fi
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
        if [[ $status == *'"software_muted": true'* || ( $status == *'"software_muted": false'* && $status == *'"capture_devices": ["/dev/snd/'* ) ]]; then
            printf '%s\n' "$status"
            return 0
        fi
        sleep 1
    done
    printf '%s\n' "$status"
    echo "Stable voice is running. Live mute and mic2 health could not both be confirmed; inspect the observations above" >&2
}
install_candidate() {
    local binary=$1 end=$2 now invocation deadline path
    [[ $(hostname -s) == lamp-dbda ]] || die "This kit is for lamp-dbda"
    [[ ! -e $drop && ! -e $work/invocation ]] || die "A run already exists. Inspect $work"
    if systemctl is-active --quiet "$timer.timer"; then die "Rollback timer already active"; fi
    if systemctl is-active --quiet lamp-voice-9261-watch.service; then die "Capture guard already active"; fi
    rm -f -- "$work/restore-start-us"
    [[ ! -e /var/lib/lampos-update/journal.json ]] || die "An update is in progress"
    [[ $end =~ ^[0-9]{10}$ ]] || die "Supply the slot end as Unix seconds"
    now=$(date +%s)
    (( end > now && end - now <= 4500 )) || die "Start within 75 minutes of the restore deadline"
    [[ $(sha "$binary") == "$candidate" && $(sha "$current") == "$stable" ]] || die "Candidate or stable voice digest mismatch"
    python3 -c 'import json; assert json.load(open("/var/lib/lampos-update/state.json"))["installed"]["sequence"] == 17233, "dbda must have build 17233"'
    confirm_voice "$stable" || die "Stable voice must already be running"
    voice_status
    path=$(readlink -f "$current")
    [[ $path =~ ^/opt/lampOS/voice/[a-zA-Z0-9._/-]+/lamp-voice$ ]] || die "Unexpected stable target $path"
    capture_health baseline "$(prop InvocationID)" "$(prop MainPID)"
    printf '%s\n' "$path" > "$work/stable.path"
    printf '%s\n' "$stable" > "$work/stable.sha256"
    [[ ! -L $stage ]] || die "Stage directory is a symlink"
    install -d -m 0755 -o root -g root -- "$stage"
    local staged
    staged=$(mktemp "$stage/.voice.XXXXXX")
    install -m 0755 -o root -g root -- "$binary" "$staged"
    [[ $(sha "$staged") == "$candidate" ]] || die "Staged binary digest mismatch"
    mv -fT -- "$staged" "$stage/lamp-voice"
    staged=$(mktemp "$stage/.kit.XXXXXX")
    install -m 0700 -o root -g root -- "$0" "$staged"
    mv -fT -- "$staged" "$stage/kit.sh"
    # Exercise the actual systemd bind and ELF exec while stable voice is still serving.
    # turn-times on an empty directory reads no session data and opens no PCM.
    local empty
    empty=$(mktemp -d "$work/preflight.XXXXXX")
    systemd-run --quiet --wait --pipe --collect --property="BindReadOnlyPaths=$stage/lamp-voice:$path" \
        "$path" turn-times "$empty" | python3 -c 'import json,sys; r=json.load(sys.stdin); sys.exit(r.get("source_timed_turns") != 0)'
    printf '[Service]\nBindReadOnlyPaths=%s:%s\n' "$stage/lamp-voice" "$path" > "$work/override"
    deadline=$(date -u -d "@$end" '+%Y-%m-%d %H:%M:%S UTC')
    systemd-run --quiet --collect --unit="$timer" --on-calendar="$deadline" --timer-property=AccuracySec=1s /bin/bash "$stage/kit.sh" restore
    systemctl is-active --quiet "$timer.timer" || die "Rollback timer inactive"
    trap 'trap - ERR; restore' ERR
    mkdir -p -- "${drop%/*}"
    install -m 0644 -- "$work/override" "$drop"
    systemctl daemon-reload
    mono_us > "$work/trial-start-us"
    systemctl restart "$unit"
    confirm_voice "$candidate"
    invocation=$(prop InvocationID)
    [[ $invocation =~ ^[0-9a-f]{32}$ ]]
    printf '%s\n' "$invocation" > "$work/invocation"
    prop MainPID > "$work/trial-pid"
    systemd-run --quiet --collect --unit=lamp-voice-9261-watch --property=Type=exec \
        --property=OnFailure="$timer.service" /bin/bash "$stage/kit.sh" _watch
    sleep 3
    systemctl is-active --quiet lamp-voice-9261-watch.service
    confirm_voice "$candidate" && [[ $(prop InvocationID) == "$invocation" ]] || { restore; die "Voice restarted during startup"; }
    voice_status
    trap - ERR
    printf 'trial=%s baseline=%s rollback=%s\n' "$invocation" "$path" "$deadline"
}
collect() {
    local id sessions
    id=$(cat "$work/invocation")
    [[ $id =~ ^[0-9a-f]{32}$ ]] || die "Missing trial invocation"
    for arm in before trial; do
        if [[ -s $work/$arm.json ]]; then
            printf '%s capture health ' "$arm"
            cat "$work/$arm.json"
        else
            printf '%s capture health unavailable\n' "$arm"
        fi
    done
    if [[ -s $work/watch-error ]]; then cat "$work/watch-error"; fi
    sessions=/var/lib/lampOS/voice/sessions/$id
    [[ $(sha "$stage/lamp-voice") == "$candidate" ]] || die "Wrong turn-times executable"
    local evidence
    evidence=$(mktemp -d "$work/collect.XXXXXX")
    if [[ -d $sessions ]]; then
        "$stage/lamp-voice" turn-times "$sessions" > "$evidence/turns"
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
        bash "$stage/kit.sh" restore
        die "Trial voice changed invocation. Restored stable. Counts above cover only the recorded invocation"
    fi
}
[[ $(id -u) == 0 ]] || die "Run under the board operator's service-management privileges"
if [[ $# == 1 && $1 == status ]]; then
    voice_status
    exit
fi
install -d -m 0700 "$work"
if [[ ${1:-} == install || ${1:-} == restore ]]; then
    exec 9>"$work/operation.lock"
    flock -w 30 9 || die "Another kit operation is running"
fi
case "${1:-}" in
    install) [[ $# == 3 ]] || die "install CANDIDATE END_UNIX_SECONDS"; install_candidate "$2" "$3" ;;
    _watch)
        if ! capture_health watch "$(cat "$work/invocation")" "$(cat "$work/trial-pid")"; then
            echo 'The on-board capture guard requested stable restore. See trial.json and the guard journal.' > "$work/watch-error"
            exec /bin/bash "$stage/kit.sh" restore
        fi ;;
    collect) [[ $# == 1 ]] || die "collect takes no arguments"; collect ;;
    restore) [[ $# == 1 && -s $work/stable.path ]] || die "No saved trial"; restore ;;
    *) die "Use install, collect, restore or status" ;;
esac
