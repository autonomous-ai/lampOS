"""Strict, counts-only readers for observed lamp-bus record and journal formats."""
import base64
import json
import math
import re
from dataclasses import dataclass


class Stop(ValueError):
    pass


def require(ok, reason):
    if not ok:
        raise Stop(reason)


def strict(raw):
    def pairs(items):
        result = dict(items)
        require(len(result) == len(items), 'duplicate JSON key')
        return result
    def bad(_):
        raise Stop('nonfinite JSON')
    return json.loads(raw, object_pairs_hook=pairs, parse_constant=bad)


def uint(value):
    return type(value) is int and 0 <= value < 2**64


def ident(value):
    return isinstance(value, str) and re.fullmatch(r'[A-Za-z0-9_.:-]{1,128}', value)


TOPICS = {
    'voice/timing': ('lamp_msgs/VoiceTiming', 'latest'),
    'voice/playout': ('lamp_msgs/VoicePlayout', 'event'),
    'voice/turn': ('lamp_msgs/VoiceTurn', 'event'),
}


@dataclass(frozen=True)
class Event:
    topic: str
    publisher: str
    at_us: int
    wall_ms: int
    payload: dict

    @property
    def key(self):
        p = self.payload
        return p['stamp']['clock_id'], p['session_id'], p['request']


class Decoder:
    """One per recorded topic; publisher boot is NOT machine boot or service ID."""
    def __init__(self, topic):
        require(topic in TOPICS, 'unsupported topic')
        self.topic = topic
        self.declaration = None
        self.last = {}
        self.payload_last = {}

    def feed(self, raw):
        m = strict(raw)
        typ, kind = TOPICS[self.topic]
        if 'declaration' in m:
            d = m['declaration']
            require(set(m) == {'topic', 'declaration'} and m['topic'] == self.topic
                    and d.get('type') == typ and d.get('kind') == kind and d.get('version') == 1,
                    'declaration mismatch')
            require(self.declaration is None or self.declaration == m, 'changed declaration')
            self.declaration = m
            return None
        require(self.declaration is not None, 'missing declaration')
        require(set(m) == {'header', 'payload_b64'}, 'record envelope mismatch')
        h = m['header']
        require(set(h) <= {'topic', 'kind', 'enc', 'type', 'source', 'boot', 'seq', 'at_us',
                           'at_unix_ms', 'expires_ms', 'clock'}, 'unknown header field')
        require(h.get('topic') == self.topic and h.get('kind') == kind and h.get('enc') == 'json'
                and h.get('type', typ) == typ and h.get('source') == 'voice', 'record header mismatch')
        require(isinstance(h.get('boot'), str) and re.fullmatch('[0-9a-f]{16}', h['boot']), 'publisher boot missing')
        require(all(uint(h.get(k)) for k in ('seq', 'at_us', 'at_unix_ms')), 'invalid record clock/sequence')
        prev = self.last.get(h['boot'])
        if prev:
            require(h['seq'] == prev['seq'] + 1 and h['at_us'] >= prev['at_us']
                    and h['at_unix_ms'] >= prev['at_unix_ms'], 'missing event or clock regression')
        try:
            p = strict(base64.b64decode(m['payload_b64'], validate=True))
        except (ValueError, TypeError) as exc:
            raise Stop('invalid payload encoding') from exc
        if self.topic == 'voice/turn':
            require(set(p) == {'request', 'verdict'} and uint(p['request'])
                    and p['verdict'] in ('answered', 'held_back'), 'turn schema mismatch')
        else:
            extra = {'state', 'accepting_input', 'event', 'first_audio_us'} if self.topic == 'voice/timing' else {'start_us', 'end_us', 'level'}
            required = {'stamp', 'session_id', 'turn', 'request'} | (extra - {'first_audio_us'})
            require(required <= set(p) <= required | extra, 'timing/playout schema mismatch')
            s = p['stamp']
            require(set(s) == {'clock_id', 'at_us', 'sequence'} and ident(s['clock_id'])
                    and uint(s['at_us']) and uint(s['sequence']) and ident(p['session_id'])
                    and uint(p['request']) and uint(p['turn']), 'identity missing')
            old = self.payload_last.get((s['clock_id'], p['session_id']))
            if old:
                require(s['sequence'] == old['sequence'] + 1 and s['at_us'] >= old['at_us'],
                        'payload sequence gap/regression')
            if self.topic == 'voice/timing':
                require(p['state'] in ('resting', 'listening', 'thinking', 'speaking')
                        and type(p['accepting_input']) is bool
                        and p['event'] in ('state', 'scheduled', 'finished', 'cancelled', 'interrupted'),
                        'invalid timing state')
                if p['event'] == 'scheduled':
                    require(p['state'] == 'thinking' and uint(p.get('first_audio_us'))
                            and s['at_us'] <= p['first_audio_us'] <= s['at_us'] + 2_000_000, 'invalid schedule')
                else:
                    require('first_audio_us' not in p, 'unexpected first audio')
                if p['event'] in ('finished', 'cancelled', 'interrupted'):
                    require(p['state'] in ('resting', 'listening'), 'nonterminal terminal event')
            else:
                require(uint(p['start_us']) and uint(p['end_us'])
                        and 0 < p['end_us'] - p['start_us'] <= 200_000
                        and p['start_us'] <= s['at_us'] + 2_000_000
                        and type(p['level']) in (int, float) and math.isfinite(p['level'])
                        and 0 <= p['level'] <= 1, 'invalid playout interval')
            self.payload_last[(s['clock_id'], p['session_id'])] = s
        self.last[h['boot']] = h
        return Event(self.topic, h['boot'], h['at_us'], h['at_unix_ms'], p)


