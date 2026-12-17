import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as T from 'three';
import { merge } from '../../src/rooms/kit.ts';

test('joining static meshes preserves quantized props outside the unit cube', () => {
  const root = new T.Group();
  const material = new T.MeshBasicMaterial();
  for (const x of [-2, 2]) {
    const geometry = new T.BufferGeometry();
    geometry.setAttribute('position', new T.Int16BufferAttribute([0, 0, 0, 32767, 0, 0, 0, 32767, 0], 3, true));
    const prop = new T.Mesh(geometry, material);
    prop.position.x = x;
    root.add(prop);
  }
  const bounds = new T.Box3().setFromObject(root, true);
  merge(root);
  assert.deepEqual(new T.Box3().setFromObject(root, true), bounds);
});

test('ordinary floating-point room meshes still batch together', () => {
  const root = new T.Group();
  const material = new T.MeshBasicMaterial();
  root.add(new T.Mesh(new T.BoxGeometry(), material), new T.Mesh(new T.BoxGeometry(), material));
  merge(root);
  assert.equal(root.children.length, 1);
});
