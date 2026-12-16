"""Two bounded, read-only CPU probes bracketing a played phase; no import I/O."""
import math
import re
import subprocess
import time

# Read aggregate counters and topology together. Guest counters are already
# included in user/nice and must not be counted twice. No process/user data.
COMMAND = "LC_ALL=C; cat /proc/sys/kernel/random/boot_id; cat /proc/uptime; cat /proc/stat"


def parse(text):
    lines = text.splitlines()
    if len(lines) < 3 or not re.fullmatch(r'[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}', lines[0]):
        raise ValueError('cpu_invalid_boot')
    uptime = float(lines[1].split()[0])
    if not math.isfinite(uptime) or uptime < 0:
        raise ValueError('cpu_invalid_uptime')
    counters = [line.split() for line in lines[2:] if line.startswith('cpu ')]
    if len(counters) != 1 or len(counters[0]) < 9:
        raise ValueError('cpu_invalid_counters')
    values = [int(v) for v in counters[0][1:9]]
    if any(v < 0 for v in values):
        raise ValueError('cpu_invalid_counters')
    cores = sorted(line.split()[0] for line in lines[2:] if re.match(r'^cpu[0-9]+ ', line))
    if not cores or len(set(cores)) != len(cores):
        raise ValueError('cpu_invalid_topology')
    return {'boot': lines[0], 'uptime_s': uptime, 'ticks': values, 'cores': cores}


def capture(ssh):
    start = time.monotonic()
    try:
        run = subprocess.run([*ssh, COMMAND], capture_output=True, text=True,
                             timeout=8, check=True)
        result = parse(run.stdout)
        result.update(status='ok', probe_s=time.monotonic()-start)
        return result
    except (OSError, ValueError, IndexError, subprocess.SubprocessError):
        return {'status': 'unknown', 'reason': 'cpu_probe_failed'}


def interval(before, after, phase_seconds):
    result = {'version': 'lamp-cpu/1', 'status': 'unknown', 'mean_busy_pct': None,
              'scope': 'whole_lamp_all_cores_normalized', 'n_intervals': 0}
    if not before or not after or before.get('status') != 'ok' or after.get('status') != 'ok':
        return {**result, 'reason': 'cpu_probe_missing'}
    if before['boot'] != after['boot'] or before['cores'] != after['cores']:
        return {**result, 'reason': 'cpu_boot_or_topology_changed'}
    ticks = [b-a for a,b in zip(before['ticks'],after['ticks'])]
    seconds = after['uptime_s']-before['uptime_s']
    if len(ticks) != 8 or min(ticks) < 0 or sum(ticks) <= 0 or seconds <= 0:
        return {**result, 'reason': 'cpu_counters_invalid'}
    # The probes sit outside playback; disclose the bracket rather than claim
    # an exact phase-only measurement. Large mismatches invalidate coverage.
    excess = seconds-phase_seconds
    budget = before['probe_s']+after['probe_s']+.1
    if phase_seconds <= 0 or excess < -.1 or excess > budget:
        return {**result, 'reason': 'cpu_phase_bracket_invalid'}
    total = sum(ticks)
    idle = ticks[3]+ticks[4]  # idle and I/O wait are not executing CPU work.
    return {**result, 'status': 'measured', 'reason': None,
            'mean_busy_pct': 100*(total-idle)/total, 'n_intervals': 1,
            'duration_s': seconds, 'phase_duration_s': phase_seconds,
            'bracket_extra_s': excess, 'probe_bound_s': budget,
            'total_ticks': total, 'idle_iowait_ticks': idle, 'cores': len(before['cores']),
            'probes': {'before': before, 'after': after}}
