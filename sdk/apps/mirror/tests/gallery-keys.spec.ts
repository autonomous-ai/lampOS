import { expect, test } from '@playwright/test';

test('the gallery opens on a linked room and keys explore without switching', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  await page.goto('/?room=kitchen-counter&quality=low');
  const opener = page.locator('#room');
  const gallery = page.locator('#gallery');
  const kitchen = gallery.locator('[data-room="kitchen-counter"]');
  const current = gallery.locator('[aria-current=true]');
  await expect(opener).toContainText('Kitchen counter');
  await opener.press('Enter');
  await expect(current).toHaveAttribute('data-room', 'kitchen-counter');
  await expect(kitchen).toBeFocused();
  await page.keyboard.press('Home');
  await expect(page.locator('#home-room')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(gallery.locator('[data-room="open-office"]')).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  const below = await gallery.locator('.place:visible').evaluateAll(cards =>
    cards.findIndex(card => card.getBoundingClientRect().top > cards[0].getBoundingClientRect().top));
  expect(below).toBeGreaterThan(0);
  await page.keyboard.press('ArrowDown');
  await expect(gallery.locator('.place:visible').nth(below)).toBeFocused();
  await page.keyboard.press('End');
  await expect(gallery.locator('.place:visible').last()).toBeFocused();
  await expect(current).toHaveAttribute('data-room', 'kitchen-counter');
  await page.keyboard.press('Escape');
  await expect(opener).toBeFocused();
  await page.setViewportSize({ width: 390, height: 844 });
  await opener.press('Enter');
  await expect(kitchen).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(gallery.locator('[data-room="meeting-room"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(opener).toContainText('Meeting room');
  await expect(opener).toBeFocused();
});
