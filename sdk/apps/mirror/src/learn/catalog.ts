import { descriptions, profiles, programs, type Part } from './descriptions.ts';

export type Entry = { name: string; kind: 'topic' | 'service' | 'action'; description: string };
export type Card = { title: string; description: string; entries: Entry[]; part?: Part };
export type Example = { label: string; name: string; request?: Record<string, unknown> };
export type Action = { name: string; description?: string };

export function actionsFrom(reply: unknown): Action[] {
  const tools = (reply as { tools?: unknown } | null)?.tools;
  if (!Array.isArray(tools)) return [];
  return tools.filter(tool => typeof tool?.name === 'string' && tool.name.length)
    .map(tool => ({name: tool.name, description: typeof tool.description === 'string' ? tool.description : ''}));
}

const human = (s: string) => s.replaceAll(/[_/-]+/g, ' ');
export const program = (name: string) => name.split('/')[0];
export function describe(name: string, type = '') {
  return descriptions.get(name) ?? (type && type !== 'json'
    ? human(type.split('/').pop()!).replace(/([a-z])([A-Z])/g, '$1 $2') + ' updates.'
    : 'Updates for ' + human(name) + '.');
}

export function catalog(id: string, topics: Map<string, string>, services: Set<string>, actions: Action[]) {
  const groups = new Map<string, Card>();
  const all: Entry[] = [];
  function add(entry: Entry) {
    const key = entry.kind === 'action' ? 'actions' : program(entry.name);
    if (!groups.has(key)) groups.set(key, {
      title: human(key), description: Object.hasOwn(programs, key) ? programs[key] : 'Available on this robot.', entries: [],
    });
    groups.get(key)!.entries.push(entry);
    all.push(entry);
  }
  for (const [name, type] of topics) add({kind: 'topic', name, description: describe(name, type)});
  for (const name of services) add({kind: 'service', name, description: descriptions.get(name) ?? 'Call ' + human(name) + '.'});
  if (services.has('actions/call')) for (const {name, description} of actions) {
    add({kind: 'action', name, description: descriptions.get(name) ?? (description || human(name))});
  }
  const parts: Card[] = [];
  for (const part of profiles.get(id) ?? []) {
    const entries = all.filter(e => e.kind === 'topic' ? part.topics.includes(e.name)
      : e.kind === 'service' ? part.services?.includes(e.name) && e.name !== 'actions/call'
      : part.actions?.some(prefix => e.name.startsWith(prefix)));
    if (!entries.length) continue;
    if (entries.some(e => e.kind === 'action')) entries.push(all.find(e => e.name === 'actions/call' && e.kind === 'service')!);
    parts.push({title: part.label, description: part.description, part, entries});
  }
  return {groups, parts};
}

// Only examples we know how to execute. Never execute a tool's own prose or sample input.
export function example(card: Card): Example | undefined {
  const has = (kind: Entry['kind'], name: string) => card.entries.some(e => e.kind === kind && e.name === name);
  if (has('service', 'voice/say')) return {label: 'Say hi', name: 'voice/say', request: {text: 'Hi!'}};
  if (has('service', 'body/mood')) return {label: 'Nod', name: 'body/mood', request: {gesture: 'nod'}};
  if (has('action', 'light_colour')) return {label: 'Light blue', name: 'actions/call', request: {op: 'call', name: 'light_colour', args: {colour: 'blue'}}};
  const first = card.part?.topics.find(name => has('topic', name)) ?? card.entries.find(e => e.kind === 'topic')?.name;
  if (first) return {label: 'Read once', name: first};
}

export function snippets({name, request}: Example) {
  const quoted = JSON.stringify(name);
  const data = JSON.stringify(request);
  const shell = (s: string) => "'" + s.replaceAll("'", "'\\''") + "'";
  const target = /^[a-zA-Z0-9][\w./-]*$/.test(name) ? name : shell(name);
  const py = request ? 'print(pai.call(' + quoted + ', ' + data + '))'
    : 'for value in pai.listen(' + quoted + ', seconds=5):\n        print(value)\n        break';
  const js = request ? 'console.log(await robot.call(' + quoted + ', ' + data + '));'
    : 'for await (const value of robot.listen(' + quoted + ', {seconds: 5})) {\n    console.log(value);\n    break;\n  }';
  return {
    CLI: request ? 'pai call ' + target + ' ' + shell(data) : 'pai echo ' + target + ' --once --timeout 5 --json',
    Python: 'import pai\n\nwith pai.connect():\n    ' + py,
    JavaScript: 'import * as pai from "@autonomous-ai/physical-ai";\n\nconst robot = await pai.connect();\ntry {\n  ' + js + '\n} finally {\n  robot.close();\n}',
  };
}
