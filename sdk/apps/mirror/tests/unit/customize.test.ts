import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Group, Mesh, MeshPhysicalMaterial, MeshStandardMaterial } from 'three';
import { nameOf, preferences } from '../../src/customize/preferences.ts';
import { painter } from '../../src/customize/paint.ts';
import { colours, finishes, lighter } from '../../src/customize/finishes.ts';

test('bad settings and retired skins fall back independently', () => {
  const none = { ring: 'live', name: 'Lamp', skin: 'original', color: null, finish: null };
  for (const raw of [null, 'null', '{', '{"name":2,"skin":true,"color":3,"finish":"glitter"}'])
    assert.deepEqual(preferences(raw, ['chips'], 'Lamp', ['sage'], ['gloss']), none);
  assert.deepEqual(preferences('{"name":" 苗 ","skin":"retired"}', ['chips'], 'Lamp'), { ...none, name: '苗' });
  assert.equal(nameOf('a'.repeat(27) + '🎨', 'Lamp'), 'a'.repeat(27));
  assert.equal(nameOf(' \n\u202e', 'Lamp'), 'Lamp');
  // A colour and a pattern never both apply; the colour wins, as the panel only stores one.
  assert.deepEqual(preferences('{"skin":"chips","color":"sage","finish":"gloss"}', ['chips'], 'Lamp', ['sage'], ['gloss']),
    { ...none, color: 'sage', finish: 'gloss' });
});

test('a ring setting survives, and the old match box becomes the Match ring', () => {
  const ids = ['live', 'match', 'aurora'];
  assert.equal(preferences('{"ring":"aurora"}', [], 'Lamp', [], [], ids).ring, 'aurora');
  assert.equal(preferences('{"ring":"gone"}', [], 'Lamp', [], [], ids).ring, 'live');
  assert.equal(preferences('{"match":true}', [], 'Lamp', [], [], ids).ring, 'match');
});

test('ring colours go all the way around and close into a loop', async () => {
  const { around, rings } = await import('../../src/customize/rings.ts');
  const red = [1, 0, 0], blue = [0, 0, 1];
  assert.deepEqual(around([red], .7), red);
  assert.deepEqual(around([red, blue], 0), red);
  assert.deepEqual(around([red, blue], .25), [.5, 0, .5]);
  assert.deepEqual(around([red, blue], .75), [.5, 0, .5]);
  assert.deepEqual(around([red, blue], 1.5), blue);
  assert.equal(rings[0].id, 'live');
  for (const ring of rings) for (const stop of ring.stops ?? []) assert.match(stop, /^#[0-9a-f]{6}$/);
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

test('at low quality the shell drops its costly layers and gets them back after', () => {
  const model = new Group();
  const shell = new MeshStandardMaterial({ name: 'Robot enamel' });
  const part = new Mesh(undefined, shell);
  model.add(part);
  const paint = painter(model, ['Robot enamel']);
  const pearl = finishes.find(f => f.id === 'pearl')!;
  paint({ color: '#b9a6dc', finish: pearl });
  const twin = () => part.material as MeshPhysicalMaterial;
  assert.ok(twin().iridescence > 0 && twin().clearcoat > 0 && twin().sheen > 0);
  paint.lite(true);
  assert.deepEqual([twin().iridescence, twin().clearcoat, twin().sheen], [0, 0, 0]);
  assert.equal(twin().roughness, pearl.roughness);
  assert.equal(twin().color.getHexString(), lighter('#b9a6dc', pearl.lighten!).slice(1));
  paint.lite(false);
  assert.equal(twin().iridescence, pearl.iridescence);
  assert.equal(twin().clearcoat, pearl.clearcoat);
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

test('a skin goes into a link and comes back the same, checked like any contribution', async () => {
  const { linkPart, fromLink, adopt, idFor } = await import('../../src/customize/maker.ts');
  const skin = { id: 'tideline', name: 'Tidé line', pattern: 'stripes' as const, colors: ['#102b48', '#126078', '#20ada8'],
    roughness: .35, metalness: .08, seed: 42 };
  const part = linkPart(skin);
  assert.match(part, /^#skin=[A-Za-z0-9_-]+$/);
  assert.deepEqual(fromLink(part, []), skin);
  // A taken id gets a fresh one; nothing else changes.
  assert.deepEqual(fromLink(part, ['tideline']), { ...skin, id: 'tideline-2' });
  for (const bad of ['#skin=', '#skin=!!', '#skin=' + btoa('{"id":"x"}'), '#other=1', linkPart({ ...skin, metalness: 3 })])
    assert.equal(fromLink(bad, []), undefined, bad);
  // A link never carries a photo, and a file's photo must be a small JPEG.
  const pic = 'data:image/jpeg;base64,' + 'A'.repeat(100);
  assert.equal(adopt({ ...skin, pattern: 'photo', image: pic }, [], false), undefined);
  assert.equal(adopt({ ...skin, pattern: 'photo', image: pic }, [])?.image, pic);
  assert.equal(adopt({ ...skin, pattern: 'photo', image: 'data:image/svg+xml;base64,AAAA' }, []), undefined);
  assert.equal(adopt({ ...skin, image: pic }, []), undefined);
  assert.equal(adopt({ ...skin, extra: '<script>' }, [])!.hasOwnProperty('extra'), false);
  assert.equal(idFor('Café Noir!', ['cafe-noir']), 'cafe-noir-2');
  assert.equal(idFor('***', []), 'my-skin');
  assert.equal(idFor('Original', []), 'original-2');
});

test('a picture gives three to five colours, its average first', async () => {
  const { paletteOf } = await import('../../src/customize/maker.ts');
  const pixels = new Uint8ClampedArray([0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 255, 0, 0, 255, 255]);
  const palette = paletteOf(pixels);
  assert.equal(palette[0], '#804080');
  assert.ok(palette.length >= 3 && palette.length <= 5);
  for (const colour of palette) assert.match(colour, /^#[0-9a-f]{6}$/);
  assert.equal(paletteOf(new Uint8ClampedArray([9, 9, 9, 255])).length, 3);
  assert.equal(paletteOf(new Uint8ClampedArray(0)).length, 3);
});

test('a photo skin gets a readable name, or My photo for a camera\'s file name', async () => {
  const { photoName } = await import('../../src/customize/maker.ts');
  assert.equal(photoName('party.jpg'), 'Party');
  assert.equal(photoName('sunset_at-the.beach.jpg'), 'Sunset at the beach');
  for (const camera of ['IMG_2034.HEIC', 'DSC01234.JPG', 'PXL_20261217_101112.jpg', 'Screenshot 2026-12-17 at 10.11.12.png', '.jpg'])
    assert.equal(photoName(camera), 'My photo', camera);
  assert.equal(photoName('Grandma\'s garden in the spring of 1987.png').length <= 24, true);
});
