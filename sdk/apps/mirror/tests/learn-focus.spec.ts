import { expect, test } from '@playwright/test';

test('keyboard navigation stays in Learn when a card replaces its opener', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  await page.goto('/?quality=low');
  const box = page.locator('#learn-body');
  const key = (name: string) => page.keyboard.press(name);
  const button = (name: string) => box.getByRole('button', { name, exact: true });
  await expect(button('Yaw')).toBeVisible({ timeout: 30000 });
  await button('How it works').press('Enter');
  await expect(button('How it works')).toBeFocused();
  await button('Moves body').press('Enter');
  await expect(button('← All programs')).toBeFocused();
  await expect(box.locator('h3')).toHaveText('Movesbody');
  await button('Yaw').press('Enter');
  await expect(button('Parts')).toBeFocused();
  await key('Tab');
  await expect(button('How it works')).toBeFocused();
  await key('Tab');
  await key('Enter');
  await expect(button('Lessons')).toBeFocused();
  await key('Tab');
  await expect(box.getByRole('button', { name: /Make it nod/ })).toBeFocused();
  await key('Enter');
  await expect(button('← All lessons')).toBeFocused();
  await key('Enter');
  await expect(button('Lessons')).toBeFocused();
});
