import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as T from 'three';
import { glass, merge } from '../../src/rooms/kit.ts';

test('joined meshes keep their place in the room, even from packed (quantized) positions', () => {
  // A pack's prop: positions as 16-bit numbers scaled into ±1, the prop's size in its node's scale.
  const geometry = new T.BufferGeometry();
  geometry.setAttribute('position', new T.BufferAttribute(new Int16Array([0, 0, 0, 32767, 0, 0, 0, 32767, 0]), 3, true));
  const material = new T.MeshStandardMaterial();
  const root = new T.Group();
  for (const x of [-2, 2]) {
    const prop = new T.Mesh(geometry, material);
    prop.position.set(x, 0, -1.5);
    prop.scale.setScalar(0.3);
    root.add(prop);
  }
  merge(root);
  assert.equal(root.children.length, 1);
  const joined = (root.children[0] as T.Mesh).geometry;
  joined.computeBoundingBox();
  const box = joined.boundingBox!;
  assert.deepEqual([box.min.x, box.max.x, box.min.z].map(v => +v.toFixed(3)), [-2, 2.3, -1.5]);
});

test('meshes whose attributes differ in type are joined apart, never into one broken mesh', () => {
  const material = new T.MeshStandardMaterial();
  const root = new T.Group();
  const float = new T.BufferGeometry().setAttribute('position', new T.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
  const packed = new T.BufferGeometry().setAttribute('position', new T.BufferAttribute(new Int16Array(9).fill(100), 3, true));
  root.add(new T.Mesh(float, material), new T.Mesh(float.clone(), material), new T.Mesh(packed, material));
  merge(root);
  assert.equal(root.children.length, 2);
});

test('below high quality refracting glass turns plain see-through, and refracts again at high', () => {
  const root = new T.Group();
  const flute = new T.MeshPhysicalMaterial({ transmission: 1 });
  const paint = new T.MeshPhysicalMaterial();
  root.add(new T.Mesh(new T.BufferGeometry(), flute), new T.Mesh(new T.BufferGeometry(), paint));
  const set = glass(root);
  set('medium');
  assert.deepEqual([flute.transmission, flute.transparent, +flute.opacity.toFixed(2), flute.depthWrite], [0, true, 0.35, false]);
  assert.equal(paint.transparent, false);
  set('high');
  assert.deepEqual([flute.transmission, flute.transparent, flute.opacity, flute.depthWrite], [1, false, 1, true]);
});
