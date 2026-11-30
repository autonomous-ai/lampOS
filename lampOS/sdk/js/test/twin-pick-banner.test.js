// The twin's touch circles (examples/twin/pick.js) hold at any turn of the head, and putting the developer panel away never hides the real-lamp banner.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import * as THREE from '../examples/twin/vendor/three/three.module.min.js';
import { headCircle, screenCircle } from '../examples/twin/pick.js';

const view = { width: 800, height: 800 };
const camera = () => { const c = new THREE.PerspectiveCamera(35, 1, 0.01, 10); c.position.set(0, 0, 1); c.lookAt(0, 0, 0); c.updateMatrixWorld(); return c; };
const headAt = (turnDeg, scale = 1) => {
  const head = new THREE.Group();
  head.rotation.y = THREE.MathUtils.degToRad(turnDeg);
  head.scale.setScalar(scale);
  head.updateMatrixWorld(true);
  return head;
};
const circle = (head) => headCircle({ THREE, camera: camera(), head, centre: [0, 0.03, 0], radius: 0.09, ...view });
const near = (a, b, tolerance) => Math.abs(a - b) <= tolerance;

test('the head circle keeps its size however the head is turned (a local axis at the camera used to collapse it)', () => {
  const flat = circle(headAt(0));
  assert.ok(flat.r > 40, `a 9 cm ball a metre away is some tens of pixels (${flat.r})`);
  for (const turn of [0, 45, 89, 90, 135, 180]) {
    const c = circle(headAt(turn));
    assert.ok(near(c.r, flat.r, 1.5), `${turn} degrees: radius ${c.r.toFixed(1)} against ${flat.r.toFixed(1)}`);
    assert.ok(Math.hypot(20, 0) < c.r, `${turn} degrees: a point 20 px from the middle is inside`);
    assert.ok(Math.hypot(300, 0) > c.r, `${turn} degrees: a point 300 px away is outside`);
  }
});

test('the head circle follows the bone\'s scale, and the button\'s follows the camera, not an axis of the world', () => {
  assert.ok(near(circle(headAt(0, 2)).r, 2 * circle(headAt(0)).r, 2), 'a bone twice the size has twice the circle');
  const cam = camera();
  const around = [0, 90].map((deg) => { cam.position.set(Math.sin(THREE.MathUtils.degToRad(deg)), 0, Math.cos(THREE.MathUtils.degToRad(deg))); cam.lookAt(0, 0, 0); cam.updateMatrixWorld(); return screenCircle({ THREE, camera: cam, middle: new THREE.Vector3(), radius: 0.03, ...view }).r; });
  assert.ok(near(around[0], around[1], 1), `the same ball from the front and from the side: ${around}`);
});

test('putting the developer panel away never hides the real-lamp banner', () => {
  const html = readFileSync(new URL('../examples/twin/index.html', import.meta.url), 'utf8');
  const css = html.slice(html.indexOf('<style>'), html.indexOf('</style>'));
  for (const [, selector, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!/nodev/.test(selector) || !/#realbanner/.test(selector)) continue;
    assert.doesNotMatch(body, /display:\s*none/, `"${selector.trim()}" hides the banner`);
  }
  assert.match(css, /body\.nodev\.real[^{]*\{[^}]*grid-template-rows:\s*auto/, 'the banner keeps a row of its own above the lamp');
});
