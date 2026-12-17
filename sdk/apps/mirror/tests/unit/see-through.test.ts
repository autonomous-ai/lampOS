import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as T from 'three';
import { seeThrough } from '../../src/rooms/office-kit.ts';

test('refracting glass stays at high quality and turns plain see-through below it, and back', () => {
  const root = new T.Group();
  const glass = new T.MeshPhysicalMaterial({ transmission: 0.9, transparent: true, opacity: 0.5 });
  const wood = new T.MeshPhysicalMaterial({ roughness: 0.6 });
  root.add(new T.Mesh(new T.BoxGeometry(), glass), new T.Mesh(new T.BoxGeometry(), wood));
  seeThrough(root, 'high');
  assert.equal(glass.transmission, 0.9);
  assert.equal(glass.opacity, 0.5);
  seeThrough(root, 'medium');
  assert.equal(glass.transmission, 0);
  assert.ok(Math.abs(glass.opacity - 0.2) < 1e-9);
  seeThrough(root, 'low');
  assert.equal(glass.transmission, 0);
  assert.ok(Math.abs(glass.opacity - 0.2) < 1e-9);
  seeThrough(root, 'high');
  assert.equal(glass.transmission, 0.9);
  assert.equal(glass.opacity, 0.5);
  assert.equal(wood.transmission, 0);
  assert.equal(wood.opacity, 1);
});
