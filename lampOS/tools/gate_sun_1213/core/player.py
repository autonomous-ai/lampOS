"""Local paired scheduler. No audio, device transport, process launcher or arm switch.

The same Controller is exercised by authored recorder-stream fixtures. Future live
integration must supply measured clip edges and reviewed lifecycle adapters; CLI
live always refuses. Deadlines and all device events use ONE mapped clock in us.
"""
import csv
import hashlib
import json
from pathlib import Path

from contracts import Stop, require, follower_status, print_metadata

HERE = Path(__file__).resolve().parent
SEALED = HERE.parent / 'inputs'
BLOCK_PIN = 'ca3890dd6a914050734f2793c2360a01e51eff40f47a1a9521664a5e6a1fe5bd'
ORDER = ('P1', 'G1', 'G2', 'P2')


def plan(path=SEALED / 'BLOCKS.tsv'):
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == BLOCK_PIN, 'sealed block plan changed')
    rows = list(csv.DictReader(raw.decode().splitlines(), delimiter='\t'))
    require(len(rows) == 168, 'plan incomplete')
    for block in ORDER:
        block_rows = [r for r in rows if r['block'] == block]
        require(len(block_rows) == 42 and [r['kind'] for r in block_rows].count('F') == 24,
                'invalid block size')
    for half in (1, 2):
        p = [{k: v for k, v in r.items() if k not in ('block', 'build')} for r in rows if r['block'] == f'P{half}']
        g = [{k: v for k, v in r.items() if k not in ('block', 'build')} for r in rows if r['block'] == f'G{half}']
        require(p == g, 'arm halves differ')
    return rows


class OwnedChildren:
    """Only Popen handles registered by their creator; never PID lookup/pkill/groups."""
    def __init__(self):
        self.children = []

    def add(self, child):
        self.children.append(child)
        return child

    def cancel(self):
        for child in self.children:
            if child.poll() is None:
                child.terminate()
        for child in self.children:
            try:
                child.wait(timeout=0.25)
            except TimeoutError:
                child.kill()
                child.wait(timeout=0.25)
            except __import__('subprocess').TimeoutExpired:
                child.kill()
                child.wait(timeout=0.25)
        self.children.clear()


class Track:
    def __init__(self):
        self.identity = None
        self.latest = None
        self.events = []
        self.parts = {}
        self.terminal = {}
        self.began = {}
        self.listening = {}
        self.speaking = set()

    def accept(self, event):
        self.events.append(event)
        require(len(self.events) <= 500_000, 'event budget exceeded')
        if event.topic == 'voice/turn':
            return
        p = event.payload
        identity = event.key[:2]
        if self.identity is None:
            self.identity = identity
        require(identity == self.identity, 'service/machine restarted inside block')
        key = event.key
        at = p['stamp']['at_us']
        if event.topic == 'voice/playout':
            require(key not in self.terminal or at <= self.terminal[key], 'playout after terminal event')
            parts = self.parts.setdefault(key, [])
            require(not parts or p['start_us'] >= parts[-1][1], 'overlapping playout')
            parts.append((p['start_us'], p['end_us'], p['level']))
        else:
            self.latest = event
            if p['request']:
                self.began.setdefault(key, at)
                if p['state'] == 'listening':
                    self.listening.setdefault(key, at)
                if p['state'] == 'speaking':
                    self.speaking.add(key)
                if p['event'] in ('interrupted', 'cancelled'):
                    raise Stop('response interrupted/cancelled')
                if p['event'] == 'finished':
                    self.terminal.setdefault(key, at)

    def ready(self, now):
        if self.latest is None:
            return False
        p = self.latest.payload
        require(0 <= now - p['stamp']['at_us'] <= 500_000, 'timing heartbeat stale/missing')
        return p['accepting_input'] and p['state'] in ('resting', 'listening')

    def response(self, start, call_end, answer_begin_us):
        # A verdict/text/scheduled chunk alone is never speech. Reject ambiguity.
        keys = [k for k, t in self.listening.items() if start <= t <= call_end + answer_begin_us]
        spoken = [k for k in keys if k in self.speaking and any(v[2] > 0 for v in self.parts.get(k, []))]
        require(len(spoken) <= 1, 'ambiguous call response')
        if not spoken:
            return None
        key = spoken[0]
        require(self.parts[key][0][0] <= call_end + answer_begin_us, 'call answered after begin deadline')
        if key not in self.terminal:
            return key, None
        end = self.parts[key][-1][1]
        require(self.terminal[key] >= end, 'finished before committed playout end')
        return key, end


