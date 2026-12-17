// The simulator supplies the moment's data (sim/scene) and its live results (sim/stage).
// Everything a first-timer reads comes from that data, so any robot's rooms fill the same card.
export type Rule = {
  say: string; group?: string; hint?: string;
  from?: number; to?: number; at?: number; hold?: number;
  topic?: string | string[]; is?: Record<string, unknown>; never?: string[]; same?: string[];
  question?: boolean; count?: [number, number]; windows?: [number, number][]; minimum?: number;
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
    .replace(/^You (stretch|push)es\b/, 'You $1')
    .replace(/^You (\w+)\b/, (all, verb: string) => verbs.has(verb) ? 'You ' + verb.slice(0, -1) : all);
}

// The person's own words in a say step, read aloud by the browser.
export function spokenWords(line: string) {
  return line.match(/^.+? says?: (.+)$/)?.[1];
}

// Each person keeps one of this computer's local voices, the same one every time.
export function voiceFor<T extends { lang: string; localService: boolean }>(who: string, voices: T[]) {
  const english = voices.filter(voice => voice.lang.startsWith('en'));
  const local = english.filter(voice => voice.localService);
  const pool = local.length ? local : english.length ? english : voices;
  let hash = 0;
  for (const char of who) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return pool.length ? pool[hash % pool.length] : undefined;
}

export function score(items: Item[]) {
  const met = items.filter(item => item.status === 'met').length;
  return { met, total: items.length, all: !!items.length && met === items.length };
}
