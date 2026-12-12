"""Inert local stand-ins, explicitly synthetic. No audio or network capability.

Events pass through the same strict decoder as lamp-bus recordings. The stream
uses the observed payload schemas; scenario knobs are test-only, not device APIs.
"""
import base64
import heapq
import json
import time
from collections import defaultdict

from contracts import Decoder, TOPICS


class VirtualClock:
    def __init__(self):
        self.us = 1_000_000
    def now(self):
        return self.us
    def wait_until(self, target):
        self.us = max(self.us, target)


class RealClock:
    def __init__(self):
        self.start = time.monotonic_ns()
    def now(self):
        return 1_000_000 + (time.monotonic_ns()-self.start)//1000
    def wait_until(self, target):
        remaining = target-self.now()
        if remaining > 0:
            time.sleep(remaining/1e6)


class RecorderStandin:
    def __init__(self, clock, session='service-1', boot='machine-1', options=None):
        self.clock, self.session, self.boot = clock, session, boot
        self.options = options or {}
        self.queue, self.counter = [], 0
        self.seq, self.pseq = defaultdict(int), defaultdict(int)
        self.decoders = {t: Decoder(t) for t in TOPICS}
        self.raw = {t: [] for t in TOPICS}
        for topic, (typ, kind) in TOPICS.items():
            raw = json.dumps({'topic':topic, 'declaration':{'type':typ,'kind':kind,'version':1}})
            self.raw[topic].append(raw)
            self.decoders[topic].feed(raw)
        self.publisher = {t: f'{i+1:016x}' for i,t in enumerate(TOPICS)}
        self.state = dict(request=0, turn=0, state='resting', event='state', accepting_input=True)
        self.next_beat = clock.now()
        self.ready_at = clock.now()+self.options.get('cold_us',0)
        self.request = 0
        self.confirmations, self.gates, self.inventory, self.events = [], [], [], []
        self.closed = False
        self.pending_diagnostics = []

    def status(self, now):
        if self.options.get('missing_follower'):
            return ''
        return f'{now*1000} 0 {self.state["state"]} 1500 nobody permitted 10 0 22000 22000 0 ok'

    def enqueue(self, at, topic, payload):
        self.counter += 1
        heapq.heappush(self.queue, (at, self.counter, topic, payload))

    def timing(self, at, req, state, event='state'):
        self.enqueue(at, 'voice/timing', dict(turn=req, request=req, state=state, event=event,
                                            accepting_input=state in ('resting','listening')))

    def emit(self, at, topic, payload):
        self.seq[topic] += 1
        p = dict(payload)
        if topic != 'voice/turn':
            self.pseq[topic] += 1
            p.update(stamp=dict(clock_id=self.boot, at_us=at, sequence=self.pseq[topic]), session_id=self.session)
        typ, kind = TOPICS[topic]
        h = dict(topic=topic,kind=kind,enc='json',type=typ,source='voice',boot=self.publisher[topic],
                 seq=self.seq[topic],at_us=at,at_unix_ms=1_800_000_000_000+at//1000)
        raw = json.dumps(dict(header=h,payload_b64=base64.b64encode(json.dumps(p).encode()).decode()))
        self.raw[topic].append(raw)
        event = self.decoders[topic].feed(raw)
        self.events.append(event)
        return event

    def poll(self, now):
        out = []
        while min(self.next_beat, self.queue[0][0] if self.queue else float('inf')) <= now:
            if self.queue and self.queue[0][0] <= self.next_beat:
                at, _, topic, payload = heapq.heappop(self.queue)
                if topic == 'voice/timing':
                    self.state = payload
                if not (topic == 'voice/playout' and self.options.get('missing_playout')):
                    out.append(self.emit(at, topic, payload))
            else:
                at = self.next_beat
                self.next_beat += 100_000
                if self.options.get('missing_heartbeat_after', float('inf')) <= at:
                    continue
                state = dict(self.state)
                if at < self.ready_at:
                    state['accepting_input'] = False
                out.append(self.emit(at, 'voice/timing', state))
        return out

    def observed_clip(self, name, start, end, occurrence):
        is_call = name.startswith('call_')
        if not is_call and self.options.get('no_cut'):
            return
        self.request += 1
        r = self.request
        self.timing(start, r, 'listening')
        scope = dict(clock_id=self.boot, session_id=self.session)
        self.inventory.append([self.boot,self.session,r])
        length_ms = (end-start)//1000
        self.confirmations.append(dict(scope, message=f"lamp-voice: request {r}: its line's speech at the confirming moment: spans_ms_before={length_ms}-0 speech_ms={length_ms} dropped=0 end_sent_early=false at_us={end} (shadow, #9697)"))
        diagnostic = self.options.get('gate', 'caller cosine 0.95 against the bar 0.30')
        if is_call:
            self.gates.append(dict(scope, message=f"lamp-voice provider: request {r}: its voice print came 30 ms after it was asked (3.00 s of sound)"))
        else:
            self.gates.append(dict(scope, message=f"lamp-voice second: request {r}: the same caller: path begun within 20 s of the end of the lamp's last words (LAMP_SIMPLE_CALL); {diagnostic}; face unknown; line {length_ms} ms, over the 600 ms length bar (shown only); voiced unknown; confidence unknown; the lamp's words: none; its own motion and sound: not read; let out"))
        self.pending_diagnostics.append((end+20_000,self.gates[-1]))
        unanswered = is_call and occurrence <= self.options.get('unanswered_attempts',0)
        held = not is_call and not name.startswith('F_')
        speech = not unanswered and not held
        if not (not is_call and self.options.get('orphan')):
            self.enqueue(end+10_000, 'voice/turn', dict(request=r, verdict='answered' if speech else 'held_back'))
        if not speech:
            self.timing(end+20_000, r, 'resting', 'finished')
            return
        self.timing(end, r, 'thinking')
        delay = self.options.get('answer_delay_us',200_000)
        begin, finish = end+delay, end+delay+400_000
        self.timing(begin, r, 'speaking')
        for t in range(begin, finish, 200_000):
            self.enqueue(t-50_000,'voice/playout',dict(request=r,turn=r,start_us=t,end_us=t+200_000,level=0.5))
        if not self.options.get('missing_finish'):
            self.timing(finish, r, 'resting', 'finished')

    def poll_diagnostics(self, now):
        ready=[d for at,d in self.pending_diagnostics if at <= now]
        self.pending_diagnostics=[(at,d) for at,d in self.pending_diagnostics if at > now]
        return ready

    def close_owned(self):
        self.closed = True


class ClipStandin:
    def __init__(self, source, durations, startup_us=0):
        self.source, self.durations, self.startup = source, durations, startup_us
        self.counts = defaultdict(int)
        self.plays = []
        self.cancelled = False
    def begin(self, name, now):
        self.counts[name] += 1
        start = now+self.startup
        end = start+self.durations[name]
        receipt = dict(start_us=start,end_us=end,whole=True)
        self.plays.append(dict(name=name, dispatch_us=now, **receipt))
        self.source.observed_clip(name,start,end,self.counts[name])
        return receipt
    def poll(self, handle, now):
        return handle if now >= handle['end_us'] else None
    def cancel_owned(self):
        self.cancelled = True
