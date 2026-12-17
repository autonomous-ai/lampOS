// The simulator supplies the moment's data (sim/scene) and its live results (sim/stage).
// Everything a first-timer reads comes from that data, so any robot's rooms fill the same card.
export type Rule = {
  say: string; group?: string; hint?: string;
  from?: number; to?: number; at?: number; hold?: number;
  topic?: string | string[]; is?: Record<string, unknown>; never?: string[]; same?: string[];
  question?: boolean; count?: [number, number]; windows?: [number, number][]; minimum?: number;
  /** Rooms' word checks: say any of these, never say these, and only once this topic has been sent. */
  mentions?: string[]; words?: string[]; says?: string | string[]; not_says?: string | string[]; after?: string;
};
export type Status = 'pending' | 'met' | 'missed';
export type Item = { say: string; status: Status; hint: string };

const seconds = (s: number) => `${s} s`;

// A fallback hint when the scene gives none: name the topic and the window it is checked in.
export function describeGoal(rule: Rule, duration: number) {
  const when = `between ${seconds(rule.from ?? 0)} and ${seconds(rule.to ?? rule.at ?? duration)}`;
  if (rule.same) return `At the end, ${rule.same.join(' and ')} should match.`;
  if (rule.never) return `Nothing on ${rule.never.join(' or ')} ${when}.`;
  const topics = Array.isArray(rule.topic) ? rule.topic.join(' or ') : rule.topic;
  const fields = Object.entries(rule.is ?? {}).map(([key, value]) => `${key} ${value}`).join(', ');
  let text = `Expected ${topics}${fields ? ' with ' + fields : ''} ${when}`;
  const any = [rule.mentions, rule.words, rule.says].flat().filter((word): word is string => !!word);
  if (any.length) text += `, saying any of ${any.map(word => `“${word}”`).join(', ')}`;
  const none = [rule.not_says].flat().filter((word): word is string => !!word);
  if (none.length) text += `, never saying ${none.map(word => `“${word}”`).join(', ')}`;
  if (rule.after) text += `, after ${rule.after}`;
  if (rule.hold) text += `, held until ${seconds(rule.hold)}`;
  if (rule.question) text += ', ending with a question mark';
  if (rule.count) {
    const [min, max] = rule.count;
    text += min === max ? `, exactly ${min} time${min === 1 ? '' : 's'}` : `, ${min} to ${max} times`;
  }
  if (rule.windows) text += `, in at least ${rule.minimum ?? 1} of ${rule.windows.length} moments`;
  return text + '.';
}

// Goals sharing a group tick as one plain line. A line is met when all its goals are,
// missed as soon as one is, and its hint is the first missed goal's.
export function checklist(rules: Rule[], results: { say: string; status: Status }[], duration: number): Item[] {
  const items = new Map<string, Item>();
  rules.forEach((rule, index) => {
    const status = results[index]?.status ?? 'pending';
    const say = rule.group || rule.say;
    const item = items.get(say) ?? { say, status: 'met', hint: '' };
    if (status === 'missed' && item.status !== 'missed') {
      item.status = 'missed';
      item.hint = rule.hint || describeGoal(rule, duration);
    } else if (status === 'pending' && item.status === 'met') item.status = 'pending';
    items.set(say, item);
  });
  return [...items.values()];
}

// Simulators before #11335's caption fix conjugate the visitor "You" in the third person.
const verbs = new Set(['walks', 'sits', 'stands', 'looks', 'types', 'leans', 'leaves', 'waves', 'drinks',
  'nods', 'claps', 'knocks', 'laughs', 'yawns', 'pats']);
// Step lines that name a mechanism, not a story: these keep the previous caption.
const mechanical = /^(?:screen|sound|air|door|shot|if|event|Clock x1)$|^[\w-]+(?:\/[\w-]+)+(?: |$)/;

export function momentCaption(line: string) {
  // The room clock beside the timeline shows speed-ups and jumps, so the story stays up.
  if (mechanical.test(line) || line.startsWith('Clock x')) return '';
  return line.replace(/^You says?: /, 'You: ')
    // A walk to an internal spot ("dance-2", "aisle-right") reads as walking over.
    .replace(/^([A-Z][\w ]*? walks?) to [a-z0-9]+(?:[-_][a-z0-9]+)+$/, '$1 over')
    .replace(/^You (stretch|push)es\b/, 'You $1')
    .replace(/^You (\w+)\b/, (all, verb: string) => verbs.has(verb) ? 'You ' + verb.slice(0, -1) : all);
}

// The person's own words in a stage caption ("You says: …"). Mirror replay's clip captions use it.
export function spokenWords(line: string) {
  return line.match(/^.+? says?: (.+)$/)?.[1];
}

