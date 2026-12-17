import type { Camera, Group, Mesh, MeshStandardMaterial } from 'three';
import { expect, test } from '@playwright/test';

test('tour, internal markers, model picking, examples and live program map', async ({ page }) => {
  await page.addInitScript(() => {
    document.addEventListener('mirror:model', event => {
      const { model, camera } = (event as CustomEvent<{ model: Group; camera: Camera }>).detail;
      const base = model.getObjectByName('1_base_yaw')!;
      const mesh = base.children.find(child => (child as Mesh).isMesh) as Mesh;
      const original = new Map<Mesh, unknown>();
      model.traverse(node => {
        if ((node as Mesh).isMesh) original.set(node as Mesh, (node as Mesh).material);
      });
      Object.assign(window, {
        aim() {
          mesh.geometry.computeBoundingSphere();
          const pt = mesh.localToWorld(mesh.geometry.boundingSphere!.center.clone()).project(camera);
          return { x: (1 + pt.x) * innerWidth / 2, y: (1 - pt.y) * innerHeight / 2 };
        },
        tinted: () => [...original].some(([part, before]) =>
          part.material !== before && (part.material as MeshStandardMaterial).emissiveIntensity === .65),
      });
    }, true);
  });
  await page.goto('/?quality=low');
  const tour = page.locator('#learn-tour');
  for (let i = 1; i < 5; i++) {
    await expect(tour).toContainText(i + ' / 5');
    await tour.getByText('Next').click();
  }
  await tour.getByText('Explore').click();
  const box = page.locator('#learn-body');
  await expect(page.locator('.learn-pin')).toHaveCount(3, { timeout: 30000 });
  await page.locator('.learn-pin[title="Speaker"]').click();
  await expect(box.locator('h3')).toHaveText('Speaker');
  const speaker = page.locator('#devices [data-device=speaker]');
  await speaker.click();
  await expect(box.getByText('Try · Say hi')).toBeDisabled();
  await speaker.click();
  await box.getByText('Try · Say hi').click();
  await expect(box.locator('output')).toContainText('spoken');
  await box.getByText('JavaScript').click();
  await expect(box.locator('pre')).toContainText('robot.call("voice/say"');
  await box.getByText('Parts', { exact: true }).click();
  await box.getByText('Camera', { exact: true }).click();
  await expect(box).not.toContainText('Someone arrives');
  const reading = box.locator('.learn-reading');
  await expect(reading).toContainText(/Someone is here|Nobody here/);
  await page.locator('#devices [data-device=camera]').click();
  await expect(reading).toHaveCount(0);
  expect(await page.evaluate(() => window.mirror!.link.reading('room/presence'))).toBe(false);
  const { x, y } = await page.evaluate(() => (window as unknown as { aim(): { x: number; y: number } }).aim());
  await page.evaluate(() => {
    const canvas = document.getElementById('stage')!;
    canvas.addEventListener('click', () => performance.mark('pick'), true);
    canvas.addEventListener('click', () => performance.measure('card', 'pick'));
  });
  await page.mouse.click(x, y);
  await page.mouse.click(x, y);
  console.log('Pick to card (ms)', await page.evaluate(() => performance.getEntriesByName('card').map(e => e.duration)));
  // The shoulder can cover the base as the robot moves.
  await expect(box.locator('h3')).toHaveText(/^(Yaw|Shoulder)$/);
  const tinted = () => page.evaluate(() => (window as unknown as { tinted(): boolean }).tinted());
  expect(await tinted()).toBe(true);
  await box.getByText('How it works').click();
  expect(await tinted()).toBe(false);
  const line = box.locator('.learn-edge span').filter({ hasText: 'body/joint_states' });
  await expect.poll(() => line.evaluate(node => node.getAnimations().length)).toBeGreaterThan(0);
  expect(await page.evaluate(() => window.mirror!.link.reading('ears/level'))).toBe(true);
  const search = box.getByRole('searchbox');
  await search.fill('BODY/MOOD');
  await expect(box.locator('.learn-group:visible')).toHaveCount(1);
  await box.getByText('body', { exact: true }).first().click();
  await expect(box).toContainText('body/mood');
  expect(await page.evaluate(() => window.mirror!.link.reading('ears/level'))).toBe(false);
  await page.click('#fold-topics summary');
  await page.fill('#filter', 'body/limits');
  await expect(page.locator('.topic[data-program="body"]')).toHaveAttribute('data-topic', 'body/limits');
  await expect(page.locator('.topic[data-program="body"]')).toContainText('How far each joint can turn');
  await page.reload();
  await expect(tour).toBeHidden();
});
