import type { Device } from '../devices.ts';
import profiles from './descriptions.json' with { type: 'json' };
import type { Lesson } from './lessons.ts';

export type Part = {
  title: string; about: string; programs: string[]; node: string;
  readings?: string[];
  simulation?: Record<string, { sense: string; value: string }>;
  device?: Device; materials?: string[]; offset?: number[]; try: string;
};
type Example = { label: string; request: Record<string, string> };
type Fields = Record<string, string | Record<string, string>>;
export type Profile = {
  fields: Record<string, Fields>;
  parts: Part[]; calls: Record<string, Example>; readers: Record<string, string>;
  topics: Record<string, string>; watch: Record<string, string>;
  /** What each service does, in plain words. */
  services?: Record<string, string>;
  lessons?: Lesson[];
  map?: { senses: Record<string, string>; thinks: Record<string, string>; does: Record<string, string> };
};
export function descriptions(id: string): Profile {
  return Object.hasOwn(profiles, id) ? (profiles as unknown as Record<string, Profile>)[id]
    : { fields: {}, parts: [], calls: {}, readers: {}, topics: {}, watch: {} };
}

export const program = (topic: string) => topic.split('/')[0] || 'Other';
export type Ports = { topics: string[]; services: string[]; actions: string[] };
export function actions(reply: unknown): string[] {
  if (!reply || typeof reply !== 'object' || !('tools' in reply) || !Array.isArray(reply.tools)) return [];
  return reply.tools.flatMap(tool => typeof tool?.name === 'string' ? [tool.name] : []);
}

export function catalog(ports: Ports, profile: Profile) {
  const programs = new Map<string, Ports>();
  function add(group: string, kind: keyof Ports, name: string) {
    if (!programs.has(group)) programs.set(group, { topics: [], services: [], actions: [] });
    programs.get(group)![kind].push(name);
  }
  for (const topic of new Set(ports.topics)) add(program(topic), 'topics', topic);
  for (const service of ports.services) add(program(service), 'services', service);
  for (const action of ports.actions) add(action.split(/[_/]/)[0], 'actions', action);
  const parts = profile.parts.filter(part => part.programs.some(name => programs.has(name)));
  return { programs, parts };
}

export function connections(groups: Map<string, Ports>, names: string[]): Ports {
  const all = (kind: keyof Ports) => names.flatMap(name => groups.get(name)?.[kind] ?? []);
  return { topics: all('topics'), services: all('services'), actions: all('actions') };
}

// off names a device the person turned off; its Try waits until it is back on.
export type Demo = { label: string; name: string; request?: object; off?: string; part?: string };
export function demo(part: Part, ports: Ports, services: string[], profile: Profile): Demo | undefined {
  const name = part.try;
  const example = profile.calls[name];
  if (example && ports.services.includes(name)) return { ...example, name };
  if (example && ports.actions.includes(name) && services.includes('actions/call')) {
    return { name: 'actions/call', label: example.label, request: { name, args: example.request } };
  }
  const topic = ports.topics.includes(name) ? name : ports.topics[0];
  return topic ? { name: topic, label: 'Read ' + topic } : undefined;
}

export function simulations(part: Part, server: string | undefined, services: string[], off?: string): Demo[] {
  if (server !== 'simulated lamp-bridge' || !services.includes('sim/sense')) return [];
  return Object.entries(part.simulation ?? {}).map(([label, request]) => ({ label, name: 'sim/sense', request, off, part: part.title }));
}

export function snippets({ name, request }: Demo) {
  const arg = JSON.stringify(name);
  const body = JSON.stringify(request);
  const quote = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
  const py = request ? `print(pai.call(${arg}, ${body}))`
    : `with pai.listen(${arg}, seconds=10) as stream:\n        for message in stream:\n            print(message)\n            break`;
  const js = request ? `console.log(await robot.call(${arg}, ${body}));`
    : `for await (const message of robot.listen(${arg}, { seconds: 10 })) {\n    console.log(message);\n    break;\n  }`;
  return {
    CLI: request ? `pai call ${quote(name)} ${quote(body)}` : `pai echo --once --timeout 10 -- ${quote(name)}`,
    Python: `import pai\n\nwith pai.connect():\n    ${py}`,
    JavaScript: `import * as pai from "@autonomous-ai/physical-ai";\n\nconst robot = await pai.connect();\ntry {\n  ${js}\n} finally {\n  robot.close();\n}`,
  };
}

// Format only declared scalar fields. Omit missing measurements and keep zero and false.
export function reading(fields: Fields, value: unknown) {
  if (!value || typeof value !== 'object') return '';
  const message = value as Record<string, unknown>;
  return Object.entries(fields).flatMap(([key, format]) => {
    const field = message[key];
    if (typeof field !== 'string' && typeof field !== 'number' && typeof field !== 'boolean') return [];
    const text = String(field);
    if (typeof format === 'string') return format.replace('{value}', () => text);
    return Object.hasOwn(format, text) ? format[text] : [];
  }).join(' · ');
}
