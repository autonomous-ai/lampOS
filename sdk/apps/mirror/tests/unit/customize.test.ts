import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Group, Mesh, MeshStandardMaterial } from 'three';
import { nameOf, preferences } from '../../src/customize/preferences.ts';
import { painter } from '../../src/customize/paint.ts';

test('bad settings and retired skins fall back independently', () => {
  for (const raw of [null, 'null', '{', '{"name":2,"skin":true}'])
    assert.deepEqual(preferences(raw, ['chips'], 'Lamp'), { match: false, name: 'Lamp', skin: 'original' });
  assert.deepEqual(preferences('{"name":" 苗 ","skin":"retired"}', ['chips'], 'Lamp'), { match: false, name: '苗', skin: 'original' });
  assert.equal(nameOf('a'.repeat(27) + '🎨', 'Lamp'), 'a'.repeat(27));
  assert.equal(nameOf(' \n\u202e', 'Lamp'), 'Lamp');
});

test('painting preserves live emissive values, only touches shells and releases each old texture', () => {
  const model = new Group();
  const shell = new MeshStandardMaterial({ name: 'Robot enamel', color: '#dedede', roughness: .42 });
  const diffuser = new MeshStandardMaterial({ name: 'Level 6' });
  const wire = new MeshStandardMaterial({ name: 'Level 35' });
  model.add(...[shell, shell, diffuser, wire].map(material => new Mesh(undefined, material)));
  const trim = new MeshStandardMaterial({ name: 'Trim' });
  model.add(new Mesh(undefined, [trim, diffuser]));
  const paint = painter(model, ['Robot enamel', 'Trim']);
  const tile = { canvas: {} as HTMLCanvasElement, metalness: .67, roughness: .15 };
  const original = shell.onBeforeCompile;
  let disposed = 0;
  for (let i = 0; i < 2; i++) {
    paint(tile);
    assert.equal(trim.map, shell.map);
    assert.equal(shell.metalness, .67);
    assert.equal(diffuser.map, null);
    assert.equal(wire.map, null);
    shell.map!.addEventListener('dispose', () => disposed++);
  }
  shell.emissive.set(0xff8000);
  paint();
  assert.equal(disposed, 2);
  assert.equal(shell.color.getHex(), 0xdedede);
  assert.equal(shell.emissive.getHex(), 0xff8000);
  assert.equal(shell.map, null);
  assert.equal(shell.roughness, .42);
  assert.equal(shell.onBeforeCompile, original);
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
