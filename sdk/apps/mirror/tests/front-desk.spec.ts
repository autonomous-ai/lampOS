import { expect, test } from '@playwright/test';

// Room packs: ?room= opens one, the gallery switches between them and home, and only the room's own pack is fetched.
test('the hotel and office rooms load lazily and switch from the gallery', async ({page}) => {
  const fetched: string[] = [];
  page.on('request', request => { if (/\/rooms\//.test(request.url())) fetched.push(new URL(request.url()).pathname); });
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto('/?room=hotel-front-desk');
  const stage = page.locator('#stage');
  await expect(stage).toHaveAttribute('data-place', 'hotel-front-desk', {timeout: 30_000});
  await expect(page.locator('#room span')).toHaveText('Hotel front desk');
  expect(fetched.some(path => path.endsWith('hotel-front-desk.glb'))).toBe(true);
  // The gallery may show the office's picture early; its pack (model, light, textures) waits until it is chosen.
  expect(fetched.some(path => path.includes('office-reception') && !path.endsWith('.jpg'))).toBe(false);

  await page.click('#room');
  await page.click('#gallery .place[data-room="office-reception"]');
  await expect(stage).toHaveAttribute('data-place', 'office-reception', {timeout: 30_000});
  await expect(page.locator('#room')).toHaveAttribute('aria-label', 'Change room · Office reception');
  await page.click('#room');
  await expect(page.locator('#gallery .place[data-room="office-reception"]')).toHaveAttribute('aria-current', 'true');
  await page.click('#gallery #home-room');
  await expect(stage).toHaveAttribute('data-place', 'home-office-morning');
  await expect(page.locator('body')).toHaveAttribute('data-place', 'home-office-morning');
  expect(errors).toEqual([]);
});
