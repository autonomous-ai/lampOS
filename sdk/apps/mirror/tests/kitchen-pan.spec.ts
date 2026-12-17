import { expect, test } from '@playwright/test';
import type { Camera, Group, Mesh, MeshPhysicalMaterial } from 'three';

test('the diced onion fits between the open panes', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.addInitScript(() => {
    localStorage.setItem('mirror.tour.1', 'seen');
    document.addEventListener('mirror:model', event => {
      const { model, camera } = (event as CustomEvent<{ model: Group; camera: Camera }>).detail;
      Object.assign(window, { onionEdges() {
        let scene = model.parent!;
        while (scene.parent) scene = scene.parent;
        const edges: number[] = [];
        scene.traverseVisible(node => {
          const piece = node as Mesh;
          // Track the pieces that change colour when the onion cooks.
          const material = piece.material as MeshPhysicalMaterial;
          if (material?.color?.getHex() !== 0xf1e7c9 || material.transmission !== 0.25) return;
          const vertices = piece.geometry.getAttribute('position');
          for (let i = 0; i < vertices.count; i++) {
            const point = piece.position.clone().fromBufferAttribute(vertices, i);
            edges.push((piece.localToWorld(point).project(camera).x + 1) * innerWidth / 2);
          }
        });
        return edges;
      } });
    }, true);
  });
  await page.goto('/?quality=low');
  await page.click('#room');
  await page.click('#gallery [data-room="kitchen-counter"]');
  await expect(page.locator('#stage')).toHaveAttribute('data-place', 'kitchen-counter', { timeout: 30000 });
  await expect(page.locator('#room-loading')).toBeHidden({ timeout: 30000 });
  await page.evaluate(() => window.mirror!.ready);
  const edges = await page.evaluate(() => (window as Window & { onionEdges?(): number[] }).onionEdges!());
  expect(edges.length).toBeGreaterThan(0);
  expect(Math.max(...edges)).toBeLessThan(await page.locator('#messages').evaluate(el => el.getBoundingClientRect().left));
  expect(Math.min(...edges)).toBeGreaterThan(await page.locator('#side').evaluate(el => el.getBoundingClientRect().right));
});
