import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Group, Mesh, MeshPhysicalMaterial, MeshStandardMaterial } from 'three';
import { nameOf, preferences } from '../../src/customize/preferences.ts';
import { painter } from '../../src/customize/paint.ts';
import { colours, finishes, lighter } from '../../src/customize/finishes.ts';

test('bad settings and retired skins fall back independently', () => {
  const none = { match: false, name: 'Lamp', skin: 'original', color: null, finish: null };
  for (const raw of [null, 'null', '{', '{"name":2,"skin":true,"color":3,"finish":"glitter"}'])
    assert.deepEqual(preferences(raw, ['chips'], 'Lamp', ['sage'], ['gloss']), none);
  assert.deepEqual(preferences('{"name":" 苗 ","skin":"retired"}', ['chips'], 'Lamp'), { ...none, name: '苗' });
  assert.equal(nameOf('a'.repeat(27) + '🎨', 'Lamp'), 'a'.repeat(27));
  assert.equal(nameOf(' \n\u202e', 'Lamp'), 'Lamp');
  // A colour and a pattern never both apply; the colour wins, as the panel only stores one.
  assert.deepEqual(preferences('{"skin":"chips","color":"sage","finish":"gloss"}', ['chips'], 'Lamp', ['sage'], ['gloss']),
    { ...none, color: 'sage', finish: 'gloss' });
});

test('painting swaps only the shells for physical twins that share the live glow, and puts the originals back', () => {
  const model = new Group();
  const shell = new MeshStandardMaterial({ name: 'Robot enamel', color: '#dedede', roughness: .42 });
  const diffuser = new MeshStandardMaterial({ name: 'Level 6' });
  const a = new Mesh(undefined, shell), b = new Mesh(undefined, shell), lens = new Mesh(undefined, diffuser);
  const trim = new MeshStandardMaterial({ name: 'Trim' });
  const pair = new Mesh(undefined, [trim, diffuser]);
  model.add(a, b, lens, pair);
  const paint = painter(model, ['Robot enamel', 'Trim']);
  const frosted = finishes.find(f => f.id === 'frosted')!;
  let disposed = 0;
  for (let i = 0; i < 2; i++) {
    paint({ canvas: {} as HTMLCanvasElement, finish: { roughness: .15, metalness: .67 } });
    const twin = a.material as MeshPhysicalMaterial;
    assert.ok(twin.isMeshPhysicalMaterial);
    assert.equal(b.material, twin);
    assert.equal(twin.metalness, .67);
    assert.ok((pair.material as MeshPhysicalMaterial[])[0].isMeshPhysicalMaterial);
    assert.equal((pair.material as MeshStandardMaterial[])[1], diffuser);
    assert.equal(lens.material, diffuser);
    twin.map!.addEventListener('dispose', () => disposed++);
  }
  paint({ color: '#1d2b4f', finish: frosted });
  const twin = a.material as MeshPhysicalMaterial;
  assert.equal(twin.map, null);
  assert.equal(twin.color.getHexString(), lighter('#1d2b4f', frosted.lighten!).slice(1));
  assert.equal(twin.clearcoat, frosted.clearcoat);
  // The stage animates the original's glow; the twin follows it, brighter through a frosted shell.
  shell.emissive.set(0xff8000);
  shell.emissiveIntensity = .1;
  assert.equal(twin.emissive.getHex(), 0xff8000);
  assert.ok(Math.abs(twin.emissiveIntensity - .3) < 1e-9);
  paint();
  assert.equal(disposed, 2);
  assert.equal(a.material, shell);
  assert.equal((pair.material as MeshStandardMaterial[])[0], trim);
  assert.equal(shell.color.getHexString(), 'dedede');
  assert.equal(shell.roughness, .42);
  assert.equal(shell.map, null);
});

test('colours and finishes are plain and physical', () => {
  assert.ok(colours.length >= 7 && finishes.length >= 8);
  for (const list of [colours, finishes]) assert.equal(new Set(list.map(item => item.id)).size, list.length);
  for (const colour of colours) assert.match(colour.hex, /^#[0-9a-f]{6}$/);
  for (const f of finishes) for (const key of ['roughness', 'metalness', 'clearcoat', 'clearcoatRoughness', 'sheen', 'sheenRoughness', 'iridescence', 'lighten', 'flakes'] as const) {
    const value = f[key] ?? 0;
    assert.ok(value >= 0 && value <= 1, `${f.id} ${key}`);
  }
  assert.equal(lighter('#000000', .5), '#808080');
});

test('every shipped skin loads and malformed contributions do not displace it', async () => {
  const { readCatalog } = await import('../../src/customize/catalog.ts');
  const { readdirSync, readFileSync } = await import('node:fs');
  const folder = new URL('../../src/customize/skins/', import.meta.url);
  const files = readdirSync(folder).filter(file => file.endsWith('.json'))
    .map(file => JSON.parse(readFileSync(new URL(file, folder), 'utf8')));
  assert.ok(files.length >= 12);
  assert.deepEqual(readCatalog([null, ...files, files[0], { ...files[0], id: 'bad', colors: ['red'] },
    { ...files[0], id: 'original' }, { ...files[0], id: 'broken', metalness: 2 }]), files);
});
