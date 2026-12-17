import { test } from 'node:test';
import assert from 'node:assert/strict';
import { actionsFrom, catalog, example, snippets } from '../../src/learn/catalog.ts';

test('profile slots are intersected with the connected bridge, including dynamically declared actions', () => {
  const topics = new Map([['air/state', 'Air'], ['light/drawn', 'Light']]);
  const tools = actionsFrom({tools: [null, {name: 'light_colour'}, {name: 'new_action', description: 'A new action.'}]});
  const services = new Set(['actions/call']);
  const {parts, groups} = catalog('lamp', topics, services, tools);
  assert.deepEqual(parts.map(p => p.title), ['Light ring', 'Air sensors']);
  assert.equal(groups.get('actions')?.entries.at(-1)?.description, 'A new action.');
  assert.equal(example(parts[0])?.request?.name, 'light_colour');
  assert.equal(example(parts[1])?.name, 'air/state');
  assert.equal(catalog('lamp', topics, new Set(), tools).groups.has('actions'), false);
  assert.equal(catalog('lamp', new Map(), new Set(), []).parts.length, 0);
  const other = catalog('wheels', new Map([['drive/speed','Speed']]), new Set(['drive/stop']), []);
  assert.equal(other.parts.length, 0);
  assert.equal(other.groups.get('drive')?.entries.length, 2);
  assert.equal(example(other.groups.get('drive')!)?.name, 'drive/speed');
});

test('five separate joints share declared operations and Try matches the three snippets', () => {
  const {parts} = catalog('lamp', new Map([['body/joint_states','JointState']]), new Set(['body/mood']), []);
  assert.equal(new Set(parts.map(p => p.part!.joint)).size, 5);
  const nod = example(parts[0])!;
  assert.deepEqual(nod.request, {gesture: 'nod'});
  for (const code of Object.values(snippets(nod))) {
    assert.ok(code.includes('body/mood'));
    assert.ok(code.includes(JSON.stringify(nod.request)));
  }
});

test('a topic name is data even in copied source', () => {
  const name = 'custom/a "quote" and a $var';
  const code = snippets({name, label:'Read'});
  assert.ok(code.CLI.includes("'" + name + "'"));
  assert.ok(code.JavaScript.includes(JSON.stringify(name)));
  assert.ok(code.Python.includes(JSON.stringify(name)));
});
