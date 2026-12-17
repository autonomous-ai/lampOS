import { expect, test } from '@playwright/test';
import type { Camera, Group, Mesh, MeshPhysicalMaterial } from 'three';

for (const [width, height] of [[1024, 768], [1024, 720], [1280, 720]]) {
  test(`the diced onion fits between the open panes at ${width}×${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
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
    // The stage eases into the new room's framing after the pack loads.
    const right = await page.locator('#messages').evaluate(el => el.getBoundingClientRect().left);
    const left = await page.locator('#side').evaluate(el => el.getBoundingClientRect().right);
    await expect.poll(async () => {
      const edges = await page.evaluate(() => (window as Window & { onionEdges?(): number[] }).onionEdges!());
      return edges.length ? Math.min(right - Math.max(...edges), Math.min(...edges) - left) : -1;
    }).toBeGreaterThan(0);
  });
}
