// Offline journal observer. It never controls the lamp or retains speech.
export const DEFAULTS = Object.freeze({ maxLines: 3, windowMs: 300_000, repeat: 3,
  setupMs: 300_000, lengthWaitMs: 30_000 });

export function isoTime(at) {
  return Number.isSafeInteger(at) && at >= 0 && at <= 8_640_000_000_000_000
    ? new Date(at).toISOString() : null;
}

export class WatchdogError extends Error {
  constructor(code) { super(code); this.code = code; }
}

export class Watchdog {
  constructor(options = {}, emit = () => {}) {
    this.options = { ...DEFAULTS, ...options };
    for (const [key, low, high] of [['maxLines', 1, 1000], ['windowMs', 1000, 3_600_000],
      ['repeat', 3, 100], ['setupMs', 1000, 3_600_000], ['lengthWaitMs', 1, 30_000]]) {
      if (!Number.isSafeInteger(this.options[key]) || this.options[key] < low || this.options[key] > high)
        throw new WatchdogError('INVALID_OPTIONS');
    }
    this.emit = emit;
    this.at = null;
    this.inputAt = null;
    this.source = null;
    this.pid = null;
    this.voiceKey = null;
    this.callAt = null;
    this.setupAt = null;
    this.operatorAsk = null;
    this.requests = new Map();
    this.pending = [];
    this.audio = [];
    this.burst = false;
    this.orphan = false;
    this.streak = 0;
    this.lastLength = null;
    this.stats = { records: 0, spoken_lines: 0, calls: 0, setup_markers: 0,
      own_lines_without_setup: 0, lengths: 0, unknown_lengths: 0, alerts: 0,
      voice_processes: 0, call_source_records: 0 };
  }

  alert(code, at = this.at, numbers = {}) {
    this.emit({ schema: 'lamp-trial-watchdog/1', code, at: isoTime(at), ...numbers });
    this.stats.alerts++;
  }

  rateAt(at) {
    const cutoff = at - this.options.windowMs;
    const audio = this.audio.filter(time => time > cutoff);
    const active = audio.length > this.options.maxLines
      && (this.callAt === null || this.callAt <= cutoff);
    if (active && !this.burst) this.alert('SPEECH_WITHOUT_CALL', at,
      { lines_at_least: audio.length, window_ms: this.options.windowMs });
    this.burst = active;
    return audio;
  }

  expiredCallBefore(at) {
    const expiry = this.callAt === null ? null : this.callAt + this.options.windowMs;
    // A short violating interval can begin and end between timer ticks.
    // Evaluate its exact opening before sampling the later projected time.
    if (expiry !== null && this.at !== null && expiry > this.at && expiry < at)
      this.rateAt(expiry);
  }

  advance(at, projected = false) {
    this.expiredCallBefore(at);
    this.at = at;
    const audio = this.rateAt(at);
    // Only an ordered journal record may prune bounded event-time history.
    if (!projected) this.audio = audio;
    this.flushLengths(false);
  }

  entry(request) {
    let value = this.requests.get(request);
    if (!value) {
      // Completed identities are retained for deduplication, with a fixed cap.
      if (this.requests.size >= 4096) {
        const oldest = this.requests.keys().next().value;
        if (!this.requests.get(oldest).finished) throw new WatchdogError('REQUEST_LIMIT');
        this.requests.delete(oldest);
      }
      value = { request, audioAt: null, length: undefined, own: false, finished: false };
      this.requests.set(request, value);
    }
    return value;
  }

  accept(record) {
    const { at, source, actor, pid, event, epoch = '' } = record;
    if (!Number.isSafeInteger(at) || at < 0) throw new WatchdogError('INVALID_TIME');
    if (this.inputAt !== null && at < this.inputAt) throw new WatchdogError('OUT_OF_ORDER');
    this.inputAt = at;
    if (this.source !== null && source !== this.source) throw new WatchdogError('SOURCE_CHANGED');
    this.source = source;
    this.stats.records++;
    if (actor === 'lamp-name') this.stats.call_source_records++;
    // A call on the exact timestamp must be observed before evaluating that time.
    if (event?.kind === 'call') {
      this.expiredCallBefore(at);
      this.callAt = at;
      this.stats.calls++;
    }
    const voiceKey = pid + '/' + epoch;
    if (actor === 'lamp-voice' && this.voiceKey !== voiceKey) {
      // An already bound ask never survives an intervening voice epoch.
      // A fresh marker for the next PID may bind to its first observed record.
      if (this.operatorAsk && (this.operatorAsk.key !== null || this.operatorAsk.pid !== pid))
        this.operatorAsk = null;
      if (this.operatorAsk) this.operatorAsk.key = voiceKey;
      this.voiceKey = voiceKey;
      this.flushLengths(true);
      this.requests.clear();
      this.pid = pid;
      this.setupAt = null;
      this.orphan = false;
      this.lastLength = null;
      this.streak = 0;
      this.stats.voice_processes++;
    }
    this.advance(at);
    if (!event || event.kind === 'call') return;
    if (event.kind === 'setup') {
      if (event.targetPid) {
        this.operatorAsk = { at, pid: event.targetPid,
          key: this.pid === event.targetPid ? this.voiceKey : null };
        this.stats.setup_markers++;
        return;
      }
      this.setupAt = at;
      this.orphan = false;
      this.stats.setup_markers++;
      return;
    }
    if (event.kind === 'pause') { this.setupAt = null; this.operatorAsk = null; return; }
    const entry = this.entry(event.request);
    if (event.kind === 'own' && !entry.own) {
      entry.own = true;
      const askAt = this.operatorAsk?.key === this.voiceKey ? Math.max(this.setupAt ?? -Infinity, this.operatorAsk.at) : this.setupAt;
      const asked = askAt !== null && askAt <= at && at - askAt < this.options.setupMs;
      if (!asked) {
        this.stats.own_lines_without_setup++;
        if (!this.orphan) this.alert('OWN_LINE_WITHOUT_SETUP', at);
        this.orphan = true;
      } else this.orphan = false;
    } else if (event.kind === 'audio' && entry.audioAt === null) {
      entry.audioAt = at;
      this.stats.spoken_lines++;
      this.audio.push(at);
      // The newest N+1 timestamps suffice to decide the threshold exactly.
      if (this.audio.length > this.options.maxLines + 1) this.audio.shift();
      if (this.pending.length >= 256) throw new WatchdogError('PENDING_LIMIT');
      this.pending.push(entry);
      this.advance(at);
    } else if (event.kind === 'length') {
      if (entry.length !== undefined && entry.length !== event.chars)
        throw new WatchdogError('LENGTH_CONFLICT');
      entry.length = event.chars;
      this.flushLengths(false);
    }
  }

  flushLengths(all) {
    while (this.pending.length) {
      const entry = this.pending[0];
      if (!all && entry.length === undefined && this.at - entry.audioAt < this.options.lengthWaitMs) break;
      this.pending.shift();
      entry.finished = true;
      if (entry.length === undefined || entry.length === null) {
        this.stats.unknown_lengths++;
        if (this.stats.unknown_lengths === 1) this.alert('LENGTH_UNAVAILABLE');
        this.lastLength = null;
        this.streak = 0;
        continue;
      }
      this.stats.lengths++;
      this.streak = entry.length === this.lastLength ? Math.min(this.streak + 1, this.options.repeat + 1) : 1;
      this.lastLength = entry.length;
      if (this.streak === this.options.repeat) this.alert('REPEATED_LENGTH', this.at,
        { characters: entry.length, consecutive_lines: this.streak });
    }
  }

  finish() { this.flushLengths(true); return { ...this.stats }; }
}