class Controller:
    """source.poll(us) returns decoded Events; sink begins/polls only owned clips.

    These are LOCAL Python interfaces, not claimed lamp APIs. The default clock
    is injected; no backend capable of producing audio is delivered here.
    """
    TICK = 10_000
    ANSWER_BEGIN = 20_000_000
    ANSWER_END = 90_000_000
    CHAIN_LIMIT = 90_000_000
    # Registered W20 quiet: c7640709843. Keep collecting through late chains.
    QUIET = 25_000_000
    GAP_TOLERANCE = 100_000

    def __init__(self, clock, source, sink, durations, deadline_us, cancelled=lambda: False):
        self.clock, self.source, self.sink = clock, source, sink
        self.durations, self.deadline = durations, deadline_us
        self.cancelled = cancelled
        self.track = Track()
        self.ledger = []
        self.active = None
        self.build = None

    def tick(self):
        now = self.clock.now()
        require(not self.cancelled(), 'cancelled')
        require(now < self.deadline, 'deadline')
        follower_status(self.source.status(now), now * 1000)
        for event in self.source.poll(now):
            self.track.accept(event)
        for diagnostic in self.source.poll_diagnostics(now):
            parsed = print_metadata(diagnostic['message'])
            require((diagnostic['clock_id'], diagnostic['session_id']) == self.track.identity,
                    'diagnostic service identity mismatch')
            require(not (self.build == 'G' and parsed['gate_reason'] == 'no_prints'),
                    'fatal G no_prints diagnostic')
        if self.track.latest:
            self.track.ready(now)
        return now

    def until(self, predicate, limit, reason):
        while True:
            now = self.tick()
            require(now <= limit, reason)
            value = predicate(now)
            if value:
                return value
            self.clock.wait_until(min(now + self.TICK, limit + 1, self.deadline))

    def clip(self, name, target=None):
        self.tick()
        if target is not None:
            require(self.clock.now() - target <= self.GAP_TOLERANCE, 'gap dispatch late')
        self.active = self.sink.begin(name, self.clock.now())
        # begin must be nonblocking; any actual startup latency is in its receipt.
        receipt = self.until(lambda now: self.sink.poll(self.active, now),
                             self.clock.now() + self.durations[name] + 2_000_000, 'clip receipt missing')
        require(set(receipt) == {'start_us', 'end_us', 'whole'}, 'clip receipt schema')
        require(receipt['whole'] is True and receipt['end_us'] > receipt['start_us'], 'clip incomplete')
        require(receipt['end_us'] <= self.clock.now() < self.deadline, 'clip ended after deadline')
        if target is not None:
            require(0 <= receipt['start_us'] - target <= self.GAP_TOLERANCE, 'observed gap outside target')
        self.active = None
        return receipt

    def recording_fence(self):
        """Keep collecting through a heartbeat at/after the logical end."""
        cutoff = self.clock.now()
        self.until(lambda now: self.track.latest and self.track.latest.payload['stamp']['at_us'] >= cutoff,
                   cutoff + 500_000, 'closing heartbeat missing')
        require(self.track.ready(self.clock.now()), 'response restarted at recorder fence')
        return self.track.latest.payload['stamp']['at_us']

    def trial(self, row, attempt):
        call_s = self.durations[row['call_clip']]
        room_s = self.durations[row['room_clip']]
        gap = int(row['gap']) * 1_000_000
        require(gap in (2_000_000, 6_000_000, 12_000_000, 18_000_000), 'unsupported gap')
        need = call_s + self.ANSWER_END + gap + room_s + self.CHAIN_LIMIT + 4_000_000
        require(self.clock.now() + need < self.deadline, 'insufficient complete trial budget')
        self.until(lambda now: self.track.ready(now), min(self.clock.now() + 30_000_000, self.deadline), 'readiness timeout')
        require(self.clock.now() + need < self.deadline, 'readiness consumed trial budget')
        entry = dict(block=row['block'], build=row['build'], trial=row['trial_key'], kind=row['kind'],
                     attempt=attempt, status='interrupted', clock_id=self.track.identity[0],
                     session_id=self.track.identity[1], planned_gap_us=gap)
        self.ledger.append(entry)
        call = self.clip(row['call_clip'])
        entry.update(call_start_us=call['start_us'], call_end_us=call['end_us'])
        begin_deadline = call['end_us'] + self.ANSWER_BEGIN
        end_deadline = call['end_us'] + self.ANSWER_END
        def answer(now):
            response = self.track.response(call['start_us'], call['end_us'], self.ANSWER_BEGIN)
            if response and response[1] is not None:
                return response
            if now >= begin_deadline and response is None:
                # If any response activity/committed output exists, missing matching
                # evidence is not an unanswered call eligible for retry.
                relevant = [k for k, t in self.track.began.items() if t >= call['start_us']]
                require(not any(k in self.track.speaking or k in self.track.parts for k in relevant),
                        'speech evidence incomplete')
                require(self.track.ready(now), 'unanswered call still busy')
                return 'unanswered'
            return None
        response = self.until(answer, end_deadline, 'response end missing')
        if response == 'unanswered':
            entry.update(status='unanswered', said_end_us=None, end_us=self.recording_fence())
            return False
        key, said_end = response
        entry.update(request=key[2], said_end_us=said_end)
        target = said_end + gap
        self.until(lambda now: now >= target and self.track.ready(now), target + self.GAP_TOLERANCE, 'gap readiness late')
        room = self.clip(row['room_clip'], target)
        entry.update(room_start_us=room['start_us'], room_end_us=room['end_us'],
                     gap_error_us=room['start_us'] - target)
        # Drain each chain before the next call, bounded even if it never settles.
        def settled(now):
            last = max([room['end_us']] + [v[-1][1] for v in self.track.parts.values() if v])
            active = [k for k, t in self.track.began.items() if t >= room['start_us'] and k not in self.track.terminal]
            return now >= last + self.QUIET and not active and self.track.ready(now)
        self.until(settled, room['end_us'] + self.CHAIN_LIMIT, 'chain did not drain')
        entry.update(status='complete', end_us=self.recording_fence())
        return True

    def block(self, rows):
        require(rows and len({r['block'] for r in rows}) == 1, 'mixed/empty block')
        self.build = rows[0]['build']
        retries = []
        failure = None
        try:
            for row in rows:
                if not self.trial(row, 1):
                    retries.append(row)
            for row in retries:
                self.trial(row, 2)  # one retry, at this half's tail, never requeued
            return self.ledger
        except BaseException as error:
            failure = error
            raise
        finally:
            # Attempt both owned cleanups, retaining the original trial failure.
            cleanup_error = None
            for cleanup in (self.sink.cancel_owned, self.source.close_owned):
                try:
                    cleanup()
                except BaseException as error:
                    if cleanup_error is None:
                        cleanup_error = error
            if failure is None and cleanup_error is not None:
                raise cleanup_error


def run_card(factory):
    """Exact sealed block order. Factory supplies a fresh, scoped local controller.

    No built-in arm transition exists: this is a reusable orchestrator, never a
    device launch. A live factory would need separate lifecycle review.
    """
    rows = plan()
    results = []
    for block in ORDER:
        mine = [r for r in rows if r['block'] == block]
        control = factory(block, mine)
        results.append((block, control.block(mine)))
    return results


def live():
    raise Stop('LIVE DISABLED: unresolved asset/common-base pins, full sealed manifest, review, '
               'real card drill, route/restore adapters and exact physical end/clip edges required')


if __name__ == '__main__':
    import sys
    try:
        if sys.argv[1:] == ['plan']:
            print(json.dumps({'blocks': list(ORDER), 'rows': len(plan()), 'live': False}))
        else:
            live()
    except Stop as exc:
        print(str(exc), file=sys.stderr)
        sys.exit(3)
