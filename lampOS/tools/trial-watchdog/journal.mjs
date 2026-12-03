import { WatchdogError } from './watchdog.mjs';

export const MAX_LINE_BYTES = 65_536;

export function timestamp(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{1,6})?(?:Z|[+-]\d\d:?\d\d)$/.test(value))
    throw new WatchdogError('INVALID_TIME');
  const at = Date.parse(value);
  if (Number(value.slice(11, 13)) > 23 || Number(value.slice(14, 16)) > 59 || Number(value.slice(17, 19)) > 59)
    throw new WatchdogError('INVALID_TIME');
  const [year, month, day] = value.slice(0, 10).split('-').map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  if (!Number.isSafeInteger(at) || at < 0 || date.getUTCFullYear() !== year
    || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day)
    throw new WatchdogError('INVALID_TIME');
  return at;
}

function number(value) {
  const parsed = Number(value);
  if (!/^\d{1,16}$/.test(value) || !Number.isSafeInteger(parsed))
    throw new WatchdogError('INVALID_NUMBER');
  return parsed;
}

export function diagnostic(actor, message) {
  let match;
  // Optional operator evidence, only after witnessing the person's ask.
  // This observer contract is not claimed to exist in the runtime.
  if (actor === 'lamp-trial-ask') {
    match = /^setup_requested voice_pid=(\d{1,10}) kind=(?:setup|redo)$/.exec(message);
    return match ? { kind: 'setup', targetPid: match[1] } : null;
  }
  if (actor === 'lamp-name') {
    // Only the emitted detector event. Status counts and rejected hearings do not count.
    if (/^lamp-name: heard its name: score=\d+\.\d{3} began_ms_ago=\d+(?: rescued=(?:yes|no))?(?: after_speech_ms=\d+)?$/.test(message))
      return { kind: 'call' };
    return null;
  }
  if (actor !== 'lamp-voice') return null;
  if ((match = /^lamp-voice second: request (\d+) first answer audio \d+ ms after the words were heard(?:: its fixed line, .*)?$/.exec(message)))
    return { kind: 'audio', request: number(match[1]) };
  if ((match = /^lamp-voice second: request (\d+) is the onboarding walk's own line; its words are said, no chat asked$/.exec(message)))
    return { kind: 'own', request: number(match[1]) };
  if ((match = /^lamp-voice second: request (\d+) (?:OpenAI|ElevenLabs): (\d+) of (\d+) pieces began, \d+ on a reused connection, (\d+) chars; the first piece's first audio byte (?:\d+ ms|never came) after it went, the slowest \d+ ms$/.exec(message))) {
    const [request, begun, asked, chars] = match.slice(1).map(number);
    return { kind: 'length', request, chars: begun > 0 && begun === asked && chars > 0 ? chars : null };
  }
  if (/^lamp-voice second: request \d+: only the lamp's name, while how_you_sound waits for a call: left to the step, not answered$/.test(message))
    return { kind: 'call' };
  // Tool calls and resume alone do not prove a person asked for setup.
  if (message === 'lamp-voice: onboarding: paused by voice: nothing asked until they carry on')
    return { kind: 'pause' };
  return null;
}

export function parseLine(line) {
  if (!line.trim()) return null;
  let at, host, boot = '', epoch = '', actor, pid, message;
  if (line.startsWith('{')) {
    let value;
    try { value = JSON.parse(line); } catch { throw new WatchdogError('INPUT_FORMAT'); }
    if (!value || typeof value !== 'object' || Array.isArray(value)
      || typeof value.__REALTIME_TIMESTAMP !== 'string'
      || !/^\d{1,19}$/.test(value.__REALTIME_TIMESTAMP)
      || typeof value.MESSAGE !== 'string') throw new WatchdogError('INPUT_FORMAT');
    at = Number(BigInt(value.__REALTIME_TIMESTAMP) / 1000n);
    if (!Number.isSafeInteger(at) || at < 0 || at > 8_640_000_000_000_000)
      throw new WatchdogError('INVALID_TIME');
    host = value._HOSTNAME;
    boot = value._BOOT_ID;
    epoch = value._SYSTEMD_INVOCATION_ID ?? '';
    if (typeof epoch !== 'string' || (epoch && !/^[0-9a-f]{32}$/.test(epoch)))
      throw new WatchdogError('INPUT_SCOPE');
    actor = value.SYSLOG_IDENTIFIER ?? value._COMM;
    pid = value._PID ?? value.SYSLOG_PID;
    message = value.MESSAGE;
    if (typeof boot !== 'string' || !/^[0-9a-f]{32}$/.test(boot))
      throw new WatchdogError('INPUT_SCOPE');
  } else {
    const match = /^(\S+) (\S+) ([^\s:[\]]+)(?:\[(\d+)\])?: (.*)$/.exec(line);
    if (!match) throw new WatchdogError('INPUT_FORMAT');
    at = timestamp(match[1]);
    [, , host, actor, pid, message] = match;
  }
  if (typeof host !== 'string' || !/^[a-zA-Z0-9._-]{1,253}$/.test(host)
    || typeof actor !== 'string' || actor.length > 128)
    throw new WatchdogError('INPUT_SCOPE');
  if (['lamp-voice', 'lamp-name'].includes(actor) && (typeof pid !== 'string' || !/^\d{1,10}$/.test(pid)))
    throw new WatchdogError('INPUT_SCOPE');
  return { at, source: `${host}/${boot}`, actor, pid, epoch, event: diagnostic(actor, message) };
}

// Unlike readline, an unterminated attacker-sized line cannot grow the buffer.
export async function* boundedLines(input) {
  let pending = Buffer.alloc(0);
  const decoder = new TextDecoder('utf-8', { fatal: true });
  for await (const chunk of input) {
    const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    let offset = 0;
    while (offset < buffer.length) {
      const end = buffer.indexOf(10, offset);
      const part = buffer.subarray(offset, end < 0 ? buffer.length : end);
      if (pending.length + part.length > MAX_LINE_BYTES) throw new WatchdogError('LINE_LIMIT');
      pending = Buffer.concat([pending, part]);
      if (end < 0) break;
      let line;
      try { line = decoder.decode(pending); } catch { throw new WatchdogError('INVALID_UTF8'); }
      yield line.endsWith('\r') ? line.slice(0, -1) : line;
      pending = Buffer.alloc(0);
      offset = end + 1;
    }
  }
  // A torn final line must never certify a partial diagnostic as an event.
  if (pending.length) throw new WatchdogError('TRUNCATED_INPUT');
}
