import { expect, test } from '@playwright/test';
import type { Camera, Group, Mesh, MeshBasicMaterial } from 'three';

test('the meeting monitor fits between the open panes', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.addInitScript(() => {
    localStorage.setItem('mirror.tour.1', 'seen');
    document.addEventListener('mirror:model', event => {
      const { model, camera } = (event as CustomEvent<{ model: Group; camera: Camera }>).detail;
      Object.assign(window, { monitorEdges() {
        let scene = model.parent!;
        while (scene.parent) scene = scene.parent;
        const edges: number[] = [];
        scene.traverseVisible(node => {
          const screen = node as Mesh;
          const canvas = (screen.material as MeshBasicMaterial)?.map?.image;
          if (!(canvas instanceof HTMLCanvasElement) || canvas.width !== 320 || canvas.height !== 200) return;
          const vertices = screen.geometry.getAttribute('position');
          for (let i = 0; i < vertices.count; i++) {
            const point = screen.position.clone().fromBufferAttribute(vertices, i);
            edges.push((screen.localToWorld(point).project(camera).x + 1) * innerWidth / 2);
          }
        });
        return edges;
      } });
    }, true);
  });
  await page.goto('/?quality=low');
  await page.click('#room');
  await page.click('#gallery [data-room="meeting-room"]');
  await expect(page.locator('#stage')).toHaveAttribute('data-place', 'meeting-room', { timeout: 30000 });
  await expect(page.locator('#room-loading')).toBeHidden({ timeout: 30000 });
  await page.evaluate(() => window.mirror!.ready);
  const edges = await page.evaluate(() => (window as Window & { monitorEdges?(): number[] }).monitorEdges!());
  expect(edges.length).toBeGreaterThan(0);
  expect(Math.max(...edges)).toBeLessThan(await page.locator('#messages').evaluate(el => el.getBoundingClientRect().left));
  expect(Math.min(...edges)).toBeGreaterThan(await page.locator('#side').evaluate(el => el.getBoundingClientRect().right));
});
