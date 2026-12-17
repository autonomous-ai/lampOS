import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Box3, Mesh, Vector3 } from 'three';
import { studio } from '../../src/studio.ts';

test('Live mounts the contact plane just above the table at the robot housing', () => {
  const context = { fillRect() {}, roundRect() {}, fill() {}, beginPath() {} };
  const original = Object.getOwnPropertyDescriptor(globalThis, 'document');
  Object.defineProperty(globalThis, 'document', { configurable: true, value: {
    createElement: () => ({ getContext: () => context }),
  }});
  try {
    const base = new Vector3(.37, .1, -.25);
    const foot = .0035;
    const {group, fog} = studio(base, .47, .18, foot);
    group.updateMatrixWorld(true);
    const meshes = group.children.filter((node): node is Mesh => node instanceof Mesh);
    const table = meshes.find(node => node.geometry.type === 'RoundedBoxGeometry')!;
    const contact = meshes.find(node => !Array.isArray(node.material) && node.material.transparent)!;
    const surface = new Box3().setFromObject(table).max.y;
    assert.ok(Math.abs(surface - base.y - foot) < .00001);
    const centre = contact.getWorldPosition(new Vector3());
    assert.ok(centre.y > surface && centre.y - surface < .0005);
    assert.equal(centre.x, base.x);
    assert.equal(centre.z, base.z);
    assert.equal(group.rotation.y, .47);
    assert.ok(fog.near > 1 && fog.far < 24);
  } finally {
    if (original) Object.defineProperty(globalThis, 'document', original);
    else Reflect.deleteProperty(globalThis, 'document');
  }
});
