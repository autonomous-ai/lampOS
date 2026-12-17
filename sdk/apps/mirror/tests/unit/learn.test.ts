import assert from 'node:assert/strict';
import { test } from 'node:test';
import { actions, catalog, connections, demo, descriptions, reading, simulations, snippets } from '../../src/learn/catalog.ts';

test('the profile supplies examples only for advertised ports', () => {
  const profile = descriptions('lamp');
  const ports = { topics: ['light/state'], services: ['actions/call'], actions: [] as string[] };
  const graph = catalog(ports, profile);
  assert.deepEqual(graph.parts.map(part => part.title), ['Light ring']);
  const ring = graph.parts[0];
  assert.equal(demo(ring, ports, ports.services, profile)?.name, 'light/state');
  ports.actions = actions({ tools: [null, {}, { name: 'light_colour' }] });
  const connected = connections(catalog(ports, profile).programs, ring.programs);
  const example = demo(ring, connected, ports.services, profile)!;
  assert.equal(example.name, 'actions/call');
  for (const code of Object.values(snippets(example))) assert.match(code, /light_colour.*blue/);
  assert.equal(catalog(ports, descriptions('other')).parts.length, 0);
  assert.equal(demo(ring, connected, [], profile)?.name, 'light/state');
});

test('room controls require both the simulator identity and its service', () => {
  const { parts } = descriptions('lamp');
  const tries = (name: string, services: string[]) => parts.flatMap(part => simulations(part, name, services));
  assert.deepEqual(tries('robot', ['sim/sense']), []);
  assert.deepEqual(tries('simulated lamp-bridge', []), []);
  assert.deepEqual(tries('simulated lamp-bridge', ['sim/sense']).map(item => item.request), [
    { sense: 'people', value: '1' }, { sense: 'people', value: '0' },
    { sense: 'hear', value: 'clap' }, { sense: 'air', value: 'stuffy' }, { sense: 'air', value: 'fresh' },
  ]);
  const mic = parts.find(part => part.title === 'Microphones')!;
  assert.deepEqual(simulations(mic, 'simulated lamp-bridge', ['sim/sense'], 'mic').map(item => [item.label, item.off]),
    [['Clap', 'mic']]);
});

test('readings distinguish false, zero, absent and malformed measurements', () => {
  const { fields } = descriptions('lamp');
  assert.equal(reading(fields['room/presence'], { someone: false }), 'Nobody here');
  assert.equal(reading(fields['air/state'], { temperature_c: 0, humidity_pct: 22 }), '0 °C · 22% RH');
  assert.equal(reading(fields['air/state'], { co2_ppm: null, feel: {} }), '');
  assert.equal(reading(fields['ears/level'], undefined), '');
});
