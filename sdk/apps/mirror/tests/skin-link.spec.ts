import { expect, test } from '@playwright/test';
import { linkPart } from '../src/customize/maker.ts';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
const skin = {
  name: 'Night Sky', id: 'night-sky', pattern: 'stars' as const,
  colors: ['#112244', '#ffdd88', '#ffffff'], roughness: 0.2, metalness: 0, seed: 17,
};
const url = '/?quality=low' + linkPart(skin);

test('a shared skin and its confirmation fit the phone pane together', async ({ page }) => {
  await page.goto(url);
  const selected = page.locator('#customize-body').getByRole('button', { name: skin.name, exact: true });
  const status = page.locator('#customize-body [role=status]');
  await expect(selected).toHaveAttribute('aria-pressed', 'true');
  await expect(status).toContainText('Night Sky came with the link');
  await expect(status).toBeInViewport({ ratio: 0.99 });
  await expect(selected).toBeInViewport({ ratio: 0.99 });
  await expect(page.locator('#display-name')).not.toBeFocused();
  expect(new URL(page.url()).hash).toBe('');
  await page.reload();
  await expect(selected).toHaveAttribute('aria-pressed', 'true');
});

test('a full collection explains why a new skin could not be added', async ({ page }) => {
  await page.addInitScript(template => {
    const full = Array.from({ length: 12 }, (_, i) => ({ ...template, id: 'my-' + i, name: 'Mine ' + i }));
    localStorage.setItem('mirror.customize.skins.v1.lamp', JSON.stringify(full));
  }, skin);
  await page.goto(url);
  const status = page.locator('#customize-body [role=status]');
  await expect(status).toContainText('Remove one first');
  await expect(status).toBeInViewport({ ratio: 0.99 });
  await expect(page.locator('#customize-body').getByRole('button', { name: skin.name })).toHaveCount(0);
});