def follower_status(raw, now_ns):
    """The existing live_follow.py twelve-word STATUS_FILE contract; never a gap clock."""
    w = raw.split()
    require(len(w) == 12, 'follower status width')
    require(w[11] == 'ok' and 0 <= now_ns - int(w[0]) <= 1_000_000_000,
            'missing/stale follower')
    require(w[2] in ('resting', 'listening', 'thinking', 'speaking') and w[5] == 'permitted',
            'unknown state or privacy not permitted')
    return dict(state=w[2], offset_ns=int(w[1]), presence=w[4])


LINE = re.compile(r"lamp-voice: request ([0-9]+): its line's speech at the confirming moment: spans_ms_before=([0-9,-]+) speech_ms=([0-9]+) dropped=([0-9]+) end_sent_early=(true|false) at_us=([0-9]+) \(shadow, #9697\)")
NUMBER = r"[0-9]+(?:\.[0-9]+)?"
SPEECH = rf"(?:voiced unknown|voiced [0-9]+ ms of [0-9]+ ms \({NUMBER}\), levels [0-9]+/[0-9]+)"
CONFIDENCE = rf"(?:confidence unknown|confidence {NUMBER} mean, {NUMBER} least, of [0-9]+ finals)"
WORDS = r"(?:the lamp's words: none|the lamp's words ended [0-9]+ ms before it)"
ACTS = r"(?:its own motion and sound: not read|moving [0-9]+ ms of the 15 s before it \(last (?:none|[0-9]+ ms before)\), sounding [0-9]+ ms \(last (?:none|[0-9]+ ms before)\))"
GATE = re.compile(r"lamp-voice second: request ([0-9]+): the same caller: path (begun within 20 s of the end of the lamp's last words \(LAMP_SIMPLE_CALL\)|begun within 20 s of the lamp's words); (caller[^;]+); (face turned|face not turned|face unknown); line ([0-9]+) ms, (?:under|over) the [0-9]+ ms length bar \(shown only\); " + SPEECH + '; ' + CONFIDENCE + '; ' + WORDS + '; ' + ACTS + r"; (let out|held: another voice than the caller's)")


def line_metadata(message):
    """Full-match allowlist; caller supplies service identity from an external receipt."""
    m = LINE.fullmatch(message)
    require(m is not None, 'not a counts-only line confirmation')
    req, spans, speech, dropped, early, at = m.groups()
    require(int(dropped) == 0, 'line speech spans dropped')
    spans = [tuple(map(int, x.split('-'))) for x in spans.split(',')]
    require(all(a >= b >= 0 for a, b in spans) and all(spans[i][1] >= spans[i+1][0]
                for i in range(len(spans)-1)), 'invalid speech spans')
    start = int(at) - spans[0][0] * 1000
    require(start >= 0, 'line starts before clock')
    return dict(request=int(req), start_us=start, confirmed_us=int(at), speech_ms=int(speech))


def gate_metadata(message):
    m = GATE.fullmatch(message)
    require(m is not None and not any(c in message for c in ('"', '\n', '\r')), 'not a gate counts line')
    req, path, caller, face, length, verdict = m.groups()
    codes = {'caller: its print had not come': ('n', 'caller_not_come'),
             'caller: no print of its own': ('n', 'no_own_print'),
             "caller: no caller's print": ('y', 'no_caller_print'),
             'caller: no prints on this lamp': ('n', 'no_prints')}
    cosine = '-'
    if caller in codes:
        printed, reason = codes[caller]
    else:
        c = re.fullmatch(r'caller cosine (-?[0-9]+\.[0-9]+) against the bar ([0-9]+\.[0-9]+)', caller)
        require(c is not None and -1 <= float(c[1]) <= 1, 'unknown caller diagnostic')
        printed, reason, cosine = 'y', ('held' if verdict.startswith('held') else 'let_out'), c[1]
    return dict(request=int(req), printed=printed, cosine=cosine, gate_reason=reason,
                gate_verdict='held' if verdict.startswith('held') else 'let_out', len_ms=int(length))


def print_metadata(message):
    """Observed same_voice.rs success/busy diagnostics; unknown failures refuse."""
    arrived = re.fullmatch(r"lamp-voice provider: request ([0-9]+): its voice print came ([0-9]+) ms after it was asked \(([0-9]+\.[0-9]+) s of sound\)", message)
    if arrived:
        return dict(request=int(arrived[1]), printed='y', cosine='-', gate_reason='print_arrived',
                    gate_verdict='not_observed', len_ms=None)
    busy = re.fullmatch(r"lamp-voice provider: request ([0-9]+): no voice print: the same-voice child was busy \(loading its model or printing another line\)", message)
    if busy:
        return dict(request=int(busy[1]), printed='n', cosine='-', gate_reason='printer_busy',
                    gate_verdict='not_observed', len_ms=None)
    return gate_metadata(message)