type Voice = { name: string; lang: string; localService: boolean; default?: boolean };
// macOS ships sound-effect and 1980s voices beside the natural ones. A person never gets those.
const novelty = /^(Albert|Bad News|Bahh|Bells|Boing|Bubbles|Cellos|Good News|Jester|Organ|Superstar|Trinoids|Whisper|Wobble|Zarvox|Fred|Junior|Kathy|Ralph)\b/;
const robotic = /^(Eddy|Flo|Grandma|Grandpa|Reed|Rocko|Sandy|Shelley)\b/;
const natural = /Premium|Enhanced|Neural|Natural|Online/i;

/** This computer's voices for a language, most natural first. The default voice is left for the robot. */
export function rankVoices<T extends Voice>(voices: T[], locale = 'en') {
  const lang = locale.split(/[-_]/)[0].toLowerCase();
  // Quality orders voices within a group; this computer's own voices always come before network ones,
  // which can fail on a venue's Wi-Fi and start later.
  const score = (voice: T) => (natural.test(voice.name) ? 4 : 0)
    + (/^(Google|Microsoft)\b/.test(voice.name) ? 1 : 0) - (robotic.test(voice.name) ? 3 : 0);
  const usable = voices.filter(voice => voice.lang.toLowerCase().startsWith(lang) && !novelty.test(voice.name));
  const others = usable.filter(voice => !voice.default);
  return (others.length ? others : usable)
    .map((voice, order) => ({ voice, order, rank: score(voice) }))
    .sort((a, b) => Number(b.voice.localService) - Number(a.voice.localService) || b.rank - a.rank || a.order - b.order)
    .map(item => item.voice);
}

/** The voice for the room's n-th person: each person in a room sounds different and keeps their voice. */
export function voiceFor<T extends Voice>(index: number, voices: T[], locale = 'en') {
  const pool = rankVoices(voices, locale);
  return pool.length ? pool[Math.max(0, index) % pool.length] : undefined;
}

// The simulator renders a person's line with this computer's own voice by name (say -v, espeak -v).
// Only plain local voice names reach it: the simulator checks each against its tool's own list.
const VOICE_NAME = /^[A-Za-z][A-Za-z0-9 ._-]{0,39}$/;
export function simVoiceName<T extends Voice>(index: number, voices: T[], locale = 'en') {
  const names = rankVoices(voices.filter(voice => voice.localService && VOICE_NAME.test(voice.name)), locale)
    .map(voice => voice.name);
  return names.length ? names[Math.max(0, index) % names.length] : undefined;
}

/** Base64 signed 16-bit little-endian mono samples, as numbers from -1 to 1. */
export function pcmSamples(base64: string) {
  const bytes = Uint8Array.from(atob(base64), char => char.charCodeAt(0));
  const view = new DataView(bytes.buffer);
  const samples = new Float32Array(bytes.length >> 1);
  for (let i = 0; i < samples.length; i++) samples[i] = view.getInt16(i * 2, true) / 32768;
  return samples;
}

export type Say = { at: number; who: string; text: string; takes?: number; locale?: string; caption?: string };
type Step = Partial<Say> & { do?: string; then?: Step[]; else?: Step[] };

/** The say step a person has just started, the latest one at or before this moment time. */
export function sayStep(steps: Step[], who: string, elapsed: number): Say | undefined {
  let found: Say | undefined;
  const visit = (list: Step[]) => {
    for (const step of list) {
      if (step.do === 'say' && step.who === who && typeof step.text === 'string' && (step.at ?? 0) <= elapsed + 0.05
        && (!found || (step.at ?? 0) >= found.at)) found = step as Say;
      visit(step.then ?? []);
      visit(step.else ?? []);
    }
  };
  visit(steps);
  return found;
}

// A hint names Python calls; for a learner writing JavaScript, the same calls in the JS kit's words.
// The JS kit has no gesture, say or sleep helpers: those go through the services and the room clock.
export function jsHint(hint: string) {
  return hint
    .replace(/pai\.gesture\(("[^"]*")\)/g, 'robot.call("body/mood", { gesture: $1 })')
    .replace(/pai\.gesture\b/g, 'robot.call("body/mood", …)')
    .replace(/pai\.say\(("[^"]*")\)/g, 'robot.call("voice/say", { text: $1 })')
    .replace(/pai\.say\b/g, 'robot.call("voice/say", …)')
    .replace(/pai\.sleep\(([^()]*(?:\([^()]*\))?[^()]*)\)/g, 'a wait of $1 room seconds on sim/clock')
    .replace(/pai\.sleep\b/g, 'a wait on sim/clock')
    .replace(/pai\.(light|latest|publish|listen|call)\b/g, 'robot.$1');
}

export function score(items: Item[]) {
  const met = items.filter(item => item.status === 'met').length;
  return { met, total: items.length, all: !!items.length && met === items.length };
}
