import { expect, test } from '@playwright/test';

test('the moving robot opens Customize, the room and orbit drags do not', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', e => { if (e.type() === 'error') errors.push(e.text()); });
  await page.addInitScript(() => {
    document.addEventListener('mirror:model', e => {
      const { model, camera } = (e as CustomEvent).detail;
      if (model.isGroup && camera.isCamera) document.body.dataset.hasModel = 'true';
    }, true);
  });
  await page.goto('/');
  const field = page.getByLabel('Display name', { exact: true });
  await page.evaluate(() => window.mirror!.ready);
  await expect(page.locator('body')).toHaveAttribute('data-has-model', 'true');
  await expect(page.locator('#side #fold-learn + #fold-customize:not([open])')).toBeInViewport();
  await expect(field).toBeHidden();
  await page.click('#lamp-name');
  await expect(field).toBeVisible();
  await page.click('#menu');
  await page.getByRole('checkbox', {name:'Customize',exact:true}).uncheck();
  await page.click('#menu');
  await page.mouse.click(740, 200);
  await expect(field).toBeHidden();
  // Stationary base at 1280 × 860.
  await page.locator('#stage').evaluate(canvas => {
    canvas.addEventListener('mirror:lamp-pick', event => event.preventDefault(), { once: true });
  });
  await page.mouse.click(586, 534);
  await expect(field).toBeHidden();
  await page.mouse.click(586, 534);
  await expect(field).toBeFocused();
  await field.fill('<b>Lotus</b>');
  const badge = page.locator('#lamp-name');
  await expect(badge).toHaveText('<b>Lotus</b>');
  await expect(badge.locator('b')).toHaveCount(0);
  const finish = (name: string) => page.getByRole('button', { name, exact: true });
  await finish('Terrazzo').click();
  await expect(finish('Terrazzo')).toHaveAttribute('aria-pressed', 'true');
  const match = page.getByLabel('Match ring to skin');
  await match.check();
  const title = page.locator('#fold-customize summary');
  await title.click();
  await expect(field).toBeHidden();
  await title.press('Alt+ArrowRight');
  await expect(page.locator('#messages #fold-customize:not([open])')).toBeVisible();
  await page.reload();
  await expect(page.locator('#messages #fold-customize:not([open])')).toBeVisible();
  await page.evaluate(() => window.mirror!.ready);
  await expect(match).toBeChecked();
  const [r,g,b] = await page.evaluate(() => window.mirror!.ring());
  expect(g/r).toBeCloseTo(0x66/0xe4);
  expect(b/r).toBeCloseTo(0x4f/0xe4);
  await expect(badge).toHaveText('<b>Lotus</b>', { timeout: 45000 });
  await badge.click();
  await expect(field).toHaveValue('<b>Lotus</b>');
  await expect(finish('Terrazzo')).toHaveAttribute('aria-pressed', 'true');
  await finish('Original').click();
  await expect(finish('Original')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  await expect(field).toBeHidden();
  await page.mouse.move(586, 534);
  await page.mouse.down();
  await page.mouse.move(610, 534);
  await page.mouse.move(586, 534);
  await page.mouse.up();
  await expect(field).toBeHidden();
  expect(errors).toEqual([]);
});

test('the panel remains usable when browser storage is blocked', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(window, 'localStorage', { get() { throw new Error('blocked'); } }));
  await page.goto('/');
  await expect(page.locator('#display-name')).toBeAttached({ timeout: 45000 });
  await page.locator('#menu').click();
  const toggle = page.locator('#panel-menu').getByRole('checkbox', { name: 'Customize' });
  await toggle.uncheck();
  await expect(page.locator('#fold-customize')).toBeHidden();
  await toggle.check();
  await expect(page.getByText(/Storage unavailable/)).toBeVisible();
  await page.locator('#display-name').fill('Mango');
  await expect(page.locator('#lamp-name')).toHaveText('Mango');
});
